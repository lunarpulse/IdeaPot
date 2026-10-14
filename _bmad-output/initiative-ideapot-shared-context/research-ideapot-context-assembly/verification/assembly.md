# Assembly strategies — verification

Checked `digests/assembly-strategies-r1.json` and its companion Markdown on 2026-10-13. This is a fresh, limited spot-check of STR-1, STR-2, STR-4, STR-S6, and STR-6—not adoption advice or a re-audit of the digest.

| Claim | Result | Evidence / limits |
|---|---|---|
| STR-1 — request-scoped context seam | **Generic seam corroborated; exact APIs declared, medium** | Google's ADK architecture article describes recomputing a working context for each invocation through ordered processors; Microsoft Learn documents context providers adding context before each invocation and processing data after. Different publishers corroborate the generic seam, not exact APIs, compatibility, or security guarantees. |
| STR-2 — compaction vs long-term retrieval | **Generic distinction verified; exact ADK API/version claims declared, medium** | ADK documents `EventsCompactionConfig` (`token_threshold`/`event_retention_size` and `compaction_interval`/`overlap_size`) and its supported-language versions. Microsoft's separate compaction page and LangGraph's memory overview independently corroborate the generic pattern: reduce/manage conversation history separately from cross-session memory. Neither confirms ADK's exact fields, versions, summary fidelity, or policies. |
| STR-4 — session identity vs provider namespace | **Declared, unverified; medium** | Microsoft Learn directly states service conversation IDs may be scoped to an API key/project and recommends server-side ID storage plus authenticated user/tenant checks before resuming. This is primary-source support for Microsoft's warning, not independent corroboration. The warning does not establish a general permission system. LangMem's runtime namespaces document addressing, not authorization enforcement. |
| STR-S6 — combined LangGraph / Memory / LangMem citation | **Citation mismatch flagged** | Opened all three cited pages separately. The overview supports orchestration and the mock `StateGraph` quickstart; the Memory overview supports thread vs cross-session scopes/stores; the LangMem guide documents `create_manage_memory_tool`, `create_search_memory_tool`, runtime namespace, and an example indexed store naming `openai:text-embedding-3-small`. One URL/card does not itself support APIs described only on the other pages. They remain first-party declarations from one ecosystem, not independent confirmation. Cite each page for its particular claim. |
| STR-6 — separate user/facilitator projections | **Design inference, not source-verified product behavior** | Keep the digest's `[INFERENCE]` designation. The inspected sources describe mechanisms, scopes, and app-level checks; none guarantees the proposed authorization, purpose limitation, provenance/versioning, or preservation of disagreement. |

## Sources actually inspected

- Google Developers Blog, [Architecting efficient context-aware multi-agent framework for production](https://developers.googleblog.com/en/architecting-efficient-context-aware-multi-agent-framework-for-production/) — dated 2025-12-04; accessed 2026-10-13.
- Google ADK, [Compress agent context for performance](https://adk.dev/context/compaction/) — publication date not shown; accessed 2026-10-13.
- Google ADK, [Memory: Long-term knowledge with MemoryService](https://adk.dev/sessions/memory/) — publication date not shown; accessed 2026-10-13.
- Microsoft Learn, [Context Providers](https://learn.microsoft.com/en-us/agent-framework/concepts/agents/conversations/context-providers) — dated 2026-09-09; accessed 2026-10-13.
- Microsoft Learn, [Conversations & Memory overview](https://learn.microsoft.com/en-us/agent-framework/concepts/agents/conversations/) — dated 2026-05-28; accessed 2026-10-13.
- Microsoft Learn, [Compaction](https://learn.microsoft.com/en-us/agent-framework/concepts/agents/conversations/compaction) — dated 2026-09-08; accessed 2026-10-13.
- LangChain docs, [LangGraph overview](https://docs.langchain.com/oss/python/langgraph/overview) — publication date not shown; accessed 2026-10-13.
- LangChain docs, [Memory overview](https://docs.langchain.com/oss/python/concepts/memory) — publication date not shown; accessed 2026-10-13.
- LangMem docs, [How to Use Memory Tools](https://langchain-ai.github.io/langmem/guides/memory_tools/) — publication date not shown; accessed 2026-10-13.

Exact APIs/version support and Microsoft session-scope guidance have no independent corroboration in this spot-check, so they remain unverified declarations at medium confidence. No tests, package/release checks, or authorization behavior were exercised. Structured claim records and excerpts are in `assembly.json`.
