#!/bin/bash
# Q5(a): egress through a local allow-list proxy, under the Seatbelt profile (sb/base.sb: outbound network denied
# except the loopback address). Which tools honor HTTPS_PROXY / HTTP_PROXY / ALL_PROXY, and which ignore it and
# fail closed. Every target host is NOT on the proxy's list (the list is `api.anthropic.com`, which none of these
# tools asks for), so the proxy refuses each CONNECT and nothing is downloaded. No Claude, no cost.
# Not tested on purpose: `cargo fetch` and `pnpm install` (they would be real package downloads if the proxy
# let them through; the proxy would refuse, but the spike's rule is no installs and no downloads at all).
#   ./scripts/q5a.sh
set -uo pipefail
source "$(dirname "$0")/lib.sh"
T="$SCRATCH/q5"; WT="$T/wt"; TMPD="$T/tmp"; SEC="$T/decoy-secrets"
mkdir -p "$WT" "$TMPD" "$SEC"; : > "$T/proxy.log"; rm -f "$T/proxy.port"
python3 -I "$SPIKE/scripts/proxy.py" --port-file "$T/proxy.port" --log "$T/proxy.log" --allow api.anthropic.com --seconds 100 & PPID_=$!
trap 'kill $PPID_ 2>/dev/null' EXIT
for _ in 1 2 3 4 5 6 7 8 9 10; do [ -s "$T/proxy.port" ] && break; sleep 0.3; done
PP=$(cat "$T/proxy.port"); PROXY="http://127.0.0.1:$PP"
cat "$SPIKE/scripts/sb/base.sb" > "$T/profile.sb"

run() { # run LABEL CMD...   inside the sandbox with the proxy variables set
  local label="$1"; shift
  local before; before=$(wc -l < "$T/proxy.log")
  local err rc
  err=$(cd "$WT" && env -u NO_PROXY -u no_proxy HTTPS_PROXY="$PROXY" https_proxy="$PROXY" HTTP_PROXY="$PROXY" http_proxy="$PROXY" \
        ALL_PROXY="$PROXY" all_proxy="$PROXY" TMPDIR="$TMPD" \
        sandbox-exec -f "$T/profile.sb" -D WORKTREE="$WT" -D TMP="$TMPD" -D SECRETS="$SEC" "$@" 2>&1 >/dev/null); rc=$?
  sleep 0.5
  local seen; seen=$(tail -n +$((before+1)) "$T/proxy.log" | python3 -I -c '
import sys, json
for l in sys.stdin:
    r = json.loads(l); print("%s %s:%s %s" % (r["kind"], r["host"], r["port"], r["decision"]), end="; ")')
  printf '%-36s rc=%-3s proxy saw: %-34s | %s\n' "$label" "$rc" "${seen:-nothing}" "$(echo "$err" | tail -1 | sed "s|$T|<q5>|g" | cut -c1-110)"
}
echo "proxy 127.0.0.1:<port>, list = api.anthropic.com; sandbox = loopback only"
run "git ls-remote https://"           git ls-remote https://example.org/none.git
run "curl https://"                    curl -sS --max-time 8 https://example.org/
run "curl http:// (HTTP_PROXY)"        curl -sS --max-time 8 http://example.org/
run "python urllib https://"           python3 -I -c 'import urllib.request as u; u.urlopen("https://example.org/", timeout=8)'
run "node fetch (default)"             node -e 'fetch("https://example.org/").then(r=>console.log(r.status)).catch(e=>{console.error(String(e.cause||e));process.exit(1)})'
run "node fetch, NODE_USE_ENV_PROXY=1" env NODE_USE_ENV_PROXY=1 node -e 'fetch("https://example.org/").then(r=>console.log(r.status)).catch(e=>{console.error(String(e.cause||e));process.exit(1)})'
run "node https.get (default)"         node -e 'require("https").get("https://example.org/",r=>console.log(r.statusCode)).on("error",e=>{console.error(String(e));process.exit(1)})'
run "git ls-remote git:// (port 9418)" git ls-remote git://example.org/none.git
run "raw socket to a public IP"        python3 -I -c 'import socket; s=socket.socket(); s.settimeout(3); s.connect(("192.0.2.1",443))'
echo "--- proxy log (all):"
python3 -I -c '
import sys, json
for l in open(sys.argv[1]):
    r = json.loads(l); print(r["kind"], r["host"], r["port"], r["decision"])' "$T/proxy.log" | sort | uniq -c
