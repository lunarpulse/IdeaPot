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
    }
}
