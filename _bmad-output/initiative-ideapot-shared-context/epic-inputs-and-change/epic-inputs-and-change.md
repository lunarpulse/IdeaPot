---
type: epic
title: "파일·오프라인 입력, 변경 추적과 이의"
parent: initiative-ideapot-shared-context
covers: [I2, CAP-3, I8, CAP-6, CAP-15]
after: []
assignee: ""
risk: high
status: done
---

# 파일·오프라인 입력, 변경 추적과 이의

## Description

MD·PDF·DOCX·이미지·오프라인/직접 기록 입력을 원본·출처와 함께 공유 맥락에 넣고, 입력의 수정·철회·접근 상실과 근거 이의가 연결된 판단·AI 파생물의 재검토로 이어지게 한다. 이의에는 AI 퍼실리테이터가 근거나 후속 질문으로 응답한다. 큰 첨부는 `BlobStorePort`(RustFS S3)에 두고, 기본 공유값을 점검·관리하게 한다. Git·Slack/Teams·온라인 connector는 `epic-connector-inputs`다.

## Outcome

구성원이 파일·오프라인 자료를 넣으면 출처와 변경 이력을 보고, 바뀌거나 이의가 받아들여진 근거에 연결된 판단과 AI 파생물만 다시 검토한다.

## Requirements

- I2/CAP-2 (부분: 파일·오프라인 채널): 원본·기여자·수집 시점/버전 연결, 읽기·추출 실패와 기록 없는 논의는 미확인/누락으로 남아 근거로 쓰이지 않음 (spec:28-30, FR-2, NFR-6, EXPERIENCE S-05 :123-134).
- CAP-3: 판단의 입력 의존이 보이고 수정·철회·접근 상실이 이전 상태와 구분되며, 사라진 근거를 현재 유효한 근거로 인용하지 않고, 무관한 사안은 재검토로 보내지 않는다. 철회·접근 상실은 반박이 아니다 (spec:31-33, :127, NFR-5, AD-9).
- E1 (CAP-3): 근거가 바뀌거나 철회·정정되면 그 근거를 쓴 AI 답변·공유 요약이 반환·사용 전에 stale로 표시된다 (AD-5, AD-10).
- E2 (CAP-3): Only-me 자료의 새 버전 영향이 등록자에게만 보인다.
- E3 (CAP-3): S-07이 무효화 사유를 보여 준다.
- CAP-6: 근거 이의가 기록되고 검증된 반론은 맥락 정정과 변경 영향 알림으로 이어지며, AI 퍼실리테이터는 비난 없이 근거를 제시하거나 후속 질문을 한다. 입장을 유지한 사실과 알려진 이유는 기록되며 알려지지 않은 동기는 만들어지지 않는다 (spec:40-43, FR-6).
- I8/CAP-1: 불변 조건 변경 이유와 관련 합의·산출물 영향이 보인다. 산출물 쪽은 영향 사실까지이며 생성·갱신은 에픽 7 (spec:25-27, initiative:32).
- CAP-15: 기본값과 공유 선택 구분, 허용되지 않은 대상의 공개 전 차단, 기본값 변경의 소급 공개 금지 (spec:70-73).

## Done when

1. MD·PDF·DOCX·이미지·오프라인/직접 기록 입력이 원본·기여자·버전과 함께 등록·개정되고, 읽기·추출 실패는 미확인으로 남아 근거로 쓰이지 않는다.
2. 원본의 수정·철회·접근 상실(Only-me 자료 포함)이 이전 상태와 구분되고, 의존 주장·이해 정렬·합의에 재검토가, AI 파생물에 stale이 표시되며, S-07에 무효화 사유가 보인다.
3. 근거 이의가 기록되고 AI가 근거나 후속 질문으로 응답하며, 검증된 반론은 정정과 변경 영향 알림으로 이어진다.
4. 불변 조건 변경이 관련 합의·기존 산출물에 대한 영향 사실로 남고 재검토가 표시된다.
5. 큰 첨부가 `BlobStorePort`로 저장되고 `BlobStorePort`·첨부 수명 suite가 메모리·로컬 파일·버전 고정 RustFS(S3) 구현에서 통과하며 CI conformance job 명령이 통과한다.
6. 기본 공유값을 S-12에서 점검·관리하며 변경이 소급 공개하지 않고, 위 흐름이 PG·Turso compose 배포 프로필(RustFS 포함)의 등록된 e2e suite로 통과한다.

## Boundaries

이 에픽의 경계: S-05 입력·근거, S-06 관계의 변경·이의 표시, 이의 기록과 AI 응답, S-07 무효화 사유, S-12 기본 공유값 섹션, 라이선스 gate 복구다. Not: connector(epic-connector-inputs), S-09 영향 재논의·부분 실행과 참여 범위 이의 OQ-11(epic-officialization-and-impact), 원문 삭제(epic-audit-and-deletion), 산출물 생성·온톨로지(epic 7), AI vision 이미지 해석(deferred-work).

## References

- spec — _bmad-output/initiative-ideapot-shared-context/spec-ideapot-shared-context/spec-ideapot-shared-context.md, CAP-1·2·3·6·15
- design — _bmad-output/initiative-ideapot-shared-context/ux-ideapot-shared-context/EXPERIENCE.md, S-05 입력별 원본·출처 경로
- constraint — _bmad-output/initiative-ideapot-shared-context/architecture-ideapot-shared-context/architecture-ideapot-shared-context.md, AD-1·AD-2·AD-3·AD-4·AD-5·AD-6·AD-7·AD-8·AD-9·AD-10·AD-11·AD-12와 Stack
- deferred-work — _bmad-output/initiative-ideapot-shared-context/deferred-work.md, 첨부 업로드 예약, AI 파생물 stale, Only-me 자료 개정, S-07 무효화 사유, 라이선스 gate 복구
- plan — _bmad-output/initiative-ideapot-shared-context/epic-team-demo/story-untitled-11-plan.md

## Notes

- Waits on epic-team-demo because: source·claim 모듈과 `ContentStorePort` 계약을 이어 쓴다.
- Open question: OQ-5 실제 파일럿 예산 값은 실자료 투입(DF-3) 전에 정한다 (첫 값은 fixture 기준, 2026-10-28 Decision).
- Open question: DF-8 사용자 네트워크 RustFS endpoint·버전은 파일럿 배포 단계에서 정한다 (suite는 버전 고정 로컬 RustFS).
- Decision: CAP-15의 기본값 점검·관리 잔여(첫 마일스톤은 비공개 기본 강제만 구현)를 이 에픽이 소유한다. 회고 액션 12, 사용자 지시로 2026-10-24 기록.
- Decision: 외부 connector 채널(Git 문서, Slack/Teams, 온라인)은 이 에픽 뒤의 새 에픽 `epic-connector-inputs`로 분리한다. 이 에픽은 MD·PDF·DOCX·이미지·오프라인/직접 기록 입력을 맡는다 (사용자 결정, 2026-10-28).
- Decision: CAP-15 기본값 점검·관리(S-12), AI 파생물 stale 표시(AD-5/AD-10), S-07 무효화 사유 표시, Only-me 자료 개정과 비공개 파생물 영향을 이 에픽 범위에 넣는다 (사용자 결정, 2026-10-28).
- Decision: tracer bullet은 PDF 첨부 end-to-end다. 메모리·로컬 파일 `BlobStorePort`로 등록하고, 채널·출처·digest를 담은 자료가 S-05 레코드에서 '추출 미확인' 상태로 보인다 (사용자 결정, 2026-10-28).
- Decision: 근거 이의는 주장(선택적으로 인용 근거)을 대상으로 기록한다. 상태는 검토 중/수용/미해결/기각이다. 확인된 근거와 검토 결과(AD-6)로 `ReviewClaim`을 거쳐 수용하면 정정과 변경 영향 알림이 따른다 (사용자 결정, 2026-10-28).
- Decision: 첨부 수명 suite는 버전을 고정한 로컬 RustFS 컨테이너(versioned config)에서 검증한다. 사용자 네트워크 endpoint(DF-8)는 배포 시점의 unknown으로 남긴다 (사용자 결정, 2026-10-28).
- Decision: 접근 상실은 새 source 이벤트(원본 위치 접근 불가)로 기록한다. 공유 중단·구성원 변경에서 오는 viewer별 접근 제한은 기존 사실에서 계속 계산한다 (사용자 결정, 2026-10-28).
- Decision: CAP-6의 AI 응답 절반(이의에 대해 비난 없이 근거를 제시하거나 후속 질문)도 이 에픽에 포함한다 (사용자 결정, 2026-10-28).
- Decision: 불변 조건 변경의 산출물 영향은 이 에픽이 영향 사실(합의와 기존 산출물 레코드)로 남긴다. 에픽 7은 이 사실을 소비하며 이 에픽을 after에 둔다 (사용자 결정, 2026-10-28).
- Decision: 이미지 해석은 이번 에픽에서 사람이 입력한다. AI vision 해석은 deferred-work로 둔다 (사용자 결정, 2026-10-28).
- Decision: OQ-5 예산의 첫 값은 테스트 fixture 기준으로 versioned config에 둔다. 실제 파일럿 값은 실자료 투입(DF-3) 전에 정한다 (사용자 결정, 2026-10-28).
- Decision: CAP-15 기본값 변경 권한은 CLI로 지정한 관리자에게 준다. OQ-1은 실제 팀 온보딩만 막으며, 사안 소유자는 자동 관리자가 아니다 (사용자 결정, 2026-10-28).
- Decision: Done when은 PG·Turso compose 배포 프로필(RustFS 포함)의 e2e까지다. 사용자 네트워크 RustFS endpoint(DF-8)와 실자료 gate(DF-3)는 파일럿 배포 단계로 둔다 (사용자 결정, 2026-10-28).
- Decision: 라이선스 gate(`cargo about`) 복구를 이 에픽의 여는 엔트리로 둔다. 새 라이선스 수용은 사용자 결정이다 (사용자 결정, 2026-10-28).
- Decision: bmad-build-auto로 진행하고 plan_checkpoint는 엔트리 2·3·4·8·9·11·15에 둔다 (사용자 결정, 2026-10-28).
- Decision: 입력 채널·출처·미확인 모델과 versioned 입력 예산 config의 집은 엔트리 2다(3–7과 epic 11이 사용). 변경 원인(cause) 기록의 집은 엔트리 8이다(9–15, epic 5, epic 11이 사용) (2026-10-28).
- Decision: 여는 엔트리 1(라이선스 gate 복구)이 tracer보다 앞선다. 이후 엔트리가 추가하는 의존성을 gate가 검사하게 하려는 것이며, tracer bullet은 엔트리 2다 (2026-10-28).
- Decision: 엔트리는 1→2→…→15 한 줄로 직렬화한다. 모든 새 도메인 이벤트가 공유 hotspot(DomainEvent, event_wire, ledger_codec, PG/Turso topic_store match, workbench Fold, wire/web workbench)과 Cargo.lock·NOTICE·xtask conformance·docker-compose를 건드리기 때문이다 (2026-10-28).
- Decision: 파일럿 배포(DF-8 사용자 네트워크 RustFS endpoint, DF-2 HTTPS·운영, DF-3 실자료 gate)의 소유 에픽은 initiative 수준 Open question으로 두고, 첫 실팀 자료 파일럿 전에 정한다 (사용자 결정, 2026-10-28).
- Assumption: hosted CI 실행은 remote 확보 시까지 로컬 CI 단계 실행으로 검증한다 (에픽 2의 2026-10-28 보류 결정과 같음).
- Waits on epic-backend-parity because: PG·Turso conformance suite·CI job과 topic-scoped commit guard를 이어 쓴다.
- Decision: 이 epic을 닫는다. 2026-12-23 종료 재검사 뒤 사용자 결정. 남는 waiver·deferral: 이미지 AI 해석, 운영 RustFS·HTTPS·실자료 승인(파일럿 단계).
