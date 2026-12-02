#!/usr/bin/env python3
"""calls.py file.jsonl... : every Bash call of each capture, ASK(reason)/auto, with features, command on one line.
Features: nl=number of lines, hd=heredoc, rd=redirect (> or >> to a path), cp=compound (&& || ;), pp=pipe, gc=git -c,
sed=sed -i, sub=$() or backticks, cd=cd."""
import json, sys, re, os
def feats(c):
    f = []
    f.append(f"nl={c.count(chr(10))+1}")
    if re.search(r"<<-?\s*['\"]?\w+", c): f.append("hd")
    if re.search(r"(?<![<>&|0-9])>>?\s*[^&\s>]", re.sub(r"2>&1|>/dev/null", "", c)): f.append("rd")
    if re.search(r"&&|\|\||;|\n", c): f.append("cp")
    if re.search(r"(?<!\|)\|(?!\|)", c): f.append("pp")
    if re.search(r"\bgit\b[^|;&]*\s-c\s", c): f.append("gc")
    if re.search(r"\bsed\s+-i", c): f.append("sed")
    if re.search(r"\$\(|`", c): f.append("sub")
    if re.search(r"\bcd\b", c): f.append("cd")
    return ",".join(f)
for p in sys.argv[1:]:
    calls, asks = {}, {}
    for line in open(p):
        m = json.loads(line)["msg"]
        if not isinstance(m, dict): continue
        if m.get("type") == "assistant":
            for b in m["message"]["content"]:
                if b.get("type") == "tool_use" and b["name"] == "Bash": calls[b["id"]] = b["input"]
        elif m.get("type") == "control_request" and m["request"].get("subtype") == "can_use_tool":
            asks[m["request"]["tool_use_id"]] = m["request"]
    print("##", os.path.basename(p)[:-6])
    for i, inp in calls.items():
        c = inp.get("command", "")
        r = asks.get(i)
        tag = f"ASK({r.get('decision_reason_type','-')},bp={'y' if r.get('blocked_path') else 'n'})" if r else "auto"
        print(f"  {tag:<24} [{feats(c)}] {c[:170].replace(chr(10),' ⏎ ')!r}")
