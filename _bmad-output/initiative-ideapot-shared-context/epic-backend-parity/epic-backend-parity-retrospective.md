---
epic: epic-backend-parity
date: '2026-10-26T13:50:05+00:00'
verdict: accepted-with-open-items
criteria: declared
headless: false
---

# 에픽 2 회고 — Turso와 PostgreSQL backend 동등성

## Epic summary

대상: `epic-backend-parity`, 검토 HEAD `436ac733f52f466e997698d201a6130d71a9832c`.
사용자 요청의 대화형 회고이며 e2e 지연·자율 실행 병목을 중점으로 전체 종료 조건을 검토한다.

### 티켓과 요구사항

| 티켓 | 작업 | 기록 상태 |
| --- | --- | --- |
| 2.1 | Turso 트레이서·엔진 probe | done |
| 2.2 | 내구 event identity·AD-7 인과 봉투 | done |
| 2.3 | SQLx 0.9·UUID 정규 text | done |
| 2.4 | TopicSnapshotGuard | built |
| 2.5 | Turso commit·ledger conformance | built |
| 2.6 | 기존 content 계약 검증 | built |
| 2.7 | PG 투영 통합·검증된 replay | built |
| 2.8 | 실제 Turso projection port | built |
| 2.9 | 세 backend CI·ignored pg_workbench | built |
| 2.10 | native Turso runtime·e2e | built |
| 2.11 | 승인된 sweep·테스트 완료 순서 정리 | built |

`tickets.py status <folder>`와 `find <folder> 2.1`부터 `2.11`까지 모두 성공했다.
별도 story file은 전부 `null`, plan 11개는 모두 존재하며 `covers`는 전부 `[]`다.
플랫폼 에픽에 CAP ID를 임의 배정하지 않는다. `pending_tickets=[]`지만 `built`
8개는 사용자 수락 전이다. 출처: `tickets.toml:3-127`, 각 plan frontmatter,
이 회고의 status/find CLI 결과.

### Git 범위와 한계

기록된 baseline은 5개뿐이다. 아래 범위마다 제공된 `git_evidence.py`를 실행했으며
모두 성공했다. 축약 baseline `26becea`는 Git에서 정규 전체 SHA로 해석했다.
표의 양 끝은 아래 인용한 전체 SHA의 유일한 축약 표기다.

| Plan | 실제 측정 범위 | 범위 내 commit 수 | 주의 |
| --- | --- | --- | --- |
| 2.1 | 1199cd17 → 24a3fa50 | 8 | 관측성 에픽 commit 5개가 섞임 |
| 2.2 | 24a3fa50 → 26beceae | 4 | 보안 에픽 commit 2개가 섞임 |
| 2.3 | 26beceae → 7398fe4e | 14 | 2.4–2.9의 누락된 baseline을 분리하지 못함 |
| 2.10 | 7398fe4e → b732c5a5 | 1 | runtime 통합 |
| 2.11 | b732c5a5 → 436ac733 | 1 | 끝점은 검토 HEAD에서 추론 |

정규 baseline/끝점:

- `1199cd17f9a2a68319e9c6358c2759f61ecb6fd2`
- `24a3fa50813d86cbf98d1ae674a5c4d217568ad1`
- `26beceae241f9103d03d742434205fcbf8d78e08`
- `7398fe4ea6ad87f74cc51593dc9f762e3751bb5b`
- `b732c5a585969e6bdd9f90c8695b74b22979b6e7`
- `436ac733f52f466e997698d201a6130d71a9832c`

2.4–2.9는 `baseline_revision`이 없으므로 독립 plan 범위를 발명하지 않았다.
범위의 commit subject와 실제 파일 변경을 대조해 다른 에픽의
`d3423bb`, `be99a13`, `bf8b01b`, `e2bdae3`, `cc79f88`, `c6fe6d0`,
`0b0a8d9`는 에픽 2 변경량에서 제외했다. 나머지 고유 commit 21개의
numstat를 합산한 결과 205개 경로, 추가 13,286행·삭제 3,745행이다.
이는 순변경이 아니라 비-merge 누적 churn이며 원문 구현 규모나 결함 수가 아니다.
관측 범위에 merge와 binary revision은 없었다.
출처: 각 plan baseline, `git_evidence.py` 5회 출력 및 선택 commit의
`git show --numstat --no-renames` 결과.

### 증거 인벤토리

- 선언 종료 기준: `epic-backend-parity.md:21-30`. Initiative 요구사항:
  `../initiative-ideapot-shared-context.md:21-39`. AD-1/2/4/5/7/8/12와
  PRD NFR-1/4/5를 플랫폼 경계로 사용한다.
- plan의 Verification/Review Triage/Implementation Notes를 읽었다.
  예상 명령 목록과 실행 결과 기록을 구분한다. 일부 review 메타데이터나
  표준 섹션은 비어 있어 실제 리뷰 증거가 다른 섹션에 있는 경우를 표시한다.
- 세션 기록은 `~/.omp-sessions/2026-10-23T14-11-34-276Z_01a1691a-4f04-70c1-83da-15d1c956258d/`
  아래 agent JSONL/Markdown과 보존된 실행 로그다. 삭제된 `/tmp` 원본·스크린샷과
  raw review 경로는 현재 파일이 아닌 과거 provenance이며 재관찰로 취급하지 않는다.
- 직전 에픽은 트리 순서상 9이며 해당 회고는 없다. 에픽 1 회고는 비인접
  이월 액션 3–4를 확인하는 별도 출처다.
- `git remote -v`가 비어 있고 hosted Actions 증거는 없다. 이는 CI 통과가
  아니라 명시적인 증거 공백이다.

## Findings

코드 약칭 `pg/`, `turso/`, `ledger_codec.rs`는 `crates/adapters/src/` 기준,
adapter test 약칭은 `crates/adapters/tests/` 기준이다. `topic_membership.rs`와
`context_assembler.rs`는 `crates/application/src/services/`에 있다.
세션 파일은 인벤토리에 적은 `.omp-sessions` 디렉터리 아래이며,
“부모 세션 JSONL”은 그 디렉터리와 같은 이름의 인접 `.jsonl` 파일이다.

### 분석 범위와 렌즈 출처

독립 코드 렌즈의 보고 9건을 출처를 보존해 코드 finding 6개로 통합했다.
원본 소스·기존 테스트·실제 타입 probe를 대조한 뒤 반영했다.

| 렌즈 | 보고 수 | 통합 항목 |
| --- | --- | --- |
| adversarial | 3 | F1, F2, F3 |
| edge-case-hunter | 2 | F1, F2 |
| verification-gap | 4 | F1, F4, F5, F6 |

별도 scout들은 plan/context/process 인벤토리를 수집했다. 구조 집계 scout는
provider `turn_rate_limit_exceeded`로 실패했다. 네 구조 관점은 부모가 아래
명시한 범위에서 직접 수행했으며 실패한 agent를 완료한 독립 검토로 세지 않는다.
팀 토론은 미요청으로 생략했다.

### 집계 관점

- **Architecture delta:** 실제 과거 snapshot과 현재 checkout에서
  `cargo metadata --locked --offline --no-deps`가 성공했다. workspace 내부
  의존 edge의 추가·제거는 없었다. coarse 비교에는 에픽 9·10도 포함되므로
  세부 책임 이동은 선택 patch에서 대조했다. Turso 모듈 추가, PG cursor의
  공유 모듈 이동, shared codec/auth가 핵심이다. 함수-level 전체 그래프나
  모든 layering 위반을 검증했다는 뜻은 아니다.
  출처: 두 metadata 출력, `adapters/src/lib.rs:1-41`, `f003219`, `b732c5a`.
- **Duplication map:** codec/cursor/auth는 공유한다. 두 backend의 projection
  fold·attribution·rebuild-chain 검증은 별도 구현이다. 공통 `workbench_topic_of`와
  최초 attribution 유지가 양쪽에 보존된다. engine SQL 차이를 즉시 결함으로
  보거나 새 추상화를 요구하지 않는다. 새 이벤트 변경 시 두 fold를 함께
  검증해야 하는 유지보수 경계로 수용한다.
  출처: `pg/topic_store.rs:665-739,1179-1207`,
  `turso/topic_store.rs:211-291,433-475,535-600`, `ledger_codec.rs:239-411`.
- **Size / god-class 후보:** 실제 줄 수는 PG topic store 1,282→1,282,
  PG ledger 1,188→886, PG migrate 29→378, 새 Turso topic store 1,188,
  shared codec 456행이다. churn을 절대 크기나 결함으로 오인하지 않았다.
  두 store는 fold/catch-up/read ports를 함께 가지지만, 확인된 caller 결함 없이
  전체 분리를 권하지 않는다. 범위는 churn 상위 12개 production 파일의
  줄 수와 두 store·codec의 선언/선택 본문이며 전 저장소 중복 검사는 아니다.
- **Pattern divergence:** conformance의 `new`/위치 token과 runtime의
  `new_dev`/저장된 ChaCha receipt는 기록된 경계이므로 통합하지 않는다.
  storage feature 없는 빌드의 auth helper 경고 4개는 남지만 strict Clippy가
  실패했다는 뜻은 아니다. 출처: epic Notes `:49-53`, 2.10 plan `:154-237`,
  보존 로그 `2187.bash.log:31-61`.
- **Spec reconciliation:** F7의 실제 CI 기준은 미충족이다. 동시성 증거는
  정규화된 결과·순서 불변식이지 같은 task가 승자가 된다는 증명이 아니다.
  2.6은 기존 get/원자 write 계약이며 없는 delete API 신설 지시가 아니다.
  첨부·삭제 완료·S-07 원인 UI·외부 서명 checkpoint는 기존 경계를 유지한다.
  출처: 공통 suite `persistence.rs:703-752,930-981,1095-1187`,
  2.6 plan `:20-38,49-58`, architecture `:288-290`.

### F1 — 기존 AI 근거 참조가 원본과 다른 UUID로 이관됨

- **확인:** `pg/migrate.rs:86-106,262-297`는 `used_event_ids`를 참조가 담긴
  stream 기준으로 변환한다. 원본 header는 원본 stream, 중복 ID는 position까지
  쓴다. 실제 assembler는 다른 stream 이벤트를 참조한다
  (`context_assembler.rs:185-197,381-385`).
- 기존 test는 topic event 5를 만들고도 참조에는 session namespace를 기대한다
  (`tests/pg_ledger.rs:943-953,995-1004,1047-1057`). 따라서 잘못된 mapping을
  assertion이 통과시킨다. 값 수준 UUID probe도 두 값이 다름을 확인했다.
- **영향:** payload/hash 재생성은 성공하면서 근거 lineage가 존재하지 않는
  이벤트를 가리킬 수 있다. 현재 사용자 DB에 발생했다고 주장하지 않는다.
- **처리:** fix now → A1. 같은 원본 mapping으로 header와 참조를 변환하고,
  모호한 참조를 임의 UUID로 숨기지 않는다. 렌즈: adversarial/edge/gap 각 1번.

### F2 — 기존 membership 영수증의 숫자 event_id가 남아 재시도 실패

- **확인:** `MembershipResult.event_id`는 현재 UUID다
  (`topic_membership.rs:36-40`, `kernel/src/hashchain.rs:18`).
  handler는 저장된 결과를 곧바로 deserialize한다(`topic_membership.rs:78-90,146-168`).
  migration은 events를 바꾸지만 해당 `command_idempotency.result_bytes`를
  이관하지 않는다(`pg/migrate.rs:135-378`).
- 실제 현재 `MembershipResult`에 숫자 `event_id:5`의 기존 결과 바이트를 넣은
  probe는 UUID 문자열이 필요하다는 오류를 반환했고 UUID 결과는 읽었다.
  handler의 해당 오류 변환은 `MembershipError::Unavailable`이다.
- **영향:** 이미 성공한 같은 key/digest 명령이나 결정적인 seed 재실행에서
  원래 결과를 복원하지 못한다.
- **처리:** fix now → A2. 이벤트와 영수증 mapping을 원자적으로 맞추고 실제
  upgrade 후 replay를 검증한다. 렌즈: adversarial 2번, edge 2번.

### F3 — 초기 Turso 숫자 ID 파일의 upgrade 경로가 없음

- **확인:** `f003219`의 Turso writer/reader는 숫자 event ID를 썼고,
  `e4bd4cc` 이후 reader는 UUID 문자열을 요구한다(`turso/ledger.rs:37-58`).
  현재 `turso::migrate`는 DDL/attribution backfill뿐이며 identity/payload
  변환은 없다(`turso/mod.rs:27-54`).
- **영향 범위:** 초기 adapter가 만든 파일은 새 reader로 읽을 수 없다.
  fresh-DB suite는 이 경로를 증명하지 않는다. 해당 spike 파일을 지원할지,
  폐기 가능한 개발 자료로 볼지에 관한 최종 결정은 확인되지 않았다.
- **처리:** defer, 정책 결정 → A3. 자동 삭제/reset하지 않는다. 지원 시 실제
  이전 파일 이관, 미지원 시 명확한 버전 거부와 사용자 승인된 이전 절차가 필요하다.
  렌즈: adversarial 3번.

### F4 — Turso runtime의 변조 replay·실패 원자성 테스트 공백

- **확인:** 현재 hash/link 검사는 있다(`turso/topic_store.rs:558-600`).
  runtime tracer는 duplicate replay, generic projection tests는 다른 게시
  경로를 검증한다. 변조·실패 시점 rollback 회귀는 읽은 범위에서 PG뿐이다
  (`turso_tracer.rs:831-913`, `turso_persistence_conformance.rs:605-782`,
  `pg_workbench.rs:832-927`).
- **영향:** runtime catch-up 검사가 제거되는 회귀를 놓칠 수 있다.
  현재 bypass가 관찰됐다는 주장이 아닌 verification gap이다.
- **처리:** fix now → A4. checkpoint를 늦추고 hash/link를 손상시킨 뒤 access
  read 거부와 실패 시점 version/row 보존을 검증한다. 렌즈: gap 2번.

### F5 — 실제 Turso session store의 만료 경계 검증 공백

- **확인:** SQL의 `expires_at > ?` 검사는 현재 올바르다
  (`turso/accounts.rs:190-219`). SSE 테스트는 `FlippingGate`여서 SQL을
  실행하지 않는다(`server/src/sse/tests.rs:553-561,636-650`).
  실제 store 만료 단정은 PG 구성이다(`pg_tracer.rs:177-179`).
- **영향:** 만료 predicate가 빠지는 회귀를 구별할 검증이 부족하다.
  현재 만료 토큰으로 로그인된다는 취약점 주장이 아니다.
- **처리:** fix now → A5. 실제 TursoSessions로 E−1 유효, E/E+1 무효를
  확인한다. 렌즈: gap 3번.

### F6 — 기존 데이터 migration 회귀가 CI 실행 대상에서 빠짐

- **확인:** legacy re-encoding과 0015 checkpoint carryover는 ignored다
  (`pg_ledger.rs:903-904`, `pg_access_upgrade.rs:469-471`).
  현재 CI는 기본 workspace, conformance, ignored pg_workbench만 실행한다
  (`.github/workflows/ci.yml:81-82,111-114`).
- **영향:** 빈 DB conformance는 성공해도 기존 DB upgrade가 깨질 수 있다.
  로컬 ignored suite 통과와 지속적 CI 보호는 다르다.
- **처리:** fix now → A6. 기존 PG service에서 해당 migration suite도
  실행한다. 렌즈: gap 4번.

### F7 — 선언된 실제 CI 실행 증거가 없음

- **확인:** epic `:23-26`의 두 번째 기준과 ticket `:99-101`은 실제 CI
  실행/로그를 요구한다. 현재 YAML은 있지만 remote와 hosted run 증거는 없다.
- **처리:** fix now → A6의 실행/수락 단계. 실제 실행하거나 사용자가 기준
  변경을 명시해야 하며 로컬 통과를 자동 면제로 쓰지 않는다.

### F8 — 여섯 plan의 baseline 누락으로 story별 범위 추적 불가

- **확인:** 2.4–2.9 frontmatter에는 baseline이 없고 전체 검색 결과도 5개다.
  위 인벤토리처럼 2.3 범위에 이후 여섯 story가 묶인다.
- **영향:** 독립 story별 리뷰 범위와 변경량을 자동 복원할 수 없다.
- **처리:** 역사 결손은 accept as-is, 예방 → A7. 과거 기준을 추측해 채우지 않는다.

### F9 — 구현 완료와 commit 완결성이 한 차례 분리됨

- **확인:** `c323919`에서 빠진 xtask 비교를 `5355541`로 복구했다.
  2.6 검증 당시 미커밋 변경 의존이었다는 기록도 있다
  (2.6 plan `:47-58`, 2.5 plan `:82-91`).
- **처리:** instance는 accept as-is(해결됨), 예방 → A7.
  검토한 파일 집합의 commit 포함 여부도 완료 조건으로 삼는다.

### F10 — 식별자 오류와 pipeline 성공 오판이 진단을 흐림

- **확인:** `BuildTwoSeven.jsonl` 결과 `1ef18cc3`는 존재하지 않는
  `ideopot-adapters` 오류 뒤 `fmt=0`, `3aab75ef`는 포맷 diff 뒤 `adp-fmt=0`이다.
  `BuildTwoTen.jsonl` 결과 `3c23b111`의 rustc는 `ideopot_application`을
  `ideapot_application`으로 고치라고 제안한다.
- **영향:** 뒤쪽 head/grep/echo의 성공을 원 명령 성공으로 읽거나 식별자
  오류를 compiler/cache 결함으로 해석하면 잘못된 진단·검증으로 이어진다.
- **처리:** 현재 typo와 진단은 정정됐다(2.3 plan `:96-101`).
  instance는 accept as-is, 예방 → A8. 모든 E0433/지연을 오타 탓으로 일반화하지 않는다.

### F11 — e2e 자체와 준비·검증 비용을 분리해 보고해야 함

- **확인:** native browser는 55.5초, Turso Compose browser는 51.9초였지만
  후자 전체 명령은 build/기동을 포함해 526.76초였다
  (부모 세션 JSONL `:2790,2828`). 별도 전체 회귀 gate는 934.81초였다(`:2740`).
  긴 전체 작업을 곧 browser hang으로 볼 수 없다.
- `ResumeTwoTen.jsonl:285-286`의 debug log는 5,646,691,053바이트다.
  fresh target 생성도 기록됐지만 그 지연 기여는 정량 분해하지 못했다.
  navigation 순서는 별도 held-read 실험으로 입증됐다(2.11 plan `:68-102`).
  이들을 하나의 원인으로 뭉치지 않는다.
- **처리:** 수정된 설정/완료 대기는 accept as-is, 단계별 실제 상태·원 exit
  code·경과·artifact 소유권 기록을 예방 액션 A8로 제안한다.

## Behavior verification

### 같은 production source의 선행 실제 실행

이 대화의 선행 실행 원본을 재열람했다. `b732c5a..436ac733`의 production source,
Cargo 설정·lock·migration·runtime compose 차이는 비어 있어 같은 runtime 근거를
재사용했다. 이번 회고에서 전체 앱을 새로 빌드·기동했다고 주장하지 않는다.

| 실행 | 관찰 결과 | 보존된 원본 출처 |
| --- | --- | --- |
| Native Turso 전체 browser suite | 20/20, 55.5초 | 부모 JSONL:2790, result `01df5dad`, bg_106 |
| Turso Compose 전체 browser suite | 20/20, 51.9초 | `2180.bash-original.log:2621`, 부모 JSONL:2828 |
| PG Compose 전체 browser suite | 20/20, 1.1분 | `2182.bash-original.log:283` |
| 직접 Chromium 로그인·비공개 topic/workbench 탐색 | 제목·목적·탐색 controls 렌더 확인 | `2172.eval.log:1-6` |
| 최종 전체 회귀 gate | 모든 단계 성공 | 부모 JSONL:2740, bg_104 |
| sweep 후 tracer·targeted Clippy·format·guards | tracer 11개 성공, child fixture는 부모가 실행 | `2187.bash.log:5-30,242` |

단순 테스트 개수 외에 실제 서버·브라우저 흐름과 화면 관찰을 포함한다.
그러나 full browser 실행은 fresh fixture DB였으며 legacy upgrade의 F1/F2를
반증하지 않는다. 삭제된 `/tmp` screenshot/DB/trace를 현재 남아 있는 것처럼
인용하지 않는다. 화면 원본 파일은 정리됐고 위 terminal 기록과 이 대화의
실제 관찰만 보존돼 있다.

### 이번 회고에서 실행한 좁은 값/타입 probe

실제 현재 `ideapot_application::MembershipResult`를 dependency로 하는 임시
Rust binary를 실행했다(exit 0). 소스에서 확인한 UUIDv5 namespace/입력에 대해:

- 원본 topic event 5: `6357142f-de93-5b0c-a5c4-c83e0e89429b`
- session 기준으로 바꾼 참조 5: `0a78562f-d1b7-55c9-ad00-2d50fa9ddaa2`
- 두 값은 다르다. 숫자 `event_id:5`의 기존 결과는 실제 현재 타입에서
  UUID 문자열 오류로 거부되고 UUID 결과는 정상 역직렬화됐다.

출처: `2224.bash-original.log:58-63`, bg_112.
이 probe는 PostgreSQL 전체 backfill 실행이나 실제 사용자 DB의 손상 관찰이 아니다.
F1은 실제 migration·producer·잘못된 test oracle의 소스 대조, F2는 실제
handler/저장 경로와 현재 타입 실행을 결합한 증거다. 고칠 때는 두 경우 모두
실제 이전 DB에서 실패-before/성공-after 회귀가 필요하다.

## Previous-retro follow-through

티켓 트리에서 직전 에픽은 9다. `epic-platform-hardening`에는 회고 문서가
없어 그 에픽의 액션 완료 여부는 추적할 수 없었다. 이를 “미해결 액션 없음”으로
해석하지 않는다.

비인접 에픽 1의 회고 중 에픽 2에 명시 배정한 항목만 별도로 확인했다.
원래 회고는 담당자 미정 항목을 남겼으며, 여기의 담당은 에픽 2 티켓 소유 범위다.

| 원래 액션 | 후속 증거 | 판단 |
| --- | --- | --- |
| 3: 검증된 recorded row 기반 rebuild와 metadata/payload 불일치 테스트 | `9b9d25b`; `pg/topic_store.rs:919-984`, `pg/ledger.rs:730-804`, `pg_workbench.rs:832-927` | 구현·PG 검증은 반영됨; Turso runtime 회귀 공백은 F4 |
| 4: CI에서 pg_workbench rebuild 실행 | `7398fe4`; `.github/workflows/ci.yml:111-114`, 로컬 ignored suite 실행 기록 | 구성·로컬 실행은 반영됨; 실제 hosted CI 증거는 없음(F7) |
| 11: partial-perspective scroll assertion 안정화 | `436ac733`; `e2e/partial-perspective.spec.ts:155-187`, 2.11 plan:68-102 | 완료 순서 수정과 통제 실험 반영; 자연 flake의 재발 관찰로 과장하지 않음 |

원래 문구 출처: `../epic-team-demo/epic-team-demo-retrospective.md:112-120`,
에픽 2 편성 결정: `epic-backend-parity.md:43-44`. 나머지 다른 에픽 소관 액션을
이 회고에서 모두 확인하거나 완료했다고 주장하지 않는다.

## Action items

**총 8개. 제안으로 작성되었으며 본문 표는 회고 시점 기준이다.** 적용 결과는
아래 “Remediation follow-up (2026-10-27)” 절을 참조한다. 담당자는 개인 배정이 아닌 책임 역할이며
실제 작업 시작 시 확정한다. 코드·spec·workflow·ticket 변경은 별도 사용자 지시가
필요하다. 이번 회고는 아래 작업을 자동 실행하지 않는다.

| ID | 변경/완료 증거 | 담당 역할 | 근거 |
| --- | --- | --- | --- |
| A1 | 원본 event mapping으로 legacy 근거 참조를 이관. cross-stream·중복 ID·모호성 회귀를 수정하고, 판별 불가 참조는 임의 UUID 대신 명확히 거부. 이미 이관된 DB의 복구는 원본/backup 존재부터 확인 | Persistence maintainer | F1 |
| A2 | 기존 TopicMember 결과 영수증의 event ID를 실제 이관 이벤트와 일치시키는 원자적 upgrade. 같은 명령 replay·seed 재실행을 실제 이전 DB로 검증하고 upgrade 후 저장 결과의 안정성을 명시 | Persistence/Application maintainer | F2 |
| A3 | pre-2.2 Turso spike 파일 지원 정책 결정. 지원 시 실제 파일 이관, 미지원 시 명확한 버전 진단·사용자 승인된 이전 절차. 자동 reset 금지 | Architect + Turso maintainer | F3 |
| A4 | 실제 Turso access read의 손상 hash/link catch-up 거부와 실패 시 checkpoint/row 보존 회귀 | Turso maintainer | F4 |
| A5 | 실제 TursoSessions의 E−1/E/E+1 만료 경계 회귀 | Auth/storage maintainer | F5 |
| A6 | PG CI에 ignored pg_ledger·pg_access_upgrade migration 회귀를 포함하고, 원격/CI 설정 후 고정 DB conformance·pg_workbench 실행 로그를 확보 | CI maintainer + 저장소 운영자 | F6, F7 |
| A7 | 이후 build 시작 전 정규 baseline 기록과 검토 파일 집합의 commit 완결성 gate를 의무화. 과거 누락 baseline은 추측 복원하지 않음 | Build orchestrator owner | F8, F9 |
| A8 | Cargo metadata의 실제 식별자를 사용하고 원 command exit를 보존. 전체 로그와 단계별 실제 경과/상태를 분리하며, ambient debug·asset 경로·소유 임시 target을 실행 전에 점검 | Build orchestrator owner | F10, F11 |

A1/A2는 같은 identity 전환 경계의 교정 스토리로 함께 계획할 수 있다.
이미 UUID로 이관된 DB에는 단순히 one-shot 함수를 고쳐 재실행하는 것만으로
복구된다고 약속하지 않는다. 데이터 수명/backup과 별도 보정 이관 계약을 먼저
확정한다. 큰 store 파일의 전면 분리나 새 공통 DB 추상화는 제안 목록에 넣지 않았다.

## Remediation follow-up (2026-10-27)

A1–A8 remediation 커밋: `698f6f55f317498cb0b1d86c653c5fd70367d6fa`
(브랜치 `feat/epic2-backend-parity`, baseline
`3aa9e26b4b914c8f293905c351a69f466c08761b` = 이 회고를 기록한 commit).
Plan: `story-retro-a1-a8-remediation-plan.md`(status `built`). 사용자 결정:
Q1 — pre-2.2 PG 데이터 없음(합성 legacy DB 사용), Q2 — Turso spike 파일 in-place
이관 지원, Q3 — 미해결.

| ID | 적용 상태 | 증거/비고 |
| --- | --- | --- |
| A1 | 적용 | 공유 `crates/adapters/src/legacy_identity.rs` 계획기가 각 legacy 참조를 원본 row(같은 legacy id, 앞선 sequence 또는 같은 command batch, 참조 row 제외, 후보 정확히 1개)로 대응. 모호/해결 불가 참조는 전체 rollback으로 거부 |
| A2 | 적용 | 숫자 `TopicMember` 영수증을 같은 transaction에서 commit된 이벤트의 내구 ID로 재작성(계획된 legacy id 또는 `legacy_event_uuid*`로 검증). 현재 `MembershipResult` 직렬화와 byte 단위로 동일. 매 migrate 실행, 재실행은 no-op |
| A3 | 적용(Q2) | `turso::migrate`가 f003219 형식 파일을 단일 `BEGIN IMMEDIATE` transaction에서 이관(identity·payload·stream별 hash chain·영수증). 실패 시 event/영수증 row 불변. 한계: 승인된 PG 2.2 backfill처럼 legacy metadata를 신뢰하며 legacy payload와 대조하지 않음(리뷰 B8, low, 미수정). 저장된 cursor token은 재인코딩하지 않음 |
| A4 | 적용 | Turso runtime catch-up이 checkpoint가 뒤처지고 projection이 비어 있지 않을 때 payload/metadata/hash/link 변조를 거부하며 row와 (generation, checkpoint)를 보존. 복구는 baseline과 동일 |
| A5 | 적용 | 실제 `TursoSessions`가 E−1에서 유효, E와 E+1에서 무효 |
| A6 | 부분 적용 | CI conformance job이 ignored `pg_ledger`·`pg_access_upgrade`도 실행. 로컬 PostgreSQL 18.6에서 pg_ledger 22, pg_access_upgrade 3, pg_workbench 2 통과, `cargo xtask conformance`는 동일 transcript로 통과. **hosted CI 증거 없음(remote 없음) — F7 미해결** |
| A7 | 적용(로컬) | `_bmad/custom/bmad-build.toml`과 `_bmad/custom/bmad-build-auto.toml` 모두: 전체 SHA baseline, commit 완결성 gate |
| A8 | 적용(로컬) | `_bmad/custom/bmad-build.toml`과 `_bmad/custom/bmad-build-auto.toml` 모두: cargo metadata 식별자, 원 exit status, 단계별 log, ambient env preflight |

- A7/A8 override는 `.gitignore:32` 정책으로 `_bmad/`가 추적되지 않아 commit되지 않은
  로컬 설정이다.
- 검증: fmt/clippy/`cargo test --workspace` exit 0. baseline에서 새 A1/A2 PG 테스트
  5개와 A3 Turso 테스트가 행동 실패로 fail-before 확인. 실제 CLI smoke: PG는
  migrate 전 F2 재현, seed 재실행 exit 0에 events 불변·seed JSON 동일; Turso는
  f003219 파일 이관 후 두 이관 stream에서 hash 검증된 admit 성공.
- 리뷰: Opus 렌즈 4개 + Sonnet docs/CI 렌즈 1개. 11건 패치, 1건 보류(기존 README
  PGDATABASE 문장), 나머지는 근거와 함께 기각(plan의 Review Triage Log).

## Acceptance verdict

**기계 판정: `rejected` — 기준 2의 hosted CI 증거 부재. 기준은 declared다.**

**사람 판정 (2026-10-28): `accepted-with-open-items`.** 사용자가 hosted CI
실행 증거(기준 2, F7)를 git remote가 생길 때까지 미루고 에픽 수락을 결정했다.
열린 항목은 이 증거 하나이며 `../deferred-work.md`에서 추적한다. 2.4–2.11은
사용자 결정으로 `done`이 됐다.

| 선언된 Done when | 증거 판단 |
| --- | --- |
| 1. Turso 네 persistence port conformance | 현재 형식의 실제 네 port와 정규화된 세-backend 비교는 통과 기록이 있음. 이후 F1/F2의 legacy 이관 정확성도 수정·검증됨(A1/A2, 커밋 `698f6f5`). 로컬 PostgreSQL 18.6에서 `cargo xtask conformance`가 동일 transcript로 통과 |
| 2. 고정 DB 버전으로 CI suite 실행 | 미충족. CI job에 `pg_ledger`·`pg_access_upgrade`를 추가했고 로컬 통과는 확인했으나 실제 hosted CI 로그가 없음(F7) |
| 3. 같은 동시 이력의 순서·충돌·snapshot 동등성 | 공통 suite의 순서/원자성/1-success·7-conflict/gap-free 불변식 범위에서 통과. backend scheduler가 같은 task를 승자로 고른다는 범위는 검증하지 않음 |
| 4. Turso 개발 실행 데모 e2e | 같은 production source의 native 전체 suite와 직접 브라우저 관찰 근거가 있음 |

`pending_tickets=[]`이므로 미완성 티켓 때문에 강제 거절된 것은 아니다.
2026-10-27 remediation으로 F1/F2는 수정·검증되어 더 이상 수락 차단 사유가
아니다. 남은 유일한 차단 요인은 기준 2의 hosted CI 실행 증거(F7)다. 따라서
기계 판정은 `rejected`로 남고, 그 위에 아래의 사람 판정이 적용된다.

사람이 판정을 override할 수 있으며, 2026-10-28 사용자가 위와 같이 결정했다.
CI 자체를 면제한 것이 아니라 증거 확보 시점을 미룬 것이다. remote가 생기면
수정된 conformance job을 실행하고 그 로그를 이 회고에 추가한다.

- 2026-11-30 (13.8): Gitea Actions [CI #3](https://gitea.cosmohub.work/myoungki/IdeaPot/actions/runs/3)의 `2b0bf213cf048e0a51125a22339d283d9768e3dc` conformance job이 대기열에 들어갔다. 통과 로그가 없어 F7은 열린 상태다.
- 2026-12-01 (13.8): Gitea Actions [CI #5 persistence conformance](https://gitea.cosmohub.work/myoungki/IdeaPot/actions/runs/5/jobs/6)가 `3dbcfc47cc1ba0b27fca7337f4fa160711f86ad8`에서 26분 12초에 통과했다. F7의 hosted conformance 증거이며, 13.8 전체의 통과 증거는 아니다.
- 2026-12-24 (13.8): GitHub Actions에서 두 workflow가 `3405b8b60210384aa83acc7f6cd10b22e2113c08`에 모두 통과했다: [CI 51588962934](https://github.com/lunarpulse/IdeaPot/actions/runs/51588962934)(세 backend conformance 동일, PG 전체 388 passed, Turso smoke 6 passed)와 [Determinism Guards 51588962877](https://github.com/lunarpulse/IdeaPot/actions/runs/51588962877). 에이전트가 수행했고 사용자가 2026-12-25에 서명했다.

## Open questions

1. **답변됨 (2026-10-27):** pre-2.2 PG 데이터는 유지되지 않는다. 이미 이관된
   참조의 보정은 범위 밖이며 검증은 합성 legacy DB로 한다.
2. **답변됨 (2026-10-27):** 초기 Turso spike 파일은 지원 대상이며 in-place
   migration으로 이관한다. 자동 삭제/reset은 하지 않는다.
3. 어느 원격 저장소와 CI에서 기준 2의 실행 증거를 확보할 것인가?
   **보류 (2026-10-28, 사용자 결정):** remote가 아직 없다. 생기면 conformance job을
   실행해 로그를 확보한다. 임의 원격 생성이나 push는 하지 않았다.

### 한계와 기록 보존

- 삭제된 `/tmp` 원본 전체와 raw review 파일은 재확인할 수 없다. 보존된 세션
  원문·commit·plan과 실제 현재 타입 probe를 구분해 인용했다.
- runtime 전체 재기동은 이번 회고에서 하지 않았다. 같은 production source의
  선행 실제 실행을 재검토했으며 새 probe는 값/타입 범위다.
- 구조 agent 실패는 좁힌 inline 분석으로 대체했다. 오래된 graphify index
  (`7b080bb3`)의 1,200-token 제한 query는 현재 구조의 완전성 근거로 쓰지 않았다.
  그래프나 reflection 파일을 갱신하지 않았다.
- 회고의 임시 patch/snapshot/probe와 build target은 정리했다. 최종 ticket parser도
  11개·3 done/8 built의 불변성을 확인했다. 저장소 변경은 이 회고 문서 하나뿐이며
  아직 커밋하지 않았다. 다른 plan·story·epic·ticket 상태는 수정하지 않았다.

