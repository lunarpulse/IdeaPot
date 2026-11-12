---
title: '온라인 자료 tracer: 허용된 웹 문서를 출처·제공자·수집 시각·버전과 함께 S-05에 등록'
type: 'feature'
ticket: '1'
created: '2026-11-11'
status: 'built'
baseline_revision: '5cc1b11a47b928caaf079ec3b68e86e9932f576f'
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
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/ux-ideapot-shared-context/EXPERIENCE.md'
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/architecture-ideapot-shared-context/architecture-ideapot-shared-context.md'
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/epic-inputs-and-change/story-pdf-tracer-blobstoreport-s-05-plan.md'
warnings: ['oversized']
deferred: []
---

표기: Code Map과 본문에서 "확인"으로 적은 경로·심볼은 baseline `c93931c` working tree에서 직접 읽은 실제 코드다. 이 문서가 새로 제안하는 모듈·타입·함수·필드·DTO·server fn·config 파일·compose 서비스·바이너리·UI 문구·spec(`ConnectorFetchPort`, `services/connector.rs`, `ConnectorSource`, `ConnectorIssue`, `connectors_config.rs`, `config/connectors-e2e.json`, `connector-fake`, `online-material.spec.ts` 등)은 모두 **계획 전용**이다. 에픽 11의 결정 D1–D9는 사용자가 2026-11-11 권장안으로 승인했다(`epic-connector-inputs.md` Notes). 엔트리 2–13은 이 계획의 이름을 선행 계약으로 읽는다. 착수 시 이름이 실제 코드와 다르면 실제 이름을 따르되 아래 보안·행동 계약을 보존하고 Implementation Notes에 차이를 적는다. 11.1/11.2 경계는 엔트리 2 계획자(`Plan112Failures`)에게 같은 내용으로 통지했다(Design Notes "엔트리 경계").

<intent-contract>

## Intent

**Problem:** S-05는 파일(MD·PDF·DOCX·이미지)과 오프라인 기록만 받는다. 온라인 자료를 넣으려면 구성원이 내용을 복사해 Markdown으로 올려야 하고, 그러면 원본 위치·제공자·수집 시각·버전이 사람의 자유 입력으로만 남아 CAP-2("가져온 내용은 원본·기여자·수집 시점 또는 버전과 연결")와 S-05 온라인 경로("원본 참조·제공자·수집 시점·가능한 버전")를 지키지 못한다. 서버가 URL을 가져오는 경로는 아직 없고, 생기는 순간 SSRF·권한 확대·비밀 노출 경계가 필요하다.

**Approach:** 운영자가 둔 versioned 연결 설정(`IDEAPOT_CONNECTORS_CONFIG`)의 web 연결이 허용한 origin만, 구성원이 실행하는 미리보기와 등록 요청 안에서 동기로 가져온다(D1·D3). application의 새 `ConnectorFetchPort`와 reqwest adapter가 주소 정책·redirect 재검증·형식·크기·시간 예산(`config/input-budget.json` v5 `web`)을 지키고, 등록은 `topic_command.rs` prelude로 정규화 본문을 `ContentStorePort`에, 원본 URL·버전 표지를 기존 `original_location`·`source_revision` `ContentRef`에, 연결·제공자·경계·수집 시각·버전 종류·본문 digest·실패 사유를 `MaterialRegistered`의 새 선택 필드 `connector`에 두어 등록자 전용(`MaterialAudience::Registrant`)으로 기록한다. 가져오기 실패는 '미확인: 이유' 자료로만 남는다(D5). 검증은 test-kit 가짜 서버 `connector-fake`만 쓴다(D9).

## Boundaries & Constraints

**Always:**

- **접근 경계(D4).** 온라인 자료는 항상 `MaterialAudience::Registrant`로 시작한다(요청에 audience 입력 없음). 이 엔트리에서는 S-04 공유가 열리지 않는다: `MaterialWire.can_share = false`, `services/sharing.rs` 선택 경로는 connector 자료를 고정 문장 `Online material cannot be shared yet.`의 `Invalid`로 거절한다(공유·원본 경계 미리보기는 11.5). AI 입력에서도 빠진다: 새 `MaterialRefs::ai_excluded()`(= `excluded()` ∨ connector 출처) 를 `ai_session.rs`의 자료 선택(현재 `material.excluded()` → `Denied`)과 `breadth_depth.rs`의 자료 후보(현재 `material.excluded()` → skip)에 쓰고, 착수 시 `grep "fold.materials"`로 다른 AI 입력 지점을 다시 확인해 같은 판정을 쓴다(데이터 처리 결정 opt-in과 일부 관점 누락 표시는 11.5). 등록자가 자기 주장 근거로 인용하는 기존 동작은 유지한다(미확인이면 기존 `excluded()`로 인용 불가). 출처 폐쇄형 외부 전달은 공통 가시 자료만 쓰므로 등록자 전용 자료와 그것을 인용한 항목은 이미 후보가 아니다(변경 없음, 테스트로 고정).
- **SSRF 방어(adapter와 application 이중).** (1) application의 순수 주소 검사가 요청 주소를 정규화하고(trim 전 제어문자 거절, 절대 http/https URL, userinfo·query 거절, fragment 제거, 기본 port 정규화) 그 연결의 허용 origin(scheme+host+port 정확 일치)이 아니면 네트워크 없이 거절한다. (2) adapter는 proxy 미사용(`no_proxy`), 쿠키·인증 헤더·압축 해제 없음(`Accept-Encoding: identity`, `Content-Encoding`이 identity가 아니면 `InvalidResponse`), 자동 redirect 끔(`redirect::Policy::none()`)으로 hop마다 같은 주소 검사를 다시 하고 `web.max_redirects`를 넘으면 `InvalidResponse`. (3) 이름 해석은 adapter의 guard resolver가 하며 해석된 **모든** 주소가 그 연결의 네트워크 정책을 통과할 때만 그 주소들로만 연결한다(하나라도 막히면 전체 거절, DNS rebinding 방지; IP literal host도 같은 표로 검사). 주소 정책 표는 Design Notes. (4) 허용 목록 밖·막힌 주소로 해석·허용 밖 redirect는 모두 같은 문장 `This address is not among the allowed online sources.`이고 쓰기 0이며 '미확인'으로 등록할 수 없다(정책 거절은 원본 실패가 아니다).
- **형식·예산(D5).** `Content-Type`은 `text/markdown`·`text/plain`(charset 없음·`utf-8`·`us-ascii`)만 받는다. `web.max_bytes`는 `Content-Length` 선검사와 chunk 누적 상한으로, `web.max_chars`·UTF-8·제어문자(`\t`·`\n` 외 C0)·빈 본문은 application 정규화(BOM 제거, CRLF/CR→LF)에서, `web.timeout_ms`는 redirect와 본문 읽기를 포함한 가져오기 전체에 `tokio::time::timeout`으로 적용한다. 응답 원본 바이트는 보존하지 않고 정규화 본문만 저장한다(에픽 deferred 문구와 일치).
- **미확인(D5).** 원본 실패는 닫힌 `ConnectorIssue`(Design Notes의 8개 값과 고정 문장)다. 미리보기 실패는 이유만 보여 주고 아무것도 쓰지 않는다. 구성원이 명시적으로 `Register as unconfirmed`를 고르면 등록 시점에 다시 가져와 실패할 때만 '미확인' 자료(본문 빈 문자열, `issue` = 등록 시점의 실제 사유, `source_revision`·`body_sha256`·`version`·`format` 없음)를 남기고, 그 사이 성공하면 `The document can be fetched now. Preview it again before registering.`로 거절한다. 미확인 자료는 `version_is_unconfirmed`로 근거·AI·공유 파생 입력에서 빠지며 어디서도 '없음'이나 빈 근거로 보이지 않는다.
- **등록 명령 순서**(`services/topic_command.rs` 규약, 인가가 replay보다 먼저): `person`(`Only a person can register online material.`) → 원문 입력 검증(제어문자는 trim 전, `ideapot_wire::client_relay::client_text_has_controls`) → 요청 digest(Design Notes 배치)와 `topic_command_key(principal, "RegisterOnlineMaterial", topic, command_id)` → `member_snapshot`(비구성원·없는 사안 같은 `not found`) → `lookup_idempotent` replay(다시 가져오지 않음) → 연결 조회·주소 검사 → 가져오기 → 정규화·digest → 기대값 비교(`Fetched{sha256}`는 같은 digest일 때만, 다르면 `The document changed since your preview. Preview it again.`, 실패면 `The document could not be fetched again: {reason}. Preview it again.`) → domain `source::decide` → 원자 commit(`topic_guard: None`, expected `{topic: snapshot.access.facts.version, material: 0}`, content writes 성공 5개·미확인 4개, 이벤트 1개, receipt). 사안 stream이 가져오는 동안 바뀌면(구성원 제거 포함) `Conflict`이고 쓰기 0이다. 미리보기는 기록이 없는 읽기이며 `AccessService::topic_access` 가벼운 판정 하나 뒤에만 가져온다(full snapshot 없음).
- **이벤트 인코딩.** 새 `DomainEvent` 변형 없이 `MaterialRegistered`에 `#[serde(default, skip_serializing_if = "Option::is_none")] pub connector: Option<ConnectorSource>`를 더하고 canonical에서 `enc.field("connector", ..)`(None은 키 생략)로 기존 이벤트 바이트·기존 golden 다섯 개를 그대로 둔다. 새 golden은 정확히 두 개(성공·미확인)다. 문자열 본문은 `ContentRef`만(AD-4). domain의 한 검증기(`ConnectorSource` 일관성)가 `decide`와 모든 읽기에 공통이며, 영구 저장된 connector 출처가 그 검증에 실패하면 S-05 읽기·자료 상세·그 자료를 읽는 명령은 `Unavailable`이다(건너뛰지 않음).
- **비노출.** 주소·연결 이름·응답 상태·헤더·본문을 로그·span 속성·오류 문장에 넣지 않는다(`observe::command`의 기존 command type·topic 속성만). 제공자 오류 본문·응답 헤더는 저장하지 않는다. 미리보기·영수증·S-05 DTO에 구성원 UUID가 없다(영수증의 `material_id`는 등록자 자신의 자료 id로 기존 `WorkbenchResultWire.target_id` 선례).
- **웹 명령.** 등록은 응답 유실 가능 명령이다: 워크벤치 페이지 수준의 안정 컴포넌트가 `crate::command::use_controller`로 정확한 retained request(같은 `command_id`·연결·주소·제목·기대값)를 소유하고, `<details>` 폼·live 갱신·Reload가 지우지 않으며, 폼 밖 `crate::command::Recovery`의 `Retry registering the online material`이 같은 요청을 보낸다. 확정 `Conflict`·`Invalid`만 identity를 초기화한다. 미리보기 결과도 같은 안정 컴포넌트가 가지며 연결·주소를 바꾸면 버린다.
- **compose·문서.** `docker-compose.yml`·`README.md`·`Cargo.lock`에는 사용자의 커밋 전 관측 변경이 있다: 새 줄을 삽입만 하고 기존 줄을 다시 쓰거나 정렬하지 않으며 사용자 hunk(app의 OTEL 주석, lgtm 블록, README OTel 절) 근처를 건드리지 않는다. 구현자는 stage·commit하지 않는다.

**Never:** 자격 증명·인증 헤더·secret 파일(11.3), 사안별 범위 허용(11.4), S-04 공유와 AI 맥락 opt-in·일부 관점 누락 표시(11.5), 새로고침·변경 관찰·접근 회복(11.6), Git·Slack·Teams(11.7–11.10), attention·새 `ChangeKind`(11.11), 동시 가져오기 수·구성원별 빈도 예산(11.2), 예약·백그라운드 동기화, CLI 등록 경로, `text/html`·PDF 등 다른 형식, 문서 일부 선택, query string 주소, IP literal origin 설정, `Last-Modified` 버전 표지, 내부 CA·클라이언트 인증서, 실제 외부 네트워크를 쓰는 CI·e2e, 응답 원본 바이트 보존, 미리보기의 영구 기록, 다른 채널로의 개정(`Register new version`) 허용. `serde_json::Value`, 새 `#[allow(clippy::...)]`, 기존 golden `.hex` 변경, `std::fs`·`std::time` 직접 사용(clippy.toml), 사용자 변경 파일의 재포맷·stage를 금지한다.

## I/O & Edge-Case Matrix

| 상황 | 입력 / 상태 | 결과 | 오류 처리 |
|---|---|---|---|
| 미리보기 성공 | 구성원, 연결 `fake-docs`, `http://connector-fake:8090/docs/tracer.md`(ETag `"tracer-v1"`) | 원천·경계·주소·수집 시각·`Version: ETag "tracer-v1"`·SHA-256·형식·크기·저장될 내용·본문 | 이벤트·content·receipt 0, 가짜 서버 hit 1 |
| 등록 성공 | 같은 주소, 제목, `Fetched{sha256}` 일치 | `MaterialRegistered` 1(`connector` Web, `issue` None, Registrant), content 5, receipt 1; 등록자 S-05에 `Channel: Online material` | 다른 구성원·비구성원 응답·DOM·SSE에 없음 |
| ETag 없음 | `text/plain`, ETag 헤더 없음 | `version` ContentDigest, `source_revision` = `sha256:<hex>` | — |
| 미리보기 후 변경 | 제어 API로 본문 변경 후 등록 | 쓰기 0 | `The document changed since your preview. Preview it again.` |
| 정책 거절 | 허용 밖 origin, `fake-public`(public 정책)이 사설 IP로 해석, 허용 밖·`169.254.169.254`로 redirect, `ftp:`·`file:` | 미리보기·등록 모두 쓰기 0, redirect 대상 hit 0 | 모두 `This address is not among the allowed online sources.` |
| 입력 오류 | 빈 주소, trim 전 제어문자, 2048자 초과, 상대 URL, userinfo, query, 빈 제목 | 포트 호출 0, 쓰기 0 | Design Notes의 각 고정 문장 |
| 원본 실패 | 403·404·429·5xx·지연>timeout·`web.max_bytes` 초과·`text/html`·latin1·잘못된 UTF-8·빈 본문·redirect 초과 | 미리보기 `Could not fetch: {reason}.`와 `Register as unconfirmed`; 쓰기 0 | 고정 사유 문장, 제공자 본문·헤더 비노출 |
| 미확인 등록 | 실패 미리보기 뒤 `Register as unconfirmed` | `MaterialRegistered`(`issue` = 등록 시점 사유, 본문 ""), content 4; S-05 `Unconfirmed: {reason}`; 근거·AI 후보에 없음 | 그 사이 성공하면 `The document can be fetched now. Preview it again before registering.`, 쓰기 0 |
| 재시도 | 같은 command id·같은 요청 / 다른 요청 | 인가 뒤 같은 영수증, 추가 가져오기 0 / `Conflict` | 제거된 구성원의 replay는 `not found` |
| 권한 | 비인증·비구성원·없는 사안 | 같은 `not found`, 가져오기 0(가짜 hit 0) | — |
| 경합 | 가져오는 동안 사안 stream 진행(구성원 제거 등) | `Conflict`, 쓰기 0 | UI 확정 Conflict 문장 |
| 응답 유실 | commit 후 응답 유실, live 갱신·Reload 뒤 Retry | 같은 요청 바이트, 자료 1개 | — |
| 손상 저장 | 저장된 `connector`가 attachment·offline·TopicMembers와 함께, 성공인데 digest 없음 등 | S-05 읽기·상세 `Unavailable` | 건너뛰거나 '없음'으로 보이지 않음 |
| 연결 설정 없음 | `IDEAPOT_CONNECTORS_CONFIG` 미설정, 또는 설정에 없는 연결 id | 원천 목록 빈 배열, UI `No online sources are configured for this deployment.` | 빈 연결은 `Choose an online source.`, 설정에 없는 연결 id는 정책 거절 문장; 둘 다 포트 호출 0 |
| 파생 경계 | 온라인 자료 공유·AI 선택·`Register new version` | `Online material cannot be shared yet.` / `Denied` / 개정 불가(`can_revise` false, domain 거절) | 등록자의 근거 인용은 기존 규칙 |
| 기존 자료 | 기존 golden·이전 JSON | 바이트·decode 불변(`connector` None) | — |

</intent-contract>

## Code Map

- `crates/domain/src/source.rs` — 확인: `MaterialRegistered{schema_version, material_id, topic_id, title, body, original_location, source_revision, authored_at_micros, audience, registered_by, attachment(skip_if_none), offline(skip_if_none)}`, 수동 `CanonicalEncode`(알파벳 순 `enc.field`), `RegisterMaterial`, `MaterialState`, `SourceError`, `decide`, `evolve`, `decide_revise_material`, `version_is_unconfirmed(attachment, offline)`, `ExtractionIssue::describe` 선례, `MaterialAudience::Registrant`.
- `crates/kernel/src/canonical.rs` — 확인: `Option::None`은 `is_absent`로 키 생략. `crates/kernel/src/blob.rs` — 확인: `ContentDigest`(소문자 hex canonical).
- `crates/domain/tests/workbench_golden.rs` — 확인: `workbench_material_registered{,_pdf,_docx,_image,_offline}` 다섯 golden. `crates/domain/tests/{workbench,context_change}.rs` — 확인: `MaterialRegistered {` 리터럴(새 필드로 컴파일 오류가 나는 곳).
- `crates/application/src/services/topic_command.rs` — 확인: `TopicCommandPorts`, `person`, `raw_line`, `length_prefixed`, `topic_command_key`, `member_snapshot`. `services/workbench.rs` — 확인: `WorkbenchError`, `MaterialVersionRefs`, `MaterialRefs::{is_unconfirmed, unavailable, excluded, status}`, `MaterialStatus.channel`, `TopicWorkbenchService::{read, read_reflected, material, material_reflected}`, `handle_workbench`의 `RegisterMaterial` 경로(commit 모양 선례, 약 2159–2291행)와 `can_share`/`can_revise`(약 672–677행), `request_digest`.
- `crates/application/src/services/{ai_session.rs(약 1030행), breadth_depth.rs(약 391행), sharing.rs(약 255행 select), access.rs, context_assembler.rs}` — 확인: AI 자료 선택과 공유 선택 지점.
- `crates/application/src/input_budget.rs` + `config/input-budget.json` — 확인: v4, `SUPPORTED_VERSION`, `deny_unknown_fields`, 양수 검사 표. `attachment_lifecycle.rs` — 확인: env로 대체 파일을 읽는 선례(단 `#[allow]`를 쓰므로 이 엔트리는 따르지 않고 composition root에서 `tokio::fs`로 읽는다).
- `crates/application/src/ports/acquisition.rs` — 확인: artifact import 전용 `AcquisitionPort`, 낡은 "Epic 4" 주석. connector는 이를 확장하지 않는다.
- `crates/application/src/{lib.rs, ports/mod.rs, testkit/mod.rs, testkit/conformance/persistence.rs}` — 확인: re-export와 conformance 등록 지점.
- `crates/adapters/Cargo.toml` — 확인: `reqwest 0.12`(`json`, `rustls-tls`, default-features off, `llm` feature 전용), `tokio` optional. `crates/adapters/src/llm.rs` — 확인: `reqwest::Client::builder` 선례.
- `crates/server/src/main.rs` — 확인: composition root, `AppState{..}` 생성(약 261–283행), `ideapot_application::input_budget::input_budget()` 사용. `crates/web/src/app_state.rs` — 확인: `AppState`(필드 `extraction` 선례); `init_app_state(AppState {` 리터럴이 있는 파일은 `main.rs`와 `crates/server/tests/*_access.rs` 등 35개.
- `crates/web/src/workbench.rs` — 확인: `MATERIAL_INPUT`/`FILE_INPUT`/`OFFLINE_INPUT` radio fieldset(약 2311–2343행), `material_input`, `renders_field`, `MaterialRecord`(Channel·Original location·Original version 줄), `citable`, 워크벤치 섹션 루프(약 462–465행, `crate::execution::Executions` 형제 위치). `crates/web/src/command.rs` — 확인: `use_controller`, `Controller`, `Recovery`, `RecoveryWording`, `Failure`.
- `crates/wire/src/workbench.rs` — 확인: `MaterialWire`(`channel`, `original_location`, `source_revision`, `unconfirmed`, `excluded`, `can_share`, `can_revise`), `WorkbenchResultWire{target_id, cursor}`. `crates/wire/src/client_relay.rs` — 확인: `client_text_has_controls`.
- `docker-compose.yml` — 확인: `rustfs-init`의 `build: &rustfs-init-build`(test-kit-runtime), `app-e2e`(volumes 없음), `app-e2e-turso`, `playwright`·`playwright-turso`(`./config:/config:ro` 마운트), 사용자 hunk는 약 55–61행과 335–343행. `Dockerfile` — 확인: `test-kit-builder`가 `--features "test-kit"`로 `ideapot-server`를 빌드, `test-kit-runtime` COPY 목록.
- `e2e/support.ts` — 확인: `form`, `commit`, `ready`, `signIn`, `noLeaks`, `probe`, `events`, `kinds`, `run`, `replay`, `workbench`, `register`, `reloadReflected`, `settledTopicText`. `e2e/playwright.config.ts` — 확인: `testMatch` 목록과 `existing`/`sharing-defaults` 프로젝트. `e2e/fixtures/` — 확인: `tracer.json` 등.
- `README.md` — 확인: `### S-02 topic workbench`(S-05 입력·예산 설명, 약 1331행 "`version` 4"), e2e 단락(약 964행 "61 spec files and 166 tests", 약 1021행 "60 baseline specifications"). `_bmad-output/.../deferred-work.md` — 확인: 끝의 "Deferred from: epic-connector-inputs inception" 절.

## Tasks & Acceptance

**Execution:**

- [ ] `crates/domain/src/source.rs` — 새 타입(계획 전용): `ConnectorKind::Web`; `SourceBoundary::{PublicWeb, ConnectionInternal}`; `ConnectorVersion::{ETag, ContentDigest}`; `OnlineFormat::{Markdown, PlainText}`; `ConnectorIssue::{TimedOut, TooLarge, UnsupportedFormat, AccessDenied, NotFound, ProviderError, RateLimited, InvalidResponse}`과 `describe()`(Design Notes 문장); `ConnectorSource { kind, connection: String, provider: ContentRef, boundary, collected_at_micros: i64, version: Option<ConnectorVersion>, format: Option<OnlineFormat>, body_sha256: Option<ContentDigest>, #[serde(default, skip_serializing_if)] issue: Option<ConnectorIssue> }`, 모두 수동 `CanonicalEncode`(enum tag, 필드 알파벳 순). `MaterialRegistered.connector`(skip_if_none, canonical `"connector"`를 `"body"` 다음에), `RegisterMaterial.connector`. 공통 검증기 `MaterialRegistered::connector_is_consistent()`: connector가 있으면 attachment·offline 없음, audience Registrant, `original_location` 있음, `authored_at_micros` 없음, connection은 `[a-z0-9-]{1,40}`(양끝 `-` 금지), `provider.version ≥ 1`, `collected_at_micros > 0`, `issue` None ⇔ `body_sha256`·`version`·`format`·`source_revision` 모두 있음, `issue` Some ⇔ 넷 모두 없음; `decide`는 실패 시 새 `SourceError::InvalidConnectorSource`. `decide_revise_material`은 connector 자료를 새 `SourceError::ConnectorRevision`(`Online material changes only through its source`)으로 거절. `version_is_unconfirmed(attachment, offline, connector)`로 세 번째 인자를 더하고 `connector.issue.is_some()`이면 true; `MaterialRegistered::is_unconfirmed` 갱신. `crates/application/src/lib.rs` re-export.
- [ ] Domain 테스트 — `crates/domain/tests/workbench_golden.rs`에 두 사례와 새 파일 `golden/workbench_material_registered_web.canonical.hex`, `golden/workbench_material_registered_web_unconfirmed.canonical.hex`(정확히 두 개, 기존 hex 무변경); 기존 golden 이벤트의 serde JSON에 `"connector"` 키가 없고 `connector` 없는 이전 JSON이 `None`으로 decode됨을 고정. `crates/domain/tests/workbench.rs`에 검증기 표 전체(각 위반이 `InvalidConnectorSource`), 개정 거절, `version_is_unconfirmed` 표. 기존 `MaterialRegistered {`/`RegisterMaterial {` 리터럴은 `connector: None`만 더한다.
- [ ] **영속 필드 체크리스트**(새 `DomainEvent` 변형 없음; 새 영속 필드·enum): domain canonical·golden; `crates/adapters/tests/event_wire.rs`에 connector 성공·미확인 `MaterialRegistered` round-trip과 `ledger_codec` 재구성 동일성; PG/Turso `topic_store` 귀속은 기존 `MaterialRegistered` arm 그대로(테스트로 확인); `testkit/commit_memory.rs`의 `belongs`도 기존 arm; `cargo check --workspace --all-targets --features ideapot-adapters/pg,ideapot-adapters/turso`가 찾는 모든 struct literal(`MaterialRegistered`, `RegisterMaterial`, `MaterialVersionRefs`, `MaterialWire`, `AppState`) 갱신; 알림 판정은 기존 `MaterialRegistered` 경로(등록자 전용은 등록자만)를 그대로 쓰고 `crates/server/src/sse/tests.rs`에 connector 자료가 다른 구성원에게 가지 않음을 더한다.
- [ ] `config/input-budget.json`, `crates/application/src/input_budget.rs` — `version` 5, `"web": { "max_bytes": 1048576, "max_chars": 200000, "timeout_ms": 3000, "max_redirects": 3 }`, `WebBudget`(`deny_unknown_fields`), `SUPPORTED_VERSION = 5`, 양수 검사 표와 단위 테스트 `VALID` 갱신. 이후 엔트리는 v5 안에 자기 절을 더한다(D5).
- [ ] `crates/application/src/connectors_config.rs`(새, 순수, I/O 없음) — `ConnectorsConfig::parse(&str)`: `{version: 1, basis, connections: [{id, kind: "web", label, boundary: "public_web"|"connection_internal", network: "public"|"private", origins: [..]}]}`, `deny_unknown_fields`, id 유일·slug, label 1–80자·제어문자 없음, origin은 http/https·도메인 이름 host(IP literal 거절)·경로 `/`만·userinfo/query/fragment 없음·연결당 1–32개, 연결 0–32개. `ConnectorsConfig::empty()`. 주소 검사 `check_address(connection, raw) -> Result<CheckedAddress { normalized, origin }, AddressProblem>`(Intent의 규칙과 Design Notes 문장; `url` crate를 workspace 의존성으로 추가). 단위 테스트: parse 표, 정규화(`:443` 제거, `..` 정규화, fragment 제거, IDN punycode, 끝 점 host 불일치), 거절 표.
- [ ] `crates/application/src/ports/connector.rs`(새), `ports/mod.rs` — `ConnectorFetchPort: Send + Sync { fn config(&self) -> &ConnectorsConfig; async fn fetch_web(&self, request: WebFetchRequest<'_>) -> WebFetchOutcome }`; `WebFetchRequest { connection: &WebConnection, address: &CheckedAddress, budget: &WebBudget }`; `WebFetchOutcome::{Fetched(FetchedBody { final_address (query 제거), format: OnlineFormat, bytes: Vec<u8>, etag: Option<String> }), Failed(ConnectorIssue), Refused}`(문자열 오류 없음). `testkit/connector_stub.rs`(새): 주소별 스크립트 결과와 호출 수(오라클). `crates/application/src/ports/acquisition.rs` 모듈 주석의 git/URL "Epic 4" 문장을 "artifact import 전용; 외부 원본은 `ConnectorFetchPort`"로 고친다.
- [ ] `crates/application/src/services/connector.rs`(새, 필요 시 `connector/{normalize,digest}.rs`), `services/mod.rs`, `lib.rs` — `ConnectorPorts { commit, reads, access, content, fetch, ids, clock }`; `online_sources(ports, principal, topic) -> Vec<OnlineSource { connection, label, boundary, origins }>`(가벼운 topic 접근 판정); `preview_online_material(ports, principal, PreviewOnlineMaterial { topic_id, connection, address }) -> OnlinePreview::{Fetched{..}, Unconfirmed{..}}`; `register_online_material(ports, principal, RegisterOnlineMaterial { topic_id, command_id, connection, address, title, expectation: OnlineExpectation::{Fetched{sha256: ContentDigest}, Unconfirmed} }) -> OnlineMaterialReceipt { material_id, cursor }`; 셋 다 `observe::command`. 정규화 `normalize_web_text(bytes, budget) -> Result<String, ConnectorIssue>`(UTF-8, BOM, 줄바꿈, 제어문자, 빈 본문, `max_chars`), digest = 정규화 본문 UTF-8 바이트의 SHA-256, `source_revision` 본문 = ETag 원문(검증: 인쇄 가능 ASCII 1–256자, 아니면 무시하고 ContentDigest) 또는 `sha256:<hex>`, provider 본문 = 연결 label. 명령 순서·commit 모양은 Always. `TopicWorkbenchService` 읽기에서 connector 자료의 `MaterialWire.online`·`channel = "Online material"`·`can_share = false`·`can_revise = false`, 검증기 실패 시 `Unavailable`; `MaterialRefs::ai_excluded()`와 `ai_session.rs`·`breadth_depth.rs` 적용; `sharing.rs` 거절; `MaterialVersionRefs`에 version 1의 connector.
- [ ] 응용 테스트 — `crates/application/tests/online_material.rs`(새): Matrix 전체를 stub으로(거절마다 이벤트·content·receipt 수 불변과 stub 호출 수, 비구성원·없는 사안 호출 0, replay 호출 0, 제거 뒤 replay `not found`, 같은 key 다른 요청 `Conflict`, 가져오는 동안 사안 stream 진행 주입 → `Conflict`, 이벤트의 `body_sha256`을 `ideapot_kernel::sha2`로 따로 계산한 값과 비교, content 본문 정확 일치, 다른 구성원 읽기에 없음·UUID 없음, 공유 거절·AI 선택 `Denied`·breadth 후보 제외·개정 거절, 손상 저장 `Unavailable`). `services/connector/digest.rs` 단위 테스트: 손으로 쓴 길이 접두 바이트 배치(독립 오라클)와 일치, 필드 하나씩 바꾸면 digest가 바뀜.
- [ ] Conformance — `crates/application/src/testkit/conformance/persistence/online_material.rs`(새, `persistence.rs`에 등록, memory·PG·Turso): 두 실제 principal·사안 seed → 실제 `register_online_material`(stub 성공) → 이벤트 1·content 5·receipt 1과 ledger 재구성 동일 → replay 동일 → 미확인 등록(content 4) → commit fault 단계별 rollback(content·event·receipt 전부 없음) → 다른 사안 불변 → 직접 `CommitBatch`로 넣은 손상 connector 이벤트에서 워크벤치 읽기 `Unavailable`.
- [ ] `crates/adapters/Cargo.toml`, `crates/adapters/src/connector/{mod.rs, web.rs, address.rs, fake.rs}`(새), `lib.rs` — feature `connector = ["dep:reqwest", "dep:tokio", "tokio/time", "tokio/net"]`, `connector-fake = ["connector", "dep:axum", "tokio/macros"]`(axum optional workspace 의존성; 운영 빌드에 켜지 않음). `WebFetcher::new(config, budget)`: `reqwest::Client::builder().no_proxy().redirect(Policy::none()).dns_resolver(guard)`, connect·전체 timeout, `User-Agent: IdeaPot-connector/1`, `Accept: text/markdown, text/plain;q=0.9`, `Accept-Encoding: identity`; hop 루프(주소 검사 재사용, IP literal 검사, 상태 매핑: 200 성공, 301/302/303/307/308 redirect, 401/403 AccessDenied, 404/410 NotFound, 429 RateLimited, 5xx·연결/TLS/DNS 실패 ProviderError, 나머지 InvalidResponse), `Content-Length`·누적 상한, `Response::chunk()` 스트리밍. `address.rs`: Design Notes의 주소 표와 `GuardResolver`(tokio `lookup_host`, 하나라도 막히면 거절, 표지 오류 타입으로 `Refused` 구분). `fake.rs`: 가짜 원천 router(문서 포트·제어 포트, Design Notes 계약), `WebFetcher::for_loopback_fixture`·`with_fixture_resolver`(이 feature에서만, 테스트용). 로그·span 없음.
- [ ] Adapter 테스트 — `crates/adapters/src/connector/address.rs` 단위(IPv4·IPv6·mapped·NAT64·metadata 표, 두 정책), `crates/adapters/tests/connector_web.rs`(새, `required-features = ["connector", "connector-fake"]`; `e2e/fixtures/connector-web.json`을 `include_str!`로 같은 fixture 사용): ETag 성공·ETag 없음·허용 안 redirect·허용 밖 redirect(대상 리스너 hit 0)·redirect 초과·`169.254.169.254` redirect(연결 시도 없음)·`Content-Length` 초과(본문 미수신)·chunked 초과·지연·403/404/429/500·`text/html`·latin1 charset·gzip `Content-Encoding`·fixture resolver의 `[10.0.0.1, 127.0.0.1]` 혼합 해석 거절(연결 시도 0).
- [ ] `crates/server/Cargo.toml`, `crates/server/src/main.rs`, `crates/server/src/bin/connector_fake.rs`(새) — `ideapot-adapters` feature 목록에 `connector`, `test-kit`에 `ideapot-adapters/connector-fake`; `[[bin]] name = "ideapot-connector-fake"`, `required-features = ["test-kit"]`(문서 `0.0.0.0:8090`, 제어 `0.0.0.0:8091`, `CONNECTOR_FAKE_FIXTURE` 파일을 `tokio::fs`로 읽음). main은 `IDEAPOT_CONNECTORS_CONFIG`가 비어 있지 않으면 `tokio::fs::read_to_string` 후 `ConnectorsConfig::parse`(실패 시 파일 내용 없이 시작 중단), 아니면 `empty()`; `WebFetcher`를 `AppState.connector`로 넘긴다. `crates/web/src/app_state.rs`에 `pub connector: Option<Arc<dyn ConnectorFetchPort>>`, 모든 `AppState {` 리터럴에 `connector: None`.
- [ ] `crates/wire/src/connector.rs`(새), `crates/wire/src/workbench.rs`, `crates/wire/src/lib.rs` — `OnlineSourcesWire { sources: Vec<OnlineSourceWire { connection, label, boundary, origins }> }`; `OnlineMaterialPreviewRequestWire { topic_id, connection, address }`; `OnlineMaterialPreviewWire::{Fetched { address, final_address: Option<String>, source, boundary, collected_at_micros, version_kind, version, sha256, format, size_bytes, chars, body }, Unconfirmed { address, source, boundary, collected_at_micros, reason }}`; `OnlineMaterialRegisterWire { topic_id, command_id, connection, address, title, expectation: OnlineExpectationWire::{Fetched { sha256 }, Unconfirmed} }`; `OnlineMaterialReceiptWire { material_id, cursor }`. 요청은 `deny_unknown_fields`. `MaterialWire.online: Option<OnlineMaterialWire { source, boundary, collected_at_micros, version_kind: Option<String>, sha256: Option<String>, issue: Option<String> }>`(`#[serde(default, skip_serializing_if = "Option::is_none")]`, 기존 자료 JSON 키 집합 불변). 착수 시 `MaterialWire`·`TopicWorkbenchWire` key-set 단언을 `crates/server/tests/*`, `crates/wire/tests`, `e2e/*`에서 grep해 필요한 것만 갱신.
- [ ] `crates/web/src/online_material.rs`(새), `crates/web/src/lib.rs`, `crates/web/src/workbench.rs` — server fn `online_sources(topic_id)`, `preview_online_material(request)`, `register_online_material(request)`(인증 → application 호출, 오류 매핑은 기존 workbench 선례: `NotFound` → `not found`). `MATERIAL_INPUT` fieldset에 세 번째 radio `ONLINE_INPUT = "Online material"`; 선택했을 때만 원천 목록을 읽는다(페이지 로드 시 새 Loading 문구 없음). 안정 컴포넌트 `OnlineMaterialCommands`(워크벤치 섹션 루프의 `Executions` 형제, `key: "online-material-{topic_id}"`)가 controller와 미리보기 상태를 소유하고 context로 폼에 준다; 폼 밖 `Recovery`. `MaterialRecord`에 `role="group" aria-label="Online source"` 블록과 미확인 줄, `Stored copy` 표시(본문은 `pre`, Markdown 렌더 안 함). 웹 단위 테스트: 클라이언트 검사 문장 = 서버 문장, 요청이 미리보기의 sha로 만들어짐, Reload·live가 retained request를 지우지 않음, 확정 Conflict만 초기화, SSR로 S-05 문구, `renders_field`/`material_input`에 새 입력.
- [ ] `crates/server/tests/online_material_access.rs`(새) — 비인증·비구성원·없는 사안의 같은 `not found`와 stub 호출 0, unknown field 거절, 미리보기(두 변형)·영수증·`OnlineSourcesWire` 정확한 key set과 UUID 부재(영수증 `material_id` 제외), 정책 거절 세 경우의 같은 오류 문장, 제거 뒤 replay `not found`, 다른 구성원 워크벤치 JSON에 온라인 자료 없음. 이어서 `ideapot-server`의 모든 test target을 돌린다(key-set 교훈).
- [ ] `config/connectors-e2e.json`(새, 비밀 없음), `e2e/fixtures/connector-web.json`(새), `docker-compose.yml`, `Dockerfile` — Design Notes의 config·fixture. compose: `rustfs-turso-init` 블록 뒤(164행 다음)에 `connector-fake` 서비스 블록을 **삽입**; `app-e2e`에 env `IDEAPOT_CONNECTORS_CONFIG: /config/connectors-e2e.json`, 새 `volumes: [./config:/config:ro]`, `depends_on.connector-fake: {condition: service_started}`를 삽입; `app-e2e-turso`에 같은 env 줄·volume 줄·depends_on 항목을 삽입. 다른 줄은 바꾸지 않는다. Dockerfile `test-kit-runtime`에 `COPY --from=test-kit-builder /src/target-test-kit/release/ideapot-connector-fake /app/connector-fake` 한 줄.
- [ ] `e2e/online-material.spec.ts`(새), `e2e/playwright.config.ts`(`testMatch`에 등록, `existing` 프로젝트), `e2e/support.ts`(새 helper `fakeDocument`, `fakeRemove`, `fakeHits`, `onlinePreview`, `onlineRegister`만; 제어 URL은 `process.env.CONNECTOR_FAKE_CONTROL_URL ?? "http://connector-fake:8091"`; 기존 helper 재사용) — **정확히 4 tests**: (1) owner·observer·비구성원: 테스트별 고유 경로 문서를 미리보기 → 경계·저장될 내용·SHA-256(Node `crypto`로 정규화 fixture 본문을 따로 계산해 일치) → 등록 → 등록자 S-05의 `Channel: Online material`·원천·경계·수집 시각·`Original version: "…"`·`Only me`; observer와 비구성원 응답·DOM에 제목·주소·본문 없음(`noLeaks`), observer probe에 `material` 알림 없음(양성 fence: 이후 owner의 Topic members Markdown 등록 알림은 도착), 가짜 hit 정확히 2. (2) 정책 거절: 허용 밖 origin, `fake-public`의 사설 해석, 허용 밖·metadata redirect, query·userinfo → 각 문장, 미리보기·등록 쓰기 0(이벤트 kinds 불변과 S-05 불변), redirect 대상·허용 밖 원천 hit 0, 비구성원 미리보기 `not found`와 hit 0. (3) 실패와 미확인: 403·`web.max_bytes`+1 크기(`/config/input-budget.json`에서 읽음)·`web.timeout_ms`+1000 지연·`text/html` → 각 사유, 하나를 `Register as unconfirmed` → S-05 `Unconfirmed: {reason}`, Record claim 근거 목록과 AI 자료 선택에 없음; 미리보기 후 본문 변경 → changed 거절 쓰기 0; 미확인 시도 중 문서 복구 → `can be fetched now` 거절. (4) 응답 유실: 등록 요청 `route.fetch()` 후 abort → `Recovery` → `Reload workbench`·live 갱신 뒤에도 유지 → Retry 요청 바이트 동일(`request.postData()`), 자료 1개·같은 `material_id`.
- [ ] `README.md`, `_bmad-output/initiative-ideapot-shared-context/deferred-work.md` — README `### S-02 topic workbench` 안 S-05 입력 설명 뒤에 온라인 자료 절(경로·문구·등록자 전용·공유/AI 불가·미확인·허용 origin과 네트워크 정책·`IDEAPOT_CONNECTORS_CONFIG` 형식과 미설정 시 동작·예산 `web` 키), 예산 문장 `version` 4→5와 `web.*`, compose `connector-fake`(내부 전용, 제어 포트는 Playwright만, compose 밖 native 실행 시 이 spec은 compose 프로필이 필요), e2e 단락을 **62 spec files / 61 baseline / stack당 170 tests**와 `online-material.spec.ts` 설명으로 갱신(사용자 OTel 절 근처 금지). deferred-work 에픽 11 절에 `text/html`, 문서 일부 선택, query 주소, IP literal origin, `Last-Modified` 버전, 내부 CA를 추가한다.

**Acceptance Criteria:**

- Given 연결 설정이 허용한 origin의 Markdown·텍스트 문서, when 구성원이 미리보고 같은 내용으로 등록하면, then 등록자에게만 S-05에 원본 URL·원천·경계·수집 시각·ETag 또는 SHA-256 버전·저장 사본이 보이고, 이벤트 하나·content 다섯·영수증 하나가 원자 기록되며 다른 구성원·비구성원의 응답·DOM·SSE에는 그 존재가 없다.
- Given 허용 목록 밖·막힌 주소로 해석·허용 밖 redirect·입력 오류·비구성원, when 미리보거나 등록하면, then 같은 고정 문장으로 거절되고 쓰기 0이며 허용 밖 대상에는 네트워크 요청이 가지 않는다.
- Given 원본 실패, when 구성원이 미확인 등록을 고르면, then 등록 시점 사유를 가진 '미확인' 자료만 남고 근거·AI·공유 파생 입력에서 빠지며 어디서도 '없음'으로 보이지 않는다.
- Given memory·PG·Turso, when 공용 conformance와 codec·golden 검사를 돌리면, then 같은 transcript·원자성·replay·rollback이고 기존 golden은 그대로이며 새 golden은 정확히 두 개다. e2e 목표는 62 spec / 61 existing / backend stack당 170 tests이고 외부 네트워크 없이 통과한다.

## Implementation Notes

구현은 baseline `5cc1b11`(코드는 `c93931c`와 동일)의 실제 이름에 맞춰 계획의 보안·행동 계약을 그대로 지켰다. 계획과 달라진 점은 아래 Plan Change Log에 적었다.

**파일(층별).**
- domain: `crates/domain/src/source.rs`(ConnectorKind·SourceBoundary·ConnectorVersion·OnlineFormat·ConnectorIssue·ConnectorSource, `MaterialRegistered.connector`, `connector_is_consistent`, `SourceError::{InvalidConnectorSource, ConnectorRevision}`, `version_is_unconfirmed` 3인자), 새 golden 2개(`workbench_material_registered_web{,_unconfirmed}.canonical.hex`), 테스트 `tests/{workbench,workbench_golden}.rs`.
- application: `connectors_config.rs`(설정 v1, `normalize_address`·`admit`·`check_address`·`check_redirect`), `ports/connector.rs`, `services/connector.rs`(+`connector/{digest,normalize}.rs`), `testkit/connector_stub.rs`, `input_budget.rs`+`config/input-budget.json`(v5 `web`), `services/workbench.rs`(Fold·MaterialRefs `ai_excluded`/`malformed`·`online` DTO), `ai_session.rs`·`breadth_depth.rs`·`sharing.rs` 적용, conformance `persistence/online_material.rs`, 테스트 `tests/online_material.rs`(+`sharing.rs`·`ai_session.rs`·`breadth_depth.rs` 추가).
- wire: `crates/wire/src/connector.rs`(DTO·고정 문장·클라이언트 선검사), `MaterialWire.online`(skip_if_none).
- adapters: `connector/{mod,address,web,fake}.rs`, features `connector`·`connector-fake`, `tests/connector_web.rs`(14), `tests/event_wire.rs` 추가.
- server: `src/connectors.rs`(`IDEAPOT_CONNECTORS_CONFIG` 로드), `src/bin/connector_fake.rs`, `tests/online_material_access.rs`, `sse/tests.rs` 추가, 모든 `AppState {` 리터럴에 `connector: None`.
- web: `online_material.rs`, `workbench.rs`(세 번째 radio·`MaterialRecord` 온라인 블록·페이지 수준 controller), `app_state.rs`.
- e2e·compose·문서: `config/connectors-e2e.json`, `e2e/fixtures/connector-web.json`, `e2e/online-material.spec.ts`(4 tests), `e2e/support.ts`, `playwright.config.ts`, `docker-compose.yml`, `Dockerfile`, README, deferred-work. `e2e/attachments.spec.ts`는 예산 `version !== 5` 검사만 갱신했다.

**사용자 WIP 파일에 대한 hunk(orchestrator가 snapshot→현재 diff로 stage).**
- `crates/server/src/main.rs`: (1) 블록 `let connector = runtime.block_on(ideapot_server::connectors::connector_from_env()).unwrap_or_else(...)`(blob store 뒤, lifecycle 앞) (2) `AppState` 리터럴의 `connector: Some(connector),` 한 줄. 그 외 줄은 건드리지 않았다.
- `crates/server/Cargo.toml`: `ideapot-adapters` 줄의 feature 배열 끝에 `"connector"`, `test-kit`에 `"ideapot-adapters/connector-fake"`, `[[bin]] ideapot-connector-fake` 블록 삽입.
- `docker-compose.yml`: `connector-fake` 서비스 블록과 `app-e2e`/`app-e2e-turso`의 env·volume·depends_on 삽입(삽입만). `README.md`: 온라인 자료 절과 e2e 개수 문장. `Cargo.lock`: cargo가 `url`(application), `axum`·`futures-util`(adapters) 의존성을 추가. `Cargo.toml`(워크스페이스, 사용자 파일 아님): `url`.

**보안 구현 요약.** application의 `normalize_address`(제어문자 trim 전, 길이, 절대 http(s), userinfo·query 거절, fragment 제거)와 `admit`(origin 정확 일치, IP literal 불가)가 네트워크 전에 거절하고, adapter는 연결별 reqwest client(`no_proxy`, `redirect::none`, 연결 재사용 없음, `Accept-Encoding: identity`)와 guard resolver(해석된 모든 주소가 연결의 네트워크 정책을 통과해야 하며 그 주소로만 연결)를 쓴다. redirect hop마다 `check_redirect`(같은 origin 규칙)와 이름 해석 정책을 다시 적용하고 `max_redirects` 초과는 `InvalidResponse`다. 형식(UTF-8 `text/markdown`·`text/plain`, 다른 매개변수 거절)·`Content-Encoding`(identity만)·`Content-Length`/누적 상한·전체 `timeout`을 지킨다. 어떤 문장·로그·span에도 주소·연결·상태·헤더·본문이 들어가지 않는다(고정 문장만).

**테스트.** domain 129+ 통과(새 표 3개·golden 2개 포함), application `online_material` 19, adapters `connector_web` 14 + `connector::address` 2 + `event_wire` 30, server `online_material_access` 1(+전체 target 재실행), conformance memory·Turso·PG 통과. 독립 오라클: 테스트가 `ideapot_kernel::sha2`/Node `crypto`로 SHA-256을 따로 계산하고, 요청 digest 바이트 배치는 손으로 쓴 길이 접두 바이트와 비교한다.

**e2e(PG, 게이트 override).** `existing` 프로젝트 전체(170 tests 중 168 통과)에서 `online-material.spec.ts` 4 tests 통과; `invariant-impact`는 `page.goto` 15 s 시간 초과로 한 번 실패했고 단독 재실행은 통과(인프라 지연, 이 변경과 무관), `sharing-defaults` 1개는 그 실패 때문에 실행되지 않았다. Turso e2e 프로필은 실행하지 않았다(conformance만 Turso 통과).

**e2e 중 고친 점.** AI 자료 선택 UI(`sharing.rs` 요약 첨부)가 온라인 자료를 보여 주던 것을 `ai_selectable`로 막았고, 온라인 폼의 `Material title`은 미리보기 전에도 보이게 했다.

## Plan Change Log

- 2026-11-11 구현 중 변경: `ConnectorPorts`에서 쓰이지 않는 `content` 포트를 뺐다(가져오기·등록은 content 읽기가 없다).
- `OnlinePreview`/`OnlineMaterialReceipt`/`PreviewOnlineMaterial`/`RegisterOnlineMaterial` 별도 타입 대신 wire DTO(`OnlineMaterialPreviewWire` 등)를 서비스가 직접 받고 돌려준다(기존 서비스의 선례와 중복 변환 제거). 이름 `ConnectorFetchPort`·`ConnectorSource`·`ConnectorIssue`·`connectors_config.rs`는 계획 그대로다.
- `WebFetcher::new(config)`는 예산 인자를 받지 않는다: 예산은 요청마다 포트가 `WebFetchRequest.budget`으로 전달한다(`input_budget().web`).
- 주소 정규화를 `normalize_address`(연결 무관)와 `admit`(연결 origin)으로 나눴다: 요청 digest가 인가 전에 정규화 주소를 필요로 하지만, 연결 이름·origin에 의존하는 거절은 인가 뒤에 해서 비구성원이 구성 정보를 알 수 없게 했다. 연결 무관 입력 거절(빈 값·제어문자·길이·상대 URL·userinfo·query·비 http 스킴)은 인가 전(포트 호출 0)이다.
- IPv6 주소 정책은 허용 목록 방식(전역 유니캐스트 `2000::/3` + private 정책의 ULA)으로 구현해 계획의 거절 표를 포함하되 더 엄격하다(NAT64 로컬 `64:ff9b:1::/48`, Teredo `2001::/32` 추가 거절). IPv4 표는 계획 그대로다.
- 정규화 본문의 제어문자는 `\t`·`\n` 외 모든 유니코드 제어문자(DEL·C1 포함)를 거절하고 `UnsupportedFormat`으로, 잘못된 UTF-8·빈 본문은 `InvalidResponse`로 분류했다.
- `connector-fake` 문서 명세에 `chunked`·`content_encoding` 키와 in-process 관측 메서드(`bytes_sent`, `last_request_headers`)를 추가했다(Content-Length 미수신·chunked·압축 거절 테스트용). 픽스처 형식은 `{ "documents": { "/path": {…} } }`다.
- web: controller·미리보기는 `TopicWorkbench` 페이지 컴포넌트(`use_online_material`)가 소유하고 context로 폼에 준다; 형제 `OnlineMaterialCommands`는 Recovery와 결과 줄만 그린다. 온라인 모드는 controller의 필드(Online source·Address·Material title)를 쓰고 일반 파일 입력·Audience·제출 버튼을 그리지 않는다.
- 근거 인용 거절 문장에 온라인 미확인 전용 문장(`Online material whose source was not fetched cannot be cited as evidence`)을 더했다. 공유 선택 거절은 `SharingService::preview`에서 `Online material cannot be shared yet.`이고 `handle_share_items`는 이전 단계의 stale 토큰 검사로 `Conflict`다(미리보기 없이 토큰이 존재할 수 없다).
- 저장된 connector가 검증에 실패하면 S-05 읽기·자료 상세·그 자료를 인용·개정·철회·접근불가 보고하는 명령이 `Unavailable`이다(`MaterialRefs::malformed`; 읽기 경로 전체가 아니라 그 자료를 만지는 명령에 한정).
- 사용자 WIP 파일 `crates/server/src/main.rs`·`Cargo.toml`에 최소 hunk를 더했다(위 Implementation Notes, 메인 승인).

## Review Triage Log

- 11.1 리뷰 반영(구현자): (P1) 늦게 도착한 미리보기는 요청한 연결·주소가 현재 필드와 같을 때만 게시(`preview_is_current`). (P2) 인가 실패(`Topic unavailable`)는 재시도 요청·command id를 지우지 않고 미확정 복구로 남김(`resets_identity`). (P3) `TopicWorkbenchService::original`이 `malformed()`면 `Unavailable`. (P4) redirect hop의 query는 사용자 주소와 같이 거절(`Refused`, 대상 요청 0); 이전 "query를 따라가는" 변경 로그 항목 삭제. (P5) 빈 본문(미확인)에는 `Stored copy` 머리말 없음. (P6) 저장된 AI 요약이 온라인 자료를 참조하면 공유 거절 테스트, 손상 자료의 `RecordClaim`·`ReviseMaterial`·원본 읽기 `Unavailable` 테스트, `connector_from_path` 단위 테스트(미설정·빈 값·유효·읽기 실패·잘못된 파일, 내용 비노출).
- 2026-11-12 최종 리뷰(11.1): (A1 P1) 미리보기는 `attempt()` 뒤에 현재 topic 접근을 다시 판정해(`authorize`) 가져오는 동안 제거된 구성원에게 본문·주소·출처·버전도, 미확인 미리보기도 돌려주지 않는다(`NotFound`); 등록·`Import again`은 선언된 topic version 충돌로 이미 막혀 있다. 테스트: stub hook이 가져오는 중 구성원을 제거(fetched·unconfirmed 두 변형, 대조군 포함). (A2 P2) `crates/server/Cargo.toml`에 `default-run = "ideapot-server"`를 추가해 두 번째 `[[bin]]`(`ideapot-connector-fake`) 때문에 `cargo run -p ideapot-server`가 모호해지지 않게 했다(`cargo metadata`로 확인).

## Design Notes

**엔트리 경계(11.1 ↔ 11.2, 엔트리 2 계획자에게 통지함).** 11.1은 `ConnectorSource`와 8개 `ConnectorIssue`, 미확인 등록 경로, `version_is_unconfirmed`의 connector 인자, input-budget v5 `web`(4개 키), 범용 제어 API의 `connector-fake`를 만든다. 11.2는 `ConnectionNotConfigured`(11.3은 `CredentialsMissing`) 값, `web.max_concurrent`·구성원별 빈도, 11.1 검증기 밖의 `Unavailable` 점검, 제공자 오류 본문·헤더·query의 로그·span·오류 비노출 테스트, 5xx·429·사설 redirect e2e, 모든 connector로의 일반화를 맡는다. 정책 거절은 미확인이 아니다.

**왜 `MaterialRegistered`의 선택 필드인가.** 형제 이벤트는 새 `DomainEvent` arm과 전체 exhaustive 체크리스트, 두 이벤트 원자성, 읽기 조인을 요구한다. 기존 attachment·offline 선례처럼 `skip_serializing_if`와 canonical None 생략이면 기존 바이트·golden이 불변이고 모든 읽기가 이미 등록 이벤트를 본다. 비용은 struct literal 갱신뿐이며 컴파일러가 모두 찾는다.

**재가져오기와 digest 재제출.** 미리보기는 아무것도 저장하지 않으므로 등록은 다시 가져와 미리보기의 SHA-256과 같을 때만 기록한다(7.9 `bundle_sha256` 선례). 구성원이 본 것과 저장되는 것이 바이트 단위로 같다는 가장 좁은 증명이며 임시 저장소가 필요 없다.

**요청 digest 배치(독립 오라클 대상).** SHA-256 of: `b"online-material-v1"` ‖ topic_id 16바이트 ‖ lp(connection) ‖ lp(정규화 주소) ‖ lp(trim한 제목) ‖ 기대값 태그 1바이트(`0x00` 뒤 sha256 원시 32바이트 / `0x01`). lp = u64 big-endian 바이트 길이 + UTF-8(`topic_command::length_prefixed`).

**주소 정책(adapter `address.rs`).** 두 정책 공통 거절: IPv4 `0.0.0.0/8`, `127.0.0.0/8`, `169.254.0.0/16`(metadata `169.254.169.254` 포함), `100.64.0.0/10`, `224.0.0.0/4`, `240.0.0.0/4`, `168.63.129.16`; IPv6 `::`, `::1`, `fe80::/10`, `fec0::/10`, `ff00::/8`, `100::/64`, `64:ff9b::/96`, `2002::/16`, `fd00:ec2::254`; IPv4-mapped·compatible은 `to_canonical()` 뒤 IPv4 표로. `public` 정책은 추가로 `10/8`, `172.16/12`, `192.168/16`, `fc00::/7`, `192.0.0.0/24`, `192.0.2.0/24`, `198.18.0.0/15`, `198.51.100.0/24`, `203.0.113.0/24`, `192.88.99.0/24`, `2001:db8::/32`를 거절한다. `private` 정책은 공개 주소와 RFC 1918·ULA(위 공통 거절 제외)를 허용한다. 해석된 주소가 하나라도 막히면 전체 `Refused`.

**config 예시(`config/connectors-e2e.json`).**

```json
{ "version": 1, "basis": "fixture", "connections": [
  { "id": "fake-docs", "kind": "web", "label": "Fake team docs", "boundary": "connection_internal",
    "network": "private", "origins": ["http://connector-fake:8090"] },
  { "id": "fake-public", "kind": "web", "label": "Fake public web", "boundary": "public_web",
    "network": "public", "origins": ["http://public-web.connector-fake.test:8090"] } ] }
```

`public-web.connector-fake.test`는 같은 가짜 서비스의 compose network alias라 사설 IP로 해석되고 public 정책에서 거절된다(e2e의 사설 주소 사례).

**`connector-fake` 계약.** 문서 포트 8090: `GET /{path}`가 저장 상태로 응답(지연 → 상태 → `Location`·`Content-Type`·`ETag` → 본문 또는 `size_bytes`만큼 `a`), 없는 경로 404, hit 수 기록. 제어 포트 8091(설정 origin에 절대 넣지 않음): `PUT /__control/documents/{path}` JSON `{status, content_type, body, etag, delay_ms, size_bytes, location}`(빠진 키는 200·`text/markdown; charset=utf-8`·빈 문자열·없음·0·없음·없음), `DELETE /__control/documents/{path}`, `GET /__control/hits/{path}` → `{"hits": n}`. 상태는 메모리, 시작 시 fixture 적재, 전역 reset 없음(테스트마다 고유 경로라 두 프로필 동시 실행도 충돌 없음). fixture: `/docs/tracer.md`(ETag `"tracer-v1"`), `/docs/plain.txt`(ETag 없음), `/docs/redirect-inside`→`/docs/tracer.md`, `/docs/redirect-outside`→`http://app-e2e:8080/`, `/docs/redirect-metadata`→`http://169.254.169.254/latest/meta-data/`, `/docs/redirect-public`→`http://public-web.connector-fake.test:8090/docs/tracer.md`.

compose 서비스 블록(삽입):

```yaml
  # Epic 11: fake online sources for the e2e profiles (D3, D9); internal only.
  # Documents on 8090 (allowed origins), control API on 8091 (Playwright only).
  connector-fake:
    profiles: ["e2e", "turso-e2e"]
    build: *rustfs-init-build
    command: ["/app/connector-fake"]
    environment:
      CONNECTOR_FAKE_FIXTURE: /e2e/fixtures/connector-web.json
    volumes:
      - ./e2e:/e2e:ro
    networks:
      default:
        aliases:
          - public-web.connector-fake.test
```

**고정 UI 문구**(`crates/web/src/online_material.rs`·`workbench.rs`). radio `Online material`; 안내 `Online material is fetched from an allowed source when you preview it and again when you register it. Only you can see it. It cannot be shared yet and is never sent to the AI.`; Choice `Online source`(옵션 `{label} — {boundary}`), 경계 표지 `Public web` / `Connection-internal document`; 허용 안내 `Allowed addresses start with: {origins, 쉼표}`; TextField `Address`, `Material title`; 버튼 `Preview online material`(진행 `Fetching…`); 미리보기 `section[data-component="online-preview"]` h4 `Preview`, 줄 `Source: {label}`, `Source boundary: {boundary}`, `Address: {address}`, (다르면) `Fetched from: {final}`, `Collected at: {utc}`, `Version: ETag {etag}` / `Version: content digest`, `SHA-256: {hex}`, `Format: Markdown|Plain text · {size} bytes · {chars} characters`, `What will be stored: the address, the source, the collection time, the version and the text copy below.`, `pre` 본문, 버튼 `Register online material`; 실패 `Could not fetch: {reason}.`, `What will be stored: the address, the source, the collection time and this reason. The material is marked unconfirmed and is never offered as evidence or AI context.`, 버튼 `Register as unconfirmed`; 원천 없음 `No online sources are configured for this deployment.`; 복구 `RecoveryWording` unknown `Outcome unknown: the online material may have been registered.`, 버튼 `Retry registering the online material`. S-05 기록: `Channel: Online material`, group `Online source` 안 `Source: {provider}`, `Source boundary: {boundary}`, `Collected at: {utc}`, `Version kind: ETag` / `Version kind: content digest`, `Stored copy SHA-256: {prefix}…`(title 전체), 미확인 `Unconfirmed: {reason}`와 `Never offered as evidence or AI context.`, 상세 머리말 `Stored copy`.

**고정 거절·사유 문장.** 입력: `Choose an online source.`, `Enter the address of the document.`, `Remove control characters from the address.`, `The address is too long (2048 characters at most).`, `Enter a full address starting with https:// or http://.`, `Remove the user name or password from the address.`, `Remove the query (the part after ?) from the address.`, `Enter a material title.`, `Remove control characters from the material title.`, `The material title is too long (200 characters at most).`, `Preview the online material before registering.`(sha 형식 오류), 정책 `This address is not among the allowed online sources.`, 공유 `Online material cannot be shared yet.`. `ConnectorIssue::describe`: TimedOut `The source did not answer in time`, TooLarge `The document exceeds the size limit`, UnsupportedFormat `The document is not plain text or Markdown`, AccessDenied `The source denied access`, NotFound `The source has no document at this address`, RateLimited `The source asked to slow down`, ProviderError `The source could not be reached or reported an error`, InvalidResponse `The source sent a response that could not be read`.

## Verification

구현자는 `local://impl-rules.md`의 build-target·직렬 cargo 정책을 따르고 검증은 메인 검증자가 한 번 실행한다:

**Commands:**
- `cargo check --workspace --all-targets --features ideapot-adapters/pg,ideapot-adapters/turso` -- expected: 새 필드·`AppState` struct literal 누락 없음.
- `cargo test -p ideapot-domain --test workbench_golden --test workbench` 및 `-p ideapot-application --lib --test online_material --test persistence_conformance` 및 `-p ideapot-adapters --features connector,connector-fake --test connector_web --lib` 및 `-p ideapot-adapters --test event_wire` 및 `-p ideapot-server`(모든 target, `--features test-kit` 포함) 및 `-p ideapot-web --features server` -- expected: 통과, 새 golden 정확히 2개, 기존 hex 변경 0.
- PG·Turso persistence conformance(impl-rules 명령) -- expected: `online_material` 시나리오 통과.
- `cargo fmt --check`, touched crates clippy `-D warnings`(서버는 `--features test-kit` 포함, wasm clippy), 라이선스 gate(`url`·optional `axum` 추가) -- expected: 통과, 새 `#[allow]` 0.
- PG·Turso compose e2e(게이트 override 사용 시 `/tmp/Dockerfile.e2e`에 같은 COPY 줄과 override에 `connector-fake: *tools-build`를 메인 검증자가 반영): 새 `online-material.spec.ts`와 `attachments`, `offline-records`, `withdrawal`, `private-revision`, `sharing`, `topic-workbench`, `ai-stale`, `consensus` 회귀, 이어서 전체 -- expected: 62 spec / 61 existing / stack당 170 tests.

**Manual checks (if no CLI):**
- `git diff docker-compose.yml README.md Cargo.lock`에서 사용자 hunk가 그대로이고 이 엔트리의 변경은 삽입뿐인지 확인한 뒤 orchestrator가 hunk 단위로 stage한다.

## USER-DECISION DEFAULTS

1. 승인 D1·D3·D9: tracer는 자격 증명 없는 web 연결 하나의 종류(Web)이며, 구성원의 미리보기·등록 요청 안에서 동기로 가져오고 CI·e2e는 `connector-fake`만 쓴다.
2. 승인 D4: 온라인 자료는 항상 등록자 전용이다. 이 엔트리에서는 S-04 공유와 모든 AI 입력이 막히고(11.5가 원본 경계 미리보기와 데이터 처리 opt-in으로 연다), 등록자의 자기 근거 인용만 기존 규칙대로 허용한다.
3. 승인 D5: 원본 실패는 닫힌 8개 `ConnectorIssue`로 보이고, 구성원이 명시적으로 `Register as unconfirmed`를 고를 때만 '미확인' 자료로 남는다. 정책 거절(허용 밖·막힌 주소·허용 밖 redirect)은 미확인 등록 대상이 아니다.
4. 등록은 다시 가져와 미리보기 SHA-256과 같을 때만 기록하고, 다르면 다시 미리보도록 거절한다. 미리보기는 아무것도 저장하지 않는다.
5. 허용 단위는 연결별 origin(scheme+host+port 정확 일치)이고 경로 접두사 제한은 11.4의 사안 범위가 맡는다. origin은 도메인 이름만(IP literal 불가).
6. 연결의 `network`는 운영자가 정한다: `public`은 사설·특수 주소를 모두 거절, `private`는 RFC 1918·ULA를 허용하되 loopback·link-local·metadata는 언제나 거절한다. 해석 주소 중 하나라도 막히면 전체 거절이다.
7. 받는 형식은 UTF-8 `text/markdown`·`text/plain`뿐이다. HTML·다른 형식은 `UnsupportedFormat` 미확인이며 deferred-work에 남긴다.
8. 문서 전체를 저장한다. S-05 온라인 행의 "가져올 부분 선택"은 deferred-work로 미룬다.
9. query string과 userinfo가 있는 주소는 거절한다(토큰 저장 방지). fragment는 조용히 제거한다.
10. 버전 표지는 유효한 ETag가 있으면 ETag, 없으면 정규화 본문 SHA-256(`sha256:<hex>`)이다. `Last-Modified`는 쓰지 않는다.
11. 예산 fixture 값: input-budget v5 `web` = 1 MiB, 200 000자, 3 000 ms(redirect·본문 포함 전체), redirect 3회. 실제 파일럿 값은 DF-3 전에 정한다.
12. `IDEAPOT_CONNECTORS_CONFIG` 미설정이면 연결 0개(운영 `app` 서비스는 바꾸지 않음), 잘못된 파일이면 서버가 시작하지 않는다. e2e 두 프로필만 `config/connectors-e2e.json`을 쓴다.
13. 원천 표시 이름(provider)은 등록 시점 연결 label을 `ContentRef`로 고정해 이후 설정 변경이 과거 기록을 바꾸지 않는다.
14. 온라인 자료는 `Register new version`으로 개정할 수 없다(변경은 11.6의 새로고침·채택 경로).
15. 새 browser spec 1개 4 tests로 61 / 60 / 166에서 62 spec files / 61 existing / backend stack당 170 tests를 목표로 한다.

## Auto Run Result

- status: built. 기준 revision `5cc1b11`.
- 게이트: fmt, clippy(workspace, s3, extract), workspace test 2917 passed, local/s3 blob, extraction, pg_ignored, conformance(memory/Turso/PG), xtask verify, wasm build/clippy, license 통과.
- e2e: PG 170 passed, Turso 170 passed. README 기준 62 spec files / 61 `existing` / 170 tests per stack.
- 새 golden 2개(`workbench_material_registered_web{,_unconfirmed}`), 기존 golden 5개는 byte-identical. 새 이벤트 variant·migration 없음(`MaterialRegistered.connector` 선택 필드).
- 리뷰: 구현자 sonnet-5.5와 다른 gpt-6.1-sol, glm-5.3(edge/intent/blind/gap, 두 chunk). P2 3건과 계약 이탈 1건(redirect query) 포함 6개 PATCH 반영, 보류 항목은 `deferred-work.md`(동시성 한도→11.2, `Cf` 문자→11.2, fake feature 방어 심층화, 테스트 2건).
- 환경: 사용자의 observability 작업은 커밋에서 제외했다. 공유 파일(README, docker-compose, Cargo.lock, crates/server/{Cargo.toml,src/main.rs})은 스냅샷 대비 이 스토리 hunk만 스테이징했다. e2e wasm-opt가 이미지 빌드 중 SIGABRT를 냈으나 빌드는 진행되어 통과했다.

## Final Review (2026-11-12)

- `bmad-code-review`(gpt-6.1-sol, glm-5.3, 확정 커밋 `9381ac0` 대상): 발견 2건 반영(구성원 제거 뒤 느린 가져오기 응답의 재인가, `default-run`), 1건 `deferred-work.md`(전송 계층 진단이 대상 호스트를 로그에 남김 → 13.11).
- 최종 게이트(수정 라운드 뒤): workspace test 3014 passed, fmt·clippy·conformance(memory/Turso/PG)·wasm·license 통과, Turso e2e 176 통과, PG e2e는 전체 실행 두 번에서 `artifact-attention:74`·`topic-workbench:15`·`invariant-impact:28`(부하 flake)이 번갈아 실패했고 같은 스펙들은 새 스택 단독 repeat 2회 12/12 통과했다.
