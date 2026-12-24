//! Replace files in a worktree that are byte-identical to the base checkout with copy-on-write clones.
//! Tracked files: same blob + mode in both indexes and unmodified on both sides.
//! Ignored files (build dirs, node_modules): same size, then same content.
use std::collections::{HashMap, HashSet};
use std::ffi::{CString, OsStr, OsString};
use std::fs;
use std::io::{self, Read};
use std::os::unix::ffi::{OsStrExt, OsStringExt};
use std::os::unix::fs::{MetadataExt, PermissionsExt};
use std::path::{Path, PathBuf};
use std::process::Command;

type Out<T> = Result<T, String>;

fn git(cwd: &Path, args: &[&str]) -> Out<Vec<u8>> {
    let r = Command::new("git").arg("-C").arg(cwd).args(args).output().map_err(|e| format!("git: {e}"))?;
    if !r.status.success() {
        return Err(format!("git {} failed in {}: {}", args.join(" "), cwd.display(), String::from_utf8_lossy(&r.stderr).trim()));
    }
    Ok(r.stdout)
}

fn zlist(cwd: &Path, args: &[&str]) -> Out<HashSet<OsString>> {
    Ok(git(cwd, args)?.split(|&b| b == 0).filter(|p| !p.is_empty()).map(|p| OsString::from_vec(p.to_vec())).collect())
}

/// path -> (mode, blob)
type Index = HashMap<OsString, (Vec<u8>, Vec<u8>)>;

fn index(cwd: &Path) -> Out<Index> {
    let mut out = HashMap::new();
    for line in git(cwd, &["ls-files", "-s", "-z"])?.split(|&b| b == 0) {
        let Some(tab) = line.iter().position(|&b| b == b'\t') else { continue };
        let mut meta = line[..tab].split(|&b| b == b' ');
        if let (Some(mode), Some(blob)) = (meta.next(), meta.next()) {
            out.insert(OsString::from_vec(line[tab + 1..].to_vec()), (mode.to_vec(), blob.to_vec()));
        }
    }
    Ok(out)
}

fn cstr(p: &Path) -> io::Result<CString> {
    CString::new(p.as_os_str().as_bytes()).map_err(io::Error::other)
}

#[cfg(target_os = "macos")]
fn reflink(src: &Path, tmp: &Path) -> io::Result<()> {
    let (s, t) = (cstr(src)?, cstr(tmp)?);
    // SAFETY: both are NUL terminated strings that live through the call.
    if unsafe { libc::clonefile(s.as_ptr(), t.as_ptr(), 0) } != 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(())
}

#[cfg(not(target_os = "macos"))]
fn reflink(src: &Path, tmp: &Path) -> io::Result<()> {
    use std::os::fd::AsRawFd;
    const FICLONE: u32 = 0x40049409; // ioctl that shares extents on btrfs/XFS/bcachefs
    let (s, t) = (fs::File::open(src)?, fs::File::create(tmp)?);
    // SAFETY: two open file descriptors.
    if unsafe { libc::ioctl(t.as_raw_fd(), FICLONE as _, s.as_raw_fd()) } != 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(())
}

fn clone(src: &Path, dst: &Path) -> io::Result<()> {
    let mut name = dst.as_os_str().to_owned();
    name.push(".cowtree-tmp");
    let tmp = PathBuf::from(name);
    if let Err(e) = reflink(src, &tmp) {
        let _ = fs::remove_file(&tmp);
        return Err(e);
    }
    let (st, ss) = (fs::symlink_metadata(dst)?, fs::symlink_metadata(src)?);
    fs::set_permissions(&tmp, fs::Permissions::from_mode(st.mode() & 0o7777))?;
    // not File::set_times: the file may be read-only by now
    let times = [
        libc::timespec { tv_sec: ss.atime() as _, tv_nsec: ss.atime_nsec() as _ },
        libc::timespec { tv_sec: ss.mtime() as _, tv_nsec: ss.mtime_nsec() as _ },
    ];
    let t = cstr(&tmp)?;
    // SAFETY: t is NUL terminated and times has the two entries the call reads.
    if unsafe { libc::utimensat(libc::AT_FDCWD, t.as_ptr(), times.as_ptr(), 0) } != 0 {
        return Err(io::Error::last_os_error());
    }
    fs::rename(&tmp, dst)
}

fn same_content(a: &Path, b: &Path) -> bool {
    fn fill(f: &mut fs::File, buf: &mut [u8]) -> io::Result<usize> {
        let mut n = 0;
        while n < buf.len() {
            match f.read(&mut buf[n..])? {
                0 => break,
                k => n += k,
            }
        }
        Ok(n)
    }
    let (Ok(mut a), Ok(mut b)) = (fs::File::open(a), fs::File::open(b)) else { return false };
    let (mut x, mut y) = (vec![0; 1 << 20], vec![0; 1 << 20]);
    loop {
        match (fill(&mut a, &mut x), fill(&mut b, &mut y)) {
            (Ok(0), Ok(0)) => return true,
            (Ok(n), Ok(m)) if x[..n] == y[..m] => {}
            _ => return false,
        }
    }
}

struct Run {
    wt: PathBuf,
    base: PathBuf,
    dry: bool,
    files: u64,
    bytes: u64,
}

impl Run {
    fn take(&mut self, rel: &OsStr) -> Out<()> {
        let (src, dst) = (self.base.join(rel), self.wt.join(rel));
        let (Ok(s), Ok(d)) = (fs::symlink_metadata(&src), fs::symlink_metadata(&dst)) else { return Ok(()) };
        if !s.is_file() || !d.is_file() || s.len() != d.len() {
            return Ok(());
        }
        self.bytes += d.blocks() * 512;
        self.files += 1;
        if !self.dry {
            clone(&src, &dst).map_err(|e| format!("{e}: {}", src.display()))?;
        }
        Ok(())
    }

    fn all(&mut self) -> Out<String> {
        let (wt, base) = (self.wt.clone(), self.base.clone());
        let (wt_idx, base_idx) = (index(&wt)?, index(&base)?);
        let changed = ["diff", "--name-only", "-z"];
        let mut dirty = zlist(&wt, &changed)?;
        dirty.extend(zlist(&base, &changed)?);
        for (rel, entry) in &wt_idx {
            if dirty.contains(rel) || base_idx.get(rel) != Some(entry) || entry.0 == b"120000" {
                continue;
            }
            self.take(rel)?;
        }
        let tracked = self.files;
        for rel in zlist(&wt, &["ls-files", "--others", "--ignored", "--exclude-standard", "-z"])? {
            let (src, dst) = (base.join(&rel), wt.join(&rel));
            let (Ok(s), Ok(d)) = (fs::metadata(&src), fs::metadata(&dst)) else { continue };
            if s.len() != d.len() || src.is_symlink() || dst.is_symlink() || !same_content(&src, &dst) {
                continue;
            }
            self.take(&rel)?;
        }
        if !self.dry {
            // exits 1 when the tree has edits
            let _ = Command::new("git").arg("-C").arg(&wt).args(["update-index", "-q", "--refresh"]).output();
        }
        let verb = if self.dry { "would clone" } else { "cloned" };
        Ok(format!(
            "{verb} {} files ({tracked} tracked, {} ignored), {:.1}MB previously owned",
            self.files,
            self.files - tracked,
            self.bytes as f64 / 1048576.0
        ))
    }
}

pub fn main(args: Vec<String>) -> i32 {
    let [wt, base, ..] = args.as_slice() else {
        eprintln!("usage: dedupe <worktree> <base> [--dry-run]");
        return 2;
    };
    let real = |p: &str| fs::canonicalize(p).unwrap_or_else(|_| PathBuf::from(p));
    let mut run = Run { wt: real(wt), base: real(base), dry: args.iter().any(|a| a == "--dry-run"), files: 0, bytes: 0 };
    match run.all() {
        Ok(line) => {
            println!("{line}");
            0
        }
        Err(e) => {
            eprintln!("cowtree dedupe: {e}");
            1
        }
    }
}
