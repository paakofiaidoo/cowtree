#!/usr/bin/env bash
# Merge, close and the merge queue on the page, against a stand-in for the gh tool.
set -euo pipefail
CT="$(cd "$(dirname "$0")/.." && pwd)/bin/cowtree"
T=$(mktemp -d); export COWTREE_HUB="$T/hub" COWTREE_QUEUE_PAUSE=1 COWTREE_SWEEP_PAUSE=1 COWTREE_DEPLOY_GRACE=0
export COWTREE_WAKE=0
unset CLAUDE_CODE_SESSION_ID CODEX_THREAD_ID GEMINI_SESSION_ID COWTREE_CHAT_KEY COWTREE_SESSION
as() { local s=$1; shift; COWTREE_SESSION=$s "$CT" chat "$@"; }
trap 'as M page --stop >/dev/null 2>&1 || true; rm -rf "$T"' EXIT
fail() { echo "FAIL $*" >&2; cat "$T/hub/web.log" "$T/calls" >&2 2>/dev/null; exit 1; }
has() { grep -qF -- "$2" <<<"$1" || fail "$3: $1"; }
PORT=$(python3 -c "import socket; s=socket.socket(); s.bind(('127.0.0.1',0)); print(s.getsockname()[1])")
U="http://127.0.0.1:$PORT"; J="$T/jar"
get() { curl -sS -m 40 -b "$J" "$U$1"; }
post() { curl -sS -m 40 -b "$J" -c "$J" -H "Origin: $U" -H 'Content-Type: application/json' -d "$2" "$U$1"; }

# pull requests 1 (green), 2 (failed), 3 (behind main), all in x/y; a file per pull request holds what GitHub would say
mkdir -p "$T/bin" "$T/gh"
cat >"$T/bin/gh" <<'G'
#!/usr/bin/env python3
import datetime, json, os, sys
D = os.environ["HOME"]; a = sys.argv[1:]
open(D + "/calls", "a").write(" ".join(x for x in a if not x.startswith("query=")) + "\n")
load = lambda n: json.load(open("%s/gh/%s" % (D, n)))
def save(n, v): json.dump(v, open("%s/gh/%s" % (D, n), "w"))
if a[:2] == ["api", "graphql"]:
    nodes = [dict(number=int(n), title="T" + n, url="https://github.com/x/y/pull/" + n, isDraft=False, updatedAt="2026", mergedAt=None, mergeable="CONFLICTING" if load(n).get("clash") else "MERGEABLE", headRefName=load(n).get("branch", "b" + n), baseRefName="main", headRefOid=load(n)["head"],
                  repository=dict(name="y", nameWithOwner="x/y"), commits=dict(nodes=[])) for n in sorted(os.listdir(D + "/gh")) if load(n)["state"] == "OPEN"]
    now = datetime.datetime.now(datetime.timezone.utc).strftime("%Y-%m-%dT%H:%M:%SZ")
    done = [dict(number=int(n), title="T" + n, url="https://github.com/x/y/pull/" + n, mergedAt=now, headRefName=load(n)["branch"], headRefOid=load(n)["head"], repository=dict(name="y", nameWithOwner="x/y"), commits=dict(nodes=[]))
            for n in sorted(os.listdir(D + "/gh")) if load(n)["state"] == "MERGED" and load(n).get("branch")]
    print(json.dumps(dict(data=dict(open=dict(issueCount=len(nodes), nodes=nodes), merged=dict(issueCount=len(done), nodes=done)))))
elif a[:2] == ["pr", "view"]:
    p = load(a[2])
    if "files" in a[-1]:
        print(json.dumps(dict(title=p.get("title", "T" + a[2]), url="https://github.com/x/y/pull/" + a[2], baseRefName=p.get("base", "main"), files=[dict(path=p.get("file", "a.txt"))])))
        sys.exit()
    if a[-1] == "mergeCommit":
        print(json.dumps(dict(mergeCommit=dict(oid="m" + a[2]) if p["state"] == "MERGED" else None)))
        sys.exit()
    print(json.dumps(dict(state=p["state"], headRefOid=p["head"], baseRefName="main", mergeable="CONFLICTING" if p["check"] == "CONFLICT" else "MERGEABLE", mergeStateStatus="CLEAN" if p["check"] == "SUCCESS" else "BLOCKED", isDraft=False,
                          statusCheckRollup=[dict(status="COMPLETED", conclusion=p["check"])])))
elif a[:2] == ["pr", "diff"]: print("+++ b/a.txt\n+x")
elif a[:2] == ["run", "list"] and "--branch" in a:
    print(json.dumps([dict(status="completed", conclusion=open(D + "/branch").read().strip() if os.path.exists(D + "/branch") else "failure", event="push", headSha="h")]))
elif a[:2] == ["run", "list"]:
    print(json.dumps([dict(status="completed", conclusion=load(a[a.index("--commit") + 1][1:]).get("deploy", "success"), name="deploy")]))
elif a[:2] in (["pr", "merge"], ["pr", "close"], ["pr", "update-branch"]):
    p = load(a[2])
    if a[1] == "merge":
        if a[a.index("--match-head-commit") + 1] != p["head"] or "--admin" in a: sys.exit("head changed")
        p["state"] = "MERGED"
    elif a[1] == "close": p["state"] = "CLOSED"
    else: p.update(old=p["head"], head=p["head"] + "u", behind=0)
    save(a[2], p)
elif a[0] == "api" and "/compare/" in a[1]:
    head = a[1].split("...")[1]
    print(json.dumps(dict(behind_by=next(load(n)["behind"] for n in os.listdir(D + "/gh") if load(n)["head"] == head))))
elif a[0] == "api" and "/commits/" in a[1]:
    p = next(load(n) for n in os.listdir(D + "/gh") if load(n)["head"] == a[1].rsplit("/", 1)[1])
    print(json.dumps(dict(parents=[dict(sha=p["old"]), dict(sha="main")], committer=dict(login="web-flow"))))
else: sys.exit("unknown call")
G
chmod +x "$T/bin/gh"
pr() { echo "{\"state\":\"OPEN\",\"head\":\"$2\",\"check\":\"$3\",\"behind\":$4}" >"$T/gh/$1"; }
pr 1 aaa SUCCESS 0; pr 2 bbb FAILURE 0; pr 3 ccc SUCCESS 2; pr 4 ddd SUCCESS 0; pr 5 eee SUCCESS 0
export HOME="$T" PATH="$T/bin:$PATH"

as M init boss >/dev/null
as M page --port "$PORT" >/dev/null; post /api/pin '{"pin":"4321"}' >/dev/null
act() { post /api/pull "{\"repo\":\"y\",\"number\":$1,\"what\":\"$2\",\"head\":\"${3:-}\"}"; }
[ "$(curl -s -m 10 -o /dev/null -w '%{http_code}' -H "Origin: $U" -H 'Content-Type: application/json' -d '{"repo":"y","number":1,"what":"merge","head":"aaa"}' "$U/api/pull")" = 401 ] || fail "merge without a PIN"
has "$(get /api/pulls)" '"head": "aaa"' "head in the list"
has "$(get /api/pulls)" '"base": "main"' "where it merges to"
has "$(act 9 merge aaa)" "not in the open list" "unknown pull request"
has "$(act 1 merge zzz)" "The code changed" "another head"
has "$(act 1 merge)" "The code changed" "no head"
has "$(act 2 merge bbb)" "check is not green" "failed check"
grep -q "pr merge" "$T/calls" && fail "a merge was tried"
has "$(act 1 merge aaa)" "y 1 is merged" "merge"
has "$(act 4 close)" "y 4 is closed" "close"
grep -q "pr merge 1 -R x/y --merge --match-head-commit aaa" "$T/calls" || fail "how it merges"

# the queue: a failed one stops and lets the next go; one behind main is updated, then merged
has "$(act 2 queue bbb)" "in the queue" queue
has "$(act 3 queue ccc)" "in the queue" queue
has "$(act 3 queue ccc)" "It is in the queue already" twice
state() { python3 -c "import json,sys; print([(q['number'],q['state'],q['why']) for q in json.load(sys.stdin).get('queue',[])])"; }
for _ in $(seq 30); do s=$(get /api/state | state); [ "$s" = "[(2, 'stopped', 'a check failed')]" ] && break; sleep 0.5; done
[ "$s" = "[(2, 'stopped', 'a check failed')]" ] || fail "queue: $s"
grep -q "pr update-branch 3" "$T/calls" || fail "not updated"
grep -q "pr merge 3 -R x/y --merge --match-head-commit cccu" "$T/calls" || fail "not merged after the update"
has "$(act 2 unqueue)" "out of the queue" unqueue
has "$(get /api/state | state)" "[]" empty

# code that somebody else pushed stops the entry
pr 5 eee PENDING 0; has "$(act 5 queue eee)" "in the queue" queue; pr 5 fff SUCCESS 0
for _ in $(seq 20); do s=$(get /api/state | state); [ "$s" = "[(5, 'stopped', 'new code came in')]" ] && break; sleep 0.5; done
[ "$s" = "[(5, 'stopped', 'new code came in')]" ] || fail "new code: $s"
grep -q "pr merge 5" "$T/calls" && fail "merged code that the person did not see"

# a conflict becomes work for an agent, once
has "$(act 2 fix)" "sees no conflict" "fix without a conflict"
pr 6 ggg CONFLICT 3; sleep 1; post /api/pull '{"repo":"y","number":2,"what":"close","head":""}' >/dev/null; get /api/pulls >/dev/null
has "$(act 6 fix)" "is in To do" fix; has "$(act 6 fix)" "repairs it already" "fix twice"
has "$(get /api/state)" "Repair the conflict of y 6: T6" "work item"

# the queue of the agents
pr 10 1111111 SUCCESS 0; pr 11 2222222 SUCCESS 0; pr 12 3333333 SUCCESS 0; pr 13 4444444 SUCCESS 0; pr 14 5555555 SUCCESS 0
sed -i.b 's/}$/,"file":"app\/PaymentController.php"}/' "$T/gh/12"; sed -i.b 's/}$/,"base":"live"}/' "$T/gh/14"; sed -i.b 's/}$/,"deploy":"failure"}/' "$T/gh/11"
as Sbob join "$(as M invite bob | grep -oE 'cti_[0-9a-f]+')" >/dev/null
q() { as Sbob queue "$@" 2>&1 || true; }
has "$(q x/y#10 --head 1111111)" "one line of proof" "no proof"
has "$(q x/y#10 --head 999999999 --proof p)" "another one" "wrong head"
has "$(as Sbob queue on x/y 2>&1 || true)" "only the master" "agent turns it on"
as M queue never x/y live >/dev/null
has "$(q x/y#14 --head 5555555 --proof p)" "never merges into live" never
has "$(q x/y#10 --head 1111111 --task 7 --proof 'tests pass')" "has not turned the queue on" "off by default"
has "$(q x/y#12 --head 3333333 --proof p)" "PASS of a lead: money" guard
has "$(q x/y#13 --head 4444444 --proof p --hold)" "marked hold" hold
has "$(as Sbob queue pass x/y#13 checked 2>&1 || true)" "only" "pass of a hand hold"
has "$(as Sbob queue read x/y#13 looks safe)" "beside the button" read; has "$(get /api/state)" "bob: looks safe" "verdict on the page"
sleep 2; grep -q "pr merge 10" "$T/calls" && fail "merged while the queue is off"
pr 17 9999999 SUCCESS 0; q x/y#17 --head 9999999 --proof p >/dev/null; sed -i.b 's/"OPEN"/"MERGED"/' "$T/gh/17"
for _ in $(seq 30); do in=$(as Sbob inbox 2>&1); grep -q "x/y#17 was merged or closed outside the queue" <<<"$in" && break; sleep 0.5; done
has "$in" "x/y#17 was merged or closed outside the queue" "a merge by hand leaves a queue that is off"
pr 18 1818181 SUCCESS 0; pr 19 1919191 SUCCESS 0; q x/y#18 --head 1818181 --proof p >/dev/null; q x/y#19 --head 1919191 --proof p >/dev/null; sed -i.b 's/"SUCCESS"/"CONFLICT"/' "$T/gh/18"
for _ in $(seq 30); do in=$(as Sbob inbox 2>&1); grep -q "x/y#18 did not merge: conflict" <<<"$in" && break; sleep 0.5; done
has "$in" "x/y#18 did not merge: conflict" "one that clashes hears it before its turn"
has "$(as Sbob queue | tail -1)" "T18" "a stopped one is last in the list"
as Sbob queue drop x/y#18 >/dev/null; as Sbob queue drop x/y#19 >/dev/null
[ "$(curl -s -m 10 -o /dev/null -w '%{http_code}' -b "$J" -H "Origin: $U" -H 'Authorization: Bearer x' -H 'Content-Type: application/json' -d '{"repo":"x/y","on":true}' "$U/api/queue")" = 403 ] || fail "an agent key turned the queue on"
has "$(post /api/queue '{"repo":"a/b","on":true}')" "does not know" "switch of a strange repository"
has "$(post /api/queue '{"repo":"x/y","on":false}')" "the queue is off for x/y" "the person turns it off"
has "$(post /api/queue '{"repo":"x/y","on":true}')" "the queue is on for x/y" "the person turns it on"
has "$(get /api/state)" '"on": true' "the switch is in the state"
for _ in $(seq 30); do in=$(as Sbob inbox 2>&1); grep -q "x/y#10 is merged" <<<"$in" && break; sleep 0.5; done
has "$in" "x/y#10 is merged." "message at the end"
for _ in $(seq 20); do s=$(get /api/state | state); grep -q "(10," <<<"$s" || break; sleep 0.5; done
grep -q "(10," <<<"$s" && fail "a green run keeps the entry: $s"
grep -q "pr merge 12\|pr merge 13" "$T/calls" && fail "merged without the yes"
[ "$(curl -s -m 10 -o /dev/null -w '%{http_code}' -b "$J" -H "Origin: $U" -H 'Authorization: Bearer x' -H 'Content-Type: application/json' -d '{"repo":"y","number":12,"what":"yes","head":"3333333"}' "$U/api/pull")" = 403 ] || fail "an agent key said yes"
has "$(act 12 yes 000)" "does not wait" "yes for another head"
has "$(act 12 yes 3333333)" "goes on in the queue" yes
for _ in $(seq 30); do grep -q "pr merge 12" "$T/calls" && break; sleep 0.5; done; grep -q "pr merge 12" "$T/calls" || fail "not merged after the yes"
sleep 2
has "$(get /api/state)" '"agent": "bob"' "who merged"
has "$(q x/y#11 --head 2222222 --proof p)" "merges by itself" "add to a queue that is on"
for _ in $(seq 30); do in=$(as Sbob inbox 2>&1); grep -q "the run failed" <<<"$in" && break; sleep 0.5; done
has "$in" "waits until the newest run on main is green" "a failed deploy stops the repository"
pr 16 8888888 SUCCESS 0; has "$(q x/y#16 --head 8888888 --proof p)" "the last merge left main red" "add to a queue that waits"
sleep 3; grep -q "pr merge 16" "$T/calls" && fail "merged while the branch is red"
echo success >"$T/branch"
for _ in $(seq 30); do grep -q "pr merge 16" "$T/calls" && break; sleep 0.5; done; grep -q "pr merge 16" "$T/calls" || fail "the queue did not go on by itself when the branch was green"
has "$(as M inbox 2>&1)" "goes on again" "the master hears that it goes on"
has "$(q x/y#14 --head 5555555 --proof p)" "never merges" "still never"
has "$(as Sbob queue drop x/y#13 2>&1)" "out of the queue" drop

# a new head replaces the old one; a run that a newer merge cancelled is no failure
q x/y#13 --head 4444444 --proof p >/dev/null; pr 13 6666666 SUCCESS 0
has "$(q x/y#13 --head 6666666 --proof p)" "is in the queue" "a new head is taken"; has "$(as Sbob queue)" "head 6666666" "the list shows the head"
as Sbob queue drop x/y#13 >/dev/null
pr 15 7777777 SUCCESS 0; sed -i.b 's/}$/,"deploy":"cancelled"}/' "$T/gh/15"
as M queue on x/y >/dev/null; q x/y#15 --head 7777777 --proof p >/dev/null
for _ in $(seq 30); do s=$(get /api/state | state); grep -q "(15," <<<"$s" || break; sleep 0.5; done; sleep 2
has "$(as Sbob queue on x/y 2>&1; as M queue x/y#14 --head 5555555 --proof p 2>&1 || true)" "never merges" "still set"
hasnt_off=$(as Sbob inbox); grep -q "is off now" <<<"$hasnt_off" && fail "a cancelled run turned the queue off: $hasnt_off"

# a lead's PASS releases a money row, without the person
as Scarol join "$(as M invite carol --role lead | grep -oE 'cti_[0-9a-f]+')" >/dev/null
pr 16 8888888 SUCCESS 0; sed -i.b 's/}$/,"file":"app\/Wallet.php"}/' "$T/gh/16"
has "$(q x/y#16 --head 8888888 --proof p)" "PASS of a lead" "money waits for a lead"
has "$(as Sbob queue pass x/y#16 ok 2>&1 || true)" "only a lead" "an agent passes"
has "$(as Scarol queue pass x/y#16 read the diff)" "passed" "lead pass"
for _ in $(seq 30); do grep -q "pr merge 16" "$T/calls" && break; sleep 0.5; done
grep -q "pr merge 16" "$T/calls" || fail "a passed row did not merge"

# a card follows its pull request, found by the branch name; the owner hears of a clash once
F=$(as Sbob task bob "the blue gate" | grep -oE '[0-9]+' | head -1)
stage() { get /api/state | python3 -c "import json,sys; print([t['stage'] for t in json.load(sys.stdin)['work'] if t['id']==$F][0])"; }
follows() { for _ in $(seq 30); do post /api/pull '{"repo":"y","number":99,"what":"close","head":""}' >/dev/null; s=$(stage); [ "$s" = "$1" ] && return; sleep 0.5; done; fail "$2: $s"; }
again() { rm -f "$T"/gh/*.b; as M page --stop >/dev/null; as M page --port "$PORT" >/dev/null; : >"$J"; post /api/pin '{"pin":"4321"}' >/dev/null; }
echo "{\"state\":\"OPEN\",\"head\":\"9999991\",\"check\":\"SUCCESS\",\"behind\":0,\"branch\":\"T$F-gate\"}" >"$T/gh/20"; again; follows check "an open one waits for a check"
has "$(as Sbob show "$F")" "pull/20" "the link comes by itself"; has "$(as Sbob state)" "pull request: open" "state shows it"
sed -i.b 's/}$/,"clash":true}/' "$T/gh/20"; again; follows progress "a clash goes back to work"; again; sleep 2
[ "$(as Sbob inbox | grep -c "TASK $F: the pull request clashes")" = 1 ] || fail "the owner hears of the clash once"
sed -i.b 's/OPEN/MERGED/' "$T/gh/20"; again; follows needtest "a merged one needs a test"

# a branch named after an order that nobody builds moves nothing
O=$(as Sbob order "build the red roof on the shed by the road" | grep -oE '[0-9]+' | head -1)
echo "{\"state\":\"OPEN\",\"head\":\"9999992\",\"check\":\"SUCCESS\",\"behind\":0,\"branch\":\"T$O-roof\"}" >"$T/gh/21"; again; sleep 2
has "$(get /api/state | python3 -c "import json,sys; t=[t for t in json.load(sys.stdin)['work'] if t['id']==$O][0]; print('link=' + (t.get('link') or 'none'))")" "link=none" "a free order takes no pull request"

# the list stays when GitHub is away, also after a restart of the page
get /api/pulls >/dev/null; as M page --stop >/dev/null; mv "$T/bin/gh" "$T/bin/gh.away"; printf '#!/bin/sh\nexit 1\n' >"$T/bin/gh"; chmod +x "$T/bin/gh"
as M page --port "$PORT" >/dev/null; : >"$J"; post /api/pin '{"pin":"4321"}' >/dev/null; sleep 2
got=$(get /api/pulls); has "$got" '"title": "T' "the saved list without GitHub"; has "$got" 'GitHub gave no list' "says that GitHub is away"
mv "$T/bin/gh.away" "$T/bin/gh"

# another first name for an agent, by the person
as M invite alice >/dev/null
has "$(post /api/alias '{"name":"alice","alias":"Mara"}')" '"ok": true' alias
has "$(post /api/alias '{"name":"boss","alias":"Mara"}')" "Mara is taken" "alias taken"
has "$(post /api/alias '{"name":"boss","alias":"x y"}')" "one word" "bad alias"
echo "PASS pulls: merge only what was seen and is green, close, queue with update, failed check, new code, first name, cards follow"
