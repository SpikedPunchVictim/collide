//! Planning session charter, `collide guide plan`, person-only operation checks, and idea routing (ts-0433-fz,
//! ts-0434-fh).

/// Operations that only a person may perform on proposals and questions; a run's agent is always refused.
pub const PERSON_ONLY_PLAN_OPS: [&str; 2] = ["accepted", "resolve"];

/// The planning CLI table that `collide guide plan` prints directly from.
pub const PLAN_CLI_COMMANDS: [(&str, &str); 5] = [
    (
        "collide task create --kind proposal",
        "Create a draft proposal in the private planning root",
    ),
    (
        "collide task create --kind question",
        "Add a decision question to Decisions needed",
    ),
    (
        "collide task <id> setStatus",
        "Move a proposal or task status (person-only for accepted/resolve)",
    ),
    (
        "collide task <id> link",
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
