// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! What each generated kind is called: the request text a member chooses, the
//! label every screen and message uses, and the words of its fixed template.
//! Nothing here reads a topic: the same kind always gives the same words.
use crate::GeneratedArtifactKind;

/// The request text of `kind` (`prd`, `ux`, `architecture`, `epic`, `story`).
pub(super) fn request_text(kind: GeneratedArtifactKind) -> &'static str {
    match kind {
        GeneratedArtifactKind::Prd => "prd",
        GeneratedArtifactKind::Ux => "ux",
        GeneratedArtifactKind::Architecture => "architecture",
        GeneratedArtifactKind::Epic => "epic",
        GeneratedArtifactKind::Story => "story",
    }
}

/// The request text, exactly as a request spells it, as a kind.
pub(super) fn parse(text: &str) -> Option<GeneratedArtifactKind> {
    crate::GENERATED_ARTIFACT_KINDS
        .into_iter()
        .find(|kind| request_text(*kind) == text)
}

/// The label of `kind` on every screen and in every message.
pub(super) fn label(kind: GeneratedArtifactKind) -> &'static str {
    match kind {
        GeneratedArtifactKind::Prd => "PRD",
        GeneratedArtifactKind::Ux => "UX",
        GeneratedArtifactKind::Architecture => "Architecture",
        GeneratedArtifactKind::Epic => "Epic",
        GeneratedArtifactKind::Story => "Story",
    }
}

/// The label with its indefinite article, in lower case (`a PRD`, `an Epic`).
pub(super) fn with_article(kind: GeneratedArtifactKind) -> &'static str {
    match kind {
        GeneratedArtifactKind::Prd => "a PRD",
        GeneratedArtifactKind::Ux => "a UX",
        GeneratedArtifactKind::Architecture => "an Architecture",
        GeneratedArtifactKind::Epic => "an Epic",
        GeneratedArtifactKind::Story => "a Story",
    }
}

/// The label with its indefinite article opening a sentence.
pub(super) fn with_article_capitalized(kind: GeneratedArtifactKind) -> &'static str {
    match kind {
        GeneratedArtifactKind::Prd => "A PRD",
        GeneratedArtifactKind::Ux => "A UX",
        GeneratedArtifactKind::Architecture => "An Architecture",
        GeneratedArtifactKind::Epic => "An Epic",
        GeneratedArtifactKind::Story => "A Story",
    }
}

/// The items of the `Unconfirmed` part: what the kind's purpose asks for and
/// no input of the topic proves. Every item is written as `Unconfirmed`.
pub(super) fn unconfirmed_items(kind: GeneratedArtifactKind) -> [&'static str; 3] {
    match kind {
        GeneratedArtifactKind::Prd => ["Product requirements", "Scope", "Success measures"],
        GeneratedArtifactKind::Ux => [
            "Users and context of use",
            "Journeys and interactions",
            "Accessibility",
        ],
        GeneratedArtifactKind::Architecture => [
            "System boundaries and components",
            "Interfaces and data flows",
            "Quality attributes and constraints",
        ],
        GeneratedArtifactKind::Epic => [
            "Goals and scope",
            "Outcomes and success criteria",
            "Dependencies",
        ],
        GeneratedArtifactKind::Story => [
            "Users and needs",
            "Behavior and scope",
            "Acceptance criteria",
        ],
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ideapot_wire::artifact::ARTIFACT_KINDS;

    #[test]
    fn the_request_texts_and_labels_are_the_wire_choices_in_order() {
        let ours: Vec<(&str, &str)> = crate::GENERATED_ARTIFACT_KINDS
            .into_iter()
            .map(|kind| (request_text(kind), label(kind)))
            .collect();
        assert_eq!(ours, ARTIFACT_KINDS.to_vec());
        for kind in crate::GENERATED_ARTIFACT_KINDS {
            assert_eq!(parse(request_text(kind)), Some(kind));
            assert!(with_article(kind).ends_with(label(kind)));
            assert!(with_article_capitalized(kind)
                .to_lowercase()
                .ends_with(&with_article(kind).to_lowercase()));
        }
        assert_eq!(parse("PRD"), None, "the request text is exact");
        assert_eq!(parse(" prd"), None);
        assert_eq!(parse(""), None);
    }

    #[test]
    fn each_kind_has_its_own_three_distinct_purpose_items() {
        let mut seen = std::collections::BTreeSet::new();
        for kind in crate::GENERATED_ARTIFACT_KINDS {
            for item in unconfirmed_items(kind) {
                assert!(seen.insert(item), "{item} belongs to one kind only");
            }
        }
        assert_eq!(seen.len(), 15);
    }
}
