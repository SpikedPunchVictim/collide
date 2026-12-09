//! The Queue item of a status that no one mapped (ts-0299-uk; 0.10, "A status no one mapped"): which statuses of a
//! corpus are unmapped, the item's words, and the field only it sets.

use collide_core::corpus::{Corpus, UnmappedStatus};
use collide_core::item::{Category, KindDecl, StatusDecl};
use collide_core::owner::{
    AnswerKind, QueueItem, QueueKind, status_check_detail, status_check_title,
};
use collide_core::provider::InitializeResult;
use collide_core::testing::default_initialize;
use serde_json::{Value, json};

fn status(name: &str, category: Category, unmapped: bool) -> StatusDecl {
    StatusDecl {
        name: name.into(),
        category,
        unmapped,
    }
}

fn init_with(statuses: Vec<StatusDecl>) -> InitializeResult {
    let mut init = default_initialize();
    init.statuses = statuses;
    init.kinds = Vec::new();
    init
}

fn unmapped(source: &str, status: &str) -> UnmappedStatus {
    UnmappedStatus {
        source: source.into(),
        status: status.into(),
    }
}

#[test]
fn a_source_with_two_unmapped_statuses_gives_both_in_the_order_it_declared_them() {
    let mut corpus = Corpus::default();
    corpus.declare_source(
        "github",
        &init_with(vec![
            status("Todo", Category::Ready, false),
            status("Review", Category::Backlog, true),
            status("Done", Category::Done, false),
            status("Parked", Category::Backlog, true),
        ]),
    );

    assert_eq!(
        corpus.unmapped_statuses(),
        [unmapped("github", "Review"), unmapped("github", "Parked")]
    );
}

#[test]
fn a_source_with_no_unmapped_status_gives_none() {
    let mut corpus = Corpus::default();
    corpus.declare_source(
        "github",
        &init_with(vec![
            status("Todo", Category::Ready, false),
            status("Done", Category::Done, false),
        ]),
    );

    assert_eq!(corpus.unmapped_statuses(), []);
}

#[test]
fn a_status_that_is_in_backlog_by_the_mapping_and_not_unmapped_gives_none() {
    let mut corpus = Corpus::default();
    corpus.declare_source(
        "github",
        &init_with(vec![status("Icebox", Category::Backlog, false)]),
    );

    assert_eq!(corpus.unmapped_statuses(), []);
}

#[test]
fn a_declaration_without_the_status_takes_its_item_away() {
    let mut corpus = Corpus::default();
    corpus.declare_source(
        "github",
        &init_with(vec![
            status("Review", Category::Backlog, true),
            status("Parked", Category::Backlog, true),
        ]),
    );
    // The mapping now lists `Review`: the next start declares it in a category.
    corpus.declare_source(
        "github",
        &init_with(vec![
            status("Review", Category::Review, false),
            status("Parked", Category::Backlog, true),
        ]),
    );

    assert_eq!(corpus.unmapped_statuses(), [unmapped("github", "Parked")]);
}

#[test]
fn each_source_gives_its_own_in_source_name_order() {
    let mut corpus = Corpus::default();
    for name in ["zeta", "alpha"] {
        corpus.declare_source(
            name,
            &init_with(vec![status("Review", Category::Backlog, true)]),
        );
    }

    assert_eq!(
        corpus.unmapped_statuses(),
        [unmapped("alpha", "Review"), unmapped("zeta", "Review")]
    );
}

#[test]
fn an_unmapped_status_of_a_kind_counts_once_beside_the_same_name_on_the_source() {
    let mut init = init_with(vec![status("Review", Category::Backlog, true)]);
    init.kinds = vec![KindDecl {
        name: "issue".into(),
        statuses: vec![
            status("Review", Category::Backlog, true),
            status("Waiting", Category::Backlog, true),
            status("Todo", Category::Ready, false),
        ],
        transitions: Vec::new(),
        ops: Vec::new(),
        roles: Vec::new(),
    }];
    let mut corpus = Corpus::default();
    corpus.declare_source("github", &init);

    assert_eq!(
        corpus.unmapped_statuses(),
        [unmapped("github", "Review"), unmapped("github", "Waiting")]
    );
}

#[test]
fn the_title_says_the_status_is_not_mapped_and_names_the_source_and_no_task() {
    assert_eq!(
        status_check_title("github", "Review"),
        "Review is not mapped in github"
    );
}

#[test]
fn the_detail_is_the_fix_naming_the_key_and_the_file() {
    assert_eq!(
        status_check_detail("Review"),
        "Map `Review` in `status_mapping.github` of `board.yaml`."
    );
}

fn item() -> Value {
    json!({
        "id": "status-check:board-1:github:Review",
        "kind": "status_check",
        "since_ms": 1_700_000_003_000u64,
        "title": "Review is not mapped in github",
        "source": "github",
        "status": "Review",
        "detail": "Map `Review` in `status_mapping.github` of `board.yaml`.",
        "answers": ["dismiss"]
    })
}

#[test]
fn a_status_check_item_round_trips_with_its_source_status_and_detail() {
    let parsed: QueueItem = serde_json::from_value(item()).expect("the item reads");
    assert_eq!(parsed.kind, QueueKind::StatusCheck);
    assert_eq!(parsed.source.as_deref(), Some("github"));
    assert_eq!(parsed.status.as_deref(), Some("Review"));
    assert_eq!(parsed.answers, [AnswerKind::Dismiss]);
    assert_eq!(serde_json::to_value(&parsed).unwrap(), {
        let mut wire = item();
        wire["untrusted_input"] = json!(false);
        wire["show"] = json!([]);
        wire
    });
}

#[test]
fn an_item_of_another_kind_writes_no_status() {
    let mut wire = item();
    wire["kind"] = json!("source_check");
    wire.as_object_mut().unwrap().remove("status");
    let parsed: QueueItem = serde_json::from_value(wire).unwrap();
    assert_eq!(parsed.status, None);
    assert!(
        serde_json::to_value(&parsed)
            .unwrap()
            .get("status")
            .is_none()
    );
}
