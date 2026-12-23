"""What the page shows beside the chat: the work board, pull requests, progress of the to-do files, and test runs."""
import json, os, re, shutil, subprocess, threading, time

import chat

STAGES = {"backlog": "Backlog", "todo": "To do", "mocking": "Mocking", "approval": "Needs approval", "questions": "Questions",
          "progress": "In progress", "needtest": "Needs testing", "testing": "Testing", "blocked": "Blocked", "done": "Done"}
TEST = ("needtest", "testing")
KEEP = 60


# --- the board ---

def stage_of(t, log):
    """The column of a task. The status decides when it is stricter: finished work needs a test until somebody accepts it."""
    if t["status"] == "accepted": return "done"
    if t["status"] == "done": return "testing" if t["stage"] == "testing" else "needtest"
    if t["status"] == "back" and t["stage"] in ("", "needtest", "testing"): return "progress"
    if t["stage"] in STAGES: return t["stage"]
    return "progress" if t["agent"] and any(l["what"] in ("progress", "claimed") for l in log) else "todo"


def rank(t):
    """New work without a place stands first."""
    return float(t["pos"]) if t["pos"] else -t["id"]


def tasks(db):
    logs = {}
    for l in db.execute("select task, actor, what, text, at from task_log order by id"):
        l = dict(l); logs.setdefault(l.pop("task"), []).append(l)
    out = [dict(r, log=logs.get(r["id"], [])) for r in db.execute("select id, agent, giver, text, status, at, stage, pos, title, product, link, percent, urgent from tasks")]
    for t in out: t["stage"], t["pos"] = stage_of(t, t["log"]), rank(t)
    return sorted(out, key=lambda t: t["pos"])


def move(db, i, stage, before=None):
    """The person drags a card. Done accepts the work; out of Done opens it again."""
    if stage not in STAGES: raise chat.Refused("no column %s" % stage)
    t, all_ = chat.get_task(db, i), tasks(db)
    old = next(x["stage"] for x in all_ if x["id"] == i)
    if old != stage:
        if stage == "done":
            if t["status"] == "done": chat.accept(db, t, "user", "The person moved it to Done")
            else:
                db.execute("update tasks set status='accepted' where id=?", (i,))
                chat.log_task(db, i, "user", "accepted", "The person moved it to Done")
                if t["agent"]: chat.post(db, "user", t["agent"], "Task %d is accepted: the person moved it to Done" % i)
        else:
            if t["status"] == "accepted": chat.undo_points(db, t, "The person opened it again", "user")
            db.execute("update tasks set status=?, stage=? where id=?", ("open" if t["status"] == "accepted" or t["status"] == "done" and stage not in TEST else t["status"], stage, i))
            if t["status"] == "back" and stage in TEST: db.execute("update tasks set status='open' where id=?", (i,))
            chat.log_task(db, i, "user", "moved to " + STAGES[stage], "before: " + STAGES[old])
            if t["agent"]: chat.post(db, "user", t["agent"], "The person moved task %d to %s (before: %s): %s" % (i, STAGES[stage], STAGES[old], chat.short(t["title"] or t["text"])))
        chat.event(db, "user", "move", "task %d" % i)
    order = [x["id"] for x in all_ if x["stage"] == stage and x["id"] != i]
    order.insert(order.index(before) if before in order else len(order), i)
    for n, x in enumerate(order): db.execute("update tasks set pos=? where id=?", (str(n + 1), x))
    return "task %d is in %s" % (i, STAGES[stage])


def add(db, text, stage, product=""):
    """New work from the person. The backlog tells nobody; every other column is an order that the master hands out."""
    if stage not in STAGES or stage in ("done", "approval", "questions"): raise chat.Refused("new work does not start there")
    if stage == "backlog":
        chat.not_again(db.execute("select id, text from tasks where status<>'accepted'").fetchall(), text, False)
        i = db.execute("insert into tasks(agent,giver,text,at) values('','user',?,?)", (text, time.time())).lastrowid
        chat.log_task(db, i, "user", "typed on the page", "recorded")
        chat.event(db, "user", "order", "task %d" % i)
    else:
        chat.order(db, "user", text)
        i = db.execute("select max(id) from tasks").fetchone()[0]
    db.execute("update tasks set stage=?, product=? where id=?", (stage, chat.short(chat.clean(product), 30), i))
    return "task %d is in %s" % (i, STAGES[stage])


# --- pull requests ---

QUERY = """{ %s }""" % " ".join("""%s: search(query:"is:pr author:@me %s", type:ISSUE, first:%d) { issueCount nodes { ... on PullRequest {
  number title url isDraft updatedAt mergedAt mergeable headRefName repository { name nameWithOwner }
  commits(last:1) { nodes { commit { statusCheckRollup { state } } } } } } }""" % q for q in (("open", "is:open archived:false sort:updated-desc", 100), ("merged", "is:merged sort:updated-desc", 100)))


def pull(n):
    c = ((n.get("commits") or {}).get("nodes") or [{}])[0]
    check = ((c.get("commit") or {}).get("statusCheckRollup") or {}).get("state") or ""
    state = "merged" if n.get("mergedAt") else "bad" if check in ("FAILURE", "ERROR") else "conflict" if n.get("mergeable") == "CONFLICTING" \
        else "draft" if n.get("isDraft") else "ready" if check == "SUCCESS" else "runs" if check in ("PENDING", "EXPECTED") else "open"
    return {"repo": n["repository"]["name"], "number": n["number"], "title": n["title"], "url": n["url"], "branch": n["headRefName"], "state": state, "at": n.get("mergedAt") or n["updatedAt"]}


class Pulls:
    """Asks GitHub with the gh tool of the person, at most once a minute, and only while somebody looks at the page."""
    def __init__(self): self.at, self.data, self.lock = 0, {"open": [], "merged": [], "total": 0, "error": "", "at": 0}, threading.Lock()

    def get(self):
        with self.lock:
            if time.time() - self.at < 60: return self.data
            self.at = time.time()
            gh, error = shutil.which("gh") or shutil.which("gh", path="/opt/homebrew/bin:/usr/local/bin"), ""
            if not gh: error = "The gh tool of GitHub is not installed. Install it, then run: gh auth login"
            else:
                try:
                    r = subprocess.run([gh, "api", "graphql", "-f", "query=" + QUERY], stdin=subprocess.DEVNULL, capture_output=True, text=True, timeout=30, cwd="/")
                    d = json.loads(r.stdout)["data"]
                    self.data = {"open": [pull(n) for n in d["open"]["nodes"] if n], "merged": [pull(n) for n in d["merged"]["nodes"] if n], "total": d["open"]["issueCount"], "at": time.time()}
                except subprocess.TimeoutExpired: error = "GitHub did not answer in 30 seconds"
                except (ValueError, KeyError, TypeError): error = "GitHub gave no list. Check with: gh auth status"
            self.data = dict(self.data, error=error)
            return self.data


PULLS = Pulls()


# --- progress ---

ROW = re.compile(r"^\s*[-*] \[([ ~tTxX!])\] (.*)$", re.M)
KIND = {"x": "done", "t": "testing", "~": "doing", "!": "blocked", " ": "todo"}
SEEN = {}


def read(path, n=4 << 20):
    try:
        with open(path, encoding="utf-8", errors="replace") as h: return h.read(n)
    except OSError: return ""


def count(path):
    try: at = os.stat(path).st_mtime
    except OSError: return None
    if path not in SEEN or SEEN[path][0] != at:
        rows = {k: [] for k in KIND.values()}
        for m in ROW.finditer(read(path)): rows[KIND[m[1].lower()]].append(re.sub(r"[`*]", "", m[2])[:160])
        SEEN[path] = at, rows
    return SEEN[path][1]


def products(folder):
    out = []
    try: names = sorted(os.listdir(folder))
    except OSError: return out
    for n in names:
        parts = [r for r in (count(os.path.join(folder, n, f)) for f in ("TODO.md", "done.md")) if r]
        p = {k: sum(len(r[k]) for r in parts) for k in KIND.values()}
        if sum(p.values()): out.append(dict(p, name=n, rows={k: [x for r in parts for x in r[k]][:KEEP] for k in ("doing", "testing", "blocked")}))
    return out


def runs(folder):
    """Folders with a progress.json, a summary.md or a report.md of the last two weeks, newest first."""
    found, now = {}, time.time()
    for root, dirs, files in os.walk(folder):
        if root[len(folder):].count(os.sep) >= 3: dirs[:] = []
        dirs[:] = [d for d in dirs if not d.startswith(".") and d not in ("shots", "node_modules")]
        for f in {"progress.json", "summary.md", "report.md"} & set(files):
            try: at = os.stat(os.path.join(root, f)).st_mtime
            except OSError: continue
            if now - at < 14 * 86400: found.setdefault(root, {})[f] = at
    out = []
    for root, files in sorted(found.items(), key=lambda x: -max(x[1].values()))[:12]:
        at = max(files.values())
        r = {"name": os.path.relpath(root, folder), "at": at, "state": "done", "percent": None, "issues": None, "now": "", "text": ""}
        if "progress.json" in files:
            try: p = json.loads(read(os.path.join(root, "progress.json")))
            except ValueError: p = {}
            if isinstance(p, dict) and p:
                total, done = p.get("total") or 0, p.get("done") or 0
                r["percent"] = p.get("pct") if isinstance(p.get("pct"), (int, float)) else round(100 * done / total) if total else None
                r["issues"], r["now"] = p.get("issues"), chat.short(str(p.get("current") or p.get("role") or ""), 120)
                if len(files) == 1: r["state"] = "runs" if now - at < 900 else "stopped"
        for f in ("summary.md", "report.md"):
            if f in files: r["text"] = read(os.path.join(root, f), 3000)
        out.append(r)
    return out


def progress(todo, tests):
    return {"todo": bool(todo), "tests": bool(tests), "products": products(todo) if todo else [], "runs": runs(tests) if tests else []}
