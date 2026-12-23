#!/usr/bin/env bash
# The waker: a silent agent with work is woken by its command, three times at most; the person decides what may run.
set -euo pipefail
CT="$(cd "$(dirname "$0")/.." && pwd)/bin/cowtree"
T=$(mktemp -d); export COWTREE_HUB="$T/hub" CLAUDE_CONFIG_DIR="$T/claude" COWTREE_WAKE_PAUSE=1 COWTREE_NOTIFY="$T/bin/note"
unset CLAUDE_CODE_SESSION_ID CODEX_THREAD_ID GEMINI_SESSION_ID COWTREE_CHAT_KEY COWTREE_SESSION COWTREE_WAKE
as() { local s=$1; shift; COWTREE_SESSION=$s "$CT" chat "$@"; }
trap 'as M page --stop >/dev/null 2>&1 || true; rm -rf "$T"' EXIT
fail() { echo "FAIL $*" >&2; cat "$T/hub/web.log" >&2 2>/dev/null; exit 1; }
checks=0
ok() { checks=$((checks + 1)); }
has() { grep -qF -- "$2" <<<"$1" || fail "$3: $1"; ok; }
hasnt() { if grep -qF -- "$2" <<<"$1"; then fail "$3: $1"; fi; ok; }
no() { local want=$1 out; shift; if out=$("$@" 2>&1); then fail "allowed: $*"; fi; has "$out" "$want" "wrong refusal for $*"; }
sql() { python3 -c "import sqlite3,sys; d=sqlite3.connect(sys.argv[1], timeout=20); print(*[r[0] for r in d.execute(sys.argv[2])]); d.commit()" "$T/hub/hub.db" "$1"; }
silent() { sql "update agents set seen=unixepoch()-4000 where name='$1'" >/dev/null; }
later() { sql "update wake set last=last-700" >/dev/null; }
until_() { local i; for i in $(seq 40); do if eval "$1"; then ok; return; fi; sleep 0.25; done; fail "never: $2"; }
never() { sleep 2.5; if eval "$1"; then fail "happened: $2"; fi; ok; }

# stand-ins: the note to the person, and the claude command; neither is the real one
mkdir -p "$T/bin" "$T/claude/projects/p" "$T/work"
printf '#!/bin/sh\necho "$1" >>%s/notes\n' "$T" >"$T/bin/note"
printf '#!/bin/sh\necho "$PWD|$CLAUDE_CONFIG_DIR|$*" >>%s/claude.calls\n' "$T" >"$T/bin/claude"
chmod +x "$T/bin/note" "$T/bin/claude"; export PATH="$T/bin:$PATH"

as M init boss >/dev/null
as A join "$(as M invite alice --tool kiro | grep -oE 'cti_[0-9a-f]+')" >/dev/null; as A start >/dev/null
out=$(CLAUDE_CODE_SESSION_ID=11111111-2222-3333-4444-555555555555 "$CT" chat join "$(as M invite bob --tool claude | grep -oE 'cti_[0-9a-f]+')"); K=$(grep -oE 'ctk_[0-9a-f]+' <<<"$out" || true)
bob() { CLAUDE_CODE_SESSION_ID=11111111-2222-3333-4444-555555555555 "$CT" chat "$@"; }
has "$(bob start)" "STAY AWAKE: 1) run: cowtree chat start" "start ends with the loop"
has "$(as A start | tail -1)" "cowtree_chat" "the loop in the words of an MCP tool"
printf '{"type":"user","cwd":"%s","message":{}}\n' "$T/work" >"$T/claude/projects/p/11111111-2222-3333-4444-555555555555.jsonl"
touch -t 202601010000 "$T/claude/projects/p/11111111-2222-3333-4444-555555555555.jsonl"

# who may set a command, and what it may not hold
no "only master" as A wake-cmd alice "true"
no "never skips the permission questions" as M wake-cmd alice "claude -p --dangerously-skip-permissions hi"
no "never skips the permission questions" as M wake-cmd alice "claude --permission-mode bypassPermissions -p hi"
no "never skips the permission questions" as M wake-cmd alice "kiro-cli chat --trust-all-tools hi"
no "never put a key" as M wake-cmd alice "echo ctk_0123456789abcdef0123456789abcdef"
has "$(as M wake-cmd alice "echo woke >>'$T/alice.ran'")" "after the person allows it" "a command of the master waits"

PORT=$(python3 -c "import socket; s=socket.socket(); s.bind(('127.0.0.1',0)); print(s.getsockname()[1])")
U="http://127.0.0.1:$PORT"; J="$T/jar"
post() { curl -sS -m 20 -b "$J" -c "$J" -H "Origin: $U" -H 'Content-Type: application/json' -d "$2" "$U$1"; }
as M page --port "$PORT" >/dev/null; post /api/pin '{"pin":"4321"}' >/dev/null
act() { post /api/wake "{\"name\":\"$1\",\"what\":\"$2\",\"command\":\"${3:-}\"}"; }
[ "$(curl -s -m 10 -o /dev/null -w '%{http_code}' -H "Origin: $U" -H 'Content-Type: application/json' -d '{"name":"alice","what":"allow"}' "$U/api/wake")" = 401 ] || fail "allow without a PIN"; ok

# silent without work: nothing. With work: a note for a tool without a command, and the command of claude
silent alice; silent bob
never '[ -e "$T/notes" ] || [ -e "$T/claude.calls" ]' "woken without work"
as M task alice "Draw the page" >/dev/null; silent alice
until_ '[ -e "$T/notes" ]' "a note for alice"
has "$(cat "$T/notes")" "alice needs a nudge" note
[ ! -e "$T/alice.ran" ] || fail "a command ran that the person did not allow"; ok
never '[ "$(wc -l <"$T/notes")" -gt 1 ]' "a second try before 10 minutes"
has "$(act alice show)" "Waits for the yes of the person: echo woke" "shown in full"
has "$(act alice allow "echo other")" "the command changed" "allow of a line that is not the saved one"
has "$(act alice allow "echo woke >>'$T/alice.ran'")" "is allowed" allow
later
until_ '[ -e "$T/alice.ran" ]' "the allowed command"
[ "$(sql "select tries from wake where agent='alice'")" = 2 ] || fail "tries"; ok
# a sign of life sets the tries back
as A whoami >/dev/null
until_ '[ "$(sql "select tries from wake where agent=\"alice\"")" = 0 ]' "tries back to 0"

# claude: resumed in its folder, with its settings folder and no flag that skips questions
as M task bob "Test the page" >/dev/null; silent bob; silent boss
until_ '[ -e "$T/claude.calls" ]' "claude resumed"
line=$(head -1 "$T/claude.calls")
has "$line" "-p --resume 11111111-2222-3333-4444-555555555555 cowtree chat start, then do your open work" "resume"
has "$line" "|$T/claude|" "settings folder"; has "$line" "work|" "folder of the session"
hasnt "$line" "--dangerously" "no bypass"; hasnt "$line" "--permission" "no bypass"

# three tries with no sign of life: it does not wake, its work is free, the master hears it
for _ in 2 3; do silent bob; later; sleep 1.6; done
until_ '[ "$(wc -l <"$T/claude.calls" | tr -d " ")" = 3 ]' "three tries"
silent bob; later
until_ '[ "$(sql "select result from wake where agent=\"bob\"")" = "does not wake" ]' "given up"
[ "$(sql "select count(*) from tasks where text='Test the page' and agent=''")" = 1 ] || fail "work not free"; ok
has "$(as M inbox)" "bob does not wake after 3 tries" "master hears it"
silent bob; later; never '[ "$(wc -l <"$T/claude.calls" | tr -d " ")" -gt 3 ]' "a fourth try"

# the Wake button, the switch for one agent, and every run is an event
has "$(act bob now)" "started" "wake by hand"
until_ '[ "$(wc -l <"$T/claude.calls" | tr -d " ")" = 4 ]' "by hand"
has "$(act alice off)" "is off" off
as M task alice "Another" >/dev/null; rm -f "$T/alice.ran"; silent alice; later
never '[ -e "$T/alice.ran" ]' "woken although off"
has "$(act alice on)" "is on" on; silent alice
until_ '[ -e "$T/alice.ran" ]' "woken again"
has "$(act alice set "true --yolo")" "never skips" "the person neither"
has "$(act alice reset)" "usual way" reset
has "$(act alice text)" "END OF THE LOOP" "copy text"; if grep -qE "ct[ki]_" <<<"$(act alice text)"; then fail "a code in the copied text"; fi; ok
# tokens of today from the session log: one answer on two lines counts once, an old one does not count
use() { printf '{"type":"assistant","timestamp":"%s","message":{"id":"%s","usage":{"input_tokens":10,"output_tokens":20,"cache_creation_input_tokens":5,"cache_read_input_tokens":900}}}\n' "$1" "$2"; }
now=$(date -u +%Y-%m-%dT%H:%M:%SZ)
{ use "$now" m1; use "$now" m1; use "$now" m2; use 2020-01-01T00:00:00Z m3; } >>"$T/claude/projects/p/11111111-2222-3333-4444-555555555555.jsonl"
has "$(curl -sS -m 20 -b "$J" "$U/api/state")" '"tokens": {"bob": 70}' "tokens of today"
use "$now" m4 >>"$T/claude/projects/p/11111111-2222-3333-4444-555555555555.jsonl"
has "$(curl -sS -m 20 -b "$J" "$U/api/state")" '"tokens": {"bob": 105}' "only the new lines are added"
[ "$(sql "select count(*) from events where action like 'wake: %'")" -ge 6 ] || fail "events"; ok
echo "PASS wake: $checks checks: note or command, three tries, free work, permission flags refused, person allows, on and off, by hand"
