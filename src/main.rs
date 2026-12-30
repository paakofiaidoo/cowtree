mod backup;
mod board;
mod care;
mod chat;
mod dedupe;
mod design;
mod files;
mod hub;
mod keep;
mod locks;
mod mcp;
mod mocks;
mod owned;
mod phone;
mod pulls;
mod rooms;
mod runs;
mod suite;
mod term;
mod usage;
mod wake;
mod web;

fn main() {
    let args: Vec<String> = std::env::args_os().skip(1).map(|a| a.to_string_lossy().into_owned()).collect();
    let rest = args.get(1..).unwrap_or_default().to_vec();
    let code = match args.first().map(String::as_str) {
        Some("chat") => chat::main(rest),
        Some("term") => term::main(rest),
        Some("mcp") => mcp::main(rest),
        Some("mcp-file") => mcp::register(rest),
        Some("dedupe") => dedupe::main(rest),
        Some("owned") => owned::main(rest),
        Some("serve") => web::serve(),
        Some("design") => design::main(rest),
        _ => {
            eprintln!("cowtree-core: called by bin/cowtree");
            2
        }
    };
    std::process::exit(code);
}
