---
title: 'CAP-15 기본 공유값 점검·관리(S-12)와 CLI 지정 관리자'
type: 'feature'
ticket: '15'
created: '2026-10-31'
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

## Plan Change Log

## Review Triage Log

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
