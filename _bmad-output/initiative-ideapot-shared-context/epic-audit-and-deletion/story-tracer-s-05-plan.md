---
title: '8.1 삭제 요청 tracer: S-05에서 텍스트 원문 사용 차단과 복구 기록까지'
type: 'feature'
ticket: '1'
created: '2026-12-16'
status: 'done'
baseline_revision: 'adc373608088b8697b52aea9192051d8e292971b'
route: 'full'
route_source: 'auto'
risk: 'high'
review: 'quick'
review_source: 'pinned'
lenses_ran: ['quick']
review_loop_iteration: 1
followup_review_recommended: false
context:
  - '{project-root}/CONVENTIONS.md'
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/epic-audit-and-deletion/tickets.toml'
warnings: ['oversized']
deferred: []
---

<intent-contract>

## Intent

**Problem:** 철회한 근거와 삭제를 요청한 원문은 다르다. S-05에서 텍스트 삭제를 요청한 뒤에도 과거 버전·직접 공유·AI 입력으로 같은 원문을 열 수 있거나, 요청 접수를 실삭제 완료로 표시하면 안 된다.

**Approach:** `source`가 자료 stream에 본문 없는 삭제 요청을 한 번 기록한다. 이 사건 자체가 사용 금지의 정본이고, 13.18이 같은 명령 batch에서 투영하는 복구 효과의 원인이다. S-05는 현재 볼 수 있는 요청 대상에 한해 원문 대신 서버가 읽은 **삭제 확인 중** 상태를 표시한다. 대상은 합성 직접 입력 Markdown 자료 한 건이며, 같은 토픽의 다른 자료에는 영향이 없다. 선행: 13.1(정책), 13.18(복구 codec·기록·게이트), 12.15(S-05).

## Boundaries & Constraints

- **권한 결정(2026-12-16, 원문):** “who may request deletion of the original text: the material's registrant and the topic's administrator; read permission or withdrawal permission alone is not enough.” 현재 토픽 구성원인 사람을 먼저 판정한다. 관리자 판정은 현행 `authorize_admin`과 같은 **지속된 관리자 부여 + 해당 토픽의 현재 멤버십**이다. 토픽 개설자·제품 오너·관련자 표시·브라우저가 보낸 역할은 증거가 아니다. 삭제 권한은 별도 읽기 권한이 아니다. Only-me 자료를 관리자 목록에 추가하거나 공유를 만들지 않는다(AD-8).
- **AD-2·AD-4·D81:** 결정에 읽은 stream 버전을 검증하고, 하나의 `CommitBatch.events`에서 정본 사건과 `effects_of`의 내보낼 항목을 함께 결정한다. source가 두 번째 감사 사건을 발행하거나 UI가 export를 후속 호출하지 않는다. 13.18의 외부 기록은 DB 트랜잭션 참가자가 아니다. 검증된 선기록 → 정본 commit 순서, 실패 의미는 아래 표와 같다. 요청 이벤트에는 자료·토픽·요청자 ID와 대상 자료 버전 및 schema만; cause는 기존 event header ID. 제목·본문·미리보기·이유·URL·본문 해시·복구 자격증명은 ledger payload, 효과, SSE, 오류·로그에 남기지 않는다. 기존 체인/segment 무결성 digest는 내용 fingerprint가 아니다.
- **AD-4·OQ-7·UX-1·D82:** 요청 전까지 보존, 접수 후 당장 원문 사용 금지, 실삭제 확인 전 완료 금지. 첫 등록의 `attachment`, `offline`, `connector`가 모두 없는 텍스트만. 철회·원본 접근 상실은 삭제가 아니며 기존 철회는 권한 있는 삭제 요청을 대신하거나 막지 않는다. UTF-8 파일 추출, 첨부 제거, 연결 원격 쓰기, 외부 회수·자동 통지, 일괄 만료, 신규 관리자 관리 화면은 만들지 않는다.
- **후속 경계:** 8.3은 의존 그래프·파생 사본/색인/캐시 차단, 8.4는 connector, 8.5는 본문 실삭제 conformance, 8.6은 blob 모든 버전 확인, 8.7은 백업 재적용·내구 cutoff, 8.8은 잔존 사본·외부 전달 및 완료 판정, 8.9는 실패 사유·재시도·완료 UX, 8.10은 8.2의 외부 서명 checkpoint 검증(D57), 8.11은 정리, 8.12는 파일럿/PG/Turso 전체 e2e다. 이 티켓은 **해당 원문을 지금 다시 읽는 경로**만 막는다. 이미 전달된 바이트나 별도로 작성된 주장·AI 응답을 지웠다고 하지 않는다. 실제 팀 자료 투입을 열지 않는다.

## I/O & Edge-Case Matrix

| 주체·조건 | S-05 / 직접 호출 | 쓰기·복구·노출 |
|---|---|---|
| 현재 등록자, 화면에서 보이는 텍스트 | 요청 전 영향 안내 → 확인 → 진행 행. 다시 열어도 동일 | 사건 1, 같은 원인 효과 1; 현재·이전 버전 모두 원문 없음 |
| 현재 토픽 관리자, 타인 등록의 보이는 자료 | 같은 요청 가능. 다른 토픽의 관리자 자격만으로는 불가 | 같은 결과; 비공개 원문·사본 목록 읽기 권한을 만들지 않음 |
| 다른 구성원(공유 독자·철회 권한만 포함) | 버튼 없음; 직접 제출·기존 command ID 전달 모두 거절. 이전에 볼 수 있던 원문도 요청 뒤에는 열거나 선택할 수 없음 | 쓰기 0, 요청자·추적 상태를 공개하지 않음 |
| 비구성원 / 제거된 구성원(전 등록자·전 관리자 포함) / 다른 토픽 ID | 없는 대상과 같은 거절. 과거 receipt·열려 있던 본문도 노출하지 않음 | 사건·본문·receipt·복구 append·attention 변화 0 |
| 보이지 않는 Only-me 대상 | 화면·목록·개수·SSE·추측 ID 응답으로 발견할 수 없음. S-05 동작은 이미 보이는 행에서만 제공 | 관리자 여부를 이용한 사적 자료 검색·상태 oracle 금지 |
| 같은 키 재전송 / 별도 탭·키로 이미 진행 중인 대상 | 현재 권한 재확인 후 같은 대상의 최초 진행 결과. 같은 키를 다른 대상으로 바꾸면 충돌 | 최초 접수만 사건·효과 생성; 중복이라며 두 번째 성공 쓰기 금지 |
| 요청과 읽기·재사용 경합 | 최종 읽기 판정 전 요청 commit이 이기면 이미 가져온 본문까지 버린다. 재사용 commit/admission이 뒤면 충돌 또는 재판정 거절 | 먼저 끝난 적법한 읽기의 회수는 안 함. 경합 때문에 원문을 다시 활성화하지 않음 |
| 복구 저장소 미설정·확인 실패 / DB commit 실패 / 응답 유실 | 전자는 접수 불가, 정본 반영 전에는 성공 미표시. 유실은 결과 불명 → 동일 요청 확인 | 선기록이 성공한 뒤 DB가 실패하면 외부에 제한 의도만 남을 수 있음(13.18); DB에 거짓 진행/성공 receipt 없음. 무권한 거절은 선기록 자체 없음 |
| 접근 상실·철회·복구·버전 갱신, 잘못된 채널 | 삭제 중인 원문이 다시 열리지 않음; 지원하지 않는 채널에는 삭제 동작 없음 | 숨은 대상·종류를 드러내지 않는 거절; 무관한 자료는 정상 |

</intent-contract>

## Code Map

기준은 frontmatter의 revision이다. 아래는 기존 코드 앵커이며 `MaterialDeletionRequested` 등 새 이름은 설계다.

| 기준 앵커 | 실행 시 재사용하거나 바꿀 부분 |
|---|---|
| `crates/domain/src/source.rs:960–982,1150–1159,1324,1513–1542,1681–1705`; `crates/domain/src/lib.rs:211,315` | `MaterialRegistered`의 채널·등록자, `MaterialState`/`evolve`, 결정 함수와 `CanonicalEncode`. `WithdrawMaterial`은 등록자/사유를 검사하므로 재사용하지 않는다. |
| `crates/adapters/src/event_wire.rs:73,135`, `crates/adapters/src/ledger_codec.rs:415–417`; `crates/domain/tests/withdrawal_golden.rs:16`; `crates/domain/tests/recovery_golden.rs:21,89,213,262` | 저장 tag/JSON 양방향, 정본 golden 및 effect fixture. 기존 tag/이력 bytes를 깨지 않는다. |
| `crates/domain/src/recovery.rs:55–99,108–127,169,208–242,262–273`; `crates/application/src/recovery_commit.rs:61–80`; `crates/application/src/ports/recovery_record.rs` (`append`) | effect tag 1–9 사용 중. `cause_event_id`는 header에서, `cause_position=None`은 commit 전이라 확정 전. read-back을 확인하는 13.18 단일 hook. |
| `crates/application/src/recovery_replay.rs:214–239,509–524,594–612,822–875`; `crates/cli/src/recovery.rs:195–249,301–336` | `gate`, `replay`, `count_pending`, `recovery-export --out`. 구조 검증과 DB에 실제 제한이 적용됐는지는 별개다. |
| `crates/application/src/services/workbench.rs:235,374,452,598,860,978,1308–1357,1469,1566,1669–1720,2472,2513,2616–2644,3079–3137,3889`; `crates/application/src/services/access.rs:291,347,382–398`; `crates/application/src/services/data_processing.rs:520–553` | `MaterialRefs`/`Fold`, 행의 가시성, 상세·목록의 두 snapshot, `WorkbenchCommandPorts`·guard·receipt. 현재 일반 receipt lookup은 멤버십 뒤이지만 자료/관리자 검사 **전**이다. 삭제에서는 순서를 바꾼다. 관리자 정책 stream 위치도 검증한다. |
| `crates/application/src/services/sharing.rs:254–296,474–486`, `ai_session.rs:1153`, `claim_drafts.rs:371–402`, `context_assembler.rs:1370–1414` (뒤 세 파일도 `crates/application/src/services/`) | S-04 직접 공유와 읽기, 요약·주장 초안의 실본문 접근과 context stream pin. UI selection만 비활성화해서는 막히지 않는다. |
| `crates/domain/src/access.rs:189–210,405–407,622–652`; `crates/application/src/services/access.rs:57`; `crates/application/src/services/attention/mod.rs:404`, `attention/items.rs:401–412` (동일 services 디렉터리) | 현재 audience에 대한 Material 알림과 기존 철회 attention. 삭제를 철회/주장 변경 attention으로 번역하지 않는다. 새 알림 범주나 외부 발송 불필요. |
| `crates/application/src/ports/persistence.rs:99–135,222–265,382`; `crates/application/src/testkit/commit_memory.rs:750`; `crates/adapters/src/pg/topic_store.rs:1691`, `crates/adapters/src/turso/topic_store.rs:521`; `crates/application/src/testkit/conformance/persistence.rs:258` | guarded snapshot·event/topic 분류·backend fold 및 공용 transcript. memory 전용 동작을 제품 계약으로 삼지 않는다(AD-12). |
| `crates/wire/src/workbench.rs:16,77,217–235,398–415,489–495`; `crates/web/src/workbench.rs:98–161,203,736–746`; `crates/server/src/main.rs:164–169,215`; `crates/adapters/src/recovery_s3.rs:539–567` | SSR server function의 세션 principal, reflected reads/coded refusal. `recording_commit`은 endpoint 미설정 시 현재 원래 port를 돌려준다. 단순히 event를 추가해서는 복구 계약을 보장할 수 없다. |
| `crates/web/src/materials.rs:310–337,364,420,876,925,1154,1201,1367`; `crates/web/src/material_forms.rs:1064–1090,2044`; `crates/web/src/form.rs:1083,1206,1882` | `SourceRecord`, 상세 읽기, `WithdrawForm`의 공용 제출/결과 불명·landing 패턴. 삭제를 withdrawal 필드에 얹지 않는다. |
| `crates/web/src/i18n.rs:18,4409,8311,8378,10949,11017`; `crates/web/src/i18n/en.rs:2719`, `ko.rs:2699` (같은 폴더) | `Msg`, `EXAMPLES`, `example_index`, en/ko. 현재 마지막 `SourceBoundaryPrivateChannel=2517`, **다음 2518**부터 순서대로 append한다. |
| `crates/server/tests/topic_workbench_access.rs:95–108,274`; `e2e/materials-screen.spec.ts:62–65,307`; `e2e/experience-gate.spec.ts:165–196,259`; `xtask/src/experience.rs:41–46,83–85,290,466` | 세션 경유 명령/읽기, 실제 S-05 region·role locator, 유실된 응답, 두 viewport·키보드 및 문구/컴포넌트 게이트. |

정책 근거(initiative 안): `architecture-ideapot-shared-context/architecture-ideapot-shared-context.md:72,81–85,129,151,164,286–288`(AD-2/4/12/15, 복구); `spec-ideapot-shared-context/open-decisions.md:13,20`(OQ-7/UX-1); `forge-ideapot-shared-context/decisions.md:445,582,592–598`(D57/81/82); `ux-ideapot-shared-context/EXPERIENCE.md:63,145,163`(S-05 source-record). `epic-audit-and-deletion/tickets.toml`의 1번은 권한·확인 중·원인 ID를 수용 조건으로 두며, 3–12번이 위 후속 범위의 소유자다.

## Tasks & Acceptance

**Execution — 각 batch의 gate가 통과한 뒤 다음 batch로 이동한다.**

1. [ ] **도메인 → golden → wire.** `crates/domain/src/{source,lib,recovery}.rs`, `crates/domain/tests/{withdrawal_golden,recovery_golden}.rs`, `crates/domain/tests/golden/`, `crates/adapters/src/{event_wire,ledger_codec}.rs`, `crates/wire/src/workbench.rs`: `MaterialDeletionRequested { schema_version, topic_id, material_id, material_version, requested_by }`를 material stream에 추가한다. `evolve`는 현재 자료 버전과 최초 요청 ID/상태를 구별한다(요청은 본문 개정이 아님). 별도 `RequestMaterialDeletion { material_id }` action; 요청자가 본문·actor·role·삭제 완료를 제출할 수 없게 한다. 기존 열람 가능 DTO와 본문 없는 진행 결과를 타입으로 구분한다. 예: 기존 `materials`는 사용 가능한 행, 별도 기본 빈 `pending_deletions`는 이미 볼 수 있는 요청 권한자의 `material_id`만; 상세는 `Available(detail) | Pending { material_id }`로 모든 호출자 전환. 일반 독자에게 행을 빼도 숨은 수량을 더하지 않는다. **Gate:** canonical 고정 bytes·저장 왕복·이전 이벤트 replay와 진행 wire 직렬화에 합성 제목/본문/해시 없음.
2. [ ] **애플리케이션·복구 효과·공용 conformance.** `crates/application/src/services/{workbench,access,sharing,ai_session,claim_drafts,context_assembler}.rs`, `crates/application/src/{recovery_commit,recovery_replay}.rs`, Code Map의 persistence·access 분류 경로를 함께 변경한다.
   - `ActorKind::Human` → 현재 토픽 membership → 자료의 토픽·가시성/채널 → 등록자 또는 현재 관리자 정책을 확인한 뒤에만 receipt/중복/append를 판단한다. ledger/policy read를 command와 읽기 서비스에 주입해 서버 산출 `can_request_deletion`을 만든다. 관리자 권한에 의존한 명령은 workspace policy version, topic membership, 선택 자료 및 읽은 공유 stream 버전/guard를 같은 batch에 고정한다. 거절 시 `ContentWrite`, effect, receipt 모두 0. 별도의 reason·actor 입력란 없음.
   - 같은 command key+digest는 저장된 결과, 같은 키/다른 digest는 거절. 다른 키의 동시 제출도 하나만 기록하도록 **자료별 공통 command guard**(principal/탭별 key와 별도 namespace, 획득 순서 고정)를 먼저 잡고 현재 상태를 다시 읽는다. 이미 진행 중이면 새 commit/append 없이 최초 결과를 반환하도록 첫 event의 command identity/receipt를 내부에서 재사용한다. 이 경로로 actor나 사적 receipt가 노출되지 않는다. 재시도 중 같은 논리 요청의 cause ID는 안정적이어야 한다(인증된 명령 identity에 바인딩); 같은 키를 재사용해 재결정할 때 새 cause를 뽑지 않는다.
   - `domain::recovery`에 새 tag **10**과 고정 shape(토픽·자료·요청자 ID, `cause_event_id`, 기록 시각; 다른 optional 필드는 없음)를 추가한다. 버전 전체에 대한 사용 금지이므로 버전은 정본 event에서 추적하고 외부 효과를 특정 버전에 한정하지 않는다. 기존 v1의 tag 1–9는 그대로 읽고, 새 tag는 구 reader가 fail-closed. 고정 legacy vector를 보존하고 all-kinds/shape/알 수 없는 tag/변조 vector를 갱신한다. `effects_of(&batch.events)` 단일 파생만 사용한다. 별도 서비스 append나 두 번째 인과 ID는 금지한다.
   - 원문 가시성(어떤 행을 알 수 있는가), 요청 권한, **현재 원문을 사용할 수 있는가**를 분리한다. 마지막 것은 한 fold predicate로 list/detail/버전, 직접 공유 preview·확정·이미 있는 공유의 원문 읽기, 주장 기록·검토·초안 채택, AI 요약·초안 입력 및 새 버전 등록에 적용한다. 진행 행은 `material_metadata`나 ContentStore 조회 **전** 만든다. 직접 본문 소비자는 반환 직전 두 번째 snapshot에서도 원문 금지를 재확인하고 재사용 쓰기·모델 admit은 해당 material stream version으로 fence한다. material stream 전용 사건은 topic membership version만으로 감지되지 않는다. 숨긴 자료 때문에 다른 주체의 attention·SSE가 달라지지 않게 현재 material audience에만 기존 `Material` invalidation을 낸다.
   - `recovery_replay.rs`: export/chain 검증은 tag 10을 이해한다. DB에 해당 cause의 요청으로 **이미 제한이 적용**됐음을 증명할 때만 skipped/적용됨. 옛 백업·고아 의도 등 증명 불가 시 8.7까지 `count_pending`/`replay`/`--require-applied`를 fail-closed로 처리하고 mixed record는 쓰기 전에 preflight한다. 새 tag를 `noop`, `MaterialWithdrawn`, 성공 0건으로 흡수하지 않는다.
   - `crates/application/src/testkit/conformance/persistence.rs`에 별도 작은 공용 삭제 시나리오를 연결하고 `crates/application/tests/persistence_conformance.rs`, `crates/adapters/tests/{pg,turso}_persistence_conformance.rs`에서 같은 transcript를 낸다. 실제 command를 recording port로 감싸 권한표, no-op/유실/서로 다른 키, 두 버전 원문, unrelated control, export decoded cause, read-back 실패·inner commit 실패, barrier로 body read와 commit 순서를 강제한 경합, stale reuse의 무전송을 검증한다. **Gate:** 세 backend의 사건 수·공개 결과·거절·effect/원인 transcript 일치, 인터럽트 export는 운영 성공과 구별된다.
3. [ ] **서버 경계.** `crates/web/src/workbench.rs`의 `submit_workbench`/reflected 및 일반 상세 server function, `crates/server/src/main.rs`, `crates/adapters/src/recovery_s3.rs`, `crates/server/tests/topic_workbench_access.rs`: 인증/CSRF·현행 command envelope·live minimum을 유지한다. 복구 기록 능력이 없는 배포의 삭제 명령은 commit 전 재시도 가능한 **코드**로 거절(다른 기능 기본값 불변); 테스트는 명시적으로 검증 가능한 record를 연결한다. 판정은 UI가 아닌 애플리케이션 진입점에서 강제. 표적 밖 거절은 없는 대상과 같고, retryable/unknown은 성공과 구별한다. 물리 삭제 endpoint/새 SSE 종류를 만들지 않는다. **Gate:** 실제 세션으로 직접 제출/읽기, 임의 topic/material/actor와 예전 command ID 재사용, recorder 미설정·장애에서 serialized HTTP/SSR/SSE 응답과 export를 비교한다.
4. [ ] **S-05·문구·브라우저.** `crates/web/src/{materials,material_forms,form,workbench,i18n}.rs`, `crates/web/src/i18n/{en,ko}.rs`, `e2e/{materials-screen,experience-gate}.spec.ts`: 기존 source-record의 보조 동작에만 요청 컨트롤을 두고 전송 전 즉시 읽기/재사용 중단 및 실삭제 미확인을 알린다. 공용 제출·focus·unknown-outcome 복구 사용. 성공 receipt만으로 완료 처리하지 말고 reflected 진행 행을 실제로 읽어 같은 `material-{id}`의 안전한 상태에 focus한다. 진행/권한 손실을 알면 열려 있던 body·버전 캐시·선택을 같은 render에 비우고 이전 generation에서 늦게 도착한 응답은 폐기한다. 일반 독자는 이후 본문·직접 사용 동작을 못 보고, 숨은 자료는 DOM·접근성 이름에도 남지 않는다. 새 문장은 en/ko와 `Msg::EXAMPLES`/index(2518부터)에 함께 넣는다. **Gate:** 두 세션·두 locale의 실제 화면, 키보드·낭독 이름/상태, 1440×900·390×844, `experience-check` 및 기존 화면 예산(예산 수치 인상 금지).

**Acceptance Criteria — 실제 S-05와 운영 export에서 판정한다.**

- **AC1 (접수): Given** 서로 다른 두 버전의 합성 Markdown과 무관한 자료를 현재 등록자 또는 해당 토픽 관리자가 S-05에서 볼 수 있다. **When** 각 역할이 독립 사례에서 요청을 확인하고 위치 이동·새로고침 후 돌아온다. **Then** 대상에만 ‘삭제 확인 중’이 남고 현재·이전 원문, 원문 재사용/개정 동작, ‘완료’는 없으며 다른 자료는 열린다. 빈 디렉터리로 받은 `recovery-export` segment를 13.18 codec으로 검증·decode하면 정본 header와 같은 cause ID 하나로 연결되고 원문·제목·내용 해시가 없다.
- **AC2 (권한): Given** 현재 일반 독자, 무관한 비구성원, 제거된 등록자/관리자와 숨은 Only-me 자료가 있다. **When** S-05를 열고 삭제 control과 직접 제출(예전 성공 command ID 포함)을 비교한다. **Then** 누구도 새 권한·비공개 이름·상태·진행 버튼을 얻지 않고 거절 전후 export head와 ledger/receipt 수가 그대로다. 공유 독자가 보던 원문은 권한자의 접수 뒤 열리지 않는다.
- **AC3 (멱등성): Given** 요청 응답이 끊기거나 두 권한자가 같은 자료 화면을 열었다. **When** 같은 요청을 확인하거나 두 탭에서 서로 다른 키로 거의 동시에 접수한다. **Then** 새로 연 S-05에 동일한 한 진행 결과만 있고 정상 commit의 export/ledger에 유일한 논리 원인 하나만 있다. 바꿔치기한 payload의 거절은 다른 자료를 막지 않는다.
- **AC4 (경합·재사용): Given** 다른 세션의 과거 버전 읽기·공유 preview·자료 선택이 진행 중이다. **When** 삭제 commit을 최종 권한 재확인/재사용 admission보다 앞에 두고 대기 중인 읽기·전송을 재개한다. **Then** S-05의 열린 본문·예전 응답이 새 화면에 돌아오지 않고, 직접 입력을 선택했던 공유/AI·주장 작업은 해당 원문을 반환·전송·기록하지 않는다. 타 자료는 계속 이용 가능하다. 먼저 전달 완료한 본문의 회수로 판정하지 않는다.
- **AC5 (실패 방향): Given** 외부 기록 미구성·쓰기/확인 실패 또는 선기록 성공 후 DB 실패를 각각 주입한다. **When** S-05에서 요청하고 다시 읽은 뒤 복구 export를 검사한다. **Then** 접수·완료로 표시되지 않으며 원래 DB 상태가 유지된다. 확인되지 않은 외부 append를 성공으로 보고하지 않고, 확인된 고아 의도가 있는 경우 export는 제한만 담으며 해당 제한이 없는 복구본의 `recovery-check --with-db --require-applied`는 읽기를 허용할 성공 판정을 내리지 않는다. 정상 접수 뒤 응답만 유실된 경우에는 AC3으로 수렴한다.
- **AC6 (경험): Given** ko/en 각각의 데스크톱·좁은 화면에서 키보드로 S-05를 연다. **When** 요청 전 안내→확인→진행 행으로 이동하고 새로고침한다. **Then** 동작 대상과 ‘아직 삭제가 확인되지 않음’을 화면/접근성 이름·상태로 구별하고, 사라진 버튼이나 보호 본문에 focus가 남지 않는다. 다른 자료의 동일 이름 버튼과 구별되고 화면 경험 게이트가 통과한다.

## Implementation Notes


- Batch 1 (domain/golden/wire) edited, not yet compiled or run: `MaterialDeletionRequested` + `decide_request_deletion`/`MaterialState.deletion_requested`, recovery tag 10 (replay fails closed), stored-JSON codec, wire `RequestMaterialDeletion`/`pending_deletions`/`MaterialReadWire`. Deviations: `MaterialReadWire` is only defined (the ~200 `material()` callers convert in batch 2/4 where `Pending` is produced); the service's `RequestMaterialDeletion` arm returns `Unavailable` until batch 2; the old `all_kinds` vector is kept byte for byte as `legacy_kinds` and `all_kinds` now holds tags 1–10; the source golden is read at run time (`IDEAPOT_UPDATE_GOLDEN=1`) because the hex file does not exist yet.
- Batch 2 (application/recovery/conformance) edited, not yet compiled or run: new `services/material_deletion.rs` (judge person → material → registrant/administrator before any receipt; per-material guard; first result replayed; cause id derived from the command), `AccessReadPort::sharing_administrators`, fold predicate `MaterialRefs::text_blocked` (also makes the material `unavailable()`/`excluded()`), pending list/detail (`material_read[_reflected]`, `pending_deletions`, `can_request_deletion`), sharing/AI/citation/revision blocks, replay tag 10 = skipped only when the ledger holds the named request (else `Unsupported`, preflighted), `material_deletion` conformance + `tests/material_deletion.rs`. Deviations: the web server functions still call `material()` (a blocked material is `NotFound` there) until batch 3/4 switch them to `material_read`; `allowed_materials` stays the visibility set, blocking is the separate `text_blocked`/`usable_material` predicate; the PG conformance harness gained a third fixture principal; `xtask conformance` also compares the `.material-deletion` transcript.
- Batch 3 (server boundary) edited, not yet compiled or run: `CommitPort::records_restrictions()` (true only for `RecordingCommitPort`) makes the application entry refuse the request with the retryable `Unavailable` before any write when no verified record is attached (judged after the person, so refused callers still get `NotFound`; other commands unchanged); new server functions `read_workbench_material_state[_reflected]` returning `MaterialReadWire`; tests `crates/server/tests/material_deletion_access.rs` (authority matrix, no-leak, record failure and retry) and `material_deletion_unrecorded_access.rs`. Deviation: the existing `read_workbench_material[_reflected]` keep returning `MaterialDetailWire` (a blocked material is `NotFound` there) so their ~25 callers stay valid; batch 4 switches the S-05 screen to the `_state_reflected` read. No new SSE kind: the existing `Material` invalidation (batch 2 notification arm) is the routing.
- Batch 4 (S-05 UI, i18n, e2e) edited, not yet compiled or run: `Msg` 2518–2526 (en/ko, `EXAMPLES`, `example_index`); `Landing::MaterialDeletionRequested` resolved by the progress row; `DeleteSpec`/`DeleteRequestForm` (no field, danger confirm, impact note before sending, offered only on `can_request_deletion`); an always-mounted `MaterialSlot` per material so the focus wait survives the record turning into the title-less `PendingDeletionRecord` at the same `material-{id}` anchor; the body read moved to `read_workbench_material_state_reflected` and a `Pending` answer drops the open body like a failure; `e2e/material-deletion.spec.ts` (two tests; README counts now 108 spec files, 105 baseline, 358 tests). Deviations: the whole-surface `experience-gate.spec.ts`/`xtask/src/experience.rs` gates are not extended with the new states; the opener leaves the focus on itself (the form has no field), and a lost answer followed by a reload shows the progress row rather than the unconfirmed form because the record has already stopped being a source-record.
- Batch 4 review fixes (web/e2e, not compiled or run): stale/experience-gate interceptors follow `read_workbench_material_state_reflected`; a body read answering `Pending` makes the record the progress row at once (`BodyRead.deletion_pending`); a retained request with an unknown outcome is settled when the progress row arrives (`FormModel::confirmed_by_read`, focus lands on the row); the impact sentence is the confirm button's `submit_note`; `material-deletion.spec.ts` is now five tests (lost answer asserts focus, no retry control and nothing held in the work mode; topic administrator; keyboard en/ko at 320/390/719/1280px; README 361 tests) and the Playwright services receive `TRACER_SCOPE_ADMIN_PASSWORD`.

## Plan Change Log

- 2026-12-16 — epic의 8.1 권한 질문을 사용자 결정으로 닫았다: “who may request deletion of the original text: the material's registrant and the topic's administrator; read permission or withdrawal permission alone is not enough.” 등록자만 허용하는 기존 철회 판정 또는 읽기 가능 여부로 대체하지 않는다. Keep: 기존 사적 자료 발견 금지, D81 복구 gate와 D82 실삭제 확인 전 완료 금지.

## Review Triage Log

Lens81Authority (authority, privacy, atomicity, blocking completeness) and Lens81Surface (UI, e2e, stack, tests): 14 findings, all accepted and patched in one round, none declined.

| # | Finding | Decision |
|---|---|---|
| 1 | Blocker: a received share could return deleted text when the deletion committed during the read | Patched: the final snapshot drops a share whose text is blocked; tested with a deletion between the two reads |
| 2 | Nested guard slots deadlocked with a pool of one | Patched: one per-material guard; tested with a fake that grants one slot at a time |
| 3 | A duplicate command key was not bound to the result it acknowledged | Patched: receipt-only binding with no extra event or effect; reuse for another material is a conflict |
| 4, 5 | A new objection or citation could still reference blocked material, and the error revealed the pending state | Patched: both are `NotFound`, the same as a nonexistent id |
| 6 | Pending rows used an administrator set read before the final snapshot | Patched: the policy is read again for the final snapshot; tested with a grant revoked between reads |
| 7 | Titles of deleted inputs still reached shared summaries, client reviews and impact descriptions | Patched with tests at the three sites |
| 8 | A deletion produced a withdrawal attention item | Patched: deletion stays out of the withdrawal and access-loss calculation |
| 9 | S-05 read endpoint changed but two specs still intercepted the old one | Patched: stale and experience-gate specs |
| 10 | A pending body read left the old record beside 'unavailable' | Patched: the body-free row replaces it at once |
| 11 | A lost response left the form store unconfirmed with no retry and no focus | Patched: the reflected pending row settles the request and takes focus; tested without a reload |
| 12 | The impact warning was not the confirm button's description | Patched through the form shell's submit note |
| 13 | Browser tests covered only the registrant, English and pointer clicks | Patched: an independent administrator, keyboard confirmation in en and ko at four widths |

Declined: none. Residual: the e2e stack now provisions a recovery bucket with the shared root key (the single RustFS key); dependent copies (AI summaries, projections, caches) are blocked from use but not located or removed (8.3-8.8); the recovery effect replays as a proof only (8.7).

## Auto Run Result

**Built (four gated batches plus one review patch round).**
- **Domain and recovery:** a body-free `MaterialDeletionRequested` event, recovery effect tag 10 in the same atomic batch, goldens, replay that fails closed unless the ledger holds the request.
- **Application:** registrant and topic-administrator authorization with refusals indistinguishable from not-found, idempotent command with a first-result replay, immediate blocking of reads and reuse (sharing, AI, citations, objections, delivery, summaries, provenance), refusal when no verified recovery record exists.
- **Surface:** the S-05 request control, confirmation, body-free pending row, `Msg` 2518-2526 in English and Korean, e2e `material-deletion.spec.ts` (5 tests), and the e2e Compose stack's recovery bucket; inventory 108 spec files, 105 baseline, 361 tests per stack.

**Verification (after the last edit):** workspace clippy and wasm clippy; every test target with `--no-fail-fast`; PG and Turso persistence conformance; `xtask verify` and `experience-check`; e2e typecheck and helper check; focused and full e2e on both stacks (see the commit).

## Design Notes

**선기록은 성공 영수증이 아니다.** 예: 사건 `E`의 효과가 먼저 확인되고 바로 다음 DB commit이 실패하면 외부에는 `E`가 있을 수 있지만 S-05는 여전히 미접수다. export 실패를 DB 성공으로 덮거나, 반대로 고아 의도를 삭제하거나, 새 원인 ID로 자동 재시도하지 않는다. 복구의 안전 방향은 과소 제한이 아니라 과잉 제한이다. 기존 gate의 구조적 chain 성공만으로 복구본을 개방하지 않는다. 완전한 재적용은 8.7의 별도 증명이다.

**상태는 문자열 sentinel이 아니다.** `Pending` 응답에 `body: ""`, 가짜 제목이나 직전 `MaterialWire`를 실어 숨기는 방식은 빈 원문과 구별되지 않고 SSR·읽기 지연 때 누출된다. 진행 상태는 ledger에서 재구성하며 복구 저장소 내부 상태를 제품 화면으로 가져오지 않는다. 브라우저가 이미 받은 데이터의 강제 회수와 서버가 다음 사용을 차단하는 것을 구별한다.

## Verification

구현자가 각 batch에서 실행할 검증이며 이 계획의 실행 결과가 아니다. A8에 따라 실제 package·feature·backend 연결을 확인하고 원래 종료 코드·실행 환경·시간·run-owned 로그를 남긴다.

- 도메인 새 canonical/기존 legacy decode와 `cargo test -p ideapot-domain --test recovery_golden`; 새 source golden과 저장 codec의 양방향도 확인한다.
- 같은 이름의 새 `material_deletion` 사례만 선택: `cargo test -p ideapot-application --test persistence_conformance material_deletion`; `cargo test -p ideapot-adapters --features pg --test pg_persistence_conformance material_deletion`; `cargo test -p ideapot-adapters --features turso --test turso_persistence_conformance material_deletion`. 각 명령이 실제 사례를 실행했는지 확인하고 transcript를 비교한다. 실제 PG와 격리된 Turso 사용; 미설정에 따른 skip은 증거가 아니다.
- 서버의 `topic_workbench_access`에서 새 기능 사례를 실행한다. 별도 합성 운영 fixture로 `recovery-export --out`의 빈 출력 디렉터리에서 segment bytes를 검사하고, 낡은 DB의 `recovery-check --with-db --require-applied` 실패와 정본의 성공을 구분한다. S-05와 같은 자료·cause를 대조하되 외부 저장소 endpoint/secret은 보고하지 않는다.
- `cargo xtask experience-check`; 기존 e2e harness의 `materials-screen.spec.ts` 새 삭제 사례와 `experience-gate.spec.ts`의 topic-evidence 조건을 실행한다. en/ko·두 viewport·권한별 DOM, 유실된 응답과 두 번째 탭의 과거 읽기 결과까지 확인한다.
