//! English catalog. The values of sentences that existed before the catalog
//! are byte-identical to the literals they replace.

use std::borrow::Cow;

use super::Msg;

pub(super) fn text(msg: Msg) -> Cow<'static, str> {
    match msg {
        Msg::ProductName => "IdeaPot".into(),
        Msg::PageTitleSignIn => "Sign in · IdeaPot".into(),
        Msg::PageTitleTopics => "Topics · IdeaPot".into(),
        Msg::SignInHeading => "Sign in to IdeaPot".into(),
        Msg::SignInInvalid => "Invalid account handle or password. Please try again.".into(),
        Msg::AccountHandleLabel => "Account handle".into(),
        Msg::PasswordLabel => "Password".into(),
        Msg::SignInAction => "Sign in".into(),
        Msg::HomeHeading => "Topics".into(),
        Msg::SkipToContent => "Skip to main content".into(),
        Msg::OpenTopicAction => "Open a topic".into(),
        Msg::OpenTopicDescription => {
            "Opens a new topic in this workspace. The form opens below.".into()
        }
        Msg::TopicTitleLabel => "Title".into(),
        Msg::TopicPurposeLabel => "Purpose".into(),
        Msg::OpenTopicSubmit => "Open topic".into(),
        Msg::OpenTopicClose => "Close the form".into(),
        Msg::OpenTopicWorking => "Opening the topic…".into(),
        Msg::OpenTopicUnknown => "We could not confirm whether the topic was opened. Open topic again sends the same request, so it is not opened twice.".into(),
        Msg::OpenTopicRejected(reason) => format!("The topic was not opened: {reason}").into(),
        Msg::YourTopicsHeading => "Your topics".into(),
        Msg::TopicsEmpty => "No topics yet. Open one to get started.".into(),
        Msg::TopicsLoadFailed => "Topics could not be loaded.".into(),
        Msg::TopicsLoading => "Loading topics…".into(),
        Msg::TopicVersion(version) => format!("Version {version}").into(),
        Msg::TopicUnavailableHeading => "Topic unavailable".into(),
        Msg::TopicUnavailableBody => "This topic could not be loaded.".into(),
        Msg::TopicAccessHint => {
            "If you believe you should have access, ask a workspace admin.".into()
        }
        Msg::TopicRefreshRetry => "Retry topic refresh".into(),
        Msg::RefusalGeneric => "This request was refused.".into(),
        Msg::LocaleCurrent => "Display language: English".into(),
        Msg::LocaleSwitchAction => "한국어로 보기".into(),
        Msg::AttentionCategoryExpertRequests => "Expert requests".into(),
        Msg::AttentionCategoryChanges => "Changes that affect you".into(),
        Msg::AttentionCategoryDissent => "Dissent and conditional premises".into(),
        Msg::AttentionImportanceHigh => "Important".into(),
        Msg::AttentionImportanceNormal => "Normal".into(),
        Msg::AttentionDeliveryImmediate => "Immediately".into(),
        Msg::AttentionDeliveryDaily => "Once a day".into(),
        Msg::AttentionSettings {
            expert_requests,
            changes,
        } => format!(
            "Notifications: Expert requests — {expert_requests} · Changes that affect you — {changes} · Dissent and conditional premises — Always immediately"
        )
        .into(),
        Msg::AttentionSummary {
            day,
            category,
            count,
        } => format!(
            "Daily summary for {day} UTC — {category}: {count} item(s) from that day still need your attention."
        )
        .into(),
        Msg::AttentionPremise {
            state,
            previous,
            condition,
        } => {
            let was = match previous {
                Some(previous) => format!(" (was {previous})"),
                None => String::new(),
            };
            let condition = condition.unwrap_or_else(|| "Unknown".to_owned());
            format!("Premise: {state}{was} · Condition: {condition}").into()
        }
        Msg::AttentionConditions(conditions) => {
            let conditions = if conditions.is_empty() {
                "None".to_owned()
            } else {
                conditions
            };
            format!("Conditions: {conditions}").into()
        }
        Msg::AttentionNewForYou { category, reason } => {
            format!("New for you: {category} — {reason}").into()
        }
        Msg::AttentionHeading => "Needs your attention".into(),
        Msg::AttentionIntro => "Only you can see this list. It shows what you can act on now. Marking an item as read does not remove it, and nothing here records understanding, stance or agreement.".into(),
        Msg::AttentionLoadFailed => "Attention items could not be loaded.".into(),
        Msg::AttentionRetry => "Retry attention items".into(),
        Msg::AttentionChangeHint => {
            "Change them under Sharing settings in any of your topics.".into()
        }
        Msg::AttentionNotificationSettingsLink => "Notification settings".into(),
        Msg::AttentionDailySummariesLabel => "Daily summaries".into(),
        Msg::AttentionNothing => "Nothing needs your attention right now.".into(),
        Msg::AttentionItemsLabel => "Attention items".into(),
        Msg::AttentionMarkAll => "Mark all as read".into(),
        Msg::AttentionLoading => "Loading attention items…".into(),
        Msg::AttentionMarked => "Marked as read.".into(),
        Msg::AttentionMarkFailed => "Could not mark as read. Try again.".into(),
        Msg::AttentionTopic(title) => format!("Topic: {title}").into(),
        Msg::AttentionReason(reason) => format!("Reason: {reason}").into(),
        Msg::AttentionImpact(impact) => format!("Impact: {impact}").into(),
        Msg::AttentionAction(action) => format!("Needed action: {action}").into(),
        Msg::AttentionSince(since) => format!("Since {since}").into(),
        Msg::AttentionRead => "Read".into(),
        Msg::AttentionUnread => "Unread".into(),
        Msg::AttentionMarkRead => "Mark as read".into(),
        Msg::NavLabel => "Workspace and topic".into(),
        Msg::NavWorkspaceGroup => "Workspace".into(),
        Msg::NavHome => "Home".into(),
        Msg::NavCurrentLocation => "Current location".into(),
        Msg::NavCurrentTopicGroup => "Current topic".into(),
        Msg::NavMainFlow => "Main flow".into(),
        Msg::NavOtherAreas => "Other areas".into(),
        Msg::AreaOverview => "Overview".into(),
        Msg::AreaEvidence => "Evidence and claims".into(),
        Msg::AreaUnderstanding => "Understanding and stance".into(),
        Msg::AreaDecision => "Decision".into(),
        Msg::AreaImpact => "Impact".into(),
        Msg::AreaArtifacts => "Artifacts".into(),
        Msg::AreaConcepts => "Concepts".into(),
        Msg::AreaClientRelay => "Client relay".into(),
        Msg::AreaSharingSettings => "Sharing settings".into(),
        Msg::IdentitySignedInAs(handle) => format!("Signed in as {handle}").into(),
        Msg::IdentitySignedIn => "Signed in".into(),
        Msg::SignOutAction => "Sign out".into(),
        Msg::NavOpen => "Open navigation".into(),
        Msg::PageTitleArea { area, topic } => format!("{area} · {topic} · IdeaPot").into(),
        Msg::PageTitleNotFound => "Page not found · IdeaPot".into(),
        Msg::NotFoundHeading => "Page not found".into(),
        Msg::NotFoundBody => "This address does not lead to a page in IdeaPot.".into(),
        Msg::GoHome => "Go to the home page".into(),
        Msg::ShellErrorHeading => "This screen could not be shown".into(),
        Msg::ShellErrorBody => {
            "Something unexpected stopped this screen. Try again, or go to the home page.".into()
        }
        Msg::ShellErrorRetry => "Try again".into(),
        Msg::ViewRefreshed => "View refreshed.".into(),
        Msg::NextStepHeading => "Next step".into(),
        Msg::NextStepNone => "No action is needed from you right now.".into(),
        Msg::OverviewGuidance => "This is guidance, not an order: you can use every area and every action you are allowed without following it.".into(),
        Msg::AttentionNoOther => "No other actions.".into(),
        Msg::ContextSummaryHeading => "Current context".into(),
        Msg::ContextSummaryNote => {
            "Deterministic summary of the content you can access; not AI-generated.".into()
        }
        Msg::ViewClaim(title) => format!("View claim: {title}").into(),
        Msg::InaccessibleEvidence(count) => format!(
            "{count} cited evidence item(s) you cannot access — a limit of independent review, not a rebuttal"
        )
        .into(),
        Msg::RelatedMembersHeading => "Related members".into(),
        Msg::RelatedMember { handle, reason } => format!("{handle}: {reason}").into(),
        Msg::ScopeObjectionLink => "Participation scope and objections".into(),
        Msg::AreaStatusHeading => "Areas".into(),
        Msg::AreaStatusEvidence {
            materials,
            claims,
            inaccessible,
        } => {
            if inaccessible == 0 {
                format!("{materials} materials · {claims} claims").into()
            } else {
                format!(
                    "{materials} materials · {claims} claims · {inaccessible} cited evidence items you cannot access"
                )
                .into()
            }
        }
        Msg::AreaOpen(area) => format!("Open {area}").into(),
        Msg::HeaderPurpose(purpose) => format!("Purpose: {purpose}").into(),
        Msg::HeaderVersions { purpose, topic } => {
            format!("Purpose v{purpose} · Topic v{topic}").into()
        }
        Msg::PurposeChanged { by, at, reason } => {
            format!("Changed by {by} at {at}: {reason}").into()
        }
        Msg::FreshnessCurrent => "Up to date".into(),
        Msg::FreshnessUpdating => "Updating…".into(),
        Msg::FreshnessNotCurrent => {
            "Not current: updates could not be loaded. Your current view has been kept.".into()
        }
        Msg::ReadAgain => "Read again".into(),
        Msg::ContentViewsLabel => "Content view".into(),
        Msg::ContentViewExploration => "Exploration view".into(),
        Msg::ContentViewOfficial => "Official view".into(),
        Msg::ViewSelected => "Selected".into(),
        Msg::TopicLoading => "Loading topic…".into(),
        Msg::TopicContentFailed => "This topic's content could not be loaded.".into(),
        Msg::ClaimsHeading => "Claims".into(),
        Msg::RecordClaimOpen => "Record a claim".into(),
        Msg::FormClose => "Close".into(),
        Msg::ClaimMeta {
            state,
            form,
            contributor,
        } => format!("{state} · {form} · Contributor: {contributor}").into(),
        Msg::ClaimNotAdopted => "Not adopted as true".into(),
        Msg::ClaimCondition(condition) => format!("Condition: {condition}").into(),
        Msg::ClaimScope(scope) => format!("Valid scope: {scope}").into(),
        Msg::ValueUnknown => "Unknown".into(),
        Msg::ClaimUntitled => "Claim".into(),
        Msg::CitationVersion { title, version } => format!("{title} v{version}").into(),
        Msg::CitationNow(version) => format!(" (now v{version})").into(),
        Msg::ClaimEvidenceChanged => {
            "Not current: cited evidence changed after this claim was recorded. Review needed."
                .into()
        }
        Msg::ReviewImpact => "Review the impact".into(),
        Msg::ClaimEvidenceUnavailable(count) => format!(
            "Evidence withdrawn/unavailable — {count} cited evidence item(s). Review needed."
        )
        .into(),
        Msg::PrivateRevision { previous, current } => format!(
            "Cited material revised: v{previous} → v{current} (your Only-me material) — review needed"
        )
        .into(),
        Msg::ClientStatementChanged => "Not current: a client statement this claim interprets was corrected, or the client later superseded it. Review needed.".into(),
        Msg::MeaningCorrected => "A concept meaning this claim is linked to was corrected.".into(),
        Msg::TeamInterpretationOf => {
            "Team interpretation (written by the team, not a client statement) of:".into()
        }
        Msg::StatementKindAnswerTo(question) => {
            format!("client answer to question {question}").into()
        }
        Msg::StatementKindAnswer => "client answer".into(),
        Msg::StatementKindOpinion => "client opinion".into(),
        Msg::CitedStatement(statement) => format!("Client statement {statement}").into(),
        Msg::CitedStatementKind { statement, kind } => {
            format!("Client statement {statement} ({kind})").into()
        }
        Msg::StatementCorrected {
            statement,
            now,
            cited,
        } => format!("Client statement {statement} (now wording v{now}; cited v{cited})").into(),
        Msg::StatementSuperseded { statement, head } => {
            format!("Client statement {statement} (superseded by statement {head})").into()
        }
        Msg::MeaningCorrection {
            concept,
            meaning,
            linked,
            current,
        } => format!("Concept {concept}, meaning {meaning}: linked v{linked} (now v{current})")
            .into(),
        Msg::OpenConceptLink => "Open concept".into(),
        Msg::ReviewHistory => "Review history".into(),
        Msg::ReviewEntry {
            previous,
            state,
            reviewer,
            at,
        } => {
            let previous = previous.unwrap_or_else(|| "Recorded".to_owned());
            format!("{previous} → {state} · {reviewer} · {at}").into()
        }
        Msg::ReviewResult(result) => match result {
            Some(result) => result.into(),
            None => "Unknown".into(),
        },
        Msg::ObjectionsHeading => "Objections".into(),
        Msg::ObjectionRaised { status, by, at } => {
            format!("{status} · Raised by {by} · {at}").into()
        }
        Msg::ObjectionTarget { title, version } => {
            format!("Target evidence: {title} v{version}").into()
        }
        Msg::ObjectionMaintained { member, at } => {
            format!("{member} maintained their position · {at}").into()
        }
        Msg::ObjectionResolved { status, by, at } => {
            format!("{status} · Resolved by {by} · {at}").into()
        }
        Msg::NoReasonRecorded => "No reason recorded".into(),
        Msg::ObjectionCorrected {
            previous,
            state,
            result,
        } => format!("Corrected after objection: {previous} → {state}; result {result}").into(),
        Msg::ViewPreviousState => "View previous state in review history".into(),
        Msg::RelationsHeading => "Directed relations".into(),
        Msg::InvariantsHeading => "Invariants".into(),
        Msg::InvariantSource(source) => format!("Source: {source}").into(),
        Msg::InvariantApplicability(applicability) => {
            format!("Applicability: {applicability}").into()
        }
        Msg::ChangeHistory => "Change history".into(),
        Msg::ChangeVersion(version) => format!("Version {version}").into(),
        Msg::ChangeStatement(statement) => format!("Statement: {statement}").into(),
        Msg::ChangeReason(reason) => format!("Reason: {reason}").into(),
        Msg::ChangedBy { who, at } => format!("Changed by {who} at {at}").into(),
        Msg::MaterialsHeading => "Materials".into(),
        Msg::ShareAction => "Share".into(),
        Msg::EmptyNone => "None yet".into(),
        Msg::EvidenceEmpty => "No evidence or claims yet.".into(),
        Msg::EvidenceReliedOn(count) => format!("Evidence and claims this relies on ({count})").into(),
        Msg::SummaryEmpty => "The summary has no judgments, conditions or disagreements yet.".into(),
        Msg::FormInvalid(count) => if count == 1 {
            "Not submitted: 1 field needs attention.".into()
        } else {
            format!("Not submitted: {count} fields need attention.").into()
        },
        Msg::FormRejected(text) => format!("Not committed: {}. Your inputs are retained.", text.strip_suffix('.').unwrap_or(&text)).into(),
        Msg::FormUnknown => "Outcome unknown: the result could not be confirmed. Your inputs are retained; submit again to confirm (the same request is reused).".into(),
        Msg::FormUnconfirmedEdited => "The earlier submission is not confirmed yet. Submit it unchanged to confirm it before changing anything.".into(),
        Msg::FormTopicUnavailable => "Topic unavailable".into(),
        Msg::FormChooseExplicitly => "Choose explicitly".into(),
        Msg::RecordClaimFormName => "Record claim".into(),
        Msg::RecordClaimSubmit => "Record claim".into(),
        Msg::RecordClaimWorking => "Recording…".into(),
        Msg::ClaimAudienceNote => "Your claim is visible to all topic members and recorded as your contribution.".into(),
        Msg::ClaimBodyLabel => "Claim body".into(),
        Msg::ClaimFormLabel => "Contribution form".into(),
        Msg::ClaimStateLabel => "Verification state".into(),
        Msg::ClaimFormClaim => "Claim".into(),
        Msg::ClaimFormOpinion => "Opinion".into(),
        Msg::ClaimFormInsight => "Insight".into(),
        Msg::ClaimStateVerified => "Verified fact".into(),
        Msg::ClaimStateConditional => "Conditional assumption".into(),
        Msg::ClaimStateIfPremise => "If premise".into(),
        Msg::ClaimStateUncertainty => "Uncertainty".into(),
        Msg::ClaimStateHint => "A conditional assumption needs its confirmation condition; a verified fact needs a review result and readable evidence.".into(),
        Msg::ClaimConditionLabel => "Confirmation condition".into(),
        Msg::ClaimReviewResultLabel => "Review result".into(),
        Msg::ClaimScopeLabel => "Valid scope".into(),
        Msg::ClaimEvidenceLegend => "Readable evidence".into(),
        Msg::ClaimCitationsLegend => "Client statements this claim interprets (optional)".into(),
        Msg::ClaimCitationsHelp => "Citing a client statement records this claim as the team's interpretation of what the client said. A citation is not evidence: a verified fact still needs readable evidence. The client's words on the client relay do not change.".into(),
        Msg::StatementChoice { statement, kind, date, recorder, version, superseded_by } => {
            let mut name = format!(
                "Client statement {statement} — {kind} · said on {date} · recorded by {recorder}"
            );
            if version > 1 {
                name.push_str(&format!(" · wording v{version}"));
            }
            if let Some(later) = superseded_by {
                name.push_str(&format!(" · superseded by statement {later}"));
            }
            name.into()
        }
        Msg::ClaimBodyRequired => "Claim body is required".into(),
        Msg::ClaimFormRequired => "Choose a contribution form".into(),
        Msg::ClaimStateRequired => "Choose a verification state".into(),
        Msg::ClaimConditionRequired => "A confirmation condition is required for a conditional assumption".into(),
        Msg::ClaimReviewResultRequired => "A review result is required for a verified fact".into(),
        Msg::ClaimEvidenceRequired => "A verified fact requires readable evidence".into(),
        Msg::ClaimTooManyCitations => "Cite at most 8 client statements.".into(),
        Msg::ClaimRecorded => "Claim recorded.".into(),
        Msg::ServerSentence(text) => text.into(),
        Msg::ReviewClaimOpen => "Review this claim".into(),
        Msg::RaiseObjectionOpen => "Raise an objection".into(),
        Msg::MaintainObjectionOpen => "Maintain this objection".into(),
        Msg::ResolveObjectionOpen => "Resolve this objection".into(),
        Msg::RevisePurposeOpen => "Revise the purpose".into(),
        Msg::ProposeInvariantOpen => "Propose an invariant".into(),
        Msg::ReviseInvariantOpen => "Revise this invariant".into(),
        Msg::RelateClaimsOpen => "Relate two claims".into(),
        Msg::ReviewClaimFormName => "Review claim".into(),
        Msg::ReviewClaimSubmit => "Review claim".into(),
        Msg::RaiseObjectionFormName => "Raise objection".into(),
        Msg::RaiseObjectionSubmit => "Raise objection".into(),
        Msg::MaintainObjectionFormName => "Maintain objection".into(),
        Msg::MaintainObjectionSubmit => "Maintain objection".into(),
        Msg::ResolveObjectionFormName => "Resolve objection".into(),
        Msg::ResolveObjectionSubmit => "Resolve objection".into(),
        Msg::RevisePurposeFormName => "Revise purpose".into(),
        Msg::RevisePurposeSubmit => "Revise purpose".into(),
        Msg::ProposeInvariantFormName => "Propose invariant".into(),
        Msg::ProposeInvariantSubmit => "Propose invariant".into(),
        Msg::ReviseInvariantFormName => "Revise invariant".into(),
        Msg::ReviseInvariantSubmit => "Revise invariant".into(),
        Msg::RelateClaimsFormName => "Relate claims".into(),
        Msg::RelateClaimsSubmit => "Relate claims".into(),
        Msg::FormSubmitting => "Submitting…".into(),
        Msg::OutcomeClaimReviewed => "Review recorded.".into(),
        Msg::OutcomeObjectionRaised => "Objection raised.".into(),
        Msg::OutcomePositionMaintained => "Position recorded.".into(),
        Msg::OutcomeResolutionRecorded => "Resolution recorded.".into(),
        Msg::OutcomePurposeRevised => "Purpose revised.".into(),
        Msg::OutcomeInvariantProposed => "Invariant proposed.".into(),
        Msg::OutcomeInvariantRevised => "Invariant revised.".into(),
        Msg::OutcomeRelationRecorded => "Relation recorded.".into(),
        Msg::ContributionAudienceNote => "Contributions are visible to all topic members.".into(),
        Msg::ObjectionAudienceNote => "Audience: Topic members. Your objection and reason are visible to all topic members, even when the target evidence is private.".into(),
        Msg::ObjectionTargetClaim { body, version } => format!("Target claim: {body} · version {version}").into(),
        Msg::PositionAudienceNote => "Audience: Topic members. Records an explicit action, not team consensus.".into(),
        Msg::KnownReasonHelp => "Known reason is optional; unknown motives are never inferred.".into(),
        Msg::AcceptanceHelp => "Acceptance requires evidence that every topic member can see and a review result. It corrects the claim's review state, not its text.".into(),
        Msg::RelationDirectionHelp => "Direction: From claim depends on or disputes To claim. All disputes remain unresolved.".into(),
        Msg::ReviewEvidenceHelp => "Current readable citations start selected. Unchecking removes those citations; unconfirmed, withdrawn or unavailable material is not carried forward; existing citations you cannot access are kept.".into(),
        Msg::ReviewCitationsHelp => "Current citations start selected. Unchecking removes a citation; the client statement itself does not change.".into(),
        Msg::PurposeLabel => "Purpose".into(),
        Msg::ChangeReasonLabel => "Change reason".into(),
        Msg::InvariantStatementLabel => "Statement".into(),
        Msg::InvariantSourceLabel => "Source".into(),
        Msg::InvariantApplicabilityLabel => "Applicability".into(),
        Msg::ObjectionTargetLabel => "Target cited evidence".into(),
        Msg::ObjectionTargetClaimOnly => "Claim only (no citation target)".into(),
        Msg::ObjectionReasonLabel => "Reason".into(),
        Msg::KnownReasonLabel => "Known reason".into(),
        Msg::ResolutionLabel => "Resolution".into(),
        Msg::ResolutionAccepted => "Accepted".into(),
        Msg::ResolutionUnresolved => "Unresolved".into(),
        Msg::ResolutionRejected => "Rejected".into(),
        Msg::FromClaimLabel => "From claim".into(),
        Msg::RelationKindLabel => "Relation kind".into(),
        Msg::ToClaimLabel => "To claim".into(),
        Msg::RelationDependsOn => "Depends on".into(),
        Msg::RelationDisputes => "Disputes".into(),
        Msg::ReviewResultRequired => "A review result is required".into(),
        Msg::ObjectionReasonRequired => "An objection reason is required".into(),
        Msg::ResolutionRequired => "Choose an objection resolution".into(),
        Msg::AcceptanceEvidenceRequired => "Accepting an objection requires readable evidence".into(),
        Msg::PurposeRequired => "Purpose is required".into(),
        Msg::ChangeReasonRequired => "A change reason is required".into(),
        Msg::InvariantStatementRequired => "Invariant statement is required".into(),
        Msg::InvariantSourceRequired => "Invariant source is required".into(),
        Msg::InvariantApplicabilityRequired => "Invariant applicability is required".into(),
        Msg::ClaimChoiceRequired => "Choose a claim.".into(),
        Msg::RelationKindRequired => "Choose a relation kind".into(),
        Msg::SelfRelation => "a claim cannot relate to itself".into(),
        // <12.15>
        Msg::FormUploadUnavailable => "Not committed: the original could not be uploaded. Your inputs are retained; submit again to upload it again.".into(),
        Msg::AudienceTopicMembers => "Topic members".into(),
        Msg::AudienceOnlyMe => "Only me".into(),
        Msg::ChannelMarkdown => "Markdown".into(),
        Msg::ChannelPdf => "PDF".into(),
        Msg::ChannelDocx => "DOCX".into(),
        Msg::ChannelImage => "Image".into(),
        Msg::ChannelOffline => "Offline record".into(),
        Msg::ChannelOnline => "Online material".into(),
        Msg::MaterialMeta { contributor, version, at, audience } => format!("{contributor} · Version {version} · {at} · {audience}").into(),
        Msg::ChannelLine { channel } => format!("Channel: {channel}").into(),
        Msg::StateLabel => "State:".into(),
        Msg::StateAvailable => "Available".into(),
        Msg::StateWithdrawn => "Withdrawn".into(),
        Msg::StateLocationUnavailable => "Original location unavailable".into(),
        Msg::StateUnconfirmed => "Unconfirmed".into(),
        Msg::WithdrawnBy { who, at, reason } => format!("Withdrawn by {who} on {at}: {reason}").into(),
        Msg::LocationUnavailableBy { who, at, reason } => format!("Original location unavailable (reported by {who} on {at}): {reason}").into(),
        Msg::OnlineSourceLabel => "Online source".into(),
        Msg::OnlineSourceLine { source } => format!("Source: {source}").into(),
        Msg::OnlineBoundaryLine { boundary } => format!("Source boundary: {boundary}").into(),
        Msg::OnlineCollectedLine { at } => format!("Collected at: {at}").into(),
        Msg::OnlineVersionKindLine { kind } => format!("Version kind: {kind}").into(),
        Msg::OnlineStoredShaLine { prefix } => format!("Stored copy SHA-256: {prefix}…").into(),
        Msg::OnlineUnconfirmedLine { issue } => format!("Unconfirmed: {issue}").into(),
        Msg::OnlineNeverOffered => "Never offered as evidence or AI context.".into(),
        Msg::ImportAgainAction => "Import again".into(),
        Msg::FetchingAction => "Fetching…".into(),
        Msg::ImportUnknown => "Outcome unknown: the import may have been recorded.".into(),
        Msg::ImportRecoveryReason => "Retry sends the same request again; nothing is imported twice.".into(),
        Msg::ImportRecoveryAction => "Retry importing the online material".into(),
        Msg::RetryingAction => "Retrying…".into(),
        Msg::OriginalAndExtractionGroup => "Original and extraction".into(),
        Msg::OriginalAndInterpretationGroup => "Original and interpretation".into(),
        Msg::OriginalHeading => "Original".into(),
        Msg::OpenOriginalLink => "Open original".into(),
        Msg::ExtractionHeading => "Extraction".into(),
        Msg::InterpretationLabel => "Interpretation".into(),
        Msg::ExtractionReasonLine { reason } => format!("Extraction reason: {reason}").into(),
        Msg::OpenToReadInterpretation => "Open material to read the interpretation and its position.".into(),
        Msg::OpenToReadExtraction => "Open material to read the extracted text.".into(),
        Msg::NoExtractedText => "No extracted text.".into(),
        Msg::OfflineKindLine { kind } => format!("Kind: {kind}").into(),
        Msg::OfflineRecorderLine { recorder } => format!("Recorder: {recorder}").into(),
        Msg::OfflineKnownTimeLine { time } => format!("Known time: {time}").into(),
        Msg::OfflineContextLine { context } => format!("Participation context: {context}").into(),
        Msg::OpenToReadRecord => "Open material to read the record.".into(),
        Msg::OriginalLocationLine { value } => format!("Original location: {value}").into(),
        Msg::OriginalVersionLine { value } => format!("Original version: {value}").into(),
        Msg::AuthoredOnLine { value } => format!("Authored on: {value}").into(),
        Msg::DigestLine { prefix } => format!("Digest: {prefix}…").into(),
        Msg::SizeLine { bytes } => format!("Size: {bytes} bytes").into(),
        Msg::LinkedClaimsHeading => "Claims citing this material".into(),
        Msg::PermissionHeading => "Access and effect".into(),
        Msg::PermissionWho => "Who can open it".into(),
        Msg::PermissionEffect => "Evidence and AI context".into(),
        Msg::PermissionDefault => "Default".into(),
        Msg::PermissionChoice => "Your choice".into(),
        Msg::PermissionTopicMembers => "Every topic member can open it.".into(),
        Msg::PermissionOnlyMe => "Only you can open it, and anyone you explicitly share it with.".into(),
        Msg::PermissionOnline => "Only you can open it; online material cannot be shared yet.".into(),
        Msg::PermissionEvidenceAndAi => "Can be cited as evidence and offered as AI context.".into(),
        Msg::PermissionEvidenceNoAi => "Can be cited as evidence; never sent to the AI.".into(),
        Msg::PermissionExcluded => "Not offered as evidence or AI context.".into(),
        Msg::PermissionShareNote => "Sharing shows the recipients and their permission before anything is shared.".into(),
        Msg::PermissionDefaultNote => "A default applies only to new materials; it never reveals earlier ones.".into(),
        Msg::OpenMaterialAction => "Open material".into(),
        Msg::CloseMaterialAction => "Close material".into(),
        Msg::LoadingMaterial => "Loading material…".into(),
        Msg::MaterialUnavailable => "Material unavailable".into(),
        Msg::ShowingVersionCurrent { version } => format!("Showing version {version} (current).").into(),
        Msg::ShowingVersionOther { shown, current } => format!("Showing version {shown}; the current version is {current}.").into(),
        Msg::StoredCopyHeading => "Stored copy".into(),
        Msg::ImagePositionLine { position } => format!("Position: {position}").into(),
        Msg::VersionHistoryHeading => "Version history".into(),
        Msg::VersionLine { version, by, at } => format!("Version {version} · {by} · {at}").into(),
        Msg::VersionReasonLine { reason } => format!("Reason: {reason}").into(),
        Msg::VersionExtractionLine { extraction } => format!("Extraction: {extraction}").into(),
        Msg::VersionExtractionReasonLine { extraction, reason } => format!("Extraction: {extraction} · {reason}").into(),
        Msg::OpenOriginalVersion { version } => format!("Open original version {version}").into(),
        Msg::OpenVersionAction { version } => format!("Open version {version}").into(),
        Msg::OfflineQuoteLabel => "Direct quote".into(),
        Msg::OfflineInterpretationLabel => "Recorder interpretation".into(),
        Msg::OfflineMissingReasonLabel => "Reason no record exists".into(),
        Msg::RegisterMaterialOpen => "Register a material".into(),
        Msg::RegisterVersionOpen => "Register a new version".into(),
        Msg::WithdrawMaterialOpen => "Withdraw this material".into(),
        Msg::ReportLocationOpen => "Report the original location unavailable".into(),
        Msg::RegisterMaterialFormName => "Register material".into(),
        Msg::RegisterMaterialSubmit => "Register material".into(),
        Msg::RegisterVersionFormName => "Register new version".into(),
        Msg::RegisterVersionSubmit => "Register new version".into(),
        Msg::WithdrawMaterialFormName => "Withdraw material".into(),
        Msg::WithdrawMaterialSubmit => "Withdraw material".into(),
        Msg::ReportLocationFormName => "Report original location unavailable".into(),
        Msg::ReportLocationSubmit => "Report original location unavailable".into(),
        Msg::OutcomeMaterialRegistered => "Material registered.".into(),
        Msg::OutcomeVersionRegistered => "New version registered.".into(),
        Msg::OutcomeMaterialWithdrawn => "Material withdrawn.".into(),
        Msg::OutcomeLocationReported => "Original location reported unavailable.".into(),
        Msg::OutcomeOnlineRegistered => "Online material registered.".into(),
        Msg::MaterialAudienceNote => "Contributions are visible to all topic members. Material visibility follows your explicit Audience selection.".into(),
        Msg::MaterialInputLegend => "Material input".into(),
        Msg::InputFile => "File".into(),
        Msg::MaterialTitleLabel => "Material title".into(),
        Msg::AudienceLabel => "Audience".into(),
        Msg::OriginalLocationLabel => "Original location".into(),
        Msg::OriginalVersionLabel => "Original version".into(),
        Msg::AuthoredOnLabel => "Authored on (UTC date)".into(),
        Msg::MaterialFileLabel => "Material file".into(),
        Msg::MarkdownFileLabel => "Markdown file".into(),
        Msg::ReasonLabel => "Reason".into(),
        Msg::VersionReasonLabel => "Reason for new version".into(),
        Msg::PositionLabel => "Position in image".into(),
        Msg::OfflineKindLabel => "Offline record kind".into(),
        Msg::ParticipationContextLabel => "Participation context".into(),
        Msg::OfflineKindRecord => "Direct record".into(),
        Msg::OfflineKindExplanation => "Recorder explanation".into(),
        Msg::OfflineKindMissing => "Missing record".into(),
        Msg::OfflineNote => "An offline record is a meeting or paper record you hold, entered as text. It takes no file: register a scan or file of it separately. You are recorded as its recorder; Authored on is its known time, or blank for Unknown. A direct record with its quote can be cited as evidence. A recorder explanation or a missing record is recorded but never offered as evidence or AI context. Offline records are not revised: register a new record instead.".into(),
        Msg::OfflineContextHelp => "Who took part and in which role, for example \"Mina (chair), Joon (note-taker)\".".into(),
        Msg::OfflineRecordHelp => "The direct quote is the record's own words. The recorder interpretation is optional and is shown apart from the quote.".into(),
        Msg::OfflineExplanationHelp => "Without a direct quote, the explanation is shown as not verified.".into(),
        Msg::OfflineMissingHelp => "Nothing is reconstructed: the record is shown as missing and is not evidence.".into(),
        Msg::ImageHelp => "You enter the interpretation and where in the image it applies. It is never verified: it is recorded as unconfirmed and is not offered as evidence or AI context. Describe the position in free text, for example \"top-right sign\".".into(),
        Msg::OriginalNoteDocument => "The original is uploaded when you submit; its text is then extracted with page or paragraph markers, and an unclear extraction stays unconfirmed and is not offered as evidence.".into(),
        Msg::OriginalNoteImage => "The original is uploaded when you submit; no text is extracted from it. Your interpretation and its position are recorded as unconfirmed and are not offered as evidence or AI context.".into(),
        Msg::OriginalSelected { label, filename, bytes, note } => format!("{label} original: {filename} · {bytes} bytes. {note}").into(),
        Msg::ReadingFile => "Reading file…".into(),
        Msg::MarkdownPreviewHeading => "Original Markdown preview".into(),
        Msg::ChooseRegistrationFile => "Choose a non-empty UTF-8 .md file, a .pdf or .docx file, or a .png, .jpg or .webp image.".into(),
        Msg::OnlyRegistrationFiles => "Only .md, .pdf, .docx, .png, .jpg or .webp files are supported.".into(),
        Msg::ChooseMarkdownFile => "Choose a non-empty UTF-8 .md file.".into(),
        Msg::OnlyMarkdownFiles => "Only .md files are supported.".into(),
        Msg::ChoosePdf => "Choose a .pdf file.".into(),
        Msg::ChooseDocx => "Choose a .docx file.".into(),
        Msg::ChooseImage => "Choose a .png, .jpg or .webp file.".into(),
        Msg::OnlyPdf => "Only .pdf files are supported.".into(),
        Msg::OnlyDocx => "Only .docx files are supported.".into(),
        Msg::OnlyImage => "Only .png, .jpg or .webp files are supported.".into(),
        Msg::MismatchPdf => "The file is not a PDF.".into(),
        Msg::MismatchDocx => "The file is not a DOCX.".into(),
        Msg::MismatchImage => "The file is not a PNG, JPEG or WebP image.".into(),
        Msg::FileUnreadable => "The file could not be read.".into(),
        Msg::FileNotUtf8 => "The file must be valid UTF-8.".into(),
        Msg::MarkdownEmpty => "The Markdown file must not be empty.".into(),
        Msg::MaterialTitleRequired => "Material title is required".into(),
        Msg::AudienceRequired => "Choose who can access this material".into(),
        Msg::InterpretationRequired => "Enter the interpretation and its position in the image".into(),
        Msg::OfflineKindRequired => "Choose the kind of offline record".into(),
        Msg::ContextRequired => "Enter who took part and in which role".into(),
        Msg::QuoteRequired => "Enter the direct quote of the record".into(),
        Msg::RecorderInterpretationRequired => "Enter the recorder's interpretation".into(),
        Msg::MissingReasonRequired => "Enter why no record exists".into(),
        Msg::VersionReasonRequired => "Reason for new version is required".into(),
        Msg::MaterialReasonRequired => "A reason is required".into(),
        Msg::AuthoredOnInvalid => "Authored on must be a calendar date, or blank for Unknown.".into(),
        Msg::SourceTopicDefault => "Topic default".into(),
        Msg::SourceWorkspaceDefault => "Workspace default".into(),
        Msg::DefaultSourceLine { audience, source } => format!("Default: {audience} · {source}. You can change this selection.").into(),
        Msg::DefaultNone => "No sharing default is set. Choose explicitly.".into(),
        Msg::DefaultLoading => "Loading sharing default…".into(),
        Msg::DefaultFailed => "Sharing defaults could not be loaded. Choose visibility explicitly.".into(),
        Msg::OnlineNotice => "Online material is fetched from an allowed source when you preview it and again when you register it. Only you can see it. It cannot be shared yet and is never sent to the AI.".into(),
        Msg::OnlineNoSources => "No online sources are configured for this deployment.".into(),
        Msg::OnlineStoredNote => "What will be stored: the address, the source, the collection time, the version and the text copy below.".into(),
        Msg::OnlineUnconfirmedNote => "What will be stored: the address, the source, the collection time and this reason. The material is marked unconfirmed and is never offered as evidence or AI context.".into(),
        Msg::OnlinePreviewUnknown => "The preview could not be completed. Try again.".into(),
        Msg::OnlineSourcesLoading => "Loading online sources…".into(),
        Msg::OnlineSourcesFailed => "Online sources could not be loaded.".into(),
        Msg::OnlineAllowedPrefix { origins } => format!("Allowed addresses start with: {origins}").into(),
        Msg::OnlineAddressLabel => "Address".into(),
        Msg::PreviewOnlineAction => "Preview online material".into(),
        Msg::PreviewHeading => "Preview".into(),
        Msg::OnlineAddressLine { address } => format!("Address: {address}").into(),
        Msg::OnlineFetchedFromLine { address } => format!("Fetched from: {address}").into(),
        Msg::OnlineVersionEtagLine { kind, etag } => format!("Version: {kind} {etag}").into(),
        Msg::OnlineVersionKindOnlyLine { kind } => format!("Version: {kind}").into(),
        Msg::OnlineShaLine { sha } => format!("SHA-256: {sha}").into(),
        Msg::OnlineFormatLine { format, bytes, chars } => format!("Format: {format} · {bytes} bytes · {chars} characters").into(),
        Msg::OnlineCouldNotFetch { reason } => format!("Could not fetch: {reason}.").into(),
        Msg::RegisterOnlineAction => "Register online material".into(),
        Msg::RegisterUnconfirmedAction => "Register as unconfirmed".into(),
        Msg::OnlineChooseSource => "Choose an online source.".into(),
        Msg::OnlineAddressEmpty => "Enter the address of the document.".into(),
        Msg::OnlineAddressControl => "Remove control characters from the address.".into(),
        Msg::OnlineAddressTooLong => "The address is too long (2048 characters at most).".into(),
        Msg::OnlineTitleEmpty => "Enter a material title.".into(),
        Msg::OnlineTitleControl => "Remove control characters from the material title.".into(),
        Msg::OnlineTitleTooLong => "The material title is too long (200 characters at most).".into(),
        Msg::OnlineImported { version } => format!("Imported as version {version}.").into(),
        Msg::OnlineStillUnconfirmed { reason } => format!("Still unconfirmed: {reason}. Nothing was changed.").into(),
        Msg::PermissionSharedWithYou => "Shared with you. Only the person who registered it and the people they chose can open it.".into(),
        // </12.15>
    }
}
