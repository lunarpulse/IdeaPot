---
title: '여는 정리: topic 명령 Ports 묶음 통합'
type: 'refactor'
ticket: '2'
created: '2026-11-04'
status: 'built'
baseline_revision: '21739260a4437cb3697a93bcd148271ce6bb7b20'
route: 'full'
route_source: 'auto'
risk: 'low'
review: 'quick'
review_source: 'pinned'
lenses_ran: []
review_loop_iteration: 0
followup_review_recommended: false
context:
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/epic-client-relay/tickets.toml'
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/epic-officialization-and-impact/story-refactor-sweep-plan.md'
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/epic-officialization-and-impact/story-opening-cleanup-plan.md'
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/deferred-work.md'
warnings: ['oversized']
deferred: []
---

<intent-contract>

## Intent

**Problem:** topic 범위 명령 다섯 모듈이 필드·타입·derive가 똑같은 port 묶음을 각자 정의한다: `OfficializationPorts`(`services/official.rs:37`), `ExecutionPorts`(`execution.rs:100`), `ReconsiderationPorts`(`reconsideration.rs:117`), `ScopeObjectionPorts`(`scope_objection.rs:86`), 엔트리 1의 `ClientRelayPorts`(`client_relay.rs:70`). 다섯 모두 `#[derive(Clone, Copy)] pub struct …<'a> { pub commit: &'a dyn CommitPort, pub reads: &'a dyn WorkbenchReadPort, pub ids: &'a dyn IdPort, pub clock: &'a dyn ClockPort }`다. 모두 5.11 `topic_command` prelude를 쓴다. web에도 같은 본문의 builder가 다섯 벌 있다. 5.11은 공개 이름 변경이 넓다는 이유로 이 통합을 미뤘다(`story-refactor-sweep-plan.md:134,146`, `deferred-work.md:203-205`). 그대로 두면 엔트리 3–8의 중계 명령도 이 규약을 계속 복사한다.

**Approach:** `services/topic_command.rs`에 `TopicCommandPorts<'a>` 하나를 둔다. 필드·타입·derive는 지금과 같다. 다섯 struct와 그 re-export를 지우고, application·testkit·tests·web의 모든 호출부를 새 이름으로 한 번에 옮긴다. web의 다섯 builder는 `crate::command::topic_command_ports()` 하나로 합친다. 동작·바이트·문구·테스트 수는 바뀌지 않는다.

## Boundaries & Constraints

**Always:**

- 이름 표기. `[E2]`는 이 계획이 만드는 이름이다(`TopicCommandPorts`, `topic_command_ports`). `[E1]`은 엔트리 1(`story-client-relay-tracer-plan.md`)이 작업 트리에 만든 이름이고, 최종 이름이다(`ClientRelayPorts`, `pose_client_question`, `record_client_answer`, `crates/web/src/client_relay.rs`의 `ports()`). 엔트리 3(`story-context-changing-statement-plan.md`)은 승인됐지만 아직 만들어지지 않았다. 이 계획은 엔트리 3의 이름을 쓰지도 바꾸지도 않는다. 엔트리 3은 이 계획이 끝난 뒤 `record_client_answer(&TopicCommandPorts, …)` 서명 위에 구현된다(그 계획의 `[E2]` 묶음이 이것이다). 표시가 없는 이름은 HEAD `4b4b382`에 있다.
- 공유 struct(`services/topic_command.rs`, 기존 helper 위):

  ```rust
  /// The ports a topic-scoped command (officialization, executions,
  /// reconsideration, participation-scope objections, the client relay)
  /// reads and commits through.
  #[derive(Clone, Copy)]
  pub struct TopicCommandPorts<'a> {
      pub commit: &'a dyn CommitPort,
      pub reads: &'a dyn WorkbenchReadPort,
      pub ids: &'a dyn IdPort,
      pub clock: &'a dyn ClockPort,
  }
  ```

  필드 순서·이름·trait object 타입(기본 object lifetime `'a`)·`Clone, Copy`는 지금 다섯 struct와 같다. 생성자·method·trait impl·`Default`는 더하지 않는다. 모듈 doc 첫 문단에 "and the one ports bundle they share"를 더한다.
- 가시성. `services/mod.rs:35`의 `mod topic_command;`를 `pub(crate) mod topic_command;`로 바꾼다. 그래야 `lib.rs`가 `pub use services::topic_command::TopicCommandPorts;`로 내보낼 수 있다. 기존 helper(`invalid`·`person`·`member_snapshot` 등)는 `pub(super)` 그대로다. `lib.rs`에서는 다섯 옛 이름을 re-export 목록(`lib.rs:193,203,227,233,239`)에서 지우고, 새 이름은 `services::topic_command`에서 한 줄로 내보낸다.
- 서비스(시그니처의 타입 이름만 바뀐다. 본문·호출 순서·`_guard` binding은 그대로다):
  - `official.rs:112,127` 서명, `:131-136` destructure(`let TopicCommandPorts { commit, reads, ids, clock } = *ports;`)
  - `execution.rs:259,404,436,554,585,659,700`
  - `reconsideration.rs:170,184`
  - `scope_objection.rs:240,330,345,427,442,541`(`acceptance` 포함)
  - `client_relay.rs:256,324,339,396,411`
  - 다섯 파일 모두 `use super::topic_command::{…, TopicCommandPorts}`로 가져오고, 쓰지 않게 된 `ClockPort`·`IdPort` import를 정리한다(컴파일러 경고가 알려 준다).
- 확장 규칙(Design Notes). 공유 struct에는 필드를 더하지 않는다. 어떤 topic 명령이 다섯 port 밖의 port를 정말로 필요로 하면, 그 명령만의 struct가 공유 묶음을 필드로 담는다(`{ topic: TopicCommandPorts<'a>, extra: &'a dyn X }`). 아니면 별도 인자로 받는다. 지금 다섯 명령은 모두 네 필드를 다 쓰고 그 밖의 port는 쓰지 않는다. 본문 쓰기는 `CommitBatch.content_writes`로 가고, 재논의 반응 `reconsideration::react`는 port를 받지 않는다. 그래서 이 엔트리에는 확장이 없다.
- web builder. `crates/web/src/command.rs`에 아래를 더한다. 본문은 지금 다섯 builder와 같고, `?` 판정 순서(commit → reads)와 문구 `"unavailable"`도 같다.

  ```rust
  #[cfg(feature = "server")]
  pub(crate) fn topic_command_ports(
  ) -> Result<ideapot_application::TopicCommandPorts<'static>, ServerFnError>
  ```

  `execution.rs:40-55`, `scope_objection.rs:24-39`, `client_relay.rs:28-43`의 `fn ports()`와 `official.rs:69-81`, `reconsideration.rs:25-37`의 inline 묶음을 지운다. 호출은 원래 자리(모두 `principal()` 해결 **뒤**)에서 `crate::command::topic_command_ports()?`로 한다. 위치는 `execution.rs:141,164,186`, `scope_objection.rs:69,91`, `client_relay.rs:109,130`, `official.rs:70`, `reconsideration.rs:26`이다. `app_state()` 호출 시점과 오류 우선순위가 지금과 같다.
- 테스트·testkit. 바뀌는 것은 타입 이름, `use` 목록, fully-qualified 경로(`ideapot_application::ScopeObjectionPorts` → `ideapot_application::TopicCommandPorts`)뿐이다. fixture helper 이름(`ports`·`scope_ports`·`execution_ports`)과 본문, struct literal 필드, `..ports` 갱신 문법(`conformance/persistence/execution.rs:287-290,321-324`)은 그대로 둔다. testkit은 `crate::TopicCommandPorts`로 가져온다.
- 한 `use` 목록이나 한 fn 안의 `use` 블록에서 옛 이름 둘 이상이 같은 새 이름이 되면 하나만 남긴다(E0252). 그런 곳은 다음과 같다:
  - `tests/attention.rs:36,38`, `execution.rs:33,36`, `execution_freeze.rs:42,45,47`, `impact_review.rs:41,43`, `reconsideration.rs:41,44,46`, `scope_objection.rs:33,44,46`(`:33`은 `services::scope_objection::{…}` 하위 경로에서 빼고 루트 목록 하나로 합친다)
  - `conformance/persistence/scope_objection.rs:25,40`, `officialization.rs:1270,1275`
- 지금 수와 같아야 하는 것: 모든 명령의 판정 순서·오류 문구·digest 바이트·이벤트·expected·guard, PG/Turso 읽기 수, HTTP 응답·DOM·SSE·wire, 테스트 이름·단정·수, e2e 등록(`--list`), memory conformance transcript.
- `deferred-work.md:203-205` 항목에 `resolved:` 줄을 하나 더한다(Korean, 구현일, `TopicCommandPorts`·`topic_command_ports`, 옛 이름 검색 0건). 기존 문장은 지우지 않는다.

**Never:**

- 옛 이름의 alias(`pub type ExecutionPorts<'a> = TopicCommandPorts<'a>`, `use … as ExecutionPorts`), 옛 경로의 re-export, `#[deprecated]`, 호환 wrapper를 남기지 않는다.
- 공유 struct에 `Option` 필드나 명령별 필드를 더하지 않는다. 다른 필드를 가진 port 묶음은 합치지 않는다: `StopSharingPorts`(`reads: Arc`), `AgreementCommandPorts`, `AttentionCommandPorts`·`SharingPolicyCommandPorts`(`ledger`), `AiSessionCommandPorts`·`ExpertRequestPorts`(`reader`), `ArtifactLinkPorts` 등.
- `topic_command` helper(`member_snapshot(commit, reads, …)` 등)와 모듈별 `replayed`·`commit_judged`·`new_content`의 서명·본문은 바꾸지 않는다.
- 테스트 추가·삭제·이름 변경, 단정 수정, `Recording` spy 통합(deferred-work `:215-217`), 새 `#[allow(...)]`, `serde_json::Value`, golden `.hex`·migration·wire·domain·adapters·server·e2e 변경을 하지 않는다.
- 엔트리 1·3 계획 파일과 frozen 계약은 고치지 않는다.

## I/O & Edge-Case Matrix

| Scenario | Input / State | Expected Output / Behavior | Error Handling |
|----------|--------------|---------------------------|----------------|
| 다섯 명령 정상 경로 | 공식화·실행 3종·무변경 확인·이의 2종·중계 2종 | 정리 전과 같은 batch·receipt·digest·이벤트 바이트 | 없음 |
| prelude 거부 | 사람 아님·잘못된 id·비구성원·비관련·같은 command replay | 정리 전과 같은 순서의 같은 `WorkbenchError`(문구 포함), replay는 권한 판정 뒤에만 | 기존 문구 그대로 |
| web 포트 없음 | `topic_commit` 또는 `workbench_read`가 `None` | principal 판정 뒤 `ServerFnError("unavailable")`(commit을 먼저 본다), 없는 principal은 그보다 앞서 `not found` | 기존 문구 그대로 |
| 테스트 spy·fault 포트 | `Recording`·pinned·fault reads와 `..ports` 갱신 | 같은 port 호출 기록·같은 실패 | 기존 단정 그대로 |
| conformance | memory·PG·Turso | transcript가 정리 전과 바이트 동일 | 없음 |

</intent-contract>

## Code Map

행 번호는 작업 트리(엔트리 1 미커밋) 기준이다. baseline이 정해진 뒤 구현자가 다시 검색한다. 옛 이름은 **26개 파일에 130번** 나온다(`ExecutionPorts` 40, `OfficializationPorts` 37, `ScopeObjectionPorts` 24, `ClientRelayPorts` 17, `ReconsiderationPorts` 12). 5.11의 "20개 파일 115곳"은 엔트리 1 전 HEAD의 줄 단위 수(22개 파일 113줄)를 어림한 값이다. server·adapters·domain·wire·xtask·e2e에는 하나도 없다.

| 파일 | 번 | 행 |
|---|---:|---|
| `crates/application/src/services/topic_command.rs` | 0 | 새 struct·doc |
| `crates/application/src/services/mod.rs` | 0 | `:35` 가시성 |
| `crates/application/src/lib.rs` | 5 | 193, 203, 227, 233, 239 |
| `…/services/official.rs` | 4 | 37(정의), 112, 127, 131 |
| `…/services/execution.rs` | 8 | 100(정의), 259, 404, 436, 554, 585, 659, 700 |
| `…/services/reconsideration.rs` | 3 | 117(정의), 170, 184 |
| `…/services/scope_objection.rs` | 7 | 86(정의), 240, 330, 345, 427, 442, 541 |
| `…/services/client_relay.rs` [E1] | 6 | 70(정의), 256, 324, 339, 396, 411 |
| `…/testkit/conformance/persistence/client_relay.rs` [E1] | 3 | 26, 243, 267 |
| `…/testkit/conformance/persistence/execution.rs` | 9 | 18, 120, 147, 287, 321, 370, 565, 593, 620 |
| `…/testkit/conformance/persistence/officialization.rs` | 9 | 170, 234, 440, 467, 491, 1270, 1275, 1446, 1471 |
| `…/testkit/conformance/persistence/scope_objection.rs` | 5 | 25, 40, 252, 279, 301 |
| `crates/application/tests/agreement.rs` | 1 | 1350 |
| `…/tests/attention.rs` | 7 | 36, 38, 3047, 3176, 3202, 3272, 3273 |
| `…/tests/client_relay.rs` [E1] | 5 | 32, 256, 257, 575, 576 |
| `…/tests/execution.rs` | 7 | 33, 36, 418, 619, 620, 776, 777 |
| `…/tests/execution_freeze.rs` | 9 | 42, 45, 47, 412, 413, 778, 985, 986, 1145 |
| `…/tests/impact_review.rs` | 7 | 41, 43, 871, 897, 898, 3114, 3115 |
| `…/tests/officialization.rs` | 5 | 34, 476, 477, 679, 1046 |
| `…/tests/premise_links.rs` | 2 | 37, 570 |
| `…/tests/reconsideration.rs` | 9 | 41, 44, 46, 590, 706, 707, 2164, 2431, 2470 |
| `…/tests/scope_objection.rs` | 9 | 33, 44, 46, 299, 300, 644, 665, 784, 785 |
| `…/tests/wording_refinement.rs` | 2 | 34, 438 |
| `crates/web/src/command.rs` | 0 | 새 `topic_command_ports` |
| `crates/web/src/execution.rs` | 2 | 41, 43(builder `:40-55`), 호출 141, 164, 186 |
| `crates/web/src/scope_objection.rs` | 2 | 25, 27(builder `:24-39`), 호출 69, 91 |
| `crates/web/src/client_relay.rs` [E1] | 2 | 29, 31(builder `:28-43`), 호출 109, 130 |
| `crates/web/src/official.rs` | 1 | 70(inline `:69-81`) |
| `crates/web/src/reconsideration.rs` | 1 | 26(inline `:25-37`) |
| `_bmad-output/initiative-ideapot-shared-context/deferred-work.md` | — | `:203-205` resolved 줄 |

## Tasks & Acceptance

**Execution:**

- [x] 0. 정리 전 기준을 baseline에서 **측정**해 Implementation Notes에 적는다. 숫자를 지어내거나 옮겨 적지 않는다.
  - 기준은 엔트리 1 gate 수다. 참고값은 엔트리 1 Implementation Notes에 있는 domain 417, web(server) 255, e2e `--list` `Total: 104 tests in 41 files`다. 엔트리 1 Auto Run Result의 workspace_test 수가 있으면 그것과 대조한다. 측정값과 다르면 측정값을 쓴다.
  - 측정할 것:
    - workspace 테스트 이름 multiset
    - 테스트 소스의 단정 줄 multiset
    - `git grep -c '#\[allow(' -- crates xtask`의 합과 파일별 수
    - memory conformance transcript
    - e2e `--list`
- [x] 1. `services/topic_command.rs`, `services/mod.rs`, `lib.rs` -- `TopicCommandPorts`, `pub(crate) mod`, re-export 교체 -- 공유 묶음 하나와 공개 경로 하나.
- [x] 2. `services/{official,execution,reconsideration,scope_objection,client_relay}.rs` -- 정의 삭제, 서명·destructure 타입 교체, import 정리 -- 다섯 사본 제거.
- [x] 3. `testkit/conformance/persistence/{client_relay,execution,officialization,scope_objection}.rs`, `tests/` 11개 파일 -- 타입·import 교체, 중복 import 정리 -- clean cutover.
- [x] 4. `crates/web/src/command.rs` + web 다섯 파일 -- `topic_command_ports` 하나로 합치고 같은 자리에서 호출 -- builder 사본 제거.
- [x] 5. `deferred-work.md` -- resolved 줄.
- [x] 6. 아래 Verification을 실행하고, 실행한 명령·exit·수를 Implementation Notes에 적는다.

**Acceptance Criteria:**

- Given 정리 뒤 소스, when `git grep -n -w -E '(Officialization|Execution|Reconsideration|ScopeObjection|ClientRelay)Ports' -- crates xtask e2e README.md`를 실행하면, then 출력이 없다. `git grep -n 'struct TopicCommandPorts'`는 `services/topic_command.rs` 한 줄이고, `git grep -n 'TopicCommandPorts {' -- crates/web`는 `command.rs` 한 줄이다.
- Given baseline, when 정리 뒤 같은 명령으로 측정하면, then 다음이 모두 정리 전과 같다(`cmp` exit 0):
  - workspace 테스트 수와 이름 multiset
  - 단정 줄 multiset
  - memory conformance transcript
  - e2e `--list`
  - `#[allow(` 합·파일별 수
- Given baseline, when 아래 diff guard를 보면, then 모두 출력이 없다:
  - `git diff <baseline> --stat -- '*.hex' crates/domain crates/wire crates/adapters crates/server xtask e2e`
  - `git diff <baseline> -- crates | grep -E '^\+.*(serde_json::Value|#\[allow\(|#\[deprecated|pub type \w+Ports)'`
  - `git diff <baseline> -- crates | grep -E '^\+.*\bas (Officialization|Execution|Reconsideration|ScopeObjection|ClientRelay)Ports\b'`
- Given 바뀐 테스트·testkit 파일, when diff를 보면, then 바뀐 줄은 `use` 목록, 타입 이름, fully-qualified 경로뿐이다. `#[test]`·`#[tokio::test]`·`assert*`·`panic!`·`expect(` 줄은 바뀌지 않는다.

## Implementation Notes
- 2026-11-04 구현. baseline `21739260a4437cb3697a93bcd148271ce6bb7b20`의 옛 이름 검색을 다시 실행했다: **26개 파일, 130회**(`ExecutionPorts` 40, `OfficializationPorts` 37, `ScopeObjectionPorts` 24, `ClientRelayPorts` 17, `ReconsiderationPorts` 12). 로그 `before-old-names.log`에 실제 파일·행을 보존했다.
- `TopicCommandPorts` 하나를 `services/topic_command.rs`에 두고 루트에서 한 번 공개했다. 다섯 서비스의 정의·옛 공개 경로를 삭제하고 application/testkit/테스트 호출부를 전환했다. web builder는 `command.rs::topic_command_ports` 하나이며 principal 이후 원래 위치에서 호출한다. 필드 순서·trait lifetime·`Clone, Copy`, commit→reads 오류 우선순위와 `"unavailable"`을 보존했다. `deferred-work.md`에 resolved 줄을 추가했다. 새 테스트·golden·호환 alias는 없다.
- 증거 디렉터리: `/tmp/ideapot-e6-2-ports-20261104/`. 아래 로그는 전체 stdout/stderr를 보존한다. Cargo Finished와 각 test result의 시간으로 빌드와 실행을 구분한다. 첫 cargo 전에 지정된 target/sccache 세 변수를 확인했다. Eval에는 상속 변수가 없어 **지정된 동일 값만** 복구했고 `RUST_LOG` 제거, `RUST_BACKTRACE=1`을 적용했다. 루트 `target/`는 마지막에도 없다.
- 정리 전 모든 crate를 하나씩 실행한 실측과 정리 후 같은 명령의 실측:

| package (`cargo test -p …`) | before passed | after passed | before / after 초 | 로그 |
|---|---:|---:|---|---|
| ideapot-kernel | 18 | 18 | 0.95 / 0.17 | `before-ideapot-kernel.log`, `after-ideapot-kernel.log` |
| ideapot-wire | 103 | 103 | 4.57 / 0.66 | 같은 package 이름 로그 |
| ideapot-domain | 417 | 417 | 6.10 / 0.67 | 같은 package 이름 로그 |
| ideapot-application | 723 | 723 | 29.71 / 34.59 | 같은 package 이름 로그 |
| ideapot-adapters (기본 feature) | 26 | 26 | 11.92 / 6.65 | 같은 package 이름 로그 |
| ideapot-server | 68 | 68 | 1216.18 / 778.70 | `before-ideapot-server-retry.log`, `after-ideapot-server.log` |
| ideapot-web **`--features server`** | 255 | 255 | 28.80 / 23.47 | `before-web-server.log`, `after-ideapot-web.log` |
| ideapot-daemon | 0 | 0 | 54.31 / 25.79 | 같은 package 이름 로그 |
| ideapot-cli | 12 | 12 | 36.44 / 30.55 | 같은 package 이름 로그 |
| xtask | 33 | 33 | 40.31 / 30.22 | `before-xtask.log`, `after-xtask.log` |
| 개별 명령 합 | **1655** | **1655** | — | 각 명령 exit 0 |

- 이름 목록도 각 package에 위와 같은 feature를 붙여 `cargo test -p … -- --list`로 하나씩 측정했다(whole-workspace `--list` 실행 없음). `before-list-*.log`·`after-list-*.log`를 정렬한 **1657개 등록 이름 multiset**(ignored 포함)은 `cmp-names.log` exit 0이다. 각 list 명령도 exit 0이다. workspace feature 통합은 개별 package 기본 feature보다 adapter 테스트 **99개**를 더 실행한다. 실제 `cargo test --workspace`는 **1754 passed**, exit 0, 293.66초(`workspace-tests.log`)이며 baseline에 커밋된 엔트리 1 Auto Run Result의 **1754**와 같다. 통합 feature의 before runtime/name 전체를 새로 측정했다고 주장하지 않는다. 오케스트레이터 지시로 별도 baseline checkout 없이 이 구분을 기록하고 최종 통합 수 대조를 오케스트레이터 gate에 맡긴다.
- 불변성 비교: `git grep -h -E '#\[(tokio::)?test|assert(_eq|_ne)?!|panic!|should_panic' -- crates`를 정렬한 **14320줄**, `git grep -c '#\[allow(' -- crates xtask`의 **25개 파일·합 31→31**, memory transcript **7453 bytes**, Playwright **104 tests / 41 files→104 tests / 41 files**는 모두 before/after `cmp` exit 0(`cmp-{asserts,allows,memory,playwright}.log`). Playwright는 파일 좌표만 정규화했다. PG와 Turso after transcript도 baseline memory와 각각 `cmp` exit 0(`cmp-pg-memory.log`, `cmp-turso-memory.log`).
- 테스트·testkit와 다섯 서비스의 본문은 import·타입 이름·삭제된 중복 struct·공백만 정규화하여 baseline과 동일함을 확인했다. diff의 `#[test]`·`#[tokio::test]`·assert·panic·`.expect(` 변경 줄은 0건이다. fixture helper 이름·필드·`..ports`·guard binding과 helper 본문은 그대로다.
- 소스 범위 old-name guard는 출력 없음(exit 1, 정상 no-match), `struct TopicCommandPorts`는 소스 한 줄, web literal은 `command.rs` 한 줄이다. 문서까지 포함한 bare `git grep 'struct TopicCommandPorts'`는 frozen 계약의 예시/명령도 찾으므로 구현 개수는 `-- crates xtask`로 확인했다. 금지 경로 diff, 새 allow/Value/deprecated/Ports alias/옛 이름 as-alias guard 모두 출력 없음. 로그: `guard-old-names.log`, `guard-single-source-struct.log`, `guard-single-web.log`, `guard-forbidden-paths.log`, `forbidden-additions.txt`, `old-aliases.txt`, `diff.log`.

| 추가 검증 명령 | exit | 초 | 로그·결과 |
|---|---:|---:|---|
| `cargo metadata --no-deps --format-version 1` | 0 | 0.06 | `metadata.log`, package 이름 확인 |
| `cargo fmt --all` / `cargo fmt --check` | 0 / 0 | 1.14 / 1.10 | `fmt.log`, `fmt-check.log` |
| `cargo check --workspace --all-targets --features ideapot-adapters/pg,ideapot-adapters/turso` | 0 | 46.67 | `workspace-check.log` |
| `cargo clippy --workspace --all-targets --features ideapot-adapters/pg,ideapot-adapters/turso -- -D warnings` | 0 | 50.05 | `workspace-clippy.log` |
| `cargo clippy -p ideapot-web --features web --target wasm32-unknown-unknown -- -D warnings` | 0 | 9.68 | `wasm-clippy.log` |
| `IDEAPOT_CONFORMANCE_REPORT=… cargo test -p ideapot-application --test persistence_conformance` before / after | 0 / 0 | 0.32 / 0.28 | `before-memory.log`, `after-memory.log`, 각 1 passed |
| `DATABASE_URL=postgres://postgres:postgres@127.0.0.1:55434/postgres IDEAPOT_CONFORMANCE_REPORT=… cargo test -p ideapot-adapters --features pg --test pg_persistence_conformance -- --ignored` | 0 | 124.90 | `pg-conformance.log`, 1 passed |
| `IDEAPOT_CONFORMANCE_REPORT=… cargo test -p ideapot-adapters --features turso --test turso_persistence_conformance` | 0 | 83.10 | `turso-conformance.log`, 7 passed |
| `npx --prefix e2e playwright test --config=e2e/playwright.config.ts --list` before / after | 0 / 0 | 5.94 / 0.84 | `before-playwright-complete.log`, `after-playwright.log` |
| `cargo metadata --format-version 1` | 0 | 0.70 | `resolved-metadata.log`, workspace adapter feature 통합 확인 |
| `git cat-file -e <baseline>^{commit}` / `git merge-base --is-ancestor <baseline> HEAD` | 0 / 0 | <0.01 | `baseline-exists.log`, `baseline-ancestor.log` |

- PG compose는 이미지 build **한 번**만 실행했다: `docker compose --profile e2e build app-e2e rustfs-init seed playwright` exit 0, **413.64초**(`compose-build.log`). `up -d app-e2e seed` exit 0, **7.60초**(`compose-start.log`). 각 spec을 `docker compose --profile e2e run --rm --no-deps playwright npx playwright test <spec>.spec.ts --project=existing`로 따로 실행했다:

| spec | passed | invocation 초 / browser 초 | 로그 |
|---|---:|---|---|
| officialization | 5 | 58.93 / 56.9 | `e2e-officialization.log` |
| execution-records | 3 | 35.91 / 34.8 | `e2e-execution-records.log` |
| reconsideration | 3 | 21.24 / 20.1 | `e2e-reconsideration.log` |
| scope-objection | 3 | 41.22 / 40.1 | `e2e-scope-objection.log` |
| client-relay | 2 | 13.53 / 12.4 | `e2e-client-relay.log` |

- 대표 e2e **16 passed**, 실패 0. 마지막 `docker compose --profile e2e down -v` exit 0, 10.94초(`compose-down.log`). 전체 PG/Turso 104개 suite는 계획대로 오케스트레이터 gate 범위다. stage/commit하지 않았고 status와 frozen 계약은 보존했다. 다른 작업자가 바꾼 result-review-relay/client-acceptance 계획은 이 구현 파일 집합에 포함하지 않는다.


## Plan Change Log
- 2026-11-04: 사용자 지시대로 whole-workspace `--list` 대신 모든 package의 테스트와 목록을 순차 측정했다. 개별 합 1655와 workspace feature 통합 1754를 구분하고 엔트리 1의 커밋된 1754 gate와 대조했다. 오케스트레이터는 별도 baseline worktree 생성을 금지하고 최종 workspace 통합 수 검증을 맡았다.
- 2026-11-04: 첫 server baseline은 여러 linker가 동시에 진행되는 동안 host load 약 460/IO full 약 16%에서 3600초 Eval 제한으로 중단됐다(`before-ideapot-server.log`, 성공으로 세지 않음). 이 실행의 process group 자식만 종료한 뒤 오케스트레이터의 명시 승인으로 **한 번** 재시도했다. `CARGO_BUILD_JOBS=2`·무기한 async로 1216.18초에 통과했고, 이후 server/workspace 명령에도 jobs=2를 썼다. target/sccache 값은 바꾸지 않았다.
- 2026-11-04: plain `cargo test -p ideapot-web` baseline은 기존 sharing 테스트가 optional `serde_json`을 feature 없이 참조하여 E0433으로 실패했다(`before-ideapot-web.log`, exit 101). 범위 밖 코드를 고치지 않고 요구된 `--features server`로 before/after 255개를 측정했다. 첫 Playwright 목록은 DEMO_JUNHO_PASSWORD 누락으로 exit 1(`before-playwright.log`); 여섯 tracer/demo dummy 비밀번호·`IDEAPOT_CLI=/bin/true`·`IDEAPOT_CONTEXT_INPUT_BUDGET=4096`을 같은 before/after 환경에 넣어 통과했다. bare struct grep의 문서 포함 차이는 소스 범위 검색을 추가해 기록했다.


## Review Triage Log

## Design Notes

- **이름과 위치:** `TopicCommandPorts`는 `services/topic_command.rs`에 둔다. 이 모듈은 5.11부터 다섯 명령이 함께 쓰는 prelude(사람 판정 → key → guard+snapshot+구성원)를 소유한다. 그래서 그 prelude가 받는 port의 묶음도 이 모듈이 소유하는 것이 맞다. 이름은 기존 `*CommandPorts` 관례(`WorkbenchCommandPorts`·`AttentionCommandPorts`·`AiSessionCommandPorts`·`SharingPolicyCommandPorts`)를 따른다. crates·xtask에 `TopicCommandPorts`·`topic_command_ports`라는 이름은 아직 없다(검색 0건). `crates/adapters/tests/pg_ledger.rs:912`와 `conformance/persistence.rs:5001`의 지역 변수 `topic_command`는 다른 namespace라 충돌하지 않는다.
- **5.2 규약과의 관계:** 5.2의 "명령마다 port 묶음"은 "인자 8개 대신 묶음"이 목적이었다. 같은 네 필드의 사본을 요구한 것이 아니다. 새 규약은 이렇다: `topic_command` prelude를 쓰는 topic 범위 명령은 `TopicCommandPorts`를 받는다. 필드가 다른 명령은 자기 묶음을 유지한다. `crates`의 `*Ports` struct 21개(testkit·테스트 포함) 가운데 네 필드가 정확히 같은 것은 이 다섯뿐이다(`StopSharingPorts`는 `reads: Arc<…>`라 다르다).
- **합침 대 composition:** 다섯 명령이 모두 네 필드를 다 쓰고 그 밖의 port를 쓰지 않으므로, 하나로 합쳐도 쓰지 않는 필드가 생기지 않는다. 확장은 Always의 규칙대로 명령별 struct가 공유 묶음을 담는 방식으로만 한다. 알려진 다음 명령(엔트리 3 답 반응, 5·6·7·8의 중계 명령)은 계획상 같은 snapshot·`react`·`content_writes`로 끝나므로 확장이 필요 없을 것으로 본다 `[INFERENCE]`.
- **web builder를 합치는 이유:** 타입이 하나가 되면 다섯 builder(3개 fn + 2개 inline)는 바이트 단위로 같은 본문이 된다. 남겨 두면 이 엔트리가 없애려는 "다섯 번째 사본"이 web에 그대로 남는다. 호출 위치를 옮기지 않으므로 principal 판정이 먼저이고 `"unavailable"`이 그다음이라는 순서도 같다. `command.rs`는 5.11이 만든 web 명령 공용 모듈이고 `ServerFnError`를 이미 쓴다. `#[cfg(feature = "server")]`라서 wasm 빌드에는 들어가지 않는다.
- **그대로 두는 것:** `member_snapshot(commit, reads, …)` 서명은 5.11 형태를 유지한다. 공식화 경로가 destructure한 값을 넘기고, struct를 받게 바꿔도 얻는 것이 호출 모양 변경뿐이다. 테스트 `Recording` spy의 testkit 이동은 이 정리로 막힘 하나("명령별 port 타입")가 풀리지만, 변형 본문이 다르므로 deferred-work 항목(`:215-217`) 그대로 엔트리 10 후보로 남긴다.
- **위험과 대응:**
  1. **이름 충돌(E0252):** 한 `use` 목록(또는 한 fn의 `use` 블록)에 옛 이름 둘 이상이 있던 8곳(Always 목록: tests 6개 파일 + conformance 2개 fn)에서 중복 import가 생긴다. workspace check가 모두 찾는다.
  2. **가시성(E0603):** `mod topic_command`가 private이면 `lib.rs` re-export가 실패한다. 그래서 `pub(crate)`로 바꾼다. `pub mod`로 하지 않는 이유는 `services::topic_command::TopicCommandPorts`라는 두 번째 공개 경로를 만들지 않기 위해서다.
  3. **trait object lifetime:** `&'a dyn Trait`의 기본 object lifetime이 `'a`인 것은 다섯 정의와 같다. web은 `'static`(AppState `OnceLock`), 테스트는 `'_`·명시 `'a`(`fn ports<'a>(&'a self, f: &'a Fixture)`)로 지금처럼 추론된다. generic bound는 없다. `Send`·`Sync`는 trait object의 supertrait에서 오므로 바뀌지 않는다.
  4. **`Copy` 의존:** `official.rs:136`의 `*ports`와 conformance의 `..ports`는 `Clone, Copy` derive를 유지하므로 그대로 컴파일된다.
  5. **wasm:** builder가 cfg 밖에 있으면 `ideapot_application` 경로 때문에 wasm 빌드가 깨진다. wasm clippy로 확인한다.
  6. **미사용 import:** 정의를 지운 서비스 파일에서 `ClockPort`·`IdPort` import가 남으면 clippy `-D warnings`가 막는다.

## Verification

**Commands:** (`set -o pipefail`, run-owned 로그 `/tmp/ideapot-e6-2-ports-<날짜>/`. impl-rules대로 `CARGO_TARGET_DIR=/mnt/build/cargo-magicpot`·`RUSTC_WRAPPER=/mnt/build/bin/sccache`·`SCCACHE_DIR=/mnt/build/sccache-magicpot`를 첫 cargo 전에 확인한다. `unset RUST_LOG`, `RUST_BACKTRACE=1`, cargo는 한 번에 하나만 실행한다.)

- 정리 전·후 같은 명령 -- expected: 각 쌍 `cmp` exit 0
  - `cargo test --workspace -- --list 2>/dev/null | grep -E ': (test|bench)$' | sort > names.txt`
  - `git grep -h -E '#\[(tokio::)?test|assert(_eq|_ne)?!|panic!|should_panic' -- crates | sort > asserts.txt`
  - `IDEAPOT_CONFORMANCE_REPORT=<log>/memory.txt cargo test -p ideapot-application --test persistence_conformance`
  - `npx --prefix e2e playwright test --config=e2e/playwright.config.ts --list`(5.11 더미 env + `IDEAPOT_CONTEXT_INPUT_BUDGET=4096`, 좌표만 정규화)
  - `git grep -c '#\[allow(' -- crates xtask`
- `cargo check --workspace --all-targets --features ideapot-adapters/pg,ideapot-adapters/turso` -- expected: exit 0
- `cargo fmt --all` 뒤 `cargo fmt --check` -- expected: exit 0
- `cargo clippy --workspace --all-targets --features ideapot-adapters/pg,ideapot-adapters/turso -- -D warnings` -- expected: exit 0
- `cargo clippy -p ideapot-web --features web --target wasm32-unknown-unknown -- -D warnings` -- expected: exit 0
- `cargo test --workspace` -- expected: 실패 0, 수 = 0단계 측정값
- `cargo test -p ideapot-web --features server` -- expected: 실패 0, 수 = 0단계 측정값
- PG·Turso conformance(impl-rules 명령, testkit 시나리오 코드가 바뀌므로 끝에 한 번) -- expected: exit 0. 가능하면 `IDEAPOT_CONFORMANCE_REPORT` transcript도 정리 전과 `cmp`
- 대표 PG compose e2e -- expected: 모두 통과
  - 바뀐 server fn 다섯을 쓰는 spec: `officialization`, `execution-records`, `reconsideration`, `scope-objection`, `client-relay`
  - 각각 별도 invocation, image build 1회, 끝에 `docker compose --profile e2e down -v`
  - 전체 PG·Turso suite(stack당 0단계 `--list` 수)는 오케스트레이터 gate에 맡긴다.
- Acceptance의 `git grep`·`git diff` guard -- expected: 적힌 그대로

**Manual checks (if no CLI):**

- `git diff <baseline> --word-diff -- crates/application/src/services`로 다섯 서비스에서 바뀐 단어가 타입 이름과 import뿐인지 본다.
- `git diff <baseline> --color-moved=zebra -- crates/web/src`로 web builder 본문이 `command.rs`로 그대로 옮겨졌는지, 호출이 `principal()` 뒤 원래 자리에 있는지 본다.

## Auto Run Result

- 결과: built. 2026-11-05.
- 게이트(전부 통과): fmt, clippy(+s3/extract), workspace_test 1754 passed(6.1 게이트 1754와 동일), local_blob, s3_blob, extraction, pg_ignored, conformance(memory/PG/Turso), xtask_verify, wasm_build, wasm_clippy, license, e2e_pg 104 passed, e2e_turso 104 passed.
- 리뷰: gpt-6.1-sol 리뷰어 1회, 결함 없음.
- 동작 보존: golden·wire·DOM·e2e 개수 변경 없음, 새 `#[allow]` 없음(31 유지), 옛 이름 130→0.
