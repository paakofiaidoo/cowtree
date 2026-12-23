#!/usr/bin/env bash
set -euo pipefail
HERE=$(cd "$(dirname "$0")/.." && pwd)
T=$(mktemp -d); trap 'rm -rf "$T"' EXIT
export COWTREE_HUB="$T/hub"
req=$(printf '%s\n' '{"jsonrpc":"2.0","id":1,"method":"initialize","params":{}}' '{"jsonrpc":"2.0","id":2,"method":"tools/list"}' '{"jsonrpc":"2.0","id":3,"method":"tools/call","params":{"name":"cowtree_config","arguments":{}}}')
out=$("$HERE/bin/cowtree" mcp <<<"$req")
# clients registered before still start the file
[ "$(python3 "$HERE/lib/mcp_server.py" <<<"$req")" = "$out" ] || { echo "FAIL mcp: lib/mcp_server.py answers differently" >&2; exit 1; }
python3 - "$out" <<'PY'
import json, sys
lines=[json.loads(l) for l in sys.argv[1].splitlines() if l.strip()]
assert lines[0]["result"]["serverInfo"]["name"]=="cowtree"
assert len(lines[1]["result"]["tools"])==12
assert "wt_root" in lines[2]["result"]["content"][0]["text"] and not lines[2]["result"]["isError"]
print("PASS mcp: initialize, 12 tools, tools/call")
PY
