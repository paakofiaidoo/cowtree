#!/usr/bin/env bash
# Merge, close and the merge queue on the page, against a stand-in for the gh tool.
set -euo pipefail
CT="$(cd "$(dirname "$0")/.." && pwd)/bin/cowtree"
T=$(mktemp -d); export COWTREE_HUB="$T/hub" COWTREE_QUEUE_PAUSE=1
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
import json, os, sys
D = os.environ["HOME"]; a = sys.argv[1:]
open(D + "/calls", "a").write(" ".join(x for x in a if not x.startswith("query=")) + "\n")
load = lambda n: json.load(open("%s/gh/%s" % (D, n)))
def save(n, v): json.dump(v, open("%s/gh/%s" % (D, n), "w"))
if a[:2] == ["api", "graphql"]:
    nodes = [dict(number=int(n), title="T" + n, url="https://github.com/x/y/pull/" + n, isDraft=False, updatedAt="2026", mergedAt=None, mergeable="MERGEABLE", headRefName="b" + n, baseRefName="main", headRefOid=load(n)["head"],
                  repository=dict(name="y", nameWithOwner="x/y"), commits=dict(nodes=[])) for n in sorted(os.listdir(D + "/gh")) if load(n)["state"] == "OPEN"]
    print(json.dumps(dict(data=dict(open=dict(issueCount=len(nodes), nodes=nodes), merged=dict(issueCount=0, nodes=[])))))
elif a[:2] == ["pr", "view"]:
    p = load(a[2])
    print(json.dumps(dict(state=p["state"], headRefOid=p["head"], baseRefName="main", mergeable="CONFLICTING" if p["check"] == "CONFLICT" else "MERGEABLE", mergeStateStatus="CLEAN" if p["check"] == "SUCCESS" else "BLOCKED", isDraft=False,
                          statusCheckRollup=[dict(status="COMPLETED", conclusion=p["check"])])))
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

# another first name for an agent, by the person
as M invite alice >/dev/null
has "$(post /api/alias '{"name":"alice","alias":"Mara"}')" '"ok": true' alias
has "$(post /api/alias '{"name":"boss","alias":"Mara"}')" "Mara is taken" "alias taken"
has "$(post /api/alias '{"name":"boss","alias":"x y"}')" "one word" "bad alias"
echo "PASS pulls: merge only what was seen and is green, close, queue with update, failed check, new code, first name"
