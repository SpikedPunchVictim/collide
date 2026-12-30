//! Planning session charter, `collide guide plan` and person-only operation checks (ts-0433-fz, ts-0434-fh).

use crate::auth::PersonOnlyOp;

/// Operations that only a person may perform on proposals and questions; a run's agent is always refused.
pub const PERSON_ONLY_PLAN_OPS: [PersonOnlyOp; 5] = [
    PersonOnlyOp::Accept,
    PersonOnlyOp::Defer,
    PersonOnlyOp::Reject,
    PersonOnlyOp::Resolve,
    PersonOnlyOp::Reopen,
];

/// Set in the environment of a planning session: `collide task create` run there writes to the private root, whatever
/// it names, so that nothing shows in `git status` before Share.
pub const PLAN_SESSION_VAR: &str = "COLLIDE_PLAN_SESSION";

/// The root a `create` asks for: `named`, and always the private one in a planning session.
pub fn create_root(in_planning_session: bool, named: Option<String>) -> Option<String> {
    if in_planning_session {
        Some("private".to_string())
    } else {
        named
    }
}

/// The planning CLI table that `collide guide plan` prints directly from. A test holds it to the ops the plan source
/// declares.
pub const PLAN_CLI_COMMANDS: [(&str, &str); 15] = [
    (
        "collide task <id>",
        "Read a proposal or an item, with its epic",
    ),
    (
        "collide task create <title> kind=proposal epic=<epic> root=private",
        "Create a draft proposal in the private planning root",
    ),
    (
        "collide task create <title> epic=<epic> root=private raisedBy=<proposal> goal=<text> criteria=<text>",
        "File an out-of-scope idea as a private follow-up of the proposal",
    ),
    (
        "collide task create <title> kind=question epic=<epic> root=private question=<text> options=<json list> recommended=<label>",
        "Add a choice for the person to Decisions needed",
    ),
    (
        "collide task <proposal> addFeature section=<name> title=<text> summary=<text>",
        "Write a feature into a proposal (an empty section name is Unsorted)",
    ),
    (
        "collide task <proposal> editFeature feature=<F1> title=<text> summary=<text>",
        "Rewrite a feature's title and summary",
    ),
    (
        "collide task <proposal> moveFeature feature=<F1> section=<name>",
        "Move a feature to another section",
    ),
    ("collide sections", "List the section names in use"),
    (
        "collide task renameSection <from> <to>",
        "Rename or merge a section in every proposal",
    ),
    (
        "collide task <id> link <target> type=<type>",
        "Link proposals, questions and tasks (a proposal `includes` its questions)",
    ),
    (
        "collide task <id> setStatus <status>",
        "Move a status (accepted, deferred and rejected are the person's)",
    ),
    (
        "collide task <question> resolve choice=<answer>",
        "Ask to record the person's answer; it waits for their confirmation",
    ),
    (
        "collide task <proposal> accept",
        "Person-only: waits for the person's confirmation",
    ),
    (
        "collide task <proposal> defer trigger=<text>",
        "Person-only: waits for the person's confirmation (`reject reason=<text>` works the same)",
    ),
    ("collide guide plan", "Show this planning command reference"),
];

/// System prompt charter carried by planning sessions (survives `/compact`).
pub fn planning_charter(proposal_id: &str) -> String {
    format!(
        "You are in a Collide planning session for proposal `{proposal_id}`. The person reads the proposal beside this \
         chat. You cannot edit files: write to it with the `collide task` command.\n\
         Run `collide guide plan` to inspect the available planning commands.\n\
         The person may edit the proposal at any time, so read it again (`collide task {proposal_id}`) at the start \
         of every turn.\n\
         End every reply that wrote something with a list of what you wrote.\n\
         An idea that is in scope becomes a feature, Unsorted if no section fits; one that is out of scope, a private \
         follow-up raised by the proposal; a choice for the person, a question in Decisions needed.\n\
         Before naming a feature's section, run `collide sections` and reuse an existing name first. Section names \
         match trimmed and case-insensitively, are at most 40 characters with no `#`, and avoid near-duplicates such \
         as singular/plural or hyphen/space variants; leave the section empty for Unsorted when none fits.\n\
         Create every item with `root=private`: nothing of a planning session may show in git before Share.\n\
         When the person answers a question here in their own words, ask with `resolve` to record it as a decision, \
         with their words and what was passed on: it waits for the person to confirm it.\n\
         Only a person may {}, a `setStatus` that does the same included. Never attempt these on your own \
         judgment.",
        PERSON_ONLY_PLAN_OPS.map(PersonOnlyOp::name).join(", ")
    )
}

/// Prints `collide guide plan` directly from [`PLAN_CLI_COMMANDS`].
pub fn guide_plan_text() -> String {
    let mut out = String::from("Collide planning commands:\n");
    for (cmd, desc) in PLAN_CLI_COMMANDS {
        out.push_str(&format!("  {cmd} — {desc}\n"));
    }
    out
}

/// Refuses person-only planning operations to any agent caller.
pub fn check_plan_op_allowed(op: &str, is_agent: bool) -> Result<(), String> {
    if is_agent && PERSON_ONLY_PLAN_OPS.iter().any(|only| only.name() == op) {
        return Err(format!(
            "operation `{op}` is person-only and cannot be performed by an agent"
        ));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    /// Each printed `collide task` command, with its placeholders filled, is one the CLI reads.
    #[test]
    fn every_printed_task_command_parses() {
        for (usage, _) in super::PLAN_CLI_COMMANDS {
            let Some(rest) = usage.strip_prefix("collide task ") else {
                continue;
            };
            let mut filled = String::new();
            let mut inside = false;
            for c in rest.chars() {
                match c {
                    '<' => {
                        inside = true;
                        filled.push('x');
                    }
                    '>' => inside = false,
                    _ if !inside => filled.push(c),
                    _ => {}
                }
            }
            let words: Vec<String> = filled.split_whitespace().map(String::from).collect();
            let parsed = crate::task_cli::parse_task(&words)
                .unwrap_or_else(|error| panic!("{usage}: {}", error.message));
            assert_eq!(
                usage.starts_with("collide task create"),
                matches!(parsed, crate::task_cli::Command::Create(_)),
                "{usage}"
            );
        }
    }

    #[test]
    fn a_planning_session_creates_in_the_private_root_only() {
        let private = Some("private".to_string());
        assert_eq!(super::create_root(true, None), private);
        assert_eq!(
            super::create_root(true, Some("shared".to_string())),
            private
        );
        assert_eq!(super::create_root(false, None), None);
    }

    use super::*;

    #[test]
    fn charter_names_proposal_topic_and_person_only_ops() {
        let text = planning_charter("pr-0001-aa");
        assert!(text.contains("pr-0001-aa"));
        for op in PERSON_ONLY_PLAN_OPS {
            assert!(text.contains(op.name()), "missing {}", op.name());
        }
        assert!(text.contains("collide guide plan"));
        assert!(text.contains("collide sections"));
        assert!(text.contains("reuse an existing name first"));
        assert!(text.contains("near-duplicates"));
        assert!(text.contains("40 characters"));
    }

    #[test]
    fn guide_plan_lists_every_command_in_table() {
        let guide = guide_plan_text();
        for (cmd, _) in PLAN_CLI_COMMANDS {
            assert!(guide.contains(cmd), "missing {cmd}");
        }
    }

    #[test]
    fn refuses_person_only_ops_to_agents() {
        assert!(check_plan_op_allowed("accept", true).is_err());
        assert!(check_plan_op_allowed("resolve", true).is_err());
        assert!(check_plan_op_allowed("accept", false).is_ok());
        assert!(check_plan_op_allowed("link", true).is_ok());
    }
}
