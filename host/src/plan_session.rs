//! Planning session charter, `collide guide plan`, person-only operation checks, and idea routing (ts-0433-fz,
//! ts-0434-fh).

/// Operations that only a person may perform on proposals and questions; a run's agent is always refused.
pub const PERSON_ONLY_PLAN_OPS: [&str; 2] = ["accepted", "resolve"];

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

/// The planning CLI table that `collide guide plan` prints directly from.
pub const PLAN_CLI_COMMANDS: [(&str, &str); 8] = [
    (
        "collide task <id>",
        "Read a proposal or an item, with its epic",
    ),
    (
        "collide task create <title> kind=proposal epic=<epic> root=private",
        "Create a draft proposal in the private planning root",
    ),
    (
        "collide task create <title> kind=question epic=<epic> root=private question=<text> options=<json list> recommended=<label>",
        "Add a decision question to Decisions needed",
    ),
    (
        "collide task <proposal> addFeature section=<name> title=<text> summary=<text>",
        "Write a feature into a proposal (an empty section name is Unsorted)",
    ),
    (
        "collide task <proposal> moveFeature feature=<F1> section=<name>",
        "Move a feature to another section",
    ),
    (
        "collide task <id> setStatus <status>",
        "Move a proposal or task status (person-only for accepted/resolve)",
    ),
    (
        "collide task <id> link <target> type=<type>",
        "Link proposals, questions, and tasks",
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
         In-scope ideas go into Unsorted features; out-of-scope ideas become private follow-ups; \
         choices become questions in Decisions needed.\n\
         Create every item with `root=private`: nothing of a planning session may show in git before Share.\n\
         When the person answers a question here in their own words, ask with `resolve` to record it as a decision, \
         with their words and what was passed on: it waits for the person to confirm it.\n\
         Only the person may run person-only operations: {}. Never attempt them on your own.",
        PERSON_ONLY_PLAN_OPS.join(", ")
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
    if is_agent && PERSON_ONLY_PLAN_OPS.contains(&op) {
        return Err(format!(
            "operation `{op}` is person-only and cannot be performed by an agent"
        ));
    }
    Ok(())
}

/// Where a planning idea belongs (`ts-0434-fh`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IdeaKind {
    InScope,
    OutOfScope,
    Choice,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IdeaDestination {
    UnsortedFeature,
    PrivateFollowUp,
    DecisionsNeededQuestion,
}

pub fn route_idea(kind: IdeaKind) -> IdeaDestination {
    match kind {
        IdeaKind::InScope => IdeaDestination::UnsortedFeature,
        IdeaKind::OutOfScope => IdeaDestination::PrivateFollowUp,
        IdeaKind::Choice => IdeaDestination::DecisionsNeededQuestion,
    }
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
            assert!(text.contains(op), "missing {op}");
        }
    }

    #[test]
    fn guide_plan_lists_every_command_in_table() {
        let guide = guide_plan_text();
        for (cmd, _) in PLAN_CLI_COMMANDS {
            assert!(guide.contains(cmd), "missing {cmd}");
        }
    }

    #[test]
    fn refuses_person_only_ops_to_agents_and_routes_ideas() {
        assert!(check_plan_op_allowed("accepted", true).is_err());
        assert!(check_plan_op_allowed("resolve", true).is_err());
        assert!(check_plan_op_allowed("accepted", false).is_ok());
        assert!(check_plan_op_allowed("link", true).is_ok());
        assert_eq!(
            route_idea(IdeaKind::InScope),
            IdeaDestination::UnsortedFeature
        );
        assert_eq!(
            route_idea(IdeaKind::OutOfScope),
            IdeaDestination::PrivateFollowUp
        );
        assert_eq!(
            route_idea(IdeaKind::Choice),
            IdeaDestination::DecisionsNeededQuestion
        );
    }
}
