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

/// Words that go before a command in the shell's own grammar, and are none themselves.
const LEADS: [&str; 10] = [
    "do", "then", "else", "elif", "if", "while", "until", "!", "{", "time",
];
/// Words whose command holds nothing that runs: what follows them is a name, a list or a test.
const NOT_RUN: [&str; 9] = [
    "cd", "for", "select", "function", "done", "fi", "}", "[", "[[",
];

/// A command line as 0.13's privacy rule keeps it: of each command, in order, the executable's basename, its flag
/// names, and the first positional when it is a lowercase safe token, such as a subcommand. The commands are joined
/// with `; ` whatever joined them, and one that repeats is kept once. No value is kept: a quoted word is never kept
/// after the executable, a long flag loses what follows `=`, and a short flag longer than three letters may carry a
/// value, so it is dropped. A command whose executable cannot be named is left out; `None` when none can.
pub fn reduce_command(line: &str) -> Option<String> {
    let mut kept: Vec<String> = Vec::new();
    for words in commands(line) {
        let mut words = words
            .into_iter()
            .skip_while(|word| is_assignment(&word.text) || LEADS.contains(&word.text.as_str()))
            .peekable();
        match words.peek().map(|word| word.text.as_str()) {
            // The patterns of a `case` read as commands, so nothing from it on is named.
            Some("case") => break,
            Some(word) if NOT_RUN.contains(&word) => continue,
            _ => {}
        }
        if let Some(command) = reduce_one(words).filter(|command| !kept.contains(command)) {
            kept.push(command);
        }
    }
    (!kept.is_empty()).then(|| kept.join("; "))
}

fn reduce_one(mut words: impl Iterator<Item = Word>) -> Option<String> {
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

#[derive(Default)]
struct Word {
    text: String,
    /// Some of it was quoted or escaped.
    quoted: bool,
}

/// The line's commands, each as its words. Not a shell parser: it has to keep a quoted value in one word, and never
/// to take for a command a word that is none. So what follows a redirection, a closing bracket or a closing backtick
/// is dropped up to the next `;`, `&`, `|` or newline, and the text of a heredoc, a comment, an array, arithmetic and
/// a `[[ ]]` test is not read.
fn commands(line: &str) -> Vec<Vec<Word>> {
    let mut read = Reader::default();
    let chars: Vec<char> = line.chars().collect();
    let at = |i: usize| chars.get(i).copied();
    let mut heredocs: Vec<String> = Vec::new();
    let mut in_backticks = false;
    let mut i = 0;
    while let Some(c) = at(i) {
        i += 1;
        match c {
            '\'' | '"' => {
                // `$'…'` takes a backslash as double quotes do.
                let escapes = c == '"' || read.word_text().ends_with('$');
                read.quoted();
                while let Some(inner) = at(i) {
                    i += 1;
                    if inner == c {
                        break;
                    }
                    if inner == '\\' && escapes {
                        read.push(at(i));
                        i += 1;
                    } else {
                        read.push(Some(inner));
                    }
                }
            }
            '\\' if at(i) == Some('\n') => i += 1,
            '\\' => {
                read.quoted();
                read.push(at(i));
                i += 1;
            }
            '#' if read.word.is_none() => {
                while at(i).is_some_and(|c| c != '\n') {
                    i += 1;
                }
            }
            '\n' => {
                read.end_command();
                for end in heredocs.drain(..) {
                    while i < chars.len() {
                        let text: String = chars[i..].iter().take_while(|c| **c != '\n').collect();
                        i += text.chars().count() + 1;
                        if text.trim_start_matches('\t') == end {
                            break;
                        }
                    }
                }
            }
            c if c.is_whitespace() => read.end_word(),
            _ if read.in_test => {
                read.push(Some(c));
                if read.word_text() == "]]" {
                    read.end_word();
                }
            }
            '<' if at(i) == Some('<') && at(i + 1) != Some('<') => {
                read.drop_rest();
                i += 1;
                while at(i).is_some_and(|c| c == '-' || c == ' ') {
                    i += 1;
                }
                let mut end = String::new();
                while let Some(c) = at(i).filter(|c| !c.is_whitespace() && !";&|()<>".contains(*c))
                {
                    if !"'\"\\".contains(c) {
                        end.push(c);
                    }
                    i += 1;
                }
                heredocs.push(end);
            }
            '<' | '>' => {
                read.drop_rest();
                // `>&2` and `>|file`: no end of the command.
                if at(i).is_some_and(|c| c == '&' || c == '|') {
                    i += 1;
                }
            }
            '(' if at(i) == Some('(') => {
                read.drop_rest();
                while i < chars.len() && !(chars[i] == ')' && at(i + 1) == Some(')')) {
                    i += 1;
                }
                i += 2;
            }
            '(' if read.word_text().ends_with('=') => {
                read.drop_rest();
                while at(i).is_some_and(|c| c != ')') {
                    i += 1;
                }
                i += 1;
            }
            '`' if in_backticks => {
                in_backticks = false;
                read.end_command();
                read.drop_rest();
            }
            '`' => {
                in_backticks = true;
                read.end_command();
            }
            ')' => {
                read.end_command();
                read.drop_rest();
            }
            ';' | '&' | '|' | '(' => read.end_command(),
            _ => read.push(Some(c)),
        }
    }
    read.end_command();
    read.commands
}

/// The commands read so far, the one being read and its last word.
#[derive(Default)]
struct Reader {
    commands: Vec<Vec<Word>>,
    words: Vec<Word>,
    word: Option<Word>,
    /// The words up to the next end of a command are no part of one.
    dropping: bool,
    /// Between `[[` and `]]`, where `&&`, `<` and brackets belong to the test.
    in_test: bool,
}

impl Reader {
    fn word(&mut self) -> &mut Word {
        self.word.get_or_insert_with(Word::default)
    }

    fn word_text(&self) -> &str {
        self.word.as_ref().map_or("", |word| &word.text)
    }

    fn quoted(&mut self) {
        self.word().quoted = true;
    }

    fn push(&mut self, c: Option<char>) {
        self.word().text.extend(c);
    }

    fn end_word(&mut self) {
        let Some(word) = self.word.take() else {
            return;
        };
        if !word.quoted && (word.text == "[[" || word.text == "]]") {
            self.in_test = word.text == "[[";
        }
        if !self.dropping {
            self.words.push(word);
        }
    }

    fn drop_rest(&mut self) {
        self.end_word();
        self.dropping = true;
    }

    fn end_command(&mut self) {
        self.end_word();
        self.dropping = false;
        self.in_test = false;
        if !self.words.is_empty() {
            self.commands.push(std::mem::take(&mut self.words));
        }
    }
}
