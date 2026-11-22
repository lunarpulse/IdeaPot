---
title: '팀 발표와 합성 사안 내부 사용 1회차: SM-C1·SM-C2 확인 기록'
type: 'chore'
ticket: '14'
hitl: true
created: '2026-11-21'
status: done
baseline_revision: '355740f2c779af9bd537bcb8c06d2cf7b3e1bfbd'
route: 'full'
route_source: 'auto'
risk: 'medium'
review: ''
review_source: ''
lenses_ran: []
review_loop_iteration: 0
followup_review_recommended: false
context:
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/epic-experience-conformance/epic-experience-conformance.md'
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/epic-experience-conformance/tickets.toml'
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/prd-ideapot-shared-context/prd-ideapot-shared-context.md'
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/spec-ideapot-shared-context/spec-ideapot-shared-context.md'
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/ux-ideapot-shared-context/EXPERIENCE.md'
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/forge-ideapot-shared-context/decisions.md'
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/deferred-work.md'
  - '{project-root}/docs/demo-presentation.md'
warnings: ['oversized']
deferred: []
---

표기: **"확인(HEAD)"**는 커밋 `1e15aa2`(엔트리 13 완료, 엔트리 1–13·15–22 전부 done; 13의 구현 커밋 `1240963` 뒤로는 계획 문서만 커밋)에서 `git show HEAD:`·`git grep`으로 확인한 이름·줄이다. **"plan-only"**는 이 엔트리가 새로 만드는 이름(파일, fixture 키, 계정 handle, 환경 변수 이름, compose 프로젝트 이름)뿐이다. 줄 번호는 길잡이이고 **찾을 때는 이름으로 찾는다**. 이 엔트리는 **hitl**이다: 준비(T1–T6)와 dry-run은 오케스트레이터가 혼자 하고, 발표·내부 사용(T8)은 사용자와 팀이 하며, 그 사이에 사용자 체크포인트(C1)가 있다. 제품 코드는 바꾸지 않는다. 시작 HEAD가 `1e15aa2`가 아니고 그 사이에 `crates/`·`e2e/`·`Dockerfile`·`docker-compose.yml`이 바뀌었으면 dry-run(T6)을 처음부터 다시 하고 차이를 Plan Change Log에 적는다.

<intent-contract>

## Intent

**Problem:** epic의 E10·Done when 6("합성 사안 내부 사용과 팀 발표를 마치고 참가자의 SM-C1·SM-C2 확인 결과가 기록돼 있다")은 사람이 직접 해야만 채워진다. SM-C1은 PRD :252 "필요한 정보 파악에 쓰는 시간·읽기 부담·불필요한 질문과 알림이 늘지 않는지 당사자에게 확인. 질문 수·공개량을 늘려 SM-1을 달성하지 않음", SM-C2는 PRD :253 "요약 때문에 중요한 이견·불확실성·근거 접근의 한계가 사라지지 않았는지 검토. 분량 감소만으로 SM-C1을 달성하지 않음"이고, spec Success signal :164(두 번째 마일스톤, D69)와 change §4.1 S-7·부록 12.14가 이 엔트리를 요구한다. 같은 세션이 미뤄 둔 사용자 결정 둘의 근거도 된다: 기본 보기 예산을 차단으로 올릴지(D65·D74, epic Decision "내부 사용에서 확인되기 전까지 보고만"), UX-3 구성(D73 "실제 확인은 내부 사용에서")이다. 확인(HEAD)에는 그 준비가 없다: 합성 사안 fixture는 데모(D60)의 `demo/fixture.json` 하나뿐이고, 팀 계정·승인 절차가 세션용으로 정리돼 있지 않으며, 발표 진행 순서 `docs/demo-presentation.md`(마지막 변경 `309ba3b`, 2026-10-22)는 epic 12 이전 화면을 가리킨다(`Core summary`·`Reload workbench`·`Reload understanding`·`Reload decision`이 카탈로그 `crates/web/src/i18n/en.rs`에 없다). SM 확인표 양식도, 브라우저에서 관측한 예산 보고도 없다(deferred-work 12.12 절: "artifacts preserve every row for entry 14's internal-use review").

**Approach:** 제품 코드를 바꾸지 않고 다섯 가지를 준비한다: (1) 합성 사안 fixture(`demo/internal-use-1/`), (2) 운영 runbook(`docs/internal-use.md`, 영어, 2회차가 다시 쓴다), (3) epic 12 화면으로 고친 발표 진행 순서와 발표 투어(`docs/demo-presentation.md`), (4) 한국어 세션 가이드와 SM-C1·SM-C2 확인표 양식(`internal-use-1/`), (5) 오케스트레이터 혼자 하는 dry-run(격리된 compose 프로젝트에서 기동·시드·계정·승인·smoke·대본 걷기, 기존 narrow e2e로 예산 보고 생성)과 그 보고. 사용자 체크포인트 뒤 사용자가 발표하고 팀이 합성 사안으로 KF-2를 수행해 확인표를 채운다. 기록은 epic Notes(날짜, 참가자별 결과, 발견 사항, 쓴 모델, 예산 차단 여부의 사용자 결정)와 상세 기록 파일에 한국어로 남기고, 발견 사항은 분류해 새 엔트리·deferred로 보낸다.

## Boundaries & Constraints

**Always:**

- **제품 코드 0.** `crates/`, `e2e/*.spec.ts`·`e2e/support.ts`·`e2e/*.mjs`, `migrations*/`, `Dockerfile`, `docker-compose.yml`, `.env.example`, `config/`, `xtask/`를 바꾸지 않는다. 바뀌는 파일은 Code Map "만드는 것·고치는 것"뿐이다. e2e 수치(249 tests / 81 files / `existing` 80)는 그대로다.
- **합성만(D69).** fixture와 참가자가 세션에서 입력하는 모든 내용(주장·이의·AI 질문·통찰·결정 문구)에 실제 팀 자료와 개인 식별 정보가 없다. 시작 전에 참가자에게 말로 고지하고 세션 가이드 첫 줄에 적는다. 특히 AI 질문은 외부 모델로 나간다.
- **운영·기존 데이터와 격리.** 세션 스택은 자기 compose 프로젝트 이름으로만 띄운다(plan-only: 라이브 `ideapot-iu1`, dry-run `ideapot-iu1-dry`). 기본 프로젝트의 `docker compose --profile e2e down -v`(`e2e/compose-e2e.sh` :6·:213, `/tmp/ideapot-e2e-narrow.sh`)가 세션 볼륨을 지우지 못하게 하기 위해서다. 세션 스택이 떠 있는 동안 e2e 게이트·narrow를 돌리지 않는다(두 프로젝트의 `postgres`가 모두 `127.0.0.1:5432`를 쓰고, 호스트 부하가 세션 화면을 늦춘다).
- **비밀.** 모든 비밀번호·`OPENAI_API_KEY`·`CURSOR_KEY`는 커밋하지 않는 `.env`와 셸 변수로만 다룬다. 계획·가이드·기록·보고에 비밀번호, 키, handle과 실명의 대응이 없다. 비밀번호는 세션 전용이고 실제 비밀번호를 재사용하지 않는다(HTTP 평문, D62).
- **데이터 처리 승인.** 서버는 `approval.permits("openai", OPENAI_MODEL, "demo", topic)`만 본다(`crates/application/src/services/ai_session.rs` :413 등, `breadth_depth.rs` :286). 그래서 승인은 provider `openai`, model `gpt-6-luna`(=`OPENAI_MODEL`), purpose `demo`, 응답 저장 끔, 호스팅 도구 없음이어야 한다. 마지막 승인이 승인 목록 전체를 대체하므로(README "AI session configuration", D82 `approval_mode: replace`) 세션 스택의 마지막 승인은 **합성 사안 + 그 스택의 기존 승인 사안(데모 사안)**을 함께 넣는다. 승인자는 운영자(사용자)의 계정이다(D82).
- **기록 규칙.** 기록은 한국어다. 참가자는 가명 P1…Pn과 역할로만 적는다. 참가자별 줄은 본인이 내용을 확인한다. 숨은 행동 수집이 없다: OTel 내보내기는 끈 채로 둔다(`OTEL_EXPORTER_OTLP_ENDPOINT` 빈 값, `observability` 프로필 안 씀), 화면 녹화·키 입력 기록을 하지 않으며, 서버 로그·원장을 개인 행동 평가에 쓰지 않는다. 수치 목표·상용화 판단을 두지 않는다(OQ-3, D82).
- **결함은 기록만.** dry-run·세션에서 찾은 제품 결함은 기록하고 분류한다(Design Notes "결함 분류"). 이 엔트리에서 고치는 것은 이 엔트리가 만든 문서(runbook·발표 순서·가이드·양식)의 오류뿐이다.
- **차단 전환은 사용자 결정.** 기본 보기 예산과 같은 이름 행동은 보고만 한다. 차단으로 올리는 사용자 결정은 기록만 하고, 그 구현은 새 엔트리가 한다.

**Never:** 제품 코드·e2e 스펙·게이트 규칙·DESIGN 값 변경; 운영 데이터·실제 팀 자료·개인 정보; 세션 중 핫픽스·재배포·이미지 재빌드; 기록을 옮기기 전에 라이브 스택을 `down -v`; 참가자 실명·연락처·handle-실명 대응을 저장소에 적기; 새 계측·텔레메트리·화면 녹화; `demo/fixture.json`과 `demo/materials/*` 변경(시드 본문이 바뀌면 stable command id가 재실행을 거절한다 — README "Demo deployment"); 새 e2e 스펙이나 기존 스펙 수정; 승인 purpose를 바꾸려는 코드 변경; HTTPS·리버스 프록시(D81은 파일럿 몫); compose 파일 수정(필요하면 STOP B3); 기본 compose 프로젝트에서 세션 스택 운영.

## I/O & Edge-Case Matrix

| 상황 | 입력 / 상태 | 결과 | 오류 처리 |
|---|---|---|---|
| 합성 사안 시드 | 빈 `ideapot-iu1` 스택, 데모 시드 뒤 `seed --fixture /demo/internal-use-1/fixture.json --json` 두 번 | 두 출력이 바이트까지 같다(schema 4, 계정 2, 사안 1, 자료 3) | 다르거나 실패하면 STOP B2(fixture 오류면 fixture만 고침) |
| 승인 대체 | 합성 시드의 승인(합성 사안만)이 데모 승인을 대체한 상태 | 마지막 `admin data-processing approve`가 두 사안 id를 함께 넣고, 두 사안에서 비공개 질문이 답을 받는다 | 한쪽이 거절되면 STOP B4 |
| 팀 계정 | 역할 handle·세션 비밀번호 환경 변수 | `admin account create` → `topic-member admit` → `relate --reason` 순서로 구성원·관련 구성원이 된다 | `member account not found`·권한 거절이면 순서·actor를 runbook에서 고치고 다시 |
| 비구성원 | `iu-operator`로 로그인 | 합성 사안·데모 사안이 목록에 없다 | 보이면 B 등급 결함(STOP B1) |
| 접근 한계 | `iu-owner`가 `Only me` 비용 메모를 인용한 주장을 기록 | 다른 참가자의 화면에 `1 cited evidence item(s) you cannot access — …`가 보이고 메모 본문·제목은 없다 | 표시가 없으면 시나리오에서 그 요소를 빼고 Plan Change Log(B2); 본문이 보이면 B 등급(STOP B1) |
| 근거 변경 | `iu-owner`가 인터뷰 요약 v2를 라이브 등록 | 결정 영역 `Not current — …`, 이전 표명은 이력, 영향받은 사람의 `Needs your attention` 항목 | 안 보이면 M 등급 기록 |
| 모델 없음 | `OPENAI_API_KEY` 없음 또는 서면 승인 전 | B 갈래: 앱을 **명시적으로 빈 키**로 기동(승인 명령을 건너뛰는 것만으로는 AI가 안 꺼진다)하고 비공개 AI 패널만 보인다 — 질문 없음, 통찰 쓰기 없음, 공유 없음 — 기록에 "AI 미사용"을 적는다 | dry-run에서 없으면 보고에 "AI 경로 미검증"; 키와 서면 승인은 T7 세션 전 체크리스트에서 확인 |
| 비공개 경계 위반 | 세션 중 다른 사람의 비공개 세션·`Only me` 자료·공유하지 않은 통찰이 보임 | 세션 즉시 중단, `app` 정지, 볼륨 보존 | STOP L1 |
| 실제 자료 입력 | 참가자가 실제 팀 내용·개인 정보를 입력 | 그 입력을 멈추고 사건으로 기록, 세션 뒤 스택 폐기 | STOP L2 |
| 제품 결함 | 화면 오류·잘못된 상태 | 기록하고 가능하면 다음 단계로; 고치지 않는다 | 분류 후 사용자 승인으로 새 엔트리/deferred |
| SM-C2 부정 | 참가자가 "요약이 이견·불확실성·접근 한계를 지웠다"고 확인 | 기록. E2 회귀로 새 엔트리(이 epic, `after=[14]`) 제안, epic 닫기 보류 | STOP P1 |
| 예산 결정 | 예산 보고 + 참가자 체감 | 사용자 결정(보고만 유지 / 항목별 차단 전환)이 epic Notes에 날짜와 함께 | 차단 전환이면 새 엔트리 제안(STOP P2) |
| Turso 선택 | 사용자가 Turso를 고름 | dry-run이 Turso 경로(Design Notes "Turso")를 같은 대본으로 통과한 뒤에만 라이브 | 실패하면 PG로(STOP B5) |

</intent-contract>

## Code Map

**만드는 것(plan-only).**

- `demo/internal-use-1/fixture.json` — 시드 schema 4(`crates/cli/src/main.rs` `SeedFixture` :1037–1090, 검사 :1143–1197). 계정 `iu-owner`(사안 소유자, 제품 오너 역할)·`iu-operator`(운영자 계정, 승인자, 사안 비구성원), 사안 키 `internal-use-1-delivery-notice-v1`, `members: []`, `related: [iu-owner]`, 자료 셋(Design Notes "시나리오"), 승인 `openai`/`gpt-6-luna`/`demo`/false/[]/`iu-operator`/[그 사안]. 비밀번호 환경 변수 `IU1_OWNER_PASSWORD`·`IU1_OPERATOR_PASSWORD`.
- `demo/internal-use-1/materials/{phase1-plan,customer-interviews,customer-interviews-v2,cost-memo}.md` — 합성 본문(한국어 기본, USER-DECISION 6). `customer-interviews-v2.md`는 시드하지 않고 라이브 변경에 쓴다(데모의 `client-interview-notes-v2.md`와 같은 방식).
- `docs/internal-use.md` — 운영 runbook(영어, `docs/` 관례): 전제, `.env` 항목, 격리 프로젝트 기동, 시드, 팀 계정, 승인, 모델, smoke, 세션 중 금지 사항, 중단, 정리, Turso 선택지. 2회차(epic-facilitation-initiative 엔트리 "엔트리 14와 같은 준비")가 그대로 쓴다.
- `_bmad-output/initiative-ideapot-shared-context/epic-experience-conformance/internal-use-1/session-guide.md` — 한국어: 진행자 체크리스트(전날·당일·발표·세션·종료), 발표 투어 요약, 역할 카드, 참가자 단계 S0–S7, 관찰 포인트, 시간표, 안전 규칙과 중단 기준.
- `…/internal-use-1/record-template.md` — 한국어 기록 양식(Design Notes "기록 양식").
- `…/internal-use-1/dry-run-<YYYY-MM-DD>.md` — 한국어 dry-run 보고(USER-DECISION 9).
- `…/internal-use-1/record-<YYYY-MM-DD>.md` — 세션 뒤 채운 기록.

**고치는 것.**

- `docs/demo-presentation.md` — 진행 순서를 epic 12 화면(개요 + 작업 영역, `Main flow`/`Other areas`, `Current context`, `Next step`, 공용 컨트롤)과 현재 카탈로그 문구로 고친다. 문구의 출처는 통과하는 `e2e/kf2-demo.spec.ts`(확인(HEAD) `1240963`에서 갱신)와 `crates/web/src/i18n/en.rs`다. 새 절 "Experience tour (epic 12)"를 더한다(Design Notes "발표"). 사라진 `Reload …` 버튼 안내는 지금의 갱신 방식(live update, `Retry topic refresh` 등 실제 컨트롤)으로 바꾼다.
- `README.md` "Demo deployment (private network, HTTP)" :147 — 끝에 `docs/internal-use.md` 링크 한 줄.
- `epic-experience-conformance.md` `## Notes` :62– — 날짜가 있는 기록 줄(Design Notes "epic Notes 형식").
- `deferred-work.md` — 새 절 "Deferred from: epic-experience-conformance 14 internal use 1"(분류된 L 등급 발견, 12.12 절 남김의 처리 결과).
- `tickets.toml` — 사용자가 승인한 새 엔트리만(발견 사항 B·M, 예산 차단 전환).

**읽기만(확인(HEAD)).**

- `demo/fixture.json` — 데모 사안 `demo-pilot-onboarding-v1`, 계정 jimin·junho·minseo, 승인 :23–31. 발표 투어가 이 사안을 쓴다.
- `docker-compose.yml` — `postgres` :18(`127.0.0.1:5432`), `app` :34(production `runtime`, `OPENAI_*`, `OTEL_EXPORTER_OTLP_ENDPOINT` 빈 기본, 포트 8080), `daemon` :78, `demo-seed` :94(프로필 `demo`, `./demo:/demo:ro`, `DEMO_*` 필수, `command` = migrate + seed). 세션 시드·관리 명령은 `docker compose -p ideapot-iu1 --profile demo run --rm [-e VAR] demo-seed /app/cli …`로 부른다(이미지에 ENTRYPOINT 없음, `Dockerfile` `runtime` :29).
- `Dockerfile` :9 — `dx bundle --release`(12 계획의 debug WASM 위험은 해소됨).
- `crates/cli/src/main.rs` — `admin` 분기 :208–222(`account create|reset`, `topic-member admit|remove|relate`, `data-processing approve`), `admin_topic_member` :835(`--topic --actor-id --member-handle [--reason]`), `admin_account` :876(`--handle --password-env`, 이미 있으면 `existing`), `admin_approve_data_processing` :947(`--approver-id --provider --model --purpose --topic-id…`, 명령 id `now_v7` — 매번 새 승인), `seed` :1137(계정 2 이상 :1150, 자료 등록자 = 소유자·구성원 :1178, 승인자 = fixture 계정 :1404), `stable_command_id` :1469.
- `crates/server/src/main.rs` :215–220 — production 빌드는 `OpenAiModel::from_env()`(키 없으면 AI 없음), `test-kit` 빌드만 가짜 모델(`AI_TEST_SCENARIO`, `test_model.rs` :22).
- `crates/application/src/services/ai_session.rs` :413·:555·:626·:1011·:1025·:1088·:1142, `breadth_depth.rs` :286·:394·:477 — `permits("openai", model_id, "demo", topic)`.
- `e2e/smoke.spec.ts` — `demo/fixture.json`의 소유자로 로그인해 사안·자료 제목 확인(`DEMO_JIMIN_PASSWORD`). 라이브·dry 스택의 데모 사안 점검에 그대로 쓴다.
- `e2e/kf2-demo.spec.ts` — KF-2 흐름의 현재 문구·순서 출처(1 test).
- `e2e/experience-gate.spec.ts` — 6 tests, 예산 계약 행은 :259 시험(데모 소유자·데모 사안, 1440×900, 전체작업, 보조 패널 닫힘). `e2e/playwright.config.ts` :17 reporter `./experience-report.mjs` → `e2e/test-results/experience-report.{json,md}`(`.gitignore` :23 `test-results/` — 커밋 안 됨).
- `e2e/compose-e2e.sh` — `--self-test`, `--dry-run pg|turso`, `pg|turso`(각자 `down -v` 먼저, 기본 프로젝트). `/tmp/ideapot-e2e-narrow.sh <pg|turso> "<specs>"`(저장소 밖, 로드맵 §6) — 스펙 일부만, 끝에 `down -v`.
- README — "Demo deployment" :147, "Experience gate" :437, "UI text catalog and locale" :549(`한국어로 보기`, 서버 문장은 영어), "Work mode" :568, "AI session configuration and e2e" :737(승인·한도 명령), "Native Turso dev backend" :1422.
- 계약: PRD :252–253(SM-C1·SM-C2), spec :162·:164, EXPERIENCE KF-2 :270–285·기본 보기 예산 :101–112(보조 관찰값 "영역 선택부터 주요 행동까지의 실제 정지 수"), decisions D65·D69·D73·D74·D80·D82, epic E10 :34·Done when 6 :43·Decision 줄 :66·:71·:73, deferred-work 12.12 절 :613–621·13 절 :623–.

## Tasks & Acceptance

**Execution:**

- [x] **T1 합성 사안 fixture** `demo/internal-use-1/fixture.json`, `demo/internal-use-1/materials/*.md` — Design Notes "시나리오"대로. 본문은 가상 고객사·가상 수치만, 사람 이름 없음(역할명만). `cost-memo`는 `audience: "Only me"`. -- 팀이 KF-2를 수행할 합성 사안과, SM-C2를 시험할 이견·조건·불확실성·접근 한계·근거 변경의 재료.
  - 받아들임: `jq -e '.schema_version == 4 and (.accounts|length) == 2 and (.topics[0].materials|length) == 3 and .data_processing.purpose == "demo"' demo/internal-use-1/fixture.json`; 모든 `body_file`이 있고 UTF-8; T6 D3의 두 번 시드 출력이 같다.
- [x] **T2 runbook** `docs/internal-use.md`, `README.md` 링크 한 줄 — Design Notes "runbook 골격". 모든 명령은 `-p ideapot-iu1`(또는 `IU_PROJECT` 변수)을 붙인다. 승인 대체 함정, 세션 중 게이트 금지, 포트 5432 충돌, 정리 순서를 적는다. -- 2회차까지 다시 쓰는 운영 절차.
  - 받아들임: T6 dry-run이 문서의 명령을 고치지 않고(또는 고친 뒤 고친 판으로) 끝까지 통과한다; `git grep -nE 'IU1_[A-Z_]*PASSWORD=[^ ]' -- docs` 0줄(값 없음).
- [x] **T3 발표 진행 순서 갱신** `docs/demo-presentation.md` — 현재 영역·문구로 진행 순서를 고치고 "Experience tour (epic 12)" 절을 더한다(Design Notes "발표"). 영어. -- 낡은 문구로 발표하지 않기 위해.
  - 받아들임: 카탈로그 라벨과 동적 문구의 접두사를 소스에서 대조한다. D5는 짧은 투어를 확인한다. 별도 12단계 발표 전체는 걷지 않았으며, `kf2-demo`는 자체 픽스처로 관련 동작만 확인한다.
- [x] **T4 세션 가이드** `internal-use-1/session-guide.md` — 한국어, Design Notes "세션"·"역할 카드"·"안전 규칙". 인쇄해 나눠 줄 수 있게 참가자 쪽(역할 카드, S0–S7, 확인표 위치)과 진행자 쪽(체크리스트, 관찰 포인트, 중단 기준)을 나눈다.
- [x] **T5 기록 양식** `internal-use-1/record-template.md` — 한국어, Design Notes "기록 양식"의 0–6절. SM-C1 C1-1–C1-6, SM-C2 C2-1–C2-6 문항마다 출처(PRD·spec·EXPERIENCE 절)를 붙인다.
- [x] **T6 dry-run(오케스트레이터 혼자)** Design Notes "dry-run" D0–D8을 순서대로 하고 `internal-use-1/dry-run-<date>.md`를 쓴다. 문서 오류는 T2–T5를 고치고 Implementation Notes에 적는다. 제품 결함은 고치지 않고 분류해 보고서에 적는다(STOP B1).
  - 받아들임: D2 `8 passed`(smoke 1 + kf2-demo 1 + experience-gate 6), 예산 계약 행·같은 이름 행동 무리가 보고서에 옮겨짐; D3 시드 두 번 출력 같음; D4 smoke `1 passed`; D5 짧은 투어·세션 경로, SM-C2 장치 다섯(F1 대체 시나리오 포함), 두 사안의 비공개 답(AI 사용 시), 비구성원 미노출, 한국어 전환·간단보기 확인. 발표 진행 순서 전체와 수정된 운영 절차의 실스택 실행은 미검증. D7 `docker compose -p ideapot-iu1-dry ps -a` 빈 출력, `docker volume ls | grep ideapot-iu1-dry` 0줄.
- [x] **C1 사용자 체크포인트(HITL, 일정)** 드라이런 보고 후 사용자와 2026-11-22 14:00 KST 일정, 참가자 3명·역할, `Disputes` 대체 시나리오를 확정했다(Plan Change Log).
- [x] **T7 라이브 스택(당일, 세션 전)** 서면 데이터 처리 승인(2026-11-22, OpenAI `gpt-6-luna`, `demo`, 합성 사안 둘, 응답 저장 끔, 호스팅 도구 없음, D82 확인)을 받은 뒤 `docs/internal-use.md` 순서로 `ideapot-iu1`을 띄우고 시드·계정·승인·smoke를 했다(기록 0절은 사람 세션이 없어 채우지 않았다). 사용 뒤 폐기했다.
- [x] **T8 발표와 내부 사용(사용자·팀)** 2026-11-22 팀이 모이지 않아 사람 세션은 열리지 않았다. 사용자 결정(선택지 C와 종료 결정)으로 에이전트 사용성 패스(A1–A4)와 감사 둘이 대체했고 SM-C1·SM-C2 확인은 면제로 이월한다(Plan Change Log).
- [x] **T9 기록 정리** 사람 확인표가 없어 `record-<date>.md`는 만들지 않았다. epic Notes에 날짜 있는 줄(엔트리 14 내부 사용 1회차·SM-C1 확인·SM-C2 확인·발견 사항과 처리·쓴 모델·기본 보기 예산)과 면제 Decision을 적었다. 발견 사항과 처리 제안은 `deferred-work.md` 14 절에 있다(새 엔트리 23 추가, 24·25는 후보).
- [x] **T10 정리·종료** 세션 스택(`down -v`)·이미지·비밀번호 폴더·에이전트 브라우저 프로필·스크린샷을 폐기했다(키 회전은 사용자 몫). `tickets.py … mark 14 done`과 로드맵 표 14 행을 갱신한다. epic 닫기는 이 엔트리 밖이다(12.23이 남았다).

**Acceptance Criteria:**

- Given 커밋된 `demo/internal-use-1/` fixture와 빈 격리 스택, when runbook대로 데모 시드 → 합성 시드 → 팀 계정 → 승인을 하면, then 합성 사안과 데모 사안 둘 다에서 비공개 질문이 답을 받고(실제 모델일 때), 역할 계정은 합성 사안의 구성원·관련 구성원이며, `iu-operator`에게는 두 사안 모두 보이지 않는다.
- Given dry-run 보고, when 사용자가 C1에서 읽으면, then 보고서에 HEAD, 실행한 명령과 종료 코드, `8 passed`/`1 passed`, 예산 계약 행 표와 `▲ over` 화면 목록, 같은 이름 행동 무리 수, 발견 사항(B/M/L), 고친 문서, 사용자에게 물을 것이 있다.
- Given 끝난 세션, when epic `## Notes`를 읽으면, then 날짜와 함께 (1) 발표 완료, (2) 참가자별 SM-C1·SM-C2 확인 결과(P1…Pn, 문항별 요약), (3) 발견 사항과 처리, (4) 쓴 모델(실제/가짜, provider, model id, 승인 범위), (5) 예산 범위를 차단으로 올릴지에 대한 사용자 결정이 있다(티켓 verify).
- Given 저장소, when `git grep`으로 기록·가이드·runbook·보고를 보면, then 비밀번호·키 값, 실명·연락처, handle-실명 대응이 없다.
- Given 이 엔트리의 diff, when `git diff --stat <baseline>..`를 보면, then Code Map "만드는 것·고치는 것" 밖의 파일이 없고 `crates/`·`e2e/`·`migrations*/`·`Dockerfile`·`docker-compose.yml`·`.env.example` 변경이 0이다.

## Implementation Notes

- 2026-11-21 준비(T1–T6, dry-run) 완료, 상태 `built`(기준 커밋 `355740f` 유지, 제품 코드 변경 0). 만든 것: `demo/internal-use-1/{fixture.json,materials/{phase1-plan,customer-interviews,customer-interviews-v2,cost-memo}.md}`, `docs/internal-use.md`, `internal-use-1/{session-guide,record-template,dry-run-2026-11-21}.md`. 고친 것: `docs/demo-presentation.md`, `README.md`(링크 한 줄), `deferred-work.md` 14 절(dry-run 단계). `tickets.toml`·epic `## Notes`는 건드리지 않았다(Notes 줄은 세션 뒤 T9, 티켓 추가는 사용자 승인 뒤).
- T1: `jq` 검사 `true`, `iconv` 출력 없음, `body_file` 셋 있음(v2는 시드하지 않음). 시드는 `members: []`를 받아들였다(소유자만 구성원).
- T3 라벨 대조(리뷰 뒤 갱신): 굵은 라벨 135개 중 110개는 `rg -F '"<label>' crates/web/src/i18n/en.rs` 1줄 이상. 나머지는 시드 내용(자료·사안 제목, 핸들), 문서 제목·강조어, 또는 동적 문구로, 형식 문자열의 앞부분을 확인했다: `Open {area}`·`Open version {n}`(`AreaOpen`·`OpenVersionAction`), `Select insight {n} for sharing`, `Decision wording v{n}`, `Not consensus — of {n} related members: …`(`TallyNotConsensus`), `Consensus — all …`, `No longer current: “{title}” …`(`Invalidation*`), `Not submitted: {n} field(s) …`(`FormInvalid`), `Signed in as {handle}`(`IdentitySignedInAs`), `Aligned at Topic v{n}.`, `Agree (v{n})`(`agreement.rs`). 화면 확인은 D5 걷기의 투어 라벨(a0–a7)과 합성 사안 흐름이 맡는다. **진행 순서 12단계 자체는 화면에서 다시 걷지 않았다**: 통과하는 `e2e/kf2-demo.spec.ts`(D2 `8 passed`)는 e2e 전용 fixture로 **관련 동작**을 확인할 뿐 이 문서의 12단계가 낸 증거가 아니다.
- T6 dry-run: D0–D8 결과는 `internal-use-1/dry-run-2026-11-21.md`. 문서 오류를 D3–D5에서 찾아 두 번째 실행에서 고친 판으로 처음부터 다시 통과(보고 §2·§6). 걷기 스크립트는 저장소 밖 `/tmp`의 일회용이고 D7에서 지웠다.
- 승인 의미: dry 스택에서 같은 인자로 두 사안을 승인하고 실제 `gpt-6-luna`로 합성·데모 질문 각 1회를 보냈다(계획 결정 2026-11-21). 라이브 스택의 승인은 사용자의 서면 승인 뒤로 남았다(보고 §9).
- 알려진 검증 한계: 계획 Verification의 `git grep`은 추적 파일만 보아 새 파일은 `grep -rnE`로 검사했다. `docs/devcontainer-host-browser.md:129`(기존 파일)의 `grep '^DEMO_JIMIN_PASSWORD=' .env`가 비밀 검사 패턴에 걸리지만 값이 아니다.
- 걷기(D5)가 **확인한 범위와 하지 않은 범위**(리뷰 뒤 정정): 확인 — 투어 라벨 a0–a7(데모 사안, `jimin`), 합성 사안 S0–S7을 네 역할로(+ 비구성원), SM-C2 장치 다섯, 실제 모델 질문 두 사안 각 1회. **하지 않음** — 발표 진행 순서 12단계 전체(D2의 `kf2-demo.spec.ts`는 e2e 전용 fixture로 관련 동작만 확인하며 이 문서의 12단계 증거가 아니다), 공식 미리보기(관련 구성원 전원 동의 필요; 대본은 `Hold` 1·미표명 1), 다섯 역할 전원의 표명, AI 답의 `Some perspectives are missing.` 표시(안 나옴), 참가자가 직접 쓰는 평문 입력의 다양성. 이 범위가 T3·T6 받아들임의 "모든 라벨·장치 확인"을 뜻하는 한계다.
- dry-run은 runbook Step 0(승인 갈래·`OPENAI_BASE_URL` 확인·자리표시 비밀번호 교체)이 생기기 **전에** 했다: `.env`의 `POSTGRES_PASSWORD`·`DEMO_*_PASSWORD`가 자리표시 그대로였고 `OPENAI_BASE_URL`은 사후에 직접 OpenAI 엔드포인트로 확인했다(보고 §1). 라이브는 Step 0을 먼저 따른다.
- 세션 접속 사전 준비(T7 일부): 기존 `.env`를 바꾸지 않고 저장소 밖 사용자 전용 파일(권한 `0600`)에 이 회차 자격증명을 생성했다. Compose 프로젝트 `ideapot-iu1`에 데모·합성 사안과 P1–P3 역할을 시드했다. 호스트 포트를 공개하지 않은 브라우저 검사에서 `jimin`·`iu-owner`·P1–P3가 지정 사안에 진입했고 `iu-operator`는 로그인 후 두 사안이 보이지 않았다. 앱에서 외부 AI 키와 OTLP가 비어 있음을 확인했다. 검사 앱과 DB는 중지하고 시드 볼륨 두 개를 보존했다. 당일 기동은 동일한 세션 환경과 프로젝트를 사용한다. 참가자 기기의 사설 LAN 경로 확인과 실제 세션은 아직 하지 않았다.
- 네트워크 사전 점검(T7 일부): devcontainer의 `8080`은 기존 `server` 프로세스가 사용 중이라 건드리지 않았다. 같은 앱을 devcontainer 브리지 `172.18.0.8:18080`에만 잠시 바인딩해, 별도 Docker 브리지 클라이언트에서 `/login` HTTP 200과 로그인 화면을 확인했다. 앱과 DB를 다시 중지했다. `18080`은 검사 전용이며, 물리 호스트의 사설 LAN 주소·방화벽과 실제 참가자 기기 접속은 미확인이다.
- 사전 관찰(2026-11-22 KST, 사용자=진행자): 비공개 AI 흐름이 나아졌지만 사용법을 따라가기 어렵고 단계가 많다는 평가를 `deferred-work.md` 14 절에 L로 적었다(질문 4단계, 공유 6단계). 세션 중 코드·UI는 바꾸지 않으며, T8에서 P1–P3의 C1-4·C1-5와 기록 3절(막힌 곳·같은 이름 행동)로 같은 지점을 관찰하고 T9에서 기록 5절 발견 사항으로 옮긴다.
- 2026-11-22 세션 결과(KST, 사용자 보고): 예정한 14:00 세션에 팀이 모이지 않았다(P1–P3 참여 0). 사용자가 혼자 라이브 스택(AI 켬)에서 써 보고 "동작하지만 여전히 쓰기 어렵다"고 확인했다. 이 결과는 SM-C1·SM-C2 확인이 아니다(참가자 본인 확인 0건). 티켓 14는 `review`로 두고 `done`으로 표시하지 않는다.
- 2026-11-22 에이전트 사용성 패스(A1–A4)와 감사: `internal-use-1/agent-usability-pass-2026-11-22.md`(SM 증거 아님). 감사 둘(결함, 안전)이 결과를 보강했다: B 없음, M 1건(D3a), L 다수, F1은 코드로 확인된 B 후보. 안전 감사는 비공개 경계 점검이 부분적(화면 텍스트만)이었고 제공자 전송 안내는 계약상 필수가 아니나 실자료 전에는 필요하다고 판정했다. 파티 모드 권고(round table)는 12.23(정확성) → 12.24(비공개 AI 패널) → 14.1 → 12.25(개요·결정 화면) → 13.8 순서를 제안했다(사용자 결정 대기; 14.1을 12.24 앞에 두자는 이견이 있다).

## Plan Change Log

- 2026-11-21 계획 결정(사용자): 계정 — 팀은 티켓대로 관리자 CLI로 만든 역할 계정(`iu-dev` 등)을 쓰고, 데모 계정(jimin·junho·minseo)은 발표 투어에만 쓴다(USER-DECISION 7 그대로).
- 2026-11-21 계획 결정(사용자): `docs/demo-presentation.md` 갱신은 이 엔트리(T3) 안에서 한다.
- 2026-11-21 계획 결정(사용자): `/tmp`의 게이트·narrow 스크립트(`/tmp/ideapot-32-gates.sh`, `/tmp/ideapot-e2e-narrow.sh`)는 남긴다. D2의 대안(`e2e/compose-e2e.sh pg` 전체)은 비상용으로 둔다.
- 2026-11-21 계획 결정(사용자): 모델 = 실제 OpenAI `gpt-6-luna`, 승인 purpose `demo`, 대상 = 합성 사안과 데모 사안 **둘 다**. 사용자의 서면 승인은 라이브 세션 전에 받는다 — 계획 STOP이 아니라 T7 세션 전 체크리스트 항목이다. dry-run은 버리는 dry 스택에서 같은 인자로 승인해 경로를 확인한다(D5 (d), 키가 `.env`에 있을 때).
- 2026-11-21 계획 결정(사용자): SM-C1 비교 기준 = 평소 팀 방식 대비, 참가자 주관 확인(USER-DECISION 5에서 "첫 데모 대비" 추가 문항은 뺌).
- 2026-11-21 계획 결정(사용자): 일정 = 준비 먼저(T1–T6, dry-run D0–D8), 라이브 세션 날짜는 dry-run 통과 뒤 조율(C1). 계획 단계 STOP S1–S3를 닫고 상태를 `ready-for-dev`로 바꿨다. 나머지 USER-DECISION 기본값(1–3, 6, 8–12)은 쓰인 그대로다.
- 2026-11-21 실행 기록(오케스트레이터, B2 적용): SM-C2 「미해결 이견」 장치를 이의 제기만에서 **이의 제기 + 불확실성 주장 + `Disputes` 관계**(`iu-research`)로 바꿨다. 이의(`Reviewing`)는 개요·결정 영역 `Current context`에 나오지 않고 `Disputes` 관계가 요약의 `Disagreements and limits`와 알림을 만든다(dry-run F1). SM-C2 장치 다섯 모두 만들 수 있어 B2 정지 조건("둘 이상 못 만듦")은 아니다. 세션 가이드·기록 양식 C2-1·C2-3을 맞췄다. F1의 등급(M·B 후보)은 C1에서 사용자가 정한다.
- 2026-11-21 실행 기록: 시작 HEAD는 `355740f`(= `1e15aa2` + 계획 커밋). `1e15aa2..HEAD`에서 `crates/`·`e2e/`·`Dockerfile`·`docker-compose.yml`·`migrations*/`·`.env.example`·`config/`·`xtask/` 변경 0이라 dry-run을 새로 시작하지 않았다. 앱 접속 주소는 이 워크스테이션이 devcontainer라 컨테이너 주소(`172.18.0.8`)였고, 라이브용 호스트 LAN 주소는 C1 전에 확인해야 한다.
- 2026-11-21 실행 기록: smoke(D4)는 README 명령 그대로는 실패한다(Playwright가 config의 모든 스펙 모듈을 먼저 불러 `IDEAPOT_CLI`·`TRACER_*`가 필요, F3). runbook은 `.env` 로드 + `IDEAPOT_CLI=/bin/true`로 `1 passed`를 얻는 명령을 적었다(README 수정은 이 엔트리 밖, deferred-work 14 절).
- 2026-11-21 C1 결정(사용자): 참가자 P1 개발(`iu-dev`), P2 리서치(`iu-research`), P3 지원(`iu-support`); 진행자가 관찰을 기록하고 세션에서 필요한 사안 오너(`iu-owner`) 조작을 맡는다. 참가자 확인표는 P1–P3만 작성한다. `Disputes` 관계를 병행해 진행하고, 열린 이의 자체의 개요·결정 요약 표시는 별도로 기록한다(F1).
- 일정: 요청한 11월 21일 14:00 KST가 지나 재예약했다.
- C1 일정 확정(사용자): **2026-11-22 14:00 KST (05:00 UTC)** 시작, 약 120분. 참가자·진행자 배정과 `Disputes` 방침은 유지한다. C1 완료; T7 기동·사전 점검과 T8 실제 세션은 아직 하지 않았다. 외부 모델 사용은 별도 서면 승인 전까지 끈다.
- 2026-11-22 서면 승인(사용자, KST): 「배송 알림 개편 1단계 범위 (합성 사안)」와 「Pilot onboarding scope」 두 합성 사안의 질문·맥락만 OpenAI `gpt-6-luna`에 전송한다(`demo`, 직접 엔드포인트 `https://api.openai.com/v1`, 응답 저장 끔, 호스팅 도구 없음). 운영 전 [API 데이터 통제](https://developers.openai.com/api/docs/guides/your-data)의 기본 학습 미사용(명시적 옵트인 제외)·기본 abuse 로그 최대 30일(정책상 예외 있음)과 [하위 처리자 목록](https://openai.com/policies/sub-processor-list/)(2026-10-14 갱신)을 확인했다. 실제 자료와 개인 정보는 승인 범위에 포함하지 않는다.
- 2026-11-22 결정(사용자): 세션을 변경 없이(as-is) 진행한다. UX 단순화는 사전 수정하지 않고 세션 증거로 범위를 정해 T9에서 새 엔트리 여부를 사용자 승인으로 결정한다.
- 2026-11-22 결정(사용자, 선택지 C): 사람 세션이 열리지 않았으므로 에이전트 사용성 패스(에이전트 A1–A4가 역할 카드대로 S0–S7을 걷고 단계·막힌 곳을 기록)를 별도로 한다. 이 패스는 **SM-C1·SM-C2 증거가 아니며** 참가자 확인표(P#)에 쓰지 않는다. 목적은 UX 단순화 범위의 증거다. 티켓 14의 종료는 사람 참가자의 실제 세션을 다시 잡은 뒤(또는 사용자가 1인 확인을 1회차로 인정하는 결정을 내린 뒤)에만 한다. 제품 코드는 바꾸지 않는다.
- 2026-11-22 운영 확인(KST): `iu-operator`로 두 시드 사안에만 승인 적용(CLI 2건), 기존 주소에서 세션 앱만 AI 활성으로 교체했다. PostgreSQL과 시드는 그대로다. 모델 메타데이터 조회와 두 계정(`iu-owner`, `jimin`)의 **Open private session** 활성 상태를 확인했다. 검사에서는 질문을 보내거나 비공개 세션을 생성하지 않았다.
- 2026-11-22 결정(사용자): 티켓 14를 에이전트 감사 증거로 닫는다(사람 세션은 비용·모집 문제로 하지 않는다). SM-C1·SM-C2 확인은 **면제**로 이월하며 epic Done when 6과 initiative Done when 5는 충족되지 않은 것으로 주석했다. 보완 통제와 알려진 부정 신호는 epic Notes의 Decision 줄에 있다. 이 계획의 T8·T9는 위 내용으로 닫았다.

## Review Triage Log

2026-11-21 리뷰 2 렌즈(Main) 결과와 처리(문서·계획만, 제품 코드 0):

| 등급 | 지적 | 처리 |
|---|---|---|
| P1-1 | 승인 결정이 기동·시드 뒤에 있었다. 시드가 승인 기록을 남기므로(`cli main.rs` 1428–1447, `ai_session.rs` 408–415) 마지막 `approve`를 건너뛰어도 AI는 안 꺼진다 | `docs/internal-use.md`에 **Step 0**(기동 전 갈래 결정)을 만들었다. B 갈래 = 키를 명시적으로 비워 기동(`export OPENAI_API_KEY=`, `docker compose config --format json`을 `jq`로 읽어 키 길이 0 확인), 시드의 승인 기록은 키 없이 쓸 수 없고, 발표·S3의 AI 단계는 생략. 세션 가이드 체크리스트·기록 양식 0절도 맞춤 |
| P1-2 | `OPENAI_BASE_URL`이 승인된 직접 OpenAI 엔드포인트인지 확인하지 않음(어댑터가 키와 프롬프트를 그 URL로 보냄) | Step 0 A 갈래에 출력 확인과 **다르면 STOP**, 기동 뒤 컨테이너가 실제로 받은 값 확인(`jq`, 키는 길이만). 가이드·기록 양식·보고 체크리스트에 항목 추가 |
| P1-3 | 자리표시 비밀번호가 `IU1_*`만 교체 대상이었다(`.env.example` 2, 50–52줄: PostgreSQL·데모 셋) | `.env` 절에 **전부 교체** 루프(`setenv`, 값 미출력)와 자리표시·빈 값 검사 명령을 추가(임시 사본으로 시험함). dry-run이 자리표시로 돌았음을 보고 §1에 고백 |
| P1-4 | 독립 데모 배포와 reset이 프로젝트 이름 없이 `down -v`를 불러 `COMPOSE_PROJECT_NAME`으로 다른 프로젝트에 닿을 수 있다. 과거 D2 호출의 파괴성 미표시 | `demo-presentation.md` 전제·reset을 전용 `-p "$DEMO_PROJECT"`(`ideapot-demo`)로 고침. 보고 §2의 D2 행에 "기본 프로젝트에 `down -v`를 하는 파괴적 호출, 실행 전 `docker compose ls -a`가 빈 출력"을 표시 |
| P2-5 | L2(실제 자료) 폐기가 선택 정리와 섞임 | runbook **Clean up**을 L2 필수 폐기(보존을 택해도)·L1 증거 보존·선택 정리로 나눔 |
| P2-6 | 세션 가이드에 필수 입력(Contribution form, S4·S5 Reason), 이의 열기 라벨(`Raise an objection`), 공유 순서가 빠지거나 틀림 | S2–S5·A2 표를 고침: 필수 입력 명시, 열기/제출 라벨 구분, 통찰 저장→선택→`Review sharing`→수신자→`Share` |
| P2-7 | 기록 양식 C2가 면을 합쳐 묻고(이의 카드/요약/Disputes), AI 알림을 필수로 묻고, 기대 라벨을 먼저 보이고, C2-6이 "읽기 편해졌다"를 전제 | C2를 면별 문항(1a–c, 2a–b, 3a–b, 4a–c, 5a–b, 6a–b)으로 나누고, C2-0 자유 서술을 라벨 예시 **앞에** 두고, 예시는 표 뒤로, C2-4c를 선택(해당 없음/AI 미사용), C2-6을 읽는 수고 변화와 놓친 것으로 분리 |
| P2-8 | C1 문항이 비교 척도와 안 맞고 C1-6이 질문 수와 공개량을 합침, 방향 전제 | 모든 C1을 "평소 방식과 견줘 줄었다/같다/늘었다/모르겠다"로 맞추고 C1-6을 6a(질문 수)·6b(공개량)로 나눔 |
| P2-9 | 보고 §3 초과 목록이 계약 4와 시험이 심은 홈 spec 2를 섞음(`plantBudgetButtons`가 버튼 9개를 심음), 발표 슬라이드가 지워질 `experience-report.md`를 가리킴 | 보고 §3·§5·체크리스트와 가이드·양식 §4를 "계약 초과 네 화면", "홈 spec 두 줄은 시험이 심은 값"으로 고치고 보관된 §3 표를 가리키게 함 |
| P2-10 | 투어가 `Ask privately`는 기기 안에 머문다고 암시, 공유 미리보기 준비(통찰 저장·선택) 누락 | `demo-presentation.md` 투어 4행·실행 3행: 다른 구성원 대비 비공개와 외부 제공자 전송을 구분, 통찰을 저장·선택한 뒤 `Review sharing` |
| P2-11 | 보고의 빌드·시간 주장이 기록된 명령과 어긋남, 12단계 미확인 표시 | 보고 §2 D3 빌드 행을 첫/최종 실행으로 나눠 기록된 값(425초)과 기록하지 않은 값을 구분, 최종 실행 컴파일 0회, §4와 계획 노트에 12단계 미확인 명시 |
| P3-12 | 승인 재생 경고가 부정확(변경 없는 fixture 재생은 멱등) | runbook 승인 절을 고침: 변경 없는 재생은 새 이벤트 없음, 새 승인·바뀐 fixture·명시적 `approve`만 목록을 대체 |
| P3-13 | deferred-work 14 절이 F2 비교와 F5/F6 L 등급을 잃음, F6 원인이 틀림(`.dockerignore`가 `demo/`를 제외) | 14 절에 F2 비교(제3자 `Important` 알림 vs 기록자 없음)·F5/F6 L 등급 복원, 캐시 무효화 원인을 README·`docs/` 변경으로 정정하고 `demo/` 수정 금지 경고는 안정 command id 이유로 유지 |

2026-11-21 라운드 3(Main 검증: 4·6·8·11·12·13 해소, 나머지 보완):

| 등급 | 지적 | 처리 |
|---|---|---|
| N1 (P1) | 프로젝트·`.env`를 준비하기 전에 `config`를 점검했고, B 갈래의 빈 키 export가 시작 블록의 `.env` 재로드에 덮일 수 있었다. 계획에 갈래 없는 실행 가능 복사본이 남았다 | runbook 순서를 `.env` 준비(검증 포함) → Step 0(갈래 결정·`iu_env`/`dc`/`iu` 정의·기동 전 `config`) → 기동으로 바꿨다. `iu_env`가 `.env`를 읽은 **직후** 갈래를 적용하고(B: 빈 키를 export하고 "설정됨·정확히 빈 값"을 검사해 아니면 STOP, A: `IU_APPROVED_BASE_URL`·모델·키 검사), 모든 compose 명령은 `dc`/`iu`를 거치므로 어떤 순서로도 재로드가 빈 키를 덮지 못한다. 시험: 임시 디렉터리에서 B(키 있는 `.env` → 길이 0), A(미설정·불일치·`.env`의 프록시 → STOP, 일치 → 길이>0). 계획 Design Notes의 복사 레시피는 runbook 순서 설명(명령 없음)으로 바꿨고 승인 문장에 A 갈래 한정을 적었다 |
| N2 (P1) | 독립 데모 배포가 AI 결정보다 앞섰고 reset 블록이 갈래를 이어받음 | `demo-presentation.md` 전제를 AI 갈래 결정 → 배포 순으로 재배열, 배포 블록이 `IU_PROJECT=ideapot-demo`·`IU_AI`를 명시하고 `dc`/`iu`를 쓴다. reset 블록은 갈래를 다시 적고 `type dc iu`가 맨 앞 `&&` 고리라 도우미가 없으면 `down -v` 전에 멈춘다 |
| N3 (P2) | B 갈래에서 비공개 세션이 없어 통찰 쓰기·공유가 불가(`assistant_forms.rs` `offered: session.is_some()`, `routes.rs` `open_topic_ai_session`이 모델 없으면 거절)인데 문서가 허용 | 데모 투어 4행·실행 3·4단계, 세션 가이드 S3·runbook Step 0, 보조 표를 B 갈래에서 질문·통찰 쓰기·공유 모두 생략, 패널만 보임으로 고침 |
| N4 (P2) | `docker compose config`를 기동 뒤 확인으로도 씀 | `config`는 기동 전 **preflight**로만, 기동 뒤에는 `dc exec -T app sh -c '… ${#OPENAI_API_KEY}'`로 실행 중 앱의 실제 endpoint·모델·키 길이를 읽는다(키 값 미출력; 로컬 `sh`로 시험) |
| N5 (P2) | 검증이 일부 이름·정규식만 봄 | `IU_ENV_NAMES` 한 목록을 생성 루프와 `iu_check_env`가 함께 쓰고, 없음·빈 값·`replace-with-*`에서 이름만 출력하며 STOP(IU1_* 포함). 임시 사본으로 생성 후 통과, 일부러 망가뜨린 사본에서 세 가지 모두 탐지 확인 |
| N6 (P2) | L2 폐기가 진행자 종료 체크리스트와 기록의 보존 선택지에 없음 | 가이드 B1 종료 항목과 양식 6절 스택 처분 행에 L2 필수 폐기(보존을 택해도)와 L1 증거 보류 예외를 적었다 |
| N7 (P2) | C2가 일부 면만 나눔, 기대 라벨이 참가자 사본 안에 있음 | C2를 면별 칸(근거와 주장 카드·개요·결정·영역별 상태 줄·이해와 입장·내게 필요한 행동)으로 더 쪼갰고, 기대 문구는 양식 7절 "진행자 참고"로 옮겨 인쇄 때 빼며 가이드 A5에 순서(C2-0 먼저)를 적었다 |
| N8 (P2) | 발표 투어 9행·계획 9번이 지워진 `experience-report.md`를 가리킴 | 둘 다 보관된 dry-run 보고 §3 계약 표와 초과 네 화면 이름을 가리키고 홈 spec 행은 제외 |
| N9 (P2) | smoke 명령이 그대로 붙여 넣기 어려움 | `read -r -p`로 `IU_HOST`를 받고, 따옴표 친 URL, 서브셸 `( cd e2e && … )`, `iu_env &&`로 `.env`를 로드. 문서의 모든 bash 블록을 `bash -n`으로 문법 검사 |
| N10 (P2) | 보고가 빈 `docker compose ls -a`가 증명하는 범위를 과장 | 보고 §2 D2 행과 §8에 증명하는 것(컨테이너 있는 프로젝트 없음)과 못 하는 것(컨테이너 없는 이름 붙은 볼륨), 실행 전 볼륨 확인을 하지 않았음을 적고, 다음 파괴적 D2 재실행 전에 해석된 프로젝트 이름과 `docker volume ls --filter label=com.docker.compose.project=…` 0개 확인을 요건으로 추가 |

2026-11-21 라운드 4(Main 최종 확인: 네 경로 잔여 불일치):

| 등급 | 지적 | 처리 |
|---|---|---|
| R4-1 (P1) | `IU_AI`·`IU_PROJECT`·`IU_APPROVED_BASE_URL`을 `.env` 로드 전에 정해 `.env`가 덮어쓸 수 있었고, 로드 실패가 막히지 않았다. 데모 도우미·README 링크도 같은 문제 | 도우미 정의 블록이 `.env`를 **먼저** 읽고(실패 보고) 결정을 **그 뒤에** 설정한다. `iu_env`는 호출마다 결정을 `local`로 저장→`.env` 로드→복원하고, 로드 실패·빈 `IU_PROJECT`면 STOP. 이름 목록은 `.env`가 덮어쓸 수 있는 변수 `IU_ENV_NAMES` 대신 함수 `iu_env_names`로 바꿨다(시험에서 적대적 `.env`가 변수를 비워 모든 `dc`를 막는 문제를 발견해 고침). 적대적 `.env`(`IU_AI=on`, `IU_PROJECT=evil`, `IU_APPROVED_BASE_URL`, 빈 `IU_ENV_NAMES`, 프록시 URL, 실제 형태의 키)에도 `docker` 스텁이 `-p ideapot-iu1`, `key_len=0`, `ai=off`만 보았다. `demo-presentation.md`는 README 링크를 "배경 읽기 전용(게이트 없는 기동 명령, 따르지 말 것)"으로 바꾸고 배포·reset 블록이 같은 도우미와 `iu_check_env`를 쓰게 했다. 계획 Turso 문단은 raw compose 기동 설명을 지우고 게이트된 runbook으로 가리킨다 |
| R4-2 (P2) | Branch B 지침이 곳곳에서 달랐다 | "비공개 AI 패널만 보인다 — 질문 없음, 통찰 쓰기 없음, 공유 없음"을 runbook·가이드 체크리스트·보고 체크리스트·계획의 투어 4번·S3·모델 없음 행에 같은 문구로 통일 |
| R4-3 (P2) | 기록 양식 C2-0 앞 참가자 질문에 정확한 라벨 포함 | C1-4·C1-5와 C2-5d를 중립 설명("지금 내가 할 일이라고 알려 주는 목록", "화면 맨 위의 한 줄 안내")으로 바꾸고 출처 칸도 라벨 없이. 참가자 절 2에서 정확 라벨 grep 0건, 정확 라벨은 7절에만 |
| R4-4 (P2) | 가이드 순서가 Step 0 → `.env`로 거꾸로, 검사 실패 뒤 다음 블록이 기동할 수 있음, smoke의 `TRACER_*` 미공급, 계획의 낡은 smoke·D2 | 가이드 당일 순서를 `.env` 준비·검증 → Step 0으로. `dc`가 `iu_check_env`를 선행 조건으로 걸고(적대·플레이스홀더·문법 오류·없는 `.env` 모두 `dc`/`iu`가 STOP, 스텁 호출 0), 같은 검사를 smoke 블록도 선행한다. smoke 블록이 `TRACER_*`를 `${!v:-smoke-only}`로 직접 채운다(`.env`에서 지운 뒤 길이 10/10/10 확인; 문서에 비밀번호 리터럴 없음). 계획 D4는 runbook 블록을 가리키고, D2에는 같은 호출 환경에서 이름을 읽고 `docker volume ls --filter label=…` 0개를 확인하는 사전 요건을 더했다(narrow 환경으로 `ideapot`·볼륨 0 시험). 보고 §8도 같은 문장으로 고침 |

- 준비 마감 확인: `.env` 또는 이전 셸에서 `IU_APPROVED_BASE_URL`을 물려받지 않으며, 직접 OpenAI 엔드포인트 외에는 A 갈래가 중단된다. 문서 Bash 블록 14개 구문 통과. 임시 `.env`와 비밀이 아닌 검사값으로 Compose 설정 5건 확인(A 승인값 없음·프록시 승인값·엔드포인트 불일치 차단, 직접 엔드포인트 통과, B 키 길이 0). 스택 시작 또는 외부 호출 없음. 새 시드의 발표 투어는 결정이 없는 상태를 보여 준다.

## Design Notes

**SM-C1·SM-C2의 정의와 출처.** PRD `prd-ideapot-shared-context.md` :252(SM-C1, 연결 FR-14–FR-19), :253(SM-C2, 연결 FR-4–FR-7, FR-16–FR-17). spec Success signal :162("같은 검토에서 당사자가 읽기·질문·알림 부담이 늘지 않았고(SM-C1), 요약이 이견·불확실성·근거 접근 한계를 지우지 않았으며(SM-C2) …"), :164(두 번째 마일스톤 D69 — 이 엔트리). epic Outcome :19·E2 :26(SM-C2를 요약·접힘 규칙으로)·E10 :34·Done when 6 :43. change §5.4 성공 기준 3·5. 둘 다 **역효과 지표**(counter-metric)다: 성공을 양으로 사지 않았는지 당사자가 확인한다(review-rubric :26). 수치 목표는 없다(OQ-3, D82). SM-C3(공개 경계)은 이 엔트리의 확인 대상이 아니지만, 경계 위반은 STOP L1로 다룬다.

**SM-C1의 비교 기준(USER-DECISION 5, 사용자 확정 2026-11-21).** "늘지 않는지"의 비교 대상은 "평소 팀이 같은 종류의 판단을 따라잡는 방식(문서·회의·메신저)"이고, 참가자가 주관적으로 확인한다. 답은 줄었다 / 같다 / 늘었다 / 모르겠다 + 근거 화면 + 한 줄 의견이다.

**시나리오(plan-only, 합성).** 사안 「배송 알림 개편 1단계 범위 (합성 사안)」, 목적 "가상 고객사(식자재 도매, 가상)의 배송 알림 개편 1단계에 무엇을 넣고 무엇을 미룰지 합의한다. 합성 사안이며 실제 팀 자료와 개인 정보가 없다." KF-2(EXPERIENCE :270 "초기 계획의 서로 다른 해석을 정렬")에 맞춰 계획서의 모호한 낱말 하나가 해석 차이를 만든다.

| 자료 키 | 제목 | 공개 | 등록자 | 담은 것 |
|---|---|---|---|---|
| `phase1-plan` | 1단계 계획 초안 | Topic members | iu-owner | "실시간 알림"이 도착 시간대 문자인지 위치 추적인지 모호; 일정·범위 초안 |
| `customer-interviews` | 가상 고객 인터뷰 요약 | Topic members | iu-owner | v1: 고객은 정확한 도착 시간대를 원함. v2(라이브): 한 지점이 문자 대신 앱 푸시만 원함, 야간 알림 거부 |
| `cost-memo` | 내부 비용 추정 메모 | Only me | iu-owner | 위치 추적 비용 가정(가상 수치) — 소유자만 읽음 |

SM-C2 장치(세션 단계가 만들고 dry-run D5가 확인):

| 장치 | 누가·어디서 | 보일 곳 | 확인 문항 |
|---|---|---|---|
| 미해결 이견 | iu-research가 iu-dev 주장에 이의 제기(해결하지 않음) | 개요 `Current context`, 근거와 주장, 결정 영역 요약 | C2-1 |
| 조건부 가정 | iu-dev 주장(검증 상태 조건부 가정, 확인 조건), 결정 문구의 Conditions | 주장 기록, 결정 | C2-2 |
| 알려진 불확실성 | 결정 문구의 Known uncertainty | 결정, 공식 미리보기 | C2-3 |
| 근거 접근 한계 | iu-owner가 `cost-memo`를 인용한 주장 | 다른 사람: `… cited evidence item(s) you cannot access — a limit of independent review, not a rebuttal`; AI 답의 "일부 관점이 빠짐"(나오면) | C2-4 |
| 근거 변경 | iu-owner가 인터뷰 v2 등록 | `Not current — …`, `Needs your attention`, `Impact` | C2-5, C1-4 |

**역할 카드(plan-only handle, 관리자 CLI로 만듦).** `iu-owner`(제품 오너: 핵심 질문, 결정 문구, 비용 메모 인용 주장, v2 등록 — 팀원 한 명이 맡고 사용자는 진행·관찰), `iu-dev`(배송 개발: "실시간 알림"을 위치 추적 포함으로 읽고 조건부 가정 주장), `iu-research`(고객 조사: 인터뷰 근거로 이의 제기, 해결하지 않음), `iu-support`(고객 지원: 알림 빈도 부담을 이유로 결정에 Hold), 다섯째 선택 `iu-design`(문구·화면 관점, 자유). 카드는 입장의 방향만 주고 문장은 참가자가 쓴다. relate 이유는 역할 한 줄(예: "배송 개발 역할 — 1단계 구현 범위 판단"). 참가자 수가 3이면 iu-owner·iu-dev·iu-research, 4면 + iu-support.

**발표(USER-DECISION 1).** 사용자가 프로젝터에서 데모 사안(`Pilot onboarding scope`)을 jimin으로 보인다. 15–20분 투어 + 5분 게이트 보고:
1. 배경(3분): epic 12의 목표(E1–E10), 하지 않은 것(서버 문장은 영어 — epic-locale-completion, AI 진행 상태 — epic-facilitation-initiative).
2. 셸과 개요: `Skip to main content`, workspace-nav(`Current topic`, `Main flow`/`Other areas`), context-header, 신원·`Sign out`, `Next step`(지시가 아닌 안내), `Current context`(결정적 요약, AI 아님), 영역 상태 줄(`Areas`).
3. 근거와 주장: 자료 카드와 detail-disclosure, 주장 기록 폼(오류를 한 번에, 첫 오류로 포커스 — 일부러 빈 칸 제출).
4. 비공개 AI 보조 패널(`Private AI facilitation`, `Open private session`)과 공유 미리보기 — 비공개 기본. **B 갈래(AI 미사용)에서는 패널만 보인다 — 질문 없음, 통찰 쓰기 없음, 공유 없음**(모델이 없으면 비공개 세션이 열리지 않아 통찰 칸도 나오지 않는다).
5. 이해와 입장·결정: 구성원별 상태 표(alignment-record·consensus-panel), 기호와 이름이 있는 상태.
6. 그 밖 영역: `Impact`, `Artifacts`, `Concepts`, `Client relay`, `Settings`(빈 상태도 계약이다).
7. 홈 `Needs your attention`.
8. 작업 모드(`Switch to simple view` → `Work mode: Simple view · read-only` → `Switch to full work`), 로케일(`한국어로 보기`).
9. 게이트 보고(내부 진단): 차단 다섯 기준과 보고만인 예산, **보관된 dry-run 보고 §3의 계약 행 표**(생성물 `experience-report.md`는 정리 때 지워지므로 쓰지 않는다)에서 초과 네 화면(sign-in 입력, topic-evidence 길이·행동, topic-impact·topic-refused 탭 정지) — "세션에서 이 화면들이 실제로 무거운지 봐 달라". 홈 spec 행 두 줄은 시험이 버튼을 심은 값이라 목록에 넣지 않는다.
진행 순서 12단계(`docs/demo-presentation.md` Run order)를 발표에서 다 하지는 않는다(팀이 곧 합성 사안에서 직접 한다). 사용자가 원하면 전체를 한다(대안).

**세션(USER-DECISION 2, 기본 120분).** 발표 25 → 고지·로그인 5 → 내부 사용 60 → 개인 확인표 15 → 회고 15.
- S0 로그인·로케일: 각자 자기 브라우저 프로필 하나, 자기 역할 계정. 로케일은 각자 고르고 기록(한국어 권장; 서버 문장은 영어로 남는 알려진 한계).
- S1 첫 파악(5분, 아무것도 누르기 전): 개요만 보고 현재 판단·핵심 근거·남은 불확실성·내 다음 행동을 종이에 적는다 → C1-1·C1-5 첫인상 즉시 표시.
- S2 근거와 주장(15분): 자료 열기; iu-dev 주장; iu-owner의 비용 메모 인용 주장; iu-research 이의 제기.
- S3 비공개 AI(10분, A 갈래만): 각자 1–2 질문(합성 내용만), 원하면 통찰 하나 공유. **B 갈래(AI 미사용)에서는 S3 전체를 건너뛰고 패널만 보인다 — 질문 없음, 통찰 쓰기 없음, 공유 없음.**
- S4 이해와 입장(10분): iu-owner 핵심 질문 → 각자 이해 확인·입장.
- S5 결정(10분): iu-owner 문구 제안(Conditions, Known uncertainty) → 각자 표명(카드 방향대로; Agree만 하지 않음).
- S6 변경(5분): iu-owner가 v2 등록 → 각자 결정·개요·`Needs your attention`·`Impact`를 본다.
- S7 간단보기(5분): 한 번 전환해 읽고 되돌린다.
진행자는 단계 시작·끝 시각(그룹 단위), 막힌 곳, 받은 질문, 그리고 자기 화면에서 영역 선택부터 주요 행동까지의 탭 정지 수(EXPERIENCE :112 보조 관찰값, 차단 아님)를 적는다.

**안전 규칙(가이드 첫 장).** 실제 팀 내용·개인 정보 금지(AI 질문 포함); 세션 비밀번호는 다른 곳에 쓰지 않음; 한 사람 한 브라우저 프로필; 다른 사람 화면에서 비공개로 보여야 할 것이 보이면 즉시 손을 든다(L1); 화면 녹화 안 함; 확인표는 본인이 쓰고 본인이 확인.

**기록 양식(`record-template.md`).**
0. 메타: 날짜, HEAD, 이미지 id, 백엔드(PG/Turso), 모델(실제 OpenAI `gpt-6-luna` / 가짜 / AI 미사용), 승인(시각, 승인자 계정, 대상 사안 수, 응답 저장 끔, 호스팅 도구 없음), 발표 청중 수, 참가자 수, 각자 로케일·화면 폭.
1. 발표 체크리스트(투어 1–9 완료 표시, 질문).
2. 참가자별 확인표 P#(역할): SM-C1 — C1-1 읽기 부담(사안을 열고 핵심을 파악하는 데 읽은 양; E1), C1-2 시간(체감), C1-3 질문 부담(핵심 질문·AI 질문·요청 중 불필요한 것), C1-4 알림 부담(`Needs your attention`의 불필요·중복·이유 없는 항목), C1-5 행동 찾기(`Next step`·필요한 행동), C1-6 역효과 점검(질문 수·공개량을 늘려 이해를 산 흔적). SM-C2 — C2-1 미해결 이견, C2-2 조건·if 전제, C2-3 불확실성, C2-4 접근 한계(`… you cannot access`, "일부 관점이 빠짐"), C2-5 변경 뒤 `Not current`와 이전 표명 보존, C2-6 역효과 점검(분량이 줄어 좋아 보였지만 빠진 것). 문항마다 답(C1: 줄었다/같다/늘었다/모르겠다; C2: 보였다/안 보였다/모르겠다) + 화면·영역 + 한 줄. 보조: UX-3 구성(개요 + 영역)으로 길을 찾았는가, 간단보기. 끝에 "본인 확인(P#)".
3. 진행자 관찰 기록(그룹 시각표, 막힌 곳, 탭 정지 보조값).
4. 예산 보고 검토: dry-run의 계약 행 표(screen | length | inputs | actions | tab stops | over)와 같은 이름 행동 `none` 무리 수, 화면별로 참가자 체감 연결, **사용자 결정란**(보고만 유지 / 항목·화면별 차단 전환).
5. 발견 사항 표: F# | 내용 | 화면 | 등급 B/M/L | SM 연결 | 처리 제안 | 사용자 결정.
6. 사용자 결정·후속: 예산, 발견 처리, 스택 처분, 2회차 메모.

**epic Notes 형식(예, 한국어, 날짜 필수).**
```
- Note: 엔트리 14 내부 사용 1회차(2026-MM-DD) — 사용자 발표 완료(청중 N명), 팀이 합성 사안 「배송 알림 개편 1단계 범위」로 KF-2 수행. 참가자 P1–P4(역할: 제품 오너·배송 개발·고객 조사·고객 지원). PG compose, HEAD `xxxxxxx`. 모델: OpenAI gpt-6-luna(실제), 승인 2026-MM-DD 승인자 운영자, 대상 사안 2(합성·데모), 응답 저장 끔. 상세: internal-use-1/record-2026-MM-DD.md.
- Note: SM-C1 확인(2026-MM-DD) — P1 같다(…), P2 줄었다(…), P3 늘었다(결정 영역 길이), P4 …
- Note: SM-C2 확인(2026-MM-DD) — P1 이견·조건·불확실성·접근 한계 모두 보였다, P2 …
- Note: 발견 사항(2026-MM-DD) — F1 …(M, 엔트리 23 제안 승인), F2 …(L, deferred-work 14 절) …
- Decision: 기본 보기 예산은 보고만 유지한다 / {항목}을 차단으로 올린다(엔트리 N) (사용자 결정, 2026-MM-DD).
```

**승인 의미.** `purpose`는 서버가 `"demo"`로 고정해 비교하므로 합성 사안 승인도 `demo`다. 그 이름이 내부 사용을 포함한다는 해석은 D69("모델 전송은 사안별 데이터 처리 승인을 거칩니다")에 기댄 것이고 기록 0절에 적는다; 이름을 바꾸는 일은 이 엔트리 밖(코드)이다. 합성 시드는 fixture 승인(합성 사안만)을 남겨 데모 승인을 대체하므로, **A 갈래(사용자의 서면 승인 뒤, AI 켬)에서만** 마지막에 `admin data-processing approve --topic-id <합성> --topic-id <데모>`를 한 번 더 한다. B 갈래(키를 비워 기동)에서는 하지 않는다 — 시드가 승인 기록을 이미 남기므로 승인 명령을 건너뛰는 것만으로는 AI가 꺼지지 않고, 스위치는 앱이 받는 키 하나다(runbook Step 0). D82의 최소 기준(학습 미사용, 응답 저장 끔, 호스팅 도구 없음, abuse 로그 30일, 하위 처리자 확인) 중 저장·도구는 명령 인자가 강제하고, 나머지는 사용자가 C1에서 확인해 기록 0절에 적는다.

**runbook 순서(`docs/internal-use.md`가 유일한 절차 문서).** 실행 가능한 명령은 계획에 두지 않는다: 갈래 없는 복사본은 AI를 켠 채 기동할 수 있다(리뷰 3 N1). 순서만 적는다: `.env` 준비(자리표시 전부 교체·검증) → Step 0(서면 승인 여부로 A/B 갈래 결정, `iu_env`·`dc`·`iu` 도우미 정의, 기동 전 `config` 점검) → 빌드·기동(`dc`) → 기동된 앱의 실제 환경 확인 → 시드(데모, 합성 ×2 `cmp`) → 역할 계정(`admit` → `relate --reason`) → (A 갈래만) 두 사안 승인 → smoke → 세션 → 정리(L2는 필수 폐기). 모든 compose 명령은 `-p "$IU_PROJECT"`와 갈래 확인을 거친다. 세션 스택이 떠 있는 동안 `e2e/compose-e2e.sh`·narrow 금지.

**Turso(USER-DECISION 3의 대안).** compose의 production `app`은 PG만 쓴다. Turso 경로는 같은 이미지·같은 `blobs` 볼륨에 `IDEAPOT_BACKEND=turso`·`IDEAPOT_TURSO_DB_PATH`를 주는 방식이지만, **계획에는 compose 기동 명령을 적지 않는다**: 모든 기동·시드·관리 명령은 AI 갈래 확인과 `.env` 검증을 거치는 **`docs/internal-use.md`의 게이트된 `dc`/`iu`와 그 문서의 "Turso option"으로만** 한다(README "Native Turso dev backend": 같은 쌍·같은 blob 디렉터리, `RUST_LOG` 비움). compose 파일을 바꾸지 않는 경로라 dry-run이 같은 대본으로 통과할 때만 쓴다. 통과하지 않으면 PG로 한다(STOP B5).

**dry-run(오케스트레이터 혼자, 라이브 전).**
- D0 사전: `git rev-parse HEAD`; `git status --short -- crates e2e migrations migrations-turso Dockerfile docker-compose.yml` 빈 출력; `df -h /mnt/build`(로드맵 §6: 여유 200G 미만이면 `docker builder prune -af`를 시작 때만); `ss -ltn`으로 8080·5432 비어 있음; LAN 주소 확인.
- D1 도구 자기 검사: `e2e/compose-e2e.sh --self-test`, `e2e/compose-e2e.sh --dry-run pg`(Turso를 고르면 `--dry-run turso`) — 파괴 없음.
- D2 브라우저 회귀와 예산 보고(기본 프로젝트, 세션 스택 기동 **전**): **사전 요건(파괴적 `down -v`가 해석할 대상 확인)** — 스크립트와 **같은 호출 환경**(저장소 루트, 스크립트가 쓰는 `COMPOSE_FILE`·`--profile`, 환경의 `COMPOSE_PROJECT_NAME`)에서 `docker compose config --format json`을 `jq -r .name`으로 읽은 프로젝트 이름(narrow 스크립트: `COMPOSE_FILE=docker-compose.yml:/tmp/e2e-gate-override.yml:/tmp/e2e-override.yml`과 `--profile e2e`; `compose-e2e.sh`: `docker-compose.yml:e2e/compose-gate-override.yml`)으로 `docker volume ls --filter label=com.docker.compose.project=<그 이름> -q`가 **0개**임을 확인하고, 있으면 중단해 사용자에게 묻는다(`docker compose ls -a`의 빈 출력만으로는 충분하지 않다 — dry-run 보고 §8). 그 다음 `bash /tmp/ideapot-e2e-narrow.sh pg "smoke.spec.ts kf2-demo.spec.ts experience-gate.spec.ts"` → `8 passed`. narrow가 없으면 `e2e/compose-e2e.sh pg`(전체 249). 끝나면 `e2e/test-results/experience-report.md`의 계약 행·같은 이름 행동 요약을 보고서로 옮긴다(파일은 커밋되지 않고 정리 때 지워진다). Turso를 고르면 같은 것을 `turso`로. 알려진 flake(로드맵 §6)는 단독 재실행으로 판정한다.
- D3 dry 스택: runbook대로 `ideapot-iu1-dry` 기동, 데모 시드, 합성 시드 **두 번**(출력 `diff` 0), 역할 계정 셋(버리는 비밀번호), admit·relate, 두 사안 승인.
- D4 smoke: 명령은 `docs/internal-use.md` "Smoke" 절의 블록(`iu_check_env`·`iu_env`, 서브셸의 `e2e/`, smoke 전용 `TRACER_*` 값과 `IDEAPOT_CLI`를 블록이 직접 채움)을 그대로 쓴다 → `1 passed`. 계획에는 명령을 복사하지 않는다.
- D5 대본 걷기: 저장소 밖 일회용 Playwright 스크립트(12 계획 AC 3 선례) 또는 브라우저 도구로, 사람마다 별도 컨텍스트. (a) 발표 투어 1–8의 모든 라벨이 데모 사안에서 보인다; (b) 합성 사안에서 S0–S7을 iu-owner와 역할 셋으로 끝까지 한다; (c) SM-C2 장치 다섯이 표의 자리에 보인다; (d) 모델 키가 있으면 두 사안에서 각 한 번 비공개 질문이 답을 받는다(승인 대체 확인); (e) `iu-operator`의 홈에 두 사안이 없다; (f) `한국어로 보기` 뒤 합성 사안 개요가 한국어 카탈로그로 그려진다(서버 문장 영어는 알려진 한계); (g) 간단보기 왕복. 화면 갈무리는 저장소 밖에 두고 D7에서 지운다.
- D6 문서 고침: 명령·라벨이 어긋나면 T2–T5 문서를 고치고 그 판으로 D3–D5의 해당 단계를 다시 한다.
- D7 정리: `docker compose -p ideapot-iu1-dry --profile demo down -v`; 일회용 스크립트·갈무리·`/tmp/iu1-*.json` 삭제; `e2e/test-results` 정리(로드맵 CleanHuge 방식); 루트 `target/` 없음.
- D8 보고서 `internal-use-1/dry-run-<date>.md`(한국어): HEAD, 명령·종료 코드, 수치, 예산 표·같은 이름 행동, 발견 사항(B/M/L), 고친 문서, 남은 위험, C1 질문.

**결함 분류.**

| 등급 | 예 | 그 자리 | 세션 뒤 |
|---|---|---|---|
| B | 비공개 경계 위반(다른 사람의 비공개 세션·`Only me` 본문·공유하지 않은 통찰), 권한 판정 오류, 기록 유실·다른 사람/버전으로 기록, 요약이 이견·조건·불확실성·접근 한계를 지움(SM-C2 실패 = E2 회귀), KF-2 진행 불가 | 경계 위반은 즉시 중단(L1). 그 밖은 그 단계 건너뛰고 계속 | 이 epic의 새 엔트리(`after=[14]`) 제안, 사용자 승인 뒤 추가. epic 닫기 전에 수정과 해당 참가자의 좁은 재확인(2회차 아님) |
| M | 게이트가 못 잡은 차단 기준 위반(보이지 않는 주요 행동, 대비, 44px, 카탈로그 밖 문구), 빠진·틀린 `Not current`·알림, 여러 사람이 같은 곳에서 막힘 | 기록, 계속 | 새 엔트리 제안(이 epic 또는 소유 epic) |
| L | 문구·배치·예산 초과 체감·편의 | 기록 | `deferred-work.md` 14 절 또는 소유 epic(서버 문장·한국어 기본 → epic-locale-completion, AI 진행 상태 → epic-facilitation-initiative) |

"지금 고침"을 사용자가 고르면 그것은 14 안의 수정이 아니라 epic을 닫기 전에 실행할 새 엔트리다. 14는 기록이 갖춰지면 done이다(티켓 verify). SM-C2 B 등급은 14의 done을 막지 않지만 epic Done when 2를 막는다.

## Verification

메인 오케스트레이터가 단계 끝마다 실행한다. 이 엔트리에는 cargo 빌드·시험이 없다(제품 코드 0). Docker는 한 번에 한 스택만.

**Commands:**
- T1: `jq -e '.schema_version == 4 and (.accounts|length) == 2 and (.topics[0].materials|length) == 3 and .data_processing.purpose == "demo" and .data_processing.store_responses == false' demo/internal-use-1/fixture.json` — `true`; `for f in demo/internal-use-1/materials/*.md; do iconv -f UTF-8 -t UTF-8 "$f" >/dev/null || echo BAD "$f"; done` — 출력 없음.
- T2/T3: `rg -n 'internal-use.md' README.md` — 1줄; T3 라벨 점검: 문서의 `**…**` 라벨을 뽑아 `rg -F` 대조(Tasks T3) — 없는 라벨 0(동적 문구는 형식 앞부분으로 확인해 Notes에 적음).
- 비밀·개인 정보: `git grep -nE '(PASSWORD|API_KEY|CURSOR_KEY)=[^[:space:]]+' -- docs demo _bmad-output/initiative-ideapot-shared-context/epic-experience-conformance/internal-use-1` — 0줄; 기록 파일에 실명이 없음을 사용자가 확인.
- T6: Design Notes "dry-run" D0–D8의 명령과 기대값(`8 passed`, 시드 diff 0, `1 passed`, D7 빈 출력).
- 범위: `git diff --stat <baseline_revision>.. -- crates e2e migrations migrations-turso Dockerfile docker-compose.yml .env.example config xtask` — 빈 출력.
- T9: `rg -n '엔트리 14 내부 사용 1회차|SM-C1 확인|SM-C2 확인|기본 보기 예산' _bmad-output/initiative-ideapot-shared-context/epic-experience-conformance/epic-experience-conformance.md` — 날짜가 있는 줄 다섯 종류.
- T10: `docker compose -p ideapot-iu1 ps -a` — (폐기 결정이면) 빈 출력; `tickets.py … next`가 14를 내지 않는다.

**Manual checks:**
- C1: dry-run 통과 뒤 사용자가 라이브 세션 날짜·참가자를 준다(Plan Change Log에 날짜와 함께). T7 시작 전에 사용자의 서면 데이터 처리 승인이 기록 0절에 있다.
- T8 직후: 참가자 각자 자기 확인표 줄을 확인했다(기록 2절 "본인 확인").
- T9: 사용자가 발견 사항 처리와 예산 결정을 승인했다(epic Notes의 Decision 줄).

## USER-DECISION DEFAULTS

**승인됨(사용자, 2026-11-21).** 아래 1–12를 쓰인 그대로 쓴다. 4·5·7은 사용자 결정으로 확정했고(Plan Change Log), 2의 날짜는 dry-run 통과 뒤 C1에서 정한다.

1. **발표 청중·범위 = 팀 내부, 축약 투어 15–20분 + 게이트 보고 5분(데모 사안, 프로젝터 jimin).** 대안: 진행 순서 12단계 전체를 세 프로필로 시연(약 30–40분 추가).
2. **세션 = 한 번에 120분**(발표 25, 고지·로그인 5, 내부 사용 60, 확인표 15, 회고 15), 참가자 3–5명 + 사용자(진행·관찰, KF-2 역할 없음). 대안: 발표와 세션을 다른 날로; 사용자가 iu-owner를 직접 맡고 관찰 기록자를 따로 둠.
3. **백엔드 = PG**(compose production `app`, 격리 프로젝트 `ideapot-iu1`). 대안: Turso(Design Notes "Turso", dry-run 통과 조건).
4. **모델 = 실제 OpenAI `gpt-6-luna`(사용자 확정)**, 승인 purpose `demo`, 대상 = 합성 사안 + 데모 사안 둘 다, 승인자 `iu-operator` = 운영자. 사용자의 서면 승인(D82 최소 기준 확인 포함)은 라이브 세션 전 T7 체크리스트 첫 항목이다. 키가 없거나 승인이 없으면 AI 단계 없이 진행하고 "AI 미사용"을 기록한다(가짜 모델은 쓰지 않음).
5. **SM-C1 비교 기준 = 평소 팀 방식 대비, 참가자 주관 확인(사용자 확정).** 답은 줄었다/같다/늘었다/모르겠다 + 근거 화면 + 한 줄이다. Design Notes의 "첫 데모 대비" 추가 문항은 쓰지 않는다.
6. **언어 = 기록 한국어, 합성 자료 본문 한국어, 화면 로케일은 각자 선택(한국어 권장)·기록.** runbook·발표 순서는 `docs/` 관례대로 영어. 대안: 자료 영어(e2e·데모와 같게).
7. **계정 = 역할 handle(`iu-dev` 등)을 관리자 CLI로**, 비밀번호는 운영자가 무작위로 만들어 각자에게 따로 전달, handle-실명 대응은 저장소에 없음. 대안: 참가자가 고른 handle.
8. **장소 = 이 워크스테이션의 LAN 주소, HTTP(D62).** 대안: 별도 사설망 Docker 호스트(12의 데모 호스트).
9. **dry-run 보고를 커밋한다**(비밀·개인 정보 없음; 준비의 증거, 2회차가 참고). 대안: 커밋하지 않고 요약만 기록 0절에.
10. **세션 뒤 스택 폐기**(`down -v`, 기록 정리와 사용자 확인 뒤). 대안: 2회차까지 보존(합성 데이터만 있음).
11. **12.12 남김 중 사용자 몫**(상수 경유 우회의 AST 도입 여부, CI에 없는 여섯 단계 `clippy_s3`·`clippy_extract`·`local_blob`·`extraction`·`pg_context_change`·`pg_sharing`)은 **남김 유지**로 묻고 답을 deferred 14 절에 적는다. 같은 이름 행동·예산은 세션 결과로 결정한다.
12. **위험 `medium`**(티켓 그대로): 제품 변경은 없지만 외부 모델 전송, 사람의 일정, 결정 다섯이 걸린다.

## STOP 항목

**계획 단계: 닫힘(사용자 결정 2026-11-21, Plan Change Log).**

- **S1 — 일정·참가자·형식 → 닫힘.** 준비(T1–T6, dry-run)를 먼저 하고 라이브 날짜·참가자 배정은 dry-run 통과 뒤 C1에서 받는다. 형식은 USER-DECISION 1·2·7·8 그대로.
- **S2 — 모델·키·승인 → 닫힘.** 실제 OpenAI `gpt-6-luna`, purpose `demo`, 두 사안. 서면 승인은 T7 세션 전 체크리스트 항목이다(계획 차단 아님). dry-run 때 키가 `.env`에 없으면 보고에 "AI 경로 미검증"을 적고 T7 전에 다시 확인한다.
- **S3 — SM 정의 → 닫힘.** 정의는 PRD :252–253, SM-C1 비교 기준은 평소 팀 방식(참가자 주관).

**준비·dry-run 중 발견하면 멈추고 보고(괄호 안이 기본):**

- **B1 — 제품 결함.** dry-run에서 B·M 등급 결함. 고치지 않는다. (a) 보고서에 적고 C1에서 세션을 그대로 할지 묻는다 — **기본**; B 등급 비공개 경계 결함이면 세션을 하지 않고 새 엔트리를 먼저 제안한다.
- **B2 — 시나리오 요소가 화면에 없다**(예: `Only me` 인용 주장이 접근 한계 표시를 만들지 않음, 빈 `members` 시드 거절). (a) 그 요소를 시나리오에서 빼거나 같은 효과의 다른 요소로 바꾸고 Plan Change Log에 적는다 — **기본**; SM-C2 장치 다섯 중 둘 이상을 만들 수 없으면 멈춘다.
- **B3 — compose·Dockerfile·`.env.example` 변경이 필요해 보인다**(포트 충돌, 서비스 부족). 기본: 멈춤(Never). 저장소 밖 일회용 override로 해결할 수 있으면 사용자 승인 뒤 그렇게 하고 runbook에 적는다.
- **B4 — 승인이 두 사안 중 하나에서 효과가 없다.** 기본: 멈춤(승인 의미를 잘못 읽은 것이면 runbook만 고침).
- **B5 — Turso 경로 실패**(Turso를 고른 경우). 기본: PG로 진행하고 기록.

**세션 중(사용자·진행자):**

- **L1 — 비공개 경계 위반.** 즉시 중단, `docker compose -p ideapot-iu1 stop app`, 볼륨 보존(진단용, `down -v` 금지), 기록, 사용자 결정. 기록은 그때까지의 확인표로 남긴다.
- **L2 — 실제 자료·개인 정보 입력.** 그 입력을 멈추고 시각·종류만 사건으로 기록(내용은 적지 않음). AI로 나갔으면 그 사실을 기록. 세션 뒤 스택 폐기(USER-DECISION 10과 무관하게).
- **L3 — 그 밖의 결함.** 기록하고 계속한다(분류표). 핫픽스·재배포 없음.
- **L4 — 참가자가 기록을 원하지 않음.** 그 참가자의 줄은 "미기록(본인 선택)"으로 둔다. 참가자별 결과가 둘 미만이면 사용자에게 1회차로 인정할지 묻는다.

**세션 뒤:**

- **P1 — SM-C2 부정 확인.** E2 회귀로 새 엔트리를 제안하고 epic 닫기를 보류한다. 사용자 결정.
- **P2 — 예산 차단 전환.** 사용자가 항목·화면을 차단으로 올리면 게이트 변경은 새 엔트리다(EXPERIENCE :112·epic Decision의 "보고만" 문장 갱신 포함). 14는 결정을 기록만 한다.
- **P3 — 발견 사항의 티켓화.** `tickets.toml` 추가·deferred 이동은 사용자 승인 뒤에만.

**의존 이름(모두 확인(HEAD) `1e15aa2`; plan-only는 표시).**
- 시드·관리: `ideapot-cli seed --fixture … --json`(schema 4, `SeedFixture` :1037, 계정 2 이상 :1150, 등록자 규칙 :1178, 승인자 :1404, `stable_command_id` :1469), `admin account create --handle --password-env`(:876), `admin topic-member admit|relate --topic --actor-id --member-handle [--reason]`(:835), `admin data-processing approve --approver-id --provider --model --purpose --topic-id…`(:947). `demo/fixture.json`(`demo-pilot-onboarding-v1`, jimin·junho·minseo).
- 서버: `permits("openai", model_id, "demo", topic)`(`ai_session.rs` :413), production `OpenAiModel::from_env`·test-kit `test_model::from_env`(`server/src/main.rs` :215–220), `OPENAI_MODEL` 기본 `gpt-6-luna`, `IDEAPOT_QUESTION_LIMIT` 10, `IDEAPOT_CONTEXT_INPUT_BUDGET` 12000.
- compose: `postgres`·`app`·`daemon`·`demo-seed`(프로필 `demo`), 볼륨 `pgdata`·`blobs`; `e2e/compose-e2e.sh`(`--self-test`, `--dry-run`, `pg|turso`), `/tmp/ideapot-e2e-narrow.sh`(저장소 밖).
- e2e: `smoke.spec.ts`(1), `kf2-demo.spec.ts`(1), `experience-gate.spec.ts`(6, 예산 :259), reporter `experience-report.mjs` → `e2e/test-results/experience-report.{json,md}`.
- UI 라벨(`crates/web/src/i18n/en.rs`): `Skip to main content`, `Current topic`, `Main flow`, `Other areas`, `Overview`, `Evidence and claims`, `Understanding and stance`, `Decision`, `Impact`, `Artifacts`, `Concepts`, `Client relay`, `Settings`, `Next step`, `Current context`, `Areas`, `Needs your attention`, `Sign out`, `Private AI facilitation`, `Open private session`, `Switch to simple view`, `Switch to full work`, `Work mode: Simple view · read-only`, `한국어로 보기`, `{count} cited evidence item(s) you cannot access — …`. 낡은 라벨(카탈로그에 없음): `Core summary`, `Reload workbench`, `Reload understanding`, `Reload decision`.
- 계약·결정: PRD SM-C1 :252·SM-C2 :253, spec :162·:164, EXPERIENCE KF-2 :270·기본 보기 예산 :101–112, D65·D69·D73·D74·D80·D82, epic E10 :34·Done when 6 :43, deferred-work 12.12 절 :613·13 절 :623.
- plan-only: `demo/internal-use-1/{fixture.json,materials/*.md}`, 사안 키 `internal-use-1-delivery-notice-v1`, 계정 `iu-owner`·`iu-operator`·`iu-dev`·`iu-research`·`iu-support`·`iu-design`, 환경 변수 `IU1_OWNER_PASSWORD`·`IU1_OPERATOR_PASSWORD`·`IU1_P_<ROLE>_PASSWORD`, compose 프로젝트 `ideapot-iu1`·`ideapot-iu1-dry`(`ideapot-iu1-turso`), `docs/internal-use.md`, `internal-use-1/{session-guide,record-template,dry-run-<date>,record-<date>}.md`.
