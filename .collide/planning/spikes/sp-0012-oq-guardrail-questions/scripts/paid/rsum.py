#!/usr/bin/env python3
"""Per capture: tool calls by name, asks by tool, SandboxNetworkAccess count, turns, cost, and every ask classified
(tool, reason, blocked_path, a one-line command shape). rsum.py file.jsonl [-v]"""
import json, sys, re, collections
path = sys.argv[1]; verbose = "-v" in sys.argv
calls, asks, order, result = {}, {}, [], None
for line in open(path):
    m = json.loads(line)["msg"]
    if not isinstance(m, dict): continue
    if m.get("type") == "assistant":
        for b in m["message"]["content"]:
            if b.get("type") == "tool_use": calls[b["id"]] = (b["name"], b["input"]); order.append(b["id"])
    elif m.get("type") == "control_request" and m["request"].get("subtype") == "can_use_tool":
        asks[m["request"]["tool_use_id"]] = m["request"]
    elif m.get("type") == "result": result = m
def shape(cmd):
    t = []
    if re.search(r"<<-?\s*'?\w+", cmd): t.append("heredoc")
    if re.search(r"(^|[^<>&|])(>>?)\s*[^&\s]", cmd) or re.search(r"\d>", cmd): t.append("redirect")
    if re.search(r"&&|\|\||;", cmd): t.append("compound")
    if re.search(r"\|(?!\|)", cmd): t.append("pipe")
    if re.search(r"\bgit\b.*\s-c\s", cmd): t.append("git -c")
    if re.search(r"\$\(|`", cmd): t.append("subst")
    if re.search(r"\bsed\s+-i", cmd): t.append("sed -i")
    if re.search(r"\bcd\b", cmd): t.append("cd")
    return "+".join(t) or "simple"
c = collections.Counter(calls[i][0] for i in order); a = collections.Counter(asks[i].get("tool_name") for i in asks)
print(f"{path.split('/')[-1][:-6]}: tool_calls={sum(c.values())} {dict(c)} asks={dict(a)} turns={result.get('num_turns') if result else None} "
      f"cost={round(result.get('total_cost_usd'),4) if result else None} sub={result.get('subtype') if result else None}")
for i, r in asks.items():
    name = r.get("tool_name"); inp = r.get("input", {}) or {}
    cmd = inp.get("command") or inp.get("file_path") or inp.get("host") or json.dumps(inp)[:60]
    extra = [k for k in r if k not in ("subtype", "tool_name", "input", "tool_use_id", "display_name", "description", "permission_suggestions")]
    print(f"  ASK {name:<20} reason={r.get('decision_reason_type','-'):<18} blocked_path={'yes' if r.get('blocked_path') else '-'} "
          f"shape={shape(cmd) if name=='Bash' else '-'}" + (f"  cmd={cmd[:150]!r}" if verbose or name == "Bash" else ""))
