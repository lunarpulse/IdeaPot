---
title: '13.2 Pilot profile: HTTPS and Secure cookie, built and checked with a test CA'
type: 'feature'
ticket: '2'
created: '2026-12-12'
status: done
baseline_revision: 'baf8273'
route: 'full'
route_source: 'auto'
risk: 'high'
review: 'quick'
review_source: 'pinned'
lenses_ran: ['quick']
review_loop_iteration: 0
followup_review_recommended: false
context: ['{project-root}/CONVENTIONS.md', '{project-root}/_bmad-output/initiative-ideapot-shared-context/epic-pilot-readiness/story-tracer-https-secure.md']
warnings: []
deferred: []
---

<intent-contract>

## Intent

**Problem:** The pilot runs on a private network behind internal-CA HTTPS (DF-2, 13.1). Today `docker-compose.yml` publishes the app on plain `8080:8080`, `COOKIE_SECURE` defaults to `false`, and nothing stops a plain-HTTP login from receiving a session cookie.

**Approach (awaiting the plan checkpoint):** a compose override `docker-compose.pilot.yml`, used on top of `docker-compose.yml`, that removes the app's published port, forces `COOKIE_SECURE=true` and adds a Caddy reverse proxy that terminates TLS from mounted certificate files and is the only published port (443). A script builds a throwaway test CA and a server certificate for `pilot.test`; a check service and Playwright specs prove each acceptance criterion against that stack. The real host name, certificate and browser check are 13.15.

## Decisions (plan checkpoint: user approved D1-D3 on 2026-12-12: Caddy, override file, test CA in the Chromium NSS store)

- **D1 Proxy: Caddy** `caddy:2.11.9-alpine@sha256:003a97808e781aa9f7e75cc2f43d34d461099031faf5e20faefb9f61126836f0` (tag and digest like the Postgres and RustFS pins; re-resolve before building). Committed `config/pilot/Caddyfile`: `auto_https off` and no `http://` site (nothing listens on 80), `tls <chain> <key>` from read-only mounts (missing files stop startup), `reverse_proxy app:8080` with `flush_interval -1`, `health_uri /health`, Host passed unchanged (the server's Origin check compares Origin to Host), no `encode`, no cache, no body-size or stream-time limits (the app bounds uploads, `config/input-budget.json`; model silence can reach the adapter's 60 s timeout).
- **D2 Compose shape:** `docker-compose.pilot.yml` as an override (`-f docker-compose.yml -f docker-compose.pilot.yml`), `app.ports: !reset []`, `COOKIE_SECURE: "true"` fixed (not overridable from `.env`), no connector variables, `proxy` publishes `443:443` only. Postgres keeps its loopback-only port. A launcher check proves the effective config (`docker compose ... config`) has exactly one published port, 443, and no `IDEAPOT_CONNECTORS_CONFIG`.
- **D3 Verification harness:** the test CA and `pilot.test` leaf chain are made by `scripts/pilot-test-ca.sh` (openssl, never committed, written under `test-results/`); a `pilot-check` step (Node, no extra tools: `tls`/`https` with `ca:`) asserts criteria 1, 3, 6 and the cookie attributes; Playwright specs run the browser criteria 2, 4, 5 with the test CA imported into Chromium's NSS store (never `ignoreHTTPSErrors` and never `--ignore-certificate-errors`).
- **D4 CA trust and renewal document** `docs/pilot-https.md`: root CA export and per-OS/browser install steps, leaf lifetime and renewal (issue at most 398 days; renew 30 days before expiry; replace the two files and `docker compose ... exec proxy caddy reload`), the expiry check command, what the operator supplies for 13.15.
- **D5 Not in scope:** HSTS (a private internal-CA site; a mistaken pin would lock browsers out), HTTP-to-HTTPS redirect (port 80 is closed, plain HTTP is refused by the connection), client-IP use (the server uses none), any app code change.

## Boundaries & Constraints

**Always:** Private key and test certificates are never committed. The base compose file and the existing `e2e` profiles stay byte-for-byte as they are, except what the launcher self-test needs. Streaming delivers frames as the app sends them over HTTP/1.1 and HTTP/2. Origin checks, session expiry and logout revocation behave as without the proxy.

**Never:** `ignoreHTTPSErrors`, disabling certificate verification in any check, publishing 80 or 8080, committing connector configuration. Caddy adds `X-Forwarded-For/Host/Proto` by default; the server reads none of them, and the operator document says so.

## Code Map (planned)

`docker-compose.pilot.yml`, `config/pilot/Caddyfile`, `scripts/pilot-test-ca.sh`, `e2e/` pilot specs and a Compose profile or script that runs them against the pilot stack, `docs/pilot-https.md`, README section, `e2e/compose-e2e.sh --self-test` extension for the pilot config, registration of new spec files (README inventory, `playwright.config.ts` testMatch).

## I/O & Edge-Case Matrix

| Case | Result |
|---|---|
| HTTPS, test CA trusted, name matches | connects, login page opens |
| Chain or key file missing at start | proxy exits, nothing listens |
| Plain HTTP login to 443 or 80, no redirect followed | connection refused or TLS error; no `Set-Cookie` |
| Direct connection to the app port | refused (not published) |
| Login over HTTPS | `ip_session`: `Path=/`, `HttpOnly`, `SameSite=Strict`, `Secure`, `Max-Age=43200` |
| Held model response | progress frames arrive before release |
| Live notification | arrives on the open connection |
| Pilot config expanded | no `IDEAPOT_CONNECTORS_CONFIG`, one published port |

## Tasks & Acceptance

- [ ] override file, Caddyfile, effective-config check
- [ ] test CA script and check service
- [ ] Playwright pilot specs (criteria 2, 4, 5) and registration
- [ ] `docs/pilot-https.md`, README

**Acceptance:** the six criteria of the ticket file.

## Implementation Notes

- `docker compose` merge behaviour confirmed by the runs: `ports: !reset []`, `!override` on the proxy ports and on the test app's `environment`/`volumes`/`depends_on`, and an `entrypoint` with an empty `command` so `docker compose run ... playwright <args>` appends the arguments.
- `/dev/tcp` is not available in every shell: the free-port finder asks Node for a port.
- The pilot project reuses `live-updates.spec.ts` and `progress-tracer.spec.ts` unchanged over HTTPS for criteria 4 and 5; Chromium negotiates HTTP/2, so HTTP/1.1 chunked streaming is checked by a Node test on `GET /api/events` (first bytes within 25 s, chunked).

- Harness detail (decided while planning the build): the pilot tests reuse the existing `e2e` profile stack. `e2e/compose-pilot-e2e.yml` (an extra override) points the proxy at `app-e2e:8080`, sets `COOKIE_SECURE=true` on `app-e2e`, mounts the generated test certificates, gives the proxy the network alias `pilot.test`, and makes Playwright use `https://pilot.test` with the test CA imported into Chromium's NSS store (derived Dockerfile stage with `libnss3-tools`). `scripts/verify-pilot.sh` generates the CA, picks a free host port for 443, runs the stack, the host-side probes (plain HTTP on 80 and on the proxy port gets no `Set-Cookie`, host port 8080 refused, effective config publishes only the proxy port and has no connector variable) and Playwright's `pilot-https` project.
- `playwright.config.ts` gains a `pilot-https` project, active only with `IDEAPOT_PILOT_E2E=1`; `existing` ignores the pilot spec. It runs `pilot-https.spec.ts` (cookie attributes, topic open, no `ignoreHTTPSErrors`) and the existing `progress-tracer.spec.ts` and `live-updates.spec.ts` unchanged over HTTPS (criteria 4 and 5).

## Plan Change Log

## Review Triage Log

- Default bind `0.0.0.0` could publish the pilot publicly: **patch** (`IDEAPOT_PILOT_BIND` is required, port 443 fixed; the test port override lives only in the test override).
- A failed config assertion did not fail its stage (errexit off in a function on the left of `||`; visible in the planted control's log): **patch** (explicit returns, self-test).
- Recursive deletes of a pre-existing directory in the CA script and the verifier: **patch** (`mktemp -d`, fresh per-run directories removed only if created).
- `caddy reload` needs `--force` for unchanged config with manual certificates, and the file check does not show the served certificate: **patch** (docs: `--force`, `openssl s_client` check).
- AC6 could not be established because the test app had a connector config: **patch** (connector-free `app-e2e` for the pilot tests and merged-config assertions).
- Retained traces would hold credentials: **patch** (trace, screenshot, video off for the pilot project).
- Plain-HTTP probes accepted any cookie-less outcome and used a bad password: **patch** (valid credentials, only refusal/reset/400/HTTPS redirect accepted; host probes of ports 80 and 8080 replaced by a runtime published-ports check of this project).
- Missing-certificate control could pass on any failure: **patch** (Caddy diagnostic required, each file missing in turn).
- `playwright-pilot` became the default last stage (the `seed` service builds without a target): **patch** (stage moved before `playwright`).
- Logout revocation only checked the browser; Max-Age and body text: **patch** (old cookie replayed, raw `set-cookie` attributes, purpose text).
- Argument boundaries, key exposure to the client, forwarding-header claim: **patch**.

## Design Notes

Scout132 (2026-12-12): the server enables `Secure` only for `COOKIE_SECURE=true`; Origin must equal Host exactly; `/api/events` SSE has a 15 s keepalive; progress frames are a binary `ByteStream`, not SSE, with no heartbeat; no compression layer exists in the app; upload limits are 1 MiB per type.

## Verification

- `docker compose -f docker-compose.yml -f docker-compose.pilot.yml config` assertions, the check service, the pilot Playwright specs (HTTP/1.1 and HTTP/2 both exercised), `cargo xtask verify`, `check:helpers`, `typecheck`, `e2e/compose-e2e.sh --self-test`.

## Auto Run Result

**Built.** `docker-compose.pilot.yml` (override on `docker-compose.yml`): `app` publishes no port and always has `COOKIE_SECURE=true`; `proxy` is Caddy `2.11.9-alpine` pinned by tag and digest, publishes only `${IDEAPOT_PILOT_BIND}:443`, reads `config/pilot/Caddyfile` and the operator's `fullchain.pem`/`privkey.pem` (read-only), `auto_https off` with no HTTP site, HTTP/1.1 and HTTP/2 only, Host unchanged, `flush_interval -1`, no compression, cache or limits; missing certificate files stop it. `scripts/pilot-test-ca.sh` makes a throwaway root, intermediate and leaf for `pilot.test`; `scripts/verify-pilot.sh` runs the whole check (effective-config assertions, missing-certificate controls, the e2e stack behind the proxy, runtime published ports, host probes); `docs/pilot-https.md` and a README section describe operation, CA trust installation, renewal (`caddy reload --force`) and what is deliberately absent.

**Verification (after the last edit):** `scripts/verify-pilot.sh` full run: config assertions ok; proxy refuses to start with `fullchain.pem` or `privkey.pem` missing (Caddy's diagnostic named the file); runtime published ports ok; 11 Playwright tests passed over `https://pilot.test` with the test CA in Chromium's NSS store and verification on (cookie attributes `Path=/; HttpOnly; SameSite=Strict; Secure; Max-Age=43200`, topic opens, logout revokes the old value, plain-HTTP login with valid credentials gets no cookie, `/api/events` chunked over HTTP/1.1, Origin check holds behind the proxy, `live-updates` and `progress-tracer` unchanged); host probes: TLS validates against the root only, plain HTTP on the TLS port answers 400 without a cookie. A planted control (`COOKIE_SECURE` false in the test stack) made the login test fail. Also: `scripts/verify-pilot.sh --self-test`, `verify-browser.sh --self-test`, `compose-e2e.sh --self-test`, `check:helpers`, `typecheck`, `cargo xtask verify` (registration: 100 spec files), a narrow normal PG run (`smoke`, `structural-evidence`: 9 passed). No Rust changed.

**Not verified / residual risks:** the real host name, the internal-CA certificate and a real browser on the pilot host (13.15, the high-risk check outside these criteria). The full backend e2e suites were not rerun (no product code changed; the base compose file is untouched; Dockerfile stage order keeps `playwright` last). `wasm-opt` SIGABRT during the image build is pre-existing. HTTP/3 is off. The Caddy image's bundled licences and update process are not covered by the repo's licence gate (it scans Rust crates only).

