//! Small helps for an agent: is this program old, which first names are free, and "I hit my usage limit".
use crate::hub::{Res, clean, event, now, option, refused, rows, set_option, short};
use rusqlite::Connection;
use serde_json::{Value, json};

pub const VERSION: &str = env!("CARGO_PKG_VERSION");

fn parts(v: &str) -> Vec<u64> {
    v.split('.').map(|p| p.parse().unwrap_or(0)).collect()
}

/// The hub keeps the newest version that wrote to it. An older program gets a warning with its own path.
pub fn old_program(db: &Connection) -> Res<Option<String>> {
    let newest = option(db, "program")?;
    if newest.is_empty() || parts(&newest) < parts(VERSION) {
        set_option(db, "program", VERSION)?;
        return Ok(None);
    }
    if parts(&newest) == parts(VERSION) { return Ok(None) }
    let path = std::env::current_exe().map(|p| p.display().to_string()).unwrap_or_default();
    Ok(Some(format!("THIS PROGRAM IS OLD: cowtree {VERSION}, the hub is written by {newest}\n  It ran from {path}\n  Update it (./install.sh in the cowtree folder), or call the newer cowtree by its full path")))
}

const NAMES: [&str; 24] = [
    "Abena", "Adjoa", "Akua", "Ama", "Araba", "Efua", "Ekow", "Esi", "Fiifi", "Kojo", "Kwame", "Kweku", "Mara", "Nana", "Naa", "Nii", "Oko", "Serwa", "Sena", "Tawia", "Yaa",
    "Yaw", "Zuri", "Lamisi",
];

/// Three first names that nobody has, for an agent whose choice was taken.
pub fn free_names(db: &Connection) -> Res<Vec<&'static str>> {
    let used: Vec<String> = rows(db, "select lower(alias) from agents union select name from agents", [], |r| r.get(0))?;
    let start = (now() as usize) % NAMES.len();
    Ok(NAMES.iter().cycle().skip(start).take(NAMES.len()).filter(|n| !used.contains(&n.to_lowercase())).take(3).copied().collect())
}

fn key(name: &str) -> String {
    format!("limit:{name}")
}

/// An agent says it hit its usage limit, and until when. Its open work then shows as "needs an owner"; nothing moves by itself.
pub fn set_limit(db: &Connection, name: &str, until: &str) -> Res<String> {
    let until = short(&clean(until), 80);
    if until.is_empty() { return refused("say until when, for example: cowtree chat limit \"until 14:00\"; back again: cowtree chat limit off") }
    if until == "off" {
        db.execute("delete from settings where key=?", [key(name)])?;
        event(db, name, "limit over", name)?;
        return Ok("you are back; your work is yours again".into());
    }
    set_option(db, &key(name), &json!({"until": until, "at": now()}).to_string())?;
    event(db, name, "limit reached", name)?;
    Ok(format!("noted: limit reached, {until}. Your open work shows as \"needs an owner\"; a lead or the master may give it to another. When you are back: cowtree chat limit off"))
}

pub fn limit(db: &Connection, name: &str) -> Res<Option<String>> {
    let raw = option(db, &key(name))?;
    Ok(serde_json::from_str::<Value>(&raw).ok().and_then(|v| v["until"].as_str().map(String::from)))
}

/// Open work of an agent that cannot go on: it said "limit reached", or it is silent for an hour. For the page.
pub fn ownerless(db: &Connection) -> Res<Vec<Value>> {
    let sql = "select t.id, t.agent, a.seen from tasks t join agents a on a.name=t.agent and a.status='active' where t.status in ('open','back') order by t.id";
    let mut out = vec![];
    for (id, agent, seen) in rows(db, sql, [], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?, r.get::<_, Option<f64>>(2)?)))? {
        if let Some(until) = limit(db, &agent)? {
            out.push(json!({"id": id, "agent": agent, "why": "limit", "until": until}));
        } else if seen.unwrap_or(0.0) < now() - SILENT {
            out.push(json!({"id": id, "agent": agent, "why": "silent", "seen": seen}));
        }
    }
    Ok(out)
}
/// Seconds without a sign of life after which open work "needs an owner".
pub const SILENT: f64 = 3600.0;

/// Plain messages to all end the wait of this agent too. The usual is: they wait in the inbox.
pub fn listens_to_all(db: &Connection, name: &str) -> Res<bool> {
    Ok(option(db, &format!("listen:{name}"))? == "all")
}

pub fn set_listen(db: &Connection, name: &str, what: &str) -> Res<String> {
    match what {
        "all" => set_option(db, &format!("listen:{name}"), "all")?,
        "less" => set_option(db, &format!("listen:{name}"), "")?,
        _ => return refused("say less or all: cowtree chat listen less"),
    }
    Ok(if what == "all" { "Your wait ends on every message to all now." } else { "Your wait ends on messages to you, words of the person and new rules. Plain messages to all stay in your inbox." }.into())
}

/// What a seat read from its own tool: percent used of the week, of the 5 hours, and of its context.
pub fn set_quota(db: &Connection, name: &str, week: Option<i64>, five: Option<i64>, context: Option<i64>) -> Res<String> {
    let all = [week, five, context];
    if all.iter().all(Option::is_none) || all.iter().flatten().any(|n| !(0..=100).contains(n)) {
        return refused("give at least one percent from 0 to 100: --week, --five, --context");
    }
    set_option(db, &format!("quota:{name}"), &json!({"week": week, "five": five, "context": context, "at": now()}).to_string())?;
    Ok("noted; it shows on the Home page".into())
}

/// Reports of the last 6 hours; an older one says nothing about now.
pub fn quotas(db: &Connection) -> Res<Vec<Value>> {
    let all = rows(db, "select substr(key,7), value from settings where key like 'quota:%' order by key", [], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))?;
    Ok(all.into_iter().filter_map(|(name, v)| {
        let mut v: Value = serde_json::from_str(&v).ok()?;
        if now() - v["at"].as_f64()? > 21600.0 { return None }
        v["name"] = name.into();
        Some(v)
    }).collect())
}
