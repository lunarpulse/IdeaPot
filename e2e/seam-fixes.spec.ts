import { mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { randomUUID } from "node:crypto";
import { expect, test } from "@playwright/test";
import type { Browser, Locator, Page } from "@playwright/test";
import {
  answerQuestion, endpointCommit, fillCheckReason, form, formOutcome, goToArea, holdNextResponse, latestCheck, mainContent, openEvidence, openPrivatePanel, openSession,
  openUnderstanding, privatePanel, privatePanelToggle, recordAnchor, run, signIn, submitForm, toLastQuestion, understanding, understandingCommit, understandingSummary,
  workModeSimple, workModeConfirm, workModeKeep, workModeState, workModeSwitch,
} from "./support";

// Regression for the seam fixes of the epic 12 retrospective (RF-21): a request answered in an earlier visit of a screen neither tells its success
// sentence nor takes the focus in the new visit (A21), closing the private panel ends the success sentences of its forms (A22), and an explicit
// work-mode switch cancels the landing of an older pending record (A23). Every test seeds an owner made for it alone.
const ownerPassword = process.env.TRACER_OWNER_PASSWORD;
const observerPassword = process.env.TRACER_OBSERVER_PASSWORD;
if (!process.env.IDEAPOT_CLI || !ownerPassword || !observerPassword) throw new Error("Set IDEAPOT_CLI and both TRACER account passwords");

const checkRecorded = "Understanding check recorded.";
const insightSaved = "Insight saved.";

/** A topic owned by an account made for this test alone (own handle, the owner's tracer password). */
function seedSeamTopic(directory: string, unique: string, label: string) {
  const ownerHandle = `seam_owner_${unique.slice(0, 8)}`;
  const observerHandle = `seam_observer_${unique.slice(0, 8)}`;
  const key = `seam-fixes-${label}-${unique}`;
  const fixture = JSON.parse(readFileSync(join(__dirname, "fixtures", "tracer.json"), "utf8"));
  fixture.accounts = [{ handle: ownerHandle, password_env: "TRACER_OWNER_PASSWORD" }, { handle: observerHandle, password_env: "TRACER_OBSERVER_PASSWORD" }];
  fixture.topics = [{
    key, owner: ownerHandle, title: `Seam fixes ${label} ${unique}`, purpose: `Seams stay closed ${unique}`, members: [observerHandle],
    related: [{ handle: ownerHandle, reason: `Owns the pilot ${unique}` }, { handle: observerHandle, reason: `Reviews the pilot ${unique}` }],
  }];
  fixture.data_processing.approver = ownerHandle;
  fixture.data_processing.approved_topics = [key];
  const path = join(directory, `${randomUUID()}.json`);
  writeFileSync(path, JSON.stringify(fixture));
  const seeded = JSON.parse(run(["seed", "--fixture", path, "--json"]));
  const topic: string | undefined = seeded.topics.find((entry: { key: string }) => entry.key === key)?.topic_id;
  if (!topic) throw new Error(`Seed CLI omitted topic ${key}`);
  return { topic, ownerHandle };
}

/** The owner of a fresh topic, signed in on its understanding area with one key question added. */
async function understandingFixture(browser: Browser, label: string) {
  const directory = mkdtempSync(join(tmpdir(), `ideapot-seam-fixes-${label}-`));
  const context = await browser.newContext();
  const unique = randomUUID();
  const close = async () => { await context.close(); rmSync(directory, { recursive: true, force: true }); };
  try {
    const { topic, ownerHandle } = seedSeamTopic(directory, unique, label);
    const page = await context.newPage();
    await signIn(page, ownerHandle, ownerPassword!);
    await openUnderstanding(page, topic);
    const question = `What does the pilot include ${unique}?`;
    const add = await form(understanding(page), "Add key question");
    await add.getByLabel("Key question", { exact: true }).fill(question);
    await submitForm(page, add, "Add key question", understandingCommit);
    return { unique, topic, page, question, close };
  } catch (error) {
    await close();
    throw error;
  }
}

/** Fills the check form (opened when closed) on its last step, without submitting. */
async function fillCheck(page: Page, question: string, answer: string, reason: string): Promise<Locator> {
  const check = await form(understanding(page), "Check understanding");
  await answerQuestion(check, question, answer);
  await fillCheckReason(check, reason);
  return check;
}

/** Presses the filled check's submit with its response held; resolves once the request is on its way. `release` lets the answer through and returns it. */
async function submitHeld(page: Page, check: Locator) {
  const release = await holdNextResponse(page, "submit_understanding");
  const sent = page.waitForRequest(request => request.method() === "POST" && request.url().includes("submit_understanding"));
  await toLastQuestion(check);
  await check.getByRole("button", { name: "Check understanding", exact: true }).click();
  await sent;
  return release;
}

/** The element holding the focus, named for a failure message: tag, id and its label or text (first 60 characters). */
const describeActive = (page: Page) => page.evaluate(() => {
  const element = document.activeElement;
  if (!element) return "no active element";
  const label = (element.getAttribute("aria-label") ?? element.textContent ?? "").replace(/\s+/g, " ").trim().slice(0, 60);
  return `<${element.tagName.toLowerCase()}${element.id ? ` id="${element.id}"` : ""}> "${label}"`;
});

/** `toBeFocused` whose failure names what holds the focus instead. */
async function expectFocused(page: Page, target: Locator, name: string) {
  try {
    await expect(target).toBeFocused();
  } catch (error) {
    throw new Error(`${name} does not hold the focus; the active element is ${await describeActive(page)}\n${(error as Error).message}`);
  }
}

/** Waits a few animation frames so that a late draw or focus move would have happened. */
async function settleFrames(page: Page) {
  for (let frame = 0; frame < 4; frame++) await page.evaluate(() => new Promise<void>(resolve => requestAnimationFrame(() => requestAnimationFrame(() => resolve()))));
}

test("a check answered in an earlier visit of Understanding tells no success sentence and takes no focus, while a check answered in the same visit does and the record shows either way", async ({ browser }) => {
  test.setTimeout(240_000);
  const fixture = await understandingFixture(browser, "visit");
  try {
    const { page, question, unique } = fixture;

    // Same visit: the sentence is drawn once.
    const first = await fillCheck(page, question, `Scope and owners ${unique}`, `First reading ${unique}`);
    await submitForm(page, first, "Check understanding", understandingCommit);
    await expect(formOutcome(page, "check-understanding")).toHaveText(checkRecorded);
    await expect(page.getByText(checkRecorded, { exact: true })).toHaveCount(1);

    // The next check's answer is held while the member goes to another area and comes back to a new visit of Understanding.
    const second = await fillCheck(page, question, `Scope, owners and costs ${unique}`, `Second reading ${unique}`);
    const release = await submitHeld(page, second);
    await goToArea(page, "evidence");
    await goToArea(page, "understanding");
    await expect(page.getByText(checkRecorded, { exact: true })).toHaveCount(0);

    // The member puts the focus on another control of the screen; the old answer then arrives.
    const elsewhere = mainContent(page);
    await elsewhere.focus();
    await settleFrames(page);
    await expectFocused(page, elsewhere, "#main-content");
    const answered = await release();
    expect(answered.ok()).toBe(true);
    const confirmed: { target_id: string } = await answered.json();
    const record = page.locator(`#${recordAnchor("check", confirmed.target_id)}`);
    await expect(record).toHaveCount(1);
    await expect(latestCheck(page)).toHaveCount(1);
    await expect(understandingSummary(page).locator("p").first()).toHaveText(/^Aligned at Topic v\d+\.$/);
    await settleFrames(page);

    // No sentence, no focus move: the record is in the area and the focus stays where the member put it.
    await expect(formOutcome(page, "check-understanding")).toHaveCount(0);
    await expect(page.getByText(checkRecorded, { exact: true })).toHaveCount(0);
    await expectFocused(page, elsewhere, "#main-content");
    await expect(record).not.toBeFocused();
  } finally { await fixture.close(); }
});

test("an explicit switch to simple view cancels the landing of a check still pending: the focus stays on the switch and the record is shown", async ({ browser }) => {
  test.setTimeout(240_000);
  const fixture = await understandingFixture(browser, "mode");
  try {
    const { page, question, unique } = fixture;
    const check = await fillCheck(page, question, `Scope and owners ${unique}`, `Reading before the switch ${unique}`);
    const release = await submitHeld(page, check);

    await expect(workModeSwitch(page)).toHaveAccessibleName("Switch to simple view");
    await workModeSwitch(page).click();
    // Either the switch applies at once or the confirmation names the held request; keeping the input is the same explicit switch.
    await expect(workModeConfirm(page).or(workModeState(page).filter({ hasText: workModeSimple }))).toBeVisible();
    if (await workModeConfirm(page).isVisible()) await workModeKeep(page).click();
    await expect(workModeState(page)).toHaveText(workModeSimple);
    await expect(workModeConfirm(page)).toHaveCount(0);
    await expectFocused(page, workModeSwitch(page), "#work-mode-switch");

    const answered = await release();
    expect(answered.ok()).toBe(true);
    const confirmed: { target_id: string } = await answered.json();
    const record = page.locator(`#${recordAnchor("check", confirmed.target_id)}`);
    await expect(record).toHaveCount(1);
    await expect(latestCheck(page)).toHaveCount(1);
    await settleFrames(page);

    await expectFocused(page, workModeSwitch(page), "#work-mode-switch");
    await expect(record).not.toBeFocused();
    // The record and its receipt stay (the switch only cancels the landing's focus), so the sentence is not asserted absent here.
    expect(await page.getByText(checkRecorded, { exact: true }).count()).toBeLessThanOrEqual(1);
  } finally { await fixture.close(); }
});

test("closing the private panel ends the success sentence of its insight form and the insight stays", async ({ browser }) => {
  test.setTimeout(240_000);
  const directory = mkdtempSync(join(tmpdir(), "ideapot-seam-fixes-panel-"));
  const context = await browser.newContext();
  try {
    const unique = randomUUID();
    const { topic, ownerHandle } = seedSeamTopic(directory, unique, "panel");
    const page = await context.newPage();
    await signIn(page, ownerHandle, ownerPassword!);
    await openEvidence(page, topic);
    await openSession(page, "always");

    const body = `The pilot leaves the cost owner open ${unique}`;
    const insightForm = await form(page, "Save insight");
    await insightForm.getByRole("textbox", { name: "Insight", exact: true }).fill(body);
    const saved = await submitForm<{ insights: { insight_id: string; body: string }[] }>(page, insightForm, "Save insight", endpointCommit("save_private_insight"));
    await expect(formOutcome(page, "private-insight")).toHaveText(insightSaved);
    const insight = page.locator(`#${recordAnchor("insight", saved.insights.filter(item => item.body === body).at(-1)!.insight_id)}`);
    await expect(insight).toContainText(body);

    // Close the panel and open it again: the sentence is gone, the insight is there.
    await privatePanelToggle(page).click();
    await expect(privatePanelToggle(page)).toHaveAttribute("aria-expanded", "false");
    await expect(privatePanel(page)).toBeHidden();
    await openPrivatePanel(page);
    await expect(formOutcome(page, "private-insight")).toHaveCount(0);
    await expect(page.getByText(insightSaved, { exact: true })).toHaveCount(0);
    await expect(insight).toHaveCount(1);
    await expect(privatePanel(page).getByRole("heading", { name: "Insight 1", exact: true })).toBeVisible();
    await expect(insight).toContainText(body);
  } finally {
    await context.close();
    rmSync(directory, { recursive: true, force: true });
  }
});
