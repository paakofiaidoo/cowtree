//! Papers backup: the page program copies chosen folders into a checkout of a private repository, commits and pushes.
//! A file that looks like it holds a secret is left out and named.
use crate::hub::{Res, event, looks_secret, now, option, pattern, refused, set_option};
use rusqlite::Connection;
use serde_json::{Value, json};
use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

const BIG: u64 = 5_000_000;
const EVERY: f64 = 3600.0;

/// `only` is the end of the names to save, as "md"; empty saves every file.
pub fn set(db: &Connection, by: &str, repo: &str, folders: &[String], only: &str) -> Res<String> {
    let repo = Path::new(repo).canonicalize().map_err(|_| crate::hub::Error::Refused(format!("no folder {repo}")))?;
    if !repo.join(".git").exists() || folders.is_empty() {
        return refused("give the checkout of the private repository, then the folders to save");
    }
    let mut all = vec![];
    for f in folders {
        let f = Path::new(f).canonicalize().map_err(|_| crate::hub::Error::Refused(format!("no folder {f}")))?;
        if !f.is_dir() || repo.starts_with(&f) || f.starts_with(&repo) {
            return refused(format!("{} is not a folder outside the backup checkout", f.display()));
        }
        all.push(f.display().to_string());
    }
    set_option(db, "backup_repo", &repo.display().to_string())?;
    set_option(db, "backup_folders", &all.join("\n"))?;
    set_option(db, "backup_only", only.trim_start_matches(['*', '.']))?;
    set_option(db, "backup_at", "")?;
    event(db, by, "papers backup", "set")?;
    Ok(format!("saved every hour: {} folders", all.len()))
}

pub fn off(db: &Connection, by: &str) -> Res<String> {
    set_option(db, "backup_repo", "")?;
    event(db, by, "papers backup", "off")?;
    Ok("papers backup is off".into())
}

/// What the last run did; None when the backup is not set.
pub fn last(db: &Connection) -> Res<Option<Value>> {
    if option(db, "backup_repo")?.is_empty() {
        return Ok(None);
    }
    Ok(Some(serde_json::from_str(&option(db, "backup_last")?).unwrap_or_else(|_| json!({}))))
}

/// One run when it is due.
pub fn step(db: &Connection) -> Res<()> {
    let at: f64 = option(db, "backup_at")?.parse().unwrap_or(0.0);
    if now() - at >= EVERY && !option(db, "backup_repo")?.is_empty() {
        run(db)?;
    }
    Ok(())
}

pub fn run(db: &Connection) -> Res<String> {
    let repo = PathBuf::from(option(db, "backup_repo")?);
    if repo.as_os_str().is_empty() {
        return refused("the papers backup is not set");
    }
    set_option(db, "backup_at", &now().to_string())?;
    let folders = option(db, "backup_folders")?;
    let only = option(db, "backup_only")?;
    let (mut files, mut left) = (0, vec![]);
    let done = copy_all(&repo, folders.lines(), &only, &mut files, &mut left).and_then(|()| push(&repo));
    let line = match &done {
        Ok(()) => format!("saved {files} files, {} left out", left.len()),
        Err(e) => format!("failed: {e}"),
    };
    let shown: Vec<&String> = left.iter().take(20).collect();
    set_option(db, "backup_last", &json!({"at": now(), "files": files, "left": shown, "error": done.err()}).to_string())?;
    Ok(line)
}

fn copy_all<'a>(repo: &Path, folders: impl Iterator<Item = &'a str>, only: &str, files: &mut usize, left: &mut Vec<String>) -> Result<(), String> {
    let mut names = BTreeSet::new();
    for folder in folders {
        let from = Path::new(folder);
        let mut name = from.file_name().map_or("folder".into(), |n| n.to_string_lossy().into_owned());
        while !names.insert(name.clone()) {
            name.push('_');
        }
        // A folder that cannot be read keeps its last copy.
        if !from.is_dir() {
            return Err(format!("no folder {folder}"));
        }
        let to = repo.join(&name);
        if to.exists() {
            fs::remove_dir_all(&to).map_err(|e| e.to_string())?;
        }
        copy(from, &to, only, files, left).map_err(|e| format!("{folder}: {e}"))?;
    }
    Ok(())
}

/// Made by tools, not written by a person.
const MADE: [&str; 9] = ["vendor", "build", "dist", "Pods", ".dart_tool", ".venv", "venv", ".next", ".gradle"];

fn copy(from: &Path, to: &Path, only: &str, files: &mut usize, left: &mut Vec<String>) -> std::io::Result<()> {
    let secret_name = pattern(r"(?i)passw|secret|credential|^\.env|\.(pem|key|p12|jks|keystore)$|^id_(rsa|ed25519)");
    let secret_line = pattern(r#"(?i)(passw(or)?d|api[_-]?key|secret|token)["']?\s*[:=]\s*["']?[^\s"'<$*{]{8,}"#);
    for entry in fs::read_dir(from)? {
        let entry = entry?;
        let (path, name, kind) = (entry.path(), entry.file_name().to_string_lossy().into_owned(), entry.file_type()?);
        if matches!(name.as_str(), ".git" | "node_modules" | "target" | ".DS_Store") || kind.is_symlink() {
            continue;
        }
        if !only.is_empty() {
            // a linked worktree is a second copy of its repository
            if kind.is_dir() && (MADE.contains(&name.as_str()) || path.join(".git").is_file()) { continue }
            if kind.is_file() && path.extension().is_none_or(|e| !e.eq_ignore_ascii_case(only)) { continue }
        }
        if secret_name.is_match(&name) {
            left.push(path.display().to_string());
        } else if kind.is_dir() {
            copy(&path, &to.join(&name), only, files, left)?;
        } else if kind.is_file() {
            let big = entry.metadata()?.len() > BIG;
            let text = if big { String::new() } else { String::from_utf8_lossy(&fs::read(&path)?).into_owned() };
            if big || looks_secret(&text) || secret_line.is_match(&text) {
                left.push(path.display().to_string());
                continue;
            }
            fs::create_dir_all(to)?;
            fs::copy(&path, to.join(&name))?;
            *files += 1;
        }
    }
    Ok(())
}

fn out(repo: &Path, program: &str, args: &[&str]) -> Result<String, String> {
    let done = Command::new(program).args(args).current_dir(repo).env("GIT_TERMINAL_PROMPT", "0").output().map_err(|e| format!("{program}: {e}"))?;
    if done.status.success() {
        return Ok(String::from_utf8_lossy(&done.stdout).trim().to_string());
    }
    Err(format!("{program} {}: {}", args.first().unwrap_or(&""), String::from_utf8_lossy(&done.stderr).lines().last().unwrap_or("")))
}

fn push(repo: &Path) -> Result<(), String> {
    let url = out(repo, "git", &["remote", "get-url", "origin"])?;
    // Papers go only to a repository that GitHub itself calls private.
    if url.contains("github.com") && out(repo, "gh", &["repo", "view", &url, "--json", "visibility", "-q", ".visibility"])? != "PRIVATE" {
        return Err("the repository is not private; nothing was sent".into());
    }
    out(repo, "git", &["add", "-A"])?;
    if !out(repo, "git", &["status", "--porcelain"])?.is_empty() {
        out(repo, "git", &["commit", "-qm", "Papers backup"])?;
    }
    out(repo, "git", &["push", "-q", "origin", "HEAD"]).map(|_| ())
}
