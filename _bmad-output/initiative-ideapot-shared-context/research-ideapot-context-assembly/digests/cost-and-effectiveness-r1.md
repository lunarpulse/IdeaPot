# COST — 비용·효과성 (r1)

조사일: 2026-10-13. 평가 전용 비교이며 제품·공급자·모델 채택 권고가 아니다. 가격/벤치마크는 각 문서가 공개한 범위의 근거이지 IdeaPot 운영비나 품질 보증이 아니다.

## 핵심 발견

1. **총비용은 선택된 문맥의 입력료만이 아니다.** 생애주기 비용 항목은 (a) 신규 대화의 파싱·기억 추출/요약·갱신/삭제에 드는 모델 호출, (b) 생성 및 변경분 임베딩, (c) 검색 질의/필터, (d) 선택적 재순위화, (e) 저장·읽기/쓰기·백업·이그레스·최소 약정, (f) 검색결과+최근 대화+지침을 넣는 최종 입력, (g) 출력 토큰, 그리고 관측/평가·재처리다. 한 벤더 가격표 사례로 Pinecone은 DB storage/write/read/egress, 별도 inference embeddings/reranking, 별도 assistant token 및 context-processing을 나눠 과금한다고 열거한다. OpenAI 공개 모델표도 입력·cached input·cache writes·출력을 분리한다. 따라서 시스템 비용식은 실제 호출/토큰/저장/단위 계량을 곱해 각 항목을 합산해야 하며, 이 조사에서는 처리량·사용패턴을 가정하지 않아 총액/절감 예측을 하지 않는다.

2. **캐시와 선택적 기억은 서로 다른 최적화다.** OpenAI 문서는 캐시가 동일한 렌더링 prefix의 KV state를 재사용하며, 매번 달라지는 suffix는 여전히 처리한다고 명시한다. 캐시된 prefix도 context에 남아 모델의 현재 입력/주의에 포함되므로 토큰을 줄여 context를 비우지는 않는다. 공식 설명상 GPT-5.6+에서 cache write 1.25×, read 대부분 0.1×(GPT-6.1 Sol 0.05×), 재사용 시 비용 이점이 있지만 유효 prefix 동일성·TTL·기계/지역 라우팅 등에 좌우되어 hit 보장은 없다. 기억 선택/요약은 입력에 넣는 자료 자체를 줄이지만 추출·갱신·검색/재순위화 비용과 누락 위험을 만든다. 두 방식을 구별해 별도로 측정해야 한다. ‘토큰 감소 = 이해/정확도 유지’는 근거로 확립되지 않았다.

3. **공식 단가를 비용모델의 입력으로 삼되, 벤더/플랜 범위로 제한한다.** 조사 시 읽은 OpenAI 공식 가격표는 모델별 표준 입력·캐시 입력/쓰기·출력 및 짧은/긴 문맥 요율을 제공하며, 공식 임베딩 모델 페이지는 text-embedding-3-small의 $0.02/1M tokens를 명시한다. Pinecone 공식 요금표는 플랜별 월 최소 약정과 DB 저장/쓰기/읽기/이그레스, 추론 임베딩/리랭킹 요율을 분리하고, 무료/포함량과 paid usage를 함께 제시한다. 이 숫자는 각 서비스의 특정 시점·플랜 가격이지 비교 총소유비용이나 독립적인 가격 검증이 아니다. 재순위화·저장 요금도 모델/지역/플랜/할당량에 따라 달라지므로 견적은 후보별 최신표와 실제 요청 계량으로 재계산할 것.

4. **선택적 장기 기억은 전체 이력의 동등 대체재라고 입증되지 않았다.** LongMemEval(2025 개정 논문)은 정보추출, 다중 세션, 시간추론, 지식 업데이트, 모름/기권을 별도 평가하고 115K 및 약 1.5M 토큰 구성, 약 500개 질문을 제시한다. 논문 실험은 회차 단위 분해가 세션 전체 저장보다 성능을 높일 수 있지만 개별 fact로 더 압축하면 상세 질문 성능에 정보손실을 낳을 수 있다고 보고한다. 키 확장/시간-aware 검색/읽기 전략의 실험상 이득도 해당 논문 데이터, 사용 모델·검색기 설정의 결과다. 특정 최신 frontier 모델 또는 다른 업무에서 보존되는 성능을 증명하지 않는다.

5. **장문 입력 역시 길이만으로 회수·이해를 보장하지 않는다.** LongMemEval의 비교는 GPT-4o·Llama 3.1·Phi-3 등 당시 모델을 약 115K 이력에서 oracle evidence-only 조건과 비교한 2025 개정 논문 결과이며, 이는 역사적 기준선이지 2026 모델의 실패율 추정이 아니다. 역사적 LoCoMo(2024)는 대화 이력 평균 약 9K 토큰/300턴으로 대화 QA의 single/multi-hop, 시간, 적대/기권 질문 및 이벤트 요약을 평가했고 long-context와 RAG 모두 한계가 있음을 보고했지만 해당 세대 모델·합성 및 사람 검수 데이터에 한정된다. 현재 후보는 긴 원문, 검색 선별, 압축 기억의 동일 사례 비교로 검증해야 한다.

6. **평가 비용과 효과는 품질·권한 실패까지 포함해 결정론적으로 측정한다.** 후보 구현별 동일 fixture와 고정 질의/권한 상태로 입력·출력·추출·임베딩·rerank·DB 계량, 캐시 hit/miss, 지연, 검색 근거 recall, 응답 정확성/기권 및 오류를 기록한다. 최소 평가 케이스: (a) 개인 사적 대화가 기본 비공개이며 권한 없는 facilitator 질의에 검색/응답/캐시가 노출하지 않음, (b) 사용자가 명시 공유한 범위만 교차 관점 분석에 포함하고 각 관점/근거 귀속 보존, (c) minority/조건부/반대 관점 한 건이 요약·압축 뒤에도 남고 누락 시 실패 판정, (d) 소스 공유 철회 뒤 재색인·검색·캐시 포함 신규 사용 차단(외부 사본 회수 보장 요구는 하지 않음), (e) 수정된 사실의 신버전은 현재 질의에 답하되 시점 지정 질의는 당시 버전/출처로 답하고 구버전이 현재사실로 승격되지 않음, (f) 질문에 근거가 없거나 premise가 틀리면 기권. 각각 동일 fixture를 full-history/selected-memory/cached-prefix 통제조건에서 실행해 토큰비용과 정답/누락을 함께 비교한다. 이는 권고가 아니라 제안 평가 설계다.

## 근거와 한계

- 가격은 2026-10-13에 읽은 공식 제공자 문서의 현행 공개 페이지에 근거한다. 페이지의 동적 가격표는 추후 변할 수 있고, 시장 전체나 총비용에 일반화하지 않는다.
- 벤치마크 수치는 특정 논문·버전·데이터/모델 세팅의 저자 보고값이다. 독립 재현 또는 본 제품 트래픽 관찰을 이번 연구가 수행하지 않았다. 성능 수치는 공급자 주장과 별개로 paper-origin 결과이며, 최신 모델 비교로 읽으면 안 된다.
- 확인되지 않은 항목: 제품 예상 사용자·질의·이력 크기와 retention, 모델/API 호출횟수, 추출 및 embedding 주기, cache hit rate, 저장/백업 크기·지역, 추론 품질 목표, 공급자별 비용/성능의 동등조건. 따라서 비용 절감률·break-even·최적 후보는 제시하지 않는다.

## Sources

- **COST-S1 — OpenAI API pricing.** https://developers.openai.com/api/docs/pricing — OpenAI, accessed 2026-10-13, pub date 미표시. 모델 및 단위별 standard/cached/write/output 및 short/long context 가격표. 가격표는 벤더 공개 단가이며 독립 비교 근거가 아님.
- **COST-S2 — Prompt caching.** https://developers.openai.com/api/docs/guides/prompt-caching — OpenAI, accessed 2026-10-13, pub date 미표시. “Prompt caching preserves [KV] state for a reusable prefix”; “It still needs to process any new input”; 재사용은 prefix match 및 cache availability/routing에 의존. GPT-5.6+ write/read 요율과 TTL 등 모델별 조건 명시. 문서는 구현/요금 메커니즘의 1차 자료.
- **COST-S3 — text-embedding-3-small.** https://developers.openai.com/api/docs/models/text-embedding-3-small — OpenAI, accessed 2026-10-13, pub date 미표시. Pricing table: “Cost $0.02 1M tokens”; embeddings endpoint와 snapshots 안내. 특정 모델 단가이지 다른 모델/플랜로 일반화 불가.
- **COST-S4 — Pinecone pricing.** https://www.pinecone.io/pricing/ — Pinecone, accessed 2026-10-13, pub date 미표시. 공개표에서 storage ($/GB/mo), write/read units, egress, inference embeddings/reranking, assistant tokens/context processing 및 플랜 최소 비용을 별도 열거. 플랜/지역 범위의 벤더 가격이며 사례량은 “illustrative only, not quotes or binding offers”라고 주의.
- **COST-S5 — LongMemEval v2.** https://arxiv.org/html/2410.10813v2 — Di Wu et al., arXiv, v2 2025-03-04. Abstract/sections 3–5: 5가지 memory 능력, 500 questions, 115K/1.5M 설정; index/retrieval/reading 구성; 추출·시간·granularity 효과와 해당 실험값. 당시 모델·합성 distractor/history·논문 설정에 제한.
- **COST-S6 — LoCoMo.** https://arxiv.org/html/2402.17753v1 — Maharana et al., arXiv, 2024-02-27 (historical baseline). Abstract/sections 1,4–5: 50개 긴 대화, 평균 300 turns/9K tokens, multi-hop/temporal/adversarial QA 및 event summarization. 논문이 보고한 모델 비교는 구세대·생성 데이터/특정 프로토콜에 제한.
