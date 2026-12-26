#!/usr/bin/env bash
# end-to-end: clone cost ~0, edits diverge, base untouched, config link, dedupe, rm
set -euo pipefail
CT=$(cd "$(dirname "$0")/.." && pwd)/bin/cowtree
T=$(mktemp -d "${TMPDIR:-/tmp}/cowtree.XXXX"); T=$(cd "$T" && pwd -P); trap 'rm -rf "$T"' EXIT
export COWTREE_WT_ROOT="$T/wt" COWTREE_CONFIG="$T/global.toml"
fail() { echo "FAIL $*"; exit 1; }
git init -q "$T/base"; cd "$T/base"
head -c 50000000 /dev/urandom > blob.bin; echo "hello" > a.txt; mkdir -p build; echo cache > build/out; echo build > .gitignore
git add -A; git -c user.name=t -c user.email=t@t commit -qm init
"$CT" config set wt_root "$T/wt" >/dev/null
"$CT" config set branch_prefix "feat/" --project "$T/base" >/dev/null
[ -f cowtree.toml ] || fail project-config
git add cowtree.toml; git -c user.name=t -c user.email=t@t commit -qm config
free() { [ "$(uname)" = Darwin ] || sync; df -k "$T" | tail -1 | awk '{print $4}'; } # btrfs reports freed space only after a commit
# df is shared with every other process on the machine, so disk-cost assertions get three tries
try=0
while :; do
  b=$(free); W=$("$CT" add "$T/base" topic); a=$(free); delta=$((b-a))
  [ $delta -lt 2048 ] && break
  try=$((try+1)); [ $try -lt 3 ] || fail "clone cost ${delta}KB"
  "$CT" rm "$W" >/dev/null; git branch -D feat/topic -q 2>/dev/null || true
done
[ "$W" = "$T/wt/base-topic" ] || fail "dest $W"
[ "$(git -C "$W" branch --show-current)" = feat/topic ] || fail branch_prefix
[ -f "$W/build/out" ] || fail "ignored dir not cloned"
cmp -s "$W/blob.bin" blob.bin || fail content
[ -z "$(git -C "$W" status --porcelain)" ] || fail dirty
grep -q "^base = \"$T/base\"" "$W/.cowtree.toml" || fail link
grep -qF "base      $T/base" <<<"$("$CT" status "$W")" || fail status
[ "$(git config --get branch.feat/topic.cowtree)" = "$W" ] || fail git-link
[ "$("$CT" which feat/topic "$T/base")" = "$W" ] || fail which
grep -qF "feat/topic" <<<"$("$CT" branches "$T/base")" || fail branches
echo change >> "$W/a.txt"; dd if=/dev/urandom of="$W/blob.bin" bs=1048576 count=1 conv=notrunc status=none
[ "$(cat a.txt)" = hello ] || fail base-changed
cmp -s "$W/blob.bin" blob.bin && fail blob-shared
[ "$(git -C "$W" status --porcelain | wc -l | tr -d ' ')" = 2 ] || fail status-count
git -C "$W" -c user.name=t -c user.email=t@t commit -qam edit
grep -q "a.txt" <<<"$("$CT" diff "$W" --stat)" || fail diff
# plain worktree → adopt (link + dedupe)
git worktree add -q "$T/wt/base-plain" -b plain >/dev/null 2>&1
try=0
while :; do
  p=$(free); out=$("$CT" adopt "$T/wt/base-plain"); q=$(free)
  grep -q "cloned 4 files" <<<"$out" || fail "adopt: $out"
  [ -f "$T/wt/base-plain/.cowtree.toml" ] || fail adopt-link
  [ "$(git config --get branch.plain.cowtree)" = "$T/wt/base-plain" ] || fail adopt-git-link
  [ $((q-p)) -gt 20000 ] && break
  try=$((try+1)); [ $try -lt 3 ] || fail "dedupe freed only $((q-p))KB"
  rm -f "$T/wt/base-plain/.cowtree.toml"; git -C "$T/wt/base-plain" checkout -q -- . ; cp "$T/base/blob.bin" "$T/wt/base-plain/blob.bin"
done
[ -z "$(git -C "$T/wt/base-plain" status --porcelain)" ] || fail dedupe-dirty
[ "$(grep -c "wt/base-" <<<"$("$CT" ls "$T/base")")" = 2 ] || fail ls
"$CT" workspace "$T/base" | xargs python3 -c 'import json,sys; d=json.load(open(sys.argv[1])); assert len(d["folders"])==3' || fail workspace
grep -q "keep .*feat/topic not merged" <<<"$("$CT" sweep "$T/base" --dry-run)" || fail sweep-keep
grep -q "would remove $T/wt/base-plain" <<<"$("$CT" sweep "$T/base" --dry-run)" || fail sweep-dry
grep -q "removed $T/wt/base-plain" <<<"$("$CT" sweep "$T/base")" || fail sweep
[ ! -e "$T/wt/base-plain" ] || fail sweep-rm
[ -z "$(git config --get branch.plain.cowtree)" ] || fail sweep-unlink
# clear: ignored files go back to clones of the base's, tracked edits and plain untracked files stay
echo dist >> "$(git rev-parse --git-common-dir)/info/exclude"
echo junk >> "$W/build/out"; mkdir -p "$W/dist"; head -c 2000000 /dev/urandom > "$W/dist/bundle"; echo note > "$W/notes.txt"; echo more >> "$W/a.txt"
mkdir -p build/new; echo fresh > build/new/x; rm -rf "$W/build/new"
dry=$("$CT" clear "$W" --dry-run)
grep -q "would reclone build" <<<"$dry" || fail "clear-dry: $dry"
grep -q "would remove  dist" <<<"$dry" || fail clear-dry-remove
grep -q "keep    notes.txt" <<<"$dry" || fail clear-dry-keep
[ -d "$W/dist" ] || fail clear-dry-touched
out=$("$CT" clear "$W")
cmp -s "$W/build/out" build/out || fail "clear-reclone: $out"
[ -f "$W/build/new/x" ] || fail clear-reclone-new
[ ! -e "$W/dist" ] || fail clear-remove
[ -f "$W/notes.txt" ] || fail clear-kept-untracked
grep -q "more" "$W/a.txt" || fail clear-tracked-edit
[ -f "$W/.cowtree.toml" ] || fail clear-link
"$CT" clear "$W" --untracked >/dev/null; [ ! -e "$W/notes.txt" ] || fail clear-untracked
"$CT" clear "$T/base" >/dev/null 2>&1 && fail clear-base
git -C "$W" checkout -q -- a.txt
grep -q "kept branch feat/topic" <<<"$("$CT" rm "$W")" || fail rm-kept
[ ! -e "$W" ] || fail rm
[ -z "$(git config --get branch.feat/topic.cowtree)" ] || fail rm-unlink
# light worktree: only the named paths, no build dir; widen adds paths, --all makes it full
mkdir -p src docs; echo s > src/s.txt; echo d > docs/d.txt; git add src docs; git -c user.name=t -c user.email=t@t commit -qm more
L=$("$CT" add "$T/base" small --only src/s.txt | tail -1)
[ "$(cd "$L" && find . -type f ! -name .git ! -name .cowtree.toml | sort | tr '\n' ' ')" = "./src/s.txt " ] || fail "light: $(ls -R "$L")"
[ -z "$(git -C "$L" status --porcelain)" ] || fail light-dirty
"$CT" clear "$L" >/dev/null 2>&1 && fail light-clear
echo edit >> "$L/src/s.txt"; git -C "$L" -c user.name=t -c user.email=t@t commit -qam light
[ "$(git -C "$L" show --stat --format= | grep -c '|')" = 1 ] || fail light-commit
"$CT" widen "$L" docs; [ -f "$L/docs/d.txt" ] && [ ! -e "$L/blob.bin" ] || fail widen
"$CT" widen "$L" --all >/dev/null; [ -f "$L/blob.bin" ] && [ -f "$L/build/out" ] || fail widen-all
grep -q edit "$L/src/s.txt" || fail widen-kept-edit
"$CT" rm "$L" >/dev/null
"$CT" add "$T/base" nothing --only no/such/file >/dev/null 2>&1 && fail only-nomatch
[ ! -e "$T/wt/base-nothing" ] || fail only-nomatch-left
# ticket: required, first in the dir name, one worktree per ticket
export COWTREE_TICKET='[A-Z]+-[0-9]+'
"$CT" add "$T/base" noticket >/dev/null 2>&1 && fail ticket-required
K=$("$CT" add "$T/base" ABC-1-pay --only src | tail -1); [ "$K" = "$T/wt/ABC-1-base-pay" ] || fail "ticket-name $K"
out=$("$CT" add "$T/base" ABC-1-pay-again 2>&1) && fail ticket-dup
grep -qF "$K" <<<"$out" || fail "ticket-dup-path: $out"
K2=$("$CT" add "$T/base" ABC-12-other --only src | tail -1); [ -d "$K2" ] || fail ticket-prefix
unset COWTREE_TICKET
# rm finishes a removal that stopped half way, and refuses what it cannot prove is a leftover
H=$("$CT" add "$T/base" half | tail -1); rm -rf "$T/base/.git/worktrees/${H##*/}"
"$CT" rm "$H" >/dev/null || fail leftover-rm
[ ! -e "$H" ] || fail leftover-left
mkdir -p "$T/wt/stray"; "$CT" rm "$T/wt/stray" >/dev/null 2>&1 && fail stray-without-force
"$CT" rm "$T/wt/stray" --force >/dev/null; [ ! -e "$T/wt/stray" ] || fail stray-left
"$CT" rm "$T/base/docs" --force >/dev/null 2>&1 && fail outside-root; [ -f "$T/base/docs/d.txt" ] || fail outside-root-lost
D=$("$CT" add "$T/base" dirtyone | tail -1); echo x >> "$D/a.txt"
"$CT" rm "$D" >/dev/null 2>&1 && fail dirty-removed
grep -q x "$D/a.txt" || fail dirty-lost
# a list answers fast: without time the sizes are left out and it says so; --size counts them
out=$(COWTREE_LS_SECONDS=0 "$CT" ls "$T/base" 2>&1); grep -q "real ?" <<<"$out" || fail "ls without time: $out"; grep -q "sizes not counted" <<<"$out" || fail "ls says nothing: $out"
out=$(COWTREE_LS_SECONDS=0 "$CT" ls "$T/base" --size 2>&1); grep -q "real ?" <<<"$out" && fail "ls --size: $out"
out=$("$CT" ls "$T/base" 2>&1); grep -q "real ?" <<<"$out" && fail "ls: $out"
L=$("$CT" add "$T/base" lightone --only a.txt 2>&1); grep -q "cowtree widen" <<<"$L" || fail "light folder says nothing of widen: $L"; "$CT" rm "$(tail -1 <<<"$L")" >/dev/null 2>&1 || true
git init -q --bare -b main "$T/remote.git"; git clone -q "$T/remote.git" "$T/one" 2>/dev/null; cd "$T/one"
g() { git -c user.name=t -c user.email=t@t "$@"; }
printf 'a\n' > list.txt; echo x > code.txt; g add -A; g commit -qm one; g push -q origin HEAD:main; git remote set-head origin main
git clone -q "$T/remote.git" "$T/two"; cd "$T/two"; printf 'a\ntheirs\n' > list.txt; g commit -qam two; g push -q
C=$("$CT" add "$T/one" chores 2>/dev/null | tail -1); grep -q theirs "$C/list.txt" || fail "add does not start from the newest main"
"$CT" clash "$C" | grep -q "no clash" || fail "clash on a clean branch"
printf 'a\ntheirs\nmine\n' > "$C/list.txt"; g -C "$C" commit -qam mine
printf 'a\ntheirs\nmore\n' > list.txt; g commit -qam three; g push -q
out=$("$CT" clash "$C") && fail "no clash seen: $out"; grep -q list.txt <<<"$out" || fail "clash list: $out"
out=$(GIT_AUTHOR_NAME=t GIT_AUTHOR_EMAIL=t@t GIT_COMMITTER_NAME=t GIT_COMMITTER_EMAIL=t@t "$CT" merge-main "$C") || fail "merge-main: $out"
grep -q mine "$C/list.txt" && grep -q more "$C/list.txt" || fail "added lines not joined"
echo mine > "$C/code.txt"; g -C "$C" commit -qam c; echo theirs > code.txt; g commit -qam four; g push -q
out=$(GIT_COMMITTER_NAME=t GIT_COMMITTER_EMAIL=t@t "$CT" merge-main "$C" 2>&1) && fail "a real clash was joined: $out"; grep -q "clash    code.txt" <<<"$out" || fail "real clash: $out"
echo "PASS clone cost ${delta}KB for $(du -sk . | cut -f1)KB checkout, dedupe freed $((q-p))KB"
