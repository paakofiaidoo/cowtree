#!/usr/bin/env bash
# The page in a real Chrome: a mock opens, with and without notes, and an open page survives an update. Skips where there is no Chrome.
set -euo pipefail
HERE="$(cd "$(dirname "$0")" && pwd)"; CT="$HERE/../bin/cowtree"
for c in "${CHROME:-}" "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome" "$(command -v google-chrome || true)" "$(command -v chromium || true)"; do [ -x "$c" ] && break; done
[ -x "$c" ] && command -v node >/dev/null || { echo "page test skipped: no Chrome or node"; exit 0; }
T=$(mktemp -d); export COWTREE_HUB="$T/hub" COWTREE_DESIGN="$T/design" COWTREE_WAKE=0
unset CLAUDE_CODE_SESSION_ID CODEX_THREAD_ID GEMINI_SESSION_ID COWTREE_CHAT_KEY COWTREE_SESSION
as() { local s=$1; shift; COWTREE_SESSION=$s "$CT" chat "$@"; }
trap 'as M page --stop >/dev/null 2>&1 || true; rm -rf "$T" 2>/dev/null || true' EXIT
PORT=$(python3 -c "import socket; s=socket.socket(); s.bind(('127.0.0.1',0)); print(s.getsockname()[1])")
as M init boss >/dev/null; as A join "$(as M invite alice | grep -oE 'cti_[0-9a-f]+')" >/dev/null; as A start >/dev/null
mkdir "$T/m"
for n in First Second Third; do
  mkdir "$T/m/$n"; echo "<h1>$n</h1><button onclick=\"cowtree.note({screen:'home',name:'Home',status:'ok',note:'kept words'})\">OK</button>" >"$T/m/$n/index.html"
  as A mock "$T/m/$n/index.html" "$n" >/dev/null
done
as M page --port "$PORT" >/dev/null
CT="$CT" node "$HERE/page.mjs" "$c" "http://127.0.0.1:$PORT" "$T/chrome"
