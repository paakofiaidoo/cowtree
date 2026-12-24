#!/usr/bin/env bash
# Runs the tests of the code in this project. Give one name to run only that one: go, python, rust or node.
set -uo pipefail
cd "$(dirname "$0")/../../.."
only="${1:-}"; passed=0; failed=0
check() { # name, file that shows the project uses it, command
  [ -z "$only" ] || [ "$only" = "$1" ] || return 0
  [ -e "$2" ] || return 0
  echo "== $1"
  if (shift 2; "$@"); then passed=$((passed + 1)); echo "PASS $1"; else failed=$((failed + 1)); echo "FAIL $1"; fi
}
check go go.mod go test ./...
check python pyproject.toml python3 -m pytest
check rust Cargo.toml cargo test
check node package.json npm test
[ $((passed + failed)) -gt 0 ] || { echo "FAIL nothing to test here"; exit 1; }
echo "$passed passed, $failed failed"
[ "$failed" = 0 ]
