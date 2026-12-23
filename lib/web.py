import datetime, fcntl, glob, hashlib, hmac, http.server, json, mimetypes, os, pwd, re, secrets, socketserver, subprocess, sys, threading, time
from urllib.parse import parse_qs, unquote, urlsplit

import board, chat

PORT = 8377
ACTIVE = 300
SESSION_DAYS = 180
HERE = os.path.dirname(os.path.abspath(__file__))
SOURCES = [os.path.join(HERE, f) for f in ("web.py", "chat.py", "board.py", "web.html", "drag.js")]


def setting(db, key, value=None):
    if value is None:
        r = db.execute("select value from settings where key=?", (key,)).fetchone()
        return r["value"] if r else ""
    db.execute("insert or replace into settings values(?,?)", (key, str(value)))


def lock():
    """The running server holds this lock; None means that it runs already."""
    h = open(os.path.join(chat.HUB, "web.lock"), "a+")
    try:
        fcntl.flock(h, fcntl.LOCK_EX | fcntl.LOCK_NB)
        return h
    except OSError:
        h.close()


def running():
    h = lock()
    if h: h.close()
    return not h


def spawn():
    keep = {k: os.environ[k] for k in ("PATH", "HOME", "LANG", "XDG_DATA_HOME", "CLAUDE_CONFIG_DIR") if k in os.environ}
    keep["COWTREE_HUB"] = chat.HUB
    with open(os.path.join(chat.HUB, "web.log"), "w") as log:
        subprocess.Popen([sys.executable, os.path.join(HERE, "web.py")], stdin=subprocess.DEVNULL, stdout=log, stderr=log, start_new_session=True, cwd="/", env=keep)


def up(db):
    """Starts the page again when it was switched on and is not running, for example after a restart of the machine."""
    if setting(db, "web_port") and not running(): spawn()


def start(db, port=None):
    old = setting(db, "web_port")
    if port and old and int(old) != port: stop(db)
    port = port or int(old or PORT)
    setting(db, "web_port", port)
    if not running(): spawn()
    for _ in range(50):
        if running() and setting(db, "web_ready") == str(port): return "http://127.0.0.1:%d" % port
        time.sleep(0.1)
    with open(os.path.join(chat.HUB, "web.log")) as h: raise chat.Refused("the page did not start. %s" % (h.read().strip().split("\n")[-1] or "Try again"))


def stop(db):
    setting(db, "web_port", "")
    for _ in range(50):
        if not running(): return
        time.sleep(0.1)
    raise chat.Refused("the page did not stop")


# --- who is active ---

def transcripts():
    """Session ids of Claude Code and when each last wrote; it needs no ping and no tokens."""
    home, out = pwd.getpwuid(os.getuid()).pw_dir, {}
    for root in {os.environ.get("CLAUDE_CONFIG_DIR") or os.path.join(home, ".claude"), *glob.glob(os.path.join(home, ".claude-*", "")), *glob.glob(os.path.join(home, ".claude-*", "*", ""))}:
        for f in glob.glob(os.path.join(root, "projects", "*", "*.jsonl")):
            try: t = os.stat(f).st_mtime
            except OSError: continue
            if time.time() - t < 86400: out[os.path.basename(f)[:-6]] = t, f
    return out


RESET = re.compile(r"limit.{0,40}resets (?:([A-Z][a-z]{2} \d{1,2})(?:,| at)? )?(\d{1,2})(?::(\d\d))?(am|pm)", re.S)


def limit(text, at):
    """When the usage limit of a session ends, from its own last words; None when they say nothing of a limit."""
    m = RESET.search(text)
    if not m: return None
    was = datetime.datetime.fromtimestamp(at)
    end = was.replace(hour=int(m[2]) % 12 + (12 if m[4] == "pm" else 0), minute=int(m[3] or 0), second=0, microsecond=0)
    if m[1]:
        day = datetime.datetime.strptime("%s %d" % (m[1], was.year), "%b %d %Y")
        end = end.replace(month=day.month, day=day.day)
        if end < was - datetime.timedelta(days=1): end = end.replace(year=was.year + 1)
    elif end <= was: end += datetime.timedelta(days=1)
    return end.timestamp()


def last_words(path):
    with open(path, "rb") as h:
        h.seek(max(0, os.path.getsize(path) - 60000))
        for raw in reversed(h.read().split(b"\n")):
            try: d = json.loads(raw)
            except ValueError: continue
            if isinstance(d, dict) and d.get("type") in ("assistant", "user"):
                return json.dumps((d.get("message") or {}).get("content"), ensure_ascii=False) if d.get("isApiErrorMessage") else ""
    return ""


def activity():
    out = {}
    for session, (t, path) in transcripts().items():
        f = os.path.join(chat.HUB, "keys", chat.digest("CLAUDE_CODE_SESSION_ID:" + session)[:32])
        try:
            with open(f) as h: key = chat.digest(h.read().strip())
            out[key] = t, limit(last_words(path), t)
        except (OSError, ValueError): pass
    return out


class Live:
    """Tells every open page that something changed."""
    def __init__(self):
        self.version, self.seen, self.cond = 1, {}, threading.Condition()

    def bump(self):
        with self.cond:
            self.version += 1
            self.cond.notify_all()

    def watch(self, server):
        db = chat.connect()
        code = [os.stat(f).st_mtime for f in SOURCES]
        port, last, checked, boxes, ticked, swept = setting(db, "web_port"), None, 0, 0, 0, 0
        while True:
            try:
                now = db.execute("pragma data_version").fetchone()[0]
                if setting(db, "web_port") != port or not os.path.exists(os.path.join(chat.HUB, "hub.db")): break
                if time.time() - checked > 15:
                    checked, seen = time.time(), activity()
                    if [os.stat(f).st_mtime for f in SOURCES] != code: break
                    on = lambda s: {(k, end) for k, (t, end) in s.items() if end or time.time() - t < ACTIVE}
                    if on(seen) != on(self.seen): now = -checked
                    self.seen = seen
                if now != last: last = now; self.bump()
                if time.time() - boxes > 1.5: boxes = time.time(); chat.fileboxes(db)
                if time.time() - ticked > 3:
                    ticked = time.time()
                    if chat.tick(db): self.bump()
                if time.time() - swept > 60:
                    swept = time.time()
                    limited = {h for h, (t, end) in self.seen.items() if end and end > swept}
                    if chat.sweep(db, [r["name"] for r in db.execute("select name, key_hash from agents") if r["key_hash"] in limited]): self.bump()
            except Exception as e:
                print("watch: %s" % e, flush=True); break
            time.sleep(0.5)
        server.shutdown()


LIVE = Live()


# --- what the page shows ---

def state(db):
    def rows(q, *p): return [dict(r) for r in db.execute(q, p)]
    now, score = time.time(), chat.scores(db)
    tasks = board.tasks(db)
    agents = rows("select rowid n, name, alias, role, tool, model, status, seen, key_hash, grants from agents where status<>'removed' order by role<>'master', role<>'lead', name")
    for a in agents:
        wrote, end = LIVE.seen.get(a.pop("key_hash"), (0, None))
        a["seen"], a["limit"] = max(a["seen"] or 0, wrote) or None, end if end and end > now else None
        a["active"] = a["status"] == "active" and bool(a["seen"]) and now - a["seen"] < ACTIVE
        a.update(score[a["name"]])
    msgs = rows("""select m.*, exists(select 1 from reads r where r.msg=m.id) read from messages m where id>(select coalesce(max(id),0)-400 from messages)
      or id in (select id from messages where recipient='user' and ask=0 order by id desc limit 100) order by id desc""")
    for m in msgs: m["options"] = json.loads(m["options"] or "[]")
    asks = rows("select id, sender agent, text, options, at from messages where recipient='user' and ask=1 and closed=0 order by id")
    for m in asks: m["options"] = json.loads(m["options"] or "[]")
    return {"now": now, "asks": asks, "health": float(setting(db, "health_at") or 0), "idle": chat.idle_hours(db),
            "requests": rows("select id, agent, what text, at from approvals where status='open' order by id"),
            "answered": rows("select id, agent, what text, status, at from approvals where status<>'open' order by id desc limit 30"),
            "work": [t for t in tasks if t["status"] != "accepted"], "past": sorted((t for t in tasks if t["status"] == "accepted"), key=lambda t: -(t["log"][-1]["at"] if t["log"] else t["at"]))[:100], "stages": list(board.STAGES.items()),
            "switch": {k: v for k, v in json.loads(setting(db, "switch") or "{}").items() if k in ("pings", "offer")}, "agents": agents, "messages": msgs[::-1], "total": db.execute("select count(*) from messages").fetchone()[0],
            "notes": rows("select id, kind, topic, text, author, at from notes where replaced_by is null order by id desc"),
            "mocks": [dict(m, file=os.path.basename(m.pop("path"))) for m in rows("select id, agent, title, path, token, status, version, at from mocks order by status<>'open', id desc")],
            "locks": rows("select * from locks where until>? order by path", now),
            "runs": rows("select agent, term, command, rc, at from term_log order by id desc limit 100")}


def search(db, q):
    words = q.split()[:8]
    if not words: return []
    out = []
    for kind, col, sql in (("Memory", "(topic||' '||text)", "select topic||', '||author head, text, at from notes"),
                           ("Message", "text", "select '#'||id||' '||sender||' to '||recipient head, text, at from messages"),
                           ("Work", "text", "select 'task '||id||' '||agent head, text, at from tasks"),
                           ("Old notes", "text", "select source||':'||line head, substr(text,1,1500) text, null at from history")):
        cond = " and ".join("%s like ? escape '\\'" % col for _ in words)
        out += [dict(r, kind=kind) for r in db.execute("%s where %s order by id desc limit 20" % (sql, cond), [chat.like(w) for w in words])]
    return out


# --- the person ---

class Guard:
    """Only the person knows the PIN, so an agent does not answer as the user by a plain web request."""
    def __init__(self): self.fails, self.until, self.lock = 0, 0, threading.Lock()

    def pin(self, db, pin):
        with self.lock:
            if time.time() < self.until: raise chat.Refused("too many wrong PINs. Wait one minute")
            if not (pin.isdigit() and 4 <= len(pin) <= 12): raise chat.Refused("the PIN has 4 to 12 digits")
            old = setting(db, "web_pin")
            salt = old.split(":")[0] if old else secrets.token_hex(16)
            new = "%s:%s" % (salt, hashlib.pbkdf2_hmac("sha256", pin.encode(), bytes.fromhex(salt), 400000).hex())
            if old and not hmac.compare_digest(old, new):
                self.fails += 1
                if self.fails >= 5: self.fails, self.until = 0, time.time() + 60
                raise chat.Refused("this PIN is wrong")
            self.fails = 0
        token = secrets.token_urlsafe(32)
        with chat.write(db):
            if not old:
                setting(db, "web_pin", new)
                chat.event(db, "user", "set the PIN", "page")
            db.execute("delete from web_sessions where at<?", (time.time() - SESSION_DAYS * 86400,))
            db.execute("insert into web_sessions values(?,?)", (chat.digest(token), time.time()))
        return token

    def known(self, db, token):
        return bool(token) and db.execute("select 1 from web_sessions where token_hash=? and at>?", (chat.digest(token), time.time() - SESSION_DAYS * 86400)).fetchone() is not None


GUARD = Guard()


def act(db, what, d):
    def num(): return int(d["id"])
    def text(): return chat.body([str(d.get("text") or "")])
    if what == "answer": return chat.answer_question(db, num(), text())
    if what == "decide":
        if not isinstance(d["yes"], bool): raise ValueError
        return chat.decide(db, num(), "approved" if d["yes"] else "denied", chat.body([str(d["text"])]) if str(d.get("text") or "").strip() else "")
    if what == "say": return chat.say(db, str(d["to"]), text())
    if what == "order": return chat.order(db, "user", text(), str(d.get("to") or ""))
    if what == "invite":
        name = str(d["name"]).strip().lower()
        return chat.join_text(name, chat.invite(db, "user", name, "lead" if d.get("lead") is True else "", chat.short(chat.clean(str(d.get("tool") or "")), 20))[0])
    if what == "mock": return chat.mock_say(db, num(), str(d["what"]), text() if str(d.get("text") or "").strip() else "")
    if what == "remove": return chat.remove(db, "user", str(d["name"]))
    if what == "idle": return chat.set_idle(db, "user", int(d["hours"]))
    if what == "move": return board.move(db, num(), str(d["stage"]), int(d["before"]) if d.get("before") else None)
    if what == "add": return board.add(db, text(), str(d["stage"]), str(d.get("product") or ""))
    if what == "health":
        setting(db, "health_at", time.time())
        return chat.say(db, "all", "HEALTH CHECK by the person. Run: cowtree chat start. Your next command counts as your answer. Then go on with your open work.")
    raise chat.Refused("unknown action")


class Handler(http.server.BaseHTTPRequestHandler):
    protocol_version = "HTTP/1.1"
    server_version, sys_version = "cowtree", ""

    def log_message(self, *a): pass

    def send(self, code, data, kind="application/json", headers=()):
        raw = data if isinstance(data, bytes) else json.dumps(data).encode()
        self.send_response(code)
        for k, v in (("Content-Type", kind + "; charset=utf-8"), ("Content-Length", str(len(raw))), ("Cache-Control", "no-store"), ("X-Content-Type-Options", "nosniff"), ("Referrer-Policy", "no-referrer"), *headers): self.send_header(k, v)
        self.end_headers()
        if self.command != "HEAD": self.wfile.write(raw)

    def hosts(self):
        port = self.server.server_port
        return ["127.0.0.1:%d" % port, "localhost:%d" % port]

    def token(self):
        for part in (self.headers.get("Cookie") or "").split(";"):
            k, _, v = part.strip().partition("=")
            if k == "cowtree_%d" % self.server.server_port: return v

    # Another web site may know this address: its name in Host or Origin gives it away.
    def do_GET(self): self.guarded(self.get)
    def do_POST(self): self.guarded(self.post)

    def guarded(self, fn):
        if self.headers.get("Host") not in self.hosts(): return self.send(403, {"error": "wrong host"})
        db = None
        try:
            db = chat.connect()
            fn(db)
        except chat.Refused as e: self.send(409, {"error": str(e)})
        except (KeyError, ValueError, TypeError): self.send(400, {"error": "the request is not right"})
        except (BrokenPipeError, ConnectionResetError): self.close_connection = True
        except Exception as e:
            print("error: %r" % e, flush=True)
            self.send(500, {"error": "something failed; see web.log in the hub"})
        finally:
            if db: db.close()

    def mock(self, db, path):
        """A mock is code of an agent: it runs in a sandbox without the cookie of the person, and its token opens only its own folder."""
        i, _, rest = path.partition("/")
        token, _, rest = rest.partition("/")
        m = db.execute("select * from mocks where id=?", (int(i),)).fetchone() if i.isdigit() else None
        if not m or not hmac.compare_digest(m["token"], token): return self.send(404, {"error": "not found"})
        root = os.path.dirname(m["path"])
        f = os.path.realpath(os.path.join(root, unquote(rest))) if rest else m["path"]
        if not f.startswith(root + os.sep) or not os.path.isfile(f) or os.path.getsize(f) > 40 << 20: return self.send(404, {"error": "not found"})
        with open(f, "rb") as h: raw = h.read()
        self.send(200, raw, mimetypes.guess_type(f)[0] or "application/octet-stream", [("Content-Security-Policy", "sandbox allow-scripts")])

    def agent(self, db):
        """An agent that sends its chat key, for example with curl."""
        kind, _, key = (self.headers.get("Authorization") or "").partition(" ")
        a = db.execute("select name, since from agents where key_hash=? and status='active'", (chat.digest(key.strip()),)).fetchone() if kind == "Bearer" and key.strip() else None
        if not a: self.send(401, {"error": "send your chat key: Authorization: Bearer <key>"})
        return a, key.strip()

    def agent_run(self, db, d):
        a, key = self.agent(db)
        if not a: return
        args = d["args"]
        if not (isinstance(args, list) and args and all(isinstance(x, str) for x in args)) or args[0] in ("init", "join", "recover", "page", "filebox"): raise ValueError
        env = {k: os.environ[k] for k in ("PATH", "HOME", "LANG") if k in os.environ}
        try: r = subprocess.run([sys.executable, os.path.join(HERE, "chat.py"), *args], env=dict(env, COWTREE_HUB=chat.HUB, COWTREE_CHAT_KEY=key), stdin=subprocess.DEVNULL, capture_output=True, text=True, timeout=45, cwd="/")
        except subprocess.TimeoutExpired: raise chat.Refused("it took too long. Use a shorter --wait")
        self.send(200, {"ok": r.returncode == 0, "out": (r.stdout + r.stderr).strip()})

    def agent_live(self, db):
        a, _ = self.agent(db)
        if not a: return
        self.stream(lambda: json.dumps({"unread": db.execute("""select count(*) from messages m where sender<>:n and (recipient=:n or (recipient='all' and id>:s))
          and not exists(select 1 from reads r where r.msg=m.id and r.agent=:n)""", {"n": a["name"], "s": a["since"]}).fetchone()[0]}))

    def get(self, db):
        url = urlsplit(self.path)
        if url.path == "/api/agent/live": return self.agent_live(db)
        if url.path.startswith("/mock/"): return self.mock(db, url.path[6:])
        if url.path == "/":
            nonce = secrets.token_urlsafe(16)
            with open(os.path.join(HERE, "web.html"), encoding="utf-8") as h: page = h.read()
            with open(os.path.join(HERE, "drag.js"), encoding="utf-8") as h: page = page.replace("{{drag}}", h.read()).replace("{{nonce}}", nonce)
            csp = "default-src 'none'; script-src 'nonce-%s'; style-src 'nonce-%s'; connect-src 'self'; img-src data:; frame-src 'self'; form-action 'none'; base-uri 'none'; frame-ancestors 'none'" % (nonce, nonce)
            return self.send(200, page.encode(), "text/html", [("Content-Security-Policy", csp)])
        if url.path == "/api/me": return self.send(200, {"known": GUARD.known(db, self.token()), "pin": bool(setting(db, "web_pin"))})
        if not GUARD.known(db, self.token()): return self.send(401, {"error": "sign in with your PIN"})
        if url.path == "/api/state": return self.send(200, state(db))
        if url.path == "/api/pulls": return self.send(200, board.PULLS.get())
        if url.path == "/api/progress": return self.send(200, board.progress(setting(db, "todo_dir"), setting(db, "tests_dir")))
        if url.path == "/api/search": return self.send(200, search(db, parse_qs(url.query).get("q", [""])[0][:200]))
        if url.path == "/api/live": return self.stream(lambda: str(LIVE.version))
        self.send(404, {"error": "not found"})

    def stream(self, value):
        self.close_connection = True
        self.send_response(200)
        for k, v in (("Content-Type", "text/event-stream"), ("Cache-Control", "no-store"), ("Connection", "close")): self.send_header(k, v)
        self.end_headers()
        last, sent = 0, None
        while True:
            with LIVE.cond:
                if LIVE.version == last: LIVE.cond.wait(15)
                last = LIVE.version
            now = value()
            self.wfile.write(b": still here\n\n" if now == sent else b"data: %s\n\n" % now.encode())
            self.wfile.flush()
            sent = now

    def post(self, db):
        n = int(self.headers.get("Content-Length") or 0)
        if n > 20000: self.close_connection = True; return self.send(413, {"error": "too long"})
        raw = self.rfile.read(n)
        if self.path == "/api/agent":
            d = json.loads(raw)
            return self.agent_run(db, d)
        if self.headers.get("Origin") not in ["http://" + h for h in self.hosts()] or not (self.headers.get("Content-Type") or "").startswith("application/json"):
            return self.send(403, {"error": "wrong origin"})
        d = json.loads(raw)
        if not isinstance(d, dict): raise ValueError
        if self.path == "/api/pin":
            token = GUARD.pin(db, str(d["pin"]))
            return self.send(200, {"ok": True}, headers=[("Set-Cookie", "cowtree_%d=%s; HttpOnly; SameSite=Strict; Path=/; Max-Age=%d" % (self.server.server_port, token, SESSION_DAYS * 86400))])
        if not GUARD.known(db, self.token()): return self.send(401, {"error": "sign in with your PIN"})
        with chat.write(db): said = act(db, self.path[len("/api/"):], d)
        self.send(200, {"ok": True, "said": said})


class Server(http.server.ThreadingHTTPServer):
    daemon_threads = True
    request_queue_size = 64
    allow_reuse_address = True

    def server_bind(self):
        # The standard one asks the name service for the host name, which can take many seconds.
        socketserver.TCPServer.server_bind(self)
        self.server_name, self.server_port = self.server_address[:2]


def serve():
    os.umask(0o077)
    held = lock()
    if not held: return
    db = chat.connect()
    port = setting(db, "web_port")
    if not port: return
    setting(db, "web_ready", "")
    try: server = Server(("127.0.0.1", int(port)), Handler)
    except OSError as e:
        setting(db, "web_port", "")
        sys.exit("port %s is not free (%s). Choose one: cowtree chat page --port <number>" % (port, e.strerror))
    setting(db, "web_ready", port)
    db.close()
    threading.Thread(target=LIVE.watch, args=(server,), daemon=True).start()
    server.serve_forever()


if __name__ == "__main__":
    serve()
