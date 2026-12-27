//! Design files (.fig) that lie beside a mock. Only a file of this list is ever read or written.
use crate::hub::{self, Res, refused, rows};
use rusqlite::Connection;
use sha2::{Digest, Sha256};
use serde_json::{Value, json};
use std::{fs, path::{Path, PathBuf}, process::Command};

pub const MAX_DESIGN: usize = 200 << 20;

pub struct Design {
    pub path: PathBuf,
    pub size: u64,
}

pub fn folders(db: &Connection) -> Res<Vec<PathBuf>> {
    let paths = rows(db, "select path from mocks order by id", [], |r| r.get::<_, String>(0))?;
    let mut found: Vec<PathBuf> = paths.iter().filter_map(|p| Path::new(p).parent()?.canonicalize().ok()).collect();
    found.sort();
    found.dedup();
    Ok(found)
}

/// A link that leads out of its folder is not in the list.
pub fn files(folders: &[PathBuf]) -> Vec<Design> {
    let mut found = Vec::new();
    for folder in folders {
        for e in fs::read_dir(folder).into_iter().flatten().flatten() {
            let Ok(path) = e.path().canonicalize() else { continue };
            if path.parent() != Some(folder) || path.extension().is_none_or(|x| x != "fig") { continue }
            let Ok(m) = path.metadata() else { continue };
            if m.is_file() { found.push(Design { path, size: m.len() }) }
        }
    }
    found.sort_by(|a, b| a.path.cmp(&b.path));
    found.dedup_by(|a, b| a.path == b.path);
    found
}

/// What the editor holds from the moment it opens a file, to see a second writer.
pub fn version(data: &[u8]) -> String {
    format!("{:x}", Sha256::digest(data))
}

/// Writes beside the file and renames, so a broken send never cuts the design in half.
pub fn save(folders: &[PathBuf], path: &Path, opened: &str, data: &[u8]) -> Res<String> {
    if !files(folders).iter().any(|d| d.path == path) { return refused("not a design file of a mocks folder") }
    if data.is_empty() || data.len() > MAX_DESIGN { return refused("the file is empty or too big") }
    let changed = || Ok::<_, std::io::Error>(version(&fs::read(path)?) != opened);
    if changed()? { return refused("This file changed on disk. Reload it.") }
    let part = path.with_extension("fig.part");
    let _ = fs::remove_file(&part);
    let mut file = fs::File::options().write(true).create_new(true).open(&part)?;
    std::io::Write::write_all(&mut file, data)?;
    file.sync_all()?;
    fs::set_permissions(&part, path.metadata()?.permissions())?;
    if changed()? {
        fs::remove_file(&part)?;
        return refused("This file changed on disk. Reload it.");
    }
    fs::rename(&part, path)?;
    Ok(version(data))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_listed_fig_is_written() {
        let root = std::env::temp_dir().join(format!("cowtree-design-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(root.join("mocks/deeper")).unwrap();
        fs::create_dir_all(root.join("other")).unwrap();
        let root = root.canonicalize().unwrap();
        let mocks = root.join("mocks");
        for f in ["mocks/a.fig", "mocks/index.html", "mocks/deeper/b.fig", "other/c.fig"] { fs::write(root.join(f), b"old").unwrap() }
        std::os::unix::fs::symlink(root.join("other/c.fig"), mocks.join("out.fig")).unwrap();
        std::os::unix::fs::symlink(root.join("other/c.fig"), mocks.join("a.fig.part")).unwrap();
        let folders = vec![mocks.clone()];
        assert_eq!(files(&folders).iter().map(|d| d.path.clone()).collect::<Vec<_>>(), [mocks.join("a.fig")]);
        for bad in ["mocks/index.html", "mocks/deeper/b.fig", "other/c.fig", "mocks/out.fig", "mocks/../other/c.fig", "mocks/new.fig"] {
            assert!(save(&folders, &root.join(bad), &version(b"old"), b"new").is_err(), "{bad}");
        }
        let a = mocks.join("a.fig");
        assert!(save(&folders, &a, &version(b"old"), b"").is_err());
        let saved = save(&folders, &a, &version(b"old"), b"new").unwrap();
        assert!(save(&folders, &a, &version(b"old"), b"late").is_err());
        assert_eq!(saved, version(b"new"));
        assert_eq!(fs::read(mocks.join("a.fig")).unwrap(), b"new");
        assert_eq!(fs::read(root.join("other/c.fig")).unwrap(), b"old");
        fs::remove_dir_all(root).unwrap();
    }
}

// --- the page: what the person sees and opens ---

/// The files, the mocks beside each, and who changed what.
pub fn list(db: &Connection) -> Res<Value> {
    let mocks = rows(db, "select id, path from mocks order by id", [], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?)))?;
    let found: Vec<Value> = files(&folders(db)?).iter().map(|d| {
        let beside: Vec<i64> = mocks.iter().filter(|(_, p)| Path::new(p).parent().and_then(|p| p.canonicalize().ok()).as_deref() == d.path.parent()).map(|m| m.0).collect();
        json!({"path": d.path.to_string_lossy(), "size": d.size, "mocks": beside})
    }).collect();
    let changes = rows(db, "select actor, target, at from events where action='design changed' order by id desc limit 30", [], |r| {
        Ok(json!({"who": r.get::<_, String>(0)?, "what": r.get::<_, String>(1)?, "at": r.get::<_, f64>(2)?}))
    })?;
    Ok(json!({"installed": bundle().is_some(), "files": found, "changes": changes}))
}

// --- the command, for agents ---

/// Where `cowtree design install` put the editor and the tool.
pub fn bundle() -> Option<PathBuf> {
    let dir = match std::env::var_os("COWTREE_DESIGN") {
        Some(d) => PathBuf::from(d),
        None => std::env::current_exe().ok()?.canonicalize().ok()?.parent()?.parent()?.join("design-bundle"),
    };
    dir.join("editor/index.html").is_file().then_some(dir)
}

fn node() -> Res<()> {
    let said = Command::new("node").arg("--version").output().ok().map(|o| String::from_utf8_lossy(&o.stdout).into_owned()).unwrap_or_default();
    let mut v = said.trim().trim_start_matches('v').split('.').map(|n| n.parse::<u32>().unwrap_or(0));
    if (v.next().unwrap_or(0), v.next().unwrap_or(0)) < (22, 12) { return refused("design commands need Node 22.12 or newer on the PATH") }
    Ok(())
}

fn tool(args: &[String]) -> Res<()> {
    let Some(bundle) = bundle() else { return refused("the design editor is not installed: cowtree design install") };
    node()?;
    let cli = bundle.join("tool/node_modules/@open-pencil/cli/bin/openpencil.js");
    let done = Command::new("node").arg(cli).args(args).env("OPENPENCIL_CLI", "js").status()?;
    if !done.success() { return refused("the design tool failed; its words are above") }
    Ok(())
}

fn pick(folders: &[PathBuf], name: &str) -> Res<PathBuf> {
    let all = files(folders);
    let full = Path::new(name).canonicalize().ok();
    let found: Vec<&Design> = all.iter().filter(|d| Some(&d.path) == full.as_ref() || d.path.file_name().is_some_and(|f| f == name)).collect();
    match found[..] {
        [one] => Ok(one.path.clone()),
        [] => refused(format!("no design file {name}; see: cowtree design ls")),
        _ => refused(format!("{name} is in more than one folder; give the full path")),
    }
}

/// The tool works on a copy, and the copy goes back through `save`, which sees a second writer.
fn change(db: &Connection, path: &Path, what: &str, run: impl FnOnce(&str) -> Res<()>) -> Res<()> {
    let who = hub::me(db, &[])?;
    let before = fs::read(path)?;
    let dir = std::env::temp_dir().join(format!("cowtree-design-{}", hub::token_urlsafe(8)));
    fs::create_dir(&dir)?;
    let copy = dir.join("design.fig");
    let done = fs::write(&copy, &before).map_err(Into::into).and_then(|()| run(&copy.to_string_lossy())).and_then(|()| Ok(fs::read(&copy)?));
    let _ = fs::remove_dir_all(&dir);
    let after = done?;
    if after == before { return refused("nothing changed") }
    save(&folders(db)?, path, &version(&before), &after)?;
    hub::write(db, |db| hub::event(db, &who.name, "design changed", &format!("{}: {what}", path.display())))?;
    println!("saved {}", path.display());
    Ok(())
}

const HELP: &str = "cowtree design ls [project]
cowtree design tree <file> [--page <name>] [--depth <n>]
cowtree design export <file> --node <id> -o out.png
cowtree design edit <file> --say \"what changes\" -c '<js with the figma plugin API>'
cowtree design import <page.html> <new.fig>     a new design from a page, in a mocks folder
cowtree design install [bundle.tar.gz]";

/// The tool cannot add a page to a file, so a page becomes a new design. It never replaces one.
fn import(db: &Connection, folders: &[PathBuf], args: &[String]) -> Res<()> {
    let [page, to] = args else { return refused(HELP) };
    let who = hub::me(db, &[])?;
    let to = std::path::absolute(to)?;
    let folder = to.parent().and_then(|p| p.canonicalize().ok()).filter(|p| folders.contains(p));
    let (Some(folder), Some(name)) = (folder, to.file_name()) else { return refused("the new file goes into a mocks folder") };
    let to = folder.join(name);
    if to.extension().is_none_or(|x| x != "fig") || to.symlink_metadata().is_ok() { return refused("give the name of a new .fig file") }
    tool(&["import".into(), page.clone(), "-o".into(), to.to_string_lossy().into_owned(), "--no-icon-names".into()])?;
    hub::write(db, |db| hub::event(db, &who.name, "design changed", &format!("{}: new from a page", to.display())))
}

fn run(args: &[String]) -> Res<()> {
    let db = hub::connect(false)?;
    let folders = folders(&db)?;
    let what = args.first().map_or("", String::as_str);
    if what == "ls" {
        let project = args.get(1).map_or("", String::as_str);
        for d in files(&folders).iter().filter(|d| d.path.to_string_lossy().contains(project)) {
            println!("{}  {:.1} MB", d.path.display(), d.size as f64 / (1 << 20) as f64);
        }
        return Ok(());
    }
    if what == "import" { return import(&db, &folders, &args[1..]) }
    let Some(name) = args.get(1) else { return refused(HELP) };
    let path = pick(&folders, name)?;
    let file = path.to_string_lossy().into_owned();
    let mut rest = args[2..].to_vec();
    let say = rest.iter().position(|a| a == "--say").filter(|i| i + 1 < rest.len()).map(|i| rest.drain(i..i + 2).nth(1).unwrap_or_default());
    match what {
        "tree" | "export" => tool(&[vec![what.into(), file], rest].concat()),
        "edit" => {
            let Some(say) = say else { return refused("say what changes: --say \"bigger buttons\"") };
            change(&db, &path, &say, |copy| match &rest[..] {
                [flag, code] if flag == "-c" => tool(&["eval".into(), copy.into(), "-c".into(), code.clone(), "-w".into()]),
                _ => refused(HELP),
            })
        }
        _ => refused(HELP),
    }
}

pub fn main(args: Vec<String>) -> i32 {
    match run(&args) {
        Ok(()) => 0,
        Err(e) => {
            eprintln!("cowtree design: {e}");
            1
        }
    }
}
