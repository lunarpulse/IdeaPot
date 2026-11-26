import { mkdtempSync, rmSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { randomUUID } from "node:crypto";
import { expect, test } from "@playwright/test";
import type { Browser, BrowserContext, Locator, Page } from "@playwright/test";
import {
  adoptKeyQuestions, agreeOnWording, answerForm, answeredSession, answerPreview, answerRegion, ask, attention, checkForm, checkHeading, checkOpener, checkRegion, composeExpertRequest, composer,
  decodeJobFrames, declineRegion, editExpertRequest,
  expectExperienceFloor, expertDeclineForm, expertOpener, expertRequestForm, formUnconfirmedEdited, formUnknown, goToArea, incoming, incomingRecord, incomingState, jobDirectly, loseNextResponse,
  notShared, onlyIds, openCheckForm, openExpertAnswer, openExpertComposer, openExpertDecline, openReview, openSession, openTopic, pressAdoptKeyQuestions, pressRunCheck,
  pressSendAnswer, pressSendRequest, pressSuggestWording, previewExpertAnswer, previewExpertRequest, privatePanel, privatePanelToggle, proposalsOf, recordAnchor,
  recoverWordingSuggestion, remaining, requestPreview, reviewForm, reviewRegion, runBreadthDepthCheck, seedTopic, sendExpertAnswer, sendExpertRequest,
  sentAnswerLabel, sentItem, sentList, sentRecord, setupDecisionTopic, signIn, wordingClarification, wordingError, wordingRecover, wordingRequest, wordingSession,
} from "./support";

const ownerPassword = process.env.TRACER_OWNER_PASSWORD;
const observerPassword = process.env.TRACER_OBSERVER_PASSWORD;
if (!process.env.IDEAPOT_CLI || !ownerPassword || !observerPassword || !process.env.TRACER_CONSULTANT_PASSWORD) {
  throw new Error("Set IDEAPOT_CLI, TRACER_OWNER_PASSWORD, TRACER_OBSERVER_PASSWORD and TRACER_CONSULTANT_PASSWORD");
}

const OWNER = "tracer_owner";
const OBSERVER = "tracer_observer";
const ALSO_RELATED = "tracer_consultant";

// Exact catalog sentences (crates/web/src/i18n/en.rs).
const oneField = "Not submitted: 1 field needs attention.";
const fields = (count: number) => `Not submitted: ${count} fields need attention.`;
const prefillHint = "Prefilled from the AI's follow-up suggestion. Edit it before you preview.";
const cancelBlocked = "Confirm the earlier request first: send it unchanged.";
const answerHelp = (requester: string) => `Only ${requester} will see your answer. It stays your own contribution and does not record anyone's understanding, stance or agreement.`;
const wordingUnknown = "The outcome of your suggestion request is unknown. Request again to confirm; the same request is reused.";
const wordingRecoverReason = "Confirm the outcome of your earlier suggestion request. This reuses that exact request and cannot use a second question.";

type Turn = { turn_id: string; question: string; answer: { follow_up: { question: string; reason: string } | null } };
type Session = { session_id: string; remaining: number; turns: Turn[] };
type CreateRequest = { session_id: string; command_id: string; recipient_id: string; source_turn_id: string; question: string; reason: string };
type ExpertRequest = { request_id: string; topic_id: string; question: string; reason: string; remaining: number; status: "pending" | "unresolved" };
type AnswerCommand = { topic_id: string; request_id: string; command_id: string; answer: string };
type Incoming = { request_id: string; response?: { state: string; answer?: string } };
type Proposals = { status: string; questions: { proposal: number; question: string }[]; adopted_for_topic_version?: number };
type CheckSession = { session_id: string; remaining: number; breadth_depth_checks?: { check_id: string; proposals?: Proposals }[] };
type CheckPayload = { request: { session_id: string; command_id: string; areas: { label: string; importance: string }[] } };
type AdoptPayload = { request: { session_id: string; command_id: string; check_id: string; questions: { proposal: number; question: string }[] } };

/** One topic owned by tracer_owner with tracer_observer as its related member, processing approved; members sign in and open its overview. */
async function open(browser: Browser, label: string, others: string[] = []) {
  const directory = mkdtempSync(join(tmpdir(), `ideapot-expert-checks-${label}-`));
  const contexts: BrowserContext[] = [];
  const close = async () => { await Promise.all(contexts.map(context => context.close())); rmSync(directory, { recursive: true, force: true }); };
  try {
    const unique = randomUUID();
    const title = `Expert and checks ${label} ${unique}`;
    const relatedReason = `Reviews pilot evidence ${unique}`;
    const topic = seedTopic(directory, `expert-checks-${label}-${unique}`, {
      owner: OWNER, title, purpose: `Ask a related member and check the records ${unique}`, members: [OBSERVER, ...others],
      related: [{ handle: OBSERVER, reason: relatedReason }, ...others.map(handle => ({ handle, reason: `Also reviews ${handle} ${unique}` }))],
    });
    const member = async (handle: string, password: string) => {
      const context = await browser.newContext({ viewport: { width: 1440, height: 900 } });
      contexts.push(context);
      const page = await context.newPage();
      await signIn(page, handle, password);
      await openTopic(page, topic);
      return page;
    };
    return { directory, unique, title, relatedReason, topic, member, close };
  } catch (error) {
    await close();
    throw error;
  }
}

/** Counts the POSTs `page` sends to `endpoint` from now on. */
function countPosts(page: Page, endpoint: string): () => number {
  let posts = 0;
  page.on("request", request => { if (request.method() === "POST" && request.url().includes(endpoint)) posts += 1; });
  return () => posts;
}

async function remainingCount(page: Page): Promise<number> {
  return Number((await remaining(page).innerText()).match(/\d+$/)![0]);
}

/** One part of the page names no record by its identifier, in its markup and its accessibility tree: only the topic's id (and the test's marker) is there. */
async function onlyTopicIdIn(scope: Locator, unique: string, topic: string) {
  await expect(scope).toBeVisible();
  for (const surface of [await scope.evaluate(element => element.outerHTML), await scope.ariaSnapshot()]) onlyIds(surface, unique, [topic]);
}

/** The whole page the same way: its markup, its accessibility tree and its title (the topic's id, and the test's marker, are the only identifiers). */
async function onlyTopicIdInPage(page: Page, unique: string, topic: string) {
  for (const surface of [await page.content(), await page.locator("body").ariaSnapshot(), await page.title()]) onlyIds(surface, unique, [topic]);
}

/** The same for the overview's one attention list (its first item the next step; it may have nothing to show). */
async function onlyTopicIdInAttention(page: Page, unique: string, topic: string) {
  const list = attention(page);
  await expect(list).toHaveCount(1);
  for (const surface of [await list.evaluate(element => element.outerHTML), await list.ariaSnapshot()]) onlyIds(surface, unique, [topic]);
}

/** The positive control of the scans: an identifier outside the allowed set is found. */
function scanFindsAnIdentifier(unique: string, topic: string) {
  expect(() => onlyIds(`record-${randomUUID()}`, unique, [topic]), "positive control: the scan finds an identifier").toThrow();
}

test("an expert request reports every problem, previews, lands on the sent request and confirms a lost send once", async ({ browser }) => {
  test.setTimeout(240_000);
  const fixture = await open(browser, "request", [ALSO_RELATED]);
  try {
    const owner = await fixture.member(OWNER, ownerPassword!);
    await openSession(owner);
    const first = (await ask<Session>(owner, `Which pilot evidence is still missing ${fixture.unique}?`)).session;
    const followUp = first.turns[0].answer.follow_up;
    expect(followUp, "the deterministic model suggests a follow-up").not.toBeNull();
    const session = (await ask<Session>(owner, `Who decides the rollout date ${fixture.unique}?`)).session;
    const left = session.remaining;
    const sends = countPosts(owner, "request_expert_clarification");

    // The composer of Q&A 1 opens beside its opener, prefilled from the AI's follow-up; the opener says it is open.
    const form = await openExpertComposer(owner, 1);
    const opener = expertOpener(owner, 1);
    await expect(composer(owner).getByRole("heading", { name: "Ask an expert", exact: true })).toBeVisible();
    const group = form.getByRole("group", { name: "Recipient", exact: true });
    const recipient = form.getByRole("radio", { name: OBSERVER, exact: true });
    const questionBox = form.getByRole("textbox", { name: "Question for the expert", exact: true });
    const reasonBox = form.getByRole("textbox", { name: "Reason for asking", exact: true });
    await expect(form.getByRole("radio")).toHaveCount(2);
    // The recipients are positions, never identifiers: the two radios hold the two positions between them.
    const position = (await recipient.getAttribute("id"))?.match(/^expert-request-recipient-([12])$/)?.[1];
    expect(position, "the recipient's id is its position").toBeDefined();
    await expect(recipient).toHaveAttribute("value", position!);
    const other = form.getByRole("radio", { name: ALSO_RELATED, exact: true });
    await expect(other).toHaveAttribute("id", position === "1" ? "expert-request-recipient-2" : "expert-request-recipient-1");
    await expect(other).toHaveAttribute("value", position === "1" ? "2" : "1");
    await expect(other).toHaveAccessibleDescription(`Related because: Also reviews ${ALSO_RELATED} ${fixture.unique}`);
    await expect(recipient).toHaveAccessibleDescription(`Related because: ${fixture.relatedReason}`);
    await expect(recipient).not.toBeChecked();
    await expect(questionBox).toHaveValue(followUp!.question);
    await expect(reasonBox).toHaveValue(followUp!.reason);
    await expect(reasonBox).toHaveAccessibleDescription(prefillHint);
    // While the composer is open with both candidates the panel names no record by its identifier.
    await onlyTopicIdIn(privatePanel(owner), fixture.unique, fixture.topic);
    scanFindsAnIdentifier(fixture.unique, fixture.topic);

    // Nothing chosen and both texts emptied: every problem at once on its own field, the focus on the first, nothing sent.
    await questionBox.fill("");
    await reasonBox.fill("");
    await previewExpertRequest(owner);
    await expect(composer(owner).getByRole("alert")).toHaveText(fields(3));
    await expect(group).toHaveAttribute("aria-invalid", "true");
    await expect(group).toHaveAccessibleDescription("Choose a recipient");
    await expect(questionBox).toHaveAttribute("aria-invalid", "true");
    await expect(questionBox).toHaveAccessibleDescription("Question for the expert is required");
    await expect(reasonBox).toHaveAttribute("aria-invalid", "true");
    await expect(reasonBox).toHaveAccessibleDescription(`${prefillHint} Reason for asking is required`);
    await expect(form.getByRole("radio").first()).toBeFocused();
    await expect(requestPreview(owner)).toHaveCount(0);
    expect(sends()).toBe(0);
    await expectExperienceFloor(privatePanel(owner), { present: [opener, composer(owner), recipient, questionBox, reasonBox] });

    // A complete request is previewed in place of the form, with exactly the preview's lines.
    const question = `Which pilot evidence should the expert review ${fixture.unique}?`;
    const reason = `The rollout depends on an expert reading ${fixture.unique}`;
    await recipient.check();
    await questionBox.fill(question);
    await reasonBox.fill(reason);
    await previewExpertRequest(owner);
    await expect(composer(owner).getByRole("alert")).toHaveCount(0);
    await expect(expertRequestForm(owner)).toHaveCount(0);
    const lines = (asked: string, why: string, questionsLeft: number) => [
      `Topic: ${fixture.title}`, `To: ${OBSERVER}`, `Related because: ${fixture.relatedReason}`, `Question: ${asked}`, `Reason: ${why}`,
      `Visible to: you and ${OBSERVER} only`, notShared, `Sending uses 1 of the ${questionsLeft} questions left in this private session.`,
    ];
    await expect(requestPreview(owner).getByRole("heading", { name: "Request preview", exact: true })).toBeVisible();
    await expect(requestPreview(owner).locator("p")).toHaveText(lines(question, reason, left));
    const send = requestPreview(owner).getByRole("button", { name: "Send request", exact: true });
    await expectExperienceFloor(privatePanel(owner), { present: [opener, composer(owner), send, requestPreview(owner).getByRole("button", { name: "Edit request", exact: true })] });
    await onlyTopicIdIn(privatePanel(owner), fixture.unique, fixture.topic);

    // Sent: the composer is gone, its opener says it is closed, the list says so and the focus is on the sent request.
    const { payload, sent } = await sendExpertRequest<CreateRequest, ExpertRequest>(owner);
    expect(sends()).toBe(1);
    expect(payload).toEqual({ session_id: session.session_id, command_id: expect.stringMatching(/^[0-9a-f-]{36}$/), recipient_id: expect.stringMatching(/^[0-9a-f-]{36}$/), source_turn_id: session.turns[0].turn_id, question, reason });
    expect(sent).toMatchObject({ status: "pending", question, reason });
    await expect(composer(owner)).toHaveCount(0);
    await expect(opener).toHaveAttribute("aria-expanded", "false");
    await expect(sentList(owner).getByRole("status")).toHaveText(`Request sent to ${OBSERVER}.`);
    await expect(sentRecord(owner, sent)).toHaveText(`Question: ${question}`);
    await expect(sentRecord(owner, sent)).toBeFocused();
    await expect(remaining(owner)).toHaveText(`Remaining questions: ${left - 1}`);
    await expectExperienceFloor(privatePanel(owner), { present: [opener, sentList(owner)] });

    // Q&A 2: the response of the send is lost. The preview stays with the shared line, also across an area move.
    const secondOpener = expertOpener(owner, 2);
    const second = { question: `Which owner signs off the pilot ${fixture.unique}?`, reason: `The sign-off decides the start ${fixture.unique}` };
    const secondForm = await openExpertComposer(owner, 2);
    await secondForm.getByRole("radio", { name: OBSERVER, exact: true }).check();
    await secondForm.getByRole("textbox", { name: "Question for the expert", exact: true }).fill(second.question);
    await secondForm.getByRole("textbox", { name: "Reason for asking", exact: true }).fill(second.reason);
    await previewExpertRequest(owner);
    const secondLines = lines(second.question, second.reason, left - 1);
    await expect(requestPreview(owner).locator("p")).toHaveText(secondLines);
    const lost = await loseNextResponse(owner, "request_expert_clarification");
    await pressSendRequest(owner);
    await expect(composer(owner).getByRole("alert")).toHaveText(formUnknown);
    expect(sends()).toBe(2);
    const lostBody = JSON.parse(lost().body) as { request: CreateRequest };
    const lostSent = JSON.parse(lost().text) as ExpertRequest;
    // The server recorded the request whose answer was lost, so its question is spent: the live read brings the
    // budget, and the preview's limit line (read from the same session) says so. The other seven lines stay as they were.
    expect(lostSent.remaining).toBe(left - 2);
    await expect(remaining(owner)).toHaveText(`Remaining questions: ${left - 2}`);
    const heldLines = lines(second.question, second.reason, left - 2);
    await expect(requestPreview(owner).locator("p")).toHaveText(heldLines);
    await expectExperienceFloor(privatePanel(owner), { present: [secondOpener, composer(owner), send] });
    await goToArea(owner, "decision");
    await goToArea(owner, "overview");
    await expect(privatePanelToggle(owner)).toHaveAttribute("aria-expanded", "true");
    await expect(secondOpener).toHaveAttribute("aria-expanded", "true");
    await expect(requestPreview(owner).locator("p")).toHaveText(heldLines);
    await expect(composer(owner).getByRole("alert")).toHaveText(formUnknown);

    // Back in the form, Cancel waits for the earlier request; a changed reason is not sent.
    const edited = await editExpertRequest(owner);
    const cancel = composer(owner).getByRole("button", { name: "Cancel", exact: true });
    await expect(cancel).toHaveAttribute("aria-disabled", "true");
    await expect(cancel).toHaveAccessibleDescription(cancelBlocked);
    await expect(composer(owner).getByRole("alert")).toHaveText(formUnknown);
    await expectExperienceFloor(privatePanel(owner), { present: [secondOpener, composer(owner), cancel] });
    const secondReason = edited.getByRole("textbox", { name: "Reason for asking", exact: true });
    await expect(secondReason).toHaveValue(second.reason);
    await secondReason.fill(`${second.reason} (edited)`);
    await previewExpertRequest(owner);
    await expect(requestPreview(owner).getByText(`Reason: ${second.reason} (edited)`, { exact: true })).toBeVisible();
    await pressSendRequest(owner);
    await expect(composer(owner).getByRole("alert")).toHaveText(formUnconfirmedEdited);
    expect(sends()).toBe(2);

    // Put back, the same command confirms it: one more sent request, one question spent.
    await (await editExpertRequest(owner)).getByRole("textbox", { name: "Reason for asking", exact: true }).fill(second.reason);
    await previewExpertRequest(owner);
    await expect(requestPreview(owner).locator("p")).toHaveText(heldLines);
    const confirmed = await sendExpertRequest<CreateRequest, ExpertRequest>(owner);
    expect(sends()).toBe(3);
    expect(confirmed.payload).toEqual(lostBody.request);
    expect(confirmed.sent.request_id).toBe(lostSent.request_id);
    expect(confirmed.sent.remaining).toBe(lostSent.remaining);
    await expect(sentList(owner).getByRole("listitem")).toHaveCount(2);
    await expect(sentItem(owner, second.question)).toHaveCount(1);
    await expect(sentRecord(owner, confirmed.sent)).toBeFocused();
    await expect(secondOpener).toHaveAttribute("aria-expanded", "false");
    await expect(remaining(owner)).toHaveText(`Remaining questions: ${left - 2}`);

    await onlyTopicIdIn(privatePanel(owner), fixture.unique, fixture.topic);
    await onlyTopicIdInPage(owner, fixture.unique, fixture.topic);
    scanFindsAnIdentifier(fixture.unique, fixture.topic);
  } finally {
    await fixture.close();
  }
});

test("the recipient answers on the overview by the conventions and the draft survives an area move", async ({ browser }) => {
  test.setTimeout(240_000);
  const fixture = await open(browser, "answer");
  try {
    const owner = await fixture.member(OWNER, ownerPassword!);
    await openSession(owner);
    await ask<Session>(owner, `Which pilot evidence is still missing ${fixture.unique}?`);
    const question = `Which pilot evidence should the expert review ${fixture.unique}?`;
    await composeExpertRequest(owner, 1, OBSERVER, question, `The rollout depends on an expert reading ${fixture.unique}`);
    const { sent } = await sendExpertRequest<CreateRequest, ExpertRequest>(owner);

    // The recipient's overview: the request with its two actions, and the attention link that names its record.
    const observer = await fixture.member(OBSERVER, observerPassword!);
    const record = incomingRecord(observer, sent);
    await expect(record).toHaveCount(1);
    await expect(incomingState(observer, sent)).toHaveText("Pending — no response recorded yet.");
    const answerToggle = record.getByRole("button", { name: "Answer", exact: true });
    const declineToggle = record.getByRole("button", { name: "Cannot answer", exact: true });
    await expect(answerToggle).toHaveAttribute("aria-expanded", "false");
    await expect(answerForm(observer)).toHaveCount(0);
    await expectExperienceFloor(incoming(observer), { present: [answerToggle, declineToggle] });
    const anchor = recordAnchor("incoming-request", sent.request_id);
    const openRequest = attention(observer).getByRole("link", { name: "Open the request", exact: true });
    await expect(openRequest).toHaveAttribute("href", `#${anchor}`);
    await expect(incoming(observer).locator(`#${anchor}`)).toHaveText(`Question: ${question}`);
    await onlyTopicIdInAttention(observer, fixture.unique, fixture.topic);

    // An empty answer is refused at its preview: the count, the field's own sentence after its help, the focus; nothing is sent.
    const answers = countPosts(observer, "answer_expert_request");
    const form = await openExpertAnswer(observer, sent);
    const box = form.getByRole("textbox", { name: "Your answer", exact: true });
    await expect(box).toHaveAccessibleDescription(answerHelp(OWNER));
    await previewExpertAnswer(observer);
    await expect(form.getByRole("alert")).toHaveText(oneField);
    await expect(box).toHaveAttribute("aria-invalid", "true");
    await expect(box).toHaveAccessibleDescription(`${answerHelp(OWNER)} Write your answer before you preview it.`);
    await expect(box).toBeFocused();
    await expect(answerPreview(observer)).toHaveCount(0);
    expect(answers()).toBe(0);
    await expectExperienceFloor(incoming(observer), { present: [answerToggle, answerRegion(observer, sent), box] });

    // The draft stays through an area move, and through opening the request's other form (only one is open at a time).
    const answer = `The pilot log is the evidence to read ${fixture.unique}`;
    await box.fill(answer);
    await goToArea(observer, "evidence");
    await goToArea(observer, "overview");
    await expect(answerToggle).toHaveAttribute("aria-expanded", "true");
    await expect(answerRegion(observer, sent)).toBeVisible();
    await expect(box).toHaveValue(answer);
    const decline = await openExpertDecline(observer, sent);
    await expect(decline).toBeVisible();
    await expect(answerForm(observer)).toHaveCount(0);
    await expect(answerToggle).toHaveAttribute("aria-expanded", "false");
    await expect(declineToggle).toHaveAttribute("aria-expanded", "true");
    await expect(expertDeclineForm(observer).getByRole("textbox", { name: `Note for ${OWNER} (optional)`, exact: true })).toHaveAccessibleDescription(`${OWNER} will see that you could not answer, and your note if you write one.`);
    await expectExperienceFloor(incoming(observer), { present: [declineToggle, declineRegion(observer, sent), expertDeclineForm(observer).getByRole("textbox", { name: `Note for ${OWNER} (optional)`, exact: true }), expertDeclineForm(observer).getByRole("button", { name: "Confirm cannot answer", exact: true })] });
    await openExpertAnswer(observer, sent);
    await expect(expertDeclineForm(observer)).toHaveCount(0);
    await expect(box).toHaveValue(answer);

    // The preview's five lines; the response of the send is lost, and the same command confirms it.
    await previewExpertAnswer(observer);
    const previewLines = [
      `To: ${OWNER}`, `Question: ${question}`, `Answer: ${answer}`, `Visible to: you and ${OWNER} only`,
      `Not shared with other members. You can withdraw it later, but ${OWNER} may already have read it.`,
    ];
    await expect(answerPreview(observer).getByRole("heading", { name: "Answer preview", exact: true })).toBeVisible();
    await expect(answerPreview(observer).locator("p")).toHaveText(previewLines);
    const sendAnswer = answerPreview(observer).getByRole("button", { name: "Send answer", exact: true });
    await expectExperienceFloor(incoming(observer), { present: [answerToggle, answerRegion(observer, sent), sendAnswer] });
    const lost = await loseNextResponse(observer, "answer_expert_request");
    await pressSendAnswer(observer);
    await expect(answerRegion(observer, sent).getByRole("alert")).toHaveText(formUnknown);
    await expect(answerPreview(observer).locator("p")).toHaveText(previewLines);
    expect(answers()).toBe(1);
    const lostBody = JSON.parse(lost().body) as { request: AnswerCommand };
    await expectExperienceFloor(incoming(observer), { present: [answerToggle, answerRegion(observer, sent), sendAnswer] });
    const { payload, result } = await sendExpertAnswer<AnswerCommand, Incoming>(observer);
    expect(answers()).toBe(2);
    expect(payload).toEqual(lostBody.request);
    expect(payload).toMatchObject({ topic_id: fixture.topic, request_id: sent.request_id, answer });
    expect(result.response).toMatchObject({ state: "answered", answer });
    await expect(incoming(observer).getByRole("status")).toHaveText(`Answer sent to ${OWNER}.`);
    await expect(incomingState(observer, sent)).toHaveText(`Answered — ${OWNER} can see your answer.`);
    await expect(incomingState(observer, sent)).toBeFocused();
    await expect(answerToggle).toHaveCount(0);

    // The requester sees one answer, attributed; the attention link opens the closed panel on that request.
    const ownerItem = sentItem(owner, question);
    await expect(ownerItem.getByText(`Answered by ${OBSERVER}.`, { exact: true })).toBeVisible();
    await expect(ownerItem.getByText(`Answer: ${answer}`, { exact: true })).toHaveCount(1);
    await expect(sentAnswerLabel(owner, sent)).toHaveText(`Expert answer by ${OBSERVER} · not your understanding check`);
    const openYours = attention(owner).getByRole("link", { name: "Open your request", exact: true });
    await expect(openYours).toHaveAttribute("href", `#${recordAnchor("sent-request", sent.request_id)}`);
    const toggle = privatePanelToggle(owner);
    await toggle.click();
    await expect(toggle).toHaveAttribute("aria-expanded", "false");
    await expect(sentRecord(owner, sent)).toBeHidden();
    await openYours.click();
    await expect(toggle).toHaveAttribute("aria-expanded", "true");
    await expect(sentRecord(owner, sent)).toBeVisible();
    await expect(sentRecord(owner, sent)).toBeFocused();

    await onlyTopicIdIn(incoming(observer), fixture.unique, fixture.topic);
    await onlyTopicIdIn(privatePanel(owner), fixture.unique, fixture.topic);
    await onlyTopicIdInAttention(owner, fixture.unique, fixture.topic);
    await onlyTopicIdInPage(owner, fixture.unique, fixture.topic);
    await onlyTopicIdInPage(observer, fixture.unique, fixture.topic);
    scanFindsAnIdentifier(fixture.unique, fixture.topic);
  } finally {
    await fixture.close();
  }
});

test("breadth and depth and key question review report every problem and land on the new record", async ({ browser }) => {
  test.setTimeout(240_000);
  const fixture = await open(browser, "checks");
  try {
    const owner = await fixture.member(OWNER, ownerPassword!);
    await openSession(owner);
    const before = await remainingCount(owner);
    const checks = countPosts(owner, "check_topic_breadth_depth");

    // Two unnamed areas: both problems at once, the focus on the first; nothing is sent.
    const form = await openCheckForm(owner);
    const opener = checkOpener(owner);
    await form.getByRole("button", { name: "Add area", exact: true }).click();
    await form.getByRole("button", { name: "Add area", exact: true }).click();
    const area1 = form.getByRole("textbox", { name: "Area 1", exact: true });
    const area2 = form.getByRole("textbox", { name: "Area 2", exact: true });
    await pressRunCheck(owner);
    await expect(form.getByRole("alert")).toHaveText(fields(2));
    await expect(area1).toHaveAttribute("aria-invalid", "true");
    await expect(area1).toHaveAccessibleDescription("Name area 1 or remove it.");
    await expect(area2).toHaveAttribute("aria-invalid", "true");
    await expect(area2).toHaveAccessibleDescription("Name area 2 or remove it.");
    await expect(area1).toBeFocused();
    expect(checks()).toBe(0);
    await expectExperienceFloor(privatePanel(owner), { present: [opener, checkRegion(owner), area1, area2] });

    // The same name twice: the later area has the problem.
    const pilot = `Pilot scope ${fixture.unique}`;
    const rollout = `Rollout timeline ${fixture.unique}`;
    await area1.fill(pilot);
    await area2.fill(pilot);
    await pressRunCheck(owner);
    await expect(form.getByRole("alert")).toHaveText(oneField);
    await expect(area2).toHaveAttribute("aria-invalid", "true");
    await expect(area2).toHaveAccessibleDescription("Area names must be different.");
    await expect(area1).not.toHaveAttribute("aria-invalid", "true");
    await expect(area2).toBeFocused();
    expect(checks()).toBe(0);
    await expectExperienceFloor(privatePanel(owner), { present: [opener, checkRegion(owner), area1, area2] });

    // Corrected, the response is lost: the form stays open with its areas, also across an area move.
    await area2.fill(rollout);
    const lost = await loseNextResponse(owner, "check_topic_breadth_depth");
    await pressRunCheck(owner);
    await expect(form.getByRole("alert")).toHaveText(formUnknown);
    expect(checks()).toBe(1);
    const lostBody = JSON.parse(lost().body) as CheckPayload;
    const lostSession = answeredSession<CheckSession>(decodeJobFrames(lost().bytes));
    await expectExperienceFloor(privatePanel(owner), { present: [opener, checkRegion(owner), area1, area2] });
    await goToArea(owner, "decision");
    await goToArea(owner, "overview");
    await expect(privatePanelToggle(owner)).toHaveAttribute("aria-expanded", "true");
    await expect(opener).toHaveAttribute("aria-expanded", "true");
    await expect(area1).toHaveValue(pilot);
    await expect(area2).toHaveValue(rollout);
    await expect(form.getByRole("alert")).toHaveText(formUnknown);

    // A changed area is not sent; put back, the same command confirms the one check and spends one question.
    await area2.fill(`${rollout} (changed)`);
    await pressRunCheck(owner);
    await expect(form.getByRole("alert")).toHaveText(formUnconfirmedEdited);
    expect(checks()).toBe(1);
    await area2.fill(rollout);
    const { payload, response } = await runBreadthDepthCheck<CheckPayload, CheckSession>(owner);
    expect(checks()).toBe(2);
    expect(payload).toEqual(lostBody);
    expect(payload.request.areas).toEqual([{ label: pilot, importance: "normal" }, { label: rollout, importance: "normal" }]);
    expect(response.breadth_depth_checks).toHaveLength(1);
    expect(response.breadth_depth_checks![0].check_id).toBe(lostSession.breadth_depth_checks!.at(-1)!.check_id);
    expect(response.remaining).toBe(before - 1);
    const check = response.breadth_depth_checks![0];
    await expect(checkHeading(owner, 1)).toBeFocused();
    await expect(checkHeading(owner, 1)).toHaveAttribute("id", recordAnchor("breadth-depth-check", check.check_id));
    await expect(opener).toHaveAttribute("aria-expanded", "false");
    await expect(checkForm(owner)).toHaveCount(0);
    await expect(privatePanel(owner).locator("#breadth-depth-outcome")).toHaveText("Breadth and depth check 1 is ready. Only you can see it.");
    await expect(privatePanel(owner).locator("#breadth-depth-outcome")).toHaveAttribute("role", "status");
    await expect(remaining(owner)).toHaveText(`Remaining questions: ${before - 1}`);

    // The review: nothing included is refused on the first proposal's group; two emptied questions are refused each on its own field.
    const block = proposalsOf(owner, 1);
    const review = await openReview(block, "Review proposed questions");
    const reviewOpener = block.getByRole("button", { name: "Review proposed questions", exact: true });
    const adoptions = countPosts(owner, "adopt_key_questions");
    const include1 = review.getByRole("checkbox", { name: "Include question 1", exact: true });
    const include2 = review.getByRole("checkbox", { name: "Include question 2", exact: true });
    const proposal1 = review.getByRole("group", { name: "Proposed question 1", exact: true });
    await include1.uncheck();
    await include2.uncheck();
    await pressAdoptKeyQuestions(review);
    await expect(review.getByRole("alert")).toHaveText(oneField);
    await expect(proposal1).toHaveAttribute("aria-invalid", "true");
    await expect(proposal1).toHaveAccessibleDescription("Include at least one question, or cancel.");
    await expect(include1).toBeFocused();
    expect(adoptions()).toBe(0);
    await expectExperienceFloor(privatePanel(owner), { present: [reviewOpener, reviewRegion(block), include1, include2] });
    await include1.check();
    await include2.check();
    const question1 = review.getByRole("textbox", { name: "Question 1", exact: true });
    const question2 = review.getByRole("textbox", { name: "Question 2", exact: true });
    await question1.fill("");
    await question2.fill("");
    await pressAdoptKeyQuestions(review);
    await expect(review.getByRole("alert")).toHaveText(fields(2));
    await expect(question1).toHaveAttribute("aria-invalid", "true");
    await expect(question1).toHaveAccessibleDescription("Write question 1 or leave it out.");
    await expect(question2).toHaveAttribute("aria-invalid", "true");
    await expect(question2).toHaveAccessibleDescription("Write question 2 or leave it out.");
    await expect(proposal1).not.toHaveAttribute("aria-invalid", "true");
    await expect(question1).toBeFocused();
    expect(adoptions()).toBe(0);
    await expectExperienceFloor(privatePanel(owner), { present: [reviewOpener, reviewRegion(block), question1, question2] });

    // Corrected, the review adds both questions: it closes, its opener reads `Review again`, and the focus lands on the added line.
    const ownerQuestion = `Owner question ${fixture.unique}`;
    const recordQuestion = check.proposals!.questions[1].question;
    await question1.fill(ownerQuestion);
    await question2.fill(recordQuestion);
    const adoption = await adoptKeyQuestions<AdoptPayload, CheckSession>(owner, review);
    expect(adoptions()).toBe(1);
    expect(adoption.payload.request.check_id).toBe(check.check_id);
    expect(adoption.payload.request.questions).toEqual([{ proposal: 1, question: ownerQuestion }, { proposal: 2, question: recordQuestion }]);
    expect(adoption.response.remaining).toBe(before - 1);
    const v = adoption.response.breadth_depth_checks![0].proposals!.adopted_for_topic_version!;
    expect(v).toEqual(expect.any(Number));
    await expect(block.getByRole("status")).toHaveText(`Added 2 question(s) to your understanding check for Topic v${v}.`);
    const added = privatePanel(owner).locator(`#${recordAnchor("key-question-adopted", check.check_id)}`);
    await expect(added).toHaveText(`Added to your understanding check for Topic v${v}.`);
    await expect(added).toBeFocused();
    await expect(reviewForm(block)).toHaveCount(0);
    await expect(block.getByRole("button", { name: "Review again", exact: true })).toHaveAttribute("aria-expanded", "false");
    await expect(remaining(owner)).toHaveText(`Remaining questions: ${before - 1}`);

    await onlyTopicIdIn(privatePanel(owner), fixture.unique, fixture.topic);
    await onlyTopicIdInPage(owner, fixture.unique, fixture.topic);
    scanFindsAnIdentifier(fixture.unique, fixture.topic);
  } finally {
    await fixture.close();
  }
});

test("a wording suggestion's unknown outcome survives an area move and is confirmed once", async ({ browser }) => {
  test.setTimeout(240_000);
  const fixture = await setupDecisionTopic(browser, "expert-checks-wording", () => {});
  try {
    const flow = await agreeOnWording(fixture, "Agree");
    const [owner] = fixture.pages;
    await openSession(owner);
    const before = await remainingCount(owner);
    const region = wordingClarification(owner);
    await expect(wordingRequest(owner)).not.toHaveAttribute("aria-disabled", "true");
    await expect(wordingRecover(owner)).toHaveCount(0);
    const suggestions = countPosts(owner, "suggest_wording_clarification");

    // The response is lost: the line says the outcome is unknown, asking again is held and the recovery is offered.
    const lost = await loseNextResponse(owner, "suggest_wording_clarification");
    await pressSuggestWording(owner);
    await expect(wordingError(owner)).toHaveText(wordingUnknown);
    await expect(wordingError(owner)).toHaveAttribute("role", "alert");
    await expect(wordingRequest(owner)).toHaveAttribute("aria-disabled", "true");
    await expect(wordingRequest(owner)).toHaveAccessibleDescription(wordingRecoverReason);
    await expect(wordingRecover(owner)).toHaveText("Request again to confirm");
    await expect(wordingRecover(owner)).toHaveAccessibleDescription(wordingRecoverReason);
    expect(suggestions()).toBe(1);
    const lostBody = JSON.parse(lost().body);
    const lostSession = answeredSession<{ remaining: number }>(decodeJobFrames(lost().bytes));
    await expectExperienceFloor(region, { present: [wordingRequest(owner), wordingRecover(owner)] });

    // The state is the topic frame's: it is the same after the evidence and claims area and back.
    await goToArea(owner, "evidence");
    await goToArea(owner, "decision");
    await expect(privatePanelToggle(owner)).toHaveAttribute("aria-expanded", "true");
    await expect(wordingError(owner)).toHaveText(wordingUnknown);
    await expect(wordingRequest(owner)).toHaveAttribute("aria-disabled", "true");
    await expect(wordingRecover(owner)).toBeVisible();
    await expectExperienceFloor(region, { present: [wordingRequest(owner), wordingRecover(owner)] });

    // The recovery sends the lost request again: one suggestion, one question, the focus on its heading.
    const recovered = await recoverWordingSuggestion(owner);
    await wordingSession(owner, recovered.response);
    expect(suggestions()).toBe(2);
    expect(recovered.payload).toEqual(lostBody);
    expect(recovered.payload.request).toMatchObject({ topic_version: flow.topicVersion, wording_version: 1 });
    // The confirmed session, read whole: the same command sent again directly replays it (no stage, so no second question).
    const replayed = await jobDirectly(owner, recovered.request, recovered.payload);
    expect(replayed.filter(frame => frame.frame === "Progress"), JSON.stringify(replayed)).toHaveLength(0);
    const body = answeredSession<{ remaining: number; wording_clarifications: unknown[] }>(replayed);
    expect(body.wording_clarifications).toHaveLength(1);
    expect(body.remaining).toBe(lostSession.remaining);
    expect(body.remaining).toBe(before - 1);
    await expect(owner.locator("#wording-clarification-ready")).toHaveText("AI suggestion 1 is ready. Only you can see it.");
    await expect(owner.locator("#wording-clarification-ready")).toHaveAttribute("role", "status");
    await expect(owner.locator("#wording-clarification-1-heading")).toBeFocused();
    await expect(region.locator("#wording-clarifications > li")).toHaveCount(1);
    await expect(wordingError(owner)).toHaveCount(0);
    await expect(wordingRecover(owner)).toHaveCount(0);
    await expect(wordingRequest(owner)).not.toHaveAttribute("aria-disabled", "true");
    await expect(remaining(owner)).toHaveText(`Remaining questions: ${before - 1}`);
    await expectExperienceFloor(region, { present: [wordingRequest(owner), region.getByRole("button", { name: "Use suggestion 1 in the refinement editor", exact: true })] });

    await onlyTopicIdIn(region, fixture.unique, fixture.topic);
    await onlyTopicIdIn(privatePanel(owner), fixture.unique, fixture.topic);
    await onlyTopicIdInPage(owner, fixture.unique, fixture.topic);
    scanFindsAnIdentifier(fixture.unique, fixture.topic);
  } finally {
    await fixture.close();
  }
});
