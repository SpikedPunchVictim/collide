#!/usr/bin/env python3
"""R3 summary of one capture: PreToolUse hook events, host requests, tool results. The user's rewrite wrapper name is masked."""
import json, re, sys, os
mask = os.environ.get("REWRITE_WRAPPER", "")
def clean(s):
    s = s.replace("\n", " | ")
    s = re.sub(r"/private/\S*?/tmp\.[A-Za-z0-9]+", "<scratch>", s)
    return re.sub(r"\b%s\b" % re.escape(mask), "<wrapper>", s, flags=re.I) if mask else s
for p in sys.argv[1:]:
    print("##", os.path.basename(p))
    for l in open(p):
        m = json.loads(l)["msg"]
        if not isinstance(m, dict): continue
        t, st = m.get("type"), m.get("subtype")
        if t == "system" and st == "hook_response" and str(m.get("hook_event")) == "PreToolUse":
            who = "collide-hook" if "collide:" in (m.get("output") or "") else "user-hook"
            print("  hook_response %-12s exit=%s outcome=%s output=%s" % (who, m.get("exit_code"), m.get("outcome"), clean((m.get("output") or "")[:330])))
        elif t == "control_request" and m["request"].get("subtype") == "can_use_tool":
            r = m["request"]; print("  HOST REQUEST %s reason_type=%s reason=%s cmd=%s" % (r["tool_name"], r.get("decision_reason_type"), clean(str(r.get("decision_reason"))[:120]), clean(str(r["input"].get("command", r["input"]))[:80])))
        elif t == "assistant":
            for b in m["message"]["content"]:
                if b.get("type") == "tool_use": print("  tool_use %s %s" % (b["name"], clean(str(b["input"].get("command", ""))[:80])))
        elif t == "user":
            for b in m["message"]["content"] if isinstance(m["message"]["content"], list) else []:
                if isinstance(b, dict) and b.get("type") == "tool_result":
                    c = b["content"]; c = c if isinstance(c, str) else " ".join(x.get("text", "") for x in c)
                    print("  tool_result is_error=%s %s" % (b.get("is_error"), clean(c[:260])))
        elif t == "result":
            print("  result denials=%s cost=%s turns=%s" % (len(m.get("permission_denials") or []), m.get("total_cost_usd"), m.get("num_turns")))
