import { mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { randomUUID } from "node:crypto";
import { expect, test } from "@playwright/test";
import type { Page } from "@playwright/test";
import {
  attention, attentionItems, attentionKeys, checkUnderstanding, cliLive, commit, decisionPanel, form, formOpener, formOutcome, formUnknown, goToArea, holdAttentionRead, holdNextResponse,
  itemByKey, itemLines, loseNextResponse, markDocument, markRead, onDemandUnit, openEvidence, openTopicAttention, openUnderstanding, readAgainReflected, recordClaimOutcome,
  run, shownTopicVersion, signIn, stateDecision, submitTo, understanding, workbench,
} from "./support";

const ownerPassword = process.env.TRACER_OWNER_PASSWORD;
const observerPassword = process.env.TRACER_OBSERVER_PASSWORD;
if (!process.env.IDEAPOT_CLI || !ownerPassword || !observerPassword) throw new Error("Set IDEAPOT_CLI and both TRACER account passwords");

/**
 * A topic whose owner and member are accounts made for this test alone (own handles, the tracer passwords): the attention items its changes raise
 * reach no account another spec reads, so the shared tracer accounts' home lists stay as the other specs expect.
 */
function seedLifetimeTopic(directory: string, unique: string, label: string) {
  const tag = unique.slice(0, 8);
  const ownerHandle = `lifetime_owner_${tag}`;
  const observerHandle = `lifetime_observer_${tag}`;
  const key = `success-lifetime-${label}-${unique}`;
  const fixture = JSON.parse(readFileSync(join(__dirname, "fixtures", "tracer.json"), "utf8"));
  fixture.accounts = [{ handle: ownerHandle, password_env: "TRACER_OWNER_PASSWORD" }, { handle: observerHandle, password_env: "TRACER_OBSERVER_PASSWORD" }];
  fixture.topics = [{
    key, owner: ownerHandle, title: `Success lifetime ${label} ${unique}`, purpose: `Success sentences end ${unique}`, members: [observerHandle],
    related: [{ handle: ownerHandle, reason: `Owns the pilot ${unique}` }, { handle: observerHandle, reason: `Reviews the pilot ${unique}` }],
  }];
  fixture.data_processing.approver = ownerHandle;
  fixture.data_processing.approved_topics = [key];
  const path = join(directory, `${randomUUID()}.json`);
  writeFileSync(path, JSON.stringify(fixture));
  const seeded = JSON.parse(run(["seed", "--fixture", path, "--json"]));
  const topic: string | undefined = seeded.topics.find((entry: { key: string }) => entry.key === key)?.topic_id;
  if (!topic) throw new Error(`Seed CLI omitted topic ${key}`);
  return { topic, ownerHandle, observerHandle };
}

/** Fills the claim form (opened when closed) with an uncertain claim of `body`, without submitting. */
async function fillClaim(page: Page, body: string) {
  const record = await form(page, "Record claim");
  await record.getByLabel("Claim body", { exact: true }).fill(body);
  await record.getByLabel("Contribution form", { exact: true }).selectOption({ label: "Claim" });
  await record.getByLabel("Verification state", { exact: true }).selectOption({ label: "Uncertainty" });
  return record;
}

const claimRecorded = "Claim recorded.";
const heading = (page: Page, body: string) => page.getByRole("heading", { name: body, exact: true });
/** The wrapper boxes of the decision panel that hold nothing: no text and no control, link, field or identified element. */
const emptyBoxes = (page: Page) => decisionPanel(page).locator("div.section").filter({ hasNotText: /\S/ }).filter({ hasNot: page.locator("button, a, input, select, textarea, form, [id]") });

test("an own record's success stands once, a follow-up replaces it, and leaving and returning ends it while the record and an unknown outcome stay", async ({ browser }) => {
  test.setTimeout(240_000);
  const directory = mkdtempSync(join(tmpdir(), "ideapot-success-lifetime-own-"));
  const context = await browser.newContext();
  try {
    const unique = randomUUID();
    const seeded = seedLifetimeTopic(directory, unique, "own");
    const page = await context.newPage();
    await signIn(page, seeded.ownerHandle, ownerPassword!);
    await openEvidence(page, seeded.topic);

    // Own record on the same screen: the sentence stands once.
    const first = `The pilot starts on Monday ${unique}`;
    await commit(page, await fillClaim(page, first), "Record claim");
    await expect(recordClaimOutcome(page)).toHaveText(claimRecorded);
    await expect(page.getByText(claimRecorded, { exact: true })).toHaveCount(1);
    await expect(heading(page, first)).toHaveCount(1);

    // A follow-up change by the member on that surface ends the first sentence: the second claim's answer is lost, so the form says the outcome is unknown and no success is drawn.
    const second = `The pilot has two teams ${unique}`;
    const lost = await loseNextResponse(page, "submit_workbench");
    const retained = await fillClaim(page, second);
    await retained.getByRole("button", { name: "Record claim", exact: true }).click();
    await expect(retained.getByRole("alert")).toHaveText(formUnknown);
    const sent = lost();
    await expect(recordClaimOutcome(page)).toHaveCount(0);
    await expect(page.getByText(claimRecorded, { exact: true })).toHaveCount(0);

    // Leaving and returning (a router move, no reload) keeps the unknown outcome, the draft and its resend.
    const sameDocument = await markDocument(page);
    await goToArea(page, "decision");
    await goToArea(page, "evidence");
    await sameDocument();
    const again = await form(page, "Record claim");
    await expect(again.getByRole("alert")).toHaveText(formUnknown);
    await expect(again.getByLabel("Claim body", { exact: true })).toHaveValue(second);

    // The same submit sends the very same request and confirms it: the success is drawn once.
    const confirmed = await commit(page, again, "Record claim");
    expect(JSON.parse(sent.text).target_id).toBe(confirmed.target_id);
    await expect(recordClaimOutcome(page)).toHaveText(claimRecorded);
    await expect(page.getByText(claimRecorded, { exact: true })).toHaveCount(1);

    // Leaving and returning: the sentence is gone, both records are in the list, each once.
    await goToArea(page, "overview");
    await goToArea(page, "evidence");
    await sameDocument();
    await expect(recordClaimOutcome(page)).toHaveCount(0);
    await expect(page.getByText(claimRecorded, { exact: true })).toHaveCount(0);
    await expect(heading(page, first)).toHaveCount(1);
    await expect(heading(page, second)).toHaveCount(1);
  } finally {
    await context.close();
    rmSync(directory, { recursive: true, force: true });
  }
});

test("a statement's success ends when another member's change moves the topic version, and no empty box is drawn around an untouched proposal", async ({ browser }) => {
  test.setTimeout(300_000);
  const directory = mkdtempSync(join(tmpdir(), "ideapot-success-lifetime-version-"));
  const context = await browser.newContext();
  try {
    const unique = randomUUID();
    const seeded = seedLifetimeTopic(directory, unique, "version");
    const owner = await context.newPage();
    await signIn(owner, seeded.ownerHandle, ownerPassword!);
    await openUnderstanding(owner, seeded.topic);

    // The key question and the owner's check come first; the decision area then has no wording.
    const question = `What does the pilot include ${unique}?`;
    const add = await form(understanding(owner), "Add key question");
    await add.getByLabel("Key question", { exact: true }).fill(question);
    await submitTo(owner, add, "Add key question", "understanding");
    await checkUnderstanding(owner, question, `The owner understands the pilot ${unique}`, `The owner checked the pilot ${unique}`);
    await goToArea(owner, "decision");
    await readAgainReflected(owner, decisionPanel(owner), "read_topic_agreement_reflected");

    // Positive control: with no wording yet, the proposal's opener is offered and its wrapper is drawn around it.
    const opener = formOpener(decisionPanel(owner), "Propose decision wording");
    await expect(opener).toBeVisible();
    await expect(onDemandUnit(owner, "propose-wording")).toHaveCount(1);
    await expect(onDemandUnit(owner, "propose-wording")).toHaveClass(/\bsection\b/);
    await expect(onDemandUnit(owner, "propose-wording").locator("[id='propose-wording-toggle']")).toHaveCount(1);
    await expect(emptyBoxes(owner)).toHaveCount(0);

    const propose = await form(decisionPanel(owner), "Propose decision wording");
    await propose.getByLabel("Decision wording", { exact: true }).fill(`Run a two-team pilot ${unique}`);
    await submitTo(owner, propose, "Propose decision wording", "agreement");
    await expect(formOutcome(owner, "propose-wording")).toHaveText("Decision wording proposed.");

    // Leaving and returning ends that sentence; with a decision present and the proposal untouched no empty bordered box stands where it was.
    await goToArea(owner, "evidence");
    await goToArea(owner, "decision");
    await readAgainReflected(owner, decisionPanel(owner), "read_topic_agreement_reflected");
    await expect(decisionPanel(owner).getByRole("heading", { name: /^Decision wording v1 · Topic v\d+$/ })).toBeVisible();
    await expect(formOutcome(owner, "propose-wording")).toHaveCount(0);
    await expect(owner.getByText("Decision wording proposed.", { exact: true })).toHaveCount(0);
    await expect(owner.locator("[id='propose-wording-toggle']")).toHaveCount(0);
    await expect(onDemandUnit(owner, "propose-wording")).toHaveCount(0);
    await expect(emptyBoxes(owner)).toHaveCount(0);
    // A box that has content stays: the wording's revision opener keeps its wrapper.
    await expect(formOpener(decisionPanel(owner), "Revise wording")).toBeVisible();

    // The owner's statement says it was recorded.
    await stateDecision(owner, "Hold", "RelatedMembers", `The owner holds until the costs are known ${unique}`);
    await expect(formOutcome(owner, "record-statement")).toHaveText("Statement recorded.");
    const before = await shownTopicVersion(decisionPanel(owner));

    // Another member's change raises the topic version past the statement's: the sentence goes, the statement stays.
    const material = workbench(directory, seeded.topic, seeded.observerHandle, {
      RegisterMaterial: { filename: "source.md", title: `Pilot log ${unique}`, body: `# Pilot log ${unique}`, audience: "Topic members", original_location: null, source_revision: null, authored_at_micros: null },
    }).target_id;
    workbench(directory, seeded.topic, seeded.observerHandle, {
      ReviseMaterial: { material_id: material, version: 1, filename: "source.md", body: `# Pilot log v2 ${unique}`, reason: `Revised ${unique}` },
    });
    await expect.poll(() => shownTopicVersion(decisionPanel(owner)), cliLive).toBeGreaterThan(before);
    await expect(formOutcome(owner, "record-statement")).toHaveCount(0);
    await expect(owner.getByText("Statement recorded.", { exact: true })).toHaveCount(0);
    await expect(emptyBoxes(owner)).toHaveCount(0);
  } finally {
    await context.close();
    rmSync(directory, { recursive: true, force: true });
  }
});

const markedLine = "Marked as read.";
const outcomeId = "#attention-mark-outcome";

/** Counts the times the focus arrived on the mark's outcome line in this document (the page remembers it; read with `outcomeFocuses`). */
async function countOutcomeFocuses(page: Page) {
  await page.evaluate(() => {
    Reflect.set(window, "__outcomeFocuses", 0);
    document.addEventListener("focusin", event => {
      if ((event.target as Element).id === "attention-mark-outcome") Reflect.set(window, "__outcomeFocuses", (Reflect.get(window, "__outcomeFocuses") as number) + 1);
    });
  });
}
/** The focus arrivals counted so far, read after a few animation frames so that a second request would have shown. */
async function outcomeFocuses(page: Page): Promise<number> {
  await page.evaluate(() => new Promise<void>(resolve => requestAnimationFrame(() => requestAnimationFrame(() => requestAnimationFrame(() => resolve())))));
  return page.evaluate(() => Reflect.get(window, "__outcomeFocuses") as number);
}

test("Mark as read in a long list puts its one result inside the marked item, focuses it once and keeps the item in view", async ({ browser }) => {
  test.setTimeout(420_000);
  const directory = mkdtempSync(join(tmpdir(), "ideapot-success-lifetime-mark-"));
  const context = await browser.newContext();
  try {
    const unique = randomUUID();
    const seeded = seedLifetimeTopic(directory, unique, "mark");
    // The owner's disputes of one claim each reach the observer as an item of their own.
    const claims = Array.from({ length: 14 }, (_, index) => workbench(directory, seeded.topic, seeded.ownerHandle, {
      RecordClaim: { body: `Pilot scope ${unique} proposal ${index}`, form: "Claim", state: "Uncertainty", evidence: [], condition: null, scope: null, review_result: null },
    }).target_id);
    for (const claim of claims.slice(1)) workbench(directory, seeded.topic, seeded.ownerHandle, { RelateClaim: { claim_id: claim, related_claim_id: claims[0], kind: "Disputes" } });

    const observer = await context.newPage();
    await signIn(observer, seeded.observerHandle, observerPassword!);
    const list = await openTopicAttention<{ items: { item_key: string; read: boolean }[] }>(observer, seeded.topic);
    expect(list.items.length).toBeGreaterThanOrEqual(12);
    await expect.poll(async () => (await attentionKeys(observer)).length).toBe(list.items.length);
    const keys = (await attentionKeys(observer)) as string[];
    const last = itemByKey(observer, keys.at(-1)!);
    const outcome = attention(observer).locator(outcomeId);
    await countOutcomeFocuses(observer);
    await expect(outcome).toHaveCount(0);

    // A middle item: its result is inside its own list item, focused once, in view; the end of the list was not scrolled to.
    const middle = itemByKey(observer, keys[Math.floor(keys.length / 2)]);
    await middle.scrollIntoViewIfNeeded();
    await markRead(observer, seeded.topic, keys[Math.floor(keys.length / 2)]);
    await expect(outcome).toHaveCount(1);
    await expect(middle.locator(outcomeId)).toHaveText(markedLine);
    await expect(outcome).toBeInViewport();
    await expect(middle).toBeInViewport();
    await expect(last).not.toBeInViewport();
    expect(await outcomeFocuses(observer)).toBe(1);
    await expect(observer.getByRole("status").filter({ hasText: /^Marked as read\.$/ })).toHaveCount(1);

    // The first item: the one result moves to it, still one element and one more focus.
    const first = itemByKey(observer, keys[0]);
    await first.scrollIntoViewIfNeeded();
    await markRead(observer, seeded.topic, keys[0]);
    await expect(outcome).toHaveCount(1);
    await expect(first.locator(outcomeId)).toHaveText(markedLine);
    await expect(middle.locator(outcomeId)).toHaveCount(0);
    await expect(outcome).toBeInViewport();
    await expect(last).not.toBeInViewport();
    expect(await outcomeFocuses(observer)).toBe(2);
    await expect(itemLines(first).last()).toHaveText("Read");

    // A late answer: the mark is pressed, the member moves to another area, then the answer arrives. It settles the item but draws no line and moves no focus there.
    const held = itemByKey(observer, keys[3]);
    await held.scrollIntoViewIfNeeded();
    const release = await holdNextResponse(observer, "mark_attention_read");
    await held.getByRole("button", { name: "Mark as read", exact: true }).click();
    await goToArea(observer, "evidence");
    const opener = formOpener(observer, "Record claim");
    await opener.focus();
    await expect(opener).toBeFocused();
    expect((await release()).ok()).toBe(true);
    await expect(opener).toBeFocused();
    await expect(observer.locator(outcomeId)).toHaveCount(0);
    expect(await outcomeFocuses(observer)).toBe(2);
    await goToArea(observer, "overview");
    await expect(itemLines(held).last()).toHaveText("Read");
    await expect(observer.locator(outcomeId)).toHaveCount(0);
    await expect(observer.getByText(markedLine, { exact: true })).toHaveCount(0);
    expect(await outcomeFocuses(observer)).toBe(2);

    // Mark all: the list's reread is held, so the control's row is still drawn when the answer arrives; the one result is that row's next sibling
    // (right after the control, not after the distant end of the list), outside every item, focused once.
    const markAllRow = observer.locator("#attention-mark-all").locator("xpath=..");
    const reread = await holdAttentionRead(observer, seeded.topic);
    try {
      const [response] = await Promise.all([
        observer.waitForResponse(candidate => candidate.request().method() === "POST" && candidate.url().includes("mark_attention_read")),
        attention(observer).getByRole("button", { name: "Mark all as read", exact: true }).click(),
      ]);
      expect(response.ok()).toBe(true);
      await expect(outcome).toHaveCount(1);
      await expect(outcome).toHaveText(markedLine);
      await expect(outcome).toBeFocused();
      await expect(markAllRow).toHaveCount(1);
      await expect(markAllRow.locator("xpath=following-sibling::*[1]")).toHaveAttribute("id", "attention-mark-outcome");
      await expect(attentionItems(observer).locator(outcomeId)).toHaveCount(0);
    } finally {
      await reread.release();
    }
    await expect(outcome).toHaveCount(1);
    await expect(attentionItems(observer).locator(outcomeId)).toHaveCount(0);
    expect(await outcomeFocuses(observer)).toBe(3);
    for (const key of keys) await expect(itemLines(itemByKey(observer, key)).last()).toHaveText("Read");
  } finally {
    await context.close();
    rmSync(directory, { recursive: true, force: true });
  }
});
