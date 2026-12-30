//! Design files (.fig) that lie beside a mock. Only a file of this list is ever read or written.
use crate::hub::{self, Res, one, refused, rows};
use rusqlite::Connection;
use sha2::{Digest, Sha256};
use serde_json::{Value, json};
use std::{fs, path::{Path, PathBuf}, process::Command, time::Duration};

pub const MAX_DESIGN: usize = 200 << 20;

pub struct Design {
    pub path: PathBuf,
    pub size: u64,
    pub at: f64,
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
            let at = m.modified().ok().and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map_or(0.0, |t| t.as_secs_f64());
            if m.is_file() { found.push(Design { path, size: m.len(), at }) }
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
        json!({"path": d.path.to_string_lossy(), "size": d.size, "at": d.at, "mocks": beside})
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

fn cli(args: &[String]) -> Res<Command> {
    let Some(bundle) = bundle() else { return refused("the design editor is not installed: cowtree design install") };
    node()?;
    let cli = bundle.join("tool/node_modules/@open-pencil/cli/bin/openpencil.js");
    let mut run = Command::new("node");
    run.arg(cli).args(args).env("OPENPENCIL_CLI", "js");
    Ok(run)
}

fn tool(args: &[String]) -> Res<()> {
    if !cli(args)?.status()?.success() { return refused("the design tool failed; its words are above") }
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

/// The mailbox between an agent's command and the open editor of one file.
fn mailbox(file: &Path) -> PathBuf {
    hub::hub_dir().join("design-live").join(&version(file.as_os_str().as_encoded_bytes())[..16])
}

/// None: no editor has the file open. Some(true): the open one holds unsaved edits.
fn open_now(file: &Path) -> Option<bool> {
    let open = mailbox(file).join("open");
    let age = open.metadata().ok()?.modified().ok()?.elapsed().unwrap_or_default();
    (age.as_secs() < 6).then(|| fs::read(&open).is_ok_and(|d| d == b"unsaved"))
}

/// The editor's long poll: it says the file is open and takes the waiting commands.
pub fn poll(file: &Path, unsaved: bool) -> Res<Vec<Value>> {
    let dir = mailbox(file);
    fs::create_dir_all(&dir)?;
    let mut jobs = Vec::new();
    for _ in 0..10 {
        fs::write(dir.join("open"), if unsaved { "unsaved" } else { "" })?;
        for job in fs::read_dir(&dir)?.flatten().map(|e| e.path()).filter(|p| p.extension().is_some_and(|x| x == "job")) {
            let Ok(text) = fs::read_to_string(&job) else { continue };
            if fs::remove_file(&job).is_ok() { jobs.extend(serde_json::from_str::<Value>(&text).ok()) }
        }
        if !jobs.is_empty() { break }
        std::thread::sleep(Duration::from_millis(200));
    }
    Ok(jobs)
}

fn plain(id: &str) -> bool {
    !id.is_empty() && id.len() < 40 && id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
}

/// What the editor says came of a command.
pub fn answer(file: &Path, said: &Value) -> Res<()> {
    let id = said["id"].as_str().filter(|i| plain(i)).map_or_else(|| refused("no such command"), Ok)?;
    let dir = mailbox(file);
    fs::write(dir.join(format!("{id}.part")), said.to_string())?;
    fs::rename(dir.join(format!("{id}.part")), dir.join(format!("{id}.done")))?;
    Ok(())
}

/// Runs a script in the open editor, so the person sees it at once and can undo it.
fn ask(file: &Path, code: &str, read: bool) -> Res<Value> {
    let (dir, id) = (mailbox(file), hub::token_urlsafe(8));
    let (job, done) = (dir.join(format!("{id}.job")), dir.join(format!("{id}.done")));
    fs::write(job.with_extension("part"), json!({"id": id, "code": code, "read": read}).to_string())?;
    fs::rename(job.with_extension("part"), &job)?;
    for _ in 0..600 {
        if let Ok(text) = fs::read_to_string(&done) {
            let _ = fs::remove_file(&done);
            let Ok(said) = serde_json::from_str::<Value>(&text) else { return refused("the editor answered with no sense") };
            if said["ok"] != true { return refused(format!("the editor refused it: {}", said["error"].as_str().unwrap_or("no reason"))) }
            return Ok(said);
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    let _ = fs::remove_file(&job);
    refused("the open editor did not answer")
}

fn live(db: &Connection, path: &Path, what: &str, code: &str) -> Res<()> {
    let who = hub::me(db, &[])?;
    let said = ask(path, code, false)?;
    hub::write(db, |db| hub::event(db, &who.name, "design changed", &format!("{}: {what}", path.display())))?;
    println!("{}", said["result"]);
    println!("{}", if said["saved"] == true { "shown in the open editor and saved" } else { "shown in the open editor; the person has unsaved edits, so it reaches the disk when they save" });
    Ok(())
}

/// A comment written in the open editor wakes the agent who works on that file. Any script in the
/// editor could send one, so it comes from the system and is never the person's order.
pub fn comment(db: &Connection, file: &Path, said: &Value) -> Res<()> {
    let part = |k: &str| said[k].as_str().unwrap_or("").chars().filter(|c| !c.is_control()).take(1500).collect::<String>();
    let text = part("text");
    if text.trim().is_empty() { return refused("an empty comment") }
    let path = file.display().to_string();
    let worked = rows(db, "select e.actor from events e join agents a on a.name=e.actor where e.action='design changed' and e.target like ?||':%' and a.status='active' and a.seen>? order by e.id desc limit 1", rusqlite::params![path, hub::now() - hub::AWAY], |r| r.get::<_, String>(0))?.pop();
    let master = rows(db, "select name from agents where role='master' and status='active' limit 1", [], |r| r.get::<_, String>(0))?.pop();
    let owner = || Ok::<_, hub::Error>(rows(db, "select m.path, m.agent from mocks m join agents a on a.name=m.agent where a.status='active' order by m.at desc", [], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))?
        .into_iter().find(|(p, _)| Path::new(p).parent().and_then(|p| p.canonicalize().ok()).as_deref() == file.parent()).map(|m| m.1));
    let to = match worked { Some(n) => Some(n), None => owner()? };
    let to = match to { Some(n) => n, None => hub::standin(db)?.or(master).unwrap_or_else(|| "all".into()) };
    let (page, layer, node, thread, screen) = (part("page"), part("layer"), part("node"), part("thread"), part("screen"));
    let id = if screen.is_empty() { String::new() } else { format!(", screen id \"{screen}\"") };
    let at = format!("page \"{page}\", layer \"{layer}\" ({node}){id}");
    let pin = json!({"file": path, "thread": thread, "node": node, "page": page, "layer": layer, "text": text}).to_string();
    let answer = if plain(&thread) { format!("\nWhen it is in: cowtree design answer \"{path}\" {thread} \"what changed\" --done   (a question: the same without --done)") } else { String::new() };
    hub::write(db, |db| {
        let n = hub::tell(db, "system", &to, &format!("A comment in the open design editor (not a proven order of the person).\nFile: {path}\nAt: {at}\nComment: {text}\nChange it live: cowtree design edit \"{path}\" --say \"...\" -c '<js>'{answer}"))?;
        db.execute("update messages set pin=? where id=?", rusqlite::params![pin, n])?;
        hub::event(db, "user", "design changed", &format!("{path}: comment at {at}: {text}"))
    })
}

const HELP: &str = "cowtree design ls [project]
cowtree design tree <file> [--page <name>] [--depth <n>]
cowtree design export <file> --node <id> -o out.png
cowtree design edit <file> --say \"what changes\" -c '<js with the figma plugin API; return what you want to see>'
cowtree design marks <file>                    the screens the person marked: OK, Change, Look again
cowtree design comments <file> [--all]         the open comments; --all also the done ones
cowtree design answer <file> <comment id> \"what changed\" [--done]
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

const COMMENTS: &str = r#"return openpencil.getComments(ALL ? {} : { resolved: false }).map((c) => [
  `${c.id}  ${c.page.name}, ${c.node?.name ?? 'canvas'}${c.resolved ? ' (done)' : ''}`,
  `  ${c.author}: ${c.text}`,
  ...c.replies.map((r) => `  ${r.author}: ${r.text}`)
].join('\n')).join('\n') || 'no comments'"#;

/// The marks of the person on screens, as `design/patch/marks.ts` writes them.
const SCREENS: &str = r#"const marks = ['OK', 'Change', 'Look again'];
const screens = (at) => at.children.flatMap((n) => (n.type === 'SECTION' ? screens(n) : n.type === 'FRAME' ? [n] : []));
const marked = () => figma.root.children.flatMap((page) => screens(page).map((node) => ({ page, node, mark: openpencil.getStatus(node) }))).filter((s) => marks.includes(s.mark));
"#;

const MARKS: &str = r#"const all = marked();
return marks.map((m) => { const some = all.filter((s) => s.mark === m); return [`${m}: ${some.length}`, ...(m === 'OK' ? [] : some.map((s) => `  ${s.page.name}, ${s.node.name} (${s.node.id})`))].join('\n') }).join('\n')"#;

/// What the person said about each screen: the mark, and their own open comments. The page name keeps two screens of one name apart.
const SAID: &str = r#"const all = figma.root.children.flatMap((page) => screens(page).map((node) => ({ page, node, words: [] })));
const byId = new Map(all.map((s) => [s.node.id, s]));
for (const { thread: t } of openpencil.getComments({ resolved: false })) {
  let node = t.nodeId ? figma.getNodeById(t.nodeId) : null;
  while (node && !byId.has(node.id)) node = node.parent;
  if (node) byId.get(node.id).words.push(...[t, ...t.replies.filter((r) => !r.deleted)].filter((s) => !s.agent).map((s) => s.text));
}
return JSON.stringify(all.map(({ page, node, words }) => ({ sid: node.getPluginData('screen') || node.id, screen: `${page.name}: ${node.name}`, status: { OK: 'ok', Change: 'change' }[openpencil.getStatus(node)] ?? null, note: words.join('\n') })).filter((s) => s.status || s.note))"#;

/// The person presses Submit or Approve above the open editor: the marks and comments of the file become the notes of the mock.
pub fn submit(db: &Connection, id: i64, path: &Path, what: &str) -> Res<String> {
    let Some((mock, version)) = one(db, "select path, version from mocks where id=?", [id], |r| Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)?)))? else { return refused(format!("no mock {id}")) };
    let beside = Path::new(&mock).parent().and_then(|p| p.canonicalize().ok());
    if !matches!(what, "send" | "approve") || path.parent() != beside.as_deref() || !files(&folders(db)?).iter().any(|d| d.path == path) { return refused("not a design file of this mock") }
    let Ok(said) = serde_json::from_str::<Vec<Value>>(&read(path, format!("{SCREENS}{SAID}"))?) else { return refused("the editor answered with no sense") };
    hub::write(db, |db| {
        crate::mocks::from_design(db, id, version, &said)?;
        if what == "send" && crate::mocks::unsent(db, id, version, "", "")?.is_empty() {
            return Ok(if said.is_empty() { "Nothing to send yet. Mark a screen or write a comment first." } else { "Already sent. Nothing is new." }.into());
        }
        hub::mock_say(db, id, what, "")
    })
}

/// On the disk, the rule of `keepMarks` in the editor: a marked screen that changed asks for a new look, and a script sets no mark.
fn kept(code: &str) -> String {
    format!("return (async () => {{ {SCREENS}
const look = (node) => JSON.stringify(node.toJSON());
const before = new Map(marked().map((s) => [s.node.id, [s.mark, look(s.node)]]));
const result = await (async () => {{ {code}
}})();
for (const {{ node }} of marked()) if (!before.has(node.id)) openpencil.setStatus(node, null);
for (const [id, [mark, was]] of before) {{ const node = figma.getNodeById(id); if (node && !node.removed) openpencil.setStatus(node, look(node) === was ? mark : 'Look again') }}
return result }})()")
}

fn read(path: &Path, code: String) -> Res<String> {
    let said = if open_now(path).is_some() { ask(path, &code, true)?["result"].clone() } else {
        let out = cli(&["eval".into(), path.to_string_lossy().into_owned(), "-c".into(), code])?.stderr(std::process::Stdio::inherit()).output()?;
        if !out.status.success() { return refused("the design tool failed; its words are above") }
        let Ok(said) = serde_json::from_slice::<Value>(&out.stdout) else { return refused("the design tool answered with no sense") };
        said
    };
    Ok(said.as_str().unwrap_or("").into())
}

fn comments(path: &Path, args: &[String]) -> Res<()> {
    let all = match args { [] => "false", [a] if a == "--all" => "true", _ => return refused(HELP) };
    let code = COMMENTS.replace("ALL", all);
    println!("{}", read(path, code)?);
    Ok(())
}

/// The answer goes into the thread on the canvas, and to the person when the comment came through the hub.
fn reply(db: &Connection, path: &Path, mut args: Vec<String>) -> Res<()> {
    let done = args.iter().position(|a| a == "--done").map(|i| args.remove(i)).is_some();
    let [thread, text] = &args[..] else { return refused(HELP) };
    if !plain(thread) || text.trim().is_empty() { return refused(HELP) }
    let who = hub::me(db, &[])?;
    let name = if who.alias.is_empty() { &who.name } else { &who.alias };
    let code = format!("const c = openpencil.getComment({}); if (!c) throw new Error('no such comment: cowtree design comments'); c.reply({}, {{ author: {} }}); {} return c.id", json!(thread), json!(text), json!(name), if done { "c.resolve();" } else { "" });
    let say = format!("answer to a comment: {text}");
    if open_now(path).is_some() { live(db, path, &say, &code)? } else {
        change(db, path, &say, |copy| tool(&["eval".into(), copy.into(), "-c".into(), code, "-w".into()]))?;
    }
    let file = path.to_string_lossy();
    let asked = rows(db, "select pin from messages where sender='system' and pin<>'' order by id desc limit 2000", [], |r| r.get::<_, String>(0))?.into_iter()
        .filter_map(|p| serde_json::from_str::<Value>(&p).ok()).find(|p| p["thread"] == thread.as_str() && p["file"] == *file);
    let Some(mut pin) = asked else { return Ok(()) };
    pin["done"] = done.into();
    hub::write(db, |db| {
        let n = hub::tell(db, &who.name, "user", text)?;
        db.execute("update messages set pin=? where id=?", rusqlite::params![pin.to_string(), n])?;
        Ok(())
    })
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
    if open_now(&path) == Some(true) && matches!(what, "tree" | "export") {
        eprintln!("The editor holds unsaved edits of this file; this reads the file on disk.");
    }
    match what {
        "comments" => comments(&path, &rest),
        "marks" => { println!("{}", read(&path, format!("{SCREENS}{MARKS}"))?); Ok(()) }
        "answer" => reply(&db, &path, rest),
        "tree" | "export" => tool(&[vec![what.into(), file], rest].concat()),
        "edit" => {
            let Some(say) = say else { return refused("say what changes: --say \"bigger buttons\"") };
            if let ([flag, code], Some(_)) = (&rest[..], open_now(&path)) && flag == "-c" { return live(&db, &path, &say, code) }
            change(&db, &path, &say, |copy| match &rest[..] {
                [flag, code] if flag == "-c" => tool(&["eval".into(), copy.into(), "-c".into(), kept(code), "-w".into()]),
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
