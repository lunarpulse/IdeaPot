---
type: epic
title: "산출물 생성·갱신, 개념 온톨로지와 외부 에이전트 전달"
parent: initiative-ideapot-shared-context
covers: [CAP-26, CAP-27, CAP-28, CAP-29]
after: []
assignee: ""
risk: high
---

# 산출물 생성·갱신, 개념 온톨로지와 외부 에이전트 전달

## Description

팀이 고른 산출물(PRD·UX·아키텍처·에픽·스토리)을 맥락·합의·근거와 연결해 만들고 영향받은 부분만 갱신하며, 개념 온톨로지와 허용된 맥락을 외부 에이전트에 전달하게 한다.

## Outcome

팀이 선택한 산출물을 다음 작업에 쓰고 그 근거·가정을 설명하며, 외부 에이전트가 조건과 불확실성을 사실로 바꾸지 않은 맥락을 받는다. SM-2가 신호다.

## Done when

1. 선택한 산출물만 생성되고 사용한 맥락·합의·근거·조건·불확실성과 연결되며 초안과 공식 내용이 구분된다.
2. 새 근거·합의가 영향을 주면 영향받은 부분과 전후 차이만 재검토된다. 에픽 3이 남긴 불변 조건 변경의 산출물 영향 사실을 소비해 해당 산출물의 갱신 대상으로 삼는다.
3. 외부 전달 묶음에 목적·사안·맥락 버전·합의 상태·근거·조건·불확실성·허용 범위가 담기고, 전달 버전이 기록되며, 전달이 쓰기·실행 권한을 주지 않는다.
4. 같은 용어의 다른 해석이 유지되고 개념 정정의 영향을 찾을 수 있다.

## Boundaries

S-06 개념·관계와 S-10 산출물·전달이다. 외부 에이전트의 실행 환경은 범위 밖이다.

## References

- spec — _bmad-output/initiative-ideapot-shared-context/spec-ideapot-shared-context/spec-ideapot-shared-context.md, CAP-26–29
- design — _bmad-output/initiative-ideapot-shared-context/ux-ideapot-shared-context/EXPERIENCE.md, S-06·S-10·artifact-panel
- constraint — _bmad-output/initiative-ideapot-shared-context/architecture-ideapot-shared-context/architecture-ideapot-shared-context.md, AD-3·AD-5·AD-14

## Notes

- Waits on epic-officialization-and-impact because: 산출물은 공식 내용과 영향 재검토 흐름 위에 선다.
- Waits on epic-inputs-and-change because: 불변 조건 변경의 산출물 영향 사실을 소비한다.
- Open question: OQ-6 개념 온톨로지의 표현·엄밀성·외부 교환 형식. 첫 CAP-28/CAP-29 스토리 전.
