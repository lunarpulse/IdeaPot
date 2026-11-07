// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! Client relay: the questions the team keeps for the client and what the
//! client actually said, recorded by topic members (FR-25).
//!
//! Every client relay fact of one topic lives on that topic's own relay stream
//! (`client_relay_stream_id`), never on the topic stream. Keeping a question
//! or recording an unmarked answer or opinion never moves the topic version,
//! the agreement or the official content. Question numbers and statement
//! numbers each count from 1 in relay-stream order and never change; answers
//! and opinions share the statement numbers. The client has no account: the
//! speaker is display text, and the author and recorder are the members who
//! wrote the record.
//!
//! A team interpretation is a claim that cites client statements
//! (`claim::ClientStatementCitation`); `cite_statements` resolves the
//! statement numbers a member chose against this relay state. The relay never
//! records interpretations itself.
//!
//! A recorder may mark, at recording time only, which of this topic's claims,
//! invariants or decision the client's words change (D5: the recorder picks;
//! nothing is inferred). A marked statement is the source of one
//! `ClientStatementRecorded` change cause (`context_cause`) that the same
//! batch advances the topic context with.
//!
//! Nothing is deleted or overwritten (D6-A). A transcription error is
//! corrected by the member who recorded the statement, with a reason, as a
//! new wording version of the same statement (`ClientStatementCorrected`);
//! the earlier wording stays as a past version. What the client said later
//! is a new statement that supersedes the earlier one
//! (`ClientStatementRecorded::supersedes`); the earlier one stays as what the
//! client said earlier. When the corrected or superseded statement had moved
//! the topic context or is cited by a current interpretation, the same batch
//! advances the context with `revision_cause`.
//!
//! The team also records that a member relayed a kept question to the client
//! (`ClientQuestionRelayed`: how and on which UTC date) and, against the
//! question's latest relay, that the client has not responded
//! (`ClientNoResponseRecorded`, with a reason). Relay numbers and no-response
//! numbers each count from 1 in relay-stream order, apart from question and
//! statement numbers. A recorded no response is not a statement, an answer,
//! an agreement or an acceptance, and never moves the topic context. A
//! question's status (`ClientRelayState::question_status`) follows from these
//! records alone: no clock, deadline, elapsed time, reading, team agreement
//! or officialization ever changes it, and only a recorded client answer
//! ends "unconfirmed by client".
//!
//! A member also records that they relayed the current official result to
//! the client (`ResultReviewRelayed`): which official version (its record's
//! event id and versions), its official standing at that moment, how and on
//! which UTC date. Nothing is sent from the system, and a relay is never the
//! client's response or acceptance. Result relay numbers count from 1 in
//! relay-stream order, apart from every other number, and the relayed
//! official version never decreases. Whether a relay is still current
//! follows from `result_relay_currency` alone.
//!
//! Against one result relay, a member records the client's explicit review
//! response (`ClientReviewRecorded`): accepted, accepted with conditions,
//! not accepted or changes requested, in the client's words, with who said
//! it, how and on which UTC date, and optionally one topic-members material
//! at its current version as evidence. A response binds to the relay's
//! official version only. Review numbers count from 1 in relay-stream order,
//! apart from every other number. A relay has at most one current response:
//! a later response must name the current one it replaces, as the client's
//! later response or as its recorder's correction (with a reason), so the
//! last response of a relay is its current one and nothing is deleted. Only
//! a recorded response is ever the client's review: no silence, time,
//! relay, team agreement or officialization is (`client_review_for`). A
//! response that did not accept or requested changes may mark what it
//! changes (`review_context_cause`), like a client statement.

mod decide;
mod events;
mod state;

pub use decide::*;
pub use events::*;
pub use state::*;
