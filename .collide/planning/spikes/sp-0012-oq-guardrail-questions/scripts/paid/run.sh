#!/bin/bash
# run.sh LABEL CWD MODEL BUDGET PROMPT [host.py args...]   one paid run through host.py with the S15 ledger; then analyze.
source "$(dirname "$0")/lib.sh"
label="$1"; cwd="$2"; model="$3"; budget="$4"; prompt="$5"; shift 5
python3 "$PAID/host.py" --label "$label" --cwd "$cwd" --model "$model" --budget "$budget" --out "$WORK/$label.jsonl" \
  --ledger "$LEDGER" --prompt "$prompt" "$@" | sed "s|$SCRATCH|<scratch>|g"
python3 "$PAID/analyze.py" "$WORK/$label.jsonl" 260 | sed "s|$SCRATCH|<scratch>|g"
