//! `collide-guard` (Stage 3e): the snapshot's `PreToolUse` hook. Claude's hook input comes in on stdin; the answer goes
//! out on stdout and by exit code. It is a binary of its own so that it starts without the CLI's argument tree or the
//! daemon client and cannot reach either. See `collide_host::guard_hook`.

fn main() {
    collide_host::os::init();
    collide_host::guard_hook::install_panic_hook();
    let code =
        collide_host::guard_hook::run(&mut std::io::stdin().lock(), &mut std::io::stdout().lock());
    std::process::exit(code);
}
