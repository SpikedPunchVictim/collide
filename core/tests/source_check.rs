//! The Queue item of a source that could not check (ts-0171-ds; 0.2, A check that cannot finish): the kind, the two
//! fields only it sets, Collide's words for each cause, and the answers it takes.

use collide_core::owner::{
    AnswerKind, QueueAnswer, QueueAnswerParams, QueueItem, QueueKind, source_check_title,
};
use collide_core::provider::StaleCause;
use serde_json::{Value, json};

fn item() -> Value {
    json!({
        "id": "source-check:board-1:github",
        "kind": "source_check",
        "since_ms": 1_700_000_003_000u64,
        "title": "Sign in again to check github",
        "source": "github",
        "detail": "The token has expired. Run gh auth login.",
        "answers": ["retry", "dismiss"]
    })
}

#[test]
fn a_source_check_item_round_trips_with_its_source_and_detail() {
    let parsed: QueueItem = serde_json::from_value(item()).expect("the item reads");
    assert_eq!(parsed.kind, QueueKind::SourceCheck);
    assert_eq!(parsed.source.as_deref(), Some("github"));
    assert_eq!(
        parsed.detail.as_deref(),
        Some("The token has expired. Run gh auth login.")
    );
    assert_eq!(parsed.answers, [AnswerKind::Retry, AnswerKind::Dismiss]);
    assert_eq!(serde_json::to_value(&parsed).unwrap(), {
        let mut wire = item();
        wire["untrusted_input"] = json!(false);
        wire["show"] = json!([]);
        wire
    });
}

#[test]
fn an_item_of_another_kind_writes_no_source_and_no_detail() {
    let mut wire = item();
    wire["kind"] = json!("conflict");
    wire.as_object_mut().unwrap().remove("source");
    wire.as_object_mut().unwrap().remove("detail");
    let parsed: QueueItem = serde_json::from_value(wire).unwrap();
    assert_eq!(parsed.source, None);
    assert_eq!(parsed.detail, None);
    let written = serde_json::to_value(&parsed).unwrap();
    assert!(written.get("source").is_none());
    assert!(written.get("detail").is_none());
}

#[test]
fn each_cause_has_its_own_words_and_none_gives_the_plain_ones() {
    let words = |cause| source_check_title(cause, "github");
    assert_eq!(
        words(Some(StaleCause::Auth)),
        "Sign in again to check github"
    );
    assert_eq!(words(Some(StaleCause::Network)), "Could not reach github");
    assert_eq!(words(Some(StaleCause::RateLimit)), "github is rate limited");
    assert_eq!(
        words(Some(StaleCause::Missing)),
        "Locate the repository of github"
    );
    assert_eq!(
        words(Some(StaleCause::Other)),
        "github could not be checked"
    );
    assert_eq!(words(None), "github could not be checked");
}

#[test]
fn retry_and_dismiss_are_the_answers_the_wire_already_has() {
    for (answer, wire) in [
        (QueueAnswer::Retry {}, json!({ "type": "retry" })),
        (QueueAnswer::Dismiss {}, json!({ "type": "dismiss" })),
    ] {
        let params = QueueAnswerParams {
            item: "source-check:board-1:github".into(),
            answer,
        };
        let written = serde_json::to_value(&params).unwrap();
        assert_eq!(written["answer"], wire);
        let back: QueueAnswerParams = serde_json::from_value(written).unwrap();
        assert_eq!(back, params);
    }
}
