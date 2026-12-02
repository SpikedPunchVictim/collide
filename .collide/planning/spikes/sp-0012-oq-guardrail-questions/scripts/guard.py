"""The draft's (revision 36) command rules, as a small pure classifier. No IO.

Mirrors IMPLEMENTATION_PLAN.md 0.3 and Stage 3e/3g:
  * `scan`        : split a command on unquoted separators; flag shell metacharacters outside plain quotes.
  * `plain_3e`    : Stage 3e's conservative test of plain (one simple command, no metacharacter).
  * `plain_3g`    : Stage 3g's subset (simple commands joined by && || ; | newline; redirects only to /dev/null or
                    a file descriptor). A compound is plain when every part is.
  * `key`         : the "Allow for this run" key (program, plus subcommand for a tool with subcommands).
  * `never`       : the never-list (0.3), `never_q19` the additions open question 19 recommends,
                    `never_q19_other` the ones it names but recommends leaving.
  * `runs_code`   : whether the command runs code the agent could have written.
Judgement calls (where the draft says "and the like" or "known global options") are listed in record.md.
"""
import os, re, shlex

SUBCMD_TOOLS = {'git', 'gh', 'npm', 'pnpm', 'yarn', 'cargo', 'go', 'uv', 'pip', 'docker', 'kubectl'}
# Global options with no value that a subcommand tool may carry before its subcommand (our reading of "known").
KNOWN_GLOBAL = {'git': {'--no-pager', '--no-optional-locks', '-p', '--paginate', '--no-replace-objects'},
                'pnpm': {'--silent', '-s', '--no-color', '-w', '--workspace-root'},
                'npm': {'--silent', '-s', '--no-color', '--offline'},
                'cargo': {'--offline', '--locked', '--frozen', '-q', '--quiet', '--color=never'},
                }
RUNNERS = {'sh', 'bash', 'zsh', 'dash', 'env', 'xargs', 'sudo', 'ssh', 'open', 'npx', 'time', 'timeout', 'nohup',
           'nice', 'stdbuf', 'watch', 'exec', 'eval', 'command', 'builtin', 'osascript', 'doas', 'su', 'script'}
INTERP = {'node', 'python', 'python3', 'perl', 'ruby', 'php', 'deno', 'bun', 'bash', 'sh', 'zsh', 'osascript'}
INLINE = {'-e', '-c', '-p', '--eval', '--print', '-r', '--require'}
NEVER_COVERED = {'cd', 'ln'}
SHELLS = {'sh', 'bash', 'zsh', 'dash', 'python', 'python3', 'node', 'perl', 'ruby', 'php', 'deno', 'bun'}

def strip_heredocs(cmd):
    """Remove heredoc bodies (they are data, not commands). -> (cmd without bodies, number of heredocs)."""
    lines = cmd.split('\n'); out = []; n = 0; i = 0
    while i < len(lines):
        ln = lines[i]; out.append(ln); i += 1
        m = re.search(r"<<-?\s*(['\"]?)([A-Za-z_][\w]*)\1", ln)
        if m:
            n += 1; delim = m.group(2)
            while i < len(lines) and lines[i].strip() != delim: i += 1
            if i < len(lines): out.append(lines[i]); i += 1  # keep the terminator line out of tokens below
            out.pop()  # drop terminator
    return '\n'.join(out), n

def scan(cmd):
    """-> (segments, seps, flags, redirs). segments: token lists. flags: metacharacter reasons.
    redirs: list of (operator, target) seen outside quotes."""
    flags, segs, seps, redirs = set(), [], [], []
    cmd1, nheredoc = strip_heredocs(cmd)
    if nheredoc: flags.add('heredoc')
    # fd duplications and redirects to /dev/null are the 3g subset's own; a metacharacter for 3e
    cmd2 = cmd1
    for pat in (r'(?<![\w"\'])\d?>&\d(?![\w])', r'(?<![\w"\'])\d?>\s*/dev/null\b'):
        if re.search(pat, cmd2): flags.add('meta:redirect'); flags.add('redir_ok')
        cmd2 = re.sub(pat, ' ', cmd2)
    cur, word, has = [], '', False
    q = None
    i, n = 0, len(cmd2)
    def endword():
        nonlocal word, has
        if has: cur.append(word)
        word, has = '', False
    def endseg(sep):
        nonlocal cur
        endword()
        if cur: segs.append(cur)
        cur = []
        seps.append(sep)
    while i < n:
        c = cmd2[i]
        if q == "'":
            if c == "'": q = None
            else: word += c
            has = True; i += 1; continue
        if q == '"':
            if c == '"': q = None
            elif c in '$`': flags.add('meta:' + c); word += c
            elif c in '\\!': flags.add('qmeta:' + c); word += c   # data inside quotes: 3e counts it, the 3g subset does not
            else: word += c
            has = True; i += 1; continue
        if c in ' \t': endword(); i += 1; continue
        if c == "'": q = "'"; has = True; i += 1; continue
        if c == '"': q = '"'; has = True; i += 1; continue
        two = cmd2[i:i+2]
        if two in ('&&', '||'): endseg(two); i += 2; continue
        if c in ';|\n': endseg(c); i += 1; continue
        if c in '<>':
            endword()
            j = i
            while j < n and cmd2[j] in '<>|&': j += 1
            op = cmd2[i:j]
            while j < n and cmd2[j] in ' \t': j += 1
            k = j
            while k < n and cmd2[k] not in ' \t;|&\n<>': k += 1
            tgt = cmd2[j:k].strip('"\'')
            flags.add('meta:redirect'); redirs.append((op, tgt)); i = k; continue
        if c == '&': flags.add('meta:&'); word += c; has = True; i += 1; continue
        if c in '$`\\!(){}': flags.add('meta:' + c); word += c; has = True; i += 1; continue
        if c in '*?[]': flags.add('glob'); word += c; has = True; i += 1; continue
        if c == '~': flags.add('tilde'); word += c; has = True; i += 1; continue
        if c == '#' and not has: flags.add('meta:#'); word += c; has = True; i += 1; continue
        word += c; has = True; i += 1
    if q: flags.add('unterminated_quote')
    endword()
    if cur: segs.append(cur)
    return segs, seps, flags, redirs

def strip_globals(tokens):
    """-> (program, rest_tokens_after_program, global_options_seen, unknown_global). Peels known no-value globals."""
    prog = tokens[0]; rest = tokens[1:]
    glob, unknown = [], False
    if prog in SUBCMD_TOOLS:
        known = KNOWN_GLOBAL.get(prog, set())
        while rest and rest[0].startswith('-'):
            if rest[0] in known: glob.append(rest[0]); rest = rest[1:]
            else: unknown = True; break
    return prog, rest, glob, unknown

# A user-level hook may rewrite every command to `<wrapper> <tool> ...`; a user may have no such hook. Set
# REWRITE_WRAPPER to its word, REWRITE_WRAPPER_OWN to its own subcommands (comma list) and REWRITE_WRAPPER_RUNNER to
# the subcommand that runs another program as given. Unset, nothing is unwrapped.
WRAPPER = os.environ.get('REWRITE_WRAPPER', '')
WRAPPER_OWN = set(filter(None, os.environ.get('REWRITE_WRAPPER_OWN', '').split(',')))
WRAPPER_RUNNER = os.environ.get('REWRITE_WRAPPER_RUNNER', '')

def unwrap_wrapper(tokens):
    """A rewriting hook's `<wrapper> <tool> ...` runs <tool>. -> (tokens, was_wrapped)."""
    if WRAPPER and len(tokens) > 1 and tokens[0] == WRAPPER and tokens[1] not in WRAPPER_OWN \
            and tokens[1] != WRAPPER_RUNNER:
        return tokens[1:], True
    return tokens, False

def key(tokens):
    prog, rest, _, unknown = strip_globals(tokens)
    if prog in SUBCMD_TOOLS:
        if unknown or not rest: return None  # not plain: unknown option before the subcommand (or no subcommand)
        return prog + ' ' + rest[0]
    if WRAPPER and prog == WRAPPER and len(tokens) > 1 and tokens[1] in WRAPPER_OWN: return WRAPPER + ' ' + tokens[1]
    return prog

def in_tree(t, cwd):
    if not t: return True
    if t.startswith('/'): return bool(cwd) and (t == cwd or t.startswith(cwd.rstrip('/') + '/')) and '..' not in t.split('/')
    return not t.startswith('~') and '..' not in t.split('/')

def _bad_arg(t, cwd=None, lenient=False):
    if t.startswith('/') or t.startswith('~'):
        if lenient and in_tree(t, cwd): return None
        return 'abs_path'
    if re.search(r'(^|/)\.\.(/|$)', t): return 'dotdot'
    if t.startswith('-') and '=' in t:
        v = t.split('=', 1)[1]
        if v.startswith(('/', '~', '..')) and not (lenient and in_tree(v, cwd)): return 'option_value_path'
    return None

def segment_reasons(tokens, cwd=None, lenient=False):
    """Reasons one simple command is not plain (Stage 3e's list, minus the metacharacter test).
    lenient=True is a what-if: a `cd` or an absolute path that stays inside the worktree is accepted."""
    r = []
    if not tokens: return ['empty']
    if re.match(r'^[A-Za-z_]\w*=', tokens[0]): r.append('var_assignment'); return r
    prog = tokens[0]
    if '/' in prog: r.append('program_has_slash')
    base = prog
    if base in RUNNERS: r.append('runs_other_programs:' + base)
    if WRAPPER_RUNNER and base == WRAPPER and len(tokens) > 1 and tokens[1] == WRAPPER_RUNNER:
        r.append('runs_other_programs:' + WRAPPER + ' ' + WRAPPER_RUNNER)
    if base in INTERP and any(t in INLINE for t in tokens[1:]): r.append('inline_code')
    if base in INTERP and len(tokens) > 1 and tokens[1] == '-': r.append('inline_code')  # script from stdin
    if base in NEVER_COVERED:
        if not (lenient and base == 'cd' and len(tokens) == 2 and in_tree(tokens[1], cwd)): r.append('never_covered:' + base)
        else: return r
    p, rest, _, unknown = strip_globals(tokens)
    if p in SUBCMD_TOOLS and unknown: r.append('unknown_global_option')
    sub = rest[0] if (p in SUBCMD_TOOLS and rest) else None
    if p == 'npm' and sub == 'exec': r.append('runs_other_programs:npm exec')
    if p == 'pnpm' and sub in ('exec', 'dlx'): r.append('runs_other_programs:pnpm ' + sub)
    if p == 'find' and any(t in ('-exec', '-execdir', '-ok', '-okdir') for t in tokens): r.append('option_carries_command')
    if p == 'git' and sub == 'rebase' and any(t in ('--exec', '-x') or t.startswith('--exec=') for t in tokens): r.append('option_carries_command')
    if p == 'git' and sub == 'bisect' and 'run' in rest: r.append('option_carries_command')
    if p == 'git' and sub == 'submodule' and 'foreach' in rest: r.append('option_carries_command')
    for t in tokens[1:]:
        b = _bad_arg(t, cwd, lenient)
        if b: r.append(b); break
    return r

def redir_reasons(redirs, flags, cwd, lenient):
    """The 3g subset allows redirects only to /dev/null, a descriptor or a path inside the worktree."""
    r = []
    for op, tgt in redirs:
        if op.startswith('<<'):
            if not lenient: r.append('heredoc')
        elif op.startswith('<'):
            if not (lenient and in_tree(tgt, cwd)): r.append('redirect_in')
        else:
            if not in_tree(tgt, cwd): r.append('redirect_out_outside')
    return r

def classify(cmd, cwd=None):
    """-> dict of features for one Bash command. A rewriting hook's wrapper is unwrapped (see WRAPPER)."""
    segs0, seps, flags, redirs = scan(cmd)
    segs, wrapped = [], 0
    for s in segs0:
        t, w = unwrap_wrapper(s); segs.append(t); wrapped += w
    meta3e = sorted(f for f in flags if f.startswith(('meta:', 'qmeta:', 'glob', 'tilde', 'unterminated')))
    compound = len(segs) > 1
    out = dict(segs=len(segs), seps=seps, compound=compound, wrapped=wrapped, heredoc='heredoc' in flags,
               programs=[s[0] for s in segs], flags=sorted(flags))
    # Stage 3e as written: one simple command, no metacharacter, every segment test passes
    r3e = list(meta3e) + (['compound'] if compound else []) + [x for s in segs for x in segment_reasons(s, cwd, False)]
    if not segs: r3e.append('empty')
    out['reasons_3e'] = r3e; out['plain_3e'] = not r3e
    # Stage 3g as written: parts joined by && || ; | newline; redirects only to /dev/null, fd or inside the tree
    for name, lenient in (('3g', False), ('3gx', True)):
        meta = [m for m in meta3e if m != 'meta:redirect' and not m.startswith('qmeta:')]
        r = list(meta) + redir_reasons(redirs, flags, cwd, lenient)
        r += [x for s in segs for x in segment_reasons(s, cwd, lenient)]
        if not segs: r.append('empty')
        out['reasons_' + name] = r; out['plain_' + name] = not r
    # keys: lenient drops an in-tree `cd` part (it is a no-op for the allow)
    out['keys'] = [key(s) for s in segs]
    out['keys_x'] = [key(s) for s in segs if not (s[0] == 'cd' and len(s) == 2 and in_tree(s[1], cwd))]
    nv = never(segs, seps, cmd)
    out['never'], out['never_q19'], out['never_q19_other'] = nv
    # what the never-list would see if `<wrapper> <git|gh|...>` were NOT unwrapped (a prefix rule on `git push`)
    nv_raw = never(segs0, seps, cmd)
    out['never_if_wrapped_unseen'] = bool(nv[0] and not nv_raw[0])
    out['runs_code'] = runs_code(segs)
    out['ssh_net'] = ssh_net(segs)
    return out

GH_WRITE = {'create', 'merge', 'close', 'comment', 'edit', 'delete', 'reopen', 'review', 'ready', 'transfer', 'lock',
            'unlock', 'upload', 'fork', 'rename', 'archive', 'set', 'remove', 'run', 'cancel', 'rerun', 'enable',
            'disable', 'sync', 'pin', 'unpin', 'develop', 'checkout'}
KUBE_WRITE = {'apply', 'delete', 'create', 'patch', 'replace', 'scale', 'rollout', 'edit', 'exec', 'drain', 'cordon',
              'taint', 'label', 'annotate', 'set', 'run', 'expose', 'autoscale'}

def never(segs, seps, cmd):
    base, q19, q19o = [], [], []
    for idx, s in enumerate(segs):
        p, rest, glob, unknown = strip_globals(s)
        sub = rest[0] if rest else None
        if p == 'git':
            # git's own value-taking globals are scanned in the whole token list
            toks = s[1:]
            sub = next((t for t in toks if not t.startswith('-') and toks.index(t) == 0 or False), sub)
            gsub = None; k = 0
            while k < len(toks):
                t = toks[k]
                if t in ('-C', '--git-dir', '--work-tree'):
                    val = toks[k+1] if k + 1 < len(toks) else ''
                    if val.startswith(('/', '~')) or '..' in val.split('/'): base.append('git -C/--git-dir outside')
                    k += 2; continue
                if t.startswith('--git-dir=') or t.startswith('--work-tree='):
                    val = t.split('=', 1)[1]
                    if val.startswith(('/', '~')) or '..' in val.split('/'): base.append('git -C/--git-dir outside')
                    k += 1; continue
                if t == '-c' or (t.startswith('-c') and len(t) > 2 and '=' in t): base.append('git -c'); k += 2 if t == '-c' else 1; continue
                if t.startswith('-'): k += 1; continue
                gsub = t; break
            sub = gsub
            if sub in ('push', 'remote', 'config', 'worktree', 'update-ref', 'filter-branch'): base.append('git ' + sub)
            if sub in ('send-pack', 'credential', 'maintenance'): q19.append('git ' + sub)
            if sub == 'lfs' and 'push' in s: q19.append('git lfs push')
            if sub == 'branch' and any(t in ('-f', '--force', '-D') for t in s): q19.append('git branch -f/-D')
            if sub == 'reset' and '--hard' in s: q19o.append('git reset --hard')
            if sub == 'clean': q19o.append('git clean')
        elif p == 'gh':
            toks = [t for t in s[1:] if not t.startswith('-')]
            if rest and rest[0].startswith('-'): base.append('gh option before verb (not plain)')
            if len(toks) >= 2 and toks[1] in GH_WRITE: base.append('gh write verb')
            if toks and toks[0] == 'api' and any(t in ('-X', '--method', '-f', '-F', '--field', '--raw-field', '--input') for t in s):
                base.append('gh write verb')
            if toks[:2] == ['pr', 'create']: q19.append('gh pr create')
        elif p in ('npm', 'pnpm', 'cargo') and sub == 'publish': base.append(p + ' publish')
        elif p == 'yarn' and (sub == 'publish' or rest[:2] == ['npm', 'publish']): q19.append('yarn publish')
        elif p == 'uv' and sub == 'publish': q19.append('uv publish')
        elif p == 'docker':
            if sub == 'run' and any(t in ('-v', '--volume', '--mount', '--privileged') or t.startswith(('--volume=', '--mount=')) for t in s):
                base.append('docker run mount/privileged')
            if sub == 'push': q19.append('docker push')
        elif p == 'kubectl' and sub in KUBE_WRITE: q19.append('kubectl write')
        # pipe into a shell or interpreter
        if idx > 0 and seps[idx-1] == '|' and s and s[0] in SHELLS: base.append('pipe into shell/interpreter')
    return sorted(set(base)), sorted(set(q19)), sorted(set(q19o))

CODE_SUBS = {'pnpm': None, 'npm': {'run', 'test', 'start', 'build', 'install', 'ci', 'exec', 'run-script', 'rebuild', 'i'},
             'yarn': None, 'cargo': {'build', 'test', 'check', 'run', 'clippy', 'bench', 'doc', 'install', 'b', 't', 'c', 'r'},
             'go': {'build', 'test', 'run', 'vet', 'generate', 'install'}, 'uv': {'run'}, 'pip': {'install'}}
CODE_PROGS = {'make', 'cmake', 'gradle', 'mvn', 'npx', 'vitest', 'tsc', 'jest', 'playwright', 'eslint', 'prettier'}
READONLY_PNPM = {'ls', 'list', 'why', 'outdated', 'config', 'store', 'root', 'bin', 'help', 'audit'}

def runs_code(segs):
    for s in segs:
        if not s: continue
        p, rest, _, _ = strip_globals(s)
        sub = rest[0] if rest else None
        if p == 'pnpm' and sub not in READONLY_PNPM: return True
        if p == 'yarn': return True
        if p in CODE_SUBS and CODE_SUBS[p] and sub in CODE_SUBS[p]: return True
        if p in CODE_PROGS: return True
        if p in ('node', 'python', 'python3', 'ruby', 'perl', 'bash', 'sh', 'zsh', 'deno', 'bun') and \
                any(not t.startswith('-') for t in s[1:]) and not any(t in INLINE for t in s[1:]): return True
        if p in INTERP and any(t in INLINE for t in s[1:]): return True
        if p.startswith('./') or p.startswith('../'): return True
    return False

def ssh_net(segs):
    for s in segs:
        if not s: continue
        p, rest, _, _ = strip_globals(s)
        sub = rest[0] if rest else None
        if p in ('ssh', 'scp', 'sftp'): return 'ssh'
        if p == 'git' and sub in ('fetch', 'pull', 'push', 'clone', 'ls-remote', 'remote'): return 'git-' + sub
    return None
