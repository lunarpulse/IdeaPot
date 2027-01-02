---
title: 'Alert when the pilot proxy has no healthy upstream'
type: 'bugfix'
ticket: '33'
created: '2027-01-01'
status: 'done'
baseline_revision: 'd223277fb5c3da069e4d3f1a7209f1c6272a5050'
route: 'full'
route_source: 'auto'
risk: 'medium'
review: 'quick'
review_source: 'pinned'
lenses_ran: ['quick']
review_loop_iteration: 0
context: []
---

<frozen-after-approval reason="human-owned intent — do not modify unless human renegotiates">

## Intent

**Problem:** The proxy answers 503 when its health check of the app fails. Those requests never reach the app, so `up{job="ideapot"}` stays 1 and no alert fires.

**Approach:** The proxy serves its metrics on a second, plain HTTP listener inside the Compose network, the pilot's Prometheus scrapes it as the job `ideapot-proxy`, and two `page` alerts watch it: no healthy upstream for 2 minutes within 5, and proxy health unknown for 2 minutes.

## Boundaries & Constraints

**Always:** The three existing alerts keep their expressions and thresholds. The admin endpoint stays container-local, so `caddy reload` works. No compose file publishes the metrics port. A pilot without the monitoring overlay starts and serves as before.

**Never:** The cause of the memory exhaustion, sending notifications, a new Compose network, publishing any port.

## I/O & Edge-Case Matrix

| Scenario | Input / State | Expected Output / Behavior | Error Handling |
|---|---|---|---|
| Steady outage, `up` is 1 | upstream healthy 0 from now on | `IdeaPotProxyNoHealthyUpstream` fires after 2 minutes; cleared within 10 minutes of recovery | none |
| Intermittent | unhealthy periods adding to 2 minutes within 5 | the same alert fires | none |
| Short | unhealthy periods adding to less than 2 minutes within 5 | nothing fires | none |
| Blind monitor | proxy not scraped, target missing, or no upstream health | `IdeaPotProxyHealthUnknown` fires after 2 minutes | none |
| Healthy | upstream healthy 1 | neither fires | none |

</frozen-after-approval>

## Code Map

- `config/pilot/Caddyfile` -- one site for the participants; add the metrics listener beside it. Keep the `/metrics` 404 of the site. Checked: `:2020 { metrics /metrics }` on Caddy 2.11.9 reports `caddy_reverse_proxy_upstreams_healthy`.
- `config/pilot/prometheus.yaml` -- `scrape_configs` has only `ideapot` (`app:8080`, 15s).
- `config/pilot/alerts.rules.yml`, `alerts.tests.yml` -- three rules and their promtool tests.
- `scripts/check-pilot-alerts.sh` -- `--self-test` names the rules it expects.
- `docker-compose.pilot.yml` proxy publishes 443 only; `scripts/verify-pilot.sh` guards that. No compose change.
- `docs/pilot-operations.md` Observability and Alert criterion; `docs/pilot-host-envelope-playbook.md` A3 expects three rule names.

## Tasks & Acceptance

**Execution:**
- [ ] `config/pilot/Caddyfile` -- add the `:2020` metrics listener with a comment saying who may read it
- [ ] `config/pilot/prometheus.yaml` -- add the job `ideapot-proxy` for `proxy:2020`, 15s
- [ ] `config/pilot/alerts.rules.yml` -- `count_over_time((max by (job) (caddy_reverse_proxy_upstreams_healthy{job="ideapot-proxy"}) == 0)[5m:15s]) >= 8`, and `absent(caddy_reverse_proxy_upstreams_healthy{job="ideapot-proxy"})` for 2m
- [ ] `config/pilot/alerts.tests.yml` -- one test per matrix row; the steady outage keeps `up{job="ideapot"}` 1
- [ ] `scripts/check-pilot-alerts.sh` -- self-test expects the two names
- [ ] `docs/pilot-operations.md` -- the scrape (also for a separate Prometheus) and the two alerts
- [ ] `docs/pilot-host-envelope-playbook.md` -- five rule names in A3; a Part D that applies the change to a running pilot, pauses the app until the alert fires (at most 5 minutes), resumes it and records both times

**Acceptance Criteria:**
- Given the real Caddyfile, scrape configuration and rules in containers with a stand-in app whose `/health` fails while `/metrics` answers, when 2 minutes of failure have been scraped, then the alert fires while the app's `up` is 1, and it clears after the app is healthy.
- Given the same containers, when the host ports and the participant address are probed, then no metrics or admin port is published and `/metrics` answers 404.
- Given the pilot host and the user's consent, when Part D is run, then the alert is seen firing and cleared, and this plan records date, release and result. This one is the host agent's and the user's.

## Implementation Notes

- The listener and the two rules were built as planned; the rules moved to their own 15 s group after review.
- `docs/pilot-host-envelope-playbook.md` Part D applies the change by recreating `proxy` and `lgtm`; the release does not change.

## Plan Change Log

- 2027-01-01: the user approved the plan. The baseline is the commit of 13.34, made after planning and before any change of this ticket.

## Review Triage Log

Quick review, one pass: medium 2, low 3, others 0.

- medium, patch: the proxy rules were evaluated once a minute, so a window of 8 samples that holds for under a minute could be missed. They are in their own group with `interval: 15s`, and a boundary test fires at 4m45s.
- medium, patch: D2 could keep the live app paused for 15 minutes when Prometheus answers slowly. The wait is bounded by the clock at 300 s.
- low, patch: D2 took `cleared` only from an empty alert list, so an unrelated alert hid the recovery. It now looks for the proxy alerts only.
- low, patch: "by nothing else" overstated who can read the listener: the host reaches it through the container's address. Reworded.
- low, reject: the rule tests feed the series as fixtures and do not show that Caddy exports them. The stand-in run of Auto Run Result does; recording it edits this plan only.

## Auto Run Result

Built on 2027-01-01 in the devcontainer. Criterion 8 of the ticket (the pilot host) is not done.

- `scripts/check-pilot-alerts.sh` (5 rules, all tests) and both self-tests pass; `cargo xtask verify` passes.
- Stand-in run with the real `Caddyfile`, `prometheus.yaml` and rules: with `/health` failing and `/metrics` answering, `up{job="ideapot"}` stayed 1, upstream health was 0 and the alert fired after 2 min 54 s (before the 15 s group), and cleared 4 min 5 s after recovery. A stopped proxy raised the unknown-health alert after 2 min 56 s, cleared 1 min after the start.
- Same run: `/metrics` and `/metrics/x` through the site answered 404, `/health` 200; no host port was published; the admin endpoint was not reachable on the network; `caddy reload --force` worked.
- The D2 script, run as written against a stand-in with the app paused: firing after 2 min 20 s, cleared 3 min 42 s after the resume, app left running.
- D1 was not run: it needs the pilot host's paths.

Pilot host (criterion 8), 2027-01-02, run by the host agent with the user's consent for D1 and D2. Release `13.16-b`, app and daemon not recreated. Result: **pass**.

- D1, commit `0c0b3038d9e109a0e63453038833636d1841a157`: upstream health `1`, the five rules loaded, the site `303`, `/metrics` through the site `404`, nothing published on 2019 or 2020.
- D2, times in UTC: paused `12:32:01`, firing `12:34:47` (166 s, limit 300 s), resumed `12:34:48`, cleared `12:38:35` (227 s, limit 600 s). `IdeaPotProxyNoHealthyUpstream` fired with severity `page`. Afterwards the app was healthy and no alert was active.
- `IdeaPotInstanceNotScraped` was `pending` during the pause and was not seen firing; the pause was shorter than its 5 minutes. The 503 was not requested from outside, and the pilot sends no notification: firing was read from the Prometheus API.
- Before D1 the host had all 31 GiB of swap in use and a 1-minute load of 40. The cause is outside this ticket.

## Design Notes

One rule covers the steady and the intermittent outage: 8 samples of 15s are 2 minutes, whether they are adjacent or not. The metrics listener is reachable by every container of the pilot's Compose network, as the app's own `/metrics` already is. A release promotion that keeps the proxy down for over 2 minutes raises the unknown-health alert.

## Verification

**Commands:**
- `scripts/check-pilot-alerts.sh` and `--self-test` -- all rule tests pass
- a throwaway Compose run of the real three files with a stand-in app -- fires, then clears
- `cargo xtask verify` -- all guards pass
