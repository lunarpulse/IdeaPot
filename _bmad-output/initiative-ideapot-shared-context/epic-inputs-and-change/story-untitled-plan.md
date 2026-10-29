---
title: '이미지 입력과 사람이 입력한 해석'
type: 'feature'
ticket: '6'
created: '2026-10-28'
status: 'built'
baseline_revision: '7719aca2961aad6005bc293565de260a20acd23d'
route: 'full'
route_source: 'auto'
risk: 'medium'
review: 'quick'
review_source: 'pinned'
lenses_ran: ['quick']
review_loop_iteration: 0
followup_review_recommended: false
context:
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/epic-inputs-and-change/epic-inputs-and-change.md'
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/epic-inputs-and-change/story-pdfdocx-md-plan.md'
warnings: ['oversized']
deferred: []
---

<intent-contract>

## Intent

**Problem:** 이미지 원본을 자료로 등록할 수 없다. 기여자가 이미지 속 문구·그림을 어떻게 읽었는지와 그 위치를 남길 길도 없다.

**Approach:** 3.2–3.5의 원본 업로드·예약·버전별 첨부 경로에 `Image` 채널을 더한다. 기여자가 해석과 위치를 직접 입력하고, 해석은 늘 미확인으로 기록되어 근거·AI 맥락·공유에서 빠진다. S-05에는 원본 열기·해석·위치가 함께 보인다.

## Boundaries & Constraints

**Always:**

- 이미지 형식은 PNG·JPEG·WebP만 받는다. 확장자와 파일 서명(PNG `\x89PNG\r\n\x1a\n`, JPEG `\xFF\xD8\xFF`, WebP `RIFF....WEBP`)이 맞아야 한다. media type은 서명에서 정한다.
- 해석(`interpretation`)과 위치(`position`, 자유 텍스트 예: "오른쪽 위 표지판")는 둘 다 필수다. 길이 상한은 입력 예산 config에서 읽는다.
- 이미지 첨부는 언제나 `Unconfirmed`이고 사유는 새 `ExtractionIssue::ContributorInterpretation`("Interpretation entered by a contributor; not verified")이다. `Extracted`로 바뀌는 경로는 없다.
- 해석은 버전 본문(ContentRef)에 위치 표지와 함께 쓴다: 첫 줄 `[region: <position>]`, 빈 줄, 해석. 3.5의 `[page N]`·`[paragraph N]` 표지 관례를 따른다. 새 schema·migration은 없다.
- 미확인 판정·근거 거부·AI 맥락 제외·공유 제외는 기존 `is_unconfirmed()` 경로를 그대로 쓴다.
- 개정은 같은 채널의 새 이미지와 새 해석·위치를 받는다. 3.3 예약 확인, keyless idempotency digest, 1.11 맥락 전진·정렬 무효화를 그대로 쓴다.
- 입력 예산 config를 version 3으로 올리고 `image { max_bytes, max_interpretation_chars, max_position_chars }`를 fixture 기준 값(1 MiB, 4000, 200)으로 둔다.
- 원본은 지금처럼 `attachment` 다운로드로만 연다. 파일 이름 확장자와 Content-Type은 실제 형식을 따른다.
- 새 enum 변형은 그것을 쓰는 이벤트만 바이트가 바뀐다. 기존 golden은 그대로다.

**Never:**

- OCR·AI vision으로 해석을 만들거나 보강하지 않는다(deferred-work).
- 이미지를 근거로 인용 가능하게 하거나 사람이 해석을 "확인"하는 전이를 만들지 않는다.
- SVG·GIF·HEIC 등 다른 형식을 받지 않는다.
- 인라인 `<img>` 미리보기나 inline disposition을 만들지 않는다.
- 이미지를 `ExtractionPort`로 보내지 않는다.
- 기존 MD·PDF·DOCX 동작과 기존 이벤트 바이트를 바꾸지 않는다.

## I/O & Edge-Case Matrix

| Scenario | Input / State | Expected Output / Behavior | Error Handling |
|----------|--------------|---------------------------|----------------|
| 등록 | `.png` 원본 + 해석 + 위치 | v1 등록, 채널 Image, `Unconfirmed`/`ContributorInterpretation`, 본문 `[region: …]` + 해석 | 없음 |
| 해석·위치 누락 | 이미지 + 빈 해석 또는 빈 위치 | 아무것도 commit하지 않음 | Invalid: "Enter the interpretation and its position in the image" |
| 길이 초과 | 해석 > `max_interpretation_chars` 또는 위치 > `max_position_chars` | commit 없음 | Invalid, 상한을 말하는 메시지 |
| 서명 불일치 | `.png`인데 PNG 서명 아님 | 업로드 422, commit 없음 | 서버·application 모두 거부 |
| 크기 초과 | > `image.max_bytes` | 업로드 413 | 기존 413 경로 |
| 미지원 형식 | `.gif`·`.svg` | 업로드 422, 웹은 선택 단계에서 거부 | 지원 형식을 나열한 메시지 |
| 개정 | 이미지 자료에 새 이미지 + 새 해석·위치 | v2, v1 원본은 `?version=1`로 계속 열림 | 없음 |
| 다른 채널 개정 | 이미지 자료에 PDF | commit 없음 | `ChannelChanged` |
| 근거·AI | 이미지 자료를 주장 근거로 인용, AI 맥락 선택 | 근거 후보·AI 자료 목록에 없음 | 서버 직접 인용은 기존 미확인 오류 |
| 재시도 | 같은 요청을 새 업로드 key로 재전송 | 첫 결과 replay | 없음 |

</intent-contract>

## Code Map

- `crates/domain/src/source.rs` -- `InputChannel`, `ExtractionIssue`, `MaterialAttachment::is_valid`, media type 상수, canonical tag
- `crates/domain/tests/workbench_golden.rs`, `crates/domain/tests/golden/` -- 이미지 등록 golden 추가
- `crates/wire/src/workbench.rs` -- `RegisterMaterial`·`ReviseMaterial`에 `interpretation`·`position`(serde default, skip when None); `MaterialWire.channel` 문서
- `crates/application/src/input_budget.rs`, `config/input-budget.json`, `crates/server/tests/ai_input_budget_config.rs` -- version 3, `image` 절
- `crates/application/src/services/workbench.rs` -- `channel_of`·`channel_label`·서명 표, `verified_original`, Register/Revise 이미지 분기, `extraction_labels`, `MaterialWire` 채널 label
- `crates/adapters/src/pg/topic_store.rs`, `crates/adapters/src/turso/commit.rs`, `crates/application/src/testkit/commit_memory.rs` -- 채널·issue 이름 매핑
- `crates/application/src/testkit/conformance/persistence.rs` -- 이미지 첨부 왕복 시나리오
- `crates/server/src/attachments.rs` -- 이미지 `Channel`, 서명·상한·메시지, 다운로드 확장자·Content-Type
- `crates/web/src/workbench.rs` -- `OriginalKind`, accept 목록, 해석·위치 입력, `SERVER_FIELD_ERRORS`, `MaterialRecord` 해석 열
- `e2e/attachments.spec.ts` -- 이미지 시나리오, budget version 확인
- `README.md` -- 원본 형식 절

## Tasks & Acceptance

**Execution:**

- [x] domain -- `InputChannel::Image`, 이미지 media type 집합, `ContributorInterpretation`, `is_valid`가 Image에 `Unconfirmed`+해당 사유를 요구; golden과 단위 테스트
- [x] wire·budget -- 새 optional 필드, config v3과 파싱 테스트, e2e·서버 config 테스트 갱신
- [x] application -- 이미지 Register/Revise 분기(검증 → 예약 → 본문 작성 → 첨부 기록), I/O matrix 단위 테스트
- [x] adapters·testkit -- 이름 매핑과 3-backend conformance 시나리오
- [x] server -- 업로드·다운로드의 이미지 형식 처리와 route 테스트
- [x] web -- 등록·개정 폼의 이미지 입력, S-05 해석·위치 표시, 근거·AI 후보 제외, 새 오류 매핑
- [x] e2e·README -- 이미지 등록·개정·제외 흐름

**Acceptance Criteria:**

- Given 이미지 자료가 등록됐을 때, when S-05를 열면, then 원본 열기·해석·위치와 "Extraction unconfirmed" 및 기여자 해석 사유가 보이고 검증·추출됨 표시는 없다.
- Given 같은 자료, when 원본을 내려받으면, then 바이트가 업로드와 같고 파일 이름 확장자가 형식과 맞다.
- Given PG·Turso compose, when 등록된 e2e 전체를 돌리면, then 모두 통과한다.

## Implementation Notes

- 구현은 integration owner(domain·wire·budget·application·adapters·server·테스트)와 subagent 1개(web·e2e·README)가 했다. 계획 밖 결정은 다음과 같다.
  - 확장자·서명 판정을 domain의 순수 함수 `original_kind(filename)`(채널과 확장자가 가리키는 media type)와 `signature_media_type(bytes)`로 모았다. application `verified_original`과 server 업로드 route가 같은 표를 쓴다. 이전의 application `PDF_SIGNATURE`/`DOCX_SIGNATURE` 상수, `channel_of`, server `Channel` enum은 없앴다. `InputChannel::media_type()`은 `media_types()`·`accepts_media_type()`로 바뀌었다. web은 domain에 의존하지 않으므로(wasm) 선택 단계의 서명 검사를 자체로 둔다.
  - `.jpeg`도 JPEG로 받는다. 다운로드 확장자는 media type에서 정한다(`png`·`jpg`·`webp`).
  - `ContributorInterpretation`은 Image 전용이다. `is_valid`는 PDF·DOCX 첨부의 그 사유도 거부한다.
  - 이미지가 아닌 등록·개정에 `interpretation`/`position`이 오면 조용히 버리지 않고 "Only an image takes an interpretation and position"으로 거부한다.
  - 위치에 줄바꿈이 있으면 `[region: …]` 표지 줄이 깨지므로 "Enter the position on one line"으로 거부한다. 해석·위치는 앞뒤 공백을 자르고, 길이는 Unicode scalar 수로 잰다.
  - 이미지 자료에 PDF로 개정하면 application이 3.5 관례대로 먼저 "Choose a .png, .jpg or .webp file"로 거부한다. domain의 `ChannelChanged`는 domain 단위 테스트로 확인한다.
  - server 업로드에서 어느 채널에도 없는 확장자는 이제 422 "The file is not a PDF, DOCX, PNG, JPEG or WebP original"이다(이전 "The file is not a PDF"). 이미지 서명 불일치는 422 "The file is not a PNG, JPEG or WebP image", 크기 초과는 413 "The image exceeds the input size limit"이다.
  - adapters `DocumentExtractor`는 혹시 받은 Image를 읽지 않고 `ContributorInterpretation` 미확인으로 돌려준다(application은 보내지 않는다).
  - web S-05 이미지 레코드의 묶음 이름은 "Original and interpretation", 열 이름은 "Interpretation"이다. 본문 첫 줄 `[region: …]`을 "Position: …"으로 보여 준다. 폼 필드는 "Interpretation"(여러 줄)과 "Position in image"다. 길이 초과 오류는 숫자가 config에서 오므로 접두어로 필드에 연결한다.

## Plan Change Log

## Review Triage Log

### 2026-10-28 - Review pass
- verdicts: 1 finding - high 0, medium 0, low 1, false 0, maybe-false 0
- findings:
  - `[low]` `[patch]` web `SERVER_FIELD_ERRORS`의 "A new version must keep the input channel of the material" 항목은 서버가 내는 문구(domain `ChannelChanged`의 소문자 문구)와 맞지 않고, application이 채널 변경을 domain 전에 "Choose a … file"로 거부하므로 도달할 수 없다. patch: 항목을 지웠다(orchestrator). 검증: `cargo fmt --check -p ideapot-web`, `cargo test -p ideapot-web`(31 passed), `cargo clippy -p ideapot-web --all-targets -D warnings`, wasm build 통과.

## Design Notes

- 해석을 본문에 둔 이유: 버전 관리·content store·`MaterialDetailWire.body`·S-05 본문 표시를 그대로 쓰고 migration이 없다. 위치는 표지 줄로 본문 안에 남아 원본과 함께 읽힌다.
- 근거로 쓸 수 없는 이유: epic 결정상 이미지 해석은 사람 입력이며 검증 사실로 자동 전환되지 않는다. 확인 흐름은 이 스토리 범위 밖이다.

## Verification

**Commands:** (`set -o pipefail`, run-owned 로그, `RUST_LOG` 해제, 공유 `CARGO_TARGET_DIR=/mnt/build/cargo`)
- `cargo fmt --check`; `cargo clippy --workspace --all-targets --features ideapot-adapters/pg -- -D warnings`; `cargo clippy -p ideapot-adapters --features extract --all-targets -- -D warnings` -- expected: exit 0
- `cargo test --workspace`; `cargo test -p ideapot-adapters --features extract --test extraction` -- expected: exit 0
- `DATABASE_URL=… cargo xtask conformance`; PG ignored suite(`pg_workbench`, `pg_ledger`, `pg_access_upgrade`, `pg_context_change`) -- expected: exit 0
- RustFS가 있는 PG·Turso compose e2e -- expected: 전체 spec 통과
- 라이선스 deny와 NOTICE diff -- expected: exit 0

## Auto Run Result

- status: built (2026-10-28)
- gate(`/tmp/ideapot-36-gates-run1`, 리뷰 전): fmt·workspace clippy(pg)·clippy(s3)·clippy(extract) 0, `cargo test --workspace` 681 passed, extraction 0, local blob·RustFS s3 blob 0, PG 18.6 ignored suite 0, `cargo xtask conformance`(세 backend transcript 동일) 0, `cargo xtask verify` 0, wasm build 0, 라이선스 deny·NOTICE diff 0, PG·Turso compose e2e 각 23 passed(새 S-05 image originals spec 포함).
- 리뷰 patch 뒤(`/tmp/ideapot-36-gates-run2`와 web crate 검사): fmt 0, wasm build 0, web test·clippy 0. patch는 도달할 수 없는 오류 매핑 상수 하나의 삭제라 e2e는 다시 돌리지 않았다.
- 실패로 남은 것: wasm32 clippy(`crates/web/src/live_updates.rs:160` `clone_on_copy`). 3.2 이전부터 있는 실패이며 deferred-work에 있다.
- 남은 위험: e2e JPEG는 서명과 텍스트뿐인 파일이다(이미지는 decode하지 않으므로 충분하다). 업로드 미지원 형식의 422 문구가 "The file is not a PDF, DOCX, PNG, JPEG or WebP original"로 바뀌었다.
