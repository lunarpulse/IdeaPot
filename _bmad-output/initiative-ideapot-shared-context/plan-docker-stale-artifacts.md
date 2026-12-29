---
title: 'A Docker build never reuses artifacts compiled from other sources'
type: 'bugfix'
ticket: ''
created: '2026-12-29'
status: 'built'
baseline_revision: '7e709206e9ae85ba855e42630185825e7b5cac62'
route: 'full'
route_source: 'pinned'
risk: 'high'
review: 'quick'
review_source: 'auto'
lenses_ran: ['quick']
review_loop_iteration: 0
context: []
---

<frozen-after-approval reason="human-owned intent — do not modify unless human renegotiates">

## Intent

**Problem:** The `target` cache mount of `Dockerfile` and `e2e/Dockerfile.gate` is shared by every build on a Docker daemon, and Cargo compares file times. A source older than a cached artifact (`git archive` of a commit, an older worktree) is not rebuilt: the build succeeds with the other source's code. A pilot release or a local gate can then carry code that is not the code asked for.

**Approach:** Every `RUN` that compiles into a cached target touches the sources first, in the same `RUN`. Then update the pilot host with a release image built this way, keeping its data (user's choice, 2026-12-29).

## Boundaries & Constraints

**Always:** the touch is in the same `RUN` as the compile; the registry and target cache mounts stay.

**Never:** remove the target cache; add a build argument the callers must set; change the product.

## I/O & Edge-Case Matrix

| Scenario | Input / State | Expected Output / Behavior | Error Handling |
|----------|--------------|---------------------------|----------------|
| Older source after newer | file times older than the cached artifacts, content differs | the binary is built from the given source | No error expected |
| Old commit after current code | `ee2a0948` built with the current `Dockerfile` on the same cache | build succeeds, embeds migrations up to 23 | No error expected |
| Current code after the old commit | `git archive HEAD` | embeds migrations up to 24 | No error expected |

</frozen-after-approval>

## Code Map

- `Dockerfile` -- builder and test-kit-builder `RUN`s compile into cache mounts.
- `e2e/Dockerfile.gate` -- bundle, cli-builder, test-kit-builder, production-builder `RUN`s.
- `docs/pilot-host-envelope-playbook.md` -- host steps that load a release image.

## Tasks & Acceptance

**Execution:**
- [x] `Dockerfile`, `e2e/Dockerfile.gate` -- touch the sources before each compile -- Cargo then rebuilds the workspace crates from the given sources.
- [x] `docs/pilot-host-envelope-playbook.md` -- update step that loads and promotes `13.16`; how to build an old commit.

**Acceptance Criteria:**
- Given a cache filled from newer sources, when older sources are built, then the result runs the older sources' code.
- Given the fixed gate Dockerfile, when its test-kit image is built, then the build succeeds.

## Implementation Notes

- Reproduced before the fix (2026-12-29, two-line crate on a cache mount): after building `two`, building `one` with a file time of 2020 succeeded and printed `two`. With the touch it prints `one`.
- Cost: an execution of a compile `RUN` rebuilds all workspace crates; dependencies stay cached. Times are in Auto Run Result.
- The pilot image `13.15` differs byte for byte from a clean build of the same commit. That does not prove stale code: whether two clean builds are identical was not established (the second clean build was stopped). It is replaced by `13.16` for that reason.
- At the user's request the devcontainer's Docker build cache (33 GB) and 351 IdeaPot test images were removed; the pilot images `13.15`, `13.16-a` and `13.16` remain.

## Plan Change Log

## Review Triage Log

One light read-only review (2026-12-29), 3 findings, none on the Dockerfiles:

| # | Finding | Verdict | Action |
|---|---|---|---|
| 1 | Returning to `13.15` after a failed promote is not guaranteed | low: `13.15` and `13.16` both embed migrations up to 24 and event schema 1, so the guard accepts it | reason added to the playbook |
| 2 | The first playbook's start-again command still named `13.15` | medium | the command now reads the current release from the release record |
| 3 | Nothing in Part A ties the loaded image to its sources | medium | the playbook requires the image id and names the source commit |

## Verification

**Commands:**
- `docker build --target runtime` of the current code, then of `ee2a0948` with `-f Dockerfile`, then of `git archive HEAD` -- expected: all succeed, migrations 24, 23, 24
- `docker build -f e2e/Dockerfile.gate --target test-kit-runtime` -- expected: succeeds
- `cargo xtask verify` -- expected: ALL GUARDS PASSED

## Auto Run Result

- 2026-12-29, all on one cache: current code 972 s (empty cache), `ee2a0948` with the current `Dockerfile` 563 s (migrations 23; it failed before the fix), `git archive HEAD` as release `13.16` 565 s (migrations 24), gate `test-kit-runtime` 557 s.
- Update rehearsal in the devcontainer: `13.15` to `13.16` with monitoring; the account made on `13.15` logs in on `13.16`. The host itself has not been updated yet: a host agent runs Part A of the playbook.
