---
id: 33
type: bug
title: "No alert fires while the pilot's proxy answers 503"
parent: epic-pilot-readiness
covers: [P2]
after: []
assignee: ""
refined: true
hitl: true
risk: medium
severity: P2
---

# No alert fires while the pilot's proxy answers 503

## Description

Participants can get 503 from the pilot for minutes while no alert is active. The proxy refuses the requests, so they never reach the app, and the app's metrics look healthy. An alert must fire when the proxy has no healthy upstream, steadily or intermittently, and also when the monitoring cannot tell whether it has one. A person is needed for one part: the change is applied to the pilot host and the alert is observed there, with the user's consent to the short outage.

## Reproduction

Observed on the pilot host during part C of ticket 13.16, from the host run's record:

1. The host's RAM and swap were exhausted by another container.
2. The proxy's health checks of the app failed from 2026-12-31T23:38:41Z.
3. The address answered 503 at 23:44:58Z, 303 at 23:45:08Z, and 503 again at 23:55:41Z. The outage was intermittent.
4. Actual: at 23:44:58Z `up{job="ideapot"}` was 1 and no alert was active. Expected: an alert fires.

In the devcontainer, pausing the app moved the proxy's `caddy_reverse_proxy_upstreams_healthy` from 1 to 0, and resuming it moved the value back to 1. A paused app also fails its own scrape, so pausing alone does not reproduce the incident state of `up` equal to 1.

## Cause Hypothesis

Every alert rule reads only what Prometheus gets from the app. Nothing scrapes the proxy, and the endpoint that serves the proxy's metrics listens inside the proxy container only. Why the health check failed under memory pressure while the scrape succeeded is not established.

## Acceptance Criteria

The minutes in criteria 1 to 4 are the scraped time. Failure detection, scraping and rule evaluation add to the time at which an alert is seen.

1. **An alert fires when the proxy has no healthy upstream**
   **Given** the pilot with the monitoring overlay and a healthy app
   **When** the proxy's health check of the app keeps failing
   **Then** a `page` alert with a 2-minute wait fires within 5 minutes of the failure, and no alert of this ticket is firing 10 minutes after the app is healthy again
2. **An intermittent outage also alerts**
   **Given** the proxy reports no healthy upstream in separate periods
   **When** those periods add up to 2 minutes or more within 5 minutes
   **Then** a `page` alert fires; a shorter total fires nothing
3. **It does not depend on the app's scrape**
   **Given** `up{job="ideapot"}` equal to 1
   **When** the proxy reports no healthy upstream as in criterion 1 or 2
   **Then** the alert fires
4. **A blind monitor also alerts**
   **Given** the monitoring overlay
   **When** the proxy cannot be scraped, its scrape target is missing, or it reports no upstream health, for 2 minutes
   **Then** a `page` alert fires
5. **Tests cover the condition found and fixed**
   **Given** `scripts/check-pilot-alerts.sh`
   **When** it runs
   **Then** a rule test that fails without the fix covers no healthy upstream with `up` equal to 1, further tests cover criteria 2 and 4, and a healthy proxy fires nothing
6. **Nothing new is exposed**
   **Given** the pilot with the change applied
   **When** it is probed through the public address and on the host's ports
   **Then** `/metrics` answers 404, and neither the proxy's admin endpoint nor its metrics are published on a host port
7. **The documents match**
   **Given** the operations document and the host playbooks
   **When** they are read against the running monitoring
   **Then** they name the new alerts and the proxy scrape, including for a separate Prometheus, and give the commands that apply the change to a running pilot
8. **The pilot host has it**
   **Given** the pilot host with monitoring, and the user's consent to the outage
   **When** the change is applied by the documented commands, the app is paused until the alert fires (at most 5 minutes), and then resumed
   **Then** the alert is observed firing and then cleared, and the ticket's plan records the date, the release and the result
9. **Or: no change is needed, with proof**
   **Given** the current code
   **When** the conditions of criteria 1 to 4 are produced
   **Then** an alert about the proxy already fires in each of them, with the evidence recorded in Notes; an alert about the app's scrape does not count. This supersedes 1 to 8

## Boundaries

- The three existing alert rules keep their meaning and thresholds.
- `caddy reload` through `docker compose exec` keeps working.
- A pilot without the monitoring overlay starts and serves as before.
- Not in this ticket: the cause of the memory exhaustion, and sending notifications.

## References

- parent — _bmad-output/initiative-ideapot-shared-context/epic-pilot-readiness/epic-pilot-readiness.md, P2
- operations — docs/pilot-operations.md, Observability and Alert criterion
- incident — _bmad-output/initiative-ideapot-shared-context/epic-pilot-readiness/story-envelope-alert-plan.md, Limits of that run
- host — docs/pilot-host-envelope-playbook.md, Part A
- host — docs/pilot-host-records-playbook.md, A1

## Notes

- Risk is medium: a wrong rule leaves an outage unnoticed or pages without cause. No participant data is at risk.
- Decision (2027-01-01, user): the alert for a steady outage waits 2 minutes before firing.
- Decision (2027-01-01, user): an intermittent outage alerts when it adds up to 2 minutes within 5 minutes.
- Decision (2027-01-01, user): applying the change to the pilot host and observing the alert there is part of this ticket, so it is `hitl`.
- Decision (2027-01-01, user): ticket 16.1 waits on this ticket.
- Decision (2027-01-02, user): this ticket no longer waits on 13.17, which is set aside. Both work on the pilot host, and step A1 of the 13.17 playbook expects no change to the pilot's deployment files: apply this change to the pilot (criterion 8) before 13.17 resumes.
- The host run's record is kept outside the repository; the reproduction above quotes it.
- Nothing sends a notification today: a firing alert is seen only in Prometheus or Grafana.
