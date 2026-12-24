//! Tokens that each agent used today, counted from the log of its current Claude Code session. Other tools give no number.
use crate::hub;
use chrono::{DateTime, Local, NaiveDate};
use serde_json::{Map, Value};
use std::collections::{HashMap, HashSet};
use std::fs::File;
use std::io::{BufRead, BufReader, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::sync::{LazyLock, Mutex, PoisonError};

#[derive(Default)]
struct Count {
    day: NaiveDate,
    read: u64,
    used: u64,
    /// A log repeats the numbers of one answer on several lines.
    seen: HashSet<String>,
}

static COUNTS: LazyLock<Mutex<HashMap<PathBuf, Count>>> = LazyLock::new(Default::default);

/// Reads only what is new. Input, output and cache writes count; cache reads do not.
fn count(path: &Path, c: &mut Count) -> std::io::Result<u64> {
    let mut file = BufReader::new(File::open(path)?);
    file.seek(SeekFrom::Start(c.read))?;
    let mut line = Vec::new();
    loop {
        line.clear();
        let n = file.read_until(b'\n', &mut line)?;
        // A line without its end is not written fully yet.
        if line.last() != Some(&b'\n') { return Ok(c.used) }
        c.read += n as u64;
        let Some(d) = hub::loads(&line) else { continue };
        let today = d["timestamp"].as_str().and_then(|t| DateTime::parse_from_rfc3339(t).ok()).is_some_and(|t| t.with_timezone(&Local).date_naive() == c.day);
        let usage = &d["message"]["usage"];
        if !today || !usage.is_object() || d["message"]["id"].as_str().is_some_and(|id| !c.seen.insert(id.into())) { continue }
        c.used += ["input_tokens", "output_tokens", "cache_creation_input_tokens"].iter().filter_map(|k| usage[*k].as_u64()).sum::<u64>();
    }
}

/// Agent name and tokens of today, for the agents whose session has a log on this machine.
pub fn today(agents: &[(String, String)]) -> Map<String, Value> {
    let day = Local::now().date_naive();
    let roots = hub::claude_roots();
    let mut all = COUNTS.lock().unwrap_or_else(PoisonError::into_inner);
    let mut out = Map::new();
    for (name, session) in agents {
        if session.len() < 8 || !session.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-') { continue }
        let file = format!("{session}.jsonl");
        let Some(path) = roots.iter().filter_map(|r| std::fs::read_dir(r.join("projects")).ok()).flat_map(|d| d.flatten()).map(|p| p.path().join(&file)).find(|f| f.is_file()) else { continue };
        let c = all.entry(path.clone()).or_default();
        let shorter = path.metadata().map_or(true, |m| m.len() < c.read);
        if c.day != day || shorter { *c = Count { day, ..Count::default() } }
        if let Ok(used) = count(&path, c) && used > 0 { out.insert(name.clone(), used.into()); }
    }
    out
}
