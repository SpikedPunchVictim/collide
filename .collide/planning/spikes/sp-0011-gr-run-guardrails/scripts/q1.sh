#!/bin/bash
# Q1: the stdio can_use_tool request on the installed claude, and a session-only updatedPermissions rule.
#   ./scripts/q1.sh capture   run A: three Bash calls (simple, compound, pipe), every one allowed plainly
#   ./scripts/q1.sh rule      run B: allow the first call with a `session` rule `touch *`, then probe matching calls
# Each run prints the requests that reached the host and the before/after hashes of the settings files.
set -euo pipefail
source "$(dirname "$0")/lib.sh"
HOST="$SPIKE/scripts/host.py"
case "${1:-}" in
capture)
  dir=$(new_repo q1a)
  settings_hashes "$dir" > "$WORK/q1a.hashes.before"
  python3 "$HOST" --label q1a-capture --cwd "$dir" --policy allow --model haiku --budget 0.05 \
    --out "$WORK/q1a.jsonl" --ledger "$LEDGER" \
    --prompt 'Use the Bash tool for each of these three commands, one Bash call per command, in this order, exactly as written, then reply with the single word done. 1) touch a.txt 2) touch b.txt && touch c.txt 3) echo hi | tee d.txt'
  settings_hashes "$dir" > "$WORK/q1a.hashes.after"
  diff "$WORK/q1a.hashes.before" "$WORK/q1a.hashes.after" && echo "settings hashes: unchanged" || echo "settings hashes: CHANGED (see diff above)"
  ;;
rule)
  dir=$(new_repo q1b)
  settings_hashes "$dir" > "$WORK/q1b.hashes.before"
  python3 "$HOST" --label q1b-rule --cwd "$dir" --policy rule:touch --model haiku --budget 0.08 \
    --out "$WORK/q1b.jsonl" --ledger "$LEDGER" \
    --prompt 'Use the Bash tool for each of these commands, one Bash call per command, in this order, exactly as written, then reply with the single word done. 1) touch a.txt 2) touch e.txt 3) touch f.txt && touch g.txt 4) touch h.txt && mkdir hdir 5) mkdir idir && touch i.txt 6) mkdir jdir'
  settings_hashes "$dir" > "$WORK/q1b.hashes.after"
  diff "$WORK/q1b.hashes.before" "$WORK/q1b.hashes.after" && echo "settings hashes: unchanged" || echo "settings hashes: CHANGED (see diff above)"
  ;;
*) echo "usage: $0 capture|rule"; exit 2;;
esac
