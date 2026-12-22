---
type: epic
title: "산출물 생성·갱신, 개념 온톨로지와 외부 에이전트 전달"
parent: initiative-ideapot-shared-context
covers: [CAP-26, CAP-27, CAP-28, CAP-29]
after: []
assignee: ""
risk: high
status: done
---

# 산출물 생성·갱신, 개념 온톨로지와 외부 에이전트 전달

## Description

팀이 고른 산출물(PRD·UX·아키텍처·에픽·스토리)을 맥락·합의·근거와 연결해 만들고 영향받은 부분만 갱신하며, 개념 온톨로지와 허용된 맥락을 외부 에이전트에 전달하게 한다.

## Outcome

팀이 선택한 산출물을 다음 작업에 쓰고 그 근거·가정을 설명하며, 외부 에이전트가 조건과 불확실성을 사실로 바꾸지 않은 맥락을 받는다. SM-2가 신호다.

## Done when

1. 선택한 산출물만 생성되고 사용한 맥락·합의·근거·조건·불확실성과 연결되며 초안과 공식 내용이 구분된다.
2. 새 근거·합의가 영향을 주면 영향받은 부분과 전후 차이만 재검토된다. 에픽 3이 남긴 불변 조건 변경의 산출물 영향 사실을 소비해 해당 산출물의 갱신 대상으로 삼는다.
3. 외부 전달 묶음에 목적·사안·맥락 버전·합의 상태·근거·조건·불확실성·허용 범위가 담기고, 전달 버전이 기록되며, 전달이 쓰기·실행 권한을 주지 않는다.
4. 같은 용어의 다른 해석이 유지되고 개념 정정의 영향을 찾을 수 있다.

## Boundaries

S-06 개념·관계와 S-10 산출물·전달이다. 외부 에이전트의 실행 환경은 범위 밖이다.

## References

- spec — _bmad-output/initiative-ideapot-shared-context/spec-ideapot-shared-context/spec-ideapot-shared-context.md, CAP-26–29
- design — _bmad-output/initiative-ideapot-shared-context/ux-ideapot-shared-context/EXPERIENCE.md, S-06·S-10·artifact-panel
- constraint — _bmad-output/initiative-ideapot-shared-context/architecture-ideapot-shared-context/architecture-ideapot-shared-context.md, AD-3·AD-5·AD-14
- constraint — architecture, AD-2·AD-4·AD-6–AD-11·AD-15 및 Capability Map의 `artifact`·`delivery`·`concept`와 교차 모듈 반응
- design — _bmad-output/initiative-ideapot-shared-context/ux-ideapot-shared-context/DESIGN.md, relation-list·artifact-panel; UX EXPERIENCE, KF-1–3; mockups/s04-sharing-preview.html
- decision — _bmad-output/initiative-ideapot-shared-context/spec-ideapot-shared-context/open-decisions.md, OQ-6·OQ-7
- precedent — _bmad-output/initiative-ideapot-shared-context/epic-client-relay/story-client-relay-tracer-plan.md, 새 이벤트 exhaustive-match 체크리스트 및 raw-input 검사
- precedent — _bmad-output/initiative-ideapot-shared-context/epic-officialization-and-impact/tickets.toml, 5.1·5.8·5.9; _bmad-output/initiative-ideapot-shared-context/epic-inputs-and-change/tickets.toml, 3.13

## Notes

- Waits on epic-officialization-and-impact because: 산출물은 공식 내용과 영향 재검토 흐름 위에 선다.
- Waits on epic-inputs-and-change because: 불변 조건 변경의 산출물 영향 사실을 소비한다.
- Open question: OQ-6 개념 온톨로지의 표현·엄밀성·외부 교환 형식. 첫 CAP-28/CAP-29 스토리 전.
- Waits on epic-client-relay and epic-facilitation-depth because: `TopicCommandPorts`·고객 진술 원인과 재논의·attention을 이어 쓴다 (사용자 승인 2026-11-08).
- Source conflict: AD-4 — ledger에 원문을 두지 않고 `ContentRef`로만 참조 vs `crates/domain/src/artifact/mod.rs`의 기존 `ArtifactImported`·`ArtifactVersionCreated`는 `markdown_body`를 이벤트에 직접 담는다. 새 파생 본문은 `ContentStorePort`를 쓰며 기존 import ledger 바이트를 재작성하지 않는다.
- Source conflict: AD-3 교차 모듈 반응 — 개념 정정은 claim·agreement 재검토 vs 현재 `concept` 모듈은 없고 주장 재검토는 `claim_review_need` 읽기 계산, 공식 재논의·실행 정지는 `reconsideration::react`다. 소유 모듈 규칙과 기존 경로를 결합한다.
- Source conflict: KF-1 9단계 외부 대상 공유 미리보기 vs `services/sharing.rs`는 사안 구성원 수신자만 안다. 외부 허용 정책과 delivery 판단은 아직 구현되지 않았다.
- Open question: S-06·S-10 전용 mockup은 없고 EXPERIENCE·DESIGN의 relation-list·artifact-panel을 따른다. OQ-7 보존·실삭제와 삭제 뒤 파생물 처리는 실제 팀 자료 사용 전 별도 결정이 필요하다.
- Decision: tracer는 1의 선택 PRD → 공식 내용 기반 초안 → S-10 구분 표시다. 불변 조건·재논의 영향이 2에 이어지며 개념과 외부 전달은 각각 5–7·8–10에서 연결한다 (제안, 사용자 승인 2026-11-08).
- Decision: 엔트리 1–11은 DomainEvent·codec·topic 귀속·S-09·routes 등 공유 파일 충돌 때문에 순차 실행하고, 12는 정리만, 13은 KF 통합 suite다 (제안, 사용자 승인 2026-11-08).
- Decision: 1–13의 사용자 선택 기본안 D1–D8은 사용자가 권장 기본안으로 승인했고 `local://epic7-decisions.md`의 영향 엔트리를 함께 확정한다 (사용자 승인 2026-11-08).
- 공통 계약: 산출물·묶음은 파생물로 입력 ContentRef·이벤트 ID·권한 판정 위치를 보존하고 입력 변경·철회·삭제 시 stale로 표시해 현재 내용이나 새 전달에 사용하지 않는다(AD-5). 조건부 가정·if 전제·불확실성·초안과 공식 내용은 별도 상태로 보존한다. AI를 쓰기로 변경하면 `ContextAssembler`·AD-9–11·비공개 세션·Only-me 경계·`ai_impact` stale 규칙을 따른다.
- 공통 계약: 새 명령은 `services/topic_command.rs`의 사람 확인 → 원문 입력 검증 → `member_snapshot`·해당 행동 권한 → 멱등 replay → decide → 원자 commit 순서를 따른다. `ideapot_wire::client_text_has_controls`로 trim 전 원문 제어문자를 검사하고 DTO·DOM·SSE·알림에 구성원 UUID 대신 handle을 쓴다. 새 `serde_json::Value`와 새 `#[allow(clippy::...)]`는 금지한다.
- 공통 계약: 새 영속 이벤트마다 domain canonical·새 golden만, 모든 exhaustive/no-op match, `event_wire`·`ledger_codec`·legacy identity, `workbench_topic_of`·memory `belongs`의 fallback, PG/Turso topic attribution·projection, access notification·wire `ChangeKind`·SSE, cause/impact와 `_` fallback 및 conformance를 6.1 체크리스트에 따라 확인한다. 과거 golden을 갱신하지 않는다.
- Decision: 이 epic을 닫는다. 2026-12-22 종료 검사를 통과했다 (사용자 결정).
