//! Print "<shown> <owned>" bytes for a worktree, or for some of its paths.
//! shown: what du and Finder add up. owned: what deleting the worktree would free. Clones share their blocks, so the two differ.
use std::fs;
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};

#[cfg(target_os = "macos")]
fn private(path: &Path) -> Option<u64> {
    use std::os::unix::ffi::OsStrExt;
    const ATTR_CMNEXT_PRIVATESIZE: u32 = 0x8;
    const FSOPT_NOFOLLOW: u32 = 0x1;
    const FSOPT_ATTR_CMN_EXTENDED: u32 = 0x20;
    let c = std::ffi::CString::new(path.as_os_str().as_bytes()).ok()?;
    // SAFETY: attrlist is plain numbers, so all zero is a valid value.
    let mut attrs: libc::attrlist = unsafe { std::mem::zeroed() };
    attrs.bitmapcount = 5;
    attrs.forkattr = ATTR_CMNEXT_PRIVATESIZE;
    let mut buf = [0u8; 12]; // u32 length, u64 size
    // SAFETY: c is NUL terminated; the call writes at most buf.len() bytes into buf.
    let failed = unsafe {
        libc::getattrlist(
            c.as_ptr(),
            (&raw mut attrs).cast(),
            buf.as_mut_ptr().cast(),
            buf.len(),
            (FSOPT_NOFOLLOW | FSOPT_ATTR_CMN_EXTENDED) as _,
        )
    };
    if failed != 0 {
        return None;
    }
    Some(u64::from_ne_bytes(buf[4..].try_into().ok()?))
}

#[cfg(not(target_os = "macos"))]
fn private(_path: &Path) -> Option<u64> {
    None
}

struct Sum {
    wt: PathBuf,
    base: PathBuf,
    shown: u64,
    own: u64,
    files: u64,
    /// A list must answer fast: COWTREE_OWNED_SECONDS stops the count, and the answer is "? ?".
    end: Option<std::time::Instant>,
    late: bool,
}

impl Sum {
    fn add(&mut self, path: &Path) {
        let Ok(st) = fs::symlink_metadata(path) else { return };
        if !st.is_file() {
            return;
        }
        self.files += 1;
        if self.files.is_multiple_of(256) && self.end.is_some_and(|e| std::time::Instant::now() > e) {
            self.late = true;
        }
        self.shown += st.blocks() * 512;
        self.own += private(path).unwrap_or_else(|| {
            let twin = self.base.join(path.strip_prefix(&self.wt).unwrap_or(path));
            match fs::symlink_metadata(twin) {
                Ok(b) if b.len() == st.len() && (b.mtime(), b.mtime_nsec()) == (st.mtime(), st.mtime_nsec()) => 0,
                _ => st.blocks() * 512,
            }
        });
    }

    fn walk(&mut self, dir: &Path) {
        let Ok(entries) = fs::read_dir(dir) else { return };
        for entry in entries.flatten() {
            if self.late { return }
            let path = entry.path();
            match entry.file_type() {
                Ok(t) if t.is_dir() => {
                    if entry.file_name() != ".git" {
                        self.walk(&path);
                    }
                }
                _ => self.add(&path),
            }
        }
    }
}

pub fn main(args: Vec<String>) -> i32 {
    let [wt, base, rels @ ..] = args.as_slice() else {
        eprintln!("usage: owned <worktree> <base> [<relpath>...]");
        return 2;
    };
    let limit = std::env::var("COWTREE_OWNED_SECONDS").ok().and_then(|s| s.parse::<f64>().ok()).filter(|s| *s > 0.0);
    let end = limit.map(|s| std::time::Instant::now() + std::time::Duration::from_secs_f64(s));
    let mut sum = Sum { wt: wt.into(), base: base.into(), shown: 0, own: 0, files: 0, end, late: false };
    let roots: Vec<PathBuf> = if rels.is_empty() { vec![wt.into()] } else { rels.iter().map(|r| Path::new(wt).join(r)).collect() };
    for root in roots {
        if root.is_dir() && !root.is_symlink() {
            sum.walk(&root);
        } else {
            sum.add(&root);
        }
    }
    if sum.late {
        println!("? ?");
        return 0;
    }
    println!("{} {}", sum.shown, sum.own);
    0
}
