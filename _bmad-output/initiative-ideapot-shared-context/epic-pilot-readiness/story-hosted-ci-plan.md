---
title: 'hosted CI 실행 증거: 실행 전 점검표와 결과 기록 양식'
type: 'chore'
ticket: '8'
created: '2026-12-16'
status: done
baseline_revision: 'adc373608088b8697b52aea9192051d8e292971b'
route: 'oneshot'
route_source: 'auto'
risk: 'medium'
review: 'none'
review_source: 'auto'
lenses_ran: []
review_loop_iteration: 0
followup_review_recommended: false
context:
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/epic-pilot-readiness/story-hosted-ci.md'
  - '{project-root}/.github/workflows/ci.yml'
  - '{project-root}/.github/workflows/determinism.yml'
warnings: []
deferred: []
---

## Implementation Notes

oneshot 경로: 에이전트 몫은 문서 한 개(점검표·결과 양식)와 workflow·스크립트 대조뿐이며 코드 동작은 바꾸지 않는다. 실행(Actions 활성화, push, 결과 읽기)은 관리자 몫이므로 이 티켓은 hosted 실행 증거가 들어올 때까지 열려 있다.

**결정(사용자, 2026-12-16).** 13.8: hosted CI는 GitHub 비공개 저장소의 Actions다(D81). 관리자가 실행 결과를 알려 주고, 에이전트는 실행 전 점검표와 결과 기록 양식을 준비한다. 이 결정은 티켓 Notes의 Gitea(`myoungki/IdeaPot`) 가정을 대체한다. 이전 Gitea 실행(#3–#6)은 이 SHA·저장소의 증거가 아니며 epic 2 conformance 통과 기록(CI #5, `3dbcfc47…`)으로만 남는다. GitHub remote `git@github.com:lunarpulse/IdeaPot.git`의 `main`은 2026-12-16에 이미 push를 받았다. 관리자는 그 실행을 먼저 확인할 수 있고, 대상 SHA가 기록한 SHA와 같을 때만 증거로 쓴다.

**만든 것.** `docs/hosted-ci-evidence.md` — 권한·runner 자원 점검표(ubuntu-latest, macos-latest golden replay, Linux x86_64 Docker·Compose·Buildx·OpenSSL, 여유 공간·동시 실행 수, e2e 백엔드당 180분 한도), 대상 SHA 칸, workflow·job·백엔드별 실행 ID·URL·상태 표, e2e artifact(`summary.tsv`, `experience-report.md`) 읽는 법, flake 분류와 재실행(`--project=existing --no-deps`, `sharing-defaults` 단독), 두 기록 위치(deferred-work `hosted-CI evidence pending`, epic 2 회고 F7), 통과 증거가 아닌 것.

**workflow·스크립트 대조(읽기 전용, 수정 없음).**

| AC | 확인한 사실 | 판정 |
|---|---|---|
| AC1 | 모든 Rust job `1.99.0`; wasm32 target·Clippy는 `Build web`, `Clippy`, `Positive controls`, rustfmt는 `Format check`; jq는 Guard A가 쓰며 ubuntu-latest 기본 제공[추정, 실행 전 점검표에 확인 칸]; golden replay 행렬 `[ubuntu-latest, macos-latest]`; e2e만 `timeout-minutes: 180`, 다른 job은 시간·자원 선언 없음; `concurrency` 선언 없음 | 일치 |
| AC2 | `compose-e2e.sh --ci-env`는 `.env`(링크 포함)가 없을 때만 `replace-with-*`와 빈 `CURSOR_KEY`를 `openssl rand -hex 32`로 채우고 기존 `.env`는 보존. 프로젝트 이름은 백엔드·시각·PID·난수 포함. 실패 시 `service-logs` 단계 로그 후 자기 프로젝트만 `down -v`. workflow에 `secrets.` 참조 없음. PG 18.6·RustFS 1.0.4는 compose와 conformance service에 같은 digest/tag | 일치 |
| AC3 | 두 workflow 모두 `push`/`pull_request`가 `main`; `workflow_dispatch` 없음 | 일치 |
| AC4 | job 이름·단계 목록이 AC와 일치(`Required: golden replay`는 `needs: golden-replay`); cargo-deny 0.19.9, cargo-about 0.9.0 고정; artifact 업로드는 `if: always()`이고 통과는 job 상태로 판정 | 일치 |
| 호스트 | `resolve_bind_root`의 컨테이너 마운트 매핑은 `GITEA_ACTIONS=true`일 때만 작동한다. GitHub 호스티드 runner는 VM에서 직접 실행하므로 `pwd -P`를 그대로 쓴다 | 수정 불필요 |

결과: workflow·스크립트의 실제 불일치는 없어 `.github/workflows/*.yml`과 `scripts/`는 바꾸지 않았다. 티켓 `story-hosted-ci.md`의 Notes·Open question은 Gitea 기준 서술이 남아 있다(이번 범위 밖, 결정은 위에 기록). 위험: GitHub 호스티드 Ubuntu runner의 디스크가 Rust 빌드와 e2e Docker 빌드에 충분한지는 실행하기 전에는 알 수 없다. 2026-12-01 Gitea 실행의 `ENOSPC`는 그 runner의 문제였고 GitHub runner에 대한 증거가 아니다.

## Review Triage Log

No review was run (`review: 'none'`): the agent's part was one document and a read-only comparison, so there are no findings to triage.

2026-12-25: the hosted runs passed on 2026-12-24 and the user signed the record. The ticket is done; the result below is the state of 2026-12-16.

## Verification

**Manual checks:**
- `docs/hosted-ci-evidence.md`의 job 이름이 `ci.yml`·`determinism.yml`의 `name:`과 같은지 대조했다(읽기 전용, 명령 실행 없음).
- 실행 증거는 아직 없다. 관리자가 대상 SHA에서 두 workflow를 실행하고 양식을 채운 뒤, `deferred-work.md`의 `hosted-CI evidence pending` 항목과 epic 2 회고 F7 후속 기록에 같은 SHA와 두 실행 ID가 있는지 대조한다.

## Auto Run Result

- **상태: `built`. hosted 실행 증거는 관리자의 실행 대기 중이다. 어떤 workflow도 통과했다고 기록하지 않았고 티켓은 `done`이 아니다.**
- 변경: 점검표·결과 기록 양식 `docs/hosted-ci-evidence.md`를 추가했다. 이 계획 파일을 추가했다. workflow·스크립트·코드는 변경하지 않았다.
- 리뷰: 없음(문서만 변경). 패치 0, 보류 0, 거절 0.
- 검증: 위 대조는 파일 읽기뿐이며 빌드·테스트·CI는 실행하지 않았다.
- 남은 위험: AC3–AC6은 관리자 실행이 필요하다. GitHub runner 자원(디스크·macOS 분 소모)과 hosted 전용 실패는 실행 뒤에야 드러난다. 두 기록 위치의 갱신은 통과 뒤에 한다.
