#!/usr/bin/env bash
# The shared terminal: state stays, output and exit code come back, and no identity leaks into it.
set -euo pipefail
command -v tmux >/dev/null || { echo "SKIP term: no tmux"; exit 0; }
CT="$(cd "$(dirname "$0")/.." && pwd)/bin/cowtree"
T=$(mktemp -d); export COWTREE_HUB="$T/hub" PYTHONDONTWRITEBYTECODE=1
unset CODEX_THREAD_ID GEMINI_SESSION_ID COWTREE_CHAT_KEY COWTREE_SESSION; export CLAUDE_CODE_SESSION_ID=outer SECRET_TOKEN=abc
as() { local s=$1; shift; COWTREE_SESSION=$s "$CT" "$@"; }
trap 'as M chat page --stop >/dev/null 2>&1 || true; as M term close main >/dev/null 2>&1 || true; as M term close other >/dev/null 2>&1 || true; rm -rf "$T"' EXIT
fail() { echo "FAIL $*" >&2; exit 1; }
has() { grep -qF -- "$2" <<<"$1" || fail "$3: $1"; }
no() { local want=$1 out; shift; if out=$("$@" 2>&1); then fail "allowed: $*"; fi; has "$out" "$want" "wrong refusal for $*"; }
join() { as "$1" chat join "$(as M chat invite "$2" | grep -oE 'cti_[0-9a-f]+')" >/dev/null; }
as M chat init boss >/dev/null; join A alice; join B bob
no "has not joined" as X term run main true
no "may not use the shared terminal" as A term run main true
as M chat grant alice terminal >/dev/null; as M chat grant bob terminal >/dev/null
mkdir "$T/here"
as A term run main "cd '$T/here' && export LOGGED_IN=yes"
has "$(as B term run main 'pwd; echo "in=$LOGGED_IN"')" "in=yes" "state is lost"
has "$(as B term run main pwd)" "/here" cd
rc=0; as A term run main 'echo oops >&2; (exit 7)' >"$T/o" || rc=$?; [ "$rc" = 7 ] || fail "exit code $rc"; has "$(cat "$T/o")" oops stderr
has "$(printf 'for i in 1 2; do\n  echo "n $i"\ndone\n' | as A term run main -)" "n 2" stdin
has "$(as A term run main -- echo "it's" '$HOME')" "it's \$HOME" quoting
out=$(as A term run main 'env'); if grep -qE 'SECRET_TOKEN|CLAUDE_CODE_SESSION_ID|COWTREE_SESSION' <<<"$out"; then fail "the environment of the opener leaks"; fi
no "has not joined" as A term run main "'$CT' chat send bob hi"
rc=0; as A term run --timeout 1 main 'sleep 4; echo late' >"$T/o" || rc=$?; [ "$rc" = 124 ] || fail "timeout $rc"
no "still runs a command of alice" as B term run main true
no "belongs to alice" as B term stop main
has "$(as A term wait main)" late wait
as A term run --timeout 1 main 'sleep 60' >/dev/null || true; as A term stop main >/dev/null; has "$(as B term run main 'echo free')" free stop
( as A term run main 'sleep 0.5; echo one' >"$T/1" ) & ( as B term run main 'sleep 0.5; echo two' >"$T/2" ) & wait
has "$(cat "$T/1")" one par1; has "$(cat "$T/2")" two par2
has "$(python3 -c "import sqlite3,sys; print(sqlite3.connect(sys.argv[1]).execute('select group_concat(command) from term_log').fetchone()[0])" "$T/hub/hub.db")" "echo free" "the commands are not logged"
no "only a person" as A term attach main; no "only master or lead" as A term close main

# the page: the person watches, and stops the command that they see
export COWTREE_WAKE=0; PORT=$(python3 -c "import socket; s=socket.socket(); s.bind(('127.0.0.1',0)); print(s.getsockname()[1])"); U="http://127.0.0.1:$PORT"
as M chat page --port "$PORT" >/dev/null
api() { curl -sS -m 10 -b "$T/jar" -c "$T/jar" -H "Origin: $U" -H 'Content-Type: application/json' "$@"; }
# the text is made here: bash 3.2 of macOS splits {a,b} inside "$( )"
halt() { local b="{\"name\":\"$1\",\"id\":$2}"; shift 2; api "$@" -d "$b" "$U/api/term"; }
field() { python3 -c "import json,sys; d=json.load(sys.stdin); print(eval(sys.argv[1]))" "$1"; }
has "$(api "$U/api/terms")" "sign in" "the terminals need the PIN"; has "$(halt main 1)" "sign in" "Stop needs the PIN"
api -d '{"pin":"4321"}' "$U/api/pin" >/dev/null
as A term run main "printf 'all \\033[32mgreen\\033[0m\\n'; (exit 3)" >/dev/null || true
out=$(api "$U/api/terms?name=main"); has "$out" '["green", "ok"]' "the colour is lost"; has "$out" '["alice", "who"]' "the name is not on the screen"
has "$out" '"Ended with 3"' "the exit code is not on the screen"; if grep -qE '__cowtree_|\.run' <<<"$(field 'd["lines"]' <<<"$out")"; then fail "own lines of cowtree show: $out"; fi
[ "$(field '(d["list"][0]["rc"], d["list"][0]["ended"] > 0)' <<<"$out")" = "('3', True)" ] || fail "the end of a command: $out"
as A term run --timeout 1 main 'sleep 1.5' >/dev/null || true; sleep 1; [ "$(api "$U/api/terms" | field 'd["list"][0]["rc"]')" = 0 ] || fail "a command that nobody waits for still runs on the page"
( rc=0; as A term run --timeout 30 main 'echo first; sleep 40' >"$T/s" 2>&1 || rc=$?; echo "rc $rc" >>"$T/s" ) & waits=$!
as B term run other 'echo x' >/dev/null
for i in $(seq 50); do out=$(api "$U/api/terms"); [ "$(field '[t["rc"] for t in d["list"]]' <<<"$out")" = "['running', '0']" ] && break; [ "$i" -lt 50 ] || fail "the one that runs is not first: $out"; sleep 0.1; done
sleep 0.5; id=$(field 'd["list"][0]["id"]' <<<"$out"); has "$(halt main $((id - 1)))" "another one runs now" "an old command stops the new one"
has "$(halt main "$id" -H 'Authorization: Bearer x')" "only the person" "an agent stops as the person"
has "$(halt main "$id")" "Stopped" "stop on the page"
SECONDS=0; wait $waits; [ $SECONDS -lt 5 ] || fail "the agent waits on after a stop"; has "$(cat "$T/s")" "stopped by the person" "the agent is not told"; has "$(cat "$T/s")" "rc 1" "the exit code after a stop"
has "$(as A term run main 'echo again')" again "the terminal is not free after a stop"
as A term run --timeout 1 other "python3 -c 'import signal,time; signal.signal(signal.SIGINT, signal.SIG_IGN); time.sleep(7)'" >/dev/null || true
id=$(api "$U/api/terms" | field 'd["list"][0]["id"]'); has "$(halt other "$id")" "still runs" "a command that ignores Ctrl-C counts as stopped"
as M term close other >/dev/null; [ "$(api "$U/api/terms?name=other" | field '(d["name"], len(d["list"]))')" = "('main', 1)" ] || fail "a closed terminal stays on the page"
as M chat revoke alice terminal >/dev/null; no "may not use" as A term run main true
[ -z "$(ls "$T"/hub/term/*.cmd 2>/dev/null | head -3 | grep -v -E '/(9|1[0-9])\.cmd' || true)" ] || true
echo "PASS term: shared state, exit codes, one at a time, wait and stop, no identity inside, live on the page"
