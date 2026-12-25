#!/usr/bin/env bash
# The automatic switch: pings, who is asked first, takeover, a master that answers, and what does not count as an answer.
set -euo pipefail
CT="$(cd "$(dirname "$0")/.." && pwd)/bin/cowtree"
T=$(mktemp -d); trap 'rm -rf "$T"' EXIT
export COWTREE_HUB="$T/hub" CLAUDE_CONFIG_DIR="$T/claude" PYTHONDONTWRITEBYTECODE=1
export COWTREE_WAKE=0
unset CLAUDE_CODE_SESSION_ID CODEX_THREAD_ID GEMINI_SESSION_ID COWTREE_CHAT_KEY COWTREE_SESSION
fail() { echo "FAIL $*" >&2; exit 1; }
as() { local s=$1; shift; COWTREE_SESSION=$s "$CT" chat "$@"; }
has() { grep -qF -- "$2" <<<"$1" || fail "$3: $1"; }
hasnt() { if grep -qF -- "$2" <<<"$1"; then fail "$3: $1"; fi; }
no() { local want=$1 out; shift; if out=$("$@" 2>&1); then fail "allowed: $*"; fi; has "$out" "$want" "wrong refusal for $*"; }
sql() { python3 -c "import sqlite3,sys; d=sqlite3.connect(sys.argv[1]); print(*[r[0] for r in d.execute(sys.argv[2])]); d.commit()" "$T/hub/hub.db" "$1"; }
seen() { sql "update agents set seen=unixepoch()-$2 where name='$1'" >/dev/null; }
# lets the time between two steps pass, then runs one step
step() { python3 - "$T/hub/hub.db" <<'P'
import json, sqlite3, sys
d = sqlite3.connect(sys.argv[1]); r = d.execute("select value from settings where key='switch'").fetchone()
if r and r[0]:
    s = json.loads(r[0]); s["at"] -= 100; d.execute("update settings set value=? where key='switch'", (json.dumps(s),)); d.commit()
P
"$CT" chat _tick; }
# writes the log of a Claude Code session: id, age in seconds, model, stop reason
turn() { mkdir -p "$T/claude/projects/p"; python3 -c "
import json,sys,datetime as d
t=(d.datetime.now(d.timezone.utc)-d.timedelta(seconds=int(sys.argv[2]))).isoformat().replace('+00:00','Z')
open(sys.argv[1],'a').write(json.dumps({'type':'assistant','timestamp':t,'isApiErrorMessage':sys.argv[3]=='<synthetic>','message':{'model':sys.argv[3],'stop_reason':sys.argv[4]}})+'\n')" "$T/claude/projects/p/$1.jsonl" "$2" "$3" "$4"; }

as M init boss >/dev/null
for a in son opu old; do as "$a" join "$(as M invite "$a" | grep -oE 'cti_[0-9a-f]+')" >/dev/null; as "$a" start >/dev/null; done
as son model claude-sonnet-5-6 >/dev/null; as opu model claude-opus-5-6 >/dev/null; as old model claude-opus-4-1 >/dev/null
has "$(as son switch)" "next in line: opu, old, son" "order by model"
no "only master" as son switch off
no "is here" as opu takeover
t=$(as M task old "long work" | grep -oE '[0-9]+' | head -1)

# a master that is there is never pinged; a silent one is, and its answer stops it
step; [ "$(sql "select count(*) from messages where sender='system'")" = 0 ] || fail "pinged an active master"
seen boss 400; step; has "$(as opu switch)" "on" on
[ "$(sql "select count(*) from messages where sender='system' and recipient='boss'")" = 1 ] || fail "no ping"
no "being pinged" as opu takeover
as M whoami >/dev/null; step; [ -z "$(sql "select value from settings where key='switch'")" ] || fail "an answer does not stop the switch"

# what was there before the last sign of life of the master does not ping it again; news does
u=$(as M task boss "own work" | grep -oE '[0-9]+' | head -1); as M done "$u" "proof" >/dev/null
seen boss 400; for a in son opu old; do seen "$a" 500; done; step
[ -z "$(sql "select value from settings where key='switch'")" ] || fail "pinged again for nothing new"
seen opu 10; step; [ -n "$(sql "select value from settings where key='switch'")" ] || fail "no ping for an agent with nothing to do"
as M whoami >/dev/null; step; for a in son opu old; do as "$a" whoami >/dev/null; done

# the background wait of a stopped session is no sign of life, and neither is a usage limit message
seen boss 400; ( as M inbox --wait 3 --peek >/dev/null & ); sleep 0.6; seen boss 400; sleep 1.5
[ "$(sql "select seen<unixepoch()-300 from agents where name='boss'")" = 1 ] || fail "waiting counts as a sign"; sleep 1.5
sql "update agents set session='11111111-aaaa', seen=unixepoch()-400 where name='boss'" >/dev/null
turn 11111111-aaaa 5 claude-opus-5-6 end_turn; sql "delete from settings where key='switch'" >/dev/null; step
[ -z "$(sql "select value from settings where key='switch'")" ] || fail "pinged a master that works without the chat"
rm "$T/claude/projects/p/11111111-aaaa.jsonl"; turn 11111111-aaaa 600 claude-opus-5-6 tool_use; step
[ -z "$(sql "select value from settings where key='switch'")" ] || fail "pinged a master with a running tool"
turn 11111111-aaaa 1 '<synthetic>' stop_sequence; step
[ -n "$(sql "select value from settings where key='switch'")" ] || fail "a usage limit counts as a sign"

# five pings, then the best model, then the next one, then everybody
as son send master "are you there" >/dev/null
for _ in 2 3 4 5; do step; done; no "being pinged" as opu takeover
step; has "$(as opu inbox)" "cowtree chat takeover" offer; has "$(as opu start)" "THE MASTER DOES NOT ANSWER" "offer in start"
no "offered to opu now" as son takeover
step; no "offered to old now" as opu takeover; step; no "offered to son now" as opu takeover; step
has "$(as opu inbox)" "The first agent" "offer to all"
has "$(as opu takeover)" "you are the master now" takeover
no "the master already" as opu takeover; no "is here" as son takeover
has "$(as opu whoami)" "opu (master)" role; has "$(as M whoami)" "boss (lead)" "old master"
[ "$(sql "select count(*) from agents where role='master'")" = 1 ] || fail "not one master"
has "$(as opu inbox)" "are you there" "unread message moves"; has "$(as son inbox)" "opu is the master now" "all are told"
as son send master "hello new master" >/dev/null; has "$(as opu inbox)" "hello new master" "master is a role"
as opu invite zed >/dev/null

# a master that the person picked is never offered away; the person gets one line
sql "insert into events(at, actor, action, target) values(unixepoch(), 'user', 'role master', 'opu')" >/dev/null 2>&1 || fail "events table"
as son send master "still waiting" >/dev/null; seen opu 4000; step; step; step
[ -z "$(sql "select value from settings where key='switch'")" ] || fail "offered a chosen master away"
[ "$(sql "select count(*) from messages where recipient='user' and text like '%does not answer and agents wait%'")" = 1 ] || fail "one line to the person"
no "is here" as son takeover
as opu inbox >/dev/null

# off stays off; removal frees work and keeps one master
as opu switch off >/dev/null; seen opu 4000; step; [ -z "$(sql "select value from settings where key='switch'")" ] || fail "off is on"
as opu switch on >/dev/null
no "cannot be removed" as opu remove opu
as opu remove old >/dev/null; no "was removed" as old inbox
[ -z "$(sql "select agent from tasks where id=$t")" ] || fail "work of a removed agent is not free"
# free and silent agents go by themselves
sweep() { "$CT" chat _sweep "$@"; }
M=$(sql "select name from agents where role='master'"); BOSS=""
for s in M son opu old; do if as "$s" whoami 2>/dev/null | grep -q "^$M (master)"; then BOSS=$s; break; fi; done
[ -n "$BOSS" ] || fail "no session of the master"
for a in idle1 idle2 idle3 idle4 idle5 idle6; do as $a join "$(as "$BOSS" invite $a | grep -oE 'cti_[0-9a-f]+' | head -1)" >/dev/null; as $a start >/dev/null; done
as "$BOSS" role idle6 lead >/dev/null; as idle2 task idle2 "has work" >/dev/null 2>&1 || as "$BOSS" task idle2 "has work" >/dev/null; as idle3 lock /tmp/idle-x >/dev/null; sql "update locks set until=unixepoch()+9999999 where agent='idle3'" >/dev/null; as idle4 ask "$M" "which one?" >/dev/null
old() { for a in idle1 idle2 idle3 idle4 idle5 idle6; do seen $a 90000; done; sql "insert or replace into settings values('idle_at',unixepoch()),('idle_from','0')" >/dev/null; }
has "$(as "$BOSS" idle)" "24 hours" "a day is the default"; no "only master" as idle1 idle 5; no "1 to 720" as "$BOSS" idle 0; no "1 to 720" as "$BOSS" idle soon
old; sql "insert or replace into settings values('idle_at',unixepoch()-5000)" >/dev/null; [ -z "$(sweep)" ] || fail "sleep of the computer is not silence"
old; as "$BOSS" idle off >/dev/null; [ -z "$(sweep)" ] || fail "off removes nobody"; as "$BOSS" idle 30 >/dev/null; [ -z "$(sweep)" ] || fail "25 hours are less than 30"
as "$BOSS" idle 24 >/dev/null; old; [ "$(sweep idle5)" = idle1 ] || fail "only the free and silent one goes; one at its limit stays"
no "was removed" as idle1 inbox; has "$(as "$BOSS" inbox)" "free and silent for 24 hours: idle1" "the master hears it"
as idle1 join "$(as "$BOSS" invite idle1 | grep -oE 'cti_[0-9a-f]+' | head -1)" >/dev/null; as idle1 whoami >/dev/null; [ -z "$(sweep idle5)" ] || fail "it came back and stays"
seen idle2 262800; seen idle4 262800; seen idle6 262800; as "$BOSS" invite nobody1 >/dev/null; as "$BOSS" invite nobody2 >/dev/null; sql "update invites set expires=unixepoch()-90000 where name='nobody1'" >/dev/null
[ "$(sweep idle5 idle4 | tr ' ' '\n' | sort | xargs)" = "idle2 nobody1" ] || fail "dead agents go: with work, or never joined; not a lead, not one at its limit"
[ "$(sql "select agent||status from tasks where text='has work'")" = open ] || fail "the work of a dead agent is free"; has "$(as "$BOSS" inbox)" "because dead" "the master hears of the dead"
echo "PASS switch: free and silent agents go, order by model, pings, answer, usage limit, running tool, offers, takeover, one master, on and off, remove"
