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
5. 삭제와 검증 흐름이 파일럿 배포 프로필과 PG·Turso compose e2e로 확인되고 삭제 화면이 spec의 경험 게이트를 통과한다.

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
- Waits on epic-pilot-readiness because: OQ-7·UX-1 결정과 배포 프로필이 그 epic에서 정해진다 (2026-11-12).
- Waits on epic-experience-conformance because: 삭제 진행·미완료 화면은 문구 카탈로그·공용 컨트롤 위에 놓이고 경험 게이트를 통과해야 한다. 새 거절과 문장은 코드로 전달한다 (2026-11-12).
- Open question: 삭제가 백업 사본에 이르는 방식. epic-pilot-readiness 엔트리 3의 백업·복구 절차와 맞춘다. 이 epic의 인셉션 전.
- Open question: OQ-7 보존·실삭제 정책, UX-1 삭제 진행·미완료 화면. 이 epic의 인셉션 전.
- Note: Teams connector는 이월됐다. 재진입할 때 자기 스토리에서 삭제 추적을 더한다 (2026-11-12, D63).
- Decision: OQ-7은 요청 삭제로 정해졌다(D82). Done when 1의 "사용 중지되거나 제거"는 AD-4 개정(2026-11-12)에 따라 사용 차단 뒤 원문과 의존 파생 본문의 실제 제거 확인을 요구한다. 삭제 화면은 UX-1대로 이 epic의 수용 기준이다. 삭제는 복구용 기록(architecture 사본·백업 행)을 같은 AD-2 batch로 내보내고 그 내구 반영까지 완료에 포함하며 epic-pilot-readiness 3과 같은 codec을 쓴다.
- Assumption (2026-12-12): 이 epic에는 별도 Requirements 절·로컬 요구 ID가 없어 `covers`는 위 References의 AD-4·AD-12·D57·OQ-7·UX-1을 직접 가리킨다. 앞선 OQ-7·UX-1·백업 질문에는 D81·D82와 13.18의 복구 계약(복구용 기록·재생 게이트)을 적용한다.
- Assumption (2026-12-12): 첫 시연은 S-05 텍스트 한 건의 요청→즉시 차단→감사·복구 기록→진행 표시다. 실삭제를 시연하기 전에는 완료로 표시하지 않는다. 의존 대상 식별 뒤 connector·본문·blob을 나누고, 서명·검증은 삭제와 병행한다. 16.1의 실제 자료 투입은 마지막 통합 확인 전에는 열지 않는다.
- Assumption (2026-12-12): 버전 읽기와 업로드 예약(`crates/application/src/ports/persistence.rs`), key별 멱등 삭제(`crates/application/src/ports/blob_store.rs`), 버전 보관·잠금 bucket 거부(`crates/adapters/src/s3_blob.rs`)는 재사용한다. 만료 예약 회수나 현재 key의 읽기 실패만으로 참조된 첨부 전체의 실삭제를 증명하지 않는다. 삭제 conformance는 `deferred-work.md`의 AD-12 이월 범위다.
- Assumption (2026-12-12): 기존 canonical 체인과 저장 payload 검증(`crates/kernel/src/hashchain.rs`, `crates/adapters/src/ledger_codec.rs`, `crates/adapters/src/pg/ledger.rs`, `crates/adapters/src/turso/commit.rs`)을 대체하지 않는다. DB 밖 서명 기준점과 운영 검증 명령이 추가 범위다. 기존 ID 이전 전 진위나 마지막 서명 이후 이력까지 외부에서 보증한다고 말하지 않는다.
- Open question (8.1, 2026-12-12): 원문 등록자 외에 실삭제 요청을 허용할 역할이 있는가? 자료를 볼 수 있거나 접근 상실을 기록할 수 있다는 이유로 삭제 권한을 넓히지 않는다.
- Open question (8.2, 2026-12-12): 서명 키·신뢰 키의 담당자와 교체 방식, DB와 독립된 checkpoint 보관 위치·보존 기간, 발행·검증 주기를 파일럿에서 어떻게 정할 것인가? 복구용 기록의 cutoff는 서명된 ledger checkpoint를 대신하지 않는다.
- Note: 8.7이 쓰는 복구용 기록의 codec·replay fixture·게이트는 epic-pilot-readiness 13.18이 먼저 만든다(공유 철회·구성원 제거·범위 축소). 8.7은 거기에 삭제 효과를 더한다 (2026-12-13, 13.3 계획 승인에서 정함).
