//! What the person said about each version of a mock. An answer stays with the version it was given for.
use crate::hub::{Res, clean, event, now, one, refused, rows, short, tell, when};
use rusqlite::{Connection, params};
use serde_json::{Map, Value, json};

pub const SCHEMA: &str = "
create table if not exists mock_answers(id integer primary key autoincrement, mock integer not null, version integer not null,
  status text not null, note text not null default '', at real not null);
create index if not exists mock_answers_mock on mock_answers(mock, version);
create table if not exists mock_drafts(mock integer not null, version integer not null, screen text not null, note text not null,
  at real not null, primary key(mock, version, screen));
create table if not exists mock_sent(mock integer not null, version integer not null, screen text not null, note text not null,
  primary key(mock, version, screen));
create table if not exists mock_marks(mock integer not null, version integer not null, screen text not null, sid text not null,
  status text not null, note text not null, at real not null, primary key(mock, version, screen));
create table if not exists mock_store(mock integer not null, key text not null, value text not null, at real not null, primary key(mock, key));
";

pub fn keep(db: &Connection, id: i64, version: i64, status: &str, note: &str) -> Res<()> {
    db.execute("insert into mock_answers(mock,version,status,note,at) values(?,?,?,?,?)", params![id, version, status, note, now()])?;
    Ok(())
}

/// The box beside the preview. It is one field: emptied, it is gone in every version.
const ANSWER: &str = "Answer box";
const MOST_ROWS: i64 = 600;
/// The most the person can write in one note.
pub const MOST_TEXT: usize = 20_000;

/// What the person types in a mock, kept as they type. It is not an answer: no agent is told.
pub fn draft(db: &Connection, id: i64, d: &Map<String, Value>) -> Res<()> {
    let version = d.get("version").and_then(Value::as_i64).unwrap_or(0);
    let at = d.get("at").and_then(Value::as_f64).unwrap_or(0.0);
    let text = |k: &str| d.get(k).and_then(Value::as_str);
    let count = |table: &str| one(db, &format!("select count(*) from {table} where mock=?"), [id], |r| r.get::<_, i64>(0)).map(|n| n.unwrap_or(0));
    if let Some(key) = text("key") {
        let key: String = key.chars().take(200).collect();
        match text("value") {
            None => { db.execute("delete from mock_store where mock=? and key=? and at<=?", params![id, key, at])?; }
            Some(value) => {
                if count("mock_store")? >= MOST_ROWS { return refused("this mock keeps too much") }
                db.execute("insert into mock_store values(?,?,?,?) on conflict(mock,key) do update set value=excluded.value, at=excluded.at where excluded.at>=at", params![id, key, value, at])?;
            }
        }
        return Ok(());
    }
    let (Some(screen), Some(note)) = (text("screen"), text("note")) else { return refused("nothing to keep") };
    let screen: String = screen.chars().take(120).collect();
    let note: String = note.chars().take(MOST_TEXT).collect();
    // A mock that names its screens also keeps whether each one is OK or must change.
    if let Some(sid) = text("sid") {
        let status = text("status").filter(|s| matches!(*s, "ok" | "change")).unwrap_or("");
        if status.is_empty() && note.trim().is_empty() {
            db.execute("delete from mock_marks where mock=? and version=? and screen=?", params![id, version, screen])?;
            db.execute("delete from mock_drafts where mock=? and version=? and screen=?", params![id, version, screen])?;
            return Ok(());
        }
        if count("mock_marks")? >= MOST_ROWS { return refused("this mock keeps too much") }
        let sid: String = sid.chars().take(120).collect();
        db.execute("insert into mock_marks values(?,?,?,?,?,?,?) on conflict(mock,version,screen) do update set sid=excluded.sid, status=excluded.status, note=excluded.note, at=excluded.at where excluded.at>=at", params![id, version, screen, sid, status, note, at])?;
        return Ok(());
    }
    if note.trim().is_empty() {
        if screen == ANSWER { db.execute("delete from mock_drafts where mock=? and screen=?", params![id, screen])?; }
        else { db.execute("delete from mock_drafts where mock=? and version=? and screen=?", params![id, version, screen])?; }
        return Ok(());
    }
    if count("mock_drafts")? >= MOST_ROWS { return refused("this mock keeps too much") }
    db.execute("insert into mock_drafts values(?,?,?,?,?) on conflict(mock,version,screen) do update set note=excluded.note, at=excluded.at where excluded.at>=at", params![id, version, screen, note, at])?;
    Ok(())
}

type Note = (i64, String, String, String);

/// Each screen the person wrote on or marked: (version, screen, status, note). A mark wins over the plain note of the same version.
/// The notes of a design file replace the ones it gave before. Notes of the web page stay.
pub fn from_design(db: &Connection, id: i64, version: i64, said: &[Value]) -> Res<()> {
    db.execute("delete from mock_marks where mock=? and version=? and sid like 'design:%'", params![id, version])?;
    for s in said {
        let mut d = s.as_object().cloned().unwrap_or_default();
        d.insert("sid".into(), format!("design:{}", s["sid"].as_str().unwrap_or("")).into());
        d.insert("version".into(), version.into());
        d.insert("at".into(), (crate::hub::now() * 1000.0).into());
        draft(db, id, &d)?;
        // What an older version already told the agent is not told again.
        let (screen, told) = (s["screen"].as_str().unwrap_or("").chars().take(120).collect::<String>(), format!("{}\n{}", s["status"].as_str().unwrap_or(""), s["note"].as_str().unwrap_or("")));
        db.execute("insert or ignore into mock_sent select mock, ?2, screen, note from mock_sent where mock=?1 and screen=?3 and note=?4 limit 1", params![id, version, screen, told])?;
    }
    Ok(())
}

fn screens(db: &Connection, id: i64) -> Res<Vec<Note>> {
    let sql = "select version, screen, status, note, at from mock_marks where mock=?1
      union all select version, screen, '', note, at from mock_drafts d where mock=?1 and screen<>?2
        and not exists(select 1 from mock_marks m where m.mock=d.mock and m.version=d.version and m.screen=d.screen)
      order by 1 desc, 5";
    rows(db, sql, params![id, ANSWER], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)))
}

/// The newest note of each screen that the person did not send yet: all of them, or one screen.
fn waiting(db: &Connection, id: i64, only: &str) -> Res<Vec<Note>> {
    let mut seen = std::collections::HashSet::new();
    let mut out = vec![];
    for (v, screen, status, note) in screens(db, id)? {
        if !seen.insert(screen.clone()) || (!only.is_empty() && screen != only) { continue }
        let was = one(db, "select note from mock_sent where mock=? and version=? and screen=?", params![id, v, screen], |r| r.get::<_, String>(0))?;
        if was != Some(format!("{status}\n{note}")) { out.push((v, screen, status, note)) }
    }
    Ok(out)
}

/// Screens marked "change" with no words. They say nothing to the agent.
pub fn wordless(db: &Connection, id: i64, only: &str) -> Res<Vec<String>> {
    Ok(waiting(db, id, only)?.into_iter().filter(|(_, _, status, note)| status == "change" && clean(note).trim().is_empty()).map(|n| n.1).collect())
}

/// What waits to be sent, as text. Empty when there is nothing.
pub fn unsent(db: &Connection, id: i64, version: i64, said: &str, only: &str) -> Res<String> {
    let mut lines = vec![];
    for (v, screen, status, note) in waiting(db, id, only)? {
        if status.is_empty() && said.contains(note.trim()) { continue }
        let older = if v == version { String::new() } else { format!(" (written on version {v})") };
        let what = match (status.as_str(), clean(&note).trim()) {
            ("ok", "") => "OK".into(),
            ("ok", n) => format!("OK. {n}"),
            (_, "") => "must change".into(),
            (_, n) => n.to_string(),
        };
        lines.push(format!("- {screen}{older}: {what}"));
    }
    lines.sort();
    Ok(if lines.is_empty() { String::new() } else { format!("\nNotes per screen:\n{}", lines.join("\n")) })
}

pub fn sent(db: &Connection, id: i64, only: &str) -> Res<()> {
    for (v, screen, status, note) in screens(db, id)? {
        if only.is_empty() || screen == only {
            db.execute("insert or replace into mock_sent values(?,?,?,?)", params![id, v, screen, format!("{status}\n{note}")])?;
        }
    }
    Ok(())
}

/// The words of the answer box went out with the answer.
pub fn answered(db: &Connection, id: i64) -> Res<()> {
    db.execute("delete from mock_drafts where mock=? and screen=?", params![id, ANSWER])?;
    Ok(())
}

/// The script that goes into a mock page: a sandbox has no storage of its own, so the hub is its storage.
pub fn keeper(db: &Connection, id: i64, url: &str) -> Res<String> {
    let version = one(db, "select version from mocks where id=?", [id], |r| r.get::<_, i64>(0))?.unwrap_or(0);
    let store: Map<String, Value> = rows(db, "select key, value from mock_store where mock=?", [id], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))?
        .into_iter().map(|(k, v)| (k, v.into())).collect();
    let config = json!({"url": url, "version": version, "store": store}).to_string().replace('<', "\\u003c");
    Ok(format!("<script>{}</script>", include_str!("shim.js").replacen("__CONFIG__", &config, 1)))
}

/// Nobody approves what cannot be seen.
pub fn gone(db: &Connection, id: i64) -> Res<bool> {
    Ok(one(db, "select path from mocks where id=?", [id], |r| r.get::<_, String>(0))?.is_some_and(|p| !std::path::Path::new(&p).is_file()))
}

/// Only the page calls this, for the person who signed in with the PIN.
pub fn disapprove(db: &Connection, id: i64, agent: &str, version: i64, note: &str) -> Res<String> {
    let note: String = clean(note).chars().take(MOST_TEXT).collect();
    db.execute("update mocks set status='disapproved' where id=?", [id])?;
    keep(db, id, version, "disapproved", &note)?;
    event(db, "user", "mock disapproved", &format!("mock {id}"))?;
    let more = if note.is_empty() { String::new() } else { format!(": {note}") };
    let notes = unsent(db, id, version, &note, "")?;
    let n = tell(db, "user", agent, &format!("mock {id} v{version} disapproved{more}{notes}"))?;
    sent(db, id, "")?;
    answered(db, id)?;
    Ok(format!("sent #{n} to {agent}"))
}

/// The person said in a chat what must change: the mock no longer waits for them until its next version.
pub fn changing(db: &Connection, who: &str, id: i64, note: &str) -> Res<String> {
    let found = one(db, "select status, version, agent, title from mocks where id=?", [id], |r| Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)?, r.get::<_, String>(2)?, r.get::<_, String>(3)?)))?;
    let Some((state, version, agent, title)) = found else { return refused(format!("no mock {id}")) };
    if state != "open" { return refused(format!("mock {id} does not wait for the person: {state}")) }
    let note = short(&clean(note), 300);
    if note.trim().is_empty() { return refused("write what changes: cowtree chat mock changing 3 \"bigger buttons\"") }
    db.execute("update mocks set status='changing' where id=?", [id])?;
    keep(db, id, version, "changing", &note)?;
    event(db, who, "mock changing", &format!("mock {id}"))?;
    if agent != who { tell(db, who, &agent, &format!("Mock {id} \"{title}\" (version {version}) needs changes, the person said so in my chat: {note}. Send the next version with the same file"))?; }
    Ok(format!("mock {id} shows \"Being changed\" and no longer waits for the person. Send the next version with the same file: cowtree chat mock <file> <title>"))
}

/// The last answer for each version, newest version first: (version, status, note, at).
fn answers(db: &Connection, id: i64) -> Res<Vec<(i64, String, String, f64)>> {
    let sql = "select version, status, note, at from mock_answers a where mock=? and id=(select max(id) from mock_answers where mock=a.mock and version=a.version) order by version desc";
    rows(db, sql, [id], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)))
}

/// The folder that holds the mocks folder, past the usual places for design work.
pub fn product(path: &str) -> &str {
    let mut up = path.split('/').rev().skip_while(|p| *p != "mocks").skip(1);
    up.find(|p| !matches!(*p, "design" | "docs" | "business-logic")).unwrap_or("")
}

/// For the page: the note of this version, and what the person said about the versions before.
pub fn fill(db: &Connection, m: &mut Map<String, Value>) -> Res<()> {
    let (id, version) = (m.get("id").and_then(Value::as_i64).unwrap_or(0), m.get("version").and_then(Value::as_i64).unwrap_or(0));
    let open = m.get("status").and_then(Value::as_str) == Some("open");
    let mut past = vec![];
    for (v, status, note, at) in answers(db, id)? {
        if v == version && !open {
            m.insert("note".into(), note.into());
            m.insert("answered".into(), at.into());
        } else if v < version {
            past.push(json!({"version": v, "status": status, "note": note, "at": at}));
        }
    }
    if !past.is_empty() { m.insert("past".into(), past.into()); }
    let told: std::collections::HashSet<(i64, String, String)> = rows(db, "select version, screen, note from mock_sent where mock=?", [id], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?.into_iter().collect();
    let mut drafts: Vec<Value> = screens(db, id)?.into_iter().map(|(v, screen, status, note)| {
        let sent = told.contains(&(v, screen.clone(), format!("{status}\n{note}")));
        json!({"version": v, "screen": screen, "status": status, "note": note, "sent": sent})
    }).collect();
    let answer = rows(db, "select version, note from mock_drafts where mock=? and screen=? order by version desc", params![id, ANSWER], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?)))?;
    drafts.extend(answer.into_iter().map(|(v, note)| json!({"version": v, "screen": ANSWER, "status": "", "note": note})));
    if !drafts.is_empty() { m.insert("drafts".into(), drafts.into()); }
    Ok(())
}

/// For an agent: the state of the mock and the note, and the same for older versions.
pub fn status(db: &Connection, id: i64) -> Res<String> {
    let found = one(db, "select status, version, title from mocks where id=?", [id], |r| Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)?, r.get::<_, String>(2)?)))?;
    let Some((state, version, title)) = found else { return refused(format!("no mock {id}")) };
    let name = |s: &str| if s == "open" { "waiting".to_string() } else { s.to_string() };
    let all = answers(db, id)?;
    let mine = all.iter().find(|a| a.0 == version && state != "open");
    let mut out = vec![format!("mock {id} · version {version} · {} · {title}", name(&state))];
    out.push(format!("  | note: {}", mine.map_or("none", |a| if a.2.is_empty() { "none" } else { &a.2 })));
    if let Some(a) = mine { out.push(format!("  | answered: {}", when(Some(a.3)))) }
    for (v, s, note, _) in all.iter().filter(|a| a.0 < version) {
        out.push(format!("  | version {v} · {}{}", name(s), if note.is_empty() { String::new() } else { format!(" · {note}") }));
    }
    Ok(out.join("\n"))
}
