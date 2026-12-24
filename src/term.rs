//! cowtree term: live terminals (tmux) that agents share and people can watch. A login or a cd made in one stays there.
use crate::hub::{self, Agent, Res, refused};
use regex::Regex;
use rusqlite::{Connection, OptionalExtension, params};
use std::fs;
use std::io::{Read, Write};
use std::os::unix::fs::{DirBuilderExt, PermissionsExt};
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::thread::sleep;
use std::time::Duration;

// The terminal must not carry the identity or the tokens of the agent that opened it.
const KEEP: [&str; 12] = ["HOME", "USER", "LOGNAME", "PATH", "LANG", "LC_ALL", "LC_CTYPE", "TMPDIR", "SSH_AUTH_SOCK", "XDG_CONFIG_HOME", "XDG_DATA_HOME", "COWTREE_HUB"];
const OUT: usize = 12000;

fn dir() -> PathBuf {
    hub::hub_dir().join("term")
}

fn socket() -> String {
    format!("cowtree-{}", &hub::digest(&hub::realpath(&hub::hub_dir().to_string_lossy()))[..12])
}

fn which(name: &str) -> Option<PathBuf> {
    std::env::split_paths(&std::env::var_os("PATH")?)
        .map(|d| d.join(name))
        .find(|p| fs::metadata(p).is_ok_and(|m| m.is_file() && m.permissions().mode() & 0o111 != 0))
}

fn base_name(path: &str) -> &str {
    path.rsplit('/').next().unwrap_or(path)
}

fn shell() -> String {
    let s = std::env::var("SHELL").unwrap_or_default();
    if matches!(base_name(&s), "zsh" | "bash") {
        return s;
    }
    which("bash").map_or_else(|| "/bin/sh".into(), |p| p.to_string_lossy().into_owned())
}

/// Text as a Python text file gives it.
fn newlines(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).replace("\r\n", "\n").replace('\r', "\n")
}

/// Output of a tmux command; with `ok` a failure gives "" instead of a refusal.
fn tmux(args: &[&str], ok: bool) -> Res<String> {
    if which("tmux").is_none() {
        return refused("tmux is needed for shared terminals (macOS: brew install tmux)");
    }
    let mut command = Command::new("tmux");
    command.args(["-L", &socket(), "-f", "/dev/null"]).args(args).env_clear();
    for key in KEEP {
        if let Some(v) = std::env::var_os(key) {
            command.env(key, v);
        }
    }
    let r = command.env("TERM", "xterm-256color").env("SHELL", shell()).output()?;
    if !r.status.success() {
        if !ok {
            return refused(format!("tmux: {}", String::from_utf8_lossy(&r.stderr).trim()));
        }
        return Ok(String::new());
    }
    Ok(newlines(&r.stdout))
}

fn user(db: &Connection) -> Res<Agent> {
    let who = hub::worker(db)?;
    if who.role == "agent" && !who.grants.split_whitespace().any(|g| g == "terminal") {
        return refused(format!("{0} may not use the shared terminal. The master allows it with: cowtree chat grant {0} terminal", who.name));
    }
    Ok(who)
}

fn name_ok(n: &str) -> Res<&str> {
    let b = n.as_bytes();
    let plain = |c: &u8| c.is_ascii_lowercase() || c.is_ascii_digit();
    if (1..=32).contains(&b.len()) && plain(&b[0]) && b.iter().all(|c| plain(c) || *c == b'-') {
        return Ok(n);
    }
    refused(format!("bad terminal name '{n}'"))
}

fn exists(n: &str) -> Res<bool> {
    Ok(tmux(&["list-sessions", "-F", "#{session_name}"], true)?.split_whitespace().any(|s| s == n))
}

fn make(n: &str, cwd: &str) -> Res<()> {
    tmux(&["new-session", "-d", "-s", n, "-x", "200", "-y", "50", "-c", cwd, &shell()], false)?;
    tmux(&["set-option", "-t", n, "history-limit", "20000"], false)?;
    tmux(&["set-option", "-t", n, "mouse", "on"], false)?;
    sleep(Duration::from_millis(700));
    Ok(())
}

/// [cmd, run, out]
fn files(i: i64) -> [PathBuf; 3] {
    ["cmd", "run", "out"].map(|x| dir().join(format!("{i}.{x}")))
}

struct Last {
    id: i64,
    agent: String,
    rc: String,
}

fn last(db: &Connection, n: &str) -> Res<Option<Last>> {
    Ok(db
        .query_row("select id, agent, rc from term_log where term=? order by id desc limit 1", [n], |r| {
            Ok(Last { id: r.get(0)?, agent: r.get(1)?, rc: r.get(2)? })
        })
        .optional()?)
}

fn running(db: &Connection, n: &str) -> Res<Last> {
    match last(db, n)? {
        Some(r) if r.rc == "running" => Ok(r),
        _ => refused(format!("no command runs in {n}")),
    }
}

fn set_rc(db: &Connection, id: i64, rc: &str) -> Res<()> {
    db.execute("update term_log set rc=? where id=?", params![rc, id])?;
    Ok(())
}

/// (output, exit code), or (output so far, None) while the command runs.
fn result(i: i64) -> (String, Option<i32>) {
    let Ok(bytes) = fs::read(&files(i)[2]) else { return (String::new(), None) };
    let text = newlines(&bytes);
    let end = Regex::new(&format!(r"\n?__cowtree_{i}_[0-9a-f]+:(\d+)\n?")).ok();
    let found = end.and_then(|re| {
        let m = re.captures(&text)?;
        Some((m.get(0)?.start(), m.get(1)?.as_str().parse().ok()?))
    });
    match found {
        Some((at, rc)) => (text[..at].to_owned(), Some(rc)),
        None => (text, None),
    }
}

/// The last OUT characters and how many were cut.
fn tail(text: &str) -> (&str, usize) {
    let cut = text.chars().count().saturating_sub(OUT);
    let at = text.char_indices().nth(cut).map_or(text.len(), |(i, _)| i);
    (&text[at..], cut)
}

fn say(text: &str) {
    // a closed pipe must not stop the bookkeeping that follows
    let _ = writeln!(std::io::stdout(), "{text}");
}

fn finish(db: &Connection, n: &str, i: i64, timeout: f64) -> Res<i32> {
    let end = hub::now() + timeout;
    let (out, rc) = loop {
        let (out, rc) = result(i);
        if rc.is_some() || hub::now() > end {
            break (out, rc);
        }
        if !exists(n)? {
            set_rc(db, i, "terminal closed")?;
            return refused(format!("the terminal {n} closed while the command ran\n{}", tail(&out).0));
        }
        sleep(Duration::from_millis(100));
    };
    let colours = Regex::new(r"\x1b\[[0-9;?]*[A-Za-z]").map_err(|e| hub::Error::Failed(e.to_string()))?;
    let out = hub::clean(&colours.replace_all(&out, ""));
    let out = out.trim_end_matches('\n');
    let (kept, cut) = tail(out);
    if cut > 0 {
        say(&format!("… {cut} characters cut …\n{kept}"));
    } else if !out.is_empty() {
        say(out);
    }
    let Some(rc) = rc else {
        say(&format!("still running in {n}; go on with: cowtree term wait {n}"));
        return Ok(124);
    };
    set_rc(db, i, &rc.to_string())?;
    for f in files(i) {
        if f.exists() {
            fs::remove_file(f)?;
        }
    }
    Ok(rc)
}

/// One command at a time in each terminal; the lock goes when the file is dropped.
fn hold(n: &str, wait: f64) -> Res<fs::File> {
    fs::DirBuilder::new().recursive(true).mode(0o700).create(dir())?;
    let file = fs::File::create(dir().join(format!("{n}.lock")))?;
    let end = hub::now() + wait;
    loop {
        match file.try_lock() {
            Ok(()) => return Ok(file),
            Err(fs::TryLockError::WouldBlock) => {}
            Err(fs::TryLockError::Error(e)) => return Err(e.into()),
        }
        if hub::now() > end {
            return refused(format!("{n} is busy with a command of another agent; try later or use another terminal name"));
        }
        sleep(Duration::from_millis(100));
    }
}

/// As Python shlex.quote.
fn quote(s: &str) -> String {
    if !s.is_empty() && s.bytes().all(|c| c.is_ascii_alphanumeric() || b"_@%+=:,./-".contains(&c)) {
        return s.to_owned();
    }
    format!("'{}'", s.replace('\'', "'\"'\"'"))
}

/// Refuses when something else than the shell runs in front.
fn idle(n: &str) -> Res<()> {
    // a prompt may still run git right after the last command, so give the shell a moment
    let end = hub::now() + 2.0;
    loop {
        let front = tmux(&["display-message", "-p", "-t", n, "#{pane_current_command}"], false)?;
        let front = front.trim().trim_start_matches('-');
        if front == base_name(&shell()) {
            return Ok(());
        }
        if hub::now() > end {
            return refused(format!("{n} is in use: {front} runs in front"));
        }
        sleep(Duration::from_millis(100));
    }
}

fn cmd_run(name: &str, rest: &[String], timeout: f64) -> Res<i32> {
    let n = name_ok(name)?;
    let words = rest.strip_prefix(&["--".to_owned()][..]).unwrap_or(rest);
    let command = match words {
        [] => return refused("no command"),
        [one] if one == "-" => {
            let mut all = Vec::new();
            std::io::stdin().read_to_end(&mut all)?;
            newlines(&all)
        }
        [one] => one.clone(),
        many => many.iter().map(|w| quote(w)).collect::<Vec<_>>().join(" "),
    };
    let db = hub::connect(false)?;
    let who = user(&db)?;
    if hub::holds_chat_key(&command) {
        return refused("the command holds a chat key");
    }
    let _lock = hold(n, timeout)?;
    if !exists(n)? {
        make(n, &std::env::current_dir()?.to_string_lossy())?;
    }
    if let Some(old) = last(&db, n)?.filter(|o| o.rc == "running") {
        let Some(rc) = result(old.id).1 else {
            return refused(format!("{n} still runs a command of {}; see: cowtree term show {n}", old.agent));
        };
        set_rc(&db, old.id, &rc.to_string())?;
    }
    idle(n)?;
    db.execute("insert into term_log(term,agent,command,at) values(?,?,?,?)", params![n, who.name, command, hub::now()])?;
    let i = db.last_insert_rowid();
    let [cmd, run, out] = files(i);
    let path = |p: &Path| quote(&p.to_string_lossy());
    fs::write(&cmd, format!("{command}\n"))?;
    fs::write(
        &run,
        format!(
            "printf '%s\\n' {}\n{{ . {}; printf '\\n__cowtree_{i}_{}:%s\\n' $?; }} > >(tee {}) 2>&1\n",
            quote(&format!("{}: {}", who.name, hub::short(&command, 140))),
            path(&cmd),
            hub::token_hex(4),
            path(&out)
        ),
    )?;
    tmux(&["send-keys", "-t", n, "C-u"], false)?;
    tmux(&["send-keys", "-t", n, "-l", &format!(" . {}", path(&run))], false)?;
    tmux(&["send-keys", "-t", n, "Enter"], false)?;
    finish(&db, n, i, timeout)
}

fn cmd_wait(name: &str, timeout: f64) -> Res<i32> {
    let db = hub::connect(false)?;
    user(&db)?;
    let r = running(&db, name_ok(name)?)?;
    finish(&db, name, r.id, timeout)
}

fn cmd_stop(name: &str) -> Res<i32> {
    let db = hub::connect(false)?;
    let who = user(&db)?;
    let r = running(&db, name_ok(name)?)?;
    if r.agent != who.name && who.role != "master" {
        return refused(format!("the command belongs to {}", r.agent));
    }
    tmux(&["send-keys", "-t", name, "C-c"], false)?;
    sleep(Duration::from_millis(500));
    if result(r.id).1.is_none() {
        set_rc(&db, r.id, "stopped")?;
    }
    say(&format!("sent Ctrl-C to {name}"));
    Ok(0)
}

fn cmd_show(name: &str, lines: i64) -> Res<i32> {
    let db = hub::connect(false)?;
    user(&db)?;
    let screen = tmux(&["capture-pane", "-p", "-J", "-t", name_ok(name)?, "-S", &format!("-{lines}")], false)?;
    say(hub::clean(&screen).trim_end());
    Ok(0)
}

fn cmd_ls() -> Res<i32> {
    hub::me(&hub::connect(false)?, &[])?;
    let list = tmux(&["list-sessions", "-F", "#{session_name} · in front: #{pane_current_command} · #{pane_current_path}"], true)?;
    say(match list.trim() {
        "" => "no terminals",
        list => list,
    });
    Ok(0)
}

fn cmd_close(name: &str) -> Res<i32> {
    let db = hub::connect(false)?;
    let who = hub::me(&db, &["master", "lead"])?;
    tmux(&["kill-session", "-t", &format!("={}", name_ok(name)?)], false)?;
    db.execute("update term_log set rc='terminal closed' where term=? and rc='running'", [name])?;
    hub::event(&db, &who.name, "close terminal", name)?;
    say(&format!("closed {name}"));
    Ok(0)
}

fn cmd_attach(name: &str) -> Res<i32> {
    hub::person()?;
    if !exists(name_ok(name)?)? {
        make(name, &std::env::var("HOME").unwrap_or_else(|_| "/".into()))?;
    }
    Err(Command::new("tmux").args(["-L", &socket(), "attach-session", "-t", &format!("={name}")]).exec().into())
}

const HELP: &str = "usage: cowtree term [-h] <command> ...

Live terminals that agents share and people can watch.

positional arguments:
  <command>
    run       run a command in a terminal (made if missing); prints its output
              and returns its exit code
    wait      go on waiting for the command that runs
    stop      Ctrl-C for your own command (master: any)
    show      the last lines on the screen
    ls        the terminals
    close     master, lead: end a terminal and its logins
    attach    person: watch it, type in it, sign in; leave with Ctrl-B D

options:
  -h, --help  show this help message and exit";

const USAGE: &str = "usage: cowtree term [-h] <command> ...";

/// (command, usage, help below the usage)
const COMMANDS: [(&str, &str, &str); 7] = [
    ("run", "usage: cowtree term run [-h] [--timeout TIMEOUT] name ...",
     "run a command in a terminal (made if missing); prints its output and returns\nits exit code\n\npositional arguments:\n  name\n  command            the command, or - for stdin\n\noptions:\n  -h, --help         show this help message and exit\n  --timeout TIMEOUT"),
    ("wait", "usage: cowtree term wait [-h] [--timeout TIMEOUT] name",
     "go on waiting for the command that runs\n\npositional arguments:\n  name\n\noptions:\n  -h, --help         show this help message and exit\n  --timeout TIMEOUT"),
    ("stop", "usage: cowtree term stop [-h] name",
     "Ctrl-C for your own command (master: any)\n\npositional arguments:\n  name\n\noptions:\n  -h, --help  show this help message and exit"),
    ("show", "usage: cowtree term show [-h] [--lines LINES] name",
     "the last lines on the screen\n\npositional arguments:\n  name\n\noptions:\n  -h, --help     show this help message and exit\n  --lines LINES"),
    ("ls", "usage: cowtree term ls [-h]", "the terminals\n\noptions:\n  -h, --help  show this help message and exit"),
    ("close", "usage: cowtree term close [-h] name",
     "master, lead: end a terminal and its logins\n\npositional arguments:\n  name\n\noptions:\n  -h, --help  show this help message and exit"),
    ("attach", "usage: cowtree term attach [-h] name",
     "person: watch it, type in it, sign in; leave with Ctrl-B D\n\npositional arguments:\n  name\n\noptions:\n  -h, --help  show this help message and exit"),
];

struct Args {
    cmd: &'static str,
    name: String,
    command: Vec<String>,
    timeout: f64,
    lines: i64,
}

/// Err holds the exit code; the text is already printed.
fn parse(args: &[String]) -> Result<Args, i32> {
    let error = |usage: &str, prog: &str, text: String| {
        eprintln!("{usage}\n{prog}: error: {text}");
        2
    };
    let top = |text: String| error(USAGE, "cowtree term", text);
    let help = |text: &str| {
        say(text);
        0
    };
    let mut rest = args.iter();
    let first = rest.next().ok_or_else(|| top("the following arguments are required: <command>".into()))?;
    if first == "-h" || first == "--help" {
        return Err(help(HELP));
    }
    let Some(&(cmd, usage, about)) = COMMANDS.iter().find(|c| c.0 == first) else {
        let choices = COMMANDS.map(|c| format!("'{}'", c.0)).join(", ");
        return Err(top(format!("argument <command>: invalid choice: '{first}' (choose from {choices})")));
    };
    let prog = format!("cowtree term {cmd}");
    let option = match cmd {
        "run" | "wait" => "--timeout",
        "show" => "--lines",
        _ => "",
    };
    let mut a = Args { cmd, name: String::new(), command: Vec::new(), timeout: 90.0, lines: 40 };
    let (mut name, mut extra, mut options) = (None, Vec::new(), true);
    while let Some(word) = rest.next() {
        if options && word == "--" {
            options = false;
        } else if options && word.len() > 1 && word.starts_with('-') {
            let (key, inline) = word.split_once('=').map_or((word.as_str(), None), |(k, v)| (k, Some(v)));
            if key == "-h" || (key.len() > 2 && "--help".starts_with(key)) {
                return Err(help(&format!("{usage}\n\n{about}")));
            }
            if option.is_empty() || key.len() < 3 || !option.starts_with(key) {
                extra.push(word.clone());
                continue;
            }
            let value = inline
                .or_else(|| rest.next().map(String::as_str))
                .ok_or_else(|| error(usage, &prog, format!("argument {option}: expected one argument")))?;
            let bad = |kind: &str| error(usage, &prog, format!("argument {option}: invalid {kind} value: '{value}'"));
            if option == "--lines" {
                a.lines = value.trim().parse().map_err(|_| bad("int"))?;
            } else {
                a.timeout = value.trim().parse().map_err(|_| bad("float"))?;
            }
        } else if name.is_none() && cmd != "ls" {
            name = Some(word.clone());
            if cmd == "run" {
                a.command = rest.by_ref().cloned().collect();
            }
        } else {
            extra.push(word.clone());
        }
    }
    if cmd != "ls" {
        a.name = name.ok_or_else(|| error(usage, &prog, "the following arguments are required: name".into()))?;
    }
    if !extra.is_empty() {
        return Err(top(format!("unrecognized arguments: {}", extra.join(" "))));
    }
    Ok(a)
}

pub fn main(args: Vec<String>) -> i32 {
    // SAFETY: umask only sets the mode mask of this process.
    unsafe { libc::umask(0o077) };
    let a = match parse(&args) {
        Ok(a) => a,
        Err(code) => return code,
    };
    let done = match a.cmd {
        "run" => cmd_run(&a.name, &a.command, a.timeout),
        "wait" => cmd_wait(&a.name, a.timeout),
        "stop" => cmd_stop(&a.name),
        "show" => cmd_show(&a.name, a.lines),
        "ls" => cmd_ls(),
        "close" => cmd_close(&a.name),
        _ => cmd_attach(&a.name),
    };
    done.unwrap_or_else(|e| {
        eprintln!("cowtree term: {e}");
        1
    })
}
