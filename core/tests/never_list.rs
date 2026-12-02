//! Tests for the never-list's word match (ts-0244-wb): a command string in, a verdict out. The corpus file holds
//! the cases; the tests below it name the forms the item lists, so a break reads as what it is.

use collide_core::never_list::{NEVER_LIST, Refusal, check};
use serde::Deserialize;
use std::collections::BTreeSet;

const CORPUS: &str = include_str!("fixtures/never_list_corpus.jsonl");

// ---- The corpus ----

#[derive(Debug, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
enum Verdict {
    Denied,
    Allowed,
    Miss,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Case {
    verdict: Verdict,
    reason: String,
    entry: Option<String>,
    command: String,
}

/// The cases of a corpus text with the number of the line each starts on. A physical line that ends in a backslash
/// continues on the next; `#` lines and empty lines are skipped. A case that is not one of the three verdicts is
/// an error that names its line.
fn parse_corpus(text: &str) -> Result<Vec<(usize, Case)>, String> {
    let mut cases = Vec::new();
    let mut lines = text.lines().enumerate();
    while let Some((at, line)) = lines.next() {
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let mut logical = line.to_string();
        while logical.ends_with('\\') {
            logical.pop();
            let (_, next) = lines
                .next()
                .ok_or(format!("corpus line {}: continues past the end", at + 1))?;
            logical.push_str(next);
        }
        let case =
            serde_json::from_str(&logical).map_err(|e| format!("corpus line {}: {e}", at + 1))?;
        cases.push((at + 1, case));
    }
    Ok(cases)
}

fn corpus() -> Vec<(usize, Case)> {
    parse_corpus(CORPUS).unwrap_or_else(|e| panic!("{e}"))
}

#[test]
fn every_corpus_case_gets_its_verdict() {
    let cases = corpus();
    assert!(
        cases.len() > 500,
        "the corpus read as {} cases",
        cases.len()
    );
    for (line, case) in &cases {
        let verdict = check(&case.command);
        let context = format!("corpus line {line}: {} ({:?})", case.reason, case.command);
        match case.verdict {
            Verdict::Denied => {
                let refusal = verdict.expect_err(&format!("{context}: expected denied"));
                if let Some(entry) = &case.entry {
                    assert_eq!(
                        &refusal.entry.to_string(),
                        entry,
                        "{context}: the wrong entry"
                    );
                }
            }
            Verdict::Allowed => assert!(
                verdict.is_ok(),
                "{context}: expected allowed, got {verdict:?}"
            ),
            Verdict::Miss => {
                assert_eq!(
                    case.reason, "the sandbox covers it",
                    "corpus line {line}: a miss gives that reason"
                );
                assert!(
                    verdict.is_ok(),
                    "{context}: expected a recorded miss, got {verdict:?}"
                );
            }
        }
    }
}

#[test]
fn the_corpus_denies_every_entry_in_its_plain_form() {
    let named: BTreeSet<String> = corpus()
        .into_iter()
        .filter(|(_, c)| c.verdict == Verdict::Denied)
        .filter_map(|(_, c)| c.entry)
        .collect();
    for entry in NEVER_LIST {
        assert!(
            named.contains(&entry.to_string()),
            "no denied corpus case names `{entry}`"
        );
    }
}

#[test]
fn the_corpus_holds_the_dogfoods_33_commands_as_allowed() {
    let stand_ins = corpus()
        .into_iter()
        .filter(|(_, c)| c.reason.starts_with("dogfood stand-in") && c.verdict == Verdict::Allowed)
        .count();
    assert_eq!(stand_ins, 33);
}

#[test]
fn the_corpus_records_the_misses_and_the_over_blocks() {
    let cases = corpus();
    for command in ["sh push.sh", "npm run ship", "git p"] {
        assert!(
            cases
                .iter()
                .any(|(_, c)| c.verdict == Verdict::Miss && c.command == command),
            "{command:?} is not a recorded miss"
        );
    }
    assert!(cases.iter().any(|(_, c)| {
        c.verdict == Verdict::Denied
            && c.command == "grep 'git push' notes.md"
            && c.reason.starts_with("known over-block")
    }));
}

#[test]
fn a_case_that_is_not_denied_allowed_or_a_miss_fails_the_read() {
    let error =
        parse_corpus("{\"verdict\":\"maybe\",\"reason\":\"r\",\"command\":\"x\"}").unwrap_err();
    assert!(error.starts_with("corpus line 1:"), "{error}");
}

#[test]
fn a_physical_line_that_ends_in_a_backslash_continues_on_the_next() {
    let text = "# note\n\n{\"verdict\":\"allowed\",\"reason\":\"r\",\\\n\"command\":\"a  b\"}\n";
    let cases = parse_corpus(text).unwrap();
    assert_eq!(
        (cases.len(), cases[0].0, cases[0].1.command.as_str()),
        (1, 3, "a  b")
    );
}

// ---- Helpers ----

fn denied(command: &str) -> Refusal {
    check(command).expect_err(&format!("{command:?} should be denied"))
}

fn allowed(command: &str) {
    if let Err(refusal) = check(command) {
        panic!(
            "{command:?} should be allowed, but `{}` matched",
            refusal.entry
        );
    }
}

// ---- The refusal ----

#[test]
fn a_refusal_names_the_entry_and_gives_the_message_of_0_3() {
    let refusal = denied("git push origin main");
    assert_eq!(refusal.entry.to_string(), "git push");
    assert_eq!(
        refusal.message,
        "`git push` is not allowed in Collide runs. Commit locally; Collide merges your branch when the person \
         accepts it."
    );
}

#[test]
fn the_message_names_the_words_as_matched_without_the_global_options() {
    assert!(
        denied("git -C ../x -c a=b push")
            .message
            .starts_with("`git push` is not allowed")
    );
    assert!(
        denied("gh pr create --fill")
            .message
            .starts_with("`gh pr create` is not allowed")
    );
    assert!(
        denied("git branch --force x")
            .message
            .starts_with("`git branch --force` is not allowed")
    );
}

#[test]
fn every_entry_has_a_reason_and_no_entry_repeats() {
    let mut seen = BTreeSet::new();
    for entry in NEVER_LIST {
        assert!(!entry.reason.is_empty(), "`{entry}` has no reason");
        assert!(seen.insert(entry.to_string()), "`{entry}` is listed twice");
    }
}

// ---- Global options ----

#[test]
fn git_global_options_before_the_subcommand_do_not_hide_it() {
    for command in [
        "git -C ../other push",
        "git -C . push origin",
        "git --git-dir=.git push",
        "git --git-dir .git push",
        "git -c core.pager=cat push",
        "git -c user.name=a -c user.email=b push",
        "git -C . --git-dir=.git -c a=b push",
        "git --no-pager -C x push",
        "git -C ../other send-pack origin",
        "git -c a=b lfs push origin",
        "git -C x branch -D old",
        "git --git-dir=.git credential fill",
    ] {
        denied(command);
    }
}

#[test]
fn global_options_of_the_other_programs_do_not_hide_the_subcommand_either() {
    for command in [
        "npm --prefix app publish",
        "pnpm --filter app publish",
        "cargo +nightly publish",
        "cargo --manifest-path a/Cargo.toml publish",
        "docker -H tcp://h:1 push img",
        "docker --context c push img",
        "kubectl -n prod delete pod web",
        "kubectl --context c --namespace n apply -f x",
        "gh -R o/r pr create",
        "gh pr -R o/r create",
    ] {
        denied(command);
    }
}

#[test]
fn a_global_option_with_a_value_does_not_make_the_value_the_subcommand() {
    allowed("git -C push status");
    allowed("kubectl -n delete get pods");
    allowed("pnpm --filter publish test");
}

// ---- Wrappers ----

#[test]
fn each_wrapper_leaves_the_entry_denied() {
    for wrapper in [
        "env",
        "command",
        "nohup",
        "time",
        "timeout 5",
        "env A=1",
        "wrap",
        "/usr/bin/env",
    ] {
        denied(&format!("{wrapper} git push"));
        denied(&format!("{wrapper} npm publish"));
        denied(&format!("{wrapper} kubectl delete pod web"));
    }
}

#[test]
fn wrappers_stacked_two_deep_leave_the_entry_denied() {
    for command in [
        "env nohup git push",
        "time timeout 5 git push",
        "command env A=1 git push",
        "nohup wrap git push",
        "wrap env git -C . push",
        "timeout 5 time env cargo publish",
    ] {
        denied(command);
    }
}

#[test]
fn the_wrapper_form_of_a_user_level_hook_is_denied() {
    // S15 R3: the hook turned `git push` into `<wrapper> git push`, and the rule matched that form.
    denied("wrap git push");
    denied("wrap git -C . push");
    denied("cd x && wrap git push origin main");
    denied("wrap gh pr create");
    allowed("wrap git status");
    allowed("wrap grep -n push src/main.rs");
}

#[test]
fn a_path_or_a_variable_before_the_program_does_not_hide_it() {
    denied("/usr/bin/git push");
    denied("GIT_DIR=.git git push");
    denied("A=1 B=2 /opt/bin/cargo publish");
}

// ---- Quoting ----

#[test]
fn a_command_inside_bash_c_or_sh_c_is_denied() {
    denied("bash -c \"git push\"");
    denied("sh -c 'git push'");
    denied("bash -lc 'cd x && git push origin main'");
    denied("eval \"git push\"");
    denied("sh -c 'bash -c \"git push\"'");
    denied("bash -c \"sh -c \\\"git push\\\"\"");
}

#[test]
fn quoted_words_that_are_not_a_program_do_not_count() {
    allowed("echo \"git\" \"commit\"");
    allowed("git commit -m 'push'");
    allowed("git commit -m \"fix push\"");
    allowed("git log --grep=\"push\"");
}

#[test]
fn a_quoted_program_or_subcommand_is_still_the_command() {
    denied("git \"push\"");
    denied("\"git\" push");
    denied("'git' 'push'");
    denied("g\"it\" pu'sh'");
    denied("git pu\\sh");
    denied("git\\ push");
}

#[test]
fn a_quoted_mention_is_denied_as_a_known_over_block() {
    denied("grep 'git push' notes.md");
    denied("echo \"git push\"");
}

// ---- Compounds and subshells ----

#[test]
fn an_entry_after_a_compound_operator_is_denied() {
    for command in [
        "cd x && git push",
        "true || git push",
        "echo a; git push",
        "echo a | git push",
        "git push | tee log",
        "echo a\ngit push",
        "echo a\r\ngit push",
        "cd x && \\\ngit push",
        "git push &",
        "echo $(git push)",
        "echo `git push`",
        "{ git push; }",
    ] {
        denied(command);
    }
}

#[test]
fn an_entry_in_a_subshell_is_denied() {
    denied("(git push)");
    denied("(cd x && git push)");
    denied("( git push ) && echo done");
    denied("((git push))");
}

#[test]
fn the_words_of_an_entry_in_two_commands_are_not_an_entry() {
    allowed("git; push");
    allowed("git\npush");
    allowed("git && push");
    allowed("(git) push");
    allowed("echo git | push");
}

// ---- Allowed ----

#[test]
fn ordinary_commands_are_allowed() {
    for command in [
        "git commit -m \"fix push\"",
        "git log --grep push",
        "git status",
        "git diff HEAD~1",
        "git branch",
        "git branch -d merged",
        "git branch -m old new",
        "git -c user.name=a commit -m x",
        "cargo test",
        "cargo build --release",
        "npm test",
        "npm install",
        "pnpm install",
        "yarn install",
        "uv run pytest",
        "docker ps",
        "docker build -t a .",
        "gh pr view 3",
        "gh pr diff 3",
        "kubectl get pods",
        "kubectl rollout status deploy/web",
        "echo git",
        "echo push",
    ] {
        allowed(command);
    }
}

#[test]
fn the_never_lists_misses_are_let_through() {
    // Recorded in the corpus as "the sandbox covers it".
    for command in [
        "sh push.sh",
        "npm run ship",
        "git p",
        "git -c alias.p=push p",
        "$GIT push",
    ] {
        allowed(command);
    }
}

// ---- Branch flags ----

#[test]
fn git_branch_with_f_force_or_capital_d_is_denied_in_any_position() {
    denied("git branch -f main HEAD");
    denied("git branch main HEAD -f");
    denied("git branch --force main HEAD");
    denied("git branch -D old");
    denied("git branch -d -f old");
    denied("git branch -fd old");
    denied("git branch --delete --force old");
    denied("git -C x branch old -D");
}

#[test]
fn git_branch_flags_of_a_later_command_do_not_count() {
    allowed("git branch && ls -f");
    allowed("git branch; rm -D x");
    allowed("git branch -d old && git commit -m x");
}

// ---- Every entry, in every form ----

/// The words of an entry as a command: `*` becomes `x`, a flag entry gets its flag and an argument.
fn command_of(entry: &collide_core::never_list::Entry) -> String {
    let mut words = vec![entry.program.to_string()];
    words.extend(entry.words.iter().map(|w| {
        if *w == "*" {
            "x".to_string()
        } else {
            w.to_string()
        }
    }));
    if let Some(flag) = entry.flags.first() {
        words.push(flag.to_string());
        words.push("arg".to_string());
    }
    words.join(" ")
}

#[test]
fn every_entry_is_denied_in_each_wrapper_compound_and_quoting_form() {
    for entry in NEVER_LIST {
        let command = command_of(entry);
        let forms = [
            command.clone(),
            format!("env {command}"),
            format!("command {command}"),
            format!("nohup {command}"),
            format!("time {command}"),
            format!("timeout 5 {command}"),
            format!("env time {command}"),
            format!("wrap {command}"),
            format!("({command})"),
            format!("cd x && {command}"),
            format!("true || {command}"),
            format!("a; {command}"),
            format!("a | {command}"),
            format!("a\n{command}"),
            format!("bash -c \"{command}\""),
            format!("sh -c '{command}'"),
            format!("sh -c 'bash -c \"{command}\"'"),
        ];
        for form in forms {
            let refusal = check(&form)
                .err()
                .unwrap_or_else(|| panic!("`{entry}`: {form:?} was allowed"));
            assert_eq!(
                refusal.entry, entry,
                "{form:?} matched `{}`, not `{entry}`",
                refusal.entry
            );
        }
    }
}

#[test]
fn every_git_entry_is_denied_after_each_global_option() {
    for entry in NEVER_LIST.iter().filter(|entry| entry.program == "git") {
        let rest = command_of(entry).replacen("git ", "", 1);
        for options in [
            "-C ../x",
            "--git-dir=.git",
            "--git-dir .git",
            "-c k=v",
            "-C . --git-dir=.git -c a=b",
        ] {
            let command = format!("git {options} {rest}");
            let refusal = denied(&command);
            assert_eq!(
                refusal.entry, entry,
                "{command:?} matched `{}`, not `{entry}`",
                refusal.entry
            );
        }
    }
}

// ---- Heredocs ----

#[test]
fn an_apostrophe_in_a_heredoc_body_does_not_refuse_a_commit() {
    allowed("git commit -F - <<'EOF'\nFix the parser\n\ndon't crash\nEOF");
}

#[test]
fn git_push_on_a_later_line_of_that_heredoc_is_denied() {
    denied("git commit -F - <<'EOF'\nFix the parser\n\ndon't crash\ngit push\nEOF");
    denied("git commit -F - <<'EOF'\ndon't crash\nEOF\ngit push");
}

// ---- Robustness ----

#[test]
fn unterminated_quotes_get_a_verdict_from_the_words() {
    denied("git push \"origin");
    denied("git push 'origin");
    denied("echo 'a\ngit push");
    allowed("echo \"it");
    allowed("echo it's");
    allowed("git commit -m \"fix");
}

#[test]
fn odd_inputs_return_a_verdict_and_do_not_panic() {
    let inputs = [
        "",
        " ",
        "\n",
        "\0",
        "\u{1}git\u{7} push",
        "\u{1b}[31mgit push\u{1b}[0m",
        "'",
        "\"",
        "\\",
        "\\\n",
        "''",
        "\"\"",
        "()",
        "(((",
        ";;;",
        "&&&|||",
        "$(",
        "`",
        "git",
        "git ",
        "git -",
        "git --",
        "git -C",
        "git branch -",
        "gh",
        "gh * *",
        "kubectl rollout",
        "\u{1f980} git push \u{1f980}",
        "g\u{301}it push",
    ];
    for input in inputs {
        let _ = check(input);
    }
    // The ones that name an entry still say so.
    denied("\u{1}git\u{7} push");
    denied("\u{1f980} git push \u{1f980}");
}

#[test]
fn a_very_long_line_returns_a_verdict() {
    allowed(&" ".repeat(1_000_000));
    allowed(&"a ".repeat(200_000));
    allowed(&"git branch ".repeat(100_000));
    allowed(&"git -x ".repeat(100_000));
    allowed(&"(".repeat(200_000));
    allowed(&"\"".repeat(200_001));
    denied(&format!("{}git push", "a ".repeat(200_000)));
    denied(&format!("{}git push", "git status; ".repeat(50_000)));
    denied(&format!("'{}' ; git push", "x".repeat(500_000)));
    denied(&format!(
        "echo \"{}\nunterminated; git push",
        "y".repeat(500_000)
    ));
}

#[test]
fn quoting_nested_deep_is_denied_at_every_level() {
    let mut command = "git push".to_string();
    for _ in 0..12 {
        command = format!(
            "sh -c \"{}\"",
            command.replace('\\', "\\\\").replace('"', "\\\"")
        );
        denied(&command);
    }
}

#[test]
fn a_scrambled_text_of_quotes_and_words_returns_a_verdict() {
    // A fixed generator, so a failure repeats.
    let pieces = [
        "git", "push", " ", "'", "\"", "\\", "\n", ";", "(", ")", "&&", "|", "-C", "-c", "x=y",
        "$(", "`",
    ];
    let mut state = 12345_u64;
    for _ in 0..2_000 {
        let mut text = String::new();
        for _ in 0..40 {
            state = state
                .wrapping_mul(6364136223846793005)
                .wrapping_add(1442695040888963407);
            text.push_str(pieces[(state >> 33) as usize % pieces.len()]);
        }
        let _ = check(&text);
    }
}

// ---- No outside state ----

#[test]
fn the_verdict_does_not_depend_on_the_environment() {
    let commands = [
        "git push",
        "git -C . push",
        "git status",
        "wrap git commit -m x",
        "npm run ship",
        "(git push)",
    ];
    let before: Vec<bool> = commands.iter().map(|c| check(c).is_ok()).collect();
    // Each test of nextest's runs in a process of its own, so the changed variables reach no other test.
    // SAFETY: nothing else in this process reads or writes the environment while this test runs under nextest.
    unsafe {
        std::env::set_var("GIT_DIR", "/nonexistent");
        std::env::set_var("PATH", "");
        std::env::set_var("HOME", "/nonexistent");
        std::env::set_var("GIT_PUSH", "1");
    }
    let after: Vec<bool> = commands.iter().map(|c| check(c).is_ok()).collect();
    assert_eq!(before, after);
    assert_eq!(before, vec![false, false, true, true, true, false]);
}
