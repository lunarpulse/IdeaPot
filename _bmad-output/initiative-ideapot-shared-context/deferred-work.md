- source_plan: `_bmad-output/initiative-ideapot-shared-context/epic-team-demo/story-tracer-plan.md`
  summary: Make ledger event identifiers durable across processes (UUIDv7) instead of the process-local `IdPort::next_event_id` counter.
  evidence: `UuidV7Id::next_event_id` starts at 0 per process, so the seed CLI and the server both persist `metadata.event_id = 0` for their first event and every restart repeats values; no DB constraint depends on it today (the baseline `FakeId::new(1,1)` behaved the same), but AD-7 causation/correlation and entry 4's conformance suite need unambiguous event identity.

## Deferred from: code review of story-tracer-plan (2026-10-15)

- source_plan: `_bmad-output/initiative-ideapot-shared-context/epic-team-demo/story-tracer-plan.md`
  summary: Establish exact image/Compose tracer acceptance evidence.
  verdict: maybe-false; medium if the packaged flow is broken.
  evidence: Native server/browser execution does not exercise the image and Compose acceptance boundary; Docker is unavailable in this container. A clean image build and `docker compose --profile e2e run --rm --build playwright` in a Docker-capable environment must establish migration, stable seed reruns, assets, app readiness, and the owner-only browser flow. This review does not claim the unexecuted packaged flow passes or fails.
