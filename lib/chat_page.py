"""The page where people read the agent chat. One file, no network, no server."""
import html, time

CSS = """
:root{--bg:#fff;--fg:#1c211d;--dim:#5d665f;--line:#d9ded9;--soft:#f3f5f3;--ok:#1d6b3a;--bad:#a32a1c;--link:#1d5fa8}
@media(prefers-color-scheme:dark){:root{--bg:#151816;--fg:#e8ebe8;--dim:#9aa39c;--line:#333a35;--soft:#1e2320;--ok:#7ccf97;--bad:#f0968a;--link:#8dbcf0}}
*{box-sizing:border-box}body{margin:0;background:var(--bg);color:var(--fg);font:16px/1.5 system-ui,sans-serif}
main{max-width:980px;margin:0 auto;padding:24px 16px 80px}h1{font-size:26px;margin:0}h2{font-size:20px;margin:40px 0 8px}h3{font-size:16px;margin:20px 0 4px}
.dim{color:var(--dim);font-size:14px}nav{display:flex;flex-wrap:wrap;gap:4px 16px;margin:12px 0}a{color:var(--link)}
.find{position:sticky;top:0;background:var(--bg);padding:10px 0;border-bottom:1px solid var(--line);display:flex;flex-wrap:wrap;gap:8px}
input,select{font:inherit;color:inherit;background:var(--bg);border:1px solid var(--dim);padding:8px;min-height:44px}input{flex:1;min-width:200px}
.row{border-bottom:1px solid var(--line);padding:12px 0}.text{white-space:pre-wrap;overflow-wrap:anywhere;margin:4px 0 0}
.log{margin:6px 0 0;padding:8px 12px;background:var(--soft)}.ok{color:var(--ok)}.bad{color:var(--bad)}
.wide{overflow-x:auto}table{border-collapse:collapse;width:100%}th,td{text-align:left;padding:8px 12px 8px 0;border-bottom:1px solid var(--line);white-space:nowrap}
[hidden]{display:none!important}
"""
JS = """
const q=document.getElementById('q'),w=document.getElementById('w'),n=document.getElementById('n');
function f(){const t=q.value.toLowerCase().split(/\\s+/).filter(Boolean),a=w.value;let c=0;
document.querySelectorAll('.row').forEach(r=>{const x=r.textContent.toLowerCase();
const s=t.every(y=>x.includes(y))&&(!a||(' '+r.dataset.who+' ').includes(' '+a+' '));r.hidden=!s;c+=s});
n.textContent=(t.length||a)?c+' found':''}
q.oninput=f;w.onchange=f;
"""
STATE = {"open": "in progress", "done": "waits for a check", "accepted": "accepted", "back": "sent back"}


def e(s):
    return html.escape(str(s))


def when(t):
    return time.strftime("%Y-%m-%d %H:%M UTC", time.gmtime(t)) if t else "never"


def row(who, head, text, more=""):
    return '<div class="row" data-who="%s"><div>%s</div><p class="text">%s</p>%s</div>' % (e(" ".join(who)), head, e(text), more)


def message(m):
    ask = ' · <b>%s</b>' % ("question, answered" if m["closed"] else "question, open") if m["ask"] else ""
    ans = ' · answers <a href="#m%d">#%d</a>' % (m["reply_to"], m["reply_to"]) if m["reply_to"] else ""
    return row((m["sender"], m["recipient"]), '<span id="m%d"><b>%s</b> to <b>%s</b></span> <span class="dim">#%d · %s</span>%s%s'
               % (m["id"], e(m["sender"]), e(m["recipient"]), m["id"], when(m["at"]), ans, ask), m["text"])


def task(t, log):
    cls = {"accepted": "ok", "back": "bad"}.get(t["status"], "")
    lines = "".join('<div><span class="dim">%s · %s · %s</span><p class="text">%s</p></div>' % (when(l["at"]), e(l["actor"]), e(l["what"]), e(l["text"])) for l in log)
    return row((t["agent"], t["giver"]), '<b>%s</b> · <span class="%s">%s</span> <span class="dim">task %d · from %s · %s</span>'
               % (e(t["agent"] or "Nobody yet"), cls, STATE[t["status"]], t["id"], e(t["giver"]), when(t["at"])), t["text"], '<div class="log">%s</div>' % lines if lines else "")


def note(n):
    old = ' · replaced by note %d' % n["replaced_by"] if n["replaced_by"] else ""
    return row((n["author"],), '<b>%s</b> <span class="dim">%s · note %d · %s · %s%s</span>' % (e(n["topic"]), n["kind"], n["id"], e(n["author"]), when(n["at"]), old), n["text"])


def page(db, score, limit):
    def all_(q, *p): return db.execute(q, p).fetchall()
    logs = {}
    for l in all_("select * from task_log order by id"): logs.setdefault(l["task"], []).append(l)
    tasks = all_("select * from tasks order by id desc")
    agents = all_("select * from agents order by role<>'master', role<>'lead', name")
    msgs = all_("select * from messages order by id desc limit ?", limit)
    total = db.execute("select count(*) from messages").fetchone()[0]
    def sec(id_, title, rows, none): return '<h2 id="%s">%s</h2>%s' % (id_, title, "".join(rows) or '<p class="dim">%s</p>' % none)
    live = [task(t, logs.get(t["id"], [])) for t in tasks if t["status"] != "accepted"]
    past = [task(t, logs.get(t["id"], [])) for t in tasks if t["status"] == "accepted"]
    asks = [message(m) for m in all_("select * from messages where ask=1 and closed=0 order by id")]
    notes = all_("select * from notes order by id desc")
    waits = [row((r["agent"],), '<b>%s</b> asks <span class="dim">request %d · %s</span>' % (e(r["agent"]), r["id"], when(r["at"])), r["what"]) for r in all_("select * from approvals where status='open' order by id")]
    held = "".join("<tr><td>%s<td><b>%s</b><td>until %s</tr>" % (e(l["path"]), e(l["agent"]), when(l["until"])) for l in all_("select * from locks where until>? order by path", time.time()))
    runs = [row((r["agent"],), '<b>%s</b> in %s <span class="dim">%s · result %s</span>' % (e(r["agent"]), e(r["term"]), when(r["at"]), e(r["rc"])), r["command"]) for r in all_("select * from term_log order by id desc limit 200")]
    who = "".join("<tr><td><b>%s</b></td><td>%s</td><td>%s</td><td>%s</td><td>%s</td><td>%s</td><td>%s</td><td>%s</td></tr>" % tuple(map(e, (
        a["name"], a["role"], a["tool"] or "-", a["status"], when(a["seen"]), score[a["name"]]["points"], score[a["name"]]["first"], score[a["name"]]["false"]))) for a in agents)
    more = "The page shows the last %d of %d messages." % (len(msgs), total) if total > len(msgs) else "All %d messages." % total
    return "\n".join(["<!doctype html><html lang=en><meta charset=utf-8><meta name=viewport content='width=device-width,initial-scale=1'><title>Agent chat</title><style>", CSS, "</style><main>",
        "<h1>Agent chat</h1><p class=dim>State of %s. Reload to see newer work.</p>" % when(time.time()),
        "<nav><a href=#yes>Waits for your yes</a><a href=#now>Work now</a><a href=#asks>Open questions</a><a href=#state>State</a><a href=#rules>Rules and decisions</a><a href=#learned>Learnings</a><a href=#agents>Agents and points</a><a href=#past>Accepted work</a><a href=#runs>Terminal</a><a href=#chat>Messages</a></nav>",
        "<div class=find><input id=q type=search placeholder='Find words' aria-label='Find words'><select id=w aria-label=Agent><option value=''>All agents</option>%s</select><span id=n class=dim role=status></span></div>" % "".join("<option>%s</option>" % e(a["name"]) for a in agents),
        sec("yes", "Waits for your yes", waits, "Nothing waits for you."),
        sec("now", "Work now", live, "No open work."), sec("asks", "Open questions", asks, "No open questions."),
        sec("state", "State", [note(n) for n in notes if n["kind"] == "state" and not n["replaced_by"]], "None yet."),
        sec("rules", "Rules and decisions", [note(n) for n in notes if n["kind"] in ("rule", "decision") and not n["replaced_by"]], "None yet."),
        sec("learned", "Learnings", [note(n) for n in notes if n["kind"] == "learning" and not n["replaced_by"]], "None yet."),
        "<h2 id=agents>Agents and points</h2><div class=wide><table><tr><th>Name<th>Role<th>Tool<th>Status<th>Last seen<th>Points<th>Accepted first time<th>False proof</tr>%s</table></div>" % who,
        "<h3>Locked files</h3>" + ("<div class=wide><table>%s</table></div>" % held if held else "<p class=dim>None.</p>"),
        sec("runs", "Shared terminal, newest first", runs, "No commands yet."),
        sec("past", "Accepted work", past, "None yet."), sec("chat", "Messages, newest first", [message(m) for m in msgs], "No messages yet."), "<p class=dim>%s</p>" % more,
        "<h3>Replaced rules, learnings and states</h3>" + ("".join(note(n) for n in notes if n["replaced_by"]) or "<p class=dim>None.</p>"),
        "</main><script>", JS, "</script></html>"])
