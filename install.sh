#!/usr/bin/env bash
# Installs cowtree. Works from a clone (./install.sh) or via
#   curl -fsSL https://raw.githubusercontent.com/paakofiaidoo/cowtree/main/install.sh | bash
set -euo pipefail
PREFIX=${PREFIX:-$HOME}
COWTREE_HOME=${COWTREE_HOME:-$HOME/.cowtree}
CFG="${XDG_CONFIG_HOME:-$HOME/.config}/cowtree/config.toml"
SRC=$(cd "$(dirname "${BASH_SOURCE[0]:-$0}")" 2>/dev/null && pwd || true)
if [ -z "$SRC" ] || [ ! -x "$SRC/bin/cowtree" ]; then
  if [ -d "$COWTREE_HOME/.git" ]; then git -C "$COWTREE_HOME" pull -q --ff-only; else git clone -q https://github.com/paakofiaidoo/cowtree.git "$COWTREE_HOME"; fi
  SRC=$COWTREE_HOME
fi
# the program: built here when cargo is there, else the file of the release
VERSION=$(sed -n 's/^VERSION=//p' "$SRC/bin/cowtree")
CORE="$SRC/bin/cowtree-core"
NEW="$CORE.new.$$"
trap 'rm -f "$NEW" "$NEW.sha256"' EXIT
CARGO=$(command -v cargo || true)
[ -n "$CARGO" ] || [ ! -x "$HOME/.cargo/bin/cargo" ] || CARGO="$HOME/.cargo/bin/cargo"
no_program() {
  echo "cowtree: $1" >&2
  echo "install Rust (https://rustup.rs, or: brew install rustup && rustup-init), then run ./install.sh again" >&2
  exit 1
}
# the page: built when npm is there; without npm the release file, which holds the page
PAGE=
if [ "${COWTREE_UI:-1}" = 0 ]; then PAGE=old; elif [ -n "$CARGO" ] && command -v npm >/dev/null; then
  (cd "$SRC/ui" && npm ci --no-audit --no-fund --loglevel=error && npm run build --silent)
  export COWTREE_UI=1
  PAGE=new
fi
if [ -n "$CARGO" ] && [ -n "$PAGE" ]; then
  PATH="$(dirname "$CARGO"):$PATH" "$CARGO" build --release --locked --manifest-path "$SRC/Cargo.toml" --target-dir "$SRC/target"
  cp "$SRC/target/release/cowtree-core" "$NEW"
else
  case "$(uname -s)-$(uname -m)" in
    Darwin-arm64) asset=cowtree-core-macos-arm64 ;;
    Darwin-x86_64) asset=cowtree-core-macos-x86_64 ;;
    *) no_program "no release file for $(uname -s) $(uname -m)" ;;
  esac
  url="https://github.com/paakofiaidoo/cowtree/releases/download/v$VERSION/$asset"
  { curl -fsSL -o "$NEW" "$url" && curl -fsSL -o "$NEW.sha256" "$url.sha256"; } || no_program "could not download $url (or install npm, and the page is built here)"
  [ "$(shasum -a 256 "$NEW" | cut -d' ' -f1)" = "$(cut -d' ' -f1 "$NEW.sha256")" ] || no_program "$asset does not match its sha256"
  chmod +x "$NEW"
fi
# a new file under the old name, so a running program is not damaged
mv -f "$NEW" "$CORE"
mkdir -p "$PREFIX/bin"
ln -sfn "$SRC/bin/cowtree" "$PREFIX/bin/cowtree"
if [ ! -f "$CFG" ]; then
  mkdir -p "$(dirname "$CFG")"
  cat > "$CFG" <<TOML
# cowtree global config. Project cowtree.toml, COWTREE_<KEY> env and flags override these.
wt_root = "~/dev/wt"
layout = "central"
editor = "code"
# exclude = ["build", ".dart_tool"]
TOML
  echo "wrote $CFG"
fi
echo "installed $PREFIX/bin/cowtree -> $SRC ($("$SRC/bin/cowtree" version))"
case ":$PATH:" in *":$PREFIX/bin:"*) ;; *) echo "add $PREFIX/bin to your PATH" ;; esac
command -v tmux >/dev/null || echo "note: cowtree term needs tmux (brew install tmux)"
[ "$(uname)" = Darwin ] || echo "note: needs APFS (macOS) or a reflink filesystem (btrfs/XFS) for zero-cost clones"
if [ "${COWTREE_AGENTS:-1}" != 0 ]; then "$SRC/bin/cowtree" agent-install all; fi
