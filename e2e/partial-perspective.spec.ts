import { execFileSync } from "node:child_process";
import { mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { randomUUID } from "node:crypto";
import { expect, test } from "@playwright/test";
import type { Locator, Page } from "@playwright/test";
import { commit, contextHeader, form, openEvidence, openPrivatePanel, openSession, partialPerspectiveNotice, partialPerspectiveSymbol, ready, readyResponse, recordAnchor, recordTail, relationAnchor, routes, signIn, workbenchRoot } from "./support";

const ownerPassword = process.env.TRACER_OWNER_PASSWORD;
const memberPassword = process.env.TRACER_OBSERVER_PASSWORD;
const cli = process.env.IDEAPOT_CLI;
const configuredBudget = process.env.IDEAPOT_CONTEXT_INPUT_BUDGET;
const inputBudget = Number(configuredBudget);
if (!ownerPassword || !memberPassword || !cli) {
  throw new Error("Set IDEAPOT_CLI and both TRACER account passwords");
}
if (!configuredBudget || !/^\d+$/.test(configuredBudget) || !Number.isSafeInteger(inputBudget) || inputBudget < 1 || inputBudget > 0xffff_ffff) {
  throw new Error("IDEAPOT_CONTEXT_INPUT_BUDGET must be the same positive u32 input budget used by the e2e server");
}

test("S-03 identifies omitted perspectives, preserves their detail links, and excludes inaccessible context", async ({ browser }) => {
  test.setTimeout(120_000);
  const directory = mkdtempSync(join(tmpdir(), "ideapot-partial-perspective-"));
  const unique = randomUUID();
  const key = `partial-perspective-${unique}`;
  const title = `Shared perspectives ${unique}`;
  const otherTitle = `Jimin-only topic ${unique}`;
  const secretTitle = `Jimin-only material ${unique}`;
  const secretBody = `Jimin-only source body ${unique}`;
  const privateQuestion = `Jimin-only private question ${unique}`;
  const otherUncertainty = `Jimin-only uncertainty ${unique}`;
  const otherPremise = `Jimin-only if premise ${unique}`;
  const ownerContext = await browser.newContext();
  const memberContext = await browser.newContext();
  try {
    const fixture = JSON.parse(readFileSync(join(__dirname, "fixtures", "tracer.json"), "utf8"));
    fixture.topics = [
      { key, owner: "tracer_owner", title, purpose: "Compare visible perspectives", members: ["tracer_observer"], related: [] },
      { key: `${key}-private`, owner: "tracer_observer", title: otherTitle, purpose: "Unrelated private scope", members: [], related: [] },
    ];
    fixture.data_processing.approved_topics = [key, `${key}-private`];
    const fixturePath = join(directory, "fixture.json");
    writeFileSync(fixturePath, JSON.stringify(fixture));
    const seeded = JSON.parse(execFileSync(cli, ["seed", "--fixture", fixturePath, "--json"], {
      encoding: "utf8", env: process.env, stdio: ["ignore", "pipe", "pipe"],
    }));
    const topic = seeded.topics.find((entry: { key: string }) => entry.key === key)?.topic_id;
    const otherTopic = seeded.topics.find((entry: { key: string }) => entry.key === `${key}-private`)?.topic_id;
    if (!topic || !otherTopic) throw new Error("Seed CLI did not return both perspective-test topics");

    const member = await memberContext.newPage();
    await signIn(member, "tracer_observer", memberPassword, { defaultTimeout: null });
    await openEvidence(member, topic);
    const registration = await form(member, "Register material");
    await registration.getByLabel("Material title").fill(secretTitle);
    await registration.getByLabel("Material file").setInputFiles({
      name: "private.md", mimeType: "text/markdown", buffer: Buffer.from(secretBody),
    });
    await expect(registration.getByText(secretBody, { exact: true })).toBeVisible();
    await registration.getByLabel("Audience").selectOption({ label: "Only me" });
    const privateMaterial = (await commit(member, registration, "Register material")).target_id;

    const memberClaim = await form(member, "Record claim");
    await memberClaim.getByLabel("Claim body").fill("Capacity may hold");
    await memberClaim.getByLabel("Contribution form").selectOption({ label: "Opinion" });
    await memberClaim.getByLabel("Verification state").selectOption({ label: "Conditional assumption" });
    await memberClaim.getByLabel("Confirmation condition").fill("Measure load");
    await memberClaim.getByLabel(`${secretTitle} v1`, { exact: true }).check();
    const citedCondition = (await commit(member, memberClaim, "Record claim")).target_id;
    await openSession(member, "always");
    await ask(member, privateQuestion);

    await openEvidence(member, otherTopic);
    const otherRecord = await form(member, "Record claim");
    await otherRecord.getByLabel("Claim body").fill(otherUncertainty);
    await otherRecord.getByLabel("Contribution form").selectOption({ label: "Claim" });
    await otherRecord.getByLabel("Verification state").selectOption({ label: "Uncertainty" });
    const otherUncertaintyId = (await commit(member, otherRecord, "Record claim")).target_id;
    const otherPremiseRecord = await form(member, "Record claim");
    await otherPremiseRecord.getByLabel("Claim body").fill(otherPremise);
    await otherPremiseRecord.getByLabel("Contribution form").selectOption({ label: "Claim" });
    await otherPremiseRecord.getByLabel("Verification state").selectOption({ label: "If premise" });
    const otherPremiseId = (await commit(member, otherPremiseRecord, "Record claim")).target_id;
    const otherRelations = await form(member, "Relate claims");
    await otherRelations.getByLabel("From claim").selectOption(recordAnchor("claim", otherUncertaintyId));
    await otherRelations.getByLabel("Relation kind").selectOption({ label: "Disputes" });
    await otherRelations.getByLabel("To claim").selectOption(recordAnchor("claim", otherPremiseId));
    await commit(member, otherRelations, "Relate claims");

    const owner = await ownerContext.newPage();
    await signIn(owner, "tracer_owner", ownerPassword, { defaultTimeout: null });
    await openEvidence(owner, topic);
    await expect(owner.getByRole("heading", { name: title, exact: true })).toBeVisible();
    await expect(owner.locator(`#${recordAnchor("claim", citedCondition)}`).getByText("1 cited evidence item(s) you cannot access — a limit of independent review, not a rebuttal", { exact: true })).toBeVisible();
    const ownerRecord = await form(owner, "Record claim");
    await ownerRecord.getByLabel("Claim body").fill("If demand doubles");
    await ownerRecord.getByLabel("Contribution form").selectOption({ label: "Insight" });
    await ownerRecord.getByLabel("Verification state").selectOption({ label: "If premise" });
    const premise = (await commit(owner, ownerRecord, "Record claim")).target_id;
    await openSession(owner, "always");
    const completeQuestion = `Consider the current perspectives ${unique}`;
    const completeAnswer = await ask(owner, completeQuestion);
    await expect(partialPerspectiveNotice(completeAnswer)).toHaveCount(0);
    await expect(completeAnswer).not.toContainText("Some perspectives are missing.");
    // The page names a record by its pseudonym, so the tails of the records the owner cannot see stay out too (AD-8).
    const privateRecords = [privateMaterial, otherUncertaintyId, otherPremiseId];
    const privateValues = [secretTitle, secretBody, privateMaterial, privateQuestion, otherTitle, otherTopic, otherUncertainty, otherUncertaintyId, otherPremise, otherPremiseId, ...privateRecords.map(recordTail)];
    await excludesPrivateContext(owner, privateValues);

    // Each body's scalar-value length alone exceeds B, independently of block labels.
    const longUncertainty = `Unknown capacity ${unique} ${"불".repeat(inputBudget + 1)}`;
    const longCondition = `Conditional capacity ${unique} ${"조".repeat(inputBudget + 1)}`;
    const uncertaintyRecord = await form(owner, "Record claim");
    await uncertaintyRecord.getByLabel("Claim body").fill(longUncertainty);
    await uncertaintyRecord.getByLabel("Contribution form").selectOption({ label: "Insight" });
    await uncertaintyRecord.getByLabel("Verification state").selectOption({ label: "Uncertainty" });
    const uncertainty = (await commit(owner, uncertaintyRecord, "Record claim")).target_id;
    const conditionRecord = await form(owner, "Record claim");
    await conditionRecord.getByLabel("Claim body").fill(longCondition);
    await conditionRecord.getByLabel("Contribution form").selectOption({ label: "Insight" });
    await conditionRecord.getByLabel("Verification state").selectOption({ label: "Conditional assumption" });
    await conditionRecord.getByLabel("Confirmation condition").fill("Measure peak load");
    const condition = (await commit(owner, conditionRecord, "Record claim")).target_id;
    const relations = await form(owner, "Relate claims");
    await relations.getByLabel("From claim").selectOption(recordAnchor("claim", condition));
    await relations.getByLabel("Relation kind").selectOption({ label: "Disputes" });
    await relations.getByLabel("To claim").selectOption(recordAnchor("claim", premise));
    await commit(owner, relations, "Relate claims");

    const longInvariant = `Preserve capacity ${unique} ${"불".repeat(inputBudget + 1)}`;
    const propose = await form(owner, "Propose invariant");
    await propose.getByLabel("Statement").fill(longInvariant);
    await propose.getByLabel("Source", { exact: true }).fill("Capacity charter");
    await propose.getByLabel("Applicability").fill("Every capacity claim");
    const invariant = (await commit(owner, propose, "Propose invariant")).target_id;

    const partialQuestion = `Consider the expanded perspectives ${unique}`;
    const partialAnswer = await ask(owner, partialQuestion);
    const anchors = [
      ["View unresolved dissent 1", relationAnchor("Disputes", condition, premise)],
      ["View condition 1", recordAnchor("claim", condition)],
      ["View uncertainty 1", recordAnchor("claim", uncertainty)],
      ["View condition 2", recordAnchor("invariant", invariant)],
    ] as const;
    const missingCounts = "1 unresolved dissent, 2 conditions, 1 uncertainty";
    await perspectiveNotice(partialAnswer, anchors, missingCounts);
    await excludesPrivateContext(owner, privateValues);

    await owner.reload();
    await ready(owner);
    await openPrivatePanel(owner);
    const facilitation = owner.getByRole("region", { name: "Private AI facilitation", exact: true });
    const restoredComplete = facilitation.getByRole("article").filter({ has: owner.getByText(completeQuestion, { exact: true }) });
    await expect(restoredComplete.getByRole("heading", { name: "Private AI response", exact: true })).toBeVisible();
    await expect(partialPerspectiveNotice(restoredComplete)).toHaveCount(0);
    const restoredPartial = facilitation.getByRole("article").filter({ has: owner.getByText(partialQuestion, { exact: true }) });
    await perspectiveNotice(restoredPartial, anchors, missingCounts);
    await expect(facilitation.getByRole("article")).toHaveCount(2);
    for (const [name, anchor] of anchors) {
      await owner.getByRole("button", { name: "Official view", exact: true }).click();
      await expect(owner.getByRole("button", { name: "Official view", exact: true })).toHaveAttribute("aria-pressed", "true");
      await expect(owner.locator(`#${anchor}`)).not.toBeVisible();
      const detailRead = readyResponse(owner, response => response.ok() && response.url().includes("read_topic_workbench"), () => true);
      await restoredPartial.getByRole("link", { name, exact: true }).click();
      // Native fragment scrolling can precede the refreshed navigation's scroll effect.
      const { cursor } = (await detailRead).body;
      await expect(workbenchRoot(owner)).toHaveAttribute("data-reflected-cursor", cursor);
      await owner.evaluate(() => {
        const { promise, resolve } = Promise.withResolvers<void>();
        requestAnimationFrame(() => requestAnimationFrame(() => resolve()));
        return promise;
      });
      await expect(owner).toHaveURL(new URL(`${routes.evidence(topic)}#${anchor}`, owner.url()).toString());
      await expect(owner.getByRole("button", { name: "Exploration view", exact: true })).toHaveAttribute("aria-pressed", "true");
      await expect(owner.locator(`#${anchor}`)).toBeVisible();
      await expect(owner.locator(`#${anchor}`)).toBeInViewport();
    }
    await expect(owner.locator(`#${recordAnchor("invariant", invariant)}`)).toContainText(longInvariant);
    // Background invalidation must not replay a completed detail-navigation request.
    // The invariant must be out of the window before the background change. At 12.33 the page scrolls as one and the early record can stay
    // partly in view at 1280x720, so the window is made short enough that scrolling the last element of the area to the top pushes it out.
    await owner.setViewportSize({ width: 1280, height: 500 });
    const invariantRecord = owner.locator(`#${recordAnchor("invariant", invariant)}`);
    await owner.locator("main .screen-column > :last-child").evaluate(element => element.scrollIntoView({ block: "start" }));
    await expect(invariantRecord).not.toBeInViewport();
    await expect(owner.locator(`#${recordAnchor("invariant", invariant)}`)).not.toBeInViewport();
    const commandPath = join(directory, "background-purpose.json");
    writeFileSync(commandPath, JSON.stringify({
      command_id: randomUUID(), topic_id: topic,
      action: { RevisePurpose: { purpose_version: 1, purpose: "Compare refreshed perspectives", reason: "External revision" } },
    }));
    execFileSync(cli, ["admin", "workbench", "--as", "tracer_owner", "--command", commandPath], { env: process.env, stdio: ["ignore", "pipe", "pipe"] });
    await expect(contextHeader(owner)).toContainText("Compare refreshed perspectives");
    await owner.evaluate(() => new Promise<void>(resolve => requestAnimationFrame(() => requestAnimationFrame(() => resolve()))));
    await expect(owner.locator(`#${recordAnchor("invariant", invariant)}`)).not.toBeInViewport();
    await restoredPartial.getByRole("link", { name: "View condition 2", exact: true }).click();
    await expect(owner.locator(`#${recordAnchor("invariant", invariant)}`)).toBeInViewport();
    await excludesPrivateContext(owner, privateValues);
  } finally {
    await ownerContext.close();
    await memberContext.close();
    rmSync(directory, { recursive: true, force: true });
  }
});

test("S-03 refreshes a stale workbench before navigating to a newly omitted perspective", async ({ browser }) => {
  test.setTimeout(120_000);
  const directory = mkdtempSync(join(tmpdir(), "ideapot-stale-perspective-"));
  const unique = randomUUID();
  const key = `stale-perspective-${unique}`;
  const context = await browser.newContext();
  let releaseStaleReads = () => {};
  try {
    const fixture = JSON.parse(readFileSync(join(__dirname, "fixtures", "tracer.json"), "utf8"));
    fixture.topics = [
      { key, owner: "tracer_owner", title: `Stale perspectives ${unique}`, purpose: "Navigate newly recorded perspectives", members: [], related: [] },
    ];
    fixture.data_processing.approved_topics = [key];
    const fixturePath = join(directory, "fixture.json");
    writeFileSync(fixturePath, JSON.stringify(fixture));
    const seeded = JSON.parse(execFileSync(cli, ["seed", "--fixture", fixturePath, "--json"], {
      encoding: "utf8", env: process.env, stdio: ["ignore", "pipe", "pipe"],
    }));
    const topic = seeded.topics.find((entry: { key: string }) => entry.key === key)?.topic_id;
    if (!topic) throw new Error("Seed CLI did not return the stale-perspective topic");

    const owner = await context.newPage();
    await signIn(owner, "tracer_owner", ownerPassword, { defaultTimeout: null });
    await openEvidence(owner, topic);
    await openSession(owner, "always");
    // Hold live background reads to exercise a genuinely stale workbench even
    // though the normal SSE path would now refresh it automatically.
    let allowTargetRefresh = false;
    const staleReads = new Promise<void>(resolve => { releaseStaleReads = resolve; });
    await owner.route("**/*read_topic_workbench*", async route => {
      if (!allowTargetRefresh) await staleReads;
      await route.continue();
    });

    const writer = await context.newPage();
    await openEvidence(writer, topic);
    const record = await form(writer, "Record claim");
    const longUncertainty = `New capacity uncertainty ${unique} ${"불".repeat(inputBudget + 1)}`;
    await record.getByLabel("Claim body").fill(longUncertainty);
    await record.getByLabel("Contribution form").selectOption({ label: "Claim" });
    await record.getByLabel("Verification state").selectOption({ label: "Uncertainty" });
    const uncertainty = (await commit(writer, record, "Record claim")).target_id;
    const anchor = recordAnchor("claim", uncertainty);
    await expect(writer.locator(`#${anchor}`)).toContainText(longUncertainty);
    await expect(owner.locator(`#${anchor}`)).toHaveCount(0);

    const answer = await ask(owner, `Consider newly recorded perspectives ${unique}`);
    await perspectiveNotice(answer, [["View uncertainty 1", anchor]], "1 uncertainty");
    await expect(owner.locator(`#${anchor}`)).toHaveCount(0);
    allowTargetRefresh = true;
    await answer.getByRole("link", { name: "View uncertainty 1", exact: true }).click();
    await expect(owner).toHaveURL(new URL(`${routes.evidence(topic)}#${anchor}`, owner.url()).toString());
    await expect(owner.getByRole("button", { name: "Exploration view", exact: true })).toHaveAttribute("aria-pressed", "true");
    await expect(owner.locator(`#${anchor}`)).toBeVisible();
    await expect(owner.locator(`#${anchor}`)).toBeInViewport();
    await expect(owner.locator(`#${anchor}`)).toContainText(longUncertainty);
    releaseStaleReads();
  } finally {
    releaseStaleReads();
    await context.close();
    rmSync(directory, { recursive: true, force: true });
  }
});

async function ask(page: Page, question: string): Promise<Locator> {
  await page.getByRole("textbox", { name: "Question", exact: true }).fill(question);
  const [response] = await Promise.all([
    page.waitForResponse(response => response.url().includes("ask_topic_ai") && response.request().method() === "POST"),
    page.getByRole("button", { name: "Ask privately", exact: true }).click(),
  ]);
  expect(response.ok()).toBe(true);
  const answer = page.getByRole("region", { name: "Private AI facilitation", exact: true }).getByRole("article").filter({ has: page.getByText(question, { exact: true }) });
  await expect(answer.getByRole("heading", { name: "Private AI response", exact: true })).toBeVisible();
  await expect(page.getByRole("textbox", { name: "Question", exact: true })).toHaveValue("");
  return answer;
}

async function perspectiveNotice(answer: Locator, anchors: readonly (readonly [string, string])[], missingCounts: string) {
  const notice = partialPerspectiveNotice(answer);
  await expect(notice).toBeVisible();
  await expect(notice).toContainText("Some perspectives are missing.");
  await expect(notice.getByText(`Records not reflected in this answer: ${missingCounts}.`, { exact: true })).toBeVisible();
  // The shape symbol is the stylesheet's, with empty alternative text: shown before the first line, never in the page's text.
  expect(await partialPerspectiveSymbol(notice)).toMatch(/^"◐"/);
  await expect(notice.getByText("Some perspectives are missing.", { exact: true })).toBeVisible();
  await expect(notice).not.toContainText("◐");
  expect(await notice.evaluate(element => element.previousElementSibling?.textContent)).toBe("Private AI response");
  await expect(notice).not.toContainText(/evidence|inaccessible|not accessible/i);
  await expect(notice.getByRole("link")).toHaveCount(anchors.length);
  for (const [name, anchor] of anchors) {
    await expect(notice.getByRole("link", { name, exact: true })).toHaveAttribute("href", `#${anchor}`);
  }
  const accessibility = await notice.ariaSnapshot();
  expect(accessibility).toContain("Some perspectives are missing.");
  expect(accessibility).not.toContain("◐");
}

async function excludesPrivateContext(page: Page, privateValues: readonly string[]) {
  for (const surface of [await page.content(), await page.locator("body").ariaSnapshot(), await page.title()]) {
    for (const value of privateValues) expect(surface).not.toContain(value);
  }
}
