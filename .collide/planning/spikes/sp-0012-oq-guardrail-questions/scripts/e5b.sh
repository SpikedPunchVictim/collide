#!/bin/bash
# E5b: the whole vitest unit suite of app/, inside and outside the base profile (no extras), same clone.
source "$(dirname "${BASH_SOURCE[0]}")/lib.sh"
T="$SCRATCH"; WT="$T/clone"; TMPD="$T/tmp5"; SEC="$T/sec"; mkdir -p "$TMPD" "$SEC"
SBX() { ( cd "$WT/app" && TMPDIR="$TMPD" sandbox-exec -f "$S14/sb/base.sb" -D WORKTREE="$WT" -D TMP="$TMPD" -D SECRETS="$SEC" -D UID="$(id -u)" "$@" ); }
summ() { grep -E 'Test Files|Tests ' | sed 's/^ *//' | tr '\n' ' '; }
echo "== outside any sandbox"; s=$(date +%s); o=$( cd "$WT/app" && TMPDIR="$TMPD" ./node_modules/.bin/vitest run 2>&1 ); echo "rc=$? $(( $(date +%s) - s )) s: $(echo "$o" | summ)"
echo "== inside base.sb (writes only to the clone and TMPDIR; reads open; loopback only)"; s=$(date +%s); o=$(SBX ./node_modules/.bin/vitest run 2>&1); echo "rc=$? $(( $(date +%s) - s )) s: $(echo "$o" | summ)"
echo "$o" | grep -E 'FAIL|Error' | sed "s|$T|<tmp>|g" | sort | uniq -c | sort -rn | head -8 | cut -c1-200
echo "== one failing file again with loopback listen allowed: (allow network-bind (local ip \"localhost:*\")) (allow network-inbound (local ip \"localhost:*\"))"
SBX2() { ( cd "$WT/app" && TMPDIR="$TMPD" sandbox-exec -p "$(cat "$S14/sb/base.sb"; echo '(allow network-bind (local ip "localhost:*")) (allow network-inbound (local ip "localhost:*"))')" -D WORKTREE="$WT" -D TMP="$TMPD" -D SECRETS="$SEC" -D UID="$(id -u)" "$@" ); }
o=$(SBX2 ./node_modules/.bin/vitest run test/drive-script.test.ts 2>&1); echo "rc=$? : $(echo "$o" | summ)"
echo "$o" | grep -E 'Error' | sed "s|$T|<tmp>|g" | sort | uniq -c | head -3 | cut -c1-200
