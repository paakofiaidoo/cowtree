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

Requirements: git ≥ 2.31, python3, bash ≥ 3.2, and a filesystem with file cloning: APFS on macOS (clonefile) or
btrfs / XFS / bcachefs on Linux (reflink, via `cp --reflink` and the `FICLONE` ioctl; written, not yet exercised on
a Linux box). Elsewhere cowtree still works but falls back to a plain copy and says so.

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

- **Claude Code**: the repo is a plugin. `/plugin marketplace add paakofiaidoo/cowtree` then `/plugin install cowtree`,
  or `cowtree agent-install claude`, which links the skill into `~/.claude/skills`, the slash commands
  `/cowtree-add`, `/cowtree-status`, `/cowtree-clear`, `/cowtree-sweep` into `~/.claude/commands`, and registers the MCP server.
- **MCP** (any MCP client: Codex, Cursor, Windsurf, Zed, Cline): `python3 <cowtree>/lib/mcp_server.py` over stdio,
  standard library only. Tools: `cowtree_add`, `cowtree_rm`, `cowtree_ls`, `cowtree_status`, `cowtree_diff`,
  `cowtree_branches`, `cowtree_which`, `cowtree_adopt`, `cowtree_clear`, `cowtree_sweep`, `cowtree_config`.
  ```json
  { "mcpServers": { "cowtree": { "command": "python3", "args": ["/Users/me/.cowtree/lib/mcp_server.py"] } } }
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
| `cowtree clear <worktree> [--dry-run] [--untracked]` | Reset a worktree's build files: every git-ignored path (`node_modules`, build dirs, caches, `.env` copies) is removed and re-cloned copy-on-write from the base, so it matches the base again and the blocks it owned are freed. Ignored paths the base does not have are removed; ignored paths only the base has are cloned in. Tracked files and their uncommitted edits are never touched. Untracked files that are not ignored may be new source, so they are listed and kept unless `--untracked` is given. Refuses to run on the base checkout. `--dry-run` prints the plan and the space it would free. Alias: `reset`. |
| `cowtree dedupe <worktree> \| --all [--dry-run]` | Turn an existing plain worktree into a copy-on-write one: files byte-identical to the base become clones. Safe on dirty trees; modified files are left alone. |
| `cowtree workspace <base> [--open]` | Write `<wt_root>/<repo>.code-workspace` listing the base and every worktree as VS Code folders. |
| `cowtree code <worktree>` | Open the worktree in `editor`. |
| `cowtree init [<base>]` | Write a commented `cowtree.toml` into the project. |
| `cowtree config [--global \| --project <base> \| <worktree>]` | Show the resolved configuration and where each file lives. |
| `cowtree config set <key> <value> [--project <base>]` | Set a key in the global (default) or project config. |
| `cowtree agent-install [claude\|codex\|cursor\|all] [--project <path>]` | Wire cowtree into coding agents: skill, slash commands and MCP server for Claude Code, `AGENTS.md` for Codex, `.cursor/rules` for Cursor, or a project's own `CLAUDE.md`/`AGENTS.md`. |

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
./test/smoke.sh     # end-to-end on a temp repo: clone cost, divergence, dedupe, sweep, rm
./test/mcp.sh       # MCP server handshake, tools/list and a tool call
```

See `CONTRIBUTING.md`. Licensed under the MIT License.
