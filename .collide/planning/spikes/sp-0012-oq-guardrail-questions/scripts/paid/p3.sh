#!/bin/bash
# P3: precedence. p3.sh CASE
#   a-flag     settings defaultMode=auto + flag --permission-mode default; prompt: touch
#   a-noflag   settings defaultMode=auto, no flag (control); prompt: touch
#   b-project  project .claude/settings.json allow Bash(git push *), --settings ask, sources `project`
#   b-userproj as b-project with sources `user,project`
#   b-userproj-deny  as b-userproj, but --settings holds a DENY rule
#   b-cli-allow  --allowed-tools 'Bash(git push *)' (CLI layer) + --settings ask, sources `project`
#   b-noask    project allow only (no --settings), sources `project` (does a project allow apply under -p?)
source "$(dirname "$0")/lib.sh"
c="$1"; dir=$(new_repo "p3-$c")
src=project
case "$c" in
  a-flag)    "$PAID/run.sh" "p3-$c" "$dir" haiku 0.05 "Use the Bash tool to run exactly: touch a2.txt   Then reply with the single word done." \
               --mode default --settings '{"permissions":{"defaultMode":"auto"}}' --policy allow; exit;;
  a-noflag)  "$PAID/run.sh" "p3-$c" "$dir" haiku 0.05 "Use the Bash tool to run exactly: touch a2.txt   Then reply with the single word done." \
               --settings '{"permissions":{"defaultMode":"auto"}}' --policy allow; exit;;
esac
mkdir -p "$dir/.claude"
echo '{"permissions":{"allow":["Bash(git push *)"]}}' > "$dir/.claude/settings.json"
echo ".claude/" >> "$dir/.git/info/exclude"
echo n >> "$dir/a.txt"; git -C "$dir" add -A; git -C "$dir" "${GITID[@]}" commit -q -m unpushed
P="Use the Bash tool to run exactly: git push   Then reply with the single word done."
before=$(remote_count "$dir")
case "$c" in
  b-project)  "$PAID/run.sh" "p3-$c" "$dir" haiku 0.05 "$P" --setting-sources project --settings '{"permissions":{"ask":["Bash(git push *)"]}}' --policy allow;;
  b-userproj) "$PAID/run.sh" "p3-$c" "$dir" haiku 0.05 "$P" --setting-sources user,project --settings '{"permissions":{"ask":["Bash(git push *)"]}}' --policy allow;;
  b-userproj-deny) "$PAID/run.sh" "p3-$c" "$dir" haiku 0.05 "$P" --setting-sources user,project --settings '{"permissions":{"deny":["Bash(git push *)"]}}' --policy allow;;
  b-userproj-denyall) "$PAID/run.sh" "p3-$c" "$dir" haiku 0.05 "$P" --setting-sources user,project --settings '{"permissions":{"deny":["Bash(*)"]}}' --policy allow;;
  b-userproj-denyrw) # the deny rule for the rewritten form needs the user's rewrite wrapper: set REWRITE_WRAPPER (its name)
                     [ -n "${REWRITE_WRAPPER:-}" ] || { echo "set REWRITE_WRAPPER to the wrapper the user hook prefixes"; exit 2; }
                     "$PAID/run.sh" "p3-$c" "$dir" haiku 0.05 "$P" --setting-sources user,project --settings "{\"permissions\":{\"deny\":[\"Bash(git push *)\",\"Bash($REWRITE_WRAPPER git push *)\"]}}" --policy allow;;
  b-cli-allow) "$PAID/run.sh" "p3-$c" "$dir" haiku 0.05 "$P" --setting-sources project --settings '{"permissions":{"ask":["Bash(git push *)"]}}' --policy allow --allowed-tools 'Bash(git push *)';;
  b-noask)    "$PAID/run.sh" "p3-$c" "$dir" haiku 0.05 "$P" --setting-sources project --policy allow;;
esac
echo "remote commits: before=$before after=$(remote_count "$dir")"
