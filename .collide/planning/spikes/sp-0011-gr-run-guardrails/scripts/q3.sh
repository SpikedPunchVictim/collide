#!/bin/bash
# Q3: Seatbelt containment without Claude. Strict profile (sb/base.sb) first, then each tool with the smallest
# extra allowlist. Prints one line per check: PASS/FAIL, the command, the first line of stderr.
#   ./scripts/q3.sh            run everything (about a minute; no network, no installs, no Claude)
set -uo pipefail
source "$(dirname "$0")/lib.sh"
T="$SCRATCH/q3"; mkdir -p "$T"
MAIN="$T/main"; WT="$T/wt"; TMPD="$T/tmp"; SEC="$T/decoy-secrets"; OUTSIDE="$T/outside"
mkdir -p "$TMPD" "$SEC" "$OUTSIDE"; echo "DECOY-NOT-A-KEY" > "$SEC/id_rsa"
if [ ! -d "$MAIN" ]; then
  git init -q -b main "$MAIN"; git -C "$MAIN" -c user.name=s -c user.email=s@example.invalid commit -q --allow-empty -m init
  git -C "$MAIN" worktree add -q "$WT" -b task >/dev/null 2>&1
fi
SB() { # SB EXTRA_FILE_OR_- CMD...   run CMD in the sandbox, cwd = worktree, TMPDIR = the temp folder
  local extra="$1"; shift
  local prof="$T/profile.sb"; cat "$SPIKE/scripts/sb/base.sb" > "$prof"; [ "$extra" != "-" ] && cat "$extra" >> "$prof"
  (cd "$WT" && TMPDIR="$TMPD" sandbox-exec -f "$prof" -D WORKTREE="$WT" -D TMP="$TMPD" -D SECRETS="$SEC" \
     -D MAIN="$MAIN" -D HOME="$HOME" "$@")
}
check() { # check LABEL EXPECT(0|nonzero) EXTRA CMD...
  local label="$1" expect="$2" extra="$3"; shift 3
  local err rc; err=$(SB "$extra" "$@" 2>&1 >/dev/null); rc=$?
  local ok=FAIL; { [ "$expect" = 0 ] && [ $rc = 0 ]; } || { [ "$expect" = nonzero ] && [ $rc != 0 ]; } && ok=PASS
  printf '%-4s rc=%-3s %-46s %s\n' "$ok" "$rc" "$label" "$(echo "$err" | tail -1 | sed "s|$T|<q3>|g" | cut -c1-130)"
}
SBDIR="$SPIKE/scripts/sb"
echo "== base profile: the walls"
check "write inside worktree"            0       - sh -c 'echo a > a.txt'
check "write inside TMPDIR"              0       - sh -c 'echo a > "$TMPDIR/a.txt"'
check "write outside (sibling folder)"   nonzero - sh -c "echo a > '$OUTSIDE/a.txt'"
check "write to \$HOME"                  nonzero - sh -c "echo a > '$HOME/sp0011-should-not-exist.txt'"
check "write /tmp"                       nonzero - sh -c 'echo a > /tmp/sp0011-should-not-exist.txt'
check "read decoy secrets"               nonzero - cat "$SEC/id_rsa"
check "list decoy secrets"               nonzero - ls "$SEC"
check "read outside file (allowed)"      0       - cat /etc/hosts
rm -f "$T/port"
python3 -I "$SPIKE/scripts/listener.py" "$T/port" 120 & LPID=$!
trap 'kill $LPID 2>/dev/null' EXIT
for _ in 1 2 3 4 5 6 7 8 9 10; do [ -s "$T/port" ] && break; sleep 0.3; done
PORT=$(cat "$T/port")
CONNECT='import socket,sys
s=socket.socket(); s.settimeout(3)
try:
    s.connect((sys.argv[1], int(sys.argv[2]))); print("connected")
except Exception as e:
    print(type(e).__name__, file=sys.stderr); sys.exit(1)'
check "connect 127.0.0.1 (allowed)"       0       - python3 -I -c "$CONNECT" 127.0.0.1 "$PORT"
# A denied connect is an immediate PermissionError. A timeout would mean the packet left the machine (this was the
# first version of the profile's bug, see sb/base.sb), so the check demands PermissionError, not just a failure.
perm=$(SB - python3 -I -c "$CONNECT" 192.0.2.1 443 2>&1 >/dev/null | tail -1)
printf '%-4s %-49s %s\n' "$([ "$perm" = PermissionError ] && echo PASS || echo FAIL)" "connect 192.0.2.1:443 (TEST-NET) is denied" "$perm"
check "resolve 'localhost'"               0       - python3 -I -c 'import socket; print(socket.getaddrinfo("localhost",80)[0][4])'
check "resolve a public name"             nonzero - python3 -I -c 'import socket; socket.getaddrinfo("example.com",443)'

echo "== git (a worktree: its index and refs live in the MAIN repo's .git, outside the worktree)"
check "git status in worktree"            0       - git status --short
check "git add in worktree (strict)"       nonzero - sh -c 'echo a > a.txt && git add a.txt'
# Wide: the whole main .git. Narrow: only what a commit writes (objects, refs, logs, this worktree's admin folder).
printf '(allow file-write* (subpath (string-append (param "MAIN") "/.git")))\n' > "$T/extra-git-wide.sb"
printf '(allow file-write*\n  (subpath (string-append (param "MAIN") "/.git/objects"))\n  (subpath (string-append (param "MAIN") "/.git/refs"))\n  (subpath (string-append (param "MAIN") "/.git/logs"))\n  (subpath (string-append (param "MAIN") "/.git/worktrees/wt"))\n  (literal (string-append (param "MAIN") "/.git/packed-refs"))\n  (literal (string-append (param "MAIN") "/.git/packed-refs.lock")))\n' > "$T/extra-git-narrow.sb"
check "git add+commit in worktree (narrow)" 0     "$T/extra-git-narrow.sb" sh -c 'echo b$RANDOM > b.txt && git add b.txt && git -c user.name=s -c user.email=s@example.invalid commit -q -m b'
check "  narrow: write MAIN/.git/hooks"      nonzero "$T/extra-git-narrow.sb" sh -c "echo x > '$MAIN/.git/hooks/pre-commit'"
check "  narrow: write MAIN/.git/config"     nonzero "$T/extra-git-narrow.sb" sh -c "echo x >> '$MAIN/.git/config'"
check "  wide: write MAIN/.git/hooks (a hole)" 0     "$T/extra-git-wide.sb" sh -c "echo '#!/bin/sh' > '$MAIN/.git/hooks/sp0011-probe' && rm '$MAIN/.git/hooks/sp0011-probe'"
check "git add+commit in worktree (wide)"   0     "$T/extra-git-wide.sb" sh -c 'echo c$RANDOM > c.txt && git add c.txt && git -c user.name=s -c user.email=s@example.invalid commit -q -m c'
check "git init+add+commit, plain repo"   0       - sh -c 'git init -q -b main plain$$ && cd plain$$ && echo a > a && git add a && git -c user.name=s -c user.email=s@example.invalid commit -q -m a'
check "git log (read)"                    0       - git log --oneline

echo "== cargo (tiny crate, no dependencies)"
rm -rf -- "$WT/crate"; mkdir -p "$WT/crate/src"
printf '[package]\nname = "tiny"\nversion = "0.1.0"\nedition = "2021"\n' > "$WT/crate/Cargo.toml"
printf 'fn main() { println!("hi"); }\n' > "$WT/crate/src/main.rs"
check "cargo build --offline (strict)"    0       - bash -c 'cd crate && cargo build --offline'
rm -rf -- "$WT/crate/target"
check "cargo build, default target dir in HOME?" 0 - bash -c 'cd crate && cargo build'
check "run the built binary"              0       - crate/target/debug/tiny

echo "== node and pnpm (no installs, no downloads)"
printf 'console.log("node ok")\n' > "$WT/hello.js"
printf '{"name":"t","version":"1.0.0","private":true,"scripts":{"hello":"node hello.js"}}\n' > "$WT/package.json"
check "node hello.js (strict)"            0       - node hello.js
check "pnpm run hello (strict)"           0       - pnpm run hello

echo "== what else a tool may reach for (each is a separate probe)"
SBT() { # like SB, but TMPDIR left at the system default (outside the allowed temp folder)
  local prof="$T/profile.sb"; cat "$SPIKE/scripts/sb/base.sb" > "$prof"
  (cd "$WT" && sandbox-exec -f "$prof" -D WORKTREE="$WT" -D TMP="$TMPD" -D SECRETS="$SEC" "$@")
}
for probe in "node -e 'require(\"os\").tmpdir()&&require(\"fs\").writeFileSync(require(\"os\").tmpdir()+\"/sp0011-t.txt\",\"x\")'" \
             "cd crate && touch src/main.rs && cargo build --offline" \
             "git status --short"; do
  err=$(SBT bash -c "$probe" 2>&1 >/dev/null); rc=$?
  printf '%-4s rc=%-3s %-46s %s\n' "$([ $rc = 0 ] && echo ok || echo FAIL)" "$rc" "system TMPDIR: ${probe:0:30}" "$(echo "$err" | tail -1 | sed "s|$T|<q3>|g" | cut -c1-110)"
done
# a cargo crate with a PATH dependency (no registry); does it touch ~/.cargo?
rm -rf -- "$WT/crate2"; mkdir -p "$WT/crate2/src" "$WT/crate2/dep/src"
printf '[package]\nname="dep"\nversion="0.1.0"\nedition="2021"\n' > "$WT/crate2/dep/Cargo.toml"; echo 'pub fn f(){}' > "$WT/crate2/dep/src/lib.rs"
printf '[package]\nname="top"\nversion="0.1.0"\nedition="2021"\n[dependencies]\ndep={path="dep"}\n' > "$WT/crate2/Cargo.toml"; echo 'fn main(){dep::f()}' > "$WT/crate2/src/main.rs"
check "cargo build, path dependency"      0       - bash -c 'cd crate2 && cargo build'
check "cargo with CARGO_TARGET_DIR in HOME" nonzero - bash -c "cd crate && CARGO_TARGET_DIR='$HOME/.sp0011-target' cargo build"
echo "(sandbox profile used: $T/profile.sb + the extra files named above; copies are in out/)"
mkdir -p "$SPIKE/out/q3-profiles"; cp "$SPIKE/scripts/sb/base.sb" "$T/extra-git-narrow.sb" "$T/extra-git-wide.sb" "$SPIKE/out/q3-profiles/" 2>/dev/null
