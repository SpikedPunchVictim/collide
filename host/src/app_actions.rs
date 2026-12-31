//! Every action of the app and the command that does it (ts-0503-cp): one row for each method the window declares in
//! `app/src/owner/methods.ts`. A test reads that file, so an action added to the app with no row here fails, and so
//! does a row whose command left the tree.
//!
//! An action with no command says why. [`By::Person`] is an answer only a person gives: `collide call` refuses it
//! before it asks the daemon, because the daemon takes a terminal for the person and cannot tell an agent in it.

/// How an action is done from the command line.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum By {
    /// The first word after `collide` of the command made for it.
    Command(&'static str),
    /// `collide call <method> [<json>]`: it has no command of its own.
    Call,
    /// None, because only a person does it. The text says where.
    Person(&'static str),
    /// None, because it is a part of the window or of the connection and not something a person does.
    Window(&'static str),
}

const TERMINAL: By = By::Person("a person types in a run's terminal, on the Overview");
const ENDPOINT: By = By::Window("the shell and its window settle it between them");

/// The table, in the order of `methods.ts`.
pub const ACTIONS: &[(&str, By)] = &[
    ("daemon.status", By::Call),
    ("daemon.host_sample", By::Call),
    ("daemon.recapture_environment", By::Call),
    ("daemon.agent_versions", By::Call),
    (
        "daemon.subscribe",
        By::Window("it is a stream of notices; `collide runs <run> wait` waits for a run"),
    ),
    ("daemon.log", By::Call),
    ("board.list", By::Command("board")),
    ("board.open", By::Call),
    ("board.ecosystems", By::Call),
    (
        "board.set_ecosystems",
        By::Person("a person turns build caches on in the app"),
    ),
    ("board.pick", By::Call),
    ("board.remove", By::Command("board")),
    ("board.checks", By::Call),
    ("board.stack_presets", By::Call),
    (
        "board.promote_ruling",
        By::Person(
            "a person adds a ruling to the repo's instructions, after they decide in the app",
        ),
    ),
    ("board.locate", By::Call),
    ("board.init", By::Command("init")),
    ("board.trust", By::Command("trust")),
    ("board.trust_review", By::Command("trust")),
    ("task.list", By::Command("tasks")),
    ("task.get", By::Command("task")),
    ("task.bodies", By::Call),
    ("task.apply", By::Command("task")),
    ("task.create", By::Command("task")),
    ("task.reid", By::Command("task")),
    ("task.preview", By::Call),
    ("task.views", By::Call),
    ("task.save_view", By::Call),
    ("task.save_snapshot", By::Call),
    ("task.snapshots", By::Call),
    ("task.snapshot", By::Call),
    ("task.delete_snapshot", By::Call),
    ("task.sections", By::Command("sections")),
    ("task.changes", By::Call),
    ("task.diff", By::Call),
    ("task.unrecorded", By::Call),
    (
        "task.record",
        By::Person("a person presses Record in the app"),
    ),
    ("run.start", By::Command("start")),
    ("run.preview", By::Call),
    ("run.start_file", By::Command("run")),
    ("run.list", By::Command("runs")),
    ("run.get", By::Command("runs")),
    ("run.guard", By::Call),
    ("run.record", By::Call),
    ("run.usage", By::Call),
    ("run.stop", By::Command("stop")),
    (
        "run.pause",
        By::Person("a person pauses a run, on the Overview"),
    ),
    (
        "run.resume",
        By::Person("a person carries on a run they paused, on the Overview"),
    ),
    (
        "run.revoke_host",
        By::Person("the person takes back what they allowed, on the Overview"),
    ),
    (
        "run.rewind",
        By::Person("a person rewinds a run in the app, on the Overview"),
    ),
    ("run.diff", By::Command("runs")),
    ("run.output", By::Command("runs")),
    ("run.calls", By::Call),
    ("run.optimize", By::Call),
    ("run.optimize_cancel", By::Call),
    (
        "run.intervene",
        By::Person("a person writes to a working agent, on the Overview"),
    ),
    ("run.take_over", TERMINAL),
    ("run.terminal_input", TERMINAL),
    ("run.terminal_resize", TERMINAL),
    ("run.detach", TERMINAL),
    ("run.ask_accept", By::Command("accept")),
    ("run.end_take_over", TERMINAL),
    (
        "run.seen_set",
        By::Person("a turn is seen when a person reads it, on the Comms page"),
    ),
    ("run.seen_get", By::Call),
    ("event.post", By::Call),
    ("event.list", By::Call),
    ("group.start", By::Call),
    ("group.list", By::Call),
    ("group.advance", By::Call),
    ("workflow.save_template", By::Call),
    ("workflow.list_templates", By::Call),
    ("workflow.check_request", By::Call),
    ("workflow.set_phase_model", By::Call),
    ("workflow.get_phase_models", By::Call),
    ("grant.authorize", By::Call),
    ("grant.close", By::Call),
    ("grant.records", By::Call),
    ("desk.open", TERMINAL),
    (
        "desk.sync",
        By::Window("`collide desk` is the other side of it"),
    ),
    ("desk.screen", By::Command("desk")),
    ("desk.focus", By::Command("desk")),
    (
        "desk.plan",
        By::Window("it opens a planning session in a terminal of the app"),
    ),
    ("queue.list", By::Command("queue")),
    ("queue.context", By::Call),
    (
        "queue.answer",
        By::Person("the person answers on the Overview"),
    ),
    ("session_queue.add", By::Command("queue")),
    ("session_queue.next", By::Command("queue")),
    ("session_queue.done", By::Command("queue")),
    ("session_queue.list", By::Command("queue")),
    ("up_next.add", By::Command("next")),
    ("up_next.list", By::Command("next")),
    ("up_next.move", By::Command("next")),
    ("up_next.remove", By::Command("next")),
    ("up_next.set_options", By::Command("next")),
    ("up_next.resume", By::Command("next")),
    ("up_next.skip", By::Command("next")),
    ("up_next.advance", By::Command("next")),
    ("workspace.list", By::Call),
    ("workspace.remove", By::Call),
    ("workspace.resume", By::Call),
    ("workspace.disk", By::Command("disk")),
    ("workspace.clear", By::Command("disk")),
    ("config.get", By::Command("config")),
    ("config.set", By::Command("config")),
    ("config.hosts", By::Call),
    ("config.pack_list", By::Command("pack")),
    ("config.pack_add", By::Command("pack")),
    ("config.pack_link", By::Command("pack")),
    ("config.pack_enable", By::Command("pack")),
    ("config.pack_update", By::Command("pack")),
    ("config.reset", By::Call),
    ("ask.start", By::Call),
    ("ask.cancel", By::Call),
    ("ask.test", By::Call),
    ("ask.usage", By::Call),
    ("ui_tools.reply", ENDPOINT),
    (
        "ui_tools.token",
        By::Person("the token lets an agent drive the window; the Agents page shows it"),
    ),
    (
        "ui_tools.rotate",
        By::Person(
            "a new token cuts off every agent that has the old one; the Agents page does it",
        ),
    ),
    ("ui_tools.status", ENDPOINT),
    (
        "shell.open_external",
        By::Window("a terminal opens a link itself"),
    ),
    ("shell.pick_folder", By::Window("a command takes the path")),
    (
        "shell.save_file",
        By::Window("a command writes its own file or redirects its output"),
    ),
    ("shell.set_defaults", ENDPOINT),
];

/// The row of `method`.
pub fn find(method: &str) -> Option<By> {
    ACTIONS
        .iter()
        .find(|(name, _)| *name == method)
        .map(|(_, by)| *by)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::commands;
    use std::collections::BTreeSet;

    /// The methods `methods.ts` declares: each is a key of one of its tables.
    fn declared(text: &str) -> BTreeSet<&str> {
        text.lines()
            .filter_map(|line| line.trim_start().strip_prefix('\'')?.split_once("': call<"))
            .map(|(name, _)| name)
            .collect()
    }

    /// What is wrong with the table for an app that declares `methods`.
    fn problems(methods: &BTreeSet<&str>) -> Vec<String> {
        let rows: BTreeSet<&str> = ACTIONS.iter().map(|(name, _)| *name).collect();
        let none = methods.difference(&rows).map(|m| format!("{m} has no row"));
        let gone = rows
            .difference(methods)
            .map(|m| format!("{m} left the app"));
        none.chain(gone).collect()
    }

    const METHODS: &str = include_str!("../../app/src/owner/methods.ts");

    #[test]
    fn every_action_of_the_app_has_a_row() {
        assert_eq!(problems(&declared(METHODS)), Vec::<String>::new());
    }

    #[test]
    fn an_action_with_no_row_is_a_problem() {
        let text = format!("{METHODS}\n  'run.teleport': call<A, B>(),\n");
        assert_eq!(problems(&declared(&text)), ["run.teleport has no row"]);
    }

    #[test]
    fn no_action_has_two_rows() {
        let rows: BTreeSet<&str> = ACTIONS.iter().map(|(name, _)| *name).collect();
        assert_eq!(rows.len(), ACTIONS.len());
    }

    #[test]
    fn every_command_the_table_names_is_in_the_tree() {
        for (method, by) in ACTIONS {
            if let By::Command(name) = by {
                assert!(commands::find(name).is_some(), "{method}: collide {name}");
            }
        }
    }
}
