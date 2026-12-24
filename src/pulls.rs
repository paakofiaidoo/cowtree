//! What the person does with a pull request on the page: merge, close, and the queue that merges one after the other.
use crate::board::{self, Ran};
use crate::hub::{self, Res, refused};
use rusqlite::{Connection, OptionalExtension, params};
use serde_json::{Value, json};
use std::process::Command;
use std::time::Duration;

const LIMIT: Duration = Duration::from_secs(30);
/// A head of the queue that is not green after this time stops, so that the next one can go.
const PATIENCE: f64 = 3600.0;

const TABLE: &str = "create table if not exists merge_queue(id integer primary key autoincrement, owner text not null, repo text not null, number integer not null,
  title text not null, url text not null, head text not null, state text not null default 'waits', why text not null default '', at real not null, unique(owner, repo, number))";

fn gh(args: &[&str]) -> Res<Ran> {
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
    if !has_table(db)? { return Ok(vec![]) }
    let mut q = db.prepare("select repo, number, title, url, state, why, at from merge_queue order by id")?;
    let rows = q.query_map([], |r| Ok(json!({"repo": r.get::<_, String>(0)?, "number": r.get::<_, i64>(1)?, "title": r.get::<_, String>(2)?, "url": r.get::<_, String>(3)?,
        "state": r.get::<_, String>(4)?, "why": r.get::<_, String>(5)?, "at": r.get::<_, f64>(6)?})))?.collect::<Result<_, _>>()?;
    Ok(rows)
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
    // Only what GitHub itself listed for the person; the owner never comes from the page.
    let Some(known) = board::listed(repo, number) else { return refused("this pull request is not in the open list. Look again") };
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
        db.execute(TABLE, [])?;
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
}

/// One step for the first entry of each repository that is not stopped. Called again and again while the page runs.
pub fn step(db: &Connection) -> Res<()> {
    if !has_table(db)? { return Ok(()) }
    let firsts: Vec<Entry> = {
        let mut q = db.prepare("select id, owner||'/'||repo, number, head, state, at from merge_queue where id in (select min(id) from merge_queue where state<>'stopped' group by owner, repo)")?;
        q.query_map([], |r| Ok(Entry { id: r.get(0)?, full: r.get(1)?, number: r.get(2)?, head: r.get(3)?, state: r.get(4)?, at: r.get(5)? }))?.collect::<Result<_, _>>()?
    };
    for e in firsts {
        if let Err(why) = advance(db, &e) {
            stop(db, &e, &why.to_string())?;
        }
    }
    Ok(())
}

fn set(db: &Connection, e: &Entry, state: &str, head: &str) -> Res<()> {
    if state == e.state && head == e.head { return Ok(()) }
    // The clock of the patience starts when the state changes.
    db.execute("update merge_queue set state=?, head=?, why='', at=? where id=?", params![state, head, hub::now(), e.id])?;
    Ok(())
}

fn stop(db: &Connection, e: &Entry, why: &str) -> Res<()> {
    db.execute("update merge_queue set state='stopped', why=?, at=? where id=?", params![why, hub::now(), e.id])?;
    Ok(())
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
    let behind = gh_json(&["api", &format!("repos/{}/compare/{}...{}", e.full, seen.base, head)])?["behind_by"].as_i64().unwrap_or(0);
    if behind > 0 {
        if e.state != "updates" {
            let r = gh(&["pr", "update-branch", &e.number.to_string(), "-R", &e.full])?;
            if !r.ok { return stop(db, e, &format!("the branch could not be updated: {}", last_line(&r.err))) }
            return set(db, e, "updates", &head);
        }
    } else if seen.checks == Checks::Failed {
        return stop(db, e, "a check failed");
    } else if seen.checks == Checks::Green && seen.clean {
        set(db, e, "merges", &head)?;
        merge(&e.full, e.number, &head)?;
        db.execute("delete from merge_queue where id=?", [e.id])?;
        board::forget_pulls();
        return Ok(());
    } else {
        set(db, e, "checks", &head)?;
    }
    if e.state != "waits" && hub::now() - e.at > PATIENCE { return stop(db, e, "not green after 60 minutes") }
    Ok(())
}
