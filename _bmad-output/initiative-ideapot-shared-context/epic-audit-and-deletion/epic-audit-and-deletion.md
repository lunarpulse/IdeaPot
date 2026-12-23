---
type: epic
title: "원문 삭제 완료와 ledger 변조 탐지"
parent: initiative-ideapot-shared-context
covers: []
after: []
assignee: ""
risk: high
status: done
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

- Assumption (2026-12-19): 8.39에서 자동으로 더하는 관점은 빼고 요약할 수 있지만, 사용자가 고른 답변·자료는 요약의 대상이므로 조용히 빼지 않는다. 요약에는 반론을 직접 고르는 입력이 없다. 8.38의 선택 반론에 해당하는 것은 요청된 원자료에 의존하는 선택 답변이나 요청된 자료 자체이며, 이때는 기존 거절을 유지한다.

- Assumption (2026-12-18): 8.38은 개인 질문을 거절하는 대신 8.36처럼 이미 삭제 요청된 원자료의 변경 사건을 계보에 담는 관점만 제외한다. 숨은 원자료가 과거 답변의 출처라는 사실만으로 현재 주장의 계보에도 실린다고 보지 않는다. 공유 요약과 8.28의 호출 중 삭제 처리는 바꾸지 않는다.

- Assumption (2026-12-18): 8.36은 `approval_only` 사용만으로 결함을 단정하지 않는다. 입력에 실제로 쓰인 원자료가 기준이며, 출처가 없다는 것은 자료와 무관하다는 증거가 아니다. 삭제한 본문이 다시 외부로 나갈 위험이 높아 별도 회귀 확인으로 기존 개인 질문·공유 요약 시험(`cargo test -p ideapot-application --test deletion_dependents hidden_root`)도 유지한다.
- Assumption (2026-12-18): 8.37에서 연결은 기동 조건이 아니라 부재 증거의 조건이다. `docs/pilot-operations.md`의 “Connecting the blob store”는 새 설치의 명시적 연결과 기존 설치의 운영 중 연결 절차를 구분한다. 기존 파일럿은 다른 기동 조건이 맞으면 미연결 상태에서도 일반 요청을 처리하되, 파일 제거가 확인됐다고 알리지 않는다. 복구 미완료 상태에서 서비스를 열지 않는 기존 게이트는 그대로다.

- Assumption (2026-12-18): 8.35는 리허설이 이미 빌드하는 0019 이전 이미지의 마이그레이션 호환성 거절을 유지하되 이를 R1의 접수 능력 거절 증거로 세지 않는다. 기존 빌드·덤프 절차를 재사용해 접수 능력만 없는 호환 이미지 또는 0021 형식 덤프를 준비할 수 있으면 해당 사례를 추가한다. 별도 과거 릴리스 빌드 체계가 필요하면 추가하지 않고 이유와 실제 이미지로 확인하지 못한 경로를 남긴다.

- Decision: 8.24–8.34는 8.23까지 완료된 상태를 기준으로 한 개의 빌드가 표 순서로 진행한다 (2026-12-18). 같은 결함을 본 리뷰 ID는 한 시험으로 합치되 서로 다른 주장은 각각 입증한다. 새 정리·통합 티켓 대신 각 티켓이 해당 회귀를 소유한다. 본문 전달·표시(8.33)와 명령·권한·보낸 공유(8.34)를 나눠 한 번에 검증할 범위를 줄인다.
- Assumption (2026-12-18): 8.24의 `command_idempotency.result_bytes`와 8.26의 내보내기·초안 본문은 저장 위치가 다르다. `crates/application/src/services/ai_session.rs`의 질문·요약 영수증은 출력 참조로 전환한다. `delivery/commands.rs`의 `bundle_ref`와 `artifact_generated/commands.rs`의 초안 `ContentWrite`는 기존 본문 제거·읽기 확인을 사용하므로 영수증 변경을 기다리지 않는다(두 경로 모두 같은 services 디렉터리 기준).
- Assumption (2026-12-18): 8.27은 예약 TTL을 게시 종료 증거로 쓰지 않는다. 빌더가 영속적 쓰기 종료 상태 또는 삭제와 직렬화한 게시 중 하나를 고르고 재시작 때의 보장을 남긴다. 8.31은 어댑터 내부 파일·목록의 증거를 검증하며 예약 방식에 의존하지 않는다.
- Assumption (2026-12-18): 8.29는 별도의 미접수 카운터를 도입하지 않고, 쓰기를 멈춘 운영 DB에서 백업 전 `recovery-resolve`를 실행한다. 복구본에서 이 절차로 과거의 접수를 추측하지 않는다.
- Assumption (2026-12-18): 8.30의 최소 연결 정보는 원장의 영속 ID 하나와 저장소의 예약된 위치에 있는 같은 불투명 ID다. 로컬 디렉터리나 bucket/prefix 단위로 연결하고 경로명·URL 자체를 신원으로 쓰지 않는다. 명시적 초기화만 연결할 수 있고 기존 설치는 원 저장소임을 운영자가 확인한 뒤 연결한다. 상태 조회·진술·복구가 빈 저장소를 자동 등록하지 않는다. 표식은 첨부로 열거나 지우지 않는다.
- Note: high 항목의 독립 확인은 영수증 평문 잔존(8.24)은 확인 뒤 만든 논리 백업에서 두 표식 검색, 복구 시 오삭제(8.25)는 운영 복구 리허설에서 구형 이미지 거절 후 원문 보존 확인, 파생물 누락(8.26)은 확인 뒤 논리 백업에서 삭제 대상 본문 표식과 무관한 대조군 구분, 늦은 업로드(8.27)는 실제 RustFS의 최종 key별 부재 확인, 숨은 자료 전송(8.28)은 기존 공유 철회·모델 승인 철회 시험으로 한다.
- Note: 리뷰 ID의 원본은 작성 세션의 `local://seam2-findings.md`이며 빌드에 이 파일은 필요하지 않다. 8.24–8.34의 `verify`는 번호 순서의 수용 기준이다. 필터가 붙은 명령은 해당 이름을 포함하는 회귀 사례를 추가할 때 쓰며, 명령마다 대상 사례가 실제 실행된 수와 결과를 기록한다(0건·ignored만으로 통과하지 않는다). PG 사례는 전용 시험 DB에서, 브라우저 명령은 준비된 compose의 Playwright 서비스 안에서 실행한다.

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
- Decision: 8.12 종료 검토에서 이월한 두 결함을 이 epic에서 고친다 (2026-12-17). 완료된 정리(8.11)와 통합 검증(8.12)은 재개하지 않는다. 8.13은 독자별 응답을, 8.14는 커밋과 복구 재생을 다루므로 둘 사이에 선행 조건은 없다.
- Assumption (2026-12-17): 8.13에서 파생 출력의 공유 권한은 원문의 삭제 요청을 알 권한이 아니다. 원문을 볼 수 없는 수신자에게도 구체적 사유를 알리는 대신, 공유 항목은 남기되 본문은 가리고 다른 이용 불가 출력과 같은 안내만 보낸다. 관리자 여부는 클라이언트의 역할 표시가 아닌 서버에 저장된 권한으로 확인한다.
- Note: 8.13은 삭제 요청 사실이 권한 밖으로 드러날 위험이 커서 high다. `e2e/deletion-dependents.spec.ts`에서 비인가 독자에게 삭제 사유를 기대하는 단언을 교체한다. 별도 회귀 확인: `e2e/material-deletion.spec.ts`에서 일반 독자에게 원문 삭제 진행 행이 보이지 않는지 확인한다.
- Assumption (2026-12-17): 8.14는 외부 복구 기록 쓰기를 원장과 하나의 물리적 트랜잭션으로 묶는 대신, 원래 AD-2 커밋의 성공을 복구 시 입증한 경우에만 삭제를 재생한다. 요청 전 백업의 원장에 이벤트가 없다는 사실은 미접수의 증거가 아니며, 재생이 새로 만든 이벤트도 원래 커밋의 증거가 아니다. 접수 여부가 불명확하면 지우지도 복구본을 열지도 않는다.
- Note: 8.14는 한 번 지운 본문을 복구할 수 없어 high다. 별도 회귀 확인: 13.18의 공유 철회·구성원 제거·범위 축소 재생 사례에서 복구 후에도 기존 접근 제한이 유지되는지 확인한다.
- Decision: 8.4–8.14의 이월분은 완료된 티켓을 다시 열지 않고 8.15–8.21로 만든다 (2026-12-17). 8.14의 복구 계약을 기준으로 삼고, 8.17은 8.16의 key별 확인을 쓴다. 마지막 8.21은 새 작업 전체를 기다리되 이미 완료한 8.13의 독자별 사유 정책은 바꾸지 않아 별도 선행으로 두지 않는다. 운영자 리허설과 제품이 확인할 수 없는 외부 사본은 별도 티켓으로 만들지 않는다.
- Assumption (2026-12-17): 8.15는 경고만 하고 백업하는 대신 기본 거부한다. 일회성 백업 옵션은 정상적으로 읽은 `unproven>0`만 허용한다. 검사 실패·기록 손상이나 복구 게이트를 우회하지 않는다.
- Note: 8.15의 `scripts/pilot-backup.sh --self-test`에서 명시적 예외도 확인하고 `docs/pilot-operations.md`의 백업 절차에 반영한다. CLI 바이너리로 `recovery-check --with-db`의 `ok` 줄과 미입증 수, `--require-applied`의 16, `recovery-apply`의 17과 무기록, `recovery-resolve`의 미해결 16과 해결 뒤 `ok` 줄·미입증 0을 확인한다. 결과 쓰기를 멈춘 상태에서 `recording_commit`은 기다리고 `recording_commit_over`는 반환하는지 시간 지연 없이 구별한다.
- Assumption (2026-12-17): 8.16은 bucket 점검을 대체하지 않고 key별 확인을 더한다. 현재 객체 읽기 실패만으로는 완료하지 않는다. 목록의 모든 페이지를 확인하며 증거가 부족하면 기존 미확인 사유를 먼저 쓴다. 기존 사유로 표현할 수 없을 때만 새 사유를 둔다. 메모리·로컬 저장소의 동작은 바꾸지 않는다.
- Note: 8.16은 남은 첨부를 지웠다고 잘못 알릴 위험이 커서 high다. 별도 확인: 운영자가 라이브 RustFS에서 `crates/adapters/tests/s3_blob_store.rs`의 무시된 시험을 실행해 잔존 버전이 있는 대조군과 빈 key의 판정이 다른지 확인한다.
- Assumption (2026-12-17): 8.17은 예약을 원장에 커밋된 개정처럼 취급하거나 만료만 기다리지 않는다. 예약을 해당 개정 대상과 구분해 연결하고, 요청 뒤에는 늦은 쓰기까지 끝나야 예약 key의 부재를 확정한다. 같은 사람·토픽이라는 이유로 다른 업로드를 지우지 않는다. 응용·conformance 시험은 경합 차단이나 예약 key 확인을 제거하면 실패해야 한다.
- Assumption (2026-12-17): 8.18은 사람의 영수증을 새로 쓰는 대신 복구가 재생한 기존 요청에서 결과를 읽는다. 영수증을 못 읽은 모든 오류를 성공으로 바꾸지 않는다. 8.1의 등록자·관리자 권한은 그대로다.
- Assumption (2026-12-17): 8.19는 주기 재시도나 토픽을 떠난 요청자를 위한 권한 예외를 만들지 않는다. 제거 실패는 다음 판정에 남기며, 단계조차 읽을 수 없으면 성공한 요청에 추측한 단계를 붙이지 않고 조회 불가를 닫힌 코드로 구분한다. `e2e/deletion-audit-flow.spec.ts`에서 자동 제거 전 상태가 필요한 거절 사례는 실제 미제거 상태로 검증한다.
- Note: 8.20의 화면 기준은 `_bmad-output/initiative-ideapot-shared-context/ux-ideapot-shared-context/EXPERIENCE.md`의 S-05다. 목록 갱신과 달리 완료로 버튼이 사라질 때에는 기존대로 결과 문장으로 초점을 옮긴다.
- Assumption (2026-12-17): 8.21은 무조건 공통화하지 않는다. PG·Turso 본문 조회와 커밋 경계 검사는 동작이 같고 conformance가 보장하는 부분만 합친다. 그 밖의 중복은 8.11에서 지정한 것만 정리한다.
- Note: 8.21은 `open_with_request`의 요청·토픽 일치와 `read_workbench_material_state_reflected`에서 `material_target`의 사용자·토픽·자료 순서를 서로 다른 ID로 검사한다. `DeletionRemoteOriginalBefore`와 `DeletionRemoteOriginalRow`를 합치고 `example_index`를 다시 매긴다. 삭제 e2e의 공통 상수를 공유하고 호출되지 않는 `read_workbench_material_reflected`만 제거한다.
- Decision: 8.22와 8.23은 완료된 정리(8.21) 뒤에 추가하는 독립적인 회귀 시험이다. 두 시험은 제품 정책을 바꾸지 않으므로 위험은 낮다. 정리 티켓을 다시 열거나 추가하지 않는다 (2026-12-18).
- Assumption (2026-12-18): 8.22는 별도 CI 작업이나 실환경 백업 대신 `xtask/src/main.rs`의 기존 셸 검사 방식으로 `scripts/pilot-backup.sh --self-test`를 실행한다. 자체 시험은 가짜 docker의 고정 응답을 사용한다. `.github/workflows/determinism.yml`의 `positive-controls`가 이미 `cargo xtask verify`를 실행하므로 워크플로는 바꾸지 않는다.
- Assumption (2026-12-18): 8.23은 `crates/cli/tests/workbench_deletion_removal.rs`의 Turso 원장과 `crates/cli/tests/support/mod.rs`의 루프백 S3를 사용한다. 파일 자료를 등록하고 요청 프로세스가 보는 저장소에서 첨부의 부재 확인을 막는다. 빈 디렉터리로 바꾸기만 하면 그 프로세스는 첨부가 없다고 판단하므로 `removing`의 증거가 아니다. `unreadable`은 요청 커밋을 허용한 뒤 제거·판정 호출의 응답을 보류해 재현한다. 운영용 플래그나 환경 변수 대신 시험 바이너리에만 적용되는 시간 단축이 가능할 때만 사용하고, 그렇지 않으면 공유 제한 `REMOVAL_PASS_LIMIT`의 20초를 그대로 쓴다.
- Decision: 이 epic을 닫는다. 2026-12-23 종료 재검사 뒤 사용자 결정. 남는 waiver·deferral: Turso(개발 backend)에서만 다른 프로세스의 삭제·공유 중지가 전송 직전 창에 들어오면 배제되지 않음(PostgreSQL은 배제; deferred-work).
