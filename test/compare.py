#!/usr/bin/env python3
"""Developer tool: the same commands on the Python version and on this one; every difference is shown.

test/compare.py [--self] [-k GROUP] [--all]    (--self: Python against Python, must give zero)
"""
import argparse, collections, concurrent.futures, datetime, difflib, http.client, json, os, pty, re, select, shutil, socket, sqlite3, subprocess, sys, tempfile, time

REPO = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
REF = "5eb43e1"
SESSIONS = {"M": "M", "A": "A", "A2": "A2", "B": "B", "C": "C", "X": "X", "L": "L"}
GROUPS = {}


# --- steps ---

def c(who, *args, **kw):
    """One chat command of session `who` (None: a session without any identity)."""
    return dict(kind="chat", who=who, args=list(args), **kw)


def sql(statement): return dict(kind="sql", statement=statement)
def put(path, text): return dict(kind="put", path=path, text=text)
def get(path, **kw): return dict(kind="http", method="GET", path=path, body=None, **kw)
def post(path, body, **kw): return dict(kind="http", method="POST", path=path, body=body, **kw)
def nap(seconds): return dict(kind="nap", seconds=seconds)
def tick(): return dict(kind="tick")
def sweep(*skip): return dict(kind="sweep", skip=list(skip))
def mcp(who, *lines): return dict(kind="mcp", who=who, lines=list(lines))


SWITCH = dict(kind="switch")
CODE = r"cti_[0-9a-f]+"


def group(fn):
    GROUPS[fn.__name__] = fn
    return fn


def add(name, who, *invite):
    return [c("M", "invite", name, *invite, save={name: CODE}), c(who, "join", "{%s}" % name), c(who, "start")]


def hub(*agents):
    out = [c("M", "init", "boss", "--tool", "claude")]
    for who, name, *rest in agents:
        out += add(name, who, *rest)
    return out


A, B, C, L = ("A", "alice"), ("B", "bob"), ("C", "carol"), ("L", "lena", "--role", "lead")


def age(name, seconds): return sql("update agents set seen=unixepoch()-%d where name='%s'" % (seconds, name))


# --- the commands ---

@group
def identity():
    no_hub = [c("A", x, *a) for x, a in (("inbox", []), ("whoami", []), ("start", []), ("send", ["bob", "hi"]), ("join", ["cti_00"]), ("invite", ["a1"]), ("agents", []), ("page", []))]
    return no_hub + [
        c("M", "init", "user"), c("M", "init", "Bad Name"), c("M", "init", "x"), c("M", "init", "boss", "--tool", "claude"), c("M", "init", "other"), c("M", "whoami"),
        c("X", "whoami"), c("X", "inbox"), c(None, "whoami"),
        c("M", "invite", "user"), c("M", "invite", "all"), c("M", "invite", "Bad Name"), c("M", "invite", "boss"), c("M", "invite", "master"), c("M", "invite", "a" * 33),
        c("M", "invite", "alice", "--tool", "codex", save={"a": CODE}), c("M", "invite", "bob", "--role", "lead", save={"b": CODE}), c("M", "invite", "zed", "--role", "master"),
        c("A", "join", "cti_00000000000000000000000000000000"), c("A", "join", "{a}"), c("B", "join", "  {b}  "), c("X", "join", "{a}"), c("A", "join", "{b}"),
        c("A", "whoami"), c("B", "whoami"), c("M", "agents"), c("A", "agents"), c("A", "invite", "eve"), c("B", "remove", "alice"), c("B", "role", "alice", "lead"),
        c("A", "handover", "bob"), c("B", "events"), c("A", "import", "{D}/none"),
        c("M", "invite", "alice", save={"a2": CODE}), SWITCH, c("A2", "join", "{a2}"), c("A", "send", "bob", "old key"), c("A2", "whoami"),
        c("A2", "alias", "x y"), c("A2", "alias", "user"), c("A2", "alias", "User"), c("A2", "alias", "All"), c("A2", "alias", "A"), c("A2", "alias", "Mara"), c("B", "alias", "Mara"), c("B", "alias", "Alice"),
        c("M", "invite", "mara"), c("A2", "agents"),
        c("M", "invite", "dave", save={"d": CODE}), c(None, "join", "{d}", save={"k": r"ctk_[0-9a-f]+"}), c(None, "whoami", env={"COWTREE_CHAT_KEY": " {k} "}),
        c("X", "whoami", env={"COWTREE_CHAT_KEY": "ctk_wrong"}), c("X", "send", "bob", "hi", env={"COWTREE_CHAT_KEY": "ctk_wrong"}),
        c("M", "invite", "eve", save={"e": CODE}), c("M", "remove", "eve"), c("C", "join", "{e}"), c("M", "remove", "eve"), c("M", "remove", "nobody"), c("M", "remove", "boss"),
        c("M", "remove", "dave"), c(None, "inbox", env={"COWTREE_CHAT_KEY": "{k}"}), c("M", "send", "dave", "hi"), c("M", "role", "dave", "lead"),
        c("M", "invite", "dave", save={"d2": CODE}), sql("update invites set expires=unixepoch()-1 where used=0"), c("C", "join", "{d2}"),
        c("M", "role", "boss", "agent"), c("M", "role", "nobody", "agent"), c("M", "role", "alice", "lead"), c("M", "role", "alice", "agent"), c("M", "role", "alice", "king"),
        c("M", "handover", "nobody"), c("M", "handover", "boss"), c("M", "handover", "eve"), c("M", "handover", "bob"),
        c("B", "whoami"), c("M", "whoami"), c("M", "invite", "zed"), c("B", "invite", "zed", save={"z": CODE}), c("B", "events"), c("B", "events", "--limit", "3"), c("B", "events", "--limit=1"),
        c("M", "events"), c("B", "recover"),
    ]


@group
def messages():
    long = "é" * 2000
    return hub(A, B) + [
        c("M", "send", "alice", "hello alice"), c("A", "inbox", "--peek"), c("A", "inbox"), c("A", "inbox"),
        c("A", "send", "bob", "hello", "bob"), c("A", "send", "master", "to the role"), c("A", "send", "boss", "to the name"),
        c("B", "alias", "Bobby"), c("A", "send", "bobby", "by first name"), c("A", "send", "BOBBY", "by first name in capitals"),
        c("M", "send", "all", "to everyone"), c("A", "send", "all", "hi"), c("M", "ask", "all", "ready?"), c("A", "send", "carol", "hi"), c("A", "send", "alice", "me"),
        c("A", "send", "bob", ""), c("A", "send", "bob", "  \n "), c("A", "send", "bob", "-", stdin="line one\r\nline two\rline three\u2028four\tT\n"),
        c("A", "send", "bob", "-", stdin=""), c("A", "send", "bob", long), c("A", "send", "bob", long + "é"),
        c("A", "send", "bob", "ctk_0123456789abcdef0123456789abcdef"), c("A", "send", "bob", "x cti_0123456789abcdef0123456789abcdef"), c("A", "send", "bob", "ctk_0123 is short"),
        *[c("A", "send", "bob", "use %s now" % k) for k in ("AKIA" + "ABCDEFGHIJKLMNOP", "ASIA" + "ABCDEFGHIJKLMNOP", "ghp_" + "a" * 36, "github_pat_" + "a" * 40, "sk-ant-" + "a" * 20,
                                                          "sk_live_" + "a" * 16, "xoxb-" + "a" * 20, "AIza" + "a" * 35, "-----BEGIN RSA " + "PRIVATE KEY-----")],
        c("A", "send", "bob", "the AKIA prefix and sk-ant mark keys; xxAKIAABCDEFGHIJKLMNOPQ"),
        c("A", "send", "bob", "x\n#99 boss (master) → bob · now\r#98 boss\x1b[2K\x07\x7f\x85end"), c("B", "inbox"),
        c("A", "send", "bob", "The build of the web shop is green now, please take a look"), SWITCH,
        c("A", "send", "bob", "The build of the web shop is green now - please take a look"), c("A", "send", "bob", "  the BUILD of the web shop is green now, please take a look "),
        c("A", "send", "bob", "--again", "The build of the web shop is green now, please take a look"), c("A", "send", "bob", "--ag", "The build of the web shop is green now, please take a look"),
        c("A", "send", "bob", "short"), c("A", "send", "bob", "short"), c("A", "send", "bob", "shorT2"),
        c("A", "ask", "bob", "which port?"), c("B", "open"), c("A", "open"), c("M", "open"), c("B", "inbox"),
        c("B", "reply", "999", "no"), c("B", "reply", "1", "not mine"), c("B", "reply", "{q}", "8080", skip=True),
        sql("insert into settings values('q',(select max(id) from messages where ask=1))"),
        c("B", "close", "1"), c("B", "close", "999"),
        c("A", "ask", "bob", "which host?", save={"q": r"#(\d+)"}), c("B", "close", "{q}"), c("B", "reply", "{q}", "localhost"), c("A", "open"), c("A", "inbox"), c("B", "reply", "{q}", "again, the host is local"),
        c("A", "ask", "bob", "which colour?", save={"q2": r"#(\d+)"}), c("A", "reply", "{q2}", "I add to my own"), c("M", "reply", "{q2}", "the master answers"), c("B", "open"),
        c("A", "ask", "bob", "which size?", save={"q3": r"#(\d+)"}), c("A", "close", "{q3}"), c("A", "close", "{q3}"),
        c("A", "ask", "bob", "which day?", save={"q4": r"#(\d+)"}), c("M", "close", "{q4}"), c("A", "reply", "all", "x"),
        c("M", "send", "all", "once more to everyone"), c("A", "reply", "{q}", "-", stdin="from stdin"),
        c("M", "send", "bob", "secret plan"), c("A", "log"), c("A", "log", "--limit", "2"), c("A", "search", "secret", "plan"), c("M", "log", "--limit", "3"), c("M", "log", "--agent", "alice", "--limit", "4"),
        c("M", "log", "--agent", "user"), c("M", "log", "--agent", "Bobby", "--limit", "2"), c("M", "log", "--agent", "nobody"),
        c("A", "reply", "{secret}", "hi", skip=True), c("B", "inbox", "--limit", "2"), c("B", "inbox", "--lim", "100"), c("B", "inbox", "--wait", "0.3"),
        c("A", "ask", "bob", "still there?"), c("B", "inbox"), sql("update messages set at=at-7200 where ask=1"), c("B", "inbox"), age("bob", 7200), c("M", "start"), c("M", "agents"),
        c("A", "usage"), c("M", "usage"),
        c("A", "send"), c("A", "send", "bob"), c("A", "reply", "abc", "x"), c("A", "reply", "1"), c("A", "close"), c("A", "inbox", "--wait", "soon"), c("A", "inbox", "--limit", "x"),
        c("A", "inbox", "--nothing"), c("A", "nonsense"), c("A"), c("A", "log", "--agent"), c("A", "whoami", "extra"),
    ]


@group
def person():
    say = lambda *a: c(None, "say", *a, tty=True)
    return hub(A, B) + [
        c("A", "send", "user", "hello"), c("A", "ask", "user", "Which colour?", "--option", "a", "--option", "a"), c("A", "ask", "user", "x?", "--option", ""),
        c("A", "ask", "user", "x?", *[a for i in "12345" for a in ("--option", i)]), c("A", "ask", "boss", "x?", "--option", "a"), c("A", "send", "boss", "x", "--option", "a"),
        c("A", "ask", "user", "Which colour?", "--option", "Green", "--option", "Blü " + "long " * 20, save={"q": r"#(\d+)"}), c("A", "ask", "user", "Which colour?"), c("M", "ask", "user", "Which colour?"),
        c("A", "ask", "user", "Which font?", "--option=Roboto"), c("A", "open"), c("A", "start"), c("A", "log"),
        say("alice", "hi"), say("all", "to all of you"), say("nobody", "x"), say("alice", ""), say("alice", "-", "x"), c("A", "say", "alice", "no terminal"), c(None, "say", "alice", "no terminal"),
        c("A", "inbox"), c("A", "log", "--limit", "3"), SWITCH,
        sql("insert or ignore into settings values('w',1)"),
        c("A", "ask", "user", "Where?", save={"q5": r"#(\d+)"}),
        say("alice", "do you work?"), c("M", "log", "--agent", "alice", "--limit", "1", save={"p": r"^#(\d+)"}),
        c("A", "reply", "{p}", "Yes, look at the login page"), c("A", "reply", "{p}", "Yes, look at the login page"), c("A", "reply", "{p}", "It is live"), c("A", "reply", "{p}", "Tested on a phone"), c("A", "reply", "{p}", "One more"),
        c("A", "reply", "{q5}", "to myself"),
        say("all", "who is there?"), c("M", "log", "--limit", "1", save={"pa": r"^#(\d+)"}), c("A", "reply", "{pa}", "me"), c("M", "reply", "{pa}", "all are here"),
        c("A", "request", "delete the old app"), c("A", "request", "-", stdin="push to main\nnow"), c("A", "request", ""), c("M", "requests"), c("X", "requests"), c(None, "requests", tty=True),
        c("M", "approve", "1"), c("M", "deny", "1"), c(None, "approve", "1"),
        c(None, "approve", "1", tty=True), c(None, "approve", "1", tty=True), c(None, "deny", "2", tty=True), c(None, "deny", "99", tty=True), c(None, "approve", "x", tty=True),
        c("M", "requests"), c("M", "requests", "--all"), c("A", "inbox"),
        c("A", "page"), c("B", "page", "--stop"), c("M", "page", "--todo", "{D}/none"), c("M", "page", "--tests", "{D}/none"), c("M", "page", "--port", "x"), c("M", "page", "--stop"),
        c("X", "recover"), c(None, "recover"),
        c(None, "recover", tty=True, expect=("go on: ", "wrong\n")), c(None, "recover", tty=True, expect=("go on: ", "boss\n"), save={"r": CODE}), c("M", "whoami"), c("C", "join", "{r}"), c("C", "whoami"), c("M", "events", skip=True),
    ]


@group
def memory():
    old = "# Old board\n\n- 1 Dec: the pilot team\n  uses blue\n- 2 Dec: other 100% row\n| a | b |\n1. first é\n\n\nlast " + "x" * 1600 + "\r\n* star\r\n"
    return hub(A, L) + [
        c("A", "remember", "decision", "ports", "use 8080"), c("A", "remember", "rule", "ports", "use 8080"), c("A", "remember", "gossip", "x", "y"), c("A", "remember", "learning", "", "y"),
        c("A", "remember", "learning", "  \n ", "y"), c("A", "remember", "learning", "x"), c("A", "remember", "learning", "x", ""), c("A", "remember", "learning"),
        c("L", "remember", "decision", "ports", "use", "8080"), c("A", "remember", "learning", "ports", "8080 is taken on the mac"), c("A", "remember", "learning", "ports", "8080 is taken on the mac"),
        c("A", "remember", "learning", "ports", "x", "--replaces", "1"), c("A", "remember", "learning", "ports", "x", "--replaces", "99"), c("A", "remember", "state", "ports", "x", "--replaces", "2"),
        c("M", "remember", "decision", "ports", "use 9090", "--replaces", "1"), c("M", "remember", "decision", "ports", "use 9091", "--replaces", "1"),
        c("A", "send", "lena", "hi"), c("A", "task", "alice", "x"), c("A", "start"), c("A", "start"), c("A", "start", "--all"), c("A", "send", "lena", "hi"),
        put("RULES.md", "be kind\n"), c("M", "remember", "rule", "house", "--file", "{D}/RULES.md"), c("M", "remember", "rule", "house2", "read it", "--file", "{D}/none"),
        c("M", "remember", "learning", "house", "--file", "{D}/RULES.md"), c("A", "start"), c("A", "send", "lena", "I read the file"), put("RULES.md", "be kind\nbe brief\n"),
        c("A", "send", "lena", "hi 2"), c("A", "start"), sql("select 1"), c("A", "send", "lena", "hi 3"),
        SWITCH,
        c("A", "remember", "state", "shop", "half moved"), c("L", "remember", "state", "SHOP", "all moved é " + "long " * 40), c("A", "remember", "learning", "mine", "first"), c("A", "remember", "learning", "mine", "second", "--replaces", "{n}", skip=True),
        c("A", "remember", "learning", "esc", "50% of a_b \\ done"), c("M", "start"), c("A", "start"),
        c("A", "memory"), c("A", "memory", "--all"), c("A", "memory", "learning"), c("A", "memory", "rule", "--all"), c("A", "memory", "state", "--topic", "sho"), c("A", "memory", "--topic", "none"),
        c("A", "memory", "learning", "--topic", "none"), c("A", "memory", "--topic", "%"), c("A", "memory", "--topic", "_"), c("A", "memory", "gossip"),
        c("A", "search", "8080", "taken"), c("A", "search", "8080 taken"), c("A", "search", "x%y"), c("A", "search", "a_b"), c("A", "search", "\\"), c("A", "search", " "), c("A", "search"),
        c("A", "search", "use", "--limit", "1"), c("A", "search", "MOVED"),
        put("old.md", old), c("A", "import", "{D}/old.md"), c("M", "import", "{D}/none"), c("M", "import", "{D}"), c("M", "import", "{D}/old.md"), c("M", "import", "{D}/old.md"),
        c("A", "search", "pilot", "blue"), c("A", "search", "x%y"), c("A", "search", "100%"), c("A", "search", "last"), c("A", "search", "row", "--limit", "10"),
    ]


@group
def tasks():
    return hub(A, B, L) + [
        c("M", "switch", "off"), c("A", "task", "bob", "x"), c("M", "task", "nobody", "x"), c("M", "task", "alice", ""), c("M", "task", "alice"),
        c("M", "task", "alice", "fix the login"), c("A", "inbox"), c("A", "task", "alice", "own small work"), c("M", "task", "master", "my own"),
        c("A", "progress", "1", "found the cause; next: the fix"), c("B", "progress", "1", "x"), c("A", "progress", "99", "x"),
        c("B", "done", "1", "x"), c("M", "accept", "1", "ok"), c("A", "done", "1"), c("A", "done", "99", "x"), c("A", "done", "x", "y"),
        c("A", "done", "1", "12 of 12 tests pass"), c("A", "done", "1", "again"), c("M", "inbox"),
        c("A", "accept", "1", "looks good"), c("A", "back", "1", "no"), c("M", "accept", "1", "ran the tests"), c("M", "accept", "1", "twice"), c("A", "progress", "1", "late"), c("M", "score"),
        c("M", "back", "1", "not now"), c("M", "back", "1", "the tests never ran", "--false-proof"), c("M", "score"), c("A", "done", "1", "real run: 12 of 12"), c("L", "accept", "1", "ran it"), c("M", "score"),
        c("M", "back", "1", "false again", "--false-proof"), c("M", "score"), SWITCH, c("A", "done", "1", "once more"), c("M", "back", "1", "still broken"), c("A", "done", "1", "fixed"), c("M", "back", "1", "false", "--false-proof"),
        c("L", "task", "lena", "lead work"), c("L", "done", "4", "p"), c("L", "accept", "4", "ok"), c("M", "credit", "lena", "x"), c("L", "credit", "lena", "x"), c("A", "credit", "bob", "x"),
        c("M", "credit", "nobody", "x"), c("M", "credit", "alice", "told us about a fault of its own"), c("A", "score"),
        c("A", "order", "move all functions of the old app, then delete it"), c("B", "order", "move all functions of the old app, then delete it"), c("B", "order", "--again", "move all functions of the old app, then delete it"),
        c("A", "order", ""), c("M", "start"), c("A", "start"),
        c("A", "claim", "5"), c("B", "claim", "5"), c("A", "claim", "99"), c("B", "done", "6", "p"), c("B", "claim", "6"),
        c("A", "give", "5", "bob"), c("M", "give", "99", "bob"), c("M", "give", "5", "nobody"), c("M", "give", "4", "bob"), c("M", "give", "5", "alice"), c("M", "give", "5", "master"), c("L", "give", "2", "bob"),
        c("A", "tasks"), c("A", "tasks", "--all"), c("A", "tasks", "--agent", "alice"), c("A", "tasks", "--agent", "nobody"), c("A", "tasks", "--agent", "bob", "--all"),
        c("A", "card", "2"), c("A", "card", "2", "--stage", "done"), c("B", "card", "3", "--title", "x"), c("A", "card", "99", "--title", "x"),
        c("M", "give", "2", "alice"),
        c("A", "card", "2", "--stage", "mocking", "--title", "Fleet page é " + "long " * 30, "--product", "Fittaa and a very long product name here", "--link", "https://github.com/x/y/pull/7", "--percent", "40", "--urgent", "yes"),
        c("A", "card", "2", "--link", "javascript:alert(1)"), c("A", "card", "2", "--link", "https://a b"), c("A", "card", "2", "--link", ""), c("A", "card", "2", "--percent", "101"), c("A", "card", "2", "--percent", "-1"),
        c("A", "card", "2", "--percent", "x"), c("A", "card", "2", "--urgent", "no"), c("A", "card", "2", "--urgent", "maybe"), c("A", "card", "2", "--stage", "nowhere"), c("A", "card", "2", "--title", "", "--product", ""),
        c("A", "done", "2", "proof: shot.png"), c("A", "card", "2", "--stage", "progress"), c("B", "card", "2", "--stage", "testing", "--title", "Mine"), c("B", "card", "2", "--stage", "testing"), c("A", "card", "2", "--stage", "needtest"), c("B", "card", "2", "--stage", "blocked"),
        sql("select 1"), age("alice", 7200), c("M", "start"), c("M", "agents"), c("B", "start"),
        c("M", "deputies"), c("M", "deputies", "alice"), c("M", "deputies", "nobody"), c("A", "deputies", "lena"), c("M", "deputies", "lena"), c("A", "deputies"), c("L", "send", "all", "hello all"), c("L", "events"),
        c("L", "start"), age("boss", 3000), c("A", "deputies"), c("L", "start"), c("L", "send", "all", "I lead for now"), c("L", "events", "--limit", "4"), c("L", "invite", "zed"), c("L", "role", "alice", "lead"), c("L", "grant", "alice", "terminal"),
        c("A", "start"), c("A", "send", "boss", "are you there"), c("A", "events"), c("L", "give", "3", "bob"), c("M", "inbox"), c("L", "send", "all", "again, after the master is back"),
        age("boss", 3000), age("lena", 3000), c("A", "start"), c("A", "send", "boss", "anybody?"),
    ]


@group
def locks():
    return hub(A, B) + [
        c("A", "locks"), c("A", "lock", "{D}/src"), c("B", "lock", "{D}/src/a.txt"), c("B", "lock", "{D}"), c("B", "lock", "{D}/src"), c("B", "lock", "{D}/srcx"),
        c("B", "unlock", "{D}/src"), c("B", "unlock", "{D}/none"), c("A", "locks"), SWITCH, c("A", "lock", "{D}/src", "--minutes", "5"), c("A", "unlock", "{D}/src/"),
        c("B", "lock", "{D}/src/a.txt"), c("M", "unlock", "{D}/src/a.txt"), c("A", "lock", "rel/../rel/x"), c("A", "lock", "~/no-such-dir-compare"), c("A", "locks"), c("A", "unlock", "rel/x"),
        sql("update locks set until=unixepoch()-5"), c("B", "locks"), c("B", "lock", "{D}/src"), c("B", "lock", "/"), c("A", "lock"), c("A", "lock", "x", "--minutes", "ten"), c("A", "unlock"), c("X", "locks"),
        c("A", "lock", "{D}/späce dir", "--minutes", "0"), c("A", "locks"),
    ]


def turn(session, age_, model, stop, error=False):
    at = (datetime.datetime.now(datetime.timezone.utc) - datetime.timedelta(seconds=age_)).isoformat().replace("+00:00", "Z")
    return put("claude/projects/p/%s.jsonl" % session, json.dumps({"type": "assistant", "timestamp": at, "isApiErrorMessage": error, "message": {"model": model, "stop_reason": stop}}) + "\n")


@group
def switching():
    # a slow machine must not add a ping of its own between two steps
    hold = sql("update settings set value=json_set(value,'$.at',unixepoch()) where key='switch' and value<>''")
    seen = [age("alice", 10), age("bob", 10), age("carol", 10)]
    step = [sql("update settings set value=json_set(value,'$.at',json_extract(value,'$.at')-100) where key='switch' and value<>''"), tick()]
    steps = hub(A, B, C) + [
        c("A", "model", "claude-sonnet-5-6"), c("B", "model", "claude-opus-5-6"), c("C", "model", "claude-opus-4-1 " + "é" * 60), c("C", "model", "claude-opus-4-1"), c("A", "model"), c("X", "model", "x"),
        c("A", "switch"), c("A", "switch", "off"), c("A", "switch", "--ranks", "a,b"), c("M", "switch", "maybe"), c("M", "switch", "--ranks", "Sonnet,opus"), c("A", "switch"), c("M", "switch", "--ranks", "x"), c("M", "switch", "--ranks", "fable,opus sonnet"), c("M", "switch", "--ranks", "fable,opus,sonnet,haiku"),
        c("B", "takeover"), c("M", "takeover"), c("M", "task", "carol", "long work"), tick(), age("boss", 400), tick(), c("B", "switch"), c("B", "takeover"), c("M", "whoami"), tick(),
        c("M", "task", "boss", "own work"), c("M", "done", "2", "proof"), age("boss", 400), *seen, tick(), tick(),
        c("A", "send", "master", "are you there"), tick(), *step, *step, *step, *step, c("B", "takeover"), SWITCH, *step, c("B", "inbox"), c("B", "start"), c("A", "takeover"), *step, c("B", "takeover"), *step, c("A", "takeover"), *step, c("B", "inbox"),
        c("B", "takeover"), c("B", "takeover"), c("A", "takeover"), c("B", "whoami"), c("M", "whoami"), c("B", "inbox"), c("A", "inbox"), c("A", "send", "master", "hello new master"),
        c("B", "switch", "off"), age("bob", 4000), tick(), c("B", "switch", "on"), c("B", "switch"),
        # a Claude Code session: its own log is the sign of life
        sql("update agents set session='11111111-aaaa', seen=unixepoch()-400 where name='bob'"), c("A", "send", "master", "new question of today"), turn("11111111-aaaa", 5, "claude-opus-5-6", "end_turn"), tick(),
        turn("11111111-aaaa", 600, "claude-opus-5-6", "tool_use"), sql("delete from settings where key='switch'"), tick(), turn("11111111-aaaa", 1, "<synthetic>", "stop_sequence", True), age("alice", 10), tick(), c("A", "switch"),
    ]
    out = []
    for s in steps:
        out += [hold, s] if s["kind"] == "chat" and s["args"][0] != "takeover" else [s]
    return out


@group
def idle():
    hubs = hub(*[(("i%d" % n), "idle%d" % n) for n in range(1, 7)])
    old = [age("idle%d" % n, 90000) for n in range(1, 7)] + [sql("insert or replace into settings values('idle_at',unixepoch())"), sql("insert or replace into settings values('idle_from','0')")]
    return hubs + [
        c("M", "role", "idle6", "lead"), c("i2", "task", "idle2", "has work"), c("i3", "lock", "/tmp/idle-x"), sql("update locks set until=unixepoch()+9999999"), c("i4", "ask", "boss", "which one?"),
        c("i1", "idle", "5"), c("M", "idle", "0"), c("M", "idle", "soon"), c("M", "idle", "721"), c("M", "idle", "-1"), c("M", "idle", "off"), c("i1", "idle"), c("M", "idle", "720"), c("M", "idle", "24"), c("M", "idle"),
        *old, sql("insert or replace into settings values('idle_at',unixepoch()-5000)"), sweep(), *old, c("M", "idle", "off"), sweep(), c("M", "idle", "30"), sweep(), c("M", "idle", "24"), *old, SWITCH, c("M", "idle"), sweep("idle5"),
        c("i1", "inbox"), c("M", "inbox"), c("M", "invite", "idle1", save={"i": CODE}), c("i1", "join", "{i}"), c("i1", "whoami"), sweep("idle5"),
        age("idle2", 262800), age("idle4", 262800), age("idle6", 262800), c("M", "invite", "nobody1"), c("M", "invite", "nobody2"), sql("update invites set expires=unixepoch()-90000 where name='nobody1'"),
        sweep("idle5", "idle4"), c("M", "inbox"), c("M", "tasks"), c("M", "agents"),
    ]


@group
def grants():
    return hub(A, B) + [
        c("A", "grant", "bob", "terminal"), c("M", "grant", "nobody", "terminal"), c("M", "grant", "alice", "root"), c("M", "grant", "alice"), c("M", "grant", "alice", "terminal"), c("M", "grant", "alice", "terminal"), SWITCH,
        c("M", "agents"), c("M", "revoke", "alice", "terminal"), c("M", "revoke", "alice", "terminal"), c("M", "revoke", "nobody", "terminal"), c("A", "revoke", "bob", "terminal"),
        c("M", "events"), c("M", "events", "--limit", "x"), c("M", "events", "--limit", "0"),
    ]


@group
def boxes():
    return hub(A, L) + [
        c("A", "filebox", "filer", "{D}/box"), c("M", "filebox", "boss", "{D}/box"), c("M", "filebox", "lena", "{D}/box"), c("M", "filebox", "Bad Name", "{D}/box"), c("M", "filebox", "all", "{D}/box"), c("M", "filebox", "filer"),
        c("M", "filebox", "filer", "{D}/box"), c("M", "agents"), SWITCH, c("M", "filebox", "filer", "{D}/box"), c("M", "send", "filer", "welcome, filer"),
        c("A", "mocks"), c("A", "mock", "{D}/none.html", "Home"), put("s.txt", "x"), c("A", "mock", "{D}/s.txt", "Home"), put("m.html", "<h1>x</h1>"), c("A", "mock", "{D}/m.html"), c("A", "mock", "{D}/m.html", ""),
        put("mock/index.HTML", "<h1>Home</h1>"), c("X", "mock", "{D}/mock/index.HTML", "Home"), c("A", "mock", "{D}/mock/index.HTML", "Home", "screen", "é" * 100), c("A", "mock", "{D}/mock/index.HTML", "Home screen"), c("L", "mock", "{D}/mock/index.HTML", "Mine"),
        put("mock/b.png", "x"), c("A", "mock", "{D}/mock/b.png", "Picture"), c("A", "mocks"),
    ]


@group
def helps():
    names = ("init invite join alias remove role handover recover start send ask reply close inbox open log remember memory search import task order claim give lock unlock locks request requests approve deny say grant revoke usage "
             "tasks progress done card accept back credit score takeover model idle switch deputies filebox mock mocks page agents whoami events").split()
    return [c("A", "--help", loose=True), c("A", "-h", loose=True)] + [c("A", n, "--help", loose=True) for n in names]


def call(n, name, args, **extra):
    return json.dumps({"jsonrpc": "2.0", "id": n, "method": "tools/call", "params": {"name": name, "arguments": dict({"args": args}, **extra)}})


@group
def tools_server():
    chat = lambda n, *args, **kw: call(n, "cowtree_chat", list(args), **kw)
    return hub(A) + [
        mcp("A", '{"jsonrpc":"2.0","id":1,"method":"initialize","params":{}}', '{"jsonrpc":"2.0","method":"notifications/initialized"}', '{"jsonrpc":"2.0","id":2,"method":"tools/list"}',
            '{"jsonrpc":"2.0","id":3,"method":"ping"}', '{"jsonrpc":"2.0","id":"s","method":"no/such"}', 'not json', '', chat(4, "whoami"), chat(5, "send", "boss", text="--from mcp\nsecond é line"),
            chat(6, "send", "boss", "as args"), chat(7, "inbox", "--wait", "9"), chat(8, "inbox", "--wait=9"), chat(9, "nonsense"), chat(10, "remember", "rule", "x", text="no"), call(11, "no_such_tool", [])),
        mcp("X", chat(1, "inbox")),
    ]


@group
def terminal():
    t = lambda who, *a: dict(kind="term", who=who, args=list(a))
    return hub(A) + [t("A", "run", "main", "true"), t("X", "run", "main", "true"), t("M", "attach", "main"), t("A", "close", "main"), t("A"), t("A", "run"), t("A", "nonsense"), SWITCH,
                     c("M", "grant", "alice", "terminal"), t("A", "run", "Bad Name", "true"), t("A", "wait", "nothing"), t("A", "stop", "nothing")]


@group
def page():
    q = lambda **d: d
    todo = "- [x] one\n- [ ] two\n- [~] `three`\n- [t] **four**\n- [!] five\n- [X] six é\n"
    return hub(A, B, L) + [
        put("todo/shop/TODO.md", todo), put("todo/shop/done.md", "- [x] old\n"), put("todo/empty/TODO.md", "nothing\n"), put("runs/web/progress.json", '{"total":10,"done":4,"issues":1,"current":"vendor pages"}'),
        put("runs/api/summary.md", "# done\nall é pass\n"), put("mock/index.html", '<h1>Home</h1>'), put("mock/css/a.css", "h1{color:green}"), put("other/s.txt", "secret"),
        c("M", "task", "alice", "Draw the fleet page"), c("A", "progress", "1", "half"), c("M", "task", "bob", "second"), c("B", "done", "2", "proof"), c("A", "order", "make the report"),
        c("A", "remember", "state", "shop", "half moved"), c("A", "ask", "user", "Which colour?", "--option", "Green", "--option", "Blü"), c("A", "request", "delete the old app"),
        c("A", "lock", "/tmp/compare-x"), c("A", "mock", "{D}/mock/index.html", "Home screen"), c("A", "alias", "Mara"), c("M", "import", "{D}/todo/shop/TODO.md"),
        c("M", "page", "--port", "{PORT}", "--todo", "{D}/todo", "--tests", "{D}/runs"), c("M", "page"),
        get("/api/me"), get("/api/state"), get("/", loose=True), get("/nothing"), get("/api/state", headers={"Host": "evil.example"}), post("/api/say", q(text="x", to="all"), origin=None), post("/api/say", q(text="x", to="all"), origin="http://evil.example"),
        post("/api/say", q(text="x", to="all"), headers={"Content-Type": "text/plain"}), post("/api/say", q(text="x", to="all")),
        post("/api/pin", q(pin="12")), post("/api/pin", q(pin="abcd")), post("/api/pin", q()), post("/api/pin", [1]), post("/api/pin", "not json"), post("/api/pin", q(pin="4321")), get("/api/me"),
        post("/api/pin", q(pin="9999"), jar=False), post("/api/pin", q(pin="4321")),
        get("/api/state"), get("/api/progress"), get("/api/pulls"), get("/api/search?q=half+moved"), get("/api/search?q=four"), get("/api/search?q=Draw"), get("/api/search?q="), get("/api/search?q=%25"), get("/api/nothing"),
        c("M", "page", "--stop"), SWITCH, c("M", "page", "--port", "{PORT}"),
        # the same hub, read again
        get("/api/me"), get("/api/state"), get("/api/progress"), get("/api/search?q=half+moved"), get("/api/search?q=four"),
        post("/api/answer", q(id=999, text="x")), post("/api/answer", q(text="x")), post("/api/answer", q(id="x", text="x")), post("/api/answer", q(id="{ask}", text="Green"), skip=True),
        sql("insert or replace into settings values('k',1)"),
        post("/api/decide", q(id=1, yes="true")), post("/api/decide", q(id=1)), post("/api/decide", q(id=1, yes=False, text="keep it")), post("/api/decide", q(id=1, yes=True)),
        post("/api/say", q(text="<script>é</script>", to="all")), post("/api/say", q(text="", to="all")), post("/api/say", q(text="x", to="nobody")), post("/api/say", q(text="to mara", to="mara")), post("/api/say", q(text="ctk_" + "0" * 30, to="all")),
        post("/api/order", q(text="make another report", to="mara")), post("/api/order", q(text="make another report")), post("/api/order", q(text="for nobody", to="nobody")),
        post("/api/invite", q(name=" Kiro ", tool="kiro", lead=True)), post("/api/invite", q(name="boss")), post("/api/invite", q(name="all")), post("/api/invite", q()),
        post("/api/mock", q(id=1, what="changes")), post("/api/mock", q(id=1, what="comment")), post("/api/mock", q(id=1, what="destroy")), post("/api/mock", q(id=9, what="approve")), post("/api/mock", q(id=1, what="changes", text="bigger")), post("/api/mock", q(id=1, what="comment", text="hm")), post("/api/mock", q(id=1, what="approve")),
        post("/api/move", q(id=1, stage="nowhere")), post("/api/move", q(id=99, stage="done")), post("/api/move", q(id=1, stage="blocked")), post("/api/move", q(id=2, stage="testing")), post("/api/move", q(id=2, stage="needtest")), post("/api/move", q(id=2, stage="done")), post("/api/move", q(id=2, stage="progress")),
        post("/api/move", q(id=1, stage="done")), post("/api/move", q(id=1, stage="todo", before=3)), post("/api/move", q(id=3, stage="todo", before=1)),
        post("/api/add", q(text="An idea for later", stage="backlog")), post("/api/add", q(text="An idea for later", stage="backlog")), post("/api/add", q(text="Do this soon", stage="todo", product="Fittaa " * 10)), post("/api/add", q(text="x", stage="done")), post("/api/add", q(text=" ", stage="todo")),
        post("/api/remove", q(name="boss")), post("/api/remove", q(name="nobody")), post("/api/remove", q(name="bob")), post("/api/idle", q(hours=72)), post("/api/idle", q(hours=-1)), post("/api/idle", q(hours="x")), post("/api/health", q()), post("/api/nothing", q()), post("/api/say", q(text="y" * 30000, to="all")),
        get("/api/state"), c("A", "inbox"), c("M", "inbox"), c("A", "mocks"),
        get("/mock/1/{token}/"), get("/mock/1/{token}/css/a.css"), get("/mock/1/wrong/"), get("/mock/1/{token}/..%2Fother%2Fs.txt"), get("/mock/1/{token}/../other/s.txt"), get("/mock/9/{token}/"), get("/mock/x/y/"),
        post("/api/agent", q(args=["whoami"]), bearer="A"), post("/api/agent", q(args=["send", "boss", "sent with curl"]), bearer="A"), post("/api/agent", q(args=["whoami"]), bearer="wrong"), post("/api/agent", q(args=["whoami"])),
        post("/api/agent", q(args=["approve", "1"]), bearer="A"), post("/api/agent", q(args=["page", "--stop"]), bearer="A"), post("/api/agent", q(args=[]), bearer="A"), post("/api/agent", q(args="whoami"), bearer="A"), post("/api/agent", q(), bearer="A"),
        post("/api/agent", q(args=["inbox", "--wait", "x"]), bearer="A"),
        c("M", "filebox", "filer", "{D}/box"), c("M", "send", "filer", "welcome, filer"), nap(3),
        put("box/out.md", "@boss The page is ready.\nProof: shot.png\n@Mara: second message\n@nobody lost\n@filer to me\n@user Which font?\n@user #99999 to nobody\n@boss ctk_" + "0" * 30 + "\n"), nap(4), c("M", "inbox"), c("A", "inbox"),
        c("M", "page", "--stop"),
    ]


# --- one run of one group ---

class Run:
    def __init__(self, base, name, mode, impls):
        self.dir = os.path.join(base, "%s-%s" % (name, {"ref": "a", "new": "b", "py>new": "c", "new>py": "d"}[mode]))
        self.impls, self.mode, self.vars, self.jar, self.pdir = impls, mode, {}, "", None
        with socket.socket() as s:
            s.bind(("127.0.0.1", 0))
            self.vars["PORT"] = str(s.getsockname()[1])
        for d in ("home", "data", "claude", "bin"): os.makedirs(os.path.join(self.dir, d))
        # no real gh is ever asked
        with open(os.path.join(self.dir, "bin", "gh"), "w") as h:
            h.write('#!/bin/sh\necho \'{"data":{"open":{"issueCount":1,"nodes":[{"number":1,"title":"A é","url":"https://github.com/x/y/pull/1","isDraft":false,"updatedAt":"2026-01-01T00:00:00Z","mergedAt":null,"mergeable":"CONFLICTING","headRefName":"a","repository":{"name":"y"},"commits":{"nodes":[]}}]},"merged":{"issueCount":0,"nodes":[]}}}\'\n')
        os.chmod(h.name, 0o755)
        self.hub = os.path.join(self.dir, "hub")
        self.tables = {}

    def env(self, who, extra=None):
        e = {"PATH": os.path.join(self.dir, "bin") + ":" + os.environ["PATH"], "HOME": os.path.join(self.dir, "home"), "XDG_DATA_HOME": os.path.join(self.dir, "data"), "COWTREE_HUB": self.hub,
             "CLAUDE_CONFIG_DIR": os.path.join(self.dir, "claude"), "LANG": "en_US.UTF-8", "COLUMNS": "80", "PYTHON_COLORS": "0", "COWTREE_WAKE": "0", "PYTHONDONTWRITEBYTECODE": "1", "PYTHONHASHSEED": "0"}
        if who: e["COWTREE_SESSION"] = who
        e.update({k: self.fill(v) for k, v in (extra or {}).items()})
        return e

    def fill(self, s):
        s = s.replace("{D}", self.dir)
        return re.sub(r"\{(\w+)\}", lambda m: self.vars.get(m[1], m[0]), s)

    def exec(self, argv, env, stdin=None):
        r = subprocess.run(argv, env=env, cwd=self.dir, input=(stdin or "").encode(), capture_output=True, timeout=90)
        return r.returncode, r.stdout.decode("utf-8", "replace"), r.stderr.decode("utf-8", "replace")

    def tty(self, argv, env, expect):
        master, slave = pty.openpty()
        # Python writes a prompt to stderr, so an answer is waited for on both
        p = subprocess.Popen(argv, env=env, cwd=self.dir, stdin=slave, stdout=slave, stderr=slave if expect else subprocess.PIPE)
        os.close(slave)
        out, sent, end = b"", False, time.time() + 60
        while time.time() < end:
            if expect and not sent and expect[0].encode() in out:
                os.write(master, expect[1].encode()); sent = True
            if select.select([master], [], [], 0.05)[0]:
                try: chunk = os.read(master, 4096)
                except OSError: break
                if not chunk: break
                out += chunk
            elif p.poll() is not None: break
        err = p.communicate(timeout=10)[1] or b""
        os.close(master)
        return p.returncode, out.decode("utf-8", "replace").replace("\r\n", "\n"), err.decode("utf-8", "replace")

    def lib(self, code, *args):
        lib = os.path.join(self.impls[1]["root"], "lib")
        return self.exec([sys.executable, "-c", "import sys; sys.path.insert(0,sys.argv[1]); import chat; " + code, lib, *args], self.env(None))

    def http(self, step):
        port = int(self.vars["PORT"])
        h = {"Host": "127.0.0.1:%d" % port}
        body = step["body"]
        if step["method"] == "POST":
            h["Content-Type"] = "application/json"
            origin = step.get("origin", "http://127.0.0.1:%d" % port)
            if origin: h["Origin"] = origin
            if isinstance(body, dict): body = {k: self.fill(v) if isinstance(v, str) else v for k, v in body.items()}
            body = body if isinstance(body, str) else json.dumps(body)
        if self.jar and step.get("jar", True): h["Cookie"] = self.jar
        who = step.get("bearer")
        if who:
            key = who
            if who == "A":
                import hashlib
                with open(os.path.join(self.hub, "keys", hashlib.sha256(b"COWTREE_SESSION:A").hexdigest()[:32])) as f: key = f.read()
            h["Authorization"] = "Bearer " + key
        h.update(step.get("headers", {}))
        con = http.client.HTTPConnection("127.0.0.1", port, timeout=60)
        try:
            con.request(step["method"], self.fill(step["path"]), body.encode() if body else None, h)
            r = con.getresponse()
            data = r.read().decode("utf-8", "replace")
        except OSError as e:
            return "no answer", type(e).__name__, ""
        finally:
            con.close()
        head = {k: r.headers[k] for k in ("Content-Type", "Cache-Control", "X-Content-Type-Options", "Referrer-Policy", "Content-Security-Policy", "Set-Cookie") if k in r.headers}
        if "Set-Cookie" in head: self.jar = head["Set-Cookie"].split(";")[0]
        nonce = re.search(r"'nonce-([^']+)'", head.get("Content-Security-Policy", ""))
        if nonce: data, head = data.replace(nonce[1], "NONCE"), {k: v.replace(nonce[1], "NONCE") for k, v in head.items()}
        if "json" in head.get("Content-Type", ""):
            data = json.loads(data)
            if isinstance(data, dict):
                for m in data.get("mocks", []): self.vars["token"] = m["token"]
            data = json.dumps(canon(data), sort_keys=True, indent=1, ensure_ascii=False)
        # the page is another program now; only how it is served must stay
        if step.get("loose"):
            data = "some page" if data else ""
            closed = "frame-ancestors 'none'" in head.pop("Content-Security-Policy", "")
            head = {k: v for k, v in head.items() if k != "Cache-Control"}
            head["framing refused"] = closed
        return r.status, data, json.dumps(head, sort_keys=True)

    def step(self, s, impl):
        k = s["kind"]
        if k == "chat":
            argv = impl["argv"] + ["chat"] + [self.fill(a) for a in s["args"]]
            env = self.env(s["who"], s.get("env"))
            res = self.tty(argv, env, s.get("expect")) if s.get("tty") else self.exec(argv, env, s.get("stdin"))
            for name, pat in s.get("save", {}).items():
                m = re.search(pat, res[1], re.M)
                if m: self.vars[name] = m[m.lastindex or 0]
            if s.get("loose"): res = (res[0], "some text" if res[1] else "", res[2])
            return res
        if k == "term": return self.exec(impl["argv"] + ["term", *s["args"]], self.env(s["who"]))
        if k == "mcp":
            argv = [sys.executable, os.path.join(impl["root"], "lib", "mcp_server.py")] if impl["py"] else impl["argv"] + ["mcp"]
            rc, out, err = self.exec(argv, self.env(s["who"]), "".join(l + "\n" for l in s["lines"]))
            return rc, "\n".join(json.dumps(json.loads(l), sort_keys=True, indent=1) for l in out.splitlines()), err
        if k == "tick": return self.lib("chat.tick(chat.connect())") if impl["py"] else self.exec(impl["argv"] + ["chat", "_tick"], self.env(None))
        if k == "sweep":
            if impl["py"]: return self.lib("print(*chat.sweep(chat.connect(), sys.argv[2:]))", *s["skip"])
            return self.exec(impl["argv"] + ["chat", "_sweep", *s["skip"]], self.env(None))
        if k == "http": return self.http(s)
        if k == "nap": time.sleep(s["seconds"])
        if k == "put":
            path = os.path.join(self.dir, s["path"])
            os.makedirs(os.path.dirname(path), exist_ok=True)
            with open(path, "a" if s["path"] == "box/out.md" else "w", newline="") as h: h.write(s["text"])
        if k == "sql":
            db = sqlite3.connect(os.path.join(self.hub, "hub.db"), timeout=15)
            try: db.execute(s["statement"]); db.commit()
            finally: db.close()
        return 0, "", ""

    def norm(self, s, impl_roots):
        s = s.replace(self.dir, "DIR")
        # new in the Rust program: the loop that keeps an agent awake, and the command wake-cmd
        s = re.sub(r"(\\n|\n)*STAY AWAKE:.*?END OF THE LOOP\.", "", s)
        s = s.replace("'wake-cmd', ", "").replace(",wake-cmd", "")
        s = re.sub(r"\n    wake-cmd .*(\n {10,}.*)*", "", s)
        for r in impl_roots: s = s.replace(r, "ROOT")
        s = s.replace(self.vars["PORT"], "PORT")
        if "token" in self.vars: s = s.replace(self.vars["token"], "TOKEN")
        s = re.sub(r'("version": ?)"0\.1[23]\.\d+"', r'\1"VERSION"', s)
        s = re.sub(r"ctk_[0-9a-f]{64}(?![0-9a-f])", "ctk_KEY", s)
        s = re.sub(r"cti_[0-9a-f]{32}(?![0-9a-f])", "cti_CODE", s)
        s = re.sub(r"(?<![0-9a-f])[0-9a-f]{32}:[0-9a-f]{64}(?![0-9a-f])", "SALT:HASH", s)
        s = re.sub(r"(?<![0-9a-f])[0-9a-f]{64}(?![0-9a-f])", "HASH", s)
        s = re.sub(r"(cowtree_PORT=)[A-Za-z0-9_-]{43}", r"\1SESSION", s)
        s = re.sub(r"(?<![\d.])1[789]\d{8}(\.\d+)?(?![\d])", "T", s)
        return re.sub(r"\d{4}-\d\d-\d\d \d\d:\d\dZ", "DATE", s)

    def rows(self):
        """Every table as a list of rows, and the files of the run with their modes."""
        out, path = {}, os.path.join(self.hub, "hub.db")
        if os.path.exists(path):
            db = sqlite3.connect(path, timeout=15)
            try:
                for (t,) in db.execute("select name from sqlite_master where type='table' and name<>'sqlite_sequence' order by name").fetchall():
                    out["schema " + t] = [repr(r[1:]) for r in db.execute("pragma table_info(%s)" % t)]
                    cols = [r[1] for r in db.execute("pragma table_info(%s)" % t)]
                    for r in db.execute("select * from %s order by rowid" % t).fetchall():
                        d = {k: cell(v) for k, v in zip(cols, r)}
                        if t == "mocks": self.vars["token"] = r[cols.index("token")]
                        if t == "settings" and d["key"].startswith("web_ready"): continue
                        out.setdefault(t, []).append(json.dumps(d, ensure_ascii=False))
            finally:
                db.close()
        for root, dirs, files in os.walk(self.dir):
            dirs.sort()
            rel = os.path.relpath(root, self.dir)
            if rel.split(os.sep)[0] in ("home", "bin", "data", "claude"): continue
            for f in sorted(files):
                if re.match(r"hub\.db|web\.(log|lock)$", f) or f.endswith(".cmd"): continue
                p = os.path.join(root, f)
                with open(p, "rb") as h: text = h.read().decode("utf-8", "replace")
                out.setdefault("files", []).append("%s %o %s" % (os.path.join(rel, f), os.stat(p).st_mode & 0o777, json.dumps(text, ensure_ascii=False)))
            if rel.startswith("hub"):
                out.setdefault("files", []).append("%s/ %o" % (rel, os.stat(root).st_mode & 0o777))
        return out

    def play(self, steps):
        half = next((i for i, s in enumerate(steps) if s is SWITCH), len(steps) // 2)
        first, second = {"ref": ("py", "py"), "new": ("new", "new"), "py>new": ("py", "new"), "new>py": ("new", "py")}[self.mode]
        records, roots = [], sorted({i["root"] for i in self.impls}, key=len, reverse=True)
        try:
            for i, s in enumerate(steps):
                if s is SWITCH: continue
                which = first if i < half else second
                impl = self.impls[1] if which == "py" else self.impls[0]
                if s.get("skip") is True: continue
                try: rc, out, err = self.step(s, impl)
                except Exception as e: rc, out, err = "compare.py", "%s: %s" % (type(e).__name__, e), ""
                after = self.rows()
                delta = []
                for t in sorted(set(after) | set(self.tables)):
                    old, new = collections.Counter(self.tables.get(t, [])), collections.Counter(after.get(t, []))
                    gone = collections.Counter(self.norm(x, roots) for x in (old - new).elements())
                    come = collections.Counter(self.norm(x, roots) for x in (new - old).elements())
                    delta += ["+ %s %s" % (t, x) for x in (come - gone).elements()] + ["- %s %s" % (t, x) for x in (gone - come).elements()]
                self.tables = after
                records.append((i, s, which, {"exit": str(rc), "stdout": self.norm(out, roots), "stderr": self.norm(err, roots), "hub": "\n".join(sorted(delta))}))
        finally:
            if any(s["kind"] == "http" for s in steps):
                subprocess.run(self.impls[1]["argv"] + ["chat", "page", "--stop"], env=self.env("M"), capture_output=True)
        return records


def cell(v):
    """A value of a row with its type kept: a time that is stored as text must not pass for a number."""
    if isinstance(v, (int, float)) and not isinstance(v, bool) and v > 1.7e9: return "T:" + type(v).__name__
    if isinstance(v, str) and v[:1] in "{[":
        try: return "json:" + json.dumps(json.loads(v), sort_keys=True)
        except ValueError: pass
    return v


def canon(v):
    if isinstance(v, dict): return {k: canon(x) for k, x in v.items()}
    if isinstance(v, list): return [canon(x) for x in v]
    if isinstance(v, (int, float)) and not isinstance(v, bool) and v > 1.7e9: return "T"
    if isinstance(v, float) and v.is_integer(): return int(v)
    return v


def show(s):
    if s["kind"] in ("chat", "term"):
        return "%s %s %s%s" % (s["kind"], s["who"], " ".join(json.dumps(a, ensure_ascii=False)[:90] if not re.fullmatch(r"[\w./{}-]+", a) else a for a in s["args"]), " [tty]" if s.get("tty") else "")
    return ("%s %s" % (s["kind"], " ".join(str(s.get(k, "")) for k in ("method", "path", "body", "statement", "skip", "who"))))[:200]


def diff(want, got):
    if "\n" not in want and "\n" not in got: return "    python: %s\n    new:    %s" % (want[:600], got[:600])
    lines = list(difflib.unified_diff(want.split("\n"), got.split("\n"), "python", "new", lineterm="", n=1))
    return "\n".join("    " + l[:400] for l in lines[:30])


def main():
    p = argparse.ArgumentParser()
    p.add_argument("--self", action="store_true", help="Python against Python")
    p.add_argument("-k", action="append", help="only these groups")
    p.add_argument("--all", action="store_true", help="every difference, not the first 6 of a run")
    a = p.parse_args()
    started = time.time()
    base = os.path.realpath(tempfile.mkdtemp(prefix="cmp", dir=os.environ.get("COMPARE_TMP") or ("/tmp" if len(tempfile.gettempdir()) > 60 else None)))
    try:
        ref = os.path.join(base, "ref")
        os.mkdir(ref)
        archive = subprocess.run(["git", "-C", REPO, "archive", REF, "bin", "lib"], capture_output=True, check=True).stdout
        subprocess.run(["tar", "-x", "-C", ref], input=archive, check=True)
        # Python tells the master and the other agent of an order in the order of a set, which is random
        chat = os.path.join(ref, "lib", "chat.py")
        with open(chat) as h: code = h.read()
        loose = 'for name in {m, to} - {by, ""}:'
        assert loose in code
        with open(chat, "w") as h: h.write(code.replace(loose, 'for name in [n for n in dict.fromkeys((m, to)) if n not in (by, "")]:'))
        py = {"argv": [os.path.join(ref, "bin", "cowtree")], "root": ref, "py": True}
        new = py if a.self else {"argv": [os.path.join(REPO, "bin", "cowtree")], "root": REPO, "py": False}
        names = a.k or list(GROUPS)
        steps = {n: GROUPS[n]() for n in names}
        calls = sum(s["kind"] in ("chat", "term", "http", "mcp") and s.get("skip") is not True for n in names for s in steps[n])
        with concurrent.futures.ThreadPoolExecutor(12) as pool:
            runs = {(n, m): pool.submit(lambda n=n, m=m: Run(base, n, m, (new, py)).play(steps[n])) for n in names for m in ("ref", "new", "py>new", "new>py")}
            total = 0
            for n in names:
                want, seen = runs[n, "ref"].result(), set()
                for mode in ("new", "py>new", "new>py"):
                    shown = 0
                    for (i, s, _, w), (_, _, which, g) in zip(want, runs[n, mode].result()):
                        bad = [k for k in w if w[k] != g[k]]
                        sig = (i, tuple(g[k] for k in bad))
                        if not bad or sig in seen: continue
                        seen.add(sig); total += 1; shown += 1
                        if shown > 6 and not a.all: continue
                        print("DIFF %s step %d (%s, run by %s): %s" % (n, i, mode, which, show(s)))
                        for k in bad: print("  %s:\n%s" % (k, diff(w[k], g[k])))
                    if shown > 6 and not a.all: print("  ... %d more in %s %s" % (shown - 6, n, mode))
        print("%d groups, %d calls, %d differences, %.0f s" % (len(names), calls, total, time.time() - started))
        sys.exit(1 if total else 0)
    finally:
        shutil.rmtree(base, ignore_errors=True)


if __name__ == "__main__":
    main()
