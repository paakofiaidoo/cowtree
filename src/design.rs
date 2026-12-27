//! Design files (.fig) that lie beside a mock. Only a file of this list is ever read or written.
use crate::hub::{Res, refused, rows};
use rusqlite::Connection;
use sha2::{Digest, Sha256};
use std::{fs, path::{Path, PathBuf}};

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
