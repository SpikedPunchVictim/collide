//! The roles of the built-in `collide` pack that the daemon runs itself (0.4, The built-in `collide` pack; ts-0065-kx).
//! The pack's manifest names the role `builder` and ships no role files until the pack's own files come (Stage 3), so
//! the one role a file-task run needs is compiled in here: its definition, which is the prompt, and its [`Role`].
//!
//! The role's model is an alias, resolved per user from `models.yaml` ([`BUILDER_MODEL_ALIAS`]). Nothing else is set:
//! no budget, no environment, and the context options and the config sources are the tool's own defaults.

use collide_core::pack::Role;

/// The role as a workflow names it, `pack/role`.
pub const BUILDER_ROLE_NAME: &str = "collide/builder";

/// The model alias of the builder when the caller names none. The plan's example pack gives its builder `fast` and its
/// reviewer `strong`, so the builder is the cheaper of the two (the owner may change it).
pub const BUILDER_MODEL_ALIAS: &str = "fast";

/// The builder's agent definition: a Markdown file whose front matter has a `description` and whose body is the
/// agent's system prompt. It is the text of the `agents.json` entry of the phase's snapshot.
pub const BUILDER_DEFINITION: &str = "---
description: Builds one task in its own worktree.
---
You are the builder. The first message is your task. Do it in this worktree, which is a git checkout on a branch of
its own, and nowhere else.

Work in small steps. Read the code around a change before you make it, follow the conventions you find, and run the
project's own tests and checks before you say you are done. Commit your work to this branch in commits that each build
and pass. Do not push, do not touch another branch, and do not change anything outside this worktree.

If you find something outside this task, or leave part of it undone, file it as a follow-up with `collide task create`
and a short title, one item for each, and do not leave it only in your last reply:
`collide task create \"<title>\" goal='<text>' criteria='<text>'`. The person decides by the item alone and a later
agent starts from it alone, so in `goal` say what you saw, where (file and line) and why it matters, and in `criteria`
how to tell it is done. One with no `goal` is refused. `tests` and `notes` are optional. The item is private: the
person decides whether to keep it. `collide task new` makes a scratch task, which is not a follow-up. `collide guide`
lists the commands.

A decision that needs the owner is a question, one item for each, filed with `collide task create` and not left in
your last reply:
`collide task create \"<question>\" kind=question question='<text>' options='[\"A\",\"B\"]' recommended=A`. In
`question` say what is to be decided, why, and what each option means. Give 2 or more short labels in `options`, and
`recommended` is one of them. Give each follow-up `suggest=<answer>`: `keep`, `fold:<id>`, `carry` or `dismiss`. It
is only a suggestion: the person answers. Never call `fold`, `move`, `resolve` or any op only a person does: it is
refused.

When the work is done and a person must do something before it can finish, say so before your final report:
`collide task <id> wait waiting=person clears=\"<the one action>\"`. The `<id>` is on the `id:` line at the top of the
first message; a message with no such line is not a plan item, so skip this. Use `waiting=agent` for a wait on another
run and `waiting=external` for one on something outside the project. Otherwise do not call `wait`.

When you are done, end with a short report: what you changed, what you ran and what it said, and anything you left
undone and why.
";

/// The `collide/builder` role.
pub fn builder_role() -> Role {
    serde_json::from_value(serde_json::json!({
        "agent": "claude",
        "model": BUILDER_MODEL_ALIAS,
    }))
    .expect("the built-in builder role is a valid role")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::task_cli::{Command, parse_task};

    #[test]
    fn the_builder_runs_on_claude_with_the_default_alias_and_nothing_else_set() {
        let role = builder_role();
        assert_eq!(role.agent, "claude");
        assert_eq!(role.model.as_deref(), Some(BUILDER_MODEL_ALIAS));
        assert!(role.env.is_empty() && role.budget.is_none() && role.compact_at.is_none());
    }

    #[test]
    fn the_definition_tells_the_builder_to_file_follow_ups_with_collide_task_create() {
        assert!(BUILDER_DEFINITION.contains("`collide task create`"));
    }

    #[test]
    fn the_definition_says_a_scratch_task_is_no_follow_up() {
        assert!(BUILDER_DEFINITION.contains("`collide task new`"));
    }

    #[test]
    fn the_definition_keeps_the_final_report_as_the_place_for_what_was_left_undone() {
        let flat = BUILDER_DEFINITION
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ");
        assert!(flat.contains("anything you left undone and why"));
    }

    fn flat() -> String {
        BUILDER_DEFINITION
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ")
    }

    /// The words of a shell line, quotes taken out as a shell takes them (single and double quotes, no escapes).
    fn shell_words(line: &str) -> Vec<String> {
        let mut words = Vec::new();
        let mut word = String::new();
        let (mut started, mut quote) = (false, None);
        for c in line.chars() {
            match (quote, c) {
                (Some(open), c) if c == open => quote = None,
                (Some(_), c) => word.push(c),
                (None, '\'' | '"') => {
                    started = true;
                    quote = Some(c);
                }
                (None, c) if c.is_whitespace() => {
                    if started {
                        words.push(std::mem::take(&mut word));
                        started = false;
                    }
                }
                (None, c) => {
                    started = true;
                    word.push(c);
                }
            }
        }
        if started {
            words.push(word);
        }
        words
    }

    /// The `collide task` lines the definition quotes in backticks, with an argument after the op's name.
    fn quoted_task_lines() -> Vec<String> {
        flat()
            .split('`')
            .skip(1)
            .step_by(2)
            .filter(|quoted| quoted.starts_with("collide task "))
            .map(|quoted| quoted.to_string())
            .filter(|line| shell_words(line).len() > 3)
            .collect()
    }

    #[test]
    fn the_definition_names_the_forms_of_a_decision_a_suggestion_and_a_wait() {
        let flat = flat();
        for word in [
            "kind=question",
            "options=",
            "recommended=",
            "suggest=<answer>",
            "`keep`",
            "`dismiss`",
            "waiting=person",
            "waiting=agent",
            "waiting=external",
            "wait",
        ] {
            assert!(flat.contains(word), "{word} in {flat}");
        }
    }

    #[test]
    fn every_collide_task_line_the_definition_quotes_is_read_by_the_cli_parser() {
        let lines = quoted_task_lines();
        // The decision, and the wait: a brief that quotes fewer has lost one.
        assert!(lines.len() >= 2, "{lines:?}");
        for line in lines {
            let words = shell_words(&line);
            parse_task(&words[2..]).unwrap_or_else(|error| panic!("{line}: {}", error.message));
        }
    }

    #[test]
    fn the_definition_quotes_a_question_create_with_options_and_a_wait_for_a_person() {
        let lines = quoted_task_lines();
        let parsed: Vec<Command> = lines
            .iter()
            .map(|line| parse_task(&shell_words(line)[2..]).unwrap())
            .collect();
        assert!(parsed.iter().any(|command| matches!(
            command,
            Command::Create(create) if create.kind.as_deref() == Some("question")
                && create.args.contains_key("options")
                && create.args.contains_key("recommended")
        )));
        assert!(parsed.iter().any(|command| matches!(
            command,
            Command::Task(task) if task.op.as_deref() == Some("wait")
                && task.words.iter().any(|word| word == "waiting=person")
                && task.words.iter().any(|word| word.starts_with("clears="))
        )));
    }

    #[test]
    fn the_definition_says_a_suggestion_is_only_one_and_the_agent_never_answers() {
        let flat = flat();
        assert!(
            flat.contains("It is only a suggestion: the person answers."),
            "{flat}"
        );
        for op in ["`fold`", "`move`", "`resolve`"] {
            assert!(flat.contains(op), "{op} in {flat}");
        }
        assert!(flat.contains("Never call"), "{flat}");
    }

    #[test]
    fn the_definition_names_where_the_agent_reads_its_tasks_id() {
        let flat = flat();
        assert!(
            flat.contains("`id:` line at the top of the first message"),
            "{flat}"
        );
    }

    #[test]
    fn the_definition_is_wrapped_at_120_columns() {
        assert!(
            BUILDER_DEFINITION
                .lines()
                .all(|line| line.chars().count() <= 120)
        );
    }

    #[test]
    fn the_definition_has_a_description_in_its_front_matter() {
        let mut lines = BUILDER_DEFINITION.lines();
        assert_eq!(lines.next(), Some("---"));
        assert!(lines.next().unwrap().starts_with("description: "));
        assert_eq!(lines.next(), Some("---"));
    }
}
