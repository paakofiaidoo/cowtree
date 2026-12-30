//! The Tests page: every project lists its test scripts in TEST.md; the page program runs them without an agent, one at a time on each line.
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
/// The line of a test that names none and needs no phone.
const HERE: &str = "This computer";

#[derive(Debug, Default, Clone, PartialEq)]
pub struct Test {
    name: String,
    about: String,
    run: String,
    parts: Vec<String>,
    /// The command for one part; {part} stands for its name.
    one: String,
    needs: String,
    /// What the test keeps busy, as TEST.md names it. Tests on one line wait for each other.
    line: String,
    report: String,
    /// The command that runs only the failed tests; {failed} stands for their places.
    failed: String,
    /// The command that runs only what the change on the branch touches.
    changed: String,
}

impl Test {
    fn line(&self) -> String {
        if !self.line.is_empty() { return self.line.clone() }
        match kind(&self.needs) { "android" => "Phone", "iphone" => "iPhone", _ => HERE }.into()
    }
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
            "line" => t.line = short(&hub::clean(&value), 30),
            "report" => t.report = value,
            "failed only" => t.failed = value,
            "changed only" => t.changed = value,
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
    let mut text = format!("{}\n{}\n{}", dir.display(), t.run, t.one);
    for extra in [&t.failed, &t.changed] {
        if !extra.is_empty() { text = format!("{text}\n{extra}") }
    }
    hub::digest(&text)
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

fn kind(needs: &str) -> &'static str {
    if needs.contains("iphone") { "iphone" } else if needs.contains("android") || needs.contains("phone") { "android" } else { "" }
}

/// The phone that a test needs and that is not there: "" when nothing is missing.
fn missing(needs: &str) -> &'static str {
    let kind = kind(needs);
    if kind.is_empty() { return "" }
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
    line: String,
}

/// The tables, with the column that runs from before the lines do not have.
fn tables(db: &Connection) -> Res<()> {
    db.execute_batch(TABLES)?;
    if !has_lines(db)? { db.execute("alter table test_runs add column line text not null default ''", [])?; }
    Ok(())
}

fn has_lines(db: &Connection) -> Res<bool> {
    Ok(db.query_row("select 1 from pragma_table_info('test_runs') where name='line'", [], |_| Ok(())).optional()?.is_some())
}

fn runs(db: &Connection, clause: &str) -> Res<Vec<Run>> {
    if !has_tables(db)? { return Ok(vec![]) }
    let list = |s: String| serde_json::from_str::<Vec<String>>(&s).unwrap_or_default();
    let line = if has_lines(db)? { "line" } else { "''" };
    rows(db, &format!("select id, project, name, parts, dir, commands, report, token, who, state, pid, at, started, ended, result, {line} from test_runs {clause}"), [], |r| {
        Ok(Run { id: r.get(0)?, project: r.get(1)?, name: r.get(2)?, parts: list(r.get(3)?), dir: r.get(4)?, commands: list(r.get(5)?), report: r.get(6)?, token: r.get(7)?, who: r.get(8)?,
            state: r.get(9)?, pid: r.get(10)?, at: r.get(11)?, started: r.get(12)?, ended: r.get(13)?, result: serde_json::from_str(&r.get::<_, String>(14)?).unwrap_or(Value::Null),
            line: Some(r.get::<_, String>(15)?).filter(|l| !l.is_empty()).unwrap_or_else(|| HERE.into()) })
    })
}

impl Run {
    fn same_line(&self, line: &str) -> bool { self.line.to_lowercase() == line.to_lowercase() }
    fn folder(&self) -> PathBuf { hub::hub_dir().join("tests").join(self.id.to_string()) }
    fn code(&self, i: usize) -> Option<i32> { fs::read_to_string(self.folder().join(format!("{i}.rc"))).ok()?.trim().parse().ok() }
    fn json(&self) -> Value {
        let steps: Vec<Value> = self.parts.iter().enumerate().map(|(i, p)| {
            let started = self.folder().join(format!("{i}.log")).exists();
            let state = match self.code(i) { Some(0) => "passed", Some(_) => "failed", None if started && self.state == "runs" => "runs", None if started => "stopped", None => "waits" };
            json!({"name": p, "state": state})
        }).collect();
        let result = if self.state == "runs" && !self.commands.is_empty() { counts(&self.logs()) } else { self.result.clone() };
        json!({"id": self.id, "project": self.project, "name": self.name, "parts": steps, "who": self.who, "state": self.state, "at": self.at, "started": self.started, "ended": self.ended, "result": result, "line": self.line})
    }
    fn logs(&self) -> Vec<String> {
        // A run from outside has no command, only the log that came with its end.
        (0..self.commands.len().max(1)).map_while(|i| tail(&self.folder().join(format!("{i}.log")))).collect()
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
    let commands: Vec<String> = if parts.is_empty() { vec![t.run.clone()] } else { parts.iter().map(|x| t.one.replace("{part}", &quote(x))).collect() };
    queue(db, who, p, t, parts, &commands, seen)
}

/// `only` is "failed" (what failed in the last run) or "changed" (what the branch touches).
pub fn start_only(db: &Connection, who: &str, project: &str, name: &str, only: &str) -> Res<String> {
    let found = find(&hub::option(db, "projects_dir")?);
    let Some(p) = found.projects.iter().find(|p| p.name == project) else { return refused(format!("no project {project} with a TEST.md")) };
    let Some(t) = p.tests.iter().find(|t| t.name == name) else { return refused(format!("no test \"{name}\" in {project}")) };
    if only == "changed" {
        if t.changed.is_empty() { return refused("TEST.md has no line \"Changed only\" for this test") }
        return queue(db, who, p, t, &[], std::slice::from_ref(&t.changed), "");
    }
    let dir = p.dir.to_string_lossy();
    let Some(last) = runs(db, "where state in ('passed','failed') order by id desc limit 200")?.into_iter().find(|r| r.dir == dir && r.name == t.name) else { return refused("it has no run to take the failures from") };
    if last.state == "passed" { return refused("nothing failed in the last run") }
    let bad: Vec<String> = last.parts.iter().enumerate().filter(|(i, x)| last.code(*i) != Some(0) && t.parts.contains(x)).map(|(_, x)| x.clone()).collect();
    if !bad.is_empty() && t.one.contains("{part}") {
        let commands: Vec<String> = bad.iter().map(|x| t.one.replace("{part}", &quote(x))).collect();
        return queue(db, who, p, t, &bad, &commands, "");
    }
    if t.failed.is_empty() { return refused("TEST.md has no line \"Failed only\" for this test") }
    let mut places: Vec<String> = vec![];
    for c in last.result["cases"].as_array().into_iter().flatten() {
        let at = c["at"].as_str().filter(|a| !a.is_empty()).or_else(|| c["name"].as_str()).unwrap_or("");
        let at = quote(at);
        if !places.contains(&at) { places.push(at) }
    }
    if places.is_empty() { return refused("the last run names no failed test. Run it whole") }
    queue(db, who, p, t, &[], &[t.failed.replace("{failed}", &places.join(" "))], "")
}

fn queue(db: &Connection, who: &str, p: &Project, t: &Test, parts: &[String], commands: &[String], seen: &str) -> Res<String> {
    let phone = missing(&t.needs);
    if !phone.is_empty() { return refused(format!("no {phone} is connected")) }
    let key = digest(&p.dir, t);
    let (project, name) = (p.name.as_str(), t.name.as_str());
    let dir = p.dir.to_string_lossy().into_owned();
    let line = t.line();
    hub::write(db, |db| {
        tables(db)?;
        if !allowed(db, &key)? {
            if who != "user" { return refused("this command is new or changed. The person runs it once on the Tests page first") }
            if seen != key { return refused("The command is new or changed. Look at it first.") }
            db.execute("insert or ignore into test_ok values(?,?)", params![key, now()])?;
        }
        if one(db, "select 1 from test_runs where dir=? and name=? and state in ('waits','runs')", params![dir, name], |_| Ok(()))?.is_some() { return refused(format!("{name} runs or waits already")) }
        db.execute("insert into test_runs(project,name,parts,dir,commands,report,token,who,at,line) values(?,?,?,?,?,?,?,?,?,?)",
            params![project, name, json!(parts).to_string(), dir, json!(commands).to_string(), t.report, hub::token_urlsafe(24), who, now(), line])?;
        let id = db.last_insert_rowid();
        event(db, who, "test", &format!("run {id}: {project}, {name}"))?;
        let first = !runs(db, &format!("where state in ('waits','runs') and id<{id}"))?.iter().any(|r| !r.commands.is_empty() && r.same_line(&line));
        Ok(if first { format!("run {id} starts: {name}") } else { format!("run {id} waits for its turn on the line {line}: {name}") })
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

/// A run that something else drives (a phone script, a job elsewhere) tells the page that it started.
pub fn outside_start(db: &Connection, who: &str, project: &str, name: &str) -> Res<i64> {
    let found = find(&hub::option(db, "projects_dir")?);
    let Some(p) = found.projects.iter().find(|p| p.name == project) else { return refused(format!("no project {project} with a TEST.md")) };
    let name = short(&hub::clean(name.trim()), 60);
    if name.is_empty() { return refused("give the name of the run") }
    let test = p.tests.iter().find(|t| t.name == name);
    let report = test.map_or("", |t| t.report.as_str());
    let line = test.map_or("Elsewhere".into(), Test::line);
    let dir = p.dir.to_string_lossy().into_owned();
    hub::write(db, |db| {
        tables(db)?;
        db.execute("insert into test_runs(project,name,parts,dir,commands,report,token,who,state,at,started,line) values(?1,?2,'[]',?3,'[]',?4,?5,?6,'runs',?7,?7,?8)",
            params![project, name, dir, report, hub::token_urlsafe(24), who, now(), line])?;
        let id = db.last_insert_rowid();
        fs::DirBuilder::new().recursive(true).mode(0o700).create(hub::hub_dir().join("tests").join(id.to_string()))?;
        event(db, who, "test", &format!("run {id}: {project}, {name}"))?;
        Ok(id)
    })
}

fn outside(db: &Connection, who: &str, id: i64) -> Res<Run> {
    let Some(r) = runs(db, &format!("where id={id}"))?.into_iter().next() else { return refused(format!("no test run {id}")) };
    if !r.commands.is_empty() || r.ended.is_some() { return refused(format!("run {id} is not an open run from outside")) }
    if who != "user" && who != r.who { return refused("only the person, or the agent that started it, reports it") }
    Ok(r)
}

/// `of` is the number of tests in all.
pub fn outside_step(db: &Connection, who: &str, id: i64, passed: i64, failed: i64, of: i64) -> Res<String> {
    outside(db, who, id)?;
    db.execute("update test_runs set result=? where id=?", params![json!({"passed": passed, "failed": failed, "skipped": 0, "of": of}).to_string(), id])?;
    Ok(format!("run {id}: {passed} passed, {failed} failed of {of}"))
}

pub fn outside_end(db: &Connection, who: &str, id: i64, state: &str, log: Option<&Path>) -> Res<String> {
    let r = outside(db, who, id)?;
    if !["passed", "failed"].contains(&state) { return refused("the end is passed or failed") }
    if let Some(log) = log {
        let Some(text) = tail(log) else { return refused(format!("cannot read {}", log.display())) };
        fs::write(r.folder().join("0.log"), text)?;
    }
    let mut result = outcome(db, &r)?;
    // The counts that were told on the way stand when the log gives none.
    if result["passed"].is_null() {
        for key in ["passed", "failed", "skipped"] {
            if !r.result[key].is_null() { result[key] = r.result[key].clone() }
        }
    }
    hub::write(db, |db| Ok(db.execute("update test_runs set state=?, ended=?, result=? where id=? and ended is null", params![state, now(), result.to_string(), id])?))?;
    Ok(format!("run {id} is {state}{}", said(&result)))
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

/// One look: ends what is over, then starts the next one of each free line. The files tell the result, so a restart of the page loses no run.
pub fn step(db: &Connection) -> Res<()> {
    let mut busy: Vec<String> = vec![];
    for r in runs(db, "where state='runs'")? {
        // A run from outside holds no line: nothing here knows when its script dies.
        if r.commands.is_empty() { continue }
        let codes: Vec<_> = (0..r.commands.len()).map(|i| r.code(i)).collect();
        let state = if codes.iter().all(Option::is_some) {
            if codes.iter().all(|c| *c == Some(0)) { "passed" } else { "failed" }
        } else if alive(r.pid) {
            busy.push(r.line);
            continue
        } else { "lost" };
        // The last file may have come between the two looks.
        if state == "lost" && (0..r.commands.len()).all(|i| r.code(i).is_some()) { return step(db) }
        let result = outcome(db, &r)?;
        hub::write(db, |db| {
            let n = db.execute("update test_runs set state=?, ended=?, result=? where id=? and state='runs'", params![state, now(), result.to_string(), r.id])?;
            if n > 0 && r.who != "user" { hub::tell(db, "system", &r.who, &format!("TEST RUN {} {}: {}, {}{}{}\nRead it: cowtree chat test report {}", r.id, state.to_uppercase(), r.project, r.name, said(&result), told(&result, 5), r.id))?; }
            Ok(())
        })?;
    }
    for r in runs(db, "where state='waits' order by id")? {
        if busy.iter().any(|l| r.same_line(l)) { continue }
        // An agent that locked the phone keeps it: the tests of others wait.
        if crate::locks::holder(db, &r.line.to_lowercase(), &r.who)?.is_some() { continue }
        match begin(&r) {
            Ok(pid) => {
                db.execute("update test_runs set state='runs', pid=?, started=? where id=? and state='waits'", params![pid, now(), r.id])?;
                busy.push(r.line);
            }
            Err(e) => { db.execute("update test_runs set state='lost', started=?1, ended=?1, result=?2 where id=?3", params![now(), json!({"why": short(&e.to_string(), 200)}).to_string(), r.id])?; }
        }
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

#[derive(Debug, Default, PartialEq)]
struct Case {
    name: String,
    at: String,
    error: String,
}

/// The failed tests of a log, each with its first error and the file and line.
fn cases(logs: &[String]) -> Vec<Case> {
    static NAMED: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^\s*(?:FAIL(?:ED)?\s+|--- FAIL:\s*|not ok\b[\s\d-]*|[✘✗✖×]\s*(?:\d+\s+)?|\d+\)\s+)(\S.*)$|^\s*test (\S.*?) \.\.\. FAILED").expect("regex"));
    static TAIL_WORDS: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?:\s*\([\d.]+\s*m?s\)|\s*\(retry #\d+\)|[\s─═]+|\s*\[E\])$").expect("regex"));
    static PLACE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"[\w./\\-]+\.(?:tsx?|jsx?|mjs|php|go|rs|py|dart|kt|java|rb|sh):\d+").expect("regex"));
    static WHY: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)error|exception|expected|failed asserting|panicked|assert|:\d+: ").expect("regex"));
    let mut out: Vec<Case> = vec![];
    for log in logs {
        let lines: Vec<&str> = log.lines().collect();
        for (i, line) in lines.iter().enumerate() {
            let Some(c) = NAMED.captures(line) else { continue };
            let mut name = c.get(1).or_else(|| c.get(2)).map_or("", |m| m.as_str()).to_string();
            let mut error = String::new();
            if line.trim_start().starts_with("FAILED ") && let Some((test, why)) = name.split_once(" - ") { (name, error) = (test.to_string(), why.to_string()) }
            loop {
                let cut = TAIL_WORDS.replace(&name, "").into_owned();
                if cut == name { break }
                name = cut;
            }
            let name = short(name.trim(), 200);
            if name.is_empty() { continue }
            let after = || lines[i + 1..].iter().take(14).take_while(|l| !NAMED.is_match(l));
            if error.is_empty() { error = after().map(|l| l.trim()).find(|l| WHY.is_match(l)).unwrap_or("").to_string() }
            let at = std::iter::once(line).chain(after()).find_map(|l| PLACE.find(l)).map_or(String::new(), |m| m.as_str().to_string());
            let error = short(error.trim(), 220);
            let room = out.len() < 60;
            match out.iter_mut().find(|x| x.name == name) {
                Some(x) => {
                    if x.at.is_empty() { x.at = at }
                    if x.error.is_empty() { x.error = error }
                }
                None if room => out.push(Case { name, at, error }),
                None => {}
            }
        }
    }
    out
}

/// What the run leaves behind: the counts, the failed tests and, for the same command as before, what changed.
fn outcome(db: &Connection, r: &Run) -> Res<Value> {
    let logs = r.logs();
    let found = cases(&logs);
    let mut result = counts(&logs);
    let before = runs(db, &format!("where state in ('passed','failed') and id<{} order by id desc limit 200", r.id))?.into_iter().find(|p| p.dir == r.dir && p.name == r.name && p.commands == r.commands);
    if result.is_null() && found.is_empty() && before.is_none() { return Ok(result) }
    if result.is_null() { result = json!({}) }
    if let Some(p) = before {
        let old: Vec<String> = p.result["cases"].as_array().into_iter().flatten().filter_map(|c| c["name"].as_str().map(String::from)).collect();
        result["since"] = json!({"run": p.id, "new": found.iter().filter(|c| !old.contains(&c.name)).map(|c| c.name.clone()).collect::<Vec<_>>(),
            "fixed": old.iter().filter(|n| !found.iter().any(|c| &c.name == *n)).count()});
    }
    result["cases"] = found.into_iter().map(|c| json!({"name": c.name, "at": c.at, "error": c.error})).collect::<Vec<_>>().into();
    Ok(result)
}

/// The change since the last run and the first `most` failed tests, in as few lines as say it.
fn told(result: &Value, most: usize) -> String {
    let mut out = String::new();
    let new: Vec<&str> = result["since"]["new"].as_array().into_iter().flatten().filter_map(Value::as_str).collect();
    if !result["since"].is_null() { out = format!("\nsince run {}: {} new, {} fixed", result["since"]["run"], new.len(), result["since"]["fixed"]) }
    let all: Vec<&Value> = result["cases"].as_array().into_iter().flatten().collect();
    for c in all.iter().take(most) {
        let (name, at, error) = (c["name"].as_str().unwrap_or(""), c["at"].as_str().unwrap_or(""), c["error"].as_str().unwrap_or(""));
        out.push_str(&format!("\n  {}{name}", if new.contains(&name) { "NEW " } else { "" }));
        if !at.is_empty() && !name.contains(at) { out.push_str(&format!("\n    at {at}")) }
        if !error.is_empty() { out.push_str(&format!("\n    {error}")) }
    }
    if all.len() > most { out.push_str(&format!("\n  and {} more", all.len() - most)) }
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

/// Short by default: the counts, the failed tests and where the log is. `full` adds the end of the log.
pub fn report_text(db: &Connection, id: i64, full: bool) -> Res<String> {
    let v = report(db, id)?;
    let s = |k: &str| v[k].as_str().unwrap_or("").to_string();
    let folder = runs(db, &format!("where id={id}"))?.first().map(|r| r.folder().display().to_string()).unwrap_or_default();
    let mut out = format!("run {id} · {} · {} · {}{}", s("project"), s("name"), s("state"), said(&v["result"]));
    out.push_str(&told(&v["result"], if full { 60 } else { 15 }));
    let bad = v["result"]["cases"].as_array().is_none_or(Vec::is_empty);
    if bad && s("state") != "passed" {
        // A crash names no test, so its error lines are the report.
        let lines: Vec<String> = v["failures"].as_array().into_iter().flatten().filter_map(|f| Some(format!("  {}", f.as_str()?))).take(8).collect();
        let end = s("end");
        let last: Vec<&str> = end.lines().rev().take(8).collect();
        out.push_str(&format!("\n{}", if lines.is_empty() { last.into_iter().rev().collect::<Vec<_>>().join("\n") } else { lines.join("\n") }));
    }
    out.push_str(&format!("\nlogs: {folder}"));
    if !s("folder").is_empty() { out.push_str(&format!("\nreport folder in the project: {}", s("folder"))) }
    if full { out.push_str(&format!("\nend of the log:\n{}", s("end"))) }
    Ok(out)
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
        assert_eq!((t[0].line(), t[1].line()), ("Phone".into(), HERE.into()));
    }

    #[test]
    fn a_test_names_its_line() {
        let line = |s: &str| read(&format!("## A\n\n    ./a.sh\n\n{s}\n"))[0].line();
        assert_eq!((line("- Line: AWS"), line("- Line: Bench\n- Needs: android phone"), line("- Needs: iPhone")), ("AWS".into(), "Bench".into(), "iPhone".into()));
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
    fn failed_tests_with_place_and_error() {
        let one = |s: &str| cases(&[s.to_string()]);
        let play = "  ✘  5 [guest] › tests/e2e/a.spec.ts:27:9 › opens (7.9s)\n  ok 6 b\n  1) [guest] › tests/e2e/a.spec.ts:27:9 › opens ─────\n\n    Error: expect(received).toBe(expected)\n";
        assert_eq!(one(play), [Case { name: "[guest] › tests/e2e/a.spec.ts:27:9 › opens".into(), at: "tests/e2e/a.spec.ts:27".into(), error: "Error: expect(received).toBe(expected)".into() }]);
        let go = one("--- FAIL: TestX (0.10s)\n    x_test.go:12: got 1, want 2\nFAIL\n");
        assert_eq!((go[0].name.as_str(), go[0].at.as_str(), go[0].error.as_str()), ("TestX", "x_test.go:12", "x_test.go:12: got 1, want 2"));
        let py = one("FAILED tests/a.py::test_b - AssertionError: no\n");
        assert_eq!((py[0].name.as_str(), py[0].error.as_str()), ("tests/a.py::test_b", "AssertionError: no"));
        assert_eq!(one("test suite::reads ... FAILED\n")[0].name, "suite::reads");
        assert!(one("FAILURES!\nall good\n").is_empty());
    }

    #[test]
    fn quoting() { assert_eq!(quote("it's $(x)"), "'it'\\''s $(x)'") }
}
