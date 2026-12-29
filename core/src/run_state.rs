//! Run state as `when:` reads it (0.5): what each hook call left, one entry per invocation, keyed by `pack/hook` plus
//! the phase, round and fan-out instance.

use serde_json::{Map, Value};
use std::collections::BTreeMap;

/// What one hook call left.
#[derive(Debug, Clone, PartialEq)]
pub struct StateEntry {
    /// `pack/hook`.
    pub hook: String,
    pub phase: Option<String>,
    pub round: u32,
    /// The fan-out instance's label.
    pub instance: Option<String>,
    pub outputs: Value,
}

/// The variables of a `when:`: `launch.<name>`, `state["pack/hook"]` (the latest entry's outputs) and, inside a
/// fan-out instance, `instance`. An instance reads its own entries and those of no instance, never a sibling's.
/// `entries` are in the order their hooks ended.
pub fn when_vars(
    launch: &BTreeMap<String, Value>,
    entries: &[StateEntry],
    instance: Option<&str>,
) -> BTreeMap<String, Value> {
    let mut state = Map::new();
    for entry in entries {
        if entry.instance.is_none() || entry.instance.as_deref() == instance {
            state.insert(entry.hook.clone(), entry.outputs.clone());
        }
    }
    let mut vars = BTreeMap::from([
        (
            "launch".to_string(),
            Value::Object(launch.clone().into_iter().collect()),
        ),
        ("state".to_string(), Value::Object(state)),
    ]);
    if let Some(label) = instance {
        vars.insert("instance".to_string(), Value::String(label.to_string()));
    }
    vars
}
