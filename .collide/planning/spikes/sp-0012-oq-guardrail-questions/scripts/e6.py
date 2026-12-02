"""E6: how often files that run code later change (open question 18). Read-only git (GIT_OPTIONAL_LOCKS=0, log/show
only). Repos: Collide, and the owner's local copy of the second repo ("Orchard (stand-in)"; its path is never printed).
Agent-run commits = commits whose author time falls inside a run's start..end window from daemon.log (E1 runs) on
any ref of the repo the run used. Aggregates only -> out/e6.json. Run: python3 -I scripts/e6.py"""
import json, os, re, subprocess, sys, collections
sys.path.insert(0, os.path.dirname(__file__))
from load_runs import ROOT
HERE = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
ENV = dict(os.environ, GIT_OPTIONAL_LOCKS='0')
REPOS = {'collide': os.path.expanduser('~/projects/collide'),
         'orchard': os.environ.get('SECOND_REPO_PATH', '')}
PATTERNS = ['package.json', 'Makefile', '.envrc', '.vscode/tasks.json', '.github/workflows/', '.husky/',
            '.pre-commit-config.yaml', 'build.rs', 'Cargo.toml']

def git(repo, *a):
    return subprocess.run(['git', '-C', repo] + list(a), env=ENV, capture_output=True, text=True, errors='replace').stdout

def hit(path, pat):
    parts = path.split('/')
    if pat.endswith('/'): return pat.rstrip('/') in parts[:-1] if '/' not in pat.rstrip('/') else ('/' + pat) in ('/' + path)
    if '/' in pat: return path == pat or path.endswith('/' + pat)
    return parts[-1] == pat

def commits(repo, *extra):
    out = git(repo, 'log', '--no-merges', '--name-only', '--format=%x01%H %at', *extra)
    res = []
    for blk in out.split('\x01')[1:]:
        lines = blk.split('\n'); h, at = lines[0].split(); res.append((h, int(at), [l for l in lines[1:] if l]))
    return res

def scripts_changed(repo, h, path):
    def sc(rev):
        t = git(repo, 'show', f'{rev}:{path}')
        try: return json.loads(t).get('scripts')
        except Exception: return None
    return sc(h) != sc(h + '^')

def stats(cs, repo=None):
    n = len(cs); d = dict(commits=n)
    for p in PATTERNS: d[p] = sum(any(hit(f, p) for f in fs) for _, _, fs in cs)
    d['any'] = sum(any(hit(f, p) for f in fs for p in PATTERNS) for _, _, fs in cs)
    d['any_except_package_json_and_Cargo.toml'] = sum(any(hit(f, p) for f in fs for p in PATTERNS if p not in ('package.json', 'Cargo.toml')) for _, _, fs in cs)
    if repo:
        pj = [(h, [f for f in fs if hit(f, 'package.json')]) for h, _, fs in cs if any(hit(f, 'package.json') for f in fs)]
        d['package.json_scripts_changed'] = sum(any(scripts_changed(repo, h, f) for f in fl) for h, fl in pj)
    return d

def windows():
    w = {}
    for l in open(ROOT + '/daemon.log', errors='replace'):
        ms, rest = l.split(' ', 1)
        m = re.search(r'phase (run-\d+-\d+)/build: (pending -> running|running -> ended)', rest)
        if m:
            w.setdefault(m.group(1), {})['start' if 'pending' in m.group(2) else 'end'] = int(ms) / 1000
    return w

out = {}
W = windows()
for name, repo in REPOS.items():
    cs = commits(repo)
    out[name] = dict(all=stats(cs, repo))
    out[name]['last_500'] = stats(cs[:500]) if len(cs) > 500 else None
    # agent-run commits: author time inside a run window, on any ref
    allc = commits(repo, '--all')
    sel = {}
    for run, w in W.items():
        if 'start' not in w or 'end' not in w: continue
        for h, at, fs in allc:
            if w['start'] - 5 <= at <= w['end'] + 5: sel.setdefault(h, (h, at, fs))
    agent = list(sel.values())
    out[name]['agent_run_commits'] = stats(agent, repo) if agent else dict(commits=0)
    out[name]['agent_run_commits']['files_per_commit_median'] = sorted(len(f) for _, _, f in agent)[len(agent) // 2] if agent else None
    # how big a commit is, for reference
    fl = sorted(len(f) for _, _, f in cs)
    out[name]['files_per_commit_median_all'] = fl[len(fl) // 2]
json.dump(out, open(HERE + '/out/e6.json', 'w'), indent=1)
print(json.dumps(out, indent=1))
