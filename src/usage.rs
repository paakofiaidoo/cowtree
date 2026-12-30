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
    models: HashMap<String, u64>,
    /// What the last answer read: the size of the session's context now.
    context: u64,
    /// The model of the last answer, also of an earlier day.
    model: String,
    /// A log repeats the numbers of one answer on several lines.
    seen: HashSet<String>,
}

static COUNTS: LazyLock<Mutex<HashMap<PathBuf, Count>>> = LazyLock::new(Default::default);

/// Reads only what is new. Input, output and cache writes count; cache reads do not.
fn count(path: &Path, c: &mut Count) -> std::io::Result<()> {
    let mut file = BufReader::new(File::open(path)?);
    file.seek(SeekFrom::Start(c.read))?;
    let mut line = Vec::new();
    loop {
        line.clear();
        let n = file.read_until(b'\n', &mut line)?;
        // A line without its end is not written fully yet.
        if line.last() != Some(&b'\n') { return Ok(()) }
        c.read += n as u64;
        let Some(d) = hub::loads(&line) else { continue };
        let today = d["timestamp"].as_str().and_then(|t| DateTime::parse_from_rfc3339(t).ok()).is_some_and(|t| t.with_timezone(&Local).date_naive() == c.day);
        let usage = &d["message"]["usage"];
        // A subagent can run on another model than its session.
        if let Some(model) = d["message"]["model"].as_str().filter(|m| !m.starts_with('<') && d["isSidechain"] != true) { c.model = model.into() }
        if !today || !usage.is_object() || d["message"]["id"].as_str().is_some_and(|id| !c.seen.insert(id.into())) { continue }
        let add = |keys: &[&str]| keys.iter().filter_map(|k| usage[*k].as_u64()).sum::<u64>();
        let n = add(&["input_tokens", "output_tokens", "cache_creation_input_tokens"]);
        c.used += n;
        let context = add(&["input_tokens", "cache_read_input_tokens", "cache_creation_input_tokens"]);
        if context > 0 { c.context = context }
        if let Some(model) = d["message"]["model"].as_str().filter(|m| n > 0 && !m.starts_with('<')) { *c.models.entry(model.into()).or_default() += n }
    }
}

#[derive(Default)]
pub struct Today {
    pub tokens: Map<String, Value>,
    pub models: std::collections::BTreeMap<String, u64>,
    pub context: Map<String, Value>,
    /// By agent: the model it runs on.
    pub model: HashMap<String, String>,
}

/// Tokens of today by agent and by model, for the agents whose session has a log on this machine.
pub fn today(agents: &[(String, String)]) -> Today {
    let day = Local::now().date_naive();
    let roots = hub::claude_roots();
    let mut all = COUNTS.lock().unwrap_or_else(PoisonError::into_inner);
    let mut out = Today::default();
    for (name, session) in agents {
        if session.len() < 8 || !session.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-') { continue }
        let file = format!("{session}.jsonl");
        let Some(path) = roots.iter().filter_map(|r| std::fs::read_dir(r.join("projects")).ok()).flat_map(|d| d.flatten()).map(|p| p.path().join(&file)).find(|f| f.is_file()) else { continue };
        let c = all.entry(path.clone()).or_default();
        let shorter = path.metadata().map_or(true, |m| m.len() < c.read);
        if c.day != day || shorter { *c = Count { day, ..Count::default() } }
        if count(&path, c).is_err() { continue }
        if c.used > 0 { out.tokens.insert(name.clone(), c.used.into()); }
        if c.context > 0 { out.context.insert(name.clone(), c.context.into()); }
        if !c.model.is_empty() { out.model.insert(name.clone(), c.model.clone()); }
        for (model, n) in &c.models { *out.models.entry(model.clone()).or_default() += n }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_log_tells_the_model_and_the_tokens_of_today() {
        let now = Local::now().to_rfc3339();
        let line = |id: &str, at: &str, model: &str, side: bool| serde_json::json!({"type": "assistant", "timestamp": at, "isSidechain": side,
            "message": {"id": id, "model": model, "usage": {"input_tokens": 10, "output_tokens": 5, "cache_read_input_tokens": 1000, "cache_creation_input_tokens": 100}}}).to_string();
        let file = std::env::temp_dir().join(format!("cowtree-usage-{}.jsonl", std::process::id()));
        let read = |lines: &[String]| {
            std::fs::write(&file, lines.join("\n") + "\n").unwrap();
            let mut c = Count { day: Local::now().date_naive(), ..Count::default() };
            count(&file, &mut c).unwrap();
            (c.model, c.used, c.context)
        };
        let old = line("a", "2020-01-01T00:00:00Z", "claude-opus-5-6", false);
        assert_eq!(read(&[old.clone()]), ("claude-opus-5-6".into(), 0, 0));
        // One answer on two lines counts once; a subagent does not change the model of the session.
        let new = line("b", &now, "claude-sonnet-5-6", false);
        assert_eq!(read(&[old, new.clone(), new, line("c", &now, "claude-haiku-5-5", true)]), ("claude-sonnet-5-6".into(), 230, 1110));
        std::fs::remove_file(&file).unwrap();
    }
}
