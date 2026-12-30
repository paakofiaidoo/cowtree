#!/usr/bin/env bash
# The page in a real Chrome: a mock opens, with and without notes, and an open page survives an update. Skips where there is no Chrome.
set -euo pipefail
HERE="$(cd "$(dirname "$0")" && pwd)"; 
for c in "${CHROME:-}" "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome" "$(command -v google-chrome || true)" "$(command -v chromium || true)"; do [ -x "$c" ] && break; done
[ -x "$c" ] && command -v node >/dev/null || { echo "page test skipped: no Chrome or node"; exit 0; }
T=$(mktemp -d); export COWTREE_PHONE_HOST=127.0.0.1 COWTREE_HUB="$T/hub" COWTREE_DESIGN="$T/design" COWTREE_WAKE=0
unset CLAUDE_CODE_SESSION_ID CODEX_THREAD_ID GEMINI_SESSION_ID COWTREE_CHAT_KEY COWTREE_SESSION
as() { local s=$1; shift; COWTREE_SESSION=$s "$CT" chat "$@"; }
trap 'as M page --stop >/dev/null 2>&1 || true; rm -rf "$T" 2>/dev/null || true' EXIT
PORT=$(python3 -c "import socket; s=socket.socket(); s.bind(('127.0.0.1',0)); print(s.getsockname()[1])")
# a copy of the program, so that the test can update it
mkdir "$T/prog"; cp -R "$HERE/../bin" "$HERE/../lib" "$T/prog/"; CT="$T/prog/bin/cowtree"
as M init boss >/dev/null; as A join "$(as M invite alice | grep -oE 'cti_[0-9a-f]+')" >/dev/null; as A start >/dev/null
mkdir "$T/m"
for n in First Second Third; do
  mkdir "$T/m/$n"; echo "<h1>$n</h1><button onclick=\"cowtree.note({screen:'home',name:'Home',status:'ok',note:'kept words'})\">OK</button><textarea style=\"position:fixed;left:0;top:100px;width:300px;height:60px\" oninput=\"clearTimeout(window.t);window.t=setTimeout(()=>cowtree.note({screen:'pay',name:'Pay',status:'change',note:this.value}),400)\"></textarea><button style=\"position:fixed;left:0;top:200px;width:200px;height:40px\" onclick=\"cowtree.note({screen:'pay',name:'Pay',status:'change',note:''})\">Change</button><button style=\"position:fixed;left:0;top:260px;width:200px;height:40px\" onclick=\"cowtree.submit()\">Submit</button>" >"$T/m/$n/index.html"
  as A mock "$T/m/$n/index.html" "$n" >/dev/null
done
as M projects shop "Lykafrica gateway" >/dev/null
as M page --port "$PORT" >/dev/null
CT="$CT" node "$HERE/page.mjs" "$c" "http://127.0.0.1:$PORT" "$T/chrome"
said=$(as A inbox); grep -qF -- "- Pay: the last letters" <<<"$said" || { echo "FAIL the last typed letters are not in the chat: $said"; exit 1; }
grep -qF -- "- Pay: the last letters and more" <<<"$said" || { echo "FAIL Submit in the mock did not send: $said"; exit 1; }

# an update of the program: the old one ends and the page is back without any command
U="http://127.0.0.1:$PORT"; curl -sS -m 10 -c "$T/jar" -H "Origin: $U" -H 'Content-Type: application/json' -d '{"pin":"4321"}' "$U/api/pin" >/dev/null
mkdir -p "$T/design/editor"; echo editor >"$T/design/editor/index.html"; echo old >"$T/m/First/a.fig"
fig=$(python3 -c 'import os,sys;print(os.path.realpath(sys.argv[1]))' "$T/m/First/a.fig")
ED=$(curl -sS -m 10 -b "$T/jar" -H "Origin: $U" -H 'Content-Type: application/json' -d "{\"path\":\"$fig\"}" "$U/api/design/open" | grep -oE 'http[^"]+'); [ -n "$ED" ] || { echo "FAIL no editor"; exit 1; }
curl -sN -m 50 -b "$T/jar" "$U/api/live" >/dev/null 2>&1 & live=$!
sleep 1; cp "$T/prog/bin/cowtree-core" "$T/prog/new"; mv -f "$T/prog/new" "$T/prog/bin/cowtree-core"
SECONDS=0; wait $live || true; [ $SECONDS -lt 45 ] || { echo "FAIL the old page runs on after an update"; exit 1; }
for i in $(seq 50); do [ "$(curl -s -m 2 -o /dev/null -w '%{http_code}' "$U/")" = 200 ] && break; [ "$i" -lt 50 ] || { echo "FAIL the page does not come back after an update"; exit 1; }; sleep 0.1; done
for i in $(seq 20); do [ "$(curl -s -m 5 "${ED%%/\?*}/file/${ED##*=}")" = old ] && { echo "the page is back after an update, and the open editor keeps its file"; exit 0; }; sleep 0.2; done
echo "FAIL the open editor lost its file in the update"; exit 1
