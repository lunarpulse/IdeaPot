---
title: '8.22 백업 거부 규칙의 자체 시험을 기본 검증에 포함한다'
type: 'chore'
ticket: '22'
created: '2026-12-18'
status: 'done'
baseline_revision: 'c836e4cb6ba98e9e1e68a05b0ead522edb4c7df9'
route: 'oneshot'
route_source: 'auto'
risk: 'low'
review: 'thorough'
review_source: 'pinned'
lenses_ran: ['blind-hunter', 'edge-case-hunter', 'verification-gap', 'intent-alignment']
review_loop_iteration: 0
followup_review_recommended: false
context:
  - '{project-root}/CONVENTIONS.md'
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/epic-audit-and-deletion/story-untitled-15-plan.md'
warnings: []
deferred: []
---

<intent-contract>

## Intent

**Problem:** 8.15가 `scripts/pilot-backup.sh backup`에 증명되지 않은 삭제 요청(`unproven>0`)의 거부를 넣었고 `--self-test`의 81~90단계가 그 규칙을 가짜 docker로 확인하지만, `cargo xtask verify`와 CI(`determinism.yml`의 `positive-controls`가 `cargo xtask verify`를 실행)는 이 자체 시험을 돌리지 않는다. 그래서 거부 기준이 바뀌어도 기본 검증은 통과한다 (8.15 검토의 이월 항목, 8.19 CLI 시험과 짝).

**Approach:** `xtask/src/main.rs`의 기존 셸 검사 방식(`run_pilot_records_check`)으로 `scripts/pilot-backup.sh --self-test`를 `cargo xtask verify`에 추가한다. Docker·네트워크·실행 중인 스택 없이 돌고(자체 시험은 가짜 docker 함수를 쓴다), 실패하면 시험의 표준 출력과 표준 오류를 보여 주고 검증을 실패로 끝낸다. 별도 CI 작업·워크플로 변경은 없다.

</intent-contract>

## Implementation Notes

Oneshot: 한 파일(`xtask/src/main.rs`)의 작은 변경과 문서 문장 갱신이라 직접 구현한다. `run_pilot_records_check`의 셸 실행을 `run_shell_script(root, script, flag)`로 뽑아 두 검사가 함께 쓰고(실패하면 스크립트 이름·플래그·표준 출력·표준 오류를 낸다), `cargo xtask verify`에 "Pilot backup refusal self-test" 줄을 더했다. 단위 시험 둘(`run_shell_script`가 두 스트림을 보여 주며 실패하는지, 플래그를 넘기는지)을 `xtask/src/main.rs`에 두었다.

검토가 지적한 "한 번 손으로 한 변이 확인뿐"을 막으려고(patch) 양성 대조 `pc_pilot_backup_loosened_refusal`을 더했다. 이 대조는 `scripts/`와 `docker-compose.yml`의 임시 사본에서 거부 기준 `unproven > 0`을 `> 2`로 바꾸고, 자체 시험이 "recovery gate step 81"로 실패해야 통과한다(규칙 문장이 정확히 한 번 있어야 하며, 실제 스크립트는 건드리지 않는다). 자체 시험은 `node`와 `flock`을 요구하지만 Docker·네트워크·스택은 요구하지 않는다(가짜 docker 함수 사용).

문서: `docs/pilot-operations.md`(Backups의 자체 시험 문단), `README.md`(백업 명령 문단), `deferred-work.md`(8.22 절). 8.15 계획의 "xtask·CI가 돌리지 않는다" 이월 항목은 이 티켓이 닫는다(그 계획은 완료 기록이라 고치지 않는다).

## Plan Change Log

## Review Triage Log

### 2026-12-18 — Review pass
- verdicts: 15 findings (blind 6, edge 7, verification-gap 1 other, intent-alignment 1; 아래 행은 같은 원인의 항목을 묶는다) — high 0, medium 0, low 10, false 5, maybe-false 0
- reviewer note: 이 세션에는 하위 에이전트를 띄우는 도구가 없어, 네 렌즈를 도구 없는 `completion(model="slow")` 호출로 돌렸다(diff와 읽기 전용 맥락을 프롬프트에 인라인). 렌즈 지침은 그대로 썼다.
- findings:
  - `[low]` `[patch]` blind 1: README가 `--self-test`를 `restore`에 붙여 읽힘 — 문장을 별도 명령 항목(`scripts/pilot-backup.sh --self-test`)으로 고쳤다.
  - `[low]` `[reject]` blind 2·edge 1: `node`·`flock` 부재 시 불친절한 실패 — 문서가 두 요구를 밝히고, 없으면 스크립트가 `node: command not found`와 단계 번호를 낸다(출력이 그대로 보인다); CI는 ubuntu-latest(둘 다 있음). 사전 점검은 복잡성만 더한다.
  - `[false]` `[reject]` blind 3: 계획 기록이 미완이다 — 이 검토 시점의 `in-review` 상태와 빈 절은 의도된 중간 상태이며, 종료 때 채웠다.
  - `[low]` `[patch]` edge 7(claim): 계획이 "단위 시험 하나"라 썼으나 둘을 더했다 — Implementation Notes를 사실대로(둘) 고쳤다.
  - `[low]` `[patch]` blind 4·IA: `cmd_verify` 배선과 변이 확인이 한 번의 손 작업뿐이다 — 양성 대조 `pc_pilot_backup_loosened_refusal`을 더했다(사본 변이 → 81단계 실패 요구). `run(...)` 줄 삭제는 소스 문구 시험이라 따로 두지 않았다.
  - `[low]` `[reject]` blind 5·edge 3: 타임아웃·스트림 구분이 없다 — `run_pilot_records_check`와 같은 기존 실행 방식이며, 자체 시험은 임시 디렉터리만 쓰고 막히는 경로가 없다. 새 기능이 아니다.
  - `[low]` `[reject]` blind 6(a)·edge 4: `repo_root`의 `..`와 `PathBuf` 표기 — 스크립트가 `cd … && pwd -P`로 `ROOT`를 정규화하므로 `inside_dir` 판정은 영향이 없다(`false`); 표기는 기존 코드의 그대로다.
  - `[low]` `[reject]` blind 6(b)·edge 6: 시험이 실패 시 임시 디렉터리를 남긴다 — 프로세스 ID별 이름, 기존 xtask 시험(`plan_hygiene`·`registration`)과 같은 방식; 실패 때만 `/tmp`에 남는다.
  - `[false]` `[reject]` edge 2·vg 1: GNU `stat -c`는 macOS에서 안 된다 — 이 저장소의 스크립트 자체 시험들이 이미 GNU 도구를 쓰고, `cargo xtask verify`는 CI의 ubuntu-latest 작업(`determinism.yml` 96–106행)에서만 돈다.
  - `[false]` `[reject]` edge 5: 호출자 환경(`IDEAPOT_*`·`COMPOSE_PROJECT_NAME`)이 결과를 바꾼다 — 자체 시험은 쓰는 모든 장면에서 `IDEAPOT_PILOT_STATE_DIR`·`COMPOSE_PROJECT_NAME`을 서브셸에서 직접 지정한다(`pilot-backup.sh` 809·829·977·993행).
  - `[false]` `[reject]` IA: 의도는 `cargo xtask verify` 전체 면에서 실제 스크립트의 81단계 실패를 요구한다 — 양성 대조가 같은 변이로 같은 단계를 자동으로 요구하고, 손 변이 결과(아래)가 `cargo xtask verify`의 종료 1과 81단계 줄을 직접 보인다.

## Auto Run Result

- **Status:** done, route oneshot, review thorough (four lenses run as stateless `completion` calls; no subagent tool in this session).
- **Summary:** `cargo xtask verify` now runs `scripts/pilot-backup.sh --self-test` ("Pilot backup refusal self-test"), without Docker, network or a stack; a failure prints the script's stdout and stderr and fails the verification. A positive control proves the verification fails at self-test step 81 when the refusal rule tolerates two unproven requests.
- **Files changed:** `xtask/src/main.rs` (shared `run_shell_script`, the new check, the positive control, two unit tests); `docs/pilot-operations.md`, `README.md`, `_bmad-output/initiative-ideapot-shared-context/deferred-work.md` (8.22 section); this plan.
- **Review breakdown:** patches 1 (the positive control; the README sentence also fixed), deferred 0, rejected the rest with reasons in the log; high 0, medium 0.
- **Follow-up review recommended:** false.
- **Verification (`RUST_LOG=warn`, logs under `/tmp/b822`):** `cargo fmt --all -- --check` exit 0; `cargo clippy -p xtask --all-targets -- -D warnings` exit 0; `cargo test -p xtask shell_check` exit 0 (two tests ran); `cargo xtask verify` exit 0 with "Pilot backup refusal self-test ... PASS" and "PC: backup self-test rejects a loosened unproven-deletion refusal ... PASS" (about 35 s); manual mutation of `scripts/pilot-backup.sh` line 297 (`> 0` to `> 2`): `cargo xtask verify` exit 1 with `Pilot backup refusal self-test ... FAIL: scripts/pilot-backup.sh --self-test failed: self-test: recovery gate step 81`, reverted by `git checkout`.
- **Residual risks:** the check needs `node` and `flock` on the host (present on CI's ubuntu-latest); the self-test judges against a scripted fake `docker`, the real CLI side is `crates/cli/tests/recovery_unproven.rs` and `scripts/verify-pilot-backup.sh`; the `run(...)` registration line itself has no test (a deleted line would pass), covered only by review.

## Verification

**Commands (A8; `RUST_LOG=warn`; logs under `/tmp/b822`):**
- `cargo fmt --all -- --check`, `cargo clippy -p xtask --all-targets -- -D warnings`, `cargo test -p xtask` -- exit 0
- `cargo xtask verify` -- exit 0, 출력에 백업 자체 시험 줄이 `PASS`로 있다
- `scripts/pilot-backup.sh`의 거부 기준(`unproven > 0`)을 `> 2`로 바꾸면 `cargo xtask verify`가 자체 시험의 81단계 오류를 보이며 실패한다 (적용 뒤 되돌림)
- `uv run _bmad/method/scripts/tickets.py --project-root . status epic-audit-and-deletion` -- `problems` 없음

## Follow-up Review (2026-12-18)

A read-only review of commit 9ae65e4 returned four findings; each was checked against the code.

- **F1 (medium) caller `FAKE_*` env changes the self-test: confirmed, fixed.** The fake `docker` reads `FAKE_*` variables with defaults, and the first scenario set none, so an inherited `FAKE_APPLY_RC=12` changed it. `gate_selftest` in `scripts/pilot-backup.sh` now unsets every `FAKE_*` variable first (fixing direct `--self-test` runs too, not only xtask). `FAKE_APPLY_RC=12 cargo xtask verify` and `FAKE_APPLY_RC=12 FAKE_PREFLIGHT_OUT=x scripts/pilot-backup.sh --self-test` pass.
- **F2 (medium) positive control writes through a symlinked script: confirmed, fixed.** `cp -r` keeps a symlink, and `fs::write` follows it. The control now removes the copied entry and writes the mutant to a newly created regular file. New unit test `the_mutant_is_never_written_through_a_symlinked_script` (root with a symlinked script; the target is unchanged, the mutant is a regular file with the loosened rule).
- **F3 (low) missing `flock` leaves a temp dir: confirmed, fixed.** `node` and `flock` are now checked at the top of `self_test`, before `mktemp`, and still fail loudly (`die`).
- **F4 (low) doc claim broader than the test: confirmed, fixed.** Added the boundary scenario `unproven=1` must be refused (self-test step 91) and a second positive control (rule `> 1` must fail at step 91; `> 2` at step 81). The doc now states exactly what is covered and that rules tolerating three or more are not.

**Verification:** `cargo fmt --all -- --check`, `cargo clippy -p xtask --all-targets -- -D warnings`, `cargo test -p xtask` exit 0; `scripts/pilot-backup.sh --self-test` exit 0; `FAKE_APPLY_RC=12 cargo xtask verify` exit 0; manual mutation of the real script rule to `> 1` made `cargo xtask verify` exit 1 (self-test step 91), to `> 2` exit 1 (step 81), both reverted; final `cargo xtask verify` exit 0 (see the commit).
