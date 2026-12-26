//! Projects and their channels. A channel is a message to "#<first word of the project>"; no master passes it on.
use crate::hub::{Res, clean, option, refused, rows, set_option, short};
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
