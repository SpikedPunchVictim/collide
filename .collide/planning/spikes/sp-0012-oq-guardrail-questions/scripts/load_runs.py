"""Read-only loader for Collide's own run records (E1, E2, E7).
Reads <root>/runs/<run>/<phase>/stdout.log and .../journal, and store.db (opened immutable, read-only).
Never writes to <root>. Raw rows go to work/ (git-ignored)."""
import glob, json, os, sqlite3, sys
sys.path.insert(0, os.path.dirname(__file__))
from journal import frames

ROOT = os.path.expanduser('~/Library/Application Support/Collide')

def boards():
    c = sqlite3.connect('file:' + ROOT + '/store/store.db?mode=ro&immutable=1', uri=True)
    return {r[0]: r[1] for r in c.execute('select run, board from runs')}

def worktree_repo_class(run):
    """'second' when the worktree still on disk is a worktree of the second repo (by its .git file), else None."""
    g = os.path.join(ROOT, 'workspaces', run, '.git')
    try:
        t = open(g).read()
    except OSError:
        return None
    mark = os.environ.get('SECOND_REPO_MARK', '').lower()  # a name found in the second repo's path
    return 'second' if mark and mark in t.lower() else 'collide'

def load():
    runs = []
    bmap = boards()
    for d in sorted(glob.glob(ROOT + '/runs/run-*')):
        run = os.path.basename(d)
        for ph in sorted(os.listdir(d)):
            out = os.path.join(d, ph, 'stdout.log')
            if not os.path.isfile(out): continue
            cwd = None; uses = {}; reqs = []; order = []
            for l in open(out):
                try: j = json.loads(l)
                except Exception: continue
                t = j.get('type')
                if t == 'system' and j.get('subtype') == 'init': cwd = j.get('cwd')
                if t == 'assistant':
                    for b in j['message']['content']:
                        if b.get('type') == 'tool_use':
                            uses[b['id']] = dict(tool=b['name'], input=b.get('input', {}))
                            order.append(b['id'])
                if t == 'control_request' and j['request'].get('subtype') == 'can_use_tool':
                    r = j['request']
                    reqs.append(dict(request_id=j['request_id'], tool=r.get('tool_name'), tool_use_id=r.get('tool_use_id'),
                                     input=r.get('input', {}), blocked_path=r.get('blocked_path'),
                                     reason_type=r.get('decision_reason_type'),
                                     suggestions=r.get('permission_suggestions')))
            # journal: request and answer times (ns) and the answer
            jr = {}; ja = {}
            jp = os.path.join(d, ph, 'journal')
            if os.path.isfile(jp):
                for seq, ts, kind, p in frames(jp):
                    try: j = json.loads(p)
                    except Exception: continue
                    if kind == 1 and j.get('type') == 'control_request' and j['request'].get('subtype') == 'can_use_tool':
                        jr[j['request_id']] = ts
                    if kind == 0 and j.get('type') == 'control_response':
                        r = j['response']; ja[r['request_id']] = (ts, r.get('response', {}).get('behavior'))
            for r in reqs:
                r['t_req_ns'] = jr.get(r['request_id'])
                a = ja.get(r['request_id'])
                r['t_ans_ns'], r['behavior'] = (a if a else (None, None))
            runs.append(dict(run=run, phase=ph, board=bmap.get(run), repo_cls=worktree_repo_class(run), cwd=cwd,
                             uses=uses, order=order, reqs=reqs))
    return runs

if __name__ == '__main__':
    rs = load()
    print(len(rs), 'phases;', sum(len(r['reqs']) for r in rs), 'requests')
