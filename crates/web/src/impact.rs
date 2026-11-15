// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! The impact read: its server functions, the live changes that wake it and
//! the address of the impact screen. The screen itself is
//! [`crate::impact_review`], the topic frame's sixth screen.
use dioxus::prelude::*;
#[cfg(feature = "server")]
use ideapot_kernel::Uuid;
use ideapot_wire::impact::*;
use ideapot_wire::ChangeKind;

/// Only these change a cause, an affected record or the viewer's own check.
/// `ClientRelay` carries the statement corrections and supersessions,
/// `Artifact` the generated drafts a row's generated-draft parts derive from
/// and `Concept` the meaning corrections that are a row's cause.
pub(crate) const IMPACT_KINDS: &[ChangeKind] = &[
    ChangeKind::Topic,
    ChangeKind::Claim,
    ChangeKind::Agreement,
    ChangeKind::Understanding,
    ChangeKind::Execution,
    ChangeKind::ParticipationScope,
    ChangeKind::ClientRelay,
    ChangeKind::Artifact,
    ChangeKind::Concept,
];

/// The minimum of the next read and whether it came from a live change: a
/// confirmed command's cursor until a later live change replaces the
/// minimum it was confirmed under, so the read after a command reflects it.
pub(crate) fn read_minimum(
    live: Option<String>,
    committed: Option<(Option<String>, String)>,
) -> (Option<String>, bool) {
    match committed {
        Some((under, cursor)) if under == live => (Some(cursor), false),
        _ => {
            let from_live = live.is_some();
            (live, from_live)
        }
    }
}

/// The label of the impact links the official view (`crate::official`) and
/// the client statements (`crate::client_relay::statements`) still carry.
pub(crate) const REVIEW_IMPACT: &str = "Review the impact (S-09)";

/// The S-09 screen head of a topic; other screens link here.
pub(crate) fn impact_href(topic_id: impl std::fmt::Display) -> String {
    format!("/topics/{topic_id}/impact")
}

#[cfg(feature = "server")]
fn service() -> Result<ideapot_application::ImpactReviewService, ServerFnError> {
    let state = crate::app_state::app_state();
    Ok(ideapot_application::ImpactReviewService::new(
        state
            .workbench_read
            .clone()
            .ok_or_else(|| ServerFnError::new("unavailable"))?,
        state
            .topic_access
            .clone()
            .ok_or_else(|| ServerFnError::new("unavailable"))?,
        state
            .topic_content
            .clone()
            .ok_or_else(|| ServerFnError::new("unavailable"))?,
        state.clock_port.clone(),
    ))
}

/// A missing principal and an unparseable account id are the same "not found".
#[cfg(feature = "server")]
async fn viewer() -> Result<Uuid, ServerFnError> {
    let principal = crate::workbench::principal()
        .await
        .map_err(|_| ServerFnError::new("not found"))?;
    Uuid::parse_str(&principal.actor.id).map_err(|_| ServerFnError::new("not found"))
}

/// Unreflected read for server tests.
#[cfg(feature = "server")]
pub async fn read_impact_review(topic_id: String) -> Result<ImpactReviewWire, ServerFnError> {
    let viewer = viewer().await?;
    let topic = Uuid::parse_str(&topic_id).map_err(|_| ServerFnError::new("not found"))?;
    service()?
        .read_reflected(viewer, topic)
        .await
        .map(|(value, _)| value)
        .map_err(|error| ServerFnError::new(error.to_string()))
}

/// A non-member topic, an unknown one and an unparseable id are the same "not found".
#[server]
pub async fn read_impact_review_reflected(
    topic_id: String,
    minimum: Option<String>,
) -> Result<ideapot_wire::ReflectedReadWire<ImpactReviewWire>, ServerFnError> {
    let viewer = viewer().await?;
    let topic = Uuid::parse_str(&topic_id).map_err(|_| ServerFnError::new("not found"))?;
    let (value, position) = service()?
        .read_reflected(viewer, topic)
        .await
        .map_err(|error| ServerFnError::new(error.to_string()))?;
    crate::live_updates::reflected(value, position, minimum)
}

#[cfg(test)]
mod tests {
    use super::*;
    use ideapot_kernel::Uuid;

    fn topic() -> Uuid {
        Uuid::from_u128(7)
    }

    #[test]
    fn the_review_wakes_on_relay_and_artifact_changes() {
        assert!(IMPACT_KINDS.contains(&ChangeKind::ClientRelay));
        assert!(IMPACT_KINDS.contains(&ChangeKind::Artifact));
    }

    #[test]
    fn impact_links_go_to_the_screen_head() {
        assert_eq!(
            impact_href(topic()),
            "/topics/00000000-0000-0000-0000-000000000007/impact"
        );
        assert_eq!(REVIEW_IMPACT, "Review the impact (S-09)");
        let route = crate::Route::ImpactReview {
            topic_id: topic().to_string(),
        };
        assert_eq!(route.to_string(), impact_href(topic()));
    }

    #[test]
    fn participation_objections_wake_the_impact_review() {
        assert!(IMPACT_KINDS.contains(&ChangeKind::ParticipationScope));
    }

    #[test]
    fn concept_corrections_wake_the_impact_review() {
        assert!(IMPACT_KINDS.contains(&ChangeKind::Concept));
    }

    #[test]
    fn the_read_after_a_command_reflects_its_commit_until_a_later_live_change() {
        let live = Some("live-1".to_owned());
        assert_eq!(read_minimum(None, None), (None, false));
        assert_eq!(read_minimum(live.clone(), None), (live.clone(), true));
        // Confirmed under the current live minimum: the commit cursor.
        assert_eq!(
            read_minimum(live.clone(), Some((live.clone(), "commit".into()))),
            (Some("commit".into()), false)
        );
        assert_eq!(
            read_minimum(None, Some((None, "commit".into()))),
            (Some("commit".into()), false)
        );
        // A later live change replaces it.
        assert_eq!(
            read_minimum(Some("live-2".into()), Some((live, "commit".into()))),
            (Some("live-2".into()), true)
        );
    }
}
