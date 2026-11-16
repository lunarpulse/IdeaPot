import { randomUUID } from "node:crypto";
import { expect, test } from "@playwright/test";
import type { Locator, Page, Request } from "@playwright/test";
import {
  agreeOnWording, checkUnderstanding, clientQuestion, clientRelayRead, cliLive, commandId, containsJsonString, currencyCurrent,
  currencyReconsidered, currencyReplaced, decisionPanel, expectFormOutcome, expectFormStatus, expectTopicVersion, escape, events, fillResultRelay, form, formOpener, formRegion, formUnknown,
  freshCommand, goToArea, live, loseNextResponse, noLeaks, noOfficialToRelay, notificationKeys, notSubmitted, officialContent, officializeFrom, officialReview, openClientRelay,
  openOfficialView, openResultPreview, openWorkbench, poseClientQuestion, previewFirst, probe, recordClientAnswer, recordResultRelay, relayedBeforeOfficialization,
  reloadClientRelay, reloadReflected, replay, resultBoundary, resultExcluded, resultPreview, resultRelay, resultRelayConflict, resultRelayForm, resultRelayFormName, resultReview,
  reviewBeforeReconsideration, reviewNotRelayed, reviewNotRelayedSince, reviewRelayed, reviewRelayedAs, run, seedTopic, seedTopicAccounts, setupDecisionTopic, standingCurrent,
  standingReconsidered, stateDecision, statusLine, topicRevoked, understanding, utcDay, utcMidnight, uuid,
} from "./support";
import type { ResultRelayResult } from "./support";

const handles = ["tracer_owner", "tracer_observer", "tracer_consultant"] as const;
const passwords = [process.env.TRACER_OWNER_PASSWORD, process.env.TRACER_OBSERVER_PASSWORD, process.env.TRACER_CONSULTANT_PASSWORD];
if (!process.env.IDEAPOT_CLI || passwords.some(value => !value)) throw new Error("Set IDEAPOT_CLI and all three TRACER account passwords");
const [OWNER, OBSERVER, CONSULTANT] = handles;

type AgreementState =
  | null
  | { under_reconsideration: { reconsideration: number; since_topic_version: number } }
  | { not_current: { agreed_topic_version: number } };
type Currency = "current" | { reconsidered_since: { reconsideration: number; since_topic_version: number } } | { replaced: { current_official_version: number } };
type PoseRequest = { command_id: string; topic_id: string; question: string };
type AnswerRequest = { command_id: string; topic_id: string; question: number; quote: string; speaker: string; channel: string; source_time_micros: number };
type ResultRelayRequest = { command_id: string; topic_id: string; official_version: number; agreement: AgreementState; channel: string; relayed_on_micros: number };
type OfficialRead = {
  official_version: number; wording_version: number; topic_version: number; wording: string; conditions: string | null; uncertainty: string | null;
  agreement: AgreementState; officialized_at_micros: number;
};
type ResultRelayRead = {
  result_relay: number; official_version: number; wording_version: number; official_topic_version: number; agreement: AgreementState; currency: Currency;
  wording: string; conditions: string | null; uncertainty: string | null; channel: string; relayed_on_micros: number; relayer: string; topic_version: number;
  recorded_at_micros: number;
};
type ClientRelayView = {
  schema_version: number; topic_version: number; read_at_micros: number; official?: OfficialRead; result_relays?: ResultRelayRead[];
} & Record<string, unknown>;
type LatestClientRelay = { result_relay: number; official_version: number; relayed_on_micros: number; agreement: AgreementState; currency: Currency };
type OfficialView = { latest_client_relay?: LatestClientRelay } & Record<string, unknown>;

// Exact S-11 and S-02 strings (crates/web/src/i18n/en.rs, crates/web/src/official.rs, crates/domain/src/client_relay.rs,
// crates/application/src/services/client_relay.rs).
const resultKind = "Official result relayed to the client (recorded by the team)";
const relayedCurrent = "Relayed as the current official content.";
const relayedReconsidered = (r: number, s: number) => `Relayed as under reconsideration (reconsideration ${r}, since Topic v${s}).`;
const noResponse = "No client response recorded";
const invalidPreview = "This preview is no longer valid: the official version or its reconsideration state changed. Close it and preview the current official version again.";
const relayDate = "Enter the date the result was relayed as YYYY-MM-DD.";
const relayedLater = "The date the result was relayed cannot be later than today.";
const consensusOn = "Consensus — all 2 related members agree to wording v1.";
const formerMember = "a former member";
const requestKeys = ["agreement", "channel", "command_id", "official_version", "relayed_on_micros", "topic_id"];
const resultKeys = ["cursor", "official_version", "result_relay"];
const officialKeys = ["agreement", "conditions", "official_version", "officialized_at_micros", "topic_version", "uncertainty", "wording", "wording_version"];
const relayReadKeys = [
  "agreement", "channel", "conditions", "currency", "official_topic_version", "official_version", "recorded_at_micros", "relayed_on_micros", "relayer",
  "result_relay", "topic_version", "uncertainty", "wording", "wording_version",
];
const latestKeys = ["agreement", "currency", "official_version", "relayed_on_micros", "result_relay"];

const statusOf = (page: Page) => resultReview(page).locator("#client-result-review-status");
const opener = (page: Page) => formOpener(resultReview(page), resultRelayFormName);

/**
 * Escape pressed in `from` (inside the open preview) closes the preview: its opener (`button#client-result-relay-toggle`) collapses, the region
 * goes and the opener takes the focus, still holding it a few animation frames later.
 */
async function escapeCloses(page: Page, from: Locator) {
  const toggle = page.locator("button#client-result-relay-toggle");
  await expect(toggle).toHaveCount(1);
  await from.focus();
  await expect(from).toBeFocused();
  await page.keyboard.press("Escape");
  await expect(toggle).toHaveAttribute("aria-expanded", "false");
  await expect(page.locator("section#client-result-preview")).toHaveCount(0);
  await expect(resultPreview(page)).toHaveCount(0);
  await expect(toggle).toBeFocused();
  await page.evaluate(() => {
    const { promise, resolve } = Promise.withResolvers<void>();
    requestAnimationFrame(() => requestAnimationFrame(() => requestAnimationFrame(() => resolve())));
    return promise;
  });
  await expect(toggle).toBeFocused();
}
const channelOf = (page: Page) => resultRelayForm(page).getByRole("combobox", { name: "Channel", exact: true });

/** Counts the result relay command requests `page` sends until the returned stop is called. */
function countResultRelays(page: Page): { sent: () => number; stop: () => void } {
  let sent = 0;
  const count = (request: Request) => {
    if (request.method() === "POST" && request.url().includes("record_result_review_relay")) sent += 1;
  };
  page.on("request", count);
  return { sent: () => sent, stop: () => page.off("request", count) };
}

test("a member who is not related previews only the official content and records its relay; S-11 and the S-02 official view show it live, a reconsideration invalidates the open preview and marks the relay, and after official version 2 both relays read as relays of v1", async ({ browser }) => {
  test.setTimeout(240_000);
  const fixture = await setupDecisionTopic(browser, "client-result", () => {});
  try {
    const [owner, observer, consultant] = fixture.pages;
    const { topic, unique } = fixture;
    const today = utcDay(0);

    // The team agrees and the observer officializes: official version 1 is current at Topic v{a}.
    const flow = await agreeOnWording(fixture, "Agree", { wording: `Bounded pilot ${unique}\nOnly reversible steps` });
    expect(flow.wording).toContain("\n");
    const a = flow.topicVersion;
    expect(await officializeFrom(observer, 1)).toBe(a);
    for (const page of fixture.pages) await expect(page.locator("#decision-official-status")).toHaveText(statusLine(1, a), live);

    // The owner's official view: version 1 is current and has not been relayed to the client.
    await openOfficialView<OfficialView>(owner);
    await expect(officialContent(owner).locator("#official-current-heading")).toHaveText("Official version 1 (current)");
    await expect(officialReview(owner)).toHaveText(reviewNotRelayed(1));
    await expect(officialReview(owner)).toHaveAttribute("data-client-review", "not_relayed");

    // The observer and the consultant open S-11; the consultant keeps question 1 for the client.
    for (const page of [observer, consultant]) await openClientRelay<ClientRelayView>(page, topic);
    await poseClientQuestion<PoseRequest>(consultant, `Which teams use the pilot first ${unique}?`);
    await expect(clientQuestion(observer, 1)).toBeVisible(live);
    for (const page of [observer, consultant]) {
      await expect(statusOf(page)).toHaveText(reviewNotRelayed(1));
      await expect(statusOf(page)).toHaveAttribute("data-client-review", "not_relayed");
    }

    // The consultant's preview shows only the official wording, conditions, uncertainty, versions and standing.
    const region = await openResultPreview(consultant);
    await expect(region.getByRole("heading", { level: 4, name: "Relay preview: official version 1", exact: true })).toBeVisible();
    await expect(region.locator("#client-result-preview-version")).toHaveText(new RegExp(`^${escape(`Official version 1 · Decision wording v1 · Topic v${a} · officialized `)}.+ UTC$`));
    await expect(region.locator("#client-result-preview-standing")).toHaveAttribute("data-official-standing", "current");
    await expect(region.locator("#client-result-preview-standing")).toHaveText(standingCurrent);
    await expect(region.locator("#client-result-preview-wording")).toHaveText(flow.wording);
    await expect(region.locator("#client-result-preview-conditions")).toHaveText(flow.conditions);
    await expect(region.locator("#client-result-preview-uncertainty")).toHaveText(flow.uncertainty);
    await expect(region.locator("#client-result-preview-boundary")).toHaveText(resultBoundary);
    await expect(region.locator("#client-result-preview-excluded")).toHaveText(resultExcluded);
    // After the positive lines above: no handle, statement or alignment reason, agreement list or execution.
    const previewText = await region.innerText();
    for (const absent of [OWNER, OBSERVER, CONSULTANT, flow.ownerReason, flow.observerReason, flow.ownerAnswer, flow.observerAnswer, "Agreed by", "Execution"]) {
      expect(previewText).not.toContain(absent);
    }
    // Escape closes the preview, from the region and from the form's Channel field, and gives the focus back to its opener; reopening it
    // focuses the region again (openResultPreview).
    await escapeCloses(consultant, region);
    await openResultPreview(consultant);
    await escapeCloses(consultant, channelOf(consultant));
    await openResultPreview(consultant);

    // The consultant records relay 1 by email today, with the exact request and result.
    for (const page of [owner, observer]) await probe(page);
    const observerSeesRelay = clientRelayRead<ClientRelayView>(observer, value => value.result_relays?.length === 1);
    const relay1 = await recordResultRelay<ResultRelayRequest>(consultant, { channel: "email", date: today });
    expect(Object.keys(relay1.payload.request).sort()).toEqual(requestKeys);
    expect(relay1.payload.request).toEqual({
      command_id: commandId, topic_id: topic, official_version: 1, agreement: null, channel: "email", relayed_on_micros: utcMidnight(today),
    });
    expect(Object.keys(relay1.result).sort()).toEqual(resultKeys);
    expect(relay1.result).toMatchObject({ result_relay: 1, official_version: 1 });
    await observerSeesRelay;

    // Both S-11 show relay 1 live as current, with no client response recorded.
    for (const page of [observer, consultant]) {
      await expect(resultReview(page).locator("ol#client-result-relays > li")).toHaveCount(1, live);
      const item = resultRelay(page, 1);
      await expect(item).toHaveAttribute("data-relay-currency", "current");
      await expect(item).toHaveAttribute("data-record-kind", "result_relayed");
      await expect(item.locator("#client-result-relay-1-kind")).toHaveText(resultKind);
      await expect(item.locator("#client-result-relay-1-version")).toHaveText(`Official version 1 · Decision wording v1 · Topic v${a}`);
      await expect(item.locator("#client-result-relay-1-standing")).toHaveText(relayedCurrent);
      await expect(item.locator("#client-result-relay-1-currency")).toHaveText(currencyCurrent(1));
      await expect(item.locator("blockquote#client-result-relay-1-wording")).toHaveText(flow.wording);
      await expect(item.locator("#client-result-relay-1-conditions")).toHaveText(`Conditions: ${flow.conditions}`);
      await expect(item.locator("#client-result-relay-1-uncertainty")).toHaveText(`Uncertainty: ${flow.uncertainty}`);
      await expect(item.locator("#client-result-relay-1-source")).toHaveText(`Relay 1: relayed by ${CONSULTANT} · Email · relayed on ${today} UTC`);
      await expect(item.locator("#client-result-relay-1-recorded")).toHaveText(new RegExp(`^${escape(`Recorded at Topic v${a} · `)}.+ UTC$`));
      await expect(item.locator("#client-result-relay-1-response")).toHaveText(noResponse);
      await expect(item.locator("#client-result-relay-1-response")).toHaveAttribute("data-record-kind", "no_client_response");
      await expect(statusOf(page)).toHaveText(reviewRelayed(1, today, 1));
      await expect(statusOf(page)).toHaveAttribute("data-client-review", "relayed");
    }

    // The owner's official view shows the client review line live; the team agreement lines and the topic stay as they were.
    await expect(officialReview(owner)).toHaveText(reviewRelayed(1, today, 1), cliLive);
    await expect(officialReview(owner)).toHaveAttribute("data-client-review", "relayed");
    await expect(officialContent(owner).locator("#official-current-heading")).toHaveText("Official version 1 (current)");
    await expect(owner.locator("#decision-official-status")).toHaveText(statusLine(1, a));
    await expectTopicVersion(decisionPanel(owner), a);

    // Both probes heard one content-free `client_relay` notification for this topic.
    for (const page of [owner, observer]) {
      const forTopic = async () => (await events(page)).filter(entry => entry.notification.topic_id === topic);
      await expect.poll(async () => (await forTopic()).length, live).toBe(1);
      expect([...new Set((await forTopic()).map(entry => entry.notification.kind))]).toEqual(["client_relay"]);
      for (const entry of await forTopic()) expect(Object.keys(entry.notification).sort()).toEqual(notificationKeys);
      expect(containsJsonString(await events(page), flow.wording)).toBe(false);
    }

    // The S-11 reads are alike apart from their read time, with exact key sets; the official read carries the latest relay; none has an identifier.
    const reads = [await reloadClientRelay<ClientRelayView>(observer), await reloadClientRelay<ClientRelayView>(consultant)];
    expect({ ...reads[1], read_at_micros: 0 }).toEqual({ ...reads[0], read_at_micros: 0 });
    const [read] = reads;
    expect(Object.keys(read.official!).sort()).toEqual(officialKeys);
    expect(read.official).toEqual({
      official_version: 1, wording_version: 1, topic_version: a, wording: flow.wording, conditions: flow.conditions, uncertainty: flow.uncertainty,
      agreement: null, officialized_at_micros: expect.any(Number),
    });
    // Positive control: the same helper finds the complete multiline wording in the authorized read.
    expect(containsJsonString(read, flow.wording)).toBe(true);
    expect(read.result_relays).toHaveLength(1);
    expect(Object.keys(read.result_relays![0]).sort()).toEqual(relayReadKeys);
    expect(read.result_relays![0]).toEqual({
      result_relay: 1, official_version: 1, wording_version: 1, official_topic_version: a, agreement: null, currency: "current", wording: flow.wording,
      conditions: flow.conditions, uncertainty: flow.uncertainty, channel: "email", relayed_on_micros: utcMidnight(today), relayer: CONSULTANT, topic_version: a,
      recorded_at_micros: expect.any(Number),
    });
    const view = await reloadReflected<OfficialView>(owner, officialContent(owner), "Reload official content", "read_official_content_reflected");
    expect(Object.keys(view.latest_client_relay!).sort()).toEqual(latestKeys);
    expect(view.latest_client_relay).toEqual({ result_relay: 1, official_version: 1, relayed_on_micros: utcMidnight(today), agreement: null, currency: "current" });
    for (const response of [...reads, view]) expect(JSON.stringify(response).split(unique).join("")).not.toMatch(uuid);

    // A client answer marking the decision opens reconsideration 1 at Topic v{a+1} while the consultant's preview is open.
    await openResultPreview(consultant);
    await expect(resultRelayForm(consultant)).toBeVisible();
    const answered = await recordClientAnswer<AnswerRequest>(observer, 1, {
      quote: `The pilot must include the finance team ${unique}.`, speaker: `Ms. Han, client PM ${unique}`, channel: "meeting", date: today,
      marks: [`Decision wording v1: “${flow.wording.replace(/\s+/g, " ")}”`],
    });
    expect(answered.result).toMatchObject({ question: 1, statement: 1, context_topic_version: a + 1 });

    // The open preview becomes invalid without a form; closing it collapses its opener. Relay 1 is now a relay from before the reconsideration.
    await expect(resultPreview(consultant).locator("#client-result-preview-invalid")).toHaveText(invalidPreview, live);
    await expect(resultRelayForm(consultant)).toHaveCount(0);
    await expect(resultReview(consultant).getByRole("button", { name: "Record result relay", exact: true })).toHaveCount(0);
    await resultPreview(consultant).getByRole("button", { name: "Close preview", exact: true }).click();
    await expect(resultPreview(consultant)).toHaveCount(0);
    await expect(opener(consultant)).toHaveAttribute("aria-expanded", "false");
    for (const page of [observer, consultant]) {
      await expect(resultRelay(page, 1)).toHaveAttribute("data-relay-currency", "reconsidered_since", live);
      await expect(resultRelay(page, 1).locator("#client-result-relay-1-currency")).toHaveText(currencyReconsidered(1, a + 1, 1));
      await expect(statusOf(page)).toHaveText(reviewBeforeReconsideration(1, today, 1, 1));
      await expect(statusOf(page)).toHaveAttribute("data-client-review", "relayed_before_reconsideration");
    }
    await expect(officialContent(owner).locator("#official-current-heading")).toHaveText("Official version 1 (under reconsideration)", cliLive);
    await expect(officialReview(owner)).toHaveText(reviewBeforeReconsideration(1, today, 1, 1), live);

    // The relay request of the earlier preview conflicts and writes nothing.
    const staleCurrent = await replay(consultant, relay1.request, freshCommand(relay1.payload));
    expect(staleCurrent.ok).toBe(false);
    expect(staleCurrent.text).toContain(resultRelayConflict);
    expect(staleCurrent.text).not.toMatch(uuid);
    expect((await reloadClientRelay<ClientRelayView>(consultant)).result_relays).toHaveLength(1);

    // The observer previews it again under reconsideration and records relay 2 by call.
    const again = await openResultPreview(observer);
    await expect(again.locator("#client-result-preview-standing")).toHaveAttribute("data-official-standing", "under_reconsideration");
    await expect(again.locator("#client-result-preview-standing")).toHaveText(standingReconsidered(1, 1, a + 1));
    const consultantSeesRelay2 = clientRelayRead<ClientRelayView>(consultant, value => value.result_relays?.length === 2);
    const relay2 = await recordResultRelay<ResultRelayRequest>(observer, { channel: "call", date: today });
    expect(relay2.result).toMatchObject({ result_relay: 2, official_version: 1 });
    expect(relay2.payload.request.agreement).toEqual({ under_reconsideration: { reconsideration: 1, since_topic_version: a + 1 } });
    await consultantSeesRelay2;
    for (const page of [observer, consultant]) {
      await expect(resultReview(page).locator("ol#client-result-relays > li")).toHaveCount(2, live);
      expect(await resultReview(page).locator("ol#client-result-relays > li").evaluateAll(items => items.map(item => item.id))).toEqual(["client-result-relay-2", "client-result-relay-1"]);
      await expect(resultRelay(page, 2)).toHaveAttribute("data-relay-currency", "current");
      await expect(resultRelay(page, 2).locator("#client-result-relay-2-standing")).toHaveText(relayedReconsidered(1, a + 1));
      await expect(resultRelay(page, 2).locator("#client-result-relay-2-source")).toHaveText(`Relay 2: relayed by ${OBSERVER} · Phone or video call · relayed on ${today} UTC`);
      await expect(resultRelay(page, 2).locator("#client-result-relay-2-response")).toHaveText(noResponse);
      await expect(resultRelay(page, 1)).toHaveAttribute("data-relay-currency", "reconsidered_since");
      await expect(statusOf(page)).toHaveText(reviewRelayedAs(1, today, 2, 1));
      await expect(statusOf(page)).toHaveAttribute("data-client-review", "relayed");
    }
    await expect(officialReview(owner)).toHaveText(reviewRelayedAs(1, today, 2, 1), cliLive);

    // Both related members align and agree again at Topic v{a+1}; the owner officializes version 2.
    await openWorkbench(observer, topic);
    // The understanding panel stands on its own area; the owner's official view stays on through the moves.
    for (const page of [owner, observer]) {
      await goToArea(page, "understanding");
      await expectTopicVersion(understanding(page), a + 1, cliLive);
    }
    await checkUnderstanding(owner, flow.question, `Owner understands the finance pilot ${unique}`, `Owner rechecked the finance pilot ${unique}`);
    await checkUnderstanding(observer, flow.question, `Observer understands the finance pilot ${unique}`, `Observer rechecked the finance pilot ${unique}`);
    for (const page of [owner, observer]) await goToArea(page, "decision");
    await stateDecision(owner, "Agree", "RelatedMembers", `Owner agrees again ${unique}`);
    await stateDecision(observer, "Agree", "Holder", `Observer agrees again ${unique}`);
    for (const page of [owner, observer]) await expect(decisionPanel(page).getByText(consensusOn, { exact: true })).toBeVisible(live);
    const t2 = await officializeFrom(owner, 2);
    // Alignment and decision statements do not move the topic, so official version 2 records Topic v{a+1}.
    expect(t2).toBe(a + 1);
    for (const page of [owner, observer]) await expect(page.locator("#decision-official-status")).toHaveText(statusLine(2, t2), live);

    // S-11 shows both relays as relays of official version 1, and version 2 as not relayed yet; its preview is version 2, current.
    for (const k of [1, 2]) {
      await expect(resultRelay(consultant, k)).toHaveAttribute("data-relay-currency", "replaced", cliLive);
      await expect(resultRelay(consultant, k).locator(`#client-result-relay-${k}-currency`)).toHaveText(currencyReplaced(1, 2));
    }
    await expect(statusOf(consultant)).toHaveText(reviewNotRelayedSince(2, 1, today, 2));
    await expect(statusOf(consultant)).toHaveAttribute("data-client-review", "not_relayed");
    const current = await openResultPreview(consultant);
    await expect(current.getByRole("heading", { level: 4, name: "Relay preview: official version 2", exact: true })).toBeVisible();
    await expect(current.locator("#client-result-preview-version")).toHaveText(new RegExp(`^${escape(`Official version 2 · Decision wording v1 · Topic v${t2} · officialized `)}.+ UTC$`));
    await expect(current.locator("#client-result-preview-standing")).toHaveAttribute("data-official-standing", "current");
    await expect(current.locator("#client-result-preview-standing")).toHaveText(standingCurrent);
    await expect(officialContent(owner).locator("#official-current-heading")).toHaveText("Official version 2 (current)", cliLive);
    await expect(officialReview(owner)).toHaveText(reviewNotRelayedSince(2, 1, today, 2), live);
    await expect(officialReview(owner)).toHaveAttribute("data-client-review", "not_relayed");

    // Resending the version 1 relay of the earlier preview conflicts and writes nothing.
    const staleVersion = await replay(consultant, relay2.request, freshCommand(relay2.payload));
    expect(staleVersion.ok).toBe(false);
    expect(staleVersion.text).toContain(resultRelayConflict);
    const final = await reloadClientRelay<ClientRelayView>(consultant);
    expect(final.result_relays?.map(item => [item.result_relay, item.official_version, item.currency])).toEqual([
      [2, 1, { replaced: { current_official_version: 2 } }],
      [1, 1, { replaced: { current_official_version: 2 } }],
    ]);
    expect(final.official).toMatchObject({ official_version: 2, topic_version: t2, agreement: null });
  } finally { await fixture.close(); }
});

test("refused result relays write nothing: a topic without official content has no preview, stale and forged previews conflict or are refused, dates outside the official day and today are refused, a nonmember cannot tell the topic from an unknown one and a removed member's retry is not found", async ({ browser }) => {
  test.setTimeout(240_000);
  const outside = { topic: "", title: "", ownerId: "" };
  const unofficial = { topic: "" };
  const fixture = await setupDecisionTopic(browser, "client-result-refusals", (directory, _topic, unique) => {
    // A topic the consultant is not a member of; the accounts are the same in every seed.
    outside.title = `Client result outside ${unique}`;
    const seeded = seedTopicAccounts(directory, `client-result-outside-${unique}`, {
      owner: OWNER, title: outside.title, purpose: "Keep a topic without the consultant", members: [], related: [{ handle: OWNER, reason: `Owns the outside topic ${unique}` }],
    });
    outside.topic = seeded.topic;
    outside.ownerId = seeded.accountId(OWNER);
    // A topic the consultant is a member of, without any decision.
    unofficial.topic = seedTopic(directory, `client-result-unofficial-${unique}`, {
      owner: OWNER, title: `Client result unofficial ${unique}`, purpose: "Keep a topic without official content", members: [CONSULTANT],
      related: [{ handle: OWNER, reason: `Owns the unofficial topic ${unique}` }],
    });
  });
  try {
    const [owner, observer, consultant] = fixture.pages;
    const { topic } = fixture;
    const today = utcDay(0);
    const old = utcDay(-400);

    // Without official content S-11 says so and offers no preview.
    await openClientRelay<ClientRelayView>(consultant, unofficial.topic);
    await expect(resultReview(consultant).getByRole("heading", { level: 3, name: "Client review of the official result", exact: true })).toBeVisible();
    await expect(resultReview(consultant).locator("#client-result-review-none")).toHaveText(noOfficialToRelay);
    await expect(opener(consultant)).toHaveCount(0);
    await expect(statusOf(consultant)).toHaveCount(0);

    // The team officializes version 1 of this topic; the consultant opens its S-11.
    await openWorkbench(consultant, topic);
    const flow = await agreeOnWording(fixture, "Agree");
    const a = flow.topicVersion;
    expect(await officializeFrom(observer, 1)).toBe(a);
    for (const page of fixture.pages) await expect(page.locator("#decision-official-status")).toHaveText(statusLine(1, a), live);
    await openClientRelay<ClientRelayView>(consultant, topic);

    // The preview's form reports a missing channel, a malformed date and a date before the official day in the browser, each with the count of
    // problems and the focus on the field, without a request; the preview above it states the boundary.
    const counter = countResultRelays(consultant);
    try {
      const preview = await openResultPreview(consultant);
      await expect(preview.locator("#client-result-preview-boundary")).toHaveText(resultBoundary);
      const relay = resultRelayForm(consultant);
      const channel = relay.getByRole("combobox", { name: "Channel", exact: true });
      const relayedOn = relay.getByRole("textbox", { name: "Relayed on (UTC date)", exact: true });
      const submit = relay.getByRole("button", { name: "Record result relay", exact: true });
      await expect(relay).toHaveAccessibleDescription(resultBoundary);
      await relayedOn.fill(today);
      await submit.click();
      await expectFormStatus(consultant, "client-result-relay", notSubmitted(1));
      await expect(channel).toHaveAccessibleDescription("Choose the channel.");
      await expect(channel).toHaveAttribute("aria-invalid", "true");
      await expect(channel).toBeFocused();
      expect(counter.sent()).toBe(0);
      await channel.selectOption("email");
      await relayedOn.fill("2025-1-3");
      await submit.click();
      await expectFormStatus(consultant, "client-result-relay", notSubmitted(1));
      await expect(relayedOn).toHaveAccessibleDescription(relayDate);
      await expect(relayedOn).toHaveAttribute("aria-invalid", "true");
      await expect(relayedOn).toBeFocused();
      await expect(channel).not.toHaveAttribute("aria-invalid");
      expect(counter.sent()).toBe(0);
      await relayedOn.fill(old);
      await submit.click();
      await expectFormStatus(consultant, "client-result-relay", notSubmitted(1));
      await expect(relayedOn).toHaveAccessibleDescription(relayedBeforeOfficialization);
      expect(counter.sent()).toBe(0);
    } finally { counter.stop(); }

    // The consultant records relay 1 by email today; its request is the template for the refused relays below.
    const relayReq = await recordResultRelay<ResultRelayRequest>(consultant, { channel: "email", date: today });
    expect(relayReq.payload.request).toEqual({
      command_id: commandId, topic_id: topic, official_version: 1, agreement: null, channel: "email", relayed_on_micros: utcMidnight(today),
    });
    expect(relayReq.result).toMatchObject({ result_relay: 1, official_version: 1 });

    // The server refuses every changed request and writes nothing; each request is sent only after the previous refusal returned.
    const refuse = (change: Partial<ResultRelayRequest>) => replay(consultant, relayReq.request, freshCommand(relayReq.payload, change));
    const refusals: [Partial<ResultRelayRequest>, string][] = [
      [{ topic_id: unofficial.topic }, noOfficialToRelay],
      [{ official_version: 2 }, resultRelayConflict],
      [{ official_version: 0 }, previewFirst],
      [{ agreement: { under_reconsideration: { reconsideration: 1, since_topic_version: a } } }, resultRelayConflict],
      [{ agreement: { under_reconsideration: { reconsideration: 0, since_topic_version: a } } }, previewFirst],
      [{ relayed_on_micros: utcMidnight(today) + 1 }, relayDate],
      [{ relayed_on_micros: utcMidnight(utcDay(3)) }, relayedLater],
      [{ relayed_on_micros: utcMidnight(old) }, relayedBeforeOfficialization],
    ];
    for (const [change, message] of refusals) {
      const refused = await refuse(change);
      expect(refused.ok, JSON.stringify(change)).toBe(false);
      expect(refused.text, JSON.stringify(change)).toContain(message);
      expect(refused.text).not.toMatch(uuid);
    }
    expect((await reloadClientRelay<ClientRelayView>(consultant)).result_relays).toHaveLength(1);

    // The same command replays its receipt; the same command with another date conflicts.
    const repeated = await replay(consultant, relayReq.request, relayReq.payload);
    expect(repeated.ok, repeated.text).toBe(true);
    expect(JSON.parse(repeated.text)).toMatchObject({ result_relay: 1, official_version: 1 });
    const changed = await replay(consultant, relayReq.request, { request: { ...relayReq.payload.request, relayed_on_micros: utcMidnight(utcDay(1)) } });
    expect(changed.ok).toBe(false);
    expect(changed.text).toContain(resultRelayConflict);
    expect((await reloadClientRelay<ClientRelayView>(consultant)).result_relays).toHaveLength(1);

    // A topic the consultant is not a member of answers like an unknown topic.
    const foreign = await refuse({ topic_id: outside.topic });
    const unknown = await refuse({ topic_id: randomUUID() });
    expect(foreign.ok).toBe(false);
    expect(foreign.text).toContain("not found");
    expect(foreign).toEqual(unknown);
    expect(foreign.text).not.toContain(outside.topic);
    await noLeaks(consultant, [outside.title]);

    // Replay is authorized first: once the consultant is removed, their original request is `not found`, not its receipt.
    run(["admin", "topic-member", "remove", "--topic", topic, "--actor-id", outside.ownerId, "--member-handle", CONSULTANT]);
    await expect(topicRevoked(consultant)).toBeVisible(cliLive);
    await expect(resultReview(consultant)).toHaveCount(0);
    const revoked = await replay(consultant, relayReq.request, relayReq.payload);
    expect(revoked.ok).toBe(false);
    expect(revoked.text).toContain("not found");
    expect(revoked).toEqual(unknown);
    const remaining = await openClientRelay<ClientRelayView>(owner, topic);
    expect(remaining.value.result_relays?.map(item => [item.result_relay, item.relayer])).toEqual([[1, formerMember]]);
  } finally { await fixture.close(); }
});

test("a result relay whose response is lost is confirmed by resending its exact request after a live update, Read again and an invalidated preview, recording it once", async ({ browser }) => {
  test.setTimeout(240_000);
  const fixture = await setupDecisionTopic(browser, "client-result-recovery", () => {});
  try {
    const [, observer, consultant] = fixture.pages;
    const { topic, unique } = fixture;
    const today = utcDay(0);
    const flow = await agreeOnWording(fixture, "Agree");
    expect(await officializeFrom(observer, 1)).toBe(flow.topicVersion);
    for (const page of fixture.pages) await expect(page.locator("#decision-official-status")).toHaveText(statusLine(1, flow.topicVersion), live);
    for (const page of [observer, consultant]) await openClientRelay<ClientRelayView>(page, topic);

    // The relay commits but its response is lost.
    const lostRelay = await loseNextResponse(consultant, "record_result_review_relay");
    const observerSeesRelay = clientRelayRead<ClientRelayView>(observer, value => value.result_relays?.length === 1);
    await openResultPreview(consultant);
    const relay = await fillResultRelay(consultant, { channel: "email", date: today });
    await relay.getByRole("button", { name: "Record result relay", exact: true }).click();
    const status = await expectFormStatus(consultant, "client-result-relay", formUnknown);
    const lost = lostRelay();
    const lostBody = JSON.parse(lost.body) as { request: ResultRelayRequest };
    expect(lostBody.request).toEqual({
      command_id: commandId, topic_id: topic, official_version: 1, agreement: null, channel: "email", relayed_on_micros: utcMidnight(today),
    });
    const lostResult = JSON.parse(lost.text) as ResultRelayResult;
    expect(Object.keys(lostResult).sort()).toEqual(resultKeys);
    expect(lostResult).toMatchObject({ result_relay: 1, official_version: 1 });
    await observerSeesRelay;

    // Both screens show relay 1 live; the consultant's preview stays open with its inputs, the unknown outcome and the same submission, also
    // after Read again (the observer's opener is closed and offered).
    for (const page of [observer, consultant]) await expect(resultRelay(page, 1)).toBeVisible(live);
    const submit = formRegion(consultant, "client-result-relay").getByRole("button", { name: "Record result relay", exact: true });
    const kept = async () => {
      await expect(opener(consultant)).toHaveAttribute("aria-expanded", "true");
      await expect(resultPreview(consultant)).toBeVisible();
      await expectFormStatus(consultant, "client-result-relay", formUnknown);
      await expect(relay.getByRole("textbox", { name: "Relayed on (UTC date)", exact: true })).toHaveValue(today);
      await expect(submit).toBeEnabled();
    };
    await kept();
    await expect(opener(observer)).toBeVisible();
    await expect(opener(observer)).toHaveAttribute("aria-expanded", "false");
    expect((await reloadClientRelay<ClientRelayView>(consultant)).result_relays).toHaveLength(1);
    await kept();

    // A client answer marking the decision opens reconsideration 1: the preview becomes invalid, yet the unconfirmed relay keeps its form with
    // the kept channel, the unknown outcome and its same submission (the absence of a valid preview is no confirmation).
    await poseClientQuestion(observer, `Which teams use the pilot first ${unique}?`);
    await recordClientAnswer(observer, 1, {
      quote: `The pilot must include the finance team ${unique}.`, speaker: `Ms. Han, client PM ${unique}`, channel: "meeting", date: today,
      marks: [`Decision wording v1: “${flow.wording.replace(/\s+/g, " ")}”`],
    });
    await expect(resultPreview(consultant).locator("#client-result-preview-invalid")).toHaveText(invalidPreview, live);
    await expect(channelOf(consultant)).toHaveValue("email");
    await expectFormStatus(consultant, "client-result-relay", formUnknown);
    await expect(submit).toBeEnabled();
    // Escape from the kept form's field closes the invalid preview too; opened again, the unconfirmed relay still keeps its channel, its unknown
    // outcome and its same submission.
    await escapeCloses(consultant, channelOf(consultant));
    await form(resultReview(consultant), resultRelayFormName);
    await expect(channelOf(consultant)).toHaveValue("email");
    await expectFormStatus(consultant, "client-result-relay", formUnknown);
    await expect(submit).toBeEnabled();

    // The same submission resends the kept request unchanged and gets the original receipt; the preview closes and the focus lands on relay 1.
    const [receipt] = await Promise.all([
      consultant.waitForResponse(candidate => candidate.request().method() === "POST" && candidate.url().includes("record_result_review_relay")),
      submit.click(),
    ]);
    expect(receipt.ok(), await receipt.text()).toBe(true);
    expect(receipt.request().postData()).toBe(lost.body);
    const confirmed = await receipt.json() as ResultRelayResult;
    expect({ result_relay: confirmed.result_relay, official_version: confirmed.official_version }).toEqual({ result_relay: lostResult.result_relay, official_version: lostResult.official_version });
    await expectFormOutcome(consultant, "client-result-relay", "Relay 1 of official version 1 recorded. No client response is recorded yet.");
    await expect(resultRelay(consultant, 1)).toBeFocused();
    await expect(status).toHaveCount(0);
    await expect(resultPreview(consultant)).toHaveCount(0);
    await expect(opener(consultant)).toHaveAttribute("aria-expanded", "false");
    expect((await reloadClientRelay<ClientRelayView>(consultant)).result_relays).toHaveLength(1);
    await expect(resultReview(consultant).locator("ol#client-result-relays > li")).toHaveCount(1);

    // The original request returns its first receipt and records nothing twice.
    const repeated = await replay(consultant, lost.request, lostBody);
    expect(repeated.ok, repeated.text).toBe(true);
    expect(JSON.parse(repeated.text)).toMatchObject({ result_relay: 1, official_version: 1 });
    expect((await reloadClientRelay<ClientRelayView>(observer)).result_relays?.map(item => item.result_relay)).toEqual([1]);
  } finally { await fixture.close(); }
});
