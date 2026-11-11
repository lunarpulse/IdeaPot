// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! One recording command of the handoff screen (an export or a delivery
//! statement) from the moment it is sent until the server settles it.
//!
//! A request keeps its command id until a definite answer: a lost response
//! leaves its outcome unknown, and only that exact request (same command id,
//! same body) is sent again to confirm it. Reloads, candidate and record
//! refetches and live updates never touch it; only a definite refusal or a
//! success ends it (the next attempt has a new command id), and lost access
//! drops it with everything else the screen held.
//!
//! The unresolved requests (never what a read or an answer returned) are
//! also kept in [`HandoffCommands`], provided above the protected route
//! subtree that every access recheck remounts, so a remount (an SSE
//! reconnect starts with one) restores them instead of losing them; a full
//! page reload does lose them.
use crate::command::CONFLICT;
use dioxus::prelude::*;
use ideapot_kernel::Uuid;
use ideapot_wire::delivery::{HandoffDeliveryRequestWire, HandoffExportRequestWire};
use std::collections::BTreeMap;

/// How the candidate and record read stands for this render.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum ReadState {
    Loading,
    Ready,
    /// The read failed without saying the topic is gone: nothing it read
    /// before may stay on screen as if current.
    Failed,
    /// The topic is gone for this member (a "not found" from any read or
    /// command).
    Denied,
}

/// `lost` is set by a command that found the topic gone; it holds until the
/// route is opened again.
pub(super) fn read_state<T>(lost: bool, response: Option<&Result<T, ServerFnError>>) -> ReadState {
    if lost {
        return ReadState::Denied;
    }
    match response {
        None => ReadState::Loading,
        Some(Ok(_)) => ReadState::Ready,
        Some(Err(error)) if super::read_denied(error) => ReadState::Denied,
        Some(Err(_)) => ReadState::Failed,
    }
}

/// What the screen may show of the last good read: nothing after a failed
/// or denied read, so a failed read never shows candidates or records (or
/// "nothing exported") as if current.
pub(super) fn visible<T>(read: ReadState, snapshot: Option<T>) -> Option<T> {
    match read {
        ReadState::Failed | ReadState::Denied => None,
        ReadState::Loading | ReadState::Ready => snapshot,
    }
}

/// How a command failed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum CommandFailure {
    /// "not found": the topic is gone for this member.
    Lost,
    /// Definitely not recorded, in the member's words.
    Refused(&'static str),
    /// Definitely not recorded, in the server's own sentence, which names an
    /// export number (a re-delivery refusal).
    Told(String),
    /// The server may or may not have recorded it.
    Unknown,
}

/// `conflict` words a definite conflict; `known` finds the server's own
/// refusals. Any other message and any transport failure leave the outcome
/// unknown.
pub(super) fn command_failure(
    error: &ServerFnError,
    conflict: &'static str,
    known: impl Fn(&str) -> Option<&'static str>,
) -> CommandFailure {
    let ServerFnError::ServerError { message, .. } = error else {
        return CommandFailure::Unknown;
    };
    if message == "not found" {
        return CommandFailure::Lost;
    }
    if message == CONFLICT {
        return CommandFailure::Refused(conflict);
    }
    known(message.as_str()).map_or(CommandFailure::Unknown, CommandFailure::Refused)
}

/// The text of `texts` equal to `message`, as the screen's own constant.
pub(super) fn known_text(texts: &[&'static str], message: &str) -> Option<&'static str> {
    texts.iter().find(|text| **text == message).copied()
}

/// What a settled answer asks of the screen.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Settled {
    /// The answer belongs to a request the screen already dropped.
    Ignored,
    /// The topic is gone: everything protected goes.
    Lost,
    /// Kept for confirmation with the exact same request.
    Unknown,
    /// A definite answer; the records are read again when it says so.
    Definite { refresh: bool },
}

/// The retained request of one command.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Attempt<R> {
    /// The exact request sent, kept until the server settles it.
    pub(super) retained: Option<R>,
    pub(super) pending: bool,
    pub(super) unknown: bool,
    /// Moves when access is lost, so an answer still on its way is dropped.
    pub(super) generation: u64,
}

impl<R> Default for Attempt<R> {
    fn default() -> Self {
        Self {
            retained: None,
            pending: false,
            unknown: false,
            generation: 0,
        }
    }
}

impl<R: Clone> Attempt<R> {
    /// Sent or unconfirmed: no new attempt may start.
    pub(super) fn busy(&self) -> bool {
        self.pending || self.unknown
    }

    /// A new attempt with a fresh command id: none while a request is in
    /// flight or its outcome is unknown.
    pub(super) fn start(&mut self, build: impl FnOnce(Uuid) -> R) -> Option<(R, u64)> {
        if self.busy() {
            return None;
        }
        let request = build(Uuid::now_v7());
        self.retained = Some(request.clone());
        self.pending = true;
        Some((request, self.generation))
    }

    /// The exact retained request, to confirm an unknown outcome.
    pub(super) fn recover(&mut self) -> Option<(R, u64)> {
        if self.pending || !self.unknown {
            return None;
        }
        let request = self.retained.clone()?;
        self.pending = true;
        Some((request, self.generation))
    }

    /// Settles the answer to the request sent under `generation`: `None` is
    /// a success. Returns `false` for an answer the screen already dropped.
    pub(super) fn settle(&mut self, generation: u64, failure: Option<&CommandFailure>) -> bool {
        if generation != self.generation || !self.pending {
            return false;
        }
        match failure {
            Some(CommandFailure::Lost) => self.forget(),
            Some(CommandFailure::Unknown) => {
                self.pending = false;
                self.unknown = true;
            }
            None | Some(CommandFailure::Refused(_) | CommandFailure::Told(_)) => {
                self.retained = None;
                self.pending = false;
                self.unknown = false;
            }
        }
        true
    }

    /// Nothing is retained or on its way.
    pub(super) fn is_clear(&self) -> bool {
        self.retained.is_none() && !self.pending && !self.unknown
    }

    /// Lost access: the request goes, and an answer still on its way is
    /// dropped.
    pub(super) fn forget(&mut self) {
        if self.is_clear() {
            return;
        }
        *self = Self {
            generation: self.generation + 1,
            ..Self::default()
        };
    }

    /// The screen that sent a pending request was unmounted, and its task
    /// with it: whether the server recorded the request is unknown, and an
    /// answer to it can no longer arrive.
    pub(super) fn orphaned(&mut self) {
        if self.pending {
            self.pending = false;
            self.unknown = true;
            self.generation += 1;
        }
    }
}

/// One topic's unresolved handoff requests: requests the member made, never
/// a read or an answer.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(super) struct Unresolved {
    pub(super) export: Attempt<HandoffExportRequestWire>,
    pub(super) delivery: Attempt<HandoffDeliveryRequestWire>,
}

impl Unresolved {
    pub(super) fn is_clear(&self) -> bool {
        self.export.is_clear() && self.delivery.is_clear()
    }
}

/// Keeps `value` as the topic's unresolved requests; a topic with none
/// leaves no entry.
pub(super) fn kept(entries: &mut BTreeMap<Uuid, Unresolved>, topic: Uuid, value: Unresolved) {
    if value.is_clear() {
        entries.remove(&topic);
    } else {
        entries.insert(topic, value);
    }
}

/// The topic's unresolved requests for a newly mounted screen: a request
/// that was on its way when the previous screen unmounted is unknown now.
pub(super) fn restored(entries: &mut BTreeMap<Uuid, Unresolved>, topic: Uuid) -> Unresolved {
    let mut value = entries.remove(&topic).unwrap_or_default();
    value.export.orphaned();
    value.delivery.orphaned();
    kept(entries, topic, value.clone());
    value
}

/// The unresolved handoff requests of every topic, owned by the app layout
/// above the protected route subtree.
#[derive(Clone, Copy)]
pub(crate) struct HandoffCommands {
    entries: Signal<BTreeMap<Uuid, Unresolved>>,
}

/// Provides the store; called once by the app layout.
pub(crate) fn use_handoff_commands_provider() {
    let entries = use_signal(BTreeMap::<Uuid, Unresolved>::new);
    use_context_provider(|| HandoffCommands { entries });
}

impl HandoffCommands {
    pub(super) fn restore(mut self, topic: Option<Uuid>) -> Unresolved {
        match topic {
            Some(topic) => restored(&mut self.entries.write(), topic),
            None => Unresolved::default(),
        }
    }

    pub(super) fn keep(
        mut self,
        topic: Option<Uuid>,
        export: &Attempt<HandoffExportRequestWire>,
        delivery: &Attempt<HandoffDeliveryRequestWire>,
    ) {
        let Some(topic) = topic else {
            return;
        };
        let value = Unresolved {
            export: export.clone(),
            delivery: delivery.clone(),
        };
        let unchanged = self
            .entries
            .peek()
            .get(&topic)
            .map_or(value.is_clear(), |current| *current == value);
        if !unchanged {
            kept(&mut self.entries.write(), topic, value);
        }
    }
}

/// Shown while a request's outcome is unknown, outside every form and
/// disclosure, so a reload or a live change cannot hide it or replace the
/// request it sends again.
#[component]
pub(super) fn Recovery(
    id: &'static str,
    text: &'static str,
    label: &'static str,
    pending: bool,
    onretry: EventHandler<()>,
) -> Element {
    rsx! {
        div { id: "{id}", class: "mt-4",
            p { id: "{id}-unknown", role: "alert", "{text}" }
            button { id: "{id}-retry", r#type: "button", class: "mt-2 rounded border border-rule px-4 py-3", "aria-describedby": "{id}-unknown", disabled: pending,
                onclick: move |_| onretry.call(()),
                "{label}"
            }
        }
    }
}
