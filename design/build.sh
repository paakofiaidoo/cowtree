#!/usr/bin/env bash
# Builds design-bundle-<version>.tar.gz: the editor, the headless tool and the licences. Needs git, node 22.12 and npm.
set -euo pipefail
HERE=$(cd "$(dirname "$0")" && pwd)
. "$HERE/VERSION"
WORK=${1:-$(mktemp -d)}
mkdir -p "$WORK/npm" "$WORK/out" "$WORK/bun"
[ -d "$WORK/op" ] || git clone -q --depth 1 --branch "$TAG" https://github.com/open-pencil/open-pencil "$WORK/op"
[ "$(git -C "$WORK/op" rev-parse HEAD)" = "$COMMIT" ] || { echo "the tag $TAG is not at $COMMIT" >&2; exit 1; }
npm install --prefix "$WORK/bun" "bun@$BUN" --no-audit --no-fund >/dev/null
export PATH="$WORK/bun/node_modules/.bin:$PATH"
cd "$WORK/op"
bun install --frozen-lockfile
# the published builds of the packages, so no Rust or WASM tools are needed
for p in packages/*/package.json; do
  name=$(node -p "const j=require('./$p'); j.private ? '' : j.name")
  [[ $name == @open-pencil/* ]] || continue
  f=$(cd "$WORK/npm" && npm pack "$name@${TAG#v}" --silent)
  rm -rf "$WORK/npm/package" && tar -xzf "$WORK/npm/$f" -C "$WORK/npm"
  for sub in dist wasm; do
    if [ -d "$WORK/npm/package/$sub" ]; then rm -rf "${p%/*}/$sub" && cp -R "$WORK/npm/package/$sub" "${p%/*}/$sub"; fi
  done
done
git checkout -q -- src packages/core/src
mkdir -p src/app/cowtree && cp "$HERE/patch/cowtree.ts" src/app/cowtree/design.ts && cp "$HERE"/patch/{marks.ts,play.ts,ScreenPlayer.vue,MarkButtons.vue,ScreenBar.vue,ScreenHistory.vue,MarkCounts.vue} src/app/cowtree/
# one line in boot.ts; the build stops when its place is gone
node -e 'const fs=require("fs"),f="src/boot.ts",at="  // Component errors after boot";let s=fs.readFileSync(f,"utf8");if(!s.includes("openFromCowtree")){if(!s.includes(at))throw new Error("boot.ts changed: see design/FORK.md");fs.writeFileSync(f,s.replace(at,"  void import(\"@/app/cowtree/design\").then((m) => m.openFromCowtree())\n"+at))}'
node "$HERE/patch/trim.mjs"
cp "$HERE/fonts/Outfit.woff2" public/
cp "$HERE/fonts/OFL.txt" public/Outfit-OFL.txt
VITE_OPENPENCIL_CLOUD=off bun x vite build
rm -rf "$WORK/out" && mkdir -p "$WORK/out/tool"
cp -R dist "$WORK/out/editor"
rm -f "$WORK/out/editor/sw.js"
cp "$HERE/tool/package.json" "$HERE/tool/package-lock.json" "$WORK/out/tool/"
(cd "$WORK/out/tool" && npm ci --omit=optional --omit=peer --ignore-scripts --no-audit --no-fund >/dev/null)
cp "$HERE/LICENSE-OpenPencil" "$HERE/VERSION" "$WORK/out/"
file="$HERE/design-bundle-$TAG-$BUNDLE.tar.gz"
tar -czf "$file" -C "$WORK/out" editor tool LICENSE-OpenPencil VERSION
shasum -a 256 "$file"
