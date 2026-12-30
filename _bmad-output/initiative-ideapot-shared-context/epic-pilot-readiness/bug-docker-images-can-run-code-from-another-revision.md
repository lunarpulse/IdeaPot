---
id: 31
type: bug
title: "Docker images can run code from another revision"
parent: epic-pilot-readiness
covers: [P2]
after: []
refined: true
hitl: false
risk: high
severity: P2
---

# Docker images can run code from another revision

## Description

A pilot release or local gate image can build successfully but run code from a previous build on the same Docker daemon.

## Reproduction

1. Build a crate that prints `two` using a Docker target cache mount.
2. Change it to print `one`, set the source file's timestamp to 2020 and rebuild on the same cache.
3. Run the binary. Before the fix it printed `two` instead of `one`.

## Cause Hypothesis

Cargo compares file times. On a target cache shared by builds on one daemon, an artifact from another checkout can look newer than the requested source.

## Acceptance Criteria

1. **Given** the cache from a current release build, **when** `ee2a0948` is built using the corrected release Dockerfile, **then** its binary reports migrations through 23. Building the recorded current source archive next on that cache produces release `13.16`, which reports migrations through 24.
2. **Given** the two-version reproduction above, **when** the older source is rebuilt on the warm cache, **then** the binary prints `one`.
3. **Given** the same daemon, **when** the gate `test-kit-runtime` target is built, **then** the build succeeds.

An alternative to a fix would have been evidence that the original build already produced the requested binary. The recorded `two` output ruled that out.

## Boundaries

Keep the registry and target caches. Callers need no new build argument. Updating the actual pilot host remains operator work under 13.16.

## References

- parent — _bmad-output/initiative-ideapot-shared-context/epic-pilot-readiness/epic-pilot-readiness.md, P2
- build record — [Implementation Notes, Review Triage Log and Auto Run Result](bug-docker-images-can-run-code-from-another-revision-plan.md#implementation-notes)
- fix — commit `98fbfb51`

## Notes

- Risk is high because a green build can ship or test the wrong code. Severity is P2 because a separate target cache was a workaround.
- The fix touches sources in each cached compile `RUN` before compilation. Part A of the 13.16 playbook now describes updating the host without deleting pilot data.
- Outside the build checks, the plan records a monitored devcontainer upgrade: an account created on `13.15` could log in on `13.16`. It does not record a host upgrade or a `cargo xtask verify` result. The byte difference in `13.15` did not establish stale code; the second clean build was stopped.
