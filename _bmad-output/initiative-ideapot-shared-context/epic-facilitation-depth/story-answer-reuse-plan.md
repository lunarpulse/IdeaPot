---
title: '접근 범위 안의 기존 답 먼저 보여 주기와 재질문 이유'
type: 'feature'
ticket: '3'
created: '2026-10-31'
status: 'built'
baseline_revision: 'eb4d45ec0202269966f8aa84597255c5a37d15d2'
route: 'full'
route_source: 'auto'
risk: 'high'
review: 'quick'
review_source: 'pinned'
lenses_ran: []
review_loop_iteration: 0
followup_review_recommended: false
context:
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/epic-facilitation-depth/epic-facilitation-depth.md'
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/architecture-ideapot-shared-context/architecture-ideapot-shared-context.md'
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/epic-inputs-and-change/story-ai-stale-plan.md'
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/epic-facilitation-depth/story-facilitation-modes-plan.md'
warnings: []
deferred: []
---

<intent-contract>

## Intent

**Problem:** 구성원이 같은 맥락에서 같은 질문을 다시 하면 이미 볼 수 있는 답이 있어도 새 질문 한도와 모델 호출을 쓴다. CAP-19는 접근 범위 안의 기존 답을 먼저 쓰고, 다시 묻는다면 이유를 밝히며, 다른 사람의 답을 본인의 이해로 단정하지 않기를 요구한다.

**Approach:** 새 이벤트 없이 읽을 때 계산한다. 질문 텍스트가 정해지면(S-03) 서버가 같은 topic·같은 방식·정규화한 같은 질문의 기존 AI 답(본인의 turn과 S-04로 본인에게 공유된 turn)을 찾아, 질문자와 질문 수신자 모두가 지금 읽을 수 있고 stale이 아니며 근거 기록(lineage)이 있는 것만 작성자·출처와 함께 질문 칸 아래에 보여 준다. 사람이 "Use this answer"로 그 답을 보거나 "Ask again"으로 새로 물으며, 어떤 것도 자동으로 쓰이지 않는다. 다시 묻는 이유(다른 사람의 답이라 본인 관점이 다름, 답 이후 보이는 맥락 변경)를 후보 옆에 보이고, 다른 사람의 답은 이해 확인·입장·합의가 아니다.

## Boundaries & Constraints

**Always:**

- 후보 종류는 AI turn뿐이다: 질문자 본인의 turn, 그리고 다른 구성원이 S-04로 질문자(와 수신자)에게 공유한 turn. 요약·insight·자료·본인의 현재 이해 확인은 후보가 아니다(CAP-19의 자료·이해 확인 후보는 이 스토리 밖이며 deferred-work에 기록한다).
- 동등 규칙(보수적): 같은 topic, 같은 방식(`EvidenceUsed.facilitation_mode`가 같음; 둘 다 없으면 같음), 질문 텍스트를 NFKC → 대소문자 접기 → 공백 열 하나로 접고 앞뒤 공백 제거 → 끝의 `.?!。？！`와 공백 제거로 정규화해 정확히 같음. 의역·유사도는 일치하지 않는다. 정규화된 질문이 3자 미만이면 후보를 찾지 않는다.
- 후보 조건 전부: (1) `SessionProvenance`가 있다(없는 옛 답은 계보를 모르므로 제시하지 않는다). (2) 근거 stale이 아니다 — 3.10 평가기를 질문자(와 수신자) 기준으로 직접 다시 계산한다(공유된 답의 stale 표시를 믿지 않는다). (3) 질문자와 모든 수신자가 지금 그 답을 읽을 수 있다: 본인의 turn은 본인 세션 접근, 다른 사람의 turn은 활성 S-04 공유(기존 `shared_visible`·공유 identity 검사 재사용). 이 스토리의 수신자는 질문자 본인뿐이고(4.4 이후 수신자는 전문가), 수신자가 읽을 수 없는 후보는 이유를 말하지 않고 제시하지 않으며 숨은 후보의 개수·존재를 보이지 않는다.
- stale·계보 판정은 질문자와 수신자가 모두 볼 수 있는 사실(공통 가시 집합)만 쓴다. 한쪽에만 보이는 변경이 "제시 여부"를 바꾸지 않는다(3.8·3.10의 AD-8 규칙). topic 버전·전체 ledger 위치를 맥락 동일성에 쓰지 않는다.
- 다시 묻는 이유 표시(영구 저장하지 않는 화면 정보): 다른 구성원의 답이면 "Another member's answer — your own question is asked from your perspective"; 답 이후 질문자에게 보이는 변경(접근 가능한 claim·불변 조건·자료 변경 종류)이 있으면 "Context changed since this answer: <종류>". 보이지 않는 변경은 이유로 나오지 않는다. 이유 선택은 필수가 아니고 "Ask privately"를 막지 않는다.
- UI(S-03): 질문 칸 아래에 제목 "Earlier answers you can see"가 있는 section과 목록(`ul/li`, `article` 아님)을 보이고, 항목마다 작성자("You" 또는 handle)·방식·질문·답 요약·두 버튼("Use this answer", "Ask again")을 둔다. 질문 텍스트가 바뀌면 입력이 멈춘 뒤(약 600ms) 한 번 서버에서 읽는다. 질문 텍스트가 없거나 후보가 없으면 section이 없다. "Ask privately"는 항상 오늘처럼 동작하고 후보가 보여도 추가 클릭이 필요 없다.
- "Use this answer": 서버에서 같은 접근·stale 검사로 그 답을 다시 읽어(캐시 사용 금지) 보인다. 라벨 "Earlier answer by <작성자> · not your understanding check". 이벤트·command·질문 한도 차감·모델 호출이 없다. 다시 읽기에서 권한이 없어졌거나 stale이면 "This answer is no longer available"만 보이고 내용은 보이지 않는다. "Ask again"은 후보를 닫고 질문을 그대로 두어 사람이 "Ask privately"를 누르게 한다(자동 제출 없음). 다시 물으면 기존대로 질문 한도를 정상 차감한다.
- 새 후보 읽기는 읽기 전용 서버 함수 + application 서비스(`ReuseCandidates`)이며 자체 snapshot을 잡고 권한을 그 snapshot 뒤에 거른다(두 번째 snapshot 재검증). 다른 topic은 후보가 되지 않는다. 알림·SSE·알림 kind를 만들지 않는다.
- 다른 사람의 답은 본인의 이해 확인·입장·합의에 쓰이지 않는다: 이 기능은 alignment·stance·agreement 이벤트를 만들거나 읽지 않고, 화면은 그 답을 본인의 이해로 표시하지 않는다.

**Never:**

- 새 persisted 이벤트·필드·migration·`ChangeKind`, digest·golden·ledger 바이트 변경, 기존 `ask_question`/assembly 계약 변경(assembly version 포함)을 하지 않는다.
- 후보를 자동 사용·자동 제출·자동 재질문하지 않는다. 유사도·퍼지 매칭, 숨은 후보의 개수·존재·이유 노출, 한도 면제를 만들지 않는다.
- 질문자가 읽을 수 없는 답의 질문·작성자·방식을 후보 응답 어디에도(오류 문구 포함) 담지 않는다.

## I/O & Edge-Case Matrix

| Scenario | Input / State | Expected Output / Behavior | Error Handling |
|----------|--------------|---------------------------|----------------|
| 본인의 이전 답 | 같은 정규화 질문·같은 방식·계보 있음·stale 아님 | 후보로 제시(출처 You) | 없음 |
| 다른 방식 | 방식이 다름 | 제시하지 않음 | 없음 |
| 정규화 차이 | 대소문자·공백·끝 구두점만 다름 | 제시 | 없음 |
| 의역 | 다른 표현 | 제시하지 않음 | 없음 |
| 공유된 답 | 작성자가 S-04로 질문자에게 공유 | 작성자 handle과 함께 제시, 이유 "Another member's answer…" | 없음 |
| 공유 중단 | 후보를 본 뒤 공유 취소 후 Use | "This answer is no longer available" | 없음 |
| stale 답 | 근거 개정·철회·정정 등 | 제시하지 않음(공유된 답도 질문자 기준으로 판정) | 없음 |
| 옛 답 | provenance 없음 | 제시하지 않음 | 없음 |
| 맥락 변경 | 답 이후 질문자에게 보이는 변경 | 제시하고 변경 종류를 이유로 표시 | 없음 |
| 숨은 변경 | 질문자에게 안 보이는 자료 변경 | 제시 여부·이유 불변 | 없음 |
| 다른 topic | 같은 질문 다른 topic | 제시하지 않음 | 없음 |
| 수신자 접근 불가 | (4.4 이후) 수신자가 읽을 수 없는 답 | 제시하지 않음, 이유·개수 없음 | 없음 |
| Use | 후보 선택 | 답을 다시 읽어 표시, 이벤트·차감·모델 호출 없음, 이해 확인 아님 | 접근·stale 상실 시 안내만 |
| Ask again | 후보가 있는 채 제출 | 기존 질문 경로, 한도 정상 차감 | 기존 오류 |
| 짧은 입력 | 정규화 3자 미만 | 후보 읽기 없음 | 없음 |
| 기존 e2e | 후보가 없을 때 | S-03 흐름·locator 불변 | 없음 |

</intent-contract>

## Code Map

- `crates/application/src/services/reuse_candidates.rs`(새), `services/access.rs`, `services/mod.rs`, `lib.rs` -- 질문 정규화, 후보 수집(본인 turn + 받은 공유 turn), 읽기 가능성·stale·계보 판정(공통 가시 집합), 변경 종류 계산, 재읽기
- `crates/wire/src/lib.rs` -- 후보 DTO(출처·작성자·방식·질문·답·이유), 요청·재읽기 응답
- `crates/web/src/{routes.rs,sharing.rs}` -- 읽기 전용 서버 함수 2개(후보 조회, 재읽기), S-03 후보 section·두 버튼·600ms 입력 대기, 후보 없음 시 DOM 불변
- `crates/application/tests/*`, `crates/server/tests/*` -- 세 구성원 접근·공유 중단·stale·옛 답·숨은 변경·다른 topic·이해 확인 비생성·한도 불변 테스트
- `e2e/answer-reuse.spec.ts`(새), `e2e/playwright.config.ts` testMatch, README spec 목록

## Tasks & Acceptance

**Execution:**

- [ ] application -- `ReuseCandidates`(정규화·후보·접근·stale·계보·이유), 단위·접근 테스트(세 구성원, 공유 중단, 숨은 변경 비누출, second snapshot)
- [ ] wire·web -- DTO, 서버 함수, S-03 section·버튼·입력 대기, 기존 DOM·locator 보존
- [ ] e2e·README -- 본인 답 제시와 Use, 다른 구성원의 공유 답 제시와 이유, 공유 중단 뒤 Use 안내, stale·옛 답 비제시, Ask again의 한도 차감, 기존 spec 불변

**Acceptance Criteria:**

- Given 같은 맥락의 접근 가능한 기존 답, when 같은 질문을 입력하면, then 그 답이 작성자·출처와 함께 먼저 제시되고 사람이 쓰거나 다시 묻기를 고른다.
- Given 질문 수신자가 읽을 수 없거나 stale이거나 계보를 모르는 답, when 같은 질문을 하면, then 제시되지 않고 존재·개수·이유가 보이지 않는다.
- Given 다른 구성원의 답을 "Use this answer"로 봤을 때, then 이해 확인·입장·합의 기록이 생기지 않고 본인의 이해로 표시되지 않는다.
- Given 질문자에게 보이지 않는 변경, when 후보를 읽으면, then 제시 여부와 이유가 바뀌지 않는다.
- Given 기존 golden과 ledger 바이트, when 테스트를 돌리면, then 그대로다.
- Given PG·Turso compose, when 등록된 e2e 전체를 돌리면, then 모두 통과한다.

## Implementation Notes

- `ReuseCandidates`는 기존 session·workbench·ledger 읽기 port만 사용한다. 첫 snapshot에서 후보 원본을 모으고, 반환 직전 두 번째 snapshot으로 접근·공통 가시 근거의 stale을 다시 판정한다. S-04의 turn identity 검사와 공유 답변 필터를 재사용하며 숨은 후보의 식별자·개수는 응답에 넣지 않는다.
- 질문 정규화는 wire의 공용 함수(NFKC·Unicode full case-fold·공백·끝 구두점)로 서버와 브라우저가 같이 쓴다. 정규화 3자 미만이면 서버 후보 조회를 시작하지 않는다. 방식·topic·provenance 일치는 application에서 보수적으로 비교한다.
- 변경 이유는 기존 ledger의 정확한 답변 이벤트 순서 뒤에 있는 보이는 claim·불변 조건·자료 사실만 쓴다. workbench snapshot에 세션 이벤트가 없으므로 기존 `LedgerReaderPort`를 함께 주입한다. topic version·전역 head를 질문 동등성이나 공개 fingerprint로 쓰지 않는다.
- S-03 목록은 600ms 대기 후 수동 선택 가능한 `section/ul/li`로 표시한다. 질문·요약에 접두어를 붙여 기존 turn의 exact-text·article 선택자를 보존한다. Use는 새 서버 읽기만 수행하고, Ask again은 입력을 남긴 채 목록만 닫으며 기존 Ask privately 경로·한도 차감은 바꾸지 않는다.
- 새 browser spec을 등록하고 README 목록을 갱신한다. 실제 seed/ask 경로로 provenance 없는 옛 답을 만들 수 없어 그 경계는 application의 typed read fixture로 검증한다. compose·전체 e2e·workspace gate는 이 구현 실행 범위 밖이다.
- 리뷰 보정(계보): `used_content`·`used_event_ids`가 가리키는 이전 세션 turn을 모두가 읽을 수 없거나 그 계보가 없으면 후보 자체를 UNKNOWN으로 제외한다(전이 참조 포함). 변경 전부터 제외하므로 숨은 변경으로 제시 여부가 바뀌지 않는다. 별도 turn 필터를 제거하고 공통 가시 snapshot·전체 세션에 기존 `AiImpact::evaluate(질문자)`를 그대로 적용하여 stale 답을 fresh로 바꾸지 않는다.
- 조사 보정: S-04 `answer()`는 저장된 stale을 지우지만 실제 전달은 `RenderedContent::reflect_stale`가 보는 사람 기준으로 다시 채운다. 따라서 새 테스트는 실제 공유 stale 표시를 유지하면서 재사용 서비스가 독립적으로 다시 판정하는 것을 확인한다.
- 지정 검증: application 전체(새 재사용 14개 포함), wire 전체(새 3개), web(server) 80개, server 공유 접근 1개 통과. workspace all-targets check(pg·turso), web wasm check, application·wire·web·server의 all-targets clippy(`-D warnings`) 통과. 로그는 `/tmp/ideapot-43-targeted-ugi16imy/`에 남겼다. 첫 실행에서 테스트의 처리 승인 purpose와 개인 동의 전제·기존 공유 stale 표시 가정을 고친 뒤 전체 관련 테스트를 통과했다.
- 리뷰 보정(UI·테스트): Use 읽기의 일시 오류는 목록을 다시 열어 같은 입력으로 재시도할 수 있게 하고, unavailable은 계속 목록을 닫는다. 두 버튼의 정확한 이름은 유지하되 항목별 작성자 줄을 `aria-describedby`로 연결했다. 숨은 자료 변경 회귀는 변경 이유가 비어 있는 독립 fixture에서 등록·개정 뒤에도 비어 있음을 확인한다. browser spec에는 첫 Use 전송 실패 뒤 같은 후보 재시도를 추가했다.
- 식별자 유지 이유: 현재 Use 요청은 세션·답변의 정확한 immutable identity를 보내 새 읽기를 수행한다. 후보 DTO의 `session_id`·`turn_id`는 그 요청과 DOM 항목 식별에만 쓰고 세션 접근 권한을 주지 않는다. 공유 후보는 그 답과 계보에 대한 현재 권한을 통과한 경우에만 식별자를 내보내며, 재읽기에서도 동일하게 검사한다. 새 opaque-token 저장·codec은 도입하지 않았다.
- 리뷰 보정 재검증: application 전체와 최종 재사용 14개, web(server) 81개, server 공유 접근 1개 통과. application·web·server all-targets clippy(`-D warnings`)와 web wasm check도 통과했다. 로그: `/tmp/ideapot-43-review-0p2yoswm/`. 작성자 설명 id가 Use closure에 이동된 문자열을 뒤에서 빌려 초기 컴파일이 실패한 것은 항목 index 기반의 고유 설명 id로 고쳤다. 새 browser 전송 실패·재시도 단계는 compose gate에서 확인한다.

## Plan Change Log

## Review Triage Log

### 2026-10-31 - Review pass (opus-5.5 reviewer era: gpt-6.1-terra high)
- verdicts: 5 findings - high 0, medium 2, low 3, false 0, maybe-false 0
  - `[medium]` `[patch]` 새 의존성 `caseless`가 NOTICE에 없어 라이선스 gate의 NOTICE diff가 실패한다. patch: cargo-about으로 NOTICE를 다시 생성했다(MIT, 허용 목록 안).
  - `[medium]` `[bad_spec]`→patch 질문자·수신자 모두 읽을 수 없는 이전 turn을 쓴 답(Q2가 공유되지 않은 Q1을 씀)이 Q1이 stale이 돼도 제시됐다. 계획의 공통 가시 집합 규칙은 유지하되 읽을 수 없는 turn을 참조하는 계보는 알 수 없는 계보로 보아 제시하지 않는다. 생성 시점에 고정된 속성이라 숨은 변경 oracle이 아니다.
  - `[low]` `[patch]` 숨은 변경 단정이 이미 Material 이유가 있는 fixture라 실패할 수 없었다. patch: 이유가 비어 있는 독립 fixture로 바꿨다.
  - `[low]` `[patch]` Use 읽기 실패 때 목록이 사라져 재시도할 수 없었다. patch: 전송 오류면 목록을 다시 연다.
  - `[low]` `[patch]` 후보 버튼 이름이 중복됐다. patch: 이름은 유지하고 항목별 `aria-describedby`로 작성자 줄을 가리킨다.
- 유지: 후보 DTO의 `session_id`·turn id는 Use 재읽기의 정확한 신원 확인에 필요해 남겼다(권한 확인 후에만 반환).

## Design Notes

- **읽을 때 계산인 이유:** 후보는 기존 사실(턴, 근거 기록, 공유)에서 나온다. 사용 기록 이벤트는 NFR-5의 감사 이점이 있지만 새 이벤트·바이트·테스트 면을 더하므로 이 스토리에서는 하지 않는다(필요하면 후속 결정).
- **passive 목록인 이유:** 질문 전에 확인 단계를 두면 모든 기존 e2e의 질문 흐름이 깨진다. 목록은 질문 칸 아래에 입력이 멈춘 뒤 나타나고 제출을 막지 않는다.
- **stale을 질문자 기준으로 다시 계산하는 이유:** 공유된 답은 받는 사람에게 stale을 지워서 보인다(`sharing.rs`). 그대로 믿으면 stale 답이 제시된다.
- **공통 가시 집합:** 수신자(전문가)가 생기는 4.4 이후에 한쪽만 아는 변경이 제시 여부를 바꾸면 존재 oracle이 된다. 이 스토리는 수신자가 질문자 본인이라 두 집합이 같지만 규칙을 지금 함수 시그니처에 넣는다.
- **남는 위험:** 정규화 일치만 쓰므로 의역은 놓친다(안전한 쪽). 후보 읽기는 topic ledger를 매번 읽는다(파일럿 규모에서 허용, 색인은 후속). 자료·본인 이해 확인 후보는 deferred.

## Verification

**Commands:** (`set -o pipefail`, run-owned 로그, `RUST_LOG` 해제, 컨테이너에서 물려받은 `CARGO_TARGET_DIR`)
- `cargo fmt --check`; `cargo clippy --workspace --all-targets --features ideapot-adapters/pg -- -D warnings` -- expected: exit 0
- `cargo test --workspace` -- expected: exit 0(기존 golden 무변경)
- `DATABASE_URL=… cargo xtask conformance`; PG ignored suite -- expected: exit 0
- RustFS가 있는 PG·Turso compose e2e -- expected: 전체 spec 통과
- 라이선스 deny와 NOTICE diff -- expected: exit 0
- `git diff --stat <baseline> -- crates/domain/tests/golden/` -- expected: 변경 없음

## Auto Run Result

- status: built (2026-10-31)
- gate(리뷰 patch 뒤 `/tmp/ideapot-43-gates-run1`, PG e2e 재실행 `run2`): fmt·workspace clippy(pg)·clippy(s3)·clippy(extract) 0, `cargo test --workspace` 909 passed / 0 failed, extraction 0, local blob·RustFS s3 blob 0, PG 18.6 ignored suite 0, `cargo xtask conformance` 0, `cargo xtask verify` 0, wasm build 0, wasm32 clippy 0, 라이선스 deny·NOTICE diff 0(NOTICE에 `caseless 0.2.2 — MIT` 추가), Turso compose e2e 55 passed, PG compose e2e 55 passed(`run2`). golden hex 무변경.
- 모델 배정이 이 스토리 도중 바뀌어(구현 gpt-6.1-sol → 이후 sonnet-5.5, 리뷰 gpt-6.1-terra high → 이후 haiku-5.5) 4.3의 구현·리뷰는 gpt 계열로 끝났다.
- PG e2e 첫 실행(`run1`)에서 `objection.spec.ts`가 합의 진술 단계("Your statement" 폼 부재)로 한 번 실패했고 같은 코드로 재실행하면 통과했다. 같은 종류의 간헐 실패 원인을 읽기 전용으로 조사해 가설 셋을 deferred-work에 기록했다(4.10 정리에서 확인).
- 남은 위험: 자료·본인 이해 확인 후보와 사용 기록 이벤트는 deferred다. 후보 DTO가 `session_id`·turn id를 담는다(권한 확인 뒤에만). 정규화 일치만 쓰므로 의역은 놓친다(안전한 쪽).
