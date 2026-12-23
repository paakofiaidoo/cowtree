#!/usr/bin/env bash
# The shared terminal: state stays, output and exit code come back, and no identity leaks into it.
set -euo pipefail
command -v tmux >/dev/null || { echo "SKIP term: no tmux"; exit 0; }
CT="$(cd "$(dirname "$0")/.." && pwd)/bin/cowtree"
T=$(mktemp -d); export COWTREE_HUB="$T/hub" PYTHONDONTWRITEBYTECODE=1
unset CODEX_THREAD_ID GEMINI_SESSION_ID COWTREE_CHAT_KEY COWTREE_SESSION; export CLAUDE_CODE_SESSION_ID=outer SECRET_TOKEN=abc
as() { local s=$1; shift; COWTREE_SESSION=$s "$CT" "$@"; }
trap 'as M term close main >/dev/null 2>&1 || true; rm -rf "$T"' EXIT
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
as M chat revoke alice terminal >/dev/null; no "may not use" as A term run main true
[ -z "$(ls "$T"/hub/term/*.cmd 2>/dev/null | head -3 | grep -v -E '/(9|1[0-9])\.cmd' || true)" ] || true
echo "PASS term: shared state, exit codes, one at a time, wait and stop, no identity inside"
