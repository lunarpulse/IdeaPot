---
title: '정확성 수정: 열린 이의의 요약 표시(F1)와 에이전트 감사가 확인한 표시·알림 결함'
type: 'bugfix'
ticket: '23'
created: '2026-11-22'
status: in-progress
baseline_revision: '96c1551620c8e9ddf8c4a58d56dbb57a25a0ca3e'
route: 'full'
route_source: 'auto'
risk: 'high'
review: ''
review_source: ''
lenses_ran: []
review_loop_iteration: 0
followup_review_recommended: false
context:
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/epic-experience-conformance/epic-experience-conformance.md'
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/epic-experience-conformance/tickets.toml'
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/ux-ideapot-shared-context/EXPERIENCE.md'
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/architecture-ideapot-shared-context/architecture-ideapot-shared-context.md'
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/deferred-work.md'
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/epic-experience-conformance/internal-use-1/agent-usability-pass-2026-11-22.md'
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/epic-experience-conformance/internal-use-1/dry-run-2026-11-21.md'
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/epic-experience-conformance/story-residual-cleanup-plan.md'
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/epic-experience-conformance/story-refactor-sweep-plan.md'
warnings: ['oversized']
deferred: []
---

표기: **"확인(HEAD)"**는 커밋 `107957a42fc343924cd517a21185ac9575566de8`(브랜치 `feat/epic3-inputs-and-change`, 엔트리 14 닫힘·엔트리 23 추가)에서 `rg`·읽기로 확인한 이름과 줄이다. **"plan-only"**는 이 엔트리가 새로 만드는 이름뿐이다. 줄 번호는 길잡이이고 **찾을 때는 이름으로 찾는다**. 근거 자료는 저장소 밖 감사 `/tmp/iu1-agentpass/audit-defects.md`(결함 감사), `party-recommendations.md`(결정 2·4), `audit-safety.md`와 저장소 안 `internal-use-1/{agent-usability-pass-2026-11-22.md,dry-run-2026-11-21.md}`, `deferred-work.md` 14 절이다. 감사의 줄 인용은 모두 다시 확인했고 틀린 곳은 Design Notes "감사 대조"에 적었다. 선행 `after = [14]`는 충족됐다(14 `done`). 계획 단계 STOP S1–S6은 사용자 결정으로 닫혔다(2026-11-22, 아래 "사용자 결정"과 Plan Change Log). 시작 HEAD가 위와 다르면 Verification "찾기"를 다시 돌려 차이를 Plan Change Log에 적는다.

<intent-contract>

## Intent

**Problem:** 2026-11-22 대체 감사(에이전트 사용성 패스와 코드 감사)가 원인까지 확인한 결함 다섯이 남아 있다. (1) **F1**: 사안 읽기의 요약(`Current context`)은 이의를 읽지 않는다. `summarize`(`crates/application/src/services/workbench.rs:1290-1455`)는 주장·관계·불변식만 보고, 화면 `ContextSummary`(`crates/web/src/context_summary.rs:22-90`)는 서버 절을 그대로 그린다. 그래서 열린 이의(`Reviewing`·`Unresolved`)가 개요·결정 영역의 `Disagreements and limits`에 없다. 이미 접근 필터를 거친 이의가 같은 읽기(`ClaimWire.objections`, `workbench.rs:1193-1203`, AD-8 재확인 `:1222-1232`)에 있는데도 그렇다. E2·EXPERIENCE `context-summary`(L141)·SM-C2 위반이다. (2) **D3a**: 결정 영역 `#wording-review-status`가 "Every related member has stated on decision wording v2."라고 말하는 동안 같은 화면의 집계는 "4 not stated"다. `pending_statements`(`crates/web/src/wording_refinement.rs:99-105`)는 표명이 없는 구성원만 세고 토픽 버전을 보지 않는다. 그러나 집계(domain `consensus`, `crates/domain/src/agreement.rs:696-735`)와 구성원 표(`member_states::statement_state`, `crates/web/src/member_states.rs:347-366`)는 현재 토픽 버전의 표명만 센다. 이 틀린 동작을 단위 테스트 둘이 단언한다(`:799-812`, `:948-978`). (3) **D6a**: 자료 카드의 메타 줄(`crates/web/src/materials.rs:625`)이 현재 버전 번호 옆에 **첫 등록 시각**(`registered_at_micros`; application `workbench.rs:400`·`:722`)을 보인다. (4) **D6c**: 관계를 기록한 구성원이 자기 `Disputes` 관계의 알림을 받는다. `dispute_items`(`crates/application/src/services/attention/items.rs:671-734`)는 관계 기록자(`ClaimRelated.recorded_by`, `crates/domain/src/claim.rs:194-201`)를 보지 않는다. (5) **D6d**: 홈 사안 카드의 "Version n"(`crates/web/src/home.rs:65`, `Msg::TopicVersion` en.rs:35)은 **제목 내용 버전**이다(PG `adapters/src/pg/topic_store.rs:1774-1796`, Turso `adapters/src/turso/topic_store.rs:785-819`가 `title_version`을 넣음). 헤더는 같은 사안을 "Topic v11"로 보인다.

**Approach:** 다섯을 각각 독립 검증할 수 있는 배치로 고친다(K1 F1 → K2 D3a → K3 D6a → K4 D6c → K5 D6d → K6 e2e·문서). 동작 변경은 표시와 알림 수신자뿐이고 도메인 규칙·이벤트·ledger·권한 판정·wire 모양은 그대로다. (1) F1은 사용자 결정 S3대로 `web`의 `ContextSummary`가 같은 읽기의 열린 이의를 `Disagreements and limits` 절 안에 카탈로그 문장(공식 보기가 이미 쓰는 `Msg::PointObjection`과 주장 링크)으로 더한다. 접근할 수 없는 근거를 인용한 이의는 개수 한 줄로만 보인다(새 카탈로그 키 하나, index 2102). (2) D3a는 `pending_statements`가 집계와 같은 기준(현재 토픽 버전의 표명)을 쓰고, 틀린 두 테스트를 바른 단언으로 고친다. (3) D6a는 카드 메타 줄이 현재 버전의 `MaterialVersionWire`(시각·기록자)를 쓴다. (4) D6c는 `dispute_items`가 관계 기록자 본인에게 항목을 만들지 않는다. (5) D6d는 홈 목록 서버 함수가 AD-8 판정에 쓴 같은 스냅샷의 토픽 버전을 넣고 카드 문장이 "Topic v{n}"이 된다(사용자 결정 S4). 각 배치는 단위·application 시험과 가드 제거 증거를 가진다.

## Boundaries & Constraints

**Always:**

- **경계 예외는 사용자 결정 S1 승인 범위만.** 이 epic의 Boundaries는 `web` delivery 계층이다. 이 엔트리는 다음만 그 밖을 고친다: `application` attention 항목 하나(D6c, `attention/items.rs` `dispute_items`)와 그 시험; D6d로 쓰이지 않게 되는 `TopicListItem.version` 필드 제거(`application/src/ports/topic.rs:20-25`, PG·Turso `list_topics`, 그 필드를 채우는 시험 stub 19곳); `wire` `TopicListItemWire.version`의 문서 주석 한 줄(모양 불변). 그 밖의 `application`(`summarize` 포함)·`adapters`·`domain`·`server` 제품 코드는 바꾸지 않는다.
- **AD-8.** 요약의 새 줄은 서버가 이미 접근 필터와 재확인(`workbench.rs:1193-1203`·`:1222-1232`)을 거쳐 보낸 `ClaimWire.objections`만 쓴다. 클라이언트가 숨겨진 기록을 추론하지 않는다. 근거를 볼 수 없는 이의(`inaccessible_evidence_count > 0`)는 제기자·주장·사유·링크 없이 개수로만 보인다(사용자 결정 S3). 새 DOM id 없음. 링크는 지금처럼 `record_anchor` 가명(`claim-{tail}`)이고 기록 UUID는 DOM에 없다(유일한 예외는 원본 내려받기 href, 13 S2).
- **카탈로그.** 새 사용자 문장은 모두 `web` 카탈로그(영어·한국어)다. 새 키는 `// <12.23>` 묶음, index **2102** 하나(확인(HEAD): 마지막 `Msg::UtcSuffix => 2101`, `crates/web/src/i18n.rs:9264`). `EXAMPLES`·`example_index`·en·ko를 함께 고친다(index는 0..N 연속이어야 한다, `examples_cover_every_variant_exactly_once` :9324). 기존 키 23(`Msg::TopicVersion`)의 문장을 바꾸므로(사용자 결정 S4) 그 키를 단언하는 시험을 정확한 새 문장으로 고친다.
- **같은 기준(D3a).** "표명했다"는 이 화면 어디서나 "현재 결정 문구에 대한, 현재 토픽 버전의 표명"이다(domain `consensus` :709-713·`:717-726`, `member_states::statement_state` :356-366, 집계 `tally_text` :469-510).
- **시험은 강화만.** 틀린 동작을 단언하던 두 D3a 시험과 D6c로 바뀌는 수신자 단언은 정확한 새 기대로 바꾸고, 같은 자리에 반대 사례(양성 대조)를 더한다. 부분 일치로 풀기, 단언 삭제, 허용 목록 넓히기는 없다.
- **e2e.** 영어 고정, 이동·폼·구조 선택자는 `e2e/support.ts` helper만(`check:helpers` R1–R8), 시간 대기 없음(상한 있는 `expect`만). 새 스펙 하나 `e2e/correctness-fixes.spec.ts`, 시험 둘(사용자 결정 S6).
- **cargo.** 모든 cargo 명령은 `CARGO_TARGET_DIR=/mnt/build/cargo-magicpot`로, 한 번에 하나만 돈다. bare `cargo clean` 금지. `/mnt/build/cargo`·`/mnt/build/cargo-ra`는 건드리지 않는다. 끝에 저장소 `target/`이 없다.
- **배치 순서.** K1 → K2 → K3 → K4 → K5 → K6. 각 배치 끝의 명령이 통과해야 다음으로 간다. K6의 e2e 작성은 cargo를 돌리지 않는 하위 작업자에게 맡길 수 있다(파일 소유는 Tasks 표).

**Never:** 도메인 규칙·이벤트·ledger·judgement(권한 판정)·projection 스키마·마이그레이션 변경. `wire` 모양 변경과 `MessageCodeWire`·버전 있는 메시지 코드 변경(이 엔트리는 필요 없다; 필요해지면 STOP B4). `summarize`의 기존 절 이름·순서·문장 변경. 공식 보기 `open_points`의 동작 변경(문장 함수 공유만 허용, Design Notes F1). attention 정렬·중요도 규칙(오래된 반대가 Important인 문제, 감사 D1)과 F2(이의를 받은 주장 기록자의 알림 차이) — 이 엔트리 밖. 사용성 정리(비공개 AI 패널, 개요·결정 배치, U1–U4, D1·D2·D3b·D4·D5·D7) — 12.24·12.25 후보. `serde_json::Value`. 새 `#[allow]`. golden `.hex` 고정물. 이전 세대 파일(D32). 시험 약화. 에이전트 감사 기록(`internal-use-1/*`) 수정.

## I/O & Edge-Case Matrix

| 상황 | 입력 / 상태 | 결과 | 오류 처리 |
|---|---|---|---|
| F1 열린 이의 | 구성원 B가 볼 수 있는 주장 C1에 `tracer_observer`의 이의(`Reviewing`, 인용 없음) | 개요·근거·이해·결정 영역의 `Current context` → `Disagreements and limits`에 `Objection by tracer_observer to “C1” — under review`와 `View claim: C1` 링크(href `…#claim-{tail}`, 링크를 따르면 이의 카드가 있는 주장 기록에 착지) | — |
| F1 미해결 | 이의가 `Unresolved`로 결정됨 | `… — unresolved` | — |
| F1 끝난 이의 | `Accepted`·`Rejected` | 요약에 없다(주장 카드에는 그대로) | — |
| F1 접근 한계 | 소유자가 자기 `Only me` 자료를 인용해 낸 열린 이의를 구성원 B가 봄(`inaccessible_evidence_count = 1`) | B의 요약에는 `1 unresolved objection(s) cite evidence you cannot access.` 한 줄만(제기자·주장·사유·링크 없음, 사용자 결정 S3). 자료 제목·본문·id는 페이지 어디에도 없다 | 소유자 자신의 요약에는 그 이의가 보통 줄로 나온다(양성 대조) |
| F1 빈 요약 | 주장·관계는 없고(또는 다른 절이 비었고) 열린 이의만 있음 | 절 단위 `None yet`·전체 빈 줄(`SummaryEmpty`/`EvidenceEmpty`)을 그리지 않는다 | — |
| F1 한국어 | `ip_locale=ko` | `tracer_observer의 이의: “C1” — 검토 중`, 개수 줄 한국어. 절 제목은 서버 영어 그대로(F4 이월) | — |
| D3a 오래된 표명 | 결정 문구 v2, 관련 구성원 넷이 모두 v2에 표명했지만 토픽 v10에서; 지금 토픽 v11 | `#wording-review-status` = `Review needed: decision wording v2 replaces v1. …`, `#wording-review-pending`에 넷 | — |
| D3a 현재 표명 | 넷 모두 v2에 토픽 v11에서 표명 | `Every related member has stated on decision wording v2.`, 대기 목록 없음 | — |
| D6a 새 버전 | 자료 v1(t1, owner) → v2(t2, owner) | 카드 메타 `owner · Version 2 · {t2} · {audience}`, t1 없음. 버전 이력은 그대로 | 현재 버전 항목이 `versions`에 없으면(시험 고정물뿐) 지금 값(`contributor`·`registered_at_micros`) |
| D6c 자기 관계 | R이 OWNER의 주장 A가 B와 다툰다고 기록 | OWNER·다른 구성원에게 `A claim by owner disputes another claim.` 항목, R에게는 없음 | — |
| D6c 남의 관계 | OWNER가 기록한 관계 | 지금처럼 OWNER를 뺀 모든 구성원 | — |
| D6d 홈 카드 | 제목 v1, 목적을 두 번 고쳐 토픽 v{n} | 홈 카드 `Topic v{n}`(헤더의 토픽 버전과 같음), `Version 1` 없음 | — |
| D6d 한국어 | `ip_locale=ko` | `맥락 v{n}`(헤더 `AtTopicVersion`과 같은 낱말) | — |

## 사용자 결정(2026-11-22, 계획 STOP S1–S6, 모두 권장 기본값)

- **S1 경계 예외 = 승인.** `application` attention 항목 하나(D6c `dispute_items`와 그 시험), 죽은 `TopicListItem.version` 제거(`application` 포트·PG·Turso `list_topics`·시험 stub 19곳), `wire` `TopicListItemWire.version` 문서 주석 한 줄. 도메인 규칙·이벤트·ledger·권한 판정·wire 모양·projection 스키마는 그대로다. epic Notes의 Decision 줄은 오케스트레이터가 적는다.
- **S2 F1 등급 = B**(요약이 이견을 지움 = E2 회귀). epic Done when 2는 12.23이 닫힐 때까지 막힌다. 좁은 재확인은 K1 시험과 새 스펙 시험 1이다.
- **S3 F1 위치·문장 = web.** `ContextSummary`가 같은 읽기의 열린 이의(`Reviewing`·`Unresolved`)를 `Disagreements and limits` 절 안 서버 항목 뒤에 그린다. 공식 보기의 문장(`PointObjection`·`ObjectionUnderReview`·`ObjectionUnresolved`)과 `ViewClaim` 주장 링크를 재사용한다. 새 키 `SummaryObjectionsInaccessible { count }` = 2102, 영어 `{count} unresolved objection(s) cite evidence you cannot access.`, 한국어 `접근할 수 없는 근거를 인용한 미해결 이의가 {count}개 있습니다.` 접근할 수 없는 근거를 인용한 열린 이의는 이 개수 줄로만 보인다(제기자·주장·사유·링크 없음). `summarize`와 wire는 바꾸지 않는다.
- **S4 D6d = 접근 판정 데이터의 토픽 버전.** web 서버 함수가 AD-8 판정에 쓴 같은 스냅샷의 `facts.version`을 넣고, 키 23의 문장을 `Topic v{n}`/`맥락 v{n}`으로 바꾸며, 죽은 `TopicListItem.version`을 지운다.
- **S5 D3a = 기준만 고침.** 문장(`ReviewDone`·`ReviewNeeded`·`NotYetStated`)은 그대로다. 틀린 시험 둘을 고치고 반대 사례를 더한다.
- **S6 e2e·wire = 새 스펙 하나.** `e2e/correctness-fixes.spec.ts`, 시험 둘(F1, D6d) → 82 files / 251 tests. wire 모양·`MessageCodeWire`·버전 있는 메시지 코드 변경은 없고, `TopicListItemWire.version`의 뜻이 제목 버전 → 토픽 버전으로 바뀌는 것을 받아들였다.

</intent-contract>

## Code Map

- **F1 서버 읽기(확인(HEAD), 바꾸지 않음 — S3 기본).** `crates/application/src/services/workbench.rs`(3506줄): `read_reflected` :1018, 주장별 이의 채우기 :1193-1203(`objection_models(&snapshot, &allowed)` :1635-1695 — 인용 자료가 `allowed` 밖이면 `cited_evidence: None`·`inaccessible_evidence_count: 1`, :1643-1660), 반환 직전 재확인 :1222-1232(`still_allowed` 밖 인용 → 같은 처리), `summarize(&view, denied.len())` 호출 :1270, `summarize` :1290-1455(절 여섯: `Current purpose`·`Current judgments`·`Key evidence`·`Conditions`·`Disagreements and limits`·`Next actions` :1291-1298; 이의는 읽지 않음; `Disputes` 줄 :1416-1434, 접근 한계 줄 :1435-1440), `objection_status_label` :1623-1633(`Reviewing`·`Accepted`·`Unresolved`·`Rejected`). wire `ObjectionWire` `crates/wire/src/workbench.rs:511-523`(`status`, `raised_by`, `cited_evidence`, `inaccessible_evidence_count`). `summary`의 소비자는 web `ContextSummary` 하나뿐이다(`rg '\.summary\b'`).
- **F1 화면.** `crates/web/src/context_summary.rs`(120줄): 모듈 doc :1-6("nothing is filtered … server's sentences shown as they are" — 이 엔트리가 고침), `ContextSummary` :22-90(`nothing_between` :38-44, 절 루프 :52-71, 절별 `EmptyState` :56-58, 주장 링크 `TopicLink` + `record_anchor("claim", …)` + `Msg::ViewClaim` :59-68, 전체 빈 줄 :73-80). 그리는 곳: `overview.rs:120`(개요), `topic_areas.rs:77`(이해·결정의 `ReliedEvidence`), `workbench.rs:546`(근거와 주장). 재사용할 문장: `official.rs` `open_points` :99-123(`machine_text::OBJECTION_REVIEWING` :140·`OBJECTION_UNRESOLVED` :142 → `Msg::ObjectionUnderReview`/`ObjectionUnresolved`, `Msg::PointObjection { h, body, status }`; index 2084–2086, en.rs:2248-2250, ko.rs:2233-2235), 시험 `open_points_name_each_kind_from_the_catalog` :1311. 링크 착지: `topic_links::anchor_area` :24-30(`claim-`·`objection-` → 개요는 근거 영역, 이해·결정은 그 영역). 주장 카드의 이의 표시 `workbench.rs` `Objections` :656-729(`objection-{tail}` :677, 접근 한계 줄 :691-693). 기존 요약 SSR 시험 `crates/web/src/topic_screen_tests.rs`(`render_summary`, `section(…)`·`item(…)` 고정물 :280-320·:1855). plan-only: `machine_text::SUMMARY_DISAGREEMENTS`, `context_summary::open_objection_text`, `context_summary::objection_lines`, `Msg::SummaryObjectionsInaccessible { count: u32 }`(2102).
- **D3a.** `crates/web/src/wording_refinement.rs`(1092줄): `pending_statements` :99-105(`m.statement.is_none()`만), 사용 :414, 상태 문장 :417-425(`Msg::ReviewDone`/`ReviewNeeded`), 그리기 :441-451(`#wording-review-status`, `#wording-review-pending`), 고정물 `data()` :678-722(`topic_version: 7`, 구성원 `owner`·`observer`·`third` :709), 틀린 시험 둘: `pending_is_current_related_order_and_any_position_or_topic_counts` :799-812(토픽 v6 표명을 "표명함"으로 단언), `condition_removal_premise_only_identical_and_review_completion_render` :948-978(모두 토픽 v6 표명 → :977 `Every related member has stated…` 단언). 같은 기준의 원본: domain `consensus` `crates/domain/src/agreement.rs:694-735`(not_stated :709-713), application 표명 채우기 `crates/application/src/services/agreement.rs:522-527`(현재 문구의 최신 표명, 토픽 필터 없음 — 그대로 둔다), web `member_states::statement_state` :346-367(`Earlier`), `tally_text` :469-510. 문장: en.rs:850-852, ko.rs 같은 키. e2e 단언(바뀌지 않아야 함): `wording-refinement.spec.ts:35·142-143·157·175·178-179·264-267·441`, `epic-officialization.spec.ts:57·533·537·548`, `wording-clarification.spec.ts:149`.
- **D6a.** `crates/web/src/materials.rs:625`(`Msg::MaterialMeta { contributor, version, at: utc(material.registered_at_micros) … }`, en.rs:436, ko.rs:421, index 290). wire `MaterialWire.registered_at_micros`·`version`·`versions` `crates/wire/src/workbench.rs:376-383`, `MaterialVersionWire { version, recorded_by, recorded_at_micros, … }` :443-447. application: `MaterialRegistered` → `registered_at` :400, `MaterialRevised` → `version` :430·이력 :431-440, `material_metadata` :657(버전 목록 :671-688, `contributor` :721, `registered_at_micros` :722, `version` :723). 고치는 사람은 등록자뿐이다(domain `crates/domain/src/source.rs:977-978` `RevisionDenied`). 다른 `Msg::MaterialMeta` 사용처 없음. e2e 메타 줄 단언(그대로 통과해야 함): `stale.spec.ts:49`, `attachments.spec.ts:151·473·544`, `kf2-demo.spec.ts:71·77·78`, `private-revision.spec.ts:60·98·111·112·126`, `s07-reasons.spec.ts:36·40`, `ai-stale.spec.ts:222`, `answer-reuse.spec.ts:263`, `epic-facilitation-depth.spec.ts:362`.
- **D6c.** `crates/application/src/services/attention/items.rs`: `TopicRead.viewer` :115, `dispute_items` :671-734(관계 찾기 `find_map` :686-700 — 여기서 `event.recorded_by`를 함께 꺼내 `== read.viewer`면 건너뜀), 비교: `dissent_items` :736-792가 `member.is_viewer`로 본인을 뺀다(:750). 시험 `crates/application/tests/attention.rs`: `MEMBERS = [OWNER, R, B]` :61-67, `d2` :491-503, `dispute_in`(OWNER가 기록) :1102-1116, **바뀌는 시험** `a_dispute_is_shown_to_every_member_while_it_is_recorded` :1899-1930(OWNER가 기록하고 `MEMBERS` 전체를 단언). `dispute_in`을 쓰는 다른 시험(:2262·:2288·:2416·:2574–2738)은 R·B 목록을 보므로 그대로다(빌드 시 확인, Verification "찾기 K4"). e2e(기록자 본인의 목록을 단언하는 곳 — 고침): `attention-list.spec.ts` 첫 시험 :235-244(`workbench(…, handles[0], RelateClaim)` :237, 기록자 owner의 단언 :240·:244), `attention-surfaces.spec.ts` 고정물 :92-100(`as(OBSERVER, RelateClaim)` :97, 기록자 observer의 단언 :96-100·:126·:198-317·:361-573, 주석 :71 "an item every member gets"). 그대로인 곳: `attention-list.spec.ts` 둘째 시험 :261-265(owner 기록, consultant 단언), `attention-surfaces.spec.ts` `ownerDispute` :127-131(owner 기록, observer 단언), `topic-screen.spec.ts:28-29·54-55`(owner 기록, observer 단언).
- **D6d.** web 서버 함수 `crates/web/src/routes.rs` `list_topics_snapshot` :1086-1134(`topics.into_iter().filter(|(topic, facts)| …)` :1119-1124, 매핑 `version: topic.version` :1128 → `facts.facts.version`), `home.rs:65`(`Msg::TopicVersion(item.version)`), en.rs:35 `Version {version}`·ko.rs:32 `버전 {version}`(index 23), 헤더 낱말 `Msg::AtTopicVersion` en.rs:641 `Topic v{version}`·ko.rs:626 `맥락 v{version}`. 그 문장을 단언하는 시험 `i18n.rs:9374-9375`(`arguments_are_inserted_verbatim`), `:9449`. 포트 `crates/application/src/ports/topic.rs:20-31`(`TopicListItem { topic_id, title, version, cursor }`, `TopicListSnapshot`), 소비자는 `routes.rs:1128` 하나(application `attention/mod.rs:283-293`은 `topic_id`·`title`만). 어댑터: PG `crates/adapters/src/pg/topic_store.rs:1760-1801`(SQL :1774-1783이 `t.title_version`과 `topic_version`을 읽음, `version` ← `title_version` :1787-1788, item :1791-1796), Turso `crates/adapters/src/turso/topic_store.rs:771-830`(`title_version` :795은 제목 내용 조회에 계속 필요, item :814-819). `TopicListItem { … }` 생성 stub(확인(HEAD) 19곳): `application/src/testkit/conformance/persistence/{artifact_attention.rs:49,client_relay_attention.rs:74}`, `application/tests/{artifact_attention.rs:339,artifact_generated.rs:296,attention.rs:182,client_relay_attention.rs:138,client_relay_record.rs:489,delivery_export.rs:2687,execution_freeze.rs:502,premise_links.rs:166,reconsideration.rs:320,scope_objection.rs:417,wording_refinement.rs:139}`, `server/tests/{artifact_attention_access.rs:195,attention_access.rs:99,client_relay_attention_access.rs:121,execution_freeze_access.rs:230,topic_list_access.rs:70}`(마지막은 이미 `version: snapshot.facts.version`을 넣는다). 목록 시험: `adapters/tests/pg_tracer.rs:28-46`, `pg_access_upgrade.rs:397-399`, `turso_persistence_conformance.rs:1324-1326`(제목만 단언). wire `TopicListItemWire` `crates/wire/src/lib.rs:215-222`. web 고정물 `workspace_nav.rs:530-534`, `topic_frame.rs:2900-2903`, `a11y_shell_keyflow_tests.rs:485-486`(`version: 1` — 그대로).
- **카탈로그.** `crates/web/src/i18n.rs`: `Msg` enum, `EXAMPLES` :3764, `example_index` :7139(마지막 `UtcSuffix => 2101` :9264, `// </12.19>` 뒤에 `// <12.23>` 묶음), `same_in_both` :9275, 시험 :9324·:9335. `i18n/en.rs`·`i18n/ko.rs`.
- **e2e helper.** `e2e/support.ts`: `contextSummary` :111, `openTopic` :380, `openEvidence` :386, `openDecision` :398, `goToArea` :410, `noLeaks` :1778, `workbench`(CLI 동작) :1845, `seedTopicAccounts`/`seedTopic` :2500-2532, `onlyIds` :3260, `recordAnchor`, `routes` :66, `contextHeader`. plan-only(필요할 때만, 구조 선택자는 support에만): `summarySection(page, heading)`, `homeTopicCard(page, title)`. 계수: 확인(HEAD) README :1244 "81 spec files and 249 tests per backend stack", `ls e2e/*.spec.ts | wc -l` = 81.
- **문서.** `README.md` :1244(e2e 수치), `deferred-work.md` 새 절 "Deferred from: epic-experience-conformance 23 correctness fixes", 14 절 결정 줄(2)에 해소 표시. epic Notes의 Decision 줄(S1·S2 답)은 오케스트레이터가 사용자 답을 받은 뒤 적는다(이 엔트리의 빌더는 쓰지 않는다).

## Tasks & Acceptance

**Execution:**

- [x] **K1 F1 — 요약의 열린 이의** (소유: 빌더) `crates/web/src/context_summary.rs`(절 제목이 `machine_text::SUMMARY_DISAGREEMENTS`와 같은 절에서 서버 항목 뒤에 열린 이의 줄과 개수 줄을 그린다; 그 줄이 있으면 절별 `EmptyState`와 `nothing_between`이 비지 않은 것으로 본다; 모듈 doc 고침), `crates/web/src/official.rs`(`open_points`의 이의 문장 조립을 `context_summary::open_objection_text`로 옮겨 함께 쓴다 — 출력 바이트 불변), `crates/web/src/machine_text.rs`(`SUMMARY_DISAGREEMENTS = "Disagreements and limits"`), `crates/web/src/i18n.rs`·`i18n/en.rs`·`i18n/ko.rs`(`SummaryObjectionsInaccessible { count }` = 2102), 시험 `crates/web/src/topic_screen_tests.rs`(Design Notes "시험 K1"). -- E2·SM-C2: 허용된 미해결 이견의 존재와 상세 경로가 요약에 남는다.
  - 받아들임: `cargo test -p ideapot-web --features server --lib -- topic_screen context_summary official i18n` 통과(새 시험 이름이 `running` 목록에 있음); `open_points_name_each_kind_from_the_catalog` 그대로 통과; 가드 G1–G3 실패 관찰.
- [x] **K2 D3a — 같은 기준** (소유: 빌더) `crates/web/src/wording_refinement.rs`(`pending_statements`가 `statement`이 없거나 `statement.topic_version != data.topic_version`인 구성원을 대기로 센다; 문장은 그대로(사용자 결정 S5); 두 틀린 시험을 바른 단언으로 고치고 반대 사례를 더함 — Design Notes "시험 K2"). -- 결정 영역의 두 문장이 서로 모순되지 않는다.
  - 받아들임: `cargo test -p ideapot-web --features server --lib -- wording_refinement member_states agreement` 통과; 가드 G4 실패 관찰.
- [x] **K3 D6a — 새 버전 카드** (소유: 빌더) `crates/web/src/materials.rs`(메타 줄의 `at`·`contributor`를 `material.versions`에서 `version == material.version`인 항목의 `recorded_at_micros`·`recorded_by`로; 항목이 없을 때만 지금 값) + 같은 파일 시험(Design Notes "시험 K3"). -- 카드가 보이는 버전의 시각과 기록자를 말한다.
  - 받아들임: `cargo test -p ideapot-web --features server --lib -- materials` 통과; 가드 G5 실패 관찰.
- [x] **K4 D6c — 자기 관계 알림 없음** (소유: 빌더; e2e 두 파일은 K6 작업자) `crates/application/src/services/attention/items.rs`(`dispute_items`의 `find_map`이 `(event_id, at, recorded_by)`를 돌려주고 `recorded_by == read.viewer`면 건너뜀; 주석 한 줄), `crates/application/tests/attention.rs`(Design Notes "시험 K4"). 첫 작업: Verification "찾기 K4"를 돌려 Code Map 목록과 차이를 Notes에 적는다. -- 기록한 사람에게 자기 관계를 알리지 않는다.
  - 받아들임: `cargo test -p ideapot-application --test attention` 통과; `cargo test -p ideapot-server --test attention_access` 통과; 가드 G6 실패 관찰.
- [x] **K5 D6d — 홈 카드의 토픽 버전** (소유: 빌더) `crates/web/src/routes.rs`(`version: facts.facts.version`, 주석 한 줄), `crates/web/src/i18n/en.rs`·`ko.rs`(`Msg::TopicVersion` 문장 → `Topic v{version}`/`맥락 v{version}`, index 23 그대로 — 사용자 결정 S4), `crates/web/src/i18n.rs` 시험 :9374·:9449 새 문장, `crates/web/src/home.rs` SSR 시험(plan-only `the_topic_card_names_the_topic_version`, 영어·한국어), `crates/wire/src/lib.rs`(`version` 문서 주석 "the topic version, as the context header shows it"), `TopicListItem.version` 제거(`application/src/ports/topic.rs`, PG·Turso `list_topics`, stub 19곳 — Code Map D6d), `crates/server/tests/topic_list_access.rs`(목록 응답의 `version`이 스냅샷 `facts.version`과 같다는 단언 추가). -- 홈 카드가 헤더와 같은 버전을 같은 낱말로 보인다.
  - 받아들임: `cargo test -p ideapot-web --features server --lib -- home workspace_nav i18n` 통과; `cargo test -p ideapot-server --test topic_list_access` 통과; `cargo xtask conformance`(PG·Turso·memory) 통과; PG 무시 시험 `pg_tracer`·`pg_access_upgrade`와 Turso `turso_persistence_conformance` 통과; `rg -n 'title_version' crates/adapters/src/{pg,turso}/topic_store.rs`의 `list_topics` 안 사용이 제목 조회뿐; 가드 G7 실패 관찰.
- [x] **K6 e2e·문서** (소유: e2e 작업자 — `e2e/correctness-fixes.spec.ts`(새), `e2e/attention-list.spec.ts`, `e2e/attention-surfaces.spec.ts`, `e2e/support.ts`(필요한 helper만); 빌더 — `README.md`, `deferred-work.md`). 새 스펙 시험 둘(Design Notes "새 스펙"), D6c 이전(Design Notes "e2e 이전 K6"), README 수치, deferred-work 새 절. -- 브라우저에서 F1·D6d를 증명하고 D6c로 바뀌는 기존 단언을 새 규칙으로 옮긴다. (작성·정적 검사 완료; narrow·전체 브라우저 실행은 미실행 — Implementation Notes)
  - 받아들임: `npm --prefix e2e run check:helpers`·`check:helpers:self-test` 통과(`0 violations in 82 spec files`); 12.2의 dummy env `--list`가 `Total: 251 tests in 82 files`(새 두 이름 외 목록 diff 0); 바꾼 스펙 `tsc` 0; 새 스펙과 두 이전 스펙의 narrow PG·Turso 통과; 전체 PG·Turso compose e2e 통과.
- [x] 각 배치 — Implementation Notes(한국어)에 바꾼 파일, HEAD `107957a` 이름과 다른 점, 계획 밖 결정, 가드 제거 결과를 적는다.

**Acceptance Criteria:**

- Given 열린 이의가 있는 사안과 그 주장을 볼 수 있는 두 번째 구성원, when 그 구성원이 개요와 결정 영역을 열면, then 두 화면의 `Current context` → `Disagreements and limits`에 그 이의의 줄과 주장 링크가 있고, 링크를 따르면 이의 카드가 있는 주장에 착지한다.
- Given 소유자가 자기 `Only me` 자료를 인용한 열린 이의, when 그 자료를 볼 수 없는 구성원이 요약을 보면, then 요약에는 그 이의가 개수 줄로만 있고 자료 제목·본문·id와 기록 UUID가 페이지 소스·접근성 트리·제목에 없으며, 소유자의 요약에는 같은 이의가 보통 줄로 있다.
- Given 결정 문구 v2에 모든 관련 구성원이 이전 토픽 버전에서만 표명한 사안, when 결정 영역을 그리면, then "Every related member has stated"가 없고 대기 목록이 집계의 "not stated" 수와 같은 구성원을 보인다.
- Given 고친 자료(v2), when 근거 영역의 자료 카드를 보면, then 메타 줄의 시각이 버전 이력의 v2 시각과 같다.
- Given 구성원 R이 기록한 `Disputes` 관계, when R과 다른 구성원의 attention 목록을 읽으면, then R의 목록에는 그 관계의 항목이 없고 다른 구성원의 목록에는 있다.
- Given 제목은 그대로이고 목적을 고친 사안, when 홈을 열면, then 사안 카드가 헤더와 같은 `Topic v{n}`을 보인다.
- Given 전체 게이트(fmt, clippy PG·Turso·wasm, `cargo test --workspace`, `cargo xtask verify`, `cargo xtask experience-check`·`--self-test`, `cargo xtask conformance`, 라이선스 헤더), when 실행하면, then 모두 통과하고 경고가 0이다. Given PG·Turso compose e2e 전체, when 돌리면, then 스택마다 `251 passed`다(사용자 결정 S6).

## Implementation Notes

빌더 `Build23Correctness`, 2026-11-22. 시작 HEAD `96c1551620`(계획 커밋, `107957a` 뒤 계획 문서만 바뀜 — 이름 차이 없음). preflight: `RUST_LOG=debug`·`RUST_BACKTRACE=1`이 환경에 있어 cargo 실행마다 `RUST_LOG`를 지웠다(`env -u RUST_LOG`); `RUSTFLAGS`·`IDEAPOT_*` 없음; `/mnt/build` 405G 여유, `/mnt/build/cargo-magicpot` 16G. cargo는 모두 `CARGO_TARGET_DIR=/mnt/build/cargo-magicpot`로 한 번에 하나. 로그: `/tmp/ideapot-23-k{1..6}/`.

**K1(F1).** `context_summary.rs`: `open_objection_text`(공식 보기에서 옮긴 상태 대응·`PointObjection` 조립), `ObjectionLines`/`objection_lines`(서버 주장·이의 순서, `inaccessible_evidence_count > 0`은 개수만), `objections_section`(`machine_text::SUMMARY_DISAGREEMENTS` 비교는 `rsx!` 밖). `official.rs` `open_points`가 그 함수를 부른다. 카탈로그 `// <12.23>` 2102 하나. 시험 넷(+한국어 행은 첫째·둘째 시험 안). `cargo test -p ideapot-web --features server --lib -- topic_screen context_summary official i18n` → exit 0, 133 passed(새 넷과 `open_points_name_each_kind_from_the_catalog` ok). 가드: G1(그리기 제거) → K1 넷 실패; G2(개수만 필터 제거) → `…only_counted`·`…keep_the_summary_from_reading_empty` 실패; G3(`Rejected`를 열린 상태로) → `settled_objections_stay_out_of_the_summary` 실패. 모두 복원.

**K2(D3a).** `pending_statements` = `statement.is_none_or(|s| s.topic_version != data.topic_version)`. `:799` 시험을 `pending_counts_only_statements_at_the_current_topic_version`으로(v6 → 셋 대기, 반대 사례 v7 → `["owner","third"]`, 제거 뒤 `["third"]`), `condition_removal_…` 시험은 v6 표명 넷 → `Review needed …`·대기 셋·`Every related member` 없음, 이어서 v7로 바꾸면 완료 문장. `… -- wording_refinement member_states agreement` → exit 0, 71 passed. G4(`is_none()`만) → 두 시험 실패, 복원. "같은 기준 재고" 결과는 deferred-work 12.23 절 (c)(`execution_records.rs:213`, `attention/items.rs:806`, 고치지 않음).

**K3(D6a).** `materials.rs` 메타 줄이 현재 버전 항목의 `recorded_by`·`recorded_at_micros`(없으면 `contributor`·`registered_at_micros`). 시험 `the_card_names_the_time_and_recorder_of_the_version_it_shows`(영어·한국어, 반대 사례: 버전 목록 없음 → 등록 시각). `… -- materials` → 22 passed; `cargo test -p ideapot-web --features server --lib` → exit 0, **1252 passed**. G5(등록 시각으로 되돌림) → 새 시험 실패, 복원.

**K4(D6c).** `dispute_items`가 `recorded_by == read.viewer`면 건너뛴다. "찾기 K4" 차이(계획 Code Map 밖): `dispute_in`/관계를 OWNER가 기록하고 OWNER 목록을 단언하던 시험이 계획의 하나 외에 셋 더 있었다 — `items_carry_no_bodies_or_ids_beyond_their_own_screen_anchors`(rich world의 관계를 OWNER가 기록; OWNER 기대 목록에서 `D2`를 뺐다 — 정확 집합 일치라 OWNER의 부재를 단언하고, R·B는 그대로 `D2`), `officializing_adds_no_item_and_changes_no_members_list`·`executions_and_their_judgments_add_no_item_and_change_no_members_list`("모든 구성원 목록이 비지 않음" 전제: R이 기록한 두 번째 `Disputes`를 더해 OWNER도 항목을 갖게 했고 단언은 그대로, 메시지 "a dispute is listed for every member"). 같은 파일 안이라 B1(찾기 밖)은 아니고 기본값 (a)의 강도 유지로 처리했다. 그 밖(:2262·:2288·:2416·:2574–2738)은 R·B를 보므로 그대로 통과. 계획의 두 시험(이름 바꿈 + 새 시험) 반영. `cargo test -p ideapot-application --test attention` → exit 0, 33 passed; `cargo test -p ideapot-server --test attention_access` → `running 1 test`, ok. G6은 **미관찰**(아래 "남은 검증").

**K5(D6d).** `routes.rs` 매핑 `version: facts.facts.version`(주석), 키 23 문장 `Topic v{version}`/`맥락 v{version}`, `i18n.rs` 시험 두 곳(한국어는 정확 문장으로 강화), `home.rs` `topic_card_tests::the_topic_card_names_the_topic_version`(시험 전용 라우터, 영어·한국어, `AtTopicVersion`과 같은 낱말), wire 문서 주석, `TopicListItem.version` 제거: 포트, PG(SELECT 목록에서 `t.title_version` 제거 — JOIN에는 남음), Turso(제목 조회에만 `title_version`), stub **18곳**(계획의 "19곳"은 계획 자신의 목록이 18개 — testkit 2·application tests 11·server tests 5; 수 차이만). B6 확인: CLI·daemon·xtask·server src에 소비자 없음. `topic_list_access`에 `listed()`와 "토픽 버전 = 스냅샷 `facts.version` > 1" 단언을 더했다. 결과: `… -- home workspace_nav i18n` → 39 passed; `cargo test -p ideapot-server --test topic_list_access` → 1 passed; `DATABASE_URL=…55434 cargo xtask conformance` → exit 0, "all 3 backends passed; normalized transcripts identical"(1184초, PG 컨테이너 `ideapot-32-pg186`를 `docker start`); `cargo test -p ideapot-adapters --features pg --test pg_tracer --test pg_access_upgrade --test pg_workbench -- --ignored` → exit 0, 4·1·2 passed; `cargo test -p ideapot-adapters --features turso --test turso_persistence_conformance` → exit 0, 7 passed. `title_version` 사용은 PG :1780 JOIN, Turso :785·798·805 제목 조회뿐. G7 **미관찰**.

**K6.** `e2e/correctness-fixes.spec.ts`(시험 둘), `support.ts`에 `summarySection`·`homeTopicCard`, `attention-list.spec.ts`(:237 기록자 `handles[0]` → `handles[2]`, consultant 목록·화면에 항목 없음 단언 추가), `attention-surfaces.spec.ts`(:97 기록자 `OBSERVER` → `OWNER`, 주석 두 곳, 개정 뒤 owner 읽기에 그 관계 항목이 없다는 단언 추가). 계획 밖 결정: 새 스펙 1의 주장은 `Uncertainty`가 아니라 `If premise`로 기록했다 — `Uncertainty`는 서버가 `Disagreements and limits`에 주장 링크를 가진 항목으로 넣어 이의 줄의 링크와 구분할 수 없기 때문(이 절의 링크 = 이의 줄의 링크만). "찾기 K4" e2e 분류: 고침 `attention-list:237`, `attention-surfaces:97`; 그대로 `attention-list:263`(consultant 단언), `attention-surfaces:130` `ownerDispute`(observer 단언), `topic-screen:29`(observer 단언), `objection:29`·`officialization:49`(attention 단언 없음), 나머지는 `Depends on`. 정적: `check:helpers` → `0 violations in 82 spec files`, self-test ok; dummy env `npx --prefix e2e playwright test --list` → `Total: 251 tests in 82 files`(새 두 이름; 바꾼 두 스펙의 `test(` 제목 diff 0); `tsc --noEmit --target ES2024 --lib ES2024,DOM,DOM.Iterable --module nodenext --strict --skipLibCheck --typeRoots /tmp/tsenv/node_modules/@types --types node`(바꾼 네 파일) → exit 0(`DOM.Iterable` 없이는 기존 `support.ts:5384`가 실패). README 82/251, deferred-work 12.23 절과 14 절 해소 표시. CONVENTIONS.md의 context-summary 규칙 문장은 소유 밖이라 deferred (e)에 남겼다.

**남은 검증(오케스트레이터).** 가드 G6·G7 실패 관찰, narrow e2e(`correctness-fixes`·`attention-list`·`attention-surfaces`·`wording-refinement`·`epic-officialization`·`topic-workbench`·`topic-screen`, PG·Turso), 전체 게이트·전체 compose e2e, Manual checks — 빌더 예산 안에서 돌리지 못했다.

**리뷰 수정(작업자 `Fix23Review`, 2026-11-22).** (1) 등록: 새 스펙이 `e2e/playwright.config.ts` `testMatch` 목록에 없어 어떤 suite도 돌리지 않았다 — 12.12·12.19와 같이 목록 맨 앞에 `"correctness-fixes.spec.ts"`를 넣었다. 스펙을 나열하는 다른 곳은 README뿐이다(`correctness-fixes.spec.ts` 설명 한 줄, `existing` 프로젝트 "80 baseline" → 81; CI·xtask·`docker-compose.yml`·`check-helpers.mjs`는 파일을 나열하지 않음). (2) 개수 줄(R3): 검토 중과 미해결을 함께 세므로 2102 문장을 `{count} open objection(s) cite evidence you cannot access.`/`접근할 수 없는 근거를 인용한 열린 이의가 {count}개 있습니다.`로 바꿨다(사용자 결정 S3의 "unresolved/미해결"은 위에 기록으로 남김). 단위 시험 다섯 곳, e2e `countedOne`, deferred-work (a), README를 고쳤다. (3) 절 제목 결합 가드(R2): `topic_screen_tests::the_disagreements_heading_is_the_one_the_server_summary_emits`(application testkit `MemoryCommitPort`·`FakeClock`·`FakeId`로 토픽을 열고 실제 `TopicWorkbenchService::read`의 요약 절 제목 중 `machine_text::SUMMARY_DISAGREEMENTS`와 같은 것이 정확히 하나). 상수를 `"Disagreements and limit"`으로 바꾸면 실패(`left: 0, right: 1`), 복원. (4) e2e 부정 단언(R4): 시험 1에서 관찰자의 개요·결정 `Disagreements and limits` 절의 `outerHTML`과 `ariaSnapshot()`에 `tracer_owner`, C2 본문, `recordAnchor("claim", c2)`가 없음(절 범위). (5) D6a(I-R4): v2 항목의 `recorded_by`를 `"jun"`(등록자 `"mina"`)으로 바꿔 영어·한국어 행이 `jun · Version 2 · {t2}`/`jun · 버전 2 · {t2}`이고 `mina`가 없음을 단언; `meta_by`를 `material.contributor`로 되돌리면 실패(`mina · Version 2 · …`), 복원. (6) `CONVENTIONS.md` context-summary 규칙을 그 자리에서 고치고 deferred-work (e)를 해소로 표시. 검증: `cargo test -p ideapot-web --features server --lib` → exit 0, 1253 passed(가드 복원 뒤 다시 1253 passed); 두 가드 실행 exit 101(두 시험만 실패); `check:helpers` `0 violations in 82 spec files`, self-test ok; 12.2 dummy env `--list` → `Total: 251 tests in 82 files`(새 두 시험이 `[existing]`); `tsc`(`--lib ES2024,DOM,DOM.Iterable`, 새 스펙·config) exit 0; `/tmp/ideapot-e2e-narrow.sh pg "correctness-fixes.spec"`와 `turso` → 각각 `Running 2 tests`·`2 passed`·`exit=0`(실제 config; 이미지 빌드의 `wasm-opt` SIGABRT "unsupported version of DWARF"는 두 빌드 모두에서 났고 빌드는 계속됨). application 코드와 `support.ts`는 건드리지 않아 `attention` 시험·`attention-list` narrow는 돌리지 않았다. 로그 `/tmp/ideapot-23-review/`.

## Plan Change Log

- 2026-11-22 (사용자 결정): 계획 STOP S1–S6을 모두 권장 기본값으로 확정했다 — S1 경계 예외 승인(D6c attention 항목, 죽은 `TopicListItem.version`과 PG·Turso `list_topics`·stub 19곳, wire 문서 주석), S2 F1 = B, S3 web `ContextSummary` + 공식 보기 문장·`View claim` 링크 재사용 + 새 키 `SummaryObjectionsInaccessible`(2102) + 개수만 줄(제기자·주장·링크 없음), S4 접근 판정 스냅샷의 토픽 버전 + 키 23 문장 `Topic v{n}`/`맥락 v{n}` + 죽은 필드 삭제, S5 기준만 고침(문장 그대로, 틀린 시험 둘 고침 + 반대 사례), S6 새 스펙 `e2e/correctness-fixes.spec.ts` 시험 둘과 `TopicListItemWire.version`의 뜻 변경 수용. 결정은 intent-contract "사용자 결정"에 적고, 대안(S3 (b)·(c), S4 (b)–(d), S5 (b)·(c), S6 (b)·(c))과 그 조건부 문장을 계획에서 지웠다. 빌드 중 STOP B1–B6은 그대로 둔다. 상태 `draft` → `ready-for-dev`.

## Review Triage Log

## Design Notes

**감사 대조(audit-defects.md와 확인(HEAD)의 차이).** (1) D3a: 틀린 동작을 단언하는 시험은 하나가 아니라 **둘**이다 — 감사가 짚은 `:960-978`(정확히는 :948-978) 외에 `pending_is_current_related_order_and_any_position_or_topic_counts` :799-812도 토픽 v6 표명을 "표명함"으로 단언한다(이름에 "any … topic counts"). (2) D6a: 버전 갱신은 `:455`가 아니라 `:430`이고 이력 추가 :431-440, `contributor`는 `:721`이다. 고치는 사람은 등록자뿐이라(domain `source.rs:977-978`) 실제로 틀린 것은 시각이다. 그래도 줄은 그 버전의 `recorded_by`를 쓴다(뜻이 맞음). (3) D6c: `dissent_items`의 본인 제외는 `:761-763`이 아니라 `:750`(`member.is_viewer`)이다. (4) D6d: Turso도 같은 `title_version`을 넣는다(`turso/topic_store.rs:795·814-819`). `TopicListItem.version`의 소비자는 `routes.rs:1128` 하나이고 AD-8 판정에 쓴 같은 스냅샷에 토픽 버전(`facts.version`)이 있어 어댑터 SQL을 고치지 않고도 고칠 수 있다. (5) F1: 공식 보기 `open_points`(`official.rs:99-123`)가 이미 같은 wire에서 열린 이의를 카탈로그 문장으로 그린다(개수만 규칙은 없음). (6) D6c는 기존 단언 셋(application 하나, e2e 둘)을 바꾼다 — 감사에는 없다.

**F1 그리기(사용자 결정 S3).** `ContextSummary`의 절 루프에서 `section.heading == crate::machine_text::SUMMARY_DISAGREEMENTS`인 절의 서버 항목 뒤에 다음을 순서대로 그린다(비교는 `rsx!` 밖의 helper에서 — 12.19 M1). (i) `data.claims` 순서(서버 순서) × 각 주장의 `objections` 순서에서 `status`가 `OBJECTION_REVIEWING`·`OBJECTION_UNRESOLVED`이고 `inaccessible_evidence_count == 0`인 이의마다 `p { open_objection_text(t, claim, objection) }` + 지금 항목과 같은 `TopicLink { anchor: record_anchor("claim", claim.claim_id), current, ViewClaim(claim_title(…)) }`. (ii) `inaccessible_evidence_count > 0`인 열린 이의의 수 n > 0이면 `p { SummaryObjectionsInaccessible { count: n } }`(링크 없음). `open_objection_text(t, claim, objection) -> Option<String>`은 `official.rs:103-121`의 상태 대응과 `PointObjection` 조립을 그대로 옮긴 함수이고 `open_points`가 그것을 부른다(공식 보기의 출력은 바이트까지 같다 — `open_points_name_each_kind_from_the_catalog`가 증명). 줄은 개요·근거와 주장·이해·결정 네 화면의 요약에 모두 나온다(같은 컴포넌트). 서버 문장(절 제목·다른 항목)과 `summarize`는 그대로다. 왜 web인가: 데이터는 이미 이 읽기에 AD-8을 거쳐 있고, 새 문장이 카탈로그(영어·한국어)를 거치며, 공식 보기와 같은 문장이고, `application` 변경과 F4(서버 영어 문장) 부채 증가가 없다. 대가: 서버가 만든 절 안에 web이 만든 줄이 들어가므로 모듈 doc을 "the server's sections and items in their order, then, under the disagreements section, the open objections of the same read from the catalog"로 고치고, 서버 절 제목이 바뀌면 줄이 사라지는 위험은 `machine_text` 상수 + 새 e2e(실서버 절 안의 줄 단언)로 막는다.

**F1 개수만(사용자 결정 S3).** 티켓 문장("접근할 수 없는 근거를 인용한 이의는 개수만")을 그대로 따른다. 주장 카드(`workbench.rs:678-693`)와 공식 보기는 같은 이의를 제기자·사유·"접근할 수 없는 근거 1개" 줄과 함께 보이므로 요약이 카드보다 더 좁다. 이 차이는 의도이며(요약은 요약자가 고르지 않는 존재 표시만, 상세는 카드) deferred-work 새 절에 적는다.

**카탈로그(`// <12.23>`).**

| 키(plan-only) | index | 영어 | 한국어 |
|---|---|---|---|
| `SummaryObjectionsInaccessible { count: u32 }` | 2102 | `{count} unresolved objection(s) cite evidence you cannot access.` | `접근할 수 없는 근거를 인용한 미해결 이의가 {count}개 있습니다.` |
| (기존) `TopicVersion(u64)` 문장 변경(사용자 결정 S4) | 23 | `Topic v{version}` | `맥락 v{version}` |

재사용(새 키 아님): `PointObjection`(2084)·`ObjectionUnderReview`(2085)·`ObjectionUnresolved`(2086)·`ViewClaim`(98). 새 index는 2102 하나다. `NotYetStated`·`ReviewDone`·`ReviewNeeded`는 바꾸지 않는다(사용자 결정 S5).

**D3a 기준.** `pending_statements(data)`: `data.related_members`를 순서대로, `m.statement.as_ref().is_none_or(|s| s.topic_version != data.topic_version)`인 구성원의 `handle`. (wire는 현재 결정 문구의 최신 표명만 싣는다 — application :522-527 — 그래서 문구 비교는 필요 없다.) 상태 문장은 그대로다(사용자 결정 S5): 대기가 있으면 `ReviewNeeded`, 없으면 `ReviewDone`. "Not yet stated on v2:" 아래에 이전 토픽 버전에서 표명한 구성원이 들어가는 것은 이 제품의 낱말(집계 `TallyNotStated`, 구성원 표 `StatementEarlier` "Not stated at Topic v{current} (earlier: …)")과 같다. 같은 결함 꼴이 다른 곳에 있는지 `rg -n 'statement\.(is_none|is_some)\(\)' crates/web/src crates/application/src`로 재고하고 결과를 Notes에 적는다(고치지 않음; 예: attention `conditions_item` `items.rs:802-806` — 결함 근거 없음, 기록만).

**D6a.** 줄은 `MaterialMeta { contributor: current.recorded_by, version: material.version, at: utc(current.recorded_at_micros), audience }`. `current`가 없을 때(`versions`가 빈 시험 고정물)는 지금 값이다 — 제품 읽기에서는 모든 버전이 들어 있다(`material_metadata` :671-688). `MaterialWire.registered_at_micros`는 web에서 그 대체값으로만 남는다. wire 필드 제거는 wire 변경이라 하지 않고 deferred-work에 적는다.

**D6c.** 건너뛰는 조건은 "관계 기록자 == 이 목록의 주인"뿐이다. 주장 작성자 문장(`A claim by {contributor}`, 첫 주장의 작성자)·링크·항목 키·중요도는 그대로다. 두 주장의 작성자가 기록자가 아니면 그 작성자는 지금처럼 받는다. 이것은 수신자 집합을 줄이므로 AD-8 판정을 넓히지 않는다.

**D6d(사용자 결정 S4).** 서버 함수가 AD-8 판정(`topic_decision(principal_id, facts)`)에 쓴 같은 `TopicAccessSnapshot`의 `facts.version`(헤더·작업 공간 읽기의 `topic_version`과 같은 값, `workbench.rs:1045`)을 넣는다. 카드 문장은 헤더 낱말과 같은 `Topic v{n}`/`맥락 v{n}`이다. 키 23의 문장을 바꾸는 이유: index는 0..N 연속이라 키 삭제는 전체 재번호가 필요하다. 다른 사용처가 없다(`rg 'Msg::TopicVersion'` → `home.rs:65`와 시험뿐). `TopicListItem.version`은 소비자가 사라지므로 포트·두 어댑터·stub에서 지운다(깨끗한 전환). PG SQL은 `JOIN … c.version = t.title_version`에 열을 계속 쓰므로 SELECT 목록에서만 빠진다. Turso는 `title_version`을 제목 조회에 계속 쓴다. wire `TopicListItemWire.version`은 모양이 그대로이고 뜻만 토픽 버전이 된다(문서 주석 한 줄, 사용자 결정 S6).

**시험 K1(`topic_screen_tests.rs`, 영어·한국어; 가드 = 그 줄을 지우면 실패).** `open_objections_join_the_disagreements_section_with_their_claim_link`(Reviewing·Unresolved 각 하나 — 정확한 문장, 링크 href가 `claim-{tail}`이고 UUID 없음, 서버 항목 뒤 순서, 개요·결정 두 `Area`), `an_objection_citing_evidence_the_viewer_cannot_access_is_only_counted`(제기자·주장 본문·사유가 그 절에 없고 개수 줄 정확 문장; 둘이면 `2`), `settled_objections_stay_out_of_the_summary`(Accepted·Rejected 없음), `open_objections_keep_the_summary_from_reading_empty`(다른 절이 모두 비어도 `SummaryEmpty`·절별 `None yet`이 그 절에 없음; 양성 대조로 이의를 지우면 지금 빈 줄), 한국어 한 행(`…의 이의: “…” — 검토 중`, 개수 줄). `official.rs`의 기존 시험은 그대로 통과.

**시험 K2(`wording_refinement.rs`).** :799-812 → 이름 `pending_counts_only_statements_at_the_current_topic_version`, 기대 `["owner", "observer", "third"]`(토픽 v6 표명은 대기) + 같은 구성원에 토픽 v7 표명을 넣으면 `["owner", "third"]`, 첫 구성원 제거 뒤 `["third"]`. :948-978 → v6 표명 넷이면 `Review needed: decision wording v2 replaces v1.`와 `wording-review-pending`에 셋, `Every related member has stated` 없음; 이어서 같은 표명을 `topic_version: 7`로 바꾸면 `Every related member has stated on decision wording v2.`와 대기 목록 없음(이 시험의 원래 완료 단언은 바른 고정물에서 유지). 이름은 그대로 둔다(내용이 같은 네 가지를 다룸).

**시험 K3(`materials.rs` 시험 모듈).** `the_card_names_the_time_and_recorder_of_the_version_it_shows`: `versions = [v1(t1, "mina"), v2(t2, "mina")]`, `version = 2`, `registered_at_micros = t1` → 메타 줄에 `utc(t2)`, `utc(t1)` 없음, `Version 2`; 한국어 한 행.

**시험 K4(`application/tests/attention.rs`).** :1899-1930 → 이름 `a_dispute_is_shown_to_every_member_but_its_recorder_while_it_is_recorded`, `shows(&[R, B], &dispute)` + `none_of(&[OWNER], "D2")`(관계 뒤와 `propose_invariant` 뒤 모두). 새 시험 `a_relation_recorded_by_another_member_still_reaches_the_claims_author`: OWNER의 두 주장 사이 `Disputes`를 R이 기록 → OWNER·B에게 `d2("owner", …)`, R에게 D2 없음.

**새 스펙 `e2e/correctness-fixes.spec.ts`(사용자 결정 S6, 시험 2개, 영어).**
1. `an open objection reaches another member's overview and decision summaries, and one citing evidence that member cannot access is only counted`. `seedTopic`(owner `tracer_owner`, members `tracer_observer`, 둘 다 related). CLI `workbench`: owner `RegisterMaterial`(`audience: "Only me"`, 고유 비밀 제목·본문), owner 주장 C1·C2·C3·C4(`Uncertainty`), observer `RaiseObjection` C1(인용 없음, 고유 사유), owner `RaiseObjection` C2(비밀 자료 인용), observer `RaiseObjection` C3 → owner `ResolveObjection` `Unresolved`, observer `RaiseObjection` C4 → owner `ResolveObjection` `Rejected`. observer로 로그인: 개요 `contextSummary`의 `Disagreements and limits` 절(helper)에 `Objection by tracer_observer to “C1” — under review`, `Objection by tracer_observer to “C3” — unresolved`, `1 unresolved objection(s) cite evidence you cannot access.`가 정확히 있고 C2·C4의 이의 줄은 없다; C1 줄의 `View claim: …` 링크 href가 근거 영역 `#claim-{tail}`이고 따르면 그 주장의 이의 카드가 보인다; `openDecision` 뒤 같은 세 줄; `noLeaks(observer, [비밀 제목, 비밀 본문, 자료 id, recordTail(자료 id)])`와 `onlyIds(…, [topic])`. owner로 개요: C2의 줄 `Objection by tracer_owner to “C2” — under review`가 있고 개수 줄이 없다(양성 대조).
2. `the home topic card names the topic version the header shows`. `seedTopic` 뒤 owner가 `RevisePurpose`를 두 번(제목 버전 1 그대로) → 홈 카드(helper) 문장이 `Topic v{n}`이고 `n`은 사안을 열었을 때 헤더의 토픽 버전과 같다; 카드에 `Version 1`이 없다.

**e2e 이전 K6(D6c, 강화만).** `attention-list.spec.ts` 첫 시험 :237의 관계 기록자를 `handles[0]`(owner) → `handles[2]`(consultant, 두 주장을 볼 수 있는 구성원)로 바꾸고, 이어지는 owner·observer 단언은 그대로 둔 채 consultant의 같은 사안 목록에 그 항목이 없다는 단언을 더한다. `attention-surfaces.spec.ts` 고정물 :97의 기록자를 `OBSERVER` → `OWNER`로 바꾸고(이유 문장 `A claim by tracer_observer …`는 주장 작성자라 그대로), 주석 :71을 "an item every member but the relation's recorder gets"로 고치며, 고정물 끝에 owner 목록에 그 항목이 없다는 단언을 더한다. 시작 때 "찾기 K4"의 e2e 줄을 분류해 Notes에 표로 적는다(기록자=단언 대상이면 고침, 아니면 그대로).

**문서.** README :1244 수치를 82 spec files / 251 tests로(실제 `--list` 값에서 다시 계산). deferred-work 새 절: 해소(F1, D3a, D6a, D6c, D6d — 14 절 결정 줄 (2)에 해소 표시), 남김(요약의 개수만 vs 카드·공식 보기의 상세 표시 차이; `MaterialWire.registered_at_micros`가 web에서 대체값으로만 쓰임; "같은 기준 재고" 결과).

**규모.** `oversized`(다섯 결함·세 크레이트 경계·e2e). 예상: web 약 150–250줄(+시험 약 250줄), application 약 10줄(+시험 약 60줄), 포트·어댑터·stub 약 −40줄, e2e 새 스펙 약 150줄 + 이전 약 20줄, 문서.

## Verification

메인 검증자가 배치 끝마다 실행한다. **모든 cargo 명령 앞에 `CARGO_TARGET_DIR=/mnt/build/cargo-magicpot`**, 한 번에 하나만. 넓은 `cargo test -p ideapot-server`는 금지(대상 이름으로). 시작 전 A8 preflight(`RUST_LOG`·`RUST_BACKTRACE`·`RUSTFLAGS`·`IDEAPOT_*`, `/mnt/build` 여유)를 Notes에 적는다. 로그는 run 소유 디렉터리(`LOG_DIR=/tmp/ideapot-23-<stage>`)에 둔다.

**Commands:**
- 찾기(시작·끝): `rg -n 'statement\.(is_none|is_some)\(\)' crates/web/src crates/application/src`(D3a 재고, 기록만); 찾기 K4 `rg -n 'RelateClaim|kind: "Disputes"' e2e/*.ts` 와 `rg -n 'dispute_in\(|"D2"|d2\(' crates/application/tests/attention.rs`(기록자 = 단언 대상 분류); 찾기 K5 `rg -n 'TopicListItem \{' crates | rg -v Wire`(끝: 어댑터 둘과 stub이 `version` 없이), `rg -n 'Msg::TopicVersion' crates/web/src`.
- K1: `cargo test -p ideapot-web --features server --lib -- topic_screen context_summary official i18n` — 통과.
- K2: `cargo test -p ideapot-web --features server --lib -- wording_refinement member_states agreement` — 통과.
- K3: `cargo test -p ideapot-web --features server --lib -- materials` — 통과; 그다음 `cargo test -p ideapot-web --features server --lib` — 통과(수치를 Notes에).
- K4: `cargo test -p ideapot-application --test attention` — 통과; `cargo test -p ideapot-server --test attention_access` — `running N tests`(N ≥ 1)·통과.
- K5: `cargo test -p ideapot-web --features server --lib -- home workspace_nav i18n`; `cargo test -p ideapot-server --test topic_list_access`; `DATABASE_URL=postgres://postgres:postgres@127.0.0.1:55434/postgres cargo xtask conformance` — PG·Turso·memory 통과; `DATABASE_URL=… cargo test -p ideapot-adapters --features pg --test pg_tracer --test pg_access_upgrade --test pg_workbench -- --ignored`; `cargo test -p ideapot-adapters --features turso --test turso_persistence_conformance` — 통과.
- K6 정적: `npm --prefix e2e run check:helpers` 와 `check:helpers:self-test` — `0 violations in 82 spec files`; 12.2의 dummy env `--list` — `Total: 251 tests in 82 files`; 바꾼 스펙 `tsc`(이전 계획과 같은 설정) — 오류 0.
- K6 narrow(스펙 하나씩 — 인자 하나 = 그 파일 전체, 공백으로 여럿을 주면 전체 suite가 돈다): `/tmp/ideapot-e2e-narrow.sh pg "correctness-fixes.spec"`, `/tmp/ideapot-e2e-narrow.sh turso "correctness-fixes.spec"`, 같은 방식으로 `attention-list.spec`, `attention-surfaces.spec`, `wording-refinement.spec`, `epic-officialization.spec`, `topic-workbench.spec`(요약 단언), `topic-screen.spec` — 각각 통과(로그 `exit=0`).
- 전체 게이트: `CARGO_TARGET_DIR=/mnt/build/cargo-magicpot LOG_DIR=/tmp/ideapot-23-gates STAGES="fmt clippy workspace_test pg_ignored conformance xtask_verify wasm_build wasm_clippy license" /tmp/ideapot-32-gates.sh` — `summary.tsv` 모든 단계 0; 추가로 `cargo clippy --workspace --all-targets --features ideapot-adapters/pg,ideapot-adapters/turso -- -D warnings`, `cargo xtask experience-check`(`0 violations in N scoped items`, N을 Notes에)와 `cargo xtask experience-check --self-test`, `cargo xtask check-license-headers` — 통과; 그다음 `CARGO_TARGET_DIR=/mnt/build/cargo-magicpot LOG_DIR=/tmp/ideapot-23-e2e STAGES="e2e_pg e2e_turso" /tmp/ideapot-32-gates.sh` — 스택마다 `251 passed`(또는 README의 `e2e/compose-e2e.sh pg` 다음 `turso`).
- 끝: `test ! -e target` — 저장소 `target/` 없음; `git diff --name-only <baseline_revision>`와 새 추적 안 된 파일이 Tasks의 소유 목록과 이 계획 파일뿐(계획 작성 때 이미 있던 사용자 변경 `docs/devcontainer-host-browser.md`는 이 엔트리의 것이 아니며 건드리지 않는다).
- 가드 제거(하나씩 바꾸고 실패를 관찰한 뒤 복원, 실패한 시험을 Notes에): **G1** `ContextSummary`의 이의 줄 그리기 제거 → K1 시험 넷 실패 + 새 스펙 1 실패; **G2** 개수만 필터 제거(근거 없는 이의도 보통 줄) → `an_objection_citing_evidence_…_only_counted` 실패; **G3** 상태 필터에 `Rejected` 포함 → `settled_objections_stay_out_of_the_summary` 실패; **G4** `pending_statements`를 `is_none()`만으로 되돌림 → K2 두 시험 실패; **G5** `materials.rs:625`를 `registered_at_micros`로 되돌림 → K3 시험 실패; **G6** `dispute_items`의 기록자 건너뛰기 제거 → K4 두 시험 실패; **G7** `routes.rs` 매핑을 `version: 1`로 → `topic_list_access` 단언과 새 스펙 2 실패.

**Manual checks:**
- PG compose 앱 1440×900에서 열린 이의가 있는 합성 사안의 개요·결정 `Current context`를 두 계정(이의 제기자가 아닌 구성원, 근거를 볼 수 없는 구성원)으로 보고, 줄의 위치·링크 착지·개수 줄을 Notes에 적는다. 한국어(`ip_locale=ko`)로 같은 줄을 한 번 본다.

## USER-DECISION DEFAULTS

1. **위험 `high`**(티켓 그대로): 요약의 AD-8 경계(개수만), attention 수신자 집합, 두 백엔드 어댑터의 목록 읽기를 바꾼다. 틀리면 SM-C2가 계속 깨지거나 접근할 수 없는 근거를 인용한 이의가 요약에 이름과 함께 나온다.
2. **경로 `full`**: 예상 변경이 100줄을 넘고 세 크레이트에 걸친다.
3. **공식 보기는 동작을 바꾸지 않는다**(문장 함수만 공유). 공식 보기의 열린 점 목록에 개수만 규칙을 넓히려면 별도 결정이다.
4. **D6a는 wire를 바꾸지 않는다**(`registered_at_micros` 유지, deferred에 기록).
5. **F2(이의를 받은 주장 기록자의 알림 차이)와 오래된 반대의 중요도(감사 D1)는 이 엔트리 밖**이다.

## STOP 항목

**계획 단계: 닫힘(사용자 결정 2026-11-22, Plan Change Log).** S1 승인, S2 B, S3 web 요약 + 키 2102 + 개수만 줄, S4 접근 판정 스냅샷의 토픽 버전 + 키 23 문장 + 죽은 필드 삭제, S5 기준만, S6 새 스펙 하나(시험 둘)와 `TopicListItemWire.version`의 뜻 변경. 내용은 intent-contract "사용자 결정".

**빌드 중 발견하면 멈추고 보고(괄호 안이 기본값):**

- **B1 — D6c가 예상 밖 단언을 깬다.** "찾기 K4" 밖의 시험(conformance testkit, server, e2e)이 기록자 본인의 dispute 항목을 단언한다. (a) 기록자를 그 시험이 단언하지 않는 구성원으로 바꾸고 기록자 부재 단언을 더한다(같은 강도) — **기본**; (b) 시험 의미가 "기록자도 받는다"를 요구하면 멈춤.
- **B2 — 요약 서버 절 제목 불일치.** 실제 서버 읽기의 절 제목이 `SUMMARY_DISAGREEMENTS`와 다르다(새 스펙 1 실패). 기본: 멈춤(`summarize`는 이 엔트리가 바꾸지 않는다).
- **B3 — 기존 e2e가 D3a 뒤 실패.** `wording-refinement`·`epic-officialization`의 `allStated`가 맥락 변경 뒤 상태를 단언하고 있었다. (a) 그 단언이 틀린 동작을 굳힌 것이면 정확한 새 기대(`reviewNeeded`·대기 목록)로 바꾸고 근거를 Notes에 — **기본**; (b) 사용자 결정.
- **B4 — wire 또는 메시지 코드 변경이 필요해진다.** 기본: 멈춤(사용자 결정 S6 재결정).
- **B5 — 새 사용자 문장이 더 필요하다**(카탈로그 표 밖). 기본: 멈춤. 승인 뒤 index 2103부터.
- **B6 — `TopicListItem.version` 제거가 다른 소비자(CLI·daemon·xtask)를 깬다.** 기본: 멈춤(사용자 결정 S4 재결정).

**의존 이름(모두 확인(HEAD) `107957a`; plan-only는 표시).**
- 12.6/12.12: `context_summary::ContextSummary` :23, `topic_screen_tests::{render_summary, section, item}`, `overview.rs:120`, `topic_areas.rs:77`, `workbench.rs:546`, e2e `contextSummary` :111.
- 12.7/12.19: `wording_refinement::pending_statements` :99, `member_states::{statement_state :346, tally_text :469}`, `official::open_points` :99, `machine_text::{OBJECTION_REVIEWING :140, OBJECTION_UNRESOLVED :142}`, `Msg::{PointObjection 2084, ObjectionUnderReview 2085, ObjectionUnresolved 2086, TopicVersion 23, AtTopicVersion 493, MaterialMeta 290, NotYetStated 704, ReviewDone, ReviewNeeded}`.
- 12.13: `form::record_anchor`, `topic_links::{anchor_area :24, TopicLink}`, `claim_record::claim_title :29`.
- 12.15: `materials.rs:617-626`(`source-record` 메타 줄).
- 12.20: `attention::items::{TopicRead :114, dispute_items :671, dissent_items :736}`, application `tests/attention.rs::{World, MEMBERS :67, d2 :491, dispute_in :1103}`, e2e `attention-list.spec.ts`, `attention-surfaces.spec.ts`, `itemByKey`, `attentionRead`.
- 12.5: `routes::list_topics_snapshot` :1086, `home::TopicsList` :41.
- plan-only: `machine_text::SUMMARY_DISAGREEMENTS`, `context_summary::{open_objection_text, objection_lines}`, `Msg::SummaryObjectionsInaccessible`, `e2e/correctness-fixes.spec.ts`, support `summarySection`·`homeTopicCard`(필요할 때만).
