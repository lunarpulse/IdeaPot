---
title: '12.28 Accessible names for per-material actions and version reason'
type: 'feature'
ticket: '28'
created: '2026-12-08'
status: 'built'
baseline_revision: 'f4b6aa99d5ba23075cf82f1cd3467120aff21f74'
route: 'full'
route_source: 'auto'
risk: 'medium'
review: 'quick'
review_source: 'pinned'
lenses_ran: ['quick']
review_loop_iteration: 0
followup_review_recommended: false
context: ['{project-root}/CONVENTIONS.md', '{project-root}/_bmad-output/initiative-ideapot-shared-context/epic-experience-conformance/epic-experience-conformance.md']
warnings: []
deferred: []
---

<intent-contract>

## Intent

**Problem:** Every material in the list repeats the same accessible names (`Open material`, `Register a new version`, `Withdraw this material`, and the `Reason for new version` field), so a screen-reader or voice user cannot tell which material a control acts on.

**Approach:** Decision S3=A (user, 2026-12-08): keep the visible labels exactly as they are and give each of the four controls an accessible name that begins with the visible label and carries the material title; when two or more materials in the viewer's visible list share a title, append the position among those same-titled materials.

## Boundaries & Constraints

**Always:** Accessible name = visible label first (WCAG 2.5.3 label in name), then `: {title}` and, only for a duplicated visible title, ` ({n} of {m})` where n/m count the viewer's visible materials with that exact title in list order. Titles come only from the materials the viewer is already allowed to see (`MaterialsSection` data); a title the viewer cannot see appears in no DOM text, attribute or accessible name. New names are `Msg` variants with EN and KO; existing visible English sentences stay byte-identical. Defaults of `ActionControl`/`InputControl`/`FormDisclosure*`/`FormToggle` are unchanged when no accessible name is passed. Existing e2e and unit tests are migrated to the exact new names, never loosened to substring or role-only matches.

**Never:** Change visible text, wire, application, domain, server or permission logic. Add visually-hidden text instead of an accessible-name prop. Touch the other repeated per-material names (Share, Open version N, Report the original location unavailable, withdrawal/report `Reason`, file fields) or the `sameNamedActions` inventory. Delete previous-generation files (D32).

## I/O & Edge-Case Matrix

| Scenario | Input / State | Expected Output / Behavior | Error Handling |
|----------|--------------|---------------------------|----------------|
| Two distinct titles | materials "Alpha" and "Beta" | each control's name is `<label>: Alpha` / `<label>: Beta`; role+exact name finds only the intended material's control | none |
| Same title twice | two visible materials titled "Spec" | names end ` (1 of 2)` and ` (2 of 2)` in list order; each unique | none |
| Same title, one hidden | a second "Spec" the viewer cannot see | no suffix (only visible ones count); the hidden one is absent from DOM and names | none |
| No permission | viewer lacks `can_revise` / `can_withdraw` | those controls stay absent as today | none |
| Locale KO | locale ko | Korean visible label kept, name = Korean label + `: {title}` (+ ` ({n}/{m})` in Korean form) | none |
| Visible label | any state | visible text of the four controls unchanged | none |

</intent-contract>

## Code Map

- `crates/web/src/materials.rs` -- `MaterialsSection` (~350-414, 506-514) iterates `data.materials` into `SourceRecord`; Open material `ActionControl` ~803-830; title at ~628-633. Compute the duplicate position from this visible list.
- `crates/web/src/material_forms.rs` -- `VersionForm` (~1863-1934), withdrawal `FormDisclosure` (~1940-1985), `VersionFormView` reason `InputControl` (~1666-1734). Do not change withdrawal/report `Reason` (~1740-1792).
- `crates/web/src/form.rs` -- `FormDisclosure` / `FormDisclosureView` / `FormToggle` (~1468-1490, 1555-1630): plumb an optional accessible name to the toggle `ActionControl`.
- `crates/web/src/controls.rs` -- `ActionControl` (~50-128), `InputControl` (~138-199): optional accessible-name prop rendered as `aria-label` (precedent: `understanding_forms.rs` per-point `aria_label` with `Msg` text).
- `crates/web/src/i18n.rs`, `i18n/en.rs`, `i18n/ko.rs` -- parameterized `Msg` variants + `EXAMPLES` + `example_index` (next index after 2332; run the coverage tests).
- `crates/web/src/locale_ssr_tests.rs` (~1584-1620, 1710-1759), `materials.rs` tests (~1180-1240), `topic_screen_tests.rs` (~2495-2544, visible text), `a11y_shell_keyflow_tests.rs` -- add/adjust Rust tests.
- e2e: `e2e/support.ts` (`WORKBENCH_FORMS` ~1429-1445, `formOpener` ~1676-1680, `form` ~1688-1704, ~6325 `writeControls` inventories visible text: leave), `materials-screen.spec.ts` (local `opener` ~62; 100-105, 363-400), `attachments`, `offline-records`, `online-material`, `stale`, `kf2-demo`, `withdrawal`, `private-revision`, `s07-reasons`, `topic-workbench`, `work-mode`, `ai-stale`, `answer-reuse`, `epic-artifacts-handoff` specs at the phrases `Open material`, `Register a new version`, `Withdraw this material`, `Reason for new version`.
- `xtask/src/experience.rs` -- static gate; new names must pass it (catalog `Msg`, no literals).

## Tasks & Acceptance

**Execution:**
- [ ] `crates/web/src/i18n.rs`, `i18n/en.rs`, `i18n/ko.rs` -- four parameterized name messages taking `{title}` and an optional duplicate position (EN and KO)
- [ ] `crates/web/src/controls.rs`, `form.rs` -- optional accessible-name prop through `ActionControl`, `InputControl`, `FormDisclosure`, `FormDisclosureView`, `FormToggle`; no default change
- [ ] `crates/web/src/materials.rs`, `material_forms.rs` -- compute duplicate positions over the visible list; pass names to Open/Register-version/Withdraw toggles and the version reason field
- [ ] Rust tests -- two titles, duplicate titles, hidden title absent from DOM and names, KO, visible text unchanged
- [ ] `e2e/` -- migrate helpers and the specs above to exact new names (a helper such as `materialAction(page, title, label, position?)`), and add `e2e/material-names.spec.ts` for two titles, duplicate titles, a viewer without permission, EN and KO

**Acceptance Criteria:**
- Given two materials with different titles, when a control is located by role and exact name, then exactly the intended material's control is found and acting on it changes only that material.
- Given two visible materials with the same title, then their names differ by the ` (n of m)` suffix.
- Given a material whose title the viewer cannot see, then that title is in neither the DOM nor any accessible name.
- Given EN and KO and both stacks, then experience-check, a11y shell tests and the full e2e pass with no weakened assertion.

## Implementation Notes

Rust side done (not run: orchestrator verifies). Final accessible-name contract for the e2e migration. Each name is the visible label, `: `, the material title, and only for a title shared by two or more of the viewer's visible materials ` (n of m)` (EN) / ` (n/m)` (KO), n/m counting same-titled visible materials in list order. The accessible name is an `aria-label`; the visible text is unchanged (`Open material`, `Register a new version`, `Withdraw this material`, `Reason for new version` / KO `자료 열기`, `새 버전 등록하기`, `이 자료 철회하기`, `새 버전의 이유`).

| Control | Element and where `aria-label` is set | EN (unique / duplicate) | KO (unique / duplicate) |
|---------|---------------------------------------|-------------------------|-------------------------|
| Open material | `button#material-{id}-open` (`ActionControl` in `SourceRecord`, `materials.rs`) | `Open material: {title}` / `Open material: {title} (1 of 2)` | `자료 열기: {title}` / `자료 열기: {title} (1/2)` |
| Close material (same button while open, `aria-expanded=true`) | same button | `Close material: {title}` / `Close material: {title} (1 of 2)` | `자료 닫기: {title}` / `자료 닫기: {title} (1/2)` |
| Register a new version | `button#revise-material-{id}-toggle` (`FormToggle` via `FormDisclosure`, `VersionForm`) | `Register a new version: {title}` / `... (1 of 2)` | `새 버전 등록하기: {title}` / `... (1/2)` |
| Withdraw this material | `button#withdraw-material-{id}-toggle` (`FormToggle` via `FormDisclosure`, `WithdrawForm`) | `Withdraw this material: {title}` / `... (1 of 2)` | `이 자료 철회하기: {title}` / `... (1/2)` |
| Reason for new version | `textarea` of `InputControl` in `VersionFormView` (id `VersionSpec::field_id(Reason, base)`); the visible `<label for>` keeps the plain text | `Reason for new version: {title}` / `... (1 of 2)` | `새 버전의 이유: {title}` / `... (1/2)` |

Notes: `aria-label` on the textarea overrides its `<label for>` in the accessible name, so `getByLabel`/`getByRole('textbox', { name })` must use the new exact name; the visible `<label>` text is still the plain label. Positions follow `data.materials` order. Controls for permissions the viewer lacks stay absent. Withdrawal/report `Reason`, Share, `Open version N`, `Report the original location unavailable` and file fields are unchanged. New props: `ActionControl.accessible_name`, `InputControl.accessible_name`, `FormToggle`/`FormDisclosure`/`FormDisclosureView.accessible_name: Option<Msg>`, `VersionFormView.accessible_name`, `SourceRecord`/`VersionForm`/`WithdrawForm.position`. Msgs: `OpenMaterialName`, `CloseMaterialName`, `RegisterVersionName`, `WithdrawMaterialName`, `VersionReasonName` (example indexes 2333-2337). `xtask/src/experience.rs` `TEXT_NAMES` was not extended with `accessible_name` (out of the assigned scope; values are non-literal `Msg` values so the gate passes).

## Plan Change Log

## Review Triage Log

- Quick lens, finding 1 (`versionReason` helper ignored the Korean label): **patch** -- fixed in `e2e/support.ts`; the KO test in `material-names.spec.ts` passes.
- Quick lens, finding 2 (a different material whose literal title is `Spec (1 of 2)` can collide with the position-suffixed name): **reject** (low severity). The suffix format is the user-approved S3=A contract; the collision needs an adversarial title, and disambiguating it would add a second naming scheme.

## Design Notes

Names: EN `Open material: {title}`, `Register a new version: {title}`, `Withdraw this material: {title}`, `Reason for new version: {title}`; duplicate suffix ` ({n} of {m})`. KO mirrors with the KO visible label. When the toggle is open the Open/Close material label flips (`Close material`), keep the same rule with the close label.

## Verification

**Commands:**
- `cargo fmt --all --check`; workspace clippy `--features ideapot-adapters/pg -D warnings`; wasm clippy (`-p ideapot-web --features web --target wasm32-unknown-unknown`); `cargo test --locked -p ideapot-web --features server --lib`; `cargo xtask experience-check`; `cargo xtask verify` -- expected: pass
- Full e2e on PG and Turso via the verify-browser runner -- expected: all pass

## Auto Run Result

**Built.** Per-material actions (Open/Close, Register new version, Withdraw, version reason) carry an accessible name that includes the material title; duplicate visible titles get a position suffix (`(n of m)`, KO `(n/m)`); titles the viewer cannot see appear nowhere. Visible labels are unchanged.

**Verification (after the last edit):**
- `cargo fmt --all --check`, workspace clippy (`-D warnings`, `ideapot-adapters/pg`), wasm clippy (`--features web`), `cargo test -p ideapot-web --features server --lib` (1410 passed), `cargo xtask experience-check` (0 violations), `cargo xtask verify` (all guards passed).
- Full e2e: PG 302 passed. Turso 297 passed, 1 failed (`work-mode.spec.ts:94`, empty live-region text), 4 `sharing-defaults` did not run; rerun alone `work-mode` + `material-names` 7/7 passed and `sharing-defaults` 4/4 passed on Turso.

**Residual risks:** `work-mode.spec.ts:94` flaked once in the full Turso run (live region text empty at the 15 s timeout) and passed alone; not related to material names. A literal title equal to a suffixed name can collide (rejected, see triage). Real screen-reader speech is not measured here (12.32).

