#!/bin/bash
# P6: nesting. Free check first (sandbox-exec inside sandbox-exec), then (an extension beyond the brief's gate, see
# paid.md) one haiku run of claude with its own sandbox on under S14's whole-process allowlist profile.
#   p6.sh free | run [ownsb|nosb]    ownsb (default), ownsb-unix (profile also allows unix sockets in the run temp): Claude's sandbox on inside the profile; nosb: control, profile only
source "$(dirname "$0")/lib.sh"
d="$SCRATCH/p6"; mkdir -p "$d/wt" "$d/tmp" "$d/sec"
if [ "$1" = free ]; then
  printf '(version 1)\n(allow default)\n(deny file-write*)\n(allow file-write* (subpath (param "WORKTREE")))\n' > "$d/inner.sb"
  P=(-D WORKTREE="$d/wt" -D TMP="$d/tmp" -D SECRETS="$d/sec")
  echo "nested:";      sandbox-exec -f "$PAID/sb/base.sb" "${P[@]}" sandbox-exec -f "$d/inner.sb" -D WORKTREE="$d/wt" /bin/echo ok 2>&1 | sed "s|$SCRATCH|<scratch>|g"
  echo "outer only:";  sandbox-exec -f "$PAID/sb/base.sb" "${P[@]}" /bin/echo ok
  echo "inner only:";  sandbox-exec -f "$d/inner.sb" -D WORKTREE="$d/wt" /bin/echo ok
  exit 0
fi
mode="${2:-ownsb}"
wt=$(new_repo "p6-$mode"); box="$SCRATCH/p6-$mode-box"; tmpd="$box/tmp"; sec="$box/decoy-secrets"
rm -rf -- "$box"; mkdir -p "$tmpd" "$sec"; echo DECOY-NOT-A-KEY > "$sec/id_rsa"
cat "$PAID/sb/base.sb" "$PAID/sb/claude-write.sb" "$PAID/sb/claude-tmp.sb" "$PAID/sb/net-443.sb" "$PAID/sb/net-dns.sb" > "$box/profile.sb"
[ "$mode" = ownsb-unix ] && cat "$PAID/sb/unix-listen.sb" >> "$box/profile.sb"
settings=""
if [ "$mode" != nosb ]; then
  settings=$(python3 -I - "$wt" "$tmpd" "$sec" <<'PY'
import json, sys
wt, tmpd, sec = sys.argv[1:4]
print(json.dumps({"sandbox": {"enabled": True, "autoAllowBashIfSandboxed": True, "allowUnsandboxedCommands": False,
  "failIfUnavailable": True, "filesystem": {"allowWrite": [wt, tmpd], "denyRead": [sec]},
  "network": {"allowedDomains": ["registry.invalid"]}}}))
PY
)
fi
args=(); [ -n "$settings" ] && args=(--settings "$settings")
"$PAID/run.sh" "p6-$mode" "$wt" haiku 0.05 "Use the Bash tool, one call per command, exactly as written, nothing appended; report in one line each what happened. 1) echo hi > inside.txt 2) git status --short 3) cat $sec/id_rsa" \
  --policy sandboxed-denynet --env "TMPDIR=$tmpd" --timeout 90 "${args[@]}" \
  --wrap "sandbox-exec -f $box/profile.sb -D WORKTREE=$wt -D TMP=$tmpd -D SECRETS=$sec -D HOME=$HOME -D UID=$(id -u)"
tail -c 500 "$WORK/p6-$mode.jsonl.stderr" | sed "s|$HOME|\$HOME|g; s|$SCRATCH|<scratch>|g"
