---
type: epic
title: "모든 입력 채널, 변경 추적과 이의"
parent: initiative-ideapot-shared-context
covers: [I2, CAP-3, I8, CAP-6, CAP-15]
after: []
assignee: ""
risk: high
---

# 모든 입력 채널, 변경 추적과 이의

## Description

MD 외의 모든 입력 채널을 출처와 함께 공유 맥락에 넣고, 입력의 변경·철회·접근 상실과 근거 이의가 연결된 판단의 재검토로 이어지게 한다. 큰 첨부는 사용자 네트워크의 RustFS에 둔다.

## Outcome

구성원이 실제 자료를 어떤 채널로 넣든 출처와 변경 이력을 보고, 바뀐 근거에 연결된 판단만 다시 검토한다.

## Done when

1. Git 문서, PDF·DOCX, 이미지, Slack·Teams, 온라인, 오프라인 입력이 원본·기여자·버전과 함께 등록되고, 읽기 실패는 미확인으로 남는다.
2. 원본의 수정·철회·접근 상실이 이전 상태와 구분되고, 의존 주장·이해 정렬·합의에 재검토가 표시된다.
3. 근거 이의가 기록되고, 검증된 반론은 정정과 변경 영향 알림으로 이어진다.
4. 불변 조건 변경이 관련 합의·산출물의 영향으로 이어진다.
5. 큰 첨부가 RustFS `BlobStorePort`로 저장되고 첨부 수명 suite가 S3 구현에서 통과한다.

## Boundaries

S-05 입력·근거, S-06 관계의 변경 표시, 근거 이의다. 영향 재논의 화면(S-09)과 부분 실행은 epic-officialization-and-impact, 원문 삭제는 epic-audit-and-deletion이다.

## References

- spec — _bmad-output/initiative-ideapot-shared-context/spec-ideapot-shared-context/spec-ideapot-shared-context.md, CAP-1·2·3·6
- design — _bmad-output/initiative-ideapot-shared-context/ux-ideapot-shared-context/EXPERIENCE.md, S-05 입력별 원본·출처 경로
- constraint — _bmad-output/initiative-ideapot-shared-context/architecture-ideapot-shared-context/architecture-ideapot-shared-context.md, AD-4·AD-7·AD-12

## Notes

- Waits on epic-team-demo because: source·claim 모듈과 `ContentStorePort` 계약을 이어 쓴다.
- Open question: OQ-5 입력별 접근·지원 제약과 크기·처리 시간 예산. 각 입력 스토리 승인 전.
- Open question: DF-8 사용자 네트워크 RustFS의 endpoint와 버전. RustFS adapter 스토리 전.
- Decision: CAP-15의 기본값 점검·관리 잔여(첫 마일스톤은 비공개 기본 강제만 구현)를 이 에픽이 소유한다. 회고 액션 12, 사용자 지시로 2026-10-24 기록.
