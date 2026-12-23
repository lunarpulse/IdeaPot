---
title: '오프라인·직접 기록의 수정과 원본 첨부'
type: 'feature'
ticket: '17'
created: '2026-12-22'
status: done
risk: 'high'
---

## Intent

CAP-2: 직접 기록(`Record`)과 기록자 설명(`Explanation`)을 같은 ID의 새 버전으로 고치고, 수정 버전에 원본(스캔·사진·PDF 등)을 붙인다. 이전 버전과 출처는 그대로 읽힌다. 사용자 결정(2026-12-22): '기록 없음'(`Missing`) 표시는 직접 기록으로 전환하지 않고 수정 대상이 아니다. 별도 이력으로 남는다.

## Invariant

- 기존 `ReviseMaterial` 경로를 그대로 쓴다(휴먼 확인 → 입력 검증 → 스냅샷·권한 → 멱등 재생 → `source::decide_revise_material` → CommitPort). 병렬 수명주기를 만들지 않는다. 이벤트·마이그레이션 변경 없음.
- 수정은 등록자만, 볼 수 있는 자료만(`allowed` → 아니면 `NotFound`), 삭제 요청·철회된 자료는 거부.
- `Missing`은 도메인에서 `MissingRecordRevision`으로 거부(첨부 유무와 무관).
- 오프라인 자료의 수정 버전은 등록의 `offline` 기록이 모든 버전에 적용된다(`MaterialRefs::is_unconfirmed`는 등록의 종류로 판단). 원본이 붙어도 직접 기록은 증거로 남고, 설명은 계속 unconfirmed. 원본은 추출하지 않는다(`recorded_scan`: 이미지는 ContributorInterpretation, 그 외는 이유 없는 Unconfirmed).
- 채널 표시는 계속 `Offline record`; 수정 버전의 원본은 `original()`로 버전별로 제공되고 이전 버전은 원본이 없으면 404.
- 삭제 흐름: 버전별 첨부는 기존 `RemovalTargets`(OriginalBlob + 본문)로 목록에 오르고, 수정 업로드의 예약(`target_material_id`)·미정산 업로드 규칙(8.40)이 그대로 적용된다.
- 등록 시 첨부 금지(`InvalidOfflineRecord`)는 유지: 원본은 수정 버전에서 붙인다.

## Files

- `crates/domain/src/source.rs`: `version_is_unconfirmed`(오프라인이면 종류만 판단), `SourceError::MissingRecordRevision`(구 `OfflineRevision`), `decide_revise_material`(오프라인 수정 허용·임의 채널의 선택적 첨부).
- `crates/application/src/services/workbench.rs`: 수정 분기(`offline_correction`, `offline_blocks`로 등록 검증 공유, `recorded_scan`), `status`/버전 라벨, `can_revise`, `MaterialRefs::is_unconfirmed`.
- `crates/wire/src/workbench.rs`: `ReviseMaterial` 문서(필드 추가 없음: `body`=직접 인용, `interpretation`=기록자 해석).
- `crates/web/src/material_forms.rs`, `materials.rs`, `machine_text.rs`, `i18n.rs`·`i18n/{en,ko}.rs`(`// <3.17>` 블록, 인덱스 2575–2576, `OfflineNote` 문구 갱신): 정정 양식(인용·해석·선택 파일), 오프라인 그룹 안 `Open original`.
- `e2e/offline-records.spec.ts`, `e2e/support.ts`(버전 양식 첫 필드), README.

## Tests

- `crates/domain/tests/workbench.rs::offline_records_register_without_attachment_and_missing_records_never_revise`: 직접·설명은 첨부 유무와 무관하게 v2로 수정, `Missing`은 `MissingRecordRevision`; 스캔이 붙은 직접 기록은 unconfirmed 아님. (이전 코드는 모든 오프라인 수정을 `OfflineRevision`으로 거부해 실패.)
- `crates/application/tests/workbench.rs`: `a_direct_record_is_corrected_with_its_scan_under_one_id`(한 ID·두 버전·이전 본문·원본 버전별 제공·증거 유지), `a_correction_of_an_offline_record_follows_authorization_and_validation`(타 구성원·비가시 자료·검증·버전 충돌·무커밋), `missing_records_are_never_revised_and_retries_replay`.
- `crates/application/tests/deletion_blobs.rs::the_scan_of_a_corrected_direct_record_is_listed_and_removed_with_it`.
- e2e S-05(`offline-records.spec.ts`): 정정+스캔, 두 버전 한 ID, 비권한 구성원 비노출(본문·원본 404), 삭제 요청 후 행·원본 404.

## Residual risk

- 수정 양식은 현재 본문을 미리 채우지 않는다(본문 읽기가 양식 컨텍스트에 없음): 정정 내용을 전부 다시 입력한다.
- 서버 오류 문구 중 인용·해석 필드에 대한 것은 인라인이 아니라 양식 상태로 표시된다(클라이언트 검증이 먼저 막는다).
- PG·Turso는 포트·스키마 변경이 없어 새 conformance 시나리오를 추가하지 않았다(첨부 쓰기는 기존 revision-target 시나리오가 다룬다).

## Review Triage Log

### 2026-12-22 — Review pass
- verdicts: 1 finding — patch 1
- findings:
  - `[P2]` `[patch]` The current record's scan link named no version.

## Auto Run Result

**Summary.** A direct record is corrected under one ID, with the original attached to the new version.

**Verification.** clippy (pg features and wasm), workspace tests, memory/Turso/PostgreSQL conformance, xtask verify and the Turso compose e2e (381/381) passed at 492c0be; on PostgreSQL every spec that failed in the full run passed in the reruns.
