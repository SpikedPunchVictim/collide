#!/bin/bash
# Shared helpers, sourced by the other scripts. Sets SPIKE, WORK, LEDGER, SCRATCH.
SPIKE="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
WORK="$SPIKE/work"; OUT="$SPIKE/out"
mkdir -p "$WORK" "$OUT"
LEDGER="$WORK/ledger.tsv"
# One scratch folder per spike run, remembered in work/scratch-dir.txt (realpath: /var is a symlink on macOS).
if [ -z "${SCRATCH:-}" ]; then
  if [ -f "$WORK/scratch-dir.txt" ] && [ -d "$(cat "$WORK/scratch-dir.txt")" ]; then
    SCRATCH="$(cat "$WORK/scratch-dir.txt")"
  else
    SCRATCH="$(cd "$(mktemp -d)" && pwd -P)"; echo "$SCRATCH" > "$WORK/scratch-dir.txt"
  fi
fi
export SPIKE WORK OUT LEDGER SCRATCH
export PATH="$HOME/.cargo/bin:$PATH"

# A throwaway git repo with a LOCAL bare repo as its remote: new_repo NAME -> $SCRATCH/NAME (and NAME-remote.git)
new_repo() {
  local name="$1" dir="$SCRATCH/$1"
  rm -rf -- "$dir" "$dir-remote.git" 2>/dev/null   # exact paths made by this script
  git init -q --bare "$dir-remote.git"
  mkdir -p "$dir" && git -C "$dir" init -q -b main
  git -C "$dir" -c user.name=spike -c user.email=spike@example.invalid commit -q --allow-empty -m init
  git -C "$dir" remote add origin "$dir-remote.git"
  git -C "$dir" push -q origin main
  echo "$dir"
}

# sha256 of one file (or "absent"); never prints contents.
h() { if [ -f "$1" ]; then shasum -a 256 "$1" | cut -c1-16; else echo absent; fi; }
# hashes of every settings file that could change; $1 = a work dir
settings_hashes() {
  local wd="$1"
  echo "home/.claude/settings.json        $(h "$HOME/.claude/settings.json")"
  echo "home/.claude/settings.local.json  $(h "$HOME/.claude/settings.local.json")"
  echo "home/.claude.json                 $(h "$HOME/.claude.json")"
  if [ -d "$wd/.claude" ]; then
    (cd "$wd/.claude" && find . -type f | sort | while read -r f; do echo "work/.claude/$f  $(h "$f")"; done)
  else
    echo "work/.claude/  absent"
  fi
}
