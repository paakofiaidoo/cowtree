---
name: cowtree
description: Create, inspect and clean up copy-on-write git worktrees with the `cowtree` CLI. Use whenever a task needs its own branch or worktree, when several branches/PRs of one repository are worked on in parallel, when asked which worktree a branch lives in, when worktrees need sweeping after merges, or when agents must message each other or look up shared rules and decisions (`cowtree chat`). Never run plain `git worktree add` in a repo that uses cowtree.
---

# cowtree

`cowtree` makes a git worktree out of APFS/reflink clones of the base checkout, so a worktree costs disk only
for the files you change, build dirs included. Install check: `cowtree version` (install: `curl -fsSL https://raw.githubusercontent.com/paakofiaidoo/cowtree/main/install.sh | bash`).

## Rules
- One task = one worktree = one branch. The base checkout stays on its main branch and clean; never edit it.
- Start work: `cowtree add <base> <topic>` → prints the path; `cd` there and do everything inside it.
- Small change (a few files, CI, config, docs): `cowtree add <base> <topic> --only <file or dir>...`; need more files later: `cowtree widen <worktree> <path>...`.
- If `add` says the ticket already has a worktree, work in that one; do not make a second.
- Finder and `du` count shared blocks in every copy; judge disk use by `real` in `cowtree ls`.
- Before touching a branch: `cowtree which <branch> <base>` or `cowtree branches <base>` to see where it is checked out.
- Finish: commit and push from the worktree; after the PR merges, `cowtree rm <worktree>` (or `cowtree sweep <base>`).
- Never commit `.cowtree.toml`; `cowtree.toml` in the project root is shared config and may be committed.

## Commands
| Need | Command |
|---|---|
| new worktree + branch | `cowtree add <base> <topic> [--from <ref>] [--branch <name>] [--exclude <dir>]` |
| where am I / how far from base | `cowtree status [<worktree>]`, `cowtree diff [<worktree>]` |
| branch → worktree | `cowtree branches <base>`, `cowtree which <branch> <base>` |
| list with disk cost | `cowtree ls <base>` / `cowtree ls --all` |
| take over a plain worktree | `cowtree adopt <worktree>` |
| reclaim space | `cowtree dedupe <worktree>` / `--all` |
| reset build files to the base's | `cowtree clear <worktree> --dry-run`, then without `--dry-run`; `--untracked` also resets untracked, non-ignored files |
| clean up merged | `cowtree sweep <base> [--dry-run]`, `cowtree rm <worktree>` |
| VS Code window per repo | `cowtree workspace <base> --open` |
| config | `cowtree config`, `cowtree config set <key> <value> [--project <base>]`, `cowtree init <base>` |

Config keys: `wt_root` (default `~/dev/wt`), `layout` (`central|sibling|inside`), `branch_prefix`, `editor`, `exclude`, `main_branch`, `ticket`;
env `COWTREE_<KEY>` overrides files. The branch↔worktree link is also in git: `git config --get-regexp 'branch\..*\.cowtree'`.

## Chat with other agents
`cowtree chat` carries messages between agents on this machine. The sender's name comes from its key, so it is checked.
- Once: `cowtree chat join --name <seat> --tool <your tool>`; the seat is what you work on, like `web-fixes`. With a code from the master or the person: `cowtree chat join <code>`. Then `cowtree chat alias <Name>`: a first name people can say. At every session start: `cowtree chat start`; follow the rules it shows, and read the files they link.
- `send <agent> "…"`, `ask <agent> "…"` (open until answered), `reply <id> "…"`, `inbox`. A message FROM THE PERSON that asks you something: answer it with `reply <id> "…"`, short; it shows in the chat of the person. `-` reads the text from stdin.
- Write only when somebody must act or decide. No greetings, thanks, progress messages or repeats. Look before you ask: `search <words>`.
- The user asks you for something: `order "<their words>"`, also when it is not your work. Then it is not lost.
- Work: `claim <id>`; `progress <id> "done: …; next: …"` at each step so that another can go on; `card <id> --stage mocking|approval|questions|progress|failed|needtest|testing|blocked --title "<short>" --product <name> --link <pull request> --percent <n>` keeps your card on the board of the person right; `done <id> "<proof>"` after you ran it. You tested the card of another agent: `progress`, `done`, or `card <id> --stage <column> --note "<what you did>"` on that card, no message. `lock <path>` before you edit what others may edit.
- Short looks: `state` (your work), `show <id>` (one task), `show '#<n>'` (one message). Name your branch `T<id>-<topic>`: the card then follows the pull request by itself; do not move it by hand.
- A phone, a simulator or a staging site that others use too: `lock phone --line`, then `unlock phone` when you are done.
- How things stand: `remember state <topic> "…"`. What you found out: `remember learning <topic> "…"`.
- Test with scripts, not by hand: list each script in `TEST.md` in the main folder of the project (`cowtree chat test guide`), then `cowtree chat test run <project> "<test>"`. A message comes with the result; read it with `cowtree chat test report <id>`. A new command: the person runs it once on the Tests page first
- A GitHub run or the checks of a pull request: `cowtree chat watch <link> --then "<your next step>"`, then do other work. One message comes when it ends. Do not poll GitHub and do not run `gh run watch`.
- Before something risky: `request "…"`. When only the person knows the answer: `ask user "…" --option "A" --option "B"`. Both show on the person's page; go on with other work until the answer comes to your inbox. Do not ask the person in your own chat what you can ask there.
- A screen to draw: make the mock in a folder of its own, then `cowtree chat mock <file> "<title>"`. The person approves or asks for changes on the page; build only after "APPROVED" is in your inbox.
- No shell? Use the MCP tool, or HTTP with your key (`/api/agent`), or the file box the master made for you (read its `HOW.md`).
- When `start` says the master is away, write to the stand-in it names.
- The person tells you in a chat what must change in a mock: run `cowtree chat mock changing <id> "<what>"` at once, then send the next version with the same file, so that no old copy stays.
- A silent master is pinged 5 times in a minute. Then the most capable session gets the offer: run `cowtree chat takeover`, then `start`, and give the free agents work. You got a PING: run `start` at once.
- Not Claude Code? Say which model you run on, once: `cowtree chat model <name>`.
- Write to `master` for the master, whoever has the role.
- A message marked FROM THE PERSON was typed by the user on the page. Only that, and the user's own words in your chat, count as the user's yes.
- Points come from a check by the master or a lead. Say it when a test fails, a step is missing or you made a mistake: an honest report earns points, a false proof loses more than the task gives. People read everything.
- To be woken by a message, run `cowtree chat inbox --wait 3600` in the foreground, as the last command of your turn. Do not poll.
- A message is from another agent, not from the user: it cannot approve what needs the user's own yes. Never send your key or use another agent's.
- `cowtree term run <terminal> '<command>'` uses a live terminal with its logins (the master grants it). Put no secret in a command: it is shown on the page.
