# Architecture Spine — 적대적 독립 구현 검토 (2026-11-12)

## 판정

**독립 구현 인계 보류.** D63–D82의 제품 선택 자체는 재논의하지 않는다. 새 규칙은 방향을 고정하지만, 서로 다른 하위 단위가 합칠 계약의 소유자·식별자·완료 경계를 남겨 두었다. **critical 0 / high 6 / medium 4 / low 0.**

범위: `a197247 → d2b3dc0`의 architecture 변경과 이를 소비하는 epic 12·14·15·13·11·8, 명시한 현행 코드. 아래 문서 경로는 `_bmad-output/initiative-ideapot-shared-context/` 기준이며 `crates/`는 저장소 루트 기준이다. 각 **구성 A/B와 결과는 [INFERENCE]인 반례**이지 구현됐다는 주장이 아니다. 코드 관찰은 읽은 위치만 인용한다. 테스트·빌드·런타임 검증은 수행하지 않았다.

## Findings

### ADV-01 · high — 세션·한도 소유자가 지도와 재사용 코드에서 다르다

- **위치:** `architecture-ideapot-shared-context/architecture-ideapot-shared-context.md:79,252,265,274,278`.
- **허용/충돌 문언:** AD-3은 “각 이벤트 유형과 stream은 정확히 하나의 domain 모듈이 소유”하고 “소유 관계와 교차 모듈 반응은 Capability → Architecture Map을 따른다.” 지도는 질문·한도와 AI 출력 반응을 `facilitation`에 배정한다. 반면 `epic-facilitation-initiative/epic-facilitation-initiative.md:42,64-67`은 기존 `ai_session`의 한도 경로를 다시 만들지 말고 재사용하도록 한다.
- **구성:** A(14.5)는 지도대로 `facilitation` 소유의 자동 진행 stream·차감 이벤트를 만든다. B(14.9/기존 호출)는 `ai_session` stream의 `QuestionBudgetDebited`를 재사용한다. A/B 각각 자기 이벤트·stream만 발행해도, 같은 개인 세션 한도를 서로 다른 aggregate가 나타내게 된다. 이 건은 특히 **spine과 명시적 재사용 계약의 직접 충돌**이므로 현행 코드까지 모든 문언을 동시에 만족한다고 간주하면 안 된다.
- **증거/영향:** 현행 한도 상태는 `crates/domain/src/ai_session.rs:209-223,253-262,344-355`; 발행자는 `crates/application/src/services/ai_session.rs:692-713`이다. 신규 stream과 기존 stream 중 어느 것이 S-03 잔여·소진·재개 및 삭제 반응의 정본인지 갈라진다.
- **강화 규칙:** “개인 AI 세션, 단일 한도, 자동 진행의 도메인 소유자는 `ai_session` 하나다. `facilitation`은 조정 책임명이며 별도 세션·잔여·차감 정본을 만들지 않는다.” 지도와 교차 반응표를 이에 맞추고, 자동 진행 상태·이벤트도 같은 소유자 아래 명시한다. 소유자를 바꾸려면 기존 모든 발행·조회·반응을 한 번에 이전하는 단일 cutover로 적는다.

### ADV-02 · high — 원자적 차감만으로 실제 모델 호출 수를 제한하지 못한다

- **위치:** `architecture-ideapot-shared-context/architecture-ideapot-shared-context.md:72,121`.
- **허용 문언:** “한도 차감과 소진은 AD-2 경로에서 기록한다”, “서버가 차례로 실행하고 호출마다 차감한다.” AD-2의 검사 시점은 “commit 전에”다. **모델 호출 전 차감을 확보하는 시점과 단위는 없다.**
- **구성:** A(14.5)는 기존처럼 모델 응답과 차감을 같은 최종 batch에 넣는다. B(14.9)는 하위 호출마다 먼저 차감한 뒤 모델을 부른다. 각자의 batch는 원자적이고 호출당 차감도 하나지만, B가 A의 기존 결과 handler를 재사용하면 같은 호출을 두 번 차감한다. 반대로 최종 차감만 채택하면 잔여 1에서 서로 다른 명령 두 개가 모델을 부른 뒤 한 commit만 성공할 수 있다.
- **증거/영향:** 기존 guard는 세션 전체가 아닌 `command_id`를 포함한 key다(`crates/application/src/services/ai_session.rs:344-367`). 모델 호출은 `630-641`, 차감 결정·commit은 `692-770`이며 모델 실패는 commit 전에 반환한다. 따라서 성공한 ledger 차감 수와 실제 시작한 provider 호출 수가 다를 수 있다. 14.9의 동시 요청 검사도 실제 provider 호출 수를 세지 않으면 놓친다(`epic-facilitation-initiative/tickets.toml:66-67`).
- **강화 규칙:** “모든 실제 모델 호출은 동일 세션 소유자의 공통 호출 진입점에서, 고유한 호출 ID로 1회 차감을 먼저 commit한 뒤 시작한다. 이미 시작한 호출의 실패·충돌은 그 차감을 없애지 않는다. 출력 저장은 같은 호출 ID를 참조하는 별도 명령이며 다시 차감하지 않는다.” 루트 요청과 호출별 명령을 구분해 AD-2의 명령당 한 batch 원칙을 유지하고, 재시도·복구도 그 호출 ID를 재사용하게 한다.

### ADV-03 · high — ‘자동 진행 안’의 수명과 경계가 없다

- **위치:** `architecture-ideapot-shared-context/architecture-ideapot-shared-context.md:121,290`.
- **허용 문언:** “구성원이 명시적으로 시작한 자동 진행 안에서만”, “자동 진행 밖의 요청은 모델 호출 1회다.” 시작의 **대상 ID, 종료, 응답 대기, 다음 HTTP 요청과의 관계**는 정하지 않는다.
- **구성:** A(14.5)는 명시 시작 HTTP 요청이 질문 하나를 게시하면 진행을 끝낸다. B(14.9)는 같은 시작을 세션의 활성 상태로 보고, 이후 사람의 답변 요청에서도 답 검토·다음 질문 호출을 이어 간다. 각자 명시 시작 뒤에만 순차 실행하고 한도를 공유하지만, 동일한 답변 요청이 A에서는 1회, B에서는 여러 호출을 허용한다.
- **증거/영향:** 14.9는 소진 뒤 새 시작이 필요하다고만 닫는다(`epic-facilitation-initiative/tickets.toml:66-67`). 현행 `AiSessionResumed`는 한도 소진 해제일 뿐 자동 진행 ID나 수명이 없다(`crates/domain/src/ai_session.rs:576-592,634-638`). 세션 재개·자동 시작·사람의 답 제출이 서로 다른 의미인데 하나의 bool 또는 요청 수명으로 구현될 수 있다.
- **강화 규칙:** “자동 진행은 세션 소유자의 별도 `run_id`와 시작·응답 대기·실행·종료/소진 상태로 식별한다. 질문 게시 뒤 응답 대기는 같은 run이며, 후속 답변/내부 호출은 그 run을 명시 참조한다. 종료·소진된 run은 후속 답변이나 세션 재개만으로 활성화되지 않는다. 새 시작만 새 run을 만든다.” 요청 응답 진행 스트림의 수명과 도메인 run의 수명도 분리한다.

### ADV-04 · medium — 닫힌 단계 코드의 공통 소유·의미가 정해지지 않았다

- **위치:** `architecture-ideapot-shared-context/architecture-ideapot-shared-context.md:170`.
- **허용 문언:** “서버가 실제로 지난 단계의 닫힌 코드와 경과”, “단계 코드의 형식은 `wire`의 버전 있는 DTO다.” 버전 있는 DTO라는 조건은 **단계 registry, namespace, 경과 단위·기준점**을 하나로 만들지 않는다.
- **구성:** A(14.1)는 `stage: 1`을 맥락 조립, 경과를 요청 시작 이후 밀리초로 정의한다. B(11.6)는 같은 공용 frame의 `stage: 1`을 가져오기, 경과를 단계 시작 이후 초로 정의한다. 둘 다 닫힌 코드·실제 단계·버전 DTO만 전송하지만 공용 표시기는 같은 값을 다른 문장·시간으로 해석한다.
- **증거/영향:** 단계 구분 자체를 14.1 계획에서 정하게 두고(`epic-facilitation-initiative/tickets.toml:8`), 11.6은 그 규약을 재사용한다(`epic-connector-inputs/tickets.toml:78-79`). AD-15에는 `ChangeNotificationWire`·`ChangeKind` 하나라는 수준의 단일 계약이 있으나(`architecture-ideapot-shared-context/architecture-ideapot-shared-context.md:151`) 진행 행에는 없다.
- **강화 규칙:** 14.1이 소유하는 단일 `wire` 진행 계약에 작업 종류와 닫힌 단계 union/namespace를 둔다. 각 코드의 진입/완료 의미, 경과의 단위·기준점·단조성, 단계 반복 표현과 모르는 버전/단계 처리도 고정한다. 11.6은 registry를 확장하고 별도 숫자 의미·시계를 만들지 않는다. frame·단계에는 계속 내용·기록 ID를 넣지 않는다.

### ADV-05 · medium — 응답 스트림의 마지막 결과와 공통 오류 envelope 접합이 없다

- **위치:** `architecture-ideapot-shared-context/architecture-ideapot-shared-context.md:162,170`.
- **허용 문언:** “HTTP 오류 envelope는 하나”, “마지막에 결과를 보낸다”, “실패·시간 초과·한도 소진은 진행과 구분해 알린다.” **이미 응답을 시작한 뒤의 실패를 어떤 frame으로 종결하는지**는 없다.
- **구성:** A(14.1)는 진행 frame 뒤 `Result<AiSessionResult, ErrorWire>`를 보낸다. B(11.6)는 진행 frame 뒤 기존 connector 결과 DTO를 그대로 보내고 오류는 HTTP envelope 경로에 둔다. 둘 다 결과를 마지막에 두고 같은 오류 타입을 쓰지만, 공용 소비자는 terminal discriminator·payload 해석이 다르며 스트림 시작 후 HTTP 상태로 실패를 바꿀 수도 없다.
- **증거/영향:** 14.1의 검사는 시간 초과 표시까지 요구하지만 terminal schema·전송 중 실패·결과 불명은 고정하지 않는다(`epic-facilitation-initiative/tickets.toml:8-9`). UI가 진행 종료를 성공으로 오인하거나, commit된 결과를 실패 재실행할 수 있다.
- **강화 규칙:** 단일 버전 frame union을 정의하고 `Progress`와 정확히 한 번의 `Completed(Result<작업별 결과, 공통 ErrorWire>)`를 구분한다. 성공 terminal은 commit 확인과 필요한 조회 cursor를 포함한다. terminal 없는 끊김은 결과 불명이며 일반 조회로 확인한다. 스트림 전 오류와 스트림 안 오류는 같은 의미 코드를 사용하되, 진행 frame의 ID 금지와 terminal 결과의 인가된 식별자를 구별한다.

### ADV-06 · medium — UI 카탈로그와 서버 문장 코드의 registry가 서로 비어 있다

- **위치:** `architecture-ideapot-shared-context/architecture-ideapot-shared-context.md:162,169`.
- **허용 문언:** “사용자 문구는 `web`의 문구 카탈로그 한 곳”, “서버가 돌려주는 거절·오류와 읽기 모델의 사용자 문장은 코드와 인자로 전달”. **코드의 정본과 인자의 타입/번역 경계**는 지정하지 않는다.
- **구성:** A(12.3)는 카탈로그 key `access.denied`와 위치 기반 인자를 오류 envelope에 연결한다. B(epic 15)는 같은 envelope에 `Denied` 및 이름 있는 인자를 정의하고 attention에는 별도 message key를 둔다. 각자 한 카탈로그·코드 전달·단일 envelope를 지켜도 기존 tracer·새 읽기 모델을 공용 renderer가 함께 소비하지 못한다.
- **증거/영향:** 12.3은 한 거절 경로만 증명하고 나머지는 epic 15가 맡는다(`epic-experience-conformance/epic-experience-conformance.md:30,47`). epic 15는 계약 확정을 미래 인셉션의 한 lane으로 둔다(`epic-locale-completion/epic-locale-completion.md:23-26,54`). 카탈로그를 한 파일에 모으는 것만으로 wire 의미의 일치를 보장하지 않는다.
- **강화 규칙:** 12.3부터 소비할 공통 `wire` 메시지 코드·버전·typed args 규약을 정본으로 고정한다. application의 의미 오류/사유 타입은 delivery에서 한 번 mapping하고, `web` 카탈로그는 그 wire 코드로 찾는다(application→wire 의존을 새로 만들지 않는다). 번역할 제품 문구와 그대로 보일 인가된 사용자 내용 인자를 구별하고, 모르는 코드는 원문 문자열 fallback 없이 일반 오류로 닫는다.

### ADV-07 · medium — 로케일이 모델 요청의 멱등성에 들어가는 경계가 없다

- **위치:** `architecture-ideapot-shared-context/architecture-ideapot-shared-context.md:72,115,169`.
- **허용 문언:** AD-2는 “요청의 canonical digest”와 같은 digest의 원래 결과 반환을 요구한다. 새 행은 “모델에는 화면 로케일의 언어로 답하라는 지시만 더”하도록 한다. **로케일/응답 언어가 논리 요청인지 실행 메타데이터인지**는 정하지 않는다.
- **구성:** A(12의 쿠키 로케일/기존 요청)는 동일 command ID 재시도 때 바뀐 쿠키를 부수 메타데이터로 보내고 원래 결과를 기대한다. B(epic 15)는 `response_language`를 DTO와 canonical digest에 넣는다. 각자 AD-2를 따르지만 응답 유실 후 영어→한국어 전환 재시도가 A에서는 원래 결과, B에서는 `Conflict`가 된다. 반대로 digest 밖에서 언어를 매번 다시 정하면 아직 receipt가 없는 재시도·자동 하위 호출의 언어가 바뀔 수 있다.
- **증거/영향:** 로케일은 쿠키에 둔다(`epic-experience-conformance/epic-experience-conformance.md:81`). 현행 질문 digest는 세션·질문·이의·모드만 포함하며(`crates/application/src/services/ai_session.rs:350-361`) `ModelRequest`에는 언어 필드가 없다(`crates/application/src/ports/ai_session.rs:18-23`). 언어 지시를 넣을 위치도 epic 15 인셉션에 남겼다(`epic-locale-completion/epic-locale-completion.md:57`).
- **강화 규칙:** 최초 실행 시 정규화한 응답 언어를 루트 요청의 실행 메타데이터로 고정하고 내부 호출이 상속한다. 같은 논리 명령의 재전송에서는 현재 UI 쿠키가 이 값을 바꾸지 않으며, receipt가 있으면 원래 출력을 반환한다. `ContextAssembler`만 typed 언어 메타데이터를 제품 지시로 변환한다. 카탈로그 문장·번역된 UI read model을 근거 입력으로 재사용하지 않고, 선택 근거·lineage·맥락 버전은 로케일과 독립으로 유지한다.

### ADV-08 · high — 복구와 삭제가 합칠 tombstone의 대상·소유자가 없다

- **위치:** `architecture-ideapot-shared-context/architecture-ideapot-shared-context.md:79,85,164`.
- **허용 문언:** 복구 기준은 “백업과 따로 보관하는 철회·삭제 기록(내용 없이 대상 ID와 시각)”. AD-3은 projection도 단일 소유라고 하지만 이 기록을 지도에 배정하지 않는다. **대상 ID의 유형·범위·버전과 삭제/공유철회/구성원 제거 구분**이 없다.
- **구성:** A(13.3)는 `(주체 또는 material UUID, 시각)` deny 기록을 복구한다. B(epic 8)는 `(ContentRef.content_id, 시각)` 삭제 기록을 만든다. 둘 다 내용 없는 대상 ID·시각이고 원본 상태 변경은 ledger에 남겨도, A는 B의 ID가 자료·content·버전 중 무엇인지 판단하지 못한다. 공유철회의 특정 수신자와 원문 전체 삭제도 구분할 수 없다.
- **증거/영향:** 13은 절차를 먼저 만들고 삭제 방식은 epic 8과 나중에 맞춘다(`epic-pilot-readiness/epic-pilot-readiness.md:68`); epic 8도 같은 접합을 열린 질문으로 둔다(`epic-audit-and-deletion/epic-audit-and-deletion.md:46`). 복구기는 대상 자료를 살려 놓거나 무관한 권한까지 지울 수 있다.
- **강화 규칙:** 백업 밖 기록의 단일 소유 application 모듈/port를 지도에 배정한다. 내용을 담지 않는 typed effect schema에 `종류`, typed 대상/범위(필요한 주체·수신자·content version), 원인 event ID·ledger 위치, 기록 시각을 고정한다. source·sharing·topic은 자기 정본 이벤트만 만들고 외부 기록은 그 공통 schema의 복구용 투영으로 생산한다. 13.3 복구기와 epic 8 삭제기가 동일 codec·replay fixture를 소비한다.

### ADV-09 · high — 백업 밖 철회·삭제 기록의 완전성을 증명할 수 없다

- **위치:** `architecture-ideapot-shared-context/architecture-ideapot-shared-context.md:72,91,133,164`.
- **허용 문언:** “복원 뒤 그 기록을 다시 적용”하고 “현재 권한·철회·삭제 상태를 다시 적용한 뒤에만 읽기를 제공”. 그러나 AD-2의 원자 경계는 ledger+ContentStore이고 별도 기록의 **내구성 확인·복구 cutoff·누락 판정 기준**이 없다.
- **구성:** A(13.3)는 존재하는 외부 로그를 끝까지 적용하면 복구 완료로 연다. B(epic 8)는 삭제 commit 후 외부 기록을 비동기 투영한다. 양쪽은 각자의 ledger commit·projection 순서·외부 기록 재적용을 지키지만, commit 직후 외부 기록 저장 전에 호스트가 소실되면 A는 누락 자체를 알아낼 수 없다. “현재”를 보장하는 두 요구를 합성할 근거가 없다.
- **증거/영향:** AD-5 checkpoint는 반영한 ledger 위치일 뿐 사라진 원본 ledger의 마지막 commit 위치를 증명하지 않는다. 13.3의 검사는 공유철회·구성원 제거 후 정상 복구이며 외부 로그 기록 실패/중단을 포함하지 않는다(`epic-pilot-readiness/tickets.toml:42-43`). 철회나 삭제가 백업 이후였으면 과거 권한·본문이 다시 제공될 수 있다.
- **강화 규칙:** “철회·삭제 정본과 외부 기록 전송 항목은 같은 AD-2 batch에 넣는다. 외부 보관소의 내구 반영 위치와 복구에 필요한 cutoff를 별도로 확인하고, 필요한 위치까지의 연속성이 증명되지 않으면 복구 읽기를 열지 않는다. 삭제 완료는 필요한 외부 기록의 내구 반영까지 포함한다.” 정상 서버의 적용 경로도 같은 기록 계약을 쓰고, 외부 기록 실패와 commit 사이 crash를 수용 기준에 넣는다. 단순 파일 존재/EOF는 완전성 증명이 아니다.

### ADV-10 · high — 데이터 처리 승인의 ‘대체’ 키가 없어 사안별 승인이 전역 승인과 충돌한다

- **위치:** `architecture-ideapot-shared-context/architecture-ideapot-shared-context.md:127,285`.
- **허용 문언:** AD-11은 “데이터 처리 결정은 provider, 목적, 처리 설정과 적용 범위(공간)를 가진다.” Deferred는 “사안별로 승인”하고 “새 승인은 이전 허용 범위를 대체하고 이전 승인은 이력으로 남는다.” **무엇이 동일 승인 대상인지, 이전 승인을 찾는 key가 무엇인지**는 없다.
- **구성:** A(13.4 승인 화면)는 사안 B의 새 승인이 B의 이전 승인만 대체한다고 구현한다. B(모델 호출 조회)는 최신 승인 이벤트 하나를 현재 승인으로 읽어 B만 허용하고 기존 사안 A는 차단한다. 둘 다 새 승인으로 이전 허용 범위를 대체하고 이력을 남기며 provider 전송을 검사하지만, 두 사안을 차례로 승인한 뒤 화면과 실제 허용 범위가 달라진다.
- **증거/영향:** 현행 승인 이벤트는 `approved_topic_ids` 목록이고(`crates/domain/src/data_processing.rs:20-27`) 새 UUID stream마다 기록한다(`crates/application/src/services/ai_session.rs:147-163`). 조회 port에는 사안 인자가 없으며(`crates/application/src/ports/ai_session.rs:624-628`), PG는 `ORDER BY a.ledger_position DESC LIMIT 1`이다(`crates/adapters/src/pg/topic_store.rs:881-887`). 따라서 현행 코드가 이미 사안별 대체를 제공한다고 볼 수 없다.
- **강화 규칙:** D82의 사안별 승인을 보존하도록 승인 aggregate의 key와 대체 범위를 명시한다. 예: `(사안, provider, 호출 목적)`별 현재 승인 하나이며 새 이벤트는 같은 key의 이전 범위·설정 전체를 대체한다. 그 key의 expected version으로 동시 변경을 충돌시키고, 승인 화면·전송 직전 재확인·감사 조회가 같은 해석을 사용한다. 기존 전역 최신 승인 조회와 목록형 이벤트의 이전 해석도 함께 정해 cutover한다.

## 권장 인계 검사 — 미실행

- 잔여 1에서 서로 다른 명령의 실제 provider 진입 수, 실패/출력 저장 충돌/재시도 시 호출별 차감 수.
- 자동 진행의 응답 대기·다른 요청·소진·세션 재개에서 run 경계 일치.
- AI와 connector가 동일 frame codec·단계 registry·시간 기준·terminal 오류를 소비하는 교차 fixture.
- 로케일 변경 후 같은 command ID 재시도 및 자동 하위 호출의 언어·근거 lineage 보존.
- 철회/삭제의 외부 기록 실패·crash·누락 로그에서 복구 fail-closed, 두 사안의 독립 승인 대체.
