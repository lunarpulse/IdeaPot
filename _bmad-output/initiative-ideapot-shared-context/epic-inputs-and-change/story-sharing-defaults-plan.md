---
title: 'CAP-15 기본 공유값 점검·관리(S-12)와 CLI 지정 관리자'
type: 'feature'
ticket: '15'
created: '2026-10-31'
status: 'built'
baseline_revision: 'be133a1b53bee4d68883219812c50445f29810e2'
route: 'full'
route_source: 'auto'
risk: 'high'
review: 'quick'
review_source: 'pinned'
lenses_ran: []
review_loop_iteration: 0
followup_review_recommended: false
context:
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/epic-inputs-and-change/epic-inputs-and-change.md'
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/architecture-ideapot-shared-context/architecture-ideapot-shared-context.md'
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/epic-inputs-and-change/story-only-me-plan.md'
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/epic-inputs-and-change/story-invariant-impact-plan.md'
warnings: ['oversized']
deferred: []
---

<intent-contract>

## Intent

**Problem:** 새 자료·입장을 등록할 때 공개 범위는 매번 "Choose explicitly"로 고르고, 조직 차원의 기본 공유값을 정하거나 확인할 곳이 없다. 기본값을 바꿀 수 있는 관리자 개념도 없어(`Principal`에 관리자 권한이 없고 사안 소유자가 자동 관리자가 될 위험이 있다) 기본값이 과거 비공개 내용을 소급 공개할 수 있는지, 누가 바꿀 수 있는지가 불분명하다.

**Approach:** 공유(sharing) 모듈이 소유하는 원장 기반 정책을 둔다. 배포 전체를 뜻하는 workspace 기본값 한 개와 topic별 재정의(override)를 두고 적용 순서는 topic 재정의 → workspace 기본값이다. 관리자는 `ideapot-cli admin`으로만 지정·해제하며 저장된 지정만으로 권한을 판단한다(사안 소유자는 자동 관리자가 아니다). 기본값은 새 자료·입장 등록 폼의 공개 범위를 미리 선택해 보이는 값일 뿐이며, 요청은 항상 구체 값을 담고 서버가 다시 검증한다. 기본값을 바꿔도 기존 항목의 공개 범위·공유·AI 대화는 바뀌지 않는다. S-12는 구성원에게 적용 값과 출처를 보이고 지정된 관리자에게만 변경을 허용한다.

## Boundaries & Constraints

**Always:**

- 값은 `Only me` | `Topic members` 두 가지다(자료는 `Registrant`/`TopicMembers`, 입장은 `Holder`/`TopicMembers`로 대응). 어떤 정책도 설정되지 않았으면 기본값이 없고 등록 폼은 지금처럼 "Choose explicitly"를 보인다(기존 동작·e2e 유지). 정책이 있으면 적용 값(topic 재정의가 있으면 그것, 없으면 workspace 기본값)을 미리 선택해 보이고 출처("Topic default" / "Workspace default")를 표시하며 사용자가 바꿀 수 있다.
- 이 스토리의 "workspace"는 배포 전체의 단일 범위이며 다중 workspace 엔티티·테넌트 격리가 아니다. 화면과 문서에 그렇게 밝힌다.
- 정책 이벤트(sharing 소유, 새 stream): `SharingAdminDesignated{account(actor id), designated_by}`, `SharingAdminRevoked{account, revoked_by}`(둘 다 고정 workspace 정책 stream), `SharingDefaultSet{scope: Workspace | Topic{topic_id}, audience, set_by}`(workspace는 같은 workspace 정책 stream, topic은 topic별 정책 stream). 새 이벤트는 canonical encoding·새 golden hex가 있고 기존 바이트는 바뀌지 않는다. 정책 stream은 topic snapshot에 억지로 귀속하지 않고 명령이 읽는 정책 stream(없으면 초기 상태 포함)의 expected version으로 원자적으로 막는다.
- 관리자 지정·해제는 CLI 전용이다(`ideapot-cli admin sharing admin add|remove --as <handle> --account <handle>`, 대상은 존재하는 Human 계정). 웹 정책 쓰기는 인증된 서버 주체의 저장된 관리자 지정을 확인하며 `--as`·client가 보낸 id·topic 소유 여부를 신뢰하지 않는다. AI/비 Human 주체는 거부한다. 관리자가 한 명도 없으면 아무도 정책을 바꿀 수 없고 기본값은 그대로(없음)다. 관리자 해제는 진행 중인 정책 쓰기와 원자적으로 충돌한다.
- 정책 변경(workspace 기본값, topic 재정의)은 지정된 관리자만 한다. topic 재정의는 그 topic에 접근할 수 있는 관리자만(topic 접근이 필요하다). 비관리자·topic 소유자·AI의 변경은 이벤트·내용 쓰기 없이 거부한다. 변경은 명령 멱등성(command id receipt)을 따르고 같은 명령은 첫 결과를 replay한다.
- 소급 금지: 정책 이벤트는 기존 자료·입장·AI 대화·요약·session insight·공유의 공개 범위를 바꾸지 않는다(읽기 때 기본값으로 재계산하지 않는다). 기본값 변경은 새 등록의 폼 미리 선택에만 영향을 준다. 변경 건수·영향 받는 기존 항목 수를 세지 않는다(숨은 항목 존재를 새기지 않는다).
- 기본값의 대상: 새 자료 등록과 새 입장 기록의 공개 범위 선택. 사안 구성원에게 이미 보이는 claim·opinion·workbench insight는 그대로 topic 공개다. 비공개 AI 대화·요약·session insight는 기본값과 무관하게 비공개로 시작하고 S-04에서 명시적으로 선택해야만 공유된다.
- "허용되지 않은 대상은 공개 전에 막는다": 기본값이 허용 대상을 넓히지 않는다. 서버는 등록 요청의 공개 범위를 검증하고(두 값만 허용), 기존 S-04 preview·commit의 수신자·입력 접근 검사를 그대로 쓴다. 새 관리자 설정 최대 공개 범위(ceiling)는 만들지 않는다.
- S-12 읽기: topic 구성원은 그 topic의 적용 값·출처·workspace 기본값(설정된 경우)·자신이 변경할 수 있는지 여부를 본다. 비구성원은 기존 접근 거부와 구분되지 않는다. 관리자 명단은 보이지 않는다(자기 관리자 여부만). 다른 topic의 정책은 그 topic 구성원에게만 보인다.
- 알림: 정책 변경은 해당 topic 구성원에게 내용 없는 무효화만(기존 `ChangeKind` 중 알맞은 것; 새 kind 없음). workspace 정책 변경은 토픽 알림을 만들지 않는다. 관리자 지정·해제는 알림이 없다.
- 세 backend(memory·PG·Turso)가 같은 결과를 낸다.

**Never:**

- 정책이 기존 항목의 접근을 바꾸거나 `ItemShared`를 자동 생성하지 않는다. 사안 소유자를 자동 관리자로 취급하지 않는다. 웹에서 관리자를 지정하지 않는다.
- 다중 workspace 엔티티, 관리자 설정 최대 공개 범위(ceiling), 역할 계층, 관리자 이력 화면을 만들지 않는다. 기존 golden hex·이벤트 바이트를 바꾸지 않고 migration·새 `ChangeKind`를 만들지 않는다.
- 기본값을 서버가 요청에 대신 채워 넣지 않는다(요청은 항상 구체 값을 담는다).

## I/O & Edge-Case Matrix

| Scenario | Input / State | Expected Output / Behavior | Error Handling |
|----------|--------------|---------------------------|----------------|
| 관리자 지정 | CLI, 존재하는 Human 계정 | `SharingAdminDesignated` | 존재하지 않음·비 Human Invalid, 이미 지정은 멱등 |
| 관리자 해제 | CLI | `SharingAdminRevoked`, 이후 쓰기 거부 | 지정 안 된 계정 멱등 |
| workspace 기본값 | 지정된 관리자, 유효 값 | `SharingDefaultSet{Workspace}`; S-12·새 폼에 반영 | 없음 |
| topic 재정의 | 지정된 관리자(topic 접근 가능) | `SharingDefaultSet{Topic}`; 그 topic만 | 접근 없음 NotFound |
| 비관리자·소유자 | 일반 구성원·topic 소유자 | 거부, 이벤트 없음 | Denied/Invalid |
| AI·비 Human | 비 Human 주체 | 거부 | Denied |
| 새 등록 | 정책 있음 | 폼이 적용 값·출처를 미리 선택, 사용자 변경 가능, 요청은 구체 값 | 잘못된 값 Invalid |
| 정책 없음 | 아무 정책 없음 | 폼은 "Choose explicitly" 그대로 | 선택 안 하면 기존 오류 |
| 소급 | 기본값을 넓힘 | 기존 자료·입장·AI 대화·공유 불변, 읽기 변화 없음 | 없음 |
| 폼 로드 후 변경 | 폼 로드 뒤 기본값 변경 | 제출된 구체 선택을 유지(새 기본값으로 대체하지 않음), 현재 권한 재확인 | 없음 |
| 경합 | 관리자 해제·정책 변경 동시 | 원자적 충돌 | Conflict |
| 재시도 | 같은 명령 재전송 | 첫 결과 replay | 같은 key 다른 digest Conflict |
| S-12 읽기 | 구성원 / 관리자 / 비구성원 | 적용 값·출처·편집 가능 여부 / 편집 / 존재 비노출 | 없음 |
| 다른 topic | 다른 topic | 그 topic 정책만 적용 | 없음 |
| AI 비공개 | 기본값 `Topic members` | AI 대화·요약·session insight는 비공개 시작 | 없음 |

</intent-contract>

## Code Map

- `crates/domain/src/sharing.rs`(또는 `sharing_policy.rs`), `lib.rs`, `access.rs` -- 정책 이벤트 3종, 결정·fold(관리자 집합, 적용 값 해석), canonical encoding, exhaustive 목록, 알림, 새 golden
- `crates/application/src/ports/*`, `services/sharing_policy.rs`(새) -- 정책 읽기·쓰기 handler, 정책 stream guard, 관리자 확인, 멱등
- `crates/application/src/services/{workbench,understanding}.rs`, wire -- 등록 폼이 적용 값·출처를 읽는 read model(`SharingPolicyWire`)
- `crates/adapters/src/{event_wire,ledger_codec}.rs`, `pg|turso/topic_store.rs`, `testkit/{commit_memory,conformance/persistence}.rs` -- 매핑·정책 stream 처리, 세 backend 시나리오
- `crates/cli/src/main.rs` -- `admin sharing admin add|remove`, `admin sharing default get|set`(검증·스크립트용)
- `crates/wire/src/*`, `crates/web/src/{routes,workbench,understanding,...}.rs` -- S-12 화면(topic 하위 route와 topic 화면 링크), 폼 미리 선택·출처
- `e2e/sharing-defaults.spec.ts`(새), `e2e/playwright.config.ts` testMatch, README spec 목록

## Tasks & Acceptance

**Execution:**

- [ ] domain -- 정책 이벤트·해석 규칙·새 golden, 옛 바이트 decode 테스트
- [ ] application·persistence -- 정책 handler, 관리자 확인, guard·멱등·경합, 세 backend conformance, 소급 금지·비관리자·소유자 거부 access 테스트
- [ ] cli -- 관리자 지정·해제와 기본값 조회·설정 명령
- [ ] wire·web -- S-12 화면, 새 자료·입장 폼 미리 선택·출처, 오류 매핑
- [ ] e2e·README -- 관리자 지정(CLI) 후 기본값 변경이 새 등록 폼에만 반영, 기존 비공개 자료·대화 불변, 비관리자·소유자 거부, 정책 없을 때 기존 폼

**Acceptance Criteria:**

- Given CLI로 지정한 관리자, when 기본값을 바꾸면, then 새 등록 폼에만 반영되고 기존 비공개 자료·AI 대화가 다른 구성원에게 보이지 않는다.
- Given 비관리자나 topic 소유자, when 기본값 변경을 시도하면, then 이벤트 없이 거부된다.
- Given 구성원, when S-12를 열면, then 적용 값과 출처(Topic/Workspace)가 보이고 비구성원에게는 존재가 보이지 않는다.
- Given 정책이 하나도 없을 때, when 등록 폼을 열면, then 지금처럼 "Choose explicitly"다.
- Given 기존 golden과 ledger 바이트, when 테스트를 돌리면, then 그대로이고 새 이벤트는 새 golden만 더한다.
- Given PG·Turso compose, when 등록된 e2e 전체를 돌리면, then 모두 통과한다.

## Implementation Notes

- 공유 정책은 기존 `LedgerReaderPort::load_events`로 읽고 `CommitPort`의 명시적 expected version(미존재는 0)으로 막는다. workspace는 고정 UUID 정책 stream, topic 재정의는 별도 namespace의 UUID v5 stream이며 topic 자체 id와 다르다. topic 정책도 topic snapshot 귀속에서 제외하고 구성원 접근은 별도 topic guard로 검증한다.
- 고정 workspace stream은 `962a4c89-4aa4-5dea-bcb4-16ea8cd23150`, topic 정책 namespace는 `1667dcc6-aa64-5fc9-8c26-a7bdfdd23150`이며 topic UUID의 16바이트로 UUID v5를 계산한다.
- CLI 전용 지정·해제는 신뢰된 운영 진입점이며 기존 Human 계정을 조회한 뒤 `SharingAdminDesignated`/`SharingAdminRevoked`를 기록한다. 웹 쓰기는 인증된 Human 주체와 저장된 지정만 확인한다. 의존성 4개는 `SharingPolicyCommandPorts`로 묶어 새 lint 예외 없이 기존 원자 commit·명령 receipt를 재사용한다.
- S-12 경로는 `/topics/:topic_id/sharing-settings`다. 구성원은 적용 값·출처와 자기 편집 가능 여부만 보며 관리자 명단은 노출하지 않는다. workspace는 배포 전체 단일 범위라는 설명을 화면·README에 명시한다.
- 자료·입장 폼은 공용 `read_sharing_policy` 결과를 새 초안 로드 시 읽고 값이 있을 때만 미리 선택한다. 명시적 사용자 선택과 진행 중 초안은 유지하고 성공한 등록 뒤 새 초안에서 정책을 다시 읽는다. 서버 등록 요청의 구체 audience 검증과 기존 S-04·AI 비공개 동작은 그대로다.
- 정책 이벤트는 기존 항목·본문·공유를 변경하거나 영향 항목 수를 계산하지 않는다. topic 재정의만 기존 `ChangeKind::Topic`의 내용 없는 무효화를 사용하며 workspace 변경·관리자 지정/해제는 토픽 알림을 만들지 않는다.
- CLI는 `admin sharing admin add|remove --as <handle> --account <handle> [--command-id <uuid>]`, `admin sharing default get --as <handle> [--topic <uuid>]`, `admin sharing default set --as <handle> [--topic <uuid>] --audience 'Only me'|'Topic members' [--command-id <uuid>]`다. topic 없는 get은 지정 관리자만 배포 기본값을 조회하며, topic get은 구성원이 S-12와 같은 DTO를 조회한다. get에는 audience·command-id를 받지 않는다.
- 배포 기본값은 원장에 계속 남고 unset API는 범위 밖이다. Playwright는 기존 프로젝트 뒤에 의존하는 `sharing-defaults` 순서를 유지하되 CLI의 현재 적용 값·출처와 폼을 대조하므로 같은 DB에서도 재실행할 수 있다. fresh 전용 DB 권장은 테스트 격리 지침이지 필수 전제는 아니다.
- 통합 검증은 domain/wire 253개, application 주요 suite 159개와 최종 정책 suite 7개, PG 공용 conformance 1개, Turso conformance 7개·codec/legacy 16개, web(server) 76개가 모두 통과했다. 두 backend feature의 workspace all-targets check, 변경 6개 crate all-targets clippy(`-D warnings`, web/server 포함), wasm client check와 최종 `cargo fmt --all`·`cargo fmt --check`도 exit 0이다. CLI crate test는 컴파일 성공이나 실행 테스트 0개·기존 DB 의존 2개 ignored이므로 CLI 런타임 검증으로 세지 않는다. 전체 로그는 `/tmp/ideapot-sharing-315-pyzir06i/`에 있다.
- 지시된 범위에 따라 브라우저/compose·repo-wide gate·라이선스 gate는 실행하지 않았다. 새 e2e와 기존 전체 spec의 PG·Turso 브라우저 통과는 orchestrator 검증으로 남긴다. 기존 golden diff는 비어 있고 새 hex 6개만 추가했으며 front matter·동결 intent-contract는 그대로 유지했다.
- 부모 리뷰 보정: 모든 sharing CLI 인자를 backend 열기 전에 순수 parser로 검사하고 알 수 없는·중복·작업 부적합 옵션을 거부한다. 웹 topic context를 application 명령에 포함해 receipt replay/digest 충돌을 먼저 판단하고 새 쓰기만 현재 구성원 권한·topic guard를 확인한다. S-12는 topic 정책 읽기 뒤 workspace head를 재검증하며 바뀌면 최대 3회 다시 읽고 계속 경합하면 Conflict다.
- 부모 리뷰 보정 후 정책/application 테스트 10개와 memory 공용 conformance 1개, CLI 순수 parser 12개, 실제 PG 공용 conformance 1개, Turso 7개, web(server) 76개가 모두 exit 0이다. 수정 4개 crate의 all-targets clippy(양 backend·web/server, `-D warnings`), wasm check, 최종 `cargo fmt --all`·`cargo fmt --check`도 exit 0이다. 로그는 `/tmp/ideapot-sharing-315-fixes-b3h6tC/`에 있다. 수정한 브라우저 TypeScript 4개는 Bun parser로 구문을 확인했으며 실제 브라우저 반복 실행은 부모 gate로 남긴다.

## Plan Change Log

## Review Triage Log

- `[medium]` `[patch]` 성공한 자료·입장 등록이 필드를 비운 뒤 정책 로더가 유지되어 다음 초안의 기본값을 잃었다. 새 초안 generation과 독립된 keyed RSX root로 정책 로더를 다시 만들고 명시적 선택·진행 중 초안은 그대로 둔다.
- `[medium]` `[patch]` quick UI 리뷰: 충돌한 자료 초안을 명시적으로 reload할 때도 필드만 지워 Audience가 빈 값과 이전 출처 안내로 남았다. 해당 폐기 경로만 generation을 전진시키고 현재 topic 기본값·무정책 재시작 회귀 테스트를 더했다. 권한·원장 리뷰의 추가 결함은 없었다.
- `[medium]` `[patch]` 새 e2e의 공유 Choice select를 exact `getByLabel`로 찾으면 옵션 문구까지 label 이름에 들어가 실패한다. 모두 exact-name combobox role로 고쳤으며 기본 90초 테스트 제한과 15초 page 제한을 유지했다.
- `[low]` `[patch]` 통합 exhaustive 검사에서 round golden helper와 `constitution_facts`의 새 이벤트 no-op 목록 누락을 찾아 보정했다. 기존 golden 파일·바이트는 바꾸지 않는다.
- `[high]` `[patch]` 부모 리뷰: `--topics` 오타가 무시되어 topic 의도 명령이 workspace 쓰기로 바뀌었다. 모든 새 sharing 작업을 순수 typed parser로 먼저 검증하고 알 수 없는·중복·부적합 옵션 회귀 테스트를 추가했다.
- `[medium]` `[patch]` 부모 리뷰: 웹의 receipt 이전 topic 접근 확인 때문에 성공 응답 유실 후 구성원 해제 시 replay/digest Conflict가 막혔다. context를 receipt-aware 명령으로 이동하고 workspace/topic 양쪽의 해제 후 replay·변경 digest·새 쓰기 거부를 고정했다.
- `[medium]` `[patch]` 부모 리뷰: workspace와 topic을 별도로 읽으면 존재한 적 없는 조합을 반환할 수 있었다. workspace version 재검증·최대 3회 재시도 및 중간 두 정책 쓰기/지속 경합 테스트로 수정했다.
- `[medium]` `[patch]` 부모 리뷰: 영속 기본값 때문에 새 spec·기존 무정책 전제 spec이 재실행에 실패했다. 실제 CLI 적용 값·출처를 먼저 확인하고 unset일 때만 빈 선택을 기대하며, 설정 변경은 현재 값과 다르게 수행한다. 기존 required-field 검증은 명시적으로 빈 선택을 고른다.

## Design Notes

- **미리 선택이지 권한이 아닌 이유:** 기본값은 폼의 초기 선택이고 요청은 구체 값을 담으며 서버가 다시 검증한다. 기본값이 곧 공개 동의가 아니고, 폼 로드 뒤 정책이 바뀌어도 사용자가 제출한 값이 이긴다.
- **정책이 없으면 "Choose explicitly" 유지:** 기존 UX 규칙(제출 전 공개 범위를 스스로 정한다)과 e2e를 보존하고, 관리자가 명시적으로 기본값을 정했을 때만 미리 선택한다.
- **별도 stream과 명시 guard:** 정책은 topic 맥락이 아니고 workspace 범위 사실이 topic stream에 귀속되면 AD-3 소유와 어긋난다. 읽은 정책 stream(없는 상태 포함)의 expected version으로 관리자 해제·정책 변경 경합을 원자적으로 막는다.
- **ceiling을 만들지 않는 이유:** CAP-15 문서에 관리자 설정 최대 공개 범위가 없다. 허용되지 않은 대상은 기존 S-04 수신자·입력 접근 검사와 서버의 값 검증이 공개 전에 막는다.
- **남는 위험:** workspace는 배포 전체 단일 범위다. 관리자 지정은 CLI뿐이며 지정·해제 이력 화면은 없다. 다중 workspace·ceiling은 후속 결정이다.

## Verification

**Commands:** (`set -o pipefail`, run-owned 로그, `RUST_LOG` 해제, 컨테이너에서 물려받은 `CARGO_TARGET_DIR`)
- `cargo fmt --check`; `cargo clippy --workspace --all-targets --features ideapot-adapters/pg -- -D warnings` -- expected: exit 0
- `cargo test --workspace` -- expected: exit 0(기존 golden 파일 무변경 포함)
- `DATABASE_URL=… cargo xtask conformance`; PG ignored suite -- expected: exit 0
- RustFS가 있는 PG·Turso compose e2e -- expected: 전체 spec 통과
- 라이선스 deny와 NOTICE diff -- expected: exit 0
- `git diff --stat <baseline> -- crates/domain/tests/golden/` -- expected: 새 파일만, 수정 없음

## Auto Run Result

- status: built (2026-10-31)
- gate(리뷰 patch 뒤 `/tmp/ideapot-315-gates-run1`, e2e 재실행 `run2`): fmt·workspace clippy(pg)·clippy(s3)·clippy(extract) 0, `cargo test --workspace` 872 passed / 0 failed, extraction 0, local blob·RustFS s3 blob 0, PG 18.6 ignored suite 0, `cargo xtask conformance`(세 backend) 0, `cargo xtask verify` 0, wasm build 0, 라이선스 deny·NOTICE diff 0, PG compose e2e 41 passed, Turso compose e2e 41 passed(새 `sharing-defaults.spec.ts` 포함). 같은 Turso DB에서 한 번 더 실행해 41 passed(정책이 남은 상태에서도 재실행 가능). 기존 golden hex 무변경, 새 golden 6개만 추가.
- 리뷰는 gpt-6.1-terra high(`reviewer`)로 수행했다. 지적 4건(high 1, medium 3)을 모두 patch로 닫았다: CLI가 알 수 없는 flag를 무시해 topic 대신 workspace 기본값을 바꾸던 문제, 웹 쓰기가 receipt 확인보다 먼저 membership을 검사하던 문제, workspace·topic 정책을 서로 다른 시점에 읽던 문제, 정책이 남는 DB에서 재실행되지 않던 e2e.
- gate 중 고친 것: PG 첫 e2e에서 기존 `withdrawal.spec.ts`가 합의 진술 단계에서 `Your statement` 폼을 찾지 못했다(3.10 Turso 실행에서도 한 번 있었던 것과 같은 단계). 제안된 결정 문구는 각 페이지가 다시 읽어야 보이므로 단계 전에 모든 페이지를 새로 불러오도록 spec을 고쳤다. 게이트 스크립트의 PG e2e도 `down -v`로 볼륨을 지운다.
- 실패로 남은 것: wasm32 clippy(`crates/web/src/live_updates.rs:160` `clone_on_copy`)는 3.2 이전부터 있는 실패로 deferred-work에 있다.
- 남은 위험: workspace는 배포 전체 단일 범위이고 관리자 지정은 CLI뿐이며 지정 이력 화면과 관리자 설정 최대 공개 범위는 없다(후속 결정).
