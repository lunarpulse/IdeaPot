---
title: 'connector 자격 증명 소유·저장·회전과 비노출'
type: 'feature'
ticket: '3'
created: '2026-11-11'
status: 'built'
baseline_revision: 'bb77ceb55c8720c76aa1048f8013f5d5b7102183'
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
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/epic-connector-inputs/story-connector-failures-plan.md'
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/architecture-ideapot-shared-context/architecture-ideapot-shared-context.md'
warnings: ['oversized']
deferred: []
---

표기: Code Map에서 "확인"으로 적은 이름은 HEAD `c93931c` working tree에서 직접 읽은 실제 코드다. **선행 계획 이름**(엔트리 1 `story-connector-online-tracer-plan.md`, 엔트리 2 `story-connector-failures-plan.md`가 정의; 아직 코드에 없음): 엔트리 1의 `crates/application/src/connectors_config.rs`(`ConnectorsConfig::parse`, `{version: 1, basis, connections: [{id, kind, label, boundary, network, origins}]}`, `check_address`/`CheckedAddress`), `IDEAPOT_CONNECTORS_CONFIG`, `config/connectors-e2e.json`(`fake-docs`, `fake-public`), `crates/application/src/ports/connector.rs`의 `ConnectorFetchPort { fn config(&self); async fn fetch_web(&self, WebFetchRequest<'_>) -> WebFetchOutcome }`·`WebFetchRequest { connection, address, budget }`·`WebFetchOutcome::{Fetched(FetchedBody { final_address, format, bytes, etag }), Failed(ConnectorIssue), Refused}`, `testkit/connector_stub.rs`, `crates/application/src/services/connector.rs`의 `ConnectorPorts { commit, reads, access, content, fetch, ids, clock }`·`online_sources`·`preview_online_material`·`register_online_material`(`OnlineExpectation::{Fetched{sha256}, Unconfirmed}`, digest 접두 `online-material-v1`), `crates/adapters/src/connector/{web.rs, address.rs, fake.rs}`의 `WebFetcher`(feature `connector`·`connector-fake`), `crates/server/src/bin/connector_fake.rs`, `AppState.connector`, `MaterialRegistered.connector: Option<ConnectorSource>`, `ConnectorIssue`의 `describe()` 문장(`AccessDenied` = `The source denied access`, `InvalidResponse` = `The source sent a response that could not be read`), S-05 문구 `Could not fetch: {reason}.`·`Unconfirmed: {reason}`·`The document could not be fetched again: {reason}. Preview it again.`·`Retry registering the online material`, 정책 거절 `This address is not among the allowed online sources.`, `Register as unconfirmed`, compose `connector-fake`(문서 :8090, 제어 :8091 `PUT`/`DELETE /__control/documents/{path}`, `GET /__control/hits/{path}`), `config/input-budget.json` v5 `web { max_bytes, max_chars, timeout_ms, max_redirects }`, `crates/server/tests/online_material_access.rs`, `e2e/online-material.spec.ts`와 helper `fakeDocument`·`fakeRemove`·`fakeHits`·`onlinePreview`·`onlineRegister`; 엔트리 2의 `ConnectorIssue::ConnectionNotConfigured`, `WebFetchOutcome` 실패 = `ConnectorIssue`만(문자열 없음), 같은 v5에 더하는 공통 `connector` 절과 `ConnectorAdmission`(`services/connector/admission.rs`), `Import again`(`import_online_material_again`, key `ImportOnlineMaterialAgain`, digest 접두 `online-import-again-v1`), `e2e/connector-failures.spec.ts`, 가짜 문서 설정 `headers`·`body_base64`. 이 문서가 새로 제안하는 이름(`ConnectorIssue::CredentialsMissing`, `ConnectorSecret`, `CredentialProblem`, `SecretFileName`, `ConnectorCredentialPort`, `FileCredentialStore`, 설정 `auth`·`allow_http_credentials`, `IDEAPOT_CONNECTOR_SECRETS_DIR`, `connectors check`, 가짜 서버 인증 설정, `connector-credentials.spec.ts` 등)은 **계획 전용**이다. 착수 시 엔트리 1·2의 실제 구현 이름을 다시 읽고, 다르면 실제 이름을 따르되 아래 보안·행동 계약을 보존하고 Implementation Notes에 이름 차이를 적는다.

<intent-contract>

## Intent

**Problem:** 엔트리 1은 자격 증명이 필요 없는 웹 문서만 가져오고(adapter는 쿠키·인증 헤더를 보내지 않음), 엔트리 2는 `CredentialsMissing`을 이 엔트리에 남겼다. Git·Slack·Teams·인증 웹 문서(엔트리 7·9·10)는 연결 secret이 필요하지만, 지금은 secret을 누가 소유하고 어디에 두며 어떻게 회전·폐기하는지, 그리고 secret이 ledger·content store·DTO·SSE·로그·OTel span·오류·CLI 출력·DOM으로 새지 않는다는 보장이 없다. 기존 코드의 secret은 env 문자열(`OPENAI_API_KEY`를 `String`으로 보관, `crates/adapters/src/llm.rs`)이나 Debug만 가린 설정(`crates/adapters/src/s3_blob.rs`)뿐이어서, 재시작 없는 회전과 타입 수준의 비노출을 제공하지 않는다.

**Approach:** 운영자가 연결 단위 secret을 소유하고(D2 A), 비밀 없는 versioned 연결 설정(엔트리 1 `ConnectorsConfig`)은 연결별 인증 방식과 secret **파일 이름**만 가진다. secret 파일은 compose secret 또는 커밋하지 않는 디렉터리로 주입되고, 새 자격 증명 port의 파일 adapter가 **가져오기마다** 권한·크기·문자 검사 뒤 읽으므로 파일 교체가 재시작 없이 다음 가져오기에 반영된다. 값은 직렬화·`Display`·`Clone`이 컴파일 단계에서 불가능하고 `Debug`가 가려진 `ConnectorSecret`으로만 다니며, `WebFetcher`는 그 값을 민감 표시된 `Authorization: Bearer` 헤더로만 그 연결의 허용 origin에 보낸다. 파일 없음·사용 불가는 새 `ConnectorIssue::CredentialsMissing`, 제공자 거부는 엔트리 1·2의 `AccessDenied`(교체 경쟁이면 한 번 다시 읽어 재시도)로 엔트리 2 규약의 실패·미확인 처리를 따르고 접근 상실 기록은 엔트리 6에 맡긴다. 첫 사용처는 가짜 서버의 bearer 토큰 요구 웹 문서다.

## Boundaries & Constraints

**Always:**

- **소유·위치(D2 A).** secret은 운영자 소유 연결 단위 값이다(구성원 소유 없음). 엔트리 1 연결 설정의 각 연결에 필수 `auth`를 더한다: `{"scheme":"none"}` 또는 `{"scheme":"bearer","secret_file":"<이름>"}`. 설정 `version`을 1 → 2로 올리고(엔트리 1 파서의 `deny_unknown_fields`·version 규약), `auth` 누락·모르는 scheme·잘못된 이름은 시작 실패다. 설정·이벤트·DTO 어디에도 secret 값이 없다. 이름은 `^[a-z0-9][a-z0-9._-]{0,63}$`(경로 구분자·`..` 시작 불가)이며 새 env `IDEAPOT_CONNECTOR_SECRETS_DIR`(디렉터리) 아래에서만 찾는다. 자격 증명 연결이 있는데 이 env가 비었거나 디렉터리가 아니면 시작 실패(고정 문장, 연결 id만 포함; 엔트리 1의 잘못된 설정 = 시작 중단 경로)이고, **파일** 부재·불량은 시작을 막지 않고 실행 중 `CredentialsMissing`이다(늦은 배포·회전 허용).
- **읽기 시점.** 미리보기·`Register`·`Register as unconfirmed`·엔트리 2의 `Import again`(이후 엔트리 6의 새로고침) 한 번당 **정확히 한 번**(아래 회전 경쟁 재읽기 1회 제외), 인가(미리보기는 엔트리 1의 `AccessService::topic_access`, 명령은 `person` → 원문 검증 → `member_snapshot`) 뒤, 명령이면 `lookup_idempotent` replay 뒤, 엔트리 1 정책 판정(`check_address`)과 엔트리 2 `ConnectorAdmission` 허가 뒤, fetch 직전에 읽는다(`CredentialsMissing`도 허가된 시작으로 센다). 비구성원·제거된 구성원·없는 사안·replay·정책 거절·admission 거절은 secret을 읽지 않고 외부 요청도 0이다. 한 가져오기의 모든 하위 요청(redirect hop, 이후 Git contents+commits·Slack 페이지 등)은 같은 값을 쓴다. 프로세스 안에 secret 값을 캐시하지 않는다(요청이 끝나면 drop).
- **파일 검사(adapter).** `tokio::fs`만 쓴다(clippy.toml의 `std::fs` 금지, 새 `#[allow]` 없음). canonical 경로가 canonical secrets 디렉터리 안이어야 하고(심볼릭 링크는 허용 — k8s secret volume의 `..data` 링크 — 단 대상이 디렉터리 밖이면 거부), 대상은 정규 파일, 모드 `& 0o027 == 0`(그룹 쓰기·기타 전부 금지, 소유자·그룹 읽기 허용), 크기 1..=8192바이트이며 최대 8193바이트까지만 읽는다. 끝의 `\n` 또는 `\r\n` 하나만 제거하고, 남은 값은 비어 있지 않은 보이는 ASCII(0x21..=0x7E)여야 한다(헤더 주입 차단). 실패는 문자열 없는 닫힌 `CredentialProblem::{NotFound, OutsideDirectory, NotRegularFile, PermissionsTooOpen, Empty, TooLarge, InvalidCharacters, Unreadable}`이고 io 오류 문장·경로를 담지 않는다.
- **비노출 타입.** application의 `ConnectorSecret`은 `Box<str>` 하나를 감싸고 `Debug`는 `ConnectorSecret([redacted])`, `Display`·`Serialize`·`Deserialize`·`Clone`·`PartialEq`·`Hash` 구현이 없다(컴파일 오류). 값은 adapter의 인증 헤더 조립 한 곳에서만 `expose()`한다. 비교는 `same_value(&self, &other)`(교체 감지용) 하나뿐이다. `WebFetchRequest`처럼 secret을 담는 구조체는 `Debug`만 derive할 수 있고 직렬화 derive를 붙일 수 없다(컴파일 단계에서 막힌다).
- **HTTP.** `Authorization: Bearer <값>`은 `HeaderValue`에 `set_sensitive(true)`로 넣는다. 엔트리 1 `WebFetcher`의 hop 루프가 매 hop 주소를 그 연결의 `origins`로 다시 검사하므로, 헤더는 그 검사를 통과한 hop에만 붙고 허용 밖 redirect는 엔트리 1 정책 거절(대상 요청 0)이다. secret을 URL query·경로·body에 넣지 않는다(엔트리 1 주소 검사는 이미 userinfo·query를 거절한다). `no_proxy()`와 자동 redirect 끔은 엔트리 1 그대로다. `http` origin에 자격 증명을 보내려면 연결에 명시 `"allow_http_credentials": true`가 있어야 하고(e2e 가짜 서버만; `IDEAPOT_S3_ALLOW_HTTP` 선례), 없으면 시작 실패다.
- **실패 의미(D5·D6, 엔트리 2 규약).** 파일 없음·불량 = 새 `ConnectorIssue::CredentialsMissing`(`describe()` = `The connection has no usable credentials`, 엔트리 2의 닫힌 어휘에 이 엔트리가 더하는 값)이며 외부 요청을 보내지 않는다. 제공자 거부(엔트리 2 대응표의 401·403 = `AccessDenied`) = secret 파일을 **한 번 더** 읽어 값이 바뀌었으면 같은 admission 허가·같은 `web.timeout_ms` 마감 안에서 새 값으로 **한 번만** 재시도하고, 같거나 재시도도 거부되면 `AccessDenied`다. 이것은 엔트리 2의 "자동 재시도 없음"에 대한 이 엔트리의 유일한 예외다: 같은 요청의 맹목 재시도가 아니라 운영자가 바꾼 다른 자격 증명으로의 1회 시도이며, 값이 같으면 일어나지 않는다. 미리보기(`Could not fetch: {reason}.`)·`Fetched` 기대값 등록(`The document could not be fetched again: {reason}. Preview it again.`)·`Import again`(`Still unconfirmed: {reason}. Nothing was changed.`) 실패는 엔트리 1·2 규약대로 쓰기 0이고, `Register as unconfirmed`만 서버가 관찰한 `CredentialsMissing`·`AccessDenied`를 이유로 등록자 전용 미확인 자료(빈 본문, S-05 `Unconfirmed: {reason}`)를 남긴다. 이 엔트리는 새 이벤트 종류를 만들지 않는다: 새로고침 중 거부의 `MaterialAccessLost`와 회복 `MaterialAccessRestored`는 엔트리 6이 소유하며, 엔트리 6은 위 재읽기·재시도를 거친 뒤의 거부만 접근 상실로 기록해야 한다(회전 경쟁이 거짓 접근 상실을 만들지 않게). `CredentialsMissing`을 접근 상실로 기록할지는 엔트리 6이 정한다(기본안: 원본 관찰이 아니므로 기록하지 않고 상태 불변).
- **echo 방어.** 제공자 응답의 상태 문구·헤더·오류 본문은 엔트리 2 규약대로 저장·표시·로그하지 않는다(오류 경로에서는 본문을 읽지도 않는다). 성공 응답이라도 `FetchedBody`의 정규화 본문·`etag`·`final_address` 중 하나에 사용한 secret 바이트가 그대로 있으면 아무것도 저장하지 않고 `InvalidResponse`로 처리한다(헤더를 반향하는 잘못 허용된 endpoint 대비).
- **관측 규칙(코드에서 강제).** 엔트리 1·2대로 connector adapter는 자체 span을 만들지 않고 tracing 필드는 엔트리 2의 issue 태그뿐이며, 이 엔트리는 새 필드를 더하지 않는다. URL(전체·경로·query·host), 헤더, secret 파일 이름·경로, 자료 제목·본문, `reqwest::Error`/`Url`/`HeaderMap`/요청의 `Display`·`Debug`는 어떤 필드·메시지·오류 문자열에도 넣지 않는다(오류는 `is_timeout()`·`status()` 등으로 닫힌 enum에 먼저 매핑). connector 함수에 `#[instrument]`를 쓰지 않는다. 명령 span은 기존 `observe::command`(command type·topic만). connector server fn은 기본 `#[server]`(POST body)여서 서버 요청 span(`otel.rs`의 `observe_request`, method와 `url.path`만 기록)에 대상 URL이 들어가지 않는다 — GET·query 인자 server fn 금지. panic·`expect` 메시지에 요청·secret을 넣지 않는다.
- **사용자 미커밋 파일.** `crates/server/src/{otel.rs,main.rs}`, `crates/server/Cargo.toml`, `docker-compose.yml`, `.gitignore`, `.env.example`, `README.md`, `Cargo.lock`, `xtask/src/observe.rs`에 사용자의 커밋 전 관측 작업이 있다. 착수 시 `git status`로 다시 확인하고, 아직 미커밋이면 `otel.rs`·`.env.example`·`xtask`는 고치지 않고(관측 규칙은 adapter·application에서 강제하고 TRACE 캡처 테스트로 확인), `main.rs`는 엔트리 1이 넣은 `WebFetcher` 조립 줄 외에는 건드리지 않으며, `docker-compose.yml`·`.gitignore`에는 기존 줄을 바꾸지 않는 **줄 추가만**, `README.md`에는 사용자 Observability 절 밖의 링크 한 줄 추가와 e2e 수치 줄 갱신만 하고, Implementation Notes에 바꾼 줄을 적어 오케스트레이터가 사용자 hunk와 분리해 stage할 수 있게 한다. `otel.rs` 수정이 불가피해지면 멈추고 Main에 보고한다.
- 새 `DomainEvent` 종류·wire DTO 필드·web 명령이 없다. 영속 변화는 `ConnectorIssue`의 새 값 하나뿐이며 기존 golden(엔트리 1·2 것 포함) 바이트는 그대로다. 엔트리 1의 `OnlineSourcesWire`·`MaterialWire.online`에 `auth`·secret 파일 이름이 들어가지 않으며 그 key-set 단언은 그대로 통과해야 한다.

**Never:** 구성원별 위임 자격 증명·OAuth redirect 흐름·제품 DB의 암호화 secret 저장·사안별 vault(D2 B·C, deferred-work), secret을 env 값으로 받기, 웹 UI·CLI로 secret 입력·조회·회전, secret이나 그 해시·길이·접두사를 ledger·content store·receipt·DTO·SSE·로그·span·metric label·오류·CLI 출력·DOM에 두기, secret 값의 프로세스 캐시와 파일 감시(watch)·재시작 요구, 회전 중 진행 중 요청 취소, daemon·예약 작업의 secret 사용(D3), 실제 외부 서비스 접근(D9), 새 `ChangeKind`·attention·알림, Teams OAuth 토큰 교환 구현(엔트리 10; 아래 계약만), `serde_json::Value`, 새 `#[allow(clippy::...)]`, 새 외부 crate(이미 workspace에 선언된 crate의 dev-dependency 추가는 허용), 기존 golden `.hex` 변경.

## I/O & Edge-Case Matrix

| 상황 | 입력 / 상태 | 결과 |
|---|---|---|
| 자격 증명 불필요 | `auth: none` 연결(엔트리 1의 `fake-docs`)의 미리보기 | secret 읽기 0, `Authorization` 없음, 엔트리 1 동작·바이트 그대로 |
| 정상 bearer | 파일 0600 `tokA\n`, 가짜 문서가 `tokA` 허용 | 요청 1회, 헤더 `Bearer tokA`(민감 표시), 미리보기 성공·등록은 엔트리 1과 같은 이벤트 모양 |
| 파일 없음 | 이름은 설정에 있으나 파일 없음 | 미리보기 `Could not fetch: The connection has no usable credentials.`, `Fetched` 등록도 쓰기 0, 외부 요청 0; `Register as unconfirmed`는 `issue: CredentialsMissing` 미확인 자료(S-05 `Unconfirmed: The connection has no usable credentials`) |
| 파일 불량 | 0644 / 빈 파일 / 8193바이트 / 공백·제어문자 포함 / 디렉터리 / 디렉터리 밖을 가리키는 링크 | 모두 같은 `CredentialsMissing`, 외부 요청 0; CLI 점검만 사유를 구분 |
| 폐기 | 가짜 문서가 `tokB`만 허용, 파일은 `tokA` | 재읽기 1회(같은 값) → 재시도 0 → `AccessDenied` |
| 회전 경쟁 | `tokA`로 보낸 요청이 401인 사이 파일이 `tokB`로 교체 | 재읽기 → 값 다름 → `tokB`로 1회 재시도 → 성공; 거부 1·허용 1 |
| 회전 | 원자 rename으로 `tokB` 설치 | 다음 가져오기부터 `tokB`, 서버 재시작 없음 |
| 동시 두 구성원 | 회전 중 두 구성원이 동시에 미리보기(엔트리 2 연결별 동시 2 안) | 각 가져오기는 한 값만 일관되게 사용(부분·빈 값 없음), 각자 확정 결과; 서로의 등록자 전용 자료 비노출(엔트리 1) |
| 거부 응답의 반향 | 401 본문·`WWW-Authenticate`·`Set-Cookie`에 보낸 토큰을 되돌림 | 화면·DTO·로그·ledger에 고정 문장만, 토큰 없음 |
| 성공 응답의 반향 | 200 본문·ETag에 토큰 포함 | 저장 0, `InvalidResponse` |
| 허용 밖 redirect | 자격 증명 연결 응답이 허용 origin 밖으로 3xx | 엔트리 1 정책 거절, 대상 요청 0(헤더 미전송) |
| 권한 없음 | 비구성원·제거된 구성원·없는 사안 | 같은 `not found`, secret 읽기 0, 외부 요청 0 |
| 응답 유실 replay | 등록 commit 후 유실, 이후 `tokA` 폐기·파일 삭제, 같은 요청 재시도 | 원래 영수증, secret 읽기 0, 외부 요청 0, 이벤트 증가 0 |
| 설정 오류 | `secret_file: "../x"` / 모르는 scheme / `http` origin에 `allow_http_credentials` 없음 / 자격 증명 연결이 있는데 secrets dir 미설정 / 설정 `version` 1 | 시작 실패, 고정 문장과 연결 id만 |

</intent-contract>

## Code Map

- `crates/adapters/src/llm.rs` — 확인: `OpenAiModel { client: reqwest::Client, api_key: String, endpoint }`, `.bearer_auth(&self.api_key)`, `provider.answer` span — secret을 평문 `String`으로 두는 현 선례(바꾸지 않음; 대비 대상).
- `crates/adapters/src/s3_blob.rs` — 확인: 수동 `Debug`의 `"[redacted]"`(62-66행)와 외부 오류 문장의 secret 치환 `redact`(138-146행), 그 단위 테스트(527-529행). 가린 Debug·오류 비노출 선례.
- `crates/adapters/src/local_blob.rs`, `local_file.rs` — 확인: `tokio::fs` 파일 I/O 선례(`std::fs`는 `clippy.toml` 금지).
- `crates/adapters/Cargo.toml` — 확인: `reqwest = 0.12`(`default-features = false`, `json`, `rustls-tls`, `llm` feature 전용), `sha2`, `tokio` optional. 엔트리 1이 `connector`·`connector-fake` feature를 더한다(선행 계획).
- `Cargo.toml`(workspace) — 확인: `axum = 0.8`, `tracing-subscriber = 0.3.23`(`env-filter, fmt, registry`)이 workspace 의존성으로 선언됨(테스트 dev-dependency로 재사용 가능). `tempfile`은 workspace 선언이 없으므로 쓰지 않는다.
- `crates/application/src/attachment_lifecycle.rs`, `input_budget.rs` — 확인: `SUPPORTED_VERSION`, `deny_unknown_fields`, version 불일치 거절의 versioned 설정 규약(`input_budget.rs`는 현재 v4; 엔트리 1이 v5 `web`을, 엔트리 2가 같은 v5에 공통 `connector` 절을 더한다 — 이 엔트리는 예산을 바꾸지 않는다).
- `crates/application/src/services/topic_command.rs` — 확인: `TopicCommandPorts`, `person`, `topic_command_key`, `member_snapshot`(인가 뒤 replay 규약). `services/workbench.rs` — 확인: `WorkbenchError::{NotFound, Conflict, Unavailable, Invalid(String)}`, `PortError::Unavailable(_) => Unavailable`. `services/observe.rs` — 확인: `command(service, command_type, topic_id, handler)` span 필드는 service·command_type·topic_id만.
- `crates/application/src/ports/persistence.rs` — 확인: `PortError::{Conflict, NotFound, Unavailable(String), Denied}`. 자격 증명 오류는 이 문자열 variant로 운반하지 않는다.
- `crates/application/src/testkit/inspection.rs` — 확인: `contains_uuid`, `uuids`, `json_keys`.
- `crates/domain/src/source.rs` — 확인: `MaterialRegistered`(선택 필드 `skip_serializing_if` 선례), `ExtractionIssue::describe`(닫힌 이유 어휘 선례), `MaterialAccessLost { reported_by, reason }`, `decide_report_access_lost`. 엔트리 1이 `ConnectorSource`·`ConnectorIssue`(8종)를, 엔트리 2가 `ConnectionNotConfigured`를 더한다(선행 계획). 이 엔트리는 `CredentialsMissing` 한 값만 더한다.
- `crates/server/src/otel.rs` — 확인(읽기 전용, 사용자 WIP): `init_observability`의 `fmt` layer는 `RUST_LOG` 필터만 받고, OTLP 로그 bridge는 `opentelemetry`·`reqwest`·`hyper`·`h2` target을 거른다(245-251행); `tracing_opentelemetry::layer()`는 모든 tracing span 필드를 span 속성으로 내보낸다; `observe_request`는 `http.request.method`·`url.path`·status만 기록. 즉 span 속성 비노출은 **필드를 만드는 쪽**에서 지켜야 한다.
- `crates/server/src/main.rs` — 확인(사용자 WIP): composition root. 엔트리 1이 `IDEAPOT_CONNECTORS_CONFIG` 읽기와 `WebFetcher`·`AppState.connector` 조립 줄을 삽입한다(선행 계획); 이 엔트리는 필요하면 그 줄만 바꾼다.
- `crates/cli/src/main.rs` — 확인: 최상위 `Some("migrate"|"admin"|"seed"|"blob-bucket")` 분기와 모르는 flag 거부 테스트 선례(487행 부근 `--unknown`).
- `docker-compose.yml` — 확인(사용자 WIP): `app-e2e`·`app-e2e-turso`(test-kit-runtime, root), `playwright`·`playwright-turso`(`./e2e`, `./config:/config:ro`), 끝의 `volumes:`, 최상위 `secrets:` 없음. 엔트리 1이 `connector-fake` 블록(network alias `public-web.connector-fake.test`)과 app-e2e 두 곳의 `IDEAPOT_CONNECTORS_CONFIG`·`./config:/config:ro`를 삽입한다(선행 계획).
- `e2e/support.ts` — 확인: `noLeaks(page, secrets)`(content·aria snapshot·title), `run`(CLI), `probe`/`events`/`kinds`(SSE). `e2e/playwright.config.ts` `existing` 프로젝트 `testMatch`. README 기준 현재 61 spec files / stack당 166 tests; 엔트리 1 후 62/61/170, 엔트리 2 후 63/62/173(선행 계획 목표).

## Tasks & Acceptance

**Execution:**

- [ ] `crates/domain/src/source.rs` — `ConnectorIssue::CredentialsMissing`(serde 태그·`encode_enum_tag`·`describe()` = `The connection has no usable credentials`; 엔트리 2의 기록 가능 값). 엔트리 2의 태그·문장 고정표 테스트에 행 추가, 새 golden 정확히 하나 `workbench_material_registered_web_credentials_missing.canonical.hex`(이 값으로 미확인 등록된 `MaterialRegistered`), 기존 golden 바이트 불변. 엔트리 2의 decode 검증(`try_from`)은 새 값을 다른 issue와 같게 다룬다.
- [ ] `crates/application/src/ports/connector.rs`(엔트리 1 파일), `ports/mod.rs`, `lib.rs` — `ConnectorSecret`(Always의 trait 제약; `new(String) -> Result<Self, CredentialProblem>`이 크기·문자 규칙을 검사하는 유일한 생성자, `expose(&self) -> &str`, `same_value`), `CredentialProblem`(고정 영어 설명 `describe()`; 경로·io 문장 없음), `SecretFileName`(이름 규칙 검증 newtype), `#[async_trait] ConnectorCredentialPort { async fn read(&self, name: &SecretFileName) -> Result<ConnectorSecret, CredentialProblem>; }`. `ConnectorFetchPort`에 엔트리 1의 `config()` 접근자와 같은 모양의 `fn credentials(&self) -> &dyn ConnectorCredentialPort`를 더하고(`AppState`·35개 `AppState {` 리터럴 변경 회피), `WebFetchRequest`에 `credential: Option<&ConnectorSecret>`. 단위 테스트: `Debug` 결과가 정확히 `ConnectorSecret([redacted])`; inherent-const 기법(`static_assertions::assert_not_impl_any!`와 같은 원리, 새 crate 없이)으로 `Serialize`·`Deserialize`·`Display`·`Clone`·`PartialEq` 미구현을 단언하고, 같은 검사기가 `String`에서는 구현을 감지함을 양성 대조로 단언한다.
- [ ] `crates/application/src/connectors_config.rs`(엔트리 1)와 `config/connectors-e2e.json` — `version` 2, 연결별 필수 `auth`(`none` | `bearer { secret_file }`), 선택 `allow_http_credentials`(기본 false). 순수 검증: 이름 규칙, `http` origin + bearer + 플래그 없음 거부, 모르는 scheme 거부, version 1 거부. 오류 문장은 연결 id만 포함. e2e 설정: 기존 `fake-docs`·`fake-public`에 `"auth": {"scheme":"none"}`, 새 연결 `fake-auth-docs`(kind `web`, label `Fake authenticated docs`, boundary `connection_internal`, network `private`, origins `["http://auth-docs.connector-fake.test:8090"]`, `auth: {"scheme":"bearer","secret_file":"fake-auth-docs-token"}`, `allow_http_credentials: true`). 설정 `Debug`는 이름만 보인다(값이 없으므로).
- [ ] `crates/adapters/src/connector/credential.rs`(새), `connector/mod.rs` — `FileCredentialStore { dir }`(`from_env(&ConnectorsConfig)`: 자격 증명 연결이 있으면 `IDEAPOT_CONNECTOR_SECRETS_DIR`를 읽어 `tokio::fs`로 디렉터리 확인·canonicalize, 없으면 디렉터리 없이도 생성). `read`는 Always의 파일 검사 순서(canonicalize → 디렉터리 안 → metadata 정규 파일 → 모드 → 크기 → `take(8193)` 읽기 → 개행 하나 제거 → `ConnectorSecret::new`). 모드 검사는 `std::os::unix::fs::PermissionsExt`(`#[cfg(unix)]`); 배포 대상은 Linux 컨테이너뿐이므로 비 Unix에서는 자격 증명 연결을 시작 실패로 거부한다(검사 없는 우회 금지). `WebFetcher`가 이 store를 소유하고 `credentials()`로 노출한다(조립은 엔트리 1의 `WebFetcher` 생성 경로 안; main.rs 변경은 그 줄로 한정). 단위 테스트는 새 crate 없이 `std::env::temp_dir()` 아래 `Uuid` 고유 디렉터리를 `tokio::fs`로 만들고 지운다: Matrix의 파일 불량 각 사유, 개행 `\n`/`\r\n`, 링크 허용·디렉터리 밖 링크 거부, 원자 rename 교체 직후 새 값, 8192/8193 경계.
- [ ] `crates/adapters/src/connector/{auth.rs(새), web.rs}` — 인증 헤더 조립의 유일한 `expose()` 지점(`HeaderValue::from_str` + `set_sensitive(true)`, 중간 `String`은 즉시 drop)을 엔트리 1 hop 루프의 주소 재검사 통과 hop에만 적용, 성공 응답 echo 방어(`FetchedBody`의 본문·`etag`·`final_address`에 secret 바이트 → `Failed(InvalidResponse)`), 오류는 닫힌 enum으로 먼저 매핑(관측 규칙). 엔트리 7·9가 같은 `bearer` 경로를 재사용할 수 있게 provider 중립으로 둔다.
- [ ] `crates/application/src/services/connector.rs`(엔트리 1·2 파일; `preview_online_material`·`register_online_material`·`import_online_material_again`) — 연결의 `auth`가 `bearer`면 읽기 시점 규칙대로 `fetch.credentials().read` 1회; `Err` → `ConnectorIssue::CredentialsMissing`(fetch 호출 없음, 엔트리 2 실패 경로 그대로); fetch가 `Failed(AccessDenied)`면 재읽기 1회 후 `!same_value`일 때만 같은 admission 허가 안에서 재시도 1회(구성원별 빈도 창에는 시작 하나). 요청 digest(엔트리 1 `online-material-v1`, 엔트리 2 `online-import-again-v1`)·영수증·이벤트에 secret이나 그 파생값을 넣지 않는다. 문장은 `describe()`와 엔트리 1·2 고정 틀을 쓰고 새 틀을 만들지 않는다.
- [ ] `crates/application/src/testkit/connector_stub.rs`(엔트리 1 파일에 추가) — 스크립트 가능한 메모리 credential store(값 교체·삭제·읽기 횟수 기록)를 `credentials()`로 노출하고, stub fetch가 제시된 secret을 허용 집합과 비교해 `AccessDenied`를 내며 제시 횟수(허용/거부/누락)를 기록, 200 반향 모드.
- [ ] `crates/cli/src/main.rs` — `connectors check`(새 최상위 `Some("connectors")`; 인자 정확히 `check`, 모르는 flag·추가 인자 거부): `IDEAPOT_CONNECTORS_CONFIG`(엔트리 1 파서)와 secrets dir를 읽어 연결마다 Design Notes의 고정 줄 하나를 출력하고, 자격 증명 연결 중 하나라도 준비되지 않으면 exit 1, 설정·사용법 오류는 exit 2. 값·길이·해시·접두사를 출력하지 않는다. 같은 `FileCredentialStore`를 쓴다(CLI에 adapters `connector` feature). 파서·출력 단위 테스트.
- [ ] 테스트(Rust, 심은 값 `ideapot-planted-<32 hex>`; 정확한 문자열과 base64·percent-encoding 형태 모두 부재 단언; 모든 부재 단언 앞에 같은 표면에서 기대한 내용이 있음을 먼저 단언해 비공허성을 보장):
  - `crates/application/tests/connector_credentials.rs` — Matrix 전 행(stub); 비구성원·제거·replay·정책 거절·admission 거절에서 credential 읽기 0·fetch 0; 회전 경쟁 재시도 정확히 1·상한; 동시 두 가져오기(barrier로 중간에 값 교체)에서 각 가져오기의 모든 하위 요청이 한 값만 사용; 엔트리 1 등록·엔트리 2 `Import again` digest의 **독립 오라클**(손으로 쓴 바이트 배치) 단언이 `tokA`·`tokB`·자격 증명 없음에서 같은 요청에 대해 같은 digest임; `Register as unconfirmed`가 `CredentialsMissing`·`AccessDenied`를 서버 관찰로만 기록; 이벤트 payload·canonical 바이트·content write·영수증·`WorkbenchError` 문자열·모든 오류의 `{:?}`에 심은 값 부재.
  - `crates/application/src/testkit/conformance/persistence/connector_credentials.rs`(새 공용 시나리오, `persistence.rs`에 등록, memory·PG·Turso) — 인증 문서 등록 성공과 401 반향 뒤 `Register as unconfirmed`를 commit한 다음 ledger의 모든 이벤트(metadata·payload·canonical)·content store 값·영수증 바이트를 훑어 심은 값 부재, `CredentialsMissing` 미확인 자료의 codec 재구성 동일.
  - `crates/adapters/tests/connector_credentials.rs`(새, `required-features = ["connector", "connector-fake"]`; dev-dependency로 workspace `tracing-subscriber` 추가) — 실제 `WebFetcher`와 엔트리 1 in-process 가짜(`fake.rs`)로: 헤더 민감 표시(`build()`된 요청 검사), 허용 밖 redirect 대상 요청 0, 401 echo·200 echo, 원자 rename 회전 루프 중 N개 동시 가져오기가 서버에서 관찰한 토큰이 항상 완전한 A 또는 B; **TRACE 수준 모든 target**(reqwest·hyper·h2 포함)의 span·event 필드와 메시지를 기록하는 캡처 layer를 `tracing::subscriber::set_default`로 current-thread 런타임에 설치하고 심은 값 부재와 reqwest/hyper 이벤트가 캡처됐음(양성 대조), connector 코드가 엔트리 2 issue 태그 외 필드를 만들지 않음을 단언. 이 캡처는 `tracing_opentelemetry`가 span 속성으로 내보내는 입력 전체이므로 OTel 속성 오라클이다.
  - `crates/server/tests/connector_credential_access.rs`(새) — HTTP로 미리보기·`Register`·`Register as unconfirmed`·S-05 읽기(성공·자격 증명 없음·거부·echo)의 모든 응답 본문과 오류 본문, SSE 프레임, 같은 TRACE 캡처 layer 아래의 서버 로그·span(`observe::command`의 `command` span 존재가 양성 대조)에 심은 값 부재; 엔트리 1 `online_material_access.rs`의 `OnlineSourcesWire`·미리보기·`MaterialWire.online` key-set 단언 무변경 통과; 비구성원 `not found`에서 credential 읽기 0.
  - CLI: `connectors check` 출력·stderr에 심은 값 부재, 사유별 고정 줄, exit code.
- [ ] 엔트리 1 가짜 connector(`crates/adapters/src/connector/fake.rs`, 엔트리 2의 `headers`·`body_base64` 확장 위) — 문서 설정(`PUT /__control/documents/{path}`)에 `accept_bearer: [..]`(설정되면 `Authorization: Bearer` 값이 목록에 있을 때만 정상 응답, 아니면 401), `hold_ms`(인증 검사 전 대기), `echo_authorization: true`(401 본문·`WWW-Authenticate`·`Set-Cookie`에 제시 토큰 반향; 200이면 본문·ETag에 반향)를 더하고, `GET /__control/auth/{path}` → `{accepted, rejected, missing, pending}`(개수만, 토큰 미반향). 엔트리 1 hit 계수는 그대로.
- [ ] `docker-compose.yml`(줄 추가만) — 엔트리 1 `connector-fake` 블록의 network alias에 `auth-docs.connector-fake.test` 한 줄; 최하단 `volumes:`에 `connector-secrets-e2e:`, `connector-secrets-turso-e2e:`; `app-e2e`·`app-e2e-turso`에 `IDEAPOT_CONNECTOR_SECRETS_DIR: /run/secrets/ideapot-connectors`와 엔트리 1이 만든 `volumes:` 목록에 해당 볼륨 `:/run/secrets/ideapot-connectors:ro`; `playwright`·`playwright-turso`에 같은 볼륨을 `/connector-secrets`(rw)로, env `IDEAPOT_E2E_CONNECTOR_SECRETS_DIR: /connector-secrets`, CLI 점검용 `IDEAPOT_CONNECTOR_SECRETS_DIR: /connector-secrets`와 `IDEAPOT_CONNECTORS_CONFIG: /config/connectors-e2e.json`. `daemon`·`app`·`demo-seed`에는 넣지 않는다(운영 배선은 runbook의 override; D3 daemon 무관).
- [ ] `e2e/connector-credentials.spec.ts`(새, `existing` 등록), `e2e/support.ts`(새 helper `connectorSecret(name, value | null)` — 같은 디렉터리의 임시 파일에 mode 0o600으로 쓰고 `renameSync`로 원자 교체, null이면 삭제; `fakeAuthStats(path)`, `captureResponses(page)` — 모든 응답 본문 텍스트 수집; 엔트리 1 `fakeDocument`·`fakeHits`·`onlinePreview`·`onlineRegister`와 기존 `signIn`·`noLeaks`·`probe`·`events`·`run`·`ready` 재사용) — 심은 값은 실행마다 무작위, 커밋하지 않는다. 실패 화면 단언은 `describe()` 문장으로 한다(틀 문구는 엔트리 1·2가 확정한 것). **정확히 3 tests**:
  1. 파일 없음에서 `fake-auth-docs` 미리보기 → `The connection has no usable credentials`, auth stats 전부 0·hit 0(요청 자체가 없음) → `tokA` 설치 → 미리보기 성공(accepted 1) → 등록 → S-05 출처 표시 → 가짜 문서가 `tokB`만 허용 → 미리보기 `The source denied access`(rejected 1, 재시도 없음) → `tokB` 파일 교체(재시작 없음) → 미리보기 성공(accepted 2). 매 단계 `noLeaks(page,[tokA,tokB])`, 수집한 모든 응답 본문·SSE probe 이벤트에 부재; `run(["connectors","check"])` 출력에 `fake-auth-docs: credential ready`가 있고 토큰 부재.
  2. 두 구성원(등록자·다른 구성원; 엔트리 2 fixture의 연결별 동시 2 안) 동시성: `hold_ms`로 첫 구성원의 요청을 서버에 붙잡은 상태(auth stats `pending` 1 확인)에서 허용을 `tokB`로 바꾸고 파일을 `tokB`로 교체 → 첫 요청은 401 뒤 재읽기·재시도로 성공(rejected 1·accepted 1), 그 사이 둘째 구성원의 미리보기도 `tokB`로 성공; 두 화면 모두 확정 결과이며 서로의 등록자 전용 자료가 보이지 않음; 누출 검사.
  3. 적대적 제공자: 401 반향 문서의 미리보기(`Could not fetch: The source denied access.`) → `Register as unconfirmed` → S-05 `Unconfirmed: The source denied access`만, 200 반향 문서 미리보기 → `Could not fetch: The source sent a response that could not be read.`이며 저장 0; 모든 표면 누출 검사; 파일을 0644로 바꾸면 `Could not fetch: The connection has no usable credentials.`이고 CLI 점검이 `permissions too open` 사유를 출력.
- [ ] `docs/connector-credentials.md`(새 runbook), `README.md`(엔트리 1 온라인 자료 절에 runbook 링크 한 줄 추가와 e2e 수치 줄을 **64 spec files / 63 baseline / stack당 176 tests**로 갱신 — 사용자 Observability 절·그 hunk는 건드리지 않음), `.gitignore`(추가만: `/secrets/`) — runbook: 소유(운영자), 설정 예시(`auth`, `allow_http_credentials`, version 2), compose 배선 두 방식(아래 Design Notes)과 운영 `app` override 예시, 파일 권한(`chmod 0600` 또는 `0640`, k8s `defaultMode: 0440`), 회전 절차(같은 디렉터리의 임시 파일 → `mv` 원자 교체, 새 값 확인 → 제공자에서 이전 값 폐기), 폐기·유출 대응(제공자에서 폐기 → 파일 교체 → `connectors check`), 실패 문장의 의미, 무엇이 기록되지 않는지, `RUST_LOG=trace`에서도 헤더가 가려지는 근거와 한계(외부 OTel collector 설정은 범위 밖).
- [ ] `_bmad-output/initiative-ideapot-shared-context/deferred-work.md` — 추가만: (a) `otel.rs`의 전역 span 속성 거부 processor(`authorization`·`cookie`·`url.query`·`url.full` 키 제거)는 사용자 관측 작업 커밋 뒤 별도 작업, (b) base64 등 변형된 secret 반향 탐지, (c) 실제 제공자별 401/403 분류 검증(D9 hitl).

**Acceptance Criteria:**

- Given 운영자가 secret 파일을 두고 연결 설정이 이름만 가리킬 때, when 구성원이 인증 문서를 미리보거나 등록하면, then 그 가져오기마다 파일을 새로 읽은 값이 민감 표시 헤더로 그 연결의 허용 origin에만 전송되고, 파일을 원자 교체하면 재시작 없이 다음 가져오기가 새 값을 쓴다.
- Given 파일 없음·불량·제공자 거부·회전 경쟁, when 가져오면, then 결과는 `CredentialsMissing`·`AccessDenied` 고정 문장(엔트리 2 규약: 쓰기 0, `Register as unconfirmed`만 미확인 기록)이거나(경쟁은 1회 재시도로) 성공이며, 어느 경우도 '없음'으로 보이지 않고 새 이벤트 종류는 없다.
- Given 실행마다 무작위로 심은 secret, when 성공·실패·반향·동시성 경로를 모두 거치면, then 그 값(및 base64·percent 형태)이 ledger 이벤트·content store·영수증·DTO·SSE·TRACE 로그·span 필드·오류 문자열·CLI 출력·DOM 어디에도 없고, 각 검사 표면은 기대 내용이 있음이 함께 단언된다.
- Given 비구성원·제거된 구성원·응답 유실 replay, when 요청하면, then secret 읽기와 외부 요청이 모두 0이다.
- e2e는 엔트리 2 후 63 / 62 / 173에서 spec 1개·test 3개를 더해 **64 spec / 63 existing / backend stack당 176 tests**이며, 두 backend에서 외부 네트워크 없이 통과한다. 새 golden은 정확히 하나다.

## Implementation Notes

baseline `bb77ceb`(11.1·11.2 커밋 뒤)의 실제 이름에 맞춰 구현했다. 계획의 보안·행동 계약(Intent Contract)은 모순 없이 그대로 지켰고, 계획과 달라진 점은 아래 Plan Change Log에 적었다.

**재확인한 이름(11.1·11.2 이후).** `ConnectorPorts { commit, reads, access, fetch, ids, content, admission, clock }`는 그대로이고 자격 증명 port는 `ConnectorFetchPort::credentials()`로 닿는다(`AppState`·`ConnectorPorts` 리터럴 변경 없음). 서비스는 wire DTO를 직접 받으므로(11.1) 자격 증명 단계는 세 명령(`preview`·`register`·`import_again`)이 모두 지나는 `services/connector.rs::attempt` 한 곳에 들어갔다. admission은 프로세스 static + `ConnectorPorts.admission`(11.2)이라 허가(`admit`) 하나가 파일 읽기와 재시도를 함께 덮는다. 정규화는 `normalize_address`/`admit` 분리(11.1)를 그대로 쓰므로 비구성원·replay·정책 거절은 `attempt`에 닿기 전에 끝난다.

**파일(층별).**
- domain: `source.rs`(`ConnectorIssue::CredentialsMissing`: 태그·`describe()`·canonical), 새 golden 정확히 하나 `workbench_material_registered_web_credentials_missing.canonical.hex`(기존 hex 불변), `tests/workbench.rs`(고정표에 행 추가)·`tests/workbench_golden.rs`(사례 추가). decode 검증(`try_from`)은 새 값을 다른 issue와 같게 다룬다(`ConnectionNotConfigured`만 저장 금지).
- application: `ports/connector.rs`(`ConnectorSecret`·`CredentialProblem`·`SecretFileName`·`ConnectorCredentialPort`, `ConnectorFetchPort::credentials()`, `WebFetchRequest.credential`, `FetchedBody::echoes`), `connectors_config.rs`(v2, `ConnectorAuth`, `WebConnection.auth`·`allow_http_credentials`), `services/connector.rs`(`attempt`·`fetch_once`), `lib.rs`, `testkit/connector_stub.rs`(스크립트 credential store·제공자 인증·횟수 기록·반향 모드), `testkit/inspection.rs`(`secret_forms`·`assert_secret_absent` 공용), conformance `persistence/connector_credentials.rs`(새; `connector_failures` 시나리오 끝에서 `Box::pin`), 테스트 `tests/connector_credentials.rs`(13), 기존 테스트·conformance의 설정 문자열을 v2로.
- adapters: `connector/credential.rs`(`FileCredentialStore`·`SecretsDirProblem`), `connector/auth.rs`(`bearer` = 코드베이스에서 `expose()`를 부르는 유일한 production 지점; 소스 스캔 단위 테스트가 고정), `connector/web.rs`(hop마다 헤더·http 가드·성공 echo 방어), `connector/fake.rs`(`accept_bearer`·`hold_ms`·`echo_authorization`·`GET /__control/auth/{path}`), `Cargo.toml`(`connector` feature에 `tokio/io-util`, dev-dependency `tracing-subscriber`에 `tracing-log` feature), 테스트 `tests/connector_credentials.rs`(7)·credential 단위 7·auth 단위 2.
- server: `connectors.rs`(`connector_from_path(path, secrets_dir)`; `main.rs`는 건드리지 않았다 — `connector_from_env`가 두 env를 읽는다), `tests/connector_credential_access.rs`(1), `sse/tests.rs`(1).
- cli: `connectors check`(`connectors_check.rs`, 단위 4), `Cargo.toml`(adapters `connector` feature).
- e2e·compose·문서: `config/connectors-e2e.json`(v2 + `fake-auth-docs`), `e2e/connector-credentials.spec.ts`(3 tests), `e2e/support.ts`(`connectorSecret`·`fakeAuthStats`·`captureResponses`, `FakeDocument`에 세 키), `e2e/playwright.config.ts`(testMatch), `docker-compose.yml`, `docs/connector-credentials.md`, `README.md`, `.gitignore`, `deferred-work.md`.

**사용자 WIP 공유 파일의 내가 바꾼 줄(오케스트레이터가 snapshot→현재 diff로 stage).** `docker-compose.yml`: connector-fake alias 한 줄; `app-e2e`·`app-e2e-turso`에 `IDEAPOT_CONNECTOR_SECRETS_DIR` env와 `connector-secrets-*:/run/secrets/ideapot-connectors:ro` 볼륨; `playwright`·`playwright-turso`에 env 세 줄(`IDEAPOT_E2E_CONNECTOR_SECRETS_DIR`·`IDEAPOT_CONNECTOR_SECRETS_DIR`·`IDEAPOT_CONNECTORS_CONFIG`)과 `connector-secrets-*:/connector-secrets` 볼륨; 최하단 `volumes:`에 두 볼륨(모두 줄 추가). `README.md`: e2e 수치 문장(63/173 → 64/176), `connector-credentials.spec.ts` 설명 한 줄, 연결 설정 문단의 `version: 1` → `2`와 `auth` 서술(옛 문장이 틀려져 최소 수정), runbook 링크 문단. `.gitignore`: `/secrets/` 한 줄 추가. `Cargo.lock`: adapters dev-dependency `tracing-subscriber`의 `tracing-log` feature로 lock이 갱신됐다(`tracing-log 0.2.0`은 이미 lock에 있는 crate). `crates/server/Cargo.toml`·`main.rs`·`otel.rs`·`.env.example`·`xtask`는 건드리지 않았다.

**결정(계획이 열어 둔 것·보수적 선택).**
- **읽기 시점.** `attempt`는 admission permit을 잡은 뒤에야 파일을 읽는다. permit은 재시도까지 하나가 덮는다(구성원 빈도 창에 시작 하나).
- **재시도 마감(리뷰 후 정정: ClockPort 산술 제거).** 단조 마감 하나(`tokio::time::Instant`)가 읽기·요청·재읽기·재시도를 모두 덮는다. 남은 시간이 0이면 재시도하지 않고 `AccessDenied`를 유지한다. 재시도의 `WebBudget.timeout_ms`는 남은 시간이다. 재읽기 실패(파일 삭제·불량)는 첫 거부 관찰을 유지한다(`AccessDenied`).
- **echo 방어 위치.** `FetchedBody::echoes`(본문·`etag`·`final_address`의 secret 바이트) 하나를 어댑터(계획 위치)와 서비스 `fetch_once`가 함께 쓴다. 서비스 쪽은 다른 port 구현(엔트리 7·9)이나 stub이 반향해도 아무것도 저장되지 않게 하는 깔때기다.
- **`ConnectorSecret::appears_in`.** 계획의 `expose`·`same_value`에 반향 탐지용 `appears_in(&[u8])`를 더했다(값을 내보내지 않는다).
- **FileCredentialStore 검사 순서(리뷰 후 정정).** 파일을 먼저 `O_NONBLOCK`으로 열고(심볼릭 링크 허용) 열린 fd로 판정한다: `/proc/self/fd/<fd>` 실제 경로가 디렉터리 안 → 정규 파일 → 모드 → 크기(줄바꿈 포함 8192 초과는 `TooLarge`) → `take(8193)` 읽기 → 개행 하나 제거 → `ConnectorSecret::new`. 디렉터리는 canonical이고 그룹·기타가 쓸 수 없어야 한다.
- **설정 오류 문장.** 계획의 고정 문장에 기존 접두사 `connectors config: `를 붙였다(`connectors config: connector {id}: invalid secret file name` 등; 모든 파서 오류가 같은 접두사를 쓰므로 시작 로그 표면이 하나다). `none`에 `secret_file`이 있으면 `unsupported auth scheme`, `bearer`에 `secret_file`이 없으면 `invalid secret file name`이다. `allow_http_credentials: true`가 `none` 연결에 있어도 거절하지 않는다(무해).
- **stub 제공자 인증.** 허용 집합은 `auth: bearer` 연결에만 적용된다(`auth: none` 연결의 요청은 허용 집합과 무관하게 `Presented::Missing`으로 기록되고 판정되지 않는다).
- **`connectors check`.** 인자는 정확히 `check`, 설정·사용법 오류 exit 2, 준비 안 됨·디렉터리 문제 exit 1. 디렉터리 미설정은 CLI 고정 문장(`connector secrets directory is not set (IDEAPOT_CONNECTOR_SECRETS_DIR)`), 디렉터리 불량은 시작 실패 문장을 stderr로 쓴다.
- **server 테스트.** 11.1 `online_material_access.rs`와 같이 HTTP 소켓이 아니라 server function을 직접 호출한다(기존 방식 유지). SSE는 프레임이 종류·cursor뿐임을 `sse/tests.rs` 단위 테스트로 `CredentialsMissing` 등록에 대해 고정했다.
- **TRACE 캡처(adapters).** `reqwest`는 `log` 크레이트로만 쓰므로 dev-dependency `tracing-subscriber`의 `tracing-log` feature로 브리지해 `reqwest`·`hyper_util` 이벤트를 양성 대조로 캡처한다. 캡처는 이 테스트 binary의 유일한 전역 subscriber이고, fake 서버는 별도 스레드 런타임에서 돈다. `hyper` 자체는 tracing feature가 꺼져 있어 `hyper_util`(연결·풀)이 캡처 대상이다. 헤더 민감 표시는 `auth.rs` 단위 테스트(`Debug` = `Sensitive`, `build()`된 요청의 `is_sensitive()`)가 고정한다.

**테스트.** 신규 42개 + 확장: application `connector_credentials` 13, ports 단위 5, 설정 단위 1(+기존 케이스 v2), conformance `connector_credentials` 시나리오 1(memory·Turso·PG 모두 통과: persistence_conformance 1, Turso 7, PG 1), adapters `connector_credentials` 7·credential 단위 7·auth 단위 2, server `connector_credential_access` 1·sse 1·connectors 1, cli 4, domain 고정표 행·golden 사례 1개 추가(domain 129+ 통과, 새 golden 1·기존 hex 변경 0). 변이 확인: echo 방어·`same_value`·남은 시간 검사·재읽기 조건을 각각 끄면 해당 테스트가 실패함을 한 번씩 확인했다(서비스 4곳, 어댑터 echo 1곳).

**e2e.** `connector-credentials.spec.ts` 정확히 3 tests(64 spec / 63 existing / stack당 176; README 수치 63/173에서 +1/+3). PG 게이트 override로 `connector-credentials`·`online-material`·`connector-failures` 10 tests 통과, `connector-credentials` `--repeat-each=4` 12 tests 통과, `topic-workbench`·`sharing`·`attachments`·`live-updates` 6 tests 통과. Turso e2e 프로필과 전체 suite는 실행하지 않았다(conformance만 Turso 통과). 첫 e2e 빌드에서 11.2 코드의 `hyper::Error::is_parse_too_large`가 `hyper`의 `server` feature 없는 빌드(운영 `ideapot-server --features otel`)에서 컴파일되지 않음을 발견해 `is_parse()` 하나로 고쳤다(`is_parse`가 head 길이·status 오류를 모두 포함; 로컬 워크스페이스 빌드는 connector-fake가 feature를 켜서 가려져 있었다).

## Plan Change Log

- 2026-11-11 구현 중 변경: 계획 작성 시점(11.1·11.2 이전)의 이름을 코드에 맞춰 바꿨다 — `ConnectorFetchPort::credentials()`(계획 그대로), `WebFetcher::new(config, FileCredentialStore)`와 `with_credentials`(계획의 "WebFetcher가 store를 소유"), `connector_from_path(path, secrets_dir)`(main.rs 변경 없음), wire DTO를 서비스가 직접 받는 구조에 맞춘 단일 `attempt` 깔때기.
- `ConnectorSecret::appears_in`·`FetchedBody::echoes` 추가, echo 방어를 어댑터와 서비스 깔때기 양쪽에 둠(계획은 어댑터만).
- `ConnectorsConfig` 오류 문장에 `connectors config: ` 접두사 유지, `SecretFileName`은 `ports/connector.rs`에 정의(config가 import).
- 재시도 마감은 `ClockPort` 기반 남은 시간(`WebBudget.timeout_ms` 축소 복사)으로 구현.
- `FileCredentialStore`: `open(config, dir)`·`from_env`·`unconfigured()`; 디렉터리 문제는 `SecretsDirProblem`(NotSet/NotUsable, 같은 고정 문장). 열린 핸들 `metadata`로 판정.
- 공용 testkit `inspection::{secret_forms, assert_secret_absent}`를 application 안에 더해 application·server·conformance 테스트가 공유(adapters 테스트는 testkit feature 없이 자체 사본).
- `README.md`의 연결 설정 문단을 v2로 고침(계획의 "링크 한 줄과 수치 줄만"보다 한 문단 더).
- 11.2의 `malformed_head`가 `hyper::Error::is_parse_too_large()`(hyper `server` feature 필요)를 써서 fake 없는 운영 빌드가 깨짐 → `is_parse()`로 교체(동작 동일: `Kind::Parse(_)` 전체).
- 리뷰 반영(Review Triage Log): open-first containment, 금지 값 집합·형태 열거 단일화, 단조 마감(`tokio::time`), 디렉터리 쓰기 가능 거절(`SecretsDirProblem::Writable`), `.dockerignore`, 전 crate 소스 스캔.
- 새 외부 crate 없음: `tracing-subscriber`는 workspace 선언 crate(dev-dependency, `tracing-log` feature만 추가; `tracing-log`는 이미 lock에 있음).


## Review Triage Log

2026-11-12 리뷰(gpt-6.1-sol, glm-5.3) 처리 — 모두 코드에서 확인한 뒤 반영:
- S1 [P1] 열린 파일에 containment 결합: 이제 파일을 **먼저 `O_NONBLOCK`으로 연 뒤** `/proc/self/fd/<fd>`의 `readlink`(rename으로 교체된 파일의 ` (deleted)` 접미사 제거)가 정규화된 디렉터리 안인지, 이어서 같은 fd의 `fstat`(정규 파일·모드·크기)를 판정한다. 경로 canonicalize→재열기 구조를 없앴다. 시험 가능한 seam `verify_opened(&File, dir)`; 단위 테스트: 밖에서 연 파일은 사전 검사 없이도 `OutsideDirectory`, 디렉터리 구성요소를 밖으로 바꾼 링크, FIFO 교체(2초 timeout 안에 `NotRegularFile`), 열린 뒤 rename으로 교체된 파일은 완전한 옛 값. deferred-work의 TOCTOU 항목은 삭제했다. 첫 구현의 canonicalize(/proc/self/fd) 방식이 회전 중 `Unreadable`을 내는 것을 동시 회전 테스트가 잡아 `readlink`로 바꿨다.
- S2 [P1] 재시도 응답은 옛 값 A와 새 값 B를 모두 금지 값으로 검사한다(`fetch_once(..., forbidden)`). 회귀: 거부→회전→옛 토큰 반향.
- S3 [P1/P2] `web.rs`는 매 hop 요청 전에 hop 주소(원문·percent 해제본)에 secret의 어느 형태든 있으면 요청하지 않고 `InvalidResponse`로 끝낸다. 테스트: 같은 origin redirect의 경로에 모든 형태(원문·percent)를 실어도 hop 요청 0, near miss는 정상.
- S4 [P1, 축소] 형태 열거를 `ports/connector.rs::secret_forms` 한 곳으로 옮겨 가드(`ConnectorSecret::appears_in_field`: ETag·최종 주소·hop URL, percent 해제 포함, 어댑터·서비스 양쪽)와 테스트 helper(`inspection::secret_forms`, 어댑터 테스트)가 공유한다. 본문은 계속 verbatim만(승인된 이월). 테스트: 모든 형태의 ETag·주소·Location 거절, 마지막 글자만 바꾼 near miss 통과, 본문의 변환 반향은 통과(이월 고정).
- S5 [P2] 마감: 서비스 `attempt`가 `tokio::time::Instant` 마감 하나(`web.timeout_ms`)를 만들고 첫 읽기·첫 요청·재읽기·재시도를 모두 `timeout_at`으로 자른다(ClockPort 산술 제거; 시계가 멈추거나 역행해도 총 시간 ≤ 한도). 첫 읽기가 시간 안에 안 끝나면 `CredentialsMissing`(요청 0), 재읽기가 늦으면 첫 거부 유지, 재시도가 한도를 넘으면 `TimedOut`. 재시도 `WebBudget.timeout_ms`는 남은 시간이다. 모순된 주석을 고쳤다. 테스트(`start_paused`): 남은 시간 [3000, 3000/2000/10], 느린 재읽기, 느린 첫 읽기, 거짓 시계.
- S6 [P3] `open()`은 그룹·기타가 쓸 수 있는 디렉터리(`mode & 0o022`)를 `SecretsDirProblem::Writable`(고정 문장)로 거절. 0755·0750·0700 통과, 0775·0777·1777 거절. runbook 갱신. e2e named volume(0755 root)·k8s 마운트 모양은 통과한다.
- S7 [P1] `.dockerignore`에 `secrets`·`/secrets`·`**/secrets` 추가, runbook에 "Git·Docker build context 밖" 문장.
- S8 [P3] 소스 스캔 테스트를 모든 crate·xtask의 `src` 트리로 넓히고 허용 목록(auth.rs, testkit/connector_stub.rs)을 명시했다(새 호출 지점은 실패).
- T1 e2e 누출 오라클이 모든 인코딩 형태(`secretForms`)로 응답·DOM·SSE·CLI를 검사하고, 각 표면에 기대 내용이 있음(응답 본문 문자열, SSE 프레임 ≥1)을 먼저 단언한다. T2 `http` 자격 증명 런타임 가드는 `web.rs` 단위 테스트가 파서를 우회해 직접 검증(가드 없는 대조군은 `ProviderError`). T3 `from_env` 삭제. T4 `CredentialsMissing`이 admitted start로 세어짐(창 1, 두 번째 미리보기는 읽기 0). T5 어댑터 테스트는 공유 `secret_forms`. T6 import-again digest의 세 상태(A·B 손 오라클, 파일 없음=batch 0, 파일 삭제·폐기 뒤 같은 요청 replay). T7 `connectorSecret`은 실패 시 staged 파일을 지우고 `connectorSecretsCleanup`이 `.staged-*`까지 정리한다.
- 이월(구현 안 함): 본문 텍스트의 변환 에코 탐지, 실제 HTTP middleware 서버 테스트, 제공자별 분류, 전역 OTel span 필터.

2026-11-12 최종 리뷰 반영(11.3):
- A3 [P1] 구성원이 입력한 **첫 주소**가 credential을 어떤 형태로든 담으면 어댑터(`redirects == 0`)와 서비스 `fetch_once` 모두 기록 불가 `Refused`(정책 거절)로 끝낸다(요청 0, DTO·ledger·content에 주소 없음). redirect hop만 `InvalidResponse`다.
- A4 [P1] `WebFetchRequest.forbidden`(이번 가져오기에서 읽은 모든 credential)을 도입해 어댑터가 **모든 hop**을 전부에 대해 검사한다(회전 뒤 옛 값 A로의 redirect 포함). 서비스는 재시도에 `[A, B]`를 넘긴다.
- A5 [P1] `secret_forms`에 대문자 hex, `:`·`-`·공백 구분 hex, base32(대소문자·패딩 유무)를 추가하고 percent 해제를 고정점까지(최대 4회) 반복한다. 구조적 수정: `auth: bearer` 연결에서는 제공자 ETag를 버전 표지로 쓰지 않고 항상 콘텐츠 digest를 쓴다(서비스 `attempt`가 `etag = None`). 무인증 연결은 ETag 그대로. 테스트는 다른 도구로 손으로 만든 표본(대문자 hex, base32, 이중·삼중 percent)을 포함하고 e2e `secretForms`도 같은 집합이다. runbook·README 갱신.
- A6 [P2] `/proc/self/fd` 링크를 **수정 없이** 먼저 판정하고, ` (deleted)` 접미사는 열린 파일의 `nlink == 0`(실제로 unlink됨)일 때만 제거한다. 테스트: `<dir> (deleted)`라는 이름의 실제 바깥 파일은 `OutsideDirectory`.
- A7 [P2] `WebFetchRequest`에서 `Clone, Copy`를 제거(`Debug`만).
- A8 [P3] `open()`에서 연 디렉터리 핸들을 보관하고 **매 읽기**마다 `fstat`로 그룹·기타 쓰기 가능 여부를 다시 판정한다(`PermissionsTooOpen` → 서비스에서 `CredentialsMissing`). 테스트: 열린 뒤 chmod.
- A9 [P2] 인코딩 형태는 길이 8자 미만이면 찾지 않는다(원문은 항상 찾음): 1바이트·짧은 secret이 base64 조각 1글자로 무고한 주소를 거절하던 문제 해소. 계약의 최소 길이는 그대로이며 짧은 secret은 원문 일치로만 방어된다(runbook에 긴 무작위 토큰 권고).
- 이월(기록만): 전송 계층 진단(`hyper_util` TRACE의 host/port)은 13.11의 OTel deny processor 소관. 사용자 승인 필요 두 건(ETag·최종 주소·hop 부분 철회 이월, 쓰기 가능 secrets 디렉터리 시작 거절)은 그대로 둔다.

## Design Notes

**왜 env가 아니라 파일인가.** env 값은 재시작 없이 바뀌지 않고 `docker inspect`·`/proc/<pid>/environ`·자식 프로세스로 퍼진다. 파일을 가져오기마다 읽으면 회전이 파일 교체 하나로 끝나고, 값의 수명이 요청 하나로 줄어든다. 읽기 비용은 8 KiB 이하 metadata+read로 가져오기 예산에 비해 무시할 수준이다. 캐시가 없으므로 "오래된 secret" 상태가 존재하지 않는다.

**compose 배선 두 방식과 함정.** (1) 디렉터리 bind/named volume을 `/run/secrets/ideapot-connectors`에 `:ro`로 마운트(권장, e2e가 이 방식): 호스트에서 `mv`로 원자 교체하면 컨테이너가 다음 읽기에서 새 inode를 본다. (2) compose 최상위 `secrets: { fake-auth-docs-token: { file: ./secrets/fake-auth-docs-token } }`과 서비스의 `secrets:`(`IDEAPOT_CONNECTOR_SECRETS_DIR=/run/secrets`): 단일 파일 bind mount라서 호스트의 rename 교체는 컨테이너에 보이지 않는다(마운트가 이전 inode를 잡음) [INFERENCE: Docker 단일 파일 bind mount의 알려진 동작; 착수 시 compose 버전에서 확인]. 이 방식의 회전은 제자리 덮어쓰기(짧은 부분 읽기 창 — 부분 값은 `AccessDenied` 뒤 다음 시도에서 회복) 또는 `docker compose up -d --force-recreate app`(재시작)이다. runbook은 둘 다 설명하고 무재시작 회전에는 (1)을 권한다. 컨테이너는 현재 root로 실행되므로 호스트 0600 파일을 읽을 수 있다.

**회전·동시성 의미.** 가져오기 하나 = 읽기 하나 = 값 하나다. 원자 교체 아래에서 각 읽기는 완전한 이전 값 또는 새 값을 본다. 두 구성원이 회전 중 동시에 가져오면 각자 자기 값으로 독립 판정된다: 둘 다 제공자가 받아들이면 둘 다 성공, 이전 값이 이미 폐기됐으면 그 요청은 재읽기 → 새 값 재시도로 회복하고, 재읽기도 같은 값이면(운영자가 아직 파일을 바꾸지 않음) `AccessDenied`다. 진행 중 요청은 취소하지 않는다. 재시도는 가져오기당 최대 1회이고 엔트리 2 admission 허가 하나 안에서만 일어나 회전 중에도 요청 폭주가 없다. 등록 명령의 멱등성은 secret과 무관하다(digest에 없음): 같은 요청을 다른 값으로 재시도해도 replay가 먼저이므로 다시 가져오지 않는다.

**엔트리 2의 "자동 재시도 없음"과의 관계.** 회전 경쟁 재시도는 같은 자격 증명으로의 반복이 아니라 파일에서 새로 읽은 **다른** 값으로의 1회 시도이며, 같은 admission 허가·같은 마감 안에서만 일어나므로 엔트리 2가 막으려던 응답 시간 증가·요청 폭주·비결정성을 만들지 않는다(값이 같으면 0회). 대안(재시도 없음)을 고르면 회전 창의 가져오기 하나가 `AccessDenied`로 끝나고, 엔트리 6 새로고침에서는 거짓 `MaterialAccessLost` 뒤 다음 성공의 `MaterialAccessRestored`가 남는다. 기본안 4.

**관측 제외를 어디서 강제하나.** `tracing_opentelemetry` layer는 tracing span 필드를 그대로 OTel 속성으로 바꾸고, `fmt` layer는 `RUST_LOG`가 허용하는 모든 target을 stdout에 쓴다(`otel.rs` 확인). 그러므로 (a) connector 코드가 필드를 만들지 않음(엔트리 1·2 규칙 유지), (b) secret이 `Display`·직렬화될 수 없는 타입, (c) `reqwest`·`hyper`가 `Debug`로 헤더를 찍을 때 `Sensitive`로 가리게 하는 `set_sensitive(true)`, (d) URL에 secret을 두지 않음(reqwest는 debug 수준에서 URL을 로그한다 [INFERENCE: reqwest 0.12 소스 기준]) 네 가지로 막고, TRACE 전체 target 캡처 테스트로 확인한다. 전역 속성 필터 processor는 `otel.rs`(사용자 미커밋)를 고쳐야 하므로 이 엔트리에서 하지 않고 deferred-work에 남긴다 — **사용자 확인 필요 항목**이다.

**왜 `CredentialsMissing`이고 `ConnectionNotConfigured`가 아닌가.** 티켓 verify는 secret 파일이 없으면 연결이 '설정 없음'으로 비활성이라고 쓰지만, 엔트리 2의 `ConnectionNotConfigured`는 기록된 자료의 연결 id가 설정에서 사라졌을 때만 쓰는 저장되지 않는 값이고, 새 요청의 미설정 연결은 엔트리 1 정책 거절이다. 설정은 있고 파일만 없는 경우를 그 둘로 보이면 운영자가 엉뚱한 곳(설정 파일)을 고친다. 이 계획은 `CredentialsMissing`(외부 요청 0의 사실상 비활성 연결; 서버 관찰이므로 `Register as unconfirmed`로 기록 가능)을 쓴다. 기본안 2.

**Teams client-credentials 계약(엔트리 10이 구현).** 설정 `auth: {"scheme":"oauth_client_credentials","token_url","client_id","client_secret_file","scope"}`(엔트리 10이 설정 version을 올려 추가; 그 전에는 모르는 scheme으로 시작 실패). client secret은 이 엔트리의 port로 교환마다 읽고 form body로만 보내며 token URL은 설정된 https origin 고정. access token은 `ConnectorSecret`으로만 다루고 프로세스 메모리의 연결별 캐시에만 둔다(DB·ledger·content store·파일·로그 금지). 캐시 항목은 만료(`expires_in` − 60초, `ClockPort`)와 client secret의 메모리 지문(프로세스 무작위 키의 HMAC-SHA-256, 비교 전용)을 가지며, 파일 값의 지문이 바뀌면 캐시를 버리고 다시 교환한다. 연결별 single-flight(동시 가져오기가 한 번만 교환), Graph 401이면 캐시를 버리고 1회 재교환(기본안 4와 같은 예외). 토큰 endpoint 오류 본문은 저장·로그하지 않는다. 재시작하면 캐시가 사라지는 것이 의도다. Git(엔트리 7)·Slack(엔트리 9)은 이 엔트리의 `bearer`를 그대로 쓴다.

**CLI 점검 고정 줄**(`connectors check`): `{id}: no credential needed` / `{id}: credential ready` / `{id}: no credential — file not found` / `… — outside the secrets directory` / `… — not a regular file` / `… — permissions too open (allow owner and group read only)` / `… — empty` / `… — larger than 8192 bytes` / `… — contains characters other than visible ASCII` / `… — cannot be read`; 디렉터리 미설정 `connector secrets directory is not set (IDEAPOT_CONNECTOR_SECRETS_DIR)`. 시작 실패 문장: `connector {id}: invalid secret file name`, `connector {id}: credentials over http need allow_http_credentials`, `connector {id}: unsupported auth scheme`, `IDEAPOT_CONNECTOR_SECRETS_DIR must name a directory when a connector needs credentials`.

## Verification

구현 후 메인 검증자가 `local://impl-rules.md`의 환경·직렬 cargo 규칙으로 실행한다: `cargo check --workspace --all-targets --features ideapot-adapters/pg,ideapot-adapters/turso`; `cargo test -p ideapot-domain`(source 단위, workbench golden — 새 golden 1, 기존 hex 변경 0); `cargo test -p ideapot-application --lib --test connector_credentials --test online_material --test connector_failures --test persistence_conformance`; `cargo test -p ideapot-adapters --features connector,connector-fake --test connector_credentials --test connector_web --lib`; `cargo test -p ideapot-server`(모든 target, `--features test-kit` 포함, `connector_credential_access`와 엔트리 1·2 access·key-set 테스트 포함); `cargo test -p ideapot-cli`; PG·Turso persistence conformance; `cargo fmt --check`; touched crates clippy `-D warnings`; 라이선스 gate(새 crate 없음 확인); e2e(PG·Turso): 새 `connector-credentials.spec.ts`와 `online-material`·`connector-failures`, `topic-workbench`, `sharing`, `attachments`, `live-updates` 회귀, 이후 양 backend 전체 suite(64 / 63 / 176). 수동: `git diff docker-compose.yml .gitignore README.md crates/server/src/main.rs`에서 이 엔트리의 변경만 사용자 hunk와 분리되어 있는지, `otel.rs`에 이 엔트리의 diff가 없는지 확인한다.

## USER-DECISION DEFAULTS

1. 승인 D2 A: secret은 운영자 소유 연결 단위 값이고, 커밋되는 versioned 연결 설정(엔트리 1 `ConnectorsConfig`, 이 엔트리에서 version 2)은 `auth` 방식과 secret 파일 **이름**만 가지며 값은 `IDEAPOT_CONNECTOR_SECRETS_DIR` 아래 파일(compose secret 또는 커밋하지 않는 디렉터리)에만 있다. 구성원별 자격 증명·DB 암호화 저장·vault는 deferred-work다.
2. secret 파일이 없거나 쓸 수 없으면 새 `ConnectorIssue::CredentialsMissing`(`The connection has no usable credentials`; 외부 요청 0의 사실상 비활성 연결)이다. 엔트리 2 규약대로 미리보기·일반 등록은 쓰기 0이고 `Register as unconfirmed`만 이 이유로 미확인 자료를 남긴다. 티켓 verify 문구의 '설정 없음'(`ConnectionNotConfigured`)은 쓰지 않는다.
3. 가져오기마다 한 번 읽고 캐시하지 않는다. 회전은 원자 교체 하나로 다음 가져오기부터 적용되며 재시작·파일 감시가 없다. 진행 중 요청은 취소하지 않는다.
4. 제공자 거부(`AccessDenied`) 시 파일을 한 번 다시 읽어 값이 바뀌었을 때만 같은 admission 허가·마감 안에서 1회 재시도한다(회전 경쟁 흡수). 엔트리 2의 "자동 재시도 없음"에 대한 유일한 예외다(대안: 재시도 없음). 그 뒤의 거부만 `AccessDenied`이고, 새로고침의 접근 상실·회복 기록은 엔트리 6이 이 재시도 뒤 결과로 한다. `CredentialsMissing`은 원본 관찰이 아니므로 접근 상실로 기록하지 않는 것을 엔트리 6 기본안으로 넘긴다.
5. 파일 규칙: 디렉터리 안(링크 허용·밖 거부), 정규 파일, 모드에 그룹 쓰기·기타 권한 없음(0600·0640·0440 허용, 0644 거부), 1..=8192바이트, 끝 개행 하나 제거, 보이는 ASCII만.
6. `ConnectorSecret`은 `Debug`만 가려서 구현하고 `Display`·`Serialize`·`Deserialize`·`Clone`·`PartialEq`는 구현하지 않아 오용을 컴파일 오류로 막는다(가린 `Display`보다 엄격). `zeroize` 같은 새 crate는 쓰지 않는다.
7. 자격 증명은 엔트리 1 hop 재검사를 통과한 그 연결의 허용 origin에만 보내고, 허용 밖 redirect는 엔트리 1 정책 거절이며 env 프록시를 쓰지 않는다. `http` origin으로 자격 증명을 보내려면 연결별 `allow_http_credentials: true`(e2e 가짜 서버만)가 필요하다.
8. 성공 응답에 사용한 secret이 그대로 반향되면 저장하지 않고 `InvalidResponse`로 처리한다. 변형(base64 등) 반향 탐지는 deferred-work다.
9. OTel·로그 비노출은 connector 코드가 필드를 만들지 않음·타입·민감 헤더·TRACE 캡처 테스트로 강제하고, 사용자 미커밋 `otel.rs`는 고치지 않는다. 전역 span 속성 필터 processor는 사용자 관측 작업 커밋 뒤 별도 작업이다(사용자 확인 필요).
10. 인증 방식은 `none`·`bearer`(웹·Git·Slack)만 이 엔트리가 구현한다. Teams `oauth_client_credentials`(메모리 전용 토큰 캐시, 지문 기반 무효화, single-flight, 401 재교환)는 Design Notes 계약대로 엔트리 10이 구현한다.
11. 운영자 진단용 `ideapot-cli connectors check`를 더한다(값 없이 연결별 상태·사유만, exit 0/1/2). 웹 UI·CLI로 secret을 입력·조회하지 않는다.
12. compose는 e2e 두 프로필만 named volume으로 배선한다(Playwright가 rw로 무작위 토큰을 원자 교체, 앱은 ro). 운영 `app` 배선은 runbook의 override 예시로 두고 committed `app`·`daemon` 서비스는 바꾸지 않는다. 무재시작 회전에는 디렉터리 마운트를, compose 단일 파일 secret은 재생성 또는 제자리 덮어쓰기 회전을 안내한다.
13. 사용자 미커밋 파일 중 `docker-compose.yml`·`.gitignore`에는 줄 추가만, `README.md`에는 사용자 Observability 절 밖의 링크 한 줄 추가와 e2e 수치 줄 갱신만, `main.rs`는 엔트리 1 `WebFetcher` 조립 줄만 하고, runbook 본문은 새 `docs/connector-credentials.md`에 둔다. `otel.rs`·`.env.example`·`xtask`는 건드리지 않는다.
14. 새 browser spec 1개·정확히 3 tests로 엔트리 2 후 63 / 62 / 173에서 64 spec files / 63 existing / backend stack당 176 tests를 목표로 한다. 새 golden은 `CredentialsMissing` 미확인 등록 하나다.

## Auto Run Result

- status: built. 기준 revision `bb77ceb`.
- 게이트: fmt, clippy(workspace, s3, extract), workspace test 3008 passed, local/s3 blob, extraction, pg_ignored, conformance(memory/Turso/PG), xtask verify, wasm build/clippy, license 통과.
- e2e: README 기준 64 spec files / 63 `existing` / 176 tests per stack. 전체 실행 두 번(총 4 stage)에서 PG는 `invariant-impact.spec.ts:28`(page.goto 15 s timeout, 11.1·11.2에서도 기록된 부하 flake)만, Turso는 `topic-workbench.spec.ts:15`(90 s, 문서화된 전체 실행 한정 flake)와 한 번 `connector-failures.spec.ts:152`(알림 수를 폴링 없이 단언하던 11.2 테스트 경쟁 — `expect.poll`로 고침)만 실패했고 나머지 174/173은 통과했다. 실패한 스펙 `invariant-impact`·`connector-failures`·`connector-credentials`를 새 PG 스택에서 `--repeat-each=3`으로 돌려 신규 3 spec(connector-credentials)은 단독 2/3 순환 통과했다; 3번째 순환의 2개 실패는 11.2가 이월한 "e2e 스펙 간 구성원 시작 빈도 창 공유"(60회/60초)가 repeat 실행에서 드러난 것이고(`You have started too many imports recently`) 제품 결함이 아니다. 전체 stage에서는 발생하지 않았다.
- 새 golden 1개(`workbench_material_registered_web_credentials_missing`), 기존 golden byte-identical. 새 이벤트 variant·migration 없음.
- 리뷰: 구현자 sonnet-5.5와 다른 gpt-6.1-sol, glm-5.3(edge/intent/blind/gap, 두 chunk). P1 4건(심볼릭 링크 TOCTOU, 회전 뒤 이전 secret 에코, redirect URL에 secret 반사, `.dockerignore`의 secrets 누락)과 P2 마감 시간 포함 15개 PATCH 반영, 각 새 가드는 한 번 제거해 테스트 실패를 확인했다. 보류 항목은 `deferred-work.md`.
- 11.2에서 넘어온 결함 1건을 함께 고쳤다: 운영 Docker 빌드에서 `hyper::Error::is_parse_too_large`가 hyper `server` feature가 필요해 실패하던 것(`is_parse()`로 대체, 분류 동일).
- 환경: 사용자의 observability 작업은 커밋에서 제외했다. 공유 파일(README, docker-compose.yml, Cargo.lock, .gitignore)은 원본 기준 hunk 선택으로 이 스토리 hunk만 스테이징했다.
