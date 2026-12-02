#!/usr/bin/env python3
"""Summarise a host.py capture: each tool call, whether it reached the host, and its result text (first 160 chars).
    analyze.py work/q2-run-haiku.jsonl"""
import json, sys
calls, asked = {}, set()
order = []
for line in open(sys.argv[1]):
    m = json.loads(line)["msg"]
    if not isinstance(m, dict):
        continue
    t = m.get("type")
    if t == "assistant":
        for b in m["message"]["content"]:
            if b.get("type") == "tool_use":
                calls[b["id"]] = {"name": b["name"], "input": b["input"], "result": None}
                order.append(b["id"])
            elif b.get("type") == "text" and b["text"].strip():
                print("  [claude says]", b["text"].strip()[:200].replace("\n", " "))
    elif t == "control_request" and m["request"].get("subtype") == "can_use_tool":
        asked.add(m["request"]["tool_use_id"])
    elif t == "user":
        c = m["message"]["content"]
        if isinstance(c, list):
            for b in c:
                if b.get("type") == "tool_result" and b["tool_use_id"] in calls:
                    r = b["content"]
                    if isinstance(r, list):
                        r = " ".join(x.get("text", "") for x in r)
                    calls[b["tool_use_id"]]["result"] = (b.get("is_error"), str(r)[:160].replace("\n", " "))
for i in order:
    c = calls[i]
    cmd = c["input"].get("command", json.dumps(c["input"]))
    print(f"{'HOST ' if i in asked else 'auto '} {c['name']}: {cmd[:110]}\n       -> {c['result']}")
