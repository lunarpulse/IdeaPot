import { execFileSync } from "node:child_process";
import { mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { randomUUID } from "node:crypto";
import { expect, test } from "@playwright/test";
import type { Browser, Page, Request, Response } from "@playwright/test";
import { ready } from "./support";

const cli = process.env.IDEAPOT_CLI;
const handles = ["tracer_owner", "tracer_observer", "tracer_consultant"] as const;
const passwords = [process.env.TRACER_OWNER_PASSWORD, process.env.TRACER_OBSERVER_PASSWORD, process.env.TRACER_CONSULTANT_PASSWORD];
const questionLimit = Number(process.env.IDEAPOT_QUESTION_LIMIT ?? "10");
if (!cli || passwords.some(value => !value)) throw new Error("Set IDEAPOT_CLI and all three TRACER account passwords");
if (!Number.isSafeInteger(questionLimit) || questionLimit < 2) throw new Error("Attention list scenarios require IDEAPOT_QUESTION_LIMIT >= 2");

type Delivery = "immediate" | "daily_summary";
type Settings = { expert_requests: Delivery; changes_affecting_me: Delivery };
type Item = {
  item_key: string; category: string; importance: string; topic_id: string; topic_title: string; reason: string; impact: string; action: string;
  premise?: { state: string; previous_state?: string; condition: string | null }; conditions?: string;
  links: { label: string; anchor: string }[]; since_micros: number; read: boolean; announce: boolean;
};
type AttentionList = { schema_version: number; scope_topic_id: string | null; read_at_micros: number; settings: Settings; summaries: unknown[]; items: Item[] };
type Session = { session_id: string; remaining: number; turns: { turn_id: string; question: string }[] };
type ExpertRequest = { request_id: string; session_id: string; source_turn_id: string; question: string; reason: string };
declare global {
  interface Window {
    attentionAnnouncements: string[];
  }
}

const IMMEDIATE: Settings = { expert_requests: "immediate", changes_affecting_me: "immediate" };
// R (the related expert) batches expert requests; dissent is never batchable.
const EXPERT_DAILY: Settings = { expert_requests: "daily_summary", changes_affecting_me: "immediate" };
const deliveryChoice: Record<Delivery, string> = { immediate: "Immediately", daily_summary: "Once a day, as a one-line summary" };
const deliveryShort: Record<Delivery, string> = { immediate: "Immediately", daily_summary: "Once a day" };
const settingGroups = [["Expert requests", "expert_requests"], ["Changes that affect you", "changes_affecting_me"]] as const;
const settingKeys = ["changes_affecting_me", "expert_requests"];
const itemKeys = ["action", "announce", "category", "impact", "importance", "item_key", "links", "read", "reason", "since_micros", "topic_id", "topic_title"];
const commandId = expect.stringMatching(/^[0-9a-f-]{36}$/);
const since = /^Since -?\d{4,}-\d{2}-\d{2} \d{2}:\d{2}:\d{2} UTC$/;
const readAt = /Read at -?\d{4,}-\d{2}-\d{2} \d{2}:\d{2}:\d{2} UTC/g;
const dissentHeading = "Important · Dissent and conditional premises";
const reasons = {
  incoming: `${handles[0]} asked you a clarification question.`,
  objection: `${handles[2]} raised an objection to your claim.`,
  unresolved: `An objection by ${handles[2]} remains unresolved.`,
  premise: "A premise of a conclusion changed.",
  answered: `${handles[1]} answered your request.`,
  dispute: `A claim by ${handles[0]} disputes another claim.`,
};
const announcementOf = (category: string, reason: string) => `New for you: ${category} — ${reason}`;
const settingsLine = (settings: Settings) =>
  `Notifications: Expert requests — ${deliveryShort[settings.expert_requests]} · Changes that affect you — ${deliveryShort[settings.changes_affecting_me]} · Dissent and conditional premises — Always immediately`;

const attention = (page: Page) => page.locator('[data-component="attention-list"]');
const announcement = (page: Page) => attention(page).locator("#attention-announcement");
const attentionItems = (page: Page) => attention(page).getByRole("list", { name: "Attention items", exact: true }).getByRole("listitem");
const itemByKey = (page: Page, key: string) => attention(page).locator(`li[data-item-key="${key}"]`);
const itemsOfTopic = (page: Page, title: string) => attentionItems(page).filter({ has: page.getByText(`Topic: ${title}`, { exact: true }) });
const notificationsRegion = (page: Page) => page.getByRole("region", { name: "Your notifications", exact: true });
const settingsForm = (page: Page) => notificationsRegion(page).getByRole("form", { name: "Your notification settings", exact: true });
const choice = (page: Page, legend: string, delivery: Delivery) =>
  settingsForm(page).getByRole("group", { name: legend, exact: true }).getByRole("radio", { name: deliveryChoice[delivery], exact: true });
const privatePanel = (page: Page) => page.getByRole("region", { name: "Private AI facilitation", exact: true });
const askButton = (page: Page) => privatePanel(page).getByRole("button", { name: "Ask privately", exact: true });
const questionInput = (page: Page) => privatePanel(page).getByRole("textbox", { name: "Question", exact: true });
const remaining = (page: Page) => privatePanel(page).getByText(/^Remaining questions: \d+$/);
const composer = (page: Page) => page.locator('[data-component="expert-request-composer"]');
const requestPreview = (page: Page) => page.locator('[data-component="expert-request-preview"]');
const sentItem = (page: Page, question: string) => page.locator('[data-component="sent-expert-requests"]').getByRole("listitem").filter({ hasText: `Question: ${question}` });
const incoming = (page: Page) => page.locator('[data-component="incoming-expert-requests"]');

test("the related expert's batched request item and everyone's unresolved dissent, with persistent read marks", async ({ browser }) => {
  test.setTimeout(240_000);
  await withFixture(browser, async fixture => {
    const [owner, observer, consultant] = fixture.pages;
    // Baselines from the freshly loaded setup pages, before any setting changes.
    const sectionsBeforeSettings = [await memberSections(observer), await memberSections(consultant)];
    await fixture.applySettings();
    for (const page of fixture.pages) await openTopic(page, fixture.topic);
    expect([await memberSections(observer), await memberSections(consultant)]).toEqual(sectionsBeforeSettings);

    // The owner sends a unique request to R while R's S-02 list is already loaded.
    await openSession(owner);
    const privateQuestion = `Private attention question ${fixture.unique}`;
    const { session } = await ask(owner, privateQuestion);
    const question = `Which pilot evidence needs an expert ${fixture.unique}?`;
    const reason = `The rollout depends on that evidence ${fixture.unique}`;
    const delivered = attentionRead(observer, fixture.topic, list => list.items.some(item => item.reason === reasons.incoming));
    const sent = await sendRequest(owner, question, reason);
    const { list: deliveredList, text: deliveredText } = await delivered;
    const request = deliveredList.items.find(item => item.reason === reasons.incoming)!;
    expect(request).toEqual({
      item_key: expect.stringMatching(/^[0-9a-f]{64}$/), category: "expert_requests", importance: "normal", topic_id: fixture.topic, topic_title: fixture.title,
      reason: reasons.incoming, impact: `${handles[0]} is waiting for your answer.`, action: `Answer it or tell ${handles[0]} you cannot answer.`,
      links: [{ label: "Open the request", anchor: `incoming-expert-question-${sent.request_id}` }], since_micros: expect.any(Number), read: false, announce: false,
    });
    const secrets = [question, reason, privateQuestion, session.session_id, sent.source_turn_id];
    for (const secret of secrets) expect(deliveredText).not.toContain(secret);
    const requestLines = ["Normal · Expert requests", `Reason: ${reasons.incoming}`, `Impact: ${handles[0]} is waiting for your answer.`, `Needed action: Answer it or tell ${handles[0]} you cannot answer.`, since, "Unread"];
    const onTopic = itemByKey(observer, request.item_key);
    await expect(onTopic.locator("p")).toHaveText(requestLines);
    await expect(onTopic.getByRole("link", { name: "Open the request", exact: true })).toHaveAttribute("href", `#incoming-expert-question-${sent.request_id}`);
    await expect(onTopic.getByRole("button", { name: "Mark as read", exact: true })).toHaveAccessibleDescription(`Reason: ${reasons.incoming}`);
    // Listed live without a reload, but batched: this document never announced anything.
    await expect(announcement(observer)).toHaveText("");
    expect(await announced(observer)).toEqual([]);

    const home = await openHome(observer, list => list.items.some(item => item.item_key === request.item_key));
    expect(home.list.settings).toEqual(EXPERT_DAILY);
    const onHome = itemByKey(observer, request.item_key);
    await expect(onHome.locator("p")).toHaveText([requestLines[0], `Topic: ${fixture.title}`, ...requestLines.slice(1)]);
    await expect(onHome.getByRole("link", { name: "Open the request", exact: true })).toHaveAttribute("href", `/topic/${fixture.topic}#incoming-expert-question-${sent.request_id}`);
    await expect(attention(observer).getByText("Change them under Sharing settings in any of your topics.", { exact: true })).toBeVisible();
    for (const secret of secrets) expect(home.text).not.toContain(secret);
    await noLeaks(observer, secrets);
    await openTopic(observer, fixture.topic, list => list.items.some(item => item.item_key === request.item_key));

    // Fence: a later public material proves the request commit precedes B's fresh reads.
    const fenceTitle = `Fence material ${fixture.unique}`;
    workbench(fixture, handles[0], { RegisterMaterial: { filename: "fence.md", title: fenceTitle, body: `# ${fenceTitle}`, audience: "Topic members", original_location: null, source_revision: null, authored_at_micros: null } });
    await expect(consultant.getByRole("heading", { name: fenceTitle, exact: true })).toBeVisible();
    const unrelated = await openTopic(consultant, fixture.topic);
    await expect(consultant.getByRole("heading", { name: fenceTitle, exact: true })).toBeVisible();
    expect(unrelated.list.items).toEqual([]);
    await expect(attention(consultant).getByText("Nothing needs your attention right now.", { exact: true })).toBeVisible();
    const unrelatedHome = await openHome(consultant);
    expect(unrelatedHome.list.items.filter(item => item.topic_id === fixture.topic)).toEqual([]);
    await expect(itemsOfTopic(consultant, fixture.title)).toHaveCount(0);
    for (const text of [unrelated.text, unrelatedHome.text]) {
      for (const secret of [...secrets, sent.request_id, request.item_key]) expect(text).not.toContain(secret);
    }
    await noLeaks(consultant, [...secrets, sent.request_id, request.item_key]);
    await openTopic(consultant, fixture.topic);

    // B objects to the owner's claim: the contributor's own review item, announced immediately.
    const claim = record(fixture, `Pilot evidence is sufficient ${fixture.unique}`, "Uncertainty", null);
    const objectionReason = `The pilot sample is too small ${fixture.unique}`;
    const objection = workbench(fixture, handles[2], { RaiseObjection: { claim_id: claim, version: 1, cited_evidence: null, reason: objectionReason } }).target_id;
    const review = attentionItems(owner).filter({ has: owner.getByText(`Reason: ${reasons.objection}`, { exact: true }) });
    await expect(review.locator("p")).toHaveText(["Normal · Changes that affect you", `Reason: ${reasons.objection}`, "Impact: Your claim is under review.", "Needed action: Respond to the objection.", since, "Unread"]);
    await expect(review.getByRole("link", { name: "Open the objection", exact: true })).toHaveAttribute("href", `#claim-${claim}`);
    await expect(attention(owner)).not.toContainText(objectionReason);
    const reviewAnnouncement = announcementOf("Changes that affect you", reasons.objection);
    await expect.poll(() => announced(owner)).toContain(reviewAnnouncement);

    // The objection stays unresolved: every member sees and is told, whatever their settings.
    workbench(fixture, handles[0], { MaintainObjection: { objection_id: objection, version: 1, known_reason: `The owner keeps the claim ${fixture.unique}` } });
    const dissent = attentionRead(observer, fixture.topic, list => list.items.some(item => item.reason === reasons.unresolved));
    workbench(fixture, handles[0], { ResolveObjection: { objection_id: objection, version: 2, claim_version: 1, status: "Unresolved", known_reason: null, state: "Uncertainty", evidence: [], condition: null, result: `Members still disagree ${fixture.unique}` } });
    const unresolved = (await dissent).list.items.find(item => item.reason === reasons.unresolved)!;
    expect(Object.keys(unresolved).sort()).toEqual(itemKeys);
    expect(unresolved).toMatchObject({
      category: "dissent_and_premises", importance: "high", topic_id: fixture.topic, topic_title: fixture.title,
      impact: "Members disagree about this claim.", action: "Read the objection before relying on this claim.",
      links: [{ label: "Open the objection", anchor: `claim-${claim}` }], read: false, announce: true,
    });
    const dissentAnnouncement = announcementOf("Dissent and conditional premises", reasons.unresolved);
    for (const page of [observer, consultant, owner]) {
      const item = itemByKey(page, unresolved.item_key);
      await expect(item.locator("p")).toHaveText([dissentHeading, `Reason: ${reasons.unresolved}`, "Impact: Members disagree about this claim.", "Needed action: Read the objection before relying on this claim.", since, "Unread"]);
      await expect(item.getByRole("link", { name: "Open the objection", exact: true })).toHaveAttribute("href", `#claim-${claim}`);
      await expect.poll(() => announced(page)).toContain(dissentAnnouncement);
      await expect(attention(page)).not.toContainText(objectionReason);
    }
    await expect(review).toHaveCount(0);
    expect(await announced(observer)).toEqual([dissentAnnouncement]);
    expect(await announced(consultant)).toEqual([dissentAnnouncement]);
    expect(await announced(owner)).toEqual([reviewAnnouncement, dissentAnnouncement]);

    // R marks the dissent read: it stays listed as Read for R only, and S-07/S-08 do not change.
    await openTopic(observer, fixture.topic, list => list.items.some(item => item.item_key === unresolved.item_key));
    await openTopic(consultant, fixture.topic, list => list.items.some(item => item.item_key === unresolved.item_key));
    const sectionsBeforeRead = [await memberSections(observer), await memberSections(consultant)];
    await markRead(observer, fixture.topic, unresolved.item_key);
    await expect(itemByKey(observer, request.item_key).locator("p").last()).toHaveText("Unread");
    const reopened = await openTopic(observer, fixture.topic, list => list.items.some(item => item.item_key === unresolved.item_key));
    expect(reopened.list.items.find(item => item.item_key === unresolved.item_key)?.read).toBe(true);
    await expect(itemByKey(observer, unresolved.item_key).locator("p").last()).toHaveText("Read");
    await expect(itemByKey(observer, unresolved.item_key).getByRole("button", { name: "Mark as read", exact: true })).toHaveCount(0);
    const other = await openTopic(consultant, fixture.topic, list => list.items.some(item => item.item_key === unresolved.item_key));
    expect(other.list.items.find(item => item.item_key === unresolved.item_key)?.read).toBe(false);
    await expect(itemByKey(consultant, unresolved.item_key).locator("p").last()).toHaveText("Unread");
    expect([await memberSections(observer), await memberSections(consultant)]).toEqual(sectionsBeforeRead);
    await expect(attention(owner).getByRole("heading", { name: "Needs your attention", exact: true })).toBeVisible();
    await expect(owner.getByText(/^Aligned at Topic/)).toHaveCount(0);
  });
});

test("a changed conditional premise reaches every member until the conclusion is reviewed, and finished actions leave the list despite read marks", async ({ browser }) => {
  test.setTimeout(240_000);
  await withFixture(browser, async fixture => {
    const [owner, observer, consultant] = fixture.pages;
    await fixture.applySettings();
    for (const page of fixture.pages) await openTopic(page, fixture.topic);
    await openSession(owner);
    await ask(owner, `Private premise question ${fixture.unique}`);
    const sent = await sendRequest(owner, `Is the May start realistic ${fixture.unique}?`, `The plan depends on it ${fixture.unique}`);
    const request = attentionItems(observer).filter({ has: observer.getByText(`Reason: ${reasons.incoming}`, { exact: true }) });
    await expect(request).toHaveCount(1);

    // P is a conditional assumption that D depends on; P's review changes only its condition.
    const premise = record(fixture, `Pilot sites stay available ${fixture.unique}`, "Conditional assumption", `C1-${fixture.unique}`);
    const conclusion = record(fixture, `The rollout can start in May ${fixture.unique}`, "Uncertainty", null);
    workbench(fixture, handles[0], { RelateClaim: { claim_id: conclusion, related_claim_id: premise, kind: "Depends on" } });
    const changed = attentionRead(observer, fixture.topic, list => list.items.some(item => item.reason === reasons.premise));
    workbench(fixture, handles[0], { ReviewClaim: { claim_id: premise, version: 1, condition: `C2-${fixture.unique}`, state: "Conditional assumption", evidence: [], result: `Only the confirmation condition changed ${fixture.unique}` } });
    const premiseItem = (await changed).list.items.find(item => item.reason === reasons.premise)!;
    expect(premiseItem).toMatchObject({
      category: "dissent_and_premises", importance: "high", premise: { state: "Conditional assumption", condition: `C2-${fixture.unique}` },
      links: [{ label: "Open the conclusion", anchor: `claim-${conclusion}` }, { label: "Open the premise", anchor: `claim-${premise}` }], read: false, announce: true,
    });
    expect(premiseItem.premise?.previous_state).toBeUndefined();
    const premiseAnnouncement = announcementOf("Dissent and conditional premises", reasons.premise);
    for (const page of [observer, consultant]) {
      const item = itemByKey(page, premiseItem.item_key);
      await expect(item.locator("p")).toHaveText([dissentHeading, `Reason: ${reasons.premise}`, "Impact: A conclusion depends on this premise.", "Needed action: Review the conclusion.", `Premise: Conditional assumption · Condition: C2-${fixture.unique}`, since, "Unread"]);
      await expect(item.getByRole("link", { name: "Open the conclusion", exact: true })).toHaveAttribute("href", `#claim-${conclusion}`);
      await expect(item.getByRole("link", { name: "Open the premise", exact: true })).toHaveAttribute("href", `#claim-${premise}`);
      await expect.poll(() => announced(page)).toContain(premiseAnnouncement);
      // R's batched expert request was listed in this document but never announced.
      expect(await announced(page)).toEqual([premiseAnnouncement]);
    }

    // Reviewing the conclusion ends the item for everyone.
    workbench(fixture, handles[0], { ReviewClaim: { claim_id: conclusion, version: 1, condition: null, state: "Uncertainty", evidence: [], result: `Rechecked against the new condition ${fixture.unique}` } });
    for (const page of [observer, consultant]) await expect(itemByKey(page, premiseItem.item_key)).toHaveCount(0);
    await expect(request).toHaveCount(1);
    await expect(attention(consultant).getByText("Nothing needs your attention right now.", { exact: true })).toBeVisible();

    // R answers: R's request item ends; the owner's answer item stays after a read mark.
    const answer = `Expert answer ${fixture.unique}`;
    const answered = attentionRead(owner, fixture.topic, list => list.items.some(item => item.reason === reasons.answered));
    await answerRequest(observer, sent, answer);
    await expect(request).toHaveCount(0);
    const answerItem = (await answered).list.items.find(item => item.reason === reasons.answered)!;
    expect(answerItem).toMatchObject({ category: "expert_requests", importance: "normal", links: [{ label: "Open your request", anchor: `sent-expert-question-${sent.request_id}` }], read: false, announce: true });
    const ownerAnswer = itemByKey(owner, answerItem.item_key);
    await expect(ownerAnswer.locator("p")).toHaveText(["Normal · Expert requests", `Reason: ${reasons.answered}`, "Impact: An expert answer is available to you. It is not your understanding check.", "Needed action: Read the answer.", since, "Unread"]);
    await expect(ownerAnswer.getByRole("link", { name: "Open your request", exact: true })).toHaveAttribute("href", `#sent-expert-question-${sent.request_id}`);
    await expect(attention(owner)).not.toContainText(answer);
    await expect.poll(() => announced(owner)).toContain(announcementOf("Expert requests", reasons.answered));
    await markRead(owner, fixture.topic, answerItem.item_key);
    await openTopic(owner, fixture.topic, list => list.items.some(item => item.item_key === answerItem.item_key && item.read));
    await expect(itemByKey(owner, answerItem.item_key).locator("p").last()).toHaveText("Read");

    // A dispute keeps the topic on R's S-01 until R loses access.
    const disputing = record(fixture, `A May start is unrealistic ${fixture.unique}`, "Uncertainty", null);
    workbench(fixture, handles[0], { RelateClaim: { claim_id: disputing, related_claim_id: conclusion, kind: "Disputes" } });
    await openHome(observer, list => list.items.some(item => item.topic_id === fixture.topic && item.reason === reasons.dispute));
    await expect(itemsOfTopic(observer, fixture.title).filter({ has: observer.getByText(`Reason: ${reasons.dispute}`, { exact: true }) })).toHaveCount(1);
    await expect(attentionItems(owner).filter({ has: owner.getByText(`Reason: ${reasons.dispute}`, { exact: true }) })).toHaveCount(1);

    fixture.removeObserver();
    await expect(itemByKey(owner, answerItem.item_key)).toHaveCount(0);
    const ownerAfter = await openTopic(owner, fixture.topic, list => list.items.some(item => item.reason === reasons.dispute));
    expect(ownerAfter.list.items.map(item => item.item_key)).not.toContain(answerItem.item_key);
    await expect(itemByKey(owner, answerItem.item_key)).toHaveCount(0);
    const observerHome = await openHome(observer);
    expect(observerHome.list.items.filter(item => item.topic_id === fixture.topic)).toEqual([]);
    await expect(itemsOfTopic(observer, fixture.title)).toHaveCount(0);
    await observer.goto(`/topic/${fixture.topic}`);
    await expect(observer.getByRole("heading", { name: "Topic unavailable", exact: true })).toBeVisible();
    await expect(attention(observer)).toHaveCount(0);
  });
});

test("S-12 personal notification settings persist, never change the list, and do not exist for a nonmember topic", async ({ browser }) => {
  test.setTimeout(180_000);
  await withFixture(browser, async fixture => {
    const consultant = fixture.pages[2];
    // A dispute every member can act on keeps the compared list non-empty.
    const disputed = record(fixture, `Pilot costs are covered ${fixture.unique}`, "Uncertainty", null);
    const disputing = record(fixture, `Pilot costs exceed the budget ${fixture.unique}`, "Uncertainty", null);
    workbench(fixture, handles[0], { RelateClaim: { claim_id: disputing, related_claim_id: disputed, kind: "Disputes" } });
    await useSettings(consultant, fixture.topic, IMMEDIATE);
    const before = await openTopic(consultant, fixture.topic, list => list.items.some(item => item.reason === reasons.dispute));
    expect(before.list.settings).toEqual(IMMEDIATE);
    await expect(attention(consultant).getByRole("link", { name: "Notification settings", exact: true })).toHaveAttribute("href", `/topics/${fixture.topic}/sharing-settings#notification-settings-heading`);

    const initialRead = consultant.waitForResponse(response => response.url().includes("read_notification_settings"));
    await consultant.getByRole("link", { name: "Sharing settings", exact: true }).click();
    await expect(consultant).toHaveURL(new RegExp(`/topics/${fixture.topic}/sharing-settings$`));
    const initial = await initialRead;
    expect(initial.ok()).toBe(true);
    expect(await initial.json()).toEqual(IMMEDIATE);
    const region = notificationsRegion(consultant);
    await expect(region.getByRole("heading", { name: "Your notifications", exact: true })).toBeVisible();
    await expect(region.getByText("These settings are yours and apply to all your topics. They only change how new items are announced: your attention list always shows every item you can act on, and no setting widens what you can see.", { exact: true })).toBeVisible();
    await expectSelection(consultant, IMMEDIATE);
    await expect(settingsForm(consultant).getByText("Dissent and conditional premises: always shown immediately. This cannot be turned off.", { exact: true })).toBeVisible();
    await expect(settingsForm(consultant).getByRole("group")).toHaveCount(2);
    await expect(settingsForm(consultant).getByRole("radio")).toHaveCount(4);

    const changesDaily: Settings = { expert_requests: "immediate", changes_affecting_me: "daily_summary" };
    await saveSettings(consultant, changesDaily);
    expect(await openSettings(consultant, fixture.topic)).toEqual(changesDaily);
    const home = await openHome(consultant);
    expect(home.list.settings).toEqual(changesDaily);
    const after = await openTopic(consultant, fixture.topic, list => list.settings.changes_affecting_me === "daily_summary");
    await expect(attention(consultant).getByText(settingsLine(changesDaily), { exact: true })).toBeVisible();
    expect(after.list.items.map(item => item.item_key).sort()).toEqual(before.list.items.map(item => item.item_key).sort());

    // B's nonmember topic is indistinguishable from an absent one, without a personal section.
    const pages = [];
    for (const id of [fixture.other, randomUUID()]) {
      const response = consultant.waitForResponse(response => response.url().includes("/api/read_sharing_policy"));
      await consultant.goto(`/topics/${id}/sharing-settings`);
      await expect(consultant.getByRole("heading", { name: "Topic unavailable", exact: true })).toBeVisible();
      const denied = await response;
      expect(denied.ok()).toBe(false);
      await expect(notificationsRegion(consultant)).toHaveCount(0);
      await expect(consultant.getByRole("form")).toHaveCount(0);
      pages.push({ text: await consultant.locator("body").innerText(), aria: await consultant.locator("body").ariaSnapshot(), title: await consultant.title(), status: denied.status(), dto: await denied.text() });
    }
    expect(pages[0]).toEqual(pages[1]);
    const reads = [];
    for (const id of [fixture.other, randomUUID()]) {
      const result = await replay(consultant, before.request, { topic_id: id, minimum: null });
      expect(result.ok).toBe(false);
      expect(result.text).toContain("not found");
      reads.push({ status: result.status, text: result.text });
    }
    expect(reads[0]).toEqual(reads[1]);
  });
});

/** Runs `body`, then always restores every fixture account to `Immediately` before closing. */
async function withFixture(browser: Browser, body: (fixture: Fixture) => Promise<void>) {
  const fixture = await setup(browser);
  let failure: unknown;
  try { await body(fixture); } catch (error) { failure = error; }
  const problems = await fixture.close();
  if (failure) throw failure;
  if (problems.length) throw new AggregateError(problems, "Could not restore the fixture accounts' notification settings");
}

type Fixture = {
  directory: string; unique: string; title: string; topic: string; other: string; pages: Page[];
  /** Owner and B `Immediately`, R `Once a day` for expert requests. */
  applySettings: () => Promise<void>;
  removeObserver: () => string;
  /** Restores `Immediately` for all three accounts, closes the contexts and returns restore failures. */
  close: () => Promise<unknown[]>;
};

async function setup(browser: Browser): Promise<Fixture> {
  const directory = mkdtempSync(join(tmpdir(), "ideapot-attention-list-"));
  const contexts = await Promise.all(handles.map(() => browser.newContext()));
  try {
    for (const context of contexts) await context.addInitScript(recordAnnouncements);
    const unique = randomUUID();
    const title = `Attention list ${unique}`;
    const fixture = JSON.parse(readFileSync(join(__dirname, "fixtures", "tracer.json"), "utf8"));
    fixture.accounts.push({ handle: handles[2], password_env: "TRACER_CONSULTANT_PASSWORD" });
    fixture.topics = [
      { key: `attention-${unique}`, owner: handles[0], title, purpose: "Show each member what they can act on now", members: [handles[1], handles[2]], related: [{ handle: handles[1], reason: `Reviews pilot evidence ${unique}` }] },
      { key: `attention-other-${unique}`, owner: handles[0], title: `Attention list other ${unique}`, purpose: "Keep the attention list scoped to members", members: [handles[1]], related: [] },
    ];
    fixture.data_processing.approved_topics = fixture.topics.map((topic: { key: string }) => topic.key);
    const path = join(directory, "fixture.json");
    writeFileSync(path, JSON.stringify(fixture));
    const seeded = JSON.parse(run(["seed", "--fixture", path, "--json"]));
    const topicId = (key: string): string => {
      const id = seeded.topics.find((entry: { key: string }) => entry.key === key)?.topic_id;
      if (!id) throw new Error(`Seed CLI omitted ${key}`);
      return id;
    };
    const ownerId: string | undefined = seeded.people.find((entry: { handle: string }) => entry.handle === handles[0])?.account_id;
    if (!ownerId) throw new Error(`Seed CLI omitted ${handles[0]}`);
    const topic = topicId(`attention-${unique}`);
    const other = topicId(`attention-other-${unique}`);
    const pages = await Promise.all(contexts.map(context => context.newPage()));
    for (const [index, page] of pages.entries()) {
      await signIn(page, handles[index], passwords[index]!);
      await page.goto(`/topic/${topic}`); await ready(page);
    }
    // Settings are personal and persist per account: each is read and changed
    // through a topic its account can still open (R may lose the first topic).
    const settingsTopics = [topic, other, topic];
    return {
      directory, unique, title, topic, other, pages,
      applySettings: async () => {
        for (const [index, wanted] of [IMMEDIATE, EXPERT_DAILY, IMMEDIATE].entries()) await useSettings(pages[index], settingsTopics[index], wanted);
      },
      removeObserver: () => run(["admin", "topic-member", "remove", "--topic", topic, "--actor-id", ownerId, "--member-handle", handles[1]]),
      close: async (): Promise<unknown[]> => {
        const problems: unknown[] = [];
        for (const [index, page] of pages.entries()) {
          try { await useSettings(page, settingsTopics[index], IMMEDIATE); } catch (error) { problems.push(error); }
        }
        await Promise.all(contexts.map(context => context.close()));
        rmSync(directory, { recursive: true, force: true });
        return problems;
      },
    };
  } catch (error) {
    await Promise.all(contexts.map(context => context.close()));
    rmSync(directory, { recursive: true, force: true });
    throw error;
  }
}

/** Records every non-empty text of the live announcement in this document, which is otherwise cleared by the next read. */
function recordAnnouncements() {
  window.attentionAnnouncements = [];
  const record = () => {
    const text = document.getElementById("attention-announcement")?.textContent ?? "";
    const history = window.attentionAnnouncements;
    if (text && history[history.length - 1] !== text) history.push(text);
  };
  new MutationObserver(record).observe(document, { childList: true, subtree: true, characterData: true });
}

async function announced(page: Page): Promise<string[]> {
  return page.evaluate(() => window.attentionAnnouncements);
}

function run(args: string[]): string {
  return execFileSync(cli!, args, { encoding: "utf8", env: process.env, stdio: ["ignore", "pipe", "pipe"] });
}

function workbench(fixture: Fixture, as: string, action: unknown): { target_id: string } {
  const path = join(fixture.directory, `${randomUUID()}.json`);
  writeFileSync(path, JSON.stringify({ command_id: randomUUID(), topic_id: fixture.topic, action }));
  return JSON.parse(run(["admin", "workbench", "--as", as, "--command", path]));
}

/** The owner records a claim without evidence. */
function record(fixture: Fixture, body: string, state: string, condition: string | null): string {
  return workbench(fixture, handles[0], { RecordClaim: { body, form: "Claim", state, evidence: [], condition, scope: null, review_result: null } }).target_id;
}

async function signIn(page: Page, handle: string, password: string) {
  page.setDefaultTimeout(15_000);
  await page.goto("/login");
  await page.getByRole("textbox", { name: "Account handle", exact: true }).fill(handle);
  await page.getByLabel("Password", { exact: true }).fill(password);
  await page.getByRole("button", { name: "Sign in", exact: true }).click();
  await page.waitForURL("**/");
  await expect(page.locator('main[data-hydrated="true"]')).toBeVisible();
}

/** Waits for a settled attention read of `scope` (null = S-01) whose list satisfies `accept`. */
async function attentionRead(page: Page, scope: string | null, accept: (list: AttentionList) => boolean, timeout = 60_000): Promise<{ list: AttentionList; text: string; request: Request }> {
  const response: Response = await page.waitForResponse(async candidate => {
    if (!candidate.url().includes("read_attention_reflected") || !candidate.ok()) return false;
    if ((candidate.request().postDataJSON()?.topic_id ?? null) !== scope) return false;
    const body = await candidate.json().catch(() => null);
    return body?.status === "ready" && accept(body.value);
  }, { timeout });
  const text = await response.text();
  return { list: JSON.parse(text).value as AttentionList, text, request: response.request() };
}

/** Loads S-02 and waits for its first attention read; the list is then the baseline for live announcements. */
async function openTopic(page: Page, topic: string, accept: (list: AttentionList) => boolean = () => true) {
  const read = attentionRead(page, topic, accept);
  await page.goto(`/topic/${topic}`); await ready(page);
  const result = await read;
  await expect(attention(page).getByText(settingsLine(result.list.settings), { exact: true })).toBeVisible();
  return result;
}

/** Loads S-01. It reads every topic of the account, which grows with repeated suite runs. */
async function openHome(page: Page, accept: (list: AttentionList) => boolean = () => true) {
  const read = attentionRead(page, null, accept);
  await page.goto("/");
  await expect(page.locator('main[data-hydrated="true"]')).toBeVisible();
  const result = await read;
  await expect(attention(page).getByText(settingsLine(result.list.settings), { exact: true })).toBeVisible({ timeout: 60_000 });
  return result;
}

/** The S-07 and S-08 sections as shown, without their read timestamps. */
async function memberSections(page: Page): Promise<string[]> {
  const texts: string[] = [];
  for (const id of ["understanding", "decision"]) {
    const section = page.locator(`section#${id}`);
    await expect(section).toHaveAttribute("data-hydrated", "true");
    await expect(section.locator("[data-reflected-cursor] > p").first()).toContainText("Topic v");
    texts.push((await section.innerText()).replace(readAt, "Read at [read timestamp]"));
  }
  return texts;
}

async function markRead(page: Page, scope: string, key: string) {
  const item = itemByKey(page, key);
  const button = item.getByRole("button", { name: "Mark as read", exact: true });
  await expect(button).toHaveAccessibleDescription(await item.locator('[id^="attention-reason-"]').innerText());
  const [response] = await Promise.all([
    page.waitForResponse(response => response.request().method() === "POST" && response.url().includes("mark_attention_read")),
    button.click(),
  ]);
  expect(response.ok()).toBe(true);
  expect(response.request().postDataJSON()).toEqual({ request: { command_id: commandId, topic_id: scope, item_keys: [key] } });
  await expect(attention(page).getByRole("status")).toHaveText("Marked as read.");
  await expect(item.locator("p").last()).toHaveText("Read");
  await expect(button).toHaveCount(0);
}

/** Opens S-12 directly and returns the person's settings read, checking the shown selection matches. */
async function openSettings(page: Page, topic: string): Promise<Settings> {
  const read = page.waitForResponse(response => response.url().includes("read_notification_settings"));
  await page.goto(`/topics/${topic}/sharing-settings`);
  const response = await read;
  expect(response.ok()).toBe(true);
  const settings = await response.json() as Settings;
  expect(Object.keys(settings).sort()).toEqual(settingKeys);
  await expectSelection(page, settings);
  return settings;
}

async function expectSelection(page: Page, settings: Settings) {
  for (const [legend, field] of settingGroups) {
    for (const delivery of ["immediate", "daily_summary"] as const) {
      if (delivery === settings[field]) await expect(choice(page, legend, delivery)).toBeChecked();
      else await expect(choice(page, legend, delivery)).not.toBeChecked();
    }
  }
}

async function saveSettings(page: Page, wanted: Settings) {
  for (const [legend, field] of settingGroups) await choice(page, legend, wanted[field]).check();
  const [response] = await Promise.all([
    page.waitForResponse(response => response.request().method() === "POST" && response.url().includes("set_notification_settings")),
    settingsForm(page).getByRole("button", { name: "Save notification settings", exact: true }).click(),
  ]);
  expect(response.ok()).toBe(true);
  expect(response.request().postDataJSON()).toEqual({ request: { command_id: commandId, ...wanted } });
  const saved = await response.json() as Settings;
  expect(Object.keys(saved).sort()).toEqual(settingKeys);
  expect(saved).toEqual(wanted);
  await expect(notificationsRegion(page).getByRole("status")).toHaveText("Notification settings saved.");
  await expectSelection(page, wanted);
}

async function useSettings(page: Page, topic: string, wanted: Settings) {
  const current = await openSettings(page, topic);
  if (current.expert_requests !== wanted.expert_requests || current.changes_affecting_me !== wanted.changes_affecting_me) await saveSettings(page, wanted);
}

async function openSession(page: Page) {
  const start = privatePanel(page).getByRole("button", { name: "Open private session", exact: true });
  if (await start.count()) await start.click();
  await expect(askButton(page)).toBeEnabled();
}

async function ask(page: Page, question: string): Promise<{ session: Session }> {
  await expect(askButton(page)).toBeEnabled();
  await questionInput(page).fill(question);
  const pending = page.waitForResponse(response => response.request().method() === "POST" && response.url().includes("ask_topic_ai"));
  await askButton(page).click();
  const response = await pending;
  expect(response.ok()).toBe(true);
  const session = await response.json() as Session;
  await expect(questionInput(page)).toHaveValue("");
  await expect(privatePanel(page).getByRole("article").filter({ has: page.getByText(question, { exact: true }) })).toBeVisible();
  await expect(remaining(page)).toHaveText(`Remaining questions: ${session.remaining}`);
  return { session };
}

/** The 4.5 flow from Q&A 1 to the related expert R: choose, preview, then send. */
async function sendRequest(page: Page, question: string, reason: string): Promise<ExpertRequest> {
  const listed = page.waitForResponse(response => response.request().method() === "POST" && response.url().includes("list_expert_candidates"));
  await privatePanel(page).getByRole("button", { name: "Ask an expert about Q&A 1", exact: true }).click();
  expect((await listed).ok()).toBe(true);
  const expertForm = composer(page).getByRole("form", { name: "Expert request", exact: true });
  await expertForm.getByRole("radio", { name: handles[1], exact: true }).check();
  await expertForm.getByRole("textbox", { name: "Question for the expert", exact: true }).fill(question);
  await expertForm.getByRole("textbox", { name: "Reason for asking", exact: true }).fill(reason);
  await expertForm.getByRole("button", { name: "Preview request", exact: true }).click();
  await expect(requestPreview(page).getByText(`Question: ${question}`, { exact: true })).toBeVisible();
  const [response] = await Promise.all([
    page.waitForResponse(response => response.request().method() === "POST" && response.url().includes("request_expert_clarification")),
    requestPreview(page).getByRole("button", { name: "Send request", exact: true }).click(),
  ]);
  expect(response.ok()).toBe(true);
  const sent = await response.json() as ExpertRequest;
  expect(sent).toMatchObject({ status: "pending", recipient_handle: handles[1], recipient_can_see: true, question, reason });
  await expect(composer(page)).toHaveCount(0);
  await expect(sentItem(page, question)).toHaveCount(1);
  return sent;
}

/** The 4.6 flow: R answers `sent` through the form and its preview. */
async function answerRequest(page: Page, sent: ExpertRequest, answer: string) {
  await incoming(page).getByRole("listitem").filter({ hasText: `Question: ${sent.question}` }).getByRole("button", { name: "Answer", exact: true }).click();
  const answerForm = incoming(page).getByRole("form", { name: "Expert answer", exact: true });
  await answerForm.getByRole("textbox", { name: "Your answer", exact: true }).fill(answer);
  await answerForm.getByRole("button", { name: "Preview answer", exact: true }).click();
  const preview = page.locator('[data-component="expert-answer-preview"]');
  await expect(preview.getByText(`Answer: ${answer}`, { exact: true })).toBeVisible();
  const [response] = await Promise.all([
    page.waitForResponse(response => response.request().method() === "POST" && response.url().includes("answer_expert_request")),
    preview.getByRole("button", { name: "Send answer", exact: true }).click(),
  ]);
  expect(response.ok()).toBe(true);
  expect((await response.json()).response).toMatchObject({ state: "answered", answer, available: true });
  await expect(incoming(page).locator(`#incoming-expert-state-${sent.request_id}`)).toHaveText(`Answered — ${handles[0]} can see your answer.`);
}

async function replay(page: Page, request: Request, body: unknown) {
  return page.evaluate(async input => {
    const response = await fetch(input.url, { method: input.method, headers: { "Content-Type": input.contentType }, body: JSON.stringify(input.body) });
    return { ok: response.ok, status: response.status, text: await response.text() };
  }, { url: request.url(), method: request.method(), contentType: request.headers()["content-type"] ?? "application/json", body });
}

async function noLeaks(page: Page, secrets: string[]) {
  for (const surface of [await page.content(), await page.locator("body").ariaSnapshot(), await page.title()]) {
    for (const secret of secrets) expect(surface).not.toContain(secret);
  }
}
