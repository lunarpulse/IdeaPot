---
title: '15.2 Server refusals travel as closed codes; the screen words them from its catalog'
type: 'feature'
ticket: '2'
created: '2026-12-22'
status: done
route: 'full'
route_source: 'auto'
risk: 'high'
review: 'full'
review_source: 'auto'
context: ['{project-root}/CONVENTIONS.md', '{project-root}/_bmad-output/initiative-ideapot-shared-context/epic-locale-completion/epic-locale-completion.md']
warnings: []
deferred: []
---

<intent-contract>

## Intent

**Problem:** The HTTP and server function boundary still carries English refusal sentences. The web classifies them by comparing the text (`machine_text` constants, `SERVER_FIELD_ERRORS` tables, `message.contains`), so a Korean screen shows an English sentence or loses the refusal's meaning, for example the stale handoff re-delivery refusal that embeds export numbers in prose.

**Approach:** one closed `MessageCodeWire` with typed arguments is the whole vocabulary of a refusal. The application error enums carry the code (`Invalid(MessageCodeWire)`), the web server layer answers with it in the error payload `data` (message = the code's name, never shown, never read), and the HTTP routes answer with the same body as `ErrorEnvelopeWire`. The web decodes the payload into a `Rejection` and words it from two exhaustive catalogs (`refusal_en`, `refusal_ko`). A code this build does not know decodes to no code and shows one generic localized refusal. A missing and an out-of-scope target answer with the same code, status and body.

## Boundaries & Constraints

**Always:** the vocabulary is closed and versioned (`RefusalWire { schema_version, code }`); a code with arguments serializes as `{"Name": {"argument": value}}`; the catalogs have no wildcard arm, so a new code without a sentence does not compile; the HTTP error body of every route a screen reaches (`/api/topics/{id}/attachments`, `/original`, the auth layer's Origin and 401 answers) is that one envelope; the English sentences stay what the English e2e already asserted wherever a code has a unit sentence; a re-delivery refusal carries only the code and export numbers.

**Never:** a sentence in a refusal body; a fallback from an unknown code to the server's text; classification of a server error by its message or by `ServerFnError::new(`; a different response for a missing and an inaccessible topic or material.

## Code Map

- `crates/wire/src/message.rs` (code vocabulary, envelope, `refusal_details`, `refusal_token`, `refusal_code`, round-trip and unknown-code tests), `connector.rs` (pre-checks return codes, sentence constants removed), `lib.rs` (old `ErrorCodeWire` and message envelope removed).
- `crates/application/src/services/refusal.rs` (`Refuse` maps every domain error enum to a code), the service files (`Invalid(MessageCodeWire)`), `testkit/**` and `tests/**` (assert exact codes and arguments).
- `crates/server/src/attachments.rs` (JSON envelope for every refusal: `NotFound`, `Unavailable`, `InvalidRequest`, `UnsupportedOriginal`, `OriginalTooLarge{kind}`, `NotOriginalOf{kind}`), `auth.rs` (Origin envelope, 401 body with `details`), `tests/support/refusal.rs` and the `*_access.rs` tests.
- `crates/web/src/refusal.rs` (`refused`, `Rejection`, `rejection_of`), `i18n/refusal_en.rs`, `i18n/refusal_ko.rs`, `Msg::Refused`.
- `xtask/src/experience.rs` (R1, the two catalog files in `CATALOG_FILES`), `e2e/support.ts` (`refusalCode`, `expectUnknownTarget`), `e2e/handoff-redelivery.spec.ts` and the specs that read a refusal's raw body.

## I/O & Edge-Case Matrix

| Situation | Behaviour |
|---|---|
| Korean screen, stale preview of Export 1 after Export 2 re-delivered it | Response body: `RedeliveredAs { export: 1, by: 2 }` only; the Korean catalog words it; no English sentence on the screen |
| Code this build does not know, another schema version, or a body without a code | one generic localized refusal; the protected content is still removed |
| Missing topic, inaccessible topic, malformed id, caller without a session | identical status and body (`TopicUnavailable` for the topic read and the workbench command, `NotFound` for the other server functions and the HTTP routes) |
| Missing and hidden material download | identical status and body (`NotFound` envelope) |
| Upload refusals | JSON envelope with the code and its `kind`; no plain-text body |
| Web production code builds `ServerFnError::new(..)` or reads a server error's `message` outside `refusal.rs` | gate R1 fails |

## Tasks & Acceptance

- [x] wire vocabulary, envelope and tests
- [x] application error enums, `Refuse`, services; application, testkit and adapters tests assert codes
- [x] HTTP routes answer with the envelope; identical-response assertions for a missing and an inaccessible topic and material
- [x] web catalogs and `Rejection`; gate R1 with self-test fixtures; catalog files in `CATALOG_FILES`
- [x] e2e: Korean stale re-delivery preview; raw-body assertions read the code, not an English sentence
- [ ] run the checks below and fix what they report

**Acceptance Criteria:**
- Given a Korean client previewing Export 1 after Export 2 re-delivered it, the answer carries only `RedeliveredAs { export: 1, by: 2 }` and the screen shows the Korean sentence.
- Given an unknown code, the screen shows the generic localized refusal.
- Given a missing and an inaccessible topic or material, the responses are identical.
- `cargo xtask experience-check` finds no server sentence reaching the screen.

## Implementation Notes

- A message is only the code's name. `ServerFnError`'s `Display` includes the payload `data`, so the server tests compare the rendering of `refusal(code)` (`tests/support/refusal.rs`), which is strict on the code and on every argument.
- Test sentences were mapped to codes by the catalog's English text plus the diff of the services; where one sentence names two fields (`the reason`, `the purpose`) the file's own service decides the field.
- `connector_scope` keeps its CLI sentences: it never reaches a screen.

## Plan Change Log

## Review Triage Log

## Design Notes

The topic read and the workbench command refuse with `TopicUnavailable` (the frame's refusal); understanding, agreement and every other server function refuse a target the member may not know with `NotFound`. Both are one code per family, so no response says which of missing or out of scope it was.

## Verification

- `cargo check` and tests of `ideapot-wire`, `ideapot-application`, `ideapot-web` (server and web features), `ideapot-server` (including `attachment_access` and the `*_access` suites), `cargo xtask experience-check [--self-test]`, fmt and clippy, `typecheck` of `e2e`, then `handoff-redelivery.spec.ts` and the specs that read a refusal's body.

## Review Triage Log

### 2026-12-22 — Review pass
- verdicts: 13 findings — patch 13
- findings:
  - `[P1]` `[patch]` Uncoded errors became definite; they are unknown outcomes again.
  - `[P1]` `[patch]` An uncoded refusal kept a protected panel visible; it clears it.
  - `[P2]` `[patch]` Session port, malformed topic id, unknown code wording, handoff settle, job frame arguments, Origin refusal, upload 401/403, extractor rejections, the history guard and the R1 gate (eleven findings).

## Auto Run Result

**Summary.** Refusals cross the server boundary as closed codes; the web words them from its catalog.

**Verification.** clippy (pg features and wasm), workspace tests, memory/Turso/PostgreSQL conformance, xtask verify and the Turso compose e2e (381/381) passed at 492c0be; on PostgreSQL every spec that failed in the full run passed in the reruns.
