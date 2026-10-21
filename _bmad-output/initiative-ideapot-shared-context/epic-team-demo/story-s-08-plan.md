---
title: 'S-08 결정 표명과 합의 상태: 버전 있는 결정 문구, 관련 구성원 표명, 합의 판정과 공식화 차단'
type: 'feature'
ticket: '10'
created: '2026-10-21'
status: 'built'
baseline_revision: 'c2456df552e05d0a52a0b2b203baaa3988e367fd'
route: 'full'
route_source: 'auto'
risk: 'high'
review: 'quick'
review_source: 'pinned'
lenses_ran: [quick]
review_loop_iteration: 0
followup_review_recommended: false
context:
  - '{project-root}/CONVENTIONS.md'
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/architecture-ideapot-shared-context/architecture-ideapot-shared-context.md'
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/ux-ideapot-shared-context/EXPERIENCE.md'
warnings: [oversized]
deferred:
  - summary: >-
      S-08 form validation errors are not linked to the offending input's accessible description.
    evidence: |-
      Missing wording, revision reason, position, visibility and statement reason produce one message after the fieldset. Only the form's aria-describedby references it, and it is announced via role="status". The shared TextField and Choice components (crates/web/src/workbench.rs:432-460) have no per-input error or invalid state, so S-02 and S-07 forms share the same limitation. EXPERIENCE input-control asks for errors connected to the input's accessible name or description.
    location: >-
      crates/web/src/agreement.rs (AgreementForm); crates/web/src/workbench.rs:432-460
    severity: low
---

<intent-contract>

## Intent

**Problem:** `/topic/:id`에는 S-02, S-07(핵심 질문·이해 정렬·입장), S-03, S-04가 있다. 하지만 관련 구성원이 특정 결정 문구 버전에 동의·이견·보류를 표명하고 합의 여부를 확인할 곳이 없다. 그래서 KF-2 7단계(S-08)와 entry 11(최신 아님)이 기댈 결정·표명 기록이 없다. 침묵이나 한 사람의 선언과 구별되는 합의 판정과 공식화 차단도 없다.

**Approach:** 아키텍처상 FR-21–23을 소유하는 새 `agreement` 도메인 모듈을 만든다. 이 모듈은 사안마다 하나인 결정 stream(문구 버전)과 표명마다 새 stream을 갖는다. 합의는 domain 순수 함수가 현재 관련 구성원과 현재 문구 버전의 최신 표명으로 판정한다. `AccessService`를 거친 `TopicAgreementService`와 server function으로 `/topic/:id`의 S-07 바로 뒤에 S-08 구역을 붙이고, `e2e/consensus.spec.ts`로 검증한다.

## Boundaries & Constraints

**Always:**
- 쓰기는 명령 → application handler → domain `decide` → `CommitPort::commit` 한 batch다. 순서는 1.9 `handle_understanding`과 같다: digest → idempotency key → 현재 접근 확인 → receipt 복구 → snapshot → decide → content → batch. 주체는 서버 세션에서만 얻고 command ID idempotency를 지킨다. 본문(문구·조건·불확실성·개정 이유·표명 이유)은 `ContentStorePort`에 두고, 이벤트에는 `ContentRef`만 담는다.
- 결정은 사안당 하나다. stream ID는 domain의 `agreement::decision_stream_id(topic_id)`(UUID v5, 고정 namespace 바이트)로 정한다. 그래서 동시 첫 제안 가운데 expected version 0인 하나만 commit된다. 문구 버전은 결정 stream version이다(제안이 v1, 개정마다 +1). 표명은 표명마다 새 UUID stream(expected 0)에 쓴다.
- 모든 쓰기 명령은 사용자가 본 `topic_version`을 보내고, batch는 사안 stream expected version을 담는다. 개정과 표명은 사용자가 본 `wording_version`도 보내며, batch는 이를 결정 stream expected version으로 담는다. 값이 다르면 아무것도 쓰지 않고 `Conflict`를 내며 입력은 남긴다(AD-6).
- 제안·개정·표명은 현재 관련 구성원(`TopicAccessFacts.related`, 기존 `TopicMemberRelated`)만 할 수 있다. 문구는 필수이고, 조건과 알려진 불확실성은 선택이다. 개정 이유는 필수다. 표명을 제출하려면 사용자가 position(`Agree`·`Dissent`·`Hold`), 이유(필수), 이유 공개 범위(`Only me`·`Related members of this decision`)를 모두 명시적으로 골라야 한다. 미리 선택된 값은 없다.
- 표명자 자신의 이 사안 최신 이해 정렬이 `Aligned`이고, 그 `topic_version`이 현재 사안 version일 때만 `Agree`를 받는다(spec "상태 독립"·EXPERIENCE consensus-panel: 충분한 이해 확인을 합의 전제에서 빼지 않는다). `Dissent`와 `Hold`에는 이 조건이 없다. 정렬로 동의를 추론하지 않으며, 표명은 정렬도 입장도 바꾸지 않는다.
- 합의 판정은 domain이 한다. 현재 관련 구성원이 2명 이상이고, 그 모두가 현재 문구 버전에 남긴 최신 표명이 `Agree`일 때만 `Consensus`다. 그 밖에는 `NotConsensus`이고, 이유는 `NoDecision`·`TooFewRelatedMembers`·`AgreementMissing` 중 하나다. 다음은 합의에 들어가지 않는다: 이전 문구 버전의 표명, 관련 구성원이 아닌 사람의 표명, 침묵, 사안 소유자인지 여부. 클라이언트는 합의를 계산하지 않는다.
- 공개 범위는 이렇다.
  - 현재 사안 구성원에게 보이는 것: 결정 문구·조건·불확실성·개정 이력, 관련 구성원과 참여 이유, 표명의 handle·position·문구 버전·Topic version·시각, 합의 집계. 관련성은 접근 권한이 아니다(EXPERIENCE:72).
  - 표명 이유: 새 `AccessTarget::StatementReason { topic, owner, related_can_read }` 판정을 통과할 때만 읽는다. 통과 조건은 현재 구성원이면서 본인이거나, `related_can_read`이고 현재 관련 구성원인 것이다. 통과하지 못하면 본문을 읽지 않고 "Reason not shared."만 보인다.
  - 다른 사람의 이해 정렬: "Cannot be confirmed with your access"로만 보인다(1.9의 정렬 비공개를 유지한다).
  - 판정은 `domain::access::decide_access`와 `AccessService`에서만 한다. 본문은 판정 뒤에만 읽고, 반환 직전에 사안 판정을 다시 한다. 비구성원이나 없는 사안에 대한 읽기·쓰기 응답은 같다.
- AD-15: 결정·표명 이벤트는 현재 사안 구성원에게 새 종류 `Agreement`로 알린다. S-08은 `Topic`·`Understanding`·`Agreement`를 구독하고, 기존 reflected-read 경로와 최소 반영 위치를 쓴다.
- UI 문구는 영어다(S-02–S-07 관례이며, 시안의 한국어 문구를 번역한다). 상태는 텍스트로 구별하고, 로딩·"None yet"·오류·접근 불가를 서로 구별한다. 실패한 쓰기는 완료로 보이지 않고 입력이 남는다. "Outcome unknown"이면 같은 요청을 다시 쓴다(S-07 폼 의미와 helper를 재사용한다). 공식화 차단은 `aria-disabled` 버튼과, `aria-describedby`로 그 버튼에 연결한 인접 이유 문구로 보인다.

**Never:** 다음은 하지 않는다: 실제 공식화 명령·공식 내용 이벤트(CAP-22, epic 5); 사안 version·근거 변경에 따른 표명·합의·미리보기의 stale 표시와 무효화(entry 11); 조건부 합의; 이의·재논의(S-09); 사안당 여러 결정; 관련 구성원 지정이나 참여 이유 편집 UI; 정렬 공유; S-07 입장과 표명의 연결; 표명 이유 공개 범위의 사후 변경; AI의 문구 작성·표명 대행; CLI·seed schema 변경; `ContextAssembler` 변경; 간단보기; 새 마이그레이션. 다음은 바꾸지 않는다: 마이그레이션 `0001`–`0012`, 기존 이벤트 바이트와 golden, 기존 `NotificationDecision`·`ChangeKind`·`AccessTarget` 값의 의미, S-02·S-03·S-04·S-07 동작, 레거시 `constitution` 승인 정책·`kernel::epistemic`·`web/src/components/consensus_rail.rs`. 클라이언트가 보낸 사용자 ID, 합의·판정 결과, 정렬 상태는 믿지 않는다.

## I/O & Edge-Case Matrix

| Scenario | Input / State | Expected Output / Behavior | Error Handling |
|----------|--------------|---------------------------|----------------|
| 첫 제안 | 관련 구성원이 문구·조건 제출 | 모든 구성원에게 "Decision wording v1", 문구, 조건, 불확실성 "None stated"가 보인다 | — |
| 개정 | v1에서 문구·이유 제출 | v2가 현재 버전이고 v1은 접힌 이전 버전이 된다. v1 표명은 이력에 남고, 집계는 v2 기준(모두 not stated)이다 | — |
| 시안 집계 | 관련 3명: Agree 1, Hold 1, 미표명 1 | "Not consensus — of 3 related members: 1 agree, 1 hold, 1 not stated"와 차단 이유 "Explicit agreement from all related members has not been collected. Silence or a product owner's sole declaration is not consensus." | — |
| 합의 | 관련 2명 이상이 모두 현재 버전에 Agree | "Consensus — all N related members agree to wording vK."가 보이고, "Preview official content"가 미리보기를 연다 | — |
| 관련 1명 | 유일한 관련 구성원이 Agree | NotConsensus와 "Consensus needs at least two related members; one person's declaration is not consensus." | — |
| 정렬 없는 동의 | 최신 정렬이 없거나 Held이거나 이전 Topic version임 | commit 없음, 입력 유지, "Agreeing requires your aligned understanding check at Topic vN." | domain 오류 |
| 비관련 구성원 | 구성원이지만 관련 구성원은 아님 | 폼 대신 "Only related members can propose wording or state on this decision."가 보인다. 직접 호출해도 commit되지 않는다 | domain 오류 |
| 입력 누락·순서 오류 | 문구·개정 이유·표명 이유가 비어 있음, position이나 공개 범위를 고르지 않음, 결정 없이 표명·개정, 결정이 있는데 다시 제안 | commit 없음, 입력 유지, 원인 문구가 입력 옆에 보인다 | 검증·domain 오류 |
| 낡은 화면 | 사용자가 본 topic version이나 wording version이 현재와 다름 | commit 없음, 입력 유지, Conflict 문구 | `Conflict` |
| Only me 이유 | 민서가 Hold를 Only me로 기록 | 다른 사람에게는 position과 버전이 보이고, 이유 칸은 "Reason not shared."다. 이유 본문은 그들의 HTML·접근성 트리·title·DTO에 없고, 본문 읽기도 일어나지 않는다 | — |
| 관련 구성원 공개 | 지민이 Agree를 Related members로 기록 | 현재 관련 구성원에게는 이유가 보이고, 관련 구성원이 아닌 구성원에게는 "Reason not shared."가 보인다 | — |
| 재표명 | 같은 버전에 다시 표명 | 최신 표명이 집계에 쓰이고, 이전 표명은 "Statement history"에 남는다 | — |
| 비구성원·없는 사안 | 읽기·쓰기 | 화면과 server function 응답이 같다 | 같은 `not found` |
| 재시도·동시 제안 | 같은 command ID / 두 사람의 동시 첫 제안 | 원래 결과를 돌려주고 이벤트는 1개 / 하나만 commit되고 다른 쪽은 `Conflict` | — / `Conflict` |

</intent-contract>

## Code Map

- `crates/domain/src/lib.rs:13-29,143-170,211-243` -- 모듈 선언, `DomainEvent` 26개 변형, canonical 바깥 이름(= 변형 이름). 새 모듈 `agreement`와 변형 `DecisionProposed`·`DecisionRevised`·`DecisionStatementRecorded`를 더한다. `domain`은 `kernel`에만 의존하고 unwrap·expect·panic·`serde_json`·f32/f64를 쓰지 않는다.
- `crates/domain/src/stance.rs:9-58,95-121`, `alignment.rs:10-61,109-174` -- 기록별 stream 모듈의 템플릿(명령, `schema_version: 1` 이벤트, `CanonicalEncode`, 오류 enum, 순수 `decide`). 선택 본문은 `claim.rs:83-85`처럼 `Option<ContentRef>`로 둔다. `AlignmentRecorded{member, topic_version, outcome}`가 Agree 조건의 입력이다.
- 와일드카드 없는 `DomainEvent` match 18곳(새 arm 필수): `domain/src/{lib.rs:214, artifact/mod.rs:489, comment.rs:147, constitution/mod.rs:226, substrate/mod.rs:115, access.rs:196,239}`, `application/src/projections/{artifact.rs:52, comment.rs:95, comment_thread.rs:47}`, `application/src/services/{anchoring.rs:34, round_opening.rs:161,244}`, `adapters/src/event_wire.rs:33,64`, `adapters/src/pg/topic_store.rs:323,1159`, `domain/tests/round_opened_golden.rs:80`. 문자열 dispatch인 `adapters/src/pg/ledger.rs:979`도 바꾼다(재구성 바이트가 저장 바이트와 같은지 `1099-1113`이 검증한다).
- `crates/domain/src/access.rs:8-40,55-89,181-260,370-414` -- `TopicAccessFacts{members, related, version}`, `AccessTarget`과 `decide_access`(새 `StatementReason`), `NotificationDecision`(새 `Agreement`), `notification_topic`·`notification_decision`, `evolve_topic_access`(결정·표명 stream은 사안 version을 올리지 않는다).
- `Cargo.toml:66` -- workspace `uuid` features에 `v5`를 더한다(`crates/web/Cargo.toml:15`가 이미 쓰는 기능). `decision_stream_id`가 쓴다.
- `crates/domain/tests/understanding_golden.rs`, `tests/golden/` -- golden 템플릿.
- `crates/application/src/services/understanding.rs:17-174,176-396` -- 읽기(판정 → 가시성 필터 → 본문 → 재판정)와 handler의 템플릿. `services/workbench.rs:21-46,223,732,758,824`는 `WorkbenchError`, `handle`, `required`, `content`, `domain_error`이며 이미 `pub(crate)`다. `146-150,437-441`은 관련 구성원 참여 이유 fold로, 복사하지 않고 재사용한다. `services/access.rs:15-89,143-157`은 알림 판정과 `personal_record_visible`이다. 그 옆에 `statement_reason_visible`을 둔다. 등록과 재export는 `services/mod.rs:17`, `lib.rs:13-52,137-145`에서 한다(adapter는 domain에 직접 의존하지 않는다).
- `crates/application/src/ports/workbench.rs:8-21`, `testkit/commit_memory.rs:520-555` -- snapshot과 메모리 구현. 메모리 `workbench_snapshot`은 하위 stream 이벤트를 `topic_id`로 명시 라우팅하므로, 새 이벤트 세 개를 더하지 않으면 조용히 빠진다.
- `crates/application/tests/understanding.rs` -- `ContentSpy` 무누설, 거부·없음 동일, `hold_next_commit_at` 동시성, 재시도 테스트 패턴.
- `crates/adapters/src/pg/topic_store.rs` -- commit의 이벤트별 dispatch `323`(하위 stream 이벤트는 no-op), 사안 version whitelist `445-467`(새 이벤트를 넣지 않는다), catch-up SQL whitelist `811-819`와 문자열 dispatch `831-948`, catch-up version whitelist `950-975`, snapshot `1093-1148`, stream 색인 `1151-1203`(결정·표명 stream → 사안). `crates/adapters/tests/pg_understanding.rs`와 `Cargo.toml:110-113`이 rebuild 회귀와 `required-features = ["pg"]` 등록의 템플릿이다.
- `crates/wire/src/understanding.rs:7-79`, `lib.rs:29-30,434-445` -- DTO 관례, `ChangeKind`(snake_case, `#[serde(other)] Unknown`).
- `crates/server/src/sse/mod.rs:217-227` -- `NotificationDecision` → `ChangeKind` 매핑. `crates/server/tests/topic_understanding_access.rs:37-82,135-825` -- 경계 테스트 템플릿(직렬화 무누설, pending, 거부, receipt 복구, 권한 제거 경합).
- `crates/web/src/understanding.rs:33-87,195,217-299` -- server function 3개, 알림 구독, 폼(첫 입력 때 version 고정, conflict 래치, 같은 요청 재사용). `web/src/workbench.rs:432,450,464`는 `TextField`, `Choice`("Choose explicitly"), `submission_failure`다. `routes.rs:1484`가 S-07 mount 자리다. S-08은 그 바로 뒤, S-03 앞에 둔다. 모듈 export는 `lib.rs:7`. `live_updates.rs:15-71,114-130,206-215`는 알림 종류 목록과 그 테스트다.
- `e2e/playwright.config.ts:5`, `e2e/alignment-stance.spec.ts:19-27,239-296`(seed와 `signIn`·`ready`·`form`·`reloadUnderstanding`·`commit` helper), `e2e/sharing.spec.ts:37-39`(세 번째 계정 `tracer_consultant`과 `TRACER_CONSULTANT_PASSWORD`). seed fixture의 `related: [{handle, reason}]`에는 소유자도 넣을 수 있다(`crates/cli/src/main.rs:479-527`).
- `README.md:415-459,446,548-550,603` -- S-07 설명과 spec 개수 문구("eighth configured", "one of eight").

## Tasks & Acceptance

**Execution:**
- [x] `crates/domain/src/{agreement,access,lib}.rs`, `Cargo.toml`, Code Map의 exhaustive match 전부 -- 명령·이벤트·`decide`, 결정 fold, `decision_stream_id`, `consensus`(집계와 이유), `StatementReason`, `NotificationDecision::Agreement`와 알림 arm을 만든다. 단위 테스트는 합의 규칙 전부, Agree 조건, 관련성, 버전을 다룬다 -- AD-3·AD-6·AD-8
- [x] `crates/domain/tests/agreement_golden.rs`, `crates/domain/tests/golden/agreement_*.canonical.hex` -- 새 이벤트 세 개의 canonical 바이트를 고정한다
- [x] `crates/wire/src/{agreement.rs,lib.rs}` -- 명령·결과·읽기 DTO와 `ChangeKind::Agreement` -- application·web이 쓰는 경계 타입
- [x] `crates/application/src/{services/agreement.rs,services/access.rs,services/mod.rs,testkit/commit_memory.rs,lib.rs}` -- `handle_agreement`, `TopicAgreementService`(read, read_reflected), 판정 helper, 메모리 라우팅, 재export
- [x] `crates/application/tests/agreement.rs` -- I/O 매트릭스 전체. `ContentSpy`로 볼 수 없는 표명 이유를 읽지 않는 것을 확인하고, 수신자별 알림을 확인한다 -- 회귀
- [x] `crates/adapters/src/{event_wire.rs,pg/ledger.rs,pg/topic_store.rs}`, `crates/adapters/tests/pg_agreement.rs`, `crates/adapters/Cargo.toml` -- wire·재구성·색인·catch-up. commit 뒤 읽기가 되고, projection을 비운 뒤 rebuild해도 같은 view인지 확인한다 -- PG
- [x] `crates/server/src/sse/mod.rs`, `crates/server/tests/topic_agreement_access.rs` -- `Agreement` 매핑. 직렬화 DTO 무누설, 거부와 없음의 동일 응답, 재시도, pending을 테스트한다 -- 경계
- [x] `crates/web/src/{agreement.rs,live_updates.rs,routes.rs,lib.rs}` -- server function, S-08 component, 알림 구독, mount -- UI
- [x] `e2e/consensus.spec.ts`, `e2e/playwright.config.ts` -- verify 흐름, 무누설, 합의 미리보기, `testMatch` 등록 -- verify
- [x] `README.md` -- S-08 기능, spec 목록과 개수 -- 문서

**Acceptance Criteria:**
- Given seed 사안(소유자 `tracer_owner`=준호, 구성원 `tracer_observer`=지민과 `tracer_consultant`=민서, 세 명 모두 참여 이유가 있는 관련 구성원)에서, when `e2e/consensus.spec.ts`가 다음 순서로 진행하면: 준호가 S-07에 핵심 질문을 더한다. 준호가 S-08에 결정 문구를 제안한다. 준호가 정렬 없이 Agree를 시도한다. 지민이 정렬(Aligned) 뒤 "Related members of this decision"으로 Agree를 기록한다. 민서가 "Only me"로 Hold를 기록한다. then 준호의 Agree 시도는 commit되지 않고 원인 문구가 보인다. 준호의 S-08에는 새로고침 없이 다음이 보인다: 세 사람의 참여 이유, 지민의 "Agree (v1)"과 이유, 민서의 "Hold (v1)"과 "Reason not shared.", 본인의 "Not stated", "Not consensus — of 3 related members: 1 agree, 1 hold, 1 not stated". "Preview official content" 버튼은 `aria-disabled="true"`이고, 접근 가능한 설명은 차단 이유 문구다.
- Given 같은 흐름에서, when 민서의 Hold 이유와 지민의 정렬 답·이유를 찾으면, then 민서의 이유는 준호와 지민의 `page.content()`, 접근성 트리, 페이지 제목 어디에도 없다. 지민의 정렬 내용은 준호 쪽 어디에도 없다.
- Given 같은 흐름에서, when 민서와 준호도 정렬 뒤 Agree하면, then "Consensus — all 3 related members agree to wording v1."이 보이고, "Preview official content"를 누르면 문구·조건·동의한 구성원이 담긴 미리보기가 열린다. 이어서 when 준호가 문구를 개정하면, then "Decision wording v2"와 "Not consensus — of 3 related members: 3 not stated"가 보이고, v1 표명은 "Statement history"에 남는다.
- Given 기존 spec 8개와 `seed_rerun`이 있을 때, when 실행하면, then 모두 그대로 통과한다.

## Implementation Notes

- 구현 형태: `domain::agreement`에 명령·이벤트·`decide_propose_decision`·`decide_revise_decision`·`decide_record_decision_statement`·`evolve`·`consensus`와 `decision_stream_id`(UUID v5, 고정 namespace)를 두었다. Agree 조건은 handler가 snapshot에서 찾은 본인 최신 `AlignmentRecorded`(ledger 순서)를 domain에 넘겨 판정한다. 읽기와 쓰기는 `application/src/services/agreement.rs` 하나에 있다. 참여 이유는 workbench `Fold.related`를 `pub(crate)`로 열어 재사용한다. 표명 이유는 `AccessService::statement_reason_visible`(→ `AccessTarget::StatementReason`)를 통과할 때만 읽는다. 알림은 결정·표명 이벤트 모두 현재 구성원에게 `Agreement`다. S-08은 `crates/web/src/agreement.rs`의 `TopicAgreement`이며, `routes.rs`에서 S-07 바로 뒤에 붙는다. 새 마이그레이션은 없다. workspace `uuid`에 `v5` 기능을 더했다.
- 구현 subagent는 검증 없이 끝났다. 통합 검증에서 고친 것: (a) `domain/src/access.rs` 기존 relatedness 테스트의 exhaustive match에 `StatementReason` arm 추가. (b) `web/src/agreement.rs`의 rsx에서 component prop과 attribute 값으로 쓴 `if … else`가 `&str`/`String` 불일치로 컴파일되지 않아, `wording_mode` helper와 `"aria-disabled": "{bool}"` 형식(S-04 관례)으로 바꿨다. (c) 관련 구성원이 0명일 때 집계 문구가 "of 0 related members: "로 끝나지 않게 "Not consensus — this topic has no related members."로, 1명이면 단수로 쓰게 했다. (d) server 테스트가 핵심 질문 없이 정렬을 기록하려 해서(정렬은 질문 1개 이상 필요) 질문을 먼저 더하게 고쳤다. (e) e2e는 seed fixture에 `tracer_consultant` 계정을 넣지 않았고(`sharing.spec.ts` 방식으로 추가), select의 접근 가능한 이름에 맞춰 `getByRole("combobox", …)`로 찾게 고쳤다. 그 밖에 `cargo fmt`를 적용했다.
- 검증(`. "$HOME/.cargo/env"`, `CARGO_TARGET_DIR=/mnt/build/cargo`; PG는 k3d `k3d-dev-server-0:31433`, 테스트 role): `cargo test --workspace --no-fail-fast` 509 passed, 0 failed, 26 ignored. `cargo fmt --check`, `cargo clippy --workspace -- -D warnings`, `license-header-check: PASS`, `ALL GUARDS PASSED`. `pg_agreement`·`pg_understanding`·`pg_workbench`·`pg_tracer`·`pg_ai_session`는 `PGDATABASE=postgres`에서 각 1 passed. `pg_access_upgrade`는 1.9와 같은 schema 권한 문제(SQLSTATE 42501)로 처음 실패했고, 테스트 role이 소유한 임시 DB `ideapot_scratch_110`에서 1 passed 뒤 그 DB를 지웠다. `seed_rerun` 1 passed. `cargo xtask conformance`: `both backends passed; normalized transcripts identical`. Native e2e: `dx bundle`(`/tmp/ideapot-dist-1.10`), test-kit 서버, CLI로 0001–0012를 마이그레이션한 새 DB `ideapot_e2e_110`, 합성 `CURSOR_KEY`와 TRACER 비밀번호 세 개. 전체 suite 13 passed(spec 9개), `consensus --repeat-each=3` 3 passed.
- 행렬 감사(모두 위 실행에서 통과): 첫 제안·개정 `wording_is_shared_versioned_and_does_not_advance_the_topic_head`·e2e. 시안 집계·합의·재표명 `consensus_requires_every_related_members_latest_explicit_agreement`·`domain consensus_*`·e2e. 관련 1명 `a_single_related_members_agreement_is_not_consensus`. 정렬 없는 동의 `agreeing_requires_current_aligned_understanding_but_dissent_and_hold_do_not`·`agree_requires_own_current_aligned_understanding`·e2e. 비관련 구성원·입력 누락·순서 오류 `missing_inputs_illegal_order_and_unrelated_writers_never_commit`·`every_command_requires_current_related_membership`. 낡은 화면 `stale_topic_and_wording_versions_conflict_without_writing`. Only me·관련 구성원 공개 `unauthorized_reasons_and_other_members_alignment_are_never_read_or_serialized`·`statement_reasons_require_current_membership_and_explicit_related_audience`·server `agreement_delivery_preserves_serialized_privacy_pending_retry_and_revocation`·e2e. 비구성원·없는 사안 `missing_denied_and_removed_topics_are_indistinguishable_and_do_not_read_content`·server test. 재시도·동시 제안 `retries_preserve_receipts_after_context_changes_and_reject_changed_payloads`·`concurrent_first_proposals_have_exactly_one_winner`·`concurrent_identical_commands_share_one_receipt_and_event`.

## Plan Change Log

## Review Triage Log

### 2026-10-21 — Review pass
- verdicts: 4 findings — high 0, medium 2, low 2, false 0, maybe-false 0
- findings:
  - `[low]` `[reject]` `crates/application/src/services/agreement.rs` Agree가 snapshot에서 고른 본인 최신 정렬로 판정되므로, 같은 구성원이 다른 탭에서 Held 정렬을 동시에 기록하면 그 뒤에도 Agree가 commit될 수 있다 — 실제로 가능하다. 정렬은 기록마다 새 stream이라 어떤 expected version도 이를 막지 않는다. 다만 같은 사람이 자기 두 쓰기를 경합시킬 때만 생기므로 일상 사용에서 만나기 어렵다. 고치려면 새 guard 장치가 필요하다(직접 수정이나 삭제로 안 된다). 그래서 거절했다.
  - `[medium]` `[patch]` `crates/application/src/services/agreement.rs`, `crates/web/src/agreement.rs` 다른 사람의 첫 제안에 진 제안이 `DecisionAlreadyExists` → 일반 `Invalid`로 끝났다. 그래서 폼이 conflict를 래치하지 않고, "Reload decision"을 눌러도 남은 초안이 "Propose decision wording" 모드에 갇혔으며, 계획의 `Conflict`도 아니었다 — 적용: `agreement_error`가 `DecisionAlreadyExists`를 `WorkbenchError::Conflict`로 바꾼다. application 회귀(`missing_inputs_illegal_order_and_unrelated_writers_never_commit`)는 commit 없는 `Conflict`를 단언한다. 일회성 브라우저 smoke에서 확인했다: 진 초안에 Conflict 문구 → Reload → 같은 문구가 남은 "Revise wording" 폼 → v2 commit.
  - `[low]` `[defer]` `crates/web/src/agreement.rs` 검증 오류 문구가 해당 입력의 접근 가능한 설명에 연결되지 않고, 폼 끝의 한 문구(폼 `aria-describedby`, `role="status"`)로만 나온다 — 실제이다. 다만 원인은 공유 `TextField`·`Choice`(`crates/web/src/workbench.rs:432-460`)에 입력별 오류 연결이 없다는 기존 한계이고, S-02(`workbench.rs:563`)·S-07(`understanding.rs:246`) 폼도 같다. 그래서 `deferred`에 기록했다.
  - `[medium]` `[patch]` `crates/web/src/agreement.rs` 비모달 "Official content preview"가 열릴 때 초점을 받지 않았고, 닫을 때 초점이 열기 버튼으로 돌아가지 않았다(EXPERIENCE 상호작용 규칙) — 적용: 여는 버튼에 `id`를 주고, 미리보기 `section`은 `tabindex="-1"`과 `onmounted` 초점, Escape로 닫기, "Close preview" 뒤 열기 버튼으로 초점 복귀를 갖게 했다. S-04의 초점 복귀 코드는 `workbench::restore_focus`로 옮겨 두 곳이 같이 쓴다. `e2e/consensus.spec.ts`가 열기 초점, Escape 닫기, 버튼 닫기, 각 닫기 뒤 초점 복귀를 단언하며 통과했다.

## Design Notes

이벤트(모두 `schema_version: 1`, 본문은 `ContentRef`):

```rust
// decision stream, id = agreement::decision_stream_id(topic_id)
DecisionProposed { decision_id, topic_id, topic_version: u64, wording: ContentRef,
    conditions: Option<ContentRef>, uncertainty: Option<ContentRef>, proposed_by }
DecisionRevised { decision_id, topic_id, topic_version: u64, wording_version: u64 /* new, >= 2 */,
    wording, conditions, uncertainty, reason: ContentRef, revised_by }
// statement stream, id = statement_id
DecisionStatementRecorded { statement_id, decision_id, topic_id, member, wording_version: u64,
    topic_version: u64, position: DecisionPosition /* Agree | Dissent | Hold */,
    reason: ContentRef, audience: StatementAudience /* Holder | RelatedMembers */ }
```

- 명령 이름은 `ProposeDecision`, `ReviseDecision`, `RecordDecisionStatement`다(금지 동사를 쓰지 않는다). 판정 함수는 `consensus(related, current_wording_version, statements_in_ledger_order) -> ConsensusTally { related, agree, dissent, hold, not_stated, outcome }`다.
- 결정을 사안 stream에 두지 않는 이유: 사안 stream의 소유자는 `topic`이고, 합의는 `agreement`가 소유한다(AD-3). 도출 stream ID를 쓰는 이유: 새 UUID stream을 쓰면 사안당 하나라는 조건을 expected version으로 지킬 수 없다.
- Wire: `AgreementCommandWire { command_id, topic_id, action }`. `action`은 다음 셋이다.
  - `ProposeDecision { topic_version, wording, conditions, uncertainty }`
  - `ReviseDecision { topic_version, wording_version, wording, conditions, uncertainty, reason }`
  - `RecordDecisionStatement { topic_version, wording_version, position, reason, audience }`

  결과는 `WorkbenchResultWire`다. 오류는 `WorkbenchError`와 그 Display 문구를 그대로 쓴다. 읽기 DTO는 다음과 같다:

  ```
  TopicAgreementWire { schema_version, topic_id, topic_version, read_at_micros, viewer_related,
    decision: Option<{ wording_version, wording, conditions, uncertainty, recorded_by, recorded_at,
                       revision_reason, earlier_versions }>,
    related_members: [{ handle, is_viewer, participation_reason,
                        understanding: Own{outcome, topic_version} | NoneYet | NotVisible,
                        statement: Option<{ position, wording_version, topic_version,
                                            reason: Option<String>, recorded_at }> }],
    consensus: { outcome, block_reason, related, agree, dissent, hold, not_stated },
    history /* 볼 수 있는 표명, newest first, ID 없음 */ }
  ```
- 화면(`data-component="consensus-panel"`, 제목 "Decision and consensus"):
  - 결정 부분. 결정이 없으면 "No decision wording yet."를 보인다. 있으면 "Decision wording vK · Topic vN", 문구, "Conditions"와 "Uncertainty"(없으면 "None stated"), 제안자·개정자, 접힌 "Earlier wording versions"를 보인다.
  - 문구 폼. "Propose decision wording"와 "Revise wording" 폼은 "Decision wording", "Conditions (optional)", "Known uncertainty (optional)"을 받고, 개정 폼은 "Reason for revision"도 받는다.
  - 표 "Related members and participation reasons". 열은 "Member", "Understanding (S-07 record)", "Statement on this decision", "Reason"이고, 본인 행에는 "(you)"를 붙인다.
    - 본인 정렬 칸: "Aligned at Topic vN", "Alignment held at Topic vN", "No understanding check yet" 중 하나다. 정렬 version이 현재와 다르면 "; the topic is now at vM"을 붙인다.
    - 표명 칸: "Agree (v3)" 또는 "Not stated". 이유 칸: "—" 또는 "Reason not shared.".
  - 집계 문구. 개수가 0인 종류는 생략하고, 순서는 agree·dissent·hold·not stated다. 그 옆에 "An understanding check records understanding; it does not mean agreement with this decision."를 둔다.
  - "Your statement" 폼. 입력은 "Statement on this decision", "Reason", "Reason visibility"다. hint는 "An understanding check is not agreement. Your statement is not shown as saved until the server confirms it."이고, 버튼은 "Submit statement"다.
  - "Officialization". "Official content can be previewed only after every related member has explicitly agreed."와 "Preview official content" 버튼, 차단 이유 문구를 둔다. 합의가 있으면 이 버튼이 비모달 "Official content preview"를 연다. 미리보기에는 문구 vK, 조건, 불확실성, Topic vN, "Agreed by"와 "This preview does not formalize the decision."가 있다.
  - 접힌 "Statement history".

## Verification

**Commands:** (모두 `. "$HOME/.cargo/env"` 뒤에 실행한다. `CARGO_TARGET_DIR=/mnt/build/cargo`이면 산출물은 그 아래에 생긴다. PG 접속은 README의 로컬 또는 k3d 방식을 쓴다: `set -a; . ./.env; . ./.env.k3d; set +a`, 테스트 role은 `IDEAPOT_TEST_PGUSER`.)
- `cargo test --workspace` -- expected: 통과(PG 테스트는 ignored)
- `cargo clippy --workspace -- -D warnings && cargo fmt --check && cargo xtask check-license-headers && cargo xtask verify` -- expected: 통과
- `cargo test -p ideapot-adapters --features pg --test pg_agreement --test pg_understanding --test pg_workbench --test pg_tracer --test pg_ai_session --test pg_access_upgrade -- --ignored`와 `cargo test -p ideapot-cli --test seed_rerun -- --ignored`(같은 PG 설정) -- expected: 통과. `pg_access_upgrade`가 schema 권한으로 실패하면 테스트 role이 소유한 임시 DB에서 다시 돌리고 그 DB는 지운다.
- `cargo xtask conformance` -- expected: 두 backend 통과, transcript 동일
- native e2e 준비와 실행:
  1. `dx bundle --platform web --package ideapot-server --features web --out-dir /tmp/ideapot-dist-1.10`
  2. Rust 검사 뒤에 `cargo build -p ideapot-server --features test-kit`와 `cargo build -p ideapot-cli`를 다시 실행한다.
  3. 새 임시 DB를 `${CARGO_TARGET_DIR:-target}/debug/ideapot-cli migrate`로 마이그레이션한다.
  4. test-kit 서버 실행 파일을 bundle의 public 자산 옆에 두고 그 디렉터리에서 실행한다. 환경은 `DATABASE_URL`·`PG*`·`CURSOR_KEY`·`IDEAPOT_QUESTION_LIMIT=10`·`IDEAPOT_CONTEXT_INPUT_BUDGET=1500`·`OPENAI_MODEL=gpt-6-luna`·`AI_TEST_SCENARIO=fixed-answer`이고, 서버와 CLI 모두 그 DB를 가리킨다.
  5. 같은 DB·`CURSOR_KEY`·`TRACER_OWNER_PASSWORD`·`TRACER_OBSERVER_PASSWORD`·`TRACER_CONSULTANT_PASSWORD`로 `PLAYWRIGHT_BASE_URL=http://127.0.0.1:8080 IDEAPOT_CLI="${CARGO_TARGET_DIR:-$PWD/target}/debug/ideapot-cli" npx --prefix e2e playwright test --config=e2e/playwright.config.ts`를 실행한다.
  6. 같은 명령에 `e2e/consensus.spec.ts --repeat-each=3`을 붙여 다시 실행한다.

  expected: spec 9개 모두 통과, 반복 3회 통과. 끝나면 서버를 멈추고 임시 DB·bundle·결과물을 지운다.

**Manual checks (if no CLI):**
- Docker가 없으면 compose e2e profile과 testcontainers 경로는 실행하지 않았다고 보고한다.

## Auto Run Result

**Summary:** `/topic/:id` now has an S-08 **Decision and consensus** section after S-07.
- **Wording.** Current related members can propose one decision per topic. It lives on a deterministic `agreement` stream (`DecisionProposed`). Revising the wording requires a reason (`DecisionRevised`), and each revision is a new wording version. Wording is required. Conditions and known uncertainty are optional.
- **Statements.** Each statement (`DecisionStatementRecorded`, in its own stream) is **Agree**, **Dissent**, or **Hold**. It requires a reason and an explicitly chosen reason visibility: **Only me** or **Related members of this decision**. Agree is accepted only when the author's latest understanding check is **Aligned** at the current topic version.
- **Consensus.** The domain decides consensus. It requires at least two current related members, all of whom state Agree on the current wording version. Otherwise the result is **Not consensus**, with counts and a reason. Silence, ownership, earlier versions, and non-related members do not count.
- **Visibility.** Every topic member sees the wording, the related members with their participation reasons, positions, and the tally. A statement reason is read only after `AccessTarget::StatementReason` allows it; otherwise the member sees "Reason not shared.". Other members' understanding checks stay private ("Cannot be confirmed with your access").
- **Officialization.** **Preview official content** is `aria-disabled` and its blocking reason is linked through `aria-describedby`. Only at consensus does it open a nonmodal, focus-managed preview, which does not formalize anything.
- **Writes and updates.** Stale topic or wording versions return `Conflict`, and inputs are retained. "Outcome unknown" retries reuse the same request. Notifications use a new `Agreement` change kind.

**Files changed:**
- `Cargo.toml`: workspace `uuid` gains `v5` for the deterministic decision stream ID.
- `crates/domain/src/{agreement,access,lib}.rs` and the exhaustive `DomainEvent` match sites (`artifact`, `comment`, `constitution`, `substrate`, application projections, `anchoring`, `round_opening`, `round_opened_golden`): agreement module, consensus function, statement-reason access policy, `Agreement` notifications.
- `crates/domain/tests/agreement_golden.rs`, `crates/domain/tests/golden/agreement_*.canonical.hex`: frozen canonical bytes and enum tags.
- `crates/wire/src/{agreement,lib}.rs`: S-08 command/read DTOs and `ChangeKind::Agreement`.
- `crates/application/src/{services/agreement.rs,services/access.rs,services/workbench.rs,services/mod.rs,testkit/commit_memory.rs,lib.rs}`: command handler, authorized read service, `statement_reason_visible`, shared participation-reason fold, memory routing, re-exports.
- `crates/application/tests/agreement.rs`: I/O matrix, privacy, notifications, retries, atomicity, concurrency.
- `crates/adapters/src/{event_wire.rs,pg/ledger.rs,pg/topic_store.rs}`, `crates/adapters/tests/pg_agreement.rs`, `crates/adapters/Cargo.toml`: PostgreSQL event names, reconstruction, stream indexing, catch-up, rebuild regression.
- `crates/server/src/sse/mod.rs`, `crates/server/tests/topic_agreement_access.rs`: notification mapping and server-boundary privacy, pending, retry, and revocation test.
- `crates/web/src/{agreement,workbench,sharing,live_updates,routes,lib}.rs`: S-08 server functions and component, shared `restore_focus` helper (now also used by S-04), notification kind, mount.
- `e2e/consensus.spec.ts`, `e2e/playwright.config.ts`, `README.md`: three-account browser verification (ninth configured spec) and documentation.

**Review findings:**
- Quick pass: 4 findings.
- Patched 2 `medium`:
  - A losing first proposal now returns `Conflict`, so the retained draft becomes a revision after "Reload decision".
  - The official-content preview now moves focus into the preview when it opens and returns focus to the opener when it closes.
- Deferred 1 `low`: validation errors are not linked to each input's accessible description. This is a shared `TextField`/`Choice` limitation that S-02 and S-07 also have.
- Rejected 1 `low`: one member's own Agree racing their own Held check from another tab. Everyday use is unlikely to hit it, and fixing it would need a new guard mechanism.

**Follow-up review recommendation:** `false`. This first pass patched 0 `high` and 2 `medium` entries, which meets the count threshold. Both patched paths were verified in a browser, though: the focus lifecycle in `consensus.spec.ts`, and the conflict → reload → revise recovery in a disposable smoke spec. No specific unverified risk remains to name.

**Verification (final tree, after `. "$HOME/.cargo/env"`; `CARGO_TARGET_DIR=/mnt/build/cargo`; k3d PostgreSQL at `k3d-dev-server-0:31433`, test role):**
- `cargo test --workspace --no-fail-fast`: 509 passed, 0 failed, 26 ignored.
- `cargo fmt --check`, `cargo clippy --workspace -- -D warnings`, `cargo xtask check-license-headers` (`PASS`), `cargo xtask verify` (`ALL GUARDS PASSED`): passed.
- `pg_agreement`, `pg_understanding`, `pg_workbench`, `pg_tracer`, `pg_ai_session`, and `seed_rerun`: 1/1 each.
- `pg_access_upgrade`: 1/1 in a role-owned scratch database, which was then dropped. The test role cannot create schemas in `postgres`; this is a harness constraint, not a code defect.
- `cargo xtask conformance`: `both backends passed; normalized transcripts identical`.
- Native e2e on the patched tree: fresh `dx bundle`, explicit test-kit server, fresh CLI-migrated database (0001–0012), and synthetic `CURSOR_KEY` and three tracer passwords. The full suite passed 13/13 (9 specs), and `consensus.spec.ts --repeat-each=3` passed 3/3. A disposable two-account smoke spec covered the competing first proposal (Conflict, reload, revision of the kept draft) and passed; it was then deleted.
- Cleanup: server stopped; the e2e and scratch databases, bundle, env file, and Playwright results were removed.

**Residual risks:**
- Statements and consensus count by wording version only. Topic or evidence changes after a statement do not yet mark the statement or the preview stale; entry 11 owns that.
- "Agree implies Aligned at the time" is a public rule. Agreeing therefore discloses that the author once had an aligned check, though never the check's answers or reason.
- The derived decision stream allows one decision per topic. A later formalization epic needs a successor-decision design.
- Docker is unavailable in this devcontainer, so the compose e2e profile and testcontainers paths were not run.

## Code Review

### 2026-10-21

**Code review complete.** 0 `decision-needed`, 3 `patch`, 0 `defer`, 1 rejected.

Four independent lenses completed: blind-hunter, edge-case-hunter, verification-gap, and intent-alignment. The bounded S-08 implementation matches the intent; actual officialization and context-driven staleness remain explicitly out of scope. Edge-case-hunter reported no actionable findings.

- [x] [Review][Patch] Preserve existing decision context in revision drafts [crates/web/src/agreement.rs:290] — **medium**, finding 2, source `blind-hunter`. The revision form starts with an empty field map and receives no current wording, conditions, or uncertainty. Editing wording and entering a revision reason without re-entering optional context submits empty strings (`323–327`); `optional_content` converts them to `None` (`crates/application/src/services/agreement.rs:17–22,433–434`). The new version therefore drops existing conditions and uncertainty. Initialize a fresh revision draft from the displayed decision, preserving dirty drafts during live updates and allowing deliberate clearing.
- [x] [Review][Patch] Cover draft version pinning and competing-proposal conflict recovery [crates/web/src/agreement.rs:299] — **medium**, finding 3, source `verification-gap`. Application stale-version and concurrent-proposal tests construct requests directly; the committed browser scenario does not exercise a draft overtaken by another proposal. Removing `draft_mode.set(None)` from conflicted reload would strand the retained draft in proposal mode without failing those tests. Add a two-context browser scenario proving original-version submission, retained inputs after Conflict, explicit reload into revision mode, and a successful v2 commit. The earlier disposable smoke is evidence of current behavior, not durable regression coverage.
- [x] [Review][Patch] Cover browser request identity after an outcome-unknown submission [crates/web/src/agreement.rs:330] — **medium**, finding 4, source `verification-gap`. Application/server retry tests supply the same request themselves and do not exercise the browser's retained command ID. The browser scenario never loses an acknowledgement. Unconditionally generating a new command ID here would leave existing coverage green while an unchanged statement retry can append another statement, or a wording retry can conflict instead of recovering its receipt. Use the existing response-fetch-then-abort pattern in `e2e/alignment-stance.spec.ts:113–177` to prove Outcome unknown, retained fields, identical retry request bodies/command IDs after a live refresh, and a single persisted effect.

### Rejected

- Finding 1 — **low**, source `blind-hunter`, `crates/application/src/services/agreement.rs:476–513`: the latest aligned check is read from a snapshot, but the commit guards only the topic, decision, and new statement streams. A concurrent Held check by the same member writes a separate stream (`crates/application/src/services/understanding.rs:284–311`), so Agree can commit after Held. Real, but restricted to the author's own cross-tab write race; fixing it requires a new atomic guard mechanism rather than a direct correction. Rejected under the low-impact/complexity rule, consistent with the earlier triage.

**Verification in this review:** after sourcing `$HOME/.cargo/env`, `CARGO_TARGET_DIR=/mnt/build/cargo cargo test -p ideapot-application --test agreement` passed all 16 tests. Findings 1–2 were verified by source/data-flow inspection; no new browser reproduction was run. Verification-gap findings use the lens's test/search evidence. No implementation changes were made.

### 2026-10-21 — Approved patches applied

- User selected **Apply every patch**. All three patch items above are complete; the rejected alignment race is unchanged. Plan status remains `built`.
- `crates/web/src/agreement.rs` reuses the workbench's `initial_fields` convention for current wording, conditions, and uncertainty. Clean forms follow current decision values; a dirty form retains its fields and pinned versions/mode across live refresh, Conflict → Reload, and uncertain retries. Successful commits reset the form to current decision values. Deliberately clearing optional context still removes it.
- `e2e/consensus.spec.ts` now has three scenarios. The existing scenario proves context prefill, preservation through a wording-only revision, and deliberate optional-field clearing. New two-context coverage proves losing first-proposal recovery into v2 and pinned v2 edits surviving a live v3 update before recovery into v4. Response-fetch-then-abort coverage proves identical proposal and statement request bodies/command IDs, original receipt targets, and no duplicate persisted effects across newer wording versions.
- `README.md` documents revision-draft initialization, retained edits, explicit clearing, competing-proposal recovery, and the added browser scenarios.

**Verification after patches:**
- Baseline reproduction: the browser expected the existing wording in the revision textarea and received `""`; after the fix the same regression passed. The initial baseline attempt exposed a test synchronization race between S-07 question reflection and S-08 topic reflection; the scenario now explicitly reloads S-08 before starting its proposal draft.
- Direct Chromium smoke: opened the existing v1 decision, observed all three populated revision fields, changed only wording plus revision reason, committed v2, and observed both optional fields retained with `Committed.`. Visual and accessibility inspection confirmed the populated controls.
- `cargo test --workspace --no-fail-fast`: **509 passed, 0 failed, 26 ignored**.
- `cargo fmt --check`, `cargo clippy --workspace -- -D warnings`, `cargo xtask check-license-headers`, and `cargo xtask verify`: passed (`license-header-check: PASS`, `ALL GUARDS PASSED`).
- Explicit PostgreSQL checks: `pg_agreement`, `pg_understanding`, `pg_workbench`, `pg_tracer`, `pg_ai_session`, `pg_access_upgrade`, and `seed_rerun`: **7 passed**. The role-owned isolated verification database avoids the previously documented schema-ownership limitation.
- `cargo xtask conformance`: **both backends passed; normalized transcripts identical**.
- Native browser run with fresh bundles, an explicit test-kit server, CLI-migrated isolated PostgreSQL database, and synthetic credentials: full configured suite **15/15 passed**; all three consensus scenarios repeated three times **9/9 passed**.
- Runtime setup corrections: PostgreSQL CLI tools require explicit host/port in addition to SQLx's `DATABASE_URL`; the server binary must sit beside its `public/` bundle; the full Playwright suite requires `IDEAPOT_CONTEXT_INPUT_BUDGET=1500` matching the server.
- `dx bundle` reports a CLI/library version mismatch (`dx` 0.7.10, Dioxus 0.7.9), but both baseline and patched bundles completed successfully. Dependency versions were not changed.
- Cleanup completed: closed the manual browser tab, stopped both verification servers, dropped `ideapot_review_110_patches`, and removed this patch run's baseline/patched bundles and Playwright result directories. No commit was made.
