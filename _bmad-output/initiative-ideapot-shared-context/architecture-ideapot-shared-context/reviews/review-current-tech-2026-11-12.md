# 현재 기술 근거 검토 — 2026-11-12

판정: 보완 필요. D63–D82의 제품 선택은 재논의하지 않았다. 진행 응답의 기술적 실현 가능성은 로컬 Dioxus 0.7.9 소스로 확인했지만, 정책의 30일 상한과 배포 경계에는 실제 근거와 어긋나거나 빠진 계약이 있다.

범위: `a197247..d2b3dc0` architecture 변경 및 현재 checkout의 기술 근거. 아래 `A`는 `_bmad-output/initiative-ideapot-shared-context/architecture-ideapot-shared-context/architecture-ideapot-shared-context.md`, `R`은 `/home/lunarpulse/.cargo/registry/src/index.crates.io-1949cf8c6b5b557f/dioxus-fullstack-0.7.9/src/payloads`다. verified는 기재한 범위의 근거 확인이며 최신 릴리스·실행 성공을 뜻하지 않는다. 빌드·테스트·클러스터·hosted CI 실행은 하지 않았다.

## 발견 사항

### CT-1 — high — OpenAI 30일을 절대 상한으로 승인하는 계약은 현재 약관보다 강하다
- 위치: A:285.
- 문제: 실제 팀 자료 승인 최소 기준이 `abuse 로그 최대 30일 수용`인데 예외가 빠졌다. 이 조건만으로는 현재 provider 조건을 충족하는 승인을 표현하지 못한다.
- 근거: [공식 Data controls](https://developers.openai.com/api/docs/guides/your-data)의 현 문구는 기본 최대 30일 뒤에 `unless longer retention is required by law, or is reasonably necessary to protect our services or any third party from harm`을 둔다. `store:false`는 abuse log 배제 옵션이 아니다. API 기본 학습 미사용 및 ZDR 사전 승인은 여전히 맞다.
- 수정: 2026-10-14 근거를 현재 URL·확인일·위 예외까지 갱신하고, 예외를 포함한 실제 조건이 기존 승인 범위에 들어가는지 운영자가 기록하도록 한다. 이를 수용하지 않은 자료는 AD-11대로 전송하지 않는다.

### CT-2 — medium — TLS reverse proxy 선택·스트리밍 전달 조건이 없다
- 위치: A:170,284.
- 문제: 내부 CA와 TLS 종료 위치만으로는 요청 진행 및 AD-15 알림의 점진 전달을 보장하지 못한다. proxy 제품·버전도 이름이 없다.
- 근거: A:284는 `compose reverse proxy`만 명시한다. Dioxus `R/stream.rs:220-233`은 body stream을 만들지만 중간 proxy 설정은 하지 않는다. [NGINX 공식 proxy_buffering](https://nginx.org/en/docs/http/ngx_http_proxy_module.html#proxy_buffering)은 기본 buffering이 on이며 off 또는 `X-Accel-Buffering` 제어를 설명한다. 이는 NGINX 채택 주장이 아니라 실제 가능한 전달 장애의 근거다. `docker-compose.yml:51`의 `COOKIE_SECURE` 기본값은 false이고 `crates/server/src/auth.rs:63-65`가 이 값으로 Secure를 붙인다.
- 수정: 소유 epic에서 proxy·버전, 내부 CA 신뢰 배포/갱신, 외부 Host 유지, upstream 직접 노출 차단, 파일럿 COOKIE_SECURE=true, 응답 buffering·cache·압축/flush·idle timeout 정책을 명시한다. 실제 TLS 경유 연결에서 최종 결과 이전 진행 수신과 AD-15 유지가 acceptance여야 한다.

### CT-3 — medium — 연결 해제 뒤 commit 불변은 streaming API만으로 성립하지 않는다
- 위치: A:170.
- 문제: `연결이 끊겨도 작업의 commit 결과는 달라지지 않는다`를 요구하지만 요청 body와 작업 수명의 분리, 전송 실패 시 작업 처리 규칙이 없다. 구현자가 body에 묶인 stream을 택하면 계약이 갈릴 여지가 있다.
- 근거: `R/stream.rs:120-145`는 임의 stream과 별도 spawn 두 경로를 제공한다. `R/sse.rs:274-290`도 callback을 background spawn하지만 완료 반환값 R을 결과 항목으로 보내지 않는다. `[INFERENCE]` body 수명에 작업을 붙이거나 send 실패에 `?`로 중단하면 commit 이전 disconnect가 작업을 중단할 수 있다. 현재 앱의 신규 진행 구현 동작을 관찰한 주장은 아니다.
- 수정: 작업은 response 소비와 독립된 서버 소유 실행으로 정의하고, 진행 수신자 소멸은 commit 경로의 취소 사유가 아니라고 고정한다. 최종 결과는 명시적인 terminal DTO로 보내고, disconnect 전후 결과 조회·작업 식별/중복 방지는 기존 명령 계약과 연결한다.

### CT-4 — medium — Stack의 Dioxus·Tokio 버전이 lockfile과 다르다
- 위치: A:179,184.
- 문제/근거: 표는 Tokio 1.53.3 / Dioxus 0.7.10이나 `Cargo.lock:7278-7279`는 1.52.3, `Cargo.lock:1569-1570,1739-1740`은 dioxus와 dioxus-fullstack 모두 0.7.9다. `Cargo.toml:31-32`의 `0.7`은 정확한 0.7.10 pin도 아니다. 0.7.9 소스에서 확인한 기능을 0.7.10 실행 근거로 읽으면 안 된다.
- 수정: 표를 실제 lock 기준으로 고치거나, 의도한 업그레이드를 별도 변경으로 완료한 뒤 표와 근거를 함께 갱신한다. 최신 버전 여부와 현재 사용 버전을 구분한다.

### CT-5 — medium — PostgreSQL 고정 버전 주장과 기본 compose가 다르다
- 위치: A:183,293; .github/workflows/ci.yml:87-88.
- 문제/근거: 표와 conformance 설명은 PostgreSQL 18.6을 전제로 하고 CI는 compose와 동일 exact pin이라고 쓰지만 `docker-compose.yml:19`는 `postgres:18`이다. 반면 `.github/workflows/ci.yml:93`은 18.6, `k8s/postgres.yaml:74`는 18.6+digest다.
- 수정: 기본 compose도 승인된 18.6 tag/digest로 맞추거나 환경별 버전 차이를 명시하고 동일성 주장을 제거한다. D81의 이미지 tag 고정 계약에도 연결한다.

## 기술·주장별 확인 목록

| 기술/주장 | 상태 | 근거 및 한계 |
|---|---|---|
| Rust 1.99.0 | verified (저장소 pin) | `rust-toolchain.toml:1-3`, `.github/workflows/ci.yml:19-21`. 실제 설치/최신 릴리스는 not verified. |
| Tokio 1.53.3 | stale (현재 사용 버전 표) | 실제 lock 1.52.3, `Cargo.lock:7278-7279`; CT-4. |
| Axum 0.8.9 | verified (lock) | `Cargo.lock:326-327`; Dioxus stream도 Axum body 응답 사용. |
| Turso 0.8.3 | verified (정확 의존성/lock) | `Cargo.toml:76`, `Cargo.lock:7676-7677`. multiprocess WAL·동등성 실행 결과는 이번에 not verified. |
| SQLx 0.9.0 | verified (lock) | `Cargo.lock:6621-6622`, `Cargo.toml:75`. |
| PostgreSQL 18.6 | verified (CI·k8s 선언), stale (기본 compose 고정 주장) | `.github/workflows/ci.yml:93`, `k8s/postgres.yaml:74`, CT-5. |
| Dioxus fullstack 0.7.10 | stale (사용 버전) | 실제 0.7.9; CT-4. |
| 시작 HTTP 요청 응답으로 typed progress+final | verified (0.7.9 API 능력) | `R/stream.rs:44-54`의 `JsonStream<T>`, `120-149` 생성/next, `220-233` Serialize 항목별 framing/body stream. enum `Progress{code,elapsed}` / `Finished{result}` / terminal failure 같은 단일 T로 전달 가능. 최종 결과는 마지막 항목이지 함수가 나중에 돌려주는 별도 HTTP 응답이 아니다. EOF만으로 성공 판정하면 안 된다. wire DTO 구체 구현은 not verified. |
| HTTP chunk를 항목 경계로 사용 | 부적합 확인 | `R/stream.rs:19-29,44-54`: transport가 합치거나 나눈다. raw TextStream 대신 JsonStream framing 등 항목 경계 보존 필요. `stream.rs:89-99`의 HTTP2/3 제약은 streaming **입력** 설명이며 일반 유한 요청의 출력 streaming 제약으로 확대하면 안 된다. |
| Dioxus SSE 대안 | verified (라이브러리 능력만) | `R/sse.rs:270-325,393-405`: typed JSON, 15초 keepalive. 이를 AD-15 전역 채널로 진행을 옮기라는 뜻은 아니다. 시작 응답의 media type 선택과 AD-15 채널 분리를 문서화하면 혼동을 막는다. |
| disconnect 뒤 작업 지속 | not verified (계약 구현) | 라이브러리 가능성과 애플리케이션 수명 보장은 별개; CT-3. |
| object_store 0.14.2 S3 | verified (의존성/lock/adapter) | `Cargo.toml:87-88`, `Cargo.lock:4690-4691`, `crates/adapters/src/s3_blob.rs:275-329`. |
| RustFS 1.0.4 suite/e2e | verified (동일 tag+digest 선언) | `.github/workflows/ci.yml:105-106`, `docker-compose.yml:122`. 실제 해당 이미지 pull·실행은 not verified. |
| RustFS versioning/object-lock/default-retention 거부 | verified (코드·테스트 정의) | `crates/adapters/src/s3_blob.rs:282-329`: 서명 요청 실패, Enabled와 Suspended, object lock·retention 거부. `crates/adapters/tests/s3_blob_store.rs:198-285`에 거부 테스트. 실행하지 않았다. [RustFS Object Lock 공식 문서](https://docs.rustfs.com/en/administration/data/object/object-lock)는 version별 보존/삭제 방지를 확인한다. |
| RustFS on k3d | not verified (실제 배포/버전) | A:294 자체가 endpoint·DF-8을 파일럿 배포 때 기록한다고 명시. 저장소 `k8s/postgres.yaml:1,74`는 PostgreSQL용이므로 RustFS 배포 근거가 아니다. [공식 Kubernetes upgrade](https://docs.rustfs.com/en/operations/upgrade/kubernetes)는 Kubernetes 관리 경로의 존재만 확인; 실제 호스트 상태는 확인하지 않았다. 정직한 deferred이며 완료 주장으로 바꾸면 안 된다. |
| Docker/Compose 단일 호스트·내부 CA HTTPS | verified (선택/Compose 존재), not verified (HTTPS 구현) | `docker-compose.yml`, A:171,284. proxy 미선정과 운영 조건은 CT-2. |
| GitHub Actions hosted CI | verified (워크플로 존재), not verified (실행/비공개 설정) | `.github/workflows/ci.yml:3-7,14-23,84-141`, `determinism.yml:3-7,14-23,105-121`. PR/push와 Ubuntu/macOS job 존재. 비공개 저장소 설정·hosted run 성공·branch protection은 파일로 입증되지 않는다. A:293의 hosted 실행 미관찰 표현은 적절하다. |
| Playwright Test 1.64.1 / TypeScript 테스트 | verified (의존성 pin) | `e2e/package.json:8-9`, `e2e/package-lock.json:14-20`. 새 경험 단언의 구현·테스트 실행은 not verified. |
| gpt-6-luna 존재/선택 | verified (공식 모델명·저장소 기본값) | [공식 Data controls 모델 지원 절](https://developers.openai.com/api/docs/guides/your-data#which-models-and-features-are-eligible-for-data-residency), `docker-compose.yml:50`. 해당 계정 호출 권한·실제 호출은 not verified. |
| OpenAI 기본 학습 미사용 | verified (현재 공식 문구) | [Data controls](https://developers.openai.com/api/docs/guides/your-data): 명시 opt-in 제외. 2026-10-14 당시 페이지 원문은 이번에 복구하지 않았다. |
| OpenAI abuse 로그 절대 최대 30일 | stale/불완전 | 현재 공식 문구에 법률·위해 방지 예외 존재; CT-1. |
| store:false·호스팅 도구 미사용·ZDR 사전 승인 | verified (공식 설정 의미), not verified (현재 요청 구현 전체) | 같은 공식 문서는 responses의 store=true/default application state와 abuse 로그를 구분하고 ZDR 승인을 요구. store:false가 무보존 전체 보장은 아님. prompt cache 등 별도 application state 조건도 승인 시 함께 확인 필요. |
| OpenTelemetry 0.33.1 계열·http-proto | verified (의존성/lock) | `Cargo.toml:50-55`, `Cargo.lock:4747-4828`. 민감 span 속성 거부 processor의 완전성은 이번 범위에서 not verified. |
| tracing-opentelemetry 0.34.0 / tracing-subscriber 0.3.23 / prometheus 0.14.0 | verified (lock) | `Cargo.lock:7554-7555,7570-7571,5333-5334`. |
| Grafana LGTM 0.38.0 | verified (Compose 선언) | `docker-compose.yml:378-380`; 실제 운영 수집·알림은 not verified. |
| Argon2id·UUIDv7·SHA-256·serde | 부분 verified | 관련 crate는 `crates/adapters/Cargo.toml:39`, `Cargo.toml:64-65,83-84`에 존재. 알고리즘/형식 구현 전 경로를 이번에 검증하지 않아 세부 준수는 not verified. |
| OIDC·검색/graph/memory provider | not verified (채택 제품 없음) | A:287은 파일럿 제외를 명시하므로 임의 제품 적합성을 주장하지 않음. |

## 결론

critical 0 / high 1 / medium 4 / low 0. 모든 버전의 최신성이나 과거 승인 당시 실제 조사 수행까지 입증할 수는 없다. lock·소스·선언·현재 공식 정책을 분리해 기록했다. 가장 중요한 보완은 provider 보존 예외를 승인 계약에 반영하고, proxy와 disconnect 경계까지 스트리밍 계약을 닫는 것이다.
