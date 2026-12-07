//! Tests for how far a task's author is trusted (ts-0168): the association a provider reports, read as a level.

use collide_core::domain::{Provenance, TrustLevel, trust_of};
use collide_core::provider::TaskProvenance;

#[test]
fn only_owner_member_and_collaborator_are_trusted() {
    let table = [
        (Some("OWNER"), TrustLevel::Trusted),
        (Some("MEMBER"), TrustLevel::Trusted),
        (Some("COLLABORATOR"), TrustLevel::Trusted),
        (Some("CONTRIBUTOR"), TrustLevel::Untrusted),
        (Some("FIRST_TIME_CONTRIBUTOR"), TrustLevel::Untrusted),
        (Some("FIRST_TIMER"), TrustLevel::Untrusted),
        (Some("MANNEQUIN"), TrustLevel::Untrusted),
        (Some("NONE"), TrustLevel::Untrusted),
        (None, TrustLevel::Untrusted),
    ];
    for (association, expected) in table {
        assert_eq!(trust_of(association), expected, "{association:?}");
    }
}

#[test]
fn an_association_that_is_not_one_of_the_three_in_exactly_that_case_is_untrusted() {
    for word in ["owner", "Member", "", " OWNER", "OWNER ", "ADMIN"] {
        assert_eq!(trust_of(Some(word)), TrustLevel::Untrusted, "{word:?}");
    }
}

#[test]
fn a_reported_provenance_becomes_the_authors_name_and_a_level() {
    let reported = TaskProvenance {
        author: Some("ana".into()),
        association: Some("COLLABORATOR".into()),
    };
    assert_eq!(
        Provenance::from(&reported),
        Provenance {
            author: Some("ana".into()),
            trust: TrustLevel::Trusted
        }
    );
    assert_eq!(
        Provenance::from(&TaskProvenance::default()),
        Provenance {
            author: None,
            trust: TrustLevel::Untrusted
        }
    );
}
