#!/usr/bin/env python3
"""For a capture: which tool calls had a system/permission_check_status (the auto-mode classifier running), how long
the check took (wall time between its 'checking' and 'done' lines, from the host's own clock), and whether the call
reached the host. checks.py work/q2-run-haiku.jsonl"""
import json, sys
calls, status, asked = {}, {}, set()
for line in open(sys.argv[1]):
    rec = json.loads(line); m = rec["msg"]
    if not isinstance(m, dict):
        continue
    if m.get("type") == "assistant":
        for b in m["message"]["content"]:
            if b.get("type") == "tool_use":
                calls[b["id"]] = b["input"].get("command", json.dumps(b["input"]))[:90]
    elif m.get("subtype") == "permission_check_status":
        status.setdefault(m["tool_use_id"], {})[m["status"]] = rec["t"]
    elif m.get("type") == "control_request":
        asked.add(m["request"].get("tool_use_id"))
for i, cmd in calls.items():
    s = status.get(i)
    took = f"{s['done'] - s['checking']:.2f}s" if s and "checking" in s and "done" in s else "-"
    print(f"{'classifier-check' if s else 'no check       '} {took:>6} {'HOST' if i in asked else 'auto'}  {cmd}")
