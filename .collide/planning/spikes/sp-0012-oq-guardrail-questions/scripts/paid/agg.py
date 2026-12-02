#!/usr/bin/env python3
"""agg.py PREFIX... : for captures named <PREFIX>-<variant>-<n>.jsonl in work/paid, print per-run and per-variant stats."""
import json, glob, statistics as st, sys, os, collections
W = os.path.join(os.path.dirname(__file__), "../../work/paid")
def stats(path):
    calls, asks, res = collections.Counter(), collections.Counter(), None
    ids = {}
    for line in open(path):
        m = json.loads(line)["msg"]
        if not isinstance(m, dict): continue
        if m.get("type") == "assistant":
            for b in m["message"]["content"]:
                if b.get("type") == "tool_use": calls[b["name"]] += 1
        elif m.get("type") == "control_request" and m["request"].get("subtype") == "can_use_tool": asks[m["request"]["tool_name"]] += 1
        elif m.get("type") == "result": res = m
    bash = asks["Bash"]; edit = asks["Edit"] + asks["Write"] + asks["MultiEdit"]; net = asks["SandboxNetworkAccess"]
    return dict(bash=bash, edit=edit, net=net, other=sum(asks.values()) - bash - edit - net, tools=sum(calls.values()),
                turns=res["num_turns"], cost=res["total_cost_usd"], calls=dict(calls))
for pre in sys.argv[1:]:
    by = collections.defaultdict(list)
    for p in sorted(glob.glob(f"{W}/{pre}-?-?.jsonl")):
        v = os.path.basename(p)[len(pre) + 1]; s = stats(p); by[v].append(s)
        print(f"{os.path.basename(p)[:-6]:<10} bash_asks={s['bash']} edit_asks={s['edit']} net={s['net']} other={s['other']} tools={s['tools']} turns={s['turns']} cost={s['cost']:.3f} {s['calls']}")
    for v, L in sorted(by.items()):
        f = lambda k: f"median {st.median(x[k] for x in L)} range {min(x[k] for x in L)}-{max(x[k] for x in L)}"
        print(f"== {pre} {v} n={len(L)}: bash_asks {f('bash')}; edit_asks {f('edit')}; net {f('net')}; tools {f('tools')}; turns {f('turns')}; "
              f"cost median {st.median(x['cost'] for x in L):.3f} range {min(x['cost'] for x in L):.3f}-{max(x['cost'] for x in L):.3f}")
