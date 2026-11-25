import { mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { randomUUID } from "node:crypto";
import { expect, test } from "@playwright/test";
import type { Browser, Page, Request, Route } from "@playwright/test";
import {
  announced, answerPreview, applicationNotifications, ask, attention, attentionItems, attentionRead as readAttention, attentionText, captureSources, composer, dissentRow,
  expectSelection, form, goToArea, incoming, incomingState, itemByKey, itemLines, mainSettled, markRead, memberSections, noLeaks, notificationForm, notificationsRegion,
  openHome, openSession, openSettings, openTopic, openUnderstanding, permissionRow, privatePanel, readySettings, recordAnchor, recordAnnouncements, refusedTopicRead, replay,
  requestPreview, routes, run, saveSettings, sentList, settingsForm, signIn, signOut, useSettings, workbench,
} from "./support";
import type { Delivery, Settings } from "./support";

const cli = process.env.IDEAPOT_CLI;
const handles = ["tracer_owner", "tracer_observer", "tracer_consultant"] as const;
const passwords = [process.env.TRACER_OWNER_PASSWORD, process.env.TRACER_OBSERVER_PASSWORD, process.env.TRACER_CONSULTANT_PASSWORD];
const questionLimit = Number(process.env.IDEAPOT_QUESTION_LIMIT ?? "10");
if (!cli || passwords.some(value => !value)) throw new Error("Set IDEAPOT_CLI and all three TRACER account passwords");
if (!Number.isSafeInteger(questionLimit) || questionLimit < 2) throw new Error("Attention list scenarios require IDEAPOT_QUESTION_LIMIT >= 2");

type Item = {
  item_key: string; category: string; importance: string; topic_id: string; topic_title: string; reason: string; impact: string; action: string;
  premise?: { state: string; previous_state?: string; condition: string | null }; conditions?: string;
  links: { label: string; anchor: string }[]; since_micros: number; read: boolean; announce: boolean;
};
type AttentionList = { schema_version: number; scope_topic_id: string | null; read_at_micros: number; settings: Settings; summaries: unknown[]; items: Item[] };
type Session = { session_id: string; remaining: number; turns: { turn_id: string; question: string }[] };
type ExpertRequest = { request_id: string; session_id: string; source_turn_id: string; question: string; reason: string };

const IMMEDIATE: Settings = { expert_requests: "immediate", changes_affecting_me: "immediate" };
// R (the related expert) batches expert requests; dissent is never batchable.
const EXPERT_DAILY: Settings = { expert_requests: "daily_summary", changes_affecting_me: "immediate" };
const deliveryShort: Record<Delivery, string> = { immediate: "Immediately", daily_summary: "Once a day" };
const itemKeys = ["action", "announce", "category", "impact", "importance", "item_key", "links", "read", "reason", "since_micros", "topic_id", "topic_title"];
const since = /^Since -?\d{4,}-\d{2}-\d{2} \d{2}:\d{2}:\d{2} UTC$/;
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

const announcement = (page: Page) => attention(page).locator("#attention-announcement");
const itemsOfTopic = (page: Page, title: string) => attentionItems(page).filter({ has: page.getByText(`Topic: ${title}`, { exact: true }) });
const sentItem = (page: Page, question: string) => sentList(page).getByRole("listitem").filter({ hasText: `Question: ${question}` });

test("the related expert's batched request item and everyone's unresolved dissent, with persistent read marks", async ({ browser }) => {
  test.setTimeout(240_000);
  await withFixture(browser, async fixture => {
    const [owner, observer, consultant] = fixture.pages;
    // Baselines from the setup pages, before any setting changes.
    const sectionsBeforeSettings = [await memberSections(observer, fixture.topic), await memberSections(consultant, fixture.topic)];
    await fixture.applySettings();
    expect([await memberSections(observer, fixture.topic), await memberSections(consultant, fixture.topic)]).toEqual(sectionsBeforeSettings);
    for (const page of fixture.pages) await topicAttention(page, fixture.topic);

    // The owner sends a unique request to R while R's S-02 list is already loaded.
    await openSession(owner);
    const privateQuestion = `Private attention question ${fixture.unique}`;
    const { session } = await ask<Session>(owner, privateQuestion);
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
    await expect(itemLines(onTopic)).toHaveText(requestLines);
    await expect(onTopic.getByRole("link", { name: "Open the request", exact: true })).toHaveAttribute("href", `#${recordAnchor("incoming-request", sent.request_id)}`);
    await expect(onTopic.getByRole("button", { name: "Mark as read", exact: true })).toHaveAccessibleDescription(`Reason: ${reasons.incoming}`);
    // Listed live without a reload, but batched: this document never announced anything.
    await expect(announcement(observer)).toHaveText("");
    expect(await announced(observer)).toEqual([]);

    const home = await homeAttention(observer, list => list.items.some(item => item.item_key === request.item_key));
    expect(home.list.settings).toEqual(EXPERT_DAILY);
    const onHome = itemByKey(observer, request.item_key);
    await expect(onHome.locator("p")).toHaveText([requestLines[0], `Topic: ${fixture.title}`, ...requestLines.slice(1)]);
    await expect(onHome.getByRole("link", { name: "Open the request", exact: true })).toHaveAttribute("href", `/topic/${fixture.topic}#${recordAnchor("incoming-request", sent.request_id)}`);
    await expect(attention(observer).getByText("Change them under Settings in any of your topics.", { exact: true })).toBeVisible();
    for (const secret of secrets) expect(home.text).not.toContain(secret);
    await noLeaks(observer, secrets);
    await topicAttention(observer, fixture.topic, list => list.items.some(item => item.item_key === request.item_key));

    // Fence: a later public material proves the request commit precedes B's fresh reads.
    const fenceTitle = `Fence material ${fixture.unique}`;
    await goToArea(consultant, "evidence");
    workbench(fixture.directory, fixture.topic, handles[0], { RegisterMaterial: { filename: "fence.md", title: fenceTitle, body: `# ${fenceTitle}`, audience: "Topic members", original_location: null, source_revision: null, authored_at_micros: null } });
    await expect(consultant.getByRole("heading", { name: fenceTitle, exact: true })).toBeVisible();
    const unrelated = await topicAttention(consultant, fixture.topic);
    expect(unrelated.list.items).toEqual([]);
    await expect(attention(consultant).getByText("Nothing needs your attention right now.", { exact: true })).toBeVisible();
    // The overview just loaded shows the fence in its evidence and claims area.
    await goToArea(consultant, "evidence");
    await expect(consultant.getByRole("heading", { name: fenceTitle, exact: true })).toBeVisible();
    const unrelatedHome = await homeAttention(consultant);
    expect(unrelatedHome.list.items.filter(item => item.topic_id === fixture.topic)).toEqual([]);
    await expect(itemsOfTopic(consultant, fixture.title)).toHaveCount(0);
    for (const text of [unrelated.text, unrelatedHome.text]) {
      for (const secret of [...secrets, sent.request_id, request.item_key]) expect(text).not.toContain(secret);
    }
    await noLeaks(consultant, [...secrets, sent.request_id, request.item_key]);
    await topicAttention(consultant, fixture.topic);

    // B objects to the owner's claim: the contributor's own review item, announced immediately.
    const claim = record(fixture, `Pilot evidence is sufficient ${fixture.unique}`, "Uncertainty", null);
    const objectionReason = `The pilot sample is too small ${fixture.unique}`;
    const objection = workbench(fixture.directory, fixture.topic, handles[2], { RaiseObjection: { claim_id: claim, version: 1, cited_evidence: null, reason: objectionReason } }).target_id;
    const review = attentionItems(owner).filter({ has: owner.getByText(`Reason: ${reasons.objection}`, { exact: true }) });
    await expect(itemLines(review)).toHaveText(["Normal · Changes that affect you", `Reason: ${reasons.objection}`, "Impact: Your claim is under review.", "Needed action: Respond to the objection.", since, "Unread"]);
    await expect(review.getByRole("link", { name: "Open the objection", exact: true })).toHaveAttribute("href", `${routes.evidence(fixture.topic)}#${recordAnchor("claim", claim)}`);
    await expect.poll(() => attentionText(owner)).not.toContain(objectionReason);
    const reviewAnnouncement = announcementOf("Changes that affect you", reasons.objection);
    await expect.poll(() => announced(owner)).toContain(reviewAnnouncement);

    // The objection stays unresolved: every member sees and is told, whatever their settings.
    workbench(fixture.directory, fixture.topic, handles[0], { MaintainObjection: { objection_id: objection, version: 1, known_reason: `The owner keeps the claim ${fixture.unique}` } });
    const dissent = attentionRead(observer, fixture.topic, list => list.items.some(item => item.reason === reasons.unresolved));
    workbench(fixture.directory, fixture.topic, handles[0], { ResolveObjection: { objection_id: objection, version: 2, claim_version: 1, status: "Unresolved", known_reason: null, state: "Uncertainty", evidence: [], condition: null, result: `Members still disagree ${fixture.unique}` } });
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
      await expect(itemLines(item)).toHaveText([dissentHeading, `Reason: ${reasons.unresolved}`, "Impact: Members disagree about this claim.", "Needed action: Read the objection before relying on this claim.", since, "Unread"]);
      await expect(item.getByRole("link", { name: "Open the objection", exact: true })).toHaveAttribute("href", `${routes.evidence(fixture.topic)}#${recordAnchor("claim", claim)}`);
      await expect.poll(() => announced(page)).toContain(dissentAnnouncement);
      await expect.poll(() => attentionText(page)).not.toContain(objectionReason);
    }
    await expect(review).toHaveCount(0);
    expect(await announced(observer)).toEqual([dissentAnnouncement]);
    expect(await announced(consultant)).toEqual([dissentAnnouncement]);
    expect(await announced(owner)).toEqual([reviewAnnouncement, dissentAnnouncement]);

    // R marks the dissent read: it stays listed as Read for R only, and S-07/S-08 do not change.
    const sectionsBeforeRead = [await memberSections(observer, fixture.topic), await memberSections(consultant, fixture.topic)];
    await topicAttention(observer, fixture.topic, list => list.items.some(item => item.item_key === unresolved.item_key));
    await topicAttention(consultant, fixture.topic, list => list.items.some(item => item.item_key === unresolved.item_key));
    await markRead(observer, fixture.topic, unresolved.item_key);
    await expect(itemLines(itemByKey(observer, request.item_key)).last()).toHaveText("Unread");
    const reopened = await topicAttention(observer, fixture.topic, list => list.items.some(item => item.item_key === unresolved.item_key));
    expect(reopened.list.items.find(item => item.item_key === unresolved.item_key)?.read).toBe(true);
    await expect(itemLines(itemByKey(observer, unresolved.item_key)).last()).toHaveText("Read");
    await expect(itemByKey(observer, unresolved.item_key).getByRole("button", { name: "Mark as read", exact: true })).toHaveCount(0);
    const other = await topicAttention(consultant, fixture.topic, list => list.items.some(item => item.item_key === unresolved.item_key));
    expect(other.list.items.find(item => item.item_key === unresolved.item_key)?.read).toBe(false);
    await expect(itemLines(itemByKey(consultant, unresolved.item_key)).last()).toHaveText("Unread");
    expect([await memberSections(observer, fixture.topic), await memberSections(consultant, fixture.topic)]).toEqual(sectionsBeforeRead);
    await expect(attention(owner).getByRole("heading", { name: "Needs your attention", exact: true })).toBeVisible();
    // The owner never checked understanding: the owner's S-07 shows no check.
    await openUnderstanding(owner, fixture.topic);
    await expect(owner.getByText(/^Aligned at Topic/)).toHaveCount(0);
  });
});

test("a changed conditional premise reaches every member until the conclusion is reviewed, and finished actions leave the list despite read marks", async ({ browser }) => {
  test.setTimeout(240_000);
  await withFixture(browser, async fixture => {
    const [owner, observer, consultant] = fixture.pages;
    await fixture.applySettings();
    for (const page of fixture.pages) await topicAttention(page, fixture.topic);
    await openSession(owner);
    await ask<Session>(owner, `Private premise question ${fixture.unique}`);
    const sent = await sendRequest(owner, `Is the May start realistic ${fixture.unique}?`, `The plan depends on it ${fixture.unique}`);
    const request = attentionItems(observer).filter({ has: observer.getByText(`Reason: ${reasons.incoming}`, { exact: true }) });
    await expect(request).toHaveCount(1);

    // P is a conditional assumption that D depends on; P's review changes only its condition.
    const premise = record(fixture, `Pilot sites stay available ${fixture.unique}`, "Conditional assumption", `C1-${fixture.unique}`);
    const conclusion = record(fixture, `The rollout can start in May ${fixture.unique}`, "Uncertainty", null);
    workbench(fixture.directory, fixture.topic, handles[0], { RelateClaim: { claim_id: conclusion, related_claim_id: premise, kind: "Depends on" } });
    const changed = attentionRead(observer, fixture.topic, list => list.items.some(item => item.reason === reasons.premise));
    workbench(fixture.directory, fixture.topic, handles[0], { ReviewClaim: { claim_id: premise, version: 1, condition: `C2-${fixture.unique}`, state: "Conditional assumption", evidence: [], result: `Only the confirmation condition changed ${fixture.unique}` } });
    const premiseItem = (await changed).list.items.find(item => item.reason === reasons.premise)!;
    expect(premiseItem).toMatchObject({
      category: "dissent_and_premises", importance: "high", premise: { state: "Conditional assumption", condition: `C2-${fixture.unique}` },
      links: [{ label: "Open the conclusion", anchor: `claim-${conclusion}` }, { label: "Open the premise", anchor: `claim-${premise}` }], read: false, announce: true,
    });
    expect(premiseItem.premise?.previous_state).toBeUndefined();
    const premiseAnnouncement = announcementOf("Dissent and conditional premises", reasons.premise);
    for (const page of [observer, consultant]) {
      const item = itemByKey(page, premiseItem.item_key);
      await expect(itemLines(item)).toHaveText([dissentHeading, `Reason: ${reasons.premise}`, "Impact: A conclusion depends on this premise.", "Needed action: Review the conclusion.", `Premise: Conditional assumption · Condition: C2-${fixture.unique}`, since, "Unread"]);
      await expect(item.getByRole("link", { name: "Open the conclusion", exact: true })).toHaveAttribute("href", `${routes.evidence(fixture.topic)}#${recordAnchor("claim", conclusion)}`);
      await expect(item.getByRole("link", { name: "Open the premise", exact: true })).toHaveAttribute("href", `${routes.evidence(fixture.topic)}#${recordAnchor("claim", premise)}`);
      await expect.poll(() => announced(page)).toContain(premiseAnnouncement);
      // R's batched expert request was listed in this document but never announced.
      expect(await announced(page)).toEqual([premiseAnnouncement]);
    }

    // Reviewing the conclusion ends the item for everyone.
    workbench(fixture.directory, fixture.topic, handles[0], { ReviewClaim: { claim_id: conclusion, version: 1, condition: null, state: "Uncertainty", evidence: [], result: `Rechecked against the new condition ${fixture.unique}` } });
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
    await expect(itemLines(ownerAnswer)).toHaveText(["Normal · Expert requests", `Reason: ${reasons.answered}`, "Impact: An expert answer is available to you. It is not your understanding check.", "Needed action: Read the answer.", since, "Unread"]);
    await expect(ownerAnswer.getByRole("link", { name: "Open your request", exact: true })).toHaveAttribute("href", `#${recordAnchor("sent-request", sent.request_id)}`);
    await expect.poll(() => attentionText(owner)).not.toContain(answer);
    await expect.poll(() => announced(owner)).toContain(announcementOf("Expert requests", reasons.answered));
    await markRead(owner, fixture.topic, answerItem.item_key);
    await topicAttention(owner, fixture.topic, list => list.items.some(item => item.item_key === answerItem.item_key && item.read));
    await expect(itemLines(itemByKey(owner, answerItem.item_key)).last()).toHaveText("Read");

    // A dispute keeps the topic on R's S-01 until R loses access. The consultant records it: every member but the recorder is told.
    const disputing = record(fixture, `A May start is unrealistic ${fixture.unique}`, "Uncertainty", null);
    workbench(fixture.directory, fixture.topic, handles[2], { RelateClaim: { claim_id: disputing, related_claim_id: conclusion, kind: "Disputes" } });
    await homeAttention(observer, list => list.items.some(item => item.topic_id === fixture.topic && item.reason === reasons.dispute));
    await expect(itemsOfTopic(observer, fixture.title).filter({ has: observer.getByText(`Reason: ${reasons.dispute}`, { exact: true }) })).toHaveCount(1);
    await expect(attentionItems(owner).filter({ has: owner.getByText(`Reason: ${reasons.dispute}`, { exact: true }) })).toHaveCount(1);
    const recorder = await topicAttention(consultant, fixture.topic);
    expect(recorder.list.items.map(item => item.reason)).not.toContain(reasons.dispute);
    await expect(attentionItems(consultant).filter({ has: consultant.getByText(`Reason: ${reasons.dispute}`, { exact: true }) })).toHaveCount(0);

    fixture.removeObserver();
    await expect(itemByKey(owner, answerItem.item_key)).toHaveCount(0);
    const ownerAfter = await topicAttention(owner, fixture.topic, list => list.items.some(item => item.reason === reasons.dispute));
    expect(ownerAfter.list.items.map(item => item.item_key)).not.toContain(answerItem.item_key);
    await expect(itemByKey(owner, answerItem.item_key)).toHaveCount(0);
    const observerHome = await homeAttention(observer);
    expect(observerHome.list.items.filter(item => item.topic_id === fixture.topic)).toEqual([]);
    await expect(itemsOfTopic(observer, fixture.title)).toHaveCount(0);
    await openTopic(observer, fixture.topic, null);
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
    workbench(fixture.directory, fixture.topic, handles[0], { RelateClaim: { claim_id: disputing, related_claim_id: disputed, kind: "Disputes" } });
    await useSettings(consultant, fixture.topic, IMMEDIATE);
    const before = await topicAttention(consultant, fixture.topic, list => list.items.some(item => item.reason === reasons.dispute));
    expect(before.list.settings).toEqual(IMMEDIATE);
    const settingsLink = attention(consultant).getByRole("link", { name: "Notification settings", exact: true });
    await expect(settingsLink).toHaveAttribute("href", `/topics/${fixture.topic}/sharing-settings#notification-settings-heading`);

    // The attention list's settings link moves to the settings screen inside the frame (whose first visit starts the person's settings read)
    // and lands on the notification panel; the body of the read is taken as it arrives.
    let initial: Settings | undefined;
    const initialRead = consultant.waitForResponse(async response => {
      if (!response.url().includes("read_notification_settings") || !response.ok()) return false;
      initial = await response.json().catch(() => undefined) as Settings | undefined;
      return initial !== undefined;
    });
    await settingsLink.click();
    await expect(consultant).toHaveURL(new RegExp(`/topics/${fixture.topic}/sharing-settings#notification-settings-heading$`));
    await initialRead;
    expect(initial).toEqual(IMMEDIATE);
    await mainSettled(consultant);
    await readySettings(consultant);
    const region = notificationsRegion(consultant);
    await expect(region.getByRole("heading", { name: "Your notifications", exact: true })).toBeInViewport();
    await expect(region.getByText("These settings are yours and apply to all your topics. They only change how new items are announced: your attention list always shows every item you can act on, and no setting widens what you can see.", { exact: true })).toBeVisible();
    await expectSelection(consultant, IMMEDIATE);
    await expect(permissionRow(region, "Dissent and conditional premises")).toHaveText(dissentRow);
    // The categories are changed on demand: the form offers the two groups of two choices and the fixed dissent line.
    await form(region, notificationForm);
    await expect(settingsForm(consultant).getByText("Dissent and conditional premises: always shown immediately. This cannot be turned off.", { exact: true })).toBeVisible();
    // The form's own field set is an unnamed group; the two choices are the named ones, two radios each.
    for (const legend of ["Expert requests", "Changes that affect you"]) {
      await expect(settingsForm(consultant).getByRole("group", { name: legend, exact: true }).getByRole("radio")).toHaveCount(2);
    }
    await expect(settingsForm(consultant).locator("fieldset.choice-group")).toHaveCount(2);
    await expect(settingsForm(consultant).getByRole("radio")).toHaveCount(4);
    await expectSelection(consultant, IMMEDIATE);

    const changesDaily: Settings = { expert_requests: "immediate", changes_affecting_me: "daily_summary" };
    await saveSettings(consultant, changesDaily);
    expect(await openSettings(consultant, fixture.topic)).toEqual(changesDaily);
    const home = await homeAttention(consultant);
    expect(home.list.settings).toEqual(changesDaily);
    const after = await topicAttention(consultant, fixture.topic, list => list.settings.changes_affecting_me === "daily_summary");
    await expect(attention(consultant).getByText(settingsLine(changesDaily), { exact: true })).toBeVisible();
    expect(after.list.items.map(item => item.item_key).sort()).toEqual(before.list.items.map(item => item.item_key).sort());

    // B's nonmember topic is indistinguishable from an absent one: the frame's one refusal, without a personal section.
    const pages = [];
    for (const id of [fixture.other, randomUUID()]) {
      const refused = await refusedTopicRead(consultant, routes.sharingSettings(id), id);
      await expect(notificationsRegion(consultant)).toHaveCount(0);
      await expect(consultant.getByRole("form")).toHaveCount(0);
      pages.push({ text: await consultant.locator("body").innerText(), aria: await consultant.locator("body").ariaSnapshot(), title: await consultant.title(), read: refused.split(id).join("") });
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

test("the home list keeps one read on the wire: a visit reads once at the live connection's first frame, changes during a held read make one read after it, and the page moves on or signs out meanwhile", async ({ browser }) => {
  test.setTimeout(240_000);
  await withFixture(browser, async fixture => {
    // The observer, a member of the topic, keeps the home open; the owner's records are another member's live changes.
    const page = fixture.pages[1];
    const traffic = followRequests(page);
    await captureSources(page);
    const change = (body: string) => record(fixture, `${body} ${fixture.unique}`, "Uncertainty", null);
    const disputeItem = itemsOfTopic(page, fixture.title).filter({ has: page.getByText(`Reason: ${reasons.dispute}`, { exact: true }) });

    // A visit without changes reads once, under the cursor of the live connection's first frame.
    let { visit, connected } = await visitHome(page, traffic);

    // Another member changes the topic three more times while the read the first change started is held: no other read starts, and the
    // page has nothing else on the wire but its live connection.
    let hold = await holdHomeRead(page);
    try {
      let claim = "";
      const held = await heldAfter(page, visit, hold, 1, () => { claim = change("Pilot sites are ready"); });
      const atHold = (await applicationNotifications(page)).length;
      const disputing = change("Pilot sites are not ready");
      workbench(fixture.directory, fixture.topic, handles[0], { RelateClaim: { claim_id: disputing, related_claim_id: claim, kind: "Disputes" } });
      change("Pilot sites need a backup");
      await expect.poll(async () => (await applicationNotifications(page)).slice(atHold).filter(frame => frame.topic_id === fixture.topic).length,
        { message: "the three changes reached the page while its read is held" }).toBeGreaterThanOrEqual(3);
      await expect.poll(() => visit.live(), { message: "still only the live connection and the held read" }).toEqual(["events", "home read"]);
      expect(visit.posts.at(-1)?.request, "no home read started while one is held").toBe(held.request);
      // Every frame but a `share` wakes the home list (attention.rs ATTENTION_KINDS and the resets).
      const newest = (await applicationNotifications(page)).filter(frame => frame.kind !== "share").at(-1)?.cursor;
      // Answered (a `pending` answer is sent again under the same cursor), the held read is followed by exactly one read, under the newest
      // cursor of the changes; the list then shows the dispute.
      await hold.release();
      await expect.poll(() => visit.posts.some(post => post.minimum === newest && post.status === "ready"), { message: "a ready home read under the newest cursor" }).toBe(true);
      await expect(disputeItem).toHaveCount(1);
      await answered(visit);
      expect(homeReadsOf(visit.posts).map(read => read.minimum)).toEqual([connected, held.minimum, newest]);
      expect(visit.most, "home reads on the wire at once").toBe(1);
    } finally { await hold.release(); }

    // The page moves on while a read is held (the next change's): the next document loads within the page's usual timeout.
    hold = await holdHomeRead(page);
    try {
      await heldAfter(page, visit, hold, 3, () => change("Pilot sites change owners"));
      traffic.next();
      await openTopic(page, fixture.topic);
    } finally { await hold.release(); }
    expect(visit.most, "home reads on the wire at once").toBe(1);

    // A later visit reads once again, and signing out while its next read is held is not held up either.
    ({ visit } = await visitHome(page, traffic));
    hold = await holdHomeRead(page);
    try {
      await heldAfter(page, visit, hold, 1, () => change("Pilot sites report weekly"));
      traffic.next();
      await signOut(page);
    } finally { await hold.release(); }
    expect(visit.most, "home reads on the wire at once").toBe(1);
    await signIn(page, handles[1], passwords[1]!);
  });
});

test("without the live connection's first frame the home list still reads once, about three seconds after the visit starts and without a minimum, and the frame that comes later makes exactly one read after it", async ({ browser }) => {
  test.setTimeout(180_000);
  const context = await browser.newContext();
  try {
    const page = await context.newPage();
    await captureSources(page);
    // The home the sign-in lands on (its live connection not held) has read its list before the visit below is followed.
    const signedIn = attentionRead(page, null, () => true);
    await signIn(page, handles[1], passwords[1]!);
    await signedIn;
    const traffic = followRequests(page);
    // The visit's notification stream is held open without a frame, as a stream that stays silent, cannot open or keeps reconnecting.
    const streams: Route[] = [];
    await page.route("**/api/events", route => { streams.push(route); });
    const releaseStreams = async () => {
      await page.unroute("**/api/events");
      for (const route of streams.splice(0)) await route.continue().catch(() => {});
    };
    try {
      const visit = traffic.next();
      const read = attentionRead(page, null, () => true);
      // Awaited below; this only keeps a failure before then from surfacing as an unhandled rejection.
      read.catch(() => undefined);
      const started = performance.now();
      await openHome(page);
      // The list does not stay loading: once the wait for a first frame is over, one read, without a minimum, shows it.
      await expect(attention(page)).toBeVisible();
      await expect(attention(page), "the home list does not stay loading").not.toContainText("Loading attention items…", { timeout: 60_000 });
      const { list } = await read;
      await expect(attention(page).getByText(settingsLine(list.settings), { exact: true })).toBeVisible();
      expect(streams.length, "the visit's notification stream is held").toBeGreaterThan(0);
      expect(await applicationNotifications(page), "no frame reached the page").toEqual([]);
      await answered(visit);
      expect(homeReadsOf(visit.posts).map(entry => entry.minimum), "the visit's home reads").toEqual([null]);
      const waited = visit.posts[0].at - started;
      console.log(`[home-read] first home read ${Math.round(waited)} ms after the visit started, without a first frame`);
      // The product waits 3 s from its first render; 2 s from the visit's start leaves room for timer and scheduling jitter.
      expect(waited, "the read waited for a first frame before going without it").toBeGreaterThanOrEqual(2_000);
      expect(visit.most, "home reads on the wire at once").toBe(1);

      // The stream comes through: its first frame (a `resync`) makes exactly one more read, under the frame's cursor.
      await releaseStreams();
      await expect.poll(async () => (await applicationNotifications(page))[0]?.kind, { message: "the stream's first frame" }).toBe("resync");
      const [frame] = await applicationNotifications(page);
      await expect.poll(() => visit.posts.some(post => post.minimum === frame.cursor && post.status === "ready"), { message: "a ready home read under the frame's cursor" }).toBe(true);
      await answered(visit);
      expect(homeReadsOf(visit.posts).map(entry => entry.minimum), "the visit's home reads").toEqual([null, frame.cursor]);
      expect(visit.most, "home reads on the wire at once").toBe(1);
    } finally { await releaseStreams(); }
  } finally { await context.close(); }
});

/** A home list read (`read_attention_reflected` of every topic) a document sent: its minimum, when it was sent (`performance.now()` of the test) and, once answered, the answer's status. */
type HomePost = { request: Request; minimum: string | null; at: number; status?: string };
/** One document of a page: its home list reads, the most of them on the wire at once, and its requests on the wire now. */
type Visit = { posts: HomePost[]; most: number; live: () => string[] };
type Traffic = { next: () => Visit };

const isHomeRead = (request: Request) =>
  request.method() === "POST" && request.url().includes("read_attention_reflected") && (request.postDataJSON()?.topic_id ?? null) === null;

/** Follows `page`'s requests by document: `next()` starts following a new one, before the visit that loads it. */
function followRequests(page: Page): Traffic {
  type Followed = { visit: Visit; open: Set<Request>; reading: number };
  let current: Followed | undefined;
  const followed = new Map<Request, Followed>();
  page.on("request", request => {
    if (!current) return;
    followed.set(request, current);
    current.open.add(request);
    if (!isHomeRead(request)) return;
    current.visit.posts.push({ request, minimum: request.postDataJSON()?.minimum ?? null, at: performance.now() });
    current.visit.most = Math.max(current.visit.most, ++current.reading);
  });
  // The answer is read as it arrives: read later, it can be gone with its document.
  page.on("response", async response => {
    const post = followed.get(response.request())?.visit.posts.find(entry => entry.request === response.request());
    if (!post) return;
    try { post.status = String(JSON.parse(await response.text())?.status); } catch { post.status = "unreadable"; }
  });
  const ended = (request: Request) => {
    const owner = followed.get(request);
    if (owner?.open.delete(request) && isHomeRead(request)) owner.reading--;
  };
  page.on("requestfinished", ended);
  page.on("requestfailed", ended);
  return {
    next: () => {
      const open = new Set<Request>();
      const visit: Visit = {
        posts: [], most: 0,
        live: () => [...open].map(request => request.url().includes("/api/events") ? "events" : isHomeRead(request) ? "home read" : `${request.method()} ${new URL(request.url()).pathname}`).sort(),
      };
      current = { visit, open, reading: 0 };
      return visit;
    },
  };
}

/** Waits until every home read `visit` sent has its answer. */
async function answered(visit: Visit) {
  await expect.poll(() => visit.posts.every(post => post.status !== undefined), { message: "every home read the page sent has its answer" }).toBe(true);
}

/** The home reads among answered `posts`: each a run of posts under one minimum, sent again while answered `pending`, that ends `ready`. */
function homeReadsOf(posts: HomePost[]): { minimum: string | null; request: Request }[] {
  const reads: { minimum: string | null; request: Request }[] = [];
  let run: HomePost[] = [];
  for (const post of posts) {
    run.push(post);
    if (post.status !== "ready") continue;
    expect(run.map(entry => [entry.minimum, entry.status]), "a pending read is sent again under its minimum").toEqual(run.map((_, index) => [post.minimum, index === run.length - 1 ? "ready" : "pending"]));
    reads.push({ minimum: post.minimum, request: post.request });
    run = [];
  }
  expect(run.map(entry => entry.status), "every home read ends with a ready answer").toEqual([]);
  return reads;
}

/** Loads S-01 as a new document; its list shows its one read, sent once the live connection's first frame (a `resync`) came, under its cursor. */
async function visitHome(page: Page, traffic: Traffic): Promise<{ visit: Visit; connected: string }> {
  const visit = traffic.next();
  const read = attentionRead(page, null, () => true);
  await openHome(page);
  const { list } = await read;
  await expect(attention(page).getByText(settingsLine(list.settings), { exact: true })).toBeVisible();
  const [first] = await applicationNotifications(page);
  expect(first?.kind, "the live connection's first frame").toBe("resync");
  await answered(visit);
  expect(homeReadsOf(visit.posts).map(entry => entry.minimum)).toEqual([first.cursor]);
  expect(visit.most, "home reads on the wire at once").toBe(1);
  return { visit, connected: first.cursor };
}

type Hold = { held: Promise<Request>; release: () => Promise<void> };

/**
 * Holds the page's next home read until `release`: the server answers it meanwhile, the page does not get the answer. Other attention reads
 * pass. `release` lets the answer through (when the page still waits for it) and stops holding; calling it again does nothing.
 */
async function holdHomeRead(page: Page): Promise<Hold> {
  const gate = Promise.withResolvers<void>();
  const held = Promise.withResolvers<Request>();
  let claimed = false;
  const pattern = "**/*read_attention_reflected*";
  const handler = async (route: Route) => {
    if (claimed || !isHomeRead(route.request())) return route.fallback();
    claimed = true;
    held.resolve(route.request());
    // A page that left the document meanwhile, or closed, has dropped the request: nothing waits for the answer, and the server's answer
    // itself may not arrive (the request context goes with a closed page). Every call on the route is guarded alike.
    const response = await route.fetch().catch(() => undefined);
    await gate.promise;
    if (response) await route.fulfill({ response }).catch(() => {});
    else await route.abort().catch(() => {});
  };
  await page.route(pattern, handler);
  let releasing: Promise<void> | undefined;
  return {
    held: held.promise,
    release: () => releasing ??= (async () => {
      gate.resolve();
      await page.unroute(pattern, handler);
    })(),
  };
}

/**
 * Runs `change` (another member's record) and returns the home read it started, held by `hold`: the visit's next read after its `reads`
 * answered ones, under the cursor of a frame the change brought, with nothing else of the page on the wire but its live connection.
 */
async function heldAfter(page: Page, visit: Visit, hold: Hold, reads: number, change: () => void): Promise<{ request: Request; minimum: string | null }> {
  const frames = (await applicationNotifications(page)).length;
  change();
  const request = await hold.held;
  await expect.poll(() => visit.posts.at(-1)?.request === request, { message: "the held read is the visit's latest home read" }).toBe(true);
  expect(homeReadsOf(visit.posts.slice(0, -1)), "no home read between the visit's earlier ones and the held one").toHaveLength(reads);
  const minimum = visit.posts.at(-1)!.minimum;
  expect((await applicationNotifications(page)).slice(frames).map(frame => frame.cursor), "the held read is under a cursor the change brought").toContain(minimum);
  await expect.poll(() => visit.live(), { message: "only the live connection and the held read are on the wire" }).toEqual(["events", "home read"]);
  return { request, minimum };
}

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
      await openTopic(page, topic);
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

/** The owner records a claim without evidence. */
function record(fixture: Fixture, body: string, state: string, condition: string | null): string {
  return workbench(fixture.directory, fixture.topic, handles[0], { RecordClaim: { body, form: "Claim", state, evidence: [], condition, scope: null, review_result: null } }).target_id;
}

const attentionRead = (page: Page, scope: string | null, accept: (list: AttentionList) => boolean, timeout?: number) => readAttention<AttentionList>(page, scope, accept, timeout);

/** Loads S-02 and waits for its first attention read; the list is then the baseline for live announcements. */
async function topicAttention(page: Page, topic: string, accept: (list: AttentionList) => boolean = () => true) {
  const read = attentionRead(page, topic, accept);
  await openTopic(page, topic);
  const result = await read;
  await expect(attention(page).getByText(settingsLine(result.list.settings), { exact: true })).toBeVisible();
  return result;
}

/** Loads S-01. It reads every topic of the account, which grows with repeated suite runs. */
async function homeAttention(page: Page, accept: (list: AttentionList) => boolean = () => true) {
  const read = attentionRead(page, null, accept);
  await openHome(page);
  const result = await read;
  await expect(attention(page).getByText(settingsLine(result.list.settings), { exact: true })).toBeVisible({ timeout: 60_000 });
  return result;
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
  const preview = answerPreview(page);
  await expect(preview.getByText(`Answer: ${answer}`, { exact: true })).toBeVisible();
  const [response] = await Promise.all([
    page.waitForResponse(response => response.request().method() === "POST" && response.url().includes("answer_expert_request")),
    preview.getByRole("button", { name: "Send answer", exact: true }).click(),
  ]);
  expect(response.ok()).toBe(true);
  expect((await response.json()).response).toMatchObject({ state: "answered", answer, available: true });
  await expect(incomingState(page, sent)).toHaveText(`Answered — ${handles[0]} can see your answer.`);
}

