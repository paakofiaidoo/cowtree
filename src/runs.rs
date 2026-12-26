//! The watch list: the page program asks GitHub about each run and writes to the agent when it ends, so no agent waits for it.
use crate::hub::{self, Res, event, now, refused, rows, tell, write};
use crate::pulls::{Checks, checks, gh_json};
use rusqlite::{Connection, OptionalExtension, params};
use serde_json::{Value, json};

const TABLE: &str = "create table if not exists watches(id integer primary key autoincrement, agent text not null, repo text not null, kind text not null, number integer not null,
  title text not null, url text not null, next text not null default '', state text not null default 'runs', why text not null default '', at real not null, seen real not null, ended real)";
/// A run that did not end after this time is no longer watched.
const PATIENCE: f64 = 6.0 * 3600.0;
/// Checks of a new commit take a moment to show; after this time there are none.
const NO_CHECKS: f64 = 600.0;
/// Ended runs stay on the list for a day.
const KEEP: f64 = 86400.0;

#[derive(PartialEq, Debug, Clone)]
struct Target {
    repo: String,
    kind: &'static str,
    number: i64,
}

/// `owner/repo#12` or the link of a pull request.
pub fn pull_of(words: &str) -> Option<(String, i64)> {
    target(&[words.to_string()]).filter(|t| t.kind == "pull").map(|t| (t.repo, t.number))
}

/// A link to a run or a pull request.
fn target(words: &[String]) -> Option<Target> {
    let text = words.join(" ");
    let short = text.trim().trim_start_matches("https://github.com/").replace("/actions/runs/", " ").replace("/pull/", "#");
    let at = short.find(['#', ' '])?;
    let (repo, kind) = (&short[..at], if short[at..].starts_with('#') { "pull" } else { "run" });
    let rest = short[at + 1..].trim_start();
    let digits: String = rest.chars().take_while(char::is_ascii_digit).collect();
    let good = |p: &str| !p.is_empty() && !p.starts_with(['-', '.']) && p.chars().all(|c| c.is_ascii_alphanumeric() || "-_.".contains(c));
    let (owner, name) = repo.split_once('/')?;
    let after_ok = rest[digits.len()..].is_empty() || rest[digits.len()..].starts_with(['/', '?', '#']);
    if !good(owner) || !good(name) || !after_ok { return None }
    Some(Target { repo: repo.into(), kind, number: digits.parse().ok().filter(|n| *n > 0)? })
}

struct Look {
    title: String,
    url: String,
    /// The result and its reason; None while it runs.
    end: Option<(&'static str, String)>,
}

fn names(list: &Value, key: &str) -> String {
    let bad = |c: &&Value| {
        let result = c["conclusion"].as_str().filter(|s| !s.is_empty()).or_else(|| c["state"].as_str()).unwrap_or("").to_uppercase();
        !matches!(result.as_str(), "" | "SUCCESS" | "NEUTRAL" | "SKIPPED" | "PENDING" | "EXPECTED")
    };
    let found: Vec<&str> = list.as_array().into_iter().flatten().filter(bad).filter_map(|c| c[key].as_str().or_else(|| c["context"].as_str())).take(5).collect();
    if found.is_empty() { String::new() } else { format!("not green: {}", hub::short(&hub::clean(&found.join(", ")), 160)) }
}

fn look(t: &Target) -> Res<Look> {
    let number = t.number.to_string();
    let text = |v: &Value, k: &str| hub::short(&hub::clean(v[k].as_str().unwrap_or("")), 100);
    if t.kind == "run" {
        let v = gh_json(&["run", "view", &number, "-R", &t.repo, "--json", "status,conclusion,workflowName,displayTitle,url,jobs"])?;
        let end = (v["status"] == "completed").then(|| match v["conclusion"].as_str().unwrap_or("") {
            "success" => ("green", String::new()),
            "cancelled" => ("cancelled", String::new()),
            _ => ("failed", names(&v["jobs"], "name")),
        });
        return Ok(Look { title: format!("{}: {}", text(&v, "workflowName"), text(&v, "displayTitle")), url: text(&v, "url"), end });
    }
    let v = gh_json(&["pr", "view", &number, "-R", &t.repo, "--json", "title,url,state,mergeable,statusCheckRollup"])?;
    let list = &v["statusCheckRollup"];
    let end = match (v["state"].as_str().unwrap_or(""), checks(list)) {
        ("MERGED", _) => Some(("merged", String::new())),
        ("CLOSED", _) => Some(("closed", String::new())),
        _ if v["mergeable"] == "CONFLICTING" => Some(("failed", "conflict with the main branch".into())),
        (_, Checks::Failed) => Some(("failed", names(list, "name"))),
        (_, Checks::Green) if list.as_array().is_some_and(|l| !l.is_empty()) => Some(("green", String::new())),
        _ => None,
    };
    let none = list.as_array().is_none_or(Vec::is_empty) && end.is_none();
    Ok(Look { title: text(&v, "title"), url: text(&v, "url"), end: if none { Some(("none", "no check started".into())) } else { end } })
}

fn has_table(db: &Connection) -> Res<bool> {
    Ok(db.query_row("select 1 from sqlite_master where type='table' and name='watches'", [], |_| Ok(())).optional()?.is_some())
}

/// The network is used outside the write to the hub.
pub fn add(db: &Connection, agent: &str, words: &[String], next: &str) -> Res<String> {
    let Some(t) = target(words) else { return refused("give a link of GitHub to a run or a pull request, or owner/repo#12, or owner/repo and the number of the run") };
    let seen = look(&t)?;
    if let Some((state, why)) = seen.end.filter(|e| e.0 != "none") {
        return refused(format!("it has ended already: {}", [state, &why].join(" ").trim()));
    }
    let id = write(db, |db| {
        db.execute(TABLE, [])?;
        let twice: Option<i64> =
            db.query_row("select id from watches where agent=? and repo=? and kind=? and number=? and ended is null", params![agent, t.repo, t.kind, t.number], |r| r.get(0)).optional()?;
        if let Some(id) = twice { return refused(format!("you watch it already: watch {id}")) }
        let next = hub::short(&hub::clean(next), 300);
        db.execute("insert into watches(agent, repo, kind, number, title, url, next, at, seen) values(?,?,?,?,?,?,?,?,?)", params![agent, t.repo, t.kind, t.number, seen.title, seen.url, next, now(), now()])?;
        let id = db.last_insert_rowid();
        event(db, agent, "watch", &seen.url)?;
        Ok(id)
    })?;
    let page = if crate::web::running()? { "" } else { "\nThe page is off, so nothing looks yet. Start it: cowtree chat page" };
    Ok(format!("watch {id}: {}\nA message comes to you when it ends. Do other work now; do not ask GitHub yourself.{page}", seen.title))
}

pub fn off(db: &Connection, agent: &str, leads: bool, id: i64) -> Res<String> {
    if !has_table(db)? { return refused("nothing is watched") }
    let n = db.execute("update watches set state='off', ended=?1 where id=?2 and ended is null and (agent=?3 or ?4)", params![now(), id, agent, leads])?;
    if n == 0 { return refused(format!("watch {id} is not yours, or it has ended")) }
    event(db, agent, "watch off", &id.to_string())?;
    Ok(format!("watch {id} is off"))
}

/// Runs that are watched now, then those that ended in the last day.
pub fn list(db: &Connection) -> Res<Vec<Value>> {
    if !has_table(db)? { return Ok(vec![]) }
    rows(db, "select id, agent, repo, kind, number, title, url, next, state, why, at, seen, ended from watches where ended is null or ended>? order by ended is not null, ended desc, id", [now() - KEEP], |r| {
        Ok(json!({"id": r.get::<_, i64>(0)?, "agent": r.get::<_, String>(1)?, "repo": r.get::<_, String>(2)?, "kind": r.get::<_, String>(3)?, "number": r.get::<_, i64>(4)?,
            "title": r.get::<_, String>(5)?, "url": r.get::<_, String>(6)?, "next": r.get::<_, String>(7)?, "state": r.get::<_, String>(8)?, "why": r.get::<_, String>(9)?,
            "at": r.get::<_, f64>(10)?, "seen": r.get::<_, f64>(11)?, "ended": r.get::<_, Option<f64>>(12)?}))
    })
}

pub fn lines(db: &Connection, done: bool) -> Res<String> {
    let all: Vec<Value> = list(db)?.into_iter().filter(|w| w["ended"].is_null() != done).collect();
    let line = |w: &Value| {
        let s = |k: &str| w[k].as_str().unwrap_or("");
        format!("watch {} · {} · {} · {} · {}\n  {}", w["id"], s("agent"), [s("state"), s("why")].join(" ").trim(), s("repo"), s("title"), s("url"))
    };
    Ok(if all.is_empty() { "nothing is watched. Start: cowtree chat watch <link of the run or pull request>".into() } else { all.iter().map(line).collect::<Vec<_>>().join("\n") })
}

/// One look at every run on the list. Agents that watch the same run share one question to GitHub.
pub fn step(db: &Connection) -> Res<()> {
    if !has_table(db)? { return Ok(()) }
    let sql = "select repo, kind, number, min(at) from watches where ended is null group by repo, kind, number";
    for (repo, kind, number, since) in rows(db, sql, [], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?, r.get::<_, i64>(2)?, r.get::<_, f64>(3)?)))? {
        let t = Target { repo, kind: if kind == "run" { "run" } else { "pull" }, number };
        let waited = now() - since;
        // GitHub or the network may be away for a while: the next look tries again.
        let end = match look(&t) {
            Ok(l) => l.end.filter(|e| e.0 != "none" || waited > NO_CHECKS),
            Err(_) if waited < PATIENCE => continue,
            Err(e) => Some(("lost", hub::short(&e.to_string(), 160))),
        };
        let end = end.or_else(|| (waited > PATIENCE).then(|| ("late", "not ended after 6 hours; no longer watched".into())));
        write(db, |db| close(db, &t, end))?;
    }
    Ok(())
}

fn close(db: &Connection, t: &Target, end: Option<(&str, String)>) -> Res<()> {
    let key = params![now(), t.repo, t.kind, t.number];
    db.execute("update watches set seen=?1 where repo=?2 and kind=?3 and number=?4 and ended is null", key)?;
    let Some((state, why)) = end else { return Ok(()) };
    let sql = "select id, agent, title, url, next from watches where repo=? and kind=? and number=? and ended is null";
    let open = rows(db, sql, params![t.repo, t.kind, t.number], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?, r.get::<_, String>(2)?, r.get::<_, String>(3)?, r.get::<_, String>(4)?)))?;
    // One line for everyone, however many watched it. It wakes nobody.
    if let Some((_, _, title, url, _)) = open.first() {
        tell(db, "system", "all", &format!("Run ended: {state} · {title}\n{url}"))?;
    }
    for (id, agent, title, url, next) in open {
        db.execute("update watches set state=?, why=?, ended=? where id=?", params![state, why, now(), id])?;
        let why = if why.is_empty() { String::new() } else { format!(" ({why})") };
        let next = if next.is_empty() { String::new() } else { format!("\nYour note: {next}") };
        tell(db, "system", &agent, &format!("WATCH {id} ENDED: {}{why}\n{title}\n{url}{next}", state.to_uppercase()))?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn targets() {
        let t = |s: &str| target(&s.split(' ').map(String::from).collect::<Vec<_>>()).map(|t| (t.repo, t.kind, t.number));
        let is = |kind, n| Some(("x/y".to_string(), kind, n));
        assert_eq!(t("https://github.com/x/y/actions/runs/12/job/9"), is("run", 12));
        assert_eq!(t("https://github.com/x/y/pull/7/files"), is("pull", 7));
        assert_eq!(t("x/y#7"), is("pull", 7));
        assert_eq!(t("x/y 12"), is("run", 12));
        for bad in ["", "x/y", "x#1", "-x/y#1", "x/y/z#1", "x/y#0", "x/y#1a", "https://evil.com/x/y/pull/1"] {
            assert_eq!(t(bad), None, "{bad}");
        }
    }
}
