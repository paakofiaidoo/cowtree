//! What the person does with a pull request on the page: merge, close, and the queue that merges one after the other.
use crate::board::{self, Ran};
use crate::hub::{self, Res, refused};
use rusqlite::{Connection, OptionalExtension, params};
use serde_json::{Value, json};
use regex::Regex;
use std::process::Command;
use std::sync::LazyLock;
use std::time::Duration;

const LIMIT: Duration = Duration::from_secs(30);
/// A head of the queue that is not green after this time stops, so that the next one can go.
const PATIENCE: f64 = 3600.0;

const TABLE: &str = "create table if not exists merge_queue(id integer primary key autoincrement, owner text not null, repo text not null, number integer not null,
  title text not null, url text not null, head text not null, state text not null default 'waits', why text not null default '', at real not null, unique(owner, repo, number))";

/// Columns that came later, and who merged what through this hub.
const LATER: [(&str, &str); 6] = [("rerun", "integer not null default 0"), ("agent", "text not null default ''"), ("task", "integer not null default 0"), ("proof", "text not null default ''"), ("hold", "text not null default ''"), ("ok_at", "real not null default 0")];
const DONE: &str = "create table if not exists merged_by(url text primary key, agent text not null, task integer not null default 0, proof text not null default '', deploy text not null default '', at real not null)";
/// A deploy that did not end after this time counts as failed.
const DEPLOY_PATIENCE: f64 = 7200.0;

fn ensure(db: &Connection) -> Res<()> {
    db.execute(TABLE, [])?;
    db.execute(DONE, [])?;
    for (name, kind) in LATER {
        if db.query_row("select 1 from pragma_table_info('merge_queue') where name=?1", [name], |_| Ok(())).optional()?.is_none() {
            db.execute(&format!("alter table merge_queue add column {name} {kind}"), [])?;
        }
    }
    Ok(())
}

/// Why a pull request needs the yes of the person; None when it does not.
pub fn guard(title: &str, files: &[String], diff: &str) -> Option<&'static str> {
    static LIVE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(sk|rk|pk)_live_|(^|/)\.env\.prod").expect("regex"));
    static STORE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)testflight|play.?store|fastlane|store.?release|release[^/]*\.ya?ml$").expect("regex"));
    static RISK: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)pay($|[^l])|momo|money|wallet|billing|invoice|refund|price|checkout").expect("regex"));
    static SIGN: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)auth($|[^o]|oris|oriz)|log.?in|sign.?(in|up)|password|passkey|\botp\b|token|oauth|keycloak|secur|permission|secret|crypt").expect("regex"));
    static DROP: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)dropColumn|renameColumn|Schema::drop\(|->change\(\)|\bdrop\s+(table|column|database)\b|\btruncate\b|\bdelete\s+from\b|->delete\(\)|\bupdate\s+\w+\s+set\b|->update\(").expect("regex"));
    let any = |r: &Regex| r.is_match(title) || files.iter().any(|f| r.is_match(f));
    let mut data = false;
    for line in diff.lines() {
        if let Some(file) = line.strip_prefix("+++ ") {
            data = file.to_lowercase().contains("migrat") || file.ends_with(".sql");
        } else if data && line.starts_with('+') && DROP.is_match(line) {
            return Some("it deletes or rewrites data");
        }
    }
    if any(&LIVE) || diff.lines().any(|l| l.starts_with('+') && LIVE.is_match(l)) { return Some("live payment keys") }
    if any(&STORE) { return Some("store release") }
    if any(&RISK) { return Some("money") }
    if any(&SIGN) { return Some("sign-in or security") }
    None
}

/// Holds that a lead may release after a check; every other one waits for the person.
pub fn for_a_lead(hold: &str) -> bool {
    matches!(hold, "money" | "sign-in or security")
}

fn guard_of(full: &str, number: i64) -> Res<(Option<&'static str>, String, String, String)> {
    let v = gh_json(&["pr", "view", &number.to_string(), "-R", full, "--json", "title,url,files,baseRefName"])?;
    let text = |k: &str| v[k].as_str().unwrap_or("").to_string();
    let files: Vec<String> = v["files"].as_array().into_iter().flatten().filter_map(|f| f["path"].as_str().map(Into::into)).collect();
    let diff = gh(&["pr", "diff", &number.to_string(), "-R", full])?;
    let held = if !diff.ok || files.len() >= 100 { Some("too big to check") } else { guard(&text("title"), &files, &String::from_utf8_lossy(&diff.out)) };
    Ok((held, hub::short(&hub::clean(&text("title")), 120), text("url"), text("baseRefName")))
}

fn never(db: &Connection, full: &str, branch: &str) -> Res<bool> {
    let want = format!("{full}:{branch}");
    Ok(hub::option(db, "queue_never")?.lines().any(|l| l == want))
}

fn on_key(full: &str) -> String { format!("queue_on:{full}") }

/// The branch that a merge left red. The queue of the repository waits until its newest run is green.
fn red_key(full: &str) -> String { format!("queue_red:{full}") }

/// What a seat says about its pull request.
pub struct Ready<'a> {
    pub head: &'a str,
    pub task: i64,
    pub proof: &'a str,
    pub hold: bool,
}

/// An agent puts a ready pull request in the queue. The network is used outside every write to the hub.
pub fn submit(db: &Connection, agent: &str, full: &str, number: i64, ready: &Ready) -> Res<String> {
    let &Ready { head, task, proof, hold } = ready;
    let proof = hub::short(&hub::clean(proof), 200);
    if proof.trim().is_empty() { return refused("say one line of proof: --proof \"what you ran and what it showed\"") }
    if head.len() < 7 { return refused("give the head you tested: --head <the commit, 7 letters or more>") }
    let seen = look(full, number)?;
    if !seen.open { return refused("it is not open") }
    if !seen.head.starts_with(head) { return refused("the head on GitHub is another one. Look again.") }
    if seen.draft { return refused("it is a draft") }
    if seen.conflict { return refused("it clashes with its base branch. Fix that first.") }
    let (found, title, url, base) = guard_of(full, number)?;
    if never(db, full, &base)? { return refused(format!("the queue never merges into {base} of {full}. The person does that.")) }
    let held = if hold { "marked hold" } else { found.unwrap_or("") };
    let (owner, repo) = full.split_once('/').unwrap_or(("", full));
    hub::write(db, |db| {
        ensure(db)?;
        db.execute("delete from merge_queue where owner=?1 and repo=?2 and number=?3 and state='stopped'", params![owner, repo, number])?;
        let n = db.execute("insert or ignore into merge_queue(owner, repo, number, title, url, head, state, at, agent, task, proof, hold) values(?,?,?,?,?,?,?,?,?,?,?,?)",
            params![owner, repo, number, title, url, seen.head, if held.is_empty() { "waits" } else { "hold" }, hub::now(), agent, task, proof, held])?;
        if n == 0 {
            let (id, old, by): (i64, String, String) = db.query_row("select id, head, agent from merge_queue where owner=?1 and repo=?2 and number=?3", params![owner, repo, number], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?;
            if old == seen.head || by != agent { return refused(format!("it is in the queue already, with head {}", short_head(&old))) }
            db.execute("update merge_queue set head=?, state=?, why='', at=?, task=?, proof=?, hold=?, ok_at=0, rerun=0 where id=?", params![seen.head, if held.is_empty() { "waits" } else { "hold" }, hub::now(), task, proof, held, id])?;
        }
        hub::event(db, agent, "pull queue", &format!("{full}#{number}"))?;
        db.execute("update tasks set link=? where id=? and link=''", params![url, task])?;
        let next = if for_a_lead(held) { format!("It waits for the PASS of a lead: {held}. A lead runs: cowtree chat queue pass <link> \"what was checked\".") }
            else if !held.is_empty() { format!("It waits for the yes of the person on the page: {held}.") }
            else if hub::option(db, &on_key(full))?.is_empty() { "The master has not turned the queue on for this repository yet: cowtree chat queue on <owner/repo>.".into() }
            else if !hub::option(db, &red_key(full))?.is_empty() { format!("It waits: the last merge left {} red. The queue goes on by itself when the newest run there is green.", hub::option(db, &red_key(full))?) }
            else { "It merges by itself.".into() };
        Ok(format!("{full}#{number} is in the queue. {next}\nOne message comes to you at the end. Do not ask GitHub yourself."))
    })
}

/// A seat that read a held pull request says what it found; the person sees it beside the button.
pub fn read(db: &Connection, who: &str, full: &str, number: i64, verdict: &str) -> Res<String> {
    let found = if has_table(db)? { hub::one(db, "select url, head from merge_queue where owner||'/'||repo=?1 and number=?2", params![full, number], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))? } else { None };
    let Some((url, head)) = found else { return refused("it is not in the queue") };
    if verdict.trim().is_empty() { return refused("say what you found: queue read <link> \"...\"") }
    hub::set_option(db, &read_key(&url, &head), &format!("{who}: {}", hub::short(&hub::clean(verdict), 200)))?;
    Ok("noted; the person sees it beside the button".into())
}

/// A lead checked a money or sign-in pull request, so it goes on without the person.
pub fn pass(db: &Connection, who: &str, full: &str, number: i64, verdict: &str) -> Res<String> {
    if verdict.trim().is_empty() { return refused("say what you checked: queue pass <link> \"...\"") }
    if !has_table(db)? { return refused("it is not in the queue") }
    // Judged again now: a row held by an older rule may also delete data.
    let found = guard_of(full, number)?.0;
    if !found.is_some_and(for_a_lead) { return refused(format!("only the person releases this: {}", found.unwrap_or("it was held by hand"))) }
    hub::write(db, |db| {
        ensure(db)?;
        let row = hub::one(db, "select url, head, agent, hold from merge_queue where owner||'/'||repo=?1 and number=?2 and state='hold'", params![full, number], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?, r.get::<_, String>(2)?, r.get::<_, String>(3)?)))?;
        let Some((url, head, agent, hold)) = row else { return refused("it is not waiting in the queue") };
        if !for_a_lead(&hold) { return refused(format!("only the person releases this: {hold}")) }
        if agent == who { return refused("another lead checks your own pull request") }
        let said = format!("{who}: PASS {}", hub::short(&hub::clean(verdict), 200));
        hub::set_option(db, &read_key(&url, &head), &said)?;
        db.execute("update merge_queue set state='waits', ok_at=?1, at=?1 where owner||'/'||repo=?2 and number=?3 and head=?4", params![hub::now(), full, number, head])?;
        hub::event(db, who, "pull pass", &format!("{full}#{number}"))?;
        if !agent.is_empty() { hub::tell(db, "system", &agent, &format!("QUEUE: {full}#{number} passed the check of {who}. It goes on."))?; }
        Ok(format!("passed: {full}#{number} goes on in the queue"))
    })
}

/// New code was not read.
fn read_key(url: &str, head: &str) -> String {
    format!("read:{url}:{head}")
}

/// `queue on|off <owner/repo>` and `queue never <owner/repo> <branch>`: the master or a stand-in only.
pub fn switch_repo(db: &Connection, full: &str, on: bool, site: &str) -> Res<String> {
    if !site.is_empty() && !(site.starts_with("https://") || site.starts_with("http://")) { return refused("the site is a link: https://...") }
    hub::set_option(db, &on_key(full), if !on { "" } else if site.is_empty() { "-" } else { site })?;
    hub::set_option(db, &red_key(full), "")?;
    Ok(format!("the queue is {} for {full}", if on { "on" } else { "off" }))
}

/// Every repository the queue knows, with its switch, for the page of the person.
pub fn repos(db: &Connection) -> Res<Vec<Value>> {
    let sql = if has_table(db)? { "select substr(key, 10) from settings where key like 'queue_on:%' union select owner||'/'||repo from merge_queue order by 1" }
        else { "select substr(key, 10) from settings where key like 'queue_on:%' order by 1" };
    let names: Vec<String> = db.prepare(sql)?.query_map([], |r| r.get(0))?.collect::<Result<_, _>>()?;
    names.into_iter().map(|full| Ok(json!({"on": !hub::option(db, &on_key(&full))?.is_empty(), "red": hub::option(db, &red_key(&full))?, "repo": full}))).collect()
}

/// The person turns the queue of a repository on or off on the page. The link of its site stays.
pub fn switch_by_person(db: &Connection, full: &str, on: bool) -> Res<String> {
    hub::write(db, |db| {
        if !repos(db)?.iter().any(|r| r["repo"] == full) { return refused("the queue does not know this repository") }
        let was_key = format!("queue_was:{full}");
        let now = hub::option(db, &on_key(full))?;
        if !on && now.starts_with("http") { hub::set_option(db, &was_key, &now)?; }
        let site = if on { hub::option(db, &was_key)? } else { String::new() };
        hub::event(db, "user", if on { "queue on" } else { "queue off" }, full)?;
        switch_repo(db, full, on, &site)
    })
}

pub fn add_never(db: &Connection, full: &str, branch: &str) -> Res<String> {
    let mut all = hub::option(db, "queue_never")?;
    if !never(db, full, branch)? {
        all.push_str(&format!("{full}:{branch}\n"));
        hub::set_option(db, "queue_never", &all)?;
    }
    Ok(format!("the queue never merges into {branch} of {full}"))
}

pub fn drop_entry(db: &Connection, who: &str, leads: bool, full: &str, number: i64) -> Res<String> {
    if !has_table(db)? { return refused("the queue is empty") }
    ensure(db)?;
    let n = db.execute("delete from merge_queue where owner||'/'||repo=?1 and number=?2 and state not in ('merges','deploys') and (agent=?3 or ?4)", params![full, number, who, leads])?;
    if n == 0 { return refused("it is not in the queue, it is not yours, or it merges now") }
    hub::event(db, who, "pull unqueue", &format!("{full}#{number}"))?;
    Ok(format!("{full}#{number} is out of the queue"))
}

pub fn lines(db: &Connection) -> Res<String> {
    let mut out: Vec<String> = list(db)?.iter().map(|q| {
        let s = |k: &str| q[k].as_str().unwrap_or("");
        format!("{} · {} · head {} · {} · {}\n  {}", [s("full"), "#", &q["number"].to_string()].concat(), s("state"), short_head(s("head")), if s("agent").is_empty() { "the person" } else { s("agent") }, [s("why"), s("hold")].join(" ").trim(), s("title"))
    }).collect();
    if out.is_empty() { out.push("the queue is empty. Add: cowtree chat queue <link> --head <sha> --task <id> --proof \"...\"".into()) }
    Ok(out.join("\n"))
}

/// Who merged what through this hub, by the link of the pull request.
pub fn merged_by(db: &Connection) -> Res<Value> {
    let mut out = serde_json::Map::new();
    if db.query_row("select 1 from sqlite_master where type='table' and name='merged_by'", [], |_| Ok(())).optional()?.is_some() {
        let mut q = db.prepare("select url, agent, deploy from merged_by order by at desc limit 200")?;
        let found = q.query_map([], |r| Ok((r.get::<_, String>(0)?, json!({"agent": r.get::<_, String>(1)?, "deploy": r.get::<_, String>(2)?}))))?;
        for row in found {
            let (url, v) = row?;
            out.insert(url, v);
        }
    }
    Ok(out.into())
}

pub fn gh(args: &[&str]) -> Res<Ran> {
    let Some(tool) = board::gh() else { return refused("The gh tool of GitHub is not installed. Install it, then run: gh auth login") };
    match board::run(Command::new(tool).args(args).current_dir("/"), LIMIT)? {
        Some(r) => Ok(r),
        None => refused("GitHub did not answer in 30 seconds"),
    }
}

pub fn gh_json(args: &[&str]) -> Res<Value> {
    let r = gh(args)?;
    match serde_json::from_slice(&r.out) {
        Ok(v) if r.ok => Ok(v),
        _ => refused(format!("GitHub did not answer: {}", last_line(&r.err))),
    }
}

fn last_line(raw: &[u8]) -> String {
    hub::short(&hub::clean(String::from_utf8_lossy(raw).trim().lines().last().unwrap_or("no reason given")), 120)
}

#[derive(PartialEq, Debug, Clone, Copy)]
pub enum Checks {
    Green,
    Runs,
    Failed,
}

pub fn checks(rollup: &Value) -> Checks {
    let mut all = Checks::Green;
    for c in rollup.as_array().map(Vec::as_slice).unwrap_or_default() {
        let status = c["status"].as_str().unwrap_or("COMPLETED");
        let result = c["conclusion"].as_str().filter(|s| !s.is_empty()).or_else(|| c["state"].as_str()).unwrap_or("");
        if status != "COMPLETED" || matches!(result, "PENDING" | "EXPECTED") {
            all = Checks::Runs;
        } else if !matches!(result, "SUCCESS" | "NEUTRAL" | "SKIPPED") {
            return Checks::Failed;
        }
    }
    all
}

struct Seen {
    open: bool,
    head: String,
    base: String,
    conflict: bool,
    /// GitHub itself allows the merge now.
    clean: bool,
    draft: bool,
    checks: Checks,
}

fn look(full: &str, number: i64) -> Res<Seen> {
    let v = gh_json(&["pr", "view", &number.to_string(), "-R", full, "--json", "state,headRefOid,baseRefName,mergeable,mergeStateStatus,isDraft,statusCheckRollup"])?;
    let is = |k: &str, x: &str| v[k] == x;
    let text = |k: &str| v[k].as_str().unwrap_or("").to_string();
    Ok(Seen {
        open: is("state", "OPEN"),
        head: text("headRefOid"),
        base: text("baseRefName"),
        conflict: is("mergeable", "CONFLICTING"),
        clean: is("mergeable", "MERGEABLE") && matches!(v["mergeStateStatus"].as_str(), Some("CLEAN" | "HAS_HOOKS")),
        draft: v["isDraft"] == true,
        checks: checks(&v["statusCheckRollup"]),
    })
}

/// Merges exactly the commit that was checked; never with admin rights and never by force.
fn merge(full: &str, number: i64, head: &str) -> Res<()> {
    let r = gh(&["pr", "merge", &number.to_string(), "-R", full, "--merge", "--match-head-commit", head])?;
    if r.ok { Ok(()) } else { refused(format!("GitHub did not merge it: {}", last_line(&r.err))) }
}

fn has_table(db: &Connection) -> Res<bool> {
    Ok(db.query_row("select 1 from sqlite_master where type='table' and name='merge_queue'", [], |_| Ok(())).optional()?.is_some())
}

/// The queue, first to last; empty while nothing was ever put into it.
pub fn list(db: &Connection) -> Res<Vec<Value>> {
    let mut all = entries(db)?;
    for q in &mut all {
        let key = read_key(q["url"].as_str().unwrap_or(""), q["head"].as_str().unwrap_or(""));
        let said = hub::option(db, &key)?;
        if !said.is_empty() { q["read"] = said.into() }
    }
    Ok(all)
}

pub fn entries(db: &Connection) -> Res<Vec<Value>> {
    if !has_table(db)? { return Ok(vec![]) }
    ensure(db)?;
    let mut q = db.prepare("select repo, number, title, url, state, why, at, agent, task, proof, hold, head, owner||'/'||repo from merge_queue order by state='stopped', id")?;
    let rows = q.query_map([], |r| Ok(json!({"repo": r.get::<_, String>(0)?, "number": r.get::<_, i64>(1)?, "title": r.get::<_, String>(2)?, "url": r.get::<_, String>(3)?,
        "state": r.get::<_, String>(4)?, "why": r.get::<_, String>(5)?, "at": r.get::<_, f64>(6)?, "agent": r.get::<_, String>(7)?, "task": r.get::<_, i64>(8)?,
        "proof": r.get::<_, String>(9)?, "hold": r.get::<_, String>(10)?, "head": r.get::<_, String>(11)?, "full": r.get::<_, String>(12)?})))?.collect::<Result<_, _>>()?;
    Ok(rows)
}

/// The queue tells its agent by itself.
pub fn queued(db: &Connection, url: &str) -> Res<bool> {
    Ok(has_table(db)? && hub::one(db, "select 1 from merge_queue where url=?", [url], |_| Ok(()))?.is_some())
}

fn record(db: &Connection, what: &str, full: &str, number: i64) -> Res<()> {
    hub::event(db, "user", &format!("pull {what}"), &format!("{full}#{number}"))
}

fn unqueue(db: &Connection, full: &str, number: i64) -> Res<bool> {
    if !has_table(db)? { return Ok(false) }
    Ok(db.execute("delete from merge_queue where owner||'/'||repo=?1 and number=?2", params![full, number])? > 0)
}

/// One action of the person. The network is used outside every write to the hub.
pub fn act(db: &Connection, repo: &str, number: i64, what: &str, head: &str) -> Res<String> {
    if what == "unqueue" {
        return hub::write(db, |db| {
            let found: Option<(String, String)> = if has_table(db)? {
                db.query_row("select owner, state from merge_queue where repo=?1 and number=?2", params![repo, number], |r| Ok((r.get(0)?, r.get(1)?))).optional()?
            } else {
                None
            };
            let Some((owner, state)) = found else { return refused("it is not in the queue") };
            if state == "merges" { return refused("It merges now.") }
            let full = format!("{owner}/{repo}");
            unqueue(db, &full, number)?;
            record(db, what, &full, number)?;
            Ok(format!("{repo} {number} is out of the queue"))
        });
    }
    if what == "yes" {
        return hub::write(db, |db| {
            if !has_table(db)? { return refused("it is not in the queue") }
            ensure(db)?;
            let n = db.execute("update merge_queue set state='waits', ok_at=?1, at=?1 where repo=?2 and number=?3 and state='hold' and head=?4", params![hub::now(), repo, number, head])?;
            if n == 0 { return refused("it does not wait for a yes, or the code changed. Look again.") }
            hub::event(db, "user", "pull yes", &format!("{repo}#{number}"))?;
            Ok(format!("yes: {repo} {number} goes on in the queue"))
        });
    }
    // Only what GitHub itself listed for the person; the owner never comes from the page.
    let Some(known) = board::listed(db, repo, number) else { return refused("this pull request is not in the open list. Look again") };
    let (full, title, url) = (known.full, known.title, known.url);
    if what == "fix" {
        if !look(&full, number)?.conflict { return refused("GitHub sees no conflict any more. Look again.") }
        let open: Option<i64> = db.query_row("select id from tasks where status<>'accepted' and text like 'Repair the conflict of %' and instr(text||' ', ?1||' ')>0", [&url], |r| r.get(0)).optional()?;
        if let Some(id) = open { return refused(format!("task {id} repairs it already")) }
        let ask = format!("Repair the conflict of {repo} {number}: {title}. Bring the newest main into the branch, keep both changes, run the tests and push. No force-push. {url} ");
        return hub::write(db, |db| {
            record(db, what, &full, number)?;
            board::add(db, ask.trim(), "todo", repo)
        });
    }
    let said = match what {
        "close" => {
            let r = gh(&["pr", "close", &number.to_string(), "-R", &full])?;
            if !r.ok { return refused(format!("GitHub did not close it: {}", last_line(&r.err))) }
            format!("{repo} {number} is closed")
        }
        "merge" | "queue" => {
            let seen = look(&full, number)?;
            if head.is_empty() || seen.head != head { return refused("The code changed. Look again.") }
            if !seen.open { return refused("it is not open any more") }
            if what == "merge" {
                if seen.draft || !seen.clean || seen.checks != Checks::Green { return refused("GitHub cannot merge it yet, or a check is not green") }
                merge(&full, number, head)?;
                hub::write(db, |db| {
                    db.execute(DONE, [])?;
                    Ok(db.execute("insert or replace into merged_by(url, agent, at) values(?,?,?)", params![url, "user", hub::now()])?)
                })?;
                format!("{repo} {number} is merged")
            } else {
                String::new()
            }
        }
        _ => return refused("unknown action"),
    };
    let said = hub::write(db, |db| {
        record(db, what, &full, number)?;
        if what != "queue" {
            unqueue(db, &full, number)?;
            return Ok(said);
        }
        ensure(db)?;
        let owner = full.split('/').next().unwrap_or("");
        let n = db.execute("insert or ignore into merge_queue(owner, repo, number, title, url, head, at) values(?,?,?,?,?,?,?)", params![owner, repo, number, title, url, head, hub::now()])?;
        if n == 0 { return refused("It is in the queue already.") }
        Ok(format!("{repo} {number} is in the queue"))
    })?;
    board::forget_pulls();
    Ok(said)
}

struct Entry {
    id: i64,
    full: String,
    number: i64,
    head: String,
    state: String,
    at: f64,
    agent: String,
    url: String,
    task: i64,
    proof: String,
}

/// One step for the first entry of each repository that can move. Called again and again while the page runs.
pub fn step(db: &Connection) -> Res<()> {
    if !has_table(db)? { return Ok(()) }
    ensure(db)?;
    let firsts: Vec<Entry> = {
        let mut q = db.prepare("select id, owner||'/'||repo, number, head, state, at, agent, url, task, proof from merge_queue where state='follows' or id in (select id from (select id, row_number() over (partition by owner, repo order by state in ('merges','deploys') desc, id) n from merge_queue q
            where state not in ('stopped','hold','follows') and (agent='' or state in ('merges','deploys') or (exists(select 1 from settings where key='queue_on:'||q.owner||'/'||q.repo and value<>'')
              and not exists(select 1 from settings where key='queue_red:'||q.owner||'/'||q.repo and value<>'')))) where n=1)")?;
        q.query_map([], |r| Ok(Entry { id: r.get(0)?, full: r.get(1)?, number: r.get(2)?, head: r.get(3)?, state: r.get(4)?, at: r.get(5)?, agent: r.get(6)?, url: r.get(7)?, task: r.get(8)?, proof: r.get(9)? }))?.collect::<Result<_, _>>()?
    };
    heal(db)?;
    sweep(db)?;
    for e in firsts {
        let merged = matches!(e.state.as_str(), "deploys" | "follows");
        let done = if merged { deploy(db, &e) } else { advance(db, &e) };
        match done {
            Ok(()) => {}
            // The merge is done already: GitHub being away for a while must not lose it.
            Err(_) if merged && hub::now() - e.at < DEPLOY_PATIENCE => {}
            Err(why) => stop(db, &e, &why.to_string())?,
        }
    }
    Ok(())
}

fn tell(db: &Connection, e: &Entry, text: &str) -> Res<()> {
    if !e.agent.is_empty() { hub::tell(db, "system", &e.agent, &format!("QUEUE: {}#{} {text}", e.full, e.number))?; }
    Ok(())
}

/// After the merge: the runs on the merge commit, then the site. The next one of this repository waits.
fn deploy(db: &Connection, e: &Entry) -> Res<()> {
    let site = hub::option(db, &on_key(&e.full))?;
    // Without a site there is nothing to deploy: the seat hears "merged" at once, and again only when the run on main fails.
    if e.state == "deploys" && !site.starts_with("http") {
        hub::write(db, |db| {
            db.execute("update merge_queue set state='follows', at=? where id=?", params![hub::now(), e.id])?;
            tell(db, e, "is merged.")
        })?;
        board::forget_pulls();
        return Ok(());
    }
    let v = gh_json(&["pr", "view", &e.number.to_string(), "-R", &e.full, "--json", "mergeCommit"])?;
    let oid = v["mergeCommit"]["oid"].as_str().unwrap_or("");
    let waited = hub::now() - e.at;
    let mut said = "no run on the merge".to_string();
    let grace = std::env::var("COWTREE_DEPLOY_GRACE").ok().and_then(|s| s.parse().ok()).unwrap_or(90.0);
    if oid.is_empty() && waited < grace { return Ok(()) }
    if !oid.is_empty() {
        let runs = gh_json(&["run", "list", "-R", &e.full, "--commit", oid, "--json", "status,conclusion,name,databaseId,event"])?;
        let mut runs = runs.as_array().cloned().unwrap_or_default();
        // A run started by hand may test another commit, whatever it says it runs on.
        runs.retain(|r| r["event"] != "workflow_dispatch");
        if runs.is_empty() && waited < grace { return Ok(()) }
        if runs.iter().any(|r| r["status"] != "completed") {
            if waited > DEPLOY_PATIENCE { return failed(db, e, "the deploy did not end in 2 hours") }
            return Ok(());
        }
        // A run that a newer merge cancelled says nothing about this one.
        let red: Vec<&Value> = runs.iter().filter(|r| !matches!(r["conclusion"].as_str(), Some("success" | "skipped" | "neutral" | "cancelled"))).collect();
        if !red.is_empty() {
            let ids: Vec<String> = red.iter().filter_map(|r| r["databaseId"].as_i64()).map(|n| n.to_string()).collect();
            if no_machine(db, e, &ids)? { return Ok(()) }
            let names: Vec<&str> = red.iter().filter_map(|r| r["name"].as_str()).collect();
            return failed(db, e, &format!("the run failed: {}", hub::short(&hub::clean(&names.join(", ")), 120)));
        }
        if runs.iter().any(|r| r["conclusion"] == "cancelled") { said = "the run on it was cancelled by a newer one".into() }
        else if !runs.is_empty() { said = "deploy green".into() }
    }
    if site.starts_with("http") {
        let r = board::run(Command::new("curl").args(["-s", "-o", "/dev/null", "-m", "20", "-w", "%{http_code}", "--", &site]), LIMIT)?;
        if r.is_none_or(|r| r.out != b"200") {
            if waited > 600.0 { return failed(db, e, "the site does not answer 200") }
            return Ok(());
        }
        said.push_str(", site 200");
    }
    hub::write(db, |db| {
        db.execute("update merged_by set deploy=? where url=?", params![said, e.url])?;
        db.execute("delete from merge_queue where id=?", [e.id])?;
        if e.state == "follows" { return Ok(()) }
        tell(db, e, &format!("is merged; {said}."))
    })?;
    board::forget_pulls();
    Ok(())
}

/// A repository that a merge left red goes on by itself when the newest run on that branch is green.
fn heal(db: &Connection) -> Res<()> {
    let red: Vec<(String, String)> = {
        let mut q = db.prepare("select substr(key, 11), value from settings where key like 'queue_red:%' and value<>''")?;
        q.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?.collect::<Result<_, _>>()?
    };
    for (full, branch) in red {
        let Ok(runs) = gh_json(&["run", "list", "-R", &full, "--branch", &branch, "--limit", "20", "--json", "status,conclusion,event,headSha"]) else { continue };
        let mut runs = runs.as_array().cloned().unwrap_or_default();
        runs.retain(|r| r["event"] != "workflow_dispatch");
        let Some(newest) = runs.first().map(|r| r["headSha"].clone()) else { continue };
        runs.retain(|r| r["headSha"] == newest);
        let green = runs.iter().all(|r| r["status"] == "completed" && matches!(r["conclusion"].as_str(), Some("success" | "skipped" | "neutral")))
            && runs.iter().any(|r| r["conclusion"] == "success");
        if !green { continue }
        hub::write(db, |db| {
            hub::set_option(db, &red_key(&full), "")?;
            if let Some(m) = hub::master(db)? { hub::tell(db, "system", &m.name, &format!("QUEUE of {full} goes on again: the newest run on {branch} is green."))?; }
            Ok(())
        })?;
    }
    Ok(())
}

/// Entries that no step looks at (the queue is off, or it waits for a yes) leave when their pull request is no longer open.
fn sweep(db: &Connection) -> Res<()> {
    static LAST: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let (now, every) = (hub::now() as u64, std::env::var("COWTREE_SWEEP_PAUSE").ok().and_then(|s| s.parse().ok()).unwrap_or(120));
    if now.saturating_sub(LAST.load(std::sync::atomic::Ordering::Relaxed)) < every { return Ok(()) }
    LAST.store(now, std::sync::atomic::Ordering::Relaxed);
    let rows: Vec<Entry> = {
        let mut q = db.prepare("select id, owner||'/'||repo, number, head, state, at, agent, url, task, proof from merge_queue where state in ('waits','hold','stopped')")?;
        q.query_map([], |r| Ok(Entry { id: r.get(0)?, full: r.get(1)?, number: r.get(2)?, head: r.get(3)?, state: r.get(4)?, at: r.get(5)?, agent: r.get(6)?, url: r.get(7)?, task: r.get(8)?, proof: r.get(9)? }))?.collect::<Result<_, _>>()?
    };
    let mut gone = false;
    for e in rows {
        let Ok(seen) = look(&e.full, e.number) else { continue };
        // One that clashes does not wait for its turn to hear it: it goes to the end and the next one runs.
        if seen.open && seen.conflict && e.state != "stopped" { stop(db, &e, "conflict with the main branch")?; gone = true; }
        if seen.open { continue }
        tell(db, &e, "was merged or closed outside the queue.")?;
        db.execute("delete from merge_queue where id=?", [e.id])?;
        gone = true;
    }
    if gone { board::forget_pulls(); }
    Ok(())
}

/// A merge that did not come up well stops its repository until the newest run on that branch is green again.
fn failed(db: &Connection, e: &Entry, why: &str) -> Res<()> {
    let branch = gh_json(&["pr", "view", &e.number.to_string(), "-R", &e.full, "--json", "baseRefName"]).ok().and_then(|v| v["baseRefName"].as_str().map(str::to_string)).filter(|b| !b.is_empty());
    hub::write(db, |db| {
        db.execute("update merged_by set deploy=? where url=?", params![format!("FAILED: {why}"), e.url])?;
        db.execute("delete from merge_queue where id=?", [e.id])?;
        // Without the name of the branch nothing can say when it is green again, so the master turns it on.
        let waits = match &branch {
            Some(b) => { hub::set_option(db, &red_key(&e.full), b)?; format!("The queue of {} waits until the newest run on {b} is green, then it goes on by itself.", e.full) }
            None => { hub::set_option(db, &on_key(&e.full), "")?; format!("The queue of {} is off now.", e.full) }
        };
        tell(db, e, &format!("is merged, but {why}. {waits}"))?;
        if let Some(m) = hub::master(db)? && m.name != e.agent {
            hub::tell(db, "system", &m.name, &format!("QUEUE of {}: #{} is merged, but {why}. {waits}", e.full, e.number))?;
        }
        Ok(())
    })
}

fn short_head(head: &str) -> &str {
    head.get(..7).unwrap_or(head)
}

/// GitHub sometimes finds no machine: a job fails without one step. Such runs are started again, once.
fn no_machine(db: &Connection, e: &Entry, ids: &[String]) -> Res<bool> {
    if ids.is_empty() { return Ok(false) }
    for id in ids {
        let v = gh_json(&["run", "view", id, "-R", &e.full, "--json", "jobs"])?;
        let jobs = v["jobs"].as_array().cloned().unwrap_or_default();
        let mut bad = jobs.iter().filter(|j| !matches!(j["conclusion"].as_str(), Some("success" | "skipped" | "neutral"))).peekable();
        if bad.peek().is_none() || bad.any(|j| j["steps"].as_array().is_none_or(|s| !s.is_empty())) { return Ok(false) }
    }
    if hub::write(db, |db| Ok(db.execute("update merge_queue set rerun=1 where id=? and rerun=0", [e.id])?))? == 0 { return Ok(false) }
    for id in ids {
        gh(&["run", "rerun", id, "--failed", "-R", &e.full])?;
    }
    Ok(true)
}

/// The runs of the checks that are not green; empty when one of them is not a run of GitHub.
fn red_runs(e: &Entry) -> Res<Vec<String>> {
    let v = gh_json(&["pr", "view", &e.number.to_string(), "-R", &e.full, "--json", "statusCheckRollup"])?;
    let mut ids = vec![];
    for c in v["statusCheckRollup"].as_array().cloned().unwrap_or_default() {
        if matches!(c["conclusion"].as_str(), Some("SUCCESS" | "NEUTRAL" | "SKIPPED")) { continue }
        let Some(id) = c["detailsUrl"].as_str().and_then(|u| u.split("/actions/runs/").nth(1)).and_then(|u| u.split('/').next()) else { return Ok(vec![]) };
        ids.push(id.to_string());
    }
    ids.dedup();
    Ok(ids)
}

fn set(db: &Connection, e: &Entry, state: &str, head: &str) -> Res<()> {
    if state == e.state && head == e.head { return Ok(()) }
    // The clock of the patience starts when the state changes.
    db.execute("update merge_queue set state=?, head=?, why='', at=? where id=?", params![state, head, hub::now(), e.id])?;
    Ok(())
}

fn stop(db: &Connection, e: &Entry, why: &str) -> Res<()> {
    db.execute("update merge_queue set state='stopped', why=?, at=? where id=?", params![why, hub::now(), e.id])?;
    tell(db, e, &format!("did not merge: {why}. Fix it, then add it again."))
}

/// The update that GitHub made for us: a merge commit of the web with the old head as its first parent.
fn our_update(full: &str, old: &str, new: &str) -> Res<bool> {
    let c = gh_json(&["api", &format!("repos/{full}/commits/{new}")])?;
    let parents = c["parents"].as_array().map(Vec::as_slice).unwrap_or_default();
    Ok(parents.len() == 2 && parents[0]["sha"] == old && c["committer"]["login"] == "web-flow")
}

fn advance(db: &Connection, e: &Entry) -> Res<()> {
    let seen = look(&e.full, e.number)?;
    if !seen.open {
        tell(db, e, "was merged or closed outside the queue.")?;
        db.execute("delete from merge_queue where id=?", [e.id])?;
        return Ok(());
    }
    let head = e.head.clone();
    if seen.head != head {
        if e.state != "updates" || !our_update(&e.full, &head, &seen.head)? { return stop(db, e, "new code came in") }
        // Checks of a new commit take a moment to show, so it is judged at the next look.
        return set(db, e, "checks", &seen.head);
    }
    if seen.conflict { return stop(db, e, "conflict with the main branch") }
    if seen.draft { return stop(db, e, "it is a draft") }
    let behind = if e.agent.is_empty() { gh_json(&["api", &format!("repos/{}/compare/{}...{}", e.full, seen.base, head)])?["behind_by"].as_i64().unwrap_or(0) } else { 0 };
    if behind > 0 {
        if e.state != "updates" {
            let r = gh(&["pr", "update-branch", &e.number.to_string(), "-R", &e.full])?;
            if !r.ok { return stop(db, e, &format!("the branch could not be updated: {}", last_line(&r.err))) }
            return set(db, e, "updates", &head);
        }
    } else if seen.checks == Checks::Failed {
        if no_machine(db, e, &red_runs(e)?)? { return Ok(()) }
        return stop(db, e, "a check failed");
    } else if seen.checks == Checks::Green && seen.clean {
        set(db, e, "merges", &head)?;
        merge(&e.full, e.number, &head)?;
        let who = if e.agent.is_empty() { "user" } else { &e.agent };
        db.execute("insert or replace into merged_by(url, agent, task, proof, at) values(?,?,?,?,?)", params![e.url, who, e.task, e.proof, hub::now()])?;
        db.execute("update merge_queue set state='deploys', why='', at=? where id=?", params![hub::now(), e.id])?;
        board::forget_pulls();
        return Ok(());
    } else {
        set(db, e, "checks", &head)?;
    }
    if e.state != "waits" && hub::now() - e.at > PATIENCE { return stop(db, e, "not green after 60 minutes") }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::guard;

    #[test]
    fn what_needs_a_yes() {
        let files = |f: &str| vec![f.to_string()];
        assert_eq!(guard("Tidy the list", &files("app/List.php"), ""), None);
        assert_eq!(guard("Fix a label", &files("app/PaymentController.php"), ""), Some("money"));
        assert_eq!(guard("New sign-in screen", &files("a.ts"), ""), Some("sign-in or security"));
        assert_eq!(guard("Cars", &files("database/migrations/1.php"), "+++ b/database/migrations/1.php\n+    $t->dropColumn('a');\n"), Some("it deletes or rewrites data"));
        assert_eq!(guard("Payments", &files("database/migrations/2.php"), "+++ b/database/migrations/2.php\n+    $t->dropColumn('a');\n"), Some("it deletes or rewrites data"));
        assert_eq!(guard("Payments", &files("config.php"), "+++ b/config.php\n+    'sk_live_abc'\n"), Some("live payment keys"));
        assert_eq!(guard("Sign-in", &files(".github/workflows/release.yml"), ""), Some("store release"));
        assert_eq!(guard("Cars", &files("database/migrations/1.php"), "+++ b/database/migrations/1.php\n+    Schema::create('a', fn () => 1);\n+    Schema::dropIfExists('a');\n"), None);
    }
}
