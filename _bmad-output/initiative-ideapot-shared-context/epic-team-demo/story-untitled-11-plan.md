---
title: '최신 아님과 재정렬: 자료 새 버전이 의존 주장·이해 정렬·결정 미리보기를 stale로 만들고 영향 범위만 재확인'
type: 'feature'
ticket: '11'
created: '2026-10-22'
status: 'built'
baseline_revision: '9ed9876143ad39a88c69904c740d97a11a4d99bf'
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
deferred: []
---

<intent-contract>

## Intent

**Problem:** MD 자료는 등록(v1)만 가능하고 새 버전을 받을 수 없다. 그래서 근거가 바뀌어도 그 자료를 인용한 주장, 그 사안의 이해 정렬, S-08 합의·미리보기가 계속 현재 상태로 보인다. 합의는 문구 버전만 보고 맥락(Topic) 버전을 보지 않으므로 이전 맥락의 동의가 새 맥락에서 그대로 합의로 계산된다(1.10 residual risk). KF-2의 "근거 변경 시 최신 아님"(D52 첫 마일스톤)과 CAP-13이 없다.

**Approach:** 등록자가 Topic members 자료의 새 버전을 등록하는 명령 하나가 한 batch로 세 소유 모듈의 사실을 남긴다: `source::MaterialRevised`(자료 버전 +1), `topic::TopicContextAdvanced`(사안 version = 맥락 version +1), 그 사안에서 직전 version에 기록된 정렬마다 `alignment::AlignmentInvalidated`(AD-3, AD-6). 읽기는 의존 주장의 인용을 stale로 표시하고, S-07은 변경 이유와 재확인 범위를, S-08은 "Not current"와 무효가 된 미리보기를 보인다. 합의는 현재 문구·현재 Topic version의 표명만 센다. `e2e/stale.spec.ts`로 검증한다.

## Boundaries & Constraints

**Always:**
- 쓰기 경로는 1.10과 같다: digest → idempotency key → 현재 접근 확인 → receipt 복구 → snapshot → decide → content → 한 `CommitBatch`. 주체는 서버 세션에서만 얻고 command ID idempotency를 지킨다. 본문(새 버전 MD, 새 버전 사유)은 `ContentStorePort`에 두고 이벤트에는 `ContentRef`만 담는다. 각 이벤트는 소유 모듈의 순수 `decide`만 만든다(`source`, `topic`, `alignment`).
- 자료 version = 자료 stream version이다(등록 v1, `MaterialRevised`마다 +1). `MaterialWire.version`, 주장 인용 검증, AI 세션 lineage, 미리보기 표시가 모두 이 값을 쓴다. 기존 데이터는 모두 v1이라 저장된 인용·lineage의 의미는 바뀌지 않는다. 모든 본문 읽기(S-02 자료, AI 세션 자료 입력)는 최신 버전 본문을 쓰고, 주장은 자기가 인용한 버전을 그대로 유지한다.
- 새 버전 등록은 자료 등록자 본인이면서 현재 사안 구성원이고, 자료 audience가 `TopicMembers`일 때만 된다. 입력은 `.md` 파일(비어 있지 않음)과 필수 사유("Reason for new version")이고, 사용자가 본 자료 version을 보낸다. 제목·원본 위치·source revision·작성 시각은 등록 값을 유지한다.
- batch 내용: `MaterialRevised`(자료 stream, expected = 사용자가 본 자료 version), `TopicContextAdvanced`(사안 stream, expected = snapshot의 사안 version), 그리고 이 사안에서 `topic_version`이 직전 사안 version과 같고 아직 무효화되지 않은 모든 `AlignmentRecorded`마다 `AlignmentInvalidated`(각 정렬 stream, expected 1). 다른 사안의 stream은 읽지도 쓰지도 않는다. 이전 version에 기록된 정렬과 이미 무효화된 정렬에는 새 이벤트를 쓰지 않는다. 무효화 대상은 handler가 읽은 snapshot 기준이다. snapshot을 읽은 뒤와 commit 사이에 기록된 vN 정렬은 대상에 빠질 수 있다(write skew, 정렬 기록은 사안 stream을 쓰지 않음). 그런 정렬도 아래 version 규칙으로 vN+1에서 현재가 아니고 Agree 근거가 되지 않으며, 원인 이벤트만 없다(알려진 residual risk).
- 정렬 현재성의 기준은 기존 규칙(정렬 `topic_version` == 현재 사안 version)이다. `AlignmentInvalidated`는 그 정렬에 원인(자료, 버전, 새 Topic version)을 붙인다. Agree 조건(본인 최신 정렬이 현재 Topic version의 `Aligned`)은 바꾸지 않는다.
- 합의(`domain::agreement::consensus`)는 현재 관련 구성원마다 현재 문구 version이면서 현재 Topic version인 최신 표명만 센다. 이전 Topic version의 표명은 지우거나 바꾸지 않고, 구성원 행과 "Statement history"에 그 version의 기록으로 남는다. 현재 문구에 대한 어떤 관련 구성원의 최신 표명이 이전 Topic version이면 차단 이유는 새 `StatementsNotCurrent`다(우선순위: `NoDecision` > `TooFewRelatedMembers` > `StatementsNotCurrent` > `AgreementMissing`).
- 공개 범위: 새 버전 본문·사유·버전 이력은 그 자료를 볼 수 있는 사람(`material_visible`)만, 정렬 무효화와 그 원인은 정렬 본인만 본다. 무효화 원인의 자료 제목·사유도 `material_visible` 판정 뒤에만 읽는다. 본문은 판정 뒤에만 읽고 반환 직전에 사안 판정을 다시 한다. 새 버전을 등록한 사람의 응답은 `WorkbenchResultWire{target_id: material_id, cursor}` 하나뿐이고, 무효화된 정렬의 수·대상·커서 목록을 담지 않는다.
- AD-15 알림: `MaterialRevised` → `Material`(`material_visible`인 사람), `TopicContextAdvanced` → `Topic`(현재 구성원), `AlignmentInvalidated` → `Understanding`(정렬 본인만, 현재 구성원일 때). 새 `ChangeKind`는 만들지 않는다.
- UI 문구는 영어이고 상태는 텍스트로 구별한다. 실패한 쓰기는 완료로 보이지 않고 입력이 남으며, "Outcome unknown"이면 같은 요청을 다시 쓴다(S-07/S-08 폼 helper 재사용). 열린 미리보기가 무효가 되면 `role="alert"`로 즉시 알리고, 사용자가 닫을 때까지 무효 상태로 남으며 저절로 다시 열리지 않는다. 닫으면 초점은 여는 버튼으로 돌아간다.

**Never:** Only me(Registrant) 자료의 새 버전; 새 버전에서 제목·출처 메타데이터 변경; 자료 철회·삭제·접근 상실 추적(CAP-3, epic 3); MD 외 입력; AI 출력·공유 요약·통찰의 stale 표시(AD-5/AD-10의 AI 파생물, deferred로 기록); 입장(stance) 무효화; 표명이나 정렬의 자동 재기록; 버전 간 diff 알고리즘(두 버전 본문을 각각 열어 보는 것까지만); 공식화 명령(CAP-22); S-09 영향 재검토 화면; CLI seed fixture schema 변경(자료는 `admin workbench`로 만든다); 새 마이그레이션; 사안 단위 commit guard 같은 새 `CommitPort`·`CommitBatch` 계약(deferred로 기록); 기존 이벤트 바이트·golden, 기존 이벤트가 사안 version을 올리는지 여부, 기존 `NotificationDecision`·`ChangeKind`·`AccessTarget` 의미의 변경; `ContextAssembler` 규칙; 간단보기. 클라이언트가 보낸 사용자 ID, 합의·현재성 판정, 무효화 대상 목록은 믿지 않는다.

## I/O & Edge-Case Matrix

| Scenario | Input / State | Expected Output / Behavior | Error Handling |
|----------|--------------|---------------------------|----------------|
| 새 버전 | 등록자가 Topic members 메모 v3을 보고 MD·사유 제출 | 메모 "Version 4", 사안 vN→vN+1, 이 사안에서 snapshot 시점에 vN으로 기록돼 있던 정렬마다 무효화 이벤트. 모든 구성원의 S-02·S-07·S-08이 새로고침 없이 갱신된다 | — |
| 권한 없음 | 등록자가 아님 / Only me 자료 / 비구성원 / 없는 자료 | 폼이 없다. 직접 호출해도 commit 없음. 비구성원·없는 사안은 1.10과 같은 `not found` | 검증 오류 / `NotFound` |
| 낡은 버전 | 본 version이 현재와 다름(다른 탭이 먼저 등록) | commit 없음, 입력 유지, Conflict 문구, 다시 읽은 뒤 같은 입력으로 제출 가능 | `Conflict` |
| 입력 오류 | `.md` 아님, 빈 파일, 사유 없음 | commit 없음, 입력 유지, 원인 문구 | 검증 오류 |
| 무관한 사안 | 같은 사람의 사안 B 정렬 | 이벤트 없음, 사안 B의 S-07은 "Aligned at Topic vX."를 그대로 보인다 | — |
| 이미 낡은 정렬 | 정렬이 vN 이전 version이거나 이미 무효화됨 | 새 무효화 없음, 기존 "Recorded for Topic vK; the topic is now at vM." 표시 | — |
| 의존 주장 | 주장이 메모 v3 인용 | 인용이 "… v3 (now v4)", 주장에 "Not current: cited evidence changed after this claim was recorded. Review needed."; 검증 상태는 그대로. 메모를 인용하지 않은 주장은 변화 없음. 재검토는 현재 버전을 인용하고 표시를 지운다 | — |
| 정렬 본인 | 지민의 vN 정렬이 무효화됨 | 지민의 S-07: 메모 이름, v3 → v4, 새 Topic version, 사유, "Check your understanding again at Topic vN+1; only this topic's key questions need re-checking." 다른 사람에게는 무효화 사실이 보이지 않는다 | — |
| S-08 최신 아님 | 세 명 모두 vN에서 Agree, 미리보기 열림 | "Not current — the topic context changed to Topic vN+1"와 변경 목록, 미리보기 자리에 무효 alert, "Preview official content" `aria-disabled`(이유는 `StatementsNotCurrent` 문구), 행은 "Not stated at Topic vN+1 (earlier: Agree (v1) at Topic vN)", 집계 "3 not stated", history에 세 Agree가 Topic vN으로 남음 | — |
| 재정렬·재표명 | 관련 구성원이 vN+1에서 정렬 뒤 다시 Agree | 그 표명만 현재로 센다. 모두 다시 Agree하면 합의와 미리보기가 다시 가능하고, 이전 Topic version 표명이 남은 관련 구성원이 없으면 "Not current"가 사라진다 | — |
| 경합 | vN에 고정된 정렬·표명이 새 버전 등록과 동시 | 새 버전이 먼저 commit되면 vN에 고정된 쓰기는 commit 없이 `Conflict`(사안 stream guard). 정렬이 snapshot 전에 commit되면 무효화 대상에 들어간다. 정렬이 snapshot 뒤·commit 전에 commit되면 둘 다 commit되고, 그 정렬은 원인 이벤트 없이 vN+1에서 현재가 아니며 그 정렬로 한 Agree는 거부된다. 새 버전보다 먼저 commit된 표명은 vN 기록으로 남고 vN+1 합의에 세지 않는다 | `Conflict` / Agree 거부 |
| 재시도 | 같은 command ID·같은 요청 / 다른 요청 | 원래 결과, 이벤트 중복 없음 / `Conflict` | — / `Conflict` |
| 이전 버전 열기 | 볼 수 있는 구성원이 "Open version 3" | v3 본문을 보인다. 판정은 자료와 같다 | 거부는 `not found` |

</intent-contract>

## Code Map

- `crates/domain/src/source.rs:23-127` -- `MaterialRegistered`, `RegisterMaterial`, `MaterialState`(등록만), `SourceError`, `decide`, `evolve`. `MaterialRevised`·`ReviseMaterial`·`decide_revise_material`를 더하고 `MaterialState`에 현재 version과 최신 본문을 둔다.
- `crates/domain/src/topic.rs:290-356,474-494` -- 사안 stream 이벤트 템플릿(`TopicKeyQuestionPosed`, 필드 알파벳순 `CanonicalEncode`, `decide_pose_key_question`). `TopicContextAdvanced`·`AdvanceTopicContext`·`decide_advance_context`를 더한다. 금지 동사(`CONVENTIONS.md:3-20`): Create, Delete, Update, Change, Post, Fetch, Load, Do.
- `crates/domain/src/alignment.rs:41-171` -- `AlignmentRecorded`, `AlignmentState`(지우지 말고 `invalidated`를 더한다), 오류, `evolve`. `AlignmentInvalidated`·`InvalidateAlignment`·`decide_invalidate_alignment`(없음·사안 불일치·이미 무효화 거부).
- `crates/domain/src/lib.rs:143-174,215-249` -- `DomainEvent` 변형과 canonical 이름. 새 변형 세 개가 들어갈 exhaustive match·문자열 dispatch 전체(InfraScout 목록): `domain/src/{access.rs:213-245,250-394, artifact/mod.rs:510, comment.rs:155, constitution/mod.rs:247, substrate/mod.rs:122}`, `domain/tests/round_opened_golden.rs:87`, `application/src/projections/{artifact.rs:93,comment.rs:130,comment_thread.rs:76}`, `application/src/services/{anchoring.rs:57,round_opening.rs:184,272}`, `application/src/testkit/commit_memory.rs:534-548`, `adapters/src/event_wire.rs:47,81`, `adapters/src/pg/ledger.rs:1046-1065,1081-1084`, `adapters/src/pg/topic_store.rs:428-445,449-472,813-820,935-977,1155-1215`. 컴파일러가 빠진 곳을 알려 준다.
- `crates/domain/src/access.rs:170-195` -- `derivative_inputs_visible`의 `material.body.version == *version`은 content version과 자료 version을 혼동한 것이다. 자료 가시성은 version과 무관하므로 `*version > 0`으로 바꾸고, 이 등식을 고정한 `crates/domain/tests/sharing.rs:130-138` 단언은 지운다. `:213-394` 알림(`MaterialRevised`는 `materials`에서 등록을 찾아 `material_visible`), `:399-435` `evolve_topic_access`(`TopicContextAdvanced`가 version을 올린다).
- `crates/domain/src/agreement.rs:443-504` -- `ConsensusBlockReason`, `consensus(related, current_wording_version, statements)`. 현재 Topic version 인자와 `StatementsNotCurrent`를 더한다. 테스트 호출 `:903-981`.
- `crates/domain/tests/agreement_golden.rs`, `tests/golden/` -- golden 템플릿.
- `crates/application/src/services/workbench.rs` -- `Fold:76-201`(`materials: (MaterialRegistered, i64)` → 최신 본문·version·버전 이력을 가진 구조, `versions`는 stream별 이벤트 수), `material_metadata:308-352`(`version: material.body.version` → 자료 version), `material_reflected:364-394`(본문 읽기, version 인자), `read_reflected:461-505`, `content:759-777`, `citations:781-812`(`citation.version != material.body.version` → 현재 자료 version), `handle_workbench:830-906`, 등록 분기 `984-1026`, 단일 이벤트 batch `1152-1205`(여러 이벤트로 넓힌다; 다중 stream 본보기는 `services/sharing.rs:855-901`). `WorkbenchError`, `required`, `domain_error`는 `pub(crate)`.
- `crates/application/src/services/understanding.rs:53-172` -- 본인 정렬 읽기(역순 스캔, 전부 newest-first). 무효화를 `alignment_id`로 붙이고 원인 자료의 제목·사유는 `material_visible` 뒤에 읽는다.
- `crates/application/src/services/agreement.rs:138-297` -- 문구 fold, `(member, wording_version)` 최신 표명, `consensus` 호출(`:171`), 행·history. 행 표명은 현재 문구의 최신 표명(어느 Topic version이든)이고, 집계는 domain이 한다. 맥락 변경 정보(아래 Design Notes)를 만든다.
- `crates/application/src/services/ai_session.rs:775-832` -- 선택 자료의 제목·본문 ref와 lineage version(stream 수). 새 `Fold` 구조의 최신 본문과 version을 쓴다.
- `crates/application/src/services/access.rs:15-83,343-396` -- 전달 시점 알림 판정과 lineage 판정 호출. `crates/application/src/lib.rs:25-28,137-145` -- 재export.
- `crates/application/src/testkit/commit_memory.rs:519-563` -- `workbench_snapshot`의 `topic_id` 라우팅. 새 이벤트 세 개를 넣지 않으면 조용히 빠진다.
- `crates/application/tests/{agreement.rs,understanding.rs}` -- `ContentSpy` 무누설, `hold_next_commit_at` 경합, 재시도 패턴.
- `crates/adapters/src/pg/topic_store.rs` -- commit dispatch `323-446`, 사안 version whitelist `449-472`와 catch-up `957-982`(`TopicContextAdvanced` 추가), catch-up SQL whitelist `813-820`·문자열 dispatch `935-951`, snapshot `1104-1155`, stream 색인 `1155-1215`. 마이그레이션 없음(이벤트 type은 text, `migrations/0001`–`0012` 그대로). `crates/adapters/tests/pg_agreement.rs`, `Cargo.toml`의 `required-features = ["pg"]` 등록이 템플릿이다.
- `crates/wire/src/workbench.rs:13-145`, `understanding.rs:35-68`, `agreement.rs:36-112` -- DTO. `WorkbenchResultWire`는 그대로 둔다.
- `crates/web/src/workbench.rs` -- 자료 region `282-294`, 주장 인용 링크 `310-315`, `MaterialRecord:356-392`(열린 본문 캐시는 version이 바뀌면 다시 읽는다), 리뷰 기본 인용 `500-514`, 제출 `583-590`, 등록 폼 `645-675`, 인용 picker `687-701`, `TextField`·`Choice`·`submission_failure` `432-464`. `crates/web/src/understanding.rs:89-94,142-182` -- S-07 구독과 정렬 문구. `crates/web/src/agreement.rs:118-147,156-203,243-264` -- 정렬 칸, 구독·갱신, `preview: Option<(topic_version, wording_version)>`(`:170`; 지금은 합의를 잃으면 숨기기만 하고 signal이 남아 같은 version으로 돌아오면 저절로 다시 열린다).
- `crates/cli/src/main.rs` -- `admin workbench --as <handle> --command <file>`가 `WorkbenchCommandWire`를 그대로 실행한다(새 action이 자동으로 지원됨). seed schema v3(`:279-354`)는 같은 사람으로 여러 topic을 만들 수 있다.
- `e2e/consensus.spec.ts:265-367`(`seedTopic`, `reloadAgreement`, `ready`, `signIn`, `form`, `fillStatement`, `align`, `commit`), `e2e/alignment-stance.spec.ts:53-73`(핵심 질문·정렬 라벨), `e2e/live-updates.spec.ts:159-166`(`workbench`/`register` CLI helper, window 표식), `e2e/topic-workbench.spec.ts:70-102`(자료·인용 라벨), `e2e/playwright.config.ts:4-12`(명시 목록).
- `README.md` -- S-02/S-07/S-08 설명과 spec 개수 문구. `_bmad-output/initiative-ideapot-shared-context/deferred-work.md` -- deferred 기록.

## Tasks & Acceptance

**Execution:**
- [x] `crates/domain/src/{source,topic,alignment,agreement,access,lib}.rs`와 Code Map의 exhaustive match 전부 -- 새 명령·이벤트·`decide`·`evolve`, `consensus`의 Topic version 규칙과 `StatementsNotCurrent`, 알림 arm, `evolve_topic_access`, lineage 판정 수정. 단위 테스트: 등록자·audience·version·사유 규칙, 무효화 거부 규칙, 합의의 Topic version 필터와 차단 이유 우선순위 -- AD-3·AD-6·AD-8
- [x] `crates/domain/tests/context_change_golden.rs`, `crates/domain/tests/golden/{material_revised,topic_context_advanced,alignment_invalidated}.canonical.hex`, `crates/domain/tests/sharing.rs` -- 새 이벤트 세 개의 canonical 바이트 고정, 혼동 단언 제거
- [x] `crates/wire/src/{workbench,understanding,agreement}.rs` -- Design Notes의 DTO 추가
- [x] `crates/application/src/{services/workbench.rs,services/understanding.rs,services/agreement.rs,services/ai_session.rs,services/access.rs,testkit/commit_memory.rs,lib.rs}` -- `ReviseMaterial` handler(다중 이벤트 batch), 자료 version 통일, 버전별 본문 읽기, 정렬 무효화 읽기, 맥락 변경 읽기, 메모리 라우팅
- [x] `crates/application/tests/context_change.rs` -- I/O 매트릭스 전체. `ContentSpy`로 볼 수 없는 본문을 읽지 않음, 수신자별 알림(무효화는 본인만), 응답에 무효화 수가 없음, 경합·재시도·원자성 -- 회귀
- [x] `crates/adapters/src/{event_wire.rs,pg/ledger.rs,pg/topic_store.rs}`, `crates/adapters/tests/pg_context_change.rs`, `crates/adapters/Cargo.toml` -- 이름·재구성·색인·catch-up·사안 version. commit 뒤 읽기, projection을 비운 뒤 rebuild해도 같은 view -- PG
- [x] `crates/server/tests/topic_context_change_access.rs` -- 직렬화 DTO 무누설(다른 사람의 무효화·Only me 내용), 거부와 없음의 동일 응답, SSE 수신자별 kind -- 경계
- [x] `crates/web/src/{workbench,understanding,agreement}.rs` -- S-02 버전 표시·버전 이력·이전 버전 열기·"Register new version" 폼·주장 stale 표시·리뷰 기본 인용을 현재 버전으로; S-07 무효화 문구; S-08 "Not current"·행 문구·미리보기 무효화 -- UI
- [x] `e2e/stale.spec.ts`, `e2e/playwright.config.ts` -- 아래 AC, `testMatch` 등록 -- verify
- [x] `README.md`, `_bmad-output/initiative-ideapot-shared-context/deferred-work.md` -- 새 버전·최신 아님·재정렬 문서화, spec 개수; deferred: AI 출력·공유 요약의 근거 버전 stale 표시, Only me 자료 새 버전 -- 문서

**Acceptance Criteria:**
- Given seed 사안 A(소유자 `tracer_owner`=준호, `tracer_observer`=지민, `tracer_consultant`=민서, 세 명 모두 관련 구성원)와 사안 B(같은 세 사람, 지민 관련)에서, 준호가 CLI로 Topic members 자료 "Pilot prep meeting memo"를 등록하고 v2, v3을 등록했고, A에 메모 v3을 인용한 주장과 인용 없는 주장이 있으며, A와 B에 핵심 질문이 있고 세 명이 A에서, 지민이 B에서 정렬했으며, 준호가 A에 결정 문구를 제안하고 세 명이 Agree해 지민이 "Official content preview"를 열어 둔 상태에서, when 준호가 S-02에서 메모의 "Register new version"으로 v4를 사유와 함께 등록하면, then 지민의 화면에는 새로고침 없이(테스트가 심은 `window` 표식 유지) 다음이 보인다: S-08의 "Not current — the topic context changed to Topic v{N+1}"와 "Pilot prep meeting memo" v3 → v4 및 사유; 미리보기 자리의 무효 alert; `aria-disabled="true"`인 "Preview official content"; 세 행의 "Not stated at Topic v{N+1} (earlier: Agree (v1) at Topic v{N})"; "Statement history"의 세 Agree. 지민의 A S-07에는 무효화 원인과 재확인 범위가, B S-07에는 무효화 없는 "Aligned at Topic v{X}."가 보인다. A의 S-02에서 v3 인용 주장만 "Not current"이고 메모는 "Version 4"다.
- Given 같은 흐름에서, when 지민이 A에서 다시 정렬하고 Agree하면, then 지민 행만 현재 Agree로 바뀌고 집계는 "1 agree, 2 not stated"다. 그리고 준호·민서 쪽 `page.content()`·접근성 트리·페이지 제목에는 지민의 정렬 무효화 문구와 답·이유가 없다.
- Given 기존 spec 9개와 `seed_rerun`, workspace test, gate, conformance가 있을 때, when 실행하면, then 모두 통과한다.

## Implementation Notes

- Concurrency deviation for review triage (matrix row “경합”): the existing Topic-stream expected-version guard rejects a vN alignment/statement when the material revision commits first. If the write commits before the revision snapshot, that alignment is included and invalidated; statements remain historical vN records. There is a write-skew interleaving when the revision takes its snapshot before a concurrent vN alignment commits, then commits after that alignment: both can commit because alignment recording does not advance the Topic stream. That alignment has no `AlignmentInvalidated` cause event, but remains non-current at vN+1 by the existing version rule, and cannot authorize Agree at vN+1. No new CommitPort guard or change to existing Topic-version semantics was introduced. Regression coverage explicitly preserves this safe invariant rather than claiming one-side Conflict for that interleaving.
- Implementation shape: `source::decide_revise_material`, `topic::decide_advance_context` and `alignment::decide_invalidate_alignment` each emit their own module's event; `handle_workbench`'s `ReviseMaterial` branch puts all of them in one `CommitBatch` with expected versions for the material stream (seen version), the topic stream (snapshot version) and each invalidated alignment stream (1). The workbench `Fold` now keeps `MaterialRefs` (registration, latest body, stream version, per-version history); `MaterialWire.version`, citation checks, the AI-session lineage and version-specific detail reads all use that version. `derivative_inputs_visible` checks `*version > 0` instead of `material.body.version == *version`. No migration was added.
- Behavior changes outside the new command, both following the plan's write-path order: `handle_workbench` now checks current topic access before receipt recovery, so a removed member can no longer replay a former receipt. Every workbench result returns the batch's last cursor token instead of its first, so the client's minimum reflected position covers the whole batch. PG tokens are fixed-size AEAD, so the last token does not reveal how many events the batch held.
- Verification-phase fix (orchestrator): after a successful "Register new version", the form kept the old "Reason for new version" text, because the success branch cleared only the file fields. The next revision would therefore start with a stale reason. The success branch in `crates/web/src/workbench.rs` now clears that field too. Added browser scenario `e2e/stale.spec.ts` "new-version drafts keep their inputs across validation errors and stale-version conflicts". It covers the matrix rows "입력 오류" and "낡은 버전" at the UI: a missing reason and a stale pinned version both keep the file preview and reason; "Reload material" is followed by a commit of the same inputs; the reason clears after commit; and the earlier version opens. The scenario was run only on the fixed build, so its failure on the unfixed build is inferred from the code, not observed.
- Verification (final tree; `CARGO_TARGET_DIR=/mnt/build/cargo`; k3d PostgreSQL 18.6 with the test role): `cargo test --workspace --no-fail-fast` 533 passed, 0 failed, 27 ignored. `cargo clippy --workspace -- -D warnings`, `cargo fmt --check`, `license-header-check: PASS`, `ALL GUARDS PASSED`. `pg_context_change`, `pg_agreement`, `pg_understanding`, `pg_workbench`, `pg_tracer`, `pg_ai_session` and `seed_rerun` each 1/1 with `PGDATABASE=postgres`; `pg_access_upgrade` 1/1 in a role-owned scratch database (dropped), because of the known schema-permission harness constraint. `cargo xtask conformance`: both backends passed; normalized transcripts identical. Native e2e (fresh `dx bundle`, test-kit server, fresh CLI-migrated database, synthetic `CURSOR_KEY` and tracer passwords): full suite 17/17 across 10 specs; `e2e/stale.spec.ts --repeat-each=3` 6/6. The server, database, bundle, env file and Playwright output were removed afterwards. Docker, Compose and Testcontainers paths were not run.

## Plan Change Log

### 2026-10-22 — User decision A (matrix ambiguity resolved)

- **Trigger.** The step-03 Matrix Test Audit HALT (`matrix ambiguity`). The "경합" row and the Always batch rule asserted one-side `Conflict` and an invalidation event for every vN alignment. The topic-stream expected-version guard cannot deliver either one in the write-skew interleaving where the revision snapshot is taken, then a vN alignment commits, then the revision commits.
- **Amended (user decision A).**
  - Always batch rule: invalidation targets are the snapshot's vN alignments. The write-skew alignment is a stated residual risk: non-current by version, cannot back Agree, and has no cause event.
  - Matrix "새 버전": invalidations cover alignments recorded at vN as of the snapshot.
  - Matrix "경합": per-interleaving outcomes.
  - Never: no new `CommitPort`/`CommitBatch` guard in this story.
- **Known-bad state avoided.** A matrix row claiming a guarantee the code cannot provide, with a regression test silently contradicting it.
- **KEEP.**
  - Implementation and tests stay unchanged. `racing_alignment_revision_preserves_topic_version_safety_in_both_orders` and `revision_first_rejects_old_topic_statements_and_write_first_preserves_history` already assert the amended rows.
  - The topic-version rule stays the authority for alignment currency; `AlignmentInvalidated` remains an explanatory annotation.
  - The follow-ups go to `deferred-work.md`: a read-side cause derivation and a topic-scoped commit guard story before epic 5 officialization.

## Review Triage Log

### 2026-10-22 — Review pass
- verdicts: 3 findings — high 0, medium 3, low 0, false 0, maybe-false 0
- findings:
  - `[medium]` `[patch]` `crates/application/src/services/workbench.rs` `citations` returned `NotFound` for an allowed material cited at an older version, so a claim draft overtaken by a new material version showed "Topic unavailable" without the conflict latch, and its stale citation survived "Reload workbench" — verified: the checkbox shows checked by material ID with the current version label (`crates/web/src/workbench.rs:768-775`), while the draft keeps its old version and the service checked `citation.version != material.version` together with authorization. Fix applied: allowed-but-outdated citations now return `Conflict` (unknown or unauthorized still `NotFound`, checked first); clean "Record claim" forms reinitialize evidence like "Review claim", so the explicit reload drops stale citations. Covered by `crates/application/tests/context_change.rs` (error precedence) and the `e2e/stale.spec.ts` draft scenario (Conflict, "Reload workbench", cleared draft, unchecked v4 evidence).
  - `[medium]` `[patch]` `crates/web/src/workbench.rs` `MaterialRecord` rendered an earlier version's body under the header "Version {current}" with nothing marking it historical — verified: `material_reflected` returns current metadata with the requested historical body, and the body `pre` had no label (EXPERIENCE State Patterns: do not present an older version as current). Fix applied: a text label before the body, "Showing version K (current)." or "Showing version K; the current version is M."; asserted in both `e2e/stale.spec.ts` scenarios.
  - `[medium]` `[patch]` `crates/web/src/agreement.rs` invalidating a focused "Official content preview" removed the focused section, so focus was lost, and the replacing alert had no Escape handling — verified: the alert section had no `tabindex`, focus, or key handler, while the preview had both (EXPERIENCE interaction: focus moves to the allowed notice when invalidation removes content; Escape closes non-destructive surfaces). Fix applied: the alert is focusable and takes focus on mount only when focus was lost (`workbench::focus_was_lost`); Escape clears it and restores focus to "Preview official content". `e2e/stale.spec.ts` asserts the alert is focused after invalidation and Escape returns focus to the opener.

## Design Notes

이벤트(모두 `schema_version: 1`, 본문은 `ContentRef`, 필드 알파벳순 canonical):

```rust
// material stream
MaterialRevised { material_id, topic_id, version: u64 /* new, >= 2 */, body, reason, revised_by }
// topic stream: advances the topic (context) version
TopicContextAdvanced { topic_id, material_id, material_version: u64 /* new */, advanced_by }
// alignment stream (v1 → v2); previous material version = material_version - 1
AlignmentInvalidated { alignment_id, topic_id, member, topic_version /* new topic version */,
                       material_id, material_version }
```

- Wire 추가:
  - `WorkbenchActionWire::ReviseMaterial { material_id, version /* seen */, filename, body, reason }`
  - `MaterialWire`: `can_revise`, `versions: Vec<MaterialVersionWire { version, recorded_by, recorded_at_micros, reason: Option<String> }>`(오래된 것부터, v1의 사유는 `None`). `version`은 현재 자료 version.
  - 자료 상세 읽기는 선택 `version` 인자를 받는다(없으면 현재).
  - `AlignmentCheckWire.invalidation: Option<AlignmentInvalidationWire { topic_version, material_id, material_title, previous_version, version, reason }>`
  - `TopicAgreementWire.context_change: Option<DecisionContextChangeWire { since_topic_version, changes: Vec<ContextChangeWire { material_id, material_title, previous_version, version, topic_version, reason }>, other_topic_changes: bool }>`. 현재 문구에 대한 현재 관련 구성원의 최신 표명 중 이전 Topic version이 있을 때만 있다. `since`는 그 가운데 가장 이른 version이고, `changes`는 (since, 현재]의 `TopicContextAdvanced`, `other_topic_changes`는 같은 구간의 다른 사안 stream 이벤트 유무다.
- 화면:
  - S-02 자료 기록: "Version K", 접힌 "Version history"(각 줄에 version·기록자·시각·사유와 "Open version k"), 등록자에게만 "Register new version" 폼("Markdown file", "Reason for new version", 미리보기, 버튼 "Register new version"; 첫 입력 때 version 고정, Conflict 래치와 "Reload material").
  - 주장 인용: "{title} v3 (now v4)"와 위 매트릭스 문구.
  - S-07 최신 정렬이 무효화되면: "No longer current: “{title}” changed from v{k-1} to v{k} at Topic v{M}. Reason: {reason}." 뒤에 재확인 문구. history 항목에는 "Invalidated at Topic v{M}"을 붙인다.
  - S-08 맨 위 `data-component="feedback-message"` 영역, 제목 "Not current — the topic context changed to Topic v{M}". 변경 목록과 `other_topic_changes`이면 "The topic itself also changed (purpose, invariants, key questions or members)."를 둔다. 이어서 "Statements recorded at earlier topic versions remain as records of those versions and do not count at Topic v{M}."와 "Re-check only what changed: confirm your understanding at Topic v{M} and state again on this decision."을 둔다.
  - `StatementsNotCurrent` 차단 이유: "The topic context changed after statements were recorded; statements at earlier topic versions do not count. Every related member must state again at Topic v{M}."
  - 미리보기 무효 alert: "This preview is no longer valid: the topic context changed to Topic v{M}. Decision wording v{K} cannot be formalized at this version." 버튼은 "Close"다.
- `preview` signal은 `Open{topic_version, wording_version}`와 `Invalidated{…}`를 구별한다. 갱신된 읽기의 Topic·문구 version이 다르거나 합의가 아니면 `Invalidated`가 된다.

## Verification

**Commands:** (모두 `. "$HOME/.cargo/env"` 뒤에 `CARGO_TARGET_DIR=/mnt/build/cargo`로 실행. PG는 README의 로컬 또는 k3d 방식, `set -a; . ./.env; . ./.env.k3d; set +a`, 테스트 role `IDEAPOT_TEST_PGUSER`)
- `cargo test --workspace` -- expected: 통과(PG 테스트는 ignored)
- `cargo clippy --workspace -- -D warnings && cargo fmt --check && cargo xtask check-license-headers && cargo xtask verify` -- expected: 통과, `ALL GUARDS PASSED`
- `cargo test -p ideapot-adapters --features pg --test pg_context_change --test pg_agreement --test pg_understanding --test pg_workbench --test pg_tracer --test pg_ai_session --test pg_access_upgrade -- --ignored`와 `cargo test -p ideapot-cli --test seed_rerun -- --ignored` -- expected: 통과(schema 권한 문제면 테스트 role 소유 임시 DB에서 다시 실행하고 지운다)
- `cargo xtask conformance` -- expected: 두 backend 통과, transcript 동일
- native e2e: `dx bundle --platform web --package ideapot-server --features web --out-dir /tmp/ideapot-dist-1.11`; Rust 검사 뒤 `cargo build -p ideapot-server --features test-kit`와 `cargo build -p ideapot-cli`; 새 임시 DB를 CLI `migrate`; test-kit 서버를 bundle `public/` 옆에서 실행(`DATABASE_URL`·`PG*`·`CURSOR_KEY`·`IDEAPOT_QUESTION_LIMIT=10`·`IDEAPOT_CONTEXT_INPUT_BUDGET=1500`·`OPENAI_MODEL=gpt-6-luna`·`AI_TEST_SCENARIO=fixed-answer`); 같은 DB·`CURSOR_KEY`·세 `TRACER_*_PASSWORD`로 `PLAYWRIGHT_BASE_URL=http://127.0.0.1:8080 IDEAPOT_CLI=… npx --prefix e2e playwright test --config=e2e/playwright.config.ts`, 이어서 `e2e/stale.spec.ts --repeat-each=3` -- expected: spec 10개 통과, 반복 3회 통과. 끝나면 서버를 멈추고 임시 DB·bundle·결과물을 지운다.

**Manual checks (if no CLI):**
- Docker가 없으면 compose e2e profile과 testcontainers 경로는 실행하지 않았다고 보고한다.

## Auto Run Result

**Summary:** A Topic members MD material can now get a new version, and the change propagates as "not current" only where it matters.
- **S-02.** The registrant uses **Register new version** (Markdown file plus a required reason). One batch commits `MaterialRevised`, `TopicContextAdvanced` (Topic vN → vN+1) and `AlignmentInvalidated` for each vN alignment in that topic only. The material shows "Version K", a version history, and **Open version k** with a "Showing version K…" label. A claim citing an earlier version shows "… v3 (now v4)" and "Not current: cited evidence changed after this claim was recorded. Review needed."; reviewing it re-cites the current version.
- **S-07.** Only the owner sees why their check was invalidated (material, v3 → v4, Topic version, reason) and the re-check scope. Checks in other topics are untouched.
- **S-08.** Consensus counts only statements at the current wording and current Topic version. The panel shows "Not current — the topic context changed to Topic vM" with the changes. Earlier statements stay in rows and history as records of their version. An open preview becomes a latched, focus-managed `role="alert"` invalidation, closed by Close or Escape.
- **Notifications and storage.** Notifications use the existing `Material`, `Topic` and owner-only `Understanding` kinds. No migration was added. Run history: step-03 halted on `matrix ambiguity`; the user chose A (see `## Plan Change Log`); this review pass then ran.

**Files changed:**
- `crates/domain/src/{source,topic,alignment}.rs` — `MaterialRevised`/`TopicContextAdvanced`/`AlignmentInvalidated` with their commands and pure `decide` functions; material state version and body; alignment invalidation state.
- `crates/domain/src/agreement.rs` — consensus counts current-Topic-version statements only; new `StatementsNotCurrent` block reason.
- `crates/domain/src/access.rs` — new event notification arms and `evolve_topic_access`; lineage visibility no longer conflates content version with material version.
- `crates/domain/src/{lib,artifact/mod,comment,constitution/mod,substrate/mod}.rs`, `application/src/{projections/*,services/anchoring.rs,services/round_opening.rs}` — exhaustive event matches.
- `crates/domain/tests/{context_change,context_change_golden,sharing,round_opened_golden}.rs`, `tests/golden/*.canonical.hex` — policy unit tests and frozen canonical bytes; removed the version-conflation assertion.
- `crates/wire/src/{workbench,understanding,agreement}.rs` — `ReviseMaterial` action, material version history, invalidation cause and decision context-change DTOs.
- `crates/application/src/services/workbench.rs` — `ReviseMaterial` multi-event batch; `MaterialRefs` fold; version-specific body reads; access check before receipt recovery; last-cursor result; outdated citations → `Conflict`.
- `crates/application/src/services/{understanding,agreement,ai_session}.rs` — owner-only invalidation causes; S-08 context change and topic-aware tally; AI inputs use the latest body and material version.
- `crates/application/src/{testkit/commit_memory.rs,lib.rs}` — memory snapshot routing and re-exports.
- `crates/application/tests/{context_change,agreement,understanding,workbench}.rs` — I/O matrix, privacy, notifications, atomicity, races, retries.
- `crates/adapters/src/{event_wire.rs,pg/ledger.rs,pg/topic_store.rs}`, `crates/adapters/tests/{pg_context_change,pg_workbench}.rs`, `crates/adapters/Cargo.toml` — PG names, reconstruction, stream index, catch-up, topic version projection, rebuild regression.
- `crates/server/tests/{topic_context_change_access,topic_workbench_access}.rs` — boundary serialization, per-recipient SSE kinds.
- `crates/web/src/{workbench,understanding,agreement}.rs` — S-02 revision form, history, version label and stale claims; S-07 invalidation cause; S-08 "Not current", row wording and preview invalidation with focus and Escape.
- `e2e/stale.spec.ts`, `e2e/playwright.config.ts` — the AC scenario plus the draft retention and conflict-recovery scenario; tenth configured spec.
- `README.md`, `_bmad-output/initiative-ideapot-shared-context/deferred-work.md` — feature documentation; deferred AI-derivative staleness, Only me revisions, and the accepted write-skew follow-ups.

**Review findings:**
- Quick pass: 3 findings, all `medium` and all patched:
  - an outdated claim citation now returns `Conflict` and recovers on reload;
  - a historical material body is labelled with its version;
  - the invalidated preview alert manages focus and closes with Escape.
- Deferred: none. Rejected: none.

**Follow-up review recommendation:** `false`. This first pass patched 0 `high` and 3 `medium` entries, which meets the count threshold. All three patched paths ran under new regression coverage: application error precedence, and in the browser the stale-citation recovery, version labels, alert focus and Escape. No specific unverified risk remains to name.

**Verification (final tree, `CARGO_TARGET_DIR=/mnt/build/cargo`, k3d PostgreSQL 18.6, test role):**
- `cargo test --workspace --no-fail-fast`: 534 passed, 0 failed, 27 ignored.
- Clippy `-D warnings`, `fmt --check`, `license-header-check: PASS`, `cargo xtask verify`: ALL GUARDS PASSED.
- `pg_context_change`, `pg_agreement`, `pg_understanding`, `pg_workbench`, `pg_tracer`, `pg_ai_session` and `seed_rerun`: 1/1 each. `pg_access_upgrade`: 1/1 in a role-owned scratch database, which was then dropped.
- `cargo xtask conformance`: both backends passed; normalized transcripts identical.
- Native e2e on a fresh bundle, test-kit server and freshly migrated database with synthetic secrets:
  - full suite 17/17 across 10 specs;
  - `e2e/stale.spec.ts --repeat-each=3`: 6/6.
- Cleanup: the server, databases, bundle, env file and Playwright output were removed.

**Residual risks:**
- **Accepted write skew (decision A).** An alignment committed between a revision's snapshot and its commit is non-current and cannot back Agree, but it has no cause event. Deferred follow-ups:
  - read-side cause derivation;
  - a topic-scoped commit guard before epic 5.
- **AI derivatives.** AI outputs and shared summaries derived from an earlier material version are not marked stale (deferred).
- **Topic-version semantics.** Any topic-version change now stops earlier statements from counting toward consensus, including membership and key-question changes.
- **AC 2 privacy check.** "Another member's invalidation wording" is checked at the application and server level. Every invalidated member sees identical wording for their own check, so it cannot be told apart in the browser.
- **Untested paths.** Docker, Compose and Testcontainers were not run. `dx` 0.7.10 warns about Dioxus 0.7.9, but bundling worked.
