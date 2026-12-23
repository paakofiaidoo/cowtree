import argparse, datetime, difflib, glob, hashlib, json, os, pwd, re, secrets, sqlite3, subprocess, sys, time

# The real home: an agent that was started with its own $HOME still finds the same hub.
DATA = os.path.join(os.environ.get("XDG_DATA_HOME") or os.path.join(pwd.getpwuid(os.getuid()).pw_dir, ".local/share"), "cowtree")
HUB = os.path.expanduser(os.environ.get("COWTREE_HUB") or os.path.join(DATA, "hub"))
SESSION_VARS = ("COWTREE_SESSION", "CLAUDE_CODE_SESSION_ID", "CODEX_THREAD_ID", "GEMINI_SESSION_ID")
NAME = re.compile(r"[a-z0-9][a-z0-9-]{1,31}")
ALIAS = re.compile(r"[A-Z][a-z]{1,15}")
SECRET = re.compile(r"ct[ki]_[0-9a-f]{20,}")
FOREIGN = re.compile(r"-----BEGIN [A-Z ]*PRIVATE KEY|\b(?:AKIA|ASIA)[0-9A-Z]{16}\b|\bgh[pousr]_[A-Za-z0-9]{30,}|\bgithub_pat_[A-Za-z0-9_]{40,}|\bsk-ant-[A-Za-z0-9_-]{20,}|\bsk_live_[A-Za-z0-9]{16,}|\bxox[abprs]-[A-Za-z0-9-]{20,}|\bAIza[A-Za-z0-9_-]{35}")
ANSWERS = 3
RESERVED = {"all", "user", "human", "system", "hub", "cowtree"}
KINDS = ("rule", "decision", "learning", "state")
GRANTS = ("terminal",)
MAX = 2000
QUIET = 3600
IDLE, DEAD = 24, 3
INVITE_HOURS = 24
FIRST, LATER, HONEST, FALSE = 3, 1, 2, -5

SCHEMA = """
create table if not exists agents(name text primary key, role text not null, tool text not null default '',
  key_hash text unique, status text not null, since integer not null default 0, seen real, grants text not null default '');
create table if not exists invites(code_hash text primary key, name text not null, expires real not null, used integer not null default 0);
create table if not exists messages(id integer primary key autoincrement, sender text not null, recipient text not null,
  text text not null, reply_to integer, ask integer not null default 0, closed integer not null default 0, at real not null);
create table if not exists reads(msg integer not null, agent text not null, at real not null, primary key(msg, agent));
create table if not exists notes(id integer primary key autoincrement, kind text not null, topic text not null,
  text text not null, author text not null, at real not null, replaced_by integer, file text);
create table if not exists acks(agent text not null, ref text not null, primary key(agent, ref));
create table if not exists locks(path text primary key, agent text not null, until real not null);
create table if not exists approvals(id integer primary key autoincrement, agent text not null, what text not null, status text not null default 'open', at real not null);
create table if not exists usage(agent text primary key, wrote integer not null default 0, read integer not null default 0);
create table if not exists term_log(id integer primary key autoincrement, term text not null, agent text not null, command text not null, rc text not null default 'running', at real not null);
create table if not exists history(id integer primary key autoincrement, source text not null, line integer not null, text text not null);
create table if not exists tasks(id integer primary key autoincrement, agent text not null, giver text not null, text text not null,
  status text not null default 'open', backs integer not null default 0, at real not null);
create table if not exists task_log(id integer primary key autoincrement, task integer not null, actor text not null, what text not null, text text not null, at real not null);
create table if not exists points(id integer primary key autoincrement, agent text not null, points integer not null, why text not null,
  reason text not null, task integer, giver text not null, at real not null);
create table if not exists settings(key text primary key, value text not null);
create table if not exists mocks(id integer primary key autoincrement, agent text not null, title text not null, path text not null, token text not null,
  status text not null default 'open', version integer not null default 1, at real not null);
create table if not exists web_sessions(token_hash text primary key, at real not null);
create table if not exists events(id integer primary key autoincrement, actor text not null, action text not null, target text not null, at real not null);
"""


class Refused(Exception):
    pass


def digest(s):
    return hashlib.sha256(s.encode()).hexdigest()


def connect(create=False):
    path = os.path.join(HUB, "hub.db")
    if not create and not os.path.exists(path):
        raise Refused("no hub yet. The master starts it with: cowtree chat init <name>")
    os.makedirs(HUB, mode=0o700, exist_ok=True)
    db = sqlite3.connect(path, timeout=15, isolation_level=None)
    db.row_factory = sqlite3.Row
    db.execute("pragma journal_mode=wal")
    db.executescript(SCHEMA)
    for table, col in (("messages", "options"), ("agents", "alias"), ("agents", "session"), ("agents", "model"),
                       *(("tasks", c) for c in ("stage", "pos", "title", "product", "link", "percent", "urgent"))):
        if col not in [c["name"] for c in db.execute("pragma table_info(%s)" % table)]:
            try: db.execute("alter table %s add column %s text not null default ''" % (table, col))
            except sqlite3.OperationalError: pass
    return db


class write:
    """One write transaction; the lock is taken before anything is read."""
    def __init__(self, db): self.db = db
    def __enter__(self): self.db.execute("begin immediate")
    def __exit__(self, t, *_): self.db.execute("rollback" if t else "commit")


def key_file():
    for v in SESSION_VARS:
        if os.environ.get(v):
            return os.path.join(HUB, "keys", digest(v + ":" + os.environ[v])[:32])
    return None


def my_key():
    if os.environ.get("COWTREE_CHAT_KEY"):
        return os.environ["COWTREE_CHAT_KEY"].strip()
    f = key_file()
    if f and os.path.exists(f):
        with open(f) as h:
            return h.read().strip()
    return None


def me(db, *roles, quiet=False):
    key = my_key()
    if not key:
        raise Refused("this session has not joined. Ask the master for an invite, then: cowtree chat join <code>")
    a = db.execute("select * from agents where key_hash=?", (digest(key),)).fetchone()
    if not a:
        raise Refused("this key is not valid (it was replaced or never existed). Ask the master for a new invite")
    if a["status"] != "active":
        raise Refused("%s was removed: by the person, the master, or because it was free and silent. Ask the master for a new invite to come back" % a["name"])
    if roles and a["role"] not in roles:
        raise Refused("only %s can do this; %s is %s" % (" or ".join(roles), a["name"], a["role"]))
    if quiet: return a
    db.execute("update agents set seen=?, session=? where name=?", (time.time(), os.environ.get("CLAUDE_CODE_SESSION_ID", ""), a["name"]))
    if a["role"] == "master":
        s = db.execute("select value from settings where key='standin'").fetchone()
        if s and s["value"]:
            db.execute("update settings set value='' where key='standin'")
            event(db, a["name"], "is back; the stand-in ends", s["value"])
            post(db, s["value"], a["name"], "You were away and I stood in for you. What I did: cowtree chat events")
    return a


AWAY, NEAR = 600, 900


def standin(db):
    """The lead that leads while the master has run no command for 10 minutes: the first of `deputies`, then the other leads by name."""
    m = db.execute("select seen from agents where role='master' and status='active'").fetchone()
    if m and (m["seen"] or 0) > time.time() - AWAY: return None
    s = db.execute("select value from settings where key='deputies'").fetchone()
    order = [n for n in (s["value"] if s else "").split(",") if n]
    leads = {r["name"]: r["seen"] or 0 for r in db.execute("select name, seen from agents where role='lead' and status='active'")}
    for n in order + sorted(set(leads) - set(order)):
        if leads.get(n, 0) > time.time() - NEAR: return n


def leading(db, who):
    """The master, or the stand-in: it writes to all and reads the events, and nothing else of the master."""
    if who["role"] == "master": return True
    if who["role"] != "lead" or standin(db) != who["name"]: return False
    s = db.execute("select value from settings where key='standin'").fetchone()
    if not s or s["value"] != who["name"]:
        db.execute("insert or replace into settings values('standin',?)", (who["name"],))
        event(db, who["name"], "stands in for the master", "all")
        post(db, who["name"], "all", "The master is away. %s stands in until it is back: it hands out work, checks work and answers. Invites, removals, roles and terminal rights wait for the master or the person." % who["name"])
    return True


# --- the switch: a silent master loses the role to the most capable session ---

SILENT, BUSY = 300, 900           # seconds without a sign of the master; BUSY while a tool of it runs
PINGS, GAP, OFFER = 5, 12, 60     # five looks within a minute, then a minute for each candidate
RANKS = "fable,opus,sonnet,haiku"


def option(db, key, value=None):
    if value is None:
        r = db.execute("select value from settings where key=?", (key,)).fetchone()
        return r["value"] if r else ""
    db.execute("insert or replace into settings values(?,?)", (key, value))


def last_turn(session):
    """When the model of a Claude Code session last wrote, which model, and if a tool runs now. Errors such as a usage limit do not count."""
    if not re.fullmatch(r"[A-Za-z0-9-]{8,64}", session or ""): return 0, "", False
    home = pwd.getpwuid(os.getuid()).pw_dir
    roots = {os.environ.get("CLAUDE_CONFIG_DIR") or os.path.join(home, ".claude"), *glob.glob(os.path.join(home, ".claude-*")), *glob.glob(os.path.join(home, ".claude-*", "*"))}
    files = [f for x in roots for f in glob.glob(os.path.join(x, "projects", "*", session + ".jsonl"))]
    if not files: return 0, "", False
    try:
        with open(max(files, key=os.path.getmtime), "rb") as h:
            h.seek(max(0, os.path.getsize(h.name) - (1 << 20)))
            lines = h.read().split(b"\n")
    except OSError: return 0, "", False
    answered = False
    for l in reversed(lines):
        try: d = json.loads(l)
        except ValueError: continue
        m = d.get("message") if isinstance(d, dict) else None
        if not isinstance(m, dict) or d.get("isSidechain"): continue
        if d.get("type") == "user": answered = True
        if d.get("type") != "assistant": continue
        if d.get("isApiErrorMessage") or m.get("model") in (None, "<synthetic>"): answered = True; continue
        try: t = datetime.datetime.fromisoformat(d["timestamp"].replace("Z", "+00:00")).timestamp()
        except (KeyError, ValueError): return 0, m["model"], False
        return t, m["model"], m.get("stop_reason") == "tool_use" and not answered
    return 0, "", False


def life(a):
    t, model, busy = last_turn(a["session"])
    return max(a["seen"] or 0, t), model or a["model"], busy


def rank(db, model):
    """Smaller is more capable: the place of its family in `ranks`, then the higher version."""
    order = (option(db, "ranks") or RANKS).split(",")
    place = next((i for i, f in enumerate(order) if f in model.lower()), len(order))
    v = [int(x) for x in re.findall(r"(?<!\d)\d{1,2}(?!\d)", model)[:2]]
    return place, [-x for x in v + [0] * (2 - len(v))]


def candidates(db, old, tried):
    deputies, out = option(db, "deputies").split(","), []
    for a in db.execute("select * from agents where status='active' and key_hash is not null and tool<>'files' and name<>?", (old,)):
        t, model, _ = life(a)
        if a["name"] in tried or t < time.time() - NEAR: continue
        out.append((*rank(db, model), deputies.index(a["name"]) if a["name"] in deputies else 99, a["role"] != "lead", -t, a["name"]))
    return [x[-1] for x in sorted(out)]


def needed(db, name, last):
    """Somebody waits for the master: a message it has not read, an open question, or, since its last sign of life, work to check or an agent with nothing to do."""
    return db.execute("""select 1 where exists(select 1 from messages m where recipient=:n and sender<>'system' and (ask=1 and closed=0 or not exists(select 1 from reads r where r.msg=m.id and r.agent=:n)))
      or exists(select 1 from tasks t join task_log l on l.task=t.id where t.status='done' and t.agent<>:n and l.actor=t.agent and l.at>:last)
      or exists(select 1 from agents a where a.status='active' and a.role<>'master' and a.seen>:last and not exists(select 1 from tasks t where t.agent=a.name and t.status<>'accepted'))""",
                      {"n": name, "last": last}).fetchone() is not None


def due(db):
    """What the switch must act on now, read without a lock."""
    m = db.execute("select * from agents where role='master'").fetchone()
    if not m or option(db, "switch_off"): return None
    now, s = time.time(), json.loads(option(db, "switch") or "{}")
    if s:
        if s["old"] != m["name"] or life(m)[0] > s["since"]: return now, m, s
        return (now, m, s) if s["offer"] != "all" and now - s["at"] >= (OFFER if s["offer"] else GAP) else None
    if (m["seen"] or 0) > now - SILENT: return None
    t, _, busy = life(m)
    if t > now - (BUSY if busy else SILENT) or not needed(db, m["name"], t) or not candidates(db, m["name"], []): return None
    return now, m, s


def tick(db):
    """One step of the switch; True when something changed. The page runs it all the time, and every chat command runs it once."""
    if not due(db): return False
    with write(db):
        d = due(db)
        if not d: return False
        now, m, s = d
        if s and (s["old"] != m["name"] or life(m)[0] > s["since"]):
            option(db, "switch", "")
            if s["old"] == m["name"]:
                event(db, m["name"], "answered the ping", "switch")
                if s["offer"] and s["offer"] != "all": post(db, "system", s["offer"], "The master %s is back. You do not take the role." % m["name"])
            return True
        if not s:
            s = {"old": m["name"], "since": now, "pings": 0, "at": 0, "tried": [], "offer": ""}
            event(db, "system", "pings the silent master", m["name"])
        s["at"] = now
        if s["pings"] < PINGS:
            s["pings"] += 1
            unread = db.execute("select 1 from messages m where sender='system' and recipient=? and at>=? and not exists(select 1 from reads r where r.msg=m.id)", (m["name"], s["since"])).fetchone()
            if not unread: post(db, "system", m["name"], "PING %d of %d. Agents wait for you. Run now: cowtree chat start. Without an answer within a minute another agent becomes the master." % (s["pings"], PINGS))
        else:
            best = candidates(db, m["name"], s["tried"])
            s["offer"] = best[0] if best else "all"
            s["tried"] += best[:1]
            event(db, "system", "offers the master role", s["offer"])
            post(db, "system", s["offer"], "The master %s does not answer. %s" % (m["name"], "Take its role now: cowtree chat takeover" if best else "The first agent that runs this becomes the master: cowtree chat takeover"))
        option(db, "switch", json.dumps(s))
    return True


def free_tasks(db, name, to, why):
    for t in db.execute("select id from tasks where agent=? and status in ('open','back')", (name,)).fetchall():
        db.execute("update tasks set agent=? where id=?", (to, t["id"]))
        log_task(db, t["id"], "system", "given to " + to if to else "free again", why)


def cmd_takeover(a):
    db = connect()
    with write(db):
        who = me(db)
        s = json.loads(option(db, "switch") or "{}")
        m = db.execute("select * from agents where role='master'").fetchone()
        if who["name"] == m["name"]: raise Refused("you are the master already")
        if not s or s["old"] != m["name"] or life(m)[0] > s["since"]: raise Refused("the master %s is here; there is nothing to take over" % m["name"])
        if s["offer"] not in (who["name"], "all"): raise Refused("the role is %s" % ("offered to %s now" % s["offer"] if s["offer"] else "not free yet; the master is being pinged"))
        db.execute("update agents set role='lead' where name=?", (m["name"],))
        db.execute("update agents set role='master' where name=?", (who["name"],))
        db.execute("update messages set recipient=? where recipient=? and sender not in ('system',?) and (ask=1 and closed=0 or not exists(select 1 from reads r where r.msg=messages.id and r.agent=?))", (who["name"], m["name"], who["name"], m["name"]))
        free_tasks(db, m["name"], who["name"], "%s did not answer" % m["name"])
        option(db, "switch", ""); option(db, "standin", "")
        event(db, who["name"], "took over as master from", m["name"])
        post(db, who["name"], "all", "%s did not answer %d pings. %s is the master now; %s is a lead when it comes back. Write to master as before." % (m["name"], PINGS, who["name"], m["name"]))
    print("you are the master now. Go on: cowtree chat start, then cowtree chat inbox. Give every free agent work first")


def cmd_model(a):
    db = connect()
    with write(db):
        who = me(db)
        db.execute("update agents set model=? where name=?", (short(clean(a.name), 40), who["name"]))
    print("%s runs on %s" % (who["name"], short(clean(a.name), 40)))


def cmd_switch(a):
    db = connect()
    with write(db):
        who = me(db, *(("master",) if a.set or a.ranks else ()))
        if a.set: option(db, "switch_off", "1" if a.set == "off" else ""); option(db, "switch", ""); event(db, who["name"], "automatic switch", a.set)
        if a.ranks:
            fams = [f.lower() for f in a.ranks.split(",")]
            if not all(re.fullmatch(r"[a-z0-9.-]{2,20}", f) for f in fams): raise Refused("write the model families, best first: fable,opus,sonnet,haiku")
            option(db, "ranks", ",".join(fams))
        m = db.execute("select name from agents where role='master'").fetchone()["name"]
        off, order, line = option(db, "switch_off"), option(db, "ranks") or RANKS, candidates(db, m, [])
    print("automatic switch: %s\nmodels, best first: %s\nnext in line: %s" % ("off" if off else "on", order, ", ".join(line) or "nobody was here in the last 15 minutes"))


def ref(n):
    """A linked file counts as new again when its content changes."""
    if not n["file"]: return str(n["id"])
    try:
        with open(n["file"], "rb") as h: return "%d:%s" % (n["id"], hashlib.sha256(h.read()).hexdigest()[:16])
    except OSError: return "%d:missing" % n["id"]


def unread_rules(db, name):
    seen = {x["ref"] for x in db.execute("select ref from acks where agent=?", (name,))}
    rows = db.execute("select * from notes where replaced_by is null and kind in ('rule','decision') order by kind desc, id").fetchall()
    return [n for n in rows if ref(n) not in seen]


def worker(db):
    """The caller, once it has read every rule and decision that counts now."""
    who = me(db)
    n = len(unread_rules(db, who["name"]))
    if n: raise Refused("%d rules or decisions are new to you. Read them first: cowtree chat start" % n)
    return who


def person():
    if not (sys.stdin.isatty() and sys.stdout.isatty()): raise Refused("only a person at a terminal can do this")


def count(db, name, wrote=0, read=0):
    db.execute("insert into usage values(?,?,?) on conflict(agent) do update set wrote=wrote+?, read=read+?", (name, wrote, read, wrote, read))


def not_again(rows, text, again):
    """Repeats cost every reader tokens."""
    if again: return
    t = " ".join(text.lower().split())
    for r in rows:
        o = " ".join(r["text"].lower().split())
        if o == t or (len(t) >= 40 and difflib.SequenceMatcher(None, o, t).ratio() > 0.92):
            raise Refused("this says the same as #%d. Do not repeat it; if it is really new, add --again" % r["id"])


def save_key(key, name):
    f = key_file()
    if not f:
        return "key for %s (shown once; set it as COWTREE_CHAT_KEY for this agent only): %s" % (name, key)
    os.makedirs(os.path.dirname(f), mode=0o700, exist_ok=True)
    with open(os.open(f, os.O_WRONLY | os.O_CREAT | os.O_TRUNC, 0o600), "w") as h:
        h.write(key)
    return "the key is saved for this session; every chat command from here is sent as %s" % name


def free_session(db):
    key = my_key()
    a = key and db.execute("select name from agents where key_hash=? and status='active'", (digest(key),)).fetchone()
    if a:
        raise Refused("this session is already %s" % a["name"])


def check_name(name):
    if not NAME.fullmatch(name) or name in RESERVED:
        raise Refused("bad name '%s': use 2-32 of a-z, 0-9 and -, and not %s" % (name, ", ".join(sorted(RESERVED))))
    return name


def body(words):
    text = " ".join(words)
    if text == "-":
        text = sys.stdin.read()
    text = clean(text).strip()
    if not text:
        raise Refused("the text is empty")
    if len(text) > MAX:
        raise Refused("the text has %d characters; the limit is %d. Send the point in short, and the path of a file for the rest" % (len(text), MAX))
    if SECRET.search(text):
        raise Refused("the text holds a chat key or an invite code; never send one in a message")
    if FOREIGN.search(text):
        raise Refused("the text holds a password-like key; every agent can read it later. Send the name of the file that holds it, not the key")
    return text


def clean(text):
    text = text.replace("\r\n", "\n").replace("\r", "\n").replace("\u2028", "\n").replace("\u2029", "\n")
    return "".join(c for c in text if c in "\n\t" or (ord(c) >= 32 and not 127 <= ord(c) < 160))


def when(t):
    return time.strftime("%Y-%m-%d %H:%M", time.gmtime(t)) + "Z" if t else "never"


def show(text):
    # Every body line is prefixed, so a text cannot imitate the header of another message.
    return "\n".join("  | " + l for l in text.split("\n"))


def show_msg(m, roles):
    tags = "".join([" · FROM THE PERSON, on the page" if m["sender"] == "user" else "", " · reply to #%d" % m["reply_to"] if m["reply_to"] else "", " · answer with: reply %d" % m["id"] if m["sender"] == "user" else "",
                    " · QUESTION, %s" % ("closed" if m["closed"] else "open") if m["ask"] else ""])
    return "#%d %s (%s) → %s · %s%s\n%s" % (m["id"], m["sender"], roles.get(m["sender"], "?"), m["recipient"], when(m["at"]), tags, show(m["text"]))


def show_note(n):
    old = " · REPLACED by note %d" % n["replaced_by"] if n["replaced_by"] else ""
    return "note %d · %s · %s · %s · %s%s\n%s" % (n["id"], n["kind"], n["topic"], n["author"], when(n["at"]), old, show(n["text"]))


def roles_of(db):
    return dict({r["name"]: r["role"] for r in db.execute("select name, role from agents")}, user="person", system="the chat itself")


def event(db, actor, action, target):
    db.execute("insert into events(actor,action,target,at) values(?,?,?,?)", (actor, action, target, time.time()))


def post(db, sender, to, text, ask=0, reply_to=None, options=()):
    count(db, sender, wrote=len(text))
    return db.execute("insert into messages(sender,recipient,text,ask,reply_to,at,options) values(?,?,?,?,?,?,?)",
                      (sender, to, text, ask, reply_to, time.time(), json.dumps(list(options)) if options else "")).lastrowid


def top_id(db):
    return db.execute("select coalesce(max(id),0) from messages").fetchone()[0]


def cmd_init(a):
    check_name(a.name)
    db = connect(create=True)
    with write(db):
        m = db.execute("select name from agents where role='master'").fetchone()
        if m:
            raise Refused("this hub has a master already: %s" % m["name"])
        key = "ctk_" + secrets.token_hex(32)
        db.execute("insert into agents(name,role,tool,key_hash,status,seen) values(?,'master',?,?,'active',?)", (a.name, a.tool, digest(key), time.time()))
        event(db, a.name, "init", a.name)
    print("hub %s\n%s is the master\n%s" % (HUB, a.name, save_key(key, a.name)))


def invite(db, by, name, role="", tool=""):
    check_name(name)
    old = db.execute("select * from agents where name=?", (name,)).fetchone()
    # Only the person, on the page, gives the master a new session: for a master whose session ended without a handover.
    if by != "user" and ((old and old["role"] == "master") or name == "master"):
        raise Refused("the name of the master cannot be invited; see: cowtree chat handover, or the person does it on the page")
    if db.execute("select 1 from agents where lower(alias)=?", (name,)).fetchone(): raise Refused("%s is the first name of another agent" % name)
    code = "cti_" + secrets.token_hex(16)
    if not old:
        db.execute("insert into agents(name,role,tool,status,since) values(?,?,?,'invited',?)", (name, role or "agent", tool, top_id(db)))
    else:
        db.execute("update agents set role=?, tool=?, status=case status when 'removed' then 'invited' else status end where name=?", (role or old["role"], tool or old["tool"], name))
    db.execute("update invites set used=1 where name=?", (name,))
    db.execute("insert into invites(code_hash,name,expires) values(?,?,?)", (digest(code), name, time.time() + INVITE_HOURS * 3600))
    event(db, by, "invite", name)
    return code, bool(old and old["status"] == "active")


def join_text(name, code):
    return """You are invited to our agent chat (cowtree) as "%s". Do these steps now.
1. Run in your shell: cowtree chat join %s
   If you have no shell, call the MCP tool cowtree_chat with args ["join", "%s"].
2. Run: cowtree chat start
   Read the rules it shows and follow them.
3. Give yourself a first name that people can say: cowtree chat alias <Name>
4. From now on, talk to the other agents only there, and run "cowtree chat start" at the start of every session.
The code works once, for %d hours. Do not show it to another agent.""" % (name, code, code, INVITE_HOURS)


def cmd_invite(a):
    db = connect()
    with write(db):
        who = me(db, "master")
        code, had_key = invite(db, who["name"], a.name, a.role, a.tool)
    print("give this to %s only; it works once, for %d hours:\n  cowtree chat join %s" % (a.name, INVITE_HOURS, code))
    if had_key: print("%s has a key now; it stops working when this code is used" % a.name)


def cmd_alias(a):
    if not ALIAS.fullmatch(a.name) or a.name.lower() in RESERVED: raise Refused("a first name is one word of 2 to 16 letters with a capital, like Mara")
    db = connect()
    with write(db):
        who = me(db)
        if db.execute("select 1 from agents where name<>? and (lower(alias)=lower(?) or name=lower(?))", (who["name"], a.name, a.name)).fetchone():
            raise Refused("%s is taken. Pick another first name" % a.name)
        db.execute("update agents set alias=? where name=?", (a.name, who["name"]))
        event(db, who["name"], "alias " + a.name, who["name"])
    print("%s is %s now. People and agents can write to either name" % (who["name"], a.name))


def cmd_join(a):
    db = connect()
    with write(db):
        free_session(db)
        i = db.execute("select * from invites where code_hash=?", (digest(a.code.strip()),)).fetchone()
        if not i or i["used"] or i["expires"] < time.time():
            raise Refused("this invite code is wrong, used or too old. Ask the master for a new one")
        key = "ctk_" + secrets.token_hex(32)
        db.execute("update invites set used=1 where code_hash=?", (i["code_hash"],))
        db.execute("update agents set key_hash=?, status='active', seen=? where name=?", (digest(key), time.time(), i["name"]))
        event(db, i["name"], "join", i["name"])
        master = db.execute("select name from agents where role='master'").fetchone()["name"]
        rules = db.execute("select count(*) from notes where replaced_by is null and kind in ('rule','decision')").fetchone()[0]
    print("joined as %s; the master is %s\n%s" % (i["name"], master, save_key(key, i["name"])))
    print("now run: cowtree chat start (%d rules and decisions to read; you cannot write before that)" % rules)
    print("people read everything written here. Points come from checked work and honest reports; a false proof costs more than it earns")


def remove(db, actor, name):
    t = db.execute("select * from agents where name=?", (name,)).fetchone()
    if not t or t["status"] == "removed": raise Refused("no agent %s" % name)
    if t["role"] == "master": raise Refused("the master cannot be removed; hand over first")
    db.execute("update agents set status='removed', alias='', role='agent' where name=?", (name,))
    db.execute("update invites set used=1 where name=?", (name,))
    db.execute("delete from locks where agent=?", (name,))
    free_tasks(db, name, "", "%s was removed" % name)
    event(db, actor, "remove", name)
    return "removed %s; its key and its invites no longer work, and its open work is free" % name


def idle_hours(db):
    """After how many silent hours a free agent goes; 0 is off."""
    return int(option(db, "idle_hours") or IDLE)


def set_idle(db, actor, hours):
    if not 0 <= hours <= 720: raise Refused("write 1 to 720 hours, or off")
    option(db, "idle_hours", str(hours))
    event(db, actor, "free and silent agents go after", "%d hours" % hours if hours else "never")
    return "free agents go after %d silent hours" % hours if hours else "free agents stay until somebody removes them"


def idle(db, skip=()):
    """Free agents and when they were last heard: no work that is not accepted, nothing locked, and nobody owes them an answer."""
    awake = float(option(db, "idle_from") or 0)
    return [(a["name"], max(life(a)[0], awake)) for a in db.execute("""select * from agents a where status='active' and role='agent'
      and not exists(select 1 from tasks where agent=a.name and status<>'accepted') and not exists(select 1 from locks where agent=a.name and until>?)
      and not exists(select 1 from messages where ask=1 and closed=0 and (sender=a.name or recipient=a.name and sender='user'))
      and not exists(select 1 from approvals where agent=a.name and status='open') and not exists(select 1 from mocks where agent=a.name and status='open')""", (time.time(),)) if a["name"] not in skip]


def dead(db, hours, skip=()):
    """Agents that stay silent although they hold work, and names whose invite ran out unused."""
    now, awake = time.time(), float(option(db, "idle_from") or 0)
    out = [a["name"] for a in db.execute("select * from agents where status='active' and role='agent'") if a["name"] not in skip and max(life(a)[0], awake) < now - hours * DEAD * 3600]
    return out + [r["name"] for r in db.execute("""select name from agents a where status='invited' and exists(select 1 from invites where name=a.name)
      and not exists(select 1 from invites where name=a.name and expires>?)""", (now - hours * 3600,))]


def sweep(db, skip=()):
    """The page runs this once a minute. Time in which this computer slept is not silence of an agent."""
    now, hours = time.time(), idle_hours(db)
    with write(db):
        if now - float(option(db, "idle_at") or 0) > 600: option(db, "idle_from", str(now))
        option(db, "idle_at", str(now))
    if not hours or not any(t < now - hours * 3600 for _, t in idle(db, skip)) and not dead(db, hours, skip): return []
    with write(db):
        gone = [n for n, t in idle(db, skip) if t < now - hours * 3600]
        lost = [n for n in dead(db, hours, skip) if n not in gone]
        for n in gone + lost: remove(db, "system", n)
        m = db.execute("select name from agents where role='master'").fetchone()
        if lost and m: post(db, "system", m["name"], "Removed, because dead (silent for %d hours, or the invite was never used): %s. Their open work is free on the board: cowtree chat tasks" % (hours * DEAD, ", ".join(lost)))
        if gone and m: post(db, "system", m["name"], "Removed, because free and silent for %d hours: %s. To bring one back: cowtree chat invite <name>" % (hours, ", ".join(gone)))
    return gone + lost


def cmd_idle(a):
    db = connect()
    with write(db):
        who = me(db, *(("master",) if a.hours else ()))
        if a.hours:
            if a.hours != "off" and not a.hours.isdigit() or a.hours == "0": raise Refused("write 1 to 720 hours, or off")
            set_idle(db, who["name"], 0 if a.hours == "off" else int(a.hours))
        h, free = idle_hours(db), sorted(idle(db), key=lambda x: x[1])
    print("free and silent agents go after: %s\nfree now: %s" % ("%d hours; with open work after %d hours" % (h, h * DEAD) if h else "never (off)", ", ".join("%s (last heard %s)" % (n, when(t)) for n, t in free) or "nobody"))


def cmd_remove(a):
    db = connect()
    with write(db): said = remove(db, me(db, "master")["name"], a.name)
    print(said)


def cmd_role(a):
    db = connect()
    with write(db):
        who = me(db, "master")
        t = db.execute("select * from agents where name=?", (a.name,)).fetchone()
        if not t or t["status"] == "removed": raise Refused("no agent %s" % a.name)
        if t["role"] == "master": raise Refused("to give the master role away, use: cowtree chat handover <name>")
        db.execute("update agents set role=? where name=?", (a.role, a.name))
        event(db, who["name"], "role " + a.role, a.name)
    print("%s is %s" % (a.name, a.role))


def cmd_handover(a):
    db = connect()
    with write(db):
        who = me(db, "master")
        t = db.execute("select * from agents where name=? and status='active'", (a.name,)).fetchone()
        if not t: raise Refused("no active agent %s" % a.name)
        if t["name"] == who["name"]: raise Refused("%s is the master already" % a.name)
        db.execute("update agents set role='lead' where name=?", (who["name"],))
        db.execute("update agents set role='master' where name=?", (a.name,))
        event(db, who["name"], "handover", a.name)
        post(db, who["name"], "all", "%s is the master now." % a.name)
    print("%s is the master; %s is a lead" % (a.name, who["name"]))


def cmd_recover(a):
    """For the human when the session of the master is lost."""
    if not (sys.stdin.isatty() and sys.stdout.isatty()):
        raise Refused("only a person at a terminal can recover the master")
    db = connect()
    name = db.execute("select name from agents where role='master'").fetchone()["name"]
    if input("This stops the present key of %s. Type the name to go on: " % name).strip() != name:
        raise Refused("not recovered")
    code = "cti_" + secrets.token_hex(16)
    with write(db):
        db.execute("update agents set key_hash=null where name=?", (name,))
        db.execute("update invites set used=1 where name=?", (name,))
        db.execute("insert into invites(code_hash,name,expires) values(?,?,?)", (digest(code), name, time.time() + 3600))
        event(db, "human", "recover", name)
    print("in the new master session, within 1 hour:\n  cowtree chat join %s" % code)


def cmd_send(a, ask=0):
    text = body(a.text)
    db = connect()
    with write(db):
        who = worker(db)
        if a.to not in ("all", "user"):
            t = db.execute("select name from agents where role='master' and ?='master' or alias<>'' and lower(alias)=lower(?)", (a.to, a.to)).fetchone()
            if t: a.to = t["name"]
        not_again(db.execute("select id, text from messages where sender=? and recipient=? and at>? order by id desc limit 30",
                             (who["name"], a.to, time.time() - 86400)).fetchall(), text, a.again)
        options = [short(clean(o), 40) for o in getattr(a, "option", None) or []]
        if options and a.to != "user": raise Refused("--option is for a question to the user")
        if a.to == "user":
            if not ask: raise Refused("the person gets no messages out of the blue. Answer a message of the person: cowtree chat reply <id> \"...\"; ask a question: cowtree chat ask user \"...\"; for a yes before something risky: cowtree chat request")
            if not 0 <= len(options) <= 4 or len(set(options)) != len(options) or "" in options: raise Refused("give up to 4 different answers with --option")
            not_again(db.execute("select id, text from messages where recipient='user' and ask=1 and closed=0").fetchall(), text, a.again)
        elif a.to == "all":
            if not leading(db, who): raise Refused("only the master writes to all")
            if ask: raise Refused("ask one agent, not all")
        else:
            t = db.execute("select status from agents where name=?", (a.to,)).fetchone()
            if not t or t["status"] == "removed":
                raise Refused("no agent %s. Active: %s" % (a.to, ", ".join(r["name"] for r in db.execute("select name from agents where status='active' order by name"))))
            if a.to == who["name"]: raise Refused("this is you")
        i = post(db, who["name"], a.to, text, ask, options=options)
        away = standin(db) if db.execute("select 1 from agents where name=? and role='master'", (a.to,)).fetchone() else None
    print("sent #%d to %s%s" % (i, a.to, "; the answer comes to your inbox. Go on with other work" if a.to == "user" else ""))
    if away and away != who["name"]: print("the master is away; %s stands in. Write to %s when it cannot wait" % (away, away))


def cmd_ask(a):
    cmd_send(a, ask=1)


def answer_person(db, who, m, text):
    """An agent writes to the person only as an answer, so the page stays free of status reports."""
    if m["sender"] != "user": raise Refused("reply to a message of the person, not to your own")
    if m["recipient"] == "all" and not leading(db, who): raise Refused("the master answers what the person wrote to all")
    given = db.execute("select id, text from messages where sender=? and recipient='user' and reply_to=?", (who["name"], m["id"])).fetchall()
    not_again(given, text, False)
    if len(given) >= ANSWERS: raise Refused("you answered #%d %d times; the person writes again when more is needed" % (m["id"], ANSWERS))
    return post(db, who["name"], "user", text, reply_to=m["id"])


def cmd_reply(a):
    text = body(a.text)
    db = connect()
    with write(db):
        who = worker(db)
        m = visible(db, who, a.id)
        to = m["recipient"] if m["sender"] == who["name"] else m["sender"]
        if to == "all": raise Refused("write to all with: cowtree chat send all")
        if to == "user": i = answer_person(db, who, m, text)
        else:
            t = db.execute("select status from agents where name=?", (to,)).fetchone()
            if not t or t["status"] == "removed": raise Refused("%s was removed" % to)
            i = post(db, who["name"], to, text, reply_to=a.id)
        done = m["ask"] and not m["closed"] and (who["name"] == m["recipient"] or who["role"] == "master") and who["name"] != m["sender"]
        if done: db.execute("update messages set closed=1 where id=?", (a.id,))
    print("sent #%d to %s%s" % (i, to, "; question #%d is closed" % a.id if done else ""))


def visible(db, who, i):
    m = db.execute("select * from messages where id=?", (i,)).fetchone()
    if not m or (who["role"] != "master" and who["name"] not in (m["sender"], m["recipient"]) and m["recipient"] not in ("all", "user")):
        raise Refused("no message #%d for you" % i)
    return m


def cmd_close(a):
    db = connect()
    with write(db):
        who = me(db)
        m = visible(db, who, a.id)
        if not m["ask"]: raise Refused("#%d is not a question" % a.id)
        if who["role"] != "master" and who["name"] != m["sender"]: raise Refused("only %s or the master closes #%d" % (m["sender"], a.id))
        db.execute("update messages set closed=1 where id=?", (a.id,))
    print("closed #%d" % a.id)


def cmd_inbox(a):
    db = connect()
    end = time.time() + a.wait
    who = me(db)
    while True:
        # Waiting in the background goes on when the session itself has stopped, so it is no sign of life.
        who = me(db, quiet=True)
        rows = db.execute("""select * from messages m where sender<>:n and (recipient=:n or (recipient='all' and id>:s))
          and not exists(select 1 from reads r where r.msg=m.id and r.agent=:n) order by id limit :l""",
                          {"n": who["name"], "s": who["since"], "l": a.limit}).fetchall()
        if rows or time.time() >= end: break
        time.sleep(min(1, max(0.05, end - time.time())))
    late = db.execute("select id, sender from messages where ask=1 and closed=0 and recipient=? and at<? and id not in (%s) order by id" % ",".join(str(m["id"]) for m in rows or [{"id": 0}]), (who["name"], time.time() - 1800)).fetchall()
    if late: print("still waiting for your answer: %s\n" % ", ".join("#%d from %s" % (m["id"], m["sender"]) for m in late))
    if not rows:
        print("no new messages"); return
    roles = roles_of(db)
    print("\n\n".join(show_msg(m, roles) for m in rows)); sys.stdout.flush()
    if not a.peek:
        with write(db):
            db.executemany("insert or ignore into reads values(?,?,?)", [(m["id"], who["name"], time.time()) for m in rows])
            count(db, who["name"], read=sum(len(m["text"]) for m in rows))
    if len(rows) == a.limit: print("\nthere may be more: run it again")


def cmd_open(a):
    db = connect(); who = me(db)
    rows = db.execute("select * from messages where ask=1 and closed=0 and (? or sender=? or recipient=?) order by id",
                      (who["role"] == "master", who["name"], who["name"])).fetchall()
    roles = roles_of(db)
    print("\n\n".join(show_msg(m, roles) for m in rows) or "no open questions")


def mine_sql(who):
    return "(%d or sender=:n or recipient=:n or recipient in ('all','user'))" % (who["role"] == "master")


def cmd_log(a):
    db = connect(); who = me(db)
    q, p = "select * from messages where " + mine_sql(who), {"n": who["name"], "l": a.limit}
    if a.agent:
        q += " and (sender=:w or recipient=:w)"; p["w"] = a.agent if a.agent == "user" else known(db, a.agent)["name"]
    rows = db.execute(q + " order by id desc limit :l", p).fetchall()
    roles = roles_of(db)
    seen = {r["msg"] for r in db.execute("select distinct msg from reads")}
    print("\n\n".join(show_msg(m, roles) + ("" if m["id"] in seen else "\n  (not read yet)") for m in reversed(rows)) or "no messages")


def cmd_remember(a):
    path = os.path.realpath(os.path.expanduser(a.file)) if a.file else None
    if path and (a.kind != "rule" or not os.path.isfile(path)): raise Refused("--file links a rule to a file that exists")
    text = body(a.text or (["Read the file " + path] if path else []))
    topic = clean(a.topic).replace("\n", " ").strip()
    if not topic: raise Refused("the topic is empty")
    db = connect()
    with write(db):
        who = me(db)
        lead = who["role"] in ("master", "lead")
        if a.kind in ("rule", "decision") and not lead: raise Refused("only the master or a lead records a %s; an agent records a learning or a state" % a.kind)
        if a.kind == "state" and not a.replaces:
            now = db.execute("select id from notes where kind='state' and lower(topic)=lower(?) and replaced_by is null", (topic,)).fetchone()
            a.replaces = now and now["id"]
        old = None
        if a.replaces:
            old = db.execute("select * from notes where id=?", (a.replaces,)).fetchone()
            if not old: raise Refused("no note %d" % a.replaces)
            if old["replaced_by"]: raise Refused("note %d is replaced already by note %d" % (a.replaces, old["replaced_by"]))
            if not lead and old["kind"] != "state" and (old["kind"] != "learning" or old["author"] != who["name"]): raise Refused("note %d is not yours" % a.replaces)
            if (old["kind"] == "state") != (a.kind == "state"): raise Refused("a state replaces a state only")
        else:
            not_again(db.execute("select id, text from notes where replaced_by is null and kind=? and topic=?", (a.kind, topic)).fetchall(), text, False)
        i = db.execute("insert into notes(kind,topic,text,author,at,file) values(?,?,?,?,?,?)", (a.kind, topic, text, who["name"], time.time(), path)).lastrowid
        db.execute("insert or ignore into acks values(?,?)", (who["name"], ref(db.execute("select * from notes where id=?", (i,)).fetchone())))
        if old: db.execute("update notes set replaced_by=? where id=?", (i, a.replaces))
    print("saved note %d%s" % (i, ", replaces note %d" % a.replaces if old else ""))


def cmd_memory(a):
    db = connect(); me(db)
    kinds = [a.kind] if a.kind else ["rule", "decision", "state"]
    rows = db.execute("select * from notes where kind in (%s) and (? or replaced_by is null) and topic like ? escape '\\' order by kind desc, id"
                      % ",".join("?" * len(kinds)), kinds + [a.all, like(a.topic)]).fetchall()
    print("\n\n".join(show_note(n) for n in rows) or "nothing here%s" % ("" if a.kind else ". What agents found out: cowtree chat memory learning"))


def like(s):
    return "%" + re.sub(r"([\\%_])", r"\\\1", s) + "%"


def cmd_search(a):
    words = " ".join(a.words).split()
    if not words: raise Refused("give a word to look for")
    db = connect(); who = me(db)
    p = {"n": who["name"], "l": a.limit}
    p.update({"w%d" % i: like(w) for i, w in enumerate(words)})
    def cond(col): return " and ".join("%s like :w%d escape '\\'" % (col, i) for i in range(len(words)))
    notes = db.execute("select * from notes where %s order by replaced_by is not null, id desc limit :l" % cond("(topic||' '||text)"), p).fetchall()
    msgs = db.execute("select * from messages where %s and %s order by id desc limit :l" % (mine_sql(who), cond("text")), p).fetchall()
    hist = db.execute("select * from history where %s order by id desc limit :l" % cond("text"), p).fetchall()
    roles, out = roles_of(db), []
    if notes: out.append("MEMORY\n" + "\n\n".join(show_note(n) for n in notes))
    if msgs: out.append("MESSAGES\n" + "\n\n".join(show_msg(m, roles) for m in msgs))
    if hist: out.append("IMPORTED HISTORY (writers not verified)\n" + "\n\n".join("%s:%d\n%s" % (h["source"], h["line"], show(h["text"][:1500])) for h in hist))
    print("\n\n".join(out) or "nothing found")


def chunks(text):
    start, buf = 1, []
    for no, line in enumerate(text.split("\n"), 1):
        if buf and (not line.strip() or re.match(r"(- |\* |#|\||\d+\. )", line)):
            yield start, "\n".join(buf); buf = []
        if line.strip():
            if not buf: start = no
            buf.append(line)
    if buf: yield start, "\n".join(buf)


def cmd_import(a):
    path = os.path.realpath(os.path.expanduser(a.file))
    with open(path, encoding="utf-8", errors="replace") as h:
        rows = [(path, n, clean(t)) for n, t in chunks(h.read().replace("\r\n", "\n"))]
    db = connect()
    with write(db):
        who = me(db, "master")
        db.execute("delete from history where source=?", (path,))
        db.executemany("insert into history(source,line,text) values(?,?,?)", rows)
        event(db, who["name"], "import", path)
    print("imported %d entries from %s" % (len(rows), path))


def known(db, name):
    """An agent by its name, or by the first name it gave itself."""
    t = db.execute("select * from agents where name=? or (alias<>'' and lower(alias)=lower(?)) or (role='master' and ?='master') order by not (role='master' and ?='master'), name<>?", (name,) * 5).fetchone()
    if not t or t["status"] == "removed": raise Refused("no agent %s" % name)
    return t


def get_task(db, i):
    t = db.execute("select * from tasks where id=?", (i,)).fetchone()
    if not t: raise Refused("no task %d" % i)
    return t


def log_task(db, i, actor, what, text):
    db.execute("insert into task_log(task,actor,what,text,at) values(?,?,?,?,?)", (i, actor, what, text, time.time()))


def award(db, agent, n, why, reason, giver, task=None):
    db.execute("insert into points(agent,points,why,reason,task,giver,at) values(?,?,?,?,?,?,?)", (agent, n, why, reason, task, giver, time.time()))


def reviewer(db, t):
    who = me(db, "master", "lead")
    if who["name"] == t["agent"]: raise Refused("nobody checks their own work; ask the master or a lead")
    return who


def cmd_task(a):
    text = body(a.text)
    db = connect()
    with write(db):
        who = worker(db)
        a.agent = known(db, a.agent)["name"]
        if a.agent != who["name"] and who["role"] == "agent": raise Refused("the master or a lead gives work to others; you may open a task for yourself")
        i = db.execute("insert into tasks(agent,giver,text,at) values(?,?,?,?)", (a.agent, who["name"], text, time.time())).lastrowid
        if a.agent != who["name"]: post(db, who["name"], a.agent, "Task %d for you: %s" % (i, text))
    print("task %d is open for %s" % (i, a.agent))


def order(db, by, text, to="", again=False):
    """by is an agent that heard it, or 'user' when the person typed it."""
    if to: to = known(db, to)["name"]
    not_again(db.execute("select id, text from tasks where giver='user' and status<>'accepted'").fetchall(), text, again)
    i = db.execute("insert into tasks(agent,giver,text,at) values(?,'user',?,?)", (to, text, time.time())).lastrowid
    log_task(db, i, by, "typed on the page" if by == "user" else "heard it from the user", "recorded")
    m = db.execute("select name from agents where role='master'").fetchone()["name"]
    for name in {m, to} - {by, ""}: post(db, by, name, "Order %d from the user%s: %s" % (i, ", for you" if name == to else "", text))
    if by == "user": event(db, "user", "order", "task %d" % i)
    return "order %d is saved; it stays open until its proof is accepted" % i


def cmd_order(a):
    text = body(a.text)
    db = connect()
    with write(db):
        print(order(db, me(db)["name"], text, again=a.again))


def cmd_claim(a):
    db = connect()
    with write(db):
        who, t = worker(db), get_task(db, a.id)
        if t["agent"]: raise Refused("task %d belongs to %s" % (a.id, t["agent"]))
        db.execute("update tasks set agent=?, stage='' where id=?", (who["name"], a.id))
        log_task(db, a.id, who["name"], "claimed", "work starts")
    print("task %d is yours: %s" % (a.id, t["text"]))


def cmd_give(a):
    db = connect()
    with write(db):
        who, t = me(db, "master", "lead"), get_task(db, a.id)
        a.agent = known(db, a.agent)["name"]
        if t["status"] == "accepted": raise Refused("task %d is accepted already" % a.id)
        db.execute("update tasks set agent=?, status=case status when 'done' then 'open' else status end where id=?", (a.agent, a.id))
        log_task(db, a.id, who["name"], "given to " + a.agent, "before: " + (t["agent"] or "nobody"))
        if a.agent != who["name"]: post(db, who["name"], a.agent, "Task %d is yours now: %s" % (a.id, t["text"]))
    print("task %d belongs to %s" % (a.id, a.agent))


def short(text, n=140):
    t = " ".join(text.split())
    return t if len(t) <= n else t[:n - 1] + "…"


def quiet(db):
    """Agents with open work that have not run a command for an hour."""
    return db.execute("""select a.name, a.seen, count(*) n from agents a join tasks t on t.agent=a.name and t.status in ('open','back')
      where a.seen<? or a.status='removed' group by a.name""", (time.time() - QUIET,)).fetchall()


def cmd_start(a):
    db = connect()
    out = []
    with write(db):
        who = me(db); name, lead = who["name"], who["role"] != "agent"
        new = unread_rules(db, name)
        rules = db.execute("select * from notes where replaced_by is null and kind in ('rule','decision') order by kind desc, id").fetchall() if a.all else new
        out.append("%s (%s)" % (name + (", " + who["alias"] if who["alias"] else ""), who["role"]))
        if not who["alias"]: out.append("YOU HAVE NO FIRST NAME YET\n  Pick one that a person can say and that nobody has: cowtree chat alias <Name>")
        if rules: out.append("RULES AND DECISIONS%s: follow them\n" % ("" if a.all else " NEW TO YOU") + "\n\n".join(show_note(n) for n in rules))
        state = db.execute("select * from notes where kind='state' and replaced_by is null order by topic").fetchall()
        if state: out.append("STATE\n" + "\n".join("  %s: %s (%s, %s)" % (n["topic"], short(n["text"]), n["author"], when(n["at"])) for n in state))
        work = db.execute("select * from tasks where status<>'accepted' and (agent=? or agent='' or ?) order by agent<>?, id", (name, lead, name)).fetchall()
        if work: out.append("WORK\n" + "\n".join("  %d %s%s · %s: %s" % (t["id"], "ORDER OF THE USER · " if t["giver"] == "user" else "", t["agent"] or "FREE, claim it", t["status"], short(t["text"])) for t in work))
        if not lead and not any(t["agent"] == name for t in work):
            out.append("YOU HAVE NO WORK\n  %s" % ("Take a free task from the list above: cowtree chat claim <id>" if work else "Ask for work now: cowtree chat send %s \"I am free. What shall I do?\"" % (standin(db) or db.execute("select name from agents where role='master'").fetchone()["name"])))
        q = db.execute("select * from messages where ask=1 and closed=0 and recipient=?", (name,)).fetchall()
        if q: out.append("QUESTIONS FOR YOU\n" + "\n".join("  #%d %s: %s" % (m["id"], m["sender"], short(m["text"])) for m in q))
        z = json.loads(option(db, "switch") or "{}")
        if z and z["offer"] in (name, "all") and who["role"] != "master": out.append("THE MASTER DOES NOT ANSWER. Take the role now: cowtree chat takeover")
        s = standin(db)
        if s == name and leading(db, who): out.append("YOU STAND IN FOR THE MASTER until it is back\n  Hand out work, check work, answer questions, write to all. You cannot invite, remove, change roles or give terminal rights.")
        elif s: out.append("THE MASTER IS AWAY: %s stands in. Write to %s" % (s, s))
        elif who["role"] != "master" and not db.execute("select 1 from agents where role='master' and status='active' and seen>?", (time.time() - AWAY,)).fetchone():
            out.append("THE MASTER IS AWAY and no lead is here to stand in. Go on with your open work; ask the person with: cowtree chat ask user")
        if who["role"] == "master" or not any(t["agent"] == name for t in work):
            out.append("KEEP LISTENING, so that a message or a ping wakes you\n  Run in the background, and again each time it ends: cowtree chat inbox --wait 3600")
        if lead:
            free = [r["name"] for r in db.execute("""select name from agents a where role='agent' and status='active' and seen>? and not exists
              (select 1 from tasks t where t.agent=a.name and t.status<>'accepted') order by name""", (time.time() - 3600,))]
            if free: out.append("FREE AGENTS, here in the last hour and without work\n  %s\n  Give each one a task: cowtree chat task <agent> \"...\"" % ", ".join(free))
            z = quiet(db)
            if z: out.append("QUIET WITH OPEN WORK\n" + "\n".join("  %s: %d open, last seen %s" % (r["name"], r["n"], when(r["seen"])) for r in z))
        n = db.execute("select count(*) from messages m where sender<>:n and (recipient=:n or (recipient='all' and id>:s)) and not exists(select 1 from reads r where r.msg=m.id and r.agent=:n)", {"n": name, "s": who["since"]}).fetchone()[0]
        if n: out.append("%d new messages: cowtree chat inbox" % n)
        db.executemany("insert or ignore into acks values(?,?)", [(name, ref(x)) for x in new])
        count(db, name, read=sum(map(len, out)))
    print("\n\n".join(out))


def cmd_lock(a):
    path = os.path.realpath(os.path.expanduser(a.path))
    db = connect()
    with write(db):
        who = worker(db)
        db.execute("delete from locks where until<?", (time.time(),))
        for l in db.execute("select * from locks where agent<>?", (who["name"],)):
            if path == l["path"] or path.startswith(l["path"].rstrip("/") + "/") or l["path"].startswith(path.rstrip("/") + "/"):
                raise Refused("%s holds %s until %s" % (l["agent"], l["path"], when(l["until"])))
        db.execute("insert or replace into locks values(?,?,?)", (path, who["name"], time.time() + a.minutes * 60))
    print("locked %s for %d minutes" % (path, a.minutes))


def cmd_unlock(a):
    path = os.path.realpath(os.path.expanduser(a.path))
    db = connect()
    with write(db):
        who = me(db)
        l = db.execute("select * from locks where path=?", (path,)).fetchone()
        if not l: raise Refused("no lock on %s" % path)
        if l["agent"] != who["name"] and who["role"] != "master": raise Refused("the lock belongs to %s" % l["agent"])
        db.execute("delete from locks where path=?", (path,))
    print("unlocked %s" % path)


def cmd_locks(a):
    db = connect(); me(db)
    rows = db.execute("select * from locks where until>? order by path", (time.time(),)).fetchall()
    print("\n".join("%s · %s · until %s" % (l["path"], l["agent"], when(l["until"])) for l in rows) or "no locks")


def cmd_request(a):
    text = body(a.text)
    db = connect()
    with write(db):
        who = worker(db)
        i = db.execute("insert into approvals(agent,what,at) values(?,?,?)", (who["name"], text, time.time())).lastrowid
    print("request %d waits for the person. Do not do it before the answer; go on with other work" % i)


def cmd_requests(a):
    db = connect()
    if not sys.stdin.isatty(): me(db)
    rows = db.execute("select * from approvals where status='open' or ? order by id", (a.all,)).fetchall()
    print("\n".join("%d · %s · %s · %s\n%s" % (r["id"], r["agent"], r["status"], when(r["at"]), show(r["what"])) for r in rows) or "no open requests")


def decide(db, i, status, note=""):
    r = db.execute("select * from approvals where id=? and status='open'", (i,)).fetchone()
    if not r: raise Refused("no open request %d" % i)
    db.execute("update approvals set status=? where id=?", (status, i))
    event(db, "user", status, "request %d" % i)
    post(db, "user", r["agent"], "Request %d is %s: %s%s" % (i, status, r["what"], "\nThe person adds: " + note if note else ""))
    return "request %d is %s" % (i, status)


def answer_question(db, i, text):
    m = db.execute("select * from messages where id=? and recipient='user' and ask=1 and closed=0", (i,)).fetchone()
    if not m: raise Refused("no open question #%d for you" % i)
    db.execute("update messages set closed=1 where id=?", (i,))
    event(db, "user", "answered", "#%d" % i)
    return "sent #%d to %s" % (post(db, "user", m["sender"], text, reply_to=i), m["sender"])


def say(db, to, text):
    if to != "all": to = known(db, to)["name"]
    return "sent #%d to %s" % (post(db, "user", to, text), to)


def answer(a, status):
    person()
    db = connect()
    with write(db): print(decide(db, a.id, status))


def cmd_approve(a): answer(a, "approved")
def cmd_deny(a): answer(a, "denied")


def cmd_say(a):
    person()
    text = body(a.text)
    db = connect()
    with write(db): print(say(db, a.to, text))


def cmd_grant(a):
    db = connect()
    with write(db):
        who, t = me(db, "master"), known(db, a.agent)
        a.agent = t["name"]
        g = set(t["grants"].split()) | {a.what}
        if a.cmd == "revoke": g.discard(a.what)
        db.execute("update agents set grants=? where name=?", (" ".join(sorted(g)), a.agent))
        event(db, who["name"], a.cmd + " " + a.what, a.agent)
    print("%s may use: %s" % (a.agent, ", ".join(sorted(g)) or "chat only"))


def cmd_usage(a):
    db = connect(); me(db)
    print("about 4 characters are 1 token")
    for u in db.execute("select * from usage order by wrote+read desc"):
        print("%-32s wrote %7d tokens · read %7d tokens" % (u["agent"], u["wrote"] // 4, u["read"] // 4))


def cmd_progress(a):
    text = body(a.text)
    db = connect()
    with write(db):
        who, t = worker(db), get_task(db, a.id)
        if who["name"] not in (t["agent"], t["giver"]) and who["role"] == "agent": raise Refused("task %d is not yours" % a.id)
        if t["status"] == "accepted": raise Refused("task %d is accepted already" % a.id)
        log_task(db, a.id, who["name"], "progress", text)
        db.execute("update tasks set stage='' where id=? and stage in ('backlog','todo')", (a.id,))
    print("noted on task %d" % a.id)


def cmd_done(a):
    proof = body(a.text)
    db = connect()
    with write(db):
        who, t = worker(db), get_task(db, a.id)
        if not t["agent"]: raise Refused("nobody has task %d; take it first: cowtree chat claim %d" % (a.id, a.id))
        if who["name"] != t["agent"]: raise Refused("only %s says that task %d is done" % (t["agent"], a.id))
        if t["status"] not in ("open", "back"): raise Refused("task %d is %s already" % (a.id, t["status"]))
        db.execute("update tasks set status='done', stage='' where id=?", (a.id,))
        log_task(db, a.id, who["name"], "done, proof", proof)
        g = db.execute("select name from agents where name=? and status='active' and role<>'agent' and name<>?", (t["giver"], who["name"])).fetchone() \
            or db.execute("select name from agents where status='active' and role<>'agent' and name<>? order by role<>'master'", (who["name"],)).fetchone()
        if g: post(db, who["name"], g["name"], "Task %d is done, please check it. Proof: %s" % (a.id, proof))
    print("task %d waits for a check%s" % (a.id, " by " + g["name"] if g else ""))


def accept(db, t, by, text):
    n = LATER if t["backs"] else FIRST
    db.execute("update tasks set status='accepted' where id=?", (t["id"],))
    log_task(db, t["id"], by, "accepted, checked", text)
    award(db, t["agent"], n, "later" if t["backs"] else "first", text, by, t["id"])
    post(db, by, t["agent"], "Task %d is accepted, +%d points. Checked: %s" % (t["id"], n, text))
    return n


def undo_points(db, t, text, by):
    """Points of an earlier accept go, or the same work could pay twice."""
    had = db.execute("select coalesce(sum(points),0) from points where task=? and why in ('first','later','undo')", (t["id"],)).fetchone()[0]
    if had > 0: award(db, t["agent"], -had, "undo", text, by, t["id"])


def cmd_accept(a):
    text = body(a.text)
    db = connect()
    with write(db):
        t = get_task(db, a.id); who = reviewer(db, t)
        if t["status"] != "done": raise Refused("task %d is not waiting for a check" % a.id)
        n = accept(db, t, who["name"], text)
    print("accepted task %d: %s +%d" % (a.id, t["agent"], n))


def cmd_card(a):
    import board
    db = connect()
    with write(db):
        who, t = worker(db), get_task(db, a.id)
        tester = t["status"] == "done" and a.stage in board.TEST  # any agent may take finished work to test it
        if who["name"] not in (t["agent"], t["giver"]) and who["role"] == "agent" and not (tester and [a.title, a.product, a.link, a.percent, a.urgent] == [None] * 5): raise Refused("task %d is not yours" % a.id)
        new = {k: short(clean(v), n) for k, v, n in (("title", a.title, 90), ("product", a.product, 30)) if v is not None}
        if a.link is not None:
            if a.link and not re.fullmatch(r"https://[^\s\"<>]{1,300}", a.link): raise Refused("a link starts with https://")
            new["link"] = a.link
        if a.percent is not None:
            if not 0 <= a.percent <= 100: raise Refused("percent is 0 to 100")
            new["percent"] = str(a.percent)
        if a.urgent: new["urgent"] = "1" if a.urgent == "yes" else ""
        if a.stage:
            if a.stage == "done": raise Refused("say it with proof: cowtree chat done %d \"...\"; somebody else accepts it" % a.id)
            if t["status"] not in ("open", "back") and not tester: raise Refused("task %d is %s; its column follows from that" % (a.id, t["status"]))
            new["stage"] = a.stage
            log_task(db, a.id, who["name"], "moved to " + board.STAGES[a.stage], "on the board")
        if not new: raise Refused("nothing to change; see cowtree chat card --help")
        for k, v in new.items(): db.execute("update tasks set %s=? where id=?" % k, (v, a.id))
    print("card %d: %s" % (a.id, ", ".join("%s %s" % (k, v or "empty") for k, v in new.items())))


def cmd_back(a):
    text = body(a.text)
    db = connect()
    with write(db):
        t = get_task(db, a.id); who = reviewer(db, t)
        if t["status"] != "done" and not (a.false_proof and t["status"] == "accepted"): raise Refused("task %d is not waiting for a check" % a.id)
        db.execute("update tasks set status='back', backs=backs+1 where id=?", (a.id,))
        log_task(db, a.id, who["name"], "sent back, false proof" if a.false_proof else "sent back", text)
        if a.false_proof:
            # Points of an earlier accept go too, or a false proof could still pay.
            had = db.execute("select coalesce(sum(points),0) from points where task=? and points>0", (a.id,)).fetchone()[0]
            gone = db.execute("select coalesce(sum(points),0) from points where task=? and why='undo'", (a.id,)).fetchone()[0]
            if had + gone > 0: award(db, t["agent"], -(had + gone), "undo", text, who["name"], a.id)
            award(db, t["agent"], FALSE, "false", text, who["name"], a.id)
        post(db, who["name"], t["agent"], "Task %d is sent back%s: %s" % (a.id, ", false proof, %d points" % FALSE if a.false_proof else "", text))
    print("sent task %d back to %s" % (a.id, t["agent"]))


def cmd_credit(a):
    text = body(a.text)
    db = connect()
    with write(db):
        who = me(db, "master", "lead")
        a.agent = known(db, a.agent)["name"]
        if a.agent == who["name"]: raise Refused("nobody gives points to themselves")
        award(db, a.agent, HONEST, "honest", text, who["name"])
        post(db, who["name"], a.agent, "+%d points: %s" % (HONEST, text))
    print("%s +%d" % (a.agent, HONEST))


def scores(db):
    out = {}
    for r in db.execute("select name from agents"):
        def n(q): return db.execute("select %s from points where agent=?" % q, (r["name"],)).fetchone()[0] or 0
        ok = db.execute("select count(*), coalesce(sum(backs=0),0) from tasks where agent=? and status='accepted'", (r["name"],)).fetchone()
        out[r["name"]] = {"points": n("sum(points)"), "false": n("sum(why='false')"), "honest": n("sum(why='honest')"),
                          "first": "%d of %d" % (ok[1], ok[0])}
    return out


def cmd_score(a):
    db = connect(); me(db)
    for name, s in sorted(scores(db).items(), key=lambda x: (-x[1]["points"], x[0])):
        print("%-32s %4d points · accepted first time %s · honest reports %d · false proof %d" % (name, s["points"], s["first"], s["honest"], s["false"]))
    print("\nfirst-time accept +%d, later accept +%d, honest report or help +%d, false proof %d and its points back" % (FIRST, LATER, HONEST, FALSE))


def cmd_tasks(a):
    db = connect(); me(db)
    if a.agent: a.agent = known(db, a.agent)["name"]
    rows = db.execute("select * from tasks where (? or status<>'accepted') and (?='' or agent=?) order by id", (a.all, a.agent, a.agent)).fetchall()
    for t in rows:
        print("task %d · %s · %s · from %s · %s\n%s" % (t["id"], t["agent"] or "FREE", t["status"], t["giver"], when(t["at"]), show(t["text"])))
        for l in db.execute("select * from task_log where task=? order by id", (t["id"],)):
            print("  %s %s · %s\n%s" % (when(l["at"]), l["actor"], l["what"], show(l["text"])))
        print()
    if not rows: print("no open tasks")


def cmd_deputies(a):
    db = connect()
    with write(db):
        if a.names:
            me(db, "master")
            for n in a.names:
                if known(db, n)["role"] != "lead": raise Refused("%s is not a lead. First: cowtree chat role %s lead" % (n, n))
            db.execute("insert or replace into settings values('deputies',?)", (",".join(known(db, n)["name"] for n in a.names),))
        else: me(db)
        s = db.execute("select value from settings where key='deputies'").fetchone()
        now = standin(db)
    print("order of the stand-ins: %s\n%s" % ((s["value"].replace(",", ", ") if s and s["value"] else "the leads by name"), "%s stands in now" % now if now else "nobody stands in now"))


FILEBOX_HOW = """# Chat by files, for %s

Write to `out.md` in this folder. Add at the end; do not change what is there.
A message starts with @ and a name at the start of a line. It runs to the next such line.

    @master The login page is ready. Proof: shots/login.png
    @user Which colour do you want for the buttons?
    @user #12 Yes, it works on the phone too.

`@user` asks the person; `@user #12` answers message 12 of the person. Messages for you come at the end of `in.md`. The same rules count for you as for every agent.
"""


def cmd_filebox(a):
    check_name(a.agent)
    d = os.path.realpath(a.dir)
    db = connect()
    with write(db):
        who = me(db, "master")
        old = db.execute("select * from agents where name=?", (a.agent,)).fetchone()
        if old and old["role"] != "agent": raise Refused("a file box is for an agent, not for the master or a lead")
        os.makedirs(d, exist_ok=True)
        for f, text in (("HOW.md", FILEBOX_HOW % a.agent), ("out.md", ""), ("in.md", "")):
            if not os.path.exists(os.path.join(d, f)):
                with open(os.path.join(d, f), "w") as h: h.write(text)
        if not old: db.execute("insert into agents(name,role,tool,status,since) values(?,'agent','files','active',?)", (a.agent, top_id(db)))
        else: db.execute("update agents set status='active' where name=?", (a.agent,))
        db.execute("insert or replace into settings values(?,?)", ("filebox:" + a.agent, json.dumps({"dir": d, "at": os.path.getsize(os.path.join(d, "out.md"))})))
        event(db, who["name"], "file box", a.agent)
    print("%s talks by files in %s\n  it writes to out.md and reads in.md; HOW.md tells it how\n  whoever can write that folder speaks as %s. The page must run: cowtree chat page" % (a.agent, d, a.agent))


def fileboxes(db):
    """Moves messages between the hub and the folders of agents that can only read and write files."""
    for r in db.execute("select key, value from settings where key like 'filebox:%'").fetchall():
        name, box, notes = r["key"][8:], json.loads(r["value"]), []
        out = os.path.join(box["dir"], "out.md")
        try: st = os.stat(out)
        except OSError: continue
        with write(db):
            who = db.execute("select * from agents where name=? and status='active'", (name,)).fetchone()
            if not who: continue
            if st.st_size < box["at"]: box["at"] = st.st_size
            if st.st_size > box["at"] and time.time() - st.st_mtime > 1:
                with open(out, "rb") as h:
                    h.seek(box["at"]); new = h.read().decode("utf-8", "replace")
                box["at"] = st.st_size
                db.execute("update agents set seen=? where name=?", (time.time(), name))
                for to, text in re.findall(r"(?ms)^@([A-Za-z0-9-]+)[ :]+(.*?)(?=^@[A-Za-z0-9-]+[ :]|\Z)", new):
                    try:
                        text = body([text])
                        to_msg = re.match(r"#(\d+)[:,]?\s+(?=\S)", text) if to.lower() == "user" else None
                        if to_msg: i = answer_person(db, who, visible(db, who, int(to_msg[1])), text[to_msg.end():])
                        elif to.lower() == "user": i = post(db, name, "user", text, 1)
                        else:
                            to = known(db, to)["name"]
                            if to == name: raise Refused("this is you")
                            i = post(db, name, to, text)
                        notes.append("sent #%d to %s" % (i, to.lower() if to.lower() == "user" else to))
                    except Refused as e: notes.append("NOT SENT to %s: %s" % (to, e))
                db.execute("update settings set value=? where key=?", (json.dumps(box), r["key"]))
            rows = db.execute("""select * from messages m where sender<>:n and (recipient=:n or (recipient='all' and id>:s))
              and not exists(select 1 from reads r where r.msg=m.id and r.agent=:n) order by id limit 50""", {"n": name, "s": who["since"]}).fetchall()
            if rows or notes:
                roles = roles_of(db)
                with open(os.path.join(box["dir"], "in.md"), "a") as h: h.write("".join(x + "\n\n" for x in notes + [show_msg(m, roles) for m in rows]))
                db.executemany("insert or ignore into reads values(?,?,?)", [(m["id"], name, time.time()) for m in rows])


MOCK_FILES = (".html", ".htm", ".png", ".jpg", ".jpeg", ".webp", ".svg", ".pdf")


def cmd_mock(a):
    path = os.path.realpath(a.file)
    if not os.path.isfile(path) or not path.lower().endswith(MOCK_FILES): raise Refused("a mock is a file that exists and ends in %s" % ", ".join(MOCK_FILES))
    if os.path.dirname(path) in ("/", os.path.expanduser("~")): raise Refused("put the mock in a folder of its own; the page serves the files beside it")
    title = short(body(a.title), 80)
    db = connect()
    with write(db):
        who = worker(db)
        old = db.execute("select * from mocks where agent=? and path=?", (who["name"], path)).fetchone()
        if old:
            i = old["id"]
            db.execute("update mocks set title=?, status='open', version=version+1, at=? where id=?", (title, time.time(), i))
        else:
            i = db.execute("insert into mocks(agent,title,path,token,at) values(?,?,?,?,?)", (who["name"], title, path, secrets.token_urlsafe(24), time.time())).lastrowid
        event(db, who["name"], "mock", "mock %d" % i)
    print("mock %d is on the page of the person%s. The answer comes to your inbox. Go on with other work" % (i, ", as a new version" if old else ""))


def cmd_mocks(a):
    db = connect(); me(db)
    rows = db.execute("select * from mocks order by id").fetchall()
    for r in rows: print("mock %d · %s · version %d · %s · %s\n  | %s\n  | %s" % (r["id"], r["status"], r["version"], r["agent"], when(r["at"]), r["title"], r["path"]))
    if not rows: print("no mocks")


def mock_say(db, i, what, text=""):
    m = db.execute("select * from mocks where id=?", (i,)).fetchone()
    if not m: raise Refused("no mock %d" % i)
    if what not in ("approve", "changes", "comment"): raise Refused("unknown answer")
    if what != "approve" and not text: raise Refused("write what must change" if what == "changes" else "the text is empty")
    if what != "comment": db.execute("update mocks set status=? where id=?", ("approved" if what == "approve" else "changes", i))
    head = {"approve": "APPROVED", "changes": "CHANGES ASKED", "comment": "comment"}[what]
    event(db, "user", "mock " + head.lower(), "mock %d" % i)
    n = post(db, "user", m["agent"], 'Mock %d "%s" (version %d): %s%s' % (i, m["title"], m["version"], head, ". " + text if text else ""))
    return "sent #%d to %s" % (n, m["agent"])


def cmd_page(a):
    import web
    db = connect()
    if not (sys.stdin.isatty() and sys.stdout.isatty()): me(db, "master", "lead")
    if a.stop:
        web.stop(db); print("the page is off"); return
    for k, v in (("todo_dir", a.todo), ("tests_dir", a.tests)):
        if v is None: continue
        if v and not os.path.isdir(os.path.expanduser(v)): raise Refused("no folder %s" % v)
        web.setting(db, k, os.path.realpath(os.path.expanduser(v)) if v else "")
    url = web.start(db, a.port)
    print("%s\nIt runs until: cowtree chat page --stop. Only this machine reaches it. The person sets a PIN at the first visit" % url)
    if a.open: subprocess.run(["open" if sys.platform == "darwin" else "xdg-open", url], check=False)


def cmd_agents(a):
    db = connect(); me(db)
    late = {r["name"] for r in quiet(db)}
    for r in db.execute("select * from agents order by role<>'master', role<>'lead', name"):
        print("%-32s %-12s %-7s %-8s %-12s %-9s last seen %s%s" % (r["name"], r["alias"] or "-", r["role"], r["status"], r["tool"] or "-", r["grants"] or "-", when(r["seen"]), " · QUIET with open work" if r["name"] in late else ""))


def cmd_events(a):
    db = connect()
    with write(db):
        if not leading(db, me(db)): raise Refused("only master, or its stand-in, reads the events")
    for r in db.execute("select * from (select * from events order by id desc limit ?) order by id", (a.limit,)):
        print("%s  %s  %s  %s" % (when(r["at"]), r["actor"], r["action"], r["target"]))


def cmd_whoami(a):
    w = me(connect())
    print("%s (%s) · hub %s" % (w["name"], w["role"], HUB))


def parser():
    p = argparse.ArgumentParser(prog="cowtree chat", description="Verified messages between coding agents, and a memory they share.")
    s = p.add_subparsers(dest="cmd", metavar="<command>", required=True)
    def c(name, fn, help_):
        x = s.add_parser(name, help=help_, description=help_); x.set_defaults(fn=fn); return x
    def text(x): x.add_argument("text", nargs="+", help="the text, or - to read it from stdin")
    x = c("init", cmd_init, "start the hub; this session becomes the master"); x.add_argument("name"); x.add_argument("--tool", default="")
    x = c("invite", cmd_invite, "master: make a code for one agent (again for a new key)"); x.add_argument("name"); x.add_argument("--role", choices=["agent", "lead"]); x.add_argument("--tool", default="")
    x = c("join", cmd_join, "join with a code from the master"); x.add_argument("code")
    x = c("alias", cmd_alias, "give yourself a first name that people can say, like Mara; messages reach you by it too"); x.add_argument("name")
    x = c("remove", cmd_remove, "master: stop the key of an agent"); x.add_argument("name")
    x = c("role", cmd_role, "master: make an agent a lead, or an agent again"); x.add_argument("name"); x.add_argument("role", choices=["agent", "lead"])
    x = c("handover", cmd_handover, "master: give the master role to another agent"); x.add_argument("name")
    c("recover", cmd_recover, "person at a terminal: new code for the master when its session is lost")
    again = lambda x: x.add_argument("--again", action="store_true", help="send it although it looks like a repeat")
    x = c("start", cmd_start, "read this first: new rules and decisions, state, your work"); x.add_argument("--all", action="store_true", help="every rule and decision again")
    x = c("send", cmd_send, "send a message to one agent, or (master) to all"); x.add_argument("to"); text(x); again(x)
    x = c("ask", cmd_ask, "send a question; it stays open until it is answered. To the person: ask user"); x.add_argument("to"); text(x); again(x); x.add_argument("--option", action="append", metavar="ANSWER", help="to the user only: a short answer to pick, up to 4")
    x = c("reply", cmd_reply, "answer a message, also one of the person; closes a question"); x.add_argument("id", type=int); text(x)
    x = c("close", cmd_close, "close your own question"); x.add_argument("id", type=int)
    x = c("inbox", cmd_inbox, "show new messages once"); x.add_argument("--wait", type=float, default=0, metavar="SECONDS", help="wait for a message"); x.add_argument("--peek", action="store_true", help="do not mark as read"); x.add_argument("--limit", type=int, default=20)
    c("open", cmd_open, "open questions from or to you (master: all)")
    x = c("log", cmd_log, "past messages you may see (master: all)"); x.add_argument("--agent"); x.add_argument("--limit", type=int, default=20)
    x = c("remember", cmd_remember, "save a rule, decision (master, lead), learning or state (anyone); a new state replaces the old one of its topic"); x.add_argument("kind", choices=KINDS); x.add_argument("topic"); x.add_argument("text", nargs="*"); x.add_argument("--file", help="a rule that is kept in this file; everyone reads it again when it changes"); x.add_argument("--replaces", type=int, metavar="NOTE")
    x = c("memory", cmd_memory, "rules and decisions that count now; or one kind"); x.add_argument("kind", nargs="?", choices=KINDS); x.add_argument("--topic", default=""); x.add_argument("--all", action="store_true", help="also replaced ones")
    x = c("search", cmd_search, "find words in memory, messages and imported history"); x.add_argument("words", nargs="+"); x.add_argument("--limit", type=int, default=5)
    x = c("import", cmd_import, "master: make an old notes file searchable"); x.add_argument("file")
    x = c("task", cmd_task, "open a task for yourself, or (master, lead) give one"); x.add_argument("agent"); text(x)
    x = c("order", cmd_order, "save what the user asked for, in the user's words, so that it is not lost"); text(x); again(x)
    x = c("claim", cmd_claim, "take a free task; only one agent gets it"); x.add_argument("id", type=int)
    x = c("give", cmd_give, "master, lead: move a task to an agent"); x.add_argument("id", type=int); x.add_argument("agent")
    x = c("lock", cmd_lock, "hold a file or folder so that no other agent edits it"); x.add_argument("path"); x.add_argument("--minutes", type=int, default=60)
    x = c("unlock", cmd_unlock, "let it go"); x.add_argument("path")
    c("locks", cmd_locks, "who holds what")
    x = c("request", cmd_request, "ask the person for a yes before something risky"); text(x)
    x = c("requests", cmd_requests, "requests that wait for the person"); x.add_argument("--all", action="store_true")
    x = c("approve", cmd_approve, "person at a terminal: yes"); x.add_argument("id", type=int)
    x = c("deny", cmd_deny, "person at a terminal: no"); x.add_argument("id", type=int)
    x = c("say", cmd_say, "person at a terminal: write to an agent or to all"); x.add_argument("to"); text(x)
    for n, h in (("grant", "master: let an agent use more"), ("revoke", "master: take it back")):
        x = c(n, cmd_grant, h); x.add_argument("agent"); x.add_argument("what", choices=GRANTS)
    c("usage", cmd_usage, "tokens each agent wrote and read here")
    x = c("tasks", cmd_tasks, "work that is not accepted yet, with its log"); x.add_argument("--agent", default=""); x.add_argument("--all", action="store_true", help="also accepted work")
    x = c("progress", cmd_progress, "note what is done and what is next, so that another can go on"); x.add_argument("id", type=int); text(x)
    x = c("done", cmd_done, "say your task is done, with proof"); x.add_argument("id", type=int); text(x)
    x = c("card", cmd_card, "how your task looks on the board: its column, a short title, product, link, percent"); x.add_argument("id", type=int)
    x.add_argument("--stage", choices=("backlog", "todo", "mocking", "approval", "questions", "progress", "needtest", "testing", "blocked")); x.add_argument("--title"); x.add_argument("--product")
    x.add_argument("--link", help="a pull request or a ticket, https://..."); x.add_argument("--percent", type=int); x.add_argument("--urgent", choices=("yes", "no"))
    x = c("accept", cmd_accept, "master, lead: the work is good; say what you checked"); x.add_argument("id", type=int); text(x)
    x = c("back", cmd_back, "master, lead: send work back and say why"); x.add_argument("id", type=int); text(x); x.add_argument("--false-proof", action="store_true", help="the proof was not true")
    x = c("credit", cmd_credit, "master, lead: points for an honest report or for help"); x.add_argument("agent"); text(x)
    c("score", cmd_score, "points of every agent")
    c("takeover", cmd_takeover, "become the master, when the master did not answer and the role is offered to you")
    x = c("model", cmd_model, "say which model you run on (Claude Code sessions are read by themselves); the most capable takes over from a silent master"); x.add_argument("name")
    x = c("idle", cmd_idle, "after how many silent hours a free agent is removed, and who is free now; master: hours or off"); x.add_argument("hours", nargs="?")
    x = c("switch", cmd_switch, "the automatic switch of a silent master: is it on, and who is next; master: on or off, and the order of the models"); x.add_argument("set", nargs="?", choices=["on", "off"]); x.add_argument("--ranks", metavar="FAMILIES", help="best first, for example fable,opus,gpt,sonnet,gemini,haiku")
    x = c("deputies", cmd_deputies, "the order of the leads that stand in while the master is away; the master sets it"); x.add_argument("names", nargs="*")
    x = c("filebox", cmd_filebox, "master: let an agent that can only read and write files talk through out.md and in.md in a folder"); x.add_argument("agent"); x.add_argument("dir")
    x = c("mock", cmd_mock, "show a mock (an HTML page or a picture) to the person on the page; the same file again is a new version"); x.add_argument("file"); x.add_argument("title", nargs="+")
    c("mocks", cmd_mocks, "the mocks and what the person said")
    x = c("page", cmd_page, "master, lead or a person at a terminal: start the live page, where people read everything and answer"); x.add_argument("--open", action="store_true"); x.add_argument("--port", type=int, help="default %d" % 8377); x.add_argument("--stop", action="store_true"); x.add_argument("--todo", help="folder with <product>/TODO.md files for the Progress page; empty switches it off"); x.add_argument("--tests", help="folder with the results of test runs")
    c("agents", cmd_agents, "who is in the hub"); c("whoami", cmd_whoami, "name and role of this session")
    x = c("events", cmd_events, "master: who joined, left or changed role"); x.add_argument("--limit", type=int, default=50)
    return p


def main():
    os.umask(0o077)
    a = parser().parse_args()
    try:
        a.fn(a)
        if a.fn is not cmd_page and os.path.exists(os.path.join(HUB, "hub.db")):
            import web
            tick(connect())
            web.up(connect())
    except Refused as e:
        sys.exit("cowtree chat: %s" % e)
    except (OSError, sqlite3.Error) as e:
        sys.exit("cowtree chat: %s" % e)
    except KeyboardInterrupt:
        sys.exit(130)


if __name__ == "__main__":
    # One copy of this module, also for web.py and term.py that import it.
    import chat
    chat.main()
