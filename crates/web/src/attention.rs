// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! The viewer's own attention list (S-01 for every topic, S-02 and S-09 for
//! one topic); the personal "Your notifications" settings it links to are
//! the settings screen's (`settings_area`), their reads and writes here.
//!
//! Items are fixed sentences computed by the server from the viewer's own
//! authorized reads. Read marks and settings only change how new items are
//! announced: they never remove an item, and nothing here records
//! understanding, stance or agreement. The home, the topic's overview and its
//! impact area draw the same items the same way ([`AttentionSection`],
//! [`AttentionItems`]) and every link leads to the same place from all three
//! ([`link_href`]). A topic's read and its read marks belong to the topic
//! frame (`TopicAttention`): they outlive the screen that shows them. The
//! home list is no topic frame, so its read and marks belong to the home
//! screen. All state lives in memory under the protected routes: an access
//! recheck reads it again and a refusal clears it.
use crate::controls::{ActionControl, ActionKind, FeedbackMessage, Tone};
use crate::i18n::{use_text, Msg, Text};
use crate::topic_frame::{
    use_panel_read_while, FrameLatch, FrameRead, PanelRead, PanelSnapshot, ReadTriggers,
};
use crate::workbench::utc;
use crate::workspace_nav::Area;
use dioxus::prelude::*;
use ideapot_kernel::Uuid;
use ideapot_wire::{
    AttentionCategoryWire, AttentionImportanceWire, AttentionItemWire, AttentionLinkWire,
    AttentionListWire, AttentionPremiseWire, AttentionScreenWire, AttentionSummaryWire, ChangeKind,
    MarkAttentionReadWire, NotificationDeliveryWire, NotificationSettingsWire,
    SetNotificationSettingsWire,
};
use std::borrow::Cow;
use std::collections::BTreeSet;
use std::future::Future;
use std::rc::Rc;

/// Every change that can create, change or end an attention item. A
/// connector material's items follow its observation, adoption, access loss
/// and recovery and unconfirmed import (`Material`) and a scope grant or
/// revoke (`Topic`); a new share is not listened to (`Share`), so a
/// recipient sees such an item at the next change.
pub(crate) const ATTENTION_KINDS: &[ChangeKind] = &[
    ChangeKind::Topic,
    ChangeKind::Material,
    ChangeKind::Claim,
    ChangeKind::AiSession,
    ChangeKind::ExpertRequest,
    ChangeKind::Understanding,
    ChangeKind::Agreement,
    // A judgment request opens with a reconsideration (`Agreement`); stating
    // the judgment (`Execution`) ends the judge's item.
    ChangeKind::Execution,
    // A participation objection, its judgments and its decision create and
    // end the judgment-request, unresolved and result items.
    ChangeKind::ParticipationScope,
    // An unmarked client answer or review response, and a correction or later
    // statement that does not advance the context, change only the client
    // relay records; marked ones also change `Topic` and `Agreement`.
    ChangeKind::ClientRelay,
    // Every concept record (a concept, meaning, relation or link recorded,
    // corrected or retracted) wakes the list; only a meaning correction that
    // reaches a claim or the decision context can create review and impact
    // items.
    ChangeKind::Concept,
    // A draft's standing and the latest draft change with the generated
    // artifacts; an export, a delivery statement and a re-delivery link
    // create and end the pending-delivery and changed-delivery items.
    ChangeKind::Artifact,
    ChangeKind::Delivery,
];

#[cfg(feature = "server")]
async fn authenticated() -> Result<ideapot_application::Principal, ServerFnError> {
    crate::routes::request_principal(crate::app_state::app_state().identity.as_ref())
        .await
        .ok_or_else(crate::refusal::unauthenticated)
}

#[cfg(feature = "server")]
fn attention_failure(error: ideapot_application::AttentionError) -> ServerFnError {
    crate::refusal::failed(error)
}

#[cfg(feature = "server")]
fn read_ports(
    state: &crate::app_state::AppState,
) -> Result<ideapot_application::AttentionReadPorts<'_>, ServerFnError> {
    let unavailable = crate::refusal::unavailable;
    Ok(ideapot_application::AttentionReadPorts {
        topic_list: state.topic_list.clone().ok_or_else(unavailable)?,
        access: state.topic_access.clone().ok_or_else(unavailable)?,
        workbench: state.workbench_read.clone().ok_or_else(unavailable)?,
        sessions: state.ai_session_read.clone(),
        content: state.topic_content.clone().ok_or_else(unavailable)?,
        ledger: state.ledger_reader.as_ref(),
        clock: state.clock_port.clone(),
    })
}

#[cfg(feature = "server")]
fn command_ports(
    state: &crate::app_state::AppState,
) -> Result<ideapot_application::AttentionCommandPorts<'_>, ServerFnError> {
    Ok(ideapot_application::AttentionCommandPorts {
        commit: state
            .topic_commit
            .as_deref()
            .ok_or_else(crate::refusal::unavailable)?,
        ledger: state.ledger_reader.as_ref(),
        ids: state.id_port.as_ref(),
        clock: state.clock_port.as_ref(),
    })
}

/// How long the server lets a read of every topic (the home list, no
/// `topic_id`) run before it answers with the same "unavailable" as any other
/// storage failure (ticket 13.14, S4). The browser never cancels a request,
/// so without it an unanswered home read would keep its request and its
/// database connection; when the deadline passes the read is dropped, which
/// rolls its transaction back and returns the connection. Four times the 5 s
/// a home read may take; one topic's read has no deadline.
#[cfg(feature = "server")]
pub const HOME_READ_DEADLINE: std::time::Duration = std::time::Duration::from_secs(20);

/// The viewer's attention list for every topic (`topic_id` absent, S-01) or
/// one topic (S-02), reflecting at least `minimum`. A non-member topic and an
/// unknown or unparseable one are the same "not found". A read of every topic
/// that outlasts [`HOME_READ_DEADLINE`] is "unavailable".
#[server]
pub async fn read_attention_reflected(
    topic_id: Option<String>,
    minimum: Option<String>,
) -> Result<ideapot_wire::ReflectedReadWire<AttentionListWire>, ServerFnError> {
    let principal = authenticated().await?;
    let scope = topic_id
        .as_deref()
        .map(Uuid::parse_str)
        .transpose()
        .map_err(|_| crate::refusal::not_found())?;
    let state = crate::app_state::app_state();
    let service = ideapot_application::AttentionService {
        ports: read_ports(state)?,
    };
    let read = service.read_reflected(&principal, scope);
    let (list, position) = match scope {
        Some(_) => read.await,
        None => tokio::time::timeout(HOME_READ_DEADLINE, read)
            .await
            .unwrap_or(Err(ideapot_application::AttentionError::Storage)),
    }
    .map_err(attention_failure)?;
    crate::live_updates::reflected(list, position, minimum)
}

/// The signed-in person's own notification settings; defaults when unset.
#[server]
pub async fn read_notification_settings() -> Result<NotificationSettingsWire, ServerFnError> {
    let principal = authenticated().await?;
    let state = crate::app_state::app_state();
    ideapot_application::read_notification_settings(state.ledger_reader.as_ref(), &principal)
        .await
        .map_err(attention_failure)
}

/// Stores the signed-in person's own settings; no topic access is involved.
#[server]
pub async fn set_notification_settings(
    request: SetNotificationSettingsWire,
) -> Result<NotificationSettingsWire, ServerFnError> {
    let principal = authenticated().await?;
    let state = crate::app_state::app_state();
    ideapot_application::set_notification_settings(
        command_ports(state)?,
        &principal,
        request.expert_requests,
        request.changes_affecting_me,
        request.command_id,
    )
    .await
    .map_err(attention_failure)
}

/// Marks items of the viewer's current list as read. Someone else's, unknown
/// and no longer listed keys are the same "not found".
#[server]
pub async fn mark_attention_read(request: MarkAttentionReadWire) -> Result<(), ServerFnError> {
    let principal = authenticated().await?;
    let state = crate::app_state::app_state();
    ideapot_application::mark_attention_read(
        command_ports(state)?,
        read_ports(state)?,
        &principal,
        request.topic_id,
        request.item_keys,
        request.command_id,
    )
    .await
    .map_err(attention_failure)
}

pub(crate) fn category_label(t: Text, category: AttentionCategoryWire) -> Cow<'static, str> {
    t.get(match category {
        AttentionCategoryWire::ExpertRequests => Msg::AttentionCategoryExpertRequests,
        AttentionCategoryWire::ChangesAffectingMe => Msg::AttentionCategoryChanges,
        AttentionCategoryWire::DissentAndPremises => Msg::AttentionCategoryDissent,
    })
}

pub(crate) fn importance_label(t: Text, importance: AttentionImportanceWire) -> Cow<'static, str> {
    t.get(match importance {
        AttentionImportanceWire::High => Msg::AttentionImportanceHigh,
        AttentionImportanceWire::Normal => Msg::AttentionImportanceNormal,
    })
}

pub(crate) fn delivery_label(t: Text, delivery: NotificationDeliveryWire) -> Cow<'static, str> {
    t.get(match delivery {
        NotificationDeliveryWire::Immediate => Msg::AttentionDeliveryImmediate,
        NotificationDeliveryWire::DailySummary => Msg::AttentionDeliveryDaily,
    })
}

fn settings_line(t: Text, settings: &NotificationSettingsWire) -> String {
    t.get(Msg::AttentionSettings {
        expert_requests: delivery_label(t, settings.expert_requests).into_owned(),
        changes: delivery_label(t, settings.changes_affecting_me).into_owned(),
    })
    .into_owned()
}

fn summary_line(t: Text, summary: &AttentionSummaryWire) -> String {
    t.get(Msg::AttentionSummary {
        day: summary.day.clone(),
        category: category_label(t, summary.category).into_owned(),
        count: summary.count,
    })
    .into_owned()
}

fn premise_line(t: Text, premise: &AttentionPremiseWire) -> String {
    t.get(Msg::AttentionPremise {
        state: premise.state.clone(),
        previous: premise
            .previous_state
            .clone()
            .filter(|previous| *previous != premise.state),
        condition: premise.condition.clone(),
    })
    .into_owned()
}

/// An empty text means the current decision wording has no conditions.
fn conditions_line(t: Text, conditions: &str) -> String {
    t.get(Msg::AttentionConditions(conditions.to_owned()))
        .into_owned()
}

/// Where a list of attention items is drawn, for its links: the home list
/// (outside any topic screen) or one of the topic's areas.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum LinkPlace {
    Home,
    Area(Area),
}

/// The one destination of an item's link, whichever list it is drawn in. The
/// home list's links open the item's topic screen; the topic's own areas keep
/// a link to a record of the area they are on on the page, and move the
/// router to the area that shows any other. Impact, client relay, generated
/// artifact and handoff links open that topic's S-09 row, S-11 record, S-10
/// draft or handoff record from every list; the last two are the two screens
/// of the artifacts area (no attention list is drawn there), so their
/// addresses carry the screen's path and the link moves through the router.
pub(crate) fn link_href(place: LinkPlace, topic_id: Uuid, link: &AttentionLinkWire) -> String {
    match link.screen {
        AttentionScreenWire::Impact => match place {
            LinkPlace::Area(Area::Impact) => format!("#{}", link.anchor),
            LinkPlace::Home | LinkPlace::Area(_) => {
                format!("{}#{}", crate::impact::impact_href(topic_id), link.anchor)
            }
        },
        AttentionScreenWire::ClientRelay => format!(
            "{}#{}",
            crate::client_relay::client_relay_href(topic_id),
            link.anchor
        ),
        AttentionScreenWire::Artifacts => format!(
            "{}#{}",
            crate::artifacts::artifacts_href(topic_id),
            link.anchor
        ),
        AttentionScreenWire::Handoff => format!(
            "{}#{}",
            crate::artifacts::handoff::handoff_href(topic_id),
            link.anchor
        ),
        // The topic list names the topic's screen with its path; a topic's
        // own area reaches the area that shows the record.
        AttentionScreenWire::Topic => {
            let topic = topic_id.to_string();
            let anchor = crate::topic_links::record_link_anchor(&link.anchor);
            match place {
                LinkPlace::Home => crate::topic_links::anchor_path(&topic, &anchor, Area::Overview),
                LinkPlace::Area(area) => crate::topic_links::anchor_href(&topic, &anchor, area),
            }
        }
    }
}

/// Whether an item reaches the impact area: one of its links names an S-09
/// row, or a record the impact area shows (a change row, a participation
/// objection, an execution). The impact area lists these and no other.
pub(crate) fn reaches_impact(item: &AttentionItemWire) -> bool {
    item.links.iter().any(|link| match link.screen {
        AttentionScreenWire::Impact => true,
        AttentionScreenWire::Topic => {
            crate::topic_links::anchor_area(&link.anchor, Area::Overview) == Area::Impact
        }
        AttentionScreenWire::ClientRelay
        | AttentionScreenWire::Artifacts
        | AttentionScreenWire::Handoff => false,
    })
}

fn delivers_immediately(
    settings: &NotificationSettingsWire,
    category: AttentionCategoryWire,
) -> bool {
    match category {
        AttentionCategoryWire::ExpertRequests => {
            settings.expert_requests == NotificationDeliveryWire::Immediate
        }
        AttentionCategoryWire::ChangesAffectingMe => {
            settings.changes_affecting_me == NotificationDeliveryWire::Immediate
        }
        AttentionCategoryWire::DissentAndPremises => true,
    }
}

/// The live announcement for one reflected read and the keys seen so far on
/// this screen. The first read (`seen == None`) announces nothing; later reads
/// announce the most recent item that appears for the first time and is to be
/// announced immediately, and otherwise clear the announcement.
pub(crate) fn announce(
    t: Text,
    seen: Option<&BTreeSet<String>>,
    list: &AttentionListWire,
) -> (String, BTreeSet<String>) {
    let text = seen
        .and_then(|seen| {
            list.items
                .iter()
                .filter(|item| {
                    item.announce
                        && delivers_immediately(&list.settings, item.category)
                        && !seen.contains(&item.item_key)
                })
                .max_by(|a, b| {
                    a.since_micros
                        .cmp(&b.since_micros)
                        .then_with(|| b.item_key.cmp(&a.item_key))
                })
        })
        .map(|item| {
            t.get(Msg::AttentionNewForYou {
                category: category_label(t, item.category).into_owned(),
                reason: item.reason.clone(),
            })
            .into_owned()
        })
        .unwrap_or_default();
    let mut next = seen.cloned().unwrap_or_default();
    next.extend(list.items.iter().map(|item| item.item_key.clone()));
    (text, next)
}

/// The places an attention list is drawn: the home list, the topic's overview
/// (one list, its first item the next step) and impact area. A part keeps its
/// own outcome line, so a mark made in one never reports in another.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum AttentionPart {
    /// S-01: every topic of the viewer.
    Home,
    /// The overview's list: every item of the topic, the first marked as the
    /// next step.
    List,
    /// The impact area: the items that reach it.
    Impact,
}

impl AttentionPart {
    /// Where the part's links are drawn.
    fn place(self) -> LinkPlace {
        match self {
            Self::Home => LinkPlace::Home,
            Self::List => LinkPlace::Area(Area::Overview),
            Self::Impact => LinkPlace::Area(Area::Impact),
        }
    }

    /// The id of the part's outcome line.
    fn outcome_id(self) -> &'static str {
        match self {
            Self::Home | Self::List => "attention-mark-outcome",
            Self::Impact => "impact-attention-mark-outcome",
        }
    }
}

/// What one attention read shows: the last applied list (shared with the
/// read), whether the first read failed, and the live announcement.
#[derive(Clone, PartialEq)]
pub(crate) struct AttentionView {
    pub(crate) list: Option<Rc<AttentionListWire>>,
    /// The read failed and there is no list to show; a failed refresh of a
    /// list that is there is the header's "not current" instead.
    pub(crate) failed: bool,
    pub(crate) announcement: String,
}

/// The signals of the read-mark requests of one owner (the topic frame, or
/// the home list).
#[derive(Clone, Copy, PartialEq)]
struct MarkState {
    pending: Signal<bool>,
    /// The part that last had an answer and how it ended.
    outcome: Signal<Option<(AttentionPart, bool)>>,
    /// The request not yet known to be recorded.
    retained: Signal<Option<MarkAttentionReadWire>>,
    /// Counts the resets: an answer of an earlier one settles nothing.
    generation: Signal<u64>,
    /// The part whose mounted screen asked for the request in flight (its
    /// outcome line takes the focus once it is answered); a screen that went
    /// away forgets it, so a later mount is never pulled to the line.
    asked: Signal<Option<AttentionPart>>,
    /// Counts the answers: the owner reads its list again with each.
    revision: Signal<u64>,
    /// The outcome is a refused change of input, not an answer.
    edited: Signal<bool>,
    /// Where the last mark was asked for: its outcome line stands there. Not
    /// part of the list's wire: it is part-level state above the volatile
    /// item components, so a live read cannot destroy the line or its retry.
    origin: Signal<Option<MarkOrigin>>,
}

/// Where in a part the member asked for a mark.
#[derive(Debug, Clone, PartialEq, Eq)]
enum MarkOrigin {
    /// One item, with the order of the keys shown at the time (the line
    /// moves to the next surviving item, or the previous one, when it is
    /// gone).
    Item { key: String, order: Vec<String> },
    /// The mark-all control.
    All,
}

/// Where a part draws its outcome line (exactly one place at a time).
#[derive(Debug, Clone, PartialEq, Eq)]
enum OutcomeSpot {
    /// Inside the `<li>` of the item with this key.
    Item(String),
    /// Beside the mark-all control.
    Control,
    /// After the whole list (the last fallback).
    AfterList,
}

/// The place of the outcome line: the marked item while it is shown, else the
/// next shown item after it (the previous one when it was last), else the
/// mark-all control (`control`: the part has one), else after the list.
fn outcome_spot(origin: Option<&MarkOrigin>, shown: &[String], control: bool) -> OutcomeSpot {
    if let Some(MarkOrigin::Item { key, order }) = origin {
        if let Some(at) = order.iter().position(|ordered| ordered == key) {
            let found = order[at..]
                .iter()
                .chain(order[..at].iter().rev())
                .find(|candidate| shown.contains(candidate));
            if let Some(found) = found {
                return OutcomeSpot::Item(found.clone());
            }
        }
    }
    if control && origin.is_some() {
        OutcomeSpot::Control
    } else {
        OutcomeSpot::AfterList
    }
}

/// How the last mark of a part ended, as its outcome line says it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum MarkLine {
    Recorded,
    Failed,
    Unconfirmed,
}

impl MarkState {
    /// An answer. Only one of the generation it was sent at settles anything.
    fn settle(self, sent_at: u64, part: AttentionPart, result: Result<(), ServerFnError>) {
        if *self.generation.peek() != sent_at {
            return;
        }
        let (mut pending, mut outcome, mut retained, mut revision) =
            (self.pending, self.outcome, self.retained, self.revision);
        let mut edited = self.edited;
        edited.set(false);
        match result {
            Ok(()) => {
                retained.set(None);
                // A success is told only on the screen that asked and is
                // still there; one confirmed while it was away is never
                // drawn on return (the record itself is in the list).
                if *self.asked.peek() == Some(part) {
                    outcome.set(Some((part, true)));
                }
            }
            Err(error) => {
                // Only an unknown outcome keeps the request: the same keys
                // are sent again with the same command id. A refusal (the
                // server did not record it: not found, a conflict, a
                // rejection) frees the frame for the next request.
                if crate::command::failure(&error) != crate::command::Failure::Unknown {
                    retained.set(None);
                }
                outcome.set(Some((part, false)));
            }
        }
        // The list is read again either way: a key that vanished is the usual
        // cause of a failure.
        revision += 1;
        pending.set(false);
    }
}

/// The state of the read-mark requests of one owner: one request at a time, a
/// failed or unanswered request is sent again with the same command id for
/// the same keys, and an answer that belongs to a generation before a reset
/// settles nothing. The requests are sent in the owner's scope (a callback
/// made by the frame or the home list), so an answer settles the owner's state
/// whether or not the screen that asked is still there.
#[derive(Clone, Copy, PartialEq)]
pub(crate) struct AttentionMarks {
    state: MarkState,
    send: Callback<(u64, AttentionPart, MarkAttentionReadWire)>,
}

/// The request as it goes to the server (the tests stand in for it).
async fn send_mark(request: MarkAttentionReadWire) -> Result<(), ServerFnError> {
    #[cfg(all(test, feature = "server"))]
    {
        if let Some(answer) = tests::held_mark_answer(&request) {
            return answer.await;
        }
    }
    mark_attention_read(request).await
}

/// The marks of the caller; `revision` counts every answer, a failed one
/// included, and the owner reads its list again on each.
pub(crate) fn use_attention_marks(revision: Signal<u64>) -> AttentionMarks {
    let state = MarkState {
        pending: use_signal(|| false),
        outcome: use_signal(|| None),
        retained: use_signal(|| None),
        generation: use_signal(|| 0_u64),
        asked: use_signal(|| None),
        edited: use_signal(|| false),
        origin: use_signal(|| None),
        revision,
    };
    let live = try_use_context::<crate::live_updates::LiveState>();
    let send = use_callback(
        move |(sent_at, part, request): (u64, AttentionPart, MarkAttentionReadWire)| {
            let epoch = live
                .filter(|_| part == AttentionPart::Home)
                .map(|live| live.epoch);
            let sent_in = epoch.map(|epoch| *epoch.peek());
            spawn(async move {
                let result = send_mark(request).await;
                if epoch.map(|epoch| *epoch.peek()) != sent_in {
                    return;
                }
                state.settle(sent_at, part, result);
            });
        },
    );
    crate::work_mode::use_held_input(move || {
        held_by_marks((state.pending)(), state.retained.read().is_some())
    });
    AttentionMarks { state, send }
}

/// What the simple view would hide of a read mark: a request in flight, or
/// kept because its outcome is unknown, is one unconfirmed request (the mark
/// is sent as it is, never typed, so there is no unsent input).
fn held_by_marks(pending: bool, retained: bool) -> crate::work_mode::Held {
    crate::work_mode::Held {
        unsent: 0,
        unconfirmed: u32::from(pending || retained),
    }
}

impl AttentionMarks {
    /// Whether a request is in flight (read in a component, it follows it).
    pub(crate) fn pending(self) -> bool {
        (self.state.pending)()
    }

    /// Whether a request whose outcome is unknown waits to be sent again.
    pub(crate) fn can_resend(self) -> bool {
        (self.state.retained)().is_some() && !(self.state.pending)()
    }

    /// Sends the request whose outcome is unknown again, as it was (the same
    /// command id, whatever the list shows now); whether one was sent.
    pub(crate) fn resend(self, part: AttentionPart) -> bool {
        let kept = self.state.retained.peek().clone();
        match kept {
            Some(kept) => self.mark(part, kept.topic_id, kept.item_keys),
            None => false,
        }
    }

    /// How the last answer for `part` ended.
    fn outcome_for(self, part: AttentionPart) -> Option<MarkLine> {
        let (of, recorded) = (self.state.outcome)()?;
        if of != part {
            return None;
        }
        Some(match (recorded, (self.state.edited)()) {
            (true, _) => MarkLine::Recorded,
            (false, true) => MarkLine::Unconfirmed,
            (false, false) => MarkLine::Failed,
        })
    }

    /// Marks `keys` of the list of `scope` (`None`: the home list) as read,
    /// for `part`; whether a request was sent (none is while another is in
    /// flight, or with no key). A request that failed or was never answered
    /// is sent again as it was, and nothing else is sent until it is
    /// confirmed or sent again: its command id is the only one that can
    /// settle it, so a different request is refused with the earlier
    /// submission's own sentence.
    pub(crate) fn mark(self, part: AttentionPart, scope: Option<Uuid>, keys: Vec<String>) -> bool {
        self.send_request(part, scope, keys, None)
    }

    /// [`AttentionMarks::mark`] for a control of the list: the outcome line
    /// stands where `origin` says.
    fn mark_from(
        self,
        part: AttentionPart,
        scope: Option<Uuid>,
        keys: Vec<String>,
        origin: MarkOrigin,
    ) -> bool {
        self.send_request(part, scope, keys, Some(origin))
    }

    fn send_request(
        self,
        part: AttentionPart,
        scope: Option<Uuid>,
        keys: Vec<String>,
        from: Option<MarkOrigin>,
    ) -> bool {
        let MarkState {
            pending,
            outcome,
            retained,
            generation,
            asked,
            edited,
            origin,
            ..
        } = self.state;
        if *pending.peek() || keys.is_empty() {
            return false;
        }
        let kept = retained.peek().clone();
        let (mut pending, mut outcome, mut retained, mut asked) =
            (pending, outcome, retained, asked);
        let mut edited = edited;
        if let Some(from) = from {
            let mut origin = origin;
            origin.set(Some(from));
        }
        if let Some(kept) = &kept {
            if kept.topic_id != scope || kept.item_keys != keys {
                edited.set(true);
                outcome.set(Some((part, false)));
                asked.set(Some(part));
                return false;
            }
        }
        let request = kept.unwrap_or_else(|| MarkAttentionReadWire {
            command_id: Uuid::now_v7(),
            topic_id: scope,
            item_keys: keys,
        });
        edited.set(false);
        retained.set(Some(request.clone()));
        pending.set(true);
        outcome.set(None);
        asked.set(Some(part));
        let sent_at = *generation.peek();
        self.send.call((sent_at, part, request));
        true
    }

    /// A list that shows every key of the request not yet known to be
    /// recorded as read confirms it: the request is dropped, and so is a
    /// failure line (the answer was lost, the mark was not). Nothing is
    /// decided while a request is in flight.
    pub(crate) fn observe(self, list: &AttentionListWire) {
        let MarkState {
            pending,
            outcome,
            retained,
            ..
        } = self.state;
        if *pending.peek() {
            return;
        }
        let Some(request) = retained.peek().clone() else {
            return;
        };
        let recorded = request.item_keys.iter().all(|key| {
            list.items
                .iter()
                .any(|item| item.read && item.item_key == *key)
        });
        if recorded {
            let (mut retained, mut outcome, mut edited) = (retained, outcome, self.state.edited);
            retained.set(None);
            if matches!(*outcome.peek(), Some((_, false))) {
                outcome.set(None);
                edited.set(false);
            }
        }
    }

    /// What a coded refusal does: nothing stays, and the answer of a request
    /// still in flight settles nothing.
    pub(crate) fn reset(self) {
        let MarkState {
            pending,
            outcome,
            retained,
            generation,
            asked,
            edited,
            origin,
            ..
        } = self.state;
        let (mut pending, mut outcome, mut retained, mut generation, mut asked) =
            (pending, outcome, retained, generation, asked);
        let (mut edited, mut origin) = (edited, origin);
        generation += 1;
        pending.set(false);
        outcome.set(None);
        retained.set(None);
        asked.set(None);
        edited.set(false);
        origin.set(None);
    }

    /// The screen of `part` is gone: its outcome line no longer takes the
    /// focus, and a success it told is over (a failure or an unknown outcome
    /// with its resend control stays).
    fn leave(self, part: AttentionPart) {
        let mut asked = self.state.asked;
        asked
            .try_write()
            .map(|mut now| {
                if *now == Some(part) {
                    *now = None;
                }
            })
            .ok();
        let mut outcome = self.state.outcome;
        outcome
            .try_write()
            .map(|mut now| {
                if matches!(*now, Some((of, true)) if of == part) {
                    *now = None;
                }
            })
            .ok();
    }
}

/// Confirms a request whose answer was lost: whenever the list shows, or an
/// answer ends, [`AttentionMarks::observe`] looks at the list.
pub(crate) fn use_marks_observing(marks: AttentionMarks, list: Option<Rc<AttentionListWire>>) {
    use_effect(use_reactive!(|list| {
        let _ = marks.pending();
        if let Some(list) = list {
            marks.observe(&list);
        }
    }));
}

/// The outcome of the last mark of `part`, drawn where [`outcome_spot`] says
/// (one element at a time, so the id is unique). The focus on it and the
/// leave handling belong to [`AttentionSection`], which stays while the line
/// moves from one item to another.
#[component]
fn AttentionOutcome(part: AttentionPart, marks: AttentionMarks) -> Element {
    let t = use_text();
    let line = marks.outcome_for(part);
    // A request whose outcome is unknown can be sent again whatever is listed
    // now: its item may be gone, and absence is no confirmation.
    let resend =
        matches!(line, Some(MarkLine::Failed | MarkLine::Unconfirmed)) && marks.can_resend();
    let (tone, text) = match line {
        Some(MarkLine::Recorded) => (Tone::Success, t.get(Msg::AttentionMarked)),
        Some(MarkLine::Failed) => (Tone::Error, t.get(Msg::AttentionMarkFailed)),
        Some(MarkLine::Unconfirmed) => (Tone::Error, t.get(Msg::FormUnconfirmedEdited)),
        None => return rsx! {},
    };
    rsx! {
        FeedbackMessage {
            id: part.outcome_id(),
            tone,
            text: text.into_owned(),
            focusable: true,
        }
        if resend {
            div { class: "action-row",
                ActionControl {
                    id: "{part.outcome_id()}-resend",
                    label: t.get(Msg::AttentionMarkSendAgain).into_owned(),
                    kind: ActionKind::Secondary,
                    busy: marks.pending(),
                    onclick: move |_| {
                        marks.resend(part);
                    },
                }
            }
        }
    }
}

/// One attention list: the home list (S-01), the overview's list and the
/// impact area's items. All three draw the same items in the same order the
/// same way; the impact area shows the items that reach it and nothing else.
#[component]
pub(crate) fn AttentionSection(
    part: AttentionPart,
    view: AttentionView,
    marks: AttentionMarks,
    onretry: EventHandler<()>,
    /// The first item is marked as the next step, with the guidance that it
    /// is no order (the overview's list, the first thing on the screen).
    #[props(default)]
    lead: bool,
) -> Element {
    let t = use_text();
    let impact = part == AttentionPart::Impact;
    let heading_id = if impact {
        "impact-actions-heading"
    } else {
        "attention-heading"
    };
    let AttentionView {
        list,
        failed,
        announcement,
    } = view;
    let pending = marks.pending();
    let scope = list.as_deref().and_then(|list| list.scope_topic_id);
    let shown: Vec<AttentionItemWire> = list
        .as_deref()
        .map(|list| {
            list.items
                .iter()
                .filter(|item| !impact || reaches_impact(item))
                .cloned()
                .collect()
        })
        .unwrap_or_default();
    // The part's one outcome line: its focus, and the end of a success when
    // the screen goes, belong here (this component stays while the line
    // moves from item to item; the line's element does not).
    let focus = crate::section_scroll::use_focus_scope();
    use_effect(move || {
        if marks.outcome_for(part).is_none() || *marks.state.asked.peek() != Some(part) {
            return;
        }
        let mut asked = marks.state.asked;
        asked.set(None);
        let focus = focus.clone();
        spawn(async move {
            let _ = focus.focus_when_shown(part.outcome_id()).await;
        });
    });
    use_drop(move || marks.leave(part));
    let order: Rc<Vec<String>> = Rc::new(shown.iter().map(|item| item.item_key.clone()).collect());
    let origin = (marks.state.origin)();
    let spot = outcome_spot(origin.as_ref(), &order, !impact && list.is_some());
    let item_spot = match &spot {
        OutcomeSpot::Item(key) => Some(key.clone()),
        _ => None,
    };
    rsx! {
        section {
            id: if impact { "impact-actions" },
            class: "attention-list",
            "aria-labelledby": heading_id,
            "data-component": "attention-list",
            if impact {
                h3 { id: heading_id, class: "type-label", "{t.get(Msg::AttentionHeading)}" }
            } else {
                h2 { id: heading_id, class: "type-heading", "{t.get(Msg::AttentionHeading)}" }
            }
            p { class: "attention-list__note type-meta", "{t.get(Msg::AttentionIntro)}" }
            p { id: "attention-announcement", class: "attention-list__note", "aria-live": "polite", "{announcement}" }
            if failed {
                FeedbackMessage {
                    id: "attention-load-failed",
                    tone: Tone::Error,
                    text: t.get(Msg::AttentionLoadFailed).into_owned(),
                }
                div { class: "action-row",
                    ActionControl {
                        id: "attention-read-again",
                        stays_in_simple: true,
                        label: t.get(Msg::ReadAgain).into_owned(),
                        kind: ActionKind::Secondary,
                        onclick: move |_| onretry.call(()),
                    }
                }
            }
            if let Some(list) = list.as_deref() {
                if !impact {
                    p { class: "attention-list__note type-meta", "{settings_line(t, &list.settings)}" }
                    if part == AttentionPart::Home {
                        p { class: "attention-list__note type-meta", "{t.get(Msg::AttentionChangeHint)}" }
                    } else if let Some(scope) = list.scope_topic_id {
                        p {
                            crate::topic_links::InAppLink {
                                class: "link-control".to_owned(),
                                href: format!("/topics/{scope}/sharing-settings#notification-settings-heading"),
                                "{t.get(Msg::AttentionNotificationSettingsLink)}"
                            }
                        }
                    }
                    if !list.summaries.is_empty() {
                        ul { "aria-label": "{t.get(Msg::AttentionDailySummariesLabel)}", class: "item-list",
                            for summary in list.summaries.iter() {
                                li { "{summary_line(t, summary)}" }
                            }
                        }
                    }
                }
                if shown.is_empty() {
                    if impact {
                        p { id: "impact-no-actions", "{t.get(Msg::ImpactNoActions)}" }
                    } else {
                        p { "{t.get(Msg::AttentionNothing)}" }
                    }
                } else {
                    AttentionItems { part, items: shown, order, outcome_key: item_spot, marks, scope, lead }
                }
                if !impact && list.items.iter().any(|item| !item.read) {
                    div { class: "action-row",
                        ActionControl {
                            id: "attention-mark-all",
                            label: t.get(Msg::AttentionMarkAll).into_owned(),
                            kind: ActionKind::Secondary,
                            busy: pending,
                            onclick: {
                                let keys: Vec<String> = list
                                    .items
                                    .iter()
                                    .filter(|item| !item.read)
                                    .map(|item| item.item_key.clone())
                                    .collect();
                                move |_| {
                                    marks.mark_from(part, scope, keys.clone(), MarkOrigin::All);
                                }
                            },
                        }
                    }
                }
                if spot == OutcomeSpot::Control {
                    AttentionOutcome { part, marks }
                }
            } else if !failed {
                // The home list's loading line has no role (it is the page's
                // first content); a topic's parts say it as a status.
                p { role: if part != AttentionPart::Home { "status" }, class: "type-meta", "{t.get(Msg::AttentionLoading)}" }
            }
            if spot == OutcomeSpot::AfterList {
                AttentionOutcome { part, marks }
            }
        }
    }
}

/// The items of one part as a list. The part's outcome line is drawn inside
/// the item `outcome_key` names (the section decides where it stands: an item
/// may be replaced by a live read before its answer comes). `order` is the
/// keys of `items`. With `lead`, the first item is the next step.
#[component]
pub(crate) fn AttentionItems(
    part: AttentionPart,
    items: Vec<AttentionItemWire>,
    order: Rc<Vec<String>>,
    outcome_key: Option<String>,
    marks: AttentionMarks,
    scope: Option<Uuid>,
    #[props(default)] lead: bool,
) -> Element {
    let t = use_text();
    rsx! {
        ul { class: "item-list", "aria-label": "{t.get(Msg::AttentionItemsLabel)}",
            for (index , item) in items.into_iter().enumerate() {
                AttentionItem {
                    key: "{item.item_key}",
                    part,
                    scope,
                    outcome: outcome_key.as_deref() == Some(item.item_key.as_str()),
                    order: order.clone(),
                    item,
                    marks,
                    lead: lead && index == 0,
                }
            }
        }
    }
}

/// What a link of an item shows only in the exploration view: the evidence
/// area's records. The official view turns the exploration view on before the
/// link moves there.
fn link_reveals_exploration(link: &AttentionLinkWire) -> bool {
    matches!(link.screen, AttentionScreenWire::Topic)
        && crate::topic_links::anchor_area(&link.anchor, Area::Overview) == Area::Evidence
}

/// One item. The next step (`lead`) says so first, and after its links that
/// it is guidance rather than an order: every area and every allowed action
/// stays available.
#[component]
fn AttentionItem(
    part: AttentionPart,
    scope: Option<Uuid>,
    item: AttentionItemWire,
    marks: AttentionMarks,
    lead: bool,
    outcome: bool,
    order: Rc<Vec<String>>,
) -> Element {
    let t = use_text();
    let place = part.place();
    let reason_id = format!("attention-reason-{}", item.item_key);
    let heading = format!(
        "{} · {}",
        importance_label(t, item.importance),
        category_label(t, item.category)
    );
    let key = item.item_key.clone();
    let pending = marks.pending();
    let importance = match item.importance {
        AttentionImportanceWire::High => "high",
        AttentionImportanceWire::Normal => "normal",
    };
    rsx! {
        li {
            class: "attention-item",
            "data-item-key": "{item.item_key}",
            "data-read": "{item.read}",
            "data-importance": importance,
            "data-next-step": if lead { "true" },
            if lead {
                h3 { id: "next-step-heading", class: "type-label", "{t.get(Msg::NextStepHeading)}" }
            }
            p { class: "attention-item__label", "{heading}" }
            if part == AttentionPart::Home {
                p { class: "attention-item__meta", "{t.get(Msg::AttentionTopic(item.topic_title.clone()))}" }
            }
            p { id: "{reason_id}", class: "attention-item__row", "{t.get(Msg::AttentionReason(item.reason.clone()))}" }
            p { class: "attention-item__row", "{t.get(Msg::AttentionImpact(item.impact.clone()))}" }
            p { class: "attention-item__row", "{t.get(Msg::AttentionAction(item.action.clone()))}" }
            if let Some(premise) = &item.premise {
                p { class: "attention-item__row", "{premise_line(t, premise)}" }
            }
            if let Some(conditions) = &item.conditions {
                p { class: "attention-item__row", "{conditions_line(t, conditions)}" }
            }
            p { class: "attention-item__meta", "{t.get(Msg::AttentionSince(utc(item.since_micros, &t)))}" }
            p { class: "attention-item__state",
                if item.read { "{t.get(Msg::AttentionRead)}" } else { "{t.get(Msg::AttentionUnread)}" }
            }
            if !item.links.is_empty() || !item.read {
                div { class: "action-row attention-item__links",
                    for link in item.links.iter() {
                        crate::topic_links::InAppLink {
                            class: "link-control".to_owned(),
                            exploration: link_reveals_exploration(link),
                            href: link_href(place, item.topic_id, link),
                            "{link.label}"
                        }
                    }
                    if !item.read {
                        ActionControl {
                            id: "attention-mark-{item.item_key}",
                            label: t.get(Msg::AttentionMarkRead).into_owned(),
                            kind: ActionKind::Secondary,
                            busy: pending,
                            described_by: reason_id.clone(),
                            onclick: move |_| {
                                let origin = MarkOrigin::Item {
                                    key: key.clone(),
                                    order: order.as_ref().clone(),
                                };
                                marks.mark_from(part, scope, vec![key.clone()], origin);
                            },
                        }
                    }
                }
            }
            if lead {
                p { class: "type-meta", "{t.get(Msg::OverviewGuidance)}" }
            }
            if outcome {
                AttentionOutcome { part, marks }
            }
        }
    }
}

/// What the home list holds: the read of S-01 and its marks.
pub(crate) struct HomeAttention {
    pub(crate) view: AttentionView,
    /// The server answered that the section must not show (no session): the
    /// screen already says so.
    pub(crate) hidden: bool,
    pub(crate) read_again: Callback<()>,
}

/// Where the home list's read stands. The home read covers every topic of
/// the viewer and can take seconds, and a request the page no longer waits
/// for still holds one of the browser's few connections to the host until
/// the server answers it; so at most one read is under way at a time (its
/// pause, then its request until the answer, whatever the answer is). Every
/// reason to read that comes meanwhile (a live change, a reset, a confirmed
/// mark, Read again) makes one read after it, with the latest minimum; one
/// that comes during the pause goes with the read itself. Where the page
/// has a live connection, the first read waits for its first frame (the
/// connection's `Resync` cursor, read as the minimum) or a reset, so that
/// frame never makes a second read; in the browser it waits a few seconds
/// at most (`spoken`). Cursors are opaque tokens: no read is
/// skipped by comparing them.
#[derive(Debug, Default)]
struct HomeReads {
    /// The live connection has spoken (its first frame or a reset), the wait
    /// for its first frame ran out, or the page has none to wait for.
    live: bool,
    /// A read is under way and has not settled.
    busy: bool,
    /// A reason to read came that no read sent since answers.
    due: bool,
    /// The latest minimum asked for.
    minimum: Option<String>,
    /// A read has started on this page: every later one pauses first.
    started: bool,
}

/// What the home list does next.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum HomeReadStep {
    /// Start a read: pause first when `pause`, then send it with the minimum
    /// of [`HomeReads::send`].
    Start { pause: bool },
    /// Nothing to start: a read is under way, none is due, or the first one
    /// waits for the live connection.
    Idle,
}

impl HomeReads {
    /// A reason to read with `minimum`; `live` says that the live connection
    /// has spoken or that there is none.
    fn requested(&mut self, minimum: Option<String>, live: bool) -> HomeReadStep {
        self.minimum = minimum;
        self.due = true;
        self.live |= live;
        self.next()
    }

    /// The minimum of the read sent now: the latest asked for.
    fn send(&mut self) -> Option<String> {
        self.due = false;
        self.minimum.clone()
    }

    /// The first read waited long enough for the live connection's first
    /// frame: the read due starts without it. Once a read has started, or
    /// the connection has spoken, this changes nothing.
    #[cfg(any(feature = "web", test))]
    fn spoken(&mut self) -> HomeReadStep {
        self.live = true;
        self.next()
    }

    /// The read under way has its answer.
    fn settled(&mut self) -> HomeReadStep {
        self.busy = false;
        self.next()
    }

    fn next(&mut self) -> HomeReadStep {
        if self.busy || !self.due || !self.live {
            return HomeReadStep::Idle;
        }
        self.busy = true;
        HomeReadStep::Start {
            pause: std::mem::replace(&mut self.started, true),
        }
    }
}

/// One answer of the home list's read, with the access epoch in which it
/// was sent so data and feedback from older epochs cannot be shown.
type HomeRead = (u64, Result<(AttentionListWire, String), ServerFnError>);

/// The home list's read (S-01, every topic). The home is not a topic frame,
/// so the list's read and `marks` live in the home screen: leaving it drops
/// the read, and the next home read shows what an answer that came too late
/// recorded. `revision` is what `marks` counts its answers in.
pub(crate) fn use_home_attention(revision: Signal<u64>, marks: AttentionMarks) -> HomeAttention {
    // The shell connects the live updates in the browser, and only for a
    // signed-in person (`AppLayout`): only then does a first frame come.
    let signed_in = try_use_context::<Option<ideapot_wire::SignedInWire>>()
        .flatten()
        .is_some();
    use_home_attention_from(
        revision,
        marks,
        cfg!(feature = "web") && signed_in,
        |minimum| read_attention_reflected(None, minimum),
    )
}

/// [`use_home_attention`] with whether the page has a live connection whose
/// first frame the first read waits for (`connected`) and the reflected
/// read `fetch` makes (the tests stand in for both). The reads follow
/// [`HomeReads`].
fn use_home_attention_from<F, Fut>(
    revision: Signal<u64>,
    marks: AttentionMarks,
    connected: bool,
    fetch: F,
) -> HomeAttention
where
    F: Fn(Option<String>) -> Fut + Copy + 'static,
    Fut: Future<Output = Result<ideapot_wire::ReflectedReadWire<AttentionListWire>, ServerFnError>>
        + 'static,
{
    let t = use_text();
    let live = use_context::<crate::live_updates::LiveState>();
    let minimum = crate::live_updates::use_minimum(None, ATTENTION_KINDS);
    let reads = use_hook(|| Rc::new(std::cell::RefCell::new(HomeReads::default())));
    let response = use_signal(|| None::<HomeRead>);
    let mut again = use_signal(|| 0_u64);
    // Whether this home list has started its wait for the first frame.
    #[cfg(feature = "web")]
    let waiting = use_hook(|| Rc::new(std::cell::Cell::new(false)));
    use_effect(move || {
        let _ = revision();
        let _ = again();
        let minimum = minimum().cursor;
        let spoken = !connected || live.notification.peek().is_some() || *live.epoch.peek() > 0;
        let step = reads.borrow_mut().requested(minimum, spoken);
        if let HomeReadStep::Start { pause } = step {
            spawn(read_home_list(reads.clone(), pause, fetch, live, response));
        }
        // A stream that never brings a frame (one that cannot open, keeps
        // reconnecting or stays silent) does not keep the list from loading.
        #[cfg(feature = "web")]
        if !spoken && !waiting.replace(true) {
            spawn(read_home_list_without_first_frame(
                reads.clone(),
                fetch,
                live,
                response,
            ));
        }
    });
    let mut snapshot = use_signal(|| None::<Rc<AttentionListWire>>);
    // Only a new read replaces the list and its announcement.
    let mut applied = use_signal(|| None::<(AttentionListWire, String)>);
    let mut seen = use_signal(|| None::<BTreeSet<String>>);
    let mut announcement = use_signal(String::new);
    let mut shown_access = use_signal(|| (0_u64, false));
    let read_again = use_callback(move |()| again += 1);
    let response = response.read();
    let epoch = (live.epoch)();
    let response = response
        .as_ref()
        .filter(|(reset, _)| *reset == epoch)
        .map(|(_, result)| result);
    let hidden = matches!(
        response,
        Some(Err(error @ ServerFnError::ServerError { .. }))
            if crate::refusal::rejection_of(error).is(ideapot_wire::MessageCodeWire::Unauthenticated)
    );
    let (previous_epoch, was_hidden) = *shown_access.peek();
    if (previous_epoch, was_hidden) != (epoch, hidden) {
        shown_access.set((epoch, hidden));
    }
    if previous_epoch != epoch || (hidden && !was_hidden) {
        marks.reset();
        applied.set(None);
        seen.set(None);
        announcement.set(String::new());
        snapshot.set(None);
    }
    if let Some(value) = response.and_then(|result| result.as_ref().ok()) {
        if applied.peek().as_ref() != Some(value) {
            applied.set(Some(value.clone()));
            let (text, next) = announce(t, seen.peek().as_ref(), &value.0);
            seen.set(Some(next));
            announcement.set(text);
            snapshot.set(Some(Rc::new(value.0.clone())));
        }
    }
    let view = AttentionView {
        list: snapshot(),
        failed: matches!(response, Some(Err(_))),
        announcement: announcement(),
    };
    use_marks_observing(marks, view.list.clone());
    HomeAttention {
        view,
        hidden,
        read_again,
    }
}

/// Makes the home list's reads one after another, as long as [`HomeReads`]
/// has one due when the one under way settles.
async fn read_home_list<F, Fut>(
    reads: Rc<std::cell::RefCell<HomeReads>>,
    mut pause: bool,
    fetch: F,
    mut live: crate::live_updates::LiveState,
    mut response: Signal<Option<HomeRead>>,
) where
    F: Fn(Option<String>) -> Fut,
    Fut: Future<Output = Result<ideapot_wire::ReflectedReadWire<AttentionListWire>, ServerFnError>>,
{
    loop {
        pause_before_read(pause).await;
        let reset = *live.epoch.peek();
        let minimum = reads.borrow_mut().send();
        let result = crate::live_updates::read_reflected(|| fetch(minimum.clone())).await;
        // A reset while the read was under way (an access recheck, a closed
        // connection) makes its answer one from before the reset: it is
        // neither applied nor shown, and the read the reset asked for
        // follows it.
        if *live.epoch.peek() == reset {
            if let Ok((_, cursor)) = &result {
                if minimum.is_some() {
                    live.applied.set(Some(cursor.clone()));
                }
            }
            response.set(Some((reset, result)));
        }
        let step = reads.borrow_mut().settled();
        match step {
            HomeReadStep::Start { pause: next } => pause = next,
            HomeReadStep::Idle => return,
        }
    }
}

/// The pause before every read of the home list but the page's first.
#[cfg(feature = "web")]
const HOME_READ_PAUSE_MS: u32 = 300;

/// Waiting briefly before a read lets the rest of a burst of changes go with
/// it; the first read of the page does not wait.
async fn pause_before_read(pause: bool) {
    #[cfg(feature = "web")]
    if pause {
        gloo_timers::future::TimeoutFuture::new(HOME_READ_PAUSE_MS).await;
    }
    #[cfg(not(feature = "web"))]
    let _ = pause;
}

/// Starts the home list's first read without the live connection's first
/// frame once [`crate::live_updates::FIRST_FRAME_WAIT_MS`] have passed; the
/// minimum is the latest asked for (none when no frame came).
#[cfg(feature = "web")]
async fn read_home_list_without_first_frame<F, Fut>(
    reads: Rc<std::cell::RefCell<HomeReads>>,
    fetch: F,
    live: crate::live_updates::LiveState,
    response: Signal<Option<HomeRead>>,
) where
    F: Fn(Option<String>) -> Fut,
    Fut: Future<Output = Result<ideapot_wire::ReflectedReadWire<AttentionListWire>, ServerFnError>>,
{
    gloo_timers::future::TimeoutFuture::new(crate::live_updates::FIRST_FRAME_WAIT_MS).await;
    let step = reads.borrow_mut().spoken();
    if let HomeReadStep::Start { pause } = step {
        read_home_list(reads, pause, fetch, live, response).await;
    }
}

/// S-01: the viewer's attention list for every topic.
#[component]
pub fn AttentionList() -> Element {
    let revision = use_signal(|| 0_u64);
    let marks = use_attention_marks(revision);
    let home = use_home_attention(revision, marks);
    if home.hidden {
        return rsx! {};
    }
    rsx! {
        AttentionSection {
            part: AttentionPart::Home,
            view: home.view,
            marks,
            onretry: move |_| home.read_again.call(()),
        }
    }
}
/// One applied read of a topic's attention list.
pub(crate) type AttentionSnapshot = PanelSnapshot<AttentionListWire>;

/// How long the frame's attention read waits, after the first live change
/// it has not read yet, before it asks: the rest of a burst of changes goes
/// with that request (the read's [`crate::live_updates::Flight`] measures
/// it, so changes that keep coming do not put the request off).
pub(crate) const TOPIC_ATTENTION_PAUSE_MS: u32 = 300;

/// The reflected read the frame makes of its topic's list.
async fn read_topic_attention(
    topic_id: String,
    minimum: Option<String>,
) -> Result<ideapot_wire::ReflectedReadWire<AttentionListWire>, ServerFnError> {
    read_attention_reflected(Some(topic_id), minimum).await
}

/// The frame's attention read, made with the reflected read `fetch`: it
/// starts the first time the overview or the impact area opens
/// (`triggers.active`) and then again with a confirmed read mark
/// (`revision`), the header's Read again (`reload`) and every live change of
/// [`ATTENTION_KINDS`], whichever area is shown. A failed refresh keeps the
/// last applied list and a coded refusal (the bare `not found` included)
/// drops it and latches the frame. The tests stand in for the server's read.
pub(crate) fn use_attention_read_from<F, Fut>(
    topic_id: String,
    triggers: ReadTriggers,
    latch: Signal<FrameLatch>,
    fetch: F,
) -> PanelRead<AttentionSnapshot>
where
    F: Fn(String, Option<String>) -> Fut + Copy + 'static,
    Fut: Future<Output = Result<ideapot_wire::ReflectedReadWire<AttentionListWire>, ServerFnError>>
        + 'static,
{
    use_panel_read_while(
        FrameRead::Attention,
        ATTENTION_KINDS,
        topic_id,
        triggers,
        latch,
        fetch,
    )
}

/// What the topic frame owns of the attention list: the read, the flag that an
/// area that shows it has opened (the read waits for it), the read marks, the
/// keys already seen (so moving between areas never announces an item again)
/// and the live announcement.
#[derive(Clone, Copy)]
pub(crate) struct TopicAttention {
    pub(crate) read: PanelRead<AttentionSnapshot>,
    pub(crate) active: Signal<bool>,
    pub(crate) marks: AttentionMarks,
    pub(crate) seen: Signal<Option<BTreeSet<String>>>,
    pub(crate) announcement: Signal<String>,
}

/// The frame's attention state for `topic_id`; `read_again` is the header's
/// Read again.
pub(crate) fn use_topic_attention(
    topic_id: String,
    read_again: Signal<u64>,
    latch: Signal<FrameLatch>,
) -> TopicAttention {
    let active = use_signal(|| false);
    use_topic_attention_from(topic_id, read_again, latch, active, read_topic_attention)
}

/// [`use_topic_attention`] with the flag that an area that shows the list has
/// opened (`active`) and the reflected read it makes (the tests stand in for
/// both).
pub(crate) fn use_topic_attention_from<F, Fut>(
    topic_id: String,
    read_again: Signal<u64>,
    latch: Signal<FrameLatch>,
    active: Signal<bool>,
    fetch: F,
) -> TopicAttention
where
    F: Fn(String, Option<String>) -> Fut + Copy + 'static,
    Fut: Future<Output = Result<ideapot_wire::ReflectedReadWire<AttentionListWire>, ServerFnError>>
        + 'static,
{
    let t = use_text();
    let revision = use_signal(|| 0_u64);
    let marks = use_attention_marks(revision);
    let read = use_attention_read_from(
        topic_id,
        ReadTriggers {
            revision,
            reload: read_again,
            active: Some(active),
        },
        latch,
        fetch,
    );
    let mut seen = use_signal(|| None::<BTreeSet<String>>);
    let mut announcement = use_signal(String::new);
    // Every newly applied read is announced (or not) here, in the frame, once:
    // the keys seen are the frame's, not a screen's.
    let applied = read.snapshot();
    use_effect(use_reactive!(|applied| {
        let Some(snapshot) = applied else {
            return;
        };
        let (text, next) = announce(t, seen.peek().as_ref(), &snapshot.data);
        seen.set(Some(next));
        announcement.set(text);
    }));
    use_marks_observing(marks, read.snapshot().map(|snapshot| snapshot.data.clone()));
    TopicAttention {
        read,
        active,
        marks,
        seen,
        announcement,
    }
}

impl TopicAttention {
    /// What the screens show: the last applied list, the first read's failure
    /// and the announcement.
    pub(crate) fn view(self) -> AttentionView {
        let list = self.read.snapshot().map(|snapshot| snapshot.data.clone());
        AttentionView {
            failed: list.is_none() && self.read.failed(),
            list,
            announcement: (self.announcement)(),
        }
    }

    /// A coded refusal of the topic: nothing of the list, the marks or the
    /// announcements stays.
    pub(crate) fn reset(self) {
        self.marks.reset();
        let (mut seen, mut announcement) = (self.seen, self.announcement);
        seen.set(None);
        announcement.set(String::new());
    }
}

/// Lists and items the tests of this module and of the frame draw.
#[cfg(test)]
pub(crate) mod fixtures {
    use super::*;

    pub(crate) const TITLE: &str = "Pilot onboarding topic";

    pub(crate) fn settings(
        expert_requests: NotificationDeliveryWire,
        changes_affecting_me: NotificationDeliveryWire,
    ) -> NotificationSettingsWire {
        NotificationSettingsWire {
            expert_requests,
            changes_affecting_me,
        }
    }

    pub(crate) fn immediate() -> NotificationSettingsWire {
        settings(
            NotificationDeliveryWire::Immediate,
            NotificationDeliveryWire::Immediate,
        )
    }

    pub(crate) fn item(
        key: &str,
        category: AttentionCategoryWire,
        since_micros: i64,
    ) -> AttentionItemWire {
        AttentionItemWire {
            item_key: key.repeat(64 / key.len()),
            category,
            importance: if category == AttentionCategoryWire::DissentAndPremises {
                AttentionImportanceWire::High
            } else {
                AttentionImportanceWire::Normal
            },
            topic_id: Uuid::from_u128(7),
            topic_title: TITLE.into(),
            reason: format!("Reason {key}."),
            impact: format!("Impact {key}."),
            action: format!("Action {key}."),
            premise: None,
            conditions: None,
            links: vec![AttentionLinkWire {
                label: "Open the request".into(),
                anchor: "incoming-expert-question-r1".into(),
                screen: AttentionScreenWire::Topic,
            }],
            since_micros,
            read: false,
            announce: true,
        }
    }

    pub(crate) fn list(
        scope: Option<Uuid>,
        settings: NotificationSettingsWire,
        items: Vec<AttentionItemWire>,
    ) -> AttentionListWire {
        AttentionListWire {
            schema_version: 1,
            scope_topic_id: scope,
            read_at_micros: 0,
            settings,
            summaries: Vec::new(),
            items,
        }
    }

    /// A reflected read that never answers.
    pub(crate) async fn unanswered_list(
        _topic: String,
        _minimum: Option<String>,
    ) -> Result<ideapot_wire::ReflectedReadWire<AttentionListWire>, ServerFnError> {
        std::future::pending().await
    }
}

#[cfg(test)]
impl AttentionMarks {
    /// The marks' state as one line for a test to read.
    pub(crate) fn describe(self) -> String {
        let MarkState {
            pending,
            outcome,
            retained,
            generation,
            asked,
            ..
        } = self.state;
        format!(
            "pending={} outcome={:?} retained={} generation={} asked={:?}",
            pending.peek(),
            outcome.peek(),
            retained.peek().is_some(),
            generation.peek(),
            asked.peek(),
        )
    }

    /// A request whose answer was lost: its failure line and the request kept
    /// to be sent again.
    pub(crate) fn seed_unconfirmed(self, part: AttentionPart, request: MarkAttentionReadWire) {
        let (mut outcome, mut retained) = (self.state.outcome, self.state.retained);
        retained.set(Some(request));
        outcome.set(Some((part, false)));
    }

    /// A confirmed read mark, as far as the list's read is concerned: the
    /// marks' revision counts one more answer.
    pub(crate) fn bump_revision(self) {
        let mut revision = self.state.revision;
        revision += 1;
    }
}

#[cfg(test)]
mod tests {
    use super::fixtures::{immediate, item, list, settings, TITLE};
    use super::*;

    #[test]
    fn held_marks_count_pending_and_retained_requests_only_once() {
        use crate::work_mode::Held;
        assert_eq!(held_by_marks(false, false), Held::default());
        for (pending, retained) in [(true, false), (false, true), (true, true)] {
            assert_eq!(
                held_by_marks(pending, retained),
                Held {
                    unsent: 0,
                    unconfirmed: 1
                }
            );
        }
    }

    fn en() -> Text {
        Text::new(crate::i18n::UiLocale::En)
    }

    fn render<P: Clone + 'static>(root: fn(P) -> Element, props: P) -> String {
        let mut vdom = VirtualDom::new_with_props(root, props);
        vdom.rebuild_in_place();
        dioxus_ssr::render(&vdom)
    }

    #[component]
    fn SectionHarness(
        part: AttentionPart,
        list: Option<AttentionListWire>,
        failed: bool,
        announcement: String,
    ) -> Element {
        let marks = use_attention_marks(use_signal(|| 0_u64));
        let view = AttentionView {
            list: list.map(Rc::new),
            failed,
            announcement,
        };
        rsx! {
            AttentionSection {
                part,
                view,
                marks,
                onretry: move |_: ()| {},
            }
        }
    }

    fn render_section(home: bool, list: AttentionListWire) -> String {
        render_part(
            if home {
                AttentionPart::Home
            } else {
                AttentionPart::List
            },
            list,
        )
    }

    fn render_part(part: AttentionPart, list: AttentionListWire) -> String {
        render(
            SectionHarness,
            SectionHarnessProps {
                part,
                list: Some(list),
                failed: false,
                announcement: String::new(),
            },
        )
    }

    fn assert_in_order(html: &str, texts: &[&str]) {
        let mut from = 0;
        for text in texts {
            let at = html[from..]
                .find(text)
                .unwrap_or_else(|| panic!("{text} missing after {from}: {html}"));
            from += at + text.len();
        }
    }

    fn assert_quiet(html: &str) {
        for absent in ["<article", "role=\"status\"", "role=\"alert\""] {
            assert!(!html.contains(absent), "{absent}: {html}");
        }
    }

    fn full_item() -> AttentionItemWire {
        let mut full = item("a", AttentionCategoryWire::ExpertRequests, 2_000_000);
        full.premise = Some(AttentionPremiseWire {
            state: "Conditional assumption".into(),
            previous_state: Some("If premise".into()),
            condition: None,
        });
        full.conditions = Some("Keep the pilot small".into());
        full
    }

    #[test]
    fn s01_item_lines_follow_the_contract_order_with_topic_and_absolute_links() {
        let scope = None;
        let html = render_section(true, list(scope, immediate(), vec![full_item()]));
        let key = "a".repeat(64);
        assert_in_order(
            &html,
            &[
                "Needs your attention",
                "Only you can see this list. It shows what you can act on now. Marking an item as read does not remove it, and nothing here records understanding, stance or agreement.",
                "id=\"attention-announcement\"",
                "Notifications: Expert requests — Immediately · Changes that affect you — Immediately · Dissent and conditional premises — Always immediately",
                "Change them under Settings in any of your topics.",
                "aria-label=\"Attention items\"",
                &format!("data-item-key=\"{key}\""),
                "Normal · Expert requests",
                &format!("Topic: {TITLE}"),
                &format!("id=\"attention-reason-{key}\""),
                "Reason: Reason a.",
                "Impact: Impact a.",
                "Needed action: Action a.",
                "Premise: Conditional assumption (was If premise) · Condition: Unknown",
                "Conditions: Keep the pilot small",
                "Since 1970-01-01 00:00:02 UTC",
                "Unread",
                "href=\"/topic/00000000-0000-0000-0000-000000000007#incoming-expert-question-r1\"",
                "Open the request",
                &format!("aria-describedby=\"attention-reason-{key}\""),
                "Mark as read",
                "Mark all as read",
            ],
        );
        assert!(html.contains("aria-live=\"polite\""), "{html}");
        assert!(
            html.contains("aria-labelledby=\"attention-heading\""),
            "{html}"
        );
        assert!(html.contains("data-component=\"attention-list\""), "{html}");
        assert!(!html.contains("Notification settings<"), "{html}");
        assert_quiet(&html);
    }

    #[test]
    fn s02_items_have_no_topic_line_and_stay_on_the_topic_screen() {
        let scope = Uuid::from_u128(7);
        let html = render_section(false, list(Some(scope), immediate(), vec![full_item()]));
        assert!(!html.contains("Topic: "), "{html}");
        assert!(
            html.contains("href=\"#incoming-expert-question-r1\""),
            "{html}"
        );
        assert!(!html.contains("href=\"/topic/"), "{html}");
        assert!(
            html.contains(
                "href=\"/topics/00000000-0000-0000-0000-000000000007/sharing-settings#notification-settings-heading\""
            ),
            "{html}"
        );
        assert!(html.contains(">Notification settings</a>"), "{html}");
        assert!(!html.contains("Change them under Settings"), "{html}");
        assert_quiet(&html);
    }

    #[test]
    fn impact_links_open_the_s09_row_from_both_lists_after_the_existing_links() {
        let mut impact = full_item();
        impact.links.push(AttentionLinkWire {
            label: "Review the impact".into(),
            anchor: "impact-change-v5".into(),
            screen: AttentionScreenWire::Impact,
        });
        let href = "href=\"/topics/00000000-0000-0000-0000-000000000007/impact#impact-change-v5\"";
        let home = render_section(true, list(None, immediate(), vec![impact.clone()]));
        assert_in_order(
            &home,
            &[
                "href=\"/topic/00000000-0000-0000-0000-000000000007#incoming-expert-question-r1\"",
                "Open the request",
                href,
                "Review the impact",
                "Mark as read",
            ],
        );
        let scope = Uuid::from_u128(7);
        let topic = render_section(false, list(Some(scope), immediate(), vec![impact.clone()]));
        assert_in_order(
            &topic,
            &[
                "href=\"#incoming-expert-question-r1\"",
                "Open the request",
                href,
                "Review the impact",
            ],
        );
        assert!(!topic.contains("href=\"#impact-change-v5\""), "{topic}");
        assert!(!topic.contains("href=\"/topic/"), "{topic}");
        // The impact area: the S-09 row is on the page itself; a record of
        // the overview is a move to it.
        let area = render_part(
            AttentionPart::Impact,
            list(Some(scope), immediate(), vec![impact]),
        );
        assert_in_order(
            &area,
            &[
                "href=\"/topic/00000000-0000-0000-0000-000000000007#incoming-expert-question-r1\"",
                "Open the request",
                "href=\"#impact-change-v5\"",
                "Review the impact",
            ],
        );
        assert!(!area.contains(href), "{area}");
        assert_quiet(&home);
        assert_quiet(&topic);
        assert_quiet(&area);
    }

    #[test]
    fn no_link_is_named_like_the_topic_title() {
        for home in [true, false] {
            let html = render_section(home, list(None, immediate(), vec![full_item()]));
            assert!(!html.contains(&format!(">{TITLE}</a>")), "{html}");
        }
    }

    #[test]
    fn premise_and_conditions_lines_cover_unchanged_state_and_no_conditions() {
        let unchanged = AttentionPremiseWire {
            state: "If premise".into(),
            previous_state: Some("If premise".into()),
            condition: Some("C2-x".into()),
        };
        assert_eq!(
            premise_line(en(), &unchanged),
            "Premise: If premise · Condition: C2-x"
        );
        let first = AttentionPremiseWire {
            previous_state: None,
            ..unchanged
        };
        assert_eq!(
            premise_line(en(), &first),
            "Premise: If premise · Condition: C2-x"
        );
        assert_eq!(conditions_line(en(), ""), "Conditions: None");
        let mut decision = item("d", AttentionCategoryWire::DissentAndPremises, 1);
        decision.conditions = Some(String::new());
        let html = render_section(false, list(None, immediate(), vec![decision]));
        assert!(
            html.contains("Important · Dissent and conditional premises"),
            "{html}"
        );
        assert!(html.contains("Conditions: None"), "{html}");
        assert!(!html.contains("Premise:"), "{html}");
    }

    #[test]
    fn the_loading_line_is_a_status_on_a_topics_parts_and_has_no_role_on_the_home() {
        let loading = |part| {
            render(
                SectionHarness,
                SectionHarnessProps {
                    part,
                    list: None,
                    failed: false,
                    announcement: String::new(),
                },
            )
        };
        for part in [AttentionPart::List, AttentionPart::Impact] {
            let html = loading(part);
            assert!(
                html.contains(
                    "<p role=\"status\" class=\"type-meta\">Loading attention items…</p>"
                ),
                "{part:?}: {html}"
            );
        }
        // Positive control: the home's line is the plain one.
        let home = loading(AttentionPart::Home);
        assert!(
            home.contains("<p class=\"type-meta\">Loading attention items…</p>"),
            "{home}"
        );
    }

    #[test]
    fn read_items_keep_their_place_without_mark_buttons() {
        let mut read = item("b", AttentionCategoryWire::ChangesAffectingMe, 1);
        read.read = true;
        let html = render_section(false, list(None, immediate(), vec![read]));
        assert!(html.contains(">Read<"), "{html}");
        assert!(!html.contains("Unread"), "{html}");
        assert!(!html.contains("Mark as read"), "{html}");
        assert!(!html.contains("Mark all as read"), "{html}");
    }

    #[test]
    fn empty_list_summaries_loading_and_failure() {
        let mut empty = list(
            None,
            settings(
                NotificationDeliveryWire::DailySummary,
                NotificationDeliveryWire::Immediate,
            ),
            Vec::new(),
        );
        empty.summaries = vec![AttentionSummaryWire {
            category: AttentionCategoryWire::ExpertRequests,
            day: "2026-10-31".into(),
            count: 2,
        }];
        let html = render_section(true, empty);
        for text in [
            "Nothing needs your attention right now.",
            "Notifications: Expert requests — Once a day · Changes that affect you — Immediately",
            "aria-label=\"Daily summaries\"",
            "Daily summary for 2026-10-31 UTC — Expert requests: 2 item(s) from that day still need your attention.",
        ] {
            assert!(html.contains(text), "{text}: {html}");
        }
        assert!(!html.contains("Mark all as read"), "{html}");
        assert_quiet(&html);

        let loading = render(
            SectionHarness,
            SectionHarnessProps {
                part: AttentionPart::Home,
                list: None,
                failed: false,
                announcement: String::new(),
            },
        );
        assert!(loading.contains("Loading attention items…"), "{loading}");
        assert_quiet(&loading);

        let failed = render(
            SectionHarness,
            SectionHarnessProps {
                part: AttentionPart::Home,
                list: None,
                failed: true,
                announcement: String::new(),
            },
        );
        assert!(failed.contains("role=\"alert\""), "{failed}");
        assert!(
            failed.contains("Attention items could not be loaded."),
            "{failed}"
        );
        assert!(failed.contains(">Read again</button>"), "{failed}");
        assert!(!failed.contains("Loading attention items"), "{failed}");
    }

    #[test]
    fn first_load_announces_nothing_but_remembers_every_key() {
        let current = list(
            None,
            immediate(),
            vec![item("a", AttentionCategoryWire::DissentAndPremises, 5)],
        );
        let (text, seen) = announce(en(), None, &current);
        assert_eq!(text, "");
        assert!(seen.contains(&"a".repeat(64)));
    }

    #[test]
    fn only_the_most_recent_new_announced_item_is_announced() {
        let first = list(
            None,
            immediate(),
            vec![item("a", AttentionCategoryWire::ExpertRequests, 50)],
        );
        let (_, seen) = announce(en(), None, &first);
        let mut quiet = item("q", AttentionCategoryWire::ExpertRequests, 99);
        quiet.announce = false;
        let next = list(
            None,
            immediate(),
            vec![
                item("a", AttentionCategoryWire::ExpertRequests, 50),
                quiet,
                item("c", AttentionCategoryWire::ChangesAffectingMe, 9),
                item("b", AttentionCategoryWire::ExpertRequests, 5),
            ],
        );
        let (text, seen) = announce(en(), Some(&seen), &next);
        assert_eq!(text, "New for you: Changes that affect you — Reason c.");
        // The same items on the next read are no longer new.
        let (again, _) = announce(en(), Some(&seen), &next);
        assert_eq!(again, "");
    }

    #[test]
    fn daily_summary_categories_are_never_announced_but_dissent_always_is() {
        let daily = settings(
            NotificationDeliveryWire::DailySummary,
            NotificationDeliveryWire::DailySummary,
        );
        let (_, seen) = announce(en(), None, &list(None, daily, Vec::new()));
        let mut expert = item("e", AttentionCategoryWire::ExpertRequests, 10);
        expert.announce = false;
        // Even a stray announce flag does not override a daily summary.
        let changes = item("c", AttentionCategoryWire::ChangesAffectingMe, 20);
        let (text, _) = announce(
            en(),
            Some(&seen),
            &list(None, daily, vec![expert.clone(), changes.clone()]),
        );
        assert_eq!(text, "");
        let dissent = item("d", AttentionCategoryWire::DissentAndPremises, 1);
        let (text, _) = announce(
            en(),
            Some(&seen),
            &list(None, daily, vec![expert, changes, dissent]),
        );
        assert_eq!(
            text,
            "New for you: Dissent and conditional premises — Reason d."
        );
    }

    #[test]
    fn a_stated_execution_judgment_refreshes_the_list() {
        // A judge's statement ends the judge's execution item, and the
        // reconsideration that opens a request is an agreement change.
        for kind in [
            ChangeKind::Execution,
            ChangeKind::Agreement,
            ChangeKind::Topic,
        ] {
            assert!(ATTENTION_KINDS.contains(&kind), "{kind:?}");
        }
        assert!(!ATTENTION_KINDS.contains(&ChangeKind::Share));
    }

    #[test]
    fn a_participation_objection_refreshes_the_list() {
        assert!(ATTENTION_KINDS.contains(&ChangeKind::ParticipationScope));
    }

    #[test]
    fn a_concept_meaning_correction_refreshes_the_list() {
        assert!(ATTENTION_KINDS.contains(&ChangeKind::Concept));
    }

    #[test]
    fn connector_changes_refresh_the_list() {
        // An observation, adoption, loss, recovery or unconfirmed import is a
        // material change; a scope grant or revoke is a topic change.
        assert!(ATTENTION_KINDS.contains(&ChangeKind::Material));
        assert!(ATTENTION_KINDS.contains(&ChangeKind::Topic));
        assert!(!ATTENTION_KINDS.contains(&ChangeKind::Share));
    }

    #[test]
    fn client_relay_links_open_the_s11_record_from_both_lists() {
        let mut answer = item("k", AttentionCategoryWire::ChangesAffectingMe, 3);
        answer.links = vec![
            AttentionLinkWire {
                label: "Open the client statement".into(),
                anchor: "client-statement-1".into(),
                screen: AttentionScreenWire::ClientRelay,
            },
            AttentionLinkWire {
                label: "Review the impact".into(),
                anchor: "impact-change-v4".into(),
                screen: AttentionScreenWire::Impact,
            },
        ];
        let mut review = item("r", AttentionCategoryWire::ChangesAffectingMe, 2);
        review.links = vec![AttentionLinkWire {
            label: "Open the client response".into(),
            anchor: "client-review-2".into(),
            screen: AttentionScreenWire::ClientRelay,
        }];
        let relay = "/topics/00000000-0000-0000-0000-000000000007/client-relay";
        let scope = Uuid::from_u128(7);
        for (home, scope) in [(true, None), (false, Some(scope))] {
            let html = render_section(
                home,
                list(scope, immediate(), vec![answer.clone(), review.clone()]),
            );
            assert_in_order(
                &html,
                &[
                    &format!("href=\"{relay}#client-statement-1\""),
                    ">Open the client statement</a>",
                    "href=\"/topics/00000000-0000-0000-0000-000000000007/impact#impact-change-v4\"",
                    ">Review the impact</a>",
                    &format!("href=\"{relay}#client-review-2\""),
                    ">Open the client response</a>",
                ],
            );
            for absent in [
                "href=\"#client-",
                "href=\"/topic/00000000-0000-0000-0000-000000000007#client-",
                ">Client relay (S-11)</a>",
            ] {
                assert!(!html.contains(absent), "{absent}: {html}");
            }
            assert_quiet(&html);
        }
        // The impact area lists the answer (it names an S-09 row, now on the
        // page itself) and not the response (it reaches no row); the S-11
        // link is the same place.
        let area = render_part(
            AttentionPart::Impact,
            list(Some(scope), immediate(), vec![answer, review]),
        );
        assert_in_order(
            &area,
            &[
                &format!("href=\"{relay}#client-statement-1\""),
                ">Open the client statement</a>",
                "href=\"#impact-change-v4\"",
                ">Review the impact</a>",
            ],
        );
        for absent in ["Open the client response", "client-review-2"] {
            assert!(!area.contains(absent), "{absent}: {area}");
        }
        assert_quiet(&area);
    }

    #[test]
    fn a_client_relay_change_refreshes_the_list() {
        // An unmarked answer or response changes only the relay records.
        assert!(ATTENTION_KINDS.contains(&ChangeKind::ClientRelay));
    }

    #[test]
    fn artifact_and_delivery_changes_refresh_the_list() {
        // A draft's standing and an export, a delivery statement or a
        // re-delivery link change the items without any other kind.
        assert!(ATTENTION_KINDS.contains(&ChangeKind::Artifact));
        assert!(ATTENTION_KINDS.contains(&ChangeKind::Delivery));
    }

    #[test]
    fn artifact_and_handoff_links_open_the_s10_record_from_both_lists() {
        let mut draft = item("d", AttentionCategoryWire::ChangesAffectingMe, 3);
        draft.links = vec![
            AttentionLinkWire {
                label: "Open the draft".into(),
                anchor: "artifact-draft-ux-1".into(),
                screen: AttentionScreenWire::Artifacts,
            },
            AttentionLinkWire {
                label: "Review the impact".into(),
                anchor: "impact-change-v4".into(),
                screen: AttentionScreenWire::Impact,
            },
        ];
        let mut delivery = item("e", AttentionCategoryWire::ChangesAffectingMe, 2);
        delivery.links = vec![AttentionLinkWire {
            label: "Open the delivery record".into(),
            anchor: "handoff-record-2".into(),
            screen: AttentionScreenWire::Handoff,
        }];
        let topic = "/topics/00000000-0000-0000-0000-000000000007";
        let scope = Uuid::from_u128(7);
        for (home, scope) in [(true, None), (false, Some(scope))] {
            let html = render_section(
                home,
                list(scope, immediate(), vec![draft.clone(), delivery.clone()]),
            );
            assert_in_order(
                &html,
                &[
                    &format!("href=\"{topic}/artifacts#artifact-draft-ux-1\""),
                    ">Open the draft</a>",
                    &format!("href=\"{topic}/impact#impact-change-v4\""),
                    ">Review the impact</a>",
                    &format!("href=\"{topic}/handoff#handoff-record-2\""),
                    ">Open the delivery record</a>",
                ],
            );
            for absent in [
                "href=\"#artifact-draft-",
                "href=\"#handoff-record-",
                "href=\"/topic/00000000-0000-0000-0000-000000000007#handoff-record-",
            ] {
                assert!(!html.contains(absent), "{absent}: {html}");
            }
            assert_quiet(&html);
        }
        // The impact area lists the draft (it names an S-09 row, now on the
        // page itself) and not the delivery record (it reaches no row);
        // the S-10 link is the same place.
        let area = render_part(
            AttentionPart::Impact,
            list(Some(scope), immediate(), vec![draft, delivery]),
        );
        assert_in_order(
            &area,
            &[
                &format!("href=\"{topic}/artifacts#artifact-draft-ux-1\""),
                ">Open the draft</a>",
                "href=\"#impact-change-v4\"",
                ">Review the impact</a>",
            ],
        );
        for absent in ["Open the delivery record", "handoff-record-2"] {
            assert!(!area.contains(absent), "{absent}: {area}");
        }
        assert_quiet(&area);
    }

    #[component]
    fn KoreanSection(
        part: AttentionPart,
        list: Option<AttentionListWire>,
        failed: bool,
    ) -> Element {
        use_context_provider(|| crate::i18n::UiLocale::Ko);
        rsx! { SectionHarness { part, list, failed, announcement: String::new() } }
    }

    fn text_of(html: &str) -> String {
        let mut text = String::new();
        let mut in_tag = false;
        for ch in html.chars() {
            match ch {
                '<' => {
                    in_tag = true;
                    text.push(' ');
                }
                '>' => in_tag = false,
                _ if !in_tag => text.push(ch),
                _ => {}
            }
        }
        text.split_whitespace().collect::<Vec<_>>().join(" ")
    }

    /// Everything the section says itself is Korean; only what the server
    /// composed (titles, reasons, link labels, premise states) stays English.
    #[test]
    fn the_korean_section_has_no_english_outside_server_content() {
        let t = crate::i18n::Text::english();
        let mut decision = item("a", AttentionCategoryWire::DissentAndPremises, 1_000_000);
        decision.premise = Some(AttentionPremiseWire {
            state: "If premise".into(),
            previous_state: Some("Fact".into()),
            condition: Some("C2-x".into()),
        });
        decision.conditions = Some(String::new());
        let mut shown = list(
            None,
            settings(
                NotificationDeliveryWire::Immediate,
                NotificationDeliveryWire::DailySummary,
            ),
            vec![
                decision.clone(),
                item("b", AttentionCategoryWire::ExpertRequests, 2_000_000),
            ],
        );
        shown.summaries = vec![AttentionSummaryWire {
            category: AttentionCategoryWire::ExpertRequests,
            day: "2026-11-12".into(),
            count: 2,
        }];
        let html = render(
            KoreanSection,
            KoreanSectionProps {
                part: AttentionPart::Home,
                list: Some(shown),
                failed: false,
            },
        );
        let text = text_of(&html);
        for korean in [
            "내게 필요한 행동",
            "알림: 전문가 요청 — 즉시 · 나에게 영향을 주는 변경 — 하루에 한 번 · 반대 의견과 조건부 전제 — 항상 즉시",
            "내 사안 어디서든 설정에서 바꿀 수 있습니다.",
            "2026-11-12 UTC 일일 요약 — 전문가 요청: 그날의 항목 2개가 아직 내 행동을 기다립니다.",
            "중요 · 반대 의견과 조건부 전제",
            "이유: Reason a.",
            "영향: Impact a.",
            "필요한 행동: Action a.",
            "전제: If premise (이전: Fact) · 조건: C2-x",
            "조건: 없음",
            "읽지 않음",
            "읽음으로 표시",
            "모두 읽음으로 표시",
        ] {
            assert!(text.contains(korean), "{korean} missing: {text}");
        }
        let mut residue = text;
        for server in [
            TITLE,
            "Reason a.",
            "Reason b.",
            "Impact a.",
            "Impact b.",
            "Action a.",
            "Action b.",
            "Open the request",
            "2026-11-12",
            "If premise",
            "Fact",
            "C2-x",
            "UTC",
        ] {
            residue = residue.replace(server, " ");
        }
        residue = residue.replace(&crate::workbench::utc(1_000_000, &t), " ");
        residue = residue.replace(&crate::workbench::utc(2_000_000, &t), " ");
        assert!(
            !residue.chars().any(|c| c.is_ascii_alphabetic()),
            "English text outside server content: {residue}"
        );

        // The failed and loading states.
        let failed = render(
            KoreanSection,
            KoreanSectionProps {
                part: AttentionPart::Home,
                list: None,
                failed: true,
            },
        );
        let text = text_of(&failed);
        assert!(text.contains("행동 항목을 불러오지 못했습니다."), "{text}");
        assert!(text.contains("다시 읽기"), "{text}");
        let loading = render(
            KoreanSection,
            KoreanSectionProps {
                part: AttentionPart::Home,
                list: None,
                failed: false,
            },
        );
        assert!(text_of(&loading).contains("행동 항목을 불러오는 중…"));
    }

    // ── Links: one destination from every place ────────────────────────────

    const TOPIC_7: &str = "00000000-0000-0000-0000-000000000007";

    fn link(screen: AttentionScreenWire, anchor: &str) -> AttentionLinkWire {
        AttentionLinkWire {
            label: "Open".into(),
            anchor: anchor.into(),
            screen,
        }
    }

    const PLACES: [LinkPlace; 4] = [
        LinkPlace::Home,
        LinkPlace::Area(Area::Overview),
        LinkPlace::Area(Area::Evidence),
        LinkPlace::Area(Area::Impact),
    ];

    #[test]
    fn link_href_names_one_destination_per_place_and_screen() {
        let topic = Uuid::from_u128(7);
        let t = format!("/topics/{TOPIC_7}");
        let on_topic = format!("/topic/{TOPIC_7}");
        let request = Uuid::from_u128(5);
        let pseudonym = crate::form::record_anchor("incoming-request", &request);
        let incoming = format!("incoming-expert-question-{request}");
        // The server names a claim by its identifier; the page, by its pseudonym.
        let claim = Uuid::from_u128(0x0123_4567_89ab_cdef_0123_4567_89ab_cdef);
        let claim_anchor = crate::form::record_anchor("claim", &claim);
        // A connector item names its material the same way.
        let material = Uuid::from_u128(0xfedc_ba98_7654_3210_fedc_ba98_7654_3210);
        let material_anchor = crate::form::record_anchor("material", &material);
        let same = |address: String| [address.clone(), address.clone(), address.clone(), address];
        // The destinations per place: home, overview, evidence, impact.
        let rows: Vec<(AttentionScreenWire, String, [String; 4])> = vec![
            (
                AttentionScreenWire::Topic,
                "claim-0001".into(),
                [
                    format!("{t}/evidence#claim-0001"),
                    format!("{t}/evidence#claim-0001"),
                    "#claim-0001".into(),
                    format!("{t}/evidence#claim-0001"),
                ],
            ),
            (
                AttentionScreenWire::Topic,
                format!("claim-{claim}"),
                [
                    format!("{t}/evidence#{claim_anchor}"),
                    format!("{t}/evidence#{claim_anchor}"),
                    format!("#{claim_anchor}"),
                    format!("{t}/evidence#{claim_anchor}"),
                ],
            ),
            (
                AttentionScreenWire::Topic,
                format!("material-{material}"),
                [
                    format!("{t}/evidence#{material_anchor}"),
                    format!("{t}/evidence#{material_anchor}"),
                    format!("#{material_anchor}"),
                    format!("{t}/evidence#{material_anchor}"),
                ],
            ),
            (
                AttentionScreenWire::Topic,
                "material-not-a-uuid".into(),
                [
                    format!("{t}/evidence#material-not-a-uuid"),
                    format!("{t}/evidence#material-not-a-uuid"),
                    "#material-not-a-uuid".into(),
                    format!("{t}/evidence#material-not-a-uuid"),
                ],
            ),
            (
                AttentionScreenWire::Topic,
                "understanding".into(),
                same(format!("{t}/understanding")),
            ),
            (
                AttentionScreenWire::Topic,
                "decision".into(),
                same(format!("{t}/decision")),
            ),
            (
                AttentionScreenWire::Topic,
                "execution-1".into(),
                [
                    format!("{t}/impact#execution-1"),
                    format!("{t}/impact#execution-1"),
                    format!("{t}/impact#execution-1"),
                    "#execution-1".into(),
                ],
            ),
            (
                AttentionScreenWire::Topic,
                incoming,
                [
                    format!("{on_topic}#{pseudonym}"),
                    format!("#{pseudonym}"),
                    format!("{on_topic}#{pseudonym}"),
                    format!("{on_topic}#{pseudonym}"),
                ],
            ),
            (
                AttentionScreenWire::Impact,
                "impact-change-v5".into(),
                [
                    format!("{t}/impact#impact-change-v5"),
                    format!("{t}/impact#impact-change-v5"),
                    format!("{t}/impact#impact-change-v5"),
                    "#impact-change-v5".into(),
                ],
            ),
            (
                AttentionScreenWire::Impact,
                "impact-review".into(),
                [
                    format!("{t}/impact#impact-review"),
                    format!("{t}/impact#impact-review"),
                    format!("{t}/impact#impact-review"),
                    "#impact-review".into(),
                ],
            ),
            (
                AttentionScreenWire::ClientRelay,
                "client-statement-1".into(),
                same(format!("{t}/client-relay#client-statement-1")),
            ),
            (
                AttentionScreenWire::Artifacts,
                "artifact-draft-ux-1".into(),
                same(format!("{t}/artifacts#artifact-draft-ux-1")),
            ),
            (
                AttentionScreenWire::Handoff,
                "handoff-record-2".into(),
                same(format!("{t}/handoff#handoff-record-2")),
            ),
        ];
        for (screen, anchor, expected) in rows {
            for (place, expected) in PLACES.into_iter().zip(expected) {
                let href = link_href(place, topic, &link(screen, &anchor));
                assert_eq!(href, expected, "{place:?} {anchor}");
                assert!(!href.contains(&request.to_string()), "{href}");
                assert!(!href.contains(&claim.to_string()), "{href}");
                assert!(!href.contains(&material.to_string()), "{href}");
            }
        }
    }

    #[test]
    fn the_same_link_resolves_to_one_address_from_every_place() {
        let topic = Uuid::from_u128(7);
        let request = Uuid::from_u128(5);
        let page = |place: LinkPlace| match place {
            LinkPlace::Home => "/".to_owned(),
            LinkPlace::Area(Area::Overview) => format!("/topic/{TOPIC_7}"),
            LinkPlace::Area(Area::Impact) => format!("/topics/{TOPIC_7}/impact"),
            LinkPlace::Area(_) => unreachable!("no list is drawn there"),
        };
        // A fragment alone stays on the page it is drawn on.
        let resolved = |place: LinkPlace, link: &AttentionLinkWire| {
            let href = link_href(place, topic, link);
            if href.starts_with('#') {
                format!("{}{href}", page(place))
            } else {
                href
            }
        };
        for link in [
            link(AttentionScreenWire::Topic, "claim-0001"),
            link(AttentionScreenWire::Topic, "understanding"),
            link(AttentionScreenWire::Topic, "decision"),
            link(AttentionScreenWire::Topic, "execution-1"),
            link(
                AttentionScreenWire::Topic,
                &format!("incoming-expert-question-{request}"),
            ),
            link(
                AttentionScreenWire::Topic,
                &format!("material-{}", Uuid::from_u128(0x0abc_def0_1234)),
            ),
            link(AttentionScreenWire::Impact, "impact-change-v5"),
            link(AttentionScreenWire::ClientRelay, "client-statement-1"),
            link(AttentionScreenWire::Artifacts, "artifact-draft-ux-1"),
            link(AttentionScreenWire::Handoff, "handoff-record-2"),
        ] {
            let home = resolved(LinkPlace::Home, &link);
            for place in [
                LinkPlace::Area(Area::Overview),
                LinkPlace::Area(Area::Impact),
            ] {
                assert_eq!(resolved(place, &link), home, "{place:?} {}", link.anchor);
            }
        }
    }

    #[test]
    fn an_item_reaches_the_impact_area_only_through_its_links() {
        let with = |links: Vec<AttentionLinkWire>| {
            let mut shown = item("a", AttentionCategoryWire::ChangesAffectingMe, 1);
            shown.links = links;
            shown
        };
        assert!(reaches_impact(&with(vec![link(
            AttentionScreenWire::Impact,
            "impact-change-v5"
        )])));
        assert!(reaches_impact(&with(vec![link(
            AttentionScreenWire::Topic,
            "execution-1"
        )])));
        // A participation objection's own row is the impact area's too.
        assert!(reaches_impact(&with(vec![link(
            AttentionScreenWire::Topic,
            "impact-scope-objection-1"
        )])));
        // One link among others is enough.
        assert!(reaches_impact(&with(vec![
            link(AttentionScreenWire::Topic, "understanding"),
            link(AttentionScreenWire::Impact, "impact-review"),
        ])));
        // Positive controls: what other areas show does not reach it.
        for other in [
            vec![link(AttentionScreenWire::Topic, "claim-0001")],
            vec![link(AttentionScreenWire::Topic, "understanding")],
            vec![link(AttentionScreenWire::Topic, "decision")],
            vec![link(
                AttentionScreenWire::Topic,
                "incoming-expert-question-r1",
            )],
            vec![link(AttentionScreenWire::ClientRelay, "client-statement-1")],
            vec![link(AttentionScreenWire::Artifacts, "artifact-draft-ux-1")],
            vec![link(AttentionScreenWire::Handoff, "handoff-record-2")],
            Vec::new(),
        ] {
            assert!(!reaches_impact(&with(other.clone())), "{other:?}");
        }
    }

    // ── The one representation ─────────────────────────────────────────────

    fn full_impact_item() -> AttentionItemWire {
        let mut shown = full_item();
        shown
            .links
            .push(link(AttentionScreenWire::Impact, "impact-change-v5"));
        shown
    }

    /// The text of each line (`p`) of the first item of `html`.
    fn item_lines(html: &str) -> Vec<String> {
        let start = html.find("<li").expect("an item is drawn");
        let end = start + html[start..].find("</li>").expect("it ends");
        html[start..end]
            .split("<p")
            .skip(1)
            .map(|line| text_of(&format!("<p{}", line.split("</p>").next().unwrap_or(""))))
            .collect()
    }

    #[component]
    fn ItemsHarness(part: AttentionPart, items: Vec<AttentionItemWire>, lead: bool) -> Element {
        let marks = use_attention_marks(use_signal(|| 0_u64));
        let order = Rc::new(
            items
                .iter()
                .map(|item| item.item_key.clone())
                .collect::<Vec<String>>(),
        );
        rsx! { AttentionItems { part, items, order, marks, scope: Some(Uuid::from_u128(7)), lead } }
    }

    fn render_items(part: AttentionPart, items: Vec<AttentionItemWire>, lead: bool) -> String {
        render(ItemsHarness, ItemsHarnessProps { part, items, lead })
    }

    #[test]
    fn the_item_reads_the_same_on_every_part() {
        let shown = full_impact_item();
        let home = item_lines(&render_part(
            AttentionPart::Home,
            list(None, immediate(), vec![shown.clone()]),
        ));
        let scope = Some(Uuid::from_u128(7));
        let overview = item_lines(&render_part(
            AttentionPart::List,
            list(scope, immediate(), vec![shown.clone()]),
        ));
        let lead = render_items(AttentionPart::List, vec![shown.clone()], true);
        let next_step = item_lines(&lead);
        let impact = item_lines(&render_part(
            AttentionPart::Impact,
            list(scope, immediate(), vec![shown]),
        ));
        // Positive control: the lines are all there to be compared.
        assert_eq!(
            overview,
            [
                "Normal · Expert requests",
                "Reason: Reason a.",
                "Impact: Impact a.",
                "Needed action: Action a.",
                "Premise: Conditional assumption (was If premise) · Condition: Unknown",
                "Conditions: Keep the pilot small",
                "Since 1970-01-01 00:00:02 UTC",
                "Unread",
            ]
        );
        // The next step is the same item, marked first and followed by the
        // guidance that it is no order.
        assert_eq!(next_step[..next_step.len() - 1], overview);
        assert_eq!(
            next_step.last().map(String::as_str),
            Some("This is guidance, not an order: you can use every area and every action you are allowed without following it.")
        );
        let item = &lead[lead.find("<li").expect("an item")..];
        assert!(
            item.starts_with(
                "<li class=\"attention-item\" data-item-key=\"aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa\" data-read=\"false\" data-importance=\"normal\" data-next-step=\"true\"><h3 id=\"next-step-heading\" class=\"type-label\">Next step</h3><p class=\"attention-item__label\">"
            ),
            "{lead}"
        );
        assert_eq!(impact, overview);
        // Only the home list names the topic, between the category and the reason.
        let mut with_topic = overview.clone();
        with_topic.insert(1, format!("Topic: {TITLE}"));
        assert_eq!(home, with_topic);
    }

    #[test]
    fn read_and_importance_carry_no_agreement_marker() {
        let mut read = item("r", AttentionCategoryWire::DissentAndPremises, 3);
        read.read = true;
        let unread = item("u", AttentionCategoryWire::DissentAndPremises, 2);
        let normal = item("n", AttentionCategoryWire::ChangesAffectingMe, 1);
        let mut normal_read = item("m", AttentionCategoryWire::ChangesAffectingMe, 0);
        normal_read.read = true;
        let html = render_part(
            AttentionPart::List,
            list(
                Some(Uuid::from_u128(7)),
                immediate(),
                vec![read, unread, normal, normal_read],
            ),
        );
        // Every state and category line is the same element with the same
        // class, whether read or unread, important or normal.
        assert_eq!(
            html.matches("<p class=\"attention-item__state\">").count(),
            4,
            "{html}"
        );
        assert_eq!(
            html.matches("<p class=\"attention-item__label\">").count(),
            4,
            "{html}"
        );
        for text in ["Read", "Unread", "Important · ", "Normal · "] {
            assert!(html.contains(text), "{text}: {html}");
        }
        // Nothing marks an item with a symbol or a status message.
        for absent in [
            "feedback-message",
            "aria-hidden",
            "✓",
            "✕",
            "≠",
            "◇",
            "⊘",
            "▶",
            "--unread",
            "--important",
            "--read",
        ] {
            assert!(!html.contains(absent), "{absent}: {html}");
        }
    }

    #[test]
    fn the_attention_classes_draw_no_status_colour_or_symbol() {
        let css = include_str!("../../../style/tailwind.css");
        let start = css
            .find("  .attention-list {")
            .expect("the attention classes");
        let end = start
            + css[start..]
                .find("/* @design-components end */")
                .expect("the end of the component classes");
        let block = &css[start..end];
        for absent in [
            "--ds-color-success",
            "--ds-color-warning",
            "--ds-color-error",
            "--ds-color-primary",
            "::before",
            "::after",
            "content:",
        ] {
            assert!(!block.contains(absent), "{absent}");
        }
        // Read and unread, a date and a category share one rule.
        assert!(
            block.contains("  .attention-item__meta,\n  .attention-item__state {"),
            "{block}"
        );
    }

    #[test]
    fn the_impact_part_has_no_settings_summaries_or_mark_all() {
        let scope = Some(Uuid::from_u128(7));
        let mut shown = list(scope, immediate(), vec![full_impact_item()]);
        shown.summaries = vec![AttentionSummaryWire {
            category: AttentionCategoryWire::ExpertRequests,
            day: "2026-10-31".into(),
            count: 2,
        }];
        let area = render_part(AttentionPart::Impact, shown.clone());
        for absent in [
            "Notifications:",
            "Daily summaries",
            "Notification settings",
            "Mark all as read",
            "attention-mark-all",
            "id=\"attention-heading\"",
        ] {
            assert!(!area.contains(absent), "{absent}: {area}");
        }
        // What it does have: its own heading, the intro, the announcement
        // line and the items.
        assert_in_order(
            &area,
            &[
                "id=\"impact-actions\"",
                "aria-labelledby=\"impact-actions-heading\"",
                "id=\"impact-actions-heading\"",
                "Needs your attention",
                "nothing here records understanding, stance or agreement",
                "id=\"attention-announcement\"",
                "aria-label=\"Attention items\"",
                "data-item-key=",
                "Mark as read",
            ],
        );
        // Positive control: the overview's list has all of them.
        let overview = render_part(AttentionPart::List, shown);
        for present in [
            "Notifications:",
            "Daily summaries",
            "Notification settings",
            "Mark all as read",
        ] {
            assert!(overview.contains(present), "{present}: {overview}");
        }
        // Nothing reaching the area says so in the area's own sentence.
        let empty = list(
            scope,
            immediate(),
            vec![item("a", AttentionCategoryWire::ExpertRequests, 1)],
        );
        let area = render_part(AttentionPart::Impact, empty.clone());
        assert!(
            area.contains("<p id=\"impact-no-actions\">Nothing here needs your action.</p>"),
            "{area}"
        );
        assert!(!area.contains("data-item-key"), "{area}");
        assert!(
            !area.contains("Nothing needs your attention right now."),
            "{area}"
        );
        // Positive control: the overview shows the same item.
        let overview = render_part(AttentionPart::List, empty);
        assert!(overview.contains("data-item-key"), "{overview}");
        assert!(!overview.contains("impact-no-actions"), "{overview}");
    }

    // ── Links that turn the exploration view on ────────────────────────────

    #[derive(Routable, Clone, PartialEq)]
    enum WayRoute {
        #[route("/")]
        Items {},
        #[route("/topics/:topic_id/evidence")]
        EvidenceArrival { topic_id: String },
        #[route("/topics/:topic_id/understanding")]
        UnderstandingArrival { topic_id: String },
    }

    #[component]
    fn Items() -> Element {
        let mut shown = item("a", AttentionCategoryWire::ChangesAffectingMe, 1);
        shown.links = vec![
            link(AttentionScreenWire::Topic, "claim-0001"),
            link(AttentionScreenWire::Topic, "understanding"),
        ];
        let marks = use_attention_marks(use_signal(|| 0_u64));
        let view = AttentionView {
            list: Some(Rc::new(list(
                Some(Uuid::from_u128(7)),
                immediate(),
                vec![shown],
            ))),
            failed: false,
            announcement: String::new(),
        };
        rsx! {
            AttentionSection {
                part: AttentionPart::List,
                view,
                marks,
                onretry: move |_: ()| {},
            }
        }
    }

    #[component]
    fn EvidenceArrival(topic_id: String) -> Element {
        rsx! { p { "arrived=evidence of {topic_id}" } }
    }

    #[component]
    fn UnderstandingArrival(topic_id: String) -> Element {
        rsx! { p { "arrived=understanding of {topic_id}" } }
    }

    #[component]
    fn WayRoot() -> Element {
        use_hook(|| {
            dioxus::history::provide_history_context(Rc::new(
                dioxus::history::MemoryHistory::with_initial_path("/"),
            ))
        });
        rsx! { Router::<WayRoute> {} }
    }

    /// Clicks the link to `href` (its registered listener, as the browser
    /// would) with the topic's content view at `view`; the view after the
    /// click and where the router went.
    fn follow(
        href: &str,
        view: crate::context_header::ContentView,
    ) -> (crate::context_header::ContentView, String) {
        use dioxus::html::{PlatformEventData, SerializedHtmlEventConverter, SerializedMouseData};
        dioxus::html::set_event_converter(Box::new(SerializedHtmlEventConverter));
        let mut dom = VirtualDom::new(WayRoot);
        crate::test_support::provide_frame_roots(&mut dom);
        let context = dom.in_scope(
            ScopeId::ROOT,
            consume_context::<crate::context_header::TopicContext>,
        );
        dom.in_runtime(|| {
            let mut shown = context.view;
            shown.set(view);
        });
        let mutations = dom.rebuild_to_vec();
        let element = mutations
            .edits
            .iter()
            .find_map(|edit| match edit {
                dioxus::dioxus_core::Mutation::SetAttribute {
                    name: "href",
                    value: dioxus::dioxus_core::AttributeValue::Text(value),
                    id: element,
                    ..
                } if value == href => Some(*element),
                _ => None,
            })
            .unwrap_or_else(|| panic!("{href} is drawn"));
        for _ in 0..8 {
            dom.render_immediate(&mut dioxus::dioxus_core::NoOpMutations);
        }
        let data = PlatformEventData::new(Box::new(SerializedMouseData::default()));
        dom.runtime()
            .handle_event("click", Event::new(Rc::new(data), true).into_any(), element);
        for _ in 0..8 {
            dom.render_immediate(&mut dioxus::dioxus_core::NoOpMutations);
        }
        let shown = dom.in_runtime(|| *context.view.peek());
        (shown, dioxus_ssr::render(&dom))
    }

    #[test]
    fn evidence_links_turn_the_exploration_view_on() {
        use crate::context_header::ContentView;
        // From the official view the evidence area is reached in the
        // exploration view, which shows the record.
        let claim = format!("/topics/{TOPIC_7}/evidence#claim-0001");
        let (view, html) = follow(&claim, ContentView::Official);
        assert!(html.contains("arrived=evidence"), "{html}");
        assert_eq!(view, ContentView::Exploration);
        // Positive control: the understanding area shows the same in both
        // views, so its link moves without changing the view.
        let (view, html) = follow(
            &format!("/topics/{TOPIC_7}/understanding"),
            ContentView::Official,
        );
        assert!(html.contains("arrived=understanding"), "{html}");
        assert_eq!(view, ContentView::Official);
    }

    // ── The read-mark requests (the server stands in) ──────────────────────

    /// The requests the tests hold back and the answers they give.
    #[cfg(feature = "server")]
    #[derive(Default)]
    pub(super) struct HeldMarks {
        sent: Vec<MarkAttentionReadWire>,
        answers: Vec<Option<u8>>,
        waiting: Vec<std::task::Waker>,
    }

    #[cfg(feature = "server")]
    thread_local! {
        static HELD_MARKS: std::cell::RefCell<Option<Rc<std::cell::RefCell<HeldMarks>>>> =
            const { std::cell::RefCell::new(None) };
    }

    /// A request's answer as the tests hand it back.
    #[cfg(feature = "server")]
    type HeldAnswer = std::pin::Pin<Box<dyn Future<Output = Result<(), ServerFnError>>>>;

    /// The answer a read-mark request waits for instead of the server's,
    /// while a test holds the requests back ([`hold_marks`]).
    #[cfg(feature = "server")]
    pub(super) fn held_mark_answer(request: &MarkAttentionReadWire) -> Option<HeldAnswer> {
        let held = HELD_MARKS.with(|slot| slot.borrow().clone())?;
        let number = {
            let mut held = held.borrow_mut();
            held.sent.push(request.clone());
            held.answers.push(None);
            held.sent.len() - 1
        };
        Some(Box::pin(std::future::poll_fn(move |context| {
            let mut held = held.borrow_mut();
            match held.answers[number] {
                Some(1) => std::task::Poll::Ready(Ok(())),
                Some(2) => std::task::Poll::Ready(Err(crate::test_support::coded(
                    ideapot_wire::MessageCodeWire::NotFound,
                ))),
                Some(_) => std::task::Poll::Ready(Err(ServerFnError::Request(
                    dioxus::fullstack::RequestError::Request("offline".into()),
                ))),
                None => {
                    held.waiting.push(context.waker().clone());
                    std::task::Poll::Pending
                }
            }
        })))
    }

    #[cfg(feature = "server")]
    fn hold_marks() -> Rc<std::cell::RefCell<HeldMarks>> {
        let held = Rc::new(std::cell::RefCell::new(HeldMarks::default()));
        HELD_MARKS.with(|slot| *slot.borrow_mut() = Some(held.clone()));
        held
    }

    /// Answers request `number`: recorded, or the server not reached (the
    /// outcome is unknown).
    #[cfg(feature = "server")]
    fn answer_mark(held: &Rc<std::cell::RefCell<HeldMarks>>, number: usize, recorded: bool) {
        give_answer(held, number, u8::from(recorded));
    }

    /// Answers request `number` with the server's `not found`: nothing was
    /// recorded (a refusal, not an unknown outcome).
    #[cfg(feature = "server")]
    fn refuse_mark(held: &Rc<std::cell::RefCell<HeldMarks>>, number: usize) {
        give_answer(held, number, 2);
    }

    #[cfg(feature = "server")]
    fn give_answer(held: &Rc<std::cell::RefCell<HeldMarks>>, number: usize, answer: u8) {
        let waiting = {
            let mut held = held.borrow_mut();
            held.answers[number] = Some(answer);
            std::mem::take(&mut held.waiting)
        };
        for waker in waiting {
            waker.wake();
        }
    }

    #[cfg(feature = "server")]
    async fn drive(dom: &mut VirtualDom) {
        for _ in 0..12 {
            tokio::select! {
                biased;
                () = dom.wait_for_work() => {}
                () = tokio::task::yield_now() => {}
            }
            dom.render_immediate(&mut dioxus::dioxus_core::NoOpMutations);
        }
    }

    /// What a test hands the harnesses and reads back.
    #[cfg(feature = "server")]
    #[derive(Clone, Copy)]
    struct MarksProbe {
        marks: Signal<Option<AttentionMarks>>,
        revision: Signal<u64>,
        list: Signal<Option<Rc<AttentionListWire>>>,
        show: Signal<bool>,
        /// The letter of the list's first item, the next step (none: nothing
        /// is listed).
        first: Signal<Option<&'static str>>,
    }

    /// The marks of the frame or the home list, and a list shown to them.
    #[cfg(feature = "server")]
    #[component]
    fn MarksHarness() -> Element {
        let probe = use_context::<MarksProbe>();
        let marks = use_attention_marks(probe.revision);
        use_hook(|| {
            let mut handed = probe.marks;
            handed.set(Some(marks));
        });
        use_marks_observing(marks, (probe.list)());
        // The screens that show the marks: the overview's one list (its first
        // item the next step) and the impact area's part.
        let first_letter = (probe.first)();
        // No first letter: nothing is listed at all (the item is gone).
        let mut items = Vec::new();
        if let Some(letter) = first_letter {
            items.push(item(letter, AttentionCategoryWire::ExpertRequests, 2));
            items.push(item("b", AttentionCategoryWire::ExpertRequests, 1));
        }
        let shown = list(Some(Uuid::from_u128(7)), immediate(), items);
        let view = AttentionView {
            list: Some(Rc::new(shown)),
            failed: false,
            announcement: String::new(),
        };
        rsx! {
            if (probe.show)() {
                AttentionSection {
                    part: AttentionPart::List,
                    view: view.clone(),
                    marks,
                    onretry: move |_: ()| {},
                    lead: true,
                }
                AttentionSection {
                    part: AttentionPart::Impact,
                    view,
                    marks,
                    onretry: move |_: ()| {},
                }
            }
        }
    }

    #[cfg(feature = "server")]
    fn marks_dom() -> (VirtualDom, MarksProbe, AttentionMarks) {
        let (dom, probe, marks, _) = marks_dom_with_buttons();
        (dom, probe, marks)
    }

    /// [`marks_dom`] and the buttons the screens drew, by their ids.
    #[cfg(feature = "server")]
    fn marks_dom_with_buttons() -> (
        VirtualDom,
        MarksProbe,
        AttentionMarks,
        Vec<(String, dioxus::dioxus_core::ElementId)>,
    ) {
        let mut dom = VirtualDom::new(MarksHarness);
        let probe = dom.in_scope(ScopeId::ROOT, || MarksProbe {
            marks: Signal::new(None),
            revision: Signal::new(0),
            list: Signal::new(None),
            show: Signal::new(true),
            first: Signal::new(Some("a")),
        });
        dom.provide_root_context(probe);
        let mutations = dom.rebuild_to_vec();
        let buttons = mutations
            .edits
            .iter()
            .filter_map(|edit| match edit {
                dioxus::dioxus_core::Mutation::SetAttribute {
                    name: "id",
                    value: dioxus::dioxus_core::AttributeValue::Text(value),
                    id,
                    ..
                } if value.starts_with("attention-mark-") => Some((value.clone(), *id)),
                _ => None,
            })
            .collect();
        let marks = dom
            .in_runtime(|| *probe.marks.peek())
            .expect("the harness hands over its marks");
        (dom, probe, marks, buttons)
    }

    /// Presses the button `element` (its registered listener, as the browser
    /// would).
    #[cfg(feature = "server")]
    fn press(dom: &mut VirtualDom, element: dioxus::dioxus_core::ElementId) {
        use dioxus::html::{PlatformEventData, SerializedHtmlEventConverter, SerializedMouseData};
        dioxus::html::set_event_converter(Box::new(SerializedHtmlEventConverter));
        let data = PlatformEventData::new(Box::new(SerializedMouseData::default()));
        dom.runtime()
            .handle_event("click", Event::new(Rc::new(data), true).into_any(), element);
    }

    #[cfg(feature = "server")]
    fn topic() -> Option<Uuid> {
        Some(Uuid::from_u128(7))
    }

    #[cfg(feature = "server")]
    fn key(letter: &str) -> String {
        letter.repeat(64)
    }

    #[cfg(feature = "server")]
    #[tokio::test(flavor = "current_thread")]
    async fn a_failed_mark_is_sent_again_with_the_same_command() {
        let held = hold_marks();
        let (mut dom, probe, marks) = marks_dom();
        assert!(dom.in_runtime(|| marks.mark(AttentionPart::List, topic(), vec![key("a")])));
        drive(&mut dom).await;
        // One request at a time.
        assert!(!dom.in_runtime(|| marks.mark(AttentionPart::List, topic(), vec![key("a")])));
        assert_eq!(held.borrow().sent.len(), 1);
        // The server is not reached: the failure shows, the request is kept
        // and the list is read again all the same.
        answer_mark(&held, 0, false);
        drive(&mut dom).await;
        let line = dom.in_runtime(|| marks.describe());
        assert!(
            line.contains("pending=false outcome=Some((List, false)) retained=true"),
            "{line}"
        );
        assert_eq!(dom.in_runtime(|| *probe.revision.peek()), 1);
        // Pressing again sends the same command for the same keys.
        assert!(dom.in_runtime(|| marks.mark(AttentionPart::List, topic(), vec![key("a")])));
        drive(&mut dom).await;
        {
            let held = held.borrow();
            assert_eq!(held.sent.len(), 2);
            assert_eq!(held.sent[1].command_id, held.sent[0].command_id);
            assert_eq!(held.sent[1].item_keys, vec![key("a")]);
            assert_eq!(held.sent[1].topic_id, topic());
        }
        answer_mark(&held, 1, true);
        drive(&mut dom).await;
        let line = dom.in_runtime(|| marks.describe());
        assert!(
            line.contains("pending=false outcome=Some((List, true)) retained=false"),
            "{line}"
        );
        assert_eq!(dom.in_runtime(|| *probe.revision.peek()), 2);

        // An unconfirmed request is the only thing that can be sent: lost
        // mark A, then marking B is refused with the earlier submission's
        // sentence and nothing is sent; A sent again confirms with its
        // original command id; then B can be marked as a new command.
        assert!(dom.in_runtime(|| marks.mark(AttentionPart::List, topic(), vec![key("a")])));
        drive(&mut dom).await;
        answer_mark(&held, 2, false);
        drive(&mut dom).await;
        assert!(!dom.in_runtime(|| marks.mark(AttentionPart::List, topic(), vec![key("b")])));
        drive(&mut dom).await;
        assert_eq!(held.borrow().sent.len(), 3, "nothing is sent for B");
        let html = dioxus_ssr::render(&dom);
        assert!(
            html.contains("The earlier submission is not confirmed yet. Submit it unchanged to confirm it before changing anything."),
            "{html}"
        );
        let line = dom.in_runtime(|| marks.describe());
        assert!(
            line.contains("pending=false") && line.contains("retained=true"),
            "{line}"
        );
        assert!(dom.in_runtime(|| marks.mark(AttentionPart::List, topic(), vec![key("a")])));
        drive(&mut dom).await;
        {
            let held = held.borrow();
            assert_eq!(held.sent.len(), 4);
            assert_eq!(held.sent[3].command_id, held.sent[2].command_id);
            assert_eq!(held.sent[3].item_keys, vec![key("a")]);
        }
        answer_mark(&held, 3, true);
        drive(&mut dom).await;
        assert!(dom.in_runtime(|| marks.mark(AttentionPart::List, topic(), vec![key("b")])));
        drive(&mut dom).await;
        let held = held.borrow();
        assert_eq!(held.sent.len(), 5);
        assert_ne!(held.sent[4].command_id, held.sent[3].command_id);
        assert_eq!(held.sent[4].item_keys, vec![key("b")]);
    }

    #[cfg(feature = "server")]
    #[tokio::test(flavor = "current_thread")]
    async fn a_read_showing_every_retained_key_read_settles_a_lost_mark() {
        let held = hold_marks();
        let (mut dom, probe, marks) = marks_dom();
        let keys = vec![key("a"), key("b")];
        assert!(dom.in_runtime(|| marks.mark(AttentionPart::List, topic(), keys.clone())));
        drive(&mut dom).await;
        // The answer is lost: the failure shows and the request is kept.
        answer_mark(&held, 0, false);
        drive(&mut dom).await;
        let line = dom.in_runtime(|| marks.describe());
        assert!(
            line.contains("outcome=Some((List, false)) retained=true"),
            "{line}"
        );
        // A read that shows only one of the keys read decides nothing.
        let shown = |read: &[&str]| {
            let mut shown = list(
                topic(),
                immediate(),
                vec![
                    item("a", AttentionCategoryWire::ExpertRequests, 2),
                    item("b", AttentionCategoryWire::ExpertRequests, 1),
                ],
            );
            for item in &mut shown.items {
                item.read = read.iter().any(|letter| key(letter) == item.item_key);
            }
            Some(Rc::new(shown))
        };
        dom.in_runtime(|| {
            let mut list = probe.list;
            list.set(shown(&["a"]));
        });
        drive(&mut dom).await;
        let line = dom.in_runtime(|| marks.describe());
        assert!(
            line.contains("outcome=Some((List, false)) retained=true"),
            "{line}"
        );
        // A read that shows every one of them read confirms the mark: the
        // request and the failure line are gone.
        dom.in_runtime(|| {
            let mut list = probe.list;
            list.set(shown(&["a", "b"]));
        });
        drive(&mut dom).await;
        let line = dom.in_runtime(|| marks.describe());
        assert!(
            line.contains("pending=false outcome=None retained=false"),
            "{line}"
        );
    }

    #[cfg(feature = "server")]
    #[tokio::test(flavor = "current_thread")]
    async fn a_read_decides_nothing_while_a_request_is_in_flight() {
        let held = hold_marks();
        let (mut dom, probe, marks) = marks_dom();
        assert!(dom.in_runtime(|| marks.mark(AttentionPart::List, topic(), vec![key("a")])));
        drive(&mut dom).await;
        let mut read = item("a", AttentionCategoryWire::ExpertRequests, 2);
        read.read = true;
        dom.in_runtime(|| {
            let mut list = probe.list;
            list.set(Some(Rc::new(list_of(read))));
        });
        drive(&mut dom).await;
        let line = dom.in_runtime(|| marks.describe());
        assert!(
            line.contains("pending=true outcome=None retained=true"),
            "{line}"
        );
        answer_mark(&held, 0, true);
        drive(&mut dom).await;
    }

    #[cfg(feature = "server")]
    fn list_of(read: AttentionItemWire) -> AttentionListWire {
        list(topic(), immediate(), vec![read])
    }

    #[cfg(feature = "server")]
    #[tokio::test(flavor = "current_thread")]
    async fn a_mark_answer_after_a_reset_settles_nothing() {
        let held = hold_marks();
        let (mut dom, probe, marks) = marks_dom();
        assert!(dom.in_runtime(|| marks.mark(AttentionPart::List, topic(), vec![key("a")])));
        drive(&mut dom).await;
        // A refusal clears the marks while the request is in flight.
        dom.in_runtime(|| marks.reset());
        drive(&mut dom).await;
        answer_mark(&held, 0, true);
        drive(&mut dom).await;
        let line = dom.in_runtime(|| marks.describe());
        assert!(
            line.contains("pending=false outcome=None retained=false generation=1 asked=None"),
            "{line}"
        );
        // The late answer did not even ask for a read.
        assert_eq!(dom.in_runtime(|| *probe.revision.peek()), 0);
        // Positive control: one sent after the reset settles.
        assert!(dom.in_runtime(|| marks.mark(AttentionPart::List, topic(), vec![key("a")])));
        drive(&mut dom).await;
        answer_mark(&held, 1, true);
        drive(&mut dom).await;
        assert_eq!(dom.in_runtime(|| *probe.revision.peek()), 1);
        let line = dom.in_runtime(|| marks.describe());
        assert!(line.contains("outcome=Some((List, true))"), "{line}");
    }

    #[cfg(feature = "server")]
    #[tokio::test(flavor = "current_thread")]
    async fn the_outcome_shows_only_in_the_part_that_marked() {
        let held = hold_marks();
        let (mut dom, _probe, marks) = marks_dom();
        // The impact area's part is marked: its outcome line is drawn, the
        // overview list's is not.
        assert!(dom.in_runtime(|| marks.mark(AttentionPart::Impact, topic(), vec![key("a")])));
        drive(&mut dom).await;
        answer_mark(&held, 0, true);
        drive(&mut dom).await;
        let html = dioxus_ssr::render(&dom);
        assert_eq!(html.matches("Marked as read.").count(), 1, "{html}");
        assert!(
            html.contains("id=\"impact-attention-mark-outcome\""),
            "{html}"
        );
        assert!(!html.contains("id=\"attention-mark-outcome\""), "{html}");
        // Then the list: only its own line.
        assert!(dom.in_runtime(|| marks.mark(AttentionPart::List, topic(), vec![key("b")])));
        drive(&mut dom).await;
        answer_mark(&held, 1, false);
        drive(&mut dom).await;
        let html = dioxus_ssr::render(&dom);
        assert_eq!(
            html.matches("Could not mark as read. Try again.").count(),
            1,
            "{html}"
        );
        assert!(html.contains("id=\"attention-mark-outcome\""), "{html}");
        assert!(
            !html.contains("id=\"impact-attention-mark-outcome\""),
            "{html}"
        );
        assert!(!html.contains("Marked as read."), "{html}");
    }

    #[cfg(feature = "server")]
    #[tokio::test(flavor = "current_thread")]
    async fn the_screen_that_asked_takes_the_outcome_line_and_one_that_left_does_not() {
        let held = hold_marks();
        let (mut dom, probe, marks) = marks_dom();
        assert!(dom.in_runtime(|| marks.mark(AttentionPart::List, topic(), vec![key("b")])));
        drive(&mut dom).await;
        let line = dom.in_runtime(|| marks.describe());
        assert!(line.contains("asked=Some(List)"), "{line}");
        answer_mark(&held, 0, true);
        drive(&mut dom).await;
        // The mounted screen took its outcome line: nothing is left to ask.
        let line = dom.in_runtime(|| marks.describe());
        assert!(
            line.contains("outcome=Some((List, true)) retained=false generation=0 asked=None"),
            "{line}"
        );
        // Leaving the screen before the answer forgets the request's screen:
        // the success is not told on return (the record itself is in the
        // list), and the focus is not taken.
        assert!(dom.in_runtime(|| marks.mark(AttentionPart::List, topic(), vec![key("b")])));
        drive(&mut dom).await;
        dom.in_runtime(|| {
            let mut show = probe.show;
            show.set(false);
        });
        drive(&mut dom).await;
        let line = dom.in_runtime(|| marks.describe());
        assert!(
            line.contains("pending=true") && line.contains("asked=None"),
            "{line}"
        );
        answer_mark(&held, 1, true);
        drive(&mut dom).await;
        let line = dom.in_runtime(|| marks.describe());
        assert!(
            line.contains("pending=false outcome=None retained=false")
                && line.contains("asked=None"),
            "{line}"
        );
        assert_eq!(dom.in_runtime(|| *probe.revision.peek()), 2);
        dom.in_runtime(|| {
            let mut show = probe.show;
            show.set(true);
        });
        drive(&mut dom).await;
        let html = dioxus_ssr::render(&dom);
        assert!(!html.contains("Marked as read."), "{html}");
        assert!(!html.contains("id=\"attention-mark-outcome\""), "{html}");
    }

    #[cfg(feature = "server")]
    fn button(
        buttons: &[(String, dioxus::dioxus_core::ElementId)],
        id: &str,
    ) -> dioxus::dioxus_core::ElementId {
        buttons
            .iter()
            .find(|(name, _)| name == id)
            .unwrap_or_else(|| panic!("{id} is drawn: {buttons:?}"))
            .1
    }

    #[cfg(feature = "server")]
    #[tokio::test(flavor = "current_thread")]
    async fn a_mark_answered_after_the_overview_is_gone_settles_the_frame_state() {
        for leave in [false, true] {
            let held = hold_marks();
            let (mut dom, probe, marks, buttons) = marks_dom_with_buttons();
            // The next step's button (the list's first item) asks; the
            // request goes out in the frame's scope.
            press(
                &mut dom,
                button(&buttons, &format!("attention-mark-{}", key("a"))),
            );
            drive(&mut dom).await;
            assert_eq!(held.borrow().sent.len(), 1, "leave {leave}");
            assert_eq!(held.borrow().sent[0].item_keys, vec![key("a")]);
            assert_eq!(held.borrow().sent[0].topic_id, topic());
            let line = dom.in_runtime(|| marks.describe());
            assert!(
                line.contains("pending=true") && line.contains("asked=Some(List)"),
                "leave {leave}: {line}"
            );
            if leave {
                // The overview is gone when the answer comes.
                dom.in_runtime(|| {
                    let mut show = probe.show;
                    show.set(false);
                });
                drive(&mut dom).await;
            }
            answer_mark(&held, 0, true);
            drive(&mut dom).await;
            let line = dom.in_runtime(|| marks.describe());
            // The answer settles the frame's state either way; only the
            // screen that is there tells it.
            let told = if leave { "None" } else { "Some((List, true))" };
            assert!(
                line.contains(&format!("pending=false outcome={told} retained=false")),
                "leave {leave}: {line}"
            );
            assert_eq!(
                dom.in_runtime(|| *probe.revision.peek()),
                1,
                "leave {leave}"
            );
            if leave {
                // Back on the overview the success is not drawn.
                dom.in_runtime(|| {
                    let mut show = probe.show;
                    show.set(true);
                });
                drive(&mut dom).await;
            }
            let html = dioxus_ssr::render(&dom);
            let drawn = usize::from(!leave);
            assert_eq!(
                html.matches("id=\"attention-mark-outcome\"").count(),
                drawn,
                "leave {leave}: {html}"
            );
            assert_eq!(
                html.matches("Marked as read.").count(),
                drawn,
                "leave {leave}: {html}"
            );
        }
    }

    // ── Where the outcome line stands ──────────────────────────────────────

    #[cfg(feature = "server")]
    #[derive(Clone, Copy)]
    struct PlaceProbe {
        marks: Signal<Option<AttentionMarks>>,
        keys: Signal<Vec<&'static str>>,
        read: Signal<Vec<&'static str>>,
        show: Signal<bool>,
    }

    /// One list of the keys in `keys` (those in `read` are read), as the
    /// router mounts it.
    #[cfg(feature = "server")]
    #[component]
    fn PlaceHarness() -> Element {
        let probe = use_context::<PlaceProbe>();
        let marks = use_attention_marks(use_signal(|| 0_u64));
        use_hook(|| {
            let mut handed = probe.marks;
            handed.set(Some(marks));
        });
        let read = (probe.read)();
        let items = (probe.keys)()
            .into_iter()
            .map(|letter| {
                let mut shown = item(letter, AttentionCategoryWire::ExpertRequests, 1);
                shown.read = read.contains(&letter);
                shown
            })
            .collect();
        let view = AttentionView {
            list: Some(Rc::new(list(topic(), immediate(), items))),
            failed: false,
            announcement: String::new(),
        };
        rsx! {
            if (probe.show)() {
                AttentionSection {
                    part: AttentionPart::List,
                    view,
                    marks,
                    onretry: move |_: ()| {},
                }
            }
        }
    }

    #[cfg(feature = "server")]
    fn place_dom(
        keys: &[&'static str],
    ) -> (
        VirtualDom,
        PlaceProbe,
        AttentionMarks,
        Vec<(String, dioxus::dioxus_core::ElementId)>,
    ) {
        let mut dom = VirtualDom::new(PlaceHarness);
        let probe = dom.in_scope(ScopeId::ROOT, || PlaceProbe {
            marks: Signal::new(None),
            keys: Signal::new(keys.to_vec()),
            read: Signal::new(Vec::new()),
            show: Signal::new(true),
        });
        dom.provide_root_context(probe);
        let mutations = dom.rebuild_to_vec();
        let buttons = mutations
            .edits
            .iter()
            .filter_map(|edit| match edit {
                dioxus::dioxus_core::Mutation::SetAttribute {
                    name: "id",
                    value: dioxus::dioxus_core::AttributeValue::Text(value),
                    id,
                    ..
                } if value.starts_with("attention-mark-") => Some((value.clone(), *id)),
                _ => None,
            })
            .collect();
        let marks = dom
            .in_runtime(|| *probe.marks.peek())
            .expect("the harness hands over its marks");
        (dom, probe, marks, buttons)
    }

    /// The key of the item whose `<li>` holds the outcome line (none: it
    /// stands outside every item); the line is there exactly once.
    #[cfg(feature = "server")]
    fn outcome_owner(html: &str) -> Option<String> {
        const ID: &str = "id=\"attention-mark-outcome\"";
        const KEY: &str = "data-item-key=\"";
        assert_eq!(html.matches(ID).count(), 1, "{html}");
        let at = html.find(ID).expect("counted");
        let before = &html[..at];
        let item = before.rfind(KEY)?;
        if before[item..].contains("</li>") {
            return None;
        }
        Some(before[item + KEY.len()..item + KEY.len() + 64].to_owned())
    }

    #[cfg(feature = "server")]
    fn set_keys(dom: &mut VirtualDom, probe: PlaceProbe, keys: &[&'static str]) {
        dom.in_runtime(|| {
            let mut now = probe.keys;
            now.set(keys.to_vec());
        });
    }

    #[cfg(feature = "server")]
    #[tokio::test(flavor = "current_thread")]
    async fn the_outcome_stands_inside_the_item_that_was_marked_once() {
        for letter in ["a", "b", "d"] {
            let held = hold_marks();
            let (mut dom, probe, marks, buttons) = place_dom(&["a", "b", "c", "d"]);
            press(
                &mut dom,
                button(&buttons, &format!("attention-mark-{}", key(letter))),
            );
            drive(&mut dom).await;
            // Nothing is drawn before the answer.
            let html = dioxus_ssr::render(&dom);
            assert!(!html.contains("attention-mark-outcome"), "{letter}: {html}");
            answer_mark(&held, 0, true);
            drive(&mut dom).await;
            let html = dioxus_ssr::render(&dom);
            assert_eq!(outcome_owner(&html), Some(key(letter)), "{letter}");
            assert_eq!(html.matches("Marked as read.").count(), 1, "{letter}");
            // The focus was asked once, at the answer: nothing is left to
            // ask, and a later read does not ask again.
            let line = dom.in_runtime(|| marks.describe());
            assert!(line.contains("asked=None"), "{letter}: {line}");
            dom.in_runtime(|| {
                let mut read = probe.read;
                read.set(vec![letter]);
            });
            drive(&mut dom).await;
            let html = dioxus_ssr::render(&dom);
            assert_eq!(outcome_owner(&html), Some(key(letter)), "{letter}");
            let line = dom.in_runtime(|| marks.describe());
            assert!(line.contains("asked=None"), "{letter}: {line}");
        }
    }

    #[cfg(feature = "server")]
    #[tokio::test(flavor = "current_thread")]
    async fn a_vanished_item_moves_the_outcome_to_the_next_item_or_the_previous_one() {
        // (marked, the list after the read, where the line stands)
        let cases: [(&str, &[&'static str], &str); 3] = [
            ("b", &["a", "c"], "c"),
            ("c", &["a", "b"], "b"),
            ("a", &["b", "c"], "b"),
        ];
        for (marked, after, owner) in cases {
            let held = hold_marks();
            let (mut dom, probe, marks, buttons) = place_dom(&["a", "b", "c"]);
            press(
                &mut dom,
                button(&buttons, &format!("attention-mark-{}", key(marked))),
            );
            drive(&mut dom).await;
            // The item vanishes before its answer comes: the request and the
            // line it will draw stay the part's.
            set_keys(&mut dom, probe, after);
            drive(&mut dom).await;
            answer_mark(&held, 0, true);
            drive(&mut dom).await;
            let html = dioxus_ssr::render(&dom);
            assert_eq!(outcome_owner(&html), Some(key(owner)), "{marked}");
            assert_eq!(html.matches("Marked as read.").count(), 1, "{marked}");
            let line = dom.in_runtime(|| marks.describe());
            assert!(line.contains("asked=None"), "{marked}: {line}");
            // The line follows a second disappearance.
            let rest: Vec<&'static str> = after
                .iter()
                .copied()
                .filter(|letter| *letter != owner)
                .collect();
            set_keys(&mut dom, probe, &rest);
            drive(&mut dom).await;
            let html = dioxus_ssr::render(&dom);
            assert_eq!(html.matches("Marked as read.").count(), 1, "{marked}");
            assert!(outcome_owner(&html).is_some(), "{marked}: {html}");
        }
    }

    #[cfg(feature = "server")]
    #[tokio::test(flavor = "current_thread")]
    async fn mark_all_and_an_emptied_list_put_the_outcome_beside_the_mark_all_control() {
        let held = hold_marks();
        let (mut dom, probe, _marks, buttons) = place_dom(&["a", "b"]);
        press(&mut dom, button(&buttons, "attention-mark-all"));
        drive(&mut dom).await;
        answer_mark(&held, 0, true);
        drive(&mut dom).await;
        let html = dioxus_ssr::render(&dom);
        assert_eq!(outcome_owner(&html), None, "{html}");
        let control = html.find("id=\"attention-mark-all\"").expect("control");
        let outcome = html.find("id=\"attention-mark-outcome\"").expect("outcome");
        assert!(control < outcome, "{html}");
        // Everything read: the control is gone, the line stays once.
        dom.in_runtime(|| {
            let mut read = probe.read;
            read.set(vec!["a", "b"]);
        });
        drive(&mut dom).await;
        let html = dioxus_ssr::render(&dom);
        assert!(!html.contains("id=\"attention-mark-all\""), "{html}");
        assert_eq!(outcome_owner(&html), None, "{html}");
        assert_eq!(html.matches("Marked as read.").count(), 1, "{html}");

        // A marked item whose list is empty after the read: the same place.
        let held = hold_marks();
        let (mut dom, probe, _marks, buttons) = place_dom(&["a"]);
        press(
            &mut dom,
            button(&buttons, &format!("attention-mark-{}", key("a"))),
        );
        drive(&mut dom).await;
        set_keys(&mut dom, probe, &[]);
        drive(&mut dom).await;
        answer_mark(&held, 0, true);
        drive(&mut dom).await;
        let html = dioxus_ssr::render(&dom);
        assert_eq!(outcome_owner(&html), None, "{html}");
        assert_eq!(html.matches("Marked as read.").count(), 1, "{html}");
    }

    #[cfg(feature = "server")]
    #[tokio::test(flavor = "current_thread")]
    async fn a_success_ends_on_leaving_and_a_failure_with_its_resend_stays() {
        let held = hold_marks();
        let (mut dom, probe, marks, buttons) = place_dom(&["a", "b"]);
        press(
            &mut dom,
            button(&buttons, &format!("attention-mark-{}", key("a"))),
        );
        drive(&mut dom).await;
        answer_mark(&held, 0, false);
        drive(&mut dom).await;
        let html = dioxus_ssr::render(&dom);
        assert_eq!(outcome_owner(&html), Some(key("a")), "{html}");
        assert!(html.contains("-resend\""), "{html}");
        // Away and back: the failure and its resend are still there, at the
        // same item.
        for show in [false, true] {
            dom.in_runtime(|| {
                let mut now = probe.show;
                now.set(show);
            });
            drive(&mut dom).await;
        }
        let html = dioxus_ssr::render(&dom);
        assert_eq!(outcome_owner(&html), Some(key("a")), "{html}");
        assert!(
            html.contains("Could not mark as read. Try again."),
            "{html}"
        );
        assert!(html.contains("-resend\""), "{html}");
        // The same command answered now: its success is told, then ends
        // with the next leave.
        assert!(dom.in_runtime(|| marks.resend(AttentionPart::List)));
        drive(&mut dom).await;
        answer_mark(&held, 1, true);
        drive(&mut dom).await;
        let html = dioxus_ssr::render(&dom);
        assert_eq!(html.matches("Marked as read.").count(), 1, "{html}");
        for show in [false, true] {
            dom.in_runtime(|| {
                let mut now = probe.show;
                now.set(show);
            });
            drive(&mut dom).await;
        }
        let html = dioxus_ssr::render(&dom);
        assert!(!html.contains("attention-mark-outcome"), "{html}");
    }

    #[cfg(feature = "server")]
    #[tokio::test(flavor = "current_thread")]
    async fn mark_all_sends_every_unread_key_of_the_list() {
        let held = hold_marks();
        let (mut dom, _probe, marks, buttons) = marks_dom_with_buttons();
        press(&mut dom, button(&buttons, "attention-mark-all"));
        drive(&mut dom).await;
        {
            let held = held.borrow();
            assert_eq!(held.sent.len(), 1);
            assert_eq!(held.sent[0].item_keys, vec![key("a"), key("b")]);
            assert_eq!(held.sent[0].topic_id, topic());
        }
        let line = dom.in_runtime(|| marks.describe());
        assert!(
            line.contains("pending=true") && line.contains("asked=Some(List)"),
            "{line}"
        );
    }

    #[cfg(feature = "server")]
    fn set_first(dom: &mut VirtualDom, probe: MarksProbe, letter: Option<&'static str>) {
        dom.in_runtime(|| {
            let mut first = probe.first;
            first.set(letter);
        });
    }

    #[cfg(feature = "server")]
    #[tokio::test(flavor = "current_thread")]
    async fn the_next_steps_outcome_is_the_lists_whatever_item_is_first_now() {
        let held = hold_marks();
        let (mut dom, probe, marks, buttons) = marks_dom_with_buttons();
        press(
            &mut dom,
            button(&buttons, &format!("attention-mark-{}", key("a"))),
        );
        drive(&mut dom).await;
        // A live read replaces the first item (another one is the next step
        // now) before the answer comes: the list stays, and its line tells
        // the answer and takes the focus it was asked for.
        set_first(&mut dom, probe, Some("c"));
        drive(&mut dom).await;
        answer_mark(&held, 0, true);
        drive(&mut dom).await;
        let line = dom.in_runtime(|| marks.describe());
        assert!(
            line.contains("outcome=Some((List, true))") && line.contains("asked=None"),
            "{line}"
        );
        let html = dioxus_ssr::render(&dom);
        assert!(
            html.contains("id=\"attention-mark-outcome\"")
                && html.matches("Marked as read.").count() == 1,
            "{html}"
        );
        assert!(
            html.contains(&format!("data-item-key=\"{}\"", key("c"))),
            "{html}"
        );
        // With no item at all the list still tells it.
        set_first(&mut dom, probe, None);
        drive(&mut dom).await;
        let html = dioxus_ssr::render(&dom);
        assert!(html.contains("Marked as read."), "{html}");
        assert!(
            html.contains("Nothing needs your attention right now."),
            "{html}"
        );
    }

    #[cfg(feature = "server")]
    #[tokio::test(flavor = "current_thread")]
    async fn a_refusal_frees_the_frame_and_an_unknown_outcome_keeps_the_request() {
        let held = hold_marks();
        let (mut dom, _probe, marks) = marks_dom();
        // The server refuses (the item vanished before the mark): nothing was
        // recorded, the failure is told, and the next request may go.
        assert!(dom.in_runtime(|| marks.mark(AttentionPart::List, topic(), vec![key("b")])));
        drive(&mut dom).await;
        refuse_mark(&held, 0);
        drive(&mut dom).await;
        let line = dom.in_runtime(|| marks.describe());
        assert!(
            line.contains("pending=false outcome=Some((List, false)) retained=false"),
            "{line}"
        );
        assert!(!dom.in_runtime(|| marks.can_resend()));
        assert!(dom.in_runtime(|| marks.mark(AttentionPart::List, topic(), vec![key("a")])));
        drive(&mut dom).await;
        assert_eq!(held.borrow().sent.len(), 2);
        // Positive control: an answer that never came leaves the outcome
        // unknown, and the request is kept.
        answer_mark(&held, 1, false);
        drive(&mut dom).await;
        let line = dom.in_runtime(|| marks.describe());
        assert!(line.contains("retained=true"), "{line}");
        assert!(dom.in_runtime(|| marks.can_resend()));
        assert!(!dom.in_runtime(|| marks.mark(AttentionPart::List, topic(), vec![key("b")])));
    }

    #[cfg(feature = "server")]
    #[tokio::test(flavor = "current_thread")]
    async fn a_lost_mark_whose_item_is_gone_can_be_sent_again_and_frees_the_frame() {
        let held = hold_marks();
        let (mut dom, probe, marks) = marks_dom();
        assert!(dom.in_runtime(|| marks.mark(AttentionPart::List, topic(), vec![key("b")])));
        drive(&mut dom).await;
        answer_mark(&held, 0, false);
        drive(&mut dom).await;
        // The item is answered elsewhere and leaves the list before any read
        // confirmed the mark: its button is gone, and absence is no
        // confirmation.
        set_first(&mut dom, probe, None);
        drive(&mut dom).await;
        let line = dom.in_runtime(|| marks.describe());
        assert!(line.contains("retained=true"), "{line}");
        assert!(!dom.in_runtime(|| marks.mark(AttentionPart::List, topic(), vec![key("c")])));
        let html = dioxus_ssr::render(&dom);
        assert!(
            html.contains("id=\"attention-mark-outcome-resend\"")
                && html.contains(">Send the mark again</button>"),
            "{html}"
        );
        // The control sends the same command again.
        assert!(dom.in_runtime(|| marks.resend(AttentionPart::List)));
        drive(&mut dom).await;
        {
            let held = held.borrow();
            assert_eq!(held.sent.len(), 2);
            assert_eq!(held.sent[1].command_id, held.sent[0].command_id);
            assert_eq!(held.sent[1].item_keys, vec![key("b")]);
        }
        // Its answer, even a refusal, frees the frame.
        refuse_mark(&held, 1);
        drive(&mut dom).await;
        let line = dom.in_runtime(|| marks.describe());
        assert!(line.contains("retained=false"), "{line}");
        let html = dioxus_ssr::render(&dom);
        assert!(!html.contains("-resend\""), "{html}");
        assert!(dom.in_runtime(|| marks.mark(AttentionPart::List, topic(), vec![key("c")])));
    }

    // ── The frame's announcements ──────────────────────────────────────────

    #[cfg(feature = "server")]
    #[derive(Clone, Copy)]
    struct FrameProbe {
        reload: Signal<u64>,
        latch: Signal<crate::topic_frame::FrameLatch>,
        active: Signal<bool>,
        calls: Signal<u64>,
        screen: Signal<u8>,
    }

    /// The frame's attention state with a read that answers one more item
    /// each time (a, then a and b, then a, b and c; the times are such that
    /// the newest item of the third read is not the newest of all), and the
    /// two screens that show it, as the router mounts them: the overview's
    /// list and the impact area are different components, one unmounted
    /// when the other is mounted.
    #[cfg(feature = "server")]
    #[component]
    fn FrameAttentionHarness() -> Element {
        let probe = use_context::<FrameProbe>();
        let calls = probe.calls;
        let attention = use_topic_attention_from(
            "topic".into(),
            probe.reload,
            probe.latch,
            probe.active,
            move |_topic: String, _minimum: Option<String>| {
                let mut calls = calls;
                calls += 1;
                let count = (*calls.peek() as usize).min(3);
                async move {
                    let items = ["a", "b", "c"][..count]
                        .iter()
                        .map(|letter| {
                            let since = match *letter {
                                "a" => 5,
                                "b" => 10,
                                _ => 7,
                            };
                            item(letter, AttentionCategoryWire::ExpertRequests, since)
                        })
                        .collect();
                    Ok(ideapot_wire::ReflectedReadWire::Ready {
                        value: list(topic(), immediate(), items),
                        cursor: format!("c{count}"),
                    })
                }
            },
        );
        use_context_provider(|| attention);
        rsx! {
            if (probe.screen)() == 0 {
                OverviewScreen {}
            } else {
                ImpactScreen {}
            }
        }
    }

    /// The overview's list, a screen of its own.
    #[cfg(feature = "server")]
    #[component]
    fn OverviewScreen() -> Element {
        let attention = use_context::<TopicAttention>();
        rsx! {
            AttentionSection {
                part: AttentionPart::List,
                view: attention.view(),
                marks: attention.marks,
                onretry: move |_: ()| {},
                lead: true,
            }
        }
    }

    /// The impact area's part, a screen of its own.
    #[cfg(feature = "server")]
    #[component]
    fn ImpactScreen() -> Element {
        let attention = use_context::<TopicAttention>();
        rsx! {
            AttentionSection {
                part: AttentionPart::Impact,
                view: attention.view(),
                marks: attention.marks,
                onretry: move |_: ()| {},
            }
        }
    }

    /// The text of the live announcement line of `html`.
    #[cfg(feature = "server")]
    fn announcement_of(html: &str) -> String {
        let open =
            "id=\"attention-announcement\" class=\"attention-list__note\" aria-live=\"polite\">";
        let from = html.find(open).unwrap_or_else(|| panic!("{open}: {html}")) + open.len();
        html[from..from + html[from..].find("</p>").expect("it ends")].to_owned()
    }

    #[cfg(feature = "server")]
    #[tokio::test(flavor = "current_thread")]
    async fn moving_between_overview_and_impact_announces_nothing_again() {
        let mut dom = VirtualDom::new(FrameAttentionHarness);
        let probe = dom.in_scope(ScopeId::ROOT, || FrameProbe {
            reload: Signal::new(0),
            latch: Signal::new(crate::topic_frame::FrameLatch::default()),
            active: Signal::new(true),
            calls: Signal::new(0),
            screen: Signal::new(0),
        });
        dom.provide_root_context(probe);
        let live = dom.in_scope(ScopeId::ROOT, || crate::live_updates::LiveState {
            notification: Signal::new(None),
            epoch: Signal::new(0),
            applied: Signal::new(None),
        });
        dom.provide_root_context(live);
        dom.rebuild_in_place();
        // The first read announces nothing, whatever it holds.
        drive(&mut dom).await;
        assert_eq!(dom.in_runtime(|| *probe.calls.peek()), 1);
        assert_eq!(announcement_of(&dioxus_ssr::render(&dom)), "");
        // A later read announces the item that is new.
        dom.in_runtime(|| {
            let mut reload = probe.reload;
            reload += 1;
        });
        drive(&mut dom).await;
        let b = "New for you: Expert requests — Reason b.";
        assert_eq!(announcement_of(&dioxus_ssr::render(&dom)), b);
        // The impact area draws the frame's announcement as it is: moving
        // between the areas reads nothing and announces nothing.
        dom.in_runtime(|| {
            let mut screen = probe.screen;
            screen.set(1);
        });
        drive(&mut dom).await;
        assert_eq!(dom.in_runtime(|| *probe.calls.peek()), 2);
        assert_eq!(announcement_of(&dioxus_ssr::render(&dom)), b);
        // The keys seen are the frame's: the next read announces only the
        // item that is new since, not the ones the other area saw.
        dom.in_runtime(|| {
            let mut reload = probe.reload;
            reload += 1;
        });
        drive(&mut dom).await;
        assert_eq!(
            announcement_of(&dioxus_ssr::render(&dom)),
            "New for you: Expert requests — Reason c."
        );
        dom.in_runtime(|| {
            let mut screen = probe.screen;
            screen.set(0);
        });
        drive(&mut dom).await;
        assert_eq!(dom.in_runtime(|| *probe.calls.peek()), 3);
        assert_eq!(
            announcement_of(&dioxus_ssr::render(&dom)),
            "New for you: Expert requests — Reason c."
        );
    }

    // ── The home list's reads: one on the wire at a time ───────────────────

    /// [`HomeReads`] driven as the hook drives it: a read that starts pauses
    /// when told to and is then sent. `sent` holds the minimum of every read
    /// sent, `wire` the reads sent and not answered and `most` the most that
    /// were ever on the wire at once.
    #[derive(Default)]
    struct HomeDriver {
        reads: HomeReads,
        sent: Vec<Option<String>>,
        wire: usize,
        most: usize,
        pausing: bool,
    }

    impl HomeDriver {
        fn follow(&mut self, step: HomeReadStep) {
            match step {
                HomeReadStep::Start { pause: true } => self.pausing = true,
                HomeReadStep::Start { pause: false } => self.send(),
                HomeReadStep::Idle => {}
            }
        }

        fn send(&mut self) {
            self.pausing = false;
            self.sent.push(self.reads.send());
            self.wire += 1;
            self.most = self.most.max(self.wire);
        }

        /// A reason to read with `cursor`; `live`: the connection has spoken.
        fn ask(&mut self, cursor: Option<&str>, live: bool) {
            let step = self.reads.requested(cursor.map(str::to_owned), live);
            self.follow(step);
        }

        /// The pause of the read that started ends: it is sent.
        fn pause_ends(&mut self) {
            assert!(self.pausing, "a read pauses");
            self.send();
        }

        /// The wait for the first frame runs out.
        fn fallback(&mut self) {
            let step = self.reads.spoken();
            self.follow(step);
        }

        /// The server answers the read on the wire.
        fn answer(&mut self) {
            assert_eq!(self.wire, 1, "a read is on the wire");
            self.wire -= 1;
            let step = self.reads.settled();
            self.follow(step);
        }

        fn sent(&self) -> Vec<Option<&str>> {
            self.sent.iter().map(Option::as_deref).collect()
        }
    }

    #[test]
    fn a_change_after_the_read_reads_once_more() {
        let mut home = HomeDriver::default();
        // One reason, one read; the first of the page is sent at once.
        home.ask(Some("c0"), true);
        assert_eq!(home.sent(), [Some("c0")]);
        home.answer();
        assert_eq!(home.sent(), [Some("c0")]);
        assert!(!home.pausing);
        // A change after the answer: one more read, after the pause.
        home.ask(Some("c1"), true);
        assert!(home.pausing);
        assert_eq!(home.sent().len(), 1);
        home.pause_ends();
        home.answer();
        assert_eq!(home.sent(), [Some("c0"), Some("c1")]);
        assert!(!home.pausing);
        assert_eq!(home.most, 1);
    }

    #[test]
    fn the_home_list_has_at_most_one_read_in_flight() {
        let mut home = HomeDriver::default();
        home.ask(Some("c0"), true);
        for cursor in ["c1", "c2", "c3"] {
            home.ask(Some(cursor), true);
            assert_eq!(home.sent(), [Some("c0")]);
            assert!(!home.pausing);
        }
        // Once the read is answered: exactly one more, with the latest
        // minimum, and nothing after it.
        home.answer();
        assert!(home.pausing);
        home.pause_ends();
        assert_eq!(home.sent(), [Some("c0"), Some("c3")]);
        home.answer();
        assert_eq!(home.sent().len(), 2);
        assert!(!home.pausing);
        assert_eq!(home.most, 1);
    }

    #[test]
    fn the_changes_during_the_pause_go_with_the_read() {
        let mut home = HomeDriver::default();
        home.ask(Some("c0"), true);
        home.answer();
        home.ask(Some("c1"), true);
        home.ask(Some("c2"), true);
        home.pause_ends();
        home.answer();
        assert_eq!(home.sent(), [Some("c0"), Some("c2")]);
        assert!(!home.pausing);
    }

    #[test]
    fn the_first_home_read_waits_for_the_connect_resync() {
        // Mounted before the live connection's first frame, and Read again
        // pressed then: nothing is read yet.
        let mut home = HomeDriver::default();
        home.ask(None, false);
        home.ask(None, false);
        assert!(home.sent().is_empty());
        assert!(!home.pausing);
        // The first frame (`Resync`) is the minimum of the one read, sent at
        // once; nothing follows it.
        home.ask(Some("resync"), true);
        assert_eq!(home.sent(), [Some("resync")]);
        home.answer();
        assert_eq!(home.sent(), [Some("resync")]);
        assert!(!home.pausing);
        // A connection that closes before its first frame (a reset without a
        // cursor): one read without a minimum.
        let mut closed = HomeDriver::default();
        closed.ask(None, false);
        closed.ask(None, true);
        assert_eq!(closed.sent(), [None::<&str>]);
        closed.answer();
        assert_eq!(closed.sent(), [None::<&str>]);
        // A page with no live connection to wait for reads at once.
        let mut unconnected = HomeDriver::default();
        unconnected.ask(None, true);
        assert_eq!(unconnected.sent(), [None::<&str>]);
    }

    #[test]
    fn the_first_home_read_does_not_wait_for_a_frame_that_never_comes() {
        // No frame by the end of the wait (Read again pressed meanwhile):
        // exactly one read, without a minimum, and nothing after it.
        let mut home = HomeDriver::default();
        home.ask(None, false);
        home.ask(None, false);
        home.fallback();
        assert_eq!(home.sent(), [None::<&str>]);
        assert!(!home.pausing);
        home.answer();
        assert_eq!(home.sent(), [None::<&str>]);
        assert!(!home.pausing);
        // The first frame comes while that read is on the wire: it is a
        // change like any other, one read after the answer.
        let mut late = HomeDriver::default();
        late.ask(None, false);
        late.fallback();
        late.ask(Some("resync"), true);
        assert_eq!(late.sent(), [None::<&str>]);
        late.answer();
        late.pause_ends();
        assert_eq!(late.sent(), [None, Some("resync")]);
        late.answer();
        assert_eq!(late.sent().len(), 2);
        assert!(!late.pausing);
        assert_eq!(late.most, 1);
    }

    #[test]
    fn the_wait_for_the_first_frame_ends_without_a_read_once_one_started() {
        // The frame came first: the end of the wait reads nothing, neither
        // while that read is on the wire nor after its answer.
        let mut home = HomeDriver::default();
        home.ask(None, false);
        home.ask(Some("resync"), true);
        home.fallback();
        assert_eq!(home.sent(), [Some("resync")]);
        home.answer();
        home.fallback();
        assert_eq!(home.sent(), [Some("resync")]);
        assert!(!home.pausing);
        // A read started without waiting (a reset first, or no connection
        // to wait for): the same.
        let mut started = HomeDriver::default();
        started.ask(None, true);
        started.fallback();
        assert_eq!(started.sent(), [None::<&str>]);
        started.answer();
        started.fallback();
        assert_eq!(started.sent(), [None::<&str>]);
        assert!(!started.pausing);
        assert_eq!(started.most, 1);
    }

    #[test]
    fn read_again_during_a_read_is_a_trailing_read() {
        let mut home = HomeDriver::default();
        home.ask(Some("c0"), true);
        // Read again (the same minimum) twice while the read is on the wire:
        // it is not lost, and it is one read after the answer.
        home.ask(Some("c0"), true);
        home.ask(Some("c0"), true);
        assert_eq!(home.sent().len(), 1);
        home.answer();
        home.pause_ends();
        assert_eq!(home.sent(), [Some("c0"), Some("c0")]);
        home.answer();
        assert_eq!(home.sent().len(), 2);
        assert_eq!(home.most, 1);
    }

    #[test]
    fn a_reset_during_a_read_reads_once_more_at_the_same_cursor() {
        let mut home = HomeDriver::default();
        home.ask(Some("c0"), true);
        // A reset (the same cursor, a new generation of the minimum) while
        // the read is on the wire, then another during the next read's
        // pause: one more read, at that cursor.
        home.ask(Some("c0"), true);
        home.answer();
        home.ask(Some("c0"), true);
        home.pause_ends();
        home.answer();
        assert_eq!(home.sent(), [Some("c0"), Some("c0")]);
        assert!(!home.pausing);
        assert_eq!(home.most, 1);
    }

    #[test]
    fn no_sequence_puts_two_home_reads_on_the_wire() {
        for seed in 1..=64_u64 {
            // A fixed pseudo-random sequence per seed (a linear congruential
            // generator), so every run tries the same sequences.
            let mut state = seed;
            let mut next = move || {
                state = state
                    .wrapping_mul(6_364_136_223_846_793_005)
                    .wrapping_add(1_442_695_040_888_963_407);
                state >> 33
            };
            let mut home = HomeDriver::default();
            let (mut live, mut asked, mut latest) = (false, 0_usize, None::<String>);
            let mut waited = false;
            for step in 0..200 {
                match next() % 5 {
                    0 | 1 => {
                        live |= next() % 3 != 0;
                        if next() % 2 == 0 {
                            latest = Some(format!("c{step}"));
                        }
                        asked += 1;
                        home.ask(latest.as_deref(), live);
                    }
                    2 if home.pausing => home.pause_ends(),
                    3 if home.wire == 1 => home.answer(),
                    // The wait for the first frame runs out, once.
                    4 if !waited => {
                        waited = true;
                        live = true;
                        home.fallback();
                    }
                    _ => {}
                }
                assert!(home.wire <= 1, "seed {seed}, step {step}");
                assert!(
                    !(home.pausing && home.wire == 1),
                    "seed {seed}, step {step}"
                );
            }
            // Every pause ends and every read is answered: the last read sent
            // carries the latest minimum (no change is lost), and no read was
            // sent without a reason.
            loop {
                if home.pausing {
                    home.pause_ends();
                } else if home.wire == 1 {
                    home.answer();
                } else {
                    break;
                }
            }
            assert_eq!(home.most, usize::from(live && asked > 0), "seed {seed}");
            assert!(home.sent.len() <= asked, "seed {seed}");
            if live && asked > 0 {
                assert_eq!(home.sent.last(), Some(&latest), "seed {seed}");
            } else {
                assert!(home.sent.is_empty(), "seed {seed}");
            }
        }
    }

    /// The home reads a test holds back: the minimum of every request sent,
    /// how many of them it answered, in order, and who waits for an answer.
    #[cfg(feature = "server")]
    #[derive(Default)]
    struct HeldHomeReads {
        sent: Vec<Option<String>>,
        answered: usize,
        errors: std::collections::BTreeMap<usize, ServerFnError>,
        waiting: Vec<std::task::Waker>,
    }

    #[cfg(feature = "server")]
    thread_local! {
        static HELD_HOME_READS: Rc<std::cell::RefCell<HeldHomeReads>> = Rc::default();
    }

    /// The home read as the tests answer it: request `n` lists the `n`-th
    /// letter's item and reflects `rn`.
    #[cfg(feature = "server")]
    fn held_home_read(
        minimum: Option<String>,
    ) -> impl Future<Output = Result<ideapot_wire::ReflectedReadWire<AttentionListWire>, ServerFnError>>
    {
        let held = HELD_HOME_READS.with(Rc::clone);
        let number = {
            let mut held = held.borrow_mut();
            held.sent.push(minimum);
            held.sent.len() - 1
        };
        std::future::poll_fn(move |context| {
            let mut held = held.borrow_mut();
            if held.answered > number {
                if let Some(message) = held.errors.get(&number) {
                    return std::task::Poll::Ready(Err(message.clone()));
                }
                let letter = ["a", "b", "c"][number.min(2)];
                std::task::Poll::Ready(Ok(ideapot_wire::ReflectedReadWire::Ready {
                    value: list(
                        None,
                        immediate(),
                        vec![item(letter, AttentionCategoryWire::ExpertRequests, 1)],
                    ),
                    cursor: format!("r{number}"),
                }))
            } else {
                held.waiting.push(context.waker().clone());
                std::task::Poll::Pending
            }
        })
    }

    #[cfg(feature = "server")]
    fn answer_home_read(held: &Rc<std::cell::RefCell<HeldHomeReads>>) {
        let waiting = {
            let mut held = held.borrow_mut();
            held.answered += 1;
            std::mem::take(&mut held.waiting)
        };
        for waker in waiting {
            waker.wake();
        }
    }

    #[cfg(feature = "server")]
    #[derive(Clone, Copy)]
    struct HomeProbe {
        revision: Signal<u64>,
        read_again: Signal<Option<Callback<()>>>,
        marks: Signal<Option<AttentionMarks>>,
    }

    /// The home list on a page with a live connection, its reads held back.
    #[cfg(feature = "server")]
    #[component]
    fn HomeHarness() -> Element {
        let probe = use_context::<HomeProbe>();
        let marks = use_attention_marks(probe.revision);
        let home = use_home_attention_from(probe.revision, marks, true, held_home_read);
        let read_again = home.read_again;
        use_hook(move || {
            let mut handed = probe.read_again;
            handed.set(Some(read_again));
            let mut handed = probe.marks;
            handed.set(Some(marks));
        });
        rsx! {
            AttentionSection {
                part: AttentionPart::Home,
                view: home.view,
                marks,
                onretry: move |_: ()| read_again.call(()),
            }
        }
    }

    #[cfg(feature = "server")]
    #[tokio::test(flavor = "current_thread")]
    async fn the_home_read_waits_for_the_first_frame_and_keeps_one_request_on_the_wire() {
        let held = HELD_HOME_READS.with(Rc::clone);
        let (mut dom, probe, live) = home_harness();
        let notify = |dom: &mut VirtualDom, kind: ChangeKind, cursor: &str| {
            notify_home(dom, live, kind, cursor);
        };
        let sent = |held: &Rc<std::cell::RefCell<HeldHomeReads>>| held.borrow().sent.clone();
        let on_the_wire = |held: &Rc<std::cell::RefCell<HeldHomeReads>>| {
            let held = held.borrow();
            held.sent.len() - held.answered
        };
        let c = |cursor: &str| Some(cursor.to_owned());
        // Mounted before the live connection's first frame: nothing is read.
        drive(&mut dom).await;
        assert!(sent(&held).is_empty());
        // The first frame: one read, with its cursor as the minimum.
        notify(&mut dom, ChangeKind::Resync, "c0");
        drive(&mut dom).await;
        assert_eq!(sent(&held), [c("c0")]);
        // While it is on the wire, changes, a confirmed mark and Read again
        // send nothing.
        for cursor in ["c1", "c2", "c3"] {
            notify(&mut dom, ChangeKind::Topic, cursor);
            drive(&mut dom).await;
            assert_eq!(on_the_wire(&held), 1);
        }
        dom.in_runtime(|| {
            let mut revision = probe.revision;
            revision += 1;
            let read_again = *probe.read_again.peek();
            read_again
                .expect("the harness hands over Read again")
                .call(());
        });
        drive(&mut dom).await;
        assert_eq!(sent(&held), [c("c0")]);
        // The answer is shown and applied; then exactly one more read, with
        // the latest minimum.
        answer_home_read(&held);
        drive(&mut dom).await;
        assert_eq!(sent(&held), [c("c0"), c("c3")]);
        assert_eq!(on_the_wire(&held), 1);
        assert_eq!(dom.in_runtime(|| live.applied.peek().clone()), c("r0"));
        assert!(dioxus_ssr::render(&dom).contains(&key("a")));
        answer_home_read(&held);
        drive(&mut dom).await;
        assert_eq!(sent(&held).len(), 2);
        assert_eq!(dom.in_runtime(|| live.applied.peek().clone()), c("r1"));
        let html = dioxus_ssr::render(&dom);
        assert!(
            html.contains(&key("b")) && !html.contains(&key("a")),
            "{html}"
        );
    }

    /// [`HomeHarness`] mounted with its probe and a live state of its own.
    #[cfg(feature = "server")]
    fn home_harness() -> (VirtualDom, HomeProbe, crate::live_updates::LiveState) {
        let mut dom = VirtualDom::new(HomeHarness);
        let probe = dom.in_scope(ScopeId::ROOT, || HomeProbe {
            revision: Signal::new(0),
            read_again: Signal::new(None),
            marks: Signal::new(None),
        });
        dom.provide_root_context(probe);
        let live = dom.in_scope(ScopeId::ROOT, || crate::live_updates::LiveState {
            notification: Signal::new(None),
            epoch: Signal::new(0),
            applied: Signal::new(None),
        });
        dom.provide_root_context(live);
        dom.rebuild_in_place();
        (dom, probe, live)
    }

    /// The live connection brings a frame of `kind` at `cursor`.
    #[cfg(feature = "server")]
    fn notify_home(
        dom: &mut VirtualDom,
        live: crate::live_updates::LiveState,
        kind: ChangeKind,
        cursor: &str,
    ) {
        dom.in_runtime(|| {
            let mut notification = live.notification;
            notification.set(Some(ideapot_wire::ChangeNotificationWire {
                schema_version: 1,
                kind,
                topic_id: Some(Uuid::from_u128(7)),
                cursor: cursor.to_owned(),
            }));
        });
    }

    #[cfg(feature = "server")]
    #[tokio::test(flavor = "current_thread")]
    async fn a_home_read_answered_after_a_reset_is_neither_applied_nor_shown() {
        let held = HELD_HOME_READS.with(Rc::clone);
        let (mut dom, _, live) = home_harness();
        let sent = || held.borrow().sent.clone();
        let c = |cursor: &str| Some(cursor.to_owned());
        notify_home(&mut dom, live, ChangeKind::Resync, "c0");
        drive(&mut dom).await;
        assert_eq!(sent(), [c("c0")]);
        // An access recheck while the read is on the wire, as the live
        // connection resets: what was applied is cleared, the epoch moves.
        dom.in_runtime(|| {
            let (mut applied, mut epoch) = (live.applied, live.epoch);
            applied.set(None);
            epoch += 1;
        });
        notify_home(&mut dom, live, ChangeKind::AccessRecheck, "c1");
        drive(&mut dom).await;
        assert_eq!(sent(), [c("c0")]);
        // The answer from before the reset is neither applied nor shown; the
        // read the reset asked for is sent.
        answer_home_read(&held);
        drive(&mut dom).await;
        assert_eq!(sent(), [c("c0"), c("c1")]);
        assert_eq!(dom.in_runtime(|| live.applied.peek().clone()), None);
        let html = dioxus_ssr::render(&dom);
        assert!(!html.contains(&key("a")), "{html}");
        // Its answer is.
        answer_home_read(&held);
        drive(&mut dom).await;
        assert_eq!(sent().len(), 2);
        assert_eq!(dom.in_runtime(|| live.applied.peek().clone()), c("r1"));
        let html = dioxus_ssr::render(&dom);
        assert!(html.contains(&key("b")), "{html}");
    }

    #[cfg(feature = "server")]
    #[tokio::test(flavor = "current_thread")]
    async fn a_reset_clears_home_attention_and_its_announcement_even_on_failure() {
        let held = HELD_HOME_READS.with(Rc::clone);
        let (mut dom, _, live) = home_harness();
        for (kind, cursor) in [(ChangeKind::Resync, "c0"), (ChangeKind::Topic, "c1")] {
            notify_home(&mut dom, live, kind, cursor);
            drive(&mut dom).await;
            answer_home_read(&held);
            drive(&mut dom).await;
        }
        let html = dioxus_ssr::render(&dom);
        assert!(html.contains(&key("b")), "{html}");
        let announcement = announcement_of(&html);
        assert!(!announcement.is_empty(), "{html}");

        // A same-epoch unavailable response leaves the last read visible.
        notify_home(&mut dom, live, ChangeKind::Topic, "c2");
        drive(&mut dom).await;
        held.borrow_mut().errors.insert(
            2,
            crate::test_support::coded(ideapot_wire::MessageCodeWire::Unavailable),
        );
        answer_home_read(&held);
        drive(&mut dom).await;
        let html = dioxus_ssr::render(&dom);
        assert!(
            html.contains("attention-load-failed") && html.contains(&key("b")),
            "{html}"
        );
        assert_eq!(announcement_of(&html), announcement);

        // Hold a read sent before the reset as well as the fresh read it
        // blocks. Neither the old content nor its announcement can show.
        notify_home(&mut dom, live, ChangeKind::Topic, "c3");
        drive(&mut dom).await;
        crate::live_updates::held_reads::reset(&mut dom, live);
        notify_home(&mut dom, live, ChangeKind::AccessRecheck, "c4");
        drive(&mut dom).await;
        assert_eq!(held.borrow().sent.len(), 4);
        let html = dioxus_ssr::render(&dom);
        assert!(
            !html.contains(&key("b")) && announcement_of(&html).is_empty(),
            "{html}"
        );

        answer_home_read(&held);
        drive(&mut dom).await;
        assert_eq!(held.borrow().sent.len(), 5);
        assert!(!dioxus_ssr::render(&dom).contains(&key("c")));
        held.borrow_mut().errors.insert(
            4,
            crate::test_support::coded(ideapot_wire::MessageCodeWire::Unavailable),
        );
        answer_home_read(&held);
        drive(&mut dom).await;
        let html = dioxus_ssr::render(&dom);
        assert!(html.contains("attention-load-failed"), "{html}");
        assert!(
            !html.contains(&key("b")) && !html.contains(&key("c")),
            "{html}"
        );
        assert!(announcement_of(&html).is_empty(), "{html}");
    }

    #[cfg(feature = "server")]
    #[tokio::test(flavor = "current_thread")]
    async fn home_access_invalidation_drops_marks_and_ignores_unknown_answers() {
        let reads = HELD_HOME_READS.with(Rc::clone);
        let sent = hold_marks();
        let (mut dom, probe, live) = home_harness();
        let marks = dom.in_runtime(|| probe.marks.peek().expect("the home marks"));
        notify_home(&mut dom, live, ChangeKind::Resync, "c0");
        drive(&mut dom).await;
        answer_home_read(&reads);
        drive(&mut dom).await;

        for (number, letter) in [(0, "a"), (1, "b")] {
            assert!(dioxus_ssr::render(&dom).contains(&key(letter)));
            assert!(dom.in_runtime(|| marks.mark(AttentionPart::Home, None, vec![key(letter)])));
            drive(&mut dom).await;
            assert_eq!(sent.borrow().sent.len(), number + 1);
            assert!(dom.in_runtime(|| marks.pending()));
            if number == 0 {
                crate::live_updates::held_reads::reset(&mut dom, live);
            } else {
                notify_home(&mut dom, live, ChangeKind::Topic, "c2");
                drive(&mut dom).await;
                reads.borrow_mut().errors.insert(
                    2,
                    crate::test_support::coded(ideapot_wire::MessageCodeWire::Unauthenticated),
                );
                answer_home_read(&reads);
            }
            drive(&mut dom).await;
            assert!(!dioxus_ssr::render(&dom).contains(&key(letter)));
            assert!(!dom.in_runtime(|| marks.pending() || marks.can_resend()));
            answer_mark(&sent, number, false);
            drive(&mut dom).await;
            assert!(!dom.in_runtime(|| marks.pending() || marks.can_resend()));
            assert_eq!(
                dom.in_runtime(|| marks.outcome_for(AttentionPart::Home)),
                None
            );
            assert_eq!(dom.in_runtime(|| *probe.revision.peek()), 0);
            if number == 0 {
                answer_home_read(&reads);
                drive(&mut dom).await;
            }
        }
    }

    // ── The frame's attention read: not starved by a burst ────────────────

    /// The frame's attention read of topic 7, its requests held back.
    #[cfg(feature = "server")]
    #[component]
    fn TopicAttentionHarness() -> Element {
        let latch = use_signal(crate::topic_frame::FrameLatch::default);
        let revision = use_signal(|| 0_u64);
        let reload = use_signal(|| 0_u64);
        use_attention_read_from(
            Uuid::from_u128(7).to_string(),
            ReadTriggers {
                revision,
                reload,
                active: None,
            },
            latch,
            |_topic: String, minimum| {
                crate::live_updates::held_reads::read("topic-attention", minimum, |_| {
                    list(Some(Uuid::from_u128(7)), immediate(), Vec::new())
                })
            },
        );
        rsx! {}
    }

    #[cfg(feature = "server")]
    #[tokio::test(flavor = "current_thread")]
    async fn the_topic_attention_read_is_not_starved_by_a_burst() {
        use crate::live_updates::{held_reads, test_clock};
        test_clock::install();
        let mut dom = VirtualDom::new(TopicAttentionHarness);
        let live = dom.in_scope(ScopeId::ROOT, held_reads::live_state);
        dom.provide_root_context(live);
        dom.rebuild_in_place();
        let name = "topic-attention";
        let c = |cursor: &str| Some(cursor.to_owned());
        let change = |dom: &mut VirtualDom, cursor: &str| {
            held_reads::notify(dom, live, ChangeKind::Claim, Uuid::from_u128(7), cursor);
        };
        held_reads::drive(&mut dom).await;
        assert_eq!(held_reads::sent(name), [None]);
        held_reads::answer(name);
        held_reads::drive(&mut dom).await;
        // A change, and another 200 ms later, each restarting the read: the
        // request goes out 300 ms after the first, with the newest minimum.
        change(&mut dom, "c0");
        held_reads::drive(&mut dom).await;
        test_clock::advance(200.0);
        change(&mut dom, "c1");
        held_reads::drive(&mut dom).await;
        assert_eq!(held_reads::sent(name).len(), 1);
        test_clock::advance(100.0);
        held_reads::drive(&mut dom).await;
        assert_eq!(held_reads::sent(name), [None, c("c1")]);
        // The burst goes on while it is on the wire: nothing more is sent
        // until its answer, and then one request, 300 ms after the first
        // change it has not read.
        test_clock::advance(100.0);
        change(&mut dom, "c2");
        held_reads::drive(&mut dom).await;
        test_clock::advance(200.0);
        change(&mut dom, "c3");
        held_reads::drive(&mut dom).await;
        assert_eq!(held_reads::on_the_wire(name), 1);
        held_reads::answer(name);
        held_reads::drive(&mut dom).await;
        assert_eq!(held_reads::sent(name).len(), 2);
        test_clock::advance(100.0);
        held_reads::drive(&mut dom).await;
        assert_eq!(held_reads::sent(name), [None, c("c1"), c("c3")]);
    }
}
