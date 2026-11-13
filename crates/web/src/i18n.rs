//! UI text catalog. Every sentence a migrated module shows is a [`Msg`]; each
//! locale file maps every `Msg` with a wildcard-free `match`, so a key without
//! a Korean value does not compile. The locale only selects text: it never
//! reaches server functions, DTO content, authorization or context versions.

use std::borrow::Cow;

use dioxus::prelude::*;
pub(crate) use ideapot_wire::UiLocale;

mod en;
mod ko;

/// One catalog sentence. Names follow `<area><element><role>`; arguments are
/// typed values (numbers, user content, sentences the server composed) and are
/// never translated here.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Msg {
    ProductName,
    PageTitleSignIn,
    PageTitleTopics,
    SignInHeading,
    SignInInvalid,
    AccountHandleLabel,
    PasswordLabel,
    SignInAction,
    HomeHeading,
    SkipToContent,
    OpenTopicAction,
    OpenTopicDescription,
    TopicTitleLabel,
    TopicPurposeLabel,
    OpenTopicSubmit,
    OpenTopicClose,
    OpenTopicWorking,
    OpenTopicUnknown,
    OpenTopicRejected(String),
    YourTopicsHeading,
    TopicsEmpty,
    TopicsLoadFailed,
    TopicsLoading,
    TopicVersion(u64),
    TopicUnavailableHeading,
    TopicUnavailableBody,
    TopicAccessHint,
    TopicRefreshRetry,
    RefusalGeneric,
    LocaleCurrent,
    LocaleSwitchAction,
    AttentionCategoryExpertRequests,
    AttentionCategoryChanges,
    AttentionCategoryDissent,
    AttentionImportanceHigh,
    AttentionImportanceNormal,
    AttentionDeliveryImmediate,
    AttentionDeliveryDaily,
    AttentionSettings {
        expert_requests: String,
        changes: String,
    },
    AttentionSummary {
        day: String,
        category: String,
        count: u32,
    },
    AttentionPremise {
        state: String,
        previous: Option<String>,
        condition: Option<String>,
    },
    AttentionConditions(String),
    AttentionNewForYou {
        category: String,
        reason: String,
    },
    AttentionHeading,
    AttentionIntro,
    AttentionLoadFailed,
    AttentionRetry,
    AttentionChangeHint,
    AttentionNotificationSettingsLink,
    AttentionDailySummariesLabel,
    AttentionNothing,
    AttentionItemsLabel,
    AttentionMarkAll,
    AttentionLoading,
    AttentionMarked,
    AttentionMarkFailed,
    AttentionTopic(String),
    AttentionReason(String),
    AttentionImpact(String),
    AttentionAction(String),
    AttentionSince(String),
    AttentionRead,
    AttentionUnread,
    AttentionMarkRead,
    NavLabel,
    NavWorkspaceGroup,
    NavHome,
    NavCurrentLocation,
    NavCurrentTopicGroup,
    NavMainFlow,
    NavOtherAreas,
    AreaOverview,
    AreaEvidence,
    AreaUnderstanding,
    AreaDecision,
    AreaImpact,
    AreaArtifacts,
    AreaConcepts,
    AreaClientRelay,
    AreaSharingSettings,
    IdentitySignedInAs(String),
    IdentitySignedIn,
    SignOutAction,
    NavOpen,
    PageTitleArea {
        area: String,
        topic: String,
    },
    PageTitleNotFound,
    NotFoundHeading,
    NotFoundBody,
    GoHome,
    ShellErrorHeading,
    ShellErrorBody,
    ShellErrorRetry,
    ViewRefreshed,
    NextStepHeading,
    NextStepNone,
    OverviewGuidance,
    AttentionNoOther,
    ContextSummaryHeading,
    ContextSummaryNote,
    ViewClaim(String),
    InaccessibleEvidence(u32),
    RelatedMembersHeading,
    RelatedMember {
        handle: String,
        reason: String,
    },
    ScopeObjectionLink,
    AreaStatusHeading,
    /// The access-limit clause is left out when `inaccessible` is 0.
    AreaStatusEvidence {
        materials: usize,
        claims: usize,
        inaccessible: u32,
    },
    AreaOpen(String),
    HeaderPurpose(String),
    HeaderVersions {
        purpose: u64,
        topic: u64,
    },
    PurposeChanged {
        by: String,
        at: String,
        reason: String,
    },
    FreshnessCurrent,
    FreshnessUpdating,
    FreshnessNotCurrent,
    ReadAgain,
    ContentViewsLabel,
    ContentViewExploration,
    ContentViewOfficial,
    ViewSelected,
    TopicLoading,
    TopicContentFailed,
    ClaimsHeading,
    RecordClaimOpen,
    FormClose,
    ClaimMeta {
        state: String,
        form: String,
        contributor: String,
    },
    ClaimNotAdopted,
    ClaimCondition(String),
    ClaimScope(String),
    ValueUnknown,
    ClaimUntitled,
    CitationVersion {
        title: String,
        version: u64,
    },
    CitationNow(u64),
    ClaimEvidenceChanged,
    ReviewImpact,
    ClaimEvidenceUnavailable(u32),
    PrivateRevision {
        previous: u64,
        current: u64,
    },
    ClientStatementChanged,
    MeaningCorrected,
    TeamInterpretationOf,
    StatementKindAnswerTo(u64),
    StatementKindAnswer,
    StatementKindOpinion,
    CitedStatement(u64),
    /// `kind` is one of the `StatementKind*` sentences.
    CitedStatementKind {
        statement: u64,
        kind: String,
    },
    StatementCorrected {
        statement: u64,
        now: u64,
        cited: u64,
    },
    StatementSuperseded {
        statement: u64,
        head: u64,
    },
    MeaningCorrection {
        concept: u64,
        meaning: u64,
        linked: u64,
        current: u64,
    },
    OpenConceptLink,
    ReviewHistory,
    /// `previous` absent: the claim's first review, from its recorded state.
    ReviewEntry {
        previous: Option<String>,
        state: String,
        reviewer: String,
        at: String,
    },
    /// The recorded result, or `Unknown` when none was recorded.
    ReviewResult(Option<String>),
    ObjectionsHeading,
    ObjectionRaised {
        status: String,
        by: String,
        at: String,
    },
    ObjectionTarget {
        title: String,
        version: u64,
    },
    ObjectionMaintained {
        member: String,
        at: String,
    },
    ObjectionResolved {
        status: String,
        by: String,
        at: String,
    },
    NoReasonRecorded,
    ObjectionCorrected {
        previous: String,
        state: String,
        result: String,
    },
    ViewPreviousState,
    RelationsHeading,
    InvariantsHeading,
    InvariantSource(String),
    InvariantApplicability(String),
    ChangeHistory,
    ChangeVersion(u64),
    ChangeStatement(String),
    ChangeReason(String),
    ChangedBy {
        who: String,
        at: String,
    },
    MaterialsHeading,
    ShareAction,
    EmptyNone,
    EvidenceEmpty,
    EvidenceReliedOn(usize),
    /// The summary has nothing between the purpose and the next actions
    /// although the topic holds records (materials alone are not summarized).
    SummaryEmpty,
    FormInvalid(usize),
    FormRejected(String),
    FormUnknown,
    FormUnconfirmedEdited,
    FormTopicUnavailable,
    FormChooseExplicitly,
    RecordClaimFormName,
    RecordClaimSubmit,
    RecordClaimWorking,
    ClaimAudienceNote,
    ClaimBodyLabel,
    ClaimFormLabel,
    ClaimStateLabel,
    ClaimFormClaim,
    ClaimFormOpinion,
    ClaimFormInsight,
    ClaimStateVerified,
    ClaimStateConditional,
    ClaimStateIfPremise,
    ClaimStateUncertainty,
    ClaimStateHint,
    ClaimConditionLabel,
    ClaimReviewResultLabel,
    ClaimScopeLabel,
    ClaimEvidenceLegend,
    ClaimCitationsLegend,
    ClaimCitationsHelp,
    StatementChoice {
        statement: u64,
        /// One of the `StatementKind*` sentences.
        kind: String,
        date: String,
        recorder: String,
        version: u64,
        superseded_by: Option<u64>,
    },
    ClaimBodyRequired,
    ClaimFormRequired,
    ClaimStateRequired,
    ClaimConditionRequired,
    ClaimReviewResultRequired,
    ClaimEvidenceRequired,
    ClaimTooManyCitations,
    ClaimRecorded,
    /// A sentence in the server's own wording, shown as it came (never
    /// translated here).
    ServerSentence(String),
    ReviewClaimOpen,
    RaiseObjectionOpen,
    MaintainObjectionOpen,
    ResolveObjectionOpen,
    RevisePurposeOpen,
    ProposeInvariantOpen,
    ReviseInvariantOpen,
    RelateClaimsOpen,
    ReviewClaimFormName,
    ReviewClaimSubmit,
    RaiseObjectionFormName,
    RaiseObjectionSubmit,
    MaintainObjectionFormName,
    MaintainObjectionSubmit,
    ResolveObjectionFormName,
    ResolveObjectionSubmit,
    RevisePurposeFormName,
    RevisePurposeSubmit,
    ProposeInvariantFormName,
    ProposeInvariantSubmit,
    ReviseInvariantFormName,
    ReviseInvariantSubmit,
    RelateClaimsFormName,
    RelateClaimsSubmit,
    FormSubmitting,
    OutcomeClaimReviewed,
    OutcomeObjectionRaised,
    OutcomePositionMaintained,
    OutcomeResolutionRecorded,
    OutcomePurposeRevised,
    OutcomeInvariantProposed,
    OutcomeInvariantRevised,
    OutcomeRelationRecorded,
    ContributionAudienceNote,
    ObjectionAudienceNote,
    ObjectionTargetClaim {
        body: String,
        version: u64,
    },
    PositionAudienceNote,
    KnownReasonHelp,
    AcceptanceHelp,
    RelationDirectionHelp,
    ReviewEvidenceHelp,
    ReviewCitationsHelp,
    PurposeLabel,
    ChangeReasonLabel,
    InvariantStatementLabel,
    InvariantSourceLabel,
    InvariantApplicabilityLabel,
    ObjectionTargetLabel,
    ObjectionTargetClaimOnly,
    ObjectionReasonLabel,
    KnownReasonLabel,
    ResolutionLabel,
    ResolutionAccepted,
    ResolutionUnresolved,
    ResolutionRejected,
    FromClaimLabel,
    RelationKindLabel,
    ToClaimLabel,
    RelationDependsOn,
    RelationDisputes,
    ReviewResultRequired,
    ObjectionReasonRequired,
    ResolutionRequired,
    AcceptanceEvidenceRequired,
    PurposeRequired,
    ChangeReasonRequired,
    InvariantStatementRequired,
    InvariantSourceRequired,
    InvariantApplicabilityRequired,
    ClaimChoiceRequired,
    RelationKindRequired,
    SelfRelation,
}

impl Msg {
    /// One value per variant (arguments empty). Tests walk it; `example_index`
    /// has no wildcard arm, so a new variant must be given an index here.
    #[cfg(test)]
    pub(crate) const EXAMPLES: &'static [Msg] = &[
        Msg::ProductName,
        Msg::PageTitleSignIn,
        Msg::PageTitleTopics,
        Msg::SignInHeading,
        Msg::SignInInvalid,
        Msg::AccountHandleLabel,
        Msg::PasswordLabel,
        Msg::SignInAction,
        Msg::HomeHeading,
        Msg::SkipToContent,
        Msg::OpenTopicAction,
        Msg::OpenTopicDescription,
        Msg::TopicTitleLabel,
        Msg::TopicPurposeLabel,
        Msg::OpenTopicSubmit,
        Msg::OpenTopicClose,
        Msg::OpenTopicWorking,
        Msg::OpenTopicUnknown,
        Msg::OpenTopicRejected(String::new()),
        Msg::YourTopicsHeading,
        Msg::TopicsEmpty,
        Msg::TopicsLoadFailed,
        Msg::TopicsLoading,
        Msg::TopicVersion(0),
        Msg::TopicUnavailableHeading,
        Msg::TopicUnavailableBody,
        Msg::TopicAccessHint,
        Msg::TopicRefreshRetry,
        Msg::RefusalGeneric,
        Msg::LocaleCurrent,
        Msg::LocaleSwitchAction,
        Msg::AttentionCategoryExpertRequests,
        Msg::AttentionCategoryChanges,
        Msg::AttentionCategoryDissent,
        Msg::AttentionImportanceHigh,
        Msg::AttentionImportanceNormal,
        Msg::AttentionDeliveryImmediate,
        Msg::AttentionDeliveryDaily,
        Msg::AttentionSettings {
            expert_requests: String::new(),
            changes: String::new(),
        },
        Msg::AttentionSummary {
            day: String::new(),
            category: String::new(),
            count: 0,
        },
        Msg::AttentionPremise {
            state: String::new(),
            previous: None,
            condition: None,
        },
        Msg::AttentionConditions(String::new()),
        Msg::AttentionNewForYou {
            category: String::new(),
            reason: String::new(),
        },
        Msg::AttentionHeading,
        Msg::AttentionIntro,
        Msg::AttentionLoadFailed,
        Msg::AttentionRetry,
        Msg::AttentionChangeHint,
        Msg::AttentionNotificationSettingsLink,
        Msg::AttentionDailySummariesLabel,
        Msg::AttentionNothing,
        Msg::AttentionItemsLabel,
        Msg::AttentionMarkAll,
        Msg::AttentionLoading,
        Msg::AttentionMarked,
        Msg::AttentionMarkFailed,
        Msg::AttentionTopic(String::new()),
        Msg::AttentionReason(String::new()),
        Msg::AttentionImpact(String::new()),
        Msg::AttentionAction(String::new()),
        Msg::AttentionSince(String::new()),
        Msg::AttentionRead,
        Msg::AttentionUnread,
        Msg::AttentionMarkRead,
        Msg::NavLabel,
        Msg::NavWorkspaceGroup,
        Msg::NavHome,
        Msg::NavCurrentLocation,
        Msg::NavCurrentTopicGroup,
        Msg::NavMainFlow,
        Msg::NavOtherAreas,
        Msg::AreaOverview,
        Msg::AreaEvidence,
        Msg::AreaUnderstanding,
        Msg::AreaDecision,
        Msg::AreaImpact,
        Msg::AreaArtifacts,
        Msg::AreaConcepts,
        Msg::AreaClientRelay,
        Msg::AreaSharingSettings,
        Msg::IdentitySignedInAs(String::new()),
        Msg::IdentitySignedIn,
        Msg::SignOutAction,
        Msg::NavOpen,
        Msg::PageTitleArea {
            area: String::new(),
            topic: String::new(),
        },
        Msg::PageTitleNotFound,
        Msg::NotFoundHeading,
        Msg::NotFoundBody,
        Msg::GoHome,
        Msg::ShellErrorHeading,
        Msg::ShellErrorBody,
        Msg::ShellErrorRetry,
        Msg::ViewRefreshed,
        Msg::NextStepHeading,
        Msg::NextStepNone,
        Msg::OverviewGuidance,
        Msg::AttentionNoOther,
        Msg::ContextSummaryHeading,
        Msg::ContextSummaryNote,
        Msg::ViewClaim(String::new()),
        Msg::InaccessibleEvidence(0),
        Msg::RelatedMembersHeading,
        Msg::RelatedMember {
            handle: String::new(),
            reason: String::new(),
        },
        Msg::ScopeObjectionLink,
        Msg::AreaStatusHeading,
        Msg::AreaStatusEvidence {
            materials: 0,
            claims: 0,
            inaccessible: 0,
        },
        Msg::AreaOpen(String::new()),
        Msg::HeaderPurpose(String::new()),
        Msg::HeaderVersions {
            purpose: 0,
            topic: 0,
        },
        Msg::PurposeChanged {
            by: String::new(),
            at: String::new(),
            reason: String::new(),
        },
        Msg::FreshnessCurrent,
        Msg::FreshnessUpdating,
        Msg::FreshnessNotCurrent,
        Msg::ReadAgain,
        Msg::ContentViewsLabel,
        Msg::ContentViewExploration,
        Msg::ContentViewOfficial,
        Msg::ViewSelected,
        Msg::TopicLoading,
        Msg::TopicContentFailed,
        Msg::ClaimsHeading,
        Msg::RecordClaimOpen,
        Msg::FormClose,
        Msg::ClaimMeta {
            state: String::new(),
            form: String::new(),
            contributor: String::new(),
        },
        Msg::ClaimNotAdopted,
        Msg::ClaimCondition(String::new()),
        Msg::ClaimScope(String::new()),
        Msg::ValueUnknown,
        Msg::ClaimUntitled,
        Msg::CitationVersion {
            title: String::new(),
            version: 0,
        },
        Msg::CitationNow(0),
        Msg::ClaimEvidenceChanged,
        Msg::ReviewImpact,
        Msg::ClaimEvidenceUnavailable(0),
        Msg::PrivateRevision {
            previous: 0,
            current: 0,
        },
        Msg::ClientStatementChanged,
        Msg::MeaningCorrected,
        Msg::TeamInterpretationOf,
        Msg::StatementKindAnswerTo(0),
        Msg::StatementKindAnswer,
        Msg::StatementKindOpinion,
        Msg::CitedStatement(0),
        Msg::CitedStatementKind {
            statement: 0,
            kind: String::new(),
        },
        Msg::StatementCorrected {
            statement: 0,
            now: 0,
            cited: 0,
        },
        Msg::StatementSuperseded {
            statement: 0,
            head: 0,
        },
        Msg::MeaningCorrection {
            concept: 0,
            meaning: 0,
            linked: 0,
            current: 0,
        },
        Msg::OpenConceptLink,
        Msg::ReviewHistory,
        Msg::ReviewEntry {
            previous: None,
            state: String::new(),
            reviewer: String::new(),
            at: String::new(),
        },
        Msg::ReviewResult(None),
        Msg::ObjectionsHeading,
        Msg::ObjectionRaised {
            status: String::new(),
            by: String::new(),
            at: String::new(),
        },
        Msg::ObjectionTarget {
            title: String::new(),
            version: 0,
        },
        Msg::ObjectionMaintained {
            member: String::new(),
            at: String::new(),
        },
        Msg::ObjectionResolved {
            status: String::new(),
            by: String::new(),
            at: String::new(),
        },
        Msg::NoReasonRecorded,
        Msg::ObjectionCorrected {
            previous: String::new(),
            state: String::new(),
            result: String::new(),
        },
        Msg::ViewPreviousState,
        Msg::RelationsHeading,
        Msg::InvariantsHeading,
        Msg::InvariantSource(String::new()),
        Msg::InvariantApplicability(String::new()),
        Msg::ChangeHistory,
        Msg::ChangeVersion(0),
        Msg::ChangeStatement(String::new()),
        Msg::ChangeReason(String::new()),
        Msg::ChangedBy {
            who: String::new(),
            at: String::new(),
        },
        Msg::MaterialsHeading,
        Msg::ShareAction,
        Msg::EmptyNone,
        Msg::EvidenceEmpty,
        Msg::EvidenceReliedOn(0),
        Msg::SummaryEmpty,
        Msg::FormInvalid(0),
        Msg::FormRejected(String::new()),
        Msg::FormUnknown,
        Msg::FormUnconfirmedEdited,
        Msg::FormTopicUnavailable,
        Msg::FormChooseExplicitly,
        Msg::RecordClaimFormName,
        Msg::RecordClaimSubmit,
        Msg::RecordClaimWorking,
        Msg::ClaimAudienceNote,
        Msg::ClaimBodyLabel,
        Msg::ClaimFormLabel,
        Msg::ClaimStateLabel,
        Msg::ClaimFormClaim,
        Msg::ClaimFormOpinion,
        Msg::ClaimFormInsight,
        Msg::ClaimStateVerified,
        Msg::ClaimStateConditional,
        Msg::ClaimStateIfPremise,
        Msg::ClaimStateUncertainty,
        Msg::ClaimStateHint,
        Msg::ClaimConditionLabel,
        Msg::ClaimReviewResultLabel,
        Msg::ClaimScopeLabel,
        Msg::ClaimEvidenceLegend,
        Msg::ClaimCitationsLegend,
        Msg::ClaimCitationsHelp,
        Msg::StatementChoice {
            statement: 0,
            kind: String::new(),
            date: String::new(),
            recorder: String::new(),
            version: 0,
            superseded_by: None,
        },
        Msg::ClaimBodyRequired,
        Msg::ClaimFormRequired,
        Msg::ClaimStateRequired,
        Msg::ClaimConditionRequired,
        Msg::ClaimReviewResultRequired,
        Msg::ClaimEvidenceRequired,
        Msg::ClaimTooManyCitations,
        Msg::ClaimRecorded,
        Msg::ServerSentence(String::new()),
        Msg::ReviewClaimOpen,
        Msg::RaiseObjectionOpen,
        Msg::MaintainObjectionOpen,
        Msg::ResolveObjectionOpen,
        Msg::RevisePurposeOpen,
        Msg::ProposeInvariantOpen,
        Msg::ReviseInvariantOpen,
        Msg::RelateClaimsOpen,
        Msg::ReviewClaimFormName,
        Msg::ReviewClaimSubmit,
        Msg::RaiseObjectionFormName,
        Msg::RaiseObjectionSubmit,
        Msg::MaintainObjectionFormName,
        Msg::MaintainObjectionSubmit,
        Msg::ResolveObjectionFormName,
        Msg::ResolveObjectionSubmit,
        Msg::RevisePurposeFormName,
        Msg::RevisePurposeSubmit,
        Msg::ProposeInvariantFormName,
        Msg::ProposeInvariantSubmit,
        Msg::ReviseInvariantFormName,
        Msg::ReviseInvariantSubmit,
        Msg::RelateClaimsFormName,
        Msg::RelateClaimsSubmit,
        Msg::FormSubmitting,
        Msg::OutcomeClaimReviewed,
        Msg::OutcomeObjectionRaised,
        Msg::OutcomePositionMaintained,
        Msg::OutcomeResolutionRecorded,
        Msg::OutcomePurposeRevised,
        Msg::OutcomeInvariantProposed,
        Msg::OutcomeInvariantRevised,
        Msg::OutcomeRelationRecorded,
        Msg::ContributionAudienceNote,
        Msg::ObjectionAudienceNote,
        Msg::ObjectionTargetClaim {
            body: String::new(),
            version: 0,
        },
        Msg::PositionAudienceNote,
        Msg::KnownReasonHelp,
        Msg::AcceptanceHelp,
        Msg::RelationDirectionHelp,
        Msg::ReviewEvidenceHelp,
        Msg::ReviewCitationsHelp,
        Msg::PurposeLabel,
        Msg::ChangeReasonLabel,
        Msg::InvariantStatementLabel,
        Msg::InvariantSourceLabel,
        Msg::InvariantApplicabilityLabel,
        Msg::ObjectionTargetLabel,
        Msg::ObjectionTargetClaimOnly,
        Msg::ObjectionReasonLabel,
        Msg::KnownReasonLabel,
        Msg::ResolutionLabel,
        Msg::ResolutionAccepted,
        Msg::ResolutionUnresolved,
        Msg::ResolutionRejected,
        Msg::FromClaimLabel,
        Msg::RelationKindLabel,
        Msg::ToClaimLabel,
        Msg::RelationDependsOn,
        Msg::RelationDisputes,
        Msg::ReviewResultRequired,
        Msg::ObjectionReasonRequired,
        Msg::ResolutionRequired,
        Msg::AcceptanceEvidenceRequired,
        Msg::PurposeRequired,
        Msg::ChangeReasonRequired,
        Msg::InvariantStatementRequired,
        Msg::InvariantSourceRequired,
        Msg::InvariantApplicabilityRequired,
        Msg::ClaimChoiceRequired,
        Msg::RelationKindRequired,
        Msg::SelfRelation,
    ];
}

/// The locale's catalog. `Copy`, so event handlers and async blocks take it by value.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Text(UiLocale);

impl Text {
    pub(crate) fn new(locale: UiLocale) -> Self {
        Self(locale)
    }

    pub(crate) fn locale(self) -> UiLocale {
        self.0
    }

    pub(crate) fn get(self, msg: Msg) -> Cow<'static, str> {
        match self.0 {
            UiLocale::En => en::text(msg),
            UiLocale::Ko => ko::text(msg),
        }
    }
}

/// The request's locale; English when no provider is mounted.
pub(crate) fn use_locale() -> UiLocale {
    try_use_context::<UiLocale>().unwrap_or_default()
}

pub(crate) fn use_text() -> Text {
    Text::new(use_locale())
}

/// The locale cookie of the current server request; English outside a request.
/// Only `App` calls this, inside `use_server_cached`, so SSR and the client
/// share one value.
#[cfg(feature = "server")]
pub(crate) fn request_locale() -> UiLocale {
    let Some(context) = dioxus::fullstack::FullstackContext::current() else {
        return UiLocale::default();
    };
    let parts = context.parts_mut();
    UiLocale::from_cookie_fields(
        parts
            .headers
            .get_all("cookie")
            .iter()
            .filter_map(|value| value.to_str().ok()),
    )
}

/// Outside the server build there is no request to read; the client gets the
/// server's value through `use_server_cached`, and tests mount a provider.
#[cfg(not(feature = "server"))]
pub(crate) fn request_locale() -> UiLocale {
    UiLocale::default()
}

#[cfg(test)]
fn example_index(msg: &Msg) -> usize {
    match msg {
        Msg::ProductName => 0,
        Msg::PageTitleSignIn => 1,
        Msg::PageTitleTopics => 2,
        Msg::SignInHeading => 3,
        Msg::SignInInvalid => 4,
        Msg::AccountHandleLabel => 5,
        Msg::PasswordLabel => 6,
        Msg::SignInAction => 7,
        Msg::HomeHeading => 8,
        Msg::SkipToContent => 9,
        Msg::OpenTopicAction => 10,
        Msg::OpenTopicDescription => 11,
        Msg::TopicTitleLabel => 12,
        Msg::TopicPurposeLabel => 13,
        Msg::OpenTopicSubmit => 14,
        Msg::OpenTopicClose => 15,
        Msg::OpenTopicWorking => 16,
        Msg::OpenTopicUnknown => 17,
        Msg::OpenTopicRejected(_) => 18,
        Msg::YourTopicsHeading => 19,
        Msg::TopicsEmpty => 20,
        Msg::TopicsLoadFailed => 21,
        Msg::TopicsLoading => 22,
        Msg::TopicVersion(_) => 23,
        Msg::TopicUnavailableHeading => 24,
        Msg::TopicUnavailableBody => 25,
        Msg::TopicAccessHint => 26,
        Msg::TopicRefreshRetry => 27,
        Msg::RefusalGeneric => 28,
        Msg::LocaleCurrent => 29,
        Msg::LocaleSwitchAction => 30,
        Msg::AttentionCategoryExpertRequests => 31,
        Msg::AttentionCategoryChanges => 32,
        Msg::AttentionCategoryDissent => 33,
        Msg::AttentionImportanceHigh => 34,
        Msg::AttentionImportanceNormal => 35,
        Msg::AttentionDeliveryImmediate => 36,
        Msg::AttentionDeliveryDaily => 37,
        Msg::AttentionSettings { .. } => 38,
        Msg::AttentionSummary { .. } => 39,
        Msg::AttentionPremise { .. } => 40,
        Msg::AttentionConditions(_) => 41,
        Msg::AttentionNewForYou { .. } => 42,
        Msg::AttentionHeading => 43,
        Msg::AttentionIntro => 44,
        Msg::AttentionLoadFailed => 45,
        Msg::AttentionRetry => 46,
        Msg::AttentionChangeHint => 47,
        Msg::AttentionNotificationSettingsLink => 48,
        Msg::AttentionDailySummariesLabel => 49,
        Msg::AttentionNothing => 50,
        Msg::AttentionItemsLabel => 51,
        Msg::AttentionMarkAll => 52,
        Msg::AttentionLoading => 53,
        Msg::AttentionMarked => 54,
        Msg::AttentionMarkFailed => 55,
        Msg::AttentionTopic(_) => 56,
        Msg::AttentionReason(_) => 57,
        Msg::AttentionImpact(_) => 58,
        Msg::AttentionAction(_) => 59,
        Msg::AttentionSince(_) => 60,
        Msg::AttentionRead => 61,
        Msg::AttentionUnread => 62,
        Msg::AttentionMarkRead => 63,
        Msg::NavLabel => 64,
        Msg::NavWorkspaceGroup => 65,
        Msg::NavHome => 66,
        Msg::NavCurrentLocation => 67,
        Msg::NavCurrentTopicGroup => 68,
        Msg::NavMainFlow => 69,
        Msg::NavOtherAreas => 70,
        Msg::AreaOverview => 71,
        Msg::AreaEvidence => 72,
        Msg::AreaUnderstanding => 73,
        Msg::AreaDecision => 74,
        Msg::AreaImpact => 75,
        Msg::AreaArtifacts => 76,
        Msg::AreaConcepts => 77,
        Msg::AreaClientRelay => 78,
        Msg::AreaSharingSettings => 79,
        Msg::IdentitySignedInAs(_) => 80,
        Msg::IdentitySignedIn => 81,
        Msg::SignOutAction => 82,
        Msg::NavOpen => 83,
        Msg::PageTitleArea { .. } => 84,
        Msg::PageTitleNotFound => 85,
        Msg::NotFoundHeading => 86,
        Msg::NotFoundBody => 87,
        Msg::GoHome => 88,
        Msg::ShellErrorHeading => 89,
        Msg::ShellErrorBody => 90,
        Msg::ShellErrorRetry => 91,
        Msg::ViewRefreshed => 92,
        Msg::NextStepHeading => 93,
        Msg::NextStepNone => 94,
        Msg::OverviewGuidance => 95,
        Msg::AttentionNoOther => 96,
        Msg::ContextSummaryHeading => 97,
        Msg::ContextSummaryNote => 98,
        Msg::ViewClaim(_) => 99,
        Msg::InaccessibleEvidence(_) => 100,
        Msg::RelatedMembersHeading => 101,
        Msg::RelatedMember { .. } => 102,
        Msg::ScopeObjectionLink => 103,
        Msg::AreaStatusHeading => 104,
        Msg::AreaStatusEvidence { .. } => 105,
        Msg::AreaOpen(_) => 106,
        Msg::HeaderPurpose(_) => 107,
        Msg::HeaderVersions { .. } => 108,
        Msg::PurposeChanged { .. } => 109,
        Msg::FreshnessCurrent => 110,
        Msg::FreshnessUpdating => 111,
        Msg::FreshnessNotCurrent => 112,
        Msg::ReadAgain => 113,
        Msg::ContentViewsLabel => 114,
        Msg::ContentViewExploration => 115,
        Msg::ContentViewOfficial => 116,
        Msg::ViewSelected => 117,
        Msg::TopicLoading => 118,
        Msg::TopicContentFailed => 119,
        Msg::ClaimsHeading => 120,
        Msg::RecordClaimOpen => 121,
        Msg::FormClose => 122,
        Msg::ClaimMeta { .. } => 123,
        Msg::ClaimNotAdopted => 124,
        Msg::ClaimCondition(_) => 125,
        Msg::ClaimScope(_) => 126,
        Msg::ValueUnknown => 127,
        Msg::ClaimUntitled => 128,
        Msg::CitationVersion { .. } => 129,
        Msg::CitationNow(_) => 130,
        Msg::ClaimEvidenceChanged => 131,
        Msg::ReviewImpact => 132,
        Msg::ClaimEvidenceUnavailable(_) => 133,
        Msg::PrivateRevision { .. } => 134,
        Msg::ClientStatementChanged => 135,
        Msg::MeaningCorrected => 136,
        Msg::TeamInterpretationOf => 137,
        Msg::StatementKindAnswerTo(_) => 138,
        Msg::StatementKindAnswer => 139,
        Msg::StatementKindOpinion => 140,
        Msg::CitedStatement(_) => 141,
        Msg::CitedStatementKind { .. } => 142,
        Msg::StatementCorrected { .. } => 143,
        Msg::StatementSuperseded { .. } => 144,
        Msg::MeaningCorrection { .. } => 145,
        Msg::OpenConceptLink => 146,
        Msg::ReviewHistory => 147,
        Msg::ReviewEntry { .. } => 148,
        Msg::ReviewResult(_) => 149,
        Msg::ObjectionsHeading => 150,
        Msg::ObjectionRaised { .. } => 151,
        Msg::ObjectionTarget { .. } => 152,
        Msg::ObjectionMaintained { .. } => 153,
        Msg::ObjectionResolved { .. } => 154,
        Msg::NoReasonRecorded => 155,
        Msg::ObjectionCorrected { .. } => 156,
        Msg::ViewPreviousState => 157,
        Msg::RelationsHeading => 158,
        Msg::InvariantsHeading => 159,
        Msg::InvariantSource(_) => 160,
        Msg::InvariantApplicability(_) => 161,
        Msg::ChangeHistory => 162,
        Msg::ChangeVersion(_) => 163,
        Msg::ChangeStatement(_) => 164,
        Msg::ChangeReason(_) => 165,
        Msg::ChangedBy { .. } => 166,
        Msg::MaterialsHeading => 167,
        Msg::ShareAction => 168,
        Msg::EmptyNone => 169,
        Msg::EvidenceEmpty => 170,
        Msg::EvidenceReliedOn(_) => 171,
        Msg::SummaryEmpty => 172,
        Msg::FormInvalid(_) => 173,
        Msg::FormRejected(_) => 174,
        Msg::FormUnknown => 175,
        Msg::FormUnconfirmedEdited => 176,
        Msg::FormTopicUnavailable => 177,
        Msg::FormChooseExplicitly => 178,
        Msg::RecordClaimFormName => 179,
        Msg::RecordClaimSubmit => 180,
        Msg::RecordClaimWorking => 181,
        Msg::ClaimAudienceNote => 182,
        Msg::ClaimBodyLabel => 183,
        Msg::ClaimFormLabel => 184,
        Msg::ClaimStateLabel => 185,
        Msg::ClaimFormClaim => 186,
        Msg::ClaimFormOpinion => 187,
        Msg::ClaimFormInsight => 188,
        Msg::ClaimStateVerified => 189,
        Msg::ClaimStateConditional => 190,
        Msg::ClaimStateIfPremise => 191,
        Msg::ClaimStateUncertainty => 192,
        Msg::ClaimStateHint => 193,
        Msg::ClaimConditionLabel => 194,
        Msg::ClaimReviewResultLabel => 195,
        Msg::ClaimScopeLabel => 196,
        Msg::ClaimEvidenceLegend => 197,
        Msg::ClaimCitationsLegend => 198,
        Msg::ClaimCitationsHelp => 199,
        Msg::StatementChoice { .. } => 200,
        Msg::ClaimBodyRequired => 201,
        Msg::ClaimFormRequired => 202,
        Msg::ClaimStateRequired => 203,
        Msg::ClaimConditionRequired => 204,
        Msg::ClaimReviewResultRequired => 205,
        Msg::ClaimEvidenceRequired => 206,
        Msg::ClaimTooManyCitations => 207,
        Msg::ClaimRecorded => 208,
        Msg::ServerSentence(_) => 209,
        Msg::ReviewClaimOpen => 210,
        Msg::RaiseObjectionOpen => 211,
        Msg::MaintainObjectionOpen => 212,
        Msg::ResolveObjectionOpen => 213,
        Msg::RevisePurposeOpen => 214,
        Msg::ProposeInvariantOpen => 215,
        Msg::ReviseInvariantOpen => 216,
        Msg::RelateClaimsOpen => 217,
        Msg::ReviewClaimFormName => 218,
        Msg::ReviewClaimSubmit => 219,
        Msg::RaiseObjectionFormName => 220,
        Msg::RaiseObjectionSubmit => 221,
        Msg::MaintainObjectionFormName => 222,
        Msg::MaintainObjectionSubmit => 223,
        Msg::ResolveObjectionFormName => 224,
        Msg::ResolveObjectionSubmit => 225,
        Msg::RevisePurposeFormName => 226,
        Msg::RevisePurposeSubmit => 227,
        Msg::ProposeInvariantFormName => 228,
        Msg::ProposeInvariantSubmit => 229,
        Msg::ReviseInvariantFormName => 230,
        Msg::ReviseInvariantSubmit => 231,
        Msg::RelateClaimsFormName => 232,
        Msg::RelateClaimsSubmit => 233,
        Msg::FormSubmitting => 234,
        Msg::OutcomeClaimReviewed => 235,
        Msg::OutcomeObjectionRaised => 236,
        Msg::OutcomePositionMaintained => 237,
        Msg::OutcomeResolutionRecorded => 238,
        Msg::OutcomePurposeRevised => 239,
        Msg::OutcomeInvariantProposed => 240,
        Msg::OutcomeInvariantRevised => 241,
        Msg::OutcomeRelationRecorded => 242,
        Msg::ContributionAudienceNote => 243,
        Msg::ObjectionAudienceNote => 244,
        Msg::ObjectionTargetClaim { .. } => 245,
        Msg::PositionAudienceNote => 246,
        Msg::KnownReasonHelp => 247,
        Msg::AcceptanceHelp => 248,
        Msg::RelationDirectionHelp => 249,
        Msg::ReviewEvidenceHelp => 250,
        Msg::ReviewCitationsHelp => 251,
        Msg::PurposeLabel => 252,
        Msg::ChangeReasonLabel => 253,
        Msg::InvariantStatementLabel => 254,
        Msg::InvariantSourceLabel => 255,
        Msg::InvariantApplicabilityLabel => 256,
        Msg::ObjectionTargetLabel => 257,
        Msg::ObjectionTargetClaimOnly => 258,
        Msg::ObjectionReasonLabel => 259,
        Msg::KnownReasonLabel => 260,
        Msg::ResolutionLabel => 261,
        Msg::ResolutionAccepted => 262,
        Msg::ResolutionUnresolved => 263,
        Msg::ResolutionRejected => 264,
        Msg::FromClaimLabel => 265,
        Msg::RelationKindLabel => 266,
        Msg::ToClaimLabel => 267,
        Msg::RelationDependsOn => 268,
        Msg::RelationDisputes => 269,
        Msg::ReviewResultRequired => 270,
        Msg::ObjectionReasonRequired => 271,
        Msg::ResolutionRequired => 272,
        Msg::AcceptanceEvidenceRequired => 273,
        Msg::PurposeRequired => 274,
        Msg::ChangeReasonRequired => 275,
        Msg::InvariantStatementRequired => 276,
        Msg::InvariantSourceRequired => 277,
        Msg::InvariantApplicabilityRequired => 278,
        Msg::ClaimChoiceRequired => 279,
        Msg::RelationKindRequired => 280,
        Msg::SelfRelation => 281,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Values that are the same in both locales on purpose: the product name
    /// and the switch label, which names the target language.
    fn same_in_both(msg: &Msg) -> bool {
        // `PageTitleArea` is two arguments and the product name: no wording of
        // its own, so both locales compose it the same way. `RelatedMember`
        // (`{handle}: {reason}`) and `CitationVersion` (`{title} v{version}`)
        // are arguments and punctuation only.
        matches!(
            msg,
            Msg::ProductName
                | Msg::LocaleSwitchAction
                | Msg::PageTitleArea { .. }
                | Msg::RelatedMember { .. }
                | Msg::CitationVersion { .. }
        )
    }

    fn has_hangul(text: &str) -> bool {
        text.chars().any(|c| ('\u{AC00}'..='\u{D7A3}').contains(&c))
    }

    fn surface_code(text: &str) -> bool {
        let bytes = text.as_bytes();
        bytes.windows(4).enumerate().any(|(start, window)| {
            window[0] == b'S'
                && window[1] == b'-'
                && window[2].is_ascii_digit()
                && window[3].is_ascii_digit()
                && (start == 0 || !bytes[start - 1].is_ascii_alphanumeric())
        })
    }

    #[test]
    fn examples_cover_every_variant_exactly_once() {
        let mut indexes: Vec<usize> = Msg::EXAMPLES.iter().map(example_index).collect();
        indexes.sort_unstable();
        let expected: Vec<usize> = (0..Msg::EXAMPLES.len()).collect();
        assert_eq!(indexes, expected);
        for (position, msg) in Msg::EXAMPLES.iter().enumerate() {
            assert_eq!(example_index(msg), position, "examples follow index order");
        }
    }

    #[test]
    fn english_has_no_hangul_and_korean_is_translated() {
        let en = Text::new(UiLocale::En);
        let ko = Text::new(UiLocale::Ko);
        for msg in Msg::EXAMPLES {
            let english = en.get(msg.clone());
            let korean = ko.get(msg.clone());
            // A server sentence is the argument and nothing else.
            if matches!(msg, Msg::ServerSentence(_)) {
                continue;
            }
            assert!(!english.is_empty(), "{msg:?}");
            if !same_in_both(msg) {
                assert!(!has_hangul(&english), "{msg:?}: {english}");
            }
            if same_in_both(msg) {
                continue;
            }
            assert!(has_hangul(&korean), "{msg:?}: {korean}");
            assert_ne!(english, korean, "{msg:?}");
        }
    }

    #[test]
    fn no_value_names_a_surface_code() {
        for locale in [UiLocale::En, UiLocale::Ko] {
            let text = Text::new(locale);
            for msg in Msg::EXAMPLES {
                let value = text.get(msg.clone());
                assert!(!surface_code(&value), "{msg:?}: {value}");
            }
        }
        assert!(surface_code("see S-01 now"));
        assert!(!surface_code("PS-01"));
    }

    #[test]
    fn arguments_are_inserted_verbatim() {
        let en = Text::new(UiLocale::En);
        let ko = Text::new(UiLocale::Ko);
        assert_eq!(en.get(Msg::TopicVersion(7)), "Version 7");
        assert!(ko.get(Msg::TopicVersion(7)).contains('7'));
        assert_eq!(
            en.get(Msg::OpenTopicRejected("title is empty".into())),
            "The topic was not opened: title is empty"
        );
        assert!(ko
            .get(Msg::OpenTopicRejected("title is empty".into()))
            .contains("title is empty"));
    }

    #[test]
    fn unknown_locale_values_close_to_english() {
        assert_eq!(UiLocale::parse("xx"), UiLocale::En);
        assert_eq!(
            Text::new(UiLocale::parse("xx")).get(Msg::HomeHeading),
            "Topics"
        );
    }

    /// Hand-copied from `git show HEAD:crates/web/src/{routes,attention}.rs`
    /// as of the commit before the catalog (never derived from the catalog).
    #[test]
    fn english_equals_the_pre_migration_literals() {
        let en = Text::new(UiLocale::En);
        let fixed: &[(Msg, &str)] = &[
            (Msg::PageTitleSignIn, "Sign in · IdeaPot"),
            (Msg::SignInHeading, "Sign in to IdeaPot"),
            (Msg::SignInInvalid, "Invalid account handle or password. Please try again."),
            (Msg::AccountHandleLabel, "Account handle"),
            (Msg::PasswordLabel, "Password"),
            (Msg::SignInAction, "Sign in"),
            (Msg::HomeHeading, "Topics"),
            (Msg::TopicTitleLabel, "Title"),
            (Msg::TopicPurposeLabel, "Purpose"),
            (Msg::OpenTopicSubmit, "Open topic"),
            (Msg::YourTopicsHeading, "Your topics"),
            (Msg::TopicsEmpty, "No topics yet. Open one to get started."),
            (Msg::TopicsLoadFailed, "Topics could not be loaded."),
            (Msg::TopicsLoading, "Loading topics…"),
            (Msg::TopicUnavailableHeading, "Topic unavailable"),
            (Msg::TopicUnavailableBody, "This topic could not be loaded."),
            (Msg::TopicAccessHint, "If you believe you should have access, ask a workspace admin."),
            (Msg::TopicRefreshRetry, "Retry topic refresh"),
            (Msg::AttentionCategoryExpertRequests, "Expert requests"),
            (Msg::AttentionCategoryChanges, "Changes that affect you"),
            (Msg::AttentionCategoryDissent, "Dissent and conditional premises"),
            (Msg::AttentionImportanceHigh, "Important"),
            (Msg::AttentionImportanceNormal, "Normal"),
            (Msg::AttentionDeliveryImmediate, "Immediately"),
            (Msg::AttentionDeliveryDaily, "Once a day"),
            (Msg::AttentionHeading, "Needs your attention"),
            (
                Msg::AttentionIntro,
                "Only you can see this list. It shows what you can act on now. Marking an item as read does not remove it, and nothing here records understanding, stance or agreement.",
            ),
            (Msg::AttentionLoadFailed, "Attention items could not be loaded."),
            (Msg::AttentionRetry, "Retry attention items"),
            (Msg::AttentionChangeHint, "Change them under Sharing settings in any of your topics."),
            (Msg::AttentionNotificationSettingsLink, "Notification settings"),
            (Msg::AttentionDailySummariesLabel, "Daily summaries"),
            (Msg::AttentionNothing, "Nothing needs your attention right now."),
            (Msg::AttentionItemsLabel, "Attention items"),
            (Msg::AttentionMarkAll, "Mark all as read"),
            (Msg::AttentionLoading, "Loading attention items…"),
            (Msg::AttentionMarked, "Marked as read."),
            (Msg::AttentionMarkFailed, "Could not mark as read. Try again."),
            (Msg::AttentionRead, "Read"),
            (Msg::AttentionUnread, "Unread"),
            (Msg::AttentionMarkRead, "Mark as read"),
        ];
        for (msg, literal) in fixed {
            assert_eq!(en.get(msg.clone()), *literal, "{msg:?}");
        }
        // Sentences with arguments, as the old `format!`s composed them.
        assert_eq!(en.get(Msg::TopicVersion(12)), "Version 12");
        assert_eq!(
            en.get(Msg::AttentionSettings {
                expert_requests: "Immediately".into(),
                changes: "Once a day".into(),
            }),
            "Notifications: Expert requests — Immediately · Changes that affect you — Once a day · Dissent and conditional premises — Always immediately"
        );
        assert_eq!(
            en.get(Msg::AttentionSummary {
                day: "2026-11-12".into(),
                category: "Expert requests".into(),
                count: 3,
            }),
            "Daily summary for 2026-11-12 UTC — Expert requests: 3 item(s) from that day still need your attention."
        );
        assert_eq!(
            en.get(Msg::AttentionPremise {
                state: "If premise".into(),
                previous: Some("Fact".into()),
                condition: None,
            }),
            "Premise: If premise (was Fact) · Condition: Unknown"
        );
        assert_eq!(
            en.get(Msg::AttentionPremise {
                state: "If premise".into(),
                previous: None,
                condition: Some("C2-x".into()),
            }),
            "Premise: If premise · Condition: C2-x"
        );
        assert_eq!(
            en.get(Msg::AttentionConditions(String::new())),
            "Conditions: None"
        );
        assert_eq!(
            en.get(Msg::AttentionConditions("Only on Tuesdays".into())),
            "Conditions: Only on Tuesdays"
        );
        assert_eq!(
            en.get(Msg::AttentionNewForYou {
                category: "Changes that affect you".into(),
                reason: "Reason c.".into(),
            }),
            "New for you: Changes that affect you — Reason c."
        );
        assert_eq!(en.get(Msg::AttentionTopic("T".into())), "Topic: T");
        assert_eq!(en.get(Msg::AttentionReason("R".into())), "Reason: R");
        assert_eq!(en.get(Msg::AttentionImpact("I".into())), "Impact: I");
        assert_eq!(en.get(Msg::AttentionAction("A".into())), "Needed action: A");
        assert_eq!(
            en.get(Msg::AttentionSince("2026-11-12 10:00 UTC".into())),
            "Since 2026-11-12 10:00 UTC"
        );
    }

    /// Hand-copied from `crates/web/src/workbench.rs` and `routes.rs` before
    /// the topic screen moved to the catalog (never derived from the
    /// catalog). Keys the contract rewords (`ContextSummaryHeading`,
    /// `ScopeObjectionLink`, `Freshness*`, `ReadAgain`, `TopicContentFailed`,
    /// `RecordClaimOpen`, `ReviewImpact`, `OpenConceptLink`) are fixed to the
    /// contract's sentence instead.
    #[test]
    fn topic_screen_english_equals_the_current_sentences() {
        let en = Text::new(UiLocale::En);
        let fixed: &[(Msg, &str)] = &[
            (Msg::ContextSummaryHeading, "Current context"),
            (
                Msg::ContextSummaryNote,
                "Deterministic summary of the content you can access; not AI-generated.",
            ),
            (Msg::ViewClaim("Rain".into()), "View claim: Rain"),
            (
                Msg::InaccessibleEvidence(2),
                "2 cited evidence item(s) you cannot access — a limit of independent review, not a rebuttal",
            ),
            (Msg::RelatedMembersHeading, "Related members"),
            (
                Msg::RelatedMember {
                    handle: "ana".into(),
                    reason: "Owner".into(),
                },
                "ana: Owner",
            ),
            (Msg::ScopeObjectionLink, "Participation scope and objections"),
            (
                Msg::HeaderVersions {
                    purpose: 1,
                    topic: 4,
                },
                "Purpose v1 · Topic v4",
            ),
            (
                Msg::PurposeChanged {
                    by: "ana".into(),
                    at: "2026-11-12 10:00:00 UTC".into(),
                    reason: "Scope".into(),
                },
                "Changed by ana at 2026-11-12 10:00:00 UTC: Scope",
            ),
            (Msg::FreshnessCurrent, "Up to date"),
            (Msg::FreshnessUpdating, "Updating…"),
            (
                Msg::FreshnessNotCurrent,
                "Not current: updates could not be loaded. Your current view has been kept.",
            ),
            (Msg::ReadAgain, "Read again"),
            (Msg::ContentViewsLabel, "Content view"),
            (Msg::ContentViewExploration, "Exploration view"),
            (Msg::ContentViewOfficial, "Official view"),
            (Msg::ClaimsHeading, "Claims"),
            (Msg::RecordClaimOpen, "Record a claim"),
            (
                Msg::ClaimMeta {
                    state: "Fact".into(),
                    form: "Assertion".into(),
                    contributor: "ana".into(),
                },
                "Fact · Assertion · Contributor: ana",
            ),
            (Msg::ClaimNotAdopted, "Not adopted as true"),
            (Msg::ClaimCondition("Dry".into()), "Condition: Dry"),
            (Msg::ClaimScope("EU".into()), "Valid scope: EU"),
            (Msg::ValueUnknown, "Unknown"),
            (Msg::ClaimUntitled, "Claim"),
            (
                Msg::CitationVersion {
                    title: "Memo".into(),
                    version: 2,
                },
                "Memo v2",
            ),
            (Msg::CitationNow(3), " (now v3)"),
            (
                Msg::ClaimEvidenceChanged,
                "Not current: cited evidence changed after this claim was recorded. Review needed.",
            ),
            (Msg::ReviewImpact, "Review the impact"),
            (
                Msg::ClaimEvidenceUnavailable(1),
                "Evidence withdrawn/unavailable — 1 cited evidence item(s). Review needed.",
            ),
            (
                Msg::PrivateRevision {
                    previous: 1,
                    current: 2,
                },
                "Cited material revised: v1 → v2 (your Only-me material) — review needed",
            ),
            (
                Msg::ClientStatementChanged,
                "Not current: a client statement this claim interprets was corrected, or the client later superseded it. Review needed.",
            ),
            (
                Msg::MeaningCorrected,
                "A concept meaning this claim is linked to was corrected.",
            ),
            (
                Msg::TeamInterpretationOf,
                "Team interpretation (written by the team, not a client statement) of:",
            ),
            (Msg::StatementKindAnswerTo(4), "client answer to question 4"),
            (Msg::StatementKindAnswer, "client answer"),
            (Msg::StatementKindOpinion, "client opinion"),
            (Msg::CitedStatement(3), "Client statement 3"),
            (
                Msg::CitedStatementKind {
                    statement: 3,
                    kind: "client opinion".into(),
                },
                "Client statement 3 (client opinion)",
            ),
            (
                Msg::StatementCorrected {
                    statement: 3,
                    now: 2,
                    cited: 1,
                },
                "Client statement 3 (now wording v2; cited v1)",
            ),
            (
                Msg::StatementSuperseded {
                    statement: 3,
                    head: 5,
                },
                "Client statement 3 (superseded by statement 5)",
            ),
            (
                Msg::MeaningCorrection {
                    concept: 1,
                    meaning: 2,
                    linked: 1,
                    current: 2,
                },
                "Concept 1, meaning 2: linked v1 (now v2)",
            ),
            (Msg::OpenConceptLink, "Open concept"),
            (Msg::ReviewHistory, "Review history"),
            (
                Msg::ReviewEntry {
                    previous: None,
                    state: "Fact".into(),
                    reviewer: "ana".into(),
                    at: "T".into(),
                },
                "Recorded → Fact · ana · T",
            ),
            (
                Msg::ReviewEntry {
                    previous: Some("Fact".into()),
                    state: "If premise".into(),
                    reviewer: "ana".into(),
                    at: "T".into(),
                },
                "Fact → If premise · ana · T",
            ),
            (Msg::ReviewResult(None), "Unknown"),
            (Msg::ReviewResult(Some("Kept".into())), "Kept"),
            (Msg::ObjectionsHeading, "Objections"),
            (
                Msg::ObjectionRaised {
                    status: "Unresolved".into(),
                    by: "ana".into(),
                    at: "T".into(),
                },
                "Unresolved · Raised by ana · T",
            ),
            (
                Msg::ObjectionTarget {
                    title: "Memo".into(),
                    version: 2,
                },
                "Target evidence: Memo v2",
            ),
            (
                Msg::ObjectionMaintained {
                    member: "ana".into(),
                    at: "T".into(),
                },
                "ana maintained their position · T",
            ),
            (
                Msg::ObjectionResolved {
                    status: "Resolved".into(),
                    by: "ana".into(),
                    at: "T".into(),
                },
                "Resolved · Resolved by ana · T",
            ),
            (Msg::NoReasonRecorded, "No reason recorded"),
            (
                Msg::ObjectionCorrected {
                    previous: "Fact".into(),
                    state: "Uncertainty".into(),
                    result: "Weakened".into(),
                },
                "Corrected after objection: Fact → Uncertainty; result Weakened",
            ),
            (
                Msg::ViewPreviousState,
                "View previous state in review history",
            ),
            (Msg::RelationsHeading, "Directed relations"),
            (Msg::InvariantsHeading, "Invariants"),
            (Msg::InvariantSource("Law".into()), "Source: Law"),
            (Msg::InvariantApplicability("All".into()), "Applicability: All"),
            (Msg::ChangeHistory, "Change history"),
            (Msg::ChangeVersion(2), "Version 2"),
            (Msg::ChangeStatement("S".into()), "Statement: S"),
            (Msg::ChangeReason("R".into()), "Reason: R"),
            (
                Msg::ChangedBy {
                    who: "ana".into(),
                    at: "T".into(),
                },
                "Changed by ana at T",
            ),
            (Msg::MaterialsHeading, "Materials"),
            (Msg::ShareAction, "Share"),
            (Msg::EmptyNone, "None yet"),
        ];
        for (msg, literal) in fixed {
            assert_eq!(en.get(msg.clone()), *literal, "{msg:?}");
        }
    }

    #[test]
    fn area_status_leaves_out_the_access_limit_when_there_is_none() {
        let en = Text::new(UiLocale::En);
        let ko = Text::new(UiLocale::Ko);
        let status = |inaccessible| Msg::AreaStatusEvidence {
            materials: 3,
            claims: 5,
            inaccessible,
        };
        assert_eq!(en.get(status(0)), "3 materials · 5 claims");
        assert_eq!(
            en.get(status(2)),
            "3 materials · 5 claims · 2 cited evidence items you cannot access"
        );
        assert_eq!(ko.get(status(0)), "자료 3개 · 주장 5개");
        assert_eq!(
            ko.get(status(2)),
            "자료 3개 · 주장 5개 · 접근할 수 없는 근거 2개"
        );
    }

    /// The form conventions' sentences: the English values are the contract's
    /// (the ones that existed before are the current sentences, the three
    /// marked in the plan changed on purpose), not derived from the catalog.
    #[test]
    fn form_convention_english_equals_the_contract_sentences() {
        let en = Text::new(UiLocale::En);
        let fixed: &[(Msg, &str)] = &[
            (Msg::FormInvalid(1), "Not submitted: 1 field needs attention."),
            (Msg::FormInvalid(2), "Not submitted: 2 fields need attention."),
            (
                Msg::FormRejected("Withdrawn".into()),
                "Not committed: Withdrawn. Your inputs are retained.",
            ),
            (
                Msg::FormUnknown,
                "Outcome unknown: the result could not be confirmed. Your inputs are retained; submit again to confirm (the same request is reused).",
            ),
            (
                Msg::FormUnconfirmedEdited,
                "The earlier submission is not confirmed yet. Submit it unchanged to confirm it before changing anything.",
            ),
            (Msg::FormTopicUnavailable, "Topic unavailable"),
            (Msg::FormChooseExplicitly, "Choose explicitly"),
            (Msg::RecordClaimFormName, "Record claim"),
            (Msg::RecordClaimSubmit, "Record claim"),
            (Msg::RecordClaimWorking, "Recording…"),
            (
                Msg::ClaimAudienceNote,
                "Your claim is visible to all topic members and recorded as your contribution.",
            ),
            (Msg::ClaimBodyLabel, "Claim body"),
            (Msg::ClaimFormLabel, "Contribution form"),
            (Msg::ClaimStateLabel, "Verification state"),
            (Msg::ClaimFormClaim, "Claim"),
            (Msg::ClaimFormOpinion, "Opinion"),
            (Msg::ClaimFormInsight, "Insight"),
            (Msg::ClaimStateVerified, "Verified fact"),
            (Msg::ClaimStateConditional, "Conditional assumption"),
            (Msg::ClaimStateIfPremise, "If premise"),
            (Msg::ClaimStateUncertainty, "Uncertainty"),
            (
                Msg::ClaimStateHint,
                "A conditional assumption needs its confirmation condition; a verified fact needs a review result and readable evidence.",
            ),
            (Msg::ClaimConditionLabel, "Confirmation condition"),
            (Msg::ClaimReviewResultLabel, "Review result"),
            (Msg::ClaimScopeLabel, "Valid scope"),
            (Msg::ClaimEvidenceLegend, "Readable evidence"),
            (
                Msg::ClaimCitationsLegend,
                "Client statements this claim interprets (optional)",
            ),
            (
                Msg::ClaimCitationsHelp,
                "Citing a client statement records this claim as the team's interpretation of what the client said. A citation is not evidence: a verified fact still needs readable evidence. The client's words on the client relay do not change.",
            ),
            (
                Msg::StatementChoice {
                    statement: 3,
                    kind: "client opinion".into(),
                    date: "2026-01-02".into(),
                    recorder: "ana".into(),
                    version: 1,
                    superseded_by: None,
                },
                "Client statement 3 — client opinion · said on 2026-01-02 · recorded by ana",
            ),
            (
                Msg::StatementChoice {
                    statement: 3,
                    kind: "client opinion".into(),
                    date: "2026-01-02".into(),
                    recorder: "ana".into(),
                    version: 2,
                    superseded_by: Some(5),
                },
                "Client statement 3 — client opinion · said on 2026-01-02 · recorded by ana · wording v2 · superseded by statement 5",
            ),
            (Msg::ClaimBodyRequired, "Claim body is required"),
            (Msg::ClaimFormRequired, "Choose a contribution form"),
            (Msg::ClaimStateRequired, "Choose a verification state"),
            (
                Msg::ClaimConditionRequired,
                "A confirmation condition is required for a conditional assumption",
            ),
            (
                Msg::ClaimReviewResultRequired,
                "A review result is required for a verified fact",
            ),
            (
                Msg::ClaimEvidenceRequired,
                "A verified fact requires readable evidence",
            ),
            (Msg::ClaimTooManyCitations, "Cite at most 8 client statements."),
            (Msg::ClaimRecorded, "Claim recorded."),
        ];
        for (msg, literal) in fixed {
            assert_eq!(en.get(msg.clone()), *literal, "{msg:?}");
        }
    }

    /// The S-02 authoring forms' sentences: the English values are the
    /// contract's (the ones that existed before are the current sentences, the
    /// marked ones changed on purpose), not derived from the catalog.
    #[test]
    fn s02_authoring_form_english_equals_the_contract_sentences() {
        let en = Text::new(UiLocale::En);
        let fixed: &[(Msg, &str)] = &[
            (Msg::ReviewClaimOpen, "Review this claim"),
            (Msg::RaiseObjectionOpen, "Raise an objection"),
            (Msg::MaintainObjectionOpen, "Maintain this objection"),
            (Msg::ResolveObjectionOpen, "Resolve this objection"),
            (Msg::RevisePurposeOpen, "Revise the purpose"),
            (Msg::ProposeInvariantOpen, "Propose an invariant"),
            (Msg::ReviseInvariantOpen, "Revise this invariant"),
            (Msg::RelateClaimsOpen, "Relate two claims"),
            (Msg::ReviewClaimFormName, "Review claim"),
            (Msg::ReviewClaimSubmit, "Review claim"),
            (Msg::RaiseObjectionFormName, "Raise objection"),
            (Msg::RaiseObjectionSubmit, "Raise objection"),
            (Msg::MaintainObjectionFormName, "Maintain objection"),
            (Msg::MaintainObjectionSubmit, "Maintain objection"),
            (Msg::ResolveObjectionFormName, "Resolve objection"),
            (Msg::ResolveObjectionSubmit, "Resolve objection"),
            (Msg::RevisePurposeFormName, "Revise purpose"),
            (Msg::RevisePurposeSubmit, "Revise purpose"),
            (Msg::ProposeInvariantFormName, "Propose invariant"),
            (Msg::ProposeInvariantSubmit, "Propose invariant"),
            (Msg::ReviseInvariantFormName, "Revise invariant"),
            (Msg::ReviseInvariantSubmit, "Revise invariant"),
            (Msg::RelateClaimsFormName, "Relate claims"),
            (Msg::RelateClaimsSubmit, "Relate claims"),
            (Msg::FormSubmitting, "Submitting…"),
            (Msg::OutcomeClaimReviewed, "Review recorded."),
            (Msg::OutcomeObjectionRaised, "Objection raised."),
            (Msg::OutcomePositionMaintained, "Position recorded."),
            (Msg::OutcomeResolutionRecorded, "Resolution recorded."),
            (Msg::OutcomePurposeRevised, "Purpose revised."),
            (Msg::OutcomeInvariantProposed, "Invariant proposed."),
            (Msg::OutcomeInvariantRevised, "Invariant revised."),
            (Msg::OutcomeRelationRecorded, "Relation recorded."),
            (Msg::ContributionAudienceNote, "Contributions are visible to all topic members."),
            (Msg::ObjectionAudienceNote, "Audience: Topic members. Your objection and reason are visible to all topic members, even when the target evidence is private."),
            (Msg::PositionAudienceNote, "Audience: Topic members. Records an explicit action, not team consensus."),
            (Msg::KnownReasonHelp, "Known reason is optional; unknown motives are never inferred."),
            (Msg::AcceptanceHelp, "Acceptance requires evidence that every topic member can see and a review result. It corrects the claim's review state, not its text."),
            (Msg::RelationDirectionHelp, "Direction: From claim depends on or disputes To claim. All disputes remain unresolved."),
            (Msg::ReviewEvidenceHelp, "Current readable citations start selected. Unchecking removes those citations; unconfirmed, withdrawn or unavailable material is not carried forward; existing citations you cannot access are kept."),
            (Msg::ReviewCitationsHelp, "Current citations start selected. Unchecking removes a citation; the client statement itself does not change."),
            (Msg::PurposeLabel, "Purpose"),
            (Msg::ChangeReasonLabel, "Change reason"),
            (Msg::InvariantStatementLabel, "Statement"),
            (Msg::InvariantSourceLabel, "Source"),
            (Msg::InvariantApplicabilityLabel, "Applicability"),
            (Msg::ObjectionTargetLabel, "Target cited evidence"),
            (Msg::ObjectionTargetClaimOnly, "Claim only (no citation target)"),
            (Msg::ObjectionReasonLabel, "Reason"),
            (Msg::KnownReasonLabel, "Known reason"),
            (Msg::ResolutionLabel, "Resolution"),
            (Msg::ResolutionAccepted, "Accepted"),
            (Msg::ResolutionUnresolved, "Unresolved"),
            (Msg::ResolutionRejected, "Rejected"),
            (Msg::FromClaimLabel, "From claim"),
            (Msg::RelationKindLabel, "Relation kind"),
            (Msg::ToClaimLabel, "To claim"),
            (Msg::RelationDependsOn, "Depends on"),
            (Msg::RelationDisputes, "Disputes"),
            (Msg::ReviewResultRequired, "A review result is required"),
            (Msg::ObjectionReasonRequired, "An objection reason is required"),
            (Msg::ResolutionRequired, "Choose an objection resolution"),
            (Msg::AcceptanceEvidenceRequired, "Accepting an objection requires readable evidence"),
            (Msg::PurposeRequired, "Purpose is required"),
            (Msg::ChangeReasonRequired, "A change reason is required"),
            (Msg::InvariantStatementRequired, "Invariant statement is required"),
            (Msg::InvariantSourceRequired, "Invariant source is required"),
            (Msg::InvariantApplicabilityRequired, "Invariant applicability is required"),
            (Msg::ClaimChoiceRequired, "Choose a claim."),
            (Msg::RelationKindRequired, "Choose a relation kind"),
            (Msg::SelfRelation, "a claim cannot relate to itself"),
            (
                Msg::ObjectionTargetClaim {
                    body: "A claim".into(),
                    version: 3,
                },
                "Target claim: A claim · version 3",
            ),
        ];
        for (msg, literal) in fixed {
            assert_eq!(en.get(msg.clone()), *literal, "{msg:?}");
        }
        // Every catalog sentence added for these forms is covered above.
        assert_eq!(fixed.len(), 72);
    }
}
