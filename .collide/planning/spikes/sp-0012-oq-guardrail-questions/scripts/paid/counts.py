#!/usr/bin/env python3
"""Per capture: calls by tool, how many reached the host, and the cost. counts.py file.jsonl ..."""
import json, sys, collections
for path in sys.argv[1:]:
    calls, asked, cost = {}, {}, None
    for line in open(path):
        m = json.loads(line)["msg"]
        if not isinstance(m, dict): continue
        if m.get("type") == "assistant":
            for b in m["message"]["content"]:
                if b.get("type") == "tool_use": calls[b["id"]] = b["name"]
        elif m.get("type") == "control_request" and m["request"].get("subtype") == "can_use_tool":
            asked[m["request"]["tool_use_id"]] = m["request"].get("tool_name")
        elif m.get("type") == "result": cost = m.get("total_cost_usd")
    c = collections.Counter(calls.values()); h = collections.Counter(asked.values())
    print(f"{path.split('/')[-1][:-6]:<22} calls={dict(c)} host={dict(h)} cost={cost}")
