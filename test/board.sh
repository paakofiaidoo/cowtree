#!/usr/bin/env bash
# The work board, pull requests and progress on the live page.
set -euo pipefail
CT="$(cd "$(dirname "$0")/.." && pwd)/bin/cowtree"
T=$(mktemp -d); export COWTREE_HUB="$T/hub" PYTHONDONTWRITEBYTECODE=1
export COWTREE_WAKE=0 COWTREE_WAKE_PAUSE=1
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
for n in A:alice K:kiro; do as "${n%%:*}" join "$(as M invite "${n#*:}" | grep -oE 'cti_[0-9a-f]+')" >/dev/null; as "${n%%:*}" start >/dev/null; done
as M page --port "$PORT" >/dev/null; post /api/pin '{"pin":"4321"}' >/dev/null

# the board: a column for each task, moved by the person, and never past the check of the proof by its own agent
stage() { field "[t['stage'] for t in d['work']+d['past'] if t['id']==$1][0]" <<<"$(get /api/state)"; }
N=$(as M task alice "Draw the fleet page" | grep -oE '[0-9]+' | head -1)
[ "$(stage "$N")" = todo ] || fail "new work is not in To do: $(stage "$N")"
as A progress "$N" "half is drawn" >/dev/null; [ "$(stage "$N")" = progress ] || fail "started work: $(stage "$N")"
has "$(as A card "$N" --stage mocking --title "Fleet page" --product Fittaa --link https://github.com/x/y/pull/7 --percent 40 --urgent yes)" "stage mocking" card
[ "$(stage "$N")" = mocking ] || fail "card: $(stage "$N")"; has "$(get /api/state)" '"title": "Fleet page"' "card title"
no "say what you did" as K card "$N" --stage testing; no "starts with https" as A card "$N" --link "javascript:alert(1)"; no "invalid choice" as A card "$N" --stage done; no "0 to 100" as A card "$N" --percent 101
has "$(post /api/move '{"id":'"$N"',"stage":"blocked"}')" "is in Blocked" move; [ "$(stage "$N")" = blocked ] || fail "move"
has "$(as A inbox)" "The person moved task $N to Blocked (before: Mocking)" "the agent hears of the move"
has "$(post /api/move '{"id":'"$N"',"stage":"nowhere"}')" "no column" "unknown column"
pts() { field "[a['points'] for a in d['agents'] if a['name']=='alice'][0]" <<<"$(get /api/state)"; }
was=$(pts); as A done "$N" "proof: shot.png" >/dev/null; [ "$(stage "$N")" = check ] || fail "finished work waits for a check: $(stage "$N")"; as M inbox >/dev/null
no "is not yours" as K card "$N" --stage testing --title "Mine"; as K card "$N" --stage testing >/dev/null; [ "$(stage "$N")" = testing ] || fail "a tester takes it: $(stage "$N")"
post /api/move '{"id":'"$N"',"stage":"needtest"}' >/dev/null; post /api/move '{"id":'"$N"',"stage":"testing"}' >/dev/null; [ "$(stage "$N")" = testing ] || fail "drag inside the test columns"
post /api/move '{"id":'"$N"',"stage":"done"}' >/dev/null; [ "$(stage "$N") $(pts)" = "done $((was + 3))" ] || fail "the person accepts by a drag: $(stage "$N") $(pts)"
post /api/move '{"id":'"$N"',"stage":"progress"}' >/dev/null; [ "$(stage "$N") $(pts)" = "progress $was" ] || fail "opened again: $(stage "$N") $(pts)"
has "$(post /api/add '{"text":"An idea for later","stage":"backlog"}')" "is in Backlog" "add to the backlog"; hasnt "$(as M inbox)" "An idea for later" "the backlog tells nobody"
has "$(post /api/add '{"text":"Do this soon","stage":"todo","product":"Fittaa"}')" "is in To do" "add work"; has "$(as M inbox)" "Do this soon" "the master hears of new work"
has "$(post /api/add '{"text":"x","stage":"done"}')" "does not start there" "new work in Done"; has "$(post /api/add '{"text":" ","stage":"todo"}')" "empty" "empty work"
ids() { field "[t['text'][:4] for t in d['work'] if t['stage']=='todo' and t['text'][:4] in ('Do t','Seco')]" <<<"$(get /api/state)"; }
post /api/add '{"text":"Second thing","stage":"todo"}' >/dev/null; B=$(field "[t['id'] for t in d['work'] if t['text']=='Second thing'][0]" <<<"$(get /api/state)"); C=$(field "[t['id'] for t in d['work'] if t['text']=='Do this soon'][0]" <<<"$(get /api/state)")
post /api/move '{"id":'"$B"',"stage":"todo","before":'"$C"'}' >/dev/null; [ "$(ids)" = "['Seco', 'Do t']" ] || fail "order: $(ids)"
post /api/move '{"id":'"$C"',"stage":"todo","before":'"$B"'}' >/dev/null; [ "$(ids)" = "['Do t', 'Seco']" ] || fail "order back: $(ids)"
curl -s -m 10 -o /dev/null -w '%{http_code}' -H "Origin: $U" -H 'Content-Type: application/json' -d '{"id":1,"stage":"done"}' "$U/api/move" | grep -q 401 || fail "move without a PIN"

# a failed test: its own column after In progress, with the report line, and the owner hears of it
F=$(as M task alice "Save the number" | grep -oE '[0-9]+' | head -1); as A done "$F" "proof: a.png" >/dev/null; as A inbox >/dev/null
no "needs the line of the report" as K card "$F" --stage failed; no "needs the line of the report" as A card "$F" --stage failed
as K card "$F" --stage failed --note "run 9: the number is not saved" >/dev/null; [ "$(stage "$F")" = failed ] || fail "a failed test: $(stage "$F")"
has "$(as A inbox)" "failed its test: run 9: the number is not saved" "the owner hears of the fail"; has "$(as A state)" "FAILED" "the owner sees it in state"
as A card "$F" --stage testing >/dev/null; [ "$(stage "$F")" = testing ] || fail "back to testing: $(stage "$F")"
post /api/move '{"id":'"$F"',"stage":"failed"}' >/dev/null; [ "$(stage "$F")" = failed ] || fail "dragged to Failed: $(stage "$F")"
[ "$(field "[x[0] for x in d['stages']].index('failed') - [x[0] for x in d['stages']].index('progress')" <<<"$(get /api/state)")" = 1 ] || fail "Failed stands after In progress"
has "$(post /api/add '{"text":"x y z","stage":"failed"}')" "does not start there" "new work in Failed"

# every confirmed agent writes on every card; the owner keeps the work and its points
sql() { python3 -c "import sqlite3,sys; print(sqlite3.connect(sys.argv[1]).execute(sys.argv[2]).fetchone()[0])" "$(ls "$T"/hub/*.db | head -1)" "$1"; }
W=$(as M task alice "Fix the map" | grep -oE '[0-9]+' | head -1); as M invite lea --role lead >"$T/lea"; as L join "$(grep -oE 'cti_[0-9a-f]+' "$T/lea")" >/dev/null; as L start >/dev/null
as K progress "$W" "looked at it on a phone" >/dev/null; [ "$(stage "$W")" = todo ] || fail "a note of another agent starts the work: $(stage "$W")"
has "$(as M show "$W")" "kiro · note" "the log names who wrote"
no "say what you did" as K card "$W" --stage blocked; no "you may move it" as K card "$W" --stage blocked --note x --percent 5; no "goes with --stage" as K card "$W" --note x
as K card "$W" --stage blocked --note "the test site is down" >/dev/null; [ "$(stage "$W")" = blocked ] || fail "moved by another agent: $(stage "$W")"
has "$(sql "select text from messages where sender='system' order by id desc limit 1")" "moved to Blocked by kiro: the test site is down" "the move is one line in the chat"
as A inbox >/dev/null; was=$(pts); as L done "$W" "run 7 is green" >/dev/null; [ "$(stage "$W")" = check ] || fail "done by a tester: $(stage "$W")"
has "$(as A inbox)" "reported done by lea" "the owner hears of it"; has "$(as M inbox)" "run 7 is green" "the master hears of it"
[ "$(sql "select agent from tasks where id=$W")" = alice ] || fail "the tester took the task"
no "nobody checks their own work" as L accept "$W" ok; no "only master or lead" as K accept "$W" ok
as M accept "$W" "looked at run 7" >/dev/null; [ "$(pts)" = "$((was + 3))" ] || fail "the points go to the owner: $(pts)"; no "accepted already" as K progress "$W" x
V=$(as M task alice "Fix the list" | grep -oE '[0-9]+' | head -1)
as Z join --name zed --tool x >/dev/null; as Z start >/dev/null; no "not confirmed" as Z progress "$V" x; no "not confirmed" as Z done "$V" x; no "not confirmed" as Z card "$V" --stage blocked --note x

# state goes on the card, and a yes of the person is no work
for t in done "Started." "testing now" "T12 done" "kiro: done"; do no "state of your work" as K send alice "$t"; done
as K send alice "done with the map, but the list still fails on the phone" >/dev/null; as K send alice "T12 tested on a phone, the button is dead" >/dev/null
count() { sql "select count(*) from tasks"; }; n=$(count)
for t in yes "thanks, that is good" "2 Jan, voice in the chat: 'Okay, go ahead'"; do no "makes no card" as K order "$t"; done
post /api/order '{"text":"ok thanks"}' >/dev/null; [ "$(count)" = "$n" ] || fail "talk made a card"; has "$(as M inbox)" "ok thanks" "talk of the person reaches the master"
has "$(as K order --card "$V" "the list must be longer")" "no new card" "words for a card"; [ "$(count)" = "$n" ] || fail "order --card made a card"; has "$(as M show "$V")" "the list must be longer" "the words are on the card"
as K order "turn it off" >/dev/null; post /api/order '{"text":"that is not good, make it blue"}' >/dev/null; [ "$(count)" = "$((n + 2))" ] || fail "real work makes a card"

# progress of the to-do files and the test runs; pull requests through the gh tool of the person
mkdir -p "$T/todo/shop" "$T/runs/web" "$T/bin"; printf -- '- [x] one\n- [ ] two\n- [~] `three`\n- [t] four\n- [!] five\n' >"$T/todo/shop/TODO.md"; echo '- [x] old' >"$T/todo/shop/done.md"
echo '{"total":10,"done":4,"issues":1,"current":"vendor pages"}' >"$T/runs/web/progress.json"
[ "$(get /api/progress)" = '{"todo": false, "tests": false, "products": [], "runs": []}' ] || fail "progress without folders"
no "no folder" as M page --todo "$T/none"; as M page --todo "$T/todo" --tests "$T/runs" >/dev/null
p=$(get /api/progress); [ "$(field "[(x['name'],x['done'],x['todo'],x['doing'],x['testing'],x['blocked'],x['rows']['doing']) for x in d['products']], [(r['name'],r['state'],r['percent'],r['issues']) for r in d['runs']]" <<<"$p")" = "([('shop', 2, 1, 1, 1, 1, ['three'])], [('web', 'runs', 40, 1)])" ] || fail "progress: $p"
[ "$(curl -s -m 10 -o /dev/null -w '%{http_code}' "$U/api/progress")$(curl -s -m 10 -o /dev/null -w '%{http_code}' "$U/api/pulls")" = 401401 ] || fail "progress or pulls without a PIN"
cat >"$T/bin/gh" <<'G'
#!/bin/sh
echo '{"data":{"open":{"issueCount":2,"nodes":[{"number":1,"title":"A","url":"https://github.com/x/y/pull/1","isDraft":false,"updatedAt":"2026-01-01T00:00:00Z","mergedAt":null,"mergeable":"MERGEABLE","headRefName":"T-1-a","repository":{"name":"y","nameWithOwner":"x/y"},"commits":{"nodes":[{"commit":{"statusCheckRollup":{"state":"SUCCESS"}}}]}},{"number":2,"title":"B","url":"https://github.com/x/y/pull/2","isDraft":true,"updatedAt":"2026-01-01T00:00:00Z","mergedAt":null,"mergeable":"UNKNOWN","headRefName":"b","repository":{"name":"y","nameWithOwner":"x/y"},"commits":{"nodes":[{"commit":{"statusCheckRollup":{"state":"FAILURE"}}}]}}]},"merged":{"issueCount":0,"nodes":[]}}}'
G
chmod +x "$T/bin/gh"
CORE="$(dirname "$CT")/cowtree-core"
[ "$(PATH="$T/bin:$PATH" "$CT" chat _pulls | field "[(p['number'],p['state']) for p in d['open']], d['total'], d['error']")" = "([(1, 'ready'), (2, 'bad')], 2, '')" ] || fail "pull requests"
[ "$(PATH=/nonexistent "$CORE" chat _pulls "" | field "d['error'][:15]")" = "The gh tool of " ] || fail "without gh"

# the usage limit of an agent, from the last words of its session
at=$(python3 -c "import datetime; print(int(datetime.datetime(2026,3,4,18,5).timestamp()))")
ends() { local e; e=$("$CT" chat _limit "$1" "$at"); if [ "$e" = None ]; then echo None; else python3 -c "import sys,datetime; print(datetime.datetime.fromtimestamp(float(sys.argv[1])))" "$e"; fi; }
[ "$(ends 'You have hit your 5-hour limit · resets 9:30pm (Africa/Accra)')" = "2026-03-04 21:30:00" ] || fail "usage limit"
[ "$(ends 'your weekly limit · resets Mar 7, 3pm (X)')" = "2026-03-07 15:00:00" ] || fail "usage limit of a week"
[ "$(ends 'limit · resets 2am')" = "2026-03-05 02:00:00" ] || fail "usage limit past midnight"
[ "$(ends 'all is well')" = None ] || fail "a limit where none is"

# orders are not tasks; a free task that fits goes to an awake seat by itself
as M keep off >/dev/null
db() { sqlite3 "$T/hub/hub.db" "$1"; }
free() { db "insert into tasks(agent,giver,text,title,at,product) values('','boss','$1','$1',strftime('%s','now'),'$2'); select max(id) from tasks"; }
order=$(db "insert into tasks(agent,giver,text,title,at) values('','user','Sell tyres','Sell tyres',strftime('%s','now')); select max(id) from tasks")
made=$(as M task alice "Add the tyre page" --order "$order" | grep -oE '[0-9]+' | head -1)
no "is not an order" as M task alice "Other" --order "$made"
F1=$(free "Sort the shop list" ""); F2=$(free "Fix the pump" "Borehole")
has "$(as M keep)" "no work by itself" "keep off"; no "only the master" as A keep 3
db "delete from settings where key like 'short:%'"; has "$(as M keep 20)" "up to 20" "keep on"
for _ in $(seq 1 20); do [ "$(db "select agent from tasks where id=$F1")" != "" ] && break; sleep 0.5; done
[ -n "$(db "select agent from tasks where id=$F1")" ] || fail "a free task is not given"
[ "$(db "select agent from tasks where id=$F2")" = "" ] || fail "a task of another product is given"
[ "$(db "select agent from tasks where id=$order")" = "" ] || fail "an order is given as a task"
sleep 2; has "$(as M inbox)" "no free task fits" "the master hears of a short seat"
has "$(as A next)" "task " "next"
as A done "$made" "proof: page.png" >/dev/null; post /api/move '{"id":'"$made"',"stage":"done"}' >/dev/null
[ "$(db "select status from tasks where id=$order")" = accepted ] || fail "the order is not closed with its task"

echo "PASS board: columns, moves by the person, cards of agents, new work, order, progress, pull requests, usage limit"
