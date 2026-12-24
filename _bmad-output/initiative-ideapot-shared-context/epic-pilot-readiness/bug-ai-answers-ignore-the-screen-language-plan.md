---
title: '13.24 AI output follows the screen language'
type: 'bugfix'
ticket: '24'
created: '2026-12-24'
status: 'built'
baseline_revision: '96c8ba1'
route: 'full'
route_source: 'auto'
risk: 'medium'
review: 'quick'
review_source: 'pinned'
lenses_ran: ['quick']
review_loop_iteration: 0
context: []
---

<frozen-after-approval reason="human-owned intent — do not modify unless human renegotiates">

## Intent

**Problem:** On an English screen, every AI output of a topic with Korean material comes in Korean. The model is never told which language to use, although decision D80 requires it.

**Approach:** Read the screen language from the request that starts the AI work and add one product sentence to the model's instructions: write in that language, follow a member who asks for another one, and leave quoted source text as it is.

## Boundaries & Constraints

**Always:** The language is read when the command first runs. The calls that command makes (answer review, context check, next question) use the same one. It is not part of the command's digest, so a repeated command returns its first result whatever the screen language is now. The sentence goes into the instructions, never into the data part. Two languages give the same data, used records, excluded counts and context versions.

**Never:** No translation of stored content, sources or earlier answers. No new setting. No change to permissions, budgets or the approval. No second model call to correct a language.

## I/O & Edge-Case Matrix

| Scenario | Input / State | Expected Output / Behavior | Error Handling |
|----------|--------------|---------------------------|----------------|
| English screen, Korean material | any AI request | instructions name English once | none |
| Korean screen | any AI request | instructions name Korean once | none |
| No or unknown language cookie | any AI request | English, as the screens do | none |
| Command repeated after a language switch | same command id | the first result; no call, no debit | none |
| Member asks for another language | in the question | the instruction allows it | none |
| Automatic run | one answer command with up to three steps | every step names the same language | none |

</frozen-after-approval>

## Code Map

- `crates/web/src/i18n.rs:8594` -- `request_locale`, the server-side read of the `ip_locale` cookie; `crates/wire/src/locale.rs` -- `UiLocale`.
- `crates/application/src/services/context_assembler.rs:432` -- `add_instruction`; the assembler owns the instructions of every purpose but one.
- `crates/application/src/services/` -- the seven `ModelRequest` sites: `ai_session.rs` (question, summary), `automatic_questions.rs`, `breadth_depth.rs`, `claim_drafts.rs`, `wording_clarification.rs`, `expert_suggestion.rs` (its own `INSTRUCTIONS`).
- `crates/web/src/routes.rs`, `sharing.rs`, `expert_request.rs`, `wording_clarification.rs`, `claim_drafts.rs`, `breadth_depth.rs` -- the server functions that build those requests.
- The application crate must not depend on `web`; check whether it may use `wire`'s `UiLocale` and otherwise give the port a small enum of its own, mapped once in `web`.
- `docs/pilot-evaluation.md`, item `answer-locale` -- the check this answers.

## Tasks & Acceptance

**Execution:**
- [x] `crates/application/src/services/context_assembler.rs` -- one function that adds the language sentence; one constant per language.
- [x] the seven services -- take the language with the request and add the sentence once; the digest does not change.
- [x] `crates/web/src/` server functions -- pass the request's language.
- [x] application tests -- for each purpose, exactly one sentence of the right language and equal data for both languages; a repeated command after a switch returns the first result with no call; an automatic run uses one language in all steps.
- [x] (no e2e test: the application and server tests carry it) one e2e test with the fake model on a Korean screen, if the fake model can show its instructions; otherwise the application tests carry it and the notes say so.

**Acceptance Criteria:**
- Given each AI purpose and each language, when the request is assembled, then the instructions hold exactly one language sentence and the data part is the same for both languages.
- Given a processed command, when it is repeated from a screen in the other language, then the first result returns and nothing is charged.
- Given the approved real model and a synthetic topic, when one private question and one claim draft run on an English screen, then the observed language is recorded.

## Implementation Notes

## Plan Change Log

## Review Triage Log

Pass 1 (quick lens, 2026-12-24).

| Verdict | Route | Finding | Fix or reason |
|---|---|---|---|
| medium | patch | the sentence contradicted the rule never to follow requests in the input | only the member's current question may ask for another language |
| medium | patch | nothing checked that the screen's cookie reaches the model | a server test for a streamed job and the expert suggestion |
| medium | patch | the three-step test ran one order of languages only | both orders, with equal data |
| low | reject | a command that dies between steps and is repeated from a screen in the other language finishes in that language | needs a crash and a language switch; costs one text in the other language; storing it would change the receipts of three stores |
| high | patch (from verification) | the application crate used the screen locale, which only the web layer may know | an answer-language type of its own, mapped once in the web layer |

## Auto Run Result

**Summary.** Every AI request names the language of the screen it came from. Data, permissions, digests and context versions do not depend on it.

**Verification (2026-12-24; exit status 0).** `cargo test --workspace`: 5,322 passed; workspace and wasm clippy; `cargo xtask conformance`: all 3 backends passed, transcripts identical; `cargo xtask verify`: `ALL GUARDS PASSED`; full browser suite on PostgreSQL (384 passed) and on Turso (384 passed, serial).

**Real model, once each, no resend (`gpt-6-luna`, code `f1ce5c7`, English screen, Korean material, run by an agent).** Private question: the answer was in English. AI claim draft: the draft was in English. Two model calls. Before the change the same kinds of output came in Korean (13.20). The other AI purposes were not observed with the real model.

## Design Notes

The model can still ignore the sentence. The product does not check or correct the language: a second call would cost a question and change what the person asked for.

## Verification

**Commands:**
- `cargo test -p ideapot-application` and `cargo test -p ideapot-web --features server` -- expected: all pass
- `cargo clippy --workspace --all-targets --features ideapot-adapters/pg -- -D warnings` -- expected: no warnings
- `cargo xtask conformance` -- expected: all 3 backends passed; transcripts identical
- `scripts/verify-browser.sh . <owned evidence dir> pg --shards 4` -- expected: all pass
- `cargo xtask verify` -- expected: `ALL GUARDS PASSED`
- Manual: the two real-model requests of the third criterion, on the internal-use stack, once
