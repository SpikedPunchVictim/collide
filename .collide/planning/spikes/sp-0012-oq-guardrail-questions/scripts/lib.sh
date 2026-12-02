#!/bin/bash
# Shared helpers. SPIKE, WORK, OUT, SCRATCH (the mktemp -d folder named in work/scratch-dir.txt, created by hand once).
SPIKE="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
WORK="$SPIKE/work"; OUT="$SPIKE/out"; mkdir -p "$WORK" "$OUT"
S14="$SPIKE/../sp-0011-gr-run-guardrails/scripts"
if [ -z "${SCRATCH:-}" ]; then
  if [ -f "$WORK/scratch-dir.txt" ] && [ -d "$(cat "$WORK/scratch-dir.txt")" ]; then SCRATCH="$(cat "$WORK/scratch-dir.txt")"
  else SCRATCH="$(cd "$(mktemp -d)" && pwd -P)"; echo "$SCRATCH" > "$WORK/scratch-dir.txt"; fi
fi
export SPIKE WORK OUT S14 SCRATCH
export PATH="$HOME/.cargo/bin:$PATH"
