---
title: '데이터 처리 승인 화면과 승인 의미 정리'
type: 'feature'
ticket: '4'
created: '2026-12-07'
status: 'built'
baseline_revision: '051d3cc482029bb69c2b830f3b9b151231b9dd1f'
route: 'full'
route_source: 'auto'
risk: 'high'
review: 'quick'
review_source: 'pinned'
lenses_ran: ['quick']
review_loop_iteration: 0
followup_review_recommended: false
context:
  - '{project-root}/CONVENTIONS.md'
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/epic-pilot-readiness/epic-pilot-readiness.md'
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/architecture-ideapot-shared-context/architecture-ideapot-shared-context.md'
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/architecture-ideapot-shared-context/reviews/review-adversarial-2026-11-12.md'
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/spec-ideapot-shared-context/open-decisions.md'
warnings: ['oversized']
deferred: []
---

<intent-contract>

## Intent

**Problem:** provider 데이터 처리 승인(AD-11, DF-3, UX-2)은 지금 화면이 없고(CLI·seed로만 기록), 의미도 어긋나 있다. 코드는 승인을 **전역 최신 1건**으로 읽어(`current_data_processing()`에 키 인자가 없고 PG·Turso 모두 `ORDER BY ledger_position DESC LIMIT 1`) 한 사안의 새 승인이 다른 사안의 허용 범위를 통째로 대체한다. 아키텍처(AD-11, 적대적 리뷰 ADV-10)는 `(사안, provider, 호출 목적)`마다 현재 승인 하나, 같은 키 안의 전체 대체와 expected version 충돌, 이력 보존, 전송 직전 재확인을 요구한다. 승인 기준(학습 미사용, abuse 로그 30일과 법적·위해 방지 예외 수용, 하위 처리자 목록 확인)도 기록에 남지 않는다.

**Approach:** 승인을 키별 현재 승인으로 바꾸고(원장·투영·모든 호출 지점), S-12에 현재 범위·승인자·설정과 이력 한 줄을 보이는 패널을 더해 권한자만 서버 발급 미리보기(이전·이후)를 거쳐 설정·대체·철회하게 한다. 새 승인은 같은 키의 이전 범위와 설정 전체를 **대체**한다(DF-3). 사용자 확정(2026-12-07) 결정 다섯: ① 전환은 전환 시점의 마지막 목록 이벤트를 시작점으로 삼고 더 이른 목록은 이력일 뿐이다 ② 권한자는 기존 공유 관리자(CLI로 지정하는 워크스페이스 admin)다 ③ 철회는 명시 명령이다 ④ 새 승인 이벤트에 DF-3 기준을 선택 필드로 기록한다 ⑤ seed·CLI 승인은 그 사안 키만 바꾼다.

## Boundaries & Constraints

**Always:**

- 승인 key는 `(topic_id, provider, purpose)`다. 같은 key의 새 승인은 이전 `model_id`·`store_responses`·`hosted_tools`·기준 전체를 대체하고 version이 1 오른다. 다른 key(다른 사안, 다른 provider·목적)는 영향받지 않는다. 이전 승인은 원장 이력으로 남는다(삭제·덮어쓰기 없음).
- 철회는 같은 key의 version을 올리는 명시 이벤트이고 철회된 key는 어떤 전송도 허용하지 않는다. 철회 뒤 새 승인은 다시 version을 올린다.
- 원장에는 **새 이벤트 종류를 더한다**(키별 승인 설정, 키별 철회). 기존 `DataProcessingApproved`(목록형) 이벤트와 그 canonical 바이트·golden은 바꾸지 않고 읽기만 한다. 새 이벤트의 canonical 인코딩과 golden hex를 새로 둔다. 옛 이벤트 디코딩 시험은 유지한다.
- **전환(cutover)**: 마이그레이션이 기존 `data_processing_approval`의 **마지막 행(전역 최신)** 하나를 읽어 그 목록의 각 사안 × (provider, purpose)를 키별 현재 승인 version 1로 채운다. 더 이른 목록 이벤트는 승인을 주지 않는다(지금 실제 동작과 같다). 승인이 하나도 없던 DB는 빈 상태로 둔다. PG와 Turso 마이그레이션이 같은 결과를 낸다(conformance로 확인).
- **권한**: 웹 쓰기(설정·대체·철회)는 서버가 인증된 주체에서 actor를 얻고, 그 actor가 영속된 **공유 관리자 집합**의 구성원이며 그 사안의 구성원임을 확인하며(사안 소유자라는 사실만으로는 권한이 없다), 기록되는 `approver_id`는 actor와 같아야 한다. 클라이언트가 보낸 `can_edit`·approver는 권한이 아니다. 거절은 `not found`/`denied`로 구별되지 않게(AD-8) 한다. 읽기는 사안 구성원 모두 가능하고 비구성원은 없는 사안과 같은 거절이다. 신뢰된 CLI(`admin data-processing approve`·seed)는 기존처럼 임의 approver UUID를 받는 운영자 경로다.
- **미리보기**: 서버가 변경 미리보기를 읽기로 발급한다 — 이전 승인(없으면 없음)과 이후 승인(또는 철회)을 그대로 돌려주고 그 key의 현재 `version`을 함께 준다. 커밋 명령은 그 `expected_version`을 싣고, 현재 version이 다르면 `Conflict`로 거절한다(다른 운영자의 변경 위에 낡은 미리보기로 쓰지 않는다). 미리보기는 기록하지 않는다. CLI·seed 경로는 `expected_version` 없이(무조건 대체) 쓸 수 있다.
- **전송 직전 재확인과 경합**: 모든 모델 호출 지점(질문, 요약, 폭·깊이 점검, 문구 명료화, 주장 초안, 자동 질문의 모든 호출)은 그 호출의 `(topic, provider, purpose)`로 현재 승인을 읽고(`permits`는 model_id·`store_responses == false`·`hosted_tools` 비어 있음을 계속 요구), 호출 직전과 결과 기록 직전에 다시 확인한다. 이전 승인으로 준비된 요청이 승인 대체·철회 뒤에 재확인 없이 전송·기록되지 않는다. 결과 commit의 승인 guard는 **같은 key**의 이후 승인·철회 이벤트에만 걸린다(다른 사안의 승인 변경이 진행 중 호출을 충돌시키지 않는다). PG·Turso·메모리 fake가 같은 계약을 통과한다.
- 승인 없는 key로의 전송은 지금처럼 명시적 거절(`Denied`)이고 조용한 실패가 아니다.
- 승인 기준 기록(DF-3 최소 기준): 새 승인 이벤트는 선택 필드로 `training_use_excluded`, `abuse_log_retention_accepted`와 그 법적·위해 방지 예외를 운영자가 적은 문구(`abuse_log_note`), `subprocessors_reviewed_on`(날짜)을 가진다. 웹 승인 폼은 셋을 모두 요구하고, CLI·seed는 없이도 쓸 수 있다(없으면 패널이 "기준 기록 없음"으로 보인다). 이 필드가 없다고 허용 판정이 바뀌지는 않는다(`permits`는 불변).
- S-12 패널: 현재 승인(각 key: provider·model·목적·응답 저장 끔·호스팅 도구 없음·승인자 handle·승인 시각·version·기준 기록 여부)과 직전 대체·철회의 이력 한 줄을 보인다. 권한자에게만 열기 컨트롤이 있고, 비권한자에게는 컨트롤이 없으며 서버가 거절한다. 간단보기는 쓰기 컨트롤을 그리지 않는다(`stays_in_simple` 규칙). 모든 문장은 `Msg` 변형으로 en·ko 카탈로그에 둔다(id는 append-only). 기계 문자열은 `rsx!` 안에 두지 않는다. 레코드 식별자는 DOM에 두지 않는다(`record_anchor`).
- 갱신: 패널의 읽기는 프레임이 소유하는 읽기이고(14.6 `AutomationPolicyRead`와 `SharingPolicy`의 구조를 따른다) 쓰기 성공·`Read again`·취소된 요청의 복구 뒤에 다시 읽는다. 변경 가능한 보안 값이므로 낡은 값을 조용히 유지하지 않는다(실패·오래됨을 표시한다).
- e2e: seed·CLI 승인은 그 사안 키만 바꾸므로, 한 seed가 이전 승인을 지운다는 가정에 기대던 e2e를 같은 티켓에서 고친다(14.6에서 겪은 seed 순서 의존 포함). 고치는 방법은 단정을 약하게 하는 것이 아니라 시험이 필요한 상태(승인 없음, 승인 철회)를 새 기능(CLI 철회 또는 `approved: false`)으로 직접 만드는 것이다. 새 e2e는 PG·Turso에서 통과한다.
- 제품 결함이 드러나면 우회하지 않고 최소로 고치고 Implementation Notes에 증상·원인·시험을 적는다.

**Never:**

- 기존 `DataProcessingApproved` 이벤트의 canonical 바이트·golden 변경, 원장 이력 삭제·재작성, 옛 승인의 무조건 합집합 재생(cutover 규칙 위반).
- 비권한자에게 쓰기 컨트롤을 그리거나 서버가 클라이언트의 `can_edit`로 권한을 정하기.
- 승인 판정을 provider 응답·메타데이터로 확정하기, 승인 없는 전송, 승인 기준 기록을 허용 판정에 쓰기.
- 새 권한 종류(operator role) 도입, OIDC·검색 provider(DF-3 결정: 파일럿 밖), 실제 모델 호출, 호스티드 CI 실행, 알림·공유 기본값 변경.
- `.env*` 수정, e2e 단정 약화·삭제, timeout 연장, `reload`로 가리기.

## I/O & Edge-Case Matrix

| Scenario | Input / State | Expected Output / Behavior | Error Handling |
|----------|--------------|---------------------------|----------------|
| 첫 승인 | 공유 관리자가 사안 A에 미리보기 → 승인 | 미리보기 이전 없음·이후 보임, 승인 뒤 A의 key version 1, 승인자 = actor, 이후 전송 허용 | 없음 |
| 대체 | 같은 key에 다른 model·설정으로 승인 | 미리보기에 이전·이후, 승인 뒤 version 2, 이전 전체 대체, 이력 한 줄 | 없음 |
| 다른 사안 독립 | A를 대체해도 B(다른 사안)의 승인 | B의 version·허용 불변 | 없음 |
| 철회 | 관리자가 A의 key 철회 | 철회 뒤 A 전송 모두 `Denied`, 패널에 철회됨, B 불변 | 없음 |
| 낡은 미리보기 | 미리보기 뒤 다른 관리자가 같은 key 변경, 낡은 `expected_version`으로 커밋 | `Conflict`, 아무것도 기록되지 않음, 화면이 다시 읽어 새 미리보기를 요구 | 충돌 문구 |
| 비권한 쓰기 | 공유 관리자가 아닌 구성원(사안 소유자 포함)이 직접 요청 | 서버 거절, 기록 없음; 패널에 변경 컨트롤 없음 | 없는 것과 구별 안 됨 |
| 비구성원 | 사안 구성원이 아닌 계정 | 읽기·미리보기·쓰기 모두 없는 사안과 같은 거절 | 구별 안 됨 |
| approver 위조 | 요청에 다른 사람의 approver | actor로 고정되거나 거절, 다른 사람 이름으로 기록되지 않음 | 거절 |
| 전송 직전 대체 | 요청 준비 후 호출 직전에 같은 key가 대체·철회 | 호출하지 않고 `Denied`(차감 규칙은 기존 계약), 결과도 기록되지 않음 | 기존 거절 |
| 다른 key 변경 중 호출 | 진행 중 호출 도중 다른 사안 승인이 바뀜 | 호출·결과 기록 영향 없음(충돌 없음) | 없음 |
| 전환 | 목록형 승인 이벤트가 쌓인 DB에 마이그레이션 | 마지막 목록의 사안들이 version 1 키별 승인, 더 이른 목록의 사안은 승인 없음, 이력은 원장에 그대로 | 없음 |
| CLI·seed | `admin data-processing approve`·seed(기준 필드 없음) | 그 사안 키만 대체, 다른 사안 유지, 같은 seed 재실행은 replay, 패널에 "기준 기록 없음" | 없음 |
| 기준 기록 | 웹 폼으로 승인 | 학습 미사용·abuse 로그 문구·하위 처리자 확인일 셋이 이력과 패널에 보임; 하나라도 비면 폼이 막힘 | 필드 오류 |

</intent-contract>

## Code Map

- `crates/domain/src/data_processing.rs` -- 기존 목록형 이벤트(읽기 전용 유지)와 새 키별 승인·철회 이벤트·명령·`decide`·`permits`. canonical 인코딩은 키 정렬 규칙을 따른다.
- `crates/domain/tests/ai_session_golden.rs`, `crates/domain/tests/golden/*.hex` -- 옛 `data_processing_approved` golden 유지, 새 이벤트 golden 추가.
- `crates/application/src/ports/ai_session.rs`(`current_data_processing`, 조회 port), `crates/application/src/ports/persistence.rs`(승인 guard `approval_position`), `crates/application/src/services/ai_session.rs`(`approve_data_processing`와 모든 `current_data_processing` 호출), `services/{automatic_questions,breadth_depth,claim_drafts,wording_clarification}.rs`(호출 직전 재확인), `crates/application/src/services/sharing_policy.rs`(공유 관리자 집합 읽기; 권한 확인의 선례).
- `crates/adapters/src/pg/topic_store.rs`, `crates/adapters/src/turso/topic_store.rs`, `crates/adapters/src/turso/commit.rs`, `crates/adapters/src/ledger_codec.rs`, `migrations/`(PG), `migrations-turso/` -- 키별 현재 승인 투영, 읽기, guard, 이벤트 디코딩, cutover 마이그레이션. 메모리 fake는 `crates/application/src/testkit`.
- `crates/application/src/testkit/conformance/persistence/model_admission_guard.rs` -- conformance(키별 대체·철회·guard·cutover).
- `crates/cli/src/main.rs`(`data-processing approve`·철회 하위 명령·seed의 승인 단계), `crates/cli/tests/seed_rerun.rs`.
- `crates/wire/src/`(새 `data_processing.rs` 같은 파일: 읽기·미리보기·쓰기 DTO), `crates/web/src/`(S-12 패널: `settings_area.rs`, `settings_forms.rs`, `topic_frame.rs`, `routes.rs`, `i18n.rs`, `i18n/{en,ko}.rs`, 새 `data_processing_policy.rs`), `crates/server/`(서버 함수·접근 시험).
- `e2e/`: 새 `data-processing-approval.spec.ts`(+ `playwright.config.ts` testMatch), `e2e/support.ts` 도우미, 승인 지우기에 기대던 `e2e/artifact-prd.spec.ts:221`, `e2e/epic-client-relay.spec.ts:123` 등 seed 의존 시험, `e2e/facilitation-mode.spec.ts:344-382`, `e2e/fixtures`.
- 참조만: `crates/web/src/settings_area.rs`(자동화 정책 패널 14.6 = 프레임 소유 읽기 선례), `crates/web/src/sharing_policy.rs`+`crates/wire/src/sharing_policy.rs`(권한·`can_edit`·충돌 매핑 선례), `crates/web/src/expert_forms.rs`(미리보기 UI 선례), `README.md:900-960`(승인 CLI 설명; 의미 변경에 맞춰 고친다).

## Tasks & Acceptance

**Execution (슬라이스 A, 백엔드 — 먼저):**

- [ ] A1. `domain`: 키별 승인 설정·철회 이벤트·명령·`decide`(권한은 application이 아니라 domain 규칙이 아니다), `permits` 유지, canonical 인코딩, golden. 옛 목록 이벤트 디코딩·golden 유지.
- [ ] A2. `application`: 포트(키 인자 `current_data_processing(topic, provider, purpose)`, 키별 version 읽기, 같은 key guard, 미리보기 읽기 지원), 서비스(`approve_data_processing` 키별 expected version·approver 바인딩, 철회, 공유 관리자·사안 구성원 권한 확인을 하는 웹 경로 서비스, 신뢰 경로), 모든 호출 지점의 키 읽기와 직전·기록 직전 재확인.
- [ ] A3. `adapters`: PG·Turso 투영·읽기·guard·마이그레이션(cutover)·이벤트 디코딩, 메모리 fake, conformance 시험(키별 대체·독립·철회·guard·cutover·PG/Turso 동일).
- [ ] A4. `cli`: `admin data-processing approve`는 사안마다 키별 승인(기준 선택 플래그), 철회 하위 명령, seed의 승인 단계(stable command id, 그 사안 키만), README 설명 갱신, `seed_rerun` 시험 갱신. `cargo fmt`·clippy·전체 workspace 시험이 통과하게 기존 시험의 가정을 고친다(가정이 바뀐 것이 맞는 시험만; 단정 약화 금지).

**Execution (슬라이스 B, 화면·서버·e2e — A 뒤):**

- [ ] B1. `wire`·`server`: 읽기·미리보기·쓰기 DTO와 서버 함수(actor는 서버가 인증에서 얻음), 접근 시험(`*_access.rs` 규칙): 비권한·비구성원·위조 approver·낡은 `expected_version`·철회 뒤 전송.
- [ ] B2. `web`: S-12 패널(현재 승인·이력 한 줄·권한자 열기·미리보기 단계·확인·철회·충돌 복구), 프레임 소유 읽기, i18n(en·ko, append-only), SSR 시험(행, 컨트롤 유무, 간단보기, 충돌·오래됨 상태, 두 로케일, 유일 id), 경험 게이트 0 violations.
- [ ] B3. `e2e`: 새 spec(권한자 승인→대체→철회, 미리보기 이전·이후, 비권한자 컨트롤 없음과 서버 거절, 낡은 미리보기 충돌, 승인 없는 전송 막힘), 기존 seed 의존 e2e 수정, helper는 `support.ts`, testMatch 등록, README 수 갱신.

**Acceptance Criteria:**

- Given 공유 관리자가 S-12에서 사안의 승인을 바꿀 때, when 미리보기를 열면, then 이전과 이후 범위가 보이고 확인하면 키별 version이 오르고 이력 한 줄이 남으며 다른 사안의 승인은 그대로다.
- Given 승인이 없거나 철회된 key, when 모델 전송을 시도하면, then 호출 없이 `Denied`다; 호출 직전·결과 기록 직전 재확인과 같은 key guard가 application·conformance 시험으로 확인된다.
- Given 공유 관리자가 아닌 구성원(소유자 포함)·비구성원·위조 approver·낡은 `expected_version`, when 직접 요청하면, then 서버가 거절하고 아무것도 기록되지 않으며(application 시험·서버 접근 시험), 화면에는 변경 컨트롤이 없다(SSR·e2e).
- Given 목록형 승인 이벤트가 쌓인 DB, when 마이그레이션하면, then 마지막 목록의 사안만 version 1 승인이고 이력은 원장에 그대로다(PG·Turso 같은 결과).
- Given 기존 golden, when `cargo test`를 돌리면, then 옛 `data_processing_approved` golden은 그대로 통과하고 새 이벤트 golden이 추가된다.
- Given PG·Turso compose, when 전체 e2e suite를 돌리면, then 모두 통과한다(기준 292 + 새 시험).

## Implementation Notes

**Slice A (backend) — decisions slice B builds on.** Nothing was compiled or run in slice A; the orchestrator's first `cargo fmt`/build pass is expected to need small fixes.

- **Events** (domain `data_processing.rs`, `DomainEvent` variants, event_type = name): `DataProcessingApprovalSet { topic_id, provider, model_id, purpose, store_responses, hosted_tools, approver_id, criteria: ApprovalCriteria }` and `DataProcessingApprovalRevoked { topic_id, provider, purpose, revoked_by }`. `ApprovalCriteria { training_use_excluded: Option<bool>, abuse_log_retention_accepted: Option<bool>, abuse_log_note: Option<String>, subprocessors_reviewed_on: Option<String> }` is a nested map (always present, empty when nothing is recorded); `is_recorded()` / `validate_complete()` (all three, date `YYYY-MM-DD`). The old `DataProcessingApproved` keeps its canonical bytes and golden; its `decide`/`permits` are gone (read-only). New goldens: `data_processing_approval_set`, `..._set_no_criteria`, `..._revoked` (inner-struct encoding, generated by replicating the canonical encoder, asserted in `ai_session_golden.rs`).
- **Read model**: the current approval is the latest keyed event itself (`DataProcessingApprovalSet::permits(provider, model_id, purpose, topic_id)` also requires `topic_id` to match, so cross-topic candidates stay denied). `ApprovalKeyState { version, approval, revoked_by, position }` (`current()` = approval in force) and `ApprovalBook` (ledger fold, used by the memory fake and tests) are in domain; the legacy list event restarts the book (last list wins), keyed events replace per key.
- **Ports**: `AiSessionReadPort::current_data_processing(topic_id, provider, purpose) -> Option<(DataProcessingApprovalSet, head position)>` (None when never approved or withdrawn). New `DataProcessingReadPort` (implemented by `PgTopicStore`, `TursoTopicStore`, `MemoryCommitPort`): `data_processing_keys(topic_id) -> DataProcessingKeys { keys: Vec<ApprovalKeyState> ordered by (provider, purpose), position }` and `data_processing_history(topic, provider, purpose) -> Vec<RecordedDomainEvent>` (keyed events of that key in ledger order, with actor and `recorded_at` — the source for the panel's "approved at" and the one-line history). `PersistencePorts` gained `data_processing`.
- **Guard**: `TopicSnapshotGuard` gained `approval_key: Option<(provider, purpose)>` set together with `approval_position`; `approval_only(topic, provider, purpose, position)` and `with_approval(provider, purpose, position)` take the key. A later `DataProcessingApprovalSet`/`Revoked` of the same `(topic, provider, purpose)` trips it (PG `metadata->'event'->>…`, Turso `json_extract`, memory `matches_approval_key`); other keys never do. Constants `MODEL_PROVIDER = "openai"`, `MODEL_PURPOSE = "demo"` (application `services::data_processing`) replace the literals at every call site (question, summary, breadth/depth, wording, claim draft, automatic questions; re-read before the call and before recording as before).
- **Services** (`services/data_processing.rs`, all exported at the crate root): trusted `approve_data_processing(commit, ids, clock, principal, ApproveDataProcessing{.., criteria}, command_id)` (one keyed event per distinct topic on fresh streams, unconditional replace, no topic list = no event) and `revoke_data_processing(commit, reader, ids, clock, principal, RevokeDataProcessingApproval, command_id) -> bool` (false = nothing in force, nothing recorded). Web paths take `DataProcessingCommandPorts { commit, ledger, access, reader, ids, clock }`: `read_data_processing(ports, principal, topic) -> DataProcessingView { keys, position, can_edit }`, `preview_data_processing(ports, principal, DataProcessingChange::{Set(SetDataProcessingApproval) | Revoke(RevokeDataProcessingApproval)}) -> DataProcessingPreview { version, before, after }` (`after: None` = withdrawal; `version` 0 for a key never approved), `set_data_processing_approval(ports, principal, SetDataProcessingApproval, expected_version, command_id)`, `revoke_data_processing_approval(ports, principal, RevokeDataProcessingApproval, expected_version, command_id)`. Errors: `DataProcessingCommandError { Unauthenticated, NotFound, Denied, Conflict, Storage, Invalid(String) }`. Non-member and non-shared-admin (topic owner included) are the same `NotFound`; approver/revoker not equal to the actor is `Invalid`; the web set requires all criteria (`validate_complete`) and is `Invalid` otherwise; stale `expected_version` is `Conflict`. The commit pins the workspace policy stream version (admin revocation race), guards membership with `TopicSnapshotGuard::for_topic(topic, authorization_position)` and the key with `with_approval(provider, purpose, keys.position)`. `can_edit` is a hint only.
- **Streams**: every keyed event is recorded on a fresh stream per command (like the old event); history is read through `data_processing_history`, not by stream.
- **Migrations**: PG `0019_data_processing_keys.sql` (table `data_processing_key_approval`, PK `(topic_id, provider, purpose)`, `version`, `revoked_by`, `ledger_position`; cutover INSERT from the last `data_processing_approval` row via `unnest`). Turso `0008_data_processing_keys.sql` (same table) plus `seed_data_processing_keys` in `turso::migrate` (Rust, because the list is JSON): seeds only while the key table is empty. The projection folds are position-guarded (`ledger_position < event position`), so a refold from an earlier checkpoint never counts an event twice; a legacy list event during a fold deletes older key rows and re-seeds from its own list. No FK on `approver_id`.
- **CLI**: `admin data-processing approve` (per-topic keys; optional `--training-use-excluded`, `--abuse-log-retention-accepted`, `--abuse-log-note`, `--subprocessors-reviewed-on`), new `admin data-processing revoke --revoker-id --provider --purpose --topic-id…`; seed approval is the same command (`criteria` default, stable command id). README and the two docs that described "latest approval replaces the allowlist" were updated.
- **Tests changed because assumptions changed (no assertion weakened)**: tests that withdrew by approving an empty list now call `revoke_data_processing` (`ai_session`, `automatic_questions`, `breadth_depth`, `wording_clarification`, `individualized_questions`); the two "other topic" denial cases build a separate world with only the other topic approved (an approval of another topic no longer replaces this topic's); `pg_ai_session` counts keyed events/versions instead of the old table; `seed_rerun` asserts per-key versions and the CLI revoke; the conformance model-admission guard scenarios now cover other-topic/other-purpose (no conflict) and same-key approval/withdrawal (conflict); new conformance `data_processing_keys` (replace, independence, withdrawal, re-approval, history, cutover) runs inside `run_model_admission` (boxed).
- **New tests**: `crates/domain/tests/data_processing.rs`, `pg_0019_*` (two, `#[ignore]` like the other upgrade tests) in `pg_access_upgrade.rs`, a Turso seed test in `turso_persistence_conformance.rs`, a wire round-trip test in `ledger_codec.rs`. Still to write in slice B: application tests of the web paths (non-admin owner, non-member, forged approver, stale `expected_version`, admin revoked mid-flight) — slice A only has the service code and the conformance/domain coverage.
- **Left for slice B**: wire DTOs, server functions composing `DataProcessingCommandPorts` (`Backend`/store implement `DataProcessingReadPort`), web panel, i18n, e2e (`e2e/support.ts` seed helpers and the seed-dependent specs listed in the plan; the CLI revoke is the new way to create "withdrawn"). No Rust web/server/e2e source stopped compiling because of slice A (only the server integration tests' fakes were adapted).

**Slice B (wire, server functions, panel, e2e) — nothing was compiled or run; the orchestrator's first build/test pass is expected to need small fixes.**

- **Wire** (`crates/wire/src/data_processing.rs`, re-exported at the crate root): read `DataProcessingWire { keys: Vec<DataProcessingKeyWire>, can_edit }` (key = `approval` (`DataProcessingApprovalWire`), `version`, `withdrawn`, `approver_handle`, `approved_at_micros`, `last_change`), preview `DataProcessingPreviewWire { version, before, after }`, and one request type for preview and write, `DataProcessingChangeWire { command_id, topic_id, provider, purpose, settings: Option<ApprovalSettingsWire>, expected_version }` (`settings: None` withdraws; a preview ignores `command_id` and `expected_version`). The request has **no approver, reviser or role field**: the server builds the application command with the authenticated actor, and a request that carries an extra `approver_id` is read as without it (wire test, server access test). `last_change.kind` (`approved` | `replaced` | `withdrawn`) comes from the key's keyed history (a key carried over by the cutover with no keyed event has `last_change: None`, shown as "No change since this approval was carried over").
- **Server functions** (`crates/web/src/data_processing_policy.rs`, `pub mod`): `read_data_processing_policy(topic_id)`, `preview_data_processing_change(request)`, `apply_data_processing_change(request)`, all through `DataProcessingCommandPorts` composed from `AppState`. `AppState` gained `data_processing_read: Option<Arc<dyn DataProcessingReadPort>>` (server `main.rs` passes the store; the 42 server test constructors were patched mechanically with `data_processing_read: None`, only the new access test sets it). Errors: `NotFound`/`Unauthenticated` → `not found`, `Denied` → `denied`, `Conflict` → `conflict` (`machine_text::DATA_APPROVAL_CONFLICT`), `Storage` → `unavailable`, `Invalid(m)` → `m`. Approver handles are the workbench snapshot's (`WorkbenchReadPort::workbench_snapshot(topic).handles`: members and actors of the topic's facts), best effort: an approver outside it is told as "An operator", never as an account id.
- **Frame-owned read** (`topic_frame::DataProcessingRead`, field `TopicFrameState::data_processing`): a copy of `AutomationPolicyRead` plus a `revision` signal. It starts with the settings screen (it reuses `settings_active`), reads again for the header's Read again (`read_again`) and after every write of the panel that was recorded or found the key moved (`DataProcessingRead::read_again`), stays outside the refusal latch, and keeps the last read through a failed one with `settings-data-processing-stale` saying so (no read: `settings-data-processing-failed`). Not counted in `frame_freshness` (its array of 14 is unchanged).
- **Panel** (`data_processing_forms.rs`, mounted by `settings_area::SettingsBody` after the automation panel): outer permission-panel `settings-data-processing` (row `Who can change`, note), one nested panel `settings-data-processing-{index}` per key (index in provider/purpose order; no UUID in the DOM) with `data-approval-state="in_force|withdrawn"`, and for `can_edit` the editor (`…-edit-open`, `…-edit-withdraw`, the form, the preview). A key of the deployment's provider/purpose that does not exist yet gets `settings-data-processing-new-open`. **The write flow is component-local, not a `FormStore`/`FormSpec`**: the draft → preview → confirm sequence does not fit the one-shot `FormSpec`; the editor keeps the retained confirmation request in a signal and reuses `command::retained` (an unchanged request keeps its command id, so an unknown outcome is confirmed only by sending the same request again; a refusal or conflict drops it). The form asks the model and all three criteria (checkboxes + note + date), sends `store_responses: false` and no hosted tools, and tells every problem at once before any request. A conflict closes the preview, says `DataApprovalConflict`, reads again and keeps the draft. Simple view: `ActionControl` and `FormShell` already draw nothing there; the editor is only mounted for `can_edit`.
- **i18n**: 76 appended `Msg` variants `DataApproval*` (ids 2250–2325), en and ko, plus the five argument-only ones added to the test's `same_in_both`. `machine_text` got `DATA_APPROVAL_PROVIDER`/`PURPOSE` (equal to the application constants, asserted by a server-feature unit test), `DATA_APPROVAL_CONFLICT`, `DATA_APPROVAL_IN_FORCE`/`WITHDRAWN`.
- **Tests added**: wire round trips; `data_processing_policy` row/locale/server-binding unit tests; `data_processing_forms` pure-view tests (problems, preview before/after/withdrawal/first approval, Korean, unknown outcome, command-id retention, failure classification); `settings_area/tests.rs` SSR tests (admin rows and controls, non-admin no control, first approval, withdrawn key, no criteria, unstarted/failed/stale, simple view, Korean and no UUID, order and unique ids); `crates/server/tests/data_processing_access.rs` (owner/member/non-member/unknown topic refused alike, forged approver, stale version, replacement and withdrawal each stopping the model call with `Denied` and no event, re-approval); `e2e/data-processing-approval.spec.ts` (two tests, helpers in `support.ts`). The application-level web-path tests slice A listed as missing already exist in `crates/application/tests/data_processing.rs`.
- **e2e**: the new spec designates `tracer_observer` as the shared administrator (the topic owner is none) and restores the earlier designations, so it runs in the `sharing-defaults` project (after `existing`; `playwright.config.ts` ignores it in `existing`). The seed-order comments of `artifact-prd`, `epic-client-relay` and `automation-policy` that claimed a later seed replaces the approval were corrected; no assertion needed a change: every spec that needs "no approval" already makes it with `approved: false` (a sentinel topic) or an unlisted topic, which is the same state under per-key approval. README counts are now 91 spec files and 294 tests (292 + the two new) and the project paragraph names both specs in `sharing-defaults`.
- **Known risks to check first**: (1) the e2e expectations on exact row text and the `utc` stamp format were written from the catalog, not observed; (2) `approver_handle` of a seeded key relies on the owner being in the workbench handles; (3) the second-session conflict step uses a second browser context signed in as the same administrator; (4) `FormShell`'s `<form>` is hidden (not absent) in the simple view, and nothing was measured against the experience gate (44px, contrast) for the new controls; (5) `crates/web` unit tests that construct `FrameReads` literally were not touched (all use `..default`).


## Plan Change Log

## Review Triage Log

### 2026-12-07 — Review pass
- verdicts: 6 findings — high 0, medium 1, low 4, false 1, maybe-false 0
- findings:
  - `[false]` `[reject]` `cli/src/main.rs:1509-1519` a fixture seeded before this change gets a new command id (`criteria: {}` is now in the serialized command) and so a rerun could re-approve a withdrawn approval — withdrawal exists only after this change, and the compose `seed` service runs on every start, so the first post-upgrade rerun records the (identical) keyed approval once and every later rerun replays its receipt; an administrator cannot withdraw between the upgrade and that first seed run.
  - `[low]` `[reject]` `data_processing_policy.rs:204-230` and `services/data_processing.rs:319-335` membership is checked before the separate history/handle reads (a member removed in that window still gets the read) — the window is one request, the data is the same list the member could read a moment earlier, and the repo's other panel reads (sharing, automation) have the same shape; closing it needs a second check or one transaction across ports, more than a direct correction.
  - `[low]` `[reject]` `topic_frame.rs:1621-1632` the open panel refreshes only on its own revision or the header reload, so another administrator's or the CLI's change is not shown until `Read again` — this is the refresh contract the plan states (write success, `Read again`, recovery of a cancelled request); a write from a stale view is refused with `Conflict` by `expected_version` and then re-read, so the stale value never authorises anything; pushing approval changes needs a notification kind, a new surface.
  - `[medium]` `[patch]` `data_processing_forms.rs:294-302,545-560` Back or Cancel on a request whose outcome is unknown dropped the retained command without re-reading, so a committed change stayed invisible — the plan requires a re-read after "the recovery of a cancelled request"; `onback`/`oncancel` now read again when a request was unsettled. The second claim in this row (navigating away loses the retained request) is rejected: a lost id only costs the replay, a new request is guarded by `expected_version`.
  - `[low]` `[reject]` `data_processing_policy.rs:136-142` an unchanged pre-cutover approval has no `approved_at` (the history queries select only the keyed event types) — the row shows the approver and no time, never a false one; it exists only for approvals recorded before this change until anyone re-approves (CLI or panel), which records a keyed event with its time; closing it means a legacy-event branch in three adapters' history queries and in the change-line rules.
  - `[low]` `[patch]` `e2e/data-processing-approval.spec.ts:39,179` two new tests set 420 s and 300 s timeouts — the plan forbids extending timeouts and the two tests finish in about 9 s together; both `test.setTimeout` lines were deleted (default 90 s).

## Design Notes

- **왜 새 이벤트 종류인가.** 옛 목록 이벤트의 의미(전역 최신 하나)를 바꿀 수 없다 — 이미 기록된 원장과 hash chain의 해석이 달라진다. 새 이벤트(`키별 승인 설정`, `키별 철회`)는 단일 사안 × provider × 목적을 가리켜 키별 투영이 단순하고 AD-2의 사안 범위 commit과 맞는다. 옛 이벤트는 cutover의 시작점 한 번만 읽는다.
- **expected version.** key의 version은 투영 행이 가진다(승인·철회마다 +1; 첫 승인은 1). `expected_version: None`은 "무조건"(신뢰된 CLI·seed), `Some(n)`은 현재 version이 정확히 n일 때만 통과한다. 없던 key의 미리보기는 `version = 0`을 준다.
- **guard.** 결과 commit이 가진 `approval_position`은 "내가 읽은 승인 시점"이다. 지금은 이후의 어떤 `DataProcessingApproved`든 충돌시킨다. 키별로 바꾼다: 그 호출의 key에 속한 이후 승인·철회 이벤트만 충돌. 같은 `(topic, provider, purpose)`를 가리키는 이벤트를 찾는 질의는 PG·Turso가 같아야 한다.
- **권한 확인의 위치.** 웹 경로 서비스는 `sharing_policy`의 admins 집합 읽기를 재사용하되 "사안 소유자는 admin이 아니다"(`sharing_policy.rs` 시험 `:213`)를 그대로 지킨다. 클라이언트의 `can_edit`은 화면 표시용 파생값이고 서버 판정의 입력이 아니다. 철회·승인 사이의 권한 회수 경합은 커밋 안에서 admins 읽기와 같은 snapshot으로 막는다(선례를 따른다).
- **패널 위치.** `SettingsBody`의 `SharingPanel`·`AutomationPolicyPanel` 사이 또는 뒤에 둔다. 간단보기에서는 읽기 행만 보이고 컨트롤은 그리지 않는다. 승인자는 handle로 보인다(계정 id는 DOM에 두지 않는다).
- **seed 의미 변경의 영향.** `SeedTopic.approved === false`는 지금 "승인된 sentinel 사안만 seed"로 만든다 — 키별 의미에서는 그 사안을 승인하지 않는 것과 같다(결과 동일). 한 seed가 이전 승인을 지우던 가정에 기대는 시험은 `grep`으로 찾고(`approved_topics`, `seed`, 승인 거절을 기대하는 e2e) 필요한 상태를 새 철회 명령으로 직접 만든다.

## Verification

**Commands (로컬 PG·Turso compose, 호스티드 CI 아님):**

- `cargo fmt --all --check`, `cargo clippy --locked --workspace --all-targets --features ideapot-adapters/pg -- -D warnings`, wasm clippy(`-p ideapot-web --features web --target wasm32-unknown-unknown`), `cargo test --locked --workspace`, `cargo xtask conformance`(메모리·PG·Turso), `cargo xtask check-license-headers`, `cargo xtask experience-check` -- expected: 통과.
- application 시험(키별 대체·독립·철회·권한·approver 바인딩·expected version·호출 직전 재확인), 서버 접근 시험, web SSR 시험, domain golden -- expected: 통과.
- `npm --prefix e2e run check:helpers` -- expected: 위반 0. 새 e2e spec과 수정한 seed 의존 spec, 이어서 두 profile의 전체 suite(`existing`·`sharing-defaults`) -- expected: 전부 통과.

## Auto Run Result

**Summary.** Model data-processing approvals are now keyed by `(topic, provider, purpose)` in the ledger and have an S-12 panel. Two new events (`DataProcessingApprovalSet`, `DataProcessingApprovalRevoked`) carry per-key replace, withdrawal, an expected version and optional DF-3 criteria; the legacy list event stays frozen and only its last occurrence seeds per-key approvals at cutover (D1). The web path is a shared administrator who is also a topic member (D2), the approver is the authenticated actor, refusals look like an unknown topic, and a preview issued by the server is bound to `expected_version`; withdrawal is an explicit command (D3). The CLI (`admin data-processing approve|revoke`) and the seed use the same trusted path and touch only the topic they name (D5). The model call reads the key's current approval, so a withdrawn or replaced approval stops it at once.

**Files changed.**
- `crates/domain/src/data_processing.rs`, `access.rs`, `event_wire`, `tests/golden/data_processing_approval_*.hex`: new events, cutover rule in `ApprovalBook`, goldens; the legacy event bytes are unchanged.
- `crates/application/src/services/data_processing.rs`, `ports`, `testkit/commit_memory.rs`, `ai_session`/`automatic_questions`/... callers: keyed `current_data_processing`, `DataProcessingReadPort`, per-key `TopicSnapshotGuard`, trusted and web-path commands.
- `crates/adapters` (PG `topic_store.rs`, Turso `topic_store.rs`/`commit.rs`/`mod.rs`, `event_wire.rs`, `ledger_codec.rs`), `migrations/0019_data_processing_keys.sql`, `migrations-turso/0008_data_processing_keys.sql`, conformance scenario `data_processing_keys` in `crates/application/src/testkit/conformance/persistence.rs`: keyed projection and cutover, identical on memory, PG and Turso.
- `crates/cli`, `README.md`, `docs/`: approve with criteria flags, new `revoke`, seed through the same path.
- `crates/wire/src/data_processing.rs`, `crates/web/src/data_processing_policy.rs`, `data_processing_forms.rs`, `settings_area.rs`, `topic_frame.rs`, `routes.rs`, `app_state.rs`, `i18n*` (76 catalog entries): server functions, the panel and its draft, preview, confirm flow.
- `crates/server` (`main.rs`, 42 test constructors, `tests/data_processing_access.rs`, repaired `ask_progress_access.rs` and `ai_jobs_progress_access.rs`): wiring and access tests.
- `e2e/data-processing-approval.spec.ts`, `e2e/support.ts`, `e2e/playwright.config.ts`, README counts: two e2e tests in the `sharing-defaults` project and an escaped-label fix to `permissionRow`.

**Review.** Quick lens, one pass: 6 findings — 1 patch at medium (Back/Cancel on an unsettled request now reads the approvals again), 1 patch at low (the two extended e2e timeouts removed), 4 rejected with the recorded reasons (one false, three low). Deferred: none. Follow-up review recommended: `false` (no `high` patched, one `medium`).

**Verification (local PG and Turso compose, not hosted CI).**
- `cargo fmt --all --check`, `cargo clippy --locked --workspace --all-targets --features ideapot-adapters/pg -- -D warnings`, wasm clippy for `ideapot-web`, `cargo xtask experience-check` (0 violations in 2587 items), `cargo xtask check-license-headers`: all OK after the last edit.
- `cargo test --locked -p ideapot-web --features server --lib` 1396 passed after the last edit. `cargo test --locked --workspace --no-fail-fast` passed except two server tests that had assumed the old global "approve replaces the whole list"; they now withdraw the second topic explicitly and pass (15 and 10 tests). `cargo xtask conformance` OK (memory/PG/Turso transcripts identical); PG ignored suites OK (`pg_ai_session`, `pg_ledger` 22); wasm build OK.
- e2e: full suite 294 passed on PG and 294 passed on Turso on the tree before the review patches (one earlier PG run had a single `relation-list.spec.ts:318` failure that did not reproduce alone or in the next full run; recorded, not caused by this change as far as observed). After the review patches only the two new tests were re-run: 2 passed on PG and on Turso.

**Residual risks.** An unchanged pre-cutover approval shows its approver but no approval time until it is approved again. The panel does not refresh on another administrator's change (plan-defined refresh triggers; `expected_version` refuses a stale write). The `relation-list` PG failure seen once is unexplained. `wasm-opt` aborts on a DWARF version in the image build, and `dx` falls back to the unoptimised bundle (environmental, not from this change).
