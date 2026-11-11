---
title: 'Git 최신 버전과 검토 버전 구분'
type: 'feature'
ticket: '8'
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
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/epic-connector-inputs/story-connector-refresh-plan.md'
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/epic-connector-inputs/story-connector-git-plan.md'
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/epic-connector-inputs/story-connector-scope-plan.md'
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/epic-connector-inputs/story-connector-failures-plan.md'
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/ux-ideapot-shared-context/EXPERIENCE.md'
warnings: ['oversized']
deferred: []
---

표기: Code Map에서 "확인"으로 적은 경로·심볼은 HEAD `dbc43f8`와 11.1 진행 중 working tree에서 직접 읽은 실제 코드다. **선행 계획 이름**(아직 코드에 없음)은 다음 계획이 정의한다. 11.1 `story-connector-online-tracer-plan.md`(`ConnectorFetchPort`, `services/connector.rs`, `connector-fake`; 일부는 working tree에 있음), 11.2 `story-connector-failures-plan.md`(`ConnectorIssue::ConnectionNotConfigured`, `ConnectorAdmission`, `MaterialRevised.connector`, `MaterialState.connector`, fold `malformed`, 자료 개정 반응 공용 helper, raw 미러 `try_from` decode 검증), 11.3 `story-connector-credentials-plan.md`(`ConnectorSecret`, `bearer`, 회전 재시도), 11.4 `story-connector-scope-plan.md`(`git-scope-v1` 범위 계약, `ConnectorSource.grant`, `MaterialRefs::scope_revoked`), 11.5 `story-connector-sharing-plan.md`, 11.6 `story-connector-refresh-plan.md`(`MaterialUpstreamChanged`, `MaterialAccessRestored`, `MaterialState::{known_upstream, pending_upstream}`, `decide_observe_upstream`, `decide_restore_access`, `MaterialRevised.source_revision`, `refresh_online_material`, `adopt_online_material_version`, `RefreshOutcome`, `RefreshOnlineMaterialWire`, `AdoptOnlineVersionRequestWire`, `NewerOnlineVersionWire`, `OnlineMaterialWire.{can_refresh, newer}`, `OnlineMaterialCommands`, e2e helper `refreshOnline`·`adoptNewer`), 11.7 `story-connector-git-plan.md`(작성 완료된 계획 파일과 Design Notes `FakeGitHost 계약`에서 읽은 이름: `crates/adapters/src/connector/{git.rs, fake_git.rs}`, `GitFetcher`, 합성 `ConnectorFetcher`, `FakeGitHost`, `crates/web/src/git_material.rs`, S-05 줄 `Reviewed commit: {sha}`·`Tracking: branch {name} — newer commits are only observed, never adopted automatically.`·`Not tracked: registered at a tag.`/`… at a commit.`, 11.6 Git 거절 `Refreshing a Git document is not available yet.`, 제어 `POST …/commits {branch, from?, committed_at?, files, deletes}`·`PUT …/faults/{*path}`·`GET …/hits/{*path}`, e2e 고유 브랜치 `e2e-{run}`·경로 `docs/e2e-{run}/…`, `ConnectorKind::Git`, `ConnectorVersion::GitCommit`, `ConnectorSource.git: Option<GitSource { reference: GitReference::{Branch(ContentRef), Tag(ContentRef), Commit(GitObjectId)}, pin: Option<GitPin { commit: GitObjectId, blob: GitObjectId, committed_at_micros }> }>`, `original_location` 본문 `{owner}/{name}:{path}`, 경계 `ConnectionInternal` 고정, `ConnectorIssue::{NotAFile, LfsPointer}`, `fetch_git(GitFetchRequest { connection: &GitConnection, repository: &GitRepository, path: &GitPath, at: GitAt, budget: &GitBudget, credential, permitted: &PermittedGitScopes }) -> GitFetchOutcome::{Fetched(GitDocument { commit, blob, committed_at_micros, bytes }), Failed, Refused}`, input-budget v5 `git { max_bytes, max_chars, timeout_ms }`, 연결 설정 version 3(`kind: "git"`, `repositories`, `api_base`), 가짜 Git API 포트 8092 `/api/v3`의 `GET /repos/{o}/{r}/commits/{ref}`·`GET /repos/{o}/{r}/contents/{path}?ref={sha}`, 제어 `PUT /__control/git/{o}/{r}`·`POST /__control/git/{o}/{r}/commits`·`PUT /__control/git/{o}/{r}/tags/{t}`·`GET /__control/git/{o}/{r}/hits`, `preview_git_document`/`register_git_document`, e2e helper `fakeGitRepo`·`fakeGitCommit`·`fakeGitHits`·`gitPreview`·`gitRegister`, `connector-git.spec.ts` 4 tests → 68/67/190, 11.7은 Git 새로고침·채택을 막는다(`can_refresh` false)). 이 문서가 새로 제안하는 타입·필드·함수·DTO·server fn·문구·제어 API·spec(`ReviewedAtSource`, `MaterialUpstreamChanged.reviewed_at_source`, `MaterialState::{known_reviewed, reviewed_unavailable}`, `track_git`, `GitTrackRequest`, `GitTrackOutcome`, `compare_online_versions`, `services/connector/diff.rs`, `VersionDiffBudget`, `OnlineVersionDiffWire`, `online_version_diff`, `connector-git-versions.spec.ts` 등)은 모두 **계획 전용**이다. 착수 시 11.1–11.7의 실제 구현을 다시 읽고 이름이 다르면 실제 이름을 따르되 아래 `<intent-contract>`의 행동·보안 계약을 보존하고 차이를 Implementation Notes에 적는다. D2·D3·D4·D5·D6·D8·D9는 사용자가 2026-11-11 권장안으로 승인했다.

<intent-contract>

## Intent

**Problem:** 11.7이 끝나면 Git 문서는 등록 시점 commit SHA로 고정된 사본뿐이고 새로고침·채택이 막혀 있다(`can_refresh` false). 11.6의 새로고침을 그대로 쓰면 Git의 의미를 잃는다. 다른 파일만 바꾼 commit도 "최신"이 되고, 추적 브랜치(최신)와 사람이 검토한 SHA(검토 버전)가 구분되지 않는다. force push로 검토 SHA가 원본에서 사라지는 상황도 표현할 수 없다. 또 11.6이 미룬 '검토 버전과 최신 버전의 차이 보기'가 없어서 구성원은 무엇을 채택하는지 비교하지 못한 채 채택하게 된다(S-05 Git 행: "최신 버전과 전달·검토한 버전을 구분").

**Approach:** 11.6의 `Refresh from source`·`Adopt this version`을 Git 자료에 연다. 새로고침은 새 port 호출 `track_git` 한 번으로 추적 브랜치 head에 고정한 **경로 범위 이력**(그 경로를 바꾼 가장 최근 commit)과 그 commit의 문서를 가져오고, 검토 SHA가 head의 조상인지(`compare` 상태)를 확인한다. 정규화 본문 digest가 바뀌었거나 검토 SHA의 원본 상태(`ReviewedAtSource`)가 바뀌었을 때만 11.6의 관찰 사실 `MaterialUpstreamChanged`(최소 확장: 선택 필드 `reviewed_at_source`)를 남긴다. 검토 SHA는 채택(`MaterialRevised`)할 때만 옮겨진다. 검토 SHA가 원본에서 사라져도 저장 사본은 그대로 두고 `Reviewed version unavailable at the source`로만 표시한다. 경로 없음·이름 변경·브랜치 없음·저장소 거부는 11.6의 접근 상실이다. SHA·tag로 고정 등록한 문서는 추적하지 않는다. 등록자 전용 읽기 `Compare with the reviewed version`은 Web·Git 공통으로 두 버전을 예산 안의 줄 단위 side-by-side diff로 보여 준다.

## Boundaries & Constraints

**Always:**

- **누가·언제(D3·D6, 11.6 그대로).** 새로고침·채택·비교는 그 자료의 등록자만 한다. connector 자료는 항상 `Registrant`이다. 행위자는 요청한 구성원이고 예약·백그라운드 동기화는 없다. 명령 순서·replay·commit 모양·receipt 규칙·고정 문장은 11.6 Always를 따른다. 이 엔트리는 그 경로 안에 Git 분기만 더한다. 새 web 명령·새 command key·새 요청 digest는 없다. Git 자료도 11.6의 `RefreshOnlineMaterial`·`AdoptOnlineMaterialVersion` key와 같은 digest 배치를 쓴다.
- **추적 대상(D8).** 11.7 `GitSource.reference`가 `Branch`인 확인된 Git 자료만 추적한다. `Tag`·`Commit` 고정 자료는 `can_refresh` false이고, 서버 새로고침은 fetch 0·쓰기 0으로 `This document is pinned to a fixed revision and is not tracked.`를 낸다. 11.7의 임시 거절 `Refreshing a Git document is not available yet.`(문장·테스트·key-set 기대)은 이 엔트리가 제거하고 이 규칙으로 바꾼다. 순서는 11.6의 connector 자료 판정 바로 뒤, 미확인 판정 앞이다. 채택할 관찰도 생길 수 없다. 검토 버전 표시는 `GitPin`뿐이다.
- **경로 범위 최신(D8 핵심).** 새로고침 한 번은 `track_git` port 호출 한 번이다(아래 Design Notes 순서, HTTP 요청 최대 4개, `git.timeout_ms`가 전체를 덮음). (1) 브랜치 head `H`를 읽는다(`commits/heads/{branch}`). (2) `H`에서 경로를 바꾼 가장 최근 commit `L`을 읽는다(`commits?sha=H&path={path}&per_page=1`). (3) 검토 SHA `R`(현재 버전의 `GitPin.commit`)의 도달 여부를 읽는다(`R == H`이면 생략, 아니면 `compare/{R}...{H}`의 `status`만). (4) `L`의 문서를 읽는다(`contents/{path}?ref=L`, 11.7 정규화·형식·LFS·크기 규칙 그대로). 모든 요청은 불변 SHA `H`·`L`에 고정되므로 요청 사이에 브랜치가 움직여도 결과가 섞이지 않는다. '최신 버전'은 `L`이다. 다른 경로만 바꾼 commit은 `L`을 바꾸지 않는다. 경로를 건드렸지만 정규화 본문이 같으면(줄바꿈만 바뀜, 되돌림) 11.6 비교 규칙(`body_sha256` 같음)에 따라 변경이 아니다. 같음 판정에는 commit SHA·blob SHA를 쓰지 않는다. 그것들은 기록하고 보여 주기만 한다(blob은 줄바꿈만 바뀐 commit에서도 바뀐다. 11.7 순차 계약도 같은 규칙으로 맞췄다: blob은 11.7 adapter의 무결성 검증과 표시에만 쓴다; 기본안 1).
- **검토 버전의 원본 상태.** `compare` 상태가 `identical`·`ahead`이면 `ReviewedAtSource::OnTrackedBranch`, `behind`·`diverged`이거나 404·422(commit 없음; head 조회가 이미 성공했으므로 저장소 접근 문제가 아님)이면 `ReviewedAtSource::Unavailable`이다. 그 밖의 상태값·5xx·시간 초과는 새로고침 전체를 상태 불변 미확인으로 만든다(도달 여부를 추측하지 않음). `Unavailable`은 접근 상실이 아니다. 저장 사본·현재 버전·인용·근거 가능 여부는 그대로이고, 등록자 S-05에만 표시된다.
- **관찰 기록 규칙(11.6 최소 확장).** `MaterialUpstreamChanged`에 `#[serde(default, skip_serializing_if = "Option::is_none")] reviewed_at_source: Option<ReviewedAtSource>`를 더한다(canonical None 생략, 11.6 golden 바이트 불변). Git 관찰은 Some 필수, Web 관찰은 None 필수다. 관찰의 `connector`는 현재 버전의 Git `ConnectorSource`이며 `pin`만 `L`의 `{commit, blob, committed_at_micros}`로 바꾼다. 같은 connection·`reference` `ContentRef`(재사용, 새 content write 없음)와 같은 `original_location`을 쓰고, `source_revision` 본문은 `L`의 hex다. domain `MaterialState`에 `known_reviewed: ReviewedAtSource`(등록·채택·Import again 개정 때 `OnTrackedBranch`, Git 관찰 때 그 값)를 더한다. 11.6 `decide_observe_upstream`의 dedupe를 "digest ≠ `known_upstream` **또는** `reviewed_at_source` ≠ `known_reviewed`일 때만 기록"으로 넓힌다(Web은 앞 조건만). 그래서 같은 관찰은 몇 번 반복해도 이벤트가 0이다. 본문이 현재 버전과 같아도 도달 여부가 바뀌면 기록한다(이때 11.6 규칙대로 `pending_upstream`은 없음). fold의 `MaterialRefs::reviewed_unavailable()` = `known_reviewed == Unavailable`이다.
- **채택 = 검토 SHA 이동(11.6 그대로).** 채택은 `pending_upstream`의 저장 본문으로 `MaterialRevised`를 기록한다. 이 이벤트의 `connector`는 관찰의 Git 출처(`pin` = `L`)이고 `source_revision`은 `L` hex다. 그래서 현재 버전의 `GitPin.commit`, 곧 검토 SHA가 `L`로 옮겨지고 `known_reviewed`가 `OnTrackedBranch`로 돌아간다. 원본을 다시 가져오지 않는다. 그 사이 `L`이 force push로 사라졌어도 사람이 본 사본을 채택하며, 다음 새로고침이 다시 판정한다. 반응은 11.2 공용 helper와 기존 audience 규칙(등록자의 3.9 표시, 3.10 AI stale, S-09·다른 구성원 불변)이다. 활성 공유 중 채택 거절, 11.4 범위 철회 거절, 열린 상실 거절도 11.6 그대로다. 검토 버전이 `Unavailable`이어도 채택은 허용한다(그것이 회복 경로다).
- **접근 상실(11.6 규칙의 Git 대응).** head 조회 404·422(브랜치 없음), 경로 이력이 빈 목록, `L`의 contents 404(삭제·이름 변경·이동), 어느 요청이든 401·403(11.3 회전 재시도 뒤)은 `AccessDenied`/`NotFound`이며 11.6의 고정 사유 `MaterialAccessLost`다(구별하지 않음). 이후 성공하면 `MaterialAccessRestored`다. 이름 변경·이동을 **따라가지 않는다**: 새 경로는 범위 밖일 수 있고 같은 문서라는 판단이 원본 권한을 넓힌다. 새 경로를 알아내려고 commit의 파일 목록을 읽지 않는다(범위 밖 이름 oracle 금지). S-05는 열린 상실이 있는 Git 자료의 등록자에게 고정 안내 `If the document was moved or renamed, register it again from its new path.`를 11.6 철회 안내와 함께 보인다. `NotAFile`·`LfsPointer`·`TooLarge`·`UnsupportedFormat`·5xx·429·시간 초과·`CredentialsMissing`·`ConnectionNotConfigured`·정책·11.4 범위·admission 거절은 이벤트·content·receipt 0인 상태 불변이다(11.6 목록 + 11.7 새 issue).
- **범위·자격 증명(D4·D2).** 새로고침은 fetch 전에 11.4 Git 범위(`git-scope-v1`, repo + 경로 접두사, ref는 범위가 아님)로 저장된 `original_location`을 다시 판정하고, commit에 scope stream expected version을 더한다(11.4 규칙). port의 모든 요청은 그 연결의 `api_base` origin과 11.3 `bearer`를 쓴다. 11.7 adapter의 hop 검사·`set_sensitive`·redirect 정책을 재사용하며, 저장소 권한을 넓히는 경로(다른 repo, 범위 밖 경로 조회)는 없다. `compare` 응답의 `files`·`commits` 목록과 commit message·author는 읽지 않고 버린다(상태값·SHA·committer 시각만 사용).
- **비교 읽기(11.6이 미룬 diff, Web·Git 공통).** 새 등록자 전용 읽기 `compare_online_versions(ports, principal, CompareOnlineVersions { topic_id, material_id })`는 full snapshot 하나와 content 읽기 2개(현재 버전 본문, `pending_upstream` 본문)만 쓴다. 원본 fetch는 0이다. 순서는 다음과 같다. 인증 → `member_snapshot`(비구성원·없는 사안은 같은 `not found`) → 가시성(아니면 11.2 `The material is not available. Reload the workbench.`) → 등록자(아니면 `Only the member who registered this material can compare its versions.`, `pending_upstream` 유무와 무관한 같은 문장) → connector 자료·malformed·철회(철회는 기존 `Withdrawn` 문장) → `pending_upstream` 없음(`There is no newer version to compare.`) → 두 본문 읽기(실패·digest 불일치는 `Unavailable`; '차이 없음'으로 보이지 않음) → 순수 함수 `line_diff`. 결과는 기록하지 않는다(AD-5 파생 읽기). 응답은 등록자에게만 가고 SSE·알림·로그·span·AI에는 들어가지 않는다.
- **diff 예산·의미(D5, `config/input-budget.json` v5 새 `version_diff` 절).** 줄은 `text.split('\n')`로 나눈다(마지막 개행 차이도 보이게 함). 공통 머리·꼬리 줄을 먼저 뺀 뒤 줄 단위 Myers로 계산하고 편집 거리 상한을 둔다. 새 외부 crate는 쓰지 않는다. 한쪽이라도 `max_lines`를 넘으면 `TooLong`, 편집 줄 수가 `max_changed_lines`를 넘으면 `TooDifferent`다. 둘 다 diff 행 없이 두 버전 표지만 주고, 사용자는 11.6 `Show the newer version`으로 전문을 본다. 같은 hunk의 삭제·추가는 순서대로 짝지어 `changed` 행으로, 남는 것은 `removed`/`added` 행으로 만든다. 변경되지 않은 줄이 `2 × context_lines`보다 길게 이어지면 앞뒤 `context_lines`만 남기고 `skipped { count }` 행 하나로 접는다. 줄 번호는 1부터 센다. 줄 안 강조는 없다.
- **이스케이프·비노출(UI).** diff와 버전 본문은 Dioxus 텍스트 노드로만 그린다. `dangerous_inner_html`·Markdown 렌더·링크 자동 변환은 없다. 각 줄 요소는 `dir="ltr"`과 `unicode-bidi: isolate`, `white-space: pre-wrap`을 쓴다. 그래서 한 줄의 bidi 제어 문자가 이웃 줄이나 열을 뒤바꾸지 못한다. 11.1 정규화가 `\t`·`\n` 밖의 C0를 이미 거절한다. 줄 상태는 색만이 아니라 표지 열(`−`/`+`/`~`)과 보조 기술 텍스트(`removed`/`added`/`changed`)로도 알린다. DTO에는 구성원 UUID·material id 반향·저장소 URL·`api_base`·secret이 없다. 버전 표지는 commit hex·ETag 원문·`sha256:` 표지뿐이다.
- **웹 상태.** 비교 패널은 요청할 때만 읽는다. 항상 열려 있는 페이지 읽기에 더하지 않고 live 재조회도 하지 않는다. 패널은 응답의 `latest.sha256`을 기억한다. live 갱신으로 `newer.sha256`이 바뀌거나 사라지면 행을 버리고 `A newer version was found since this comparison. Compare again.`(사라짐: `There is no newer version to compare.`)를 보인다. 읽기 실패는 `The comparison could not be loaded. Try again.`이고 빈 diff로 그리지 않는다. 11.6 `Adopt this version`의 retained request(sha 고정)는 비교 패널이 바꾸지 않는다.
- **새 이벤트 checklist(6.1, 기존 변형 필드 확장).** 새 `DomainEvent` 변형은 없다. 확장한 `MaterialUpstreamChanged`는 domain canonical·golden, raw 미러 `try_from` decode 검증, `event_wire` round-trip, `ledger_codec` 재구성 동일성, PG/Turso·memory 귀속(기존 arm)을 거친다. decode가 거부해 사안 읽기가 `Unavailable`이 되는 경우는 다음과 같다. Git 관찰의 `reviewed_at_source` None, Web 관찰의 Some, 관찰의 `reference`가 Branch가 아니거나 현재 버전과 다른 `ContentRef`, `pin` None, `source_revision` 본문 ≠ `pin.commit`(content 대조는 fold의 malformed), hex 형식 위반. 기존 golden `.hex`(11.1–11.7 것 포함) 바이트는 바꾸지 않는다. 새 golden은 정확히 셋이다: `material_upstream_changed_git`, `material_upstream_changed_git_reviewed_unavailable`, `material_revised_git_adopted`.
- 사용자 미커밋 파일(`.env.example` `.gitignore` `Cargo.lock` `README.md` OTel 절 `docker-compose.yml` `xtask/src/observe.rs` `crates/server/{Cargo.toml,src/main.rs,src/otel.rs}` `docs/devcontainer-host-browser.md`)은 고치지 않는다. 예외는 `README.md` 11.7 Git 절 안의 삽입과 e2e 수치 줄뿐이다. compose·Dockerfile·`/tmp` override도 바꾸지 않는다(가짜 Git 호스트는 11.7의 `connector-fake` 바이너리 안에서 확장).

**Never:** 자동 채택, 새 `ChangeCauseKind`, 관찰만으로 재검토·stale·사안 전진, 비등록자의 새로고침·채택·비교, 예약·webhook 동기화, tag·SHA 고정 자료의 추적이나 tag 이동 감지, commit SHA·blob SHA로 같음 판정, `compare`의 파일 목록·commit 목록·message·author 읽기나 저장, 이름 변경·이동 추적과 새 경로 노출, 검토 SHA 소실을 접근 상실·철회·미확인으로 기록하기, 검토 SHA 소실 때 저장 사본 삭제·숨김, 도달 여부를 실패에서 추측하기, 새 web 명령·command key·요청 digest 변경, diff 결과 저장·캐시·SSE·AI 전송, 줄 안 강조·단어 diff·3-way merge, diff에 HTML·Markdown 렌더, 새 외부 crate(diff 포함), 실패 시도 이력 저장, attention 항목·새 `ChangeKind`(11.11), Slack·Teams(11.9·11.10), git smart HTTP(D8 C), 실제 Git 호스트를 쓰는 CI·e2e(D9), `serde_json::Value`, 새 `#[allow(clippy::...)]`, 기존 golden 변경, `std::fs`·`std::time` 직접 사용.

## I/O & Edge-Case Matrix

| 상황 | 입력 / 상태 | 결과 | 오류 처리 |
|---|---|---|---|
| 다른 파일만 바뀜 | 브랜치 `main` 등록(R = H0), 이후 `other.md`만 바꾼 commit | 요청 3–4개(head·경로 이력·compare·contents), `L` 불변, digest 같음 → 이벤트 0, `up_to_date` | 11.6 `The source has the version this topic uses. Nothing was changed.` |
| 경로 변경 | 문서를 바꾼 commit C1 | `MaterialUpstreamChanged`(`pin.commit` = C1, `reviewed_at_source` OnTrackedBranch, sha B) 1, content 2; S-05 등록자에게 검토·최신 두 commit 표시; 사안 버전·주장·근거 불변 | 다른 구성원 응답·DOM·SSE에 없음 |
| 반복 | 그대로 다시 | 이벤트 0, `still_newer` | 11.6 문장 |
| 줄바꿈만·되돌림 | CRLF만 바꾼 commit / 원래 본문으로 되돌린 commit | 이벤트 0 / 관찰(sha = 현재) 1, `pending_upstream` 없음 | — |
| 비교 | `Compare with the reviewed version` | 원본 fetch 0; side-by-side 행(`changed`/`removed`/`added`/`skipped`), 줄 번호, 요약 | 비등록자·비가시·관찰 없음은 각 고정 문장, content 실패 `Unavailable` |
| 비교 예산 | `version_diff.max_lines`+1줄 / 편집 > `max_changed_lines` | `TooLong` / `TooDifferent`, 행 없음 | 고정 문장 + `Show the newer version` 안내 |
| 채택 | `Adopt this version`(sha B) | `MaterialRevised` v2(`pin` = C1, `source_revision` C1), 검토 SHA 이동, 등록자 인용 주장 3.9 표시 | 11.6 거절 문장들, 쓰기 0 |
| force push(본문 같음) | 브랜치를 R이 조상이 아닌 commit으로 이동, 경로 본문 동일 | 관찰(sha = 현재, `Unavailable`) 1, `pending_upstream` 없음; S-05 `Reviewed version unavailable at the source…`와 `The tracked branch still has the same text.`; 저장 사본·인용·근거 가능 그대로 | 결과 `reviewed_unavailable` |
| force push(본문 다름) | 같은 이동 + 경로 본문 변경 | 관찰(sha C, `Unavailable`) 1; 두 표시 + 채택 가능 | 채택하면 `known_reviewed` OnTrackedBranch |
| 소실 지속·복귀 | 다시 새로고침 / 브랜치를 R 위로 되돌림 | 이벤트 0 `still_reviewed_unavailable` / 관찰(`OnTrackedBranch`) 1 `reviewed_available` | — |
| 검토 commit 제거 | 제어 API로 R 삭제(GC 모사) → `compare` 404 | `Unavailable` 관찰(상실 아님) | — |
| 경로 삭제·이름 변경 | 경로를 지우거나 옮긴 commit | `MaterialAccessLost`(고정 사유) 1 + S-05 이름 변경 안내; 새 경로명은 어디에도 없음 | 이후 복원 commit → `MaterialAccessRestored` |
| 브랜치 삭제·저장소 거부 | head 404 / 401·403 | 접근 상실 1 | 11.6 문장 |
| 상태 불변 | 5xx·429·지연·`compare` 이상 상태·`NotAFile`·`LfsPointer`·크기 초과·자격 증명 없음 | 이벤트·content·receipt 0 | `Could not refresh: {describe}. Nothing was changed.` |
| 고정 등록 | tag·SHA 등록 자료 | Refresh 버튼 없음, 서버 거절 fetch 0 | `This document is pinned to a fixed revision and is not tracked.` |
| 범위 | 11.4 범위 철회·범위 밖 저장 위치 | fetch 0, 쓰기 0 | 11.4 문장 |
| 권한·재시도·경합 | 11.6 Matrix 해당 행 | 11.6 그대로(인가 뒤 replay, fetch 0) | — |
| 손상 저장 | Git 관찰의 `reviewed_at_source` None, Web 관찰의 Some, `reference` 불일치·Tag, `pin` None, 표지 ≠ `pin.commit` | decode 실패 또는 fold malformed → 사안·자료 읽기 `Unavailable` | 건너뛰지 않음 |

</intent-contract>

## Code Map

- `crates/domain/src/source.rs` — 확인(working tree): `ConnectorKind::Web`, `SourceBoundary::{PublicWeb, ConnectionInternal}`, `ConnectorVersion`, `ConnectorIssue::describe`, `ConnectorSource { kind, connection, provider, boundary, collected_at_micros, version, format, body_sha256, issue }`, `MaterialRegistered.connector`, `connector_is_consistent`, `MaterialState { material, version, body, attachment, withdrawn, access_lost_by }`, `evolve`, `MaterialRevised`, `decide_revise_material`, `MaterialAccessLost`, `decide_report_access_lost`, `SourceError::{ConnectorRevision, InvalidConnectorSource}`. 선행 계획 전용: 11.6 `MaterialUpstreamChanged`·`known_upstream`·`pending_upstream`·`decide_observe_upstream`, 11.7 `GitSource`·`GitReference`·`GitPin`·`GitObjectId`.
- `crates/application/src/ports/connector.rs` — 확인: `ConnectorFetchPort { config, fetch_web }`, `WebFetchRequest`, `FetchedBody`, `WebFetchOutcome::{Fetched, Failed, Refused}`(문자열 없는 닫힌 결과). 11.7이 `fetch_git`을 더한다(계획 전용).
- `crates/application/src/services/connector.rs`, `services/connector/{digest.rs, normalize.rs}` — 확인: `ConnectorPorts`, `online_sources`, `preview_online_material`, `register_online_material`, `version_kind_label`. 11.6 새로고침·채택과 11.7 Git 등록은 계획 전용이다.
- `crates/application/src/services/workbench.rs` — 확인: `MaterialVersionRefs::is_unconfirmed`(196행), `MaterialRefs::{is_unconfirmed, unavailable, malformed, excluded, ai_excluded, status}`(224–247행).
- `crates/application/src/input_budget.rs` + `config/input-budget.json` — 확인: `SUPPORTED_VERSION = 5`, `WebBudget`, 현재 절 `pdf, docx, image, offline, extraction, web`. 11.2 `connector`·11.7 `git` 절은 계획 전용이다.
- `crates/adapters/src/connector/{mod.rs, web.rs, address.rs, fake.rs}` — 확인: `FakeSource`, `DocumentSpec`(`deny_unknown_fields`), 제어 `PUT/DELETE /__control/documents/{path}`, `GET /__control/hits/{path}`, 메모리 상태, fixture 적재. `crates/server/src/bin/connector_fake.rs` — 확인: 가짜 서버 바이너리. 11.7이 포트 8092 Git API를 더한다(계획 전용).
- `crates/web/src/components/{comment_card.rs:38, comment_composer.rs:144, document_view.rs:91}` — 확인: 기존 `dangerous_inner_html` 사용처. 이 엔트리의 diff·본문은 이 패턴을 **쓰지 않는다**. `crates/web/src/command.rs` — 확인(11.1 Code Map): `use_controller`, `Recovery`.
- `crates/wire/src/workbench.rs`, `crates/wire/src/connector.rs` — 확인(11.1 진행 중): `MaterialWire`, 온라인 미리보기 DTO. 11.6 `OnlineMaterialWire.{can_refresh, newer}`·`NewerOnlineVersionWire`는 계획 전용이다.
- `e2e/support.ts` — 확인: `expectTopicVersionOf`(20행), `settledTopicText`(30행), `noLeaks`(100행), `replay`(106행), `events`/`kinds`(191–192행), `probe`(205행), `loseNextResponse`(1532행), `fakeDocument`/`fakeRemove`/`fakeHits`(2466–2478행), `onlinePreview`/`onlineRegister`(2490–2504행). 11.6 `refreshOnline`·`adoptNewer`, 11.7 `fakeGitRepo`·`fakeGitCommit`·`fakeGitHits`·`gitPreview`·`gitRegister`는 계획 전용이다.
- `Cargo.lock` — 확인: `similar`·`diff`·`imara-diff` 같은 diff crate가 없다(직접 구현 근거).
- EXPERIENCE `S-05` Git 행(129행) — 확인: "최신 버전과 전달·검토한 버전을 구분하며 저장소 권한을 넓히지 않음".

## Tasks & Acceptance

**Execution:**

- [ ] `crates/domain/src/source.rs` — `ReviewedAtSource::{OnTrackedBranch, Unavailable}`(serde 태그 = 변형 이름, `encode_enum_tag`). `MaterialUpstreamChanged.reviewed_at_source`(Always의 serde·canonical 규칙)를 더한다. `MaterialState.known_reviewed`(기본 `OnTrackedBranch`)를 두고, `evolve`는 등록·개정 때 `OnTrackedBranch`, Git 관찰 때 그 값으로 바꾼다. `decide_observe_upstream`에 Git 규칙을 넣는다: Branch 추적만, 관찰 `reference`가 현재 버전 것과 같은 `ContentRef`, `pin` Some, `source_revision`·`reviewed_at_source` 필수, Web은 None, dedupe 확장. 새 `SourceError::NotTracked`를 둔다. raw 미러 `try_from` 검증에 Always의 손상 규칙을 넣는다. 단위 테스트: evolve 표(관찰·채택·되돌림·소실·복귀), dedupe 두 축, decide 거절 표, decode 거부 표, 11.6 Web 관찰 JSON(필드 없음) decode 불변.
- [ ] `crates/domain/tests/workbench_golden.rs` + golden 정확히 셋(`material_upstream_changed_git`, `material_upstream_changed_git_reviewed_unavailable`, `material_revised_git_adopted`). 기존 hex 무변경이며 11.6 `material_upstream_changed_web` 바이트 동일을 단언한다.
- [ ] 영속 확장 checklist — `crates/adapters/tests/event_wire.rs`(Git 관찰 두 형태·Git 채택 round-trip, `ledger_codec` 재구성 동일), PG/Turso `topic_store`·`testkit/commit_memory.rs` 귀속은 기존 arm(테스트로 확인), `cargo check --workspace --all-targets --features ideapot-adapters/pg,ideapot-adapters/turso`로 struct literal(`MaterialUpstreamChanged {`, `MaterialState {`)을 갱신한다.
- [ ] `crates/application/src/ports/connector.rs` — `track_git(&self, GitTrackRequest<'_> { connection: &GitConnection, repository: &GitRepository, path: &GitPath, branch: &str, reviewed: &GitObjectId, budget: &GitBudget, credential: Option<&ConnectorSecret>, permitted: &PermittedGitScopes }) -> GitTrackOutcome`. `GitTrackOutcome::{Tracked(GitTracked { head: GitObjectId, latest: GitDocument, reviewed: ReviewedAtSource }), Failed(ConnectorIssue), Refused}`이고 문자열 payload는 없다. `testkit/connector_stub.rs`에 Git 추적 스크립트와 요청 종류별 호출 수(오라클)를 더한다.
- [ ] `crates/adapters/src/connector/git.rs`(11.7 파일) — `track_git`: Design Notes 순서·상태 대응표, `git.timeout_ms` 전체 timeout, 모든 hop에 11.7 검사·sensitive bearer, 목록·compare 응답에서 쓰는 키만 읽는 `deny_unknown_fields` 없는 최소 struct(`sha`, `commit.committer.date`, `status`). `files`·message·author는 역직렬화하지 않는다. hex 형식·`L`이 비어 있지 않음을 검증하고, 아니면 `InvalidResponse`다.
- [ ] `crates/adapters/src/connector/fake_git.rs`(11.7 `FakeGitHost` 위) — 문서 API: `GET /api/v3/repos/{o}/{r}/commits?sha={sha}&path={path}&per_page=1`(첫 부모를 따라가며 그 경로 blob이 부모와 다른 첫 commit, 없으면 `[]`, 모르는 sha 422), `GET /api/v3/repos/{o}/{r}/compare/{base}...{head}`(`{"status": …, "ahead_by", "behind_by"}`만, 모르는 commit 404). 제어 API 추가: 11.7 `POST /__control/git/{o}/{r}/commits`에 선택 키 `orphan: true`(부모 없는 commit을 만들고 브랜치를 그것으로 강제 이동해 force push를 모사; `from`과 함께 쓰면 거절), `PUT /__control/git/{o}/{r}/branches/{b}` `{sha}`(브랜치 강제 이동), `DELETE /__control/git/{o}/{r}/commits/{sha}`(GC 모사: 이후 그 sha는 404·422), `hits`에 `compare` 카운트를 더한다. 11.7 제어 API가 같은 일을 이미 하면 그것을 쓰고 차이를 Notes에 적는다.
- [ ] Adapter 테스트 — `crates/adapters/tests/connector_git.rs`(11.7 파일에 추가): 다른 파일 commit은 `L` 불변, 경로 commit은 `L` 이동, `R == H`면 compare 요청 0, compare 네 상태와 404, GC 뒤 `Unavailable`, 브랜치 없음 `NotFound`, 이름 변경 `NotFound`, 401·403, 5xx compare → `ProviderError`, 요청 수 ≤ 4, 지연 합이 timeout을 넘으면 `TimedOut`, 모든 요청에 bearer(가짜 서버 기록), compare 응답에 큰 `files`·악성 message가 있어도 결과 동일.
- [ ] `crates/application/src/services/connector.rs` — 11.6 `refresh_online_material`에 Git 분기를 넣는다: 추적 판정, 11.4 Git 범위 판정, 11.2 admission, 11.3 자격 증명, `track_git`, 11.7 정규화·digest, `decide_observe_upstream`·상실·회복 판정. 11.6 `adopt_online_material_version`은 Git 관찰에서 `MaterialRevised.connector`·`source_revision`을 채운다. `RefreshOutcome`에 `ReviewedUnavailable { newer }`, `ReviewedAvailable { newer }`, `StillReviewedUnavailable`을 더한다(이벤트 없는 결과의 선택: 관찰 있음 → `still_newer`, 아니면 소실 → `still_reviewed_unavailable`, 아니면 `up_to_date`). 새 `compare_online_versions`와 `VersionComparison`. 둘 다 `observe::command`/기존 read 관측만 쓰고 새 span 필드는 없다.
- [ ] `crates/application/src/services/connector/diff.rs`(새, 순수) — `line_diff(reviewed: &str, latest: &str, budget: &VersionDiffBudget) -> DiffOutcome::{Lines(DiffSummary { added, removed, changed, rows: Vec<DiffRow> }), TooLong, TooDifferent}`이고 `DiffRow::{Same, Changed, Removed, Added, Skipped}`(줄 번호 u32)다. 메모리는 O(D²)(D ≤ `max_changed_lines`)를 넘지 않는다. 단위 테스트: 손으로 쓴 기대 행 표(머리·꼬리·가운데 변경, 마지막 개행만 다름, 빈 문서↔한 줄, 짝짓기, 접기 경계 `2×context` 정확히·하나 초과), 예산 경계(정확히 상한 = 계산, 상한+1 = 거절), 탭·bidi·`<script>` 문자열이 그대로 보존됨.
- [ ] `crates/application/src/input_budget.rs`, `config/input-budget.json` — v5에 `"version_diff": { "max_lines": 5000, "max_changed_lines": 1000, "context_lines": 3 }`, `VersionDiffBudget`(`deny_unknown_fields`, 양수 검사, `context_lines ≤ 20`)과 단위 테스트 `VALID`를 갱신한다.
- [ ] `crates/wire/src/connector.rs` — `RefreshOnlineMaterialWire.outcome`에 `"reviewed_unavailable"|"reviewed_available"|"still_reviewed_unavailable"`(11.6 `newer` 필드 재사용). `OnlineMaterialWire`에 `#[serde(default, skip_serializing_if = "Option::is_none")] git_versions: Option<GitVersionsWire { tracked_branch: Option<String>, pinned: Option<String>("tag"|"commit"), reviewed_commit: String, reviewed_committed_at_micros: i64, reviewed_unavailable: bool }>`(등록자만; tag 이름은 11.7 표시 규칙). `NewerOnlineVersionWire`에 `#[serde(default, skip_serializing_if = "Option::is_none")] commit: Option<GitCommitWire { sha, committed_at_micros }>`. `OnlineVersionDiffRequestWire { topic_id, material_id }`(`deny_unknown_fields`), `OnlineVersionDiffWire { reviewed: DiffSideWire, latest: DiffSideWire, comparison: DiffComparisonWire }`. `DiffSideWire { version: Option<u64>, marker_kind, marker, committed_at_micros: Option<i64>, observed_at_micros: Option<i64>, sha256, lines }`. `DiffComparisonWire`(tag `kind`): `Lines { added, removed, changed, rows }`, `TooLong { max_lines }`, `TooDifferent { max_changed_lines }`. `DiffRowWire`(tag `kind`): `same { left, right, text }`, `changed { left, left_text, right, right_text }`, `removed { left, text }`, `added { right, text }`, `skipped { count }`. 착수 시 `MaterialWire`·`OnlineMaterialWire`·`RefreshOnlineMaterialWire` key-set 단언을 `crates/server/tests/*`·`crates/wire/tests`·`e2e/*`에서 grep해 갱신한다.
- [ ] `crates/web/src/git_material.rs`(11.7), `crates/web/src/online_material.rs`, `crates/web/src/workbench.rs` — server fn `online_version_diff(request)`(인증 → application, 오류 매핑은 11.1 선례). Git 자료의 11.6 최신 버전 블록에 Design Notes의 Git 줄, `Compare with the reviewed version` 버튼, `section[data-component="version-diff"]`(표 구조 `role="table"`, 열 머리 두 개, 행마다 표지 열과 sr-only 상태어)를 넣는다. 자료 행에는 `reviewed_unavailable` 줄, 고정 등록 줄, 이름 변경 안내를 넣는다. `can_refresh`는 Branch 추적이고 확인되었으며 미철회이고 범위가 철회되지 않은 등록자 자료에서만 참이다. 비교 패널 상태는 11.6 `OnlineMaterialCommands`와 같은 안정 컴포넌트가 소유한다(live 갱신으로 언마운트되지 않음). 웹 단위 테스트: SSR로 `<script>`·`&`·bidi 줄이 텍스트로 나옴(`dangerous_inner_html` 미사용 grep 단언), stale·사라짐·실패 문구, 예산 두 문구, 고정 등록 자료에 Refresh 없음, 비교 패널이 adopt retained request의 sha를 바꾸지 않음.
- [ ] 응용 테스트 — `crates/application/tests/connector_git_versions.rs`(새): Matrix 전 행에서 이벤트·content·receipt·`track_git` 호출 수·자격 증명 읽기 수를 단언한다. 그 밖에 다음을 확인한다. 관찰·소실 전후 사안 버전·정렬·주장 review need·근거 후보·`excluded()` 바이트가 같다. 채택 뒤 `MaterialRevised.connector.git.pin.commit == L`이고 다음 새로고침의 `reviewed`가 L이다(stub 요청 단언). 소실 중 채택이 허용되고 소실 표시가 닫힌다. 고정 등록은 호출 0이다. 11.4 범위 철회 뒤 호출 0이다. Git refresh·adopt 요청 digest가 11.6 배치와 같음을 손으로 쓴 바이트로 확인한다(**독립 오라클**). 비교 읽기의 권한 표(비구성원 `not found`, 공유받은 구성원은 `pending` 유무와 무관하게 같은 registrant 문장, 철회, 관찰 없음), content 손상 `Unavailable`, 비교가 fetch 0·쓰기 0이고 snapshot 1회임을 확인한다. 저장소 URL·`api_base`·secret·다른 구성원 UUID가 어떤 결과·오류 문자열에도 없다.
- [ ] Conformance — `crates/application/src/testkit/conformance/persistence/connector_git_versions.rs`(새, `persistence.rs` 등록, memory·PG·Turso): Git 등록 → 경로 관찰 → 반복 0 → 소실 관찰 → 채택 → 복귀 관찰 → codec 재구성 동일, commit fault rollback, 직접 넣은 손상 Git 관찰에서 `Unavailable`.
- [ ] `crates/server/tests/git_material_access.rs`(11.7 파일에 추가) — `online_version_diff`의 비인증·비구성원 `not found`, unknown field 거절, DTO 정확한 key set·UUID 부재, 공유받은 구성원의 워크벤치 JSON에 `git_versions`·`newer` 없음, 고정 등록 새로고침 거절 문장. 이어서 `ideapot-server`의 모든 test target을 돌린다. `crates/server/src/sse/tests.rs`: Git 관찰은 등록자에게만 `material`, 다른 구성원은 0이다.
- [ ] `e2e/connector-git-versions.spec.ts`(새, `existing` 등록), `e2e/support.ts`(새 helper `fakeGitBranch`(강제 이동), `compareVersions`만; 11.6·11.7 helper 재사용. commit 제거 제어는 in-process adapter 테스트만 쓴다) — **정확히 3 tests**. Design Notes "e2e 시나리오"를 따른다. 예산 값은 `../config/input-budget.json`에서 읽는다.
- [ ] `README.md`(11.7 Git 절 안 삽입과 e2e 수치 줄만), `_bmad-output/initiative-ideapot-shared-context/deferred-work.md`(추가만) — README: 경로 범위 최신 규칙, 검토 SHA 이동은 채택뿐, 소실 표시, 고정 등록 비추적, 이름 변경 비추적, 비교 화면과 `version_diff` 예산, e2e 수치 **69 spec files / 68 baseline / stack당 193 tests**. deferred-work: 이름 변경 추적(범위 안 새 경로 제안), tag 이동·고정 자료의 원본 확인, 줄 안·단어 diff, 큰 문서의 부분 diff, 실제 호스트 compare 의미 확인(D9 hitl).

**Acceptance Criteria:**

- Given 추적 브랜치로 등록한 Git 문서, when 다른 파일만 바꾼 commit 뒤 등록자가 새로고침하면, then 원본 요청은 실제로 가지만 이벤트가 0이다. 그 문서를 바꾼 commit 뒤에는 검토 commit과 최신 commit이 함께 보이는 관찰 하나만 생기고 사안 맥락은 그대로다.
- Given 관찰된 최신 버전, when 등록자가 비교를 열면, then 원본 fetch 없이 두 버전이 예산 안의 side-by-side 줄 diff로 텍스트로만 보인다. 채택하면 검토 SHA가 그 commit으로 옮겨지고 11.6 반응만 일어난다.
- Given force push나 commit 소실, then 저장 사본·현재 버전·인용이 그대로이고 등록자 S-05에 `Reviewed version unavailable at the source`가 보인다. 경로 삭제·이름 변경·브랜치 삭제·거부는 접근 상실이고 이후 성공은 회복이다. 일시 실패는 아무것도 바꾸지 않는다.
- Given tag·SHA 고정 등록, then 새로고침 경로가 없고 서버도 fetch 0으로 거절한다.
- Given memory·PG·Turso, then 같은 transcript·원자성이고 새 golden은 정확히 셋, 기존 hex 변경은 0이다. e2e는 11.7 완료 수치(목표 68 / 67 / 190)에서 **+1 spec / +1 existing / +3 tests = 69 / 68 / 193**이고 두 backend에서 외부 네트워크 없이 통과한다.

## Implementation Notes

## Plan Change Log

## Review Triage Log

## Design Notes

**왜 경로 범위 이력이고 브랜치 head 비교가 아닌가.** head SHA를 표지로 비교하면 모노레포에서는 거의 모든 새로고침이 "최신 있음"이 된다(D8 위반). `commits?sha=H&path=p&per_page=1`은 GitHub REST 호환 호스트가 공통으로 주는 경로 범위 이력이고, 결과 `L`은 불변 SHA라 contents를 `L`에 고정하면 요청 사이 경합이 없다. 같음 판정을 본문 digest로 두는 것은 11.6 비교 규칙과 같다. 판단 근거는 저장된 정규화 본문이고, CRLF만 바꾼 commit은 근거를 바꾸지 않는다.

**왜 `compare` 상태로 도달 여부를 보나.** force push 뒤에도 GitHub는 버려진 commit을 SHA로 한동안 돌려주므로 `GET commits/{R}` 200은 "원본에 있음"을 뜻하지 않는다. `compare/{R}...{H}`의 `ahead`·`identical`은 R이 추적 브랜치 이력 위에 있다는 뜻이다. head에 고정하므로 `L`(R보다 오래된 경로 commit일 수 있음)과 비교해 생기는 오판(`behind`)도 없다. 404·422는 head 조회가 성공한 뒤이므로 R 소실이다. 나머지 상태와 오류는 추측하지 않고 미확인으로 둔다(실패 = 미확인, '없음' 아님).

**요청 순서와 상태 대응(adapter).**

| 단계 | 요청 | 결과 대응 |
|---|---|---|
| 1 | `GET {api_base}/repos/{o}/{r}/commits/heads/{branch}` | 200 → H; 401·403 → `AccessDenied`; 404·422 → `NotFound`; 429 → `RateLimited`; 5xx·연결 → `ProviderError` |
| 2 | `GET …/commits?sha={H}&path={path}&per_page=1` | `[]` → `NotFound`; 첫 항목 `sha` → L, `commit.committer.date` → 시각; 형식 위반 → `InvalidResponse` |
| 3 | (R ≠ H일 때) `GET …/compare/{R}...{H}` | `identical`·`ahead` → `OnTrackedBranch`; `behind`·`diverged`·404·422 → `Unavailable`; 그 밖의 값 → `InvalidResponse`; 401·403 → `AccessDenied` |
| 4 | `GET …/contents/{path}?ref={L}` | 11.7 규칙(404 → `NotFound`, 디렉터리·symlink·submodule → `NotAFile`, LFS → `LfsPointer`, 크기) |

경로 세그먼트는 11.7 `GitPath`의 인코딩 규칙을 쓰고, query 값도 같은 인코더를 쓴다. 전체가 `git.timeout_ms` 하나다. 자동 재시도는 없다(11.3 회전 재시도만).

**왜 이름 변경을 따라가지 않나(기본안 6).** 새 경로가 11.4 접두사 밖일 수 있고, 따라가면 관리자가 허용하지 않은 문서의 존재·이름을 등록자에게 알려 준다(존재 oracle). "같은 문서"라는 판단도 호스트의 rename 추정이라 근거로 쓰기 어렵다. 그래서 접근 상실로 닫고 다시 등록하라고 안내한다. 새 등록은 11.4 판정을 다시 거친다.

**왜 관찰 이벤트 확장이고 새 이벤트가 아닌가.** 검토 SHA 소실은 원본 상태의 한 축이다. 11.6 관찰과 dedupe·알림·소비자 표(무시 arm)를 그대로 공유한다. 형제 이벤트를 두면 6.1 전체 checklist와 두 이벤트 간 순서 규칙이 새로 생긴다. 선택 필드는 기존 바이트를 바꾸지 않는다. 소실은 접근 상실이 아니다. 우리가 가진 근거(저장 사본)는 여전히 검토한 그 본문이고, 바뀐 것은 원본에서 다시 확인할 수 있는지뿐이므로 `excluded()`에 넣지 않는다(기본안 4).

**diff를 서버에서 계산하는 이유.** 예산·결과가 결정적이고 응용 테스트로 고정된다. wasm 번들에 diff 코드를 싣지 않는다. 등록자 전용 본문이 기존 읽기 경로와 같은 권한 판정을 받는다. 결과는 파생 읽기라 저장하지 않는다(AD-5). 4.7 교훈에 따라 요청당 snapshot은 하나이고, 열 때만 읽는다.

**고정 UI 문구.** 최신 버전 블록(Git): `Reviewed version: commit {short12} · committed {utc}`, `Latest at the source: commit {short12} · committed {utc} · found {utc}`, `Only commits that changed this document count as newer.`. 버튼 `Compare with the reviewed version`(진행 `Comparing…`). 비교 영역 `aria-label="Reviewed and latest versions side by side"`, 열 머리 `Reviewed version · v{n} · {marker}`(Web은 `Version in use · v{n} · {marker}`)와 `Latest at the source · {marker}`, 요약 `{a} added · {r} removed · {c} changed`, 접힘 `{n} unchanged lines`, 예산 `These versions are too long to compare line by line ({max} lines each at most). Use Show the newer version to read it in full.` / `These versions differ in more than {max} lines, too many to compare line by line. Use Show the newer version to read it in full.`, stale `A newer version was found since this comparison. Compare again.`, 실패 `The comparison could not be loaded. Try again.`. 자료 행: 추적·고정 줄은 11.7 문구(`Reviewed commit: {sha}`, `Tracking: branch {name} — …`, `Not tracked: registered at a tag.` / `… at a commit.`)를 그대로 쓴다(이 엔트리는 새 줄을 더하지 않음), 소실 `Reviewed version unavailable at the source: commit {short12} is no longer on branch {branch}. IdeaPot keeps the stored copy you reviewed.`, 같은 본문 `The tracked branch still has the same text.`, 이름 변경 안내 `If the document was moved or renamed, register it again from its new path.`. 새로고침 결과: `The reviewed version is no longer on the tracked branch at the source. The stored copy is kept.`, `The reviewed version is still unavailable at the source. Nothing was changed.`, `The reviewed version is on the tracked branch again.`(newer면 11.6 newer 문장을 이어 붙임). 서버 문장: `This document is pinned to a fixed revision and is not tracked.`, `Only the member who registered this material can compare its versions.`, `There is no newer version to compare.`. commit 전체 hex는 `title` 속성으로 준다.

**e2e 시나리오(정확히 3 tests, 11.7 규약대로 fixture 저장소 `team/handbook`(grant `/docs/`)에 테스트마다 고유 브랜치 `e2e-{run}`·경로 `docs/e2e-{run}/…`를 만들어 두 프로필 동시 실행 충돌 없음).** (1) owner·observer: owner가 브랜치 `e2e-{run}`의 `docs/e2e-{run}/plan.md`를 등록하고 자기 주장에 인용한다. `docs/e2e-{run}/other.md`만 바꾼 `fakeGitCommit` 뒤 Refresh하면 `fakeGitHits` 증가(요청이 실제로 감; 비공허), `up_to_date`, `kinds` 불변이다. `plan.md` 변경 commit 뒤 Refresh하면 검토·최신 commit 줄과 `Only commits…`가 보이고 `expectTopicVersionOf`로 사안 버전이 같다. Compare를 열면 손으로 쓴 기대 행(바뀐 줄 1 `changed`, 추가 줄 1 `added`, `<b>raw</b>` 줄이 텍스트로 보이고 DOM에 `b` 요소가 없음)이 나온다. 그다음 Adopt 응답을 유실시킨다(`loseNextResponse`). live 갱신·Reload 뒤 Retry 요청 바이트가 같고 `Adopted as version 2.`이며 개정 하나뿐이다. 검토 commit 줄이 최신 commit으로 바뀌고 주장에 3.9 표시가 붙는다. observer DOM·응답·SSE에 commit hex·문서 문장·저장소 이름이 없다(`noLeaks`; 양성 fence는 owner의 Topic members Markdown 등록 알림 도착). (2) force push와 고정 등록: `fakeGitCommit { orphan: true }`로 같은 본문의 고아 commit에 브랜치를 옮긴다. Refresh하면 소실 줄과 `still has the same text`가 보이고 Adopt·Compare가 없으며 `Stored copy SHA-256` 접두사가 그대로다. 다시 Refresh하면 `still unavailable`·이벤트 0이다. `fakeGitBranch`로 원래 commit에 되돌리고 Refresh하면 `on the tracked branch again`이다. 이어서 `fakeGitCommit { orphan: true }`로 본문이 다른 고아 commit에 브랜치를 옮기고 Refresh하면 소실 줄과 newer 블록이 함께 보이고, Adopt하면 검토 commit이 그 commit으로 바뀌고 소실 줄이 사라진다. fixture tag `v1`로 등록한 `docs/guide.md` 자료에는 Refresh 버튼이 없다. 그 자료로 만든 refresh 요청을 `replay`하면 pinned 문장이고 `fakeGitHits` 불변이다. (3) 이름 변경과 접근: `plan.md`를 `docs/e2e-{run}/moved/secret-name.md`로 옮기는(`files` + `deletes`) commit 뒤 Refresh하면 상실 줄·이름 변경 안내가 보이고 DOM·응답에 `secret-name`이 없다. 그다음 Refresh 응답을 유실시키고 Retry하면 상실은 하나뿐이다. 경로 장애 503(11.7 `PUT /__control/git/{o}/{r}/faults/{path}` `{status: 503}`)이면 `Could not refresh: …`·이벤트 0이다. 원위치 복원 commit 뒤에는 `Access to the source was restored.`이고 근거 후보에 돌아온다.

## Verification

구현 후 메인 검증자가 `local://impl-rules.md`의 환경·직렬 cargo 규칙으로 실행한다.

**Commands:**
- `cargo check --workspace --all-targets --features ideapot-adapters/pg,ideapot-adapters/turso` -- expected: 새 필드·변형 누락 0.
- `cargo test -p ideapot-domain --test workbench_golden --test workbench` 및 source 단위 -- expected: 새 golden 정확히 3, 기존 hex 변경 0.
- `cargo test -p ideapot-application --lib --test connector_git_versions --test connector_refresh --test online_material --test persistence_conformance` 및 11.2–11.7 connector test target -- expected: 통과.
- `cargo test -p ideapot-adapters --test event_wire`, `-p ideapot-adapters --features connector,connector-fake --test connector_git --test connector_web --lib`, `-p ideapot-wire`, `-p ideapot-server`(모든 target, `--features test-kit` 포함), `-p ideapot-web --features server` -- expected: 통과, key-set 단언 갱신.
- PG·Turso persistence conformance(impl-rules 명령) -- expected: `connector_git_versions` 통과.
- `cargo fmt --check`, touched crates clippy `-D warnings`(web wasm 포함) -- expected: 새 `#[allow]` 0, 새 crate 0.
- PG·Turso compose e2e(게이트 override 그대로): `connector-git-versions`, `connector-git`, `connector-refresh`, `online-material`, `private-revision`, `ai-stale`, `topic-workbench` 뒤 전체 -- expected: 69 spec / 68 existing / stack당 193 tests.

**Manual checks (if no CLI):**
- `git diff README.md`가 11.7 Git 절 안 삽입과 수치 줄뿐이고 사용자 OTel hunk가 그대로인지 확인한다. `grep -n dangerous_inner_html crates/web/src/online_material.rs crates/web/src/git_material.rs`가 비어 있는지 확인한다.

## USER-DECISION DEFAULTS

1. 승인 D8 A·D6 A: Git '최신'은 추적 브랜치 head에서 그 경로를 바꾼 가장 최근 commit이고 관찰 사실로만 남는다. 검토 SHA는 등록자가 채택(`MaterialRevised`)할 때만 옮겨진다. 같음 판정은 11.6처럼 정규화 본문 SHA-256이다(CRLF만 바뀐 commit은 변경이 아님). blob id는 무결성 검증·표시에만 쓴다(11.7 순차 계약과 합의).
2. 새로고침·채택은 11.6의 server fn·command key·요청 digest를 그대로 쓰고 Git 분기만 더한다. 새 web 명령은 없다.
3. 한 번의 새로고침은 head에 고정한 최대 4개 요청(head·경로 이력·compare·contents)이고 `git.timeout_ms` 하나가 전체를 덮는다. `compare`는 상태값만 읽고 파일·commit 목록·message·author는 읽지 않는다.
4. 검토 SHA가 추적 브랜치 이력에서 빠지거나(force push) 원본에서 사라지면 `Reviewed version unavailable at the source`만 표시하고(등록자 S-05), 저장 사본·현재 버전·인용·근거 가능 여부를 유지한다. 접근 상실이나 미확인이 아니다. 판정이 불확실한 응답은 상태 불변 미확인이다.
5. 검토 SHA 소실은 11.6 `MaterialUpstreamChanged`의 선택 필드 `reviewed_at_source`로 기록하고, 본문이 같아도 도달 여부가 바뀌면 기록한다. 새 `DomainEvent`는 없고 새 golden은 셋이다.
6. 경로 삭제·이름 변경·이동·브랜치 삭제·저장소 거부는 11.6 접근 상실(고정 사유)이다. 이름 변경은 따라가지 않고 새 경로를 알아내거나 보이지 않으며, 새 경로에서 다시 등록하라고 안내한다(범위 재판정).
7. tag·SHA로 고정 등록한 문서는 추적하지 않는다. Refresh가 없고 tag 이동·SHA 소실도 확인하지 않는다(deferred-work).
8. 소실 중에도 채택할 수 있다. 관찰한 commit이 그 뒤 사라졌어도 사람이 본 저장 사본을 채택하고, 다음 새로고침이 다시 판정한다.
9. 11.6이 미룬 diff는 Web·Git 공통 등록자 전용 읽기다. 서버가 줄 단위 Myers(새 crate 없음)로 계산하고 저장하지 않으며, 열 때만 읽고 live 재조회하지 않는다.
10. diff 예산은 input-budget v5 새 `version_diff` 절(fixture 값 `max_lines` 5000, `max_changed_lines` 1000, `context_lines` 3)이다. 넘으면 행 없이 이유만 보이고 11.6의 전문 보기로 안내한다. 실제 값은 DF-3 전에 정한다.
11. diff는 텍스트 노드로만 그리고 줄마다 bidi를 격리한다. 줄 안·단어 강조는 하지 않는다(deferred-work).
12. Git 버전 줄·소실 표시·비교는 등록자에게만 보인다. 공유받은 구성원은 11.5 공유 버전과 11.6의 상실·회복 줄만 본다.
13. 가짜 Git 호스트는 11.7 위에 경로 이력·compare 문서 API와 `orphan` 키·브랜치 강제 이동·commit 제거·compare hit 제어를 더한다. compose·Dockerfile은 바꾸지 않는다.
14. e2e는 새 spec 1개·정확히 3 tests로 11.7 목표 68 / 67 / 190에서 69 spec files / 68 existing / backend stack당 193 tests를 목표로 한다. diff 예산 경계·채택 경합·범위 철회는 application·server 테스트로 검증한다.
