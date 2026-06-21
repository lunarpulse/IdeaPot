# IdeaPot — Planning Artifacts

BMAD planning, design, test, and implementation artifacts for IdeaPot, version-controlled as part of the project repository at the `IdeaPot/` root. Tracking these under version control is intentional: provenance and decision lineage are core to the product thesis (we dogfood our own convergence/provenance philosophy on our own planning docs).

## What is IdeaPot?

A **universal team convergence engine for AI-generated artifacts**. AI increasingly produces first-draft artifacts (PRDs, ADRs, design docs, RFCs, policies) faster than teams can converge on them. IdeaPot owns that new bottleneck: structured, accountable, AI-assisted convergence with full provenance.

- **Wedge:** BMAD-method workflow outputs (first adapter).
- **Ceiling:** any AI-drafted artifact a team must converge on.

Replaces the manual loop: local BMAD + AI → Confluence → Teams meeting → manual comment collection → AI re-edit → repeat.

## Repository Layout

```
_bmad-output/
├── brainstorming/          # Ideation sessions (source of the product vision)
├── planning-artifacts/     # Product Brief, PRD, epics & stories
├── test-artifacts/         # Test design, traceability, NFR assessments
└── implementation-artifacts/  # Implementation notes, sprint status
```

## Provenance

- `brainstorming/brainstorming-session-2026-06-20-001.md` — founding ideation session (38 ideas, 3 techniques, 6 themes, 10-agent architecture).

## Roadmap (planning sequence)

1. **Product Brief** — vision, users, AI-era positioning, MVP wedge, moat.
2. **PRD** — functional requirements for the convergence loop, voting, provenance, constitution, agents.
3. **Architecture** — the 10-agent system, model routing, sync/async execution, access boundaries.
