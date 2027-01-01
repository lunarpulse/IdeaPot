---
type: epic
title: "파일럿 준비: 실자료 gate"
parent: initiative-ideapot-shared-context
covers: []
after: []
assignee: ""
risk: high
status: in-progress
---

# 파일럿 준비: 실자료 gate

## Description

실제 팀 자료를 넣기 전에 갖춰야 하는 결정, 배포, 복구, 승인 화면, 보안 잔여, 평가 절차를 한 epic이 맡는다. 지금까지 이 일들은 열린 결정(DF-2, DF-3, DF-8)과 이월 기록으로만 있었고 소유 epic이 없었다. 새 capability를 만들지 않는다.

## Outcome

제품 오너와 운영자가 실제 팀 자료를 넣어도 되는 조건을 하나씩 확인한다. 신호는 initiative Done when 4(실자료 전의 결정과 선행 epic)와 이 epic의 Done when이다.

## Requirements

- P1: 실자료 전에 사용자가 정할 결정을 날짜와 함께 기록한다: DF-2(복구 뒤 현재 상태를 다시 적용하는 기준 포함), DF-3(승인 변경의 대체·추가 의미 포함), DF-8, OQ-1, OQ-3, OQ-4(실사용 한도 값은 2026-12-23에 epic-pilot-run R5로 옮겼고 그때까지 10), OQ-5(실제 입력 예산), OQ-7, UX-1, UX-2, connector 자료의 AI 맥락 포함 여부와 그 전제인 숨은 문자 거절 집합, OTel span 속성 거부 processor의 처리, hosted CI에 쓸 remote — `spec-ideapot-shared-context/open-decisions.md` 해당 행; change §4.4 E-3 rebase 규칙 4; deferred-work "epic-connector-inputs 11.2 review (2026-11-12)"·"epic-connector-inputs 11.3 (2026-11-11)".
- P2: 파일럿 배포 프로필은 HTTPS로 제공하고 세션 쿠키에 Secure를 붙이며, RustFS endpoint(DF-8)와 결정된 한도·예산 값을 버전 있는 설정으로 주입한다. 환경 승격, 배포·롤백과 migration 순서·호환, 관측·alert 기준을 운영 문서로 둔다 — architecture Deferred "배포·운영 envelope", Consistency Conventions 인증·컨테이너·설정; D62.
- P3: 백업 주기·보존·책임자를 정하고, 복구한 사본이 현재 권한·철회·삭제 상태를 다시 적용한 뒤에만 읽기를 제공함을 복구 연습으로 확인한다. secret의 발급·회전·폐기 절차를 둔다 — architecture Consistency Conventions 사본·백업·Secrets, Deferred "배포·운영 envelope".
- P4: provider 데이터 처리 승인의 현재 범위·승인자·설정이 화면에 보이고 권한자만 바꾼다. 새 승인이 이전 허용 범위를 대체하는지 더하는지를 한 가지로 고정한다. 승인 없는 전송은 막는다 — open-decisions UX-2·DF-3; AD-11; architecture Deferred "provider 데이터 처리 승인"; change §4.4 E-6의 13.4 비고.
- P5: 모델 호출에서 제품 지시와 구성원이 기록한 텍스트를 분리해 보낸다 — deferred-work "Deferred from: code review of story-untitled-6-plan (2026-10-19)".
- P6: advisory-lock guard 연결을 한도가 있는 pool 소유 아래 두고, SSE 인가는 통지 정책 스냅샷으로 판정한다 — deferred-work "Deferred from: epic-team-demo retrospective (2026-10-24)" retro actions 6·10.
- P7: 이전 세대 `/session` 화면만 쓰던 서버 함수를 런타임 접근면에서 뺀다. 파일은 삭제하지 않는다 — change §2.4 legacy; spec Constraints 기존 코드(D32).
- P8: conformance, gate, compose e2e가 hosted CI에서 통과한 실행 기록을 남긴다 — deferred-work 같은 절의 "hosted-CI evidence pending"; architecture Deferred "Turso adapter 착수".
- P9: SM-1–SM-3과 SM-C1–SM-C3을 당사자 검토로 확인하는 평가 절차 문서와 실제 모델 점검표를 둔다. 평가는 실제 사안 1건의 참가자 확인표와 진행자 관찰 기록이며 숨은 행동 수집을 하지 않는다 — spec Success signal·Assumptions A4; open-decisions OQ-3; D82.

## Done when

1. open-decisions의 DF-2, DF-3, DF-8, OQ-1, OQ-4(범위·단위와 임시 값 10), OQ-5, OQ-7, UX-1, UX-2가 날짜 있는 결정이고 OQ-3의 평가 표본과 확인 방법이 정해져 있다.
2. 파일럿 배포 프로필이 HTTPS와 Secure 쿠키로 뜨고, 운영 문서의 절차대로 migration을 포함한 배포와 롤백을 한 번씩 수행했다.
3. 백업을 뜬 뒤 생긴 철회와 구성원 제거가 복구 뒤에도 적용돼 있음을 복구 연습으로 확인했고, secret 회전을 한 번 수행했다.
4. 데이터 처리 승인의 범위와 권한자가 화면에 보이고 승인 없는 범위의 모델 전송이 막힌다.
5. 프롬프트 분리, 연결 bounding, 통지 스냅샷, legacy 접근면 축소가 테스트로 확인되고 hosted CI의 통과 기록이 있다.
6. 평가 절차 문서가 있고 실제 모델 점검표를 합성 사안으로 한 번 수행했다. 사람이 답할 두 항목은 `not checked`로 남고 epic-pilot-run 엔트리 4가 맡는다.

## Boundaries

배포 프로필, 운영 절차, 보안 잔여, 승인 화면, 평가 절차다.

Not: 원문 삭제 완료와 서명된 checkpoint(epic-audit-and-deletion), connector(epic-connector-inputs), 화면 구조와 경험 게이트(epic-experience-conformance), AI 동작(epic-facilitation-initiative), 거절·오류의 코드 전달(epic-locale-completion)과 이월한 한국어 기본 전환, OIDC와 검색 provider의 구현(DF-3 결정이 요구하면 엔트리를 더한다), 실제 사안 파일럿의 수행(epic-pilot-run).

## References

- change — _bmad-output/initiative-ideapot-shared-context/change-ux-conformance-pilot-first/change-ux-conformance-pilot-first.md, §2.4 기술 영향·§4.4 E-3·E-6·§5.4
- decisions — _bmad-output/initiative-ideapot-shared-context/spec-ideapot-shared-context/open-decisions.md, DF-2·DF-3·DF-8·OQ-1·OQ-3·OQ-4·OQ-5·OQ-7·UX-1·UX-2
- constraint — _bmad-output/initiative-ideapot-shared-context/architecture-ideapot-shared-context/architecture-ideapot-shared-context.md, AD-8·AD-11·AD-12, Consistency Conventions(사본·백업, Secrets, 설정, 컨테이너, 인증), Deferred(배포·운영 envelope, provider 데이터 처리 승인)
- spec — _bmad-output/initiative-ideapot-shared-context/spec-ideapot-shared-context/spec-ideapot-shared-context.md, Constraints(provider, 기존 코드, 증거 경계)·Success signal·Assumptions A4
- prd — _bmad-output/initiative-ideapot-shared-context/prd-ideapot-shared-context/prd-ideapot-shared-context.md, §8
- deferred — _bmad-output/initiative-ideapot-shared-context/deferred-work.md, "code review of story-untitled-6-plan (2026-10-19)"·"epic-team-demo retrospective (2026-10-24)"·"epic-connector-inputs inception (2026-11-11)"·"epic-connector-inputs 11.2 review (2026-11-12)"·"epic-connector-inputs 11.3 (2026-11-11)"
- decisions — _bmad-output/initiative-ideapot-shared-context/forge-ideapot-shared-context/decisions.md, D60·D62

## Notes

- Assumption (2026-12-30): Ticket 13.31 was created after the fix to link its unticketed plan. This epic owns the pilot release procedure used by 13.16.

- Waits on epic-experience-conformance because: 승인 화면은 공용 컨트롤과 경험 게이트 위에 놓이고, legacy 접근면 축소는 a11y 게이트가 제품 화면으로 옮겨진 뒤(12.12)에 하며, hosted CI는 compose e2e job을 돌리고, 평가 절차는 내부 사용 기록(12.14)을 입력으로 쓴다.
- Waits on epic-facilitation-initiative because: 프롬프트 분리는 그 epic이 더한 초안 제안·자동 질문 호출과 가짜 모델까지 덮어야 하고(14.8 뒤), 승인 화면은 그 epic이 바꾼 S-12(14.6, 14.7) 뒤에 놓이며, 실제 모델 점검표는 진행 상태와 한도 소진을 확인한다.
- Decision: 평가 절차와 실제 모델 점검(엔트리 9)은 기본 로케일(영어)로 한다. 한국어 기본 전환을 이월했으므로 epic-locale-completion을 기다리지 않는다 (사용자 결정, 2026-11-22).
- Decision: 파일럿 배포(DF-8, DF-2, DF-3 실자료 gate)는 이 epic이 맡는다 (사용자 결정, 2026-11-12).
- Decision: 화면 정합과 AI 주도성 뒤, connector의 남은 엔트리와 원문 삭제 앞에 둔다. 실제 팀 자료는 이 epic, epic-connector-inputs, epic-audit-and-deletion이 끝난 뒤에 넣는다. 2026-11-12 결정이 epic-locale-completion과 한국어 기본 로케일을 선행으로 뒀으나 2026-11-22에 이월해 뺐다 (사용자 결정).
- Guard: epic-connector-inputs 엔트리 5(connector 자료를 인용한 기록의 AI 맥락·외부 전달 제외) 전에는 e2e 프로필 밖 배포에서 `IDEAPOT_CONNECTORS_CONFIG`를 설정하지 않는다. 엔트리 2의 커밋된 파일럿 프로필은 connector 연결 설정을 두지 않고, epic-connector-inputs 엔트리 14가 커밋하지 않는 override로 시험 연결을 더한다.
- Note: 이 epic이 더하는 거절과 사용자 문장(엔트리 4의 승인 화면과 전송 차단 거절, 엔트리 7의 응답)은 12.3의 경로대로 닫힌 코드로 전달하고 문장은 카탈로그(영어·한국어)에서 고른다.
- Decision: DF-3 — OIDC와 검색 provider는 파일럿에 두지 않는다. 로컬 계정과 지금의 직접 조회로 하고 파일럿 뒤에 다시 본다. 이 epic에 구현 엔트리를 더하지 않는다 (사용자 결정, 2026-11-12, D82).
- Decision: 복구 뒤 "현재" 상태의 기준 — 철회·삭제 기록(내용 없이 대상 ID와 시각)을 백업과 따로 보관하고, 복구 뒤 그 기록을 다시 적용한 다음에만 읽기를 연다. 엔트리 3이 이 기준으로 연습한다. 삭제가 백업 사본에 이르는 방식은 epic-audit-and-deletion 인셉션에서 엔트리 3의 절차와 맞춘다 (사용자 결정, 2026-11-12, D81).
- Decision: OTel span 속성 거부 processor(`authorization`·`cookie`·`url.query`·`url.full`)는 엔트리 11(운영 envelope)에 넣는다 (사용자 결정, 2026-11-12, D81).
- Decision: 13.8의 hosted CI는 자체 호스팅 Gitea의 `myoungki/IdeaPot`과 Gitea Actions를 사용한다. 기존 `.github/workflows/ci.yml`·`determinism.yml`의 검증 범위는 유지한다. 비공개 GitHub 저장소를 사용한다는 2026-11-12 결정을 대체한다 (사용자 결정, 2026-11-30, D81).
- Decision: connector 자료는 파일럿에서 AI 맥락에 넣지 않는다. 지금의 제외를 유지하고 "일부 관점이 빠짐"으로 표시하므로 숨은 문자 거절 집합은 정하지 않는다 (사용자 결정, 2026-11-12, D82).
- Decision: 엔트리 1의 결정 묶음 — HTTPS는 사설망 유지와 내부 CA 인증서, 운영 envelope은 단일 호스트 최소 운영, DF-8은 호스트의 k3d에 설치할 RustFS를 파일럿 배포 때(엔트리 2, 11) 기록, DF-3 승인 주체는 운영자(사용자)이고 최소 기준은 학습 미사용·응답 저장 끔과 호스팅 도구 미사용·abuse 로그 최대 30일 수용·하위 처리자 목록 확인과 기록, 새 승인은 이전 범위를 대체, OQ-1은 운영자를 CLI로 지정, OQ-3은 실제 사안 1건의 참가자 확인표와 진행자 관찰, OQ-4 값은 내부 사용 2회차(14.10)의 소진 기록을 보고 정하고 그때까지 10, OQ-5는 파일럿 자료 표본을 재서 엔트리 11에서 정함, OQ-7은 요청 삭제, UX-1·UX-2는 해당 스토리의 수용 기준. 세부는 open-decisions.md와 decisions.md D81–D82 (사용자 결정, 2026-11-12).
- Assumption: tracer는 엔트리 2다. 파일럿 프로필 하나를 HTTPS로 띄워 로그인과 사안 열기까지 확인한다. 엔트리 1은 결정(hitl)이라 앞에 둔다. 운영 envelope(설정 주입, 배포·롤백, migration 순서, 관측·alert)은 엔트리 11로 나눴다.
- Assumption: 제안서 초안 13.6의 retro action 5(오류 계약의 타입 변환)는 epic-locale-completion으로 옮겼다. 2026-11-22에 그 epic은 이 계약(거절·오류의 코드 전달)만 맡도록 줄였다. 남은 두 수정은 코드와 검사가 달라 엔트리 6(advisory-lock)과 12(통지 스냅샷)로 나눴다.
- Assumption: OQ-5(실제 입력 예산), 승인 변경의 대체·추가 의미, 복구 기준, 숨은 문자 거절 집합, span 속성 processor, hosted CI remote를 엔트리 1의 결정 묶음에 더했다. 제안서 초안 13.1의 목록에는 없었다.
- Assumption: 엔트리 2, 11, 3, 8, 9는 hitl이다. 인증서와 호스트 이름 준비, 배포·롤백 수행, 복구 연습과 secret 회전, remote에 올리기, 실제 모델로 점검표 수행은 사람이 한다.
- Assumption: 닫는 통합 e2e suite를 따로 두지 않는다. 각 엔트리의 검사와 hosted CI 실행(엔트리 8)이 그 역할을 한다.
- Assumption: 엔트리 1(결정), 6, 12는 선행 조건이 없어 epic 12·14가 진행 중일 때도 시작할 수 있다. 결정은 일찍 내릴수록 좋고, 6과 12는 다른 엔트리와 같은 코드를 건드리지 않는다. 엔트리 2, 11, 3(배포 프로필과 운영 절차), 7, 8도 epic-locale-completion과 같은 코드를 건드리지 않아 그 epic을 기다리지 않는다. 엔트리 4(S-12와 새 거절)와 5(모든 모델 호출 경로)는 그 epic이 문장을 옮기는 서비스와 겹치므로 기다린다. 한 checkout에 cargo 실행 에이전트 하나 규칙으로 순서대로 실행한다. 진행 상태 전달은 SSE가 아닌 요청 응답 스트림으로 정해져(D77) 12와 epic-facilitation-initiative 엔트리 1은 서로의 순서를 정할 필요가 없다.
- Decision: 이 breakdown(엔트리 12개와 순서)과 위 Assumption 줄의 선택을 승인했다. Open question 줄은 열려 있다 (사용자 승인, 2026-11-12).
- Requirement (spine review 2026-11-12): 엔트리 3은 복구용 기록이 공유 철회·삭제·구성원 제거·참여 범위 축소를 모두 담고, 정본 이벤트와 같은 AD-2 batch로 내보내며, 내구 반영 cutoff까지 연속성이 증명되지 않거나 기록이 없음·손상·낡음이면 읽기를 열지 않음을 연습에서 확인한다(commit 직후 기록 저장 전 장애 포함). 소유 모듈은 epic-audit-and-deletion과 같은 codec·replay fixture를 쓴다 (architecture 사본·백업 행).
- Requirement (spine review 2026-11-12): 엔트리 4는 승인 key `(사안, provider, 호출 목적)`의 대체와 expected version 충돌, 그리고 승인 교체와 dispatch 경합(이전 승인으로 준비된 요청이 재검사 없이 전송되지 않음)을 검사한다. 승인 기준의 abuse 로그 문구는 법적·위해 방지 예외까지 운영자가 기록한다 (AD-11, architecture Deferred).
- Requirement (spine review 2026-11-12): 엔트리 2는 reverse proxy 제품·버전, 내부 CA 배포·갱신, upstream 직접 노출 차단, `COOKIE_SECURE=true`, buffering·압축·idle timeout을 정하고 TLS 경유로 최종 결과 전에 진행 단계가 도착함을 확인한다. 엔트리 11은 롤백 전에 이전 바이너리와 현재 DB 스키마·payload의 호환을 확인하고 불가능하면 읽기·쓰기를 열지 않음을 확인한다. 기본 compose의 `postgres:18`은 spine이 적은 18.6 고정과 달랐고 2026-11-12에 `postgres:18.6@sha256:…`(k8s와 같은 digest)로 맞췄다(CT-5).
- Decision: 13.13(e2e 15초 타임아웃 플레이크 조사) 계획 STOP S1–S8을 권장값으로 확정한다(사용자 결정, 2026-11-24): S1 조사·분류·시험 쪽 수정은 항상 포함하고 제품 수정은 증거가 뒷받침하는 최소만(DP1), 나머지는 새 엔트리 후보. S2 증거는 저장소 밖 `/tmp/ideapot-1313/`에만 모은다(실행 래퍼, PG 로깅 오버라이드, 부하 샘플러, 기존 요청 로그). S3 증거용 전체 실행은 백엔드당 2회 이상, 최종은 같은 트리에서 백엔드당 연속 2회 전부 통과(코드가 바뀌면 횟수 재시작, 실패 2회면 중단). S4 13.13 안의 제품 수정은 이중 첫 읽기 제거(web만, 사안 페이지도 이중이면 모든 라이브 읽기로 확장)뿐이며 사안별 병렬 읽기는 제외. S5 수정 뒤에도 PG 타임아웃이 남으면 새 제품 성능 엔트리를 만들고 13.13의 최종 확인과 13.8이 그것을 기다린다. S6 시험 쪽 수정마다 경합을 되살리는 가드 실패와 실패했던 백엔드의 `--repeat-each 10`, 제품 수정은 가드·무거운 계정 전후 수치·연속 3회 통과. S7 '느린 읽기' 예산 절은 후보로만. S8 격리 태그·재시도는 쓰지 않는다. 순서는 13.13을 끝까지 한 뒤 14.2. 12.25 전체 게이트가 가설의 출발점(홈 읽기가 사안 수에 따라 느려지고 방문마다 두 번 돎, PG 전역 advisory lock·연결 5개)을 남겼다.
- 엔트리 13 e2e 15초 타임아웃 플레이크 조사 (2026-11-25): done. PG 전체 실행이 같은 순번(#177 `invariant-impact:34`, #199 `overview-decision-usability:221`, #255 `work-mode:41`)에서 세 번 모두 실패했고, 트레이스가 원인을 보였다: 홈 목록이 라이브 변경마다 `read_attention_reflected`를 새로 보내고 앞선 읽기는 응답까지 연결을 쥐어(서버의 홈 읽기는 사안 수에 비례해 느리고 PG 전역 advisory lock 아래 순차), 대기 읽기 4~5개 + 이벤트 스트림 = 호스트당 6연결이 되면 다음 `goto`·로그아웃이 전송되지 않았다(Chromium 한도는 정황 근거이며 직접 확인하지 않음). `use_home_attention`을 single-flight + trailing 1로 고치고(첫 읽기는 이벤트 스트림 첫 프레임을 기다리되 3초 폴백, 리셋 전에 보낸 답은 적용하지 않음) 시험 쪽 경합 넷(`response.text()` 이동 뒤 읽기 전반, `route.fetch` 정리, `attention-surfaces` 픽스처의 첫 프레임 선행 대기, `experience-tracer`)을 같은 강도로 고쳤다. 수정 뒤 PG·Turso 연속 두 번 267 passed(PG 30–35분 ← 52–56분). 남은 것은 후보: 서버 쪽 홈 읽기 비용(사안 수 비례, PG 락·풀 5 — 새 제품 성능 엔트리를 사용자 결정 뒤 만든다), 다른 라이브 읽기 훅의 같은 꼴, F3(끝내 답하지 않는 요청이 뒤 읽기를 막음), 종료 시점 wasm 패닉(원인 미상), 디스크 압박(`deferred-work.md` 13 절). 13.8(hosted CI)은 이제 이 결과 위에서 시작할 수 있다.
- Decision: 엔트리 14(홈 읽기 서버 비용과 라이브 읽기 훅의 단일 비행 정리)를 만든다(사용자 결정, 2026-11-25). 범위는 deferred-work 「Deferred from: epic-pilot-readiness 13 e2e timeout flakes (2026-11-25)」의 후보 (i)·(ii)·(iii)이고, 순서는 14.2 다음에 13.14, 그다음 12.26, 그다음 13.8이다. 13.8(hosted CI)의 `after`에 14를 더했다(12.26은 13.14에 의존하지 않고 실행 순서만 뒤다). 계획은 migration·색인·잠금 결정을 사용자 STOP으로 묻는다.
- Decision: 13.14(홈 읽기 서버 비용과 라이브 읽기 훅의 단일 비행 정리) 계획 STOP S1–S8을 권장값으로 확정한다(사용자 결정, 2026-11-26): S1 PG 읽기 빠른 길(따라잡힌 상태면 ledger barrier를 공유로 잡고 쓰지 않음, 아니면 지금 경로)을 먼저 하고, 수정 뒤 표적 측정이 기준(사안 350개·동시 3의 최대가 기준선의 절반 이하이면서 2.5초 이하)을 못 넘으면 여러 사안 한 번 읽기 스냅샷을 묻지 않고 이어서 한다. S2 앱 pool 5는 그대로 두고 대기 신호만 엔트리 11에 넘긴다. S3 `events` 색인·migration은 만들지 않는다. S4 F3은 서버 쪽 시한 — 범위 없는 홈 읽기가 20초 안에 끝나지 않으면 기존 `unavailable`로 답한다(브라우저가 요청을 끊을 수 없으므로). S5 공용 single-flight helper를 홈 사안 목록, 전문가 요청 두 목록, 사안 프레임 panel 읽기 hook과 프레임 attention 300 ms 대기에 적용하고 나머지 live 읽기는 예외로 남긴다. S6 시간 측정은 저장소 밖 `/tmp/ideapot-1314/`(수치는 계획과 deferred-work에 복사), 잠금·쓰기 구조 시험은 `pg_workbench.rs`. S7 최종 PG 전체 두 실행 각각 홈 읽기 최대 5초 미만·5초 이상 0개·1초 이상 12개 이하, 표적 측정은 기준선의 절반 이하. S8 기준선은 표적 측정 + flush 귀속 실험 + 기준선 트리 PG 전체 1회, 최종은 같은 트리에서 PG 연속 2회 + Turso 1회.
- 엔트리 14 완료(2026-11-26): PG projection의 따라잡힌 읽기는 공유 barrier와 읽기 전용 트랜잭션을 쓰고, 뒤처진 읽기만 배타로 따라잡는다. 전체 홈 attention 읽기는 서버에서 20초로 제한하고, 지정된 live 읽기에 단일 비행·권한 reset 보호를 적용했다. 350사안·동시 3명 표적 중앙값은 기준 18.04/17.84초에서 최종 0.673/0.686초(조용/쓰기)로 줄어 K1b는 생략했다. 최종 전체 e2e는 PG 2회와 Turso 1회 모두 275/275; PG 홈 읽기 최대 0.912/1.076초, 5초 이상 0/0개다. 리뷰 수정과 잔여 범위 밖 프레임 복구 한계는 계획 Review Triage Log와 deferred-work 13.14 절에 기록했다.
- Decision: 사람 손이 필요한 엔트리를 에이전트가 먼저 끝낼 몫과 사람의 수행·확인 몫으로 나눈다 (사용자 승인, 2026-12-12). 13.2·13.11·13.3은 시험 CA·합성 자료로 하는 구현·문서·스크립트 연습만 맡아 비 hitl이 되고, 실제 호스트·인증서 확인(13.15), 자료 표본 측정과 파일럿 호스트의 배포·롤백·alert 수행(13.16), 파일럿 환경의 백업 복구·secret 회전 수행(13.17)이 hitl로 따로 선다. 13.10(정리)은 새 셋도 기다리고, 11.14는 13.15와 13.17을 기다린다.
- Decision: 복구용 기록·AD-2 내보내기·내구 cutoff·복구 뒤 읽기 재생 게이트(위 엔트리 3의 spine review 요구)는 새 엔트리 13.18이 맡는다. 코드에 아직 그 기록이 없고 커밋 경로를 바꾸는 큰 변경이라 13.3(백업·복구 절차·secret 회전과 합성 연습)에서 나눈다. 13.17과 13.10은 13.18도 기다린다 (사용자 승인, 2026-12-13). 13.3의 정기 백업 값은 매주 12개 보존과 매 승격 직전(사용자 결정, 2026-12-13); 복구용 기록은 되살릴 수 있는 어떤 백업보다 오래 보존한다.
- Decision: 13.17의 에이전트 몫(기록 양식, 복구 뒤 접근 확인용 canary 절차, 양식 검사기)은 새 비 hitl 엔트리 13.19로 나누고 13.17은 운영자의 수행만 맡는다. 양식은 `docs/pilot-records.md`이고 운영 문서의 일부다 (사용자 승인, 2026-12-14).
- Decision: P8의 compose e2e hosted 실행은 initiative Notes의 2026-12-23 결정을 따른다: Turso는 push·PR의 smoke 실행과 예약 전체 실행으로 나뉜다. `docs/hosted-ci-evidence.md`의 Turso 행은 epic-turso-dev-cost 엔트리 1이 고친다 (사용자 결정, 2026-12-23).
- Decision: 13.8의 증거는 실행한 workflow의 revision을 적으면 epic-turso-dev-cost 엔트리 1 앞뒤 어느 모양의 workflow로 남겨도 된다. 13.8과 그 엔트리는 서로 기다리지 않는다 (사용자 결정, 2026-12-23).
- Decision: 13.8, 13.15, 13.16, 13.17, 13.20의 기계적인 단계는 사용자가 접근·이름·인증서·credential·값을 주면 에이전트가 수행하고 관찰해 기록하며, 사용자는 기록마다 한 번 서명한다. "운영자 자신의 진술만 증거"라는 런북 규칙을 이것으로 바꾸고 새 엔트리 22가 문서와 검사기를 맞춘다. 비용·한도·담당 같은 값과 승인은 계속 사용자가 정한다. 13.21은 epic-pilot-run 엔트리 3으로, 13.20의 사람 확인 두 항목은 그 epic의 엔트리 4로 옮긴다 (사용자 결정, 2026-12-23).
- 2026-12-24 pilot evaluation (synthetic), entry 20, run by an agent, signed by the user on 2026-12-25: model gpt-6-luna, participants 0; SM-1, SM-2, SM-3, SM-C1, SM-C2, SM-C3: not asked; checklist: 6 passed, 1 failed, 1 not run, 2 not checked; findings: Private questions, AI output came in Korean on the English screen (entry 24); L2 input: none. `missing-perspectives-notice` is `not run` by the user's decision: the notice was seen in the breadth and depth check, not in a private question.
- Assumption (2026-12-19): 13.9 prepares the evaluation procedure, checklist and blank forms without waiting for 14.10. Only the user's synthetic-case run (13.20) needs the SM-C1 record from 14.10 (changed on 2026-12-23: 13.20 no longer waits for it, and 14.10 is now 16.2). The refactor sweep (13.10) waits for the recorded run before the real-case pilot (16.1).
- Decision (2026-12-24, the user asked for the epics to be built autonomously): the refactor sweep (13.10) no longer waits for 13.8, 13.15, 13.16, 13.17 and 13.20. Those tickets record what a person ran or signed and change no code. 16.1 now names 13.8, 13.15, 13.16 and 13.17 itself, so the real-case pilot still waits for all of them. Cleanup found in those runs becomes its own ticket.
- 2026-12-24: 13.28 and 13.29 are two small defects that earlier reviews had deferred. They need no decision and no person, so the agent cut and built them while the remaining tickets wait. 13.30 repairs a test helper that failed one hosted PostgreSQL run.
- Decision (2026-12-25, user): the macOS golden replay runs daily and on manual dispatch, no longer per push or pull request. GitHub assigned no macOS runner within 15 minutes in 8 of the 15 runs before the change and marked those commits as failed. A drift that shows only on macOS is found up to a day later. The Ubuntu replay stays on every push, and the check `Required: golden replay` keeps its name.
- Decision (2027-01-01, user): 13.17 runs without a separate backup disk and without encryption, and the host's disks stay as they are. The backups of the workstation pilot go to `$HOME/ideapot-pilot-backup`, in the same machine as the pilot: on another disk than the pilot's data (the Docker volumes) and on the same disk as the pilot's folder (`.env`, certificates). A failure of that disk loses the backups together with that folder, and whoever can read it can read the pilot's database and attachments. The pilot held only synthetic material when the decision was made. The separate backup of the secrets stays encrypted with a passphrase.
- Decision (2027-01-02, user): 13.17 is set aside so that other tickets go first. It stays open and is not dropped. On the pilot host, steps A1 (code copy of `871fb403`) and A2 ran and A3 did not finish: no backup exists, no backup timer is installed and no secret was rotated. The wrappers, the canary files, an empty `$HOME/ideapot-pilot-backup`, the accounts `pilot_test2` and `pilot_test3` and the attachment store's binding stay for a resume, which starts at A1 or A3; no canary topic exists yet. Until 13.17 is done only synthetic material goes into the pilot, unless the user decides otherwise in words. 11.14 and 16.1 still wait on 13.17. The user released 13.33 from that wait the same day.
