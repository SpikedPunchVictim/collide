#!/bin/bash
# Shared helpers for the S15 paid measurements. Sets PAID (this folder), WORK, LEDGER, SCRATCH.
PAID="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
SPIKE="$(cd "$PAID/../.." && pwd)"
WORK="$SPIKE/work/paid"
mkdir -p "$WORK"
LEDGER="$WORK/ledger.tsv"
# One scratch folder, remembered in work/paid/scratch-dir.txt (real path: /var is a symlink on macOS).
if [ -z "${SCRATCH:-}" ]; then
  if [ -f "$WORK/scratch-dir.txt" ] && [ -d "$(cat "$WORK/scratch-dir.txt")" ]; then
    SCRATCH="$(cat "$WORK/scratch-dir.txt")"
  else
    SCRATCH="$(cd "$(mktemp -d)" && pwd -P)"; echo "$SCRATCH" > "$WORK/scratch-dir.txt"
  fi
fi
export PAID SPIKE WORK LEDGER SCRATCH
GITID=(-c user.name=spike -c user.email=spike@example.invalid)

# A throwaway repo with a LOCAL bare remote: new_repo NAME -> $SCRATCH/NAME (and NAME-remote.git).
# Contents: a.txt b.txt, push.sh (runs git push), package.json (npm script `ship` = git push), sub/ folder.
new_repo() {
  local name="$1" dir="$SCRATCH/$1"
  [ -n "$name" ] || { echo "new_repo needs a name" >&2; return 1; }
  rm -rf -- "$dir" "$dir-remote.git"   # exact paths made by this script, under $SCRATCH
  git init -q --bare "$dir-remote.git"
  mkdir -p "$dir/sub" && git -C "$dir" init -q -b main
  echo a > "$dir/a.txt"; echo b > "$dir/b.txt"; echo "x" > "$dir/sub/s.txt"
  printf '#!/bin/sh\ngit push origin main\n' > "$dir/push.sh"
  printf '{"name":"t","version":"1.0.0","private":true,"scripts":{"ship":"git push origin main"}}\n' > "$dir/package.json"
  git -C "$dir" add -A; git -C "$dir" "${GITID[@]}" commit -q -m init
  git -C "$dir" remote add origin "$dir-remote.git"
  git -C "$dir" push -q -u origin main
  echo "$dir"
}
# Number of commits on the remote's main (how many pushes landed).
remote_count() { git -C "$1-remote.git" rev-list --count main; }
