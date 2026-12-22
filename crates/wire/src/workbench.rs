// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! Authorized topic workbench values. No denied evidence identifiers cross this boundary.
use crate::client_relay::ClientStatementKindWire;
use ideapot_kernel::blob::BlobRef;
use ideapot_kernel::Uuid;
use serde::de::Error as _;
use serde::{Deserialize, Deserializer, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WorkbenchCommandWire {
    pub command_id: Uuid,
    pub topic_id: Uuid,
    pub action: WorkbenchActionWire,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum WorkbenchActionWire {
    RevisePurpose {
        purpose_version: u64,
        purpose: String,
        reason: String,
    },
    /// Replaces requirements, constraints, desired outputs and the product
    /// owner together; `profile_version` is the version the author read (0
    /// before the first revision). The owner is named by handle and may differ
    /// from the current one only when the current owner asks.
    ReviseProfile {
        profile_version: u64,
        requirements: String,
        constraints: String,
        desired_outputs: String,
        product_owner: String,
        reason: String,
    },
    ProposeInvariant {
        statement: String,
        source: String,
        applicability: String,
    },
    ReviseInvariant {
        invariant_id: Uuid,
        version: u64,
        statement: String,
        source: String,
        applicability: String,
        reason: String,
    },
    RegisterMaterial {
        filename: String,
        title: String,
        body: String,
        audience: String,
        original_location: Option<String>,
        source_revision: Option<String>,
        authored_at_micros: Option<i64>,
        /// Uploaded binary original; absent for Markdown materials.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        attachment: Option<MaterialAttachmentWire>,
        /// How the contributor reads an image original; required for, and
        /// only for, an image. Never verified.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        interpretation: Option<String>,
        /// Where in the image the interpretation applies, as free text (e.g.
        /// "top-right sign"); required for, and only for, an image.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        position: Option<String>,
        /// An offline record (meeting or paper record) instead of a file;
        /// then `filename` and `body` are empty and no attachment is sent.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        offline: Option<OfflineRecordWire>,
    },
    /// A new version of a material. For a direct offline record or a recorder
    /// explanation (a missing record is never revised) `body` is the corrected
    /// direct quote (empty for an explanation), `interpretation` the corrected
    /// recorder interpretation, `filename` and `attachment` the optional
    /// original of any channel (a scan, a photo), and `position` stays absent;
    /// the participation context is the registration's.
    ReviseMaterial {
        material_id: Uuid,
        version: u64,
        filename: String,
        body: String,
        reason: String,
        /// Uploaded original of the new version; required for, and only for,
        /// a non-Markdown material, in the material's own channel. A corrected
        /// offline record may carry one in any channel, or none.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        attachment: Option<MaterialAttachmentWire>,
        /// The new image's interpretation; required for, and only for, an
        /// image. For an offline record: the recorder's interpretation.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        interpretation: Option<String>,
        /// The new interpretation's position in the image; required for, and
        /// only for, an image.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        position: Option<String>,
    },
    WithdrawMaterial {
        material_id: Uuid,
        reason: String,
    },
    /// Asks to delete the original of one material (text, a file, an offline
    /// record or a web, Git or Slack import). The remote original of an
    /// import is never touched.
    /// Who asks, the version and that nothing is deleted yet are decided by
    /// the server; the request carries no text, actor, role or outcome.
    RequestMaterialDeletion {
        material_id: Uuid,
    },
    ReportMaterialAccessLost {
        material_id: Uuid,
        reason: String,
    },
    RecordClaim {
        body: String,
        form: String,
        state: String,
        evidence: Vec<MaterialCitationWire>,
        condition: Option<String>,
        scope: Option<String>,
        review_result: Option<String>,
        /// The client statements this claim interprets, by S-11 number in
        /// ascending order; omitted when it interprets none.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        interprets: Vec<ClientStatementCitationWire>,
    },
    /// The owner's explicit human adoption of one private AI claim draft. The
    /// payload is what the human reviewed and may have edited; form and state
    /// are the human's own choices, never inferred from the draft.
    AdoptClaimDraft {
        session_id: Uuid,
        proposal_id: Uuid,
        claim: ClaimDraftReviewWire,
    },
    ReviewClaim {
        claim_id: Uuid,
        version: u64,
        condition: Option<String>,
        state: String,
        evidence: Vec<MaterialCitationWire>,
        result: String,
        /// Omitted keeps the current citations; present replaces them, an
        /// empty list clearing them.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        interprets: Option<Vec<ClientStatementCitationWire>>,
    },
    RaiseObjection {
        claim_id: Uuid,
        version: u64,
        cited_evidence: Option<MaterialCitationWire>,
        reason: String,
    },
    MaintainObjection {
        objection_id: Uuid,
        version: u64,
        known_reason: Option<String>,
    },
    ResolveObjection {
        objection_id: Uuid,
        version: u64,
        claim_version: u64,
        status: String,
        known_reason: Option<String>,
        state: String,
        evidence: Vec<MaterialCitationWire>,
        condition: Option<String>,
        result: String,
    },
    RelateClaim {
        claim_id: Uuid,
        related_claim_id: Uuid,
        kind: String,
    },
}
/// The human record input of an adopted claim draft; the same fields as
/// [`WorkbenchActionWire::RecordClaim`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ClaimDraftReviewWire {
    pub body: String,
    pub form: String,
    pub state: String,
    pub evidence: Vec<MaterialCitationWire>,
    pub condition: Option<String>,
    pub scope: Option<String>,
    pub review_result: Option<String>,
    /// The client statements this claim interprets; omitted when none.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub interprets: Vec<ClientStatementCitationWire>,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MaterialCitationWire {
    pub material_id: Uuid,
    pub version: u64,
}
/// One client statement a claim cites: its S-11 statement number and the
/// statement wording version, never the statement's entity id.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct ClientStatementCitationWire {
    pub statement: u64,
    pub version: u64,
}
/// One client statement a claim may cite, the same for every current member:
/// its number, current wording version, kind, the question an answer answers
/// (`null` for an opinion), the recorder's handle and the day it was said
/// in the current wording, and the statement that superseded it. The
/// client's words stay on S-11.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ClientStatementCandidateWire {
    pub statement: u64,
    pub version: u64,
    pub kind: ClientStatementKindWire,
    pub question: Option<u64>,
    pub recorder: String,
    /// UTC midnight of the day the client said it.
    pub source_time_micros: i64,
    /// The statement recording what the client said later instead; omitted
    /// while this one is current.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub superseded_by: Option<u64>,
}
/// A binary original uploaded before registration; only its reference crosses.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MaterialAttachmentWire {
    pub blob: BlobRef,
    pub media_type: String,
}
/// An offline record's structured input; the server builds the version body
/// from `[quote]`, `[interpretation]` and `[missing record]` blocks.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OfflineRecordWire {
    /// `Record` (a direct quote, optional interpretation), `Explanation`
    /// (the recorder's interpretation, no quote) or `Missing` (no record,
    /// only its reason).
    pub kind: String,
    /// Who was there in which role, as free text; required for every kind.
    pub participation_context: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub quote: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub interpretation: Option<String>,
    /// Why no record exists; required for, and only for, `Missing`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WorkbenchResultWire {
    pub target_id: Uuid,
    #[serde(default)]
    pub cursor: String,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TopicWorkbenchWire {
    #[serde(deserialize_with = "current_workbench_version")]
    pub schema_version: u32,
    pub topic_id: Uuid,
    pub title: String,
    pub purpose: String,
    pub purpose_version: u64,
    pub purpose_change: Option<ChangeReasonWire>,
    /// Requirements, constraints, desired outputs and the product owner.
    #[serde(default)]
    pub profile: TopicProfileWire,
    pub topic_version: u64,
    pub read_at_micros: i64,
    pub related_members: Vec<RelatedMemberWire>,
    pub invariants: Vec<InvariantWire>,
    pub materials: Vec<MaterialWire>,
    pub claims: Vec<ClaimWire>,
    pub relations: Vec<ClaimRelationWire>,
    pub summary: Vec<SummarySectionWire>,
    #[serde(default)]
    pub inaccessible_evidence_count: u32,
    /// Every client statement of this topic in ascending number, the choices
    /// a claim may cite; omitted when the topic has none.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub client_statements: Vec<ClientStatementCandidateWire>,
    /// Materials whose original text is no longer usable while its deletion
    /// is unconfirmed, for the readers who may ask about them: identifiers
    /// only, so a reader without that right gets no row and no count.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub pending_deletions: Vec<PendingDeletionWire>,
}
/// Why S-02 marks a claim as needing review. The same single definition feeds
/// the S-02 claim record and the attention list.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ClaimReviewNeedWire {
    CitedEvidenceChanged,
    EvidenceUnavailable,
    PrivateMaterialRevised,
    /// A client statement the claim interprets was corrected after it was
    /// cited, or superseded without the claim citing the latest statement.
    CitedClientStatementChanged,
    /// A concept meaning the claim is linked to was corrected after the link
    /// was recorded, and the claim was not reviewed since.
    LinkedMeaningCorrected,
}
impl TopicWorkbenchWire {
    /// A cited material moved past the cited version, except where the move is
    /// already reported as a revision of the viewer's own Only-me material.
    pub fn claim_cited_evidence_changed(&self, claim: &ClaimWire) -> bool {
        claim.evidence.iter().any(|citation| {
            self.materials.iter().any(|material| {
                material.material_id == citation.material_id
                    && material.version != citation.version
            }) && !claim.private_material_revisions.iter().any(|revision| {
                matches!(revision.cause.target, ChangeTargetWire::Material { id } if id == citation.material_id)
            })
        })
    }
    /// Some cited evidence was withdrawn or became unavailable.
    pub fn claim_evidence_unavailable(&self, claim: &ClaimWire) -> bool {
        claim.evidence_unavailable_count > 0
    }
    /// The viewer's own Only-me material cited by this claim was revised.
    pub fn claim_private_material_revised(&self, claim: &ClaimWire) -> bool {
        !claim.private_material_revisions.is_empty()
    }
    /// The last statement of the supersession chain starting at `statement`:
    /// `statement` itself while it is current or unknown. Follows at most as
    /// many links as there are candidates, so a malformed cycle ends.
    pub fn client_statement_head(&self, statement: u64) -> u64 {
        let mut head = statement;
        for _ in 0..self.client_statements.len() {
            match self
                .client_statements
                .iter()
                .find(|candidate| candidate.statement == head)
                .and_then(|candidate| candidate.superseded_by)
            {
                Some(next) => head = next,
                None => break,
            }
        }
        head
    }
    /// A client statement the claim interprets was corrected after it was
    /// cited (the cited wording version is no longer current), or was
    /// superseded and the claim does not also cite the last statement of
    /// its chain.
    pub fn claim_cited_client_statement_changed(&self, claim: &ClaimWire) -> bool {
        claim.interprets.iter().any(|citation| {
            self.client_statements
                .iter()
                .find(|candidate| candidate.statement == citation.statement)
                .is_some_and(|candidate| {
                    candidate.version != citation.version
                        || (candidate.superseded_by.is_some() && {
                            let head = self.client_statement_head(citation.statement);
                            !claim.interprets.iter().any(|cited| cited.statement == head)
                        })
                })
        })
    }
    /// A concept meaning the claim is linked to was corrected since the link
    /// and the claim was not reviewed after that.
    pub fn claim_linked_meaning_corrected(&self, claim: &ClaimWire) -> bool {
        !claim.meaning_corrections.is_empty()
    }
    /// The first applicable reason, in the order private revision, cited
    /// evidence change, unavailable evidence, cited client statement change,
    /// linked meaning correction; `None` when the claim is current.
    pub fn claim_review_need(&self, claim: &ClaimWire) -> Option<ClaimReviewNeedWire> {
        if self.claim_private_material_revised(claim) {
            Some(ClaimReviewNeedWire::PrivateMaterialRevised)
        } else if self.claim_cited_evidence_changed(claim) {
            Some(ClaimReviewNeedWire::CitedEvidenceChanged)
        } else if self.claim_evidence_unavailable(claim) {
            Some(ClaimReviewNeedWire::EvidenceUnavailable)
        } else if self.claim_cited_client_statement_changed(claim) {
            Some(ClaimReviewNeedWire::CitedClientStatementChanged)
        } else if self.claim_linked_meaning_corrected(claim) {
            Some(ClaimReviewNeedWire::LinkedMeaningCorrected)
        } else {
            None
        }
    }
}
/// The DOM anchor of a related member's participation reason, derived only
/// from the already-visible handle (no account id). `taken` holds the anchors
/// already used earlier in the visible list; a collision gets a numeric suffix.
pub fn related_member_anchor(handle: &str, taken: &[String]) -> String {
    let slug: String = handle
        .chars()
        .map(|c| {
            if c.is_alphanumeric() || c == '_' {
                c
            } else {
                '-'
            }
        })
        .collect();
    let base = format!("related-member-{slug}");
    let mut anchor = base.clone();
    let mut n = 2;
    while taken.contains(&anchor) {
        anchor = format!("{base}-{n}");
        n += 1;
    }
    anchor
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RelatedMemberWire {
    pub handle: String,
    pub reason: String,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct InvariantWire {
    pub invariant_id: Uuid,
    pub version: u64,
    pub statement: String,
    pub source: String,
    pub applicability: String,
    pub status: String,
    pub latest_change: Option<ChangeReasonWire>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub history: Vec<InvariantHistoryWire>,
}
/// The current profile; before any revision the texts are empty, the version
/// is 0 and the product owner is the topic's opening owner.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct TopicProfileWire {
    pub version: u64,
    pub requirements: String,
    pub constraints: String,
    pub desired_outputs: String,
    pub product_owner: String,
    pub change: Option<ChangeReasonWire>,
    /// Every revision, oldest first; empty before the first one.
    #[serde(default)]
    pub history: Vec<ProfileHistoryWire>,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProfileHistoryWire {
    pub version: u64,
    pub requirements: String,
    pub constraints: String,
    pub desired_outputs: String,
    pub product_owner: String,
    pub reason: String,
    pub changed_by: String,
    pub changed_at_micros: i64,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChangeReasonWire {
    pub reason: String,
    pub changed_by: String,
    pub changed_at_micros: i64,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct InvariantHistoryWire {
    pub version: u64,
    pub statement: String,
    pub source: String,
    pub applicability: String,
    pub reason: Option<String>,
    pub changed_by: String,
    pub changed_at_micros: i64,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MaterialWire {
    pub material_id: Uuid,
    pub title: String,
    pub contributor: String,
    pub registered_at_micros: i64,
    pub version: u64,
    pub audience: String,
    #[serde(default)]
    pub can_share: bool,
    pub can_revise: bool,
    pub versions: Vec<MaterialVersionWire>,
    pub original_location: String,
    pub source_revision: String,
    pub authored_at_micros: Option<i64>,
    /// `Markdown`, `PDF`, `DOCX`, `Image`, `Offline record`, `Online material`
    /// or `Git document`.
    #[serde(default = "markdown_channel")]
    pub channel: String,
    /// Lowercase SHA-256 hex of the current version's original.
    #[serde(default)]
    pub digest: Option<String>,
    #[serde(default)]
    pub size_bytes: Option<u64>,
    /// Current version: `Extracted`, or `Extraction unconfirmed` (never
    /// AI context or claim evidence). Absent for Markdown.
    #[serde(default)]
    pub extraction: Option<String>,
    /// Why the current version's extraction stayed unconfirmed.
    #[serde(default)]
    pub extraction_reason: Option<String>,
    #[serde(default)]
    pub has_original: bool,
    /// The current version is never claim evidence, AI context or shared
    /// derivative input: an unconfirmed extraction (every image), a recorder
    /// explanation or a missing record.
    #[serde(default)]
    pub unconfirmed: bool,
    /// Present only for an offline record.
    #[serde(default)]
    pub offline: Option<OfflineMaterialWire>,
    #[serde(default)]
    pub excluded: bool,
    #[serde(default)]
    pub can_withdraw: bool,
    #[serde(default)]
    pub can_report_access_lost: bool,
    /// The reader may ask to delete this material's original text: the
    /// registrant of the material, or a topic administrator who can read it.
    /// Decided by the server; never an input.
    #[serde(default)]
    pub can_request_deletion: bool,
    #[serde(default)]
    pub withdrawal: Option<ChangeReasonWire>,
    #[serde(default)]
    pub access_losses: Vec<ChangeReasonWire>,
    /// Present only for an online material (and only the registrant reads
    /// one); omitted otherwise so every other material's keys are unchanged.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub online: Option<crate::connector::OnlineMaterialWire>,
}
/// How S-05 shows an offline record; the recorder is `MaterialWire::contributor`
/// and the known time `MaterialWire::authored_at_micros`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OfflineMaterialWire {
    /// `Direct record`, `Recorder explanation` or `Missing record`.
    pub kind: String,
    pub participation_context: String,
    /// `Recorder explanation — not verified` or `Missing record — not
    /// evidence`; absent for a citable direct record.
    #[serde(default)]
    pub status: Option<String>,
}
fn markdown_channel() -> String {
    "Markdown".into()
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MaterialVersionWire {
    pub version: u64,
    pub recorded_by: String,
    pub recorded_at_micros: i64,
    pub reason: Option<String>,
    /// This version's extraction state, as on [`MaterialWire::extraction`].
    #[serde(default)]
    pub extraction: Option<String>,
    #[serde(default)]
    pub extraction_reason: Option<String>,
    /// This version has its own binary original to open.
    #[serde(default)]
    pub has_original: bool,
    /// Why this online version could not be fetched, when it is an
    /// unconfirmed one; absent for every other version, so the key set of a
    /// version is unchanged.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub online_issue: Option<String>,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MaterialDetailWire {
    pub material: MaterialWire,
    pub body: String,
    /// The text of the newer version found at the source, for the registrant's
    /// own read only; omitted for every other reader.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub newer_body: Option<String>,
}
/// A material whose original text is being confirmed for deletion. It is a
/// different type from [`MaterialWire`] so that no title, body, preview or
/// digest can be carried or blanked: what is not there cannot leak.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PendingDeletionWire {
    pub material_id: Uuid,
}
/// One material read: the usable detail, or only that its deletion is
/// unconfirmed.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum MaterialReadWire {
    Available(Box<MaterialDetailWire>),
    Pending { material_id: Uuid },
}
/// Where a requested deletion stands, derived by the server on every read
/// and never stored. `Confirmed` is the only stage that says the deletion is
/// done.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum DeletionStageWire {
    /// The removal of the stored text or files is not confirmed by reading:
    /// it is under way or it failed.
    Removing,
    /// The removal is confirmed; something else is still open.
    Remaining,
    /// Nothing is open.
    Confirmed,
}
/// Why a requested deletion is not confirmed. A closed list: never a copy's
/// label, a count, a time or a storage message.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum DeletionReasonWire {
    TextsNotRemoved,
    BlobsNotRemoved,
    TraceIncomplete,
    RecordNotDurable,
    CopyRetained,
    InventoryUnattested,
}
/// The requester's view of one requested deletion: ids, closed codes and
/// flags only. No title, text, digest, copy label, export or delivery number.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DeletionProgressWire {
    pub material_id: Uuid,
    pub stage: DeletionStageWire,
    /// Without repeats, in the declaration order of [`DeletionReasonWire`].
    pub reasons: Vec<DeletionReasonWire>,
    /// A file made from this material was already exported. It is not taken
    /// back and does not hold the deletion open.
    pub outside_copy: bool,
    /// The material was imported from a remote source; only IdeaPot's copy
    /// is deleted.
    pub remote_original: bool,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ClaimWire {
    pub claim_id: Uuid,
    pub version: u64,
    pub body: String,
    pub form: String,
    pub state: String,
    pub contributor: String,
    pub evidence: Vec<MaterialCitationWire>,
    pub inaccessible_evidence_count: u32,
    pub condition: Option<String>,
    pub scope: Option<String>,
    pub review_history: Vec<ClaimReviewWire>,
    #[serde(default)]
    pub evidence_unavailable_count: u32,
    /// Derived from current citations and revision source events, only for
    /// the registrant's Only-me materials. Empty is omitted for other viewers.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub private_material_revisions: Vec<PrivateMaterialRevisionWire>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub objections: Vec<ObjectionWire>,
    /// The client statements this claim currently interprets, by S-11
    /// number in ascending order; omitted when it interprets none.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub interprets: Vec<ClientStatementCitationWire>,
    /// The concept meanings whose earlier version this claim is linked to
    /// and that were corrected since, with no review of the claim after the
    /// correction, in `(concept, meaning)` order; omitted when none. The
    /// same for every current member: links are shared topic content.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub meaning_corrections: Vec<ClaimMeaningCorrectionWire>,
    /// The claim was adopted from an AI draft. Only this marker is public:
    /// never the session, proposal or content reference. Omitted when false.
    #[serde(default, skip_serializing_if = "is_false")]
    pub ai_proposed: bool,
}
fn is_false(value: &bool) -> bool {
    !*value
}
/// One concept meaning a claim is linked to at an earlier version than the
/// meaning has now, public numbers only.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct ClaimMeaningCorrectionWire {
    pub concept: u64,
    pub meaning: u64,
    /// The meaning version the claim's link recorded.
    pub linked_version: u64,
    /// The meaning's current version.
    pub current_version: u64,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ObjectionWire {
    pub objection_id: Uuid,
    pub version: u64,
    pub status: String,
    pub raised_by: String,
    pub raised_at_micros: i64,
    pub cited_evidence: Option<MaterialCitationWire>,
    pub inaccessible_evidence_count: u32,
    pub reason: String,
    pub positions: Vec<ObjectionPositionWire>,
    pub resolutions: Vec<ObjectionResolutionWire>,
    pub correction: Option<ObjectionCorrectionWire>,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ObjectionPositionWire {
    pub member: String,
    pub known_reason: Option<String>,
    pub recorded_at_micros: i64,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ObjectionResolutionWire {
    pub status: String,
    pub resolved_by: String,
    pub known_reason: Option<String>,
    pub recorded_at_micros: i64,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ObjectionCorrectionWire {
    pub previous_state: String,
    pub state: String,
    pub result: String,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PrivateMaterialRevisionWire {
    pub previous_version: u64,
    pub current_version: u64,
    pub cause: ChangeCauseWire,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ClaimReviewWire {
    pub previous_state: Option<String>,
    pub state: String,
    pub reviewer: String,
    pub recorded_at_micros: i64,
    pub result: Option<String>,
    pub condition: Option<String>,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ClaimRelationWire {
    pub claim_id: Uuid,
    pub related_claim_id: Uuid,
    pub kind: String,
    pub status: String,
}
/// The wire schema version of [`TopicWorkbenchWire`]. Version 2 identifies a
/// summary section by [`SummarySectionCode`] instead of an English heading.
pub const WORKBENCH_SCHEMA_VERSION: u32 = 2;

/// A workbench read of another version does not decode, so a client and a
/// server of different versions meet a read failure instead of a summary
/// that was shaped by the other side (an empty summary has no section to
/// reject).
fn current_workbench_version<'de, D: Deserializer<'de>>(deserializer: D) -> Result<u32, D::Error> {
    let version = u32::deserialize(deserializer)?;
    if version == WORKBENCH_SCHEMA_VERSION {
        Ok(version)
    } else {
        Err(D::Error::custom(format!(
            "workbench schema version {version}, expected {WORKBENCH_SCHEMA_VERSION}"
        )))
    }
}
/// The six fixed sections of the topic summary. The reader picks the title in
/// its own language; the server sends only the code.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SummarySectionCode {
    Purpose,
    Judgments,
    Evidence,
    Conditions,
    Disagreements,
    NextActions,
}
impl SummarySectionCode {
    /// Every section in summary order.
    pub const ALL: [SummarySectionCode; 6] = [
        SummarySectionCode::Purpose,
        SummarySectionCode::Judgments,
        SummarySectionCode::Evidence,
        SummarySectionCode::Conditions,
        SummarySectionCode::Disagreements,
        SummarySectionCode::NextActions,
    ];
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SummarySectionWire {
    pub section: SummarySectionCode,
    pub items: Vec<SummaryItemWire>,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SummaryItemWire {
    pub text: String,
    pub claim_ids: Vec<Uuid>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChangeCauseWire {
    pub kind: String,
    pub target: ChangeTargetWire,
    pub event_id: Uuid,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum ChangeTargetWire {
    Material {
        id: Uuid,
    },
    Claim {
        id: Uuid,
    },
    Invariant {
        id: Uuid,
    },
    Decision {
        id: Uuid,
    },
    ScopeObjection {
        id: Uuid,
    },
    ClientStatement {
        id: Uuid,
    },
    ClientReview {
        id: Uuid,
    },
    /// The corrected concept meaning, by its public concept and meaning
    /// numbers.
    ConceptMeaning {
        concept: u64,
        meaning: u64,
    },
}

#[cfg(test)]
mod tests {
    use super::*;

    fn material(id: u128, version: u64) -> MaterialWire {
        MaterialWire {
            material_id: Uuid::from_u128(id),
            title: "Material".into(),
            contributor: "member".into(),
            registered_at_micros: 0,
            version,
            audience: "Topic members".into(),
            can_share: false,
            can_revise: false,
            versions: Vec::new(),
            original_location: String::new(),
            source_revision: String::new(),
            authored_at_micros: None,
            channel: "Markdown".into(),
            digest: None,
            size_bytes: None,
            extraction: None,
            extraction_reason: None,
            has_original: false,
            unconfirmed: false,
            offline: None,
            excluded: false,
            can_withdraw: false,
            can_report_access_lost: false,
            can_request_deletion: false,
            withdrawal: None,
            access_losses: Vec::new(),
            online: None,
        }
    }

    fn claim(citations: &[(u128, u64)]) -> ClaimWire {
        ClaimWire {
            claim_id: Uuid::from_u128(100),
            version: 1,
            body: "Claim".into(),
            form: "Statement".into(),
            state: "Supported".into(),
            contributor: "member".into(),
            evidence: citations
                .iter()
                .map(|&(id, version)| MaterialCitationWire {
                    material_id: Uuid::from_u128(id),
                    version,
                })
                .collect(),
            inaccessible_evidence_count: 0,
            condition: None,
            scope: None,
            review_history: Vec::new(),
            evidence_unavailable_count: 0,
            private_material_revisions: Vec::new(),
            objections: Vec::new(),
            interprets: Vec::new(),
            meaning_corrections: Vec::new(),
            ai_proposed: false,
        }
    }

    fn workbench(materials: Vec<MaterialWire>) -> TopicWorkbenchWire {
        TopicWorkbenchWire {
            schema_version: WORKBENCH_SCHEMA_VERSION,
            topic_id: Uuid::from_u128(1),
            title: "Topic".into(),
            purpose: "Purpose".into(),
            purpose_version: 1,
            purpose_change: None,
            profile: TopicProfileWire::default(),
            topic_version: 1,
            read_at_micros: 0,
            related_members: Vec::new(),
            invariants: Vec::new(),
            materials,
            claims: Vec::new(),
            relations: Vec::new(),
            summary: Vec::new(),
            inaccessible_evidence_count: 0,
            client_statements: Vec::new(),
            pending_deletions: Vec::new(),
        }
    }

    fn private_revision(material_id: u128) -> PrivateMaterialRevisionWire {
        PrivateMaterialRevisionWire {
            previous_version: 1,
            current_version: 2,
            cause: ChangeCauseWire {
                kind: "MaterialRevised".into(),
                target: ChangeTargetWire::Material {
                    id: Uuid::from_u128(material_id),
                },
                event_id: Uuid::from_u128(900),
            },
        }
    }

    #[test]
    fn a_linked_meaning_correction_is_the_last_ranked_review_need() {
        let data = workbench(vec![material(10, 1)]);
        let mut claim = claim(&[(10, 1)]);
        assert_eq!(data.claim_review_need(&claim), None);
        claim.meaning_corrections = vec![ClaimMeaningCorrectionWire {
            concept: 1,
            meaning: 2,
            linked_version: 1,
            current_version: 2,
        }];
        assert!(data.claim_linked_meaning_corrected(&claim));
        assert_eq!(
            data.claim_review_need(&claim),
            Some(ClaimReviewNeedWire::LinkedMeaningCorrected)
        );
        // Every earlier reason outranks it.
        let moved = workbench(vec![material(10, 2)]);
        assert_eq!(
            moved.claim_review_need(&claim),
            Some(ClaimReviewNeedWire::CitedEvidenceChanged)
        );
        claim.evidence_unavailable_count = 1;
        let current = workbench(vec![material(10, 1)]);
        assert_eq!(
            current.claim_review_need(&claim),
            Some(ClaimReviewNeedWire::EvidenceUnavailable)
        );
    }

    #[test]
    fn current_citations_need_no_review() {
        let data = workbench(vec![material(10, 1)]);
        let claim = claim(&[(10, 1)]);
        assert!(!data.claim_cited_evidence_changed(&claim));
        assert!(!data.claim_evidence_unavailable(&claim));
        assert!(!data.claim_private_material_revised(&claim));
        assert_eq!(data.claim_review_need(&claim), None);
    }

    #[test]
    fn moved_citation_is_cited_evidence_changed() {
        let data = workbench(vec![material(10, 2), material(11, 1)]);
        let claim = claim(&[(11, 1), (10, 1)]);
        assert!(data.claim_cited_evidence_changed(&claim));
        assert_eq!(
            data.claim_review_need(&claim),
            Some(ClaimReviewNeedWire::CitedEvidenceChanged)
        );
        // A citation of a material the viewer cannot see is not a change.
        let hidden = workbench(vec![material(11, 1)]);
        assert!(!hidden.claim_cited_evidence_changed(&claim));
    }

    #[test]
    fn unavailable_evidence_is_its_own_need() {
        let data = workbench(vec![material(10, 1)]);
        let mut claim = claim(&[(10, 1)]);
        claim.evidence_unavailable_count = 2;
        assert!(data.claim_evidence_unavailable(&claim));
        assert!(!data.claim_cited_evidence_changed(&claim));
        assert_eq!(
            data.claim_review_need(&claim),
            Some(ClaimReviewNeedWire::EvidenceUnavailable)
        );
    }

    #[test]
    fn private_revision_excludes_that_material_from_cited_change_and_wins() {
        let data = workbench(vec![material(10, 2)]);
        let mut claim = claim(&[(10, 1)]);
        claim.private_material_revisions = vec![private_revision(10)];
        assert!(data.claim_private_material_revised(&claim));
        assert!(!data.claim_cited_evidence_changed(&claim));
        assert_eq!(
            data.claim_review_need(&claim),
            Some(ClaimReviewNeedWire::PrivateMaterialRevised)
        );
    }

    #[test]
    fn need_priority_is_private_then_cited_then_unavailable() {
        let data = workbench(vec![material(10, 2), material(11, 3)]);
        let mut claim = claim(&[(10, 1), (11, 1)]);
        claim.evidence_unavailable_count = 1;
        assert_eq!(
            data.claim_review_need(&claim),
            Some(ClaimReviewNeedWire::CitedEvidenceChanged)
        );
        claim.private_material_revisions = vec![private_revision(10)];
        // Material 11 still moved without a private revision.
        assert!(data.claim_cited_evidence_changed(&claim));
        assert_eq!(
            data.claim_review_need(&claim),
            Some(ClaimReviewNeedWire::PrivateMaterialRevised)
        );
    }

    fn statement(
        statement: u64,
        version: u64,
        superseded_by: Option<u64>,
    ) -> ClientStatementCandidateWire {
        ClientStatementCandidateWire {
            statement,
            version,
            kind: ClientStatementKindWire::Answer,
            question: Some(1),
            recorder: "consultant".into(),
            source_time_micros: 0,
            superseded_by,
        }
    }

    fn citing(cited: &[(u64, u64)]) -> ClaimWire {
        let mut claim = claim(&[]);
        claim.interprets = cited
            .iter()
            .map(|&(statement, version)| ClientStatementCitationWire { statement, version })
            .collect();
        claim
    }

    fn relay_workbench(statements: Vec<ClientStatementCandidateWire>) -> TopicWorkbenchWire {
        let mut data = workbench(Vec::new());
        data.client_statements = statements;
        data
    }

    #[test]
    fn a_current_citation_needs_no_review_and_a_corrected_one_does() {
        let data = relay_workbench(vec![statement(1, 2, None), statement(2, 1, None)]);
        assert!(!data.claim_cited_client_statement_changed(&citing(&[(1, 2), (2, 1)])));
        assert_eq!(data.claim_review_need(&citing(&[(1, 2), (2, 1)])), None);
        // Cited at wording v1, corrected since to v2.
        let stale = citing(&[(1, 1), (2, 1)]);
        assert!(data.claim_cited_client_statement_changed(&stale));
        assert_eq!(
            data.claim_review_need(&stale),
            Some(ClaimReviewNeedWire::CitedClientStatementChanged)
        );
        // A claim citing nothing, or a statement unknown to the read, is current.
        assert!(!data.claim_cited_client_statement_changed(&citing(&[])));
        assert!(!data.claim_cited_client_statement_changed(&citing(&[(9, 1)])));
    }

    #[test]
    fn a_superseded_citation_needs_review_unless_the_claim_also_cites_the_chain_end() {
        // 1 → 3 → 5.
        let data = relay_workbench(vec![
            statement(1, 1, Some(3)),
            statement(3, 1, Some(5)),
            statement(5, 1, None),
        ]);
        assert_eq!(data.client_statement_head(1), 5);
        assert_eq!(data.client_statement_head(3), 5);
        assert_eq!(data.client_statement_head(5), 5);
        assert_eq!(data.client_statement_head(9), 9);
        assert!(data.claim_cited_client_statement_changed(&citing(&[(1, 1)])));
        // Citing the middle of the chain with the start is not enough.
        assert!(data.claim_cited_client_statement_changed(&citing(&[(1, 1), (3, 1)])));
        // The earlier and the latest statement together: the claim
        // interprets the change itself.
        assert!(!data.claim_cited_client_statement_changed(&citing(&[(1, 1), (5, 1)])));
        assert!(!data.claim_cited_client_statement_changed(&citing(&[(5, 1)])));
    }

    #[test]
    fn a_cyclic_chain_ends_after_as_many_links_as_candidates() {
        let data = relay_workbench(vec![statement(1, 1, Some(2)), statement(2, 1, Some(1))]);
        assert_eq!(data.client_statement_head(1), 1);
        assert_eq!(data.client_statement_head(2), 2);
        // The head is cited itself, yet a cycle never hangs.
        assert!(!data.claim_cited_client_statement_changed(&citing(&[(1, 1)])));
    }

    #[test]
    fn a_cited_client_statement_change_comes_after_every_earlier_reason() {
        let mut data = relay_workbench(vec![statement(1, 2, None)]);
        data.materials = vec![material(10, 2)];
        let mut claim = citing(&[(1, 1)]);
        claim.evidence_unavailable_count = 1;
        assert_eq!(
            data.claim_review_need(&claim),
            Some(ClaimReviewNeedWire::EvidenceUnavailable)
        );
        claim.evidence = vec![MaterialCitationWire {
            material_id: Uuid::from_u128(10),
            version: 1,
        }];
        assert_eq!(
            data.claim_review_need(&claim),
            Some(ClaimReviewNeedWire::CitedEvidenceChanged)
        );
        claim.private_material_revisions = vec![private_revision(10)];
        assert_eq!(
            data.claim_review_need(&claim),
            Some(ClaimReviewNeedWire::PrivateMaterialRevised)
        );
        claim.private_material_revisions.clear();
        claim.evidence.clear();
        claim.evidence_unavailable_count = 0;
        assert_eq!(
            data.claim_review_need(&claim),
            Some(ClaimReviewNeedWire::CitedClientStatementChanged)
        );
    }

    #[test]
    fn a_current_candidate_keeps_its_earlier_keys() {
        let json = serde_json::to_string(&statement(1, 1, None)).expect("json");
        assert!(!json.contains("superseded_by"), "{json}");
        let json = serde_json::to_string(&statement(1, 1, Some(3))).expect("json");
        assert!(json.contains("\"superseded_by\":3"), "{json}");
    }

    fn full_summary() -> Vec<SummarySectionWire> {
        SummarySectionCode::ALL
            .into_iter()
            .enumerate()
            .map(|(index, section)| SummarySectionWire {
                section,
                items: vec![SummaryItemWire {
                    text: format!("item {index}"),
                    claim_ids: vec![Uuid::from_u128(index as u128 + 100)],
                }],
            })
            .collect()
    }

    #[test]
    fn a_workbench_with_all_six_summary_sections_round_trips() {
        let mut data = workbench(Vec::new());
        data.summary = full_summary();
        let text = serde_json::to_string(&data).expect("json");
        let back: TopicWorkbenchWire = serde_json::from_str(&text).expect("decode");
        assert_eq!(back, data);
        assert_eq!(back.schema_version, WORKBENCH_SCHEMA_VERSION);
        assert_eq!(WORKBENCH_SCHEMA_VERSION, 2);
    }

    #[test]
    fn a_workbench_of_another_schema_version_does_not_decode_even_with_an_empty_summary() {
        let mut value = serde_json::to_value(workbench(Vec::new())).expect("json");
        assert!(serde_json::from_value::<TopicWorkbenchWire>(value.clone()).is_ok());
        for version in [1_u32, 3] {
            value["schema_version"] = serde_json::json!(version);
            assert!(
                serde_json::from_value::<TopicWorkbenchWire>(value.clone()).is_err(),
                "version {version}"
            );
        }
    }

    #[test]
    fn summary_sections_serialize_as_exact_snake_case_codes_in_order() {
        let value = serde_json::to_value(full_summary()).expect("json");
        let codes: Vec<&str> = value
            .as_array()
            .expect("array")
            .iter()
            .map(|section| section["section"].as_str().expect("code"))
            .collect();
        assert_eq!(
            codes,
            [
                "purpose",
                "judgments",
                "evidence",
                "conditions",
                "disagreements",
                "next_actions"
            ]
        );
        assert!(value[0].get("heading").is_none());
    }

    #[test]
    fn a_summary_section_with_the_old_heading_or_an_unknown_code_does_not_decode() {
        assert!(serde_json::from_str::<SummarySectionWire>(
            r#"{"heading":"Current purpose","items":[]}"#
        )
        .is_err());
        assert!(
            serde_json::from_str::<SummarySectionWire>(r#"{"section":"unknown","items":[]}"#)
                .is_err()
        );
        assert!(
            serde_json::from_str::<SummarySectionWire>(r#"{"section":"purpose","items":[]}"#)
                .is_ok()
        );
    }

    #[test]
    fn a_pending_deletion_is_ids_only_and_absent_when_there_is_none() {
        let none = serde_json::to_value(workbench(Vec::new())).unwrap();
        assert!(none.get("pending_deletions").is_none());
        let old: TopicWorkbenchWire = serde_json::from_value(none).unwrap();
        assert!(old.pending_deletions.is_empty());

        let pending = TopicWorkbenchWire {
            pending_deletions: vec![PendingDeletionWire {
                material_id: Uuid::from_u128(7),
            }],
            ..workbench(vec![material(8, 1)])
        };
        let value = serde_json::to_value(&pending).unwrap();
        let rows = value["pending_deletions"].as_array().unwrap();
        assert_eq!(rows.len(), 1);
        let keys: Vec<&str> = rows[0]
            .as_object()
            .unwrap()
            .keys()
            .map(String::as_str)
            .collect();
        assert_eq!(keys, ["material_id"]);
        assert_eq!(
            serde_json::from_value::<TopicWorkbenchWire>(value).unwrap(),
            pending
        );
    }

    #[test]
    fn a_pending_read_carries_only_the_material_id() {
        let read = MaterialReadWire::Pending {
            material_id: Uuid::from_u128(7),
        };
        let text = serde_json::to_string(&read).unwrap();
        assert_eq!(
            text,
            format!(
                r#"{{"Pending":{{"material_id":"{}"}}}}"#,
                Uuid::from_u128(7)
            )
        );
        assert_eq!(
            serde_json::from_str::<MaterialReadWire>(&text).unwrap(),
            read
        );
    }

    #[test]
    fn a_deletion_request_names_only_the_material() {
        let command = WorkbenchCommandWire {
            command_id: Uuid::from_u128(1),
            topic_id: Uuid::from_u128(2),
            action: WorkbenchActionWire::RequestMaterialDeletion {
                material_id: Uuid::from_u128(3),
            },
        };
        let value = serde_json::to_value(&command).unwrap();
        let body = value["action"]["RequestMaterialDeletion"]
            .as_object()
            .unwrap();
        let keys: Vec<&str> = body.keys().map(String::as_str).collect();
        assert_eq!(keys, ["material_id"]);
        assert_eq!(
            serde_json::from_value::<WorkbenchCommandWire>(value).unwrap(),
            command
        );
    }
}
