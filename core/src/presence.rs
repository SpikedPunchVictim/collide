//! A run's presence (0.3, When no person is present; open question 12; ts-0251-fc): whether a person is there to answer
//! a request that would ask. It is set when the run launches and does not change. `present` is the default. `absent`
//! is a run launched with "don't wait for me" and, once Stage 11 builds it, an Autopilot run.
//!
//! Presence is not whether the app is open and not how long an answer takes: a closed app and a slow answer leave a
//! run `present` (S15 E2). It changes one thing: a request that would ask the person is refused, with a message the
//! agent sees, and the run goes on. What the sandbox and the hook do does not depend on it.

use crate::agent::PermissionRequest;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::Value;

/// The longest tool name the refusal's message repeats, in characters.
const TOOL_CHARS: usize = 64;

/// The longest reason the refusal's message repeats, in characters.
const REASON_CHARS: usize = 200;

/// The shortest text of a request's input that the message keeps out of its reason. A shorter one is not a command.
const INPUT_TEXT_MIN: usize = 4;

/// Whether a person is there to answer a request that would ask. On the wire the words are `present` and `absent`,
/// never a boolean.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Presence {
    #[default]
    Present,
    Absent,
}

impl Presence {
    /// The word the wire uses.
    pub const fn as_str(self) -> &'static str {
        match self {
            Presence::Present => "present",
            Presence::Absent => "absent",
        }
    }
}

/// Who launched a run. Only a person exists today; Stage 11 adds the Autopilot's runs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RunOrigin {
    Person,
    Autopilot,
}

/// The presence an origin gives a run: `absent` for an Autopilot run, whatever else. A person's run is `present` unless
/// the launch said "don't wait for me", which the caller reads from the launch (`RunStartParams.presence`). No
/// Autopilot exists yet, so nothing but a test calls this with that origin.
pub fn presence_for_origin(origin: RunOrigin) -> Presence {
    match origin {
        RunOrigin::Person => Presence::Present,
        RunOrigin::Autopilot => Presence::Absent,
    }
}

/// The rule a refusal for want of a person names in the decision record (`guard.decision`, layer `harness`).
pub const RULE_NO_PERSON_PRESENT: &str = "no-person-present";

/// The rule a refusal of a file tool's request names in the decision record (`guard.decision`, layer `harness`): the
/// path is under a row of the run's read-deny list and is not one the run keeps (ts-0265-kd).
pub const RULE_READ_DENY: &str = "read-deny";

/// The rule an auto-allow of a plain `Read` of an exact staged chat attachment names in the decision record
/// (`guard.decision`, layer `harness`, `ts-0548-at`).
pub const RULE_ATTACHMENT_ALLOW: &str = "chat-attachment";

/// What the agent is told when a file tool's request is refused because its path is outside what the run may read: what
/// was refused, why, and not to try another way. It names the tool, cut to plain characters as [`refusal_message`]
/// does, and never the path.
pub fn read_deny_message(request: &PermissionRequest) -> String {
    format!(
        "{} was refused. Rule: that path is outside what this run may read or change, and no person is asked about \
         it. Instead: work with the files of your worktree, and do not try another way to reach that path.",
        plain_tool(request.tool.as_deref())
    )
}

/// What the agent is told when a request that would ask is refused for want of a person: what was refused, the rule and
/// what to do instead (0.3). It names the tool and the reason the tool's own permission check gave, when it gave one,
/// and never the command: the tool name is cut to plain characters, and a reason that holds any text of the request's
/// input is left out whole.
pub fn refusal_message(request: &PermissionRequest) -> String {
    // A request for a host names the host: it is a name already (`network_host` checks), so it holds no command.
    let what = match request.network_host() {
        Some(host) => format!("Reaching {host}"),
        None => plain_tool(request.tool.as_deref()),
    };
    let mut message = format!(
        "{what} was refused. Rule: no person is present for this run, so a request that would ask is refused."
    );
    if let Some(reason) = request
        .reason
        .as_deref()
        .and_then(|reason| plain_reason(reason, request.input.as_ref()))
    {
        message.push_str(&format!(" Reason given: {reason}"));
    }
    message.push_str(" Instead: ask the person to run this, or take another way.");
    message
}

fn plain_tool(tool: Option<&str>) -> String {
    let name: String = tool
        .unwrap_or_default()
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '.' | ':'))
        .take(TOOL_CHARS)
        .collect();
    if name.is_empty() {
        "The tool".to_string()
    } else {
        name
    }
}

/// The reason on one line, cut to [`REASON_CHARS`], ending in a full stop; `None` when it is empty or holds text of
/// `input`.
fn plain_reason(reason: &str, input: Option<&Value>) -> Option<String> {
    let mut texts = Vec::new();
    if let Some(input) = input {
        input_texts(input, &mut texts);
    }
    if texts.iter().any(|text| reason.contains(text.as_str())) {
        return None;
    }
    let line = reason.split_whitespace().collect::<Vec<_>>().join(" ");
    let mut line: String = line.chars().take(REASON_CHARS).collect();
    if line.is_empty() {
        return None;
    }
    if !line.ends_with(['.', '!', '?']) {
        line.push('.');
    }
    Some(line)
}

/// Every string of `value`, at any depth, that is long enough to be a command or a path.
fn input_texts(value: &Value, found: &mut Vec<String>) {
    match value {
        Value::String(text) if text.trim().chars().count() >= INPUT_TEXT_MIN => {
            found.push(text.trim().to_string());
        }
        Value::Array(items) => items.iter().for_each(|item| input_texts(item, found)),
        Value::Object(fields) => fields.values().for_each(|item| input_texts(item, found)),
        _ => {}
    }
}
