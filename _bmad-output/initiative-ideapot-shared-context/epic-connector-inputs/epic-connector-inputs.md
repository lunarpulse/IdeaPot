---
type: epic
title: "외부 connector 입력: Git·Slack/Teams·온라인"
parent: initiative-ideapot-shared-context
covers: [I2]
after: []
assignee: ""
risk: high
---

# 외부 connector 입력: Git·Slack/Teams·온라인

## Description

구성원이 허용된 Git 문서·Slack/Teams 대화·온라인 자료를 출처·접근 경계와 함께 가져오고, 원본의 변경·철회·접근 상실이 에픽 3의 변경 추적으로 이어진다. 파일·오프라인 입력은 `epic-inputs-and-change`가 맡는다.

## Outcome

구성원이 외부 connector 자료를 출처와 접근 경계가 보이는 근거로 넣고, 원본이 바뀌거나 철회되거나 접근할 수 없게 되면 그 자료에 연결된 판단만 다시 검토한다.

## Requirements

- I2/CAP-2 (부분: connector 채널): Git(repo·경로·revision, 최신/검토 버전 구분, 권한 확대 금지), Slack/Teams(발화자·시각·대화 범위·현재 접근 경계, 메시지 속 합의 자동 승격 금지), 온라인(출처·제공자·수집 시각·버전)을 원본·기여자·버전과 연결한다 (EXPERIENCE S-05 :125-132, spec:28-30).

## Done when

1. Git 문서가 허용된 repo·경로·revision과 함께 등록되고 최신과 검토된 버전이 구분되며 repo 권한을 넓히지 않는다.
2. Slack/Teams 대화 범위가 발화자·시각·출처·현재 접근 경계와 함께 등록되고, 메시지 속 합의가 팀 합의로 자동 승격되지 않는다.
3. 온라인 자료가 출처·제공자·수집 시각(가능하면 버전)과 함께 등록된다.
4. connector 원본의 변경·철회·접근 상실이 에픽 3의 원인 기록과 재검토 표시로 이어진다.
5. connector별 접근 제약과 예산(OQ-5)이 versioned config로 적용되고 실패는 미확인으로 남으며, 흐름이 compose 배포 프로필 e2e로 통과한다.

## Boundaries

connector 인증·가져오기·동기화. Not: 파일·오프라인 입력(epic-inputs-and-change), 원문 삭제(epic-audit-and-deletion), 영향 재논의(epic-officialization-and-impact).

## References

- spec — _bmad-output/initiative-ideapot-shared-context/spec-ideapot-shared-context/spec-ideapot-shared-context.md, CAP-2·3
- design — _bmad-output/initiative-ideapot-shared-context/ux-ideapot-shared-context/EXPERIENCE.md, S-05 입력별 원본·출처 경로
- constraint — _bmad-output/initiative-ideapot-shared-context/architecture-ideapot-shared-context/architecture-ideapot-shared-context.md, AD-4·AD-7·AD-8·AD-12
- decisions — _bmad-output/initiative-ideapot-shared-context/spec-ideapot-shared-context/open-decisions.md, OQ-5·DF-3

## Notes

- Waits on epic-inputs-and-change because: 입력 채널·출처·미확인 모델과 변경 원인 기록을 이어 쓴다.
- Decision: 외부 connector 채널(Git 문서, Slack/Teams, 온라인)은 에픽 3(파일·오프라인 입력)에서 분리해 이 에픽이 맡는다 (사용자 결정, 2026-10-28).
- Open question: connector 자격 증명의 저장·회전을 누가 소유하고 누가 정하는지. 이 에픽 인셉션 전.
- Open question: OQ-5 connector별 접근·지원 제약과 크기·처리 시간 예산. 각 connector 스토리 승인 전.
- Note: 에픽 5(`epic-officialization-and-impact`)는 이 에픽을 after에 둘 필요가 없다. 변경 원인 기록은 에픽 3의 일반 기제이고 connector는 생산자만 추가한다.
