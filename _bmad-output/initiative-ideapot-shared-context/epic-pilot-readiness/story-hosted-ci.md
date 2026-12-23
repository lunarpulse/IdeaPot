---
id: 8
type: story
title: "hosted CI 실행 증거"
parent: epic-pilot-readiness
covers: [P8]
after: [1, 12.12, 13, 14, 22]
refined: true
hitl: true
risk: medium
---

# hosted CI 실행 증거

## Description

파일럿에 쓸 커밋에서 conformance, 라이선스·경험 게이트와 두 Compose e2e가 hosted CI를 통과했다는 기록을 남긴다. 에이전트는 workflow 입력, 실행 전 점검표와 결과 기록 양식을 준비한다. 저장소 관리자는 CI를 돌릴 remote를 확인하고 Actions와 runner를 활성화하며 필요한 접근용 secret만 등록한다. 관리자가 커밋을 올리고 실행 결과와 실패 로그를 읽어 전달하면 에이전트는 hosted 환경에서만 난 실패를 고치고 관리자는 수정본을 다시 실행한다.

Verify: 같은 커밋의 `CI`와 `Determinism Guards` 실행을 열어 필수 job과 두 e2e 결과를 확인한다. 두 실행의 식별자가 deferred-work의 `hosted-CI evidence pending` 항목과 epic 2 회고의 F7 후속 기록에 모두 있는지 대조한다.

## Acceptance Criteria

1. **관리자가 실행 전 필요한 자원을 확인한다**
   **Given** 에이전트가 대상 커밋과 두 workflow의 job 목록을 준비했다.
   **When** 관리자가 실행 전 점검표를 확인한다.
   **Then** `ubuntu-latest`의 Rust 1.99.0, wasm32 target, Clippy, rustfmt, jq와 고정 버전 도구·이미지를 받을 네트워크를 확인할 수 있다. golden replay에는 `macos-latest`도 필요하다.
   **And** Linux x86_64 e2e runner에는 Docker Compose와 Buildx, OpenSSL, Docker daemon이 읽을 수 있는 checkout이 있다. 점검표에는 workspace·임시 디렉터리·Docker 저장소의 실제 여유 공간과 동시 실행 수를 적는다. e2e 제한은 백엔드당 180분이다. README의 로컬 전체 실행 35–45분은 hosted 보장 시간이 아니다. 다른 job에는 별도 시간 제한이나 CPU·메모리·디스크 크기가 선언돼 있지 않다.

2. **CI만을 위한 입력으로 두 백엔드를 준비한다**
   **Given** PG는 PostgreSQL 18.6을 쓰고 Turso는 로컬 파일을 쓴다. 두 e2e에는 RustFS 1.0.4와 버킷 초기화, 모의 connector, 시드된 앱과 Playwright가 필요하다.
   **When** 각 백엔드의 Compose job이 `--ci-env`로 시작한다.
   **Then** `.env`가 없을 때만 예제의 교체 대상 값과 빈 `CURSOR_KEY`에 무작위 값을 채운다. PG·RustFS 및 tracer·demo 계정에는 테스트 값만 쓴다. 기존 `.env`는 불완전해도 덮어쓰거나 보충하지 않는다.
   **And** 두 job은 서로 다른 Compose 프로젝트를 쓴다. 실패해도 자기 프로젝트만 정리하고 처음 실패한 단계의 로그를 남긴다. 기본 workflow에는 별도로 등록할 제품 secret이나 외부 모델 키가 없다.

3. **같은 커밋에서 두 workflow가 실행된다**
   **Given** 관리자가 대상 저장소의 Actions 권한과 runner를 확인했다.
   **When** 관리자가 해당 remote의 `main`에 push하거나 그 `main`을 대상으로 PR을 연다.
   **Then** 관리자는 두 workflow의 실행 ID, URL, 실행 대상 SHA와 각 job의 상태를 읽을 수 있다. 수동 시작 버튼이나 다른 remote의 push에 의존하지 않는다.

4. **CI와 Determinism Guards의 기존 검사가 통과한다**
   **Given** 두 workflow가 같은 SHA를 검사한다.
   **When** 관리자가 job별 결과와 로그를 연다.
   **Then** CI의 server·daemon·web(wasm 빌드와 Clippy)·cli 빌드, workspace Clippy·테스트, format과 persistence conformance가 통과한다. conformance에는 runner에서 닿는 PG 18.6(`CREATEDB`)과 RustFS 1.0.4가 있다. memory·Turso·PG transcript가 같고, ignored PG 재구축·이전 DB 이행·command guard·sharing·context change 및 RustFS S3 검사가 실행됐다.
   **And** Determinism Guards의 계층 검사 A, wasm 의존성 검사 B, 라이선스 검사(헤더·cargo-deny 0.19.9·cargo-about 0.9.0의 NOTICE 비교), positive controls, conformance mutation이 통과한다. Ubuntu와 macOS에서 각각 golden replay가 통과하고 두 결과를 기다리는 `Required: golden replay`도 통과한다.
   **And** PG와 Turso의 Compose e2e가 각각 전체 suite와 경험 게이트를 통과한다. 백엔드별 결과, 경험 보고서와 단계별 종료 상태를 artifact에서 확인할 수 있다. 업로드 성공만으로는 통과가 아니다.

5. **e2e 실패와 미실행을 구분한다**
   **Given** 전체 실행에서 README의 `Known non-deterministic results` 표에 해당하는 실패가 났다.
   **When** 같은 SHA와 백엔드에서 실패한 스펙만 `--project=existing --no-deps`로 다시 실행한다.
   **Then** 최초 실행과 단독 실행의 시험명·증상·결과를 기록한다. `work-mode:94`의 공유 계정 순서 오염과 빈 알림을 구분한다. 15초 시간 초과는 측정 없이 호스트 부하로 단정하지 않는다. 단독 실행도 실패하면 실제 실패로 처리한다.
   **And** `sharing-defaults`가 `did not run`이면 선행 실패를 고치거나 분류한 뒤 같은 백엔드에서 `--project=sharing-defaults --no-deps`로 따로 실행하고 결과를 함께 적는다. 단독 통과는 실패한 전체 실행을 통과로 바꾸지 않는다.

6. **두 기록에서 통과한 실행을 다시 찾을 수 있다**
   **Given** 관리자가 job 로그를 제공했다. 대기·취소·생략·설치 실패는 통과 증거가 아니다.
   **When** 에이전트가 결과 양식에 실행 날짜, remote, SHA, workflow와 실행 ID·URL, job·백엔드별 결과, 실패 단계와 재실행 링크를 적는다.
   **Then** 실패가 남으면 마지막 실패와 필요한 조치만 기록한다. hosted 전용 실패를 고친 경우 관리자가 수정한 SHA의 결과를 확인한다.
   **And** 두 workflow가 통과하면 Verify의 두 위치에서 같은 SHA와 두 실행 ID를 확인할 수 있다. epic 2의 기존 conformance 통과 기록도 남는다.

## Boundaries

- 기존 workflow의 검사 범위와 백엔드·OS 행렬을 줄이지 않는다. 시험을 건너뛰거나 단언·시간 초과를 완화해서 통과시키지 않는다.
- 운영 자료·비밀번호·SSH 키를 CI 입력이나 실행 기록에 넣지 않는다. 로컬 결과나 과거 다른 SHA의 성공을 이번 hosted 결과로 대체하지 않는다.

## References

- parent — _bmad-output/initiative-ideapot-shared-context/epic-pilot-readiness/epic-pilot-readiness.md, P8·Done when 5·D81
- 결정 — _bmad-output/initiative-ideapot-shared-context/forge-ideapot-shared-context/decisions.md, D81의 2026-11-30 변경
- 실행 기록 — _bmad-output/initiative-ideapot-shared-context/deferred-work.md, hosted-CI evidence pending 및 2026-12-01 후속 기록
- 회고 — _bmad-output/initiative-ideapot-shared-context/epic-backend-parity/epic-backend-parity-retrospective.md, F7 및 2026-12-01 후속 기록
- 회고 — _bmad-output/initiative-ideapot-shared-context/epic-experience-conformance/epic-experience-conformance-retrospective.md, A28
- 실행 안내 — README.md, conformance·Known non-deterministic results·Local verification runner

## Notes

- Decision: 2026-11-30 D81은 비공개 GitHub 대신 Gitea `myoungki/IdeaPot`의 Actions를 정했다. 두 workflow의 검사 범위는 유지한다.
- `.git/config`에서 `main`은 GitHub `lunarpulse/IdeaPot`의 `origin/main`을 추적한다. 저장된 origin URL은 HTTPS이고 `old-origin`은 Gitea SSH다. 두 remote의 로컬 기록에 push가 있다. GitHub SSH push는 이 저장소 설정만으로 확인되지 않는다.
- 2026-12-01 Gitea CI #5의 conformance는 `3dbcfc47cc1ba0b27fca7337f4fa160711f86ad8`에서 26분 12초에 통과했다. 같은 실행의 PG e2e는 시드에서, Turso e2e는 Playwright 전 lockfile 읽기에서 실패했다. format과 Determinism Guards #6의 license·positive controls는 Rust 설치 중 디스크 부족으로 검사 자체가 시작되지 않았다. 다른 job도 기록이 없다는 이유로 미실행이라고 단정하지 않는다.
- Assumption: 새 승인 전에는 D81에 따라 `old-origin`의 Gitea 결과를 채택한다. `origin` 변경만으로 CI 결정이 바뀌지는 않는다.
- Decision (사용자, 2026-12-23): 위 기준의 "관리자"가 하는 push, 실행 결과와 로그 읽기, 재실행은 사용자가 권한을 주면 에이전트가 하고, 사용자는 기록에 날짜와 함께 서명한다. 권한 부여와 runner 활성화는 사용자가 한다.
- Open question: 관리자는 D81을 유지하는가, 아니면 GitHub Actions 결과를 공식 증거로 쓰도록 결정을 바꾸는가?
- Open question: 선택한 저장소에서 현재 어느 Ubuntu·macOS runner, 여유 공간, 실행 시간과 접근 권한을 쓸 수 있는가? 이후 이미 통과한 실행이 있다면 어느 SHA와 실행 ID인가?
- 위험: medium. 부분 통과를 전체 통과로 기록하면 파일럿 준비 여부를 잘못 판단한다.
