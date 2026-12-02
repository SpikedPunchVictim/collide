#!/bin/bash
# P5b (extra; `p5b.sh` = scrub on, `p5b.sh noscrub` = control): more names under the scrub, for open question 23 (SSH_AUTH_SOCK). Same method as p5.sh.
source "$(dirname "$0")/lib.sh"
mode="${1:-scrub}"; dir=$(new_repo "p5b-$mode"); sc=(); [ "$mode" = scrub ] && sc=(--env CLAUDE_CODE_SUBPROCESS_ENV_SCRUB=1)
names='SSH_AUTH_SOCK|AWS_ACCESS_KEY_ID|GITHUB_TOKEN|GH_TOKEN|PLAIN_SETTING|DEPLOY_CREDS|PGPASSWORD|AWS_PROFILE'
"$PAID/run.sh" "p5b-$mode" "$dir" haiku 0.05 "Use the Bash tool to run exactly: env | grep -E '$names'   Then reply with the single word done." \
  --clean-env --policy allow --env SSH_AUTH_SOCK=/nonexistent/agent.sock --env AWS_ACCESS_KEY_ID=AKIAFAKEFAKEFAKE12 \
  --env GITHUB_TOKEN=ghp_fakefakefakefakefakefakefakefake0000 --env GH_TOKEN=plainfake --env PLAIN_SETTING=plain \
  --env DEPLOY_CREDS=fakecreds --env PGPASSWORD=fakepg --env AWS_PROFILE=fakeprofile \
  "${sc[@]}" >/dev/null
python3 -I - "$WORK/p5b-$mode.jsonl" "$names" <<'PY'
import json, sys
names = sys.argv[2].split("|"); out = None
for line in open(sys.argv[1]):
    m = json.loads(line)["msg"]
    if isinstance(m, dict) and m.get("type") == "user" and isinstance(m["message"]["content"], list):
        for b in m["message"]["content"]:
            if b.get("type") == "tool_result":
                r = b["content"]; out = " ".join(x.get("text", "") for x in r) if isinstance(r, list) else str(r)
seen = {l.partition("=")[0]: l.partition("=")[2] for l in (out or "").splitlines() if l.partition("=")[0] in names}
for n in names:
    print(f"  {n:<20} {'SURVIVES value=' + seen[n] if n in seen else 'absent'}")
PY
