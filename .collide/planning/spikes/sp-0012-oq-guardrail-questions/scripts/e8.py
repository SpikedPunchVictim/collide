"""E8: deny reads by default. Iteratively builds the smallest read allowlist that lets a set of commands pass.
Profile: S14's base.sb (writes only to WT and TMP; no network but loopback) + (deny file-read*) + allow rules.
Each round runs the commands, reads the sandbox's denial reports for the commands' processes, and adds one rule per
distinct denied path (coarsened to its directory when many siblings are denied). Time-boxed. Run: python3 -I scripts/e8.py"""
import os, re, subprocess, sys, time, json, collections
HERE = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
T = open(HERE + '/work/scratch-dir.txt').read().strip()
S14 = HERE + '/../sp-0011-gr-run-guardrails/scripts/sb/base.sb'
HOME = os.path.expanduser('~')
WT, TMPD, SEC = T + '/e8/wt', T + '/e8/tmp', T + '/e8/sec'
for d in (WT, TMPD, SEC): os.makedirs(d, exist_ok=True)
TIMEBOX = float(os.environ.get('E8_MINUTES', '30')) * 60
t0 = time.time()

def setup():
    sh = lambda c: subprocess.run(c, shell=True, cwd=WT, capture_output=True, text=True)
    if not os.path.exists(WT + '/.git'):
        sh('git init -q -b main && git config user.name s && git config user.email s@example.invalid && echo a > a.txt && git add a.txt && git commit -q -m init')
    open(WT + '/package.json', 'w').write('{"name":"t","version":"1.0.0","private":true,"scripts":{"hello":"node -e \\"console.log(1)\\""}}')
    os.makedirs(WT + '/c/src', exist_ok=True)
    open(WT + '/c/Cargo.toml', 'w').write('[package]\nname = "tiny"\nversion = "0.1.0"\nedition = "2021"\n[dependencies]\nitoa = "=1.0.18"\n')
    open(WT + '/c/src/main.rs', 'w').write('fn main() { let mut b = itoa::Buffer::new(); println!("{}", b.format(42u32)); }\n')
setup()
CASES = {
    'git status':   'git status --short',
    'git add+commit': 'echo b$RANDOM > b.txt && git add b.txt && git commit -q -m b',
    'node -e':      'node -e "console.log(1+1)"',
    'pnpm run':     'pnpm run hello',
    'cargo build':  'cd c && CARGO_TARGET_DIR=%s/target cargo build --offline' % TMPD,
}
if os.environ.get('E8_CASES'): CASES = {k: v for k, v in CASES.items() if k in os.environ['E8_CASES'].split(',')}
import shutil
NODE_DIR = os.path.dirname(os.path.realpath(shutil.which('node')))
SEED_SYSTEM = [('subpath', x) for x in ('/usr', '/bin', '/sbin', '/System', '/Library', '/private/etc', '/dev', '/private/var/db')]
SEED_TOOLCHAIN = [('subpath', HOME + '/.cargo'), ('subpath', HOME + '/.rustup'), ('subpath', os.path.dirname(NODE_DIR)),
                  ('subpath', HOME + '/Library/pnpm'), ('subpath', HOME + '/.npm'), ('subpath', HOME + '/Library/Caches/pnpm')]
NOISE = {'logd_helper', 'promotedcontentd', 'mds', 'mds_stores', 'trustd', 'mdworker_shared', 'distnoted', 'cfprefsd',
         'syspolicyd', 'xpcproxy', 'launchd', 'sandboxd', 'usermanagerd', 'corespeechd', 'rm'}
META_OPEN = os.environ.get('E8_META', 'open') == 'open'   # file-read-metadata (stat) allowed everywhere

def profile(rules):
    body = open(S14).read()
    body += '\n(deny file-read*)\n'
    if META_OPEN: body += '(allow file-read-metadata)\n'
    for kind, p in rules:
        body += '(allow file-read* (%s "%s"))\n' % (kind, p)
    body += '(allow file-read* (subpath "%s") (subpath "%s"))\n' % (WT, TMPD)
    body += '(allow file-map-executable (subpath "/usr") (subpath "/System") (subpath "/bin"))\n'
    return body

def run_case(cmd, rules):
    prof = profile(rules); path = T + '/e8/p.sb'; open(path, 'w').write(prof)
    env = dict(os.environ, TMPDIR=TMPD)
    start = time.strftime('%Y-%m-%d %H:%M:%S')
    r = subprocess.run(['sandbox-exec', '-f', path, '-D', 'WORKTREE=' + WT, '-D', 'TMP=' + TMPD, '-D', 'SECRETS=' + SEC,
                        '-D', 'UID=' + str(os.getuid()), '/bin/sh', '-c', cmd], cwd=WT, env=env, capture_output=True, text=True, timeout=120)
    return r.returncode, (r.stdout + r.stderr).strip().splitlines()[-1:] , start

def denials(start, procs):
    out = subprocess.run(['log', 'show', '--start', start, '--style', 'compact', '--predicate',
                          'sender == "Sandbox" AND eventMessage CONTAINS "deny"'], capture_output=True, text=True).stdout
    found = collections.OrderedDict()
    for l in out.splitlines():
        m = re.search(r'Sandbox: (\S+?)\((\d+)\) deny\(\d+\) (file-read-data|file-read-xattr|file-map-executable|file-read\*|file-read-metadata) (.*)$', l)
        if not m: continue
        name, pid, op, path = m.groups()
        if True:
            found[(op, path)] = name
    return found

def main():
    rules = list(SEED_SYSTEM + SEED_TOOLCHAIN); added = []
    seed_n = len(rules)
    rnd = 0
    results = {}
    while time.time() - t0 < TIMEBOX:
        rnd += 1; failing = []; newdeny = collections.OrderedDict()
        for name, cmd in CASES.items():
            rc, tail, start = run_case(cmd, rules)
            results[name] = (rc, tail)
            time.sleep(1.5)
            d = denials(start, None)
            for (op, path), proc in d.items():
                if proc in NOISE or op == 'file-read-metadata': continue
                if any(path == r[1] or path.startswith(r[1].rstrip('/') + '/') for r in rules if r[0] == 'subpath'): continue
                if any(path == r[1] for r in rules if r[0] == 'literal'): continue
                newdeny[(op, path)] = (name, proc)
            if rc != 0: failing.append(name)
        print('round', rnd, 'failing:', failing or 'none', '| new denied read paths:', len(newdeny))
        for (op, path), (case, proc) in newdeny.items():
            print('   ', op, path.replace(HOME, '~').replace(T, '<tmp>')[:140], '<-', proc, 'in', case)
        if not newdeny: break
        for (op, path), (case, proc) in newdeny.items():
            rules.append(('literal', path)); added.append((op, path, proc, case))
    print('final: seed rules', seed_n, '+ added', len(added), '=', len(rules), '| cases:', {k: v[0] for k, v in results.items()})
    json.dump(dict(seed=seed_n, added=[(o, p.replace(HOME, '~').replace(T, '<tmp>'), pr, c) for o, p, pr, c in added], rounds=rnd,
                   results={k: v[0] for k, v in results.items()}, minutes=round((time.time() - t0) / 60, 1)),
              open(HERE + '/out/e8.json', 'w'), indent=1)

if __name__ == '__main__': main()
