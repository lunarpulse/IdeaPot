---
title: 'PDF·DOCX 추출, 미확인 처리와 비MD 개정'
type: 'feature'
ticket: '5'
created: '2026-10-28'
status: 'built'
baseline_revision: '4456dbea5746fc9ee22baf6c477fa508da9da1a0'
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
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/epic-inputs-and-change/story-pdf-tracer-blobstoreport-s-05-plan.md'
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/epic-inputs-and-change/story-ad-12-plan.md'
warnings: ['oversized']
deferred: []
---

<intent-contract>

## Intent

**Problem:** PDF 원본은 저장되지만 본문을 추출하지 않는다. 그래서 늘 '추출 미확인'이고 근거로 쓸 수 없다. DOCX 입력과 비MD 자료의 새 버전 등록도 없다.

**Approach:**

- 등록과 개정 때 PDF·DOCX에서 쪽·문단 위치가 붙은 추출본을 만들어 원본 옆에 보여 준다.
- 추출이 깨끗하면 '추출됨'이고, 실패·불명확·예산 초과면 '추출 미확인'으로 남겨 근거·AI 맥락에서 뺀다(EXPERIENCE S-05 :127 "추출 불명확/읽기 실패는 확인 대기로 남김").
- 예산은 versioned 입력 예산 config에서 읽는다.
- 비MD 원본의 새 blob 버전은 3.3 예약 commit으로 등록하고 다시 추출한다.

## Boundaries & Constraints

**Always:**

- domain은 순수하게 둔다. 추출은 application의 `ExtractionPort`가 하고 구현은 adapters feature에 둔다. domain은 검증된 결과(상태)만 받는다.
- 새 enum 변형과 optional 필드는 쓰는 이벤트만 바이트가 바뀐다. 기존 golden과 기존 이벤트 바이트는 그대로다. `None`이면 key를 생략한다.
- 추출은 신뢰할 수 없는 입력이다.
  - 크기 상한, 페이지·압축 해제 크기·추출 문자 수 상한, 시간 상한을 둔다.
  - panic은 잡아서 미확인으로 바꾼다.
  - 동시 추출 수를 제한한다.
  - 어떤 실패도 요청 전체를 깨지 않고 미확인으로 기록한다.
- 미확인 판정: 오류·panic·timeout·상한 초과·암호화, 텍스트가 없는 쪽이 하나라도 있음, 대체 문자(U+FFFD) 비율 과다, DOCX `word/document.xml` 없음·XML 오류·비어 있는 문단만 있음. 미확인이면 본문을 비워 둔다.
- 추출됨이면 본문 ContentRef에 위치 표지가 붙은 추출본을 쓴다(PDF는 쪽 단위 `[page N]`, DOCX는 문단 단위 `[paragraph N]`). 원본 열기와 함께 보인다.
- 미확인 판정은 버전 단위다.
  - 주장 근거는 인용한 버전의 상태로 판정한다.
  - AI 공유 요약·공유 파생 입력은 현재 버전의 상태로 판정한다.
- 비MD 개정은 같은 채널의 새 원본만 받는다. 3.3 예약 확인(`active_reservation`)과 조건부 commit 전환, keyless idempotency digest, 1.11 패턴의 맥락 전진·정렬 무효화를 그대로 쓴다.
- 새 crate는 기존 허용 목록 라이선스만 쓴다. NOTICE를 재생성한다.

**Never:**

- 이미지 입력·해석은 하지 않는다(엔트리 6).
- OCR과 AI 기반 추출은 하지 않는다.
- AGPL/GPL 라이브러리(mupdf 등)와 native PDF 바이너리(pdfium)를 쓰지 않는다.
- 새 라이선스를 수용하지 않는다. 허용 목록 밖이 나오면 HALT하고 보고한다.
- 사람이 추출본을 확인하는 별도 전이를 만들지 않는다.
- 다른 채널로 개정하지 않는다(PDF → DOCX 등).
- 기존 MD 경로의 동작을 바꾸지 않는다.

## I/O & Edge-Case Matrix

| Scenario | Input / State | Expected Output / Behavior | Error Handling |
|----------|--------------|---------------------------|----------------|
| 텍스트 PDF | 모든 쪽에 텍스트가 있는 PDF | 추출됨, `[page N]` 추출본을 원본 옆에 표시, 근거·AI 입력 가능 | 오류 없음 |
| 텍스트 없는 쪽 | 일부 또는 전체 쪽이 비어 있음(스캔본) | 추출 미확인, 본문 비움, 근거·AI에서 제외 | 이유 표시 |
| 손상 PDF | `%PDF-` 서명만 있거나 parser 오류·panic | 등록은 성공, 추출 미확인 | 오류 없음(요청 유지) |
| 암호화 PDF | 암호 필요 | 추출 미확인 | 이유 표시 |
| 시간·문자 상한 초과 | config 상한을 넘는 처리 | 추출 미확인 | 이유 표시 |
| DOCX 정상 | 문단이 있는 DOCX | 추출됨, `[paragraph N]` 추출본 | 오류 없음 |
| DOCX 손상 | zip 오류, `document.xml` 없음, 압축 해제 상한 초과 | 추출 미확인 | 이유 표시 |
| 크기 초과 | config `max_bytes` 초과 DOCX/PDF | 업로드 거부 | 413 필드 오류 |
| 서명 불일치 | `.docx` 이름이지만 zip 서명이 아님 | 업로드 거부 | 422 필드 오류 |
| 비MD 개정 | 같은 채널의 새 원본 | 새 버전, 재추출, 맥락 전진, 영향 정렬 무효화 | 오류 없음 |
| 채널 변경 개정 | PDF 자료에 DOCX 원본 | 거부 | 필드 오류 |
| 버전별 근거 | v1 추출됨, v2 미확인 | v1 인용 근거는 유효, v2 인용은 거부, AI 입력은 현재(v2) 기준 제외 | 정의대로 |
| 재시도 | 같은 command·파일, 새 업로드 key | 원래 결과 재생 | 오류 없음 |

</intent-contract>

## Code Map

- **domain** — `crates/domain/src/source.rs`
  - `InputChannel{Pdf}` :23, `ExtractionState{Unconfirmed}` :40, `PDF_MEDIA_TYPE` :55
  - `MaterialAttachment` :58, `is_unconfirmed` :68
  - `MaterialRegistered.attachment`(`serde(default, skip_serializing_if)`) :85
  - `decide` :171(채널별 검증, `InvalidAttachment` 문구 :164)
  - `MaterialState` :143에는 attachment가 없다.
  - `evolve` :213, `MaterialRevised` :240, `decide_revise_material` :285
  - golden: `crates/domain/tests/workbench_golden.rs:66-104`, `context_change_golden.rs:23`. `Option::None`은 key를 생략한다(`kernel/src/canonical.rs:104,367`).
  - 저장 JSON은 `adapters/src/event_wire.rs:56,93`, `ledger_codec.rs:324,364`를 거친다.
- **application** — `crates/application/src/services/workbench.rs`
  - RegisterMaterial :1256-1340: `.pdf`/`.md` 분기, `verified_pdf` :969, `active_reservation` :998, 본문 빈 문자열 :1329, `attachment_writes` :1310, `reservation_judged_at_micros` :1621
  - ReviseMaterial :1343: 비MD 거부 :1357-1365, `.md` :1371, 본문 :1374, 맥락 전진·`AlignmentInvalidated`
  - `request_digest` :1025(RegisterMaterial 첨부 key nil), command_type :1069
  - Fold :85-218, `material_reflected` :469-520(`MaterialDetailWire{material, body}`)
  - `citations()` :~890-935(`is_unconfirmed` :914)
- **AI·공유 제외**: `services/ai_session.rs:831-833`, `services/sharing.rs:318-324`. 둘 다 현재 버전 기준으로 판정하게 바꾼다.
- **port**
  - `ports/` 형식: `acquisition.rs`, `render.rs`, `blob_store.rs`
  - fake 형식: `testkit/{acquisition_stub.rs,render_stub.rs}`
  - persistence: `ContentWrite`, `AttachmentWrite`, `ContentStorePort::attachment`
- **persistence**
  - `material_attachment`의 PK는 `material_id`다(PG `migrations/0016`, Turso `migrations-turso/0005`). 기존 행을 version 1로 옮기는 재구성 migration(PG 0018, Turso 0007, `turso/mod.rs` 블록)이 필요하다.
  - 고칠 곳
    - Turso: `turso/commit.rs:341-347,404-415,465-480,747-773`(channel·extraction 이름 변환)
    - PG: `pg/topic_store.rs:208-213,316-325,437-470,1443-1470`
    - 메모리: `testkit/commit_memory.rs:203,318`
  - 세 backend conformance의 `material_attachment*` 시나리오를 버전 단위로 확장한다.
- **예산**
  - `crates/application/src/input_budget.rs`: `deny_unknown_fields`, `SUPPORTED_VERSION=1`, tests :73-96
  - `config/input-budget.json`
  - 사용처: `server/src/attachments.rs:18,92`(413/422 문구 :30-31), `workbench.rs:977`, `e2e/attachments.spec.ts:13`
- **web** — `crates/web/src/workbench.rs`
  - `file_accept` :962, upload :833·:1019-1022·:1098-1126, `MaterialRecord` :446-457, 개정 폼 :470
  - 근거 후보 필터 `extraction.is_none()` :1167-1168: '추출됨'이 근거 후보에서 빠지지 않게 바꾼다.
  - 오래된 안내 :1133, 오류 표 :692-745·tests :1249-1295,1500-1519
- **wire**: `crates/wire/src/workbench.rs` RegisterMaterial :33-44, ReviseMaterial :45(첨부 optional 추가), `MaterialWire` :131-166
- **라이브러리**(조사)
  - PDF: `pdf-extract` 0.12.1. MIT, pure Rust, 쪽 단위 API(`extract_text_from_mem_by_pages`), 암호화 감지가 있다. 손상 입력에서 panic하는 사례가 있으므로 `catch_unwind`가 필수다. lopdf를 가져온다.
  - DOCX: `zip`(`default-features=false, features=["deflate"]`)과 이미 lock에 있는 `quick-xml` 0.41로 `word/document.xml`의 `w:p`/`w:t`를 읽는다.
  - 비교: mupdf는 AGPL이라 금지, pdfium은 native라 제외.
- **e2e**
  - `e2e/attachments.spec.ts`: 단일 test. `pdf()`는 쪽 없는 헤더뿐인 PDF라 '손상 → 미확인' 케이스로 쓴다. helper는 `form`, `commit`, `signIn`이다.
  - 텍스트 PDF와 DOCX fixture를 `e2e/fixtures/`에 작게 체크인한다.
- **수정 금지**: 기존 golden, 기존 migration 파일, 3.3 예약 의미, 3.4 S3·factory, `COMPLETED_THROUGH_EPIC`

## Tasks & Acceptance

**Execution:**
- [x] `config/input-budget.json`, `crates/application/src/input_budget.rs` -- version 2로 올린다(fixture 기준 값).
  - `pdf{max_bytes, max_pages}`
  - `docx{max_bytes, max_uncompressed_bytes, max_entries}`
  - `extraction{timeout_ms, max_chars, max_concurrent}`
  - 파싱·검증 테스트를 둔다.
- [x] `crates/domain/src/source.rs`, `crates/domain/tests/{workbench_golden.rs,context_change_golden.rs}`(+새 `.hex`) -- domain을 확장한다.
  - `InputChannel::Docx`, `DOCX_MEDIA_TYPE`, `ExtractionState::Extracted`
  - `MaterialRevised.attachment: Option<MaterialAttachment>`(생략 가능)
  - `MaterialState`에 현재 attachment를 둔다.
  - decide는 채널별로 검증하고, 개정은 같은 채널만 받는다.
  - 새 golden: DOCX 등록, 첨부 개정
- [x] `crates/application/src/ports/extraction.rs`, `ports/mod.rs`, `lib.rs`, `testkit/extraction_stub.rs` -- `ExtractionPort`를 만든다.
  - `extract(channel, bytes, &budget) -> ExtractionOutcome{Extracted{text}|Unconfirmed{reason}}`
  - 위치 표지 형식은 Design Notes를 따른다.
  - fake를 둔다.
- [x] `crates/adapters/Cargo.toml`, `crates/adapters/src/extraction.rs`, `crates/adapters/src/lib.rs`, `crates/adapters/tests/extraction.rs` -- `extract` feature에 구현한다.
  - PDF는 `pdf-extract`, DOCX는 `zip`과 `quick-xml`이다.
  - `spawn_blocking`, `catch_unwind`, timeout, semaphore로 감싼다.
  - 상한과 판정 규칙을 적용한다.
  - 정상·손상·암호화·빈 쪽·상한·zip bomb·잘못된 XML 테스트를 둔다.
- [x] `crates/application/src/services/workbench.rs`, `services/ai_session.rs`, `services/sharing.rs`, `crates/wire/src/workbench.rs` -- service를 연결한다.
  - RegisterMaterial에 DOCX 분기를 더하고 PDF와 같이 처리한다. verified·reservation을 확인한 뒤 추출해 상태와 본문을 기록한다.
  - ReviseMaterial에 optional attachment를 둔다. 같은 채널을 검증하고, 예약·추출·`attachment_writes`(새 버전)를 처리하며, keyless digest와 맥락 전진을 쓴다.
  - Fold는 버전별 attachment를 유지한다.
  - 근거 판정은 인용 버전 기준, AI·공유는 현재 버전 기준이다.
  - `MaterialWire.extraction`은 '추출됨'/'Extraction unconfirmed'와 이유다.
  - 모든 `handle_workbench` 호출자에 extraction port를 넘긴다.
- [x] `crates/application/src/ports/persistence.rs`, `testkit/commit_memory.rs`, `testkit/conformance/persistence.rs`, `crates/adapters/src/pg/topic_store.rs`, `crates/adapters/src/turso/{mod.rs,commit.rs}`, `migrations/0018_material_attachment_version.sql`, `migrations-turso/0007_material_attachment_version.sql` -- 첨부를 (material_id, version) 단위로 바꾼다.
  - 기존 행을 version 1로 옮긴다.
  - `attachment(material_id, version)`과 이름 변환에 Docx·Extracted를 더한다.
  - 세 backend conformance 시나리오를 버전 단위로 늘린다.
- [x] `crates/server/src/{attachments.rs,main.rs}`, `crates/server/Cargo.toml`, `crates/cli/{Cargo.toml,src/main.rs}`, `crates/server/tests/attachment_access.rs` -- 업로드와 원본 경로를 바꾼다.
  - 업로드는 `.docx`(zip 서명 + 이름)와 채널별 `max_bytes`를 받는다.
  - 원본 다운로드는 버전을 고를 수 있고 기본은 최신이다.
  - composition에 extraction 구현을 넣는다.
  - route 테스트를 둔다.
- [x] `crates/web/src/workbench.rs` -- web을 바꾼다.
  - `.md,.pdf,.docx`를 받는다. 개정 폼은 같은 채널 원본을 받는다.
  - `MaterialRecord`에 추출 상태와 이유, 원본·추출본 나란히 보기(원본 → 추출 순서)를 둔다.
  - 근거 후보 필터를 '미확인만 제외'로 바꾼다.
  - 안내와 오류 표를 갱신한다.
- [x] `e2e/attachments.spec.ts`, `e2e/fixtures/`(작은 텍스트 PDF·DOCX), `README.md`, `.env.example` -- e2e를 늘린다.
  - 텍스트 PDF·DOCX는 추출본이 보이고 근거로 인용할 수 있다.
  - 손상 PDF는 미확인이며 근거·AI에서 제외된다.
  - 예산 초과는 413이다.
  - PDF 개정 뒤 재추출된다.
  - 문서를 갱신한다.
- [x] `about.toml`, `deny.toml`(clarify만), `NOTICE` -- 새 의존성 라이선스를 확인하고 재생성한다. 허용 목록 밖이 나오면 HALT한다.

**Acceptance Criteria:**
- Given 텍스트 PDF와 DOCX, when PG·Turso compose e2e에서 등록하면, then S-05에 원본 열기와 위치 표지가 붙은 추출본이 함께 보이고 그 자료를 주장 근거로 인용할 수 있다.
- Given 손상 PDF, when 등록하면, then 등록은 되지만 '추출 미확인'과 이유가 보이고 근거 후보·AI 자료 선택에 나타나지 않는다.
- Given 추출된 PDF 자료, when 같은 채널의 새 원본으로 개정하면, then 새 버전이 재추출되고 이전 버전 근거와 원본은 그대로 열린다.
- Given 세 영속 backend, when `cargo xtask conformance`를 돌리면, then 버전 단위 첨부 시나리오를 포함한 transcript가 동일하다.
- Given 라이선스 gate, when deny와 NOTICE diff를 돌리면, then exit 0이다.

## Implementation Notes

- 구현은 Opus subagent 4개(추출 adapter, 영속 backend, server·CLI, web·e2e·문서)와 통합 agent가 했다. 계획 밖 결정은 다음과 같다.
  - 미확인 이유를 남기려고 `MaterialAttachment.extraction_issue: Option<ExtractionIssue>`를 더했다. None이면 canonical·저장 JSON에서 key가 빠지므로 기존 PDF golden과 이벤트 바이트는 그대로다. 이유 표시는 `ExtractionIssue::describe()`이고, 이유 없는 3.2 시절 원본은 "Not extracted"로 보인다.
  - `ExtractionIssue`는 ReadFailed, Encrypted, PageWithoutText, UnreadableText, NoText, LimitExceeded, TimedOut이다. application은 비어 있는 `Extracted` 텍스트도 NoText 미확인으로 바꾼다.
  - DB `material_attachment`에 `extraction_issue` 열을 더했다(PG 0018, Turso 0007). Turso 0007은 table 재구성이라 `version` 열이 없을 때만 IMMEDIATE transaction 안에서 돈다.
  - `SourceError::ChannelChanged`를 더했다. 비MD 개정 파일명이 다른 채널이면 application이 먼저 "Choose a .pdf file"/"Choose a .docx file"로 거부한다.
  - U+FFFD 판정 기준은 비공백 문자의 1%(`MAX_REPLACEMENT_PERCENT`)이며 adapter 상수다. 예산 항목이 아니라 판정 규칙이어서 config에 두지 않았다.
  - timeout은 semaphore 대기까지 포함한다. permit은 blocking 작업으로 옮겨 가서, timeout 뒤에도 실제 parse가 끝날 때까지 잡힌다.
  - lopdf가 빈 암호로 열 수 있는 PDF도 암호화로 보고 미확인으로 둔다.
  - 업로드 route에서 지원하지 않는 확장자는 기존처럼 422 "The file is not a PDF"이며, 이제 크기 검사보다 먼저 거부된다. `?version=`이 숫자가 아니면 axum 기본 400이다.
  - web의 AI 요약 자료 선택(`crates/web/src/sharing.rs`)도 근거 후보와 같은 `citable()` 규칙(미확인만 제외)을 쓴다.
  - `zip`의 `deflate` feature가 `zopfli`·`nix`(MIT)를 함께 가져온다. 새 의존성은 모두 허용 목록 안이며 `deny.toml`·`about.toml`은 바꾸지 않았다.

## Plan Change Log

## Review Triage Log

### 2026-10-28 - Review pass
- verdicts: 1 finding - high 0, medium 1, low 0, false 0, maybe-false 0
- findings:
  - `[medium]` `[patch]` 인용한 PDF·DOCX가 미확인 버전으로 개정되면 주장 검토가 막힌다. web `initial_evidence`가 인용을 현재 버전으로 옮겨 미리 선택하지만, 근거 목록은 `citable` 자료만 그리므로 선택 해제할 수 없고 서버가 미확인 인용을 거부한다. patch: `initial_evidence`가 현재 버전이 미확인인 보이는 자료의 인용을 넘기지 않고, 검토 도움말에 이를 적었다. web 단위 테스트(`review_evidence_drops_citations_whose_current_version_is_unconfirmed`)와 e2e 단계(인용 PDF를 미확인 v3로 개정한 뒤 검토가 commit됨)를 더했다. 서버 규칙은 그대로다. e2e 검토는 "Verified fact" 대신 "Uncertainty"로 바꾼다. 유일한 근거가 빠진 Verified fact는 별도 규칙("A verified fact requires readable evidence")이 거부하기 때문이다.

## Design Notes

- **추출본 형식:** 쪽·문단마다 한 블록이다. 각 블록은 머리 줄(`[page 3]` 또는 `[paragraph 12]`)과 본문 텍스트로 이루어지고 빈 줄로 구분한다. 기존 Markdown 본문 렌더와 같은 경로로 보인다. 위치 표지가 있으므로 주장 근거를 검토할 때 해당 쪽·문단을 찾을 수 있다.
- **동기 추출:** 등록 요청 안에서 추출한다. 결과(상태와 본문)가 같은 commit에 들어가므로 새 이벤트가 필요 없다. 비동기 job은 이벤트·전이가 더 필요해 이번에는 쓰지 않는다.
- **취소 불가 위험:** `spawn_blocking`은 timeout 뒤에도 계속 돈다. 그래서 크기·쪽·문자 상한과 동시 실행 상한(semaphore)으로 피해를 묶는다.

## Verification

**Commands:** (`set -o pipefail`, run-owned 로그, `RUST_LOG` 해제, 공유 `CARGO_TARGET_DIR=/mnt/build/cargo`)
- `cargo fmt --check`; `cargo clippy --workspace --all-targets --features ideapot-adapters/pg -- -D warnings`; `cargo clippy -p ideapot-adapters --features extract --all-targets -- -D warnings` -- expected: exit 0
- `cargo test --workspace`; `cargo test -p ideapot-adapters --features extract --test extraction` -- expected: exit 0
- `DATABASE_URL=… cargo xtask conformance`; PG ignored suite(`pg_workbench`, `pg_ledger`, `pg_access_upgrade`) -- expected: exit 0
- RustFS가 있는 PG·Turso compose e2e -- expected: 전체 spec 통과
- 라이선스 deny와 NOTICE diff -- expected: exit 0

## Auto Run Result

- status: built (2026-10-28)
- gate 1회차(`/tmp/ideapot-35-gates-run1`, 리뷰 전): fmt·workspace clippy(pg)·clippy(s3)·clippy(extract) 0, `cargo test --workspace` 0, extraction 23 passed, local blob·RustFS s3 blob 0, PG 18.6 ignored suite 0, `cargo xtask conformance`(세 backend transcript 동일) 0, `cargo xtask verify` 0, wasm build 0, 라이선스 deny·NOTICE diff 0, PG compose e2e 22 passed, Turso compose e2e 22 passed.
- gate 2회차(`/tmp/ideapot-35-gates-run2`, 리뷰 patch 뒤): fmt·clippy·workspace test(672 passed, 새 web 테스트 포함)·`cargo xtask verify`·wasm build 0, PG·Turso compose e2e 각 22 passed(extraction spec의 미확인 개정 뒤 검토 단계 포함).
- 실패로 남은 것: wasm32 clippy(`crates/web/src/live_updates.rs:160` `clone_on_copy`). 3.2 이전부터 있는 실패이며 deferred-work에 있다.
- 남은 위험: 빈 암호 PDF도 미확인, timeout 뒤 parse가 상한 안에서 계속 돎, U+FFFD 1% 기준은 adapter 상수, extraction 테스트가 e2e fixture 출력에 묶임, Docker 빌드의 `wasm-opt` SIGABRT(빌드는 끝남).
