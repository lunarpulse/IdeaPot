# PRD input reconciliation — decisions, discussion, and canonical memory

**Scope:** `forge-ideapot-shared-context/decisions.md` D01–D25; latest discussion U23–U25; PRD canonical `.memlog.md`; current PRD and addendum. This is an input-to-draft audit, not approval of the draft or of its proposals.

## Meaningful decision allocation

| Source | Allocation | Evidence in current PRD/addendum; qualification |
|---|---|---|
| D01 | PRD | §2 retains the shared-understanding problem and redesigns solution/journeys; no legacy scope is automatically inherited. |
| D02 | PRD | §§2, 5.3 retain persistent AI facilitation, clarification, competing views, minority perspectives, insights, Socratic questions, meeting-before/during/after contributions, and use by downstream agents. |
| D03 | PRD | FR-2 retains the input range, direct contributions, integrated context, and change tracking; §2 and FR-8 retain a new contribution habit. Universal adoption is not presented as proven. |
| D04 | PRD | FR-9 includes human-to-AI and AI-to-expert clarification. Recipient and visibility choices remain unresolved rather than being treated as selected policy. |
| D05 | PRD + addendum | FR-28–29 retain ontology/shared context and agent handoff; addendum §§1–2 preserves MD/DB/version-control and interchangeable I/O as candidates, not selected architecture. |
| D06 | PRD | FR-4 and terms distinguish exploration with unresolved interpretations from clarified official content; no separate-store or auto-approval decision is asserted. |
| D07 | Process-only | PRD `.memlog.md` §16 records discussion preservation as process history; no product capability is inferred from choosing the initiative/logging. |
| D08 | PRD | FR-11, FR-20–22 distinguish individual understanding, stance, and team agreement; no unilateral product-owner substitute or numeric understanding threshold. |
| D09 | PRD | FR-9, 11, 13 represent mutual AI/expert alignment, bounded to context, and invalidation after relevant change. Thresholds and exact marking policy remain open. |
| D10 | PRD | FR-5–6, 10–13 and NFR-2/5/6 cover evidence, correction, separate stance/provenance, finite questioning, and re-alignment. No unsupported claim that all verification is automated. |
| D11 | PRD | Terms and FR-5–7 preserve conditional/corrigible facts, uncertainty, conditional assumptions and agreements without converting them to facts. |
| D12 | PRD | Terms and FR-7 distinguish currently unverifiable but testable conditional assumptions from intrinsically unverifiable `if` premises. |
| D13 | PRD | UJ-2 and UJ-3 retain initial planning and development-time correction of mistaken assumptions, with PRD/architecture alignment. |
| D14 | PRD | FR-20 and FR-23 preserve relevant participation, notice to affected people, and their ability to reopen and join the discussion. |
| D15 | PRD | FR-24 retains risk/importance/reversibility-based partial execution as separate from agreement; the proposed specific authority/stop rule is explicitly A3, not an approved decision. |
| D16 | PRD | UJ-1 elaborates the consultant/client opportunity, expert team, purpose-dependent outputs, and sufficient breadth/depth direction. It does not displace internal planning journeys. |
| D17 | PRD | UJ-1 and FR-25 retain consultant-mediated client questions, answers, and opinions at relevant points; continuous client participation and client acceptance are not presumed. |
| D18 | PRD + process-only detail | PRD retains the web workspace in §1. The previous brief drafting mode is history, not the current PRD mode; the current Fast path is separately evidenced by U24. |
| D19 | PRD | §1, FR-26 and FR-28 explicitly include both in-product artifact generation/update and external-agent context handoff; neither substitutes for the other. |
| D20 | PRD | §1 identifies the immediate target as a real-use internal team pilot, not a personal experiment/customer launch; §7 does not use it to silently cut vision or scope. |
| D21 | PRD | §1 and §8 retain commercialization only conditionally on a good pilot; success criteria, evaluator, timing, pricing and business model are not asserted as selected. |
| D22 | PRD | UJ-1 elaborates the existing consultant case; A1 in §3 labels names and sequence as illustrative, not observed protagonists or research. UJ-2/3 remain. |
| D23 | PRD + addendum | FR-14–16 and UJ-1 make expert choice explicit for original and derived content, including audience and downstream exposure. Addendum §4 captures UX implications. |
| D24 | PRD + addendum | FR-15 requires system defaults and effective-scope visibility; addendum §4 records the design concern. Specific values/administrator are proposals or open, not approved policy. |
| D25 | PRD + addendum | §§2, 5.5, NFR-3 and §8 center decisions/context sharing while limiting reading, questions and notifications without suppressing important dissent or uncertainty; addendum §4 carries UX review context. |

## Canonical PRD memory allocation

| `.memlog.md` entry | Allocation and reconciliation |
|---|---|
| 9 | Process-only: activation/configuration and lifecycle facts, not product requirements. |
| 10–15 | PRD: inherited D01–D19 behavior maps to the allocations above. Entry 15's two-way internal generation/external handoff is preserved. |
| 16 | Process-only plus explicit non-inheritance constraint: prior brief Fast mode is not the PRD mode; do not import unapproved pilot measures/moat or legacy voting, silence approval, fixed-agent, daemon, or business-model assumptions. PRD §7 and §8 respect these boundaries. |
| 17 | Process-only audit event. Its “no invented protagonists/screens/approval rituals” constraint is satisfied by A1 and the absence of claimed observations; current PRD adds illustrative steps because U25 asked to elaborate the case. |
| 18 | Addendum: vendor-source design context and limits are placed in addendum §3; not adopted as IdeaPot policy or market evidence. |
| 19 | Process-only change record; the technical alternatives it says were preserved are in addendum §1, while PRD is now the full draft. |
| 20–22 | Process-only discovery history; U23/U24 subsequently settle pilot purpose and PRD mode. |
| 23–25 | PRD + process history: U23's pilot and conditional-commercialization decisions are in §1/§8; update/audit facts stay in memory. |
| 26 | Process-only: no extra materials and no blanket approval are not product features; PRD continues to use existing recorded inputs. |
| 27 | PRD workflow is process-only; Fast path is expressly selected in U24. No product requirement is inferred from the drafting method. |
| 28 | Process-only question/awaiting-user event superseded in part by U25. The unresolved private-content policy is now represented as FR-14–16 and A2/OQ-1 rather than fabricated as user direction. |

## Latest discussion and approval boundary

- **U23:** PRD §1 correctly records internal real-use pilot now and conditional commercialization after a good pilot. §8's A4 evaluation proposal is not a result or user-approved threshold; §9 leaves criteria and transition judgment open.
- **U24:** Fast path is an explicit process choice. It supports drafting from existing records with assumptions labeled; it does not make inferred policies user decisions.
- **U25:** The consultant example is elaborated without claiming real customer research (A1). Expert-selected sharing and system defaults are requirements (FR-14/15); the fact that not every expert–AI exchange is for others, and the purpose of avoiding overload, are reflected in FR-16–19/NFR-3. A2's private-by-default specifics and administrator assignment are still unapproved and phase-blocking, as §9 states. This does not silently promote “default settings exist” into “the user approved these particular defaults.”

## Evidence-backed gaps / boundaries for finalization

1. **Phase-blocking default policy remains a proposal:** D24 requires a default set but does not specify its values or who manages it. PRD A2 proposes private-by-default treatment and an initial settings owner; OQ-1 correctly requires the user to approve or revise these before UX/architecture policy is finalized. This is not a missing reflection of U25; it is an unresolved decision.
2. **Phase-blocking partial-execution policy remains a proposal:** D15 gives risk, importance and reversibility as factors, not a decision authority or stop rule. A3 supplies those specifics only as a proposal and OQ-2 requires approval/revision before execution-control policy is finalized.
3. **Pilot success and commercialization trigger are unspecified:** D21/U23 condition commercialization on a good pilot, but no criterion, evaluator or threshold was chosen. A4 is visibly labeled a measurement proposal; OQ-3 correctly defers criteria and the decision until pilot planning/review. Do not present A4 as observed pilot results or silently narrow scope to metrics.
4. **A1 names are illustrative only:** The PRD uses named example roles to make the requested existing consultant case concrete, and explicitly disclaims authentic protagonists/observations. Keep that boundary in any later reuse; no new customer evidence is available in the cited inputs.

No audit trail, reversal ledger, or source-by-source reconciliation is needed in `addendum.md`; that is process/audit material. The addendum appropriately contains design candidates and UX context, with user requirements and unresolved/proposed behaviors in the PRD and canonical memory.