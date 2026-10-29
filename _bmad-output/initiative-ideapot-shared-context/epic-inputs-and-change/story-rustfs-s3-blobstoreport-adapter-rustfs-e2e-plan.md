---
title: 'RustFS S3 BlobStorePort adapter와 RustFS e2e 프로필'
type: 'feature'
ticket: '4'
created: '2026-10-28'
status: 'built'
baseline_revision: 'c66c10316d3b8dd8fc1cddf97abc73fac3a41ab1'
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
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/epic-inputs-and-change/story-ad-12-plan.md'
warnings: ['oversized']
deferred: []
---

<intent-contract>

## Intent

**Problem:** 첨부 바이트는 메모리와 로컬 파일에만 저장된다. AD-12가 정한 S3 구현(RustFS, `object_store` 0.14.2)도, bucket 설정 검사도 없다. 그래서 첨부 수명 suite가 실제 객체 저장소에서 검증되지 않는다.

**Approach:**

- adapters `s3` feature에 `object_store` 기반 `BlobStorePort`를 구현한다.
- 시작할 때 bucket versioning·object lock·기본 retention을 서명된 S3 요청으로 읽는다. 하나라도 켜져 있거나 읽을 수 없으면 시작을 거부한다.
- 공유 blob factory로 server·CLI·daemon이 `local`과 `s3` 중 하나를 고른다.
- 버전과 digest를 고정한 RustFS compose 서비스로 PG·Turso e2e 프로필의 blob 저장을 옮긴다.
- 3.2 `BlobStorePort` suite와 3.3 첨부 수명 suite를 RustFS에서 돌리고 CI conformance job에 넣는다.

## Boundaries & Constraints

**Always:**

- 쓰기는 `PutMode::Create`(조건부 생성)로 한다. 같은 key에 같은 바이트면 성공이고 다른 바이트면 `Integrity`다.
- 읽기는 digest와 크기를 검증한다. 없는 key 읽기는 `Missing`, 없는 key 삭제는 성공이다(기존 port 계약).
- digest는 SHA-256 소문자 hex이며 ETag는 쓰지 않는다.
- 시작 검사(AD-12)는 아래 경우에 시작을 거부하고 이유를 명확히 보고한다.
  - GetBucketVersioning이 `Enabled`·`Suspended`
  - object lock 구성이 있거나 기본 retention이 있음
  - 설정을 읽을 수 없음
- legal hold·retention은 객체 단위다. object lock이 꺼진 bucket에서는 걸 수 없으므로 object lock 검사로 함께 막는다.
- 설정 조회는 `object_store`가 공개한 서명 기능(`AwsAuthorizer`, HTTP client)으로 한다. AWS SDK를 새로 들이지 않는다.
- 시작 검사와 요청은 짧은 timeout과 retry 상한을 쓴다.
- bucket 생성은 dev·e2e용 명시 명령으로만 한다. server·daemon은 bucket을 만들지 않고 검사만 한다.
- 자격 증명은 env로 받으며 로그와 오류에 쓰지 않는다.
- RustFS 이미지는 tag와 digest로 고정한다(`rustfs/rustfs:1.0.4@sha256:ed9210d6411d77ffceb70d94b964a3cb7d225983368bc25bebe01e995293dcc2`).
- 새 의존성은 기존 라이선스 허용 목록 안에서만 쓴다. NOTICE를 다시 생성한다.

**Never:**

- 사용자 네트워크 endpoint·버전 확정(DF-8)은 하지 않는다. 기본 `app`·`daemon` 프로필은 local을 유지한다.
- presigned URL을 쓰지 않는다.
- content-hash 중복 제거를 하지 않는다.
- 삭제 완료 판정(AD-4 객체 버전 확인, epic 8)은 하지 않는다.
- 새 라이선스를 수용하지 않는다(사용자 결정 필요).
- 기존 local·memory 동작을 바꾸지 않는다.

## I/O & Edge-Case Matrix

| Scenario | Input / State | Expected Output / Behavior | Error Handling |
|----------|--------------|---------------------------|----------------|
| 정상 suite | versioning·object lock 없는 RustFS bucket | `BlobStorePort` suite와 수명 suite가 통과하고, 수명 transcript가 메모리 blob과 동일하다 | 오류 없음 |
| 같은 key 다른 바이트 | 기존 key에 다른 바이트 put | 저장 내용 불변 | `Integrity` |
| 변조된 객체 | 저장 후 raw로 다른 바이트를 덮어씀 | get 거부 | `Integrity` |
| 없는 key | get / delete | get은 `Missing`, delete는 성공 | 정의대로 |
| versioning 켜진 bucket | `Enabled` 또는 `Suspended` | 시작 거부 | 이유 포함 오류 |
| object lock bucket | lock 구성 또는 기본 retention | 시작 거부 | 이유 포함 오류 |
| 설정 읽기 실패 | 잘못된 자격 증명·endpoint 불가 | 시작 거부(fail-fast) | 이유 포함 오류, 자격 증명 비노출 |
| 없는 bucket | bucket 미생성 | 시작 거부 | 생성 명령을 안내 |
| e2e 회귀 | RustFS를 쓰는 PG·Turso compose 프로필 | 전체 등록 spec 통과(첨부 spec 포함) | 오류 없음 |

</intent-contract>

## Code Map

- **port·suite**
  - `crates/application/src/ports/blob_store.rs:11-47`: `BlobStoreError{Missing,Integrity,Storage}`, put·get·delete 의미.
  - `crates/application/src/testkit/conformance/blob_store.rs:18`: `blob_store_conformance_suite(store, seed)`. 머리 주석은 "entry 4 adds S3"다.
  - `testkit/conformance/attachment_lifecycle.rs:239`: `run(h, blobs) -> String`.
  - 메모리 기준은 `MemoryPersistenceHarness::default()`와 `MemoryBlobStore`다. race·crash 시나리오에는 multi-thread runtime이 필요하다.
- **구현 패턴**
  - `crates/adapters/src/local_blob.rs`: `BLOB_DIR_ENV`, `new`/`from_env`, 오류 매핑.
  - `crates/adapters/tests/local_blob_store.rs`: suite 2회, 수명 transcript를 메모리와 `assert_eq!`, 변조 테스트.
  - `crates/adapters/Cargo.toml:8-18,59-62`: features와 `[[test]]` 형식. `local_fs` gate는 `lib.rs:34-38`에 있다.
- **object_store 0.14.2**
  - edition 2024, MIT/Apache-2.0
  - `default-features = false, features = ["aws"]`. `aws`는 reqwest 0.13·rustls·aws-lc-rs를 가져온다.
  - aws-lc-sys는 C compiler만 필요하고(non-FIPS) 라이선스가 허용 목록에 맞는다(조사 결과). 라이선스 gate로 확인한다.
  - builder:

    ```
    AmazonS3Builder::new().with_endpoint(..).with_bucket_name(..)
      .with_access_key_id(..).with_secret_access_key(..)
      .with_region("us-east-1").with_allow_http(true)
    ```

    path-style이 기본이다. 기본 retry는 10회/180s이므로 짧게 바꾼다.
  - API는 `ObjectStoreExt`의 put·get·head·delete다.
    - `PutMode::Create`는 `If-None-Match: *`를 보내고, 이미 있으면 `Error::AlreadyExists`다.
    - `NotFound`는 get에서 `Missing`이 된다.
    - delete는 없는 key도 `Ok`다.
  - 서명: `object_store::aws::{AwsAuthorizer, AwsCredential}`, `object_store::client::{HttpClient, HttpRequest, ReqwestConnector, ClientOptions}`
    - `?versioning`과 `?object-lock` query도 서명된다.
    - XML은 lock에 이미 있는 quick-xml 0.41로 읽거나 `<Status>`·`<ObjectLockEnabled>`·`<DefaultRetention>`만 확인한다.
- **RustFS 1.0.4** (Apache-2.0)
  - port 9000(S3)이며 console 9001은 `RUSTFS_CONSOLE_ENABLE=false`로 끈다.
  - 자격 증명은 `RUSTFS_ACCESS_KEY`/`RUSTFS_SECRET_KEY`, 저장소는 `RUSTFS_VOLUMES=/data`(uid 10001)다.
  - health: `curl -fsS http://127.0.0.1:9000/health/ready`
  - GetBucketVersioning과 GetObjectLockConfiguration을 지원한다. 구성이 없으면 404 `ObjectLockConfigurationNotFoundError`다.
  - object lock은 bucket 생성 때 켜거나, versioning을 켠 뒤에만 켤 수 있다.
  - bucket을 자동으로 만들지 않는다.
- **composition**
  - `crates/server/src/main.rs:191-196`(`LocalBlobStore::from_env`), `crates/cli/src/main.rs:188,711`, `crates/daemon/src/main.rs:14,39`
  - 세 곳을 공유 factory로 바꾼다.
  - server features는 `pg,render,llm,turso,local_fs`, CLI는 `pg,turso,local_fs`다.
  - daemon은 AC4 guard(`xtask/src/main.rs:621-669`, `STORAGE` :657)를 받는다.
- **compose·문서**
  - `docker-compose.yml` blob env(anchor `&app-env` :38, `app-e2e` :120, `seed` :148, `playwright` :182, `app-e2e-turso` :213, `playwright-turso` :245)와 volume들
  - `.env.example:16-20`
  - README blob·e2e·conformance 절(:117,:309,:382,:410,:495,:511,:523,:569,:602,:689)
  - architecture Stack 표(:183)와 RustFS 이연 행(:291)
- **CI**
  - `.github/workflows/ci.yml` conformance job에 PG 18.6 service와 `DATABASE_URL`이 있다.
  - `determinism.yml:75-89`는 deny 0.19.9와 about 0.9.0으로 NOTICE drift를 검사한다.
- **수정 금지**
  - port 계약, 수명 suite 의미와 transcript 줄
  - 기존 migration
  - 기본 프로필의 local blob
  - `COMPLETED_THROUGH_EPIC`

## Tasks & Acceptance

**Execution:**
- [x] `Cargo.toml`(workspace dependency), `crates/adapters/Cargo.toml`, `crates/adapters/src/lib.rs`, `crates/adapters/src/s3_blob.rs` -- `s3` feature에 `S3BlobStore`를 구현한다.
  - `S3Settings{endpoint, bucket, region, access_key_id, secret_access_key, allow_http}`의 `from_env`. env 이름은 `IDEAPOT_S3_*`다.
  - `connect`가 bucket 검사를 통과한 뒤에만 store를 돌려준다.
  - put(Create, AlreadyExists면 바이트 비교), get(digest·크기 검증), delete를 구현한다.
  - `inspect_bucket`은 versioning·object lock·retention을 서명 요청으로 읽어 거부 이유를 낸다.
  - `create_bucket`은 dev·e2e 전용이다.
  - 짧은 retry·timeout을 쓰고 자격 증명을 표시하지 않는다.
- [x] `crates/adapters/src/blob_backend.rs`, `crates/server/{Cargo.toml,src/main.rs}`, `crates/cli/{Cargo.toml,src/main.rs}`, `crates/daemon/{Cargo.toml,src/main.rs}`, `xtask/src/main.rs` -- 공유 factory를 만든다.
  - `blob_store_from_env() -> Result<Arc<dyn BlobStorePort>, String>`가 `IDEAPOT_BLOB_BACKEND`(기본 `local`, `s3`)를 본다.
  - 세 composition root가 이 factory를 쓴다.
  - CLI에 `blob-bucket create` 명령(설정 bucket 생성, 이미 있으면 성공)을 둔다.
  - AC4 허용 목록에 `s3`를 더한다.
- [x] `crates/adapters/tests/s3_blob_store.rs`, `crates/adapters/Cargo.toml`(`[[test]]` required-features `s3`) -- RustFS 테스트를 만든다.
  - `#[ignore]`, `IDEAPOT_S3_TEST_ENDPOINT`·자격 증명 env가 필요하다.
  - 실행마다 고유 bucket을 만들고 지운다.
  - `BlobStorePort` suite 2회, 수명 suite transcript == 메모리 transcript, raw 덮어쓰기 변조 → `Integrity`.
  - versioning `Enabled`·`Suspended` bucket, object lock bucket, 잘못된 자격 증명, 없는 bucket이 모두 `connect` 거부임을 확인한다.
- [x] `docker-compose.yml`, `.env.example`, `README.md` -- compose와 문서를 바꾼다.
  - 고정 RustFS 서비스(e2e·turso-e2e 프로필, health, 전용 volume)를 둔다.
  - bucket을 만드는 one-shot `rustfs-init`(`ideapot-cli blob-bucket create`)을 둔다.
  - `app-e2e`, `seed`, `playwright`, `app-e2e-turso`, `playwright-turso`를 `IDEAPOT_BLOB_BACKEND=s3`와 RustFS env, init 완료 의존으로 바꾼다.
  - 기본 `app`·`daemon`은 local을 유지한다.
  - S3 env·bucket 생성·테스트 실행법을 문서화한다.
- [x] `.github/workflows/ci.yml` -- conformance job에 RustFS service(고정 이미지, health)와 `cargo test -p ideapot-adapters --features s3 --test s3_blob_store -- --ignored` 단계를 추가한다.
- [x] `_bmad-output/initiative-ideapot-shared-context/architecture-ideapot-shared-context/architecture-ideapot-shared-context.md` -- Stack 표에 `RustFS (첨부 suite·e2e) | 1.0.4`를 더하고, RustFS 이연 행에 suite·e2e 고정 버전 적용을 기록한다.
- [x] `about.toml`, `deny.toml`(필요 시 clarify만), `NOTICE` -- 새 의존성 라이선스를 확인하고 NOTICE를 재생성한다. 허용 목록 밖 라이선스가 나오면 구현을 멈추고 보고한다.

**Acceptance Criteria:**
- Given 버전 고정 로컬 RustFS, when `s3_blob_store`를 실행하면, then `BlobStorePort` suite·수명 suite·변조·설정 거부 테스트가 모두 통과한다.
- Given RustFS를 쓰는 PG compose e2e 프로필, when 전체 spec을 돌리면, then 첨부 spec을 포함해 모두 통과하고 등록한 PDF 원본이 RustFS bucket에 있다.
- Given RustFS를 쓰는 Turso compose e2e 프로필, when 전체 spec을 돌리면, then 같은 결과로 통과한다.
- Given versioning을 켠 bucket을 가리키는 server, when 시작하면, then 이유를 보고하며 시작하지 않는다.
- Given 수정된 CI conformance job 명령, when 로컬 RustFS와 PG 18.6에서 실행하면, then exit 0이다. hosted 실행은 remote 확보 후로 미룬다.
- Given 라이선스 gate, when deny와 NOTICE diff를 돌리면, then exit 0이다.

## Implementation Notes

- 구현은 Opus subagent가 했다. 계획과 다른 점과 결정은 다음과 같다.
  - XML은 quick-xml을 들이지 않고 `<Status>`·`<ObjectLockEnabled>`·`<DefaultRetention>`·`<Code>`만 문자열로 읽는다. 오류 보고에는 S3 `<Code>`와 HTTP status만 쓴다(응답 본문은 쓰지 않는다).
  - `bucket_request`(서명된 bucket 단위 요청)를 공개한다. `inspect_bucket`·`create_bucket`과 테스트의 versioning·object lock bucket 준비가 함께 쓴다. transport 오류·5xx는 최대 2회 재시도한다.
  - 요청 한도: connect 3s, 요청 30s, object_store retry 2회·20s. `IDEAPOT_S3_ALLOW_HTTP=true` 없이 `http://` endpoint는 설정 오류다. region 기본값은 `us-east-1`이다.
  - 자격 증명 redaction은 외부(object_store·transport) 오류 문자열에만 적용한다. 직접 만든 메시지에는 자격 증명이 들어가지 않는다.
  - `blob_backend`는 `local_fs`와 `s3`가 모두 켜졌을 때만 컴파일된다. CLI seed는 자료마다 factory를 호출한다(기존 위치 유지).
  - 테스트 자격 증명 env는 `IDEAPOT_S3_TEST_ACCESS_KEY_ID`·`IDEAPOT_S3_TEST_SECRET_ACCESS_KEY`다. RustFS에서 object lock bucket은 versioning `Enabled`를 함께 보고하므로 그 테스트는 두 이유 중 하나를 받아들인다.
  - compose는 프로필마다 RustFS를 따로 둔다: `rustfs`·`rustfs-init`(e2e, volume `rustfs-e2e-data`)와 `rustfs-turso`·`rustfs-turso-init`(turso-e2e, volume `rustfs-turso-e2e-data`). `turso-e2e down -v`가 PG e2e 원본을 지우지 않게 하려는 것이다. 쓰지 않게 된 `blobs-e2e` volume은 지웠다. RustFS 자격 증명은 `.env`의 `IDEAPOT_E2E_S3_ACCESS_KEY_ID`(기본 `ideapot-e2e-key`, redaction이 bucket 이름을 가리지 않게 bucket 이름과 다르게 둔다)·`IDEAPOT_E2E_S3_SECRET_ACCESS_KEY`(필수)다.
  - `s3`만 켠 adapters 빌드에서 `auth.rs`의 PG·Turso 전용 helper 4개가 dead code 경고를 내 `clippy --features s3 -D warnings`가 실패했다. 그 helper들에 `#[cfg(any(feature = "pg", feature = "turso"))]`를 붙였다.
  - 새 라이선스는 없다(deny `licenses ok`). NOTICE에 object_store·reqwest 0.13·aws-lc-rs/sys·crc-fast 등 20개 crate가 추가됐다.

- 리뷰 patch(2026-10-28):
  - `put`의 AlreadyExists 뒤 객체가 없으면 재시도 가능한 `Storage`로 보고한다.
  - payload 복사를 없애고 기존 객체를 `reference.matches`로 비교한다.
  - `S3BlobStore`의 수동 `Debug`는 endpoint·bucket·region만 출력한다.
  - 테스트의 `prepare`를 같은 panic 보호 구간에서 돌린다.
  - e2e 기본 access key id를 `ideapot-e2e-key`로 바꿨다.
- 구현 subagent가 로컬 `.env`(커밋 대상 아님)에 `IDEAPOT_E2E_S3_SECRET_ACCESS_KEY`를 넣고 access key id를 갱신했다. compose의 `:?` 필수 변수 관례(POSTGRES_PASSWORD·CURSOR_KEY와 같음)를 따른다.

## Plan Change Log

## Review Triage Log

### 2026-10-28 — Review pass
- verdicts: 5 findings — high 0, medium 1, low 4, false 0, maybe-false 0
- findings:
  - `[medium]` `[patch]` `s3_blob.rs` `put`: 409/AlreadyExists 뒤 읽기가 `None`이면 `Integrity`("different bytes")로 잘못 보고해 같은 바이트 재-put 계약을 깸 — `None`은 재시도 가능한 `Storage`로 바꿈. `Integrity`는 저장 바이트가 있고 다를 때만.
  - `[low]` `[patch]` `S3BlobStore` derive `Debug`가 내부 `AmazonS3`를 통해 access key id를 출력할 수 있음 — 수동 `Debug`(endpoint·bucket·region).
  - `[low]` `[patch]` put마다 파일 전체 복사 — `bytes`를 payload로 이동하고 `reference.matches`로 비교.
  - `[low]` `[patch]` 테스트 `with_bucket`이 `prepare` panic 시 bucket을 남김 — `prepare`·`body`를 같은 보호 구간에서 실행하고 항상 `remove_bucket`.
  - `[low]` `[patch]` e2e 기본 access key id가 bucket 이름과 같아 redaction이 오류 URL의 bucket을 가림 — 기본값을 `ideapot-e2e-key`로 바꿈(compose·`.env.example`·README).
  - 검증: patch 뒤 gate 전체 통과(아래 Auto Run Result).

## Design Notes

- **설정 조회:** `object_store`에는 bucket 설정 API가 없다. 같은 crate의 `AwsAuthorizer`로 `GET /{bucket}?versioning`과 `GET /{bucket}?object-lock`에 서명해 보낸다.
  - versioning: `<Status>`가 없거나 비어 있으면 통과, `Enabled`나 `Suspended`면 거부다.
  - object lock: 404 `ObjectLockConfigurationNotFoundError`면 통과, `ObjectLockEnabled=Enabled`이거나 `DefaultRetention`이 있으면 거부다.
  - 그 밖의 오류는 확인 불가로 보고 거부한다.
- **bucket 생성:** 운영에서 bucket을 만드는 것은 운영자 결정이다. 그래서 server·daemon은 만들지 않는다. 생성은 e2e init과 테스트의 명시 명령으로만 한다.

## Verification

**Commands:** (`set -o pipefail`, run-owned 로그, `RUST_LOG` 해제, 공유 `CARGO_TARGET_DIR=/mnt/build/cargo`)
- `cargo fmt --check`; `cargo clippy --workspace --all-targets --features ideapot-adapters/pg -- -D warnings`; `cargo clippy -p ideapot-adapters --features s3 --all-targets -- -D warnings` -- expected: exit 0
- `cargo test --workspace` -- expected: exit 0
- 로컬 RustFS 고정 이미지에서 `IDEAPOT_S3_TEST_ENDPOINT=… cargo test -p ideapot-adapters --features s3 --test s3_blob_store -- --ignored` -- expected: exit 0
- `DATABASE_URL=… cargo xtask conformance`; `cargo xtask verify` -- expected: exit 0
- `docker compose --profile e2e run --rm --build playwright`; `docker compose --profile turso-e2e down -v && docker compose --profile turso-e2e run --rm --build playwright-turso` -- expected: 전체 spec 통과
- 수동 smoke: versioning을 켠 bucket으로 server를 띄워 거부 메시지를 확인하고, e2e 뒤 RustFS bucket에서 등록 PDF 객체를 확인한다.
- 라이선스 deny와 NOTICE diff -- expected: exit 0

## Auto Run Result

- **요약:** adapters `s3` feature에 `object_store` 0.14.2 기반 `S3BlobStore`를 구현했다.
  - 조건부 생성 쓰기, digest·크기 검증 읽기, idempotent 삭제를 한다.
  - 시작 시 서명 요청으로 bucket versioning·object lock·기본 retention을 읽는다. 하나라도 켜져 있거나, 읽을 수 없거나, bucket이 없으면 시작을 거부한다.
  - 공유 `blob_store_from_env`(`IDEAPOT_BLOB_BACKEND=local|s3`)로 server·CLI·daemon이 저장소를 고른다. CLI에 `blob-bucket create`를 추가했다.
  - 고정 RustFS 1.0.4(tag + digest)를 PG·Turso e2e 프로필별로 두었다. CI conformance job에 RustFS 단계를 추가했다.
- **변경 파일:**
  - `crates/adapters/src/{s3_blob.rs,blob_backend.rs,lib.rs,auth.rs}`, `crates/adapters/tests/s3_blob_store.rs`
  - adapters·server·CLI·daemon `Cargo.toml`과 composition
  - xtask AC4
  - `docker-compose.yml`·`.env.example`·README·`ci.yml`
  - architecture Stack·이연 행
  - `Cargo.lock`·NOTICE
- **리뷰:** quick lens 5건. patch 5건(medium 1, low 4)이며 deferred·기각은 없다. 이번 패스에서 patch한 항목은 high 0, medium 1, low 4다.
- **follow-up 리뷰 권장:** false. high patch가 없고 medium patch는 1건뿐이다.
- **검증(orchestrator, `/tmp/ideapot-34-gates-run2`):**
  - fmt 0, clippy workspace 0, clippy `--features s3` 0
  - workspace test 0(7806s, 다른 프로젝트 빌드로 host load average 약 600)
  - `local_blob_store` 0
  - `s3_blob_store` 8 passed: 고정 RustFS 1.0.4 run-owned 컨테이너
  - PG ignored 0, `xtask conformance` 0(세 transcript 동일), `xtask verify` 0(AC4 포함)
  - wasm build 0. wasm clippy는 baseline부터의 deferred 실패(`live_updates.rs:160`)다.
  - 라이선스 deny와 NOTICE diff 0
  - RustFS PG compose e2e 21 passed, RustFS Turso compose e2e 21 passed
- **수동 smoke(orchestrator, 실제 CLI·daemon, run-owned RustFS):**
  - `ideapot-cli blob-bucket create`가 두 bucket을 만들었다.
  - 정상 bucket에서 `ideapot-daemon --once`는 exit 0이었다.
  - versioning `Enabled` bucket에서는 exit 1로 "bucket versioning is Enabled…"를 보고했다.
  - 없는 bucket에서는 exit 1로 "create it with `ideapot-cli blob-bucket create`"를 보고했다.
  - 세 로그 모두 secret이 나오지 않았다.
  - server 시작 거부와 e2e bucket 안의 등록 PDF 객체 확인은 구현 subagent가 리뷰 patch 전에 실행했다. patch는 거부 경로와 put 성공 경로를 바꾸지 않았다.
- **잔여 위험:**
  - aws-lc-sys가 C 빌드 의존성으로 들어왔다.
  - compose 명령은 이제 `.env`에 `IDEAPOT_E2E_S3_SECRET_ACCESS_KEY`가 필요하다.
  - hosted CI는 remote 확보 시까지 미실행이다.
  - 사용자 네트워크 RustFS endpoint(DF-8)는 파일럿 배포 단계다.
