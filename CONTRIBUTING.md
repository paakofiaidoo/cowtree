# Contributing

Issues and pull requests are welcome.

- **Bugs**: open an issue with the command you ran, `cowtree config` output, `git --version`, macOS version and
  the filesystem (`diskutil info / | grep Personality`).
- **Changes**: fork, branch, run `./test/smoke.sh`, open a PR. CI builds with cargo and runs all the tests on a macOS runner.
  Keep `bin/cowtree` bash 3.2 compatible. The rest is
  Rust in `src/`: build with `./install.sh`, keep `cargo clippy -- -D warnings` clean, add no dependency without need. New commands and config keys need
  a row in `README.md`.
- **The page** (`ui/`, React): `./install.sh` builds it with npm and puts it into the program. `COWTREE_UI=0 ./install.sh`
  serves the old page, `lib/web.html`. A program built by hand holds the page only when `ui/dist` is there.
- **Scope**: cowtree is a thin layer over `git worktree` and `clonefile`. `cowtree chat` adds messages
  between agents in one SQLite file. Features that need a daemon, a virtual filesystem or a server belong in another project.
- **Linux / other filesystems**: the fallback is a plain copy today. A reflink (`cp --reflink`, btrfs/XFS) or
  overlayfs backend is the most wanted contribution; see the open issues.

By contributing you agree your work is released under the MIT License.
