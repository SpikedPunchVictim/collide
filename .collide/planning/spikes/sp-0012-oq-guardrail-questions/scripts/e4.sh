#!/bin/bash
# E4: warm builds with the toolchain caches readable but not writable. No network, no downloads.
# Profile: S14's base.sb (deny file-write* except WORKTREE and TMP; reads open; no network but loopback).
source "$(dirname "${BASH_SOURCE[0]}")/lib.sh"
T="$SCRATCH"; WT="$T/wt4"; TMPD="$T/tmp4"; SEC="$T/sec"
rm -rf -- "$WT" "$TMPD"; mkdir -p "$WT" "$TMPD" "$SEC"
SB() { ( cd "$WT" && TMPDIR="$TMPD" sandbox-exec -f "$S14/sb/base.sb" -D WORKTREE="$WT" -D TMP="$TMPD" -D SECRETS="$SEC" -D UID="$(id -u)" "$@" ); }
show() { # one line per check: PASS/FAIL, label, last line of stderr (paths shortened)
  local label="$1"; shift; local o rc; o=$("$@" 2>&1); rc=$?
  printf '%-4s rc=%-3s %-52s %s\n' "$([ $rc = 0 ] && echo ok || echo FAIL)" "$rc" "$label" "$(echo "$o" | grep -v '^$' | tail -${LINES_N:-1} | sed "s|$T|<tmp>|g; s|$HOME|~|g" | cut -c1-230)"
}
echo "== sizes (du -sh only)"
for p in "$HOME/.cargo/registry" "$HOME/.cargo/registry/cache" "$HOME/.cargo/registry/index" "$HOME/.cargo/registry/src" "$(cd /tmp && pnpm store path)" "$HOME/.npm"; do
  printf '%-30s %s\n' "$(echo "$p" | sed "s|$HOME|~|; s|/Library/pnpm/store.*|/Library/pnpm/store|")" "$(du -sh "$p" 2>/dev/null | cut -f1)"; done
echo "== (a) cargo build --offline of a new crate with one cached dependency"
mkdir -p "$WT/c/src"
printf '[package]\nname = "tiny"\nversion = "0.1.0"\nedition = "2021"\n[dependencies]\nitoa = "=1.0.18"\n' > "$WT/c/Cargo.toml"
printf 'fn main() { let mut b = itoa::Buffer::new(); println!("{}", b.format(42u32)); }\n' > "$WT/c/src/main.rs"
export CARGO_TARGET_DIR="$TMPD/target"
LINES_N=4 show "A1 cargo build --offline, ~/.cargo read-only"  SB bash -c 'cd c && cargo build --offline'
show "A2 run the built binary"                        "$TMPD/target/debug/tiny"
echo "-- what changed under ~/.cargo during A1 (newest files, names only)"
find "$HOME/.cargo" -newer "$WT/c/Cargo.toml" -type f 2>/dev/null | sed "s|$HOME|~|" | head -5
echo "== (a2) a cached crate that has NOT been extracted into registry/src yet (cc 1.4.5): needs a write to ~/.cargo?"
mkdir -p "$WT/c2/src"
printf '[package]\nname = "tiny2"\nversion = "0.1.0"\nedition = "2021"\n[dependencies]\ncc = "=1.4.5"\n' > "$WT/c2/Cargo.toml"
printf 'fn main() { println!("{}", std::any::type_name::<cc::Build>()); }\n' > "$WT/c2/src/main.rs"
LINES_N=6 show "A3 cargo build --offline, crate not yet extracted" SB bash -c 'cd c2 && cargo build --offline'
echo "(not repeated with a writable registry: that would extract into the person's real cache)"
echo "== (b) pnpm install --offline of a tiny package whose single dependency is in the store"
mkdir -p "$WT/p"
printf '{"name":"tinyp","version":"1.0.0","private":true,"dependencies":{"clsx":"2.1.1"}}\n' > "$WT/p/package.json"
# profile with extra allowances: SBX "<extra SBPL>" cmd...
SBX() { local extra="$1"; shift; ( cd "$WT" && TMPDIR="$TMPD" sandbox-exec -p "$(cat "$S14/sb/base.sb"; echo "$extra")" -D WORKTREE="$WT" -D TMP="$TMPD" -D SECRETS="$SEC" -D UID="$(id -u)" "$@" ); }
LOCK='(allow file-write* (regex #"^/private/tmp/pnpm-store-operation-locks"))'
PROBE='(allow file-write* (regex #"^/[A-Za-z]+/[^/]+/Library/pnpm/_tmp_"))'
clean() { rm -rf -- "$WT/p/node_modules" "$WT/p/pnpm-lock.yaml"; }
clean; LINES_N=4 show "B1 pnpm install --offline, store read-only"              SBX "" bash -c 'cd p && pnpm install --offline'
clean; LINES_N=4 show "B2 + allow the /tmp store-lock file"                       SBX "$LOCK" bash -c 'cd p && pnpm install --offline'
clean; LINES_N=3 show "B3 + allow ~/Library/pnpm/_tmp_* (probe files)"            SBX "$LOCK$PROBE" bash -c 'cd p && pnpm install --offline'
LINES_N=1 show "B4 node -e require('clsx') under the profile"                     SBX "$LOCK$PROBE" bash -c "cd p && node -e \"console.log(typeof require('clsx'))\""
printf 'link counts of the installed files (1 = a copy or APFS clone, >1 = a hard link into the store): '
find "$WT"/p/node_modules/.pnpm/clsx*/node_modules/clsx -type f | while read -r x; do stat -f '%l' "$x"; done | sort | uniq -c | tr '\n' ' '; echo
clean; LINES_N=3 show "B5 control, no sandbox, same offline install"             bash -c "cd '$WT/p' && TMPDIR='$TMPD' pnpm install --offline"
echo "-- sandbox denials seen from pnpm and cargo in this run (file-write only, paths shortened, counts)"
log show --last 10m --style compact --predicate 'sender == "Sandbox" AND eventMessage CONTAINS "deny"' 2>/dev/null | grep -E 'deny\(1\) file-write' | grep -E 'Sandbox: (pnpm|cargo)' | sed -E "s|^.*Sandbox: ||; s|$HOME|~|g; s|$T|<tmp>|g; s|/private/var/[a-z]*/[^ ]*|<tmp>|g; s|[0-9]{3,}|N|g; s|index.crates.io-[0-9a-f]+|index.crates.io-H|" | sort | uniq -c | sort -rn | head -14
echo "== after: files under ~/.cargo newer than the test manifest (names only; B5, the unsandboxed control, legitimately wrote to the pnpm store, so the store is not checked this way)"
find "$HOME/.cargo" -newer "$WT/c/Cargo.toml" -type f 2>/dev/null | sed "s|$HOME|~|" | head -3
echo "(end)"
