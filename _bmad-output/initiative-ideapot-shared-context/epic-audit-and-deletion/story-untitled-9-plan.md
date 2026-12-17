---
title: '8.9 요청자가 삭제 진행·미완료 사유와 확인된 결과를 구별한다'
type: 'feature'
ticket: '9'
created: '2026-12-17'
status: 'done'
baseline_revision: '60d7a5fc483801ae4822f23729f629d47ac7bf2d'
route: 'full'
route_source: 'auto'
risk: 'medium'
review: 'thorough'
review_source: 'pinned'
lenses_ran: ['blind-hunter','edge-case-hunter','verification-gap','intent-alignment']
review_loop_iteration: 0
followup_review_recommended: false
context:
  - '{project-root}/CONVENTIONS.md'
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/epic-audit-and-deletion/epic-audit-and-deletion.md'
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/epic-audit-and-deletion/story-untitled-8-plan.md'
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/epic-audit-and-deletion/story-tracer-s-05-plan.md'
warnings: ['oversized']
deferred: []
---

<intent-contract>

## Intent

**Problem:** 8.1은 삭제 요청 뒤 "삭제 확인 중" 한 줄짜리 진행 행만 보여 주고, 8.5–8.8은 본문·blob 제거와 완료 판정(`assess`)을 만들었지만 제품 안에서 `erase_requested`·`erase_blobs`·`assess`를 부르는 곳도, 요청자가 그 결과를 보는 화면도 없다. 요청자는 지금 제거가 진행 중인지, 확인에 실패했는지, 제거는 확인됐고 운영자 확인(백업·provider 사본 목록 진술 등)만 남았는지, 정말 확인된 완료인지 구별할 수 없고, 다시 시도할 조작도 없다.

**Approach:** S-05 진행 행(공용 컨트롤·로케일 카탈로그)이 서버가 매번 읽어 도출한 닫힌 단계(`Removing`/`Remaining`/`Confirmed`)와 닫힌 사유 코드를 보여 주고, 요청자의 "다시 확인" 조작이 제거(`erase_requested`+`erase_blobs`)를 다시 돌린 뒤 같은 판정을 읽어 돌려준다. 요청이 접수된 직후에도 서버가 같은 제거를 한 번 자동으로 돌린다. 요청 권한자(등록자·관리자)만 이 읽기·재시도에 접근하고 나머지는 없는 자료와 같은 거절을 받으며, 응답에는 id·닫힌 코드·불리언뿐이고 사본 label·본문·제목·digest·저장소 메시지는 없다.

## Boundaries & Constraints

**Always:**

- **단계는 파생이다(AD-5).** `Confirmed` = `assess`의 `blockers`가 비어 있음. `Removing` = 차단 사유에 `TextsNotRemoved` 또는 `BlobsNotRemoved`가 있음(제거가 읽기로 확인되지 않음 = 진행 중이거나 확인 실패). `Remaining` = 제거는 확인됐고 그 밖의 사유(`TraceIncomplete`, `RecordNotDurable`, `CopyRetained`, `InventoryUnattested`)만 남음. 단계·사유는 저장하지 않고 새로고침 뒤에도 같은 저장소 읽기로 같은 값이 나온다. "삭제됨/완료" 문구는 `Confirmed`에서만 나온다.
- **사유는 닫힌 코드:** `TextsNotRemoved`, `BlobsNotRemoved`, `TraceIncomplete`, `RecordNotDurable`, `CopyRetained`, `InventoryUnattested`를 중복 없이 이 순서로 낸다. 사본 label·종류·남은 기간·건수·저장소 메시지·id 목록은 요청자에게도 싣지 않는다(8.8 인계: label은 운영자의 것).
- **권한은 8.1 그대로:** 진행 읽기·재시도는 `TopicWorkbenchService::material_read`가 `Pending`을 돌려줄 때만(= 현재 토픽 구성원이고 그 자료가 보이며 등록자 또는 지속된 관리자) 한다. 그 밖(일반 독자, 비구성원, 제거된 구성원, 숨은 Only-me, 삭제 요청이 없는 자료, 다른 토픽)은 모두 같은 `NotFound` 거절이고 쓰기·제거 0이다. 거절은 웹에서 기존 코드화된 거절(`topic_refused("not found")`)로 전달하며 문구를 비교하지 않는다. 읽기는 쓰지 않는다.
- **외부 전달 표시는 요청자 행에만:** 요청 자료가 기록된 입력인 내보내기가 있으면 `outside_copy: true` 불리언 하나. 내보내기 번호·전달 번호·건수는 싣지 않고, 다른 구성원에게 보이는 공유 전달 기록·목록·알림·SSE에는 아무 것도 더하지 않는다(삭제가 요청됐다는 사실이 다른 구성원에게 새지 않는다). 문구는 이미 나간 파일을 회수했다고 읽히지 않아야 하고 완료를 막지도 않는다.
- **원격 원본은 건드리지 않는다는 말:** 요청 자료가 web·Git·Slack 가져오기(등록 이벤트의 connector 출처)면 응답이 `remote_original: true`를 내고, 요청 전 영향 안내(`DeleteMaterialImpact` 곁)와 진행 행 둘 다 "원격 원본은 그대로이며 IdeaPot의 사본만 지운다"고 말한다. 직접 입력·파일·오프라인 자료에는 이 문장이 없다.
- **제품의 첫 호출자(8.5–8.8 인계 결정):** 8.9가 `erase_requested`·`erase_blobs`·`assess`를 제품에 연결한다. (1) 요청자의 "다시 확인" 조작, (2) `submit_workbench`가 `RequestMaterialDeletion`을 성공으로 commit한 직후 같은 제거를 한 번 best-effort로 돌린다(응답·receipt·오류를 바꾸지 않고 실패는 삼키며 다음 읽기가 사유를 보인다). 스케줄러·daemon·주기 재시도는 만들지 않는다(운영자 사본 등록·진술은 8.8의 CLI가 계속 담당하고, 요청 뒤 파일럿 전체 흐름의 확인은 8.12). 이 결정을 `deferred-work.md` 8.9 절과 `docs/pilot-operations.md`에 적는다.
- **복구 기록 판정은 읽기로:** 서버는 설정된 복구 기록(`IDEAPOT_RECOVERY_S3_*`)을 매 판정마다 `gate(record, None)`로 검증해 `assess`에 넘긴다. 기록이 없거나 검증에 실패하면 `RecordNotDurable`(완료 불가)이고 원인 메시지는 응답·로그에 싣지 않는다.
- **경험 계약:** 공용 컨트롤(`ActionControl`, `FeedbackMessage`)과 로케일 카탈로그(en/ko, `Msg::EXAMPLES`·`example_index`)만 쓴다. 단계는 문장으로 말하고(색만으로 구별 금지), 상태 변화는 `role="status"`/`alert` 메시지로 낭독되며, 다시 확인 버튼은 키보드로 닿고 busy 중 중복 실행되지 않는다. 사라지는 버튼에 focus가 남지 않는다. 새 `Msg`는 2529부터 순서대로 append(현재 마지막은 `StaleSourceDeletionNote=2528`; 구현자가 `i18n.rs`에서 실제 마지막 번호를 확인한다). 예산 수치 인상 금지.
- 읽기 서버 함수는 `topic_id`·`material_id` 문자열만 받고 actor·role·단계를 입력으로 받지 않는다. 모든 서버 쓰기 경로의 인증·Origin 검사는 기존 `#[server]` 함수와 같다.

**Never:** 새 ledger 이벤트·필드·tag·golden 변경, 복구 기록 codec 변경, 삭제 권한·역할 확장(8.1), 사본 등록·소멸 확인·목록 진술을 웹에서 하게 하는 것(8.8의 CLI 담당), 외부 전달 회수·재전송·통지, 완료 상태를 저장·캐시하는 것, 스케줄러·daemon, 새 알림 범주·SSE 종류, 요청자에게 label·본문·제목·digest·export/delivery 번호·저장소 오류 문구를 싣는 것, 다른 구성원에게 삭제 요청 사실이 보이게 하는 어떤 표시, `AppState` 필드 추가(55개 생성처를 건드리지 않는다: 아래 별도 `DeletionRuntime`을 쓴다), 8.10·8.12 범위(검증 명령·통합 e2e).

## I/O & Edge-Case Matrix

| 상태 | 동작 | 기대 결과 |
|---|---|---|
| 요청 직후, 본문·blob 제거 성공, 복구 기록 반영, 사본 진술 없음 | 진행 읽기 | `Remaining` + `InventoryUnattested`; 새로고침 뒤 같음; "삭제됨" 문구 없음 |
| 본문 저장소 삭제가 실패하는 요청 | 진행 읽기 → 다시 확인(계속 실패) | `Removing` + `TextsNotRemoved`; 다시 확인 응답도 `Removing`이고 화면은 "다시 확인했지만 아직 제거를 확인하지 못함"을 경고로 낭독 |
| 위 상태에서 저장소가 회복 | 다시 확인 | 제거 후 `Remaining`(또는 사본·진술이 갖춰졌으면 `Confirmed`) |
| 파일 자료에서 blob 삭제/보관 확인 실패 | 진행 읽기 | `Removing` + `BlobsNotRemoved`; blob 저장소 없음도 같음 |
| 등록된 백업이 소멸 확인 전 | 진행 읽기 | `Remaining` + `CopyRetained`(label·기간 없음) |
| 사본 0개이고 두 종류 진술이 모두 있고 출처 추적 완전·복구 기록 반영 | 진행 읽기 | `Confirmed`, 사유 없음, 확인된 완료 문구 |
| 복구 기록이 없거나 gate 실패 | 진행 읽기 | `Remaining`(또는 제거 미확인이면 `Removing`) + `RecordNotDurable`, 오류 문구 없음 |
| 출처 불명 AI 출력이 남음 | 진행 읽기 | `TraceIncomplete` |
| 내보내기 입력이 요청 자료인 내보내기가 있음 | 진행 읽기 | `outside_copy: true`; 완료 여부는 다른 조건만으로 결정; 전달 stream·알림에 쓰기 0 |
| web·Git·Slack 자료 | 요청 전 안내와 진행 행 | `remote_original: true`; "원격 원본은 그대로" 문장 |
| 일반 독자·비구성원·제거된 구성원·다른 토픽·숨은 자료·요청 없는 자료 | 진행 읽기 / 다시 확인 | 모두 같은 `NotFound`, 제거·쓰기 0, 응답에 아무 정보 없음 |
| 저장소를 읽지 못함 | 진행 읽기 / 다시 확인 | 재시도할 수 있는 오류(판정 아님); 화면은 "확인하지 못했습니다, 다시 시도"를 `alert`로 낭독하고 이전 단계를 완료처럼 두지 않음 |
| 다시 확인 두 번 연속·두 탭 | 다시 확인 | 같은 최종 상태(제거는 멱등), 중복 쓰기 없음; 버튼은 busy 중 비활성 |

</intent-contract>

## Code Map

기준은 baseline `60d7a5f`.

- `crates/wire/src/workbench.rs`(`PendingDeletionWire`/`MaterialReadWire`는 ~520행) -- 더한다: `DeletionStageWire { Removing, Remaining, Confirmed }`, `DeletionReasonWire { TextsNotRemoved, BlobsNotRemoved, TraceIncomplete, RecordNotDurable, CopyRetained, InventoryUnattested }`(둘 다 `Serialize/Deserialize/Clone/Copy/PartialEq/Eq/Debug`), `DeletionProgressWire { material_id, stage, reasons: Vec<DeletionReasonWire>, outside_copy: bool, remote_original: bool }`. 기존 `PendingDeletionWire { material_id }`와 `MaterialReadWire`는 바꾸지 않는다(토픽 읽기는 진행 행 식별자만, 단계는 별도 읽기).
- `crates/application/src/services/deletion_progress.rs`(새; `services/mod.rs`에 `pub mod`, `lib.rs`에 재수출) -- `DeletionProgressPorts<'a> { erasure: RestoredErasurePorts<'a>, tracker: &'a dyn RetentionTrackerPort, record: Option<&'a dyn RecoveryRecordPort> }`; `read_progress(workbench: &TopicWorkbenchService, ports, principal: Uuid, topic_id, material_id) -> Result<DeletionProgressWire, WorkbenchError>`와 `retry_removal(...)`(같은 인자). 둘 다 먼저 `workbench.material_read(principal, topic_id, material_id, None)`가 `MaterialReadWire::Pending`일 때만 진행하고 아니면 `NotFound`(Available도 NotFound). 요청 사건 id는 `ports.erasure.workbench.workbench_snapshot(topic_id)`의 events에서 그 자료의 `DomainEvent::MaterialDeletionRequested`의 `header.event_id`. `retry_removal`은 `RemovalTargets::trace`로 매번 새로 도출해 `erase_requested(ports.erasure.text, &targets)`, blob 저장소가 있으면 `erase_blobs`를 돌린 뒤 `read_progress`와 같은 판정을 읽어 돌려준다(blob 저장소가 없으면 blob 대상이 있는 요청은 `BlobsNotRemoved`로 남는다: `assess`의 판정 그대로). 판정: `record`가 `Some`이면 `gate(record, None).await.ok()`로 `Option<VerifiedRecord>`를 만들어 `assess(erasure, tracker, verified.as_ref(), topic_id, request_event_id)`에 넘긴다. `Blocker`→`DeletionReasonWire` 매핑·중복 제거·고정 순서, 단계 도출, `outside_copy = !status.outside_copies.is_empty()`, `remote_original`은 같은 snapshot의 `MaterialRegistered`(material_id 일치)의 connector 출처 유무(필드명은 `crates/domain/src/source.rs`에서 확인). `AssessError::NoSuchRequest`→`NotFound`, `Unavailable`→`Unavailable`. `assess`·`erase_*`·`RemovalTargets`·`Blocker`는 바꾸지 않는다(8.8 `services/deletion_completion.rs`, `content_erasure.rs`, `blob_erasure.rs`, `deletion_targets.rs`는 읽기만).
- `crates/adapters/src/recovery_s3.rs`(`recording_commit` ~545행) -- `pub fn record_from_env() -> Result<Option<Arc<dyn RecoveryRecordPort>>, String>`을 더하고 `recording_commit`은 그것과 `recording_commit_over`를 쓰게 한다(동작 불변). 서버가 같은 기록 핸들을 읽기에도 쓴다.
- `crates/web/src/app_state.rs` -- `AppState`는 건드리지 않는다. 별도 `DeletionRuntime { eraser: Arc<dyn ContentEraserPort>, blobs: Option<Arc<dyn BlobEraserPort>>, retention: Arc<dyn RetentionTrackerPort>, record: Option<Arc<dyn RecoveryRecordPort>>, ledger: Arc<dyn LedgerReaderPort>, approvals: Arc<dyn DataProcessingReadPort> }`와 별도 `OnceLock`, `init_deletion_runtime(..)`, `deletion_runtime() -> Option<&Arc<DeletionRuntime>>`(`#[cfg(feature = "server")]`). 초기화되지 않으면(기존 테스트들) 진행 읽기·재시도는 `unavailable`이고 자동 제거는 건너뛴다.
- `crates/server/src/main.rs` -- `Composition`에 `content_eraser`, `retention`(PG: `topic_store.clone()` — 둘 다 구현함; Turso: `Arc::new(commit.clone())`)을 더한다. `with_recovery_record`는 `record_from_env()`로 기록 핸들을 얻어 `recording_commit_over`로 감싸고 핸들을 보관한다. `blob_store_from_env` 대신 `blob_eraser_from_env`를 부르고 `blob_store`는 그것을 `Arc<dyn BlobStorePort>`로 올린 것을 쓴다(동작 불변). `init_deletion_runtime`을 `init_app_state` 옆에서 호출한다(`ledger`는 `composition.sse_ledger_reader.clone()`, `approvals`는 `composition.data_processing_read.clone()`).
- `crates/web/src/workbench.rs`(`read_workbench_material_state*`, `submit_workbench`, `workbench_failure` ~60–230행) -- 서버 함수 `read_workbench_deletion_progress(topic_id, material_id) -> Result<DeletionProgressWire, ServerFnError>`와 `retry_workbench_deletion(topic_id, material_id) -> Result<DeletionProgressWire, ServerFnError>`(`#[server]`; `principal()`·`service()`·`workbench_failure` 재사용, `DeletionRuntime`이 없으면 `unavailable`). `submit_workbench`는 `RequestMaterialDeletion { material_id }`가 성공으로 끝난 뒤에만 같은 principal로 `retry_removal`을 한 번 돌리고 결과·오류를 버린다(`runtime`이 없으면 건너뜀). 응답은 바꾸지 않는다.
- `crates/web/src/materials.rs`(`PendingDeletionRecord` ~1455행, `MaterialSlot`, `use_effect`/`spawn` 읽기 패턴 ~910–960행) -- `PendingDeletionRecord`가 진행 읽기를 mount와 재시도 뒤에 하고, 읽기 결과별로 단계 문장·사유 목록(`ul`)·외부 전달 문장·원격 원본 문장·`ActionControl`("다시 확인", busy 중 비활성, 키보드 도달)·상태 낭독용 `FeedbackMessage`를 그린다. 순수 뷰 컴포넌트(`DeletionProgressView { progress, busy, notice, onretry }`)와 데이터 읽기 컴포넌트를 나눠 SSR 테스트가 단계별로 렌더할 수 있게 한다. 읽기 실패는 `Tone::Error` 메시지와 같은 재시도 버튼. 기존 `material-{id}` article·focus 대기·`FormOutcome`은 그대로. 요청 전 안내(`DeleteRequestForm`, `material_forms.rs` ~2217행의 `DeleteSpec`/`submit_note`)에서 원격 원본 자료(`MaterialWire`의 connector 출처 판별자 — S-05가 이미 쓰는 `online`/channel 값을 재사용)에는 "원격 원본은 그대로" 문장을 더한다.
- `crates/web/src/i18n.rs`, `i18n/en.rs`, `i18n/ko.rs` -- `// <8.9>` 구역에 `Msg` 새로 더하고(단계 3 이름, 단계별 설명 3, 사유 6, 외부 전달 1, 원격 원본 2(요청 전·행), 다시 확인 버튼·busy 이름·결과 안내 3(단계별)·읽기 실패 1, 목록 머리) `EXAMPLES`와 `example_index`, en·ko를 함께 채운다. `PendingDeletionNote`의 "삭제되었다는 뜻은 아닙니다"는 유지하되 단계가 `Confirmed`일 때는 그 문장을 쓰지 않는다. 한국어는 존댓말·기존 용어("삭제 확인 중", "원문")를 따른다.
- 테스트: `crates/application/tests/deletion_progress.rs`(새, 메모리 backend; `deletion_completion.rs`의 `World`/`Faulty`/`MemoryRetention`/`MemoryRecoveryRecord` 패턴), `crates/server/tests/material_deletion_progress_access.rs`(새; `material_deletion_access.rs`의 세션·AppState 구성 패턴을 따르고 `init_deletion_runtime`을 호출), `crates/web/src/materials.rs` 하단 테스트 모듈(단계·사유·외부 전달·원격 원본·읽기 실패 SSR), `e2e/material-deletion.spec.ts`와 `e2e/support.ts`(필요한 locator만).
- 기록: `docs/pilot-operations.md`(삭제 상태 판정 절: 요청자 화면이 보이는 것, 자동 1회 제거와 "다시 확인", 운영자 진술이 있어야 `Confirmed`), `_bmad-output/initiative-ideapot-shared-context/deferred-work.md`(8.9 절: 호출자 결정, 8.12 인계, 위험).
- 건드리지 않는다: `domain`, `ledger_codec`, `event_wire`, `recovery_*` codec·replay, `services/deletion_completion.rs`·`content_erasure.rs`·`blob_erasure.rs`·`deletion_targets.rs`, `retention` 포트와 마이그레이션, 공유 전달·알림 쓰기 경로, `cli`, `AppState` 구조체.

## Tasks & Acceptance

**구현 에이전트는 파일을 편집만 한다(CONVENTIONS `Delegated edits`): cargo·컴파일러·포매터·테스트를 실행하지 않는다.**

1. [ ] **wire·애플리케이션·어댑터 핸들.** `wire/src/workbench.rs`, `application/src/services/deletion_progress.rs`(+`mod.rs`,`lib.rs`), `adapters/src/recovery_s3.rs`. **Gate:** application·adapters 컴파일.
2. [ ] **서버·웹 서버 함수 연결.** `web/src/app_state.rs`, `server/src/main.rs`, `web/src/workbench.rs`. **Gate:** web(server feature)·server 컴파일.
3. [ ] **S-05 화면·문구.** `web/src/materials.rs`, `material_forms.rs`, `i18n.rs`, `i18n/{en,ko}.rs`. **Gate:** web wasm·server feature 컴파일, `cargo xtask experience-check`.
4. [ ] **테스트.** application·server·web SSR·e2e. **Gate:** 판정·권한 규칙을 되돌리면 실패.
5. [ ] **기록.** `docs/pilot-operations.md`, `deferred-work.md`.

**Acceptance Criteria:**

- **AC1 (구별): Given** 제거 성공·실패·사본 미확인·진술 완료의 요청. **When** 요청자가 S-05를 열고 다시 확인한 뒤 새로고침한다. **Then** `Removing`/`Remaining`/`Confirmed`가 문장으로 구별되고 닫힌 사유가 나열되며 새로고침 뒤에도 같다. "삭제됨" 문구는 `Confirmed`에서만 나온다.
- **AC2 (재시도): Given** 제거를 확인하지 못한 요청. **When** 저장소가 회복된 뒤 요청자가 다시 확인한다. **Then** 제거가 돌고 새 단계가 나오며, 실패하면 같은 단계가 경고로 낭독되고 버튼은 다시 쓸 수 있다.
- **AC3 (무권한): Given** 일반 독자·비구성원·제거된 구성원·다른 토픽·요청 없는 자료. **When** 진행 읽기·다시 확인을 직접 호출한다. **Then** 모두 같은 `NotFound`이고 저장소·ledger에 쓰기가 없으며 직렬화된 응답에 보호된 정보가 없다. 요청자 화면의 JSON에는 label·id 목록·digest·저장소 문구가 없다.
- **AC4 (인계 결정): Given** 8.5–8.8이 넘긴 호출자 질문. **When** 요청이 접수된다. **Then** 서버가 접수 직후 제거를 한 번 돌리고, 요청자의 조작이 같은 제거를 다시 돌리며, 다른 구성원의 읽기·알림·전달 기록은 요청 전후 같다.
- **AC5 (경험): Given** en·ko, 1440×900·390×844. **When** 키보드만으로 진행 행의 다시 확인에 닿아 실행한다. **Then** 단계·결과가 화면과 접근성 상태(`role=status/alert`)로 구별되고 focus가 사라진 요소에 남지 않으며 `cargo xtask experience-check`와 e2e 경험 바닥이 통과한다.

## Implementation Notes

- The implementation ran as an `omp -p` child with edit-only tools; the main session ran every compiler, formatter and test (logs under `/tmp/b89`). It followed the plan; two choices the plan left open: (1) the row also shows a `DeletionConfirmedHeading` ("Material whose deletion is confirmed") once the stage is `Confirmed`, so a confirmed row is not headed "awaiting deletion confirmation"; (2) "Deletion not confirmed yet" (`PendingDeletionState`) is now only the state shown while the progress read is pending or failed, and the stage names ("Removing, not confirmed yet", "Removal confirmed, steps remain", "Deletion confirmed") replace it afterwards.
- Caller decision (8.5–8.8 hand-off, recorded in `deferred-work.md` and `docs/pilot-operations.md`): 8.9 wires `erase_requested`, `erase_blobs` and `assess` into the product through (1) the requester's "Check again" (`retry_workbench_deletion`) and (2) one best-effort removal pass after `submit_workbench` accepts a `RequestMaterialDeletion`. No scheduler or daemon; the operator's copy statements stay with the 8.8 CLI, and the pilot-wide flow check is 8.12.
- Server wiring without touching the 55 `AppState` constructions: a separate `DeletionRuntime` slot (`web/src/app_state.rs`), initialised by `server/src/main.rs` from the composition's content eraser, retention tracker, the configured recovery record handle (`recovery_s3::record_from_env`, shared with `recording_commit_over`), the blob eraser (`blob_eraser_from_env`; `blob_store` is its upcast) and the ledger and approvals readers. A process that does not initialise it answers the two reads `unavailable`.
- Review patch round: `remove_requested` (remove-only, same authorization gate, no recovery-record read) is what the automatic pass calls inside a 20 second `tokio::time::timeout`, logging only a closed class on failure; the pre-request remote-original sentence is derived from the S-05 channel label (the registrant-only `online` field left a topic administrator without it) and says the same sentence as the row; new tests for `remote_original` and `outside_copy` derived from real events, the blob branch of the check, the remove-only function and the pre-request sentence; the e2e check-again test asserts the recovery-record reason is absent.
- Own edits of the orchestrator: a moved-`Msg` borrow in `PendingDeletionRecord`'s view, two test fixes (unused import and the recorder trait import in the server test, event counts taken after the second topic opens in `deletion_progress.rs`), and the wording "every backup and provider copy the operator listed" in the `Confirmed` note in both locales.

## Plan Change Log

## Review Triage Log

### 2026-12-17 — Review pass
- verdicts: 25 findings (blind 10, edge 9, gap 4 + 2 other) — high 0, medium 4, low 18, false 3, maybe-false 0 (intent-alignment lens: descriptive, not counted; its divergences are in the last row)
- findings:
  - `[low]` `[patch]` Removal runs inline in `submit_workbench` with no bound, so a hung store delays the answer to an accepted request (blind) — `remove_after_request` now runs inside a 20 second `tokio::time::timeout`; the answer is unchanged either way.
  - `[low]` `[patch]` Failures of the removal pass, `gate()` and the service build are swallowed with no operator trace (blind, edge) — `remove_after_request` prints one fixed line naming only the closed class (`timeout|not-found|unavailable`), never ids or messages.
  - `[low]` `[reject]` The row reads once on mount and never refreshes, so a later operator statement shows only after a reload or "Check again" (blind) — by design: completion is derived on every read (AD-5) and the row is the requester's own check, not a live feed; a `Confirmed` row needs no correction and a `Remaining` row has the button. Polling would add a refresh channel the plan excludes (no new SSE kind).
  - `[false]` `[reject]` Stale state when the row's material changes (blind, edge) — `MaterialSlot` is rendered with `key: "{id}"`, so a row is never reused for another material or topic.
  - `[low]` `[reject]` `Removing` lumps "in progress" and "failed" (blind) — stage and reasons are derived and nothing remembers an attempt (AD-5, plan Boundaries); the note says exactly what is known ("may still be running, or checking it failed") and the action to take; the check's own result is announced separately.
  - `[medium]` `[patch]` `remote_original` has two sources and the pre-request note used the registrant-only `online` field, so a topic administrator who did not register a web/Git/Slack material never got the sentence (blind, gap other) — the form derives it from the S-05 channel label (`is_remote_original`), and the pre-request and row sentences are the same text; render tests cover the administrator case (`online` absent, channel `Git document`).
  - `[low]` `[reject]` Every "Check again" button has the same accessible name (blind) — the pending row has no title by design (nothing can name it without leaking it), each button sits in its own labelled `article`, and repeated action names are report-only in the experience gate.
  - `[medium]` `[patch]` Missing coverage: blob branch, derived `remote_original`/`outside_copy`, failure and concurrency (blind) — see the gap rows; added application tests for the blob branch, a connector material, an export of the material and the remove-only function. Concurrent presses are covered by the removal's idempotence (the repeated-check test), not by a race test.
  - `[low]` `[reject]` The `deletion-dependents.spec.ts` "no new lines" exception was widened (blind, edge, gap other) — it applies only to the requester's and the administrator's own pages, which show their own row; the third member's page still asserts `toEqual([])`; extending the regex for other reasons would hide leaks, so it names only the lines the e2e row prints.
  - `[low]` `[patch]` Handoff gaps (blind): no statement that a deployment without a recovery record can never confirm — `docs/pilot-operations.md` now says so; the claims "nothing was compiled" (stale: the orchestrator ran it), "`blob_store_from_env` has no callers" (false: the CLI and daemon use it), `init_deletion_runtime` printing instead of failing (false: it mirrors `init_app_state`) and README test lists (not a convention for Rust tests) are rejected.
  - `[low]` `[patch]` Same removal timeout (edge) — see the first row.
  - `[low]` `[patch]` The automatic pass discards the judgment but still reads the whole recovery record from S3 and runs `assess` (edge) — `remove_requested` is the remove-only function the automatic pass calls; `retry_removal` calls it and then judges.
  - `[low]` `[patch]` Skipped or failed automatic removal is silent (edge) — logged as above.
  - `[low]` `[reject]` `retry_removal` silently skips the blob step when no blob store is configured (edge) — the judgment right after says `BlobsNotRemoved`; an error would hide the stage the row must show (tested: file material without a blob store stays `Removing`).
  - `[low]` `[reject]` A superseded retry answer returns before moving focus (edge, claim) — needs the mount read to be re-issued mid-retry, which the keyed row never does; the generation guard exists for the two overlapping calls of one row, and focus stays on the still-present button then.
  - `[false]` `[reject]` The "Deletion requested" outcome is dropped when the first read is already `Confirmed` (edge) — a request cannot be `Confirmed` on the first read: the operator's inventory statement is refused until the removal is read as done, so the first read after a request has the inventory reason.
  - `[low]` `[reject]` Row text outside the e2e regex counts as a leak (edge) — the regex is only for the requester pages; the spec's rows print only the sentences listed; the strict equality for the third member is unchanged.
  - `[false]` `[reject]` Stale notice or busy state when the row is reused (edge) — same as the keyed-row refutation above.
  - `[low]` `[reject]` Focus is not always restored (edge claim) — see the superseded-answer row; the claim holds for every path a keyed row can take.
  - `[medium]` `[patch]` `outside_copy` and `remote_original` were never `true` in a server-side test (gap) — `tests/deletion_progress.rs`: a connector registration gives `remote_original=true` and a local one `false`; an export whose recorded input is the material gives `outside_copy=true` with stage and reasons unchanged and the event count and delivery stream version equal before and after; an unrelated material is not marked. A mutation of the derivation fails them.
  - `[medium]` `[patch]` `retry_removal`'s blob branch never ran (gap) — a file material with a memory blob store: `Removing`+`BlobsNotRemoved` before, `Remaining` after the check with the bytes gone, a store that keeps the key stays `Removing`, no store stays `Removing`; removing the `erase_blobs` call fails `a_file_is_removing_until_its_blob_is_removed_and_a_failing_blob_store_keeps_it_so` (mutation run).
  - `[low]` `[patch]` Composition wiring of the recovery record is not observed by any test, and `record-not-durable` is also a `Remaining` reason (gap) — the check-again e2e asserts the row does not list the recovery-record sentence (en and ko) in the compose stack that configures the record; a miswired record now fails it.
  - `[low]` `[patch]` The pre-request remote-original sentence has no test (gap) — SSR tests of the request form view in en and ko with the flag true and false, and by channel with `online` absent.
  - `[low]` `[patch]` Two derivations of `remote_original` (gap other) — same row as the medium `remote_original` finding above.
  - `[low]` `[reject]` The widened `deletion-dependents.spec.ts` exemption (gap other) — same row as the exemption above.
- Intent-alignment lens: descriptive. It named four readings (derived-state layer behind the row; presentation only; wire and authorization contract; the browser journey), that the diff implements the first and third and builds the journey itself, that the browser reaches only `Remaining` (`Removing` and `Confirmed` are proven by the service and server-function tests and the server-side rendered views, because a store failure cannot be induced in the compose stack and `Confirmed` needs the operator's statements that 8.12 drives), that the row is one bespoke component built from the existing shared controls (no new shared control), that the refusal travels as the existing opaque `not found`/`unavailable` server-function errors and the state as closed enums, and that process-level wiring went beyond the literal text. All are by design and recorded: the plan's caller decision, the `DeletionRuntime` slot and the `Remaining`-only browser coverage are in the notes above and in `deferred-work.md`; the row is covered by the static experience check (0 violations) and the keyboard e2e at four widths, while the whole-surface experience floor measures the seeded screens, which have no pending row.

## Auto Run Result

**Done.**
- **Scope:** the requester of a deletion (the registrant or a topic administrator) now sees on the S-05 row, in both locales, which of three stages the request is in, derived by reading and the same after a reload: **Removing, not confirmed yet** (the stored text or file removal is not confirmed by reading: not run yet, failed, or still running), **Removal confirmed, steps remain** (removal confirmed; the open steps are listed as closed sentences: unknown-provenance AI output, recovery record not yet durable, backup or provider copy retained, operator inventory statement missing) and **Deletion confirmed** (the only stage that says done). "Check again" repeats the removal and reads the judgment back and its result is announced as a status or alert; a failed read says so and keeps the button. An already exported file and, for web, Git and Slack imports, the untouched remote original are said only when true, before the request is confirmed and on the row. Everyone else gets the same `not found` and nothing is read or written for them.
- **Caller decision (8.5–8.8 hand-off):** 8.9 wires the removal into the product: one best-effort pass (20 second bound) after the server accepts a request, and the requester's "Check again". No scheduler or daemon; backup and provider copy statements stay with the 8.8 CLI; the pilot-wide flow is 8.12.
- **Mechanism:** `services/deletion_progress.rs` (`read_progress`, `retry_removal`, `remove_requested`; gate = `material_read` answering `Pending`), wire `DeletionProgressWire` (ids, closed stage and reasons, two booleans), server functions `read_workbench_deletion_progress` and `retry_workbench_deletion`, a `DeletionRuntime` slot beside `AppState`, `recovery_s3::record_from_env`, and `Msg` 2529–2551 in en and ko.
- **Files changed:** wire `workbench.rs`; application `services/deletion_progress.rs` (new), `services/mod.rs`, `lib.rs`, tests `deletion_progress.rs` (new); adapters `recovery_s3.rs`; web `app_state.rs`, `workbench.rs`, `materials.rs`, `material_forms.rs`, `i18n.rs`, `i18n/en.rs`, `i18n/ko.rs`; server `main.rs`, tests `material_deletion_progress_access.rs` (new); e2e `material-deletion.spec.ts`, `deletion-dependents.spec.ts`, `support.ts`; `README.md` (spec counts); `docs/pilot-operations.md`; `deferred-work.md`; this plan.
- **Review breakdown:** patches 13 rows (4 medium, 9 low; none high), deferred 0, rejected 12 rows (3 false, 9 low) with reasons in the log.
- **Follow-up review recommended:** false. Four medium findings were patched (derived `remote_original`, and three missing-test gaps), none high; every patched path was re-run after the patch round (clippy, application, web, server tests, a mutation of the blob branch, and the compose e2e on both backends), so no unverified risk is named.
- **Verification (after the last edit, `RUST_LOG=warn`, logs under `/tmp/b89`):** `cargo fmt --all` exit 0; `cargo clippy -p ideapot-application -p ideapot-adapters -p ideapot-domain -p ideapot-wire -p ideapot-web -p ideapot-server -p ideapot-cli --features ideapot-adapters/pg,ideapot-adapters/turso,ideapot-adapters/s3,ideapot-adapters/local_fs,ideapot-web/server,ideapot-server/server --all-targets -- -D warnings` exit 0; `cargo clippy -p ideapot-web --features web --target wasm32-unknown-unknown -- -D warnings` exit 0; `cargo test -p ideapot-application --test deletion_progress --test deletion_completion --test material_deletion --test deletion_blobs --test persistence_conformance` exit 0 (8, 13, 9, 7, 4 passed); `cargo test -p ideapot-web --features server` exit 0; `cargo test -p ideapot-server --test material_deletion_progress_access --test material_deletion_access --test material_deletion_unrecorded_access` exit 0; `cargo xtask experience-check` exit 0 (0 violations in 2774 scoped items); `cargo xtask verify` exit 0 (131 s, "ALL GUARDS PASSED", including plan record hygiene and E2E spec registration); mutation: removing the `erase_blobs` call fails `a_file_is_removing_until_its_blob_is_removed_and_a_failing_blob_store_keeps_it_so`, restored. Compose e2e on a run-owned env file and project (`/tmp/b89/e2e.env`, `ideapot-b89e2e`; PG profile `e2e`, Turso profile `turso-e2e`), `material-deletion` and `deletion-dependents` with `check:helpers`, `typecheck` and the report self-tests: PG 10 passed (574 s build and run), Turso 10 passed (74 s), exit 0 both; the projects were taken down afterwards.
- **Residual risks:** the browser reaches only `Removing` through the unit-level states and `Remaining` through the real stack (a store failure cannot be induced in compose; `Confirmed` needs the operator's statements, which 8.12 drives with the CLI); the row reads once on mount and after each check, so a later operator statement shows after a reload or "Check again"; each progress read gates the whole recovery record (one S3 read per segment) per row; the automatic pass runs once in the accepting process, so a crash or failing store at that moment leaves removal to the requester's "Check again" (no scheduler); `remote_original` and `outside_copy` follow recorded events only (a file a member passed on by hand is unknown); the whole-surface experience floor measures the seeded screens, which have no pending row; the implementation and review lenses ran as `omp -p` children.

## Design Notes

**왜 읽기 서버 함수를 따로 두는가:** 토픽 읽기(`pending_deletions`)에 `assess`를 넣으면 모든 S-05 읽기가 blob 저장소·복구 기록(S3) 읽기에 묶인다. 행 식별자는 토픽 읽기, 단계와 사유는 그 행이 mount될 때와 재시도 뒤에만 읽는다. 대가는 진행 행 하나당 복구 기록 gate 한 번이며 파일럿 규모의 가정이다(`deferred-work.md`).

**왜 `DeletionRuntime`:** `AppState` 생성처가 55곳이라 필드 추가가 무관한 테스트 전부를 건드린다. 삭제 판정에만 필요한 포트를 별도 슬롯으로 두고, 초기화되지 않은 배포는 진행 읽기가 `unavailable`이다.

**단계 판정 예:** `[TextsNotRemoved]`→`Removing`; `[InventoryUnattested, InventoryUnattested]`→사유는 한 번만, `Remaining`; `[]`→`Confirmed`.

## Verification

A8에 따라 원래 종료 코드·run-owned 로그(`/tmp/b89`)를 남긴다. `RUST_LOG=warn`.

- `cargo fmt --all`; clippy(`-D warnings`, application·adapters·wire·web·server·cli, 전 feature, `--all-targets`) 및 web wasm clippy.
- `cargo test -p ideapot-application --test deletion_progress --test deletion_completion --test material_deletion --test persistence_conformance`; `cargo test -p ideapot-wire`; web 단위 테스트(`cargo test -p ideapot-web --features server`); `cargo test -p ideapot-server --test material_deletion_progress_access --test material_deletion_access --test material_deletion_unrecorded_access`.
- `cargo xtask experience-check`; 마지막으로 `cargo xtask verify`.
- e2e: `e2e/material-deletion.spec.ts`를 compose PG 스택에서 실행(`check:helpers`, `typecheck` 포함).
