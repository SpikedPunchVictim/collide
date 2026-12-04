//! The flags of the person's own Claude settings, as the launch facts say them (ts-0256-jw; 0.3, The run preview's
//! flags): each setting that changes how a run asks, with a plain sentence for the mode the run is in. The settings
//! are fixture text below a temp `HOME`, never the owner's own file.

use crate::common::TempRoot;
use collide_core::guard_mode::GuardMode;
use collide_core::owner::{UserFlag, UserFlagKind};
use collide_core::profile::RoleConfig;
use collide_host::adapters::claude::user_config::read_user_config;
use collide_host::adapters::claude::user_flags::user_flags;
use std::fs;

const GUARD_FIXTURE: &str = include_str!("fixtures/user-settings-guard.json");

fn flags_of(settings: &str, mode: GuardMode) -> Vec<UserFlag> {
    let home = TempRoot::new();
    fs::create_dir_all(home.join(".claude")).unwrap();
    fs::write(home.join(".claude/settings.json"), settings).unwrap();
    let config = read_user_config(home.path().to_str(), Some(RoleConfig::User)).unwrap();
    user_flags(&config, mode)
}

fn sentence_of(flags: &[UserFlag], kind: UserFlagKind, name: &str) -> String {
    flags
        .iter()
        .find(|flag| flag.kind == kind && flag.name == name)
        .unwrap_or_else(|| panic!("no {kind:?} flag `{name}` in {flags:?}"))
        .sentence
        .clone()
}

#[test]
fn the_fixture_is_flagged_with_all_four_kinds_sorted_by_kind_and_then_name() {
    for mode in GuardMode::ALL {
        let flags = flags_of(GUARD_FIXTURE, mode);
        let seen: Vec<(UserFlagKind, &str)> = flags
            .iter()
            .map(|flag| (flag.kind, flag.name.as_str()))
            .collect();
        assert_eq!(
            seen,
            [
                (UserFlagKind::AllowRule, "Bash(git:*)"),
                (UserFlagKind::AllowRule, "WebFetch(domain:example.com)"),
                (UserFlagKind::DefaultMode, "acceptEdits"),
                (UserFlagKind::Hook, "PreToolUse:Bash"),
                (UserFlagKind::SecretEnv, "MY_API_KEY"),
            ],
            "{mode:?}"
        );
    }
}

#[test]
fn settings_with_none_of_them_have_no_flag() {
    assert!(flags_of(r#"{ "env": { "EDITOR": "vi" } }"#, GuardMode::Contained).is_empty());
}

#[test]
fn a_default_mode_of_default_changes_nothing_and_is_not_flagged() {
    let flags = flags_of(
        r#"{ "permissions": { "defaultMode": "default" } }"#,
        GuardMode::Contained,
    );
    assert!(flags.is_empty(), "{flags:?}");
}

#[test]
fn only_a_pre_tool_use_hook_is_flagged_here_and_once_per_name() {
    let flags = flags_of(
        r#"{ "hooks": {
            "PostToolUse": [{ "hooks": [{ "type": "command", "command": "a" }] }],
            "PreToolUse": [{ "matcher": "Bash", "hooks": [
                { "type": "command", "command": "b" }, { "type": "command", "command": "c" }
            ] }]
        } }"#,
        GuardMode::Contained,
    );
    let names: Vec<&str> = flags.iter().map(|flag| flag.name.as_str()).collect();
    assert_eq!(names, ["PreToolUse:Bash"]);
}

#[test]
fn a_flag_never_holds_a_value_or_a_hook_command() {
    let flags = flags_of(GUARD_FIXTURE, GuardMode::AskEverything);
    let text = format!("{flags:?}");
    for leaked in [
        "FIXTURE-SECRET-VALUE",
        "FIXTURE-HOOK-SECRET",
        "fixture-rewrite",
    ] {
        assert!(!text.contains(leaked), "{leaked} in {text}");
    }
}

// ---- the sentences, by what the code does in each mode ------------------------------------------------------------

#[test]
fn a_bash_rule_says_it_lets_commands_run_unasked_but_fenced_when_the_run_asks_everything() {
    let flags = flags_of(GUARD_FIXTURE, GuardMode::AskEverything);
    assert_eq!(
        sentence_of(&flags, UserFlagKind::AllowRule, "Bash(git:*)"),
        "Your allow rule `Bash(git:*)` lets those commands run without asking you. They still run fenced in."
    );
}

#[test]
fn a_bash_rule_says_commands_run_unasked_anyway_when_the_run_is_contained() {
    let flags = flags_of(GUARD_FIXTURE, GuardMode::Contained);
    assert_eq!(
        sentence_of(&flags, UserFlagKind::AllowRule, "Bash(git:*)"),
        "Your allow rule `Bash(git:*)`: in Contained, commands run without asking anyway. \
         It matters when a run asks everything."
    );
}

#[test]
fn a_rule_on_another_tool_says_the_tool_runs_without_asking_in_both_modes() {
    for mode in GuardMode::ALL {
        let flags = flags_of(GUARD_FIXTURE, mode);
        assert_eq!(
            sentence_of(
                &flags,
                UserFlagKind::AllowRule,
                "WebFetch(domain:example.com)"
            ),
            "Your allow rule `WebFetch(domain:example.com)` lets that tool run without asking you.",
            "{mode:?}"
        );
    }
}

#[test]
fn an_edit_rule_says_what_the_snapshot_does_for_edits_in_each_mode() {
    let flags = flags_of(
        r#"{ "permissions": { "allow": ["Edit", "Write(/x/**)"] } }"#,
        GuardMode::AskEverything,
    );
    assert_eq!(
        sentence_of(&flags, UserFlagKind::AllowRule, "Edit"),
        "Your allow rule `Edit` lets those edits run without asking you, even in Ask everything."
    );
    let flags = flags_of(
        r#"{ "permissions": { "allow": ["Edit"] } }"#,
        GuardMode::Contained,
    );
    assert_eq!(
        sentence_of(&flags, UserFlagKind::AllowRule, "Edit"),
        "Your allow rule `Edit`: in Contained, edits in the worktree run without asking anyway. \
         The rule also covers what it names outside the worktree."
    );
}

#[test]
fn the_default_mode_sentence_says_collide_starts_each_run_in_its_own_mode() {
    for mode in GuardMode::ALL {
        let flags = flags_of(GUARD_FIXTURE, mode);
        assert_eq!(
            sentence_of(&flags, UserFlagKind::DefaultMode, "acceptEdits"),
            "Your default mode `acceptEdits` does not apply: Collide starts each run in its own mode.",
            "{mode:?}"
        );
    }
}

#[test]
fn the_hook_sentence_names_the_mode_of_the_run() {
    let ask = flags_of(GUARD_FIXTURE, GuardMode::AskEverything);
    assert_eq!(
        sentence_of(&ask, UserFlagKind::Hook, "PreToolUse:Bash"),
        "Your hook `PreToolUse:Bash` runs before tool calls. \
         In Ask everything it can let a command through before Collide asks you."
    );
    let contained = flags_of(GUARD_FIXTURE, GuardMode::Contained);
    assert_eq!(
        sentence_of(&contained, UserFlagKind::Hook, "PreToolUse:Bash"),
        "Your hook `PreToolUse:Bash` runs before tool calls. In Contained, Collide's fence still holds over it."
    );
}

#[test]
fn the_secret_env_sentence_says_collide_blanks_it() {
    for mode in GuardMode::ALL {
        let flags = flags_of(GUARD_FIXTURE, mode);
        assert_eq!(
            sentence_of(&flags, UserFlagKind::SecretEnv, "MY_API_KEY"),
            "Your settings set `MY_API_KEY`. Collide blanks it for this run.",
            "{mode:?}"
        );
    }
}
