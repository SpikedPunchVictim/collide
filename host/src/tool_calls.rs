//! A run's tool calls as `run.calls` answers them (ts-0403-bm; 0.11, Tool-call time breakdown): the filters, the time
//! inside the window, the two totals, and the reduction of a command before it is stored.

use crate::metrics_store::Span;
use collide_core::owner::{RunCall, RunCallPhase, RunCallResult, RunCallsParams, RunCallsResult};

/// One timed call as the store holds it, in wall-clock milliseconds.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ToolCallRow {
    pub phase: String,
    pub call_id: String,
    pub tool: Option<String>,
    pub command: Option<String>,
    pub started_ms: i64,
    pub ended_ms: Option<i64>,
    pub failed: bool,
    pub refused: bool,
}

fn ms(value: i64) -> u64 {
    u64::try_from(value).unwrap_or(0)
}

/// The calls of `rows` that match `params`, with their totals. `rows` are in the order they started.
pub fn answer(params: &RunCallsParams, rows: Vec<ToolCallRow>, phases: &[Span]) -> RunCallsResult {
    let from = params.from_ms.unwrap_or(0);
    let to = params.to_ms.unwrap_or(u64::MAX);
    let mut calls = Vec::new();
    let (mut summed_ms, mut wall_ms, mut untimed) = (0, 0, 0);
    // How far the union of the counted times reaches: the calls come by start, so one pass adds it up.
    let mut covered = 0;
    for row in rows {
        if params
            .phase
            .as_ref()
            .is_some_and(|phase| *phase != row.phase)
            || params.tool.is_some() && params.tool != row.tool
        {
            continue;
        }
        let started = ms(row.started_ms);
        let ended = row.ended_ms.map(|end| ms(end).max(started));
        // A call with no end has an unknown extent, so only its start can put it in a window.
        let inside = started <= to && ended.map_or(started >= from, |end| end >= from);
        let duration = ended.map(|end| end - started);
        let long_enough = params
            .min_duration_ms
            .is_none_or(|min| duration.is_some_and(|duration| duration >= min));
        if !inside || !long_enough {
            continue;
        }
        let counted = ended.map(|end| {
            let (start, end) = (started.max(from), end.min(to));
            let counted = end.saturating_sub(start);
            summed_ms += counted;
            wall_ms += end.saturating_sub(start.max(covered));
            covered = covered.max(end);
            counted
        });
        untimed += u64::from(counted.is_none());
        let result = if row.refused {
            Some(RunCallResult::Refused)
        } else {
            ended.map(|_| match row.failed {
                true => RunCallResult::Failed,
                false => RunCallResult::Ok,
            })
        };
        calls.push(RunCall {
            call_id: row.call_id,
            phase: row.phase,
            tool: row.tool,
            command: row.command,
            started_ms: started,
            ended_ms: ended,
            duration_ms: duration,
            counted_ms: counted,
            result,
        });
    }
    let phases = phases
        .iter()
        .filter_map(|span| {
            let phase = span.phase.clone()?;
            if params.phase.as_ref().is_some_and(|asked| *asked != phase) {
                return None;
            }
            Some(RunCallPhase {
                phase,
                started_ms: ms(span.started_wall_ms),
                ended_ms: span.ended_wall_ms.map(ms),
            })
        })
        .collect();
    RunCallsResult {
        calls,
        summed_ms,
        wall_ms,
        untimed,
        phases,
    }
}

/// The most a kept subcommand may hold, in characters (0.13, Privacy).
const SUBCOMMAND_CHARS: usize = 32;

/// A command line as 0.13's privacy rule keeps it: the executable's basename, its flag names, and the first positional
/// when it is a lowercase safe token, such as a subcommand. Only the first command of the line is read, after any
/// leading `cd` and variable assignments. No value is kept: a quoted word is never kept after the executable, a long
/// flag loses what follows `=`, and a short flag longer than three letters may carry a value, so it is dropped. `None`
/// when no executable can be named.
pub fn reduce_command(line: &str) -> Option<String> {
    let mut commands = commands(line).into_iter();
    let mut words = commands.next()?;
    while words.first().is_some_and(|word| word.text == "cd") {
        words = commands.next()?;
    }
    let mut words = words
        .into_iter()
        .skip_while(|word| is_assignment(&word.text));
    let executable = words.next()?.text;
    let executable = executable.rsplit('/').next()?;
    let plain = |c: char| c.is_ascii_alphanumeric() || "._+-".contains(c);
    if executable.is_empty() || !executable.chars().all(plain) {
        return None;
    }
    let mut kept = vec![executable.to_string()];
    let mut positional_seen = false;
    for word in words {
        if word.text == "--" {
            break;
        }
        if word.text.starts_with('-') {
            if let Some(flag) = flag_name(&word.text).filter(|_| !word.quoted) {
                kept.push(flag.to_string());
            }
        } else if !positional_seen {
            positional_seen = true;
            if !word.quoted && is_subcommand(&word.text) {
                kept.push(word.text);
            }
        }
    }
    Some(kept.join(" "))
}

fn flag_name(word: &str) -> Option<&str> {
    if let Some(long) = word.strip_prefix("--") {
        let name = long.split('=').next()?;
        let safe = |c: char| c.is_ascii_alphanumeric() || c == '-' || c == '_';
        (!name.is_empty() && name.chars().all(safe)).then(|| &word[..name.len() + 2])
    } else {
        let short = &word[1..];
        let safe = short.len() <= 3 && short.chars().all(|c| c.is_ascii_alphanumeric());
        (!short.is_empty() && safe).then_some(word)
    }
}

fn is_subcommand(word: &str) -> bool {
    word.len() <= SUBCOMMAND_CHARS
        && word.starts_with(|c: char| c.is_ascii_lowercase())
        && word.chars().all(|c| {
            c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-' || c == '_' || c == ':'
        })
}

fn is_assignment(word: &str) -> bool {
    word.split_once('=').is_some_and(|(name, _)| {
        !name.is_empty() && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
    })
}

struct Word {
    text: String,
    /// Some of it was quoted or escaped.
    quoted: bool,
}

/// The line's commands, each as its words: split at the shell's `;`, `&`, `|`, brackets, redirections, backticks and
/// newlines that no quote holds. Not a shell parser; it only has to keep a quoted value in one word.
fn commands(line: &str) -> Vec<Vec<Word>> {
    let mut commands = Vec::new();
    let mut words = Vec::new();
    let mut word: Option<Word> = None;
    let mut quote = None;
    let mut chars = line.chars();
    while let Some(c) = chars.next() {
        if let Some(open) = quote {
            if c == open {
                quote = None;
            } else if let Some(word) = &mut word {
                // In double quotes a backslash keeps the next character from ending them.
                let escaped = (c == '\\' && open == '"').then(|| chars.next()).flatten();
                word.text.push(escaped.unwrap_or(c));
            }
            continue;
        }
        let separates = ";&|()<>`\n".contains(c);
        if separates || c.is_whitespace() {
            words.extend(word.take());
            if separates && !words.is_empty() {
                commands.push(std::mem::take(&mut words));
            }
            continue;
        }
        let word = word.get_or_insert_with(|| Word {
            text: String::new(),
            quoted: false,
        });
        match c {
            '\'' | '"' => {
                quote = Some(c);
                word.quoted = true;
            }
            '\\' => {
                word.quoted = true;
                word.text.extend(chars.next());
            }
            _ => word.text.push(c),
        }
    }
    words.extend(word);
    if !words.is_empty() {
        commands.push(words);
    }
    commands
}
