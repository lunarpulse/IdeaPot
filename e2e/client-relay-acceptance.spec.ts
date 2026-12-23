import { randomUUID } from "node:crypto";
import { expect, test } from "@playwright/test";
import type { Locator, Page } from "@playwright/test";
import {
  agreeOnWording, checkUnderstanding, clientRelay, clientReview, clientReviewForm, cliLive, commandId, conditionsOnlyForConditional,
  conditionsRequired, conflict, containsJsonString, decisionPanel, events, expectFormOutcome, expectFormStatus, expectTopicVersion, fillClientReview, form, formOpener, formRegion, formRejected,
  formUnknown, freshCommand, goToArea, impactChange, impactReviewCause, live, loseNextResponse, marksNotAllowed, noLeaks, noSuchEvidence, noSuchResultRelay, noSuchReview,
  notificationKeys, notMarked, notTheRecorder, officialContent, officializeFrom, officialReview, openClientRelay, opened, openHeading, openOfficialView, openResultPreview,
  openWorkbench, outcomeLabel, pastReview, poseClientQuestion, probe, reasonControl, reconsiderationPanel, recordClientAnswer, recordClientReview, recordResultRelay, register,
  relaySubmit, reloadClientRelay, reloadReflected, replay, resultRelay, resultReview, reviewBinding, reviewBoundary, reviewCause, reviewDateFormat, reviewLine, reviewNotRelayed,
  reviewNotRelayedSince, reviewRelayed, reviewResult, reviewStatus, run, saidBeforeRelay, seedTopicAccounts, setupDecisionTopic, stateDecision, statusLine, topicRevoked,
  understanding, utcDay, utcMidnight, uuid, workbench, consensusOn, noResponse, expectUnknownTarget, refusalCode,
} from "./support";
import type { ClientReviewResult } from "./support";

const handles = ["tracer_owner", "tracer_observer", "tracer_consultant"] as const;
const passwords = [process.env.TRACER_OWNER_PASSWORD, process.env.TRACER_OBSERVER_PASSWORD, process.env.TRACER_CONSULTANT_PASSWORD];
if (!process.env.IDEAPOT_CLI || passwords.some(value => !value)) throw new Error("Set IDEAPOT_CLI and all three TRACER account passwords");
const [OWNER, OBSERVER, CONSULTANT] = handles;

type Currency = "current" | { reconsidered_since: { reconsideration: number; since_topic_version: number } } | { replaced: { current_official_version: number } };
type ReplacesRequest = { later_response: { review: number } } | { correction: { review: number; reason: string } } | null;
type ReviewRequest = {
  command_id: string; topic_id: string; result_relay: number; outcome: string; conditions: string | null; quote: string; speaker: string; channel: string;
  source_time_micros: number; evidence: { material_id: string; version: number } | null; replaces: ReplacesRequest; changes?: unknown[];
};
type LatestReview = { review: number; result_relay: number; official_version: number; outcome: string; source_time_micros: number; currency: Currency };
type ReviewRead = {
  review: number; outcome: string; conditions: string | null; quote: string; speaker: string; channel: string; source_time_micros: number; recorder: string;
  topic_version: number; recorded_at_micros: number; evidence: { title: string; version: number; current_version: number; available: boolean } | null;
  replaces: unknown; replaced_by: unknown; context_change: unknown;
};
type ClientRelayView = {
  read_at_micros: number; latest_client_review?: LatestReview; result_relays?: { result_relay: number; reviews?: ReviewRead[] }[];
  review_evidence_candidates?: { material_id: string; version: number; title: string }[];
} & Record<string, unknown>;
type OfficialView = { latest_client_review?: LatestReview } & Record<string, unknown>;

// Exact S-11, S-02 and server strings (crates/web/src/i18n/en.rs, crates/web/src/official.rs, crates/domain/src/client_relay.rs,
// crates/application/src/services/client_relay.rs).
const saidLater = "The date the client said it cannot be later than today.";
const quoteControl = "Remove control characters from the client's words.";
const speakerControl = "Remove control characters and line breaks from who said it.";
const conditionsControl = "Remove control characters from the conditions.";
/** The name of the response form's replacement choice for current response `n`. */
const relates = (n: number) => `How this response relates to response ${n}`;
const requestKeys = ["channel", "command_id", "conditions", "evidence", "outcome", "quote", "replaces", "result_relay", "source_time_micros", "speaker", "topic_id"];
const resultKeys = ["cursor", "official_version", "result_relay", "review"];
const latestKeys = ["currency", "official_version", "outcome", "result_relay", "review", "source_time_micros"];
const reviewKeys = [
  "channel", "conditions", "context_change", "evidence", "outcome", "quote", "recorded_at_micros", "recorder", "replaced_by", "replaces", "review",
  "source_time_micros", "speaker", "topic_version",
];
const evidenceKeys = ["available", "current_version", "title", "version"];


/** Waits until `page`'s probe heard exactly `count` notifications for `topic`, all content-free `client_relay` ones, and returns them. */
async function clientRelayNotifications(page: Page, topic: string, count: number) {
  const forTopic = async () => (await events(page)).filter(entry => entry.notification.topic_id === topic);
  await expect.poll(async () => (await forTopic()).length, live).toBe(count);
  const heard = await forTopic();
  expect([...new Set(heard.map(entry => entry.notification.kind))]).toEqual(["client_relay"]);
  for (const entry of heard) expect(Object.keys(entry.notification).sort()).toEqual(notificationKeys);
  return heard;
}

/** Clicks `action` and returns the `record_client_review` response it caused. */
async function reviewPosted(page: Page, action: Locator) {
  const [response] = await Promise.all([
    page.waitForResponse(candidate => candidate.request().method() === "POST" && candidate.url().includes("record_client_review")),
    action.click(),
  ]);
  return response;
}

test("silence, agreement, officialization and a relay are never acceptance; a recorded acceptance binds to official version 1, survives reconsideration, reads as a past version after official version 2 and is replaced by a later conditional response", async ({ browser }) => {
  test.setTimeout(240_000);
  let evidence = "";
  const fixture = await setupDecisionTopic(browser, "client-acceptance", (directory, topic, unique) => {
    evidence = register(directory, topic, `Client mail ${unique}`).target_id;
  });
  try {
    const [owner, observer, consultant] = fixture.pages;
    const { topic, unique } = fixture;
    const today = utcDay(0);
    const evidenceTitle = `Client mail ${unique}`;
    const speaker = "Ms. Han, client PM";
    const flow = await agreeOnWording(fixture, "Agree");
    const a = flow.topicVersion;

    // Every related member agreed: S-11 has no official content, no client review and no acceptance.
    const agreed = await openClientRelay<ClientRelayView>(consultant, topic);
    await expect(resultReview(consultant).locator("#client-result-review-none")).toBeVisible();
    expect(agreed.value).not.toHaveProperty("latest_client_review");
    expect((await resultReview(consultant).innerText()).toLowerCase()).not.toContain("accepted");

    // Officialized: the line says not relayed; nothing but the fixed sentence mentions acceptance.
    expect(await officializeFrom(observer, 1)).toBe(a);
    const officialized = await openOfficialView<OfficialView>(owner);
    await expect(officialReview(owner)).toHaveText(reviewNotRelayed(1), live);
    await expect(officialReview(owner)).toHaveAttribute("data-client-review", "not_relayed");
    expect(await officialReview(owner).getAttribute("data-past-client-review")).toBeNull();
    expect(officialized.value).not.toHaveProperty("latest_client_review");
    const notRelayedText = (await officialReview(owner).innerText()).toLowerCase();
    expect(notRelayedText.split("accept").length - 1).toBe(1);

    // Relayed: still no client response on S-11, S-02 or in either read.
    await openClientRelay<ClientRelayView>(observer, topic);
    await openResultPreview(consultant);
    await recordResultRelay(consultant, { channel: "email", date: today });
    for (const page of [observer, consultant]) {
      const response = resultRelay(page, 1).locator("#client-result-relay-1-response");
      await expect(response).toHaveText(noResponse, live);
      await expect(response).toHaveAttribute("data-record-kind", "no_client_response");
      await expect(formOpener(resultRelay(page, 1), clientReviewForm(1))).toBeVisible();
      await expect(reviewStatus(page)).toHaveText(reviewRelayed(1, today, 1), live);
    }
    await expect(officialReview(owner)).toHaveText(reviewRelayed(1, today, 1), cliLive);
    const relayed = await reloadClientRelay<ClientRelayView>(observer);
    expect(relayed.result_relays).toHaveLength(1);
    expect(relayed).not.toHaveProperty("latest_client_review");
    expect(relayed.result_relays![0]).not.toHaveProperty("reviews");
    const relayedView = await reloadReflected<OfficialView>(owner, officialContent(owner), "Reload official content", "read_official_content_reflected");
    expect(relayedView).toHaveProperty("latest_client_relay");
    expect(relayedView).not.toHaveProperty("latest_client_review");

    // The member who is not related records the client's acceptance with the topic-members evidence E.
    for (const page of [owner, observer]) await probe(page);
    const q1 = `We accept version one as written ${unique}`;
    const review1 = await recordClientReview<ReviewRequest>(consultant, 1, {
      outcome: "accepted", quote: q1, speaker, channel: "meeting", date: today, evidence: { material: evidence, version: 1 },
    });
    expect(Object.keys(review1.payload.request).sort()).toEqual(requestKeys);
    expect(review1.payload.request).toEqual({
      command_id: commandId, topic_id: topic, result_relay: 1, outcome: "accepted", conditions: null, quote: q1, speaker, channel: "meeting",
      source_time_micros: utcMidnight(today), evidence: { material_id: evidence, version: 1 }, replaces: null,
    });
    expect(Object.keys(review1.result).sort()).toEqual(resultKeys);
    expect(review1.result).toMatchObject({ review: 1, result_relay: 1, official_version: 1 });
    await expectFormOutcome(consultant, "client-result-relay-1-review", "Client response recorded for relay 1 as response 1.");
    await expect(clientReview(consultant, 1)).toBeFocused();

    // Live on S-11 for the observer.
    const review = clientReview(observer, 1);
    await expect(review).toHaveAttribute("data-review-outcome", "accepted", live);
    await expect(review).toHaveAttribute("data-review-current", "true");
    await expect(review.locator("#client-review-1-outcome")).toHaveText(outcomeLabel("accepted", 1));
    await expect(review.locator("#client-review-1-quote")).toHaveText(q1);
    await expect(review.locator("#client-review-1-source")).toHaveText(`Said by ${speaker} · Meeting · said on ${today} UTC`);
    await expect(review.locator("#client-review-1-recorder")).toHaveText(new RegExp(`^Recorded by ${CONSULTANT} at Topic v${a} · .+ UTC$`));
    await expect(review.locator("#client-review-1-evidence")).toHaveText(`Evidence: “${evidenceTitle}” v1`);
    await expect(review.locator("#client-review-1-binding")).toHaveText(reviewBinding("current", 1));
    await expect(review.locator("#client-review-1-boundary")).toHaveText(reviewBoundary(1));
    await expect(resultRelay(observer, 1).locator("#client-result-relay-1-response")).toHaveText(
      `Current client response: ${outcomeLabel("accepted", 1)} (response 1, said on ${today} UTC).`,
    );
    const acceptedLine = reviewLine("accepted", 1, 1, 1, today);
    await expect(reviewStatus(observer)).toHaveText(acceptedLine);
    await expect(reviewStatus(observer)).toHaveAttribute("data-client-review", "accepted");

    // Live on S-02, apart from the team's agreement, the official status and the topic version.
    await expect(officialReview(owner)).toHaveText(acceptedLine, live);
    await expect(officialContent(owner).locator("#official-current-heading")).toHaveText("Official version 1 (current)");
    await expect(owner.locator("#decision-official-status")).toHaveText(statusLine(1, a));
    await expectTopicVersion(decisionPanel(owner), a);
    expect(await officialContent(owner).locator("#official-current-heading #official-client-review").count()).toBe(0);
    expect(await owner.locator("#decision-official-status #official-client-review").count()).toBe(0);
    expect(await officialReview(owner).locator("#official-current-heading, #decision-official-status").count()).toBe(0);

    // Both probes heard one content-free `client_relay` notification without the client's words.
    for (const page of [owner, observer]) {
      await clientRelayNotifications(page, topic, 1);
      expect(containsJsonString(await events(page), q1)).toBe(false);
    }

    // The S-11 reads are alike apart from their read time, with exact key sets; the official read carries the same latest response.
    const reads = [await reloadClientRelay<ClientRelayView>(observer), await reloadClientRelay<ClientRelayView>(consultant)];
    expect({ ...reads[1], read_at_micros: 0 }).toEqual({ ...reads[0], read_at_micros: 0 });
    const [read] = reads;
    // Positive control for the probe check above: the same helper finds the client's words in the authorized read.
    expect(containsJsonString(read, q1)).toBe(true);
    expect(Object.keys(read.latest_client_review!).sort()).toEqual(latestKeys);
    expect(read.latest_client_review).toEqual({
      review: 1, result_relay: 1, official_version: 1, outcome: "accepted", source_time_micros: utcMidnight(today), currency: "current",
    });
    const reviews = read.result_relays![0].reviews!;
    expect(reviews).toHaveLength(1);
    expect(Object.keys(reviews[0]).sort()).toEqual(reviewKeys);
    expect(Object.keys(reviews[0].evidence!).sort()).toEqual(evidenceKeys);
    expect(reviews[0]).toEqual({
      review: 1, outcome: "accepted", conditions: null, quote: q1, speaker, channel: "meeting", source_time_micros: utcMidnight(today), recorder: CONSULTANT,
      topic_version: a, recorded_at_micros: expect.any(Number), evidence: { title: evidenceTitle, version: 1, current_version: 1, available: true },
      replaces: null, replaced_by: null, context_change: null,
    });
    expect(read.review_evidence_candidates).toEqual([{ material_id: evidence, version: 1, title: evidenceTitle }]);
    const view = await reloadReflected<OfficialView>(owner, officialContent(owner), "Reload official content", "read_official_content_reflected");
    expect(view.latest_client_review).toEqual(read.latest_client_review);
    // The official state is unchanged: the current official version is still the current agreement.
    expect(view).not.toHaveProperty("agreement");
    // No identifier but E's, and E's only as an evidence candidate.
    for (const response of [...reads, view]) expect(JSON.stringify(response).split(unique).join("").split(evidence).join("")).not.toMatch(uuid);
    for (const response of reads) expect(containsJsonString({ ...response, review_evidence_candidates: [] }, evidence)).toBe(false);
    expect(containsJsonString(view, evidence)).toBe(false);

    // A client answer marking the decision opens reconsideration 1 at Topic v{a+1}; the acceptance stays bound to official version 1.
    await poseClientQuestion(observer, `Which teams start the pilot ${unique}?`);
    const answered = await recordClientAnswer(observer, 1, {
      quote: `Start with the finance team ${unique}`, speaker, channel: "meeting", date: today, marks: [`Decision wording v1: “${flow.wording}”`],
    });
    expect(answered.result.context_topic_version).toBe(a + 1);
    const reconsideredLine = reviewLine("accepted", 1, 1, 1, today, { r: 1, s: a + 1 });
    await expect(reviewStatus(consultant)).toHaveText(reconsideredLine, live);
    await expect(clientReview(consultant, 1).locator("#client-review-1-binding")).toHaveText(reviewBinding("reconsidered_since", 1, undefined, 1, a + 1));
    await expect(officialContent(owner).locator("#official-current-heading")).toHaveText("Official version 1 (under reconsideration)", cliLive);
    await expect(officialReview(owner)).toHaveText(reconsideredLine, live);
    // The acceptance does not close the reconsideration.
    await expect(reconsiderationPanel(owner).locator("#decision-reconsideration-heading")).toHaveText(openHeading(1, 1));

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
    expect(await officializeFrom(owner, 2)).toBe(a + 1);

    // The acceptance now reads as one of past official version 1; version 2 has not been reviewed.
    const pastAccepted = `${reviewNotRelayedSince(2, 1, today, 1)} ${pastReview("accepted", 1, 1, today, 2)}`;
    await expect(reviewStatus(consultant)).toHaveText(pastAccepted, cliLive);
    await expect(reviewStatus(consultant)).toHaveAttribute("data-client-review", "not_relayed");
    await expect(reviewStatus(consultant)).toHaveAttribute("data-past-client-review", "accepted");
    await expect(clientReview(consultant, 1).locator("#client-review-1-binding")).toHaveText(reviewBinding("replaced", 1, 2));
    await expect(clientReview(consultant, 1).locator("#client-review-1-outcome")).toHaveText(outcomeLabel("accepted", 1));
    await expect(officialContent(owner).locator("#official-current-heading")).toHaveText("Official version 2 (current)", cliLive);
    await expect(officialReview(owner)).toHaveText(pastAccepted, live);
    await expect(officialReview(owner)).toHaveAttribute("data-past-client-review", "accepted");
    // After the positive lines above: the acceptance never moved to official version 2.
    for (const text of [await clientRelay(consultant).innerText(), await officialContent(owner).innerText()]) {
      expect(text).not.toContain("Client accepted official version 2");
      expect(text).not.toContain("the client accepted official version 2");
    }

    // The owner records the client's later conditional response to the past relay 1.
    await openClientRelay<ClientRelayView>(owner, topic);
    const c1 = `Only after the finance review ${unique}`;
    const q2 = `We accept version one once finance signs off ${unique}`;
    const later = await recordClientReview<ReviewRequest>(owner, 1, {
      outcome: "conditionally_accepted", conditions: c1, quote: q2, speaker, channel: "call", date: today, replaces: { review: 1, kind: "later_response" },
    });
    expect(later.result).toMatchObject({ review: 2, result_relay: 1, official_version: 1 });
    expect(later.payload.request).toMatchObject({ outcome: "conditionally_accepted", conditions: c1, replaces: { later_response: { review: 1 } } });
    const pastConditional = `${reviewNotRelayedSince(2, 1, today, 1)} ${pastReview("conditionally_accepted", 1, 2, today, 2)}`;
    for (const page of [owner, consultant]) {
      await expect(clientReview(page, 1).locator("#client-review-1-replaced")).toHaveText("Replaced by response 2: the client responded again.", live);
      await expect(clientReview(page, 1)).toHaveAttribute("data-review-current", "false");
      await expect(clientReview(page, 2)).toHaveAttribute("data-review-current", "true");
      await expect(clientReview(page, 2).locator("#client-review-2-replaces")).toHaveText("The client's later response; it replaces response 1.");
      await expect(clientReview(page, 2).locator("#client-review-2-conditions")).toHaveText(`Conditions the client stated: ${c1}`);
      await expect(reviewStatus(page)).toHaveText(pastConditional);
      await expect(reviewStatus(page)).toHaveAttribute("data-client-review", "not_relayed");
      await expect(reviewStatus(page)).toHaveAttribute("data-past-client-review", "conditionally_accepted");
    }

    // The consultant relays official version 2: the line names relay 2 and keeps the same past sentence.
    await openResultPreview(consultant);
    const relay2 = await recordResultRelay(consultant, { channel: "email", date: today });
    expect(relay2.result).toMatchObject({ result_relay: 2, official_version: 2 });
    const relayedPast = `${reviewRelayed(2, today, 2)} ${pastReview("conditionally_accepted", 1, 2, today, 2)}`;
    for (const page of [owner, consultant]) {
      await expect(reviewStatus(page)).toHaveText(relayedPast, live);
      await expect(reviewStatus(page)).toHaveAttribute("data-client-review", "relayed");
      await expect(reviewStatus(page)).toHaveAttribute("data-past-client-review", "conditionally_accepted");
      await expect(resultRelay(page, 2).locator("#client-result-relay-2-response")).toHaveText(noResponse);
      await expect(resultRelay(page, 2).locator("#client-result-relay-2-response")).toHaveAttribute("data-record-kind", "no_client_response");
    }
  } finally { await fixture.close(); }
});

test("a non-acceptance changes nothing unmarked; a marked change request opens reconsideration and links S-09; only its recorder corrects a response; refused, foreign and revoked responses write nothing", async ({ browser }) => {
  test.setTimeout(240_000);
  const ids = { evidence: "", private: "", privateTitle: "" };
  const outside = { topic: "", title: "", ownerId: "", evidence: "" };
  const fixture = await setupDecisionTopic(browser, "client-acceptance-refusals", (directory, topic, unique) => {
    ids.evidence = register(directory, topic, `Client mail ${unique}`).target_id;
    ids.privateTitle = `Observer private notes ${unique}`;
    ids.private = workbench(directory, topic, OBSERVER, {
      RegisterMaterial: { filename: "observer-notes.md", title: ids.privateTitle, body: `# ${ids.privateTitle}`, audience: "Only me", original_location: null, source_revision: null, authored_at_micros: null },
    }).target_id;
    // A topic of the owner alone, with its own topic-members material; the accounts are the same in every seed.
    outside.title = `Client acceptance outside ${unique}`;
    const seeded = seedTopicAccounts(directory, `client-acceptance-outside-${unique}`, {
      owner: OWNER, title: outside.title, purpose: "Keep a topic without the consultant", members: [], related: [{ handle: OWNER, reason: `Owns the outside topic ${unique}` }],
    });
    outside.topic = seeded.topic;
    outside.ownerId = seeded.accountId(OWNER);
    outside.evidence = register(directory, outside.topic, `Outside mail ${unique}`).target_id;
  });
  try {
    const [owner, observer, consultant] = fixture.pages;
    const { topic, unique } = fixture;
    const today = utcDay(0);
    const flow = await agreeOnWording(fixture, "Agree");
    const a = flow.topicVersion;
    expect(await officializeFrom(observer, 1)).toBe(a);
    for (const page of [observer, consultant]) await openClientRelay<ClientRelayView>(page, topic);
    await openResultPreview(consultant);
    await recordResultRelay(consultant, { channel: "email", date: today });
    await openOfficialView<OfficialView>(owner);

    // Not accepted, unmarked: nothing in the team's state moves.
    await expect(resultRelay(observer, 1)).toBeVisible(live);
    for (const page of [owner, consultant]) await probe(page);
    const notAccepted = await recordClientReview<ReviewRequest>(observer, 1, {
      outcome: "not_accepted", quote: `Not like this ${unique}`, speaker: "Ms. Han", channel: "call", date: today,
    });
    expect(notAccepted.result.review).toBe(1);
    expect(notAccepted.result).not.toHaveProperty("context_topic_version");
    await expect(clientReview(observer, 1).locator("#client-review-1-context")).toHaveText(notMarked);
    await expect(reviewStatus(observer)).toHaveText(reviewLine("not_accepted", 1, 1, 1, today));
    await expect(officialReview(owner)).toHaveText(reviewLine("not_accepted", 1, 1, 1, today), live);
    await expect(officialContent(owner).locator("#official-current-heading")).toHaveText("Official version 1 (current)");
    await expectTopicVersion(decisionPanel(owner), a);
    await expect(owner.locator("#decision-official-status")).toBeVisible();
    await expect(reconsiderationPanel(owner)).toHaveCount(0);
    for (const page of [owner, consultant]) await clientRelayNotifications(page, topic, 1);

    // The client's later change request, marking the decision wording.
    await expect(clientReview(consultant, 1)).toBeVisible(live);
    const quote = `Change the start date ${unique}`;
    const changed = await recordClientReview<ReviewRequest>(consultant, 1, {
      outcome: "change_requested", quote, speaker: "Ms. Han", channel: "email", date: today,
      replaces: { review: 1, kind: "later_response" }, marks: [`Decision wording v1: “${flow.wording}”`],
    });
    expect(changed.result).toMatchObject({ review: 2, context_topic_version: a + 1 });
    expect(changed.payload.request.changes).toEqual([{ decision: { wording_version: 1 } }]);
    expect(changed.payload.request.replaces).toEqual({ later_response: { review: 1 } });
    await expect(officialContent(owner).locator("#official-current-heading")).toHaveText("Official version 1 (under reconsideration)", cliLive);
    await expect(reconsiderationPanel(owner).locator("#decision-reconsideration-causes > li")).toHaveText([opened(a + 1, reviewCause(2, CONSULTANT, a + 1))], live);
    const second = clientReview(consultant, 2);
    await expect(second.locator("#client-review-2-context")).toHaveText(`Changed the existing context at Topic v${a + 1}. Marked as changed:`);
    await expect(second.locator("#client-review-2-targets > li")).toHaveCount(1);
    await expect(second.locator("#client-review-2-impact")).toHaveText("Review the impact");
    await expect(clientReview(consultant, 1).locator("#client-review-1-replaced")).toHaveText("Replaced by response 2: the client responded again.");
    await expect(reviewStatus(consultant)).toHaveText(reviewLine("change_requested", 1, 2, 1, today, { r: 1, s: a + 1 }));

    // The S-09 row of that change shows the response and links back.
    await second.locator("#client-review-2-impact").click();
    const row = impactChange(consultant, a + 1);
    await expect(row).toHaveAttribute("data-change-kinds", /client_review_recorded/, live);
    await expect(row.locator(`#impact-change-v${a + 1}-causes > li`)).toHaveText([impactReviewCause("change_requested", 2, 1, 1)]);
    await expect(row.locator(`#impact-change-v${a + 1}-client-review-quote`)).toHaveText(quote);
    await row.getByRole("link", { name: "Open the client response", exact: true }).click();
    await expect(clientReview(consultant, 2)).toBeInViewport(live);

    // Someone else's correction is refused by the server in its own words on the form's status line, the inputs kept, and writes nothing.
    const reason = `I misheard the date ${unique}`;
    const corrected = `${quote}, by Friday`;
    const correction = await fillClientReview(observer, 1, {
      outcome: "change_requested", quote: corrected, speaker: "Ms. Han", channel: "email", date: today, replaces: { review: 2, kind: "correction", reason },
    });
    const notRecorded = await reviewPosted(observer, correction.getByRole("button", { name: "Record client response", exact: true }));
    expect(notRecorded.ok()).toBe(false);
    await expectFormStatus(observer, "client-result-relay-1-review", formRejected(notTheRecorder));
    await expect(correction.getByRole("textbox", { name: "Client's words (verbatim)", exact: true })).toHaveValue(corrected);
    await expect(resultRelay(observer, 1).locator("ol#client-result-relay-1-reviews > li")).toHaveCount(2);

    // Its recorder corrects it: the topic stays, the reconsideration stays open.
    const review3 = await recordClientReview<ReviewRequest>(consultant, 1, {
      outcome: "change_requested", quote: corrected, speaker: "Ms. Han", channel: "email", date: today, replaces: { review: 2, kind: "correction", reason },
    });
    expect(review3.result).toMatchObject({ review: 3, result_relay: 1, official_version: 1 });
    expect(review3.result).not.toHaveProperty("context_topic_version");
    expect(review3.payload.request.replaces).toEqual({ correction: { review: 2, reason } });
    await expect(clientReview(consultant, 2).locator("#client-review-2-replaced")).toHaveText("Corrected in response 3 by the member who recorded it.");
    await expect(clientReview(consultant, 3).locator("#client-review-3-replaces")).toHaveText(`Corrects the record of response 2. Reason: ${reason}`);
    await expect(clientReview(consultant, 3).locator("#client-review-3-context")).toHaveText(notMarked);
    await expect(officialContent(owner).locator("#official-current-heading")).toHaveText("Official version 1 (under reconsideration)");
    await expectTopicVersion(decisionPanel(owner), a + 1);
    await expect(reconsiderationPanel(owner).locator("#decision-reconsideration-heading")).toHaveText(openHeading(1, 1));

    // Every changed request is refused and writes nothing. The base replaces the current response 3 so the later steps are judged.
    const base = { request: { ...review3.payload.request, replaces: { later_response: { review: 3 } } as ReplacesRequest } };
    const refuse = (change: Partial<ReviewRequest>, page: Page = consultant) => replay(page, review3.request, freshCommand(base, change));
    const refusals: [Partial<ReviewRequest>, unknown][] = [
      [{ replaces: null }, "ContextChanged"],
      [{ replaces: { later_response: { review: 2 } } }, "ContextChanged"],
      [{ replaces: { later_response: { review: 9 } } }, "NoSuchClientResponse"],
      [{ result_relay: 9 }, "NoSuchResultRelay"],
      [{ outcome: "accepted", changes: [{ decision: { wording_version: 1 } }] }, "ClientMarksNotAllowed"],
      [{ outcome: "conditionally_accepted", conditions: null }, { Required: { field: "ClientConditions" } }],
      [{ outcome: "accepted", conditions: "x" }, "ConditionsOnlyWithAcceptance"],
      [{ source_time_micros: utcMidnight(utcDay(-30)) }, "ClientReviewBeforeRelay"],
      [{ source_time_micros: utcMidnight(utcDay(3)) }, "ClientSaidInFuture"],
      [{ source_time_micros: utcMidnight(today) + 1 }, { DateFormat: { field: "ClientSaidOn" } }],
      [{ quote: `${corrected}\u0007` }, { ControlCharacters: { field: "ClientQuote" } }],
      [{ speaker: "Ms.\nHan" }, { ControlCharacters: { field: "ClientSpeaker" } }],
      [{ outcome: "conditionally_accepted", conditions: "Only\u0000finance" }, { ControlCharacters: { field: "ClientConditions" } }],
      [{ replaces: { correction: { review: 3, reason: "Misheard\u0007" } } }, { ControlCharacters: { field: "ClientReviewReason" } }],
      [{ evidence: { material_id: ids.evidence, version: 2 } }, "ContextChanged"],
    ];
    for (const [change, code] of refusals) {
      const refused = await refuse(change);
      expect(refused.ok, JSON.stringify(change)).toBe(false);
      expect(refusalCode(refused.text), JSON.stringify(change)).toEqual(code);
      expect(refused.text).not.toMatch(uuid);
    }

    // The observer's Only-me material, another topic's material and an unknown id are refused alike, even when the observer cites their own.
    const privateEvidence = await refuse({ evidence: { material_id: ids.private, version: 1 } });
    const foreignEvidence = await refuse({ evidence: { material_id: outside.evidence, version: 1 } });
    const unknownEvidence = await refuse({ evidence: { material_id: randomUUID(), version: 1 } });
    const ownEvidence = await refuse({ evidence: { material_id: ids.private, version: 1 } }, observer);
    expect(privateEvidence.ok).toBe(false);
    expect(refusalCode(privateEvidence.text)).toEqual("UnknownClientEvidence");
    for (const other of [foreignEvidence, unknownEvidence, ownEvidence]) expect(other).toEqual(privateEvidence);

    const afterRefusals = await reloadClientRelay<ClientRelayView>(consultant);
    expect(afterRefusals.result_relays?.[0].reviews?.map(item => item.review)).toEqual([1, 2, 3]);
    expect(containsJsonString(afterRefusals, ids.private)).toBe(false);
    expect(containsJsonString(afterRefusals, ids.privateTitle)).toBe(false);
    await expectTopicVersion(decisionPanel(owner), a + 1);
    await noLeaks(consultant, [ids.privateTitle]);
    // The single topic page this check was written for held the workbench and both panels: the owner's four screens show none of it.
    for (const area of ["overview", "evidence", "understanding", "decision"] as const) {
      await goToArea(owner, area);
      await noLeaks(owner, [ids.privateTitle]);
    }

    // The same command replays its receipt; the same command with another outcome conflicts.
    const repeated = await replay(consultant, review3.request, review3.payload);
    expect(repeated.ok, repeated.text).toBe(true);
    expect(JSON.parse(repeated.text)).toMatchObject({ review: 3, result_relay: 1, official_version: 1 });
    expect(JSON.parse(repeated.text)).not.toHaveProperty("context_topic_version");
    const changedOutcome = await replay(consultant, review3.request, { request: { ...review3.payload.request, outcome: "not_accepted" } });
    expect(changedOutcome.ok).toBe(false);
    expect(refusalCode(changedOutcome.text)).toEqual("ContextChanged");
    expect((await reloadClientRelay<ClientRelayView>(consultant)).result_relays?.[0].reviews).toHaveLength(3);

    // A topic the consultant is not a member of answers like an unknown topic.
    const foreign = await replay(consultant, review3.request, freshCommand(review3.payload, { topic_id: outside.topic }));
    const unknown = await replay(consultant, review3.request, freshCommand(review3.payload, { topic_id: randomUUID() }));
    expect(foreign.ok).toBe(false);
    expectUnknownTarget(foreign.text);
    expect(foreign).toEqual(unknown);
    expect(foreign.text).not.toContain(outside.topic);
    await noLeaks(consultant, [outside.title]);

    // Replay is authorized first: once the consultant is removed, their original request is `not found`, not its receipt.
    run(["admin", "topic-member", "remove", "--topic", topic, "--actor-id", outside.ownerId, "--member-handle", CONSULTANT]);
    await expect(topicRevoked(consultant)).toBeVisible(cliLive);
    const revoked = await replay(consultant, review3.request, review3.payload);
    expect(revoked.ok).toBe(false);
    expectUnknownTarget(revoked.text);
    expect(revoked).toEqual(unknown);
    const remaining = await openClientRelay<ClientRelayView>(owner, topic);
    expect(remaining.value.result_relays?.[0].reviews?.map(item => item.review)).toEqual([1, 2, 3]);
  } finally { await fixture.close(); }
});

test("a response whose reply was lost is confirmed by sending the exact request again after Read again; a draft keeps the response it was started against through live updates and Read again until a conflict and a Read again, and a lost later response is confirmed the same way", async ({ browser }) => {
  test.setTimeout(240_000);
  const fixture = await setupDecisionTopic(browser, "client-acceptance-recovery", () => {});
  try {
    const [, observer, consultant] = fixture.pages;
    const { topic, unique } = fixture;
    const today = utcDay(0);
    const flow = await agreeOnWording(fixture, "Agree");
    expect(await officializeFrom(observer, 1)).toBe(flow.topicVersion);
    for (const page of [observer, consultant]) await openClientRelay<ClientRelayView>(page, topic);
    await openResultPreview(consultant);
    await recordResultRelay(consultant, { channel: "email", date: today });

    // The observer starts a draft while relay 1 has no response: its first edit pins the draft to "no response yet".
    await expect(formOpener(resultRelay(observer, 1), clientReviewForm(1))).toBeVisible(live);
    const firstQuote = `We accept it as relayed ${unique}`;
    const firstDraft = await fillClientReview(observer, 1, { outcome: "accepted", quote: firstQuote, speaker: "Mr. Lee", channel: "call", date: today });
    await expect(firstDraft.getByRole("combobox", { name: relates(1), exact: true })).toHaveCount(0);

    // The response commits but its reply is lost.
    const lost = await loseNextResponse(consultant, "record_client_review");
    const quote = `We accept ${unique}`;
    const review = await fillClientReview(consultant, 1, { outcome: "accepted", quote, speaker: "Ms. Han", channel: "meeting", date: today });
    await review.getByRole("button", { name: "Record client response", exact: true }).click();
    const status = await expectFormStatus(consultant, "client-result-relay-1-review", formUnknown);
    const original = lost();
    const sent = JSON.parse(original.body) as { request: ReviewRequest };
    expect(Object.keys(sent.request).sort()).toEqual(requestKeys);
    expect(sent.request).toEqual({
      command_id: commandId, topic_id: topic, result_relay: 1, outcome: "accepted", conditions: null, quote, speaker: "Ms. Han", channel: "meeting",
      source_time_micros: utcMidnight(today), evidence: null, replaces: null,
    });
    const committed = JSON.parse(original.text) as ClientReviewResult;
    expect(Object.keys(committed).sort()).toEqual(resultKeys);
    expect(committed).toMatchObject({ review: 1, result_relay: 1, official_version: 1 });

    // Both screens show the response live; the consultant's form stays open with its inputs, the unknown outcome and the same submission,
    // also after Read again.
    for (const page of [observer, consultant]) await expect(clientReview(page, 1)).toBeVisible(live);
    const reviewKept = async () => {
      await expect(formOpener(resultRelay(consultant, 1), clientReviewForm(1))).toHaveAttribute("aria-expanded", "true");
      await expect(formRegion(consultant, "client-result-relay-1-review")).toBeVisible();
      await expectFormStatus(consultant, "client-result-relay-1-review", formUnknown);
      await expect(review.getByRole("textbox", { name: "Client's words (verbatim)", exact: true })).toHaveValue(quote);
      await expect(review.getByRole("combobox", { name: "Client's response", exact: true })).toHaveValue("accepted");
      await expect(review.getByRole("button", { name: "Record client response", exact: true })).toBeEnabled();
    };
    await reviewKept();
    expect((await reloadClientRelay<ClientRelayView>(consultant)).result_relays?.[0].reviews).toHaveLength(1);
    await reviewKept();
    await expect(resultRelay(consultant, 1).locator("ol#client-result-relay-1-reviews > li")).toHaveCount(1);

    // The same submission resends the exact request and gets the original receipt; the focus lands on response 1.
    const posted = consultant.waitForResponse(candidate => candidate.request().method() === "POST" && candidate.url().includes("record_client_review"));
    const confirmed = (await relaySubmit<ReviewRequest, ClientReviewResult>(consultant, review, clientReviewForm(1), "record_client_review")).result;
    expect((await posted).request().postData()).toBe(original.body);
    expect({ review: confirmed.review, result_relay: confirmed.result_relay, official_version: confirmed.official_version })
      .toEqual({ review: committed.review, result_relay: committed.result_relay, official_version: committed.official_version });
    await expectFormOutcome(consultant, "client-result-relay-1-review", reviewResult(1, 1));
    await expect(clientReview(consultant, 1)).toBeFocused();
    await expect(status).toHaveCount(0);
    await expect(resultRelay(consultant, 1).locator("ol#client-result-relay-1-reviews > li")).toHaveCount(1);
    // The form is offered again, now with the replacement choice for response 1.
    await expect(formOpener(resultRelay(consultant, 1), clientReviewForm(1))).toHaveAttribute("aria-expanded", "false");
    const again = await form(resultRelay(consultant, 1), clientReviewForm(1));
    await expect(again.getByRole("combobox", { name: "How this response relates to response 1", exact: true })).toBeVisible();

    // The original request returns its first receipt and records nothing twice.
    const repeated = await replay(consultant, original.request, sent);
    expect(repeated.ok, repeated.text).toBe(true);
    expect(JSON.parse(repeated.text)).toMatchObject({ review: 1, result_relay: 1, official_version: 1 });
    expect((await reloadClientRelay<ClientRelayView>(observer)).result_relays?.[0].reviews?.map(item => item.review)).toEqual([1]);

    // The observer's draft stayed pinned to "no response yet" while response 1 arrived live: it offers no replacement choice, sends no
    // replacement and is refused as stale (the shared conflict, the inputs kept) instead of silently relating to response 1.
    const pinnedNone = await form(resultRelay(observer, 1), clientReviewForm(1));
    await expect(pinnedNone.getByRole("textbox", { name: "Client's words (verbatim)", exact: true })).toHaveValue(firstQuote);
    await expect(pinnedNone.getByRole("combobox", { name: relates(1), exact: true })).toHaveCount(0);
    const noneRefused = await reviewPosted(observer, pinnedNone.getByRole("button", { name: "Record client response", exact: true }));
    expect(noneRefused.ok()).toBe(false);
    const noneText = await noneRefused.text();
    expect(refusalCode(noneText)).toEqual("ContextChanged");
    expect(noneText).not.toMatch(uuid);
    const noneSent = noneRefused.request().postDataJSON() as { request: ReviewRequest };
    expect(Object.keys(noneSent.request).sort()).toEqual(requestKeys);
    expect(noneSent.request).toEqual({
      command_id: commandId, topic_id: topic, result_relay: 1, outcome: "accepted", conditions: null, quote: firstQuote, speaker: "Mr. Lee", channel: "call",
      source_time_micros: utcMidnight(today), evidence: null, replaces: null,
    });
    const observerStatus = await expectFormStatus(observer, "client-result-relay-1-review", formRejected(conflict));
    await expect(pinnedNone.getByRole("textbox", { name: "Client's words (verbatim)", exact: true })).toHaveValue(firstQuote);
    expect((await reloadClientRelay<ClientRelayView>(observer)).result_relays?.[0].reviews?.map(item => item.review)).toEqual([1]);
    await expect(observerStatus).toHaveCount(0);

    // Read again discarded the conflicted draft: a new draft relates to response 1, the current one; its first edit pins response 1.
    const staleQuote = `We cannot accept it yet ${unique}`;
    const staleInput = { outcome: "not_accepted", quote: staleQuote, speaker: "Mr. Lee", channel: "call", date: today } as const;
    await fillClientReview(observer, 1, { ...staleInput, replaces: { review: 1, kind: "later_response" } });

    // Meanwhile the consultant records a competing later response 2; it reaches the observer live, and the observer reads again.
    const competing = await recordClientReview<ReviewRequest>(consultant, 1, {
      outcome: "conditionally_accepted", conditions: `Only after legal signs off ${unique}`, quote: `We accept once legal signs off ${unique}`,
      speaker: "Ms. Han", channel: "email", date: today, replaces: { review: 1, kind: "later_response" },
    });
    expect(competing.result).toMatchObject({ review: 2, result_relay: 1, official_version: 1 });
    expect(competing.payload.request.replaces).toEqual({ later_response: { review: 1 } });
    await expect(clientReview(observer, 2)).toHaveAttribute("data-review-current", "true", live);
    await expect(clientReview(observer, 1)).toHaveAttribute("data-review-current", "false");
    expect((await reloadClientRelay<ClientRelayView>(observer)).result_relays?.[0].reviews?.map(item => item.review)).toEqual([1, 2]);

    // The draft still relates to response 1, not to response 2 now on screen, and its submission is refused as stale.
    const pinnedFirst = await form(resultRelay(observer, 1), clientReviewForm(1));
    await expect(pinnedFirst.getByRole("textbox", { name: "Client's words (verbatim)", exact: true })).toHaveValue(staleQuote);
    await expect(pinnedFirst.getByRole("combobox", { name: relates(1), exact: true })).toHaveValue("later_response");
    await expect(pinnedFirst.getByRole("combobox", { name: relates(2), exact: true })).toHaveCount(0);
    const staleRefused = await reviewPosted(observer, pinnedFirst.getByRole("button", { name: "Record client response", exact: true }));
    expect(staleRefused.ok()).toBe(false);
    const staleText = await staleRefused.text();
    expect(refusalCode(staleText)).toEqual("ContextChanged");
    expect(staleText).not.toMatch(uuid);
    const staleSent = staleRefused.request().postDataJSON() as { request: ReviewRequest };
    expect(Object.keys(staleSent.request).sort()).toEqual(requestKeys);
    expect(staleSent.request).toEqual({
      command_id: commandId, topic_id: topic, result_relay: 1, outcome: "not_accepted", conditions: null, quote: staleQuote, speaker: "Mr. Lee", channel: "call",
      source_time_micros: utcMidnight(today), evidence: null, replaces: { later_response: { review: 1 } },
    });
    expect(staleSent.request.command_id).not.toBe(noneSent.request.command_id);
    await expectFormStatus(observer, "client-result-relay-1-review", formRejected(conflict));
    expect((await reloadClientRelay<ClientRelayView>(observer)).result_relays?.[0].reviews?.map(item => item.review)).toEqual([1, 2]);

    // After that conflict and Read again the draft relates to response 2. The observer's later response 3 commits but its reply is lost.
    const relatesToSecond = await form(resultRelay(observer, 1), clientReviewForm(1));
    await expect(relatesToSecond.getByRole("combobox", { name: relates(2), exact: true })).toBeVisible();
    await expect(relatesToSecond.getByRole("combobox", { name: relates(1), exact: true })).toHaveCount(0);
    const lostLater = await loseNextResponse(observer, "record_client_review");
    const replacement = await fillClientReview(observer, 1, { ...staleInput, replaces: { review: 2, kind: "later_response" } });
    await replacement.getByRole("button", { name: "Record client response", exact: true }).click();
    await expectFormStatus(observer, "client-result-relay-1-review", formUnknown);
    const lostReplacement = lostLater();
    const replacementSent = JSON.parse(lostReplacement.body) as { request: ReviewRequest };
    expect(Object.keys(replacementSent.request).sort()).toEqual(requestKeys);
    expect(replacementSent.request).toEqual({
      command_id: commandId, topic_id: topic, result_relay: 1, outcome: "not_accepted", conditions: null, quote: staleQuote, speaker: "Mr. Lee", channel: "call",
      source_time_micros: utcMidnight(today), evidence: null, replaces: { later_response: { review: 2 } },
    });
    expect(replacementSent.request.command_id).not.toBe(staleSent.request.command_id);
    const replaced = JSON.parse(lostReplacement.text) as ClientReviewResult;
    expect(Object.keys(replaced).sort()).toEqual(resultKeys);
    expect(replaced).toMatchObject({ review: 3, result_relay: 1, official_version: 1 });

    // Response 3 reaches both screens live; the observer's form stays open, pinned to response 2, with the unknown outcome and the same
    // submission, also after Read again.
    for (const page of [consultant, observer]) await expect(clientReview(page, 3)).toHaveAttribute("data-review-current", "true", live);
    const replacementKept = async () => {
      await expect(formOpener(resultRelay(observer, 1), clientReviewForm(1))).toHaveAttribute("aria-expanded", "true");
      await expect(formRegion(observer, "client-result-relay-1-review")).toBeVisible();
      await expectFormStatus(observer, "client-result-relay-1-review", formUnknown);
      await expect(replacement.getByRole("combobox", { name: relates(2), exact: true })).toHaveValue("later_response");
      await expect(replacement.getByRole("textbox", { name: "Client's words (verbatim)", exact: true })).toHaveValue(staleQuote);
    };
    await replacementKept();
    expect((await reloadClientRelay<ClientRelayView>(observer)).result_relays?.[0].reviews?.map(item => item.review)).toEqual([1, 2, 3]);
    await replacementKept();

    // The same submission resends the exact request, still replacing response 2 although response 3 is now current, and gets the original
    // receipt; the focus lands on response 3.
    const replacementPosted = observer.waitForResponse(candidate => candidate.request().method() === "POST" && candidate.url().includes("record_client_review"));
    const reconfirmed = (await relaySubmit<ReviewRequest, ClientReviewResult>(observer, replacement, clientReviewForm(1), "record_client_review")).result;
    expect((await replacementPosted).request().postData()).toBe(lostReplacement.body);
    expect({ review: reconfirmed.review, result_relay: reconfirmed.result_relay, official_version: reconfirmed.official_version })
      .toEqual({ review: replaced.review, result_relay: replaced.result_relay, official_version: replaced.official_version });
    await expectFormOutcome(observer, "client-result-relay-1-review", reviewResult(1, 3));
    await expect(clientReview(observer, 3)).toBeFocused();
    await expect(observerStatus).toHaveCount(0);
    await expect(resultRelay(observer, 1).locator("ol#client-result-relay-1-reviews > li")).toHaveCount(3);
    await expect(clientReview(observer, 2).locator("#client-review-2-replaced")).toHaveText("Replaced by response 3: the client responded again.");
    await expect(clientReview(observer, 3).locator("#client-review-3-replaces")).toHaveText("The client's later response; it replaces response 2.");
    const offered = await form(resultRelay(observer, 1), clientReviewForm(1));
    await expect(offered.getByRole("combobox", { name: relates(3), exact: true })).toBeVisible();

    // The lost request returns its first receipt and records nothing twice.
    const repeatedReplacement = await replay(observer, lostReplacement.request, replacementSent);
    expect(repeatedReplacement.ok, repeatedReplacement.text).toBe(true);
    expect(JSON.parse(repeatedReplacement.text)).toMatchObject({ review: 3, result_relay: 1, official_version: 1 });
    expect((await reloadClientRelay<ClientRelayView>(consultant)).result_relays?.[0].reviews?.map(item => item.review)).toEqual([1, 2, 3]);
  } finally { await fixture.close(); }
});
