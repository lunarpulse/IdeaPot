---
type: epic
title: "공식화, 영향 공유·재논의와 부분 실행"
parent: initiative-ideapot-shared-context
covers: [CAP-22, CAP-23, CAP-24, I6, CAP-7, CAP-4]
after: []
assignee: ""
risk: high
status: done
---

# 공식화, 영향 공유·재논의와 부분 실행

## Description

관련 구성원이 동의한 결정을 공식 내용으로 만들고, 변경과 이의가 영향받은 사람에게만 재논의로 이어지며, 재논의 중 실행의 유지·제한·중단 판단이 기록되게 한다.

## Outcome

가정이 틀렸을 때 팀이 필요한 부분만 재합의하고, 어느 실행이 어떤 조건으로 유지·정지되는지 설명한다. SM-3이 신호다.

## Done when

1. 공식 내용 미리보기에서 문장 다듬기가 의미나 조건을 바꾸면 재검토 대상이 된다.
2. S-09에서 영향받은 판단·정렬·합의·사람과 이의의 상태·주체·이유가 보이고, 과거 합의와 새 합의가 구분된다.
3. 영향받은 실행의 유지·제한·중단이 판단 이유·주체·재검토 조건과 함께 기록되고, 되돌릴 수 없는 실행은 판단 전까지 정지한다.
4. 제외된 당사자의 이의로 참여 범위와 근거가 재검토된다.
5. KF-3 흐름의 e2e가 통과한다.

## Boundaries

S-08 공식화, S-09 영향·재논의, 부분 실행 기록이다. 고객 중계와 산출물 갱신은 각각 epic-client-relay와 epic-artifacts-and-handoff다. 근거 이의(CAP-6)는 epic-inputs-and-change다. 이 에픽의 이의는 참여 범위 이의(I6, OQ-11)다.

## References

- spec — _bmad-output/initiative-ideapot-shared-context/spec-ideapot-shared-context/spec-ideapot-shared-context.md, CAP-20·22·23·24
- design — _bmad-output/initiative-ideapot-shared-context/ux-ideapot-shared-context/EXPERIENCE.md, consensus-panel·impact-review·KF-3
- constraint — _bmad-output/initiative-ideapot-shared-context/architecture-ideapot-shared-context/architecture-ideapot-shared-context.md, AD-3·AD-6
- constraint — architecture, AD-2 부록(사안 범위 snapshot guard)·AD-8·AD-10·AD-15
- deferred-work — _bmad-output/initiative-ideapot-shared-context/deferred-work.md, 정렬·합의의 topic 전체 무효화, too_many_arguments 규약, dissent_items handle 매핑

## Notes

- Waits on epic-team-demo because: alignment·agreement 모듈과 S-08을 이어 쓴다.
- Waits on epic-inputs-and-change because: 입력 변경 원인 기록과 AI 파생물 stale 표시가 재논의의 원인이다.
- Waits on epic-backend-parity because: topic-scoped commit guard(AD-2 추가)를 쓴다.
- Open question: spec의 open-decisions.md OQ-2·OQ-11 행, CAP-4 범위 note와 '제품 오너' 정의를 아래 2026-11-01 Decision(제품 오너, 실행, OQ-2 공동 판단, OQ-11 참여 범위 이의)에 맞춰 bmad-spec으로 정정할지. 이 에픽의 판단 규칙은 그 Decision으로 정해졌다.
- Decision: CAP-7의 "전제가 바뀌면 의존하는 합의를 찾기" 잔여를 이 에픽이 소유한다. 회고 액션 13, 사용자 지시로 2026-10-24 기록.
- Waits on epic-facilitation-depth because: attention list(4.7)·방식 선택·조립·근거 기록 계약(4.1)·질문 한도 원자적 차감(4.4)·명령 묶음 규약(4.9)을 이어 쓴다 (인셉션 2026-11-01에서 발견).
- Source conflict: CAP-4 — spec 범위 note는 "공식 내용 읽기 자체는 epic-officialization-and-impact가 만든다" vs envelope·initiative tickets.toml의 epic 5 covers에 CAP-4가 없다.
- Decision: CAP-4의 공식 내용 읽기 잔여를 이 에픽이 소유해 covers에 더한다(엔트리 1). 에픽 1의 CAP-4(공식 내용 없음·비공식화 미리보기)는 그대로다 (spec 범위 note와 맞춤, 2026-11-01 인셉션).
- Source conflict: CAP-1·CAP-24·OQ-2·OQ-11 — spec·PRD·EXPERIENCE는 '제품 오너'를 판단 주체로 쓰지만 코드에는 제품 오너 역할이 없고 사안 소유자(TopicOpened.owner_id)와 CLI로 지정한 관련 구성원만 있다.
- Source conflict: architecture 교차 모듈 반응 표 — "합의 재논의·이의"를 agreement 행에 두지만 Capability Map은 FR-20 참여 범위를 topic에 둔다(참여 범위 이의의 소유 모듈이 둘로 읽힌다).
- Source conflict: AD-6 — "팀 합의"를 별도 이벤트 유형으로 두지만 코드는 합의를 읽을 때 순수 함수로 계산한다(이벤트 없음).
- Source conflict: KF-3 7단계(S-10 산출물 부분 갱신) — Done when 5는 "KF-3 흐름의 e2e"지만 Boundaries는 산출물 갱신을 epic-artifacts-and-handoff에 둔다.
- Decision: 제품 오너는 사안 소유자(owner_id)다. 공식화는 합의가 성립하면 관련 구성원 누구나 하고, 실행 유지·제한·중단 판단과 참여 범위 판단은 제품 오너와 해당 영향의 관련 구성원이 함께 한다 (Q1, 사용자 결정 2026-11-01).
- Decision: 실행은 팀이 등록하는 실행 항목 레코드다. 정지는 기록된 상태와 진행·완료 기록 거부이며 실행기 연동은 없다 (Q2, OQ-2 경계, 사용자 결정 2026-11-01).
- Decision: 실행 공동 판단은 필요한 판단자 전원이 같은 판단을 표명할 때만 성립하고 그 밖은 판단 대기다. 미분류 실행은 비가역으로 본다. 정지는 재논의가 열릴 때 시작하고 재개에도 같은 공동 판단이 필요하다 (Q3, OQ-2, 사용자 결정 2026-11-01).
- Decision: 참여 범위 이의는 제품 오너·이의 제기자·영향받은 관련 구성원이 모두 같은 판단일 때만 수용 또는 거절이고, 그 밖은 범위를 바꾸지 않은 채 미해결로 남는다. 수용은 같은 batch에서 관련 구성원을 추가한다 (Q4, OQ-11, 사용자 결정 2026-11-01).
- Decision: 사안당 결정 하나를 유지한다. 원인 있는 영향이 공식 내용에 닿으면 재논의가 자동으로 열리고 비가역 실행 정지가 시작된다. 사안 안 결정별 무효화 정밀도는 deferred-work에 둔다 (Q5, 사용자 결정 2026-11-01).
- Decision: 사람이 결정 문구 버전에 전제 주장을 연결하고, 전제 사슬과 그 인용 자료의 변경은 `PremiseChanged` 원인으로 사안 맥락을 전진시킨다. AI 추론 의존은 쓰지 않는다(AD-5) (Q6, CAP-7 잔여, 사용자 결정 2026-11-01).
- Decision: 미리보기에서 합의된 문구·조건·불확실성과 다른 차이는 모두 의미·조건 변경으로 보아 새 문구 버전과 재표명을 요구한다. '표현만 다듬음' 표시는 두지 않는다 (Q7, 엔트리 5의 unknown 해결, 사용자 결정 2026-11-01).
- Decision: AI 공식 표현 명료화 요청은 요청자의 비공개 세션 질문 한도에서 1을 차감하고, 제안은 요청자에게만 보인다 (Q8, 엔트리 6의 unknown 해결, 사용자 결정 2026-11-01).
- Decision: 참여 범위 이의는 topic 모듈(관련 구성원 추가와 같은 stream·batch), 재논의는 agreement 모듈이 소유한다 (2026-11-01 인셉션).
- Decision: 공식화 이벤트가 그 시점 합의(관련 구성원·동의 표명 id)를 기록해 AD-6의 팀 합의 기록 지점이 된다. 합의 자체는 계속 계산값이다 (2026-11-01 인셉션).
- Decision: tracer bullet은 엔트리 1(공식화 기록과 공식 뷰 읽기)이다. execution 모듈·S-09·AI 경로는 3·7·6에서 처음 생겨 tracer가 지나지 않는다 (2026-11-01 인셉션).
- Decision: 엔트리는 1→…→12 한 줄로 직렬화한다. 새 이벤트가 공유 hotspot(DomainEvent, event_wire, ledger_codec, PG/Turso topic_store, workbench_topic_of, access 알림 facts, Fold, wire, web routes, e2e support)을 함께 건드리기 때문이다 (2026-11-01 인셉션).
- Decision: 여는 정리(엔트리 2)로 명령 인자 묶음 규약을 통일하고 agreement wire에 구성원 id를 싣는다 (2026-11-01 인셉션).
- Decision: KF-3 e2e(엔트리 12)는 1–6·8단계와 3.13 산출물 영향 사실 표시까지다. 7단계(S-10 부분 갱신)는 epic 7 통합 e2e다 (Boundaries, 2026-11-01 인셉션).
- Decision: plan_checkpoint는 고위험 엔트리 1·3·4·7·8·9·10에 둔다 (2026-11-01 인셉션).
- Decision: 이 epic을 닫는다. 2026-12-22 종료 검사를 통과했다 (사용자 결정).
