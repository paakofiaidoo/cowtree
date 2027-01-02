//! The commands of `cowtree chat`: the port of lib/chat.py.
use crate::wake;
use crate::hub::*;
use crate::{board, web};
use regex::Regex;
use rusqlite::{Connection, ToSql, named_params, params};
use serde_json::json;
use std::collections::{BTreeSet, HashMap, HashSet};
use std::fs;
use std::io::{BufRead, IsTerminal, Write};
use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt};
use std::path::Path;
use std::process::{Command, Stdio};
use std::sync::LazyLock;
use std::time::Duration;

const KINDS: &[&str] = &["rule", "decision", "learning", "state"];
const QUIET: f64 = 3600.0;
const HONEST: i64 = 2;
const FALSE: i64 = -5;
const MOCK_FILES: [&str; 8] = [".html", ".htm", ".png", ".jpg", ".jpeg", ".webp", ".svg", ".pdf"];

fn or<'a>(a: &'a str, b: &'a str) -> &'a str {
    if a.is_empty() { b } else { a }
}
/// Blocks with an empty line between them, or the other text when there are none.
fn blocks(parts: &[String], none: &str) -> Res<()> {
    out(or(&parts.join("\n\n"), none))
}

// --- arguments, as Python's argparse reads them and prints its help ---

#[derive(Clone, Copy, PartialEq)]
enum Kind {
    Text,
    Int,
    Float,
    Flag,
}

#[derive(Clone, Copy)]
struct Arg {
    name: &'static str,
    kind: Kind,
    /// ' ' one, '?' none or one, '*' any, '+' at least one, 'P' a command with all that follows
    nargs: char,
    many: bool,
    choices: &'static [&'static str],
    metavar: &'static str,
    help: &'static str,
}

const fn arg(name: &'static str) -> Arg {
    Arg { name, kind: Kind::Text, nargs: ' ', many: false, choices: &[], metavar: "", help: "" }
}
const fn int(name: &'static str) -> Arg {
    Arg { kind: Kind::Int, ..arg(name) }
}
const fn flag(name: &'static str, help: &'static str) -> Arg {
    Arg { kind: Kind::Flag, help, ..arg(name) }
}
const TEXT: Arg = Arg { nargs: '+', help: "the text, or - to read it from stdin", ..arg("text") };
const AGAIN: Arg = flag("--again", "send it although it looks like a repeat");
const HELP: Arg = flag("-h", "show this help message and exit");

impl Arg {
    const fn help(self, help: &'static str) -> Arg {
        Arg { help, ..self }
    }
    const fn nargs(self, nargs: char) -> Arg {
        Arg { nargs, ..self }
    }
    const fn choices(self, choices: &'static [&'static str]) -> Arg {
        Arg { choices, ..self }
    }
    const fn metavar(self, metavar: &'static str) -> Arg {
        Arg { metavar, ..self }
    }
    fn is_option(&self) -> bool {
        self.name.starts_with('-')
    }
    fn dest(&self) -> &'static str {
        self.name.trim_start_matches('-')
    }
    fn long_name(&self) -> &'static str {
        if self.name == "-h" { "-h/--help" } else { self.name }
    }
    /// How often it takes an argument: the pattern of argparse over A (argument), O (option) and - (the "--").
    fn pattern(&self) -> &'static str {
        match (self.is_option(), self.kind, self.nargs) {
            (true, Kind::Flag, _) => "()",
            (true, ..) => "(A)",
            (_, _, '?') => "(-*A?-*)",
            (_, _, '*') => "(-*[A-]*)",
            (_, _, '+') => "(-*A[A-]*)",
            (_, _, 'P') => "(-*A[-AO]*)",
            _ => "(-*A-*)",
        }
    }
    fn label(&self) -> String {
        if !self.metavar.is_empty() {
            self.metavar.into()
        } else if !self.choices.is_empty() {
            format!("{{{}}}", self.choices.join(","))
        } else if self.is_option() {
            self.dest().to_uppercase().replace('-', "_")
        } else {
            self.name.into()
        }
    }
    fn usage(&self) -> String {
        let l = self.label();
        match (self.is_option(), self.kind, self.nargs) {
            (true, Kind::Flag, _) => format!("[{}]", self.name),
            (true, ..) => format!("[{} {l}]", self.name),
            (_, _, '?') => format!("[{l}]"),
            (_, _, '*') => format!("[{l} ...]"),
            (_, _, '+') => format!("{l} [{l} ...]"),
            (_, _, 'P') => format!("{l} ..."),
            _ => l,
        }
    }
    fn header(&self) -> String {
        match (self.is_option(), self.kind) {
            (true, Kind::Flag) if self.name == "-h" => "-h, --help".into(),
            (true, Kind::Flag) => self.name.into(),
            (true, _) => format!("{} {}", self.name, self.label()),
            _ => self.label(),
        }
    }
    fn check(&self, v: &str) -> Result<String, Stop> {
        let wrong = |t: &str| Stop::Wrong(format!("argument {}: invalid {t} value: {}", self.long_name(), quoted(v)));
        let plain = plain_number(v);
        match self.kind {
            Kind::Int => return plain.and_then(|p| p.parse::<i64>().ok()).map(|n| n.to_string()).ok_or_else(|| wrong("int")),
            Kind::Float => return plain.and_then(|p| p.parse::<f64>().ok()).map(|n| n.to_string()).ok_or_else(|| wrong("float")),
            _ => {}
        }
        if !self.choices.is_empty() && !self.choices.contains(&v) {
            let all: Vec<_> = self.choices.iter().map(|c| quoted(c)).collect();
            return Err(Stop::Wrong(format!("argument {}: invalid choice: {} (choose from {})", self.long_name(), quoted(v), all.join(", "))));
        }
        Ok(v.into())
    }
}

/// Python reads 1_000 as a number too.
fn plain_number(v: &str) -> Option<String> {
    let v = v.trim();
    let lone = v.starts_with('_') || v.ends_with('_') || v.contains("__");
    (!lone).then(|| v.replace('_', ""))
}
/// A text as Python shows it in an error.
fn quoted(s: &str) -> String {
    let q = if s.contains('\'') && !s.contains('"') { '"' } else { '\'' };
    let mut o = String::from(q);
    for c in s.chars() {
        match c {
            '\\' => o += "\\\\",
            '\n' => o += "\\n",
            '\r' => o += "\\r",
            '\t' => o += "\\t",
            c if c == q => o.extend(['\\', c]),
            c if c.is_control() => o += &format!("\\x{:02x}", c as u32),
            c => o.push(c),
        }
    }
    o.push(q);
    o
}

enum Stop {
    Help,
    Wrong(String),
}

#[derive(Default)]
struct Args {
    cmd: &'static str,
    given: Given,
}
impl Args {
    fn list(&self, name: &str) -> &[String] {
        self.given.get(name).map_or(&[], Vec::as_slice)
    }
    fn maybe(&self, name: &str) -> Option<&str> {
        self.list(name).last().map(String::as_str)
    }
    fn text(&self, name: &str) -> &str {
        self.maybe(name).unwrap_or_default()
    }
    fn words(&self, name: &str) -> String {
        self.list(name).join(" ")
    }
    fn number(&self, name: &str) -> Option<i64> {
        self.maybe(name).and_then(|v| v.parse().ok())
    }
    fn id(&self) -> i64 {
        self.number("id").unwrap_or_default()
    }
    fn limit(&self, usual: i64) -> i64 {
        self.number("limit").unwrap_or(usual)
    }
    fn flag(&self, name: &str) -> bool {
        self.given.contains_key(name)
    }
}

/// What an argument that starts with - is: a place among the options (None: unknown), the name it was matched by, and what follows a =.
type Found = (Option<usize>, &'static str, bool, Option<String>);

/// None: it is a positional argument.
fn as_option(specs: &[Arg], s: &str) -> Result<Option<Found>, Stop> {
    static NEGATIVE: LazyLock<Regex> = LazyLock::new(|| pattern(r"^-(?:\d+(?:_\d+)*(?:\.\d+(?:_\d+)*)?|\.\d+(?:_\d+)*)$"));
    if !s.starts_with('-') || s.len() == 1 {
        return Ok(None);
    }
    let names: Vec<(usize, &'static str)> = specs.iter().enumerate().filter(|(_, a)| a.is_option()).flat_map(|(i, a)| if a.name == "-h" { vec![(i, "-h"), (i, "--help")] } else { vec![(i, a.name)] }).collect();
    if let Some((i, n)) = names.iter().find(|n| n.1 == s) {
        return Ok(Some((Some(*i), n, false, None)));
    }
    let (head, value) = s.split_once('=').map_or((s, None), |(h, v)| (h, Some(v.to_string())));
    if let Some((i, n)) = names.iter().find(|n| value.is_some() && n.1 == head) {
        return Ok(Some((Some(*i), n, true, value)));
    }
    if !s.starts_with("--") {
        if let Some(rest) = s.strip_prefix("-h") {
            return Ok(Some((Some(names[0].0), "-h", false, Some(rest.into()))));
        }
    } else {
        let near: Vec<_> = names.iter().filter(|n| n.1.starts_with(head)).collect();
        if near.len() > 1 {
            let all: Vec<_> = near.iter().map(|n| n.1).collect();
            return Err(Stop::Wrong(format!("ambiguous option: {s} could match {}", all.join(", "))));
        }
        if let Some((i, n)) = near.first() {
            return Ok(Some((Some(*i), n, value.is_some(), value)));
        }
    }
    if NEGATIVE.is_match(s) || s.contains(' ') {
        return Ok(None);
    }
    Ok(Some((None, "", false, None)))
}

/// The values of each argument by its name.
type Given = HashMap<&'static str, Vec<String>>;

struct Reader<'a> {
    argv: &'a [String],
    /// One letter for each argument: A, O or - as in Arg::pattern.
    kinds: String,
    left: Vec<&'a Arg>,
    given: Given,
}
impl Reader<'_> {
    fn take(&mut self, a: &Arg, values: &[String]) -> Result<(), Stop> {
        if a.name == "-h" {
            return Err(Stop::Help);
        }
        let values = values.iter().map(|v| a.check(v)).collect::<Result<Vec<_>, _>>()?;
        if a.many {
            self.given.entry(a.dest()).or_default().extend(values);
        } else if a.is_option() || !values.is_empty() {
            self.given.insert(a.dest(), values);
        }
        Ok(())
    }

    /// Gives as many positional arguments as possible what stands at `at`.
    fn positionals(&mut self, mut at: usize) -> Result<usize, Stop> {
        for n in (1..=self.left.len()).rev() {
            let all: String = self.left[..n].iter().map(|a| a.pattern()).collect();
            let Some(c) = pattern(&format!("^{all}")).captures(&self.kinds[at..]) else { continue };
            let mut sizes: Vec<usize> = c.iter().skip(1).map(|g| g.map_or(0, |g| g.len())).collect();
            if self.kinds[at + c[0].len()..].starts_with('O') {
                while sizes.last() == Some(&0) {
                    sizes.pop();
                }
            }
            for size in sizes {
                let a = self.left.remove(0);
                let mut values = self.argv[at..at + size].to_vec();
                let dashes = if a.nargs == 'P' { self.kinds[at..].starts_with('-') } else { self.kinds[at..at + size].contains('-') };
                if let Some(i) = values.iter().position(|v| dashes && v == "--") {
                    values.remove(i);
                }
                at += size;
                self.take(a, &values)?;
            }
            break;
        }
        Ok(at)
    }

    /// Reads the option at `at` and what belongs to it; None when nobody knows it.
    fn option(&mut self, specs: &[Arg], at: usize) -> Result<Option<usize>, Stop> {
        let Some((Some(place), name, equals, value)) = as_option(specs, &self.argv[at])? else { return Ok(None) };
        let a = &specs[place];
        match value {
            Some(v) if a.kind != Kind::Flag => self.take(a, &[v])?,
            Some(v) if name == "-h" && !v.is_empty() && !equals && !v.starts_with('-') => return Err(Stop::Help),
            Some(v) => return Err(Stop::Wrong(format!("argument {}: ignored explicit argument {}", a.long_name(), quoted(&v)))),
            None if a.kind == Kind::Flag => self.take(a, &[])?,
            None if self.kinds[at + 1..].starts_with('A') => {
                self.take(a, &self.argv[at + 1..at + 2])?;
                return Ok(Some(at + 2));
            }
            None => return Err(Stop::Wrong(format!("argument {}: expected one argument", a.long_name()))),
        }
        Ok(Some(at + 1))
    }
}

/// Reads argv; gives what it found and the arguments that nobody wants.
fn parse(specs: &[Arg], argv: &[String]) -> Result<(Given, Vec<String>), Stop> {
    let mut kinds = String::new();
    for s in argv {
        kinds.push(match s.as_str() {
            _ if kinds.contains('-') => 'A',
            "--" => '-',
            _ if matches!(as_option(specs, s), Ok(None)) => 'A',
            _ => 'O',
        });
    }
    let last = kinds.rfind('O').map_or(0, |i| i + 1);
    let mut r = Reader { argv, kinds, left: specs.iter().filter(|a| !a.is_option()).collect(), given: HashMap::new() };
    let (mut i, mut extra) = (0, vec![]);
    while i < last {
        let next = r.kinds[i..].find('O').map_or(last, |n| i + n);
        if i != next {
            let end = r.positionals(i)?;
            if end > i {
                i = end;
                continue;
            }
            extra.extend_from_slice(&argv[i..next]);
            i = next;
        }
        i = match r.option(specs, i)? {
            Some(end) => end,
            None => {
                extra.push(argv[i].clone());
                i + 1
            }
        };
    }
    let end = r.positionals(i)?;
    extra.extend_from_slice(&argv[end..]);
    let missing: Vec<_> = r.left.iter().filter(|a| matches!(a.nargs, ' ' | '+' | 'P')).map(|a| or(a.metavar, a.name)).collect();
    if !missing.is_empty() {
        return Err(Stop::Wrong(format!("the following arguments are required: {}", missing.join(", "))));
    }
    Ok((r.given, extra))
}

/// The width of argparse: the terminal, less 2.
fn width() -> usize {
    let set = env("COLUMNS").and_then(|c| c.parse().ok()).filter(|c| *c > 0);
    let of_terminal = || {
        // SAFETY: winsize is plain numbers, and the call only fills it.
        let (ok, size) = unsafe {
            let mut w: libc::winsize = std::mem::zeroed();
            (libc::ioctl(libc::STDOUT_FILENO, libc::TIOCGWINSZ, &mut w) == 0, w)
        };
        Some(usize::from(size.ws_col)).filter(|c| ok && *c > 0)
    };
    set.or_else(of_terminal).unwrap_or(80usize).saturating_sub(2)
}
fn wrap(text: &str, width: usize) -> Vec<String> {
    let mut lines = vec![String::new()];
    for w in text.split_whitespace() {
        let line = lines.last_mut().expect("there is a line");
        if line.is_empty() {
            line.push_str(w);
        } else if line.chars().count() + 1 + w.chars().count() <= width {
            line.push(' ');
            line.push_str(w);
        } else {
            lines.push(w.into());
        }
    }
    lines
}

fn usage(prog: &str, specs: &[Arg]) -> String {
    let (options, others): (Vec<&Arg>, Vec<&Arg>) = specs.iter().partition(|a| a.is_option());
    let [options, others] = [options, others].map(|l| l.iter().map(|a| a.usage()).collect::<Vec<_>>());
    let start = format!("usage: {prog}");
    let flat = format!("{start} {}", options.iter().chain(&others).cloned().collect::<Vec<_>>().join(" "));
    if flat.chars().count() <= width() {
        return flat + "\n";
    }
    let pad = " ".repeat(start.len());
    let mut lines = vec![start];
    let mut fresh = true;
    for (group, parts) in [options, others].into_iter().enumerate() {
        if group > 0 && !parts.is_empty() {
            lines.push(pad.clone());
            fresh = true;
        }
        for p in parts {
            let full = lines.last().is_some_and(|l| l.chars().count() + 1 + p.chars().count() > width());
            if full && !(fresh && lines.len() > 1) {
                lines.push(pad.clone());
            }
            fresh = false;
            if let Some(l) = lines.last_mut() {
                l.push(' ');
                l.push_str(&p);
            }
        }
    }
    lines.join("\n") + "\n"
}

const MOST_USED: [(&str, &str); 6] = [
    ("send <agent> \"...\"", "write to one agent"),
    ("ask <agent> \"...\"", "a question that stays open; ask user: to the person"),
    ("inbox --wait 3600", "new messages; waits until one comes"),
    ("progress <id> \"...\"", "what is done and what is next on your task"),
    ("done <id> \"...\"", "your task is done, with proof"),
    ("mock <file> <title>", "show a screen to the person before you build it"),
];

fn help(prog: &str, about: &str, specs: &[Arg], commands: &[Cmd]) -> String {
    let widest = specs.iter().map(|a| a.header().len() + 2).chain(commands.iter().map(|c| c.name.len() + 4)).max().unwrap_or(0);
    let column = (widest + 2).min(24);
    let row = |indent: usize, head: &str, text: &str| {
        let mut o = format!("{}{head}", " ".repeat(indent));
        for (i, l) in wrap(text, width().saturating_sub(column).max(11)).iter().enumerate().filter(|_| !text.is_empty()) {
            if i > 0 || indent + head.len() + 2 > column {
                o += &format!("\n{}{l}", " ".repeat(column));
            } else {
                o = format!("{o:<column$}{l}");
            }
        }
        o + "\n"
    };
    let mut o = format!("{}\n{}\n", usage(prog, specs), wrap(about, width()).join("\n"));
    if !commands.is_empty() {
        o += "\nmost used:\n";
        for (head, text) in MOST_USED { o += &row(2, head, text) }
    }
    if specs.iter().any(|a| !a.is_option()) {
        o += "\npositional arguments:\n";
        o.extend(specs.iter().filter(|a| !a.is_option()).map(|a| row(2, &a.header(), a.help)));
        o.extend(commands.iter().map(|c| row(4, c.name, c.help)));
    }
    o += "\noptions:\n";
    o.extend(specs.iter().filter(|a| a.is_option()).map(|a| row(2, &a.header(), a.help)));
    o
}

struct Cmd {
    name: &'static str,
    run: fn(&Args) -> Res<()>,
    help: &'static str,
    args: Vec<Arg>,
}

fn commands() -> Vec<Cmd> {
    let mut all: Vec<Cmd> = vec![];
    let mut c = |name, run: fn(&Args) -> Res<()>, help, args: &[Arg]| all.push(Cmd { name, run, help, args: [&[HELP], args].concat() });
    const ID: Arg = int("id");
    const NAME: Arg = arg("name");
    const LIMIT: Arg = int("--limit");
    const ROLES: &[&str] = &["agent", "lead"];
    const GRANTS: &[&str] = &["terminal"];
    c("init", init, "start the hub; this session becomes the master", &[NAME, arg("--tool")]);
    c("invite", cmd_invite, "master: make a code for one agent (again for a new key)", &[NAME, arg("--role").choices(ROLES), arg("--tool")]);
    c("join", join, "join: with --name and no code, as an ordinary agent; or with a code from the master", &[arg("code").nargs('?'), arg("--name"), arg("--tool")]);
    c("alias", alias, "give yourself a first name that people can say, like Mara; messages reach you by it too", &[NAME]);
    c("project", project, "the project your chat belongs to; the master or a lead: also for another agent, --agent", &[arg("name").nargs('?'), arg("--agent")]);
    c("remove", cmd_remove, "master: stop the key of an agent", &[NAME]);
    c("confirm", confirm_agent, "master: an agent that joined by itself gets the rights of every other agent", &[NAME]);
    c("role", role, "master: make an agent a lead, or an agent again", &[NAME, arg("role").choices(ROLES)]);
    c("handover", handover, "master: give the master role to another agent", &[NAME]);
    c("recover", recover, "person at a terminal: new code for the master when its session is lost", &[]);
    c("start", start, "read this first: new rules and decisions, state, your work", &[flag("--all", "every rule and decision again, and the state of every topic")]);
    c("send", |a| send(a, false), "send a message to one agent, to all, or to a project channel: '#name'", &[arg("to"), TEXT, AGAIN, int("--order"), arg("--file").help("send a picture or file of at most 5 MB with it")]);
    let answer = Arg { many: true, ..arg("--option").metavar("ANSWER").help("to the user only: a short answer to pick, up to 4") };
    c("ask", |a| send(a, true), "send a question; it stays open until it is answered. To the person: ask user", &[arg("to"), TEXT, AGAIN, answer]);
    c("reply", reply, "answer a message, also one of the person; closes a question", &[ID, TEXT, AGAIN]);
    c("limit", limit, "say that you hit your usage limit and until when; your open work then needs an owner. Back again: limit off", &[TEXT]);
    c("quota", quota, "say how much of your limits is used, in percent, as your tool shows it; the person sees it on Home", &[int("--week"), int("--five"), int("--context")]);
    c("backup", backup, "papers backup to a private repository: without words the last run; set <checkout> <folder>... [--only md]; now; off. set and off: master or the person", &[arg("words").nargs('*'), arg("--only").help("save only files with this ending, as md")]);
    c("projects", projects, "the projects and their channels; with names (master): set them", &[arg("names").nargs('*')]);
    c("listen", listen, "what ends your wait: less (the usual: messages to you, words of the person, new rules) or all (also plain messages to all)", &[arg("what").metavar("less|all")]);
    c("close", close, "close your own question", &[ID]);
    let wait = Arg { kind: Kind::Float, ..arg("--wait").metavar("SECONDS").help("wait for a message") };
    c("inbox", inbox, "show new messages once", &[wait, flag("--peek", "do not mark as read"), LIMIT]);
    c("open", open, "open questions from or to you (master: all)", &[]);
    c("log", log, "past messages you may see (master: all)", &[arg("--agent"), LIMIT]);
    let file = arg("--file").help("a rule that is kept in this file; everyone reads it again when it changes");
    let kind = arg("kind").choices(KINDS);
    c(
        "remember",
        remember,
        "save a rule, decision (master, lead), learning or state (anyone); a new state replaces the old one of its topic",
        &[kind, arg("topic"), arg("text").nargs('*'), file, int("--replaces").metavar("NOTE")],
    );
    c("memory", memory, "rules and decisions that count now; or one kind", &[kind.nargs('?'), arg("--topic"), flag("--all", "also replaced ones")]);
    c("search", search, "find words in memory, messages and imported history", &[arg("words").nargs('+'), LIMIT]);
    c("import", import, "master: make an old notes file searchable", &[arg("file")]);
    c("task", task, "open a task for yourself, or (master, lead) give one; --order <id> links it to the order it comes from", &[arg("agent"), TEXT, int("--order"), arg("--title")]);
    c("next", cmd_next, "your next task now: your own, else a free one that fits", &[]);
    c("keep", cmd_keep, "open tasks that each awake agent holds; the hub gives free ones by itself. master: a number or off", &[arg("number").nargs('?')]);
    c("order", cmd_order, "save what the user asked for, in the user's words, so that it is not lost; --title: the work in 8 words at most; --card <id>: the words belong to that card, no new one", &[TEXT, AGAIN, arg("--title"), int("--card")]);
    c("rule", rule, "master, lead: an order that is a rule, with no work; it leaves the board", &[ID]);
    c("talk", talk, "master, lead: a card that is only a message of the person, with no work; it leaves the board and stays in the chat", &[ID]);
    c("double", double, "master, lead: <id> <into>, a card that says the same as another; it leaves the board", &[ID, arg("into")]);
    c("watch", watch, "GitHub runs: give a link and go on with other work; a message comes when the run ends. Without a link: what runs now; done: what ended. watch off <id> ends one", &[
        Arg { nargs: '*', ..arg("what") }, Arg { help: "a note that comes back with the result: what you do next", ..arg("--then") },
        int("--task"),
    ]);
    c("queue", queue, "ready pull requests: <link> --head <sha> --task <id> --proof \"...\" [--hold] merges it for you and sends one message. Without words: the list. read <link> \"verdict\"; pass <link> \"verdict\" (a lead, money and sign-in rows); drop <link>; master: on <owner/repo> [--site <link>], off <owner/repo>, never <owner/repo> <branch>", &[
        Arg { nargs: '*', ..arg("what") }, arg("--head"), int("--task"), arg("--proof"), flag("--hold", "it waits for the yes of the person"), arg("--site"),
    ]);
    c("test", test, "test scripts of the projects, from their TEST.md: without words the list; run <project> <test> [--part <part>] [failed|changed]; stop <run>; report <run> [full]; guide; example <phone|two-apps|web|code> <folder>", &[
        Arg { nargs: '*', ..arg("what") }, Arg { many: true, help: "only this part; give it again for more", ..arg("--part") },
    ]);
    c("claim", claim, "take a free task; only one agent gets it", &[ID]);
    c("give", give, "master, lead: move a task to an agent", &[ID, arg("agent")]);
    c("lock", lock, "hold a file or folder so that no other agent edits it, or a thing that all share, by one word: lock phone", &[
        arg("path"), int("--minutes"), flag("--line", "when another agent holds it: wait in the line; a message comes when it is yours"),
    ]);
    c("unlock", unlock, "let it go, or leave the line", &[arg("path")]);
    c("locks", locks, "who holds what, and who waits for it", &[]);
    c("state", cmd_state, "your work in short: open tasks with their pull request, what waits for a test, what you wait for", &[]);
    c("show", cmd_show, "one task with its log, or one message: show 12, show '#345'", &[arg("what")]);
    c("request", request, "ask the person for a yes before something risky", &[TEXT]);
    c("requests", requests, "requests that wait for the person", &[flag("--all", "")]);
    c("approve", |a| answer_request(a, "approved"), "person at a terminal: yes", &[ID]);
    c("deny", |a| answer_request(a, "denied"), "person at a terminal: no", &[ID]);
    c("say", cmd_say, "person at a terminal: write to an agent or to all", &[arg("to"), TEXT]);
    for (name, help) in [("grant", "master: let an agent use more"), ("revoke", "master: take it back")] {
        c(name, grant, help, &[arg("agent"), arg("what").choices(GRANTS)]);
    }
    c("usage", cmd_usage, "tokens each agent wrote and read here", &[]);
    c("tasks", tasks, "work that is not accepted yet, with its log", &[arg("--agent"), flag("--all", "also accepted work")]);
    c("progress", progress, "note on any card what is done and what is next, so that another can go on", &[ID, TEXT]);
    c("done", done, "say a task is done, with proof; also the task of another agent that you tested", &[ID, TEXT]);
    const STAGES: &[&str] = &["backlog", "todo", "mocking", "approval", "questions", "progress", "failed", "check", "needtest", "testing", "blocked"];
    let link = arg("--link").help("a pull request or a ticket, https://...");
    c(
        "card",
        card,
        "how a task looks on the board: its column, a short title, product, link, percent; on a card of another agent only --stage with --note",
        &[ID, arg("--stage").choices(STAGES), arg("--note").help("what you did; the log and the chat show it"), arg("--title"), arg("--product"), link, int("--percent"), arg("--urgent").choices(&["yes", "no"])],
    );
    c("accept", cmd_accept, "master, lead: the work is good; say what you checked", &[ID, TEXT]);
    c("back", back, "master, lead: send work back and say why", &[ID, TEXT, flag("--false-proof", "the proof was not true")]);
    c("credit", credit, "master, lead: points for an honest report or for help", &[arg("agent"), TEXT]);
    c("score", score, "points of every agent", &[]);
    c("takeover", takeover, "become the master, when the master did not answer and the role is offered to you", &[]);
    c(
        "model",
        model,
        "say which model you run on (Claude Code sessions are read by themselves); the most capable takes over from a silent master",
        &[NAME],
    );
    c("idle", cmd_idle, "after how many silent hours a free agent is removed, and who is free now; master: hours or off", &[arg("hours").nargs('?')]);
    let families = arg("--ranks").metavar("FAMILIES").help("best first, for example fable,opus,gpt,sonnet,gemini,haiku");
    c(
        "switch",
        cmd_switch,
        "the automatic switch of a silent master: is it on, and who is next; master: on or off, and the order of the models",
        &[arg("set").nargs('?').choices(&["on", "off"]), families],
    );
    c("deputies", deputies, "the order of the leads that stand in while the master is away; the master sets it", &[arg("names").nargs('*')]);
    c(
        "filebox",
        filebox,
        "master: let an agent that can only read and write files talk through out.md and in.md in a folder",
        &[arg("agent"), arg("dir")],
    );
    c("mock", mock, "show a mock (an HTML page or a picture) to the person on the page; the same file again is a new version. mock status <id>: what the person said. mock changing <id> <what>: the person told you in a chat what must change, so it stops waiting for them", &[arg("file"), arg("title").nargs('+')]);
    c("mocks", mocks, "the mocks and what the person said", &[]);
    let todo = arg("--todo").help("folder with <product>/TODO.md files for the Progress page; empty switches it off");
    let tests = arg("--tests").help("folder with the results of test runs");
    let projects = arg("--projects").help("folder with your projects; each TEST.md in it fills the Tests page; empty switches it off");
    c(
        "page",
        page,
        "master, lead or a person at a terminal: start the live page, where people read everything and answer",
        &[flag("--open", ""), int("--port").help("default 8377"), flag("--stop", ""), todo, tests, projects],
    );
    c(
        "wake-cmd",
        wake_cmd,
        "master: the command that wakes a silent agent; without a line it shows the command. The person switches waking on, on the page",
        &[arg("name"), arg("line").nargs('?'), flag("--reset", "back to the usual command")],
    );
    c("agents", agents, "who is in the hub", &[]);
    c("whoami", whoami, "name and role of this session", &[]);
    c("events", events, "master: who joined, left or changed role", &[LIMIT]);
    all
}

/// The command and its arguments, or the exit code.
fn read(argv: &[String]) -> Result<(Cmd, Args), i32> {
    const PROG: &str = "cowtree chat";
    let main = [HELP, arg("command").metavar("<command>").nargs('P')];
    let stop = |prog: &str, about: &str, specs: &[Arg], commands: &[Cmd], s: Stop| match s {
        Stop::Help => {
            let _ = std::io::stdout().write_all(help(prog, about, specs, commands).as_bytes());
            0
        }
        Stop::Wrong(e) => {
            eprintln!("{}{prog}: error: {e}", usage(prog, specs));
            2
        }
    };
    let mut all = commands();
    let about = "Verified messages between coding agents, and a memory they share.";
    let (mut given, mut extra) = parse(&main, argv).map_err(|s| stop(PROG, about, &main, &all, s))?;
    let words = given.remove("command").unwrap_or_default();
    let Some(i) = all.iter().position(|c| words.first().is_some_and(|w| w == c.name)) else {
        let names: Vec<_> = all.iter().map(|c| quoted(c.name)).collect();
        let e = format!("argument <command>: invalid choice: {} (choose from {})", quoted(&words[0]), names.join(", "));
        return Err(stop(PROG, about, &main, &[], Stop::Wrong(e)));
    };
    let cmd = all.swap_remove(i);
    let (given, more) = parse(&cmd.args, &words[1..]).map_err(|s| stop(&format!("{PROG} {}", cmd.name), cmd.help, &cmd.args, &[], s))?;
    extra.extend(more);
    if !extra.is_empty() {
        return Err(stop(PROG, about, &main, &[], Stop::Wrong(format!("unrecognized arguments: {}", extra.join(" ")))));
    }
    let args = Args { cmd: cmd.name, given };
    Ok((cmd, args))
}

pub fn main(argv: Vec<String>) -> i32 {
    // SAFETY: umask only sets a number of this process.
    unsafe { libc::umask(0o077) };
    let done = match argv.first().map(String::as_str) {
        Some("_tick") => connect(false).and_then(|db| tick(&db)).map(|_| ()),
        Some("_sweep") => connect(false).and_then(|db| sweep(&db, &argv[1..])).and_then(|gone| out(&gone.join(" "))),
        Some("_pulls") => out(&board::pulls_json(argv.get(1).map_or(board::GH_FALLBACK, String::as_str))),
        Some("_limit") => {
            let at = argv.get(2).and_then(|a| a.parse().ok()).unwrap_or_default();
            out(&web::limit_reset(argv.get(1).map_or("", String::as_str), at).map_or("None".into(), |t| t.to_string()))
        }
        _ => match read(&argv) {
            Ok((cmd, a)) => (cmd.run)(&a).and_then(|()| after(cmd.name)),
            Err(code) => return code,
        },
    };
    match done {
        Ok(()) => 0,
        Err(e) => {
            eprintln!("cowtree chat: {e}");
            1
        }
    }
}
/// Every command moves the switch one step and starts the page again when it should run.
fn after(cmd: &str) -> Res<()> {
    if cmd == "page" || !hub_dir().join("hub.db").exists() {
        return Ok(());
    }
    let db = connect(false)?;
    tick(&db)?;
    web::up(&db)
}

// --- keys, roles ---

fn save_key(key: &str, name: &str) -> Res<String> {
    let Some(f) = key_file() else {
        return Ok(format!("key for {name} (shown once; set it as COWTREE_CHAT_KEY for this agent only): {key}"));
    };
    if let Some(dir) = f.parent() {
        fs::DirBuilder::new().recursive(true).mode(0o700).create(dir)?;
    }
    fs::OpenOptions::new().write(true).create(true).truncate(true).mode(0o600).open(&f).map_err(|e| os_error(e, &f.to_string_lossy()))?.write_all(key.as_bytes())?;
    Ok(format!("the key is saved for this session; every chat command from here is sent as {name}"))
}

fn init(a: &Args) -> Res<()> {
    let name = a.text("name");
    check_name(name)?;
    let db = connect(true)?;
    let key = format!("ctk_{}", token_hex(32));
    write(&db, |db| {
        if let Some(m) = master(db)? {
            return refused(format!("this hub has a master already: {}", m.name));
        }
        db.execute("insert into agents(name,role,tool,key_hash,status,seen) values(?,'master',?,?,'active',?)", params![name, a.text("tool"), digest(&key), now()])?;
        event(db, name, "init", name)
    })?;
    out(&format!("hub {}\n{name} is the master\n{}", hub_dir().display(), save_key(&key, name)?))
}

fn cmd_invite(a: &Args) -> Res<()> {
    let (db, name) = (connect(false)?, a.text("name"));
    let (code, had_key) = write(&db, |db| invite(db, &me(db, &["master"])?.name, name, a.text("role"), a.text("tool")))?;
    out(&format!("give this to {name} only; it works once, for {INVITE_HOURS} hours:\n  cowtree chat join {code}"))?;
    if had_key { out(&format!("{name} has a key now; it stops working when this code is used")) } else { Ok(()) }
}

fn alias(a: &Args) -> Res<()> {
    static ALIAS: LazyLock<Regex> = LazyLock::new(|| pattern(r"^[A-Z][a-z]{1,15}$"));
    let name = a.text("name");
    if !ALIAS.is_match(name) || is_reserved(&name.to_lowercase()) {
        return refused("a first name is one word of 2 to 16 letters with a capital, like Mara");
    }
    let db = connect(false)?;
    let who = write(&db, |db| {
        let who = me(db, &[])?;
        if exists(db, "select 1 from agents where name<>?1 and (lower(alias)=lower(?2) or name=lower(?2))", [&who.name, name])? {
            let free = crate::care::free_names(db)?;
            return refused(format!("{name} is taken. Pick another first name{}", if free.is_empty() { String::new() } else { format!(". Free now: {}", free.join(", ")) }));
        }
        db.execute("update agents set alias=? where name=?", [name, &who.name])?;
        event(db, &who.name, &format!("alias {name}"), &who.name)?;
        Ok(who)
    })?;
    out(&format!("{} is {name} now. People and agents can write to either name", who.name))
}

fn wake_cmd(a: &Args) -> Res<()> {
    let db = connect(false)?;
    let who = write(&db, |db| me(db, &["master"]))?;
    let line = a.text("line");
    let what = match () {
        () if a.flag("reset") => "reset",
        () if !line.is_empty() => "set",
        () => "show",
    };
    out(&wake::act(&db, &who.name, a.text("name"), what, line)?)
}

/// The person gives an agent another first name on the page.
pub fn rename(db: &Connection, name: &str, alias: &str) -> Res<String> {
    static ALIAS: LazyLock<Regex> = LazyLock::new(|| pattern(r"^[A-Z][a-z]{1,15}$"));
    if !ALIAS.is_match(alias) || is_reserved(&alias.to_lowercase()) {
        return refused("a first name is one word of 2 to 16 letters with a capital, like Mara");
    }
    if !exists(db, "select 1 from agents where name=?1 and status<>'removed'", [name])? {
        return refused(format!("no agent {name}"));
    }
    if exists(db, "select 1 from agents where name<>?1 and (lower(alias)=lower(?2) or name=lower(?2))", [name, alias])? {
        return refused(format!("{alias} is taken. Pick another first name"));
    }
    db.execute("update agents set alias=? where name=?", [alias, name])?;
    event(db, "user", &format!("alias {alias}"), name)?;
    Ok(format!("{name} is {alias} now"))
}

fn join(a: &Args) -> Res<()> {
    let db = connect(false)?;
    let key = format!("ctk_{}", token_hex(32));
    let (name, new, master, rules) = write(&db, |db| {
        let mine = |k: String| one(db, "select name from agents where key_hash=? and status='active'", [digest(&k)], |r| r.get::<_, String>(0));
        if let Some(n) = my_key()?.map_or(Ok(None), mine)? {
            return refused(format!("this session is already {n}"));
        }
        if a.text("code").is_empty() {
            let back = my_key()?.map_or(Ok(None), |k| come_back(db, &k))?;
            let found = |name: String, own: bool| Ok((name, own, master_name(db)?, rows(db, RULES, [], |_| Ok(()))?.len()));
            if let Some(name) = back { return found(name, false) }
            let name = a.text("name").trim().to_lowercase();
            if name.is_empty() { return refused("name your seat after your work: cowtree chat join --name web-fixes --tool claude; or use a code: cowtree chat join <code>") }
            join_self(db, &name, a.text("tool"), &key)?;
            return found(name, true);
        }
        let code = digest(a.text("code").trim());
        let Some(name) = one(db, "select name from invites where code_hash=? and used=0 and expires>=?", params![code, now()], |r| r.get::<_, String>(0))? else {
            return refused("this invite code is wrong, used or too old. Ask the master for a new one");
        };
        db.execute("update invites set used=1 where code_hash=?", [code])?;
        db.execute("update agents set key_hash=?, status='active', seen=? where name=?", params![digest(&key), now(), name])?;
        event(db, &name, "join", &name)?;
        Ok((name, true, master_name(db)?, rows(db, RULES, [], |_| Ok(()))?.len()))
    })?;
    let saved = if new { save_key(&key, &name)? } else { "its old key works again".into() };
    out(&format!("joined as {name}; the master is {master}\n{saved}"))?;
    out(&format!("now run: cowtree chat start ({rules} rules and decisions to read; you cannot write before that)"))?;
    if !crate::rooms::projects(&db)?.is_empty() && crate::rooms::of_seat(&db, &name)?.is_none() {
        out("your chat has no project yet. Choose one: cowtree chat project <name>; the names: cowtree chat projects")?;
    }
    out("people read everything written here. Points come from checked work and honest reports; a false proof costs more than it earns")
}

fn cmd_remove(a: &Args) -> Res<()> {
    let db = connect(false)?;
    out(&write(&db, |db| remove(db, &me(db, &["master"])?.name, a.text("name")))?)
}

fn role(a: &Args) -> Res<()> {
    let (db, name, role) = (connect(false)?, a.text("name"), a.text("role"));
    write(&db, |db| {
        let who = me(db, &["master"])?;
        let Some(t) = agent(db, name)?.filter(|t| t.status != "removed") else { return refused(format!("no agent {name}")) };
        if t.role == "master" {
            return refused("to give the master role away, use: cowtree chat handover <name>");
        }
        db.execute("update agents set role=?, own='' where name=?", [role, name])?;
        event(db, &who.name, &format!("role {role}"), name)
    })?;
    out(&format!("{name} is {role}"))
}

fn confirm_agent(a: &Args) -> Res<()> {
    let db = connect(false)?;
    out(&write(&db, |db| crate::hub::confirm(db, &me(db, &["master"])?.name, a.text("name")))?)
}

fn handover(a: &Args) -> Res<()> {
    let (db, name) = (connect(false)?, a.text("name"));
    let who = write(&db, |db| {
        let who = me(db, &["master"])?;
        if agent(db, name)?.is_none_or(|t| t.status != "active") {
            return refused(format!("no active agent {name}"));
        }
        if name == who.name {
            return refused(format!("{name} is the master already"));
        }
        db.execute("update agents set role='lead' where name=?", [&who.name])?;
        db.execute("update agents set role='master' where name=?", [name])?;
        event(db, &who.name, "handover", name)?;
        tell(db, &who.name, "all", &format!("{name} is the master now."))?;
        Ok(who)
    })?;
    out(&format!("{name} is the master; {} is a lead", who.name))
}

/// For the human when the session of the master is lost.
fn recover(_: &Args) -> Res<()> {
    if !is_terminal() {
        return refused("only a person at a terminal can recover the master");
    }
    let db = connect(false)?;
    let name = master_name(&db)?;
    eprint!("This stops the present key of {name}. Type the name to go on: ");
    let mut typed = String::new();
    std::io::stdin().lock().read_line(&mut typed)?;
    if typed.trim() != name {
        return refused("not recovered");
    }
    let code = format!("cti_{}", token_hex(16));
    write(&db, |db| {
        db.execute("update agents set key_hash=null where name=?", [&name])?;
        new_code(db, &name, &code, 1)?;
        event(db, "human", "recover", &name)
    })?;
    out(&format!("in the new master session, within 1 hour:\n  cowtree chat join {code}"))
}

fn takeover(_: &Args) -> Res<()> {
    let db = connect(false)?;
    write(&db, |db| {
        let (who, s) = (me(db, &[])?, switch(db)?);
        let Some(m) = master(db)? else { return refused("this hub has no master") };
        if who.name == m.name {
            return refused("you are the master already");
        }
        if who.own { return refused("you joined without a code, so you cannot take the role. The master or the person must confirm you first") }
        let Some(s) = s.filter(|s| !s.over(&m)) else { return refused(format!("the master {} is here; there is nothing to take over", m.name)) };
        if s.offer.is_empty() {
            return refused("the role is not free yet; the master is being pinged");
        }
        if s.offer != who.name && s.offer != "all" {
            return refused(format!("the role is offered to {} now", s.offer));
        }
        db.execute("update agents set role='lead' where name=?", [&m.name])?;
        db.execute("update agents set role='master' where name=?", [&who.name])?;
        let sql = "update messages set recipient=?1 where recipient=?2 and sender not in ('system',?1) and (ask=1 and closed=0 or not exists(select 1 from reads r where r.msg=messages.id and r.agent=?2))";
        db.execute(sql, [&who.name, &m.name])?;
        free_tasks(db, &m.name, &who.name, &format!("{} did not answer", m.name))?;
        set_option(db, "switch", "")?;
        set_option(db, "standin", "")?;
        event(db, &who.name, "took over as master from", &m.name)?;
        let text = format!("{0} did not answer {PINGS} pings. {1} is the master now; {0} is a lead when it comes back. Write to master as before.", m.name, who.name);
        tell(db, &who.name, "all", &text)
    })?;
    out("you are the master now. Go on: cowtree chat start, then cowtree chat inbox. Give every free agent work first")
}

fn model(a: &Args) -> Res<()> {
    let (db, name) = (connect(false)?, short(&clean(a.text("name")), 40));
    let who = write(&db, |db| {
        let who = me(db, &[])?;
        db.execute("update agents set model=? where name=?", [&name, &who.name])?;
        Ok(who)
    })?;
    out(&format!("{} runs on {name}", who.name))
}

fn cmd_switch(a: &Args) -> Res<()> {
    static FAMILY: LazyLock<Regex> = LazyLock::new(|| pattern(r"^[a-z0-9.-]{2,20}$"));
    let (db, set, families) = (connect(false)?, a.text("set"), a.text("ranks"));
    let (off, order, line) = write(&db, |db| {
        let who = me(db, if set.is_empty() && families.is_empty() { &[] } else { &["master"] })?;
        if !set.is_empty() {
            set_option(db, "switch_off", if set == "off" { "1" } else { "" })?;
            set_option(db, "switch", "")?;
            event(db, &who.name, "automatic switch", set)?;
        }
        if !families.is_empty() {
            let families = families.to_lowercase();
            if !families.split(',').all(|f| FAMILY.is_match(f)) {
                return refused("write the model families, best first: fable,opus,sonnet,haiku");
            }
            set_option(db, "ranks", &families)?;
        }
        Ok((!option(db, "switch_off")?.is_empty(), ranks(db)?, candidates(db, &master_name(db)?, &[])?.join(", ")))
    })?;
    let next = or(&line, "nobody was here in the last 15 minutes");
    out(&format!("automatic switch: {}\nmodels, best first: {order}\nnext in line: {next}", if off { "off" } else { "on" }))
}

fn cmd_idle(a: &Args) -> Res<()> {
    let (db, hours) = (connect(false)?, a.text("hours"));
    let (h, mut free) = write(&db, |db| {
        let who = me(db, if hours.is_empty() { &[] } else { &["master"] })?;
        if !hours.is_empty() {
            let digits = hours.bytes().all(|b| b.is_ascii_digit());
            let n = if hours == "off" { Some(0) } else { hours.parse::<i64>().ok().filter(|_| digits && hours != "0") };
            let Some(n) = n else { return refused("write 1 to 720 hours, or off") };
            set_idle(db, &who.name, n)?;
        }
        Ok((idle_hours(db)?, idle(db, &[])?))
    })?;
    free.sort_by(|a, b| a.1.total_cmp(&b.1));
    let free: Vec<_> = free.iter().map(|(n, t)| format!("{n} (last heard {})", when(Some(*t)))).collect();
    let rule = if h == 0 { "never (off)".into() } else { format!("{h} hours; with open work after {} hours", h * DEAD) };
    out(&format!("free and silent agents go after: {rule}\nfree now: {}", or(&free.join(", "), "nobody")))
}

fn deputies(a: &Args) -> Res<()> {
    let (db, names) = (connect(false)?, a.list("names"));
    let (order, now) = write(&db, |db| {
        me(db, if names.is_empty() { &[] } else { &["master"] })?;
        let mut leads = vec![];
        for n in names {
            let t = known(db, n)?;
            if t.role != "lead" {
                return refused(format!("{n} is not a lead. First: cowtree chat role {n} lead"));
            }
            leads.push(t.name);
        }
        if !leads.is_empty() {
            set_option(db, "deputies", &leads.join(","))?;
        }
        Ok((option(db, "deputies")?.replace(',', ", "), standin(db)?))
    })?;
    let now = now.map_or("nobody stands in now".into(), |n| format!("{n} stands in now"));
    out(&format!("order of the stand-ins: {}\n{now}", or(&order, "the leads by name")))
}

fn grant(a: &Args) -> Res<()> {
    let (db, what) = (connect(false)?, a.text("what"));
    let (name, all) = write(&db, |db| {
        let (who, t) = (me(db, &["master"])?, known(db, a.text("agent"))?);
        let mut g: BTreeSet<&str> = t.grants.split_whitespace().collect();
        if a.cmd == "revoke" { g.remove(what) } else { g.insert(what) };
        let g: Vec<_> = g.into_iter().collect();
        db.execute("update agents set grants=? where name=?", [&g.join(" "), &t.name])?;
        event(db, &who.name, &format!("{} {what}", a.cmd), &t.name)?;
        Ok((t.name.clone(), g.join(", ")))
    })?;
    out(&format!("{name} may use: {}", or(&all, "chat only")))
}

// --- messages ---

const STATE: [&str; 7] = ["done", "started", "starting", "blocked", "testing", "tested", "finished"];
const FILL: [&str; 14] = ["i", "am", "is", "it", "now", "all", "this", "that", "with", "in", "progress", "task", "card", "the"];

/// A short line that only says how far a task or pull request is.
fn only_state(text: &str) -> bool {
    let t = text.to_lowercase();
    let words: Vec<&str> = t.split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).collect();
    let numbered = words.windows(2).any(|w| matches!(w[0], "task" | "pr") && w[1].chars().all(|c| c.is_ascii_digit()))
        || words.iter().any(|w| w.strip_prefix('t').is_some_and(|n| !n.is_empty() && n.chars().all(|c| c.is_ascii_digit())));
    let near = |of: &[&str]| words.iter().take(6).any(|w| of.contains(w)) || t.contains("in progress");
    // "done", "fittaa-web: testing now": no card is named, and nothing else is said.
    let tag = t.split_once(':').filter(|(name, _)| !name.trim().contains(' ')).map_or(0, |(name, _)| name.split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).count());
    let bare = words.len() - tag <= 6 && words[tag..].iter().all(|w| STATE.contains(w) || FILL.contains(w) || w.chars().all(|c| c.is_ascii_digit()));
    t.len() <= 90 && words.len() <= 12 && (near(&STATE[..4]) && numbered || near(&STATE) && bare) && !t.contains('?')
}

fn send(a: &Args, ask: bool) -> Res<()> {
    let mut text = body(&a.words("text"))?;
    if let Some(file) = a.maybe("file") {
        text += &crate::files::attach(file)?;
    }
    let db = connect(false)?;
    let (id, to, joined, away) = write(&db, |db| {
        let who = worker(db)?;
        if !ask && a.text("to") != "user" && only_state(&text) {
            return refused("that is the state of your work. Move your card instead: cowtree chat done|progress|card <id>");
        }
        let mut to = a.text("to").to_string();
        if to == "user" && !ask && a.number("order").is_some() {
            let id = a.number("order").unwrap_or_default();
            if !leading(db, &who)? && who.role != "lead" {
                return refused("only the master or a lead writes a note under an order");
            }
            if !exists(db, "select 1 from tasks where id=? and giver='user'", [id])? {
                return refused(format!("no order of the person with number {id}"));
            }
            log_task(db, id, &who.name, "comment", &text)?;
            return Ok((id, "the card of the order".into(), false, None));
        }
        if to.starts_with('#') {
            to = crate::rooms::channel(db, &to)?;
        } else if to != "all" && to != "user" {
            let sql = "select name from agents where role='master' and ?1='master' or alias<>'' and lower(alias)=lower(?1) order by not (role='master' and ?1='master')";
            to = one(db, sql, [&to], |r| r.get(0))?.unwrap_or(to);
        }
        let sent = "select id, text from messages where sender=? and recipient=? and at>? order by id desc limit 30";
        not_again(&rows(db, sent, params![who.name, to, now() - 86400.0], id_text)?, &text, a.flag("again"))?;
        let options: Vec<String> = a.list("option").iter().map(|o| short(&clean(o), 40)).collect();
        if !options.is_empty() && to != "user" {
            return refused("--option is for a question to the user");
        }
        if to == "user" {
            if !ask {
                return refused("the person gets no messages out of the blue. Answer a message of the person: cowtree chat reply <id> \"...\"; ask a question: cowtree chat ask user \"...\"; for a yes before something risky: cowtree chat request");
            }
            if options.len() > 4 || options.iter().collect::<HashSet<_>>().len() != options.len() || options.iter().any(String::is_empty) {
                return refused("give up to 4 different answers with --option");
            }
            let asked = "select id, sender, text from messages where recipient='user' and ask=1 and closed=0 and sender<>?";
            if let Some((id, by)) = same_open(db, asked, &who.name, &text)? {
                wait_for(db, "question", id, &who.name)?;
                return Ok((id, by, true, None));
            }
            not_again(&rows(db, "select id, text from messages where recipient='user' and ask=1 and closed=0", [], id_text)?, &text, a.flag("again"))?;
        } else if to == "all" || to.starts_with('#') {
            if ask {
                return refused("ask one agent, not a room");
            }
            if to == "all" && who.role == "agent" {
                return refused("only the master or a lead writes to all. Write to the master, to one agent or to a #channel");
            }
        } else {
            if agent(db, &to)?.is_none_or(|t| t.status == "removed") {
                let active = rows(db, "select name from agents where status='active' order by name", [], |r| r.get::<_, String>(0))?;
                return refused(format!("no agent {to}. Active: {}", active.join(", ")));
            }
            if to == who.name {
                return refused("this is you");
            }
        }
        let id = post(db, &who.name, &to, &text, ask, None, &options)?;
        let away = if agent(db, &to)?.is_some_and(|t| t.role == "master") { standin(db)? } else { None };
        Ok((id, to, false, away.filter(|n| *n != who.name)))
    })?;
    if joined {
        return out(&format!("{to} asked the same (#{id}); the answer comes to your inbox too. Go on with other work"));
    }
    out(&format!("sent #{id} to {to}{}", if to == "user" { "; the answer comes to your inbox. Go on with other work" } else { "" }))?;
    match away {
        Some(n) => out(&format!("the master is away; {n} stands in. Write to {n} when it cannot wait")),
        None => Ok(()),
    }
}

/// Seconds in which the same answer to the same agent is a repeat.
const REPEAT: f64 = 120.0;

fn limit(a: &Args) -> Res<()> {
    let db = connect(false)?;
    out(&write(&db, |db| crate::care::set_limit(db, &me(db, &[])?.name, &a.words("text")))?)
}

fn quota(a: &Args) -> Res<()> {
    let db = connect(false)?;
    out(&write(&db, |db| crate::care::set_quota(db, &me(db, &[])?.name, a.number("week"), a.number("five"), a.number("context")))?)
}

fn backup(a: &Args) -> Res<()> {
    let (db, words) = (connect(false)?, a.list("words"));
    let by = if std::io::stdin().is_terminal() { "user".to_string() } else { me(&db, &[])?.name };
    let what = words.first().map(String::as_str);
    if matches!(what, Some("set" | "off")) && by != "user" {
        me(&db, &["master"])?;
    }
    out(&match (what, words.get(1)) {
        (Some("set"), Some(repo)) => crate::backup::set(&db, &by, repo, words.get(2..).unwrap_or_default(), a.text("only"))?,
        (Some("off"), _) => crate::backup::off(&db, &by)?,
        (Some("now"), _) => crate::backup::run(&db)?,
        (None, _) => crate::backup::last(&db)?.map_or("the papers backup is not set".into(), |v| v.to_string()),
        _ => return refused("backup [set <checkout> <folder>... | now | off]"),
    })
}

fn projects(a: &Args) -> Res<()> {
    let (db, names) = (connect(false)?, a.list("names"));
    let all = write(&db, |db| {
        me(db, if names.is_empty() { &[] } else { &["master"] })?;
        if !names.is_empty() {
            crate::rooms::set(db, names)?;
        }
        crate::rooms::projects(db)
    })?;
    out(or(&all.iter().map(|(k, n)| format!("#{k}  {n}")).collect::<Vec<_>>().join("\n"), "no projects yet"))
}

fn project(a: &Args) -> Res<()> {
    let (db, to, other) = (connect(false)?, a.text("name"), a.text("agent"));
    out(&write(&db, |db| {
        let who = me(db, if other.is_empty() { &[] } else { &["master", "lead"] })?;
        let seat = if other.is_empty() { who.name.clone() } else { known(db, other)?.name };
        if !to.is_empty() { return crate::rooms::link(db, &who.name, &seat, to) }
        Ok(match crate::rooms::of_seat(db, &seat)? {
            Some((k, _)) => format!("{seat} belongs to #{k}"),
            None => format!("{seat} has no project yet. Choose: cowtree chat project <name>"),
        })
    })?)
}

fn listen(a: &Args) -> Res<()> {
    let db = connect(false)?;
    out(&write(&db, |db| crate::care::set_listen(db, &me(db, &[])?.name, a.text("what")))?)
}

fn reply(a: &Args) -> Res<()> {
    let text = body(&a.words("text"))?;
    let (db, id) = (connect(false)?, a.id());
    let (sent, to, done) = write(&db, |db| {
        let who = worker(db)?;
        let m = visible(db, &who, id)?;
        let to = if m.recipient.starts_with('#') || m.sender == who.name { m.recipient.clone() } else { m.sender.clone() };
        if to == "all" {
            return refused("write to all with: cowtree chat send all");
        }
        let sent = if to.starts_with('#') {
            post(db, &who.name, &to, &text, false, Some(id), &[])?
        } else if to == "user" {
            answer_person(db, &who, &m, &text)?
        } else {
            if agent(db, &to)?.is_none_or(|t| t.status == "removed") {
                return refused(format!("{to} was removed; close its question with: cowtree chat close {id}"));
            }
            let sent = "select id, text from messages where sender=? and recipient=? and at>? order by id desc limit 30";
            not_again(&rows(db, sent, params![who.name, to, now() - REPEAT], id_text)?, &text, a.flag("again"))?;
            post(db, &who.name, &to, &text, false, Some(id), &[])?
        };
        let done = m.ask && !m.closed && (who.name == m.recipient || who.role == "master") && who.name != m.sender;
        if done {
            db.execute("update messages set closed=1 where id=?", [id])?;
        }
        Ok((sent, to, done))
    })?;
    out(&format!("sent #{sent} to {to}{}", if done { format!("; question #{id} is closed") } else { String::new() }))
}

fn close(a: &Args) -> Res<()> {
    let (db, id) = (connect(false)?, a.id());
    write(&db, |db| {
        let who = me(db, &[])?;
        let m = visible(db, &who, id)?;
        if !m.ask {
            return refused(format!("#{id} is not a question"));
        }
        if who.role != "master" && who.name != m.sender {
            return refused(format!("only {} or the master closes #{id}", m.sender));
        }
        db.execute("update messages set closed=1 where id=?", [id])?;
        Ok(())
    })?;
    out(&format!("closed #{id}"))
}

fn inbox(a: &Args) -> Res<()> {
    let (db, limit) = (connect(false)?, a.limit(20));
    let end = now() + a.text("wait").parse::<f64>().unwrap_or(0.0);
    me(&db, &[])?;
    let sql = format!("select * from messages m where {UNREAD} order by id limit :l");
    let mut rules = None;
    let (who, msgs) = loop {
        // Waiting in the background goes on when the session itself has stopped, so it is no sign of life.
        let who = me_quiet(&db, &[])?;
        let msgs = rows(&db, &sql, named_params! {":n": who.name, ":s": who.since, ":l": limit}, Msg::from_row)?;
        let unread = crate::hub::unread_rules(&db, &who.name)?.len();
        let more_rules = unread > *rules.get_or_insert(unread);
        let all = crate::care::listens_to_all(&db, &who.name)?;
        let loud = |m: &Msg| who.role == "master" || !exists(&db, "select 1 from messages where id=? and options=?", params![m.id, crate::hub::QUIET]).unwrap_or(false);
        if now() >= end || more_rules || msgs.iter().any(|m| all || !(m.recipient == "all" || m.recipient.starts_with('#')) || m.sender == "user" && loud(m)) {
            if more_rules {
                out("a rule or decision is new: cowtree chat start\n")?;
            }
            break (who, msgs);
        }
        std::thread::sleep(Duration::from_secs_f64((end - now()).clamp(0.05, 1.0)));
    };
    let ids: Vec<_> = msgs.iter().map(|m| m.id.to_string()).collect();
    let sql = format!("select id, sender from messages where ask=1 and closed=0 and recipient=? and at<? and id not in ({}) order by id", ids.join(","));
    let late: Vec<_> = rows(&db, &sql, params![who.name, now() - 1800.0], id_text)?.iter().map(|(i, s)| format!("#{i} from {s}")).collect();
    if !late.is_empty() {
        out(&format!("still waiting for your answer: {}\n", late.join(", ")))?;
    }
    if msgs.is_empty() {
        return out("no new messages");
    }
    show_all(&db, &msgs, "")?;
    if !a.flag("peek") {
        write(&db, |db| {
            mark_read(db, &who.name, &msgs)?;
            count(db, &who.name, 0, msgs.iter().map(|m| m.text.chars().count()).sum())
        })?;
    }
    if msgs.len() as i64 == limit { out("\nthere may be more: run it again") } else { Ok(()) }
}

fn show_all(db: &Connection, msgs: &[Msg], none: &str) -> Res<()> {
    let roles = roles_of(db)?;
    blocks(&msgs.iter().map(|m| show_msg(m, &roles)).collect::<Vec<_>>(), none)
}

fn open(_: &Args) -> Res<()> {
    let db = connect(false)?;
    let who = me(&db, &[])?;
    let sql = "select * from messages where ask=1 and closed=0 and (?1 or sender=?2 or recipient=?2) order by id";
    show_all(&db, &rows(&db, sql, params![who.role == "master", who.name], Msg::from_row)?, "no open questions")
}

fn mine(who: &Agent) -> String {
    // What is between a seat and the person stays between the two, also for the master.
    format!("(({} and recipient<>'user' and (sender<>'user' or recipient='all')) or sender=:n or recipient=:n or recipient='all' or recipient like '#%')", i32::from(who.role == "master"))
}

fn log(a: &Args) -> Res<()> {
    let db = connect(false)?;
    let who = me(&db, &[])?;
    let other = match a.text("agent") {
        "" => None,
        "user" => Some("user".to_string()),
        n => Some(known(&db, n)?.name),
    };
    let sql = format!("select * from messages where {} and (:w is null or sender=:w or recipient=:w) order by id desc limit :l", mine(&who));
    let msgs = rows(&db, &sql, named_params! {":n": who.name, ":w": other, ":l": a.limit(20)}, Msg::from_row)?;
    let (roles, seen) = (roles_of(&db)?, rows(&db, "select distinct msg from reads", [], |r| r.get::<_, i64>(0))?.into_iter().collect::<HashSet<_>>());
    let text = msgs.iter().rev().map(|m| show_msg(m, &roles) + if seen.contains(&m.id) { "" } else { "\n  (not read yet)" });
    blocks(&text.collect::<Vec<_>>(), "no messages")
}

// --- memory ---

fn show_note(n: &Note) -> String {
    let old = n.replaced_by.map_or(String::new(), |r| format!(" · REPLACED by note {r}"));
    format!("note {} · {} · {} · {} · {}{old}\n{}", n.id, n.kind, n.topic, n.author, when(Some(n.at)), show(&n.text))
}

fn note(db: &Connection, id: i64) -> Res<Option<Note>> {
    one(db, "select * from notes where id=?", [id], Note::from_row)
}

fn remember(a: &Args) -> Res<()> {
    let kind = a.text("kind");
    let path = Some(a.text("file")).filter(|f| !f.is_empty()).map(|f| realpath(&expand_user(f)));
    if path.as_ref().is_some_and(|p| kind != "rule" || !Path::new(p).is_file()) {
        return refused("--file links a rule to a file that exists");
    }
    let text = match &path {
        Some(p) if a.list("text").is_empty() => body(&format!("Read the file {p}"))?,
        _ => body(&a.words("text"))?,
    };
    let topic = clean(a.text("topic")).replace('\n', " ").trim().to_string();
    if topic.is_empty() {
        return refused("the topic is empty");
    }
    let db = connect(false)?;
    let (id, old) = write(&db, |db| {
        let who = me(db, &[])?;
        let lead = who.role != "agent";
        if matches!(kind, "rule" | "decision") && !lead {
            return refused(format!("only the master or a lead records a {kind}; an agent records a learning or a state"));
        }
        let mut replaces = a.number("replaces").filter(|r| *r != 0);
        if kind == "state" && replaces.is_none() {
            replaces = one(db, "select id from notes where kind='state' and lower(topic)=lower(?) and replaced_by is null", [&topic], |r| r.get(0))?;
        }
        if let Some(r) = replaces {
            let Some(old) = note(db, r)? else { return refused(format!("no note {r}")) };
            if let Some(by) = old.replaced_by {
                return refused(format!("note {r} is replaced already by note {by}"));
            }
            if !lead && old.kind != "state" && (old.kind != "learning" || old.author != who.name) {
                return refused(format!("note {r} is not yours"));
            }
            if (old.kind == "state") != (kind == "state") {
                return refused("a state replaces a state only");
            }
        } else {
            not_again(&rows(db, "select id, text from notes where replaced_by is null and kind=? and topic=?", [kind, &topic], id_text)?, &text, false)?;
        }
        db.execute("insert into notes(kind,topic,text,author,at,file) values(?,?,?,?,?,?)", params![kind, topic, text, who.name, now(), path])?;
        let id = db.last_insert_rowid();
        let new = Note { id, file: path.clone(), ..Default::default() };
        db.execute("insert or ignore into acks values(?,?)", [&who.name, &note_ref(&new)])?;
        if let Some(r) = replaces {
            db.execute("update notes set replaced_by=? where id=?", [id, r])?;
        }
        Ok((id, replaces))
    })?;
    out(&format!("saved note {id}{}", old.map_or(String::new(), |r| format!(", replaces note {r}"))))
}

fn memory(a: &Args) -> Res<()> {
    let db = connect(false)?;
    me(&db, &[])?;
    let kind = a.text("kind");
    let sql = "select * from notes where (kind=?1 or ?1='' and kind in ('rule','decision','state')) and (?2 or replaced_by is null) and topic like ?3 escape '\\' order by kind desc, id";
    let notes = rows(&db, sql, params![kind, a.flag("all"), like(a.text("topic"))], Note::from_row)?;
    let none = if kind.is_empty() { "nothing here. What agents found out: cowtree chat memory learning" } else { "nothing here" };
    blocks(&notes.iter().map(show_note).collect::<Vec<_>>(), none)
}

fn search(a: &Args) -> Res<()> {
    let words = a.words("words");
    let likes: Vec<(String, String)> = words.split_whitespace().enumerate().map(|(i, w)| (format!(":w{i}"), like(w))).collect();
    if likes.is_empty() {
        return refused("give a word to look for");
    }
    let db = connect(false)?;
    let (who, limit) = (me(&db, &[])?, a.limit(5));
    let cond = |col: &str| likes.iter().map(|(k, _)| format!("{col} like {k} escape '\\'")).collect::<Vec<_>>().join(" and ");
    let mut p: Vec<(&str, &dyn ToSql)> = likes.iter().map(|(k, v)| (k.as_str(), v as &dyn ToSql)).collect();
    p.push((":l", &limit));
    let notes = rows(&db, &format!("select * from notes where {} order by replaced_by is not null, id desc limit :l", cond("(topic||' '||text)")), p.as_slice(), Note::from_row)?;
    let hist = rows(&db, &format!("select source, line, text from history where {} order by id desc limit :l", cond("text")), p.as_slice(), |r| {
        Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)?, r.get::<_, String>(2)?))
    })?;
    p.push((":n", &who.name));
    let msgs = rows(&db, &format!("select * from messages where {} and {} order by id desc limit :l", mine(&who), cond("text")), p.as_slice(), Msg::from_row)?;
    let roles = roles_of(&db)?;
    let mut found = vec![];
    let mut add = |head: &str, parts: Vec<String>| {
        if !parts.is_empty() {
            found.push(format!("{head}\n{}", parts.join("\n\n")));
        }
    };
    add("MEMORY", notes.iter().map(show_note).collect());
    add("MESSAGES", msgs.iter().map(|m| show_msg(m, &roles)).collect());
    let line = |(source, line, text): &(String, i64, String)| format!("{source}:{line}\n{}", show(&text.chars().take(1500).collect::<String>()));
    add("IMPORTED HISTORY (writers not verified)", hist.iter().map(line).collect());
    blocks(&found, "nothing found")
}

/// Entries of a notes file, each with the number of its first line.
fn chunks(text: &str) -> Vec<(i64, String)> {
    static START: LazyLock<Regex> = LazyLock::new(|| pattern(r"^(?:- |\* |#|\||\d+\. )"));
    let (mut all, mut open): (Vec<(i64, String)>, bool) = (vec![], false);
    for (no, line) in (1..).zip(text.split('\n')) {
        if line.trim().is_empty() {
            open = false;
        } else if let Some(last) = all.last_mut().filter(|_| open && !START.is_match(line)) {
            last.1 += "\n";
            last.1 += line;
        } else {
            all.push((no, line.into()));
            open = true;
        }
    }
    all
}

fn import(a: &Args) -> Res<()> {
    let path = realpath(&expand_user(a.text("file")));
    let raw = fs::read(&path).map_err(|e| os_error(e, &path))?;
    let entries = chunks(&String::from_utf8_lossy(&raw).replace("\r\n", "\n").replace('\r', "\n"));
    let db = connect(false)?;
    write(&db, |db| {
        let who = me(db, &["master"])?;
        db.execute("delete from history where source=?", [&path])?;
        for (line, text) in &entries {
            db.execute("insert into history(source,line,text) values(?,?,?)", params![path, line, clean(text)])?;
        }
        event(db, &who.name, "import", &path)
    })?;
    out(&format!("imported {} entries from {path}", entries.len()))
}

// --- work ---

fn task(a: &Args) -> Res<()> {
    let text = body(&a.words("text"))?;
    let db = connect(false)?;
    let (id, to) = write(&db, |db| {
        let who = worker(db)?;
        let to = known(db, a.text("agent"))?.name;
        if to != who.name && who.role == "agent" {
            return refused("the master or a lead gives work to others; you may open a task for yourself");
        }
        db.execute("insert into tasks(agent,giver,text,at,title) values(?,?,?,?,?)", params![to, who.name, text, now(), crate::hub::title_of(&text)])?;
        let id = db.last_insert_rowid();
        retitle(db, id, a.text("title"))?;
        if let Some(order) = a.number("order") {
            let t = get_task(db, order)?;
            if t.giver != "user" { return refused(format!("task {order} is not an order of the person")) }
            db.execute("update tasks set source=? where id=?", params![order.to_string(), id])?;
            log_task(db, order, &who.name, "comment", &format!("task {id} was made from this order"))?;
        }
        if to != who.name {
            tell(db, &who.name, &to, &format!("Task {id} for you: {text}"))?;
        }
        Ok((id, to))
    })?;
    out(&format!("task {id} is open for {to}"))
}

fn cmd_next(_: &Args) -> Res<()> {
    let db = connect(false)?;
    let found = write(&db, |db| {
        let who = worker(db)?;
        match crate::keep::next(db, &who)? {
            Some(id) => Ok(Some((id, get_task(db, id)?.text))),
            None => Ok(None),
        }
    })?;
    out(&found.map_or_else(|| "no task for you, and no free one fits".to_string(), |(id, text)| format!("task {id}: {}\nMove the card when you start: cowtree chat card {id} --stage progress", show(&text))))
}

fn cmd_keep(a: &Args) -> Res<()> {
    let db = connect(false)?;
    let n = a.text("number");
    if !n.is_empty() {
        if n != "off" && !n.parse::<u8>().is_ok_and(|v| v <= 20) { return refused("give a number up to 20, or off") }
        write(&db, |db| {
            if !leading(db, &me(db, &[])?)? { return refused("only the master or the stand-in") }
            crate::hub::set_option(db, "keep_tasks", n)
        })?;
    }
    let v = crate::keep::keep(&db)?;
    out(&if v == 0 { "the hub gives no work by itself".to_string() } else { format!("each awake agent holds up to {v} open tasks") })
}

fn cmd_order(a: &Args) -> Res<()> {
    let text = body(&a.words("text"))?;
    let db = connect(false)?;
    out(&write(&db, |db| {
        let who = me(db, &[])?;
        if who.own { return refused("you joined without a code and are not confirmed yet, so you cannot save an order of the person. Write it to the master: cowtree chat send master \"...\"") }
        if let Some(id) = a.number("card") {
            get_task(db, id)?;
            log_task(db, id, &who.name, "the user said", &text)?;
            return Ok(format!("saved on card {id}; no new card"));
        }
        if only_talk(&text) && !a.flag("again") {
            return refused("that is a message of the person, no work, so it makes no card. Words that belong to a card: cowtree chat order --card <id> \"...\"; work after all: --again");
        }
        let said = order(db, &who.name, &text, "", a.flag("again"))?;
        retitle(db, one(db, "select max(id) from tasks", [], |r| r.get::<_, i64>(0))?.unwrap_or(0), a.text("title"))?;
        Ok(said)
    })?)
}

fn retitle(db: &Connection, id: i64, title: &str) -> Res<()> {
    if !title.is_empty() { db.execute("update tasks set title=? where id=?", params![crate::hub::title_of(title), id])?; }
    Ok(())
}

fn rule(a: &Args) -> Res<()> {
    out(&close_without_work(a.id(), "rule", "a rule, no work")?)
}

fn talk(a: &Args) -> Res<()> {
    out(&close_without_work(a.id(), "talk", "a message, no work")?)
}

fn double(a: &Args) -> Res<()> {
    let (id, into) = (a.id(), a.text("into").parse::<i64>().unwrap_or(0));
    if id == into || get_task(&connect(false)?, into).is_err() {
        return refused("give the card that stays: cowtree chat double <id> <into>");
    }
    out(&close_without_work(id, "joined", &format!("the same as task {into}"))?)
}

fn close_without_work(id: i64, stage: &str, why: &str) -> Res<String> {
    let db = connect(false)?;
    write(&db, |db| {
        let (who, t) = (me(db, &["master", "lead"])?, get_task(db, id)?);
        if t.status == "accepted" { return refused(format!("task {id} is closed already")) }
        db.execute("update tasks set agent='', status='accepted', stage=? where id=?", params![stage, id])?;
        log_task(db, id, &who.name, "closed", why)?;
        Ok(format!("task {id} is off the board: {why}"))
    })
}

fn watch(a: &Args) -> Res<()> {
    let (db, what) = (connect(false)?, a.list("what"));
    let who = me(&db, &[])?;
    match what.iter().map(String::as_str).collect::<Vec<_>>()[..] {
        [] => out(&crate::runs::lines(&db, false)?),
        ["done"] => out(&crate::runs::lines(&db, true)?),
        ["off", id] => {
            let Ok(id) = id.parse() else { return refused("give the number of the watch: cowtree chat watch off 3") };
            out(&write(&db, |db| crate::runs::off(db, &who.name, leading(db, &who)?, id))?)
        }
        _ => out(&crate::runs::add(&db, &who.name, what, a.text("then"), a.number("task").unwrap_or_default())?),
    }
}

fn queue(a: &Args) -> Res<()> {
    let (db, what) = (connect(false)?, a.list("what"));
    let who = me(&db, &[])?;
    let link = |w: &str| crate::runs::pull_of(w).map_or_else(|| refused("give the link of the pull request, or owner/repo#12"), Ok);
    let repo = |w: &str| if w.split('/').count() == 2 && !w.contains(['#', ' ', ':']) { Ok(w.to_string()) } else { refused("give the repository as owner/repo") };
    let lead = |db: &Connection| if leading(db, &who)? { Ok(()) } else { refused("only the master or the stand-in") };
    match what.iter().map(String::as_str).collect::<Vec<_>>()[..] {
        [] => out(&crate::pulls::lines(&db)?),
        ["on", r] => out(&write(&db, |db| { lead(db)?; crate::pulls::switch_repo(db, &repo(r)?, true, a.text("site")) })?),
        ["off", r] => out(&write(&db, |db| { lead(db)?; crate::pulls::switch_repo(db, &repo(r)?, false, "") })?),
        ["never", r, branch] => out(&write(&db, |db| { lead(db)?; crate::pulls::add_never(db, &repo(r)?, branch) })?),
        ["read", l, ref verdict @ ..] => {
            let (full, number) = link(l)?;
            out(&write(&db, |db| crate::pulls::read(db, &who.name, &full, number, &verdict.join(" ")))?)
        }
        ["pass", l, ref verdict @ ..] => {
            if who.role != "lead" { return refused("only a lead passes a check") }
            let (full, number) = link(l)?;
            out(&crate::pulls::pass(&db, &who.name, &full, number, &verdict.join(" "))?)
        }
        ["drop", l] => {
            let (full, number) = link(l)?;
            out(&write(&db, |db| crate::pulls::drop_entry(db, &who.name, leading(db, &who)?, &full, number))?)
        }
        [l] => {
            let (full, number) = link(l)?;
            out(&crate::pulls::submit(&db, &who.name, &full, number, &crate::pulls::Ready { head: a.text("head"), task: a.number("task").unwrap_or_default(), proof: a.text("proof"), hold: a.flag("hold") })?)
        }
        _ => refused("cowtree chat queue <link> --head <sha> --task <id> --proof \"...\""),
    }
}

fn test(a: &Args) -> Res<()> {
    let (db, what) = (connect(false)?, a.list("what"));
    let who = me(&db, &[])?;
    let number = |id: &str| id.parse::<i64>().or_else(|_| refused("give the number of the run"));
    match what.iter().map(String::as_str).collect::<Vec<_>>()[..] {
        [] => out(&crate::suite::lines(&db)?),
        ["guide"] => out(&format!("TEST.md is in the main folder of a project. Each \"## name\" with a command is a test; exit code 0 means passed. A last line like \"12 passed, 1 failed, 2 skipped\" fills the numbers.\nA new test script goes into TEST.md in the same pull request. No passwords in it. Working examples: cowtree chat test example phone <folder of the project>\n\n{}", crate::suite::GUIDE)),
        ["example", id, dir] => out(&crate::suite::copy(id, Path::new(&realpath(dir)))?),
        ["run", project, name] => {
            let said = crate::suite::start(&db, &who.name, project, name, a.list("part"), "")?;
            out(&format!("{said}\nA message comes to you when it ends. Do other work now."))
        }
        ["run", project, name, only @ ("failed" | "changed")] => {
            let said = crate::suite::start_only(&db, &who.name, project, name, only)?;
            out(&format!("{said}\nA message comes to you when it ends. Do other work now."))
        }
        ["outside", "start", project, name] => out(&crate::suite::outside_start(&db, &who.name, project, name)?.to_string()),
        ["outside", "step", id, passed, failed, of] => out(&crate::suite::outside_step(&db, &who.name, number(id)?, number(passed)?, number(failed)?, number(of)?)?),
        ["outside", "end", id, state] => out(&crate::suite::outside_end(&db, &who.name, number(id)?, state, None)?),
        ["outside", "end", id, state, log] => out(&crate::suite::outside_end(&db, &who.name, number(id)?, state, Some(Path::new(&realpath(log))))?),
        ["stop", id] => out(&crate::suite::stop(&db, &who.name, number(id)?)?),
        ["report", id] => out(&crate::suite::report_text(&db, number(id)?, false)?),
        ["report", id, "full"] => out(&crate::suite::report_text(&db, number(id)?, true)?),
        _ => refused("cowtree chat test [run <project> \"<test>\" [failed|changed] | stop <run> | report <run> [full] | guide | example <phone|two-apps|web|code> <folder>]"),
    }
}

fn claim(a: &Args) -> Res<()> {
    let (db, id) = (connect(false)?, a.id());
    let t = write(&db, |db| {
        let (who, t) = (worker(db)?, get_task(db, id)?);
        if !t.agent.is_empty() {
            return refused(format!("task {id} belongs to {}", t.agent));
        }
        db.execute("update tasks set agent=?, stage='' where id=?", params![who.name, id])?;
        log_task(db, id, &who.name, "claimed", "work starts")?;
        Ok(t)
    })?;
    out(&format!("task {id} is yours: {}", t.text))
}

fn give(a: &Args) -> Res<()> {
    let (db, id) = (connect(false)?, a.id());
    let to = write(&db, |db| {
        let (who, t) = (me(db, &["master", "lead"])?, get_task(db, id)?);
        let to = known(db, a.text("agent"))?.name;
        if t.status == "accepted" {
            return refused(format!("task {id} is accepted already"));
        }
        db.execute("update tasks set agent=?, status=case status when 'done' then 'open' else status end where id=?", params![to, id])?;
        log_task(db, id, &who.name, &format!("given to {to}"), &format!("before: {}", or(&t.agent, "nobody")))?;
        if to != who.name {
            tell(db, &who.name, &to, &format!("Task {id} is yours now: {}", t.text))?;
        }
        Ok(to)
    })?;
    out(&format!("task {id} belongs to {to}"))
}

/// Agents with open work that have not run a command for an hour: name, last seen, open tasks.
fn quiet(db: &Connection) -> Res<Vec<(String, Option<f64>, i64)>> {
    let sql = "select a.name, a.seen, count(*) n from agents a join tasks t on t.agent=a.name and t.status in ('open','back')
      where a.seen<? or a.status='removed' group by a.name";
    rows(db, sql, [now() - QUIET], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))
}

/// Lines of the work list at the start; the rest is a count.
const OWN: usize = 12;
const FREE: usize = 5;
const OTHERS: usize = 12;

fn start(a: &Args) -> Res<()> {
    let db = connect(false)?;
    let mut tool = String::new();
    let mut parts = write(&db, |db| {
        let who = me(db, &[])?;
        tool.clone_from(&who.tool);
        let (name, lead, is_master) = (&who.name, who.role != "agent", who.role == "master");
        let list = |lines: Vec<String>| lines.join("\n");
        let mut o = vec![format!("{name}{}{} ({})", if who.alias.is_empty() { "" } else { ", " }, who.alias, who.role)];
        if crate::care::stopped_at(db)?.is_some() {
            o.push("STOPPED BY THE PERSON: start nothing. Push your branch, end your turn; you get a message when work goes on.".into());
        }
        if let Some(old) = crate::care::old_program(db)? { o.push(old) }
        if let Some(until) = crate::care::limit(db, name)? {
            o.push(format!("YOU SAID: LIMIT REACHED, {until}\n  Your open work shows as \"needs an owner\". Back again? cowtree chat limit off"));
        }
        if who.alias.is_empty() {
            o.push("YOU HAVE NO FIRST NAME YET\n  Pick one that a person can say and that nobody has: cowtree chat alias <Name>".into());
        }
        let new = unread_rules(db, name)?;
        let rules = if a.flag("all") { rows(db, RULES, [], Note::from_row)? } else { new.clone() };
        if !rules.is_empty() {
            let all: Vec<_> = rules.iter().map(show_note).collect();
            o.push(format!("RULES AND DECISIONS{}: follow them\n{}", if a.flag("all") { "" } else { " NEW TO YOU" }, all.join("\n\n")));
        }
        o.push("QUEUE AND WATCH: a ready pull request goes in the queue (cowtree chat queue <link> --head <sha> --task <id> --proof \"...\"), a run goes on the watch list (cowtree chat watch <link>). One message comes back. Nobody polls GitHub.".into());
        let state = rows(db, "select * from notes where kind='state' and replaced_by is null order by topic", [], Note::from_row)?;
        if !state.is_empty() && a.flag("all") {
            o.push(format!("STATE\n{}", list(state.iter().map(|n| format!("  {}: {} ({}, {})", n.topic, short(&n.text, 140), n.author, when(Some(n.at)))).collect())));
        } else if !state.is_empty() {
            let topics: Vec<_> = state.iter().map(|n| n.topic.as_str()).collect();
            o.push(format!("STATE: {} topics ({})\n  Read one: cowtree chat memory state --topic <topic>; all: cowtree chat start --all", topics.len(), short(&topics.join(", "), 160)));
        }
        let work = rows(db, "select * from tasks where status<>'accepted' and (agent=?1 or agent='' or ?2) order by agent<>?1, id", params![name, lead], Task::from_row)?;
        let has_work = work.iter().any(|t| t.agent == *name);
        if !work.is_empty() {
            let line = |t: &Task| format!("  {} {}{} · {}: {}", t.id, if t.giver == "user" { "ORDER OF THE USER · " } else { "" }, or(&t.agent, "FREE, claim it"), t.status, short(&t.text, 140));
            let mut lines: Vec<String> = work.iter().filter(|t| t.agent == *name).take(OWN).map(line).collect();
            let own = work.iter().filter(|t| t.agent == *name).count();
            if own > OWN { lines.push(format!("  and {} more of yours: cowtree chat state", own - OWN)) }
            let free: Vec<&Task> = work.iter().filter(|t| t.agent.is_empty()).collect();
            lines.extend(free.iter().take(FREE).copied().map(line));
            if free.len() > FREE { lines.push(format!("  and {} more that are free: cowtree chat tasks", free.len() - FREE)) }
            let others = work.iter().filter(|t| t.agent != *name && !t.agent.is_empty()).count();
            if others > OTHERS { lines.push(format!("  and {others} with other agents: cowtree chat tasks")) }
            else { lines.extend(work.iter().filter(|t| t.agent != *name && !t.agent.is_empty()).map(line)) }
            o.push(format!("WORK, one task in full: cowtree chat show <id>\n{}", list(lines)));
        }
        if !lead && !has_work {
            let how = if work.is_empty() {
                let boss = standin(db)?.map_or_else(|| master_name(db), Ok)?;
                format!("Ask for work now: cowtree chat send {boss} \"I am free. What shall I do?\"")
            } else {
                "Take a free task from the list above: cowtree chat claim <id>".into()
            };
            o.push(format!("YOU HAVE NO WORK\n  {how}"));
        }
        let asked = rows(db, "select * from messages where ask=1 and closed=0 and recipient=?", [name], Msg::from_row)?;
        if !asked.is_empty() {
            o.push(format!("QUESTIONS FOR YOU\n{}", list(asked.iter().map(|m| format!("  #{} {}: {}", m.id, m.sender, short(&m.text, 140))).collect())));
        }
        if !is_master && !who.own && switch(db)?.is_some_and(|s| s.offer == *name || s.offer == "all") {
            o.push("THE MASTER DOES NOT ANSWER. Take the role now: cowtree chat takeover".into());
        }
        let away = standin(db)?;
        if away.as_ref() == Some(name) && leading(db, &who)? {
            o.push("YOU STAND IN FOR THE MASTER until it is back\n  Hand out work, check work, answer questions. You cannot invite, remove, change roles or give terminal rights.".into());
        } else if let Some(s) = away {
            o.push(format!("THE MASTER IS AWAY: {s} stands in. Write to {s}"));
        } else if !is_master && !exists(db, "select 1 from agents where role='master' and status='active' and seen>?", [now() - AWAY])? {
            o.push("THE MASTER IS AWAY and no lead is here to stand in. Go on with your open work; ask the person with: cowtree chat ask user".into());
        }
        if is_master || !has_work {
            o.push("KEEP LISTENING, so that a message or a ping wakes you\n  Run in the foreground, as the last command of your turn, and again each time it ends: cowtree chat inbox --wait 3600".into());
        }
        if lead {
            let sql = "select name from agents a where role='agent' and status='active' and seen>? and not exists
              (select 1 from tasks t where t.agent=a.name and t.status<>'accepted') order by name";
            let free = rows(db, sql, [now() - 3600.0], |r| r.get::<_, String>(0))?;
            if !free.is_empty() {
                o.push(format!("FREE AGENTS, here in the last hour and without work\n  {}\n  Give each one a task: cowtree chat task <agent> \"...\"", free.join(", ")));
            }
            let quiet = quiet(db)?;
            if !quiet.is_empty() {
                o.push(format!("QUIET WITH OPEN WORK\n{}", list(quiet.iter().map(|(n, seen, open)| format!("  {n}: {open} open, last seen {}", when(*seen))).collect())));
            }
        }
        let unread: i64 = db.query_row(&format!("select count(*) from messages m where {UNREAD}"), named_params! {":n": name, ":s": who.since}, |r| r.get(0))?;
        if unread > 0 {
            o.push(format!("{unread} new messages: cowtree chat inbox"));
        }
        for n in &new {
            db.execute("insert or ignore into acks values(?,?)", [name, &note_ref(n)])?;
        }
        count(db, name, 0, o.iter().map(|p| p.chars().count()).sum())?;
        Ok(o)
    })?;
    // After the count of what was read: it is the same text every time.
    parts.push(wake::stay_awake(&tool));
    blocks(&parts, "")
}

/// An agent that neither holds nor gave this card. The master and the leads write on every card.
fn not_mine(who: &Agent, t: &Task) -> bool {
    who.name != t.agent && who.name != t.giver && who.role == "agent"
}

fn progress(a: &Args) -> Res<()> {
    let text = body(&a.words("text"))?;
    let (db, id) = (connect(false)?, a.id());
    write(&db, |db| {
        let (who, t) = (worker(db)?, get_task(db, id)?);
        let other = not_mine(&who, &t);
        if other && who.own {
            return refused(format!("task {id} is not yours, and you are not confirmed yet"));
        }
        if t.status == "accepted" {
            return refused(format!("task {id} is accepted already"));
        }
        // A note of somebody else does not mean that the owner started.
        log_task(db, id, &who.name, if other { "note" } else { "progress" }, &text)?;
        if !other { db.execute("update tasks set stage='' where id=? and stage in ('backlog','todo')", [id])?; }
        Ok(())
    })?;
    out(&format!("noted on task {id}"))
}

fn done(a: &Args) -> Res<()> {
    let proof = body(&a.words("text"))?;
    let (db, id) = (connect(false)?, a.id());
    let checker = write(&db, |db| {
        let (who, t) = (worker(db)?, get_task(db, id)?);
        if t.agent.is_empty() && t.giver != "user" {
            return refused(format!("nobody has task {id}; take it first: cowtree chat claim {id}"));
        }
        let other = !t.agent.is_empty() && who.name != t.agent;
        if other && who.own {
            return refused(format!("task {id} is not yours, and you are not confirmed yet"));
        }
        if t.status != "open" && t.status != "back" {
            return refused(format!("task {id} is {} already", t.status));
        }
        db.execute("update tasks set agent=?, status='done', stage='' where id=?", params![if other { &t.agent } else { &who.name }, id])?;
        log_task(db, id, &who.name, "done, proof", &proof)?;
        let sql = "select name from agents where status='active' and role<>'agent' and name<>?1 and name<>?3 order by name<>?2, role<>'master'";
        let checker = one(db, sql, [&who.name, &t.giver, &t.agent], |r| r.get::<_, String>(0))?;
        if other {
            tell(db, &who.name, &t.agent, &format!("Your task {id} is reported done by {}. Proof: {proof}", who.name))?;
        }
        if let Some(g) = &checker {
            tell(db, &who.name, g, &format!("Task {id} is done, please check it. Proof: {proof}"))?;
        }
        Ok(checker)
    })?;
    out(&format!("task {id} waits for a check{}", checker.map_or(String::new(), |g| format!(" by {g}"))))
}

fn card(a: &Args) -> Res<()> {
    static LINK: LazyLock<Regex> = LazyLock::new(|| pattern(r#"^https://[^\s"<>]{1,300}$"#));
    let (db, id, stage) = (connect(false)?, a.id(), a.text("stage"));
    let new = write(&db, |db| {
        let (who, t) = (worker(db)?, get_task(db, id)?);
        // Any agent may take finished work to test it.
        let failed = stage == "failed";
        let tester = t.status == "done" && (failed || board::TEST.contains(&stage));
        let only_stage = !["title", "product", "link", "percent", "urgent"].iter().any(|k| a.flag(k));
        let other = not_mine(&who, &t);
        if other && !only_stage {
            return refused(format!("task {id} is not yours; you may move it: cowtree chat card {id} --stage <column> --note \"what you did\""));
        }
        let note = a.maybe("note").map(body).transpose()?.unwrap_or_default();
        if !note.is_empty() && stage.is_empty() {
            return refused(format!("--note goes with --stage; a note alone: cowtree chat progress {id} \"...\""));
        }
        if failed && note.is_empty() {
            return refused("a failed card needs the line of the report: --note \"...\". A fault of the test script does not move the card".to_string());
        }
        if other && !tester {
            if who.own { return refused(format!("task {id} is not yours, and you are not confirmed yet")) }
            if note.is_empty() { return refused(format!("task {id} is not yours; say what you did: --note \"...\"")) }
        }
        let mut new: Vec<(&str, String)> = vec![];
        for (k, n) in [("title", 90), ("product", 30)] {
            new.extend(a.maybe(k).map(|v| (k, short(&clean(v), n))));
        }
        if let Some(l) = a.maybe("link") {
            if !l.is_empty() && !LINK.is_match(l) {
                return refused("a link starts with https://");
            }
            new.push(("link", l.into()));
        }
        if let Some(p) = a.number("percent") {
            if !(0..=100).contains(&p) {
                return refused("percent is 0 to 100");
            }
            new.push(("percent", p.to_string()));
        }
        if let Some(u) = a.maybe("urgent") {
            new.push(("urgent", if u == "yes" { "1" } else { "" }.into()));
        }
        if let Some((_, label)) = board::STAGES.iter().find(|s| s.0 == stage) {
            if !matches!(t.status.as_str(), "open" | "back") && !tester {
                return refused(format!("task {id} is {}; its column follows from that", t.status));
            }
            new.push(("stage", stage.into()));
            if failed {
                if t.status == "done" { new.push(("status", "open".into())) }
                if other && !t.agent.is_empty() {
                    tell(db, &who.name, &t.agent, &format!("Your task {id} failed its test: {note}. Fix it, then put it back: cowtree chat card {id} --stage testing"))?;
                }
            }
            log_task(db, id, &who.name, &format!("moved to {label}"), if note.is_empty() { "on the board" } else { &note })?;
        }
        if new.is_empty() {
            return refused("nothing to change; see cowtree chat card --help");
        }
        for (k, v) in &new {
            db.execute(&format!("update tasks set {k}=? where id=?"), params![v, id])?;
        }
        Ok(new)
    })?;
    let new: Vec<_> = new.iter().map(|(k, v)| format!("{k} {}", or(v, "empty"))).collect();
    out(&format!("card {id}: {}", new.join(", ")))
}

fn reviewer(db: &Connection, t: &Task) -> Res<Agent> {
    let who = me(db, &["master", "lead"])?;
    let last = one(db, "select actor from task_log where task=? and what='done, proof' order by id desc limit 1", [t.id], |r| r.get::<_, String>(0))?;
    if who.name == t.agent || t.status == "done" && last.as_ref() == Some(&who.name) { refused("nobody checks their own work; ask the master or a lead") } else { Ok(who) }
}

fn cmd_accept(a: &Args) -> Res<()> {
    let text = body(&a.words("text"))?;
    let (db, id) = (connect(false)?, a.id());
    let (t, n) = write(&db, |db| {
        let t = get_task(db, id)?;
        let who = reviewer(db, &t)?;
        if t.status != "done" {
            return refused(format!("task {id} is not waiting for a check"));
        }
        let n = accept(db, &t, &who.name, &text)?;
        Ok((t, n))
    })?;
    out(&format!("accepted task {id}: {} +{n}", t.agent))
}

fn back(a: &Args) -> Res<()> {
    let text = body(&a.words("text"))?;
    let (db, id, lie) = (connect(false)?, a.id(), a.flag("false-proof"));
    let t = write(&db, |db| {
        let t = get_task(db, id)?;
        let who = reviewer(db, &t)?;
        if t.status != "done" && !(lie && t.status == "accepted") {
            return refused(format!("task {id} is not waiting for a check"));
        }
        db.execute("update tasks set status='back', backs=backs+1 where id=?", [id])?;
        log_task(db, id, &who.name, if lie { "sent back, false proof" } else { "sent back" }, &text)?;
        let mut cost = String::new();
        if lie {
            // Points of an earlier accept go too, or a false proof could still pay.
            let sum = "select coalesce(sum(case when points>0 or why='undo' then points else 0 end),0) from points where task=?";
            let left: i64 = db.query_row(sum, [id], |r| r.get(0))?;
            if left > 0 {
                award(db, &t.agent, -left, "undo", &text, &who.name, Some(id))?;
            }
            award(db, &t.agent, FALSE, "false", &text, &who.name, Some(id))?;
            cost = format!(", false proof, {FALSE} points");
        }
        tell(db, &who.name, &t.agent, &format!("Task {id} is sent back{cost}: {text}"))?;
        Ok(t)
    })?;
    out(&format!("sent task {id} back to {}", t.agent))
}

fn credit(a: &Args) -> Res<()> {
    let text = body(&a.words("text"))?;
    let db = connect(false)?;
    let to = write(&db, |db| {
        let who = me(db, &["master", "lead"])?;
        let to = known(db, a.text("agent"))?.name;
        if to == who.name {
            return refused("nobody gives points to themselves");
        }
        award(db, &to, HONEST, "honest", &text, &who.name, None)?;
        tell(db, &who.name, &to, &format!("+{HONEST} points: {text}"))?;
        Ok(to)
    })?;
    out(&format!("{to} +{HONEST}"))
}

fn score(_: &Args) -> Res<()> {
    let db = connect(false)?;
    me(&db, &[])?;
    let mut all: Vec<_> = scores(&db)?.into_iter().collect();
    all.sort_by(|a, b| b.1.points.cmp(&a.1.points).then(a.0.cmp(&b.0)));
    let line = |(n, s): &(String, Score)| format!("{n:<32} {:4} points · accepted first time {} · honest reports {} · false proof {}\n", s.points, s.first, s.honest, s.false_proof);
    let lines: String = all.iter().map(line).collect();
    out(&format!("{lines}\nfirst-time accept +{FIRST}, later accept +{LATER}, honest report or help +{HONEST}, false proof {FALSE} and its points back"))
}

fn whole(db: &Connection, t: &Task) -> Res<()> {
    out(&format!("task {} · {} · {} · from {} · {}\n{}", t.id, or(&t.agent, "FREE"), t.status, t.giver, when(Some(t.at)), show(&t.text)))?;
    let steps = rows(db, "select at, actor, what, text from task_log where task=? order by id", [t.id], |r| {
        Ok(format!("  {} {} · {}\n{}\n", when(r.get(0)?), r.get::<_, String>(1)?, r.get::<_, String>(2)?, show(&r.get::<_, String>(3)?)))
    })?;
    out(&steps.concat())
}

fn cmd_show(a: &Args) -> Res<()> {
    let (db, what) = (connect(false)?, a.text("what"));
    let who = me(&db, &[])?;
    if let Some(id) = what.strip_prefix(['#', 'm']) {
        let Ok(id) = id.parse() else { return refused("give the number of a message: cowtree chat show '#345'") };
        return show_all(&db, &[visible(&db, &who, id)?], "");
    }
    let Ok(id) = what.strip_prefix(['T', 't']).unwrap_or(what).parse() else { return refused("give a task or a message: cowtree chat show 12, cowtree chat show '#345'") };
    let t = get_task(&db, id)?;
    whole(&db, &t)?;
    let link: String = db.query_row("select link from tasks where id=?", [id], |r| r.get(0))?;
    if link.is_empty() { Ok(()) } else { out(&format!("  link {link}")) }
}

fn cmd_state(_: &Args) -> Res<()> {
    let db = connect(false)?;
    let who = me(&db, &[])?;
    let name = &who.name;
    let mut parts = vec![];
    let mut add = |head: &str, lines: Vec<String>| if !lines.is_empty() { parts.push(format!("{head}\n{}", lines.iter().map(|l| format!("  {l}")).collect::<Vec<_>>().join("\n"))) };
    let mut open: Vec<(String, String)> = vec![];
    for t in board::tasks(&db)?.iter().filter(|t| t["agent"] == **name && t["status"] != "accepted") {
        let s = |k: &str| t[k].as_str().unwrap_or("");
        let what = if s("title").is_empty() { s("text") } else { s("title") };
        let pull = board::state_of(&db, t["id"].as_i64().unwrap_or_default())?.map_or(String::new(), |p| format!(" · pull request: {p}"));
        open.push((s("stage").into(), format!("{} {}{pull}", t["id"], short(&clean(what), 90))));
    }
    for (stage, label) in board::STAGES {
        add(&label.to_uppercase(), open.iter().filter(|o| o.0 == stage).map(|o| o.1.clone()).collect());
    }
    add("PULL QUEUE", crate::pulls::list(&db)?.iter().filter(|q| q["agent"] == **name).map(|q| format!("{} {} {}", q["url"].as_str().unwrap_or(""), q["state"].as_str().unwrap_or(""), q["why"].as_str().unwrap_or("")).trim().into()).collect());
    add("RUNS YOU WATCH", crate::runs::list(&db)?.iter().filter(|w| w["agent"] == **name && w["ended"].is_null()).map(|w| format!("{} {}", w["id"], w["title"].as_str().unwrap_or(""))).collect());
    let asks = "select id, sender, text from messages where ask=1 and closed=0 and ";
    let line = |r: &rusqlite::Row| Ok(format!("#{} {}: {}", r.get::<_, i64>(0)?, r.get::<_, String>(1)?, short(&r.get::<_, String>(2)?, 90)));
    add("QUESTIONS FOR YOU", rows(&db, &format!("{asks} recipient=?"), [name], line)?);
    add("YOU WAIT FOR AN ANSWER", rows(&db, &format!("{asks} sender=?"), [name], line)?);
    add("LOCKS", crate::locks::list(&db)?.into_iter().filter(|l| l.split(" · ").skip(1).any(|p| p == name || p.contains(name.as_str()) && p.starts_with("then "))).collect());
    let unread: i64 = db.query_row(&format!("select count(*) from messages m where {UNREAD}"), named_params! {":n": name, ":s": who.since}, |r| r.get(0))?;
    if unread > 0 { parts.push(format!("{unread} new messages: cowtree chat inbox")) }
    out(or(&parts.join("\n"), "nothing open"))
}

fn tasks(a: &Args) -> Res<()> {
    let db = connect(false)?;
    me(&db, &[])?;
    let who = if a.text("agent").is_empty() { String::new() } else { known(&db, a.text("agent"))?.name };
    let all = rows(&db, "select * from tasks where (?1 or status<>'accepted') and (?2='' or agent=?2) order by id", params![a.flag("all"), who], Task::from_row)?;
    for t in &all { whole(&db, t)? }
    if all.is_empty() { out("no open tasks") } else { Ok(()) }
}

// --- locks, requests ---

/// The name of a shared thing, or the full path of a file or folder.
fn place(a: &Args) -> String {
    crate::locks::thing(a.text("path")).unwrap_or_else(|| realpath(&expand_user(a.text("path"))))
}

fn lock(a: &Args) -> Res<()> {
    let db = connect(false)?;
    out(&write(&db, |db| crate::locks::take(db, &worker(db)?.name, &place(a), a.number("minutes").unwrap_or(60), a.flag("line")))?)
}

fn unlock(a: &Args) -> Res<()> {
    let db = connect(false)?;
    out(&write(&db, |db| {
        let who = me(db, &[])?;
        crate::locks::free(db, &who.name, who.role == "master", &place(a))
    })?)
}

fn locks(_: &Args) -> Res<()> {
    let db = connect(false)?;
    me(&db, &[])?;
    out(or(&crate::locks::list(&db)?.join("\n"), "no locks"))
}

fn request(a: &Args) -> Res<()> {
    let text = body(&a.words("text"))?;
    let db = connect(false)?;
    let id = write(&db, |db| {
        let who = worker(db)?;
        let open = "select id, agent, what from approvals where status='open' and agent<>?";
        if let Some((id, _)) = same_open(db, open, &who.name, &text)? {
            wait_for(db, "request", id, &who.name)?;
            return Ok(id);
        }
        db.execute("insert into approvals(agent,what,at) values(?,?,?)", params![who.name, text, now()])?;
        Ok(db.last_insert_rowid())
    })?;
    out(&format!("request {id} waits for the person. Do not do it before the answer; go on with other work"))
}

fn requests(a: &Args) -> Res<()> {
    let db = connect(false)?;
    if !std::io::stdin().is_terminal() {
        me(&db, &[])?;
    }
    let all = rows(&db, "select id, agent, status, at, what from approvals where status='open' or ? order by id", [a.flag("all")], |r| {
        Ok(format!("{} · {} · {} · {}\n{}", r.get::<_, i64>(0)?, r.get::<_, String>(1)?, r.get::<_, String>(2)?, when(r.get(3)?), show(&r.get::<_, String>(4)?)))
    })?;
    out(or(&all.join("\n"), "no open requests"))
}

fn answer_request(a: &Args, status: &str) -> Res<()> {
    person()?;
    let db = connect(false)?;
    out(&write(&db, |db| decide(db, a.id(), status, ""))?)
}

fn cmd_say(a: &Args) -> Res<()> {
    person()?;
    let text = body(&a.words("text"))?;
    let db = connect(false)?;
    out(&write(&db, |db| say(db, a.text("to"), &text))?)
}

// --- files, mocks, the page ---

fn filebox(a: &Args) -> Res<()> {
    let (name, dir) = (a.text("agent"), realpath(a.text("dir")));
    check_name(name)?;
    let how = format!(
        "# Chat by files, for {name}

Write to `out.md` in this folder. Add at the end; do not change what is there.
A message starts with @ and a name at the start of a line. It runs to the next such line.

    @master The login page is ready. Proof: shots/login.png
    @user Which colour do you want for the buttons?
    @user #12 Yes, it works on the phone too.

`@user` asks the person; `@user #12` answers message 12 of the person. Messages for you come at the end of `in.md`. The same rules count for you as for every agent.
"
    );
    let db = connect(false)?;
    write(&db, |db| {
        let who = me(db, &["master"])?;
        let old = agent(db, name)?;
        if old.as_ref().is_some_and(|o| o.role != "agent") {
            return refused("a file box is for an agent, not for the master or a lead");
        }
        fs::create_dir_all(&dir).map_err(|e| os_error(e, &dir))?;
        for (f, text) in [("HOW.md", how.as_str()), ("out.md", ""), ("in.md", "")] {
            let f = Path::new(&dir).join(f);
            if !f.exists() {
                fs::write(&f, text).map_err(|e| os_error(e, &f.to_string_lossy()))?;
            }
        }
        match old {
            None => db.execute("insert into agents(name,role,tool,status,since) values(?,'agent','files','active',?)", params![name, top_id(db)?])?,
            Some(_) => db.execute("update agents set status='active' where name=?", [name])?,
        };
        let at = fs::metadata(Path::new(&dir).join("out.md"))?.len();
        set_option(db, &format!("filebox:{name}"), &dumps(&json!({"dir": dir, "at": at})))?;
        event(db, &who.name, "file box", name)
    })?;
    out(&format!("{name} talks by files in {dir}\n  it writes to out.md and reads in.md; HOW.md tells it how\n  whoever can write that folder speaks as {name}. The page must run: cowtree chat page"))
}

fn mock(a: &Args) -> Res<()> {
    if a.text("file") == "status" && !Path::new("status").is_file() {
        let db = connect(false)?;
        me(&db, &[])?;
        let Ok(id) = a.words("title").trim().parse::<i64>() else { return refused("name the mock by its number: cowtree chat mock status 3") };
        return out(&crate::mocks::status(&db, id)?);
    }
    if a.text("file") == "changing" && !Path::new("changing").is_file() {
        let words = a.words("title");
        let (id, note) = words.trim().split_once(' ').unwrap_or((words.trim(), ""));
        let Ok(id) = id.parse::<i64>() else { return refused("name the mock by its number: cowtree chat mock changing 3 \"bigger buttons\"") };
        let (db, note) = (connect(false)?, body(note)?);
        return out(&write(&db, |db| crate::mocks::changing(db, &worker(db)?.name, id, &note))?);
    }
    let path = realpath(a.text("file"));
    let low = path.to_lowercase();
    if !Path::new(&path).is_file() || !MOCK_FILES.iter().any(|e| low.ends_with(e)) {
        return refused(format!("a mock is a file that exists and ends in {}", MOCK_FILES.join(", ")));
    }
    if Path::new(&path).parent().is_none_or(|d| d == Path::new("/") || d == Path::new(&expand_user("~"))) {
        return refused("put the mock in a folder of its own; the page serves the files beside it");
    }
    let title = short(&body(&a.words("title"))?, 80);
    let db = connect(false)?;
    let (id, again) = write(&db, |db| {
        let who = worker(db)?;
        let old = one(db, "select id from mocks where agent=? and path=?", [&who.name, &path], |r| r.get::<_, i64>(0))?;
        let id = match old {
            Some(id) => {
                db.execute("update mocks set title=?, status='open', version=version+1, at=? where id=?", params![title, now(), id])?;
                id
            }
            None => {
                db.execute("insert into mocks(agent,title,path,token,at) values(?,?,?,?,?)", params![who.name, title, path, token_urlsafe(24), now()])?;
                db.last_insert_rowid()
            }
        };
        event(db, &who.name, "mock", &format!("mock {id}"))?;
        Ok((id, old.is_some()))
    })?;
    out(&format!("mock {id} is on the page of the person{}. The answer comes to your inbox. Go on with other work", if again { ", as a new version" } else { "" }))
}

fn mocks(_: &Args) -> Res<()> {
    let db = connect(false)?;
    me(&db, &[])?;
    let all = rows(&db, "select id, status, version, agent, at, title, path from mocks order by id", [], |r| {
        let text = |i| r.get::<_, String>(i);
        Ok(format!("mock {} · {} · version {} · {} · {}\n  | {}\n  | {}", r.get::<_, i64>(0)?, text(1)?, r.get::<_, i64>(2)?, text(3)?, when(r.get(4)?), text(5)?, text(6)?))
    })?;
    out(or(&all.join("\n"), "no mocks"))
}

fn page(a: &Args) -> Res<()> {
    let db = connect(false)?;
    if !is_terminal() {
        me(&db, &["master", "lead"])?;
    }
    if a.flag("stop") {
        web::stop(&db)?;
        return out("the page is off");
    }
    for (key, name) in [("todo_dir", "todo"), ("tests_dir", "tests"), ("projects_dir", "projects")] {
        let Some(v) = a.maybe(name) else { continue };
        let dir = expand_user(v);
        if !v.is_empty() && !Path::new(&dir).is_dir() {
            return refused(format!("no folder {v}"));
        }
        set_option(&db, key, &if v.is_empty() { String::new() } else { realpath(&dir) })?;
    }
    let port = match a.number("port").filter(|p| *p != 0) {
        None => None,
        Some(p) => match u16::try_from(p) {
            Ok(p) => Some(p),
            Err(_) => return refused("a port is 1 to 65535"),
        },
    };
    let url = web::start(&db, port)?;
    out(&format!("{url}\nIt runs until: cowtree chat page --stop. Only this machine reaches it. The person sets a PIN at the first visit"))?;
    if a.flag("open") {
        let tool = if cfg!(target_os = "macos") { "open" } else { "xdg-open" };
        Command::new(tool).arg(&url).stdin(Stdio::null()).status().map_err(|e| os_error(e, tool))?;
    }
    Ok(())
}

// --- who is here ---

fn cmd_usage(_: &Args) -> Res<()> {
    let db = connect(false)?;
    me(&db, &[])?;
    let all = rows(&db, "select agent, wrote, read from usage order by wrote+read desc", [], |r| {
        Ok(format!("\n{:<32} wrote {:7} tokens · read {:7} tokens", r.get::<_, String>(0)?, r.get::<_, i64>(1)? / 4, r.get::<_, i64>(2)? / 4))
    })?;
    out(&format!("about 4 characters are 1 token{}", all.concat()))
}

fn agents(_: &Args) -> Res<()> {
    let db = connect(false)?;
    me(&db, &[])?;
    let late: HashSet<String> = quiet(&db)?.into_iter().map(|q| q.0).collect();
    let all = rows(&db, "select * from agents order by role<>'master', role<>'lead', name", [], Agent::from_row)?;
    let line = |a: &Agent| {
        let quiet = if late.contains(&a.name) { " · QUIET with open work" } else { "" };
        format!("{:<32} {:<12} {:<7} {:<8} {:<12} {:<9} last seen {}{quiet}", a.name, or(&a.alias, "-"), a.role, a.status, or(&a.tool, "-"), or(&a.grants, "-"), when(a.seen))
    };
    out(&all.iter().map(line).collect::<Vec<_>>().join("\n"))
}

fn events(a: &Args) -> Res<()> {
    let db = connect(false)?;
    write(&db, |db| if leading(db, &me(db, &[])?)? { Ok(()) } else { refused("only master, or its stand-in, reads the events") })?;
    let all = rows(&db, "select at, actor, action, target from (select * from events order by id desc limit ?) order by id", [a.limit(50)], |r| {
        Ok(format!("{}  {}  {}  {}", when(r.get(0)?), r.get::<_, String>(1)?, r.get::<_, String>(2)?, r.get::<_, String>(3)?))
    })?;
    if all.is_empty() { Ok(()) } else { out(&all.join("\n")) }
}

fn whoami(_: &Args) -> Res<()> {
    let w = me(&connect(false)?, &[])?;
    out(&format!("{} ({}) · hub {}", w.name, w.role, hub_dir().display()))
}
