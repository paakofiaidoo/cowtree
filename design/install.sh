#!/usr/bin/env bash
# cowtree design install [bundle.tar.gz]: unpacks the editor beside cowtree, only when its checksum is the pinned one.
set -euo pipefail
HERE=$(cd "$(dirname "$0")" && pwd)
. "$HERE/VERSION"
name="design-bundle-$TAG-$BUNDLE.tar.gz"
want=$(cut -d' ' -f1 "$HERE/SHA256")
dest="$HERE/../design-bundle"
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
file=${1:-}
if [ -z "$file" ]; then
  file="$tmp/$name"
  curl -fsSL -o "$file" "https://github.com/paakofiaidoo/cowtree/releases/download/design-$TAG-$BUNDLE/$name" || { echo "cowtree design: the download failed" >&2; exit 1; }
fi
[ -f "$file" ] && [ "$(shasum -a 256 "$file" | cut -d' ' -f1)" = "$want" ] || { echo "cowtree design: $file does not match its sha256; nothing was installed" >&2; exit 1; }
mkdir "$tmp/new"
tar -xzf "$file" -C "$tmp/new"
rm -rf "$dest" && mv "$tmp/new" "$dest"
echo "installed the design editor $TAG in $(cd "$dest" && pwd)"
command -v node >/dev/null && node -e 'const [a,b]=process.versions.node.split(".").map(Number);process.exit(a>22||a===22&&b>=12?0:1)' || echo "note: the design commands for agents need Node 22.12 or newer"
