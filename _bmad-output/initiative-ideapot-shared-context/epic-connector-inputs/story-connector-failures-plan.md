---
title: 'connector 실패·예산과 미확인 기록 (OQ-5 공통 규약)'
type: 'feature'
ticket: '2'
created: '2026-11-11'
status: 'built'
baseline_revision: '9381ac0ae6b5a6d504904a92a2c7462a1958ab71'
route: 'full'
route_source: 'auto'
risk: 'high'
review: 'quick'
review_source: 'pinned'
lenses_ran: []
review_loop_iteration: 0
followup_review_recommended: false
context:
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/epic-connector-inputs/epic-connector-inputs.md'
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/epic-connector-inputs/tickets.toml'
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/epic-connector-inputs/story-connector-online-tracer-plan.md'
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/spec-ideapot-shared-context/open-decisions.md'
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/architecture-ideapot-shared-context/architecture-ideapot-shared-context.md'
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/epic-inputs-and-change/story-pdfdocx-md-plan.md'
warnings: ['oversized']
deferred: []
---

표기: Code Map에서 "확인"으로 적은 이름은 HEAD `c93931c` working tree에서 읽어 확인한 이름이다. 엔트리 1 계획 `story-connector-online-tracer-plan.md`(이하 11.1)의 이름은 **선행 계획 전용**이며 이 계획의 선행 계약이다: `ConnectorSource { kind: ConnectorKind::Web, connection, provider: ContentRef, boundary: SourceBoundary, collected_at_micros, version: Option<ConnectorVersion>, format: Option<OnlineFormat>, body_sha256: Option<ContentDigest>, issue: Option<ConnectorIssue> }`와 `MaterialRegistered.connector`; `ConnectorIssue` 8종 `TimedOut, TooLarge, UnsupportedFormat, AccessDenied, NotFound, ProviderError, RateLimited, InvalidResponse`와 `describe()` 문장; 검증기 `MaterialRegistered::connector_is_consistent()`, `SourceError::{InvalidConnectorSource, ConnectorRevision}`; `version_is_unconfirmed(attachment, offline, connector)`; `crates/application/src/ports/connector.rs`의 `ConnectorFetchPort`·`WebFetchOutcome::{Fetched, Failed(ConnectorIssue), Refused}`; `services/connector.rs`; `connectors_config.rs`·`IDEAPOT_CONNECTORS_CONFIG`; `config/input-budget.json` v5 `web { max_bytes, max_chars, timeout_ms: 3000, max_redirects }`와 "이후 엔트리는 v5 안에 자기 절을 더한다"; `crates/wire/src/connector.rs`의 `OnlineMaterialPreviewWire::{Fetched, Unconfirmed}`·`OnlineMaterialRegisterWire { .., expectation: OnlineExpectationWire::{Fetched { sha256 }, Unconfirmed} }`·`MaterialWire.online: Option<OnlineMaterialWire { .., issue }>`; `crates/web/src/online_material.rs`; S-05 문구 `Could not fetch: {reason}.`, `Register as unconfirmed`, `Unconfirmed: {reason}`, `Never offered as evidence or AI context.`, 정책 거절 `This address is not among the allowed online sources.`, 빈 연결 `Choose an online source.`, 회복 거절 `The document can be fetched now. Preview it again before registering.`, 공유 거절 `Online material cannot be shared yet.`; 온라인 자료는 AI로 보내지 않음; `connector-fake`(문서 :8090, 제어 :8091 `PUT`/`DELETE /__control/documents/{path}`의 `status, content_type, body, etag, delay_ms, size_bytes, location`, `GET /__control/hits/{path}`)와 e2e helper `fakeDocument`·`fakeRemove`·`fakeHits`; `e2e/online-material.spec.ts`; `crates/server/tests/online_material_access.rs`; golden `workbench_material_registered_web{,_unconfirmed}`; e2e 목표 62 spec / 61 existing / stack당 170 tests. 이 문서가 새로 제안하는 타입·함수·필드·DTO·문구·spec·config 키도 모두 **계획 전용**이다. 착수 시 11.1의 실제 구현을 다시 읽고, 이름이 다르면 실제 이름을 따르되 아래 `<intent-contract>`의 보안·행동 계약을 보존하고 이름 차이를 Implementation Notes에 적는다.

<intent-contract>

## Intent

**Problem:** 11.1은 웹 tracer의 실패 8종, 서버가 관찰한 이유로만 남는 명시적 미확인 등록, 자기 검증기를 세운다. 모든 connector가 공유할 나머지 실패 규약 — 기록된 자료의 연결이 사라진 경우의 어휘, 제공자 텍스트가 로그·span·오류 어디에도 새지 않는다는 검증, 미확인이 모든 소비자에서 빠지고 '없음'으로 보이지 않는다는 전수 고정, 손상된 저장 출처의 `Unavailable`, 미확인 자료의 다시 가져오기, 동시 실행·구성원별 빈도 한도(OQ-5) — 가 없어 D5를 뒤 엔트리들이 각자 다시 정해야 한다.

**Approach:** `ConnectorIssue`에 `ConnectionNotConfigured`를 더하고(엔트리 3이 `CredentialsMissing`을 더함), HTTP 결과 → 이슈 대응을 모든 connector의 공통 표로 고정한다. 손상된 connector 출처를 decode·fold 두 층에서 `Unavailable`로 만들고, `config/input-budget.json` v5에 모든 connector가 공유하는 `connector` 절(전체·연결별·구성원별 동시 실행, 구성원별 시간 창 빈도)을 더해 모든 fetch 앞에 적용한다. 등록자는 S-05에서 미확인 버전을 `Import again`으로 다시 가져올 수 있고, 성공만 `MaterialRevised`(connector 출처 포함) 새 버전이 되며 실패는 아무것도 바꾸지 않는다.

## Boundaries & Constraints

**Always:**

- **닫힌 어휘.** `ConnectorIssue` = 11.1의 8종 + `ConnectionNotConfigured`(이 엔트리, `describe()` = `The connection is not configured`) + `CredentialsMissing`(엔트리 3). serde 태그 = variant 이름, canonical은 `encode_enum_tag`. 저장·DTO·오류·로그·span의 실패 정보는 이 태그나 그 고정 문장뿐이다. 제공자 응답 본문, 응답 헤더(Location 포함), 상태 문구, 요청·redirect URL과 query, HTTP client 오류의 `Display`/`Debug`(URL 포함)는 어디에도 넣지 않는다.
- **port가 텍스트를 운반하지 못한다.** 11.1의 `WebFetchOutcome::Failed(ConnectorIssue)`·`Refused`에 문자열 payload를 더하지 않는다. adapter는 HTTP 결과를 Design Notes 대응표로만 분류하고 나머지를 버리며, 이후 connector(Git·Slack·Teams) port도 같은 모양을 따른다. 자동 재시도는 없다(요청 1 = 원본 fetch 1회, redirect는 11.1 규칙).
- **정책 거절·입력 거절과 미확인의 경계.** 11.1의 정책 거절(허용 목록 밖, 사설·차단 해석 IP, 허용 밖 redirect, 설정에 없는 연결 id)과 입력 거절(`Choose an online source.` 등)은 그대로 쓰기 0·port 호출 0이며 `ConnectorIssue`가 아니다(존재 oracle 없음). `ConnectionNotConfigured`는 **이미 기록된** connector 자료의 저장된 `connection` id가 현재 설정에 없을 때만 생기고(`Import again`, 이후 엔트리 6 새로고침) 저장되지 않는다.
- **미확인 등록은 11.1 계약 그대로.** `Register as unconfirmed`(요청에 이유 없음)는 서버가 다시 fetch해 실패할 때만 그 관찰 이유로 `MaterialRegistered` 1개를 남기고, 성공하면 `The document can be fetched now. Preview it again before registering.`로 거절한다. 이 엔트리는 그 경로 앞에 admission만 더하고 계약을 테스트로 고정한다. `Fetched` 기대값 등록의 재fetch 실패도 11.1 규칙대로 쓰기 0이다.
- **무엇을 저장하나(AD-4/AD-5).** 미리보기 실패·`Fetched` 등록 실패·`Import again` 실패는 이벤트·content·receipt 0이고 응답에만 이유를 싣는다. 미확인 등록만 기록한다 — 자료가 구성원의 입력 범위에 들어오는 상태 변화이기 때문이다(에픽 3 엔트리 5 추출 미확인 `recorded_original` 선례). 실패 시도를 사실로 쌓으면 같은 관찰 반복 기록(D6 금지)이 되고, 별도 시도 저장소는 ledger에서 재생성할 수 없는 파생물이라 AD-5를 어긴다. 저장된 이유는 등록 시점 이유이고 최신 실패 이유는 요청자 화면에만 일시 표시한다.
- **미확인의 효과(소비자 전수).** `issue`가 있는 버전은 `version_is_unconfirmed(.., connector)`가 참이고, 기존 단일 깔때기 `MaterialRefs::excluded()`(확인: 근거 인용 거부 `workbench.rs`, AI 첨부 `ai_session.rs`·`breadth_depth.rs`, client relay, 생성 산출물 `artifact_generated/context.rs`, concept 출처 `concept/sources.rs`, handoff `delivery/{items,compare}.rs`)를 거쳐 근거·AI 맥락·공유 파생 입력에서 빠진다. 11.1이 온라인 자료의 공유·AI 전송을 이미 막지만, 이 엔트리는 깔때기 자체를 소비자마다 application 테스트로 고정한다(엔트리 5가 조건부로 열 때도 미확인은 빠져야 하므로). 깔때기를 우회하는 소비자가 있으면 깔때기로 옮긴다. 미확인 자료는 S-05에 11.1의 `Unconfirmed: {reason}`로 남고(입력 범위를 지우지 않음), 기존 제외 개수에 포함되며, 어디에서도 빈 목록·'없음'·빈 본문으로 보이지 않는다. 등록자의 `Withdraw`는 기존 규칙 그대로다.
- **실패는 버전 불변.** 기록된 자료에 대한 fetch 실패는 현재(채택) 버전·본문·출처·`MaterialState`를 바꾸지 않는다. 엔트리 6 새로고침이 이어 쓰는 공통 규칙이며, `AccessDenied`·`NotFound`를 접근 상실로 기록하는 것은 엔트리 6 범위다.
- **`Import again` 명령**(`topic_command.rs` 규약, 인가가 replay보다 먼저): `person` → 원문 검증(`expected_version ≥ 1`, `deny_unknown_fields`) → `topic_command_key(principal, "ImportOnlineMaterialAgain", topic, command_id)`·요청 digest(`online-import-again-v1` 접두 길이-prefixed: topic, material, expected_version) → `member_snapshot`(비구성원·없는 사안 `not found`) → `lookup_idempotent` replay → 자료가 없거나 보이지 않음 `The material is not available. Reload the workbench.`(둘 구별 없음), 등록자가 아님 `Only the member who registered this material can import it again.`, 철회됨 기존 `Withdrawn` 문장, 현재 버전이 미확인 connector 버전이 아님 `This material's current version is not an unconfirmed import.`, `expected_version` 불일치 `Conflict` → 저장된 `original_location` `ContentRef` 읽기(없으면 `Unavailable`) → 저장된 `connection`이 현재 설정에 없으면 `ConnectionNotConfigured` 실패 응답(fetch 0) → 11.1 정책 재판정(거절 문장 그대로) → admission → fetch → 성공이면 `decide_revise_material`(issue 없는 일관된 `ConnectorSource`, 같은 kind·connection, `reason`은 고정 문장 `Imported again after an unconfirmed import.`의 version 1 `ContentRef`) → 기존 workbench 자료 개정과 **같은** 반응·guard·expected 경로(`handle_workbench_inner`의 `changed_material` 분기를 공용 helper로 추출, 복사 금지)로 원자 commit; 실패면 `{outcome: unconfirmed, reason}`만 반환. 실패 응답은 receipt가 없으므로 같은 `command_id` 재전송은 새 시도다.
- **connector 자료 개정 통로.** 11.1의 `ConnectorRevision`(connector 출처 없는 개정 거절)을 유지하고, 이 엔트리는 일관된 `ConnectorSource`를 실은 개정만 허용한다(같은 kind·connection, `original_location` 불변은 application이 보장). 비connector 자료에 connector 출처 개정은 `ChannelChanged`. `MaterialState`에 현재 버전의 `ConnectorSource`를 둔다.
- **admission(동시 실행·빈도).** `connector` 예산 절의 한도를 미리보기·`Register online material`·`Register as unconfirmed`·`Import again`의 fetch 직전(인가·replay·입력·정책 판정 뒤)에 프로세스 안 `ConnectorAdmission`이 판정한다: 프로세스 전체 동시 fetch, 연결별 동시 fetch, 구성원별 동시 fetch, 구성원별 `member_window_ms` 안 시작 수. 기다리지 않고 즉시 거절하며 거절은 fetch 0·쓰기 0·`WorkbenchError::Invalid(고정 문장)`이다. permit은 RAII로 fetch 종료(성공·실패·시간 초과·future drop)에 반납하고 commit 동안 잡지 않는다. 허가된 시작은 결과와 무관하게 창에 센다. 키는 내부 principal UUID·연결 id이며 메모리에만 있고 로그·DTO·오류에 나가지 않는다. 시간은 `ClockPort`. replay는 admission을 거치지 않는다.
- **예산 config.** 11.1 규칙대로 `config/input-budget.json`은 `version` 5에 머물고 `connector` 절을 더한다(`SUPPORTED_VERSION = 5`). `ConnectorBudget`(`deny_unknown_fields`)은 모든 키 양수(기존 루프), `max_concurrent_per_connection ≤ max_concurrent`, `max_concurrent_per_member ≤ max_concurrent`를 검증한다. 크기·문자 수·시간·redirect는 connector별 절(`web`, 이후 `git`·`conversation`)이 소유하고 `TooLarge`·`TimedOut` 판정은 그 절의 값으로 한다.
- **손상된 영구 데이터 = `Unavailable`.** `MaterialRegistered`·`MaterialRevised`의 connector 출처는 raw 미러 struct를 거치는 `#[serde(try_from = ...)]`로 decode 때 11.1 검증기(`connector_is_consistent`, decide와 같은 함수)에 이 엔트리 규칙(저장된 `ConnectionNotConfigured` 거부)을 더해 돌린다. 오류 문자열은 고정이고 값을 담지 않는다. decode 실패는 기존 ledger 경로로 사안 읽기 전체를 `Unavailable`로 만든다(건너뛰지 않음). 이벤트 사이 불일치(connector 자료의 비connector 개정, 그 반대, connection 변경)는 fold가 자료를 `malformed`로 표시해 `excluded()`가 참(fail closed)이고, 자료 상태를 그리는 S-05 읽기는 `Unavailable`을 반환한다.
- 기존 golden `.hex`(11.1 것 포함) 바이트 불변: `MaterialRevised.connector`는 `#[serde(default, skip_serializing_if = "Option::is_none")]`이고 canonical에서도 없으면 생략된다. 새 golden은 정확히 하나(`material_revised_web`)다.

**Never:** 자동 재시도·`Retry-After` 대기·백오프, 예약 동기화, 실패 시도마다의 이벤트·감사 행·시도 이력 저장소, 클라이언트가 보낸 실패 이유의 기록, 실패를 빈 근거·'없음'·빈 목록으로 표시, 미확인 버전을 근거·AI·파생 입력으로 쓰는 예외, 제공자 텍스트(본문·헤더·상태 문구·URL·query)의 저장·반환·기록, `ConnectionNotConfigured` 저장, 접근 상실 기록(엔트리 6), secret 처리·`CredentialsMissing`(엔트리 3), 사안 범위(엔트리 4), 온라인 자료의 공유·AI 허용(엔트리 5), 붙여넣기 개정 허용, 새 `ChangeCauseKind`, 기존 `AcquisitionPort` 확장, `serde_json::Value`, 새 `#[allow(clippy::...)]`, 기존 golden 갱신, 사용자의 미커밋 관측 변경 hunk(`crates/server/src/{main,otel}.rs`·`Cargo.toml`, `docker-compose.yml`, `xtask/src/observe.rs`, `.env.example`, `.gitignore`, `README.md` OTel 절, `Cargo.lock`)의 재작성 — 11.1처럼 삽입만 하고, 사용자 hunk가 아직 커밋 전이면 그 근처를 건드리지 않는다.

## I/O & Edge-Case Matrix

| 상황 | 입력 / 상태 | 결과 |
|---|---|---|
| 미리보기 실패 | 가짜 서버: `delay_ms` > `web.timeout_ms`, `size_bytes` > `web.max_bytes`, `content_type: image/png`, `status` 401·403·404·410·429·500·503, 잘못된 UTF-8(`body_base64`) | 각 `Could not fetch: {describe}.`(Design Notes 대응표의 이슈), 본문·버전 없음; 대상 hit +1; 이벤트·content 0 |
| 정책·입력 거절 | 사설 주소로 `location` redirect(query에 표지), 허용 밖 origin, 설정에 없는 연결 id / 빈 연결 | `This address is not among the allowed online sources.` / `Choose an online source.`; 사설 대상 hit 0; 쓰기 0 |
| 미확인 등록 | 503 지속, `Register as unconfirmed` | 서버 fetch 1회 → `MaterialRegistered` 1(issue `ProviderError`, 빈 본문, 등록자 전용); S-05 `Unconfirmed: {describe}`; `Record claim` 근거 후보에 없음 |
| 회복된 원본 | 장애 해제 뒤 `Register as unconfirmed` | `The document can be fetched now. Preview it again before registering.` 쓰기 0 |
| 미확인 등록 응답 유실 | commit 후 응답 유실 → `Retry registering the online material` | replay: 같은 자료·결과, hit 증가 없음, 이벤트 1 |
| 다시 가져오기 실패 | 장애 지속, 등록자 `Import again` | `Still unconfirmed: {describe}. Nothing was changed.`; 버전·본문·저장 이유 불변; 이벤트·content·receipt 0 |
| 연결 설정 삭제 | 기록된 자료의 `connection`이 설정에서 사라짐, `Import again` | `Still unconfirmed: The connection is not configured. Nothing was changed.` fetch 0 |
| 다시 가져오기 성공 | 장애 해제 | `MaterialRevised` v2(issue 없는 출처, 고정 reason); `Imported as version 2.`; 이제 근거 후보 |
| 성공 응답 유실 | v2 commit 후 응답 유실 → `Retry importing the online material` | replay로 같은 v2, hit 증가 없음, 이벤트 1 |
| 다시 가져오기 권한 | 비등록자 / 보이지 않는·없는 자료 / 비구성원 | `Only the member who registered…` / `The material is not available. Reload the workbench.` / `not found`; fetch 0 |
| 확인된 버전 | 현재 버전이 확인된 가져오기 | `This material's current version is not an unconfirmed import.` fetch 0 |
| 구성원 동시 실행 | 같은 구성원의 지연된 미리보기 진행 중 두 번째 미리보기 | `You already have an import in progress. Wait for it to finish, then try again.` 두 번째 대상 hit 0 |
| 구성원 빈도 | 창 안 `member_fetches_per_window`+1번째 시작 | `You have started too many imports recently. Try again shortly.` hit 0 |
| 연결·전체 동시 실행 | 한도 소진 | `Too many imports are running right now. Try again shortly.` hit 0 |
| 비밀 비노출 | 오류 본문·`headers`·redirect `Location` query·상태 문구에 심은 표지 | 응답·DOM·ledger payload·content store·receipt·수집한 log/span 어디에도 표지 없음 |
| 손상 저장 | 검증기 위반 connector 출처 / 저장된 `ConnectionNotConfigured` / connector 자료의 비connector·다른 connection 개정 | 사안 읽기 `Unavailable`(decode) / 자료 제외 + S-05 읽기 `Unavailable`(fold); '없음'·성공 표시 아님 |

</intent-contract>

## Code Map

- `crates/domain/src/source.rs` — 확인: `ExtractionIssue`(+`describe`, `CanonicalEncode`) 닫힌 이유 어휘 선례; `MaterialAttachment.extraction_issue`의 `skip_serializing_if` 선택 필드; `version_is_unconfirmed(attachment, offline)`; `MaterialRegistered`/`decide`; `MaterialRevised`(`reason: ContentRef`, 선택 `attachment`)/`ReviseMaterial`/`decide_revise_material`(`RevisionDenied`, `ChannelChanged`, `Withdrawn`); `MaterialState`; `SourceError`; `evolve`.
- `crates/domain/tests/workbench_golden.rs`, `crates/domain/tests/golden/` — 확인: `workbench_material_registered*`·`material_revised*` golden. `crates/domain/tests/workbench.rs` — `version_is_unconfirmed` 표(:726–730).
- `crates/application/src/input_budget.rs`, `config/input-budget.json` — 확인: v4, `SUPPORTED_VERSION`, 절마다 `deny_unknown_fields`, 양수 검증 루프, `input_budget()` static, 테스트 `committed_budget_parses_with_fixture_values`·`invalid_budgets_are_rejected`("Version N requires the X section").
- `crates/adapters/src/extraction.rs` — 확인: `DocumentExtractor::new(&InputBudget)`의 `Semaphore` 대기형 동시 실행 선례. connector는 즉시 거절형이다.
- `crates/application/src/services/workbench.rs` — 확인: `MaterialVersionRefs`(:180), `MaterialRefs::{is_unconfirmed, unavailable, excluded, status}`(:198–252), `Fold::from_snapshot`의 material arm(:362–398), `recorded_original`(:1822), 근거 인용 거부(:1463), commit의 `changed_material` guard 분기(:3136–3149), `WorkbenchError::{NotFound, Conflict, Unavailable, Invalid}`.
- `crates/application/src/services/topic_command.rs` — 확인: `TopicCommandPorts`, `person`, `topic_command_key`, `member_snapshot`, `length_prefixed`, `invalid`. `services/observe.rs` — 확인: `observe::command`(bounded label만).
- `crates/application/src/ports/persistence.rs` — 확인: `ContentStorePort::get`, `lookup_idempotent`; `ports/determinism.rs` — `ClockPort`. `ports/acquisition.rs` — 확인: artifact import 전용, 건드리지 않음.
- `crates/adapters/src/ledger_codec.rs` — 확인: `reconstruct_event`의 `"MaterialRegistered"` serde decode(:448); `event_wire.rs`.
- `crates/wire/src/workbench.rs` — 확인: `MaterialWire`, `MaterialVersionWire`. `crates/wire/src/lib.rs` — 확인: `ChangeKind::Material`.
- `crates/web/src/workbench.rs` — 확인: S-05 자료 렌더링, 근거 미확인 제외 테스트(:3481). 응답 유실 복구 선례: `crates/web/src/agreement.rs`, `crates/web/src/artifacts/handoff.rs`.
- 테스트·e2e 선례: `crates/application/tests/workbench.rs`, `e2e/attachments.spec.ts`(미확인 근거 후보 부재 :179–182), `e2e/support.ts`(`form`, `commit`, `ready`, `probe`, `events`, `kinds`, `noLeaks`, `loseNextResponse`), `e2e/playwright.config.ts`(`workers: 1`), README `### S-02 topic workbench` input budget 문단(:1331; e2e가 `../config/input-budget.json`을 읽음).

## Tasks & Acceptance

**Execution:**

- [ ] `crates/domain/src/source.rs` — `ConnectorIssue::ConnectionNotConfigured`(태그·`describe`·canonical). connector 출처 decode 검증(raw 미러 + `serde(try_from)`, 11.1 검증기 + 저장된 `ConnectionNotConfigured` 거부, 고정 오류 문자열). `MaterialRevised.connector`/`ReviseMaterial.connector` 선택 필드, `MaterialState.connector`, `decide_revise_material`(connector 자료: 출처 없음 → `ConnectorRevision`, 검증기 실패 → `InvalidConnectorSource`, issue 있음·다른 kind/connection → `InvalidConnectorSource`; 비connector 자료에 출처 → `ChannelChanged`), `evolve` 반영. 단위 테스트: 전 9 variant 태그·문장 고정표, decode 거부 표, decide 표.
- [ ] `crates/domain/tests/workbench_golden.rs` + golden `material_revised_web.canonical.hex`(정확히 하나); 기존 golden 무변화 decode.
- [ ] 필드 추가 접점: `crates/adapters/tests/event_wire.rs` round-trip(connector 개정)과 `ledger_codec` 재구성, `legacy_identity` 테스트, PG/Turso `apply_topic_projection`·`testkit/commit_memory.rs` material arm이 새 필드를 버리지 않음 확인.
- [ ] `crates/application/src/input_budget.rs`, `config/input-budget.json` — v5에 `connector` 절, `ConnectorBudget { max_concurrent, max_concurrent_per_connection, max_concurrent_per_member, member_fetches_per_window, member_window_ms }`, fixture `4 / 2 / 1 / 60 / 60000`, 교차 검증 문장 `input budget: connector.max_concurrent_per_connection must not exceed connector.max_concurrent`(구성원도 같은 형식). 테스트: committed 값, `VALID` 갱신, "Version 5 requires the connector section", 미지 키, 키별 0, 교차 위반.
- [ ] `crates/application/src/services/connector/admission.rs`(11.1의 `services/connector.rs`를 모듈 디렉터리로 나눔) — `ConnectorAdmission::new(&ConnectorBudget)`, `admit(member, connection, now_micros) -> Result<AdmissionPermit, AdmissionRefusal>`, `AdmissionRefusal::{MemberBusy, MemberRate, Busy}`와 세 고정 문장, process-wide `connector_admission()`(`input_budget()` static 선례); 서비스 ports는 `&ConnectorAdmission`을 받아 테스트가 주입한다. 단위 테스트: 각 한도 경계, 창 만료(가짜 clock), permit drop 반납, 거절은 창에 세지 않음.
- [ ] `services/connector.rs`(11.1) — 세 fetch 경로에 admission; 새 `import_online_material_again(ports, principal, ImportAgainRequest) -> ImportAgainOutcome`(`observe::command`); `changed_material` 반응 경로를 `workbench.rs`에서 공용 helper로 추출해 기존 `ReviseMaterial`과 함께 쓴다(기존 동작 무변화).
- [ ] `crates/application/src/services/workbench.rs` — `MaterialVersionRefs.connector`, fold `malformed`, `excluded()` fail closed, `status()`가 `Result`로 `Unavailable` 전파(호출처 `sharing.rs` 포함), 미확인 버전 상세에 빈 `pre` 대신 고정 문장.
- [ ] `crates/adapters/src/connector/`(11.1 adapter) — Design Notes 대응표로 분류를 맞춤(차이는 Implementation Notes), 오류 경로에서는 본문을 읽지 않음, 오류 객체를 format·log하지 않음, `tracing` 필드는 issue 태그만. 단위 테스트: in-process 가짜로 대응표 전 행(연결 거부·끊김, TLS 포함), 심은 표지가 결과·수집 log/span에 없음.
- [ ] `crates/wire/src/connector.rs`, `workbench.rs` — `OnlineMaterialWire.can_import_again: bool`(`#[serde(default)]`), `MaterialVersionWire.online_issue: Option<String>`(`#[serde(default, skip_serializing_if = "Option::is_none")]`, 기존 키 집합 불변), `ImportOnlineMaterialAgainRequestWire { topic_id, command_id, material_id, expected_version }`(`deny_unknown_fields`), `ImportOnlineMaterialAgainWire { outcome: "imported" | "unconfirmed", version: Option<u64>, reason: Option<String>, cursor: Option<String> }`. `MaterialWire`·`OnlineMaterialWire` key 집합 단언(`crates/server/tests/*`, `crates/wire/tests`, `e2e/*`)을 전부 갱신.
- [ ] `crates/web/src/online_material.rs`, `workbench.rs` — Design Notes 문구; `Import again`은 자료 행 밖 안정 컴포넌트가 `crate::command::use_controller`로 retained request를 소유(live 갱신·Reload가 지우지 않음, 확정 `Conflict`/`Invalid`만 초기화), 응답 유실 시 `crate::command::Recovery`의 `Retry importing the online material`이 같은 요청을 재전송; 실패 이유 줄은 요청자 화면에만, Reload 시 사라짐; 버전 이력에 `Unconfirmed: {reason}`. web 단위 테스트(문구·버튼 노출 조건·retained request 보존).
- [ ] `connector-fake`(11.1) — 제어 API는 그대로 쓰고 문서 설정에 `headers`(표지 헤더)와 `body_base64`(잘못된 UTF-8)만 더한다. 연결 끊김·TLS 실패는 adapter 단위 테스트로만 다룬다.
- [ ] 테스트 — `crates/application/tests/connector_failures.rs`(Matrix 전 행; 거절마다 이벤트·content·receipt·fetch 수 불변; replay는 fetch하지 않음; `Import again` 성공·실패·권한·확인된 버전·연결 설정 삭제·Conflict; snapshot 1회; `Import again` 요청 digest의 **독립 오라클**(손으로 쓴 바이트); 소비자별 제외(근거 인용, AI 첨부·breadth-depth, client relay, 생성 산출물 입력, concept 출처, handoff 후보); 표지가 receipt·ledger payload·content store에 없음); `crates/application/src/testkit/conformance/persistence/connector_failures.rs`(memory·PG·Turso: 미확인 등록 → 실패 재시도 0 이벤트 → 성공 개정, 같은 transcript, commit fault rollback, codec 재구성, 손상 payload → `Unavailable`); `crates/server/tests/online_material_access.rs`(11.1 파일에 추가: `Import again` HTTP 인증·비구성원·unknown field, DTO key set, UUID·URL query·표지 부재).
- [ ] `e2e/connector-failures.spec.ts`(새), `e2e/playwright.config.ts`(`existing` 등록), `e2e/support.ts`(11.1의 `fakeDocument`·`fakeRemove`·`fakeHits`·`onlinePreview`·`onlineRegister`와 기존 helper 재사용; 새 helper는 `importAgain`만) — **정확히 3 tests**: (1) 장애별 미리보기 `Could not fetch: …`, hit +1, SSE `material` 0, 사설 redirect 거절·사설 대상 hit 0, `noLeaks`(본문·헤더·`Location` query 표지); (2) 503에서 `Register as unconfirmed` 응답 유실 → `Retry registering the online material` → hit 증가 1회뿐·`material` 정확히 1, S-05 `Unconfirmed: …`, 다른 구성원 화면에 없음, 확인된 온라인 대조 자료는 `Record claim` 근거 후보에 있고 미확인은 없음, 장애 지속 `Import again` → `Still unconfirmed…`·버전 불변·`material` 0, 장애 해제 후 `Import again` 응답 유실 → `Retry importing the online material` → `Imported as version 2.`·`material` 정확히 1·hit +1, 근거 후보에 `v2`; (3) 지연(`web.timeout_ms`의 2/3) 문서 미리보기 진행 중 같은 구성원의 두 번째 미리보기 → 구성원 동시 실행 거절·두 번째 대상 hit 0, 첫 미리보기 완료 뒤 두 번째 성공. 값은 `../config/input-budget.json`에서 읽는다. 구성원 빈도·연결별·전체 한도는 결정적인 application 테스트로만 검증한다(공유 e2e 계정·직렬 suite에서 창 기반 한도는 다른 spec을 흔든다). AI 첨부 부재는 11.1이 온라인 자료를 AI에 내지 않아 e2e에서는 공허하므로 application 테스트로만 고정한다.
- [ ] `README.md`(OTel 절 근처 금지, 삽입 위주) — input budget 문단에 `connector.*` 키, 11.1 온라인 절에 실패 대응표·미확인의 효과·`Import again`·admission 거절·저장하지 않는 것·한도는 서버 프로세스 단위임을 더하고 e2e 수치를 갱신.

**Acceptance Criteria:**

- Given 정책을 통과한 원본이 Matrix의 어느 장애로든 실패, when 미리보기·등록·`Register as unconfirmed`·`Import again`을 하면, then 결과는 `ConnectorIssue` 고정 문장 하나로만 설명되고 `Register as unconfirmed`만 서버가 관찰한 이유로 미확인 자료 1개를 남긴다.
- Given 미확인 connector 버전, when 근거 인용·AI 맥락 조립·생성 산출물·concept 출처·handoff 후보를 판정하면, then 그 버전은 쓰이지 않고 S-05에 '미확인'과 이유로 보이며 어떤 화면도 그것을 빈 목록이나 '없음'으로 그리지 않는다.
- Given memory·PG·Turso, when 공용 conformance를 돌리면, then 같은 transcript·원자성이고 손상된 connector 출처는 `Unavailable`이며 기존 golden은 바이트 그대로다.
- Given 심은 표지가 제공자 응답 본문·헤더·redirect query·상태 문구에 있을 때, when 모든 장애 경로를 돌리면, then 응답·DOM·ledger·content·receipt·수집한 log/span 어디에도 표지가 없다.
- e2e 목표: 11.1의 62 / 61 / 170에서 **63 spec / 62 existing / backend stack당 173 tests**(11.1 실제 수치가 다르면 +1 / +1 / +3).

## Implementation Notes

11.1(커밋 `9381ac0`, 공유 파일 hunk 정정 후)의 실제 이름에 맞춰 구현했다. 이름 차이: `ConnectorPorts`는 `content`(저장 주소 읽기)와 `admission` 필드가 늘었고, 서비스는 wire DTO를 직접 받는다(`import_online_material_again(ports, principal, ImportOnlineMaterialAgainRequestWire) -> ImportOnlineMaterialAgainWire`). `ImportOnlineMaterialAgainWire.outcome`은 문자열이 아니라 `ImportOnlineOutcomeWire::{Imported, Unconfirmed}`(snake_case 직렬화 `"imported"`/`"unconfirmed"`).

**파일(층별).** domain `source.rs`(`ConnectionNotConfigured`, 전 9종 태그·문장, `MaterialRegistered`/`MaterialRevised`의 `serde(try_from)` raw 미러 decode 검증, `MaterialRevised.connector`·`ReviseMaterial.connector`·`MaterialState.connector`, `ConnectorSource.revision`, `decide_revise_material` 규칙), golden `material_revised_web`(정확히 1개). application `input_budget.rs`(`ConnectorBudget`), `config/input-budget.json`, `services/connector/{admission,digest,normalize}.rs`, `services/connector.rs`(admission·`import_online_material_again`), `services/workbench.rs`(Fold 모순 표시 `revision_contradicts_source`, `current_connector()`, S-05 현재 출처, 공용 `commit_workbench_batch`/`WorkbenchBatch`), `testkit/{log_capture,connector_stub}.rs`, conformance `persistence/connector_failures.rs`, 테스트 `tests/connector_failures.rs`(+소비자 4개 테스트: `concept`, `client_relay_review`, `delivery`, `artifact_generated`). wire `connector.rs`·`workbench.rs`. adapters `connector/{web,fake}.rs`, `tests/{connector_web,event_wire}.rs`. web `online_material.rs`, `workbench.rs`. server `tests/online_material_access.rs`. e2e `connector-failures.spec.ts`(3 tests), `support.ts`(`importAgain`, `FakeDocument.headers/body_base64`), `playwright.config.ts`. README.

**결정(계획이 열어 둔 것).**
- **Cf 서식 문자.** 정규화는 `Cc` 외에 숨김 서식 문자를 거절한다: 양방향 제어(U+061C, U+200E/F, U+202A–202E, U+2066–2069), 보이지 않는 구분·연산자(U+200B, U+2060–2064), 본문 중간의 U+FEFF, 태그 문자(U+E0000–E007F). 결과는 `UnsupportedFormat`(미확인). ZWJ·ZWNJ(U+200D/C)는 이모지 결합·인도계·페르시아어 어절에 쓰이고 단독으로 글을 숨기지 못해 보존한다(보수적 선택, 11.1 리뷰 이월 해소).
- **미확인 버전 표지 위치.** `MaterialRevised`에는 `source_revision`이 없어 ETag 원문을 둘 곳이 없었다. `ConnectorSource.revision: Option<ContentRef>`(없으면 canonical·JSON 생략)를 더했고, 개정의 출처만 필수로 갖는다(등록의 출처는 `source_revision`을 쓰므로 `revision`이 있으면 손상). S-05의 `Original version`은 현재 버전의 표지를 보인다. 기존 golden은 바이트 불변.
- **손상 두 층.** decode 층(`try_from`: 일관성 위반·저장된 `ConnectionNotConfigured`, 개정 출처의 issue/표지 누락)과 fold 층(`revision_contradicts_source`: 연결 자료의 출처 없는 개정, 비연결 자료의 출처 있는 개정, 다른 kind/connection). 11.1의 `malformed()`가 이미 S-05·명령에서 `Unavailable`을 돌려주므로 `status()`를 `Result`로 바꾸지 않았다(모든 호출처가 `malformed()`를 먼저 검사). fallible fold 전환은 11.12 정리 후보.
- **admission.** `ConnectorAdmission`(`admit` → RAII `AdmissionPermit`)이 구성원 동시 → 구성원 빈도 → 연결·전체 순으로 즉시 거절하고, 허가된 시작만 창에 센다. permit은 fetch 구간에만 잡힌다. 프로세스 static `connector_admission()`을 서버 함수가 쓰므로 `AppState`·`main.rs`는 건드리지 않았다. 창 맵은 1024명 이상이면 만료 항목을 청소한다.
- **Import again 반응 경로.** `handle_workbench_inner` 꼬리(원인 반응·topic advance·정렬 무효화·재검토·원자 commit)를 `commit_workbench_batch(WorkbenchBatch)`로 추출해 기존 `ReviseMaterial`과 함께 쓴다(동작 불변, `result_bytes` 덮어쓰기만 추가). 현재 요청 digest는 `online-import-again-v1 ‖ topic(16) ‖ material(16) ‖ expected_version(u64 BE)`(고정 폭이라 길이 접두 불필요).
- **어댑터 분류.** 공통 표에 맞춰 2xx이나 200이 아닌 응답만 `InvalidResponse`, 그 밖의 비2xx·비redirect(4xx 기타, 300, 304 포함)는 `ProviderError`로 바꿨고, 헤더 수신 뒤 본문 읽기 오류(잘린 본문)는 `InvalidResponse`다. 깨진 응답 헤드는 reqwest가 구분해 주지 않고(오류 문자열 사용 금지) `ProviderError`로 남는다. 연결 거부·끊김·TLS 실패는 `ProviderError`(테스트 고정).
- **소비자 전수.** 근거 인용·AI 첨부·breadth-depth·공유(11.1 테스트)에 더해 concept 출처, client relay, 생성 산출물, handoff 테스트를 추가했다. 단 client relay·생성 산출물·handoff는 `TopicMembers` 범위를 먼저 요구해 등록자 전용인 온라인 자료가 깔때기 이전에 이미 빠진다(깔때기 제거만으로는 그 셋의 테스트가 실패하지 않음). 행동(미확인이 후보·입력에 없고 '없음'이 아님)만 고정했다.
- **로그·span.** 어댑터는 로그를 남기지 않고, 서비스 span은 service·command_type·topic_id·outcome만 가진다. 테스트 `LogCapture`(thread-local subscriber)가 심은 표지의 부재를 확인한다. 프로세스에 dispatcher가 하나뿐이면 tracing이 다른 스레드의 기본값으로 interest를 다시 계산해 캡처가 꺼지므로 조용한 두 번째 dispatcher를 상주시킨다.
- **conformance.** 스택 크기 때문에 `run()` 본문에 호출을 더하지 않고 `online_material` 시나리오 끝에서 `Box::pin`으로 호출한다(Turso 디버그 테스트 스택이 한계에 가까움).
- **리뷰 후 정정(위 항목보다 우선).** `MaterialRefs::status()`는 `Result`로 바뀌어 malformed면 `Unavailable`이고 공유 읽기가 이를 `SharingError::Unavailable`로 전파한다. 깨진 응답 헤드는 hyper 오류 종류(`is_parse*`, 문자열 미사용)로 분류해 `InvalidResponse`다. 소비자 테스트는 relay·생성 산출물·handoff에 TopicMembers PDF 미확인 추출 케이스를 더해 깔때기 제거 시 실패하도록 고정했다.

**e2e.** 63 spec / 62 existing / stack당 173 tests(README 기준 11.1의 62/170에서 +1/+3). 구성원 빈도·연결별·전체 한도는 application 테스트로만 검증한다.
## Plan Change Log

- 2026-11-11 구현 중 변경: `ConnectorSource.revision`(개정 출처의 버전 표지) 추가, 새 golden은 `material_revised_web` 하나. `ConnectorPorts`에 `content`·`admission` 추가. `ImportOnlineMaterialAgainWire.outcome`은 enum. Cf 결정(숨김 서식 문자 거절, ZWJ/ZWNJ 보존)을 정규화에 더함. 어댑터 상태 분류를 공통 표에 맞춤(기타 비2xx·비redirect = `ProviderError`, 잘린 본문 = `InvalidResponse`). `status()` 시그니처는 유지(위 노트). `connector-fake` 문서 명세에 `headers`·`body_base64` 추가. `commit_workbench_batch` 추출. 별도 `LogCapture` testkit.
## Review Triage Log

- 11.2 리뷰 반영(구현자): (P1) admission 창 정리를 위치와 무관하게 `retain`으로 바꿔 시계 역행 시 만료된 시작이 살아 있는 시작 뒤에 남지 않게 함(청소도 동일), 역행 회귀 테스트 2개. (P2) `MaterialRefs::status()`를 `Result`로 바꿔 malformed면 `Unavailable`, 공유 읽기는 `SharingError::Unavailable`; 받은 공유·내 공유 두 경로 회귀 테스트. (P3) 소비자(relay·생성 산출물·handoff)별 TopicMembers PDF 미확인 추출 케이스 추가, `excluded()`에서 `is_unconfirmed()`를 임시 제거하면 셋 모두 실패함을 확인 후 복원. (P4) `Value::Null` → `json!(null)`. (P5) hyper 직접 의존(`connector` feature, 선택)으로 `is_parse`·`is_parse_status`·`is_parse_too_large`를 써서 깨진 응답 헤드를 `InvalidResponse`로 분류(오류 문자열 미사용); `Cargo.lock`에 adapters 의존 한 줄. (P6) `online_material` 시나리오 호출을 `Box::pin`. (P7) 항등 단언 수정, 적대적 본문 등록 거절 테스트. (P8) 어댑터 로그 캡처에 양성 대조. (P9) Import again 버튼의 `Fetching…`은 요청 진행 중에만, 결과 미확정은 비활성만. (P10) README 문구 정정. (P11) 상태 reason phrase 표지 테스트.
- 이월(구현하지 않음): e2e 간 구성원 창 공유 모니터링, Import again 전용 Reload·권한 상실 브라우저 회귀, 연결 전용 legacy identity 테스트.

## Design Notes

**HTTP 결과 → `ConnectorIssue` 대응표**(모든 connector의 공통 의미; 문장은 11.1 `describe()`):

| 결과 | Issue |
|---|---|
| 연결·응답·본문 읽기가 `web.timeout_ms` 전체 마감 초과 | `TimedOut` |
| `Content-Length` 또는 읽은 바이트 > `web.max_bytes`, 정규화 문자 수 > `web.max_chars` | `TooLarge` |
| content-type 없음·허용 목록 밖·허용되지 않은 charset | `UnsupportedFormat` |
| 401, 403 | `AccessDenied` |
| 404, 410 | `NotFound` |
| 429 | `RateLimited` |
| 5xx, 그 밖의 비2xx·비redirect, DNS 실패, 연결 거부·끊김, TLS 실패 | `ProviderError` |
| 잘못된 UTF-8, 빈 본문, 잘린 본문, 압축 해제 실패, 깨진 헤더, redirect 수 초과 | `InvalidResponse` |
| 기록된 자료의 `connection` id가 현재 설정에 없음(application 판정, adapter 아님) | `ConnectionNotConfigured` |

401·403과 404·410을 각각 묶는 것은 권한 없는 대상에 404를 주는 제공자 때문에 정확히 나눌 수 없다는 D6에 맞춘 것이고, 엔트리 6은 두 종류를 모두 접근 상실로 다룬다. 11.1의 분류가 이 표와 다르면(예: 빈 본문·latin1) 이 표로 맞추고 차이를 적는다.

**고정 UI 문구**(11.1 문구는 그대로 쓰고 아래만 더한다): 미확인 버전 상세의 빈 `pre` 대신 `No stored copy: the import is unconfirmed.`; 버튼 `Import again`(등록자, 현재 버전 미확인일 때만), 진행 `Fetching…`(11.1과 같음), 성공 `Imported as version {n}.`, 실패 `Still unconfirmed: {reason}. Nothing was changed.`, `RecoveryWording` unknown `Outcome unknown: the import may have been recorded.`와 버튼 `Retry importing the online material`; admission 거절 `You already have an import in progress. Wait for it to finish, then try again.` / `You have started too many imports recently. Try again shortly.` / `Too many imports are running right now. Try again shortly.`; 서버 문장 `The material is not available. Reload the workbench.`, `Only the member who registered this material can import it again.`, `This material's current version is not an unconfirmed import.`, 개정 reason `Imported again after an unconfirmed import.`; `describe(ConnectionNotConfigured)` = `The connection is not configured`.

**왜 `Import again`이 `MaterialRevised`인가.** 에픽 3에서 미확인 PDF를 고치는 길이 새 버전 개정이고 엔트리 6의 채택도 `MaterialRevised`다. 같은 사실·같은 반응 경로를 쓰면 두 번째 관례가 생기지 않는다. 11.1의 `ConnectorRevision`("Online material changes only through its source")과도 맞는다: 원본에서 온 개정만 허용한다. 미확인 버전은 인용될 수 없으므로 개정이 인용 주장 재검토를 일으키지 않는다.

**왜 즉시 거절 admission인가.** 대기형(`DocumentExtractor`)은 HTTP 요청을 잡아 둔 채 `web.timeout_ms`를 다 쓸 수 있고 순서가 비결정적이다. 즉시 거절은 응답 시간을 묶고 테스트가 결정적이다. 한도는 서버 프로세스 단위이며 다중 인스턴스 합산은 하지 않는다(README에 적음). 공통 `connector` 절로 둔 것은 연결·구성원 한도가 connector별 절(`web.max_concurrent` 등)로 갈라지면 한 구성원이 웹·Git·Slack을 번갈아 써서 구성원 한도를 우회하기 때문이다.

**손상 처리 두 층.** 이벤트 단위 모순은 decode에서 막아 PG·Turso 실데이터에서도 사안 읽기가 `Unavailable`이 된다. 이벤트 사이 모순은 serde가 볼 수 없으므로 fold가 표시하고, 37곳의 `Fold::from_snapshot` 호출을 모두 fallible로 바꾸는 대신 단일 깔때기 `excluded()`를 fail closed로, 자료를 그리는 `status()`를 `Unavailable`로 만든다. fallible fold 전환은 11.12 정리 후보로 Implementation Notes에 남긴다.

## Verification

구현 후 메인 검증자가 `local://impl-rules.md`의 환경·직렬 cargo 규칙으로 실행한다: `cargo check --workspace --all-targets --features ideapot-adapters/pg,ideapot-adapters/turso`; `cargo test -p ideapot-domain --test workbench_golden --test workbench`(및 source 단위), `-p ideapot-application --lib`(input_budget·admission) `--test connector_failures --test online_material --test workbench --test persistence_conformance`, `-p ideapot-adapters --features connector,connector-fake --test connector_web --lib`, `-p ideapot-adapters --test event_wire`, `-p ideapot-wire`, `-p ideapot-server`(모든 target, `--features test-kit` 포함), `-p ideapot-web --features server`; PG·Turso persistence conformance; `cargo fmt --check`; touched crates clippy `-D warnings`(web wasm 포함); 라이선스 gate; 새 `connector-failures.spec.ts`와 `online-material`, `attachments`, `offline-records`, `sharing`, `ai-stale`, `private-revision`, `invariant-impact`, `topic-workbench`, `consensus` 회귀 및 양 backend 전체 e2e.

## USER-DECISION DEFAULTS

1. 예산 버전: 11.1 규칙과 D5대로 `config/input-budget.json`은 v5에 머물고 이 엔트리가 같은 v5에 공통 `connector` 절을 더한다(`SUPPORTED_VERSION` 5 유지). 이것은 필수 절마다 버전을 올리던 기존 관례(v3 image, v4 offline)에서 벗어난다; 대안은 v6 증가.
2. 한도는 connector별 절이 아니라 공통 `connector` 절이다(구성원이 connector를 번갈아 써서 우회하지 못하게). fixture: 프로세스 전체 동시 4, 연결별 2, 구성원별 동시 1, 구성원별 60회/60초. 파일럿 값은 DF-3 전에 정한다.
3. admission은 기다리지 않고 즉시 거절하며(쓰기 0) 미확인 자료를 만들지 않는다. 허가된 시작만 빈도 창에 센다. 한도는 서버 프로세스 단위다.
4. 미확인 등록은 11.1의 명시적 `Register as unconfirmed`로만 생기고 서버가 그때 관찰한 이유만 기록한다(원본이 회복됐으면 11.1 문장으로 거절).
5. 미리보기·`Fetched` 등록·`Import again` 실패는 아무것도 저장하지 않는다. 저장된 이유는 등록 시점 이유이고 최신 실패 이유는 요청자 화면에만 일시 표시한다.
6. 다시 가져오기는 등록자만, 현재 버전이 미확인일 때만 가능하다. 성공은 고정 reason의 `MaterialRevised` 새 버전(같은 연결), 실패는 어떤 종류든 상태 불변이다(접근 상실 기록은 엔트리 6).
7. connector 자료는 붙여넣기 개정을 받지 않는다(11.1 `ConnectorRevision` 유지); 새 버전은 원본 가져오기로만 만든다.
8. `ConnectionNotConfigured`는 기록된 자료의 연결이 설정에서 사라졌을 때만 쓰고 저장하지 않는다. 새 요청의 미설정 연결은 11.1 정책 거절과 같은 문장이다. `CredentialsMissing`은 엔트리 3이 더한다.
9. 401·403은 `AccessDenied`, 404·410은 `NotFound`, content-type·charset 불일치는 `UnsupportedFormat`, 빈 본문·redirect 수 초과는 `InvalidResponse`; 자동 재시도·`Retry-After` 대기는 없다.
10. e2e는 신규 spec 1개 3 tests로, 구성원 빈도·연결별·전체 한도와 AI 경로 제외는 application 테스트로만 검증한다.

## Auto Run Result

- status: built. 기준 revision `9381ac0`.
- 게이트: fmt, clippy(workspace, s3, extract), workspace test 2965 passed, local/s3 blob, extraction, pg_ignored, conformance(memory/Turso/PG), xtask verify, wasm build/clippy, license 통과.
- e2e: PG 173 passed, Turso 173 passed. README 기준 63 spec files / 62 `existing` / 173 tests per stack. 첫 전체 실행에서 PG의 `artifact-attention.spec.ts:74`·`topic-workbench.spec.ts:15`(90 s timeout, 문서화된 전체 실행 한정 flake)가, Turso의 `topic-workbench`·`epic-officialization.spec.ts:137`("Committed." 15 s)가 포화된 호스트에서 실패했고, 새 스택에서 전체 stage를 다시 돌려 둘 다 173 통과했다. `artifact-attention:74`는 베이스라인과 현재 트리 모두 단독·repeat 9/9 통과, 전체 실행 3회 중 2회 실패·2회 통과로 부하 의존 flake로 판단한다(원인은 `Context changed` Conflict, 11.2 코드 경로 밖).
- 새 golden 1개(`material_revised_web`), 기존 golden 6개 byte-identical. 새 이벤트 variant·migration 없음(`MaterialRevised.connector`·`ConnectorSource.revision` 선택 필드).
- 리뷰: 구현자 sonnet-5.5와 다른 gpt-6.1-sol, glm-5.3(edge/intent/blind/gap, 두 chunk). P2 5건·계약 이탈 1건 포함 11개 PATCH 반영, 보류 항목은 `deferred-work.md`.
- 환경: 사용자의 observability 작업은 커밋에서 제외했다. 공유 파일 중 README·Cargo.lock은 이 스토리 hunk만(원본 파일 기준 hunk 선택으로) 스테이징했다. 11.1 커밋(`9381ac0`)은 이전의 잘못된 hunk 적용(docker-compose·main.rs·README 위치 오류)을 바로잡아 다시 만들었다.

## Final Review (2026-11-12)

- `bmad-code-review`(gpt-6.1-sol, glm-5.3, 확정 커밋 `bb77ceb` 대상): 발견 없음. 이후 11.3 패치 라운드가 같은 코드를 바꾼 결과는 11.1·11.3 계획의 Review Triage Log에 있다.
