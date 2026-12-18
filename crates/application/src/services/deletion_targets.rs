// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! What a deletion request makes removable: the read model 8.5 deletes from
//! and 8.8 judges completion against.
//!
//! Starting at the request event (its cause id and the material version it
//! named), [`RemovalTargets::trace`] lists every version of the original by
//! the kind of copy it is (the directly entered text, the file's blob, the
//! text extracted from it, an image's interpretation, an offline record and
//! its participation context, a web, Git or Slack version's normalized text
//! with its source marks, and every observation of the remote source, adopted
//! or not) and every AI output that carries the original's
//! text, from the sessions of every owner. The outputs are the ones
//! [`AiImpact`] withholds, taken from the same judgment, so the list and the
//! blocking cannot differ.
//!
//! The list is derived on each read from the ledger and the sessions; nothing
//! here is stored. A listed target is *to be removed*, never *removed*: this
//! module has no notion of a confirmed removal, because confirming one is the
//! job of the stores that delete (8.5) and of the completion judgment (8.8).
//! The kinds are a closed enum: a store that is added later must add its kind
//! here or the matches below stop compiling.
//!
//! An output without recorded provenance has unknown dependencies. It is not
//! listed as a copy and not claimed to be free of one: it makes the trace
//! [`TraceStatus::Incomplete`].

use std::collections::BTreeSet;

use ideapot_domain::sharing::SharedItem;
use ideapot_kernel::blob::{BlobKey, BlobRef};

use super::ai_impact::AiImpact;
use super::connector_lineage::ConnectorLineage;
use super::workbench::{connector_marks, Fold};
use crate::{
    AccessReadPort, AccessService, AiSessionReadPort, AiSessionView, ContentEraserPort, ContentRef,
    InputChannel, PortError, Uuid, WorkbenchSnapshot,
};

/// The kind of copy a removal target is. Closed on purpose.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum RemovalKind {
    /// The text of a directly entered material version.
    OriginalText,
    /// The stored bytes of a file's original.
    OriginalBlob,
    /// The text extracted from a PDF, DOCX or Markdown file.
    ExtractedText,
    /// The contributor's interpretation of an image.
    ImageInterpretation,
    /// An offline record and its participation context.
    OfflineContribution,
    /// The normalized text of a web, Git or Slack version, with where it came
    /// from (marker, Git reference, conversation range) and, for the first
    /// version, the title and location it was registered under.
    OnlineNormalizedText,
    /// The text of an observation of the remote source, adopted or not, with
    /// its marker. The remote original is not a target: the request never
    /// touches it.
    ObservedUpstreamText,
    /// An AI answer or summary made from the original's text.
    AiOutput,
}

/// One copy to remove for one request.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RemovalTarget {
    pub kind: RemovalKind,
    pub material_id: Uuid,
    /// The material version this copy belongs to. For an AI output, the
    /// version the request named.
    pub material_version: u64,
    /// The stored text of the copy.
    pub content: Vec<ContentRef>,
    /// The stored bytes of the copy, for a file's original.
    pub blob: Option<BlobRef>,
    /// Who holds the copy: the registrant, or the owner of the session.
    pub owner: Uuid,
    /// The request event that makes the copy removable.
    pub cause_event_id: Uuid,
    /// The members who may see the copy: those who can read the material, or
    /// the output's owner and the members it is currently shared with.
    readers: BTreeSet<Uuid>,
}

/// The recorded facts of a topic that cite a connector material the request
/// names, as ids only. They are members' own writing (claims, objections,
/// disputes, concepts, relations, links, decision wordings): the request
/// neither blocks nor removes them, and this list never carries their text.
/// It is judged by the same lineage as every other connector derivation.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Derivatives {
    pub claims: BTreeSet<Uuid>,
    pub objections: BTreeSet<Uuid>,
    /// Each dispute as its two claim ids.
    pub disputes: BTreeSet<(Uuid, Uuid)>,
    pub concepts: BTreeSet<u64>,
    pub relations: BTreeSet<u64>,
    pub links: BTreeSet<Uuid>,
    pub wordings: BTreeSet<u64>,
}

/// What a viewer who cannot read the material is shown.
static NO_DERIVATIVES: Derivatives = Derivatives {
    claims: BTreeSet::new(),
    objections: BTreeSet::new(),
    disputes: BTreeSet::new(),
    concepts: BTreeSet::new(),
    relations: BTreeSet::new(),
    links: BTreeSet::new(),
    wordings: BTreeSet::new(),
};

impl Derivatives {
    pub fn is_empty(&self) -> bool {
        self.claims.is_empty()
            && self.objections.is_empty()
            && self.disputes.is_empty()
            && self.concepts.is_empty()
            && self.relations.is_empty()
            && self.links.is_empty()
            && self.wordings.is_empty()
    }
}

/// Whether every output of every session could be tied to a request or not.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TraceStatus {
    Complete,
    /// Outputs with no recorded provenance exist: whether each one rests on
    /// the original is unknown, so the trace cannot be called complete.
    Incomplete {
        untraced: usize,
    },
}

/// A blob key reserved for a revision of the requested material that no
/// ledger event commits: its bytes may sit in the blob store, or still be on
/// their way there. Ids and a time judgment only.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ReservedUpload {
    pub key: BlobKey,
    /// The reservation has expired, so no upload that started under it can
    /// still be writing: only then can the key's absence be final.
    pub write_ended: bool,
}

/// Everything one request makes removable, read from one snapshot.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RemovalTargets {
    cause_event_id: Uuid,
    material_id: Uuid,
    /// Who registered the material: the only person who can revise it, so the
    /// only one whose upload can ever become one of its revisions.
    registrant: Uuid,
    /// The topic of the material: an upload reserved under another topic is
    /// never an upload of this material.
    topic_id: Uuid,
    requested_version: u64,
    targets: Vec<RemovalTarget>,
    /// Uploads reserved for the material and never committed. Not part of
    /// [`RemovalTargets::trace`]: read from the content store on demand with
    /// [`RemovalTargets::with_reserved_uploads`].
    uploads: Vec<ReservedUpload>,
    untraced: Vec<ContentRef>,
    /// Records that cite the material; empty for any channel but a connector.
    derivatives: Derivatives,
    /// The members who can read the material: the only ones the derivatives
    /// are shown to.
    material_readers: BTreeSet<Uuid>,
}

impl RemovalTargets {
    /// The targets of the request whose event is `cause_event_id`, or `None`
    /// when the snapshot holds no such request. `sessions` is read for every
    /// owner: the trace is the system's, not any member's.
    pub async fn trace(
        snapshot: &WorkbenchSnapshot,
        sessions: &dyn AiSessionReadPort,
        cause_event_id: Uuid,
    ) -> Result<Option<Self>, PortError> {
        let fold = Fold::from_snapshot(snapshot);
        let Some((material_id, refs, request)) = fold.materials.iter().find_map(|(id, refs)| {
            refs.deletion
                .as_ref()
                .filter(|request| request.event_id == cause_event_id)
                .map(|request| (*id, refs, request))
        }) else {
            return Ok(None);
        };
        let shares = AccessService::<dyn AccessReadPort>::sharing_states(snapshot);
        let facts = &snapshot.access.facts;
        let material_readers: BTreeSet<Uuid> = facts
            .members
            .iter()
            .copied()
            .filter(|member| {
                ideapot_domain::access::material_visible(
                    *member,
                    facts,
                    &refs.registration,
                    &shares,
                )
            })
            .collect();
        let owner = refs.registration.registered_by;
        let target =
            |kind, version: u64, content: Vec<ContentRef>, blob: Option<BlobRef>| RemovalTarget {
                kind,
                material_id,
                material_version: version,
                content,
                blob,
                owner,
                cause_event_id,
                readers: material_readers.clone(),
            };
        let mut targets = Vec::new();
        for version in &refs.history {
            let mut registration_content = Vec::new();
            if version.version == 1 {
                // Registered once with the first version: its title, where it
                // came from and which version of it was read.
                registration_content.push(refs.registration.title.clone());
                registration_content.extend(refs.registration.original_location.clone());
                registration_content.extend(refs.registration.source_revision.clone());
            }
            if let Some(attachment) = &version.attachment {
                targets.push(target(
                    RemovalKind::OriginalBlob,
                    version.version,
                    registration_content,
                    Some(attachment.blob),
                ));
                let kind = match attachment.channel {
                    InputChannel::Image => RemovalKind::ImageInterpretation,
                    InputChannel::Pdf | InputChannel::Docx => RemovalKind::ExtractedText,
                };
                targets.push(target(
                    kind,
                    version.version,
                    vec![version.body.clone()],
                    None,
                ));
            } else if let Some(offline) = &version.offline {
                registration_content.push(version.body.clone());
                registration_content.push(offline.participation_context.clone());
                targets.push(target(
                    RemovalKind::OfflineContribution,
                    version.version,
                    registration_content,
                    None,
                ));
            } else if let Some(connector) = &version.connector {
                registration_content.push(version.body.clone());
                registration_content.extend(connector_marks(connector).cloned());
                targets.push(target(
                    RemovalKind::OnlineNormalizedText,
                    version.version,
                    registration_content,
                    None,
                ));
            } else {
                registration_content.push(version.body.clone());
                targets.push(target(
                    RemovalKind::OriginalText,
                    version.version,
                    registration_content,
                    None,
                ));
            }
        }
        // Every observation of the remote source keeps a stored body, adopted
        // or not, and only the registrant is ever shown one.
        let registrant_only: BTreeSet<Uuid> = material_readers
            .iter()
            .copied()
            .filter(|member| *member == owner)
            .collect();
        for observation in &refs.observations {
            let mut content = vec![observation.body.clone()];
            content.extend(connector_marks(&observation.connector).cloned());
            targets.push(RemovalTarget {
                kind: RemovalKind::ObservedUpstreamText,
                material_id,
                material_version: observation.compared_version,
                content,
                blob: None,
                owner,
                cause_event_id,
                readers: registrant_only.clone(),
            });
        }
        let derivatives = if refs.registration.connector.is_some() {
            ConnectorLineage::of_materials(snapshot, &fold, BTreeSet::from([material_id]))
                .into_derivatives()
        } else {
            Derivatives::default()
        };

        let mut untraced = Vec::new();
        for (session_id, session_owner) in sessions
            .session_facts_for_topic(snapshot.access.facts.topic_id)
            .await?
        {
            // A session that cannot be read has unknown dependencies: the
            // trace is not complete.
            let Some(view) = sessions.session_content(session_id).await? else {
                untraced.push(ContentRef {
                    content_id: session_id,
                    version: 1,
                });
                continue;
            };
            let impact = AiImpact::evaluate(session_owner, snapshot, &view);
            for (output_id, content) in outputs_of(&view) {
                if impact.untraced().contains(&output_id) {
                    untraced.push(content.last().cloned().unwrap_or(ContentRef {
                        content_id: output_id,
                        version: 1,
                    }));
                }
                let Some(roots) = impact.withheld().get(&output_id) else {
                    continue;
                };
                if !roots.contains(&material_id) {
                    continue;
                }
                let mut readers = BTreeSet::from([view.state.owner_id]);
                readers.extend(shared_with(snapshot, &shares, &view, output_id));
                targets.push(RemovalTarget {
                    kind: RemovalKind::AiOutput,
                    material_id,
                    material_version: request.material_version,
                    content,
                    blob: None,
                    owner: view.state.owner_id,
                    cause_event_id,
                    readers,
                });
            }
        }
        Ok(Some(Self {
            cause_event_id,
            material_id,
            requested_version: request.material_version,
            targets,
            uploads: Vec::new(),
            registrant: owner,
            topic_id: snapshot.access.facts.topic_id,
            untraced,
            derivatives,
            material_readers,
        }))
    }

    /// Adds the uploads reserved for this material that no ledger event
    /// committed (reserved, reclaiming or reclaimed): the key of each is
    /// removable too, whatever its reservation says. Only the registrant's
    /// uploads under the material's own topic count: another person's upload
    /// that names this material, or the registrant's under another topic, can
    /// never be committed as its revision (the commit judges the principal and
    /// the topic), so it neither lists nor holds up the request. A reservation counts as
    /// `write_ended` once `now_micros` has reached its expiry. A read failure
    /// is an error, never "no uploads".
    pub async fn with_reserved_uploads(
        mut self,
        content: &dyn ContentEraserPort,
        now_micros: i64,
    ) -> Result<Self, PortError> {
        self.uploads = content
            .reserved_uploads(self.material_id)
            .await?
            .into_iter()
            .filter(|reservation| {
                reservation.principal_id == self.registrant && reservation.topic_id == self.topic_id
            })
            .map(|reservation| ReservedUpload {
                key: reservation.key,
                write_ended: reservation.expires_at_micros <= now_micros,
            })
            .collect();
        Ok(self)
    }

    /// The uploads added by [`RemovalTargets::with_reserved_uploads`].
    pub fn uploads(&self) -> &[ReservedUpload] {
        &self.uploads
    }

    /// Whether any stored bytes could belong to this request: a file
    /// original of the ledger or an upload reserved for the material.
    pub fn holds_blobs(&self) -> bool {
        !self.uploads.is_empty() || self.targets.iter().any(|target| target.blob.is_some())
    }

    /// The request event the targets are removable because of.
    pub fn cause_event_id(&self) -> Uuid {
        self.cause_event_id
    }

    pub fn material_id(&self) -> Uuid {
        self.material_id
    }

    /// The material version the request named.
    pub fn requested_version(&self) -> u64 {
        self.requested_version
    }

    /// Every target, whoever may see it: for the system that removes them.
    pub fn targets(&self) -> &[RemovalTarget] {
        &self.targets
    }

    /// Complete only when every output of every session was tied to the
    /// request or to nothing by a recorded input.
    pub fn trace_status(&self) -> TraceStatus {
        if self.untraced.is_empty() {
            TraceStatus::Complete
        } else {
            TraceStatus::Incomplete {
                untraced: self.untraced.len(),
            }
        }
    }

    /// The outputs whose dependencies were never recorded.
    pub fn untraced(&self) -> &[ContentRef] {
        &self.untraced
    }

    /// The records that cite a connector material, by id only, for a viewer
    /// who can read the material; empty for anyone else.
    pub fn derivatives_visible_to(&self, viewer: Uuid) -> &Derivatives {
        if self.material_readers.contains(&viewer) {
            &self.derivatives
        } else {
            &NO_DERIVATIVES
        }
    }

    /// The targets `viewer` may see: copies of an original they can read, and
    /// AI outputs that are their own or currently shared with them. Another
    /// member's private output is not among them.
    pub fn visible_to(&self, viewer: Uuid) -> Vec<&RemovalTarget> {
        self.targets
            .iter()
            .filter(|target| target.readers.contains(&viewer))
            .collect()
    }
}

/// The AI outputs of one session with the stored text of each: the answer, or
/// for an automatic question the question and its reason.
fn outputs_of(view: &AiSessionView) -> Vec<(Uuid, Vec<ContentRef>)> {
    let answers = view
        .turns
        .iter()
        .chain(&view.breadth_depth_checks)
        .chain(&view.wording_clarifications)
        .chain(&view.claim_drafts)
        .chain(&view.automatic_step_outputs)
        .map(|turn| (turn.answer_ref.content_id, vec![turn.answer_ref.clone()]));
    let automatic = view.automatic_question_outputs.iter().map(|turn| {
        (
            turn.answer_ref.content_id,
            vec![turn.question_ref.clone(), turn.answer_ref.clone()],
        )
    });
    let summaries = view
        .summaries
        .iter()
        .map(|summary| (summary.output.content_id, vec![summary.output.clone()]));
    answers.chain(automatic).chain(summaries).collect()
}

/// The members one output is currently shared with.
fn shared_with(
    snapshot: &WorkbenchSnapshot,
    shares: &[ideapot_domain::sharing::ShareState],
    view: &AiSessionView,
    output_id: Uuid,
) -> BTreeSet<Uuid> {
    let mut recipients = BTreeSet::new();
    for state in shares {
        let Some(share) = state.share.as_ref().filter(|_| !state.stopped) else {
            continue;
        };
        let shares_output = match &share.item {
            SharedItem::Turn {
                session_id, answer, ..
            } => *session_id == view.state.session_id && answer.content_id == output_id,
            SharedItem::Summary {
                session_id, output, ..
            } => *session_id == view.state.session_id && output.content_id == output_id,
            SharedItem::Material { .. } | SharedItem::Insight { .. } => false,
        };
        if !shares_output {
            continue;
        }
        recipients.extend(share.recipients.iter().copied().filter(|recipient| {
            AccessService::<dyn AccessReadPort>::shared_item_visible(*recipient, snapshot, state)
        }));
    }
    recipients
}
