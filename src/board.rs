//! What the page shows beside the chat: the work board, pull requests, progress of the to-do files, and test runs.
use crate::hub::{self, Res, refused};
use regex::Regex;
use rusqlite::{Connection, Params, params, types::ValueRef};
use serde_json::{Map, Value, json};
use std::collections::HashMap;
use std::io::Read;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::{Arc, LazyLock, Mutex, PoisonError, mpsc};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

pub const STAGES: [(&str, &str); 11] = [("backlog", "Backlog"), ("todo", "To do"), ("mocking", "Mocking"), ("approval", "Needs approval"), ("questions", "Questions"),
    ("progress", "In progress"), ("check", "Waiting for a check"), ("needtest", "Needs testing"), ("testing", "Testing"), ("blocked", "Blocked"), ("done", "Done")];
pub const TEST: [&str; 3] = ["check", "needtest", "testing"];
/// Where gh may be when it is not in PATH.
pub const GH_FALLBACK: &str = "/opt/homebrew/bin:/usr/local/bin";
const KEEP: usize = 60;

// --- shared with the page ---

/// The rows of a query as JSON objects, with the types that the database gives.
pub fn rows(db: &Connection, sql: &str, p: impl Params) -> Res<Vec<Map<String, Value>>> {
    let mut q = db.prepare(sql)?;
    let names: Vec<String> = q.column_names().iter().map(|s| s.to_string()).collect();
    let mut found = q.query(p)?;
    let mut out = Vec::new();
    while let Some(r) = found.next()? {
        let mut row = Map::new();
        for (i, n) in names.iter().enumerate() {
            let v = match r.get_ref(i)? {
                ValueRef::Null => Value::Null,
                ValueRef::Integer(x) => x.into(),
                ValueRef::Real(x) => x.into(),
                ValueRef::Text(x) | ValueRef::Blob(x) => String::from_utf8_lossy(x).into(),
            };
            row.insert(n.clone(), v);
        }
        out.push(row);
    }
    Ok(out)
}

pub fn text<'a>(row: &'a Map<String, Value>, key: &str) -> &'a str {
    row.get(key).and_then(Value::as_str).unwrap_or("")
}

/// As `if x` in Python.
pub fn truthy(v: Option<&Value>) -> bool {
    match v {
        None | Some(Value::Null) => false,
        Some(Value::Bool(b)) => *b,
        Some(Value::Number(n)) => n.as_f64() != Some(0.0),
        Some(Value::String(s)) => !s.is_empty(),
        Some(Value::Array(a)) => !a.is_empty(),
        Some(Value::Object(o)) => !o.is_empty(),
    }
}

/// As `str(x)` in Python, for the simple types.
pub fn words(v: &Value) -> String {
    match v {
        Value::String(s) => s.clone(),
        Value::Null => "None".into(),
        Value::Bool(b) => if *b { "True" } else { "False" }.into(),
        other => other.to_string(),
    }
}

pub fn mtime(path: &Path) -> Option<f64> {
    seconds(path.metadata().ok()?.modified().ok()?)
}

fn seconds(t: SystemTime) -> Option<f64> {
    Some(t.duration_since(UNIX_EPOCH).ok()?.as_secs_f64())
}

pub struct Ran {
    pub ok: bool,
    pub out: Vec<u8>,
    pub err: Vec<u8>,
}

/// Runs a command to its end; None when it took longer than the limit.
pub fn run(cmd: &mut Command, limit: Duration) -> std::io::Result<Option<Ran>> {
    let mut child = cmd.stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn()?;
    let pipes: [Option<Box<dyn Read + Send>>; 2] = [child.stdout.take().map(|p| Box::new(p) as _), child.stderr.take().map(|p| Box::new(p) as _)];
    let [out, err] = pipes.map(|pipe| {
        let (tx, rx) = mpsc::channel();
        std::thread::spawn(move || {
            let mut all = Vec::new();
            if let Some(mut p) = pipe {
                let _ = p.read_to_end(&mut all);
            }
            let _ = tx.send(all);
        });
        rx
    });
    let end = Instant::now() + limit;
    let left = || end.saturating_duration_since(Instant::now());
    // The pipes close when the program ends, so waiting for them needs no polling.
    if let (Ok(out), Ok(err)) = (out.recv_timeout(left()), err.recv_timeout(left())) {
        loop {
            if let Some(s) = child.try_wait()? {
                return Ok(Some(Ran { ok: s.success(), out, err }));
            }
            if left().is_zero() { break }
            std::thread::sleep(Duration::from_millis(5));
        }
    }
    let _ = child.kill();
    child.wait()?;
    Ok(None)
}

// --- the board ---

fn label(stage: &str) -> Option<&'static str> {
    STAGES.iter().find(|s| s.0 == stage).map(|s| s.1)
}

/// The column of a task. The status decides when it is stricter: finished work needs a test until somebody accepts it.
fn stage_of(t: &Map<String, Value>, log: &[Value]) -> &'static str {
    let (status, stage) = (text(t, "status"), text(t, "stage"));
    // Closed without work: a rule to keep, or the second copy of a card. No column shows them.
    if status == "accepted" && stage == "rule" { return "rule" }
    if status == "accepted" && stage == "joined" { return "joined" }
    if status == "accepted" && stage == "talk" { return "talk" }
    if status == "accepted" { return "done" }
    if status == "done" { return match stage { "testing" => "testing", "needtest" => "needtest", _ => "check" } }
    if status == "back" && (stage.is_empty() || TEST.contains(&stage)) { return "progress" }
    if let Some(s) = STAGES.iter().find(|s| s.0 == stage) { return s.0 }
    let started = log.iter().any(|l| matches!(l["what"].as_str(), Some("progress" | "claimed")));
    if !text(t, "agent").is_empty() && started { "progress" } else { "todo" }
}

pub fn tasks(db: &Connection) -> Res<Vec<Value>> {
    let mut logs: HashMap<i64, Vec<Value>> = HashMap::new();
    for mut l in rows(db, "select task, actor, what, text, at from task_log order by id", [])? {
        if let Some(id) = l.shift_remove("task").and_then(|v| v.as_i64()) {
            logs.entry(id).or_default().push(Value::Object(l));
        }
    }
    let mut out = Vec::new();
    for mut t in rows(db, "select id, agent, giver, text, status, at, stage, pos, title, product, link, percent, urgent, source from tasks", [])? {
        let id = t["id"].as_i64().unwrap_or(0);
        let log = logs.remove(&id).unwrap_or_default();
        let stage = stage_of(&t, &log);
        // New work without a place stands first.
        let pos = text(&t, "pos").trim().parse::<f64>().map_or_else(|_| json!(-id), |p| json!(p));
        t.insert("log".into(), log.into());
        t.insert("stage".into(), stage.into());
        t.insert("pos".into(), pos);
        out.push(Value::Object(t));
    }
    out.sort_by(|a, b| a["pos"].as_f64().unwrap_or(0.0).total_cmp(&b["pos"].as_f64().unwrap_or(0.0)));
    Ok(out)
}

/// The person drags a card. Done accepts the work; out of Done opens it again.
pub fn move_task(db: &Connection, id: i64, stage: &str, before: Option<i64>) -> Res<String> {
    let Some(to) = label(stage) else { return refused(format!("no column {stage}")) };
    let (t, all) = (hub::get_task(db, id)?, tasks(db)?);
    let old = all.iter().find(|x| x["id"] == id).and_then(|x| x["stage"].as_str()).unwrap_or("");
    let from = label(old).unwrap_or("");
    if old != stage {
        if stage == "done" {
            if t.status == "done" {
                hub::accept(db, &t, "user", "The person moved it to Done")?;
            } else {
                db.execute("update tasks set status='accepted' where id=?", [id])?;
                hub::log_task(db, id, "user", "accepted", "The person moved it to Done")?;
                hub::close_order(db, id)?;
                if !t.agent.is_empty() {
                    hub::post(db, "user", &t.agent, &format!("Task {id} is accepted: the person moved it to Done"), false, None, &[])?;
                }
            }
        } else {
            let test = TEST.contains(&stage);
            if t.status == "accepted" { hub::undo_points(db, &t, "The person opened it again", "user")? }
            let open = t.status == "accepted" || t.status == "done" && !test || t.status == "back" && test;
            db.execute("update tasks set status=?, stage=? where id=?", params![if open { "open" } else { &t.status }, stage, id])?;
            hub::log_task(db, id, "user", &format!("moved to {to}"), &format!("before: {from}"))?;
            if !t.agent.is_empty() {
                let what = hub::short(if t.title.is_empty() { &t.text } else { &t.title }, 140);
                hub::post(db, "user", &t.agent, &format!("The person moved task {id} to {to} (before: {from}): {what}"), false, None, &[])?;
            }
        }
        hub::event(db, "user", "move", &format!("task {id}"))?;
    }
    let mut order: Vec<i64> = all.iter().filter(|x| x["stage"] == stage).filter_map(|x| x["id"].as_i64()).filter(|x| *x != id).collect();
    let at = before.and_then(|b| order.iter().position(|x| *x == b)).unwrap_or(order.len());
    order.insert(at, id);
    for (n, x) in order.iter().enumerate() {
        db.execute("update tasks set pos=? where id=?", params![(n + 1).to_string(), x])?;
    }
    Ok(format!("task {id} is in {to}"))
}

/// New work from the person. The backlog tells nobody; every other column is an order that the master hands out.
/// The person writes on a card. The agent that holds the work gets it as a message.
pub fn comment(db: &Connection, id: i64, text: &str) -> Res<String> {
    let Some(agent) = hub::one(db, "select agent from tasks where id=?", [id], |r| r.get::<_, String>(0))? else { return refused(format!("no task {id}")) };
    hub::log_task(db, id, "user", "comment", text)?;
    let active = hub::one(db, "select 1 from agents where name=? and status='active'", [&agent], |_| Ok(()))?.is_some();
    if active { hub::say(db, &agent, &format!("COMMENT on task {id}: {text}"))?; }
    Ok(if active { format!("{agent} gets it") } else { "saved on the card".into() })
}

/// The person gives a card to a seat from the page.
pub fn give(db: &Connection, id: i64, to: &str) -> Res<String> {
    let Some(old) = hub::one(db, "select agent from tasks where id=? and status<>'accepted'", [id], |r| r.get::<_, String>(0))? else { return refused(format!("no open task {id}")) };
    if hub::one(db, "select 1 from agents where name=? and status='active'", [to], |_| Ok(()))?.is_none() { return refused(format!("no seat {to} here")) }
    db.execute("update tasks set agent=? where id=?", [to, &id.to_string()])?;
    hub::log_task(db, id, "user", &format!("given to {to}"), &format!("before: {}", if old.is_empty() { "nobody" } else { &old }))?;
    hub::say(db, to, &format!("Task {id} is yours now."))?;
    Ok(format!("{to} has T{id}"))
}

pub fn add(db: &Connection, what: &str, stage: &str, product: &str) -> Res<String> {
    let to = match label(stage) {
        Some(l) if !["done", "approval", "questions", "check"].contains(&stage) => l,
        _ => return refused("new work does not start there"),
    };
    let id = if stage == "backlog" {
        let open = hub::rows(db, "select id, text from tasks where status<>'accepted'", [], hub::id_text)?;
        hub::not_again(&open, what, false)?;
        db.execute("insert into tasks(agent,giver,text,at,title) values('','user',?,?,?)", params![what, hub::now(), hub::title_of(what)])?;
        let id = db.last_insert_rowid();
        hub::log_task(db, id, "user", "typed on the page", "recorded")?;
        hub::event(db, "user", "order", &format!("task {id}"))?;
        id
    } else {
        hub::order(db, "user", what, "", false)?;
        db.query_row("select max(id) from tasks", [], |r| r.get(0))?
    };
    db.execute("update tasks set stage=?, product=? where id=?", params![stage, hub::short(&hub::clean(product), 30), id])?;
    Ok(format!("task {id} is in {to}"))
}

// --- pull requests ---

fn query() -> String {
    let part = |name: &str, filter: &str| format!("{name}: search(query:\"is:pr author:@me {filter}\", type:ISSUE, first:100) {{ issueCount nodes {{ ... on PullRequest {{
  number title url isDraft updatedAt mergedAt mergeable headRefName baseRefName headRefOid repository {{ name nameWithOwner }}
  commits(last:1) {{ nodes {{ commit {{ statusCheckRollup {{ state }} }} }} }} mergeCommit {{ statusCheckRollup {{ state }} }} }} }} }}");
    format!("{{ {} {} }}", part("open", "is:open archived:false sort:updated-desc"), part("merged", "is:merged sort:updated-desc"))
}

fn pull(n: &Value) -> Option<Value> {
    let check = n["commits"]["nodes"][0]["commit"]["statusCheckRollup"]["state"].as_str().unwrap_or("");
    let merged = truthy(n.get("mergedAt"));
    let state = if merged { "merged" }
        else if n["mergeable"] == "CONFLICTING" { "conflict" }
        else if matches!(check, "FAILURE" | "ERROR") { "bad" }
        else if truthy(n.get("isDraft")) { "draft" }
        else if check == "SUCCESS" { "ready" }
        else if matches!(check, "PENDING" | "EXPECTED") { "runs" }
        else { "open" };
    let mut out = json!({"repo": n.get("repository")?.get("name")?, "number": n.get("number")?, "title": n.get("title")?, "url": n.get("url")?,
        "branch": n.get("headRefName")?, "state": state, "at": if merged { n.get("mergedAt")? } else { n.get("updatedAt")? }});
    if let Some(run) = n["mergeCommit"]["statusCheckRollup"]["state"].as_str().filter(|_| merged) { out["deploy"] = run.into() }
    if let Some(head) = n.get("headRefOid").filter(|h| h.is_string()) { out["head"] = head.clone() }
    if let Some(base) = n.get("baseRefName").filter(|b| b.is_string()) { out["base"] = base.clone() }
    Some(out)
}

fn pull_lists(raw: &[u8]) -> Option<Value> {
    let d: Value = serde_json::from_slice(raw).ok()?;
    let list = |k: &str| -> Option<Vec<Value>> { d["data"][k]["nodes"].as_array()?.iter().filter(|n| truthy(Some(n))).map(pull).collect() };
    Some(json!({"open": list("open")?, "merged": list("merged")?, "total": d["data"]["open"].get("issueCount")?, "at": hub::now()}))
}

fn which(name: &str, folders: &str) -> Option<PathBuf> {
    std::env::split_paths(folders).filter(|d| !d.as_os_str().is_empty()).map(|d| d.join(name)).find(|f| f.metadata().is_ok_and(|m| m.is_file() && m.permissions().mode() & 0o111 != 0))
}

struct Pulls {
    asked: Option<Instant>,
    data: Value,
    /// (owner/name, number) of the open ones, which the page does not get.
    full: Vec<(String, i64)>,
    /// An action changed something, so the next reader waits for GitHub.
    dirty: bool,
}

pub struct Listed {
    pub full: String,
    pub title: String,
    pub url: String,
}

/// An open pull request as GitHub listed it.
pub fn listed(db: &Connection, repo: &str, number: i64) -> Option<Listed> {
    pulls_page(db).ok()?;
    let p = PULLS.lock().unwrap_or_else(PoisonError::into_inner);
    let one = p.data["open"].as_array()?.iter().find(|x| x["repo"] == repo && x["number"] == number)?;
    let full = p.full.iter().find(|f| f.1 == number && f.0.rsplit('/').next() == Some(repo))?;
    Some(Listed { full: full.0.clone(), title: one["title"].as_str()?.into(), url: one["url"].as_str()?.into() })
}

pub fn forget_pulls() {
    PULLS.lock().unwrap_or_else(PoisonError::into_inner).dirty = true;
}

pub fn gh() -> Option<PathBuf> {
    which("gh", &std::env::var("PATH").unwrap_or_default()).or_else(|| which("gh", GH_FALLBACK))
}

fn owners(raw: &[u8]) -> Vec<(String, i64)> {
    let d: Value = serde_json::from_slice(raw).unwrap_or_default();
    let nodes = d["data"]["open"]["nodes"].as_array().cloned().unwrap_or_default();
    nodes.iter().filter_map(|n| Some((n["repository"]["nameWithOwner"].as_str()?.into(), n["number"].as_i64()?))).collect()
}

static PULLS: LazyLock<Mutex<Pulls>> = LazyLock::new(|| Mutex::new(Pulls { asked: None, data: json!({"open": [], "merged": [], "total": 0, "error": "", "at": 0}), full: Vec::new(), dirty: false }));

/// Asks GitHub with the gh tool of the person, at most once a minute, and only while somebody looks at the page.
/// gh is searched in PATH, then in the folders of `fallback`.
/// Asks GitHub and keeps the old list when there is no answer. The lock is not held while GitHub is asked.
fn ask(fallback: &str) {
    // One question at a time, so that a reader without a list waits for the one that runs.
    static FETCH: Mutex<()> = Mutex::new(());
    let _one = FETCH.lock().unwrap_or_else(PoisonError::into_inner);
    {
        let mut p = PULLS.lock().unwrap_or_else(PoisonError::into_inner);
        if !p.dirty && p.asked.is_some_and(|t| t.elapsed() < Duration::from_secs(60)) { return }
        p.asked = Some(Instant::now());
        p.dirty = false;
    }
    let gh = which("gh", &std::env::var("PATH").unwrap_or_default()).or_else(|| which("gh", fallback));
    let answer = match gh {
        None => Err("The gh tool of GitHub is not installed. Install it, then run: gh auth login"),
        Some(gh) => match run(Command::new(gh).args(["api", "graphql", "-f", &format!("query={}", query())]).current_dir("/"), Duration::from_secs(30)) {
            Ok(None) => Err("GitHub did not answer in 30 seconds"),
            Ok(Some(r)) => pull_lists(&r.out).map(|d| (d, owners(&r.out))).ok_or("GitHub gave no list. Check with: gh auth status"),
            Err(_) => Err("GitHub gave no list. Check with: gh auth status"),
        },
    };
    let mut p = PULLS.lock().unwrap_or_else(PoisonError::into_inner);
    match answer {
        Ok((d, full)) => { p.data = d; p.full = full; p.data["error"] = "".into() }
        Err(why) => p.data["error"] = why.into(),
    }
}

pub fn pulls_json(fallback: &str) -> String {
    ask(fallback);
    crate::web::dumps(&PULLS.lock().unwrap_or_else(PoisonError::into_inner).data)
}

/// The last list the hub saved, so that the page has one after a restart and without the internet.
fn load(db: &Connection) -> Res<()> {
    let mut p = PULLS.lock().unwrap_or_else(PoisonError::into_inner);
    if p.data["at"].as_f64().unwrap_or(0.0) > 0.0 { return Ok(()) }
    let Ok(copy) = serde_json::from_str::<Value>(&hub::option(db, "pulls_copy")?) else { return Ok(()) };
    let error = p.data["error"].clone();
    p.data = copy["data"].clone();
    p.data["error"] = error;
    p.full = serde_json::from_value(copy["full"].clone()).unwrap_or_default();
    Ok(())
}

/// Asks GitHub when the list is old and saves what came.
pub fn pulls_refresh(db: &Connection) -> Res<()> {
    load(db)?;
    ask(GH_FALLBACK);
    let copy = {
        let p = PULLS.lock().unwrap_or_else(PoisonError::into_inner);
        if p.data["at"].as_f64().unwrap_or(0.0) == 0.0 { return Ok(()) }
        crate::web::dumps(&json!({"data": p.data, "full": p.full}))
    };
    if copy != hub::option(db, "pulls_copy")? { hub::set_option(db, "pulls_copy", &copy)? }
    Ok(())
}

/// The list for the page: the copy at once; GitHub is waited for only when there is no list yet or an action changed one.
pub fn pulls_page(db: &Connection) -> Res<String> {
    load(db)?;
    let wait = { let p = PULLS.lock().unwrap_or_else(PoisonError::into_inner); p.dirty || p.data["at"].as_f64().unwrap_or(0.0) == 0.0 };
    if wait { pulls_refresh(db)? }
    Ok(crate::web::dumps(&PULLS.lock().unwrap_or_else(PoisonError::into_inner).data))
}

const FOLLOWS: &str = "create table if not exists task_pulls(task integer primary key, url text not null, state text not null, head text not null, told text not null default '')";
/// A merge that is older than this when the hub first sees it moves no card.
const FRESH: f64 = 86400.0;

struct Pull {
    url: String,
    state: String,
    head: String,
    title: String,
    /// Merged long before the hub looked.
    old: bool,
    branch: String,
}

fn known_pulls() -> Vec<Pull> {
    let p = PULLS.lock().unwrap_or_else(PoisonError::into_inner);
    let of = |k: &str| p.data[k].as_array().cloned().unwrap_or_default();
    of("open").iter().chain(&of("merged")).map(|x| {
        let s = |k: &str| x[k].as_str().unwrap_or("").to_string();
        let at = chrono::DateTime::parse_from_rfc3339(&s("at")).map_or(0.0, |d| d.timestamp() as f64);
        Pull { url: s("url"), state: s("state"), head: s("head"), title: s("title"), old: s("state") == "merged" && hub::now() - at > FRESH, branch: s("branch") }
    }).collect()
}

/// The task that a branch names: T123-topic.
fn task_of(branch: &str) -> Option<i64> {
    let digits = branch.strip_prefix('T')?.split('-').next()?;
    digits.parse().ok()
}

/// What the pull request of a task was at the last look.
pub fn state_of(db: &Connection, id: i64) -> Res<Option<String>> {
    if hub::one(db, "select 1 from sqlite_master where type='table' and name='task_pulls'", [], |_| Ok(()))?.is_none() { return Ok(None) }
    hub::one(db, "select state, url from task_pulls where task=?", [id], |r| Ok(format!("{} {}", said_of(&r.get::<_, String>(0)?), r.get::<_, String>(1)?)))
}

fn said_of(state: &str) -> &str {
    match state { "conflict" => "clashes with its base branch", "bad" => "a check failed", "runs" => "checks run", "ready" => "green", s => s }
}

/// A card follows its pull request: open waits for a check, merged needs a test, and a clash or a red check
/// goes back to work. The owner hears of a clash or a red check once.
pub fn follow(db: &Connection) -> Res<()> {
    load(db)?;
    let pulls = known_pulls();
    if pulls.is_empty() { return Ok(()) }
    hub::write(db, |db| {
        db.execute(FOLLOWS, [])?;
        let boss = hub::master_name(db)?;
        for t in rows(db, "select id, agent, link, status, stage from tasks where status in ('open','back') and stage<>'backlog'", [])? {
            let (id, link, stage) = (t["id"].as_i64().unwrap_or(0), text(&t, "link").trim_end_matches('/'), text(&t, "stage"));
            let linked = pulls.iter().find(|p| p.url == link);
            let named = || pulls.iter().find(|p| !p.old && task_of(&p.branch) == Some(id));
            // The next pull request of the same task takes the place of a merged one.
            let Some(p) = (match linked { Some(l) if l.state != "merged" => Some(l), Some(l) => named().or(Some(l)), // A branch can carry the number of an order that no builder holds: that card gets no link from it.
                None if link.is_empty() && ![boss.as_str(), ""].contains(&text(&t, "agent")) => named(), None => None }) else { continue };
            if p.url != link { db.execute("update tasks set link=? where id=?", params![p.url, id])?; }
            let seen = hub::one(db, "select state, head, told from task_pulls where task=? and url=?", params![id, p.url], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?, r.get::<_, String>(2)?)))?;
            if seen.as_ref().is_some_and(|s| s.0 == p.state && s.1 == p.head) { continue }
            let (was, head, mut told) = seen.clone().unwrap_or_default();
            let to = match p.state.as_str() {
                "merged" if (!p.old || seen.is_some()) && matches!(stage, "" | "todo" | "progress" | "check") => "needtest",
                "conflict" | "bad" if stage == "check" => "progress",
                "ready" | "open" | "runs" if (head != p.head || was == "draft") && matches!(stage, "" | "todo" | "progress") => "check",
                _ => "",
            };
            if let Some(name) = label(to) {
                db.execute("update tasks set stage=? where id=?", params![to, id])?;
                hub::log_task(db, id, "system", &format!("moved to {name}"), &format!("pull request: {} {}", said_of(&p.state), p.url))?;
            }
            let mark = format!("{} {}", p.state, p.head);
            if matches!(p.state.as_str(), "conflict" | "bad") && told != mark {
                told = mark;
                let owner = hub::one(db, "select t.agent from tasks t join agents a on a.name=t.agent and a.status='active' where t.id=?", [id], |r| r.get::<_, String>(0))?;
                if let Some(owner) = owner.filter(|_| !crate::pulls::queued(db, &p.url).unwrap_or(false)) {
                    hub::tell(db, "system", &owner, &format!("TASK {id}: the pull request {}. {} {}", said_of(&p.state), hub::short(&hub::clean(&p.title), 90), p.url))?;
                }
            }
            db.execute("insert or replace into task_pulls values(?,?,?,?,?)", params![id, p.url, p.state, p.head, told])?;
        }
        Ok(())
    })
}

// --- progress ---

static ROW: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?m)^\s*[-*] \[([ ~tTxX!])\] (.*)$").expect("a fixed pattern"));
const KINDS: [&str; 5] = ["done", "testing", "doing", "blocked", "todo"];
type Rows = Arc<[Vec<String>; 5]>;
static SEEN: LazyLock<Mutex<HashMap<PathBuf, (f64, Rows)>>> = LazyLock::new(Default::default);

/// The first n characters of a file, with plain line ends.
fn read(path: &Path, n: usize) -> String {
    let mut raw = Vec::new();
    if let Ok(f) = std::fs::File::open(path) {
        let _ = f.take(8 * n as u64).read_to_end(&mut raw);
    }
    String::from_utf8_lossy(&raw).replace("\r\n", "\n").replace('\r', "\n").chars().take(n).collect()
}

fn count(path: PathBuf) -> Option<Rows> {
    let at = mtime(&path)?;
    let mut seen = SEEN.lock().unwrap_or_else(PoisonError::into_inner);
    if let Some((t, r)) = seen.get(&path) && *t == at {
        return Some(r.clone());
    }
    let mut found: [Vec<String>; 5] = Default::default();
    for m in ROW.captures_iter(&read(&path, 4 << 20)) {
        let kind = match &m[1] { "x" | "X" => 0, "t" | "T" => 1, "~" => 2, "!" => 3, _ => 4 };
        found[kind].push(m[2].chars().filter(|c| !matches!(c, '`' | '*')).take(160).collect());
    }
    let r = Arc::new(found);
    seen.insert(path, (at, r.clone()));
    Some(r)
}

fn products(folder: &Path) -> Vec<Value> {
    let Ok(list) = std::fs::read_dir(folder) else { return vec![] };
    let mut names: Vec<String> = list.flatten().map(|e| e.file_name().to_string_lossy().into_owned()).collect();
    names.sort();
    let mut out = Vec::new();
    for n in names {
        let parts: Vec<Rows> = ["TODO.md", "done.md"].iter().filter_map(|f| count(folder.join(&n).join(f))).collect();
        let sums: Vec<usize> = (0..5).map(|k| parts.iter().map(|r| r[k].len()).sum()).collect();
        if sums.iter().sum::<usize>() == 0 { continue }
        let mut p: Map<String, Value> = KINDS.iter().zip(sums).map(|(k, s)| (k.to_string(), s.into())).collect();
        let first = |k: usize| parts.iter().flat_map(|r| &r[k]).take(KEEP).cloned().collect::<Vec<_>>();
        p.insert("name".into(), n.into());
        p.insert("rows".into(), json!({"doing": first(2), "testing": first(1), "blocked": first(3)}));
        out.push(p.into());
    }
    out
}

const REPORTS: [&str; 3] = ["progress.json", "summary.md", "report.md"];
type Found = Vec<(PathBuf, [Option<f64>; 3])>;

fn look(dir: &Path, depth: usize, now: f64, found: &mut Found) {
    let Ok(list) = std::fs::read_dir(dir) else { return };
    let (mut files, mut dirs) = ([None; 3], Vec::new());
    for e in list.flatten() {
        let (name, path) = (e.file_name().to_string_lossy().into_owned(), e.path());
        if path.is_dir() {
            // A link to a folder is not followed: it can lead back to the start.
            if e.file_type().is_ok_and(|t| t.is_dir()) && !name.starts_with('.') && name != "shots" && name != "node_modules" { dirs.push(path) }
        } else if let Some(i) = REPORTS.iter().position(|r| *r == name) {
            files[i] = mtime(&path).filter(|at| now - at < 14.0 * 86400.0);
        }
    }
    if files.iter().any(Option::is_some) { found.push((dir.into(), files)) }
    if depth < 3 {
        for d in dirs { look(&d, depth + 1, now, found) }
    }
}

/// Folders with a progress.json, a summary.md or a report.md of the last two weeks, newest first.
fn runs(folder: &Path) -> Vec<Value> {
    let (mut found, now) = (Vec::new(), hub::now());
    look(folder, 0, now, &mut found);
    let newest = |files: &[Option<f64>; 3]| files.iter().flatten().fold(0.0, |a: f64, b| a.max(*b));
    found.sort_by(|a, b| newest(&b.1).total_cmp(&newest(&a.1)));
    found.truncate(12);
    found.iter().map(|(root, files)| {
        let at = newest(files);
        let name = root.strip_prefix(folder).unwrap_or(root).to_string_lossy();
        let mut r = json!({"name": if name.is_empty() { ".".into() } else { name }, "at": at, "state": "done", "percent": null, "issues": null, "now": "", "text": ""});
        if files[0].is_some() && let Ok(Value::Object(p)) = serde_json::from_str(&read(&root.join(REPORTS[0]), 4 << 20)) && !p.is_empty() {
            let num = |k: &str| p.get(k).and_then(Value::as_f64).unwrap_or(0.0);
            r["percent"] = match p.get("pct") {
                Some(x @ Value::Number(_)) => x.clone(),
                _ if num("total") != 0.0 => json!((100.0 * num("done") / num("total")).round_ties_even() as i64),
                _ => Value::Null,
            };
            r["issues"] = p.get("issues").cloned().unwrap_or_default();
            let current = ["current", "role"].iter().filter_map(|k| p.get(*k)).find(|v| truthy(Some(v)));
            r["now"] = hub::short(&current.map(words).unwrap_or_default(), 120).into();
            if files.iter().flatten().count() == 1 { r["state"] = if now - at < 900.0 { "runs" } else { "stopped" }.into() }
        }
        for i in [1, 2] {
            if files[i].is_some() { r["text"] = read(&root.join(REPORTS[i]), 3000).into() }
        }
        r
    }).collect()
}

pub fn progress(todo: &str, tests: &str) -> Value {
    json!({"todo": !todo.is_empty(), "tests": !tests.is_empty(), "products": if todo.is_empty() { vec![] } else { products(Path::new(todo)) },
        "runs": if tests.is_empty() { vec![] } else { runs(Path::new(tests)) }})
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn state_of_a_pull_request() {
        let n = |more: &str, check: &str| serde_json::from_str::<Value>(&format!(r#"{{"number":1,"title":"A","url":"u","updatedAt":"2026","headRefName":"b","repository":{{"name":"y"}},{more}"commits":{{"nodes":[{{"commit":{{"statusCheckRollup":{check}}}}}]}}}}"#)).unwrap();
        for (more, check, want) in [("", r#"{"state":"SUCCESS"}"#, "ready"), (r#""isDraft":true,"#, r#"{"state":"FAILURE"}"#, "bad"), (r#""mergeable":"CONFLICTING","#, "null", "conflict"),
            (r#""isDraft":true,"#, "null", "draft"), ("", "null", "open"), (r#""mergedAt":"2027","#, "null", "merged")] {
            assert_eq!(pull(&n(more, check)).unwrap()["state"], want);
        }
        assert!(pull(&json!({"number": 1})).is_none());
    }
}
