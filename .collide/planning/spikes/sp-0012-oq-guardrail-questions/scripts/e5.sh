#!/bin/bash
# E5: does a Collide test file run under the profile? Clone is `git clone --local` (never `git worktree add`).
# Usage: e5.sh [EXTRA_SBPL]   (extra rules appended to S14's base.sb; the record lists the ones that were needed)
source "$(dirname "${BASH_SOURCE[0]}")/lib.sh"
T="$SCRATCH"; WT="$T/clone"; TMPD="$T/tmp5"; SEC="$T/sec"; mkdir -p "$TMPD" "$SEC"
EXTRA="${1:-}"
SBX() { ( cd "$WT/app" && TMPDIR="$TMPD" sandbox-exec -p "$(cat "$S14/sb/base.sb"; echo "$EXTRA")" -D WORKTREE="$WT" -D TMP="$TMPD" -D SECRETS="$SEC" -D UID="$(id -u)" "$@" ); }
echo "== extra rules: ${EXTRA:-none}"
o=$(SBX pnpm exec vitest run test/filters-keys.test.ts 2>&1); rc=$?
echo "rc=$rc"; echo "$o" | grep -v '^$' | tail -${LINES_N:-8} | sed "s|$T|<tmp>|g; s|$HOME|~|g" | cut -c1-200
echo "-- sandbox denials (file-write / other), counts"
log show --last 1m --style compact --predicate 'sender == "Sandbox" AND eventMessage CONTAINS "deny"' 2>/dev/null | grep -E 'Sandbox: (pnpm|node|esbuild|vitest|git|sh|bash|rustc|cargo)[^ ]*\([0-9]+\) deny' | sed -E "s|^.*Sandbox: ||; s|$HOME|~|g; s|$T|<tmp>|g; s|/private/var/[a-z]*/[^ ]*|<tmp-system>|g; s|[0-9]{3,}|N|g" | sort | uniq -c | sort -rn | head -12
echo
echo "== direct: node_modules/.bin/vitest (no pnpm in the way), base profile + only: $EXTRA"
o=$(SBX ./node_modules/.bin/vitest run test/filters-keys.test.ts 2>&1); echo "rc=$?"; echo "$o" | grep -v '^$' | tail -4 | sed "s|$T|<tmp>|g" | cut -c1-160
echo "== direct, base profile with NO extras"
EXTRA="" ; o=$(SBX ./node_modules/.bin/vitest run test/filters-keys.test.ts 2>&1); echo "rc=$?"; echo "$o" | grep -v '^$' | tail -4 | sed "s|$T|<tmp>|g" | cut -c1-160
echo "== a bigger file under the same profile (no extras): which test files exist and how long does one take?"
ls "$WT/app/test" | wc -l
