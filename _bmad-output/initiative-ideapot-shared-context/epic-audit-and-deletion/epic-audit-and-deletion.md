---
type: epic
title: "원문 삭제 완료와 ledger 변조 탐지"
parent: initiative-ideapot-shared-context
covers: []
after: []
assignee: ""
risk: high
---

# 원문 삭제 완료와 ledger 변조 탐지

## Description

원문 삭제가 의존 파생물·인덱스·캐시·첨부 blob까지 확인된 뒤에만 완료로 보이게 하고, ledger 변조를 stream별 hash chain과 DB 밖의 서명된 checkpoint로 탐지하게 한다.

## Outcome

실제 팀 자료를 넣기 전에, 삭제를 요청한 구성원이 삭제 상태를 정확히 보고 운영자가 ledger 변조 여부를 확인한다.

## Done when

1. 원문 삭제 시 의존 파생물·인덱스·캐시·blob의 모든 객체 버전이 사용 중지되거나 제거되고, 그렇지 못하면 삭제 미완료로 남는다.
2. 삭제 진행·미완료 상태가 화면에 보인다(UX-1 결정 후).
3. stream별 hash chain과 서명된 checkpoint가 두 backend에서 같은 해시로 기록된다.
4. 변조된 이벤트를 검증 명령이 찾아낸다.

## Boundaries

`source` 삭제 흐름, `CommitPort` 구현 안의 hash chain, 검증 명령이다. 보존 기간 정책은 OQ-7 결정을 따른다.

## References

- constraint — _bmad-output/initiative-ideapot-shared-context/architecture-ideapot-shared-context/architecture-ideapot-shared-context.md, AD-4·AD-12와 Deferred "원문 삭제 후 파생 본문 처리"·"ledger 변조 탐지"
- spec — _bmad-output/initiative-ideapot-shared-context/spec-ideapot-shared-context/open-decisions.md, OQ-7·UX-1
- decisions — _bmad-output/initiative-ideapot-shared-context/forge-ideapot-shared-context/decisions.md, D57

## Notes

- Waits on epic-inputs-and-change because: RustFS `BlobStorePort` adapter와 모든 파일·오프라인 입력의 의존 파생물 추적이 있어야 삭제를 끝까지 확인한다.
- Waits on epic-connector-inputs because: connector 입력의 의존 파생물 추적이 있어야 삭제를 끝까지 확인한다.
- Waits on epic-backend-parity because: 두 backend가 같은 해시를 내는지 확인하려면 Turso adapter가 필요하다.
- Open question: OQ-7 보존·실삭제 정책, UX-1 삭제 진행·미완료 화면. 이 epic의 인셉션 전.
