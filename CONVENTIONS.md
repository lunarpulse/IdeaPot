# IdeaPot Conventions

## Naming Lexicon

| Concept | Pattern | Example |
|---------|---------|---------|
| Command | `VerbNoun` | `AddComment`, `PinGrounding` |
| Event | `NounVerbed` | `CommentAdded`, `GroundingPinned` |
| Port trait | `NounVerbPort`; single-purpose ports may use `NounPort` shorthand | Multi-verb: `LedgerWriterPort`, `LedgerReaderPort`; shorthand: `ModelPort`, `ClockPort` |
| Adapter | `PrefixNoun` | `PgLedger`, `RustainModel` |
| Wire DTO | `NounWire` | `CommentWire`, `SessionWire` |
| Service | `NounService` | `ConvergenceService` |

### Forbidden Verbs

The following verbs are **banned** in command/event names (fail review):

`Create`, `Delete`, `Update`, `Change`, `Post`, `Fetch`, `Load`, `Do`

Use domain-specific verbs instead: `Add`, `Remove`, `Amend`, `Pin`, `Open`, `Close`, `Submit`, `Approve`, `Reject`.

## Optimistic / Authoritative Table

| Layer | Consistency | Notes |
|-------|-------------|-------|
| `kernel` | Authoritative | Primitives are the single source of truth |
| `wire` | Optimistic | DTOs may lag behind domain; canonical codec governs |
| `domain` | Authoritative | Pure, deterministic, replay-safe |
| `application` | Authoritative | Orchestrates domain via ports |
| `adapters` | Optimistic | External systems; may fail, retry, degrade |
| `web` | Optimistic | Client state is a projection; server is authoritative |

## Crate Features

- Use **kebab-case** for feature names: `test-kit`, `pg`, `llm`, `sandbox`.
- Migrations: `NNNN_name.sql` — sequential numbering, never timestamp-prefixed.

## Dependency Rule

```
kernel ← wire ← {domain, ports} ← application ← {adapters, server, daemon, cli}
```

- `domain` depends only on `kernel` (never `wire`).
- `adapters` depends on `application`(ports) + `kernel` + `wire` (never directly on `domain`).
- `web` = `kernel` + `wire` (+ `application` under the `ssr` feature).
- Composition roots (`server`, `daemon`, `cli`) see everything.

## Gate registry

The fail-closed gate registry lives in `xtask/src/gates/` and is the single
source of truth for every D29 / anti-vacuous gate in the project. It is a
CI-only ledger: it is consulted by `cargo xtask verify` and by the `xtask`
test suite, never on a request path.

### Per-story Definition-of-Done obligation

Every gate-bearing story (Epics 2–11) MUST, in the same PR that lands its
gate:

1. Add a `GateId` variant (or confirm an existing seeded variant) and a
   matching `REGISTRY` entry.
2. Flip the entry's `status` to `Implemented`.
3. For `Port` gates, attach a `SuiteRequirement::Suite(Some(MutationEvidence {
   two_pole_test: "..." }))` naming a real, discoverable two-pole test.
4. Make the named two-pole test **discoverable**: place it under a path listed in
   `TWO_POLE_TEST_SEARCH_PATHS` (`xtask/src/gates/mod.rs`) so the registry's
   source-scan locates the `#[test] fn <name>`. A rename or deletion removes the
   source match and reds CI. The named test MUST be **default-on** — never
   feature-gated (`#[cfg(feature = "atdd_red")]`), `#[ignore]`d, or async-attributed
   in a way the scan cannot see; a discovered-but-non-executing test is a vacuous
   green. (`KNOWN_TWO_POLE_TESTS`, the former hardcoded allowlist, was removed in
   1.1b — do not reintroduce an allowlist.)

The compile-time `_exhaustiveness_witness` ensures a new `GateId` variant
without a matching arm is a hard build break (`E0004`). The registry checks
ensure an `Implemented` `Port` without evidence, a `Pending` entry past its
epic, or a missing registry entry turns CI red.

### Epic closeout watermark

`COMPLETED_THROUGH_EPIC` in `xtask/src/gates/mod.rs` is the source-level
watermark for the highest fully-shipped epic. Bumping it is a named step in
the epic closeout / retrospective ritual; `check_watermark_consistency()`
reds if `sprint-status.yaml` and the const disagree.

### Epic-end seam review

An epic whose entries each ran a single-lens review gets one more review after its
last entry: a read-only reviewer over the epic's whole diff, looking only at the
seams no entry's tests see: state shared by two entries (receipts, visits,
disclosures), focus and scroll across screens, the header and scroll owner at
every width, and late responses that outlive the screen that asked. Its findings
are triaged in the retrospective's evidence, not in an entry plan. Epic 12's
`RetroSeams` found four defects this way (A21-A24) that none of the entry reviews had seen.

### Delegated edits

When an agent only edits and the orchestrator compiles, the agent's checklist is:

- end a tail expression that holds a guard with `;` (`if let Ok(mut x) = sig.try_write() { .. };`), or the guard outlives its value (E0597);
- after removing an import, a function or a constant, search the file for its remaining uses;
- never shadow a helper's name with a local;
- in e2e, name every changed spec in the report so the orchestrator can run `check:helpers` and `typecheck` on them.

The orchestrator runs every compiler, formatter and test; an agent's report of "should compile" is not evidence.

## Command Palette & Shortcut Registration

The command palette (`⌘K`) is retired from the product (D68): the shell neither
renders nor registers it, and a primary action does not need a palette entry.
`components/command_palette.rs` and its `CommandRegistry` are preserved with
their tests (`legacy_shell_tests`), so a later keyboard center is a new decision,
not a revival of the rule that every primary action registers a palette entry.

## Styling & Design Tokens

The project uses **Tailwind v4** (CSS-first, no `tailwind.config.js`).
`style/tailwind.css` declares only DESIGN `--ds-*` custom properties in its
`@design-tokens` block. There is no `@theme` block. `@import "tailwindcss"` and
`@source` remain for preflight and preserved legacy modules; generated CSS
may therefore contain Tailwind's own variables.

**Source of truth:** the `colors:` and `typography:` YAML frontmatter in
`_bmad-output/initiative-ideapot-shared-context/ux-ideapot-shared-context/DESIGN.md`.
Fix the source before adding a token. Names remain `--ds-color-X`,
`--ds-space-X`, `--ds-radius-X` and `--ds-type-R-P`, with DESIGN values.
Product modules use DESIGN component classes (`screen`, `action-control`,
`input-control`, `feedback-message`, …), never Tailwind utilities.
The `@design-components` block reads only declared `--ds-*` tokens.
Outside that block only element/universal rules are permitted; `html` reads
the DESIGN body font, surface and primary ink. C6 rejects `@theme`, token
declarations outside the token block, undeclared/non-DESIGN `var()` references
anywhere, and class selectors outside the component block.

### Constraints (enforced)

1. **No raw hex colors in component Rust source.** The `scan_raw_hex_colors`
   xtask gate (run by `cargo xtask verify`) rejects any `#RRGGBB` literal in
   `.rs` files under `crates/web/src/`. Components use DESIGN component
   classes, which read `var(--ds-*)` — never inline hex. (UX-DR1, AR-2.)

2. **Focus ring is sacred.** The DESIGN 3px focus rule and `.skip-link` are
   enforced by `assert_a11y_css_floor`, together with reduced motion and the
   absence of OS colour-scheme media queries. The old global 2px focus rule
   is removed. (UX-DR21, NFR-6.)

3. **`@source` scan path.** Tailwind detects utility classes by scanning
   `crates/web/src/**/*.rs` (the `@source` directive in `style/tailwind.css`).
   A utility class used outside that path (or dynamically constructed) will
   not be generated — use static class strings.

4. **No dark mode (D68).** There are no `.dark` token overrides or dark
   component rules. Never add dark-specific utility classes or OS
   colour-scheme media queries. (UX-DR2, D68.)

5. **Closed color palette.** Only DESIGN.md-declared colors appear in the
   DESIGN token block. The hex scanner enforces 6-digit `#RRGGBB` form.
   Adding a color requires updating DESIGN.md first.

### Experience gate

The shared browser floor in `e2e/support.ts` is blocking: F1 requires 44×44px
targets; F2 a DESIGN 3px focus ring with 3:1 contrast; F3 text contrast of
4.5:1 (3:1 for large text); F4 control boundaries at 3:1 and fully opaque
elements/ancestors; F5 requires viewport overlap, no clipping and an uncovered
center after focus scrolls a control into view. A skip link hidden until focus
must pass after focus. Disabled controls retain their size/contrast checks.
Never add `exclude` regions or per-screen floor exceptions: fix the markup or
DESIGN class use instead. Changing DESIGN token values requires approval.

`GATE_SCREENS` is the single fourteen-surface inventory; `primaryActionOf`
owns primary-action locators for both gate and existing budget callers.
When adding a surface, update these tables and the inventory assertions
against `NAMED_COMPONENT_SCREENS`, not separate selector lists in specs.
Structure selectors, disclosure expansion and planted browser controls live
in support only. The gate measures the whole `body`, including shell, nav,
header and work mode, at 1440×900 and 390×844 in Full work. Simple-view
assertions remain in the work-mode suite.

Budget thresholds (2700px / 1 input / 8 buttons / 15 tab stops) and repeated
action names are report-only, not extra blocking criteria. Contract rows use
the seeded demo topic and `jimin`, a fresh Full-work context at 1440×900,
assistance closed, area readiness and settled attention. Count real `Tab`
steps from the skip-link landing, at most 60, and report an unreachable
action as `null` / `over`. Preserve spec-data rows with their origin and
visible context counts. Reports and attachments allow no UUIDs or topic
titles. `experience-report.mjs` writes JSON/Markdown under `e2e/test-results/`.
Task measurements are report-only too: a `task-…` attachment (one task's
scripted minimum actions or the controls visible in the private panel, against
its target, with its context and viewport) lands in the report's "Task action
counts" table and never changes a test's result. So does a `screen-measure-…`
attachment (`support.ts` `reportLayout`: `{ measure, px, target, viewport,
context }`, a height or a position in px such as the header's height or where
the decision's statement opener ends, no UUID or title), which lands in the
last section, "Layout measurements (report only)", and in the JSON's `layout`.
Each report prefix (`budget-`, `same-named-`, `task-`, `screen-measure-`) is
one no other attachment name starts with (progress-tracer.spec.ts's own
`layout-…` attachments are not the report's), and an attachment under one of
them whose body lacks that kind's shape is a reporter error naming the
attachment and the shape, which fails the run.


## UI Text Catalog & Locale

- Every user-visible sentence of a product module is a `Msg` of
  `crates/web/src/i18n.rs`; `i18n/en.rs` and `i18n/ko.rs` map every variant with
  a wildcard-free `match` (a missing Korean value fails to compile). Key names
  are `<area><element><role>` (`SignInHeading`, `TopicUnavailableBody`); an
  area is a product concept, never a surface code (`S-01`..`S-12`) or a storage
  or transport word. Arguments are typed values and are never translated.
- English values of sentences that existed before are byte-identical to the old
  literals; there is no raw-text fallback. Only an approved decision that names
  the sentence changes one (12.25 S8: `StateHeld`, `CheckHeld`, `StateLimit`,
  `MeaningUnclear`/`MeaningUnclearFor` and `ContextChangeHeading`); its index
  stays.
- The locale (`ip_locale` cookie, English default) only selects text, the page
  title and `html lang`. It never appears in a `#[server]` function, a wire
  DTO's content, an authorization decision or a context version
  (static rules L1 and L2).
- A refusal is a message code (`ideapot_wire::MessageCodeWire`) in the error
  payload `data`, built by `refusal::refused`; the status and `message` stay
  as they were and every refusal of one read carries the same data. The screen
  chooses its sentence from the decoded code (`refusal::topic_read_refusal`),
  never by comparing the message text. Another surface adds a variant and uses
  `refused`.
- `cargo xtask experience-check` follows the non-test module tree from
  `crates/web/src/lib.rs`; every product module receives both class and text
  checks. The closed `PRESERVED_LEGACY` list excludes only `components/**`
  and `routes.rs::ChromeModal` (including its impl). Missing preserved paths
  or items fail with `LEGACY`; never add product modules to that list.
  Test modules and test-support files are excluded. The two catalog files
  and `machine_text.rs` receive surface-code checks only.
- Server-only items and statements (`#[server]`, positive
  `#[cfg(feature = "server")]`) receive T4 only. `document::eval` argument
  literals are exempt from T3, not T4.
- `machine_text.rs` holds only non-visible comparisons, field names, wire and
  protocol tokens and DOM selectors. Use fully qualified
  `crate::machine_text::X`: M1 forbids its use inside `rsx!`, and M2 forbids
  importing it with `use`. Existing comparison semantics stay unchanged.
- T5 rejects surface codes in non-test string literals under
  `crates/{application,domain,server,adapters,wire,kernel}/src`, excluding
  `application/src/testkit/` and documentation comments. Server sentences
  stay English; only parenthesized surface codes are removed. Anchors,
  screen values, keys, ordering and read rules do not change.
- The same check matches the experience contract's named components: each of the
  19 names in the first column of EXPERIENCE.md's Component Patterns table is a
  `data-component` value of a scoped module (N1), and the keys of
  `NAMED_COMPONENT_SCREENS` in `e2e/support.ts` are exactly those names (N2), so
  the e2e opens every named component on the screen that uses it. A new named
  component in the contract therefore needs its marker and its e2e screen.

## App shell

- Every route renders inside `app_shell::AppLayout`: a skip link (first tab stop,
  target `#main-content`), the workspace navigation for a signed-in person (an
  app bar with the product name and the display language for a signed-out
  visitor), the context header of a topic the viewer may open, the screen in
  `#main-content`, and an error boundary around the screen. Surfaces keep their
  own `main`; the shell adds no second landmark.
- The browser's `WorkModeState` lives in `App`, above routing and access epochs.
  `ShellFrame` provides `WorkModeScope` and the frame-owned `HeldInputs`
  registry; it applies only on signed-in screens, never sign-in. Exactly one
  `#work-mode` is outside `main`: the last child of a topic header's tool bar
  (the bar being the header's last child), or standalone
  before `#main-content` when no topic header is available. Its state is not a
  live region: `#work-mode-announce` speaks only after an explicit switch, never
  after initial rendering or a move between header and standalone placement.
  The fixed `work-mode*` ids must never be used as a form's base.
- A topic is named by the shell (navigation, context header, page title, the
  language form's return path) only when its id is in the viewer's own
  `list_topics_reflected` result — the one AD-8 source (`workspace_nav::nav_model`).
  An unlisted, missing or malformed id, a loading list, a failed read and a topic
  whose frame shows its refusal (`context_header::RefusedTopic`, told by the
  frame in the render that shows the refusal, because the list is read again
  only after the refusal reached the frame's reads) are the same shell. The
  state lives in the `ShellFrame`. A reset of the live connection (an access
  recheck, an unreadable frame, a closed connection) raises the live epoch,
  which `live_updates::use_minimum` hands to every read that follows it
  (`Minimum { cursor, reset }`), so each of them reads again once; a classified
  refusal (a coded one, a 401 included) of a read the frame latches clears the
  protected screen, the drafts and the selections in the same render, and a
  transient failure of such a read keeps its last read and says it is not
  current (`ReadState` keeps the last read on an unclassified error). The reads
  outside the latch (the navigation's topic list, a material's open body, the
  shares the person sent and received) follow the live minimum too and read
  again for a reset, but they hold no last read through a failure: they drop
  what they showed and say so (or name nothing), whether the failure is
  classified or not. Nothing is remounted: a remount would lose
  every draft and every request with an unknown outcome at each network drop.
- A screen's live read puts at most one request of the same read on the wire at
  a time (single flight): a change, a `Read again`, a mark confirmation or a
  reset that arrives during the read folds into one trailing read after it,
  with the newest minimum, and it must not leave an answered-late or superseded
  request behind — the browser allows six connections per host and the event
  stream takes one, so a page with several unanswered reads cannot send its next
  navigation or form request. Such a read also never waits indefinitely for the
  live connection's first frame: it waits for it (one read at that cursor, not
  a read without a minimum followed by one with it) and falls back to one read
  without a minimum after a bounded time. An answer that was sent before a
  reset is not applied. `live_updates::ReadFlight` provides this behavior for
  the home topic list, expert request lists and topic-frame panel reads;
  `attention::HomeReads` remains the home attention implementation. The
  navigation topic list and the frame's topic and workbench reads are outside
  that shared helper. The full home attention read returns or fails with the
  existing `unavailable` error within 20 seconds on the server; the browser does
  not abort its request. A database statement already executing may finish
  before its connection is returned to the pool.
- e2e: never read a response body outside the `waitForResponse` predicate
  (`readyResponse`/`responseText` in `e2e/support.ts` read it once there; a
  navigation discards the bodies of the old document and Playwright caches
  none). A test that expects a `New for you` announcement first waits for the
  frame's first applied read (`attentionText` or the spec's `topicAttention`),
  because the first applied list announces nothing.
- Record ids never reach the DOM (AD-8). A claim, objection, invariant,
  material, relation or any other record of a topic is named on the page by
  `form::record_anchor(kind, id)` — the kind and the last 12 hex digits of its
  id (`claim-0123456789ab`) — in every element id, `href` fragment,
  `aria-labelledby`/`aria-controls`/`for` reference, form base, `<option>`
  value and `data-*` value; a derived id keeps its suffix after the pseudonym
  (`material-…-title`, `claim-…-client-statement-changed`), a relation is
  `relation-{kind}-{tail}-{tail}`, the share button `share-{anchor}`. The
  landing (`form::Landing::element_id`), the detail requests, `TopicLink`/
  `InAppLink`/`AnchorScope::href` and the partial-perspective links all make
  the same name from the same function; the server's own attention anchor
  (`claim-{uuid}`, wire unchanged) is rewritten only in
  `topic_links::record_link_anchor`. A choice shows the pseudonym and maps it
  back to the id only within the list the form was given (a value it did not
  offer is no choice); the draft in memory, the command and the server field
  names keep the id. Two identifiers are named exceptions: the topic's id
  (the path, `data-topic-id`) and the original download's address
  (`materials::original_href`, a server route named by the material). The
  screen-level SSR guard (`a11y_shell_keyflow_tests::record_uuids`, with a
  planted positive control) and the e2e scans (`onlyTopicAndLinks` with the
  original download's exact address as the only exemption) fail if either
  grows. e2e names the same records with `recordAnchor`/`relationAnchor`.
- Exactly one level-one heading per page: the context header's topic title on a
  topic surface; the screen's own `h1` elsewhere (home, sign-in, refusal, not
  found, error). A surface's loaded heading is an `h2`.
- The identity shown is the server session's account handle, looked up by the
  authentication layer for HTML page requests only (`SignedInWire`); the client
  never supplies it and no id or token reaches the page.
- An unknown address is the catch-all `Route::NotFound` (HTTP 404); the shell's
  error screen commits HTTP 500 under the server feature. Neither shows the
  address or the error text.
- A page rendered for a signed-in person (HTML page request with a session) is
  answered `Cache-Control: private, no-store`, whatever its status, because it
  names them; signed-out pages and API/asset responses are left alone.
- A screen that stands in for a topic surface (refusal, load or render failure)
  uses `StandInHeading`: the page's one `h1` unless the context header, which
  already is, is shown (then an `h2`). Every topic address is inside the topic
  frame, so no area screen draws a heading of its own for the shell.
- `<html data-client-ready="true">` is the application's only client marker
  (`client_ready.rs`, set by a client-only effect at the app root after
  hydration; server rendering never sets it). Tests wait for it before asserting
  that the client did not do something. It carries no content.

## Topic screen

- A topic is ten addresses in one frame: the overview (`/topic/:id`), evidence
  and claims (`/topics/:id/evidence`), understanding and stance
  (`/topics/:id/understanding`), decision (`/topics/:id/decision`), concepts
  (`/topics/:id/concepts`, S-06, a relation-list: `relation_list.rs`), impact
  (`/topics/:id/impact`, S-09, an impact-review: `impact_review.rs`, with the
  participation scope, the executions and the reconsiderations in
  `participation_scope.rs`, `execution_records.rs` and
  `reconsideration_records.rs`), the artifacts area at two addresses
  (S-10: the artifacts `/topics/:id/artifacts`, an artifact-panel:
  `artifact_panel.rs`, and the external handoff `/topics/:id/handoff`:
  `handoff_area.rs`; the navigation's `Artifacts` is current on both), the
  client relay (`/topics/:id/client-relay`, S-11: `client_relay_area.rs` with
  its forms in `client_relay_forms.rs`) and settings
  (`/topics/:id/sharing-settings`, S-12, two permission-panels:
  `settings_area.rs` with its forms in `settings_forms.rs`). Settings is the
  workspace-nav's workspace-group item `Settings`, drawn only while a topic is
  open (the policy is read through a topic; there is no workspace-level read),
  and marks its place there, not in the topic's area list. They are
  the routes under the `TopicFrame` layout (`routes.rs`), which reads the topic,
  the workbench (`use_workbench_read`), the private AI session and the sharing
  selection once, so a move between them keeps what the frame owns: the reads,
  the private AI draft, the sharing selection, the content view and the
  selected objection. The S-02 authoring forms' drafts belong to the frame too
  (Form conventions). All of it is topic-scoped: `TopicFrame` renders `FrameTopic`
  as the one item of a keyed loop (`routes::TopicScope`), because a `key` on a
  single node never remounts it, so a move to another topic (the route component
  stays) starts every read, latch, draft, request and preview from nothing.
  Other state local to a panel or form (the decision
  panel's preview) is lost
  when its screen is left. The S-07 and S-08 drafts, requests, the wording
  editor and the officialization request belong to the frame too, and so do
  both panels' reads, and the expert requests, the breadth and depth checks, the
  key question reviews and the wording suggestion requests are the frame's.
  The concepts read (`relation_list::use_concepts_read`) and the nine S-06 form
  states (`ConceptForms`) are the frame's too, but the read starts only the
  first time the concepts screen opens (`TopicFrameState.concepts_active`,
  `topic_frame::use_panel_read_while`) and then lives with the frame, so a
  confirmation, a read again or a refusal is seen after that screen is left and
  the other screens never pay for it. The impact and executions reads
  (`TopicFrameState.impact`, `.executions`) and the seven S-09 form states
  (`ImpactForms`, `impact_forms.rs`) are the frame's in the same way: both reads
  start only the first time the impact screen opens
  (`TopicFrameState.impact_active`) and then live with the frame. The
  artifacts and handoff reads (`topic_frame::use_artifacts_read`,
  `use_handoff_read`), the
  three artifact form states (`ArtifactForms`, `artifact_forms.rs`) and the
  handoff state (`HandoffState`, `handoff_forms.rs`: the choice, the shown
  preview, the export and the delivery forms) are the frame's in the same way:
  both reads start the first time either S-10 address opens
  (`TopicFrameState.artifacts_active`) and then live with the frame. The
  client relay read and the client relay summary read
  (`topic_frame::use_client_relay_read`, `use_relay_summary_read`), the sharing
  policy read (`use_sharing_policy_read`) and the person's notification
  settings read, with the nine S-11 form states and the result preview
  (`ClientRelayForms`, `client_relay_forms.rs`) and the three S-12 form states
  (`SettingsForms`, `settings_forms.rs`), are the frame's in the same way: the
  client relay read starts the first time the client relay screen opens
  (`client_relay_active`), the summary read the first time the overview opens
  (`relay_summary_active`, for the overview's client relay line) and the policy
  and notification reads the first time settings opens (`settings_active`). The
  notification settings are the person's, not the topic's: their read is outside
  the frame's latch and refusal, and its failure is said in its panel.
  Each screen is one
  `main.screen[aria-label]` with one area root `section[data-area]`.
- The private AI panel and the sharing preview are the frame's: the panel opens
  from the context header (`TopicContext::assistant`) beside the area and is
  hidden, never unmounted, when closed (so a draft and a request in flight
  survive closing it and moving between screens; a preview opened in it closes
  with it, `SharingState::panel_closed`, and what a share from it says moves to
  the outcome). While it is open and the window is under 1392px the navigation
  folds behind its toggle first (`app-frame--assistant-open`); beside the area
  it is never taller than the visible screen, and only under 1152px does it
  stack after the area, where it is no scroll box of its own (the screen
  scrolls through it). Inside the panel the question form comes right after
  the head: `Ask privately` (which opens the session when there is none), then
  its status line, the closed `Advanced: facilitation mode` disclosure and the
  session's budget line, all below `Ask privately`; while the budget stops
  asking, its stop and `Resume session` come right after `Ask privately`,
  inside the form. While an AI job is under way its progress line
  (`job_progress::ProgressLine`) stands next to the control that started it:
  beside `Ask privately` in that button's row (`FormShell`'s `beside_submit`,
  the private question's only; the row keeps one line, so the button never
  moves), and on its own row right below the control's row, as wide as the
  form, for every other job's control: the check's `Run check` and the
  summary's `Generate summary` (`FormShell`'s `below_submit`) and the wording
  suggestion's request or confirmation (the region's block of that row and
  its line), because those rows are too narrow for a line beside the button.
  The line's status element is always mounted (a live region exists before
  its text), empty and of no height while nothing is under way; only its
  stage sentence is the `role="status"`, the seconds count outside that
  status, and the focus never goes to the line. Every control that starts a
  job reads `Working…` while busy; a control whose idle label can wrap takes
  `ActionControl`'s `steady` (`FormShell`'s `steady_submit`), so its box is
  the same for both labels and neither it nor what is below it moves. A form
  without these slots renders byte-identically. Every AI job answers with one
  stream (`job_progress::job_stream`, one `JobWork` per job, framing and
  decoder in `crates/wire/src/progress.rs`): its progress frames carry closed
  codes and whole seconds and never sentences, inputs or identifiers, its
  refusals are its `Completed` frame (a refusal a screen tells apart by
  sentence gets its own `JobFailureWire` code, turned back into that sentence
  by the client), a stream that ends without `Completed` is an unknown
  outcome the same command confirms (AD-13), and the job's one model call is
  charged when it is admitted, right before it starts: a started call keeps
  its charge and a refusal before admission is free (AD-10;
  `services::model_admission::call_model` is the one path into a provider).
  The automatic questions pipeline spends the same way: each owner answer
  may run up to three admitted calls in a fixed order (answer review, at most
  one context check when the review opens a scope, next question), one unit
  each; when the limit runs out the skipped step is recorded as the run's
  next check target, and a new explicit start continues from it while a
  session resume alone never does.
  A new job adds its kind and stages to the
  registry in `progress.rs`, its sentences to `stage_text` and its
  `JobProgress::entered` calls to its service; the test-kit hook is
  `StageHook::after_stage(job, stage, probe)`. The breadth and depth results
  stand with the panel's
  records; the rarer tools (`Open private session`, the way to make a check,
  the insight and summary forms) wait in the closed `More private tools`.
  Sharing has one path per item: each Q&A, insight and summary has one
  `Share …`, and its preview (headed by an `h3`) opens right below that item
  inside the panel, where `Also share` adds the member's other items and the
  recipients are chosen; the panel has no selection boxes and no review step.
  What the share did (`#sharing-outcome`, a status) is said right below that
  item's `Share …` while the panel is open. A material's `Share` opens its
  preview (an `h2`) at the head of the main column, above the area, and its
  outcome is said there, as is any share's while the panel is closed.
  Cancel, Back to edit and Escape close only the preview and return the focus
  to the share that opened it; an open preview reads again on every change of
  its topic. Their records (a turn, an insight, a summary, one of your shares)
  carry `record_anchor` ids, never a record's UUID.
- The overview leads with the one attention list (`AttentionSection` with
  `part: List, lead: true`, the area's first child): every item in the
  server's order, each once; the first `li` (`data-next-step`) is the next step,
  opening with the `Next step` `h3` and ending with the guidance sentence.
  There is no separate next-step section and the list skips nothing. Then come
  the context-summary and the state of each area. Its core (up to the area states) has no
  forms; the area states end with the client relay line
  (`client_relay_area::AreaStatusRelayLine`, from the summary read), and the
  incoming expert requests stand under them (the executions are the impact screen's).
  The attention list is one component (`attention::AttentionSection`,
  `AttentionItems`, `AttentionItem`; the DESIGN `attention-list`) on the home,
  the overview (`AttentionPart::List` with `lead`; a mark's outcome is the
  list's `#attention-mark-outcome`) and the impact area
  (`AttentionPart::Impact`, the items one of whose links reaches the area,
  `attention::reaches_impact`): one item layout, one destination per link
  (`attention::link_href` with a `LinkPlace`), and read and importance shown as
  text only. A topic's attention read (`TopicFrameState.attention`,
  `attention::use_topic_attention`) and its read marks (`AttentionMarks`) are
  the frame's: the read starts the first time the overview or the impact area
  opens (`attention.active`), follows `ATTENTION_KINDS`, `Read again` and every
  answered mark while the area is away, and the keys already announced are the
  frame's too; a mark's request is sent in the frame's scope, so an answer
  after the screen is left settles the frame's state, and a refusal clears the
  list, the marks and the announcement. The home list is no frame and owns its
  own read and marks.
- The attention order is the server's, and the web never reorders it: one sort
  over every listed topic (`services::attention`, `read_reflected`) puts first
  the items whose `Draft.redo` is set — the viewer's own record no longer
  counts at the current version: `UNDERSTANDING_OUTDATED` and
  `STATEMENT_NOT_CURRENT`, and only those — then importance, the newest and
  the key. The overview is therefore the home's items of that topic in the same
  order and the impact area its `reaches_impact` subsequence. `redo` is an
  application-internal display-order flag: it is never on the wire
  (`AttentionItemWire` is unchanged) and
  never changes which items exist or their importance.
- The context-summary shows every section and item of the server's summary in
  its order (no filtering) and links each item's claims to the claim's
  record. The server names a section by a closed `SummarySectionCode`
  (`purpose`, `judgments`, `evidence`, `conditions`, `disagreements`,
  `next_actions`), never by text: the web picks the title from the catalog by
  an exhaustive match (`SummaryTitle*` messages), so the six titles follow the
  display language, and an unknown code or an old body with `heading` does not
  decode (the read-failure state shows; there is no text fallback). The items
  stay the server's words. Under the disagreements section (found by its code)
  the web adds the read's open
  objections: one the viewer may see whole as the catalog sentence with a
  'View claim' link, one citing evidence the viewer cannot access only as a
  count line (never its raiser, claim or link). An inaccessible citation is a
  count and a limit sentence, never a name.
  What must be seen (state, condition, scope, review needs, access limits) stays
  outside a folded history (`DetailDisclosure`); a list says "nothing yet" with
  the one `EmptyState`. Sections are told by position (the server's fixed
  section order): an empty second section (`Current judgments`) says
  `SummaryJudgmentsEmpty`, an empty third (`Key evidence`)
  `SummaryEvidenceEmpty`, any other empty section `EmptyNone`. The last section
  (`Next actions`) has no fixed actions — only what the server derives (a
  conditional assumption to review); empty, it says `SummaryActionsAbove` on the
  overview and is the link `SummaryActionsOnOverview` (`#summary-actions-link`,
  to `/topic/:id`) on every other screen.
- The decision area (`topic_areas::DecisionArea`) is the official content (in
  the official view), then the consensus panel, then the panel's relied-on
  context: the context-summary, never folded, and `Evidence on this topic`
  (`ReliedEvidence`). The understanding area keeps its summary first. Inside
  the panel (`agreement::AgreementBody`) the order is the change banner
  (`DecisionChangeBanner`, the first child while the context changed since
  the decision was stated on: `ContextChangeHeading` `Changed at Topic v{n}:
  re-check before you state`, the reasons, `#decision-recheck` `Re-check now`
  and `Review the impact`), the reconsideration, the no-change confirmation,
  the wording section (heading, wording, conditions, uncertainty, premises,
  author, revision reason, the first-proposal form), the statement (`Record
  your statement`), the member table and tally, `Next steps` with the
  officialization, then the wording's changes, earlier versions, AI wording
  suggestions and `Revise the wording`, and the statement history.
  `Re-check now` opens the step that is due (`recheck_step`): while the
  viewer's own understanding is not aligned at the current version, the
  understanding check (or `Add a key question` when there is nothing to check)
  on its screen with its first field focused; otherwise the statement form here
  (an open one stays open), focused; it is not drawn when neither is the
  viewer's. "Not current" belongs only to the header's failed-read sentence:
  after a successful read the header says `Up to date` with the banner's
  `Topic v{n}`.
- A link to a record of a topic goes through `topic_links` (`anchor_href`,
  `anchor_path`, `record_href`, `TopicLink`, `AnchorScope`): claim, objection,
  material, invariant and relation records are on the evidence screen (inside
  the understanding and decision screens a claim or objection link is a
  same-page fragment that opens the relied-on evidence disclosure),
  `understanding` and `decision` have their own screens, concept and meaning
  records (`concept-{n}`, `meaning-{m}`) are on the concepts screen, change
  rows, participation objections and executions (`impact-…`, `execution-{n}`)
  on the impact screen, artifact drafts (`artifact-draft-…`) on the artifacts
  screen, handoff records (`handoff-record-{n}`) on the external handoff,
  client questions, statements, result relays and responses
  (`client-question-{n}`, `client-statement-{s}`, `client-result-relay-{k}`,
  `client-review-{r}`) on the client relay screen and the settings panels
  (`settings-…`, `notification-settings…`) on settings,
  everything else is the overview. No surface builds a `/topic/:id#fragment` for a record that lives on
  another screen. A link to what only the exploration view draws turns that
  view on as it moves (the frame's `detail_request` for a record link; an
  `InAppLink` with `exploration`, such as the concepts screen's way to the
  claims); a way to what the official view shows (the decision wording, the
  official record) keeps the view.
- A form that is not part of the default view opens on demand in place: the
  opening button carries `aria-expanded` and `aria-controls`, the form is hidden
  (never unmounted) so closing keeps the draft, focus goes to the first field on
  open and back to the button on close (`form::FormToggle` and `FormRegion`;
  "Record a claim", "Review this claim", "Relate two claims", …).
- The context header is a meta line (the area's name and, in
  `span.context-header__versions`, `HeaderVersions`), the `h1`, the purpose in
  full (never truncated) with its change line, then one wrapping tool bar
  (`div.context-header__bar`, the header's last child) holding, in order, the
  freshness line with `Read again`, the content views, the private panel's
  toggle and the work mode (only the work mode while no facts are read). No
  height cap and no forced single line: the 12.25 target (at most 200px at
  1280×900, panel closed) is reported (`screen-measure-header-height`), never
  enforced. From 720px to 1391.98px with the panel open the folded
  navigation's toggle shares the header's first row through the stylesheet's
  grid only (DOM and Tab order unchanged). Below 720px
  (`ds-space-breakpoint-compact`) `.app-content` is the scroll box
  (`overflow-y: auto`) and `main.screen` is not, so the toggle row and the
  header scroll with the page; from 720px the header stays above
  `main.screen`, which scrolls.
- How current the screens are is one line in the header (`Up to date`,
  `Updating…`, `Not current: …`) and one `Read again`; the frame makes four
  reads (the topic, the workbench, the understanding and the agreement) and,
  once their screens have opened, the concepts read, the impact and
  executions reads, the attention read, the artifacts and handoff reads, the
  client relay and client relay summary reads, the sharing policy and
  connector scopes reads (the latter follows `Topic` live changes) and the
  notification settings read; a transient failure of any of them keeps the last applied
  read and the drafts, a coded refusal of any of them except the notification
  settings read
  (`topic_frame::panel_read_refused` for the panel reads) clears them and shows
  the same refusal screen on all ten addresses, and `Read again` reads every
  started read again. The refusal lifts once every started read has succeeded
  again; a read that never started (the concepts, impact, executions,
  attention, artifacts, handoff, client relay, client relay summary, sharing
  policy or connector scopes read before its screen opened) neither holds it nor keeps a refusal of
  its own. A refusal that replaces the topic on screen (a live revocation,
  where the focused control goes with the content) is an alert: the heading
  and its sentences are one `role="alert"` region until the refusal lifts
  (`refusal::use_refusal_announced`); a refusal met on arrival is the page's
  first content and no alert.

## Form conventions

- Simple view is default-deny at `ActionControl`: mark `stays_in_simple: true`
  only when activation neither records anything nor opens, prepares or confirms
  a recording step. Reading/retry, navigation, content-view selection, sign-out,
  language and already-exported byte download/copy stay. Authoring openers,
  preview steps, shared selections, read marks, settings and unknown-request
  resend do not. When uncertain, hide it; do not scatter mode branches through
  screen modules.
- `FormRegion` and `FormShell` hide but remain mounted in simple view. Wrap
  authoring outside them (selection boxes, previews, raw editors) in
  `work_mode::WriteRegion`; it marks hidden targets so scrolling never changes
  content view merely to reveal a hidden write. Do not clear drafts, file
  selections, pins, open/closed state, request ids or landing state on a mode
  change.
- `use_form_store_with` registers all store slots automatically. A form's input
  is a member-authored change from its starting draft; a following-read form
  counts once pinned, and `after_success` starts a new baseline. Input or
  retained-request state outside a store must register with `use_held_input`,
  scoped to its owner and removed on drop. Count pending/unknown/uploading
  requests as unconfirmed before counting unsent input, never both for one
  form. Read state and screen-owned landings are not input. The confirmation
  must describe actual retention, not promise saving or cancellation.

- A form on the shared conventions is a component in a scoped module over
  `form.rs` (the problem list, the status line, the on-demand state) and the
  controls of `controls.rs` (`InputControl`, `SelectControl`, `ChoiceGroup` with
  `CheckOption`, `ActionControl`, `FeedbackMessage`). Every S-02 authoring form
  is on them: `claim_form.rs` (`RecordClaimForm`), `review_form.rs`
  (`ReviewClaimForm`), `objection_forms.rs` (raise, maintain and resolve an
  objection), `topic_forms.rs` (`PurposeForm`, `ProposeInvariantForm` and
  `ReviseInvariantForm`) and `relation_form.rs` (`RelateClaimsForm`), each drawn by a
  stateless `…View`. The S-05 material forms (register, with its online branch,
  new version, withdraw, original location unavailable) are on them too
  (`material_forms.rs`, `online_material.rs`), and so are the nine S-06 forms
  (`concept_forms.rs`: create a concept, add a meaning, correct a meaning;
  record, correct and retract a relation; link a meaning, correct and retract a
  link), with their states in the frame (`ConceptForms`, one store per form and
  record number). The seven S-09 forms are on them too (`impact_forms.rs`: raise
  and judge a participation objection; register an execution, record its
  progress and its completion, state a judgment on it; and the decision
  screen's confirmation that no change is needed, drawn right after the open
  reconsideration but kept with the others), with their states in the frame
  (`ImpactForms`: one store per form and objection, execution or
  reconsideration number; the confirmation follows the agreement read's
  generation, the others the impact read's; the success sentence an answer
  decides comes from the confirmed answer, `ImpactForms.receipts` and
  `impact_outcome`). The five S-10 forms are on them too: generate a draft,
  update the affected parts and mark a version as an official artifact
  (`artifact_forms.rs`, with their states in the frame: `ArtifactForms`, one
  generation store and an update and a mark store per kind, the success
  sentence of a kind from its own confirmed answer in `ArtifactForms.receipts`),
  and choose the handoff and record a delivery (`handoff_forms.rs` and
  `handoff_area.rs`, with their states in the frame's `HandoffState`: the
  choice is checked at once by `preview_issues`, a delivery by
  `delivery_issues`, one delivery draft per export number). The export and
  delivery commands also keep their exact requests in the application layout
  (`HandoffCommands`, provided by `AppLayout` above the route's access reset),
  so an unknown outcome survives an event-stream reconnect and reopens its
  export area or delivery form. The nine S-11 forms are on them too
  (`client_relay_forms.rs`: add a question, record the client's answer, an
  opinion, a correction, a later statement, a relay, a no response, a result
  relay from its preview and the client's response; the openers of a record's
  forms are drawn by `client_relay_area.rs`), with their states and the result
  preview in the frame (`ClientRelayForms`: one store per form and question,
  statement or result relay number; the success sentence from the form's own
  confirmed answer in `ClientRelayForms.receipts`), and so are the three S-12
  forms (`settings_forms.rs`: the workspace default, the topic default and the
  person's notifications, in `SettingsForms`); a member who cannot change
  sharing defaults gets no opener at all, the permission-panel row saying why.
  Every authoring form of S-02, S-05, S-06, S-09
  (with its executions and the no-change confirmation), S-10, S-11 and S-12 is
  on these conventions; `command::Controller` remains only for the online
  material's import again (`online_material.rs`). So are the S-07 forms (a key
  question, an understanding check and a stance: `understanding_forms.rs`) and
  the S-08 forms (a decision wording, its revision and a statement:
  `agreement_forms.rs`), which keep their states in the frame
  (`UnderstandingForms`, `AgreementForms`); `AgreementForms` also owns the
  officialization request and the wording editor's refinement, which the frame
  sends (`spawn` from its own scope), each carrying the generation it started in.
  The private AI panel's forms (`assistant_forms.rs`: the question, which never
  closes, a private insight and a summary) are on them too; `AssistantForms`
  keeps their states in the frame beside the session actions `AssistantState`
  sends itself, and `SharingState` keeps the selection, the open preview and the
  share and stop-sharing requests. The expert requests (`expert_forms.rs`: the
  request, the recipient's answer and "cannot answer"), the breadth and depth
  check and the key question reviews (`breadth_depth.rs`, `key_questions.rs`) are
  on them too, with their states in the frame (`ExpertState`, `CheckForms`).
  A form with a preview reports every problem at the preview and compares at
  the send (`FormModel::review`: nothing is sent and the retained request is not
  touched; the send compares with an unconfirmed request first), and a form
  that is one action with no input (the AI wording suggestion, `wording_suggestions.rs`)
  keeps only its request state in the frame (`SuggestionState`); on the
  decision screen that state also holds the request's last stage and the
  seconds since (`ClarificationRequestState`'s `progress` and `waited`, ticked
  by the frame), so leaving the screen and coming back shows the progress
  line below the request as it stands, and an answer or a refusal of the
  topic clears it.
- Submitting checks every rule the client can know, with the server's sentences,
  in screen order (`Issues`, ordered by the field enum's declaration order), sends
  nothing while there is a problem, shows one `alert` with the count
  (`FormStatus::Invalid`) and puts each sentence on its control (`aria-invalid`,
  `aria-describedby`; a group's on the group). The form is `novalidate`. The
  focus goes to the first problem (`section_scroll::focus_field_when_drawn`);
  a failure that names no field (unknown outcome, conflict, a refusal without a
  field) moves no focus.
- The client check mirrors the server and decides nothing: the server checks
  every rule again, and its refusals are tied to a field through the one
  `SERVER_FIELD_ERRORS` table (`server_field_name`, each form keeping only its
  own drawn fields), shown as the server's own
  sentence (`Msg::ServerSentence`). Success is told only after the server's `Ok`.
- A conditional field is drawn only for its condition, and one predicate per
  form (`ClaimField::shown` and the like) decides drawing, checking and sending: a hidden field
  keeps its value but is neither checked nor sent. The control that sets the
  condition says in advance what each state needs. The S-11 client response
  draws **Conditions the client stated** only for an acceptance with
  conditions, **Why the record is corrected** only for a correction and its
  marks only for a non-acceptance or a change request.
- One record takes one request at a time: while a form of a record (a client
  question's answer, relay and no-response; a client statement's correction and
  later statement; the result relay and the responses to it) is in flight or
  unconfirmed, the record's other openers stay drawn with the adjacent reason
  `Confirm the earlier request on this record first.` and do not open; other
  records are not held, because their commands and kept requests are separate.
  A form's own blocked reason (a correction by a member who did not record the
  statement) is drawn the same way. The statement form forecasts the server's
  `Agree` rule so (`agreement_forms::AgreeNeeds`): while the viewer's
  understanding is not `Aligned` at the current version the position select is
  described by `AgreeNeedsAlignment` (`AgreeNeedsKeyQuestion` when there is no
  key question to check against), with one link under it (`AgreeCheckLink`, or
  `Add a key question`; `understanding_forms::UnderstandingStepLink`) that opens
  that form on the understanding screen with its first field focused and keeps
  the statement draft open; only while `Agree` is chosen is the same sentence
  `FormShell.blocked_reason` (the submit button focusable with
  `aria-disabled`, the reason adjacent, no request). `Dissent` and `Hold` are
  never blocked, `Agree` is never hidden or merely styled as disabled, and the
  server's refusal stays the authority.
- The form's state (`form::FormModel<S: FormSpec>` — `ClaimFormModel` is the
  record-claim spec's: draft, problems, status line, retained request,
  generation; `OnDemand`) belongs to the topic frame (`ClaimFormState` and
  `WorkbenchForms`, `MaterialForms`, `ConceptForms`, `ImpactForms`, `ArtifactForms`, `ClientRelayForms` and `SettingsForms`, one entry per form and target, created with the frame, all
  cleared by a coded refusal of the topic read; a coded refusal of a submission
  keeps them), not to the screen's component, and the frame sends the request: a
  move to another screen keeps the draft and the retained command id, and an
  answer that arrives meanwhile still settles it, unless the entries were
  cleared since (the generation). An untouched draft follows the read; the first
  edit pins the versions it is drafted against (and a review's citation
  baseline). The rules (submit, edit, result, reload) are methods of the model.
- A failure keeps the draft. A failed submission is classified by
  `form::classify` (the refusal code first, never the message text, then
  `command::failure`); an unknown outcome keeps the form open and is confirmed
  only by the same input (`Retry::resubmit`: the same command id; a changed
  input is not sent, and a draft that fails the rules is never compared at all:
  a missing choice or a refused character that trimming would hide is a
  changed input, `FormUnconfirmedEdited`). A conflict's draft is discarded only by the explicit
  `Read again` (the header's or a form's own); a kind may keep it instead
  (`FormSpec::keeps_on_read_again`: a new version, an understanding check, a
  stance, a decision wording, a revision and a statement keep their inputs and
  are pinned to the current version at the next touch by `refresh_pin`). A first
  decision wording that a conflict refused becomes the revision's draft when the
  read now holds a decision and the revision form is untouched
  (`agreement_forms::observe_wording_reload`, called by the frame).
- A kind with a file takes it through the same model (`FormSpec::upload`,
  `attach`, `after_refusal`): the chosen original is uploaded once after every
  check passed and before the request, the reference the upload returned stays
  in the draft (so an unconfirmed request is confirmed with the same request,
  without a second upload), and a refusal that says the stored original is gone
  drops only the reference. A request that was refused for good frees its
  command id (`FormSpec::forgets_refused`; the online registration) while an
  unreachable topic, an unknown outcome and a conflict keep it, except that an
  AI request whose admitted call settled without a result (a charged conflict,
  denial or unavailable model) frees it, so the next attempt is new work; an
  interrupted call keeps it. A material form
  is drawn for an action while the read allows it **or** while its request is in
  flight or unconfirmed (`form::action_offered`; the S-07 and S-08 forms use it
  for what is offered: an unconfirmed first decision wording stays offered even
  when the next read already holds a decision; so do the S-06 row forms: an
  unconfirmed correction or retraction stays offered once the read shows the row
  retracted).
  What a form waits for outside the request (the read of a picked file, an
  online preview) is run by the frame too (`MaterialForms::read_register`,
  `read_version`, `online_preview`: callbacks of the frame's scope) and
  carries the model's generation, so leaving the screen never leaves a draft
  waiting for an answer, and an answer of a draft that was reset settles
  nothing. A pick the browser refuses is the file field's problem at once;
  a confirmed registration or revision gives the file control a new
  generation, so the chosen file does not outlive the draft.
  (A `key` remounts only inside a list: Dioxus's diff of a single node never
  compares keys, so `FileControl` is the one keyed item of a one-item loop.
  A confirmation also advances the model's generation, because the counters of
  a new draft start again.)
- An on-demand form (`form::OnDemand`, `FormDisclosure`) closes and clears only
  after the server's confirmation, says so beside its button (`status`), puts
  the focus on the button, then on the record it created or changed
  (`form::Landing`: the claim, the objection, the invariant, the relation row
  `relation-{depends-on|disputes}-{from}-{to}`, the header's
  `#context-purpose`, a key question `#key-question-{id}`, an understanding
  check `#check-{id}`, a stance `#stance-{id}`, the decision wording
  `#decision-wording` and the member's own row `#alignment-member-you`; the S-07
  and S-08 ones are found in `LandingReads`, the understanding and agreement
  reads next to the workbench's; the S-06 concept `#concept-{n}`, meaning
  `#meaning-{m}`, relation `#relation-{n}` and link `#link-{n}` are found in
  `LandingReads.concepts` from the request's `Receipt` (`FormRequest::landing`;
  a recorded link lands on the one new row, still in force, whose first
  version is its meaning version and target and that the read it was drafted
  against did not hold — a claim's number is compared only under the target
  snapshot it came from; a read of that snapshot without such a row is from
  before the commit and is waited for — and on the `#link-list` itself when
  the read is after the commit but no single row in force is surely its own,
  e.g. another member retracted it first); the S-11 question, statement,
  correction, relay, no-response, result relay and response land on the
  numbered row (`client-question-{n}`, `client-statement-{s}`,
  `client-question-relay-{r}`, `client-question-no-response-{k}`,
  `client-result-relay-{k}`, `client-review-{r}`) once `LandingReads.client_relay`
  holds it, a row form's landing waiting in the screen (`RelayLandings`) so it
  survives its opener disappearing, and the S-12 saves on their panel
  (`#settings-sharing`, `#notification-settings`) once the read shows the saved
  value) and are
  never deferred by the official view; `tabindex="-1"`) once the read that holds it is on the
  screen (`form::use_landing`: deferred while the official view hides it,
  `data-focus-deferred`; ended when the screen is left), and opens again empty,
  a revision form from the current value. A finished target (an accepted or
  rejected objection) no longer draws its button but keeps the sentence. A
  success sentence (`#{base}-outcome`, and the wording editor's
  `#wording-refinement-status`) goes once the topic version passes the one the
  record landed at (`OnDemand.recorded_at`: the larger of the landing reads'
  and the header's version; `form::use_outcome_shown`), so another member's
  change removes it while a record that raised the version itself keeps it.
- Choices start empty with `FormChooseExplicitly`; their values are the server's
  tokens, never translated; every sentence is a `Msg` in both languages.
