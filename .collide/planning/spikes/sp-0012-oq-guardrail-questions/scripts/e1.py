"""E1 (and the E7 count): replay the real permission asks against the draft's rules. Prints aggregates only; the
per-ask rows (commands redacted) go to work/e1-rows.jsonl. Run: python3 -I scripts/e1.py"""
import json, os, re, sys, collections
sys.path.insert(0, os.path.dirname(__file__))
from load_runs import load
from guard import classify

HERE = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
os.makedirs(HERE + '/work', exist_ok=True); os.makedirs(HERE + '/out', exist_ok=True)
TIERS = (('3e', 'plain_3e', 'keys'), ('3g', 'plain_3g', 'keys'), ('3gx', 'plain_3gx', 'keys_x'), ('free', 'plain_free', 'keys_x'))

def group(r):
    if r['repo_cls'] == 'second': return 'orchard'
    if r['board'] in ('board-1', 'board-3', 'board-5', 'board-6'): return 'collide'
    return 'unattributed'

def redact(cmd):
    return ''.join('<path>' if t.startswith(('/', '~', '"/')) or '/Us' 'ers/' in t or '/private/' in t else t
                   for t in re.split(r'(\s+)', cmd))

runs = load()
rows, quiet = [], []   # asks, and Bash calls that never asked
for r in runs:
    r['group'] = group(r); cwd = r['cwd'] or ''
    asked = {q['tool_use_id'] for q in r['reqs'] if q['tool'] == 'Bash'}
    for q in r['reqs']:
        row = dict(run=r['run'], group=r['group'], board=r['board'], tool=q['tool'], behavior=q['behavior'])
        if q['tool'] == 'Bash':
            cmd = q['input'].get('command', ''); bp = q['blocked_path']
            row.update(classify(cmd, cwd))
            row['blocked_outside'] = bool(bp) and not (bp == cwd or bp.startswith(cwd + '/'))
            row['blocked_inside'] = bool(bp) and not row['blocked_outside']
            row['sandbox_override'] = bool(q['input'].get('dangerouslyDisableSandbox'))
            for _, pk, _ in TIERS:
                if row['blocked_outside']: row[pk] = False   # the host-added rule: blocked_path outside makes it not plain
            row['plain_free'] = True   # ceiling: every part keyed whatever its form; only the never-list still asks
            row['cmd_redacted'] = redact(cmd)
        rows.append(row)
    for k, u in r['uses'].items():
        if u['tool'] == 'Bash' and k not in asked:
            c = classify(u['input'].get('command', ''), cwd); c.update(run=r['run'], group=r['group']); quiet.append(c)
with open(HERE + '/work/e1-rows.jsonl', 'w') as f:
    for x in rows: f.write(json.dumps(x) + '\n')

def simulate(rr, pk, kk, held):
    """Asks when each key needs one 'Allow for this run' (the first ask per key); held = keys already allowed."""
    asks = 0
    for x in rr:
        if x['tool'] != 'Bash': asks += 1; continue
        keys = x[kk]
        offered = x[pk] and not x['never'] and x['segs'] > 0 and all(keys)
        if offered and all(k in held for k in keys): continue
        asks += 1
        if offered: held.update(keys)
    return asks

def report(label, rs):
    ids = {r['run'] for r in rs}
    sel = [x for x in rows if x['run'] in ids]
    bash = [x for x in sel if x['tool'] == 'Bash']; other = [x for x in sel if x['tool'] != 'Bash']
    q = [x for x in quiet if x['run'] in ids]
    d = dict(label=label, runs=len(ids), asks=len(sel), asks_bash=len(bash), asks_nonbash=len(other),
             nonbash_tools=dict(collections.Counter(x['tool'] for x in other)),
             allowed=sum(x['behavior'] == 'allow' for x in sel), denied=sum(x['behavior'] == 'deny' for x in sel),
             unanswered=sum(x['behavior'] is None for x in sel),
             bash_no_ask=len(q), bash_total=len(bash) + len(q))
    d['bash_compound'] = sum(x['compound'] for x in bash)
    d['bash_heredoc'] = sum(x['heredoc'] for x in bash)
    d['bash_starts_cd'] = sum(1 for x in bash if x['programs'] and x['programs'][0] == 'cd')
    d['bash_wrapped'] = sum(1 for x in bash if x['wrapped'])
    for t, pk, kk in TIERS:
        d['plain_' + t] = sum(x[pk] for x in bash)
        per = 0; across = 0; held_b = collections.defaultdict(set)
        for r in sorted(rs, key=lambda r: r['run']):
            rr = [x for x in rows if x['run'] == r['run']]
            per += simulate(rr, pk, kk, set())
            across += simulate(rr, pk, kk, held_b[r['board'] or r['group']])
        d['asks_per_run_key_' + t] = per; d['asks_across_runs_key_' + t] = across
        d['reasons_' + t] = dict(collections.Counter(re.sub(r':.*', '', y) for x in bash for y in set(x.get('reasons_' + t, []))).most_common())
    d['never'] = sum(bool(x['never']) for x in bash + q); d['never_q19'] = sum(bool(x['never_q19']) for x in bash + q)
    d['never_q19_other'] = sum(bool(x['never_q19_other']) for x in bash + q)
    d['never_if_wrapped_unseen'] = sum(x['never_if_wrapped_unseen'] for x in bash + q)
    d['runs_code'] = sum(x['runs_code'] for x in bash); d['runs_code_all_bash'] = sum(x['runs_code'] for x in bash + q)
    d['blocked_outside'] = sum(x['blocked_outside'] for x in bash); d['blocked_inside'] = sum(x['blocked_inside'] for x in bash)
    d['sandbox_override'] = sum(x['sandbox_override'] for x in bash)
    d['ssh_net'] = dict(collections.Counter(x['ssh_net'] for x in bash + q if x['ssh_net']))
    # keys offered under 3gx, and how many of the offered asks run agent-written code
    offered = [x for x in bash if x['plain_3gx'] and not x['never']]
    d['gx_offered_asks'] = len(offered)
    d['gx_offered_runs_code'] = sum(x['runs_code'] for x in offered)
    d['gx_distinct_keys'] = len({k for x in offered for k in x['keys_x']})
    d['gx_top_keys'] = dict(collections.Counter(k for x in offered for k in set(x['keys_x'])).most_common(12))
    d['never_forms'] = dict(collections.Counter(y for x in bash + q for y in x['never']))
    d['never_q19_forms'] = dict(collections.Counter(y for x in bash + q for y in x['never_q19']))
    d['never_q19_other_forms'] = dict(collections.Counter(y for x in bash + q for y in x['never_q19_other']))
    return d

out = dict(by_run={})
for r in runs:
    rr = [x for x in rows if x['run'] == r['run']]; bash = [x for x in rr if x['tool'] == 'Bash']
    sims = {}
    for t, pk, kk in TIERS: sims[t] = simulate(rr, pk, kk, set())
    out['by_run'][r['run']] = dict(group=r['group'], board=r['board'], phases=1, bash_total=len(bash) + sum(1 for x in quiet if x['run'] == r['run']),
                                  bash_no_ask=sum(1 for x in quiet if x['run'] == r['run']), asks=len(rr), asks_bash=len(bash),
                                  keyed=sims, plain_3e=sum(x['plain_3e'] for x in bash), plain_3gx=sum(x['plain_3gx'] for x in bash))
dog = ('run-1796173885693-0', 'run-1796183856325-1', 'run-1796184890165-2')
out['all'] = report('all 17 runs', runs)
for g in ('collide', 'orchard', 'unattributed'): out[g] = report(g, [r for r in runs if r['group'] == g])
out['dogfood'] = report('dogfood 2026-11-30', [r for r in runs if r['run'] in dog])
out['collide_with_asks'] = report('collide runs that asked', [r for r in runs if r['group'] == 'collide' and r['reqs']])
out['phases_per_run'] = dict(collections.Counter(len({x['phase'] for x in runs if x['run'] == r['run']}) for r in runs))
out['phase_names'] = sorted({r['phase'] for r in runs})
json.dump(out, open(HERE + '/out/e1.json', 'w'), indent=1)
