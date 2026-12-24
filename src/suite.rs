//! The Tests page: every project lists its test scripts in TEST.md; the page program runs them one at a time, without an agent.
use crate::hub::{self, Res, event, now, one, refused, rows, short};
use regex::Regex;
use rusqlite::{Connection, OptionalExtension, params};
use serde_json::{Value, json};
use std::collections::HashMap;
use std::fs;
use std::io::{Read, Seek, SeekFrom};
use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt};
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::{LazyLock, Mutex};
use std::time::Duration;

const TABLES: &str = "create table if not exists test_runs(id integer primary key autoincrement, project text not null, name text not null, parts text not null, dir text not null, commands text not null,
  report text not null, token text not null, who text not null, state text not null default 'waits', pid integer not null default 0, at real not null, started real, ended real, result text not null default '');
create table if not exists test_ok(digest text primary key, at real not null)";
const SKIP: [&str; 8] = ["node_modules", "target", "vendor", "build", "dist", "Pods", "archive", "venv"];
const DEPTH: usize = 3;
const TAIL: u64 = 200_000;

#[derive(Debug, Default, Clone, PartialEq)]
pub struct Test {
    name: String,
    about: String,
    run: String,
    parts: Vec<String>,
    /// The command for one part; {part} stands for its name.
    one: String,
    needs: String,
    report: String,
}

/// Each `## title` with a command block under it is a test.
pub fn read(text: &str) -> Vec<Test> {
    let mut all: Vec<Test> = vec![];
    let (mut fence, mut code_done) = (false, false);
    let mut now: Option<Test> = None;
    for line in text.lines() {
        let cut = line.trim();
        if cut.starts_with("```") {
            if fence && now.as_ref().is_some_and(|t| !t.run.is_empty()) { code_done = true }
            fence = !fence;
            continue;
        }
        if !fence && line.starts_with('#') {
            all.extend(now.take());
            code_done = false;
            if let Some(name) = line.strip_prefix("## ") { now = Some(Test { name: short(&hub::clean(name.trim()), 60), ..Default::default() }) }
            continue;
        }
        let Some(t) = now.as_mut() else { continue };
        let indented = line.starts_with("    ") || line.starts_with('\t');
        if (fence || indented) && !cut.is_empty() {
            if !code_done {
                if !t.run.is_empty() { t.run.push('\n') }
                t.run.push_str(cut);
            }
            continue;
        }
        if cut.is_empty() { continue }
        if !t.run.is_empty() { code_done = true }
        let item = cut.strip_prefix("- ").or_else(|| cut.strip_prefix("* ")).and_then(|i| i.split_once(':'));
        let Some((key, value)) = item else {
            if t.about.is_empty() { t.about = short(&hub::clean(cut), 160) }
            continue;
        };
        let value = value.trim().trim_matches('`').to_string();
        match key.trim().to_lowercase().as_str() {
            "parts" => t.parts = value.split(',').map(|p| p.trim().to_string()).filter(|p| !p.is_empty()).take(60).collect(),
            "one part" => t.one = value,
            "needs" => t.needs = value.to_lowercase(),
            "report" => t.report = value,
            _ => {}
        }
    }
    all.extend(now);
    all.retain(|t| !t.run.is_empty());
    all
}

struct Project {
    name: String,
    dir: PathBuf,
    tests: Vec<Test>,
}

struct Found {
    projects: Vec<Project>,
    /// First folders that hold a repository and no TEST.md.
    without: Vec<String>,
}

fn walk(dir: &Path, depth: usize, files: &mut Vec<PathBuf>, repo: &mut bool) {
    if dir.join(".git").is_dir() { *repo = true }
    // A worktree is a copy of a project, not one more project.
    if dir.join(".cowtree.toml").is_file() || dir.join(".git").is_file() { return }
    let file = dir.join("TEST.md");
    if file.is_file() { files.push(file) }
    if depth == 0 { return }
    let mut next: Vec<_> = fs::read_dir(dir).into_iter().flatten().flatten().filter(|e| e.file_type().is_ok_and(|t| t.is_dir())).collect();
    next.sort_by_key(fs::DirEntry::file_name);
    for e in next {
        let name = e.file_name().to_string_lossy().into_owned();
        if !name.starts_with('.') && !SKIP.contains(&name.as_str()) { walk(&e.path(), depth - 1, files, repo) }
    }
}

fn find(root: &str) -> Found {
    let root = Path::new(root);
    let mut found = Found { projects: vec![], without: vec![] };
    let add = |files: Vec<PathBuf>, found: &mut Found| {
        for f in files {
            let Ok(text) = fs::read_to_string(&f) else { continue };
            let dir = f.parent().unwrap_or(root).to_path_buf();
            let name = dir.file_name().map_or_else(|| "project".into(), |n| n.to_string_lossy().into_owned());
            let tests = read(&text);
            if !tests.is_empty() { found.projects.push(Project { name, dir, tests }) }
        }
    };
    if root.join("TEST.md").is_file() { add(vec![root.join("TEST.md")], &mut found) }
    let mut dirs: Vec<_> = fs::read_dir(root).into_iter().flatten().flatten().filter(|e| e.file_type().is_ok_and(|t| t.is_dir())).map(|e| e.path()).collect();
    dirs.sort();
    for d in dirs {
        let name = d.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        if name.starts_with('.') || SKIP.contains(&name.as_str()) { continue }
        let (mut files, mut repo) = (vec![], false);
        walk(&d, DEPTH - 1, &mut files, &mut repo);
        if files.is_empty() && repo { found.without.push(name) }
        add(files, &mut found);
    }
    // Two folders with one name: the folder above tells them apart.
    let names: Vec<String> = found.projects.iter().map(|p| p.name.clone()).collect();
    for p in &mut found.projects {
        if names.iter().filter(|n| **n == p.name).count() > 1 {
            let above = p.dir.parent().and_then(Path::file_name).map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
            p.name = format!("{above}/{}", p.name);
        }
    }
    found
}

fn digest(dir: &Path, t: &Test) -> String {
    hub::digest(&format!("{}\n{}\n{}", dir.display(), t.run, t.one))
}

fn has_tables(db: &Connection) -> Res<bool> {
    Ok(db.query_row("select 1 from sqlite_master where type='table' and name='test_runs'", [], |_| Ok(())).optional()?.is_some())
}

fn allowed(db: &Connection, digest: &str) -> Res<bool> {
    Ok(has_tables(db)? && db.query_row("select 1 from test_ok where digest=?", [digest], |_| Ok(())).optional()?.is_some())
}

// --- phones ---

static PHONES: LazyLock<Mutex<HashMap<&'static str, (f64, bool)>>> = LazyLock::new(Mutex::default);

fn tool(names: &[&str]) -> Option<PathBuf> {
    let home = std::env::var("HOME").unwrap_or_default();
    let path = std::env::var("PATH").unwrap_or_default();
    path.split(':').map(String::from).chain([format!("{home}/Library/Android/sdk/platform-tools"), format!("{home}/Android/Sdk/platform-tools"), "/opt/homebrew/bin".into(), "/usr/local/bin".into(), "/usr/bin".into()])
        .flat_map(|d| names.iter().map(move |n| Path::new(&d).join(n))).find(|p| p.is_file())
}

/// The phone that a test needs and that is not there: "" when nothing is missing.
fn missing(needs: &str) -> &'static str {
    let kind = if needs.contains("iphone") { "iphone" } else if needs.contains("android") || needs.contains("phone") { "android" } else { return "" };
    let mut all = PHONES.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    let old = all.get(kind).copied().filter(|p| now() - p.0 < 20.0);
    let there = old.map_or_else(|| phone(kind), |p| p.1);
    if old.is_none() { all.insert(kind, (now(), there)); }
    if there { "" } else { kind }
}

fn phone(kind: &str) -> bool {
    let (name, args): (&str, &[&str]) = if kind == "iphone" { ("xcrun", &["devicectl", "list", "devices"]) } else { ("adb", &["devices"]) };
    let Some(program) = tool(&[name]) else { return false };
    let Ok(Some(r)) = crate::board::run(Command::new(program).args(args), Duration::from_secs(8)) else { return false };
    let out = String::from_utf8_lossy(&r.out).into_owned();
    if kind == "iphone" { out.lines().any(|l| l.contains("connected") || l.contains("available (paired)")) } else { out.lines().any(|l| l.ends_with("\tdevice")) }
}

// --- the list ---

struct Run {
    id: i64,
    project: String,
    name: String,
    parts: Vec<String>,
    dir: String,
    commands: Vec<String>,
    report: String,
    token: String,
    who: String,
    state: String,
    pid: i64,
    at: f64,
    started: Option<f64>,
    ended: Option<f64>,
    result: Value,
}

fn runs(db: &Connection, clause: &str) -> Res<Vec<Run>> {
    if !has_tables(db)? { return Ok(vec![]) }
    let list = |s: String| serde_json::from_str::<Vec<String>>(&s).unwrap_or_default();
    rows(db, &format!("select id, project, name, parts, dir, commands, report, token, who, state, pid, at, started, ended, result from test_runs {clause}"), [], |r| {
        Ok(Run { id: r.get(0)?, project: r.get(1)?, name: r.get(2)?, parts: list(r.get(3)?), dir: r.get(4)?, commands: list(r.get(5)?), report: r.get(6)?, token: r.get(7)?, who: r.get(8)?,
            state: r.get(9)?, pid: r.get(10)?, at: r.get(11)?, started: r.get(12)?, ended: r.get(13)?, result: serde_json::from_str(&r.get::<_, String>(14)?).unwrap_or(Value::Null) })
    })
}

impl Run {
    fn folder(&self) -> PathBuf { hub::hub_dir().join("tests").join(self.id.to_string()) }
    fn code(&self, i: usize) -> Option<i32> { fs::read_to_string(self.folder().join(format!("{i}.rc"))).ok()?.trim().parse().ok() }
    fn json(&self) -> Value {
        let steps: Vec<Value> = self.parts.iter().enumerate().map(|(i, p)| {
            let started = self.folder().join(format!("{i}.log")).exists();
            let state = match self.code(i) { Some(0) => "passed", Some(_) => "failed", None if started && self.state == "runs" => "runs", None if started => "stopped", None => "waits" };
            json!({"name": p, "state": state})
        }).collect();
        let result = if self.state == "runs" { counts(&self.logs()) } else { self.result.clone() };
        json!({"id": self.id, "project": self.project, "name": self.name, "parts": steps, "who": self.who, "state": self.state, "at": self.at, "started": self.started, "ended": self.ended, "result": result})
    }
    fn logs(&self) -> Vec<String> {
        (0..self.commands.len()).map_while(|i| tail(&self.folder().join(format!("{i}.log")))).collect()
    }
}

fn tail(path: &Path) -> Option<String> {
    let mut f = fs::File::open(path).ok()?;
    let size = f.metadata().ok()?.len();
    f.seek(SeekFrom::Start(size.saturating_sub(TAIL))).ok()?;
    let mut raw = vec![];
    f.read_to_end(&mut raw).ok()?;
    static COLOR: LazyLock<Regex> = LazyLock::new(|| Regex::new("\x1b\\[[0-9;]*[A-Za-z]").expect("regex"));
    Some(COLOR.replace_all(&String::from_utf8_lossy(&raw), "").into_owned())
}

/// What the test tools say themselves: the last "12 passed", "2 failed" and "1 skipped" of each step. Null when none does.
fn counts(logs: &[String]) -> Value {
    static WORD: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)\b(\d+) (passed|failed|skipped|ignored)\b").expect("regex"));
    let mut sum = [None::<i64>; 3];
    for log in logs {
        let mut last = [None::<i64>; 3];
        for c in WORD.captures_iter(log) {
            let i = match c[2].to_lowercase().as_str() { "passed" => 0, "failed" => 1, _ => 2 };
            last[i] = c[1].parse().ok();
        }
        for (s, l) in sum.iter_mut().zip(last) {
            if let Some(n) = l { *s = Some(s.unwrap_or(0) + n) }
        }
    }
    if sum.iter().all(Option::is_none) { return Value::Null }
    json!({"passed": sum[0].unwrap_or(0), "failed": sum[1].unwrap_or(0), "skipped": sum[2].unwrap_or(0)})
}

pub fn list(db: &Connection) -> Res<Value> {
    let root = hub::option(db, "projects_dir")?;
    if root.is_empty() { return Ok(json!({"root": "", "projects": [], "without": [], "runs": []})) }
    let found = find(&root);
    let done = runs(db, "order by id desc limit 200")?;
    let mut projects = vec![];
    for p in &found.projects {
        let mut tests = vec![];
        for t in &p.tests {
            let key = digest(&p.dir, t);
            let mine = || done.iter().filter(|r| r.dir == p.dir.to_string_lossy() && r.name == t.name);
            let took: Vec<f64> = mine().filter(|r| r.parts.is_empty() && r.state == "passed").filter_map(|r| Some(r.ended? - r.started?)).take(5).collect();
            tests.push(json!({"name": t.name, "about": t.about, "command": t.run, "one": t.one, "parts": if t.one.contains("{part}") { t.parts.clone() } else { vec![] }, "missing": missing(&t.needs),
                "digest": key, "fresh": !allowed(db, &key)?, "usual": took.iter().copied().reduce(f64::max), "last": mine().find(|r| r.ended.is_some()).map(Run::json)}));
        }
        let file = p.dir.join("TEST.md");
        projects.push(json!({"name": p.name, "file": file.strip_prefix(&root).unwrap_or(&file).to_string_lossy(), "tests": tests}));
    }
    Ok(json!({"root": root, "projects": projects, "without": found.without, "runs": done.iter().take(60).map(Run::json).collect::<Vec<_>>()}))
}

pub fn lines(db: &Connection) -> Res<String> {
    let all = list(db)?;
    let mut out = vec![];
    for p in all["projects"].as_array().into_iter().flatten() {
        out.push(format!("{} · {}", p["name"].as_str().unwrap_or(""), p["file"].as_str().unwrap_or("")));
        for t in p["tests"].as_array().into_iter().flatten() {
            let parts = t["parts"].as_array().map(|a| a.iter().filter_map(Value::as_str).collect::<Vec<_>>().join(", ")).unwrap_or_default();
            let last = t["last"]["state"].as_str().map_or("never run".into(), |s| format!("last run {}: {s}", t["last"]["id"]));
            out.push(format!("  {} · {last}{}{}", t["name"].as_str().unwrap_or(""), if parts.is_empty() { String::new() } else { format!(" · parts: {parts}") }, if t["fresh"] == true { " · the person runs it once first" } else { "" }));
        }
    }
    if out.is_empty() { return Ok("no TEST.md found. How to write one: cowtree chat test guide. The folder of your projects: cowtree chat page --projects <folder>".into()) }
    Ok(out.join("\n"))
}

// --- start, stop ---

fn quote(s: &str) -> String { format!("'{}'", s.replace('\'', "'\\''")) }

/// `seen` is the digest of the command that the person saw; an agent sends none.
pub fn start(db: &Connection, who: &str, project: &str, name: &str, parts: &[String], seen: &str) -> Res<String> {
    let found = find(&hub::option(db, "projects_dir")?);
    let Some(p) = found.projects.iter().find(|p| p.name == project) else { return refused(format!("no project {project} with a TEST.md")) };
    let Some(t) = p.tests.iter().find(|t| t.name == name) else { return refused(format!("no test \"{name}\" in {project}")) };
    if let Some(bad) = parts.iter().find(|x| !t.parts.contains(x)) { return refused(format!("no part \"{bad}\" in {name}")) }
    if !parts.is_empty() && !t.one.contains("{part}") { return refused("TEST.md has no line \"One part\" with {part} for this test") }
    let phone = missing(&t.needs);
    if !phone.is_empty() { return refused(format!("no {phone} is connected")) }
    let key = digest(&p.dir, t);
    let commands: Vec<String> = if parts.is_empty() { vec![t.run.clone()] } else { parts.iter().map(|x| t.one.replace("{part}", &quote(x))).collect() };
    let dir = p.dir.to_string_lossy().into_owned();
    hub::write(db, |db| {
        db.execute_batch(TABLES)?;
        if !allowed(db, &key)? {
            if who != "user" { return refused("this command is new or changed. The person runs it once on the Tests page first") }
            if seen != key { return refused("The command is new or changed. Look at it first.") }
            db.execute("insert or ignore into test_ok values(?,?)", params![key, now()])?;
        }
        if one(db, "select 1 from test_runs where dir=? and name=? and state in ('waits','runs')", params![dir, name], |_| Ok(()))?.is_some() { return refused(format!("{name} runs or waits already")) }
        db.execute("insert into test_runs(project,name,parts,dir,commands,report,token,who,at) values(?,?,?,?,?,?,?,?,?)",
            params![project, name, json!(parts).to_string(), dir, json!(commands).to_string(), t.report, hub::token_urlsafe(24), who, now()])?;
        let id = db.last_insert_rowid();
        event(db, who, "test", &format!("run {id}: {project}, {name}"))?;
        let first = one(db, "select 1 from test_runs where state in ('waits','runs') and id<?", [id], |_| Ok(()))?.is_none();
        Ok(if first { format!("run {id} starts: {name}") } else { format!("run {id} waits for its turn: {name}") })
    })
}

fn alive(pid: i64) -> bool {
    // SAFETY: signal 0 only asks if the process is there.
    pid > 1 && i32::try_from(pid).is_ok_and(|p| unsafe { libc::kill(-p, 0) } == 0)
}

pub fn stop(db: &Connection, who: &str, id: i64) -> Res<String> {
    let Some(r) = runs(db, &format!("where id={id}"))?.into_iter().next().filter(|r| r.ended.is_none()) else { return refused("it has ended already") };
    if who != "user" && who != r.who { return refused("only the person, or the agent that started it, stops it") }
    if r.state == "runs" && alive(r.pid) {
        // SAFETY: the group belongs to this run: it was made with setsid.
        if let Ok(p) = i32::try_from(r.pid) { unsafe { libc::kill(-p, libc::SIGTERM); } }
    }
    let result = counts(&r.logs()).to_string();
    db.execute("update test_runs set state='stopped', ended=?, result=? where id=? and ended is null", params![now(), result, id])?;
    event(db, who, "test stopped", &format!("run {id}"))?;
    Ok(format!("{} is stopped", r.name))
}

fn begin(r: &Run) -> Res<i64> {
    let folder = r.folder();
    fs::DirBuilder::new().recursive(true).mode(0o700).create(&folder)?;
    let at = quote(&folder.to_string_lossy());
    let steps: String = r.commands.iter().enumerate().map(|(i, _)| format!("( eval \"$COWTREE_STEP_{i}\" ) >{at}/{i}.log 2>&1 </dev/null; echo $? >{at}/{i}.tmp; mv {at}/{i}.tmp {at}/{i}.rc\n")).collect();
    let shell = std::env::var("SHELL").ok().filter(|s| s.ends_with("/zsh") || s.ends_with("/bash")).unwrap_or_else(|| "/bin/bash".into());
    let errors = fs::File::options().write(true).create(true).truncate(true).mode(0o600).open(folder.join("shell.log"))?;
    let mut cmd = Command::new(shell);
    // A login shell, so that the tools of the person are on the path as in their own terminal.
    cmd.args(["-l", "-c", &steps]).current_dir(&r.dir).stdin(Stdio::null()).stdout(Stdio::null()).stderr(errors).env("COWTREE_TEST_RUN", r.id.to_string());
    for (i, c) in r.commands.iter().enumerate() { cmd.env(format!("COWTREE_STEP_{i}"), c); }
    // SAFETY: setsid is safe to call between fork and exec.
    unsafe { cmd.pre_exec(|| if libc::setsid() < 0 { Err(std::io::Error::last_os_error()) } else { Ok(()) }); }
    let mut child = cmd.spawn()?;
    let pid = i64::from(child.id());
    std::thread::spawn(move || child.wait());
    Ok(pid)
}

/// One look: ends what is over, then starts the next one. The files tell the result, so a restart of the page loses no run.
pub fn step(db: &Connection) -> Res<()> {
    for r in runs(db, "where state='runs'")? {
        let codes: Vec<_> = (0..r.commands.len()).map(|i| r.code(i)).collect();
        let state = if codes.iter().all(Option::is_some) {
            if codes.iter().all(|c| *c == Some(0)) { "passed" } else { "failed" }
        } else if alive(r.pid) { return Ok(()) } else { "lost" };
        // The last file may have come between the two looks.
        if state == "lost" && (0..r.commands.len()).all(|i| r.code(i).is_some()) { return step(db) }
        let result = counts(&r.logs());
        hub::write(db, |db| {
            let n = db.execute("update test_runs set state=?, ended=?, result=? where id=? and state='runs'", params![state, now(), result.to_string(), r.id])?;
            if n > 0 && r.who != "user" { hub::tell(db, "system", &r.who, &format!("TEST RUN {} {}: {}, {}{}\\nRead it: cowtree chat test report {}", r.id, state.to_uppercase(), r.project, r.name, said(&result), r.id).replace("\\n", "\n"))?; }
            Ok(())
        })?;
    }
    let Some(r) = runs(db, "where state='waits' order by id limit 1")?.into_iter().next() else { return Ok(()) };
    match begin(&r) {
        Ok(pid) => { db.execute("update test_runs set state='runs', pid=?, started=? where id=? and state='waits'", params![pid, now(), r.id])?; }
        Err(e) => { db.execute("update test_runs set state='lost', started=?1, ended=?1, result=?2 where id=?3", params![now(), json!({"why": short(&e.to_string(), 200)}).to_string(), r.id])?; }
    }
    Ok(())
}

fn said(result: &Value) -> String {
    if result["passed"].is_null() { return String::new() }
    format!(" ({} passed, {} failed, {} skipped)", result["passed"], result["failed"], result["skipped"])
}

// --- the report ---

fn failures(logs: &[String]) -> Vec<String> {
    static BAD: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^\s*(?:FAIL(?:ED|URE)?\b|--- FAIL|not ok\b|[✘✗✖×]|\d+\) |test .* \.\.\. FAILED|(?:\w*Error|Exception)\b.*:)").expect("regex"));
    let mut out: Vec<String> = vec![];
    for l in logs.iter().flat_map(|l| l.lines()).filter(|l| BAD.is_match(l)) {
        let l = short(l.trim(), 260);
        if !out.contains(&l) { out.push(l) }
        if out.len() == 40 { break }
    }
    out
}

fn pictures(dir: &Path, base: &Path, since: f64, depth: usize, out: &mut Vec<(bool, String)>) {
    if depth == 0 || out.len() > 400 { return }
    let mut all: Vec<_> = fs::read_dir(dir).into_iter().flatten().flatten().collect();
    all.sort_by_key(fs::DirEntry::file_name);
    for e in all {
        let (p, Ok(kind)) = (e.path(), e.file_type()) else { continue };
        if kind.is_dir() { pictures(&p, base, since, depth - 1, out) }
        let low = p.to_string_lossy().to_lowercase();
        if !kind.is_file() || ![".png", ".jpg", ".jpeg", ".webp"].iter().any(|x| low.ends_with(x)) || crate::board::mtime(&p).unwrap_or(0.0) < since { continue }
        if let Ok(r) = p.strip_prefix(base) { out.push((!low.contains("fail"), r.to_string_lossy().into_owned())) }
    }
}

fn report_dir(db: &Connection, r: &Run) -> Option<PathBuf> {
    if r.report.is_empty() { return None }
    let (dir, home) = (Path::new(&r.dir).join(&r.report).canonicalize().ok()?, Path::new(&hub::option(db, "projects_dir").ok()?).canonicalize().ok()?);
    // Nothing outside the folder of the projects is shown.
    (dir.is_dir() && dir.starts_with(home)).then_some(dir)
}

pub fn report(db: &Connection, id: i64) -> Res<Value> {
    let Some(r) = runs(db, &format!("where id={id}"))?.into_iter().next() else { return refused(format!("no test run {id}")) };
    let logs = r.logs();
    let mut v = r.json();
    let mut shots = vec![];
    if let (Some(dir), Some(at)) = (report_dir(db, &r), r.started) { pictures(&dir, &dir, at - 1.0, 5, &mut shots) }
    shots.sort();
    let end: Vec<&str> = logs.iter().flat_map(|l| l.lines()).collect();
    v["failures"] = failures(&logs).into();
    v["end"] = end[end.len().saturating_sub(60)..].join("\n").into();
    v["pictures"] = shots.into_iter().take(24).map(|s| Value::from(s.1)).collect::<Vec<_>>().into();
    v["token"] = r.token.clone().into();
    v["folder"] = r.report.clone().into();
    Ok(v)
}

pub fn report_text(db: &Connection, id: i64) -> Res<String> {
    let v = report(db, id)?;
    let s = |k: &str| v[k].as_str().unwrap_or("").to_string();
    let bad: Vec<String> = v["failures"].as_array().into_iter().flatten().filter_map(|f| Some(format!("  {}", f.as_str()?))).collect();
    let folder = runs(db, &format!("where id={id}"))?.first().map(|r| r.folder().display().to_string()).unwrap_or_default();
    Ok(format!("run {id} · {} · {} · {}{}\nlogs: {folder}{}\nfailures:\n{}\nend of the log:\n{}", s("project"), s("name"), s("state"), said(&v["result"]),
        if s("folder").is_empty() { String::new() } else { format!("\nreport folder in the project: {}", s("folder")) }, if bad.is_empty() { "  none found in the log".into() } else { bad.join("\n") }, s("end")))
}

/// A picture of a report. The token opens only the report folder of its run.
pub fn picture(db: &Connection, id: i64, token: &str) -> Res<Option<PathBuf>> {
    Ok(runs(db, &format!("where id={id}"))?.into_iter().next().filter(|r| r.token == token).and_then(|r| report_dir(db, &r)))
}

pub fn repair(db: &Connection, id: i64) -> Res<String> {
    let v = report(db, id)?;
    if v["state"] == "passed" || v["ended"].is_null() { return refused("this run has no faults to repair") }
    let (project, name) = (v["project"].as_str().unwrap_or(""), v["name"].as_str().unwrap_or(""));
    let what = format!("Repair the faults of test run {id}: {project}, {name}{}. Read them with: cowtree chat test report {id}. Repair the product or the script, then run the failed parts again.", said(&v["result"]));
    crate::board::add(db, &what, "todo", project)
}

pub fn ask_file(db: &Connection, project: &str) -> Res<String> {
    let root = hub::option(db, "projects_dir")?;
    if root.is_empty() || !find(&root).without.iter().any(|w| w == project) { return refused("this project is not in the list") }
    crate::board::add(db, &format!("Write TEST.md in the main folder of {project}: every test script and how to run it, whole and in parts. How: cowtree chat test guide."), "todo", project)
}

// --- guide and examples ---

pub const GUIDE: &str = include_str!("../examples/GUIDE.md");
pub struct Example {
    pub id: &'static str,
    pub name: &'static str,
    pub about: &'static str,
    pub with: &'static str,
    files: &'static [(&'static str, &'static str)],
    entry: &'static str,
}
pub const EXAMPLES: [Example; 4] = [
    Example { id: "phone", name: "Phone app", about: "Opens your app on a phone, taps, types, checks each screen, takes pictures", with: "Android, with adb and Python",
        files: &[("phone_test.py", include_str!("../examples/phone/phone_test.py")), ("steps.json", include_str!("../examples/phone/steps.json"))], entry: include_str!("../examples/phone/TEST.md") },
    Example { id: "two-apps", name: "Two apps in one story", about: "A customer app and a shop app on one phone, one after the other", with: "Android, with adb and Python",
        files: &[("phone_test.py", include_str!("../examples/phone/phone_test.py")), ("steps.json", include_str!("../examples/two-apps/steps.json"))], entry: include_str!("../examples/two-apps/TEST.md") },
    Example { id: "web", name: "Website", about: "Opens every page it finds, checks for errors, takes pictures", with: "Playwright", files: &[("walk.mjs", include_str!("../examples/web/walk.mjs"))], entry: include_str!("../examples/web/TEST.md") },
    Example { id: "code", name: "Code", about: "Fast checks with no screen", with: "go test, pytest, cargo or npm", files: &[("code_test.sh", include_str!("../examples/code/code_test.sh"))], entry: include_str!("../examples/code/TEST.md") },
];

pub fn examples() -> Value {
    json!({"guide": GUIDE, "examples": EXAMPLES.iter().map(|e| json!({"id": e.id, "name": e.name, "about": e.about, "with": e.with})).collect::<Vec<_>>()})
}

/// Writes the example into the project and its lines into TEST.md. A file that is there stays as it is.
pub fn copy(id: &str, dir: &Path) -> Res<String> {
    let Some(e) = EXAMPLES.iter().find(|e| e.id == id) else { return refused(format!("examples: {}", EXAMPLES.map(|e| e.id).join(", "))) };
    if !dir.is_dir() { return refused(format!("no folder {}", dir.display())) }
    let to = dir.join("tests/cowtree").join(e.id);
    if to.exists() { return refused(format!("{} is there already", to.display())) }
    fs::create_dir_all(&to)?;
    for (name, text) in e.files {
        let mode = if text.starts_with("#!") { 0o755 } else { 0o644 };
        std::io::Write::write_all(&mut fs::File::options().write(true).create_new(true).mode(mode).open(to.join(name))?, text.as_bytes())?;
    }
    let file = dir.join("TEST.md");
    let old = fs::read_to_string(&file).unwrap_or_default();
    let head = if old.is_empty() { "# Tests\n".to_string() } else { format!("{}\n", old.trim_end()) };
    fs::write(&file, format!("{head}\n{}\n", e.entry.trim()))?;
    Ok(format!("{} is in {}, and TEST.md lists it. Open its files and set them to your app.", e.name, to.display()))
}

pub fn copy_to(db: &Connection, id: &str, project: &str) -> Res<String> {
    let root = hub::option(db, "projects_dir")?;
    let found = find(&root);
    let dir = found.projects.iter().find(|p| p.name == project).map(|p| p.dir.clone()).or_else(|| found.without.iter().find(|w| *w == project).map(|w| Path::new(&root).join(w)));
    let Some(dir) = dir else { return refused("choose a project from the list") };
    copy(id, &dir)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_the_guide_and_the_examples() {
        let t = read("# Tests\n\n## Phone apps\nOn a phone.\n\n    ./a.sh\n    ./b.sh\n\n- Parts: sign-in, car care\n- One part: `./a.sh --only {part}`\n- Needs: Android phone\n- Report: r\n\n## Notes\nno command\n\n## Web\n```sh\nnpx playwright test\n```\n\n```\nnot this\n```\n");
        assert_eq!(t.len(), 2);
        assert_eq!((t[0].run.as_str(), t[0].about.as_str(), t[0].parts.len(), t[0].one.as_str(), t[0].needs.as_str(), t[0].report.as_str()), ("./a.sh\n./b.sh", "On a phone.", 2, "./a.sh --only {part}", "android phone", "r"));
        assert_eq!((t[1].name.as_str(), t[1].run.as_str()), ("Web", "npx playwright test"));
        for e in &EXAMPLES { assert_eq!(read(e.entry).len(), 1, "{}", e.id) }
    }

    #[test]
    fn counts_and_failures() {
        let log = |s: &str| vec![s.to_string()];
        assert_eq!(counts(&log("  2 failed\n  1 skipped\n  10 passed (3s)")), json!({"passed": 10, "failed": 2, "skipped": 1}));
        assert_eq!(counts(&["1 passed; 0 failed; 3 ignored".into(), "4 passed".into()]), json!({"passed": 5, "failed": 0, "skipped": 3}));
        assert_eq!(counts(&log("ok")), Value::Null);
        assert_eq!(failures(&log("ok a\nFAIL b\n--- FAIL: TestX\nfailing is fine\nFAIL b")), ["FAIL b", "--- FAIL: TestX"]);
    }

    #[test]
    fn quoting() { assert_eq!(quote("it's $(x)"), "'it'\\''s $(x)'") }
}
