---
type: initiative
title: "IdeaPot Shared Context 파일럿"
parent: none
covers: [CAP-1, CAP-2, CAP-3, CAP-4, CAP-5, CAP-6, CAP-7, CAP-8, CAP-9, CAP-10, CAP-11, CAP-12, CAP-13, CAP-14, CAP-15, CAP-16, CAP-17, CAP-18, CAP-19, CAP-20, CAP-21, CAP-22, CAP-23, CAP-24, CAP-25, CAP-26, CAP-27, CAP-28, CAP-29]
after: []
assignee: ""
risk: high
---

# IdeaPot Shared Context 파일럿

## Description

spec이 정한 공유 맥락, 비공개 AI 세션, 선택 공유, 이해와 합의의 분리, 변경 영향, 산출물과 외부 전달을 내부 파일럿 팀이 실제 사안에 쓰도록 만든다. capability·제약·하지 않을 일은 spec이 가진다. 첫 증분은 2주 팀 데모다(D52).

## Outcome

파일럿 팀이 실제 사안에서 spec의 success signal(SM-1–SM-3 달성, SM-C1–SM-C3 역효과 없음)을 당사자 검토로 확인한다.

## Requirements

spec의 CAP-1–CAP-29를 그대로 쓴다. 두 epic이 나눠 맡는 capability만 아래처럼 나눈다.

- I1 (CAP-2): MD 파일 입력과 사안 안의 직접 기여(주장 작성)를 원본·기여자·버전과 연결한다.
- I2 (CAP-2): MD 외 입력 채널(Git 문서, PDF·DOCX, 이미지, Slack·Teams, 온라인, 오프라인)을 원본·기여자·버전과 연결한다.
- I3 (CAP-9): 구성원이 개인 AI 세션에서 자기 접근 범위의 맥락에 질문하고, 답이 불확실성과 "일부 관점이 빠짐"을 드러낸다.
- I4 (CAP-9): AI 퍼실리테이터가 불확실성을 표시하며 관련 전문가에게 명료화를 요청한다.
- I5 (CAP-20): 관련 구성원의 참여 범위·이유·영향 대상을 확인한다.
- I6 (CAP-20): 제외된 당사자의 이의로 참여 범위와 근거를 재검토한다.
- I7 (CAP-1): 사안의 목적·요구·제약·불변 조건·원하는 산출물·제품 오너·관련 구성원을 확인하고 갱신한다.
- I8 (CAP-1): 불변 조건 변경이 관련 합의·산출물에 주는 영향을 찾는다.

## Done when

두 단계로 나눈다(사용자 결정, 2026-12-23). **개발 완료**는 1, 3, 4와 5의 경험 게이트다. **파일럿 확인**은 2와 5의 당사자 확인이고 epic-pilot-run이 맡는다. 개발 완료는 SM-1–SM-3이나 SM-C1–SM-C3이 확인됐다는 뜻이 아니며, initiative는 파일럿 확인이 끝나야 닫힌다.

1. CAP-1–CAP-29가 파일럿 팀 환경에서 동작한다.
2. 실제 사안 검토에서 SM-1–SM-3을 확인하고, 당사자가 SM-C1–SM-C3 역효과가 없음을 확인한다.
3. PostgreSQL과 Turso adapter가 같은 conformance suite를 CI에서 통과한다.
4. 실제 팀 자료를 넣기 전에 데이터 처리 승인 기준(DF-3)과 HTTPS·운영 envelope(DF-2)을 포함한 epic-pilot-readiness 엔트리 1의 결정이 모두 기록돼 있고, epic-pilot-readiness, epic-connector-inputs, epic-audit-and-deletion이 끝나 있다.
5. 화면을 가진 모든 표면이 spec의 경험 게이트를 통과하고, 합성 사안 내부 사용에서 SM-C1·SM-C2를 당사자가 확인했다. **(2026-11-22 면제: 에이전트 감사로 닫았고 당사자 확인은 충족되지 않아 사람 참가자가 처음 참여하는 단계로 이월한다. epic-experience-conformance Notes의 Decision 참고.)**

## Boundaries

spec capability 경계로 자른다. spec의 Non-goals는 범위 밖이다. Tracer path: 첫 epic의 KF-2 축약 흐름(로그인 → S-02 → S-03 → S-04 → 이해 확인 → S-08 → 최신 아님).

- Touch point: OpenAI API(`gpt-6-luna`) — 데이터 처리 결정 범위의 모델 호출; owner: epic-team-demo, epic-facilitation-depth, epic-facilitation-initiative(초안 제안·자동 질문의 새 호출), epic-pilot-readiness(프롬프트 분리, 데이터 처리 승인)
- Touch point: 파일럿 배포 시 endpoint 주입(DF-8) — 사용자 네트워크 RustFS의 첨부 bucket 설정; owner: epic-pilot-readiness
- Touch point: Git 호스트 — connector 문서 가져오기·권한 확인; owner: epic-connector-inputs
- Touch point: Slack API — 대화 가져오기·접근 경계 확인; owner: epic-connector-inputs. Teams API는 이월했고 재인셉션 때 소유 epic을 정한다
- Touch point: 온라인 자료 출처 — 웹 자료 가져오기; owner: epic-connector-inputs
- Touch point: 사설망 Docker 호스트 — 데모 compose 배포; owner: epic-team-demo
- Touch point: 파일럿 배포 호스트와 TLS 인증서 — HTTPS 파일럿 프로필; owner: epic-pilot-readiness
- Touch point: hosted CI — epic-pilot-readiness 엔트리 1에서 정할 remote; owner: epic-pilot-readiness(실행 증거), epic-turso-dev-cost(e2e·conformance job의 workflow 변경)

## References

- spec — _bmad-output/initiative-ideapot-shared-context/spec-ideapot-shared-context/spec-ideapot-shared-context.md, Capabilities·Constraints
- constraint — 같은 spec, Constraints(비공개 기본, NFR-1–6, 첫 마일스톤, UI e2e)와 open-decisions.md
- architecture — _bmad-output/initiative-ideapot-shared-context/architecture-ideapot-shared-context/architecture-ideapot-shared-context.md, AD-1–AD-15
- design — _bmad-output/initiative-ideapot-shared-context/ux-ideapot-shared-context/EXPERIENCE.md, DESIGN.md, mockups/
- decisions — _bmad-output/initiative-ideapot-shared-context/forge-ideapot-shared-context/decisions.md, D52–D62
- change — _bmad-output/initiative-ideapot-shared-context/change-ux-conformance-pilot-first/change-ux-conformance-pilot-first.md, §2.1·§4.4·§5.4

## Notes

- Decision: 2주 데모가 첫 증분이며 파일럿 범위 CAP-1–29는 유지한다 (사용자 결정, 2026-10-14, D52).
- Decision: epic 8개 구성과 데모 epic 스토리 14개를 승인했다 (사용자 결정, 2026-10-14, D59).
- Decision: epic-audit-and-deletion은 epic-backend-parity에도 의존한다. 변조 탐지 해시를 두 backend가 같게 내야 하기 때문이다 (승인 뒤 BMad 보정, 2026-10-14).
- Decision: I2(MD 외 입력 채널)는 에픽 3(파일·오프라인: MD·PDF·DOCX·이미지·오프라인/직접 기록)과 새 에픽 11 `epic-connector-inputs`(Git·Slack/Teams·온라인)로 나눈다. 에픽 1은 첫 마일스톤을 전달했으므로 CAP-7 전제 탐색은 에픽 5, CAP-11 AI 평가는 에픽 4, CAP-15 기본값 관리는 에픽 3이 이어 맡는다 (사용자 결정, 2026-10-28).
- Decision: CAP-4의 공식 내용 읽기 잔여는 에픽 5가 소유한다. spec 범위 note와 맞춘 것이며 에픽 1의 CAP-4(공식 내용 없음·비공식화 미리보기)는 그대로다. 에픽 5는 에픽 4의 attention list·방식 조립 계약·명령 묶음 규약도 이어 쓴다 (에픽 5 인셉션, 2026-11-01).
- Decision: 에픽 6은 에픽 5의 공식 내용 읽기·원인 어휘 확장 규약·재논의 반응(`reconsideration::react`, 실행 정지 포함)·topic 명령 prelude와 에픽 4의 attention list·`claim_review_need`를 이어 쓴다. 고객 계정·고객용 화면 없이 구성원이 고객 진술을 기록한다 (에픽 6 인셉션 제안, 2026-11-04, 사용자 승인 2026-11-11).
- Decision: 에픽 7은 3.13의 불변 조건 산출물 영향, 5.1·5.8·5.9의 공식 내용·재논의·실행 정지, 6의 명령 규약·고객 진술 영향과 4.7 attention을 이어 쓴다. 선택 산출물·개념·외부 전달과 KF-1–3을 13개 엔트리로 계획한다 (에픽 7 인셉션, 사용자 승인 2026-11-08).
- Decision: 에픽 11은 3.2·3.8·3.15의 입력·출처·미확인 모델·원인 기록·CLI 관리자, 5.8 재논의 반응, 4.7·7.11 attention, 7.8 출처 폐쇄형 외부 전달 적격성과 7.13 KF suite를 이어 쓰므로 initiative 순서에서 에픽 7 뒤(에픽 8 앞)로 옮긴다. 온라인 자료 tracer·운영자 소유 연결 secret·사안별 관리자 범위 허용·가짜 connector 서버를 기본안으로 13개 엔트리를 계획한다. Git 호스트·Slack/Teams API·온라인 자료 출처 touch point는 v1에서 가짜 서버로만 검증하고 실제 연결은 DF-3 뒤로 둔다 (에픽 11 인셉션 제안, 2026-11-11, 사용자 승인 2026-11-11).
- Decision: 파일럿 배포(DF-8, DF-2, DF-3 실자료 gate)는 epic-pilot-readiness가 맡는다 (사용자 결정, 2026-11-12).
- Decision: 순서를 epic-experience-conformance → epic-facilitation-initiative → epic-pilot-readiness → epic-connector-inputs(남은 엔트리) → epic-audit-and-deletion → 실제 사안 파일럿으로 바꾼다. epic-connector-inputs는 GitHub와 Slack을 유지하고 Teams를 이월한다. 29개 capability 범위는 유지한다 (사용자 결정, 2026-11-12, D63). 순서는 아래 두 결정이 epic-locale-completion과 epic-pilot-run을 더해 고쳤다.
- Decision: CAP-17의 경험 잔여(기본 보기, 시각 계약, `web` 문구의 카탈로그와 로케일, 보기 모드, 경험 게이트)는 epic-experience-conformance가, CAP-9(I4)·CAP-10·CAP-11의 AI 주도성 잔여(진행 상태, 초안 제안, 자동 질문)는 epic-facilitation-initiative가 맡는다. 에픽 1과 에픽 4가 전달한 부분은 그대로다 (change-ux-conformance-pilot-first, 사용자 승인 2026-11-12). 주장 초안 제안을 CAP-8의 잔여로 epic-facilitation-initiative의 covers에 더한 것은 그 epic Notes의 Assumption이다. epic-locale-completion은 capability가 아니라 UI 언어 제약(change §4.1 S-3, §4.2 A-2)을 이행하므로 covers가 비어 있다.
- Decision: 구조를 먼저 발표한다. 서버가 만드는 문장의 코드 전달과 한국어 기본 전환은 epic-locale-completion으로 나눠 epic-facilitation-initiative 뒤, epic-pilot-readiness 앞에 둔다. 그 전까지 기본 로케일은 영어다 (사용자 결정, 2026-11-12).
- Decision: epic-locale-completion을 거절·오류의 코드 전달(L1)만 맡도록 줄이고 한국어 기본 전환, 읽기 모델 문장의 코드 전달, 카탈로그 밖 문구 검사의 확장은 이월한다. 기본 로케일은 영어로 둔다. epic-pilot-readiness와 epic-pilot-run은 이 epic을 기다리지 않고 실자료 gate에서도 뺐다 (사용자 결정, 2026-11-22, 선택지 C).
- Decision: 실제 사안 파일럿을 티켓 트리의 닫는 hitl 항목으로 둔다. epic-pilot-run이 맡고 epic-pilot-readiness, epic-connector-inputs, epic-audit-and-deletion을 기다린다(2026-11-22 이전에는 epic-locale-completion도 기다렸다). 순서는 12 → 14 → 15 → 13 → 11 → 8 → 16이다 (사용자 결정, 2026-11-12).
- Decision: Turso 전체 브라우저 suite를 스토리의 차단 경로에서 뺀다. 스토리마다 Turso는 persistence conformance suite(memory·PostgreSQL·Turso 기록 동일)와 Turso 브라우저 smoke 묶음으로 확인한다. 전체 Turso 브라우저 suite는 `main`의 예약 실행과 epic 종료 때 돌리고, 그 실패는 스토리를 막지 않고 bug 티켓이 된다. PostgreSQL은 운영 backend이므로 전체 브라우저 suite가 계속 gate다. Turso 지원과 conformance 비교는 그대로다. smoke 묶음이 생기기 전에는 conformance와 변경이 닿는 spec의 Turso 실행으로 확인한다. 수단은 새 epic-turso-dev-cost(epic 17)가 맡고 epic-pilot-run은 그 epic을 기다리지 않는다 (사용자 결정, 2026-12-23).
- Decision: 개발 완료와 파일럿 확인을 나눈다. 사람의 참여나 판단이 곧 증거인 일(SM-C1 세션, 점검표의 사람 확인 두 항목, 질문 한도 값, 실제 사안)은 epic-pilot-run에 모으고 "아직 확인되지 않음"으로 둔다. 나머지 운영자 단계는 사용자가 입력을 주면 에이전트가 수행하고 사용자가 기록에 서명한다. 에이전트가 참가자 역할을 대신한 결과는 증거가 아니다. 이전 기록의 14.10은 16.2, 13.21은 16.3이다 (사용자 결정, 2026-12-23).
- Open question: DF-3 실제 팀 자료의 데이터 처리 승인 기준, OIDC, 검색 provider. 실제 팀 자료 전. 결정은 epic-pilot-readiness 엔트리 1이다.
- Open question: OQ-1–OQ-9, OQ-11, DF-8, UX-1, UX-2는 spec의 open-decisions.md에 결정 주체와 시점이 있다.
