#!/usr/bin/env python3
"""Summarise a host.py capture: init permissionMode, each tool call (reached the host or not) with its result text,
classifier-check events, and the result event's cost, stop_reason and modelUsage keys.
    analyze.py work/paid/p1-ask.jsonl [maxlen]"""
import json, sys
maxlen = int(sys.argv[2]) if len(sys.argv) > 2 else 200
calls, asked, order, checks = {}, {}, [], {}
init = result = None
for line in open(sys.argv[1]):
    rec = json.loads(line); m = rec["msg"]
    if not isinstance(m, dict):
        continue
    t = m.get("type")
    if t == "system" and m.get("subtype") == "init":
        init = m
    elif t == "system" and m.get("subtype") == "permission_check_status":
        checks.setdefault(m["tool_use_id"], []).append(m.get("status"))
    elif t == "assistant":
        for b in m["message"]["content"]:
            if b.get("type") == "tool_use":
                calls[b["id"]] = {"name": b["name"], "input": b["input"], "result": None}
                order.append(b["id"])
            elif b.get("type") == "text" and b["text"].strip():
                print("  [claude says]", b["text"].strip()[:maxlen].replace("\n", " "))
    elif t == "control_request" and m["request"].get("subtype") == "can_use_tool":
        asked[m["request"]["tool_use_id"]] = m["request"].get("decision_reason_type", "-")
    elif t == "user":
        c = m["message"]["content"]
        if isinstance(c, list):
            for b in c:
                if b.get("type") == "tool_result" and b["tool_use_id"] in calls:
                    r = b["content"]
                    if isinstance(r, list):
                        r = " ".join(x.get("text", "") for x in r)
                    calls[b["tool_use_id"]]["result"] = (b.get("is_error"), str(r)[:maxlen].replace("\n", " "))
    elif t == "result":
        result = m
if init:
    print("init: permissionMode=%s model=%s" % (init.get("permissionMode"), init.get("model")))
for i in order:
    c = calls[i]
    cmd = c["input"].get("command", json.dumps(c["input"]))
    tag = ("HOST(%s)" % asked[i]) if i in asked else "auto"
    chk = ",".join(checks.get(i, [])) or "-"
    print(f"{tag:<8} {c['name']}: {cmd[:130]!r}  checks={chk}\n         -> {c['result']}")
if result:
    print("result:", json.dumps({k: result.get(k) for k in ("subtype", "is_error", "stop_reason", "num_turns",
          "total_cost_usd", "duration_ms")}), "denials=%d" % len(result.get("permission_denials") or []))
    print("modelUsage models:", list((result.get("modelUsage") or {}).keys()))
