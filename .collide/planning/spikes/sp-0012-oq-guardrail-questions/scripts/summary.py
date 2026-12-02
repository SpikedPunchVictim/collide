"""Prints the E1/E7 aggregates the record quotes (reads work/e1-rows.jsonl). No commands are printed."""
import json, collections, os, re
W = os.environ.get('REWRITE_WRAPPER', '')
# the rewriting hook's own read-only subcommands (comma list), keyed `<wrapper> <sub>`
W_RO = {W + ' ' + s for s in os.environ.get('REWRITE_WRAPPER_READONLY', '').split(',') if W and s}
rows = [json.loads(l) for l in open('work/e1-rows.jsonl')]
bash = [x for x in rows if x['tool'] == 'Bash']
DOG = {'run-1796173885693-0', 'run-1796183856325-1', 'run-1796184890165-2'}
def block(label, sel):
    n = len(sel)
    print('==', label, 'Bash asks:', n)
    for t in ('3e', '3g', '3gx'):
        k = 'plain_' + t; p = sum(x[k] for x in sel)
        print('  plain under', t, p, 'not plain', n - p, '%.0f%%' % (100 * (n - p) / n if n else 0))
    for t in ('3e', '3gx'):
        c = collections.Counter(re.sub(r':.*', '', y) for x in sel for y in set(x['reasons_' + t]))
        print('  reasons', t, dict(c.most_common()))
    print('  runs agent-written code (files):', sum(x['runs_code'] for x in sel), '| inline script in the command (python3 -/-c, node -e):',
          sum(any(r == 'inline_code' for r in x['reasons_3e']) for x in sel), '| either:',
          sum(x['runs_code'] or any(r == 'inline_code' for r in x['reasons_3e']) for x in sel))
    print('  compound:', sum(x['compound'] for x in sel), 'starts with cd:', sum(1 for x in sel if x['programs'] and x['programs'][0] == 'cd'),
          'heredoc:', sum(x['heredoc'] for x in sel), 'wrapped parts:', sum(x['wrapped'] > 0 for x in sel))
    print('  never:', sum(bool(x['never']) for x in sel), 'q19:', sum(bool(x['never_q19']) for x in sel), 'q19 other:', sum(bool(x['never_q19_other']) for x in sel))
    # asks the read-only ceiling would remove: every part a read-only program
    RO = {'cat', 'head', 'tail', 'sed', 'grep', 'rg', 'ls', 'wc', 'cut', 'sort', 'uniq', 'pwd', 'echo', 'cd', 'tr', 'which', 'true',
          'git status', 'git log', 'git diff', 'git show',
          'git ls-files', 'git check-ignore', 'git stash', 'git branch', 'git rev-parse', 'file', 'basename', 'dirname', 'diff', 'find', 'test'} | W_RO
    ro = 0
    for x in sel:
        if all((k in RO) for k in x['keys']) and not x['heredoc'] and 'redirect_out_outside' not in x['reasons_3gx'] \
           and not any(f.startswith('meta:redirect') for f in x['flags']) and x['segs']: ro += 1
    print('  asks where every part is a read-only program (no redirect, no heredoc):', ro)
block('all', bash)
block('dogfood', [x for x in bash if x['run'] in DOG])
block('collide group', [x for x in bash if x['group'] == 'collide'])
block('orchard group', [x for x in bash if x['group'] == 'orchard'])
# per-run distinct offered keys under 3gx (what a second role would ask again, at most)
per = collections.defaultdict(set)
for x in bash:
    if x['plain_3gx'] and not x['never']:
        per[x['run']].update(x['keys_x'])
print('distinct 3gx keys per run with asks:', {r[4:]: len(v) for r, v in per.items()})
tot_by_run = collections.Counter(x['run'] for x in rows)
print('asks per run:', {r[4:]: n for r, n in tot_by_run.items()})
# distinct keys overall and share covered by top keys (free tier)
keys = collections.Counter(k for x in bash for k in set(x['keys_x']) if k)
print('free-tier distinct keys:', len(keys), 'top:', keys.most_common(8))
print('key frequency: keys seen once:', sum(1 for v in keys.values() if v == 1), 'of', len(keys))
