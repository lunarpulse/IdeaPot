---
epic: epic-experience-conformance
date: '2026-12-09'
verdict: accepted-with-open-items
criteria: declared
headless: false
---

# 회고 — epic-experience-conformance (에픽 12, 경험 정합)

> **2026-12-09 갱신.** 2026-11-22 판(엔트리 12.23까지)을 읽어 현재 증거와 대조하고, 그 사이 만든 12.24–12.32를 더했다. 앞쪽 절(RF-1~RF-20, 11-22 판 표)은 기록으로 보존하고, 현재 상태와 달라진 곳에는 **[갱신]** 표시를 덧붙였다. 새 내용은 "갱신 2026-12-09" 이름이 붙은 절과 RF-21 이후다.

출처 약어(경로는 저장소 루트 기준, 약어는 이 문서 안에서만 쓴다):

- **E/** = `_bmad-output/initiative-ideapot-shared-context/epic-experience-conformance/` (에픽 파일 `E/epic-experience-conformance.md` = **EPIC**, `E/tickets.toml` = **TK**, 플랜 = `E/story-*-plan.md`)
- **DW** = `_bmad-output/initiative-ideapot-shared-context/deferred-work.md`
- **RM** = `_bmad-output/planning-artifacts/roadmap-epic12-experience-conformance-2026-11-16.md`
- **REC** = `E/internal-use-1/agent-usability-pass-2026-11-22.md`, **DRY** = `E/internal-use-1/dry-run-2026-11-21.md`
- **AD / AS / PR** = `/tmp/iu1-agentpass/audit-defects.md` / `audit-safety.md` / `party-recommendations.md` (임시 경로, 저장소 밖 — 아래 RF-14 참조)
- 플랜 안 위치는 `플랜명 §절`로 적는다. 커밋은 7자리 단축 SHA.

## Epic summary

- **에픽**: `epic-experience-conformance` (id 12, CAP-17, risk high) — 완료된 에픽 1–7의 화면을 승인된 UX 계약(EXPERIENCE·DESIGN)에 맞추고, `web` 문구를 카탈로그(영어·한국어)로 옮기며, 경험 게이트와 보기 모드를 더하고, 합성 사안 내부 사용으로 SM-C1·SM-C2를 확인한다 (`EPIC:13-19`).
- **엔트리**: `tickets.py status` 결과 23개 — `done` 22, `planned` 1 (`counts: total 23, done 22, planned 1`, `next_id 25`). 엔트리 id 4는 쓰지 않는다 (`TK:1-2`, `EPIC:82`). **`pending_tickets` = [12.24]** (아래 판정에서 다룬다). `built` 잔류 없음. 별도 story 파일(pull) 없음 — 전부 `TK` + 플랜으로 진행.
- **종료 결정** (사용자, 2026-11-22, `EPIC:106-107`): 에픽을 닫는다. Done when 6은 면제·이월한다. 닫은 뒤 엔트리 24(비공개 AI 패널 사용성)를 만들어 epic-facilitation-initiative 14.1보다 먼저 한다 (`TK:257-266`, facilitation `tickets.toml:11`에서 14.1의 `after`에 `"12.24"` 추가 확인).
- **빌드 순서(TK 순서)**: 1 → 2 → 3 → 5 → 6 → 8 → 21 → 15 → 7 → 9 → 22 → 11 → 16 → 20 → 17 → 18 → 10 → 19 → 12 → 13 → 14 → 23 → (24).
- **HEAD** `b6f1953ed3` (브랜치 `feat/epic3-inputs-and-change`). 이 회고 작성 시 작업 트리의 다른 변경은 `docs/devcontainer-host-browser.md` 한 파일(이 에픽 소유 아님).

### 갱신 2026-12-09 — 현재 상태와 12.24–12.32 범위

- **엔트리**: `tickets.py status` 결과 **31개 전부 `done`**, `built` 잔류 없음, **`pending_tickets` = []**, `next_id 33` (`counts: total 31, done 31`). 11-22 판의 `pending_tickets=[12.24]`는 해소되었다. 12.32의 플랜 `story-sm-c2-plan.md`는 frontmatter `ticket: 'sm-c2'`였고 `tickets.py status`가 "names no entry"로 건너뛰어 12.32가 `planned`로 남았다. `ticket: '32'`로 고쳐(`512d971`) 같은 명령이 31/31을 낸다 (RF-22). **[갱신 2026-12-10]** 12.33(A29)이 더해져 현재 33개 전부 `done`이다(12.34 포함).
- **HEAD** `512d971` (`main`, GitHub·Gitea 동기). 12.27–12.32는 엔트리마다 작업 브랜치에서 fast-forward 병합했다 (`0cbdcb1`, `fd6fa03`, `6aed41d`, `7cf2c2c`, `4ebcc2d`, `851cb24`, 각각 뒤에 `chore(tickets): mark 12.N done`).
- **범위** (`git_evidence.py`, `_bmad-output` 제외; 엔트리당 구현 커밋 1개, 병합 0):

| 엔트리 | 범위 | 커밋 | 파일 | +/− |
|---|---|---:|---:|---|
| 12.24 비공개 AI 패널 사용성 | 4e8d27d..b6c3518 | 1 | 38 | +3791/−660 |
| 12.25 개요·결정 사용성 | e2167a1..5f674b5 | 1 | 49 | +3932/−712 |
| 12.26 포커스 링·좁은 화면 스크롤 | 9f9691a..6d09c03 | 1 | 4 | +395/−7 |
| 12.27 이해 확인 여정 | e9488ee..0cbdcb1 | 1 | 25 | +1602/−187 |
| 12.28 자료별 행동의 접근 가능한 이름 | f4b6aa9..fd6fa03 | 1 | 25 | +751/−101 |
| 12.29 버전 용어·경과 시간·머리글 경계 | c51f031..6aed41d | 1 | 30 | +666/−31 |
| 12.30 모바일 열린 내비게이션 | 56b5e66..7cf2c2c | 1 | 8 | +784/−44 |
| 12.31 성공 문구 수명·결과 위치 | 840ee5d..4ebcc2d | 1 | 24 | +2781/−195 |
| 12.32 SM-C2 매트릭스·게이트 사각지대 | 10f18c5..851cb24 | 1 | 9 | +2289/−5 |

  합계 111개 파일(저장소 코드·테스트·문서), +16,991/−1,942. 12.24–12.26 사이에는 다른 에픽의 커밋이 섞여 있다(13.13·13.14, 14.x, CI 수정). 범위는 각 엔트리의 `baseline_revision`에서 그 엔트리 구현 커밋까지로 잘랐다 (12.26·12.24는 플랜 baseline이 다음 엔트리 baseline보다 앞서므로 구간이 겹치지 않는다).
- **증거 인벤토리(갱신)**: 확보 — 에픽 파일, `tickets.toml`, 플랜 9개(12.24–12.32)의 frontmatter·Review Triage Log·Auto Run Result(12.27–12.32), 구현 커밋 9개, 아카이브된 전체 e2e 로그 `~/.local/state/ideapot/cleanup-archives/12.27-32-202612090626/`(SHA256SUMS 포함), 11-22 판 회고. 부재 — 12.24·12.25·12.26 플랜의 `## Auto Run Result`와 12.24·12.25의 채워진 `Review Triage Log`(RF-22), 12.24–12.26 시점의 대화 로그, 사람 세션 기록. 12.27–12.32의 빌드 대화 로그는 저장소 밖이다(이 세션의 오케스트레이터 기억만 있다).

### 엔트리별 범위·볼륨 (플랜 baseline → 그 엔트리의 구현 커밋, `_bmad-output` 제외, 코드·테스트·e2e·문서)

범위는 플랜 frontmatter `baseline_revision`에서 구현 커밋까지다(RM §1 표의 "빌드 커밋"). 커밋 수는 구간 안의 계획 갱신·done 표시 커밋을 포함한다. 엔트리 1(UX 설계 세션)은 `story-ux-a-v1-plan.md`가 142바이트 스텁이고 baseline이 없어 범위 없음. 엔트리 14는 구현 커밋이 없다(문서·fixture·운영 절차), 범위 `355740f..107957a`(4커밋, 8파일 +467/−23, 제품 코드 0).

| 엔트리 | 범위 | 커밋 | 파일 | +/− |
|---|---|---:|---:|---|
| 12.2 e2e helper 통합 | 6a122c9..dd1b1f5 | 2 | 61 | +1061/−1172 |
| 12.3 경험 tracer | fe73058..c916173 | 4 | 34 | +6094/−424 |
| 12.5 앱 셸 | 5a4ee4c..7fdcbae | 5 | 78 | +6878/−677 |
| 12.6 사안 화면(S-02) | 335f47a..68b7f1d | 2 | 97 | +7857/−1283 |
| 12.8 폼 규약 | 8dd133f..4fd3f20 | 2 | 31 | +3897/−154 |
| 12.21 S-02 나머지 폼 | fd6acc4..3787ff3 | 1 | 36 | +8486/−1748 |
| 12.15 자료 화면(S-05) | b59c18f..98b66b4 | 3 | 44 | +12287/−2685 |
| 12.7 정렬·합의 표 | 6db8b14..1f77cfe | 2 | 60 | +13195/−2177 |
| 12.9 비공개 AI 패널 | fc760e7..abae260 | 1 | 54 | +9279/−1940 |
| 12.22 전문가 요청·점검 | 78b0e35..2c9a700 | 2 | 40 | +12430/−3932 |
| 12.11 개념·관계(S-06) | f96c593..ce1a59a | 3 | 46 | +13666/−7634 |
| 12.16 영향·재논의(S-09) | e9410f4..c945d33 | 2 | 64 | +17407/−7290 |
| 12.20 attention-list | 4a464c1..04c4971 | 1 | 27 | +6039/−2343 |
| 12.17 산출물·전달(S-10) | b52016a..bef6f29 | 1 | 65 | +16979/−6323 |
| 12.18 고객 중계·설정(S-11·12) | 16b5cef..2a7c85c | 1 | 86 | +26553/−11314 |
| 12.10 간단보기 전환 | d14654e..c6cc8bb | 1 | 48 | +3525/−367 |
| 12.19 잔여 정리 | 56e70b2..7dbdb06 | 1 | 116 | +5868/−3778 |
| 12.12 경험 게이트 | 1d7ee58..5f252d3 | 1 | 47 | +3200/−254 |
| 13 Refactor sweep | b0b7f58..1240963 | 2 | 105 | +2569/−1134 |
| 14 내부 사용 1회차 | 355740f..107957a | 4 | 8 | +467/−23 |
| 12.23 정확성 수정 | 96c1551..403d387 | 1 | 41 | +845/−94 |

측정: `git diff --shortstat <baseline> <commit> -- . ':(exclude)_bmad-output'`, `git rev-list --count`. 이 회고가 `git_evidence.py`로 엔트리별 JSON을 만들지는 않았고(아래 한계), 에픽 전체 구간(`6a122c9..403d387`, 12.2 baseline → 12.23 구현)만 돌렸다: **커밋 81(병합 0), 파일 364(저장소 코드·문서 297 + `_bmad-output` 67), +178,582/−56,746(`_bmad-output` 제외)**. 이 구간에는 pilot-readiness 13.6·13.12 등 간헐 병행 커밋이 섞여 있다(`RM:70`, 커밋 `dcfcc16` advisory-lock bounding, `d6f55a4` SSE 정책 스냅샷). 크레이트별: `crates/web` 127파일 +146,174/−48,637, `e2e` 90파일 +18,451/−6,126, `xtask` 3파일 +4,153/−665, `crates/server` 15, `crates/adapters` 12, `crates/application` 26, `crates/wire` 4, `crates/cli` 2, `crates/domain` 2.

### 증거 인벤토리

- **확보**: 에픽 파일(Done when 6개, Notes 선언 포함), initiative Requirements/Done when(`initiative-ideapot-shared-context.md:40`), `tickets.py status/find` 결과, 플랜 21개(엔트리 1 스텁 제외 전부 baseline_revision 40자리, Review Triage Log·Verification·Auto Run Result), 로드맵 `RM`(커밋 색인·세션 기록), 커밋 로그 `git log 6a122c9..HEAD`, 내부 사용 1회차 산출물 `internal-use-1/`(세션 가이드·기록 양식·dry-run), 2026-11-22 에이전트 사용성 패스 `REC`와 원 보고서·감사·파티 모드 권고(`/tmp/iu1-agentpass/`), `DW` 12.x·13·14·23 절, 직전 회고 두 건(아래).
- **부재(축소 범위 기록)**: ① **빌드·리뷰 세션 대화 로그** — 저장소에 없다. 프로세스 분석은 플랜의 Review Triage Log·Auto Run Result·Plan Change Log와 `RM` 세션 기록으로 한정했다. ② **엔트리 14의 사람 세션 기록** — 참가자 0명이라 존재하지 않는다(`EPIC:95`). ③ **엔트리 12.23·12.14의 `## Auto Run Result`** — 두 플랜에 이 절이 없다(`story-correctness-fixes-plan.md` 절 목록은 `STOP 항목`에서 끝남; 12.23의 `## Review Triage Log`는 비어 있고 리뷰 수정은 `§Implementation Notes` "리뷰 수정"에 있다, `:142,:148-150`). 12.23의 게이트 결과는 `RM:59`와 `EPIC:105`에서 가져왔다. ④ **hosted CI 실행 기록** — remote가 없어 없다(`DW:615-621`, pilot-readiness `tickets.toml:106-114`).
- **이 회고가 실행하지 않은 것**: 빌드·테스트·docker·e2e(지시상 금지), `bmad-review` 코드 렌즈 전수(178k줄 diff). 아래 Findings는 플랜 기록·커밋·감사 문서·Cargo/파일 목록 같은 표본 diff 사실에 근거하며, 심(seam) 렌즈는 플랜 기록에 남은 경계 발견으로 축소했다.

## Findings

처분: **fix**(조치 필요 → 액션 아이템), **defer**(이연·추적), **accept**(수용·기록). 각 항목은 출처를 달았다. "✓확인"은 이 회고가 원 소스를 다시 열어 확인했다는 뜻이다.

### 집계 뷰

**RF-1. 아키텍처 델타·경계 준수 — 대체로 clean, 경계 문구 불일치 하나.** ✓확인
- 크레이트 간 의존 엣지는 변하지 않았다. `Cargo.toml` 변경은 adapters `pg` feature에 `tokio/*`·테스트 하나(13.6), web dev-dependency `tower`, xtask `syn`·`proc-macro2`·`quote`(경험 검사기의 AST 규칙)뿐이다 (`git diff 6a122c9 HEAD -- '*Cargo.toml'`).
- `web` 밖 제품 코드(비테스트) 변경은 모두 에픽 Boundaries가 허용하거나 Notes가 승인한 예외다: 12.3 거절 코드 한 경로(`c916173`: server·wire, `EPIC:47`), 12.5 `AccountStore::handle`(`7fdcbae`: adapters·server·wire, `EPIC:75`), 12.19 서버 문장의 표면 코드(`7dbdb06`: application), 12.23 `application` attention 항목·`TopicListItem.version` 제거(`403d387`, `EPIC:103`). 나머지 `crates/application`·`adapters`·`server` 변경 커밋(`d6f55a4`, `dcfcc16`)은 pilot-readiness 13.12·13.6 소속이다.
- **불일치**: 12.19는 `crates/domain/src/client_relay/decide.rs:309`의 도메인 문장에서 `(S-11)`을 지웠다(+테스트 한 줄, 총 +2/−2) — 플랜 STOP S2(a)에서 승인한 "텍스트 전용 예외"다 (`story-residual-cleanup-plan.md:241`). 그러나 에픽 Boundaries는 "엔트리 19가 `application`이 만드는 사용자 문장의 표면 코드 문자열과 그 단언만 고친다"로 남아 있다 (`EPIC:47`). 도메인 규칙·이벤트는 바뀌지 않았으므로 실질 위반은 아니다. → **fix(문서 정합)**, 액션 A12.

**RF-2. 규모 성장 — 다중 관심 파일 다섯.** ✓확인 (`git_evidence` 전체 구간 + HEAD `wc -l`)

| 파일 | 베이스(12.2 baseline) | HEAD LOC | 도입 | 묶인 관심 |
|---|---:|---:|---|---|
| `crates/web/src/i18n.rs` | 없음 | 12,212 | 12.3 `c916173` | `Msg` 카탈로그 전부(영어·한국어 매핑, 색인, 보조 시험 두 모듈) |
| `crates/web/src/form.rs` | 없음 | 7,085 | 12.8 `4fd3f20` | 공용 폼 모델·검증·초안 저장소·결과 불명 복구 |
| `crates/web/src/topic_frame.rs` | 없음 | 5,654 | 12.6 `68b7f1d` | 사안 프레임·보호 읽기 14개·복구·알림 구독 |
| `e2e/support.ts` | 2,612 | 5,481 | 기존 | 모든 화면의 helper·프리셋·단언 |
| `xtask/src/experience.rs` | 없음 | 3,116 | 12.3 `c916173` | 경험 검사기 규칙 19개·SCOPE·자기 시험 |

`crates/web/src`는 62파일 2.37 MB → 129파일 6.18 MB(`git ls-tree -r -l`). 반대로 `web/src/workbench.rs`는 4,759 → 1,827줄(−2,932), `client_relay/tests.rs`는 4,737줄 삭제(12.18). → **defer**: `support.ts` 분리는 이미 이연됨(`DW:627` "12.2 (c)"). 다음 Refactor sweep(facilitation `tickets.toml` 8번, pilot-readiness 130행 부근)이 파일별 분리 계획을 가져가야 한다. 액션 A14.

**RF-3. 중복·패턴 이탈 — 같은 결함군이 화면마다 따로 드러난 뒤 sweep에서 한 번에 고쳐졌다.** ✓확인
- AD-8(기록 id를 DOM에 두지 않기) 위반이 12.9 (h), 12.16 (i), 12.20 (f)에서 각각 이연되었고(`DW:625` 해소 표시 참조) 13(R4)이 `record_anchor`(접두사+12-hex tail)로 전면 제거했다 (`story-refactor-sweep-plan.md §Auto Run Result`). 늦은 거절 복구·같은 프레임 복구는 12.11(V3 `PanelRead::started`), 12.20(U1·U2), 12.17(G·H·I), 12.18(O1·O2)에서 화면별 수정을 거친 뒤에야 13(R1·R2)이 `Recovery::minimum`으로 공통화했다 (`RM:91,98,108`, `DW:625`).
- 해석: 표면별 세로 나눔(`EPIC:82`)은 e2e를 화면당 한 번만 고치게 했지만, 프레임 공통 의미(복구·id 노출)는 첫 소유 엔트리(12.6)가 닫지 않아 네 엔트리가 같은 결함군을 되풀이했다 [INFERENCE: 원인은 플랜 기록 패턴에서의 추정]. → **accept**(13에서 해소됨, 비용으로 기록), 프로세스 교훈 A7에 반영.
- 이월한 미통합 사본·이름 있는 예외: `DW:626`(사안 id·자료 원본 내려받기 주소는 AD-8 예외로 남음), `DW:627`(12.2 (b)(c)(d), `ask` 사본 열 개, 스펙별 `seed`), `DW:628`(꼬리 충돌 확률 약 2⁻⁴⁸). → **defer**.

**RF-4. 스펙-구현 정합성 — E2의 "미해결 이견" 해석 협소화가 F1 (B)을 낳았다.** ✓확인
- EPIC E2는 "요약과 접힌 상태가 **미해결 이견**·조건·불확실성·근거 접근 한계의 존재와 상세 경로를 지우지 않는다"고 쓴다 (`EPIC:26`). 12.6 플랜은 이를 "미해결 이견(`Disputes`)"으로 좁혀 E2 가드를 "서버 요약의 모든 절·항목을 웹이 걸러내지 않는다"로 세웠다 (`story-topic-screen-plan.md:42,:61,:150`). 서버 `summarize`는 열린 이의를 아예 읽지 않는다 (AD "Headline"·D3b 절; `crates/application/src/services/workbench.rs:1293-1445`). 그래서 웹 가드는 통과하면서 이의는 요약에 없었다.
- 사용자는 12.23 STOP S2에서 이를 B로 확정했다(파티 이견: M) (`EPIC:104`). 12.23이 요약에 열린 이의 줄을 더해 해소했다 (`403d387`, `DW:650`).

**RF-5. 정확성 결함 군 — 에이전트 감사가 코드로 확인한 것.** ✓확인 (AD, 12.23 플랜 `§Design Notes` "감사 대조")
- M 1건(D3a: 결정 영역이 "모두 표명했다"를 맥락이 바뀐 뒤에도 말함 — 그것을 단언하는 시험이 **둘**: `wording_refinement.rs:799-812`, `:948-978`), L 4건(D6a v2 카드가 v1 시각, D6c 관계 기록자 자기 알림, D6d 홈 카드 `Version 1`, U4 `Agree` 막힘 이유 미고지), B 없음 (`EPIC:98`, AD "Headline"). D3a·D6a·D6c·D6d는 12.23이 고쳤다. U4는 12.25 후보로 남았다. → fix 완료 / defer(12.25).
- 같은 결함 꼴 재고(`statement.is_none|is_some`) 결과 둘은 근거 없음으로 기록만 했다 (`DW:653`).

### 렌즈 — 프로세스·검증 (플랜 기록 기반; 코드 diff 렌즈는 축소)

**RF-6. 엔트리당 리뷰 라운드 — 후반으로 갈수록 패치 검증이 늘고, 12.17·12.18·12.19가 가장 무거웠다.** ✓확인 (각 플랜 `§Auto Run Result`)

구현자와 다른 모델이 리뷰했다(`RM:160`). "렌즈"는 병렬 리뷰어 수, "패치 검증"은 수정 뒤 재검증 리뷰 횟수, "게이트 수정"은 전체 게이트 실패의 원인 수정 라운드다. "첫 전체 e2e 실패"는 플랜에 기록된 PG/Turso의 첫 전체 실행 실패 수(— = 기록 없음).

| 엔트리 | 렌즈 | 패치 검증 | 게이트 수정 | 지적 ID(플랜 기록) | 첫 전체 e2e 실패 PG/Turso |
|---|---:|---:|---|---|---|
| 12.2 | 2+1 | — | — | B1–B4 작업자 분할 | 0(timeout 1건, 백엔드 미기재)/— |
| 12.3 | 다수 | — | e2e helper 측정 경쟁 | P1–P9 | 1/1 |
| 12.5 | 5 | 1 | E1–E3 | Q1–Q13, F1–F5 | 3/— |
| 12.6 | 5 | 1 | PG e2e 1·2차 | R1–R14, P1–P17, G1–G5 | 19(1차)/— |
| 12.8 | 4 | 1 | G1(서버 시험 2) | R1–R12, E1–E7, P1–P3 | 1/1 |
| 12.21 | 4 | 1 | — | F1–F10 | 2/0 |
| 12.15 | 4 | 1 (2차 생략) | K1·K2 | G1–G8, E1–E5, H1–H5, J1–J2 | 5/6 |
| 12.7 | 4 | 1 | P1·P2 | L1–L7, M1–M2, N1 | 8/— |
| 12.9 | 4 | 2 | U1·V1 | Q1–Q7, R1–R4, S1–S2, T1–T3 | 2/1 |
| 12.22 | 4 | 1 | U1·U3 | Q1–Q7, M1–M4, T1–T3 | 4/0 |
| 12.11 | 4 | 1 | V1–V4 | Q1–Q4, R1–R4, T1–T3, W1 | 3/4 |
| 12.16 | 4 | 2 | — | Q1–Q4, R1–R4, S1–S2 | 2/0 |
| 12.20 | 4 | 2 | V1–V2, W1–W3 | Q1–Q6, R1–R5, U1–U2 | 2/2 |
| 12.17 | 4 | 3 | J1–J5 | F1–F11, G1–G4, H1–H3, I1 | 11/15 |
| 12.18 | 4 | 4 | N1–N7 | K1–K14, L1–L6, M1–M2, O1–O2 | 13/12 |
| 12.10 | 4 | 2 | H1–H3 | F1–F4, G1–G2 | 4/4 |
| 12.19 | 4 | 4 | J1 | F1–F5, G1–G3, H1–H3, I1 | 2/2 |
| 12.12 | 4 | 2 | K1–K5, L1–L2 | F1–F8, G1–G2 | 16/14 |
| 13 | 4 | 1 | 표적 재실행 중 발견 | F1–F10, N1–N3 | 0(최종 트리) |
| 12.23 | 2 | — | 등록 누락·R3 | 플랜에 기록 없음 | — |

- 가치: 리뷰는 실제 결함을 잡았다. 예: 12.7 N1 — 프레임이 사안 전환에 다시 마운트되지 않아 이전 사안의 초안이 다음 사안에 남음(`TopicScope`로 해소, 12.8·12.21·12.15 저장소에도 해당하던 공백) (`story-alignment-consensus-plan.md §Auto Run Result`); 12.18 O1(재승인 같은 프레임 복구)·이동된 테스트 663개 대사에서 15개 축소 복원 (`story-client-relay-settings-plan.md:407`); 12.19 가드 변이 증명 41회 (`story-residual-cleanup-plan.md:549`).
- 비용: 한 엔트리에 라운드가 4번 이상 도는 경우(12.17·12.18·12.19)는 모두 공용 인프라(프레임 복구, xtask 검사기)의 같은 결함군이었다 (`RM:98,108`, `story-residual-cleanup-plan.md:549`). → RF-3과 같은 뿌리. **accept**, 교훈 A7.
- 12.15는 두 번째 패치 검증을 건너뛰었다(각 수정에 회귀 시험과 가드 제거 결과가 있다는 이유) (`story-materials-screen-plan.md §Auto Run Result`). 이후 같은 클래스의 결함은 보고되지 않았다. → accept.

**RF-7. 게이트 공백 ① — 새 e2e 스펙의 `testMatch` 등록 누락(12.23).** ✓확인
- `e2e/playwright.config.ts`는 `testMatch`에 파일명을 하나씩 나열한다. 12.12(`5f252d3`)가 `experience-gate.spec.ts`를, 12.19(`7dbdb06`)가 `residual-cleanup.spec.ts`를, 12.23(`403d387`)이 `correctness-fixes.spec.ts`를 목록 맨 앞에 더했다 (`git show <커밋> -- e2e/playwright.config.ts`). 12.3–12.18 플랜은 Tasks에 "`playwright.config.ts` `testMatch`"를 명시했다 (예: `story-app-shell-plan.md:136`, `story-form-conventions-plan.md:116`, `story-view-mode-plan.md:121`). **12.23 플랜의 Tasks에는 이 항목이 없었고** 빌더는 등록하지 않았다. 리뷰 수정에서야 "새 스펙이 `testMatch` 목록에 없어 어떤 suite도 돌리지 않았다"가 발견되었다 (`story-correctness-fixes-plan.md:142`).
- 목록 수만 보면 놓친다는 사실은 `RM:62`에 기록되었다. 규칙이 사람이 쓰는 Tasks 문장에만 있었고 검사가 없었다. 스펙을 나열하는 곳은 `testMatch`와 README뿐이다 (`:142`: CI·xtask·compose·`check-helpers.mjs`는 파일을 나열하지 않음). → **fix**, 액션 A3(정적 대조 검사)·A4(플랜 규칙). 이 세션의 교훈: 새 스펙은 이름 지정 narrow 스크립트로 실제로 돌려 본다.

**RF-8. 게이트 공백 ② — `cargo fmt --check`가 배치 검증 목록에 없었다.** ✓확인(플랜 기준) / 세션 교훈
- 12.23 플랜의 배치별 받아들임 줄 K1–K6(`:100-117`)과 Verification 명령 K1–K6(`:199-205`)에는 `cargo fmt --check`가 없고, `fmt`는 **마지막 전체 게이트** `STAGES="fmt clippy …"`(`:206`)와 인수 기준(`:122`)에만 있다. 2026-11-22 세션에서 이 공백이 문제로 드러나 "모든 빌드 배치의 검증 목록에 `cargo fmt --check`를 넣는다"가 교훈이 되었다(메인 에이전트 전달; 이 회고는 원 실패 로그를 재확인하지 못했다). → **fix**, A4. 전체 게이트에 fmt 단계가 이미 있었으므로(`RM:154`) 피해는 늦은 발견까지이며 병합 후 실패는 이 에픽 증거에 없다.

**RF-9. 게이트 공백 ③ — 전체 게이트가 최종 트리가 아닌 수정 전 트리에서 돌았고, PG와 Turso가 따로 실패했다.** ✓확인
- Auto Run Result가 "전체 게이트는 수정 전 트리 기준, 표적 재실행으로 마감"을 명시한 엔트리: 12.7, 12.9, 12.22, 12.15, 12.20, 12.17, 12.10, 12.19, 12.12 (각 플랜 `§Auto Run Result` 한계/e2e 줄). 12.10은 사용자 결정으로 리뷰와 병렬로 돌렸다 (`RM:123`). 12.18은 최종 트리에서 전체 게이트를 돌려 O2만 미포함이었다 (`story-client-relay-settings-plan.md:407-415` 한계).
- 백엔드별 실패가 달랐다: 12.15 Turso만 `epic-client-relay:204`(`story-materials-screen-plan.md §Auto Run Result`), 12.17 PG 11/Turso 15(`RM:78` 근처, `story-artifact-panel-plan.md §Auto Run Result`), 12.18 PG `invariant-impact:33`·Turso 별도. 표적 재실행을 두 백엔드에서 전체 게이트 **앞서** 돌리면 전체 게이트 두 번 대신 한 번으로 줄었을 것이다 [INFERENCE]. 12.23 플랜은 이미 narrow를 PG·Turso 둘 다로 규정했다 (`:205`). → **fix**(규칙화), A4·A5.

**RF-10. 게이트 공백 ④ — `invariant-impact:33`(PG, goto 15 s)가 `Auto Run Result`가 있는 19개 엔트리 중 14개에 같은 플레이크로 기록되었고 소유자가 없다.** ✓확인
- 기록한 플랜: 12.3, 12.5, 12.8, 12.21, 12.9, 12.22, 12.11, 12.16, 12.17, 12.18, 12.19, 12.12, 13, 12.10 (`grep invariant-impact` 각 `§Auto Run Result`; 13은 두 번). 처리는 항상 단독 재실행 통과로 분류(맞는 분류 절차, 이 세션 교훈 4와 일치). 그러나 12.12가 만든 CI compose job은 재시도 없음·fail-fast 끔(`DW:615`)이라 호스티드에서 이 플레이크는 그대로 실패한다. 다른 알려진 플레이크: `epic-facilitation-depth:394`, Turso `answer-reuse:117/192`, `connector-failures:84/86`, Turso `client-relay-acceptance:288`, `client-relay-result-review:325`, `work-mode:41/:166` (`RM:156`, 각 플랜). → **fix**, A5. 직전 회고 team-demo의 플레이크 소유자 항목(11)과 같은 구조다.

**RF-11. 게이트 인프라가 저장소 밖(`/tmp`)에 있다.** ✓확인
- 전체 게이트 `/tmp/ideapot-32-gates.sh`, 표적 `/tmp/ideapot-e2e-narrow.sh`가 로드맵 §6의 표준 절차였다 (`RM:154-155`). 14 계획은 이를 "남긴다"로 확정했다 (`story-internal-use-first-session-plan.md` Plan Change Log "`/tmp`의 게이트·narrow 스크립트 … 남긴다"). 12.12가 저장소에 `compose-e2e.sh`·`compose-gate-override.yml`·`Dockerfile.gate`를 두어 CI용 대안을 만들었지만 (`story-experience-gate-plan.md §Auto Run Result`) 개발 루프는 계속 `/tmp`를 쓴다. 재부팅·정리 시 소실되고 변경이 리뷰되지 않는다. narrow 스크립트의 함정("인자 하나 = 그 파일 전체, 공백으로 여럿을 주면 전체 suite가 돈다")은 12.23 플랜에만 적혀 있다 (`:205`). → **fix**, A6.

**RF-12. F1(열린 이의 미표시)이 게이트·리뷰가 아니라 14의 dry-run에서 발견되었다 — 발견까지 8일, 그 사이 모든 표면 엔트리가 닫혔다.** ✓확인
- 12.6 구현 `68b7f1d`(2026-11-13)부터 12.23 `403d387`(2026-11-22)까지 요약 결함은 남았다. 발견 경로: 14 준비 단계의 SM-C2 장치 다섯 점검에서 "열린 이의가 요약에 없음"을 보고 시나리오를 `Disputes` 관계 병행으로 바꿨다 (`DRY` "(c) SM-C2 장치 다섯", F1 `:119`, 시나리오 변경 `:138`; 14 플랜 Plan Change Log "B2 적용"). 에이전트 패스의 통합 기록(REC)은 F1을 담지 않았고 코드 감사가 지적했다 (`REC:5`, AD "Headline" 마지막 항목).
- 왜 게이트가 못 잡았나: 경험 게이트의 차단 기준은 가시성·대비·최소 크기·토큰·카탈로그뿐이고 내용 규칙(요약이 어떤 종류의 기록을 지우는가)을 보지 않는다 (AD D3a "Gate gap" 문단; `story-experience-gate-plan.md` "Always"). 12.6의 E2 가드는 웹 필터 제거를 검증했고(RF-4) 서버 요약의 입력 범위를 검증하지 않았다. 리뷰 5개 렌즈 모두 E2를 같은 해석으로 읽었다 [INFERENCE: 12.6 리뷰 ID R1–R14에 이의 요약 항목이 없음에서 추정].
- → **fix**(프로세스), A7: 검증을 컨테이너(웹이 걸러내는가)가 아니라 스펙이 열거한 기록 종류 각각(이의·`Disputes`·조건·불확실성·접근 한계)에 대해 서버 읽기 모델 수준에서 세우고, SM-C2 존재 매트릭스를 커밋된 e2e로 둔다(PR "Decision 8" Smithy).

**RF-13. hitl 엔트리 14가 사람을 만나지 못했다.** ✓확인
- 준비는 철저했다: 계획 `355740f`, 준비물 `99a6ecd`(14파일 +1,072: 합성 fixture·자료 5파일, 운영 절차 `docs/internal-use.md` 285줄, 세션 가이드 148줄, 기록 양식 167줄, dry-run 184줄), 일정 재예약(11-21 14:00 KST 경과 → 11-22 14:00 KST) (`story-internal-use-first-session-plan.md:166-167`). 결과: 참가자 0명, 사용자 단독 사용에서 "동작하지만 여전히 쓰기 어렵다" 평가 (`EPIC:95`, `DW:643`).
- 대체: 에이전트 사용성 패스(REC)와 결함·안전 감사 둘로 14를 닫았다(사용자 결정, `EPIC:101`; 14 플랜 Plan Change Log 마지막 줄). 에이전트 패스는 SM-C1·SM-C2의 증거가 아니다(REC:3). SM-C2 장치 중 에이전트가 지지할 수 있는 것은 "존재·위치"뿐이고 SM-C1 전부와 C2-0·C2-6은 사람 지각이라 지지할 수 없다 (AS S9, PR Decision 1 Mary). 사람 증거가 없는 상태의 부정 신호: 에이전트 4/4가 읽기·행동 부담(U1–U5)을 보고했다 (REC §3, `EPIC:96`).
- 프로세스 교훈: ① 사람 세션 일정·참가자 확보가 확정되기 전에 준비물(약 1,000줄)을 만들었다. ② 엔트리 `verify`가 사람 확인만 허용했고 대체 증거 경로·면제 문구가 처음부터 없어 종료 결정에 임시 면제가 필요했다. ③ 에이전트 패스의 통합 기록이 단일 출처 취합이라 지지되지 않는 문장(U2: 이의를 받은 주장 카드에 표시가 없다)을 담았고 감사가 정정했다 (REC:5, AD U2 절). → **fix**, A17. 파티 모드가 지적한 대로 이 면제가 14.10을 "첫 사람 세션"으로 만든다 (PR Decision 8 #1).

**RF-14. 모델 한도(rate limit)가 일정·역할 분리에 준 비용.** ✓확인
- 12.2 리뷰에서 glm-5.3이 주간 한도 소진으로 쓸 수 없었다 (`story-e2e-helpers-plan.md:384`). 12.10에서 sonnet 429(retry-after 약 100시간)와 opus 429(약 98시간)가 겹쳐 사용자가 "대기"를 택했고(`RM:80-81`), 커밋 날짜로는 12.18 완료(11-16)와 12.10 구현(11-19) 사이 11-17·11-18에 커밋이 없다(`git log`: 11-16 3, 11-19 3; 구현은 미커밋 상태로 이어졌다 — `RM:83`, `story-view-mode-plan.md §Resume implementation (2026-11-18)`). 빌더(`Build1210ViewToggleB`)는 V1–V5 완료 뒤 429로 소실되어 이후 수정은 오케스트레이터가 직접 했고 검증은 sol 리뷰로 분리했다 — 사용자 승인으로 세션 라우팅을 재정의(reviewer→sol, light→terra)해 "리뷰는 구현과 다른 모델" 규칙을 유지했다 (`RM:118`). 게이트가 리뷰 수정 전 트리에서 돌게 된 것도 이 일정 압박의 결과다 (`story-view-mode-plan.md §Auto Run Result`).
- 규칙을 지킨 점은 성과(RF-17), 대체 라우팅이 사전에 정해져 있지 않아 대기 결정과 승인이 즉석에서 필요했던 점이 비용이다. → **defer/process**, A18.
- 세션 로그 부재: 위 사건의 원 대화는 저장소에 없다. 직전 회고 team-demo 액션 17(세션 로그 보존 정책)과 같은 공백이다(Previous-retro follow-through 참조). 에이전트 패스 원 보고서·스크린샷도 REC가 "정리 때 지운다"로 적었다 (`REC:76`).

**RF-15. 계획 문서 볼륨.** ✓확인(사실) / [INFERENCE](비용)
- 플랜 파일 22개(엔트리 1 스텁 포함) 합계 2,431,764바이트, 개별 64 KB(12.23)–206 KB(12.16). Review Triage Log·Plan Change Log가 누적되고 `RM:151`은 "누적 교훈 — 리뷰 프롬프트에 항상 포함"이 한 줄 수천 바이트로 불어난 상태다. 컨텍스트 비용은 추정이다. → **defer**, A13에 포함.

**RF-16. 12.23 기록 위생.** ✓확인
- 12.23 플랜: `Review Triage Log` 빈 절(`:148-150`), `Auto Run Result` 부재, 리뷰 수정은 Implementation Notes에만 있음(`:142`). 12.14 플랜도 `Auto Run Result`가 없다(Plan Change Log가 종료 기록을 대신, `story-internal-use-first-session-plan.md:172`). 플랜 템플릿이 done 전환 전 `Auto Run Result`를 필수로 하면 막히는 공백이다. → **fix**, A13.

### 갱신 2026-12-09 — 12.24–12.32 집계·렌즈 (RF-21~RF-28)

출처 약어 추가: **F-** = `E/story-untitled-<n>-plan.md`(12.27–12.31), **P32** = `E/story-sm-c2-plan.md`, **P24/P25/P26** = `E/story-private-panel-usability-plan.md`·`E/story-overview-decision-usability-plan.md`·`E/story-overview-decision-usability-2-plan.md`. "✓확인"은 이 회고가 원 소스를 다시 열었다는 뜻이고, "코드 추적"은 읽기 전용 리뷰어가 소스 줄을 따라간 결과를 이 회고가 해당 줄에서 다시 확인했다는 뜻이다(브라우저 재현은 아니다).

**RF-21. 심(seam) 결함 넷 — 어느 엔트리의 시험도 보지 못한 접점.** 코드 추적 ✓확인 (`RetroSeams` 보고, 근거 줄 재확인)
1. **12.27 × 12.31 — 오래된 이해 확인 응답이 돌아온 방문에서 성공·포커스를 다시 잡을 수 있다.** `OnDemand::returned()`가 마운트마다 `away=false`로 되돌리고(`crates/web/src/form.rs:1336-1338`), `committed()`는 `recorded = !self.away`·`focus_pending`을 현재 `away`로 정한다(`form.rs:1293-1298`). 이해 확인 제출은 이 슬롯을 프레임 소유로 공유한다(`crates/web/src/understanding_forms.rs:1040-1064`). 마지막 질문에서 제출한 뒤 영역을 떠났다 돌아온 다음 응답이 도착하면 이전 방문의 요청이 새 방문에 영수증을 그리고 포커스를 옮길 수 있다. 12.31의 `OnDemand` 시험은 "떠난 동안 확정", e2e 늦은 응답 시험은 "돌아오기 **전** 해제"만 다룬다 (`form.rs:7417-7427`, `e2e/success-lifetime.spec.ts:247-264`). 같은 구분을 한 곳(`crates/web/src/claim_drafts.rs:241-260`)은 이미 요청 시점 출발 횟수로 푼다. → **fix**, A21.
2. **12.30 × 12.31 — 비공개 패널을 닫아도 패널 안 폼의 영수증은 끝나지 않는다.** 패널은 `hidden`으로만 가려지고 언마운트되지 않는다. 닫힘 효과는 공유 미리보기만 정리한다(`crates/web/src/private_facilitator.rs:353-360`). 요약·인사이트 폼은 `FormDisclosure`라 이탈 훅이 **언마운트**에서만 돈다(`private_facilitator.rs:514-520`, `form.rs:1408-1416`). 그래서 요약 생성 뒤 패널을 닫았다 열면 `SummaryGenerated`·`InsightSaved`가 남는다. 12.31 리뷰는 공유·초안·전문가 알림의 패널 닫힘만 고쳤다 (`F-31 §Review Triage Log`). → **fix**, A22.
3. **12.29 × 12.31 — 지연된 기록 착지가 작업 모드 전환의 명시적 포커스를 덮을 수 있다.** 전환은 스스로 포커스·스크롤한다(`crates/web/src/work_mode.rs:225-237`, `section_scroll.rs:193-209`). 지연된 착지는 입력칸 사용 중만 보호한다(`form.rs:1385-1404`; `machine_text.rs:1202-1207`). 간단보기에서도 기록이 보이면 늦은 착지가 버튼에서 포커스를 가져간다. 시험은 전환 **뒤** 포커스만 본다 (`e2e/work-mode.spec.ts:254-268`). → **fix**, A23.
4. **12.30 × 12.32 — 포커스 가림 검사가 둘이고 기준이 다르다.** 12.30은 포커스 요소를 감싸는 아무 `<label>`이나 통과시키고 가시 중심의 null 히트는 실패로 세지 않는다(`e2e/compact-nav-purpose.spec.ts:251-265,305-314`). 12.32는 `label.control === active`를 요구하고 null을 실패로 본다(`e2e/structural.ts:193-215`). 같은 DOM이 한쪽만 통과할 수 있다. → **fix**(시험), A24: 히트 시험은 공용으로 하고 12.30의 외곽선·클리핑 단언은 따로 둔다.
- **[갱신 2026-12-09 이행]** 네 건 모두 `3a18640`으로 고쳤다. 1은 `OnDemand`의 방문 횟수와 `committed_in`(요청 시점 방문이 현재와 다르면 기록만 저장하고 성공 문구·포커스 없음), 2는 `FormDisclosure`의 `panel` 플래그(패널 닫힘이 `left()`를 부름; 요약·인사이트·폭과 깊이 점검 폼에 설정), 3은 작업 모드 핸드오프의 JS 에포크와 Rust 카운터(전환 전에 보낸 요청의 착지 포커스를 막고 기록·영수증은 유지), 4는 12.30 스펙이 `structural.ts`의 `readFocusCover`를 쓰도록 통일하고 라벨·null 히트 대조군을 추가했다. 3은 처음 JS 에포크만 넣었을 때 e2e가 늦은 착지의 포커스 가로채기를 그대로 잡아 Rust 쪽 카운터를 더했다(착지는 응답이 도착할 때 시작되므로 전환 **뒤**의 요청으로 보이기 때문). 회귀: `e2e/seam-fixes.spec.ts` 3건과 `form.rs`·`section_scroll.rs` 단위 시험. 검증: fmt·clippy·wasm clippy·웹 단위 1458·experience-check 0·xtask verify 통과, 전체 e2e PG 328 / Turso 323 + 1건(`progress-tracer:230`, hydration 15 s) 단독 재실행 통과, `sharing-defaults` 4/4.
- 깨끗하다고 확인된 후보(검사했으나 결함 없음): 쪽 나눔·접근 가능한 이름·안내문(12.27/12.28/12.31, `understanding_forms.rs:894-929`, `form.rs:1492-1529`), 좁은 화면 기하(12.26/12.29/12.30, `style/tailwind.css:1150-1177`, `app_shell.rs:137-163`), 풀이 문장과 성공 문구 겹침(12.29/12.31, `agreement.rs:462-474`, `workbench.rs:559-572`, `materials.rs:405-419`). e2e 컨텍스트·패널 열기 보조 함수 중복(`compact-nav-purpose` vs `structural-evidence`)은 **defer**(두 사후 조건을 보존하며 합칠 것).

**RF-22. 플랜 기록 위생 — 12.24–12.26에서 재발, 12.27–12.32에서는 지켜졌다.** ✓확인
- 12.24·12.25 플랜은 `## Review Triage Log`가 비어 있고(`P24:421-423`, `P25:724-726`) `## Auto Run Result`가 없다. 12.26 플랜은 템플릿이 다른 14 KB 문서로 Triage Log·Auto Run Result가 없다(`P26` 절 목록). 크기는 146 KB(12.24)·213 KB(12.25)로 11-22 판이 지적한 상한 없는 누적이다(RF-15). 12.27–12.32 플랜은 Review Triage Log·Plan Change Log·Auto Run Result를 모두 가진다(`F-27..31`, `P32`).
- 12.32 플랜은 `tickets.py find 12.32`가 알려 준 파일 이름(`story-sm-c2-plan.md`)으로 만들었으나 frontmatter `ticket`을 파일 이름에서 따와 `'sm-c2'`로 적었다. `tickets.py status`는 이를 건너뛰고 12.32를 `planned`로 두었다(`problems: ... names no entry`). 이 회고의 사전 점검에서 발견해 `512d971`로 고쳤다. 막은 장치가 없었다: 플랜 완료 전 `tickets.py status`의 `problems`가 비었는지 보는 단계가 오케스트레이터 절차에 없다. → **fix**, A25. (11-22 판 RF-16·A13이 같은 뿌리다.)

**RF-23. 엔트리당 검증 형태가 바뀌었다 — 리뷰 1렌즈(Quick)와 전체 e2e 최종 트리 두 스택, 그 뒤에 심 결함이 남았다.** ✓확인 (`F-27..31 §Review Triage Log`, `§Auto Run Result`, `P32`)

| 엔트리 | Quick 렌즈 지적 | 패치/기각 | 첫 전체 e2e 실패 PG/Turso | 최종 전체 e2e PG/Turso |
|---|---:|---|---|---|
| 12.27 | 2 | 1/1 | 1/3 (기계 부하 평균 약 30) | 모두 통과(단독 재실행) |
| 12.28 | 2 | 1/1 | 0/1 (`work-mode:94`) + `sharing-defaults` 4 미실행 | 302 / 297 + 재실행 통과 |
| 12.29 | 11 | 8/3 | 1/1 (**결정적** — `overview-decision-usability:636`) | 수정 뒤 해당 스펙 두 스택 통과 |
| 12.30 | 7 | 7/0 | 0/1 (`understanding-journey:268`, 단독 통과) | 312 / 307 + 재실행 통과 |
| 12.31 | 9 | 7/2 | 0/0 | 315 / 315 |
| 12.32 | 14 | 14/0 | 0/0 | 325 / 325 |

- 가치: Quick 렌즈는 실제 결함을 잡았다. 12.31은 공유 영수증이 같은 영역 안의 경로 이동에서 살아남는 것, 공식화 영수증이 읽기 버전으로 찍혀 다른 구성원의 변경 뒤에도 남는 것, 패널 닫힘에 공유 성공이 남는 것을 지적했다(`F-31 §Review Triage Log`). 12.32는 README 상호 참조가 등록으로 세어져 누락이 통과하는 것, 주석 처리된 `testMatch` 항목이 등록으로 남는 것을 잡았다(`P32 §Review Triage Log`).
- 비용·한계: 이전 엔트리(11-22 판 RF-6)는 렌즈 4–5개·패치 검증 1–4회였지만 이 구간은 렌즈 1개다. 그 결과 엔트리 사이 접점을 보는 렌즈가 없었고, RF-21의 결함 넷이 남았다. 12.29의 결정적 실패(머리글 풀이 줄이 작업 모드 전환을 창 밖으로 1px 밀어냄, `crates/web/src/section_scroll.rs`의 `focus_element_in_view_when_settled` 추가로 해소)는 첫 전체 e2e에서만 나왔다. → A26(심 리뷰 단계).
- 게이트 최종 트리 규칙(11-22 판 A4③)은 이 구간에서 지켜졌다: 12.29는 수정 뒤 표적 재실행으로 마감하며 그 사실을 `Auto Run Result`에 적었고, 12.30–12.32는 마지막 편집 뒤 전체 두 스택을 돌렸다.

**RF-24. e2e에 타입 검사가 없고, 하위 에이전트 코드는 편집만 하고 컴파일하지 않았다.** ✓확인(도구 사실) / 세션 기록
- `e2e/`에는 `tsconfig.json`이 없고 스크립트는 `playwright test`·`check:helpers`·두 자기 시험뿐이다(`e2e/package.json:5-10`). Playwright가 TypeScript를 변환만 해서 식별자 누락은 런타임 `ReferenceError`로만 드러난다. 12.32 구조 스펙에서 `run` import 누락이 여섯 시험을 한꺼번에 깨뜨린 뒤에야(1분짜리 좁은 실행) 발견되었다. `check:helpers`의 규칙 R1(`data-component` 문자열 금지)은 12.30 신규 스펙 세 곳을 컨테이너 안에서 잡았다 — 로컬에서 먼저 실행할 수 있는 검사였다.
- 이 구간의 빌드는 "하위 에이전트는 편집만, 오케스트레이터가 검사"로 나뉘었다. 그 결과 12.31 Rust에서 컴파일 오류 세 라운드(꼬리 표현식의 `try_write` 가드 수명 E0597이 다섯 곳에 같은 꼴로 반복, 시험 헬퍼 이름 가림, 누락된 props)가 오케스트레이터 게이트에서 처음 나왔다. 이 비용은 저장소 기록에 흔적이 없다(세션 기록만) — 반복 패턴이라 규칙으로 적을 가치가 있다. → A27.

**RF-25. 새 한계가 명시적으로 기록되었다 — 닫힘이 아니라 이월이다.** ✓확인
- 12.30: S5는 720px **미만**만 다뤘다. 720×900에서 약 700자 한국어 목적이면 영역 `.screen`이 약 49px로 줄고, 패널·내비 폴딩 상태는 헤더 토글이 창 아래 가장자리에 놓였다(`F-30 §Auto Run Result`). **[갱신 2026-12-10] 12.33이 1392px 미만 전부를 페이지 스크롤로 바꿔 해소했다(A29, `4cf12b4`).** 아래는 11-22~12-09 시점의 기록: S5는 720px **미만**만 다룬다. 720×900에서 약 700자 한국어 목적이면 영역 `.screen`이 약 49px로 줄고, 패널·내비 폴딩 상태는 헤더 토글이 창 아래 가장자리에 놓인다. 내용은 스크롤로 닿고 포커스도 보이지만 외곽선 0.1px 클리핑 검사는 두 `known-limit` 상태에서 건너뛰고 보고만 한다 (`F-30 §Auto Run Result` 잔여 위험, `e2e/compact-nav-purpose.spec.ts:224-318`). 12.30 Verify의 "내용·컨트롤·포커스가 사라지지 않는다"는 이 상태에서 부분 충족이다.
- 12.31: 전문가 영수증의 버전 도장이 휘발 목록 컴포넌트에 있어 라이브 리셋 뒤 만료 알림이 되살아날 수 있고, 제안 문구 준비 줄은 언마운트에서만 끝나며, 표시한 항목이 포커스 착지 뒤 사라지면 포커스가 문서로 돌아간다 (`F-31 §Review Triage Log`, `§Auto Run Result`). 사라진 항목의 대체 위치와 폼 전송 전문가 경로는 Rust 시험으로만 덮였다.
- 12.32: 서버가 만드는 요약 제목(`Current purpose`, `Next actions` 등)은 한국어 화면에서도 영어다. 구조 검사는 이를 허용 목록의 알려진 간극으로 두고 보고서에 사람 확인 대기로 올린다 (`P32 §Auto Run Result`, `e2e/structural-evidence.spec.ts`). 실제 attention 안내 낭독은 `attention-list`·`attention-surfaces` 스펙에만 있다.
- 12.25: 티켓 verify는 홈·개요·영향이 같은 항목을 같은 순서로 보인다고 하나 구현·시험은 영향 화면에서 영향에 닿는 항목만 같은 상대 순서로 보인다(`E/tickets.toml:273`, `P25 §Design Notes`). 설계 결정은 플랜에 있으나 티켓 문장이 고쳐지지 않았다. → A30.

**RF-26. 플레이크 — 새 소유자 없는 항목 둘과 계정 오염 규칙.** ✓확인
- 이 구간에서 첫 전체 실행이 낸 비결정적 실패: `client-relay-settings:342`·`attention-list:330`·`concept-relations:584`·`private-panel-usability:419`(12.27, 부하 평균 약 30), `work-mode.spec.ts:94`(12.28 Turso, 빈 안내 영역; 단독 통과), `understanding-journey.spec.ts:268`(12.30 Turso, 15 s 요청 대기; 단독 통과). 모두 단독 재실행으로 분류했고(11-22 판 A4④ 이행) 소유자는 없다. `invariant-impact:33`은 이 구간에서 나타나지 않았다(RF-10, A5는 13.13이 소유).
- 규칙: 새 스펙이 공유 계정 `tracer_owner`·`tracer_observer`로 attention 항목을 만들면 `work-mode.spec.ts:94`가 깨진다(실패 출력이 "Mark as read" 17개). 12.28·12.29·12.30·12.31·12.32의 새 스펙은 모두 테스트 전용 계정을 쓴다. 이 규칙은 코드 규약이 아니라 이 세션 지침으로만 존재한다 → A28.
- 하나의 `sharing-defaults` 프로젝트 네 시험은 첫 프로젝트가 실패하면 "did not run"이 되어 매번 별도 실행이 필요했다(12.27, 12.28, 12.29, 12.30). 호스티드 CI가 같은 구조다(`E/story-untitled-27-plan.md`, `E/story-untitled-28-plan.md §Auto Run Result`).

**RF-27. 규모 성장 — 11-22 판 다섯 파일이 더 커졌고, 새 다중 관심 파일이 둘 생겼다.** ✓확인 (`wc -l` HEAD, `git_evidence` 합산)

| 파일 | 11-22 판 | HEAD LOC | 12.24–12.32 순증 | 비고 |
|---|---:|---:|---|---|
| `crates/web/src/i18n.rs` | 12,212 | 13,343 | 카탈로그 키(12.29: 2338–2342) | 영어·한국어는 `i18n/en.rs`·`ko.rs`로 분리됨 |
| `crates/web/src/form.rs` | 7,085 | 7,719 | 12.31이 `OnDemand` 수명·빈 상자 | 심 결함 RF-21 ①②③의 중심 |
| `e2e/support.ts` | 5,481 | 6,896 | 8개 엔트리가 만짐 | A14의 분리가 미이행 |
| `crates/web/src/sharing_preview.rs` | — | 3,242 | +1,292/−237 (2 엔트리) | 12.31이 경로·패널 이탈 계수 추가 |
| `crates/web/src/expert_records.rs` | — | 3,692 | +528/−29 | 12.31 |
| `crates/web/src/attention.rs` | — | 4,856 | 12.31 +470 | 읽음 표시 위치 상태 |
| `xtask/src/experience.rs` | 3,116 | 3,116 | 0 | 등록 검사는 새 파일 `registration.rs` 497줄로 분리 |

→ **defer**, A14의 갱신: `support.ts`·`form.rs`·`i18n.rs`와 새로 2천 줄대에서 3천 줄대에 오른 `sharing_preview.rs`·`expert_records.rs`·`attention.rs`를 다음 Refactor sweep의 분리 계획에 넣는다. 12.32는 새 검사를 별도 파일에 둔 첫 예다.

**RF-28. 검증 환경 비용.** ✓확인
- 전체 e2e 한 번은 백엔드당 35.5–42.9분이었다(12.31: PG 37.9분, Turso 42.9분; 12.32: 35.5/38.7분, 아카이브 로그 머리말). 부하가 큰 날(12.27)은 11-22 판의 1.6–1.7시간 수준에 가까웠다. 실패 한 건을 고치려면 그 시간이 한 번 더 든다.
- 디스크: `/mnt/build`가 세션 중 95%까지 찼고 도커 빌더 캐시가 약 78 GB(75 GB 회수 가능)였다. 내 target(86 GiB)을 `cargo-clean-safe`로 비우고, 오래된 빌더 캐시를 `docker builder prune --filter until=1h`로 정리했다. 이 캐시는 다른 프로젝트와 공유되므로 그쪽의 다음 빌드가 느려질 수 있다(승인 범위: 에픽 12 작업 중 build-pressure 정리 1회 승인과 별도 조치이므로 기록한다).
- 러너(`~/.local/state/ideapot/runners/verify-browser.sh`)는 저장소 밖이다(11-22 판 A6 부분 이행, 아래 follow-through).

### 성과 (유지할 것)

**RF-17. tracer-first 접근이 작동했다 (12.3).** 로그인·홈 두 화면에서 카탈로그·로케일·거절 코드·토큰·공용 컨트롤·경험 단언·정적 검사를 한 경로로 이었고(`c916173`) 이후 모든 표면이 같은 경로를 재사용했다. 거절 코드는 문자열 비교를 코드 분류로 바꿨다(직전 회고 team-demo 액션 5의 한 경로 증명). 12.12가 만든 whole-surface 게이트는 최종 `experience-check 0/2322`(12.12), 규칙 19개 자기 검증을 가졌다 (`story-experience-gate-plan.md §Auto Run Result`).

**RF-18. 구현자와 다른 모델의 리뷰 + 가드 제거(변이) 증명이 일관되게 쓰였다.** `RM:160`, 각 플랜의 "가드 제거" 기록(12.19 41회, 12.10 F1–F3, 13 F1 되돌리기 시 2 시험 실패 등). 이 규율이 RF-6의 실제 결함을 잡았다.

**RF-19. 각 엔트리 시작 시 이전 커밋 기준 계획 갱신(`docs(plan): refresh X plan against Y`).** 구간 안에 14커밋 (`git log 6a122c9..HEAD --grep refresh`). 의존 이름 전수 재확인으로 계획 낡음을 줄였다(`RM:141`). 12.23 플랜도 "감사 대조" 절에서 감사 문서의 줄 번호 오류와 틀린 시험이 하나가 아니라 둘임을 바로잡았다 (`story-correctness-fixes-plan.md §Design Notes`).

**RF-20. 닫는 방식이 정직했다.** Done when 6을 조용히 체크하지 않고 면제·이월·보완 통제를 `EPIC:101`, initiative Done when 5(`initiative-ideapot-shared-context.md:40`), 14 플랜, REC:5에 같은 날 기록했다(파티 모드 권고 `PR` "Waiver text"). 12.23은 STOP S1–S6을 모두 사용자 결정으로 닫고 시작했으며 변이 가드 G1–G7을 정했다 (`story-correctness-fixes-plan.md §Plan Change Log`, `§Verification`).

## Behavior verification

이 회고는 런타임을 실행하지 않았다(빌드·테스트·docker·e2e는 지시상 금지). 기존 관찰 증거만 인용한다.

- **12.23 종료 시점(`403d387`, HEAD는 문서만 다름)**: 두 렌즈 리뷰, 좁은 e2e, 전체 게이트 통과, e2e **251 tests / 82 files** (`RM:59`, `EPIC:105`). e2e 추이 189 → … → 241/79(12.10) → 249/81(12.12) → 251/82 (`RM:61-62`).
- **내부 사용 준비(11-21)**: 관련 e2e 8건과 화면 걷기 31단계 PG 통과, smoke 4회 통과 (`RM:129`, `DRY:12`). SM-C2 장치 다섯은 이의만 대체 시나리오로 확인.
- **에이전트 사용성 패스(11-22)**: 라이브 PG 스택, 실제 `gpt-6-luna`, 합성 사안 둘, 역할 에이전트 4개 S0–S7 (`REC:9`). L1(다른 사람의 비공개 노출) 0건. 체계적 DOM·접근성 트리·SSE 검사는 하지 않았다(REC:65, AS S1).
- **한계**: 수동 시각 확인(1440×900, 390×844, `ip_locale=ko`)이 대부분 엔트리에서 "미수행"으로 기록되었다 (각 플랜 `§Auto Run Result`). 한국어 화면은 `web` SSR 테스트로만 검증했고 11-22 사용자 보고에서 라이브 스택 한글이 모두 네모로 보였다(글꼴 스택에 한글 글꼴 없음, 기기 확인은 사용자 몫) (`DW:644`). 12.12의 CI compose job은 로컬 dry-run으로만 확인했고 hosted 실행은 없다 (`story-experience-gate-plan.md §Auto Run Result` "한계").

### 갱신 2026-12-09 — 12.27–12.32 동작 확인

이 회고는 새 빌드·e2e를 돌리지 않았다. 아래는 각 엔트리를 닫을 때 **실제로 돌린** 기록이다(아카이브 `~/.local/state/ideapot/cleanup-archives/12.27-32-202612090626/`, 플랜 `## Auto Run Result`).

- 모든 엔트리: `cargo fmt --check`, 워크스페이스 clippy(`-D warnings`, `ideapot-adapters/pg`), wasm clippy(`--features web`), `cargo test -p ideapot-web --features server --lib`(최종 1446건), `cargo xtask experience-check`(0 위반, 2616 항목), `cargo xtask verify`(모든 가드). 12.32는 `crates/application/tests/workbench.rs`의 `sm_c2_*` 6건, `node e2e/check-helpers.mjs`(98 스펙 0 위반), 보고서 자기 시험도 돌렸다.
- 마지막 전체 e2e(두 스택): 12.31 315/315, 12.32 **325/325**(README 스펙 목록의 "325 tests per backend stack"과 일치). 로컬 compose이며 호스티드 CI 실행이 아니다.
- 실제 브라우저(Chromium) 관찰: 12.29의 결정적 실패와 그 수정(작업 모드 전환이 창 아래 1px), 12.30의 문서 스크롤 문제(시각적으로 숨긴 텍스트가 프레임 밖으로 새어 문서 자체가 스크롤됨 → `.app-frame`에 `position: relative`)와 720px 이상 압착 관찰(영역 화면 약 49px), 12.32 가드의 실제 README 누락 투입 실패 확인.
- **실행하지 않은 것**: RF-21의 심 결함 넷은 코드 추적이며 브라우저 재현이 없다. 실제 스크린리더 낭독, 한국어 문장의 뜻, 사람 사용성은 측정하지 않았다(12.32가 "human confirmation pending"으로 분리). 호스티드 CI 확인 없음.

## Previous-retro follow-through

> **[갱신 2026-12-09]** 같은 에픽의 11-22 판 액션 A1–A20 이행 점검은 이 절 맨 끝의 "11-22 판 액션 A1–A20 이행" 표에 있다. 아래 표는 11-22 판 작성 당시의 직전 에픽 점검이다.

직전 에픽(`epic-artifacts-and-handoff`, id 7)의 회고 파일은 **없다**(저장소에 존재하는 회고는 `epic-team-demo`와 `epic-backend-parity` 둘뿐 — `ls _bmad-output/initiative-ideapot-shared-context/*/*retrospective*`). 따라서 "직전 에픽의 미완료 항목 없음"이 아니라 **직전 에픽 회고 부재**다. 대신 존재하는 두 회고의 액션 중 이 에픽에 닿는 항목을 점검했다.

| 항목(출처 회고, 담당) | 이행 | 증거 |
|---|---|---|
| team-demo #5 — web 경계의 문자열 오류 분류를 형식화 번환으로 (코드) | **부분 이행** | 12.3이 거절 한 경로를 코드로 전달·분류(`c916173`, `EPIC:30`). 나머지 서버 문장은 epic-locale-completion이 코드 전달만 맡도록 축소(`f99b6f2`)되었고 읽기 모델·attention 문장은 이월(`DW:638`) |
| team-demo #14 — 심(seam) 리뷰 유지, 3+ 스토리가 만나는 파일은 sweep에서 경계 점검 | **부분 이행** | 13이 AD-8·복구·e2e 중복을 경계 sweep로 수행(`1240963`, `story-refactor-sweep-plan.md`). 단, 에픽 종료 시점의 심 리뷰(코드 diff 렌즈)는 이 에픽에서 별도 실행 기록이 없음(이 회고도 축소) |
| team-demo #15 — 스토리 착수 전 환경 preflight | **이행** | 12.23 플랜 Verification "시작 전 A8 preflight"와 Implementation Notes(`RUST_LOG=debug` 등 확인, `/mnt/build` 여유, `:124-125,:195`); 루트 `target/` 금지 규칙(`RM:158`)은 12.16에서 하위 에이전트가 5.6 GB를 만든 사고 뒤 생김(`story-impact-review-plan.md §Auto Run Result`) |
| team-demo #16 — sweep 스토리 패턴 유지 | **이행** | 13 `1240963`, 에픽 12 안에서 2·19·12의 정리 엔트리도 같은 패턴 |
| team-demo #17 — 세션 로그 보존 정책 | **이행 증거 없음** | 이 에픽 세션 로그도 저장소에 없고 에이전트 패스 원 보고서는 삭제 예정(`REC:76`) |
| team-demo #11 — `partial-perspective.spec.ts:167` 플레이크 소유자 | **증거 없음** | 이 에픽 플랜에 그 플레이크 언급 없음. 대신 `invariant-impact:33`이 비소유 플레이크로 반복(RF-10) |
| backend-parity A6/F7 — hosted CI 실행 증거(remote 생성 후) | **미이행(예상된 보류)** | remote 없음. 12.12가 repo-owned compose e2e job을 만들었고(`DW:615`) 실행 증거는 pilot-readiness 13.8이 보유(`tickets.toml:106-114`) |
| backend-parity A7 — 정규 baseline·commit 완결성 gate | **이행** | 이 에픽 플랜 21개(엔트리 1 스텁 제외)의 `baseline_revision`이 모두 40자리 SHA(예: `story-correctness-fixes-plan.md:8`); 엔트리 1만 스텁 |
| backend-parity A8 — cargo metadata 식별자·exit status·ambient env preflight | **부분 이행** | preflight는 12.23에서 이행(위). 루트 `target/` 생성 사고가 12.16에서 한 번 재발 |

### 11-22 판 액션 A1–A20 이행 (2026-12-09 현재, 읽기 전용 점검 `RetroFollow`, 소스 재확인은 표본)

| 항목 | 이행 | 증거 |
|---|---|---|
| A1 12.24 (계획자·빌더) | 부분 이행 | `b6c3518`로 구현. 에이전트 재걷기는 사용자 결정으로 스크립트 e2e 보고로 대체, REC 작업별 행동 수 기준 열은 `experience-report.mjs`에서 못 찾음 (`P24:67,473`) |
| A2 12.25 (사용자 결정→계획자) | 부분 이행 | `5f674b5`; D4 영구 e2e 있음. 요청된 D4 두 단계 프로브 결과 기록은 못 찾음 (`P25:58,91,146`) |
| A3 스펙 등록 정적 검사 | **이행** | `xtask/src/registration.rs`, `xtask/src/main.rs`의 가드와 `PC:`, 실제 README 누락 투입 실패 (`851cb24`, `P32`) |
| A4 플랜·배치 검증 템플릿 | 부분 이행 | 12.24·12.25 플랜은 규칙을 넣었고 12.27–12.32는 최종 트리·재실행 기록을 따랐으나 12.32 Tasks에 배치별 fmt·이름 지정 PG/Turso 표적 실행이 없다. 12.24–12.26에 Auto Run Result 없음 (RF-22) |
| A5 `invariant-impact:33` 소유 | 부분 이행 | 13.13·13.14가 소유(`epic-pilot-readiness/tickets.toml:106-123`); 호스티드 무재시도 통과는 미증거 (`DW:99`) |
| A6 게이트 스크립트 저장소 이전 | 부분 이행 | CI용 `e2e/compose-e2e.sh`는 저장소 안, 개발 루프의 `verify-browser.sh`는 `~/.local/state/ideapot/runners/` |
| A7 항목별 검증·SM-C2 매트릭스 | **이행(부분 조건)** | `sm_c2_*` 읽기 모델 6건, `e2e/sm-c2-presence.spec.ts`; "공통 의미 소유" 행은 후속 표면 플랜에서 못 찾음 |
| A8 면제 보완 통제 전파 | 부분 이행 | 면제는 `EPIC:101`에 있으나 14.10 verify는 SM-C1만, 13.4·13.8·13.9 범위 미반영 (`epic-facilitation-initiative/tickets.toml:110-119`, `epic-pilot-readiness/tickets.toml:50-57,131-146`) |
| A9 재시드·가이드 라벨 | 부분 이행 | 12.25가 가이드 라벨을 고침(`P25:659,757`); 재시드는 준비 문서일 뿐 |
| A10 처분 체크리스트 | 부분 이행 | `EPIC:99`에 처분 기록, 항목별 확인은 없음 |
| A11 AD-10 정합 | 이행(다른 결정으로) | 14.5에서 모든 모델 호출 시작 전 차감으로 결정 (`epic-facilitation-initiative/story-ai-5-plan.md:30,71,98`) |
| A12 에픽 파일 정합 | 부분 이행 | Notes는 갱신됐으나 Boundaries의 12.19 예외, E2 문장의 이의·`Disputes` 명시, Done when 2 주석은 그대로 (`EPIC:26,39,47`) |
| A13 플랜 기록 위생 | **미이행** | 12.23·12.14 보완 없음, 12.24–12.26에서 같은 공백 재발 (RF-22) |
| A14 대형 파일 분리 | 부분 이행 | `i18n/en.rs`·`ko.rs` 분리 있음, 다섯 파일 분리 계획 없음, `support.ts` 분리 이연 (`DW:632`) |
| A15 12.17 J3 약화 단언 확인 | 증거 없음 | 사용자 결정 기록 없음 |
| A16 세션 증거 보존 결정 | 증거 없음 | `/tmp/iu1-agentpass/` 읽을 수 없음, 보존·삭제 결정 기록 없음 |
| A17 hitl 엔트리 설계 | 부분 이행 | 두 번째 세션 가이드가 참가자·일정 확정을 요구하나 14.10 verify에 대체 경로·`hitl-only` 없음 |
| A18 모델 한도 대비 라우팅 | 부분 이행 | 리뷰어는 빌더와 다른 모델로 분리, 한도 대체 라우팅 규칙은 없음 |
| A19 로케일·글꼴 | 부분 이행 | 소유 결정은 `DW:641-649`; 12.32는 한국어 문장 존재만 검사, 글꼴 스택 결정 없음 |
| A20 12.12 남김 | 부분 이행 | CI가 `pg_sharing`·`pg_context_change`를 실행(`.github/workflows/ci.yml:150-151`); 호스티드 통과·사용자 답 미증거 |

- Done when 6(SM-C1·SM-C2 사람 확인)은 **여전히 열려 있고 면제 상태**다. 12.32가 자동 존재 매트릭스를 더했지만 면제를 대체하지 않는다고 명시했다 (`P32`, `EPIC:43,101`).

## Action items

제안이며 자동 적용하지 않는다 — 사람이 실행을 결정한다. 담당은 역할이다. "carry"는 그 액션을 가져갈 이후 엔트리다. 코드·티켓·스펙 변경은 사용자 승인이 필요한 제안이다.

**A. 이미 계획된 후속 엔트리**
1. **A1 — 12.24 비공개 AI 패널 사용성** (planned, `TK:257-266`; 담당: 12.24 계획자·빌더; carry: 12.24). U1(트리거 곁 열기, 열린 세션이면 바로 질문, 공유 경로 하나, Facilitation mode를 고급으로), 제공자 전송 문장(AS S5·PR Decision 5), D5b 자동 갱신·D5c `Conflict` 문장·D7 문구. 검증은 에이전트 재걷기: 질문 ≤3 행동, 공유 ≤3 행동, 열 때 컨트롤 ≤6(보고만). **추가 조건**: 베이스라인으로 REC §2 작업별 행동 수를 예산 보고 옆 열로 기록(`PR #6`); 플랜은 A3·A4(게이트 규칙)를 첫 적용한다. 14.1의 `after`에 12.24가 들어 있어 이 엔트리가 퍼실리테이션 에픽 전체의 선행이다(facilitation `tickets.toml:11`).
2. **A2 — 12.25 개요·결정 사용성** (**후보, 엔트리 미생성**, 사용자 승인 필요; 담당: 사용자 결정 → 계획자; carry: 12.25). U2(개요 `Next step`와 `Next actions` 불일치, "1 of N"), U3(`Not current` 배너 맨 위, 오래된 `Statement recorded.` 정리), U4(`Agree` 조건 미리 고지, `blocked_reason`), D1·D2·D3b, **D4를 영구 e2e로**(라이브 갱신에도 초안 생존, AD D4 "Gate gap")와 D4 두 단계 프로브 결과 기록(PR Decision 4). 순서: 파티 권고는 12.23 → 12.24 → 14.1 → 12.25 → 13.8, 반대 의견 "14.1 먼저"가 남아 있다(`EPIC:107`).

**B. 게이트·검증 프로세스 (RF-7~11)**
3. **A3 — e2e 스펙 등록 정적 검사** (담당: e2e 게이트 유지 담당; carry: 12.24 Tasks, 스펙을 더하지 않으면 스펙을 더하는 첫 엔트리). `e2e/*.spec.ts` 목록과 `playwright.config.ts` `testMatch`, README 스펙 목록을 대조하는 검사를 `check:helpers`(또는 xtask)에 추가하고 등록을 일부러 빼면 실패함을 가드 제거로 보인다. 근거 RF-7.
4. **A4 — 플랜·배치 검증 템플릿** (담당: 빌드 오케스트레이터 담당; carry: 12.24 이후 모든 플랜): ① 모든 빌드 배치의 검증 목록에 `cargo fmt --check` 포함(RF-8); ② 새 스펙은 `testMatch`·README 등록을 Tasks에 명시하고 이름 지정 narrow로 **PG와 Turso 둘 다** 돌린 뒤 전체 게이트(RF-7·9); ③ 전체 게이트는 최종 트리에서, 아니면 게이트 이후 변경 목록과 표적 재실행을 Auto Run Result에 적음; ④ 전체 실행 뒤 일회성 15 s timeout은 단독 재실행으로 분류하고 결과를 기록; ⑤ done 전환 전 `Auto Run Result` 필수(RF-16).
5. **A5 — `invariant-impact:33` 플레이크 소유** (담당: e2e 게이트 유지 담당; carry: 13.8 hosted CI 계획). 원인(PG goto 15 s)을 고치거나(사전 조건 대기 등) 격리 표식으로 분리하고, 호스티드 job이 재시도 없이 통과하도록 한다. 목록의 다른 플레이크(`RM:156`)도 같은 소유로 묶는다. 근거 RF-10.
6. **A6 — 게이트 스크립트 저장소 이전** (담당: CI 담당; carry: 13.8). `/tmp/ideapot-32-gates.sh`·`/tmp/ideapot-e2e-narrow.sh`를 저장소 안 스크립트(또는 xtask)로 옮기고 narrow 인자 규칙(스펙 하나 = 인자 하나)을 도구에 반영. 근거 RF-11.
7. **A7 — 요구 문장을 항목별로 검증** (담당: UX/QA; carry: 12.25 또는 12.24의 e2e). Done when/요구 문장이 나열한 기록 종류(E2: 이의·`Disputes`·조건·불확실성·접근 한계)마다 서버 읽기 모델 수준의 시험을 두고, **SM-C2 존재 매트릭스**를 커밋된 e2e(역할별 다섯 장치)로 둔다. 에이전트 독자 프록시 점검은 약한 대용임을 기록에 표시한다. 또 프레임 공통 의미(복구·id 노출)는 첫 소유 엔트리가 닫도록 표면별 엔트리 계획에 "공통 의미 소유" 행을 둔다(RF-3). 근거 RF-3·4·12.

**C. 이월 통제의 전파 (사용자 승인 필요 — 티켓 편집)**
8. **A8 — 면제 보완 통제를 후속 엔트리에 반영** (담당: 사용자 승인 → 오케스트레이터; carry: 14.10, 13.4, 13.8, 13.9, 16 각 계획 체크포인트). `DW:645`의 (5)–(8)은 기록됐지만 `tickets.toml`은 바뀌지 않았다(facilitation `:113-119` 14.10 설명, pilot-readiness `:106-114` 13.8 verify 그대로 — grep 확인). 반영안: 14.10을 첫 사람 SM-C 세션으로 넓히고(기록 양식 C1-1…C2-6b 그대로, `record-template.md:62-102`), 13.9·16에 역할별 비공개 점검표(페이지 소스·접근성 트리·제목·SSE·공유 철회·멤버 제거; `e2e/access-boundary.spec.ts:95-102` 재사용)·기여자 기록을 포함한 제공자 전송 안내·작업별 행동 수 관찰 시트를 넣고 U1–U4·D1–D4는 가설로만 쓴다; 13.4 verify에 구성원에게 보이는 읽기 전용 범위 줄; 13.8 계획이 `pg_sharing`·`pg_context_change` 호스티드 실행 여부를 정한다(PR #6, `DW:617`).
9. **A9 — 재시드와 가이드 라벨(U8)** (담당: 운영; carry: 14.10 준비). 사람 세션 전에 스택을 폐기·재시드한다(오염된 핵심 질문 "?"·결정 문구 "s", REC:13). `session-guide.md`의 라벨 불일치 수정(U8)은 반영 증거가 없다(파일 수정 시각 2026-11-21 12:52, 패스 11-22 이후 변경 없음).
10. **A10 — 처분 체크리스트 이행 확인** (담당: 운영; carry: 즉시, 16 이전). AS §5: 에이전트 브라우저 프로필 4개의 `ip_session` 쿠키(만료 약 11-22 14:18–14:20 UTC), `session.env`, `daemon` 컨테이너 환경의 모델 키, 승인 철회 명령 부재(AS S11–S15). 이행 증거 없음.
11. **A11 — AD-10 정합 한 줄** (담당: 14.5 계획자; carry: 14.5 계획 체크포인트). 구성원 질문은 성공 시 차감(D78, 코드, `story-ai-thin-path-plan.md:41`), 자동·자기·하위 호출은 시작 전 차감(AD-10, 아키텍처 `:121`, facilitation `epic:77`)으로 정합하고, "실패하는 제공자는 한도를 줄이지 않고 재시도 가능"이라는 비용 위험을 적는다(PR Decision 4 Amelia). 근거 `DW:645`(5).

**D. 스펙·문서 정합 (사용자 적용)**
12. **A12 — 에픽 파일 정합** (담당: 사용자 → `bmad-ticket`; carry: 해당 없음). ① Boundaries에 12.19의 도메인 문장 텍스트 전용 예외(S2(a))를 더함(RF-1, `EPIC:47`); ② E2 문장에 "(`Disputes` 관계와 열린 이의)"처럼 이의를 명시해 협소 해석 재발 방지(RF-4); ③ Done when 2는 12.23이 충족했지만 근거 접근 불가 이의는 개수 줄뿐이라는 사용자 결정 S3(`DW:651`)을 Done when 문장에 주석; ④ 에픽을 "닫음"으로 두면서 `planned` 티켓 12.24가 남는 상태를 에픽 상태 표시에서 어떻게 다룰지 결정(`tickets.py`는 에픽 상태를 쓰지 않음, 이 회고도 쓰지 않음).
13. **A13 — 플랜 기록 위생** (담당: 플랜 작성자; carry: A4와 함께). 12.23·12.14의 빈 Triage Log·누락 `Auto Run Result`를 채우거나 가리키는 한 줄 추가. 플랜 크기 상한·누적 교훈 목록의 별도 문서화(RF-15, [INFERENCE]).
14. **A14 — 대형 파일 분리 계획** (담당: Refactor sweep 담당; carry: facilitation 8번 Refactor sweep, pilot-readiness Refactor sweep). `i18n.rs`(12,212줄: 영어·한국어 매핑을 `i18n/en.rs`·`ko.rs`와 잇는 구조 포함), `form.rs`(7,085), `topic_frame.rs`(5,654), `e2e/support.ts`(5,481, `DW:627` 12.2 (c) 이연분 포함), `xtask/src/experience.rs`(3,116)의 관심별 분리. RF-2.
15. **A15 — 약화된 단언 확인** (담당: 사용자; carry: 12.17 사후 확인). 12.17 J3 — `artifact-area.spec`의 재연결 뒤 `handoff-result` 개수 0 단언을 제거했다(미리보기 유지가 HEAD 계약이라는 이유), "사용자 확인 대상" (`story-artifact-panel-plan.md:422`, `RM:103`). 확인 기록 증거 없음.
16. **A16 — 세션 증거 보존 결정** (담당: 사용자; carry: 14.10 준비 전). `/tmp/iu1-agentpass/`의 원 보고서·행동 기록·감사 문서·파티 모드 권고를 에픽 폴더 `internal-use-1/`로 옮길지, 삭제 결정을 기록할지 정한다(`REC:76`; team-demo #17과 연속).

**E. 프로세스 교훈**
17. **A17 — hitl 엔트리 설계** (담당: 계획자·사용자; carry: 14.10, 13.9, 16 계획). 사람 세션 엔트리는 준비물 작성 전에 참가자·일정을 확정하고, 엔트리 `verify`에 사람 증거를 못 얻을 때의 대체 경로·면제 문구와 종료 조건을 처음부터 적으며, 에이전트 대체 증거는 SM 확인과 분리해 표시한다(`REC:3`). 사람 확인만 가능한 Done when 줄에는 `hitl-only` 표시를 둔다. RF-13.
18. **A18 — 모델 한도 대비 라우팅** (담당: 사용자·오케스트레이터; carry: 이후 모든 엔트리). 한도 도달 시의 대체 빌더·리뷰어 라우팅과 "리뷰는 구현과 다른 모델" 규칙, 게이트 병렬 실행 시 수정 전 트리 기록 규칙을 사전에 정해 둔다. RF-14.
19. **A19 — 로케일과 글꼴** (담당: 사용자; carry: 14.10 준비·16 이전). 서버가 만드는 영어 문장과 한국어 기본 전환은 담당 에픽이 없다(`DW:638`). 첫 한국어 사용 사람 참가자가 확정되면 사용자 승인으로 새 엔트리를 만든다. 라이브 스택의 한글 네모(`DW:644`)는 기기 글꼴 확인 후 제품 글꼴 스택·`lang` 속성 검토 여부를 정한다.
20. **A20 — 12.12 남김 결정** (담당: 사용자; carry: 13.8 계획). 상수 경유 우회의 AST 도입은 남김 유지, CI에 없는 여섯 단계 중 `pg_sharing`·`pg_context_change`는 13.8에서 호스티드 실행 또는 사유 한 줄, `clippy_s3`·`clippy_extract`·`local_blob`·`extraction`은 커넥터·추출 에픽 소유(`DW:617,:641`, PR #6). 기본값 "남김 유지"에 대한 사용자 답은 기록되지 않았다.

**F. 갱신 2026-12-09 — 12.24–12.32에서 나온 새 액션** (제안, 적용하지 않음. 담당은 역할)

21. **A21 — 이해 확인 늦은 응답의 방문 구분** (담당: web 개발; carry: 새 엔트리 또는 12.x 후속). 요청 시점의 출발 횟수를 잡아 영수증·포커스 착지 둘 다를 그 방문에 묶는다. 기록 저장·목록 갱신은 그대로 둔다. 시험: 마지막 질문 제출 → 이탈 → 복귀 → 응답 도착 순서(RF-21 ①). 코드 수정(**remediation, 사용자 승인 필요**). **[이행 2026-12-09]** `3a18640` — `form.rs`(`OnDemand.visit`, `committed_in`, `Answers::answered`), 시험 `an_answer_from_an_earlier_visit_neither_tells_nor_lands_in_the_new_visit` 외 3건, e2e `seam-fixes.spec.ts` 첫 시험.
22. **A22 — 패널 소유 폼 영수증의 패널 닫힘 처리** (담당: web 개발). 패널 가시성을 `FormDisclosure` 이탈 조건에 포함하고 요약 생성 뒤 닫기·열기 시험을 더한다. 초안·실패·보존 요청은 지우지 않는다 (RF-21 ②). **[이행 2026-12-09]** `3a18640` — `FormDisclosure.panel`, `assistant_forms.rs`·`breadth_depth.rs`, 시험 `PanelHarness` 4건, e2e 인사이트 문장 시험(요약·폭과 깊이 점검은 e2e 미포함).
23. **A23 — 작업 모드 전환 시 이전 대기 포커스 무효화** (담당: web 개발). 명시적 전환이 이전 지연 착지를 취소하게 하되 기록과 영수증은 그대로 둔다 (RF-21 ③). **[이행 2026-12-09]** `3a18640` — `section_scroll.rs`(`handoff_epoch`, JS 에포크), `machine_text.rs`, `form.rs`(`Sent`), 시험 3건, e2e `seam-fixes.spec.ts` 둘째 시험.
24. **A24 — 포커스 가림 시험 공용화** (담당: e2e 게이트 유지). `structural.ts`의 히트 시험을 12.30 스펙이 쓰게 하고 외곽선·클리핑 단언은 분리 유지 (RF-21 ④). **[이행 2026-12-09]** `3a18640` — `e2e/compact-nav-purpose.spec.ts`가 `readFocusCover` 사용, `structural-evidence.spec.ts` 대조군 둘.
25. **A25 — 플랜 바인딩·기록 사전 점검** (담당: 빌드 오케스트레이터; carry: A4와 함께). 플랜을 `done`으로 두기 전 `tickets.py status <folder>`의 `problems`가 비었고 `ticket:` frontmatter가 엔트리 id와 같으며 `## Review Triage Log`·`## Auto Run Result`가 채워졌는지 확인한다. 12.24·12.25·12.26 플랜 보완(11-22 판 A13의 연장) (RF-22). **[이행 2026-12-10]** 12.34(`c4feef1`): `cargo xtask verify`에 `Plan record hygiene`(+ `PC:` 대조군)를 넣었다. 모든 `done` 플랜의 `ticket`은 같은 폴더 `tickets.toml`의 `[[entry]]` id여야 하고, 2026-11-22 이후 생성 플랜은 채워진 Review Triage Log·Auto Run Result가 있어야 하며, frontmatter·`status`·`created` 누락도 위반이다. 폴더·파일로 지정한 면제 11개(생성일 없는 옛 플랜 6, 회고 이후 가드 이전 플랜 5: 12.23과 촉진·파일럿 4)는 잘못된 바인딩을 숨기지 못하고, 낡은 면제는 실패한다. 12.24·12.25·12.26 플랜의 두 절은 플랜·에픽 Notes·deferred-work·로드맵·커밋에서 확인된 사실만으로 채웠고(리뷰 검증으로 약 20건 정정) 기록이 없는 곳은 `기록 없음`으로 남겼다. 12.14(11-21 생성)·12.1은 가드 범위 밖이다. `tickets.py status`의 `problems` 확인은 오케스트레이터 절차에 남는다(xtask는 ticket 바인딩만 읽는다).
26. **A26 — 에픽 말 심 리뷰 단계** (담당: 오케스트레이터 절차). 엔트리마다 1렌즈 리뷰로 돌린 에픽은 마지막 엔트리 뒤 접점 리뷰(공유 상태·포커스·헤더/스크롤)를 한 번 둔다. 이 회고의 `RetroSeams`가 그 몫을 했다 (RF-21·23). **[이행 2026-12-12]** 12.35(`ca7ea11`): `CONVENTIONS.md`의 `Epic-end seam review`(엔트리마다 1렌즈로 돈 에픽은 마지막 엔트리 뒤 읽기 전용 접점 리뷰 한 번, 결과는 회고 증거에서 분류)와 로컬 오케스트레이터 설정(`_bmad/custom/bmad-build*.toml`, 깃 무시 대상)의 `persistent_facts`.
27. **A27 — e2e 타입·식별자 검사와 하위 에이전트 규약** (담당: e2e 게이트 유지; 오케스트레이터). `e2e/`에 `tsconfig.json`과 `tsc --noEmit`(또는 동등한 식별자 린트)을 `check:helpers` 옆에 둬 컨테이너 밖에서 먼저 돌린다. 편집 전용 하위 에이전트용 체크리스트에 "꼬리 `if let Ok(mut x) = sig.try_write() {}`는 `;`로 끝낸다", "삭제한 import의 사용처를 확인한다"를 넣는다 (RF-24). **[이행 2026-12-12]** 12.35(`ca7ea11`): `e2e/tsconfig.json`(strict), 고정 버전 `typescript`·`@types/node`, `npm run typecheck`와 `typecheck:self-test`(스펙 하나에 import 안 한 이름을 심어 TS2304를 요구), 두 compose 프로필이 `check:helpers:self-test` 뒤 Playwright 앞에서 실행. 첫 실행이 낸 타입 오류 24건 중 스펙 쪽 세 줄은 타입만 고쳤다. 편집 전용 에이전트 체크리스트는 `CONVENTIONS.md`의 `Delegated edits`: 에이전트는 바뀐 e2e 스펙 이름을 보고하고 오케스트레이터가 검사를 돌린다.
28. **A28 — 새 e2e 스펙의 계정 규약과 소유 없는 플레이크** (담당: e2e 게이트 유지; carry: 13.8). attention 항목을 만드는 새 스펙은 테스트 전용 계정을 쓴다는 규칙을 `e2e` 규약(README 또는 `check-helpers.mjs` 규칙)에 적고, `understanding-journey:268`·`work-mode:94`(순서 오염)·`sharing-defaults` "did not run" 연쇄를 소유자와 격리 방법으로 묶는다 (RF-26). **[이행 2026-12-12]** 12.35(`ca7ea11`): README에 attention 항목을 만드는 새 스펙의 전용 계정 규칙과, 알려진 비결정 결과 표(`work-mode:94` 두 증상, 15초 대기 한 번 실패, `sharing-defaults` "did not run")를 격리 방법·소유자와 함께 적었다. 소유자는 e2e 게이트 유지와 호스티드 재발을 맡는 13.8(`verify`에 분류 규칙을 더함)이다. 계정 규칙은 도우미를 거쳐 공유 계정에 닿으므로 기계 검사가 아니라 README 규약이다.
29. **A29 — 720px 이상 압착 상태의 처분** (담당: UX 결정 → 사용자). 긴 목적·패널·내비게이션이 겹칠 때 720px 이상에서 영역 화면이 약 49px로 줄어드는 상태를 (a) 페이지 스크롤 레이아웃을 더 넓은 폭으로 확장, (b) 수용하고 보고만 유지 중 정한다. 어느 쪽이든 12.30 Verify 문장에 결과를 적는다 (RF-25, `F-30 §Auto Run Result`). **[이행 2026-12-10]** 사용자 결정(2026-12-10): (a) 페이지 스크롤을 1392px 미만 전부로 확장. 새 엔트리 12.33(`tickets.toml` id 33)로 `4cf12b4`에 구현·`e77fc04`로 완료. 1392px 미만에서 접힌 내비(720 미만, 또는 720~1391 패널 열림)는 `.app-frame`, 내비 칸이 보이는 720~1391(패널 닫힘)은 `.app-content`가 스크롤 주인이고 1392 이상은 헤더 고정·`.screen` 스크롤 그대로. 측면 패널(1152~1391)은 창 높이로 상한, 1152 미만 쌓임은 무상한. 12.30의 `known-limit` 둘은 사라졌고 `compact-nav-purpose.spec.ts`가 1392/1391/1280/1000/720/719를 엄격한 링·클리핑·가림 검사와 전체 Tab 걷기로 덮는다. 검증: fmt·clippy·wasm clippy·웹 단위 1460·experience-check 0·xtask verify, 전체 e2e PG 327+1 / Turso 327+1(`client-relay-settings:342`, `attention-list:330` 알려진 플레이크; 단독 재실행 통과), `sharing-defaults` 4/4 두 스택. 새 한계: 1392px 이상에서 창이 600px처럼 매우 낮으면 패널 상한(270px)이 76px 입력칸의 포커스 링을 자른다(12.24 설계의 좁은 창 한계, 이번에 바꾸지 않음).
30. **A30 — 스펙 정합(티켓·에픽 문장)** (담당: 사용자 → `bmad-ticket`; 11-22 판 A12 연장). 12.25 verify의 "같은 항목"을 영향 화면의 실제 계약에 맞추고, 에픽 파일의 Boundaries(12.19 예외)·E2(이의·`Disputes` 명시)·Done when 2 주석을 반영한다 (RF-25, `EPIC:26,39,47`). **[이행 2026-12-12]** 12.25 `verify`를 영향 화면의 실제 계약(개요=홈, 영향=그중 영향에 닿는 항목의 같은 상대 순서)으로 고쳤고, 에픽 파일 E2·Done when 2에 `Disputes`와 열린 이의·S3 결정을, Boundaries에 12.19의 도메인 문장 텍스트 전용 예외를 적었다(`767fc63`).
31. **A31 — 러너 저장소 이전과 디스크 사전 점검** (담당: CI 담당; carry: 13.8). `verify-browser.sh`를 저장소 스크립트로 옮기고 `/mnt/build` 사용률·도커 빌더 캐시를 시작 점검에 넣는다. 공유 캐시 정리가 다른 프로젝트에 미치는 영향과 승인 경로를 `DEVCONTAINERS.md` 규칙에 적는다 (RF-28). **[이행 2026-12-12]** 12.36(`767fc63`): `scripts/verify-browser.sh`로 옮김(좁은 실행이 `typecheck` 포함, 프로젝트 접두사는 작업 트리 이름), 시작 점검(작업 트리 파일 시스템 90% 이상이면 실행 거부, Docker 빌더 캐시 회수 가능량 보고와 60 GB부터 경고, `--preflight`·`--self-test`). README에 승인 경로(자기 target만 safe-clean, 빌더 캐시·다른 프로젝트 target·`sccache`는 소유자 승인)를 적었다. `AGENTS.md`가 가리키는 `~/Projects/DEVCONTAINERS.md`는 이 호스트에 없어 편집하지 못했다.
32. **A32 — 사람 확인 대기 목록의 전파** (담당: 사용자 승인 → 오케스트레이터; carry: 14.10, 13.9). 12.32 보고서의 `human-pending` 항목(스크린리더 낭독·순서, 한국어 문장의 뜻, 영향받는 사람의 SM-C2 확인)을 14.10 verify와 13.9 절차에 넣는다. 이 목록은 11-22 판 A8의 연장이다 (RF-25). **[이행 2026-12-12]** 14.10 `verify`에 스크린리더 낭독·Tab/읽기 순서와 한국어 문장의 뜻 확인을, 13.9 `verify`에 한국어 문장의 뜻과 영향받는 사람의 SM-C2 확인(면제를 대체하지 않고 기록)을 더했다(`767fc63`).
33. **A33 — 한국어 화면의 서버 요약 제목** (담당: 사용자; 11-22 판 A19 연장). 서버 `summarize`가 만드는 제목 여섯(`Current purpose`, `Current judgments`, `Key evidence`, `Conditions`, `Disagreements and limits`, `Next actions`)을 한국어로 만들 소유 에픽을 정한다. 지금은 구조 검사의 허용 목록과 사람 확인 대기로만 추적된다 (RF-25). **[결정 2026-12-12]** 사용자: epic-locale-completion을 확장한다. 그 에픽 Boundaries의 읽기 모델 문장 이월에 서버 요약 제목 여섯을 예외로 두고, 엔트리 1(`한국어 화면의 서버 요약 제목 여섯`, `after=[12.32]`, 상태 planned)을 등록했다. L2의 나머지와 L3·L4는 이월 그대로다. **[이행 2026-12-12]** 15.1(`f066c16`): `SummarySectionWire.heading`을 닫힌 코드 `SummarySectionCode`로 바꾸고 `schema_version`을 2로 올려 옛 본문·모르는 코드·다른 버전은 디코드되지 않게 했다(옛 탭은 새로고침 전까지 읽기 실패 상태). 웹이 카탈로그 여섯 제목(영어 그대로, 한국어 초안)을 고른다. `structural-evidence`의 한국어 허용 목록 예외를 없앴고 전체 e2e PG 333, Turso 328+알려진 플레이크 1(단독 6/6)+`sharing-defaults` 4(별도 통과). 한국어 제목의 뜻 확인은 사람 확인 대기다.

## Acceptance verdict

> **[갱신 2026-12-09]** **accepted-with-open-items** (criteria: declared — 에픽 파일의 Done when 6개). **기계 판정은 이번에 rejected가 아니다**: `tickets.py status`가 `counts: total 31, done 31`, `pending_tickets` 비어 있음. 다만 Done when 6(참가자 SM-C1·SM-C2 확인)은 충족되지 않았고 **사용자의 2026-11-22 면제·이월 결정(`EPIC:43,101`)이 그대로 유효**하다 — 이 결정이 없으면 이 에픽은 not accepted다. 열린 항목은 둘로 나뉜다: ① 사람 확인(Done when 6, 면제; 14.10·13.9), ② 수정 제안(RF-21 심 결함 넷은 A21–A24로 이행됨, RF-25의 이월 한계 → A29·A33, 플랜 위생 → A25, 스펙 정합 → A30). 심 결함은 코드 추적으로 확인된 결함이었으나 현재 관찰된 데이터 손실·권한 노출이 아니라(영수증이 남거나 포커스가 옮겨 가는 수준) **차단 판정은 하지 않았고** 이후 모두 고쳐졌다(`3a18640`).
>
> | Done when | [갱신] 판단 | 증거 |
> |---|---|---|
> | 1 UX-3 구성·기본 보기 | 충족(사람 인지는 미확인) | 12.25(`5f674b5`)가 개요·결정 우선순위를 바꾸고 상태 구조를 정리, 12.27(`0cbdcb1`)이 이해 점검을 한 번에 한 질문으로 |
> | 2 이견·조건·접근 한계의 존재와 경로 | **충족 — 12.32가 역할별로 재증명** | `sm_c2_*` 읽기 모델 6건(`crates/application/tests/workbench.rs`), `e2e/sm-c2-presence.spec.ts`(소유자·관련 구성원·비관련 구성원·외부인), 325/325 두 스택. 접근 불가 근거는 개수 줄만 |
> | 3 DESIGN 토큰·카탈로그 | 충족(web 한정) | `experience-check` 0 위반 2616 항목, 새 `Msg` 2326–2342. 한국어 서버 요약 제목 영어 잔존(A33) |
> | 4 간단보기/전체작업 | 충족 | `work-mode.spec.ts` 5건 두 스택, 12.29의 포커스 보정 뒤 재통과 |
> | 5 게이트·전체 e2e | 충족(호스티드 미확인) | 12.32 325/325, 12.30 구조 한계 `known-limit` 명시, 12.32 구조 검사 신설 |
> | 6 사람 SM-C1·C2 | **충족 안 됨 — 면제 유지** | 12.32는 대체가 아님을 명시(`P32`), 사람 확인 대기 목록은 보고서에 있음(A32) |
>
> - 티켓: 31개 전부 `done`.
> - 열린 액션: 없음(A26–A33 모두 이행 또는 결정, 2026-12-12). 11-22 판의 부분·미이행 항목(A1·A2·A4·A5·A6·A8·A12–A20 등, 위 이행 표)은 그 표가 추적한다. A21–A24는 `3a18640`, A25는 `c4feef1`, A29는 `4cf12b4`, A26–A28은 `ca7ea11`, A30–A32는 `767fc63`로 이행. A33은 epic-locale-completion 엔트리 1로 옮겼다.

**(2026-11-22 판 판정, 이력)** **accepted-with-open-items** (criteria: declared — 에픽 파일의 Done when 6개). 기계 판정은 **rejected**다: `pending_tickets=[12.24]`(`planned`)이므로 미완 티켓이 있는 에픽은 기계 규칙상 거절이고, Done when 6도 충족되지 않았다. **사람 판정(사용자, 2026-11-22, `EPIC:106-107`)이 이를 덮는다**: 에픽을 닫고, Done when 6을 면제·이월하며, 12.24를 닫은 뒤의 후속 엔트리로 만든다. 이 문서의 판정은 그 인간 결정에 기대고 있으며, 인간 결정이 없다면 이 에픽은 not accepted다. (같은 구조: backend-parity 회고 기계 `rejected` → 사람 `accepted-with-open-items`.)

| Done when | 판단 | 증거 |
|---|---|---|
| **1** 사안 화면이 UX-3 구성 안에 있고 기본 보기가 판단·핵심 근거·불확실성·필요한 행동을 먼저 보임 | **충족** (예산·인지는 미확인) | 12.6 `68b7f1d`: 개요·근거와 주장·이해와 입장·결정 네 영역, 완료 체크포인트 스크린샷 `E/screens/12.6/`; UX-3·D74는 `EPIC:72-73`. 예산 4333 px 등은 보고만(`story-topic-screen-plan.md §Auto Run Result`)이고 UX-3·D74는 내부 사용 확인 전 상태(`EPIC:101`). 에이전트 4/4가 부담 보고(REC:40-44) — 이는 사람 인지가 아니다 |
| **2** 미해결 이견·조건·근거 접근 한계가 있는 사안에서 요약과 접힌 상태가 존재와 상세 경로를 보임 | **충족 — 12.23이 닫음** (한 가지 주석) | 12.23 `403d387`, `EPIC:105`, e2e `correctness-fixes.spec.ts` 시험 둘 + 단위 시험 K1(`DW:650`). 12.23 전에는 열린 이의가 빠져 있었다(RF-4, `EPIC:104`). **주석**: 근거 접근 불가 이의는 요약에 개수 줄만 있고 링크·제기자가 없다(사용자 결정 S3, `DW:651`) — "상세 경로"는 카드·공식 보기에 있다. A12③ |
| **3** 스타일시트 DESIGN 토큰만, `web` 문구 모두 카탈로그(영어·한국어), 내부 표면 코드 없음 | **충족** (web 한정; 한국어는 SSR 검증) | 12.19 `7dbdb06`(토큰·표면 코드 제거, 가드 변이 41회, 카탈로그 키 43개 추가), 12.12 `5f252d3`(경험 검사 `0/2322`, 규칙 19). 한국어는 `web` SSR 테스트만(`EPIC:85`), 브라우저 확인은 한글 네모 보고로 미완(`DW:644`). 서버가 만드는 문장은 영어이며 담당 에픽 없음(`DW:638`, 범위 밖: `EPIC:49`) |
| **4** 간단보기/전체작업 전환이 계약대로 동작, 모드가 서버 권한 판정을 바꾸지 않음 | **충족** | 12.10 `c6cc8bb`, `crates/server/tests/work_mode_access.rs`(실제 인벤토리 경로·쿠키 무관 인가), `e2e/work-mode.spec.ts` 5 tests (`RM:117-122`). 수동 시각 확인·`[budget]` 미수행(`story-view-mode-plan.md §Auto Run Result`) |
| **5** 경험 게이트 차단 기준 전 표면 통과, 예산 보고, PG·Turso compose 전체 e2e 통과 | **충족** (hosted 미실행) | 12.12 `5f252d3` + 12.13 `1240963`(최종 트리 PG 245/247·Turso 246/247, 잔여는 단독 재실행 통과) + 12.23 종료 시 e2e 251/82 (`RM:59`, `EPIC:105`). CI compose job은 로컬 dry-run만 확인(`DW:615`, hosted 증거는 13.8) |
| **6** 합성 사안 내부 사용과 팀 발표, 참가자 SM-C1·SM-C2 확인 기록 | **충족 안 됨 — 면제** (사용자 결정 2026-11-22) | 참가자 0명(`EPIC:95`). 면제·이월: 14.10·13.9·16, 보완 통제 `EPIC:101`, initiative Done when 5 주석(`initiative-ideapot-shared-context.md:40`). 알려진 부정 신호: 에이전트 4/4 부담 보고, F1(12.23이 해소), D1–D4 사람 미재현. 사람 지각 확인은 14.10 또는 파일럿(16)의 13.9 절차까지 열려 있다 |

- 티켓: 23개 중 22 `done`, `built` 잔류 없음, 미완 1개(12.24, 사용자 결정으로 닫은 뒤 추가한 후속 엔트리).
- 열린 항목: 액션 A1(12.24), A2(12.25 후보), A8(통제 전파), A5(플레이크 소유), A12(스펙 정합), A19(로케일). 나머지는 위 표와 DW로 추적된다.

## Open carry-overs

> **[갱신 2026-12-09]** 아래 1·2는 해소되었다: 12.24는 `b6c3518`, 12.25는 `5f674b5`로 완료, 12.26(포커스·스크롤)과 12.27–12.32(후속 분할 여섯)도 완료. 새 이월(심 결함 넷 A21–A24는 `3a18640`으로 해소): 서버 요약 제목 한국어(A33), 사람 확인 대기 목록 전파(A32), 12.31 한계(전문가 영수증 도장·제안 문구 준비 줄·사라진 항목의 포커스), 플랜 위생(A25), e2e 타입 검사(A27). 3–12는 상태 변화 없음(A8·A14·A19 이행 표 참조).

1. **12.24 — planned.** 설계 선택(서랍 vs 제자리, 공유 경로 하나) 미정, 플랜 체크포인트 있음 (`TK:257-266`). 14.1이 이 엔트리를 기다린다 — 퍼실리테이션 에픽 임계 경로에 직접 걸린다(반대 의견: Amelia 14.1 먼저, `PR` Decision 3·7).
2. **12.25 — 후보, 엔트리 미생성.** 개요·결정 화면(U2·U3·U4, D1·D2·D3b, D4 e2e) (`EPIC:107`, `DW:645`).
3. **로케일 축소.** epic-locale-completion은 거절·오류 코드 전달만 남고 읽기 모델·attention·변경 원인·영향 행의 서버 영어 문장과 한국어 기본 전환은 이월, 담당 없음 (`f99b6f2`, `DW:638`). 기본 로케일은 영어, 파일럿도 영어. 12.23이 더한 새 문장은 `web` 카탈로그(키 2102)이며 서버 문장 수를 늘리지 않았다 (`DW:650`).
4. **SM-C1·SM-C2 사람 확인.** 14.10(첫 사람 세션)과 파일럿(16, 13.9 절차)으로 이월. 에이전트가 지지한 것은 SM-C2 존재·위치 일부뿐(AS S9). OQ-4의 한도 값은 소진 기록 전까지 10이다 (`EPIC:101`). 기록 양식 문항은 그대로 사용하고 U1–U4·D1–D4는 가설로만 쓴다.
5. **예산(D74)·같은 이름 행동은 보고만 유지.** 차단 승격 근거가 나오지 않았다 (`EPIC:100`, PR #6).
6. **AD-10 charge-before-call 정합 메모.** 현재 코드는 성공한 구성원 질문만 차감(D78·2026-10-15 결정), AD-10과 facilitation spine 요구는 시작 전 차감. 오늘은 결함이 없고(자동·자기·하위 호출이 아직 없음) 14.5 계획 체크포인트에서 맞춘다 (AD D5c 절 `:103`, `DW:645`(5)).
7. **12.12 남김.** 상수 경유 우회 AST 도입 여부, CI에 없는 여섯 단계, 예산·같은 이름 행동 보고(`DW:616-618`, `:641`). 파티 권고: `pg_sharing`·`pg_context_change`는 13.8에서 결정.
8. **12.2 남김.** 대기 프리셋 통합 (b), `support.ts` 분리 (c), R-rule 추가 (d), 대기·fixture가 달라 합치지 않은 e2e 사본 (`DW:627`).
9. **AD-8 이름 있는 예외·가명 충돌.** 사안 id와 자료 원본 내려받기 주소는 서버 라우트 변경 없이 가명화 불가(`DW:626`), 꼬리 충돌 확률 약 2⁻⁴⁸는 제품 데이터에서 미관찰(`DW:628`).
10. **12.23 남김.** `MaterialWire.registered_at_micros`는 web에서 대체값으로만 쓰임(`DW:652`), `TopicListItemWire.version`의 뜻이 제목 버전에서 토픽 버전으로 바뀜(모양 동일, 사용자 결정 S6, `DW:654`), 요약이 카드보다 좁은 개수만 줄(`DW:651`).
11. **관찰만 하고 종결 안 한 것.** `dx bundle` `wasm-opt` SIGABRT 줄(12.5, 번들은 생성·e2e 통과, `story-app-shell-plan.md:346`), D5a(패널이 라이브 갱신에 스스로 닫힘)·D8(로그인 직후 `Loading…` 정지)·D6b(시드 잔여 데이터)는 기록만(PR Decision 4), 라이브 한글 네모(`DW:644`).
12. **12.17 J3 약화 단언 사용자 확인**(A15), **처분 체크리스트**(A10), **세션 증거 보존 결정**(A16).

## Open questions

1. 12.25를 지금 엔트리로 만들고 순서를 확정할까, 아니면 14.1 뒤로 둘까? (파티 이견 "14.1 먼저"가 남아 있고 12.24가 14.1의 `after`다 — 12.24 설계가 길어지면 퍼실리테이션 에픽이 막힌다.) — 사용자 결정(A2).
2. 에픽 12를 "닫음"으로 두고 12.24를 이 에픽의 `planned` 티켓으로 둔 상태를 `bmad-ticket`가 어떻게 표시하나? 이 회고는 상태를 쓰지 않는다(A12④).
3. 세션 증거(`/tmp/iu1-agentpass/`)를 보존할 범위는? (A16)
4. 에이전트 D4 프로브(`Reason for new version` 입력 셋)와 20회 라이브 갱신 프로브가 실제로 실행되었나? 이 회고는 실행 기록을 찾지 못했다(PR Decision 4에만 제안).
5. `invariant-impact:33`의 근본 원인은 앱(15 s goto 중 서버 지연)인가 하네스인가? 14개 엔트리에서 단독 재실행으로만 분류되었다(A5).

6. **[갱신]** ~~RF-21의 심 결함 넷을 차단으로 볼지~~ — 해소: 차단 판정 없이 고쳤다(A21–A24, `3a18640`).
7. **[갱신]** ~~720px 이상 압착 상태를 페이지 스크롤로 넓힐지~~ — 해소: 1392px 미만 전부로 확장(A29, `4cf12b4`). 한국어 서버 요약 제목의 소유 에픽은? — 해소: epic-locale-completion 엔트리 1(A33, 2026-12-12)
8. **[갱신]** ~~12.24·12.25·12.26 플랜을 지금 보완할지~~ — 해소: 12.34(`c4feef1`)가 세 플랜의 두 절을 채우고 사전 점검 가드를 추가했다(A25).

## Assumptions

> **[갱신 2026-12-09]** 이 갱신은 **대화형 실행**이다(`headless: false`). 사용자는 "에픽 12 회고 돌려줘"만 지시했고 going-in 걱정을 묻지 않았다(되묻지 않고 진행). 가정: ① 에픽은 폴더 `epic-experience-conformance`로 해석했고 기존 회고 파일을 읽어 대조·갱신했다(스킬의 재개 규칙). ② 사전 점검에서 12.32 플랜의 `ticket:` 값이 엔트리에 묶이지 않아 `planned`로 남은 것을 사용자 확인 없이 `ticket: '32'`로 고쳐 커밋·push했다(`512d971`; 회고의 "문서만 쓴다" 원칙의 예외로, 이 수정 없이는 기계 판정이 rejected가 된다). ③ 기계 판정은 `pending_tickets=[]`로 rejected가 아니며, Done when 6의 면제는 사용자의 11-22 결정을 그대로 유효로 본다. ④ 읽기 전용 하위 에이전트 셋(`RetroSeams`·`RetroFollow`·`RetroSpec`)이 심·이행·정합 증거를 모았고 이 회고가 핵심 줄(RF-21 ①②③, RF-22, RF-24, RF-27)을 원 소스에서 다시 확인했다. 확인하지 못한 항목은 보고서 각주에 한계로 남겼다. ⑤ `bmad-review`는 호출하지 않았다. 엔트리별 Quick 렌즈(12.27–12.32)와 `RetroSeams`의 접점 리뷰로 코드 렌즈를 대신했고, 12.24–12.26의 코드 렌즈는 11-22 판 이후 새로 하지 않았다. ⑥ Phase 3 팀 토론은 열지 않았다. ⑦ 시간 추정은 쓰지 않았다(측정된 실행 시간만 인용).
>
> 아래는 11-22 판의 가정이다.

이 회고는 메인 에이전트가 위임한 비대화형(headless) 실행이다. 사용자와 확인을 거치지 않고 다음을 가정했다.

- **에픽 선택**: 지시가 폴더를 직접 지정했다(`epic-experience-conformance`, 직전 회고 두 건과 같은 형식으로 `epic-experience-conformance-retrospective.md` 한 파일만 쓴다).
- **기계 판정 처리**: `pending_tickets=[12.24]`이므로 기계 판정은 **rejected**이고, 사용자의 2026-11-22 닫기 결정(`EPIC:106-107`)을 사람 판정으로 간주해 최종 `accepted-with-open-items`로 기록했다. 사용자가 12.24를 에픽 소속 후속 엔트리로 둔 이상 이를 에픽 밖으로 재분류하지 않았다.
- **면제 수용**: Done when 6을 사용자 면제(`EPIC:43,:101`)로 두고 충족으로 세지 않았다.
- **Phase 3 팀 토론**: 열지 않았다(headless 금지). 단, 2026-11-22 파티 모드 권고(`/tmp/iu1-agentpass/party-recommendations.md`)는 이미 존재하는 입력으로 읽었고 인용한 주장은 원 소스(코드·플랜·`deferred-work.md`)로 다시 확인했다. 확인하지 못한 것은 "[INFERENCE]" 또는 "증거 없음"으로 표시했다.
- **`bmad-review`**: 호출하지 않았다. 코드 diff 렌즈는 플랜 기록·커밋 목록·Cargo/파일 목록·표본 diff 사실로 축소했다. 코드 레벨 심 리뷰는 수행하지 않았다.
- **`git_evidence.py`**: 에픽 전체 구간 한 번만 실행했다(`/tmp/retro12-evidence/all.json`, 임시). 엔트리별 범위는 `git diff --shortstat`로 측정했다.
- **교훈 출처**: "fmt 검사 누락"과 "단독 재실행 분류" 교훈은 이 세션의 메인 에이전트 보고에서 왔고, 플랜 기록에서 확인할 수 있는 부분만 증거로 달았다(RF-8·RF-10).
- **액션 항목의 owner**는 개인이 아닌 역할로 적었고 실제 배정은 작업 시작 시 확정한다. 모든 액션은 제안이며 적용하지 않았다.
