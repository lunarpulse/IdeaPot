---
epic: epic-team-demo
date: '2026-10-23'
verdict: accepted-with-open-items
criteria: declared
headless: false
---

# Retrospective — epic-team-demo (2주 팀 데모)

## Epic summary

- **Epic**: `epic-team-demo` — 사설망 Docker 호스트에서 KF-2 축약 흐름 시연 (initiative 첫 마일스톤 D52). 티켓 14개(1.1–1.14), 전부 `done` (2026-10-23 사용자 완료 처리). `pending_tickets` 없음, `built` 잔류 없음.
- **에픽 종료 결정** (2026-10-23, `epic-team-demo.md` Notes): 사설망 호스트 시연은 실제 팀 발표로 진행(네이티브 다중 계정 연출 + Compose e2e KF-2 20/20을 완료 증거로 수용), I7(CAP-1) 잔여·CI Compose e2e 잡·라이선스 게이트/NOTICE는 이후 이월, 기타 deferred-work 항목은 기존 결정대로 유지.
- **스토리 파일(pull) 없음** — 14개 티켓 모두 tickets.toml 엔트리 + 플랜(`story-*-plan.md`)으로 진행. 플랜의 `## Code Review` 블록·Review Triage Log·Verification이 빌드 세션 경계 기록.

### 플랜별 diff 범위 (baseline → 다음 baseline, 빌드 시작 순 = 티켓 순서)

| 스토리 | 범위 | 커밋 | 파일 | +/− |
|---|---|---|---|---|
| 1.1 tracer | dc34757..34f60cb | 1 | 69 | +4217/−475 |
| 1.2 AI thin path | 34f60cb..5158439 | 1 | 60 | +4689/−65 |
| 1.3 권한·비공개 기본 | 5158439..994a539 | 1 | 53 | +3826/−373 |
| 1.4 port conformance | 994a539..6d0d39b | 2 | 50 | +4002/−620 |
| 1.5 S-02 작업면 | 6d0d39b..6c1d450 | 12 | 60 | +7336/−131 |
| 1.6 맥락 조립 | 6c1d450..cd8c40e | 5 | 26 | +2921/−317 |
| 1.7 S-04 공유 | cd8c40e..3264e35 | 3 | 54 | +7381/−172 |
| 1.8 SSE 알림 | 3264e35..d2c3d74 | 3 | 68 | +4063/−2268 |
| 1.9 S-07 이해·입장 | d2c3d74..c2456df | 4 | 51 | +5109/−321 |
| 1.10 S-08 결정·합의 | c2456df..9ed9876 | 3 | 45 | +5324/−40 |
| 1.11 최신 아님 | 9ed9876..2a5993c | 2 | 52 | +4661/−177 |
| 1.12 데모 배포·자료 | 2a5993c..309ba3b | 1 | 16 | +862/−29 |
| 1.13 refactor sweep | 309ba3b..5b86090 | 1 | 29 | +1045/−110 |
| 1.14 KF-2 e2e suite | 5b86090..4c1384c (inferred, 컷: 에픽 종료 커밋) | 3 | 17 | +528/−18 |

에픽 전체: 커밋 42, 파일 241, 약 +56,063/−5,316 줄. 상위 볼륨: `crates/application/tests/workbench.rs` +2273, `crates/application/tests/ai_session.rs` +2007, `crates/adapters/src/pg/topic_store.rs` +1596, `crates/application/src/testkit/conformance/persistence.rs` +1568. 대형 삭제: `crates/server/src/sse/tests.rs` −550, `crates/server/src/sse/mod.rs` −414, `crates/web/src/components/shell.rs` −367 (1.8 재작성·1.13 sweep). git_evidence JSON: `/tmp/retro-evidence/r1-<id>.json` 14개.

## Evidence inventory

- **확보**: 에픽 파일(`epic-team-demo.md` — Done when 5개 선언됨), initiative Requirements(`initiative-ideapot-shared-context.md`), tickets.toml 엔트리 14개, 플랜 14개(전부 baseline_revision·리뷰 기록 포함), 스토리별 diff 범위·커밋·파일 볼륨(위 표), 2026-10-23 Compose e2e 실행 관찰(2회), 현재 세션 기록(1.14 리뷰·패치·클로저).
- **부재**: 이전 회고 문서(첫 에픽 — 확인 완료), 과거 빌드 세션 로그(이 세션 이전의 대화 기록은 저장소에 없음 → 프로세스 교훈 분석은 플랜 기록으로 한정, 축소 범위로 기록), 사설망 호스트 배포 실행 관찰(사용자 결정으로 팀 발표 때 진행).
- **스토리 파일(story_file)**: 14개 전부 pull 없음 — 엔트리의 description/verify가 tickets.toml에 그대로 있음.
## Findings

Phase 2 결과. 출처 없는 주장은 버렸고, 액션 아이템으로 가는 항목은 원 소스에서 재확인했다(아래 "✓확인" 표시). 뷰/렌즈별로 정리. 처분: **fix**(지금 고침), **defer**(이연·추적), **accept**(그대로 수용·기록).

### 집계 뷰

**아키텍처 델타 — checked and clean.** dc34757↔4c1384c 크레이트 의존 그래프 동일(9개 생산 크레이트 정규/옵션 엣지 변화 없음, 순환 없음, AD 위반 없음; `crates/*/Cargo.toml` 전수 비교). → accept.

**중복 지도.**
- e2e 파일-로컬 헬퍼 패밀리(signIn×10, ready×7, form×7, commit×6, noLeaks×4, 반영-리로드×2) — 플랜 경계가 명시적으로 승인(`story-kf-2-end-to-end-suite-plan.md:31,33`). 의미 있는 분기(kf2 commit의 타이밍 게이트 등)는 통합 금지. → accept(기록).
- Rust 미승인 반복 3패밀리: ① 명령 실행/영수증 플러밍 3서비스(`services/workbench.rs:896-954,1379-1402`, `understanding.rs:228-280,412-447`, `agreement.rs:386-438,595-630`) — `story-untitled-9-plan.md:77`은 "복사 말고 재사용"을 요구했으나 복사됨; 게다가 영수증 토큰 선택이 workbench=**마지막**(`:1400`) vs understanding/agreement=**첫 번째**(`:445`,`:628`)로 의도 불명의 의미 분기. ② web 구성+반영읽기+제출 어댑터 3모듈(`web/src/{workbench,understanding,agreement}.rs`). ③ 클라이언트 리소스/스냅샷 처리 2모듈. ④ 최종 권한 재점검 2블록·접근 래퍼 2개는 플랜이 명시적으로 요구한 반복(승인). → defer(다음 sweep; 영수증 토큰 분기는 의도 확인 필요).

**규모 성장 — 다중관심 5파일.** (net 변화량 순, HEAD LOC, 최초 1,000줄 돌파)

| 파일 | HEAD LOC | 묶인 관심 | 돌파 |
|---|---|---|---|
| `application/src/services/workbench.rs` | 1,403 | 폴딩·읽기모델·요약 생성·검증·쓰기 오케스트레이션(목적/불변/자료/주장) | 1.5 `b6e458c` 0→1,064 |
| `web/src/routes.rs` | 1,991 | 전송·인증·AI 세션 엔드포인트·레거시 아티팩트/HTML 파서·라우터·홈/로그인 UI | 1.2 `5158439` 952→1,408 (baseline 672) |
| `web/src/workbench.rs` | 1,291 (본문 1,023) | 서버 함수+주제/자료 UI+공유 폼 컨트롤+실패 분류 (268줄 인라인 테스트) | 1.13 `5b86090` 921→1,291 |
| `adapters/src/pg/topic_store.rs` | 1,282 | 잠금/영수증/커밋·콘텐츠·AI 세션·투영 리플레이·목록·접근·작업면 스냅샷 | 1.4 `49047f5` 995→1,037 |
| `application/src/services/ai_session.rs` | 1,241 | 승인 관리·세션 수명·질문 실행·통찰 저장·공유 요약 생성 | 1.7 `26f69fa` 787→1,240 |

무혐의: domain access/agreement·application sharing·context_assembler·domain topic(테스트 제외 시 1,000 미만 또는 단일 관심). 순수 테스트 성장은 별도 집계(+24,973 net / 101경로). → defer(파일별 분리 계획은 액션 아이템 8).

**패턴 이탈.**
1. 후기 PG suite 5개가 DATABASE_URL-전용 인라인 하니스 + 성공 경로 말미 청소(공유 `support/mod.rs`/`PgGuard` 미사용) — 패닉 시 DB 잔류 가능성[추론] (`pg_workbench.rs:84-98` 등 5곳, 1.5–1.11 도입). → defer.
2. **✓확인** web 경계가 서비스 `Display` 문장을 전달하고 UI가 문자열 동등성으로 분류 — `WorkbenchError::Conflict` 문장("Context changed since…")·"not found" 매칭(`web/src/workbench.rs:616-624`, `understanding.rs:117`, `agreement.rs:210`; 1.5에서 시작해 1.7/1.9/1.10 반복). 오류 문구 변경이 UI 논리를 조용히 깨는 결합. → fix(형식화 번환, `routes.rs:93-108`의 1.2 패턴 회귀).
3. 후기 3서비스가 Wire DTO를 직접 받음(사전 관례는 앱 소유 입력 타입; `round_opening.rs` vs `workbench.rs:895-904` 등). → defer.
4. 기능 UI 모듈이 크레이트 루트에 위치(`components/` 관례와 병존). 기능적 결과 없음. → accept(기록).
5. `stale.spec.ts:355-358`의 submit 헬퍼가 형제들의 응답 단언 생략(1.11). 실제 오동작 미입증. → defer.

**스펙 정합성.** Done when: DW1 **수용된 이탈**(호스트 시연=실제 발표 이벤트, E:73 사용자 결정), DW2/3/4 **구현됨**(DW2: `story-kf-2…plan.md:117-123` Compose 20/20 — 클로저 검사가 놓친 재검증 기록을 확인), DW5 **강제는 구현·라이브 전송 미실시**. covers 16개 중 CAP-15의 기본값 점검/관리 부분은 **아무 에픽도 소유하지 않은 미추적 결함**(spec S:68-69, `story-s-04-plan.md:50` 제외, OQ-1는 관리자 배정만 이연) → fix(트리 위생). CAP-4/7/11은 **스펙-조정 필요**(첫 마일스톤 문구가 구현 범위보다 넓게 약속: 공식 뷰 읽기·전제→의존 합의 발견·AI 평가) → 스펙 조정 제안. 나머지 12개 ID는 구현/승인 기록 존재.

### 심(seam) 리뷰 — 코드 렌즈 3종 (bmad-review 부재로 인라인 실행, 3+ 스토리가 만난 64개 코드 파일·29,592줄 diff로 범위 축소·기록)

1. **✓확인 [보안]** SSE 연결이 인증 철회/만료보다 오래 삶 — `sse/mod.rs:147-149`에서 principal 1회 확인 후 UUID만 전달 태스크에 캡처(`:174,193,208`); 로그아웃·세션 만료 후에도 열린 연결이 사안 식별자·변경 알림을 계속 수신 (SeamAdversarial+SeamEdgeCase 중복, 병합). → fix.
2. **[보안/UI]** 인증 실패(401)를 일시적 새로고침 실패와 동일 취급 — 보호된 UI 하위트리가 마지막 승인 상태로 잔류 (`server/src/auth.rs`, `web/src/routes.rs:25303-25400`, `web/src/live_updates.rs:24246-24281`). → fix.
3. **[프라이버시]** 콘텐츠 읽기 대기 중 처리 승인이 철회되어도 provider 호출까지 재판정 없음 (`services/ai_session.rs`, diff 5698-6273). → fix.
4. **[정확성]** 맥락 조립 후·추론 전 주장이 검토되면 낡은 주장 상태로 답변이 커밋·예산 차감 (`ai_session.rs`, diff 5848-5944). → fix.
5. **[무결성]** 투영 리플레이가 해시-결합 payload 검증을 우회하는 metadata로 권한 사실 재구성 (`pg/topic_store.rs:790-999`, `pg/ledger.rs:514-523`의 비-권위 metadata 취급과 모순). → fix.
6. **[자원]** advisory-lock guard가 확보한 연결을 detach — 풀 제한 밖 무제한 PG 세션 (`topic_store.rs:824-846`). → fix.
7. **[확장성]** SSE 알림 건별 전체 이력 스냅샷 반복 적재 (통지 권한화가 `workbench_snapshot` 전체 재생; `services/access.rs` notifications, diff 4830-4892). 데모 규모에선 무해. → defer.
8. **[UI]** 일시적 작업면 새로고침 실패가 폼을 언마운트해 초안·미확정 명령 영수증 ID(재시도 정체성) 상실 (`web/src/workbench.rs:27373-27502`) — **이미 `deferred-work.md:64-70,81`+E:76로 이월된 기존 항목**. → accept(기존 추적 유지).
9. **✓확인 [검증 겸차]** PG 작업면 재구성 테스트가 `#[ignore]`이고 CI가 실행 안 함 — `pg_workbench.rs:85-86`("requires DATABASE_URL when run explicitly"), `xtask/src/main.rs:90`는 `pg_persistence_conformance`만 선택, `ci.yml:82` `cargo test --workspace`는 ignore 제외. 투영 재구성 회귀(스트림 색인·개정 목적 상실)가 눈에 띄지 않고 출하 가능. → fix.

### Behavior check 요약

Compose e2e 2회(19/20→20/20)로 전 여정 실제 구동·관찰(Behavior verification 절 참조). 1회 플래키(`partial-perspective.spec.ts:167` viewport 단언)는 이번 디프 밖이나 추적 권장.


## Behavior verification

2026-10-23, 이 세션에서 직접 실행·관찰 (에픽 전체 범위의 런타임 흐름):

- `docker compose -p ideapot-kf2-rev-1792768231 --profile e2e run --rm --build playwright` 2회 — 실제 서버·PostgreSQL·브라우저 3개 컨텍스트로 등록된 전체 흐름 구동. 1차 19/20 (`partial-perspective.spec.ts:167` `not.toBeInViewport` 스크롤 단언 1회 실패 — 해당 파일은 마지막 스토리 디프 밖, 재실행으로 미재현 → 플래키로 분류), 2차 **20/20 (1.1m)**. KF-2 여정 스펙은 양 회 모두 통과하며 사안 검토→비공개 AI(빠진 관점 고지)→선택 공유→이해·입장→명시적 3인 동의·미리보기→증거 개정 "최신 아님" 전체를 실제 UI로 검증.
- 실행 후 격리 프로젝트 컨테이너·네트워크·볼륨과 임시 `.env` 정리 확인.
- **축소 범위**: 사설망 호스트 배포(192.168.x.x, HTTP 데모 프로필)는 이 세션에서 실행하지 않음 — 사용자 결정(2026-10-23)으로 실제 팀 발표 때 진행. 라이브 OpenAI 전송도 미실행(테스트는 고정응답 모델).

## Previous-retro follow-through

첫 회고 — 이전 회고 문서 없음 (`../`·형제 폴더에 `*-retrospective.md` 부재 확인). 따라서 이행 점검할 항목 없음(파일 없음, "미완료 항목 없음"이 아니라 "점검 대상 없음").

## Action items

제안이며 자동 적용하지 않는다 — 사람이 실행을 결정한다. 소유자 미정 항목은 Open questions 참조.

**Remediation (코드 수정 제안)**
1. [보안-세션] SSE 전달 태스크에 철회 가능한 인증 컨텍스트 전달·만료 시 연결 종료 + 이미 렌더된 비공개 세션에서 로그아웃/만료 테스트 (심#1,2) — 신규 플랫폼/보안 스토리 권장.
2. [프라이버시] provider 호출 직전 처리 승인 재판정 + 추론 전 claim-스트림 버전 재확인 (심#3,4) — 같은 스토리.
3. [무결성] 투영 리플레이를 검증된 recorded row 기반으로 재구성 + metadata/payload 불일치 테스트 (심#5).
4. [검증] CI가 `pg_workbench` 재구성 시나리오를 실행하도록(un-ignore + DATABASE_URL 또는 xtask 선택 확장) (심#9).
5. [오류 계약] web 경계의 문자열 기반 오류 분류를 1.2의 형식화 번환 패턴으로 교체 (패턴#2).
6. [자원] advisory-lock guard 연결을 bounded pool 소유로 유지 (심#6).
7. [리팩터] 다중관심 5파일 분리 계획 — `services/workbench.rs`(읽기/요약/쓰기 분리), `web/routes.rs`(레거시 아티팩트·HTML 파서 분리 우선), `web/workbench.rs`, `pg/topic_store.rs`(투영/스냅샷 분리), `services/ai_session.rs`(요약 생성 분리) — 다음 sweep 스토리.
8. [중복] Rust 반복 3패밀리 통합 + 영수증 토큰 first/last 의도 확인 — 같은 sweep.
9. [테스트] 후기 PG suite 5개를 공유 `PgGuard` 하니스로 이관 — 같은 sweep.
10. [확장성] 통지 정책 스냅샷 도입 (심#7) — 플랫폼 에픽.
11. [플래키] `partial-perspective.spec.ts:167` 스크롤 단언 안정화 — 소유자 지정 필요.

**트리 위생 / 스펙 조정 (사용자 적용)**
12. CAP-15 기본값 점검·관리의 소유 에픽 결정 후 deferred-work 또는 해당 에픽 covers에 기록 (결정 필요).
13. 스펙 조정 제안: CAP-4 첫 마일스톤 문구에 "공식 뷰는 이번 증분에서 미리보기까지만" 명시; CAP-11 "AI 평가"의 이관 또는 문구 조정; CAP-7 "전제 변경→의존 합의 발견"의 소유자 지정.

**프로세스 교훈**
14. 다중 스토리 에픽의 심(seam)은 단일 세션 리뷰의 사각지대 — 이번 9개 심 발견이 입증. 회고의 심 리뷰를 유지하고, 에픽 내 3+ 스토리가 만나는 파일에 대해선 sweep 스토리에서 경계 점검.
15. 스토리 착수 전 환경 preflight(Docker/CI) 필수 — 1.14가 검증 단계에서 blocked되어 세션을 나눈 사례.
16. sweep 스토리 패턴(1.13) 유지 — 지연 정리의 실제 착지 수단.
17. 세션 로그 보존 정책 마련 — 이번 회고의 프로세스 분석은 플랜 기록으로 축소됨(부재 기록).

## Acceptance verdict

**accepted-with-open-items** (criteria: declared — 에픽 파일의 Done when 5개 기준)

- 티켓 14/14 완료(`pending_tickets` 없음) — 기각 사유 없음.
- DW2·DW3·DW4 구현 증거 확인, DW5 강제 구현(라이브 전송 미실시는 기록된 한정), DW1은 사용자 결정(E:73)으로 수용된 이탈 — 인간 결정이 기계 판정을 보강.
- 열린 항목: 위 액션 아이템 1–6, 11–13 (보안/프라이버시/무결성/검증 겸차·트리 위생) — 이 문서와 deferred-work로 추적됨.

## Open questions

1. CAP-15 기본값 관리를 어느 에픽이 소유하나? (액션 12 — 사용자 결정)
2. 영수증 토큰 first/last 분기(중복#①)가 의도인가? (액션 8)
3. CAP-11·CAP-7의 스펙 문구를 구현에 맞추나, 이후 에픽으로 이관하나? (액션 13)
4. `partial-perspective.spec.ts:167` 플래키의 소유자? (액션 11)

### 해결 (2026-10-24, 사용자 지시로 회고 권고 적용)

1. CAP-15 기본값 관리 → **epic-inputs-and-change 소유** (covers·Notes Decision 기록, spec CAP-15 범위 note).
2. 영수증 토큰 first/last → **의미 차이 없음 확인**: understanding/agreement는 단일 이벤트(`vec![recorded]`)를 커밋해 first==last; workbench만 다중 이벤트 배치에서 의도적으로 `.last()` 사용. 통합 시 스트림-명시 커서 권장(액션 8 유지).
3. CAP-11·CAP-7 → **이관**: AI 평가는 epic-facilitation-depth, 전제→의존 합의 발견은 epic-officialization-and-impact (각 에픽 covers·Notes 기록, spec 범위 note). CAP-4도 첫 마일스톤 미리보기 한정을 spec에 명시.
4. `partial-perspective.spec.ts:167` 플래키 → **다음 sweep/platform 스토리 소유** (deferred-work 기록). 회고 remediation 액션 1–6, 10–11도 deferred-work에 항목화.

## Assumptions

(대화형 실행 — 생략)
