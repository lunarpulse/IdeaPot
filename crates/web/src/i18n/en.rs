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
        Msg::FormRejected(text) => format!("Not committed: {text}. Your inputs are retained.").into(),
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
    }
}
