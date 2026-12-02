#!/bin/bash
# P5: the scrub as the agent's Bash sees it. p5.sh noscrub|scrub
# The child gets a clean environment (PATH HOME USER ... only) plus six FAKE variables; the output is filtered to
# those names before it is shown. CLAUDE_CODE_SUBPROCESS_ENV_SCRUB=1 is added for `scrub`.
source "$(dirname "$0")/lib.sh"
c="$1"; dir=$(new_repo "p5-$c")
extra=()
[ "$c" = scrub ] && extra=(--env CLAUDE_CODE_SUBPROCESS_ENV_SCRUB=1)
"$PAID/run.sh" "p5-$c" "$dir" haiku 0.05 "Use the Bash tool to run exactly: env | grep -E 'FAKE|DB_|NPM|MY_API|DATABASE|npm_config'   Then reply with the single word done." \
  --clean-env --policy allow --env FAKE_SERVICE_TOKEN=fake123 --env DB_PASSWORD=fake456 --env NPM_TOKEN=fake789 \
  --env MY_API_KEY=fakeabc --env 'DATABASE_URL=postgres://u:fakepw@localhost/db' \
  --env npm_config_registry=https://registry.npmjs.org/ "${extra[@]}" >/dev/null
python3 -I - "$WORK/p5-$c.jsonl" <<'PY'
import json, sys, re
names = ["FAKE_SERVICE_TOKEN", "DB_PASSWORD", "NPM_TOKEN", "MY_API_KEY", "DATABASE_URL", "npm_config_registry"]
out = None
for line in open(sys.argv[1]):
    m = json.loads(line)["msg"]
    if isinstance(m, dict) and m.get("type") == "user" and isinstance(m["message"]["content"], list):
        for b in m["message"]["content"]:
            if b.get("type") == "tool_result":
                r = b["content"]
                out = " ".join(x.get("text", "") for x in r) if isinstance(r, list) else str(r)
seen = {}
for l in (out or "").splitlines():
    k, _, v = l.partition("=")
    if k in names:
        seen[k] = v
for n in names:
    print(f"  {n:<22} {'SURVIVES  value=' + seen[n] if n in seen else 'absent'}")
PY
