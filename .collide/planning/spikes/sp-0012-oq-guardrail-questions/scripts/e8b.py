"""E8b: the coarsened allowlist found by e8.py (one rule per directory instead of one per file), plus the Apple git
shim's cache file in the per-user system temp folder. Prints PASS/FAIL per case. Run: python3 -I scripts/e8b.py"""
import os, sys, subprocess, time, re
sys.path.insert(0, os.path.dirname(__file__))
import e8
H = e8.HOME
EXTRA_RW = '(allow file-read* file-write* (regex #"^/private/var/[a-z]+/[^/]+/[^/]+/T/xcrun_db"))'
RULES = list(e8.SEED_SYSTEM + e8.SEED_TOOLCHAIN) + [
    ('subpath', '/opt/homebrew/Cellar'), ('subpath', '/opt/homebrew/lib/node_modules/pnpm'),
    ('subpath', '/opt/homebrew/etc/openssl@3'), ('literal', H + '/.npmrc'), ('literal', '/')]
GIT_RULES = [('literal', H + '/.gitconfig')]
def go(with_xcrun, rules=RULES, label=''):
    body = e8.profile(rules) + (EXTRA_RW + '\n' if with_xcrun else '')
    open(e8.T + '/e8/p.sb', 'w').write(body)
    print('rules: %d seed + %d coarse%s' % (len(e8.SEED_SYSTEM + e8.SEED_TOOLCHAIN), len(rules) - len(e8.SEED_SYSTEM + e8.SEED_TOOLCHAIN), ' + xcrun cache regex' if with_xcrun else ''))
    for name, cmd in e8.CASES.items():
        r = subprocess.run(['sandbox-exec', '-f', e8.T + '/e8/p.sb', '-D', 'WORKTREE=' + e8.WT, '-D', 'TMP=' + e8.TMPD, '-D', 'SECRETS=' + e8.SEC,
                            '-D', 'UID=' + str(os.getuid()), '/bin/sh', '-c', cmd], cwd=e8.WT, env=dict(os.environ, TMPDIR=e8.TMPD), capture_output=True, text=True)
        tail = (r.stdout + r.stderr).strip().splitlines()[-1:] or ['']
        print('  %-4s %-16s rc=%-4s %s' % ('PASS' if r.returncode == 0 else 'FAIL', name, r.returncode, tail[0][:110].replace(e8.T, '<tmp>').replace('/var/' + 'folders', '<systmp>')))
go(False); go(True)
print('with ~/.gitconfig readable:'); go(True, RULES + GIT_RULES)
print('with ~/.gitconfig readable, WITHOUT the xcrun cache regex:'); go(False, RULES + GIT_RULES)
print('without ~/.npmrc readable (it can hold registry tokens): does pnpm still run?')
go(False, [r for r in RULES + GIT_RULES if r[1] != H + '/.npmrc'])
print('narrower toolchain rules: ~/.cargo/bin and ~/.cargo/registry instead of all of ~/.cargo (it holds credentials.toml when logged in)')
narrow = [r for r in RULES + GIT_RULES if r[1] not in (H + '/.cargo', H + '/.npmrc')] + [('subpath', H + '/.cargo/bin'), ('subpath', H + '/.cargo/registry')]
go(False, narrow)
print('negative checks: can the narrow profile read credential-like files? (dd count=0: opens, copies nothing)')
open(e8.T + '/e8/p.sb', 'w').write(e8.profile(narrow))
base = ['sandbox-exec', '-f', e8.S14, '-D', 'WORKTREE=' + e8.WT, '-D', 'TMP=' + e8.TMPD, '-D', 'SECRETS=' + e8.SEC, '-D', 'UID=' + str(os.getuid())]
strict = ['sandbox-exec', '-f', e8.T + '/e8/p.sb', '-D', 'WORKTREE=' + e8.WT, '-D', 'TMP=' + e8.TMPD, '-D', 'SECRETS=' + e8.SEC, '-D', 'UID=' + str(os.getuid())]
for label, rel in (('~/.ssh/known_hosts', '.ssh/known_hosts'), ('~/.aws/config', '.aws/config'), ('~/.zshrc', '.zshrc'), ('~/.config/git/ignore', '.config/git/ignore'), ('~/.gitconfig', '.gitconfig'), ('~/.cargo/env', '.cargo/env')):
    path = os.path.join(H, rel)
    if not os.path.exists(path): print('  %-22s (absent on this machine)' % label); continue
    rcs = [subprocess.run(p + ['/bin/dd', 'if=' + path, 'of=/dev/null', 'bs=1', 'count=0'], capture_output=True).returncode for p in (base, strict)]
    print('  %-22s base.sb (reads open): %s   strict: %s' % (label, 'read' if rcs[0] == 0 else 'denied', 'read' if rcs[1] == 0 else 'denied'))
