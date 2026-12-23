#!/usr/bin/env bash
# The live page: only this machine, only the person with the PIN writes as the user, and it follows the hub by itself.
set -euo pipefail
CT="$(cd "$(dirname "$0")/.." && pwd)/bin/cowtree"
T=$(mktemp -d); export COWTREE_HUB="$T/hub" PYTHONDONTWRITEBYTECODE=1
unset CLAUDE_CODE_SESSION_ID CODEX_THREAD_ID GEMINI_SESSION_ID COWTREE_CHAT_KEY COWTREE_SESSION
as() { local s=$1; shift; COWTREE_SESSION=$s "$CT" chat "$@"; }
trap 'as M page --stop >/dev/null 2>&1 || true; rm -rf "$T"' EXIT
fail() { echo "FAIL $*" >&2; exit 1; }
has() { grep -qF -- "$2" <<<"$1" || fail "$3: $1"; }
hasnt() { if grep -qF -- "$2" <<<"$1"; then fail "$3: $1"; fi; }
no() { local want=$1 out; shift; if out=$("$@" 2>&1); then fail "allowed: $*"; fi; has "$out" "$want" "wrong refusal for $*"; }
PORT=$(python3 -c "import socket; s=socket.socket(); s.bind(('127.0.0.1',0)); print(s.getsockname()[1])")
U="http://127.0.0.1:$PORT"; J="$T/jar"
get() { curl -sS -m 10 -b "$J" "$U$1"; }
post() { curl -sS -m 10 -b "$J" -c "$J" -H "Origin: $U" -H 'Content-Type: application/json' -d "$2" "$U$1"; }
field() { python3 -c "import json,sys; d=json.load(sys.stdin); print(eval(sys.argv[1]))" "$1"; }

as M init boss >/dev/null
as A join "$(as M invite alice | grep -oE 'cti_[0-9a-f]+')" >/dev/null; as A start >/dev/null
no "only master or lead" as A page --port "$PORT"
has "$(as M page --port "$PORT")" "$U" start
has "$(as M page)" "$U" "second start"

# the page itself: nothing of a message is in it, and it may not be framed or scripted from outside
out=$(curl -sS -m 10 -D - "$U/"); has "$out" "frame-ancestors 'none'" csp; has "$out" "script-src 'nonce-" nonce; hasnt "$out" "{{nonce}}" "nonce left"
[ "$(curl -s -m 10 -o /dev/null -w '%{http_code}' -H 'Host: evil.example' "$U/")" = 403 ] || fail "another host name is served"
[ "$(curl -s -m 10 -o /dev/null -w '%{http_code}' "$U/api/state")" = 401 ] || fail "state without a PIN"
[ "$(curl -s -m 10 -o /dev/null -w '%{http_code}' -H 'Content-Type: application/json' -d '{"pin":"4321"}' "$U/api/pin")" = 403 ] || fail "post without origin"
[ "$(curl -s -m 10 -o /dev/null -w '%{http_code}' -H 'Origin: http://evil.example' -H 'Content-Type: application/json' -d '{"pin":"4321"}' "$U/api/pin")" = 403 ] || fail "post from another site"
[ "$(curl -s -m 10 -o /dev/null -w '%{http_code}' -H "Origin: $U" -H 'Content-Type: text/plain' -d '{"pin":"4321"}' "$U/api/pin")" = 403 ] || fail "form post"
[ "$(curl -s -m 10 -o /dev/null -w '%{http_code}' -H "Origin: $U" -H 'Content-Type: application/json' -d '{"id":1,"yes":true}' "$U/api/decide")" = 401 ] || fail "decide without a PIN"

# the PIN: set once, then needed
has "$(get /api/me)" '"pin": false' "pin before"
has "$(post /api/pin '{"pin":"12"}')" "4 to 12 digits" "short pin"
has "$(post /api/pin '{"pin":"4321"}')" '"ok": true' "set pin"
has "$(get /api/me)" '"known": true' known
has "$(curl -sS -m 10 -H "Origin: $U" -H 'Content-Type: application/json' -d '{"pin":"9999"}' "$U/api/pin")" "wrong" "wrong pin"
grep -q 4321 "$T/hub/hub.db" && fail "the PIN is stored in clear"

# a question to the person, answered on the page
no "Ask a question" as A send user "hello"
no "up to 4" as A ask user "which?" --option a --option a
Q=$(as A ask user "Which colour?" --option Green --option Blue | grep -oE '#[0-9]+' | tr -d '#')
no "is for a question to the user" as A ask boss "x?" --option a
no "says the same" as A ask user "Which colour?"
s=$(get /api/state); [ "$(field "d['asks'][0]['options']" <<<"$s")" = "['Green', 'Blue']" ] || fail "options: $s"
GREEN='{"id":'$Q',"text":"Green"}'; BLUE='{"id":'$Q',"text":"Blue"}'
out=$(post /api/answer "$GREEN"); has "$out" "sent #" answer
out=$(post /api/answer "$BLUE"); has "$out" "no open question" "answered twice"
out=$(as A inbox); has "$out" "FROM THE PERSON" "from the person"; has "$out" "| Green" "the answer"; has "$out" "reply to #$Q" "reply link"
has "$(as A open)" "no open questions" "question closed"
no "the person answered on the page" as A reply "$(as A log --limit 1 | grep -oE '^#[0-9]+' | tr -d '#')" thanks

# yes and no
as A request "delete the old app" >/dev/null
has "$(post /api/decide '{"id":1,"yes":"true"}')" "not right" "yes must be true or false"
has "$(post /api/decide '{"id":1,"yes":false,"text":"keep it for now"}')" "denied" deny
out=$(as A inbox); has "$out" "Request 1 is denied" denied; has "$out" "keep it for now" "note of the person"
has "$(post /api/decide '{"id":1,"yes":true}')" "no open request" "decided twice"

# orders and messages from the page, to a first name too
no "first name is one word" as A alias "x y"; no "first name is one word" as A alias user
as A alias Mara >/dev/null; no "Mara is taken" as M alias Mara; no "first name of another agent" as M invite mara
has "$(post /api/order '{"text":"make the report","to":"mara"}')" "order 1 is saved" order
has "$(as A tasks --agent Mara)" "make the report" "order reaches the first name"
has "$(as A inbox)" "Order 1 from the user, for you" "order message"
has "$(as M send Mara "hi by first name")" "to alice" "send by first name"
has "$(post /api/say '{"text":"<script>alert(1)</script>","to":"all"}')" "to all" say
has "$(post /api/say '{"text":"","to":"all"}')" "empty" "empty text"
has "$(post /api/say '{"text":"x","to":"nobody"}')" "no agent" "unknown agent"
s=$(get /api/state); has "$s" '"alias": "Mara"' "alias in state"; has "$s" "make the report" "work in state"; hasnt "$s" key_hash "key hash leaves the hub"; hasnt "$s" ctk_ "a key leaves the hub"
has "$(get "/api/search?q=hi+first")" "hi by first name" search

# add an agent from the page
out=$(post /api/invite '{"name":"Kiro","tool":"kiro"}'); has "$out" "cowtree chat join cti_" "invite text"
as K join "$(grep -oE 'cti_[0-9a-f]+' <<<"$out" | head -1)" >/dev/null; has "$(as K whoami)" "kiro (agent)" "joined from the page"
has "$(as K start)" "YOU HAVE NO FIRST NAME YET" "asks for a first name"
has "$(post /api/invite '{"name":"boss"}')" "cannot be invited" "invite the master"

# mocks: the person looks and answers; the mock itself cannot act as the person
mkdir -p "$T/mock/css" "$T/other"; echo '<h1>Home screen</h1><link rel="stylesheet" href="css/a.css">' >"$T/mock/index.html"; echo 'h1{color:green}' >"$T/mock/css/a.css"; echo secret >"$T/other/s.txt"
no "a mock is a file" as A mock "$T/none.html" Home; no "a mock is a file" as A mock "$T/other/s.txt" Home
has "$(as A mock "$T/mock/index.html" Home screen)" "mock 1 is on the page" "mock add"
s=$(get /api/state); TOK=$(field "d['mocks'][0]['token']" <<<"$s"); [ "$(field "d['mocks'][0]['file']" <<<"$s")" = index.html ] || fail "mock in state: $s"; hasnt "$s" "$T/mock" "the full path leaves the hub"
out=$(curl -sS -m 10 -D - "$U/mock/1/$TOK/"); has "$out" "Home screen" "mock page"; has "$out" "sandbox allow-scripts" "mock is not sandboxed"
has "$(curl -sS -m 10 "$U/mock/1/$TOK/css/a.css")" "color:green" "file beside the mock"
for bad in "/mock/1/wrong/" "/mock/1/$TOK/..%2Fother%2Fs.txt" "/mock/1/$TOK/../other/s.txt" "/mock/9/$TOK/"; do [ "$(curl -s -m 10 --path-as-is -o /dev/null -w '%{http_code}' "$U$bad")" = 404 ] || fail "served: $bad"; done
[ "$(curl -s -m 10 -o /dev/null -w '%{http_code}' -H 'Origin: null' -H 'Content-Type: application/json' -d '{"id":1,"what":"approve"}' "$U/api/mock")" = 403 ] || fail "a mock can approve itself"
out=$(post /api/mock '{"id":1,"what":"changes"}'); has "$out" "write what must change" "changes without text"
out=$(post /api/mock '{"id":1,"what":"changes","text":"bigger buttons"}'); has "$out" "to alice" "ask for changes"
out=$(as A inbox); has "$out" "FROM THE PERSON" "mock answer from the person"; has "$out" 'Mock 1 "Home screen" (version 1): CHANGES ASKED. bigger buttons' "mock answer text"
has "$(as A mocks)" "mock 1 · changes · version 1" "mock list"
has "$(as A mock "$T/mock/index.html" Home screen)" "as a new version" "new version"; has "$(as A mocks)" "mock 1 · open · version 2" "open again"
out=$(post /api/mock '{"id":1,"what":"approve"}'); has "$out" "to alice" approve; has "$(as A inbox)" "(version 2): APPROVED" "approved message"

# live: a change in the hub reaches an open page without a reload
( curl -sN -m 6 -b "$J" "$U/api/live" >"$T/live" 2>/dev/null || true ) &
sleep 1; n=$(grep -c '^data:' "$T/live" || true); as A send boss "wake the page" >/dev/null; sleep 2
[ "$(grep -c '^data:' "$T/live")" -gt "$n" ] || fail "no live event: $(cat "$T/live")"
wait

# it comes back by itself, and stops when told
pkill -f "$T/hub" 2>/dev/null || true; PID=$(lsof -ti "tcp:$PORT" -sTCP:LISTEN || true); [ -z "$PID" ] || kill "$PID"
sleep 0.5; as A whoami >/dev/null; sleep 1.5
has "$(get /api/me)" '"known": true' "the page did not come back, or forgot the browser"
as M page --stop >/dev/null; sleep 0.3
if curl -s -m 2 -o /dev/null "$U/"; then fail "still running after --stop"; fi
as A whoami >/dev/null; sleep 1; if curl -s -m 2 -o /dev/null "$U/"; then fail "came back after --stop"; fi
echo "PASS web: local only, PIN, answers, yes and no, orders, first names, invites, mocks, live, restart"
