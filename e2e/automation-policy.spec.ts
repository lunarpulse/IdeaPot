import { randomUUID } from "node:crypto";
import { expect, test } from "@playwright/test";
import {
  ask, automaticLimitLine, automaticProgressLine, automaticSession, automaticSettingsLink, automationLimitRow, automationPanel, automationPolicyAddress,
  automationRowLabels, openAutomationPolicy, openEvidence, openMembersFixture, openSession, permissionRow, privateSession, readAutomationPolicyAs, remaining,
  routes, seedTopic, seedTopicAccounts, signInMembers, startAutomatic, stopAutomatic,
} from "./support";
import type { Page } from "@playwright/test";
import type { AutomaticProgress, AutomaticSession } from "./support";

if (!process.env.IDEAPOT_CLI || [process.env.TRACER_OWNER_PASSWORD, process.env.TRACER_OBSERVER_PASSWORD, process.env.TRACER_CONSULTANT_PASSWORD].some(value => !value)) {
  throw new Error("Set IDEAPOT_CLI and all three TRACER account passwords");
}

/** What S-03 draws of the policy and of the automatic progress: the same value S-12 shows, the progress state and the path to S-12's panel. */
async function expectAutomatic(page: Page, topic: string, progress: AutomaticProgress, limit: number) {
  await expect(automaticProgressLine(page)).toHaveAttribute("data-automatic-progress", progress);
  await expect(automaticLimitLine(page)).toHaveAttribute("data-limit", "set");
  await expect(automaticLimitLine(page)).toHaveAttribute("data-question-limit", String(limit));
  await expect(automaticLimitLine(page)).toHaveText(`Question limit: ${limit} per session`);
  await expect(automaticSettingsLink(page)).toBeVisible();
}

/** S-12's panel: its four read-only rows with the deployment's value, and nothing of anyone's session. */
async function expectPanel(page: Page, limit: number) {
  const panel = automationPanel(page);
  await expect(panel.getByRole("heading", { name: "Automation limit", exact: true })).toBeVisible();
  await expect(automationLimitRow(page)).toHaveAttribute("data-question-limit", String(limit));
  await expect(automationLimitRow(page)).toHaveText(`${limit} per session`);
  await expect(permissionRow(panel, "Applies to")).toContainText("Each member's own private AI session");
  await expect(permissionRow(panel, "Expert requests")).toContainText("Included: a request to an expert spends one of the session's questions.");
  await expect(permissionRow(panel, "Resuming")).toContainText("the session's owner resumes it explicitly; nothing resumes by itself.");
  await expect(panel.locator("dt")).toHaveText([...automationRowLabels]);
  await expect(panel.locator("form, button, input, select, textarea")).toHaveCount(0);
  // No one's balance is on S-12: neither the question counter nor a spent or paused session.
  await expect(page.locator("#settings")).not.toContainText(/remaining|exhausted|paused/i);
}

test("S-12 and S-03 show the deployment's question limit alike for two members, S-03 tells before start, in progress and exhausted, and S-12 shows no one's balance", async ({ browser }) => {
  test.setTimeout(300_000);
  const fixture = await openMembersFixture(browser, "automation-policy");
  try {
    const { directory, unique, tag } = fixture;
    // The consultant's own topic first: a seed's processing approval covers the
    // topics of that seed alone, so the topic under test is seeded last.
    seedTopic(directory, `automation-policy-outside-${unique}`, {
      owner: "tracer_owner", title: `Automation policy outside ${unique}`, purpose: "Give the consultant an account outside the topic", members: ["tracer_consultant"],
      related: [{ handle: "tracer_owner", reason: `Owns the outside topic ${unique}` }],
    });
    const { topic } = seedTopicAccounts(directory, `automation-policy-${unique}`, {
      owner: "tracer_owner", title: `Automation policy ${unique}`, purpose: "Read the automation limit", members: ["tracer_observer"],
      related: [{ handle: "tracer_owner", reason: `Owns the pilot ${unique}` }],
    });
    const [owner, observer, outsider] = fixture.pages;
    await signInMembers([owner, observer, outsider]);

    // Before start: each member has a session with no run. The value S-03 shows is the session wire's own limit, which the server took from the
    // deployment's configuration when it opened the session; no literal is expected anywhere.
    const sessions: Record<string, number> = {};
    for (const [name, page] of [["owner", owner], ["observer", observer]] as const) {
      await openEvidence(page, topic);
      await openSession(page);
      const session = await privateSession<AutomaticSession & { question_limit: number }>(page);
      expect(session!.question_limit).toBeGreaterThanOrEqual(3);
      sessions[name] = session!.question_limit;
      await expectAutomatic(page, topic, "before_start", session!.question_limit);
    }
    expect(sessions.owner).toBe(sessions.observer);
    const limit = sessions.owner;
    // The evidence log names the value the deployment applied: a deployment
    // whose setting was changed reads a different number here.
    console.log(`[automation-policy] deployment question limit: ${limit}`);

    // In progress: the owner starts a run and spends one unit; the run is open.
    const started = await startAutomatic(owner);
    await automaticSession(owner, started.response, 1, limit - 1);
    await expectAutomatic(owner, topic, "in_progress", limit);
    await expectAutomatic(observer, topic, "before_start", limit);

    // S-12, as each member opens it: the same four rows and value, the policy read answering the deployment's value and nothing else.
    for (const page of [owner, observer]) {
      const policy = await openAutomationPolicy(page, topic);
      expect(policy).toEqual({ question_limit: limit });
      await expectPanel(page, limit);
    }
    // S-03's path leads to the topic's S-12 panel.
    await openEvidence(owner, topic);
    await openSession(owner);
    await automaticSettingsLink(owner).click();
    await expect(owner).toHaveURL(new RegExp(`${routes.sharingSettings(topic)}#settings-automation-heading$`));
    await expect(automationPanel(owner)).toBeVisible();
    await expect(automationLimitRow(owner)).toHaveAttribute("data-question-limit", String(limit));

    // Exhausted: stop the run (the open run alone says in progress), then spend the rest of the balance with manual questions.
    await openEvidence(owner, topic);
    await openSession(owner);
    await expectAutomatic(owner, topic, "in_progress", limit);
    await stopAutomatic(owner);
    await expectAutomatic(owner, topic, "before_start", limit);
    for (let left = limit - 1; left > 0; left -= 1) {
      const { session } = await ask<{ remaining: number }>(owner, `Spend one ${left} ${tag}`);
      expect(session.remaining).toBe(left - 1);
    }
    await expect(remaining(owner)).toHaveText("Remaining questions: 0");
    await expectAutomatic(owner, topic, "exhausted", limit);

    // The other member's S-03 still says before start and S-12 still shows the value alone, however the owner's balance stands.
    await openEvidence(observer, topic);
    await openSession(observer);
    await expectAutomatic(observer, topic, "before_start", limit);
    await expect(remaining(observer)).toHaveText(`Remaining questions: ${limit}`);
    await openAutomationPolicy(observer, topic);
    await expectPanel(observer, limit);

    // A person outside the topic and a topic that does not exist are refused alike by the policy read itself.
    const address = await automationPolicyAddress(observer);
    const refusals = [];
    for (const id of [topic, randomUUID()]) refusals.push(await readAutomationPolicyAs(outsider, address, id));
    for (const refusal of refusals) expect(refusal.ok).toBe(false);
    expect(refusals[0]).toEqual(refusals[1]);
    expect(refusals[0].text).not.toContain(String(limit));
    // A member's read answers the exact DTO.
    const member = await readAutomationPolicyAs(observer, address, topic);
    expect(member.ok).toBe(true);
    expect(JSON.parse(member.text)).toEqual({ question_limit: limit });
  } finally {
    await fixture.close();
  }
});
