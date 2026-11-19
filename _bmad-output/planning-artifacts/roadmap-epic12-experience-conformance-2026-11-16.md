# 에픽 12 experience-conformance — 다중 세션 로드맵·이행 기록

> 작성: 2026-11-16 (HEAD `d14654e`, 브랜치 `feat/epic3-inputs-and-change`)
> 위치: `_bmad-output/initiative-ideapot-shared-context/epic-experience-conformance/` (계획·tickets.toml)
> 목적: 세션을 넘어 진행 상황·잔여 작업·재개 절차를 한 곳에서 확인한다. 토큰 quota가 회복되면 §7부터 재개.

---

## 1. 그랜드 로드맵 (initiative → epic → ticket)

```
initiative-ideapot-shared-context
├── (완료 에픽들: inputs-and-change, officialization-and-impact, client-relay, artifacts-and-handoff,
│   connector-inputs 11.1–11.3, pilot-readiness 13.6·13.12 …)
└── epic 12 «experience-conformance»  ← 현재 (2026-11-12 inception, 사용자 승인)
    ├── Stage A — 기반 규약 (12.1–12.3, 12.5, 12.6, 12.8)          [완료]
    ├── Stage B — 표면 이전: 폼 규약 확장 (12.21, 12.15, 12.7, 12.9, 12.22) [완료]
    ├── Stage C — 사안 프레임(topic frame)으로 화면 이전
    │   ├── 12.11 S-06 개념·관계            [완료]
    │   ├── 12.16 S-09 영향·재논의·실행      [완료]
    │   ├── 12.20 attention-list (S-01·S-02·S-09 알림 통합, 서버 item) [완료]
    │   ├── 12.17 S-10 산출물·전달           [완료]
    │   └── 12.18 S-11 고객 중계·S-12 설정   [완료]
    ├── Stage D — 전역 스위치·정리 (현재 단계)
    │   ├── 12.10 간단보기/전체작업 전환     [진행 중 — 모델 quota 대기, 부분 구현 존재]
    │   ├── 12.19 잔여 정리(구세대 토큰·표면 코드) [계획 완료, 미빌드]
    │   └── 12.12 경험 게이트(전 표면 단언·CI compose e2e) [계획 완료, 미빌드]
    ├── Stage E — 후속
    │   ├── 13 Refactor sweep (AD-8 잔여 id, ShellFrame 재마운트, 12.18 O2 갭) [계획 없음 → 작성 필요]
    │   └── 14 팀 발표·합성 사안 내부 사용 1회차 (SM-C1·SM-C2) [hitl — 사용자 참여 필요]
    └── 종료 질문(사용자): 모델 라우팅 저장 여부 · pg186/rustfs 컨테이너 제거 여부 · /tmp 워크어라운드 정리 여부
```

### 티켓 상태 표 (tickets.toml 기준)

| id | 제목(요약) | 상태 | 빌드 커밋 | done 커밋 |
|---|---|---|---|---|
| 1 | UX 설계 세션(A-V1 시안) | done(이전) | — | — |
| 2 | e2e helper 통합 | done | — | — |
| 3 | 경험 tracer | done | — | — |
| 5 | 앱 셸 | done | `7fdcbae` | `335f47a` |
| 6 | 사안 화면 재구성(S-02) | done | `68b7f1d` | `35a4623` |
| 8 | 폼 규약 공용화 | done | `4fd3f20` | `3e47d8f` |
| 21 | S-02 나머지 폼 | done | `3787ff3` | `1b1be10` |
| 15 | 자료·근거 화면(S-05) | done | `98b66b4` | `da29c16` |
| 7 | 이해·입장·결정 표(S-07·S-08) | done | `1f77cfe` | `6cb6b98` |
| 9 | 비공개 AI 보조 패널·공유 미리보기 | done | `abae260` | `ae9579d` |
| 22 | 전문가 요청·점검·문구 제안 | done | `2c9a700` | `045d1c1` |
| 11 | 개념·관계 화면(S-06) | done | `ce1a59a` | `6be98c3` |
| 16 | 영향·재논의·실행 화면(S-09) | done | `c945d33` | `4ca4084` |
| 20 | attention-list 통합 | done | `04c4971` | `f8c8e77` |
| 17 | 산출물·전달 화면(S-10) | done | `bef6f29` | `a507746` |
| 18 | 고객 중계(S-11)·설정(S-12) | done | `2a7c85c` | `2d89f16` |
| **10** | **간단보기/전체작업 전환** | **in-progress** (baseline `d14654e`) | — | — |
| 19 | 잔여 정리 | ready-for-dev (계획 `90d6053`) | — | — |
| 12 | 경험 게이트 | ready-for-dev (계획 `90d6053`) | — | — |
| 13 | Refactor sweep | 계획 미작성 | — | — |
| 14 | 팀 발표·내부 사용(hitl) | 대기 | — | — |

e2e 규모 추이: 189 → 195 → 199 → 203 → 207 → 211 → 215 → 219 → 223(12.16) → 226(12.20) → 230(12.17) → **236 tests / 78 files (12.18)**. 12.10 계획: 241/79. 12.19·12.12는 계획 참조.

---

## 2. 세션별 이행 기록

### 세션 N-2~N-1 (2026-11-12 ~ 11-15 초, 요약)
- 12.2 e2e helper 통합, 12.3 tracer, 12.5 앱 셸, 12.6 사안 화면(+완료 체크포인트 스크린샷), 12.8 폼 규약, 12.21 S-02 나머지 폼, 12.15 자료 화면, 12.7 정렬·합의 표, 12.9 보조 패널, 12.22 전문가 요청, 12.11 개념·관계, 12.16 영향·재논의·실행 완료.
- 13.12(워크트리 게이트), 13.6 메인 반영 등 pilot-readiness 간헐 병행.
- 12.20~12.12 계획 작성·커밋(`e7a0bfe`, `0aa9a1b`, `90d6053`, `4a464c1` 등).

### 세션 N (2026-11-15 ~ 11-16, 이번 세션)
| 단계 | 내용 | 결과 |
|---|---|---|
| 12.20 패치 검증 | U1(확정 거절인데 요청 영구 유지)·U2(항목 소실 시 재전송 UI) 수정 + 회귀 | web lib 1024→1026, `AttentionMarkSendAgain` 키 추가 |
| 12.20 게이트 | 전체 게이트 1회 + 실패 2건(e2e 쪽: 포커스 경합·넷째 항목) 표적 수정 | PG·Turso 표적 통과 → 커밋 `04c4971`, done `f8c8e77` |
| 12.17 | 계획 갱신 `b52016a` → 빌드(A1–A7) → 4관점 리뷰 F1–F11 → 패치 검증 G1–G4·H1–H3·I1 → 게이트 → J1–J5 수정 → 표적 재실행 | 커밋 `bef6f29`, done `a507746`. web lib 1086, e2e 230/77 |
| 12.18 | 계획 갱신 `16b5cef` → 빌드(R1–R7) → 4관점 K1–K14 → L1–L6 → M1–M2 → 게이트 → N1–N7 → O1(재승인 같은 프레임 복구 regression)·O2(지연 거절 경합) → 최종 게이트 | 커밋 `2a7c85c`, done `2d89f16`. web lib 1163, Turso 236/236·PG 233+flake1 |
| 12.10 | 계획 갱신·커밋 `d14654e`, in-progress 설정, 빌더 시작 | **중단**: sonnet 429(retry-after ~100h), 사용자 결정 «대기» |
| 13 | quota 대기 중 opus로 계획 작성 시도 | **실패**: opus도 429(~98h) |

세션 종료 시 상태: HEAD `d14654e` + **커밋되지 않은 12.10 부분 구현(V1/V2)**. CleanHuge 최종 정리 완료(`/mnt/build` 여유 252G, cargo-magicpot 해제, 12.17/12.18 스크래치 삭제).

---

## 3. 완료 스토리 상세 (이번 세션 3건)

### 12.20 attention-list (`04c4971`)
- S-01·S-02·S-09의 알림·재검토 표시를 **서버 attention item** 하나로 통합. 12.16의 클라이언트 계산 `actions_of`/`Action`/`ActionLink`와 카탈로그 키 4개·테스트 2개 제거.
- 프레임이 읽음 표시 요청을 보유(Q1): 미확정 요청 중 다른 표시 차단, **확정 거절은 해제**(U1, `command::failure` 분류), 항목 소실 시 같은 command id로 "읽음 표시 다시 보내기"(U2, `Msg::AttentionMarkSendAgain`).
- 재고려 링크 → `/topics/{t}/decision`(해시 없음), 결정 영역 진입점 포커스. 증거 href의 UUID는 12.16 Q4 예외 유지.
- 리뷰: 4관점 + 패치 검증(U1–U2) + 게이트 실패 수정(V1–V2, W1–W3: `focus_main_when_settled` 이중 포커스, `refusedTopicRead` 본문 읽기 경합, 넷째 항목 = owner 결정 진술).
- 한계: 전체 게이트 재실행 없이 표적 재실행으로 마감(Auto Run Result 기록).

### 12.17 artifact-panel (`bef6f29`)
- S-10 두 화면(`/topics/{t}/artifacts`, `/topics/{t}/handoff`)을 프레임으로. **프레임 읽기 10개**, `ReadTriggers`/`PanelRead::started` 거절 해제.
- 폼 3종(생성·수정·공식 표시)·내보내기·전달 기록: 결과 불명 그 자리 복구(같은 command id), **MemberEdits 오버레이**(사용자 편집만 divergence, 되돌리면 해제, read/reconcile은 절대 설정 안 함 — G1/H1/H2/I1의 연쇄 수정 끝에 도달).
- 랜딩을 화면이 소유(`DraftLandings`/`KindLandings`, `HandoffState.delivery_landing`) — 폼 언마운트·레코드 교체에 생존. 포커스 요청은 실제 착지 후에만 해제(G3).
- 다른 행 제출은 대기 중 또는 미확정 동안 차단 + 이유 표시(F7/G4, `DeliveryOtherPending`/`DeliveryOtherUnknown`).
- e2e: `artifact-area.spec.ts` 신규 4테스트, 9개 스펙 이전(230/77). 390×844 5폼 플로어·스택 비교 포함.
- 게이트 실패 수정(J1–J5): 비교 행 구분자 복원, innerText 빈 줄(`withoutParagraphs`), 핸드오프 390px 넘침(`.handoff` wrap), `:scope >` 선택자.
- 한계: `artifact-area.spec`의 재연결 뒤 `handoff-result` count 0 단언 제거(HEAD 계약상 미리보기 유지; 사용자에게 보고됨).

### 12.18 client-relay-settings (`2a7c85c`)
- S-11·S-12를 프레임으로, nav `Settings`/`설정` 개명. **프레임 읽기 14개**(중계·요약·공유 정책·알림; 알림은 래치 밖, 마지막 성공 read 보존 L1).
- 이동 테스트 663개 대사 — 15개 축소 복원, 폼 접근명 "question 0" 결함 수정, overview ARIA role 복원.
- 주요 결함 수정: DOM id 중복(N1, 필드 slug `response`), 차단 사유 1회 노출(N2/N3, `FormShell.blocked_by`), 요약 진술 수 = 현재 진술만(서버 규칙, N4), 사라진 증거의 명시적 표시·보존 증거 재선택(L2/M1, `NoSuchEvidence`, `RetainedEvidenceOption` 2047), **살아 있는 화면의 거절만 `role="alert"`**(M2, `use_refusal_announced`), **재승인 같은 프레임 복구**(O1: recovery-only `Topic` wake — 읽기당 변경마다 1회 + 오래된 거절당 1회), 지연 거절 경합(O2).
- e2e: `client-relay-settings.spec.ts` 신규, 13개 스펙 이전(236/78). `topicRevoked`, `expectFormStatus/expectFormOutcome`(text+role) helper 추가.
- 최종 게이트: Turso 236/236, PG 233 통과 + `invariant-impact:33` 플레이크(단독 재실행 통과).
- 한계(기록됨): O2 경합에서 `routes.rs`/`workbench.rs`의 Topic·Workbench 읽기는 복구 대상 밖(→ 13 후보). `#settings-retained`·no-read 분기는 브라우저 도달 불가(SSR 테스트만). L1/L2 신규 문장 4개 한국어 미확인.

---

## 4. 진행 중 스토리 — 12.10 간단보기/전체작업 전환

- 계획: `story-view-mode-plan.md`, **in-progress**, baseline `d14654e`(계획 리프레시 커밋). 2026-11-16 기준 HEAD 대사 완료(의존 이름·줄 모두 재확인).
- 범위: 모든 표면(S-01..S-12)에 한 번에 적용되는 간단보기/전체작업 전환. 분류 규칙 R, `WriteRegion` 래핑, `#work-mode-announce`(명시적 전환 시에만 발화 — 라이브 거절로 모드 영역이 이동해도 추가 발화 없음), 읽기 컨트롤 유지 목록, 숨길 쓰기 컨트롤 목록(12.20 읽음 표시·12.18 알림/공유 기본값 = 쓰기로 분류, 12.17 핸드오프 미리보기 통째 숨김 등 defaults 4·11 흡수).
- **트리 상태**: 빌더 `Build1210ViewToggle`(sonnet)가 V1/V2 일부(카탈로그·CSS·work_mode 일부)를 넣고 컴파일까지 확인한 뒤 **429로 중단**. 커밋 전 상태로 남아 있음(파일 목록은 `git status` 참조).
- 빌드 시간 STOP: **B1–B3**(계획의 STOP 항목) — 빌더 보고에서 확인 필요.
- 예상 e2e: 79 files / 241 tests.
- 중단 원인·재개 조건: sonnet(및 opus) 계정 rate limit(retry-after ~100h). **사용자 결정: 한도 해제까지 대기**.

---

## 5. 잔여 스토리 (순서대로)

### 12.19 잔여 정리 (`story-residual-cleanup-plan.md`, 계획 완료 `90d6053`)
- 구세대 토큰 제거·서버 문장의 표면 코드 제거. `official.rs` 이전(사용자 결정 S1 (a)), `decide.rs:309` 도메인 문장 텍스트 전용 예외(S2 (a) 승인).
- 빌드 시간 STOP **B1–B4**.

### 12.12 경험 게이트 (`story-experience-gate-plan.md`, 계획 완료 `90d6053`)
- 전 표면 경험 단언, 예산 보고, 사안 화면 a11y 게이트, CI compose e2e job. 기본안 1–14 승인, STOP S1–S5.
- 게이트 성공 기준: 스택마다 계획 수치 통과(현재 추세 236 기준 재계산 필요 — 리프레시 때 확인).

### 13 Refactor sweep (계획 미작성 → 작성 필요)
입력(deferred-work):
- AD-8 잔여 원시 UUID DOM id: `material-{id}`/`share-material-{id}`(12.15), 워크벤치 주장/반론/불변식 id(12.9 (h), 12.16 (i)).
- `ShellFrame { key: "{epoch}" }` 단일 노드 — 접근 재확인으로 재마운트되지 않음(12.11 비고; 보호 상태 제거 방식 vs epoch 재마운트 = defaults 후보).
- 12.18 O2 갭: `routes.rs`(FrameTopic resource)·`workbench.rs` 읽기 무복구 — 재승인 알림이 제거 읽기 응답보다 먼저 오면 다음 알림/다시 읽기까지 거절 유지.
- 12.2 잔여: 비구조 중복(`ask` 11벌, `topicVersion` 6벌 등).
- 작성 시 입력: 위 항목 + `git grep` 재조사(HEAD에서), 템플릿은 `story-view-mode-plan.md` 구조 준수.

### 14 팀 발표·합성 사안 내부 사용 1회차 (hitl)
- SM-C1·SM-C2 확인 기록. **사용자 참여 필수** — 시작 전 일정·형식 `ask`.

### 에픽 종료 질문(사용자에게)
1. 모델 라우팅 세션 오버라이드 저장 여부(task→sonnet, coder/story-creator→opus, reviewer→gpt-6.1-sol, light/scout/sonic→terra).
2. `ideapot-32-pg186`·`ideapot-34-rustfs` 컨테이너 제거 여부.
3. `/tmp` 워크어라운드 정리 여부(`ideapot-32-gates.sh`, `ideapot-e2e-narrow.sh`, `ideapot-31-tools`, `ideapot-34-rustfs.secret`, `Dockerfile.e2e`, `e2e-*.yml`, `/tmp/cat/`, `/tmp/tsenv`, `omp-*`, CleanHuge 미회수 항목: `g1218*`, `head_*.rs`, `n4_area_saved.rs`, `*.saved`, `topic_frame.fixed.rs`, `guard/`, `m1g/`, `r3/`~`r5guard/`, `weblist.txt`, `n_tsc.txt`, `tsc-e2e.sh`, `c1.log`·`c2.log`, `e2ebase/`, `e2e-tc/`, `p20h/`, `h18/`, `f.rs`, `f.log`).

---

## 6. 프로세스 규약 (재개 시 그대로 적용)

### 티켓 루프
1. `uv run .agents/skills/bmad-ticket/scripts/tickets.py --project-root . next`
2. 계획 리프레시(opus `coder` 계열 planner; 직전 티켓 커밋 기준, 의존 이름 전수 재확인) → 새 STOP은 `ask` → 계획 커밋(`docs(plan): refresh …`)
3. frontmatter `in-progress` + baseline SHA(커밋하지 않음)
4. 빌드(sonnet `task`; 컨텍스트에 하드 룰·누적 교훈 전달)
5. 4관점 리뷰(`reviewer`=sol 3 + `light-reviewer`=terra 1: Edge/Rust, Edge/e2e·a11y, Intent/계획 준수, Audit/규칙·삭제 테스트 대사)
6. 수정 → 패치 검증 리뷰(sol) → 필요 시 반복
7. 전체 게이트 → 실패는 표적 재실행으로 마감(Auto Run Result에 기록)
8. `## Auto Run Result`(한국어) → 구현 커밋 → `mark <id> done` + `docs(plan): mark … done`
9. CleanHuge 정리 위임(영어 보고)

### 누적 교훈 (리뷰 프롬프트에 항상 포함 — 전체 목록)
refresh wiring 회귀 금지; 거절은 lazy read 미시작도 해제(`PanelRead::started`), shell은 거절 사안 이름 금지; 공유 모델 검증은 전 폼 영향; 늦은 완료는 자기 폼/요청으로 한정; 결과 불명 요청은 자격·존재 무관 확인·재전송 가능(부재≠확인, 확정 거절만 `command::failure`로 해제); 유실 후 사용자 편집은 원요청 재전송 차단(현재 member-authored divergence만 — read/reconcile은 설정 금지); 랜딩은 화면 소유(포커스 요청은 실제 착지 후 해제); 대기/미확정 중 다른 행 제출 차단+사유 1회; 이전 컴포넌트 텍스트 순서·구분자 바이트 동일(innerText `p` 앞 빈 줄); 실패 read 뒤 잔여 기록 현재값 표시 금지; 라이브 거절만 `role="alert"`(도착 거절 아님); 거절 프레임은 `Topic` 변경으로 같은 자리 복구; 랜딩 번호 스냅샷 상대 금지; 공식 뷰 링크는 Exploration 공개(`InAppLink exploration`); `Landing::hidden_by_official_view` 완전 매치; AD-8(레코드 id DOM 금지, 12.16 Q4 증거 href 예외)·AD-13(중복 커맨드 금지·재전송 같은 id); DOM id 화면 내 유일(상태줄 vs 필드); e2e — UUID 마커 제거 후 스캔, pending read waiter 스킵, nav `has:` 로케이터 페이지에서, 프레임 마운트마다 보조 패널 닫기, 플로어 opener+region 전 폼 기본+390×844(페이지 가로 넘침 금지, 긴 텍스트 wrap), Read 재누르기 전 live update 단언, 라우터 이동 시 `#main-content` 이중 포커스 대기, 응답 본문은 waitForResponse predicate 안에서, 상태/결과 단언은 role 유지(`expectFormStatus/ExpectFormOutcome`), 알림 수 `expect.poll`, 멤버 간 행 비교는 owner 전용 문장 제외(`withoutParagraphs`), `:scope >` 체인은 실제 마크업 대조, id는 DOM에서 확인.

### 게이트·검증
- 전체: `COMPOSE_FILE=docker-compose.yml:/tmp/e2e-gate-override.yml LOG_DIR=<dir> BUILDX_BAKE_ENTITLEMENTS_FS=0 bash /tmp/ideapot-32-gates.sh` (스테이지: fmt→clippy(3)→workspace_test→blob→extraction→pg_ignored→conformance→xtask_verify→wasm→license→e2e_pg→e2e_turso). 종료 후 `--profile turso-e2e down -v`·`--profile e2e down -v`, 고아 `ideapot-playwright-run-*` 제거.
- 표적: `bash /tmp/ideapot-e2e-narrow.sh <pg|turso> "<specs>" [sharing]`. 임시 스펙은 `"--config zz.config.ts spec"`.
- 알려진 플레이크(단독 재실행): `invariant-impact:33`(PG, goto 15s), `epic-facilitation-depth:394`, Turso `answer-reuse:192`, `connector-failures:86/84`, Turso `client-relay-acceptance:288`(부하 시).
- 타이밍: 게이트 docker 빌드가 맥락을 가져간 뒤에만 Rust 편집 착수; e2e 편집은 Playwright 기동 후("E2E-FREE" 전달). 게이트 중 Rust 수정 필요 시 kill→정리→재실행.
- Cargo: 모든 셸·커널·서브에이전트에 `CARGO_TARGET_DIR=/mnt/build/cargo-magicpot`. 체크아웃당 cargo 1개. 루트 `target/` 금지(끝에 `ls target` 확인). 전체 워크스페이스 `cargo test`·광역 `-p ideopot-server` 금지.
- CleanHuge: 티켓마다. `cargo-clean-safe`로 물리 target 해제(PSI·D-state 확인), `/tmp/ideapot-<t>-*`·`e2e/test-results`(alpine 마운트) 삭제, `/tmp/cat/`·게이트 스크립트·`/tmp/tsenv`·컨테이너 2개 유지, `docker builder prune -af`는 **시작 시** /mnt/build 여유 200G 미만일 때만.
- 모델: 위 종료 질문 1 참조. **리뷰는 구현 모델과 다르게**(현재: 구현 sonnet / 리뷰 sol·terra).

---

## 7. 재개 절차 (quota 회복 후)

1. **프로브**: 소형 `task` 에이전트 1회 호출로 sonnet 가용 확인(429면 계속 대기).
2. **12.10 재개**: `write agent://Build1210ViewToggle` — 부분 구현(V1/V2) 이어서 V3(form.rs)→V4→V5·검사 진행 지시. STOP B1–B3 보고 확인, 필요 시 `ask`.
3. 12.10 리뷰(4관점+패치 검증) → 게이트 → Auto Run Result → 커밋/done → CleanHuge.
4. **12.19**: `write agent://Plan1219Cleanup` 계획 리프레시(12.10 커밋 기준) → 커밋 → in-progress → 빌더 spawn(이름 예: `Build1219Cleanup`) → 동일 루프. STOP B1–B4.
5. **12.12**: `Plan1212ExperienceGate` 동일. STOP S1–S5.
6. **13**: opus planner로 `story-refactor-sweep-plan.md` 작성(§5 입력 목록) → 사용자 STOP 확인 → 빌드.
7. **14**: 사용자와 일정 조율 후 진행.
8. 종료 질문 3건 `ask` → 최종 보고.

> 유휴 에이전트(부활: `write agent://<Name>`): 빌더 `Build1210ViewToggle`(429 중단), `Build1218ClientRelaySettings`, `Build1217ArtifactPanel`, `Build1220AttentionList` 등; 플래너 `Plan1219Cleanup`, `Plan1212ExperienceGate`; 리뷰어 `R1218PatchSol` 등; `CleanHuge`(영어 보고).
> 리포트 파일: `out://progress-12-11-12-16-done.md`, `out://session-status-korean.md`, `out://progress-12-20-done.md`, `out://progress-12-17-done.md`, `out://progress-12-18-done.md`, `out://status-rate-limit.md`.
