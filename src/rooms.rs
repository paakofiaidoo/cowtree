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

/// The project a message belongs to: its channel, else the project of the seat that writes, else of the seat that gets it.
pub fn of_message(db: &Connection, sender: &str, to: &str) -> Res<String> {
    if let Some(key) = to.strip_prefix('#') { return Ok(key.into()) }
    for seat in [sender, to] {
        if let Some((key, _)) = of_seat(db, seat)? { return Ok(key) }
    }
    Ok(String::new())
}

fn tag(db: &Connection, name: &str, key: &str) -> Res<()> {
    db.execute("update messages set project=?1 where project='' and (sender=?2 or recipient=?2)", [key, name])?;
    Ok(())
}

/// Once: messages from before the tag get the project that their seat has now.
pub fn tag_old(db: &Connection) -> Res<()> {
    if !option(db, "messages_tagged")?.is_empty() { return Ok(()) }
    crate::hub::write(db, |db| {
        db.execute("update messages set project=substr(recipient,2) where project='' and recipient like '#%'", [])?;
        let seats = rows(db, "select name from agents", [], |r| r.get::<_, String>(0))?;
        let known = seats.iter().map(|n| Ok((n, of_seat(db, n)?))).collect::<Res<Vec<_>>>()?;
        for (name, of) in &known {
            if let Some((key, _)) = of { db.execute("update messages set project=?1 where project='' and sender=?2", [key, *name])?; }
        }
        for (name, of) in &known {
            if let Some((key, _)) = of { tag(db, name, key)?; }
        }
        set_option(db, "messages_tagged", "1")
    })
}

/// Links the chat of a seat to a project; an empty project gives the choice back to cowtree.
pub fn link(db: &Connection, by: &str, name: &str, project: &str) -> Res<String> {
    let k = if project.is_empty() { String::new() } else { channel(db, project)?[1..].to_string() };
    if db.execute("update agents set project=?1 where name=?2 and status<>'removed'", [&k, name])? == 0 {
        return refused(format!("no agent {name}"));
    }
    event(db, by, &format!("project {}", if k.is_empty() { "automatic" } else { &k }), name)?;
    let now = of_seat(db, name)?;
    if let Some((k, _)) = &now { tag(db, name, k)?; }
    Ok(match now {
        Some((k, _)) => format!("{name} belongs to #{k} now"),
        None => format!("{name} has no project yet"),
    })
}
