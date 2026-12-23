# New calls for the page

For "page" (Rust). All need the session of the person (cookie after the PIN), like the other `/api/...` posts. An agent key is refused.
Answers follow the old rule: `200 {"ok": true, "said": "..."}` or `400 {"error": "one plain sentence"}`; `401` without a session.

## POST /api/alias

Changes the first name of an agent.

    {"name": "web-fixes", "alias": "Mara"}

- `name`: the seat, never changes. Must exist and not be removed; an invited agent is allowed, the master too.
- `alias`: the same rule as `cowtree chat alias`: one word, 2 to 16 letters, starts with a capital, not reserved, not taken by an alias or a seat (upper or lower case is the same).
- Writes the event `alias <Name>` with actor `user`. Tells the live stream.

## POST /api/pull

    {"repo": "signal-web", "number": 932, "what": "merge", "head": "9f2c..."}

- `what`: `merge`, `close`, `queue`, `unqueue`.
- `repo` and `number` must be in the open list the server got from GitHub itself (`unqueue`: in the queue). Anything else: 400. The owner comes from that list, never from the page.
- `head`: the commit the person saw. `merge` and `queue`: if GitHub has another head now, refuse: "The code changed. Look again." Empty: refuse too.
- `merge`: only when GitHub says it can merge and the checks are green. No admin override, no force.
- `close`: closes, keeps the branch. Also takes it out of the queue.
- `queue`: goes to the end. Twice the same: 400 "It is in the queue already."
- `unqueue`: takes it out. While it merges: 400 "It merges now."
- Run gh with an argument list, never through a shell. Write an event with actor `user` for each call.
- After each call: drop the 60 second memory of `/api/pulls`, so the next GET is new.

## Two new fields

`GET /api/pulls`: each pull request gets `"head": "<sha>"` (`headRefOid`).

`GET /api/state`: gets `queue`, first to last. It is there and not in `/api/pulls`, because the state is live:

    "queue": [{"repo": "signal-web", "number": 932, "title": "...", "url": "https://...", "state": "checks", "why": "", "at": 1766500000}]

- `state`: `waits`, `updates` (gets main), `checks` (waits for green), `merges`, `stopped`.
- `why`: one short sentence when `stopped`, for example "conflict in 2 files" or "2 checks failed". Else empty.
- `at`: time of the last change of state.

## How the queue works

- One worker for each repo; repos do not wait for each other. Saved in the hub (new table), so a restart goes on.
- First entry: update the branch from main with the GitHub call "update branch" (a merge commit; no force-push), wait for green, merge, next.
- The head after its own update is the new allowed head. Any other new commit: `stopped`, "new code came in".
- Conflict, failed check, or no green in 60 minutes: `stopped` with `why`. A stopped entry stays in the list and lets the next one go first.
- Every change of state tells the live stream.

Open question: in repos where checks run only after the merge, a pull request never gets green. The worker needs one rule for them: merge when GitHub says it can merge and no check is required.
