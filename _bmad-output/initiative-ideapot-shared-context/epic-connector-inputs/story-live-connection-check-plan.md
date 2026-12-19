---
title: "Live GitHub and Slack connection check: operator checklist, record form and safety script (11.14)"
type: 'chore'
ticket: 14
created: '2026-12-19'
status: in-progress
baseline_revision: '4b9e0c0c9074636383e08dca8c94b527f029212b'
route: 'oneshot'
route_source: 'auto'
risk: 'high'
review: 'none'
review_source: 'auto'
lenses_ran: []
review_loop_iteration: 0
followup_review_recommended: false
context:
  - '{project-root}/docs/connector-credentials.md'
  - '{project-root}/docs/pilot-operations.md'
  - '{project-root}/docs/pilot-records.md'
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/deferred-work.md'
warnings: []
deferred: []
blocked_at: "2026-12-19"
blocked_reason: "Agent checklist and record form done; the operator has not issued the test secrets or run the live checks yet; the fixtures and adapter tests follow the operator's differences table"
---

## Implementation Notes

oneshot route: the agent's part of 11.14 is documentation, one small offline safety script and its wiring. No product, adapter, fixture or compose behavior changed. The operator's part (test GitHub repository and Slack workspace, the two tokens, the uncommitted override, the live runs, the filled record) is pending, and so is the agent's second part (a fake-host fixture and an adapter test per recorded difference), so the ticket stays open.

**Made.**

- `docs/connector-live-check.md` (new; a separate file because `connector-credentials.md` is already the secret runbook): rules (test objects only, no token, secret, identifier or message text recorded; observed not expected; the operator's statement is the evidence), prerequisites (13.15, 13.17, the 13.2 pilot, a sharing administrator who is a topic member, the Guard of `connector-credentials.md`, direct egress), the uncommitted wiring (everything under the git-ignored `secrets/`: two secret files typed with `read -s`, `secrets/live/connectors-live.json`, `secrets/docker-compose.live.yml` added through `IDEAPOT_PILOT_EXTRA_COMPOSE_FILES`; `IDEAPOT_CONNECTORS_CONFIG`, `IDEAPOT_CONNECTOR_SECRETS_DIR`, `connectors check`, `admin connector-scope grant|list|revoke`), the test content to prepare, a checklist of 18 GitHub, 18 Slack and 5 both-service scenarios, read-only provider probes (`curl -H @-` with the header on stdin, `jq` filters that print only a status word or Slack `error` word), commands for "no secret and no provider identifier in logs and ledger" (`scripts/pilot-release.sh compose logs`, `grep -c`, `psql` counts over `events.payload` and `topic_content.body`, event-type lists before and after), cleanup, and what follows.
- `docs/connector-credentials.md`: new section "Live connection check (ticket 11.14)" with the unfilled execution record (scenario tables G/S/B with Observed, Shown, Provider, Differs, a logs and ledger table L1-L4), the differences table pre-seeded with 23 open assumptions (D-1 to D-23, each with the file and line where it was recorded and an empty column for the agent's fixture and adapter test), the pass rule, where it is recorded and what it unblocks (11.12, then 16.1) and the statement that the fixture and adapter-test work is the agent's after the operator returns the table. The Slack paragraph, the Guard paragraph and "Not covered yet" now point at it.
- `scripts/check-connector-override.sh` (new, offline, 27-check `--self-test`): fails when `secrets/` or a `docker-compose.override.yml` is tracked, when the four live files are not git-ignored, when `.dockerignore` lacks `secrets`, when a tracked file holds a Slack or GitHub token-like string, a webhook URL or a private key block, or when the two record documents name a Slack id, a permalink, a workspace host, a GitHub repository URL, an installation or app id or an e-mail address. It prints `file:line: reason` only, never the matched text. Wired into `cargo xtask verify` (`--check` and `--self-test`, `xtask/src/main.rs`).
- `scripts/pilot-release.sh`: one header comment widened (the extra compose files are no longer "test rehearsals only").

**Open assumptions collected** (each is a differences row with its source line): `commits/heads|tags|sha` forms (deferred-work.md:813), reviewed commit unreachable from compare 404/422/`behind`/`diverged` (:833, git-versions plan :141), merge-parent path history (:834), symlink, submodule, directory, LFS and over-1 MiB shapes (:814-816), 401/403/404 meaning for a private repository (git plan :249), rate limit by `x-ratelimit-remaining` versus secondary limits (git plan :74, git.rs:541), redirect on a renamed repository (:820), shared client headers (web.rs:213), token permissions, Slack answer shapes and scopes (:839, slack plan :46), `ok:false` code mapping and removed-bot, deleted-message and not-joined-channel behavior (slack plan :56, :49, :81, :275), 429 and `Retry-After`, mrkdwn notation and subtypes (slack plan :52, slack.rs:829), window `oldest`/`latest`/`inclusive`, page size and cursor (slack.rs:57), display name order (slack.rs:796), permalink form (slack plan :47), real 401/403 classification for a rotated-out secret, and an unresolvable host.

**Checks against the repository.** Env names, file names, mount paths, the config version and fields, scopes, directory and file mode rules, `scripts/pilot-release.sh compose` usage, `/app/cli` subcommands and flags (`connectors check`, `admin connector-scope grant|revoke|list`, `admin sharing admin add`, `admin topic-member admit`), the `events` (`event_type`, `payload` bytea) and `topic_content` (`body`) tables and the UI sentences follow the existing docs, README and code. `curl -H @-` was run once against a local test server (the header reached it from stdin, nothing on the command line). The `psql` queries could not be run here (no PostgreSQL server binary on this workstation; `psql` 17 exists as a client only); their syntax is standard and plain SQL, and the review read them against the migrations. Docker was not used.

## Review Triage Log

One independent read-only pass (a blocking `omp -p` child with read, grep and glob tools only) over `docs/connector-live-check.md`, the new section of `docs/connector-credentials.md` and `scripts/check-connector-override.sh`, looking for secret-recording risks, invented commands, flags and names, contradictions with `connector-credentials.md` and the pilot docs, script defects and scenario coverage.

| Finding | Class | Action |
|---|---|---|
| The UI button is `Compare with the newer version`, not `…reviewed version` | patch | Fixed in G5 |
| Grant commands need the `--as` handle to be a sharing administrator and a member of the topic | patch | Added to the prerequisites with `admin topic-member admit` |
| The G7 compare probe printed only the HTTP status, but `diverged` and `behind` arrive as a 200 | patch | Added a second probe that prints only the compare `status` word; D-2 and G7 name it |
| The Guard of `connector-credentials.md` is not mentioned although the check sets `IDEAPOT_CONNECTORS_CONFIG` on the pilot | patch | Prerequisite added; the Guard paragraph now says entry 5 is done and names the temporary 11.14 use |
| `NEEDLE` value was on the `docker` and `psql` command lines | patch | `export NEEDLE` with `-e NEEDLE` and `\set needle `printenv NEEDLE`` |
| Typed identifiers land in shell history; `umask 077` stayed set; the log copy had no cleanup | patch | Rule added (`unset HISTFILE`); the log block runs in a subshell with a `trap` |
| No command for B1; "secrets only under `secrets/`" contradicted the old-value copy | patch | B1 gives the `read -s`, `install` and `mv` commands; the rule names the `0700` old-value directory |
| B3 needs the refused token that B2 restores away | patch | B3 is done inside B2, before the restore |
| The record had L1-L4 but the document L1-L3 | patch | Document split into L3 (stored text, query moved) and L4 (CLI) |
| G17 was pre-filled `not-applicable` although nothing was observed; pass rule 1 contradicted "no pass" | patch | G17 is `<operator>` with a hint; the pass rule allows `not-applicable` only with a reason; `Observed` is defined as "ran and result seen" |
| No Slack equivalent of the out-of-scope refusal; no Slack transient failure; "nothing recorded" had no check step | patch | S18, `live-unreachable-slack` with B4 for Slack, and query 1 before and after for G12, S18 and B4 |
| `jq`, `curl` 7.55 and bash not listed as prerequisites | patch | Added to the rules |
| Over-1 MiB file may answer 403 rather than `encoding: none`; S14 is below the budget page size | patch | D-5 names the 403; S14 says it usually stays `not-triggered` |
| Script: `grep -P` or `git grep` failures passed silently; a missing record document was skipped; `--check --root` was refused; global git excludes could mask a case; missing self-test cases; Slack `A`/`E`/`F` ids | patch | PCRE probe and `git grep` status checked (exit 2); missing document is a problem; argument loop; `GIT_CONFIG_GLOBAL=/dev/null` and `GIT_CONFIG_NOSYSTEM=1` in the self-test; cases added for `xapp-`, `github_pat_`, permalink, a direct-message id, a missing document and `--check --root`; id letter set widened |
| `pilot-release.sh` header says the extra compose files are for test rehearsals only | patch | Comment widened |
| Synthetic topic and materials stay in the append-only ledger and backups | patch | Sentence added to the cleanup section |
| G9 should also compare event types before and after | declined | A denied refresh may legitimately record an access loss; only G12, S18 and B4 must record nothing |
| `grep -P` on invalid UTF-8 in a record document would be silent | declined | Both documents are valid UTF-8 text; the self-test and `--check` run on them |
| Secret risks in the token entry and the probes (stdin header, `jq` filter) | none | Kept as written |

Patches 15, deferred 0, rejected 2.

## Verification

**Checks run:** `bash scripts/check-connector-override.sh --self-test` (exit 0, 27 checks) and `bash scripts/check-connector-override.sh` on this checkout (exit 0); `bash scripts/pilot-release.sh --self-test` (exit 0, after the comment edit); `cargo xtask verify` (exit 0, "ALL GUARDS PASSED", `Connector override check self-test ... PASS`).

**Not run:** the commands of the live check themselves (they need the operator's accounts and the pilot host), the `psql` queries (no server here) and anything with Docker.

## Auto Run Result

- **Status: `in-progress`, blocked. The operator's live check and the agent's follow-up are pending; the ticket is not `done`.** No pass is recorded.
- Changed: added `docs/connector-live-check.md`, `scripts/check-connector-override.sh` and this plan; changed `docs/connector-credentials.md` (record section), `xtask/src/main.rs` (wiring) and one comment in `scripts/pilot-release.sh`. No product, adapter, fixture or compose file changed.
- Review: one read-only pass, 15 patches applied, 2 declined (see the log).
- Still the operator's: create the test repository and Slack workspace objects, issue the two test tokens, make the uncommitted override under `secrets/`, run the checklist on the pilot host, fill the record in `docs/connector-credentials.md` and return the differences table, then clean up and revoke the tokens.
- Then the agent's: for every `differs` row, a fake-host fixture (`e2e/fixtures/connector-git.json`, `connector-slack.json`, `crates/adapters/src/connector/fake_git.rs`, `fake_slack.rs`) and an adapter test (`crates/adapters/tests/connector_git.rs`, `connector_git_track.rs`, `connector_slack.rs`) so the adapter matches the real service, with the test names written into the differences table; only then can 11.14 be marked `done`, which unblocks 11.12 and, after it, 16.1.
- Remaining risk: every behavior of the real services is unverified until the operator runs the check; the differences table lists what is most likely to differ.
