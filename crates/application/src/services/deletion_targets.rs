// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! What a deletion request makes removable: the read model 8.5 deletes from
//! and 8.8 judges completion against.
//!
//! Starting at the request event (its cause id and the material version it
//! named), [`RemovalTargets::trace`] lists every version of the original by
//! the kind of copy it is (the directly entered text, the file's blob, the
//! text extracted from it, an image's interpretation, an offline record and
//! its participation context) and every AI output that carries the original's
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
use ideapot_kernel::blob::BlobRef;

use super::ai_impact::AiImpact;
use super::workbench::Fold;
use crate::{
    AccessReadPort, AccessService, AiSessionReadPort, AiSessionView, ContentRef, InputChannel,
    PortError, Uuid, WorkbenchSnapshot,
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

/// Everything one request makes removable, read from one snapshot.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RemovalTargets {
    cause_event_id: Uuid,
    material_id: Uuid,
    requested_version: u64,
    targets: Vec<RemovalTarget>,
    untraced: Vec<ContentRef>,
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
            let outputs = outputs_of(&view);
            for (output_id, content) in &outputs {
                if impact.untraced().contains(output_id) {
                    untraced.push(content.last().cloned().unwrap_or(ContentRef {
                        content_id: *output_id,
                        version: 1,
                    }));
                }
                let Some(roots) = impact.withheld().get(output_id) else {
                    continue;
                };
                if !roots.contains(&material_id) {
                    continue;
                }
                let mut readers = BTreeSet::from([view.state.owner_id]);
                readers.extend(shared_with(snapshot, &shares, &view, *output_id));
                targets.push(RemovalTarget {
                    kind: RemovalKind::AiOutput,
                    material_id,
                    material_version: request.material_version,
                    content: content.clone(),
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
            untraced,
        }))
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
