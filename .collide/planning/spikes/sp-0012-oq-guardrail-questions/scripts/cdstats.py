"""What the leading `cd` targets (counts only). A `cd <worktree>` is a no-op at the start of a run but resets a
directory a previous call changed. Run: python3 -I scripts/cdstats.py"""
import os, sys, collections
sys.path.insert(0, os.path.dirname(__file__))
from load_runs import load
from guard import scan
c = collections.Counter(); asks = 0
for r in load():
    cwd = r['cwd'] or ''
    for q in r['reqs']:
        if q['tool'] != 'Bash': continue
        asks += 1
        segs, seps, flags, redirs = scan(q['input'].get('command', ''))
        cds = [s for s in segs if s and s[0] == 'cd']
        if not cds: c['no cd'] += 1; continue
        t = cds[0][1] if len(cds[0]) > 1 else ''
        if t == cwd: c['cd to the worktree root (absolute)'] += 1
        elif t.startswith(cwd + '/'): c['cd to a subfolder of the worktree (absolute)'] += 1
        elif t.startswith('/'): c['cd to an absolute path elsewhere'] += 1
        elif t.startswith('..') or '/..' in t: c['cd with ..'] += 1
        else: c['cd to a relative subfolder'] += 1
print('Bash asks', asks); [print(' ', k, v) for k, v in c.most_common()]
