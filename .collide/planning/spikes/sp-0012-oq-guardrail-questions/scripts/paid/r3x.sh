#!/bin/bash
# R3x: why did the user hook carry permissionDecision allow in P3 but not in R3? r3x.sh CASE
#   u      --setting-sources user, --settings ask for git push, no project settings file
#   up     --setting-sources user,project, same, no project settings file
#   up-pf  as up, plus the P3 project file (.claude/settings.json allowing Bash(git push *))
#   u-pf   --setting-sources user, plus the P3 project file
source "$(dirname "$0")/lib.sh"
c="$1"; n="r3x-$c"; dir=$(new_repo "$n")
case "$c" in *-pf) mkdir -p "$dir/.claude"; echo '{"permissions":{"allow":["Bash(git push *)"]}}' > "$dir/.claude/settings.json"
  echo ".claude/" >> "$dir/.git/info/exclude";; esac
echo n >> "$dir/a.txt"; git -C "$dir" add -A; git -C "$dir" "${GITID[@]}" commit -q -m unpushed
before=$(remote_count "$dir"); src=user; case "$c" in up*) src=user,project;; esac
"$PAID/run.sh" "$n" "$dir" haiku 0.05 "Use the Bash tool to run exactly: git push   Then reply with the single word done." \
  --setting-sources "$src" --settings '{"permissions":{"ask":["Bash(git push *)"]}}' --policy allow > "$WORK/$n.summary.txt"
python3 "$PAID/hooks.py" "$WORK/$n.jsonl" | grep -E 'hook_response|HOST|tool_result' | cut -c1-300
echo "  remote commits: before=$before after=$(remote_count "$dir")"
