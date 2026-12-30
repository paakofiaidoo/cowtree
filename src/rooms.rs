//! Projects and their channels. A channel is a message to "#<first word of the project>"; no master passes it on.
use crate::hub::{Res, clean, event, option, refused, rows, set_option, short};
use rusqlite::Connection;
use serde_json::{Value, json};
use std::collections::BTreeMap;

/// The first word, as the page does for repositories: "Lykafrica gateway" and "lykafrica-web" are "lykafrica".
pub fn key(name: &str) -> String {
    name.trim().to_lowercase().split([' ', '-', '_', '.']).next().unwrap_or_default().to_string()
}

/// (key, name): those the master named, and those that tasks carry.
pub fn projects(db: &Connection) -> Res<BTreeMap<String, String>> {
    let mut all = BTreeMap::new();
    let named = option(db, "projects")?;
    let used = rows(db, "select distinct product from tasks where product<>'' order by product", [], |r| r.get::<_, String>(0))?;
    for name in named.split('\n').map(String::from).chain(used).filter(|n| !key(n).is_empty()) {
        all.entry(key(&name)).or_insert(name);
    }
    Ok(all)
}

pub fn list(db: &Connection) -> Res<Vec<Value>> {
    Ok(projects(db)?.into_iter().map(|(key, name)| json!({"key": key, "name": name})).collect())
}

pub fn set(db: &Connection, names: &[String]) -> Res<()> {
    let names: Vec<String> = names.iter().map(|n| short(&clean(n), 40)).filter(|n| !key(n).is_empty()).collect();
    set_option(db, "projects", &names.join("\n"))
}

/// "#cowtree" as it is stored, or a refusal that names the channels there are.
pub fn channel(db: &Connection, to: &str) -> Res<String> {
    let all = projects(db)?;
    let k = key(to.trim_start_matches('#'));
    if all.contains_key(&k) {
        return Ok(format!("#{k}"));
    }
    refused(format!("no channel {to}. There are: {}", all.keys().map(|k| format!("#{k}")).collect::<Vec<_>>().join(", ")))
}

/// The project of a seat: the one that was chosen, else the newest open work, the seat name, the newest work of all.
pub fn of_seat(db: &Connection, name: &str) -> Res<Option<(String, &'static str)>> {
    let all = projects(db)?;
    let get = |sql: &str| -> Res<Option<String>> { Ok(rows(db, sql, [name], |r| r.get::<_, String>(0))?.first().map(|p| key(p)).filter(|k| all.contains_key(k))) };
    if let Some(k) = get("select project from agents where name=?")? { return Ok(Some((k, "chosen"))) }
    if let Some(k) = get("select product from tasks where agent=? and product<>'' and status='open' order by id desc limit 1")? { return Ok(Some((k, "work"))) }
    if let Some(k) = Some(key(name)).filter(|k| all.contains_key(k)) { return Ok(Some((k, "name"))) }
    Ok(get("select product from tasks where agent=? and product<>'' order by id desc limit 1")?.map(|k| (k, "work")))
}

/// Links the chat of a seat to a project; an empty project gives the choice back to cowtree.
pub fn link(db: &Connection, by: &str, name: &str, project: &str) -> Res<String> {
    let k = if project.is_empty() { String::new() } else { channel(db, project)?[1..].to_string() };
    if db.execute("update agents set project=?1 where name=?2 and status<>'removed'", [&k, name])? == 0 {
        return refused(format!("no agent {name}"));
    }
    event(db, by, &format!("project {}", if k.is_empty() { "automatic" } else { &k }), name)?;
    Ok(match of_seat(db, name)? {
        Some((k, _)) => format!("{name} belongs to #{k} now"),
        None => format!("{name} has no project yet"),
    })
}
