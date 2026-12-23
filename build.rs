//! Lists the files of ui/dist when COWTREE_UI=1 builds the new page; else the list is empty and lib/web.html is served.
use std::{env, fs, path::Path};

fn main() {
    println!("cargo:rerun-if-changed=ui/dist");
    println!("cargo:rerun-if-env-changed=COWTREE_UI");
    let dist = Path::new(&env::var("CARGO_MANIFEST_DIR").unwrap()).join("ui/dist");
    let mut found = Vec::new();
    if env::var("COWTREE_UI").is_ok_and(|v| v == "1") && dist.join("index.html").is_file() {
        walk(&dist, &mut found);
    }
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
