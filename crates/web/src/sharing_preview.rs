// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! S-04 sharing: what the member chose to share, the preview that shows what
//! would be shared with whom before anything is, the member's own shares and
//! what others shared with them. A preview opens only from an explicit
//! action, the share button of one item: a private item's preview opens in
//! the panel right below that button, where the member may also add their
//! other private items; a material's opens at the head of the area's column.
//! The server delivers only after the explicit `Share` of a matching,
//! unblocked preview. Cancelling closes the preview and nothing else.
//!
//! The state is the topic frame's ([`SharingState`]): the frame sends the
//! share and the stop-sharing requests, so a request outlives the preview that
//! made it and an unknown outcome keeps the same request to confirm.

use dioxus::prelude::*;
use ideapot_kernel::Uuid;
use ideapot_wire::{
    AiSessionWire, ChangeKind, OwnShareWire, ShareItemsWire, ShareSelectionWire,
    SharingContentWire, SharingExcludedWire, SharingPreviewRequestWire, SharingPreviewWire,
    SharingVersionWire, SourceBoundaryWire, StopSharingWire,
};

use crate::ai_output::{SharingAnswer, StaleNotice};
use crate::controls::{
    ActionControl, ActionKind, CheckOption, ChoiceGroup, EmptyState, FeedbackMessage, Tone,
};
use crate::form::record_anchor;
use crate::i18n::{use_text, Msg, Text};
use crate::permission_panel::{PanelRow, PermissionPanel};
use crate::sharing::FailureKind;
use crate::topic_frame::TopicFrameState;

/// Where an open preview is drawn: in the panel, right below the share
/// button of the private item it was opened from, or at the head of the
/// area's column (a material's, opened from its screen).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum PreviewPlace {
    Panel,
    Column,
}

/// Where a preview was opened from: the item it is of, the control the focus
/// returns to and the line that says it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ShareOrigin {
    /// The item the preview was opened for: always among what it shares, and
    /// the preview closes when that item can no longer be shared.
    pub(crate) item: ShareSelectionWire,
    /// The id of the control that opened the preview.
    pub(crate) focus_return: String,
    pub(crate) from: Msg,
}

/// Every change of the topic an open preview reads again for: the server
/// binds a share to the versions the preview was read at, and the web does
/// not guess which changes those are, so any change of the topic reads the
/// preview again before `Share` can send. `Resync`, `AccessRecheck` and an
/// unknown kind already read it again (the reset of `use_minimum`).
pub(crate) const PREVIEW_WAKE_KINDS: &[ChangeKind] = &[
    ChangeKind::Topic,
    ChangeKind::Material,
    ChangeKind::Claim,
    ChangeKind::Share,
    ChangeKind::AiSession,
    ChangeKind::ExpertRequest,
    ChangeKind::Understanding,
    ChangeKind::Agreement,
    ChangeKind::Execution,
    ChangeKind::ParticipationScope,
    ChangeKind::ClientRelay,
    ChangeKind::Artifact,
    ChangeKind::Concept,
    ChangeKind::Delivery,
];

/// The topic frame's state of sharing: what the open preview shares, the
/// preview and its recipients, the requests the frame keeps for an unknown
/// outcome and the sentences of the last results. A preview or a request
/// outlives a move between screens. Closing the panel closes a preview open
/// in it, and what a share from it did is said where it stays in view (see
/// [`SharingState::panel_closed`]); a coded refusal of the topic clears all
/// of it.
#[derive(Clone, Copy, PartialEq)]
pub(crate) struct SharingState {
    /// What the open preview shares: the item it was opened for, then what
    /// the member added under `Also share`.
    pub(crate) selection: Signal<Vec<ShareSelectionWire>>,
    pub(crate) preview: Signal<Option<(PreviewPlace, ShareOrigin)>>,
    pub(crate) recipients: Signal<Vec<Uuid>>,
    /// The share request kept until the server confirms it.
    pub(crate) retry: Signal<Option<ShareItemsWire>>,
    /// The sentence of what the last share did: shared, did not go through
    /// after its preview closed, or the item was no longer there.
    pub(crate) outcome: Signal<Option<(Tone, Msg)>>,
    /// Where `outcome` is said: below the share button with this id in the
    /// panel while the panel is open; with none (a material's share) or with
    /// the panel closed, at the head of the area's column.
    pub(crate) outcome_at: Signal<Option<String>>,
    /// The panel's share button whose preview sent the share under way.
    sent_by: Signal<Option<String>>,
    /// The sentence of a share that did not go through, inside the preview.
    pub(crate) failure: Signal<Option<(Tone, Msg)>>,
    pub(crate) stopping: Signal<Option<OwnShareWire>>,
    pub(crate) stop_retry: Signal<Option<StopSharingWire>>,
    pub(crate) stop_outcome: Signal<Option<(Tone, Msg)>>,
    pub(crate) busy: Signal<bool>,
    /// Raised to read the preview again (a rejection says it changed).
    pub(crate) refresh: Signal<u64>,
    /// Raised by a reset: an answer to a request sent before it lands nowhere.
    pub(crate) generation: Signal<u64>,
    /// Raised whenever a preview opens or closes: an answer to a share sent
    /// from an earlier preview never touches the one open now.
    epoch: Signal<u64>,
    /// Raised whenever the member moves to another screen (the route
    /// changes): what a share or a stop said on the screen left is not said
    /// on the one reached, and an answer sent before the move is told no
    /// sentence there.
    departures: Signal<u64>,
    /// Raised whenever the private panel closes: what a share or a stop sent
    /// from the panel says is not kept for the panel to open again.
    panel_departures: Signal<u64>,
    revision: Signal<u64>,
    send_share: Callback<ShareItemsWire>,
    send_stop: Callback<StopSharingWire>,
}

/// Whether an item of the member's session can still be shared: a question
/// whose answer is history and a summary that is history or no longer
/// readable cannot. Everything else is not this session's to judge.
pub(crate) fn still_shareable(current: &AiSessionWire, item: &ShareSelectionWire) -> bool {
    match item {
        ShareSelectionWire::Turn {
            session_id,
            turn_id,
        } if session_id.to_string() == current.session_id => current
            .turns
            .iter()
            .any(|turn| turn.turn_id == turn_id.to_string() && turn.answer.stale.is_empty()),
        ShareSelectionWire::Summary {
            session_id,
            summary_id,
        } if session_id.to_string() == current.session_id => {
            current.summaries.iter().any(|summary| {
                summary.summary_id == summary_id.to_string()
                    && summary.available
                    && summary.stale.is_empty()
            })
        }
        _ => true,
    }
}

/// Puts `value` in the list or takes it out.
pub(crate) fn toggle<T: PartialEq + 'static>(mut signal: Signal<Vec<T>>, value: T, checked: bool) {
    signal.write().retain(|item| item != &value);
    if checked {
        signal.write().push(value);
    }
}

/// Whether `Share` may send: nothing is under way, the preview shown is the
/// one for what is chosen now (the same items, the same recipients), it has
/// been read, it is not blocked and it has a recipient.
pub(crate) fn share_ready(
    busy: bool,
    loaded: bool,
    reviewed: &SharingPreviewRequestWire,
    items_now: &[ShareSelectionWire],
    recipients_now: &[Uuid],
    blocked: bool,
) -> bool {
    !busy
        && loaded
        && reviewed.items == items_now
        && reviewed.recipients == recipients_now
        && !blocked
        && !reviewed.recipients.is_empty()
}

/// What the member confirmed a copy for: the items, the recipients and the
/// server's preview tokens the confirmation was given at.
type AcknowledgementKey = (Vec<ShareSelectionWire>, Vec<Uuid>, Vec<SharingVersionWire>);

/// Whether the copy confirmation still holds: it was given for exactly what
/// the preview shows now. A change of the items, the recipients or the read
/// preview ends it; the server's token stays what authorizes the share.
fn acknowledgement_holds(given: Option<&AcknowledgementKey>, now: &AcknowledgementKey) -> bool {
    given == Some(now)
}

/// The title and closed source boundary of every online material a preview
/// carries.
fn online_boundaries(content: &[SharingContentWire]) -> Vec<(String, SourceBoundaryWire)> {
    content
        .iter()
        .filter_map(|item| {
            item.material_metadata
                .as_ref()
                .and_then(|metadata| metadata.online_boundary)
                .map(|boundary| (item.title.clone(), boundary))
        })
        .collect()
}

/// The label of a source boundary, chosen from the closed value.
fn boundary_label(t: Text, boundary: SourceBoundaryWire) -> String {
    t.get(match boundary {
        SourceBoundaryWire::PublicWeb => Msg::SourceBoundaryPublicWeb,
        SourceBoundaryWire::ConnectionInternal => Msg::SourceBoundaryConnectionInternal,
        SourceBoundaryWire::PublicChannel => Msg::SourceBoundaryPublicChannel,
        SourceBoundaryWire::PrivateChannel => Msg::SourceBoundaryPrivateChannel,
    })
    .into_owned()
}

/// Whether the preview shown is being read again for a change of the topic:
/// it was read for what is chosen now, and that read is not the last one any
/// more. (A preview read for another choice is not this; `Share` waits for
/// either.)
pub(crate) fn preview_updating(
    loaded: bool,
    reviewed: &SharingPreviewRequestWire,
    items_now: &[ShareSelectionWire],
    recipients_now: &[Uuid],
) -> bool {
    !loaded && reviewed.items == items_now && reviewed.recipients == recipients_now
}

/// The preview a `Share` press was made on while it was read again, kept
/// until that read returns, with the opening of the preview it belongs to.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct HeldPress {
    request: SharingPreviewRequestWire,
    value: SharingPreviewWire,
    epoch: u64,
}

/// The resource's state as it stands now, read when `Share` is pressed:
/// whether its read has settled, and the preview it holds (a failed read
/// holds none).
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct LiveRead {
    pub(crate) ready: bool,
    pub(crate) shown: Option<(SharingPreviewRequestWire, SharingPreviewWire)>,
}

/// What a press on `Share` does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum PressOutcome {
    /// Share what was drawn.
    Share,
    /// The read is running: keep the press until it returns.
    Keep,
    /// The read settled with a preview other than the one drawn: share
    /// nothing and say so.
    Changed,
    /// What is chosen cannot be shared (busy, nothing or nobody chosen,
    /// blocked, a copy not confirmed, a preview read for another choice).
    Nothing,
}

/// One decision for every press on `Share`, from the preview drawn (the one
/// the person looked at) and the resource as it stands now: a running read
/// keeps the press, a settled one is compared with what was drawn.
pub(crate) fn press_outcome(
    busy: bool,
    live: &LiveRead,
    drawn: (&SharingPreviewRequestWire, &SharingPreviewWire),
    items_now: &[ShareSelectionWire],
    recipients_now: &[Uuid],
    copy_confirmed: bool,
) -> PressOutcome {
    let (request, value) = drawn;
    let shareable = !items_now.is_empty()
        && copy_confirmed
        && share_ready(
            busy,
            true,
            request,
            items_now,
            recipients_now,
            !value.blocks.is_empty(),
        );
    if !shareable {
        return PressOutcome::Nothing;
    }
    if !live.ready {
        return PressOutcome::Keep;
    }
    match &live.shown {
        Some((shown_request, shown_value)) if shown_request == request && shown_value == value => {
            PressOutcome::Share
        }
        Some(_) => PressOutcome::Changed,
        None => PressOutcome::Nothing,
    }
}

/// What a kept press becomes when the preview is read again.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum HeldOutcome {
    /// The read is still running for the same choice.
    Wait,
    /// Share once, as pressed.
    Share,
    /// The preview differs from the one pressed on: share nothing and say so.
    Changed,
    /// The preview was opened again, the choice changed, `Share` is busy or
    /// the confirmation of a copy no longer holds: the press is not used.
    Drop,
}

/// The preview shown and the choice made now, against which a kept press is
/// decided. `loaded` once the read returned; `epoch` is the opening of the
/// preview now; `usable` is nothing under way and a needed copy confirmation
/// holding.
pub(crate) struct ReadNow<'a> {
    pub(crate) loaded: bool,
    pub(crate) request: &'a SharingPreviewRequestWire,
    pub(crate) value: &'a SharingPreviewWire,
    pub(crate) items: &'a [ShareSelectionWire],
    pub(crate) recipients: &'a [Uuid],
    pub(crate) epoch: u64,
    pub(crate) usable: bool,
}

/// Decides a kept press. Only an identical preview for the identical choice
/// in the same opening of the preview is shared.
pub(crate) fn held_outcome(held: &HeldPress, now: &ReadNow) -> HeldOutcome {
    if held.epoch != now.epoch
        || held.request.items != now.items
        || held.request.recipients != now.recipients
    {
        return HeldOutcome::Drop;
    }
    if !now.loaded {
        return HeldOutcome::Wait;
    }
    if now.request != &held.request {
        return HeldOutcome::Drop;
    }
    if now.value != &held.value {
        return HeldOutcome::Changed;
    }
    if !now.usable {
        return HeldOutcome::Drop;
    }
    HeldOutcome::Share
}

/// An edit of the choice ends a kept press and the sentence about one, as it
/// happens: restoring the choice afterwards does not bring either back.
fn drop_press(
    mut held: Signal<Option<HeldPress>>,
    mut changed_for: Signal<Option<(Vec<ShareSelectionWire>, Vec<Uuid>)>>,
) {
    held.set(None);
    changed_for.set(None);
}

/// One of the member's other private items a panel preview offers under
/// `Also share`.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct AlsoShareOption {
    pub(crate) id: String,
    pub(crate) label: Msg,
    pub(crate) item: ShareSelectionWire,
    /// History (a turn or a summary whose evidence changed) cannot be shared.
    pub(crate) disabled: bool,
}

/// The member's private items a preview opened for `opened` offers to share
/// with it, numbered as the panel numbers them: every turn, insight and
/// readable summary but `opened` itself; one that became history is offered
/// disabled.
pub(crate) fn also_share_options(
    session: &AiSessionWire,
    opened: &ShareSelectionWire,
) -> Vec<AlsoShareOption> {
    let Ok(session_id) = Uuid::parse_str(&session.session_id) else {
        return Vec::new();
    };
    let turns = session
        .turns
        .iter()
        .enumerate()
        .filter_map(|(index, turn)| {
            let n = index + 1;
            Some(AlsoShareOption {
                id: format!("also-share-qa-{n}"),
                label: Msg::SelectQaForSharing { n },
                item: ShareSelectionWire::Turn {
                    session_id,
                    turn_id: Uuid::parse_str(&turn.turn_id).ok()?,
                },
                disabled: !turn.answer.stale.is_empty(),
            })
        });
    let insights = session
        .insights
        .iter()
        .enumerate()
        .filter_map(|(index, insight)| {
            let n = index + 1;
            Some(AlsoShareOption {
                id: format!("also-share-insight-{n}"),
                label: Msg::SelectInsight { n },
                item: ShareSelectionWire::Insight {
                    session_id,
                    insight_id: Uuid::parse_str(&insight.insight_id).ok()?,
                },
                disabled: false,
            })
        });
    let summaries = session
        .summaries
        .iter()
        .enumerate()
        .filter(|(_, summary)| summary.available)
        .filter_map(|(index, summary)| {
            let n = index + 1;
            Some(AlsoShareOption {
                id: format!("also-share-summary-{n}"),
                label: Msg::SelectSummary { n },
                item: ShareSelectionWire::Summary {
                    session_id,
                    summary_id: Uuid::parse_str(&summary.summary_id).ok()?,
                },
                disabled: !summary.stale.is_empty(),
            })
        });
    turns
        .chain(insights)
        .chain(summaries)
        .filter(|option| &option.item != opened)
        .collect()
}

/// The elements the focus tries, in order, when a preview closes: the control
/// that opened it, then the panel's heading when that control is gone, then
/// the context header's button for the panel (focusing it opens nothing) when
/// the panel is closed or the screen of the control has been left, and last
/// the screen's wrapper `#main-content` (`tabindex=-1`, mounted by the shell
/// in every state, also when the header is gone because the topic list
/// failed to read).
fn focus_return_ids(origin: &ShareOrigin) -> [&str; 4] {
    [
        &origin.focus_return,
        "private-ai-heading",
        "private-facilitator-toggle",
        "main-content",
    ]
}

/// Closes the preview and asks for the focus to return to what opened it.
fn close_preview(
    preview: Signal<Option<(PreviewPlace, ShareOrigin)>>,
    failure: Signal<Option<(Tone, Msg)>>,
    epoch: Signal<u64>,
    focus: impl FnOnce(&[&str]),
) {
    let origin = preview.peek().as_ref().map(|(_, origin)| origin.clone());
    let mut preview = preview;
    preview.set(None);
    let mut failure = failure;
    failure.set(None);
    let mut epoch = epoch;
    epoch += 1;
    if let Some(origin) = origin {
        focus(&focus_return_ids(&origin));
    }
}

/// The request `Share` sends: the retained one when it is for the same
/// items, recipients and versions (the server confirms it as the same
/// command), otherwise a new command.
pub(crate) fn share_request(
    retained: Option<ShareItemsWire>,
    topic_id: Uuid,
    reviewed: &SharingPreviewRequestWire,
    versions: &[SharingVersionWire],
) -> ShareItemsWire {
    let proposed = ShareItemsWire {
        command_id: Uuid::now_v7(),
        topic_id,
        items: reviewed.items.clone(),
        recipients: reviewed.recipients.clone(),
        expected_versions: versions.to_vec(),
    };
    retained
        .filter(|old| {
            old.items == proposed.items
                && old.recipients == proposed.recipients
                && old.expected_versions == proposed.expected_versions
        })
        .unwrap_or(proposed)
}

/// What a failed share or stop says, and whether the preview is read again:
/// a rejection says what was previewed is not what is now.
pub(crate) fn failure_message(kind: FailureKind) -> (Tone, Msg, bool) {
    match kind {
        FailureKind::Stale => (Tone::Error, Msg::ShareFailStale, false),
        FailureKind::Changed => (Tone::Error, Msg::ShareFailChanged, true),
        FailureKind::Denied => (Tone::Error, Msg::ShareFailDenied, true),
        FailureKind::Unknown => (Tone::Warning, Msg::ShareFailUnknown, false),
    }
}

/// The sharing state, created once per topic by the topic frame. The
/// selection and an item's preview follow the session: what became history
/// leaves the selection, and the preview of an item that can no longer be
/// shared closes with a sentence. `revision` is the frame's: a confirmed
/// share or stop reads the topic's shares and content again.
pub(crate) fn use_sharing_state(
    session: Signal<Option<AiSessionWire>>,
    revision: Signal<u64>,
) -> SharingState {
    let selection = use_signal(Vec::new);
    let preview = use_signal(|| None);
    let recipients = use_signal(Vec::new);
    let retry = use_signal(|| None::<ShareItemsWire>);
    let outcome = use_signal(|| None);
    let outcome_at = use_signal(|| None);
    let sent_by = use_signal(|| None);
    let failure = use_signal(|| None);
    let stopping = use_signal(|| None);
    let stop_retry = use_signal(|| None::<StopSharingWire>);
    let stop_outcome = use_signal(|| None);
    let busy = use_signal(|| false);
    let refresh = use_signal(|| 0_u64);
    let generation = use_signal(|| 0_u64);
    let epoch = use_signal(|| 0_u64);
    let departures = use_signal(|| 0_u64);
    let panel_departures = use_signal(|| 0_u64);
    let send_share = use_callback(move |request: ShareItemsWire| {
        let started = *generation.peek();
        // The preview this share was sent from: the answer belongs to it alone.
        let sent_from = *epoch.peek();
        let sent_in = *departures.peek();
        let mut sent_by = sent_by;
        sent_by.set(panel_opener(&preview.peek()));
        let panel_sent_in = sent_by.peek().is_some().then(|| *panel_departures.peek());
        share_begins(stop_outcome);
        let mut retry = retry;
        retry.set(Some(request.clone()));
        let mut busy = busy;
        busy.set(true);
        let mut failure = failure;
        failure.set(None);
        spawn(async move {
            let result = crate::sharing::share_selected_items(request).await;
            if *generation.peek() != started {
                return;
            }
            settle_share(
                ShareCells {
                    retry,
                    outcome,
                    outcome_at,
                    sent_by,
                    failure,
                    recipients,
                    preview,
                    epoch,
                    refresh,
                    revision,
                    busy,
                    departures,
                    sent_in,
                    panel_departures,
                    panel_sent_in,
                },
                sent_from,
                result
                    .map(|_| ())
                    .map_err(|error| crate::sharing::failure_kind(&error)),
                crate::section_scroll::focus_first_present_when_settled,
            );
        });
    });
    let send_stop = use_callback(move |request: StopSharingWire| {
        let started = *generation.peek();
        let sent_in = *departures.peek();
        let panel_sent_in = *panel_departures.peek();
        let mut stop_retry = stop_retry;
        stop_retry.set(Some(request.clone()));
        let mut busy = busy;
        busy.set(true);
        stop_begins(outcome, outcome_at, stop_outcome);
        spawn(async move {
            let result = crate::sharing::stop_selected_share(request).await;
            if *generation.peek() != started {
                return;
            }
            settle_stop(
                StopCells {
                    stop_retry,
                    stopping,
                    stop_outcome,
                    revision,
                    busy,
                    departures,
                    sent_in,
                    panel_departures,
                    panel_sent_in,
                },
                result
                    .map(|_| ())
                    .map_err(|error| crate::sharing::failure_kind(&error)),
            );
        });
    });
    let state = SharingState {
        selection,
        preview,
        recipients,
        retry,
        outcome,
        outcome_at,
        departures,
        panel_departures,
        sent_by,
        failure,
        stopping,
        stop_retry,
        stop_outcome,
        busy,
        refresh,
        generation,
        epoch,
        revision,
        send_share,
        send_stop,
    };
    crate::work_mode::use_held_input(move || {
        held_by_sharing(
            (state.busy)() || state.retry.read().is_some() || state.stop_retry.read().is_some(),
            state.preview.read().is_some(),
        )
    });
    use_effect(move || {
        let Some(current) = session() else {
            return;
        };
        let retained: Vec<_> = state
            .selection
            .peek()
            .iter()
            .filter(|item| still_shareable(&current, item))
            .cloned()
            .collect();
        if *state.selection.peek() != retained {
            let mut selection = state.selection;
            selection.set(retained);
        }
        let gone = match &*state.preview.peek() {
            Some((_, origin)) => !still_shareable(&current, &origin.item),
            None => false,
        };
        if gone {
            state.gone();
        }
    });
    state
}

/// What the simple view would hide of the sharing state: a share or a stop
/// that is on its way or has no known result is one unconfirmed request;
/// otherwise an open preview (with what it would share) is one unsent input.
fn held_by_sharing(unconfirmed: bool, unsent: bool) -> crate::work_mode::Held {
    crate::work_mode::Held {
        unsent: u32::from(!unconfirmed && unsent),
        unconfirmed: u32::from(unconfirmed),
    }
}

/// The signals a share's answer settles.
#[derive(Clone, Copy)]
struct ShareCells {
    retry: Signal<Option<ShareItemsWire>>,
    outcome: Signal<Option<(Tone, Msg)>>,
    outcome_at: Signal<Option<String>>,
    sent_by: Signal<Option<String>>,
    failure: Signal<Option<(Tone, Msg)>>,
    recipients: Signal<Vec<Uuid>>,
    preview: Signal<Option<(PreviewPlace, ShareOrigin)>>,
    epoch: Signal<u64>,
    refresh: Signal<u64>,
    revision: Signal<u64>,
    busy: Signal<bool>,
    departures: Signal<u64>,
    /// The `departures` count when the share was sent.
    sent_in: u64,
    panel_departures: Signal<u64>,
    /// The `panel_departures` count when a share was sent from the panel.
    panel_sent_in: Option<u64>,
}

/// The signals the answer to a stop settles.
#[derive(Clone, Copy)]
struct StopCells {
    stop_retry: Signal<Option<StopSharingWire>>,
    stopping: Signal<Option<OwnShareWire>>,
    stop_outcome: Signal<Option<(Tone, Msg)>>,
    revision: Signal<u64>,
    busy: Signal<bool>,
    departures: Signal<u64>,
    /// The `departures` count when the stop was sent.
    sent_in: u64,
    panel_departures: Signal<u64>,
    /// The `panel_departures` count when the stop was sent (a stop is the
    /// panel's).
    panel_sent_in: u64,
}

/// What the answer to a stop does. A confirmed stop lands in the list either
/// way; its sentence is told only while the member is still on the screen
/// the stop was sent from.
fn settle_stop(cells: StopCells, result: Result<(), FailureKind>) {
    let StopCells {
        mut stop_retry,
        mut stopping,
        mut stop_outcome,
        mut revision,
        mut busy,
        departures,
        sent_in,
        panel_departures,
        panel_sent_in,
    } = cells;
    match result {
        Ok(()) => {
            stop_retry.set(None);
            stopping.set(None);
            if *departures.peek() == sent_in && *panel_departures.peek() == panel_sent_in {
                stop_outcome.set(Some((Tone::Success, Msg::SharingStopped)));
            }
            revision += 1;
        }
        Err(kind) => {
            let (tone, message, _) = failure_message(kind);
            stop_outcome.set(Some((tone, message)));
        }
    }
    busy.set(false);
}

/// The share button in the panel whose item preview is `preview`; none for a
/// material's preview at the head of the column, or no preview.
fn panel_opener(preview: &Option<(PreviewPlace, ShareOrigin)>) -> Option<String> {
    match preview {
        Some((PreviewPlace::Panel, origin)) => Some(origin.focus_return.clone()),
        _ => None,
    }
}

/// What a share's answer does. `sent_from` is the preview's epoch when the
/// share was sent: when that preview was cancelled, replaced or closed with
/// the panel meanwhile, the answer is told as the outcome and touches nothing
/// of the preview now open (its recipients, its failure line, its reading).
/// The outcome is said where the share was sent from (`sent_by`): below the
/// item's share button, or at the head of the column.
fn settle_share(
    cells: ShareCells,
    sent_from: u64,
    result: Result<(), FailureKind>,
    focus: impl FnOnce(&[&str]),
) {
    let ShareCells {
        mut retry,
        mut outcome,
        mut outcome_at,
        sent_by,
        mut failure,
        mut recipients,
        preview,
        epoch,
        mut refresh,
        mut revision,
        mut busy,
        departures,
        sent_in,
        panel_departures,
        panel_sent_in,
    } = cells;
    let current = *epoch.peek() == sent_from;
    // A share confirmed after the member moved to another screen, or closed
    // the panel it was sent from, is told no sentence and asks no focus.
    let away = *departures.peek() != sent_in
        || panel_sent_in.is_some_and(|sent| *panel_departures.peek() != sent);
    match result {
        Ok(()) => {
            retry.set(None);
            if !away {
                outcome.set(Some((Tone::Success, Msg::Shared)));
                outcome_at.set(sent_by.peek().clone());
            }
            if current {
                recipients.set(Vec::new());
                if away {
                    close_preview(preview, failure, epoch, |_| {});
                } else {
                    close_preview(preview, failure, epoch, focus);
                }
            }
            revision += 1;
        }
        Err(kind) => {
            let (tone, message, reread) = failure_message(kind);
            if current {
                failure.set(Some((tone, message)));
            } else {
                outcome.set(Some((tone, message)));
                outcome_at.set(sent_by.peek().clone());
            }
            if reread {
                retry.set(None);
                if current {
                    refresh += 1;
                }
            }
        }
    }
    busy.set(false);
}

/// A share starts: a stop's earlier success ends (the member moved on to
/// another change).
fn share_begins(stop_outcome: Signal<Option<(Tone, Msg)>>) {
    end_success(stop_outcome);
}

/// A stop starts: its own and a share's earlier success end.
fn stop_begins(
    outcome: Signal<Option<(Tone, Msg)>>,
    outcome_at: Signal<Option<String>>,
    stop_outcome: Signal<Option<(Tone, Msg)>>,
) {
    let mut outcome_at = outcome_at;
    if end_success(outcome) {
        outcome_at.set(None);
    }
    let mut stop_outcome = stop_outcome;
    stop_outcome.set(None);
}

/// Ends a success sentence; any other said result stays. Says whether one
/// ended.
fn end_success(said: Signal<Option<(Tone, Msg)>>) -> bool {
    let mut said = said;
    let ended = matches!(&*said.peek(), Some((Tone::Success, _)));
    if ended {
        said.set(None);
    }
    ended
}

impl SharingState {
    /// The member moved to another screen (the route changed): the sentence
    /// that said a share or a stop went through ends there, and an answer
    /// still under way is told no sentence on the screen reached. A failure,
    /// an unconfirmed result and the item-gone line stay: they are not a
    /// success.
    pub(crate) fn screen_left(self) {
        let mut departures = self.departures;
        departures += 1;
        if end_success(self.outcome) {
            let mut outcome_at = self.outcome_at;
            outcome_at.set(None);
        }
        end_success(self.stop_outcome);
    }

    /// Opens the preview of one item, in `place`: what it shares is that item
    /// alone until the member adds others under `Also share`.
    pub(crate) fn open_item(self, place: PreviewPlace, origin: ShareOrigin) {
        let mut selection = self.selection;
        selection.set(vec![origin.item.clone()]);
        let mut epoch = self.epoch;
        epoch += 1;
        let mut outcome = self.outcome;
        outcome.set(None);
        let mut outcome_at = self.outcome_at;
        outcome_at.set(None);
        end_success(self.stop_outcome);
        let mut failure = self.failure;
        failure.set(None);
        let mut preview = self.preview;
        preview.set(Some((place, origin)));
    }

    /// Adds one of the member's other items to what the open preview shares,
    /// or takes it out; the preview reads again for it.
    pub(crate) fn also_share(self, item: ShareSelectionWire, checked: bool) {
        toggle(self.selection, item, checked);
    }

    /// Closes the preview and gives the focus back to what opened it. Nothing
    /// else is touched: the selection and the recipients stay.
    pub(crate) fn close(self) {
        self.close_focusing(crate::section_scroll::focus_first_present_when_settled);
    }

    /// [`Self::close`] with the focus request given, so that what a close
    /// asks for can be observed.
    fn close_focusing(self, focus: impl FnOnce(&[&str])) {
        close_preview(self.preview, self.failure, self.epoch, focus);
    }

    /// The item the preview was of can no longer be shared: the preview
    /// closes and says so where its share would have.
    pub(crate) fn gone(self) {
        let at = panel_opener(&self.preview.peek());
        self.close();
        let mut outcome = self.outcome;
        outcome.set(Some((Tone::Info, Msg::ShareItemGone)));
        let mut outcome_at = self.outcome_at;
        outcome_at.set(at);
    }

    /// The panel closed. A preview open in it would be hidden with it, and
    /// so would what a share from it says: the preview closes (the panel's
    /// closing places the focus), a failure or an unconfirmed result it said
    /// becomes the outcome, and the answer to a share still under way from
    /// it, no longer the open preview's, becomes the outcome too — said at
    /// the head of the area's column while the panel is closed, below the
    /// item's share button once it is open again. A material's preview, in
    /// the column, stays. A success the panel said (a share's below its
    /// button, a stop's) ends with it and is not kept for the panel to open
    /// again; one still under way from it is told no sentence.
    pub(crate) fn panel_closed(self) {
        let mut panel_departures = self.panel_departures;
        panel_departures += 1;
        if self.outcome_at.peek().is_some() && end_success(self.outcome) {
            let mut outcome_at = self.outcome_at;
            outcome_at.set(None);
        }
        end_success(self.stop_outcome);
        let Some((PreviewPlace::Panel, origin)) = self.preview.peek().clone() else {
            return;
        };
        if let Some(said) = self.failure.peek().clone() {
            let mut outcome = self.outcome;
            outcome.set(Some(said));
            let mut outcome_at = self.outcome_at;
            outcome_at.set(Some(origin.focus_return));
        }
        close_preview(self.preview, self.failure, self.epoch, |_| {});
    }

    /// Sends the share (the frame sends it); an unknown outcome keeps the
    /// request.
    pub(crate) fn share(self, request: ShareItemsWire) {
        self.send_share.call(request);
    }

    /// Sends the request to stop one share.
    pub(crate) fn stop(self, request: StopSharingWire) {
        self.send_stop.call(request);
    }

    /// What a coded refusal of the topic does: nothing protected stays, and a
    /// request still in flight belongs to the generation before.
    pub(crate) fn reset(self) {
        let mut generation = self.generation;
        generation += 1;
        let mut epoch = self.epoch;
        epoch += 1;
        let mut selection = self.selection;
        selection.set(Vec::new());
        let mut preview = self.preview;
        preview.set(None);
        let mut recipients = self.recipients;
        recipients.set(Vec::new());
        let mut retry = self.retry;
        retry.set(None);
        let mut outcome = self.outcome;
        outcome.set(None);
        let mut outcome_at = self.outcome_at;
        outcome_at.set(None);
        let mut sent_by = self.sent_by;
        sent_by.set(None);
        let mut failure = self.failure;
        failure.set(None);
        let mut stopping = self.stopping;
        stopping.set(None);
        let mut stop_retry = self.stop_retry;
        stop_retry.set(None);
        let mut stop_outcome = self.stop_outcome;
        stop_outcome.set(None);
        let mut busy = self.busy;
        busy.set(false);
    }
}

/// The line that says what the preview leaves out: the member's other private
/// content, by kind and count.
fn excluded_notice(t: Text, excluded: &SharingExcludedWire) -> String {
    let counts = [excluded.turns, excluded.insights, excluded.summaries];
    let kinds = [
        Msg::ExcludedTurns {
            count: excluded.turns,
        },
        Msg::ExcludedInsights {
            count: excluded.insights,
        },
        Msg::ExcludedSummaries {
            count: excluded.summaries,
        },
    ];
    let parts: Vec<String> = kinds
        .into_iter()
        .zip(counts)
        .filter(|(_, count)| *count > 0)
        .map(|(kind, _)| t.get(kind).into_owned())
        .collect();
    let message = match parts.split_last() {
        None => Msg::ExcludedNone,
        Some((last, [])) => Msg::ExcludedOne { item: last.clone() },
        Some((last, earlier)) => Msg::ExcludedMany {
            earlier: earlier.join(", "),
            last: last.clone(),
        },
    };
    t.get(message).into_owned()
}

/// The start of what a share holds, for the list of the member's shares.
fn excerpt(content: &SharingContentWire) -> String {
    let text = if !content.body.is_empty() {
        content.body.as_str()
    } else if let Some(question) = &content.question {
        question.as_str()
    } else {
        content
            .answer
            .as_ref()
            .and_then(|answer| {
                answer
                    .evidence
                    .iter()
                    .chain(&answer.hypotheses)
                    .chain(&answer.unknowns)
                    .next()
            })
            .map_or(content.title.as_str(), String::as_str)
    };
    let mut chars = text.chars();
    let mut value: String = chars.by_ref().take(120).collect();
    if chars.next().is_some() {
        value.push('…');
    }
    value
}

/// The recipients' handles of a share, as one line.
fn handles_of(recipients: &[ideapot_wire::SharingRecipientWire]) -> String {
    recipients
        .iter()
        .map(|recipient| recipient.handle.as_str())
        .collect::<Vec<_>>()
        .join(", ")
}

/// What a kind the server names (`SharingContentWire::kind`, in English) is
/// called: the kinds it knows go through the catalog; one it does not know
/// is shown as it came.
fn kind_label(t: Text, kind: &str) -> String {
    let message = match kind {
        crate::machine_text::SHARING_KIND_QA => Msg::ShareKindQa,
        crate::machine_text::SHARING_KIND_SUMMARY => Msg::ShareKindSummary,
        crate::machine_text::SHARING_KIND_INSIGHT => Msg::ShareKindInsight,
        crate::machine_text::SHARING_KIND_MATERIAL => Msg::ShareKindMaterial,
        other => return other.to_owned(),
    };
    t.get(message).into_owned()
}

/// The title of shared content. The server titles an insight, a summary and a
/// Q&A with its kind, and (in the preview) by its kind and place (`Insight 1`,
/// `AI summary 2`, `Q&A 1`): decided by the item's KIND, never by the string
/// alone, those are the catalog's words with the number kept. A material's
/// title is its own and stays as written, whatever it says; a Q&A's number
/// reads the same in both languages.
fn title_label(t: Text, content: &SharingContentWire) -> String {
    let kind = content.kind.as_str();
    if content.title == kind && kind != crate::machine_text::SHARING_KIND_MATERIAL {
        kind_label(t, kind)
    } else if let Some(n) = numbered(&content.title, kind) {
        match kind {
            crate::machine_text::SHARING_KIND_SUMMARY => t.get(Msg::SummaryItem { n }).into_owned(),
            crate::machine_text::SHARING_KIND_INSIGHT => t.get(Msg::InsightItem { n }).into_owned(),
            _ => content.title.clone(),
        }
    } else {
        content.title.clone()
    }
}

/// The number of a label `{prefix} {n}`.
fn numbered(label: &str, prefix: &str) -> Option<usize> {
    label
        .strip_prefix(prefix)
        .and_then(|rest| rest.strip_prefix(' '))
        .and_then(|number| number.parse::<usize>().ok())
}

/// An item the server labels by kind and place (`AI summary 2`, `Insight 1`)
/// where its kind is not at hand (a block line's item): the labels it knows
/// are the catalog's, the number kept; any other label (a Q&A's, which reads
/// the same in both languages) is shown as it came.
fn item_label(t: Text, label: &str) -> String {
    if let Some(n) = numbered(label, crate::machine_text::SHARING_KIND_SUMMARY) {
        t.get(Msg::SummaryItem { n }).into_owned()
    } else if let Some(n) = numbered(label, crate::machine_text::SHARING_KIND_INSIGHT) {
        t.get(Msg::InsightItem { n }).into_owned()
    } else {
        label.to_owned()
    }
}

/// The line of one of the member's own shares: its kind, the start of what it
/// holds and who it is shared with.
pub(crate) fn own_share_line(t: Text, share: &OwnShareWire) -> String {
    // A text-blocked material shows the catalog's sentence, never its content.
    let excerpt = if share.unavailable.is_some() {
        t.get(Msg::OwnShareMaterialUnavailable).into_owned()
    } else {
        excerpt(&share.content)
    };
    t.get(Msg::OwnShareLine {
        kind: kind_label(t, &share.content.kind),
        excerpt,
        handles: handles_of(&share.recipients),
    })
    .into_owned()
}

/// One share received: who shared what, then the content.
#[component]
pub(crate) fn ReceivedShareItem(
    share: ideapot_wire::SharedItemWire,
    onfollow: EventHandler<String>,
) -> Element {
    let t = use_text();
    rsx! {
        div { class: "stack-tight",
            h4 {
                {t.get(Msg::SharedBy {
                    kind: kind_label(t, &share.content.kind),
                    sharer: share.sharer.clone(),
                }).into_owned()}
            }
            SharedContent { content: share.content.clone(), onfollow }
        }
    }
}

/// What was shared, as the person it was shared with sees it: the content
/// and, for AI output, the notices that make it history, generated and
/// partial. A shared answer is the sharer's, not the viewer's understanding.
#[component]
pub(crate) fn SharedContent(
    content: SharingContentWire,
    onfollow: EventHandler<String>,
) -> Element {
    let t = use_text();
    let kind = if content.kind == crate::machine_text::SHARING_KIND_SUMMARY {
        t.get(Msg::SharedSummaryDerived).into_owned()
    } else if content.kind == crate::machine_text::SHARING_KIND_QA {
        t.get(Msg::SharedQaOriginal).into_owned()
    } else {
        kind_label(t, &content.kind)
    };
    let title = title_label(t, &content);
    let by = t
        .get(Msg::SharedByAuthor {
            author: content.author.clone(),
        })
        .into_owned();
    let structured = crate::sharing::structured_channel(&content);
    rsx! {
        article { class: "shared-content",
            h4 { "{title}" }
            p { "{kind} · {by}" }
            if content.answer.is_none() {
                StaleNotice { reasons: content.stale.clone() }
            }
            if let Some(metadata) = &content.material_metadata {
                dl { "data-component": "shared-material-metadata",
                    dt { "{t.get(Msg::SharedOriginalLocation)}" }
                    dd { "{metadata.original_location}" }
                    dt { "{t.get(Msg::SharedSourceRevision)}" }
                    dd { "{metadata.source_revision}" }
                    dt { "{t.get(Msg::SharedAuthoredAt)}" }
                    dd {
                        {metadata
                            .authored_at_micros
                            .map(|micros| crate::workbench::utc(micros, &t))
                            .unwrap_or_else(|| t.get(Msg::SharedUnknown).into_owned())}
                    }
                    dt { "{t.get(Msg::SharedChannel)}" }
                    dd { "{metadata.channel}" }
                    if let Some(boundary) = metadata.online_boundary {
                        dt { "{t.get(Msg::SharingBoundaryHeading)}" }
                        dd { "{boundary_label(t, boundary)}" }
                    }
                }
                if metadata.online_boundary.is_some() {
                    p { class: "type-meta", "{t.get(Msg::SharedOnlineNote)}" }
                }
                // What a conversation copy covers, and that a message that
                // agrees is not the team's agreement.
                if let Some(scope) = &metadata.conversation_scope {
                    p { class: "source-record__row", "data-component": "shared-conversation-scope",
                        {t.get(Msg::ConversationScopeLine { label: scope.clone() }).into_owned()}
                    }
                    {crate::conversation::agreement_lines(t)}
                }
                // The status S-05 shows travels with the shared material.
                if let Some(extraction) = &metadata.extraction {
                    p { "{extraction}" }
                }
                if let Some(reason) = &metadata.extraction_reason {
                    p { {t.get(Msg::SharedExtractionReason { reason: reason.clone() }).into_owned()} }
                }
                if let Some(offline) = &metadata.offline {
                    div { role: "group", "aria-label": "{t.get(Msg::SharedOfflineGroup)}", class: "stack-tight",
                        p { {t.get(Msg::SharedOfflineKind { kind: offline.kind.clone() }).into_owned()} }
                        if let Some(status) = &offline.status {
                            p { class: "type-label", "{status}" }
                        }
                        p { {t.get(Msg::SharedRecorder { author: content.author.clone() }).into_owned()} }
                        p { class: "pre-wrap",
                            {t.get(Msg::SharedParticipation { context: offline.participation_context.clone() }).into_owned()}
                        }
                    }
                }
            }
            // An offline record's or image's body shows as S-05 shows it.
            if let Some(channel) = structured {
                crate::materials::MaterialBody { channel, body: content.body.clone() }
            } else if !content.body.is_empty() {
                p { class: "pre-wrap", "{content.body}" }
            }
            if let Some(question) = &content.question {
                h5 { "{t.get(Msg::QuestionField)}" }
                p { "{question}" }
            }
            if let Some(answer) = &content.answer {
                SharingAnswer { answer: answer.clone(), onfollow }
            }
            if !content.inputs.is_empty() {
                h5 { "{t.get(Msg::InputsUsed)}" }
                for (index, input) in content.inputs.iter().enumerate() {
                    p { key: "{index}", "{input.title}" }
                }
            }
        }
    }
}

/// The preview drawn in `place` while one is open there: at the head of the
/// area's column (`opener` `None`), or in the panel right below the share
/// button whose id is `opener`. Keyed by the item and the control it was
/// opened from, so opening another remounts it: the read starts again and
/// the focus goes to its heading.
#[component]
pub(crate) fn SharingPreview(
    topic_id: String,
    place: PreviewPlace,
    #[props(default)] opener: Option<String>,
) -> Element {
    let frame = use_context::<TopicFrameState>();
    let topic = Uuid::parse_str(&topic_id).ok();
    let (Some(topic), Some((open_in, origin))) = (topic, (frame.sharing.preview)()) else {
        return rsx! {};
    };
    if open_in != place
        || opener
            .as_ref()
            .is_some_and(|opener| opener != &origin.focus_return)
    {
        return rsx! {};
    }
    let key = format!("{:?}", (&origin.item, &origin.focus_return));
    rsx! {
        for key in [key] {
            PreviewBody { key: "{key}", topic, place, origin: origin.clone() }
        }
    }
}

/// The preview body; the simple view hides all of it (`WriteRegion`: mounted,
/// so the chosen recipients and the read stay).
#[component]
fn PreviewBody(topic: Uuid, place: PreviewPlace, origin: ShareOrigin) -> Element {
    let t = use_text();
    let frame = use_context::<TopicFrameState>();
    let sharing = frame.sharing;
    let mut live = use_context::<crate::live_updates::LiveState>();
    let mut cursor = use_signal(String::new);
    let minimum = crate::live_updates::use_minimum(Some(topic.to_string()), PREVIEW_WAKE_KINDS);
    let preview = use_resource(move || {
        let _again = (sharing.refresh)();
        let minimum = minimum().cursor;
        let request = SharingPreviewRequestWire {
            topic_id: topic,
            items: (sharing.selection)(),
            recipients: (sharing.recipients)(),
        };
        async move {
            let result = crate::live_updates::read_reflected(|| {
                crate::sharing::preview_sharing_reflected(request.clone(), minimum.clone())
            })
            .await
            .map(|(value, position)| {
                if minimum.is_some() {
                    live.applied.set(Some(position.clone()));
                }
                cursor.set(position);
                value
            });
            (request, result)
        }
    });
    let follow = use_callback(move |target: String| {
        let mut request = frame.detail_request;
        request.set(Some(crate::topic_frame::DetailRequest::new(target)));
    });
    let live_read = use_callback(move |_: ()| LiveRead {
        ready: *preview.state().peek() == UseResourceState::Ready,
        shown: preview
            .peek()
            .as_ref()
            .and_then(|(request, result)| Some((request.clone(), result.as_ref().ok()?.clone()))),
    });
    let loaded = *preview.state().read() == UseResourceState::Ready;
    rsx! {
        crate::work_mode::WriteRegion {
            section {
                id: "sharing-preview",
                class: "sharing-preview",
                "data-component": "sharing-preview",
                "data-reflected-cursor": "{cursor}",
                "aria-labelledby": "sharing-heading",
                tabindex: "-1",
                onkeydown: move |event| {
                    if event.key() == Key::Escape {
                        sharing.close();
                    }
                },
                // In the panel it is a part of the item it was opened from
                // (the panel's heading is the `h2`); at the head of the
                // column it is one of the screen's sections.
                if place == PreviewPlace::Panel {
                    h3 {
                        id: "sharing-heading",
                        class: "type-heading focus-target",
                        tabindex: "-1",
                        onmounted: move |event| {
                            spawn(async move {
                                let _ = event.set_focus(true).await;
                            });
                        },
                        "{t.get(Msg::ReviewBeforeSharing)}"
                    }
                } else {
                    h2 {
                        id: "sharing-heading",
                        class: "type-heading focus-target",
                        tabindex: "-1",
                        onmounted: move |event| {
                            spawn(async move {
                                let _ = event.set_focus(true).await;
                            });
                        },
                        "{t.get(Msg::ReviewBeforeSharing)}"
                    }
                }
                p { class: "sharing-preview__from", {t.get(origin.from.clone()).into_owned()} }
                match &*preview.read() {
                    Some((request, Ok(value))) => rsx! {
                        PreviewReady {
                            topic,
                            place,
                            opened: origin.item.clone(),
                            request: request.clone(),
                            value: value.clone(),
                            loaded,
                            live_read,
                            onfollow: move |target| follow.call(target),
                        }
                    },
                    Some((_, Err(_))) => rsx! {
                        FeedbackMessage {
                            id: "sharing-preview-unavailable",
                            tone: Tone::Error,
                            text: t.get(Msg::PreviewUnavailable).into_owned(),
                        }
                        PreviewActions {}
                    },
                    None => rsx! {
                        FeedbackMessage {
                            id: "sharing-preview-preparing",
                            tone: Tone::Info,
                            text: t.get(Msg::PreviewPreparing).into_owned(),
                        }
                        PreviewActions {}
                    },
                }
            }
        }
    }
}

/// What the preview holds once it is read: the content, the member's other
/// items to share with it (in the panel), what is left out, the recipients
/// with the scope and the permission, why `Share` can or cannot be used, and
/// `Share` itself with the ways back.
#[component]
pub(crate) fn PreviewReady(
    topic: Uuid,
    place: PreviewPlace,
    /// The item the preview was opened for.
    opened: ShareSelectionWire,
    request: SharingPreviewRequestWire,
    value: ideapot_wire::SharingPreviewWire,
    loaded: bool,
    live_read: Callback<(), LiveRead>,
    onfollow: EventHandler<String>,
) -> Element {
    let t = use_text();
    let frame = use_context::<TopicFrameState>();
    let sharing = frame.sharing;
    let items_now = (sharing.selection)();
    let also = match place {
        PreviewPlace::Panel => (frame.assistant.session)()
            .map(|session| also_share_options(&session, &opened))
            .unwrap_or_default(),
        PreviewPlace::Column => Vec::new(),
    };
    let recipients_now = (sharing.recipients)();
    let busy = (sharing.busy)();
    let failure = (sharing.failure)();
    let blocked = !value.blocks.is_empty();
    // Nothing to share (every item it held left it): `Share` waits, and the
    // line says so.
    let nothing_chosen = items_now.is_empty();
    // The source boundary of every online material this preview copies.
    let boundaries = online_boundaries(&value.content);
    let acknowledgement_key = (
        items_now.clone(),
        recipients_now.clone(),
        value.expected_versions.clone(),
    );
    let mut acknowledged = use_signal(|| None::<AcknowledgementKey>);
    // A confirmation belongs to one reading of one choice: any change of the
    // items, the recipients or the preview read ends it, so choosing the same
    // items again later asks again.
    use_effect(use_reactive!(|items_now, recipients_now, value| {
        let _ = (&items_now, &recipients_now, &value);
        acknowledged.set(None);
    }));
    // A press on `Share` while the preview is read again is kept with the
    // preview it was made on; `changed_for` is the choice for which a kept
    // press met a different preview.
    let mut held = use_signal(|| None::<HeldPress>);
    let mut changed_for = use_signal(|| None::<(Vec<ShareSelectionWire>, Vec<Uuid>)>);
    use_effect(use_reactive!(
        |loaded, request, value, items_now, recipients_now| {
            let Some(kept) = held.peek().clone() else {
                return;
            };
            let key = (
                items_now.clone(),
                recipients_now.clone(),
                value.expected_versions.clone(),
            );
            let copy_confirmed = online_boundaries(&value.content).is_empty()
                || acknowledgement_holds(acknowledged.peek().as_ref(), &key);
            match held_outcome(
                &kept,
                &ReadNow {
                    loaded,
                    request: &request,
                    value: &value,
                    items: &items_now,
                    recipients: &recipients_now,
                    epoch: *sharing.epoch.peek(),
                    usable: !*sharing.busy.peek() && copy_confirmed,
                },
            ) {
                HeldOutcome::Wait => {}
                HeldOutcome::Drop => held.set(None),
                HeldOutcome::Changed => {
                    held.set(None);
                    changed_for.set(Some((items_now, recipients_now)));
                }
                HeldOutcome::Share => {
                    held.set(None);
                    let proposed = share_request(
                        sharing.retry.peek().clone(),
                        topic,
                        &request,
                        &value.expected_versions,
                    );
                    sharing.share(proposed);
                }
            }
        }
    ));
    let press_changed =
        changed_for.read().as_ref() == Some(&(items_now.clone(), recipients_now.clone()));
    let has_copy = !boundaries.is_empty();
    let confirmed = acknowledgement_holds(acknowledged.read().as_ref(), &acknowledgement_key);
    let unconfirmed_copy = !boundaries.is_empty() && !confirmed;
    let share_blocked = nothing_chosen
        || unconfirmed_copy
        || !share_ready(busy, loaded, &request, &items_now, &recipients_now, blocked);
    let updating = preview_updating(loaded, &request, &items_now, &recipients_now);
    // Every press on `Share`, ready or not, is decided by `press_outcome` from
    // the preview drawn and the resource as it stands at the press.
    let press = {
        let request = request.clone();
        let value = value.clone();
        std::rc::Rc::new(move || {
            let items_now = sharing.selection.peek().clone();
            let recipients_now = sharing.recipients.peek().clone();
            // The confirmation is read as it stands now, never as it stood
            // when this was drawn.
            let key = (
                items_now.clone(),
                recipients_now.clone(),
                value.expected_versions.clone(),
            );
            let copy_confirmed =
                !has_copy || acknowledgement_holds(acknowledged.peek().as_ref(), &key);
            let (mut held, mut changed_for) = (held, changed_for);
            changed_for.set(None);
            // Read out before the match: a guard held across it would still be
            // borrowed when the share sets `busy`.
            let busy_now = *sharing.busy.peek();
            let live = live_read.call(());
            match press_outcome(
                busy_now,
                &live,
                (&request, &value),
                &items_now,
                &recipients_now,
                copy_confirmed,
            ) {
                PressOutcome::Nothing => {}
                PressOutcome::Keep => {
                    if held.peek().is_none() {
                        held.set(Some(HeldPress {
                            request: request.clone(),
                            value: value.clone(),
                            epoch: *sharing.epoch.peek(),
                        }));
                    }
                }
                PressOutcome::Changed => {
                    changed_for.set(Some((items_now, recipients_now)));
                }
                PressOutcome::Share => {
                    let proposed = share_request(
                        sharing.retry.peek().clone(),
                        topic,
                        &request,
                        &value.expected_versions,
                    );
                    sharing.share(proposed);
                }
            }
        })
    };
    rsx! {
        h3 { "{t.get(Msg::SelectedContent)}" }
        for (index, content) in value.content.iter().enumerate() {
            SharedContent { key: "{index}", content: content.clone(), onfollow }
        }
        if !boundaries.is_empty() {
            section {
                class: "stack-tight",
                "data-component": "source-boundary",
                "aria-labelledby": "sharing-boundary-heading",
                h3 { id: "sharing-boundary-heading", class: "type-heading", "{t.get(Msg::SharingBoundaryHeading)}" }
                for (index, (title, boundary)) in boundaries.iter().enumerate() {
                    p { key: "{index}",
                        {t.get(Msg::SharingBoundaryLine {
                            title: title.clone(),
                            boundary: boundary_label(t, *boundary),
                        }).into_owned()}
                    }
                }
                p { "{t.get(Msg::SharingBoundaryNoAccess)}" }
                p { "{t.get(Msg::SharingBoundaryNoOnward)}" }
                if boundaries.iter().any(|(_, boundary)| *boundary != SourceBoundaryWire::PublicWeb) {
                    FeedbackMessage {
                        id: "sharing-boundary-warning",
                        tone: Tone::Warning,
                        text: t.get(Msg::SharingBoundaryPrivateWarning).into_owned(),
                    }
                }
                ChoiceGroup { id: "sharing-boundary-confirm", legend: t.get(Msg::SharingBoundaryAckLegend).into_owned(),
                    CheckOption {
                        id: "sharing-boundary-ack",
                        label: t.get(Msg::SharingBoundaryAck).into_owned(),
                        checked: confirmed,
                        onchange: {
                            let key = acknowledgement_key.clone();
                            move |event: FormEvent| {
                                acknowledged.set(event.checked().then(|| key.clone()));
                            }
                        },
                    }
                }
            }
        }
        if !also.is_empty() {
            ChoiceGroup { id: "sharing-also", legend: t.get(Msg::PreviewAlsoShare).into_owned(),
                for option in also {
                    {
                        let AlsoShareOption { id, label, item, disabled } = option;
                        let checked = !disabled && items_now.contains(&item);
                        rsx! {
                            CheckOption {
                                key: "{id}",
                                id: id.clone(),
                                label: t.get(label).into_owned(),
                                checked,
                                disabled,
                                onchange: move |event: FormEvent| {
                                    if !disabled {
                                        drop_press(held, changed_for);
                                        sharing.also_share(item.clone(), event.checked());
                                    }
                                },
                            }
                        }
                    }
                }
            }
        }
        p { "{excluded_notice(t, &value.excluded)}" }
        PermissionPanel {
            id: "sharing-permission",
            heading: Msg::PreviewPermissionHeading,
            rows: vec![
                PanelRow::new(Msg::ScopeLabel, Msg::ThisTopic),
                PanelRow::new(Msg::PermissionLabel, Msg::ReadPermission),
            ],
            note: Some(Msg::StopBoundary),
            ChoiceGroup { id: "sharing-recipients", legend: t.get(Msg::Recipients).into_owned(),
                for (index, candidate) in value.candidates.iter().enumerate() {
                    {
                        let id = candidate.principal_id;
                        rsx! {
                            CheckOption {
                                key: "{index}",
                                id: "sharing-recipient-{index + 1}",
                                label: candidate.handle.clone(),
                                checked: recipients_now.contains(&id),
                                onchange: move |event: FormEvent| {
                                    drop_press(held, changed_for);
                                    toggle(sharing.recipients, id, event.checked());
                                },
                            }
                        }
                    }
                }
            }
            // Read again for a change of the topic: what it says may no
            // longer hold, and `Share` waits for the new read.
            if updating {
                FeedbackMessage {
                    id: "sharing-reason",
                    tone: Tone::Info,
                    text: t.get(Msg::PreviewUpdating).into_owned(),
                }
            } else if nothing_chosen {
                FeedbackMessage {
                    id: "sharing-reason",
                    tone: Tone::Info,
                    text: t.get(Msg::SelectAtLeastOne).into_owned(),
                }
            } else if blocked {
                div {
                    id: "sharing-reason",
                    "data-component": "feedback-message",
                    role: "status",
                    class: "feedback-message feedback-message--error",
                    div { class: "stack-tight",
                        p { "{t.get(Msg::PreviewBlocked)}" }
                        for (index, block) in value.blocks.iter().enumerate() {
                            div { key: "reason-{index}", class: "stack-tight",
                                p {
                                    {t.get(Msg::PreviewBlockLine {
                                        handle: block.recipient_handle.clone(),
                                        input: block.input_title.clone(),
                                        item: item_label(t, &block.item_title),
                                    }).into_owned()}
                                }
                                ActionControl {
                                    id: "sharing-remove-recipient-{index + 1}",
                                    label: t.get(Msg::RemoveRecipient { handle: block.recipient_handle.clone() }).into_owned(),
                                    kind: ActionKind::Secondary,
                                    onclick: {
                                        let id = block.recipient_id;
                                        move |_| {
                                            drop_press(held, changed_for);
                                            let mut recipients = sharing.recipients;
                                            recipients.write().retain(|recipient| recipient != &id);
                                        }
                                    },
                                }
                            }
                        }
                    }
                }
            } else if recipients_now.is_empty() {
                FeedbackMessage {
                    id: "sharing-reason",
                    tone: Tone::Info,
                    text: t.get(Msg::PreviewChooseRecipient).into_owned(),
                }
            } else if unconfirmed_copy {
                FeedbackMessage {
                    id: "sharing-reason",
                    tone: Tone::Info,
                    text: t.get(Msg::SharingBoundaryAckNeeded).into_owned(),
                }
            } else {
                FeedbackMessage {
                    id: "sharing-reason",
                    tone: Tone::Info,
                    text: t.get(Msg::PreviewAllAccess).into_owned(),
                }
            }
        }
        if let Some((tone, message)) = failure {
            FeedbackMessage { id: "sharing-failure", tone, text: t.get(message).into_owned() }
        }
        if press_changed {
            FeedbackMessage {
                id: "sharing-press-changed",
                tone: Tone::Warning,
                text: t.get(Msg::PreviewPressChanged).into_owned(),
            }
        }
        PreviewActions {
            ActionControl {
                id: "share-confirm",
                label: t.get(Msg::Share).into_owned(),
                kind: ActionKind::Primary,
                busy,
                busy_label: t.get(Msg::AskWorking).into_owned(),
                blocked: share_blocked,
                described_by: "sharing-reason",
                onblocked: {
                    let press = press.clone();
                    move |_| press()
                },
                onclick: {
                    let press = press.clone();
                    move |_| press()
                },
            }
        }
    }
}

/// The ways out of a preview: back to the choice and cancel both close it and
/// change nothing else; what `children` adds (`Share`) comes first.
#[component]
fn PreviewActions(children: Element) -> Element {
    let t = use_text();
    let frame = use_context::<TopicFrameState>();
    let sharing = frame.sharing;
    rsx! {
        div { class: "action-row",
            {children}
            ActionControl {
                id: "share-back",
                label: t.get(Msg::BackToEdit).into_owned(),
                kind: ActionKind::Secondary,
                onclick: move |_| sharing.close(),
            }
            ActionControl {
                id: "share-cancel",
                label: t.get(Msg::Cancel).into_owned(),
                kind: ActionKind::Secondary,
                onclick: move |_| sharing.close(),
            }
        }
    }
}

/// The sentence of what the last share did, drawn in one place at a time:
/// in the panel (`place` `Panel`) right below the share button whose id is
/// `opener` when that button sent it and the panel is open; at the head of
/// the area's column (`Column`) for a material's share, and for any share
/// while the panel is closed.
#[component]
pub(crate) fn SharingOutcome(
    place: PreviewPlace,
    #[props(default)] opener: Option<String>,
) -> Element {
    let t = use_text();
    let frame = use_context::<TopicFrameState>();
    let panel_open = (use_context::<crate::context_header::TopicContext>().assistant)();
    let Some((tone, message)) = (frame.sharing.outcome)() else {
        return rsx! {};
    };
    let at = (frame.sharing.outcome_at)();
    let here = match place {
        PreviewPlace::Panel => panel_open && at.is_some() && at == opener,
        PreviewPlace::Column => !panel_open || at.is_none(),
    };
    if !here {
        return rsx! {};
    }
    rsx! {
        FeedbackMessage { id: "sharing-outcome", tone, text: t.get(message).into_owned() }
    }
}

/// The panel's sharing group, apart from the private conversation: the
/// member's own shares. Sharing starts from each item's own `Share` button.
#[component]
pub(crate) fn SharingSection(topic_id: String) -> Element {
    let t = use_text();
    rsx! {
        div { class: "private-facilitator__sharing-group",
            h3 { class: "type-label", "{t.get(Msg::SharingHeading)}" }
            YourShares { topic_id }
        }
    }
}

/// The member's own shares, each with the way to stop it (after a question
/// that says what stopping does and does not do).
#[component]
fn YourShares(topic_id: String) -> Element {
    let t = use_text();
    let frame = use_context::<TopicFrameState>();
    let sharing = frame.sharing;
    let mut live = use_context::<crate::live_updates::LiveState>();
    let mut cursor = use_signal(String::new);
    let topic = Uuid::parse_str(&topic_id).unwrap_or_default();
    let minimum = crate::live_updates::use_minimum(
        Some(topic_id),
        &[ChangeKind::Topic, ChangeKind::Share, ChangeKind::Material],
    );
    let own = use_resource(move || {
        let _revision = (frame.workbench_revision)();
        let minimum = minimum().cursor;
        async move {
            crate::live_updates::read_reflected(|| {
                crate::sharing::read_own_shares_reflected(topic, minimum.clone())
            })
            .await
            .map(|(value, position)| {
                if minimum.is_some() {
                    live.applied.set(Some(position.clone()));
                }
                cursor.set(position);
                value
            })
        }
    });
    let busy = (sharing.busy)();
    rsx! {
        section {
            class: "stack",
            "aria-label": "{t.get(Msg::YourShares)}",
            "data-reflected-cursor": "{cursor}",
            h4 { class: "type-label", "{t.get(Msg::YourShares)}" }
            match &*own.read() {
                Some(Ok(items)) => rsx! {
                    if items.is_empty() {
                        EmptyState { text: t.get(Msg::NoActiveShares).into_owned() }
                    } else {
                        ul { class: "item-list",
                            for share in items {
                                {
                                    let anchor = record_anchor("own-share", &share.share_id);
                                    rsx! {
                                        li { key: "{anchor}", id: "{anchor}", class: "item stack-tight",
                                            p {
                                                {own_share_line(t, share)}
                                            }
                                            div { class: "action-row",
                                                ActionControl {
                                                    id: "stop-{anchor}",
                                                    label: t.get(Msg::StopSharing).into_owned(),
                                                    kind: ActionKind::Secondary,
                                                    onclick: {
                                                        let share = share.clone();
                                                        move |_| {
                                                            let mut stopping = sharing.stopping;
                                                            stopping.set(Some(share.clone()));
                                                            let mut outcome = sharing.stop_outcome;
                                                            outcome.set(None);
                                                        }
                                                    },
                                                }
                                            }
                                        }
                                    }
                                }
                            }
                        }
                    }
                },
                Some(Err(_)) => rsx! {
                    FeedbackMessage {
                        id: "own-shares-unavailable",
                        tone: Tone::Error,
                        text: t.get(Msg::OwnSharesUnavailable).into_owned(),
                    }
                },
                None => rsx! {
                    FeedbackMessage {
                        id: "own-shares-loading",
                        tone: Tone::Info,
                        text: t.get(Msg::OwnSharesLoading).into_owned(),
                    }
                },
            }
            if let Some(share) = (sharing.stopping)() {
                crate::work_mode::WriteRegion {
                    p { {t.get(Msg::StopSharingConfirm { handles: handles_of(&share.recipients) }).into_owned()} }
                    div { class: "action-row",
                        ActionControl {
                            id: "confirm-stop-sharing",
                            label: t.get(Msg::ConfirmStopSharing).into_owned(),
                            kind: ActionKind::Danger,
                            busy,
                            busy_label: t.get(Msg::AskWorking).into_owned(),
                            onclick: move |_| {
                                if *sharing.busy.peek() {
                                    return;
                                }
                                let request = sharing
                                    .stop_retry
                                    .peek()
                                    .clone()
                                    .filter(|old| old.share_id == share.share_id)
                                    .unwrap_or_else(|| StopSharingWire {
                                        command_id: Uuid::now_v7(),
                                        topic_id: topic,
                                        share_id: share.share_id,
                                    });
                                sharing.stop(request);
                            },
                        }
                        ActionControl {
                            id: "keep-sharing",
                            label: t.get(Msg::KeepSharing).into_owned(),
                            kind: ActionKind::Secondary,
                            onclick: move |_| {
                                let mut stopping = sharing.stopping;
                                stopping.set(None);
                            },
                        }
                    }
                }
            }
            if let Some((tone, message)) = (sharing.stop_outcome)() {
                FeedbackMessage { id: "stop-sharing-outcome", tone, text: t.get(message).into_owned() }
            }
        }
    }
}

/// What others shared with the member in this topic (the evidence screen's
/// section). It reads again when the topic's shares or content change.
#[component]
pub(crate) fn ReceivedShares(
    topic_id: Uuid,
    workbench_revision: Signal<u64>,
    onfollow: EventHandler<String>,
) -> Element {
    let t = use_text();
    let mut live = use_context::<crate::live_updates::LiveState>();
    let mut reflected_cursor = use_signal(String::new);
    let minimum_cursor = crate::live_updates::use_minimum(
        Some(topic_id.to_string()),
        &[
            ChangeKind::Topic,
            ChangeKind::Share,
            ChangeKind::Material,
            ChangeKind::AiSession,
        ],
    );
    let received = use_resource(move || {
        let _revision = workbench_revision();
        let minimum = minimum_cursor().cursor;
        async move {
            crate::live_updates::read_reflected(|| {
                crate::sharing::read_received_shares_reflected(topic_id, minimum.clone())
            })
            .await
            .map(|(value, position)| {
                if minimum.is_some() {
                    live.applied.set(Some(position.clone()));
                }
                reflected_cursor.set(position);
                value
            })
        }
    });
    rsx! {
        section {
            class: "section stack",
            "aria-label": "{t.get(Msg::SharedWithYou)}",
            "data-reflected-cursor": "{reflected_cursor}",
            h3 { class: "type-label", "{t.get(Msg::SharedWithYou)}" }
            match &*received.read() {
                Some(Ok(items)) => rsx! {
                    if items.is_empty() {
                        EmptyState { text: t.get(Msg::NothingShared).into_owned() }
                    }
                    for share in items {
                        ReceivedShareItem { key: "{share.share_id}", share: share.clone(), onfollow }
                    }
                },
                Some(Err(_)) => rsx! {
                    FeedbackMessage {
                        id: "received-shares-unavailable",
                        tone: Tone::Error,
                        text: t.get(Msg::ReceivedUnavailable).into_owned(),
                    }
                },
                None => rsx! {
                    FeedbackMessage {
                        id: "received-shares-loading",
                        tone: Tone::Info,
                        text: t.get(Msg::ReceivedLoading).into_owned(),
                    }
                },
            }
        }
    }
}

#[cfg(all(test, feature = "server"))]
mod tests {
    use std::cell::RefCell;
    use std::rc::Rc;

    use ideapot_wire::workbench::OfflineMaterialWire;
    use ideapot_wire::{
        SharingBlockWire, SharingMaterialMetadataWire, SharingPreviewWire, SharingRecipientWire,
    };

    use super::*;

    #[test]
    fn held_sharing_counts_selection_and_preview_but_not_twice_for_a_request() {
        use crate::work_mode::Held;
        assert_eq!(held_by_sharing(false, false), Held::default());
        assert_eq!(
            held_by_sharing(false, true),
            Held {
                unsent: 1,
                unconfirmed: 0
            }
        );
        for chosen in [false, true] {
            assert_eq!(
                held_by_sharing(true, chosen),
                Held {
                    unsent: 0,
                    unconfirmed: 1
                }
            );
        }
    }
    use crate::context_header::{ContentView, TopicContext};
    use crate::form::tests::{fixtures, session_read};
    use crate::test_support::has_uuid;

    fn id(n: u128) -> Uuid {
        Uuid::from_u128(n)
    }

    fn turn() -> ShareSelectionWire {
        ShareSelectionWire::Turn {
            session_id: id(7),
            turn_id: id(4),
        }
    }

    fn insight() -> ShareSelectionWire {
        ShareSelectionWire::Insight {
            session_id: id(7),
            insight_id: id(5),
        }
    }

    // ── What the state and the pure rules decide ──

    type Slot = Rc<RefCell<Option<(SharingState, Signal<Option<AiSessionWire>>)>>>;

    #[component]
    fn StateHarness() -> Element {
        let slot = use_context::<Slot>();
        let session = use_signal(|| Some(session_read()));
        let revision = use_signal(|| 0_u64);
        let sharing = use_sharing_state(session, revision);
        *slot.borrow_mut() = Some((sharing, session));
        rsx! {}
    }

    fn mounted() -> (VirtualDom, SharingState, Signal<Option<AiSessionWire>>) {
        let slot = Slot::default();
        let mut dom = VirtualDom::new(StateHarness);
        dom.provide_root_context(slot.clone());
        dom.rebuild_in_place();
        let (sharing, session) = slot.borrow().expect("the harness drew");
        (dom, sharing, session)
    }

    fn settle(dom: &mut VirtualDom) {
        for _ in 0..4 {
            dom.render_immediate(&mut dioxus::dioxus_core::NoOpMutations);
        }
    }

    fn origin(item: ShareSelectionWire, from: Msg, focus_return: &str) -> ShareOrigin {
        ShareOrigin {
            item,
            focus_return: focus_return.to_owned(),
            from,
        }
    }

    fn from_turn() -> ShareOrigin {
        origin(turn(), Msg::PreviewFromQuestions, "share-qa-000000000004")
    }

    fn from_insight() -> ShareOrigin {
        origin(
            insight(),
            Msg::PreviewFromInsights,
            "share-insight-000000000005",
        )
    }

    fn material(n: u128) -> ShareSelectionWire {
        ShareSelectionWire::Material { material_id: id(n) }
    }

    #[test]
    fn opening_an_item_previews_it_alone_in_the_place_it_was_opened_from() {
        let (mut dom, sharing, _) = mounted();
        dom.in_scope(ScopeId::ROOT, || {
            // What an earlier preview shared does not carry over.
            let mut selection = sharing.selection;
            selection.set(vec![insight(), material(9)]);
            sharing.open_item(PreviewPlace::Panel, from_turn());
        });
        settle(&mut dom);
        dom.in_scope(ScopeId::ROOT, || {
            assert_eq!(*sharing.selection.peek(), vec![turn()]);
            match &*sharing.preview.peek() {
                Some((PreviewPlace::Panel, origin)) => {
                    assert_eq!(origin.item, turn());
                    assert_eq!(origin.from, Msg::PreviewFromQuestions);
                }
                other => panic!("not the panel's preview of the turn: {other:?}"),
            }
        });
        // A material's preview is the column's, of that material alone.
        dom.in_scope(ScopeId::ROOT, || {
            sharing.open_item(
                PreviewPlace::Column,
                origin(
                    material(9),
                    Msg::PreviewFromMaterial {
                        title: "Prep".into(),
                    },
                    "share-material-9",
                ),
            );
            assert!(matches!(
                &*sharing.preview.peek(),
                Some((PreviewPlace::Column, origin)) if origin.item == material(9)
            ));
            assert_eq!(*sharing.selection.peek(), vec![material(9)]);
        });
    }

    /// What a close asks the focus to try, from the preview opened with `origin`.
    fn requested_on_close(origin: ShareOrigin) -> Vec<String> {
        let (dom, sharing, _) = mounted();
        let requested = Rc::new(RefCell::new(None::<Vec<String>>));
        let seen = requested.clone();
        dom.in_scope(ScopeId::ROOT, || {
            sharing.open_item(PreviewPlace::Panel, origin);
            sharing.close_focusing(move |ids| {
                *seen.borrow_mut() = Some(ids.iter().map(|id| (*id).to_owned()).collect());
            });
            assert!(sharing.preview.peek().is_none());
        });
        let found = requested.borrow().clone();
        found.expect("closing a preview asks for the focus")
    }

    #[test]
    fn closing_asks_for_the_control_that_opened_it_then_for_places_that_are_always_there() {
        // Each origin is asked for first, then the panel's heading, then the
        // header's button: with the panel closed or the screen of the control
        // left, the focus still lands somewhere that is on the screen.
        for control in [
            "share-qa-000000000004",
            "share-summary-000000000006",
            "share-material-9",
            "share-insight-000000000005",
        ] {
            assert_eq!(
                requested_on_close(origin(turn(), Msg::PreviewFromQuestions, control)),
                [
                    control,
                    "private-ai-heading",
                    "private-facilitator-toggle",
                    "main-content"
                ],
                "{control}"
            );
        }
        // A preview that is not open asks for nothing.
        let (dom, sharing, _) = mounted();
        dom.in_scope(ScopeId::ROOT, || {
            let mut asked = false;
            sharing.close_focusing(|_| asked = true);
            assert!(!asked);
        });
    }

    #[test]
    fn closing_changes_nothing_but_the_preview() {
        let (mut dom, sharing, _) = mounted();
        dom.in_scope(ScopeId::ROOT, || {
            sharing.open_item(PreviewPlace::Panel, from_turn());
            sharing.also_share(insight(), true);
            // The preview came from the turn's share button.
            let opened_from = sharing.preview.peek().as_ref().unwrap().1.clone();
            assert_eq!(focus_return_ids(&opened_from)[0], "share-qa-000000000004");
            let mut recipients = sharing.recipients;
            recipients.set(vec![id(1)]);
            sharing.close();
            assert!(sharing.preview.peek().is_none());
            assert_eq!(*sharing.selection.peek(), vec![turn(), insight()]);
            assert_eq!(*sharing.recipients.peek(), vec![id(1)]);
        });
        settle(&mut dom);
    }

    fn cells_of(sharing: &SharingState) -> ShareCells {
        ShareCells {
            retry: sharing.retry,
            outcome: sharing.outcome,
            outcome_at: sharing.outcome_at,
            sent_by: sharing.sent_by,
            failure: sharing.failure,
            recipients: sharing.recipients,
            preview: sharing.preview,
            epoch: sharing.epoch,
            refresh: sharing.refresh,
            revision: sharing.revision,
            busy: sharing.busy,
            departures: sharing.departures,
            sent_in: *sharing.departures.peek(),
            panel_departures: sharing.panel_departures,
            panel_sent_in: sharing
                .sent_by
                .peek()
                .is_some()
                .then(|| *sharing.panel_departures.peek()),
        }
    }

    /// A share sent from the open preview, as `send_share` marks it: the
    /// share button of a panel preview is where its answer is said.
    fn sent_from_open_preview(sharing: SharingState) -> u64 {
        let mut sent_by = sharing.sent_by;
        sent_by.set(panel_opener(&sharing.preview.peek()));
        let mut busy = sharing.busy;
        busy.set(true);
        *sharing.epoch.peek()
    }

    /// UX A2: closing the panel never leaves what a share from it says in
    /// the hidden preview. Nothing in flight: the preview closes, nothing
    /// else. A failure or an unconfirmed result it said, and the answer to a
    /// share still under way, become the outcome, at its share button (said
    /// at the head of the column while the panel is closed). A material's
    /// preview, in the column, stays open.
    #[test]
    fn closing_the_panel_never_hides_what_a_share_from_it_says() {
        let (dom, sharing, _) = mounted();
        dom.in_scope(ScopeId::ROOT, || {
            // Nothing in flight: the preview closes, the choices stay.
            sharing.open_item(PreviewPlace::Panel, from_turn());
            let mut recipients = sharing.recipients;
            recipients.set(vec![id(1)]);
            sharing.panel_closed();
            assert!(sharing.preview.peek().is_none());
            assert!(sharing.outcome.peek().is_none());
            assert_eq!(*sharing.recipients.peek(), vec![id(1)]);
        });
        dom.in_scope(ScopeId::ROOT, || {
            // An unconfirmed result said in the preview: it becomes the
            // outcome, at the turn's share button.
            sharing.open_item(PreviewPlace::Panel, from_turn());
            let mut failure = sharing.failure;
            failure.set(Some((Tone::Warning, Msg::ShareFailUnknown)));
            sharing.panel_closed();
            assert!(sharing.preview.peek().is_none());
            assert!(sharing.failure.peek().is_none());
            assert_eq!(
                *sharing.outcome.peek(),
                Some((Tone::Warning, Msg::ShareFailUnknown))
            );
            assert_eq!(
                sharing.outcome_at.peek().as_deref(),
                Some("share-qa-000000000004")
            );
        });
        for (answer, said) in [
            (
                Err(FailureKind::Unknown),
                (Tone::Warning, Msg::ShareFailUnknown),
            ),
            (
                Err(FailureKind::Changed),
                (Tone::Error, Msg::ShareFailChanged),
            ),
        ] {
            dom.in_scope(ScopeId::ROOT, || {
                // A share under way when the panel closes: its answer is the
                // outcome, never a line of the closed preview.
                sharing.open_item(PreviewPlace::Panel, from_insight());
                let sent_from = sent_from_open_preview(sharing);
                let cells = cells_of(&sharing);
                sharing.panel_closed();
                assert!(sharing.preview.peek().is_none());
                settle_share(cells, sent_from, answer, |_| {
                    panic!("a closed preview asks for no focus")
                });
                assert!(sharing.failure.peek().is_none(), "{said:?}");
                assert_eq!(*sharing.outcome.peek(), Some(said.clone()));
                assert_eq!(
                    sharing.outcome_at.peek().as_deref(),
                    Some("share-insight-000000000005")
                );
                assert!(!*sharing.busy.peek());
            });
        }
        dom.in_scope(ScopeId::ROOT, || {
            // Positive control: with the panel open the same answer is said
            // inside the preview still open.
            sharing.open_item(PreviewPlace::Panel, from_insight());
            let sent_from = sent_from_open_preview(sharing);
            settle_share(
                cells_of(&sharing),
                sent_from,
                Err(FailureKind::Unknown),
                |_| {},
            );
            assert!(sharing.preview.peek().is_some());
            assert_eq!(
                *sharing.failure.peek(),
                Some((Tone::Warning, Msg::ShareFailUnknown))
            );
            assert!(sharing.outcome.peek().is_none());
            // A material's preview, in the column, stays when the panel
            // closes, and its share is said at the head of the column.
            sharing.open_item(
                PreviewPlace::Column,
                origin(
                    material(9),
                    Msg::PreviewFromMaterial {
                        title: "Prep".into(),
                    },
                    "share-material-000000000009",
                ),
            );
            sharing.panel_closed();
            assert!(sharing.preview.peek().is_some());
            let sent_from = sent_from_open_preview(sharing);
            settle_share(cells_of(&sharing), sent_from, Ok(()), |_| {});
            assert_eq!(*sharing.outcome.peek(), Some((Tone::Success, Msg::Shared)));
            assert!(sharing.outcome_at.peek().is_none());
        });
    }

    /// A share of the turn is sent from its preview; the member then opens
    /// the preview of the insight with recipient 2 chosen. Returns the epoch
    /// the share was sent from.
    fn share_pending_then_another_preview(sharing: SharingState) -> u64 {
        sharing.open_item(PreviewPlace::Panel, from_turn());
        let sent_from = *sharing.epoch.peek();
        let mut busy = sharing.busy;
        busy.set(true);
        let mut recipients = sharing.recipients;
        recipients.set(vec![id(1)]);
        // Cancel stays available while the share is under way; another item's
        // preview opens and its own recipient is chosen.
        sharing.close_focusing(|_| {});
        sharing.open_item(PreviewPlace::Panel, from_insight());
        recipients.set(vec![id(2)]);
        sent_from
    }

    #[test]
    fn a_late_share_answer_never_touches_a_preview_opened_after_it() {
        let (dom, sharing, _) = mounted();
        dom.in_scope(ScopeId::ROOT, || {
            // Success: told at the head of the column; B stays open with its recipients.
            let sent_from = share_pending_then_another_preview(sharing);
            settle_share(cells_of(&sharing), sent_from, Ok(()), |_| {});
            assert!(matches!(
                &*sharing.preview.peek(),
                Some((_, origin)) if origin.item == insight()
            ));
            assert_eq!(*sharing.recipients.peek(), vec![id(2)]);
            assert!(sharing.failure.peek().is_none());
            assert_eq!(*sharing.outcome.peek(), Some((Tone::Success, Msg::Shared)));
            assert!(sharing.retry.peek().is_none());
            assert!(!*sharing.busy.peek());
            assert_eq!(*sharing.revision.peek(), 1);
        });
        dom.in_scope(ScopeId::ROOT, || {
            // Failure: told at the head of the column too, never inside B; B is not read again.
            let mut outcome = sharing.outcome;
            outcome.set(None);
            let sent_from = share_pending_then_another_preview(sharing);
            let refreshed = *sharing.refresh.peek();
            settle_share(
                cells_of(&sharing),
                sent_from,
                Err(FailureKind::Changed),
                |_| {},
            );
            assert!(sharing.preview.peek().is_some());
            assert_eq!(*sharing.recipients.peek(), vec![id(2)]);
            assert!(sharing.failure.peek().is_none());
            assert_eq!(*sharing.refresh.peek(), refreshed);
            assert_eq!(
                *sharing.outcome.peek(),
                Some((Tone::Error, Msg::ShareFailChanged))
            );
            assert!(!*sharing.busy.peek());
        });
    }

    #[test]
    fn the_answer_to_the_preview_still_open_settles_it() {
        // Positive control for the test above: the same answers, for the
        // preview that sent the share, close it and clear its recipients, or
        // say what failed inside it and read it again.
        let (dom, sharing, _) = mounted();
        dom.in_scope(ScopeId::ROOT, || {
            sharing.open_item(PreviewPlace::Panel, from_turn());
            let mut recipients = sharing.recipients;
            recipients.set(vec![id(1)]);
            let sent_from = *sharing.epoch.peek();
            let refreshed = *sharing.refresh.peek();
            settle_share(
                cells_of(&sharing),
                sent_from,
                Err(FailureKind::Changed),
                |_| {},
            );
            assert_eq!(
                *sharing.failure.peek(),
                Some((Tone::Error, Msg::ShareFailChanged))
            );
            assert_eq!(*sharing.refresh.peek(), refreshed + 1);
            assert!(sharing.preview.peek().is_some());
            settle_share(cells_of(&sharing), sent_from, Ok(()), |_| {});
            assert!(sharing.preview.peek().is_none());
            assert!(sharing.recipients.peek().is_empty());
            assert!(sharing.failure.peek().is_none());
        });
    }

    fn stop_cells_of(sharing: &SharingState, sent_in: u64) -> StopCells {
        StopCells {
            stop_retry: sharing.stop_retry,
            stopping: sharing.stopping,
            stop_outcome: sharing.stop_outcome,
            revision: sharing.revision,
            busy: sharing.busy,
            departures: sharing.departures,
            sent_in,
            panel_departures: sharing.panel_departures,
            panel_sent_in: *sharing.panel_departures.peek(),
        }
    }

    /// S6=A: what said a share or a stop went through ends when the member
    /// moves to another area; a failure, an unconfirmed result and the
    /// item-gone line are not success and stay.
    #[test]
    fn a_success_sentence_ends_when_the_member_moves_to_another_area() {
        let (dom, sharing, _) = mounted();
        dom.in_scope(ScopeId::ROOT, || {
            sharing.open_item(PreviewPlace::Panel, from_turn());
            let sent_from = sent_from_open_preview(sharing);
            settle_share(cells_of(&sharing), sent_from, Ok(()), |_| {});
            assert_eq!(*sharing.outcome.peek(), Some((Tone::Success, Msg::Shared)));
            let mut stop_outcome = sharing.stop_outcome;
            stop_outcome.set(Some((Tone::Success, Msg::SharingStopped)));
            sharing.screen_left();
            assert!(sharing.outcome.peek().is_none());
            assert!(sharing.outcome_at.peek().is_none());
            assert!(sharing.stop_outcome.peek().is_none());
        });
        dom.in_scope(ScopeId::ROOT, || {
            // Positive control: a failure, an unconfirmed result and the
            // item-gone line stay across the move.
            for said in [
                (Tone::Error, Msg::ShareFailChanged),
                (Tone::Warning, Msg::ShareFailUnknown),
                (Tone::Info, Msg::ShareItemGone),
            ] {
                let mut outcome = sharing.outcome;
                outcome.set(Some(said.clone()));
                let mut stop_outcome = sharing.stop_outcome;
                stop_outcome.set(Some(said.clone()));
                sharing.screen_left();
                assert_eq!(*sharing.outcome.peek(), Some(said.clone()));
                assert_eq!(*sharing.stop_outcome.peek(), Some(said));
            }
        });
    }

    #[test]
    fn a_follow_up_change_ends_the_share_sentence() {
        let (dom, sharing, _) = mounted();
        dom.in_scope(ScopeId::ROOT, || {
            sharing.open_item(PreviewPlace::Panel, from_turn());
            let sent_from = sent_from_open_preview(sharing);
            settle_share(cells_of(&sharing), sent_from, Ok(()), |_| {});
            assert_eq!(*sharing.outcome.peek(), Some((Tone::Success, Msg::Shared)));
            // The next preview the member opens is the next change.
            sharing.open_item(PreviewPlace::Panel, from_insight());
            assert!(sharing.outcome.peek().is_none());
        });
    }

    #[test]
    fn a_share_confirmed_after_the_move_lands_but_says_nothing_there() {
        let (dom, sharing, _) = mounted();
        dom.in_scope(ScopeId::ROOT, || {
            sharing.open_item(PreviewPlace::Panel, from_turn());
            let mut recipients = sharing.recipients;
            recipients.set(vec![id(1)]);
            let sent_from = sent_from_open_preview(sharing);
            let cells = cells_of(&sharing);
            sharing.screen_left();
            settle_share(cells, sent_from, Ok(()), |_| {
                panic!("a screen the member left is asked no focus")
            });
            // The share is settled: the request is gone, the preview closed,
            // the shares read again; no sentence, no focus.
            assert!(sharing.outcome.peek().is_none());
            assert!(sharing.retry.peek().is_none());
            assert!(sharing.preview.peek().is_none());
            assert!(sharing.recipients.peek().is_empty());
            assert!(!*sharing.busy.peek());
            assert_eq!(*sharing.revision.peek(), 1);
        });
        dom.in_scope(ScopeId::ROOT, || {
            // Positive control: an unconfirmed answer after the move is told.
            sharing.open_item(PreviewPlace::Panel, from_turn());
            let sent_from = sent_from_open_preview(sharing);
            let cells = cells_of(&sharing);
            sharing.screen_left();
            settle_share(cells, sent_from, Err(FailureKind::Unknown), |_| {});
            assert_eq!(
                *sharing.failure.peek(),
                Some((Tone::Warning, Msg::ShareFailUnknown))
            );
        });
    }

    #[test]
    fn a_stop_confirmed_after_the_move_lands_but_says_nothing_there() {
        let (dom, sharing, _) = mounted();
        dom.in_scope(ScopeId::ROOT, || {
            // Positive control: on the screen it was sent from it is told.
            let mut busy = sharing.busy;
            busy.set(true);
            let sent_in = *sharing.departures.peek();
            settle_stop(stop_cells_of(&sharing, sent_in), Ok(()));
            assert_eq!(
                *sharing.stop_outcome.peek(),
                Some((Tone::Success, Msg::SharingStopped))
            );
            assert_eq!(*sharing.revision.peek(), 1);
            assert!(!*sharing.busy.peek());
            // Sent, then the member moves: confirmed, the stop lands in the
            // list (the read again) and its sentence is not drawn.
            let mut stop_outcome = sharing.stop_outcome;
            stop_outcome.set(None);
            let sent_in = *sharing.departures.peek();
            sharing.screen_left();
            let mut busy = sharing.busy;
            busy.set(true);
            settle_stop(stop_cells_of(&sharing, sent_in), Ok(()));
            assert!(sharing.stop_outcome.peek().is_none());
            assert!(sharing.stop_retry.peek().is_none());
            assert_eq!(*sharing.revision.peek(), 2);
            assert!(!*sharing.busy.peek());
            // An unconfirmed stop after the move keeps saying so.
            let sent_in = *sharing.departures.peek();
            sharing.screen_left();
            settle_stop(stop_cells_of(&sharing, sent_in), Err(FailureKind::Unknown));
            assert_eq!(
                *sharing.stop_outcome.peek(),
                Some((Tone::Warning, Msg::ShareFailUnknown))
            );
        });
    }

    #[test]
    fn closing_the_panel_ends_what_it_said_and_a_late_success_from_it_is_not_told() {
        let (dom, sharing, _) = mounted();
        dom.in_scope(ScopeId::ROOT, || {
            // A success said below a panel button, a stop's success and a
            // failure: closing the panel ends the successes only.
            sharing.open_item(PreviewPlace::Panel, from_turn());
            let sent_from = sent_from_open_preview(sharing);
            settle_share(cells_of(&sharing), sent_from, Ok(()), |_| {});
            let mut stop_outcome = sharing.stop_outcome;
            stop_outcome.set(Some((Tone::Success, Msg::SharingStopped)));
            sharing.panel_closed();
            assert!(sharing.outcome.peek().is_none());
            assert!(sharing.outcome_at.peek().is_none());
            assert!(sharing.stop_outcome.peek().is_none());
            let mut outcome = sharing.outcome;
            outcome.set(Some((Tone::Warning, Msg::ShareFailUnknown)));
            stop_outcome.set(Some((Tone::Warning, Msg::ShareFailUnknown)));
            sharing.panel_closed();
            assert!(sharing.outcome.peek().is_some());
            assert!(sharing.stop_outcome.peek().is_some());
        });
        dom.in_scope(ScopeId::ROOT, || {
            // A share and a stop sent from the panel, confirmed after it closed.
            let mut outcome = sharing.outcome;
            outcome.set(None);
            let mut stop_outcome = sharing.stop_outcome;
            stop_outcome.set(None);
            let before = *sharing.revision.peek();
            sharing.open_item(PreviewPlace::Panel, from_insight());
            let sent_from = sent_from_open_preview(sharing);
            let cells = cells_of(&sharing);
            let stop_cells = stop_cells_of(&sharing, *sharing.departures.peek());
            sharing.panel_closed();
            settle_share(cells, sent_from, Ok(()), |_| {});
            settle_stop(stop_cells, Ok(()));
            assert!(sharing.outcome.peek().is_none());
            assert!(sharing.stop_outcome.peek().is_none());
            assert!(sharing.retry.peek().is_none());
            assert!(sharing.stop_retry.peek().is_none());
            assert_eq!(*sharing.revision.peek(), before + 2);
            // Positive control: confirmed with the panel open they are told.
            sharing.open_item(PreviewPlace::Panel, from_insight());
            let sent_from = sent_from_open_preview(sharing);
            settle_share(cells_of(&sharing), sent_from, Ok(()), |_| {});
            settle_stop(stop_cells_of(&sharing, *sharing.departures.peek()), Ok(()));
            assert!(sharing.outcome.peek().is_some());
            assert!(sharing.stop_outcome.peek().is_some());
        });
    }

    #[test]
    fn starting_a_share_or_a_stop_ends_the_other_kinds_success() {
        let (dom, sharing, _) = mounted();
        dom.in_scope(ScopeId::ROOT, || {
            let said = |text: Msg| Some((Tone::Success, text));
            let (mut outcome, mut outcome_at, mut stop_outcome) =
                (sharing.outcome, sharing.outcome_at, sharing.stop_outcome);
            // A stop is said, then a share starts: the stop's sentence ends.
            stop_outcome.set(said(Msg::SharingStopped));
            share_begins(sharing.stop_outcome);
            assert!(sharing.stop_outcome.peek().is_none());
            // A share is said, then a stop starts: the share's sentence ends.
            outcome.set(said(Msg::Shared));
            outcome_at.set(Some("share-qa-000000000004".into()));
            stop_begins(sharing.outcome, sharing.outcome_at, sharing.stop_outcome);
            assert!(sharing.outcome.peek().is_none());
            assert!(sharing.outcome_at.peek().is_none());
            // Positive control: a failure of the other kind is not a success.
            outcome.set(Some((Tone::Warning, Msg::ShareFailUnknown)));
            stop_begins(sharing.outcome, sharing.outcome_at, sharing.stop_outcome);
            assert!(sharing.outcome.peek().is_some());
            stop_outcome.set(said(Msg::SharingStopped));
            sharing.open_item(PreviewPlace::Panel, from_turn());
            assert!(sharing.stop_outcome.peek().is_none());
        });
    }

    #[test]
    fn a_route_change_within_an_area_ends_the_success_and_a_held_answer_is_not_told() {
        // The route (not only the area) is the departure: `screen_left` is
        // what the frame calls for each route change.
        let (dom, sharing, _) = mounted();
        dom.in_scope(ScopeId::ROOT, || {
            sharing.open_item(PreviewPlace::Column, from_turn());
            let sent_from = sent_from_open_preview(sharing);
            let cells = cells_of(&sharing);
            sharing.screen_left();
            settle_share(cells, sent_from, Ok(()), |_| {
                panic!("a screen the member left is asked no focus")
            });
            assert!(sharing.outcome.peek().is_none());
            sharing.open_item(PreviewPlace::Column, from_turn());
            let sent_from = sent_from_open_preview(sharing);
            settle_share(cells_of(&sharing), sent_from, Ok(()), |_| {});
            assert!(sharing.outcome.peek().is_some());
            sharing.screen_left();
            assert!(sharing.outcome.peek().is_none());
        });
    }

    fn summary() -> ShareSelectionWire {
        ShareSelectionWire::Summary {
            session_id: id(7),
            summary_id: id(6),
        }
    }

    /// G7b: a panel preview offers the member's other items under `Also
    /// share`, numbered as the panel numbers them, the opened item not among
    /// them and what became history disabled; choosing one makes it part of
    /// what the preview is read for and shares.
    #[test]
    fn also_share_lists_the_members_other_shareable_items() {
        let current = session_read();
        let offered = |opened: &ShareSelectionWire, session: &AiSessionWire| {
            also_share_options(session, opened)
                .into_iter()
                .map(|option| (option.id, option.item, option.disabled))
                .collect::<Vec<_>>()
        };
        assert_eq!(
            offered(&insight(), &current),
            vec![
                ("also-share-qa-1".to_owned(), turn(), false),
                ("also-share-summary-1".to_owned(), summary(), false),
            ]
        );
        assert_eq!(
            also_share_options(&current, &insight())
                .into_iter()
                .map(|option| option.label)
                .collect::<Vec<_>>(),
            vec![
                Msg::SelectQaForSharing { n: 1 },
                Msg::SelectSummary { n: 1 }
            ]
        );
        assert_eq!(
            offered(&turn(), &current),
            vec![
                ("also-share-insight-1".to_owned(), insight(), false),
                ("also-share-summary-1".to_owned(), summary(), false),
            ]
        );
        // History is offered, disabled; a summary the member can no longer
        // read is not offered.
        let mut stale = session_read();
        stale.turns[0].answer.stale = vec![ideapot_wire::AiStaleReasonWire::EvidenceRevised];
        stale.summaries[0].stale = vec![ideapot_wire::AiStaleReasonWire::EvidenceRevised];
        assert_eq!(
            offered(&insight(), &stale),
            vec![
                ("also-share-qa-1".to_owned(), turn(), true),
                ("also-share-summary-1".to_owned(), summary(), true),
            ]
        );
        let mut unreadable = session_read();
        unreadable.summaries[0].available = false;
        assert_eq!(
            offered(&insight(), &unreadable),
            vec![("also-share-qa-1".to_owned(), turn(), false)]
        );
        // Choosing one: the preview's items follow it, and so does the read
        // (the request is made of the selection), so Share waits for it.
        let (mut dom, sharing, _) = mounted();
        dom.in_scope(ScopeId::ROOT, || {
            sharing.open_item(PreviewPlace::Panel, from_insight());
            sharing.also_share(turn(), true);
            assert_eq!(*sharing.selection.peek(), vec![insight(), turn()]);
            let mut read_for_insight = reviewed();
            read_for_insight.items = vec![insight()];
            assert!(!share_ready(
                false,
                true,
                &read_for_insight,
                &sharing.selection.peek(),
                &read_for_insight.recipients,
                false
            ));
            sharing.also_share(turn(), false);
            assert_eq!(*sharing.selection.peek(), vec![insight()]);
            // Positive control: read for what is chosen now, Share may send.
            assert!(share_ready(
                false,
                true,
                &read_for_insight,
                &sharing.selection.peek(),
                &read_for_insight.recipients,
                false
            ));
        });
        settle(&mut dom);
        // Drawn: the list under its legend, the opened item not in it, the
        // chosen one checked and history disabled.
        let mut props = ready(vec![id(20)], vec![id(20)], true);
        props.session = Some(stale);
        props.selection = vec![turn(), summary()];
        let html = render_ready(props.clone());
        assert!(
            html.contains("<legend class=\"input-control__label\">Also share</legend>"),
            "{html}"
        );
        assert!(html.contains("Select insight 1 for sharing"), "{html}");
        assert!(!html.contains("Select Q&#38;A 1 for sharing"), "{html}");
        let summary_box = tag(&html, "also-share-summary-1");
        assert!(summary_box.contains("disabled=true"), "{summary_box}");
        assert!(!summary_box.contains("checked=true"), "{summary_box}");
        let mut fresh = props;
        fresh.session = Some(session_read());
        let html = render_ready(fresh.clone());
        let summary_box = tag(&html, "also-share-summary-1");
        assert!(summary_box.contains("checked=true"), "{summary_box}");
        assert!(!summary_box.contains("disabled"), "{summary_box}");
        assert!(
            !tag(&html, "also-share-insight-1").contains("checked"),
            "{html}"
        );
        // A material's preview, at the head of the column, offers nothing.
        fresh.place = PreviewPlace::Column;
        let html = render_ready(fresh);
        assert!(!html.contains("Also share"), "{html}");
        assert!(!html.contains("also-share-"), "{html}");
        // Nothing left to share: Share waits and its line says why.
        let mut nothing = ready(vec![id(20)], vec![id(20)], true);
        nothing.selection = Vec::new();
        let html = render_ready(nothing);
        assert!(
            tag(&html, "share-confirm").contains("aria-disabled=\"true\""),
            "{html}"
        );
        assert!(
            html.contains("<p id=\"sharing-reason\" data-component=\"feedback-message\" role=\"status\" class=\"feedback-message feedback-message--info\"><span>Select at least one item to share.</span></p>"),
            "{html}"
        );
        // Positive control: with the item it was read for, Share is on.
        let html = render_ready(ready(vec![id(20)], vec![id(20)], true));
        assert!(!html.contains("Select at least one item"), "{html}");
        assert!(
            !tag(&html, "share-confirm").contains("aria-disabled"),
            "{html}"
        );
    }

    /// G8: an open preview reads again for every change of its topic, not
    /// only for the kinds that were once thought to bind a share.
    #[test]
    fn the_sharing_preview_reads_again_on_every_topic_change() {
        // Every kind, classified: a new kind does not compile until it is.
        fn of_the_topic(kind: &ChangeKind) -> bool {
            match kind {
                ChangeKind::Topic
                | ChangeKind::Material
                | ChangeKind::Claim
                | ChangeKind::Share
                | ChangeKind::AiSession
                | ChangeKind::ExpertRequest
                | ChangeKind::Understanding
                | ChangeKind::Agreement
                | ChangeKind::Execution
                | ChangeKind::ParticipationScope
                | ChangeKind::ClientRelay
                | ChangeKind::Artifact
                | ChangeKind::Concept
                | ChangeKind::Delivery => true,
                // These reset every read already.
                ChangeKind::Resync | ChangeKind::AccessRecheck | ChangeKind::Unknown => false,
            }
        }
        let every = [
            ChangeKind::Resync,
            ChangeKind::AccessRecheck,
            ChangeKind::Topic,
            ChangeKind::Material,
            ChangeKind::Claim,
            ChangeKind::Share,
            ChangeKind::AiSession,
            ChangeKind::ExpertRequest,
            ChangeKind::Understanding,
            ChangeKind::Agreement,
            ChangeKind::Execution,
            ChangeKind::ParticipationScope,
            ChangeKind::ClientRelay,
            ChangeKind::Artifact,
            ChangeKind::Concept,
            ChangeKind::Delivery,
            ChangeKind::Unknown,
        ];
        for kind in &every {
            assert_eq!(
                PREVIEW_WAKE_KINDS.contains(kind),
                of_the_topic(kind),
                "{kind:?}"
            );
        }
        assert_eq!(
            PREVIEW_WAKE_KINDS.len(),
            every.iter().filter(|kind| of_the_topic(kind)).count()
        );
        // Through the live state: another member's claim in this topic gives
        // the preview a minimum to read at; one in another topic does not.
        let (dom, _, _) = mounted();
        dom.in_scope(ScopeId::ROOT, || {
            let topic = id(1);
            let live = crate::live_updates::LiveState {
                notification: Signal::new(Some(ideapot_wire::ChangeNotificationWire {
                    schema_version: 1,
                    kind: ChangeKind::Claim,
                    topic_id: Some(topic),
                    cursor: "c9".into(),
                })),
                epoch: Signal::new(0),
                applied: Signal::new(None),
            };
            assert_eq!(
                live.minimum(Some(&topic.to_string()), PREVIEW_WAKE_KINDS),
                Some("c9".to_owned())
            );
            assert_eq!(
                live.minimum(Some(&id(2).to_string()), PREVIEW_WAKE_KINDS),
                None
            );
        });
    }

    fn reviewed() -> SharingPreviewRequestWire {
        SharingPreviewRequestWire {
            topic_id: id(1),
            items: vec![turn()],
            recipients: vec![id(2)],
        }
    }

    fn read_value(body: &str) -> SharingPreviewWire {
        SharingPreviewWire {
            content: Vec::new(),
            candidates: Vec::new(),
            recipients: Vec::new(),
            excluded: SharingExcludedWire::default(),
            blocks: Vec::new(),
            expected_versions: vec![SharingVersionWire {
                token: body.to_owned(),
            }],
        }
    }

    fn pressed_on() -> HeldPress {
        HeldPress {
            request: reviewed(),
            value: read_value("a"),
            epoch: 4,
        }
    }

    #[test]
    fn a_kept_press_is_used_only_for_the_identical_preview_choice_and_opening() {
        let (items, recipients) = (vec![turn()], vec![id(2)]);
        let decide = |loaded,
                      request: &SharingPreviewRequestWire,
                      value: &SharingPreviewWire,
                      items: &[ShareSelectionWire],
                      recipients: &[Uuid],
                      epoch,
                      usable| {
            held_outcome(
                &pressed_on(),
                &ReadNow {
                    loaded,
                    request,
                    value,
                    items,
                    recipients,
                    epoch,
                    usable,
                },
            )
        };
        let same = read_value("a");
        assert_eq!(
            decide(false, &reviewed(), &same, &items, &recipients, 4, true),
            HeldOutcome::Wait,
            "still reading"
        );
        assert_eq!(
            decide(true, &reviewed(), &same, &items, &recipients, 4, true),
            HeldOutcome::Share,
            "the same preview"
        );
        assert_eq!(
            decide(true, &reviewed(), &same, &items, &recipients, 5, true),
            HeldOutcome::Drop,
            "the preview was opened again"
        );
        assert_eq!(
            decide(false, &reviewed(), &same, &items, &recipients, 5, true),
            HeldOutcome::Drop,
            "opened again while reading"
        );
        assert_eq!(
            decide(
                true,
                &reviewed(),
                &read_value("b"),
                &items,
                &recipients,
                4,
                true
            ),
            HeldOutcome::Changed,
            "a different preview"
        );
        let mut other_candidates = read_value("a");
        other_candidates
            .candidates
            .push(ideapot_wire::SharingRecipientWire {
                principal_id: id(9),
                handle: "late".into(),
            });
        assert_eq!(
            decide(
                true,
                &reviewed(),
                &other_candidates,
                &items,
                &recipients,
                4,
                true
            ),
            HeldOutcome::Changed,
            "another candidate"
        );
        assert_eq!(
            decide(true, &reviewed(), &same, &[insight()], &recipients, 4, true),
            HeldOutcome::Drop,
            "another item chosen"
        );
        assert_eq!(
            decide(false, &reviewed(), &same, &items, &[id(3)], 4, true),
            HeldOutcome::Drop,
            "another recipient chosen while reading"
        );
        let mut elsewhere = reviewed();
        elsewhere.recipients = vec![id(3)];
        assert_eq!(
            decide(true, &elsewhere, &same, &items, &recipients, 4, true),
            HeldOutcome::Drop,
            "the read was for another request"
        );
        assert_eq!(
            decide(true, &reviewed(), &same, &items, &recipients, 4, false),
            HeldOutcome::Drop,
            "busy or the copy confirmation no longer holds"
        );
    }

    #[test]
    fn a_choice_changed_and_restored_is_not_the_choice_that_was_pressed_on() {
        // The lists are equal again, so the decision cannot tell: the edit
        // itself ends the press (`drop_press`); an edit that did not reach
        // it leaves a press only the same opening can use.
        let (items, recipients) = (vec![turn()], vec![id(2)]);
        let mut held = pressed_on();
        held.epoch = 7;
        let now = |epoch| ReadNow {
            loaded: true,
            request: &held.request,
            value: &held.value,
            items: &items,
            recipients: &recipients,
            epoch,
            usable: true,
        };
        assert_eq!(held_outcome(&held, &now(7)), HeldOutcome::Share);
        assert_eq!(held_outcome(&held, &now(8)), HeldOutcome::Drop);
    }

    #[test]
    fn a_press_is_decided_from_the_preview_drawn_and_the_read_as_it_stands() {
        let (items, recipients) = (vec![turn()], vec![id(2)]);
        let (request, drawn) = (reviewed(), read_value("a"));
        let running = LiveRead {
            ready: false,
            shown: Some((request.clone(), drawn.clone())),
        };
        let settled = |value: &SharingPreviewWire| LiveRead {
            ready: true,
            shown: Some((request.clone(), value.clone())),
        };
        let decide =
            |busy, live: &LiveRead, items: &[ShareSelectionWire], recipients: &[Uuid], copy| {
                press_outcome(busy, live, (&request, &drawn), items, recipients, copy)
            };
        assert_eq!(
            decide(false, &running, &items, &recipients, true),
            PressOutcome::Keep
        );
        assert_eq!(
            decide(false, &settled(&drawn), &items, &recipients, true),
            PressOutcome::Share
        );
        assert_eq!(
            decide(false, &settled(&read_value("b")), &items, &recipients, true),
            PressOutcome::Changed,
            "settled with another preview since it was drawn"
        );
        assert_eq!(
            decide(
                false,
                &LiveRead {
                    ready: true,
                    shown: None
                },
                &items,
                &recipients,
                true
            ),
            PressOutcome::Nothing,
            "failed read"
        );
        assert_eq!(
            decide(true, &running, &items, &recipients, true),
            PressOutcome::Nothing,
            "busy"
        );
        assert_eq!(
            decide(false, &running, &[insight()], &recipients, true),
            PressOutcome::Nothing,
            "another choice"
        );
        assert_eq!(
            decide(false, &running, &items, &[id(3)], true),
            PressOutcome::Nothing,
            "other recipients"
        );
        assert_eq!(
            decide(false, &running, &items, &recipients, false),
            PressOutcome::Nothing,
            "copy not confirmed"
        );
        assert_eq!(
            decide(false, &running, &[], &recipients, true),
            PressOutcome::Nothing,
            "nothing chosen"
        );
    }

    #[test]
    fn share_waits_for_a_matching_ready_preview() {
        let (items, recipients) = (vec![turn()], vec![id(2)]);
        // Positive control: every condition met.
        assert!(share_ready(
            false,
            true,
            &reviewed(),
            &items,
            &recipients,
            false
        ));
        // Each condition, alone, stops it.
        assert!(
            !share_ready(true, true, &reviewed(), &items, &recipients, false),
            "busy"
        );
        assert!(
            !share_ready(false, false, &reviewed(), &items, &recipients, false),
            "not read"
        );
        assert!(
            !share_ready(false, true, &reviewed(), &[insight()], &recipients, false),
            "another item is chosen now"
        );
        assert!(
            !share_ready(false, true, &reviewed(), &items, &[id(3)], false),
            "other recipients are chosen now"
        );
        assert!(
            !share_ready(false, true, &reviewed(), &items, &recipients, true),
            "blocked"
        );
        let mut nobody = reviewed();
        nobody.recipients.clear();
        assert!(
            !share_ready(false, true, &nobody, &items, &[], false),
            "no recipient"
        );
    }

    #[test]
    fn a_retained_share_is_reused_only_for_the_same_items_recipients_and_versions() {
        let versions = vec![SharingVersionWire { token: "v1".into() }];
        let first = share_request(None, id(1), &reviewed(), &versions);
        // The same items, recipients and versions: the same command.
        let again = share_request(Some(first.clone()), id(1), &reviewed(), &versions);
        assert_eq!(again.command_id, first.command_id);
        // Anything else is a new command.
        let mut other_items = reviewed();
        other_items.items = vec![insight()];
        let mut other_recipients = reviewed();
        other_recipients.recipients = vec![id(3)];
        for (request, versions) in [
            (other_items, versions.clone()),
            (other_recipients, versions.clone()),
            (reviewed(), vec![SharingVersionWire { token: "v2".into() }]),
        ] {
            let next = share_request(Some(first.clone()), id(1), &request, &versions);
            assert_ne!(next.command_id, first.command_id);
        }
    }

    #[test]
    fn failure_sentences_keep_their_wording() {
        use crate::i18n::Text;
        let en = Text::english();
        for (kind, tone, sentence, reread) in [
            (
                FailureKind::Stale,
                Tone::Error,
                "Evidence changed — regenerate before use. Ask the question again or generate a new summary using current inputs.",
                false,
            ),
            (
                FailureKind::Changed,
                Tone::Error,
                "This preview changed after another update in the topic. Review the updated preview and share again.",
                true,
            ),
            (
                FailureKind::Denied,
                Tone::Error,
                "Not shared: a recipient cannot access every input. Review the preview again.",
                true,
            ),
            (
                FailureKind::Unknown,
                Tone::Warning,
                "Sharing could not be confirmed. Your selections are retained; retry to confirm the same request.",
                false,
            ),
        ] {
            let (found_tone, message, found_reread) = failure_message(kind);
            assert_eq!(found_tone, tone, "{kind:?}");
            assert_eq!(en.get(message), sentence, "{kind:?}");
            assert_eq!(found_reread, reread, "{kind:?}");
        }
    }

    #[test]
    fn a_gone_item_closes_its_preview_with_a_sentence() {
        let (mut dom, sharing, session) = mounted();
        dom.in_scope(ScopeId::ROOT, || {
            sharing.open_item(PreviewPlace::Panel, from_turn());
        });
        settle(&mut dom);
        dom.in_scope(ScopeId::ROOT, || {
            assert!(sharing.preview.peek().is_some());
            assert!(sharing.outcome.peek().is_none());
        });
        // The answer becomes history: the item cannot be shared any more.
        dom.in_scope(ScopeId::ROOT, || {
            let mut session = session;
            let mut current = session.write();
            current.as_mut().unwrap().turns[0].answer.stale =
                vec![ideapot_wire::AiStaleReasonWire::EvidenceRevised];
        });
        settle(&mut dom);
        dom.in_scope(ScopeId::ROOT, || {
            assert!(sharing.preview.peek().is_none());
            assert_eq!(
                *sharing.outcome.peek(),
                Some((Tone::Info, Msg::ShareItemGone))
            );
        });
    }

    #[test]
    fn a_material_preview_outlives_the_session_and_what_became_history_leaves_the_selection() {
        let (mut dom, sharing, session) = mounted();
        // A panel preview of the insight that also shares the turn: the turn
        // becomes history, so it leaves what is shared; the insight stays and
        // so does its preview.
        dom.in_scope(ScopeId::ROOT, || {
            sharing.open_item(PreviewPlace::Panel, from_insight());
            sharing.also_share(turn(), true);
            let mut session = session;
            let mut current = session.write();
            current.as_mut().unwrap().turns[0].answer.stale =
                vec![ideapot_wire::AiStaleReasonWire::EvidenceRevised];
        });
        settle(&mut dom);
        dom.in_scope(ScopeId::ROOT, || {
            assert_eq!(*sharing.selection.peek(), vec![insight()]);
            assert!(matches!(
                &*sharing.preview.peek(),
                Some((PreviewPlace::Panel, origin)) if origin.item == insight()
            ));
            assert!(sharing.outcome.peek().is_none());
        });
        // A material's preview, and then the session changes again: a
        // material is not the session's to judge.
        dom.in_scope(ScopeId::ROOT, || {
            sharing.open_item(
                PreviewPlace::Column,
                origin(
                    material(9),
                    Msg::PreviewFromMaterial {
                        title: "Prep".into(),
                    },
                    "share-material-9",
                ),
            );
            let mut session = session;
            let mut current = session.write();
            current.as_mut().unwrap().summaries[0].stale =
                vec![ideapot_wire::AiStaleReasonWire::EvidenceRevised];
        });
        settle(&mut dom);
        dom.in_scope(ScopeId::ROOT, || {
            assert_eq!(*sharing.selection.peek(), vec![material(9)]);
            assert!(matches!(
                &*sharing.preview.peek(),
                Some((PreviewPlace::Column, origin)) if origin.item == material(9)
            ));
            assert!(sharing.outcome.peek().is_none());
        });
    }

    // ── What the ready preview draws ──

    #[derive(Clone, PartialEq)]
    struct ReadyProps {
        value: SharingPreviewWire,
        /// The recipients chosen now and those the preview was read for.
        chosen: Vec<Uuid>,
        reviewed: Vec<Uuid>,
        loaded: bool,
        /// Where it is drawn; it was opened for the turn, and read for it.
        place: PreviewPlace,
        /// What it shares now (the turn, and what was added).
        selection: Vec<ShareSelectionWire>,
        /// The member's session (what `Also share` offers).
        session: Option<AiSessionWire>,
        /// The sentence of a share that did not go through.
        failure: Option<(Tone, Msg)>,
    }

    fn candidate(n: u128, handle: &str) -> SharingRecipientWire {
        SharingRecipientWire {
            principal_id: id(n),
            handle: handle.into(),
        }
    }

    fn preview_value(blocks: Vec<SharingBlockWire>) -> SharingPreviewWire {
        SharingPreviewWire {
            content: vec![ideapot_wire::SharingContentWire {
                kind: crate::machine_text::SHARING_KIND_QA.into(),
                title: "Q&A 1".into(),
                author: "tracer_owner".into(),
                body: String::new(),
                question: Some("What matters?".into()),
                answer: None,
                inputs: Vec::new(),
                stale: Vec::new(),
                material_metadata: None,
            }],
            candidates: vec![
                candidate(20, "tracer_observer"),
                candidate(21, "tracer_other"),
            ],
            recipients: Vec::new(),
            excluded: ideapot_wire::SharingExcludedWire {
                turns: 1,
                insights: 0,
                summaries: 2,
            },
            blocks,
            expected_versions: vec![SharingVersionWire { token: "v1".into() }],
        }
    }

    #[component]
    fn Ready(props: ReadyProps) -> Element {
        use_context_provider(|| crate::live_updates::LiveState {
            notification: Signal::new(None),
            epoch: Signal::new(0),
            applied: Signal::new(None),
        });
        use_context_provider(|| TopicContext {
            facts: Signal::new(None),
            view: Signal::new(ContentView::Exploration),
            read_again: Signal::new(0),
            assistant: Signal::new(true),
        });
        let frame = crate::test_support::provide_frame(&fixtures::topic_data(vec![]));
        use_hook(|| {
            let mut selection = frame.sharing.selection;
            selection.set(props.selection.clone());
            let mut recipients = frame.sharing.recipients;
            recipients.set(props.chosen.clone());
            let mut session = frame.assistant.session;
            session.set(props.session.clone());
            let mut failure = frame.sharing.failure;
            failure.set(props.failure.clone());
        });
        let live_read = use_callback(|_: ()| LiveRead {
            ready: true,
            shown: None,
        });
        rsx! {
            PreviewReady {
                topic: id(1),
                place: props.place,
                opened: turn(),
                request: SharingPreviewRequestWire {
                    topic_id: id(1),
                    items: vec![turn()],
                    recipients: props.reviewed.clone(),
                },
                value: props.value.clone(),
                loaded: props.loaded,
                live_read,
                onfollow: move |_: String| {},
            }
        }
    }

    fn render_ready(props: ReadyProps) -> String {
        let mut vdom = VirtualDom::new_with_props(Ready, props);
        vdom.rebuild_in_place();
        dioxus_ssr::render(&vdom)
    }

    fn ready(chosen: Vec<Uuid>, reviewed: Vec<Uuid>, loaded: bool) -> ReadyProps {
        ReadyProps {
            value: preview_value(Vec::new()),
            chosen,
            reviewed,
            loaded,
            place: PreviewPlace::Panel,
            selection: vec![turn()],
            session: None,
            failure: None,
        }
    }

    fn tag<'a>(html: &'a str, id: &str) -> &'a str {
        let at = html
            .find(&format!("id=\"{id}\""))
            .unwrap_or_else(|| panic!("{id}\n{html}"));
        let start = html[..at].rfind('<').unwrap();
        let end = at + html[at..].find('>').unwrap();
        &html[start..end]
    }

    #[test]
    fn the_permission_panel_names_scope_and_permission_and_lists_unchosen_candidates() {
        let html = render_ready(ready(vec![], vec![], true));
        assert!(
            html.contains("<h3 id=\"sharing-permission-heading\" class=\"type-label\">Recipients, scope and permission</h3>"),
            "{html}"
        );
        assert!(
            html.contains("<dt>Scope</dt><dd>This topic</dd><dt>Permission</dt><dd>Read</dd>"),
            "{html}"
        );
        assert!(
            html.contains("If you stop sharing later, new reads use the current permissions. Content already read is not recalled."),
            "{html}"
        );
        // The candidates are the server's, none chosen for the member.
        for (index, handle) in [(1, "tracer_observer"), (2, "tracer_other")] {
            let checkbox = tag(&html, &format!("sharing-recipient-{index}"));
            assert!(!checkbox.contains("checked"), "{handle}: {checkbox}");
            assert!(html.contains(handle), "{html}");
        }
        // Nobody chosen: the reason says so and Share is held back, described
        // by that reason (no second sentence).
        assert!(html.contains("Choose at least one recipient."), "{html}");
        let share = tag(&html, "share-confirm");
        assert!(share.contains("aria-disabled=\"true\""), "{share}");
        assert!(
            share.contains("aria-describedby=\"sharing-reason\""),
            "{share}"
        );
        assert!(!html.contains("share-confirm-reason"), "{html}");
        // What the preview leaves out, by kind and count.
        assert!(
            html.contains("Not shared: 1 private Q&#38;A turn and 2 summaries you did not select."),
            "{html}"
        );
        assert!(html.contains(">Back to edit</button>"), "{html}");
        assert!(html.contains(">Cancel</button>"), "{html}");
        // A recipient chosen for what was read: all can access, Share is on.
        let html = render_ready(ready(vec![id(20)], vec![id(20)], true));
        assert!(
            html.contains("All recipients can access every input of the selected content."),
            "{html}"
        );
        assert!(
            !tag(&html, "share-confirm").contains("aria-disabled"),
            "{html}"
        );
        assert!(
            tag(&html, "sharing-recipient-1").contains("checked=true"),
            "{html}"
        );
        // Positive controls of the held-back states: still being read, and a
        // recipient chosen that the preview was not read for.
        let reading = render_ready(ready(vec![id(20)], vec![id(20)], false));
        assert!(
            tag(&reading, "share-confirm").contains("aria-disabled=\"true\""),
            "{reading}"
        );
        let changed = render_ready(ready(vec![id(20), id(21)], vec![id(20)], true));
        assert!(
            tag(&changed, "share-confirm").contains("aria-disabled=\"true\""),
            "{changed}"
        );
    }

    #[test]
    fn a_blocked_preview_says_why_and_offers_to_remove_the_recipient() {
        let mut props = ready(vec![id(20)], vec![id(20)], true);
        props.value = preview_value(vec![SharingBlockWire {
            recipient_id: id(20),
            recipient_handle: "tracer_observer".into(),
            input_title: "Private notes".into(),
            item_title: "AI summary 1".into(),
        }]);
        let html = render_ready(props);
        assert!(
            html.contains("Sharing blocked — a recipient cannot access an input"),
            "{html}"
        );
        assert!(
            html.contains("tracer_observer cannot access “Private notes”, an input of AI summary 1. Widening a derived item requires a share from every input owner."),
            "{html}"
        );
        assert!(
            html.contains(">Remove tracer_observer from recipients</button>"),
            "{html}"
        );
        let share = tag(&html, "share-confirm");
        assert!(share.contains("aria-disabled=\"true\""), "{share}");
        assert!(
            share.contains("aria-describedby=\"sharing-reason\""),
            "{share}"
        );
        assert!(!html.contains("All recipients can access"), "{html}");
        // Even with everything else matching, a block holds Share back.
        assert!(!html.contains("Choose at least one recipient."), "{html}");
    }

    #[test]
    fn the_preview_never_carries_a_record_identifier() {
        let mut props = ready(
            vec![id(0x1234_5678_9abc_def0_1234_5678_9abc_def0)],
            vec![],
            true,
        );
        props.value.candidates = vec![candidate(
            0x1234_5678_9abc_def0_1234_5678_9abc_def0,
            "tracer_observer",
        )];
        let html = render_ready(props);
        assert!(!has_uuid(&html), "{html}");
        // Positive control: the check finds one when one is drawn.
        assert!(has_uuid(&format!(
            "<input id=\"{}\">",
            id(0x1234_5678_9abc_def0_1234_5678_9abc_def0)
        )));
    }

    /// G8b: once read, a preview read again for a change of the topic holds
    /// `Share` back and says why in the line that describes it; a failure
    /// that the preview changed says so too, in its own line.
    #[test]
    fn a_preview_read_again_blocks_share_with_its_reason() {
        let reviewed = reviewed();
        let (items, recipients) = (vec![turn()], vec![id(2)]);
        assert!(preview_updating(false, &reviewed, &items, &recipients));
        assert!(!share_ready(
            false,
            false,
            &reviewed,
            &items,
            &recipients,
            false
        ));
        // Read: not updating. Read for another choice: not this either (the
        // member changed it; the line keeps saying what holds for it).
        assert!(!preview_updating(true, &reviewed, &items, &recipients));
        assert!(!preview_updating(
            false,
            &reviewed,
            &[insight()],
            &recipients
        ));
        assert!(!preview_updating(false, &reviewed, &items, &[id(3)]));
        let mut props = ready(vec![id(20)], vec![id(20)], false);
        props.failure = Some((Tone::Error, Msg::ShareFailChanged));
        let html = render_ready(props);
        let share = tag(&html, "share-confirm");
        assert!(share.contains("aria-disabled=\"true\""), "{share}");
        assert!(
            share.contains("aria-describedby=\"sharing-reason\""),
            "{share}"
        );
        assert!(
            html.contains("<p id=\"sharing-reason\" data-component=\"feedback-message\" role=\"status\" class=\"feedback-message feedback-message--info\"><span>The topic changed; this preview is being updated before you can share.</span></p>"),
            "{html}"
        );
        assert!(
            !html.contains("All recipients can access every input"),
            "{html}"
        );
        assert!(
            html.contains("This preview changed after another update in the topic. Review the updated preview and share again."),
            "{html}"
        );
        // Positive control: the same preview read says what holds and Share
        // may send.
        let html = render_ready(ready(vec![id(20)], vec![id(20)], true));
        assert!(!html.contains("The topic changed;"), "{html}");
        assert!(
            html.contains("All recipients can access every input of the selected content."),
            "{html}"
        );
        assert!(
            !tag(&html, "share-confirm").contains("aria-disabled"),
            "{html}"
        );
    }

    // ── The panel's sharing group ──

    #[derive(Clone, PartialEq)]
    struct GroupProps {
        session: Option<AiSessionWire>,
        selected: Vec<ShareSelectionWire>,
    }

    #[component]
    fn Group(props: GroupProps) -> Element {
        use_context_provider(|| crate::live_updates::LiveState {
            notification: Signal::new(None),
            epoch: Signal::new(0),
            applied: Signal::new(None),
        });
        let frame = crate::test_support::provide_frame(&fixtures::topic_data(vec![]));
        use_hook(|| {
            let mut session = frame.assistant.session;
            session.set(props.session.clone());
            let mut selection = frame.sharing.selection;
            selection.set(props.selected.clone());
        });
        rsx! { SharingSection { topic_id: id(7).to_string() } }
    }

    fn render_group(session: Option<AiSessionWire>, selected: Vec<ShareSelectionWire>) -> String {
        let mut vdom = VirtualDom::new_with_props(Group, GroupProps { session, selected });
        vdom.rebuild_in_place();
        dioxus_ssr::render(&vdom)
    }

    #[test]
    fn the_sharing_group_holds_the_members_shares_and_no_review() {
        // With a session and an open preview's items, as without either:
        // the group is the member's own shares; sharing starts from an item.
        for (session, selected) in [
            (Some(session_read()), vec![]),
            (Some(session_read()), vec![insight()]),
            (None, vec![]),
        ] {
            let html = render_group(session, selected);
            assert!(!html.contains("review-sharing"), "{html}");
            assert!(!html.contains("Review sharing"), "{html}");
            assert!(
                !html.contains("Select at least one item to share."),
                "{html}"
            );
            assert!(html.contains("aria-label=\"Your shares\""), "{html}");
            assert!(html.contains(">Your shares</h4>"), "{html}");
            assert!(html.contains(">Sharing</h3>"), "{html}");
        }
    }

    // ── What was shared, as the person it was shared with reads it ──

    #[component]
    fn SharedHarness(content: ideapot_wire::SharingContentWire) -> Element {
        rsx! { SharedContent { content, onfollow: move |_: String| {} } }
    }

    fn render(channel: &str, body: &str, offline: Option<OfflineMaterialWire>) -> String {
        let content = ideapot_wire::SharingContentWire {
            kind: "Material".into(),
            title: "Prep meeting".into(),
            author: "junho".into(),
            body: body.into(),
            question: None,
            answer: None,
            inputs: Vec::new(),
            stale: Vec::new(),
            material_metadata: Some(SharingMaterialMetadataWire {
                original_location: "Unknown".into(),
                source_revision: "Unknown".into(),
                authored_at_micros: None,
                channel: channel.into(),
                extraction: (channel == "Image").then(|| "Extraction unconfirmed".into()),
                extraction_reason: (channel == "Image")
                    .then(|| "Interpretation entered by a contributor; not verified".into()),
                unconfirmed: channel != "Markdown",
                offline,
                online_boundary: None,
                conversation_scope: None,
            }),
        };
        let mut vdom = VirtualDom::new_with_props(SharedHarness, SharedHarnessProps { content });
        vdom.rebuild_in_place();
        dioxus_ssr::render(&vdom)
    }

    #[test]
    fn shared_material_shows_its_s05_status_and_blocks_without_markers() {
        let missing = render(
            "Offline record",
            "[missing record]\nNobody took notes",
            Some(OfflineMaterialWire {
                kind: "Missing record".into(),
                participation_context: "junho (owner)".into(),
                status: Some("Missing record — not evidence".into()),
            }),
        );
        for text in [
            "Kind: Missing record",
            "Missing record — not evidence",
            "Participation context: junho (owner)",
            "Reason no record exists",
            "Nobody took notes",
        ] {
            assert!(missing.contains(text), "{text}: {missing}");
        }
        assert!(!missing.contains("[missing record]"), "{missing}");
        let explanation = render(
            "Offline record",
            "[interpretation]\nRead as a pause",
            Some(OfflineMaterialWire {
                kind: "Recorder explanation".into(),
                participation_context: "junho (owner)".into(),
                status: Some("Recorder explanation — not verified".into()),
            }),
        );
        assert!(explanation.contains("Recorder explanation — not verified"));
        assert!(explanation.contains("Recorder interpretation"));
        assert!(!explanation.contains("[interpretation]"), "{explanation}");
        let image = render("Image", "[region: top-right sign]\n\nExit B", None);
        assert!(image.contains("Extraction unconfirmed"));
        assert!(image.contains("Position: top-right sign"));
        assert!(!image.contains("[region:"), "{image}");
        // Plain text stays as it was shared.
        let markdown = render("Markdown", "[quote] is plain here", None);
        assert!(markdown.contains("[quote] is plain here"));
    }

    #[test]
    fn shared_content_says_what_kind_it_is_and_whose() {
        let render_kind = |kind: &str| {
            let content = ideapot_wire::SharingContentWire {
                kind: kind.into(),
                title: "T".into(),
                author: "junho".into(),
                body: "b".into(),
                question: None,
                answer: None,
                inputs: Vec::new(),
                stale: Vec::new(),
                material_metadata: None,
            };
            let mut vdom =
                VirtualDom::new_with_props(SharedHarness, SharedHarnessProps { content });
            vdom.rebuild_in_place();
            dioxus_ssr::render(&vdom)
        };
        assert!(render_kind("Q&A").contains("Q&#38;A · original · by junho"));
        assert!(render_kind("AI summary").contains("AI summary · derived · by junho"));
        assert!(render_kind("Insight").contains("Insight · by junho"));
    }

    // ── Sharing online material: the source boundary and the copy confirmation ──

    fn online_content(boundary: SourceBoundaryWire) -> SharingContentWire {
        SharingContentWire {
            kind: "Material".into(),
            title: "Design doc".into(),
            author: "owner".into(),
            body: "Stored copy".into(),
            question: None,
            answer: None,
            inputs: Vec::new(),
            stale: Vec::new(),
            material_metadata: Some(SharingMaterialMetadataWire {
                original_location: "http://docs.example/design.md".into(),
                source_revision: "v1".into(),
                authored_at_micros: None,
                channel: "Online material".into(),
                extraction: None,
                extraction_reason: None,
                unconfirmed: false,
                offline: None,
                online_boundary: Some(boundary),
                conversation_scope: None,
            }),
        }
    }

    fn ready_online(boundary: SourceBoundaryWire) -> String {
        let mut props = ready(vec![id(20)], vec![id(20)], true);
        props.value.content = vec![online_content(boundary)];
        render_ready(props)
    }

    #[test]
    fn an_online_material_preview_states_its_boundary_and_waits_for_the_copy_confirmation() {
        let html = ready_online(SourceBoundaryWire::ConnectionInternal);
        assert!(
            html.contains("data-component=\"source-boundary\""),
            "{html}"
        );
        assert!(html.contains(">Source boundary</h3>"), "{html}");
        assert!(
            html.contains(
                "“Design doc” comes from this source boundary: Connection-internal document."
            ),
            "{html}"
        );
        // The two statements: no access to the original, no AI or handoff.
        assert!(
            html.contains("Sharing it does not give them access to the original"),
            "{html}"
        );
        assert!(
            html.contains("never allows sending this material, or anything that cites it, to an AI provider or handing it off outside the topic."),
            "{html}"
        );
        // A source that is not public carries the warning.
        assert!(html.contains("id=\"sharing-boundary-warning\""), "{html}");
        // The confirmation is a checkbox named by its sentence, unchecked, and
        // `Share` waits for it, saying why.
        let ack = tag(&html, "sharing-boundary-ack");
        assert!(ack.contains("type=\"checkbox\""), "{ack}");
        assert!(!ack.contains("checked"), "{ack}");
        assert!(
            html.contains("I am giving the members I choose a copy of this material. They do not get access to its source."),
            "{html}"
        );
        let share = tag(&html, "share-confirm");
        assert!(share.contains("aria-disabled=\"true\""), "{share}");
        assert!(
            html.contains(
                "Confirm that you are giving a copy of this material before you share it."
            ),
            "{html}"
        );
        assert!(
            !html.contains("All recipients can access every input"),
            "{html}"
        );
    }

    #[test]
    fn a_public_source_has_no_warning_and_a_file_preview_has_no_boundary_or_confirmation() {
        let public = ready_online(SourceBoundaryWire::PublicWeb);
        assert!(
            public.contains("comes from this source boundary: Public web."),
            "{public}"
        );
        assert!(!public.contains("sharing-boundary-warning"), "{public}");
        assert!(public.contains("id=\"sharing-boundary-ack\""), "{public}");
        // Positive control: the same ready preview of a file or an answer
        // needs no confirmation and may send.
        let file = render_ready(ready(vec![id(20)], vec![id(20)], true));
        for absent in ["source-boundary", "sharing-boundary-ack", "Source boundary"] {
            assert!(!file.contains(absent), "{absent}: {file}");
        }
        assert!(
            !tag(&file, "share-confirm").contains("aria-disabled"),
            "{file}"
        );
    }

    #[test]
    fn the_copy_confirmation_ends_with_any_change_of_what_it_was_given_for() {
        let key = |items: Vec<ShareSelectionWire>, recipients: Vec<Uuid>, token: &str| {
            (
                items,
                recipients,
                vec![SharingVersionWire {
                    token: token.into(),
                }],
            )
        };
        let given = key(vec![material(9)], vec![id(20)], "v1");
        assert!(acknowledgement_holds(Some(&given), &given.clone()));
        assert!(!acknowledgement_holds(None, &given));
        for changed in [
            key(vec![material(9), insight()], vec![id(20)], "v1"),
            key(vec![material(9)], vec![id(20), id(21)], "v1"),
            key(vec![material(9)], vec![], "v1"),
            key(vec![material(9)], vec![id(20)], "v2"),
        ] {
            assert!(!acknowledgement_holds(Some(&given), &changed));
        }
        // Only a material's closed boundary counts, from the preview as read.
        let content = vec![
            online_content(SourceBoundaryWire::PublicWeb),
            preview_value(Vec::new()).content.remove(0),
        ];
        assert_eq!(
            online_boundaries(&content),
            [("Design doc".to_owned(), SourceBoundaryWire::PublicWeb)]
        );
    }

    type AckSlot = Rc<RefCell<Option<(SharingState, Signal<SharingPreviewWire>)>>>;

    /// A ready preview of one online material whose choice and read the test
    /// changes after it is mounted.
    #[component]
    fn AckHarness() -> Element {
        use_context_provider(|| crate::live_updates::LiveState {
            notification: Signal::new(None),
            epoch: Signal::new(0),
            applied: Signal::new(None),
        });
        use_context_provider(|| TopicContext {
            facts: Signal::new(None),
            view: Signal::new(ContentView::Exploration),
            read_again: Signal::new(0),
            assistant: Signal::new(true),
        });
        let slot = use_context::<AckSlot>();
        let frame = crate::test_support::provide_frame(&fixtures::topic_data(vec![]));
        let value = use_signal(|| {
            let mut value = preview_value(Vec::new());
            value.content = vec![online_content(SourceBoundaryWire::PublicWeb)];
            value
        });
        use_hook(|| {
            let mut selection = frame.sharing.selection;
            selection.set(vec![material(9)]);
            let mut recipients = frame.sharing.recipients;
            recipients.set(vec![id(20)]);
            *slot.borrow_mut() = Some((frame.sharing, value));
        });
        let live_read = use_callback(|_: ()| LiveRead {
            ready: true,
            shown: None,
        });
        rsx! {
            PreviewReady {
                topic: id(1),
                place: PreviewPlace::Column,
                opened: material(9),
                request: SharingPreviewRequestWire {
                    topic_id: id(1),
                    items: vec![material(9)],
                    recipients: vec![id(20)],
                },
                value: value(),
                loaded: true,
                live_read,
                onfollow: move |_: String| {},
            }
        }
    }

    #[test]
    fn a_copy_confirmation_does_not_return_with_a_choice_or_a_read_that_came_back() {
        use dioxus::html::{PlatformEventData, SerializedFormData, SerializedHtmlEventConverter};
        dioxus::html::set_event_converter(Box::new(SerializedHtmlEventConverter));
        let slot = AckSlot::default();
        let mut dom = VirtualDom::new(AckHarness);
        dom.provide_root_context(slot.clone());
        let mutations = dom.rebuild_to_vec();
        let element = mutations
            .edits
            .iter()
            .find_map(|edit| match edit {
                dioxus::dioxus_core::Mutation::SetAttribute {
                    name: "id",
                    value: dioxus::dioxus_core::AttributeValue::Text(value),
                    id: element,
                    ..
                } if value == "sharing-boundary-ack" => Some(*element),
                _ => None,
            })
            .expect("the confirmation is drawn");
        settle(&mut dom);
        let (sharing, value) = slot.borrow().expect("the harness drew");
        let confirmed = |dom: &VirtualDom| {
            let html = dioxus_ssr::render(dom);
            let confirmation = tag(&html, "sharing-boundary-ack").contains("checked");
            let share_waits = tag(&html, "share-confirm").contains("aria-disabled=\"true\"");
            // `Share` waits exactly while the copy is not confirmed.
            assert_eq!(confirmation, !share_waits, "{html}");
            confirmation
        };
        let tick = |dom: &mut VirtualDom| {
            let data = PlatformEventData::new(Box::new(SerializedFormData::new(
                "true".into(),
                Vec::new(),
            )));
            dom.runtime().handle_event(
                "change",
                Event::new(Rc::new(data), true).into_any(),
                element,
            );
            settle(dom);
        };
        assert!(!confirmed(&dom));
        tick(&mut dom);
        assert!(confirmed(&dom));

        // Another item chosen, and the first chosen alone again once the read
        // for it has settled: asked again.
        dom.in_scope(ScopeId::ROOT, || {
            let mut selection = sharing.selection;
            selection.set(vec![material(9), insight()]);
        });
        settle(&mut dom);
        assert!(!confirmed(&dom));
        dom.in_scope(ScopeId::ROOT, || {
            let mut selection = sharing.selection;
            selection.set(vec![material(9)]);
        });
        settle(&mut dom);
        assert!(!confirmed(&dom));

        // The same for another recipient set that came back.
        tick(&mut dom);
        assert!(confirmed(&dom));
        for recipients in [vec![id(20), id(21)], vec![id(20)]] {
            dom.in_scope(ScopeId::ROOT, || {
                let mut chosen = sharing.recipients;
                chosen.set(recipients);
            });
            settle(&mut dom);
        }
        assert!(!confirmed(&dom));

        // A read that answers again with the same token but other text.
        tick(&mut dom);
        assert!(confirmed(&dom));
        dom.in_scope(ScopeId::ROOT, || {
            let mut read = value;
            let mut again = read.peek().clone();
            again.content[0].body = "Stored copy, read again".into();
            read.set(again);
        });
        settle(&mut dom);
        assert!(!confirmed(&dom));
    }

    #[test]
    fn a_recipient_reads_the_boundary_and_the_stored_copy_note_in_both_languages() {
        use crate::i18n::Text;
        use ideapot_wire::UiLocale;
        let content = online_content(SourceBoundaryWire::ConnectionInternal);
        let mut vdom = VirtualDom::new_with_props(SharedHarness, SharedHarnessProps { content });
        vdom.rebuild_in_place();
        let html = dioxus_ssr::render(&vdom);
        assert!(
            html.contains("<dt>Source boundary</dt><dd>Connection-internal document</dd>"),
            "{html}"
        );
        assert!(
            html.contains("This is a stored copy of online material. It does not give you access to the original"),
            "{html}"
        );
        // Nothing of the connector beyond the closed label and what any
        // shared material shows.
        assert!(!html.contains("fake-docs"), "{html}");
        // The same closed value picks the Korean label, not a translated string.
        let ko = Text::new(UiLocale::Ko);
        assert_eq!(boundary_label(ko, SourceBoundaryWire::PublicWeb), "공개 웹");
        assert_eq!(
            boundary_label(ko, SourceBoundaryWire::ConnectionInternal),
            "연결 내부 문서"
        );
        assert_eq!(ko.get(Msg::SharingBoundaryHeading), "출처 경계");
    }

    fn conversation_content(boundary: SourceBoundaryWire) -> SharingContentWire {
        let mut content = online_content(boundary);
        content
            .material_metadata
            .as_mut()
            .expect("metadata")
            .conversation_scope = Some("Thread started 2025-11-10 09:12 UTC".into());
        content
    }

    #[test]
    fn a_conversation_names_its_channel_scope_and_non_agreement_for_the_sender_and_the_recipient() {
        use ideapot_wire::connector::{CONVERSATION_AGREEMENT_NOTE, CONVERSATION_AGREEMENT_NOTICE};
        for boundary in [
            SourceBoundaryWire::PublicChannel,
            SourceBoundaryWire::PrivateChannel,
        ] {
            let label = boundary_label(Text::new(ideapot_wire::UiLocale::En), boundary);
            let mut props = ready(vec![id(20)], vec![id(20)], true);
            props.value.content = vec![conversation_content(boundary)];
            let sender = render_ready(props);
            let content = conversation_content(boundary);
            let mut vdom =
                VirtualDom::new_with_props(SharedHarness, SharedHarnessProps { content });
            vdom.rebuild_in_place();
            let recipient = dioxus_ssr::render(&vdom);
            for html in [&sender, &recipient] {
                for line in [
                    label.as_str(),
                    "Conversation scope: Thread started 2025-11-10 09:12 UTC",
                    CONVERSATION_AGREEMENT_NOTICE,
                    CONVERSATION_AGREEMENT_NOTE,
                ] {
                    assert!(html.contains(line), "{line}: {html}");
                }
            }
            // Both channel boundaries carry the private-source warning.
            assert!(
                sender.contains("id=\"sharing-boundary-warning\""),
                "{sender}"
            );
        }
        let web = ready_online(SourceBoundaryWire::PublicWeb);
        assert!(!web.contains(CONVERSATION_AGREEMENT_NOTICE), "{web}");
    }

    #[test]
    fn the_channel_boundaries_are_labelled_from_their_closed_values_in_both_languages() {
        use ideapot_wire::UiLocale;
        let en = Text::new(UiLocale::En);
        let ko = Text::new(UiLocale::Ko);
        assert_eq!(
            boundary_label(en, SourceBoundaryWire::PublicChannel),
            "Public channel"
        );
        assert_eq!(
            boundary_label(en, SourceBoundaryWire::PrivateChannel),
            "Private channel"
        );
        assert_eq!(
            boundary_label(ko, SourceBoundaryWire::PublicChannel),
            "공개 채널"
        );
        assert_eq!(
            boundary_label(ko, SourceBoundaryWire::PrivateChannel),
            "비공개 채널"
        );
    }
}
