---
epic: epic-experience-conformance
date: '2026-11-22'
verdict: accepted-with-open-items
criteria: declared
headless: true
---

# 회고 — epic-experience-conformance (에픽 12, 경험 정합)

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

## Previous-retro follow-through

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

## Acceptance verdict

**accepted-with-open-items** (criteria: declared — 에픽 파일의 Done when 6개). 기계 판정은 **rejected**다: `pending_tickets=[12.24]`(`planned`)이므로 미완 티켓이 있는 에픽은 기계 규칙상 거절이고, Done when 6도 충족되지 않았다. **사람 판정(사용자, 2026-11-22, `EPIC:106-107`)이 이를 덮는다**: 에픽을 닫고, Done when 6을 면제·이월하며, 12.24를 닫은 뒤의 후속 엔트리로 만든다. 이 문서의 판정은 그 인간 결정에 기대고 있으며, 인간 결정이 없다면 이 에픽은 not accepted다. (같은 구조: backend-parity 회고 기계 `rejected` → 사람 `accepted-with-open-items`.)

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

## Assumptions

이 회고는 메인 에이전트가 위임한 비대화형(headless) 실행이다. 사용자와 확인을 거치지 않고 다음을 가정했다.

- **에픽 선택**: 지시가 폴더를 직접 지정했다(`epic-experience-conformance`, 직전 회고 두 건과 같은 형식으로 `epic-experience-conformance-retrospective.md` 한 파일만 쓴다).
- **기계 판정 처리**: `pending_tickets=[12.24]`이므로 기계 판정은 **rejected**이고, 사용자의 2026-11-22 닫기 결정(`EPIC:106-107`)을 사람 판정으로 간주해 최종 `accepted-with-open-items`로 기록했다. 사용자가 12.24를 에픽 소속 후속 엔트리로 둔 이상 이를 에픽 밖으로 재분류하지 않았다.
- **면제 수용**: Done when 6을 사용자 면제(`EPIC:43,:101`)로 두고 충족으로 세지 않았다.
- **Phase 3 팀 토론**: 열지 않았다(headless 금지). 단, 2026-11-22 파티 모드 권고(`/tmp/iu1-agentpass/party-recommendations.md`)는 이미 존재하는 입력으로 읽었고 인용한 주장은 원 소스(코드·플랜·`deferred-work.md`)로 다시 확인했다. 확인하지 못한 것은 "[INFERENCE]" 또는 "증거 없음"으로 표시했다.
- **`bmad-review`**: 호출하지 않았다. 코드 diff 렌즈는 플랜 기록·커밋 목록·Cargo/파일 목록·표본 diff 사실로 축소했다. 코드 레벨 심 리뷰는 수행하지 않았다.
- **`git_evidence.py`**: 에픽 전체 구간 한 번만 실행했다(`/tmp/retro12-evidence/all.json`, 임시). 엔트리별 범위는 `git diff --shortstat`로 측정했다.
- **교훈 출처**: "fmt 검사 누락"과 "단독 재실행 분류" 교훈은 이 세션의 메인 에이전트 보고에서 왔고, 플랜 기록에서 확인할 수 있는 부분만 증거로 달았다(RF-8·RF-10).
- **액션 항목의 owner**는 개인이 아닌 역할로 적었고 실제 배정은 작업 시작 시 확정한다. 모든 액션은 제안이며 적용하지 않았다.
