# U32 — UX direction reconciliation

**Input:** `../forge-ideapot-shared-context/discussion.md` lines 906–912 (U32 and A30); current decision `../forge-ideapot-shared-context/decisions.md` lines 247–253 (D28). **Spines:** `DESIGN.md` and `EXPERIENCE.md`, as cited below. Final PRD/addendum take precedence over brief/addendum if they conflict; this review finds no U32 conflict requiring background sources.

## Result

**Clean reconciliation; no actual omission or contradiction found.** All nine user-confirmed items are represented, and concrete choices remain labeled proposals rather than being silently promoted to user evidence. No reviewer-gate authorization is inferred. This is an input reconciliation, not approval of either spine or its proposed visual/mobile behavior.

## Item-by-item check

| U32 input (discussion.md:908) | Spine treatment and citation | Reconciliation |
|---|---|---|
| Laptop documentation reviews | `EXPERIENCE.md` “Foundation” (39) and “Responsive & Platform” (163–164); `DESIGN.md` “Brand & Style” (195) and “Layout & Spacing” (216–219) | Faithful priority: document review is explicit and laptop-first; narrow laptop/zoom retains the whole permitted workflow. No unsupported claim that this is research-observed. |
| Use during meetings | `EXPERIENCE.md` “Foundation” (39), “Responsive & Platform” (163); `DESIGN.md` “Brand & Style” (195) | Explicitly included alongside review. The interaction contract does not invent meeting recording or claim to recover undocumented speech (`EXPERIENCE.md` A-X1-F1, 224). |
| Limited mobile view | `EXPERIENCE.md` fixed boundaries (48), “Responsive & Platform” (159–165), Open Decisions A-M1 (251), and `DESIGN.md` “Brand & Style” (195), “Layout & Spacing” (220), “Sources & Open Items” (281) | The read-only detail of A-M1 is correctly marked an unapproved proposal and implementation-stage blocker, not a user choice or a defect presumed fixed. Exact permitted mobile actions remain open. |
| No selected reference | `DESIGN.md` “Brand & Style” (189); `EXPERIENCE.md` “Foundation” (41) | No chosen reference/system is asserted; the experience spine says no visual references are available. Proposed tokens are not represented as selected references. |
| Innovative | `DESIGN.md` “Brand & Style” (189), “Do's and Don'ts” (275) | Kept as an aspiration. The spine explicitly rejects treating it as proof of originality or permission for gratuitous decoration. No novelty/adoption claim is made. |
| Intuitive | `DESIGN.md` “Brand & Style” (189), “Do's and Don'ts” (270–275); `EXPERIENCE.md` “Foundation” (39) | Direction retained; neither improved intuitiveness nor usability is claimed as an observed result. Proposed information hierarchy is design interpretation, not user-confirmed layout. |
| Ergonomic | `DESIGN.md` “Brand & Style” (189–195), “Layout & Spacing” (216–222), “공통 포커스·상태·가독성” (262); `EXPERIENCE.md` “Foundation” (39), “Accessibility Floor” (149–155) | Retained as a goal with proposed accessibility/interaction measures. The spines distinguish proposed values from measurements and make no validated-comfort claim. |
| Clean | `DESIGN.md` “Brand & Style” (189–193), “Elevation & Depth” (226), “Do's and Don'ts” (270–275) | Preserved as a goal, not converted into a narrow visual style requirement; clarity is pursued without deleting meaningful dissent, uncertainty, or source limits. |
| No clutter | `DESIGN.md` “Brand & Style” (193), “Layout & Spacing” (216–219), “Do's and Don'ts” (270–275); `EXPERIENCE.md` “Information Architecture” (54, 71), `context-summary` (95), `attention-list` (107) | The proposal gives a hierarchy and optional detail while explicitly preserving meaningful minority views and uncertainty. The 12 logical surfaces are explicitly not 12 peer tabs/pages. Their grouping remains an A-X1 design proposal (`EXPERIENCE.md` 45–49), not a user-selected pattern or observed low-clutter solution. |

## Risk checks

- **Attention hierarchy:** The summary prioritizes current judgment, changes, uncertainty, dissent, evidence-access limits, and the user's action; detail remains selectively available (`EXPERIENCE.md` 95, 111; `DESIGN.md` 193, 240, 270). This respects “clean/no clutter” without hiding important content. The 12-surface grouping and navigation are expressly A-X1 proposals (`EXPERIENCE.md` 47, 54–71); no evidence establishes that this proposal is intuitive or uncluttered in use.
- **Accidental privacy exposure:** Private facilitator content starts private; sharing requires selection and preview of exact content, derived dependencies, recipients, scope, and permissions (`EXPERIENCE.md` 100–106; `DESIGN.md` 245–246, 251). Restricted names/details are not exposed (`EXPERIENCE.md` 71, 106, 136; `DESIGN.md` 251). These are proposed behavioral safeguards, not empirical proof of zero exposure.
- **Zoom/narrow-laptop action retention:** Width/zoom does not change authorization; navigation may collapse and details may reflow, but permitted laptop actions remain available (`EXPERIENCE.md` 49, 164; `DESIGN.md` 195, 218, 222, 262, 274). This directly protects laptop review/meeting use rather than applying the mobile restriction to a narrow laptop.
- **Mobile boundary:** A-M1's specific read-only boundary is still pending user confirmation in both spines (`EXPERIENCE.md` 48, 159–165, 251; `DESIGN.md` 220, 281). Do not report it as approved, resolved, or an omission in need of correction merely because the proposal is concrete.
- **Evidence discipline:** Innovation/ergonomics/cleanliness are targets, not measured results (`DESIGN.md` 189–191, 199, 262; `EXPERIENCE.md` 39). Fast-path colors, typography, layout and dimensions are A-V1 proposals (`DESIGN.md` 191–222; `EXPERIENCE.md` 278), while A-X1 grouping/flows are unconfirmed (`EXPERIENCE.md` 47–49, 276). No usability, adoption, or novelty outcome is asserted.

## Remaining caveat (not a gap)

The record does not specify a user-approved physical layout, a concrete visual reference, mobile action policy, or evidence that a proposed hierarchy achieves intuitiveness/ergonomics/low clutter. Those are correctly left as proposals or open confirmation points rather than invented requirements or claims. No additional direction should be inferred from this reconciliation.
