"""E2: ask-to-answer latency from the shim journal (request frame -> control_response frame, both journal-stamped),
cross-checked against daemon.log's 'asks permission' line. Aggregates only. Run: python3 -I scripts/e2.py"""
import json, os, re, sys, statistics, collections
sys.path.insert(0, os.path.dirname(__file__))
from load_runs import load, ROOT
HERE = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))

def pct(v, p):
    v = sorted(v); k = (len(v) - 1) * p; f = int(k); c = min(f + 1, len(v) - 1)
    return v[f] + (v[c] - v[f]) * (k - f)

def rank(v):
    s = sorted(range(len(v)), key=lambda i: v[i]); r = [0] * len(v)
    for pos, i in enumerate(s): r[i] = pos
    return r

def spearman(a, b):
    ra, rb = rank(a), rank(b); n = len(a)
    ma, mb = sum(ra) / n, sum(rb) / n
    num = sum((x - ma) * (y - mb) for x, y in zip(ra, rb))
    den = (sum((x - ma) ** 2 for x in ra) * sum((y - mb) ** 2 for y in rb)) ** .5
    return num / den if den else float('nan')

runs = load()
lat = []   # (run, tool, seconds, command length or None)
unans = 0
for r in runs:
    for q in r['reqs']:
        if q['t_req_ns'] and q['t_ans_ns']:
            n = len(q['input'].get('command', '')) if q['tool'] == 'Bash' else None
            lat.append((r['run'], q['tool'], (q['t_ans_ns'] - q['t_req_ns']) / 1e9, n))
        else: unans += 1
# daemon.log cross-check: each ask line's ms stamp vs the journal's request stamp
log = [l.split(' ', 1) for l in open(ROOT + '/daemon.log', errors='replace') if 'asks permission' in l]
lines = {}
for ms, rest in log:
    m = re.search(r'(run-\d+-\d+)/', rest)
    if m: lines.setdefault(m.group(1), []).append(int(ms))
skew = []
for r in runs:
    reqs = sorted(q['t_req_ns'] for q in r['reqs'] if q['t_req_ns'])
    ls = sorted(lines.get(r['run'], []))
    if len(reqs) == len(ls):
        skew += [ms - ns / 1e6 for ms, ns in zip(ls, reqs)]

def stats(v):
    return dict(n=len(v), median=round(statistics.median(v), 2), p90=round(pct(v, .9), 2), max=round(max(v), 2),
                min=round(min(v), 2), mean=round(sum(v) / len(v), 2))

out = dict(asks_with_answer=len(lat), asks_without=unans, all=stats([x[2] for x in lat]))
dog = ('run-1796173885693-0', 'run-1796183856325-1', 'run-1796184890165-2')
out['dogfood'] = stats([x[2] for x in lat if x[0] in dog])
out['not_dogfood'] = stats([x[2] for x in lat if x[0] not in dog])
out['bash'] = stats([x[2] for x in lat if x[1] == 'Bash']); out['non_bash'] = stats([x[2] for x in lat if x[1] != 'Bash'])
out['by_run'] = {}
for run in sorted({x[0] for x in lat}):
    out['by_run'][run] = stats([x[2] for x in lat if x[0] == run])
out['over'] = {str(t): [sum(1 for x in lat if x[2] > t), sum(1 for x in lat if x[0] in dog and x[2] > t)] for t in (10, 30, 60, 120, 300)}
bl = [(x[3], x[2]) for x in lat if x[3] is not None and x[0] in dog]
out['spearman_len_vs_latency_dogfood'] = round(spearman([a for a, b in bl], [b for a, b in bl]), 2)
# histogram buckets
b = collections.Counter()
for x in lat:
    s = x[2]; b['<2s' if s < 2 else '2-5s' if s < 5 else '5-15s' if s < 15 else '15-30s' if s < 30 else '30-60s' if s < 60 else '60-300s' if s < 300 else '>300s'] += 1
out['buckets'] = dict(b)
out['daemon_log_vs_journal_skew_ms'] = stats(skew) if skew else None
out['daemon_log_ask_lines'] = len(log)
# a person's answer gap vs the model's next request in the dogfood: time the agent waited is the latency itself
json.dump(out, open(HERE + '/out/e2.json', 'w'), indent=1)
print(json.dumps(out, indent=1))
