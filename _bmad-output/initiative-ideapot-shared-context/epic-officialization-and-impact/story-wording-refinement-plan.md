---
title: '공식 표현 다듬기와 의미·조건 변경의 재검토'
type: 'feature'
ticket: '5'
created: '2026-11-02'
status: 'built'
baseline_revision: '74ae271e3dd0f73cc7a65dd78fb88e1eaf397627'
route: 'full'
route_source: 'auto'
risk: 'medium'
review: 'quick'
review_source: 'pinned'
lenses_ran: []
review_loop_iteration: 0
followup_review_recommended: false
context:
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/epic-officialization-and-impact/epic-officialization-and-impact.md'
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/epic-officialization-and-impact/tickets.toml'
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/epic-officialization-and-impact/story-officialization-tracer-plan.md'
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/epic-officialization-and-impact/story-execution-records-plan.md'
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/epic-officialization-and-impact/story-premise-links-plan.md'
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/epic-team-demo/story-s-08-plan.md'
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/ux-ideapot-shared-context/EXPERIENCE.md'
warnings: ['oversized']
deferred: []
---

<intent-contract>

## Intent

**Problem:** 5.1 이후 S-08 "Official content preview"는 합의된 현재 문구·조건·불확실성을 읽기 전용으로 보이고 그대로 공식화만 할 수 있다. 공식 표현을 다듬고 싶은 관련 구성원은 미리보기를 떠나 닫힌 "Revise wording" 폼으로 가야 하고, 그 폼의 개정이 합의를 무효로 만든다는 사실·이전 문구와 무엇이 다른지·누가 다시 표명해야 하는지가 S-08 어디에도 보이지 않는다. 사용자 결정(Q7, 2026-11-01)은 "합의된 문구·조건·불확실성과 다른 차이는 오탈자 수정까지 모두 의미·조건 변경이며 '표현만 다듬음' 표시는 없다"이고, 엔트리 6(AI 명료화)의 제안 채택도 이 경로를 써야 한다(CAP-22, EXPERIENCE KF-2 8단계 "의미를 다듬은 문구가 조건/의미를 바꾸면 다시 검토한다").

**Approach:** 서버의 공식화·개정 규칙은 이미 이 결정을 구조적으로 지킨다: 공식화(5.1 `officialize_decision`)는 클라이언트 텍스트를 받지 않고 현재 저장된 문구 ref만 기록하며, 개정(1.10 `ReviseDecision`)은 언제나 새 문구 버전을 만들어 이전 문구의 표명을 합의에서 빼고 이전 버전·표명·공식 기록을 남긴다. 그래서 이 엔트리는 **새 이벤트·명령·서버 함수·wire 필드 없이** (1) S-08 미리보기에 관련 구성원용 "Refine wording" 편집기(현재 버전으로 미리 채운 문구·조건·불확실성 + 필수 이유)를 더하고, 개정 명령이 저장할 값 기준으로 바이트 단위 비교해 하나라도 다르면 미리보기의 공식화 동작을 막고 "Submit as new wording version"(기존 `submit_agreement` → `ReviseDecision`, 5.4의 현재 전제를 그대로 실음)만 허용하며, 같으면 5.1 그대로 공식화한다; (2) S-08 현재 문구 아래에 직전 문구 버전과의 필드별 이전/새 블록과 "Review needed"·아직 표명하지 않은 관련 구성원 목록을 이미 받은 `TopicAgreementWire`만으로 보인다; (3) 공식화 요청 DTO에 `deny_unknown_fields`를 붙여 문구를 실은 공식화 요청을 조용히 무시하지 않고 거부한다; (4) 이 모든 성질을 domain·application·server·렌더 테스트와 새 e2e `wording-refinement.spec.ts`로 고정한다.

## Boundaries & Constraints

**Always:**

- 사용자 결정(2026-11-01, 그대로 구현): 미리보기에서 합의된 문구·조건·불확실성과 **어떤 차이든**(오탈자·공백·대소문자·문장부호·Unicode 정규형 차이 포함) 의미·조건 변경이다. "표현만 다듬음"·"사소한 수정"·"wording only" 같은 표시·플래그·필드·이벤트 변형·면제 경로를 두지 않는다. 바뀐 내용은 공식화로 바로 기록되지 않고 개정 이유가 붙은 새 문구 버전으로만 제출되며, 그 버전은 관련 구성원 재표명(기존 합의 규칙) 없이는 공식화되지 않는다. 바꾸지 않은 미리보기는 5.1 그대로 공식화된다. 이전 합의(이전 문구 버전·그 표명)와 공식 버전은 지워지지 않고 이전 버전 기록으로 남는다.
- 5.1·5.3·5.4의 이름(`DecisionOfficialized`, `official_stream_id`, `OfficializeDecisionWire`, `officialize_decision`, `OfficializeControls`, `OfficialContentService`, `execution` 모듈, `DecisionWordingWire.premises`·`DecisionPremiseWire.claim_id`, `AgreementActionWire::ReviseDecision.premises`)은 계약이며 바꾸지 않는다. 5.2가 만든 `handle_agreement` 묶음 struct 형태를 그대로 쓰고 호출부를 바꾸지 않는다.
- 차이 판정(web 순수 함수, 새 `crates/web/src/wording_refinement.rs`): 비교 대상은 "개정 명령이 실제로 저장할 값"이다. 개정 경로(`handle_agreement` `ReviseDecision`)는 NFC·trim 등 어떤 정규화도 하지 않고 본문을 받은 그대로 저장하며, 선택 필드만 `body.trim().is_empty()`이면 `None`으로 둔다(`services/agreement.rs::optional_content`). 따라서:
  - `effective_optional(s: &str) -> Option<&str>` = 공백뿐이면 `None`, 아니면 `Some(s)`(원문 그대로, trim하지 않음).
  - `RefinementFields { wording: String, conditions: String, uncertainty: String }`와 기준 `WordingSnapshot { wording: String, conditions: Option<String>, uncertainty: Option<String> }`의 `field_changes(base, draft) -> Vec<ChangedField>`(`Wording`·`Conditions`·`Uncertainty` 순): 문구는 `draft.wording != base.wording`(바이트 비교), 조건·불확실성은 `effective_optional(draft) != base.as_deref()`(바이트 비교). 빈 Vec = 변경 없음.
  - NFC 정규화·공백 접기·줄바꿈 정규화를 하지 않는다(사용자 결정의 보수적 해석; 정규형만 다른 문자열도 다른 저장 바이트이므로 변경). 결과적으로 "바꾸지 않음"은 "개정해도 저장 바이트가 현재 버전과 같음"과 정확히 같다. 편집기 값은 입력 전에는 서버 문자열 그대로이고(signal), 입력 뒤에는 브라우저가 보고한 값이며 그 값이 그대로 요청에 실린다 — 비교는 언제나 "보낼 값"으로 한다.
  - 이 판정은 화면 동작(어느 행동을 보일지)만 정한다. 서버는 판정이 필요 없다: 공식화는 텍스트를 받지 않고, 개정은 차이와 무관하게 새 버전을 만든다.
- 서버 강제(기존 + 1개):
  - `officialize_decision`은 계속 `OfficializeDecisionWire { command_id, topic_id, topic_version, wording_version }`만 받고 `decide_officialize_decision`이 현재 `DecisionState.current`의 ref를 기록한다(변경 없음; 테스트로 고정). 개정 뒤 이전 문구 버전으로 낸 공식화는 `require_decision`의 `Conflict`, 새 버전으로 낸 공식화는 재표명 전 `NotConsensus`.
  - `crates/wire/src/agreement.rs` `OfficializeDecisionWire`에 `#[serde(deny_unknown_fields)]`. `wording`·`conditions`·`uncertainty` 등 알 수 없는 키를 실은 공식화 요청은 역직렬화 단계에서 거부되어 읽기·쓰기 0(기존 4키 요청의 바이트·digest·동작은 그대로). 다른 wire 타입에는 붙이지 않는다(5.4가 `AgreementActionWire`에 기본값 필드를 더한다).
  - 개정 명령·멱등 digest(SHA-256(serde_json(request)))·guard(`TopicSnapshotGuard` All + topic·decision stream expected)·이유 필수(`Reason for revision is required`)·관련 구성원 판정·알림(`agreement`)은 1.10/5.2/5.4 그대로다. 같은 내용 개정을 서버에서 거부하는 새 규칙을 두지 않는다(일반 "Revise wording" 폼의 동일·전제만 개정은 기존대로 유효; 아래 결정 4).
- 다듬기 상태(web, `TopicAgreement` 수준 signal — 5.1 `official_retry`와 같은 위치): `refinement: Signal<Option<Refinement>>`, `Refinement { base: RefinementBase { topic_version, wording_version, wording, conditions: Option<String>, uncertainty: Option<String>, premises: Vec<Uuid> /*5.4 DecisionPremiseWire.claim_id, 표시 순서*/ }, fields: Fields /*편집 값*/, retry: Option<AgreementCommandWire>, pending: bool, error: Option<String>, conflicted: bool }`. 초안은 편집기 컴포넌트가 아니라 이 signal에 있어 live 재렌더·미리보기 무효화·닫힘에도 사라지지 않는다.
  - 열기: 미리보기의 `Refine wording` → base = 미리보기의 `(topic_version, wording_version)`와 그 시점 현재 문구·조건·불확실성·전제, fields = base 값(선택 필드 없음 = 빈 문자열), 이유 빈 값. focus는 편집기 section으로.
  - 편집기는 미리보기 section **바로 뒤**(Officialization 영역, 무효화 alert 뒤)에 렌더된다. 미리보기 안에 두지 않는 이유: 미리보기는 live 무효화·Escape·`Close preview`로 unmount되는데 다듬기 초안과 결과 미확인 재시도가 그와 함께 사라지면 안 된다(5.1 `OfficializationRecovery`를 미리보기 밖에 둔 리뷰 교훈과 같음). Escape는 편집기에서 아무것도 버리지 않는다.
  - 제출: 클라이언트 검사(문구 공백뿐 → `Enter decision wording.`; 이유 공백뿐 → `Enter a reason for the new wording version.`; `field_changes` 빈 Vec → 아래 "Nothing to submit" 안내) 통과 시 `AgreementCommandWire { command_id, topic_id, action: ReviseDecision { topic_version: base.topic_version, wording_version: base.wording_version, wording, conditions, uncertainty, reason, premises: base.premises } }`를 기존 `crate::agreement::submit_agreement`로 보낸다(필드 문자열은 입력 그대로; 선택 필드 정규화는 서버의 기존 규칙). 같은 action이면 성공 전까지 같은 command id(1.10 `retry` 패턴) — 결과 미확인 재시도는 replay로 첫 receipt를 받는다.
  - 성공: `preview.set(None)`(자기 개정이 "wording changed" 무효화 alert를 만들지 않게) → `refinement.set(None)` → 성공 줄 → `resource.restart()` → focus를 성공 줄로. 새 버전 번호 = `base.wording_version + 1`(개정 규칙, 응답에 버전 없음).
  - `Conflict`(서버 문구 `Context changed since you loaded it; reload to compare`): 초안 유지, `conflicted = true`. 그 뒤 사용자가 `Reload decision`을 누르면(기존 `reload` generation 증가) `conflicted`인 편집기는 base를 현재 결정(사안·문구 버전·본문·전제)으로 다시 잡고 retry·오류를 지운다(fields 유지) — 1.10 `AgreementForm`의 "충돌 뒤 Reload로 재기준" 규칙과 같다. 자동 재기준은 하지 않는다.
  - 닫기: `Discard refinement` → `refinement.set(None)`, focus는 `#refine-wording`이 있으면 그것, 없으면 `#agreement-preview-opener`. 공식화 성공(5.1 `official_success`)도 열린 편집기를 닫는다(그 시점 편집기는 변경 없음 상태여야 버튼이 있었다).
- 미리보기 변경(관련 구성원에게만; 비관련 구성원 화면은 5.1 그대로):
  - `OfficializeControls`에 `#[props(default)] refinement_changed: bool`. 참이면(관련 구성원) 공식화 줄·버튼·"already official" 줄 대신 `p#officialize-blocked` 하나만 렌더한다. 거짓이면 5.1 출력과 바이트 동일.
  - `refinement_changed` = `refinement`이 열려 있고 `field_changes(base, fields)`가 비어 있지 않음. 변경 없는 열린 편집기는 미리보기를 막지 않는다(5.1 그대로 공식화 가능).
  - `button#refine-wording`·`p#refine-wording-help`는 `OfficializeControls` 밖(그 뒤, `Close preview` 앞)에 두고 `viewer_related ∧ refinement 없음 ∧ !official_pending ∧ !official_unknown`일 때만 렌더한다(5.1 `OfficializeControls` 렌더 테스트의 `<button` 부재 단정 유지).
- S-08 현재 문구 변경 절(모든 사안 구성원; `decision.earlier_versions`가 비어 있지 않을 때만; 추가 서버 읽기 0 — 이미 받은 `TopicAgreementWire`만 씀):
  - 기준 = `earlier_versions[0]`(newest first이므로 직전 버전 v{p} = v{n}-1; 4.7 D5 `conditions_item`과 같은 기준). 비교 필드 = 문구·조건·불확실성(위 `field_changes`, 저장값끼리라 `Option` 그대로 비교) + 5.4 전제(`premises`의 `claim_id` 순서 목록 비교).
  - 표명 대기 = 현재 관련 구성원 중 `statement.is_none()`인 사람(`related_members[].statement`는 서버가 "현재 문구 버전에 대한 그 구성원의 최신 표명"만 싣는다 — 위치는 어느 사안 버전이든; D5의 "stated"와 같은 정의). 순서는 `related_members` 순서.
  - 이 절은 개정이 어디서 왔는지(편집기·일반 폼·5.6 채택) 구분하지 않는다 — 모든 개정이 의미·조건 변경이므로 같은 표시.
- 정확한 화면 문구(e2e가 그대로 쓴다; 기존 S-08·공식 뷰 문구·aria·id는 바꾸지 않는다):
  - 미리보기 안(관련 구성원, 위 조건): `button#refine-wording` `Refine wording`(`aria-describedby="refine-wording-help"`, `aria-controls="wording-refinement"`), `p#refine-wording-help` `Refining starts from this wording. Any change to the wording, conditions or uncertainty, even a typo fix, becomes a new wording version that every related member states on again; it cannot be officialized directly.`
  - 미리보기 안(변경된 열린 편집기): `p#officialize-blocked` `Your refinement changes the agreed wording, conditions or uncertainty, so this preview cannot be officialized. Submit the refinement as a new wording version, or discard it to officialize the preview as it is.`
  - 편집기: `section#wording-refinement data-component="wording-refinement" aria-labelledby="wording-refinement-heading" tabindex="-1"`; h3#wording-refinement-heading `Refine official wording`; `p#wording-refinement-base` `Refining decision wording v{w} at Topic v{t}. Any difference from it, even a typo fix, is a change of meaning or conditions: it is submitted as a new wording version, every related member must state on it again, and it cannot be officialized directly.`; `form aria-label="New wording version"` 안 기존 `TextField`(multiline) 4개 — `Refined wording`, `Refined conditions (optional)`, `Refined uncertainty (optional)`, `Reason for the new wording version`(이름이 S-08 일반 폼 라벨과 겹치지 않게); `p#wording-refinement-state`(라이브 영역 아님): 변경 없음 `No changes from decision wording v{w}. The preview can be officialized as it is.`, 변경 `Changed from decision wording v{w}: {fields}. This cannot be officialized directly.`({fields} = `wording`·`conditions`·`uncertainty` 중 바뀐 것을 그 순서로 `, ` 연결); 변경이면 `ul#wording-refinement-changes` li `data-field="wording|conditions|uncertainty"`: `p` `{Wording|Conditions|Uncertainty} changed`, `p data-side="before" class="whitespace-pre-wrap"` `Before (v{w}): {text|None stated}`, `p data-side="after" class="whitespace-pre-wrap"` `After (refined): {text|None stated}`; 버튼 `Submit as new wording version`(submit, 처리 중 `disabled`·`Submitting…`), `Discard refinement`(button, 처리 중 `disabled`).
  - 편집기 오류 `p#wording-refinement-error role=alert`(사용자 동작 결과에서만): 변경 없음 제출 `Nothing to submit: the refinement matches decision wording v{w}. Officialize the preview as it is, or change the wording, conditions or uncertainty.`(서버 호출 0); 문구 공백 `Enter decision wording. Your refinement is kept.`(+ 필드 오류 `Enter decision wording.`); 이유 공백 `Enter a reason for the new wording version. Your refinement is kept.`(+ 필드 오류 `Enter a reason for the new wording version.`); Conflict `Not submitted: the topic or the decision wording changed after your preview. Your refinement is kept. Reload the decision to compare it with the current wording, then submit again.`; `not found` `Topic unavailable`; 그 밖 서버 문구 m `Not submitted: {m}. Your refinement is kept.`; 전송 실패·`Topic workbench unavailable` `Outcome unknown: the new wording version may or may not have been recorded. Your refinement is kept; submit again to confirm (the same request is reused).`(분류는 기존 `workbench::submission_failure`와 같은 규칙의 새 `refinement_failure`).
  - 성공 줄(Officialization 영역, `officialization-status` 자리 근처, 미리보기·편집기 밖): `p#wording-refinement-status role=status tabindex=-1` `Submitted as decision wording v{w+1}. It is not official: every related member must state on it again before it can be officialized.` 다음 다듬기 열기·공식화 시 사라진다.
  - S-08 변경 절(현재 문구의 `Reason for revision` 줄 뒤, `Earlier wording versions` 앞): `section#wording-change aria-labelledby="wording-change-heading"`; h4#wording-change-heading `Changes from decision wording v{p}`(제목이 `Decision wording v`로 시작하지 않게 — 기존 e2e의 `/^Decision wording v\d/` heading 탐색과 겹치지 않음); `p#wording-review-status`: 대기자 있음 `Review needed: decision wording v{n} replaces v{p}. Statements on earlier wording do not count; every related member must state on v{n}.` + `p` `Not yet stated on v{n}:` + `ul#wording-review-pending` li `{handle}`; 대기자 없음 `Every related member has stated on decision wording v{n}.`; 바뀐 필드마다 `ul#wording-changes` li `data-field="wording|conditions|uncertainty|premises"`: `p` `{Wording|Conditions|Uncertainty|Premises} changed`, `p data-side="before"` `Before (v{p}): {…}`, `p data-side="after"` `After (v{n}): {…}`(문구·조건·불확실성은 본문 또는 `None stated`, 전제는 `“{claim}”; “{claim}”` 또는 `None linked`; 라벨과 본문은 같은 `p` 안이라 본문만으로 exact `getByText`가 두 곳에 걸리지 않는다); 바뀐 필드가 없으면(동일·전제 없는 개정) `p#wording-change-none` `The wording, conditions, uncertainty and premises are the same as in v{p}.`
- UI·DOM 규칙: 목록은 `ul/ol/li`, `article` 금지(기존 S-08 `article` 두 곳은 그대로). 새 `role="status"`·`role="alert"`는 성공 줄·편집기 오류에서만. 편집기는 사용자 클릭 뒤에만 렌더되어 SSR·hydration에 없다; 변경 절은 서버 렌더에도 나온다(데이터가 wire에 있음).
- 알림·attention·실시간(AD-15, 4.7): 새 `ChangeKind`·알림 분기·attention 항목 없음. 다듬기 제출은 기존 `DecisionRevised` → 현재 구성원 `agreement`; S-08은 기존 live 목록(`Topic, Understanding, Agreement`) 그대로 다시 읽고 공식 뷰도 그대로다. 조건이 바뀐 경우의 attention은 기존 D5 그대로이고, 문구·불확실성만 바뀐 경우 새 attention 항목은 없다(결정 5).
- 세 backend(memory·PG·Turso)는 새 저장 동작이 없어 conformance 시나리오를 더하지 않는다(개정·공식화 경로가 이미 공용 conformance에 있다). README S-08 절과 e2e 목록·수를 갱신한다.

**Never:**

- "표현만 다듬음"·"minor"·"wording only" 표시, 선택지, 플래그, 이벤트 필드, 별도 이벤트 유형, 재표명 면제, 자동 동의 승계(이전 Agree를 새 버전에 옮기기)를 만들지 않는다. 차이 판정을 의미 비교·공백/대소문자/정규형 무시·편집 거리 임계값으로 완화하지 않는다.
- 공식화 요청·이벤트에 클라이언트가 보낸 문구·조건·불확실성을 싣거나, 편집기 초안을 공식 기록·공식 뷰·S-02에 보이지 않는다. 편집기 초안을 서버·localStorage에 저장하지 않는다(제출 전 초안은 그 브라우저 탭에만 있다).
- 새 도메인 이벤트·명령·서버 함수·port 메서드·migration·projection 열·`ChangeKind`·attention 항목·CLI 명령을 만들지 않는다. `#[allow(clippy::...)]`를 새로 붙이지 않는다. `handle_agreement`·`decide_*`·`consensus`·공식화 판정의 동작을 바꾸지 않는다.
- 기존 golden hex·이벤트 바이트·멱등 digest·`TopicAgreementWire`/`DecisionWordingWire` 키 집합·S-08/공식 뷰 기존 문구·`OfficializeControls`의 기존 출력(새 prop 거짓일 때)을 바꾸지 않는다.
- 새 DTO·DOM·접근성 이름·오류 문구에 구성원·계정·표명·이벤트·content·결정 UUID를 넣지 않는다(요청의 기존 `command_id`·`topic_id`와 5.4가 이미 싣는 전제 claim id만 그대로).
- 이 엔트리 밖: AI 명료화 제안과 그 채택 UI(5.6 — 이 편집기 경로를 쓴다), 재논의 열림·과거/새 합의 상태(5.8), S-09(5.7), 실행 정지(5.9), 참여 범위 이의(5.10), 편집기에서 전제 바꾸기(일반 "Revise wording" 폼의 5.4 체크박스로), 단어 단위 diff·색 강조, 서버의 동일 내용 개정 거부, 결정 문구의 제어문자 규칙 변경, 공식화 취소, 조건부 합의, 사안 안 여러 결정, `handle_agreement`의 replay·관련 판정 순서 정리.

## I/O & Edge-Case Matrix

| Scenario | Input / State | Expected Output / Behavior | Error Handling |
|----------|--------------|---------------------------|----------------|
| 변경 없이 공식화 | 합의 v1, 관련 구성원이 미리보기에서 편집기를 열고 아무것도 바꾸지 않음 | `No changes…`, 미리보기에 5.1 `Officialize decision` 그대로 → `DecisionOfficialized`(v1 ref) | 없음 |
| 오탈자 1자 | `Refined wording`에서 한 글자 변경 | `Changed … wording.`, `#officialize-blocked`, 공식화 버튼 0, 제출 → `DecisionRevised`(v2) 1개, 새 이벤트 유형 0, 공식 기록 0 | 없음 |
| 끝 공백·정규형 | 문구 끝 공백 1개 / 같은 글자의 NFD 형태 | 변경으로 판정(저장 바이트가 다름) | 없음 |
| 선택 필드 공백만 | 원래 불확실성 없음, 편집기에 `"  "` 입력 | 변경 아님(서버도 `None` 저장) | 없음 |
| 선택 필드 지움 | 원래 조건 있음, 편집기에서 비움 | `conditions` 변경(조건 제거), 제출 시 v2 조건 `None` | 없음 |
| 변경 없음 제출 | 바꾸지 않고 `Submit as new wording version` | 서버 호출 0, 안내 alert | 클라이언트 안내 |
| 이유 없음 | 바꾼 뒤 이유 빈 값으로 제출 | 서버 호출 0, 필드 오류 | 클라이언트 안내(서버도 `Reason for revision is required`) |
| 제출 결과 | v2 제출 성공 | 합의 `AgreementMissing`(2 not stated), 미리보기 opener 비활성, S-08 변경 절 `Review needed`·대기 2명·바뀐 필드, `Earlier wording versions`에 v1과 v1 표명 이력 그대로 | 없음 |
| 옛 버전 공식화 | v2 뒤 `wording_version 1` 공식화 요청 | commit 없음 | Conflict |
| 재표명 전 공식화 | v2에 표명 없이 `wording_version 2` 공식화 | commit 없음 | Invalid(NotConsensus 문구) |
| 재표명·재공식화 | 공식 v1 뒤 다듬기 v2, 전원 v2 Agree, 공식화 | `official_version 2`(v2 ref), 공식 v1은 과거 공식 버전으로 내용 그대로 | 없음 |
| 공식 유지 | 공식 v1 뒤 다듬기 v2, 재표명 전 | 공식 뷰 `Official version 1 (current)`와 5.1 `#official-wording-fact` | 없음 |
| 공식화 요청에 문구 | 4키 + `wording` 키를 실은 공식화 요청 | 역직렬화 거부, 읽기·쓰기 0 | 서버 함수 오류 |
| 미리보기 뒤 맥락 변경 | 편집 중 사안 전진 | 미리보기 무효화 alert, 편집기·초안 유지, 제출 → Conflict 안내, `Reload decision` 뒤 base 재기준, 재제출 성공 | Conflict |
| 미리보기 뒤 합의 상실 | 편집 중 다른 관련 구성원 Dissent | 미리보기 무효화, 편집기 유지, 제출 성공(개정은 합의를 요구하지 않음) | 없음 |
| 결과 미확인 | 제출 응답 유실 | `Outcome unknown…`, 같은 command 재제출 → 첫 receipt replay, 개정 1개 | 없음 |
| 전제 있는 결정 | v1 전제 [P]에서 다듬기 | 요청 `premises` = [P], v2 전제 [P], 변경 절에 Premises 줄 없음 | 없음 |
| 전제만 개정 | 일반 폼으로 전제만 바꾼 v2 | 변경 절 `Premises changed`·Review needed | 없음 |
| 동일 개정(일반 폼) | 같은 내용 v2 | `#wording-change-none` + Review needed | 없음 |
| 비관련 구성원 | 미리보기 | 5.1 안내 줄, `Refine wording` 0, 변경 절은 같은 내용 | 직접 개정 요청 시 기존 `Only related members can propose wording or state on this decision.` |
| 비구성원 | 읽기·개정·공식화 | 같은 `not found`, 쓰기 0 | NotFound |
| 관련 구성원 변화 | 개정 뒤 관련 구성원 추가·해제 | 대기 목록 = 현재 관련 구성원 중 v{n} 미표명자 | 없음 |
| 옛 데이터 | 개정 없는 결정·기존 ledger | 변경 절 없음, S-08 JSON·DOM 그대로 | 없음 |

</intent-contract>

## Code Map

- `crates/web/src/wording_refinement.rs`(새, `lib.rs`에 `pub(crate) mod wording_refinement;`) -- `effective_optional`, `RefinementFields`·`WordingSnapshot`·`ChangedField`·`field_changes`, `premises_changed`, `pending_statements(&TopicAgreementWire) -> Vec<&str>`, `Refinement`·`RefinementBase`(base 생성 `RefinementBase::from_decision(topic_version, &DecisionWordingWire)`, 미리보기 시작 `Refinement::start(base)`와 5.6용 `Refinement::adopt(base, fields)`), `refinement_failure`, 컴포넌트 `FieldChanges`(이전/새 블록 목록, 편집기와 S-08이 공유), `WordingChangeSection`(S-08 변경 절), `RefinementEditor`(편집기; 상태는 부모 signal), 단위·렌더 테스트
- `crates/web/src/agreement.rs` -- `TopicAgreement`: `refinement`·`refinement_success` signal, 현재 문구 아래 `WordingChangeSection`, 미리보기 안 `Refine wording`, `OfficializeControls`의 `refinement_changed` prop, 미리보기 뒤 `RefinementEditor` 마운트, 성공 줄, `Reload decision` 시 충돌 편집기 재기준, 공식화 성공 시 편집기 닫기; `officialization_tests`에 새 prop 렌더 테스트
- `crates/wire/src/agreement.rs` -- `OfficializeDecisionWire`에 `#[serde(deny_unknown_fields)]`; `crates/wire/tests/envelope_round_trip.rs` -- 기존 4키 round-trip·바이트 동일, 알 수 없는 키(`wording`) 거부
- `crates/domain/tests/officialization.rs` -- 다듬기 행(아래 Tasks), 기존 행·golden 불변
- `crates/application/tests/wording_refinement.rs`(새) -- memory backend로 다듬기 = 기존 개정 경로의 성질 고정
- `crates/server/tests/wording_refinement_access.rs`(새) -- 관련/비관련/비구성원의 개정·공식화·읽기
- `crates/server/tests/topic_agreement_access.rs` -- 점검만(키 집합 무변경이어야 함)
- `e2e/wording-refinement.spec.ts`(새), `e2e/support.ts`(helper), `e2e/playwright.config.ts`(`existing` testMatch), `README.md`(S-08 절, spec 목록·수)
- 변경 없음(점검만): `crates/domain/src/agreement.rs`, `crates/application/src/services/{agreement.rs, official.rs}`, `crates/web/src/official.rs`, attention·알림·SSE·adapters·conformance

## Tasks & Acceptance

**Execution:**

- [x] `crates/web/src/wording_refinement.rs` -- 순수 함수와 컴포넌트 3개를 위 Always 문구·id 그대로 구현하고 `agreement.rs`에서 쓴다 -- 차이 판정·표시를 한 곳에 두어 S-08 변경 절과 편집기가 같은 규칙을 쓰고 5.6이 같은 편집기를 연다. 단위 테스트: `field_changes`(같음 → 빈 Vec; 한 글자·끝 공백·앞 공백·대소문자·`é`(U+00E9) vs `e\u{301}`·`\r\n` vs `\n` → 변경; 선택 필드 `""`·`"  "` vs `None` → 같음; `"  x"` vs `Some("x")` → 변경; `Some` → `""` → 변경; 순서 Wording·Conditions·Uncertainty), `premises_changed`(순서 포함 비교), `pending_statements`(statement 없는 관련 구성원만, `related_members` 순서), `refinement_failure`(Conflict 문구 → (안내, true), `not found`, 그 밖 서버 문구, 전송 실패·`Topic workbench unavailable` → 미확인); 렌더 테스트: 변경 절 — `earlier_versions` 비었으면 없음, 문구만 바뀐 v2 → li 1개 `data-field="wording"`과 `Before (v1): …`·`After (v2): …`, 조건 제거 → `After (v2): None stated`, 전제만 → `Premises changed`·`None linked`, 아무것도 안 바뀜 → `#wording-change-none`, 대기자 2명 → Review needed + li 2개, 대기자 0 → 해소 문구; 편집기 — 변경 없음·변경 두 상태 문구, 변경 목록 `After (refined)`, base 줄의 버전, 라벨 4개, 버튼 2개, 처리 중 `Submitting…`·`disabled`; 모두 `<article` 없음, 기본 상태에 `role="status"`·`role="alert"` 없음, UUID 정규식 0
- [x] `crates/web/src/agreement.rs` -- 미리보기·편집기·성공 줄·변경 절 연결과 상태 전이(열기·제출·성공·Conflict·Reload 재기준·Discard·공식화 성공 시 닫기) -- 기존 5.1 동작·문구는 새 prop 거짓일 때 바이트 동일. `officialization_tests`에 `refinement_changed: true` → `#officialize-blocked`만, 버튼·already-official 줄 없음; 비관련 + `true`여도 5.1 비관련 줄(편집기는 관련 구성원만 열 수 있으므로 방어적 규칙: `!viewer_related`가 먼저)
- [x] `crates/wire/src/agreement.rs` -- `deny_unknown_fields` 한 줄과 wire 테스트 -- 문구를 실은 공식화 요청이 조용히 무시되어 "내 문구가 공식화됐다"고 오해하는 경로를 닫는다(CLI 알 수 없는 플래그 무시 결함과 같은 부류)
- [x] `crates/domain/tests/officialization.rs` -- 관련 2명 Agree v1 → `decide_revise_decision`(문구 ref만 다른 v2) → evolve 뒤 `decide_officialize_decision(wording_version 1)` `Conflict`, `(2)` `NotConsensus`, `consensus` = `AgreementMissing`·`not_stated 2`; 공식 v1 → 개정 → 두 Agree v2 → `official_version 2`이고 `records[0]`(v1 ref·agreements) 그대로; 개정 이벤트 canonical 키 집합이 기존과 같음(표시 필드 없음) -- 사용자 결정의 도메인 근거 고정
- [x] `crates/application/tests/wording_refinement.rs` -- memory(`handle_agreement`·`officialize_decision`·`TopicAgreementService`·`OfficialContentService`): (a) 합의 v1 뒤 한 글자 다른 개정 → ledger 새 이벤트가 `DecisionRevised` 1개뿐·expected(topic + decision stream)·guard All이 1.10 그대로, S-08 읽기 `consensus` `NotConsensus/AgreementMissing`·`related_members[].statement` 모두 `None`·`earlier_versions[0]` = v1 본문 바이트·history에 v1 표명 2개 (b) v1 공식화 `Conflict`, v2 공식화 `Invalid(NotConsensus)`·공식 이벤트 0 (c) 공식 v1 → 개정 v2 → 공식 읽기 현재 = v1·`current_wording_version 2` → 두 Agree v2 → 공식화 → 현재 v2·과거 [v1] 본문 바이트 동일 (d) 정규화 없음 고정: 끝 공백·NFD 문구 개정이 그대로 저장되어 읽힘, 조건 `"   "` 개정 → `conditions None` (e) 같은 내용 개정(일반 경로)도 새 버전·표명 리셋(서버에 면제 없음) (f) 같은 command·같은 요청 재시도 → 첫 receipt replay·개정 1개, 같은 command·다른 문구 → `Conflict` (g) 5.4 전제: v1 전제 [P]에 현재 전제를 실은 개정 → v2 전제 [P] (h) attention: 문구만 바뀐 개정 전후 세 구성원 항목 종류 집합에 새 kind 없음, 조건 변경 개정은 기존 D5만
- [x] `crates/server/tests/wording_refinement_access.rs` -- 관련 A·관련 B·비관련 C·비구성원 D(5.1 `officialization_access.rs`와 같은 setup·`with_request_principal`): C의 `submit_agreement` ReviseDecision → `Only related members can propose wording or state on this decision.`·쓰기 0; D의 개정·공식화·읽기 == 무작위 사안 응답; B의 한 글자 개정 뒤 A·B·C `read_topic_agreement` JSON 키 집합이 개정 전과 같은 구조(새 키 없음), `decision.earlier_versions[0].wording` = v1 바이트, 응답의 UUID는 `topic_id`뿐; A의 v1 공식화 → Conflict 문구, v2 공식화 → NotConsensus 문구, 공식 읽기 `current == null`
- [x] e2e·README -- 아래 Verification의 spec 3개 시나리오, `e2e/support.ts` helper, config 등록, README(S-08 절에 다듬기 문단, spec 목록 항목, 수)

**Acceptance Criteria:**

- Given 두 관련 구성원이 합의한 v1, when 한 명이 미리보기에서 문구를 한 글자라도 바꾸면, then 그 미리보기에서는 공식화할 수 없고 개정 이유를 붙여 새 문구 버전으로만 제출되며, 제출 뒤 세 구성원의 S-08이 새로고침 없이 v1/v2 차이와 `Review needed`·미표명 관련 구성원을 보이고 합의는 두 사람이 v2에 다시 표명할 때까지 성립하지 않는다.
- Given 공식 버전 1이 있는 결정, when 미리보기 다듬기로 v2가 제출되고 전원이 다시 동의해 공식화하면, then 공식 버전 2가 현재이고 공식 버전 1과 v1 문구·v1 표명은 이전 기록으로 그대로 보인다.
- Given 바꾸지 않은 미리보기, when 관련 구성원이 공식화하면, then 5.1과 같은 요청·결과다.
- Given 문구 필드를 실은 공식화 요청, when 서버가 받으면, then 거부되고 아무것도 기록되지 않는다.
- Given 기존 golden·ledger·wire 바이트, when 테스트를 돌리면, then 모두 그대로이고(새 golden 0), 기존 e2e(`consensus`·`officialization`·`execution-records`·`premise-links`·`stale`·`attention-list`·`kf2-demo`)가 무변경 통과한다.
- Given PG·Turso compose, when 등록된 e2e 전체를 돌리면, then 모두 통과한다(5.1·5.3·5.4 반영 뒤 기준 34 spec, stack당 85 test).

## Implementation Notes

- 기본 결정 6개를 모두 유지했다. 본문은 저장될 바이트 그대로 비교하고 선택 필드의 공백뿐인 값만 없음으로 취급한다. 변경 절은 직전 문구 버전과 비교하며, 현재 관련 구성원 모두가 현재 문구에 어떤 입장이든 표명하면 `Review needed`를 해소한다. 동일 내용의 일반 개정은 계속 허용하고 새 attention 항목을 만들지 않았다.
- `wording_refinement` 모듈에 비교·전제 순서 비교·미표명자 계산·필드별 이전/새 표시·편집기·변경 절을 구현했다. `RefinementBase::from_decision`, `Refinement::start`, `Refinement::adopt(base, fields)`는 5.6이 같은 사람 검토·이유 입력·제출 경로를 쓰도록 crate 내부 계약으로 제공한다. 기준 본문 세 필드는 중복을 피하기 위해 `RefinementBase.snapshot: WordingSnapshot`으로 묶었다.
- S-08 미리보기의 `Refine wording`으로 시작하되 편집기는 미리보기 밖에 있다. 초안·기준·전제·재시도 요청의 소유자는 안정적으로 유지되는 `TopicAgreement`이고, `TextField`의 선택적 `onedit` 콜백으로 부모 초안에 입력값을 즉시 반영한다. 기존 `TextField` 호출과 HTML은 그대로다.
- 제출은 실제 코드의 기존 `submit_agreement` → `handle_agreement` 경로를 사용한다. 공개 `handle_agreement`는 여전히 7개 인자를 받고 내부에서 `AgreementCommandPorts`를 구성한다. 공식화 테스트는 실제 `OfficializationPorts`·`OfficializeDecisionRequest`를 사용했다. 새 서버 함수·명령·이벤트·저장소 변경은 없다.
- 5.4의 현재 전제 `claim_id` 목록을 기준에 표시 순서대로 보관하고 모든 다듬기 요청에 명시적으로 싣는다. 전제 편집은 추가하지 않았다. 공식화 wire에는 `deny_unknown_fields`만 추가하고 기존 4키 직렬화 바이트를 테스트로 고정했다.
- 결과 미확인 요청은 부모 제출 경로가 정확한 요청과 command id를 계속 보유한다. live 변경으로 미리보기가 사라져도 유지되며 Reload는 이를 초기화하지 않는다. 편집기 form 밖의 `Recover wording refinement`는 보유한 요청을 그대로 재전송한다. Conflict 뒤 명시적 Reload만 새 기준으로 재설정하며 초안은 보존한다. 성공 시 편집기를 닫고 성공 줄로 초점을 옮긴다.
- domain 4개, application 8개, server 접근 회귀 1개, wire 알 수 없는 키 거부 1개, web 비교·렌더·공식화 차단 회귀 및 Playwright 3개 시나리오를 추가했다. 브라우저 세 번째 시나리오는 서버가 처리한 응답을 `route.fetch()` 뒤 유실시키고 Reload 뒤 정확한 요청 replay로 개정이 1개뿐임을 확인한다.
- 공통 미리보기·합의 helper를 `e2e/support.ts`로 옮겨 기존 `officialization.spec.ts`도 같은 구현을 사용한다. 새 변경 절은 이미 읽은 데이터로 동기 렌더하므로 새 Loading 상태·서버 읽기·live 종류를 추가하지 않았다. README와 등록 수는 34 spec / existing 33 / stack당 85 test로 갱신했다.
- Rust 검증: workspace all-target check, domain officialization 17개, wire 83개, application agreement/attention/officialization/wording_refinement 74개, web server-feature 169개, server 접근 3개, workspace clippy `-D warnings`, wasm clippy `-D warnings`, fmt check가 통과했다. 최초 check의 테스트 transport 오류 생성자를 실제 `StreamError`로 바로잡았고, 새 spec 첫 실행(2개 통과·1개 실패)에서 Discard 뒤 아직 mount되지 않은 버튼으로 동기 focus를 시도하는 결함을 발견해 버튼 `onmounted`에서 복원하도록 수정했다. 수정 뒤 web 테스트·native/wasm clippy·fmt가 다시 통과했다.
- 최종 PG compose 검증: `wording-refinement.spec.ts --project=existing --reporter=list --repeat-each=3`가 9/9 통과했다(브라우저 실행 33.4초, 기동 포함 47.6초). 최종 이미지 build 뒤 각각 별도 Playwright 컨테이너 호출로 `consensus` 3/3, `officialization` 3/3, `premise-links` 3/3, `s07-reasons` 3/3, `ai-stale` 4/4, `private-revision` 1/1, `invariant-impact` 1/1, `topic-workbench` 1/1, `execution-records` 3/3, `attention-list` 3/3, `stale` 7/7, `kf2-demo` 1/1이 모두 통과했다. `stale.spec.ts` 인자가 `ai-stale.spec.ts`도 매칭하므로 그 호출의 7개 중 4개는 의도보다 넓게 재실행된 AI 회귀이며 실제 stale 3개도 통과했다.
- 로그는 `/tmp/ideapot-55-wording-20261102/`의 `check[-fixed].log`, `domain.log`, `wire.log`, `application.log`, `web.log`, `server.log`, `clippy.log`, `wasm-clippy.log`, `fmt-check.log`, `focus-fix-rust.log`, `final-web-rust.log`, `compose-build*.log`, `e2e-*.log`, `compose-down-*.log`에 보존했다. 최초 build 493.6초, focus 수정 build 496.3초, 최종 입력 동기화 포함 build 456.4초였고, 모든 build는 exit 0이었다. 최종 입력 동기화는 변경된 필드만 기존 String 용량을 재사용해 부모에 반영하며 web 단위 7개·native/wasm clippy·fmt 재검증도 통과했다.
- 저장 경로·golden은 수정하지 않아 conformance는 실행하지 않았다. implementer 규칙에 따라 workspace 전체 test와 PG·Turso 전체 85개 e2e는 실행하지 않았으며 orchestrator 전체 gate에 남긴다. PG targeted stack은 검증 후 `docker compose --profile e2e down -v`로 정리했다(다른 컨테이너가 쓰는 네트워크는 compose가 보존).
- 리뷰 수정: 전송 중이거나 결과 미확인인 다듬기는 4개 입력·일반 Submit·Discard를 하나의 disabled fieldset으로 잠근다. 정확한 요청을 재전송하는 복구 버튼은 fieldset과 form 밖에 유지한다. 지연 응답·응답 유실 중 입력이 바뀌어 성공 receipt 뒤 미제출 초안이 사라지는 경로를 없앴다. 렌더 테스트 1개를 더해 pending/unknown 4가지 조합과 복구 위치를 고정했고, 기존 세 번째 브라우저 시나리오에 지연 응답 동안 및 Reload 뒤의 입력/일반 Submit 비활성 검사를 넣었다.
- 리뷰 수정: Discard의 초점 복원은 현재 관련 여부·합의·유효한 미리보기 버전·공식화 pending/unknown까지 실제 Refine 버튼 표시 조건을 확인한다. 버튼이 다시 mount되지 않으면 deferred 플래그를 지우고 이미 존재하는 미리보기 opener로 즉시 복원한다. 두 번째 브라우저 시나리오에 변경 없는 편집기에서 공식화 응답 유실 → Discard → opener 초점 → 공식화 recovery를 추가했다.
- 리뷰 재검증 완료: fmt/check(PG·Turso all-target)/web server-feature 테스트 170개/wasm clippy/workspace clippy `-D warnings`가 exit 0(합계 41.2초). PG compose 이미지를 재빌드(exit 0, 418.0초)한 뒤 별도 호출로 `wording-refinement.spec.ts --repeat-each=2` 6/6(브라우저 23.5초), `officialization.spec.ts` 3/3(12.7초), `consensus.spec.ts` 3/3(7.9초)이 통과했다. 실행 전후 `down -v`로 정리했고 로그는 `/tmp/ideapot-55-wording-20261102/review/{rust,compose-build,e2e-wording-refinement,e2e-officialization,e2e-consensus,compose-down-before,compose-down-after}.log`에 있다.


## Plan Change Log

- 2026-11-02: 승인 후 5.2·5.4가 반영된 실제 API 이름과 전제 필드를 확인해 테스트·제출을 구현했다. 고정 `<intent-contract>`와 front matter 상태·baseline은 바꾸지 않았다.
- 2026-11-02: 결과 미확인 요청을 버리지 않는 추가 교훈에 따라 미확인 중에는 Discard도 비활성화하고, 편집기 form 밖에 정확한 요청 복구 버튼을 더했다. Reload는 Conflict에만 재기준하며 결과 미확인 요청은 보존한다.
- 2026-11-02: 기존 `TextField`를 그대로 재사용하면서 부모 초안에 즉시 입력을 반영하도록 기본 no-op인 선택적 `onedit` 콜백을 추가했다. 새 wire 키·영속성·golden·서버 판정 변경은 없다.
- 2026-11-02: 새 브라우저 회귀가 Discard focus 타이밍 결함을 잡아, 재등장하는 Refine 버튼의 mount 완료 시 초점을 복원하도록 고쳤다. 실제 Rust 변경을 브라우저 이미지에 반영해야 하므로 최초 단일 build 후 실패 수정용 이미지 재빌드가 필요했다.
- 2026-11-02 리뷰: pending/unknown 중 편집을 허용하지 않고 일반 제출을 막되 정확한 요청 recovery만 열어두도록 보강했다. Discard는 실제 Refine 버튼이 재등장할 때만 mount 후 복원을 기다리며, 그 외에는 opener로 돌아간다. frozen 계약 문구·서버·저장소는 변경하지 않았다.


## Review Triage Log

- [수정 완료 / medium] 전송·결과 미확인 중 입력 변경이 성공 시 소실됨: 기존 일반 개정 폼과 같은 disabled fieldset을 적용하고 recovery를 밖에 뒀다. 렌더 4상태 검사와 지연 응답/응답 유실 브라우저 회귀를 추가했다.
- [수정 완료 / low] 공식화 pending/unknown으로 Refine 버튼이 없는 상태에서 Discard 초점이 유실됨: 실제 표시 조건을 만족할 때만 deferred 복원하고 그렇지 않으면 플래그를 초기화하며 opener로 복원한다. 변경 없는 편집기 + 공식화 응답 유실 브라우저 회귀를 추가했다.


## Design Notes

- **서버를 바꾸지 않는 이유:** 사용자 결정의 세 요구는 이미 저장 구조가 보장한다. ① "바뀐 내용은 공식화로 바로 기록되지 않는다" — 공식화 명령에는 텍스트 입력이 없고 `decide_officialize_decision`이 현재 `DecisionVersion`의 ref를 복사 없이 기록한다(5.1 "공식 내용 = 합의된 ref 그대로"). 편집기에서 무엇을 쓰든 그것이 공식 기록이 되는 유일한 길은 개정으로 저장되어 현재 문구가 되고 전원이 다시 Agree하는 것이다. ② "새 문구 버전과 재표명" — `ReviseDecision`이 `wording_version + 1`을 만들고 `consensus`는 현재 문구 버전의 표명만 센다. ③ "이전 버전 기록" — `DecisionState.earlier_versions`, 표명 stream(불변), 공식 stream(추가 전용). 새 이벤트나 "다듬기 제출" 명령을 두면 개정과 같은 사실을 두 이름으로 기록하게 되고(5.6도 하나 더 늘림), 이벤트에 출처 표시를 넣으면 사용자가 금지한 "표현만" 구분의 씨앗이 된다. 그래서 다듬기 = 미리보기에서 시작하는 개정이다.
- **차이 판정 기준(결정 1의 근거):** "현재 버전과 다른가"를 화면이 정해야 하는 이유는 하나다 — 공식화 버튼을 보일지(같음) 막을지(다름). 판정 대상을 "개정하면 저장될 바이트"로 정하면 판정이 서버 결과와 정확히 일치한다: 같다고 본 초안은 개정해도 같은 바이트(그래서 제출을 막고 공식화로 안내), 다르다고 본 초안은 다른 바이트의 새 버전. 개정 경로가 하는 정규화는 "선택 필드가 공백뿐이면 없음"뿐이므로 그것만 반영한다. NFC를 적용하면 화면은 "같음"이라 하는데 제출 시 다른 바이트가 저장되는 불일치가 생기고, 공백·대소문자 무시는 사용자 결정("오탈자까지")과 충돌한다. 입력 전 편집기 값은 서버 문자열 그대로 signal에 있으므로 브라우저 textarea의 줄바꿈 정규화가 "건드리지 않은 초안"을 변경으로 만들지 않는다(UI·CLI 어디에서도 `\r`를 넣는 경로가 없음 — CLI에 결정 명령 없음).
- **S-08 변경 절을 클라이언트에서 계산하는 이유:** `TopicAgreementWire`가 이미 현재 문구와 `earlier_versions`(본문 포함, newest first), 관련 구성원별 현재 문구 최신 표명, 5.4 전제를 싣는다. 4.7 D5가 같은 데이터(`earlier_versions.first()`, `statement.is_some()`)로 조건 변경을 판정한다. 서버 필드를 더하면 S-08 JSON 키 집합(서버 테스트가 고정)과 attention 빈 literal이 흔들리고 얻는 것이 없다. 표시 형식은 필드별 이전/새 블록이다: 스크린리더가 순서대로 읽고 색에 의존하지 않으며, 한국어·영어 혼합 문장의 단어 경계 문제(형태소)가 없다. 단어 단위 강조는 이 결정의 "어떤 차이든 같은 무게" 원칙에 비해 얻는 것이 적다.
- **"Review needed"의 범위:** 이 표시는 문구 버전 교체에 대한 것이다. 사안 맥락 변경(재정렬·재표명)은 기존 "Not current" 절이, 전제 변경은 5.4 `decision-premise-status`가 따로 말한다. 그래서 대기자 = 현재 문구에 아직 아무 표명도 없는 관련 구성원(입장·사안 버전 무관)이다. Agree만 세면 Dissent한 사람도 "검토 안 함"으로 보이게 되고, 현재 사안 버전 표명만 세면 맥락 변경과 문구 변경을 한 줄에서 섞는다(결정 3).
- **편집기를 미리보기 밖에 두는 이유:** 미리보기는 사안 전진·문구 개정·합의 상실에서 즉시 무효화되어 unmount된다(1.10 규칙, 바꾸지 않음). 다듬기는 개정이라 합의를 요구하지 않으므로 합의 상실 뒤에도 제출할 수 있어야 하고, 사안·문구가 바뀌면 Conflict 뒤 사용자가 비교·재기준할 수 있어야 하며, 결과 미확인 재시도는 같은 요청을 다시 보내야 한다. 초안을 부모 signal에 두고 편집기를 미리보기 다음 자리에 그리면 이 셋이 모두 성립한다(5.1 리뷰 수정의 `OfficializationRecovery` 위치와 같은 판단). 시작점은 여전히 미리보기다(`Refine wording`은 미리보기 안에만 있다).
- **guard·경합(AD-2):** 다듬기 제출 = 기존 개정 batch(사안 stream + decision stream expected, `TopicSnapshotGuard` All). 미리보기 이후의 경합은 요청의 고정 `topic_version`·`wording_version`이 잡는다: 사안 전진·다른 개정은 `Conflict`, 미리보기 뒤의 새 표명은 이전 문구 표명이라 개정과 무관하다(개정이 그것들을 어차피 비현재로 만든다). 공식화와 다듬기가 동시에 오면 둘 다 decision stream·사안 귀속 guard를 쓰므로 한쪽만 commit된다: 공식화가 먼저면 개정은 guard `Conflict` 뒤 재기준해 다시 제출(공식 v1 + 새 v2), 개정이 먼저면 공식화는 `Conflict`. 어느 순서든 "바뀐 내용이 공식이 됨"은 없다. 새 guard·expected를 더하지 않는다(4.9 교훈).
- **멱등·replay(4.8·4.9 교훈 점검):** 같은 action이면 같은 command id라 결과 미확인 재제출은 replay로 첫 receipt를 받는다. 기존 `handle_agreement`는 사안 구성원 판정 뒤 replay하고 관련 판정은 그 뒤 도메인에서 한다 — 관련에서 해제된 사람이 자기 이전 command를 재시도하면 이미 commit된 자기 개정의 receipt(`target_id` = 결정 stream id, `cursor`)를 받는다. 새 정보 노출은 없고(이미 그 사람이 받은 값) 1.10부터의 동작이라 이 엔트리에서 바꾸지 않는다(남는 위험).
- **누가 무엇을 보나(존재·개수·타이밍 oracle 점검):** 변경 절의 본문은 모든 구성원이 이미 `Earlier wording versions`에서 보는 문구·조건·불확실성이고, 대기 목록은 관련 구성원 표의 `Not stated`와 같은 정보다. 비관련 구성원은 변경 절을 같게 보지만 편집기를 열 수 없다(버튼 없음, 직접 요청은 기존 거부). 편집기 초안은 제출 전 그 탭에만 있어 다른 구성원에게 "누가 다듬는 중"이 새지 않는다. 표명 이유(Holder)·정렬·AI 내용은 이 경로가 읽지 않는다. 비구성원은 기존 단일 snapshot 경로의 같은 `not found`.
- **exhaustive-match·변경 체크리스트:** 새 이벤트·원인·필드 없음 → domain canonical·golden(새 0, 기존 무변경)·event_wire·ledger_codec·PG/Turso topic_store·testkit `commit_memory` `belongs`(`_ =>` fallback 포함)·conformance·legacy identity·알림 결정·SSE 매핑 모두 **무변경이어야 한다**; 구현 중 이 중 하나를 고쳐야 하면 계획 이탈이므로 Plan Change Log에 적는다. wire 변경은 `OfficializeDecisionWire`의 serde 속성 하나(직렬화 바이트 불변).
- **e2e 주의(이전 리뷰 교훈):** 문구·대소문자·id를 컴포넌트와 1:1로 대조하고 버튼·필드는 exact 접근 이름으로 찾는다(`Refined wording` 등은 `getByLabel(…, { exact: true })` — `Choice`가 아니라 `TextField`라 exact 가능). 편집기는 `<details>` 밖이라 `form()` helper가 아니라 `decisionPanel(page).getByRole("region", { name: "Refine official wording", exact: true })`. 편집기에 입력한 문자열로 같은 page 전체 DOM·aria snapshot을 훑지 않는다(변경 블록은 `#wording-refinement-changes` li locator로만 단정). "없음" 단정(요청 0·버튼 0·alert 0)은 같은 화면의 양성 대조(필드 오류·성공 줄·`#officialize-blocked`) 뒤에. 요청 수는 `page.on("request")` 카운터로 세고, 응답 처리기는 `response.json().catch(() => null)`. 한 page에서 commit한 뒤 다른 page의 `Decision wording v2 · Topic v{t}` heading을 기다린 다음 그 page가 표명한다. CLI 사안 변경 뒤 `expectTopicVersionOf`. `article`을 새로 쓰지 않는다. 모든 page `page.setDefaultTimeout(15_000)`(support `signIn`). 기존 e2e의 `/^Decision wording v\d/` heading 탐색과 겹치지 않게 새 heading은 `Changes from …`·`Refine official wording`이다.
- **프라이버시 리뷰 체크리스트:** (1) 새 DOM·접근성 이름·오류에 UUID가 없는가(요청 본문의 기존 `command_id`·`topic_id`·5.4 전제 claim id 외) (2) 편집기 초안이 제출 전 서버·다른 탭·다른 구성원에게 가지 않는가 (3) 공식화 요청이 텍스트를 받지 않고, 알 수 없는 키를 거부하는가 (4) 비관련 구성원에게 편집기·제출 동작이 없고 직접 요청이 기존 문구로 거부되는가 (5) 변경 절·대기 목록이 S-08이 이미 보이는 정보만 쓰는가 (6) 표명 이유·정렬·AI 내용이 새 표시에 없는가 (7) 알림이 기존 `agreement`(내용 없음, 현재 구성원, replay 재판정) 그대로인가 (8) Conflict 안내가 원인 주체·종류를 말하지 않는가 (9) e2e 누출 검사가 자기 입력을 찾지 않는가. 사용자 텍스트 입력은 기존 개정 경로 그대로(여러 줄 문구라 제어문자 규칙 변경 없음; 프롬프트 삽입은 5.6의 조립 규칙 몫).
- **성능(PG advisory lock: projection 읽기마다 전역 lock):** 서버 읽기 추가 0(변경 절·대기 목록·편집기 판정은 이미 받은 S-08 payload에서 클라이언트 계산). 제출 = 기존 개정 명령(`topic_access` + `workbench_snapshot` 1회 + commit). 성공 뒤 S-08 재읽기 1회(기존 `oncommitted` 패턴과 같음)와 다른 구성원의 기존 `agreement` live 재읽기. 새 live 종류·debounce·항상 열린 화면의 요청 수 변화 없음. 차이 판정은 문자열 비교 3회(입력마다).
- **다른 엔트리와의 계약:** 5.4 — 다듬기 요청은 base의 전제를 **명시적으로** 싣는다(개정은 전체 집합, 생략하면 전제 없는 버전). 편집기는 전제를 바꾸지 않는다. 5.6 — AI 제안 채택은 `refinement`을 `Refinement::adopt(base, fields)`(base = 현재 결정, fields = 제안 문구·조건·불확실성, 이유 빈 값)로 열어 같은 편집기·같은 제출로 간다. 채택자가 이유를 직접 쓰고 제출하므로 개정 작성자 = 채택자(`DecisionRevised.revised_by` = 요청 principal). 미리보기를 열 필요가 없다(편집기는 미리보기 밖). 제안 텍스트의 AI 표지는 5.6이 편집기 위에 두며 개정 이벤트에는 남지 않는다. 5.8 — 재논의 닫힘의 "새 문구 제안·재표명·재공식화" 길이 이 편집기를 포함한다; 5.8이 재논의 상태 줄을 S-08에 더할 때 이 엔트리의 `#wording-change` 절은 그대로 두고 그 앞에 둔다. 5.12 — 아래 helper로 "미리보기 다듬기의 재검토" 단계를 잇는다. epic 7 — 공식 내용 읽기 무변경.
- **이 엔트리에 없는 것:** AI 명료화와 그 채택 UI(5.6), 재논의 상태(5.8), S-09(5.7), 실행(5.3·5.9), 참여 범위 이의(5.10), 편집기에서 전제 편집, 단어 단위 diff, 서버의 동일 내용 개정 거부, 문구·불확실성만 바뀐 경우의 attention 항목, 결정 문구 제어문자 규칙, `handle_agreement` replay 순서 정리, CLI 개정·공식화 명령.
- **남는 위험:** 같은 사람이 일반 "Revise wording" 폼으로 동일 내용 개정을 하면 내용이 같은 새 버전이 생겨 재표명이 필요하다(1.10·5.4 동작 유지, 변경 절이 `#wording-change-none`으로 말함). 문구·불확실성만 바뀐 개정은 attention 항목이 없어 S-08을 열어야 보인다(조건 변경은 D5). 탭을 닫으면 제출 전 초안은 사라진다(서버 저장 없음, 의도). 관련 해제 뒤 자기 이전 command 재시도가 receipt를 받는다(위 replay 절).

**열린 결정** (기본값으로 진행; 바꾸려면 구현 전 지시):

1. 차이 판정 기준 — 기본값: 개정이 저장할 값의 바이트 비교(정규화 없음, 선택 필드 공백뿐 = 없음만 반영). 대안: NFC 정규화 뒤 비교(그러면 서버 개정에도 NFC를 넣어야 판정과 저장이 일치).
2. 변경 절의 기준 버전 — 기본값: 직전 문구 버전 v{n-1}(D5와 같음). 대안: 현재 공식 기록의 문구 버전이 있으면 그것(여러 번 개정된 경우 "공식 내용 대비 무엇이 바뀌었나").
3. "Review needed" 해소 조건 — 기본값: 현재 관련 구성원 전원이 현재 문구에 어떤 입장이든 표명(사안 버전 무관). 대안: 현재 사안 버전의 표명만 / Agree만.
4. 동일 내용 개정 — 기본값: 편집기만 클라이언트에서 막고 서버 규칙은 그대로(일반 폼의 동일·전제만 개정 허용). 대안: 서버가 문구·조건·불확실성·전제가 모두 같은 개정을 새 오류로 거부(1.10 동작 변경, 기존 e2e 점검 필요).
5. attention — 기본값: 새 항목 없음(조건 변경은 기존 D5). 대안: 문구·불확실성 변경에도 관련 구성원 미표명자에게 D5와 같은 꼴의 새 항목.
6. 공식화 요청의 알 수 없는 키 — 기본값: `OfficializeDecisionWire`에 `deny_unknown_fields`(거부). 대안: 기존 serde 기본(무시)을 유지하고 테스트로 "무시되고 저장 ref만 기록"을 고정.

deferred-work 항목은 더하지 않는다(위 대안은 승인 대상이고 실제 미룸이 아니다).

## Verification

**Commands:** (`set -o pipefail`, run-owned 로그, `unset RUST_LOG`, `RUST_BACKTRACE=1`, 컨테이너에서 물려받은 `CARGO_TARGET_DIR`·`RUSTC_WRAPPER`·`SCCACHE_DIR`, cargo는 한 번에 하나)
- `cargo check --workspace --all-targets --features ideapot-adapters/pg,ideapot-adapters/turso` -- expected: exit 0
- `cargo fmt --check`; `cargo clippy --workspace --all-targets --features ideapot-adapters/pg,ideapot-adapters/turso -- -D warnings` -- expected: exit 0, 새 `#[allow(clippy::...)]` 0건
- `cargo test -p ideapot-domain --test officialization`; `cargo test -p ideapot-wire`; `cargo test -p ideapot-application --test wording_refinement --test officialization --test agreement --test attention`; `cargo test -p ideapot-web --features server`; `cargo test -p ideapot-server --features test-kit --test wording_refinement_access --test officialization_access --test topic_agreement_access` -- expected: exit 0
- `cargo test --workspace` -- expected: exit 0(새 golden 0, 기존 golden 무변경)
- `cargo clippy -p ideapot-web --features web --target wasm32-unknown-unknown -- -D warnings` -- expected: exit 0
- conformance -- 저장 경로 변경이 없어 이 엔트리 단독으로는 필요 없음; 전체 gate의 PG·Turso conformance는 그대로 통과해야 한다
- RustFS가 있는 PG·Turso compose e2e -- expected: 5.1·5.3·5.4 반영 뒤 기준 34 spec(`existing` 33 + `sharing-defaults` 1), stack당 85 test 전부 통과(현재 31·30·76 → 5.3 32·31·79 → 5.4 33·32·82 → 이 엔트리 새 spec 1개·test 3개; 앞 엔트리가 다른 수로 끝나면 그 수 +1 spec·+3 test). README의 spec 수·`existing` 수·목록을 그에 맞춘다. 새 `e2e/wording-refinement.spec.ts`(계정 `tracer_owner` 사안 소유자·관련, `tracer_observer` 관련, `tracer_consultant` 구성원·비관련; `TRACER_CONSULTANT_PASSWORD` 필요; 각 시나리오 자체 사안·`test.setTimeout(240_000)`; 사안 seed·합의까지의 공통 흐름·`state`·`openPreview`·`officialize`·`previewRegion`은 5.1/5.3/5.4가 `e2e/support.ts`에 이미 export했으면 그것을 쓰고, 아니면 `officialization.spec.ts`의 로컬 정의(`setup`·`agreeOnWording`·`state`·`previewOpener`·`previewRegion`·`openPreview`·`officialize`)를 support로 옮겨 export하고 그 spec은 import만 바꾼다(단정 무변경); 새 helper `refinementRegion(page)`, `openRefinement(page)`(열린 미리보기의 `Refine wording` 클릭 → 편집기 region focus 확인), `submitRefinement(page)`(`submit_agreement` 응답을 기다려 `{ payload, response }`), `wordingChange(page)`(= `#wording-change`); 공통 흐름 = 5.1과 같은 문구 `Officialize a bounded pilot {unique}`·조건 `Only reversible operations {unique}`·불확실성 `Pilot duration under review {unique}`, 두 관련 구성원 Agree):
  1. 오탈자 수준 변경·새 버전·재표명·재공식화: 관찰자 `openPreview` → `#refine-wording-help` 문구 → `openRefinement` → 세 필드 `toHaveValue`(문구·조건·불확실성 그대로), 이유 빈 값, `#wording-refinement-base` `Refining decision wording v1 at Topic v{t}. …`, `#wording-refinement-state` `No changes from decision wording v1. The preview can be officialized as it is.`, 미리보기 `Officialize decision` 보임(양성) → `Refined wording`을 `Officialise a bounded pilot {unique}`(한 글자)로 → state `Changed from decision wording v1: wording. This cannot be officialized directly.`, `#wording-refinement-changes > li[data-field="wording"]` 1개의 before/after 줄, `#officialize-blocked` 정확한 문구 → 그 뒤 `Officialize decision` 0 → 이유 없이 `Submit as new wording version` → 필드 `aria-invalid="true"`·설명 `Enter a reason for the new wording version.`와 alert(양성) 뒤 `submit_agreement` 요청 수 0 → 이유 `Fix the spelling {unique}` 입력·`submitRefinement` → 요청 `payload.request.action.ReviseDecision` 키 정확히 `conditions, reason, topic_version, uncertainty, wording, wording_version`(전제 없음이라 `premises` 키 없음), `wording_version 1`·`topic_version t`·문구 = 바꾼 값·조건/불확실성 = 원래 값, 응답 ok → `#wording-refinement-status` 정확한 문구·focus, 편집기·미리보기 region 0, 관찰자 패널 alert 0(성공 줄 확인 뒤) → 세 화면 heading `Decision wording v2 · Topic v{t}`, `#wording-review-status` Review needed 문구, `#wording-review-pending > li` 정렬 = `[tracer_observer, tracer_owner]`, `#wording-changes > li` 1개(`data-field="wording"`, `Before (v1): Officialize a bounded pilot {unique}`·`After (v2): Officialise a bounded pilot {unique}`), `Not consensus — of 2 related members: 2 not stated`, 미리보기 opener `aria-disabled="true"`; 컨설턴트 화면도 같은 변경 절(편집기 없음); `Earlier wording versions`의 `Decision wording v1 · Topic v{t}`와 `Statement history`의 `tracer_owner: Agree (v1)`; 공식 읽기 `current == null` → 소유자 v2 `Agree` → 대기 li `[tracer_observer]` → 관찰자 v2 `Agree` → `Every related member has stated on decision wording v2.`, 합의 v2 → 관찰자 `openPreview` → `Officialize decision`(요청 키 5.1과 같은 4개, `wording_version 2`) → `official_version 1`, 공식 뷰 `Decision wording v2 · Topic v{t}`와 바꾼 문구.
  2. 공식 버전 보존·조건만 변경·문구 주입 거부: 공통 흐름 → 관찰자 공식화(요청을 잡아 둔다, `official_version 1`) → 소유자 `openPreview` → `This wording is already official as official version 1 at Topic v{t}.`(양성) → `openRefinement` → `Refined conditions (optional)`에 원래 조건 뒤 ` Weekly check {unique}` 추가 → state `…: conditions. …`, `#officialize-blocked`가 already-official 줄 자리에 → 이유 입력·제출 → v2 → 컨설턴트 공식 뷰(새로고침 없음) `Official version 1 (current)`, 원래 조건 본문, `#official-wording-fact` `Decision wording v2 is being discussed in S-08. The official content is still decision wording v1.` → 세 S-08 `#wording-changes > li[data-field="conditions"]` 1개(before 원래·after 새 조건) → 두 사람 v2 `Agree`(다른 page의 v2 heading을 기다린 뒤) → 잡아 둔 공식화 요청을 `{ request: { ...captured.request, command_id: randomUUID(), topic_version: t, wording_version: 2, wording: "Injected official text {unique}" } }`로 관찰자 `replay` → 실패(`ok false`), 공식 읽기 `current.official_version == 1` → 관찰자 `openPreview` → `Officialize decision` → `official_version 2`(주입 요청이 아무것도 기록하지 않았음의 증거) → 세 공식 뷰 `Official version 2 (current)`·새 조건, `#official-version-1` 줄과 원래 조건, 공식 읽기 JSON 텍스트에 `Injected official text {unique}` 없음.
  3. 바이트 판정·버리기·맥락 변경 뒤 초안 유지와 재기준: setup에서 CLI로 Topic members 자료 `Fence {unique}` 등록 → 공통 흐름 → 컨설턴트 `openPreview` → `Only related members can officialize this decision.`(양성) 뒤 `Refine wording` 0 → 소유자 `openPreview` → `openRefinement` → `Refined wording` 끝에 공백 하나 추가 → `Changed from decision wording v1: wording. …`(끝 공백도 변경) → `Discard refinement` → region 0, focus `#refine-wording`, `Officialize decision` 다시 보임 → `openRefinement` → 필드가 원래 값(끝 공백 없음) → 문구 `Officialize a bounded two-team pilot {unique}`, 이유 입력 → CLI `ReviseMaterial`(fence v1→v2; 5.1 spec과 같은 action) → `expectTopicVersionOf`로 소유자 패널 Topic v{t+1} → 미리보기 무효화 alert `This preview is no longer valid: the topic context changed to Topic v{t+1}. …`(기존 문구) 보임, 편집기 region·입력 값 그대로 → 제출 → 요청 `topic_version t`, 응답 실패 → `#wording-refinement-error` Conflict 문구, 필드 값 그대로, 세 화면 heading 여전히 `Decision wording v1` → `Reload decision` → `#wording-refinement-base` `Refining decision wording v1 at Topic v{t+1}. …`, 오류 줄 0 → 제출 → 요청 `topic_version t+1`·새 command id → 성공 줄 → 세 화면 `Decision wording v2 · Topic v{t+1}`, `#wording-changes > li[data-field="wording"]`.
- `e2e/consensus.spec.ts`·`officialization.spec.ts`(helper 이동 시 import만)·`execution-records.spec.ts`·`premise-links.spec.ts`·`stale.spec.ts`·`attention-list.spec.ts`·`kf2-demo.spec.ts` -- expected: 무변경 통과(개정 뒤 S-08에 변경 절이 생기지만 새 heading은 `Decision wording v`로 시작하지 않고 before/after 본문은 라벨과 같은 `p`라 기존 exact 텍스트 탐색과 겹치지 않음)
- 라이선스 deny와 NOTICE diff -- expected: exit 0(새 의존성 없음)
- `git diff --stat <baseline> -- crates/domain/tests/golden/` -- expected: 변경·새 파일 0

**Manual checks (if no CLI):**
- 다듬기 제출의 commit batch를 테스트 출력으로 열어 이벤트가 `DecisionRevised` 하나이고 expected가 사안·decision stream, guard가 All인지(1.10과 같음) 확인한다.
- 개정이 없는 결정의 S-08 HTML이 이 엔트리 전과 같은지(새 줄 없음), 비관련 구성원의 미리보기 HTML이 5.1과 같은지 확인한다.

## Auto Run Result

- 결과: built. 2026-11-02.
- 게이트(전부 통과): fmt, clippy(+s3/extract), workspace_test 1378 passed, local_blob, s3_blob, extraction, pg_ignored, conformance(memory/PG/Turso), xtask_verify, wasm_build, wasm_clippy, license, e2e_pg 85 passed, e2e_turso 85 passed.
- e2e 첫 두 실행은 공유 호스트의 부하(load average 70~150, IO 압력 full avg10 최대 60%대; 다른 프로젝트 빌드)로 서로 무관한 spec 수십 개가 15 s timeout으로 실패했다(실패 spec이 실행마다 달랐고 Turso·PG가 번갈아 실패). 부하가 가라앉은 뒤(load 21, IO 0%) 같은 코드로 두 스택 전체 e2e를 다시 실행해 통과했다. 코드 변경 없음.
- 리뷰: gpt-6.1-sol 리뷰어 1회, medium 1건(제출·복구 중 편집 손실)·low 1건(Discard 포커스) 패치.
- 새 이벤트·golden·마이그레이션 없음(기존 revise 명령 재사용). 공식화 요청은 `deny_unknown_fields`.
