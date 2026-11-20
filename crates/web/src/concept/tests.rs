use super::*;
use ideapot_kernel::Uuid;

fn topic() -> Uuid {
    Uuid::from_u128(7)
}

#[test]
fn the_route_and_the_wake_kinds_are_exact() {
    // The address other screens link to is the frame's concepts screen.
    assert_eq!(
        concepts_href(topic()),
        crate::Route::Concepts {
            topic_id: topic().to_string()
        }
        .to_string()
    );
    assert_eq!(
        concepts_href(topic()),
        "/topics/00000000-0000-0000-0000-000000000007/concepts"
    );
    assert_eq!(
        meaning_href(topic(), 2),
        "/topics/00000000-0000-0000-0000-000000000007/concepts#meaning-2"
    );
    // Exactly the kinds that can change the screen, no more: the concepts and
    // their sources, and a link target's current version (claim review,
    // decision wording, officialization and reconsideration).
    assert_eq!(
        WAKE_KINDS,
        &[
            ChangeKind::Topic,
            ChangeKind::Concept,
            ChangeKind::Material,
            ChangeKind::Share,
            ChangeKind::ClientRelay,
            ChangeKind::Claim,
            ChangeKind::Agreement
        ]
    );
}

#[test]
fn the_names_the_server_sentences_are_tied_to_are_the_fields_english_labels() {
    // The table's names are the server's tokens; the controls show the
    // catalog's labels, whose English is the same words.
    let en = crate::i18n::Text::english();
    for (name, label) in [
        (
            crate::machine_text::CONCEPT_TERM,
            crate::i18n::Msg::TermLabel,
        ),
        (
            crate::machine_text::CONCEPT_MEANING,
            crate::i18n::Msg::MeaningLabel,
        ),
        (
            crate::machine_text::CONCEPT_REASON,
            crate::i18n::Msg::CorrectionReasonLabel,
        ),
        (
            crate::machine_text::CONCEPT_SOURCES,
            crate::i18n::Msg::SourcesLabel,
        ),
        (
            crate::machine_text::CONCEPT_FROM,
            crate::i18n::Msg::FromMeaningLabel,
        ),
        (
            crate::machine_text::CONCEPT_RELATION_TYPE,
            crate::i18n::Msg::RelationTypeLabel,
        ),
        (
            crate::machine_text::CONCEPT_TO,
            crate::i18n::Msg::ToMeaningLabel,
        ),
        (
            crate::machine_text::CONCEPT_CONDITION,
            crate::i18n::Msg::ConditionOptionalLabel,
        ),
        (
            crate::machine_text::CONCEPT_LINKED_TARGET,
            crate::i18n::Msg::LinkedTargetLabel,
        ),
    ] {
        assert_eq!(name, en.get(label));
    }
    // The one exception: the S-02 forms' `Change reason` is already a name of
    // the table, so a relation's or link's change reason has its own.
    assert_eq!(
        en.get(crate::i18n::Msg::ChangeReasonLabel),
        crate::machine_text::CHANGE_REASON
    );
    assert_ne!(
        crate::machine_text::CONCEPT_CHANGE_REASON,
        crate::machine_text::CHANGE_REASON
    );
    // And the limits the client rules mirror are the wire's.
    assert_eq!(
        (
            CONCEPT_TERM_MAX_CHARS,
            CONCEPT_MEANING_MAX_CHARS,
            CONCEPT_REASON_MAX_CHARS,
            CONCEPT_MAX_SOURCES
        ),
        (120, 4000, 1000, 10)
    );
    assert_eq!(CONCEPT_CONDITION_MAX_CHARS, 4000);
}

fn end(concept: u64, meaning: u64, version: u64) -> MeaningEndWire {
    MeaningEndWire {
        concept,
        meaning,
        version,
    }
}

#[test]
fn option_values_carry_the_exact_choice_and_nothing_else_parses() {
    assert_eq!(end_key(&end(1, 2, 3)), "1-2-3");
    assert_eq!(end_of("1-2-3"), Some(end(1, 2, 3)));
    for bad in ["", "1-2", "1-2-3-4", "a-2-3", "1--3"] {
        assert_eq!(end_of(bad), None, "{bad}");
    }
    let claim = LinkTargetChoiceWire {
        kind: LinkTargetKindWire::Claim,
        handle: 2,
        version: 3,
    };
    assert_eq!(
        target_key(claim.kind, claim.handle, claim.version),
        "claim-2-3"
    );
    assert_eq!(target_of("claim-2-3"), Some(claim));
    for kind in crate::relation_list::KINDS {
        assert_eq!(
            target_of(&target_key(kind, 0, 1)).map(|target| target.kind),
            Some(kind)
        );
    }
    for bad in ["", "claim-2", "claim-2-3-4", "bogus-1-1", "claim-x-1"] {
        assert_eq!(target_of(bad), None, "{bad}");
    }
    for relation_type in crate::relation_list::TYPES {
        assert_eq!(type_of(type_key(relation_type)), Some(relation_type));
    }
    assert_eq!(type_of("Depends on"), None);
    assert_eq!(
        crate::relation_list::TYPES.map(type_key),
        ["depends_on", "disputes", "related_to"]
    );
}
