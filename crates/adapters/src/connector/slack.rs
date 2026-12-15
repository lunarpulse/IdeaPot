// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! The guarded Slack fetcher behind `ConnectorFetchPort::fetch_conversation`.
//!
//! One import is a short sequence of form-encoded `POST {api_origin}/api/{method}`
//! calls, the method one of exactly four: `conversations.info` first (what the
//! channel is and whether the bot belongs to it), then `conversations.replies`
//! (a thread: its first message and every reply) or `conversations.history`
//! (a window: the top-level messages between two instants, replies not
//! fetched), then one `users.info` per distinct person named. The channel id,
//! timestamps and cursors travel in the form body, never in the address.
//!
//! All of it runs in one `conversation.timeout_ms` deadline over at most
//! `conversation.max_requests` requests. Every response is bounded by
//! `conversation.max_response_bytes` while it is read, never after it is
//! buffered. More messages than `max_messages` or more characters than
//! `max_chars` is `TooLarge`: nothing is cut off.
//!
//! The client is the connectors' guarded one (guard resolver and the
//! connection's network policy, no proxy, no compression) and follows no
//! redirect: a 3xx is an invalid response. The bot token is sent as a
//! sensitive `Authorization` header to the connection's API only, never over
//! `http` unless the connection allows it. The credential and every earlier
//! one (`forbidden`) are looked for in the headers and the body of every
//! response, and in the text read out of it.
//!
//! Answers are read into structs holding only the fields used; reactions,
//! file contents, blocks, profiles' e-mail and the rest have no field to land
//! in. A person is shown by display name, real name or account name, in that
//! order, from a map that lives for this import only; a lookup the provider
//! refuses is `Unknown member`. Slack's `<@U…>`, `<#C…>`, `<!…>` and link
//! notation is resolved to plain text and `&amp;` `&lt;` `&gt;` are restored;
//! everything else in a message is left exactly as written. No provider user,
//! bot, team or cursor value leaves this module, and nothing here logs.
//!
//! Failures are closed values: no status, header, error code or body text
//! leaves this module.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;
use std::time::Duration;

use ideapot_application::connectors_config::{ConnectorsConfig, NetworkPolicy, SlackConnection};
use ideapot_application::input_budget::ConversationBudget;
use ideapot_application::{
    ConnectorIssue, ConnectorSecret, ConversationFetchOutcome, ConversationFetchRequest,
    ConversationScope, FetchedConversation, FetchedMessage, SourceBoundary, SpeakerName,
};
use reqwest::header::{HeaderMap, AUTHORIZATION, CONTENT_ENCODING};
use reqwest::{Client, StatusCode, Url};
use serde::de::{DeserializeOwned, IgnoredAny};
use serde::Deserialize;

use super::auth;
use super::web::{build_client, malformed_head, refused_by_guard, Guard, NameLookup, SystemLookup};

/// The most messages Slack is asked for in one page.
const PAGE_LIMIT: u32 = 200;
/// Longest user or channel id the provider may name.
const MAX_ID_BYTES: usize = 32;

/// Why an import stopped before it produced a conversation.
enum Stop {
    Refused,
    /// The thread asked for starts with a reply, not its first message.
    Reply,
    Failed(ConnectorIssue),
}

impl From<ConnectorIssue> for Stop {
    fn from(issue: ConnectorIssue) -> Self {
        Self::Failed(issue)
    }
}

fn invalid() -> Stop {
    Stop::Failed(ConnectorIssue::InvalidResponse)
}

/// Reads conversations for the configured Slack connections.
pub struct SlackFetcher {
    config: ConnectorsConfig,
    clients: BTreeMap<String, Client>,
}

impl SlackFetcher {
    /// One guarded client per configured Slack connection.
    pub fn new(config: ConnectorsConfig) -> Result<Self, String> {
        Self::build(config, Arc::new(SystemLookup), Guard::operational)
    }

    fn build(
        config: ConnectorsConfig,
        names: Arc<dyn NameLookup>,
        guard: impl Fn(NetworkPolicy) -> Guard,
    ) -> Result<Self, String> {
        let mut clients = BTreeMap::new();
        for connection in config.slack_connections() {
            let guard = guard(connection.network);
            clients.insert(
                connection.id.clone(),
                build_client(guard, names.clone(), "application/json")?,
            );
        }
        Ok(Self { config, clients })
    }

    /// Reads one thread or window. A request that is not inside the
    /// operator's configuration and the topic's channel grants is refused
    /// before any request.
    pub async fn fetch(&self, request: ConversationFetchRequest<'_>) -> ConversationFetchOutcome {
        let Some(client) = self.clients.get(&request.connection.id) else {
            return ConversationFetchOutcome::Refused;
        };
        // The connection must be the configured one: a look-alike value is
        // refused, never trusted.
        if self.config.slack(&request.connection.id) != Some(request.connection) {
            return ConversationFetchOutcome::Refused;
        }
        if !request.scope.is_valid()
            || !request
                .permitted
                .permits(&request.connection.id, request.scope.channel())
        {
            return ConversationFetchOutcome::Refused;
        }
        let limit = Duration::from_millis(request.budget.timeout_ms);
        match tokio::time::timeout(limit, run(client, request)).await {
            Ok(Ok(conversation)) => ConversationFetchOutcome::Fetched(conversation),
            Ok(Err(Stop::Refused)) => ConversationFetchOutcome::Refused,
            Ok(Err(Stop::Reply)) => ConversationFetchOutcome::NotFirstMessage,
            Ok(Err(Stop::Failed(issue))) => ConversationFetchOutcome::Failed(issue),
            Err(_) => ConversationFetchOutcome::Failed(ConnectorIssue::TimedOut),
        }
    }
}

/// One import's way of asking: the client, what every response is judged
/// against, what is left of the request budget and the people met so far.
struct Reader<'a> {
    client: &'a Client,
    connection: &'a SlackConnection,
    credential: Option<&'a ConnectorSecret>,
    /// Every credential the fetch has read: none may come back in any
    /// response header, body or text.
    forbidden: &'a [&'a ConnectorSecret],
    /// The most bytes of one response read.
    limit: u64,
    requests_left: u32,
    /// Provider user id → shown name (`None`: the provider would not say).
    /// Dropped with the reader: nothing outlives the import.
    users: BTreeMap<String, Option<String>>,
}

/// What every record of a read must belong to.
#[derive(Clone, Copy)]
enum Within<'a> {
    /// The thread whose first message has this timestamp.
    Thread(&'a str),
    /// The instants of a window, both bounds included, as microseconds.
    Window { from: i64, to: i64 },
}

async fn run(
    client: &Client,
    request: ConversationFetchRequest<'_>,
) -> Result<FetchedConversation, Stop> {
    let ConversationFetchRequest {
        connection,
        scope,
        budget,
        credential,
        forbidden,
        ..
    } = request;
    let mut reader = Reader {
        client,
        connection,
        credential,
        forbidden,
        limit: budget.max_response_bytes,
        requests_left: budget.max_requests,
        users: BTreeMap::new(),
    };
    let channel = scope.channel();

    let body = reader
        .call("conversations.info", &[("channel", channel)])
        .await?;
    let info = answer::<InfoAnswer>(&body)?.channel;
    // A positive identification: the answer names this very channel and
    // says outright what it is and whether the bot belongs to it. A field
    // that is left out is an answer that cannot be understood, never a "no"
    // (which would record a loss of access).
    if info.id.as_deref() != Some(channel) {
        return Err(invalid());
    }
    let (Some(is_im), Some(is_mpim)) = (info.is_im, info.is_mpim) else {
        return Err(invalid());
    };
    // A direct conversation is never read further.
    if is_im || is_mpim {
        return Err(ConnectorIssue::DirectConversation.into());
    }
    // The operator's invitation is the first of two decisions: the bot reads
    // only channels it was added to, public ones included.
    let Some(is_member) = info.is_member else {
        return Err(invalid());
    };
    if !is_member {
        return Err(ConnectorIssue::AccessDenied.into());
    }
    let boundary = match info.is_private {
        Some(true) => SourceBoundary::PrivateChannel,
        Some(false) => SourceBoundary::PublicChannel,
        None => return Err(invalid()),
    };
    let channel_name = info
        .name
        .filter(|name| !name.trim().is_empty())
        .ok_or_else(invalid)?;
    if reader.carries(&channel_name) {
        return Err(invalid());
    }

    let page_limit = budget
        .max_messages
        .saturating_add(1)
        .min(PAGE_LIMIT)
        .to_string();
    let (raw, thread) = match scope {
        ConversationScope::Thread { root, .. } => {
            let raw = reader
                .pages(
                    "conversations.replies",
                    &[("channel", channel), ("ts", root.as_str())],
                    &page_limit,
                    Within::Thread(root),
                    budget.max_messages,
                )
                .await?;
            let first = raw.first().ok_or_else(invalid)?;
            if first.ts != *root {
                return Err(invalid());
            }
            // A reply is not a thread's first message: its link names no
            // thread of its own. That is a link to correct, not a failed read.
            if first.thread_ts.as_deref().is_some_and(|ts| ts != *root) {
                return Err(Stop::Reply);
            }
            (raw, true)
        }
        ConversationScope::Window {
            from_micros,
            to_micros,
            ..
        } => {
            let oldest = format_ts(*from_micros);
            let latest = format_ts(*to_micros);
            let raw = reader
                .pages(
                    "conversations.history",
                    &[
                        ("channel", channel),
                        ("oldest", oldest.as_str()),
                        ("latest", latest.as_str()),
                        ("inclusive", "true"),
                    ],
                    &page_limit,
                    Within::Window {
                        from: *from_micros,
                        to: *to_micros,
                    },
                    budget.max_messages,
                )
                .await?;
            (raw, false)
        }
    };

    let (kept, omitted) = sort_and_split(raw)?;
    reader.meet(&kept).await?;
    let messages = reader.messages(channel, &kept, thread, budget)?;
    Ok(FetchedConversation {
        channel_name,
        boundary,
        messages,
        system_messages_omitted: omitted,
    })
}

#[derive(Deserialize)]
struct Envelope {
    ok: bool,
    #[serde(default)]
    error: Option<String>,
}

/// The typed answer of a method, or the closed issue its `ok: false` code
/// stands for. The code itself is read here and kept nowhere.
fn answer<T: DeserializeOwned>(body: &[u8]) -> Result<T, Stop> {
    let envelope: Envelope = serde_json::from_slice(body).map_err(|_| invalid())?;
    if !envelope.ok {
        return Err(code_issue(envelope.error.as_deref()).into());
    }
    serde_json::from_slice(body).map_err(|_| invalid())
}

/// The 11.2 table's Slack row for an `ok: false` code; a code outside it is
/// an answer that cannot be understood.
fn code_issue(code: Option<&str>) -> ConnectorIssue {
    match code {
        Some(
            "invalid_auth" | "not_authed" | "account_inactive" | "token_revoked" | "token_expired"
            | "missing_scope" | "not_in_channel" | "no_permission" | "access_denied"
            | "ekm_access_denied",
        ) => ConnectorIssue::AccessDenied,
        Some("channel_not_found" | "thread_not_found" | "message_not_found") => {
            ConnectorIssue::NotFound
        }
        Some("ratelimited") => ConnectorIssue::RateLimited,
        Some("fatal_error" | "internal_error" | "service_unavailable" | "request_timeout") => {
            ConnectorIssue::ProviderError
        }
        _ => ConnectorIssue::InvalidResponse,
    }
}

/// The 11.2 status table: a 3xx is never followed (the host would choose
/// where the bot token goes next), and a 2xx that is not a 200 cannot be read.
fn status_issue(status: StatusCode) -> ConnectorIssue {
    match status {
        status if status.is_redirection() => ConnectorIssue::InvalidResponse,
        StatusCode::UNAUTHORIZED | StatusCode::FORBIDDEN => ConnectorIssue::AccessDenied,
        StatusCode::NOT_FOUND | StatusCode::GONE => ConnectorIssue::NotFound,
        StatusCode::TOO_MANY_REQUESTS => ConnectorIssue::RateLimited,
        status if status.is_success() => ConnectorIssue::InvalidResponse,
        _ => ConnectorIssue::ProviderError,
    }
}

impl Reader<'_> {
    /// The credential in use and every earlier one.
    fn secrets(&self) -> impl Iterator<Item = &ConnectorSecret> {
        self.credential
            .into_iter()
            .chain(self.forbidden.iter().copied())
    }

    fn carries_bytes(&self, bytes: &[u8]) -> bool {
        self.secrets().any(|secret| secret.appears_in(bytes))
    }

    /// Whether `text` carries a credential in any of its forms.
    fn carries(&self, text: &str) -> bool {
        self.secrets()
            .any(|secret| secret.appears_in(text.as_bytes()) || secret.appears_in_field(text))
    }

    /// The body of a 200 answer within the limit.
    async fn call(&mut self, method: &'static str, form: &[(&str, &str)]) -> Result<Vec<u8>, Stop> {
        if self.requests_left == 0 {
            return Err(ConnectorIssue::TooLarge.into());
        }
        self.requests_left -= 1;
        let url = Url::parse(&format!(
            "{}/api/{method}",
            self.connection.api_origin.as_str()
        ))
        .map_err(|_| Stop::Refused)?;
        let plain_http = url.scheme() == "http";
        let mut builder = self.client.post(url).form(form);
        if let Some(secret) = self.credential {
            if plain_http && !self.connection.allow_http_credentials {
                return Err(Stop::Refused);
            }
            let header = auth::bearer(secret).ok_or(ConnectorIssue::CredentialsMissing)?;
            builder = builder.header(AUTHORIZATION, header);
        }
        let mut response = match builder.send().await {
            Ok(response) => response,
            Err(error) if refused_by_guard(&error) => return Err(Stop::Refused),
            Err(error) if error.is_timeout() => return Err(ConnectorIssue::TimedOut.into()),
            Err(error) if malformed_head(&error) => return Err(invalid()),
            Err(_) => return Err(ConnectorIssue::ProviderError.into()),
        };
        let status = response.status();
        // What the host sends back is judged before what it says: a
        // credential reflected in any answer, whatever its status, is an
        // answer that cannot be trusted.
        let answered = status == StatusCode::OK;
        if (answered && encoded(response.headers()))
            || self
                .secrets()
                .any(|secret| echoed_in(secret, response.headers()))
        {
            return Err(invalid());
        }
        // Declared size first: nothing is read for an answer that announces
        // more than the budget allows.
        if answered
            && response
                .content_length()
                .is_some_and(|length| length > self.limit)
        {
            return Err(ConnectorIssue::TooLarge.into());
        }
        let mut body: Vec<u8> = Vec::new();
        loop {
            match response.chunk().await {
                Ok(Some(chunk)) => {
                    if (body.len() as u64).saturating_add(chunk.len() as u64) > self.limit {
                        if answered {
                            return Err(ConnectorIssue::TooLarge.into());
                        }
                        // An error page is never kept: its status is the
                        // answer, and only what fits is looked at.
                        break;
                    }
                    body.extend_from_slice(&chunk);
                }
                Ok(None) => break,
                Err(error) if error.is_timeout() => return Err(ConnectorIssue::TimedOut.into()),
                // The head arrived and the body broke: a truncated answer,
                // not an unreachable host.
                Err(_) if answered => return Err(invalid()),
                Err(_) => break,
            }
        }
        if self.carries_bytes(&body) {
            return Err(invalid());
        }
        if !answered {
            return Err(status_issue(status).into());
        }
        Ok(body)
    }

    /// Every message of a paged method that belongs to what was asked for,
    /// following cursors within the request budget. Every distinct record
    /// kept counts toward `max_messages` (system messages included), and
    /// more than that stops the read. A record outside the asked range, or
    /// not part of the asked thread, is an answer that cannot be trusted.
    async fn pages(
        &mut self,
        method: &'static str,
        fixed: &[(&str, &str)],
        limit: &str,
        within: Within<'_>,
        max_messages: u32,
    ) -> Result<Vec<RawMessage>, Stop> {
        let mut messages: Vec<RawMessage> = Vec::new();
        let mut seen: BTreeSet<String> = BTreeSet::new();
        let mut counted = 0u32;
        let mut cursor: Option<String> = None;
        loop {
            let mut form: Vec<(&str, &str)> = fixed.to_vec();
            form.push(("limit", limit));
            if let Some(cursor) = &cursor {
                form.push(("cursor", cursor.as_str()));
            }
            let body = self.call(method, &form).await?;
            let page: Page = answer(&body)?;
            for message in page.messages {
                // A host that repeats a message on a later page adds nothing.
                if !seen.insert(message.ts.clone()) {
                    continue;
                }
                let micros = parse_ts(&message.ts).ok_or_else(invalid)?;
                match within {
                    Within::Thread(root) => {
                        if message.ts != root && message.thread_ts.as_deref() != Some(root) {
                            return Err(invalid());
                        }
                    }
                    Within::Window { from, to } => {
                        // A reply broadcast to the channel belongs to its
                        // thread, which a window does not read: its author
                        // is never looked up and nothing of it is kept.
                        if message
                            .thread_ts
                            .as_deref()
                            .is_some_and(|ts| ts != message.ts)
                        {
                            continue;
                        }
                        if micros < from || micros > to {
                            return Err(invalid());
                        }
                    }
                }
                counted = counted.saturating_add(1);
                if counted > max_messages {
                    return Err(ConnectorIssue::TooLarge.into());
                }
                messages.push(message);
            }
            if !page.has_more {
                return Ok(messages);
            }
            cursor = Some(
                page.response_metadata
                    .and_then(|meta| meta.next_cursor)
                    .filter(|next| !next.is_empty())
                    .ok_or_else(invalid)?,
            );
        }
    }

    /// Looks up every person the messages name, once each: authors first,
    /// then mentions, in message order. The lookups needed are counted as
    /// the people are found: more than the request budget has left is
    /// `TooLarge` before the first one is made.
    async fn meet(&mut self, kept: &[Kept]) -> Result<(), Stop> {
        fn want<'a>(
            wanted: &mut Vec<&'a str>,
            known: &mut BTreeSet<&'a str>,
            allowed: usize,
            id: &'a str,
        ) -> Result<(), Stop> {
            if known.insert(id) {
                if wanted.len() >= allowed {
                    return Err(ConnectorIssue::TooLarge.into());
                }
                wanted.push(id);
            }
            Ok(())
        }
        let allowed = self.requests_left as usize;
        let mut wanted: Vec<&str> = Vec::new();
        let mut known: BTreeSet<&str> = BTreeSet::new();
        for message in kept.iter().filter(|kept| !kept.deleted) {
            if !is_app(&message.raw) {
                if let Some(id) = message.raw.user.as_deref() {
                    if !id_is_valid(id) {
                        return Err(invalid());
                    }
                    want(&mut wanted, &mut known, allowed, id)?;
                }
            }
        }
        for message in kept.iter().filter(|kept| !kept.deleted) {
            let text = message.raw.text.as_deref().unwrap_or_default();
            for id in mention_ids(text).map_err(|()| invalid())? {
                want(&mut wanted, &mut known, allowed, id)?;
            }
        }
        for id in wanted {
            self.name_of(id).await?;
        }
        Ok(())
    }

    /// The shown name of one person, asked of the provider the first time.
    /// A refusal of this person (unknown, not visible to the bot) is
    /// "unknown"; a transient failure fails the import, because a name that
    /// flickers would read as an edit.
    async fn name_of(&mut self, id: &str) -> Result<(), Stop> {
        if self.users.contains_key(id) {
            return Ok(());
        }
        let name = match self.call("users.info", &[("user", id)]).await {
            Ok(body) => {
                let envelope: Envelope = serde_json::from_slice(&body).map_err(|_| invalid())?;
                if envelope.ok {
                    let user: UserAnswer = serde_json::from_slice(&body).map_err(|_| invalid())?;
                    user.user.shown_name(id)
                } else {
                    match code_issue(envelope.error.as_deref()) {
                        ConnectorIssue::RateLimited | ConnectorIssue::ProviderError => {
                            return Err(code_issue(envelope.error.as_deref()).into())
                        }
                        _ => None,
                    }
                }
            }
            Err(Stop::Failed(ConnectorIssue::AccessDenied | ConnectorIssue::NotFound)) => None,
            Err(stop) => return Err(stop),
        };
        if name.as_deref().is_some_and(|name| self.carries(name)) {
            return Err(invalid());
        }
        self.users.insert(id.to_owned(), name);
        Ok(())
    }

    fn shown(&self, id: &str) -> Option<&str> {
        self.users.get(id).and_then(|name| name.as_deref())
    }

    /// The port's messages, oldest first, with provider ids resolved away.
    /// The permalink is assembled from the connection's workspace address;
    /// the text is checked against the credentials once more because a body
    /// may spell a value the raw bytes do not (JSON escapes).
    fn messages(
        &self,
        channel: &str,
        kept: &[Kept],
        thread: bool,
        budget: &ConversationBudget,
    ) -> Result<Vec<FetchedMessage>, Stop> {
        let mut chars = 0u64;
        let mut out = Vec::with_capacity(kept.len());
        for message in kept {
            let raw = &message.raw;
            let speaker = if message.deleted {
                SpeakerName::Unknown
            } else if is_app(raw) {
                match app_name(raw) {
                    Some(name) if self.carries(name) => return Err(invalid()),
                    Some(name) => SpeakerName::App(name.to_owned()),
                    None => SpeakerName::Unknown,
                }
            } else {
                raw.user
                    .as_deref()
                    .and_then(|id| self.shown(id))
                    .map_or(SpeakerName::Unknown, |name| {
                        SpeakerName::Member(name.to_owned())
                    })
            };
            let shown = match &speaker {
                SpeakerName::Member(name) | SpeakerName::App(name) => name.chars().count(),
                SpeakerName::Unknown => 0,
            };
            chars = chars.saturating_add(shown as u64);
            if chars > budget.max_chars {
                return Err(ConnectorIssue::TooLarge.into());
            }
            let text = if message.deleted {
                String::new()
            } else {
                resolve(
                    raw.text.as_deref().unwrap_or_default(),
                    budget.max_chars - chars,
                    |id| self.shown(id),
                )?
            };
            if self.carries(&text) {
                return Err(invalid());
            }
            chars = chars.saturating_add(text.chars().count() as u64);
            // A thread timestamp that is not a timestamp is not an answer.
            let root = match raw.thread_ts.as_deref() {
                Some(ts) if ts != raw.ts => {
                    parse_ts(ts).ok_or_else(invalid)?;
                    Some(ts)
                }
                _ => None,
            };
            out.push(FetchedMessage {
                speaker,
                posted_at_micros: message.micros,
                permalink: permalink(self.connection, channel, &raw.ts, root),
                text,
                edited: raw.edited.is_some(),
                deleted: message.deleted,
                // A thread's own replies are all in the import; only a window
                // leaves them out and must say how many.
                reply_count: if thread {
                    0
                } else {
                    raw.reply_count.unwrap_or(0)
                },
                files: raw.files.as_ref().map_or(0, |files| files.len() as u32),
            });
        }
        Ok(out)
    }
}

/// `{workspace}/archives/{channel}/p{ts digits}`; a reply also names its
/// thread. Display only: the address is never requested.
fn permalink(
    connection: &SlackConnection,
    channel: &str,
    ts: &str,
    thread_ts: Option<&str>,
) -> String {
    let digits: String = ts.chars().filter(|c| *c != '.').collect();
    let mut link = format!(
        "{}/archives/{channel}/p{digits}",
        connection.workspace_url.as_str()
    );
    if let Some(root) = thread_ts {
        link.push_str(&format!("?thread_ts={root}&cid={channel}"));
    }
    link
}

/// Whether any response header carries the secret in any of its forms.
fn echoed_in(secret: &ConnectorSecret, headers: &HeaderMap) -> bool {
    headers.values().any(|value| {
        secret.appears_in(value.as_bytes())
            || std::str::from_utf8(value.as_bytes()).is_ok_and(|text| secret.appears_in_field(text))
    })
}

/// Every `Content-Encoding` value must be `identity`: nothing is decoded.
fn encoded(headers: &HeaderMap) -> bool {
    headers.get_all(CONTENT_ENCODING).iter().any(|value| {
        value
            .to_str()
            .map_or(true, |text| !text.trim().eq_ignore_ascii_case("identity"))
    })
}

// ── Answers ────────────────────────────────────────────────────────────────

#[derive(Deserialize)]
struct InfoAnswer {
    channel: ChannelInfo,
}

/// Every field of the identification is optional on the wire: a field that
/// is left out is judged by the import, never read as a "no".
#[derive(Deserialize)]
struct ChannelInfo {
    #[serde(default)]
    id: Option<String>,
    #[serde(default)]
    name: Option<String>,
    #[serde(default)]
    is_im: Option<bool>,
    #[serde(default)]
    is_mpim: Option<bool>,
    #[serde(default)]
    is_private: Option<bool>,
    #[serde(default)]
    is_member: Option<bool>,
}

#[derive(Deserialize)]
struct Page {
    messages: Vec<RawMessage>,
    #[serde(default)]
    has_more: bool,
    #[serde(default)]
    response_metadata: Option<PageMeta>,
}

#[derive(Deserialize)]
struct PageMeta {
    #[serde(default)]
    next_cursor: Option<String>,
}

/// A message as far as the import reads it: no reactions, no file contents,
/// no blocks, no team or app ids.
#[derive(Deserialize)]
struct RawMessage {
    #[serde(default)]
    subtype: Option<String>,
    #[serde(default)]
    user: Option<String>,
    #[serde(default)]
    bot_profile: Option<BotProfile>,
    #[serde(default)]
    username: Option<String>,
    #[serde(default)]
    text: Option<String>,
    ts: String,
    #[serde(default)]
    thread_ts: Option<String>,
    #[serde(default)]
    reply_count: Option<u32>,
    #[serde(default)]
    edited: Option<IgnoredAny>,
    /// Only how many files, never what they are.
    #[serde(default)]
    files: Option<Vec<IgnoredAny>>,
}

#[derive(Deserialize)]
struct BotProfile {
    #[serde(default)]
    name: Option<String>,
}

#[derive(Deserialize)]
struct UserAnswer {
    user: UserRecord,
}

#[derive(Deserialize)]
struct UserRecord {
    #[serde(default)]
    name: Option<String>,
    #[serde(default)]
    profile: Option<Profile>,
}

/// The two names of a profile; its e-mail, phone and picture have no field.
#[derive(Deserialize)]
struct Profile {
    #[serde(default)]
    display_name: Option<String>,
    #[serde(default)]
    real_name: Option<String>,
}

impl UserRecord {
    /// Display name, then real name, then account name; the first that is
    /// usable (see [`usable_name`]) for the person `id`.
    fn shown_name(self, id: &str) -> Option<String> {
        let (display, real) = self.profile.map_or((None, None), |profile| {
            (profile.display_name, profile.real_name)
        });
        [display, real, self.name]
            .into_iter()
            .flatten()
            .map(|name| name.trim().to_owned())
            .find(|name| usable_name(name, id))
    }
}

// ── Messages ───────────────────────────────────────────────────────────────

/// An included message with its instant: a tombstone is `deleted`.
struct Kept {
    micros: i64,
    deleted: bool,
    raw: RawMessage,
}

/// `Some(deleted)` for the message kinds that are part of a conversation:
/// plain, thread broadcast, app, `/me`, file share and tombstone. Anything
/// else (joins, topic changes, pins …) is a system message.
fn included(message: &RawMessage) -> Option<bool> {
    match message.subtype.as_deref() {
        None | Some("thread_broadcast" | "bot_message" | "me_message" | "file_share") => {
            Some(false)
        }
        Some("tombstone") => Some(true),
        Some(_) => None,
    }
}

/// Oldest first by the timestamp read as integers, and the count of system
/// messages that are left out.
fn sort_and_split(raw: Vec<RawMessage>) -> Result<(Vec<Kept>, u32), Stop> {
    let mut timed = Vec::with_capacity(raw.len());
    for message in raw {
        let micros = parse_ts(&message.ts).ok_or_else(invalid)?;
        timed.push((micros, message));
    }
    timed.sort_by_key(|(micros, _)| *micros);
    let mut omitted = 0u32;
    let mut kept = Vec::with_capacity(timed.len());
    for (micros, raw) in timed {
        match included(&raw) {
            Some(deleted) => kept.push(Kept {
                micros,
                deleted,
                raw,
            }),
            None => omitted = omitted.saturating_add(1),
        }
    }
    Ok((kept, omitted))
}

fn is_app(message: &RawMessage) -> bool {
    message.bot_profile.is_some()
        || message.subtype.as_deref() == Some("bot_message")
        || (message.user.is_none() && message.username.is_some())
}

fn app_name(message: &RawMessage) -> Option<&str> {
    message
        .bot_profile
        .as_ref()
        .and_then(|profile| profile.name.as_deref())
        .into_iter()
        .chain(message.username.as_deref())
        .map(str::trim)
        .find(|name| usable_name(name, ""))
}

/// Whether `name` may be shown for a person or an app: not blank, not the
/// provider id that was asked for, nothing shaped like a provider id and
/// nothing shaped like an e-mail address. Such a name only repeats what the
/// provider uses to identify someone.
fn usable_name(name: &str, requested: &str) -> bool {
    // Provider ids are nine or more capitals and digits (`U0…`, `W0…`, `B0…`).
    let id_shaped = name.len() >= 9 && id_is_valid(name);
    let address_shaped = name.split_once('@').is_some_and(|(local, domain)| {
        !local.is_empty()
            && domain.contains('.')
            && domain.split('.').all(|label| !label.is_empty())
            && !name.contains(char::is_whitespace)
    });
    !name.is_empty() && name != requested && !id_shaped && !address_shaped
}

fn id_is_valid(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= MAX_ID_BYTES
        && id
            .bytes()
            .all(|byte| byte.is_ascii_uppercase() || byte.is_ascii_digit())
}

/// `\d{10}\.\d{6}` read as integers: microseconds since the epoch.
fn parse_ts(ts: &str) -> Option<i64> {
    let (seconds, fraction) = ts.split_once('.')?;
    if seconds.len() != 10
        || fraction.len() != 6
        || !seconds
            .bytes()
            .chain(fraction.bytes())
            .all(|b| b.is_ascii_digit())
    {
        return None;
    }
    let seconds: i64 = seconds.parse().ok()?;
    let fraction: i64 = fraction.parse().ok()?;
    Some(seconds * 1_000_000 + fraction)
}

fn format_ts(micros: i64) -> String {
    format!(
        "{}.{:06}",
        micros.div_euclid(1_000_000),
        micros.rem_euclid(1_000_000)
    )
}

// ── Slack notation ─────────────────────────────────────────────────────────

enum Piece<'a> {
    Plain(&'a str),
    /// What is between `<` and `>`.
    Token(&'a str),
}

/// Splits a message at its `<…>` tokens. Slack escapes a person's own `<` as
/// `&lt;`, so a `<` that opens a mention, channel or special mention and
/// never closes is not Slack's notation: the answer is refused.
fn pieces(text: &str) -> Result<Vec<Piece<'_>>, ()> {
    let mut out = Vec::new();
    let mut rest = text;
    while let Some(open) = rest.find('<') {
        if open > 0 {
            out.push(Piece::Plain(&rest[..open]));
        }
        let after = &rest[open + 1..];
        match after.find('>') {
            Some(close) => {
                out.push(Piece::Token(&after[..close]));
                rest = &after[close + 1..];
            }
            None if after.starts_with(['@', '#', '!']) => return Err(()),
            None => {
                out.push(Piece::Plain(&rest[open..]));
                return Ok(out);
            }
        }
    }
    if !rest.is_empty() {
        out.push(Piece::Plain(rest));
    }
    Ok(out)
}

/// The user ids a text mentions, in order of appearance.
fn mention_ids(text: &str) -> Result<Vec<&str>, ()> {
    let mut ids = Vec::new();
    for piece in pieces(text)? {
        if let Piece::Token(inner) = piece {
            if let Some(mention) = inner.strip_prefix('@') {
                let id = mention.split('|').next().unwrap_or_default();
                if !id_is_valid(id) {
                    return Err(());
                }
                ids.push(id);
            }
        }
    }
    Ok(ids)
}

/// Why a text is not turned into plain text.
#[derive(Debug, PartialEq, Eq)]
enum Refusal {
    /// A token the table does not cover, or notation left unresolved.
    Unreadable,
    /// More characters than the transcript has left.
    TooLarge,
}

impl From<Refusal> for Stop {
    fn from(refusal: Refusal) -> Self {
        match refusal {
            Refusal::Unreadable => invalid(),
            Refusal::TooLarge => Self::Failed(ConnectorIssue::TooLarge),
        }
    }
}

/// Plain text being built within what is left of the transcript's character
/// budget: every piece is counted before it is appended, so a name repeated
/// by many mentions is stopped as soon as the budget is spent.
struct Out {
    text: String,
    left: u64,
}

impl Out {
    fn push_str(&mut self, text: &str) -> Result<(), Refusal> {
        self.left = self
            .left
            .checked_sub(text.chars().count() as u64)
            .ok_or(Refusal::TooLarge)?;
        self.text.push_str(text);
        Ok(())
    }

    fn push(&mut self, c: char) -> Result<(), Refusal> {
        self.left = self.left.checked_sub(1).ok_or(Refusal::TooLarge)?;
        self.text.push(c);
        Ok(())
    }
}

/// `&amp;`, `&lt;` and `&gt;` restored, in one left-to-right pass so that
/// `&amp;lt;` becomes `&lt;` and no more.
fn unescape(text: &str, out: &mut Out) -> Result<(), Refusal> {
    let mut rest = text;
    while let Some(at) = rest.find('&') {
        out.push_str(&rest[..at])?;
        let tail = &rest[at..];
        if let Some(after) = tail.strip_prefix("&amp;") {
            out.push('&')?;
            rest = after;
        } else if let Some(after) = tail.strip_prefix("&lt;") {
            out.push('<')?;
            rest = after;
        } else if let Some(after) = tail.strip_prefix("&gt;") {
            out.push('>')?;
            rest = after;
        } else {
            out.push('&')?;
            rest = &tail[1..];
        }
    }
    out.push_str(rest)
}

fn looks_like_url(text: &str) -> bool {
    text.split_once(':').is_some_and(|(scheme, rest)| {
        !scheme.is_empty()
            && !rest.is_empty()
            && scheme
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'+' | b'-' | b'.'))
            && !text.contains(char::is_whitespace)
    })
}

/// Slack's notation as plain text within `left` characters; the rest of the
/// message untouched. A token the table does not cover (`<!unknown>`, an
/// invalid id) is an answer that cannot be understood, and so is notation
/// that only appears once the entities are restored: no id may reach the
/// returned text.
fn resolve<'a>(
    text: &str,
    left: u64,
    shown: impl Fn(&str) -> Option<&'a str>,
) -> Result<String, Refusal> {
    let mut out = Out {
        text: String::with_capacity(text.len().min(usize::try_from(left).unwrap_or(usize::MAX))),
        left,
    };
    for piece in pieces(text).map_err(|()| Refusal::Unreadable)? {
        match piece {
            Piece::Plain(plain) => unescape(plain, &mut out)?,
            Piece::Token(inner) => token(inner, &shown, &mut out)?,
        }
    }
    if ["<@", "<#", "<!"]
        .iter()
        .any(|mark| out.text.contains(mark))
    {
        return Err(Refusal::Unreadable);
    }
    Ok(out.text)
}

fn token<'a>(
    inner: &str,
    shown: &impl Fn(&str) -> Option<&'a str>,
    out: &mut Out,
) -> Result<(), Refusal> {
    let (head, label) = match inner.split_once('|') {
        Some((head, label)) => (head, Some(label)),
        None => (inner, None),
    };
    let label = label.filter(|label| !label.is_empty());
    if let Some(user) = head.strip_prefix('@') {
        if !id_is_valid(user) {
            return Err(Refusal::Unreadable);
        }
        out.push('@')?;
        out.push_str(shown(user).unwrap_or("Unknown member"))?;
    } else if let Some(channel) = head.strip_prefix('#') {
        if !id_is_valid(channel) {
            return Err(Refusal::Unreadable);
        }
        out.push('#')?;
        match label {
            Some(name) => unescape(name, out)?,
            None => out.push_str("channel")?,
        }
    } else if let Some(special) = head.strip_prefix('!') {
        match special {
            "here" | "channel" | "everyone" => {
                out.push('@')?;
                out.push_str(special)?;
            }
            group if group.starts_with("subteam^") => match label {
                Some(name) => {
                    if !name.starts_with('@') {
                        out.push('@')?;
                    }
                    unescape(name, out)?;
                }
                None => out.push_str("@group")?,
            },
            date if date.starts_with("date^") => {
                unescape(label.ok_or(Refusal::Unreadable)?, out)?;
            }
            _ => return Err(Refusal::Unreadable),
        }
    } else if looks_like_url(head) {
        match label {
            Some(label) => {
                unescape(label, out)?;
                out.push_str(" (")?;
                unescape(head, out)?;
                out.push(')')?;
            }
            None => unescape(head, out)?,
        }
    } else {
        out.push('<')?;
        unescape(inner, out)?;
        out.push('>')?;
    }
    Ok(())
}

/// Fixture constructors for the adapter tests: names resolve through a
/// script instead of DNS and loopback is permitted so in-process listeners
/// can serve. Every other address still meets the connection's real policy.
#[cfg(feature = "connector-fake")]
impl SlackFetcher {
    /// Every name resolves to loopback.
    pub fn for_loopback_fixture(config: ConnectorsConfig) -> Result<Self, String> {
        Self::with_fixture_resolver(config, |_| {
            Some(vec![std::net::IpAddr::from([127, 0, 0, 1])])
        })
    }

    /// Names resolve through `resolver` (`None` is an unresolvable name).
    pub fn with_fixture_resolver(
        config: ConnectorsConfig,
        resolver: impl Fn(&str) -> Option<Vec<std::net::IpAddr>> + Send + Sync + 'static,
    ) -> Result<Self, String> {
        Self::build(
            config,
            Arc::new(super::web::Script(resolver)),
            Guard::loopback_fixture,
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn names(id: &str) -> Option<&'static str> {
        match id {
            "U0MINA0001" => Some("Mina"),
            _ => None,
        }
    }

    #[test]
    fn notation_resolves_to_the_planned_text_and_nothing_else() {
        let table = [
            ("hi <@U0MINA0001>", "hi @Mina"),
            ("hi <@U0MINA0001|mina>", "hi @Mina"),
            ("hi <@U0GONE0001>", "hi @Unknown member"),
            ("see <#C0ABCDEFGH|design>", "see #design"),
            ("see <#C0ABCDEFGH>", "see #channel"),
            ("<!here> <!channel> <!everyone>", "@here @channel @everyone"),
            ("<!subteam^S0TEAM0001|@designers>", "@designers"),
            ("<!subteam^S0TEAM0001>", "@group"),
            ("<!date^1762765920^{date_short}|Nov 10>", "Nov 10"),
            (
                "<https://a.test/x?y=1&amp;z=2|the doc>",
                "the doc (https://a.test/x?y=1&z=2)",
            ),
            ("<https://a.test/x>", "https://a.test/x"),
            ("<mailto:a@b.test|mail me>", "mail me (mailto:a@b.test)"),
            ("<mailto:a@b.test>", "mailto:a@b.test"),
            ("5 &gt; 3 &amp;&amp; 2 &lt; 4", "5 > 3 && 2 < 4"),
            ("&amp;lt;", "&lt;"),
            // Written by a person, so kept: no emoji, shortcode or consent
            // reading.
            (
                "I agree :+1: 동의합니다 👍 &lt;3",
                "I agree :+1: 동의합니다 👍 <3",
            ),
            ("line one\nline two\t& tab", "line one\nline two\t& tab"),
        ];
        for (raw, expected) in table {
            assert_eq!(
                resolve(raw, u64::MAX, names).as_deref(),
                Ok(expected),
                "{raw}"
            );
        }
    }

    #[test]
    fn notation_that_cannot_be_resolved_is_refused() {
        for raw in [
            "<!bogus>",
            "<!date^1762765920^{date}>",
            "<@u0lower>",
            "<@>",
            "<#bad id|x>",
            "unterminated <@U0MINA0001",
            "unterminated <!here",
            // Notation spelled with entities would read as an id once the
            // entities are restored: nothing of it may leave the adapter.
            "&lt;@U0MINA0001&gt;",
            "&lt;#C0ABCDEFGH&gt;",
            "&lt;!channel&gt;",
            "<#C0ABCDEFGH|&lt;@U0MINA0001&gt;>",
        ] {
            assert_eq!(
                resolve(raw, u64::MAX, names),
                Err(Refusal::Unreadable),
                "{raw}"
            );
        }
    }

    #[test]
    fn expanding_names_stops_as_soon_as_the_budget_is_spent() {
        let long = |id: &str| match id {
            "U0LONGNAME" => Some("x".repeat(10_000).leak() as &'static str),
            _ => None,
        };
        // Ten thousand characters of name cannot be substituted into a
        // budget of a hundred, once or many times.
        assert_eq!(resolve("<@U0LONGNAME>", 100, long), Err(Refusal::TooLarge));
        let repeated = "<@U0MINA0001>".repeat(1_000);
        assert_eq!(resolve(&repeated, 100, names), Err(Refusal::TooLarge));
        // The count is of what is produced: exactly the budget fits.
        assert_eq!(resolve("<@U0MINA0001>", 5, names).as_deref(), Ok("@Mina"));
        assert_eq!(resolve("<@U0MINA0001>", 4, names), Err(Refusal::TooLarge));
    }

    #[test]
    fn mentions_are_listed_in_order() {
        assert_eq!(
            mention_ids("<@U0AAAAAAAA> and <@U0BBBBBBBB|b> and <@U0AAAAAAAA>"),
            Ok(vec!["U0AAAAAAAA", "U0BBBBBBBB", "U0AAAAAAAA"])
        );
    }

    #[test]
    fn timestamps_are_integers_and_round_trip() {
        assert_eq!(parse_ts("1762765920.000100"), Some(1_762_765_920_000_100));
        assert_eq!(format_ts(1_762_765_920_000_100), "1762765920.000100");
        for bad in [
            "1762765920",
            "1762765920.1",
            "17627659200.000100",
            "1.7e9.000100",
            "176276592a.000100",
            "",
        ] {
            assert_eq!(parse_ts(bad), None, "{bad}");
        }
    }

    #[test]
    fn a_name_is_display_then_real_then_account() {
        let user = |display: Option<&str>, real: Option<&str>, name: Option<&str>| UserRecord {
            name: name.map(str::to_owned),
            profile: Some(Profile {
                display_name: display.map(str::to_owned),
                real_name: real.map(str::to_owned),
            }),
        };
        let asked = "U0MINA0001";
        assert_eq!(
            user(Some("Mina"), Some("Mina Kim"), Some("mina"))
                .shown_name(asked)
                .as_deref(),
            Some("Mina")
        );
        assert_eq!(
            user(Some("  "), Some("Mina Kim"), Some("mina"))
                .shown_name(asked)
                .as_deref(),
            Some("Mina Kim")
        );
        assert_eq!(
            user(Some(""), None, Some("mina"))
                .shown_name(asked)
                .as_deref(),
            Some("mina")
        );
        assert_eq!(user(None, None, None).shown_name(asked), None);
    }

    #[test]
    fn a_name_that_names_an_identifier_or_an_address_is_never_shown() {
        let user = |display: &str, real: &str, name: &str| UserRecord {
            name: Some(name.to_owned()),
            profile: Some(Profile {
                display_name: Some(display.to_owned()),
                real_name: Some(real.to_owned()),
            }),
        };
        let asked = "U0MINA0001";
        // The requested id, another user's id and an e-mail address each
        // fall through to the next candidate.
        assert_eq!(
            user("U0MINA0001", "mina@corp.test", "Mina Kim")
                .shown_name(asked)
                .as_deref(),
            Some("Mina Kim")
        );
        assert_eq!(
            user("W0OTHER0002", "Mina Kim", "mina")
                .shown_name(asked)
                .as_deref(),
            Some("Mina Kim")
        );
        assert_eq!(
            user("U0MINA0001", "mina@corp.test", "W0OTHER0002").shown_name(asked),
            None
        );
        // Short capitals and a handle are names, not identifiers.
        assert_eq!(
            user("NASA", "", "").shown_name(asked).as_deref(),
            Some("NASA")
        );
        assert_eq!(
            user("@mina", "", "").shown_name(asked).as_deref(),
            Some("@mina")
        );
    }

    #[test]
    fn an_app_name_that_names_an_identifier_or_an_address_is_never_shown() {
        let app = |profile: Option<&str>, username: Option<&str>| RawMessage {
            subtype: Some("bot_message".into()),
            user: None,
            bot_profile: profile.map(|name| BotProfile {
                name: Some(name.to_owned()),
            }),
            username: username.map(str::to_owned),
            text: None,
            ts: "1762765920.000100".into(),
            thread_ts: None,
            reply_count: None,
            edited: None,
            files: None,
        };
        assert_eq!(
            app_name(&app(Some("B0FAKEBOT01"), Some("Deploys"))),
            Some("Deploys")
        );
        assert_eq!(
            app_name(&app(Some("bot@corp.test"), Some("Deploys"))),
            Some("Deploys")
        );
        assert_eq!(app_name(&app(Some("U0MINA0001"), None)), None);
    }
}
