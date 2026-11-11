---
title: 'Teams 대화 범위 connector'
type: 'feature'
ticket: '10'
created: '2026-11-11'
status: 'ready-for-dev'
baseline_revision: ''
route: 'full'
route_source: 'auto'
risk: 'high'
review: ''
review_source: ''
lenses_ran: []
review_loop_iteration: 0
followup_review_recommended: false
context:
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/epic-connector-inputs/epic-connector-inputs.md'
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/epic-connector-inputs/tickets.toml'
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/epic-connector-inputs/story-connector-credentials-plan.md'
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/epic-connector-inputs/story-connector-scope-plan.md'
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/epic-connector-inputs/story-connector-refresh-plan.md'
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/epic-connector-inputs/story-connector-slack-plan.md'
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/ux-ideapot-shared-context/EXPERIENCE.md'
warnings: ['oversized']
deferred: []
---

표기: Code Map에서 "확인"으로 적은 경로·심볼은 HEAD `dbc43f8`와 11.1 구현 중 working tree에서 직접 읽은 실제 코드다. 11.1 working tree에서 확인한 이름: `crates/domain/src/source.rs`의 `ConnectorKind::Web`, `SourceBoundary::{PublicWeb, ConnectionInternal}`(+`describe`), `ConnectorVersion::{ETag, ContentDigest}`, `OnlineFormat::{Markdown, PlainText}`, `ConnectorIssue`(8종 + `describe`), `ConnectorSource`, `connection_id_is_valid`, `version_is_unconfirmed(attachment, offline, connector)`, `MaterialRegistered::connector_is_consistent`; `crates/application/src/ports/connector.rs`의 `ConnectorFetchPort { config(), fetch_web() }`·`WebFetchRequest`·`WebFetchOutcome::{Fetched, Failed, Refused}`; `crates/application/src/connectors_config.rs`의 `SUPPORTED_VERSION = 1`·`ConnectorsConfig::{parse, empty, web}`·`NetworkPolicy`·`Origin`·`WebConnection`; `crates/adapters/src/connector/{web.rs(WebFetcher, guard resolver), address.rs, fake.rs(DocumentSpec, 제어 API)}`; `crates/application/src/services/connector.rs`(`ConnectorPorts`, `online_sources`, `preview_online_material`, `register_online_material`)와 `services/connector/{digest,normalize}.rs`; `crates/wire/src/connector.rs`의 `ONLINE_*` 문장 상수. **선행 계획 이름**(아직 코드에 없음): 11.2 `ConnectorIssue::ConnectionNotConfigured`, HTTP 결과 → issue 대응표, `ConnectorAdmission`, 공통 `connector` 예산 절; 11.3 `ConnectorSecret`(`expose`, `same_value`, `Debug` 가림, `Clone`·`Serialize`·`Display` 없음), `ConnectorCredentialPort`, `FileCredentialStore`, `SecretFileName`, `CredentialProblem`, `ConnectorIssue::CredentialsMissing`, 연결 설정 `auth`·`allow_http_credentials`, `IDEAPOT_CONNECTOR_SECRETS_DIR`, `connectors check`, adapter `connector/auth.rs`(헤더 조립의 유일한 `expose()` 지점), e2e helper `connectorSecret`, 그리고 Design Notes의 **Teams `oauth_client_credentials` 계약**(이 엔트리가 구현); 11.4 `DomainEvent::ConnectorScope(ConnectorScopeEvent::{ConnectorScopeGranted { kind: ConnectorKind, .. }, ConnectorScopeRevoked})`, 채널 범위 본문 `channel-scope-v1\n{channel id}`, `ConnectorSource.grant`, `MaterialRefs::scope_revoked()`, CLI `admin connector-scope … --channel`, helper `grantScope`; 11.5 `material_common_visible`의 connector 조건, `SourceNotSent`; 11.6 `MaterialUpstreamChanged`, `MaterialAccessRestored`, `refresh_online_material`, `adopt_online_material_version`, `body_sha256` 비교 규칙, helper `refreshOnline`·`adoptNewer`; 11.7 composite `ConnectorFetcher { web, git, slack }`, 연결 설정 v3; **11.9 (`story-connector-slack-plan.md`, 계획자 `Plan119Slack`가 직접 통지한 확정 이름, 파일 작성 중)**: `ConnectorKind::Slack`, `SourceBoundary::{PublicChannel, PrivateChannel}`(`Public channel`/`Private channel`), `OnlineFormat::Conversation`(`Conversation transcript`), `ConnectorIssue::DirectConversation`(`The conversation is a direct message`, 저장 불가), `ConnectorSource.conversation: Option<ConversationSource { unit: ConversationUnit::{Thread, Window}, scope, label, messages, speakers }>`, `ports/connector.rs`의 `ConversationScope::{Thread { channel, root }, Window { channel, from_micros, to_micros }}`·`FetchedConversation { channel_name, boundary, messages, system_messages_omitted }`·`FetchedMessage { speaker: SpeakerName::{Member, App, Unknown}, posted_at_micros, permalink, text, edited, deleted, reply_count, files }`·`ConnectorFetchPort::fetch_conversation(ConversationFetchRequest { connection: &ConversationConnection, scope, budget: &ConversationBudget, credential, permitted: &PermittedChannels }) -> ConversationFetchOutcome::{Fetched, Failed, Refused}`·`ConversationConnection::Slack(SlackConnection)`, renderer `services/connector/conversation.rs::render_conversation`, 서비스 `conversation_sources`·`preview_conversation`·`register_conversation`(key `RegisterConversation`, digest 접두 `conversation-material-v1`), provider별 `parse_thread_link`, input-budget v5 `conversation { max_messages, max_window_days, max_chars, max_response_bytes, timeout_ms, max_requests }`, wire `ConversationSourcesWire`·`ConversationPreviewRequestWire`·`ConversationPreviewWire::{Fetched, Unconfirmed}`·`ConversationRegisterWire`·`OnlineMaterialWire.conversation: Option<ConversationMaterialWire>`, S-05 문구 `Agreement in a message is not team agreement`·`Channel: {provider} conversation`·same-refusal `This conversation is not among the allowed sources.`, 새로고침 결과 `boundary_changed`, 연결 설정 v4 `kind: "slack"`, 가짜 Slack 포트 8093, helper `conversationPreview`·`conversationRegister`, spec `slack-conversation.spec.ts`(4 tests). 이 문서가 새로 제안하는 이름(`ConnectorKind::Teams`, `ConversationConnection::Teams(TeamsConnection)`, `TeamsFetcher`, `TokenCache`, `SecretFingerprint`, `parse_teams_message_link`, `teams_html_to_text`, 연결 설정 v5 `kind: "teams"`·`graph_origin`·`message_link_origin`·`auth.scheme: "oauth_client_credentials"`, 가짜 Graph 포트 8094, `/__control/teams/...`, `teams-conversation.spec.ts`, helper `fakeTeams*` 등)은 모두 **계획 전용**이다. 착수 시 11.1–11.9의 실제 구현을 다시 읽고 이름이 다르면 실제 이름을 따르되 아래 `<intent-contract>`의 행동·보안 계약을 보존하고 차이를 Implementation Notes에 적는다. 결정 D2·D3·D4·D5·D6·D7·D9는 사용자가 2026-11-11 권장안으로 승인했다.

<intent-contract>

## Intent

**Problem:** 11.9 뒤 Slack 채널 대화는 출처·발화자·시각·경계와 함께 등록되지만, 팀의 다른 대화 도구인 Microsoft Teams 채널 대화는 들어올 길이 없다. Teams는 Slack의 bearer 토큰과 달리 앱 client secret을 OAuth client-credentials 토큰 교환으로 바꿔 Graph를 불러야 하고(11.3이 계약만 남김), 본문이 HTML이며, 채널이 표준·비공개·공유 세 종류이고 1:1·그룹 chat이 같은 메시지 모델을 쓴다. 그대로 열면 client secret·access token이 로그·span·오류로 새거나, chat이 채널처럼 가져와지거나, HTML이 인용 블록 구조를 위조하거나, 메시지 속 동의가 팀 합의처럼 읽힐 수 있다.

**Approach:** 11.9의 대화 모델(범위 단위·인용 블록 renderer·경계 표지·합의 비승격·새로고침 규칙·서비스·wire·UI)을 **그대로** 쓰고 provider 하나를 더한다: 연결 종류 `teams`, adapter `connector/teams/`의 Microsoft Graph 부분집합(팀·채널 메타데이터, 채널 메시지 목록, 메시지, 답글)과 OAuth client-credentials 교환(11.3 계약: 토큰은 프로세스 메모리 연결별 캐시에만, client secret 지문이 바뀌면 무효화, 연결당 교환 하나, Graph 401에 1회 재교환), HTML → 텍스트 정규화(닫힌 태그 규칙, 엔티티 해석, 제공자 식별자 제거), 채널 경계 대응(공개 팀의 표준 채널만 `Public channel`, 나머지 `Private channel`), chat의 네트워크 전 거절. 429는 기다리지 않고 `RateLimited`다(11.2). 검증은 `connector-fake`의 가짜 토큰 endpoint와 가짜 Graph만 쓴다(D9).

## Boundaries & Constraints

**Always:**

- **대화 모델은 11.9 것 그대로(D7).** 범위는 허용된 Teams 채널의 스레드 하나(root 게시물 + 모든 답글) 또는 `conversation.max_window_days` 안의 채널 시간 창(창 안에 만들어진 root 게시물만, 답글 제외, 각 root에 11.9의 `({n} replies in its thread are not included.)`)이다. 본문은 11.9 `render_conversation`이 만드는 인용 블록(발화자 표시 이름·UTC 시각·edited 표지·원본 링크 header 줄, 모든 본문 줄 `> ` 접두)이고 Teams adapter는 provider 중립 `FetchedConversation`/`FetchedMessage`만 내놓는다. Teams 전용 렌더링·문구·서비스 분기를 새로 만들지 않는다(차이는 `parse_teams_message_link`, 연결 종류, adapter뿐). S-05·미리보기의 `Agreement in a message is not team agreement`와 설명 문장, `Channel: Teams conversation`, 11.9 same-refusal 문장을 그대로 쓴다.
- **합의 비승격.** Teams 메시지 본문·reaction·`@멘션`·"동의합니다"·👍 이모지는 주장·입장·동의·결정 합의·정렬·개념을 만들지 않는다. 대화 가져오기 경로는 그런 이벤트를 만드는 명령을 부르지 않고(코드 경로 없음), reaction은 요청하지도 역직렬화하지도 않으며, AI에 동의 탐지를 시키지 않는다(connector 자료는 11.1·11.5에 따라 AI 입력이 아님).
- **저장하지 않는 것(D7·AD-4).** 제공자 사용자 id(`from.user.id`, `mentions[].mentioned.*.id`, `userIdentityType`, tenant id), 이메일·UPN, reaction, 첨부 내용·URL·hosted content, 이미지, 링크 `href`, `webUrl` 원문, `etag`, `replyToId` 외 Graph 메타데이터는 adapter의 raw serde 구조체에 **필드로 선언하지 않는다**(역직렬화 단계에서 버림). 저장되는 것은 11.9 renderer 본문(`ContentStorePort`), `ConnectorSource`(kind `Teams`, connection, provider label, 경계, 수집 시각, `ContentDigest` 버전, `OnlineFormat::Conversation`, body sha, issue, grant, `conversation`), `original_location`(Design Notes의 locator), `source_revision`(`sha256:<hex>`)뿐이다. 팀 GUID·채널 id·메시지 id는 11.4 범위 본문·locator·원본 링크에만 들어간다(구성원 식별자가 아님).
- **원본 링크.** 각 메시지의 permalink는 Graph `webUrl`을 쓰지 않고 adapter가 연결의 `message_link_origin`과 id로 만든다: `{message_link_origin}/l/message/{percent(channel id)}/{message id}?groupId={team id}&parentMessageId={root id}`. tenant id·`createdTime`은 넣지 않는다. 제공자가 준 URL·query를 저장하지 않으므로 같은 메시지의 링크는 결정적이고 새로고침 비교를 흔들지 않는다.
- **chat 거절(D7, 닫힌 거절).** 1:1·그룹·회의 chat은 네트워크 전에 거절한다: 입력 링크의 대화 id가 `@thread.v2`·`@unq.gbl.spaces`·`@thread.skype`(회의)로 끝나거나 `groupId`가 없으면 11.9 `ConnectorIssue::DirectConversation` 문장(`The conversation is a direct message.`)의 `Invalid`이고 쓰기 0·Graph hit 0·토큰 교환 0이며 `Register as unconfirmed` 대상이 아니다. 11.4 CLI도 chat 모양 id의 범위 허용을 같은 문장으로 거절한다. adapter는 `/teams/{team}/channels/{channel}/…` 경로만 만들 수 있고 `/chats`·`/users`·`/me` 경로를 만드는 코드가 없다.
- **범위(D4, 11.4 계약).** Teams 채널 키는 `{team GUID}/{channel id}`이고 11.4 범위 본문은 `channel-scope-v1\n{team GUID}/{channel id}`다. 판정은 11.9 `PermittedChannels`로 정확 일치뿐이다(와일드카드 없음; 비공개·공유 채널도 그 채널을 이름으로 허용한 grant만 통과). 설정 밖·grant 밖·다른 사안 grant·철회·대상 유무 무관은 모두 11.9 same-refusal 문장, 쓰기 0, Graph hit 0, 토큰 교환 0이다(판정이 secret 읽기·교환보다 먼저).
- **경계 표지(11.4 닫힌 집합).** 매 가져오기에서 `GET /teams/{team}`의 `visibility`와 `GET /teams/{team}/channels/{channel}`의 `membershipType`으로 정한다: `standard` ∧ `public` → `PublicChannel`, `standard` ∧ (`private` | `hiddenMembership`) → `PrivateChannel`, `private` → `PrivateChannel`, `shared` → `PrivateChannel`; 그 밖의 값·누락 → `InvalidResponse`(표지를 정할 수 없으면 가져오지 않음). 미확인 등록은 11.9 규칙대로 `PrivateChannel`(가정 표시)이다. 새로고침에서 경계가 바뀌면 11.9 `boundary_changed`(이벤트 0, 11.9 문장)다.
- **OAuth client-credentials(11.3 계약 구현).** 연결 `auth = {"scheme":"oauth_client_credentials","token_url","client_id","client_secret_file","scope"}`. (1) application은 11.3 읽기 시점 규칙 그대로(인가·replay·정책·범위·admission 뒤, fetch 직전) `client_secret_file`을 가져오기당 한 번 읽어 `ConversationFetchRequest.credential`로 넘긴다. (2) adapter `TokenCache`는 연결별 `tokio::sync::Mutex<TokenSlot>` 하나로 **연결당 교환 하나**(single-flight)를 보장한다: 잠금 안에서 캐시 확인 → 없거나 만료(`usable_until_ms ≤ now`, `ClockPort`)거나 client secret 지문이 다르면 교환 → 잠금 안에서 민감 표시 `Authorization` 헤더 값을 만들어 잠금 밖으로 가지고 나간다(Graph 호출 동안 잠금을 잡지 않음). 대기 시간은 가져오기 마감(`conversation.timeout_ms`)에 포함된다. (3) 캐시 항목 = access token(`ConnectorSecret`), `usable_until_ms = now + (expires_in − 60) × 1000`(`expires_in`이 61 미만이면 캐시하지 않고 그 가져오기에만 씀), client secret 지문(`SecretFingerprint`: 프로세스 시작 시 `OsRng` 32바이트 키의 HMAC-SHA-256, 비교 전용, `Debug` 가림, 직렬화 없음), 세대 번호. DB·ledger·content store·파일·로그·DTO에 두지 않으며 재시작하면 사라진다. 교환 실패는 캐시에 남기지 않는다(부정 캐시 없음). (4) Graph 401은 사용한 토큰이 **캐시에서 온 것**일 때만 다시 시도한다: 잠금 안에서 슬롯이 아직 그 세대면 슬롯을 비우고 같은 client secret으로 1회 재교환, 슬롯이 이미 더 새 세대(다른 가져오기가 재교환함)면 교환 없이 그 토큰을 쓰고, 어느 쪽이든 그 Graph 요청을 1회만 재시도한다; 방금 이 가져오기가 교환한 토큰의 401, 재시도의 401, 모든 403은 `AccessDenied`. (5) 토큰 endpoint 거부(400·401·403)는 `AccessDenied`이고, application이 11.3 규칙대로 파일을 다시 읽어 값이 바뀌었을 때만(지문 변화 → 캐시 무효화 → 새 교환) 같은 admission 허가·마감 안에서 가져오기 전체를 1회 다시 한다. 그래서 가져오기 시도 하나가 직접 하는 교환은 최대 1회, 요청 하나는 최대 2회다(Design Notes 상한표). (6) client secret은 form body(`application/x-www-form-urlencoded`)로만, access token은 민감 표시 헤더로만 보낸다; 두 값을 URL·query·로그·오류에 넣지 않고, `expose()`는 11.3 `connector/auth.rs` 안의 두 함수(`bearer_header`, `client_credentials_form`)에서만 한다.
- **HTTP 규칙.** 토큰 endpoint와 Graph는 11.1 guard resolver(연결 `network` 정책, 모든 해석 주소 검사), `no_proxy`, 자동 redirect 끔(모든 3xx → `InvalidResponse`, Location 미사용), `Accept-Encoding: identity`, 응답마다 `conversation.max_response_bytes` 상한(토큰 응답은 16 KiB 상수)으로 부른다. `token_url`과 `graph_origin`은 `https`만, `http`는 연결의 `allow_http_credentials: true`(e2e만)일 때만이다. `@odata.nextLink`·`replies@odata.nextLink`는 origin이 `graph_origin`이고 path가 원래 요청 path와 같을 때만 따르며(아니면 `InvalidResponse`), 저장·로그하지 않는다. 토큰 교환·메타데이터·페이지·답글 요청은 모두 `conversation.max_requests`에 세고 넘으면 `TooLarge`다.
- **실패 의미(11.2 대응표 + Teams 보정).** Graph 401(재교환 뒤)·403 → `AccessDenied`; 404·410 → `NotFound`; 429 → `RateLimited`(`Retry-After` 무시, 대기·자동 재시도 없음); 5xx·연결 실패 → `ProviderError`; 3xx·잘못된 JSON·필수 필드 누락·`application/json` 아님·순서 위반·시각 모순 → `InvalidResponse`; 마감 초과 → `TimedOut`. 토큰 endpoint: 400·401·403 → `AccessDenied`, 404·410 → `ProviderError`(설정 오류는 원본 부재가 아니므로 11.6 접근 상실을 만들지 않음), 429 → `RateLimited`, 5xx → `ProviderError`, 200의 `token_type` ≠ `Bearer`·`expires_in` 범위 밖·토큰 형식 위반 → `InvalidResponse`. 오류 응답 본문은 읽지 않는다. 성공 응답(토큰·Graph)에 사용한 client secret이나 access token 바이트가 있으면 저장 0의 `InvalidResponse`(11.3 반향 방어 확장).
- **스레드·삭제·편집(11.9·11.6 규칙).** 스레드는 root(`GET …/messages/{root}`) + 답글 전체(`…/replies?$top=50`, 페이지). root가 삭제됐고(`deletedDateTime` 있음) 삭제되지 않은 답글이 없으면 `NotFound`(→ 11.6 접근 상실), 답글이 있으면 tombstone 줄로 `Fetched`. 삭제된 답글은 `deleted: true` tombstone, 편집은 `lastEditedDateTime`으로 `edited: true`. 같은 비교 규칙(본문 SHA-256, 11.6)으로 편집·새 답글·삭제·팀/채널 이름 변경은 최신 버전 관찰이 된다. `messageType` ≠ `message`는 렌더하지 않고 `system_messages_omitted`에 센다.
- **시간 창.** `GET …/channels/{channel}/messages?$top=50&$expand=replies`를 페이지로 읽는다. Graph는 `lastModifiedDateTime` 내림차순이므로 한 페이지의 최소 `lastModifiedDateTime` < `from_micros`이면 그 뒤 페이지를 읽지 않는다(`createdDateTime ≤ lastModifiedDateTime`이므로 더 오래된 메시지만 남음). 이 정지 규칙이 성립하도록 페이지 안·페이지 사이 내림차순 위반과 `createdDateTime > lastModifiedDateTime`은 `InvalidResponse`다(fail closed). 창 안 root만 렌더하고 `reply_count` = 펼친 답글 수(`replies@odata.nextLink`가 있으면 그 페이지를 세기만 하며 요청 수에 셈). adapter는 메시지를 `(createdDateTime, 메시지 id 수치)` 오름차순으로 정렬해 넘긴다.
- **HTML → 텍스트(Design Notes 규칙표).** `body.contentType`이 `text`면 그대로, `html`이면 adapter `teams_html_to_text`가 닫힌 규칙으로 변환한다: 블록 태그 → 줄바꿈, `<at>X</at>` → `@X`(id 버림), `<a>` → 링크 텍스트만, `<emoji alt>` → alt, `<img>` → `[image]`, `<attachment>` → 버리고 `files`에 셈, `<script>`/`<style>`/주석 → 내용째 버림, 그 밖의 태그 → 버리고 내용 유지, 엔티티(이름 6종 + 숫자) 해석, 잘못된 숫자 엔티티·서로게이트·NUL은 U+FFFD. 줄 구조 위조 방지(모든 본문 줄 `> ` 접두, 제어문자 → U+FFFD, 이름 한 줄화)는 11.9 renderer가 하며 adapter 출력도 그 규칙을 다시 받는다. root 게시물의 `subject`가 있으면 본문 첫 줄 `Subject: {subject}`로 넣는다.
- **명령 순서(11.9 그대로, 인가가 replay보다 먼저).** `preview_conversation`·`register_conversation`·11.6 `refresh_online_material`·`adopt_online_material_version`의 순서를 바꾸지 않는다. Teams 분기는 (a) 원문 검증 단계의 `parse_teams_message_link`(chat 거절 포함), (b) 연결 종류 dispatch, (c) 11.3 secret 읽기 대상이 `client_secret_file`인 것뿐이다. 요청 digest는 11.9 배치 그대로이며 Teams 채널 필드는 `{team}/{channel}`, root는 메시지 id다(원문 링크는 digest·이벤트에 들어가지 않음).
- **영속(새 golden).** `ConnectorKind::Teams`(canonical tag `Teams`)는 `MaterialRegistered.connector.kind`·`MaterialRevised.connector.kind`·`MaterialUpstreamChanged.connector.kind`·`ConnectorScopeGranted.kind`에 처음 나타나는 새 영속 값이다. 새 `DomainEvent` 변형·새 필드는 없다. domain 검증기: kind `Teams` ⇒ `conversation` Some, format `Conversation`, 경계 ∈ {`PublicChannel`, `PrivateChannel`}, 버전 `ContentDigest`(11.9의 Slack 규칙과 같은 함수 `ConnectorKind::is_conversation()`); 위반은 decode 단계에서 `Unavailable`. 기존 golden `.hex`(11.1–11.9 것 포함) 바이트 불변; 새 golden은 정확히 셋: `workbench_material_registered_teams_thread`, `workbench_material_registered_teams_unconfirmed`, `connector_scope_granted_teams_channel`.
- **관측·비노출.** 새 span·tracing 필드가 없다(`observe::command`만; connector adapter는 11.2 issue 태그 외 필드를 만들지 않음). URL·path·query·헤더·form body·client id 외 설정값·`reqwest::Error`·JSON 오류의 `Display`/`Debug`를 필드·메시지·오류 문자열에 넣지 않고, `#[instrument]`를 쓰지 않는다. serde 오류는 문자열 없이 `InvalidResponse`로 먼저 매핑한다. client secret·access token·`from.user.id`·UPN을 심은 테스트로 ledger·content·receipt·DTO·SSE·DOM·TRACE 로그·span·오류·CLI 어디에도 없음을 단언한다.
- **사용자 WIP 파일.** `crates/server/src/{main,otel}.rs`, `xtask/src/observe.rs`, `.env.example`, `docs/devcontainer-host-browser.md`는 고치지 않는다(조립은 11.7 composite가 `main.rs`에 넣은 한 줄 안의 생성 경로에서만). `README.md`·`docker-compose.yml`·`Cargo.lock`·`.gitignore`·`crates/server/Cargo.toml`은 기존 줄을 바꾸지 않는 삽입과 e2e 수치 줄 갱신만 하고, 바꾼 줄을 Implementation Notes에 적는다. 구현자는 stage·commit하지 않는다.

**Never:** 1:1·그룹·회의 chat, `/chats`·`/users`·`/me` Graph 호출, 위임(delegated) OAuth·authorization code·구성원별 토큰(D2 B), 인증서 자격 증명·managed identity·federated credential, access token의 DB·파일·ledger·로그 저장이나 프로세스 간 공유, client secret의 env 주입·캐시, 부정 캐시, `Retry-After` 대기·백오프·자동 재시도(위 401 재교환과 11.3 회전 재시도 외), reaction·첨부·hosted content·이미지·링크 `href` 가져오기, 제공자 사용자 id·이메일·UPN·tenant id의 저장·표시, 제공자 사용자와 IdeaPot 계정 연결, 메시지 내용으로 주장·입장·동의·합의·정렬 만들기와 AI 동의 탐지, Teams 전용 renderer·문구·서비스·wire DTO, Graph delta·change notification·webhook·예약 동기화(D3), `$filter`·`$orderby`·`$search` 사용, resource-specific consent(`ChannelMessage.Read.Group`), 국가별 cloud endpoint, 실제 Microsoft endpoint로의 CI·e2e 접근(D9), 새 외부 crate(이미 workspace에 선언된 `url`의 adapters 의존 추가만 허용), `serde_json::Value`, 새 `#[allow(clippy::...)]`, 기존 golden `.hex` 변경, `std::fs`·`std::time::{Instant, SystemTime}` 사용, 사용자 WIP 파일 수정.

## I/O & Edge-Case Matrix

| 상황 | 입력 / 상태 | 결과 | 오류 처리 |
|---|---|---|---|
| 스레드 미리보기 | 허용 채널(공개 팀 표준), root + 답글 2(하나 `<at>`·`&amp;`·`<attachment>`·👍 reaction), 구성원 | 11.9 미리보기: `Public channel`, 3 블록, `@Jane Smith`, `&`, 11.9의 첨부 미포함 줄, 합의 비승격 문장; 쓰기 0; 토큰 교환 1, Graph 요청 = team·channel·root·replies 1페이지 = 4 | 사용자 id·UPN·reaction 수가 응답·DOM 어디에도 없음 |
| 등록 | 같은 범위, 미리보기 sha 일치 | 11.9 등록 결과(kind `Teams`, `Thread`, grant); 두 번째 가져오기는 캐시 토큰(교환 수 1 유지) | 다른 구성원·비구성원 응답·DOM·SSE에 없음 |
| 시간 창 | `from`~`to`(≤ `max_window_days`), 창 앞뒤 메시지·창 안 오래된 root의 최근 편집 | 창 안 root만 시간순, 각 `({n} replies …)`; 창 밖 페이지에서 정지 | 순서 위반 fake → `InvalidResponse` |
| 비공개·공유 채널 | `membershipType` `private`/`shared`, 또는 비공개 팀 표준 채널 | `Private channel` | 모르는 `membershipType`·`visibility` → `InvalidResponse` |
| chat | `…/l/message/19:abc@thread.v2/…`, `@unq.gbl.spaces`, `groupId` 없음 | `The conversation is a direct message.`, 쓰기 0, 토큰·Graph hit 0 | `Register as unconfirmed` 불가; CLI grant도 같은 문장 |
| 범위 밖 | grant 없는 채널, 다른 사안 grant, 철회, 없는 채널 | 11.9 same-refusal, 쓰기 0, hit 0, secret 읽기 0 | 문장·응답 key 동일 |
| 토큰 만료 | `expires_in` 61 → 1초 뒤 가져오기 | 재교환 1, 성공 | — |
| 토큰 폐기 | 캐시 토큰을 가짜 서버가 폐기 → Graph 401 | 슬롯 비움 → 재교환 1 → 그 요청 재시도 성공 | 새 토큰도 401이면 `AccessDenied` |
| secret 회전 | secret 파일 원자 교체(가짜는 새 값만 허용) | 지문 변화 → 캐시 무효화 → 새 값 교환, 재시작 없음 | 이전 값 거부 중 교체 경쟁은 11.3 1회 재시도 |
| secret 거부 | 캐시 없음, 가짜 토큰 endpoint가 현재 값 거부(400) | `AccessDenied`, Graph hit 0 | 파일 재읽기 값이 같으면 재시도 0 |
| secret 없음 | 파일 없음·0644 | `CredentialsMissing`, 교환 0 | 11.3 규칙 |
| 동시 가져오기 | 두 구성원이 빈 캐시에서 동시에(11.2 연결별 2 안) | 교환 정확히 1, 둘 다 성공 | — |
| 속도 제한 | Graph 또는 토큰 429(`Retry-After: 30`) | `Could not fetch: The source asked to slow down.`, 즉시, 재시도 0 | 미확인 등록 시 `RateLimited` |
| 크기·요청 | 창 메시지 > `max_messages`, 요청 > `max_requests`, 응답 > `max_response_bytes` | `TooLarge` | — |
| 삭제·편집 새로고침 | 답글 편집 / root 삭제(답글 있음) / root 삭제(답글 없음) / 채널 없음 | 11.6: 최신 버전 관찰 / 관찰(tombstone) / `MaterialAccessLost` / `MaterialAccessLost` | 일시 실패는 상태 불변 |
| 경계 변경 | 팀 `public` → `private` 뒤 새로고침 | 이벤트 0, 11.9 `boundary_changed` 문장 | — |
| 반향 | 토큰 응답·Graph 본문에 client secret 또는 access token | `InvalidResponse`, 저장 0 | — |
| 권한 | 비인증·비구성원·없는 사안 / 제거 뒤 replay | 같은 `not found`, secret 읽기·교환·hit 0 | — |
| 손상 저장 | kind `Teams`인데 `conversation` 없음·경계 `PublicWeb`·format `Markdown` | decode 실패 → 사안 읽기 `Unavailable` | 건너뛰지 않음 |
| 기존 자료 | 11.1–11.9 golden | 바이트·decode 불변 | — |

</intent-contract>

## Code Map

- `crates/domain/src/source.rs` — 확인(11.1 working tree): `ConnectorKind { Web }` + `CanonicalEncode`(285–297행), `SourceBoundary::{PublicWeb, ConnectionInternal}`·`describe`, `ConnectorVersion`, `OnlineFormat`, `ConnectorIssue`(371–415행, 8종·`describe`), `ConnectorSource`(418행~), `connection_id_is_valid`(439행), `version_is_unconfirmed`(469행), `connector_is_consistent`(518행). 11.2–11.9가 variant·필드·검증을 더한다(계획). 이 엔트리는 `ConnectorKind::Teams`와 검증기의 kind 규칙만 더한다.
- `crates/application/src/ports/connector.rs` — 확인: `ConnectorFetchPort { fn config(); async fn fetch_web() }`, `WebFetchOutcome::{Fetched, Failed, Refused}`, 모듈 문서 "no error text, status, header or address crosses this port". 11.3이 `credentials()`·`credential`을, 11.9가 `fetch_conversation`·`ConversationConnection`을 더한다(계획).
- `crates/application/src/connectors_config.rs` — 확인: `SUPPORTED_VERSION = 1`(28행), `NetworkPolicy`, `Origin`(scheme·도메인 host·port, `as_str`), `WebConnection`, `ConnectorsConfig::{parse(파일 내용 비반향 오류), empty, connections, web}`, `normalize_address`, `check_address`, `check_redirect`. 11.3(v2)·11.7(v3)·11.9(v4)가 올린다(계획); 이 엔트리는 v5.
- `crates/application/src/services/connector.rs`, `services/connector/{digest,normalize}.rs` — 확인: `ConnectorPorts`, `precheck`, `admitted`, `attempt`, `authorize`(가벼운 topic 접근), `preview_online_material`, `register_online_material`, `receipt`. 11.9가 `conversation.rs`(renderer)·대화 서비스를 더한다(계획).
- `crates/adapters/src/connector/{mod.rs, web.rs, address.rs, fake.rs}` — 확인: `WebFetcher { config, clients: BTreeMap<String, (Client, Guard)> }`, `build_client(guard, names)`(`no_proxy`, 고정 헤더), `refused_by_guard`, `format_of`, `encoded`, `read_body`(누적 상한); `fake.rs`의 `DocumentSpec`(`deny_unknown_fields`)·문서/제어 router·`/__control/hits/{path}`. Teams 클라이언트는 같은 `build_client`·guard를 쓴다.
- `crates/adapters/Cargo.toml` — 확인: feature `connector = ["dep:reqwest", "dep:tokio", "tokio/time", "tokio/net"]`, `connector-fake = [.., "dep:axum", "dep:futures-util", ..]`, 비선택 `rand = "0.8"`·`sha2 = "0.10"`·`hex`·`base64`, `reqwest 0.12`(`json`, `rustls-tls`), `[[test]] connector_web`. workspace `url = "2"`(Cargo.toml 61행; application만 의존).
- `crates/application/src/ports/determinism.rs` — 확인: `ClockPort`(epoch 밀리초). `clippy.toml` — 확인: `Instant::now`·`SystemTime::now`·`std::time::{Instant, SystemTime}` 금지.
- `crates/application/src/services/attention/mod.rs:167` — 확인: `civil_date`(일수 → `YYYY-MM-DD`) 산술 선례. 날짜 crate는 workspace에 없다(확인) — Graph ISO 8601 파서는 adapter의 작은 엄격 파서로 둔다.
- `crates/wire/src/connector.rs` — 확인: `ONLINE_*` 상수와 `online_address_problem`·`online_title_problem` 선례(클라이언트·서버 같은 문장).
- `docker-compose.yml`(사용자 WIP), `Dockerfile` — 확인: 11.1이 `connector-fake` 블록·alias `public-web.connector-fake.test`를 삽입(working tree). `e2e/support.ts`, `e2e/playwright.config.ts` — 확인: 11.1 helper 삽입 중. `README.md:964` — 확인: 현재 "62 spec files and 170 tests per backend stack"(11.1 반영 중), `:1022` "61 baseline specifications".
- `crates/domain/tests/workbench_golden.rs`, `crates/domain/tests/golden/` — 확인: `workbench_material_registered_web{,_unconfirmed}.canonical.hex`(11.1 새 golden, untracked).

## Tasks & Acceptance

**Execution:**

- [ ] `crates/domain/src/source.rs` — `ConnectorKind::Teams`(serde 태그·canonical tag `Teams`·`describe()` = `Teams`, 11.9 `is_conversation()` 참). 검증기(11.1 `connector_is_consistent` + 11.2 decode `try_from` + 11.9 대화 규칙)에 kind별 경계·format·`conversation` 규칙을 kind 하나 추가로 확장. 단위 테스트: Teams 위반 표(경계 `PublicWeb`/`ConnectionInternal`, format `Markdown`, `conversation` None, 버전 `ETag`) 각각 거부, 미확인 Teams는 `PrivateChannel`만.
- [ ] `crates/domain/src/connector.rs`(11.4 파일) — 채널 범위 본문 파서가 kind `Teams`에서 `{team GUID 소문자 36자}/19:[A-Za-z0-9_-]{1,128}@thread.(tacv2|skype)`를 받고(`@thread.skype` 표준 채널 구형 id 허용 — 단 회의 chat id와 구별되도록 `19:meeting_`로 시작하면 거부), chat 모양(`@thread.v2`, `@unq.gbl.spaces`, `19:meeting_…`)을 `DirectConversation` 거절로 돌려준다. `ConnectorScopeGranted.kind = Teams` 판정 테스트.
- [ ] Domain golden — `crates/domain/tests/workbench_golden.rs`에 `workbench_material_registered_teams_thread`(경계 `PrivateChannel`, `Thread`, grant), `workbench_material_registered_teams_unconfirmed`(`AccessDenied`, `PrivateChannel` 가정), `crates/domain/tests/connector_scope_golden.rs`(11.4 파일)에 `connector_scope_granted_teams_channel` — 정확히 세 hex, 기존 hex 무변경.
- [ ] **영속 값 체크리스트**(새 이벤트 변형 없음, 새 enum 값): `crates/adapters/tests/event_wire.rs` Teams `MaterialRegistered`·`MaterialUpstreamChanged`·`ConnectorScopeGranted` round-trip과 `ledger_codec` 재구성 동일성; `ConnectorKind::` exhaustive match 전수(grep: domain `describe`·canonical·검증기, application `connectors_config` kind 파서·서비스 dispatch·`conversation_sources`·11.6 새로고침 dispatch·11.4 범위 파서, wire·web의 kind 표시, CLI `connector-scope` 파서, testkit stub); `ConversationConnection::` match 전수(composite dispatch, `config()` 소비자, CLI `connectors check`); `cargo check --workspace --all-targets --features ideapot-adapters/pg,ideapot-adapters/turso`. PG/Turso `topic_store`·`commit_memory` 귀속은 기존 arm 그대로(테스트로 확인), 알림 판정 변경 없음.
- [ ] `crates/application/src/connectors_config.rs`, `config/connectors-e2e.json` — `SUPPORTED_VERSION` 4 → 5, `kind: "teams"` 연결 `{id, kind, label, network, graph_origin, message_link_origin, auth: {scheme: "oauth_client_credentials", token_url, client_id, client_secret_file, scope}, allow_http_credentials}`(`deny_unknown_fields`, `boundary` 필드 없음: 경계는 제공자 관찰). 검증(시작 실패, 오류는 연결 id만): `graph_origin`은 11.1 origin 규칙, `token_url`은 절대 URL·도메인 host·userinfo/query/fragment 없음·path 1–256자, 둘 다 `https` 또는 `allow_http_credentials`일 때 `http`; `message_link_origin`은 origin 규칙(가져오지 않음); `client_id` `[A-Za-z0-9-]{1,64}`; `scope` 보이는 ASCII 1–256자이고 `/.default`로 끝남; `client_secret_file`은 11.3 `SecretFileName`; teams 연결의 다른 scheme(`none`·`bearer`)과 다른 kind의 `oauth_client_credentials`는 거부. `TeamsConnection` 타입과 `ConversationConnection::Teams`. e2e 설정에 Design Notes의 `fake-teams` 연결. 단위 테스트: parse 표, v4 거부, 오류 문장에 값 비반향.
- [ ] `crates/application/src/services/connector/teams_link.rs`(새) — `parse_teams_message_link(connection: &TeamsConnection, raw: &str) -> Result<TeamsThread { channel_key, root }, LinkProblem>`: 11.9 `parse_thread_link` 자리의 Teams 구현; trim 전 제어문자 거절, 2048자, 절대 URL, origin = `message_link_origin`, path `/l/message/{channel id 퍼센트 해독}/{메시지 id [0-9]{1,20}}`, query `groupId`(GUID) 필수, `parentMessageId`가 있고 `0`이 아니면 root = 그 값(답글 링크 → 스레드), 다른 query 키 무시, chat 모양은 `DirectConversation`. 링크 문자열은 반환값에 남지 않는다. 고정 문장(Design Notes). 단위 테스트: 정상·답글 링크·인코딩·대소문자 GUID 정규화·chat 세 모양·다른 origin·잘못된 id.
- [ ] `crates/application/src/services/connector.rs`(11.9 대화 서비스) — 연결 종류 dispatch에 Teams 추가: 원문 검증의 thread 입력 → `parse_teams_message_link`, 11.3 secret 읽기 대상 `client_secret_file`, 11.3 회전 재시도(`AccessDenied` → 재읽기 → `!same_value`면 1회)를 Teams에도 적용, `conversation_sources`에 Teams 연결(활성 grant가 있는 채널만, 11.4). 새로고침(11.6)·채택은 kind 중립 경로 그대로. 서비스 문구·digest·commit 모양 무변경.
- [ ] `crates/application/src/testkit/connector_stub.rs` — Teams 연결용 스크립트 대화 결과와 제시된 credential 기록(11.3 stub 확장), 호출 수 오라클.
- [ ] `crates/adapters/Cargo.toml`, `crates/adapters/src/connector/teams/{mod.rs, token.rs, graph.rs, html_text.rs, time.rs}`(새), `connector/auth.rs`(11.3), `connector/mod.rs` — `url = { workspace = true }`를 `connector` feature 의존으로 추가(새 crate 아님). `TeamsFetcher::new(&ConnectorsConfig, Arc<dyn ClockPort>, names)`: 연결별 `(Client, Guard)`(11.1 `build_client` 재사용, 기본 `Accept: application/json`), `TokenCache`(연결별 `Arc<tokio::sync::Mutex<TokenSlot>>`, 시작 시 고정), 프로세스 지문 키(`rand::rngs::OsRng` 32바이트, 메모리만). `token.rs`: `exchange`(form body는 `auth.rs::client_credentials_form(&ConnectorSecret, client_id, scope) -> String`, `url::form_urlencoded::Serializer`; 응답 `{token_type, expires_in, access_token}` raw 구조체, Always 대응), `SecretFingerprint`(HMAC-SHA-256을 `sha2 0.10`으로 RFC 2104대로 구현, 64바이트 블록), 캐시 규칙·세대·401 재교환. `graph.rs`: Design Notes의 요청 표, path 세그먼트 퍼센트 인코딩(RFC 3986 unreserved 밖 전부), nextLink 검증, raw serde 구조체(Always의 비선언 필드), 상태 → issue 대응, 시간 창 정지 규칙·순서 검사, `FetchedConversation` 조립(채널 이름 `{team displayName} / {channel displayName}`, permalink 생성, 시간순 정렬), 응답 반향 검사, 요청 수 계수. `html_text.rs`: Design Notes 규칙표의 선형 tokenizer(입력 길이에 비례, 재귀 없음). `time.rs`: `YYYY-MM-DDTHH:MM:SS(.f{1,7})?(Z|+00:00)` 엄격 파서 → epoch micros(그 밖은 `InvalidResponse`). 모든 실패는 `ConnectorIssue`로만 반환, 로그·span 없음. composite(11.7 `ConnectorFetcher`)에 `teams` 필드와 `fetch_conversation` dispatch.
- [ ] Adapter 단위 테스트 — `html_text.rs`: 규칙표 전 행, 중첩·닫히지 않은 태그·`<` 단독·`<script>` 안의 `</p>`·큰 숫자 엔티티·`&#0;`·서로게이트·`&unknown;` 보존·1 MiB 입력 선형성(시간 상한 없이 반복 횟수 계수); `time.rs`: 경계값(윤년, 7자리 소수, 잘못된 달·초, 오프셋 거부)과 손으로 계산한 micros; HMAC: RFC 4231 테스트 케이스 1·2를 **독립 오라클**로; 지문 `Debug` = `SecretFingerprint([redacted])`.
- [ ] `crates/adapters/src/connector/fake_teams.rs`(새, `connector-fake` feature), `crates/server/src/bin/connector_fake.rs`(11.1 파일) — Design Notes의 가짜 토큰 endpoint + 가짜 Graph(포트 8094) 와 제어 API(8091의 `/__control/teams/...`), 시작 시 `CONNECTOR_FAKE_TEAMS_FIXTURE` 파일(`tokio::fs`) 적재. 11.1 문서 router·11.9 Slack router와 상태를 공유하지 않는다.
- [ ] `crates/adapters/tests/connector_teams.rs`(새, `required-features = ["connector", "connector-fake"]`; `e2e/fixtures/connector-teams.json`을 `include_str!`) — 실제 `TeamsFetcher`와 in-process 가짜로: 스레드·창·경계 표 전 행; 교환 정확 수(첫 가져오기 1, 두 번째 0, 만료 뒤 1 — 테스트 clock), 지문 변화 무효화, 폐기 토큰 401 → 재교환 1·재시도 1, 새 토큰 401 → `AccessDenied`·추가 교환 0, 403 재교환 0, 동시 8개 가져오기에서 교환 1(`hold_ms`로 교환을 붙잡아 경합 보장), 교환 대기가 마감을 넘으면 `TimedOut`; 상태 대응표 전 행(토큰·Graph 각각), 3xx 미추종(대상 hit 0), nextLink 다른 origin·path → `InvalidResponse`, 순서 위반·시각 모순, `max_requests`·`max_messages`·`max_response_bytes` 초과, 429의 `Retry-After` 무시(요청 시각 차 = 0 재시도), chat 경로 호출 불가(가짜 `/chats` hit 0), 반향 두 종; 11.3 TRACE 전체 target 캡처 layer로 심은 client secret·access token·사용자 id·UPN 부재와 reqwest/hyper 이벤트 캡처(양성 대조); 요청에서 관찰한 form body에 `client_secret`이 정확히 한 번, URL에 없음.
- [ ] 응용 테스트 — `crates/application/tests/connector_teams.rs`(새, stub): Matrix의 application 행(chat·범위 밖·비구성원에서 credential 읽기 0·fetch 0, replay fetch 0, 11.3 회전 재시도 1·상한, 등록 이벤트 모양 kind `Teams`, 미확인 `PrivateChannel`, 다른 구성원 비노출, 합의 비승격: "I agree" 메시지 등록 전후 사안의 claim·stance·agreement·alignment·concept 이벤트 수와 `kinds` 불변, AI 첨부 후보 제외), 11.9 등록 digest의 **독립 오라클**(손으로 쓴 바이트: `conversation-material-v1` ‖ topic ‖ lp(`fake-teams`) ‖ lp(`{team}/{channel}`) ‖ `0x00` ‖ lp(root) ‖ lp(title) ‖ `0x00` ‖ sha)이 Teams 요청과 일치하고 링크 문자열이 달라도(답글 링크 vs root 링크) 같은 digest; 11.6 새로고침 Teams 행(편집 관찰, root 삭제 상실, 경계 변경 `boundary_changed`).
- [ ] Conformance — `crates/application/src/testkit/conformance/persistence/connector_teams.rs`(새, `persistence.rs` 등록, memory·PG·Turso): Teams 범위 grant(kind `Teams`) → 스레드 등록(content·이벤트·receipt 수, codec 재구성 동일) → 관찰 → 채택 → 미확인 등록(`PrivateChannel`) → commit fault rollback → 직접 `CommitBatch`로 넣은 손상 Teams 출처 → `Unavailable`.
- [ ] `crates/cli/src/main.rs` — 11.3 `connectors check`가 teams 연결에 `{id}: credential ready`/사유 줄(파일 검사만, 교환·네트워크 없음), 11.4 `connector-scope grant --channel {team}/{channel}`이 teams 연결 형식 검사와 chat 거절 문장. 파서 표 테스트, 출력에 secret 부재.
- [ ] `crates/server/tests/connector_teams_access.rs`(새) — 11.9 server fn으로 Teams 미리보기·등록·S-05 읽기의 정확한 key set(11.9 DTO 그대로, Teams 전용 키 없음), UUID·사용자 id·UPN·tenant id·client secret·access token 부재(심은 값, 양성 대조 먼저), 비구성원 `not found`와 stub 호출 0, chat 링크 거절 문장, SSE 프레임; 이어서 `ideapot-server` 모든 test target.
- [ ] `crates/web/src/…`(11.9 `conversation` 입력) — 연결 목록에 Teams 연결이 11.9 형태로 보이고 스레드 입력의 안내만 provider별(`Paste the link of a message in the thread (Copy link in Teams).`); 클라이언트 링크 검사는 `ideapot_wire::connector`의 같은 문장 상수(새 `TEAMS_*`)를 쓴다. 새 server fn·새 명령·새 controller 없음(11.9 controller·Recovery 재사용). 웹 단위 테스트: SSR 문구, 클라이언트 문장 = 서버 문장.
- [ ] `docker-compose.yml`(삽입만) — 11.1 `connector-fake` 블록의 `aliases`에 `graph.connector-fake.test`, `login.connector-fake.test` 두 줄, `environment`에 `CONNECTOR_FAKE_TEAMS_FIXTURE: /e2e/fixtures/connector-teams.json` 한 줄. 새 서비스·포트 공개·Dockerfile·`/tmp` override 변경 없음(같은 바이너리).
- [ ] `e2e/fixtures/connector-teams.json`(새), `e2e/teams-conversation.spec.ts`(새, `existing` 등록), `e2e/playwright.config.ts`, `e2e/support.ts`(새 helper `fakeTeamsChannel`, `fakeTeamsMessage`, `fakeTeamsDelete`, `fakeTeamsToken`, `fakeTeamsStats`만; 11.3 `connectorSecret`, 11.4 `grantScope`, 11.6 `refreshOnline`, 11.9 `conversationPreview`·`conversationRegister`와 기존 `signIn`·`noLeaks`·`probe`·`events`·`kinds`·`loseNextResponse`·`run` 재사용; 팀·채널·메시지 id는 테스트마다 고유) — **정확히 3 tests**:
  1. 등록과 비승격: secret 설치 → 관리자 `grantScope`(Teams 채널) → owner가 공개 팀 표준 채널 스레드(root "Shall we ship on Friday?", 답글 "I agree 👍 &amp; let's go" + `<at>`·`<attachment>`, reaction 3, `from.user.id`·UPN 심음) 링크로 미리보기 → `Public channel`, `@{name}`, `&`, 합의 비승격 두 문장, 사용자 id·UPN 부재 → 등록 응답 유실(`loseNextResponse`) → Recovery Retry 요청 바이트 동일·자료 1 → S-05 `Channel: Teams conversation`·`Only me`; 사안의 stance·agreement·alignment·claim kinds 증분 0(양성 fence: owner의 Topic members Markdown 등록 `material` 알림 도착); observer·비구성원 DOM·응답에 제목·본문 없음; `fakeTeamsStats` 교환 정확히 1(미리보기·등록·Retry 합계), Graph 401 0.
  2. 토큰 수명과 secret(`fakeTeamsStats`의 개수로 단언): `expires_in: 61` → 미리보기(exchanges 1) → 1.5초 대기 → 미리보기(exchanges 2, 만료 재교환) → `expires_in: 3600`으로 바꾸고 1.5초 대기 → 미리보기(exchanges 3) → 미리보기(exchanges 3 그대로, 캐시) → 가짜가 발급 토큰 전체 폐기 → 미리보기 성공(graph_unauthorized 1, exchanges 4) → secret 파일 원자 교체와 가짜 허용 값 교체 → 미리보기 성공(exchanges 5: 지문 변화, 서버 재시작 없음) → 가짜가 새 값도 거부하고 토큰 폐기 → 미리보기 `Could not fetch: The source denied access.`(graph_unauthorized 2, rejected_exchanges 1, 파일 값이 같아 회전 재시도 0) → 파일 삭제 → `Could not fetch: The connection has no usable credentials.`·exchanges·Graph 요청 증가 0. 매 단계 `noLeaks(page, [secretA, secretB, 발급 토큰 전부])`, 수집한 모든 응답 본문·SSE에 부재, 삭제 전 `run(["connectors","check"])`에 `fake-teams: credential ready`와 secret 부재.
  3. 거절·실패·새로고침: chat 링크(`@thread.v2`) → `The conversation is a direct message.`·이벤트 kinds 불변·Graph·토큰 hit 0; grant 없는 비공개 채널 → 11.9 same-refusal·hit 0; 허용 비공개 채널 시간 창 등록 → `Private channel`·창 안 root만·`replies … not included`; Graph 429(`Retry-After: 30`) → `Could not fetch: The source asked to slow down.`가 1초 안에 표시·재시도 hit 0; 답글 편집 → `Refresh from source` → 11.6 최신 버전 문장·사안 버전 불변(`expectTopicVersionOf`); root 삭제(답글 없음) → 접근 상실 문장.
- [ ] `README.md`(11.9 대화 절 안 삽입과 e2e 수치 줄만, 사용자 OTel 절 금지), `docs/connector-credentials.md`(11.3 runbook에 절 추가), `_bmad-output/initiative-ideapot-shared-context/deferred-work.md`(추가만) — README: Teams 연결(채널 스레드·창, chat 거절, 경계 대응표, HTML 정규화 요약, 토큰 캐시가 메모리 전용·재시작 시 사라짐, 429 비대기), 연결 설정 v5 예시, e2e 수치(11.9 실제 수치 +1 spec / +1 baseline / +3 tests). runbook: Entra 앱 등록, application 권한 `ChannelMessage.Read.All`·`Team.ReadBasic.All`·`Channel.ReadBasic.All`과 관리자 동의, Teams protected API 승인 필요 [INFERENCE: Microsoft Learn "Protected APIs in Microsoft Teams"; DF-3 smoke에서 확인], client secret 만료·회전(새 secret 발급 → 파일 원자 교체 → 다음 가져오기에서 지문 변화로 재교환 → 이전 secret 폐기), `token_url` 형식 `https://login.microsoftonline.com/{tenant}/oauth2/v2.0/token`, scope `https://graph.microsoft.com/.default`, 무엇이 저장·기록되지 않는지. deferred-work: 실제 Graph smoke(D9·DF-3·protected API 승인), RSC `ChannelMessage.Read.Group`, 인증서 자격 증명, 국가별 cloud, Teams chat, hosted content·이미지·링크 href, `Retry-After` 존중, Graph delta·change notification, 다중 인스턴스 토큰 캐시.

**Acceptance Criteria:**

- Given 관리자가 허용한 Teams 채널과 운영자가 둔 client secret 파일, when 구성원이 스레드나 시간 창을 미리보고 등록하면, then 11.9와 같은 S-05 출처·발화자·시각·원본 링크·경계·`Agreement in a message is not team agreement` 표시가 나오고, 자료는 등록자 전용이며 사안의 주장·입장·동의·합의·정렬은 하나도 생기지 않는다.
- Given 같은 연결의 연속·동시 가져오기, when 토큰이 유효·만료·폐기·secret 회전 상태이면, then 교환은 연결당 한 번에 하나이고 유효한 동안 재사용되며 만료·지문 변화·캐시 토큰의 401에서만 다시 교환하고(요청당 상한 2), access token과 client secret은 프로세스 메모리 밖 어디에도 없다.
- Given chat 링크·범위 밖 채널·비구성원, when 미리보거나 등록하면, then 네트워크(토큰·Graph) 요청 0·쓰기 0으로 고정 문장 거절이다.
- Given 429·5xx·잘못된 응답·크기 초과, then 즉시 11.2 `ConnectorIssue` 문장으로 끝나고 대기·자동 재시도가 없으며, 새로고침에서는 11.6 규칙(일시 실패 상태 불변, 403/404 접근 상실)대로다.
- Given memory·PG·Turso, when conformance·codec·golden을 돌리면, then 같은 transcript·원자성·rollback이고 손상 Teams 출처는 `Unavailable`, 새 golden은 정확히 셋, 기존 hex 변경 0이다. e2e는 11.9 완료 시점 실제 수치에서 **+1 spec / +1 existing / +3 tests**이며 외부 네트워크 없이 두 backend에서 통과한다.

## Implementation Notes

## Plan Change Log

## Review Triage Log

## Design Notes

**11.9와의 경계.** Teams가 11.9에서 그대로 받는 것: 범위 단위·renderer·escaping·문구·경계 표지 값·`DirectConversation`·`OnlineFormat::Conversation`·`ConversationSource`·서비스·digest·wire·UI controller·새로고침 결과(`boundary_changed` 포함)·예산 절. Teams가 더하는 것: `ConnectorKind::Teams`, `ConversationConnection::Teams`, 연결 설정 v5 항목, `parse_teams_message_link`, adapter(토큰·Graph·HTML·시각), 가짜 Graph, Teams 문장 상수 몇 개. 11.9 구현이 이 목록과 다르면(예: 창의 답글 포함) 11.9를 따르고 Implementation Notes에 적는다 — Teams만의 의미를 만들지 않는 것이 이 계획의 규칙이다.

**Graph 부분집합(adapter가 만들 수 있는 요청의 전부).** `{G}` = `graph_origin` + `/v1.0`.

| 용도 | 요청 | 읽는 필드 |
|---|---|---|
| 토큰 | `POST {token_url}` form `client_id`, `client_secret`, `scope`, `grant_type=client_credentials` | `token_type`, `expires_in`(1..=86400), `access_token`(보이는 ASCII 1..=8192) |
| 팀 | `GET {G}/teams/{team}?$select=displayName,visibility` | `displayName`, `visibility` |
| 채널 | `GET {G}/teams/{team}/channels/{channel}?$select=displayName,membershipType` | `displayName`, `membershipType` |
| root | `GET {G}/teams/{team}/channels/{channel}/messages/{root}` | `id`, `messageType`, `createdDateTime`, `lastEditedDateTime`, `deletedDateTime`, `subject`, `body{contentType, content}`, `from{user{displayName}, application{displayName}}`, `attachments`(개수만) |
| 답글 | `GET …/messages/{root}/replies?$top=50` + `@odata.nextLink` | 위와 같음 |
| 창 | `GET {G}/teams/{team}/channels/{channel}/messages?$top=50&$expand=replies` + nextLink | 위 + `lastModifiedDateTime`, `replies`(개수), `replies@odata.nextLink` |

한 스레드 가져오기 시도 = 교환(0–1) + 팀 1 + 채널 1 + root 1 + 답글 페이지 수(+ 401 재시도 1). 메타데이터 두 요청은 경계·이름을 위해 매번 한다(캐시 없음, 새로고침의 경계 변경 감지).

**토큰 교환 상한표(요청 하나; "교환"은 이 요청이 직접 보낸 토큰 요청이며 다른 가져오기의 교환을 기다려 받은 토큰은 0).**

| 경우 | 교환 | Graph 재시도 |
|---|---|---|
| 캐시 유효 | 0 | 0 |
| 캐시 없음·만료·지문 변화 | 1 | 0 |
| 캐시 토큰이 401 | 1(슬롯이 이미 더 새 세대면 0) | 그 요청 1 |
| 이 시도가 교환한 토큰이 401 / 모든 403 | 0 추가 | 0 → `AccessDenied` |
| `AccessDenied` + 파일 값 바뀜(11.3, application) | 가져오기 전체 1회 재시도, 그 안에서 위 규칙(지문 변화라 교환 1) | 재시도 안에서 위 규칙 |

한 시도 안에서 이 요청이 직접 하는 교환은 최대 1회다(교환을 했다면 그 토큰은 "방금 교환한 토큰"이라 401 재교환이 없고, 캐시 토큰으로 시작했다면 401 재교환 1회뿐). 시도는 최대 2회이므로 요청당 교환 상한은 2이고 adapter·application 테스트가 모든 경우를 열거해 고정한다.

**왜 캐시가 adapter에 있고 application은 secret만 넘기나.** 11.3 읽기 시점 규칙(인가·범위·admission 뒤 가져오기당 한 번 읽기, 회전 재시도)을 모든 connector가 같은 application 코드로 지킨다. 토큰은 원본 프로토콜의 부산물이라 port 밖으로 나오면 application 타입·테스트 stub·DTO 경로가 생긴다. adapter는 넘겨받은 secret의 지문으로 캐시 유효성을 판단하므로 secret 파일 교체가 재시작 없이 다음 가져오기에 반영되고(D2), application은 Teams 토큰의 존재를 모른다.

**HTML → 텍스트 규칙표**(`teams_html_to_text`, 대소문자 무시 태그 이름).

| 입력 | 출력 |
|---|---|
| `<p>`, `<div>`, `<br>`, `<li>`, `<tr>`, `<h1>`–`<h6>`, `<blockquote>`, `<pre>`, `<hr>` 시작·끝 | 줄바꿈(연속 빈 줄은 하나로), `<li>`는 줄 앞 `- ` |
| `<at …>X</at>` | `@X` |
| `<a …>X</a>` | `X`(`href` 버림) |
| `<emoji … alt="😀" …>` | alt 값(없으면 버림) |
| `<img …>` | `[image]` |
| `<attachment …></attachment>` | 버림, `files` +1(본문의 태그 수와 `attachments` 배열 길이 중 큰 값) |
| `<script>…</script>`, `<style>…</style>`, `<!-- … -->`, `<![CDATA[…]]>` | 내용째 버림 |
| 그 밖의 태그 | 태그만 버림 |
| 짝 없는 `<`(닫는 `>` 없음) | 문자 그대로 |
| `&amp;` `&lt;` `&gt;` `&quot;` `&apos;` `&nbsp;`(→ 공백) | 해석 |
| `&#N;` `&#xH;` | 유효 scalar면 그 문자, NUL·서로게이트·범위 밖은 U+FFFD |
| 모르는 `&name;` | 그대로 |
| 공백 | `<pre>` 밖에서 줄 안 공백 연속을 하나로, 줄 끝 공백 제거 |

출력은 11.9 renderer의 escaping(줄마다 `> `, C0·DEL → U+FFFD, CRLF 정규화)을 다시 거친다. 그래서 HTML 안의 `\n> Mallory · 2026-…` 같은 위조 header는 `> > Mallory …` 본문 줄이 된다(테스트로 고정).

**채널 경계 대응.** Teams 표준 채널은 팀 구성원 전원이 읽고, 공개 팀은 조직 누구나 들어올 수 있다 — Slack 공개 채널(워크스페이스 누구나 참여)과 같은 수준이므로 `standard ∧ public`만 `Public channel`이다. 비공개 팀의 표준 채널, 비공개 채널, 다른 조직 구성원이 있을 수 있는 공유 채널은 모두 `Private channel`이며 11.5 비공개 경고를 받는다. 공유 채널을 별도 표지로 두려면 11.4 닫힌 집합을 바꿔야 하므로 하지 않는다(기본안 5).

**원본 위치 locator(`original_location` 본문).** 스레드 `teams-thread-v1\n{team}/{channel}\n{root}`, 창 `teams-window-v1\n{team}/{channel}\n{from_micros}\n{to_micros}`(11.9가 provider 중립 locator 형식을 정했으면 그 형식에 Teams 채널 키를 넣는다). 새로고침은 이 본문을 파싱해 같은 범위를 다시 가져오고, 파싱 실패는 `Unavailable`이다. S-05는 locator가 아니라 11.9 `scope_label`과 첫 메시지 permalink를 보인다.

**연결 설정 예시(`config/connectors-e2e.json`에 추가, version 5).**

```json
{ "id": "fake-teams", "kind": "teams", "label": "Fake Teams", "network": "private",
  "graph_origin": "http://graph.connector-fake.test:8094",
  "message_link_origin": "https://teams.microsoft.com",
  "auth": { "scheme": "oauth_client_credentials",
    "token_url": "http://login.connector-fake.test:8094/0000fa4e-0000-4000-8000-00000000fa4e/oauth2/v2.0/token",
    "client_id": "1d5f0a3e-7c2b-4b8e-9f41-0f6c2a7d9e11",
    "client_secret_file": "fake-teams-client-secret",
    "scope": "https://graph.microsoft.com/.default" },
  "allow_http_credentials": true }
```

**가짜 Teams 계약**(`fake_teams.rs`, 포트 8094, 상태는 메모리, 전역 reset 없음, 테스트마다 고유 id). 토큰 `POST /{tenant}/oauth2/v2.0/token`: form을 엄격 파싱(`grant_type=client_credentials`, 설정된 `client_id`·`scope`, `client_secret` ∈ 허용 목록이 아니면 401), `hold_ms`만큼 대기 뒤 `{"token_type":"Bearer","expires_in":E,"access_token":"fake-at-{n}-{32 hex}"}` 발급·기록. Graph `GET /v1.0/teams/…`: `Authorization: Bearer` 토큰이 발급됐고 폐기되지 않았고 만료되지 않았으면(가짜 서버 실시간) 응답, 아니면 401; 리소스별 `status`(429면 `Retry-After` 헤더) 주입; 메시지 목록은 `lastModifiedDateTime` 내림차순·`$top` 페이지·nextLink(같은 path + `$skiptoken`); `order_violation: true`면 일부러 순서를 어김; `echo_secret: true`면 본문에 마지막 client secret을 넣음; `/chats/…`·`/users/…`는 hit만 세고 404. 제어(8091): `PUT /__control/teams/token` `{accept_secrets: [..], expires_in, status, hold_ms}`, `POST /__control/teams/token/revoke`(발급 토큰 전부 폐기), `PUT /__control/teams/teams/{team}` `{display_name, visibility, status}`, `PUT /__control/teams/channels/{team}/{channel}` `{display_name, membership_type, status, retry_after, order_violation}`, `PUT|DELETE /__control/teams/messages/{team}/{channel}/{message}` `{parent, message_type, created, last_modified, last_edited, deleted, subject, content_type, content, from: {kind: user|application|none, display_name, id, upn}, attachments, reactions, echo_secret, status}`, `GET /__control/teams/stats` → `{exchanges, rejected_exchanges, pending_exchanges, graph_requests, graph_unauthorized, chat_requests}`(개수만, 토큰·secret 미반향). fixture 파일은 같은 모양의 `{tokens, teams, channels, messages}`.

compose 삽입(11.1 블록 안, 기존 줄 불변):

```yaml
      CONNECTOR_FAKE_TEAMS_FIXTURE: /e2e/fixtures/connector-teams.json
…
          - graph.connector-fake.test
          - login.connector-fake.test
```

**고정 문장**(`crates/wire/src/connector.rs` 상수, 클라이언트·서버 공용). 스레드 입력 안내 `Paste the link of a message in the thread (Copy link in Teams).`; 링크 오류 `Enter the link of a Teams channel message.`(origin·path·id 불일치), `Remove control characters from the message link.`, `The message link is too long (2048 characters at most).`; chat은 11.9 `DirectConversation` 문장; CLI chat 거절 `connector scope request failed: The conversation is a direct message.`; 시작 실패 `connector {id}: teams connections need oauth_client_credentials`, `connector {id}: invalid token_url`, `connector {id}: invalid graph_origin`, `connector {id}: invalid message_link_origin`, `connector {id}: invalid client_id`, `connector {id}: scope must end with /.default`, `connector {id}: credentials over http need allow_http_credentials`(11.3 문장 재사용). S-05·미리보기의 Teams 표시는 11.9 문구에 provider `Teams`를 넣은 것뿐이다.

**429를 왜 기다리지 않나.** 11.2는 요청 1 = 원본 시도 1이고 응답 시간을 예산으로 묶는다. Graph `Retry-After`는 수십 초일 수 있어 기다리면 `conversation.timeout_ms`를 넘기고, 구성원 요청을 붙잡은 채 admission permit을 소모한다. 즉시 `RateLimited`로 돌려주면 구성원이 나중에 다시 시도하거나 `Register as unconfirmed`를 고를 수 있다.

## Verification

구현자는 `local://impl-rules.md`의 build-target·직렬 cargo 정책을 따르고, 검증은 메인 검증자가 한 번 실행한다:

**Commands:**
- `cargo check --workspace --all-targets --features ideapot-adapters/pg,ideapot-adapters/turso` -- expected: `ConnectorKind::Teams`·`ConversationConnection::Teams` match·struct literal 누락 0.
- `cargo test -p ideapot-domain --test workbench_golden --test workbench --test connector_scope --test connector_scope_golden`(및 source 단위) -- expected: 새 golden 정확히 3, 기존 hex 변경 0.
- `cargo test -p ideapot-application --lib --test connector_teams --test persistence_conformance` 및 11.1–11.9 connector test target(`online_material`, `connector_failures`, `connector_credentials`, `connector_scope`, `connector_sharing`, `connector_refresh`, 11.7–11.9 것) -- expected: 통과.
- `cargo test -p ideapot-adapters --features connector,connector-fake --lib --test connector_teams --test connector_web`(및 11.3·11.7·11.9 adapter target), `-p ideapot-adapters --test event_wire`, `-p ideapot-cli`, `-p ideapot-server`(모든 target, `--features test-kit` 포함), `-p ideapot-web --features server` -- expected: 통과, key-set 단언 무변경 통과.
- PG·Turso persistence conformance(impl-rules 명령) -- expected: `connector_teams` 시나리오 통과.
- `cargo fmt --check`, touched crates clippy `-D warnings`(web wasm 포함), 라이선스 gate(새 crate 없음 — adapters의 workspace `url` 의존만) -- expected: 통과, 새 `#[allow]` 0.
- PG·Turso compose e2e(게이트 override 그대로; 같은 `connector-fake` 바이너리라 `/tmp/Dockerfile.e2e`·override 변경 없음): `teams-conversation`, `slack-conversation`, `connector-credentials`, `connector-scope`, `connector-refresh`, `online-material`, `topic-workbench`, `consensus` 뒤 전체 -- expected: 11.9 실제 수치 +1 / +1 / +3.

**Manual checks (if no CLI):**
- `git diff docker-compose.yml README.md`에서 사용자 hunk가 그대로이고 이 엔트리의 변경은 삽입·수치 줄뿐인지, `otel.rs`·`main.rs`에 이 엔트리의 diff가 없는지 확인한다.

## USER-DECISION DEFAULTS

1. 승인 D7: Teams는 11.9 Slack과 같은 대화 모델을 그대로 쓴다 — 허용 채널의 스레드 하나(root + 답글 전체) 또는 `conversation.max_window_days` 안의 시간 창(창 안 root 게시물만, 답글 제외)이며, 같은 인용 블록 renderer·문구·합의 비승격 규칙을 쓴다. Teams 전용 의미·문구·서비스를 만들지 않는다.
2. 1:1·그룹·회의 chat은 v1 범위 밖이며, chat 모양 링크·id는 네트워크 전에 11.9 `DirectConversation` 문장으로 거절하고 범위 허용 CLI도 거절한다(미확인 등록 불가).
3. 승인 D2 + 11.3 계약: 자격 증명은 운영자 소유 Entra 앱의 client secret 파일 하나이고, application 권한 client-credentials 교환만 한다(위임 OAuth·구성원별 토큰·인증서 자격 증명은 deferred). access token은 프로세스 메모리의 연결별 캐시에만 있고 재시작하면 사라진다.
4. 캐시 규칙: 만료 60초 전까지 재사용(`expires_in` < 61이면 캐시 안 함), client secret 지문(프로세스 무작위 키 HMAC-SHA-256)이 바뀌면 무효화, 연결당 동시 교환 하나, 캐시에서 꺼낸 토큰의 Graph 401에만 1회 재교환(또는 이미 갱신된 토큰 재사용), 토큰 endpoint 거부는 11.3 회전 재시도(파일 값이 바뀐 경우 1회)만 따른다. 요청당 교환은 최대 2회, 교환 실패는 캐시하지 않는다.
5. 경계 대응: 공개 팀의 표준 채널만 `Public channel`, 비공개 팀 표준 채널·비공개 채널·공유 채널은 `Private channel`, 모르는 값은 `InvalidResponse`(가져오지 않음). 공유 채널 전용 표지는 11.4 닫힌 집합을 넓혀야 하므로 두지 않는다. 경계 변경은 11.9 `boundary_changed`(이벤트 0, 다시 등록 안내)를 따른다.
6. 원본 링크는 Graph `webUrl`이 아니라 `message_link_origin`과 팀·채널·메시지 id로 만든 결정적 링크다(tenant id·제공자 query 미저장). 링크가 tenant 없이 열리는지는 DF-3 실제 smoke에서 확인한다.
7. HTML은 닫힌 규칙표로만 텍스트로 바꾼다: 멘션은 `@이름`(id 버림), 링크는 텍스트만(`href` 버림), 이모지는 alt, 이미지는 `[image]`, 첨부는 버리고 개수만, script·style·주석은 내용째 버림. 링크 주소·hosted content 보존은 deferred다.
8. root 게시물의 `subject`는 본문 첫 줄 `Subject: …`로 넣는다(대화 내용의 일부라서). 대안은 버리기.
9. 429(`Retry-After` 포함)는 기다리지 않고 즉시 `RateLimited`다(11.2). 토큰 endpoint 404·410은 원본 부재가 아니라 설정 오류이므로 `ProviderError`로 보내 11.6 접근 상실을 만들지 않는다. 토큰 endpoint 400·401·403은 `AccessDenied`다(오류 본문을 읽지 않으므로 세분하지 않음).
10. 시간 창은 Graph의 `lastModifiedDateTime` 내림차순을 믿고 창 시작보다 오래된 페이지에서 멈추되, 순서 위반·시각 모순은 `InvalidResponse`로 실패시킨다(불완전한 창을 성공으로 보이지 않음). 토큰 교환·메타데이터·페이지·답글 세기 요청은 모두 11.9 `conversation.max_requests`에 센다. Teams 전용 예산 키는 더하지 않는다(토큰 응답 16 KiB 상한은 프로토콜 상수).
11. 연결 설정은 v5로 올려 `kind: "teams"`(`graph_origin`, `message_link_origin`, `auth.scheme: "oauth_client_credentials"`, `token_url`, `client_id`, `client_secret_file`, `scope` = `…/.default`)를 받는다. `http` token·Graph origin은 `allow_http_credentials: true`(e2e 가짜만)일 때만 허용한다.
12. 실제 Graph·Entra 연결은 D9대로 DF-3 데이터 처리 승인, `ChannelMessage.Read.All`·`Team.ReadBasic.All`·`Channel.ReadBasic.All` 관리자 동의, Teams protected API 승인 뒤 hitl smoke로 미루고 CI·e2e는 가짜 토큰 endpoint·가짜 Graph만 쓴다. resource-specific consent는 deferred다.
13. 새 golden은 정확히 셋(`workbench_material_registered_teams_thread`, `workbench_material_registered_teams_unconfirmed`, `connector_scope_granted_teams_channel`)이고 새 이벤트 변형은 없다.
14. 새 browser spec 1개·정확히 3 tests로 11.9 완료 시점의 실제 수치(11.6 후 67 / 66 / 186에 11.7·11.8·11.9 증분을 더한 값)에서 +1 spec files / +1 existing / backend stack당 +3 tests를 목표로 한다. 새 웹 명령이 없으므로 응답 유실 회귀는 Teams 경로로 11.9 등록 명령을 한 번 더 확인한다.
