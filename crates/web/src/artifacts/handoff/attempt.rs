// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! One recording command of the handoff screen (an export or a delivery
//! statement) from the moment it is sent until the server settles it.
//!
//! A request keeps its command id until a definite answer: a lost response
//! leaves its outcome unknown, and only that exact request (same command id,
//! same body) is sent again to confirm it. Reads again, candidate and record
//! refetches and live updates never touch it; only a definite refusal or a
//! success ends it (the next attempt has a new command id), and lost access
//! drops it with everything else the frame held.
//!
//! The unresolved requests (never what a read or an answer returned) are
//! also kept in [`HandoffCommands`], provided by the app layout above the
//! topic frame that a move to another topic remounts, so the move restores
//! them in the new topic frame instead of losing them; a full page reload
//! does lose them. An access recheck (an SSE reconnect starts with one)
//! remounts nothing: the frame's reads read again and its kept requests stay
//! until a refusal clears them.

use crate::i18n::Msg;
use crate::refusal::rejection_of;
use dioxus::prelude::*;
use ideapot_kernel::Uuid;
use ideapot_wire::delivery::{HandoffDeliveryRequestWire, HandoffExportRequestWire};
use ideapot_wire::MessageCodeWire;
use std::collections::BTreeMap;

/// How the frame's candidate and record read stands for this render.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ReadState {
    Loading,
    Ready,
    /// The read failed without saying the topic is gone: nothing it read
    /// before may stay on screen as if current.
    Failed,
    /// The topic is gone for this member (a coded refusal of the frame).
    Denied,
}

/// The state of the frame's handoff read (`PanelRead`): `refused` is the
/// frame's refusal in force, `failed` that its latest read failed, `answered`
/// that a read has been applied.
pub(crate) fn read_state(refused: bool, failed: bool, answered: bool) -> ReadState {
    if refused {
        ReadState::Denied
    } else if failed {
        ReadState::Failed
    } else if answered {
        ReadState::Ready
    } else {
        ReadState::Loading
    }
}

/// What the screen may show of the last good read: nothing after a failed
/// or denied read, so a failed read never shows candidates or records (or
/// "nothing exported") as if current.
pub(crate) fn visible<T>(read: ReadState, snapshot: Option<T>) -> Option<T> {
    match read {
        ReadState::Failed | ReadState::Denied => None,
        ReadState::Loading | ReadState::Ready => snapshot,
    }
}

/// How a command failed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum CommandFailure {
    /// "not found": the topic is gone for this member.
    Lost,
    /// Definitely not recorded, in the catalog's words (a refusal's code with
    /// its export numbers, or the form's own sentence).
    Refused(Msg),
    /// The server may or may not have recorded it.
    Unknown,
}

/// `conflict` words a definite conflict; `known` says which codes are the
/// command's own refusals. A versioned refusal whose code this build does not
/// know is a definite refusal in the generic words; any other code, a bare
/// server error and any transport failure leave the outcome unknown.
pub(crate) fn command_failure(
    error: &ServerFnError,
    conflict: Msg,
    known: impl Fn(MessageCodeWire) -> bool,
) -> CommandFailure {
    let coded = matches!(
        error,
        ServerFnError::ServerError {
            details: Some(_),
            ..
        }
    );
    if !matches!(error, ServerFnError::ServerError { .. }) {
        return CommandFailure::Unknown;
    }
    let refusal = rejection_of(error);
    match refusal.code() {
        None if coded => CommandFailure::Refused(Msg::Refused(refusal)),
        Some(MessageCodeWire::NotFound) => CommandFailure::Lost,
        Some(MessageCodeWire::ContextChanged) => CommandFailure::Refused(conflict),
        Some(code) if known(code) => CommandFailure::Refused(Msg::Refused(refusal)),
        _ => CommandFailure::Unknown,
    }
}

/// What a settled answer asks of the frame.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Settled {
    /// The answer belongs to a request the frame already dropped.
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
pub(crate) struct Attempt<R> {
    /// The exact request sent, kept until the server settles it.
    pub(crate) retained: Option<R>,
    pub(crate) pending: bool,
    pub(crate) unknown: bool,
    /// Moves when access is lost, so an answer still on its way is dropped.
    pub(crate) generation: u64,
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
    pub(crate) fn busy(&self) -> bool {
        self.pending || self.unknown
    }

    /// A new attempt with a fresh command id: none while a request is in
    /// flight or its outcome is unknown.
    pub(crate) fn start(&mut self, build: impl FnOnce(Uuid) -> R) -> Option<(R, u64)> {
        if self.busy() {
            return None;
        }
        let request = build(Uuid::now_v7());
        self.retained = Some(request.clone());
        self.pending = true;
        Some((request, self.generation))
    }

    /// The exact retained request, to confirm an unknown outcome.
    pub(crate) fn recover(&mut self) -> Option<(R, u64)> {
        if self.pending || !self.unknown {
            return None;
        }
        let request = self.retained.clone()?;
        self.pending = true;
        Some((request, self.generation))
    }

    /// Settles the answer to the request sent under `generation`: `None` is
    /// a success. Returns `false` for an answer the frame already dropped.
    pub(crate) fn settle(&mut self, generation: u64, failure: Option<&CommandFailure>) -> bool {
        if generation != self.generation || !self.pending {
            return false;
        }
        match failure {
            Some(CommandFailure::Lost) => self.forget(),
            Some(CommandFailure::Unknown) => {
                self.pending = false;
                self.unknown = true;
            }
            None | Some(CommandFailure::Refused(_)) => {
                self.retained = None;
                self.pending = false;
                self.unknown = false;
            }
        }
        true
    }

    /// Nothing is retained or on its way.
    pub(crate) fn is_clear(&self) -> bool {
        self.retained.is_none() && !self.pending && !self.unknown
    }

    /// Lost access: the request goes, and an answer still on its way is
    /// dropped.
    pub(crate) fn forget(&mut self) {
        if self.is_clear() {
            return;
        }
        *self = Self {
            generation: self.generation + 1,
            ..Self::default()
        };
    }

    /// The frame that sent a pending request was unmounted, and its task
    /// with it: whether the server recorded the request is unknown, and an
    /// answer to it can no longer arrive.
    pub(crate) fn orphaned(&mut self) {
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
pub(crate) struct Unresolved {
    pub(crate) export: Attempt<HandoffExportRequestWire>,
    pub(crate) delivery: Attempt<HandoffDeliveryRequestWire>,
}

impl Unresolved {
    pub(crate) fn is_clear(&self) -> bool {
        self.export.is_clear() && self.delivery.is_clear()
    }
}

/// Keeps `value` as the topic's unresolved requests; a topic with none
/// leaves no entry.
pub(crate) fn kept(entries: &mut BTreeMap<Uuid, Unresolved>, topic: Uuid, value: Unresolved) {
    if value.is_clear() {
        entries.remove(&topic);
    } else {
        entries.insert(topic, value);
    }
}

/// The topic's unresolved requests for a newly mounted frame: a request
/// that was on its way when the previous frame unmounted is unknown now.
pub(crate) fn restored(entries: &mut BTreeMap<Uuid, Unresolved>, topic: Uuid) -> Unresolved {
    let mut value = entries.remove(&topic).unwrap_or_default();
    value.export.orphaned();
    value.delivery.orphaned();
    kept(entries, topic, value.clone());
    value
}

/// The unresolved handoff requests of every topic, owned by the app layout
/// above the protected route subtree.
#[derive(Clone, Copy, PartialEq)]
pub(crate) struct HandoffCommands {
    entries: Signal<BTreeMap<Uuid, Unresolved>>,
}

/// Provides the store; called once by the app layout.
pub(crate) fn use_handoff_commands_provider() {
    let entries = use_signal(BTreeMap::<Uuid, Unresolved>::new);
    use_context_provider(|| HandoffCommands { entries });
}

impl HandoffCommands {
    pub(crate) fn restore(mut self, topic: Option<Uuid>) -> Unresolved {
        match topic {
            Some(topic) => restored(&mut self.entries.write(), topic),
            None => Unresolved::default(),
        }
    }

    pub(crate) fn keep(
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

    /// A coded refusal of the topic: nothing it kept survives, here either.
    pub(crate) fn clear(mut self, topic: Option<Uuid>) {
        let Some(topic) = topic else {
            return;
        };
        if self.entries.peek().contains_key(&topic) {
            self.entries.write().remove(&topic);
        }
    }

    /// What the store keeps for `topic` (the tests read it).
    #[cfg(test)]
    pub(crate) fn of(self, topic: Uuid) -> Option<Unresolved> {
        self.entries.peek().get(&topic).cloned()
    }
}
