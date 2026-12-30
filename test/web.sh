#!/usr/bin/env bash
# The live page: only this machine, only the person with the PIN writes as the user, and it follows the hub by itself.
set -euo pipefail
CT="$(cd "$(dirname "$0")/.." && pwd)/bin/cowtree"
T=$(mktemp -d); export COWTREE_HUB="$T/hub" PYTHONDONTWRITEBYTECODE=1
export COWTREE_WAKE=0
# a stand-in for the installed design editor
export COWTREE_DESIGN="$T/design"; mkdir -p "$T/design/editor"; echo "editor page" >"$T/design/editor/index.html"; echo wasm >"$T/design/editor/a.wasm"; echo secret >"$T/design/secret.txt"
unset CLAUDE_CODE_SESSION_ID CODEX_THREAD_ID GEMINI_SESSION_ID COWTREE_CHAT_KEY COWTREE_SESSION
as() { local s=$1; shift; COWTREE_SESSION=$s "$CT" chat "$@"; }
trap 'as M page --stop >/dev/null 2>&1 || true; rm -rf "$T"' EXIT
fail() { echo "FAIL $*" >&2; cat "$T/hub/web.log" >&2 2>/dev/null; exit 1; }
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
out=$(curl -sS -m 10 -D - "$U/"); has "$out" "frame-ancestors 'none'" csp; grep -qE "script-src ('nonce-|'self')" <<<"$out" || fail "scripts: $out"; hasnt "$out" "unsafe-inline" "inline scripts"; hasnt "$out" "{{nonce}}" "nonce left"
[ "$(curl -s -m 10 -o /dev/null -w '%{http_code}' -H 'Host: evil.example' "$U/")" = 403 ] || fail "another host name is served"
[ "$(curl -s -m 10 -o /dev/null -w '%{http_code}' "$U/api/state")" = 401 ] || fail "state without a PIN"
[ "$(curl -s -m 10 -o /dev/null -w '%{http_code}' -H 'Content-Type: application/json' -d '{"pin":"4321"}' "$U/api/pin")" = 403 ] || fail "post without origin"
[ "$(curl -s -m 10 -o /dev/null -w '%{http_code}' -H 'Origin: http://evil.example' -H 'Content-Type: application/json' -d '{"pin":"4321"}' "$U/api/pin")" = 403 ] || fail "post from another site"
[ "$(curl -s -m 10 -o /dev/null -w '%{http_code}' -H "Origin: $U" -H 'Content-Type: text/plain' -d '{"pin":"4321"}' "$U/api/pin")" = 403 ] || fail "form post"
[ "$(curl -s -m 10 -o /dev/null -w '%{http_code}' -H "Origin: $U" -H 'Content-Type: application/json' -d '{"id":1,"yes":true}' "$U/api/decide")" = 401 ] || fail "decide without a PIN"

# the script of the page is code that runs
if command -v node >/dev/null; then
  python3 -c "import re,sys; print(max(re.findall(r'<script[^>]*>(.*?)</script>', open(sys.argv[1]).read(), re.S), key=len))" "$(dirname "$CT")/../lib/web.html" >"$T/page.js"
  node --check "$T/page.js" || fail "the script of the page does not parse"
fi

# a mock fills the note box only from the big frame, and both pages send nothing by themselves
for f in lib/web.html ui/src/pages/later/mocks-page.tsx; do
  l=$(sed -n '/cowtreeMockNote/,/focus()/p' "$(dirname "$CT")/../$f")
  has "$l" "e.source !==" "$f takes a note from any window"; has "$l" "slice(0, 20000)" "$f has no limit"
  hasnt "$l" "/api/" "$f: a mock sends an answer"; hasnt "$l" 'act(' "$f: a mock sends an answer"
done

# the PIN: set once, then needed
has "$(get /api/me)" '"pin": false' "pin before"
has "$(post /api/pin '{"pin":"12"}')" "4 to 12 digits" "short pin"
has "$(post /api/pin '{"pin":"4321"}')" '"ok": true' "set pin"
has "$(get /api/me)" '"known": true' known
has "$(curl -sS -m 10 -H "Origin: $U" -H 'Content-Type: application/json' -d '{"pin":"9999"}' "$U/api/pin")" "wrong" "wrong pin"
grep -q 4321 "$T/hub/hub.db" && fail "the PIN is stored in clear"

# a question to the person, answered on the page
no "out of the blue" as A send user hello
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
# an agent answers the person: only as a reply, 3 times at most, and what goes to all is answered by the master
W=$(as A log --limit 1 | grep -oE '^#[0-9]+' | tr -d '#'); no "out of the blue" as A send user "I work well"
has "$(as A log --limit 1)" "answer with: reply $W" "how to answer the person"
as A reply "$W" "Green it is, look at the login page" >/dev/null; no "says the same" as A reply "$W" "Green it is, look at the login page"
has "$(get /api/state)" "Green it is" "answer on the page"; as A reply "$W" "It is live now" >/dev/null; as A reply "$W" "Tested on a phone" >/dev/null; no "3 times" as A reply "$W" "One more thing"
no "not to your own" as A reply "$(as A log --agent user --limit 1 | grep -oE '^#[0-9]+' | tr -d '#')" "to myself"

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
has "$(post /api/say '{"text":"<script>alert(1)</script>","to":"all"}')" "Sent to everyone. boss answers." say
has "$(post /api/say '{"text":"","to":"all"}')" "empty" "empty text"
has "$(post /api/say '{"text":"x","to":"nobody"}')" "no agent" "unknown agent"
s=$(get /api/state); has "$s" '"alias": "Mara"' "alias in state"; has "$s" "make the report" "work in state"; hasnt "$s" key_hash "key hash leaves the hub"; hasnt "$s" ctk_ "a key leaves the hub"
as M projects shop garden >/dev/null; hasnt "$(get /api/state)" '"project_by"' "a project nobody chose"
has "$(post /api/project '{"name":"alice","project":"shop"}')" "alice belongs to #shop" "the person links a chat"; has "$(get /api/state)" '"project_by": "chosen"' "project in state"
has "$(post /api/project '{"name":"alice","project":"nope"}')" "no channel" "unknown project"; post /api/project '{"name":"alice","project":""}' >/dev/null; hasnt "$(get /api/state)" '"project_by"' "the choice is taken back"
# a reply to one message carries its number to the agent
N=$(as A send boss "which one do you mean" | grep -oE '#[0-9]+' | tr -d '#')
has "$(post /api/say '{"to":"alice","text":"the blue one","reply":'$N'}')" "sent #" "the person replies to a message"; has "$(as A inbox)" "reply to #$N" "the agent sees which message"
has "$(post /api/say '{"to":"alice","text":"x","reply":999999}')" "no message #999999" "a reply to nothing"
# every message carries its project: from a linked seat, to it, in a channel; an old one gets it when the seat is linked
tags() { get /api/state | field "[m['project'] for m in d['messages'] if 'tag $1' in m['text']]"; }
as A send boss "tag one" >/dev/null; [ "$(tags one)" = "['']" ] || fail "a tag from nowhere: $(tags one)"
post /api/project '{"name":"alice","project":"garden"}' >/dev/null; [ "$(tags one)" = "['garden']" ] || fail "an old message has no project: $(tags one)"
as A send boss "tag two" >/dev/null; as M send alice "tag three" >/dev/null; as M send '#shop' "tag four" >/dev/null
[ "$(tags two)$(tags three)$(tags four)" = "['garden']['garden']['shop']" ] || fail "tags: $(tags two)$(tags three)$(tags four)"
post /api/project '{"name":"alice","project":""}' >/dev/null
as M projects shop >/dev/null
has "$(get "/api/search?q=hi+first")" "hi by first name" search

# add an agent from the page
out=$(post /api/invite '{"name":"Kiro","tool":"kiro"}'); has "$out" "cowtree chat join cti_" "invite text"
as K join "$(grep -oE 'cti_[0-9a-f]+' <<<"$out" | head -1)" >/dev/null; has "$(as K whoami)" "kiro (agent)" "joined from the page"
has "$(as K start)" "YOU HAVE NO FIRST NAME YET" "asks for a first name"
no "cannot be invited" as M invite boss
out=$(post /api/invite '{"name":"boss"}'); has "$out" "cowtree chat join cti_" "the person gives the master a new session"
has "$(as K start)" "YOU HAVE NO WORK" "a new agent is told to get work"; has "$(as M start)" "FREE AGENTS" "the master sees agents without work"

# mocks: the person looks and answers; the mock itself cannot act as the person
mkdir -p "$T/mock/css" "$T/other"; echo '<h1>Home screen</h1><link rel="stylesheet" href="css/a.css">' >"$T/mock/index.html"; echo 'h1{color:green}' >"$T/mock/css/a.css"; echo secret >"$T/other/s.txt"
no "a mock is a file" as A mock "$T/none.html" Home; no "a mock is a file" as A mock "$T/other/s.txt" Home
has "$(as A mock "$T/mock/index.html" Home screen)" "mock 1 is on the page" "mock add"
s=$(get /api/state); TOK=$(field "d['mocks'][0]['token']" <<<"$s"); [ "$(field "d['mocks'][0]['file']" <<<"$s")" = index.html ] || fail "mock in state: $s"; hasnt "$s" "$T/mock" "the full path leaves the hub"
out=$(curl -sS -m 10 -D - "$U/mock/1/$TOK/"); has "$out" "Home screen" "mock page"; has "$out" "sandbox allow-scripts" "mock is not sandboxed"; hasnt "$out" "frame-ancestors" "a mock cannot show its own screens in frames"
has "$(curl -sS -m 10 "$U/mock/1/$TOK/css/a.css")" "color:green" "file beside the mock"
# a mock that shows itself in many frames is sent once: the browser asks again and gets 304
TAG=$(curl -sS -m 10 -D - -o /dev/null "$U/mock/1/$TOK/" | tr -d '\r' | sed -n 's/^ETag: //p'); [ -n "$TAG" ] || fail "a mock has no ETag"
out=$(curl -sS -m 10 -D - -o /dev/null -H "If-None-Match: $TAG" "$U/mock/1/$TOK/"); has "$out" "304 Not Modified" "mock asked again"; has "$out" "sandbox allow-scripts" "304 keeps the sandbox"
# the file of a mock is gone: the frame says so, and the page knows it
mkdir -p "$T/gone"; echo '<h1>Old</h1>' >"$T/gone/index.html"; as A mock "$T/gone/index.html" Old screen >/dev/null; rm "$T/gone/index.html"
s=$(get /api/state); TOK2=$(field "[m['token'] for m in d['mocks'] if m['title']=='Old screen'][0]" <<<"$s"); [ "$(field "[m.get('gone') for m in d['mocks'] if m['title']=='Old screen'][0]" <<<"$s")" = True ] || fail "gone in state: $s"
out=$(curl -sS -m 10 -D - "$U/mock/2/$TOK2/"); has "$out" "404 Not Found" "gone mock"; has "$out" "The file of this mock is gone" "gone text"; has "$out" "sandbox allow-scripts" "gone page is sandboxed"
has "$(post /api/mock '{"id":2,"what":"approve"}')" "cannot be approved" "approve what is gone"
has "$(post /api/mock '{"id":2,"what":"disapprove","text":"file gone"}')" "to alice" "dismiss"; has "$(as A inbox)" "mock 2 v1 disapproved: file gone" "dismiss message"
# design: the editor has its own port; it reads and writes only the file of its ticket
echo old >"$T/mock/a.fig"; FIG=$(python3 -c 'import os,sys;print(os.path.realpath(sys.argv[1]))' "$T/mock/a.fig")
has "$(get /api/design)" "$FIG" "design list"
out=$(post /api/design/open "{\"path\":\"$T/other/s.txt\"}"); has "$out" "not found" "a file that is no design"
ED=$(field "d['url']" <<<"$(post /api/design/open "{\"path\":\"$FIG\"}")"); E=${ED%%/\?*}; TICKET=${ED##*=}
[ "$E" != "$U" ] || fail "the editor shares the origin of the page"
has "$(curl -sS -m 10 "$E/")" "editor page" "editor index"
has "$(curl -sS -m 10 -D - -o /dev/null "$E/a.wasm" | tr -d '\r')" "Content-Type: application/wasm" "wasm type"
for bad in "/../secret.txt" "/..%2Fsecret.txt" "/api/state" "/file/wrong"; do [ "$(curl -s -m 10 --path-as-is -o /dev/null -w '%{http_code}' "$E$bad")" = 404 ] || fail "editor served: $bad"; done
V=$(curl -sS -m 10 -D - -o /dev/null "$E/file/$TICKET" | tr -d '\r' | sed -n 's/^X-Cowtree-Version: //p')
write() { curl -sS -m 10 -H "Origin: $1" -H "X-Cowtree-Opened: $2" --data-binary "$3" "$E/file/$TICKET"; }
has "$(write "$U" "$V" new)" "wrong origin" "a write from another origin"
has "$(write "$E" "$V" new)" '"ok": true' "save"
has "$(write "$E" "$V" late)" "changed on disk" "second writer"
[ "$(cat "$FIG")" = new ] || fail "design file: $(cat "$FIG")"
[ "$(curl -s -m 10 -o /dev/null -w '%{http_code}' -b "$J" -H "Origin: $E" -H 'Content-Type: application/json' -d '{"id":1,"what":"approve"}' "$U/api/mock")" = 403 ] || fail "the editor can approve a mock"

# a command reaches the open editor, and a comment reaches the hub from the system
has "$(curl -sS -m 10 "$E/live/$TICKET")" '"jobs": []' "live poll"
comment() { curl -sS -m 10 -H "Origin: $1" --data-binary '{"text":"bigger please","page":"P","node":"1:2","layer":"Pay","thread":"t-1","screen":"pay"}' "$E/comment/$TICKET"; }
has "$(comment "$U")" "wrong origin" "a comment from another origin"
has "$(comment "$E")" '"ok": true' "comment"
[ "$(python3 -c 'import sqlite3,sys;print(sqlite3.connect(sys.argv[1]).execute("select count(*) from messages where sender=? and text like ?",("system","%bigger please%")).fetchone()[0])' "$COWTREE_HUB"/*.db)" = 1 ] || fail "the comment is no message from the system"
out=$(get /api/state); has "$out" '"thread": "t-1"' "the comment has its place"; has "$out" '"layer": "Pay"' "the comment names its screen"
has "$(as A inbox)" "t-1 \"what changed\" --done" "the agent is told how to answer"

# Submit above the editor: the marks and comments of the open file go to the agent once
submit() { # <what the editor answers> <send|approve>
  python3 - "$E" "$TICKET" "$1" <<'P' &
import json, sys, urllib.request as u
e, t, said = sys.argv[1:]
for _ in range(20):
    jobs = json.load(u.urlopen(f"{e}/live/{t}", timeout=10))["jobs"]
    for j in jobs:
        u.urlopen(u.Request(f"{e}/live/{t}", json.dumps({"id": j["id"], "ok": True, "result": said}).encode(), {"Origin": e}), timeout=10)
    if jobs: break
P
  sleep 0.5; post /api/design/submit "{\"id\":1,\"path\":\"$FIG\",\"what\":\"$2\"}"; wait $!
}
SAID='[{"sid":"pay","screen":"P: Pay","status":"change","note":"bigger please"},{"sid":"home","screen":"P: Home","status":"ok","note":""}]'
has "$(submit "$SAID" send)" "to alice" "submit"; out=$(as A inbox); has "$out" "- P: Pay: bigger please" "submitted note"; has "$out" "- P: Home: OK" "submitted mark"
has "$(submit "$SAID" send)" "Already sent" "submit again"
has "$(submit "${SAID/bigger please/smaller}" send)" "to alice" "submit a changed note"; out=$(as A inbox); has "$out" "- P: Pay: smaller" "changed note"; grep -qF "P: Home" <<<"$out" && fail "a sent mark is sent again"
has "$(submit "${SAID/bigger please/}" send)" "write what must change on P: Pay" "a change with no words"
has "$(submit '[]' send)" "Nothing to send yet" "nothing marked"
has "$(post /api/design/submit "{\"id\":2,\"path\":\"$FIG\",\"what\":\"send\"}")" "not a design file of this mock" "the design of another mock"

for bad in "/mock/1/wrong/" "/mock/1/$TOK/..%2Fother%2Fs.txt" "/mock/1/$TOK/../other/s.txt" "/mock/9/$TOK/"; do [ "$(curl -s -m 10 --path-as-is -o /dev/null -w '%{http_code}' "$U$bad")" = 404 ] || fail "served: $bad"; done
[ "$(curl -s -m 10 -o /dev/null -w '%{http_code}' -H 'Origin: null' -H 'Content-Type: application/json' -d '{"id":1,"what":"approve"}' "$U/api/mock")" = 403 ] || fail "a mock can approve itself"
out=$(post /api/mock '{"id":1,"what":"changes"}'); has "$out" "write what must change" "changes without text"
out=$(post /api/mock '{"id":1,"what":"changes","text":"bigger buttons"}'); has "$out" "to alice" "ask for changes"
out=$(as A inbox); has "$out" "FROM THE PERSON" "mock answer from the person"; has "$out" 'Mock 1 "Home screen" (version 1): CHANGES ASKED. bigger buttons' "mock answer text"
has "$(as A mocks)" "mock 1 · changes · version 1" "mock list"
has "$(as A mock "$T/mock/index.html" Home screen)" "as a new version" "new version"; has "$(as A mocks)" "mock 1 · open · version 2" "open again"
out=$(post /api/mock '{"id":1,"what":"approve"}'); has "$out" "to alice" approve; has "$(as A inbox)" "(version 2): APPROVED" "approved message"
# disapprove: only the person on the page, with or without a note; each version keeps its own answer
as A mock "$T/mock/index.html" Home screen >/dev/null
out=$(post /api/mock '{"id":1,"what":"disapprove","text":"the title is too small"}'); has "$out" "to alice" disapprove
out=$(as A inbox); has "$out" "FROM THE PERSON" "disapprove comes from the person"; has "$out" "mock 1 v3 disapproved: the title is too small" "disapprove message"
has "$(as A mocks)" "mock 1 · disapproved · version 3" "disapproved in the list"
out=$(as A mock status 1); has "$out" "mock 1 · version 3 · disapproved" "status"; has "$out" "note: the title is too small" "status note"; has "$out" "version 2 · approved" "older version keeps its state"; has "$out" "version 1 · changes · bigger buttons" "older version keeps its note"
s=$(get /api/state); [ "$(field "[(m['status'], m['note'], [(p['version'], p['status']) for p in m['past']]) for m in d['mocks'] if m['id']==1][0]" <<<"$s")" = "('disapproved', 'the title is too small', [(2, 'approved'), (1, 'changes')])" ] || fail "disapproved in state: $s"
as A mock "$T/mock/index.html" Home screen >/dev/null; out=$(as A mock status 1); has "$out" "mock 1 · version 4 · waiting" "a new version waits again"; has "$out" "note: none" "no note yet"; has "$out" "version 3 · disapproved · the title is too small" "the old version keeps disapproved"
out=$(post /api/mock '{"id":1,"what":"disapprove"}'); has "$out" "to alice" "disapprove without a note"; has "$(as A inbox)" "mock 1 v4 disapproved" "message without a note"
no "no mock 9" as A mock status 9; no "by its number" as A mock status x
# told in a chat: the mock stops waiting for the person until its next version; an answered mock stays as it is
mkdir -p "$T/told"; echo '<h1>Told</h1>' >"$T/told/index.html"; N=$(as A mock "$T/told/index.html" Told screen | grep -oE '[0-9]+' | head -1)
no "does not wait for the person: disapproved" as A mock changing 1 bigger; no "the text is empty" as A mock changing "$N"; no "no mock 99" as A mock changing 99 bigger; no "by its number" as A mock changing x bigger
has "$(as A mock changing "$N" "bigger buttons")" 'shows "Being changed"' changing
[ "$(field "[(m['status'], m['note']) for m in d['mocks'] if m['id']==$N][0]" <<<"$(get /api/state)")" = "('changing', 'bigger buttons')" ] || fail "changing in the state"
as A mock "$T/told/index.html" Told screen >/dev/null; has "$(as A mocks)" "mock $N · open · version 2" "open after the change"; has "$(as A mock status "$N")" "version 1 · changing · bigger buttons" "what changed stays"
# no agent sets either state: not by the CLI, not by MCP, not by HTTP with its key
as A mock "$T/mock/index.html" Home screen >/dev/null
KEYA=$(cat "$T/hub/keys/$(python3 -c "import hashlib; print(hashlib.sha256(b'COWTREE_SESSION:A').hexdigest()[:32])")")
for w in approve disapprove; do
  no "a mock is a file" as A mock $w 1
  [ "$(curl -s -m 10 -o /dev/null -w '%{http_code}' -H "Origin: $U" -H 'Content-Type: application/json' -H "Authorization: Bearer $KEYA" -d '{"id":1,"what":"'$w'"}' "$U/api/mock")" = 401 ] || fail "an agent can $w by HTTP"
  out=$(printf '%s\n' '{"jsonrpc":"2.0","id":1,"method":"initialize","params":{}}' '{"jsonrpc":"2.0","id":2,"method":"tools/call","params":{"name":"cowtree_chat","arguments":{"args":["mock","'$w'","1"]}}}' | COWTREE_SESSION=A "$CT" mcp 2>&1 || true); has "$out" "a mock is a file" "MCP $w is refused"
  has "$(curl -sS -m 20 -H "Authorization: Bearer $KEYA" -H 'Content-Type: application/json' -d '{"args":["mock","'$w'","1"]}' "$U/api/agent")" '"ok": false' "an agent can $w with its key"
done
has "$(as A mock status 1)" "mock 1 · version 5 · waiting" "no agent changed the state"
out=$(post /api/mock '{"id":1,"what":"approve"}'); has "$out" "to alice" "approve again"; as A inbox >/dev/null

# an agent talks with its key over HTTP, and hears of new messages on a stream
KEY=$(cat "$T/hub/keys/$(python3 -c "import hashlib; print(hashlib.sha256(b'COWTREE_SESSION:A').hexdigest()[:32])")")
api() { curl -sS -m 20 -H "Authorization: Bearer $1" -H 'Content-Type: application/json' -d "$2" "$U/api/agent"; }
out=$(api "$KEY" '{"args":["whoami"]}'); has "$out" "alice" "whoami by key"
out=$(api "$KEY" '{"args":["send","boss","sent with curl"]}'); has "$out" "sent #" "send by key"
has "$(as M inbox)" "sent with curl" "the curl message arrived"
out=$(api ctk_wrong '{"args":["whoami"]}'); has "$out" "send your chat key" "wrong key"
out=$(api "$KEY" '{"args":["approve","1"]}'); has "$out" '"ok": false' "an agent approves by HTTP"
out=$(api "$KEY" '{"args":["page","--stop"]}'); has "$out" "not right" "page by HTTP"
( curl -sN -m 5 -H "Authorization: Bearer $KEY" "$U/api/agent/live" >"$T/alive" 2>/dev/null || true ) &
sleep 1; as M send alice "hear this" >/dev/null; sleep 2; has "$(cat "$T/alive")" '"unread": 1' "agent stream"; wait
has "$(api "$KEY" '{"args":["join","--name","from-far"]}')" 'the request is not right' "no joining through the page"; hasnt "$(get /api/state)" from-far "and nobody joined"
[ "$(curl -s -m 5 -o /dev/null -w '%{http_code}' "$U/api/agent/live")" = 401 ] || fail "stream without a key"

# an agent that can only read and write files
no "only master" as A filebox filer "$T/box"
has "$(as M filebox filer "$T/box")" "talks by files" filebox
as M send filer "welcome, filer" >/dev/null
printf '@boss The page is ready.\nProof: shot.png\n@Mara second message\n@nobody lost\n@user Which font?\n' >>"$T/box/out.md"; sleep 5
out=$(cat "$T/box/in.md"); has "$out" "welcome, filer" "file inbox"; has "$out" "sent #" "file receipt"; has "$out" "NOT SENT to nobody" "file error"
out=$(as M inbox); has "$out" "filer (agent)" "file sender"; has "$out" "Proof: shot.png" "file message of two lines"
has "$(as A inbox)" "second message" "file message to a first name"
has "$(get /api/state)" "Which font?" "file question to the person"
n=$(wc -c <"$T/box/in.md"); sleep 3; [ "$(wc -c <"$T/box/in.md")" = "$n" ] || fail "the file inbox repeats itself"
# it answers the person with @user #<id>
post /api/say '{"text":"does it work?","to":"filer"}' >/dev/null; sleep 4; F=$(grep -oE '^#[0-9]+ user' "$T/box/in.md" | tail -1 | grep -oE '[0-9]+')
printf '@user #%s It works, by file\n@user #99999 to nobody\n' "$F" >>"$T/box/out.md"; sleep 5
S=$(get /api/state); has "$S" '"It works, by file"' "file answer to the person"; has "$(cat "$T/box/in.md")" "NOT SENT to user: no message #99999" "wrong number in a file"

# the stand-in: a lead leads while the master is away, with few rights
seen() { python3 -c "import sqlite3,sys,time; d=sqlite3.connect(sys.argv[1]); d.execute('update agents set seen=? where name=?',(time.time()-float(sys.argv[3]),sys.argv[2])); d.commit()" "$T/hub/hub.db" "$1" "$2"; }
as L join "$(as M invite lena | grep -oE 'cti_[0-9a-f]+')" >/dev/null; as M role lena lead >/dev/null; as L start >/dev/null
has "$(as M deputies lena)" "order of the stand-ins: lena" deputies; no "is not a lead" as M deputies alice
seen boss 3000
has "$(as L start)" "YOU STAND IN FOR THE MASTER" "stand-in start"
has "$(as L send all "I lead for now")" "to all" "stand-in writes to all"
has "$(as L events)" "stands in for the master" "stand-in event"
no "only master" as L invite zed; no "only master" as L role alice lead; no "only master" as L grant alice terminal
has "$(as A start)" "THE MASTER IS AWAY: lena stands in" "others are told"
has "$(as A send boss "are you there")" "lena stands in" "hint on a message to the master"
no "only master, or its stand-in" as A events
has "$(as M inbox)" "I stood in for you" "the master is told"

# the one stop switch of the person, and the stand-in the person picks
has "$(post /api/stop '{"on":true}')" "told to stop" stop; has "$(as L start)" "STOPPED BY THE PERSON" "stop at start"
has "$(post /api/stop '{"on":false}')" "go on" start-again; hasnt "$(as L start)" "STOPPED BY THE PERSON" "no stop after start"
has "$(post /api/standin '{"name":"lena"}')" "is the stand-in" standin

# the person deletes an old agent; its open work is free, and the master stays
as Z join "$(as M invite zoe | grep -oE 'cti_[0-9a-f]+')" >/dev/null; as M task zoe "old work" >/dev/null
has "$(post /api/remove '{"name":"boss"}')" "cannot be removed" "delete the master"
hasnt "$(get /api/state)" self_join_off "agents join by themselves"; has "$(post /api/selfjoin '{"on":false}')" "needs a code" "off"; has "$(get /api/state)" '"self_join_off": true' "it shows"; no "need a code" as Q9 join --name newone; has "$(post /api/selfjoin '{"on":true}')" "by themselves" "on"; has "$(as Q9 join --name newone)" "joined as newone" "on again"; has "$(get /api/state)" '"own": "1"' "shown on the page"; has "$(post /api/confirm '{"name":"newone"}')" "is confirmed" "confirm"; hasnt "$(get /api/state)" '"own": "1"' "confirmed"
has "$(post /api/remove '{"name":"zoe"}')" "removed zoe" "delete an agent"; has "$(post /api/idle '{"hours":72}')" "after 72 silent hours" "time of a silent agent"; has "$(get /api/state)" '"idle": 72' "it shows"; has "$(post /api/idle '{"hours":-1}')" "1 to 720" "wrong time"; no "was removed" as Z whoami
s=$(get /api/state); [ "$(field "[t['agent'] for t in d['work'] if t['text']=='old work'], 'zoe' in [a['name'] for a in d['agents']]" <<<"$s")" = "([''], False)" ] || fail "delete: $s"

# health check: the person writes to all and sees who answered since
out=$(post /api/health '{}'); has "$out" "to all" "health check"; sleep 0.2; as A whoami >/dev/null
s=$(get /api/state); [ "$(field "[a['name'] for a in d['agents'] if a['seen'] and a['seen']>=d['health']]" <<<"$s")" = "['alice']" ] || fail "health: $s"
has "$(as A inbox)" "HEALTH CHECK by the person" "health message"

# live: a change in the hub reaches an open page without a reload
( curl -sN -m 6 -b "$J" "$U/api/live" >"$T/live" 2>/dev/null || true ) &
sleep 1; n=$(grep -c '^data:' "$T/live" || true); as A send boss "wake the page" >/dev/null; sleep 2
[ "$(grep -c '^data:' "$T/live")" -gt "$n" ] || fail "no live event: $(cat "$T/live")"
wait

# it comes back by itself, and stops when told
pkill -f "$T/hub" 2>/dev/null || true; PID=$(lsof -ti "tcp:$PORT" -sTCP:LISTEN || true); [ -z "$PID" ] || kill "$PID"
sleep 0.5; as A whoami >/dev/null; for _ in 1 2 3 4 5 6 7 8; do sleep 0.5; curl -s -m 2 -o /dev/null "$U/" && break; done
has "$(get /api/me)" '"known": true' "the page did not come back, or forgot the browser"
# an agent that hit its limit: its open work needs an owner, on the page
as M task alice "work that waits for an owner" >/dev/null; as A limit "until noon" >/dev/null
s=$(get /api/state); [ "$(field "any(o['agent']=='alice' and o['why']=='limit' and o['until']=='until noon' for o in d['ownerless'])" <<<"$s")" = True ] || fail "needs an owner: $s"
as A limit off >/dev/null; s=$(get /api/state); [ "$(field "any(o['why']=='limit' for o in d.get('ownerless', []))" <<<"$s")" = False ] || fail "limit off: $s"
# Everyone: the master answers; when no leader is awake, one agent may
last() { sqlite3 "$T/hub/hub.db" "select max(id) from messages where sender='user' and recipient='all'"; }
post /api/say '{"text":"who is here","to":"all"}' >/dev/null; as K whoami >/dev/null
no "the master answers" as K reply "$(last)" "me"
sqlite3 "$T/hub/hub.db" "update agents set seen=seen-5000"
has "$(post /api/say '{"text":"anybody","to":"all"}')" "No agent is awake now" "nobody awake"
as K reply "$(last)" "kiro is here" >/dev/null; as A reply "$(last)" "alice too" >/dev/null; no "you answered" as K reply "$(last)" "kiro again"
no "says the same" as Q9 reply "$(last)" "kiro is here"
sqlite3 "$T/hub/hub.db" "insert into messages(sender,recipient,text,reply_to,at) select 'x','user','third',$(last),1"
no "3 agents answered" as Q9 reply "$(last)" "me too"
has "$(post /api/say '{"text":"still there","to":"all"}')" "agents are awake and may answer" "how many are awake"
# the person gives the master role on the page; an agent key cannot, and there is always exactly one master
masters() { python3 -c "import sqlite3,sys; print(*[r[0] for r in sqlite3.connect(sys.argv[1]).execute(\"select name from agents where role='master'\")])" "$T/hub/hub.db"; }
[ "$(masters)" = boss ] || fail "master before: $(masters)"
[ "$(curl -s -m 10 -o /dev/null -w '%{http_code}' -H "Origin: $U" -H 'Content-Type: application/json' -H "Authorization: Bearer whatever" -d '{"name":"alice","role":"master"}' "$U/api/role")" = 403 ] || fail "an agent key gives a role"
[ "$(curl -s -m 10 -o /dev/null -w '%{http_code}' -H "Origin: $U" -H 'Content-Type: application/json' -d '{"name":"alice","role":"master"}' "$U/api/role")" = 401 ] || fail "a role without a PIN"
[ "$(masters)" = boss ] || fail "master moved: $(masters)"
has "$(post /api/role '{"name":"alice","role":"master"}')" "alice is the master now, set by the person" "make master"
[ "$(masters)" = alice ] || fail "one master: $(masters)"
has "$(as M whoami)" "boss (agent)" "the old master works on as an agent"
has "$(as A inbox)" "alice is the master now, set by the person" "all are told"
has "$(post /api/role '{"name":"alice","role":"agent"}')" "give the master role to another" "never no master"
has "$(post /api/role '{"name":"boss","role":"king"}')" "master, lead or agent" "unknown role"
has "$(post /api/role '{"name":"nobody","role":"lead"}')" "no active agent nobody" "unknown agent"
has "$(post /api/role '{"name":"boss","role":"lead"}')" "boss is lead now" "make lead"
has "$(post /api/role '{"name":"boss","role":"master"}')" "boss is the master now" "and back"
# pictures and files in chat
printf '\x89PNG\r\n\x1a\nfake' >"$T/p.png"; printf '<script>1</script>' >"$T/x.html"
up() { curl -sS -m 10 -b "$J" -H "Origin: $U" -H 'Content-Type: application/octet-stream' --data-binary "@$1" "$U/api/file?name=$2"; }
pic=$(up "$T/p.png" p.png | grep -oE '[0-9a-f]{32}\.png') || fail "no picture kept"
page=$(up "$T/x.html" x.html | grep -oE '[0-9a-f]{32}\.[a-z0-9]+') || fail "no file kept"
has "$(curl -sS -m 10 -D - -o /dev/null -b "$J" "$U/file/$pic")" "Content-Type: image/png" "picture kind"
has "$(curl -sS -m 10 -D - -o /dev/null -b "$J" "$U/file/$page")" "attachment" "a page is never opened here"
[ "$(curl -s -m 10 -o /dev/null -w '%{http_code}' "$U/file/$pic")" = 401 ] || fail "a file without the PIN"
[ "$(curl -s -m 10 -o /dev/null -w '%{http_code}' -b "$J" "$U/file/../hub.db")" != 200 ] || fail "a file outside"
[ "$(curl -s -m 10 -o /dev/null -w '%{http_code}' -H "Origin: $U" -H 'Content-Type: application/octet-stream' --data-binary x "$U/api/file?name=a")" = 401 ] || fail "upload without the PIN"
has "$(post /api/say '{"to":"alice","text":"see","files":[{"file":"'"$pic"'","name":"p.png"}]}')" '"ok": true' "say with a picture"
has "$(as A inbox)" "[file] p.png · " "the seat gets the path"
as A send boss "here it is" --file "$T/p.png" >/dev/null; has "$(get /api/state)" "[file] p.png" "a seat sends a picture"
has "$(api "$KEY" '{"args":["send","boss","x","--file","/etc/hosts"]}')" "cannot be sent over the network" "no file over the network"
has "$(api "$KEY" '{"args":["send","boss","y","--fil=/etc/hosts"]}')" '"ok": false' "nor with a short name"
# what the person types in a mock is kept: through a reload and a new version, and no agent is told
keep() { curl -sS -m 10 -H "Origin: ${3:-null}" -H 'Content-Type: text/plain' -d "$2" "$U/mock/$M/$1/.draft"; }
mkdir -p "$T/kept"; echo '<h1>Notes</h1>' >"$T/kept/index.html"; as A mock "$T/kept/index.html" Notes screen >/dev/null
s=$(get /api/state); M=$(field "[m['id'] for m in d['mocks'] if m['title']=='Notes screen'][0]" <<<"$s"); TOK=$(field "[m['token'] for m in d['mocks'] if m['title']=='Notes screen'][0]" <<<"$s")
has "$(curl -sS -m 10 "$U/mock/$M/$TOK/")" "Object.defineProperty(window,'localStorage'" "a mock page has no keeper"
has "$(keep "$TOK" '{"version":1,"at":2,"screen":"Home","note":"bigger https://example.com/a"}')" '"ok": true' "keep a note"
has "$(keep "$TOK" '{"version":1,"at":2,"key":"review","value":"</script>mine"}')" '"ok": true' "keep storage"
keep "$TOK" '{"version":1,"at":1,"screen":"Home","note":"older"}' >/dev/null
has "$(keep wrong '{"version":1,"at":3,"screen":"Home","note":"x"}')" "not found" "a wrong token keeps"
has "$(keep "$TOK" '{"version":1,"at":3,"screen":"Home","note":"x"}' http://evil.example)" "wrong origin" "another site keeps"
page=$(curl -sS -m 10 "$U/mock/$M/$TOK/"); has "$page" '\u003c/script>mine' "storage is not back after a reload"
s=$(get /api/state); has "$s" "bigger https://example.com/a" "note is not back"; hasnt "$s" '"older"' "an old write wins"
hasnt "$(as A inbox)" "bigger" "a draft reached the agent"
echo '<h1>Notes 2</h1>' >"$T/kept/index.html"; as A mock "$T/kept/index.html" Notes screen >/dev/null
keep "$TOK" '{"version":2,"at":4,"screen":"Home","note":"on two"}' >/dev/null
s=$(get /api/state); has "$(field "[(x['version'],x['note']) for x in [m for m in d['mocks'] if m['id']==$M][0]['drafts']]" <<<"$s")" "[(2, 'on two'), (1, 'bigger https://example.com/a')]" "drafts across versions"
has "$(curl -sS -m 10 "$U/mock/$M/$TOK/")" "mine" "storage is lost by a new version"
# sent with only screen notes: the person's own message in the thread holds them, with the links
has "$(post /api/mock '{"id":'"$M"',"what":"changes","text":""}')" "to alice" "screen notes alone cannot be sent"
s=$(get /api/state); said=$(field "[m['text'] for m in d['messages'] if m['sender']=='user' and m['recipient']=='alice'][-1]" <<<"$s")
has "$said" "(version 2): CHANGES ASKED" "no mock name and version"; has "$said" "- Home: on two" "no screen note"
keep "$TOK" '{"version":2,"at":5,"screen":"Shop","note":"see https://example.com/b"}' >/dev/null
post /api/mock '{"id":'"$M"',"what":"comment","text":""}' >/dev/null
said=$(field "[m['text'] for m in d['messages'] if m['sender']=='user' and m['recipient']=='alice'][-1]" <<<"$(get /api/state)")
has "$said" "- Shop: see https://example.com/b" "the link is lost"; hasnt "$said" "- Home" "a sent note goes twice"
# one screen sent from under the mock: marks count, long text stays whole, the mock stays waiting for its approval
long=$(python3 -c 'print("x"*9000+" end")')
keep "$TOK" '{"version":2,"at":6,"sid":"pay","screen":"Pay","status":"ok","note":""}' >/dev/null
keep "$TOK" '{"version":2,"at":6,"sid":"car","screen":"Car","status":"change","note":"'"$long"'"}' >/dev/null
has "$(post /api/mock '{"id":'"$M"',"what":"send","text":"Pay"}')" "to alice" "send one screen"
said=$(field "[m['text'] for m in d['messages'] if m['sender']=='user' and m['recipient']=='alice'][-1]" <<<"$(get /api/state)")
has "$said" "NOTES, not an approval" "a note looks like an approval"; has "$said" "- Pay: OK" "an OK is lost"; hasnt "$said" "- Car" "one screen sent more"
has "$(post /api/mock '{"id":'"$M"',"what":"send","text":""}')" "to alice" "send all"
has "$(get /api/state)" "x end" "a long note is cut"
has "$(post /api/mock '{"id":'"$M"',"what":"send","text":""}')" "nothing new" "sent twice"
has "$(field "all(x['sent'] for x in [m for m in d['mocks'] if m['id']==$M][0]['drafts'] if x['version']==2)" <<<"$(get /api/state)")" "True" "a sent note still waits"
# the answer box is empty after the answer, and one version is approved once
keep "$TOK" '{"version":2,"at":7,"screen":"Answer box","note":"kept answer"}' >/dev/null; has "$(get /api/state)" "kept answer" "the box is not kept"
post /api/mock '{"id":'"$M"',"what":"comment","text":"box words"}' >/dev/null; hasnt "$(get /api/state)" "kept answer" "a sent answer comes back"
post /api/mock '{"id":'"$M"',"what":"approve","text":""}' >/dev/null; has "$(post /api/mock '{"id":'"$M"',"what":"approve","text":""}')" "approved already" "approved twice"
keep "$TOK" '{"version":1,"at":9e12,"sid":"blank","screen":"Blank","status":"change","note":" "}' >/dev/null
for t in Blank ""; do has "$(post /api/mock '{"id":'"$M"',"what":"send","text":"'"$t"'"}')" "write what must change on Blank" "a change with no words is sent"; done
keep "$TOK" '{"version":1,"at":9e12,"sid":"blank","screen":"Blank","status":"","note":""}' >/dev/null
echo font >"$T/kept/a.woff2"; has "$(curl -sS -m 10 -D - "$U/mock/$M/$TOK/a.woff2")" "Access-Control-Allow-Origin: *" "a font of a mock is blocked"
hasnt "$(curl -sS -m 10 -D - "$U/mock/$M/$TOK/")" "Access-Control-Allow-Origin" "another site may read a mock"
has "$(curl -sS -m 10 "$U/mock/$M/$TOK/")" "open this mock in cowtree" "a bare mock page does not say where to answer"
as M page --stop >/dev/null; sleep 0.3
if curl -s -m 2 -o /dev/null "$U/"; then fail "still running after --stop"; fi
as A whoami >/dev/null; sleep 1; if curl -s -m 2 -o /dev/null "$U/"; then fail "came back after --stop"; fi

echo "PASS web: local only, PIN, answers, replies to the person, yes and no, orders, first names, invites, mocks, HTTP with a key, file box, stand-in, health check, live, restart"
