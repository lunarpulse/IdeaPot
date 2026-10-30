import { execFileSync } from "node:child_process";
import { mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { randomUUID } from "node:crypto";
import { expect, test } from "@playwright/test";
import type { Locator, Page } from "@playwright/test";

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
    await signIn(member, "tracer_observer", memberPassword);
    await member.goto(`/topic/${topic}`);
    await ready(member);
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
    await openSession(member);
    await ask(member, privateQuestion);

    await member.goto(`/topic/${otherTopic}`);
    await ready(member);
    const otherRecord = await form(member, "Record claim");
    await otherRecord.getByLabel("Claim body").fill(otherUncertainty);
    await otherRecord.getByLabel("Contribution form").selectOption({ label: "Claim" });
    await otherRecord.getByLabel("Verification state").selectOption({ label: "Uncertainty" });
    const otherUncertaintyId = (await commit(member, otherRecord, "Record claim")).target_id;
    await otherRecord.getByLabel("Claim body").fill(otherPremise);
    await otherRecord.getByLabel("Verification state").selectOption({ label: "If premise" });
    const otherPremiseId = (await commit(member, otherRecord, "Record claim")).target_id;
    const otherRelations = await form(member, "Relate claims");
    await otherRelations.getByLabel("From claim").selectOption(otherUncertaintyId);
    await otherRelations.getByLabel("Relation kind").selectOption({ label: "Disputes" });
    await otherRelations.getByLabel("To claim").selectOption(otherPremiseId);
    await commit(member, otherRelations, "Relate claims");

    const owner = await ownerContext.newPage();
    await signIn(owner, "tracer_owner", ownerPassword);
    await owner.goto(`/topic/${topic}`);
    await ready(owner);
    await expect(owner.getByRole("heading", { name: title, exact: true })).toBeVisible();
    await expect(owner.locator(`#claim-${citedCondition}`).getByText("1 cited evidence item(s) you cannot access — a limit of independent review, not a rebuttal", { exact: true })).toBeVisible();
    const ownerRecord = await form(owner, "Record claim");
    await ownerRecord.getByLabel("Claim body").fill("If demand doubles");
    await ownerRecord.getByLabel("Contribution form").selectOption({ label: "Insight" });
    await ownerRecord.getByLabel("Verification state").selectOption({ label: "If premise" });
    const premise = (await commit(owner, ownerRecord, "Record claim")).target_id;
    await openSession(owner);
    const completeQuestion = `Consider the current perspectives ${unique}`;
    const completeAnswer = await ask(owner, completeQuestion);
    await expect(completeAnswer.locator('[data-component="partial-perspective"]')).toHaveCount(0);
    await expect(completeAnswer).not.toContainText("Some perspectives are missing.");
    const privateValues = [secretTitle, secretBody, privateMaterial, privateQuestion, otherTitle, otherTopic, otherUncertainty, otherUncertaintyId, otherPremise, otherPremiseId];
    await excludesPrivateContext(owner, privateValues);

    // Each body's scalar-value length alone exceeds B, independently of block labels.
    const longUncertainty = `Unknown capacity ${unique} ${"불".repeat(inputBudget + 1)}`;
    const longCondition = `Conditional capacity ${unique} ${"조".repeat(inputBudget + 1)}`;
    await ownerRecord.getByLabel("Claim body").fill(longUncertainty);
    await ownerRecord.getByLabel("Verification state").selectOption({ label: "Uncertainty" });
    const uncertainty = (await commit(owner, ownerRecord, "Record claim")).target_id;
    await ownerRecord.getByLabel("Claim body").fill(longCondition);
    await ownerRecord.getByLabel("Verification state").selectOption({ label: "Conditional assumption" });
    await ownerRecord.getByLabel("Confirmation condition").fill("Measure peak load");
    const condition = (await commit(owner, ownerRecord, "Record claim")).target_id;
    const relations = await form(owner, "Relate claims");
    await relations.getByLabel("From claim").selectOption(condition);
    await relations.getByLabel("Relation kind").selectOption({ label: "Disputes" });
    await relations.getByLabel("To claim").selectOption(premise);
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
      ["View unresolved dissent 1", `relation-disputes-${condition}-${premise}`],
      ["View condition 1", `claim-${condition}`],
      ["View uncertainty 1", `claim-${uncertainty}`],
      ["View condition 2", `invariant-${invariant}`],
    ] as const;
    const missingCounts = "1 unresolved dissent, 2 conditions, 1 uncertainty";
    await perspectiveNotice(partialAnswer, anchors, missingCounts);
    await excludesPrivateContext(owner, privateValues);

    await owner.reload();
    await ready(owner);
    const facilitation = owner.getByRole("region", { name: "Private AI facilitation", exact: true });
    const restoredComplete = facilitation.getByRole("article").filter({ has: owner.getByText(completeQuestion, { exact: true }) });
    await expect(restoredComplete.getByRole("heading", { name: "Private AI response", exact: true })).toBeVisible();
    await expect(restoredComplete.locator('[data-component="partial-perspective"]')).toHaveCount(0);
    const restoredPartial = facilitation.getByRole("article").filter({ has: owner.getByText(partialQuestion, { exact: true }) });
    await perspectiveNotice(restoredPartial, anchors, missingCounts);
    await expect(facilitation.getByRole("article")).toHaveCount(2);
    for (const [name, anchor] of anchors) {
      await owner.getByRole("button", { name: "Official view", exact: true }).click();
      await expect(owner.getByRole("button", { name: "Official view", exact: true })).toHaveAttribute("aria-pressed", "true");
      await expect(owner.locator(`#${anchor}`)).not.toBeVisible();
      const detailRead = owner.waitForResponse(async response =>
        response.ok() && response.url().includes("read_topic_workbench")
        && (await response.json()).status === "ready");
      await restoredPartial.getByRole("link", { name, exact: true }).click();
      // Native fragment scrolling can precede the refreshed navigation's scroll effect.
      const { cursor } = await (await detailRead).json();
      await expect(owner.locator('[data-component="topic-workbench"]')).toHaveAttribute("data-reflected-cursor", cursor);
      await owner.evaluate(() => {
        const { promise, resolve } = Promise.withResolvers<void>();
        requestAnimationFrame(() => requestAnimationFrame(() => resolve()));
        return promise;
      });
      await expect(owner).toHaveURL(new URL(`/topic/${topic}#${anchor}`, owner.url()).toString());
      await expect(owner.getByRole("button", { name: "Exploration view", exact: true })).toHaveAttribute("aria-pressed", "true");
      await expect(owner.locator(`#${anchor}`)).toBeVisible();
      await expect(owner.locator(`#${anchor}`)).toBeInViewport();
    }
    await expect(owner.locator(`#invariant-${invariant}`)).toContainText(longInvariant);
    // Background invalidation must not replay a completed detail-navigation request.
    const main = owner.locator("main");
    await main.evaluate(element => { element.scrollTop = element.scrollHeight; });
    await expect(owner.locator(`#invariant-${invariant}`)).not.toBeInViewport();
    const commandPath = join(directory, "background-purpose.json");
    writeFileSync(commandPath, JSON.stringify({
      command_id: randomUUID(), topic_id: topic,
      action: { RevisePurpose: { purpose_version: 1, purpose: "Compare refreshed perspectives", reason: "External revision" } },
    }));
    execFileSync(cli, ["admin", "workbench", "--as", "tracer_owner", "--command", commandPath], { env: process.env, stdio: ["ignore", "pipe", "pipe"] });
    await expect(owner.locator('[data-component="topic-workbench"] header')).toContainText("Compare refreshed perspectives");
    await owner.evaluate(() => new Promise<void>(resolve => requestAnimationFrame(() => requestAnimationFrame(() => resolve()))));
    await expect(owner.locator(`#invariant-${invariant}`)).not.toBeInViewport();
    await restoredPartial.getByRole("link", { name: "View condition 2", exact: true }).click();
    await expect(owner.locator(`#invariant-${invariant}`)).toBeInViewport();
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
    await signIn(owner, "tracer_owner", ownerPassword);
    await owner.goto(`/topic/${topic}`);
    await ready(owner);
    await openSession(owner);
    // Hold live background reads to exercise a genuinely stale workbench even
    // though the normal SSE path would now refresh it automatically.
    let allowTargetRefresh = false;
    const staleReads = new Promise<void>(resolve => { releaseStaleReads = resolve; });
    await owner.route("**/*read_topic_workbench*", async route => {
      if (!allowTargetRefresh) await staleReads;
      await route.continue();
    });

    const writer = await context.newPage();
    await writer.goto(`/topic/${topic}`);
    await ready(writer);
    const record = await form(writer, "Record claim");
    const longUncertainty = `New capacity uncertainty ${unique} ${"불".repeat(inputBudget + 1)}`;
    await record.getByLabel("Claim body").fill(longUncertainty);
    await record.getByLabel("Contribution form").selectOption({ label: "Claim" });
    await record.getByLabel("Verification state").selectOption({ label: "Uncertainty" });
    const uncertainty = (await commit(writer, record, "Record claim")).target_id;
    const anchor = `claim-${uncertainty}`;
    await expect(writer.locator(`#${anchor}`)).toContainText(longUncertainty);
    await expect(owner.locator(`#${anchor}`)).toHaveCount(0);

    const answer = await ask(owner, `Consider newly recorded perspectives ${unique}`);
    await perspectiveNotice(answer, [["View uncertainty 1", anchor]], "1 uncertainty");
    await expect(owner.locator(`#${anchor}`)).toHaveCount(0);
    allowTargetRefresh = true;
    await answer.getByRole("link", { name: "View uncertainty 1", exact: true }).click();
    await expect(owner).toHaveURL(new URL(`/topic/${topic}#${anchor}`, owner.url()).toString());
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

async function signIn(page: Page, handle: string, password: string) {
  await page.goto("/login");
  await page.getByRole("textbox", { name: "Account handle" }).fill(handle);
  await page.getByLabel("Password", { exact: true }).fill(password);
  await page.getByRole("button", { name: "Sign in", exact: true }).click();
  await page.waitForURL("**/");
  await expect(page.locator('main[data-hydrated="true"]')).toBeVisible();
}

async function ready(page: Page) {
  await expect(page.locator('[data-component="topic-workbench"][data-hydrated="true"]')).toBeVisible();
}

async function form(page: Page, name: string): Promise<Locator> {
  const disclosure = page.locator("details").filter({ has: page.locator(":scope > summary", { hasText: new RegExp(`^${name}$`) }) });
  if (!(await disclosure.evaluate(element => (element as HTMLDetailsElement).open))) await disclosure.locator(":scope > summary").click();
  return disclosure.getByRole("form", { name, exact: true });
}

async function commit(page: Page, target: Locator, name: string): Promise<{ target_id: string }> {
  const refresh = page.waitForResponse(response => response.ok() && response.url().includes("read_topic_workbench"));
  const [response] = await Promise.all([
    page.waitForResponse(response => response.request().method() === "POST" && response.url().includes("submit_workbench")),
    target.getByRole("button", { name, exact: true }).click(),
  ]);
  expect(response.ok()).toBe(true);
  const result = await response.json();
  await expect(target.getByRole("status")).toHaveText("Committed.");
  await (await refresh).finished();
  await ready(page);
  return result;
}

async function openSession(page: Page) {
  await page.getByRole("button", { name: "Open private session", exact: true }).click();
  await expect(page.getByRole("button", { name: "Ask privately", exact: true })).toBeEnabled();
}

async function ask(page: Page, question: string): Promise<Locator> {
  await page.getByRole("textbox", { name: "Question", exact: true }).fill(question);
  const [response] = await Promise.all([
    page.waitForResponse(response => response.url().includes("ask_topic_ai") && response.request().method() === "POST"),
    page.getByRole("button", { name: "Ask privately", exact: true }).click(),
  ]);
  expect(response.ok(), await response.text()).toBe(true);
  const answer = page.getByRole("region", { name: "Private AI facilitation", exact: true }).getByRole("article").filter({ has: page.getByText(question, { exact: true }) });
  await expect(answer.getByRole("heading", { name: "Private AI response", exact: true })).toBeVisible();
  await expect(page.getByRole("textbox", { name: "Question", exact: true })).toHaveValue("");
  return answer;
}

async function perspectiveNotice(answer: Locator, anchors: readonly (readonly [string, string])[], missingCounts: string) {
  const notice = answer.locator('[data-component="partial-perspective"]');
  await expect(notice).toBeVisible();
  await expect(notice).toContainText("Some perspectives are missing.");
  await expect(notice.getByText(`Records not reflected in this answer: ${missingCounts}.`, { exact: true })).toBeVisible();
  await expect(notice.locator('[aria-hidden="true"]')).toHaveText("◐");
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
