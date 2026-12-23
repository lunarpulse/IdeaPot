// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! Conversations (epic 11): the allowed sources, a no-write preview of one
//! thread or time window, the command that registers it as a
//! registrant-only material, and the conversation half of Import again and
//! refresh.
//!
//! The order of `register_conversation` is the web registration's with a
//! channel and a range in place of an address: person check, input validation
//! that needs no port, idempotency key and digest, command guard and one
//! member snapshot (`not found` for a non-member or a missing topic),
//! idempotent replay (served only after that authorization, with no fetch),
//! then the target decision (the connection and the topic's channel grants
//! read at one scope-stream version: every reason is the one fixed refusal,
//! before any request), admission, credential, the fetch, the deterministic
//! rendering, the expectation (the transcript's SHA-256 must be what the
//! member previewed), the single material-events-only check and one atomic
//! commit that expects the topic and scope streams at the versions read.
//!
//! Nothing here reads a message to decide anything: the renderer is a pure
//! function of what the port returned, the only events a conversation command
//! can commit are material events, and the ports carry no model.
//!
//! No channel, message, speaker, status or header is logged, put in a span or
//! put in an error sentence; a refusal and a failure are closed values with
//! fixed sentences.
use super::digest::{conversation_register_digest, Expectation};
use super::refresh::unmoved;
use super::{
    authorize, commit_registration, credentialed, receipt, revise_imported, scopes,
    unconfirmed_import, ConnectorPorts, ImportContext, Judged, Read, Registration, SERVICE,
};
use crate::connectors_config::{normalize_origin, SlackConnection};
use crate::input_budget::{input_budget, ConversationBudget};
use crate::ports::connector::{
    ConnectorFetchPort, ConnectorSecret, ConversationFetchOutcome, ConversationFetchRequest,
    FetchedConversation, PermittedChannelScopes, SpeakerName,
};
use crate::services::observe;
use crate::services::topic_command::{member_snapshot, person, raw_line, topic_command_key};
use crate::services::workbench::{content, domain_error, WorkbenchError};
use crate::{
    slack_ts_is_valid, ConnectorIssue, ConnectorKind, ConnectorSource, ConnectorVersion,
    ContentDigest, ConversationScope, ConversationSource, DomainEvent, OnlineFormat, Principal,
    SourceBoundary, Uuid,
};
use async_trait::async_trait;
use ideapot_domain::connector::connector_scope_stream_id;
use ideapot_wire::connector::{
    ConversationPreviewRequestWire, ConversationPreviewWire, ConversationRegisterWire,
    ConversationSourceWire, ConversationSourcesWire, ConversationUnitWire,
    ImportOnlineMaterialAgainWire, OnlineExpectationWire, OnlineMaterialReceiptWire,
    ONLINE_IMPORT_AGAIN_REASON, ONLINE_TITLE_MAX_CHARS,
};
use ideapot_wire::{MessageCodeWire, RefusalFieldWire};
use std::collections::BTreeSet;

const SOURCES: &str = "ConversationSources";
const PREVIEW: &str = "PreviewConversation";
const REGISTER: &str = "RegisterConversation";

/// The provider's name in the transcript header and beside a material.
const PROVIDER: &str = "Slack";

const MINUTE_MICROS: i64 = 60_000_000;
const DAY_MICROS: i64 = 86_400_000_000;
/// The longest speaker or channel name shown, in characters.
const MAX_NAME_CHARS: usize = 80;

fn invalid(code: MessageCodeWire) -> WorkbenchError {
    WorkbenchError::Invalid(code)
}

/// The one refusal of a connection or channel outside what the operator and
/// the topic allow, whether or not the channel exists.
fn not_allowed() -> WorkbenchError {
    invalid(MessageCodeWire::ConversationNotAllowed)
}

// ---- time ------------------------------------------------------------------

/// `(year, month, day)` of the UTC day `days` after 1970-01-01.
fn civil_from_days(days: i64) -> (i64, i64, i64) {
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + i64::from(month <= 2);
    (year, month, day)
}

fn days_from_civil(year: i64, month: i64, day: i64) -> i64 {
    let year = year - i64::from(month <= 2);
    let era = year.div_euclid(400);
    let yoe = year - era * 400;
    let mp = (month + 9) % 12;
    let doy = (153 * mp + 2) / 5 + day - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

/// `YYYY-MM-DD HH:MM` of the UTC minute that contains `micros`.
fn minute_text(micros: i64) -> String {
    let minutes = micros.div_euclid(MINUTE_MICROS);
    let (year, month, day) = civil_from_days(minutes.div_euclid(1_440));
    let of_day = minutes.rem_euclid(1_440);
    format!(
        "{year:04}-{month:02}-{day:02} {:02}:{:02}",
        of_day / 60,
        of_day % 60
    )
}

/// The microseconds of a member-typed `YYYY-MM-DD HH:MM` (UTC); `None` for
/// any other shape or a date that does not exist.
fn parse_minute(text: &str) -> Option<i64> {
    let bytes = text.as_bytes();
    if !text.is_ascii()
        || bytes.len() != 16
        || bytes[4] != b'-'
        || bytes[7] != b'-'
        || bytes[10] != b' '
        || bytes[13] != b':'
    {
        return None;
    }
    let number = |range: std::ops::Range<usize>| -> Option<i64> {
        let digits = &text[range];
        digits
            .bytes()
            .all(|byte| byte.is_ascii_digit())
            .then(|| digits.parse().ok())?
    };
    let (year, month, day, hour, minute) = (
        number(0..4)?,
        number(5..7)?,
        number(8..10)?,
        number(11..13)?,
        number(14..16)?,
    );
    let leap = year % 4 == 0 && (year % 100 != 0 || year % 400 == 0);
    let month_days = match month {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 => 28 + i64::from(leap),
        _ => return None,
    };
    if year < 1970 || day < 1 || day > month_days || hour > 23 || minute > 59 {
        return None;
    }
    Some(days_from_civil(year, month, day) * DAY_MICROS + (hour * 60 + minute) * MINUTE_MICROS)
}

/// The microseconds of a Slack timestamp `{seconds}.{micros}`, as integers.
fn ts_micros(ts: &str) -> Option<i64> {
    if !slack_ts_is_valid(ts) {
        return None;
    }
    let (seconds, micros) = ts.split_once('.')?;
    seconds
        .parse::<i64>()
        .ok()?
        .checked_mul(1_000_000)?
        .checked_add(micros.parse::<i64>().ok()?)
}

/// The sentence members read for a range; also the transcript's second line.
fn scope_label(scope: &ConversationScope) -> Option<String> {
    match scope {
        ConversationScope::Thread { root, .. } => Some(format!(
            "Thread started {} UTC",
            minute_text(ts_micros(root)?)
        )),
        ConversationScope::Window {
            from_micros,
            to_micros,
            ..
        } => Some(format!(
            "Messages from {} UTC to {} UTC",
            minute_text(*from_micros),
            minute_text(*to_micros)
        )),
    }
}

// ---- request input -----------------------------------------------------------

/// A thread link or timestamp, parsed without the connection: the workspace
/// origin a link names is judged once the connection is known.
#[derive(Debug, PartialEq, Eq)]
pub(super) struct ThreadLink {
    origin: Option<String>,
    root: String,
}

/// A thread's first message as a member names it: its timestamp, or its
/// `{workspace}/archives/{channel}/p{16 digits}` link. The link's channel must
/// be the chosen one, and a link that names another thread (`thread_ts`) is a
/// link to a reply.
pub(super) fn parse_thread_link(raw: &str, channel: &str) -> Result<ThreadLink, WorkbenchError> {
    let bad = || invalid(MessageCodeWire::ConversationLinkInvalid);
    if ideapot_wire::client_text_has_controls(raw, false) {
        return Err(bad());
    }
    let text = raw.trim();
    if slack_ts_is_valid(text) {
        return Ok(ThreadLink {
            origin: None,
            root: text.to_owned(),
        });
    }
    let (before, after) = text.split_once("/archives/").ok_or_else(bad)?;
    let origin = normalize_origin(before).ok_or_else(bad)?;
    let end = after.find(['?', '#']).unwrap_or(after.len());
    let (path, tail) = after.split_at(end);
    let (link_channel, message) = path.split_once('/').ok_or_else(bad)?;
    let digits = message.strip_prefix('p').ok_or_else(bad)?;
    if digits.len() != 16 || !digits.bytes().all(|byte| byte.is_ascii_digit()) {
        return Err(bad());
    }
    if link_channel != channel {
        return Err(invalid(MessageCodeWire::ConversationLinkOtherChannel));
    }
    let root = format!("{}.{}", &digits[..10], &digits[10..]);
    let query = tail
        .strip_prefix('?')
        .map_or("", |query| query.split('#').next().unwrap_or(""));
    let names_another_thread = query
        .split('&')
        .filter_map(|pair| pair.strip_prefix("thread_ts="))
        .any(|thread| thread != root);
    if names_another_thread {
        return Err(invalid(MessageCodeWire::ConversationLinkIsReply));
    }
    Ok(ThreadLink {
        origin: Some(origin),
        root,
    })
}

/// A UTC time window as a member typed it, inside the budget: it ends after
/// it starts and not in the future and is no longer than `max_window_days`.
pub(super) fn parse_window(
    from: &str,
    to: &str,
    now_micros: i64,
    budget: &ConversationBudget,
) -> Result<(i64, i64), WorkbenchError> {
    let minute = |text: &str| {
        if ideapot_wire::client_text_has_controls(text, false) {
            return None;
        }
        parse_minute(text.trim())
    };
    let (Some(from_micros), Some(to_micros)) = (minute(from), minute(to)) else {
        return Err(invalid(MessageCodeWire::ConversationWindowFormat));
    };
    if to_micros <= from_micros {
        return Err(invalid(MessageCodeWire::ConversationWindowOrder));
    }
    if to_micros > now_micros {
        return Err(invalid(MessageCodeWire::ConversationWindowFuture));
    }
    let longest = i64::from(budget.max_window_days).saturating_mul(DAY_MICROS);
    if to_micros - from_micros > longest {
        return Err(WorkbenchError::Invalid(
            MessageCodeWire::ConversationWindowTooLong {
                days: u64::from(budget.max_window_days),
            },
        ));
    }
    Ok((from_micros, to_micros))
}

/// What a request asks for, as far as the input alone tells.
struct Requested {
    scope: ConversationScope,
    /// The workspace origin a pasted link named.
    link_origin: Option<String>,
}

/// The connection and channel fields every conversation command starts with
/// and the range they name. A channel that is not allowed (malformed, direct
/// or never granted) is decided after authorization, not here.
fn requested(
    ports: &ConnectorPorts<'_>,
    connection: &str,
    channel: &str,
    unit: &ConversationUnitWire,
) -> Result<Requested, WorkbenchError> {
    if connection.is_empty() {
        return Err(invalid(MessageCodeWire::Choose {
            field: RefusalFieldWire::ConversationSource,
        }));
    }
    if channel.is_empty() {
        return Err(invalid(MessageCodeWire::Choose {
            field: RefusalFieldWire::ConversationChannel,
        }));
    }
    Ok(match unit {
        ConversationUnitWire::Thread { link } => {
            let link = parse_thread_link(link, channel)?;
            Requested {
                scope: ConversationScope::Thread {
                    channel: channel.to_owned(),
                    root: link.root,
                },
                link_origin: link.origin,
            }
        }
        ConversationUnitWire::Window { from_utc, to_utc } => {
            let (from_micros, to_micros) = parse_window(
                from_utc,
                to_utc,
                ports.clock.now_micros(),
                &input_budget().conversation,
            )?;
            Requested {
                scope: ConversationScope::Window {
                    channel: channel.to_owned(),
                    from_micros,
                    to_micros,
                },
                link_origin: None,
            }
        }
    })
}

/// An allowed target: a configured Slack connection and the active grant that
/// names the channel.
struct Target<'a> {
    connection: &'a SlackConnection,
    grant: Uuid,
}

/// The target decision, for an authorized member only. An unknown connection
/// id (or another kind's), a channel no active grant names and a channel that
/// is not even a channel id are the same refusal.
fn resolve<'a>(
    fetch: &'a dyn ConnectorFetchPort,
    permitted: &PermittedChannelScopes,
    connection: &str,
    scope: &ConversationScope,
) -> Result<Target<'a>, WorkbenchError> {
    let connection = fetch.config().slack(connection).ok_or_else(not_allowed)?;
    let grant = permitted
        .grant_for(&connection.id, scope.channel())
        .ok_or_else(not_allowed)?;
    if !scope.is_valid() {
        return Err(not_allowed());
    }
    Ok(Target { connection, grant })
}

/// A pasted link must name this connection's workspace.
fn in_workspace(requested: &Requested, target: &Target<'_>) -> Result<(), WorkbenchError> {
    match &requested.link_origin {
        Some(origin) if origin != target.connection.workspace_url.as_str() => {
            Err(invalid(MessageCodeWire::ConversationLinkInvalid))
        }
        _ => Ok(()),
    }
}

/// Where the conversation lives: the thread's first message or the channel.
fn location(connection: &SlackConnection, scope: &ConversationScope) -> String {
    let base = format!(
        "{}/archives/{}",
        connection.workspace_url.as_str(),
        scope.channel()
    );
    match scope {
        ConversationScope::Thread { root, .. } => format!("{base}/p{}", root.replace('.', "")),
        ConversationScope::Window { .. } => base,
    }
}

// ---- rendering ---------------------------------------------------------------

/// A conversation as it is stored: the transcript and what the sentence and
/// the counts say about it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RenderedConversation {
    pub body: String,
    pub scope_label: String,
    pub messages: u32,
    pub speakers: u32,
}

/// A name shown to members: line breaks become spaces, other control
/// characters U+FFFD, trimmed, at most 80 characters (79 and `…`).
fn display_name(text: &str) -> String {
    let cleaned: String = text
        .chars()
        .map(|c| match c {
            '\n' | '\r' => ' ',
            c if c.is_control() => '\u{fffd}',
            c => c,
        })
        .collect();
    let trimmed = cleaned.trim();
    if trimmed.chars().count() > MAX_NAME_CHARS {
        let mut cut: String = trimmed.chars().take(MAX_NAME_CHARS - 1).collect();
        cut.push('…');
        cut
    } else {
        trimmed.to_owned()
    }
}

fn speaker_label(speaker: &SpeakerName) -> String {
    let named = |name: &str, suffix: &str| {
        let name = display_name(name);
        if name.is_empty() {
            "Unknown member".to_owned()
        } else {
            format!("{name}{suffix}")
        }
    };
    match speaker {
        SpeakerName::Member(name) => named(name, ""),
        SpeakerName::App(name) => named(name, " (app)"),
        SpeakerName::Unknown => "Unknown member".to_owned(),
    }
}

/// A message's text quoted line by line: line endings `\n`, control
/// characters other than tab and line feed U+FFFD, line ends trimmed. The
/// words themselves are never read or changed.
fn quote(text: &str, lines: &mut Vec<String>) {
    let text = text.replace("\r\n", "\n").replace('\r', "\n");
    let cleaned: String = text
        .chars()
        .map(|c| {
            if c != '\n' && c != '\t' && c.is_ascii_control() {
                '\u{fffd}'
            } else {
                c
            }
        })
        .collect();
    if cleaned.trim().is_empty() {
        lines.push("> (No text content.)".into());
        return;
    }
    for line in cleaned.split('\n') {
        let line = line.trim_end();
        lines.push(if line.is_empty() {
            ">".into()
        } else {
            format!("> {line}")
        });
    }
}

fn counted(n: u32, one: &str, many: &str) -> String {
    if n == 1 {
        format!("({n} {one})")
    } else {
        format!("({n} {many})")
    }
}

/// The deterministic transcript of a fetched range: two header lines, then one
/// quoted block per message in timestamp order and a closing line for the
/// system messages left out. Pure: no clock, no collection time, no reaction;
/// `TooLarge` when the budget is exceeded (nothing is cut off) and
/// `InvalidResponse` for no message, no speaker or notation the adapter left
/// unresolved.
pub fn render_conversation(
    provider: &str,
    scope: &ConversationScope,
    fetched: &FetchedConversation,
    budget: &ConversationBudget,
) -> Result<RenderedConversation, ConnectorIssue> {
    if fetched.messages.len() as u64 > u64::from(budget.max_messages) {
        return Err(ConnectorIssue::TooLarge);
    }
    if fetched.messages.is_empty() {
        return Err(ConnectorIssue::InvalidResponse);
    }
    let scope_label = scope_label(scope).ok_or(ConnectorIssue::InvalidResponse)?;
    let window = matches!(scope, ConversationScope::Window { .. });
    let mut ordered: Vec<_> = fetched.messages.iter().collect();
    ordered.sort_by_key(|message| message.posted_at_micros);
    let name = display_name(&fetched.channel_name);
    let name = if name.is_empty() { "channel" } else { &name };
    let mut speakers = BTreeSet::new();
    let mut blocks = Vec::with_capacity(ordered.len() + 2);
    blocks.push(format!("{provider} conversation in #{name}\n{scope_label}"));
    for message in ordered {
        let label = if message.deleted {
            "Deleted message".to_owned()
        } else {
            let label = speaker_label(&message.speaker);
            speakers.insert(label.clone());
            label
        };
        let permalink: String = message
            .permalink
            .chars()
            .map(|c| if c.is_control() { '\u{fffd}' } else { c })
            .collect();
        let edited = if message.edited && !message.deleted {
            " · edited"
        } else {
            ""
        };
        let mut lines = vec![format!(
            "> {label} · {} UTC{edited} · {}",
            minute_text(message.posted_at_micros),
            permalink.trim()
        )];
        if message.deleted {
            lines.push("> (This message was deleted at the source.)".into());
        } else {
            quote(&message.text, &mut lines);
        }
        if message.files > 0 {
            lines.push(format!(
                "> {}",
                counted(
                    message.files,
                    "file is not included.",
                    "files are not included."
                )
            ));
        }
        if window && message.reply_count > 0 {
            lines.push(format!(
                "> {}",
                counted(
                    message.reply_count,
                    "reply in its thread is not included.",
                    "replies in its thread are not included."
                )
            ));
        }
        blocks.push(lines.join("\n"));
    }
    if fetched.system_messages_omitted > 0 {
        blocks.push(counted(
            fetched.system_messages_omitted,
            "system message is not included.",
            "system messages are not included.",
        ));
    }
    let body = blocks.join("\n\n");
    if ["<@", "<#", "<!"].iter().any(|mark| body.contains(mark)) || speakers.is_empty() {
        return Err(ConnectorIssue::InvalidResponse);
    }
    if body.chars().count() as u64 > budget.max_chars {
        return Err(ConnectorIssue::TooLarge);
    }
    Ok(RenderedConversation {
        body,
        scope_label,
        messages: u32::try_from(fetched.messages.len()).map_err(|_| ConnectorIssue::TooLarge)?,
        speakers: u32::try_from(speakers.len()).map_err(|_| ConnectorIssue::TooLarge)?,
    })
}

/// Whether every event is one a conversation command may commit: a material
/// registration, revision, observation, access loss or restoration. The one
/// check every conversation commit passes before it is written; anything else
/// (a claim, stance, decision, alignment or objection) is refused, so no
/// conversation path can ever put a message's words into the team's record.
pub fn conversation_events_only(events: &[DomainEvent]) -> bool {
    events.iter().all(|event| {
        matches!(
            event,
            DomainEvent::MaterialRegistered(_)
                | DomainEvent::MaterialRevised(_)
                | DomainEvent::MaterialUpstreamChanged(_)
                | DomainEvent::MaterialAccessLost(_)
                | DomainEvent::MaterialAccessRestored(_)
        )
    })
}

// ---- reading -----------------------------------------------------------------

impl Judged for ConversationFetchOutcome {
    fn denied(&self) -> bool {
        matches!(self, Self::Failed(ConnectorIssue::AccessDenied))
    }

    fn failed(issue: ConnectorIssue) -> Self {
        Self::Failed(issue)
    }
}

struct ConversationRead<'a> {
    fetch: &'a dyn ConnectorFetchPort,
    connection: &'a SlackConnection,
    scope: &'a ConversationScope,
    permitted: &'a PermittedChannelScopes,
    budget: &'a ConversationBudget,
}

/// Whether the conversation carries any of `secrets` back, in the channel
/// name, a speaker, a link or a text.
fn echoes(fetched: &FetchedConversation, secrets: &[&ConnectorSecret]) -> bool {
    secrets.iter().any(|secret| {
        secret.appears_in_field(&fetched.channel_name)
            || fetched.messages.iter().any(|message| {
                secret.appears_in(message.text.as_bytes())
                    || secret.appears_in_field(&message.permalink)
                    || match &message.speaker {
                        SpeakerName::Member(name) | SpeakerName::App(name) => {
                            secret.appears_in_field(name)
                        }
                        SpeakerName::Unknown => false,
                    }
            })
    })
}

#[async_trait]
impl Read for ConversationRead<'_> {
    type Outcome = ConversationFetchOutcome;

    async fn read(
        &self,
        credential: Option<&ConnectorSecret>,
        forbidden: &[&ConnectorSecret],
        timeout_ms: u64,
    ) -> ConversationFetchOutcome {
        // The member's own range must not carry a credential in any form: a
        // policy refusal before any request, so it is never echoed or recorded.
        let own = match self.scope {
            ConversationScope::Thread { channel, root } => [channel.as_str(), root.as_str()],
            ConversationScope::Window { channel, .. } => [channel.as_str(), ""],
        };
        if forbidden
            .iter()
            .any(|secret| own.iter().any(|field| secret.appears_in_field(field)))
        {
            return ConversationFetchOutcome::Refused;
        }
        let budget = ConversationBudget {
            timeout_ms,
            ..self.budget.clone()
        };
        let outcome = self
            .fetch
            .fetch_conversation(ConversationFetchRequest {
                connection: self.connection,
                scope: self.scope,
                budget: &budget,
                credential,
                permitted: self.permitted,
                forbidden,
            })
            .await;
        match outcome {
            ConversationFetchOutcome::Fetched(fetched) if echoes(&fetched, forbidden) => {
                ConversationFetchOutcome::Failed(ConnectorIssue::InvalidResponse)
            }
            outcome => outcome,
        }
    }
}

/// A conversation read and rendered.
pub(super) struct Fetched {
    rendered: RenderedConversation,
    sha256: ContentDigest,
    boundary: SourceBoundary,
    channel_name: String,
    first_at_micros: i64,
    last_at_micros: i64,
}

/// Why a conversation is not available right now.
enum Attempt {
    Fetched(Box<Fetched>),
    Failed(ConnectorIssue),
    /// The thread's first message is a reply: the link names a reply.
    Reply,
}

/// One read inside the conversation budget, then rendering. A refusal is an
/// error and never an [`Attempt`]; a failure is a recordable reason.
async fn attempt(
    ports: &ConnectorPorts<'_>,
    member: Uuid,
    target: &Target<'_>,
    scope: &ConversationScope,
    permitted: &PermittedChannelScopes,
) -> Result<Attempt, WorkbenchError> {
    let budget = &input_budget().conversation;
    let read = ConversationRead {
        fetch: ports.fetch,
        connection: target.connection,
        scope,
        permitted,
        budget,
    };
    let outcome = credentialed(
        ports,
        member,
        &target.connection.id,
        &target.connection.auth,
        budget.timeout_ms,
        &read,
    )
    .await?;
    let fetched = match outcome {
        ConversationFetchOutcome::Refused => return Err(not_allowed()),
        ConversationFetchOutcome::Failed(issue) => return Ok(Attempt::Failed(issue)),
        ConversationFetchOutcome::Fetched(fetched) => fetched,
        ConversationFetchOutcome::NotFirstMessage => return Ok(Attempt::Reply),
    };
    let first = fetched.messages.iter().map(|m| m.posted_at_micros).min();
    let last = fetched.messages.iter().map(|m| m.posted_at_micros).max();
    if let (ConversationScope::Thread { root, .. }, Some(first)) = (scope, first) {
        if ts_micros(root) != Some(first) {
            return Ok(Attempt::Reply);
        }
    }
    Ok(
        match render_conversation(PROVIDER, scope, &fetched, budget) {
            Ok(rendered) => Attempt::Fetched(Box::new(Fetched {
                sha256: ContentDigest::of(rendered.body.as_bytes()),
                rendered,
                boundary: fetched.boundary,
                channel_name: display_name(&fetched.channel_name),
                first_at_micros: first.unwrap_or_default(),
                last_at_micros: last.unwrap_or_default(),
            })),
            Err(issue) => Attempt::Failed(issue),
        },
    )
}

// ---- commands ----------------------------------------------------------------

/// The Slack connections a member of the topic may read from: only those with
/// at least one active channel grant of this topic, each with the channel of
/// every grant. A non-member and a missing topic are the same `not found`.
pub async fn conversation_sources(
    ports: &ConnectorPorts<'_>,
    principal: &Principal,
    topic_id: Uuid,
) -> Result<ConversationSourcesWire, WorkbenchError> {
    observe::command(SERVICE, SOURCES, topic_id, async {
        let principal_id = person(principal)?;
        authorize(ports, principal_id, topic_id).await?;
        let loaded = scopes(ports, topic_id).await?;
        // A member removed while the bodies were read gets nothing.
        authorize(ports, principal_id, topic_id).await?;
        let permitted = PermittedChannelScopes::from_loaded(&loaded);
        let sources = ports
            .fetch
            .config()
            .slack_connections()
            .filter_map(|connection| {
                let channels: Vec<String> = permitted
                    .grants(&connection.id)
                    .iter()
                    .map(|(_, scope)| scope.channel().to_owned())
                    .collect();
                (!channels.is_empty()).then(|| ConversationSourceWire {
                    connection: connection.id.clone(),
                    label: connection.label.clone(),
                    provider: PROVIDER.into(),
                    channels,
                })
            })
            .collect();
        Ok((ConversationSourcesWire { sources }, false))
    })
    .await
}

/// Reads and shows what registering would store. Writes nothing and records
/// nothing; a failed read is an `unconfirmed` preview, never an empty
/// conversation.
pub async fn preview_conversation(
    ports: &ConnectorPorts<'_>,
    principal: &Principal,
    request: ConversationPreviewRequestWire,
) -> Result<ConversationPreviewWire, WorkbenchError> {
    let topic_id = request.topic_id;
    observe::command(SERVICE, PREVIEW, topic_id, async {
        let principal_id = person(principal)?;
        let asked = requested(ports, &request.connection, &request.channel, &request.unit)?;
        authorize(ports, principal_id, topic_id).await?;
        let loaded = scopes(ports, topic_id).await?;
        let permitted = PermittedChannelScopes::from_loaded(&loaded);
        let target = resolve(ports.fetch, &permitted, &request.connection, &asked.scope)?;
        in_workspace(&asked, &target)?;
        let attempted = attempt(ports, principal_id, &target, &asked.scope, &permitted).await?;
        // A scope granted or revoked meanwhile is judged again: what was read
        // is dropped unless the channel is still granted.
        let moved = ports
            .ledger
            .load_events_from(connector_scope_stream_id(topic_id), loaded.version)
            .await?;
        if !moved.is_empty() {
            let now = PermittedChannelScopes::from_loaded(&scopes(ports, topic_id).await?);
            if !now.permits(&target.connection.id, asked.scope.channel()) {
                return Err(not_allowed());
            }
        }
        // Last: a member removed during the read or the reload must not
        // receive what it read (nothing of it, read or unconfirmed).
        authorize(ports, principal_id, topic_id).await?;
        let collected_at_micros = ports.clock.now_micros();
        let source = target.connection.label.clone();
        let label = scope_label(&asked.scope).ok_or(WorkbenchError::Unavailable)?;
        let preview = match attempted {
            Attempt::Fetched(found) => ConversationPreviewWire::Fetched {
                source,
                channel_name: found.channel_name,
                boundary: found.boundary.describe().into(),
                scope_label: label,
                collected_at_micros,
                messages: found.rendered.messages,
                speakers: found.rendered.speakers,
                first_at_micros: found.first_at_micros,
                last_at_micros: found.last_at_micros,
                sha256: found.sha256.to_string(),
                chars: found.rendered.body.chars().count() as u64,
                body: found.rendered.body,
            },
            Attempt::Failed(issue) => ConversationPreviewWire::Unconfirmed {
                source,
                scope_label: label,
                collected_at_micros,
                reason: issue.describe().into(),
            },
            Attempt::Reply => return Err(invalid(MessageCodeWire::ConversationLinkIsReply)),
        };
        Ok((preview, false))
    })
    .await
}

/// Registers the previewed conversation, or an unconfirmed material when the
/// read still fails and the member asked for that.
pub async fn register_conversation(
    ports: &ConnectorPorts<'_>,
    principal: &Principal,
    request: ConversationRegisterWire,
) -> Result<OnlineMaterialReceiptWire, WorkbenchError> {
    let topic_id = request.topic_id;
    observe::command(
        SERVICE,
        REGISTER,
        topic_id,
        register_inner(ports, principal, request),
    )
    .await
}

async fn register_inner(
    ports: &ConnectorPorts<'_>,
    principal: &Principal,
    request: ConversationRegisterWire,
) -> Result<(OnlineMaterialReceiptWire, bool), WorkbenchError> {
    let principal_id = person(principal)?;
    let asked = requested(ports, &request.connection, &request.channel, &request.unit)?;
    let title = raw_line(
        &request.title,
        ONLINE_TITLE_MAX_CHARS,
        RefusalFieldWire::MaterialTitle,
    )?;
    let expectation = match &request.expectation {
        OnlineExpectationWire::Fetched { sha256 } => Expectation::Fetched(
            ContentDigest::parse(sha256)
                .map_err(|_| invalid(MessageCodeWire::ConversationPreviewFirst))?,
        ),
        OnlineExpectationWire::Unconfirmed => Expectation::Unconfirmed,
    };
    let topic_id = request.topic_id;
    let key = topic_command_key(principal_id, REGISTER, topic_id, request.command_id);
    let digest = conversation_register_digest(
        topic_id,
        &request.connection,
        &asked.scope,
        title,
        &expectation,
    );
    let (_guard, snapshot) =
        member_snapshot(ports.commit, ports.reads, &key, topic_id, principal_id).await?;
    // Authorized above, so a replay is served only to a current member.
    if let Some(stored) = ports.commit.lookup_idempotent(&key, digest).await? {
        return Ok((receipt(&stored.result_bytes, stored.cursor_tokens)?, true));
    }
    // The scope decision: after replay, before admission, credentials and any
    // request. The commit expects the scope stream at this version, so a
    // grant or revocation in between is a `Conflict` with nothing written.
    let loaded = scopes(ports, topic_id).await?;
    let permitted = PermittedChannelScopes::from_loaded(&loaded);
    let target = resolve(ports.fetch, &permitted, &request.connection, &asked.scope)?;
    in_workspace(&asked, &target)?;
    let attempted = attempt(ports, principal_id, &target, &asked.scope, &permitted).await?;
    let collected_at_micros = ports.clock.now_micros();
    let label_text = scope_label(&asked.scope).ok_or(WorkbenchError::Unavailable)?;
    let mut writes = Vec::with_capacity(7);
    let title = content(&mut writes, ports.ids, title.to_owned());
    let (body, source_revision, fetched, issue) = match (expectation, attempted) {
        (_, Attempt::Reply) => return Err(invalid(MessageCodeWire::ConversationLinkIsReply)),
        (Expectation::Fetched(previewed), Attempt::Fetched(found)) => {
            if found.sha256 != previewed {
                return Err(invalid(MessageCodeWire::ConversationChanged));
            }
            let revision = content(&mut writes, ports.ids, format!("sha256:{}", found.sha256));
            let body = content(&mut writes, ports.ids, found.rendered.body.clone());
            (body, Some(revision), Some(found), None)
        }
        (Expectation::Fetched(_), Attempt::Failed(issue)) => {
            return Err(WorkbenchError::Invalid(
                MessageCodeWire::ConversationRefetchFailed {
                    issue: super::issue_wire(issue),
                },
            ));
        }
        (Expectation::Unconfirmed, Attempt::Fetched(_)) => {
            return Err(invalid(MessageCodeWire::ConversationNowFetchable));
        }
        (Expectation::Unconfirmed, Attempt::Failed(ConnectorIssue::DirectConversation)) => {
            return Err(invalid(MessageCodeWire::ConversationDirectRefused));
        }
        (Expectation::Unconfirmed, Attempt::Failed(issue)) => (
            content(&mut writes, ports.ids, String::new()),
            None,
            None,
            Some(issue),
        ),
    };
    let original_location = content(
        &mut writes,
        ports.ids,
        location(target.connection, &asked.scope),
    );
    let provider = content(&mut writes, ports.ids, target.connection.label.clone());
    let scope_ref = content(&mut writes, ports.ids, asked.scope.to_body());
    let label_ref = content(&mut writes, ports.ids, label_text);
    let (messages, speakers) = fetched.as_ref().map_or((0, 0), |found| {
        (found.rendered.messages, found.rendered.speakers)
    });
    let material_id = ports.ids.next_uuid();
    let event = ideapot_domain::source::decide(
        &ideapot_domain::source::MaterialState::default(),
        ideapot_domain::source::RegisterMaterial {
            material_id,
            topic_id,
            title,
            body,
            original_location: Some(original_location),
            source_revision,
            authored_at_micros: None,
            audience: crate::MaterialAudience::Registrant,
            registered_by: principal_id,
            attachment: None,
            offline: None,
            connector: Some(ConnectorSource {
                kind: ConnectorKind::Slack,
                connection: target.connection.id.clone(),
                provider,
                // What could not be read is assumed private.
                boundary: fetched
                    .as_ref()
                    .map_or(SourceBoundary::PrivateChannel, |found| found.boundary),
                collected_at_micros,
                version: fetched.as_ref().map(|_| ConnectorVersion::ContentDigest),
                format: fetched.as_ref().map(|_| OnlineFormat::Conversation),
                body_sha256: fetched.as_ref().map(|found| found.sha256),
                issue,
                revision: None,
                grant: Some(target.grant),
                git: None,
                conversation: Some(ConversationSource {
                    unit: asked.scope.unit(),
                    scope: scope_ref,
                    label: label_ref,
                    messages,
                    speakers,
                }),
            }),
        },
    )
    .map_err(domain_error)?;
    let event = DomainEvent::MaterialRegistered(event);
    if !conversation_events_only(std::slice::from_ref(&event)) {
        return Err(WorkbenchError::Unavailable);
    }
    let receipt = commit_registration(
        ports,
        Registration {
            principal,
            key,
            digest,
            topic_id,
            topic_version: snapshot.access.facts.version,
            scope_version: loaded.version,
            material_id,
            event,
            writes,
        },
    )
    .await?;
    Ok((receipt, false))
}

// ---- stored conversations ----------------------------------------------------

/// The range a stored conversation covers, read back from its scope body. A
/// record that does not parse, or contradicts its own unit, is `Unavailable`.
async fn stored_scope(
    ports: &ConnectorPorts<'_>,
    source: &ConnectorSource,
) -> Result<ConversationScope, WorkbenchError> {
    let conversation = source
        .conversation
        .as_ref()
        .ok_or(WorkbenchError::Unavailable)?;
    let body = ports
        .content
        .get(&conversation.scope)
        .await?
        .ok_or(WorkbenchError::Unavailable)?;
    ConversationScope::parse_body(&body)
        .filter(|scope| scope.unit() == conversation.unit && scope.is_valid())
        .ok_or(WorkbenchError::Unavailable)
}

/// What a refresh of a stored conversation found.
pub(super) enum Reread {
    /// The connection is no longer in the operator's configuration.
    NotConfigured,
    Failed(ConnectorIssue),
    Found(Box<Reading>),
}

/// The transcript the stored range has now.
pub(super) struct Reading {
    pub(super) text: String,
    pub(super) sha256: ContentDigest,
    pub(super) boundary: SourceBoundary,
    /// The grant that permits the channel now.
    pub(super) grant: Uuid,
    pub(super) messages: u32,
    pub(super) speakers: u32,
}

/// One read of the exact range a conversation material was registered for.
pub(super) async fn reread(
    ports: &ConnectorPorts<'_>,
    member: Uuid,
    current: &ConnectorSource,
    permitted: &PermittedChannelScopes,
) -> Result<Reread, WorkbenchError> {
    let scope = stored_scope(ports, current).await?;
    let Some(connection) = ports.fetch.config().slack(&current.connection) else {
        return Ok(Reread::NotConfigured);
    };
    // The material's own recorded grant must still name this exact channel:
    // another grant of the topic for the same channel does not stand in for
    // it, and a stored range that contradicts its grant is not read.
    let grant = current
        .grant
        .filter(|recorded| {
            permitted
                .grants(&connection.id)
                .iter()
                .any(|(id, granted)| id == recorded && granted.permits(scope.channel()))
        })
        .ok_or(WorkbenchError::Unavailable)?;
    let target = Target { connection, grant };
    Ok(
        match attempt(ports, member, &target, &scope, permitted).await? {
            Attempt::Fetched(found) => Reread::Found(Box::new(Reading {
                messages: found.rendered.messages,
                speakers: found.rendered.speakers,
                text: found.rendered.body,
                sha256: found.sha256,
                boundary: found.boundary,
                grant,
            })),
            Attempt::Failed(issue) => Reread::Failed(issue),
            Attempt::Reply => Reread::Failed(ConnectorIssue::InvalidResponse),
        },
    )
}

/// The conversation half of Import again, after the material's own refusals:
/// the stored range is read again (a record that does not parse is
/// `Unavailable`). Only a successful read changes anything: a new version
/// with an issue-free source that keeps the stored scope and label and
/// records the boundary observed now.
pub(super) async fn import_again(
    context: ImportContext<'_, '_>,
    current: &ConnectorSource,
    permitted: &PermittedChannelScopes,
) -> Result<ImportOnlineMaterialAgainWire, WorkbenchError> {
    let ports = context.ports;
    let stored = current
        .conversation
        .as_ref()
        .ok_or(WorkbenchError::Unavailable)?;
    let found = match reread(ports, context.principal_id, current, permitted).await? {
        // A result with no event is only true while the heads it was judged
        // at have not moved: the provider's reason must not outlive a
        // membership, topic, material or scope change.
        Reread::NotConfigured => {
            unmoved(
                ports,
                context.snapshot,
                context.material_id,
                context.scope_version,
            )
            .await?;
            return Ok(unconfirmed_import(ConnectorIssue::ConnectionNotConfigured));
        }
        Reread::Failed(issue) => {
            unmoved(
                ports,
                context.snapshot,
                context.material_id,
                context.scope_version,
            )
            .await?;
            return Ok(unconfirmed_import(issue));
        }
        Reread::Found(found) => found,
    };
    let connection = ports
        .fetch
        .config()
        .slack(&current.connection)
        .ok_or(WorkbenchError::Unavailable)?;
    let collected_at_micros = ports.clock.now_micros();
    let mut writes = Vec::with_capacity(4);
    let body = content(&mut writes, ports.ids, found.text);
    let marker = content(&mut writes, ports.ids, format!("sha256:{}", found.sha256));
    let reason = content(
        &mut writes,
        ports.ids,
        ONLINE_IMPORT_AGAIN_REASON.to_owned(),
    );
    let provider = content(&mut writes, ports.ids, connection.label.clone());
    let connector = ConnectorSource {
        kind: ConnectorKind::Slack,
        connection: connection.id.clone(),
        provider,
        boundary: found.boundary,
        collected_at_micros,
        version: Some(ConnectorVersion::ContentDigest),
        format: Some(OnlineFormat::Conversation),
        body_sha256: Some(found.sha256),
        issue: None,
        revision: Some(marker),
        grant: Some(found.grant),
        git: None,
        conversation: Some(ConversationSource {
            unit: stored.unit,
            scope: stored.scope.clone(),
            label: stored.label.clone(),
            messages: found.messages,
            speakers: found.speakers,
        }),
    };
    revise_imported(context, writes, body, reason, connector).await
}

#[cfg(test)]
mod tests {
    use super::*;

    fn budget() -> ConversationBudget {
        ConversationBudget {
            max_messages: 200,
            max_window_days: 7,
            max_chars: 200_000,
            max_response_bytes: 1_048_576,
            timeout_ms: 5000,
            max_requests: 24,
        }
    }

    #[test]
    fn minutes_round_trip_through_the_civil_calendar() {
        let micros = parse_minute("2026-11-10 09:12").unwrap();
        assert_eq!(minute_text(micros), "2026-11-10 09:12");
        assert_eq!(minute_text(micros + 59_999_999), "2026-11-10 09:12");
        assert_eq!(minute_text(0), "1970-01-01 00:00");
        assert_eq!(
            parse_minute("2024-02-29 23:59").map(minute_text).as_deref(),
            Some("2024-02-29 23:59")
        );
        for bad in [
            "2026-02-29 10:00",
            "2026-13-01 10:00",
            "2026-11-10 24:00",
            "2026-11-10 10:60",
            "2026-11-10T10:00",
            "2026-11-10 9:00",
            "1969-12-31 23:59",
            "２０２６-11-10 10:00",
        ] {
            assert_eq!(parse_minute(bad), None, "{bad}");
        }
    }

    #[test]
    fn a_window_is_judged_in_a_fixed_order() {
        let now = parse_minute("2026-11-10 12:00").unwrap();
        let ok = parse_window("2026-11-10 09:00", " 2026-11-10 11:00 ", now, &budget());
        assert!(ok.is_ok());
        let text = |result: Result<(i64, i64), WorkbenchError>| match result {
            Err(WorkbenchError::Invalid(code)) => code,
            other => panic!("{other:?}"),
        };
        assert_eq!(
            text(parse_window("soon", "2026-11-10 11:00", now, &budget())),
            MessageCodeWire::ConversationWindowFormat
        );
        assert_eq!(
            text(parse_window(
                "2026-11-10 11:00\n",
                "2026-11-10 11:05",
                now,
                &budget()
            )),
            MessageCodeWire::ConversationWindowFormat
        );
        assert_eq!(
            text(parse_window(
                "2026-11-10 11:00",
                "2026-11-10 11:00",
                now,
                &budget()
            )),
            MessageCodeWire::ConversationWindowOrder
        );
        assert_eq!(
            text(parse_window(
                "2026-11-10 11:00",
                "2026-11-10 12:01",
                now,
                &budget()
            )),
            MessageCodeWire::ConversationWindowFuture
        );
        assert!(parse_window("2026-11-10 11:00", "2026-11-10 12:00", now, &budget()).is_ok());
        assert_eq!(
            text(parse_window(
                "2026-11-02 11:59",
                "2026-11-10 12:00",
                now,
                &budget()
            )),
            MessageCodeWire::ConversationWindowTooLong { days: 7 }
        );
        assert!(parse_window("2026-11-03 12:00", "2026-11-10 12:00", now, &budget()).is_ok());
    }

    #[test]
    fn a_thread_link_names_one_first_message_of_the_chosen_channel() {
        let channel = "C0ABCDEFGH";
        let root = "1762765920.000100";
        let link =
            format!("https://fake-workspace.slack.test/archives/{channel}/p1762765920000100");
        for raw in [
            root.to_owned(),
            format!("  {root} "),
            link.clone(),
            format!("{link}?thread_ts={root}&cid={channel}"),
        ] {
            assert_eq!(
                parse_thread_link(&raw, channel).unwrap().root,
                root,
                "{raw}"
            );
        }
        assert_eq!(
            parse_thread_link(&link, channel).unwrap().origin.as_deref(),
            Some("https://fake-workspace.slack.test")
        );
        let sentence = |raw: &str| match parse_thread_link(raw, channel) {
            Err(WorkbenchError::Invalid(code)) => code,
            other => panic!("{other:?}"),
        };
        assert_eq!(
            sentence(&link.replace(channel, "C0ZZZZZZZZ")),
            MessageCodeWire::ConversationLinkOtherChannel
        );
        assert_eq!(
            sentence(&format!(
                "https://fake-workspace.slack.test/archives/{channel}/p1762766040000200?thread_ts={root}&cid={channel}"
            )),
            MessageCodeWire::ConversationLinkIsReply
        );
        for bad in [
            "",
            "hello",
            "1762765920",
            "https://x.test/archives/C0ABCDEFGH/p12",
            "\u{7}1762765920.000100",
            "https://x.test/archives/C0ABCDEFGH",
        ] {
            assert_eq!(
                sentence(bad),
                MessageCodeWire::ConversationLinkInvalid,
                "{bad:?}"
            );
        }
    }
}
