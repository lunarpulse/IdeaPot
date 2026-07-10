# Epic 3 · Story 3.4 Planning-Review — AuthorizationPort vs. No-Implicit-Owner

**Date:** 2026-07-10
**Trigger:** Epic 2 retrospective significant-discovery alert (critical-path item #1) — confirm `AuthorizationPort` (Story 3.4) derives access from the source-inherited ACL with **zero owner/admin/role concept**, per the no-implicit-owner invariant locked in Story 2.5 (D33.f).
**Participants:** Winston (Architect), John (Product Owner), Amelia (Developer), Murat (Test Architect), Lunarpulse (Project Lead)
**Decision requested:** Is Epic 3 / Story 3.4 aligned as written, or does it require an epic/spec edit before implementation?

---

## Verdict

✅ **ALIGNED — proceed. No epic edit required.**

The epics.md Story 3.4 spec and the governing architecture decisions (**D22, D44, D33.f, D37**) already derive access **from the source-inherited ACL**, not from any standing identity role. The invariant proven and locked in Story 2.5 is *consistent with*, not contradicted by, the Epic 3 access design. The risk is **not in the plan — it is in the implementation**, where a developer could inadvertently reintroduce a role-bearing authority path. This review converts that risk into **five enforceable implementation guardrails** plus one recommended mechanical backstop.

---

## Evidence base

### 1. The spec (epics.md Story 3.4)
- Access is **"source-inherited"**: `AuthorizationPort` resolves *the source's ACL* into recorded snapshot facts. The subject of authority is the **source grant**, never a user role.
- ACL-hidden content is **"simply absent"** — no "you don't have access" wall (UX-DR29). Absence, not a role-gated deny.
- The access decision is recorded as **"an auditable, replayable fact."**

### 2. The architecture decisions
- **D22 (line 296):** "Authorization = `AuthorizationPort` (app-layer) from recorded ACL-snapshot facts… The **source-inherited grant (git/wiki) resolved at access time** is recorded as an auditable, replayable fact; ACL resolution is an adapter. RLS backstops the commercial multi-tenant deployment."
- **D44 (line 321):** consensus "**consumes D22 (source-inherited ACL); it does NOT extend it**… **Authority = outcome** — there is no separate 'ratify' permission to hold or grant… **Bootstrap (no admin, D33.f): authority is inherited from source contribution (D22);** an empty roster is fail-closed."
- **D33.f (line 285):** "**No persistent installer/admin/owner privilege, and no single-identity escape hatch / emergency override.**"
- **No-implicit-owner constraint (line 331):** "The data model must contain **no implicit privileged `owner`/`admin` role**; any such concept is demoted to a non-privileged provenance tag."
- **D37 (line 307):** "Source-inherited ACL (D22/FR-26) is resolved and recorded per input and is **read-only in IdeaPot (access is inherited, never redefined here)**." → 3.4 exposes **no ACL-administration surface**; there is no owner *because* there is nothing for an owner to administer.

### 3. The code as it stands (2026-07-10)
- `ideapot_kernel::hashchain::ActorKind = { Agent, Human, System }` — no `Owner`/`Admin`/`Superuser`.
- `Principal { actor: Actor }` (`ports/identity.rs`) — no roles/scopes today; the doc comment reserves additive `claims/scopes` for OIDC at E4. **These are authN claims, not authЗ roles.**
- A production scan (`domain` + `application` + `adapters`) for `owner|admin|superuser|privileged|moderator` returns **only** `CommentVisibility::ModeratorsOnly` — a *visibility* tag, exactly as Story 2.5 documented ("a visibility tag, not an authority role").
- `IdentityPort::current_principal` "never fabricates an identity" (returns `None` when unauthenticated) — fail-closed, consistent with D44's empty-roster rule.

**Conclusion:** authority-from-source is already the invariant across spec, architecture, and code. Story 3.4 realizes it; it does not endanger it.

---

## Where the invariant could still be broken (implementation risks)

Alignment of the *plan* does not guarantee alignment of the *diff*. The three realistic regressions:

- **R1 — ACL entry modeled as a role.** If the "Source-with-ACL entity" stores a grant that downstream code reads as *authority* (moderate/administer/override) rather than *content visibility*, a role is born by the back door.
- **R2 — `Principal` scope trusted for authority (E4 OIDC).** When OIDC lands (Story 4.1) and `Principal` grows `scopes/claims`, access code must **not** start reading an `is_admin`/`owner` scope to decide visibility. Content visibility comes from the **source ACL snapshot**, never a principal scope.
- **R3 — `ModeratorsOnly` conflated with an authority role.** Resolving "can this principal see/act on ModeratorsOnly content?" from a *standing role* instead of the *source ACL* would smuggle role-based authority in through a visibility tag.

---

## Implementation guardrails (binding for Story 3.4)

1. **`AuthorizationPort` signature discipline.** The access decision is a pure function of `(principal_actor, source_acl_snapshot, target)` → a **binary `Visible | Absent`** (or entitlement set), and consults **no role/owner field**. No parameter, and no branch, keys authority off `ActorKind` or a principal role. *(Port-Signature Discipline + line 331.)*
2. **ACL grant = content access, never convergence authority.** The "Source-with-ACL entity" maps source-principals → **content-visibility** grants only. It confers no power over proposals, ratification, or the constitution (that path is D44 "authority = outcome," which *reads* this snapshot and never a role).
3. **Read-only ACL (D37).** Story 3.4 ships **no API to create/edit/administer** ACL entries within IdeaPot. Access is *inherited* from the source; there is deliberately no owner to manage it.
4. **Determinism of the recorded access fact.** The access decision is recorded as a replayable fact over the **ACL snapshot frozen at decision time**; replay reads the recorded fact and never re-resolves live ACL or wall-clock (mirrors D44/D3 — the same freeze discipline Story 2.4 established for `RoundOpened`).
5. **OIDC forward-guard (documented now, enforced at E4).** `Principal` scopes/claims added at E4 are **authentication** facts. Content visibility must continue to derive from the source ACL snapshot; no access branch may read a principal scope as an authority role. Add this as an explicit note on `Principal` so the E4 swap-in cannot regress it silently.

---

## Recommended mechanical backstop (complements the review)

Consistent with the retro's meta-gate theme — a documented invariant that isn't enforced will regress (proven by the 2.2→2.5 recurrence):

- **Anti-owner structural test/gate.** A test in `domain/access` (or an xtask gate) asserting that (a) no production authority decision branches on `ActorKind` or any role, and (b) `CommentVisibility::ModeratorsOnly` is resolved via source ACL, not a standing role. Pair with the existing production-source scan for `owner|admin|superuser|privileged` returning only provenance-tag usages. This turns guardrails #1/#3 from prose into a fail-closed check — the same move already funded as an Epic-2 action item (checked-arithmetic + anti-vacuous gates).

*(Note: Lunarpulse chose "planning-review before 3.4" over "add a guard/lint instead" in the retro. This backstop is offered as a follow-through that reinforces the review — not a substitute for it.)*

---

## Outcome

- **Epic update required:** ❌ No. Story 3.4 as written is aligned with the no-implicit-owner invariant.
- **Critical-path item #1:** ✅ Resolved. The planning-review is held; verdict is *aligned, proceed with the five guardrails*.
- **Carry into Story 3.4 story-creation:** attach the five guardrails to the story's Dev Notes as acceptance-shaping constraints, and file the anti-owner structural test alongside the Epic-2 meta-gate work.
- **Forward dependency:** re-affirm guardrail #5 at Story 4.1 (OIDC) so the `Principal` scope expansion cannot introduce role-based authority.
