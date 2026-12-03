//! The run's guard mode (0.3, How a Claude run is guarded; 0.7, Run guardrail keys; 0.9; ts-0246-ft): `contained` or
//! `ask_everything`. It is not [`crate::owner::RunMode`], which is `headless` or `interactive` and says how the
//! session is launched.
//!
//! The mode has three places a person sets it: a user default, a value for one board (both in the user's own files,
//! `run.guard_mode`) and a value for one launch. The launch wins, then the board, then the default. A task from an
//! author Collide does not trust always gets `ask_everything` and the source says so (0.9). The repo's file may not
//! set the key (`crate::settings::repo_file_refusals`).
//!
//! Resolving is [`resolve_guard_mode`], a pure function. Nothing here reads a file or knows who wrote a task: the
//! caller passes the three values and whether the author is untrusted.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// The settings key of the user default and of the per-board value.
pub const GUARD_MODE_KEY: &str = "run.guard_mode";

/// The words a launch shows for a run whose task came from an author Collide does not trust.
pub const UNTRUSTED_AUTHOR_REASON: &str =
    "The task's author is not trusted: every command and every edit asks first.";

/// How much a run's agent asks before it acts. `contained` lets commands run inside the sandbox and asks about a new
/// host. `ask_everything` keeps the sandbox and the hook and asks about every command and every edit (0.3).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum GuardMode {
    #[default]
    Contained,
    AskEverything,
}

impl GuardMode {
    /// The values a setting may hold, in the order a person is offered them.
    pub const ALL: [GuardMode; 2] = [GuardMode::Contained, GuardMode::AskEverything];

    /// The word the wire and the settings file use.
    pub const fn as_str(self) -> &'static str {
        match self {
            GuardMode::Contained => "contained",
            GuardMode::AskEverything => "ask_everything",
        }
    }

    /// The mode a setting's text names, or `None` for any other text.
    pub fn parse(text: &str) -> Option<GuardMode> {
        GuardMode::ALL
            .into_iter()
            .find(|mode| mode.as_str() == text)
    }
}

/// Where a run's guard mode came from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum GuardSource {
    // The launch named it.
    Launch,
    // The person's value for this board.
    Board,
    // The person's default, or the built-in `contained` when they set none.
    Default,
    // The task's author is not trusted, whatever the other three say.
    UntrustedAuthor,
}

/// A resolved guard mode and where it came from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct GuardChoice {
    pub mode: GuardMode,
    pub source: GuardSource,
}

impl GuardChoice {
    /// Why the mode is what it is, for a source that needs saying: only an untrusted author's.
    pub fn reason(&self) -> Option<&'static str> {
        (self.source == GuardSource::UntrustedAuthor).then_some(UNTRUSTED_AUTHOR_REASON)
    }
}

/// The guard mode of a run: `launch`, else `board`, else `default`, else `contained`. `author_untrusted` makes it
/// `ask_everything` with source `untrusted_author`, whatever the other three say.
pub fn resolve_guard_mode(
    launch: Option<GuardMode>,
    board: Option<GuardMode>,
    default: Option<GuardMode>,
    author_untrusted: bool,
) -> GuardChoice {
    if author_untrusted {
        return GuardChoice {
            mode: GuardMode::AskEverything,
            source: GuardSource::UntrustedAuthor,
        };
    }
    if let Some(mode) = launch {
        return GuardChoice {
            mode,
            source: GuardSource::Launch,
        };
    }
    if let Some(mode) = board {
        return GuardChoice {
            mode,
            source: GuardSource::Board,
        };
    }
    GuardChoice {
        mode: default.unwrap_or_default(),
        source: GuardSource::Default,
    }
}
