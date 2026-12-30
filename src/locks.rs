//! Locks: a file or folder that one agent edits, or a thing that all share, like a phone. A thing has a line of agents that wait for it.
use rusqlite::{Connection, params};

use crate::hub::{self, Res, now, refused, rows, when};

/// Minutes that a lock from the line lasts until its agent takes it, so that a sleeping agent does not hold a phone.
const OFFER: i64 = 10;

/// A single word that is no file here names a thing that all share.
pub fn thing(word: &str) -> Option<String> {
    let plain = !word.is_empty() && word.chars().all(|c| c.is_alphanumeric() || c == '-' || c == '_');
    (plain && !std::path::Path::new(word).exists()).then(|| word.to_lowercase())
}

fn clash(a: &str, b: &str) -> bool {
    let inside = |a: &str, b: &str| a.starts_with(&format!("{}/", b.trim_end_matches('/')));
    a == b || inside(a, b) || inside(b, a)
}

/// Another agent that holds it or a part of it: who, what, until when.
pub fn holder(db: &Connection, path: &str, me: &str) -> Res<Option<(String, String, f64)>> {
    let all = rows(db, "select agent, path, until from locks where agent<>? and until>?", params![me, now()], |r| Ok((r.get(0)?, r.get::<_, String>(1)?, r.get(2)?)))?;
    Ok(all.into_iter().find(|l| clash(path, &l.1)))
}

fn line(db: &Connection, path: &str) -> Res<Vec<String>> {
    rows(db, "select agent from lock_waits where path=? order by at", [path], |r| r.get(0))
}

pub fn take(db: &Connection, me: &str, path: &str, minutes: i64, wait: bool) -> Res<String> {
    if !(1..=1440).contains(&minutes) { return refused("minutes is 1 to 1440") }
    step(db)?;
    if let Some((agent, held, until)) = holder(db, path, me)? {
        if !wait { return refused(format!("{agent} holds {held} until {}. Wait for it: cowtree chat lock {path} --line", when(Some(until)))) }
        db.execute("insert or ignore into lock_waits(path, agent, minutes, at) values(?,?,?,?)", params![path, me, minutes, now()])?;
        let place = line(db, path)?.iter().position(|a| a == me).unwrap_or(0) + 1;
        return Ok(format!("{agent} holds {held} until {}. You are number {place} in the line; a message comes when it is yours. Go on with other work", when(Some(until))));
    }
    db.execute("delete from lock_waits where path=? and agent=?", [path, me])?;
    db.execute("insert or replace into locks values(?,?,?)", params![path, me, now() + minutes as f64 * 60.0])?;
    Ok(format!("locked {path} for {minutes} minutes"))
}

pub fn free(db: &Connection, me: &str, master: bool, path: &str) -> Res<String> {
    let Some(owner) = hub::one(db, "select agent from locks where path=? and until>?", params![path, now()], |r| r.get::<_, String>(0))?.filter(|o| o == me || master) else {
        if db.execute("delete from lock_waits where path=? and agent=?", [path, me])? > 0 { return Ok(format!("you left the line for {path}")) }
        return match holder(db, path, me)? {
            Some((agent, held, _)) if held == path => refused(format!("the lock belongs to {agent}")),
            _ => refused(format!("no lock on {path}")),
        };
    };
    db.execute("delete from locks where path=? and agent=?", [path, &owner])?;
    step(db)?;
    Ok(format!("unlocked {path}"))
}

pub fn list(db: &Connection) -> Res<Vec<String>> {
    let mut out = vec![];
    for (path, agent, until) in rows(db, "select path, agent, until from locks where until>? order by path", [now()], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?, r.get::<_, f64>(2)?)))? {
        let after = line(db, &path)?;
        out.push(format!("{path} · {agent} · until {}{}", when(Some(until)), if after.is_empty() { String::new() } else { format!(" · then {}", after.join(", ")) }));
    }
    Ok(out)
}

fn waits(db: &Connection) -> Res<Vec<(String, String, i64)>> {
    rows(db, "select path, agent, minutes from lock_waits order by at", [], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))
}

/// Old locks end, and the first in each line gets what is free. True when somebody got something.
pub fn step(db: &Connection) -> Res<bool> {
    db.execute("delete from locks where until<?", [now()])?;
    let mut moved = false;
    for (path, agent, minutes) in waits(db)? {
        if holder(db, &path, &agent)?.is_some() { continue }
        let first = minutes.min(OFFER);
        db.execute("delete from lock_waits where path=? and agent=?", [&path, &agent])?;
        db.execute("insert or replace into locks values(?,?,?)", params![path, agent, now() + first as f64 * 60.0])?;
        hub::tell(db, "system", &agent, &format!("LOCK: {path} is yours for {first} minutes. Take it: cowtree chat lock {path} --minutes {minutes}. Let it go: cowtree chat unlock {path}"))?;
        moved = true;
    }
    Ok(moved)
}

/// The page runs this now and then. It writes only when there is something to do.
pub fn tick(db: &Connection) -> Res<bool> {
    if waits(db)?.is_empty() { return Ok(false) }
    hub::write(db, step)
}
