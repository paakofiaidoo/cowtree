#!/usr/bin/env bash
# The camera of a phone: a link that takes photos for one chat, and nothing else.
set -euo pipefail
CT="$(cd "$(dirname "$0")" && pwd)/../bin/cowtree"; T=$(mktemp -d)
export COWTREE_HUB="$T/hub" COWTREE_WAKE=0 COWTREE_PHONE_HOST=127.0.0.1
unset CLAUDE_CODE_SESSION_ID CODEX_THREAD_ID GEMINI_SESSION_ID COWTREE_CHAT_KEY COWTREE_SESSION
as() { local s=$1; shift; COWTREE_SESSION=$s "$CT" chat "$@"; }
trap 'as M page --stop >/dev/null 2>&1 || true; rm -rf "$T" 2>/dev/null || true' EXIT
n=0; is() { n=$((n + 1)); [ "$1" = "$2" ] || { echo "FAIL $3: got '$1', want '$2'"; exit 1; }; }
has() { n=$((n + 1)); grep -qF -- "$2" <<<"$1" || { echo "FAIL $3: no '$2' in: $1"; exit 1; }; }
PORT=$(python3 -c "import socket; s=socket.socket(); s.bind(('127.0.0.1',0)); print(s.getsockname()[1])"); U="http://127.0.0.1:$PORT"
as M init boss >/dev/null; as A join "$(as M invite alice | grep -oE 'cti_[0-9a-f]+')" >/dev/null; as A start >/dev/null; as M projects shop >/dev/null
as M page --port "$PORT" >/dev/null
hub() { curl -sS -m 10 -b "$T/jar" -c "$T/jar" -H "Origin: $U" -H 'Content-Type: application/json' -d "$2" "$U/api/$1"; }
state() { curl -sS -m 10 -b "$T/jar" "$U/api/state" | python3 -c "import json,sys; print(json.load(sys.stdin).get('phone'))"; }
link() { python3 -c "import json,sys; print(json.load(sys.stdin)['code']['url'])"; }
photo() { local l=$1 f=$2; shift 2; curl -sS -m 10 -o "$T/said" -w '%{http_code}' -H "Origin: ${l%/*}" -H 'Content-Type: application/octet-stream' "$@" --data-binary "@$f" "$l"; }
printf '\377\330\377\340 a photo' >"$T/a.jpg"; echo '<script>1</script>' >"$T/a.html"; head -c 6000000 /dev/zero >"$T/big"

is "$(curl -sS -m 10 -o /dev/null -w '%{http_code}' -H "Origin: $U" -H 'Content-Type: application/json' -d '{"what":"open","room":"alice"}' "$U/api/phone")" 401 "no link without the PIN"
hub pin '{"pin":"4321"}' >/dev/null
has "$(hub phone '{"what":"open","room":"nobody"}')" "no agent nobody" "a chat that is not there"
L=$(hub phone '{"what":"open","room":"alice"}' | link); P=${L%/*}
is "$(hub phone '{"what":"open","room":"alice"}' | link)" "$L" "the same code again"
is "$(state)" "{'room': 'alice', 'seen': False, 'sent': 0}" "open, not scanned"

# only the link answers, and it answers nothing of the hub
for path in / /api/state /api/me /wrong "/${L##*/}/" "/${L##*/}?x"; do is "$(curl -sS -m 10 -b "$T/jar" -o /dev/null -w '%{http_code}' "$P$path")" 404 "the phone address gives $path"; done
is "$(photo "$P/wrong" "$T/a.jpg")" 404 "a photo without the link"
is "$(curl -sS -m 10 -o /dev/null -w '%{http_code}' -H 'Host: evil.example' "$L")" 403 "another host name"
is "$(state)" "{'room': 'alice', 'seen': False, 'sent': 0}" "nothing of that counts"

has "$(curl -sS -m 10 "$L")" "Photos to alice" "the page of the phone"
is "$(state)" "{'room': 'alice', 'seen': True, 'sent': 0}" "scanned"
is "$(photo "$L" "$T/a.jpg" -H 'X-Note: Leak%20sensor%0A%5Bfile%5D%20x')" 200 "a photo"
in=$(as A inbox); has "$in" "Leak sensor" "the note reaches the agent"; has "$in" "[file] Photo" "the photo reaches the agent"
cmp -s "$(grep -oE '/[^ ]+\.jpg' <<<"$in" | head -1)" "$T/a.jpg" || { echo "FAIL the photo changed"; exit 1; }
is "$(photo "$L" "$T/a.html")" 400 "a page is no photo"
is "$(photo "$L" "$T/big")" 413 "a photo over 5 MB"
is "$(curl -sS -m 10 -o /dev/null -w '%{http_code}' -H 'Origin: http://evil.example' -H 'Content-Type: application/octet-stream' --data-binary "@$T/a.jpg" "$L")" 403 "a photo from another site"
is "$(find "$T/hub/files" -type f | wc -l | tr -d ' ')" 1 "nothing else is kept"

# a project channel, and the old link ends
N=$(hub phone '{"what":"open","room":"#shop"}' | link)
is "$(curl -s -m 5 -o /dev/null -w '%{http_code}' "$L" | tr -d 4 | sed 's/^000$/0/')" 0 "the old link ends"
curl -sS -m 10 "$N" >/dev/null; is "$(photo "$N" "$T/a.jpg")" 200 "a photo to a project"
has "$(as A log 2>&1)" "#shop" "it stands in the channel"
hub phone '{"what":"stop"}' >/dev/null; is "$(state)" None "stopped"
sleep 0.5; is "$(curl -s -m 5 -o /dev/null -w '%{http_code}' "$N" || true)" 000 "nobody listens after Stop"
echo "phone tests passed ($n checks)"
