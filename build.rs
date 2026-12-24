//! Puts the files of ui/dist into the program. Without them, or with COWTREE_UI=0, the list is empty and lib/web.html is served.
//! COWTREE_UI=1 stops the build when they are missing.
use std::{env, fs, path::Path};

fn main() {
    println!("cargo:rerun-if-changed=ui/dist");
    println!("cargo:rerun-if-env-changed=COWTREE_UI");
    let dist = Path::new(&env::var("CARGO_MANIFEST_DIR").unwrap()).join("ui/dist");
    let mut found = Vec::new();
    let ui = env::var("COWTREE_UI").unwrap_or_default();
    if ui != "0" && dist.join("index.html").is_file() {
        walk(&dist, &mut found);
    }
    assert!(ui != "1" || !found.is_empty(), "ui/dist is missing: cd ui && npm ci && npm run build");
    found.sort();
    let list: String = found.iter().map(|f| format!("({:?}, include_bytes!({f:?})),", f.strip_prefix(dist.to_str().unwrap()).unwrap())).collect();
    fs::write(Path::new(&env::var("OUT_DIR").unwrap()).join("ui.rs"), format!("static UI: &[(&str, &[u8])] = &[{list}];")).unwrap();
}

fn walk(dir: &Path, found: &mut Vec<String>) {
    for e in fs::read_dir(dir).unwrap().flatten() {
        let p = e.path();
        if p.is_dir() {
            walk(&p, found);
        } else if !e.file_name().to_string_lossy().starts_with('.') {
            found.push(p.to_str().unwrap().to_string());
        }
    }
}
