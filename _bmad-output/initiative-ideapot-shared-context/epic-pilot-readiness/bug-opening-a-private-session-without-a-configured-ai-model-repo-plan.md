---
title: 'Say that AI is not set up when a private session cannot open for that reason'
type: 'bugfix'
ticket: '34'
created: '2027-01-01'
status: 'done'
baseline_revision: 'ceb2884f9c5a4d0594b0888a825432746994e09f'
route: 'oneshot'
route_source: 'auto'
risk: 'low'
review: 'quick'
review_source: 'pinned'
lenses_ran: ['quick']
review_loop_iteration: 0
context: []
---

<frozen-after-approval reason="human-owned intent — do not modify unless human renegotiates">

## Intent

**Problem:** With no usable AI model setup (model, model name, question limit or context budget), opening a private session answers the general `Denied` refusal and the screen tells the participant to check the session settings, which they cannot change.

**Approach:** Give this case its own refusal code, said only to a member of the topic, and word it on the screen in Korean and English: AI is not set up on this server and an administrator has to set it up. Every other failure keeps the present text, and the answer to a person without access to the topic does not change.

</frozen-after-approval>

## Implementation Notes

Oneshot: one server check, one wire code with its two sentences and two screen paths.

- `crates/wire/src/message.rs`: `MessageCodeWire::AiNotConfigured`.
- `crates/web/src/routes.rs` `open_topic_ai_session`: the setup check still comes first. A member of the topic gets `AiNotConfigured`; anyone else, a missing topic and an id that does not parse get `Denied` as before. A failed access read also gets `Denied`.
- `crates/web/src/assistant_forms.rs` `not_opened_message`: used by both paths, the open button (`private_facilitator.rs`) and asking without a session (`session_not_opened`).
- The sentences live in the refusal catalogs and reach the screen through `Msg::Refused`; no new `Msg`.
- `ask_topic_ai` on an existing session of a server that lost its model still says `AiUnavailable`: outside this ticket.
- `crates/server/tests/ai_not_configured_access.rs` covers a server with no model (added after review); `ai_input_budget_config.rs` covers the missing budget.

## Review Triage Log

Quick review, one pass: medium 1, others 0.

- medium, patch: no server test opened a session with no model, so removing the `ai_model` check would have left the tests green. Added `ai_not_configured_access.rs`: a model-less server answers a member `AiNotConfigured`, and an outsider, an unknown topic and a bad id `Denied`.

## Auto Run Result

Built on 2027-01-01 in the devcontainer.

- Web tests 1598 and wire tests pass; the two server tests pass; clippy (server features and wasm) is clean; `cargo xtask verify` passes.
- On a release build with the Turso dev backend and no `OPENAI_API_KEY`, asking privately and the open button both showed the new sentence, in English and in Korean.

## Verification

**Commands:**
- `cargo test -p ideapot-server --test ai_input_budget_config` -- a member gets `AiNotConfigured`, others `Denied`, nothing is committed and the model is not called
- `cargo test -p ideapot-web --features server --lib` -- both languages say the new sentence for the new code and the present one otherwise
- `cargo xtask verify` -- all guards pass
