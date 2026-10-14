# Assembly strategies — r1

조회일: 2026-10-13. 이 비교는 공개 문서가 설명하는 API/패턴의 범위이지 제품의 채택 결정이나 보안·품질 검증이 아니다. 문서의 기능 주장은 공급자 자체 설명이며 독립 검증은 별도 필요.

## 요약 비교

| 전략 / 후보 | 확인된 조립·확장 모델 | 이번 범위에서의 의미와 한계 |
|---|---|---|
| 요청별 작업 맥락 | 매 호출마다 원본 상태에서 작업별 working context를 구성하고 필요한 기록/기억만 선택·검색·투영. Google ADK 글은 session/events/memory/artifacts에서 작업 컨텍스트를 재계산하는 컴파일 뷰와 processor pipeline을 설명. | 사용자 응답과 퍼실리테이터 교차 분석은 수신자·목적·권한이 다르므로 독립된 조회/투영으로 봐야 한다. 이 분리는 설계 제안이지 자동 권한 보장 아님. |
| 최근 이력 trimming/compaction | 턴/토큰 경계 기반 요약과 최근 원문 보존. ADK `EventsCompactionConfig`는 토큰 threshold+raw event retention 또는 interval+overlap를 지원하며 지원 버전은 Python v1.16.0, Go v2.3.0, Java v0.2.0, TS v0.6.0, Kotlin v0.7.0으로 문서 표기. LangGraph는 메시지 관리(trim/delete/summarize)를 애플리케이션 state 관리 패턴으로 제시. | 한 대화 안의 과거 이력을 압축하는 비용/길이 관리다. 압축은 진실성·출처·이견·철회 권한을 보장하지 않으며 개인 간 공유 메커니즘과 다름. 모델 요약 호출이 비용 및 정보 손실 경로가 될 수 있음. |
| 장기 기억 검색 | ADK `MemoryService`는 세션/이벤트/직접 입력 ingest 및 검색 추상화; Python은 인메모리(휘발·키워드), Vertex Memory Bank(관리형·LLM 추출/통합), Vertex RAG(외부 RAG corpus)를 구별. LangGraph는 thread-state와 별도로 namespace/key 기반 store를 통해 세션 간 기억을 구성. LangMem은 store에 대한 관리/검색 tool을 제공. | 선별된 기록 검색은 전량 prompt 포함과 다르다. namespace, 저장/검색 API만으로 공유 승인·철회·근거 표기 등 의미적 정책이 생기는 것은 아님. |
| task/agent 격리와 전달 | ADK blog는 tool형 하위 에이전트에는 focused input을 주고, transfer에는 include_contents로 caller context 전달 범위를 조정하는 설계를 설명. Microsoft provider의 Python 호출 순서/사용자 정의 provider, LangGraph의 명시적 deterministic graph 흐름도 확장 지점. | 대화 에이전트에는 같은 사용자 세션 최근 이력이 유용할 수 있지만, 퍼실리테이터는 공유 허용 범위 내 다자별 근거를 질의별로 조립하고 비공유 원문은 제외해야 한다. 역할 이름이나 agent 분리는 그 자체로 권한 경계가 아니다. |
| Prefix/context cache | Google 글은 stable prefix(지시/정체성/장기 요약)와 variable suffix(최신 입력/도구 결과)를 구분하고 정적 지시로 cache-friendly ordering을 설명. | 이는 재사용 가능한 입력 prefix를 잘 유지하는 배열/캐시 전략이며 장기 기억 검색이나 오래된 이력 압축과 별개. 글에서 캐시 정책/API/효과 수치는 확인되지 않아 구현 세부나 절감량을 주장할 수 없다. |

## 6개 load-bearing 관찰

1. **컨텍스트 제공 seam은 원문 대화 저장소와 모델 prompt 사이의 per-invocation 조립 단계다.** ADK는 ordered flow processors, MS Agent Framework는 `AIContextProvider`/`ContextProvider`로 실행 전 맥락 제공 및 실행 후 상태 저장을 공개한다. Microsoft 문서상 Python에서는 `context_providers=`로 사용자 공급자를 붙이고 순서를 갖는 harness provider도 기술한다. 이 seam으로 provider를 연결하는 것은 가능하지만 호출자 인증, 구성원별 현재 권한 계산, 공유 승인 의미를 프레임워크가 보장한다고 문서가 말하지 않는다. (STR-1, STR-4)

2. **사용자 대화와 교차 관점 분석은 서로 다른 read projection이어야 한다.** 개인 대화는 한 thread의 대화 이력과 그 사용자에게 허용된 기억을 중심으로 한다. 분석은 명시된 과제와 현재 공유 권한으로 선택한 구성원별 증거/관점이 입력이다. 공유 namespace나 검색 tool은 기술적 접근 수단일 뿐 승인 의미가 아니다. 이 recommendation은 제품 요구에서 도출한 **추론**이며 공개 프레임워크 사실이 아니다. (STR-1, STR-4, STR-5, STR-6)

3. **최근 이력 trimming/compaction은 검색 가능한 장기 기억과 기능이 다르다.** ADK compaction은 오래된 session events를 요약하면서 최근 이벤트를 원문 유지하는 설정을 제공한다. 장기 기억은 세션을 넘어 저장하고 검색하는 별도 서비스다. 요약은 영속 원본의 출처/버전·이견 보존, 접근 통제, 철회 처리를 대신하지 않는다. (STR-2, STR-3)

4. **공개된 세 후보는 같은 추상화 수준이 아니다.** ADK는 session/memory/artifact와 명명된 processor 중심의 프레임워크; Microsoft는 invocation lifecycle의 provider seam, sessions 및 여러 언어 SDK를 설명; LangGraph는 저수준 stateful orchestration/runtime이고 prompt/agent architecture를 추상화하지 않는다고 명시하며 store/state를 응용 로직에서 구성한다. LangMem은 LangGraph store 기반 memory tools 라이브러리/패턴이다. 문서상 API 확인은 비교 후보 자격이지 기능 동등성이나 채택 추천은 아니다. (STR-1, STR-3, STR-4, STR-5, STR-6)

5. **오케스트레이션·namespace와 semantic/authorization 보장은 분리 평가해야 한다.** Microsoft는 서비스 대화 ID가 API key/project에 범위지어질 수 있으므로 동일 키를 여러 사용자에 쓸 때 서버가 ID를 보관하고 인증 사용자/tenant를 확인하라고 명시한다. LangMem 예시는 user/team namespace를 tool에 넣지만 애플리케이션이 user_id를 제공한다. 따라서 namespace는 정책 대신이 아니다. 동일 경계는 ADK memory API 존재만으로는 문서화되지 않았다. (STR-3, STR-4, STR-6)

6. **무자격증명 smoke 후보는 LangGraph의 순수 in-memory deterministic graph다.** 공식 quickstart는 `StateGraph(MessagesState)`에 `mock_llm`을 두고 단순 dict 입력으로 `compile().invoke()`하는 API를 보이며 API credential 없이 오케스트레이션 seam을 시험할 수 있다. 외부 모델, semantic embedding, 영속성, 승인/ACL 검증은 시험 범위 밖이다. LangMem 예제의 in-memory indexed store는 기본 예제에서 OpenAI embedding 이름을 사용하므로 이를 credential-free로 단정하지 않는다. (STR-5, STR-6)

## 비교 방향 (채택 아님)

**[INFERENCE]** 다음 단계 비교는 단일 프레임워크의 “memory feature”끼리 비교하기보다, (a) 사용자 대화용 최근 이력/context projection, (b) 공유 승인된 증거만 읽는 facilitator projection, (c) 공통 저장·검색 adapter/provider seam, (d) 별도 authorization/provenance/버전·철회 규칙, (e) 선택적 compaction과 prefix caching을 독립 축으로 두고 ADK processor, Microsoft context provider, LangGraph/LangMem store 조합을 같은 가상 시나리오로 평가하는 방향이 유용하다. 공개 문서만으로 어느 하나가 더 적합하거나 제약을 충족한다고 결정할 근거는 없다.

## 범위와 미확인

- 현재 public API/기능 문서 위주로 조사했으며 실제 패키지 설치·버전 고정·라이선스·운영 비용·성능/품질 실험은 수행하지 않음.
- Google Blog는 2025-12-04 공개된 ADK 설계 설명으로 벤더 관점의 기술 글이며 일부 feature narrative는 개별 API reference와 독립적으로 검증되지 않음.
- 본 digest는 credential-free LangGraph API smoke 후보를 제시할 뿐 실행하지 않음.
- 권한 모델, 정정/삭제/철회 및 역사적 뷰 보존의 세부 구현은 조사한 프레임워크 문서에서 확인되지 않음.

## Sources

- **STR-S1 — Google Developers Blog**, “Architecting efficient context-aware multi-agent framework for production”, 2025-12-04, https://developers.googleblog.com/en/architecting-efficient-context-aware-multi-agent-framework-for-production . 발췌: “Context is a compiled view over a richer stateful system”; sessions/memory/artifacts를 sources, flows/processors를 compiler pipeline, 호출별 working context를 LLM에 전달하는 compiled view로 구분. multi-agent handoff와 stable/variable prefix 설명도 있음. 제한: vendor architecture account, API 보장/독립 벤치마크가 아님.
- **STR-S2 — Google ADK docs**, “Compress agent context for performance”, 문서 게시일 미표시, 조회 2026-10-13, https://google.github.io/adk-docs/context/compaction (열람 시 canonical https://adk.dev/context/compaction/). 발췌: `EventsCompactionConfig` token threshold/raw event retention 또는 compaction interval/overlap; summarizer 사용자 지정; 지원 버전 표기. 제한: 정해진 설정/API 설명이며 요약 품질/비용 또는 출처 보존 검증 아님.
- **STR-S3 — Google ADK docs**, “Memory: Long-term knowledge with MemoryService”, 문서 게시일 미표시, 조회 2026-10-13, https://google.github.io/adk-docs/sessions/memory/ (열람 시 canonical https://adk.dev/sessions/memory/). 발췌: `add_session_to_memory`, 선택적 `add_events_to_memory`/`add_memory`, `search_memory`; Python InMemory/Vertex AI Memory Bank/Vertex AI RAG 구현 비교 및 GCP 의존성/기본 인메모리 한계. 제한: ADK 문서; 관리형 서비스의 보안/품질 보증으로 해석 금지.
- **STR-S4 — Microsoft Learn**, “Context Providers”, 문서 날짜 2026-09-09, 갱신 2026-09-11, https://learn.microsoft.com/en-us/agent-framework/concepts/agents/conversations/context-providers . 발췌: providers “run around each invocation to add context before execution and process data after execution”; `AIContextProvider` custom API; Python `context_providers`; file memory scope/defaults; Go SDK에서 Harness Agent 미제공. 제한: 문서상의 공개 SDK 동작; 예시의 app-provided scope는 authorization 보장 아님.
- **STR-S5 — Microsoft Learn**, “Conversations & Memory overview in Agent Framework”, 문서 날짜 2026-05-28, 갱신 2026-08-25, https://learn.microsoft.com/en-us/agent-framework/concepts/agents/conversations/ . 발췌: `AgentSession` 생성·재사용·직렬화/복구 흐름; OpenAI Responses/Conversations ID가 key/project 범위일 수 있고 multi-user host는 서버가 ID 보관 및 사용자/tenant 확인 필요. 제한: backend별 세부는 하위 문서 의존.
- **STR-S6 — LangChain docs**, “LangGraph overview”, 문서 게시일 미표시, 조회 2026-10-13, https://docs.langchain.com/oss/python/langgraph/overview ; “Memory overview”, https://docs.langchain.com/oss/python/concepts/memory ; LangMem “How to Use Memory Tools”, https://langchain-ai.github.io/langmem/guides/memory_tools/ . 발췌: LangGraph는 저수준 orchestration, prompt/architecture를 추상화하지 않음; checkpointer thread state와 custom namespace의 long-term Store 구분; LangMem `create_manage_memory_tool`/`create_search_memory_tool`에 runtime namespace를 전달. Quickstart에는 mock graph, LangMem 예제에는 in-memory store가 나오며 indexed embedding 예제는 provider/credential 의존. 제한: 자체 벤더 docs; namespace/tool API가 ACL/공유 승인·semantic memory의 정확성을 보장하지 않음.
