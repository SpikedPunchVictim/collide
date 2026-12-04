//! What `ask.usage` answers (ts-0210-mz; 0.3, Usage; 0.7, Test this agent): for each entry the Agents page shows, the
//! last use, the asks and the spend of the last seven days read from the ask records, and the last test result.
//!
//! A record is `asks/<ask id>/record.json` ([`crate::ask_runner`]). A test of an entry is an ask and writes one too,
//! with nothing to tell it from the rest, so it counts as a use and as spend: it ran the agent and the agent may have
//! billed for it. A record that cannot be read is skipped: it names no agent we can trust. The `tests` folder holds the
//! last results and is not an ask.
//!
//! The spend adds the USD cost of the asks of the week that reported one. It is `exact` when every such ask reported
//! its cost exactly, `partial` when some did not report or reported a partial figure, and `unreported` (with no sum,
//! never 0) when none reported.
//!
//! `listening` is the `listeners.found` of the entry's latest ask whose record has a `listeners` object
//! ([`crate::listeners::ListenerLog`]); it is empty, and so left out, when nothing was found.

use crate::ask_test::last_test;
use collide_core::agent::{Asks, UsageQuality};
use collide_core::ask::{AgentTestState, AgentUsage, ConfinementProbe, Listening};
use collide_core::settings::AgentKind;
use serde_json::Value;
use std::fs;
use std::path::Path;

/// Seven days, in milliseconds.
pub const WEEK_MS: u64 = 7 * 24 * 60 * 60 * 1000;

/// One ask record, reduced to what the usage needs.
struct Used {
    agent: String,
    ended_ms: u64,
    /// The USD cost, when the ask reported one, with the quality it was reported at.
    cost: Option<(f64, UsageQuality)>,
    /// The ports the ask's `listeners.found` names, or `None` for a record with no `listeners` object (a Claude ask
    /// records `null`). `Some` of nothing is an ask whose checks found no port, or did not look.
    listening: Option<Vec<Listening>>,
}

fn used_from(record: &Value) -> Option<Used> {
    let agent = record.get("agent")?.as_str()?.to_string();
    let ended_ms = record
        .get("ended_ms")
        .or_else(|| record.get("started_ms"))?
        .as_u64()?;
    let outcome = record.get("outcome");
    let quality = match outcome.and_then(|o| o.get("quality")?.as_str()) {
        Some("exact") => UsageQuality::Exact,
        Some("partial") => UsageQuality::Partial,
        _ => UsageQuality::Unreported,
    };
    let reported = outcome
        .and_then(|o| o.get("cost"))
        .filter(|c| c.get("type").and_then(Value::as_str) == Some("reported"));
    let money = reported.and_then(|c| c.get("cost"));
    let usd = money
        .filter(|m| m.get("currency").and_then(Value::as_str) == Some("USD"))
        .and_then(|m| m.get("amount")?.as_f64());
    Some(Used {
        agent,
        ended_ms,
        listening: listening_in(record),
        // A reported cost in another currency cannot be added to dollars: the ask counts as not reported.
        cost: usd.map(|amount| (amount, quality)),
    })
}

/// The ports of a record's `listeners.found`. A check that did not look has a `problem` and an empty `found`, so the
/// union holds nothing from it and a blind ask names no port.
fn listening_in(record: &Value) -> Option<Vec<Listening>> {
    let found = record.get("listeners")?.get("found")?.as_array()?;
    Some(
        found
            .iter()
            .filter_map(|each| {
                let address = each.get("address")?.as_str()?.to_string();
                let port = u16::try_from(each.get("port")?.as_u64()?).ok()?;
                Some(Listening { address, port })
            })
            .collect(),
    )
}

fn records(asks_dir: &Path) -> Vec<Used> {
    let Ok(entries) = fs::read_dir(asks_dir) else {
        return Vec::new();
    };
    entries
        .flatten()
        .filter(|entry| entry.file_name() != "tests")
        .filter_map(|entry| fs::read_to_string(entry.path().join("record.json")).ok())
        .filter_map(|text| serde_json::from_str::<Value>(&text).ok())
        .filter_map(|record| used_from(&record))
        .collect()
}

fn test_state(asks_dir: &Path, agent: &str) -> AgentTestState {
    match last_test(asks_dir, agent) {
        None => AgentTestState {
            probe: ConfinementProbe::NotTested,
            at_ms: None,
            result: None,
            unreadable: false,
        },
        Some(last) => match last.result {
            Ok(result) => AgentTestState {
                probe: result.probe,
                at_ms: last.at_ms,
                result: Some(result),
                unreadable: false,
            },
            // A record that is there and cannot be read may have said red, so it reads red.
            Err(_) => AgentTestState {
                probe: ConfinementProbe::Red,
                at_ms: last.at_ms,
                result: None,
                unreadable: true,
            },
        },
    }
}

fn row(agent: &str, all: &[Used], asks_dir: &Path, now_ms: u64, asks: Asks) -> AgentUsage {
    let mine: Vec<&Used> = all.iter().filter(|used| used.agent == agent).collect();
    let week: Vec<&&Used> = mine
        .iter()
        .filter(|used| now_ms.saturating_sub(used.ended_ms) <= WEEK_MS)
        .collect();
    let costs: Vec<(f64, UsageQuality)> = week.iter().filter_map(|used| used.cost).collect();
    let spend_usd = (!costs.is_empty()).then(|| costs.iter().map(|(amount, _)| amount).sum());
    let spend_quality = if costs.is_empty() {
        UsageQuality::Unreported
    } else if costs.len() == week.len() && costs.iter().all(|(_, q)| *q == UsageQuality::Exact) {
        UsageQuality::Exact
    } else {
        UsageQuality::Partial
    };
    AgentUsage {
        agent: agent.to_string(),
        last_used_ms: mine.iter().map(|used| used.ended_ms).max(),
        asks_this_week: week.len() as u64,
        asks,
        spend_usd,
        spend_quality,
        listening: listening_of(&mine),
        test: test_state(asks_dir, agent),
    }
}

/// The ports the entry's latest ask that has a `listeners` object found it listening on. An older ask's ports are not
/// told for a newer ask that found none: they were not "on its last ask".
fn listening_of(mine: &[&Used]) -> Vec<Listening> {
    mine.iter()
        .filter(|used| used.listening.is_some())
        .max_by_key(|used| used.ended_ms)
        .and_then(|used| used.listening.clone())
        .unwrap_or_default()
}

/// What the capability table says for `asks` of an entry of this kind. Claude Code has a table. An ACP entry has none
/// until Stage 6b brings a profile for it, and an External entry is launched by nobody, so both read `unknown`.
pub fn asks_of_kind(kind: Option<AgentKind>) -> Asks {
    match kind {
        Some(AgentKind::ClaudeCode) => crate::adapters::claude::capabilities().asks,
        Some(AgentKind::Acp | AgentKind::External) | None => Asks::Unknown,
    }
}

/// One row for each of `agents`, in order, from the records under `asks_dir` as of `now_ms`. `asks_of` says what the
/// capability table has for an entry's `asks`.
pub fn usage_of(
    asks_dir: &Path,
    agents: &[String],
    now_ms: u64,
    asks_of: &dyn Fn(&str) -> Asks,
) -> Vec<AgentUsage> {
    let all = records(asks_dir);
    agents
        .iter()
        .map(|agent| row(agent, &all, asks_dir, now_ms, asks_of(agent)))
        .collect()
}
