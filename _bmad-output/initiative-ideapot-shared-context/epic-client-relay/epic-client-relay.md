---
type: epic
title: "고객 의도 확인과 결과 검토 중계"
parent: initiative-ideapot-shared-context
covers: [CAP-25]
after: []
assignee: ""
risk: medium
status: done
---

# 고객 의도 확인과 결과 검토 중계

## Description

컨설턴트가 고객에게 확인할 질문과 고객의 답·의견을 공유 맥락에 연결하고, 결과 검토를 중계하되 고객 진술·팀 해석·고객 수용을 섞지 않게 한다.

## Outcome

팀이 고객이 무엇을 요구했다고 이해했는지와 무엇이 아직 미확인인지 설명한다. SM-2가 신호다.

## Done when

1. S-11에서 질문·고객 답·고객 의견·팀 해석이 출처와 함께 구분된다.
2. 고객 답이 기존 맥락을 바꾸면 영향 재검토로 이어진다.
3. 고객 무응답이 합의나 수용으로 추정되지 않고, 팀 합의가 고객 수용으로 표시되지 않는다.
4. KF-1의 중계 단계 e2e가 통과한다.

## Boundaries

S-11 고객 중계다. 고객의 상시 참여나 고객용 화면은 만들지 않는다.

## References

- spec — _bmad-output/initiative-ideapot-shared-context/spec-ideapot-shared-context/spec-ideapot-shared-context.md, CAP-25
- design — _bmad-output/initiative-ideapot-shared-context/ux-ideapot-shared-context/EXPERIENCE.md, S-11·KF-1
- constraint — _bmad-output/initiative-ideapot-shared-context/architecture-ideapot-shared-context/architecture-ideapot-shared-context.md, AD-6·AD-7
- constraint — architecture, AD-2 부록(사안 범위 snapshot guard)·AD-5·AD-8·AD-15, Capability Map의 `client_relay` 행과 교차 모듈 반응 표
- precedent — _bmad-output/initiative-ideapot-shared-context/epic-officialization-and-impact/tickets.toml, 5.4 원인 어휘 확장·5.8 `reconsideration::react`·5.10 원인 있는 사안 전진
- deferred-work — _bmad-output/initiative-ideapot-shared-context/deferred-work.md, 네 topic 명령 `*Ports` struct 통합

## Notes

- Waits on epic-officialization-and-impact because: 고객 답의 영향은 같은 재검토 흐름을 쓴다.
- Decision: OQ-8 고객 중계의 표현·공개 범위·최종 수용 방식과 기록 주체·맥락 변경 판정·진술 정정·결과 검토 중계 내용·팀 해석 소유(인셉션 결정 브리프 D1–D8)는 모두 권장 기본안으로 사용자가 승인했다(사용자 승인 2026-11-04). 실제 고객 자료를 반영하기 전에 표현을 다시 확인한다.
- Waits on epic-facilitation-depth because: attention list와 주장 재검토 판정 `claim_review_need`(4.7)를 이어 쓴다 (인셉션 2026-11-04에서 발견).
- Source conflict: architecture 교차 모듈 반응 표 — "고객 답변(`client_relay`) → 영향 주장·합의 재검토(`claim`, `agreement`)" vs 코드: 원인 있는 변경은 topic `TopicContextAdvanced`(cause)와 agreement 공식 stream의 `reconsideration::react`로 반응하고, 주장 재검토 표시는 claim 이벤트가 아니라 읽기 계산(`TopicWorkbenchWire::claim_review_need`)이다.
- Source conflict: EXPERIENCE KF-1 9단계 — "필요하면 S-04 미리보기에서 고객/외부 대상에 허용된 내용만 선택" vs 코드: `sharing`(S-04)은 사안 구성원 대상 공유만 있고 외부 수신자가 없다(외부 전달은 epic-artifacts-and-handoff의 `delivery`).
- Source conflict: CAP-25·KF-1 — spec·EXPERIENCE는 '컨설턴트'를 행위자로 쓰지만 코드에는 컨설턴트 역할이 없고 사안 소유자(`TopicOpened.owner_id`)·관련 구성원·구성원만 있다.
- Open question: S-11은 EXPERIENCE 표면 표·KF-1에만 있고 DESIGN.md 항목과 mockups/의 시안이 없다. 엔트리 1은 S-09(`Route::ImpactReview`) 표면 규약을 따른다(사용자 승인 2026-11-04).
- Decision: 고객은 로그인하지 않는다. 구성원이 고객이 말한 것을 기록하며, 고객 진술·팀 해석·고객 수용은 출처가 있는 서로 다른 기록 종류로 섞이지 않는다. 무응답과 팀 합의는 수용이 아니다 (Boundaries·OQ-8 경계, 2026-11-04 인셉션).
- Decision: 새 `client_relay` 도메인 모듈이 질문·고객 진술·중계·고객 수용을 사안당 하나인 stream에 소유하고, 팀 해석은 claim 모듈 주장이 고객 진술을 인용한다 (D8, 기본안, 사용자 승인 대기, 2026-11-04 인셉션).
- Decision: tracer bullet은 엔트리 1(질문 보관 → 고객 답 기록 → S-11 구분 표시)이다. 원인·재논의 경로는 3, 결과 검토 중계와 수용은 7·8에서 처음 생겨 tracer가 지나지 않는다 (사용자 승인 2026-11-04).
- Decision: 엔트리는 1→…→11 한 줄로 직렬화한다. 새 이벤트와 원인이 공유 hotspot(`DomainEvent`, `event_wire`, `ledger_codec`, PG/Turso `topic_store`, `workbench_topic_of`, `commit_memory` `belongs`, access 알림 facts, `context_reason`, `impact.rs`, web routes, e2e support)을 함께 건드리기 때문이다 (사용자 승인 2026-11-04).
- Decision: 여는 정리(엔트리 2)로 에픽 5가 미룬 topic 명령 `*Ports` 통합을 처리한다 (사용자 승인 2026-11-04).
- Decision: KF-1 e2e(엔트리 11)는 2·5·9·10단계의 중계 부분까지다. S-10 산출물 생성·외부 맥락 전달은 epic-artifacts-and-handoff다 (Boundaries, 2026-11-04 인셉션).
- Decision: plan_checkpoint는 고위험·설계 엔트리 1·3·4·5·7·8에 둔다 (사용자 승인 2026-11-04).
- Decision: 이 epic을 닫는다. 2026-12-23 종료 재검사 뒤 사용자 결정. 남는 waiver·deferral: 고객 진술의 AI 사용, 외부 수신자 미리보기(deferred-work).
