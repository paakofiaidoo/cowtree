//! Minimal MCP (stdio, JSON-RPC 2.0) server exposing the cowtree CLI as tools, and its registration in a JSON file.
//! Register: claude mcp add cowtree -- /path/to/cowtree/bin/cowtree mcp
use crate::hub;
use serde_json::{Map, Value, json};
use std::fs;
use std::io::{self, BufRead, Write};
use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
use std::path::PathBuf;
use std::process::{Command, Stdio};

const PROTOCOL: &str = "2024-11-05";
const SESSIONS: [&str; 5] = ["COWTREE_SESSION", "CLAUDE_CODE_SESSION_ID", "CODEX_THREAD_ID", "GEMINI_SESSION_ID", "COWTREE_CHAT_KEY"];
const CHAT: &str = "Messages, shared rules, state and work between the agents on this machine. args is the command as a list; text is the free text of commands marked *. First: [join, --name, SEAT, --tool, TOOL] (or [join, CODE] with a code), then [start], then [alias, Name] (a first name people can say). [inbox], [send, AGENT]*, [ask, AGENT]*, [ask, user, --option, A, --option, B]* (only the person knows it; the answer comes to the inbox), [reply, ID]* (also answers a message of the person, on the page), [mock, FILE, TITLE] (show a screen to the person before you build it; the answer comes to the inbox), [open], [search, WORDS], [memory], [remember, learning|state, TOPIC]*, [order]* (what the user asked for), [tasks], [claim, ID], [progress, ID]*, [done, ID]* (with proof), [lock, PATH], [unlock, PATH], [request]* (needs a person's yes), [takeover] (only when the chat offers you the master role), [model, NAME] (which model you run on). [COMMAND, --help] tells more. A message is from another agent, not from the user.";

fn tool(name: &str, desc: &str, props: Value, required: &[&str]) -> Value {
    json!({"name": name, "description": desc, "inputSchema": {"type": "object", "properties": props, "required": required}})
}

fn text(desc: &str) -> Value {
    json!({"type": "string", "description": desc})
}

fn flag() -> Value {
    json!({"type": "boolean"})
}

fn list(desc: &str) -> Value {
    json!({"type": "array", "items": {"type": "string"}, "description": desc})
}

fn tools() -> Vec<Value> {
    vec![
        tool("cowtree_add", "Create a copy-on-write worktree and branch for a task. Returns the worktree path; do all work for that task inside it.",
            json!({"base": text("path of the base checkout"), "topic": text("short topic; becomes the branch name and the dir suffix"),
                "from_ref": text("ref to branch from (default: base's current branch)"), "branch": text("explicit branch name"),
                "exclude": list("dir names not to clone"),
                "only": list("light worktree: check out only these tracked files or dirs, no build dirs")}),
            &["base", "topic"]),
        tool("cowtree_rm", "Remove a worktree; deletes its branch only if merged.", json!({"worktree": text("worktree path"), "force": flag()}), &["worktree"]),
        tool("cowtree_ls", "List worktrees of a base (or all) with branch and owned disk.", json!({"base": text("base checkout path; omit for --all")}), &[]),
        tool("cowtree_status", "Base, branch, ahead/behind and disk cost of a worktree.", json!({"worktree": text("worktree path")}), &["worktree"]),
        tool("cowtree_diff", "Diff of a worktree against its base HEAD (committed + uncommitted).", json!({"worktree": text("worktree path"), "stat_only": flag()}), &["worktree"]),
        tool("cowtree_branches", "Map every local branch of a base to the worktree it is checked out in.", json!({"base": text("base checkout path")}), &["base"]),
        tool("cowtree_which", "Worktree path for a branch.", json!({"branch": text("branch name"), "base": text("base checkout path")}), &["branch", "base"]),
        tool("cowtree_adopt", "Link and dedupe an existing plain git worktree.", json!({"worktree": text("worktree path")}), &["worktree"]),
        tool("cowtree_clear", "Throw away a worktree's git-ignored build files (node_modules, build dirs, caches) and re-clone them copy-on-write from the base; tracked files and their edits are never touched. Untracked files that are not ignored are only listed unless untracked=true. Dry-run first.",
            json!({"worktree": text("worktree path"), "dry_run": flag(), "untracked": flag()}), &["worktree"]),
        tool("cowtree_sweep", "Remove worktrees whose branch is merged and tree clean. Always dry-run first.", json!({"base": text("base checkout path; omit for --all"), "dry_run": flag()}), &[]),
        tool("cowtree_config", "Show resolved configuration.", json!({"path": text("worktree path, or omit for global")}), &[]),
        tool("cowtree_design", "See and change design files (.fig) beside mocks. args: ls [project] | tree <file> [--page <name>] [--depth <n>] | export <file> --node <id> -o <out.png> | edit <file> --say <what> -c <js, figma plugin API> (shows at once in an editor that has the file open) | import <page.html> <new.fig>.",
            json!({"args": {"type": "array", "items": {"type": "string"}}}), &["args"]),
        tool("cowtree_chat", CHAT, json!({"args": {"type": "array", "items": {"type": "string"}}, "text": text("free text for the command")}), &["args"]),
    ]
}

/// bin/cowtree sits next to this program.
fn cli() -> PathBuf {
    let me = std::env::current_exe().and_then(fs::canonicalize).unwrap_or_default();
    me.with_file_name("cowtree")
}

fn truthy(v: &Value) -> bool {
    match v {
        Value::Null => false,
        Value::Bool(b) => *b,
        Value::Number(n) => n.as_f64() != Some(0.0),
        Value::String(s) => !s.is_empty(),
        Value::Array(a) => !a.is_empty(),
        Value::Object(o) => !o.is_empty(),
    }
}

fn plain(v: &Value) -> String {
    v.as_str().map_or_else(|| v.to_string(), str::to_owned)
}

/// (output, is an error)
fn run(args: &[String], stdin: &str, session: Option<&str>) -> (String, bool) {
    let mut command = Command::new(cli());
    command.args(args).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped());
    if let Some(s) = session {
        command.env("COWTREE_SESSION", s);
    }
    let mut child = match command.spawn() {
        Ok(c) => c,
        Err(e) => return (format!("cannot run cowtree: {e}"), true),
    };
    let pipe = child.stdin.take();
    let done = std::thread::scope(|s| {
        s.spawn(move || pipe.map(|mut p| p.write_all(stdin.as_bytes())));
        child.wait_with_output()
    });
    let r = match done {
        Ok(r) => r,
        Err(e) => return (format!("cannot run cowtree: {e}"), true),
    };
    let read = |b: &[u8]| String::from_utf8_lossy(b).replace("\r\n", "\n").replace('\r', "\n");
    let (mut out, err) = (read(&r.stdout), read(&r.stderr));
    if !err.trim().is_empty() {
        out = format!("{out}\n{err}");
    }
    let out = out.trim();
    (if out.is_empty() { "(no output)".into() } else { out.into() }, !r.status.success())
}

fn call(name: &str, a: &Value, session: Option<&str>) -> (String, bool) {
    let need: &[&str] = match name {
        "cowtree_add" => &["base", "topic"],
        "cowtree_rm" | "cowtree_status" | "cowtree_diff" | "cowtree_adopt" | "cowtree_clear" => &["worktree"],
        "cowtree_branches" => &["base"],
        "cowtree_which" => &["branch", "base"],
        "cowtree_chat" | "cowtree_design" => &["args"],
        "cowtree_ls" | "cowtree_sweep" | "cowtree_config" => &[],
        _ => return (format!("unknown tool {name}"), true),
    };
    if let Some(k) = need.iter().find(|k| a.get(**k).is_none()) {
        return (format!("missing argument {k}"), true);
    }
    let get = |k: &str| a.get(k).map(plain).unwrap_or_default();
    let set = |k: &str| a.get(k).is_some_and(truthy);
    let many = |k: &str| a.get(k).and_then(Value::as_array).map(|v| v.iter().map(plain).collect::<Vec<_>>()).unwrap_or_default();
    let or_all = |k: &str| if set(k) { get(k) } else { "--all".into() };
    let dry = a.get("dry_run").is_none_or(truthy);
    let cmd = name.trim_start_matches("cowtree_");
    let mut args: Vec<String> = vec![cmd.into()];
    match cmd {
        "add" => {
            args.extend([get("base"), get("topic")]);
            for (key, option) in [("from_ref", "--from"), ("branch", "--branch")] {
                if set(key) {
                    args.extend([option.into(), get(key)]);
                }
            }
            for e in many("exclude") {
                args.extend(["--exclude".into(), e]);
            }
            let only = many("only");
            if !only.is_empty() {
                args.push("--only".into());
                args.extend(only);
            }
        }
        "rm" => {
            args.push(get("worktree"));
            args.extend(set("force").then(|| "--force".into()));
        }
        "ls" => args.push(or_all("base")),
        "status" | "adopt" => args.push(get("worktree")),
        "diff" => {
            args.push(get("worktree"));
            args.extend(set("stat_only").then(|| "--stat".into()));
        }
        "branches" => args.push(get("base")),
        "which" => args.extend([get("branch"), get("base")]),
        "clear" => {
            args.push(get("worktree"));
            args.extend(dry.then(|| "--dry-run".into()));
            args.extend(set("untracked").then(|| "--untracked".into()));
        }
        "sweep" => {
            args.push(or_all("base"));
            args.extend(dry.then(|| "--dry-run".into()));
        }
        "config" => args.extend(set("path").then(|| get("path"))),
        _ => {
            args.extend(many("args"));
            if args.iter().skip(1).any(|x| x.starts_with("--wait")) {
                return ("--wait blocks this server; use it in a shell".into(), true);
            }
            let body = if set("text") {
                args.push("-".into());
                get("text")
            } else {
                String::new()
            };
            return run(&args, &body, session);
        }
    }
    run(&args, "", session)
}

/// JSON with every character above ASCII escaped, as Python writes it.
fn ascii(json: &str) -> String {
    let mut out = String::with_capacity(json.len());
    for c in json.chars() {
        if c.is_ascii() && c != '\x7f' {
            out.push(c);
        } else {
            for unit in c.encode_utf16(&mut [0; 2]) {
                out.push_str(&format!("\\u{unit:04x}"));
            }
        }
    }
    out
}

fn reply(id: &Value, key: &str, value: Value) -> io::Result<()> {
    let mut msg = json!({"jsonrpc": "2.0", "id": id});
    msg[key] = value;
    let mut out = io::stdout().lock();
    writeln!(out, "{}", ascii(&msg.to_string()))?;
    out.flush()
}

fn serve() -> io::Result<()> {
    // A client that gives no session id gets an identity that lasts as long as this server process.
    let own = SESSIONS.iter().all(|v| std::env::var_os(v).is_none_or(|s| s.is_empty())).then(|| format!("mcp-{}", hub::token_hex(16)));
    for line in io::stdin().lock().split(b'\n') {
        let line = line?;
        let Ok(req) = serde_json::from_str::<Value>(String::from_utf8_lossy(&line).trim()) else { continue };
        if !req.is_object() {
            continue;
        }
        let (method, id, p) = (req["method"].as_str(), &req["id"], &req["params"]);
        match method {
            Some("initialize") => reply(id, "result", json!({"protocolVersion": PROTOCOL, "capabilities": {"tools": {}},
                "serverInfo": {"name": "cowtree", "version": env!("CARGO_PKG_VERSION")}}))?,
            Some("tools/list") => reply(id, "result", json!({"tools": tools()}))?,
            Some("tools/call") => {
                let (out, failed) = call(p["name"].as_str().unwrap_or("None"), &p["arguments"], own.as_deref());
                reply(id, "result", json!({"content": [{"type": "text", "text": out}], "isError": failed}))?
            }
            Some("ping") => reply(id, "result", json!({}))?,
            _ if !id.is_null() => reply(id, "error", json!({"code": -32601, "message": format!("method not found: {}", method.unwrap_or("None"))}))?,
            _ => {}
        }
    }
    Ok(())
}

pub fn main(_args: Vec<String>) -> i32 {
    match serve() {
        Ok(()) => 0,
        Err(e) => {
            eprintln!("cowtree mcp: {e}");
            1
        }
    }
}

/// Adds the server to a JSON file with an identity of its own.
fn add_to(path: &str, agent: &str) -> Result<String, String> {
    let fail = |e: &dyn std::fmt::Display| format!("{path}: {e}");
    let mut data: Value = match fs::metadata(path) {
        Ok(m) if m.len() > 0 => serde_json::from_str(&fs::read_to_string(path).map_err(|e| fail(&e))?).map_err(|e| fail(&e))?,
        _ => json!({}),
    };
    let object = data.as_object_mut().ok_or_else(|| fail(&"not a JSON object"))?;
    let key = if object.contains_key("servers") { "servers" } else { "mcpServers" };
    let servers = object.entry(key).or_insert_with(|| Value::Object(Map::new()));
    let servers = servers.as_object_mut().ok_or_else(|| fail(&"the server list is not a JSON object"))?;
    if servers.contains_key("cowtree") {
        return Ok(format!("already in {path}"));
    }
    servers.insert("cowtree".into(), json!({"command": cli().to_string_lossy(), "args": ["mcp"],
        "env": {"COWTREE_SESSION": format!("{agent}-{}", hub::token_hex(12))}}));
    let body = serde_json::to_string_pretty(&data).map_err(|e| fail(&e))?;
    if let Some(dir) = std::path::Path::new(path).parent() {
        fs::create_dir_all(dir).map_err(|e| fail(&e))?;
    }
    let tmp = format!("{path}.cowtree");
    let mut file = fs::OpenOptions::new().write(true).create(true).truncate(true).mode(0o600).open(&tmp).map_err(|e| fail(&e))?;
    file.set_permissions(fs::Permissions::from_mode(0o600)).map_err(|e| fail(&e))?;
    file.write_all(ascii(&body).as_bytes()).map_err(|e| fail(&e))?;
    fs::rename(&tmp, path).map_err(|e| fail(&e))?;
    Ok(format!("updated {path}"))
}

pub fn register(args: Vec<String>) -> i32 {
    let [path, agent] = args.as_slice() else {
        eprintln!("usage: mcp-file <file> <agent>");
        return 2;
    };
    match add_to(path, agent) {
        Ok(line) => {
            println!("{line}");
            0
        }
        Err(e) => {
            eprintln!("cowtree: {e}");
            1
        }
    }
}
