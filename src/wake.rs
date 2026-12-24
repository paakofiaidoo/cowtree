//! Wakes an agent that is silent while work waits for it: one command for each agent, run by the page server.
//! Off until the person switches it on for an agent. An agent whose session may be open is never started a second time.
use crate::hub::{self, Agent, Res, refused};
use rusqlite::{Connection, OptionalExtension, params};
use serde_json::{Value, json};
use std::collections::{HashMap, HashSet};
use std::fs::File;
use std::os::unix::fs::OpenOptionsExt;
use std::os::unix::process::CommandExt;
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::sync::{LazyLock, Mutex, MutexGuard, PoisonError};

/// Silence after which an agent with work is woken, the pause before the next try, and the number of tries.
const SILENT: f64 = 300.0;
const AGAIN: f64 = 600.0;
const TRIES: i64 = 3;
const DEAD: &str = "does not wake";
/// The limits: programs at one time, starts of all agents in an hour, starts of one agent in a day.
const AT_ONCE: usize = 2;
const PER_HOUR: i64 = 6;
const PER_DAY: i64 = 4;
/// How a result begins when no program was started.
const HELD: &str = "not started: ";

const TABLE: &str = "create table if not exists wake(agent text primary key, cmd text not null default '', mine integer not null default 0,
  allowed integer not null default 0, auto integer not null default 0, tries integer not null default 0, last real not null default 0,
  result text not null default '', pid integer not null default 0)";

/// What would let a woken tool act without asking, or bring in settings that do. Refused in a command that somebody types.
/// No list is complete: a typed command runs as written, so the person reads it before saying yes.
const BYPASS: [&str; 20] = ["--dangerously", "bypasspermissions", "--permission-mode", "--permission-prompt", "--allowedtools", "--allowed-tools",
    "--trust", "--yolo", "--full-auto", "--auto-approve", "--ask-for-approval", "--no-sandbox", "--sandbox", "danger-full-access", "--settings",
    "--plugin-dir", "--add-dir", "--mcp-config", "approval_policy", "--force"];
/// The short forms of the same in other tools.
const SHORT: [&str; 4] = ["-y", "-a", "-f", "-s"];

static CHILDREN: LazyLock<Mutex<HashMap<String, Child>>> = LazyLock::new(Default::default);

/// Held from the count of the running ones to the start, so two threads cannot pass the limit.
static STARTING: Mutex<()> = Mutex::new(());

fn children() -> MutexGuard<'static, HashMap<String, Child>> {
    CHILDREN.lock().unwrap_or_else(PoisonError::into_inner)
}

#[derive(Default, Clone)]
struct Row {
    cmd: String,
    /// The person wrote or allowed the command: then only the person changes it.
    mine: bool,
    allowed: bool,
    /// The person switched the automatic wake on for this agent.
    auto: bool,
    tries: i64,
    last: f64,
    result: String,
    pid: i32,
}

const COLUMNS: &str = "cmd, mine, allowed, auto, tries, last, result, pid";

fn has_table(db: &Connection) -> Res<bool> {
    Ok(db.query_row("select 1 from sqlite_master where type='table' and name='wake'", [], |_| Ok(())).optional()?.is_some())
}

fn row(db: &Connection, name: &str) -> Res<Row> {
    if !has_table(db)? { return Ok(Row::default()) }
    let found = db.query_row(&format!("select {COLUMNS} from wake where agent=?"), [name], |r| {
        Ok(Row { cmd: r.get(0)?, mine: r.get(1)?, allowed: r.get(2)?, auto: r.get(3)?, tries: r.get(4)?, last: r.get(5)?, result: r.get(6)?, pid: r.get(7)? })
    }).optional()?;
    Ok(found.unwrap_or_default())
}

fn save(db: &Connection, name: &str, r: &Row) -> Res<()> {
    db.execute(TABLE, [])?;
    db.execute(&format!("insert or replace into wake(agent, {COLUMNS}) values(?,?,?,?,?,?,?,?,?)"), params![name, r.cmd, r.mine, r.allowed, r.auto, r.tries, r.last, r.result, r.pid])?;
    Ok(())
}

/// What the page shows; empty while nobody was ever woken or set.
pub fn list(db: &Connection) -> Res<Vec<Value>> {
    if !has_table(db)? { return Ok(vec![]) }
    let mut q = db.prepare("select agent, cmd, allowed, auto, tries, last, result from wake order by agent")?;
    let found = q.query_map([], |r| Ok(json!({"agent": r.get::<_, String>(0)?, "command": r.get::<_, String>(1)?, "allowed": r.get::<_, bool>(2)?,
        "on": r.get::<_, bool>(3)?, "tries": r.get::<_, i64>(4)?, "last": r.get::<_, f64>(5)?, "result": r.get::<_, String>(6)?})))?.collect::<Result<_, _>>()?;
    Ok(found)
}

pub fn stopped(db: &Connection) -> Res<bool> {
    Ok(hub::option(db, "wake_stop")? == "1")
}

/// A session id as Claude Code makes them. Anything else never reaches a command line.
fn uuid(s: &str) -> bool {
    s.len() == 36 && s.bytes().enumerate().all(|(i, b)| if matches!(i, 8 | 13 | 18 | 23) { b == b'-' } else { b.is_ascii_hexdigit() })
}

/// The settings folder and the log of the session of an agent.
fn log_of(a: &Agent) -> Option<(PathBuf, PathBuf)> {
    if !uuid(&a.session) { return None }
    let name = format!("{}.jsonl", a.session);
    hub::claude_roots().into_iter().find_map(|root| {
        let projects = std::fs::read_dir(root.join("projects")).ok()?;
        projects.flatten().map(|p| p.path().join(&name)).find(|f| f.is_file()).map(|f| (root.clone(), f))
    })
}

fn alive(pid: i32) -> bool {
    // SAFETY: signal 0 sends nothing; it only asks if the process is there.
    pid > 0 && (unsafe { libc::kill(pid, 0) } == 0 || std::io::Error::last_os_error().raw_os_error() == Some(libc::EPERM))
}

#[derive(PartialEq)]
enum Session {
    Closed,
    Open,
    Unknown,
}

/// Claude Code lists its open sessions in <settings folder>/sessions/<pid>.json. Without that list, or with a part
/// of it that cannot be read, nobody can tell, and nothing is started.
fn session(a: &Agent) -> Session {
    let Some((own, _)) = log_of(a) else { return Session::Unknown };
    if !own.join("sessions").is_dir() { return Session::Unknown }
    let mut unknown = false;
    for root in hub::claude_roots() {
        let list = match std::fs::read_dir(root.join("sessions")) {
            Ok(list) => list,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => continue,
            Err(_) => {
                unknown = true;
                continue;
            }
        };
        for f in list {
            let Ok(path) = f.map(|f| f.path()) else {
                unknown = true;
                continue;
            };
            if path.extension().is_none_or(|x| x != "json") { continue }
            let text = match std::fs::read(&path) {
                Ok(text) => text,
                // It closed between the list and the read.
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => continue,
                Err(_) => {
                    unknown = true;
                    continue;
                }
            };
            let entry = serde_json::from_slice::<Value>(&text).ok();
            match entry.as_ref().and_then(|v| Some((v["sessionId"].as_str()?, i32::try_from(v["pid"].as_i64()?).ok()?))) {
                Some((id, pid)) if id == a.session && alive(pid) => return Session::Open,
                Some(_) => {}
                None => unknown = true,
            }
        }
    }
    if unknown { Session::Unknown } else { Session::Closed }
}

fn quoted(s: &str) -> String {
    format!("'{}'", s.replace('\'', "'\\''"))
}

/// The command for a Claude Code session: its own folder and settings, from the log it wrote. None for other tools.
fn default_command(a: &Agent) -> Option<String> {
    let (root, log) = log_of(a)?;
    let tail = hub::tail(&log, 1 << 18).ok()?;
    let folder = tail.split(|b| *b == b'\n').rev().find_map(|l| serde_json::from_slice::<Value>(l).ok()?["cwd"].as_str().map(String::from))?;
    let home = hub::real_home().join(".claude");
    let config = if root == home { String::new() } else { format!("CLAUDE_CONFIG_DIR={} ", quoted(&root.to_string_lossy())) };
    Some(format!("cd {} && {config}claude -p --resume {} 'cowtree chat start, then do your open work'", quoted(&folder), a.session))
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
    Ok(if ok { "a note was shown to you".into() } else { "the note to you failed".into() })
}

fn start(a: &Agent, line: &str) -> Res<i32> {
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
    let child = cmd.spawn()?;
    let pid = i32::try_from(child.id()).unwrap_or_default();
    children().insert(a.name.clone(), child);
    Ok(pid)
}

/// A wake still runs. The number of the process is kept, so a restarted page counts it too.
fn running(name: &str, r: &Row) -> bool {
    let mut all = children();
    match all.get_mut(name).map(Child::try_wait) {
        Some(Ok(None)) => true,
        Some(_) => {
            all.remove(name);
            false
        }
        None => r.pid > 0 && hub::now() - r.last < 86400.0 && alive(r.pid),
    }
}

fn running_now(db: &Connection) -> Res<usize> {
    if !has_table(db)? { return Ok(0) }
    let mut q = db.prepare("select agent from wake where pid>0")?;
    let names: Vec<String> = q.query_map([], |r| r.get(0))?.collect::<Result<_, _>>()?;
    let mut n = 0;
    for name in names { n += usize::from(running(&name, &row(db, &name)?)); }
    Ok(n)
}

/// Starts in the last `seconds`, of one agent or of all when the name is empty.
fn starts(db: &Connection, name: &str, seconds: f64) -> Res<i64> {
    let sql = "select count(*) from events where action='wake: started' and (?1='' or target=?1) and at>?2";
    Ok(db.query_row(sql, params![name, hub::now() - seconds], |r| r.get(0))?)
}

/// Runs the command of one agent, or only tells the person, and writes it down as an event.
/// No write to the hub is held while it starts.
fn run(db: &Connection, a: &Agent, mut r: Row, by: &str) -> Res<String> {
    let _one = STARTING.lock().unwrap_or_else(PoisonError::into_inner);
    if running(&a.name, &r) { return refused("the last wake still runs") }
    let held = match (command(a, &r), session(a)) {
        (None, _) => "no command for this tool",
        (_, Session::Open) => "its session is open",
        (_, Session::Unknown) => "it cannot be told if its session is open",
        (Some(line), Session::Closed) => {
            if running_now(db)? >= AT_ONCE { return refused(format!("{AT_ONCE} wakes run already; wait until one ends")) }
            let result = match start(a, &line) {
                Ok(pid) => {
                    r.pid = pid;
                    r.tries += i64::from(by == "system");
                    "started".to_string()
                }
                Err(e) => format!("{HELD}{e}"),
            };
            return done(db, a, r, by, result);
        }
    };
    let result = format!("{HELD}{held}; {}", note(a)?);
    done(db, a, r, by, result)
}

fn done(db: &Connection, a: &Agent, mut r: Row, by: &str, result: String) -> Res<String> {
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

/// Looks at every agent once and starts at most one, inside the limits.
/// `limited` are the keys of the agents that are at their usage limit.
pub fn step(db: &Connection, limited: &HashSet<String>) -> Res<()> {
    if std::env::var("COWTREE_WAKE").is_ok_and(|v| v == "0") || stopped(db)? { return Ok(()) }
    let agents = hub::rows(db, "select * from agents where status='active' and key_hash is not null and tool<>'files' order by seen desc", [], Agent::from_row)?;
    let mut woke = false;
    for a in agents {
        let mut r = row(db, &a.name)?;
        let busy_now = running(&a.name, &r);
        if !r.auto { continue }
        let (sign, _, busy) = hub::life(&a);
        if r.last > 0.0 && sign > r.last && r.result != "awake" {
            (r.tries, r.result) = (0, "awake".into());
            save(db, &a.name, &r)?;
        }
        let now = hub::now();
        if busy || busy_now || now - sign < SILENT || now - r.last < AGAIN || r.result == DEAD || !waits(db, &a.name)? { continue }
        let key: Option<String> = db.query_row("select key_hash from agents where name=?", [&a.name], |x| x.get(0))?;
        if key.is_some_and(|k| limited.contains(&k)) { continue }
        let can_start = command(&a, &r).is_some() && session(&a) == Session::Closed;
        // One note until the agent gives a sign of life again, not one every few minutes.
        if !can_start {
            if !r.result.starts_with(HELD) { run(db, &a, r, "system")?; }
        } else if r.tries >= TRIES {
            give_up(db, &a, r)?;
        } else if !woke && running_now(db)? < AT_ONCE && starts(db, "", 3600.0)? < PER_HOUR && starts(db, &a.name, 86400.0)? < PER_DAY {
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
        ("call the tool cowtree_chat with args [\"start\"]", "with a shell run in the foreground, as the last command of your turn: cowtree chat inbox --wait 3600 (without one call cowtree_chat [\"inbox\"] once a minute)", "cowtree_chat [\"claim\", \"<id>\"]", "cowtree_chat [\"ask\", \"user\", \"...\"]")
    } else {
        ("run: cowtree chat start", "run in the foreground, as the last command of your turn: cowtree chat inbox --wait 3600", "cowtree chat claim <id>", "cowtree chat ask user \"...\"")
    };
    format!("STAY AWAKE: 1) {start}. 2) Then {wait}. 3) Do what comes; finish your open tasks; with none, claim a free one ({claim}). 4) After each task go back to 2 and never end your turn. Questions for the person only with {ask}. END OF THE LOOP.")
}

fn typed(line: &str) -> Res<String> {
    let line = line.trim();
    if line.is_empty() || line.len() > 1000 || line.chars().any(char::is_control) { return refused("a wake command is one line of at most 1000 characters") }
    let low = line.to_lowercase();
    if let Some(flag) = BYPASS.iter().find(|f| low.contains(*f)) {
        return refused(format!("a wake command may not skip permission questions: take out {flag}"));
    }
    if let Some(flag) = SHORT.iter().find(|f| low.split_whitespace().any(|w| w.trim_matches(['\'', '"']) == **f)) {
        return refused(format!("a wake command may not skip permission questions: write {flag} out or take it out"));
    }
    if hub::holds_chat_key(line) { return refused("never put a key or code in a command") }
    Ok(line.into())
}

/// What the person or the master does: show, now, on, off, allow, set, reset, stop, go.
/// Only the person switches the automatic wake, and what the person set only the person changes.
/// A command that the master types runs only after the person allows it on the page: it would run without any question.
pub fn act(db: &Connection, by: &str, name: &str, what: &str, line: &str) -> Res<String> {
    let person = by == "user";
    if matches!(what, "stop" | "go") {
        if !person { return refused("only the person stops or starts all waking, on the page") }
        hub::write(db, |db| {
            hub::set_option(db, "wake_stop", if what == "stop" { "1" } else { "" })?;
            hub::event(db, by, &format!("wake {what}"), "all")
        })?;
        return Ok(if what == "stop" { "no agent is woken by itself now".into() } else { "agents that are switched on are woken again".into() });
    }
    let a = agent(db, name)?;
    let mut r = row(db, name)?;
    if !person && r.mine && matches!(what, "set" | "reset") { return refused("the person chose this command; only the person changes it") }
    let said = match what {
        "text" => return Ok(stay_awake(&a.tool)),
        "show" => {
            let now = command(&a, &r).unwrap_or_else(|| "no command: a note is shown to you".into());
            let waiting = if r.cmd.is_empty() || r.allowed { String::new() } else { format!("\nWaits for the yes of the person: {}", r.cmd) };
            let open = match session(&a) {
                Session::Closed => "",
                Session::Open => "\nIts session is open now: nothing is started.",
                Session::Unknown => "\nIt cannot be told if its session is open: nothing is started, a note is shown to you.",
            };
            return Ok(format!("{now}{waiting}{open}"));
        }
        "now" if person => {
            (r.tries, r.result) = (0, String::new());
            return run(db, &a, r, by);
        }
        "on" | "off" if person => {
            r.auto = what == "on";
            (r.tries, r.result) = (0, String::new());
            format!("automatic wake of {name} is {what}")
        }
        "set" => {
            r.cmd = typed(line)?;
            (r.allowed, r.mine) = (person, person);
            if person { format!("the wake command of {name} is saved") } else { format!("saved; it runs after the person allows it on the page, until then the usual way of {name}") }
        }
        "allow" if person => {
            if r.cmd.is_empty() { return refused("there is no command to allow") }
            // Only the line that the person read; the master may have changed it since.
            if line != r.cmd { return refused("the command changed; read it again") }
            (r.allowed, r.mine) = (true, true);
            format!("the wake command of {name} is allowed")
        }
        "reset" => {
            (r.cmd, r.allowed, r.mine) = (String::new(), false, false);
            format!("{name} is woken the usual way")
        }
        "on" | "off" => return refused("only the person switches the automatic wake, on the page"),
        _ => return refused("unknown action"),
    };
    hub::write(db, |db| {
        save(db, name, &r)?;
        hub::event(db, by, &format!("wake {what}"), name)
    })?;
    Ok(said)
}
