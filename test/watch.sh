#!/usr/bin/env bash
# The watch list: GitHub runs are watched by the page program, against a stand-in for the gh tool.
set -euo pipefail
CT="$(cd "$(dirname "$0")/.." && pwd)/bin/cowtree"
T=$(mktemp -d); export COWTREE_HUB="$T/hub" COWTREE_WATCH_PAUSE=1 COWTREE_WAKE=0
unset CLAUDE_CODE_SESSION_ID CODEX_THREAD_ID GEMINI_SESSION_ID COWTREE_CHAT_KEY COWTREE_SESSION
as() { local s=$1; shift; COWTREE_SESSION=$s "$CT" chat "$@"; }
trap 'as M page --stop >/dev/null 2>&1 || true; rm -rf "$T"' EXIT
fail() { echo "FAIL $*" >&2; cat "$T/hub/web.log" "$T/calls" >&2 2>/dev/null; exit 1; }
has() { grep -qF -- "$2" <<<"$1" || fail "$3: $1"; }
no() { local want=$1 o; shift; o=$("$@" 2>&1) && fail "allowed: $*"; has "$o" "$want" "wrong refusal"; }
PORT=$(python3 -c "import socket; s=socket.socket(); s.bind(('127.0.0.1',0)); print(s.getsockname()[1])")
U="http://127.0.0.1:$PORT"
mkdir -p "$T/bin" "$T/gh"
cat >"$T/bin/gh" <<'G'
#!/usr/bin/env python3
import os, sys
D = os.environ["HOME"]; a = sys.argv[1:]
open(D + "/calls", "a").write(" ".join(a) + "\n")
if a[1] == "list": print('[{"number":7,"title":"Seven"}]'); sys.exit()
if "--log" in a: print("x PHPUNIT COUNTS tests=10 passed=8 failed=2 errors=0 skipped=0 crashed=0\ny PHPUNIT COUNTS tests=5 passed=4 failed=0 errors=1 skipped=0 crashed=0"); sys.exit()
f = "%s/gh/%s-%s" % (D, a[0], a[2])
if os.path.exists(D + "/away") or not os.path.exists(f): sys.exit("no answer from GitHub")
print(open(f).read())
G
chmod +x "$T/bin/gh"; export HOME="$T" PATH="$T/bin:$PATH"
run() { echo "{\"status\":\"$2\",\"conclusion\":\"$3\",\"workflowName\":\"ci\",\"displayTitle\":\"Run $1\",\"headBranch\":\"T$1-fix\",\"url\":\"https://github.com/x/y/actions/runs/$1\",\"jobs\":[{\"name\":\"build\",\"conclusion\":\"success\"},{\"name\":\"unit tests\",\"conclusion\":\"$3\"}]}" >"$T/gh/run-$1"; }
pr() { echo "{\"title\":\"PR $1\",\"url\":\"https://github.com/x/y/pull/$1\",\"state\":\"$2\",\"mergeable\":\"$3\",\"statusCheckRollup\":$4}" >"$T/gh/pr-$1"; }

as M init boss >/dev/null
code() { grep -oE 'join [A-Za-z0-9_-]+' <<<"$1" | head -1 | cut -d' ' -f2; }
as A join --name ann >/dev/null; as B join --name ben >/dev/null
has "$(as A watch)" "nothing is watched" "empty list"
run 10 in_progress ""; run 11 in_progress ""; run 12 completed success
no "give a link of GitHub" as A watch hello
no "GitHub did not answer" as A watch x/y 99
no "ended already: green" as A watch x/y 12
has "$(as A watch https://github.com/x/y/actions/runs/10 --then "merge PR 3")" "The page is off" "warns when nobody looks"
as M page --port "$PORT" >/dev/null
has "$(as B watch x/y 10)" "watch 2: ci: Run 10" "a second agent"
no "you watch it already: watch 1" as A watch x/y 10
has "$(as A watch)" "watch 1 · ann · runs · x/y · ci: Run 10" list

# a message for each agent that watches, with the note of that agent; it ends the wait
(sleep 2; run 10 completed failure) & t=$(date +%s); o=$(as A inbox --wait 25); wait
[ $(( $(date +%s) - t )) -lt 20 ] || fail "the result does not end the wait"
has "$o" "WATCH 1 ENDED: FAILED (not green: unit tests)" "failed run"; has "$o" "Run ended: failed" "the line for everyone"; has "$o" "Your note: merge PR 3" note
o=$(as B inbox --wait 10); has "$o" "WATCH 2 ENDED: FAILED" "the other agent"; grep -q "Your note" <<<"$o" && fail "a note of another agent"
[ "$(as A inbox)" = "no new messages" ] || fail "told twice"

# GitHub is away for a moment: nothing is said, the watch goes on
has "$(as A watch x/y 11)" "watch 3" "third"; touch "$T/away"; sleep 3
[ "$(as A inbox)" = "no new messages" ] || fail "a lost network counts as a result"
run 11 completed success; rm "$T/away"; has "$(as A inbox --wait 15)" "WATCH 3 ENDED: GREEN" "green run"

# pull requests: all checks, a conflict, no checks yet
wait_check='[{"status":"IN_PROGRESS","name":"test"}]'
pr 3 OPEN MERGEABLE "$wait_check"; pr 4 OPEN MERGEABLE "[]"; pr 5 OPEN MERGEABLE "$wait_check"
as A watch https://github.com/x/y/pull/3 >/dev/null; as A watch x/y#4 >/dev/null; as A watch x/y#5 >/dev/null
sleep 2; [ "$(as A inbox)" = "no new messages" ] || fail "a pull request without checks counts as green"
pr 3 OPEN MERGEABLE '[{"status":"COMPLETED","conclusion":"SUCCESS","name":"test"}]'; has "$(as A inbox --wait 15)" "WATCH 4 ENDED: GREEN" "green pull request"
pr 5 OPEN CONFLICTING "$wait_check"; has "$(as A inbox --wait 15)" "WATCH 6 ENDED: FAILED (conflict with the main branch)" conflict
no "is not yours" as B watch off 5
has "$(as A watch off 5)" "watch 5 is off" off; no "has ended" as A watch off 5
has "$(as A watch done)" "watch 5" done; grep -q "watch 5 " <<<"$(as A watch)" && fail "an ended watch stays on the list"
sql() { sqlite3 "$T/hub/hub.db" "$1"; }
[ "$(sql "select label||'|'||flow||'|'||tally from watches where id=1")" = "#7 Seven|tests|2 failed, 1 errors of 15" ] || fail "row: $(sql "select label,flow,tally from watches where id=1")"
run 20 in_progress ""; has "$(as A watch x/y 20 --task 3)" "watch" card; [ "$(sql "select task from watches order by id desc limit 1")" = 3 ] || fail "the card of a watch"
n=$(grep -c "pr view 4" "$T/calls"); sleep 3; [ "$(grep -c "pr view 4" "$T/calls")" = "$n" ] || fail "asks GitHub about a watch that is off"
echo "PASS watch: links, one message per agent with its note, ends the wait, network away, pull requests, conflict, off"
