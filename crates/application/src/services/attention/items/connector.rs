// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! Items about an online (connector) material's source, derived from `s0`
//! only and never stored (AD-5): a revoked connector scope, an access loss the
//! registrant's refresh recorded, an unconfirmed registration, a newer version
//! found at the source and a reviewed Git version gone from its branch.
//!
//! Every state is the one S-05 draws for the same viewer: the predicates are
//! the `MaterialRefs` methods `online_wire` calls, so an item exists exactly
//! while S-05 shows its state. A viewer sees only materials the access
//! decision already lets them read; a material that is not theirs adds
//! nothing to their list. One material yields at most one item, the one whose
//! action the others wait for, and its key follows the transition that began
//! the state, never the latest observation.
//!
//! A text holds a fixed sentence and a version number: no title, location,
//! provider, marker, reason or identifier. The only identifier is the S-05
//! element id of a material the viewer already sees.

use std::collections::BTreeSet;

use ideapot_domain::notification::AttentionCategory;
use ideapot_domain::sharing::SharedItem;

use super::{link, tags, AttentionError, Draft, TopicRead};
use crate::services::access::AccessService;
use crate::services::workbench::{Fold, MaterialRefs, Transition};
use crate::{AccessReadPort, Uuid};

/// The registrant's and a recipient's own sentence for a state both are told.
fn by_role(registrant: bool, mine: &str, shared: &str) -> String {
    String::from(if registrant { mine } else { shared })
}

/// The connector items of one viewer. `share_dependent` is set when any item
/// holds because of a share (or words itself by one), so the caller can tell
/// a stale share fold from a current one.
pub(in crate::services::attention) struct ConnectorItems {
    pub(in crate::services::attention) items: Vec<Draft>,
    pub(in crate::services::attention) share_dependent: bool,
}

pub(in crate::services::attention) fn connector_items(
    read: &TopicRead<'_>,
    fold: &Fold,
) -> Result<ConnectorItems, AttentionError> {
    // The active material shares, folded once per read: which materials are
    // shared at all, and which the registrant shares with this viewer.
    let members = &read.s0.access.facts.members;
    let mut shared = BTreeSet::new();
    let mut received = BTreeSet::new();
    for state in AccessService::<dyn AccessReadPort>::sharing_states(read.s0) {
        let Some(share) = state.share.filter(|_| !state.stopped) else {
            continue;
        };
        let SharedItem::Material { material_id } = share.item else {
            continue;
        };
        shared.insert(material_id);
        if share.topic_id == read.topic_id
            && share.recipients.contains(&read.viewer)
            && members.contains(&share.sharer)
            && fold
                .materials
                .get(&material_id)
                .is_some_and(|material| material.registration.registered_by == share.sharer)
        {
            received.insert(material_id);
        }
    }
    let mut result = ConnectorItems {
        items: Vec::new(),
        share_dependent: false,
    };
    for (material_id, material) in &fold.materials {
        // A material whose deletion was requested draws no online row on S-05
        // (only its progress), so it has no item: nothing here asks for an
        // action that is refused.
        if material.registration.connector.is_none()
            || material.withdrawal.is_some()
            || material.text_blocked()
            || material.registration.topic_id != read.topic_id
        {
            continue;
        }
        // A connector registration is the registrant's own and is seen by
        // others only through a share its registrant made: its stored
        // audience, which a malformed record may set to anything, grants
        // nothing.
        let registrant = material.registration.registered_by == read.viewer;
        if !registrant && !received.contains(material_id) {
            continue;
        }
        // Plain malformed provenance cannot be told apart from anything, so
        // the read fails like S-05's. A contradictory scope stream is not
        // that: S-05 fails it closed as a revoked scope that names no
        // revocation, so the item is the revoked-scope one, keyed on the
        // current version's event.
        if material.malformed() {
            return Err(AttentionError::Storage);
        }
        let wording_shared = shared.contains(material_id);
        if let Some((item, share_dependent)) =
            material_item(read, *material_id, material, registrant, wording_shared)?
        {
            result.share_dependent |= share_dependent;
            result.items.push(item);
        }
    }
    Ok(result)
}

fn material_item(
    read: &TopicRead<'_>,
    material_id: Uuid,
    material: &MaterialRefs,
    registrant: bool,
    actively_shared: bool,
) -> Result<Option<(Draft, bool)>, AttentionError> {
    let version = material.version;
    // A recipient's item exists only by a share; the registrant's wording
    // depends on one only where it tells them to stop sharing first.
    let mut share_dependent = !registrant;
    let (kind, transition, texts) = if material.scope_revoked() {
        (
            tags::CONNECTOR_SCOPE_REVOKED,
            material.scope_revocation_transition(),
            [
                by_role(
                    registrant,
                    "The connector scope of a material you imported was revoked.",
                    "The connector scope of a material shared with you was revoked.",
                ),
                "Its recorded versions stay, but it cannot be imported again, refreshed, or cited as new evidence.".into(),
                by_role(
                    registrant,
                    "Ask a sharing administrator to allow the scope again if you still need this material.",
                    "Rely only on its recorded versions; it cannot be cited as new evidence.",
                ),
            ],
        )
    } else if let Some(loss) = material.registrant_access_loss() {
        (
            tags::CONNECTOR_ACCESS_LOST,
            Some(Transition {
                event_id: loss.event_id,
                at: loss.at,
            }),
            [
                by_role(
                    registrant,
                    "The source of a material you imported no longer gives access to it.",
                    "The source of a material shared with you no longer gives access to it.",
                ),
                by_role(
                    registrant,
                    &format!(
                        "Version {version} stays stored, but it is unavailable as evidence until access is restored."
                    ),
                    "The stored copy is unavailable as evidence until access is restored.",
                ),
                by_role(
                    registrant,
                    "Refresh from the source when access may be back. If the document was removed at its source, withdraw the material.",
                    "Do not rely on it as current evidence until access is restored.",
                ),
            ],
        )
    } else if !registrant {
        return Ok(None);
    } else if material.can_import_again(registrant) {
        (
            tags::CONNECTOR_UNCONFIRMED,
            material.current_version_transition(),
            [
                "A material you imported was recorded as unconfirmed because its source could not be fetched.".into(),
                "It cannot be cited as evidence or used as input until an import succeeds.".into(),
                "Use Import again on the material when the source may be reachable.".into(),
            ],
        )
    } else if let Some(pending) = material.newer_upstream(registrant) {
        let mut reason = format!(
            "A newer version of a material you imported was found at its source. The topic still uses version {version}."
        );
        if material.reviewed_unavailable(registrant) {
            reason.push_str(" The reviewed commit is no longer on the tracked branch.");
        }
        let shared = material.registration.audience == crate::MaterialAudience::Registrant
            && actively_shared;
        share_dependent |= shared;
        (
            tags::CONNECTOR_NEWER_VERSION,
            Some(Transition {
                event_id: pending.event_id,
                at: pending.at,
            }),
            [
                reason,
                format!(
                    "Nothing changes until you adopt it: your claims that cite this material still rely on version {version}."
                ),
                if shared {
                    "This material is shared. To adopt the newer version, stop sharing it first, then compare and adopt.".into()
                } else {
                    "Compare the newer version with the one in use, then adopt it if it should replace it.".into()
                },
            ],
        )
    } else if material.reviewed_unavailable(registrant) {
        (
            tags::CONNECTOR_REVIEWED_VERSION_UNAVAILABLE,
            material.reviewed_unavailable_since,
            [
                "The reviewed version of a material you imported is no longer on its tracked branch at the source.".into(),
                format!(
                    "The topic keeps using the stored copy of version {version}, but it can no longer be checked against the source."
                ),
                "Refresh from the source later, or keep relying on the stored copy.".into(),
            ],
        )
    } else {
        return Ok(None);
    };
    // Without the transition that began the state there is no fact to key the
    // item on or to date it by: fail rather than invent one.
    let transition = transition.ok_or(AttentionError::Storage)?;
    let mut item = read.draft(
        kind,
        AttentionCategory::ChangesAffectingMe,
        material_id,
        transition.event_id,
        transition.at,
        texts,
    );
    item.links = vec![link("Open the material", format!("material-{material_id}"))];
    Ok(Some((item, share_dependent)))
}
