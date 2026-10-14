---
type: epic
title: "Turso와 PostgreSQL backend 동등성"
parent: initiative-ideapot-shared-context
covers: []
after: []
assignee: ""
risk: medium
---

# Turso와 PostgreSQL backend 동등성

## Description

개발 backend인 Turso adapter를 붙여, PostgreSQL과 같은 영속화 port 계약을 같은 conformance suite로 지키게 한다. 데모 기간에 미룬 D42의 개발 backend를 되돌려 놓는 플랫폼 epic이다.

## Outcome

개발자가 Turso로 로컬 개발을 하고, CI가 두 backend에서 같은 결과를 확인한다.

## Done when

1. Turso adapter가 `CommitPort`·`LedgerReaderPort`·`ContentStorePort`·`ProjectionStorePort` conformance suite를 통과한다.
2. CI가 고정한 Turso·PostgreSQL 버전 모두에서 suite를 실행한다.
3. 같은 동시 이력에서 두 adapter가 같은 순서·충돌·snapshot 결과를 낸다.
4. 개발 실행이 Turso로 데모 흐름 e2e를 통과한다.

## Boundaries

영속화 adapter, migration, CI다. 제품 기능은 바꾸지 않는다.

## References

- constraint — _bmad-output/initiative-ideapot-shared-context/architecture-ideapot-shared-context/architecture-ideapot-shared-context.md, AD-12와 Deferred "Turso adapter 착수"
- spec — _bmad-output/initiative-ideapot-shared-context/spec-ideapot-shared-context/spec-ideapot-shared-context.md, Constraints(영속화)
- decisions — _bmad-output/initiative-ideapot-shared-context/forge-ideapot-shared-context/decisions.md, D42·D52

## Notes

- Waits on epic-team-demo because: PostgreSQL adapter와 메모리 fake로 통과한 port 계약과 suite가 기준이다.
- Unknown: Turso 0.8.x는 1.0 전이며 일부 기능이 실험 단계다. 동시 commit과 snapshot 동작이 suite를 통과하는지는 이 epic의 첫 스토리에서 확인한다.
