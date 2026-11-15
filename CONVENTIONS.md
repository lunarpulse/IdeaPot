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

## Command Palette & Shortcut Registration

The command palette (`⌘K`) is retired from the product (D68): the shell neither
renders nor registers it, and a primary action does not need a palette entry.
`components/command_palette.rs` and its `CommandRegistry` are preserved with
their tests (`legacy_shell_tests`), so a later keyboard center is a new decision,
not a revival of the rule that every primary action registers a palette entry.

## Styling & Design Tokens

The project uses **Tailwind v4** (CSS-first, no `tailwind.config.js`). The
stylesheet at `style/tailwind.css` is the single declaration point; `@theme`
block CSS custom properties auto-generate Tailwind utilities
(`--color-surface-base` → `bg-surface-base`).

**Source of truth:** the `colors:` and `typography:` YAML frontmatter in
`_bmad-output/initiative-ideapot-shared-context/ux-ideapot-shared-context/DESIGN.md`.
The previous generation's `@theme` block was compiled from an older design and
is left as is until the last surface migrates. If a token is missing from the
CSS, fix the source — not the other way around.

**DESIGN block (migrated screens).** `style/tailwind.css` also holds the DESIGN
tokens as `--ds-*` custom properties between `/* @design-tokens begin */` and
`end` (`{colors.X}` → `--ds-color-X`, `{spacing.X}` → `--ds-space-X`,
`{rounded.X}` → `--ds-radius-X`, `{typography.R.P}` → `--ds-type-R-P`), with
values copied verbatim from DESIGN.md, and the DESIGN component classes
(`screen`, `action-control`, `input-control`, `feedback-message`, …) between
`@design-components begin` and `end`, which read `var(--ds-*)` only. They are
not in `@theme` because the previous generation uses some of the same names
with other values. A migrated module uses only these component classes, never
Tailwind utilities; `cargo xtask experience-check` enforces it.

### Constraints (enforced)

1. **No raw hex colors in component Rust source.** The `scan_raw_hex_colors`
   xtask gate (run by `cargo xtask verify`) rejects any `#RRGGBB` literal in
   `.rs` files under `crates/web/src/`. Components read tokens via
   `var(--color-*)` or Tailwind utility classes — never inline hex. (UX-DR1,
   AR-2.)

2. **Focus ring is sacred.** The `:focus-visible` rule referencing
   `--color-focus-ring` is enforced by the a11y CSS-floor gate
   (`assert_a11y_css_floor`). Removing it reds CI. (UX-DR21, NFR-6.)

3. **`@source` scan path.** Tailwind detects utility classes by scanning
   `crates/web/src/**/*.rs` (the `@source` directive in `style/tailwind.css`).
   A utility class used outside that path (or dynamically constructed) will
   not be generated — use static class strings.

4. **No dark mode (D68).** The product exposes no dark register: nothing sets
   the `.dark` class and no operating-system colour-scheme media query exists in
   the stylesheet (`cargo xtask verify` rejects it). The previous generation's
   `.dark` token overrides stay until the cleanup entry removes the old tokens.
   Never add dark-specific utility classes. (UX-DR2, D68.)

5. **Closed color palette.** Only DESIGN.md-declared colors appear in `@theme`.
   The hex scanner enforces 6-digit `#RRGGBB` form (no 3-digit shorthand, no
   CSS named colors). Adding a color requires updating DESIGN.md first.

## UI Text Catalog & Locale

- Every user-visible sentence of a migrated module is a `Msg` of
  `crates/web/src/i18n.rs`; `i18n/en.rs` and `i18n/ko.rs` map every variant with
  a wildcard-free `match` (a missing Korean value fails to compile). Key names
  are `<area><element><role>` (`SignInHeading`, `TopicUnavailableBody`); an
  area is a product concept, never a surface code (`S-01`..`S-12`) or a storage
  or transport word. Arguments are typed values and are never translated.
- English values of sentences that existed before are byte-identical to the old
  literals; there is no raw-text fallback.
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
- `cargo xtask experience-check` checks the modules of `SCOPE` in
  `xtask/src/experience.rs`: `app`, `app_shell`, `claim_form`, `claim_record`,
  `context_header`, `context_summary`, `controls`, `form`, `home`,
  `locale_switch`, `login`, `material_forms`, `materials`, `not_found`,
  `objection_forms`, `online_material`, `overview`, `page_title`,
  `permission_panel`, `refusal`, `relation_form`, `review_form`, `topic_areas`,
  `topic_forms`, `understanding`, `understanding_forms`, `agreement`,
  `agreement_forms`, `member_states`, `wording_refinement`, `ai_output`,
  `answer_reuse`, `private_facilitator`, `assistant_forms`, `sharing_preview`,
  `expert_forms`, `expert_records`, `wording_suggestions`, `breadth_depth`,
  `key_questions`, `relation_list`, `concept_forms`, `impact_review`,
  `participation_scope`, `execution_records`, `reconsideration_records`,
  `impact_forms`, `artifact_panel`, `artifact_forms`, `handoff_area`,
  `handoff_forms`, the items `TopicFrame`, `TopicScope` and `FrameTopic` of `routes`,
  `topic_links`, `workspace_nav`, the catalog files, the attention-list items
  and the evidence-and-claims items of `workbench` (`EvidenceArea`,
  `EvidenceBody`, the relations and invariants sections,
  `InvariantHistory`, `Objections`). A surface entry adds its modules; entry 19
  flips the scope to every product module. A server token a form sends or reads
  (`VERIFIED_FACT`, `CONDITIONAL_ASSUMPTION`, `FORM_CLAIM`, `RESOLUTION_ACCEPTED`,
  `RELATION_DEPENDS_ON`, …, like `IF_PREMISE`; the material channels, audiences and
  offline kinds `CHANNEL_PDF`, `AUDIENCE_ONLY_ME`, `OFFLINE_KIND_RECORD`, …; the
  S-06 relation types and target kinds `type_key`, `target_key`, …, in `concept`),
  a form field's server name (`PURPOSE`, `TO_CLAIM`, `MATERIAL_TITLE`, `TERM`,
  `LINKED_TARGET`, …; the S-09 ones in `scope_objection`, `execution` and
  `reconsideration`, beside their server functions) and the
  server's body markers (`image_interpretation`, `offline_blocks`) are named by
  constants and items outside the scoped modules, because form wording belongs to
  the form conventions; so is the upload to the attachment route (`upload.rs`),
  which is transport only. The S-10 server functions, tokens, kept command
  states and pure judgements stay in `artifacts` and `artifacts::handoff` (with
  its `attempt`, `export`, `records`, `compare` and `redelivery`), which draw
  nothing and are outside the scope.

## App shell

- Every route renders inside `app_shell::AppLayout`: a skip link (first tab stop,
  target `#main-content`), the workspace navigation for a signed-in person (an
  app bar with the product name and the display language for a signed-out
  visitor), the context header of a topic the viewer may open, the screen in
  `#main-content`, and an error boundary around the screen. Surfaces keep their
  own `main`; the shell adds no second landmark.
- A topic is named by the shell (navigation, context header, page title, the
  language form's return path) only when its id is in the viewer's own
  `list_topics_reflected` result — the one AD-8 source (`workspace_nav::nav_model`).
  An unlisted, missing or malformed id, a loading list, a failed read and a topic
  whose frame shows its refusal (`context_header::RefusedTopic`, told by the
  frame in the render that shows the refusal, because the list is read again
  only after the refusal reached the frame's reads) are the same shell. The
  state lives in the epoch-keyed `ShellFrame`, so a lost permission unmounts it
  with the protected screen.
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
  already is, is shown (then an `h2`). Area screens with no heading of their own
  get the shell's `AreaHeading` while no context header is shown.
- `<html data-client-ready="true">` is the application's only client marker
  (`client_ready.rs`, set by a client-only effect at the app root after
  hydration; server rendering never sets it). Tests wait for it before asserting
  that the client did not do something. It carries no content.

## Topic screen

- A topic is eight addresses in one frame: the overview (`/topic/:id`), evidence
  and claims (`/topics/:id/evidence`), understanding and stance
  (`/topics/:id/understanding`), decision (`/topics/:id/decision`), concepts
  (`/topics/:id/concepts`, S-06, a relation-list: `relation_list.rs`), impact
  (`/topics/:id/impact`, S-09, an impact-review: `impact_review.rs`, with the
  participation scope, the executions and the reconsiderations in
  `participation_scope.rs`, `execution_records.rs` and
  `reconsideration_records.rs`) and the artifacts area at two addresses
  (S-10: the artifacts `/topics/:id/artifacts`, an artifact-panel:
  `artifact_panel.rs`, and the external handoff `/topics/:id/handoff`:
  `handoff_area.rs`; the navigation's `Artifacts` is current on both). They are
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
  (`TopicFrameState.artifacts_active`) and then live with the frame.
  Each screen is one
  `main.screen[aria-label]` with one area root `section[data-area]`.
- The private AI panel and the sharing preview are the frame's: the panel opens
  from the context header (`TopicContext::assistant`) beside the area and is
  hidden, never unmounted, when closed (so a draft, a selection and a request
  in flight survive closing it and moving between screens); the preview opens
  at the head of the main column, above the area, and Cancel, Back to edit and
  Escape close only it and return the focus to the control that opened it.
  Their records (a turn, an insight, a summary, one of your shares) carry
  `record_anchor` ids, never a record's UUID; a direct share never changes the
  selection.
- The overview leads with the next step (the first attention item, shown once;
  the list skips it), then the context-summary, the rest of what needs
  attention and the state of each area. Its core (up to the area states) has no
  forms; the client relay summary and incoming expert requests stand under it
  until their screens take them over (the executions are the impact screen's).
  The attention list is one component (`attention::AttentionSection`,
  `AttentionItems`, `AttentionItem`; the DESIGN `attention-list`) on the home,
  the overview (`AttentionPart::{NextStep, List}`) and the impact area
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
- The context-summary shows every section and item of the server's summary in
  its order and words (no filtering) and links each item's claims to the claim's
  record. An inaccessible citation is a count and a limit sentence, never a name.
  What must be seen (state, condition, scope, review needs, access limits) stays
  outside a folded history (`DetailDisclosure`); a list says "nothing yet" with
  the one `EmptyState`.
- A link to a record of a topic goes through `topic_links` (`anchor_href`,
  `anchor_path`, `record_href`, `TopicLink`, `AnchorScope`): claim, objection,
  material, invariant and relation records are on the evidence screen (inside
  the understanding and decision screens a claim or objection link is a
  same-page fragment that opens the relied-on evidence disclosure),
  `understanding` and `decision` have their own screens, concept and meaning
  records (`concept-{n}`, `meaning-{m}`) are on the concepts screen, change
  rows, participation objections and executions (`impact-…`, `execution-{n}`)
  on the impact screen, artifact drafts (`artifact-draft-…`) on the artifacts
  screen and handoff records (`handoff-record-{n}`) on the external handoff,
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
- How current the screens are is one line in the header (`Up to date`,
  `Updating…`, `Not current: …`) and one `Read again`; the frame makes four
  reads (the topic, the workbench, the understanding and the agreement) and,
  once their screens have opened, the concepts read, the impact and
  executions reads, the attention read and the artifacts and handoff reads, a
  transient failure of any of them keeps the last applied
  read and the drafts, a coded refusal of any of them
  (`topic_frame::panel_read_refused` for the panel reads) clears them and shows
  the same refusal screen on all eight addresses, and `Read again` reads every
  started read again. The refusal lifts once every started read has succeeded
  again; a read that never started (the concepts, impact, executions,
  attention, artifacts or handoff read before its screen opened) neither holds
  it nor keeps a refusal of its own.

## Form conventions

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
  export area or delivery form. Every authoring form of S-02, S-05, S-06, S-09
  (with its executions and the no-change confirmation) and S-10 is on these
  conventions, and a form of another surface outside them (S-11 and the like)
  keeps its own `Controller` and `Recovery` until its entry. So are the S-07 forms (a key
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
  keeps only its request state in the frame (`SuggestionState`).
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
  condition says in advance what each state needs.
- The form's state (`form::FormModel<S: FormSpec>` — `ClaimFormModel` is the
  record-claim spec's: draft, problems, status line, retained request,
  generation; `OnDemand`) belongs to the topic frame (`ClaimFormState` and
  `WorkbenchForms`, `MaterialForms`, `ConceptForms`, `ImpactForms` and `ArtifactForms`, one entry per form and target, created with the frame, all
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
  unreachable topic, an unknown outcome and a conflict keep it. A material form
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
  e.g. another member retracted it first) and are
  never deferred by the official view; `tabindex="-1"`) once the read that holds it is on the
  screen (`form::use_landing`: deferred while the official view hides it,
  `data-focus-deferred`; ended when the screen is left), and opens again empty,
  a revision form from the current value. A finished target (an accepted or
  rejected objection) no longer draws its button but keeps the sentence.
- Choices start empty with `FormChooseExplicitly`; their values are the server's
  tokens, never translated; every sentence is a `Msg` in both languages.
