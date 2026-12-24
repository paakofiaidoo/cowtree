//! What the person said about each version of a mock. An answer stays with the version it was given for.
use crate::hub::{Res, clean, event, now, one, refused, rows, short, tell, when};
use rusqlite::{Connection, params};
use serde_json::{Map, Value, json};

pub const SCHEMA: &str = "
create table if not exists mock_answers(id integer primary key autoincrement, mock integer not null, version integer not null,
  status text not null, note text not null default '', at real not null);
create index if not exists mock_answers_mock on mock_answers(mock, version);
";

pub fn keep(db: &Connection, id: i64, version: i64, status: &str, note: &str) -> Res<()> {
    db.execute("insert into mock_answers(mock,version,status,note,at) values(?,?,?,?,?)", params![id, version, status, note, now()])?;
    Ok(())
}

/// Nobody approves what cannot be seen.
pub fn gone(db: &Connection, id: i64) -> Res<bool> {
    Ok(one(db, "select path from mocks where id=?", [id], |r| r.get::<_, String>(0))?.is_some_and(|p| !std::path::Path::new(&p).is_file()))
}

/// Only the page calls this, for the person who signed in with the PIN.
pub fn disapprove(db: &Connection, id: i64, agent: &str, version: i64, note: &str) -> Res<String> {
    let note = short(&clean(note), 300);
    db.execute("update mocks set status='disapproved' where id=?", [id])?;
    keep(db, id, version, "disapproved", &note)?;
    event(db, "user", "mock disapproved", &format!("mock {id}"))?;
    let more = if note.is_empty() { String::new() } else { format!(": {note}") };
    let n = tell(db, "user", agent, &format!("mock {id} v{version} disapproved{more}"))?;
    Ok(format!("sent #{n} to {agent}"))
}

/// The last answer for each version, newest version first: (version, status, note, at).
fn answers(db: &Connection, id: i64) -> Res<Vec<(i64, String, String, f64)>> {
    let sql = "select version, status, note, at from mock_answers a where mock=? and id=(select max(id) from mock_answers where mock=a.mock and version=a.version) order by version desc";
    rows(db, sql, [id], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)))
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
