#!/usr/bin/env bash
# The Tests page: TEST.md is read, scripts run without an agent, one at a time on each line, and each run leaves a report.
set -euo pipefail
CT="$(cd "$(dirname "$0")/.." && pwd)/bin/cowtree"
T=$(mktemp -d); T=$(cd "$T" && pwd -P); export COWTREE_HUB="$T/hub" COWTREE_TEST_PAUSE=1 COWTREE_WAKE=0
unset CLAUDE_CODE_SESSION_ID CODEX_THREAD_ID GEMINI_SESSION_ID COWTREE_CHAT_KEY COWTREE_SESSION
as() { local s=$1; shift; COWTREE_SESSION=$s "$CT" chat "$@"; }
trap 'as M page --stop >/dev/null 2>&1 || true; rm -rf "$T"' EXIT
fail() { echo "FAIL $*" >&2; cat "$T/hub/web.log" >&2 2>/dev/null; exit 1; }
has() { grep -qF -- "$2" <<<"$1" || fail "$3: $1"; }
hasnt() { ! grep -qF -- "$2" <<<"$1" || fail "$3: $1"; }
no() { local want=$1 o; shift; o=$("$@" 2>&1) && fail "allowed: $*"; has "$o" "$want" "wrong refusal"; }
PORT=$(python3 -c "import socket; s=socket.socket(); s.bind(('127.0.0.1',0)); print(s.getsockname()[1])")
U="http://127.0.0.1:$PORT"; J="$T/jar"
post() { curl -sS -m 20 -b "$J" -c "$J" -H "Origin: $U" -H 'Content-Type: application/json' -d "$2" "$U$1"; }
get() { curl -sS -m 20 -b "$J" "$U$1"; }
status() { curl -s -m 20 -o /dev/null -w '%{http_code}' "$@"; }
pick() { python3 -c "import json,sys; d=json.load(sys.stdin); print(($1))"; }
wait_run() { for _ in $(seq 1 60); do [ "$(get "/api/test?id=$1" | pick "d['state'] in ('waits','runs')")" = True ] || return 0; sleep .5; done; fail "run $1 does not end"; }
run() { post /api/test "{\"what\":\"run\",\"project\":\"$1\",\"name\":\"$2\",\"parts\":$3,\"seen\":\"$(get /api/tests | pick "[t['digest'] for p in d['projects'] if p['name']=='$1' for t in p['tests'] if t['name']=='$2'][0]")\"}"; }

P="$T/projects"; mkdir -p "$P/shop/apps/site" "$P/bare/.git" "$P/other/one/site" "$P/shop/node_modules/x"
cat >"$P/shop/TEST.md" <<'M'
# Tests

## Quick
One script.

    ./quick.sh

- Report: out

## Parts
Three parts.

    ./part.sh all

- Parts: one, two, it's three
- One part: ./part.sh {part}

## Slow

```sh
sleep 60 & echo $! >slow.pid; wait
```

## Phone

    ./phone.sh

- Needs: android phone

## Cloud

    ./hold.sh cloud

- Line: AWS

## Cloud two

    ./hold.sh cloud2

- Line: aws
M
printf '## Hidden\n\n    true\n' >"$P/shop/node_modules/x/TEST.md"
printf '# Tests\n\n## Site\n\n    env > env.txt; echo 3 passed\n' | tee "$P/shop/apps/site/TEST.md" >"$P/other/one/site/TEST.md"
cat >"$P/shop/quick.sh" <<'S'
#!/bin/sh
mkdir -p out; printf 'picture' >out/failed-home.png; echo secret >out/note.txt
echo "PASS a"; echo "FAIL home: the page is empty"; echo "7 passed, 1 failed, 2 skipped"; [ -f good ]
S
cat >"$P/shop/part.sh" <<'S'
#!/bin/sh
echo "part $1"; [ "$1" != two ]
S
cat >"$P/shop/hold.sh" <<'S'
#!/bin/sh
until [ -f "go-$1" ]; do sleep .2; done; echo 1 passed
S
chmod +x "$P/shop"/*.sh

as M init boss >/dev/null; as A join --name ann >/dev/null
as M page --port "$PORT" >/dev/null
post /api/pin '{"pin":"4321"}' >/dev/null
[ "$(get /api/tests | pick "d['root']")" = "" ] || fail "no folder is chosen"
as M page --port "$PORT" --projects "$P" >/dev/null

# what is read
L=$(get /api/tests)
[ "$(pick "[p['name'] for p in d['projects']]" <<<"$L")" = "['one/site', 'shop', 'apps/site']" ] || fail "projects: $L"
[ "$(pick "d['without']" <<<"$L")" = "['bare']" ] || fail "without: $L"
[ "$(pick "[(t['name'],len(t['parts'])) for t in d['projects'][1]['tests']]" <<<"$L")" = "[('Quick', 0), ('Parts', 3), ('Slow', 0), ('Phone', 0), ('Cloud', 0), ('Cloud two', 0)]" ] || fail "tests: $L"
has "$(as A test)" "Parts · never run · parts: one, two, it's three" "list for an agent"
has "$(as A test guide)" "One part: ./scripts/phone-test.sh --only {part}" guide

# a new command: only the person starts it, and only after seeing it
no "The person runs it once on the Tests page first" as A test run shop Quick
has "$(post /api/test '{"what":"run","project":"shop","name":"Quick","parts":[],"seen":""}')" "Look at it first" "unseen command"
[ "$(status -H "Origin: $U" -H 'Content-Type: application/json' -d '{"what":"run"}' "$U/api/test")" = 401 ] || fail "run without a PIN"
[ "$(status -b "$J" -H 'Origin: http://evil.test' -H 'Content-Type: application/json' -d '{"what":"run"}' "$U/api/test")" = 403 ] || fail "run from another site"
[ "$(status "$U/api/tests")" = 401 ] || fail "list without a PIN"
has "$(run shop Quick '[]')" "run 1 starts" "first run"; wait_run 1

# the report
R=$(get "/api/test?id=1")
[ "$(pick "d['state'],[d['result'][k] for k in ('passed','failed','skipped')],[c['name'] for c in d['result']['cases']],d['failures'],d['pictures']" <<<"$R")" = "('failed', [7, 1, 2], ['home: the page is empty'], ['FAIL home: the page is empty'], ['failed-home.png'])" ] || fail "report: $R"
K=$(pick "d['token']" <<<"$R")
[ "$(get "/shot/1/$K/failed-home.png")" = picture ] || fail "picture"
[ "$(status -b "$J" "$U/shot/1/wrong/failed-home.png")" = 404 ] || fail "picture with a wrong key"
[ "$(status -b "$J" "$U/shot/1/$K/note.txt")" = 404 ] || fail "a file that is no picture"
[ "$(status -b "$J" "$U/shot/1/$K/..%2F..%2Fquick.sh")" = 404 ] || fail "a file outside the report"
has "$(as A test report 1)" "home: the page is empty" "report for an agent"
hasnt "$(as A test report 1)" "end of the log" "the short report holds no log"
has "$(as A test report 1 full)" "end of the log" "the full report"
no "no line \"Changed only\"" as A test run shop Quick changed

# now an agent may run it too, and gets a message; parts keep their own result
touch "$P/shop/good"
has "$(as A test run shop Quick)" "run 2 starts" "agent run"
has "$(as A inbox --wait 25)" "TEST RUN 2 PASSED: shop, Quick (7 passed, 1 failed, 2 skipped)" "message at the end"
run shop Parts '["one","two","it'"'"'s three"]' >/dev/null; wait_run 3
[ "$(get "/api/test?id=3" | pick "d['state'],[p['state'] for p in d['parts']]")" = "('failed', ['passed', 'failed', 'passed'])" ] || fail "parts: $(get '/api/test?id=3')"
no 'no part "four"' as A test run shop Parts --part four

# a changed command is new again
sed -i.bak 's/quick.sh/quick.sh --more/' "$P/shop/TEST.md"
no "new or changed" as A test run shop Quick

# one at a time, stop, no double
run shop Slow '[]' >/dev/null; has "$(run apps/site Site '[]')" "waits for its turn" queue
for _ in $(seq 1 20); do [ -s "$P/shop/slow.pid" ] && break; sleep .5; done
has "$(run shop Slow '[]')" "runs or waits already" "double"
[ "$(get "/api/test?id=5" | pick "d['state']")" = waits ] || fail "two at once"
no "only the person" as A test stop 4
# the page may restart; the test goes on
as M page --stop >/dev/null; kill -0 "$(cat "$P/shop/slow.pid")" || fail "the test died with the page"
COWTREE_SECRET=leak COWTREE_SESSION=M "$CT" chat page --port "$PORT" >/dev/null; sleep 2
[ "$(get "/api/test?id=4" | pick "d['state']")" = runs ] || fail "the run is lost after a restart"
has "$(post /api/test '{"what":"stop","id":4}')" "is stopped" stop
sleep 1; ! kill -0 "$(cat "$P/shop/slow.pid")" 2>/dev/null || fail "the script goes on after stop"
wait_run 5; [ "$(get "/api/test?id=5" | pick "d['result']['passed']")" = 3 ] || fail "next in line"
hasnt "$(cat "$P/shop/apps/site/env.txt")" "COWTREE_SESSION" "the script gets the name of an agent"; hasnt "$(cat "$P/shop/apps/site/env.txt")" "leak" "the script gets a secret of the caller"

# a fault or a missing file becomes work
has "$(post /api/test '{"what":"repair","id":3}')" "is in" repair; has "$(post /api/test '{"what":"ask","project":"bare"}')" "is in" "ask for TEST.md"
has "$(post /api/test '{"what":"repair","id":2}')" "no faults" "repair of a good run"
has "$(get /api/state)" "Repair the faults of test run 3" "work item"

has "$(as A test run shop Parts failed)" "run 6 starts" "only what failed"; wait_run 6
[ "$(get "/api/test?id=6" | pick "[p['name'] for p in d['parts']]")" = "['two']" ] || fail "failed only: $(get '/api/test?id=6')"

# a run from outside: it shows while it goes, and its end leaves a report
O=$(as A test outside start shop "Phone rows"); [ -n "$O" ] || fail "outside start"
as A test outside step "$O" 3 1 8 >/dev/null
[ "$(get "/api/test?id=$O" | pick "d['state'],d['result']['of']")" = "('runs', 8)" ] || fail "outside step: $(get "/api/test?id=$O")"
printf 'FAIL sign in\n7 passed, 1 failed\n' >"$T/o.log"
has "$(as A test outside end "$O" failed "$T/o.log")" "7 passed, 1 failed" "outside end"
has "$(as A test report "$O")" "sign in" "outside report"
no "not an open run" as A test outside end "$O" passed

# lines run side by side, and one line runs one at a time
state() { get "/api/test?id=$1" | pick "d['state'],d['line']"; }
until_state() { for _ in $(seq 1 40); do [ "$(state "$1")" = "$2" ] && return 0; sleep .3; done; fail "run $1 is $(state "$1"), not $2"; }
new() { grep -oE 'run [0-9]+' <<<"$1" | head -1 | cut -d' ' -f2; }
S1=$(run shop Slow '[]'); has "$S1" starts "first on this computer"; C1=$(run shop Cloud '[]'); has "$C1" starts "another line starts at once"
C2=$(run shop "Cloud two" '[]'); has "$C2" "waits for its turn on the line aws" "the second on a line"
until_state "$(new "$S1")" "('runs', 'This computer')"; until_state "$(new "$C1")" "('runs', 'AWS')"; sleep 3
until_state "$(new "$C2")" "('waits', 'aws')"
touch "$P/shop/go-cloud"; until_state "$(new "$C1")" "('passed', 'AWS')"; until_state "$(new "$C2")" "('runs', 'aws')"
until_state "$(new "$S1")" "('runs', 'This computer')"
touch "$P/shop/go-cloud2"; until_state "$(new "$C2")" "('passed', 'aws')"; post /api/test "{\"what\":\"stop\",\"id\":$(new "$S1")}" >/dev/null

# an agent that locked the thing of a line keeps the tests of others waiting
as A lock aws >/dev/null; L1=$(run shop Cloud '[]' | grep -oE '[0-9]+' | head -1); sleep 3; has "$(state "$L1")" waits "a test starts on a locked thing"
as A unlock aws >/dev/null; for i in $(seq 40); do [[ "$(state "$L1")" == *waits* ]] || break; [ "$i" -lt 40 ] || fail "the test never starts after unlock"; sleep 0.5; done; post /api/test '{"what":"stop","id":'"$L1"'}' >/dev/null
# a hub from before the lines gets the column, and its waiting run still runs
as M page --stop >/dev/null
python3 - "$T/hub/hub.db" "$P/shop" <<'Y'
import sqlite3, sys, time
db = sqlite3.connect(sys.argv[1]); db.execute("alter table test_runs drop column line")
db.execute("insert into test_runs(project,name,parts,dir,commands,report,token,who,at) values('shop','Old','[]',?,'[\"echo 2 passed\"]','','t','user',?)", (sys.argv[2], time.time())); db.commit()
Y
as M page --port "$PORT" >/dev/null
OLD=$(get /api/tests | pick "[r['id'] for r in d['runs'] if r['name']=='Old'][0]"); until_state "$OLD" "('passed', 'This computer')"
has "$(run apps/site Site '[]')" starts "a run after the change"

# examples
has "$(post /api/test '{"what":"copy","example":"web","project":"bare"}')" "TEST.md lists it" copy
[ -x "$P/bare/tests/cowtree/web/walk.mjs" ] || fail "the example is not there"
has "$(as A test example phone "$P/bare")" "TEST.md lists it" "copy by an agent"; no "is there already" as A test example phone "$P/bare"
[ "$(grep -c '^## ' "$P/bare/TEST.md")" = 2 ] || fail "TEST.md of the examples"
python3 -m py_compile "$P/bare/tests/cowtree/phone/phone_test.py"

# comments on work, and log out
has "$(post /api/comment '{"id":1,"text":"Look at the menu first"}')" "saved on the card" comment
has "$(get /api/state)" "Look at the menu first" "comment on the card"
has "$(get /api/state)" '"version"' version
post /api/out '{}' >/dev/null; [ "$(status -b "$J" "$U/api/state")" = 401 ] || fail "still in after log out"
echo "PASS tests: TEST.md, first look, runs, parts, queue, lines, stop, restart, reports, pictures, agents, examples, comments, log out"
