---
type: epic
title: "AI 주도성: 진행 상태 표시, 초안 제안, 자동 질문 경로"
parent: initiative-ideapot-shared-context
covers: [I4, CAP-8, CAP-10, CAP-11]
after: []
assignee: ""
risk: high
status: done
---

# AI 주도성: 진행 상태 표시, 초안 제안, 자동 질문 경로

## Description

AI 퍼실리테이터가 호출을 기다리기만 하지 않고, 하는 일을 알리며, 초안을 제안하고, 한도 안에서 구성원에게 먼저 묻게 한다. 지금은 AI가 사용자가 호출할 때만 동작하고 작업 중 상태를 보이지 않는다. 이해 정렬·입장·동의·합의는 계속 사람의 명령으로만 기록한다(AD-10).

## Outcome

구성원이 AI 작업 중 현재 단계를 알고, AI의 초안과 질문을 받아 자기 판단으로 채택하거나 답하며, 자동 질문이 정한 한도에서 멈춘다. 신호는 epic-pilot-run이 확인하는 합성 사안 내부 사용 2회차와 실제 사안 검토의 SM-C1(부담이 늘지 않음)이다.

## Requirements

- E1 (I4): AI 작업(답변, 요약, 문구 제안, 폭과 깊이 점검, 초안 제안, 자동 질문)은 요청 뒤 완료 전까지 서버가 실제로 지난 단계의 이름과 경과를 요청자에게 텍스트로 알린다. 진행 신호에 내용과 기록 식별자를 넣지 않고 ledger에 쓰지 않는다. 진행 표시는 성공이나 합의를 뜻하지 않는다. 실패·시간 초과·한도 소진은 진행과 구분해 알리고 보존된 입력과 다시 시도 경로를 둔다. I4는 여기서 CAP-9 전체의 진행 표시를 대표한다. 개인 질문의 답(I3)에도 같은 표시가 붙는다 (change §4.1 S-6, §4.2 A-3, §4.3 U-1; AD-8·AD-13·AD-15).
- E2 (CAP-11): AI 초안 제안은 요청자의 비공개 파생물이다. 채택은 사람이 내용을 확인하고 실행하는 명령으로만 기록된다. 제안마다 생성 표시, 근거 사용 기록, "일부 관점이 빠짐"을 유지한다. CAP-11의 핵심 질문 채택이 이 규약을 따르고, 문구 제안(5.6)과 주장 초안(E3)도 같은 규약을 쓴다 (spec CAP-11; AD-5·AD-10).
- E3 (CAP-8): AI는 자료에서 주장 초안을 근거 인용과 함께 제안한다. 형태와 검증 상태는 사람이 고른다. AI가 "검증된 사실"을 미리 고르지 않는다 (spec CAP-8 success·NFR-2).
- E4 (CAP-10): 자동 질문과 AI의 자기 질문·하위 호출은 시작 전에 정한 하나의 유한 한도 안에서만 진행한다. 한도가 없으면 시작하지 않는다. 차감은 AD-2 경로로 원자적이다. 소진되면 미해결 상태와 다음 확인 대상을 남기고 멈춘다. 추가 진행은 명시 재개와 새 한도로 기록된다 (spec CAP-10·NFR-6; EXPERIENCE Interaction Primitives 자동 질문 항목; D61).
- E5 (I4): AI가 구성원에게 먼저 내는 질문은 사안·이유·대상·공개 범위를 보이고 비공개 기본을 따른다. 기존 답으로 풀리는 질문은 4.3이 만든 재사용 판단으로 다시 묻지 않는다. 무응답은 미해결이며 이해나 동의가 아니다. 자동 질문과 그 답은 사람의 채택 명령 없이 이해 확인 질문 집합이나 이해 정렬에 들어가지 않는다 (spec CAP-9 success; AD-10).
- E6 (CAP-10): 한도의 적용 단위·값·전문가 대상 질문의 포함·재개 권한은 S-12에, 현재 세션의 잔여·소진·자동 진행 상태와 설정 경로는 S-03에 보인다. 값은 버전 있는 설정에서 온다 (EXPERIENCE Interaction Primitives·S-12; open-decisions OQ-4).
- E7 (I4): 2026-12-23에 epic-pilot-run R4로 옮겼다. 초안 제안과 자동 질문이 질문·알림 부담을 늘리지 않는지 합성 사안 내부 사용에서 당사자가 확인한다 (change §3.3 위험과 완화; spec Success signal SM-C1).

## Done when

1. AI 작업 중 요청자가 현재 단계와 경과를 보고, 진행 신호에 보호 내용이 없으며, 실패·시간 초과·한도 소진이 성공과 구분된다.
2. AI 초안 제안(핵심 질문, 문구, 주장)은 비공개 파생물로 남고, 사람의 명령 없이는 주장·이해 정렬·입장·동의·합의 기록이 생기지 않는다.
3. 자동 질문은 한도가 설정되고 구성원이 명시적으로 시작한 때에만 진행하고, 자기 질문과 하위 호출까지 같은 한도를 차감하며, 소진되면 미해결과 다음 확인 대상을 남기고 멈춘다. 재개는 명시 행동과 새 한도로 기록된다.
4. 정책 값이 S-12에, 잔여·소진·자동 진행 상태가 S-03에 보인다.
5. 흐름이 지연 단계가 있는 가짜 모델로 PG·Turso compose 배포 프로필 e2e를 통과하고 화면이 경험 게이트를 통과한다.
6. **(2026-12-23에 epic-pilot-run Done when 4로 옮김. 이 epic에서는 확인되지 않았다.)** 합성 사안 내부 사용 2회차에서 참가자의 SM-C1 확인 결과가 기록돼 있다.

## Boundaries

AI 세션(`ai_session`)과 모델 호출 경로, S-03과 S-12의 해당 표시다.

Not: 화면 구조와 보조 패널(epic-experience-conformance), 모델 프롬프트의 지시·자료 분리(epic-pilot-readiness), 파일럿 실사용 한도 값(OQ-4, epic-pilot-readiness), 기존 서버 문장의 코드 전달(epic-locale-completion; 이 epic이 새로 만드는 단계 이름과 문장은 처음부터 코드로 전달한다), AI vision과 AI 산출물 본문 생성(deferred-work), AI가 이해 정렬·입장·동의·합의를 기록하는 일(AD-10이 금지).

## References

- change — _bmad-output/initiative-ideapot-shared-context/change-ux-conformance-pilot-first/change-ux-conformance-pilot-first.md, §1.3 방향·§3.3·§4.1 S-6·§4.2 A-3·§4.3 U-1·§4.4 E-6·부록 C
- spec — _bmad-output/initiative-ideapot-shared-context/spec-ideapot-shared-context/spec-ideapot-shared-context.md, CAP-8·CAP-9·CAP-10·CAP-11·CAP-19와 Constraints(NFR-2, NFR-6, 비공개 기본, provider)·Success signal
- design — _bmad-output/initiative-ideapot-shared-context/ux-ideapot-shared-context/EXPERIENCE.md, private-facilitator·State Patterns·Interaction Primitives·A-X1-F2
- constraint — _bmad-output/initiative-ideapot-shared-context/architecture-ideapot-shared-context/architecture-ideapot-shared-context.md, AD-2·AD-5·AD-8·AD-9·AD-10·AD-13·AD-15와 Deferred "자동화 한도 값"
- decisions — _bmad-output/initiative-ideapot-shared-context/forge-ideapot-shared-context/decisions.md, D61
- decisions — _bmad-output/initiative-ideapot-shared-context/spec-ideapot-shared-context/open-decisions.md, OQ-4
- decisions — _bmad-output/initiative-ideapot-shared-context/epic-facilitation-depth/epic-facilitation-depth.md, Notes의 OQ-4 포함 범위 결정(2026-10-31)

## Notes

- Waits on epic-experience-conformance because: 진행 상태와 초안 제안은 그 epic이 만드는 보조 패널(12.9)·공용 컨트롤·문구 카탈로그 위에 놓이고 경험 게이트(12.12)를 통과해야 한다. 같은 S-03 화면과 e2e helper를 정리하는 그 epic의 Refactor sweep(12.13) 뒤에 시작하고, 내부 사용 2회차는 1회차(12.14)의 준비를 이어 쓴다.
- Waits on epic-facilitation-depth because: 기존 답 재사용 판단(4.3), 원 세션 질문 한도의 원자적 차감(4.4), AI 폭·깊이 점검(4.8), 개별화 질문과 핵심 질문 채택(4.9), 통합 suite(4.11)를 이어 쓴다.
- Waits on epic-officialization-and-impact because: AI 공식 표현 명료화 제안(5.6)을 초안 제안 공통 규약으로 맞춘다.
- Decision: AI 초안 제안의 범위와 자동 질문 경로를 제대로 구현한다. 실제 모델의 품질과 지연은 받아들일 만하지만 진행 상태 표시가 없어, AI가 무엇을 하는지 알리고 상태를 통지한다 (사용자 결정, 2026-11-12).
- Decision: 전문가 대상 질문은 원 비공개 세션의 질문 한도에 포함한다. OQ-4의 포함 범위는 epic-facilitation-depth에서 이미 정해졌고(사용자 결정, 2026-10-31) 4.4가 구현했다. open-decisions의 OQ-4 행은 그 결정을 아직 반영하지 않았다. 파일럿 실사용 값만 열려 있다.
- Decision: A-3 진행 상태는 작업을 시작한 HTTP 요청의 응답 스트림으로만 보낸다. 서버가 실제로 지난 단계의 닫힌 코드와 경과를 차례로 보내고 마지막에 결과를 보낸다. ledger에 쓰지 않고 AD-15의 SSE 채널로 보내지 않는다. epic-connector-inputs 엔트리 6의 가져오기도 같은 규약을 쓴다. SSE가 아니므로 엔트리 1과 epic-pilot-readiness 엔트리 12 사이의 순서 문제는 없다 (사용자 결정, 2026-11-12, D77; 아키텍처 Consistency Conventions 진행 상태 행).
- Decision: 자동 질문의 한도는 기존 세션 한도 하나다. 구성원 질문, 자동 질문, 자기 질문, 하위 호출이 모두 같은 한도를 AD-2 경로로 차감한다. D61의 "구성원이 직접 보낸 질문은 차감하지 않는다"를 대체하며, 지금 코드의 차감 방식이 맞다. 별도 자동화 한도 설정은 만들지 않는다 (사용자 결정, 2026-11-12, D78).
- Decision: 자기 질문은 구성원이 명시적으로 시작한 자동 진행 안에서 AI가 다음 질문을 정하려고 하는 추가 모델 호출(답 검토, 후속 질문 생성)이고, 하위 호출은 한 요청이 범위를 나눠 모델을 여러 번 부르는 것이다. 서버가 차례로 실행하고 호출마다 1을 차감한다. 자동 진행 밖의 요청은 모델 호출 1회다. 별도 역할의 하위 에이전트는 두지 않는다 (사용자 결정, 2026-11-12, D79).
- Resolved: D61 — "구성원이 직접 보낸 질문은 차감하지 않습니다" vs 코드의 전 호출 차감. 위 한도 결정(D78)으로 코드 쪽을 채택했다.
- Note: 자동 질문, 자기 질문, 하위 호출 경로는 코드에 없다(검증 2026-11-12). 이미 있는 것은 원자적 차감과 소진 정지, 관리자의 한도 상향, 상향 뒤에만 되는 소유자 명시 재개, S-03의 잔여·소진·재개 표시다. 엔트리 5와 9는 이것을 다시 만들지 않고 이어 쓴다.
- Note: 모델을 부르는 지점은 넷이다: 개인 질문(이의 응답 포함), 요약, 폭과 깊이 점검(개별화 질문 제안 포함), 문구 명료화. 엔트리 2의 대조 목록이다.
- Note: 위 결정의 D70 번호와 spec CAP-9·CAP-10의 범위 note, 아키텍처의 진행 상태 규약과 AD-10, EXPERIENCE State Patterns "AI 작업 진행" 행은 2026-11-12에 해당 문서에 반영했다.
- Assumption: tracer는 엔트리 1이다. 비공개 질문 하나의 진행 상태를 서버 단계 → 전달 → S-03 표시 → 가짜 모델 지연과 단계 hook → 두 사용자 e2e로 잇는다. 그다음은 가장 불확실한 자동 질문(5, 9)이 아니라 진행 상태 확장(2)과 초안 규약(3)이다. 자동 질문이 낼 질문과 초안이 그 표시와 규약을 쓰기 때문이다.
- Assumption: 제안서 초안의 14.5를 5(명시적 시작과 구성원 대상 질문)와 9(자기 질문·하위 호출 합산과 다음 확인 대상)로 나눴고, 14.7을 Refactor sweep(7)과 통합 e2e suite(8)로 나눴다.
- Assumption: covers에 CAP-8을 더했다. 주장 초안 제안(E3)은 CAP-8의 "생성한 통찰·가설이 제공 자료의 주장·검증된 사실과 구분된다"의 잔여다. 제안서의 E-1에는 없었다.
- Assumption: 내부 사용 2회차(엔트리 10)를 더했다. 제안서 §3.3이 자동 질문의 부담을 내부 사용에서 확인한다고 적었는데 1회차는 이 epic보다 앞이다. Refactor sweep과 통합 suite 뒤에 둔다.
- Assumption: 엔트리는 같은 AI 세션 서비스, 가짜 모델, 모델 응답 schema, S-03 화면을 건드리므로 1 → 2 → 3 → 4 → 5 → 9 → 6 순서의 한 줄로 실행한다.
- Decision: 이 breakdown(엔트리 10개와 순서)과 위 Assumption 줄의 선택(CAP-8 추가, 내부 사용 2회차 포함)을 승인했다. 문서 미반영 상태를 적은 Assumption 줄은 사실 기록으로 남고 Unknown 줄은 열려 있다 (사용자 승인, 2026-11-12).
- Requirement (spine review 2026-11-12, adversarial·privacy): 엔트리 1의 검사는 (a) 첫 프레임 전 인가와 없는 대상·범위 밖 대상의 같은 거절, 실행 중 권한 상실의 추가 단계 중단, (b) 허용 자료를 고정하고 숨은 자료만 바꿔도 단계열과 노출 메타데이터가 같음, (c) `Progress`와 정확히 한 번의 `Completed`로 된 `wire` union 하나와 단계 registry 소유 한 곳(11.6은 확장만), (d) 스트림이 끊겨도 commit이 취소되지 않고 `Completed` 없는 끊김은 결과 불명으로 조회됨을 포함한다. Dioxus 0.7.9의 `JsonStream` 항목 framing을 쓴다(raw 텍스트 chunk 경계에 기대지 않는다).
- Requirement (spine review 2026-11-12): 엔트리 5와 9는 `ai_session` 모듈 하나가 한도 정본이고, 모든 실제 모델 호출이 고유 호출 ID로 차감을 먼저 commit한 뒤 시작하며(잔여 1에서 서로 다른 명령 둘이 모델을 부르지 못함), 자동 진행이 별도 `run_id`와 상태를 가지며 종료·소진된 run은 답변이나 세션 재개로 되살아나지 않음을 검사한다 (AD-10).
- Decision: 14.1 계획 STOP D1–D10을 권장값으로 확정한다(사용자 결정, 2026-11-23): D1 전송은 `wire`가 프레임 형식을 소유하는 바이트 스트림과 청크 경계를 넘어 버퍼링하는 자체 디코더다. **위 Requirement의 "`JsonStream` 항목 framing"을 대체한다** — Dioxus 0.7.9 `JsonStream` 디코더는 프레임이 네트워크 청크에 걸리면 버퍼가 없어 깨지고(`stream.rs:491-535`), 스트림 반환 타입에서 클라이언트가 HTTP 상태를 확인하지 않아(`magic.rs:235-246`) 모든 거절이 스트림 안의 `Completed` 프레임으로 가야 한다. D2 단계는 `ContextAssembly`·`ModelWait`·`Recording` 셋, D3 표시는 `Ask privately` 옆 행동 줄(버튼은 움직이지 않음, 최대 두 줄), D4 경과는 단계 변경 때의 기준 시각과 클라이언트 1초 증가(`role=status` 밖), D5 새 `wire::progress` 모듈(`ask_topic_ai`는 이름·요청 그대로, 옛 비스트리밍 버전 없음), D6 성공은 전체 `AiSessionWire`·실패는 작업 한정 `JobFailureWire`, D7 시간 초과는 기존 `AskFailUnavailable`, D8 시험 지연은 test-kit 전용 질문 문장 표식, D9 `AppState.ai_stage_hook`, D10 일반 계약에 작업 종류는 `PrivateQuestion` 하나(11.6이 자기 종류를 추가).
- 엔트리 1 진행 상태 tracer (2026-11-23): done. 비공개 질문 하나의 진행이 `ContextAssembly`·`ModelWait`(재확인 시간 포함)·`Recording` 셋의 닫힌 코드와 경과로 질문을 보낸 요청의 응답 스트림(`IPF1` 매직 + 길이 접두 JSON 프레임, 거절도 `Completed` 프레임)으로 흐르고, `Ask privately` 옆 행동 줄에 단계 문구가(`role=status`) 경과 초는 그 밖에 보이며, 접근은 프레임마다 다시 확인되고 다른 구성원에게는 아무것도 가지 않는다. 결과 불명(저장소 오류, `Completed` 없는 끊김)은 `Completed` 없이 닫아 같은 명령을 재생한다(이중 차감 방지). 리뷰 세 렌즈가 이중 차감 경로(P2 둘)와 외부 전송 직전 재확인 사이의 I/O를 고쳤고, 실제 브라우저가 한국어·320px·세 자리 경과 레이아웃을 확인했다. e2e 260 tests / 84 files; 14.2가 같은 경로를 나머지 AI 호출로 넓힌다.
- Decision: 14.2 계획 STOP S1–S11을 권장값으로 확정한다(사용자 결정, 2026-11-25): S1 모델 호출 지점 넷(코드의 `.answer(ModelRequest` 4곳) 모두 이 엔트리 — 질문·이의 답변은 14.1 경로라 e2e 확인만, 요약·폭깊이 점검(개별화 질문 제안 포함)·문구 명료화를 스트림과 진행 줄로. S2 `ask_progress.rs`를 `job_progress.rs`로 이름 바꾸고 일반화(별칭 없음). S3·S4 작업 종류 `ShareSummary`·`BreadthDepthCheck`·`WordingClarification`, 단계 추가 없음, 거절 코드 `EvidenceChanged`·`NotRelated`·`NoWording`(프레임 형식·golden 불변). S5 진행 줄은 작업을 시작한 컨트롤 옆, 바쁨 라벨은 모두 `Working…`이고 쓰이지 않게 되는 카탈로그 키 셋(`CheckingBreadth`·`WordingRequesting`·`WordingRecovering`)을 지우고 번호를 당긴다(12.20 선례, 별도 기계적 배치 K3r). S6 조립·대기 문장은 공유, 저장 문장은 작업별 셋(EN+KO), 경과 `N s` 형식 유지. S7 14.1과 같음(성공 뒤 차감, 떠나도 취소 없음, 14.5 판단 유지). S8 단계 훅이 작업 종류와 요청자 글을 받고 타임아웃 표지는 요청자 통제 부분에서만. S9 새 스펙 `progress-all-jobs.spec.ts` 시험 일곱(첨부 접두사 `jobs-layout-`), 14.1 helper를 작업 일반 이름으로 이전. S10 빌더 coder(opus)·세 렌즈 리뷰는 다른 모델. S11 README·CONVENTIONS·deferred-work, EXPERIENCE :196 단계 예시는 오케스트레이터가 정정. 14.2 뒤 순서는 13.14 → 12.26 → 13.8.
- 14.2 done(2026-11-26): 요약·폭깊이 점검·문구 명료화가 14.1의 진행 스트림이 됐다(`job_progress.rs`, 작업 종류 셋·거절 코드 셋, 단계 셋 그대로, framing·golden 무변경). 진행 줄은 질문만 `Ask privately` 옆이고 나머지 셋은 컨트롤 행 바로 아래다 — 사용자가 K3b 실제 브라우저 측정(B3: 패널 폼 행이 320×568에서 131px, 라벨 줄바꿈 때문에 `Working…`으로 바뀌며 버튼이 19.6–58.8px 줄어듦) 뒤 S5를 "아래"로 재결정했고, 버튼은 `steady`(한 격자 칸에 두 라벨)로 상자가 바뀌지 않는다. 카탈로그 키 셋 삭제·번호 당김(K3r)은 dead_code 때문에 K3와 한 관문에서 했다. 리뷰 세 렌즈(구현자와 다른 모델) 모두 ship, 수정은 요약의 모델 호출 전 접근 재확인(이중 방어)·probe 게이팅·접근성 이름 단언. e2e 274 tests / 86 files, PG와 Turso 전체 실행 모두 274/274; 커밋 `bd173b9`. 받아들인 한계는 deferred-work 14.2 절 (a)–(q)(요약 e2e 시간 초과 없음, 가드 슬롯 점유→14.5, 틱 시험 공백, 비Chromium 미검증).
- 14.3–14.9 done (2026-12-06; `feat/epic-14-facilitation-initiative`, 푸시·호스티드 CI 없음): 초안 제안 공통 규약과 핵심 질문·주장 초안(`87a9669`, `1ee7718`), 자동 질문의 명시 시작·공유 한도 차감(`aa615a9`), 답 검토·맥락 점검과 다음 확인 대상 이어 가기(`6acf36a`), S-12·S-03 한도 정책 표시(`e461f2b`), e2e 정리(`59bc7d7`: 진행 줄의 자기 tick 단언, `privateSession` 대기), 통합 e2e suite(`78f4e61`: `epic-facilitation-initiative.spec.ts`). 로컬 PG·Turso compose 전체 suite 각 292 passed, `cargo xtask experience-check` 0 violations. 남은 것은 엔트리 10(사람 세션)이고 절차는 `internal-use-2/session-guide.md`에 있다. Done when 6(참가자 SM-C1 확인)만 열려 있다.
- Source conflict: E7 / 내부 사용 2회차 가이드 P3 — 가이드는 근거·주장 영역에서 주장 초안을 요청한다고 적었지만 실제 요청은 비공개 패널에서 시작하고 채택할 때 주장 폼으로 옮긴다.
- Source conflict: E7 / 기록 — 가이드 예시는 참가 인원별 집계만 남긴다. 14.10 verify는 참가자별 확인과 A32 세 항목의 결과를 요구한다.
- Decision: Done when 5의 "PG·Turso compose 배포 프로필 e2e"는 initiative Notes의 2026-12-23 결정대로 읽는다: PostgreSQL 전체 suite와 Turso conformance·smoke 묶음은 스토리마다, Turso 전체 suite는 epic 종료 때 한 번이다 (사용자 결정, 2026-12-23).
- Decision: 엔트리 10(14.10)과 E7, Done when 6을 epic-pilot-run(엔트리 2, R4, Done when 4)으로 옮긴다. SM-C1은 아직 사람이 확인하지 않았고 이 이동은 확인도 면제도 아니다. 이전 기록의 14.10은 16.2다 (사용자 결정, 2026-12-23).
- 종료 검사(2026-12-23): 닫지 않는다. Done when 3과 E4에 틈이 하나 있다. 다른 탭이 마지막 한도 단위를 먼저 쓰면 자동 질문이 다음 확인 대상을 남기지 않고 멈춘다(`story-untitled-9-plan.md`의 잔여 위험). Done when 5의 현재 revision 증거와 함께 수정할지 면제할지 사용자가 정한다.
- Decision: 이 epic을 닫는다 (사용자 결정, 2026-12-24). 틈이던 14.11을 고쳤다. Done when 1–4는 이전 증거와 14.11의 시험이, Done when 5는 PG·Turso 전체 suite(각 388 passed, `67ca25e9`)가 덮는다. Done when 6은 epic-pilot-run에 있고 아직 확인되지 않았다.
- Decision: 14.10의 SM-C1 기록은 참가자별로 남기고, 초안 요청은 실제 화면대로 비공개 패널에서 시작해 채택할 때 주장 폼으로 옮긴다. 가이드의 집계 예시와 근거·주장 영역 서술은 이에 맞춘다 (사용자 승인, 2026-12-12; 위 두 Source conflict를 닫는다).
