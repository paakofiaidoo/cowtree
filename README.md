<img src="docs/assets/cowtree-logo.svg" width="72" alt="cowtree logo: a git branch whose hollow nodes are shared copies and whose green node is the one you wrote to; the dotted branch is a clone">

# cowtree

[![ci](https://github.com/paakofiaidoo/cowtree/actions/workflows/ci.yml/badge.svg)](https://github.com/paakofiaidoo/cowtree/actions/workflows/ci.yml)
[![release](https://img.shields.io/github/v/release/paakofiaidoo/cowtree)](https://github.com/paakofiaidoo/cowtree/releases)
[![license](https://img.shields.io/badge/license-MIT-blue.svg)](LICENSE)

<a href="https://www.producthunt.com/products/cowtree?embed=true&utm_source=badge-featured&utm_medium=badge&utm_campaign=badge-cowtree" target="_blank" rel="noopener"><img src="https://api.producthunt.com/widgets/embed-image/v1/featured.svg?post_id=1321057&theme=light" alt="cowtree - A separate workspace for every AI agent, at no disk cost | Product Hunt" width="250" height="54"></a>

Website: https://paakofiaidoo.github.io/cowtree/

**A separate workspace for every AI agent, at no disk cost.** Running several AI coding agents on one project? They overwrite each other's files, or each needs a full copy of your code. cowtree gives every agent its own instant copy that uses almost no disk. Works with Claude Code, Codex and Cursor. Free, open source.

Under the hood: **copy-on-write git worktrees.** One checkout per repo, as many parallel worktrees as you need, each costing
disk only for the files it changes. Built for AI coding sessions (Claude Code, Codex, Cursor, aider) that want
to work on several branches or PRs of the same repository at the same time, and just as usable by humans in
VS Code.

`git worktree add` already shares the object store, but it materialises a full second copy of every checked-out
file and leaves `node_modules`, `build/`, `.venv` to be rebuilt. `cowtree add` makes the worktree out of APFS
`clonefile` copies of the base checkout instead, ignored build directories included: a 704 MB checkout becomes
a 3.5 MB worktree, and editing a file costs the size of that file. Every editor, compiler and runtime sees
ordinary files, so nothing else changes.

```
$ cowtree add ~/code/myapp payments-retry
/Users/me/code/wt/myapp-payments-retry
$ cowtree ls ~/code/myapp
/Users/me/code/myapp  (base)
/Users/me/code/wt/myapp-payments-retry  [payments-retry]  real 8.0KB  shown 704.3MB  base /Users/me/code/myapp
```

## Install

Requirements: git ≥ 2.31, bash ≥ 3.2, and a filesystem with file cloning: APFS on macOS (clonefile) or
btrfs / XFS / bcachefs on Linux (reflink, via `cp --reflink` and the `FICLONE` ioctl; written, not yet exercised on
a Linux box). Elsewhere cowtree still works but falls back to a plain copy and says so.

Python is not needed. `cowtree` is a bash script plus one program, `cowtree-core`, written in Rust. The installer
builds it with `cargo` when you have it; without `cargo` it downloads the file of the GitHub release (macOS arm64 and
x86_64) and checks its sha256. On Linux you need `cargo` (https://rustup.rs). `cowtree term` also needs `tmux`.
Run `./install.sh` again after you update a clone.

```bash
curl -fsSL https://raw.githubusercontent.com/paakofiaidoo/cowtree/main/install.sh | bash
```

or `brew install paakofiaidoo/tap/cowtree`, or clone and run `./install.sh`. The installer puts `cowtree` in
`~/bin` (`PREFIX` to change), writes `~/.config/cowtree/config.toml`, and wires up any coding agents it finds
(set `COWTREE_AGENTS=0` to skip that step).

## Use it from Claude Code, Codex, Cursor or any agent

```bash
cowtree agent-install                   # Claude Code skill + /cowtree-* commands + MCP server, Codex AGENTS.md
cowtree agent-install --project .       # add the cowtree rules to this repo's CLAUDE.md/AGENTS.md and .cursor/rules
```

- **Claude Code**: the repo is a plugin. `/plugin marketplace add paakofiaidoo/cowtree` then `/plugin install cowtree`
  (its MCP server needs the program: run `./install.sh` in the plugin folder),
  or `cowtree agent-install claude`, which links the skill into `~/.claude/skills`, the slash commands
  `/cowtree-add`, `/cowtree-status`, `/cowtree-clear`, `/cowtree-sweep` into `~/.claude/commands`, and registers the MCP server.
- **MCP** (any MCP client: Codex, Cursor, Windsurf, Zed, Cline): `<cowtree>/bin/cowtree mcp` over stdio. Tools: `cowtree_add`, `cowtree_rm`, `cowtree_ls`, `cowtree_status`, `cowtree_diff`,
  `cowtree_branches`, `cowtree_which`, `cowtree_adopt`, `cowtree_clear`, `cowtree_sweep`, `cowtree_config`, `cowtree_design`, and
  `cowtree_chat`, one tool for all chat commands so that the tool list stays short.
  ```json
  { "mcpServers": { "cowtree": { "command": "/Users/me/.cowtree/bin/cowtree", "args": ["mcp"] } } }
  ```
- **Codex / anything that reads AGENTS.md**: `cowtree agent-install codex` appends the rules to `~/.codex/AGENTS.md`;
  `--project <path>` appends them to that repo's `AGENTS.md` (and `CLAUDE.md` if present).
- **Cursor**: `cowtree agent-install cursor --project <path>` writes `.cursor/rules/cowtree.mdc`.

The rules an agent gets are short: one task = one worktree = one branch, start with `cowtree add`, find branches
with `cowtree which`/`branches`, finish with `cowtree rm`, never plain `git worktree add`.

## Commands

| Command | What it does |
|---|---|
| `cowtree add <base> <topic> [--from <ref>] [--branch <name>] [--dest <path>] [--exclude <dir>]... [--also <path>]...` | Create a worktree of `<base>` at `<wt_root>/<repo>-<topic>` on branch `<topic>` (existing branch reused, new one cut from `--from`, default: the base's current branch). Clones every file and ignored dir except `--exclude`d ones, plus any `--also` path from outside the checkout. Records `branch.<name>.cowtree = <path>` in the repo's git config. Prints the path. |
| `cowtree add <base> <topic> --only <path>...` | Light worktree for a small change: checks out just those tracked files or directories (git sparse-checkout) and no build directories, so the folder is as small as it looks. Commit, push and PR work as usual. |
| `cowtree widen <worktree> <path>... \| --all` | Add paths to a light worktree, or turn it into a full copy-on-write one with `--all`. |
| `cowtree rm <worktree> [--force]` | Remove the worktree and its git link; delete its branch if already merged into `main_branch`, keep it otherwise. |
| `cowtree adopt <worktree>` | Take over an existing plain `git worktree`: write `.cowtree.toml`, record the branch link in git config, dedupe. |
| `cowtree sweep [<base>] \| --all [--dry-run]` | Remove every worktree whose tree is completely clean (untracked files included) and whose branch is merged into `main_branch` (local or `origin/`), or whose GitHub PR is merged (squash or rebase) with the same head commit (needs `gh`). Anything else is listed and kept. |
| `cowtree branches [<base>]` | Every local branch of the base and the worktree it is checked out in (`(base)`, a path, or `-`). Flags a branch whose git-config link disagrees with reality. |
| `cowtree which <branch> [<base>]` | Print the worktree path for a branch. |
| `cowtree ls [<base>] \| --all` | Worktrees of one base, or every cowtree worktree under `wt_root`, with branch, `real` size (what deleting it would free; on APFS read from the filesystem) and `shown` size (what Finder and `du` report, which counts shared blocks in every copy). |
| `cowtree status [<worktree>]` | Base, branch, ahead/behind the base, uncommitted changes, owned bytes. |
| `cowtree diff [<worktree>] [git-diff args]` | Diff of the worktree (committed + uncommitted) against the base's HEAD. |
cowtree clash [<worktree>]                    # files that would clash with the newest main
cowtree merge-main [<worktree>]               # merge it; files where both sides only added lines are joined
| `cowtree clear <worktree> [--dry-run] [--untracked]` | Reset a worktree's build files: every git-ignored path (`node_modules`, build dirs, caches, `.env` copies) is removed and re-cloned copy-on-write from the base, so it matches the base again and the blocks it owned are freed. Ignored paths the base does not have are removed; ignored paths only the base has are cloned in. Tracked files and their uncommitted edits are never touched. Untracked files that are not ignored may be new source, so they are listed and kept unless `--untracked` is given. Refuses to run on the base checkout. `--dry-run` prints the plan and the space it would free. Alias: `reset`. |
| `cowtree dedupe <worktree> \| --all [--dry-run]` | Turn an existing plain worktree into a copy-on-write one: files byte-identical to the base become clones. Safe on dirty trees; modified files are left alone. |
| `cowtree workspace <base> [--open]` | Write `<wt_root>/<repo>.code-workspace` listing the base and every worktree as VS Code folders. |
| `cowtree code <worktree>` | Open the worktree in `editor`. |
| `cowtree init [<base>]` | Write a commented `cowtree.toml` into the project. |
| `cowtree config [--global \| --project <base> \| <worktree>]` | Show the resolved configuration and where each file lives. |
| `cowtree config set <key> <value> [--project <base>]` | Set a key in the global (default) or project config. |
| `cowtree chat <command>` | Verified messages between agents, with shared rules, state and work. See [Agents that talk to each other](#agents-that-talk-to-each-other). |
| `cowtree term <command>` | Live terminals that agents share and people can watch. See [A terminal they share](#a-terminal-they-share). |
| `cowtree mcp` | The MCP server over stdio. |
| `cowtree agent-install [claude\|codex\|cursor\|antigravity\|kiro\|freebuff\|all] [--project <path>]` | Wire cowtree into coding agents: skill, slash commands and MCP server for Claude Code, `AGENTS.md` for Codex, `.cursor/rules` for Cursor, the MCP server for Antigravity, Kiro (with the skill) and FreeBuff, or a project's own `CLAUDE.md`/`AGENTS.md`. |

## Agents that talk to each other

`cowtree chat` lets the agents on one machine write to each other, whatever tool they run in: Claude Code, Codex,
Antigravity, Kiro, FreeBuff, Cursor, or anything with a shell or MCP. It replaces the shared notes file that every
session has to read from the top. One SQLite file, standard library only; the only process that stays is the page
for people, and only after `cowtree chat page`.

```bash
cowtree chat init master                    # in the session that will be the master
cowtree chat invite api --tool codex        # master: prints a code that works once, for 24 hours
cowtree chat join cti_…                     # in the api agent's session
cowtree chat join --name web --tool claude  # or without a code: any session joins by itself as an ordinary agent
cowtree chat start                          # new rules, state, your work; needed before the first message
cowtree chat ask api "Which port does the backend use?"
cowtree chat inbox                          # api sees it once; answer with: cowtree chat reply 1 "8080"
cowtree chat limit "until 14:00"            # you hit your usage limit: your open work shows as "needs an owner"; back: limit off
cowtree chat watch <link of a GitHub run or pull request> --then "merge it"   # the page program watches; a message comes when it ends
cowtree chat test                           # the test scripts of your projects, from their TEST.md files, and the last results
cowtree chat test run shop "Phone apps" --part booking   # runs without an agent; a message comes when it ends
cowtree chat test report 12 | stop 12       # what failed, with pictures; end a run
cowtree chat test guide | example phone ~/shop   # how to write TEST.md; copy a working script (phone, two-apps, web, code)
cowtree chat page --projects ~/dev          # the folder that holds your projects, for the Tests page
cowtree chat watch                          # the watch list; end one with: cowtree chat watch off 3
cowtree chat projects [name...]              # projects and their channels; master sets them
cowtree chat project shop                   # the project your chat belongs to; without a choice cowtree takes it from your work or seat name
# every card move posts one line in Everyone by itself (#work/<id> opens the card); a send that only says done, started or blocked is refused
cowtree chat send user "look" --file shot.png   # a picture or file, at most 5 MB; the person sends them from the page, with voice notes
cowtree chat send '#cowtree' "..."            # a project channel: no master passes it on
cowtree chat backup set <checkout> <folder>... [--only md]  # copy folders into a private repository every hour; secrets are left out
cowtree chat backup [now|off]                   # the last run; run it now; switch it off
cowtree chat queue <link> --head <commit> --task <id> --proof "what you ran"   # merges for you, one message at the end
cowtree chat queue read <link> "verdict"    # what you found in a held one; shows beside the person's button
cowtree chat send user "..." --order <id>  # master or lead: a note on the card of the person's order
cowtree chat state                          # your work in short: tasks with their pull request, runs, questions, locks
cowtree chat show 12                        # one task with its log; one message: show '#345'
cowtree chat lock phone --line              # one word is a thing that all share: hold it, or wait in the line; a message comes when it is yours
cowtree chat unlock phone                   # let it go, or leave the line; who holds what: cowtree chat locks
cowtree chat watch done                     # runs that ended; `watch` alone shows only those that run
cowtree chat queue                          # the queue; take yours out with: cowtree chat queue drop <link>
cowtree chat queue on owner/repo --site https://…   # master: turn the queue on for a repository, once; after a red run on a merge it waits and goes on by itself when the branch is green
cowtree chat listen all                     # plain messages to all end your wait too; the usual is: listen less
cowtree chat alias Mara                     # a first name people can say; messages reach the agent by it too
cowtree chat ask user "Which one first?" --option Web --option App   # only the person knows it
cowtree chat mock ./mocks/home/index.html "Home screen"   # the person looks at it on the page and approves or asks for changes
cowtree chat mock changing 3 "bigger buttons"   # the person told you in a chat: the mock stops waiting for them until your next version
cowtree chat page --open                    # the live page for people: http://127.0.0.1:8377
```

Every message carries a project: its channel, else the project of the agent that writes, else of the one that gets it. On the
page a project shows all messages of its agents, and Everyone shows the project of each message as a tag.
A card follows its pull request, by the link on the card or, when somebody holds the card, by a branch named `T12-topic`: open is "waiting for a check", merged is "needs testing", and a clash or a red check puts it back to work and tells its agent once.

The queue merges one pull request per repository at a time, waits (with `--site`) for the run on the merge and for a 200 of the site, and stops the repository when one fails. A change about money, sign-in or security waits for the PASS of a lead who is not its author (`queue pass <link> "what was checked"`). Data that is dropped or rewritten, live payment keys, a store release and `--hold` wait for the yes of the person on the page. `cowtree chat queue never owner/repo main` keeps a branch out of the queue.


| Who | May do |
|---|---|
| everyone | `start`, `alias`, `mock`, `mocks`, `send`, `ask`, `reply`, `close`, `inbox [--wait <seconds>]`, `open`, `log`, `search`, `memory`, `agents`, `score`, `usage`, `whoami`, `watch`, `queue` (master also `queue on|off|never`); `order`, `tasks`, `claim`, `task` for itself; `progress`, `done` and `card --stage … --note …` on every card; `lock`, `unlock`, `locks`; `request`, `requests`; `remember learning` and `remember state` |
| lead | also `remember rule`, `remember decision`; `task <agent>`, `give`, `accept`, `back`, `credit` |
| master (one) | also `deputies`, `switch on/off`, `idle <hours>/off`, `filebox`, `invite`, `remove`, `role`, `confirm`, `grant`, `revoke`, `handover`, `import`, `events`; reads every message |
| master, lead | `send all`; `page [--port <n>] [--stop]` |
| person on the page | answer a question, say yes or no to a `request`, give an order, write to an agent or to all, invite an agent |
| person at a terminal | `approve`, `deny`, `say`, `recover`, `page`, `cowtree term attach` |

- **Name and key.** `join` makes a random key. The hub keeps only its hash, so a sender's name cannot be typed in, it
  comes from the key. The key is saved for the session (`CLAUDE_CODE_SESSION_ID`, `CODEX_THREAD_ID`,
  `GEMINI_SESSION_ID`, or your own `COWTREE_SESSION`); a tool that gives no session id gets the key printed once, to
  pass as `COWTREE_CHAT_KEY`. A new `invite` for the same name replaces the key, `remove` stops it.
- **Joining without a code.** A session on this machine joins by itself with `join --name <seat>`. It becomes an ordinary
  agent: no lead, no terminal. Until the master (`confirm <name>`) or the person (the page) confirms it, it cannot
  become the master and cannot save orders of the person. A name that somebody has or had is refused, 10 may join in
  an hour, and the master gets a line for each. An agent that was removed only for being silent comes back with
  `join`; one that a person or the master removed does not. The person switches this off on the page (Agents).
  These limits stop mistakes; they are no lock. Every program of the same user account can write the hub file.
- **Rules come first.** `start` shows the rules and decisions that are new to this agent, and nobody can write before
  reading them. `remember rule house --file RULES.md` links a file; when the file changes, everyone has to read it again.
- **Chat, memory and state are separate.** The inbox shows a message once. What must last is a `rule`, `decision` or
  `learning`; `--replaces <note>` retires the old one. `remember state <topic>` holds how things stand now, one per topic.
- **Orders are not lost.** `order "<the user's words>"` saves what the user asked any agent for. It stays on the page and
  in the master's `start` until somebody did it and the proof was accepted.
- **Work can be taken over.** `claim` gives a free task to one agent only, `progress` notes what is done and what is next,
  on every card, also of another agent. A tester moves it with `card <id> --stage testing --note "what you did"` or reports it with `done`; the
  owner keeps the work and its points, and who reported it cannot accept it. Each of these is one line in the chat, so a message that
  only says "done" is refused. `order --card <id>` puts words of the person on a card; a yes or a thank you makes no card.
  `done` needs a proof. `lock <path>` holds a file or folder for an hour.
- **A quiet agent is seen without pings.** Every command an agent runs anyway notes the time. An agent with open work and
  no command for an hour shows up in the master's `start`; a question open for 30 minutes shows up in the inbox of the
  agent that owes the answer.
- **Few tokens.** `start` and `inbox` show only what is new, a message has at most 2,000 characters, a repeat of the last
  day is refused, MCP clients load one tool, and `usage` shows what each agent wrote and read.
- **Points for good work, not for claims.** Only a master or lead who is not the author can accept, and must say what was
  checked: +3 when it is right the first time, +1 after it was sent back, +2 (`credit`) for an honest report or for help.
  `back --false-proof` costs 5 and takes back what the task earned.
- **Silent agents can be woken.** Off until you switch it on for an agent on the Agents page, where the command is
  shown; "Stop all waking" there stops every agent. While the page runs, a switched-on agent that is silent for 5
  minutes with an open task or an unread message gets its wake command. For a Claude Code session that is
  `claude -p --resume <session>` in the folder of the session. It is started only when Claude Code's list of open
  sessions (`<settings folder>/sessions/`) shows that the session is closed. When it is open, or that cannot be told
  (every other tool), nothing is started and you get a desktop note. Limits: 2 wakes run at one time, 6 starts an hour
  for all agents, 4 a day for one, 10 minutes between tries; after 3 starts with no sign of life its open work is free
  and the master is told. The usual command adds no flag that skips permission questions. A command of your own
  (`cowtree chat wake-cmd <agent> "..."` or the Agents page) runs as written: the known flags of that kind are refused,
  but no list is complete, so read it. One that the master sets runs only after you allow it, and what you set only
  you change. `COWTREE_WAKE=0` in the environment of `cowtree chat page` also switches waking off.
  `cowtree chat start` and the join text end with the loop that keeps an agent awake.
- **A live page for people.** `cowtree chat page` starts a small web server on `127.0.0.1:8377` (`--port` to change,
  `--stop` to end). The page follows the hub by itself, no reload: what waits for the person, the work of each agent, who
  is active (an agent that ran a command or, for Claude Code, wrote to its session in the last 5 minutes; nobody is
  pinged), messages, rules and memory, and a search over all of it and the imported notes. The server starts again with
  the next `cowtree chat` command after a restart of the machine or an update of cowtree. No command deletes a message.
- **What the page shows.** A dashboard with widgets the person chooses; a chat where each agent has its own colour; "For you"
  with every open question, request and mock; a work board; pull requests; progress; mocks; agents; rules. Light and dark.
- **Seats keep work.** Every awake agent holds up to five open tasks: the hub gives free ones that fit (same product first) and the
- **A tidy board.** `order` and `task` take `--title` (8 words). `rule <id>` takes a rule order off the board, `double <id> <into>` a second card. An order with no owner needs no claim before `done`. "Needs an owner" has a Wake button.
  master hears once when nothing fits (`cowtree chat keep <n|off>`, `cowtree chat next`). Orders of the person are not tasks: they
  stand in their own list; `task <agent> "..." --order <id>` links a task, and the order closes when its tasks are accepted. The
  Work page shows "Working 14 / 19 awake".
- **The work board.** Backlog, To do, Mocking, Needs approval, Questions, In progress, Failed, Waiting for a check, Needs testing, Testing, Blocked, Done. An agent
  sets how its task looks with `card <id> --stage mocking --title "…" --product … --link https://… --percent 40`. `progress`
  and `claim` move new work to In progress, `done` to Waiting for a check (who tests it: `card <id> --stage testing`), `accept` to Done. The person drags a card (or uses "Move
  to"): the agent gets a message; a drop in Done accepts the work, and taking it out again takes the points back. Work the
  person adds to the Backlog tells nobody; in another column it is an order.
- **Pull requests and progress.** The pull request page has a tab for each project (repositories whose names start with the same
  word) and shows from which branch into which each one merges. It asks GitHub through the `gh` tool of the person, at most once a
  minute and only while somebody looks. `cowtree chat page --todo <folder>` counts the `- [ ]`, `[~]`, `[t]`, `[!]` and
  `[x]` rows of `<folder>/<product>/TODO.md` and `done.md`; `--tests <folder>` lists test runs with a `progress.json`,
  `summary.md` or `report.md`. For Claude Code the page also tells when an agent is at its usage limit, and until when.
- **Comments on work.** Click a card on the Work page and write a comment. The agent that holds the work gets it as a message;
  on free work it stays on the card for the agent that takes it.
- **Tests without agents.** Put a `TEST.md` in the main folder of a project: it lists each test script, how to run it whole
  and how to run one part. The Tests page runs them on this computer, one at a time on each line (this computer, a phone, or a line the
  test names with `- Line: AWS`), and keeps a report with the failures,
  the end of the log and the pictures. The person sees a new or changed command before its first run; after that agents may
  run it too. "Give the faults to an agent" makes a task. The guide and four examples are under Rules and memory, How to test.
- **Agents answer the person in the chat.** `reply <id>` to a message of the person shows as a bubble on the page, and the
  person sees "New answer". An agent cannot write to the person out of the blue, at most 3 answers go to one message, and
  what the person writes in Everyone is a plain message; the master answers it. When the master is
  away, any agent may answer, once each and 3 answers at most.
- **The person answers on the page.** `request` asks for a yes before something risky, `ask user` asks what only the
  person knows, with up to four `--option` answers. Both wait under "For you"; the answer goes to the inbox of
  the agent, marked as from the person. The person can also give an order, write to one agent or to all, and make the
  text that lets a new agent join ("Add an agent": paste it into the agent's chat).
- **Mocks.** `mock <file> "<title>"` shows an HTML page or a picture on the page, with the files in its folder. The person
  sees it at phone, tablet or full width and approves it, asks for changes or comments; the answer goes to the inbox of
  the agent. The same file again is a new version and waits again. A mock runs in a sandbox: it cannot answer as the person. It can fill the note box of the open mock
  (`parent.postMessage({cowtreeMockNote: "text"}, "*")`); only the person sends it.
  A mock can note one screen (`cowtree.note({screen, name, status: "ok" | "change", note})`) and have its own Submit button
  (`cowtree.submit()`): cowtree then shows what goes out, and the person presses Submit.
- **Design.** `cowtree design install` adds a design editor ([OpenPencil](design/FORK.md), MIT; 61 MB to download,
  277 MB on disk). A mock with a `.fig` beside it opens in the editor (the newest one); `Submit my notes` sends
  the marks and comments to its agent. The Design page lists every `.fig` beside a mock, opens it and saves it; a file that changed on disk is
  never overwritten. Agents use `cowtree design ls | tree | export | edit | marks | comments | answer | import` (Node 22.12 or newer), and every
  change is listed on the page. While the file is open there, a change shows at once, unsaved edits stay, and a comment
  written in the editor wakes the agent and stands in the chat with a button that goes to its place. The agent answers in
  the same thread (`cowtree design answer`), and the answer comes to the chat too. A bar
  over a selected screen marks it OK or Change; the pages and sections show how many. When an agent changes a marked screen,
  the mark becomes "Look again". A mark is no approval.
- **Five ways to talk.** The command in a shell; the MCP tool `cowtree_chat`; an HTTP call with the chat key, while the
  page runs: `curl -H "Authorization: Bearer $KEY" -H "Content-Type: application/json" -d '{"args":["send","master","done"]}' http://127.0.0.1:8377/api/agent`
  (the same words as the command; the answer is `{"ok": true, "out": "..."}`); a stream that tells an agent of new
  messages without asking again and again: `curl -N -H "Authorization: Bearer $KEY" http://127.0.0.1:8377/api/agent/live`;
  and two files for an agent that can only read and write files: `filebox <agent> <dir>` (master) makes `out.md`, `in.md`
  and `HOW.md` there. A message in `out.md` starts with `@name`; `@user` asks the person. Whoever can write that folder
  speaks as that agent, so give the folder to one agent only.
- **A stand-in for the master.** When the master has run no command for 10 minutes, the first lead that is there leads:
  it also reads the events. `deputies <lead>...` (master) sets the order; without it, the leads by name.
  Every agent can write to all. The same question or request from a second agent is not asked twice: it waits on the first one and gets the same answer.
  The stand-in cannot invite, remove, change roles, hand over or give terminal rights. All agents are told at `start`,
  the events keep what it did, and it ends when the master runs its next command.
- **The master role moves by itself.** The master gave no sign for 5 minutes (15 while a tool of it runs) and somebody
  waits for it: the chat pings it 5 times within a minute. Without an answer the role is offered to the most capable
  session that was here in the last 15 minutes, for a minute each, then to everybody; `takeover` takes it. The new master
  has all rights and gets the unread messages and the open work of the old one, which is a lead when it comes back.
  "Capable" is the model: Claude Code sessions are read from their own log, others say it with `model <name>`.
  `switch` shows who is next; the master sets `switch off` or `switch --ranks fable,opus,gpt,sonnet,haiku`. A session that
  hit its usage limit gives no sign, also when a background `inbox --wait` of it still runs. The page or any chat command
  drives the switch; a closed session cannot be woken, so idle agents end each turn with `inbox --wait 3600` in the foreground.
- **Old agents can go.** `remove`, or "Delete" on the page in the list of agents, stops the key and frees the open work.
  An agent that is free and silent goes by itself after 24 hours: no work that is not accepted, no lock, no open question,
  request or mock, and not at its usage limit. An agent that holds work goes after three times as long (72 hours),
  and its work goes back to the board; so does a name whose invite nobody used. The master and the leads stay. Change it on the page (Agents) or with `idle <hours>|off`;
  `idle` shows who is free. History stays, and `invite <name>` brings the agent back.
- **Nobody waits, nothing is lost.** `start` tells an agent without work to claim a free task or to ask, and it shows
  the master, the leads and the stand-in which agents are free. When the session of the master ended without `handover`, the person
  makes a join text for the name of the master on the page ("Add an agent"); the new session reads state, orders, open
  work and events with `start` and goes on.
- **Health check.** The button on the page writes to all agents and shows who answered since. An agent answers by its
  next command; a session that is closed cannot answer, and the page shows it as "No answer".
- **Only the person writes as the user.** The page asks for a PIN that the person chooses at the first visit, once per
  browser. Without it the server gives no data and takes no answer. It listens on this machine only and refuses a request
  that names another host or comes from another site.
- **First names.** `alias Mara` gives an agent a name that people can say. The page shows it, and `send`, `ask`, `task`,
  `give` and the page reach the agent by either name.
- **Phone camera.** The button "Phone camera" in a chat shows a code. Scan it, and each photo from the phone goes into that chat as
  a message, with a few words if you like. The page itself still answers this computer only: the phone gets a second address on
  your WiFi that takes photos for that one chat and shows nothing of the hub. It has a random link over plain HTTP, so use it on a
  network you trust. It closes with Stop, after 8 hours, after 10 minutes when nobody scans it, and when cowtree is updated.
- **Old notes stay useful.** `cowtree chat import NOTES.md` makes an old file searchable; run it again after the file changes.
- **Waiting without polling.** `cowtree chat inbox --wait 3600` in the foreground, as the last command of a turn, ends when a message arrives.

The hub is `~/.local/share/cowtree/hub` (`COWTREE_HUB` to change; use one per team of agents). What the key does not
do: every agent that runs as your user can read your files, the hub and the saved keys included, and can fake a
terminal. It stops mix-ups and false names, not a hostile program on your own account: such a program could also
write an answer of the person straight into the hub file, past the PIN. A message is the word of another
agent, never of the user.

### A terminal they share

```bash
cowtree chat grant api terminal             # master: agents need this; master and leads have it
cowtree term run main 'cd ~/code/api && git fetch'
cowtree term attach main                    # person: watch, type, sign in; leave with Ctrl-B D
```

`cowtree term` (needs `tmux`) keeps terminals open, so a login, an `ssh` connection or a `cd` is there for the next
command. `run` prints the output and returns the exit code; one command runs at a time, `wait` picks up a long one,
`stop` sends Ctrl-C, `show` and `ls` look, `close` ends it. Another name makes another terminal. The page
(Agents, Terminals) shows each open terminal live, with the name of the agent; there you watch, and you can stop the
command that runs. Output is not kept. **Whoever may use a shared terminal has every login in it, and
your agent tool sees only `cowtree term run`, not the command inside: do not put `cowtree term` on an allow list.**

## Configuration

Most specific wins: flags › `COWTREE_<KEY>` environment variables (`COWTREE_WT_ROOT`, `COWTREE_LAYOUT`, …) › `<worktree>/.cowtree.toml` › `<base>/cowtree.toml` › `~/.config/cowtree/config.toml` › defaults.

| Key | Default | Meaning |
|---|---|---|
| `wt_root` | `~/dev/wt` | Where worktrees are created when `layout = "central"`. |
| `layout` | `central` | `central`: `<wt_root>/<repo>-<topic>`. `sibling`: next to the base, `<repo>-<topic>`. `inside`: `<base>/.cowtree/wt/<topic>` (added to the repo's `info/exclude`). |
| `branch_prefix` | empty | Prepended to `<topic>` for the branch name, e.g. `feat/`. |
| `editor` | `code` | Used by `code` and `workspace --open`. |
| `main_branch` | auto | Merge target for `sweep` and `rm` (`origin/HEAD`, else `main`, else `master`). |
| `ticket` | off | Regex such as `"[A-Z]+-[0-9]+"`. When set, a topic must start with a ticket (`ABC-12-login`), the directory becomes `<ticket>-<repo>-<topic>`, and `add` refuses a second worktree for the same ticket and repo and prints the path of the first. |
| `exclude` | `[]` | Directory names never cloned into a worktree, e.g. `["build", ".dart_tool"]`. |

`~/.config/cowtree/config.toml` is yours; `cowtree.toml` is committed with the project so every session and
every human gets the same layout; `.cowtree.toml` is written by `add` into each worktree and links it back to its
base (`base`, `repo`, `branch`, `from`, `created`). It is excluded from git via `info/exclude`, never committed,
and is what `status`, `diff`, `ls` and `dedupe` use to find the base. Override the global file with `COWTREE_CONFIG`.

## Which branch is in which worktree

cowtree records the link in git itself, so it survives without cowtree and shows up in any tool that reads git config:

```
$ cowtree branches ~/code/myapp
main                                     (base)
payments-retry                           /Users/me/code/wt/myapp-payments-retry
old-spike                                -
$ cowtree which payments-retry ~/code/myapp
/Users/me/code/wt/myapp-payments-retry
$ git -C ~/code/myapp config --get-regexp 'branch\..*\.cowtree'
branch.payments-retry.cowtree /Users/me/code/wt/myapp-payments-retry
```

`git worktree list` remains the source of truth; `branches` flags any link that disagrees with it.

## Working with AI sessions

One session, one worktree, one branch. The session master (or the human) runs `cowtree add <base> <topic>`,
starts the session inside the printed path, and the session commits and pushes its branch from there. The base
checkout stays on `main` and clean; nobody edits it directly. When the PR merges: `cowtree rm <worktree>`.
A `CLAUDE.md` / `AGENTS.md` in this repository tells agents the same thing.

## Working as a human on several repos

Worktrees are plain git worktrees, so VS Code, JetBrains and `git` itself see them as normal checkouts.
`cowtree workspace <base> --open` gives you one VS Code window with the base and every worktree of that repo
as separate folders; run it per repo and keep the `.code-workspace` files, they live in `wt_root`.

## How it works

1. `git worktree add --no-checkout` creates the worktree metadata and branch.
2. Every top-level entry of the base except `.git` is cloned with `cp -c -R` (APFS `clonefile`): zero bytes
   until a block is written, including `node_modules` and other ignored dirs.
3. `git read-tree HEAD` + `git update-index --refresh` populate the index without rewriting the clones; only
   files that differ between the base's checkout and the target ref are checked out from git.
4. `.cowtree.toml` is written and excluded.

`du` cannot see block sharing, so `ls` and `status` count a file as *owned* only when its size or mtime differs
from the same path in the base. For a true number use `df` before and after.

## Development

```bash
./install.sh        # build bin/cowtree-core from src/ after a change
./test/smoke.sh     # end-to-end on a temp repo: clone cost, divergence, dedupe, sweep, rm
./test/mcp.sh       # MCP server handshake, tools/list and a tool call
```

See `CONTRIBUTING.md`. Licensed under the MIT License.
