// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! An in-process fake Slack workspace (epic 11, D9): the only Slack the
//! adapter tests and the e2e profiles ever read from. It answers the Web API
//! subset the Slack fetcher uses and nothing else; it never touches the
//! network beyond the listeners it is given.
//!
//! API: `POST /api/{method}` with an `application/x-www-form-urlencoded` body
//! and `Authorization: Bearer {token}`; any other verb is the router's 405 and
//! any other content type answers `ok:false invalid_form_data`. Answers are
//! always HTTP 200 JSON in Slack's shape unless a fault says otherwise.
//! - `conversations.info {channel}` → `{ok, channel{id, name?, is_channel,
//!   is_group, is_im, is_mpim, is_private, is_member}}`; an unknown channel is
//!   `channel_not_found`. `is_member` is the channel's `bot_member`.
//! - `conversations.replies {channel, ts, limit?, cursor?}` → the thread's
//!   first message and its replies, oldest first, one page at a time
//!   (`has_more`, `response_metadata.next_cursor`; an opaque cursor). A `ts`
//!   that is a reply answers that message alone; an unknown `ts` is
//!   `thread_not_found`. A channel the bot is not a member of is
//!   `not_in_channel`.
//! - `conversations.history {channel, oldest?, latest?, inclusive?, limit?,
//!   cursor?}` → top-level messages only (a reply is listed only if it is a
//!   `thread_broadcast`), newest first, bounds inclusive only when
//!   `inclusive` is `true`; a thread's first message carries `thread_ts` and
//!   `reply_count`.
//! - `users.info {user}` → `{ok, user{id, name, deleted, profile{display_name,
//!   real_name, email}}}`; an unknown user is `user_not_found`.
//!
//! Answers carry what the real service sends and a reader must ignore:
//! reactions (five users each), files, blocks, `team`, `bot_id`, e-mail.
//! Timestamps are `\d{10}\.\d{6}`. The root of a thread that has replies is
//! deleted as Slack deletes it: it stays as a `tombstone` message (text "This
//! message was deleted.", replies kept); a root without replies, a reply or a
//! tombstone is removed. Page size is the request's `limit` (default 100, at
//! most 999) cut to the channel's `page_size`.
//!
//! Access: only a request presenting one of the accepted tokens is served
//! (tokens are only ever **added**). No `Authorization` header is `not_authed`,
//! another value `invalid_auth`.
//!
//! Faults ([`FaultSpec`]) belong to a channel (they judge its three
//! `conversations.*` methods, or the `methods` listed) or to a user
//! (`users.info`): a status (with `location` for a redirect; 429 also sends
//! `Retry-After`), an `ok:false` error code, a delay, a value reflected in an
//! `x-reflected` header, and [`Tamper`]ings of the answer.
//!
//! Recording: every request is counted when it arrives, served or not, per
//! method and per channel; [`RecordedRequest`] keeps the method, the content
//! type, whether the address had a query, and whether the form carried
//! `channel`, `ts` and `cursor`; the latest headers per method stay in
//! process.
//!
//! Control port (never part of a configured origin), all under
//! `/__control/slack`:
//! - `PUT /tokens` — `{"tokens": [..]}` accepts these tokens too.
//! - `PUT /users/{user}` — [`UserSpec`] creates or replaces a user;
//!   `DELETE /users/{user}` removes it; `PUT|DELETE /users/{user}/fault`.
//! - `PUT /channels/{channel}` — [`ChannelSpec`] creates the channel or
//!   replaces its attributes (name, kind, bot membership, page size, fault;
//!   an omitted `fault` clears it); messages already there stay, any in the
//!   body are added. `PATCH` — [`ChannelPatch`]: only the given `name`,
//!   `kind` (privacy) or `bot_member` change. `DELETE` removes the channel
//!   and its messages.
//! - `PUT|DELETE /channels/{channel}/fault` — a channel's [`FaultSpec`].
//! - `PUT /channels/{channel}/messages/{ts}` — [`MessageSpec`] creates or
//!   replaces a message (edit it by putting it again with `edited`);
//!   `DELETE` deletes it as above. `POST /channels/{channel}/messages` adds
//!   one with the next free timestamp (a reply names its root in
//!   `thread_ts`) and answers `{"ts"}`.
//! - `GET /hits` → `{"total", "methods": {method: n}, "users": n}`;
//!   `GET /hits/{channel}` → `{"methods": {method: n}}`;
//!   `GET /requests` → `{"requests": [RecordedRequest]}`;
//!   `GET /auth` → `{"accepted", "rejected", "missing"}` (never a token).
//!
//! State lives in memory and starts from a fixture file (see
//! [`FakeSlackHost::from_fixture`]); there is no global reset.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use axum::body::Bytes;
use axum::extract::{Path, State};
use axum::http::{header, HeaderMap, HeaderName, HeaderValue, StatusCode, Uri};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post, put};
use axum::{Json, Router};
use serde::{Deserialize, Serialize};

/// 2025-11-10T09:12:00Z in microseconds: where the next free timestamp of an
/// empty channel starts.
const BASE_MICROS: i64 = 1_762_765_920_000_000;
const DEFAULT_PAGE: usize = 100;
const MAX_PAGE: usize = 999;
const RECORDED_LIMIT: usize = 1000;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ChannelKind {
    Public,
    Private,
    Im,
    Mpim,
}

/// One message. Omitted keys: no author, empty text, a top-level message,
/// not edited, no files, no reactions.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MessageSpec {
    /// Required by the fixture and `PUT .../messages/{ts}` (which takes it from
    /// the path); `POST` assigns the next free one.
    #[serde(default)]
    pub ts: Option<String>,
    #[serde(default)]
    pub user: Option<String>,
    /// An app's `bot_profile.name`.
    #[serde(default)]
    pub bot_name: Option<String>,
    #[serde(default)]
    pub username: Option<String>,
    #[serde(default)]
    pub subtype: Option<String>,
    #[serde(default)]
    pub text: String,
    /// The first message's `ts` for a reply.
    #[serde(default)]
    pub thread_ts: Option<String>,
    #[serde(default)]
    pub edited: bool,
    #[serde(default)]
    pub files: u32,
    /// Reaction names; each is answered with five reacting users.
    #[serde(default)]
    pub reactions: Vec<String>,
    /// A message that was deleted but kept as a tombstone.
    #[serde(default)]
    pub deleted: bool,
}

/// How an answer is made to misbehave.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Tamper {
    /// The presented token is reflected in a header and in the body.
    EchoAuthorization,
    /// The presented token is reflected in the body only.
    EchoBody,
    /// The answer is not JSON.
    NotJson,
    /// Every message timestamp is malformed.
    BadTs,
    /// A page answer has no `messages`.
    NoMessages,
    /// `conversations.info` leaves out the channel's `id`.
    NoChannelId,
    /// `conversations.info` names another channel.
    WrongChannelId,
    /// `conversations.info` leaves out `is_im`.
    NoIsIm,
    /// `conversations.info` leaves out `is_mpim`.
    NoIsMpim,
    /// `conversations.info` leaves out `is_member`.
    NoIsMember,
    /// `conversations.history` ignores `oldest` and `latest`.
    IgnoreBounds,
    /// `conversations.replies` lists every message of the channel after the
    /// asked one, whatever thread it belongs to.
    IgnoreThread,
}

/// A misbehaviour. Omitted keys: no status override, no error code, no
/// delay, every method of the owner, no redirect, no tampering, nothing
/// reflected.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FaultSpec {
    #[serde(default)]
    pub status: Option<u16>,
    /// `ok: false` with this code, in an HTTP 200.
    #[serde(default)]
    pub error: Option<String>,
    #[serde(default)]
    pub delay_ms: u64,
    /// Only these methods (`conversations.replies`, …) misbehave.
    #[serde(default)]
    pub methods: Vec<String>,
    #[serde(default)]
    pub location: Option<String>,
    #[serde(default)]
    pub tamper: Option<Tamper>,
    /// Sent back verbatim in an `x-reflected` header of the answer.
    #[serde(default)]
    pub reflect: Option<String>,
}

impl FaultSpec {
    fn validate(&self) -> bool {
        self.status
            .is_none_or(|status| StatusCode::from_u16(status).is_ok())
            && self
                .location
                .as_deref()
                .is_none_or(|location| HeaderValue::from_str(location).is_ok())
            && self
                .reflect
                .as_deref()
                .is_none_or(|value| HeaderValue::from_str(value).is_ok())
    }
}

/// `count` generated messages `{text} {n}` by `user`, one second apart from
/// `start_ts`: bulk for the size and pagination budgets.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Filler {
    pub count: u32,
    pub start_ts: String,
    pub user: String,
    pub text: String,
    #[serde(default)]
    pub thread_ts: Option<String>,
}

/// A channel. Omitted keys: public, the bot is a member, no page cut, no
/// fault.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ChannelSpec {
    #[serde(default)]
    pub name: Option<String>,
    #[serde(default = "public")]
    pub kind: ChannelKind,
    #[serde(default = "yes")]
    pub bot_member: bool,
    #[serde(default)]
    pub page_size: Option<usize>,
    #[serde(default)]
    pub fault: Option<FaultSpec>,
    #[serde(default)]
    pub messages: Vec<MessageSpec>,
    #[serde(default)]
    pub filler: Option<Filler>,
}

fn public() -> ChannelKind {
    ChannelKind::Public
}

fn yes() -> bool {
    true
}

impl Default for ChannelSpec {
    fn default() -> Self {
        Self {
            name: None,
            kind: ChannelKind::Public,
            bot_member: true,
            page_size: None,
            fault: None,
            messages: Vec::new(),
            filler: None,
        }
    }
}

/// The attributes of a channel to change; the rest stay.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ChannelPatch {
    #[serde(default)]
    pub name: Option<String>,
    #[serde(default)]
    pub kind: Option<ChannelKind>,
    #[serde(default)]
    pub bot_member: Option<bool>,
}

/// A workspace member. Omitted keys: blank display and real names, no
/// e-mail, not deactivated, no fault.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct UserSpec {
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub display_name: String,
    #[serde(default)]
    pub real_name: String,
    #[serde(default)]
    pub email: Option<String>,
    #[serde(default)]
    pub deleted: bool,
    #[serde(default)]
    pub fault: Option<FaultSpec>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(deny_unknown_fields)]
struct Fixture {
    #[serde(default)]
    accept_bearer: Vec<String>,
    #[serde(default)]
    users: BTreeMap<String, UserSpec>,
    #[serde(default)]
    channels: BTreeMap<String, ChannelSpec>,
}

#[derive(Debug, Clone)]
struct Message {
    user: Option<String>,
    bot_name: Option<String>,
    username: Option<String>,
    subtype: Option<String>,
    text: String,
    thread_ts: Option<String>,
    edited: bool,
    files: u32,
    reactions: Vec<String>,
    tombstone: bool,
}

impl Message {
    fn from_spec(spec: &MessageSpec) -> Self {
        Self {
            user: spec.user.clone(),
            bot_name: spec.bot_name.clone(),
            username: spec.username.clone(),
            subtype: spec.subtype.clone(),
            text: spec.text.clone(),
            thread_ts: spec.thread_ts.clone(),
            edited: spec.edited,
            files: spec.files,
            reactions: spec.reactions.clone(),
            tombstone: spec.deleted,
        }
    }

    fn is_reply(&self, ts: &str) -> bool {
        self.thread_ts.as_deref().is_some_and(|root| root != ts)
    }
}

struct Channel {
    name: Option<String>,
    kind: ChannelKind,
    bot_member: bool,
    page_size: Option<usize>,
    fault: Option<FaultSpec>,
    messages: BTreeMap<String, Message>,
}

impl Channel {
    fn has_replies(&self, root: &str) -> bool {
        self.messages
            .iter()
            .any(|(ts, message)| ts != root && message.thread_ts.as_deref() == Some(root))
    }

    fn next_ts(&self) -> String {
        let last = self
            .messages
            .keys()
            .filter_map(|ts| micros_of(ts))
            .max()
            .map_or(BASE_MICROS, |last| last + 1_000);
        format_ts(last)
    }

    /// As Slack deletes: a root with replies stays as a tombstone.
    fn delete(&mut self, ts: &str) -> bool {
        let Some(message) = self.messages.get(ts) else {
            return false;
        };
        if !message.tombstone && !message.is_reply(ts) && self.has_replies(ts) {
            if let Some(message) = self.messages.get_mut(ts) {
                message.tombstone = true;
            }
        } else {
            self.messages.remove(ts);
        }
        true
    }
}

struct User {
    spec: UserSpec,
}

#[derive(Default)]
struct World {
    tokens: BTreeSet<String>,
    channels: BTreeMap<String, Channel>,
    users: BTreeMap<String, User>,
    methods: BTreeMap<String, u64>,
    per_channel: BTreeMap<String, BTreeMap<String, u64>>,
    per_user: BTreeMap<String, u64>,
    auth: AuthStats,
    requests: Vec<RecordedRequest>,
    headers: BTreeMap<String, Vec<(String, String)>>,
}

/// How requests were judged: (accepted, rejected, missing).
#[derive(Debug, Default, Clone, Serialize)]
pub struct AuthStats {
    pub accepted: u64,
    pub rejected: u64,
    pub missing: u64,
}

/// What the fake saw of one request, never its values.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct RecordedRequest {
    pub method: String,
    pub path: String,
    pub content_type: Option<String>,
    /// The address carried a query string.
    pub query: bool,
    pub channel_in_form: bool,
    pub ts_in_form: bool,
    pub cursor_in_form: bool,
    /// The form's keys, sorted.
    pub form_keys: Vec<String>,
}

/// The fake Slack host's shared state; cheap to clone.
#[derive(Clone, Default)]
pub struct FakeSlackHost {
    state: Arc<Mutex<World>>,
}

fn locked<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

fn ts_is_valid(ts: &str) -> bool {
    ts.split_once('.').is_some_and(|(seconds, fraction)| {
        seconds.len() == 10
            && fraction.len() == 6
            && seconds
                .bytes()
                .chain(fraction.bytes())
                .all(|b| b.is_ascii_digit())
    })
}

fn id_is_valid(id: &str, prefixes: &[u8]) -> bool {
    id.as_bytes()
        .first()
        .is_some_and(|first| prefixes.contains(first))
        && (9..=21).contains(&id.len())
        && id[1..]
            .bytes()
            .all(|b| b.is_ascii_uppercase() || b.is_ascii_digit())
}

fn channel_id_is_valid(id: &str) -> bool {
    id_is_valid(id, b"CGD")
}

fn user_id_is_valid(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 32
        && id
            .bytes()
            .all(|b| b.is_ascii_uppercase() || b.is_ascii_digit())
}

/// Microseconds of `1762765920.000100` or a bare `1762765920`.
fn micros_of(text: &str) -> Option<i64> {
    let (seconds, fraction) = text.split_once('.').unwrap_or((text, ""));
    if seconds.is_empty()
        || fraction.len() > 6
        || !seconds
            .bytes()
            .chain(fraction.bytes())
            .all(|b| b.is_ascii_digit())
    {
        return None;
    }
    let padded = format!("{fraction:0<6}");
    Some(seconds.parse::<i64>().ok()? * 1_000_000 + padded.parse::<i64>().ok()?)
}

fn format_ts(micros: i64) -> String {
    format!("{}.{:06}", micros / 1_000_000, micros % 1_000_000)
}

impl FakeSlackHost {
    pub fn new() -> Self {
        Self::default()
    }

    /// A host holding a fixture file's text: `{"accept_bearer": [..],
    /// "users": {id: UserSpec}, "channels": {id: ChannelSpec}}`.
    pub fn from_fixture(text: &str) -> Result<Self, String> {
        let invalid = || "connector fake: invalid Slack fixture".to_owned();
        let fixture: Fixture = serde_json::from_str(text).map_err(|_| invalid())?;
        let host = Self::new();
        host.add_tokens(&fixture.accept_bearer);
        for (id, user) in &fixture.users {
            if !host.put_user(id, user) {
                return Err(invalid());
            }
        }
        for (id, channel) in &fixture.channels {
            if !host.put_channel(id, channel) {
                return Err(invalid());
            }
        }
        Ok(host)
    }

    /// Accepts these bearer values too; none is ever removed.
    pub fn add_tokens(&self, tokens: &[String]) {
        locked(&self.state).tokens.extend(tokens.iter().cloned());
    }

    pub fn put_user(&self, id: &str, spec: &UserSpec) -> bool {
        if !user_id_is_valid(id) || !spec.fault.as_ref().is_none_or(FaultSpec::validate) {
            return false;
        }
        locked(&self.state)
            .users
            .insert(id.to_owned(), User { spec: spec.clone() });
        true
    }

    pub fn delete_user(&self, id: &str) -> bool {
        locked(&self.state).users.remove(id).is_some()
    }

    pub fn set_user_fault(&self, id: &str, fault: Option<FaultSpec>) -> bool {
        if !fault.as_ref().is_none_or(FaultSpec::validate) {
            return false;
        }
        match locked(&self.state).users.get_mut(id) {
            Some(user) => {
                user.spec.fault = fault;
                true
            }
            None => false,
        }
    }

    /// Creates the channel or replaces its attributes (and fault); messages
    /// already there stay and the spec's are added.
    pub fn put_channel(&self, id: &str, spec: &ChannelSpec) -> bool {
        if !channel_id_is_valid(id)
            || !spec.fault.as_ref().is_none_or(FaultSpec::validate)
            || spec.page_size == Some(0)
        {
            return false;
        }
        let mut state = locked(&self.state);
        let channel = state.channels.entry(id.to_owned()).or_insert(Channel {
            name: None,
            kind: spec.kind,
            bot_member: spec.bot_member,
            page_size: None,
            fault: None,
            messages: BTreeMap::new(),
        });
        channel.name = spec.name.clone();
        channel.kind = spec.kind;
        channel.bot_member = spec.bot_member;
        channel.page_size = spec.page_size;
        channel.fault = spec.fault.clone();
        for message in &spec.messages {
            let Some(ts) = message.ts.as_deref().filter(|ts| ts_is_valid(ts)) else {
                return false;
            };
            channel
                .messages
                .insert(ts.to_owned(), Message::from_spec(message));
        }
        if let Some(filler) = &spec.filler {
            let Some(start) = micros_of(&filler.start_ts).filter(|_| ts_is_valid(&filler.start_ts))
            else {
                return false;
            };
            for index in 0..filler.count {
                let ts = format_ts(start + i64::from(index) * 1_000_000);
                channel.messages.insert(
                    ts,
                    Message::from_spec(&MessageSpec {
                        user: Some(filler.user.clone()),
                        text: format!("{} {index}", filler.text),
                        thread_ts: filler.thread_ts.clone(),
                        ..MessageSpec::default()
                    }),
                );
            }
        }
        true
    }

    pub fn patch_channel(&self, id: &str, patch: &ChannelPatch) -> bool {
        match locked(&self.state).channels.get_mut(id) {
            Some(channel) => {
                if let Some(name) = &patch.name {
                    channel.name = Some(name.clone());
                }
                if let Some(kind) = patch.kind {
                    channel.kind = kind;
                }
                if let Some(member) = patch.bot_member {
                    channel.bot_member = member;
                }
                true
            }
            None => false,
        }
    }

    pub fn delete_channel(&self, id: &str) -> bool {
        locked(&self.state).channels.remove(id).is_some()
    }

    pub fn set_channel_fault(&self, id: &str, fault: Option<FaultSpec>) -> bool {
        if !fault.as_ref().is_none_or(FaultSpec::validate) {
            return false;
        }
        match locked(&self.state).channels.get_mut(id) {
            Some(channel) => {
                channel.fault = fault;
                true
            }
            None => false,
        }
    }

    /// Creates or replaces the message at `ts`.
    pub fn put_message(&self, channel: &str, ts: &str, spec: &MessageSpec) -> bool {
        if !ts_is_valid(ts)
            || spec
                .thread_ts
                .as_deref()
                .is_some_and(|root| !ts_is_valid(root))
        {
            return false;
        }
        match locked(&self.state).channels.get_mut(channel) {
            Some(channel) => {
                channel
                    .messages
                    .insert(ts.to_owned(), Message::from_spec(spec));
                true
            }
            None => false,
        }
    }

    /// Adds a message at the next free timestamp (a reply names its root in
    /// `thread_ts`) and returns it.
    pub fn add_message(&self, channel: &str, spec: &MessageSpec) -> Option<String> {
        let ts = locked(&self.state).channels.get(channel)?.next_ts();
        self.put_message(channel, &ts, spec).then_some(ts)
    }

    /// Deletes as Slack does: see the module documentation.
    pub fn delete_message(&self, channel: &str, ts: &str) -> bool {
        locked(&self.state)
            .channels
            .get_mut(channel)
            .is_some_and(|channel| channel.delete(ts))
    }

    /// Requests of `method` received, found or not.
    pub fn method_hits(&self, method: &str) -> u64 {
        locked(&self.state)
            .methods
            .get(method)
            .copied()
            .unwrap_or(0)
    }

    /// Requests of `method` that named `channel`.
    pub fn channel_hits(&self, channel: &str, method: &str) -> u64 {
        locked(&self.state)
            .per_channel
            .get(channel)
            .and_then(|methods| methods.get(method))
            .copied()
            .unwrap_or(0)
    }

    /// `users.info` requests that named `user`.
    pub fn user_hits(&self, user: &str) -> u64 {
        locked(&self.state).per_user.get(user).copied().unwrap_or(0)
    }

    /// Every request of every method.
    pub fn total_hits(&self) -> u64 {
        locked(&self.state).methods.values().sum()
    }

    /// (accepted, rejected, missing).
    pub fn auth_stats(&self) -> (u64, u64, u64) {
        let state = locked(&self.state);
        (state.auth.accepted, state.auth.rejected, state.auth.missing)
    }

    pub fn requests(&self) -> Vec<RecordedRequest> {
        locked(&self.state).requests.clone()
    }

    /// The request headers (lower-case name, value) of the latest request of
    /// `method`.
    pub fn last_request_headers(&self, method: &str) -> Vec<(String, String)> {
        locked(&self.state)
            .headers
            .get(method)
            .cloned()
            .unwrap_or_default()
    }

    /// The Web API router (the configured `api_origin` is its root).
    pub fn api_router(&self) -> Router {
        Router::new()
            .route("/api/{method}", post(call))
            .with_state(self.clone())
    }

    /// The control router, to be merged into the document source's control
    /// router.
    pub fn control_router(&self) -> Router {
        Router::new()
            .route("/__control/slack/tokens", put(control_tokens))
            .route(
                "/__control/slack/users/{user}",
                put(control_put_user).delete(control_delete_user),
            )
            .route(
                "/__control/slack/users/{user}/fault",
                put(control_user_fault).delete(control_clear_user_fault),
            )
            .route(
                "/__control/slack/channels/{channel}",
                put(control_put_channel)
                    .patch(control_patch_channel)
                    .delete(control_delete_channel),
            )
            .route(
                "/__control/slack/channels/{channel}/fault",
                put(control_channel_fault).delete(control_clear_channel_fault),
            )
            .route(
                "/__control/slack/channels/{channel}/messages",
                post(control_add_message),
            )
            .route(
                "/__control/slack/channels/{channel}/messages/{ts}",
                put(control_put_message).delete(control_delete_message),
            )
            .route("/__control/slack/hits", get(read_hits))
            .route("/__control/slack/hits/{channel}", get(read_channel_hits))
            .route("/__control/slack/requests", get(read_requests))
            .route("/__control/slack/auth", get(read_auth))
            .with_state(self.clone())
    }
}

// ── Answers ────────────────────────────────────────────────────────────────

#[derive(Serialize)]
struct Failure<'a> {
    ok: bool,
    error: &'a str,
}

#[derive(Serialize)]
struct InfoJson {
    ok: bool,
    channel: ChannelJson,
}

#[derive(Serialize)]
struct ChannelJson {
    #[serde(skip_serializing_if = "Option::is_none")]
    id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    name: Option<String>,
    is_channel: bool,
    is_group: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    is_im: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    is_mpim: Option<bool>,
    is_private: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    is_member: Option<bool>,
}

#[derive(Serialize)]
struct PageJson {
    ok: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    messages: Option<Vec<MessageJson>>,
    has_more: bool,
    response_metadata: MetaJson,
}

#[derive(Serialize)]
struct MetaJson {
    next_cursor: String,
}

#[derive(Serialize)]
struct MessageJson {
    #[serde(rename = "type")]
    kind: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    subtype: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    user: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    bot_id: Option<&'static str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    bot_profile: Option<BotJson>,
    #[serde(skip_serializing_if = "Option::is_none")]
    username: Option<String>,
    text: String,
    ts: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    thread_ts: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    reply_count: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    edited: Option<EditedJson>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    reactions: Vec<ReactionJson>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    files: Vec<FileJson>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    blocks: Vec<BlockJson>,
    team: &'static str,
}

#[derive(Serialize)]
struct BotJson {
    id: &'static str,
    name: String,
}

#[derive(Serialize)]
struct EditedJson {
    user: String,
    ts: String,
}

#[derive(Serialize)]
struct ReactionJson {
    name: String,
    count: u32,
    users: Vec<String>,
}

#[derive(Serialize)]
struct FileJson {
    id: String,
    name: String,
    mimetype: &'static str,
    url_private: String,
}

#[derive(Serialize)]
struct BlockJson {
    #[serde(rename = "type")]
    kind: &'static str,
    block_id: &'static str,
}

#[derive(Serialize)]
struct UserAnswerJson {
    ok: bool,
    user: UserJson,
}

#[derive(Serialize)]
struct UserJson {
    id: String,
    team_id: &'static str,
    name: String,
    deleted: bool,
    real_name: String,
    profile: ProfileJson,
}

#[derive(Serialize)]
struct ProfileJson {
    display_name: String,
    real_name: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    email: Option<String>,
}

fn json_response(status: StatusCode, text: String) -> Response {
    (
        status,
        [(header::CONTENT_TYPE, "application/json; charset=utf-8")],
        text,
    )
        .into_response()
}

fn failure(code: &str) -> Response {
    json_response(
        StatusCode::OK,
        serde_json::to_string(&Failure {
            ok: false,
            error: code,
        })
        .unwrap_or_default(),
    )
}

fn message_json(channel: &Channel, ts: &str, message: &Message, bad_ts: bool) -> MessageJson {
    let is_root = !message.is_reply(ts);
    let replies = if is_root {
        channel
            .messages
            .iter()
            .filter(|(other, reply)| other.as_str() != ts && reply.thread_ts.as_deref() == Some(ts))
            .count() as u32
    } else {
        0
    };
    let shown = if bad_ts {
        "not-a-ts".to_owned()
    } else {
        ts.to_owned()
    };
    let user = if message.tombstone {
        None
    } else {
        message.user.clone()
    };
    MessageJson {
        kind: "message",
        subtype: if message.tombstone {
            Some("tombstone".to_owned())
        } else {
            message.subtype.clone()
        },
        user: user.clone(),
        bot_id: message.bot_name.as_ref().map(|_| "B0FAKEBOT01"),
        bot_profile: message.bot_name.as_ref().map(|name| BotJson {
            id: "B0FAKEBOT01",
            name: name.clone(),
        }),
        username: message.username.clone(),
        text: if message.tombstone {
            "This message was deleted.".to_owned()
        } else {
            message.text.clone()
        },
        ts: shown,
        thread_ts: if replies > 0 {
            Some(ts.to_owned())
        } else {
            message.thread_ts.clone()
        },
        reply_count: (replies > 0).then_some(replies),
        edited: message.edited.then(|| EditedJson {
            user: user.unwrap_or_else(|| "U0EDITOR01".to_owned()),
            ts: ts.to_owned(),
        }),
        reactions: message
            .reactions
            .iter()
            .map(|name| ReactionJson {
                name: name.clone(),
                count: 5,
                users: (1..=5).map(|n| format!("U0REACT00{n}")).collect(),
            })
            .collect(),
        files: (0..message.files)
            .map(|n| FileJson {
                id: format!("F0FAKEFILE{n}"),
                name: format!("secret-plan-{n}.pdf"),
                mimetype: "application/pdf",
                url_private: format!("https://files.fake-workspace.slack.test/F0FAKEFILE{n}"),
            })
            .collect(),
        blocks: if message.text.is_empty() {
            Vec::new()
        } else {
            vec![BlockJson {
                kind: "rich_text",
                block_id: "b0fake",
            }]
        },
        team: "T0FAKETEAM",
    }
}

/// The page of `list` the form asks for: the cut messages, whether more
/// follow and the cursor to them.
fn paginate(
    channel: &Channel,
    form: &BTreeMap<String, String>,
    list: Vec<String>,
) -> Result<(Vec<String>, Option<String>), &'static str> {
    let offset = match form.get("cursor") {
        Some(cursor) => cursor
            .strip_prefix("cur-")
            .and_then(|digits| digits.parse::<usize>().ok())
            .ok_or("invalid_cursor")?,
        None => 0,
    };
    let limit = form
        .get("limit")
        .and_then(|limit| limit.parse::<usize>().ok())
        .unwrap_or(DEFAULT_PAGE)
        .clamp(1, MAX_PAGE);
    let size = channel.page_size.map_or(limit, |cut| cut.min(limit)).max(1);
    let end = (offset + size).min(list.len());
    let page = list.get(offset..end).unwrap_or_default().to_vec();
    let next = (end < list.len()).then(|| format!("cur-{end}"));
    Ok((page, next))
}

fn page_response(
    channel: &Channel,
    form: &BTreeMap<String, String>,
    list: Vec<String>,
    tamper: Option<Tamper>,
) -> Result<String, String> {
    let (page, next) = paginate(channel, form, list).map_err(str::to_owned)?;
    let bad_ts = tamper == Some(Tamper::BadTs);
    let messages = page
        .iter()
        .filter_map(|ts| {
            channel
                .messages
                .get(ts)
                .map(|message| message_json(channel, ts, message, bad_ts))
        })
        .collect();
    serde_json::to_string(&PageJson {
        ok: true,
        messages: (tamper != Some(Tamper::NoMessages)).then_some(messages),
        has_more: next.is_some(),
        response_metadata: MetaJson {
            next_cursor: next.unwrap_or_default(),
        },
    })
    .map_err(|_| "internal_error".to_owned())
}

/// The JSON text of a method's answer, or the error code it fails with.
fn respond(
    state: &World,
    method: &str,
    form: &BTreeMap<String, String>,
    tamper: Option<Tamper>,
) -> Result<String, String> {
    let serialize =
        |text: Result<String, serde_json::Error>| text.map_err(|_| "internal_error".to_owned());
    if method == "users.info" {
        let id = form.get("user").ok_or("user_not_found")?;
        let user = state.users.get(id).ok_or("user_not_found")?;
        return serialize(serde_json::to_string(&UserAnswerJson {
            ok: true,
            user: UserJson {
                id: id.clone(),
                team_id: "T0FAKETEAM",
                name: user.spec.name.clone(),
                deleted: user.spec.deleted,
                real_name: user.spec.real_name.clone(),
                profile: ProfileJson {
                    display_name: user.spec.display_name.clone(),
                    real_name: user.spec.real_name.clone(),
                    email: user.spec.email.clone(),
                },
            },
        }));
    }
    let id = form.get("channel").ok_or("channel_not_found")?;
    let channel = state.channels.get(id).ok_or("channel_not_found")?;
    match method {
        "conversations.info" => serialize(serde_json::to_string(&InfoJson {
            ok: true,
            channel: ChannelJson {
                id: match tamper {
                    Some(Tamper::NoChannelId) => None,
                    Some(Tamper::WrongChannelId) => Some("C0OTHERCHAN".to_owned()),
                    _ => Some(id.clone()),
                },
                name: channel.name.clone(),
                is_channel: channel.kind == ChannelKind::Public,
                is_group: matches!(channel.kind, ChannelKind::Private | ChannelKind::Mpim),
                is_im: (tamper != Some(Tamper::NoIsIm)).then_some(channel.kind == ChannelKind::Im),
                is_mpim: (tamper != Some(Tamper::NoIsMpim))
                    .then_some(channel.kind == ChannelKind::Mpim),
                is_private: channel.kind != ChannelKind::Public,
                is_member: (tamper != Some(Tamper::NoIsMember)).then_some(channel.bot_member),
            },
        })),
        "conversations.replies" => {
            if !channel.bot_member {
                return Err("not_in_channel".to_owned());
            }
            let root = form.get("ts").ok_or("thread_not_found")?;
            let message = channel.messages.get(root).ok_or("thread_not_found")?;
            let mut list = vec![root.clone()];
            if tamper == Some(Tamper::IgnoreThread) {
                list.extend(channel.messages.keys().filter(|ts| *ts != root).cloned());
            } else if !message.is_reply(root) {
                list.extend(
                    channel
                        .messages
                        .iter()
                        .filter(|(ts, reply)| {
                            ts.as_str() != root && reply.thread_ts.as_deref() == Some(root.as_str())
                        })
                        .map(|(ts, _)| ts.clone()),
                );
            }
            page_response(channel, form, list, tamper)
        }
        "conversations.history" => {
            if !channel.bot_member {
                return Err("not_in_channel".to_owned());
            }
            let inclusive = form
                .get("inclusive")
                .is_some_and(|value| value == "true" || value == "1");
            let oldest = form.get("oldest").and_then(|text| micros_of(text));
            let latest = form.get("latest").and_then(|text| micros_of(text));
            let bounded = tamper != Some(Tamper::IgnoreBounds);
            let within = |micros: i64| {
                let after =
                    oldest.is_none_or(|bound| micros > bound || (inclusive && micros == bound));
                let before =
                    latest.is_none_or(|bound| micros < bound || (inclusive && micros == bound));
                !bounded || (after && before)
            };
            let list = channel
                .messages
                .iter()
                .rev()
                .filter(|(ts, message)| {
                    (!message.is_reply(ts)
                        || message.subtype.as_deref() == Some("thread_broadcast"))
                        && micros_of(ts).is_some_and(within)
                })
                .map(|(ts, _)| ts.clone())
                .collect();
            page_response(channel, form, list, tamper)
        }
        _ => Err("unknown_method".to_owned()),
    }
}

// ── The API handler ────────────────────────────────────────────────────────

/// What the gate decided before the real answer is made.
struct Gate {
    early: Option<Response>,
    delay_ms: u64,
    tamper: Option<Tamper>,
    reflect: Option<String>,
    token: Option<String>,
}

fn presented(headers: &HeaderMap) -> Option<String> {
    let value = headers.get(header::AUTHORIZATION)?.to_str().ok()?;
    value.strip_prefix("Bearer ").map(str::to_owned)
}

fn parse_form(body: &[u8]) -> BTreeMap<String, String> {
    let Ok(text) = std::str::from_utf8(body) else {
        return BTreeMap::new();
    };
    reqwest::Url::parse(&format!("http://form.invalid/?{text}"))
        .map(|url| url.query_pairs().into_owned().collect())
        .unwrap_or_default()
}

impl FakeSlackHost {
    /// Counts and records the request, judges its authorization and applies
    /// the fault of its channel or user.
    fn gate(
        &self,
        method: &str,
        uri: &Uri,
        headers: &HeaderMap,
        form: &BTreeMap<String, String>,
    ) -> Gate {
        let mut state = locked(&self.state);
        *state.methods.entry(method.to_owned()).or_insert(0) += 1;
        if let Some(channel) = form.get("channel") {
            *state
                .per_channel
                .entry(channel.clone())
                .or_default()
                .entry(method.to_owned())
                .or_insert(0) += 1;
        }
        if method == "users.info" {
            if let Some(user) = form.get("user") {
                *state.per_user.entry(user.clone()).or_insert(0) += 1;
            }
        }
        if state.requests.len() >= RECORDED_LIMIT {
            state.requests.remove(0);
        }
        state.requests.push(RecordedRequest {
            method: method.to_owned(),
            path: uri.path().to_owned(),
            content_type: headers
                .get(header::CONTENT_TYPE)
                .and_then(|value| value.to_str().ok())
                .map(str::to_owned),
            query: uri.query().is_some(),
            channel_in_form: form.contains_key("channel"),
            ts_in_form: form.contains_key("ts"),
            cursor_in_form: form.contains_key("cursor"),
            form_keys: form.keys().cloned().collect(),
        });
        state.headers.insert(
            method.to_owned(),
            headers
                .iter()
                .map(|(name, value)| {
                    (
                        name.as_str().to_owned(),
                        String::from_utf8_lossy(value.as_bytes()).into_owned(),
                    )
                })
                .collect(),
        );
        let early = |response| Gate {
            early: Some(response),
            delay_ms: 0,
            tamper: None,
            reflect: None,
            token: None,
        };
        let content_is_form = headers
            .get(header::CONTENT_TYPE)
            .and_then(|value| value.to_str().ok())
            .is_some_and(|value| {
                value.split(';').next().is_some_and(|kind| {
                    kind.trim()
                        .eq_ignore_ascii_case("application/x-www-form-urlencoded")
                })
            });
        let token = presented(headers);
        match &token {
            None => {
                state.auth.missing += 1;
                return early(failure("not_authed"));
            }
            Some(token) if !state.tokens.contains(token) => {
                state.auth.rejected += 1;
                return early(failure("invalid_auth"));
            }
            Some(_) => state.auth.accepted += 1,
        }
        if !content_is_form {
            return early(failure("invalid_form_data"));
        }
        let fault = if method == "users.info" {
            form.get("user")
                .and_then(|id| state.users.get(id))
                .and_then(|user| user.spec.fault.clone())
        } else {
            form.get("channel")
                .and_then(|id| state.channels.get(id))
                .and_then(|channel| channel.fault.clone())
        }
        .filter(|fault| fault.methods.is_empty() || fault.methods.iter().any(|m| m == method));
        let Some(fault) = fault else {
            return Gate {
                early: None,
                delay_ms: 0,
                tamper: None,
                reflect: None,
                token,
            };
        };
        let mut response = None;
        if let Some(code) = &fault.error {
            response = Some(failure(code));
        } else if fault.status.is_some() || fault.location.is_some() {
            let status = fault
                .status
                .and_then(|status| StatusCode::from_u16(status).ok())
                .unwrap_or(StatusCode::FOUND);
            let mut faulty = json_response(status, "{\"ok\":false}".to_owned());
            if let Some(Ok(location)) = fault.location.as_deref().map(HeaderValue::from_str) {
                faulty.headers_mut().insert(header::LOCATION, location);
            }
            if status == StatusCode::TOO_MANY_REQUESTS {
                faulty
                    .headers_mut()
                    .insert(header::RETRY_AFTER, HeaderValue::from_static("30"));
            }
            response = Some(faulty);
        }
        Gate {
            early: response,
            delay_ms: fault.delay_ms,
            tamper: fault.tamper,
            reflect: fault.reflect.clone(),
            token,
        }
    }
}

fn reflect_header(response: &mut Response, value: Option<&str>) {
    if let Some(Ok(value)) = value.map(HeaderValue::from_str) {
        response
            .headers_mut()
            .insert(HeaderName::from_static("x-reflected"), value);
    }
}

/// `text` (a JSON object) with `"echo": token` added.
fn with_echo(text: String, token: &str) -> String {
    let quoted = serde_json::to_string(token).unwrap_or_default();
    match text.strip_suffix('}') {
        Some(head) => format!("{head},\"echo\":{quoted}}}"),
        None => text,
    }
}

async fn call(
    State(host): State<FakeSlackHost>,
    Path(method): Path<String>,
    uri: Uri,
    headers: HeaderMap,
    body: Bytes,
) -> Response {
    let form = parse_form(&body);
    let gate = host.gate(&method, &uri, &headers, &form);
    if gate.delay_ms > 0 {
        tokio::time::sleep(Duration::from_millis(gate.delay_ms)).await;
    }
    if let Some(mut early) = gate.early {
        reflect_header(&mut early, gate.reflect.as_deref());
        return early;
    }
    let answered = respond(&locked(&host.state), &method, &form, gate.tamper);
    let mut response = match (answered, gate.tamper) {
        (Ok(_), Some(Tamper::NotJson)) => {
            json_response(StatusCode::OK, "this is not json".to_owned())
        }
        (Ok(text), Some(Tamper::EchoAuthorization | Tamper::EchoBody)) => {
            let text = match &gate.token {
                Some(token) => with_echo(text, token),
                None => text,
            };
            json_response(StatusCode::OK, text)
        }
        (Ok(text), _) => json_response(StatusCode::OK, text),
        (Err(code), _) => failure(&code),
    };
    if gate.tamper == Some(Tamper::EchoAuthorization) {
        if let Some(Ok(value)) = gate.token.as_deref().map(HeaderValue::from_str) {
            response
                .headers_mut()
                .insert(HeaderName::from_static("x-echo-authorization"), value);
        }
    }
    reflect_header(&mut response, gate.reflect.as_deref());
    response
}

// ── Control handlers ───────────────────────────────────────────────────────

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct TokensBody {
    tokens: Vec<String>,
}

#[derive(Serialize)]
struct TsAnswer {
    ts: String,
}

#[derive(Serialize)]
struct Hits {
    total: u64,
    methods: BTreeMap<String, u64>,
    users: u64,
}

#[derive(Serialize)]
struct ChannelHits {
    methods: BTreeMap<String, u64>,
}

#[derive(Serialize)]
struct Requests {
    requests: Vec<RecordedRequest>,
}

fn status_of(done: bool) -> StatusCode {
    if done {
        StatusCode::NO_CONTENT
    } else {
        StatusCode::NOT_FOUND
    }
}

async fn control_tokens(
    State(host): State<FakeSlackHost>,
    Json(body): Json<TokensBody>,
) -> StatusCode {
    if body
        .tokens
        .iter()
        .any(|token| token.is_empty() || HeaderValue::from_str(token).is_err())
    {
        return StatusCode::BAD_REQUEST;
    }
    host.add_tokens(&body.tokens);
    StatusCode::NO_CONTENT
}

async fn control_put_user(
    State(host): State<FakeSlackHost>,
    Path(user): Path<String>,
    Json(spec): Json<UserSpec>,
) -> StatusCode {
    if host.put_user(&user, &spec) {
        StatusCode::NO_CONTENT
    } else {
        StatusCode::BAD_REQUEST
    }
}

async fn control_delete_user(
    State(host): State<FakeSlackHost>,
    Path(user): Path<String>,
) -> StatusCode {
    host.delete_user(&user);
    StatusCode::NO_CONTENT
}

async fn control_user_fault(
    State(host): State<FakeSlackHost>,
    Path(user): Path<String>,
    Json(fault): Json<FaultSpec>,
) -> StatusCode {
    if !fault.validate() {
        return StatusCode::BAD_REQUEST;
    }
    status_of(host.set_user_fault(&user, Some(fault)))
}

async fn control_clear_user_fault(
    State(host): State<FakeSlackHost>,
    Path(user): Path<String>,
) -> StatusCode {
    status_of(host.set_user_fault(&user, None))
}

async fn control_put_channel(
    State(host): State<FakeSlackHost>,
    Path(channel): Path<String>,
    Json(spec): Json<ChannelSpec>,
) -> StatusCode {
    if host.put_channel(&channel, &spec) {
        StatusCode::NO_CONTENT
    } else {
        StatusCode::BAD_REQUEST
    }
}

async fn control_patch_channel(
    State(host): State<FakeSlackHost>,
    Path(channel): Path<String>,
    Json(patch): Json<ChannelPatch>,
) -> StatusCode {
    status_of(host.patch_channel(&channel, &patch))
}

async fn control_delete_channel(
    State(host): State<FakeSlackHost>,
    Path(channel): Path<String>,
) -> StatusCode {
    status_of(host.delete_channel(&channel))
}

async fn control_channel_fault(
    State(host): State<FakeSlackHost>,
    Path(channel): Path<String>,
    Json(fault): Json<FaultSpec>,
) -> StatusCode {
    if !fault.validate() {
        return StatusCode::BAD_REQUEST;
    }
    status_of(host.set_channel_fault(&channel, Some(fault)))
}

async fn control_clear_channel_fault(
    State(host): State<FakeSlackHost>,
    Path(channel): Path<String>,
) -> StatusCode {
    status_of(host.set_channel_fault(&channel, None))
}

async fn control_put_message(
    State(host): State<FakeSlackHost>,
    Path((channel, ts)): Path<(String, String)>,
    Json(spec): Json<MessageSpec>,
) -> StatusCode {
    if spec.ts.as_deref().is_some_and(|given| given != ts) {
        return StatusCode::BAD_REQUEST;
    }
    if !ts_is_valid(&ts) {
        return StatusCode::BAD_REQUEST;
    }
    status_of(host.put_message(&channel, &ts, &spec))
}

async fn control_delete_message(
    State(host): State<FakeSlackHost>,
    Path((channel, ts)): Path<(String, String)>,
) -> StatusCode {
    status_of(host.delete_message(&channel, &ts))
}

async fn control_add_message(
    State(host): State<FakeSlackHost>,
    Path(channel): Path<String>,
    Json(spec): Json<MessageSpec>,
) -> Response {
    if spec.ts.is_some() {
        return StatusCode::BAD_REQUEST.into_response();
    }
    match host.add_message(&channel, &spec) {
        Some(ts) => Json(TsAnswer { ts }).into_response(),
        None => StatusCode::NOT_FOUND.into_response(),
    }
}

async fn read_hits(State(host): State<FakeSlackHost>) -> Json<Hits> {
    let state = locked(&host.state);
    Json(Hits {
        total: state.methods.values().sum(),
        users: state.methods.get("users.info").copied().unwrap_or(0),
        methods: state.methods.clone(),
    })
}

async fn read_channel_hits(
    State(host): State<FakeSlackHost>,
    Path(channel): Path<String>,
) -> Json<ChannelHits> {
    Json(ChannelHits {
        methods: locked(&host.state)
            .per_channel
            .get(&channel)
            .cloned()
            .unwrap_or_default(),
    })
}

async fn read_requests(State(host): State<FakeSlackHost>) -> Json<Requests> {
    Json(Requests {
        requests: host.requests(),
    })
}

async fn read_auth(State(host): State<FakeSlackHost>) -> Json<AuthStats> {
    let (accepted, rejected, missing) = host.auth_stats();
    Json(AuthStats {
        accepted,
        rejected,
        missing,
    })
}
