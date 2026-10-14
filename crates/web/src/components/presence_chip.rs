// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! Honest, identity-bearing region presence chips (UX-DR17/UX-DR31).

use core::time::Duration;

use dioxus::prelude::*;
use ideapot_wire::{presence_state, PresenceStateWire, PresenceWire};

const STREAM_UNCERTAIN_FLOOR: Duration = Duration::from_secs(30);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AnnouncementPriority {
    Polite,
    Assertive,
}

/// Join/leave changes capability and may be announced; cursor movement does not.
pub fn announcement_for_transition(
    previous: Option<PresenceStateWire>,
    next: PresenceStateWire,
) -> Option<AnnouncementPriority> {
    match (previous, next) {
        (None | Some(PresenceStateWire::StaleGone), PresenceStateWire::StaleGone) => None,
        (None | Some(PresenceStateWire::StaleGone), _) => Some(AnnouncementPriority::Polite),
        (Some(previous), PresenceStateWire::StaleGone)
            if previous != PresenceStateWire::StaleGone =>
        {
            Some(AnnouncementPriority::Polite)
        }
        _ => None,
    }
}

/// Conflict changes editing capability and therefore uses the assertive channel.
pub const fn conflict_announcement_priority() -> AnnouncementPriority {
    AnnouncementPriority::Assertive
}

fn decay_rank(state: PresenceStateWire) -> u8 {
    match state {
        PresenceStateWire::Viewing
        | PresenceStateWire::Active
        | PresenceStateWire::AiGenerating => 0,
        PresenceStateWire::Away => 1,
        PresenceStateWire::StaleGone => 2,
    }
}

/// Apply client-side stream-silence decay without ever upgrading server truth.
pub fn decayed_client_state(
    reported: PresenceStateWire,
    age: Duration,
    stream_stale: bool,
) -> PresenceStateWire {
    let effective_age = if stream_stale && age < STREAM_UNCERTAIN_FLOOR {
        STREAM_UNCERTAIN_FLOOR
    } else {
        age
    };
    let timed = presence_state(effective_age);
    if decay_rank(timed) > decay_rank(reported) {
        timed
    } else {
        reported
    }
}

fn state_attributes(state: PresenceStateWire) -> (&'static str, &'static str, &'static str) {
    match state {
        PresenceStateWire::Viewing => ("viewing", "◎", "Viewing"),
        PresenceStateWire::Active => ("active", "✎", "Editing"),
        PresenceStateWire::AiGenerating => ("ai_generating", "✦", "AI generating"),
        PresenceStateWire::Away => ("away", "☾", "Away"),
        PresenceStateWire::StaleGone => ("stale_gone", "◌", "Stale"),
    }
}

fn chip_class(state: PresenceStateWire) -> &'static str {
    match state {
        PresenceStateWire::Viewing
        | PresenceStateWire::Active
        | PresenceStateWire::AiGenerating => {
            "inline-flex items-center gap-2 rounded-full border border-presence px-2 py-1 opacity-100"
        }
        PresenceStateWire::Away => {
            "inline-flex items-center gap-2 rounded-full border border-presence px-2 py-1 opacity-60"
        }
        PresenceStateWire::StaleGone => {
            "inline-flex items-center gap-2 rounded-full border border-dashed border-presence px-2 py-1 opacity-[0.35]"
        }
    }
}

fn identity_hue_class(actor_id: &str) -> &'static str {
    match actor_id
        .bytes()
        .fold(0usize, |sum, byte| sum.wrapping_add(usize::from(byte)))
        % 6
    {
        0 => "border-identity-hue-1 text-identity-hue-1",
        1 => "border-identity-hue-2 text-identity-hue-2",
        2 => "border-identity-hue-3 text-identity-hue-3",
        3 => "border-identity-hue-4 text-identity-hue-4",
        4 => "border-identity-hue-5 text-identity-hue-5",
        _ => "border-identity-hue-6 text-identity-hue-6",
    }
}

fn format_age(age: Duration) -> String {
    let seconds = age.as_secs();
    if seconds < 60 {
        format!("{seconds}s")
    } else if seconds < 3_600 {
        format!("{}m", seconds / 60)
    } else {
        format!("{}h", seconds / 3_600)
    }
}

#[derive(Props, Clone, PartialEq)]
pub struct PresenceChipProps {
    pub presence: PresenceWire,
    pub age: Duration,
    #[props(default)]
    pub stream_stale: bool,
}

#[component]
pub fn PresenceChip(props: PresenceChipProps) -> Element {
    let state = decayed_client_state(props.presence.state, props.age, props.stream_stale);
    let (state_key, glyph, label) = state_attributes(state);
    let identity_hue = identity_hue_class(&props.presence.actor.id);
    let monogram = props
        .presence
        .actor_name
        .chars()
        .next()
        .unwrap_or('?')
        .to_string();
    let detail = if state == PresenceStateWire::StaleGone {
        format!("last active {} ago", format_age(props.age))
    } else {
        label.to_owned()
    };
    let accessible_name = format!("{} — {detail}", props.presence.actor_name);

    rsx! {
        div {
            "data-testid": "presence-chip",
            "data-state": state_key,
            class: chip_class(state),
            aria_label: "{accessible_name}",
            span {
                class: "inline-flex h-6 w-6 items-center justify-center rounded-full border text-ui-label {identity_hue}",
                aria_hidden: "true",
                "{monogram}"
            }
            span { class: "text-presence", aria_hidden: "true", "{glyph}" }
            span { class: "text-ui text-ink", "{props.presence.actor_name}" }
            span { class: "text-ui-meta text-ink-soft", "{detail}" }
        }
    }
}

#[derive(Props, Clone, PartialEq)]
pub struct PresenceAnnouncementsProps {
    pub polite: String,
    pub assertive: String,
}

#[component]
pub fn PresenceAnnouncements(props: PresenceAnnouncementsProps) -> Element {
    rsx! {
        div {
            aria_live: "polite",
            aria_atomic: "true",
            class: "sr-only",
            "{props.polite}"
        }
        div {
            aria_live: "assertive",
            aria_atomic: "true",
            class: "sr-only",
            "{props.assertive}"
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ClientPresence {
    pub presence: PresenceWire,
    pub received_at_millis: i64,
}

/// Replace one actor's latest frame and return only capability-changing notice.
pub fn upsert_client_presence(
    entries: &mut Vec<ClientPresence>,
    presence: PresenceWire,
    received_at_millis: i64,
) -> Option<AnnouncementPriority> {
    let previous = entries
        .iter()
        .find(|entry| entry.presence.actor == presence.actor)
        .map(|entry| entry.presence.state);
    let priority = announcement_for_transition(previous, presence.state);
    if let Some(entry) = entries
        .iter_mut()
        .find(|entry| entry.presence.actor == presence.actor)
    {
        entry.presence = presence;
        entry.received_at_millis = received_at_millis;
    } else {
        entries.push(ClientPresence {
            presence,
            received_at_millis,
        });
    }
    priority
}

#[derive(Props, Clone, PartialEq)]
pub struct PresenceRailProps {
    pub entries: Vec<ClientPresence>,
    pub now_millis: i64,
    #[props(default)]
    pub stream_stale: bool,
}

#[component]
pub fn PresenceRail(props: PresenceRailProps) -> Element {
    rsx! {
        div {
            "data-testid": "presence-rail",
            class: "flex flex-wrap items-center gap-2",
            for entry in props.entries {
                {
                    let age_millis = props.now_millis.saturating_sub(entry.received_at_millis).max(0);
                    let age_millis = u64::try_from(age_millis).unwrap_or(u64::MAX);
                    rsx! {
                        PresenceChip {
                            key: "{entry.presence.actor.kind:?}:{entry.presence.actor.id}",
                            presence: entry.presence,
                            age: Duration::from_millis(age_millis),
                            stream_stale: props.stream_stale,
                        }
                    }
                }
            }
        }
    }
}
