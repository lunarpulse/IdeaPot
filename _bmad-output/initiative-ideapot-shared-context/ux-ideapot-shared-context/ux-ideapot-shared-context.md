---
name: IdeaPot
title: "IdeaPot Shared Context — UX"
status: final
stage: final
created: 2026-10-12
updated: 2026-11-12
sources:
  - ../prd-ideapot-shared-context/prd-ideapot-shared-context.md
  - ../prd-ideapot-shared-context/addendum.md
  - ../brief-ideapot-shared-context/brief-ideapot-shared-context.md
  - ../brief-ideapot-shared-context/addendum.md
  - ../forge-ideapot-shared-context/decisions.md
---

[DESIGN.md](DESIGN.md): 시각적 기준 계약.
[EXPERIENCE.md](EXPERIENCE.md): 정보 구조·동작·상태·상호작용·접근성 계약.

노트북 문서 검토·회의 사용이 우선 용도다. U35/D29–D30으로 읽기 전용 간단보기와 기기 독립적인 명시적 전체작업 전환을 확정했다. 창 폭은 권한/모드 기준이 아니며 탐색/공식 콘텐츠 뷰와 작업 모드는 별개다. 최종 PRD는 제품 동작 기준, 브리프는 배경, 이후 UX 사용자 결정은 해당 보기 계약의 출처다. A-V1 시각 값·배치는 미검증 제안으로 유지한다.

두 계약의 전체 초안과 [PRD 입력 대응](reconcile-prd.md)·[PRD 부록 대응](reconcile-prd-addendum.md)·[브리프 대응](reconcile-brief.md)·[브리프 부록 대응](reconcile-brief-addendum.md)·[UX 방향 대응](reconcile-ux-direction.md)을 작성했다. 사용자 승인한 세 관점을 실제 Claude Opus 5.5와 GPT-6-Astra가 동일한 19개 출처 스냅샷으로 독립 검토했다. 원문 발견 50건은 [HTML 합성 보고서](validation-report.html)와 [심각도별 Markdown](validation-report.md)에 보존하며, [각 건의 부모 판정](review-evidence/adjudications.json)은 모델 의견과 분리했다. 원문 요구에 맞는 문서 보완을 적용했으나 수정본을 두 모델이 재검토한 것으로 표현하지 않는다.

[문서 계약 smoke](review-evidence/document-contract-smoke.json)는 19개 컴포넌트·12개 표면·5개 흐름·토큰 경로·링크/앵커를 확인했다. [보고서 smoke](review-evidence/report-smoke.json)는 8개 rubric 영역·4개 추가 리뷰·50건과 링크·응답 증거·HTTP 전달을 확인했다. Linux opener 부재와 browser broker/Chromium 시작 실패로 보고서의 스크린샷·상호작용은 검증하지 못했다. 이는 제품 UI·휴대폰 행동·사용성의 증거가 아니다. Fast path에서는 제품 시각 시안을 만들지 않았다.

**최종 UX 계약:** U35/D29–D30으로 A-M1을 해소했고, U36/D31로 S-01..S-12 모두 spine-only를 확정했다. [후속 결정](review-evidence/follow-up-decisions.json)은 원본 리뷰의 당시 미결 상태와 현재 상태를 구분한다. [구조 다음 문장 다듬기](review-evidence/editorial-polish.md)를 마쳤으며 두 계약을 `status: final`로 닫았다. 이는 계약의 최종화이지 시각 값·제품 UI·사용성의 검증 완료가 아니다. OQ-2/4/11의 운영 값은 책임자·해당 재검토 시점과 미확정 가드를 유지한다. 원본 리뷰는 이 사용자 결정 전의 불변 초안을 평가한 기록이며 수정본 모델 재검토가 아니다. 실제 응답·오류·입력·호출 프로토콜은 `review-evidence/`에 보존했다.

**U52/D47 보완(2026-10-14):** D46의 “일부 관점이 빠짐” 표시를 EXPERIENCE State Patterns와 Voice and Tone에 반영했다. S-02·S-03·S-04·S-08 정적 HTML 시안을 `mockups/`에 두고 두 spine에서 연결했으며 나머지 여덟 표면은 spine-only다. 시안은 참고 자료이고 계약이 우선한다. [보완 기록](review-evidence/supplement-u52.json)에 오프라인 점검과 headless Chromium 렌더 확인을 남겼다. 이는 사용성·접근성·실제 기기 검증이 아니다. 이 보완에는 리뷰 gate를 다시 실행하지 않았다.

**12.1 보완(2026-11-12, change-ux-conformance-pilot-first, D73–D76):** 사안 안의 탐색 구성(개요 + 작업 영역), 기본 보기 예산의 범위(보고만), 작업 모드의 시작값과 보존, "AI 작업 진행" 상태, 표면 코드·저장 용어를 피하는 Voice and Tone 행을 EXPERIENCE에, A-V1 검토 결과와 다크 모드 미노출을 DESIGN에 반영했다. S-01 시안을 더하고 S-02·S-03·S-04·S-08 시안을 새 구성으로 갱신했다. 선택지와 원탁(역할을 맡은 AI 관점이며 실제 이해관계자 의견이 아님)은 `.working/ux3-topic-navigation-options.md`, 시안 brief는 `.working/ux3-mockup-brief.md`에 있다. 시안은 한글 글꼴이 없는 headless Chromium에서 구조와 개수만 확인했으며 사용성·접근성 검증이 아니다. 리뷰 gate는 다시 실행하지 않았다.

**후속 경로:** 아키텍처 spine이 2026-10-14에 최종화되었다. 다음은 `bmad-spec`으로 PRD를 흡수하고 DESIGN·EXPERIENCE·아키텍처 spine을 companion으로 채택한 뒤 `bmad-ticket`으로 작업을 나눈다. 기존 legacy 계획을 새 제품 결정으로 자동 상속하지 않는다.
