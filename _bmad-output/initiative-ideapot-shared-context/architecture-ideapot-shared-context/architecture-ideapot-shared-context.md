---
name: IdeaPot Shared Context
type: architecture-spine
purpose: build-substrate
altitude: initiative
paradigm: 'Rust hexagonal (ports & adapters / clean architecture), SOLID; event-sourced ledger core with CQRS read projections'
scope: 독립적으로 구현하는 IdeaPot 기능 사이의 권한·공유 맥락·출처/버전·변경 영향·AI 실행·영속화·입출력 일관성
status: final
created: 2026-10-13
updated: 2026-11-12
binds: [FR-1, FR-2, FR-3, FR-4, FR-5, FR-6, FR-7, FR-8, FR-9, FR-10, FR-11, FR-12, FR-13, FR-14, FR-15, FR-16, FR-17, FR-18, FR-19, FR-20, FR-21, FR-22, FR-23, FR-24, FR-25, FR-26, FR-27, FR-28, FR-29, NFR-1, NFR-2, NFR-3, NFR-4, NFR-5, NFR-6]
sources:
  - ../prd-ideapot-shared-context/prd-ideapot-shared-context.md
  - ../prd-ideapot-shared-context/addendum.md
  - ../forge-ideapot-shared-context/decisions.md
  - ../research-ideapot-context-assembly/research-ideapot-context-assembly.md
  - ./.memlog.md
companions:
  - ../ux-ideapot-shared-context/DESIGN.md
  - ../ux-ideapot-shared-context/EXPERIENCE.md
---

# IdeaPot Shared Context — Architecture Spine

## Design Paradigm

**Rust hexagonal architecture (ports & adapters / clean architecture), SOLID 적용.** 정본은 추가 전용 ledger이고, 읽기는 ledger와 원문 저장소에서 만든 파생 projection으로 한다(event sourcing + CQRS). 외부 시스템(DB, 모델, 검색, graph, 인증)은 모두 port 뒤의 adapter다.

| 계층 | crate | 책임 |
| --- | --- | --- |
| Primitives | `kernel` | ID, 시간, 버전, ledger 위치 같은 순수 primitive |
| Domain | `domain` | 모듈별 순수 `decide`/`evolve`, 권한 정책 함수. I/O 없음 |
| Application | `application` | use case(명령·조회 handler), port trait, `AccessService`, `ContextAssembler`, 퍼실리테이션 조정, port conformance test-kit |
| Adapters | `adapters` | port 구현. backend·provider별 feature(`turso`, `pg`, `s3`, 모델·검색·인증 provider) |
| Delivery | `wire`, `server`, `web`, `daemon`, `cli` | client↔server DTO, Axum HTTP + composition root, UI(Dioxus fullstack), 운영 작업 |

## Invariants & Rules

```mermaid
flowchart BT
    domain --> kernel
    application --> domain
    application --> kernel
    wire --> kernel
    adapters --> application
    adapters --> kernel
    adapters --> wire
    server --> application
    server --> adapters
    server --> wire
    daemon --> application
    daemon --> adapters
    cli --> application
    cli --> adapters
    web --> wire
    web --> kernel
    server --> web
```

화살표는 "의존한다"이다. 그림에 없는 의존은 금지한다.

### AD-1 — Hexagonal crate 경계와 SOLID [ADOPTED]

- **Binds:** all
- **Prevents:** 계층 역류, DB·provider에 묶인 도메인, 구현마다 다른 port 의미, 모듈 경계의 점진적 붕괴
- **Rule:** 의존 방향은 위 그림만 허용하며 workspace crate 의존으로 컴파일 단계에서 강제한다. 예외는 `web` → `application` 하나이며 `web`의 서버 렌더링·server function용 `server` feature에서만 허용한다. `server`는 이 feature를 켠 `web`에 의존해 UI를 연결하고, 브라우저용 `web` 빌드는 `application`에 의존하지 않는다. 개발·테스트 전용 의존은 따로 선언하며 배포 대상에서 켜지 않는다. `domain`은 `kernel`만 의존하고 I/O·시계·난수를 직접 쓰지 않는다. `adapters`는 `domain`에 직접 의존하지 않는다. Port trait는 그것을 사용하는 `application`이 소유한다(DIP). Port는 역할별로 작게 나누며 하나의 거대 persistence/provider trait를 만들지 않는다(ISP). 새 backend·provider는 도메인 수정 없이 adapter 추가로 붙인다(OCP). 같은 port의 모든 구현은 `application` test-kit의 공통 conformance suite를 통과해야 한다(LSP). 각 crate·모듈은 위 표의 한 책임만 가진다(SRP).

### AD-2 — 단일 쓰기 경로와 원자적 commit [ADOPTED]

- **Binds:** 모든 상태 변경, NFR-4
- **Prevents:** 우회 쓰기, 부분 commit, 동시 변경의 덮어쓰기, 기능별 검사 누락
- **Rule:** 상태 변경은 명령 → `application` handler → `domain::decide` → `CommitPort::commit` 경로뿐이다. 한 명령은 하나의 commit batch를 만든다. batch는 판단에 읽은 모든 stream과 쓰는 모든 stream의 expected version을 선언하고, `CommitPort::commit`은 그 버전을 모두 원자적으로 검증한 뒤 모든 ledger 이벤트와 `ContentStorePort` 변경을 함께 commit하거나 아무것도 commit하지 않는다. 버전이 하나라도 다르면 덮어쓰지 않고 `Conflict`로 실패한다. 여러 stream을 바꾸는 명령은 반드시 한 batch로 낸다. 이 트랜잭션 경계를 제공하지 못하는 adapter는 해당 배포·작업을 거부하며 부분 commit을 성공으로 보고하지 않는다. 큰 바이너리 첨부 바이트는 이 트랜잭션 밖의 `BlobStorePort`에 commit 전에 올리고, batch에는 그 `BlobRef`만 담는다(AD-12). idempotency key는 (인증 주체, 명령 유형, 대상 stream) 범위에서 유일하고, batch와 함께 원자적으로 기록되어 요청의 canonical digest와 결과에 묶인다. 같은 key와 같은 digest의 재시도는 효과를 다시 적용하지 않고 원래 결과를 돌려주며, 같은 key와 다른 digest는 `Conflict`다. 첨부 명령의 canonical digest는 논리 요청, 대상, expected version, 파일 digest·크기로 계산하며 서버가 만든 blob key·업로드 시도 ID·시각은 넣지 않는다. 그래서 같은 파일의 재시도는 원래 결과와 `BlobRef`를 돌려받고, 재시도 때 새로 올린 blob은 정리 대상이 된다. key 기록은 ledger와 같은 기간 보존한다. 권한·버전·자동화 한도 검사는 이 경로에서 commit 전에 한다. projection·adapter·UI·AI는 ledger나 원문 저장소에 직접 쓰지 않는다.
- **부록(2026-10-25, epic-backend-parity entries 4–5) — 사안 범위 snapshot guard:** expected-version 검증은 stream 단위라 사안 하나에 기여하는 여러 stream(사안 stream·결정·성명·자료·입장 stream)에 걸친 동시 이력을 못 잡는다. 그래서 commit batch는 판단 근거 스냅샷의 사안 T와 ledger 위치 P를 `TopicSnapshotGuard`로 함께 선언할 수 있고, `CommitPort::commit`은 위치 P 이후에 사안 T에 속한 이벤트(T 자신의 stream 또는 T에 attributed된 stream의 이벤트)가 하나라도 commit되었으면 `Conflict`로 실패한다. 이 검증은 expected-version 검증과 같은 원자적 경계 안, 쓰기 전에 하며 부분 commit은 없다. 사안 소속 규칙은 `workbench_topic_of`(이벤트 payload가 사안을 말하는 유형)가 정하고 PG·Turso는 `topic_workbench_stream_projection`, 메모리 fake는 같은 규칙의 stream 매핑으로 계약을 공유한다. 최초 attribution을 유지하며 conformance suite가 세 backend의 순서·충돌 결과 동일성을 검증한다.

### AD-3 — 레코드 유형별 단일 소유 모듈

- **Binds:** 모든 ledger 이벤트 유형, Capability → Architecture Map의 모듈
- **Prevents:** 같은 엔티티를 두 모듈이 서로 다른 이벤트·의미로 바꾸는 분기
- **Rule:** 각 이벤트 유형과 stream은 정확히 하나의 domain 모듈이 소유하고 그 모듈의 `decide`만 발행한다. 모듈은 자기 stream의 이벤트만 발행한다. 다른 모듈의 상태가 필요하면 projection을 읽거나 그 소유 모듈에 명령을 보낸다. 다른 모듈의 사실 때문에 상태가 바뀌어야 하면, 원인 모듈은 자기 stream에 사실을 남기고 영향받는 소유 모듈이 그 사실을 소비해 자기 명령·이벤트로 반응한다. 소유 관계와 교차 모듈 반응은 Capability → Architecture Map을 따른다. projection과 인덱스도 각각 하나의 소유 모듈을 가진다.

### AD-4 — 정본 ledger와 원문 저장소의 분리 [ADOPTED]

- **Binds:** FR-2, FR-3, FR-14–FR-16, NFR-1, NFR-5
- **Prevents:** 기능별 이력 방식 분기, 과거 동의 재현 불가, 원문 삭제 불가, 재처리 중 사적 원문 재유출
- **Rule:** 입장·동의·공유·철회·버전 등 모든 상태 변경은 추가 전용 ledger 이벤트로 남는다. ledger 이벤트에는 원문·AI 출력 본문을 넣지 않고 `ContentRef`(content ID + content version)로만 참조한다. 원문과 AI 출력 본문은 `ContentStorePort` 뒤의 버전 있는 저장소에 두며 읽기는 AD-8 판정을 거친다. 원문 삭제는 ledger를 고치지 않고 `ContentStorePort`의 삭제로만 하며, 삭제 사실은 ledger 이벤트로 남긴다. 삭제는 그 원문에 의존하는 파생물·인덱스·embedding·캐시를 모두 찾아 먼저 사용 불가로 만들고(즉시 차단), 이어서 원문과 의존 파생 본문을 실제로 제거했음을 확인해야 완료로 보고한다(요청 삭제 정책, D82). 사용 불가 처리만으로는 완료가 아니다. 재생성·재색인은 삭제된 원문을 제외하고, 감사 이벤트에는 본문 없이 ID 참조만 남긴다. `BlobStorePort`에 있는 첨부 바이트도 의존 사본이다: 삭제는 그 blob의 모든 객체 버전이 사라졌음을 확인해야 완료이며, 삭제가 실패하거나 확인할 수 없으면 미완료로 표시하고 다시 시도한다. 백업이나 provider가 보유한 사본처럼 즉시 제거할 수 없는 사본은 상태와 남은 보존 기간을 추적하고, 복원·제공하지 않으며, 정책이 충족될 때까지 삭제를 미완료로 표시한다.

### AD-5 — 파생물과 projection [ADOPTED]

- **Binds:** 화면 read model, 검색 인덱스, 요약, graph fact, embedding, AI 출력
- **Prevents:** 파생물이 정본처럼 쓰이거나 확인·동의 상태를 바꾸는 분기, 재생성 불가능한 인덱스
- **Rule:** 위 항목은 모두 파생물이다. ledger와 원문 저장소에서 권한 범위 안에서 다시 만들 수 있어야 한다. 모든 파생 본문은 정확한 입력 content version과 관련 이벤트 ID를 기록한다. 입력이 바뀌거나 철회·삭제되면 의존 파생물은 반환·사용 전에 stale로 표시되고 현재 내용으로 제시되지 않으며, 재생성 시 모든 입력을 다시 인가한다. 파생물은 이해 정렬·입장·동의·합의·실행·고객 수용 상태를 만들거나 바꾸지 않는다. 각 projection·인덱스는 하나의 소유 모듈과 입력 계약을 가진다. checkpoint는 빠짐없이 반영한 전역 ledger 위치이며, 위치 P까지의 모든 이벤트를 원자적으로 반영했을 때만 P를 내세운다. 재생성은 이전 세대·checkpoint에 대한 compare-and-swap으로 게시하며 더 새로운 checkpoint를 낡은 것으로 덮지 않는다. 재생성 결과에는 입력과 생성 시점 권한 판정 위치를 기록한다. 공개 범위는 조회 시점의 AD-8 판정을 넘지 않으며, 과거 권한 상태 재현은 감사 기록으로만 제공하고 현재 조회 권한을 주지 않는다.

### AD-6 — 독립 상태 유형과 버전 고정 [ADOPTED]

- **Binds:** FR-4, FR-5, FR-7, FR-11–FR-13, FR-20–FR-24, NFR-2, NFR-4
- **Prevents:** 읽음을 이해로, 이해를 동의로, 공식화를 검증으로 승격하는 분기. 낡은 확인을 새 버전에 재사용하는 분기
- **Rule:** 읽음, 이해 정렬, 입장, 결정별 동의, 팀 합의, 공식 내용, 부분 실행, 고객 수용, 사실 검증 상태는 서로 다른 이벤트 유형이며 서로를 추론하지 않는다. 이해 정렬·동의·합의·공식화 이벤트는 참조한 사안·범위와 맥락 버전을 담는다. 공식화·합의 명령은 포함한 항목들의 expected version을 담고, 그중 하나라도 바뀌었으면 실패한다. 합의 명령은 그 결정의 관련 참여 범위에서 현재 맥락 버전의 충분한 이해 확인이 충족되지 않았으면 대기하거나 거부하며 합의 이벤트를 발행하지 않는다(충분성의 기준은 OQ-9, spec Constraints "충분한 이해 확인을 합의의 전제에서 빼지 않는다"). 관련 맥락이 바뀌면 이해 정렬을 소유한 모듈이 영향받은 정렬에만 무효화 이벤트를 발행하며, 원인 모듈은 다른 모듈의 stream에 쓰지 않는다(AD-3). 과거 기록은 과거 버전의 기록으로 남는다. 조건부 가정·if 전제에 의존하는 결론은 그 의존 관계를 이벤트로 유지한다. 검증 표시는 확인된 근거와 검토 결과 없이 만들지 않고, 필수 이해 확인 질문이 미해결이면 이해 정렬 표시를 보류한다(구체 기준은 OQ-9). 부분 실행(파일럿 정책): 영향받은 실행의 판단은 제품 오너와 해당 영향의 관련 구성원이 함께 기록하며 판단 이유·주체·재검토 조건을 남긴다. 영향받는 되돌릴 수 없는 실행은 판단이 기록될 때까지 정지 상태이고, 무관한 실행은 계속할 수 있으며, 되돌릴 수 있는 실행은 위험과 유지 조건을 명시해야 유지된다. 실행 유지는 합의 성립이 아니다.

### AD-7 — 시간·맥락 출처 envelope [ADOPTED]

- **Binds:** 모든 ledger 이벤트와 파생물, FR-2, FR-3, FR-5, FR-29, NFR-5
- **Prevents:** 모듈마다 출처의 시간 의미나 맥락 범위를 다르게 기록하는 분기
- **Rule:** 모든 ledger 이벤트 envelope는 시간 축과 맥락 축을 가진다(D37, D44). 시간: `recorded_at`(commit 시 서버 시계, `ClockPort`), ledger 위치(store가 부여하는 전역 순서), 해당되면 `source_time`(원본에서 말하거나 작성한 때). 맥락: 사안·범위 ID, 원본 채널·원본 `ContentRef`, 행위자(주체 ID와 역할; AI면 모델 ID와 조립 규칙 버전), 당시 맥락 버전. 유효 구간은 이벤트에 따로 저장하지 않고 정정·대체·철회 이벤트로 끝나며 projection이 계산한다. 파생물은 입력 `ContentRef`·이벤트 ID 목록(lineage)을 가진다. 모든 이벤트는 `causation_id`(직접 원인이 된 이벤트·명령)와 `correlation_id`(한 사용자 요청에서 시작된 연쇄 전체)를 가지며, AD-3의 교차 모듈 반응은 원인 사실의 이벤트 ID를 `causation_id`로 담는다.

### AD-8 — 인증 주체와 권한 판정 [ADOPTED]

- **Binds:** FR-14–FR-18, FR-20, FR-28, NFR-1, 모든 읽기 경로
- **Prevents:** 기능별 권한 판정, 파생물·UI 메타데이터·알림을 통한 노출, 클라이언트가 보낸 사용자 ID 신뢰, 철회 후 신규 사용, 기본값 변경의 소급 공개
- **Rule:** 요청 주체는 서버가 `IdentityPort`로 인증한 주체만 쓰며, 클라이언트·모델·provider가 준 사용자 ID나 namespace를 인가 근거로 쓰지 않는다. 권한은 ledger의 공유·철회·기본값·참여 범위 이벤트로 계산하며, 늦을 수 있는 권한 projection이 아니라 최신 commit된 권한 관련 ledger 위치를 기준으로 판정한다. 판정은 `domain`의 순수 정책 함수와 이를 호출하는 `application::AccessService` 하나로만 하며, 다른 모듈이 판정 로직을 따로 구현하지 않는다. 판정 엔진은 교체할 수 있으나 공유·철회의 정본은 ledger다(D45). 화면 조회, 검색 결과, 알림, 외부 전달, 맥락 조립, 사용 기록 조회는 모두 반환 직전에 이 판정을 거친다. 캐시·projection·인덱스에서 온 후보는 반환하거나 메타데이터로 드러내거나 모델에 넣기 전에 하나씩 판정하며, 거부된 후보는 식별 메타데이터까지 제거한다. 비동기 조회·조립·생성은 반환·전달·저장 직전에 다시 판정하고, 그사이 권한이 바뀌었으면 결과를 반환하거나 저장하지 않는다. 같은 판정은 렌더링된 제목·요약·인용과 접근성 이름·설명, 툴팁, 이미지 대체 텍스트, 페이지·탭 제목, 보조기술 안내, 알림 문구에도 적용한다. 파일럿 기본값: 전문가–AI 대화와 파생 요약·통찰은 비공개로 시작하고, 공유 선택을 거친 내용만 허용된 대상에게 보인다. 기본값 변경이나 권한 확대는 과거 비공개 내용을 소급 공개하지 않으며 외부 전달이 비공개 내용을 자동 포함하지 않는다. 파생물은 모든 입력을 볼 수 있는 사람만 본다(D39). 입력 소유자가 그 파생물을 따로 공유하면 그 범위를 따르되 수신자의 시스템 권한을 넘지 않는다. 여러 소유자의 입력을 합친 파생물을 교집합보다 넓히려면 각 입력 소유자의 공유가 모두 필요하다(D45). 입력 공유가 철회되면 파생물의 공개 범위를 다시 계산한다. 접근할 수 없는 근거는 제목·내용 없이 "접근할 수 없는 근거 N개"로만 표시한다. 이 예외는 허용된 결론에 연결된 근거의 접근 한계에만 적용하며, 영역별 상태 줄 같은 요약의 개수는 후보별 현재 인가를 거친 뒤에만 세고 숨은 기록이나 타인의 개인 상태의 총계를 드러내지 않는다. 사용자가 조절하는 알림 대상·범위·묶음 설정은 허용 범위 안에서만 동작하며 접근을 넓히거나 중요한 이견·영향 항목을 없애지 않는다.

### AD-9 — 제품 소유 맥락 조립 [ADOPTED]

- **Binds:** 모든 모델 호출, FR-8, FR-9, FR-11, FR-17, FR-19, NFR-3
- **Prevents:** provider마다 공개 범위·이견 보존·버전 판단이 갈라지는 분기, provider 교체 시 제품 규칙 소실, 예산 때문에 조용히 사라지는 이견
- **Rule:** 모델 호출의 입력은 `application::ContextAssembler`만 만든다. 기능은 검색·memory provider를 직접 불러 prompt를 만들지 않는다. provider 결과는 출처 ID·버전이 붙은 후보이며, 조립 직전에 후보의 현재 권한·출처·버전·철회를 AD-8로 재확인한다. 사용자 대화와 퍼실리테이터 분석은 같은 원본·권한 규칙을 쓰되 서로 다른 조립 규칙을 가지며, 조립 규칙은 버전을 가진다(D34). 조립 마지막에 해당 사안에 연결되고 수신자가 볼 수 있는 미해결 이견·조건·불확실성 기록이 입력 예산 안에 모두 들어갔는지 확인한다. 빠진 것이 있으면 일부 관점이 빠졌다는 사실과 빠진 기록의 종류·개수(AD-8 판정을 통과한 기록만 센다)를 출력에 표시하며 전체 분석처럼 답하지 않는다. 범위를 나눠 여러 번 처리하는 것은 AD-10의 명시적 자동 진행 안에서만 하고 모든 호출이 같은 세션 한도를 차감한다. 그 밖의 요청은 모델 호출 1회와 누락 표시로 처리한다(D46, FR-17, NFR-3).

### AD-10 — AI 출력과 근거 사용 기록 [ADOPTED]

- **Binds:** 모든 AI 답변·요약·분석·질문 생성, FR-3, FR-8–FR-10, FR-22, NFR-5, NFR-6
- **Prevents:** AI가 사람 확인 상태를 대행하는 분기, 운영 로그 만료로 영향 분석 불가, 자동 질문의 한도 우회
- **Rule:** AI 출력 본문은 `ContentStorePort`에 파생물로 저장하고, 출력마다 근거 사용 이벤트를 ledger에 남긴다: 출력 ID, 호출 목적, 수신자, 모델 ID와 조립 규칙 버전, 사용한 근거 `ContentRef`·이벤트 ID, 당시 권한 판정의 ledger 위치, 접근 불가로 빠진 근거의 개수와 이유. 사용 기록 조회도 AD-8을 따른다. 근거가 철회·정정되면 사용 기록으로 영향받은 출력을 찾아 새 사용을 막거나 재검토로 표시한다. AI의 제안은 명령으로만 처리되며 이해 정렬·입장·동의·합의는 사람의 명령으로만 기록된다. 구성원이 보낸 질문, 자동 질문, 자기 질문, 하위 호출은 시작 전에 설정된 하나의 유한한 세션 한도를 공유하며, 한도 차감과 소진은 AD-2 경로에서 기록한다(사용자 결정, 2026-11-12). 개인 AI 세션·한도·자동 진행의 도메인 소유자는 하나(코드의 `ai_session` 모듈, 지도의 `facilitation` 책임)이며 별도의 세션·잔여·차감 정본을 만들지 않는다. 모든 실제 모델 호출은 그 소유자의 공통 호출 진입점에서 고유한 호출 ID로 1회 차감을 먼저 commit한 뒤 시작한다. 이미 시작한 호출의 실패·충돌은 그 차감을 없애지 않고, 출력 저장은 같은 호출 ID를 참조하는 별도 명령이며 다시 차감하지 않고, 재시도와 복구는 같은 호출 ID를 재사용한다. 한도가 설정되지 않으면 자동 시작하지 않는다. 자기 질문은 AI가 다음 질문을 정하려고 하는 추가 모델 호출이고 하위 호출은 한 요청이 범위를 나눠 모델을 여러 번 부르는 것이다. 둘 다 구성원이 명시적으로 시작한 자동 진행(run) 안에서만 서버가 차례로 실행하며 호출마다 차감한다. 자동 진행은 세션 소유자의 별도 `run_id`와 시작·응답 대기·실행·종료·소진 상태를 가진다. 질문 게시 뒤 응답 대기는 같은 run이고 후속 답변과 내부 호출은 그 run을 명시 참조하며, 종료·소진된 run은 후속 답변이나 세션 재개만으로 다시 활성화되지 않고 새 시작만 새 run을 만든다. 요청 응답 스트림의 수명과 run의 수명은 별개다. 자동 진행 밖의 요청은 모델 호출 1회다. 별도 역할의 하위 에이전트를 두지 않는다.

### AD-11 — 교체 가능한 외부 provider [ADOPTED]

- **Binds:** 모델, embedding·검색, temporal graph, memory, 인증 provider. 관리형 서비스 포함
- **Prevents:** provider 종속 도메인 로직, 관리형 저장소가 사실상 정본이 되는 분기
- **Rule:** provider는 `ModelPort`, `RetrievalPort`, `IdentityPort` 등 역할별 port 뒤의 adapter다. 검색·graph·memory provider는 저장·색인·검색만 하며 결과를 출처 `ContentRef`·버전이 붙은 후보로 돌려준다. provider의 scope·namespace·filter·결과는 권한 판정이나 제품 의미의 확정이 아니다. 관리형 서비스는 허용한다(D35). 다만 사용자가 내용을 읽을 수 있다는 사실만으로 외부 provider에 보낼 권한이 생기지는 않는다. 비공개·파생 내용, embedding, 검색 질의를 provider에 보내려면 그 provider의 보존·학습·캐시·로그 조건이 적용되는 데이터 처리 결정으로 허용되어야 하며, 허용되지 않으면 보내지 않는다. 데이터 처리 결정은 provider, 목적, 처리 설정과 적용 범위(공간)를 가진다. 현재 유효한 승인은 `(사안, provider, 호출 목적)`마다 하나이고 revision을 가지며, 같은 key의 새 승인은 이전 범위·설정 전체를 대체하고 이전 승인은 이력으로 남는다. 그 key의 expected version으로 동시 변경을 충돌시키고, 승인 화면·전송 직전 재확인·감사 조회가 같은 해석을 쓴다. 모델 호출 전 `ContextAssembler`는 보낼 내용이 모두 그 범위 안인지 확인하고, 범위 밖이거나 범위를 알 수 없는 내용이 있으면 보내지 않는다. 모든 외부 전송은 실제 dispatch 직전에 현재 승인 revision·목적·처리 설정·범위를 다시 검사하며, 이전 승인으로 준비된 대기·재시도·후속 호출은 다시 검사하기 전에는 보내지 않는다. 보내는 자료는 그 목적에 필요한 최소한이고 AD-9가 조립했거나 AD-8을 통과한 것뿐이다. provider 결과와 provider가 보유한 사본은 파생물이며 AD-4 삭제 규칙과 AD-8을 따른다.

### AD-12 — 교체 가능한 영속화 port와 backend 동등성 [ADOPTED]

- **Binds:** 모든 영속화, 개발·운영 환경
- **Prevents:** Turso와 PostgreSQL 사이의 순서·충돌·권한 결과 차이, SQL 방언이 도메인에 새는 분기
- **Rule:** 영속화는 역할별 port로 나눈다: `CommitPort`(원자적 batch commit, 다중 stream expected version, idempotency), `LedgerReaderPort`(stream·전역 위치 순 읽기), `ContentStorePort`(버전 있는 저장·조회·삭제와 첨부 업로드 예약), `ProjectionStorePort`(projection 상태와 checkpoint), `BlobStorePort`(큰 바이너리 첨부 바이트의 저장·조회·삭제). 개발은 Turso, 운영은 PostgreSQL adapter를 쓰고 SQL·스키마·migration은 각 adapter가 소유한다. Turso adapter가 생기기 전에는 개발도 PostgreSQL을 쓰고 suite는 PostgreSQL adapter와 메모리 fake에서 돈다. 한 환경의 ledger와 `ContentStorePort`(텍스트 원문, AI 출력 본문, 첨부 메타데이터와 업로드 예약)는 같은 backend의 같은 트랜잭션 경계에 둔다. 큰 바이너리 첨부 바이트만 `BlobStorePort` 뒤 S3 호환 객체 저장소(사용자 네트워크의 RustFS, adapter는 `object_store` crate)에 둔다. 첨부 참조 `BlobRef`는 `kernel`의 `BlobKey`(UUIDv7), `ContentDigest`(저장된 바이트의 SHA-256, 직렬화는 소문자 64자 hex, S3 ETag가 아님)와 바이트 크기다. 첨부 수명은 한 경로다: 업로드 전에 `ContentStorePort`에 만료 시각이 있는 업로드 예약을 남기고, 업로드마다 새 key로 바이트를 올려 digest를 확인한 뒤, 최종 commit이 같은 트랜잭션에서 유효한 예약을 참조로 바꾸면서 content 버전과 ledger 이벤트를 남긴다. `daemon`의 정리 작업은 만료된 미참조 예약을 먼저 트랜잭션으로 회수 중 상태로 바꾼 뒤에만 그 blob을 지운다. 만료되었거나 회수 중인 예약을 참조하는 commit은 `Conflict`로 실패하고 새 업로드가 필요하다. 참조되었거나 유효한 예약의 blob은 지우지 않는다. 내용 해시로 blob을 공유(dedup)하지 않는다. 클라이언트는 blob에 직접 접근하지 않으며(사전 서명 URL 없음) 서버가 AD-8 판정 뒤 전달한다. 첨부 bucket은 versioning·object lock·legal hold·retention을 끈 상태여야 하며, `BlobStorePort` S3 adapter는 시작할 때 이를 확인하고 확인할 수 없으면 시작하지 않는다. 각 adapter는 expected-version 검사와 append를 자기 트랜잭션 안에서 원자적으로 하며, 같은 버전에 대한 동시 append는 정확히 하나만 성공하고 나머지는 `Conflict`다. 두 backend의 고유 동작이 같다고 가정하지 않는다. conformance suite는 다음을 정의하고 고정한 Turso·PostgreSQL 버전에서 시험한다: 다중 stream expected-version 검증과 충돌, 동시 commit의 직렬화 순서, commit과 함께 원자적으로 부여되는 유일하고 엄격히 증가하는 전역 ledger 위치(다중 stream batch 포함), 읽기 snapshot, idempotency(응답 유실 후 재시도, 같은 key·다른 payload, 동시 중복 제출), batch 각 단계의 장애 주입 시 부분 commit 없음, 삭제, 쓰기 후 읽기. `BlobStorePort` suite는 메모리·로컬 파일·S3 구현에서 같은 바이트·digest 벡터로 쓰기 후 읽기, 없는 key, 삭제, digest 불일치 거부를 시험하고, 첨부 수명 suite는 최종 commit과 정리 작업의 경합, 다른 key로 올린 같은 파일의 재시도, 각 단계의 crash 복구를 시험한다. 이벤트 순서의 유일한 기준은 ledger 위치이며 `recorded_at`이 아니다. 같은 동시 이력에서 두 adapter는 같은 순서·충돌·snapshot 결과를 내야 하며 CI는 두 backend 모두에서 suite를 실행한다. DB 고유 기능(RLS, LISTEN/NOTIFY, 확장)은 adapter 내부 최적화로만 쓰고 제품 의미나 권한 판정을 대신하지 않는다.

### AD-13 — 서버 권위와 클라이언트 상태 [ADOPTED]

- **Binds:** `web`, `wire`, `server`, EXPERIENCE의 Error/Offline/Stale·보기 모드 계약
- **Prevents:** 낙관적 클라이언트와 서버가 다른 현재 상태를 확정하는 분기, 기기·보기 모드가 권한을 바꾸는 분기
- **Rule:** 클라이언트 상태는 projection이며 서버가 권위를 가진다. 쓰기·동의·게시는 서버 commit 확인 전에 완료로 표시하지 않는다. 재연결 시 권한과 버전부터 다시 확인한다. 보호된 상세 내용을 기기에 영속 캐시하지 않는다. 간단보기는 읽기 전용이며 보기 모드·기기·화면 크기는 권한이나 맥락 버전을 바꾸지 않는다. `wire` DTO에는 AD-8을 통과한 내용만 담는다.

### AD-14 — 외부 전달 [ADOPTED]

- **Binds:** FR-26–FR-28
- **Prevents:** 전달물이 초안을 합의로, 조건을 사실로 출력하는 분기. 전달이 쓰기 권한이 되는 분기
- **Rule:** 외부 에이전트 전달과 산출물 생성은 파생물이며 AD-8 판정을 전달 시점에 적용한다. 전달 묶음은 목적, 사안, 맥락 버전, 합의 상태, 근거, 조건, 불확실성, 허용 범위를 담고 AD-6의 상태 구분을 유지한다. 전달 사실과 전달한 버전은 ledger 이벤트로 남는다. 전달은 제품 내용을 쓰거나 실행할 권한을 주지 않으며 이미 전달된 사본의 회수를 약속하지 않는다.

### AD-15 — 실시간 변경 알림 [ADOPTED]

- **Binds:** `server`, `web`, `wire`, FR-13, FR-17, FR-18, NFR-4, EXPERIENCE의 Stale/changed·Access denied·비동기 안내
- **Prevents:** 기능마다 다른 push 채널, push 메시지나 cursor로 보호 내용·활동이 새는 분기, 재연결이나 다른 프로세스의 commit에서 생기는 변경 누락, 알림과 조회 결과의 버전 불일치
- **Rule:** 서버→클라이언트 변경 알림은 `server`의 SSE endpoint 하나로 보낸다. 전달의 근거는 전역 ledger다: 각 연결은 서버 안에 단조 증가 cursor를 두고 `LedgerReaderPort`로 ledger를 순서대로 읽어 보내므로 `server`·`daemon`·`cli` 어느 프로세스의 commit도 빠지지 않는다. 같은 프로세스의 commit 뒤 신호는 읽기를 앞당기는 최적화일 뿐이며 DB 고유 알림 기능에 의존하지 않는다(AD-12). 재전송과 실시간 전달은 같은 순서의 읽기 loop를 쓰고, cursor는 해당 알림을 보낸 뒤에만 전진하며, 전달이 밀리거나 실패하면 연결을 끊어 재연결 재전송으로 복구한다. 알림은 받는 주체가 바뀐 기록과 그 변경 종류를 볼 수 있을 때만 AD-8 판정 후 보내며, 사안을 볼 수 있다는 것만으로 보내지 않는다. 클라이언트에 주는 SSE 이벤트 ID와 알림의 위치 값은 서버가 인증한 불투명 cursor token이며 전역 ledger 위치나 그 간격을 드러내지 않는다. 받는 주체의 권한이 줄면 기록·사안 ID나 변경 종류가 없는 권한 재확인 신호를 보내고, `web`은 보호된 화면 상태를 지운 뒤 일반 조회로 다시 받는다. 재연결 때도 같다. 알림을 받은 `web`은 그 cursor token을 최소 반영 위치로 붙여 일반 조회로 다시 읽고, 서버는 해당 read model이 그 위치까지 반영되지 않았으면 현재 결과 대신 반영 대기 결과를 돌려준다. 알림 형식은 `wire`의 버전 있는 `ChangeNotificationWire`와 `ChangeKind` 하나로 정하고 SSE event 이름도 하나로 둔다. 모르는 버전·종류를 받으면 `web`은 권한 재확인과 전체 다시 읽기를 한다. 알림 자체를 상태의 근거로 쓰지 않으며(AD-13), 쓰기는 SSE로 하지 않고 HTTP 명령(AD-2)으로만 한다. 양방향 채널은 동시 편집·접속 표시 요구가 생기면 새 AD로 정한다.

## Consistency Conventions

| Concern | Convention |
| --- | --- |
| Naming | `CONVENTIONS.md`의 Naming Lexicon과 Forbidden Verbs 절만 따른다: 이벤트 `NounVerbed`, port `NounVerbPort`(단일 목적은 `NounPort`), adapter `PrefixNoun`(`TursoLedger`, `PgLedger`), wire DTO `NounWire`, service `NounService`. 금지 동사 목록 유지. 그 문서의 나머지(의존 규칙, gate registry, command palette, 스타일)는 legacy 참고이며 이 spine과 UX 계약이 우선한다(D32) |
| ID | 모든 엔티티·이벤트 ID는 UUIDv7, 두 backend 모두 소문자 하이픈 표기 텍스트로 저장 |
| 시간 | UTC, 저장은 Unix epoch microseconds `i64`. 서버 시각은 `ClockPort`로만 얻는다 |
| 이벤트 payload | 하나의 canonical serde codec 출력 바이트를 그대로 저장하고 `schema_version`을 가진다. 저장된 바이트는 바꾸지 않는다. 각 이벤트 유형의 schema는 소유 모듈이 버전 관리하고, 읽는 쪽은 지원하는 모든 과거 버전을 결정적이고 부작용 없는 upcaster로 현재 표현으로 바꾼다. 호환되지 않는 변경은 upcaster와 replay fixture를 먼저 추가한 뒤에 새 버전을 쓴다. 지원하지 않는 버전은 실패로 닫는다. adapter는 조회용 보조 컬럼을 더할 수 있지만 canonical payload를 바꾸지 않는다 |
| Migration | backend별 `NNNN_name.sql` 순번. 두 backend의 migration은 같은 순번으로 같은 논리 스키마 변경을 담는다 |
| 오류 | `domain`은 모듈별 타입 오류, port는 공통 `PortError`(`Conflict`, `NotFound`, `Unavailable`, `Denied`) 계열로 mapping. HTTP 오류 envelope는 하나 |
| 로그·추적 | 로그·trace·오류 메시지·metric·provider telemetry에 원문, AI prompt, AI 출력 본문, embedding 원값, 비공개 검색 질의·결과, 보호된 캐시 내용, 접근 불가 근거의 제목을 넣지 않고 ID와 내용 없는 운영 메타데이터만 넣는다 |
| 사본·백업 | 서버 캐시, 로컬 Turso 파일, snapshot, 백업 등 모든 영속·복구 가능한 사본은 원본의 접근 경계와 보존·삭제 상태를 물려받는다. 복원 후에는 현재 권한·철회·삭제 상태를 다시 적용한 뒤에만 읽기를 제공한다. 그 기준은 백업과 따로 보관하는 복구용 기록이다(사용자 결정, 2026-11-12, D81). 복구용 기록은 내용 없이 typed 효과(종류, 대상·범위의 주체·수신자·자료·content version, 원인 이벤트 ID와 ledger 위치, 시각)만 담고 공유 철회·삭제뿐 아니라 구성원 제거와 참여 범위 축소 같은 모든 권한 축소를 포함하며 새 공개를 만들지 않는다. 철회·삭제의 정본 이벤트와 복구용 기록으로 내보낼 항목은 같은 AD-2 batch에 넣고(sharing·source·topic은 자기 정본 이벤트만 만들고 기록은 한 소유 모듈이 공통 schema의 투영으로 만든다), 외부 보관소의 내구 반영 위치와 복구에 필요한 cutoff를 따로 확인한다. 복구는 그 cutoff까지 연속성이 증명된 뒤에만 읽기를 연다. 기록이 없거나 손상됐거나 낡았거나 내보내지 않은 구간이 있으면, 파일이 존재하거나 끝까지 읽혔다는 사실만으로는 읽기를 열지 않는다. 복구기와 삭제 구현은 같은 codec과 replay fixture를 쓰고, 삭제 완료는 필요한 기록의 내구 반영까지 포함한다. 기록은 `domain`의 한 모듈이 소유하고(AD-3), 복원 절차 전용의 최소 권한과 무결성 보호를 두며, 그 삭제 전 상태를 되살릴 수 있는 모든 백업·복제본이 폐기될 때까지 유지한다. 보호된 실제 팀 자료를 덜 보호된 개발 사본에 넣지 않는다 |
| Secrets | secret은 코드·이미지·로그·저장소에 두지 않고 환경별 secret 저장소나 설정으로 주입한다 |
| 설정 | 자동화 한도, 입력 예산, 기본 공유값은 버전 있는 설정으로 관리하고 코드에 숫자를 박지 않는다 |
| Feature | crate feature는 kebab-case(`turso`, `pg`, `s3`, `test-kit`) |
| UI e2e | Playwright Test로 쓰고 TypeScript는 테스트 코드에만 쓴다. 시드는 버전 있는 CLI 시드 규약 하나(`/app/cli seed --fixture <파일> --json`, fixture schema와 사람·사안·content handle·결과 버전·최종 cursor token을 담는 JSON 결과)로만 하며 AD-2 경로를 거친다. 이 규약은 첫 기능 e2e 전에 정한다. 각 e2e 테스트는 자기 DB, 앱 인스턴스, 가짜 `ModelPort`·`ClockPort` 상태를 갖거나 셋을 한 test identity로 나눈다. 가짜 응답과 시계 조작은 테스트 전용 시나리오 설정 하나로 하고 테스트마다 초기화하며, 운영 composition root는 이 설정과 가짜 adapter를 켤 수 없다. 선택자는 역할과 접근 가능한 이름이 먼저이고 `data-component`는 보조다. sleep 대신 hydration 완료 표식과 화면에 반영된 cursor(AD-15)를 기다린다. 비공개 경계는 두 사용자의 브라우저 context로 DOM·접근성 트리·페이지 제목에서 확인한다. CI는 compose `e2e` profile로 돌린다. 표면 이동과 폼 열기는 `e2e/support.ts`의 공용 helper로만 하고 스펙 파일에 복사하지 않는다. 테스트는 영어 로케일로 고정한다. 화면을 바꾸는 스토리는 경험 단언(주요 행동의 가시성과 대비, 터치 목표 크기, 카탈로그 밖 문구 없음)을 포함한다 |
| UI 문구·로케일 | 사용자 문구는 `web`의 문구 카탈로그 한 곳에서 온다. 로케일은 한국어와 영어다. 기본 로케일은 영어이고, 한국어 기본 전환과 읽기 모델의 사용자 문장 코드 전달은 이월했다(사용자 결정, 2026-11-22; epic-locale-completion은 거절·오류의 코드 전달만 맡는다). 접근성 이름·페이지 제목·알림 문구도 카탈로그를 쓰며 AD-8 판정은 로케일과 무관하게 적용한다. 서버가 돌려주는 거절·오류와 읽기 모델의 사용자 문장은 `wire`의 하나의 버전 있는 메시지 코드와 typed 인자로 전달하고(application의 의미 오류·사유는 delivery에서 한 번 mapping하며 application이 wire에 의존하지 않는다), 문장은 `web`이 그 코드로 카탈로그에서 고른다. 번역할 제품 문구와 그대로 보일 인가된 사용자 내용 인자를 구별하고, 모르는 코드는 원문 문자열 fallback 없이 일반 오류로 닫는다. 로케일은 권한·내용·맥락 버전을 바꾸지 않는다. 모델에는 화면 로케일의 언어로 답하라는 지시만 더하고, 구성원이 다른 언어를 요청하면 그 요청을 따르며, 인용한 자료 원문은 번역하지 않는다(사용자 결정, 2026-11-12). 응답 언어는 최초 실행 때 정규화해 루트 요청의 실행 메타데이터로 고정하고 내부 호출이 상속하며, 같은 논리 명령의 재전송에서는 현재 쿠키가 이를 바꾸지 않는다(요청의 canonical digest에 넣지 않는다). `ContextAssembler`만 이 메타데이터를 제품 지시로 바꾸고 카탈로그 문장이나 번역된 read model을 근거 입력으로 쓰지 않는다 |
| 진행 상태 | AI 작업과 connector 가져오기의 진행 상태는 그 작업을 시작한 HTTP 요청의 응답 스트림으로만 보낸다(사용자 결정, 2026-11-12). 응답은 서버가 실제로 지난 단계의 닫힌 코드와 경과를 차례로 보내고 마지막에 결과를 보낸다. 진행 신호는 ledger에 쓰지 않고 AD-15의 SSE 채널로 보내지 않으며 요청자 밖으로 나가지 않는다. 신호에 내용·문장·기록 식별자를 넣지 않고 단계 문구는 `web`이 카탈로그에서 고른다(AD-8). AD-8의 판정은 최종 결과뿐 아니라 각 진행 프레임에 적용한다: 대상·작업의 최초 인가 전에는 보호 대상에 종속된 단계를 보내지 않고, 대상이 없거나 범위 밖이면 존재를 드러내지 않는 같은 거절만 보내며, 실행 중 권한이 줄면 추가 단계를 멈추고 식별자 없는 일반 거절만 보낸다. 단계는 요청자가 볼 수 있는 작업의 거친 단계로 제한하고 경과는 고정된 단위로만 보내며, 거부된 후보별 단계·반복·대기 이유를 드러내지 않는다. 진행 표시는 완료나 성공을 뜻하지 않으며 실패·시간 초과·한도 소진은 진행과 구분해 알린다(AD-13). 작업은 응답 소비와 독립된 서버 소유 실행이며 진행 수신자가 사라져도 commit 경로를 취소하지 않는다. 프레임 형식은 `wire`의 하나의 버전 있는 union이다: `Progress`(작업 종류와 닫힌 단계 코드, 경과의 단위·기준점·단조성이 고정된 값)와 정확히 한 번의 `Completed`(작업별 결과 또는 공통 오류 envelope의 코드). 단계 registry와 의미는 한 곳이 소유하고 connector 가져오기는 이를 확장할 뿐 별도의 숫자 의미나 시계를 만들지 않으며, 모르는 버전·단계는 일반 진행으로 처리한다. 성공한 `Completed`는 commit 확인과 필요한 조회 cursor를 담는다. `Completed`가 없는 끊김은 결과 불명이며 화면은 일반 조회로 결과를 읽고 같은 명령의 중복을 기존 명령 계약(idempotency)으로 막는다 |
| 컨테이너 | 앱은 다단계 Dockerfile로 만든 이미지 하나이며 `/app/server`(웹 포함), `/app/daemon`, `/app/cli` 실행 파일을 둔다. ENTRYPOINT는 두지 않고 기본 CMD는 `/app/server`이며, compose와 docker run은 절대 경로 실행 파일과 그 인자로 바꾼다. DB·객체 저장소 endpoint 등 설정은 환경 변수 한 곳에서 읽는다. Docker Compose가 앱과 PostgreSQL을 띄우고, 객체 저장소는 사용자 네트워크의 RustFS endpoint를 설정으로 주입한다. secret은 커밋하지 않는 env 파일이나 compose secret으로 넣는다 |
| 인증 | 데모의 로컬 계정은 관리자 CLI로만 만들고 재설정한다. 비밀번호는 계정별 salt의 Argon2id로 저장한다. 서버가 발급하는 세션은 HttpOnly·SameSite=Strict 쿠키이며 만료와 서버 측 폐기가 있고, HTTPS로 제공하면 Secure를 붙인다. 쿠키로 인증하는 쓰기에는 CSRF 방어를 둔다. 비밀번호와 세션 값은 로그에 남기지 않으며 요청 주체는 서버 세션에서만 얻는다(AD-8). 사설망 HTTP 데모(D62)에서는 Secure를 쓸 수 없어 비밀번호와 세션이 평문으로 오가므로 데모 계정 비밀번호는 데모 전용이다 |

## Stack

| Name | Version |
| --- | --- |
| Rust | 1.99.0 |
| Tokio | 1.52.3 (`Cargo.lock`) |
| Axum | 0.8.9 |
| Turso (`turso` crate, 개발 backend) | 0.8.3 |
| SQLx (PostgreSQL adapter) | 0.9.0 |
| PostgreSQL (운영 backend) | 18.6 |
| Dioxus (`web`, fullstack) | 0.7.9 (`Cargo.lock`; `dx` CLI는 0.7.10이라 호환 경고가 난다) |
| object_store (`BlobStorePort` S3 adapter) | 0.14.2 |
| RustFS (첨부 suite·e2e) | 1.0.4 |
| Playwright Test (UI e2e) | 1.64.1 |
| OpenAI 모델 (데모 `ModelPort`) | gpt-6-luna |
| OpenTelemetry (`opentelemetry`, `opentelemetry_sdk`, `opentelemetry-otlp` http-proto, `opentelemetry-appender-tracing`, `opentelemetry-prometheus`; server `otel` feature) | 0.33.1 |
| tracing-opentelemetry / tracing-subscriber / prometheus | 0.34.0 / 0.3.23 / 0.14.0 |
| Grafana LGTM (`grafana/otel-lgtm`, compose `observability` 프로필) | 0.38.0 |

## Structural Seed

```text
crates/
  kernel/        # ID, 시간, 버전, ledger 위치 primitive
  domain/        # 모듈별 decide/evolve, 권한 정책 함수 (순수)
  application/   # use case, port trait, AccessService, ContextAssembler, 퍼실리테이션 조정; test-kit = port conformance suite와 메모리 fake
  adapters/      # feature별 port 구현: turso, pg, s3(object_store), 모델·검색·인증 provider
  wire/          # client↔server DTO
  server/        # Axum HTTP, composition root
  web/           # UI (Dioxus 0.7 fullstack, server feature)
  daemon/        # projection 재생성, 미참조 blob 정리 등 백그라운드 composition root
  cli/           # 운영 composition root (계정 생성, 시드)
xtask/           # 의존 방향·conformance 실행 gate
e2e/             # Playwright Test (TypeScript)
Dockerfile       # 앱 이미지 하나: server · daemon · cli
docker-compose.yml  # 앱, PostgreSQL, e2e profile
```

```mermaid
flowchart LR
    B["브라우저 클라이언트"] -->|HTTP 명령·조회| S
    S -->|SSE 알림 AD-15| B
    subgraph Dev["개발"]
        SD["ideapot-server 단일 프로세스"] --> T[("Turso 로컬 파일 DB")]
    end
    subgraph Prod["운영"]
        S["ideapot-server 단일 서비스"] --> P[("PostgreSQL 18")]
    end
    S -.->|ModelPort| MP["모델 provider"]
    S -.->|RetrievalPort| RP["검색·graph·memory provider"]
    S -.->|IdentityPort| IP["인증 provider"]
    S -.->|BlobStorePort S3| OS[("RustFS (사용자 네트워크)")]
```

```mermaid
flowchart LR
    CMD["명령"] --> H["application handler"]
    H --> D["domain::decide"]
    D --> C["CommitPort: 이벤트 + 원문 batch"]
    C --> L[("ledger")]
    C --> CS[("원문·AI 출력 저장소")]
    L --> PJ["projection·인덱스·graph"]
    CS --> PJ
    Q["조회·검색·조립·전달"] --> A["AccessService"]
    A --> PJ
    A --> CS
    H -->|commit 전 업로드| BS[("첨부 blob 저장소")]
    A --> BS
    C --> N["SSE 알림 AD-15"]
```

## Capability → Architecture Map

| Capability / Area | Lives in (소유 domain 모듈) | Governed by |
| --- | --- | --- |
| FR-1 목적·참여 범위, FR-20 합의 참여 범위 | `topic` | AD-2, AD-3, AD-6, AD-8 |
| FR-2, FR-3 입력·출처·변경 | `source` + `ContentStorePort`, `BlobStorePort` | AD-4, AD-7, AD-12 |
| FR-4–FR-7 주장·검증·조건부 가정 | `claim` | AD-5, AD-6, AD-7 |
| FR-8–FR-10, FR-19 퍼실리테이션·질문·한도 | `facilitation` + `ContextAssembler`(개인 AI 세션·한도·자동 진행 stream의 소유자는 코드의 `ai_session` 모듈 하나) | AD-9, AD-10 |
| FR-11, FR-13 이해 정렬·재정렬 | `alignment` | AD-6 |
| FR-12 입장과 계보 | `stance` | AD-6, AD-7 |
| FR-14–FR-16 공유·기본값·파생 경계 | `sharing` + `AccessService` | AD-4, AD-8 |
| FR-17, FR-18 핵심 맥락·알림 | projection + `notification` | AD-5, AD-8, AD-9, AD-15 |
| FR-21–FR-23 합의·공식 내용·재논의 | `agreement` | AD-6 |
| FR-24 부분 실행 | `execution` | AD-6 |
| FR-25 고객 중계·수용 | `client_relay` | AD-6, AD-7 |
| FR-26, FR-27 산출물 | `artifact` | AD-5, AD-14 |
| FR-28 외부 전달 | `delivery` | AD-8, AD-14 |
| FR-29 개념·의미·관계 | `concept` | AD-3, AD-7 |
| NFR-1 접근 경계 | `AccessService` | AD-8, AD-11, AD-13 |
| NFR-5 감사·재현 | ledger | AD-4, AD-7, AD-10 |
| NFR-6 유한 자동화 | `facilitation`(`ai_session` 모듈이 한도 정본) | AD-2, AD-10 |
| 검색 인덱스·embedding | `retrieval` (projection 소유) + `RetrievalPort` | AD-5, AD-8, AD-11 |

교차 모듈 반응(AD-3): 원인 모듈은 자기 stream에 사실을 남기고, 반응은 소유 모듈이 자기 stream에 발행한다.

| 원인 사실 (원인 모듈) | 반응 (반응을 발행하는 소유 모듈) |
| --- | --- |
| 입력 수정·추가·철회·접근 상실 (`source`) | 의존 주장 재검토 표시 (`claim`), 영향 이해 정렬 무효화 (`alignment`), 영향 합의·공식 내용 재검토 (`agreement`), 의존 산출물 재검토 (`artifact`), 의존 파생물 stale 표시 (각 projection·인덱스 소유 모듈) |
| 주장·조건부 가정·if 전제 변경 (`claim`) | 의존 합의 재검토 (`agreement`), 영향 이해 정렬 무효화 (`alignment`) |
| 공유·철회·기본값 변경 (`sharing`) | 파생물 공개 범위 재계산 (각 projection·인덱스 소유 모듈), 영향 AI 출력의 새 사용 차단·재검토 (`facilitation`) |
| 개념 정정 (`concept`) | 관련 주장·판단 재검토 표시 (`claim`, `agreement`) |
| 합의 재논의·이의 (`agreement`) | 영향 실행 판단 요청과 되돌릴 수 없는 실행 정지 (`execution`), 영향 산출물 재검토 (`artifact`) |
| 고객 답변 (`client_relay`) | 영향 주장·합의 재검토 (`claim`, `agreement`) |
| 원문 삭제 (`source`) | 의존 파생물·인덱스 사용 중지와 제거 (각 projection·인덱스 소유 모듈), 영향 AI 출력 본문 처리 (`facilitation`) |

## Deferred

| 항목 | 지금 정하지 않는 이유와 재검토 시점 |
| --- | --- |
| 배포·운영 envelope | 컨테이너와 Docker Compose로 정했다(Consistency Conventions의 컨테이너 행). 데모는 사설망(192.168.x.x) Docker 호스트에서 HTTP로 제공한다(D62). 파일럿은 사설망을 유지하고 내부 CA 인증서로 HTTPS를 제공하며 compose reverse proxy에서 TLS를 끝낸다. proxy 제품과 버전, 내부 CA의 신뢰 배포·갱신, upstream 직접 노출 차단, 파일럿 `COOKIE_SECURE=true`, 응답 buffering·cache·압축·flush·idle timeout 정책(진행 응답과 AD-15 알림이 점진 전달돼야 한다)은 epic-pilot-readiness 13.2가 정하고 실제 TLS 경유 연결에서 최종 결과 전에 진행 단계를 받는 것을 수용 조건으로 확인한다. 운영은 단일 호스트 최소 운영이다: 환경은 데모와 파일럿, 이미지 tag 고정과 수동 승격, 이전 tag로 롤백(롤백 전에 이전 바이너리가 현재 DB 스키마와 payload를 읽고 쓸 수 있는지 확인하고 불가능하면 읽기·쓰기를 열지 않는다, 13.11 수용 조건), PostgreSQL 덤프와 blob 사본, 파일럿 전 복구 연습 1회, 책임자는 사용자, 관측은 OTel 스택과 헬스 체크, span 속성 거부 processor, secret 회전은 파일 교체다(사용자 결정, 2026-11-12, D81). 백업 주기·보존 기간과 alert 기준 값은 epic-pilot-readiness 13.11·13.3이 실제 환경에서 정한다. hosted CI는 GitHub 비공개 저장소와 GitHub Actions다(D81). 사본·백업·Secrets 규칙은 지금부터 적용한다. 소유 epic은 epic-pilot-readiness다(2026-11-12) |
| provider 데이터 처리 승인 | 데모의 데이터 처리 결정(D60): provider OpenAI, 모델 `gpt-6-luna`, 목적은 데모, 승인자는 사용자, 적용 범위는 커밋된 데모 fixture(합성·공개 자료, 실제 팀 내용과 개인 식별 정보 제외)로 만든 데모 공간 하나다. 처리 설정은 응답 저장 끔(`store: false`)과 OpenAI 호스팅 도구(web search, file search, code interpreter 등) 미사용이다. OpenAI 문서(developers.openai.com/api/docs/guides/your-data, 2026-11-12 확인)는 API 데이터를 기본적으로 학습에 쓰지 않고 abuse monitoring 로그를 기본 최대 30일 보관한다고 적되, 법이 더 긴 보존을 요구하거나 서비스나 제3자를 해악에서 보호하는 데 합리적으로 필요하면 더 길 수 있다는 예외를 둔다. `store: false`는 이 로그를 배제하지 않으며 Zero Data Retention은 사전 승인이 필요해 쓰지 않는다. 실제 팀 자료의 승인 주체는 운영자(사용자)이고 사안별로 승인한다. 최소 기준은 학습 미사용, 응답 저장 끔과 호스팅 도구 미사용, abuse 로그 기본 최대 30일과 그 예외의 수용(운영자가 승인 때 기록하며 수용하지 않으면 그 자료는 보내지 않는다), 하위 처리자 목록을 승인 전에 확인하고 기록하는 것이다. 새 승인은 이전 허용 범위를 대체하고 이전 승인은 이력으로 남는다. connector 자료는 파일럿에서 AI 맥락에 넣지 않는다(사용자 결정, 2026-11-12, D82) |
| 원문 삭제 후 파생 본문 처리와 감사 참조 보존 | AD-4가 의존 사본의 사용 중지와 미완료 표시를 고정한다. 원문을 삭제하면 그 원문에서 나온 파생 본문도 실제로 지우고 감사 이벤트에는 내용 없이 ID만 남긴다(사용자 결정, 2026-11-12, D82). 구현은 epic-audit-and-deletion이며 그 전에는 원문 삭제로 파생물까지 지웠다고 주장하지 않는다 |
| 모델·검색·graph·memory·인증 provider 선택 | 데모는 OpenAI `gpt-6-luna`(D60)와 테스트용 가짜 `ModelPort`를 쓰고 검색·embedding·graph·memory provider를 두지 않는다(`ContextAssembler`가 사안 범위 projection을 직접 조회). 인증은 관리자 CLI로 만드는 로컬 계정 `IdentityPort` adapter다. OIDC와 검색 provider는 파일럿에 두지 않고 파일럿 뒤에 다시 본다(사용자 결정, 2026-11-12, D82) |
| 원문 보존·실삭제 정책 (OQ-7) | AD-4가 삭제를 가능하게 한다. 정책은 요청 삭제다: 삭제를 요청할 때까지 보존하고, 외부로 나간 사본의 회수와 자동 갱신 통지를 약속하지 않으며 전달 기록에 표시한다(사용자 결정, 2026-11-12, D82) |
| 개념 온톨로지의 표현·엄밀성·외부 교환 형식 (OQ-6) | 개념·관계·해석의 변경도 상태 변경이므로 AD-2·AD-4에 따라 `concept` 모듈의 ledger 이벤트로 기록한다. 표현 형식·엄밀성·교환 형식은 정하지 않았으며 첫 FR-28/FR-29 스토리 전에 결정한다 |
| 자동화 한도 값, 입력 예산, 처리 시간·자료 크기 (OQ-4, OQ-5) | 버전 있는 설정으로 둔다. 데모 값은 개인 AI 세션당 10이며 구성원 질문·자동 질문·자기 질문·하위 호출이 모두 차감하고(사용자 결정, 2026-11-12; D61의 구성원 질문 미차감을 대체), 재개는 관리자 CLI의 새 한도 설정 뒤 세션 소유자의 명시 재개다(D61). 파일럿 실사용 값과 입력 예산·처리 시간·자료 크기는 실제 자료로 정한다 |
| ledger 변조 탐지(hash chain) | stream별 체인과 저장 payload·체인 링크를 검증하는 projection rebuild는 구현됐다(epic 2 entries 2, 7, 10); 세 backend는 공유 canonical/hash 규약을 쓴다. 기존 ID 이전 시 봉투와 체인을 재계산했다는 사실은 이전 전 기록의 진위를 소급 보장하지 않는다. DB 밖에 남기는 서명된 checkpoint와 운영 보관·검증 정책은 아직 미정이며 별도 작업이다 |
| 서비스 분리 | 단일 서비스를 유지한다. 측정된 부하나 격리 요구가 생기면 AD-1 경계로 분리를 재검토한다 |
| Turso adapter 착수 — 구현 완료 | epic 2에서 Turso 0.8.3의 Commit/Ledger/Content/Projection 계약과 메모리·PostgreSQL 18.6·Turso conformance 비교를 구현했다. 개발 runtime과 native/Compose 데모 e2e도 통과한다. 서버·CLI 공유 파일 실행은 명시적 실험 multiprocess WAL과 process-shared 명령 guard를 쓰는 개발 전용 경계다. CI job은 구성·로컬 검증됐으나 이 checkout에서 hosted CI 실행은 관찰하지 않았다 |
| RustFS adapter 착수 — suite·e2e 적용 | 에픽 3 엔트리 4에서 `object_store` 0.14.2 기반 S3 `BlobStorePort`를 붙였다. 시작 시 bucket versioning·object lock·기본 retention을 서명 요청으로 읽어 켜져 있거나 읽을 수 없으면 시작을 거부한다. `BlobStorePort`·첨부 수명 suite(CI conformance job)와 PG·Turso compose e2e 프로필은 tag·digest로 고정한 로컬 RustFS 1.0.4를 쓴다. 기본 `app`·`daemon` 프로필은 로컬 파일 blob을 유지한다. 호스트 k3d-dev의 공유 RustFS 1.0.4(같은 tag·digest, 네임스페이스 `object-storage`, devcontainer에서 `http://k3d-dev-server-0:31920`, path-style HTTP)에 IdeaPot 전용 bucket `ideapot-attachments`와 그 bucket에만 권한이 있는 key를 두었다(DF-8, 2026-11-13 확인). 이 인스턴스의 볼륨은 백업되지 않으며, 파일럿 배포의 endpoint 기록과 백업 여부는 13.2·13.11이 이어받는다 (사용자 결정, 2026-10-28, 2026-11-12) |
| 초기 기본 공유 설정 관리자 배정 (OQ-1) | AD-8은 기본값 이벤트만 고정한다. 관리자는 CLI로 지정하며 OQ-1은 실제 팀 온보딩만 막는다. 제품 오너를 자동 관리자로 두지 않는다 (사용자 결정, 2026-10-28). 파일럿 관리자는 운영자(사용자)다 (사용자 결정, 2026-11-12, D82) |
| 사안별 검증·이해 충분성 기준 (OQ-9) | AD-6이 보류 규칙을 고정한다. 기준은 사용자와 관련 전문가가 해당 사안의 검증·이해 정렬을 시작할 때 정한다 |
