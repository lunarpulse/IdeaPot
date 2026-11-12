# IdeaPot — Planning Artifacts

BMAD planning, design, test, and implementation artifacts for IdeaPot, version-controlled as part of the project repository at the `IdeaPot/` root. Tracking these under version control is intentional: provenance and decision lineage are core to the product thesis (we dogfood our own convergence/provenance philosophy on our own planning docs).

## What is IdeaPot?

A web workspace where an expert team builds shared context from incomplete requests and materials, develops understanding and agreement through two-way questions with an AI facilitator, and produces actionable artifacts. The current product definition, spec, UX and architecture contracts and the ticket tree live in `initiative-ideapot-shared-context/` (start with `brief-ideapot-shared-context/` and `spec-ideapot-shared-context/`).

The previous-generation description (a convergence engine for AI-generated artifacts) and its planning documents are preserved in `planning-artifacts/` and are not the current product definition.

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
