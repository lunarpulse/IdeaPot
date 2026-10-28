---
title: '라이선스 gate 복구'
type: 'chore'
ticket: '1'
created: '2026-10-28'
status: 'built'
baseline_revision: '17547c25e5447798b008939f39d3726000212392'
route: 'oneshot'
route_source: 'auto'
risk: 'low'
review: 'quick'
review_source: 'pinned'
lenses_ran: ['quick']
review_loop_iteration: 0
followup_review_recommended: false
context: []
warnings: []
deferred: []
---

<intent-contract>

## Intent

**Problem:** baseline부터 `cargo about generate --workspace about.hbs`가 실패하고 `NOTICE`는 Dioxus 전환 이전 상태다. 그래서 CI license-gate job(`.github/workflows/determinism.yml:66-89`)이 막혀 있고, 에픽 3이 추가할 의존성의 라이선스를 검사할 수 없다.

- 현재 첫 실패는 `cfg_block 0.1.1`이다. turso_core 0.8.3 경유로 들어오며 Cargo `license` 필드가 없다. `LICENSE` 파일은 Apache-2.0이다.
- 이어서 `webpki-roots 1.0.8`의 `CDLA-Permissive-2.0`이 수용 목록에 없다. reqwest rustls 경유로 배포 경로에 포함된다.

**Approach:** CI 고정 버전(cargo-deny 0.19.9, cargo-about 0.9.0)으로 다음을 수행한다.

- `cfg_block`에 LICENSE 파일 hash를 고정한 Apache-2.0 clarify를 `about.toml`과 `deny.toml`에 둔다.
- 사용자가 승인한 `CDLA-Permissive-2.0`(2026-10-28)을 두 수용 목록에 더한다.
- 생성된 `NOTICE`로 교체한다.
- 그 밖의 실패가 나오면 같은 원칙으로 처리한다. 출처 파일이 확인되는 clarify만 허용하고, 새 라이선스 수용은 하지 않는다.

</intent-contract>

## Tasks & Acceptance

**Execution:**
- [ ] `about.toml`, `deny.toml` -- `CDLA-Permissive-2.0` 수용 항목과 `cfg_block` clarify(Apache-2.0, `LICENSE` sha256 `408bbc4d10bdf74d8c9b74b64ea4910603257e24133da18edc4d16198e3b4010`)를 추가한다 -- 두 도구의 정책을 동일하게 유지한다.
- [ ] `NOTICE` -- 고정 버전 cargo-about로 다시 생성한다 -- drift gate를 맞춘다.

**Acceptance Criteria:**
- Given CI 고정 버전 도구, when `cargo deny check licenses`와 `cargo about generate --workspace about.hbs > generated; diff -u NOTICE generated`를 실행하면, then 둘 다 exit 0이다.
- Given 새 라이선스, when 정책을 검토하면, then 사용자가 승인한 `CDLA-Permissive-2.0` 외에는 수용 목록에 새 라이선스가 없다.

## Implementation Notes

- 변경 파일은 세 개다.
  - `about.toml`: `CDLA-Permissive-2.0` 수용, `cfg_block` clarify(LICENSE sha256 고정)
  - `deny.toml`: `CDLA-Permissive-2.0` 허용
  - `NOTICE`: cargo-about 0.9.0으로 재생성. Dioxus 28건, Leptos 0건이며 두 번 생성해 결과가 동일했다.
- 계획과 다른 점: `deny.toml`에는 `cfg_block` clarify를 넣지 않았다.
  - cargo-deny 0.19.9는 `LICENSE` 파일로 라이선스를 판별해 `no-license-field` 경고만 냈다(exit 0).
  - deny clarify에 필요한 내부 hash는 이 도구로 확인할 근거가 없어, 추측값으로 고정하지 않았다.
- 검증 도구는 CI pin과 같은 버전을 run-owned 경로 `/tmp/ideapot-31-tools`에 설치해 사용했다. 전역 도구는 바꾸지 않았다.

oneshot 경로를 택했다. 설정 몇 줄과 생성 파일 하나만 바뀌는 변경이기 때문이다.

새 라이선스 수용은 사용자 결정이다. `CDLA-Permissive-2.0` 수용은 2026-10-28 승인됐다(엔트리 1 hitl 단계).
- 리뷰 patch(2026-10-28): `deny.toml`에도 `cfg_block` clarify를 넣었다.
  - 값은 `LICENSE`의 cargo-deny XxHash32 `0xc9663a1e`다. `cargo-deny-0.19.9/src/lib.rs:436`과 같은 알고리즘으로 계산했고, 알려진 벡터로 검증했다.
  - 올바른 hash에서는 `no-license-field` 경고가 사라진다.
  - 틀린 hash를 넣으면 clarify가 무시되고 경고가 돌아온다. 이 음성 대조를 실행해 확인한 뒤 원래 값으로 복원했다.
  - 위의 "계획과 다른 점" 항목은 이 patch로 해소됐다.

## Plan Change Log

## Review Triage Log

### 2026-10-28 — Review pass
- verdicts: 1 findings — high 0, medium 0, low 1, false 0, maybe-false 0
- findings:
  - `[low]` `[patch]` `deny.toml`에 계획된 `cfg_block` clarify가 빠져 두 도구 정책이 갈라짐 — `[[licenses.clarify]]`(Apache-2.0, `LICENSE` hash `0xc9663a1e`)를 추가함. 검증: 정상 hash에서 deny exit 0이고 경고가 사라짐, 틀린 hash에서 경고가 돌아옴.

## Verification

**Commands:**
- `cargo xtask check-license-headers` -- expected: exit 0
- `/tmp/ideapot-31-tools/bin/cargo-deny deny check licenses` -- expected: exit 0
- `/tmp/ideapot-31-tools/bin/cargo-about about generate --workspace about.hbs > /tmp/ideapot-31-preflight/NOTICE.generated && diff -u NOTICE /tmp/ideapot-31-preflight/NOTICE.generated` -- expected: exit 0

## Auto Run Result

- **요약:** CI 고정 버전 cargo-deny 0.19.9와 cargo-about 0.9.0으로 라이선스 gate를 복구했다.
  - `cfg_block` 0.1.1은 Apache-2.0 LICENSE 파일만 있고 manifest `license`가 없다. 두 도구 모두에서 파일 hash를 고정해 clarify했다.
  - 사용자가 승인한 `CDLA-Permissive-2.0`(webpki-roots)을 두 수용 목록에 더했다.
  - `NOTICE`를 다시 생성했다.
- **변경 파일:**
  - `about.toml`: CDLA 수용, `cfg_block` clarify(sha256)
  - `deny.toml`: CDLA 허용, `cfg_block` clarify(XxHash32)
  - `NOTICE`: 현재 의존성 기준으로 재생성(Dioxus 반영, Leptos 제거)
  - 이 plan 파일
- **리뷰:** quick lens 1건. patch 1건(low)이며 deferred·기각은 없다. 이번 패스에서 patch한 항목은 high 0, medium 0, low 1이다.
- **follow-up 리뷰 권장:** false. high나 medium patch가 없었다.
- **검증:**
  - `cargo xtask check-license-headers`: exit 0
  - `cargo-deny deny check licenses`: exit 0. 남은 경고는 `license-not-encountered` 1건이며 기존 허용 목록에서 온 것이다.
  - `cargo-about generate`와 `diff -u NOTICE`: exit 0
  - 재생성 결과는 결정적이었다(두 번 생성해 동일).
- **잔여 위험:** 로컬에 전역 설치된 cargo-about는 0.9.2라서 CI pin(0.9.0)과 출력이 다를 수 있다. 검증은 run-owned 경로의 0.9.0으로만 했다.
