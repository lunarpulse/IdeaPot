import { defineConfig } from "@playwright/test";

// The pilot profile (scripts/verify-pilot.sh) runs a few specs over HTTPS against the proxy; every other run leaves them out.
const pilot = process.env.IDEAPOT_PILOT_E2E === "1";

export default defineConfig({
  testDir: ".",
  // Installs the operator's baseline secrets of the Git and Slack connections before any spec (see global-setup.ts).
  globalSetup: "./global-setup.ts",
  testMatch: ["progress-all-jobs.spec.ts", "overview-decision-usability.spec.ts", "progress-tracer.spec.ts", "private-panel-usability.spec.ts", "correctness-fixes.spec.ts", "experience-gate.spec.ts", "residual-cleanup.spec.ts", "topic-workbench.spec.ts", "access-boundary.spec.ts", "tracer.spec.ts", "ai-session.spec.ts", "facilitation-mode.spec.ts", "answer-reuse.spec.ts", "expert-request.spec.ts", "expert-response.spec.ts", "attention-list.spec.ts", "breadth-depth.spec.ts", "individualized-questions.spec.ts", "partial-perspective.spec.ts", "sharing.spec.ts", "live-updates.spec.ts", "alignment-stance.spec.ts", "understanding-journey.spec.ts", "consensus.spec.ts", "officialization.spec.ts", "execution-records.spec.ts", "premise-links.spec.ts", "wording-refinement.spec.ts", "wording-clarification.spec.ts", "claim-drafts.spec.ts", "impact-review.spec.ts", "reconsideration.spec.ts", "execution-freeze.spec.ts", "scope-objection.spec.ts", "stale.spec.ts", "kf2-demo.spec.ts", "smoke.spec.ts", "attachments.spec.ts", "offline-records.spec.ts", "online-material.spec.ts", "connector-failures.spec.ts", "connector-credentials.spec.ts", "connector-scope.spec.ts", "connector-sharing.spec.ts", "connector-refresh.spec.ts", "connector-git.spec.ts", "connector-git-versions.spec.ts", "connector-slack.spec.ts", "connector-attention.spec.ts", "connector-journey.spec.ts", "withdrawal.spec.ts", "private-revision.spec.ts", "ai-stale.spec.ts", "objection.spec.ts", "objection-ai.spec.ts", "invariant-impact.spec.ts", "s07-reasons.spec.ts", "epic-facilitation-depth.spec.ts", "epic-officialization.spec.ts", "client-relay.spec.ts", "client-relay-context.spec.ts", "client-relay-interpretation.spec.ts", "client-relay-correction.spec.ts", "client-relay-record.spec.ts", "client-relay-result-review.spec.ts", "client-relay-acceptance.spec.ts", "client-relay-attention.spec.ts", "epic-client-relay.spec.ts", "artifact-prd.spec.ts", "artifact-impact.spec.ts", "artifact-update.spec.ts", "artifact-templates.spec.ts", "concept-meanings.spec.ts", "concept-relations.spec.ts", "concept-correction.spec.ts", "handoff-preview.spec.ts", "handoff-delivery.spec.ts", "handoff-redelivery.spec.ts", "artifact-attention.spec.ts", "epic-artifacts-handoff.spec.ts", "experience-tracer.spec.ts", "app-shell.spec.ts", "topic-screen.spec.ts", "form-conventions.spec.ts", "workbench-forms.spec.ts", "materials-screen.spec.ts", "material-deletion.spec.ts", "deletion-dependents.spec.ts", "deletion-audit-flow.spec.ts", "material-names.spec.ts", "version-terms.spec.ts", "compact-nav-purpose.spec.ts", "success-lifetime.spec.ts", "sm-c2-presence.spec.ts", "structural-evidence.spec.ts", "seam-fixes.spec.ts", "alignment-consensus.spec.ts", "assistance-panel.spec.ts", "expert-and-checks.spec.ts", "relation-list.spec.ts", "impact-area.spec.ts", "attention-surfaces.spec.ts", "artifact-area.spec.ts", "client-relay-settings.spec.ts", "work-mode.spec.ts", "automatic-questions.spec.ts", "automation-policy.spec.ts", "epic-facilitation-initiative.spec.ts", "sharing-defaults.spec.ts", "data-processing-approval.spec.ts", "pilot-https.spec.ts"],
  // Defaults and the shared administrators are deployment-global. Read existing policy in baseline suites,
  // then run the specs that designate administrators and write policy after them, including on repeated runs.
  projects: pilot
    ? [
        {
          name: "pilot-https",
          testMatch: ["pilot-https.spec.ts", "progress-tracer.spec.ts", "live-updates.spec.ts", "deletion-audit-flow.spec.ts"],
          // Traces, screenshots and video would keep the sign-in form values and session cookies of real login requests.
          use: { trace: "off", screenshot: "off", video: "off" },
        },
      ]
    : [
        { name: "existing", testIgnore: ["sharing-defaults.spec.ts", "data-processing-approval.spec.ts", "pilot-https.spec.ts"] },
        { name: "sharing-defaults", testMatch: ["sharing-defaults.spec.ts", "data-processing-approval.spec.ts"], dependencies: ["existing"] },
      ],
  // The suite grows with every story and shares a busy machine in CI-like runs; generous bounds avoid load flakes without hiding real hangs.
  timeout: 90_000,
  expect: { timeout: 15_000 },
  fullyParallel: false,
  workers: 1,
  reporter: [["list"], ["./experience-report.mjs"]],
  use: {
    baseURL: process.env.PLAYWRIGHT_BASE_URL ?? "http://app:8080",
    browserName: "chromium",
    headless: true,
    locale: "en-US",
    trace: "retain-on-failure",
  },
});
