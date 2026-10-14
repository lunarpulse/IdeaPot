# Off-the-shelf integration — round 2

Follow-up limited to release/license/source-location and deployment evidence. Accessed 2026-10-13. This is current evidence retrieved this run; it does not certify compatible versions.

## Findings

1. **Mem0 currently presents multiple operating modes:** library, self-hosted server, and cloud Platform. Its repository lists Apache License 2.0 and describes self-hosted server setup via Docker Compose. This is evidence for selectable operating model, not equivalence of feature sets: the README characterizes advanced self-hosted features as “Teasers” and its documentation elsewhere distinguishes Platform and OSS. [MEM9]
2. **Graphiti has an observed current release tag and Apache license.** The official GitHub release page surfaced `v0.30.2`, marked Latest, released “08 Sep 20:38” in the returned release result; the fetched release feed lists that tag first. GitHub repository metadata reports Apache License 2.0. The release-result date omitted an explicit year, so no full date is asserted. [MEM10, MEM11]
3. **Graphiti self-hosting entails operational dependencies and model integration.** Its repository README describes self-hosted operation with graph backends (Neo4j, FalkorDB, Neptune etc.), lists Python 3.10+, and states OpenAI is the default for LLM inference and embeddings. It says alternative providers may be used, with structured-output support important for ingestion. These details are repo README statements, not an independently verified compatibility matrix. [MEM11]
4. **Letta’s previously examined memory pages are explicitly legacy; its current main repository redirects implementers to `letta-ai/letta-code`.** The Letta repository reports Apache License 2.0 but says current source code is in the newer repo and the old repository contains the retired V1 API server. Therefore the prior blocks/archival features are historical evidence only; current API compatibility and release numbers were not established in this bounded follow-up. [MEM12]

## Revised role and fit observations

| Candidate | Current source evidence | Current version/license observation | Role caveat |
|---|---|---|---|
| Mem0 | `mem0ai/mem0` | GitHub repository metadata: Apache-2.0; no exact current release/package version retrieved | API-like memory layer; OSS and Platform differ. Hosted-service license/pricing contract not covered by OSS license. |
| Graphiti | `getzep/graphiti` | GitHub repository metadata: Apache-2.0; release feed observed latest `v0.30.2` (release result gives Sep 08, year not explicit) | Framework, not managed Zep; own graph backend and surrounding authorization/operations. |
| Zep managed | Zep v3 docs (round 1) | No current managed service release/license number established; hosted service is not covered by Graphiti’s OSS license observation | Managed context graph offering; actual contract, feature plan, data controls remain unverified. |
| Letta | `letta-ai/letta` points to `letta-ai/letta-code` for current code | Old repo metadata Apache-2.0; current repo release/license/version not retrieved | Stateful-agent runtime; do not rely on legacy V1 API pages as current plug-in memory contract. |

## Version and unknown-dimension register

- **No version compatibility claims made.** Graphiti has an observed release tag; Mem0 and Letta versions/packages were not confirmed from current release records. Even Graphiti’s tag does not establish compatibility with the documented graph backends, LLM APIs, or a target runtime.
- **Mem0’s advertised benchmark figures are excluded as unverified vendor performance claims.** The repository README itself says its managed-stack numbers use proprietary optimizations unavailable in OSS and says OSS gains may be directionally similar, not identical. This does not establish IdeaPot retrieval quality, costs, or token reduction.
- **Zep managed product’s license, detailed data retention/export/withdrawal controls and exact plan entitlements remain unknown in this research.** Graphiti Apache-2.0 cannot be generalized to the managed Zep service.
- **Letta current SDK semantics, release cadence, current self-hosted/cloud feature parity, authorization scope and archival CRUD compatibility remain unknown.** Repository source migration is a warning against treating v1 docs as present contract, not evidence the capabilities disappeared.
- **All three providers leave product-semantic integration unresolved in evidence reviewed:** current permission binding, private vs selectively shared derived memories, permission-change/withdrawal propagation through caches and generated summaries, stable meaning/version boundaries, and canonical facts vs consensus/decisions. Silence is unconfirmed, not feature absence.

## Source cards

- **MEM9** — Mem0, repository `mem0ai/mem0`, https://github.com/mem0ai/mem0 (accessed 2026-10-13; current page/repository metadata, no publication date). Repository metadata states Apache License 2.0. README distinguishes library, self-hosted server, and Cloud Platform; self-hosted setup shows Docker Compose. Quote: “Library | Self-Hosted Server | Cloud Platform.” Limit: repository snapshot/main branch, not a pinned release; hosted service terms are separate.
- **MEM10** — Graphiti, releases, https://github.com/getzep/graphiti/releases (accessed 2026-10-13; release result showed `v0.30.2` “Latest,” “08 Sep 20:38”; year not explicit in retrieved result). Quote: “v0.30.2 … Latest.” Limit: release listing establishes an observed tag only; no compatibility guarantee.
- **MEM11** — Graphiti, repository `getzep/graphiti`, https://github.com/getzep/graphiti (accessed 2026-10-13; current repository metadata/readme, no publication date). GitHub metadata reports Apache License 2.0. README describes the framework, self-hosted graph backend options and Python/model requirements. Quote: “Graphiti defaults to OpenAI for LLM inference and embedding.” Limit: vendor-maintained README, not independent compatibility testing.
- **MEM12** — Letta, repository `letta-ai/letta`, https://github.com/letta-ai/letta (accessed 2026-10-13; current repository metadata/readme, no publication date). Repository metadata reports Apache License 2.0. README locates active source in `letta-ai/letta-code` and identifies this repo as retired V1 API. Quote: “The current source code lives in [`letta-ai/letta-code`]”; “archive branch contains the retired Letta V1 API server.” Limit: current target repository’s exact release/license not retrieved; old repo metadata does not independently establish terms for newer artifacts.

## Stop reason

Two bounded rounds completed; maximum useful current-source coverage reached within the research budget. Remaining unknowns require current provider-specific release/API/contract inspection and cannot be inferred from the retrieved sources. No additional provider added because the three named roles span memory API, temporal graph, managed graph service, and agent-runtime memory; no evidence-based gap demanded a fourth candidate.