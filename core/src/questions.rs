//! Where a run's questions and their answers are kept (`questions.keep`; 0.7, 0.8, Stage 9a).
//!
//! - `notes`: written on the task itself through a source op (`comment` or `addNote`).
//! - `items`: filed as a linked `qu-` question item (`create` with `kind: "question"`, then `resolve`).
//! - `local`: kept in Collide's store on this machine only.
//! - `none`: shown while the run lives, then deleted when the run ends.
//!
//! A pack may set the default for its own source on its `providers:` entry (`questions:`), including `ask`, which
//! raises one Queue item per board and keeps questions `local` until the person answers.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::fmt;

/// The four storage policies for `questions.keep`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum QuestionsKeep {
    #[default]
    Notes,
    Items,
    Local,
    None,
}

impl QuestionsKeep {
    pub const ALL: [QuestionsKeep; 4] = [
        QuestionsKeep::Notes,
        QuestionsKeep::Items,
        QuestionsKeep::Local,
        QuestionsKeep::None,
    ];

    pub const WORDS: [&'static str; 4] = ["notes", "items", "local", "none"];

    pub fn as_str(self) -> &'static str {
        match self {
            QuestionsKeep::Notes => "notes",
            QuestionsKeep::Items => "items",
            QuestionsKeep::Local => "local",
            QuestionsKeep::None => "none",
        }
    }

    pub fn parse(raw: &str) -> Option<QuestionsKeep> {
        match raw {
            "notes" => Some(QuestionsKeep::Notes),
            "items" => Some(QuestionsKeep::Items),
            "local" => Some(QuestionsKeep::Local),
            "none" => Some(QuestionsKeep::None),
            _ => None,
        }
    }
}

impl fmt::Display for QuestionsKeep {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// The default a pack declares on a `providers:` entry (`providers.<source>.questions`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum QuestionsDefault {
    Notes,
    Items,
    Local,
    None,
    Ask,
}

impl QuestionsDefault {
    pub fn as_str(self) -> &'static str {
        match self {
            QuestionsDefault::Notes => "notes",
            QuestionsDefault::Items => "items",
            QuestionsDefault::Local => "local",
            QuestionsDefault::None => "none",
            QuestionsDefault::Ask => "ask",
        }
    }

    pub fn parse(raw: &str) -> Option<QuestionsDefault> {
        match raw {
            "notes" => Some(QuestionsDefault::Notes),
            "items" => Some(QuestionsDefault::Items),
            "local" => Some(QuestionsDefault::Local),
            "none" => Some(QuestionsDefault::None),
            "ask" => Some(QuestionsDefault::Ask),
            _ => None,
        }
    }
}

impl fmt::Display for QuestionsDefault {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// What a source declares that `questions.keep` can use.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct QuestionsSourceCaps {
    /// True when the source declares a note/comment op (`comment` or `addNote`).
    pub notes: bool,
    /// True when the source declares a `question` kind together with `create` (and `resolve`).
    pub items: bool,
}

/// Computes the effective `questions.keep` for `source` given its configured value and what the source declares.
/// Returns `(effective, fallback_notice)`. When a source lacks the operation for the configured value (or `ask` has
/// not been answered yet), the effective value is `local` and `fallback_notice` explains why for Settings.
pub fn effective_questions_keep(
    source: &str,
    configured: QuestionsDefault,
    caps: QuestionsSourceCaps,
) -> (QuestionsKeep, Option<String>) {
    match configured {
        QuestionsDefault::Notes => {
            if caps.notes {
                (QuestionsKeep::Notes, None)
            } else {
                (
                    QuestionsKeep::Local,
                    Some(format!(
                        "`questions.keep.{source}` is set to `notes`, but source `{source}` has no `comment` or `addNote` op; keeping questions local."
                    )),
                )
            }
        }
        QuestionsDefault::Items => {
            if caps.items {
                (QuestionsKeep::Items, None)
            } else {
                (
                    QuestionsKeep::Local,
                    Some(format!(
                        "`questions.keep.{source}` is set to `items`, but source `{source}` has no `question` kind with `create` and `resolve`; keeping questions local."
                    )),
                )
            }
        }
        QuestionsDefault::Local => (QuestionsKeep::Local, None),
        QuestionsDefault::None => (QuestionsKeep::None, None),
        QuestionsDefault::Ask => (
            QuestionsKeep::Local,
            Some(format!(
                "`questions.keep.{source}` is waiting for your choice in the Queue; keeping questions local until you answer."
            )),
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn effective_keep_uses_configured_when_supported() {
        let all = QuestionsSourceCaps {
            notes: true,
            items: true,
        };
        assert_eq!(
            effective_questions_keep("plan", QuestionsDefault::Notes, all),
            (QuestionsKeep::Notes, None)
        );
        assert_eq!(
            effective_questions_keep("plan", QuestionsDefault::Items, all),
            (QuestionsKeep::Items, None)
        );
        assert_eq!(
            effective_questions_keep("plan", QuestionsDefault::Local, all),
            (QuestionsKeep::Local, None)
        );
        assert_eq!(
            effective_questions_keep("plan", QuestionsDefault::None, all),
            (QuestionsKeep::None, None)
        );
    }

    #[test]
    fn effective_keep_falls_back_to_local_with_notice_when_unsupported() {
        let none = QuestionsSourceCaps::default();
        let (eff_notes, notice_notes) =
            effective_questions_keep("plain", QuestionsDefault::Notes, none);
        assert_eq!(eff_notes, QuestionsKeep::Local);
        assert!(notice_notes.unwrap().contains("no `comment` or `addNote`"));

        let (eff_items, notice_items) =
            effective_questions_keep("github", QuestionsDefault::Items, QuestionsSourceCaps {
                notes: true,
                items: false,
            });
        assert_eq!(eff_items, QuestionsKeep::Local);
        assert!(notice_items.unwrap().contains("no `question` kind"));

        let (eff_ask, notice_ask) =
            effective_questions_keep("beads", QuestionsDefault::Ask, none);
        assert_eq!(eff_ask, QuestionsKeep::Local);
        assert!(notice_ask.unwrap().contains("waiting for your choice"));
    }
}
