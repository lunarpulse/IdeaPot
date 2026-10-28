---
title: 'PDF 첨부 tracer: BlobStorePort와 S-05 미확인 레코드'
type: 'feature'
ticket: '2'
created: '2026-10-28'
status: 'built'
baseline_revision: '6b86bc998b01f538d236e40981a1f80e95bbda6b'
route: 'full'
route_source: 'auto'
risk: 'high'
review: 'quick'
review_source: 'pinned'
lenses_ran: ['quick']
review_loop_iteration: 0
followup_review_recommended: false
context:
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/epic-inputs-and-change/epic-inputs-and-change.md'
warnings: ['oversized']
deferred:
  - summary: >-
      CI build-web-wasm의 wasm32 clippy가 baseline부터 clone_on_copy로 실패한다.
    evidence: |-
      `cargo clippy -p ideapot-web --features web --target wasm32-unknown-unknown -- -D warnings`가 `crates/web/src/live_updates.rs:160`의 `live.clone()`(LiveState는 Copy)에서 실패한다.
      이 파일은 baseline 이후 바뀌지 않았다(마지막 변경 c6fe6d0, story 9.1).
      wasm build 자체는 성공한다.
    location: >-
      crates/web/src/live_updates.rs:160
    severity: low
---

<intent-contract>

## Intent

**Problem:** 자료는 UTF-8 `.md` 본문만 등록할 수 있다. 큰 바이너리 원본을 둘 저장소(`BlobStorePort`)도, 입력 채널·digest·크기 같은 출처 필드도, '추출 미확인' 상태도 없다. 그래서 에픽 3의 PDF·DOCX·이미지·오프라인 입력과 epic 11이 이어 쓸 계약이 없다.

**Approach:** 모든 계층을 잇는 가장 얇은 PDF 경로를 만든다.

- 원본 바이트를 commit 전에 `BlobStorePort`(메모리·로컬 파일)에 올린다.
- 자료 이벤트에 선택적 첨부(`BlobRef`·채널·추출 상태)를 더한다. 기존 바이트·golden은 바꾸지 않는다.
- 첨부 메타데이터를 commit과 같은 transaction에서 PG·Turso·메모리에 기록한다.
- S-05 레코드에서 원본 열기와 '추출 미확인'이 보이게 한다.
- 미확인 자료는 AI 맥락과 주장 근거에서 제외한다.
- PDF 크기 상한은 versioned 입력 예산 config에서 읽는다.

## Boundaries & Constraints

**Always:**

- `BlobKey`·`ContentDigest`·`BlobRef`는 `kernel`에 둔다. `BlobKey`는 UUIDv7이고 edge의 `IdPort`가 발급한다. digest는 SHA-256 소문자 64자 hex이며 S3 ETag가 아니다. 크기는 바이트 단위다.
- `BlobStorePort`는 `application`의 port다. AD-1, AD-12를 따르며 `Send + Sync` async trait로 정의하고 `Missing`/`Integrity`/`Storage` 오류를 둔다.
- 바이트는 commit 전에 올리고 batch에는 `BlobRef`만 담는다.
- 원본 제공 route는 AD-8 `material_visible` 검사 뒤에만 바이트를 준다. presigned URL은 쓰지 않는다.
- 첨부가 없는 `MaterialRegistered`의 canonical 바이트와 기존 golden `.hex`는 변하지 않는다. 새 필드는 `Option`이며 None일 때 key를 생략하고, `schema_version`은 1을 유지한다.
- 입력 예산 config는 저장소에 버전과 함께 둔다. 첫 값은 fixture 기준이며 하드코딩된 상수로 흩어 놓지 않는다.
- PG·Turso·메모리 결과는 conformance에서 동일해야 한다.

**Never:**

- 업로드 예약·만료·daemon cleanup은 넣지 않는다(엔트리 3).
- S3/RustFS adapter는 넣지 않는다(엔트리 4).
- PDF 텍스트 추출·'추출 확인' 전이와 비MD 개정은 넣지 않는다(엔트리 5).
- 새 `DomainEvent` variant를 만들지 않는다.
- content-hash 중복 제거를 하지 않는다.
- `web` crate가 adapters를 참조하지 않는다(Guard B).
- 기존 migration 파일을 수정하지 않는다.

## I/O & Edge-Case Matrix

| Scenario | Input / State | Expected Output / Behavior | Error Handling |
|----------|--------------|---------------------------|----------------|
| PDF 등록 | 상한 이내의 유효 PDF, 제목·대상 | 자료가 채널 PDF·기여자·digest·크기·'추출 미확인'과 함께 보이고 원본이 열린다 | 오류 없음 |
| MD 등록 회귀 | 기존 `.md` 경로 | 동작·바이트 불변. 채널은 Markdown으로 보인다 | 오류 없음 |
| 크기 초과 | config 상한 + 1 바이트 PDF | 업로드가 거부되고 자료가 생기지 않는다 | 필드 오류 메시지 |
| PDF 아님 | `.pdf` 이름이지만 `%PDF-` 서명이 없음, 또는 다른 확장자 | 거부 | 필드 오류 메시지 |
| 없는 blob 참조 | 저장되지 않은 `BlobRef`로 등록 명령 | commit 없이 거부 | 오류, 부분 기록 없음 |
| digest 불일치 | 저장 바이트와 다른 digest의 `BlobRef` | 등록·조회 거부 | integrity 오류 |
| 접근 불가 원본 | 자료를 볼 수 없는 사용자가 원본 URL 요청 | 존재를 드러내지 않는 404 | 바이트 미제공 |
| AI 맥락 제외 | 미확인 PDF를 공유 요약·파생 입력으로 선택 | 후보에 없거나 명령 거부 | 근거로 쓰이지 않음 |
| 주장 근거 제외 | 미확인 PDF를 인용해 주장 기록 | 거부 | 필드 오류 |
| 재시도 | 같은 command id로 등록 재전송 | 첫 결과 재생, 중복 없음 | 오류 없음 |

</intent-contract>

## Code Map

- **도메인**
  - `crates/domain/src/source.rs:23-65,99-148`: `MaterialRegistered`, 알파벳순 `CanonicalEncode`, `RegisterMaterial`, `decide`, `evolve`.
    - `Option` 인코딩은 None일 때 key를 생략한다(`kernel/src/canonical.rs:367-373`, test `:462`).
  - golden: `crates/domain/tests/workbench_golden.rs:66-79`와 `golden/*.hex`. 새 첨부 case를 추가하고 기존 `.hex`는 그대로 둔다.
  - struct literal 갱신 대상:
    - `crates/domain/tests/{workbench.rs:318,sharing.rs:28,context_change.rs:14}`
    - `crates/adapters/tests/{pg_sharing.rs:256,turso_persistence_conformance.rs:399,turso_tracer.rs:520}`
    - `crates/application/src/testkit/conformance/persistence.rs:823`
- **kernel**
  - `crates/kernel/src/lib.rs`에 `pub mod blob;`을 추가한다.
  - sha2 0.11과 uuid(v7)는 kernel 의존성이다.
  - hex 인코딩은 직접 구현한다. adapters의 sha2 0.10 trait와 섞지 않는다.
- **port**
  - `crates/application/src/ports/mod.rs:4-60`: 모듈과 re-export.
  - 오류 enum 형식은 `ports/constitution_store.rs`를 따른다.
  - 메모리 구현은 `testkit/`에 둔다.
  - suite는 `testkit/conformance/blob_store.rs`에 두고 `conformance/constitution_store.rs:1-83` 형식을 따른다.
  - runner는 `crates/application/tests/constitution_store_port.rs` 형식(메모리, mutant panic)을 따른다.
- **commit 경로**
  - `crates/application/src/ports/persistence.rs:33-85`: `CommitBatch`, `ContentWrite`, `ContentStorePort::get`(:109-111).
  - 기록 위치: 메모리 `testkit/commit_memory.rs:272,560`, PG `crates/adapters/src/pg/topic_store.rs:267`, Turso `crates/adapters/src/turso/commit.rs:374-390`.
  - persistence conformance: `testkit/conformance/persistence.rs`. 세 backend의 transcript가 같아야 한다(`xtask/src/main.rs:63-120`).
  - migration: PG `migrations/0016_*.sql`(형식은 0012), Turso `migrations-turso/0005_*.sql`. Turso는 `crates/adapters/src/turso/mod.rs:29-53`에 `legacy_upgrade` 전 블록으로 직접 연결한다.
  - SQLx는 runtime query라서 `.sqlx` 재생성이 필요 없다.
- **로컬 파일 adapter**
  - `crates/adapters/src/local_blob.rs`를 `local_fs` feature(`Cargo.toml`, `lib.rs`의 `local_file.rs` 패턴)로 만든다. `tokio::fs`를 쓰고 임시 파일에 쓴 뒤 rename한다.
  - runner test는 `crates/adapters/tests/local_blob_store.rs`이며 `[[test]]`에 `required-features = ["local_fs"]`로 등록한다.
  - server의 adapters features에 `local_fs`를 추가한다.
- **service·wire**
  - `crates/application/src/services/workbench.rs:896-1133`
    - `handle_workbench(commit, reads, access, ids, clock, principal, request)`
    - RegisterMaterial arm(`.md` 검사 :1099)
    - Fold `MaterialRefs`(:83-165)
    - `allowed_materials`(:854,1141)
  - `crates/wire/src/workbench.rs:32-47,120-147`: RegisterMaterial과 `MaterialWire`. `#[serde(default)]` 선례는 `can_share`다.
  - 명령 생성자 갱신 대상:
    - `cli/src/main.rs:718`, `web/src/workbench.rs:870`
    - `server/tests/{sharing_access,topic_context_change_access,topic_workbench_access}`
    - `application/tests/{agreement,ai_session,context_change,understanding,workbench}`
    - `adapters/tests/pg_{context_change,workbench}`
    - `cli/tests/seed_rerun.rs:432`
- **AI·근거 제외**
  - `crates/application/src/services/ai_session.rs:811-826`: share_summary의 자료 루프. 가시성 검사 옆에서 제외한다.
  - `services/sharing.rs:59,313-330`: `DerivativeInput::Material`.
  - `services/workbench.rs` RecordClaim의 `allowed_materials`.
  - `private_question`은 자료를 쓰지 않는다.
- **server**
  - `crates/server/src/lib.rs:56-90`: `/api/login` 옆, auth layer 안에 upload·원본 route를 둔다.
  - `crates/server/src/main.rs:58-65,93,142,253`: composition, PG·Turso 두 build site, `AppState`.
  - 접근 검사는 `services/access.rs:330` `material_visible`이다.
- **web**
  - `crates/web/src/workbench.rs`
    - file input :923-950(Dioxus `FileData::read_bytes`), submit :852-905
    - 오류 표 :660-675, 745-750, 1075-1090
    - `MaterialRecord` :362-465
  - UI 문자열은 영어 관례를 따른다.
  - 선택자는 role·label·`material-{id}` id를 쓴다.
- **runtime·e2e**
  - `docker-compose.yml`: `app-e2e`(:70, volume 없음), `app-e2e-turso`(:162, `/data`). top-level `volumes:`도 수정한다.
  - `e2e/playwright.config.ts` `testMatch` 목록과 README의 "12 spec files"(~431) 및 e2e·Turso 절.
  - `e2e/topic-workbench.spec.ts` helper `form`(:413), `commit`(:419).
  - 공유 요약 UI는 `ai-session.spec.ts`와 `sharing.spec.ts` 흐름이다.
- **수정 금지**
  - auth layer 순서
  - `seed` 결정성 검사
  - `COMPLETED_THROUGH_EPIC`
  - 기존 migration·golden
  - `persistence_conformance`의 기존 transcript 줄. 새 시나리오는 세 backend에서 같게 추가한다.

## Tasks & Acceptance

**Execution:**
- [x] `crates/kernel/src/blob.rs`, `crates/kernel/src/lib.rs` -- `BlobKey`(Uuid), `ContentDigest`(32바이트, 소문자 hex 표시·파싱), `BlobRef{key,digest,size_bytes}`, `ContentDigest::of(&[u8])`, serde, `CanonicalEncode`, 단위 테스트를 추가한다 -- 공유 값 타입이다.
- [x] `crates/application/src/ports/blob_store.rs`, `ports/mod.rs`, `lib.rs` -- `BlobStorePort`를 정의한다.
  - `put(key, bytes) -> BlobRef`
  - `get(&BlobRef) -> Vec<u8>`: digest·크기를 검증하고 불일치면 Integrity 오류다.
  - `delete(&BlobKey)`
  - 이 port가 저장 계약이다.
- [x] `crates/application/src/testkit/{blob_memory.rs,conformance/blob_store.rs,conformance/mod.rs}`, `crates/application/tests/blob_store_port.rs` -- 메모리 구현과 suite를 만든다.
  - suite 시나리오: 쓰기/읽기, 없는 key, 삭제 후 Missing, 저장 바이트와 다른 digest의 ref는 Integrity.
  - runner는 메모리와 mutant를 돌린다.
  - 이 suite는 엔트리 4가 이어 쓴다.
- [x] `crates/adapters/src/local_blob.rs`, `crates/adapters/src/lib.rs`, `crates/adapters/Cargo.toml`, `crates/adapters/tests/local_blob_store.rs` -- 로컬 파일 구현과 같은 suite를 추가한다 -- 개발·e2e용 구현이다.
- [x] `crates/domain/src/source.rs`, `crates/domain/tests/workbench_golden.rs`(+새 `.hex`), 위 struct literal 파일들 -- 첨부 필드를 추가한다.
  - `MaterialRegistered`에 `attachment: Option<MaterialAttachment{channel: InputChannel, blob: BlobRef, media_type, extraction: ExtractionState}>`를 둔다.
  - `InputChannel`은 Pdf다. Markdown은 첨부 None으로 표현한다.
  - `ExtractionState`는 Unconfirmed다.
  - decide에서 크기·채널을 검증하고 새 golden case를 더한다.
- [x] `crates/application/src/ports/persistence.rs`, `testkit/commit_memory.rs`, `testkit/conformance/persistence.rs`, `crates/adapters/src/pg/topic_store.rs`, `crates/adapters/src/turso/{commit.rs,mod.rs,topic_store.rs}`, `migrations/0016_material_attachment.sql`, `migrations-turso/0005_material_attachment.sql` -- 첨부 메타데이터를 기록한다.
  - `CommitBatch`에 `attachment_writes`를 두고, 같은 transaction에서 첨부 메타데이터 table에 기록한다.
  - `ContentStorePort`에 첨부 조회를 둔다.
  - 세 backend에 같은 conformance 시나리오를 추가한다.
  - 엔트리 3이 이 schema와 commit 경로를 이어 쓴다.
- [x] `crates/application/src/input_budget.rs`, `crates/application/src/lib.rs`, `config/input-budget.json` -- 버전이 있는 입력 예산을 만든다(version 1, `pdf.max_bytes`는 fixture 기준 첫 값). `include_str!`로 저장소의 JSON을 읽고 파싱·검증 테스트를 둔다. 엔트리 4–7이 읽는다.
- [x] `crates/wire/src/workbench.rs`, `crates/application/src/services/workbench.rs` -- service 쪽 연결을 한다.
  - `RegisterMaterial`에 `#[serde(default)] attachment`(BlobRef·media_type)를 둔다.
  - PDF 분기에서는 `.md`·본문 검사를 우회하고 blob 존재·digest·예산·PDF 서명을 검증한다.
  - `MaterialWire`에 channel·digest·size·extraction·`has_original`을 둔다.
  - `RecordClaim`은 미확인 자료 인용을 거부한다.
  - blob port를 handler 의존성에 추가하고 모든 호출자를 갱신한다.
- [x] `crates/application/src/services/ai_session.rs`, `services/sharing.rs` -- 미확인 첨부 자료를 share_summary 자료 입력과 파생 입력에서 거부·제외한다.
- [x] `crates/server/src/{lib.rs,main.rs}`, `crates/server/Cargo.toml`, `crates/server/tests/*` -- server route와 구성을 추가한다.
  - `POST /api/topics/{topic}/attachments`: auth, 크기 상한, `IdPort` key 발급, `BlobRef` 반환.
  - `GET /api/topics/{topic}/materials/{id}/original`: `material_visible` 뒤에 `Content-Type`·`Content-Disposition`을 붙인다. 볼 수 없으면 404다.
  - PG·Turso composition에 로컬 blob 디렉터리(`IDEAPOT_BLOB_DIR`)를 넣는다.
  - route 접근 테스트를 추가한다.
- [x] `crates/web/src/workbench.rs` -- web 화면을 고친다.
  - 'Register material'에서 `.md` 또는 `.pdf`를 받는다. PDF는 upload route로 바이트를 올린 뒤 attachment를 담아 제출한다.
  - 오류 표에 새 메시지를 추가한다.
  - `MaterialRecord`에 채널·digest(축약)·크기, 'Extraction unconfirmed' 상태, 'Open original' 링크를 보인다.
- [x] `docker-compose.yml`, `.env.example`, `README.md` -- blob volume과 `IDEAPOT_BLOB_DIR`을 `app-e2e`·`app-e2e-turso`(필요하면 seed·playwright)에 연결하고 문서를 갱신한다.
- [x] `e2e/attachments.spec.ts`, `e2e/playwright.config.ts` -- e2e를 추가한다.
  - PDF 등록 후 S-05 표시와 원본 열기(download)
  - 크기 초과·PDF 아님 오류
  - 다른 사용자의 원본 접근 404
  - 공유 요약에서 미확인 PDF 제외
  - `testMatch`와 README의 spec 수를 갱신한다.

**Acceptance Criteria:**
- Given PG compose e2e 프로필, when 구성원이 PDF를 등록하면, then S-05 레코드에 채널 PDF·기여자·digest·크기·'Extraction unconfirmed'가 보이고 'Open original'로 같은 바이트가 내려받아진다.
- Given Turso compose e2e 프로필, when 같은 spec을 실행하면, then 같은 결과로 통과한다.
- Given 미확인 PDF 자료, when 공유 요약을 만들거나 주장의 근거로 인용하면, then 그 자료는 근거로 쓰이지 않는다(UI 후보에 없거나 명령이 거부된다).
- Given 메모리·로컬 파일 구현, when `BlobStorePort` suite를 돌리면, then 모든 시나리오가 통과하고 mutant는 실패한다.
- Given 세 영속 backend, when `cargo xtask conformance`를 돌리면, then 첨부 시나리오를 포함한 transcript가 동일하다.
- Given 첨부 없는 기존 자료 이벤트, when golden test를 돌리면, then 기존 `.hex`가 그대로 통과한다.

## Implementation Notes

- 구현은 Opus subagent가 했다. 계획 밖 변경과 결정은 다음과 같다.
  - `local_fs`를 server·CLI에 켜자 `cargo test --workspace`가 처음으로 `local_file` 테스트를 돌렸다. 기존에 깨져 있던 2건을 고쳤다.
    - `crates/adapters/src/local_file.rs`의 빈 frontmatter 파싱
    - 특수 공백이 사라진 fixture
  - `local_fs`가 `yaml-rust2` 계열을 배포 바이너리에 넣는다. 모두 허용 라이선스이며 `NOTICE`를 다시 생성했다.
  - 인증 없는 원본 요청은 auth layer가 모든 `/api/*`에 같은 401로 먼저 답한다. 그래서 존재 여부가 새지 않는다. 로그인했지만 볼 수 없는 사용자에게는 404다.
  - server와 CLI는 시작할 때 `IDEAPOT_BLOB_DIR`이 필요하다. compose가 이 값을 설정한다.
  - PDF 자료의 'Register new version'은 숨기고 명령도 거부한다. 비MD 개정은 엔트리 5 범위다.
  - 업로드 크기는 axum body-limit layer 대신 선언 길이 검사와 상한 read로 확인한다. 오류 문구를 폼과 맞추기 위해서다.
  - 로컬 blob 저장은 임시 파일에 쓴 뒤 hard link로 만든다. 그래서 같은 key가 덮어써지지 않는다.

## Plan Change Log

## Review Triage Log

### 2026-10-28 — Review pass
- verdicts: 1 findings — high 0, medium 1, low 0, false 0, maybe-false 0
- findings:
  - `[medium]` `[patch]` `e2e/attachments.spec.ts`가 PDF 상한(1 MiB)을 하드코딩했다. 예산을 올리면 e2e가 깨지고, 내리면 경계 검사가 조용히 사라진다. 조치: spec이 `config/input-budget.json`의 `pdf.max_bytes`를 읽고, `playwright`·`playwright-turso`에 `./config:/config:ro`를 mount했으며, README를 갱신했다. 검증: patch(09:39) 뒤 시작한 PG·Turso compose e2e가 각각 21 passed였다.

## Design Notes

- 첨부는 기존 이벤트의 `Option` 필드다. None이면 key가 생략되므로 MD 자료의 바이트·hash chain·golden이 그대로다. 새 variant를 만들면 십여 개 match 목록을 고쳐야 하므로 피한다.
- 업로드는 별도 route다. Dioxus server fn JSON에 바이트를 싣지 않는다. 등록 명령은 업로드 결과인 `BlobRef`만 담는다. handler는 commit 전에 `get`으로 존재·digest·크기를 확인한다(AD-12). 남은 orphan blob 정리는 엔트리 3이 맡는다.
- PDF 판별은 `%PDF-` 서명과 `application/pdf`로 한다. 추출은 하지 않으므로 상태는 항상 Unconfirmed다.

## Verification

**Commands:** (`set -o pipefail`, run-owned 로그, `RUST_LOG` 해제)
- `cargo fmt --check` -- expected: exit 0
- `cargo clippy --workspace --all-targets --features ideapot-adapters/pg -- -D warnings` -- expected: exit 0
- `cargo test --workspace` -- expected: exit 0
- `cargo test -p ideapot-adapters --features local_fs --test local_blob_store` -- expected: exit 0
- `DATABASE_URL=… cargo xtask conformance` -- expected: exit 0, 세 transcript 동일
- `DATABASE_URL=… cargo test -p ideapot-adapters --features pg --test pg_workbench --test pg_ledger -- --ignored` -- expected: exit 0
- `docker compose --profile e2e run --rm --build playwright` -- expected: 전체 등록 spec 통과
- `docker compose --profile turso-e2e down -v && docker compose --profile turso-e2e run --rm --build playwright-turso` -- expected: 전체 등록 spec 통과
- `/tmp/ideapot-31-tools/bin/cargo-deny deny check licenses`와 `cargo-about` NOTICE diff -- expected: exit 0(새 의존성이 있으면 NOTICE 재생성)

## Auto Run Result

- **요약:** PDF 원본을 commit 전에 `BlobStorePort`(메모리·로컬 파일)에 올린다.
  - 원본은 `MaterialRegistered`의 선택적 첨부(채널 PDF, `BlobRef`, 추출 미확인)로 등록한다. 기존 MD 바이트·golden은 바뀌지 않는다.
  - 첨부 메타데이터는 commit과 같은 transaction에서 메모리·PG·Turso에 기록한다.
  - S-05는 출처·digest·크기·'Extraction unconfirmed'·'Open original'을 보여 준다. 원본은 AD-8 검사 뒤에만 열린다.
  - 미확인 PDF는 주장 근거와 AI 공유 요약·파생 입력에서 제외한다.
  - PDF 상한은 versioned `config/input-budget.json`(1 MiB)에서 읽는다.
- **변경 파일:**
  - kernel `blob.rs`
  - application: blob port·메모리 구현·suite, input budget, persistence(`attachment_writes`, `ContentStorePort::attachment`), workbench·ai_session·sharing
  - adapters: `local_blob.rs`, PG·Turso commit·store, migration PG 0016·Turso 0005
  - domain `source.rs`와 PDF golden
  - wire `workbench.rs`
  - server `attachments.rs`·`lib.rs`·`main.rs`와 접근 테스트
  - web `workbench.rs`·`app_state.rs`
  - CLI composition
  - compose·`.env.example`·README·NOTICE
  - e2e `attachments.spec.ts`와 기존 spec label 갱신
  - 기존 `local_file.rs` 수정 2건
- **리뷰:** quick lens 1건. patch 1건(medium)이며 기각은 없다.
  - deferred 1건: wasm32 clippy가 baseline부터 실패한다(`live_updates.rs:160`). 이번 변경과 무관해서 미뤘다.
  - 이번 패스에서 patch한 항목은 high 0, medium 1, low 0이다.
- **follow-up 리뷰 권장:** false. high patch가 없고 medium patch는 1건뿐이다.
- **검증(orchestrator run-owned 로그 `/tmp/ideapot-32-gates-run1`):**
  - fmt 0 (1s), clippy 0 (16s), workspace test 0 (834s), `local_blob_store` 0 (4s)
  - PG 18.6 ignored `pg_workbench`·`pg_ledger`·`pg_context_change`·`pg_sharing`·`pg_access_upgrade` 0 (17s)
  - `xtask conformance` 0 (62s): 세 transcript가 동일하다.
  - 라이선스 deny와 NOTICE diff 0 (8s)
  - PG compose e2e 21 passed (1.9m, 전체 1065s)
  - Turso compose e2e 21 passed (1.1m, 전체 182s)
  - wasm build는 성공했고 wasm clippy는 위 이유로 실패했다(deferred).
- **I/O matrix 대응:** 각 행에 실행·통과한 테스트가 있다.
  - PDF 등록: `pdf_material_records_verified_original_and_unconfirmed_extraction`, e2e
  - MD 회귀: `markdown_material_keeps_markdown_channel_without_original`
  - 크기 초과·PDF 아님·없는 blob·digest 불일치: `pdf_registration_rejects_unverified_originals_before_commit`, `upload_rejections_carry_the_server_reason_and_others_stay_retryable`, e2e
  - 접근 불가 원본: `only_me_pdf_original_is_not_found_for_other_members`, `pdf_originals_are_uploaded_and_downloaded_only_by_authorized_readers`
  - AI 맥락 제외: `summary_rejects_unconfirmed_pdf_material_before_protected_reads_model_or_commit`, e2e
  - 주장 근거 제외: `unconfirmed_pdf_material_cannot_be_cited_as_claim_evidence`
  - 재시도: `pdf_registration_retry_returns_same_material_without_duplicate`
- **잔여 위험:**
  - Docker build의 `dx bundle` 중 `wasm-opt`가 SIGABRT를 낸다. build는 계속되고 e2e는 통과했으며, baseline에서 같은 일이 나는지는 확인하지 않았다.
  - server와 CLI는 이제 `IDEAPOT_BLOB_DIR` 없이 시작하지 않는다.
  - 업로드 후 등록하지 않은 orphan blob은 엔트리 3의 cleanup 전까지 남는다.
