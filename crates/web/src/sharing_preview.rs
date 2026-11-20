// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! S-04 sharing: what the member chose to share, the preview that shows what
//! would be shared with whom before anything is, the member's own shares and
//! what others shared with them. A preview opens only from an explicit
//! action (a share button of one item, or the review of the selection) and
//! the server delivers only after the explicit `Share` of a matching,
//! unblocked preview. Cancelling closes the preview and nothing else.
//!
//! The state is the topic frame's ([`SharingState`]): the frame sends the
//! share and the stop-sharing requests, so a request outlives the preview that
//! made it and an unknown outcome keeps the same request to confirm.

use dioxus::prelude::*;
use ideapot_kernel::Uuid;
use ideapot_wire::{
    AiSessionWire, ChangeKind, OwnShareWire, ShareItemsWire, ShareSelectionWire,
    SharingContentWire, SharingExcludedWire, SharingPreviewRequestWire, SharingVersionWire,
    StopSharingWire,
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

/// What a preview shows: the member's live selection, or one item.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum PreviewSource {
    Selection,
    Item(ShareSelectionWire),
}

/// Where a preview was opened from: the control the focus returns to and the
/// line that says it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ShareOrigin {
    /// The id of the control that opened the preview.
    pub(crate) focus_return: String,
    pub(crate) from: Msg,
}

/// The topic frame's state of sharing: the selection, the open preview and
/// its recipients, the requests the frame keeps for an unknown outcome and
/// the sentences of the last results. A preview, a selection or a request
/// outlives a move between screens and the panel's closing; a coded refusal
/// of the topic clears all of it.
#[derive(Clone, Copy, PartialEq)]
pub(crate) struct SharingState {
    pub(crate) selection: Signal<Vec<ShareSelectionWire>>,
    pub(crate) preview: Signal<Option<(PreviewSource, ShareOrigin)>>,
    pub(crate) recipients: Signal<Vec<Uuid>>,
    /// The share request kept until the server confirms it.
    pub(crate) retry: Signal<Option<ShareItemsWire>>,
    /// The sentence at the head of the main column: shared, or the item was
    /// no longer there.
    pub(crate) outcome: Signal<Option<(Tone, Msg)>>,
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
    preview: Signal<Option<(PreviewSource, ShareOrigin)>>,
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
    let failure = use_signal(|| None);
    let stopping = use_signal(|| None);
    let stop_retry = use_signal(|| None::<StopSharingWire>);
    let stop_outcome = use_signal(|| None);
    let busy = use_signal(|| false);
    let refresh = use_signal(|| 0_u64);
    let generation = use_signal(|| 0_u64);
    let epoch = use_signal(|| 0_u64);
    let send_share = use_callback(move |request: ShareItemsWire| {
        let started = *generation.peek();
        // The preview this share was sent from: the answer belongs to it alone.
        let sent_from = *epoch.peek();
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
                    failure,
                    recipients,
                    preview,
                    epoch,
                    refresh,
                    revision,
                    busy,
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
        let mut stop_retry = stop_retry;
        stop_retry.set(Some(request.clone()));
        let mut busy = busy;
        busy.set(true);
        let mut stop_outcome = stop_outcome;
        stop_outcome.set(None);
        spawn(async move {
            let result = crate::sharing::stop_selected_share(request).await;
            if *generation.peek() != started {
                return;
            }
            match result {
                Ok(_) => {
                    stop_retry.set(None);
                    let mut stopping = stopping;
                    stopping.set(None);
                    stop_outcome.set(Some((Tone::Success, Msg::SharingStopped)));
                    let mut revision = revision;
                    revision += 1;
                }
                Err(error) => {
                    let (tone, message, _) = failure_message(crate::sharing::failure_kind(&error));
                    stop_outcome.set(Some((tone, message)));
                }
            }
            busy.set(false);
        });
    });
    let state = SharingState {
        selection,
        preview,
        recipients,
        retry,
        outcome,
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
            state.preview.read().is_some() || !state.selection.read().is_empty(),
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
            Some((PreviewSource::Item(item), _)) => !still_shareable(&current, item),
            _ => false,
        };
        if gone {
            state.gone();
        }
    });
    state
}

/// What the simple view would hide of the sharing state: a share or a stop
/// that is on its way or has no known result is one unconfirmed request;
/// otherwise an open preview or a chosen selection is one unsent input.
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
    failure: Signal<Option<(Tone, Msg)>>,
    recipients: Signal<Vec<Uuid>>,
    preview: Signal<Option<(PreviewSource, ShareOrigin)>>,
    epoch: Signal<u64>,
    refresh: Signal<u64>,
    revision: Signal<u64>,
    busy: Signal<bool>,
}

/// What a share's answer does. `sent_from` is the preview's epoch when the
/// share was sent: when that preview was cancelled or replaced meanwhile the
/// answer is told at the head of the column and touches nothing of the
/// preview now open (its recipients, its failure line, its reading).
fn settle_share(
    cells: ShareCells,
    sent_from: u64,
    result: Result<(), FailureKind>,
    focus: impl FnOnce(&[&str]),
) {
    let ShareCells {
        mut retry,
        mut outcome,
        mut failure,
        mut recipients,
        preview,
        epoch,
        mut refresh,
        mut revision,
        mut busy,
    } = cells;
    let current = *epoch.peek() == sent_from;
    match result {
        Ok(()) => {
            retry.set(None);
            outcome.set(Some((Tone::Success, Msg::Shared)));
            if current {
                recipients.set(Vec::new());
                close_preview(preview, failure, epoch, focus);
            }
            revision += 1;
        }
        Err(kind) => {
            let (tone, message, reread) = failure_message(kind);
            if current {
                failure.set(Some((tone, message)));
            } else {
                outcome.set(Some((tone, message)));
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

impl SharingState {
    /// Opens the preview of the whole selection.
    pub(crate) fn open_selection(self) {
        if self.selection.peek().is_empty() {
            return;
        }
        self.opened(
            PreviewSource::Selection,
            ShareOrigin {
                focus_return: "review-sharing".to_owned(),
                from: Msg::PreviewFromSelection,
            },
        );
    }

    /// Opens the preview of one item. The member's selection stays as it is.
    pub(crate) fn open_item(self, item: ShareSelectionWire, origin: ShareOrigin) {
        self.opened(PreviewSource::Item(item), origin);
    }

    fn opened(self, source: PreviewSource, origin: ShareOrigin) {
        let mut epoch = self.epoch;
        epoch += 1;
        let mut outcome = self.outcome;
        outcome.set(None);
        let mut failure = self.failure;
        failure.set(None);
        let mut preview = self.preview;
        preview.set(Some((source, origin)));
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
    /// closes and says so at the head of the column.
    pub(crate) fn gone(self) {
        self.close();
        let mut outcome = self.outcome;
        outcome.set(Some((Tone::Info, Msg::ShareItemGone)));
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

/// The items a preview is of: the live selection, or the one item.
fn items_of(source: &PreviewSource, selection: &[ShareSelectionWire]) -> Vec<ShareSelectionWire> {
    match source {
        PreviewSource::Selection => selection.to_vec(),
        PreviewSource::Item(item) => vec![item.clone()],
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
    t.get(Msg::OwnShareLine {
        kind: kind_label(t, &share.content.kind),
        excerpt: excerpt(&share.content),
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

/// The preview, at the head of the area's column while one is open. Keyed by
/// what it shows and where it was opened from, so opening another remounts it:
/// the read starts again and the focus goes to its heading.
#[component]
pub(crate) fn SharingPreview(topic_id: String) -> Element {
    let frame = use_context::<TopicFrameState>();
    let topic = Uuid::parse_str(&topic_id).ok();
    let (Some(topic), Some((source, origin))) = (topic, (frame.sharing.preview)()) else {
        return rsx! {};
    };
    let key = format!("{:?}", (&source, &origin.focus_return));
    rsx! {
        for key in [key] {
            PreviewBody { key: "{key}", topic, source: source.clone(), origin: origin.clone() }
        }
    }
}

/// The preview body; the simple view hides all of it (`WriteRegion`: mounted,
/// so the chosen recipients and the read stay).
#[component]
fn PreviewBody(topic: Uuid, source: PreviewSource, origin: ShareOrigin) -> Element {
    let t = use_text();
    let frame = use_context::<TopicFrameState>();
    let sharing = frame.sharing;
    let mut live = use_context::<crate::live_updates::LiveState>();
    let mut cursor = use_signal(String::new);
    let minimum = crate::live_updates::use_minimum(
        Some(topic.to_string()),
        &[
            ChangeKind::Topic,
            ChangeKind::Material,
            ChangeKind::Share,
            ChangeKind::AiSession,
        ],
    );
    let reading = source.clone();
    let preview = use_resource(move || {
        let _again = (sharing.refresh)();
        let minimum = minimum();
        let request = SharingPreviewRequestWire {
            topic_id: topic,
            items: items_of(&reading, &sharing.selection.read()),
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
    let is_ready = use_callback(move |_: ()| *preview.state().peek() == UseResourceState::Ready);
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
                p { class: "sharing-preview__from", {t.get(origin.from.clone()).into_owned()} }
                match &*preview.read() {
                    Some((request, Ok(value))) => rsx! {
                        PreviewReady {
                            topic,
                            source: source.clone(),
                            request: request.clone(),
                            value: value.clone(),
                            loaded,
                            is_ready,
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

/// What the preview holds once it is read: the content, what is left out, the
/// recipients with the scope and the permission, why `Share` can or cannot be
/// used, and `Share` itself with the ways back.
#[component]
pub(crate) fn PreviewReady(
    topic: Uuid,
    source: PreviewSource,
    request: SharingPreviewRequestWire,
    value: ideapot_wire::SharingPreviewWire,
    loaded: bool,
    is_ready: Callback<(), bool>,
    onfollow: EventHandler<String>,
) -> Element {
    let t = use_text();
    let frame = use_context::<TopicFrameState>();
    let sharing = frame.sharing;
    let items_now = items_of(&source, &sharing.selection.read());
    let recipients_now = (sharing.recipients)();
    let busy = (sharing.busy)();
    let failure = (sharing.failure)();
    let blocked = !value.blocks.is_empty();
    let share_blocked = !share_ready(busy, loaded, &request, &items_now, &recipients_now, blocked);
    rsx! {
        h3 { "{t.get(Msg::SelectedContent)}" }
        for (index, content) in value.content.iter().enumerate() {
            SharedContent { key: "{index}", content: content.clone(), onfollow }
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
                                onchange: move |event: FormEvent| toggle(sharing.recipients, id, event.checked()),
                            }
                        }
                    }
                }
            }
            if blocked {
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
        PreviewActions {
            ActionControl {
                id: "share-confirm",
                label: t.get(Msg::Share).into_owned(),
                kind: ActionKind::Primary,
                busy,
                busy_label: t.get(Msg::AskWorking).into_owned(),
                blocked: share_blocked,
                described_by: "sharing-reason",
                onclick: move |_| {
                    let items_now = items_of(&source, &sharing.selection.peek());
                    if !share_ready(
                        *sharing.busy.peek(),
                        is_ready.call(()),
                        &request,
                        &items_now,
                        &sharing.recipients.peek(),
                        !value.blocks.is_empty(),
                    ) {
                        return;
                    }
                    let proposed = share_request(
                        sharing.retry.peek().clone(),
                        topic,
                        &request,
                        &value.expected_versions,
                    );
                    sharing.share(proposed);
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

/// The sentence at the head of the area's column: what the last share did.
#[component]
pub(crate) fn SharingOutcome() -> Element {
    let t = use_text();
    let frame = use_context::<TopicFrameState>();
    let Some((tone, message)) = (frame.sharing.outcome)() else {
        return rsx! {};
    };
    rsx! {
        FeedbackMessage { id: "sharing-outcome", tone, text: t.get(message).into_owned() }
    }
}

/// The panel's sharing group, apart from the private conversation: the
/// review of what was chosen, and the member's own shares.
#[component]
pub(crate) fn SharingSection(topic_id: String) -> Element {
    let t = use_text();
    let frame = use_context::<TopicFrameState>();
    let sharing = frame.sharing;
    let has_session = (frame.assistant.session)().is_some();
    let nothing_chosen = sharing.selection.read().is_empty();
    rsx! {
        div { class: "private-facilitator__sharing-group",
            h3 { class: "type-label", "{t.get(Msg::SharingHeading)}" }
            if has_session {
                div { class: "action-row",
                    ActionControl {
                        id: "review-sharing",
                        label: t.get(Msg::ReviewSharing).into_owned(),
                        kind: ActionKind::Primary,
                        blocked_reason: nothing_chosen.then(|| t.get(Msg::SelectAtLeastOne).into_owned()),
                        onclick: move |_| sharing.open_selection(),
                    }
                }
            }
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
        let minimum = minimum();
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
        let minimum = minimum_cursor();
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

    fn origin(from: Msg, focus_return: &str) -> ShareOrigin {
        ShareOrigin {
            focus_return: focus_return.to_owned(),
            from,
        }
    }

    #[test]
    fn a_direct_share_previews_only_its_item_and_keeps_the_selection() {
        let (mut dom, sharing, _) = mounted();
        let chosen = vec![insight()];
        dom.in_scope(ScopeId::ROOT, || {
            let mut selection = sharing.selection;
            selection.set(chosen.clone());
            sharing.open_item(
                turn(),
                origin(Msg::PreviewFromQuestions, "share-qa-000000000004"),
            );
        });
        settle(&mut dom);
        dom.in_scope(ScopeId::ROOT, || {
            // The preview is of that item alone; the choice is untouched.
            assert_eq!(*sharing.selection.peek(), chosen);
            match &*sharing.preview.peek() {
                Some((PreviewSource::Item(item), origin)) => {
                    assert_eq!(item, &turn());
                    assert_eq!(origin.from, Msg::PreviewFromQuestions);
                }
                other => panic!("not an item preview: {other:?}"),
            }
        });
        // Positive control: the review of the selection is the selection's.
        dom.in_scope(ScopeId::ROOT, || {
            sharing.close();
            sharing.open_selection();
            assert!(matches!(
                &*sharing.preview.peek(),
                Some((PreviewSource::Selection, _))
            ));
            assert_eq!(*sharing.selection.peek(), chosen);
        });
    }

    #[test]
    fn nothing_chosen_has_nothing_to_review() {
        let (mut dom, sharing, _) = mounted();
        dom.in_scope(ScopeId::ROOT, || sharing.open_selection());
        settle(&mut dom);
        dom.in_scope(ScopeId::ROOT, || assert!(sharing.preview.peek().is_none()));
    }

    /// What a close asks the focus to try, from the preview opened with `origin`.
    fn requested_on_close(origin: ShareOrigin) -> Vec<String> {
        let (dom, sharing, _) = mounted();
        let requested = Rc::new(RefCell::new(None::<Vec<String>>));
        let seen = requested.clone();
        dom.in_scope(ScopeId::ROOT, || {
            sharing.open_item(turn(), origin);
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
            "review-sharing",
            "share-material-9",
            "share-insight-000000000005",
        ] {
            assert_eq!(
                requested_on_close(origin(Msg::PreviewFromQuestions, control)),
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
            let mut selection = sharing.selection;
            selection.set(vec![insight()]);
            sharing.open_selection();
            // The review of the selection came from the review control.
            let opened_from = sharing.preview.peek().as_ref().unwrap().1.clone();
            assert_eq!(focus_return_ids(&opened_from)[0], "review-sharing");
            let mut recipients = sharing.recipients;
            recipients.set(vec![id(1)]);
            sharing.close();
            assert!(sharing.preview.peek().is_none());
            assert_eq!(*sharing.selection.peek(), vec![insight()]);
            assert_eq!(*sharing.recipients.peek(), vec![id(1)]);
        });
        settle(&mut dom);
    }

    fn cells_of(sharing: &SharingState) -> ShareCells {
        ShareCells {
            retry: sharing.retry,
            outcome: sharing.outcome,
            failure: sharing.failure,
            recipients: sharing.recipients,
            preview: sharing.preview,
            epoch: sharing.epoch,
            refresh: sharing.refresh,
            revision: sharing.revision,
            busy: sharing.busy,
        }
    }

    /// A share of the turn is sent from its preview; the member then opens
    /// the preview of the insight with recipient 2 chosen. Returns the epoch
    /// the share was sent from.
    fn share_pending_then_another_preview(sharing: SharingState) -> u64 {
        sharing.open_item(
            turn(),
            origin(Msg::PreviewFromQuestions, "share-qa-000000000004"),
        );
        let sent_from = *sharing.epoch.peek();
        let mut busy = sharing.busy;
        busy.set(true);
        let mut recipients = sharing.recipients;
        recipients.set(vec![id(1)]);
        // Cancel stays available while the share is under way; another item's
        // preview opens and its own recipient is chosen.
        sharing.close_focusing(|_| {});
        sharing.open_item(
            insight(),
            origin(Msg::PreviewFromInsights, "share-insight-000000000005"),
        );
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
                Some((PreviewSource::Item(item), _)) if item == &insight()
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
            sharing.open_item(
                turn(),
                origin(Msg::PreviewFromQuestions, "share-qa-000000000004"),
            );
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

    #[test]
    fn a_preview_follows_the_live_selection_but_an_item_preview_does_not() {
        let selection = vec![turn(), insight()];
        assert_eq!(items_of(&PreviewSource::Selection, &selection), selection);
        assert_eq!(
            items_of(&PreviewSource::Selection, &selection[..1]),
            vec![turn()]
        );
        // The preview of one item is that item whatever is chosen.
        let item = PreviewSource::Item(insight());
        assert_eq!(items_of(&item, &selection), vec![insight()]);
        assert_eq!(items_of(&item, &[]), vec![insight()]);
    }

    fn reviewed() -> SharingPreviewRequestWire {
        SharingPreviewRequestWire {
            topic_id: id(1),
            items: vec![turn()],
            recipients: vec![id(2)],
        }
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
                "Sharing changed since the preview; review again.",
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
            sharing.open_item(
                turn(),
                origin(Msg::PreviewFromQuestions, "share-qa-000000000004"),
            );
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
        dom.in_scope(ScopeId::ROOT, || {
            let mut selection = sharing.selection;
            selection.set(vec![turn(), insight()]);
            sharing.open_item(
                ShareSelectionWire::Material { material_id: id(9) },
                origin(
                    Msg::PreviewFromMaterial {
                        title: "Prep".into(),
                    },
                    "share-material-9",
                ),
            );
            let mut session = session;
            let mut current = session.write();
            current.as_mut().unwrap().turns[0].answer.stale =
                vec![ideapot_wire::AiStaleReasonWire::EvidenceRevised];
        });
        settle(&mut dom);
        dom.in_scope(ScopeId::ROOT, || {
            // The stale turn left the choice; the insight stayed.
            assert_eq!(*sharing.selection.peek(), vec![insight()]);
            // A material is not the session's to judge.
            assert!(matches!(
                &*sharing.preview.peek(),
                Some((PreviewSource::Item(ShareSelectionWire::Material { .. }), _))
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
            #[cfg(feature = "web")]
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
            selection.set(vec![turn()]);
            let mut recipients = frame.sharing.recipients;
            recipients.set(props.chosen.clone());
        });
        let is_ready = use_callback(|_: ()| true);
        rsx! {
            PreviewReady {
                topic: id(1),
                source: PreviewSource::Selection,
                request: SharingPreviewRequestWire {
                    topic_id: id(1),
                    items: vec![turn()],
                    recipients: props.reviewed.clone(),
                },
                value: props.value.clone(),
                loaded: props.loaded,
                is_ready,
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
            html.contains("<h4 id=\"sharing-permission-heading\" class=\"type-label\">Recipients, scope and permission</h4>"),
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
            #[cfg(feature = "web")]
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
    fn the_sharing_group_blocks_review_until_something_is_chosen() {
        let empty = render_group(Some(session_read()), vec![]);
        let review = tag(&empty, "review-sharing");
        assert!(review.contains("aria-disabled=\"true\""), "{empty}");
        assert!(
            review.contains("aria-describedby=\"review-sharing-reason\""),
            "{empty}"
        );
        assert!(
            empty.contains("<p id=\"review-sharing-reason\" class=\"action-reason\">Select at least one item to share.</p>"),
            "{empty}"
        );
        let chosen = render_group(Some(session_read()), vec![insight()]);
        assert!(
            !tag(&chosen, "review-sharing").contains("aria-disabled"),
            "{chosen}"
        );
        assert!(
            !chosen.contains("Select at least one item to share."),
            "{chosen}"
        );
        // The member's own shares show even without a private session; the
        // review of a selection needs one.
        let none = render_group(None, vec![]);
        assert!(!none.contains("review-sharing"), "{none}");
        assert!(none.contains("aria-label=\"Your shares\""), "{none}");
        assert!(none.contains(">Your shares</h4>"), "{none}");
        assert!(none.contains(">Sharing</h3>"), "{none}");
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
}
