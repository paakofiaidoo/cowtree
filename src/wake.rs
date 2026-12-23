//! Wakes an agent that is silent while work waits for it: one command for each agent, run by the page server.
//! No command of this program skips the permission questions of a tool.
use crate::hub::{self, Agent, Res, refused};
use rusqlite::{Connection, OptionalExtension, params};
use serde_json::{Value, json};
use std::collections::{HashMap, HashSet};
use std::fs::File;
use std::os::unix::fs::OpenOptionsExt;
use std::os::unix::process::CommandExt;
use std::process::{Child, Command, Stdio};
use std::sync::{LazyLock, Mutex, MutexGuard, PoisonError};

/// Silence after which an agent with work is woken, the pause before the next try, and the number of tries.
const SILENT: f64 = 300.0;
const AGAIN: f64 = 600.0;
const TRIES: i64 = 3;
const DEAD: &str = "does not wake";

const TABLE: &str = "create table if not exists wake(agent text primary key, cmd text not null default '', allowed integer not null default 1,
  off integer not null default 0, tries integer not null default 0, last real not null default 0, result text not null default '')";

/// What would let a woken tool act without asking. Refused in a command that somebody types.
const BYPASS: [&str; 13] = ["--dangerously", "bypasspermissions", "--permission-mode", "--permission-prompt", "--allowedtools", "--allowed-tools",
    "--trust-all-tools", "--trust-tools", "--yolo", "--full-auto", "--auto-approve", "--ask-for-approval", "--no-sandbox"];

static CHILDREN: LazyLock<Mutex<HashMap<String, Child>>> = LazyLock::new(Default::default);

fn children() -> MutexGuard<'static, HashMap<String, Child>> {
    CHILDREN.lock().unwrap_or_else(PoisonError::into_inner)
}

#[derive(Default, Clone)]
struct Row {
    cmd: String,
    allowed: bool,
    off: bool,
    tries: i64,
    last: f64,
    result: String,
}

fn has_table(db: &Connection) -> Res<bool> {
    Ok(db.query_row("select 1 from sqlite_master where type='table' and name='wake'", [], |_| Ok(())).optional()?.is_some())
}

fn row(db: &Connection, name: &str) -> Res<Row> {
    if !has_table(db)? { return Ok(Row { allowed: true, ..Row::default() }) }
    let found = db.query_row("select cmd, allowed, off, tries, last, result from wake where agent=?", [name], |r| {
        Ok(Row { cmd: r.get(0)?, allowed: r.get(1)?, off: r.get(2)?, tries: r.get(3)?, last: r.get(4)?, result: r.get(5)? })
    }).optional()?;
    Ok(found.unwrap_or(Row { allowed: true, ..Row::default() }))
}

fn save(db: &Connection, name: &str, r: &Row) -> Res<()> {
    db.execute(TABLE, [])?;
    db.execute("insert or replace into wake(agent, cmd, allowed, off, tries, last, result) values(?,?,?,?,?,?,?)", params![name, r.cmd, r.allowed, r.off, r.tries, r.last, r.result])?;
    Ok(())
}

/// What the page shows; empty while nobody was ever woken or set.
pub fn list(db: &Connection) -> Res<Vec<Value>> {
    if !has_table(db)? { return Ok(vec![]) }
    let mut q = db.prepare("select agent, cmd, allowed, off, tries, last, result from wake order by agent")?;
    let found = q.query_map([], |r| Ok(json!({"agent": r.get::<_, String>(0)?, "command": r.get::<_, String>(1)?, "allowed": r.get::<_, bool>(2)?,
        "off": r.get::<_, bool>(3)?, "tries": r.get::<_, i64>(4)?, "last": r.get::<_, f64>(5)?, "result": r.get::<_, String>(6)?})))?.collect::<Result<_, _>>()?;
    Ok(found)
}

fn quoted(s: &str) -> String {
    format!("'{}'", s.replace('\'', "'\\''"))
}

/// The command for a Claude Code session: its own folder and settings, from the log it wrote. None for other tools.
fn default_command(a: &Agent) -> Option<String> {
    let session = &a.session;
    if session.len() < 8 || session.len() > 64 || !session.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-') { return None }
    let name = format!("{session}.jsonl");
    let (root, log) = hub::claude_roots().into_iter().find_map(|root| {
        let projects = std::fs::read_dir(root.join("projects")).ok()?;
        projects.flatten().map(|p| p.path().join(&name)).find(|f| f.is_file()).map(|f| (root.clone(), f))
    })?;
    let tail = hub::tail(&log, 1 << 18).ok()?;
    let folder = tail.split(|b| *b == b'\n').rev().find_map(|l| serde_json::from_slice::<Value>(l).ok()?["cwd"].as_str().map(String::from))?;
    let home = hub::real_home().join(".claude");
    let config = if root == home { String::new() } else { format!("CLAUDE_CONFIG_DIR={} ", quoted(&root.to_string_lossy())) };
    Some(format!("cd {} && {config}claude -p --resume {session} 'cowtree chat start, then do your open work'", quoted(&folder)))
}

/// The command that would run now; None means a note to the person, because the tool has no command line.
fn command(a: &Agent, r: &Row) -> Option<String> {
    if !r.cmd.is_empty() && r.allowed { Some(r.cmd.clone()) } else { default_command(a) }
}

fn note(a: &Agent) -> Res<String> {
    let name = if a.alias.is_empty() { &a.name } else { &a.alias };
    // Names hold letters, digits and - only, so they are safe inside the script.
    let text = format!("{name} needs a nudge");
    let mut cmd = match std::env::var_os("COWTREE_NOTIFY") {
        Some(tool) => {
            let mut c = Command::new(tool);
            c.arg(&text);
            c
        }
        None if cfg!(target_os = "macos") => {
            let mut c = Command::new("osascript");
            c.args(["-e", &format!("display notification \"{text}\" with title \"cowtree\"")]);
            c
        }
        None => {
            let mut c = Command::new("notify-send");
            c.args(["cowtree", &text]);
            c
        }
    };
    let ok = cmd.stdin(Stdio::null()).status().is_ok_and(|s| s.success());
    Ok(if ok { "no command for this tool; a note was shown to you".into() } else { "no command for this tool, and the note failed".into() })
}

fn start(a: &Agent, line: &str) -> Res<String> {
    let log = File::options().write(true).create(true).truncate(true).mode(0o600).open(hub::hub_dir().join(format!("wake-{}.log", a.name)))?;
    let home = std::env::var("HOME").unwrap_or_else(|_| hub::real_home().to_string_lossy().into_owned());
    let mut cmd = Command::new("/bin/sh");
    cmd.arg("-c").arg(line).current_dir(&home).env_clear().stdin(Stdio::null()).stdout(log.try_clone()?).stderr(log);
    for key in ["USER", "LOGNAME", "LANG", "SHELL", "TMPDIR", "XDG_DATA_HOME", "XDG_CONFIG_HOME"] {
        if let Some(v) = std::env::var_os(key) { cmd.env(key, v); }
    }
    cmd.env("HOME", &home).env("COWTREE_HUB", std::path::absolute(hub::hub_dir())?);
    cmd.env("PATH", format!("{}:{home}/.local/bin:/opt/homebrew/bin:/usr/local/bin", std::env::var("PATH").unwrap_or_else(|_| "/usr/bin:/bin".into())));
    // SAFETY: setsid is safe to call between fork and exec. The woken agent goes on when the page stops.
    unsafe {
        cmd.pre_exec(|| if libc::setsid() < 0 { Err(std::io::Error::last_os_error()) } else { Ok(()) });
    }
    children().insert(a.name.clone(), cmd.spawn()?);
    Ok("started".into())
}

fn running(name: &str) -> bool {
    let mut all = children();
    match all.get_mut(name).map(Child::try_wait) {
        Some(Ok(None)) => true,
        Some(_) => {
            all.remove(name);
            false
        }
        None => false,
    }
}

/// Runs the command of one agent and writes it down as an event. No write to the hub is held while it starts.
fn run(db: &Connection, a: &Agent, mut r: Row, by: &str) -> Res<String> {
    if running(&a.name) { return refused("the last wake still runs") }
    let result = match command(a, &r) {
        Some(line) => start(a, &line).unwrap_or_else(|e| format!("did not start: {e}")),
        None => note(a)?,
    };
    r.tries += i64::from(by == "system");
    r.last = hub::now();
    r.result.clone_from(&result);
    hub::write(db, |db| {
        save(db, &a.name, &r)?;
        hub::event(db, by, &format!("wake: {result}"), &a.name)
    })?;
    Ok(result)
}

/// An open task that the agent can go on with, or a message it has not read.
fn waits(db: &Connection, name: &str) -> Res<bool> {
    hub::exists(db, "select 1 where exists(select 1 from tasks where agent=?1 and status in ('open','back') and stage not in ('backlog','approval','questions','blocked'))
      or exists(select 1 from messages m where m.recipient=?1 and m.at<?2 and not exists(select 1 from reads r where r.msg=m.id and r.agent=?1))", params![name, hub::now() - SILENT])
}

fn give_up(db: &Connection, a: &Agent, mut r: Row) -> Res<()> {
    r.result = DEAD.into();
    hub::write(db, |db| {
        save(db, &a.name, &r)?;
        hub::free_tasks(db, &a.name, "", &format!("{} does not wake", a.name))?;
        hub::event(db, "system", DEAD, &a.name)?;
        if let Some(m) = hub::master(db)?.filter(|m| m.name != a.name) {
            hub::tell(db, "system", &m.name, &format!("{} does not wake after {TRIES} tries. Its open work is free: cowtree chat tasks", a.name))?;
        }
        Ok(())
    })
}

/// Looks at every agent once; wakes at most one, so that the machine is not loaded by many at once.
/// `limited` are the keys of the agents that are at their usage limit.
pub fn step(db: &Connection, limited: &HashSet<String>) -> Res<()> {
    if std::env::var("COWTREE_WAKE").is_ok_and(|v| v == "0") { return Ok(()) }
    let agents = hub::rows(db, "select * from agents where status='active' and key_hash is not null and tool<>'files' order by seen desc", [], Agent::from_row)?;
    let mut woke = false;
    for a in agents {
        let mut r = row(db, &a.name)?;
        if r.off { continue }
        let (sign, _, busy) = hub::life(&a);
        if r.tries > 0 && sign > r.last {
            (r.tries, r.result) = (0, "awake".into());
            save(db, &a.name, &r)?;
        }
        let now = hub::now();
        if busy || now - sign < SILENT || now - r.last < AGAIN || r.result == DEAD || running(&a.name) || !waits(db, &a.name)? { continue }
        let key: Option<String> = db.query_row("select key_hash from agents where name=?", [&a.name], |x| x.get(0))?;
        if key.is_some_and(|k| limited.contains(&k)) { continue }
        if r.tries >= TRIES {
            give_up(db, &a, r)?;
        } else if !woke {
            woke = true;
            run(db, &a, r, "system")?;
        }
    }
    Ok(())
}

fn agent(db: &Connection, name: &str) -> Res<Agent> {
    let found = db.query_row("select * from agents where name=? and status='active'", [name], Agent::from_row).optional()?;
    match found {
        Some(a) => Ok(a),
        None => refused(format!("no agent {name}")),
    }
}

/// The text that keeps an agent awake, in the words of its tool. It holds no key and no code.
pub fn stay_awake(tool: &str) -> String {
    let mcp = ["kiro", "antigravity", "cursor", "freebuff"].iter().any(|t| tool.to_lowercase().contains(t));
    let (start, wait, claim, ask) = if mcp {
        ("call the tool cowtree_chat with args [\"start\"]", "with a shell run: cowtree chat inbox --wait 3600 (without one call cowtree_chat [\"inbox\"] once a minute)", "cowtree_chat [\"claim\", \"<id>\"]", "cowtree_chat [\"ask\", \"user\", \"...\"]")
    } else {
        ("run: cowtree chat start", "run: cowtree chat inbox --wait 3600", "cowtree chat claim <id>", "cowtree chat ask user \"...\"")
    };
    format!("STAY AWAKE: 1) {start}. 2) Then {wait}. 3) Do what comes; finish your open tasks; with none, claim a free one ({claim}). 4) After each task go back to 2 and never end your turn. Questions for the person only with {ask}. END OF THE LOOP.")
}

fn typed(line: &str) -> Res<String> {
    let line = line.trim();
    if line.is_empty() || line.len() > 1000 || line.chars().any(char::is_control) { return refused("a wake command is one line of at most 1000 characters") }
    let low = line.to_lowercase();
    if let Some(flag) = BYPASS.iter().find(|f| low.contains(*f)) {
        return refused(format!("a wake command never skips the permission questions of a tool: take out {flag}"));
    }
    if hub::holds_chat_key(line) { return refused("never put a key or code in a command") }
    Ok(line.into())
}

/// What the person or the master does: show, now, on, off, allow, set, reset.
/// A command that the master types runs only after the person allows it on the page: it would run without any question.
pub fn act(db: &Connection, by: &str, name: &str, what: &str, line: &str) -> Res<String> {
    let a = agent(db, name)?;
    let mut r = row(db, name)?;
    let person = by == "user";
    let said = match what {
        "text" => return Ok(stay_awake(&a.tool)),
        "show" => {
            let now = command(&a, &r).unwrap_or_else(|| "no command: a note is shown to you".into());
            let waiting = if r.cmd.is_empty() || r.allowed { String::new() } else { format!("\nWaits for the yes of the person: {}", r.cmd) };
            return Ok(format!("{now}{waiting}"));
        }
        "now" if person => {
            (r.tries, r.result) = (0, String::new());
            return run(db, &a, r, by);
        }
        "on" | "off" => {
            r.off = what == "off";
            (r.tries, r.result) = (0, String::new());
            format!("automatic wake of {name} is {what}")
        }
        "set" => {
            r.cmd = typed(line)?;
            r.allowed = person;
            if person { format!("the wake command of {name} is saved") } else { format!("saved; it runs after the person allows it on the page, until then the usual way of {name}") }
        }
        "allow" if person => {
            if r.cmd.is_empty() { return refused("there is no command to allow") }
            // Only the line that the person read; the master may have changed it since.
            if line != r.cmd { return refused("the command changed; read it again") }
            r.allowed = true;
            format!("the wake command of {name} is allowed")
        }
        "reset" => {
            (r.cmd, r.allowed) = (String::new(), true);
            format!("{name} is woken the usual way")
        }
        _ => return refused("unknown action"),
    };
    hub::write(db, |db| {
        save(db, name, &r)?;
        hub::event(db, by, &format!("wake {what}"), name)
    })?;
    Ok(said)
}
