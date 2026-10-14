---
title: "기술 연구: IdeaPot 맥락 조립"
type: technical
topic: IdeaPot Context Assembly
decision: "사용자별 대화와 퍼실리테이터 분석의 맥락 조립 경계·기성 솔루션·제품 소유 책임을 비교한다."
source: native-web-research
status: complete
preset: standard
validation: normal
created: 2026-10-13
updated: 2026-10-13
verified_claims: 4
unverified_claims: 22
claims_total: 26
---

# 기술 연구: IdeaPot 맥락 조립

## 1. 결론과 결정 범위

**권고 — 아직 미채택:** IdeaPot이 요청별 맥락 조립 정책을 소유하고, 기성 솔루션은 저장·검색·압축·에이전트 실행의 역할에 맞춰 연결한다. 사용자 대화와 퍼실리테이터 분석은 같은 원본 체계를 참조하되 목적·수신자·현재 권한에 따라 다른 호출용 맥락을 만든다. 이는 PRD 제약과 기술 근거를 결합한 **[INFERENCE] 설계 제안**이며 공급자 기능 보장이 아니다.

- **공통 확장 지점이 있다.** ADK의 working context와 Microsoft의 Context Provider는 저장된 상태와 매 모델 호출 사이에서 맥락을 구성한다. 이 일반 패턴은 서로 다른 공급자의 문서로 확인했다. 개별 SDK 호환은 별개다. [1][2]
- **압축·검색·캐시는 다른 수단이다.** 이력 압축은 이전 턴을 줄이고, 장기 기억 검색은 세션 밖의 자료를 선택하며, prefix cache는 이미 제공한 동일 prefix를 재사용한다. 캐시만으로 입력 자료를 줄이지는 않는다. [3][4][6][9][24][25]
- **기억 서비스가 제품의 공유·동의 규칙을 대신한다는 근거는 없다.** 조회한 문서는 scope/filter, 저장·검색·삭제를 설명한다. 현재 사용자 인가, 개인 파생 맥락의 공유, 조건·이견·명시적 동의, 철회 전파를 IdeaPot 요구대로 보장하는지는 확인되지 않았다. 기능 부재를 단정하는 것은 아니다. [1][8][12][14][15][20][23]

**가장 큰 한계:** 현재 IdeaPot의 대화량·모델·배포·데이터 처리 조건이 미정이고, 모델 기반 검색·요약 품질이나 운영비를 실측하지 않았다. 따라서 최저비용 공급자, 절감률, 전체 이력과 동등한 이해를 주장하지 않는다. 이번 결과로 언어·정본 저장소·provider·전체 아키텍처 패러다임을 선택하지 않는다.

## 2. 조사 범위와 신뢰도

U40의 직접 실행 승인에 따라 조립 전략, 기성 구현, 비용·효과를 병렬 조사하고 세 차원을 fresh-context로 확인했다. 프로젝트 [brief](brief.md)는 질문·평가 제약에만 사용했다. 외부 기술 사실의 근거는 [digests](digests/)와 [verification](verification/)의 실제 조회 자료다. 독립 publisher라도 같은 벤더 저자가 쓴 자료는 독립 확인으로 세지 않았다.

`recon_kit.py tally` 결과: **26개 claim 중 verified 4, unverified 22**. verified는 일반 패턴 3개와 아래의 제한된 SDK 실행 관찰 1개다. 나머지는 벤더 선언·원논문 보고 등 독립 검증이 끝나지 않은 claim이다. 설계 제안과 평가 설계는 이 실증 claim 집계에 넣지 않았다. 원 digest의 high 표기는 독립 확인 전까지 최종 평가에서 medium으로 정규화했다. [집계](evidence/claim-tally.json) · [claim/source 연결](evidence/claim-manifest.json)

버전·라이선스 표기는 채택 또는 법률/호환 검증이 아니다. SDK smoke는 `langgraph-checkpoint==4.3.0`만 고정했다. Graphiti latest API에서는 `v0.30.2`, 게시일 `2026-09-08`을 관찰했다. Mem0·Graphiti 저장소는 Apache-2.0, 실행한 checkpoint 패키지는 MIT를 표기한다. 다른 현행 SDK 버전·관리형 약관·Letta 현행 라이선스는 채택 전에 확인해야 한다. [11][17][18][19][22]

## 3. 조립 전략: 호출용 맥락은 원본 전체의 복사가 아니다

프레임워크 문서는 요청별 조립 확장 지점, 한 대화의 이력 관리, 세션 간 기억을 구분한다. namespace와 conversation ID는 조회 범위를 표현할 수 있지만, 앱에서 인가한 주체·수신자와 연결해야 한다. Microsoft는 공유 API key를 쓰는 다중 사용자 호스트가 conversation ID를 서버에 보관하고 실제 사용자/tenant를 확인하라고 경고한다. [1][3][4][6][8]

**[INFERENCE] 경계 제안 — AD 미채택:**

```mermaid
flowchart LR
    R["호출 요청"] --> P["현재 권한으로 조회 범위 결정"]
    P --> F["범위 제한 조회"]
    S["원문·공유 정본"] --> F
    I["Memory/RAG/graph 인덱스"] --> F
    F --> V["출처·버전·철회 재확인"]
    V --> U["사용자 대화 조립 정책"]
    V --> A["퍼실리테이터 분석 조립 정책"]
    U --> B["관점 포괄성·입력 예산 확인"]
    A --> B
    B --> C["호출용 맥락"] --> M["모델 호출"]
```

| 정책 | 우선 담을 자료 | 피할 실패 |
|---|---|---|
| 사용자 대화 | 현재 질문, 필요한 최근 원문 턴, 해당 수신자에게 허용된 관련 개인/공유 맥락, 근거 원문 | 타인의 사적 맥락 혼입; 과거 요약을 최신 사실로 취급 |
| 퍼실리테이터 분석 | 분석 대상 쟁점의 현재 공유 구조, 접근 허용된 관점·조건·불확실성·미해결 사항과 각 근거 | 직함만으로 모든 사적 원문 조회; 관련성 순위가 낮다는 이유로 필요한 이견 제거 |

제안된 직접 소유 책임은 다음과 같다. 프레임워크가 자동 제공한다는 주장이 아니다.

- **정본과 파생 인덱스의 구분:** 원문·명시적 공유·확인/동의 상태의 소유자와 버전을 보존한다. 모델 추출/요약·embedding·graph fact는 재생성 가능한 파생물이며 확정 상태를 바꾸지 않는다.
- **조회 전/조립 직전의 권한 검증:** 외부 입력이나 모델이 정한 `user_id`/namespace/filter를 인가로 믿지 않는다. 인가된 범위를 조회에 바인딩하고 실제 근거를 해석·사용하기 전에 현재 접근 가능성·출처 버전을 확인한다. [1][8][12][13]
- **누락을 드러내는 예산 정책:** 관련성 검색과 분석에 필요한 관점 포괄성을 분리한다. 필요한 이견·조건이 입력 예산 안에 안 들어가면 범위를 나눠 읽거나 부족함을 표시한다. 충분한 전체 분석처럼 답하지 않는다. 수치 상한은 미정이다.
- **파생물과 캐시의 철회:** 출처·권한·버전 변경을 관련 인덱스/요약/캐시의 신규 사용에 반영한다. 공유 철회와 source delete를 동일시하지 않으며 이미 외부로 복사된 자료의 회수를 약속하지 않는다. [14][23]
- **조립 설명 가능성:** 포함한 근거·버전·권한 기준과 누락/제외 이유를 추적한다. 이해, 입장, 명시적 동의, 합의, 실행, 고객 수용을 하나의 memory score로 합치지 않는다.

## 4. 기성 솔루션: 같은 층의 제품끼리만 비교해야 한다

다음은 문서로 확인한 역할 비교다. **전반적으로 medium / 공급자 선언**이며 실제 품질·성능·인가·호환 보장이 아니다.

| 후보 | 확인한 역할 | 활용 방향과 남는 검증 |
|---|---|---|
| Microsoft Agent Framework | 호출 전 맥락 추가/호출 후 처리의 Context Provider, 세션·대화 관리 [1][8][9] | 하니스의 명시적 조립 seam 후보. 최신 SDK·언어별 지원·운영 형태를 정해야 하며 제품 scope 인가는 앱에 남음 |
| Google ADK | session events compaction, 별도 MemoryService, working context 처리 [2][3][4] | 이력 관리·장기 기억의 분리된 기반 후보. backend마다 ingest 기능·클라우드 의존성이 다름; 요약 품질·정정/철회는 별도 |
| LangGraph + LangMem | 저수준 stateful orchestration, thread-state/store 구분, namespace 기반 기억 관리·검색 도구 [5][6][7][10] | 조립 정책을 명시적으로 구성할 기반 후보. 제품 정책과 영속 backend는 직접 연결; 아래 smoke는 graph 실행/semantic memory 평가가 아님 |
| Mem0 OSS / Platform | user/agent/run scope와 metadata/semantic 검색, 관리형과 자체 운영 모드 [12][13][19] | 가벼운 기억 API 후보. Platform/OSS의 filter 문법 차이와 OSS metadata operator의 vector store별 지원 차이를 확인해야 함. Platform 삭제 요청은 문서상 비동기 큐잉 [14] |
| Graphiti | 자체 운영 temporal graph, episodes의 점진 갱신, 저장소·모델 연동 [16][17][18] | 변화하는 관계·시간 기반 맥락 후보. graph 운영과 모델 추출비가 추가됨. 조회 자료만으로 원문 인용·정본/동의 계약은 미확인 |
| Zep | Graphiti와 구별되는 관리형 context graph 서비스; 관리형 governance·source traceability 선언 [15] | 자체 운영 부담을 줄일 후보. 실제 플랜·데이터 처리 조건·현재 삭제/철회 범위·제품 인가 매핑을 확인해야 함 |
| Letta | 현행 Agent SDK의 agent-owned persistent memory와 stateful harness [20][21] | 에이전트 지속 상태까지 함께 검토할 후보. 별도 memory API가 없다는 뜻은 아님. retired V1 자료를 현행 API와 동일시하지 않음 [22] |

**인용·범위 보정:** LangGraph overview, Memory overview, LangMem tool 문서를 별도 출처로 분리했다. Zep의 source traceability 선언을 Graphiti의 검증된 보장으로 옮기지 않았다. Zep v2 삭제 문서는 episode 정보가 공유 node에 남을 수 있다고 설명하지만, 이 내용을 현행 v3의 동작으로 단정하지 않는다. [5][6][7][15][23]

## 5. 비용·효과: 토큰만 줄인 최적화는 불충분하다

**[INFERENCE] 평가용 비용 장부:** 최종 inference 외에 기억 추출/갱신, embedding, 조회/재순위화, 저장·운영, 평가/재처리를 함께 계량한다. 인용한 가격표는 이 중 일부 항목의 사례다. OpenAI는 모델 inference·embedding 단가를, Pinecone은 DB 저장/읽기/쓰기/egress·embedding/reranking·assistant 비용을 따로 공개한다. 추출/갱신과 평가/재처리는 내부 계량 항목이며 모든 공급자가 별도 청구한다는 뜻이 아니다. 실제 단가와 요청량을 곱하기 전에는 총액이나 절감률을 산정하지 않는다. [26][27][30]

Prefix caching은 같은 입력 prefix의 계산 재사용이다. 입력 자료를 선택·삭제하는 효과와 구별해야 한다. cache hit 조건·유효기간·라우팅·모델별 요금은 공급자마다 다르며, 이 조사에서 hit-rate·지연·절감액을 측정하지 않았다. [24][25]

LongMemEval은 정보추출, 다중 세션, 시간추론, 갱신, 기권을 나눠 평가한다. 논문은 해당 실험에서 세션 전체보다 대화 round 단위 저장이 나을 수 있지만, 개별 fact로 더 압축하면 세부 정보를 잃어 전체 성능을 해칠 수 있다고 보고한다. LoCoMo도 다중 연결·시간·근거 없는 질문 등의 대화 평가를 제공한다. 둘 다 **역사적 모델·데이터 조건의 원논문 보고**이며 독립 재현/현행 모델 효과를 확인하지 않았다. 전체 원문과 선택 기억 어느 쪽도 무조건 우월하다고 결론내리지 않는다. [28][29]

**미실행 평가 제안:** 같은 권한을 적용한 전체 이력 입력, 선택 맥락, 동일 입력의 prefix cache 조건을 비교한다. 비용·지연·cache hit뿐 아니라 근거 recall, 답의 정확성/기권, 다음 실패를 함께 본다.

1. 개인 원문·파생 내용·상태가 권한 없는 사용자/퍼실리테이터의 조회·응답·캐시로 새지 않음.
2. 명시 공유한 범위만 교차 분석에 포함하고 관점과 근거의 귀속을 유지함.
3. 조건부·소수·반대 관점이 검색/압축 뒤에도 필요한 분석 범위에 남음.
4. 공유 철회 뒤 새 조회·조립·응답·캐시 사용을 차단함; 외부 사본 회수는 별도 한계.
5. 최신 사실과 시점별 과거 버전을 구별하고 오래된 내용을 현재 사실로 승격하지 않음.
6. 근거가 없거나 전제가 틀린 질문에 기권하거나 확인 질문을 함.

메모리 능력 분해는 논문을 참고했지만, 위 제품 인가·철회·합의 사례를 해당 논문이 평가했다고 주장하지 않는다. 후보의 실제 구현에 적용할 평가 설계다. [28][29]

## 6. 실제 SDK smoke: 검색 범위는 인가 정책이 아니다

`uv run --no-project --with langgraph-checkpoint==4.3.0 python -c …`로 **실제 InMemoryStore**를 가상의 공개/사용자 A/사용자 B namespace에 대해 실행했다. exit `0`, 다섯 관찰 check `PASS`. 프로젝트 코드·manifest는 바꾸지 않았고 외부 모델·embedding·유료 API는 호출하지 않았다. [10][11] [프로토콜](evidence/sdk-smoke-protocol.json) · [명령/원 stdout/판정](evidence/sdk-smoke-observed.json)

| 실제 관찰 | 확인 범위 |
|---|---|
| A projection은 `a-private`, `core-v2`, `dissent-v1`만 반환 | 코드에서 지정한 범위와 active filter의 fixture 조회 |
| 공개 facilitator projection은 core/dissent만 반환, private marker 없음 | 공개 namespace만 읽은 fixture; 제품 인가 엔진은 미구현/미시험 |
| 더 넓은 prefix는 B의 사적 fixture도 반환 | 이 API의 namespace 선택 자체가 인가 정책은 아님; 취약점 판정 아님 |
| A 기록 삭제 뒤 새 scope 조회에는 해당 key 없음 | 해당 store의 신규 조회; 파생물·캐시·외부 사본 삭제는 미시험 |
| `limit=1`은 dissent fixture를 누락 | 검색 상한만으로 필요한 관점 포괄성을 보장하지 못하는 사례 |

InMemoryStore는 개발/시험용이다. 이 결과는 semantic retrieval, 실제 모델의 조건/이견 보존, 운영 영속성, 권한 철회 전파, 비용 효과, 생산 환경 보안을 입증하지 않는다. [10]

## 7. 교차 차원 통찰

아래 세 항목은 차원별 근거를 결합한 **[INFERENCE]**이며 IdeaPot 운영 실측이 아니다.

- **인가·출처 확인은 provider 선택이 아니라 조립 경계에 둬야 한다.** 조립 seam은 프레임워크 간 일반 패턴으로 확인됐다. 반면 기억 API의 scope/namespace는 조회 범위를 표현할 뿐이다. smoke에서도 넓은 prefix 조회가 다른 사용자의 사적 fixture를 반환했다. 따라서 provider를 바꿔도 같은 인가·출처 검증을 조립 직전에 적용해야 한다. [1][2][8][10][12]
- **토큰 예산은 비용 변수이면서 누락 위험이다.** 선택 기억은 입력을 줄이지만 추출·검색 비용과 정보손실 가능성을 더한다. LangGraph store는 `limit`을 넘는 결과를 overflow 신호 없이 자른다고 문서화하며, smoke에서도 `limit=1`이 dissent fixture를 누락했다. 예산 정책은 비용 절감과 관점 포괄성 확인을 함께 다뤄야 한다. [10][27][28]
- **캐시 효율과 철회는 같은 설계 축에서 충돌할 수 있다.** prefix cache는 동일 prefix를 재사용할 때 이득이 있다. 권한·공유 상태에 따라 바뀌는 자료를 안정 prefix에 넣으면 철회·권한 변경 시 해당 캐시의 신규 사용도 막아야 한다. 고정 지시처럼 권한과 무관한 자료와 권한 의존 자료를 분리하는 배치가 후보다. [2][24][25]

별도 red-team 단계는 계획상 실행하지 않았다. fresh-context 검증에서 나온 인용 범위 보정은 §4와 이 절에 반영했다.

## 8. 권고와 아키텍처에 전달할 것

**[INFERENCE] 권고 방향:** 조립 seam이 공개돼 있고 기억 backend 역할도 다양하므로, 제품 정책과 provider API를 분리하는 방향이 유리하다. 비용의 이동과 압축 손실 가능성 때문에 memory feature 목록만으로 provider를 고르지 않는다. 기술 근거는 일반 패턴 확인과 공급자 선언이며 IdeaPot 운영 실측이 아니다. [1][4][12][15][24][25][27][28]

| 제안 — 미채택 | 신뢰도·근거 | 후속 바인딩 |
|---|---|---|
| 제품 소유 요청별 ContextAssembler와 교체 가능한 provider 경계 | medium: 확인된 확장 패턴 + PRD 제약의 설계 추론 | architecture Coaching: 정본/파생물·인가·조립 책임의 AD 여부 결정 |
| 사용자 대화/퍼실리테이터 분석의 다른 조립 정책, 공통 인가·출처 계약 | medium: scope 메커니즘 + 제품 요구의 추론; 실제 의미 보존은 미시험 | architecture Coaching: 경계/의존 방향; 이후 계약 검증 |
| 초기 후보는 얇은 기억 API와 시간 관계 graph를 같은 권한 fixture로 비교 | medium: 역할 비교만 완료, 우열 미확인 | 스택·운영 선택 후 Mem0/LangMem 대 Graphiti/Zep의 필요한 실제 경로 평가 |
| cache·compaction·retrieval을 별도 비용/품질 항목으로 계량 | 일반 메커니즘 high, 제품 효과 미검증 | 구현 계량·사적 맥락/조건/이견/철회 평가 계약 |

하니스 전체를 바꾸는 Microsoft/ADK/LangGraph 또는 Letta 채택은 별도 선택이다. 이번 조사를 이유로 에이전트 런타임까지 함께 결정하지 않는다. [1][4][5][20][21]

## 9. 미해결 질문과 답을 얻을 조건

| 미해결 | 필요한 근거/결정 |
|---|---|
| 저장/검색 어댑터만 필요할지, 에이전트 실행 기반까지 채택할지 | Coaching에서 제품 소유 경계와 허용할 framework 종속성 결정 |
| 관리형 처리와 자체 운영 중 어느 조건이 가능한지 | 실제 배포·데이터 처리/보존·지역·운영 제약; 선택 플랜 약관/통제 확인 |
| provider의 의미검색·시간·출처/인용이 실제 질문을 충족하는지 | 같은 허용 데이터/질의의 retrieval + 실제 모델 응답 평가 |
| 원문/파생물·공유 철회·권한 변경·캐시의 일관성 | 선택 backend의 현재 API/완료 시점/파생 관계를 실제 시나리오로 검증 |
| 얼마의 맥락 예산·요약/embedding 갱신 주기가 적절한지 | 실제 workload의 토큰/호출/저장/지연·누락 계량; 수치 가정 없음 |
| 최신 SDK/라이선스/모델/backend 조합이 맞는지 | 채택 후보의 현재 버전 고정·라이선스/약관·호환 확인; 이번 primitive 실행을 일반화하지 않음 |

## 10. 출처

게시일 미표시는 조회일로 대체하지 않았다. 표의 confidence는 개별 자료의 선언/보고 수준이며 일반 패턴의 cross-publisher 확인이나 SDK 실행 증거와 별개다.

| 참조 | 지지하는 claim/관찰 | 발행자와 실제 URL | 게시/릴리스일 | 조회일 | confidence |
|---|---|---|---|---|---|
| [1] | 호출별 provider lifecycle·앱 scope 책임 | [Microsoft Learn](https://learn.microsoft.com/en-us/agent-framework/concepts/agents/conversations/context-providers) | 2026-09-09 | 2026-10-13 | 중간·원 게시자 선언 |
| [2] | compiled working context 패턴 | [Google Developers Blog](https://developers.googleblog.com/en/architecting-efficient-context-aware-multi-agent-framework-for-production) | 2025-12-04 | 2026-10-13 | 중간·원 게시자 선언 |
| [3] | 대화 이력 압축 설정 | [Google ADK documentation (canonical page observed: https://adk.dev/context/compaction/)](https://google.github.io/adk-docs/context/compaction) | 미표시 | 2026-10-13 | 중간·원 게시자 선언 |
| [4] | 장기 MemoryService의 역할 | [Google ADK documentation (canonical page observed: https://adk.dev/sessions/memory/)](https://google.github.io/adk-docs/sessions/memory/) | 미표시 | 2026-10-13 | 중간·원 게시자 선언 |
| [5] | 저수준 오케스트레이션 역할 | [LangChain documentation](https://docs.langchain.com/oss/python/langgraph/overview) | 미표시 | 2026-10-13 | 중간·원 게시자 선언 |
| [6] | thread state / cross-session store 구분 | [LangChain documentation](https://docs.langchain.com/oss/python/concepts/memory) | 미표시 | 2026-10-13 | 중간·원 게시자 선언 |
| [7] | LangMem namespace·관리/검색 도구 | [LangChain / LangMem documentation](https://langchain-ai.github.io/langmem/guides/memory_tools/) | 미표시 | 2026-10-13 | 중간·원 게시자 선언 |
| [8] | 서버의 conversation ID·사용자 확인 경고 | [Microsoft Learn](https://learn.microsoft.com/en-us/agent-framework/concepts/agents/conversations/) | 2026-05-28 | 2026-10-13 | 중간·원 게시자 선언 |
| [9] | 이력 compaction 역할 | [Microsoft Learn](https://learn.microsoft.com/en-us/agent-framework/concepts/agents/conversations/compaction) | 2026-09-08 | 2026-10-13 | 중간·원 게시자 선언 |
| [10] | store namespace-prefix·filter·limit·인메모리 범위 | [LangChain documentation](https://docs.langchain.com/oss/python/langgraph/stores.md) | 미표시 | 2026-10-13 | 중간·원 게시자 선언 |
| [11] | 실행 패키지 4.3.0·Python 조건·MIT 표기 | [PyPI / LangChain package metadata](https://pypi.org/pypi/langgraph-checkpoint/4.3.0/json) | 2026-10-12 | 2026-10-13 | 중간·원 게시자 선언 |
| [12] | Mem0 검색 scope와 Platform/OSS 구분 | [Mem0](https://docs.mem0.ai/core-concepts/memory-operations/search) | 미표시 | 2026-10-13 | 중간·원 게시자 선언 |
| [13] | OSS backend별 metadata filter 차이 | [Mem0](https://docs.mem0.ai/open-source/features/metadata-filtering) | 미표시 | 2026-10-13 | 중간·원 게시자 선언 |
| [14] | Mem0 Platform 비동기 삭제 선언 | [Mem0](https://docs.mem0.ai/api-reference/memory/delete-memories) | 미표시 | 2026-10-13 | 중간·원 게시자 선언 |
| [15] | Zep 관리형 / Graphiti OSS 구분 | [Zep](https://help.getzep.com/zep-vs-graphiti) | 미표시 | 2026-10-13 | 중간·원 게시자 선언 |
| [16] | Graphiti episode incremental update | [Zep / Graphiti](https://help.getzep.com/graphiti/getting-started/welcome) | 미표시 | 2026-10-13 | 중간·원 게시자 선언 |
| [17] | Graphiti 저장소 운영·라이선스 표기 | [GitHub / Graphiti](https://github.com/getzep/graphiti) | 미표시 | 2026-10-13 | 중간·원 게시자 선언 |
| [18] | Graphiti v0.30.2 최신 조회·게시일 | [GitHub / Graphiti release metadata](https://api.github.com/repos/getzep/graphiti/releases/latest) | 2026-09-08 | 2026-10-13 | 중간·원 게시자 선언 |
| [19] | Mem0 운영 모드·라이선스 표기 | [GitHub / Mem0](https://github.com/mem0ai/mem0) | 미표시 | 2026-10-13 | 중간·원 게시자 선언 |
| [20] | 현행 Letta agent-owned memory | [Letta](https://docs.letta.com/agent-sdk/memory) | 미표시 | 2026-10-13 | 중간·원 게시자 선언 |
| [21] | 현행 stateful harness 저장소 | [GitHub / Letta](https://github.com/letta-ai/letta-code) | 미표시 | 2026-10-13 | 중간·원 게시자 선언 |
| [22] | retired V1 저장소와 현행 코드 이동 | [GitHub / Letta](https://github.com/letta-ai/letta) | 미표시 | 2026-10-13 | 중간·원 게시자 선언 |
| [23] | Zep v2 source/derived deletion 한계 | [Zep](https://help.getzep.com/v2/deleting-data-from-the-graph) | 미표시 | 2026-10-13 | 중간·원 게시자 선언 |
| [24] | OpenAI prefix cache 메커니즘 | [OpenAI](https://developers.openai.com/api/docs/guides/prompt-caching) | 미표시 | 2026-10-13 | 중간·원 게시자 선언 |
| [25] | 다른 공급자의 prefix cache 메커니즘 | [Anthropic](https://platform.claude.com/docs/en/build-with-claude/prompt-caching) | 미표시 | 2026-10-13 | 중간·원 게시자 선언 |
| [26] | 모델 inference 가격의 비용 입력 | [OpenAI](https://developers.openai.com/api/docs/pricing) | 미표시 | 2026-10-13 | 중간·원 게시자 선언 |
| [27] | DB·embedding/rerank·assistant 별도 비용 사례 | [Pinecone](https://www.pinecone.io/pricing/) | 미표시 | 2026-10-13 | 중간·원 게시자 선언 |
| [28] | 역사적 LongMemEval 능력·압축 결과 | [arXiv (Di Wu et al.)](https://arxiv.org/html/2410.10813v2) | 2025-03-04 | 2026-10-13 | 중간·원논문 보고 |
| [29] | 역사적 LoCoMo 대화 평가 범주 | [arXiv (Maharana et al.)](https://arxiv.org/html/2402.17753v1) | 2024-02-27 | 2026-10-13 | 중간·원논문 보고 |
| [30] | 별도 embedding 가격표 존재 | [OpenAI](https://developers.openai.com/api/docs/models/text-embedding-3-small) | 미표시 | 2026-10-13 | 중간·원 게시자 선언 |

## 11. Staleness: 언제 무엇을 재확인할 것인가

[날짜 있는 claim 입력](evidence/staleness-claims.json)을 ledger/source 연결에서 추려 `recon_kit.py staleness`로 계산했다. 기술 pack의 version 1개월, ecosystem 6개월, AI landscape 3개월, patterns 24개월 기준을 사용했다. **게시일 미상 문서·가격·혼합 API claim은 계산하지 않았으며 기술 채택 직전에 다시 확인한다.** 날짜가 있는 일반 패턴을 특정 SDK API의 현행성으로 읽지 않는다. [계산 결과](evidence/staleness-result.json)

| 계산 대상 | 실제 게시/릴리스일 | class | 계산된 re-check | 상태 |
|---|---|---|---|---|
| PAT-SEAM: per-invocation context assembly 일반 패턴 | 2025-12-04 | patterns | 2027-12-04 | 계산 기준 내 |
| PAT-MEMORY: compaction / cross-session memory의 일반 구분 | 2026-09-08 | patterns | 2028-09-08 | 계산 기준 내 |
| COST-4: LongMemEval의 연구 조건 내 fact 압축 정보손실 보고 | 2025-03-04 | patterns | 2027-03-04 | 계산 기준 내 |
| COST-5: LoCoMo 역사적 대화-memory 평가 범주 | 2024-02-27 | patterns | 2026-02-27 | 기준 경과 |
| OBS-SDK: 실행한 langgraph-checkpoint 4.3.0 릴리스 | 2026-10-12 | version | 2026-11-12 | 계산 기준 내 |
| OBS-GRAPHITI-RELEASE: 조회한 v0.30.2 릴리스 선언 | 2026-09-08 | version | 2026-10-08 | 기준 경과 |

계산상 가장 이른 re-check는 **2026-02-27**, 경과한 항목은 **2개**다. LoCoMo는 역사적 평가 설계 자료로만 사용한다. Graphiti release age는 기준을 넘었으나 조회 당일 latest API는 위 태그를 반환했다. 어느 쪽도 현행 모델 성능/SDK 호환의 독립 증거는 아니다. 실행한 checkpoint 릴리스의 계산 기준일은 2026-11-12이며, 실제 채택은 그 전이라도 최신 버전·약관·조합을 확인한다.

후속은 현재 architecture Coaching에서 제품 소유 조립 경계를 선택하는 것이다. 연구 결과를 자동으로 AD 또는 정본으로 채택하지 않는다. [research-briefing.html](research-briefing.html)은 이 문서를 오프라인으로 보는 재생성 가능한 표현이며 별도 근거가 아니다. 외부 handoff와 제품 구현은 없다.
