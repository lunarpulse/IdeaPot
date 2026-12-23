import { randomUUID } from "node:crypto";
import { expect, test } from "@playwright/test";
import type { Page } from "@playwright/test";
import {
  noSurfaceCodes, acceptanceImpact, agreeOnWording, answerImpact, answerReason, attentionRead, attentionReasons, checkUnderstanding,
  cliLive, containsJsonString, contextCause, decisionPanel, expectTopicVersion, events, goToArea, itemByKey, live, markedReviewImpact, noLeaks, noRelayRecords,
  notificationKeys, officialize, openClientRelay, openDecision, openPreview, openResultPreview, openTopicAttention, openUnderstanding, pastReview,
  poseClientQuestion, probe, readAnswer, readResponse, recheckAction, recordClientAnswer, recordClientNoResponse,
  recordClientRelay, recordClientReview, recordResultRelay, readyClientRelay, refusedTopicRead, relayCounts, relaySummary, relaySummaryCounts as counts,
  relaySummaryRead, relaySummaryReview as review, replay, reviewLine, reviewNotRelayed, reviewNotRelayedSince, reviewReason, reviewRelayed, run, seedTopicAccounts,
  routes, setupDecisionTopic, stateDecision, statementChangedImpact, statusLine, topicRevoked, understanding, utcDay, uuid, expectUnknownTarget,
} from "./support";
import { pin } from "./support";
import type { AttentionLink } from "./support";

if (!process.env.IDEAPOT_CLI || [process.env.TRACER_OWNER_PASSWORD, process.env.TRACER_OBSERVER_PASSWORD, process.env.TRACER_CONSULTANT_PASSWORD].some(value => !value)) {
  throw new Error("Set IDEAPOT_CLI and all three TRACER account passwords");
}
type Item = { item_key: string; topic_id: string; reason: string; impact: string; action: string; category: string; importance: string; links: AttentionLink[]; read: boolean };
type List = { items: Item[] };
type Summary = { questions: number; unconfirmed_questions: number; no_response_questions: number; statements: number; read_at_micros: number; official: null | { official_version: number; latest_client_review: unknown; latest_client_relay: unknown } };
const keys = (list: List) => list.items.map(item => item.item_key).sort();
const relayItems = (list: List) => list.items.filter(item => item.links.some(link => link.screen === "client_relay"));
const byReason = (list: List, reason: string) => {
  const item = list.items.find(candidate => candidate.reason === reason);
  expect(item, reason).toBeDefined();
  return item!;
};
const link = (label: string, anchor: string, screen: AttentionLink["screen"] = "client_relay"): AttentionLink => ({ label, anchor, screen });
const readAll = (pages: Page[], topic: string) => pages.map(page => attentionRead<List>(page, topic, () => true));
async function actorPage(page: Page, topic: string) {
  const actor = await page.context().newPage();
  await openClientRelay(actor, topic);
  return actor;
}
type Areas = { decision: Page; understanding: Page; stayed: () => Promise<void>; close: () => Promise<void> };
/**
 * Second tabs of `page`'s session on the decision and understanding areas of `topic`, opened before a change so `at` sees the change
 * arrive on both panels without navigating; the member then acts in them while `page` stays where it is.
 */
async function watchAreas(page: Page, topic: string): Promise<Areas> {
  const decision = await page.context().newPage();
  await openDecision(decision, topic);
  const understandingTab = await page.context().newPage();
  await openUnderstanding(understandingTab, topic);
  const pins = [await pin(decision), await pin(understandingTab)];
  return {
    decision, understanding: understandingTab,
    stayed: async () => { for (const check of pins) await check(); },
    close: async () => { await decision.close(); await understandingTab.close(); },
  };
}
/** The decision and understanding areas kept open in `areas` show topic version `version`, which arrived without navigating. */
async function at(areas: Areas, version: number) {
  await expectTopicVersion(decisionPanel(areas.decision), version, cliLive);
  await expectTopicVersion(understanding(areas.understanding), version, cliLive);
  await areas.stayed();
}
/** The decision and understanding areas of `page` show topic version `version` on a fresh read; the page ends on the understanding area. */
async function areasAt(page: Page, version: number) {
  await goToArea(page, "decision");
  await expectTopicVersion(decisionPanel(page), version, cliLive);
  await goToArea(page, "understanding");
  await expectTopicVersion(understanding(page), version, cliLive);
}
async function formalize(page: Page, version: number) {
  await goToArea(page, "decision");
  await openPreview(page);
  const command = await officialize(page);
  expect(command.response.ok(), await command.response.text()).toBe(true);
  expect((await command.response.json()).official_version).toBe(version);
}
/**
 * `noLeaks` on each of the topic's four screens (the single topic page these checks were written for held the workbench and both
 * panels), ending on the overview, where the attention list and the client relay summary read.
 */
async function noLeaksOnTopic(page: Page, secrets: string[]) {
  for (const area of ["evidence", "understanding", "decision", "overview"] as const) {
    await goToArea(page, area);
    await noLeaks(page, secrets);
  }
}

test("a context-changing client answer reaches related members and its question author live, and only their own action clears it", async ({ browser }) => {
  test.setTimeout(240_000);
  const fixture = await setupDecisionTopic(browser, "client-attention", () => {});
  try {
    const { pages, topic, unique } = fixture;
    const [owner, observer, consultant] = pages;
    const flow = await agreeOnWording(fixture, "Agree");
    for (const page of pages) {
      // The client relay line stands in the overview's area status.
      await goToArea(page, "overview");
      await expect(counts(page)).toHaveText(noRelayRecords, live);
      await expect(review(page)).toHaveCount(0);
      await expect(relaySummary(page).locator("#client-relay-link")).toHaveAttribute("href", `/topics/${topic}/client-relay`);
      await expect(relaySummary(page).getByRole("link", { name: "Open Client relay", exact: true })).toHaveCount(1);
    }
    const baseline = await Promise.all(pages.map(page => openTopicAttention<List>(page, topic)));
    const ownerActor = await actorPage(owner, topic);
    const consultantActor = await actorPage(consultant, topic);
    const questionReads = readAll(pages, topic);
    await poseClientQuestion(ownerActor, `Which boundary ${unique}?`);
    const questionLists = await Promise.all(questionReads);
    questionLists.forEach(({ list }, index) => expect(keys(list)).toEqual(keys(baseline[index])));
    await expect(counts(observer)).toHaveText(relayCounts(1, 1, 0, 0), live);
    const t = flow.topicVersion + 1;
    const cause = contextCause(1, "tracer_consultant", t);
    const answer = answerReason("tracer_consultant", 1, 1);
    await probe(owner);
    // The owner and the observer keep their decision and understanding areas open in second tabs from before the answer.
    const [ownerAreas, observerAreas] = [await watchAreas(owner, topic), await watchAreas(observer, topic)];
    const answeredReads = pages.map((page, index) => attentionRead<List>(page, topic, list => index === 2 || list.items.some(item => item.reason === cause)));
    const answerSummaries = [owner, observer].map(page => relaySummaryRead<Summary>(page, value => value.statements === 1));
    const quote = `Only the south pilot is included ${unique}\nThe northern customers must remain outside ${unique}`;
    await recordClientAnswer(consultantActor, 1, { quote, speaker: "Client PM", channel: "meeting", date: utcDay(0), marks: [`Decision wording v1: “${flow.wording}”`] });
    const answered = await Promise.all(answeredReads);
    const changed = byReason(answered[0].list, cause);
    expect(changed).toMatchObject({ category: "changes_affecting_me", importance: "normal", impact: statementChangedImpact(t), action: recheckAction(t), links: [link("Open the client statement", "client-statement-1"), link("Review the impact", `impact-change-v${t}`, "impact")] });
    const ownAnswer = byReason(answered[0].list, answer);
    expect(ownAnswer).toMatchObject({ category: "changes_affecting_me", importance: "normal", impact: answerImpact, action: readAnswer, links: [link("Open the client's answer", "client-statement-1")] });
    expect(relayItems(answered[1].list)).toEqual([byReason(answered[1].list, cause)]);
    expect(attentionReasons(answered[1].list)).not.toContain(answer);
    expect(relayItems(answered[2].list)).toEqual([]);
    expect(keys(answered[2].list)).toEqual(keys(baseline[2]));
    for (const response of answered.slice(0, 2)) {
      expect(response.text.split(topic).join("").split(unique).join("")).not.toMatch(uuid);
      expect(containsJsonString(response.list, quote)).toBe(false);
    }
    await expect.poll(async () => (await events(owner)).some(entry => entry.notification.kind === "client_relay"), live).toBe(true);
    for (const entry of await events(owner)) expect(Object.keys(entry.notification).sort()).toEqual(notificationKeys);
    expect(containsJsonString(await events(owner), quote)).toBe(false);
    await expect(counts(owner)).toHaveText(relayCounts(1, 0, 0, 1), live);
    for (const response of await Promise.all(answerSummaries)) expect(containsJsonString(response.value, quote)).toBe(false);
    for (const page of [owner, observer]) {
      await expect(counts(page)).toHaveText(relayCounts(1, 0, 0, 1), live);
      await noLeaksOnTopic(page, [quote, ...quote.split("\n")]);
    }
    const statementLink = itemByKey(owner, changed.item_key).getByRole("link", { name: "Open the client statement", exact: true });
    await expect(statementLink).toHaveAttribute("href", `/topics/${topic}/client-relay#client-statement-1`);
    await noSurfaceCodes(owner);
    await statementLink.click();
    await expect(owner).toHaveURL(new RegExp(`/client-relay#client-statement-1$`));
    await readyClientRelay(owner);
    await expect(owner.locator("li#client-statement-1")).toBeInViewport();
    await openTopicAttention<List>(owner, topic);
    // The observer checks again in the understanding tab kept open since before the answer; its overview, open all along, reads the
    // attention list without navigating.
    await at(observerAreas, t);
    const resolved = attentionRead<List>(observer, topic, list => !list.items.some(item => item.item_key === changed.item_key) && !list.items.some(item => item.reason.startsWith("The topic changed after your understanding check at Topic v")));
    const observerStays = await pin(observer);
    await checkUnderstanding(observerAreas.understanding, flow.question, `Observer rechecked ${unique}`, `Observer checked client context ${unique}`);
    expect(relayItems((await resolved).list)).toEqual([]);
    await observerStays();
    await observerAreas.close();
    expect(byReason(await openTopicAttention<List>(owner, topic), cause).item_key).toBe(changed.item_key);
    await itemByKey(owner, ownAnswer.item_key).getByRole("button", { name: "Mark as read", exact: true }).click();
    await expect(owner.getByText("Marked as read.", { exact: true })).toBeVisible();
    expect(byReason(await openTopicAttention<List>(owner, topic), answer).read).toBe(true);
    await at(ownerAreas, t);
    const ownerResolved = attentionRead<List>(owner, topic, list => !list.items.some(item => item.item_key === changed.item_key) && list.items.some(item => item.item_key === ownAnswer.item_key && item.read));
    const ownerStays = await pin(owner);
    await checkUnderstanding(ownerAreas.understanding, flow.question, `Owner rechecked ${unique}`, `Owner checked client context ${unique}`);
    await stateDecision(ownerAreas.decision, "Agree", "RelatedMembers", `Owner agrees after client answer ${unique}`);
    expect(relayItems((await ownerResolved).list)).toEqual([expect.objectContaining({ item_key: ownAnswer.item_key, read: true })]);
    await expect(itemByKey(owner, ownAnswer.item_key).getByText("Read", { exact: true })).toBeVisible();
    await noSurfaceCodes(owner);
    await ownerStays();
    await ownerAreas.close();
  } finally { await fixture.close(); }
});

test("client review attention is separate from agreement, changes with a marked replacement and disappears on reofficialization", async ({ browser }) => {
  test.setTimeout(240_000);
  const fixture = await setupDecisionTopic(browser, "client-attention-review", () => {});
  try {
    const { pages, topic, unique } = fixture;
    const [owner, observer, consultant] = pages;
    const flow = await agreeOnWording(fixture, "Agree");
    const a = flow.topicVersion;
    // Overview tabs of both members are open before the change; the review line must arrive on them live, without navigation.
    const watchers: Page[] = [];
    for (const page of [owner, observer]) {
      const tab = await page.context().newPage();
      await openTopicAttention<List>(tab, topic);
      watchers.push(tab);
    }
    const watchersStay = await Promise.all(watchers.map(tab => pin(tab)));
    await formalize(observer, 1);
    for (const tab of watchers) {
      await expect(review(tab)).toHaveText(reviewNotRelayed(1), live);
      await expect(review(tab)).toHaveAttribute("data-client-review", "not_relayed");
    }
    for (const stays of watchersStay) await stays();
    for (const tab of watchers) await tab.close();
    for (const page of [owner, observer]) {
      await goToArea(page, "overview");
      await expect(review(page)).toHaveText(reviewNotRelayed(1), live);
      await expect(review(page)).toHaveAttribute("data-client-review", "not_relayed");
    }
    const baseline = await Promise.all(pages.map(page => openTopicAttention<List>(page, topic)));
    const consultantActor = await actorPage(consultant, topic);
    const observerActor = await actorPage(observer, topic);
    const relayReads = readAll(pages, topic);
    await openResultPreview(consultantActor);
    await recordResultRelay(consultantActor, { channel: "email", date: utcDay(0) });
    (await Promise.all(relayReads)).forEach(({ list }, index) => expect(keys(list)).toEqual(keys(baseline[index])));
    await expect(review(owner)).toHaveText(reviewRelayed(1, utcDay(0), 1), live);
    const reason1 = reviewReason("accepted", "tracer_consultant", 1, 1, 1);
    const acceptedReads = pages.map((page, index) => attentionRead<List>(page, topic, list => index === 2 || list.items.some(item => item.reason === reason1)));
    const acceptedSummaries = [owner, observer].map(page => relaySummaryRead<Summary>(page, value => (value.official?.latest_client_review as { review?: number } | null)?.review === 1));
    const acceptedQuote = `We accept the current result ${unique}\nThe southern pilot is ready ${unique}`;
    // Both members keep the overview open from before the response.
    const [ownerStays, observerStays] = [await pin(owner), await pin(observer)];
    await recordClientReview(consultantActor, 1, { outcome: "accepted", quote: acceptedQuote, speaker: "Client PM", channel: "meeting", date: utcDay(0) });
    const accepted = await Promise.all(acceptedReads);
    for (const response of accepted.slice(0, 2)) expect(byReason(response.list, reason1)).toMatchObject({ category: "changes_affecting_me", importance: "normal", impact: acceptanceImpact(1), action: readResponse, links: [link("Open the client response", "client-review-1")] });
    expect(relayItems(accepted[2].list)).toEqual([]);
    await expect(review(owner)).toHaveText(reviewLine("accepted", 1, 1, 1, utcDay(0)), live);
    await ownerStays();
    await expect(review(observer)).toHaveText(reviewLine("accepted", 1, 1, 1, utcDay(0)), live);
    await observerStays();
    // The official status line and the topic versions stand on the decision and understanding areas; the summary on the overview.
    await openDecision(owner, topic);
    await expect(owner.locator("#decision-official-status")).toHaveText(statusLine(1, a));
    await areasAt(owner, a);
    for (const response of accepted) expect(containsJsonString(response.list, acceptedQuote)).toBe(false);
    for (const response of await Promise.all(acceptedSummaries)) expect(containsJsonString(response.value, acceptedQuote)).toBe(false);
    for (const page of [owner, observer]) {
      await goToArea(page, "overview");
      await expect(review(page)).toHaveText(reviewLine("accepted", 1, 1, 1, utcDay(0)), live);
      await noLeaksOnTopic(page, [acceptedQuote, ...acceptedQuote.split("\n")]);
    }
    // The owner and the observer keep their decision and understanding areas open in second tabs from before the replacement.
    const areas = [await watchAreas(owner, topic), await watchAreas(observer, topic)];
    const t = a + 1;
    const reason2 = reviewReason("change_requested", "tracer_observer", 2, 1, 1);
    const replacedReads = pages.map((page, index) => attentionRead<List>(page, topic, list => index === 0 ? list.items.some(item => item.reason === reason2) : !list.items.some(item => item.reason === reason1)));
    const replacementSummaries = [owner, observer].map(page => relaySummaryRead<Summary>(page, value => (value.official?.latest_client_review as { review?: number } | null)?.review === 2));
    const replacementQuote = `Change the boundary before delivery ${unique}\nKeep the northern customers outside ${unique}`;
    await recordClientReview(observerActor, 1, { outcome: "change_requested", quote: replacementQuote, speaker: "Client PM", channel: "meeting", date: utcDay(0), replaces: { review: 1, kind: "later_response" }, marks: [`Decision wording v1: “${flow.wording}”`] });
    const replaced = await Promise.all(replacedReads);
    expect(replaced[0].list.items.some(item => item.item_key === byReason(accepted[0].list, reason1).item_key)).toBe(false);
    expect(byReason(replaced[0].list, reason2)).toMatchObject({ impact: markedReviewImpact(t), action: `Read the client's response, then check your understanding or state your position again at Topic v${t}.`, links: [link("Open the client response", "client-review-2"), link("Review the impact", `impact-change-v${t}`, "impact")] });
    for (const response of replaced.slice(1)) expect(relayItems(response.list)).toEqual([]);
    for (const response of replaced) {
      for (const secret of [acceptedQuote, replacementQuote]) expect(containsJsonString(response.list, secret)).toBe(false);
    }
    for (const response of await Promise.all(replacementSummaries)) {
      for (const secret of [acceptedQuote, replacementQuote]) expect(containsJsonString(response.value, secret)).toBe(false);
    }
    await expect(review(owner)).toHaveText(reviewLine("change_requested", 1, 2, 1, utcDay(0), { r: 1, s: t }), live);
    await noLeaksOnTopic(owner, [acceptedQuote, replacementQuote, ...acceptedQuote.split("\n"), ...replacementQuote.split("\n")]);
    // Both members check and state again in the tabs kept open since before the replacement; the owner's overview, open all along,
    // reads the cleared attention list without navigating.
    const cleared = attentionRead<List>(owner, topic, list => !list.items.some(item => item.reason === reason2) && !list.items.some(item => item.reason.startsWith("The topic changed after your decision statement at Topic v")));
    const ownerOverviewStays = await pin(owner);
    for (const [index, opened] of areas.entries()) {
      await at(opened, t);
      await checkUnderstanding(opened.understanding, flow.question, `Rechecked response ${index} ${unique}`, `Checked response ${index} ${unique}`);
      await stateDecision(opened.decision, "Agree", index === 0 ? "RelatedMembers" : "Holder", `Agree after response ${index} ${unique}`);
    }
    await expect(decisionPanel(areas[0]!.decision).getByText("Consensus — all 2 related members agree to wording v1.", { exact: true })).toBeVisible(live);
    expect(relayItems((await cleared).list)).toEqual([]);
    await ownerOverviewStays();
    for (const opened of areas) await opened.close();
    // A fresh unmarked response creates a visible K2 after the marked response
    // was cleared, so only reofficialization can remove this exact key.
    const reason3 = reviewReason("not_accepted", "tracer_consultant", 3, 1, 1);
    const freshReads = [owner, observer].map(page => attentionRead<List>(page, topic, list => list.items.some(item => item.reason === reason3)));
    const freshSummaries = [owner, observer].map(page => relaySummaryRead<Summary>(page, value => (value.official?.latest_client_review as { review?: number } | null)?.review === 3));
    const freshQuote = `The current version is not accepted ${unique}\nThe approval boundary remains unresolved ${unique}`;
    await recordClientReview(consultantActor, 1, { outcome: "not_accepted", quote: freshQuote, speaker: "Client PM", channel: "meeting", date: utcDay(0), replaces: { review: 2, kind: "later_response" } });
    const fresh = await Promise.all(freshReads);
    const freshKey = byReason(fresh[0].list, reason3).item_key;
    for (const [index, page] of [owner, observer].entries()) {
      expect(byReason(fresh[index].list, reason3)).toMatchObject({ item_key: freshKey, action: readResponse });
      await expect(itemByKey(page, freshKey)).toBeVisible(live);
      await noSurfaceCodes(page);
      await expect(review(page)).toHaveText(reviewLine("not_accepted", 1, 3, 1, utcDay(0), { r: 1, s: t }), live);
      await noLeaksOnTopic(page, [freshQuote, ...freshQuote.split("\n")]);
    }
    for (const response of fresh) expect(containsJsonString(response.list, freshQuote)).toBe(false);
    for (const response of await Promise.all(freshSummaries)) expect(containsJsonString(response.value, freshQuote)).toBe(false);
    const reofficializedReads = [owner, observer].map(page => attentionRead<List>(page, topic, list => !list.items.some(item => item.item_key === freshKey)));
    // The owner's overview tab is open before the reofficialization; the past-review line must arrive on it live, without navigation.
    const ownerWatch = await owner.context().newPage();
    await openTopicAttention<List>(ownerWatch, topic);
    const ownerWatchStays = await pin(ownerWatch);
    await formalize(owner, 2);
    const pastLine = `${reviewNotRelayedSince(2, 1, utcDay(0), 1)} ${pastReview("not_accepted", 1, 3, utcDay(0), 2)}`;
    await expect(review(ownerWatch)).toHaveText(pastLine, cliLive);
    await expect(review(ownerWatch)).toHaveAttribute("data-past-client-review", "not_accepted");
    await ownerWatchStays();
    await ownerWatch.close();
    await goToArea(owner, "overview");
    const past = `${reviewNotRelayedSince(2, 1, utcDay(0), 1)} ${pastReview("not_accepted", 1, 3, utcDay(0), 2)}`;
    await expect(review(owner)).toHaveText(past, cliLive);
    await expect(review(owner)).toHaveAttribute("data-past-client-review", "not_accepted");
    for (const response of await Promise.all(reofficializedReads)) {
      expect(response.list.items.some(item => item.item_key === freshKey)).toBe(false);
      expect(relayItems(response.list)).toEqual([]);
    }
    const historicalReads = readAll(pages, topic);
    const historicalSummaries = [owner, observer].map(page => relaySummaryRead<Summary>(page, value => (value.official?.latest_client_review as { review?: number } | null)?.review === 4));
    const historicalQuote = `Accept only the older official version ${unique}\nThe new version is still unreviewed ${unique}`;
    await recordClientReview(consultantActor, 1, { outcome: "accepted", quote: historicalQuote, speaker: "Client PM", channel: "meeting", date: utcDay(0), replaces: { review: 3, kind: "later_response" } });
    await expect(review(owner)).toHaveText(`${reviewNotRelayedSince(2, 1, utcDay(0), 1)} ${pastReview("accepted", 1, 4, utcDay(0), 2)}`, live);
    for (const response of await Promise.all(historicalReads)) {
      expect(relayItems(response.list)).toEqual([]);
      for (const secret of [acceptedQuote, replacementQuote, freshQuote, historicalQuote]) expect(containsJsonString(response.list, secret)).toBe(false);
    }
    for (const response of await Promise.all(historicalSummaries)) {
      for (const secret of [acceptedQuote, replacementQuote, freshQuote, historicalQuote]) expect(containsJsonString(response.value, secret)).toBe(false);
    }
    for (const page of [owner, observer]) {
      await expect(review(page)).toHaveText(`${reviewNotRelayedSince(2, 1, utcDay(0), 1)} ${pastReview("accepted", 1, 4, utcDay(0), 2)}`, live);
      const secrets = [acceptedQuote, replacementQuote, freshQuote, historicalQuote];
      await noLeaksOnTopic(page, secrets.flatMap(secret => [secret, ...secret.split("\n")]));
    }
  } finally { await fixture.close(); }
});

test("silence only changes shared summary counts, hides outside topics and removes the summary after membership removal", async ({ browser }) => {
  test.setTimeout(240_000);
  let outside!: { topic: string; accountId: (handle: string) => string };
  let outsideTitle = "";
  const fixture = await setupDecisionTopic(browser, "client-attention-silence", (directory, _topic, unique) => {
    outsideTitle = `Outside relay topic ${unique}`;
    outside = seedTopicAccounts(directory, `outside-relay-${unique}`, { owner: "tracer_owner", title: outsideTitle, purpose: "Private outside topic", members: [], related: [] });
  });
  try {
    const { pages, topic, unique } = fixture;
    const [owner, observer, consultant] = pages;
    await agreeOnWording(fixture, "Agree");
    await formalize(observer, 1);
    const baseline = await Promise.all(pages.map(page => openTopicAttention<List>(page, topic)));
    const consultantActor = await actorPage(consultant, topic);
    const ownerActor = await actorPage(owner, topic);
    for (const question of [1, 2]) {
      const reads = readAll(pages, topic);
      await poseClientQuestion(consultantActor, `Unanswered question ${question} ${unique}`);
      (await Promise.all(reads)).forEach(({ list }, index) => expect(keys(list)).toEqual(keys(baseline[index])));
    }
    let reads = readAll(pages, topic);
    await recordClientRelay(consultantActor, 1, { channel: "email", date: utcDay(-400) });
    (await Promise.all(reads)).forEach(({ list }, index) => expect(keys(list)).toEqual(keys(baseline[index])));
    reads = readAll(pages, topic);
    const noResponseReason = `No reply to the old mail ${unique}\nThe client contact has not confirmed the boundary ${unique}`;
    await recordClientNoResponse(ownerActor, 1, { reason: noResponseReason, date: utcDay(0) });
    for (const [index, response] of (await Promise.all(reads)).entries()) {
      expect(keys(response.list)).toEqual(keys(baseline[index]));
      expect(containsJsonString(response.list, noResponseReason)).toBe(false);
    }
    reads = readAll(pages, topic);
    const summaries = pages.map(page => relaySummaryRead<Summary>(page, value => value.questions === 2 && value.no_response_questions === 1 && value.official?.latest_client_relay != null));
    await openResultPreview(consultantActor);
    await recordResultRelay(consultantActor, { channel: "email", date: utcDay(0) });
    (await Promise.all(reads)).forEach(({ list }, index) => expect(keys(list)).toEqual(keys(baseline[index])));
    const shared = await Promise.all(summaries);
    await expect(counts(observer)).toHaveText(relayCounts(2, 2, 1, 0), live);
    await expect(review(observer)).toHaveText(reviewRelayed(1, utcDay(0), 1), live);
    const summaryKeys = ["no_response_questions", "official", "questions", "read_at_micros", "schema_version", "statements", "topic_version", "unconfirmed_questions"];
    for (const response of shared) {
      expect(Object.keys(response.value).sort()).toEqual(summaryKeys);
      expect(Object.keys(response.value.official!).sort()).toEqual(["latest_client_relay", "latest_client_review", "official_version"]);
      expect(response.value.official!.latest_client_review).toBeNull();
      expect({ ...response.value, read_at_micros: 0 }).toEqual({ ...shared[0].value, read_at_micros: 0 });
      expect(JSON.stringify(response.value)).not.toMatch(uuid);
      expect(containsJsonString(response.value, noResponseReason)).toBe(false);
    }
    for (const [index, page] of pages.entries()) {
      const list = await openTopicAttention<List>(page, topic);
      expect(keys(list)).toEqual(keys(baseline[index]));
      expect(relayItems(list)).toEqual([]);
      expect(containsJsonString(list, noResponseReason)).toBe(false);
    }
    for (const page of [observer, consultant]) {
      await expect(counts(page)).toHaveText(relayCounts(2, 2, 1, 0), live);
      await expect(review(page)).toHaveText(reviewRelayed(1, utcDay(0), 1), live);
      await noLeaksOnTopic(page, [noResponseReason, ...noResponseReason.split("\n")]);
    }
    const global = attentionRead<List>(owner, null, () => true);
    await owner.goto(routes.home());
    expect(relayItems((await global).list).filter(item => item.topic_id === topic)).toEqual([]);
    await openTopicAttention<List>(owner, topic);
    const summaryRequest = consultant.waitForResponse(response => response.ok() && response.url().includes("read_client_relay_summary_reflected"));
    await consultant.reload();
    const request = (await summaryRequest).request();
    const body = request.postDataJSON();
    const forbidden = await replay(consultant, request, { ...body, topic_id: outside.topic });
    const missing = await replay(consultant, request, { ...body, topic_id: randomUUID() });
    expect(forbidden).toEqual(missing);
    expectUnknownTarget(forbidden.text);
    expect(forbidden.text).not.toContain(outside.topic);
    await noLeaksOnTopic(consultant, [outsideTitle]);
    await expect(consultant.locator("main #client-relay-link")).toHaveCount(1);
    await expect(relaySummary(consultant).locator("#client-relay-link")).toHaveCount(1);
    run(["admin", "topic-member", "remove", "--topic", topic, "--actor-id", outside.accountId("tracer_owner"), "--member-handle", "tracer_consultant"]);
    await expect(topicRevoked(consultant)).toBeVisible(cliLive);
    await expect(relaySummary(consultant)).toHaveCount(0);
    expectUnknownTarget((await replay(consultant, request, body)).text);
    // Every address of the topic is now the frame's one refusal, answered as for a topic that does not exist.
    const refused = await refusedTopicRead(consultant, routes.clientRelay(topic), topic);
    const nowhere = randomUUID();
    expect(await refusedTopicRead(consultant, routes.clientRelay(nowhere), nowhere)).toBe(refused);
    expect(refused).not.toContain(topic);
  } finally { await fixture.close(); }
});
