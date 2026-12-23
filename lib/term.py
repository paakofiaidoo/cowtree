"""cowtree term: live terminals (tmux) that agents share and people can watch. A login or a cd made in one stays there."""
import argparse, fcntl, os, re, secrets, shlex, shutil, sqlite3, subprocess, sys, time

import chat
from chat import Refused

DIR = os.path.join(chat.HUB, "term")
SOCK = "cowtree-" + chat.digest(os.path.realpath(chat.HUB))[:12]
# The terminal must not carry the identity or the tokens of the agent that opened it.
KEEP = ("HOME", "USER", "LOGNAME", "PATH", "LANG", "LC_ALL", "LC_CTYPE", "TMPDIR", "SSH_AUTH_SOCK", "XDG_CONFIG_HOME", "XDG_DATA_HOME", "COWTREE_HUB")
OUT = 12000


def tmux(*args, ok=False):
    if not shutil.which("tmux"): raise Refused("tmux is needed for shared terminals (macOS: brew install tmux)")
    env = {k: os.environ[k] for k in KEEP if k in os.environ}
    env.update(TERM="xterm-256color", SHELL=shell())
    r = subprocess.run(["tmux", "-L", SOCK, "-f", "/dev/null", *args], capture_output=True, text=True, env=env)
    if r.returncode and not ok: raise Refused("tmux: %s" % r.stderr.strip())
    return r.stdout if r.returncode == 0 else ""


def shell():
    s = os.environ.get("SHELL", "")
    return s if os.path.basename(s) in ("zsh", "bash") else shutil.which("bash") or "/bin/sh"


def user(db):
    who = chat.worker(db)
    if who["role"] == "agent" and "terminal" not in who["grants"].split():
        raise Refused("%s may not use the shared terminal. The master allows it with: cowtree chat grant %s terminal" % (who["name"], who["name"]))
    return who


def name_ok(n):
    if not re.fullmatch(r"[a-z0-9][a-z0-9-]{0,31}", n): raise Refused("bad terminal name '%s'" % n)
    return n


def exists(n):
    return n in tmux("list-sessions", "-F", "#{session_name}", ok=True).split()


def make(n, cwd):
    tmux("new-session", "-d", "-s", n, "-x", "200", "-y", "50", "-c", cwd, shell())
    tmux("set-option", "-t", n, "history-limit", "20000")
    tmux("set-option", "-t", n, "mouse", "on")
    time.sleep(0.7)


def files(i):
    return [os.path.join(DIR, "%d.%s" % (i, x)) for x in ("cmd", "run", "out")]


def last(db, n):
    return db.execute("select * from term_log where term=? order by id desc limit 1", (n,)).fetchone()


def result(i):
    """(output, exit code), or (output so far, None) while the command runs."""
    try:
        with open(files(i)[2], errors="replace") as h: text = h.read()
    except OSError: return "", None
    m = re.search(r"\n?__cowtree_%d_[0-9a-f]+:(\d+)\n?" % i, text)
    return (text[:m.start()], int(m.group(1))) if m else (text, None)


def finish(db, n, i, timeout):
    end = time.time() + timeout
    while True:
        out, rc = result(i)
        if rc is not None or time.time() > end: break
        if not exists(n):
            db.execute("update term_log set rc='terminal closed' where id=?", (i,))
            raise Refused("the terminal %s closed while the command ran\n%s" % (n, out[-OUT:]))
        time.sleep(0.1)
    out = chat.clean(re.sub(r"\x1b\[[0-9;?]*[A-Za-z]", "", out)).rstrip("\n")
    if len(out) > OUT: out = "… %d characters cut …\n%s" % (len(out) - OUT, out[-OUT:])
    if out: print(out)
    if rc is None:
        print("still running in %s; go on with: cowtree term wait %s" % (n, n)); return 124
    db.execute("update term_log set rc=? where id=?", (str(rc), i))
    for f in files(i):
        if os.path.exists(f): os.remove(f)
    return rc


class held:
    """One command at a time in each terminal."""
    def __init__(self, n, wait):
        os.makedirs(DIR, mode=0o700, exist_ok=True)
        self.h, self.n, self.end = open(os.path.join(DIR, n + ".lock"), "w"), n, time.time() + wait
    def __enter__(self):
        while True:
            try: return fcntl.flock(self.h, fcntl.LOCK_EX | fcntl.LOCK_NB)
            except BlockingIOError:
                if time.time() > self.end: raise Refused("%s is busy with a command of another agent; try later or use another terminal name" % self.n)
                time.sleep(0.1)
    def __exit__(self, *_): self.h.close()


def cmd_run(a):
    n = name_ok(a.name)
    words = a.command[1:] if a.command[:1] == ["--"] else a.command
    if not words: raise Refused("no command")
    command = sys.stdin.read() if words == ["-"] else words[0] if len(words) == 1 else " ".join(map(shlex.quote, words))
    db = chat.connect(); who = user(db)
    if chat.SECRET.search(command): raise Refused("the command holds a chat key")
    with held(n, a.timeout):
        if not exists(n): make(n, os.getcwd())
        old = last(db, n)
        if old and old["rc"] == "running":
            _, rc = result(old["id"])
            if rc is None: raise Refused("%s still runs a command of %s; see: cowtree term show %s" % (n, old["agent"], n))
            db.execute("update term_log set rc=? where id=?", (str(rc), old["id"]))
        front = tmux("display-message", "-p", "-t", n, "#{pane_current_command}").strip().lstrip("-")
        if front != os.path.basename(shell()): raise Refused("%s is in use: %s runs in front" % (n, front))
        i = db.execute("insert into term_log(term,agent,command,at) values(?,?,?,?)", (n, who["name"], command, time.time())).lastrowid
        cmd, run, out = files(i)
        with open(cmd, "w") as h: h.write(command + "\n")
        with open(run, "w") as h:
            h.write("printf '%%s\\n' %s\n{ . %s; printf '\\n__cowtree_%d_%s:%%s\\n' $?; } > >(tee %s) 2>&1\n" % (
                shlex.quote("%s: %s" % (who["name"], chat.short(command))), shlex.quote(cmd), i, secrets.token_hex(4), shlex.quote(out)))
        tmux("send-keys", "-t", n, "C-u")
        tmux("send-keys", "-t", n, "-l", " . " + shlex.quote(run))
        tmux("send-keys", "-t", n, "Enter")
        return finish(db, n, i, a.timeout)


def cmd_wait(a):
    db = chat.connect(); user(db)
    r = last(db, name_ok(a.name))
    if not r or r["rc"] != "running": raise Refused("no command runs in %s" % a.name)
    return finish(db, a.name, r["id"], a.timeout)


def cmd_stop(a):
    db = chat.connect(); who = user(db)
    r = last(db, name_ok(a.name))
    if not r or r["rc"] != "running": raise Refused("no command runs in %s" % a.name)
    if r["agent"] != who["name"] and who["role"] != "master": raise Refused("the command belongs to %s" % r["agent"])
    tmux("send-keys", "-t", a.name, "C-c"); time.sleep(0.5)
    if result(r["id"])[1] is None: db.execute("update term_log set rc='stopped' where id=?", (r["id"],))
    print("sent Ctrl-C to %s" % a.name)


def cmd_show(a):
    db = chat.connect(); user(db)
    print(chat.clean(tmux("capture-pane", "-p", "-J", "-t", name_ok(a.name), "-S", "-%d" % a.lines)).rstrip())


def cmd_ls(a):
    chat.me(chat.connect())
    print(tmux("list-sessions", "-F", "#{session_name} · in front: #{pane_current_command} · #{pane_current_path}", ok=True).strip() or "no terminals")


def cmd_close(a):
    db = chat.connect(); who = chat.me(db, "master", "lead")
    tmux("kill-session", "-t", "=" + name_ok(a.name))
    db.execute("update term_log set rc='terminal closed' where term=? and rc='running'", (a.name,))
    chat.event(db, who["name"], "close terminal", a.name)
    print("closed %s" % a.name)


def cmd_attach(a):
    chat.person()
    if not exists(name_ok(a.name)): make(a.name, os.path.expanduser("~"))
    os.execvp("tmux", ["tmux", "-L", SOCK, "attach-session", "-t", "=" + a.name])


def main():
    os.umask(0o077)
    p = argparse.ArgumentParser(prog="cowtree term", description="Live terminals that agents share and people can watch.")
    s = p.add_subparsers(dest="cmd", metavar="<command>", required=True)
    def c(name, fn, help_):
        x = s.add_parser(name, help=help_, description=help_); x.set_defaults(fn=fn); return x
    x = c("run", cmd_run, "run a command in a terminal (made if missing); prints its output and returns its exit code"); x.add_argument("--timeout", type=float, default=90); x.add_argument("name"); x.add_argument("command", nargs=argparse.REMAINDER, help="the command, or - for stdin")
    x = c("wait", cmd_wait, "go on waiting for the command that runs"); x.add_argument("name"); x.add_argument("--timeout", type=float, default=90)
    x = c("stop", cmd_stop, "Ctrl-C for your own command (master: any)"); x.add_argument("name")
    x = c("show", cmd_show, "the last lines on the screen"); x.add_argument("name"); x.add_argument("--lines", type=int, default=40)
    c("ls", cmd_ls, "the terminals")
    x = c("close", cmd_close, "master, lead: end a terminal and its logins"); x.add_argument("name")
    x = c("attach", cmd_attach, "person: watch it, type in it, sign in; leave with Ctrl-B D"); x.add_argument("name")
    a = p.parse_args()
    try:
        rc = a.fn(a) or 0
        if a.cmd in ("run", "wait", "stop", "close") and os.path.exists(os.path.join(chat.HUB, "chat.html")): chat.write_page(chat.connect())
    except Refused as e: sys.exit("cowtree term: %s" % e)
    except (OSError, sqlite3.Error) as e: sys.exit("cowtree term: %s" % e)
    except KeyboardInterrupt: sys.exit(130)
    sys.exit(rc)


if __name__ == "__main__":
    main()
