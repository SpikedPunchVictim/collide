#!/bin/bash
# E3: can Seatbelt nest? Uses S14's base.sb as the outer profile. No claude, no network.
source "$(dirname "${BASH_SOURCE[0]}")/lib.sh"
T="$SCRATCH"; mkdir -p "$T/wt" "$T/tmp" "$T/sec"
BASE="$S14/sb/base.sb"
printf '(version 1)\n(allow default)\n' > "$T/inner.sb"
OUTER=(sandbox-exec -f "$BASE" -D WORKTREE="$T/wt" -D TMP="$T/tmp" -D SECRETS="$T/sec" -D UID="$(id -u)")
run() { local label="$1"; shift; local o; o=$("$@" 2>&1); printf '%-62s rc=%-3s %s\n' "$label" "$?" "$(echo "$o" | head -2 | tr '\n' ' ' | sed "s|$T|<tmp>|g")"; }
echo "== nesting under S14's base.sb"
run "outer base.sb > inner trivial (direct child)"            "${OUTER[@]}" sandbox-exec -f "$T/inner.sb" /bin/echo ok
run "outer base.sb > sh > sh > inner (two levels deep)"       "${OUTER[@]}" /bin/sh -c "/bin/sh -c 'sandbox-exec -f $T/inner.sb /bin/echo ok'"
run "control: no outer, inner alone"                          sandbox-exec -f "$T/inner.sb" /bin/echo ok
run "control: outer is (allow default) only, inner trivial"   sandbox-exec -p '(version 1)(allow default)' sandbox-exec -f "$T/inner.sb" /bin/echo ok
echo "== which outer rule breaks nesting (outer = allow default plus one rule; inner trivial)"
try() { local name="$1"; shift; local o; o=$(sandbox-exec -p "(version 1)(allow default)$*" sandbox-exec -f "$T/inner.sb" /bin/echo ok 2>&1); printf '%-52s rc=%-3s %s\n' "$name" "$?" "$o"; }
try "deny file-write*"                                 '(deny file-write*)'
try "deny file-write*, allow write to the temp folder" "(deny file-write*)(allow file-write* (subpath \"$T/tmp\"))"
try "deny network*"                                    '(deny network*)'
try "deny file-read* of one folder"                    "(deny file-read* (subpath \"$T/sec\"))"
try "deny process-fork"                                '(deny process-fork)'
try "deny sysctl-write"                                '(deny sysctl-write)'
try "deny network* then allow network* again"          '(deny network*)(allow network*)'
try "deny file-write* then allow file-write* again"    '(deny file-write*)(allow file-write*)'
echo "== sandbox_init (libsandbox) from a python child under the outer profile"
PYC='import ctypes
lib = ctypes.CDLL("/usr/lib/libsandbox.1.dylib"); err = ctypes.c_char_p()
rc = lib.sandbox_init(b"(version 1)(allow default)", ctypes.c_uint64(0), ctypes.byref(err))
print("sandbox_init rc", rc, err.value)'
run "no outer (control)"                                       /usr/bin/python3 -I -c "$PYC"
run "outer base.sb"                                            "${OUTER[@]}" /usr/bin/python3 -I -c "$PYC"
