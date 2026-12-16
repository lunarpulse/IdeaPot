---
title: '합성 사안 내부 사용 2회차: 에이전트 준비와 승인 기록'
type: 'chore'
ticket: '10'
created: '2026-12-16'
status: blocked
baseline_revision: 'adc373608088b8697b52aea9192051d8e292971b'
route: 'oneshot'
route_source: 'auto'
risk: 'medium'
review: 'none'
review_source: 'auto'
lenses_ran: []
review_loop_iteration: 0
followup_review_recommended: false
context:
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/epic-facilitation-initiative/story-2-sm-c1.md'
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/epic-facilitation-initiative/internal-use-2/session-guide.md'
  - '{project-root}/docs/internal-use.md'
warnings: ['human-steps-pending']
deferred: []
blocked_at: "2026-12-16"
blocked_reason: "Agent preparation done; the human SM-C1 session with pseudonyms A, B, C is not held yet and the session date is not set"
---

## Intent

**Problem:** 14.10은 사람이 합성 사안에서 SM-C1을 확인하는 세션이다. 모델·한도·백엔드 결정과 서면 승인이 이 저장소에 기록되지 않았고, 가명별 확인표·역할 로그인 점검표·진행자 기록 양식이 없다.

**Approach:** 런북 1단계(에이전트 몫)만 한다. 사용자 결정(2026-12-16)을 승인 기록으로 남기고, 1회차의 시드·역할 카드를 링크로 재사용해 준비 문서를 `internal-use-2/`에 둔다. 제품 코드·스택·참가자 답은 건드리지 않는다.

oneshot 사유: 문서 여섯 개를 한 번에 쓰는 코드 없는 작업이고 경계가 한 디렉터리에 한정된다.

## 사용자 결정 (2026-12-16, 그대로 기록)

- 14.10: OpenAI `gpt-6-luna`로 합성 사안 두 개를 직접 전송하는 것을 승인한다(`demo` 목적, 응답 저장 끔, 호스팅 도구 없음, D82 최소 기준). 참가자는 가명 A, B, C(실제 사람이 맡아야 사람 확인으로 센다), 90분, 질문 한도 10, 백엔드 PostgreSQL. **세션 날짜는 정해지지 않았다.**
- 같은 날 사용자가 정한 8.1(삭제 요청 권한), 8.2(서명 체크포인트), 13.8(호스티드 CI)은 이 티켓의 범위가 아니다.

## Tasks & Acceptance

- [x] `internal-use-2/session-prep.md` -- 승인 기록(날짜·모델·백엔드·한도·시간·범위), 사전 점검, 연기 규칙, 중단 사유 -- AC1·AC6·AC7
- [x] `internal-use-2/confirmation-sheet-{A,B,C}.md` -- 가명별 빈 확인표: 초안 판단, 자동 질문, SM-C1, 진행 상태, 낭독·순서·한국어 뜻을 따로 적는 칸, '미기록(본인 선택)'·'미확인' -- AC2–AC5
- [x] `internal-use-2/role-login-checklist.md` -- 역할별 로그인·로케일·구성원 점검 -- AC1
- [x] `internal-use-2/record-template.md` -- 에픽 14 Notes용 진행자 기록, 불참자 무응답, 사용자 전용 `Decision:` 면제 형식 -- AC7
- [ ] 세션 진행·참가자 확인·Notes 기록·티켓 종료 -- 사람 단계, 이 계획의 범위 밖

기준: 문서에 승인일 2026-12-16, 모델 `gpt-6-luna`, PostgreSQL, 한도 10, 90분, 응답 저장 끔, 호스팅 도구 없음, D82, 두 합성 사안·`demo`가 있고, 세션 날짜는 '사용자가 정한다'로 비어 있으며, 어떤 참가자 칸도 채워져 있지 않다.

## Implementation Notes

- 1회차 자료(역할 카드, 시드, 결함 분류)는 복사하지 않고 경로로 가리킨다. 가명 A·B·C의 역할(`iu-owner`·`iu-dev`·`iu-research`)은 가이드 제안이며 실제 배정은 사용자가 확정한다.
- 이 작업으로 `session-guide.md`는 바꾸지 않았다.

## Verification

**Manual checks:**
- 위 여섯 파일에 참가자 답·세션 날짜·비밀 값이 없는지 읽어 확인한다.

## Auto Run Result

상태 `built`(`done` 아님). **에이전트 몫(런북 1단계, 승인 기록)만 끝났다. 사람 세션 단계(참가자 확인, 날짜 확정, 스택 기동, Notes 기록, 티켓 종료)는 모두 대기 중이다.** 세션 날짜가 없으므로 스택을 띄우지 않았고, 실행한 코드·테스트·명령은 없다. 에픽 완료 조건 6은 미충족이다.
