//! Seats keep open work: the hub gives free tasks by itself. Orders of the person are not tasks and are never given.

use std::collections::HashSet;

use rusqlite::{params, Connection};

use crate::hub::{self, Agent, Res};

const KEEP: i64 = 5;
/// A seat that gave no sign for this long gets nothing.
const AWAKE: f64 = 600.0;
const OPEN: &str = "status in ('open','back') and stage not in ('backlog','approval','questions','blocked')";

struct Free {
    id: i64,
    product: String,
}

pub fn keep(db: &Connection) -> Res<i64> {
    let v = hub::option(db, "keep_tasks")?;
    Ok(if v == "off" { 0 } else { v.parse().unwrap_or(KEEP) })
}

fn held(db: &Connection, name: &str) -> Res<i64> {
    Ok(db.query_row(&format!("select count(*) from tasks where agent=? and {OPEN}"), [name], |r| r.get(0))?)
}

/// Free tasks that fit the seat: its own products first, then tasks that name it, then tasks with no product.
fn fitting(db: &Connection, a: &Agent) -> Res<Vec<i64>> {
    let products: HashSet<String> = hub::rows(db, "select distinct lower(product) from tasks where agent=? and product<>''", [&a.name], |r| r.get(0))?.into_iter().collect();
    let called = format!("{} {}", a.name, a.alias).to_lowercase();
    let free = hub::rows(db, "select id, lower(product) from tasks where agent='' and giver<>'user' and status='open' and stage in ('','todo') order by urgent<>'yes', id", [],
        |r| Ok(Free { id: r.get(0)?, product: r.get(1)? }))?;
    let mut fit: Vec<(u8, i64)> = free.into_iter().filter_map(|t| {
        let rank = if products.contains(&t.product) { 0 } else if !t.product.is_empty() && called.contains(&t.product) { 1 } else if t.product.is_empty() { 2 } else { return None };
        Some((rank, t.id))
    }).collect();
    fit.sort_by_key(|f| f.0);
    Ok(fit.into_iter().map(|f| f.1).collect())
}

fn give(db: &Connection, a: &Agent, id: i64) -> Res<()> {
    db.execute("update tasks set agent=?, stage='' where id=? and agent=''", params![a.name, id])?;
    hub::log_task(db, id, "system", &format!("given to {}", a.name), "free and fits this seat")
}

/// The next task of one agent: its own first, else a free one that fits.
pub fn next(db: &Connection, a: &Agent) -> Res<Option<i64>> {
    let own = hub::one(db, &format!("select id from tasks where agent=? and {OPEN} order by urgent<>'yes', status<>'back', id"), [&a.name], |r| r.get(0))?;
    if own.is_some() || a.role != "agent" { return Ok(own) }
    let free = fitting(db, a)?.first().copied();
    if let Some(id) = free { give(db, a, id)?; }
    Ok(free)
}

/// Fills every awake seat up to the number. The master hears once when a seat is short and nothing fits.
pub fn step(db: &Connection, limited: &HashSet<String>) -> Res<()> {
    let n = keep(db)?;
    if n == 0 { return Ok(()) }
    hub::write(db, |db| {
        let seats = hub::rows(db, "select * from agents where status='active' and role='agent' and key_hash is not null and tool<>'files' and own='' order by name", [], Agent::from_row)?;
        let mut short = Vec::new();
        for a in seats {
            let key: Option<String> = db.query_row("select key_hash from agents where name=?", [&a.name], |r| r.get(0))?;
            if hub::now() - hub::life(&a).0 > AWAKE || key.is_some_and(|k| limited.contains(&k)) { continue }
            let mut has = held(db, &a.name)?;
            let mut given = Vec::new();
            for id in fitting(db, &a)?.into_iter().take(usize::try_from(n - has).unwrap_or(0)) {
                give(db, &a, id)?;
                given.push(id.to_string());
                has += 1;
            }
            if !given.is_empty() {
                hub::tell(db, "system", &a.name, &format!("Free work for you: task {}. Start with: cowtree chat next", given.join(", ")))?;
            }
            // Once, until the seat is full again.
            let mark = format!("short:{}", a.name);
            let told = !hub::option(db, &mark)?.is_empty();
            if has >= n && told {
                hub::set_option(db, &mark, "")?;
            } else if has < n && !told {
                hub::set_option(db, &mark, "yes")?;
                short.push(format!("{} has {has}", if a.alias.is_empty() { a.name } else { a.alias }));
            }
        }
        if !short.is_empty()
            && let Some(m) = hub::master(db)?
        {
            hub::tell(db, "system", &m.name, &format!("{}: no free task fits", short.join(", ")))?;
        }
        Ok(())
    })
}
