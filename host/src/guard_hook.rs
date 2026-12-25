//! The program behind the snapshot's `PreToolUse` hook (`collide-guard`; Stage 3e, "Collide's never-list hook";
//! 0.3, How a Claude run is guarded). It reads Claude's hook input on stdin and answers on stdout and by exit code. It
//! reads no file, opens no socket and names no daemon: it runs in the `claude` process's tree, outside the sandbox, so
//! it is trusted code and takes nothing it does not need. The word match is `collide_core::never_list`.
//!
//! **The answers.** A `Bash` call that the match denies, and any call whose input cannot be read, get a deny:
//! `hookSpecificOutput.permissionDecision: deny` on stdout and exit 0, the form S15 R3 measured beating a user hook's
//! rewrite and a user allow. A call it allows prints nothing and exits 0: an `allow` here would also skip an ask that
//! the user's own rules give (S15 R3x). A call of another tool is not looked at.
//!
//! **Fail closed.** Input that is not a JSON object, a missing `tool_name`, and a `Bash` call with no `command` are
//! refused. A panic ends the process with [`BLOCK_EXIT_CODE`], the code Claude reads as a block (rust's own `101` would
//! read as a hook error and let the call through). A program that is missing, crashes or hangs is Claude's to refuse,
//! with `"onFailure": "block"` on the hook entry (`ts-0243-zv`; written by `ts-0249-zx`).

use collide_core::never_list;
use serde_json::{Value, json};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};

/// The exit code Claude reads as "block this call" (the hook's stderr is shown to the model).
pub const BLOCK_EXIT_CODE: i32 = 2;

/// The program's file name: it sits beside `collide` and `collide-daemon`.
pub const GUARD_BIN: &str = "collide-guard";

/// Where `collide-guard` is, given the path of a binary of this build (`collide-daemon`, `collide`): beside it.
pub fn guard_beside(exe: &Path) -> Option<PathBuf> {
    exe.parent()
        .map(|dir| dir.join(crate::os::exe_name(GUARD_BIN)))
}

/// The rule name of a refusal for input that is not a JSON object with a `tool_name`.
pub const RULE_UNREADABLE_INPUT: &str = "hook-input";

/// The rule name of a refusal for a `Bash` call with no `command` string.
pub const RULE_NO_COMMAND: &str = "hook-no-command";

const TOKEN_OPEN: &str = "[collide-rule: ";

/// The fixed token a refusal message ends with, naming the rule: the never-list entry as the table writes it
/// (`git push`), or one of the two input rules above. `ts-0252-zh` reads it back with [`rule_in`].
pub fn rule_token(rule: &str) -> String {
    format!("{TOKEN_OPEN}{rule}]")
}

/// The rule a refusal message ends with, or `None` when it does not end with a token.
pub fn rule_in(message: &str) -> Option<&str> {
    let rest = message.trim_end().strip_suffix(']')?;
    let start = rest.rfind(TOKEN_OPEN)?;
    Some(&rest[start + TOKEN_OPEN.len()..])
}

/// What to print for a call: `None` allows it (nothing is printed), and `Some` is the deny's JSON.
pub fn answer(input: &[u8]) -> Option<String> {
    let refusal = refusal(input)?;
    let reason = format!("{} {}", refusal.0, rule_token(&refusal.1));
    Some(
        json!({"hookSpecificOutput": {
            "hookEventName": "PreToolUse",
            "permissionDecision": "deny",
            "permissionDecisionReason": reason,
        }})
        .to_string(),
    )
}

/// The refusal as (message, rule), or `None` when the call may run.
fn refusal(input: &[u8]) -> Option<(String, String)> {
    let Ok(Value::Object(hook)) = serde_json::from_slice::<Value>(input) else {
        return Some(unreadable("the hook input is not a JSON object"));
    };
    let Some(tool) = hook.get("tool_name").and_then(Value::as_str) else {
        return Some(unreadable("the hook input has no tool_name"));
    };
    if tool != "Bash" {
        return None;
    }
    let Some(command) = hook
        .get("tool_input")
        .and_then(|input| input.get("command"))
        .and_then(Value::as_str)
    else {
        return Some((
            "Collide cannot read this Bash call's command, so the call is refused.".to_string(),
            RULE_NO_COMMAND.to_string(),
        ));
    };
    never_list::check(command)
        .err()
        .map(|refusal| (refusal.message, refusal.entry.to_string()))
}

fn unreadable(why: &str) -> (String, String) {
    (
        format!("Collide cannot read this call ({why}), so it is refused."),
        RULE_UNREADABLE_INPUT.to_string(),
    )
}

/// Reads the hook input from `stdin`, writes the answer to `stdout` and returns the exit code. Input that cannot be
/// read is refused; an answer that cannot be written is a block, since Claude would otherwise see an empty allow.
pub fn run(stdin: &mut dyn Read, stdout: &mut dyn Write) -> i32 {
    let mut input = Vec::new();
    let reply = match stdin.read_to_end(&mut input) {
        Ok(_) => answer(&input),
        Err(_) => answer(b""),
    };
    let Some(reply) = reply else {
        return 0;
    };
    match stdout
        .write_all(reply.as_bytes())
        .and_then(|()| stdout.flush())
    {
        Ok(()) => 0,
        Err(_) => BLOCK_EXIT_CODE,
    }
}

/// A panic ends the process with [`BLOCK_EXIT_CODE`], after a line on stderr (Claude shows it to the model). It
/// never panics itself: a write to a closed stderr is ignored.
pub fn install_panic_hook() {
    std::panic::set_hook(Box::new(|info| {
        let _ = writeln!(
            std::io::stderr(),
            "collide-guard: internal error, the call is refused: {info}"
        );
        std::process::exit(BLOCK_EXIT_CODE);
    }));
}
