//! The live page: a small HTTP server for this machine only.
use crate::board::{self, rows, text, truthy, words};
use crate::hub::{self, Error, Res, refused};
use crate::pulls;
use crate::usage;
use crate::wake;
use chrono::{DateTime, Datelike, Days, Local, NaiveDate, NaiveDateTime, NaiveTime};
use regex::Regex;
use rusqlite::{Connection, OptionalExtension, params, params_from_iter};
use serde_json::{Map, Value, json};
use sha2::{Digest, Sha256};
use std::collections::{HashMap, HashSet};
use std::fs::File;
use std::io::{self, Read, Write};
use std::net::{Ipv4Addr, Shutdown, TcpListener, TcpStream};
use std::os::unix::fs::OpenOptionsExt;
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicU16, AtomicUsize, Ordering};
use std::sync::{Arc, Condvar, LazyLock, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

const PORT: u16 = 8377;
const ACTIVE: f64 = 300.0;
const SESSION_SECONDS: i64 = 180 * 86400;
const MAX_HEAD: usize = 32 << 10;
const MAX_BODY: usize = 20_000;
const MAX_DRAFT: usize = 200_000;
const MAX_FILE: u64 = 40 << 20;
const MAX_CLIENTS: usize = 256;
const MAX_PHONES: usize = 16;
const IDLE: Duration = Duration::from_secs(120);
const SLOW: Duration = Duration::from_secs(20);

fn held<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

/// JSON as Python writes it: a space after `,` and `:`, and only ASCII.
pub fn dumps(v: &Value) -> String {
    let mut out = String::new();
    dump(v, &mut out);
    out
}

fn dump(v: &Value, out: &mut String) {
    match v {
        Value::Array(a) => {
            out.push('[');
            for (i, x) in a.iter().enumerate() {
                if i > 0 { out.push_str(", ") }
                dump(x, out);
            }
            out.push(']');
        }
        Value::Object(o) => {
            out.push('{');
            for (i, (k, x)) in o.iter().enumerate() {
                if i > 0 { out.push_str(", ") }
                dump_text(k, out);
                out.push_str(": ");
                dump(x, out);
            }
            out.push('}');
        }
        Value::String(s) => dump_text(s, out),
        other => out.push_str(&other.to_string()),
    }
}

fn dump_text(s: &str, out: &mut String) {
    out.push('"');
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            ' '..='~' => out.push(c),
            _ => c.encode_utf16(&mut [0; 2]).iter().for_each(|u| out.push_str(&format!("\\u{u:04x}"))),
        }
    }
    out.push('"');
}

// --- start and stop ---

/// The running server holds this lock; None means that it runs already.
fn lock() -> Res<Option<File>> {
    let f = File::options().read(true).append(true).create(true).mode(0o600).open(hub::hub_dir().join("web.lock"))?;
    match f.try_lock() {
        Ok(()) => Ok(Some(f)),
        Err(std::fs::TryLockError::WouldBlock) => Ok(None),
        Err(std::fs::TryLockError::Error(e)) => Err(e.into()),
    }
}

pub fn running() -> Res<bool> {
    Ok(lock()?.is_none())
}

fn small_env(cmd: &mut Command, names: &[&str]) -> Res<()> {
    cmd.env_clear().current_dir("/").env("COWTREE_HUB", std::path::absolute(hub::hub_dir())?);
    for n in names {
        if let Some(v) = std::env::var_os(n) { cmd.env(n, v); }
    }
    Ok(())
}

fn spawn() -> Res<()> {
    let log = File::options().write(true).create(true).truncate(true).mode(0o600).open(hub::hub_dir().join("web.log"))?;
    let mut cmd = Command::new(std::env::current_exe()?);
    cmd.arg("serve").stdin(Stdio::null()).stdout(log.try_clone()?).stderr(log);
    small_env(&mut cmd, &["PATH", "HOME", "LANG", "XDG_DATA_HOME", "CLAUDE_CONFIG_DIR", "COWTREE_QUEUE_PAUSE", "COWTREE_SWEEP_PAUSE", "COWTREE_WATCH_PAUSE", "COWTREE_TEST_PAUSE", "SHELL", "USER", "LOGNAME", "TMPDIR", "COWTREE_WAKE", "COWTREE_WAKE_PAUSE", "COWTREE_NOTIFY", "COWTREE_DESIGN", "COWTREE_DESIGN_PORT", "COWTREE_PHONE_HOST"])?;
    // SAFETY: setsid is safe to call between fork and exec.
    unsafe {
        cmd.pre_exec(|| if libc::setsid() < 0 { Err(io::Error::last_os_error()) } else { Ok(()) });
    }
    cmd.spawn()?;
    Ok(())
}

/// Starts the page again when it was switched on and is not running, for example after a restart of the machine.
pub fn up(db: &Connection) -> Res<()> {
    if !hub::option(db, "web_port")?.is_empty() && !running()? { spawn()? }
    Ok(())
}

/// Starts the page and gives its address.
pub fn start(db: &Connection, port: Option<u16>) -> Res<String> {
    let (port, old) = (port.filter(|p| *p != 0), hub::option(db, "web_port")?.parse::<u16>().ok());
    if port.is_some() && old.is_some() && port != old { stop(db)? }
    let port = port.or(old).unwrap_or(PORT).to_string();
    hub::set_option(db, "web_port", &port)?;
    if !running()? {
        hub::set_option(db, "web_ready", "")?;
        spawn()?;
    }
    for _ in 0..50 {
        if running()? && hub::option(db, "web_ready")? == port { return Ok(format!("http://127.0.0.1:{port}")) }
        std::thread::sleep(Duration::from_millis(100));
    }
    let log = std::fs::read_to_string(hub::hub_dir().join("web.log")).unwrap_or_default();
    refused(format!("the page did not start. {}", log.trim().lines().last().unwrap_or("Try again")))
}

pub fn stop(db: &Connection) -> Res<()> {
    hub::set_option(db, "web_port", "")?;
    for _ in 0..50 {
        if !running()? { return Ok(()) }
        std::thread::sleep(Duration::from_millis(100));
    }
    refused("the page did not stop")
}

/// `cowtree-core serve`: runs the page until it is switched off.
pub fn serve() -> i32 {
    // SAFETY: umask only sets the mode of new files.
    unsafe { libc::umask(0o077) };
    match serving() {
        Ok(()) => 0,
        Err(e) => {
            eprintln!("{e}");
            1
        }
    }
}

/// After an update the new program takes the place of this one, so the page is back at once. Port and lock close with the old one.
fn renew(db: &Connection, port: &str, exe: &Path, built: Option<f64>) -> Res<()> {
    let mut last = board::mtime(exe);
    if last == built || hub::option(db, "web_port")? != port { return Ok(()) }
    // The file may still be written.
    for _ in 0..30 {
        std::thread::sleep(Duration::from_secs(1));
        let now = board::mtime(exe);
        if now.is_some() && now == last {
            keep_tickets()?;
            return Err(Command::new(exe).arg("serve").exec().into());
        }
        last = now;
    }
    Ok(())
}

/// Seconds between two looks of the merge queue or of the waker; the tests make them short.
fn pause(name: &str, usual: u64) -> u64 {
    std::env::var(name).ok().and_then(|v| v.parse().ok()).filter(|n| *n > 0).unwrap_or(usual)
}

fn serving() -> Res<()> {
    let mut mine = lock()?;
    // Another command may hold the lock for a moment, only to see if the page runs.
    for _ in 0..5 {
        if mine.is_some() { break }
        std::thread::sleep(Duration::from_millis(20));
        mine = lock()?;
    }
    if mine.is_none() { return Ok(()) }
    let exe = std::env::current_exe()?;
    let built = board::mtime(&exe);
    let db = hub::connect(false)?;
    let port = hub::option(&db, "web_port")?;
    if port.is_empty() { return Ok(()) }
    hub::set_option(&db, "web_ready", "")?;
    let bound = port.parse::<u16>().map_err(|e| e.to_string()).and_then(|p| {
        TcpListener::bind((Ipv4Addr::LOCALHOST, p)).map(|l| (l, p)).map_err(|e| e.to_string())
    });
    let (listener, number) = match bound {
        Ok(x) => x,
        Err(e) => {
            hub::set_option(&db, "web_port", "")?;
            let why = e.split(" (os error").next().unwrap_or("");
            return refused(format!("port {port} is not free ({why}). Choose one: cowtree chat page --port <number>"));
        }
    };
    hub::set_option(&db, "web_ready", &port)?;
    if let Err(e) = crate::rooms::tag_old(&db) { println!("project tags: {e}") }
    take_tickets();
    let site = Arc::new(Site { port: number, serves: Serves::Hub, exe: exe.clone(), clients: AtomicUsize::new(0) });
    editor_up(number, &exe);
    std::thread::spawn(move || accept(&listener, &site));
    // The merge queue asks GitHub, which is slow, so it has a thread and a connection of its own.
    std::thread::spawn(|| loop {
        if let Err(e) = hub::connect(false).and_then(|db| pulls::step(&db)) { println!("merge queue: {e}") }
        if let Err(e) = hub::connect(false).and_then(|db| board::pulls_refresh(&db)) { println!("pull requests: {e}") }
        if let Err(e) = hub::connect(false).and_then(|db| board::follow(&db)) { println!("cards follow: {e}") }
        std::thread::sleep(Duration::from_secs(pause("COWTREE_QUEUE_PAUSE", 15)));
    });
    std::thread::spawn(|| loop {
        if let Err(e) = hub::connect(false).and_then(|db| crate::suite::step(&db)) { println!("tests: {e}") }
        std::thread::sleep(Duration::from_secs(pause("COWTREE_TEST_PAUSE", 2)));
    });
    std::thread::spawn(|| loop {
        if let Err(e) = hub::connect(false).and_then(|db| crate::backup::step(&db)) { println!("papers backup: {e}") }
        std::thread::sleep(Duration::from_secs(60));
    });
    std::thread::spawn(|| loop {
        if let Err(e) = hub::connect(false).and_then(|db| crate::runs::step(&db)) { println!("watch list: {e}") }
        std::thread::sleep(Duration::from_secs(pause("COWTREE_WATCH_PAUSE", 30)));
    });
    std::thread::spawn(|| loop {
        std::thread::sleep(Duration::from_secs(pause("COWTREE_WAKE_PAUSE", 60)));
        let now = hub::now();
        let limited: HashSet<String> = held(&LIVE.seen).iter().filter(|(_, (_, end))| end.is_some_and(|e| e > now)).map(|(k, _)| k.clone()).collect();
        if let Err(e) = hub::connect(false).and_then(|db| wake::step(&db, &limited)) { println!("wake: {e}") }
        if let Err(e) = hub::connect(false).and_then(|db| crate::keep::step(&db, &limited)) { println!("keep: {e}") }
    });
    // The watch runs here, so the program ends with it, also when it fails.
    if let Err(e) = watch(&db, &port, &exe, built) { println!("watch: {e}") }
    renew(&db, &port, &exe, built)
}

// --- who is active ---

fn dirs(root: &Path) -> impl Iterator<Item = PathBuf> + use<> {
    std::fs::read_dir(root).into_iter().flatten().flatten().filter(|e| !e.file_name().to_string_lossy().starts_with('.')).map(|e| e.path()).filter(|p| p.is_dir())
}

/// Session ids of Claude Code and when each last wrote; it needs no ping and no tokens.
fn transcripts() -> HashMap<String, (f64, PathBuf)> {
    let (roots, now) = (hub::claude_roots(), hub::now());
    let mut out: HashMap<String, (f64, PathBuf)> = HashMap::new();
    for f in roots.iter().flat_map(|r| dirs(&r.join("projects"))).flat_map(|d| std::fs::read_dir(d).into_iter().flatten().flatten()) {
        let (name, path) = (f.file_name().to_string_lossy().into_owned(), f.path());
        let Some(id) = name.strip_suffix(".jsonl").filter(|n| !n.starts_with('.')) else { continue };
        let Some(t) = board::mtime(&path).filter(|t| now - t < 86400.0) else { continue };
        if out.get(id).is_none_or(|o| o.0 < t) { out.insert(id.into(), (t, path)); }
    }
    out
}

static RESET: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?s)limit.{0,40}resets (?:([A-Z][a-z]{2} [0-9]{1,2})(?:,| at)? )?([0-9]{1,2})(?::([0-9]{2}))?(am|pm)").expect("a fixed pattern"));

/// When the usage limit of a session ends, from its own last words; None when they say nothing of a limit.
pub fn limit_reset(text: &str, at: f64) -> Option<i64> {
    let m = RESET.captures(text)?;
    let was = DateTime::from_timestamp(at as i64, 0)?.with_timezone(&Local).naive_local();
    let hour = m[2].parse::<u32>().ok()? % 12 + if &m[4] == "pm" { 12 } else { 0 };
    let time = NaiveTime::from_hms_opt(hour, m.get(3).map_or(Some(0), |x| x.as_str().parse().ok())?, 0)?;
    let end = if let Some(d) = m.get(1) {
        let day = |year: i32| NaiveDate::parse_from_str(&format!("{} {year}", d.as_str()), "%b %d %Y").ok();
        let end = NaiveDateTime::new(day(was.year())?, time);
        if end < was.checked_sub_days(Days::new(1))? { NaiveDateTime::new(day(was.year() + 1)?, time) } else { end }
    } else {
        let end = NaiveDateTime::new(was.date(), time);
        if end <= was { end.checked_add_days(Days::new(1))? } else { end }
    };
    Some(end.and_local_timezone(Local).earliest()?.timestamp())
}

fn last_words(path: &Path) -> io::Result<String> {
    for line in hub::tail(path, 60_000)?.rsplit(|b| *b == b'\n') {
        let Some(d) = hub::loads(line) else { continue };
        if matches!(d["type"].as_str(), Some("assistant" | "user")) {
            return Ok(if truthy(d.get("isApiErrorMessage")) { d["message"]["content"].to_string() } else { String::new() });
        }
    }
    Ok(String::new())
}

/// By hash of the key: when the session last wrote, and when its usage limit ends.
type Activity = HashMap<String, (f64, Option<f64>)>;

fn activity() -> Activity {
    let mut out = HashMap::new();
    for (session, (t, path)) in transcripts() {
        let name = hub::digest(&format!("CLAUDE_CODE_SESSION_ID:{session}"));
        if let Ok(key) = std::fs::read_to_string(hub::hub_dir().join("keys").join(&name[..32])) {
            let end = last_words(&path).ok().and_then(|w| limit_reset(&w, t));
            out.insert(hub::digest(key.trim()), (t, end.map(|e| e as f64)));
        }
    }
    out
}

/// Tells every open page that something changed.
struct Live {
    version: Mutex<u64>,
    changed: Condvar,
    seen: Mutex<Activity>,
}

static LIVE: LazyLock<Live> = LazyLock::new(|| Live { version: Mutex::new(1), changed: Condvar::new(), seen: Mutex::default() });

impl Live {
    fn bump(&self) {
        *held(&self.version) += 1;
        self.changed.notify_all();
    }

    /// The next version after `last`, or the same one after 15 seconds.
    fn next(&self, last: u64) -> u64 {
        let v = held(&self.version);
        *self.changed.wait_timeout_while(v, Duration::from_secs(15), |v| *v == last).unwrap_or_else(PoisonError::into_inner).0
    }
}

fn watch(db: &Connection, port: &str, exe: &Path, built: Option<f64>) -> Res<()> {
    let every = |last: &mut Option<Instant>, seconds: f64| {
        let due = last.is_none_or(|t| t.elapsed().as_secs_f64() > seconds);
        if due { *last = Some(Instant::now()) }
        due
    };
    let on = |s: &Activity| -> HashSet<(String, Option<i64>)> {
        let now = hub::now();
        s.iter().filter(|(_, (t, end))| end.is_some() || now - t < ACTIVE).map(|(k, (_, end))| (k.clone(), end.map(|e| e as i64))).collect()
    };
    let (mut last, mut checked, mut boxes, mut ticked, mut swept) = (None, None, None, None, None);
    loop {
        let version: i64 = db.query_row("pragma data_version", [], |r| r.get(0))?;
        if hub::option(db, "web_port")? != port || !hub::hub_dir().join("hub.db").exists() { return Ok(()) }
        let mut changed = last.replace(version) != Some(version);
        if every(&mut checked, 15.0) {
            if board::mtime(exe) != built { return Ok(()) }
            let seen = activity();
            let old = std::mem::replace(&mut *held(&LIVE.seen), seen.clone());
            changed |= on(&seen) != on(&old);
        }
        if changed { LIVE.bump() }
        if every(&mut boxes, 1.5) { hub::fileboxes(db)? }
        if every(&mut ticked, 3.0) && (hub::tick(db)? | crate::locks::tick(db)?) { LIVE.bump() }
        if every(&mut swept, 60.0) {
            let now = hub::now();
            let limited: HashSet<String> = held(&LIVE.seen).iter().filter(|(_, (_, end))| end.is_some_and(|e| e > now)).map(|(k, _)| k.clone()).collect();
            let skip: Vec<String> = rows(db, "select name, key_hash from agents", [])?.iter().filter(|r| limited.contains(text(r, "key_hash"))).map(|r| text(r, "name").into()).collect();
            if !hub::sweep(db, &skip)?.is_empty() { LIVE.bump() }
        }
        std::thread::sleep(Duration::from_millis(500));
    }
}

// --- what the page shows ---

fn options(list: &mut [Map<String, Value>]) {
    for m in list {
        let o = serde_json::from_str(text(m, "options")).unwrap_or_else(|_| json!([]));
        m.insert("options".into(), o);
        let pin = m.shift_remove("pin").and_then(|p| serde_json::from_str::<Value>(p.as_str()?).ok());
        if let Some(p) = pin { m.insert("pin".into(), p); }
    }
}

fn state(db: &Connection) -> Res<Value> {
    let (now, score) = (hub::now(), hub::scores(db)?);
    let mut agents = rows(db, "select rowid n, name, alias, role, tool, model, status, seen, key_hash, grants, own from agents where status<>'removed' order by role<>'master', role<>'lead', name", [])?;
    {
        let live = held(&LIVE.seen);
        for a in &mut agents {
            let key = a.shift_remove("key_hash");
            let name = text(a, "name").to_string();
            if let Some((project, why)) = crate::rooms::of_seat(db, &name)? {
                a.insert("project".into(), project.into());
                a.insert("project_by".into(), why.into());
            }
            let (wrote, end) = key.as_ref().and_then(Value::as_str).and_then(|k| live.get(k)).copied().unwrap_or((0.0, None));
            let seen = a["seen"].as_f64().unwrap_or(0.0).max(wrote);
            let s = score.get(text(a, "name")).cloned().unwrap_or_default();
            let active = text(a, "status") == "active" && seen > 0.0 && now - seen < ACTIVE;
            a.insert("seen".into(), if seen > 0.0 { seen.into() } else { Value::Null });
            a.insert("limit".into(), end.filter(|e| *e > now).into());
            a.insert("active".into(), active.into());
            a.insert("points".into(), s.points.into());
            a.insert("false".into(), s.false_proof.into());
            a.insert("honest".into(), s.honest.into());
            a.insert("first".into(), s.first.into());
        }
    }
    let mut messages = rows(db, "select m.*, exists(select 1 from reads r where r.msg=m.id) read from messages m where id>(select coalesce(max(id),0)-400 from messages)
      or id in (select id from messages where recipient='user' and ask=0 order by id desc limit 100)
      or id in (select id from (select id, row_number() over (partition by project order by id desc) n from messages where project<>'') where n<=150) order by id", [])?;
    options(&mut messages);
    let mut asks = rows(db, "select id, sender agent, text, options, at from messages where recipient='user' and ask=1 and closed=0 order by id", [])?;
    options(&mut asks);
    let (mut past, work): (Vec<Value>, Vec<Value>) = board::tasks(db)?.into_iter().partition(|t| t["status"] == "accepted");
    let last = |t: &Value| t["log"].as_array().and_then(|l| l.last()).unwrap_or(t)["at"].as_f64().unwrap_or(0.0);
    past.sort_by(|a, b| last(b).total_cmp(&last(a)));
    past.truncate(100);
    let mut switch: Map<String, Value> = serde_json::from_str(&hub::option(db, "switch")?).unwrap_or_default();
    switch.retain(|k, _| k == "pings" || k == "offer");
    let mut mocks = rows(db, "select id, agent, title, path, token, status, version, at from mocks order by status<>'open', id desc", [])?;
    for m in &mut mocks {
        let path = m.shift_remove("path").unwrap_or_default();
        m.insert("file".into(), path.as_str().unwrap_or("").rsplit('/').next().into());
        if !Path::new(path.as_str().unwrap_or("")).is_file() { m.insert("gone".into(), true.into()); }
        m.insert("product".into(), crate::mocks::product(path.as_str().unwrap_or("")).into());
        crate::mocks::fill(db, m)?;
    }
    let total: i64 = db.query_row("select count(*) from messages", [], |r| r.get(0))?;
    let queue = pulls::list(db)?;
    let merged_by = pulls::merged_by(db)?;
    let mut out = json!({"now": now, "version": crate::care::VERSION, "asks": asks, "health": hub::option(db, "health_at")?.parse().unwrap_or(0.0), "idle": hub::idle_hours(db)?,
        "requests": rows(db, "select id, agent, what text, at from approvals where status='open' order by id", [])?,
        "answered": rows(db, "select id, agent, what text, status, at from approvals where status<>'open' order by id desc limit 30", [])?,
        "work": work, "past": past, "stages": board::STAGES, "switch": switch, "agents": agents, "messages": messages, "total": total,
        "notes": rows(db, "select id, kind, topic, text, author, at from notes where replaced_by is null order by id desc", [])?,
        "mocks": mocks,
        "locks": rows(db, "select * from locks where until>? order by path", [now])?,
        "runs": rows(db, "select agent, term, command, rc, at from term_log order by id desc limit 100", [])?});
    // Only when there is one, so that a hub without a queue answers as before.
    if !queue.is_empty() { out["queue"] = queue.into() }
    let queues = pulls::repos(db)?;
    if !queues.is_empty() { out["queues"] = queues.into() }
    let watches = crate::runs::list(db)?;
    if !watches.is_empty() { out["watches"] = watches.into() }
    let wakes = wake::list(db)?;
    if !wakes.is_empty() { out["wakes"] = wakes.into() }
    if !hub::self_join(db)? { out["self_join_off"] = true.into() }
    if let Some(last) = crate::backup::last(db)? { out["backup"] = last }
    if wake::stopped(db)? { out["wake_stopped"] = true.into() }
    if let Some(at) = crate::care::stopped_at(db)? { out["stopped"] = json!(at) }
    let picked = hub::option(db, "deputies")?;
    if let Some(first) = picked.split(',').find(|n| !n.is_empty()) { out["standin"] = first.into() }
    let ownerless = crate::care::ownerless(db)?;
    if !ownerless.is_empty() { out["ownerless"] = ownerless.into() }
    out["merged_by"] = merged_by;
    let projects = crate::rooms::list(db)?;
    if !projects.is_empty() { out["projects"] = projects.into() }
    let mut q = db.prepare("select name, session from agents where status='active' and session<>''")?;
    let sessions: Vec<(String, String)> = q.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?.collect::<Result<_, _>>()?;
    let today = usage::today(&sessions);
    // What the session log says is newer than what the agent once said.
    for a in out["agents"].as_array_mut().into_iter().flatten() {
        if let Some(model) = today.model.get(a["name"].as_str().unwrap_or("")) { a["model"] = model.as_str().into() }
    }
    if !today.tokens.is_empty() { out["tokens"] = today.tokens.into() }
    if !today.models.is_empty() { out["models"] = json!(today.models) }
    if !today.context.is_empty() { out["context"] = today.context.into() }
    if let Some(phone) = crate::phone::state() { out["phone"] = phone }
    let quota = crate::care::quotas(db)?;
    if !quota.is_empty() { out["quota"] = quota.into() }
    Ok(out)
}

fn search(db: &Connection, q: &str) -> Res<Value> {
    let words: Vec<String> = q.split_whitespace().take(8).map(hub::like).collect();
    let mut out = Vec::new();
    if words.is_empty() { return Ok(json!([])) }
    for (kind, col, sql) in [("Memory", "(topic||' '||text)", "select topic||', '||author head, text, at from notes"),
        ("Message", "text", "select '#'||id||' '||sender||' to '||recipient head, text, at from messages"),
        ("Work", "text", "select 'task '||id||' '||agent head, text, at from tasks"),
        ("Old notes", "text", "select source||':'||line head, substr(text,1,1500) text, null at from history")] {
        let cond = vec![format!("{col} like ? escape '\\'"); words.len()].join(" and ");
        for mut r in rows(db, &format!("{sql} where {cond} order by id desc limit 20"), params_from_iter(&words))? {
            r.insert("kind".into(), kind.into());
            out.push(r);
        }
    }
    Ok(json!(out))
}

/// Before the first script of the mock: after <head>, else after the doctype, else first.
fn with_keeper(page: &[u8], script: &str) -> Vec<u8> {
    let lower = page.to_ascii_lowercase();
    let after = |tag: &[u8]| {
        let at = lower.windows(tag.len()).position(|w| w == tag)?;
        Some(at + lower[at..].iter().position(|b| *b == b'>')? + 1)
    };
    let at = after(b"<head>").or_else(|| after(b"<head ")).or_else(|| after(b"<!doctype")).unwrap_or(0);
    [&page[..at], script.as_bytes(), &page[at..]].concat()
}

// --- the person ---

fn same(a: &[u8], b: &[u8]) -> bool {
    a.len() == b.len() && std::hint::black_box(a.iter().zip(b).fold(0, |d, (x, y)| d | (x ^ y))) == 0
}

fn from_hex(s: &str) -> Option<Vec<u8>> {
    (0..s.len()).step_by(2).map(|i| u8::from_str_radix(s.get(i..i + 2)?, 16).ok()).collect()
}

/// Only the person knows the PIN, so an agent does not answer as the user by a plain web request.
struct Guard {
    fails: u32,
    until: Option<Instant>,
}

static GUARD: Mutex<Guard> = Mutex::new(Guard { fails: 0, until: None });

fn sign_in(db: &Connection, pin: &str) -> Answer<String> {
    let mut g = held(&GUARD);
    if g.until.is_some_and(|t| Instant::now() < t) { return Ok(refused("too many wrong PINs. Wait one minute")?) }
    if !pin.chars().all(char::is_numeric) || !(4..=12).contains(&pin.chars().count()) { return Ok(refused("the PIN has 4 to 12 digits")?) }
    let old = hub::option(db, "web_pin")?;
    let salt = if old.is_empty() { hub::token_hex(16) } else { old.split(':').next().unwrap_or("").into() };
    let hash = pbkdf2::pbkdf2_hmac_array::<Sha256, 32>(pin.as_bytes(), &from_hex(&salt).ok_or(Fail::Bad)?, 400_000);
    let new = format!("{salt}:{}", hash.iter().map(|b| format!("{b:02x}")).collect::<String>());
    if !old.is_empty() && !same(old.as_bytes(), new.as_bytes()) {
        g.fails += 1;
        if g.fails >= 5 { *g = Guard { fails: 0, until: Some(Instant::now() + Duration::from_secs(60)) } }
        return Ok(refused("this PIN is wrong")?);
    }
    g.fails = 0;
    let token = hub::token_urlsafe(32);
    hub::write(db, |db| {
        if old.is_empty() {
            hub::set_option(db, "web_pin", &new)?;
            hub::event(db, "user", "set the PIN", "page")?;
        }
        db.execute("delete from web_sessions where at<?", [hub::now() - SESSION_SECONDS as f64])?;
        db.execute("insert into web_sessions values(?,?)", params![hub::digest(&token), hub::now()])?;
        Ok(())
    })?;
    Ok(token)
}

fn known(db: &Connection, token: &str) -> Res<bool> {
    let found = db.query_row("select 1 from web_sessions where token_hash=? and at>?", params![hub::digest(token), hub::now() - SESSION_SECONDS as f64], |_| Ok(())).optional()?;
    Ok(!token.is_empty() && found.is_some())
}

// --- requests ---

enum Fail {
    Hub(Error),
    Bad,
    Gone,
}
type Answer<T> = Result<T, Fail>;

impl From<Error> for Fail {
    fn from(e: Error) -> Self { Fail::Hub(e) }
}
impl From<rusqlite::Error> for Fail {
    fn from(e: rusqlite::Error) -> Self { Fail::Hub(e.into()) }
}
impl From<io::Error> for Fail {
    fn from(_: io::Error) -> Self { Fail::Gone }
}

fn whole(v: Option<&Value>) -> Answer<i64> {
    match v {
        Some(Value::Number(n)) => n.as_i64().or_else(|| n.as_f64().map(|f| f as i64)),
        Some(Value::String(s)) => s.trim().parse().ok(),
        _ => None,
    }.ok_or(Fail::Bad)
}

fn act(db: &Connection, what: &str, d: &Map<String, Value>) -> Answer<String> {
    let num = || whole(d.get("id"));
    let need = |k: &str| d.get(k).map(words).ok_or(Fail::Bad);
    let maybe = |k: &str| d.get(k).filter(|v| truthy(Some(v))).map(words).unwrap_or_default();
    let body = || hub::body(&maybe("text"));
    let note = || if maybe("text").trim().is_empty() { Ok(String::new()) } else { body() };
    Ok(match what {
        "answer" => hub::answer_question(db, num()?, &body()?)?,
        "decide" => {
            let yes = d.get("yes").and_then(Value::as_bool).ok_or(Fail::Bad)?;
            hub::decide(db, num()?, if yes { "approved" } else { "denied" }, &note()?)?
        }
        "say" => {
            let to = need("to")?;
            let mut lines = String::new();
            for f in d.get("files").and_then(Value::as_array).into_iter().flatten().take(crate::files::MAX_FILES) {
                lines += &crate::files::line(f["file"].as_str().unwrap_or(""), f["name"].as_str().unwrap_or(""))?;
            }
            let text = if lines.is_empty() { body()? } else { format!("{}{lines}", note()?).trim_start().to_string() };
            let said = hub::say_to(db, &to, &text, d.get("reply").and_then(Value::as_i64))?;
            // Only the master wakes for this, unless the person ticked "everyone".
            if to == "all" && d.get("everyone") != Some(&Value::Bool(true)) {
                db.execute("update messages set options=? where id=(select max(id) from messages)", [hub::QUIET])?;
            }
            said
        }
        "order" => {
            let (text, to) = (body()?, maybe("to"));
            if hub::only_talk(&text) { hub::say_to(db, if to.is_empty() { "master" } else { &to }, &text, None)? } else { hub::order(db, "user", &text, &to, false)? }
        }
        "invite" => {
            let name = need("name")?.trim().to_lowercase();
            let role = if d.get("lead") == Some(&Value::Bool(true)) { "lead" } else { "" };
            let tool = hub::short(&hub::clean(&maybe("tool")), 20);
            hub::join_text(&name, &hub::invite(db, "user", &name, role, &tool)?.0, &tool)
        }
        "give" => board::give(db, num()?, &need("to")?)?,
        "mock" => hub::mock_say(db, num()?, &need("what")?, &hub::clean(&maybe("text")).trim().chars().take(crate::mocks::MOST_TEXT).collect::<String>())?,
        "remove" => hub::remove(db, "user", &need("name")?)?,
        "alias" => crate::chat::rename(db, &need("name")?, &need("alias")?)?,
        "project" => crate::rooms::link(db, "user", &need("name")?, &maybe("project"))?,
        "confirm" => hub::confirm(db, "user", &need("name")?)?,
        "role" => hub::give_role(db, &need("name")?, &need("role")?)?,
        "stop" => crate::care::set_stop(db, d.get("on").and_then(Value::as_bool).ok_or(Fail::Bad)?)?,
        "standin" => crate::care::set_standin(db, &maybe("name"))?,
        "selfjoin" => hub::set_self_join(db, d.get("on").and_then(Value::as_bool).ok_or(Fail::Bad)?)?,
        "idle" => hub::set_idle(db, "user", whole(d.get("hours"))?)?,
        "move" => {
            let before = if truthy(d.get("before")) { Some(whole(d.get("before"))?) } else { None };
            board::move_task(db, num()?, &need("stage")?, before)?
        }
        "comment" => board::comment(db, num()?, &body()?)?,
        "unwatch" => crate::runs::off(db, "user", true, num()?)?,
        "add" => board::add(db, &body()?, &need("stage")?, &maybe("product"))?,
        "health" => {
            hub::set_option(db, "health_at", &hub::now().to_string())?;
            hub::tell(db, "user", "all", "HEALTH CHECK by the person. Run: cowtree chat start. Your next command counts as your answer. Then go on with your open work.").map(|id| format!("sent #{id} to all"))?
        }
        _ => refused("unknown action")?,
    })
}

enum Serves {
    Hub,
    /// The design editor and its tickets, and nothing of the hub.
    Editor,
    /// The camera of a phone: the only one that the network reaches. It holds the address and the key of its link.
    Phone(Ipv4Addr, String),
}

struct Site {
    port: u16,
    serves: Serves,
    exe: PathBuf,
    clients: AtomicUsize,
}

struct Slot(Arc<Site>);
impl Drop for Slot {
    fn drop(&mut self) { self.0.clients.fetch_sub(1, Ordering::SeqCst); }
}

fn accept(listener: &TcpListener, site: &Arc<Site>) {
    for stream in listener.incoming() {
        let Ok(stream) = stream else {
            std::thread::sleep(Duration::from_millis(100));
            continue;
        };
        serve_one(stream, site, MAX_CLIENTS);
    }
}

fn serve_one(stream: TcpStream, site: &Arc<Site>, most: usize) {
    let count = site.clients.fetch_add(1, Ordering::SeqCst);
    let slot = Slot(site.clone());
    if count >= most { return }
    let _ = std::thread::Builder::new().spawn(move || {
        let _ = Client { site: &slot.0, stream, buf: Vec::new(), head: false, close: false }.talk();
    });
}

/// Serves the link of a phone until it is over, then gives the port back.
fn phone_up(door: crate::phone::Door, exe: &Path) -> Res<()> {
    let crate::phone::Door { listener, ip, key } = door;
    let port = listener.local_addr()?.port();
    let site = Arc::new(Site { port, serves: Serves::Phone(ip, key.clone()), exe: exe.to_path_buf(), clients: AtomicUsize::new(0) });
    std::thread::spawn(move || {
        while crate::phone::live(&key) {
            match listener.accept() {
                Ok((stream, _)) if stream.set_nonblocking(false).is_ok() => serve_one(stream, &site, MAX_PHONES),
                _ => std::thread::sleep(Duration::from_millis(100)),
            }
        }
        LIVE.bump();
    });
    Ok(())
}

struct Request {
    method: String,
    path: String,
    headers: Vec<(String, String)>,
}

impl Request {
    fn header(&self, name: &str) -> &str {
        self.headers.iter().find(|h| h.0.eq_ignore_ascii_case(name)).map_or("", |h| &h.1)
    }

    fn times(&self, name: &str) -> usize {
        self.headers.iter().filter(|h| h.0.eq_ignore_ascii_case(name)).count()
    }

    /// None when it is not plain HTTP/1.
    fn parse(raw: &[u8]) -> Option<(Self, bool)> {
        let raw = String::from_utf8_lossy(raw);
        let mut lines = raw.split('\n').map(|l| l.strip_suffix('\r').unwrap_or(l));
        let mut first = lines.next()?.split(' ');
        let (method, path, version) = (first.next()?, first.next()?, first.next()?);
        if first.next().is_some() || !matches!(version, "HTTP/1.0" | "HTTP/1.1") { return None }
        let mut headers = Vec::new();
        for l in lines.take_while(|l| !l.is_empty()) {
            let (k, v) = l.split_once(':')?;
            if k.is_empty() || !k.bytes().all(|b| b.is_ascii_graphic()) || v.contains(['\r', '\0']) { return None }
            headers.push((k.into(), v.trim().into()));
        }
        Some((Request { method: method.into(), path: path.into(), headers }, version == "HTTP/1.0"))
    }
}

struct Client<'a> {
    site: &'a Site,
    stream: TcpStream,
    buf: Vec<u8>,
    head: bool,
    close: bool,
}

fn error(text: &str) -> Vec<u8> {
    dumps(&json!({"error": text})).into_bytes()
}

impl Client<'_> {
    /// Reads more before the deadline, however slowly the bytes come.
    fn fill(&mut self, deadline: Instant) -> io::Result<()> {
        let left = deadline.saturating_duration_since(Instant::now());
        if left.is_zero() { return Err(io::ErrorKind::TimedOut.into()) }
        self.stream.set_read_timeout(Some(left))?;
        let mut part = [0; 8192];
        let n = self.stream.read(&mut part)?;
        if n == 0 { return Err(io::ErrorKind::UnexpectedEof.into()) }
        self.buf.extend_from_slice(&part[..n]);
        Ok(())
    }

    fn talk(mut self) -> io::Result<()> {
        self.stream.set_nodelay(true)?;
        self.stream.set_write_timeout(Some(SLOW))?;
        while !self.close {
            if self.buf.is_empty() { self.fill(Instant::now() + IDLE)? }
            self.one(Instant::now() + SLOW)?;
        }
        // Bytes that nobody read would reset the connection and could cut the answer.
        let _ = self.stream.shutdown(Shutdown::Write);
        let end = Instant::now() + Duration::from_secs(1);
        self.buf.clear();
        while self.buf.len() < 1 << 20 && self.fill(end).is_ok() {}
        Ok(())
    }

    fn one(&mut self, mut deadline: Instant) -> io::Result<()> {
        self.head = false;
        let end = loop {
            let end = [&b"\r\n\r\n"[..], b"\n\n"].iter().filter_map(|e| self.buf.windows(e.len()).position(|w| w == *e).map(|i| i + e.len())).min();
            if let Some(end) = end { break end }
            if self.buf.len() > MAX_HEAD { return self.reject(431, "too long") }
            self.fill(deadline)?;
        };
        let raw: Vec<u8> = self.buf.drain(..end).collect();
        let Some((r, old)) = Request::parse(&raw) else { return self.reject(400, "the request is not right") };
        self.head = r.method == "HEAD";
        let connection = r.header("Connection").to_lowercase();
        self.close = connection.contains("close") || old && !connection.contains("keep-alive");
        if !matches!(r.method.as_str(), "GET" | "HEAD" | "POST") { return self.reject(501, "unknown method") }
        // Another web site may know this address: its name in Host or Origin gives it away.
        if r.times("Host") != 1 || !self.hosts().iter().any(|h| h == r.header("Host")) { return self.reject(403, "wrong host") }
        let size = r.header("Content-Length");
        if r.times("Transfer-Encoding") > 0 || r.times("Content-Length") > 1 || !size.bytes().all(|b| b.is_ascii_digit()) { return self.reject(400, "the request is not right") }
        let size = if size.is_empty() { 0 } else { size.parse().unwrap_or(usize::MAX) };
        let limit = match &self.site.serves {
            Serves::Editor => crate::design::MAX_DESIGN,
            Serves::Phone(_, key) => {
                // Nobody without the link sends a byte more.
                if !same(r.path.as_bytes(), format!("/{key}").as_bytes()) || !crate::phone::live(key) { return self.reject(404, "not found") }
                deadline += SLOW * 2;
                crate::files::MAX_FILE
            }
            Serves::Hub if r.path.starts_with("/api/file?") => crate::files::MAX_FILE,
            Serves::Hub if r.path.starts_with("/mock/") || r.path == "/api/mock" => MAX_DRAFT,
            Serves::Hub => MAX_BODY,
        };
        if size > limit { return self.reject(413, "too long") }
        if self.buf.len() < size && r.header("Expect").eq_ignore_ascii_case("100-continue") { self.stream.write_all(b"HTTP/1.1 100 Continue\r\n\r\n")? }
        while self.buf.len() < size { self.fill(deadline)? }
        let body: Vec<u8> = self.buf.drain(..size).collect();
        self.guarded(&r, &body)
    }

    fn reject(&mut self, code: u16, why: &str) -> io::Result<()> {
        self.close = true;
        self.send(code, &error(why), JSON, &[])
    }

    fn guarded(&mut self, r: &Request, body: &[u8]) -> io::Result<()> {
        let done = hub::connect(false).map_err(Fail::from).and_then(|db| match (&self.site.serves, r.method == "POST") {
            (Serves::Editor, _) => self.editor(&db, r, body),
            (Serves::Phone(_, key), true) => self.photo(&db, r, body, key),
            (Serves::Phone(..), false) => self.phone_page(&db),
            (Serves::Hub, true) => self.post(&db, r, body),
            (Serves::Hub, false) => self.get(&db, r),
        });
        match done {
            Ok(()) => Ok(()),
            Err(Fail::Hub(Error::Refused(e))) => self.send(409, &error(&e), JSON, &[]),
            Err(Fail::Hub(Error::Failed(e))) => {
                println!("error: {e}");
                self.send(500, &error("something failed; see web.log in the hub"), JSON, &[])
            }
            Err(Fail::Bad) => self.send(400, &error("the request is not right"), JSON, &[]),
            Err(Fail::Gone) => Err(io::ErrorKind::BrokenPipe.into()),
        }
    }

    fn send(&mut self, code: u16, data: &[u8], kind: &str, more: &[(&str, &str)]) -> io::Result<()> {
        let mut head = format!("HTTP/1.1 {code} {}\r\nServer: cowtree\r\nDate: {}\r\n", reason(code), chrono::Utc::now().format("%a, %d %b %Y %H:%M:%S GMT"));
        // A browser compiles WASM only from the bare type.
        let charset = if kind == "application/wasm" { "" } else { "; charset=utf-8" };
        if code != 304 { head += &format!("Content-Type: {kind}{charset}\r\nContent-Length: {}\r\n", data.len()) }
        if !more.iter().any(|h| h.0 == "Cache-Control") { head += "Cache-Control: no-store\r\n" }
        head += "X-Content-Type-Options: nosniff\r\nReferrer-Policy: no-referrer\r\n";
        if self.close { head += "Connection: close\r\n" }
        for (k, v) in more { head += &format!("{k}: {v}\r\n") }
        head += "\r\n";
        let mut raw = head.into_bytes();
        if !self.head { raw.extend_from_slice(data) }
        self.stream.write_all(&raw)
    }

    fn json(&mut self, v: &Value) -> Answer<()> {
        Ok(self.send(200, dumps(v).as_bytes(), JSON, &[])?)
    }

    fn fail(&mut self, code: u16, why: &str) -> Answer<()> {
        Ok(self.send(code, &error(why), JSON, &[])?)
    }

    fn hosts(&self) -> [String; 2] {
        let names = match &self.site.serves {
            Serves::Phone(ip, _) => [ip.to_string(), ip.to_string()],
            _ => ["127.0.0.1".into(), "localhost".into()],
        };
        names.map(|h| format!("{h}:{}", self.site.port))
    }

    fn token<'r>(&self, r: &'r Request) -> &'r str {
        let name = format!("cowtree_{}", self.site.port);
        r.header("Cookie").split(';').filter_map(|p| p.trim().split_once('=')).find(|p| p.0 == name).map_or("", |p| p.1)
    }

    fn get(&mut self, db: &Connection, r: &Request) -> Answer<()> {
        let path = r.path.split('#').next().unwrap_or("");
        let (path, query) = path.split_once('?').unwrap_or((path, ""));
        if path == "/api/agent/live" { return self.agent_live(db, r) }
        if let Some(rest) = path.strip_prefix("/mock/") { return self.mock(db, r, rest) }
        if let Some(stored) = path.strip_prefix("/file/") { return self.chat_file(db, r, stored) }
        if let Some(f) = page(path) { return self.page_file(r, f) }
        if path == "/api/me" { return self.json(&json!({"known": known(db, self.token(r))?, "pin": !hub::option(db, "web_pin")?.is_empty()})) }
        if !known(db, self.token(r))? { return self.fail(401, "sign in with your PIN") }
        if let Some(rest) = path.strip_prefix("/shot/") { return self.shot(db, rest) }
        match path {
            "/api/state" => self.json(&state(db)?),
            "/api/pulls" => Ok(self.send(200, board::pulls_page(db)?.as_bytes(), JSON, &[])?),
            "/api/progress" => self.json(&board::progress(&hub::option(db, "todo_dir")?, &hub::option(db, "tests_dir")?)),
            "/api/tests" => self.json(&crate::suite::list(db)?),
            "/api/test" => {
                let id = query.strip_prefix("id=").and_then(|i| i.parse().ok()).ok_or(Fail::Bad)?;
                self.json(&crate::suite::report(db, id)?)
            }
            "/api/terms" => self.json(&crate::term::page(db, &unquote(query.strip_prefix("name=").unwrap_or("")))?),
            "/api/design" => self.json(&crate::design::list(db)?),
            "/api/examples" => self.json(&crate::suite::examples()),
            "/api/search" => {
                let q = query.split('&').filter_map(|p| p.split_once('=')).find(|p| p.0 == "q" && !p.1.is_empty()).map_or("", |p| p.1);
                self.json(&search(db, &unquote(&q.replace('+', " ")).chars().take(200).collect::<String>())?)
            }
            "/api/live" => self.stream(|v| Ok(v.to_string())),
            _ => self.fail(404, "not found"),
        }
    }

    fn post(&mut self, db: &Connection, r: &Request, body: &[u8]) -> Answer<()> {
        let read = || serde_json::from_slice::<Map<String, Value>>(body).map_err(|_| Fail::Bad);
        if r.path == "/api/agent" { return self.agent_run(db, r, &read()?) }
        if let Some(rest) = r.path.strip_prefix("/mock/") { return self.mock_draft(db, r, rest, &read()?) }
        if let Some(query) = r.path.strip_prefix("/api/file?") {
            if !self.hosts().iter().any(|h| r.header("Origin") == format!("http://{h}")) || r.header("Content-Type") != "application/octet-stream" {
                return self.fail(403, "wrong origin");
            }
            if !known(db, self.token(r))? { return self.fail(401, "sign in with your PIN") }
            let stored = crate::files::save(body, &unquote(query.strip_prefix("name=").unwrap_or("")))?;
            return self.json(&json!({"ok": true, "file": stored}));
        }
        if !self.hosts().iter().any(|h| r.header("Origin") == format!("http://{h}")) || !r.header("Content-Type").starts_with("application/json") {
            return self.fail(403, "wrong origin");
        }
        let d = read()?;
        if r.path == "/api/pin" {
            let token = sign_in(db, &d.get("pin").map(words).ok_or(Fail::Bad)?)?;
            let cookie = format!("cowtree_{}={token}; HttpOnly; SameSite=Strict; Path=/; Max-Age={SESSION_SECONDS}", self.site.port);
            return Ok(self.send(200, br#"{"ok": true}"#, JSON, &[("Set-Cookie", &cookie)])?);
        }
        if r.path == "/api/role" && !r.header("Authorization").is_empty() { return self.fail(403, "only the person gives a role") }
        if !known(db, self.token(r))? { return self.fail(401, "sign in with your PIN") }
        if r.path == "/api/out" {
            db.execute("delete from web_sessions where token_hash=?", [hub::digest(self.token(r))])?;
            let cookie = format!("cowtree_{}=; HttpOnly; SameSite=Strict; Path=/; Max-Age=0", self.site.port);
            return Ok(self.send(200, br#"{"ok": true}"#, JSON, &[("Set-Cookie", &cookie)])?);
        }
        if r.path == "/api/test" {
            // It reads the folders of the projects, so it holds no write to the hub.
            let need = |k: &str| d.get(k).map(words).ok_or(Fail::Bad);
            let parts: Vec<String> = d.get("parts").and_then(Value::as_array).into_iter().flatten().map(words).collect();
            let said = match need("what")?.as_str() {
                "run" => crate::suite::start(db, "user", &need("project")?, &need("name")?, &parts, &d.get("seen").map(words).unwrap_or_default())?,
                "stop" => crate::suite::stop(db, "user", whole(d.get("id"))?)?,
                "repair" => hub::write(db, |db| crate::suite::repair(db, whole(d.get("id")).unwrap_or(0)))?,
                "ask" => { let p = need("project")?; hub::write(db, |db| crate::suite::ask_file(db, &p))? }
                "copy" => crate::suite::copy_to(db, &need("example")?, &need("project")?)?,
                _ => return Err(Fail::Bad),
            };
            return self.json(&json!({"ok": true, "said": said}));
        }
        if r.path == "/api/design/open" {
            let port = EDITOR.load(Ordering::SeqCst);
            if port == 0 || crate::design::bundle().is_none() { return self.fail(409, "the design editor is not installed: cowtree design install") }
            let path = PathBuf::from(d.get("path").map(words).ok_or(Fail::Bad)?);
            if !crate::design::files(&crate::design::folders(db)?).iter().any(|f| f.path == path) { return self.fail(404, "not found") }
            let ticket = hub::token_urlsafe(24);
            held(&TICKETS).insert(ticket.clone(), path);
            // The same host name as the page, so the frame is allowed by both.
            let host = r.header("Host").split(':').next().unwrap_or("127.0.0.1");
            return self.json(&json!({"ok": true, "url": format!("http://{host}:{port}/?design={ticket}")}));
        }
        if r.path == "/api/design/submit" {
            let path = PathBuf::from(d.get("path").map(words).ok_or(Fail::Bad)?);
            let said = crate::design::submit(db, d.get("id").and_then(Value::as_i64).ok_or(Fail::Bad)?, &path, &d.get("what").map(words).ok_or(Fail::Bad)?)?;
            return self.json(&json!({"ok": true, "said": said}));
        }
        if r.path == "/api/pull" {
            if !r.header("Authorization").is_empty() { return self.fail(403, "only the person") }
            // It asks GitHub, so it holds no write to the hub.
            let need = |k: &str| d.get(k).map(words).ok_or(Fail::Bad);
            let said = pulls::act(db, &need("repo")?, whole(d.get("number"))?, &need("what")?, &d.get("head").map(words).unwrap_or_default())?;
            return self.json(&json!({"ok": true, "said": said}));
        }
        if r.path == "/api/queue" {
            if !r.header("Authorization").is_empty() { return self.fail(403, "only the person") }
            let said = pulls::switch_by_person(db, &d.get("repo").map(words).ok_or(Fail::Bad)?, d.get("on").and_then(Value::as_bool).ok_or(Fail::Bad)?)?;
            LIVE.bump();
            return self.json(&json!({"ok": true, "said": said}));
        }
        if r.path == "/api/phone" {
            if !r.header("Authorization").is_empty() { return self.fail(403, "only the person") }
            let need = |k: &str| d.get(k).map(words).ok_or(Fail::Bad);
            return match need("what")?.as_str() {
                "open" => {
                    let room = hub::room(db, &need("room")?)?;
                    let (code, new) = crate::phone::open(&room)?;
                    if let Some(door) = new {
                        hub::event(db, "user", "opened the phone camera", &room)?;
                        phone_up(door, &self.site.exe)?;
                    }
                    LIVE.bump();
                    self.json(&json!({"ok": true, "code": code}))
                }
                "stop" => {
                    crate::phone::stop();
                    LIVE.bump();
                    self.json(&json!({"ok": true}))
                }
                _ => Err(Fail::Bad),
            };
        }
        if r.path == "/api/term" {
            if !r.header("Authorization").is_empty() { return self.fail(403, "only the person") }
            // It waits for the command to end, so it holds no write to the hub.
            let said = crate::term::stop_seen(db, &d.get("name").map(words).ok_or(Fail::Bad)?, whole(d.get("id"))?)?;
            return self.json(&json!({"ok": true, "said": said}));
        }
        if r.path == "/api/wake" {
            // It starts a program, so it holds no write to the hub.
            let need = |k: &str| d.get(k).map(words).ok_or(Fail::Bad);
            // "stop" and "go" are for all agents and carry no name.
            let said = wake::act(db, "user", &d.get("name").map(words).unwrap_or_default(), &need("what")?, &d.get("command").map(words).unwrap_or_default())?;
            return self.json(&json!({"ok": true, "said": said}));
        }
        // The transaction must roll back for a bad request too, so that travels beside the error of the hub.
        let mut bad = false;
        let said = hub::write(db, |db| act(db, r.path.strip_prefix("/api/").unwrap_or(""), &d).map_err(|e| match e {
            Fail::Hub(e) => e,
            _ => {
                bad = true;
                Error::Refused(String::new())
            }
        }));
        if bad { return Err(Fail::Bad) }
        self.json(&json!({"ok": true, "said": said?}))
    }

    fn phone_page(&mut self, db: &Connection) -> Answer<()> {
        let Some(room) = crate::phone::link().as_ref().map(|l| l.room.clone()) else { return self.fail(404, "not found") };
        // A link preview asks with HEAD; only a page that is shown counts.
        if !self.head && crate::phone::seen() { LIVE.bump() }
        let nonce = hub::token_urlsafe(16);
        let csp = format!("default-src 'none'; script-src 'nonce-{nonce}'; style-src 'nonce-{nonce}'; img-src blob:; connect-src 'self'; form-action 'none'; base-uri 'none'; frame-ancestors 'none'");
        let html = crate::phone::page(&hub::room_name(db, &room)?, &nonce);
        Ok(self.send(200, html.as_bytes(), "text/html", &[("Content-Security-Policy", &csp)])?)
    }

    /// One photo becomes one message of the person in the chat of the link.
    fn photo(&mut self, db: &Connection, r: &Request, body: &[u8], key: &str) -> Answer<()> {
        if r.header("Origin") != format!("http://{}", self.hosts()[0]) || r.header("Content-Type") != "application/octet-stream" { return self.fail(403, "wrong origin") }
        if !crate::phone::is_photo(body) { return self.fail(400, "This is not a photo.") }
        // Counted before it is kept, so many at once cannot pass the limit. The link may be closed since the first byte.
        let room = match crate::phone::link().as_mut().filter(|l| l.key == key) {
            Some(l) if l.sent < crate::phone::MAX_PHOTOS => {
                l.sent += 1;
                Some(l.room.clone())
            }
            Some(_) => None,
            None => return self.fail(404, "not found"),
        };
        let Some(room) = room else { return self.fail(409, "This link sent its last photo. Scan a new code.") };
        let note: String = hub::clean(&unquote(r.header("X-Note"))).trim().chars().take(crate::phone::MAX_NOTE).collect();
        let stored = crate::files::save(body, "")?;
        let said = Map::from_iter([("to".into(), json!(room)), ("text".into(), json!(note)), ("files".into(), json!([{"file": stored, "name": "Photo"}]))]);
        let done = hub::write(db, |db| act(db, "say", &said).map_err(|e| match e {
            Fail::Hub(e) => e,
            _ => Error::Refused("the photo did not go in".into()),
        }));
        if let Err(e) = done {
            if let Some(p) = crate::files::path(&stored) { let _ = std::fs::remove_file(p); }
            return Err(e.into());
        }
        LIVE.bump();
        self.json(&json!({"ok": true}))
    }

    fn shot(&mut self, db: &Connection, path: &str) -> Answer<()> {
        let mut parts = path.splitn(3, '/');
        let (id, token, rest) = (parts.next().unwrap_or(""), parts.next().unwrap_or(""), unquote(parts.next().unwrap_or("")));
        let Some(dir) = crate::suite::picture(db, id.parse().map_err(|_| Fail::Bad)?, token)? else { return self.fail(404, "not found") };
        let file = dir.join(&rest).canonicalize().ok().filter(|f| f.starts_with(&dir) && kind(f).starts_with("image/") && !kind(f).contains("svg"));
        let Some(raw) = file.and_then(|f| std::fs::read(&f).ok().map(|d| (kind(&f), d))) else { return self.fail(404, "not found") };
        Ok(self.send(200, &raw.1, raw.0, &[])?)
    }

    /// The token of a mock lets it keep drafts of that mock and nothing else. A sandbox sends the origin "null".
    fn mock_draft(&mut self, db: &Connection, r: &Request, path: &str, d: &Map<String, Value>) -> Answer<()> {
        let origin = r.header("Origin");
        if origin != "null" && !self.hosts().iter().any(|h| origin == format!("http://{h}")) { return self.fail(403, "wrong origin") }
        let parts: Vec<&str> = path.split('/').collect();
        let [id, token, ".draft"] = parts[..] else { return self.fail(404, "not found") };
        let id: i64 = id.parse().map_err(|_| Fail::Bad)?;
        let found = db.query_row("select token from mocks where id=?", [id], |r| r.get::<_, String>(0)).optional()?;
        if !found.is_some_and(|t| same(t.as_bytes(), token.as_bytes())) { return self.fail(404, "not found") }
        crate::mocks::draft(db, id, d)?;
        LIVE.bump();
        self.json(&json!({"ok": true}))
    }

    /// A mock is code of an agent: it runs in a sandbox without the cookie of the person, and its token opens only its own folder.
    fn mock(&mut self, db: &Connection, r: &Request, path: &str) -> Answer<()> {
        let mut parts = path.splitn(3, '/');
        let (id, token, rest) = (parts.next().unwrap_or(""), parts.next().unwrap_or(""), parts.next().unwrap_or(""));
        let id = if id.bytes().all(|b| b.is_ascii_digit()) { id.parse::<i64>().ok() } else { None };
        let found = db.query_row("select path, token from mocks where id=?", [id], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?))).optional()?;
        let Some(mock) = found.filter(|m| same(m.1.as_bytes(), token.as_bytes())) else { return self.fail(404, "not found") };
        let sandbox = ("Content-Security-Policy", "sandbox allow-scripts");
        let Some(raw) = mock_file(Path::new(&mock.0), &unquote(rest)) else {
            if !rest.is_empty() { return self.fail(404, "not found") }
            return Ok(self.send(404, GONE.as_bytes(), "text/html", &[sandbox])?);
        };
        let raw = match id {
            Some(id) if kind(&raw.0).starts_with("text/html") => (raw.0, with_keeper(&raw.1, &crate::mocks::keeper(db, id, &format!("http://{}/mock/{id}/{token}/.draft", r.header("Host")))?)),
            _ => raw,
        };
        // A mock may show itself in many frames, or load one file many times: the browser asks again, and gets it only when it changed.
        let etag = format!("\"{:x}\"", Sha256::digest(&raw.1));
        let mut headers = vec![sandbox, ("ETag", etag.as_str()), ("Cache-Control", "no-cache")];
        // A sandbox has no origin, and a browser loads a font only where the file allows it.
        if kind(&raw.0).starts_with("font/") { headers.push(("Access-Control-Allow-Origin", "*")) }
        if r.header("If-None-Match").split(',').any(|t| t.trim().trim_start_matches("W/") == etag) { return Ok(self.send(304, b"", "", &headers)?) }
        Ok(self.send(200, &raw.1, kind(&raw.0), &headers)?)
    }

    /// A file of a chat message, for the person only. Nothing but pictures and sound opens in the page.
    fn chat_file(&mut self, db: &Connection, r: &Request, stored: &str) -> Answer<()> {
        if !known(db, self.token(r))? { return self.fail(401, "sign in with your PIN") }
        let Some(data) = crate::files::path(stored).and_then(|p| std::fs::read(p).ok()) else { return self.fail(404, "not found") };
        let kind = crate::files::content_type(stored);
        let shown = kind.starts_with("image/") || kind.starts_with("audio/");
        let more = [("Content-Security-Policy", "sandbox; default-src 'none'"), ("Content-Disposition", if shown { "inline" } else { "attachment" })];
        Ok(self.send(200, &data, kind, &more)?)
    }

    /// An agent that sends its chat key, for example with curl: its name, since when it is here, and the key.
    fn agent(&mut self, db: &Connection, r: &Request) -> Answer<Option<(String, i64, String)>> {
        let key = r.header("Authorization").strip_prefix("Bearer ").unwrap_or("").trim();
        let found = if key.is_empty() { None } else {
            db.query_row("select name, since from agents where key_hash=? and status='active'", [hub::digest(key)], |r| Ok((r.get(0)?, r.get(1)?))).optional()?
        };
        if found.is_none() { self.fail(401, "send your chat key: Authorization: Bearer <key>")? }
        Ok(found.map(|(name, since)| (name, since, key.to_string())))
    }

    fn agent_run(&mut self, db: &Connection, r: &Request, d: &Map<String, Value>) -> Answer<()> {
        let Some((_, _, key)) = self.agent(db, r)? else { return Ok(()) };
        let args: Option<Vec<&str>> = d.get("args").and_then(Value::as_array).and_then(|a| a.iter().map(Value::as_str).collect());
        let args = args.filter(|a| !a.iter().any(|x| x.contains('\0'))).ok_or(Fail::Bad)?;
        if matches!(args.first(), None | Some(&("init" | "join" | "recover" | "page" | "filebox" | "--"))) { return Err(Fail::Bad) }
        let mut cmd = Command::new(&self.site.exe);
        cmd.arg("chat").args(args);
        small_env(&mut cmd, &["PATH", "HOME", "LANG"])?;
        cmd.env("COWTREE_CHAT_KEY", key).env("COWTREE_REMOTE", "1");
        let done = board::run(&mut cmd, Duration::from_secs(45)).map_err(|e| Fail::Hub(e.into()))?;
        let Some(ran) = done else { return Ok(refused("it took too long. Use a shorter --wait")?) };
        let out = [ran.out, ran.err].concat();
        self.json(&json!({"ok": ran.ok, "out": String::from_utf8_lossy(&out).trim()}))
    }

    fn agent_live(&mut self, db: &Connection, r: &Request) -> Answer<()> {
        let Some((name, since, _)) = self.agent(db, r)? else { return Ok(()) };
        self.stream(|_| {
            let n: i64 = db.query_row("select count(*) from messages m where sender<>?1 and (recipient=?1 or (recipient='all' and id>?2 and options<>?3))
              and not exists(select 1 from reads r where r.msg=m.id and r.agent=?1)", params![name, since, hub::CARD], |r| r.get(0))?;
            Ok(dumps(&json!({"unread": n})))
        })
    }

    fn stream(&mut self, value: impl Fn(u64) -> Res<String>) -> Answer<()> {
        self.close = true;
        self.stream.write_all(b"HTTP/1.1 200 OK\r\nServer: cowtree\r\nContent-Type: text/event-stream\r\nCache-Control: no-store\r\nX-Content-Type-Options: nosniff\r\nConnection: close\r\n\r\n")?;
        if self.head { return Ok(()) }
        let (mut last, mut sent) = (0, None);
        loop {
            last = LIVE.next(last);
            // The head is out, so an error can only end the stream.
            let now = value(last).map_err(|e| {
                println!("error: {e}");
                Fail::Gone
            })?;
            let same = sent.as_ref() == Some(&now);
            self.stream.write_all(if same { ": still here\n\n".into() } else { format!("data: {now}\n\n") }.as_bytes())?;
            sent = Some(now);
        }
    }

    /// The editor is code of others, on its own origin: the hub refuses every write that comes from there.
    fn editor(&mut self, db: &Connection, r: &Request, body: &[u8]) -> Answer<()> {
        let path = r.path.split(['?', '#']).next().unwrap_or("");
        let Some(bundle) = crate::design::bundle() else { return self.fail(404, "not found") };
        if let Some((what, ticket)) = path.strip_prefix('/').and_then(|p| p.split_once('/')).filter(|p| matches!(p.0, "file" | "live" | "comment")) {
            let Some(file) = held(&TICKETS).get(ticket).cloned() else { return self.fail(404, "open the file again from the Design page") };
            if r.method == "POST" {
                if !self.hosts().iter().any(|h| r.header("Origin") == format!("http://{h}")) { return self.fail(403, "wrong origin") }
                if what != "file" {
                    let Ok(said) = serde_json::from_slice::<Value>(body) else { return self.fail(400, "not json") };
                    if what == "live" { crate::design::answer(&file, &said)? } else { crate::design::comment(db, &file, &said)? }
                    return self.json(&json!({"ok": true}));
                }
                let now = crate::design::save(&crate::design::folders(db)?, &file, r.header("X-Cowtree-Opened"), body)?;
                hub::write(db, |db| hub::event(db, "user", "design changed", &format!("{}: saved in the editor", file.display())))?;
                return self.json(&json!({"ok": true, "version": now}));
            }
            let data = std::fs::read(&file)?;
            let version = crate::design::version(&data);
            if what == "live" {
                let jobs = crate::design::poll(&file, r.path.ends_with("?unsaved=1"))?;
                return self.json(&json!({"version": crate::design::version(&std::fs::read(&file)?), "jobs": jobs}));
            }
            if what == "comment" { return self.fail(404, "not found") }
            let name = file.file_name().unwrap_or_default().to_string_lossy().bytes().map(|b| format!("%{b:02X}")).collect::<String>();
            return Ok(self.send(200, &data, "application/octet-stream", &[("X-Cowtree-Version", &version), ("X-Cowtree-Name", &name)])?);
        }
        if r.method == "POST" { return self.fail(404, "not found") }
        let root = bundle.join("editor").canonicalize()?;
        let rest = unquote(path.trim_start_matches('/'));
        let Some(file) = root.join(if rest.is_empty() { "index.html" } else { &rest }).canonicalize().ok().filter(|f| f.starts_with(&root) && f.is_file()) else {
            return self.fail(404, "not found");
        };
        let csp = format!("default-src 'self'; script-src 'self' 'unsafe-inline' 'unsafe-eval' 'wasm-unsafe-eval'; style-src 'self' 'unsafe-inline'; img-src 'self' data: blob:; font-src 'self' data: blob:; media-src 'self' blob:; worker-src 'self' blob:; connect-src 'self' data: blob:; object-src 'none'; base-uri 'none'; form-action 'none'; frame-ancestors {}", held(&HUB_ORIGINS));
        let data = std::fs::read(&file)?;
        Ok(self.send(200, &data, editor_kind(&file), &[("Content-Security-Policy", &csp)])?)
    }

    fn page_file(&mut self, r: &Request, f: PageFile) -> Answer<()> {
        let port = EDITOR.load(Ordering::SeqCst);
        let frames = if port == 0 { String::new() } else { format!(" http://127.0.0.1:{port} http://localhost:{port}") };
        let csp = |own: &str| format!("default-src 'none'; script-src {own}; style-src {own}; connect-src 'self'; img-src data:; frame-src 'self'{frames}; form-action 'none'; base-uri 'none'; frame-ancestors 'none'");
        match f {
            PageFile::Old => {
                let nonce = hub::token_urlsafe(16);
                let html = include_str!("../lib/web.html").replace("{{drag}}", include_str!("../lib/drag.js")).replace("{{nonce}}", &nonce);
                Ok(self.send(200, html.as_bytes(), "text/html", &[("Content-Security-Policy", &csp(&format!("'nonce-{nonce}'")))])?)
            }
            PageFile::Built(name, data) => {
                let etag = format!("\"{:x}\"", Sha256::digest(data));
                let headers = [("Content-Security-Policy", csp("'self'").replace("img-src", "media-src 'self' blob:; font-src 'self' data:; img-src 'self' blob:")), ("ETag", etag.clone()), ("Cache-Control", "no-cache".into())];
                let headers = headers.each_ref().map(|h| (h.0, h.1.as_str()));
                if r.header("If-None-Match").split(',').any(|t| t.trim().trim_start_matches("W/") == etag) { return Ok(self.send(304, b"", "", &headers)?) }
                Ok(self.send(200, data, kind(Path::new(name)), &headers)?)
            }
        }
    }
}

const JSON: &str = "application/json";
/// The editors that are open keep their file over an update, so nobody loses unsaved edits.
fn keep_tickets() -> Res<()> {
    let path = hub::hub_dir().join("design-tickets");
    let _ = std::fs::remove_file(&path);
    let text = serde_json::to_string(&*held(&TICKETS)).unwrap_or_default();
    let mut file = std::fs::File::options().write(true).create_new(true).mode(0o600).open(&path)?;
    Ok(file.write_all(text.as_bytes())?)
}

fn take_tickets() {
    let path = hub::hub_dir().join("design-tickets");
    let Ok(text) = std::fs::read_to_string(&path) else { return };
    let _ = std::fs::remove_file(&path);
    held(&TICKETS).extend(serde_json::from_str::<HashMap<String, PathBuf>>(&text).unwrap_or_default());
}

/// Which file each open editor may read and write.
static TICKETS: LazyLock<Mutex<HashMap<String, PathBuf>>> = LazyLock::new(Default::default);
static EDITOR: AtomicU16 = AtomicU16::new(0);
static HUB_ORIGINS: Mutex<String> = Mutex::new(String::new());

/// The next port after the page, or any free one.
fn editor_up(hub: u16, exe: &Path) {
    let next = std::env::var("COWTREE_DESIGN_PORT").ok().and_then(|p| p.parse().ok()).unwrap_or_else(|| hub.wrapping_add(1));
    let Ok(listener) = TcpListener::bind((Ipv4Addr::LOCALHOST, next)).or_else(|_| TcpListener::bind((Ipv4Addr::LOCALHOST, 0))) else { return };
    let Ok(port) = listener.local_addr().map(|a| a.port()) else { return };
    *held(&HUB_ORIGINS) = format!("http://127.0.0.1:{hub} http://localhost:{hub}");
    EDITOR.store(port, Ordering::SeqCst);
    let site = Arc::new(Site { port, serves: Serves::Editor, exe: exe.to_path_buf(), clients: AtomicUsize::new(0) });
    std::thread::spawn(move || accept(&listener, &site));
}

fn editor_kind(file: &Path) -> &'static str {
    match file.extension().and_then(|e| e.to_str()) {
        Some("wasm") => "application/wasm",
        Some("js" | "mjs") => "text/javascript",
        _ => kind(file),
    }
}
/// Shown in the frame when the agent moved or deleted the file of a mock.
const GONE: &str = "<!doctype html><meta charset=utf-8><title>Mock file is gone</title><body style=\"font:600 2rem system-ui;display:grid;place-items:center;height:100vh;margin:0;color:#555;text-align:center\"><p>The file of this mock is gone.<br>Ask the agent to show it again.</p>";

fn reason(code: u16) -> &'static str {
    match code {
        200 => "OK",
        304 => "Not Modified",
        400 => "Bad Request",
        401 => "Unauthorized",
        403 => "Forbidden",
        404 => "Not Found",
        409 => "Conflict",
        413 => "Content Too Large",
        431 => "Request Header Fields Too Large",
        501 => "Not Implemented",
        _ => "Internal Server Error",
    }
}

// --- the files of the page ---

include!(concat!(env!("OUT_DIR"), "/ui.rs"));

enum PageFile {
    Old,
    Built(&'static str, &'static [u8]),
}

/// The switch: the built page of ui/dist when the program holds it, or else lib/web.html.
fn page(path: &str) -> Option<PageFile> {
    if UI.is_empty() { return (path == "/").then_some(PageFile::Old) }
    let name = if path == "/" { "/index.html" } else { path };
    UI.iter().find(|f| f.0 == name).map(|f| PageFile::Built(f.0, f.1))
}

/// A file beside the mock, and never one outside its folder.
fn mock_file(mock: &Path, rest: &str) -> Option<(PathBuf, Vec<u8>)> {
    let root = mock.parent()?;
    let f = if rest.is_empty() { mock.canonicalize() } else { root.join(rest).canonicalize() }.ok()?;
    let m = f.metadata().ok()?;
    if !f.starts_with(root) || !m.is_file() || m.len() > MAX_FILE { return None }
    let mut raw = Vec::new();
    File::open(&f).ok()?.take(MAX_FILE).read_to_end(&mut raw).ok()?;
    Some((f, raw))
}

fn unquote(s: &str) -> String {
    let (b, mut out, mut i) = (s.as_bytes(), Vec::new(), 0);
    while i < b.len() {
        let hex = |j: usize| b.get(j).and_then(|c| (*c as char).to_digit(16));
        if b[i] == b'%' && let (Some(x), Some(y)) = (hex(i + 1), hex(i + 2)) {
            out.push((x * 16 + y) as u8);
            i += 3;
        } else {
            out.push(b[i]);
            i += 1;
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn kind(path: &Path) -> &'static str {
    match path.extension().and_then(|e| e.to_str()).unwrap_or("").to_lowercase().as_str() {
        "html" | "htm" => "text/html",
        "css" => "text/css",
        "js" | "mjs" => "text/javascript",
        "json" => JSON,
        "txt" => "text/plain",
        "md" => "text/markdown",
        "csv" => "text/csv",
        "xml" => "application/xml",
        "pdf" => "application/pdf",
        "wasm" => "application/wasm",
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "gif" => "image/gif",
        "webp" => "image/webp",
        "avif" => "image/avif",
        "svg" => "image/svg+xml",
        "ico" => "image/x-icon",
        "bmp" => "image/bmp",
        "woff" => "font/woff",
        "woff2" => "font/woff2",
        "ttf" => "font/ttf",
        "otf" => "font/otf",
        "mp4" => "video/mp4",
        "webm" => "video/webm",
        "mov" => "video/quicktime",
        "mp3" => "audio/mpeg",
        "wav" => "audio/x-wav",
        "ogg" => "audio/ogg",
        _ => "application/octet-stream",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn end_of_a_usage_limit() {
        let t = |y, m, d, h, min| NaiveDate::from_ymd_opt(y, m, d).unwrap().and_hms_opt(h, min, 0).unwrap().and_local_timezone(Local).unwrap().timestamp();
        let at = t(2026, 3, 4, 18, 5);
        for (text, want) in [("You have hit your 5-hour limit · resets 9:30pm (Africa/Accra)", Some(t(2026, 3, 4, 21, 30))), ("your weekly limit · resets Mar 7, 3pm (X)", Some(t(2026, 3, 7, 15, 0))),
            ("limit · resets 2am", Some(t(2026, 3, 5, 2, 0))), ("limit · resets Jan 2, 1am", Some(t(2027, 1, 2, 1, 0))), ("limit resets 9:75pm", None), ("all is well", None)] {
            assert_eq!(limit_reset(text, at as f64), want, "{text}");
        }
    }

    #[test]
    fn json_as_python() {
        assert_eq!(dumps(&json!({"a": [1, 2.0, null], "b": "é \"\n\u{1f600}\u{7f}"})), r#"{"a": [1, 2.0, null], "b": "\u00e9 \"\n\ud83d\ude00\u007f"}"#);
    }

    #[test]
    fn heads() {
        assert!(Request::parse(b"GET / HTTP/1.1\r\nHost: x\r\n\r\n").is_some());
        for bad in ["GET /\r\n\r\n", "GET / HTTP/2\r\n\r\n", "GET / HTTP/1.1\r\nHost : x\r\n\r\n", "GET / HTTP/1.1\r\n x\r\n\r\n", "GET / HTTP/1.1\r\nA: b\r\n c: d\r\n\r\n"] {
            assert!(Request::parse(bad.as_bytes()).is_none(), "{bad}");
        }
    }

    #[test]
    fn unquoting() {
        assert_eq!(unquote("..%2Fa%zz%C3%A9%"), "../a%zz\u{e9}%");
    }
}
