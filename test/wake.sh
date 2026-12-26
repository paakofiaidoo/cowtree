#!/usr/bin/env bash
# The waker: off until the person switches it on; never a second copy of an open session; limits; what may run.
set -euo pipefail
CT="$(cd "$(dirname "$0")/.." && pwd)/bin/cowtree"
T=$(mktemp -d); export COWTREE_HUB="$T/hub" CLAUDE_CONFIG_DIR="$T/claude" COWTREE_WAKE_PAUSE=1 COWTREE_NOTIFY="$T/bin/note"
unset CLAUDE_CODE_SESSION_ID CODEX_THREAD_ID GEMINI_SESSION_ID COWTREE_CHAT_KEY COWTREE_SESSION COWTREE_WAKE
as() { local s=$1; shift; COWTREE_SESSION=$s "$CT" chat "$@"; }
started() { cat "$T/pids" 2>/dev/null || true; }
# the stand-in programs and the stand-in open session are ours: stopped by their numbers
trap 'as M page --stop >/dev/null 2>&1 || true; for p in $(started) ${APP:-}; do kill "$p" 2>/dev/null || true; done; rm -rf "$T"' EXIT
fail() { echo "FAIL $*" >&2; cat "$T/hub/web.log" >&2 2>/dev/null; exit 1; }
checks=0
ok() { checks=$((checks + 1)); }
has() { grep -qF -- "$2" <<<"$1" || fail "$3: $1"; ok; }
hasnt() { if grep -qF -- "$2" <<<"$1"; then fail "$3: $1"; fi; ok; }
no() { local want=$1 out; shift; if out=$("$@" 2>&1); then fail "allowed: $* -> $out"; fi; has "$out" "$want" "wrong refusal for $*"; }
sql() { python3 -c "import sqlite3,sys; d=sqlite3.connect(sys.argv[1], timeout=20); print(*[r[0] for r in d.execute(sys.argv[2])]); d.commit()" "$T/hub/hub.db" "$1"; }
silent() { sql "update agents set seen=unixepoch()-4000 where name='$1'" >/dev/null; }
later() { sql "update wake set last=last-700" >/dev/null; }
until_() { local i; for i in $(seq 40); do if eval "$1"; then ok; return; fi; sleep 0.25; done; fail "never: $2"; }
never() { sleep 2.5; if eval "$1"; then fail "happened: $2"; fi; ok; }

# stand-ins: the note to the person, and the claude command; neither is the real one
mkdir -p "$T/bin" "$T/claude/projects/p" "$T/claude/sessions" "$T/work"
printf '#!/bin/sh\necho "$1" >>%s/notes\n' "$T" >"$T/bin/note"
printf '#!/bin/sh\necho "$PWD|$CLAUDE_CONFIG_DIR|$*" >>%s/claude.calls\n[ -e %s/slow ] || exit 0\necho $$ >>%s/pids\nexec sleep 120\n' "$T" "$T" "$T" >"$T/bin/claude"
chmod +x "$T/bin/note" "$T/bin/claude"; export PATH="$T/bin:$PATH"
calls() { cat "$T/claude.calls" 2>/dev/null | wc -l | tr -d ' '; }
notes() { cat "$T/notes" 2>/dev/null | wc -l | tr -d ' '; }
S=11111111-2222-3333-4444-555555555555
log_for() { printf '{"type":"user","cwd":"%s","message":{}}\n' "$T/work" >"$T/claude/projects/p/$1.jsonl"; touch -t 202601010000 "$T/claude/projects/p/$1.jsonl"; }
claude_agent() { # name session
  CLAUDE_CODE_SESSION_ID=$2 "$CT" chat join "$(as M invite "$1" --tool claude | grep -oE 'cti_[0-9a-f]+')" >/dev/null
  CLAUDE_CODE_SESSION_ID=$2 "$CT" chat start >/dev/null; log_for "$2"; }

as M init boss >/dev/null
sqlite3 "$COWTREE_HUB/hub.db" "insert or replace into settings values('keep_tasks','off')"
as A join "$(as M invite alice --tool kiro | grep -oE 'cti_[0-9a-f]+')" >/dev/null
has "$(as A start | tail -1)" "cowtree_chat" "the loop in the words of an MCP tool"
claude_agent bob $S
has "$(CLAUDE_CODE_SESSION_ID=$S "$CT" chat start)" "STAY AWAKE: 1) run: cowtree chat start" "start ends with the loop"; has "$(CLAUDE_CODE_SESSION_ID=$S "$CT" chat start)" "run in the foreground, as the last command of your turn: cowtree chat inbox --wait 3600" "the wait runs in the foreground"
log_for $S

# who may set a command, and what it may not hold
no "only master" as A wake-cmd bob "true"
for bad in "claude -p --dangerously-skip-permissions hi" "claude --permission-mode bypassPermissions -p hi" "kiro-cli chat --trust-all-tools hi" \
  "claude -p --settings /tmp/s.json hi" "claude -p --plugin-dir /tmp/p hi" "claude -p --add-dir / hi" "gemini -y hi" "codex -a never hi" "kiro-cli chat '-a' hi"; do
  no "may not skip permission questions" as M wake-cmd bob "$bad"
done
no "never put a key" as M wake-cmd bob "echo ctk_0123456789abcdef0123456789abcdef"

PORT=$(python3 -c "import socket; s=socket.socket(); s.bind(('127.0.0.1',0)); print(s.getsockname()[1])")
U="http://127.0.0.1:$PORT"; J="$T/jar"
post() { curl -sS -m 20 -b "$J" -c "$J" -H "Origin: $U" -H 'Content-Type: application/json' -d "$2" "$U$1"; }
as M page --port "$PORT" >/dev/null; post /api/pin '{"pin":"4321"}' >/dev/null
act() { post /api/wake "{\"name\":\"$1\",\"what\":\"$2\",\"command\":\"${3:-}\"}"; }
[ "$(curl -s -m 10 -o /dev/null -w '%{http_code}' -H "Origin: $U" -H 'Content-Type: application/json' -d '{"name":"bob","what":"on"}' "$U/api/wake")" = 401 ] || fail "on without a PIN"; ok

# off by default: work and silence alone start nothing and show nothing
as M task alice "Draw the page" >/dev/null; as M task bob "Test the page" >/dev/null; silent alice; silent bob; silent boss
never '[ "$(calls)$(notes)" != 00 ]' "woken although nobody switched it on"

# on: claude is resumed in its folder, with its settings folder and no flag that skips questions
has "$(act bob show)" "claude -p --resume $S" "the command is shown before the switch"
has "$(act bob on)" "is on" on
until_ '[ "$(calls)" = 1 ]' "claude resumed"
line=$(head -1 "$T/claude.calls")
has "$line" "-p --resume $S cowtree chat start, then do your open work" "resume"
has "$line" "|$T/claude|" "settings folder"; has "$line" "work|" "folder of the session"
hasnt "$line" "--dangerously" "no bypass"; hasnt "$line" "--permission" "no bypass"

# never a second copy: the session is open in the app
sleep 120 & APP=$!
printf '{"pid":%s,"sessionId":"%s","status":"idle"}' "$APP" $S >"$T/claude/sessions/$APP.json"
silent bob; later
until_ '[ "$(notes)" = 1 ]' "a note for an open session"
has "$(sql "select result from wake where agent='bob'")" "its session is open" "why"
has "$(act bob show)" "Its session is open now" "shown"
has "$(act bob now)" "its session is open" "also by hand"
[ "$(calls)" = 1 ] || fail "a second copy was started"; ok
n=$(notes); silent bob; later; never '[ "$(calls)" != 1 ] || [ "$(notes)" != "$n" ]' "started, or a note again and again"
[ "$(sql "select count(*) from tasks where text='Test the page' and agent='bob'")" = 1 ] || fail "work of an open agent was taken"; ok
# cannot be told: the list is broken, or there is none
echo broken >"$T/claude/sessions/x.json"; rm "$T/claude/sessions/$APP.json"
has "$(act bob now)" "cannot be told" "broken list"
rm -r "$T/claude/sessions"
has "$(act bob now)" "cannot be told" "no list"
[ "$(calls)" = 1 ] || fail "started without knowing"; ok
mkdir "$T/claude/sessions"
# closed again (the process is gone): it is woken
printf '{"pid":%s,"sessionId":"%s","status":"idle"}' "$APP" $S >"$T/claude/sessions/$APP.json"; kill "$APP"; wait "$APP" 2>/dev/null || true; APP=
silent bob; later
until_ '[ "$(calls)" = 2 ]' "woken after the app closed it"

# a tool with no list of open sessions gets a note, also with a command that the person wrote
: >"$T/notes"
has "$(act alice set "echo woke >>'$T/alice.ran'")" "is saved" set; act alice on >/dev/null; silent alice
until_ 'grep -q "alice needs a nudge" "$T/notes"' "a note for alice"
has "$(sql "select result from wake where agent='alice'")" "cannot be told" "why"
[ ! -e "$T/alice.ran" ] || fail "a command ran for a session that cannot be told"; ok
act alice off >/dev/null

# what the person set, only the person changes
no "only the person changes it" as M wake-cmd alice "true"
no "only the person changes it" as M wake-cmd alice --reset
no "unrecognized arguments" as M wake-cmd alice --on
has "$(as M wake-cmd bob "echo hi")" "after the person allows it" "a command of the master waits"
has "$(act bob show)" "Waits for the yes of the person: echo hi" "shown in full"
has "$(act bob allow "echo other")" "the command changed" "allow of a line that is not the saved one"
has "$(act bob allow "echo hi")" "is allowed" allow
no "only the person changes it" as M wake-cmd bob "true"
has "$(act bob set "true --yolo")" "may not skip permission questions" "the person neither"
has "$(act bob reset)" "usual way" reset

# a session name that is not an id never reaches a command line
claude_agent eve "--dangerously-skip-permissions-000000"
has "$(act eve show)" "no command" "a name that begins with dashes"
hasnt "$(act eve show)" "claude -p" "no command line"

# limits: 2 at one time
for n in c d e; do claude_agent "w$n" "22222222-2222-3333-4444-55555555555$(printf '%s' $n)"; done
sql "delete from events where action='wake: started'" >/dev/null
act bob off >/dev/null; touch "$T/slow"; rm -f "$T/claude.calls"
for n in c d e; do as M task "w$n" "Work of w$n" >/dev/null; silent "w$n"; act "w$n" on >/dev/null; done
until_ '[ "$(calls)" = 2 ]' "two start"
never '[ "$(calls)" -gt 2 ]' "a third at the same time"
third=$(sql "select agent from wake where agent like 'w%' and pid=0")
has "$(act "$third" now)" "2 wakes run already" "also by hand"
rm "$T/slow"; kill "$(head -1 "$T/pids")"
until_ '[ "$(calls)" = 3 ]' "the third after one ended"
for p in $(started); do kill "$p" 2>/dev/null || true; done

# limits: 6 starts an hour for all, 4 a day for one
again() { sql "update wake set last=last-700, tries=0, result='' where agent='wc'" >/dev/null; silent wc; }
act wd off >/dev/null; act we off >/dev/null
# one transaction: with a moment without starts the waker would rightly begin
fill() { python3 - "$T/hub/hub.db" "$@" <<'P'
import sqlite3, sys, time
d = sqlite3.connect(sys.argv[1], timeout=20, isolation_level=None)
d.execute("begin immediate")
d.execute("delete from events where action='wake: started'")
d.executemany("insert into events(actor,action,target,at) values('system','wake: started',?,?)", [(sys.argv[2], time.time() - float(sys.argv[4]))] * int(sys.argv[3]))
d.execute("commit")
P
}
fill other 6 60; rm -f "$T/claude.calls"; again
never '[ "$(calls)" != 0 ]' "a seventh start in one hour"
fill wc 4 7200; again
never '[ "$(calls)" != 0 ]' "a fifth start of one agent in a day"
fill wc 3 7200; again
until_ '[ "$(calls)" = 1 ]' "inside both limits"

# one switch stops all waking, and only the person has it
has "$(act '' stop)" "no agent is woken" stop
has "$(curl -sS -m 20 -b "$J" "$U/api/state")" '"wake_stopped": true' "the page knows"
fill other 0 0; again; never '[ "$(calls)" != 1 ]' "woken although all waking is stopped"
has "$(act '' go)" "woken again" go
until_ '[ "$(calls)" = 2 ]' "woken after go"

# three starts with no sign of life: it does not wake, its work is free, the master hears it
fill other 0 0; sql "update wake set tries=3, last=last-700, result='' where agent='wc'" >/dev/null; silent wc
until_ '[ "$(sql "select result from wake where agent=\"wc\"")" = "does not wake" ]' "given up"
[ "$(sql "select count(*) from tasks where text='Work of wc' and agent=''")" = 1 ] || fail "work not free"; ok
has "$(as M inbox)" "wc does not wake after 3 tries" "master hears it"

has "$(act alice text)" "END OF THE LOOP" "copy text"; if grep -qE "ct[ki]_" <<<"$(act alice text)"; then fail "a code in the copied text"; fi; ok
# tokens of today from the session log: one answer on two lines counts once, an old one does not count
use() { printf '{"type":"assistant","timestamp":"%s","message":{"id":"%s","usage":{"input_tokens":10,"output_tokens":20,"cache_creation_input_tokens":5,"cache_read_input_tokens":900}}}\n' "$1" "$2"; }
now=$(date -u +%Y-%m-%dT%H:%M:%SZ)
{ use "$now" m1; use "$now" m1; use "$now" m2; use 2020-01-01T00:00:00Z m3; } >>"$T/claude/projects/p/$S.jsonl"
has "$(curl -sS -m 20 -b "$J" "$U/api/state")" '"tokens": {"bob": 70}' "tokens of today"
use "$now" m4 >>"$T/claude/projects/p/$S.jsonl"
has "$(curl -sS -m 20 -b "$J" "$U/api/state")" '"tokens": {"bob": 105}' "only the new lines are added"
[ "$(sql "select count(*) from events where action like 'wake: %'")" -ge 1 ] || fail "events"; ok
echo "PASS wake: $checks checks: off by default, no second copy of an open session, limits, stop all, permission flags refused, only the person changes what the person set"
