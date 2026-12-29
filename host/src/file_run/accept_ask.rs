//! An accept that the Desk or a terminal asked for (ts-0461-sr; 0.11, The Desk). It merges nothing: it leaves a
//! `Confirmation` item that names the run, and the person's click in the app is the accept.
//!
//! The item keeps the commit the run ended at when it was asked. A run that is no longer there to review, or that ended
//! somewhere else since, is not what was asked about: the click is refused and the item goes. A merge that git or the
//! checkout refuses leaves the item, so the person can click again once the cause is gone.

use super::FileRuns;
use crate::phases::Phases;
use collide_core::owner::{AnswerKind, QueueAnswerResult, QueueItem, QueueKind};
use serde::{Deserialize, Serialize};

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct AcceptAsk {
    accept_run: String,
    head: String,
}

fn ask_id(run: &str) -> String {
    format!("{run}-accept-asked")
}

impl FileRuns {
    /// Leaves the confirmation, and returns its item. Asked again, it replaces the one before. `by` starts its title.
    pub fn ask_accept(&self, run: &str, by: &str) -> Result<String, String> {
        let review = self.review_to_accept(run)?;
        let ask = AcceptAsk {
            accept_run: run.to_string(),
            head: self.ended_at(run)?,
        };
        let payload = serde_json::to_string(&ask).expect("an ask is JSON");
        let what = review.task.as_deref().unwrap_or("its task");
        let id = ask_id(run);
        let item = QueueItem {
            id: id.clone(),
            kind: QueueKind::Confirmation,
            title: format!("{by} asks to accept run {run} ({what})"),
            since_ms: self.now_ms(),
            answers: vec![AnswerKind::Accept, AnswerKind::Dismiss],
            cache: None,
            show: Vec::new(),
            tokens: Vec::new(),
            ..review
        };
        self.config.queue.push_with_payload(item, &payload)?;
        Ok(id)
    }

    /// Whether `item` is such a confirmation.
    pub fn is_accept_ask(&self, item: &str) -> bool {
        self.read_ask(item).is_some()
    }

    /// The person's Accept of the confirmation `item`.
    pub fn accept_asked(&self, phases: &Phases, item: &str) -> QueueAnswerResult {
        let refused = |message: String| QueueAnswerResult::Refused { message };
        let ask = self.read_ask(item);
        let (Some(ask), Some(held)) = (ask, self.config.queue.take(item)) else {
            return refused(format!("item {item:?} was answered already"));
        };
        let run = &ask.accept_run;
        let review = match self.review_to_accept(run) {
            Ok(review) => review,
            Err(message) => return refused(message),
        };
        match self.ended_at(run) {
            Ok(head) if head == ask.head => {}
            Ok(_) => {
                return refused(format!(
                    "run {run} changed after this was asked, so nothing was merged. Review it, then accept it there."
                ));
            }
            Err(message) => return refused(message),
        }
        let result = self.accept(phases, &review.id);
        if matches!(result, QueueAnswerResult::Refused { .. }) {
            let payload = serde_json::to_string(&ask).expect("an ask is JSON");
            if let Err(error) = self.config.queue.push_with_payload(held, &payload) {
                self.log(&format!(
                    "run {run}: its confirmation was not put back: {error}"
                ));
            }
        }
        result
    }

    /// Drops the confirmation of `run`, if one waits: the person dismissed it, or answered the run's review itself.
    pub fn drop_accept_ask(&self, run: &str) {
        self.config.queue.take(&ask_id(run));
    }

    fn read_ask(&self, item: &str) -> Option<AcceptAsk> {
        let held = self.config.queue.get(item)?;
        if held.kind != QueueKind::Confirmation || held.id != ask_id(held.run.as_deref()?) {
            return None;
        }
        serde_json::from_str(&self.config.queue.payload(item)?).ok()
    }

    /// The review of `run` that takes Accept. A run that waits for none has nothing to accept.
    fn review_to_accept(&self, run: &str) -> Result<QueueItem, String> {
        self.config
            .queue
            .list(Some(run))
            .into_iter()
            .find(|item| {
                item.kind == QueueKind::Review && item.answers.contains(&AnswerKind::Accept)
            })
            .ok_or_else(|| format!("run {run} has no review that waits to be accepted"))
    }

    fn ended_at(&self, run: &str) -> Result<String, String> {
        self.config
            .store
            .phase_heads(run)
            .map_err(|error| format!("Collide could not read where run {run} ended: {error}"))?
            .into_iter()
            .last()
            .and_then(|heads| heads.end_head)
            .ok_or_else(|| format!("Collide did not keep the commit run {run} ended at"))
    }
}
