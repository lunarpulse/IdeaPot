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

The command palette (`⌘K`) is the keyboard center of gravity. Every primary
action must be discoverable and executable from it.

**Definition-of-Done rule (UX-DR27):** each later primary-action story MUST
register its keyboard shortcut **and** its command-palette entry as part of its
DoD. Register via `CommandRegistry` (Dioxus context) and deregister via
`on_cleanup` on unmount. A primary action that lacks a palette entry fails
review. Story 1.7a seeded the pattern with the navigation chords (`g h` / `g e`
/ `g d` / `g i` / `g ,`); follow that registration shape.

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

4. **Token-swap dark mode.** Dark mode overrides `--color-*` custom properties
   via `prefers-color-scheme` and a `.dark` class — one identity, two registers.
   Never add dark-specific utility classes; swap the token value. (UX-DR2.)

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
  `xtask/src/experience.rs`: `app`, `controls`, `home`, `locale_switch`,
  `login`, `page_title`, `refusal`, the catalog files and the attention-list
  wording items. A surface entry adds its modules; entry 19 flips the scope to
  every product module.
