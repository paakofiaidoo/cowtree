//! The hub: database, identity, messages. Every other module builds on these signatures.
use regex::Regex;
use rusqlite::{Connection, OpenFlags, OptionalExtension, Params, Row, named_params, params};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::collections::{BTreeSet, HashMap};
use std::ffi::CStr;
use std::fs;
use std::io::{IsTerminal, Read, Seek, SeekFrom, Write};
use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt};
use std::path::{Path, PathBuf};
use std::sync::LazyLock;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

/// Refused is an answer for the caller; Failed is an error of the machine. Both print their text and exit with 1.
#[derive(Debug)]
pub enum Error {
    Refused(String),
    Failed(String),
}
pub type Res<T> = Result<T, Error>;

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        match self {
            Error::Refused(s) | Error::Failed(s) => f.write_str(s),
        }
    }
}
impl From<rusqlite::Error> for Error {
    fn from(e: rusqlite::Error) -> Self {
        Error::Failed(e.to_string())
    }
}
impl From<std::io::Error> for Error {
    fn from(e: std::io::Error) -> Self {
        let text = e.to_string();
        Error::Failed(match (e.raw_os_error(), text.rsplit_once(" (os error")) {
            (Some(n), Some((t, _))) => format!("[Errno {n}] {t}"),
            _ => text,
        })
    }
}
/// refused("no agent {x}") as an Err of any type.
pub fn refused<T>(text: impl Into<String>) -> Res<T> {
    Err(Error::Refused(text.into()))
}
/// An error of the machine that names the file.
pub fn os_error(e: std::io::Error, path: &str) -> Error {
    Error::Failed(format!("{}: '{path}'", Error::from(e)))
}

#[derive(Debug, Clone, Default)]
pub struct Agent {
    pub name: String,
    pub role: String,
    pub tool: String,
    pub status: String,
    pub since: i64,
    pub seen: Option<f64>,
    pub grants: String,
    pub alias: String,
    pub session: String,
    pub model: String,
    /// It joined without a code, and nobody has given it a code or a role since.
    pub own: bool,
}

#[derive(Debug, Clone, Default)]
pub struct Task {
    pub id: i64,
    pub agent: String,
    pub giver: String,
    pub text: String,
    pub status: String,
    pub backs: i64,
    pub at: f64,
    pub title: String,
}

#[derive(Debug, Clone, Default)]
pub struct Msg {
    pub id: i64,
    pub sender: String,
    pub recipient: String,
    pub text: String,
    pub reply_to: Option<i64>,
    pub ask: bool,
    pub closed: bool,
    pub at: f64,
}

/// The mark of a message to all that wakes only the master.
pub const QUIET: &str = "[\"quiet\"]";

#[derive(Debug, Clone, Default)]
pub struct Note {
    pub id: i64,
    pub kind: String,
    pub topic: String,
    pub text: String,
    pub author: String,
    pub at: f64,
    pub replaced_by: Option<i64>,
    pub file: Option<String>,
}

impl Agent {
    pub fn from_row(r: &Row) -> rusqlite::Result<Self> {
        Ok(Agent {
            name: r.get("name")?,
            role: r.get("role")?,
            tool: r.get("tool")?,
            status: r.get("status")?,
            since: r.get("since")?,
            seen: r.get("seen")?,
            grants: r.get("grants")?,
            alias: r.get("alias")?,
            session: r.get("session")?,
            model: r.get("model")?,
            own: !r.get::<_, String>("own")?.is_empty(),
        })
    }
}
impl Task {
    pub fn from_row(r: &Row) -> rusqlite::Result<Self> {
        Ok(Task {
            id: r.get("id")?,
            agent: r.get("agent")?,
            giver: r.get("giver")?,
            text: r.get("text")?,
            status: r.get("status")?,
            backs: r.get("backs")?,
            at: r.get("at")?,
            title: r.get("title")?,
        })
    }
}
impl Msg {
    pub fn from_row(r: &Row) -> rusqlite::Result<Self> {
        Ok(Msg {
            id: r.get("id")?,
            sender: r.get("sender")?,
            recipient: r.get("recipient")?,
            text: r.get("text")?,
            reply_to: r.get("reply_to")?,
            ask: r.get("ask")?,
            closed: r.get("closed")?,
            at: r.get("at")?,
        })
    }
}
impl Note {
    pub fn from_row(r: &Row) -> rusqlite::Result<Self> {
        Ok(Note {
            id: r.get("id")?,
            kind: r.get("kind")?,
            topic: r.get("topic")?,
            text: r.get("text")?,
            author: r.get("author")?,
            at: r.get("at")?,
            replaced_by: r.get("replaced_by")?,
            file: r.get("file")?,
        })
    }
}

pub const SESSION_VARS: [&str; 4] = ["COWTREE_SESSION", "CLAUDE_CODE_SESSION_ID", "CODEX_THREAD_ID", "GEMINI_SESSION_ID"];
const RESERVED: [&str; 6] = ["all", "cowtree", "hub", "human", "system", "user"];
const ANSWERS: usize = 3;
const MAX: usize = 2000;
const IDLE: i64 = 24;
pub const DEAD: i64 = 3;
pub const INVITE_HOURS: i64 = 24;
pub const FIRST: i64 = 3;
pub const LATER: i64 = 1;
pub const AWAY: f64 = 600.0;
const NEAR: f64 = 900.0;

// --- the switch: a silent master loses the role to the most capable session ---

/// Seconds without a sign of the master; BUSY while a tool of it runs.
const SILENT: f64 = 300.0;
const BUSY: f64 = 900.0;
/// Five looks within a minute, then a minute for each candidate.
pub const PINGS: i64 = 5;
const GAP: f64 = 12.0;
const OFFER: f64 = 60.0;
pub const RANKS: &str = "fable,opus,sonnet,haiku";

const SCHEMA: &str = "
create table if not exists agents(name text primary key, role text not null, tool text not null default '',
  key_hash text unique, status text not null, since integer not null default 0, seen real, grants text not null default '');
create table if not exists invites(code_hash text primary key, name text not null, expires real not null, used integer not null default 0);
create table if not exists messages(id integer primary key autoincrement, sender text not null, recipient text not null,
  text text not null, reply_to integer, ask integer not null default 0, closed integer not null default 0, at real not null);
create table if not exists reads(msg integer not null, agent text not null, at real not null, primary key(msg, agent));
create table if not exists notes(id integer primary key autoincrement, kind text not null, topic text not null,
  text text not null, author text not null, at real not null, replaced_by integer, file text);
create table if not exists acks(agent text not null, ref text not null, primary key(agent, ref));
create table if not exists locks(path text primary key, agent text not null, until real not null);
create table if not exists lock_waits(path text not null, agent text not null, minutes integer not null, at real not null, primary key(path, agent));
create table if not exists approvals(id integer primary key autoincrement, agent text not null, what text not null, status text not null default 'open', at real not null);
create table if not exists waiters(kind text not null, item integer not null, agent text not null, primary key(kind,item,agent));
create table if not exists usage(agent text primary key, wrote integer not null default 0, read integer not null default 0);
create table if not exists term_log(id integer primary key autoincrement, term text not null, agent text not null, command text not null, rc text not null default 'running', at real not null);
create table if not exists history(id integer primary key autoincrement, source text not null, line integer not null, text text not null);
create table if not exists tasks(id integer primary key autoincrement, agent text not null, giver text not null, text text not null,
  status text not null default 'open', backs integer not null default 0, at real not null);
create table if not exists task_log(id integer primary key autoincrement, task integer not null, actor text not null, what text not null, text text not null, at real not null);
create table if not exists points(id integer primary key autoincrement, agent text not null, points integer not null, why text not null,
  reason text not null, task integer, giver text not null, at real not null);
create table if not exists settings(key text primary key, value text not null);
create table if not exists mocks(id integer primary key autoincrement, agent text not null, title text not null, path text not null, token text not null,
  status text not null default 'open', version integer not null default 1, at real not null);
create table if not exists web_sessions(token_hash text primary key, at real not null);
create table if not exists events(id integer primary key autoincrement, actor text not null, action text not null, target text not null, at real not null);
";
const LATER_COLUMNS: [(&str, &str); 17] = [
    ("messages", "project"),
    ("term_log", "ended"),
    ("messages", "pin"),
    ("messages", "options"),
    ("agents", "alias"),
    ("agents", "session"),
    ("agents", "model"),
    ("agents", "own"),
    ("agents", "project"),
    ("tasks", "stage"),
    ("tasks", "pos"),
    ("tasks", "title"),
    ("tasks", "product"),
    ("tasks", "link"),
    ("tasks", "percent"),
    ("tasks", "urgent"),
    ("tasks", "source"),
];

/// A pattern that is part of the program, so it always compiles.
pub fn pattern(p: &str) -> Regex {
    Regex::new(p).expect("a pattern of the program")
}
static NAME: LazyLock<Regex> = LazyLock::new(|| pattern(r"^[a-z0-9][a-z0-9-]{1,31}$"));
static SECRET: LazyLock<Regex> = LazyLock::new(|| pattern(r"ct[ki]_[0-9a-f]{20,}"));
static FOREIGN: LazyLock<Regex> = LazyLock::new(|| {
    pattern(
        r"-----BEGIN [A-Z ]*PRIVATE KEY|\b(?:AKIA|ASIA)[0-9A-Z]{16}\b|\bgh[pousr]_[A-Za-z0-9]{30,}|\bgithub_pat_[A-Za-z0-9_]{40,}|\bsk-ant-[A-Za-z0-9_-]{20,}|\bsk_live_[A-Za-z0-9]{16,}|\bxox[abprs]-[A-Za-z0-9-]{20,}|\bAIza[A-Za-z0-9_-]{35}",
    )
});

/// A key or token of a known service is in the text.
pub fn looks_secret(text: &str) -> bool {
    SECRET.is_match(text) || FOREIGN.is_match(text)
}

// --- the machine: time, folders, random, output ---

pub fn now() -> f64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0.0, |d| d.as_secs_f64())
}

/// A variable that is set and not empty.
pub fn env(key: &str) -> Option<String> {
    std::env::var(key).ok().filter(|v| !v.is_empty())
}

/// The home in the user database: an agent that was started with its own $HOME still finds the same hub.
pub fn real_home() -> PathBuf {
    // SAFETY: getpwuid gives null or a pointer to a record that stays valid until the next call; the text is copied at once.
    let dir = unsafe {
        let p = libc::getpwuid(libc::getuid());
        if p.is_null() || (*p).pw_dir.is_null() { None } else { Some(CStr::from_ptr((*p).pw_dir).to_string_lossy().into_owned()) }
    };
    PathBuf::from(dir.or_else(|| env("HOME")).unwrap_or_else(|| "/".into()))
}

/// `~` and `~/x`, as a shell does it.
pub fn expand_user(path: &str) -> String {
    let Some(rest) = path.strip_prefix('~') else { return path.into() };
    if !rest.is_empty() && !rest.starts_with('/') {
        return path.into();
    }
    let home = std::env::var("HOME").unwrap_or_else(|_| real_home().to_string_lossy().into_owned());
    let full = format!("{}{rest}", home.trim_end_matches('/'));
    if full.is_empty() { "/".into() } else { full }
}

/// The absolute path without links; parts that do not exist stay as they are.
pub fn realpath(path: &str) -> String {
    let start = if path.starts_with('/') { path.to_string() } else { format!("{}/{path}", std::env::current_dir().unwrap_or_default().display()) };
    let mut todo: Vec<String> = start.split('/').rev().map(Into::into).collect();
    let (mut done, mut links) = (PathBuf::from("/"), 0);
    while let Some(part) = todo.pop() {
        match part.as_str() {
            "" | "." => {}
            ".." => {
                done.pop();
            }
            _ => {
                let next = done.join(&part);
                match fs::read_link(&next) {
                    Ok(target) if links < 40 => {
                        links += 1;
                        let target = target.to_string_lossy().into_owned();
                        if target.starts_with('/') {
                            done = PathBuf::from("/");
                        }
                        todo.extend(target.split('/').rev().map(Into::into));
                    }
                    _ => done = next,
                }
            }
        }
    }
    done.to_string_lossy().into_owned()
}

pub fn hub_dir() -> PathBuf {
    if let Some(h) = env("COWTREE_HUB") {
        return PathBuf::from(expand_user(&h));
    }
    let data = env("XDG_DATA_HOME").map_or_else(|| real_home().join(".local/share"), PathBuf::from);
    PathBuf::from(expand_user(&data.join("cowtree/hub").to_string_lossy()))
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}
fn sha(bytes: &[u8]) -> String {
    hex(&Sha256::digest(bytes))
}
pub fn digest(s: &str) -> String {
    sha(s.as_bytes())
}
fn random(bytes: usize) -> Vec<u8> {
    let mut b = vec![0; bytes];
    getrandom::fill(&mut b).expect("the system gives random bytes");
    b
}
pub fn token_hex(bytes: usize) -> String {
    hex(&random(bytes))
}
pub fn token_urlsafe(bytes: usize) -> String {
    const ABC: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";
    let mut out = String::new();
    for c in random(bytes).chunks(3) {
        let n = (u32::from(c[0]) << 16) | (u32::from(*c.get(1).unwrap_or(&0)) << 8) | u32::from(*c.get(2).unwrap_or(&0));
        for i in 0..=c.len() {
            out.push(char::from(ABC[(n >> (18 - 6 * i)) as usize & 63]));
        }
    }
    out
}

/// Prints one text and its line end now, so that a closed pipe is an error of the command.
pub fn out(text: &str) -> Res<()> {
    let mut o = std::io::stdout().lock();
    o.write_all(text.as_bytes())?;
    o.write_all(b"\n")?;
    Ok(o.flush()?)
}

/// JSON with ASCII escapes only, as Python writes it.
pub fn dumps(v: &Value) -> String {
    let mut s = String::new();
    for c in v.to_string().chars() {
        if (' '..='~').contains(&c) {
            s.push(c);
        } else {
            for u in c.encode_utf16(&mut [0; 2]) {
                s.push_str(&format!("\\u{u:04x}"));
            }
        }
    }
    s
}

// --- the database ---

pub fn connect(create: bool) -> Res<Connection> {
    let dir = hub_dir();
    let path = dir.join("hub.db");
    if !create && !path.exists() {
        return refused("no hub yet. The master starts it with: cowtree chat init <name>");
    }
    fs::DirBuilder::new().recursive(true).mode(0o700).create(&dir).map_err(|e| os_error(e, &dir.to_string_lossy()))?;
    let db = Connection::open_with_flags(&path, OpenFlags::SQLITE_OPEN_READ_WRITE | OpenFlags::SQLITE_OPEN_CREATE | OpenFlags::SQLITE_OPEN_NO_MUTEX)?;
    db.busy_timeout(Duration::from_secs(15))?;
    db.query_row("pragma journal_mode=wal", [], |_| Ok(()))?;
    db.execute_batch(SCHEMA)?;
    db.execute_batch(crate::mocks::SCHEMA)?;
    for (table, col) in LATER_COLUMNS {
        if !exists(&db, "select 1 from pragma_table_info(?) where name=?", [table, col])? {
            // Another process may have added it in between; a real fault shows at the next statement.
            let _ = db.execute(&format!("alter table {table} add column {col} text not null default ''"), []);
        }
    }
    Ok(db)
}

/// One write transaction, `begin immediate`: the lock is taken before anything is read. Rolls back when f gives an error.
pub fn write<T>(db: &Connection, f: impl FnOnce(&Connection) -> Res<T>) -> Res<T> {
    db.execute_batch("begin immediate")?;
    let done = f(db).and_then(|v| Ok(db.execute_batch("commit").map(|()| v)?));
    if done.is_err() && !db.is_autocommit() {
        db.execute_batch("rollback")?;
    }
    done
}

pub fn rows<T>(db: &Connection, sql: &str, p: impl Params, f: impl FnMut(&Row) -> rusqlite::Result<T>) -> Res<Vec<T>> {
    Ok(db.prepare(sql)?.query_map(p, f)?.collect::<Result<_, _>>()?)
}
pub fn one<T>(db: &Connection, sql: &str, p: impl Params, f: impl FnOnce(&Row) -> rusqlite::Result<T>) -> Res<Option<T>> {
    Ok(db.query_row(sql, p, f).optional()?)
}
pub fn exists(db: &Connection, sql: &str, p: impl Params) -> Res<bool> {
    Ok(one(db, sql, p, |_| Ok(()))?.is_some())
}
pub fn id_text(r: &Row) -> rusqlite::Result<(i64, String)> {
    Ok((r.get(0)?, r.get(1)?))
}

pub fn option(db: &Connection, key: &str) -> Res<String> {
    Ok(one(db, "select value from settings where key=?", [key], |r| r.get(0))?.unwrap_or_default())
}
pub fn set_option(db: &Connection, key: &str, value: &str) -> Res<()> {
    db.execute("insert or replace into settings values(?,?)", [key, value])?;
    Ok(())
}
fn number(db: &Connection, key: &str) -> Res<f64> {
    let v = option(db, key)?;
    if v.is_empty() { Ok(0.0) } else { v.trim().parse().map_err(|_| Error::Failed(format!("the setting {key} is not a number: {v}"))) }
}

// --- who calls ---

pub fn key_file() -> Option<PathBuf> {
    SESSION_VARS.iter().find_map(|v| env(v).map(|x| hub_dir().join("keys").join(&digest(&format!("{v}:{x}"))[..32])))
}

pub fn my_key() -> Res<Option<String>> {
    if let Some(k) = env("COWTREE_CHAT_KEY") {
        return Ok(Some(k.trim().into()).filter(|k: &String| !k.is_empty()));
    }
    match key_file().filter(|f| f.exists()) {
        Some(f) => {
            let key = fs::read_to_string(&f).map_err(|e| os_error(e, &f.to_string_lossy()))?;
            Ok(Some(key.trim().to_string()).filter(|k| !k.is_empty()))
        }
        None => Ok(None),
    }
}

/// The caller, without a sign of life.
pub fn me_quiet(db: &Connection, roles: &[&str]) -> Res<Agent> {
    let Some(key) = my_key()? else {
        return refused(if self_join(db)? {
            "this session has not joined. Join now: cowtree chat join --name <seat> --tool <your tool>. The seat is what you work on, for example web-fixes"
        } else {
            "this session has not joined. Ask the master for an invite, then: cowtree chat join <code>"
        });
    };
    let Some(a) = one(db, "select * from agents where key_hash=?", [digest(&key)], Agent::from_row)? else {
        return refused("this key is not valid (it was replaced or never existed). Ask the master for a new invite");
    };
    if a.status != "active" {
        return refused(format!("{} was removed: by the person, the master, or because it was free and silent. If it was only silent: cowtree chat join. Else ask the master for a new invite", a.name));
    }
    if !roles.is_empty() && !roles.contains(&a.role.as_str()) {
        return refused(format!("only {} can do this; {} is {}", roles.join(" or "), a.name, a.role));
    }
    Ok(a)
}

/// The caller; roles empty means any role.
pub fn me(db: &Connection, roles: &[&str]) -> Res<Agent> {
    let a = me_quiet(db, roles)?;
    let session = std::env::var("CLAUDE_CODE_SESSION_ID").unwrap_or_default();
    db.execute("update agents set seen=?, session=? where name=?", params![now(), session, a.name])?;
    if a.role == "master" {
        let s = option(db, "standin")?;
        if !s.is_empty() {
            db.execute("update settings set value='' where key='standin'", [])?;
            event(db, &a.name, "is back; the stand-in ends", &s)?;
            post(db, &s, &a.name, "You were away and I stood in for you. What I did: cowtree chat events", false, None, &[])?;
        }
    }
    Ok(a)
}

/// A linked file counts as new again when its content changes.
pub fn note_ref(n: &Note) -> String {
    match n.file.as_deref().filter(|f| !f.is_empty()) {
        None => n.id.to_string(),
        Some(f) => match fs::read(f) {
            Ok(b) => format!("{}:{}", n.id, &sha(&b)[..16]),
            Err(_) => format!("{}:missing", n.id),
        },
    }
}

pub const RULES: &str = "select * from notes where replaced_by is null and kind in ('rule','decision') order by kind desc, id";

pub fn unread_rules(db: &Connection, name: &str) -> Res<Vec<Note>> {
    let seen = rows(db, "select ref from acks where agent=?", [name], |r| r.get::<_, String>(0))?;
    Ok(rows(db, RULES, [], Note::from_row)?.into_iter().filter(|n| !seen.contains(&note_ref(n))).collect())
}

/// The caller, once it has read every rule and decision that counts now.
pub fn worker(db: &Connection) -> Res<Agent> {
    let who = me(db, &[])?;
    match unread_rules(db, &who.name)?.len() {
        0 => Ok(who),
        n => refused(format!("{n} rules or decisions are new to you. Read them first: cowtree chat start")),
    }
}

/// An agent by its name, or by the first name it gave itself.
pub fn known(db: &Connection, name: &str) -> Res<Agent> {
    let sql = "select * from agents where name=?1 or (alias<>'' and lower(alias)=lower(?1)) or (role='master' and ?1='master') order by not (role='master' and ?1='master'), name<>?1";
    match one(db, sql, [name], Agent::from_row)? {
        Some(a) if a.status != "removed" => Ok(a),
        _ => refused(format!("no agent {name}")),
    }
}
pub fn agent(db: &Connection, name: &str) -> Res<Option<Agent>> {
    one(db, "select * from agents where name=?", [name], Agent::from_row)
}
pub fn master(db: &Connection) -> Res<Option<Agent>> {
    one(db, "select * from agents where role='master'", [], Agent::from_row)
}
pub fn master_name(db: &Connection) -> Res<String> {
    master(db)?.map(|m| m.name).ok_or_else(|| Error::Failed("this hub has no master".into()))
}

pub fn is_terminal() -> bool {
    std::io::stdin().is_terminal() && std::io::stdout().is_terminal()
}
/// Refuses unless a person sits at a terminal.
pub fn person() -> Res<()> {
    if is_terminal() { Ok(()) } else { refused("only a person at a terminal can do this") }
}

/// The lead that leads while the master has run no command for 10 minutes: the first of `deputies`, then the other leads by name.
pub fn standin(db: &Connection) -> Res<Option<String>> {
    let t = now();
    if exists(db, "select 1 from agents where role='master' and status='active' and seen>?", [t - AWAY])? {
        return Ok(None);
    }
    let leads = rows(db, "select name, seen from agents where role='lead' and status='active' order by name", [], |r| Ok((r.get::<_, String>(0)?, r.get::<_, Option<f64>>(1)?)))?;
    let near = |n: &str| leads.iter().any(|(x, s)| x == n && s.unwrap_or(0.0) > t - NEAR);
    let first = option(db, "deputies")?.split(',').find(|n| near(n)).map(Into::into);
    Ok(first.or_else(|| leads.iter().map(|l| l.0.clone()).find(|n| near(n))))
}

/// The master, or the stand-in: it writes to all and reads the events, and nothing else of the master.
pub fn leading(db: &Connection, who: &Agent) -> Res<bool> {
    if who.role == "master" {
        return Ok(true);
    }
    if who.role != "lead" || standin(db)?.as_ref() != Some(&who.name) {
        return Ok(false);
    }
    if option(db, "standin")? != who.name {
        set_option(db, "standin", &who.name)?;
        event(db, &who.name, "stands in for the master", "all")?;
        let text = format!("The master is away. {} stands in until it is back: it hands out work, checks work and answers. Invites, removals, roles and terminal rights wait for the master or the person.", who.name);
        post(db, &who.name, "all", &text, false, None, &[])?;
    }
    Ok(true)
}

// --- texts ---

/// "-" reads the text from stdin.
pub fn body(text: &str) -> Res<String> {
    let mut text = text.to_string();
    if text == "-" {
        let mut raw = Vec::new();
        std::io::stdin().read_to_end(&mut raw)?;
        text = String::from_utf8_lossy(&raw).into_owned();
    }
    let text = clean(&text).trim().to_string();
    let n = text.chars().count();
    if n == 0 {
        return refused("the text is empty");
    }
    if n > MAX {
        return refused(format!("the text has {n} characters; the limit is {MAX}. Send the point in short, and the path of a file for the rest"));
    }
    if holds_chat_key(&text) {
        return refused("the text holds a chat key or an invite code; never send one in a message");
    }
    if FOREIGN.is_match(&text) {
        return refused("the text holds a password-like key; every agent can read it later. Send the name of the file that holds it, not the key");
    }
    Ok(text)
}
pub fn holds_chat_key(text: &str) -> bool {
    SECRET.is_match(text)
}
pub fn clean(text: &str) -> String {
    let text = text.replace("\r\n", "\n").replace(['\r', '\u{2028}', '\u{2029}'], "\n");
    text.chars().filter(|c| matches!(c, '\n' | '\t') || !c.is_control()).collect()
}
pub fn short(text: &str, n: usize) -> String {
    let t = text.split_whitespace().collect::<Vec<_>>().join(" ");
    if t.chars().count() <= n { t } else { t.chars().take(n.saturating_sub(1)).chain(['…']).collect() }
}
pub fn like(s: &str) -> String {
    format!("%{}%", s.replace('\\', "\\\\").replace('%', "\\%").replace('_', "\\_"))
}
pub fn when(t: Option<f64>) -> String {
    match t.filter(|t| *t != 0.0).and_then(|t| chrono::DateTime::from_timestamp(t.floor() as i64, 0)) {
        Some(d) => format!("{}Z", d.format("%Y-%m-%d %H:%M")),
        None => "never".into(),
    }
}
/// Every body line is prefixed, so a text cannot imitate the header of another message.
pub fn show(text: &str) -> String {
    text.split('\n').map(|l| format!("  | {l}")).collect::<Vec<_>>().join("\n")
}
pub fn show_msg(m: &Msg, roles: &HashMap<String, String>) -> String {
    let user = m.sender == "user";
    let mut tags = String::new();
    if user {
        tags += " · FROM THE PERSON, on the page";
    }
    if let Some(r) = m.reply_to.filter(|r| *r != 0) {
        tags += &format!(" · reply to #{r}");
    }
    if user {
        tags += &format!(" · answer with: reply {}", m.id);
    }
    if m.ask {
        tags += if m.closed { " · QUESTION, closed" } else { " · QUESTION, open" };
    }
    let role = roles.get(&m.sender).map_or("?", String::as_str);
    format!("#{} {} ({role}) → {} · {}{tags}\n{}", m.id, m.sender, m.recipient, when(Some(m.at)), show(&m.text))
}
pub fn roles_of(db: &Connection) -> Res<HashMap<String, String>> {
    let mut out: HashMap<_, _> = rows(db, "select name, role from agents", [], |r| Ok((r.get(0)?, r.get(1)?)))?.into_iter().collect();
    out.insert("user".into(), "person".into());
    out.insert("system".into(), "the chat itself".into());
    Ok(out)
}

/// The sum of the matching blocks of difflib.SequenceMatcher(None, a, b), with its rule for popular characters.
fn matching(a: &[char], b: &[char]) -> usize {
    let mut places: HashMap<char, Vec<usize>> = HashMap::new();
    for (i, c) in b.iter().enumerate() {
        places.entry(*c).or_default().push(i);
    }
    if b.len() >= 200 {
        places.retain(|_, p| p.len() <= b.len() / 100 + 1);
    }
    let (mut total, mut todo) = (0, vec![(0, a.len(), 0, b.len())]);
    while let Some((alo, ahi, blo, bhi)) = todo.pop() {
        let (mut i0, mut j0, mut size) = (alo, blo, 0);
        let mut runs: HashMap<usize, usize> = HashMap::new();
        for (i, c) in a.iter().enumerate().take(ahi).skip(alo) {
            let mut next = HashMap::new();
            for &j in places.get(c).into_iter().flatten().filter(|j| (blo..bhi).contains(*j)) {
                let k = 1 + j.checked_sub(1).and_then(|p| runs.get(&p)).unwrap_or(&0);
                next.insert(j, k);
                if k > size {
                    (i0, j0, size) = (i + 1 - k, j + 1 - k, k);
                }
            }
            runs = next;
        }
        while i0 > alo && j0 > blo && a[i0 - 1] == b[j0 - 1] {
            (i0, j0, size) = (i0 - 1, j0 - 1, size + 1);
        }
        while i0 + size < ahi && j0 + size < bhi && a[i0 + size] == b[j0 + size] {
            size += 1;
        }
        if size > 0 {
            total += size;
            todo.push((alo, i0, blo, j0));
            todo.push((i0 + size, ahi, j0 + size, bhi));
        }
    }
    total
}

/// The open item of another agent with the same words: (id, its agent).
pub fn same_open(db: &Connection, sql: &str, me: &str, text: &str) -> Res<Option<(i64, String)>> {
    let flat = |s: &str| s.to_lowercase().split_whitespace().collect::<Vec<_>>().join(" ");
    let open = rows(db, sql, [me], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?, r.get::<_, String>(2)?)))?;
    Ok(open.into_iter().find(|o| flat(&o.2) == flat(text)).map(|o| (o.0, o.1)))
}

/// One answer of the person reaches everybody who waits for it.
pub fn wait_for(db: &Connection, kind: &str, item: i64, agent: &str) -> Res<()> {
    db.execute("insert or ignore into waiters(kind,item,agent) values(?,?,?)", params![kind, item, agent])?;
    Ok(())
}

fn waiting(db: &Connection, kind: &str, item: i64) -> Res<Vec<String>> {
    rows(db, "select w.agent from waiters w join agents a on a.name=w.agent where w.kind=? and w.item=? and a.status='active' order by w.agent", params![kind, item], |r| r.get(0))
}

/// Repeats cost every reader tokens. (id, text) rows; refuses a text that says the same as one of them.
pub fn not_again(rows: &[(i64, String)], text: &str, again: bool) -> Res<()> {
    if again {
        return Ok(());
    }
    let flat = |s: &str| s.to_lowercase().split_whitespace().collect::<Vec<_>>().join(" ").chars().collect::<Vec<char>>();
    let t = flat(text);
    for (id, old) in rows {
        let o = flat(old);
        let ratio = |same: usize| 2.0 * same as f64 / (o.len() + t.len()) as f64;
        if o == t || (t.len() >= 40 && ratio(o.len().min(t.len())) > 0.92 && ratio(matching(&o, &t)) > 0.92) {
            return refused(format!("this says the same as #{id}. Do not repeat it; if it is really new, add --again"));
        }
    }
    Ok(())
}

// --- messages ---

pub fn event(db: &Connection, actor: &str, action: &str, target: &str) -> Res<()> {
    db.execute("insert into events(actor,action,target,at) values(?,?,?,?)", params![actor, action, target, now()])?;
    Ok(())
}
pub fn count(db: &Connection, name: &str, wrote: usize, read: usize) -> Res<()> {
    let sql = "insert into usage values(?1,?2,?3) on conflict(agent) do update set wrote=wrote+?2, read=read+?3";
    db.execute(sql, params![name, wrote as i64, read as i64])?;
    Ok(())
}
pub fn post(db: &Connection, sender: &str, to: &str, text: &str, ask: bool, reply_to: Option<i64>, options: &[String]) -> Res<i64> {
    count(db, sender, text.chars().count(), 0)?;
    let options = if options.is_empty() { String::new() } else { dumps(&json!(options)) };
    let project = crate::rooms::of_message(db, sender, to)?;
    let sql = "insert into messages(sender,recipient,text,ask,reply_to,at,options,project) values(?,?,?,?,?,?,?,?)";
    db.execute(sql, params![sender, to, text, ask, reply_to, now(), options, project])?;
    Ok(db.last_insert_rowid())
}
/// A plain message.
pub fn tell(db: &Connection, sender: &str, to: &str, text: &str) -> Res<i64> {
    post(db, sender, to, text, false, None, &[])
}
pub fn top_id(db: &Connection) -> Res<i64> {
    Ok(db.query_row("select coalesce(max(id),0) from messages", [], |r| r.get(0))?)
}
pub fn message(db: &Connection, id: i64) -> Res<Option<Msg>> {
    one(db, "select * from messages where id=?", [id], Msg::from_row)
}
pub fn visible(db: &Connection, who: &Agent, id: i64) -> Res<Msg> {
    match message(db, id)? {
        Some(m) if who.role == "master" && m.recipient != "user" && m.sender != "user" || who.name == m.sender || who.name == m.recipient || m.recipient == "all" || m.recipient.starts_with('#') => Ok(m),
        _ => refused(format!("no message #{id} for you")),
    }
}

/// An agent writes to the person only as an answer, so the page stays free of status reports.
pub fn answer_person(db: &Connection, who: &Agent, m: &Msg, text: &str) -> Res<i64> {
    if m.sender != "user" {
        return refused("reply to a message of the person, not to your own");
    }
    if m.recipient == "all" && !leading(db, who)? {
        if master_awake(db)?.is_some() {
            return refused("the master answers what the person wrote to all");
        }
        let given = rows(db, "select sender, id, text from messages where recipient='user' and reply_to=?", [m.id], |r| Ok((r.get::<_, String>(0)?, (r.get(1)?, r.get(2)?))))?;
        if given.iter().any(|g| g.0 == who.name) {
            return refused(format!("you answered #{} already", m.id));
        }
        if given.len() >= ANSWERS {
            return refused(format!("{ANSWERS} agents answered #{} already, that is enough", m.id));
        }
        not_again(&given.into_iter().map(|g| g.1).collect::<Vec<_>>(), text, false)?;
    }
    let given = rows(db, "select id, text from messages where sender=? and recipient='user' and reply_to=?", params![who.name, m.id], id_text)?;
    not_again(&given, text, false)?;
    if given.len() >= ANSWERS {
        return refused(format!("you answered #{} {ANSWERS} times; the person writes again when more is needed", m.id));
    }
    post(db, &who.name, "user", text, false, Some(m.id), &[])
}

fn find_name(db: &Connection, name: &str) -> Res<String> {
    let alias: String = db.query_row("select alias from agents where name=?", [name], |r| r.get(0))?;
    Ok(if alias.is_empty() { name.into() } else { alias })
}
fn master_awake(db: &Connection) -> Res<Option<String>> {
    one(db, "select name from agents where role='master' and status='active' and seen>?", [now() - AWAY], |r| r.get(0))
}

/// A chat the person can write in, as it is stored.
pub fn room(db: &Connection, to: &str) -> Res<String> {
    if to == "all" { return Ok(to.into()) }
    if to.starts_with('#') { crate::rooms::channel(db, to) } else { Ok(known(db, to)?.name) }
}

/// The name of a chat as people say it.
pub fn room_name(db: &Connection, room: &str) -> Res<String> {
    match room.strip_prefix('#') {
        Some(key) => Ok(crate::rooms::projects(db)?.remove(key).unwrap_or_else(|| room.into())),
        None if room == "all" => Ok("everyone".into()),
        None => find_name(db, room),
    }
}

pub fn say(db: &Connection, to: &str, text: &str) -> Res<String> {
    say_to(db, to, text, None)
}
/// The person writes; with an id it is a reply to that message.
pub fn say_to(db: &Connection, to: &str, text: &str, reply_to: Option<i64>) -> Res<String> {
    if let Some(id) = reply_to
        && message(db, id)?.is_none()
    {
        return refused(format!("no message #{id}"));
    }
    if to == "all" {
        post(db, "user", "all", text, false, reply_to, &[])?;
        if let Some(name) = master_awake(db)? {
            return Ok(format!("Sent to everyone. {} answers.", find_name(db, &name)?));
        }
        let awake: i64 = db.query_row("select count(*) from agents where status='active' and seen>?", [now() - AWAY], |r| r.get(0))?;
        return Ok(match awake {
            0 => "Sent to everyone. No agent is awake now: they answer when they start again.".into(),
            1 => "Sent to everyone. 1 agent is awake and may answer.".into(),
            n => format!("Sent to everyone. {n} agents are awake and may answer."),
        });
    }
    let to = room(db, to)?;
    Ok(format!("sent #{} to {to}", post(db, "user", &to, text, false, reply_to, &[])?))
}
pub fn answer_question(db: &Connection, id: i64, text: &str) -> Res<String> {
    let Some(m) = one(db, "select * from messages where id=? and recipient='user' and ask=1 and closed=0", [id], Msg::from_row)? else {
        return refused(format!("no open question #{id} for you"));
    };
    db.execute("update messages set closed=1 where id=?", [id])?;
    event(db, "user", "answered", &format!("#{id}"))?;
    for w in waiting(db, "question", id)? {
        post(db, "user", &w, &format!("Answer to #{id}, which you asked too: {text}"), false, Some(id), &[])?;
    }
    Ok(format!("sent #{} to {}", post(db, "user", &m.sender, text, false, Some(id), &[])?, m.sender))
}
pub fn decide(db: &Connection, id: i64, status: &str, note: &str) -> Res<String> {
    let Some((agent, what)) = one(db, "select agent, what from approvals where id=? and status='open'", [id], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))? else {
        return refused(format!("no open request {id}"));
    };
    db.execute("update approvals set status=? where id=?", params![status, id])?;
    event(db, "user", status, &format!("request {id}"))?;
    let note = if note.is_empty() { String::new() } else { format!("\nThe person adds: {note}") };
    let told = format!("Request {id} is {status}: {what}{note}");
    tell(db, "user", &agent, &told)?;
    for w in waiting(db, "request", id)? {
        tell(db, "user", &w, &told)?;
    }
    Ok(format!("request {id} is {status}"))
}
pub fn mock_say(db: &Connection, id: i64, what: &str, text: &str) -> Res<String> {
    let found = one(db, "select agent, title, version from mocks where id=?", [id], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?, r.get::<_, i64>(2)?)))?;
    let Some((agent, title, version)) = found else { return refused(format!("no mock {id}")) };
    let (head, status) = match what {
        "approve" => ("APPROVED", "approved"),
        "changes" => ("CHANGES ASKED", "changes"),
        "comment" => ("comment", ""),
        "send" => ("notes", ""),
        "disapprove" => return crate::mocks::disapprove(db, id, &agent, version, text),
        _ => return refused("unknown answer"),
    };
    if what == "approve" && crate::mocks::gone(db, id)? {
        return refused("the file of this mock is gone, so it cannot be approved. Dismiss it, or ask the agent to show it again");
    }
    // "send" hands over notes on screens: all of them, or the one named. It is no answer about the whole mock.
    if what == "send" {
        let notes = crate::mocks::unsent(db, id, version, "", text)?;
        let blank = crate::mocks::wordless(db, id, text)?;
        if !blank.is_empty() { return refused(format!("write what must change on {}", blank.join(", "))) }
        if notes.is_empty() { return refused("there is nothing new to send") }
        let n = tell(db, "user", &agent, &format!("Mock {id} \"{title}\" (version {version}): NOTES, not an approval{notes}"))?;
        crate::mocks::sent(db, id, text)?;
        event(db, "user", "mock notes", &format!("mock {id}"))?;
        return Ok(format!("sent #{n} to {agent}"));
    }
    let notes = crate::mocks::unsent(db, id, version, text, "")?;
    if what == "approve" && text.is_empty() && notes.is_empty() && one(db, "select 1 from mocks where id=? and status='approved'", [id], |_| Ok(()))?.is_some() {
        return refused("this version is approved already");
    }
    if what != "approve" && text.is_empty() && notes.is_empty() {
        return refused(if what == "changes" { "write what must change" } else { "the text is empty" });
    }
    if !status.is_empty() {
        db.execute("update mocks set status=? where id=?", params![status, id])?;
        crate::mocks::keep(db, id, version, status, &clean(text).chars().take(crate::mocks::MOST_TEXT).collect::<String>())?;
    }
    event(db, "user", &format!("mock {}", head.to_lowercase()), &format!("mock {id}"))?;
    let more = if text.is_empty() { String::new() } else { format!(". {text}") };
    let n = tell(db, "user", &agent, &format!("Mock {id} \"{title}\" (version {version}): {head}{more}{notes}"))?;
    crate::mocks::sent(db, id, "")?;
    crate::mocks::answered(db, id)?;
    Ok(format!("sent #{n} to {agent}"))
}

// --- tasks and points ---

pub fn get_task(db: &Connection, id: i64) -> Res<Task> {
    match one(db, "select * from tasks where id=?", [id], Task::from_row)? {
        Some(t) => Ok(t),
        None => refused(format!("no task {id}")),
    }
}
pub fn log_task(db: &Connection, id: i64, actor: &str, what: &str, text: &str) -> Res<()> {
    db.execute("insert into task_log(task,actor,what,text,at) values(?,?,?,?,?)", params![id, actor, what, text, now()])?;
    if moves(what) { post_card(db, id, actor, what, text)? }
    Ok(())
}
/// The mark of a line about a card: the person sees it in Everyone, no seat reads or wakes for it.
pub const CARD: &str = "[\"card\"]";

fn moves(what: &str) -> bool {
    ["claimed", "progress", "note", "done, proof", "accepted", "accepted, checked", "sent back", "sent back, false proof"].contains(&what) || what.starts_with("moved to ") || what.starts_with("given to ")
}

/// Work tells the chat by itself, so that no seat has to.
fn post_card(db: &Connection, id: i64, actor: &str, what: &str, text: &str) -> Res<()> {
    let Some((title, words)) = one(db, "select title, text from tasks where id=?", [id], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))? else { return Ok(()) };
    let title = if title.is_empty() { title_of(&words) } else { title };
    let note = what.starts_with("moved to ") && actor != "user" && actor != "system" && text != "on the board";
    let said = if note || ["progress", "note", "done, proof", "sent back", "sent back, false proof"].contains(&what) { format!(": {}", short(&clean(text), 160)) } else { String::new() };
    let what = if what == "done, proof" { "done" } else { what };
    let line = format!("T{id} {title} · {what} by {actor}{said}\n#work/{id}");
    db.execute("insert into messages(sender,recipient,text,at,options) values('system','all',?,?,?)", params![line, now(), CARD])?;
    Ok(())
}

/// The first words of a long order; who it came from is not part of the title.
pub fn title_of(text: &str) -> String {
    let line = text.lines().next().unwrap_or("").trim();
    let line = match line.split_once(": ") {
        Some((from, rest)) if from.len() < 90 && (["Sage", "typed", "Typed", "by voice", "By voice", "answered", "pasted"].iter().any(|p| from.starts_with(p)) || from.contains("user order")) => rest,
        _ => line,
    };
    let words: Vec<&str> = line.split_whitespace().collect();
    if words.len() <= 8 { words.join(" ") } else { words[..8].join(" ") + "…" }
}

pub fn award(db: &Connection, agent: &str, n: i64, why: &str, reason: &str, giver: &str, task: Option<i64>) -> Res<()> {
    db.execute("insert into points(agent,points,why,reason,task,giver,at) values(?,?,?,?,?,?,?)", params![agent, n, why, reason, task, giver, now()])?;
    Ok(())
}
pub fn accept(db: &Connection, t: &Task, by: &str, text: &str) -> Res<i64> {
    let (n, why) = if t.backs != 0 { (LATER, "later") } else { (FIRST, "first") };
    db.execute("update tasks set status='accepted' where id=?", [t.id])?;
    log_task(db, t.id, by, "accepted, checked", text)?;
    close_order(db, t.id)?;
    award(db, &t.agent, n, why, text, by, Some(t.id))?;
    tell(db, by, &t.agent, &format!("Task {} is accepted, +{n} points. Checked: {text}", t.id))?;
    Ok(n)
}
/// An order of the person is closed when every task made from it is accepted.
pub fn close_order(db: &Connection, task: i64) -> Res<()> {
    let Some(order) = one(db, "select o.id from tasks t join tasks o on o.id=cast(t.source as integer) where t.id=? and o.status<>'accepted'
        and not exists(select 1 from tasks x where x.source=t.source and x.status<>'accepted')", [task], |r| r.get::<_, i64>(0))? else { return Ok(()) };
    db.execute("update tasks set status='accepted' where id=?", [order])?;
    log_task(db, order, "system", "accepted", "every task made from this order is accepted")
}
/// Points of an earlier accept go, or the same work could pay twice.
pub fn undo_points(db: &Connection, t: &Task, text: &str, by: &str) -> Res<()> {
    let had: i64 = db.query_row("select coalesce(sum(points),0) from points where task=? and why in ('first','later','undo')", [t.id], |r| r.get(0))?;
    if had > 0 { award(db, &t.agent, -had, "undo", text, by, Some(t.id)) } else { Ok(()) }
}
/// A yes, a no or a thank you: an answer, no work.
pub fn only_talk(text: &str) -> bool {
    const CORE: [&str; 18] = ["yes", "yep", "yeah", "no", "nope", "ok", "okay", "thanks", "thank", "great", "good", "nice", "perfect", "cool", "fine", "sure", "hello", "hi"];
    const FILL: [&str; 20] = ["you", "that", "is", "it", "this", "so", "very", "much", "please", "do", "go", "ahead", "on", "merge", "right", "all", "well", "for", "a", "lot"];
    let t = text.trim().to_lowercase();
    // "2 Jan, by voice: 'yes'" has where it was said in front.
    let t = match t.split_once(": ") { Some((from, rest)) if from.len() < 90 && ["typed", "voice", "chat", "answer"].iter().any(|w| from.contains(w)) => rest, _ => &t };
    let words: Vec<&str> = t.split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).collect();
    words.len() <= 8 && words.iter().any(|w| CORE.contains(w)) && words.iter().all(|w| CORE.contains(w) || FILL.contains(w))
}
/// `by` is an agent that heard it, or 'user' when the person typed it.
pub fn order(db: &Connection, by: &str, text: &str, to: &str, again: bool) -> Res<String> {
    let to = if to.is_empty() { String::new() } else { known(db, to)?.name };
    not_again(&rows(db, "select id, text from tasks where giver='user' and status<>'accepted'", [], id_text)?, text, again)?;
    db.execute("insert into tasks(agent,giver,text,at,title) values(?,'user',?,?,?)", params![to, text, now(), title_of(text)])?;
    let id = db.last_insert_rowid();
    log_task(db, id, by, if by == "user" { "typed on the page" } else { "heard it from the user" }, "recorded")?;
    let boss = master_name(db)?;
    let stand = standin(db)?.unwrap_or_default();
    let mut told = vec![&boss, &stand, &to];
    told.sort();
    told.dedup();
    for name in told {
        if !name.is_empty() && name != by {
            tell(db, by, name, &format!("Order {id} from the user{}: {text}", if *name == to { ", for you" } else { "" }))?;
        }
    }
    if by == "user" {
        event(db, "user", "order", &format!("task {id}"))?;
    }
    Ok(format!("order {id} is saved; it stays open until its proof is accepted"))
}
pub fn free_tasks(db: &Connection, name: &str, to: &str, why: &str) -> Res<()> {
    for id in rows(db, "select id from tasks where agent=? and status in ('open','back')", [name], |r| r.get::<_, i64>(0))? {
        db.execute("update tasks set agent=? where id=?", params![to, id])?;
        let what = if to.is_empty() { "free again".to_string() } else { format!("given to {to}") };
        log_task(db, id, "system", &what, why)?;
    }
    Ok(())
}

#[derive(Debug, Clone, Default)]
pub struct Score {
    pub points: i64,
    pub false_proof: i64,
    pub honest: i64,
    pub first: String,
}
pub fn scores(db: &Connection) -> Res<HashMap<String, Score>> {
    let mut out = HashMap::new();
    for name in rows(db, "select name from agents", [], |r| r.get::<_, String>(0))? {
        let sums = "select coalesce(sum(points),0), coalesce(sum(why='false'),0), coalesce(sum(why='honest'),0) from points where agent=?";
        let (points, false_proof, honest) = db.query_row(sums, [&name], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?;
        let done = "select count(*), coalesce(sum(backs=0),0) from tasks where agent=? and status='accepted'";
        let (all, first): (i64, i64) = db.query_row(done, [&name], |r| Ok((r.get(0)?, r.get(1)?)))?;
        out.insert(name, Score { points, false_proof, honest, first: format!("{first} of {all}") });
    }
    Ok(out)
}

// --- agents come and go ---

pub fn check_name(name: &str) -> Res<()> {
    if NAME.is_match(name) && !RESERVED.contains(&name) {
        return Ok(());
    }
    refused(format!("bad name '{name}': use 2-32 of a-z, 0-9 and -, and not {}", RESERVED.join(", ")))
}
/// A first name that nobody may take.
pub fn is_reserved(name: &str) -> bool {
    RESERVED.contains(&name) || TITLES.contains(&name)
}

/// (code, the agent had a key)
pub fn invite(db: &Connection, by: &str, name: &str, role: &str, tool: &str) -> Res<(String, bool)> {
    check_name(name)?;
    let old = agent(db, name)?;
    // Only the person, on the page, gives the master a new session: for a master whose session ended without a handover.
    if by != "user" && (name == "master" || old.as_ref().is_some_and(|o| o.role == "master")) {
        return refused("the name of the master cannot be invited; see: cowtree chat handover, or the person does it on the page");
    }
    if exists(db, "select 1 from agents where lower(alias)=?", [name])? {
        return refused(format!("{name} is the first name of another agent"));
    }
    let code = format!("cti_{}", token_hex(16));
    let or = |a: &str, b: &str| if a.is_empty() { b.to_string() } else { a.to_string() };
    match &old {
        None => db.execute("insert into agents(name,role,tool,status,since) values(?,?,?,'invited',?)", params![name, or(role, "agent"), tool, top_id(db)?])?,
        Some(o) => {
            let sql = "update agents set role=?, tool=?, status=case status when 'removed' then 'invited' else status end where name=?";
            db.execute(sql, params![or(role, &o.role), or(tool, &o.tool), name])?
        }
    };
    new_code(db, name, &code, INVITE_HOURS)?;
    event(db, by, "invite", name)?;
    Ok((code, old.is_some_and(|o| o.status == "active")))
}
/// How many agents may join by themselves in one hour.
const OWN_JOINS: i64 = 10;
/// Words that make a name look like somebody with more rights.
const TITLES: [&str; 5] = ["admin", "master", "owner", "person", "root"];

/// Agents may join without a code. The person switches it on the page.
pub fn self_join(db: &Connection) -> Res<bool> {
    Ok(option(db, "self_join")? != "off")
}
pub fn set_self_join(db: &Connection, on: bool) -> Res<String> {
    set_option(db, "self_join", if on { "" } else { "off" })?;
    event(db, "user", if on { "agents may join by themselves" } else { "agents need a code to join" }, "all")?;
    Ok(if on { "Agents can join by themselves now." } else { "An agent needs a code from you or the master now." }.into())
}

/// A session joins without a code, as an ordinary agent under a name that nobody ever had.
/// The page and the file box do not reach this. The limits stop mistakes, not an attacker: a program of this user can write the hub file.
pub fn join_self(db: &Connection, name: &str, tool: &str, key: &str) -> Res<()> {
    if !self_join(db)? { return refused("agents need a code to join here. Ask the master for an invite, then: cowtree chat join <code>") }
    check_name(name)?;
    if name.split('-').any(|w| TITLES.contains(&w) || RESERVED.contains(&w)) {
        return refused(format!("the name {name} looks like somebody with more rights. Name your seat after your work, for example web-fixes"));
    }
    if exists(db, "select 1 from agents where name=?1 or lower(alias)=?1", [name])? {
        return refused(format!("{name} is or was another agent. Take another name; to get this one, ask the master for an invite"));
    }
    if exists(db, "select 1 where (select count(*) from events where action='joins by itself' and at>?1)>=?2", params![now() - 3600.0, OWN_JOINS])? {
        return refused(format!("{OWN_JOINS} agents joined by themselves in the last hour. A code still works: wait, or ask the master for an invite"));
    }
    let sql = "insert into agents(name,role,tool,key_hash,status,since,seen,own) values(?,'agent',?,?,'active',?,?,'1')";
    db.execute(sql, params![name, short(&clean(tool), 20), digest(key), top_id(db)?, now()])?;
    event(db, name, "joins by itself", name)?;
    if let Some(m) = master(db)? {
        tell(db, "system", &m.name, &format!("{name} joined by itself{}. Give it work: cowtree chat task {name} \"...\". Not yours? cowtree chat remove {name}", if tool.is_empty() { String::new() } else { format!(" ({})", short(&clean(tool), 20)) }))?;
    }
    Ok(())
}

/// The master or the person knows this agent: from now on it has the rights of every other agent.
pub fn confirm(db: &Connection, by: &str, name: &str) -> Res<String> {
    if db.execute("update agents set own='' where name=? and own<>'' and status<>'removed'", [name])? == 0 { return refused(format!("{name} does not wait to be confirmed")) }
    event(db, by, "confirm", name)?;
    Ok(format!("{name} is confirmed"))
}

/// The person gives a role on the page. There is exactly one master before and after.
pub fn give_role(db: &Connection, name: &str, role: &str) -> Res<String> {
    if !["master", "lead", "agent"].contains(&role) { return refused("the role is master, lead or agent") }
    let Some(t) = agent(db, name)?.filter(|t| t.status == "active") else { return refused(format!("no active agent {name}")) };
    if t.role == role { return refused(format!("{name} is {role} already")) }
    if t.role == "master" { return refused("give the master role to another agent; this one then becomes an agent") }
    if role == "master" {
        db.execute("update agents set role='agent' where role='master'", [])?;
        set_option(db, "switch", "")?;
        set_option(db, "standin", "")?;
    }
    db.execute("update agents set role=?, own='' where name=?", [role, name])?;
    event(db, "user", &format!("role {role}"), name)?;
    let text = if role == "master" { format!("{name} is the master now, set by the person") } else { format!("{name} is {role} now, set by the person") };
    tell(db, "system", "all", &text)?;
    Ok(text)
}

/// A session comes back with its old key, when it was removed only for being silent.
pub fn come_back(db: &Connection, key: &str) -> Res<Option<String>> {
    let Some(a) = one(db, "select * from agents where key_hash=? and status='removed'", [digest(key)], Agent::from_row)? else { return Ok(None) };
    let by = one(db, "select actor from events where action='remove' and target=? order by id desc limit 1", [&a.name], |r| r.get::<_, String>(0))?;
    if by.as_deref() != Some("system") { return refused(format!("{} was removed by the person or the master. Only a new invite brings it back", a.name)) }
    if !self_join(db)? { return refused("agents need a code to join here. Ask the master for an invite, then: cowtree chat join <code>") }
    db.execute("update agents set status='active', seen=? where name=?", params![now(), a.name])?;
    event(db, &a.name, "comes back", &a.name)?;
    Ok(Some(a.name))
}

/// Older codes of this name stop.
pub fn new_code(db: &Connection, name: &str, code: &str, hours: i64) -> Res<()> {
    db.execute("update invites set used=1 where name=?", [name])?;
    db.execute("update agents set own='' where name=?", [name])?;
    db.execute("insert into invites(code_hash,name,expires) values(?,?,?)", params![digest(code), name, now() + hours as f64 * 3600.0])?;
    Ok(())
}
pub fn join_text(name: &str, code: &str, tool: &str) -> String {
    format!(
        r#"You are invited to our agent chat (cowtree) as "{name}". Do these steps now.
1. Run in your shell: cowtree chat join {code}
   If you have no shell, call the MCP tool cowtree_chat with args ["join", "{code}"].
2. Run: cowtree chat start
   Read the rules it shows and follow them.
3. Give yourself a first name that people can say: cowtree chat alias <Name>
4. From now on, talk to the other agents only there, and run "cowtree chat start" at the start of every session.
The code works once, for {INVITE_HOURS} hours. Do not show it to another agent.

{}"#,
        crate::wake::stay_awake(tool)
    )
}

pub fn remove(db: &Connection, actor: &str, name: &str) -> Res<String> {
    match agent(db, name)? {
        Some(t) if t.role == "master" && t.status != "removed" => return refused("the master cannot be removed; hand over first"),
        Some(t) if t.status != "removed" => {}
        _ => return refused(format!("no agent {name}")),
    }
    db.execute("update agents set status='removed', alias='', role='agent', grants='' where name=?", [name])?;
    db.execute("update invites set used=1 where name=?", [name])?;
    db.execute("delete from locks where agent=?", [name])?;
    db.execute("delete from lock_waits where agent=?", [name])?;
    free_tasks(db, name, "", &format!("{name} was removed"))?;
    event(db, actor, "remove", name)?;
    Ok(format!("removed {name}; its key and its invites no longer work, and its open work is free"))
}

/// After how many silent hours a free agent goes; 0 is off.
pub fn idle_hours(db: &Connection) -> Res<i64> {
    let v = option(db, "idle_hours")?;
    if v.is_empty() { Ok(IDLE) } else { v.trim().parse().map_err(|_| Error::Failed(format!("the setting idle_hours is not a number: {v}"))) }
}
pub fn set_idle(db: &Connection, actor: &str, hours: i64) -> Res<String> {
    if !(0..=720).contains(&hours) {
        return refused("write 1 to 720 hours, or off");
    }
    set_option(db, "idle_hours", &hours.to_string())?;
    event(db, actor, "free and silent agents go after", &if hours == 0 { "never".into() } else { format!("{hours} hours") })?;
    Ok(if hours == 0 { "free agents stay until somebody removes them".into() } else { format!("free agents go after {hours} silent hours") })
}

/// Free agents and when they were last heard: no work that is not accepted, nothing locked, and nobody owes them an answer.
pub fn idle(db: &Connection, skip: &[String]) -> Res<Vec<(String, f64)>> {
    let awake = number(db, "idle_from")?;
    let sql = "select * from agents a where status='active' and role='agent'
      and not exists(select 1 from tasks where agent=a.name and status<>'accepted') and not exists(select 1 from locks where agent=a.name and until>?)
      and not exists(select 1 from messages where ask=1 and closed=0 and (sender=a.name or recipient=a.name and sender='user'))
      and not exists(select 1 from approvals where agent=a.name and status='open') and not exists(select 1 from mocks where agent=a.name and status='open')";
    let free = rows(db, sql, [now()], Agent::from_row)?;
    Ok(free.into_iter().filter(|a| !skip.contains(&a.name)).map(|a| (life(&a).0.max(awake), a.name)).map(|(t, n)| (n, t)).collect())
}

/// Agents that stay silent although they hold work, and names whose invite ran out unused.
fn dead(db: &Connection, hours: i64, skip: &[String]) -> Res<Vec<String>> {
    let (t, awake, hours) = (now(), number(db, "idle_from")?, hours as f64);
    let mut out: Vec<String> = rows(db, "select * from agents where status='active' and role='agent'", [], Agent::from_row)?
        .into_iter()
        .filter(|a| !skip.contains(&a.name) && life(a).0.max(awake) < t - hours * DEAD as f64 * 3600.0)
        .map(|a| a.name)
        .collect();
    let sql = "select name from agents a where status='invited' and exists(select 1 from invites where name=a.name)
      and not exists(select 1 from invites where name=a.name and expires>?)";
    out.extend(rows(db, sql, [t - hours * 3600.0], |r| r.get::<_, String>(0))?);
    Ok(out)
}

/// The page runs this once a minute. Time in which this computer slept is not silence of an agent.
pub fn sweep(db: &Connection, skip: &[String]) -> Res<Vec<String>> {
    let (t, hours) = (now(), idle_hours(db)?);
    write(db, |db| {
        if t - number(db, "idle_at")? > 600.0 {
            set_option(db, "idle_from", &t.to_string())?;
        }
        set_option(db, "idle_at", &t.to_string())
    })?;
    let silent = |db: &Connection| -> Res<Vec<String>> { Ok(idle(db, skip)?.into_iter().filter(|(_, s)| *s < t - hours as f64 * 3600.0).map(|x| x.0).collect()) };
    if hours == 0 || (silent(db)?.is_empty() && dead(db, hours, skip)?.is_empty()) {
        return Ok(vec![]);
    }
    write(db, |db| {
        let mut gone = silent(db)?;
        let lost: Vec<String> = dead(db, hours, skip)?.into_iter().filter(|n| !gone.contains(n)).collect();
        for n in gone.iter().chain(&lost) {
            remove(db, "system", n)?;
        }
        if let Some(m) = master(db)? {
            if !lost.is_empty() {
                let text = format!("Removed, because dead (silent for {} hours, or the invite was never used): {}. Their open work is free on the board: cowtree chat tasks", hours * DEAD, lost.join(", "));
                tell(db, "system", &m.name, &text)?;
            }
            if !gone.is_empty() {
                let text = format!("Removed, because free and silent for {hours} hours: {}. To bring one back: cowtree chat invite <name>", gone.join(", "));
                tell(db, "system", &m.name, &text)?;
            }
        }
        gone.extend(lost);
        Ok(gone)
    })
}

// --- signs of life, and the switch ---

/// Folders in `dir` that a shell shows for `dir/*`, with a name that starts with `start`.
fn folders(dir: &Path, start: &str) -> Vec<PathBuf> {
    let names = fs::read_dir(dir).into_iter().flatten().flatten().filter(|e| {
        let n = e.file_name().to_string_lossy().into_owned();
        n.starts_with(start) && (!n.starts_with('.') || start.starts_with('.'))
    });
    names.map(|e| e.path()).filter(|p| p.is_dir()).collect()
}

/// The folders in which Claude Code keeps its sessions.
pub fn claude_roots() -> BTreeSet<PathBuf> {
    let home = real_home();
    let more = folders(&home, ".claude-");
    let mut roots = BTreeSet::from([env("CLAUDE_CONFIG_DIR").map_or_else(|| home.join(".claude"), PathBuf::from)]);
    roots.extend(more.iter().flat_map(|m| folders(m, "")));
    roots.extend(more);
    roots
}

/// A log can hold half of an emoji as `\ud83d`; Python reads that, serde does not.
pub fn loads(raw: &[u8]) -> Option<Value> {
    static HALF: LazyLock<Regex> = LazyLock::new(|| pattern(r"\\\\|\\u[dD][89abAB][0-9a-fA-F]{2}\\u[dD][c-fC-F][0-9a-fA-F]{2}|\\u[dD][89a-fA-F][0-9a-fA-F]{2}"));
    if let Ok(v) = serde_json::from_slice(raw) {
        return Some(v);
    }
    let text = std::str::from_utf8(raw).ok().filter(|t| t.contains("\\u"))?;
    serde_json::from_str(&HALF.replace_all(text, |c: &regex::Captures| if c[0].len() == 6 { "\\ufffd".into() } else { c[0].to_string() })).ok()
}

fn truthy(v: Option<&Value>) -> bool {
    !matches!(v, None | Some(Value::Null | Value::Bool(false))) && v != Some(&json!("")) && v != Some(&json!(0))
}

/// Seconds since 1970 of an ISO time; without a zone it is local time.
pub fn iso_time(s: &str) -> Option<f64> {
    if let Ok(d) = chrono::DateTime::parse_from_rfc3339(s) {
        return Some(d.timestamp_micros() as f64 / 1e6);
    }
    let d: chrono::NaiveDateTime = s.replace(' ', "T").parse().ok()?;
    Some(d.and_local_timezone(chrono::Local).earliest()?.timestamp_micros() as f64 / 1e6)
}

/// When the model of a Claude Code session last wrote, which model, and if a tool runs now. Errors such as a usage limit do not count.
pub fn last_turn(session: &str) -> (f64, String, bool) {
    static SESSION: LazyLock<Regex> = LazyLock::new(|| pattern(r"^[A-Za-z0-9-]{8,64}$"));
    let none = (0.0, String::new(), false);
    if !SESSION.is_match(session) {
        return none;
    }
    let name = format!("{session}.jsonl");
    let logs = claude_roots().into_iter().flat_map(|r| folders(&r.join("projects"), "")).map(|p| p.join(&name));
    let newest = logs.filter_map(|f| fs::metadata(&f).and_then(|m| m.modified()).ok().map(|t| (t, f))).max();
    let Some(lines) = newest.and_then(|(_, f)| tail(&f, 1 << 20).ok()) else { return none };
    let mut answered = false;
    for l in lines.split(|b| *b == b'\n').rev() {
        let Some(d) = loads(l) else { continue };
        let Some(m) = d.get("message").filter(|m| m.is_object()) else { continue };
        if truthy(d.get("isSidechain")) {
            continue;
        }
        let kind = d.get("type").and_then(Value::as_str);
        answered |= kind == Some("user");
        if kind != Some("assistant") {
            continue;
        }
        let model = m.get("model").and_then(Value::as_str);
        let Some(model) = model.filter(|m| *m != "<synthetic>" && !truthy(d.get("isApiErrorMessage"))) else {
            answered = true;
            continue;
        };
        return match d.get("timestamp").and_then(Value::as_str).and_then(iso_time) {
            Some(t) => (t, model.into(), m.get("stop_reason").and_then(Value::as_str) == Some("tool_use") && !answered),
            None => (0.0, model.into(), false),
        };
    }
    none
}
/// The last n bytes of a file.
pub fn tail(path: &Path, n: u64) -> std::io::Result<Vec<u8>> {
    let mut h = fs::File::open(path)?;
    let size = h.metadata()?.len();
    h.seek(SeekFrom::Start(size.saturating_sub(n)))?;
    let mut out = Vec::new();
    h.read_to_end(&mut out)?;
    Ok(out)
}

/// The last sign of an agent, its model, and if a tool of it runs now.
pub fn life(a: &Agent) -> (f64, String, bool) {
    let (t, model, busy) = last_turn(&a.session);
    (t.max(a.seen.unwrap_or(0.0)), if model.is_empty() { a.model.clone() } else { model }, busy)
}

/// Smaller is more capable: the place of its family in `ranks`, then the higher version.
fn rank(ranks: &str, model: &str) -> (usize, i64, i64) {
    let low = model.to_lowercase();
    let place = ranks.split(',').position(|f| low.contains(f)).unwrap_or(ranks.split(',').count());
    let mut v = model.split(|c: char| !c.is_ascii_digit()).filter(|n| (1..=2).contains(&n.len())).filter_map(|n| n.parse::<i64>().ok());
    (place, -v.next().unwrap_or(0), -v.next().unwrap_or(0))
}
pub fn ranks(db: &Connection) -> Res<String> {
    Ok(Some(option(db, "ranks")?).filter(|r| !r.is_empty()).unwrap_or_else(|| RANKS.into()))
}

pub fn candidates(db: &Connection, old: &str, tried: &[String]) -> Res<Vec<String>> {
    let (ranks, deputies, near) = (ranks(db)?, option(db, "deputies")?, now() - NEAR);
    let mut out = vec![];
    for a in rows(db, "select * from agents where status='active' and key_hash is not null and tool<>'files' and own='' and name<>?", [old], Agent::from_row)? {
        let (t, model, _) = life(&a);
        if tried.contains(&a.name) || t < near {
            continue;
        }
        let place = deputies.split(',').position(|d| d == a.name).unwrap_or(99);
        out.push(((rank(&ranks, &model), place, a.role != "lead"), -t, a.name));
    }
    out.sort_by(|a, b| a.0.cmp(&b.0).then(a.1.total_cmp(&b.1)).then(a.2.cmp(&b.2)));
    Ok(out.into_iter().map(|x| x.2).collect())
}

/// Somebody waits for the master: a message it has not read, an open question, or, since its last sign of life, work to check or an agent with nothing to do.
fn needed(db: &Connection, name: &str, last: f64) -> Res<bool> {
    let sql = "select 1 where exists(select 1 from messages m where recipient=:n and sender<>'system' and (ask=1 and closed=0 or not exists(select 1 from reads r where r.msg=m.id and r.agent=:n)))
      or exists(select 1 from tasks t join task_log l on l.task=t.id where t.status='done' and t.agent<>:n and l.actor=t.agent and l.at>:last)
      or exists(select 1 from agents a where a.status='active' and a.role<>'master' and a.seen>:last and not exists(select 1 from tasks t where t.agent=a.name and t.status<>'accepted'))";
    exists(db, sql, named_params! {":n": name, ":last": last})
}

/// The switch at work, as JSON in the settings.
#[derive(Debug, Clone, Default)]
pub struct Switch {
    pub old: String,
    pub since: f64,
    pub pings: i64,
    pub at: f64,
    pub tried: Vec<String>,
    pub offer: String,
}
pub fn switch(db: &Connection) -> Res<Option<Switch>> {
    let text = option(db, "switch")?;
    if text.is_empty() {
        return Ok(None);
    }
    let v: Value = serde_json::from_str(&text).map_err(|e| Error::Failed(format!("the setting switch is not readable: {e}")))?;
    if v.as_object().is_none_or(|o| o.is_empty()) {
        return Ok(None);
    }
    let word = |k: &str| v[k].as_str().unwrap_or_default().to_string();
    let num = |k: &str| v[k].as_f64().unwrap_or_default();
    let tried = v["tried"].as_array().into_iter().flatten().filter_map(|x| x.as_str().map(Into::into)).collect();
    Ok(Some(Switch { old: word("old"), since: num("since"), pings: num("pings") as i64, at: num("at"), tried, offer: word("offer") }))
}
impl Switch {
    /// Its master is not the master any more, or gave a sign of life.
    pub fn over(&self, m: &Agent) -> bool {
        self.old != m.name || life(m).0 > self.since
    }
}

/// The person picked this master on the page, so the program never offers the role to another agent.
fn chosen(db: &Connection, name: &str) -> Res<bool> {
    let last: Option<String> = one(db, "select target from events where action='role master' and actor='user' order by id desc limit 1", [], |r| r.get(0))?;
    Ok(last.as_deref() == Some(name))
}

/// The chosen master is silent and somebody waits: the time of its last sign, when the person was not told about this silence.
fn untold(db: &Connection, m: &Agent) -> Res<Option<f64>> {
    let t = now();
    if m.seen.unwrap_or(0.0) > t - SILENT { return Ok(None) }
    let (last, _, busy) = life(m);
    if last > t - if busy { BUSY } else { SILENT } || number(db, "chosen_told")? >= last || !needed(db, &m.name, last)? { return Ok(None) }
    Ok(Some(last))
}

/// What the switch must act on now, read without a lock.
fn due(db: &Connection) -> Res<Option<(f64, Agent, Option<Switch>)>> {
    let Some(m) = master(db)? else { return Ok(None) };
    if !option(db, "switch_off")?.is_empty() {
        return Ok(None);
    }
    let t = now();
    if chosen(db, &m.name)? {
        return Ok((switch(db)?.is_some() || untold(db, &m)?.is_some()).then_some((t, m, None)));
    }
    if let Some(s) = switch(db)? {
        let wait = if s.offer.is_empty() { GAP } else { OFFER };
        let act = s.over(&m) || (s.offer != "all" && t - s.at >= wait);
        return Ok(act.then_some((t, m, Some(s))));
    }
    if m.seen.unwrap_or(0.0) > t - SILENT {
        return Ok(None);
    }
    let (last, _, busy) = life(&m);
    if last > t - if busy { BUSY } else { SILENT } || !needed(db, &m.name, last)? || candidates(db, &m.name, &[])?.is_empty() {
        return Ok(None);
    }
    Ok(Some((t, m, None)))
}

/// One step of the switch; true when something changed. The page runs it all the time, and every chat command runs it once.
pub fn tick(db: &Connection) -> Res<bool> {
    if due(db)?.is_none() {
        return Ok(false);
    }
    write(db, |db| {
        let Some((t, m, s)) = due(db)? else { return Ok(false) };
        if chosen(db, &m.name)? {
            set_option(db, "switch", "")?;
            if let Some(last) = untold(db, &m)? {
                set_option(db, "chosen_told", &last.to_string())?;
                event(db, "system", "master is silent", &m.name)?;
                tell(db, "system", "user", &format!("The master {} does not answer and agents wait. It stays master until you pick another one at the top of the page.", m.name))?;
            }
            return Ok(true);
        }
        if let Some(s) = s.as_ref().filter(|s| s.over(&m)) {
            set_option(db, "switch", "")?;
            if s.old == m.name {
                event(db, &m.name, "answered the ping", "switch")?;
                if !s.offer.is_empty() && s.offer != "all" {
                    tell(db, "system", &s.offer, &format!("The master {} is back. You do not take the role.", m.name))?;
                }
            }
            return Ok(true);
        }
        let mut s = match s {
            Some(s) => s,
            None => {
                event(db, "system", "pings the silent master", &m.name)?;
                Switch { old: m.name.clone(), since: t, ..Default::default() }
            }
        };
        s.at = t;
        if s.pings < PINGS {
            s.pings += 1;
            let sql = "select 1 from messages m where sender='system' and recipient=? and at>=? and not exists(select 1 from reads r where r.msg=m.id)";
            if !exists(db, sql, params![m.name, s.since])? {
                let text = format!("PING {} of {PINGS}. Agents wait for you. Run now: cowtree chat start. Without an answer within a minute another agent becomes the master.", s.pings);
                tell(db, "system", &m.name, &text)?;
            }
        } else {
            let best = candidates(db, &m.name, &s.tried)?.into_iter().next();
            let how = if best.is_some() { "Take its role now: cowtree chat takeover" } else { "The first agent that runs this becomes the master: cowtree chat takeover" };
            s.offer = best.clone().unwrap_or_else(|| "all".into());
            s.tried.extend(best);
            event(db, "system", "offers the master role", &s.offer)?;
            tell(db, "system", &s.offer, &format!("The master {} does not answer. {how}", m.name))?;
        }
        let v = json!({"old": s.old, "since": s.since, "pings": s.pings, "at": s.at, "tried": s.tried, "offer": s.offer});
        set_option(db, "switch", &dumps(&v))?;
        Ok(true)
    })
}

// --- agents that can only read and write files ---

pub const UNREAD: &str = "sender<>:n and (recipient=:n or (recipient='all' and id>:s) or (recipient like '#%' and id>:s and recipient in (select '#'||lower(substr(product,1,instr(replace(replace(replace(product,'-',' '),'_',' '),'.',' ')||' ',' ')-1)) from tasks where agent=:n and product<>'' and status<>'accepted' union select '#'||case when project<>'' then project else substr(name,1,instr(name||'-','-')-1) end from agents where name=:n union select recipient from messages where sender=:n and recipient like '#%'))) and m.options<>'[\"card\"]' and not exists(select 1 from reads r where r.msg=m.id and r.agent=:n)";

pub fn mark_read(db: &Connection, name: &str, msgs: &[Msg]) -> Res<()> {
    for m in msgs {
        db.execute("insert or ignore into reads values(?,?,?)", params![m.id, name, now()])?;
    }
    Ok(())
}

/// The (name, text) parts of an out.md: a part starts with @name at the start of a line and runs to the next such line.
fn parts(new: &str) -> Vec<(String, String)> {
    static HEAD: LazyLock<Regex> = LazyLock::new(|| pattern(r"(?m)^@([A-Za-z0-9-]+)[ :]+"));
    let heads: Vec<_> = HEAD.captures_iter(new).filter_map(|c| c.get(0).map(|g| (g.start(), g.end(), c[1].to_string()))).collect();
    let ends = heads.iter().skip(1).map(|h| h.0).chain([new.len()]);
    heads.iter().zip(ends).map(|((_, from, name), to)| (name.clone(), new[*from..to].to_string())).collect()
}

fn from_file(db: &Connection, who: &Agent, to: &str, text: &str) -> Res<String> {
    static ANSWER: LazyLock<Regex> = LazyLock::new(|| pattern(r"^#(\d+)[:,]?\s+"));
    let text = body(text)?;
    if to.to_lowercase() == "user" {
        let id = match ANSWER.captures(&text) {
            Some(c) => {
                let Ok(n) = c[1].parse() else { return refused(format!("no message #{} for you", &c[1])) };
                answer_person(db, who, &visible(db, who, n)?, &text[c[0].len()..])?
            }
            None => post(db, &who.name, "user", &text, true, None, &[])?,
        };
        return Ok(format!("sent #{id} to user"));
    }
    let to = known(db, to)?.name;
    if to == who.name {
        return refused("this is you");
    }
    Ok(format!("sent #{} to {to}", tell(db, &who.name, &to, &text)?))
}

/// Moves messages between the hub and the folders of agents that can only read and write files.
pub fn fileboxes(db: &Connection) -> Res<()> {
    for (key, value) in rows(db, "select key, value from settings where key like 'filebox:%'", [], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))? {
        let name = key.strip_prefix("filebox:").unwrap_or(&key);
        let v: Value = serde_json::from_str(&value).map_err(|e| Error::Failed(format!("the setting {key} is not readable: {e}")))?;
        let (dir, mut at) = (PathBuf::from(v["dir"].as_str().unwrap_or_default()), v["at"].as_u64().unwrap_or(0));
        let out = dir.join("out.md");
        let Ok(st) = fs::metadata(&out) else { continue };
        let age = st.modified()?.elapsed().map_or(0.0, |d| d.as_secs_f64());
        write(db, |db| {
            let Some(who) = one(db, "select * from agents where name=? and status='active'", [name], Agent::from_row)? else { return Ok(()) };
            let mut notes = vec![];
            at = at.min(st.len());
            if st.len() > at && age > 1.0 {
                let mut h = fs::File::open(&out)?;
                h.seek(SeekFrom::Start(at))?;
                let mut new = Vec::new();
                h.take(st.len() - at).read_to_end(&mut new)?;
                db.execute("update agents set seen=? where name=?", params![now(), name])?;
                for (to, text) in parts(&String::from_utf8_lossy(&new)) {
                    match from_file(db, &who, &to, &text) {
                        Ok(said) => notes.push(said),
                        Err(Error::Refused(e)) => notes.push(format!("NOT SENT to {to}: {e}")),
                        Err(e) => return Err(e),
                    }
                }
                db.execute("update settings set value=? where key=?", [&dumps(&json!({"dir": v["dir"], "at": st.len()})), &key])?;
            }
            let msgs = rows(db, &format!("select * from messages m where {UNREAD} order by id limit 50"), named_params! {":n": name, ":s": who.since}, Msg::from_row)?;
            if msgs.is_empty() && notes.is_empty() {
                return Ok(());
            }
            let roles = roles_of(db)?;
            notes.extend(msgs.iter().map(|m| show_msg(m, &roles)));
            let text: String = notes.iter().map(|x| format!("{x}\n\n")).collect();
            fs::OpenOptions::new().append(true).create(true).mode(0o600).open(dir.join("in.md"))?.write_all(text.as_bytes())?;
            mark_read(db, name, &msgs)
        })?;
    }
    Ok(())
}
