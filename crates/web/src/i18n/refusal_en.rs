//! English wording of every refusal code. Each code is one sentence; a code with
//! arguments names them in the sentence. The wording is the English the screens
//! showed before refusals were codes: the sentence the service or the browser
//! said for the code (a token such as `request denied` where that was all the
//! screen had). The match has no wildcard arm: a new code without a sentence
//! does not compile; the per-field sentences of the shared input codes come
//! first, and a field they do not name takes the generic template.

use std::borrow::Cow;

use ideapot_wire::{
    ConnectorIssueWire, DataApprovalPartWire, DraftKindWire, MessageCodeWire as C,
    OriginalKindWire, RefusalFieldWire,
};

pub(super) fn text(code: C) -> Cow<'static, str> {
    if let Some(sentence) = field_sentence(code) {
        return sentence;
    }
    match code {
        C::NotOriginalOf { kind: OriginalKindWire::Image } => "The file is not a PNG, JPEG or WebP image".into(),
        C::ChooseOriginalOf { kind: OriginalKindWire::Image } => "Choose a .png, .jpg or .webp file".into(),
        C::ChooseOriginalOf { kind: OriginalKindWire::Pdf } => "Choose a .pdf file".into(),
        C::ChooseOriginalOf { kind: OriginalKindWire::Docx } => "Choose a .docx file".into(),
        C::TopicUnavailable => "Topic unavailable".into(),
        C::NotFound => "Topic unavailable".into(),
        C::Unauthenticated => "unauthenticated".into(),
        C::Denied => "request denied".into(),
        C::RequestConflict => "request conflicts with current state".into(),
        C::ContextChanged => "Context changed since you loaded it; reload to compare".into(),
        C::Unavailable => "unavailable".into(),
        C::ReflectionPending => "reflection pending".into(),
        C::InvalidRequest => "invalid request".into(),
        C::PersonRequired => "Only a person can do this.".into(),
        C::NotTopicMember => "Only a current topic member can do this.".into(),
        C::RelatedMembersOnly => "Only related members can propose wording or state on this decision.".into(),
        C::BudgetExhausted => "question budget exhausted".into(),
        C::AiUnavailable => "AI response unavailable".into(),
        C::AiNotConfigured => "AI is not set up on this server. An administrator has to set it up.".into(),
        C::EvidenceChanged => "Evidence changed — regenerate before use".into(),
        C::NotRelated => "Only related members can request an AI wording suggestion.".into(),
        C::NoWording => "There is no decision wording to clarify.".into(),
        C::SourceNotSent => "This request used material whose source cannot be sent to the AI.".into(),
        C::CallInterrupted => "One question may have been used. The result could not be confirmed. Check this request again; it will not ask the AI twice.".into(),
        C::CallConflict => "The topic changed after the AI call started. One question was used. No result was added.".into(),
        C::CallDenied => "Access changed after the AI call started. One question was used. No result was added.".into(),
        C::CallUnavailable => "The AI call did not produce a usable result. One question was used. Your input is kept.".into(),
        C::SessionUnavailable => "session unavailable".into(),
        C::Required { field } => format!("Enter {field}.", field = field_en(field)).into(),
        C::Choose { field } => format!("Choose {field}.", field = field_en(field)).into(),
        C::ControlCharacters { field } => format!("Remove control characters from {field}.", field = field_en(field)).into(),
        C::OneLine { field } => format!("Keep {field} on one line.", field = field_en(field)).into(),
        C::TooLong { field, limit } => format!("Keep {field} to {limit} characters or fewer.", field = field_en(field), limit = limit).into(),
        C::MarkerLine { field } => format!("{field} must not contain a [quote], [interpretation] or [missing record] line.", field = cap(field_en(field))).into(),
        C::DateFormat { field } => format!("Enter {field} as YYYY-MM-DD.", field = field_en(field)).into(),
        C::ChooseMarkdownFile => "Choose a .md file".into(),
        C::ChooseMaterialFile => "Choose a .md, .pdf, .docx, .png, .jpg or .webp file".into(),
        C::ChooseUploadedOriginal => "Choose a .pdf, .docx, .png, .jpg or .webp file for an uploaded original".into(),
        C::UploadOriginalFirst { kind } => format!("Upload the {kind} original before registering", kind = original_en(kind)).into(),
        C::NotOriginalOf { kind } => format!("The file is not a {kind}", kind = original_en(kind)).into(),
        C::OriginalTooLarge { kind } => format!("The {kind} exceeds the input size limit", kind = original_en(kind)).into(),
        C::UnsupportedOriginal => "The file is not a PDF, DOCX, PNG, JPEG or WebP original".into(),
        C::OriginalMissing => "The uploaded original is missing; upload the file again".into(),
        C::OriginalDigestMismatch => "The uploaded original does not match its digest; upload the file again".into(),
        C::OriginalExpired => "The uploaded original expired; upload the file again".into(),
        C::MarkdownEmpty => "The Markdown file must not be empty".into(),
        C::ImageOnlyInterpretation => "Only an image takes an interpretation and position".into(),
        C::InterpretationRequired => "Enter the interpretation and its position in the image".into(),
        C::OfflineTakesNoFile => "An offline record takes no file; register the original separately".into(),
        C::OnlyMissingTakesReason => "Only a missing record takes a reason".into(),
        C::ExplanationHasNoQuote => "A recorder explanation has no direct quote; choose a direct record".into(),
        C::MissingHasNoQuote => "A missing record has no quote or interpretation".into(),
        C::RevisionNotRegistrant => "Only the registrant can register a new version of material".into(),
        C::StopSharingFirst => "Stop sharing this material before revising it".into(),
        C::MaterialWithdrawn => "Withdrawn material cannot be revised or withdrawn again".into(),
        C::WithdrawNotRegistrant => "Only the registrant can withdraw this material".into(),
        C::AccessLossAlreadyReported => "You have already reported original location access loss".into(),
        C::DeletionAlreadyRequested => "deletion of this material is already requested".into(),
        C::OnlineChangesThroughSource => "Online material changes only through its source".into(),
        C::ChannelChanged => "a new version must keep the input channel of the material".into(),
        C::MissingRecordNoRevision => "A missing record cannot be revised; register a new record".into(),
        C::EvidenceWithdrawn => "Withdrawn or unavailable material cannot be cited as evidence".into(),
        C::EvidenceNotFetched => "Online material whose source was not fetched cannot be cited as evidence".into(),
        C::EvidenceScopeRevoked => "Material whose connector scope was revoked cannot be cited as evidence".into(),
        C::EvidenceUnconfirmed => "Material with unconfirmed extraction cannot be cited as evidence".into(),
        C::OwnerNotMember => "The product owner must be a current topic member".into(),
        C::OwnerChangeNotAllowed => "Only the current product owner can reassign the product owner".into(),
        C::InvariantExists => "invariant already proposed".into(),
        C::KeyQuestionExists => "key question already posed".into(),
        C::ReadableEvidenceRequired => "verified facts require at least one readable evidence item".into(),
        C::ObjectionAcceptNeedsEvidence => "Accepting an objection requires readable evidence".into(),
        C::ObjectionEvidenceNotVisible => "Use evidence that every topic member can see to accept an objection".into(),
        C::ObjectionEvidenceNotCited => "objection evidence must be cited by the target claim".into(),
        C::ObjectionAlreadyResolved => "accepted and rejected objections cannot be resolved again".into(),
        C::ObjectionPositionMaintained => "this member already maintained a position".into(),
        C::IfPremiseNotVerifiable => "an if-premise cannot become a verified fact directly".into(),
        C::ClaimSelfRelation => "a claim cannot relate to itself".into(),
        C::ClaimRelationExists => "this claim relation already exists".into(),
        C::NoKeyQuestions => "at least one key question is required".into(),
        C::NoDecisionWording => "Propose decision wording before revising or recording a statement.".into(),
        C::DecisionWordingExists => "Decision wording already exists; revise the current wording instead.".into(),
        C::AlignRequired { topic_version } => format!("Agreeing requires your aligned understanding check at Topic v{topic_version}.", topic_version = topic_version).into(),
        C::OfficializeNeedsAgreement => "Officializing requires explicit agreement from every related member on the current wording at the current topic version.".into(),
        C::AlreadyOfficial => "This wording is already official at the current topic version.".into(),
        C::OfficializeOnlyRelated => "Only related members can officialize this decision.".into(),
        C::NoWordingToOfficialize => "There is no decision wording to officialize.".into(),
        C::PremiseNotInTopic => "Choose premises from this topic's claims.".into(),
        C::TooManyPremises => "Link at most 8 premises to a decision wording.".into(),
        C::DuplicatePremise => "Link each premise only once.".into(),
        C::ReconsiderationNotRelated => "Only related members can confirm that no change is needed.".into(),
        C::NoOpenReconsideration => "There is no open reconsideration to confirm.".into(),
        C::ReconsiderationConfirmed => "You already confirmed at this topic version that no change is needed.".into(),
        C::ExecutionNeedsOfficial => "Register executions after the decision is official.".into(),
        C::ExecutionNotRelated => "Only related members can register executions.".into(),
        C::ExecutionNotRecorder => "Only related members and the assignee can record progress.".into(),
        C::ExecutionNotJudge => "Only the topic owner and related members can state a judgment on an execution.".into(),
        C::ExecutionCompleted => "This execution is complete.".into(),
        C::ExecutionStopped => "This execution is stopped. Progress and completion are recorded again only after every required judge states Resume.".into(),
        C::ExecutionHalted => "This execution is halted pending a joint judgment. Progress and completion are recorded again only after every required judge states Resume.".into(),
        C::ExecutionJudgmentHalted => "A halted execution can only be stopped or resumed.".into(),
        C::ExecutionJudgmentStopped => "A stopped execution can only be kept stopped or resumed.".into(),
        C::ExecutionJudgmentResume => "Only a stopped execution can be resumed.".into(),
        C::ScopeNotMember => "Only a current topic member can object to the participation scope.".into(),
        C::ScopeAlreadyRelated => "You are already a related member of this topic.".into(),
        C::ScopeObjectionOpen => "You already have an open participation objection on this topic.".into(),
        C::ScopeNotParty => "Only the topic owner, the objector and the related members judge a participation objection.".into(),
        C::ScopeObjectionDecided => "This participation objection is already decided.".into(),
        C::ScopeObjectionSuperseded => "The objector is already a related member; this objection no longer changes the participation scope.".into(),
        C::TooManySources => "Choose at most 10 sources.".into(),
        C::DuplicateSource => "Choose each source only once.".into(),
        C::MeaningSelfRelation => "A meaning cannot be related to itself.".into(),
        C::RelationExists => "That relation is already recorded. Correct the existing relation instead.".into(),
        C::LinkExists => "That link is already recorded. Correct the existing link instead.".into(),
        C::RecordRetracted => "A retracted relation or link cannot be changed.".into(),
        C::ConceptNotInTopic => "That concept or meaning is not in this topic.".into(),
        C::RelationNotInTopic => "That relation or link is not in this topic.".into(),
        C::ConceptCannotBeRecorded => "The concept cannot be recorded from the current topic input.".into(),
        C::SourceUnavailable => "The selected source is unavailable.".into(),
        C::TargetUnavailable => "The selected target is unavailable.".into(),
        C::UnknownDraftKind => "Choose PRD, UX, Architecture, Epic or Story.".into(),
        C::DraftNeedsOfficial { kind } => format!("Official content is required before generating {kind} draft.", kind = draft_article_en(kind)).into(),
        C::DraftCannotBeComposed { kind } => format!("{kind} draft cannot be composed from the current topic input.", kind = cap(draft_article_en(kind))).into(),
        C::NoDraftYet { kind } => format!("There is no {kind} draft yet.", kind = draft_en(kind)).into(),
        C::DraftBoundariesLost { kind } => format!("The stored {kind} draft text no longer has the template's section boundaries; generate a new {kind} draft instead.", kind = draft_en(kind)).into(),
        C::DraftLineageLimit { kind } => format!("The updated {kind} draft would exceed the lineage limit; generate a new {kind} draft instead.", kind = draft_en(kind)).into(),
        C::DraftUpToDate { kind } => format!("The {kind} draft already reflects the current topic input; there is nothing to update.", kind = draft_en(kind)).into(),
        C::DraftSourceUnavailable => "Source unavailable; draft cannot be displayed.".into(),
        C::AffectedPartUndetermined => "Affected part: undetermined. The draft cannot be updated until the affected part is known.".into(),
        C::AffectedPartUnmarkable => "Affected part: undetermined. This version cannot be marked as an official artifact until the affected part is known.".into(),
        C::ReviewNeededBeforeMark => "Review needed: update the draft before marking it as an official artifact.".into(),
        C::ArtifactNotRelated => "Only related members can mark an artifact version as official.".into(),
        C::ArtifactVersionMissing => "No such artifact version.".into(),
        C::ArtifactAlreadyMarked => "This artifact version is already marked as an official artifact.".into(),
        C::TooManyHandoffItems => "Choose at most 32 items.".into(),
        C::DuplicateHandoffItem => "Each item can be chosen once.".into(),
        C::HandoffSelectionChanged => "The selection changed. Reload the handoff and choose again.".into(),
        C::HandoffTooLarge => "The bundle is too large. Choose fewer items.".into(),
        C::HandoffPreviewAgain => "Preview the bundle again before exporting.".into(),
        C::HandoffConfirmItems => "Confirm external sharing of every chosen item before exporting.".into(),
        C::HandoffNotAllIncluded => "Not exported: some chosen items can no longer be included. Preview again to see why.".into(),
        C::HandoffBundleChanged => "Not exported: the bundle changed since your preview. Preview again before exporting.".into(),
        C::HandoffExportChanged => "The export changed. Reload the handoff.".into(),
        C::DeliveryInFuture => "The delivery date cannot be later than today.".into(),
        C::DeliveryBeforeExport => "The delivery date cannot be earlier than the day of the export.".into(),
        C::ConfirmDelivery => "Confirm that you gave exactly this file to the recipient.".into(),
        C::AlreadyDelivered => "This export is already recorded as delivered.".into(),
        C::RedeliveryNotDelivered { export } => format!("Export {export} can't be re-delivered because its delivery was never recorded.", export = export).into(),
        C::RedeliveredAs { export, by } => format!("Export {export} was already re-delivered as Export {by}. Start from the latest delivery.", by = by, export = export).into(),
        C::RedeliveryTargetDiffers { export } => format!("A re-delivery goes to the same external target as Export {export}. Start a new handoff for a different target.", export = export).into(),
        C::RedeliveryBranch { export } => format!("Export {export} was already re-delivered by another export. Reload the handoff.", export = export).into(),
        C::NoSuchClientQuestion => "There is no such client question in this topic.".into(),
        C::ClientSaidInFuture => "The date the client said it cannot be later than today.".into(),
        C::ClientRelayedInFuture => "The date the question was relayed cannot be later than today.".into(),
        C::ClientCheckedInFuture => "The date you checked for a response cannot be later than today.".into(),
        C::ClientCheckedBeforeRelay => "The date you checked for a response cannot be earlier than the date of the latest relay.".into(),
        C::ResultRelayedInFuture => "The date the result was relayed cannot be later than today.".into(),
        C::ResultRelayedBeforeOfficial => "The date the result was relayed cannot be earlier than the day this official version was officialized.".into(),
        C::ClientReviewBeforeRelay => "The date the client responded cannot be earlier than the day the result was relayed.".into(),
        C::TooManyClientChanges => "Mark at most 8 records the client's words change.".into(),
        C::DuplicateClientChange => "Mark each claim, invariant or the decision only once.".into(),
        C::UnknownClientChange => "Choose what the client's words change from this topic's claims, invariants and decision.".into(),
        C::TooManyClientStatements => "Cite at most 8 client statements.".into(),
        C::DuplicateClientStatement => "Cite each client statement only once.".into(),
        C::UnknownClientStatement => "Choose client statements recorded in this topic's client relay.".into(),
        C::NoSuchClientStatement => "There is no such client statement in this topic.".into(),
        C::NotStatementRecorder => "Only the member who recorded this client statement can correct it.".into(),
        C::StatementSuperseded => "This client statement was already superseded. Record what the client said later against the latest statement.".into(),
        C::QuestionAnswered => "A client answer to this question is already recorded; record no response only for an unanswered question.".into(),
        C::QuestionNotRelayed => "Record that this question was relayed to the client before recording no response.".into(),
        C::NoSuchRelay => "There is no such relay of this question.".into(),
        C::NoResponseRecorded => "No response is already recorded for the latest relay of this question. Record a new relay first.".into(),
        C::RelayNeedsOfficial => "There is no official content to relay yet. A result can be relayed to the client only after the decision is officialized.".into(),
        C::NoSuchResultRelay => "There is no such result relay in this topic.".into(),
        C::NoSuchClientResponse => "There is no such client response to this relay.".into(),
        C::NotResponseRecorder => "Only the member who recorded a client response can correct it. If the client said something new, record it as the client's later response.".into(),
        C::ClientMarksNotAllowed => "Mark what the client's response changes only when the client did not accept or requested changes.".into(),
        C::UnknownClientEvidence => "Choose evidence from this topic's materials that every topic member can see.".into(),
        C::ConditionsOnlyWithAcceptance => "Conditions apply only to an acceptance with conditions.".into(),
        C::PreviewFirst => "Preview the current official version before recording a relay.".into(),
        C::OnlineAddressNotAbsolute => "Enter a full address starting with https:// or http://.".into(),
        C::OnlineAddressUserinfo => "Remove the user name or password from the address.".into(),
        C::OnlineAddressQuery => "Remove the query (the part after ?) from the address.".into(),
        C::OnlineAddressNotAllowed => "This address is not among the allowed online sources.".into(),
        C::OnlinePreviewFirst => "Preview the online material before registering.".into(),
        C::OnlineChanged => "The document changed since your preview. Preview it again.".into(),
        C::OnlineNowFetchable => "The document can be fetched now. Preview it again before registering.".into(),
        C::OnlineMaterialUnavailable => "The material is not available. Reload the workbench.".into(),
        C::OnlineNotRegistrant => "Only the member who registered this material can refresh it.".into(),
        C::OnlineNotUnconfirmed => "This material's current version is not an unconfirmed import.".into(),
        C::OnlineScopeRevoked => "The connector scope for this material was revoked.".into(),
        C::OnlineRefetchFailed { issue } => format!("The document could not be fetched again: {issue}. Preview it again.", issue = issue_en(issue)).into(),
        C::OnlineNoSource => "This material has no online source to refresh.".into(),
        C::OnlineRefreshUnconfirmed => "This material's current version is unconfirmed. Use Import again.".into(),
        C::OnlineAdoptUnavailable => "The source is unavailable to you. Refresh it before adopting a newer version.".into(),
        C::OnlineNoNewer => "There is no newer version to compare.".into(),
        C::OnlineAdoptStale => "A newer version was found since you reviewed it. Review it before adopting.".into(),
        C::GitRefNameInvalid => "Enter a valid branch or tag name.".into(),
        C::GitRefCommitInvalid => "Enter the full commit SHA (40 or 64 hexadecimal characters).".into(),
        C::GitPreviewFirst => "Preview the Git document before registering.".into(),
        C::GitNotAllowed => "This document is not among the allowed Git sources.".into(),
        C::GitFixedRef => "This document is pinned to a fixed revision and is not tracked.".into(),
        C::ConversationLinkInvalid => "Paste the link to the first message of the thread.".into(),
        C::ConversationLinkOtherChannel => "The link points to a different channel.".into(),
        C::ConversationLinkIsReply => "This link points to a reply. Link the first message of the thread.".into(),
        C::ConversationWindowFormat => "Enter the start and end of the time window as YYYY-MM-DD HH:MM in UTC.".into(),
        C::ConversationWindowOrder => "The time window must end after it starts.".into(),
        C::ConversationWindowFuture => "The time window cannot end in the future.".into(),
        C::ConversationWindowTooLong { days } => format!("The time window is too long ({days} days at most).", days = days).into(),
        C::ConversationPreviewFirst => "Preview the conversation before registering.".into(),
        C::ConversationNotAllowed => "This conversation is not among the allowed sources.".into(),
        C::ConversationChanged => "The conversation changed since your preview. Preview it again.".into(),
        C::ConversationNowFetchable => "The conversation can be fetched now. Preview it again before registering.".into(),
        C::ConversationDirectRefused => "Direct messages and group direct messages cannot be imported.".into(),
        C::ConversationRefetchFailed { issue } => format!("The conversation could not be fetched again: {issue}. Preview it again.", issue = issue_en(issue)).into(),
        C::ImportInProgress => "You already have an import in progress. Wait for it to finish, then try again.".into(),
        C::ImportRateLimited => "You have started too many imports recently. Try again shortly.".into(),
        C::ImportsBusy => "Too many imports are running right now. Try again shortly.".into(),
        C::DuplicateShareItem => "Select each item once.".into(),
        C::SharingRecipientCannot => "Not shared: a recipient cannot access every input. Review the preview again.".into(),
        C::SharingChanged => "Sharing changed since the preview; review again.".into(),
        C::SharingUnavailable => "Sharing unavailable".into(),
        C::NotSharer => "only the sharer can stop sharing".into(),
        C::InvalidRecipients => "sharing requires recipients other than the sharer".into(),
        C::DataApprovalConflict => "The approval changed after this preview, so nothing was recorded. The approvals were read again: preview the change again.".into(),
        C::NoApprovalToWithdraw => "there is no approval to withdraw".into(),
        C::DataApprovalEmpty { part } => format!("{part} must not be empty", part = approval_token(part)).into(),
        C::DataApprovalCriterion { part } => format!("approval criteria {part} is required", part = approval_token(part)).into(),
        C::AccountMismatch => "the approver must be the signed-in account".into(),
        C::TooManyKeyQuestions => "Include at most 5 questions".into(),
        C::KeyQuestionBlank => "Write each question you include".into(),
        C::KeyQuestionMultiline => "Keep each question on one line".into(),
        C::KeyQuestionTooLong { limit } => format!("Keep each question to {limit} characters or fewer", limit = limit).into(),
        C::InvalidProposalSelection => "Invalid proposal selection".into(),
        C::ProposalsOutOfDate => "These proposals are out of date".into(),
        C::ProposalsGone => "These proposals are no longer available".into(),
        C::TooManyAreas { limit } => format!("Use at most {limit} areas", limit = limit).into(),
        C::AreaBlank => "Name every area or remove it".into(),
        C::AreaMultiline => "Keep each area name on one line".into(),
        C::AreaTooLong { limit } => format!("Keep each area name to {limit} characters or fewer", limit = limit).into(),
        C::DuplicateArea => "Area names must be different".into(),
        C::TooManyDraftMaterials => "Select fewer materials for one claim draft.".into(),
        C::DuplicateDraftMaterial => "Select each material only once.".into(),
        C::DraftUsedPrivateMaterial => "This draft used materials that not every topic member can read; it cannot become a shared claim.".into(),
        C::RecipientIneligible => "Choose a related topic member other than yourself".into(),
        C::RequestAlreadySent => "This request was already sent".into(),
        C::AnswerFromDeletedOriginal => "This answer was made from an original whose deletion was requested.".into(),
        C::NoOtherRelatedMember => "No related member other than you can receive a request in this topic.".into(),
        C::SuggestionTooLong => "The question and candidates are too long to send".into(),
        C::ExchangeNotOpen => "This request is no longer open".into(),
        C::NoAnswerToWithdraw => "There is no answer to withdraw".into(),
    }
}

/// The sentences the services and the browser gave an input of one field
/// before refusals became codes. Their wording differs per field (and carries
/// no closing period where the service had none), so the generic templates of
/// [`text`] only word a field this table does not name.
fn field_sentence(code: C) -> Option<Cow<'static, str>> {
    Some(match code {
        C::Required { field } => required_en(field)?.into(),
        C::Choose { field } => choose_en(field)?.into(),
        C::ControlCharacters { field } => control_en(field)?,
        C::OneLine { field } => one_line_en(field)?.into(),
        C::TooLong { field, limit } => too_long_en(field, limit)?,
        C::DateFormat { field } => date_format_en(field)?.into(),
        C::MarkerLine { field } => format!(
            "The {name} must not contain a [quote], [interpretation] or [missing record] line",
            name = marker_name_en(field)?
        )
        .into(),
        _ => return None,
    })
}

fn required_en(field: RefusalFieldWire) -> Option<&'static str> {
    use RefusalFieldWire as F;
    Some(match field {
        F::Purpose => "Purpose is required",
        F::ChangeReason => "A change reason is required",
        F::Reason => "A reason is required",
        F::InvariantStatement => "Invariant statement is required",
        F::InvariantSource => "Invariant source is required",
        F::InvariantApplicability => "Invariant applicability is required",
        F::MaterialTitle => "Material title is required",
        F::VersionReason => "Reason for new version is required",
        F::ParticipationContext => "Enter who took part and in which role",
        F::DirectQuote => "Enter the direct quote of the record",
        F::RecorderInterpretation => "Enter the recorder's interpretation",
        F::MissingReason => "Enter why no record exists",
        F::ClaimBody => "Claim body is required",
        F::ConfirmationCondition => "conditional assumptions require a confirmation condition",
        F::ReviewResult => "A review result is required",
        F::ObjectionReason => "An objection reason is required",
        F::KeyQuestion => "Key question is required",
        F::AlignmentReason => "Reason is required",
        F::DecisionWording => "Decision wording is required",
        F::RevisionReason => "Reason for revision is required",
        F::Term => "Enter the term.",
        F::Meaning => "Enter the meaning.",
        F::CorrectionReason => "Enter why the meaning is corrected.",
        F::ConceptCondition => "Enter the condition.",
        F::ConceptChangeReason => "Enter why this is changed.",
        F::ObjectionImpact => "Describe how the decision affects you.",
        F::ObjectionParticipationReason => "Explain why you should take part in the decision.",
        F::ObjectionJudgeReason | F::ExecutionReason => "Give a reason for your judgment.",
        F::ExecutionName => "Name the execution.",
        F::ExecutionDescription => "Describe the execution.",
        F::ExecutionProgressNote => "Write a progress note.",
        F::ExecutionCompletionNote => "Write a completion note.",
        F::ExecutionConditions => "State the risk and conditions for this judgment.",
        F::ExecutionReviewCondition => "State when this judgment should be reviewed.",
        F::ReconsiderationReason => "Give a reason why no change is needed.",
        F::DraftKind => "Choose the kind of artifact to generate.",
        F::HandoffTarget => "Enter the external target.",
        F::HandoffPurpose => "Enter the purpose.",
        F::HandoffItems => "Choose at least one item.",
        F::DeliveryDate => "Enter the delivery date.",
        F::ClientQuestion => "Enter the question for the client.",
        F::ClientQuote => "Enter the client's words.",
        F::ClientSpeaker => "Enter who said it.",
        F::ClientCorrectionReason => "Give the reason for the correction.",
        F::ClientNoResponseReason => "Enter why you are recording no response.",
        F::ClientConditions => "Enter the conditions the client stated.",
        F::ClientReviewReason => "Enter why the record is corrected.",
        F::OnlineAddress => "Enter the address of the document.",
        F::GitPath => "Enter the path of the document.",
        F::GitRef => "Enter a branch, tag or commit.",
        F::Question => "Write the question and the reason",
        F::Answer => "Write your answer",
        _ => return None,
    })
}

fn choose_en(field: RefusalFieldWire) -> Option<&'static str> {
    use RefusalFieldWire as F;
    Some(match field {
        F::KeyQuestion => "Include at least one question",
        F::WorkspaceAudience | F::TopicAudience => "Choose Only me or Topic members.",
        F::Audience => "Choose who can access this material",
        F::OfflineKind => "Choose the kind of offline record",
        F::ContributionForm => "Choose a contribution form",
        F::VerificationState => "Choose a verification state",
        F::RelationKind => "Choose a relation kind",
        F::Resolution => "Choose an objection resolution",
        F::StancePosition | F::StatementPosition => "Choose a position",
        F::Visibility => "Choose who can see your stance",
        F::ReasonVisibility => "Choose who can see your reason",
        F::ConceptTo => "Choose a meaning.",
        F::ExecutionAssignee => "Choose a related member as the assignee.",
        F::ExecutionJudgment => "Choose a judgment.",
        F::HandoffItems => "Choose at least one item.",
        F::ClientChannel => "Choose the channel.",
        F::ClientOutcome => "Choose the client's response.",
        F::DraftMaterials => "Select at least one material for the claim draft.",
        F::ShareItems => "Select at least one item to share.",
        F::AttentionItem => "Choose an item to mark as read",
        _ => return None,
    })
}

/// What an input of `field` is called in "Remove control characters from …"
/// and "Keep … to N characters or fewer".
fn limit_name_en(field: RefusalFieldWire) -> Option<&'static str> {
    use RefusalFieldWire as F;
    Some(match field {
        F::Term => "the term",
        F::Meaning => "the meaning",
        F::ConceptCondition => "the condition",
        F::CorrectionReason
        | F::ConceptChangeReason
        | F::ObjectionParticipationReason
        | F::ObjectionJudgeReason
        | F::ExecutionReason
        | F::ReconsiderationReason
        | F::ClientCorrectionReason
        | F::ClientNoResponseReason
        | F::ClientReviewReason => "the reason",
        F::ObjectionImpact => "the impact",
        F::ExecutionName => "the execution name",
        F::ExecutionDescription => "the description",
        F::ExecutionProgressNote | F::ExecutionCompletionNote => "the note",
        F::ExecutionConditions => "the risk and conditions",
        F::ExecutionReviewCondition => "the review condition",
        F::ClientQuestion => "the question",
        F::ClientQuote => "the client's words",
        F::ClientSpeaker => "who said it",
        F::ClientConditions => "the conditions",
        _ => return None,
    })
}

fn control_en(field: RefusalFieldWire) -> Option<Cow<'static, str>> {
    use RefusalFieldWire as F;
    Some(match field {
        F::Term => "Remove control characters and line breaks from the term.".into(),
        F::ClientSpeaker => "Remove control characters and line breaks from who said it.".into(),
        F::DraftKind => "Remove control characters from the artifact kind.".into(),
        F::HandoffTarget => {
            "The external target must be one line without control characters.".into()
        }
        F::HandoffPurpose => "The purpose can't contain control characters.".into(),
        F::OnlineAddress => "Remove control characters from the address.".into(),
        F::MaterialTitle => "Remove control characters from the material title.".into(),
        F::GitPath => "Remove control characters from the path.".into(),
        F::GitRef => "Remove control characters from the reference.".into(),
        _ => format!("Remove control characters from {}.", limit_name_en(field)?).into(),
    })
}

fn one_line_en(field: RefusalFieldWire) -> Option<&'static str> {
    use RefusalFieldWire as F;
    Some(match field {
        F::ExecutionName => "Keep the execution name on one line.",
        F::Position => "Enter the position on one line",
        F::HandoffTarget => "The external target must be one line without control characters.",
        _ => return None,
    })
}

fn too_long_en(field: RefusalFieldWire, limit: u64) -> Option<Cow<'static, str>> {
    use RefusalFieldWire as F;
    let at_most = |what: &str| format!("{what} is too long ({limit} characters at most).");
    let exceeds = |name: &str| format!("The {name} exceeds {limit} characters");
    Some(
        match field {
            F::HandoffTarget => at_most("The external target"),
            F::HandoffPurpose => at_most("The purpose"),
            F::OnlineAddress => at_most("The address"),
            F::MaterialTitle => at_most("The material title"),
            F::GitPath => at_most("The path"),
            F::Interpretation | F::RecorderInterpretation => exceeds("interpretation"),
            F::Position => exceeds("position"),
            F::ParticipationContext => exceeds("participation context"),
            F::DirectQuote => exceeds("quote"),
            F::MissingReason => exceeds("reason"),
            _ => format!(
                "Keep {name} to {limit} characters or fewer.",
                name = limit_name_en(field)?
            ),
        }
        .into(),
    )
}

fn date_format_en(field: RefusalFieldWire) -> Option<&'static str> {
    use RefusalFieldWire as F;
    Some(match field {
        F::ClientSaidOn => "Enter the date the client said it as YYYY-MM-DD.",
        F::ClientRelayedOn => "Enter the date the question was relayed as YYYY-MM-DD.",
        F::ClientCheckedOn => "Enter the date you checked for a response as YYYY-MM-DD.",
        F::DeliveryDate => "Enter the delivery date.",
        _ => return None,
    })
}

/// What a marker-line refusal calls the field that held the line.
fn marker_name_en(field: RefusalFieldWire) -> Option<&'static str> {
    use RefusalFieldWire as F;
    Some(match field {
        F::ParticipationContext => "participation context",
        F::DirectQuote => "quote",
        F::RecorderInterpretation => "interpretation",
        F::MissingReason => "reason",
        _ => return None,
    })
}

fn field_en(field: RefusalFieldWire) -> &'static str {
    use RefusalFieldWire as F;
    match field {
        F::Purpose => "the purpose",
        F::ChangeReason => "a change reason",
        F::Reason => "a reason",
        F::InvariantStatement => "the invariant statement",
        F::InvariantSource => "the invariant source",
        F::InvariantApplicability => "the invariant applicability",
        F::MarkdownFile => "a Markdown file",
        F::MaterialFile => "the material file",
        F::Interpretation => "the interpretation",
        F::Position => "the position in the image",
        F::MaterialTitle => "the material title",
        F::Audience => "who can access this material",
        F::VersionReason => "the reason for the new version",
        F::MaterialInput => "the material input",
        F::OfflineKind => "the kind of offline record",
        F::ParticipationContext => "who took part and in which role",
        F::DirectQuote => "the direct quote of the record",
        F::RecorderInterpretation => "the recorder's interpretation",
        F::MissingReason => "why no record exists",
        F::ClaimBody => "the claim body",
        F::ContributionForm => "the contribution form",
        F::VerificationState => "the verification state",
        F::ConfirmationCondition => "the confirmation condition",
        F::ReviewResult => "the review result",
        F::ReadableEvidence => "readable evidence",
        F::ObjectionReason => "the objection reason",
        F::Resolution => "the objection resolution",
        F::TargetCitedEvidence => "evidence the claim cites",
        F::RelationKind => "the relation kind",
        F::ToClaim => "the related claim",
        F::ClientStatements => "the cited client statements",
        F::KeyQuestion => "the key question",
        F::AlignmentReason => "the reason",
        F::StancePosition => "the position",
        F::StatementPosition => "the position on this decision",
        F::Visibility => "who can see your stance",
        F::ReasonVisibility => "who can see your reason",
        F::DecisionWording => "the decision wording",
        F::RevisionReason => "the reason for the revision",
        F::Premises => "the premises",
        F::Term => "the term",
        F::Meaning => "the meaning",
        F::CorrectionReason => "why the meaning is corrected",
        F::Sources => "the sources",
        F::ConceptTo => "the meaning to relate to",
        F::ConceptCondition => "the condition",
        F::ConceptChangeReason => "why this is changed",
        F::ObjectionImpact => "how the decision affects you",
        F::ObjectionParticipationReason => "why you should take part in the decision",
        F::ObjectionJudgeReason => "the reason for your judgment",
        F::ExecutionName => "the execution name",
        F::ExecutionDescription => "the description",
        F::ExecutionAssignee => "the assignee",
        F::ExecutionProgressNote => "the progress note",
        F::ExecutionCompletionNote => "the completion note",
        F::ExecutionJudgment => "the judgment",
        F::ExecutionReason => "the reason for your judgment",
        F::ExecutionConditions => "the risk and conditions",
        F::ExecutionReviewCondition => "when this judgment should be reviewed",
        F::ReconsiderationReason => "why no change is needed",
        F::DraftKind => "the kind of artifact to generate",
        F::HandoffTarget => "the external target",
        F::HandoffPurpose => "the purpose",
        F::HandoffItems => "the items",
        F::DeliveryDate => "the delivery date",
        F::DeliveryConfirmation => "the delivery confirmation",
        F::ClientQuestion => "the question for the client",
        F::ClientQuote => "the client's words",
        F::ClientSpeaker => "who said it",
        F::ClientChannel => "the channel",
        F::ClientSaidOn => "the date it was said",
        F::ClientChanges => "the records the client's words change",
        F::ClientCorrectionReason => "the reason for the correction",
        F::ClientRelayedOn => "the date it was relayed",
        F::ClientNoResponseReason => "why you are recording no response",
        F::ClientCheckedOn => "the date you checked for a response",
        F::ClientOutcome => "the client's response",
        F::ClientConditions => "the conditions the client stated",
        F::ClientEvidence => "the evidence material",
        F::ClientReviewReason => "why the record is corrected",
        F::WorkspaceAudience => "the workspace audience",
        F::TopicAudience => "the topic audience",
        F::OnlineSource => "an online source",
        F::OnlineAddress => "the address of the document",
        F::GitSource => "a Git source",
        F::GitRepository => "a repository",
        F::GitPath => "the path of the document",
        F::GitRefKind => "a branch, tag or commit",
        F::GitRef => "the reference",
        F::ConversationSource => "a conversation source",
        F::ConversationChannel => "an allowed channel",
        F::ConversationUnit => "what to import",
        F::ConversationLink => "the link",
        F::ConversationWindow => "the time window",
        F::Question => "the question",
        F::Answer => "the answer",
        F::ProposalSelection => "the proposal selection",
        F::Areas => "the areas",
        F::DraftMaterials => "at least one material for the claim draft",
        F::ShareItems => "at least one item to share",
        F::AttentionItem => "an item to mark as read",
    }
}

fn issue_en(issue: ConnectorIssueWire) -> &'static str {
    match issue {
        ConnectorIssueWire::TimedOut => "The source did not answer in time",
        ConnectorIssueWire::TooLarge => "The document exceeds the size limit",
        ConnectorIssueWire::UnsupportedFormat => "The document is not plain text or Markdown",
        ConnectorIssueWire::AccessDenied => "The source denied access",
        ConnectorIssueWire::NotFound => "The source has no document at this address",
        ConnectorIssueWire::ProviderError => "The source could not be reached or reported an error",
        ConnectorIssueWire::RateLimited => "The source asked to slow down",
        ConnectorIssueWire::InvalidResponse => "The source sent a response that could not be read",
        ConnectorIssueWire::ConnectionNotConfigured => "The connection is not configured",
        ConnectorIssueWire::CredentialsMissing => "The connection has no usable credentials",
        ConnectorIssueWire::NotAFile => {
            "The path is not a regular file (a directory, symbolic link or submodule)"
        }
        ConnectorIssueWire::LfsPointer => {
            "The document is stored in Git LFS, which is not supported"
        }
        ConnectorIssueWire::DirectConversation => "The conversation is a direct message",
    }
}
/// The name the approval's domain refusal gave the part.
fn approval_token(part: DataApprovalPartWire) -> &'static str {
    match part {
        DataApprovalPartWire::Provider => "provider",
        DataApprovalPartWire::ModelId => "model_id",
        DataApprovalPartWire::Purpose => "purpose",
        DataApprovalPartWire::TrainingUseExcluded => "training_use_excluded",
        DataApprovalPartWire::AbuseLogRetentionAccepted => "abuse_log_retention_accepted",
        DataApprovalPartWire::AbuseLogNote => "abuse_log_note",
        DataApprovalPartWire::SubprocessorsReviewedOn => "subprocessors_reviewed_on",
    }
}
fn original_en(kind: OriginalKindWire) -> &'static str {
    match kind {
        OriginalKindWire::Pdf => "PDF",
        OriginalKindWire::Docx => "DOCX",
        OriginalKindWire::Image => "image",
    }
}
fn draft_article_en(kind: DraftKindWire) -> &'static str {
    match kind {
        DraftKindWire::Prd => "a PRD",
        DraftKindWire::Ux => "a UX",
        DraftKindWire::Architecture => "an Architecture",
        DraftKindWire::Epic => "an Epic",
        DraftKindWire::Story => "a Story",
    }
}
fn draft_en(kind: DraftKindWire) -> &'static str {
    match kind {
        DraftKindWire::Prd => "PRD",
        DraftKindWire::Ux => "UX",
        DraftKindWire::Architecture => "Architecture",
        DraftKindWire::Epic => "Epic",
        DraftKindWire::Story => "Story",
    }
}

fn cap(text: &str) -> String {
    let mut chars = text.chars();
    chars.next().map_or_else(String::new, |first| {
        first.to_uppercase().chain(chars).collect()
    })
}
