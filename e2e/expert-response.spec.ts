import { execFileSync } from "node:child_process";
import { mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { randomUUID } from "node:crypto";
import { expect, test } from "@playwright/test";
import type { Browser, Page, Request, Response } from "@playwright/test";
import { ready } from "./support";

const cli = process.env.IDEAPOT_CLI;
const handles = ["tracer_owner", "tracer_observer", "tracer_consultant"];
const passwords = [process.env.TRACER_OWNER_PASSWORD, process.env.TRACER_OBSERVER_PASSWORD, process.env.TRACER_CONSULTANT_PASSWORD];
const questionLimit = Number(process.env.IDEAPOT_QUESTION_LIMIT ?? "10");
if (!cli || passwords.some(value => !value)) throw new Error("Set IDEAPOT_CLI and all three TRACER account passwords");
if (!Number.isSafeInteger(questionLimit) || questionLimit < 6) throw new Error("Expert response scenarios require IDEAPOT_QUESTION_LIMIT >= 6");

type Notification = { schema_version: number; kind: string; topic_id: string | null; cursor: string };
type Session = { session_id: string; remaining: number; turns: { turn_id: string; question: string }[] };
type ResponseState = "answered" | "declined" | "answer_withdrawn" | "request_withdrawn";
type ExpertResponse = { state: ResponseState; answer?: string; note?: string; responded_at_micros?: number; context_topic_version?: number; available: boolean };
type ExpertRequest = { request_id: string; session_id: string; topic_id: string; recipient_id: string; source_turn_id: string; question: string; reason: string; context_topic_version: number; status: "pending" | "unresolved"; remaining: number; recipient_handle?: string; recipient_can_see: boolean; sent_at_micros?: number; response?: ExpertResponse };
type Incoming = { request_id: string; requester: string; question: string; reason: string; context_topic_version: number; sent_at_micros: number; response?: ExpertResponse };
type AnswerCandidate = { request_id: string; source: "answer_to_you" | "your_answer"; author: string; requester: string; question: string; answer: string; context_topic_version: number; changed_context: ("claim" | "invariant" | "material")[] };
type FindBody = { topic_id: string; question: string; recipient_id?: string | null };
type AnswerCommand = { topic_id: string; request_id: string; command_id: string; answer: string };
declare global {
  interface Window {
    responseProbeEvents: { id: string; event: string; notification: Notification }[];
    responseProbeAbort?: AbortController;
  }
}

const commandId = expect.stringMatching(/^[0-9a-f-]{36}$/);
const notificationKeys = ["cursor", "kind", "schema_version", "topic_id"];
const incomingKeys = ["context_topic_version", "question", "reason", "request_id", "requester", "response", "sent_at_micros"];
const answeredKeys = ["answer", "available", "context_topic_version", "responded_at_micros", "state"];
const candidateKeys = ["answer", "author", "changed_context", "context_topic_version", "question", "request_id", "requester", "source"];
const answeredAt = /^Answered at topic version \d+ · .+ UTC$/;
const notUnderstanding = "An expert's answer is their own contribution — it is not your understanding check";
const unavailable = "This answer is no longer available";
const privatePanel = (page: Page) => page.getByRole("region", { name: "Private AI facilitation", exact: true });
const askButton = (page: Page) => privatePanel(page).getByRole("button", { name: "Ask privately", exact: true });
const questionInput = (page: Page) => privatePanel(page).getByRole("textbox", { name: "Question", exact: true });
const remaining = (page: Page) => privatePanel(page).getByText(/^Remaining questions: \d+$/);
const composer = (page: Page) => page.locator('[data-component="expert-request-composer"]');
const requestPreview = (page: Page) => page.locator('[data-component="expert-request-preview"]');
const sentList = (page: Page) => page.locator('[data-component="sent-expert-requests"]');
const sentItem = (page: Page, question: string) => sentList(page).getByRole("listitem").filter({ hasText: `Question: ${question}` });
const incoming = (page: Page) => page.locator('[data-component="incoming-expert-requests"]');
const incomingItem = (page: Page, question: string) => incoming(page).getByRole("listitem").filter({ hasText: `Question: ${question}` });
const incomingState = (page: Page, request: ExpertRequest) => incoming(page).locator(`#incoming-expert-state-${request.request_id}`);
const answerForm = (page: Page) => incoming(page).getByRole("form", { name: "Expert answer", exact: true });
const declineForm = (page: Page) => incoming(page).getByRole("form", { name: "Cannot answer", exact: true });
const answerPreview = (page: Page) => page.locator('[data-component="expert-answer-preview"]');
const expertReuse = (page: Page) => privatePanel(page).getByRole("region", { name: "Earlier expert answers you can see", exact: true });
const reusedExpert = (page: Page, author: string) => privatePanel(page).getByRole("region", { name: `Expert answer by ${author} · not your understanding check`, exact: true });
const opener = (page: Page, index: number) => privatePanel(page).getByRole("button", { name: `Ask an expert about Q&A ${index}`, exact: true });

test("an expert answer sent after its preview reaches only the requester, attributed and never as anyone's understanding", async ({ browser }) => {
  test.setTimeout(180_000);
  const fixture = await setup(browser);
  try {
    const [owner, observer, consultant] = fixture.pages;
    await probe(owner);
    await probe(consultant);
    for (const page of [owner, consultant]) {
      await expect.poll(async () => (await events(page)).length).toBe(1);
      expect((await events(page))[0].notification).toMatchObject({ kind: "resync", topic_id: null });
    }
    await openSession(owner);
    const { session } = await ask(owner, `Private pilot question ${fixture.unique}`);
    const question = `Q-${fixture.unique}`;
    const reason = `Reason-${fixture.unique}`;
    const answer = `A-${fixture.unique}`;
    const sent = await sendRequest(owner, handles[1], question, reason);
    const left = questionLimit - 2;
    await expect(remaining(owner)).toHaveText(`Remaining questions: ${left}`);
    const ownerItem = sentItem(owner, question);
    await expect(ownerItem.getByText(`Pending — ${handles[1]} can see this request. No response yet.`, { exact: true })).toBeVisible();
    const expertBefore = (await kinds(owner)).filter(kind => kind === "expert_request").length;

    // The open request arrives live with exactly two actions; no form exists before a press.
    const item = incomingItem(observer, question);
    await expect(item).toHaveCount(1);
    await expect(incomingState(observer, sent)).toHaveText("Pending — no response recorded yet.");
    const answerButton = item.getByRole("button", { name: "Answer", exact: true });
    const declineButton = item.getByRole("button", { name: "Cannot answer", exact: true });
    await expect(answerButton).toHaveAccessibleDescription(`Question: ${question}`);
    await expect(declineButton).toHaveAccessibleDescription(`Question: ${question}`);
    await expect(answerForm(observer)).toHaveCount(0);
    await expect(declineForm(observer)).toHaveCount(0);
    await expect(incoming(observer).getByRole("status")).toHaveCount(0);
    await expect(incoming(observer).getByRole("alert")).toHaveCount(0);

    await answerButton.click();
    const form = answerForm(observer);
    await expect(form.getByText(`Only ${handles[0]} will see your answer. It stays your own contribution and does not record anyone's understanding, stance or agreement.`, { exact: true })).toBeVisible();
    // An empty answer is rejected in the browser without any write.
    const writes = observeWrites(observer);
    await form.getByRole("button", { name: "Preview answer", exact: true }).click();
    await expect(incoming(observer).getByRole("alert")).toHaveText("Write your answer before you preview it.");
    await expect(answerPreview(observer)).toHaveCount(0);
    expect(writes.requests).toEqual([]);

    const box = form.getByRole("textbox", { name: "Your answer", exact: true });
    await box.fill(answer);
    await form.getByRole("button", { name: "Preview answer", exact: true }).click();
    await expect(incoming(observer).getByRole("alert")).toHaveCount(0);
    const previewLines = [
      `To: ${handles[0]}`,
      `Question: ${question}`,
      `Answer: ${answer}`,
      `Visible to: you and ${handles[0]} only`,
      `Not shared with other members. You can withdraw it later, but ${handles[0]} may already have read it.`,
    ];
    await expect(answerPreview(observer).getByRole("heading", { name: "Answer preview", exact: true })).toBeVisible();
    await expect(answerPreview(observer).locator("p")).toHaveText(previewLines);
    await answerPreview(observer).getByRole("button", { name: "Edit answer", exact: true }).click();
    await expect(answerPreview(observer)).toHaveCount(0);
    await expect(box).toHaveValue(answer);
    await form.getByRole("button", { name: "Preview answer", exact: true }).click();
    await expect(answerPreview(observer).locator("p")).toHaveText(previewLines);
    expect(writes.requests).toEqual([]);
    writes.stop();

    // The requester's page stays open: the answer must arrive without a reload.
    const delivered = sentRead(owner, session.session_id, items => items.some(entry => entry.request_id === sent.request_id && entry.response?.state === "answered"));
    const { payload, result } = await sendAnswer(observer);
    expect(payload).toEqual({ topic_id: fixture.topic, request_id: sent.request_id, command_id: commandId, answer });
    expect(Object.keys(result).sort()).toEqual(incomingKeys);
    expect(result.response?.state).toBe("answered");
    expect(Object.keys(result.response!).sort()).toEqual(answeredKeys);
    expect(result.response).toEqual({ state: "answered", answer, available: true, context_topic_version: expect.any(Number), responded_at_micros: expect.any(Number) });
    for (const secret of [session.session_id, sent.source_turn_id]) expect(JSON.stringify(result)).not.toContain(secret);
    await expect(incoming(observer).getByRole("status")).toHaveText(`Answer sent to ${handles[0]}.`);
    await expect(incomingState(observer, sent)).toHaveText(`Answered — ${handles[0]} can see your answer.`);
    await expect(item.getByText(`Your answer: ${answer}`, { exact: true })).toBeVisible();
    await expect(item.getByText(answeredAt)).toBeVisible();
    await expect(item.getByRole("button", { name: "Withdraw answer", exact: true })).toBeVisible();
    await expect(answerButton).toHaveCount(0);
    await expect(declineButton).toHaveCount(0);
    await expect(answerForm(observer)).toHaveCount(0);

    await expect.poll(async () => (await kinds(owner)).filter(kind => kind === "expert_request").length).toBeGreaterThan(expertBefore);
    for (const entry of (await events(owner)).filter(value => value.notification.kind === "expert_request")) {
      expect(entry.notification.topic_id).toBe(fixture.topic);
      expect(Object.keys(entry.notification).sort()).toEqual(notificationKeys);
      expect(entry.id).toBe(entry.notification.cursor);
    }
    const read = await delivered;
    const ownView = read.items.find(entry => entry.request_id === sent.request_id)!;
    expect(Object.keys(ownView.response!).sort()).toEqual(answeredKeys);
    expect(ownView.response).toEqual({ state: "answered", answer, available: true, context_topic_version: result.response!.context_topic_version, responded_at_micros: result.response!.responded_at_micros });
    await expect(ownerItem.getByText(`Answered by ${handles[1]}.`, { exact: true })).toBeVisible();
    await expect(ownerItem.locator(`#sent-expert-answer-label-${sent.request_id}`)).toHaveText(`Expert answer by ${handles[1]} · not your understanding check`);
    await expect(ownerItem.getByText(`Answer: ${answer}`, { exact: true })).toBeVisible();
    await expect(ownerItem.getByText(answeredAt)).toBeVisible();
    await expect(ownerItem.getByText(/^Pending — /)).toHaveCount(0);
    await expect(ownerItem.getByRole("button", { name: "Withdraw request", exact: true })).toHaveCount(0);
    await expect(remaining(owner)).toHaveText(`Remaining questions: ${left}`);
    for (const page of [owner, observer]) await noUnderstanding(page);

    // Fence: a later public material notification proves the answer was already
    // judged for the other related member.
    const fenceTitle = `Fence material ${fixture.unique}`;
    register(fixture.directory, fixture.topic, fenceTitle);
    for (const page of [consultant, owner]) {
      await expect.poll(async () => (await events(page)).some(entry => entry.notification.kind === "material" && entry.notification.topic_id === fixture.topic)).toBe(true);
    }
    expect(await kinds(consultant)).not.toContain("expert_request");
    expect(await kinds(consultant)).not.toContain("ai_session");
    await expect(consultant.getByRole("heading", { name: fenceTitle, exact: true })).toBeVisible();
    await expect(incoming(consultant)).toHaveCount(0);
    const secrets = [question, reason, answer, sent.request_id, session.session_id];
    await noLeaks(consultant, secrets);
    const unrelatedRead = incomingRead(consultant, fixture.topic, () => true);
    await consultant.reload(); await ready(consultant);
    expect((await unrelatedRead).items).toEqual([]);
    await expect(incoming(consultant)).toHaveCount(0);
    // The other member's own lookup of the same question finds nothing.
    await openSession(consultant);
    expect(await findExpert(consultant, question)).toEqual([]);
    // The consultant typed the question into their own composer to look it up; clear it so the scan covers only what the server rendered.
    await questionInput(consultant).fill("");
    await noLeaks(consultant, secrets);
    await expect(remaining(owner)).toHaveText(`Remaining questions: ${left}`);
  } finally { await fixture.close(); }
});

test("earlier expert answers are offered only between the two parties, with attribution and context-change reasons", async ({ browser }) => {
  test.setTimeout(180_000);
  const fixture = await setup(browser);
  try {
    const [owner, observer] = fixture.pages;
    await openSession(owner);
    await ask(owner, `Private reuse question ${fixture.unique}`);
    const question = `Q-${fixture.unique}`;
    const answer = `A-${fixture.unique}`;
    const sent = await sendRequest(owner, handles[1], question, `Reason-${fixture.unique}`);
    await answerRequest(observer, sent, answer);
    await expect(sentItem(owner, question).getByText(`Answer: ${answer}`, { exact: true })).toBeVisible();
    const left = questionLimit - 2;
    await expect(remaining(owner)).toHaveText(`Remaining questions: ${left}`);

    // S-03: the same question differing only in case and trailing punctuation.
    const writes = observeWrites(owner);
    const variant = `q-${fixture.unique}?`;
    const found = await findExpert(owner, variant);
    expect(found).toEqual([{ request_id: sent.request_id, source: "answer_to_you", author: handles[1], requester: "You", question, answer, context_topic_version: expect.any(Number), changed_context: [] }]);
    const list = expertReuse(owner);
    await expect(list.getByRole("heading", { name: "Earlier expert answers you can see", exact: true })).toBeVisible();
    const entry = list.getByRole("listitem");
    await expect(entry.locator("#private-expert-reuse-author-0")).toHaveText(`Answered by: ${handles[1]}`);
    for (const line of ["Asked by: You", "Source: An expert answer to your request", `Question: ${question}`, `Answer: ${answer}`, `Answered at topic version ${found[0].context_topic_version}`, notUnderstanding]) {
      await expect(entry.getByText(line, { exact: true })).toBeVisible();
    }
    await expect(entry.getByText(/^Context changed since this answer/)).toHaveCount(0);
    const use = entry.getByRole("button", { name: "Use this answer", exact: true });
    await expect(use).toHaveAccessibleDescription(`Answered by: ${handles[1]}`);
    await expect(entry.getByRole("button", { name: "Ask again", exact: true })).toHaveAccessibleDescription(`Answered by: ${handles[1]}`);
    await expect(askButton(owner)).toBeEnabled();
    const reread = owner.waitForResponse(response => response.request().method() === "POST" && response.url().includes("read_expert_answer_candidate"));
    await use.click();
    const used = await reread;
    expect(used.ok()).toBe(true);
    const useBody = used.request().postDataJSON() as { topic_id: string; request_id: string; recipient_id?: string | null };
    expect(useBody).toMatchObject({ topic_id: fixture.topic, request_id: sent.request_id });
    expect(useBody.recipient_id ?? null).toBeNull();
    expect(await used.json()).toMatchObject({ request_id: sent.request_id, author: handles[1], question, answer });
    const reused = reusedExpert(owner, handles[1]);
    await expect(reused.getByRole("heading", { name: `Expert answer by ${handles[1]} · not your understanding check`, exact: true })).toBeVisible();
    await expect(reused.getByText(`Question: ${question}`, { exact: true })).toBeVisible();
    await expect(reused.getByText(`Answer: ${answer}`, { exact: true })).toBeVisible();
    await expect(questionInput(owner)).toHaveValue(variant);
    await expect(remaining(owner)).toHaveText(`Remaining questions: ${left}`);
    expect(writes.requests).toEqual([]);

    // The request composer offers only answers between the requester and the chosen member.
    const listed = owner.waitForResponse(response => response.request().method() === "POST" && response.url().includes("list_expert_candidates"));
    await opener(owner, 1).click();
    expect((await listed).ok()).toBe(true);
    const expertForm = composer(owner).getByRole("form", { name: "Expert request", exact: true });
    const toObserver = await lookup(owner, body => body.question === question && body.recipient_id === fixture.observerId, async () => {
      await expertForm.getByRole("radio", { name: handles[1], exact: true }).check();
      await expertForm.getByRole("textbox", { name: "Question for the expert", exact: true }).fill(question);
    });
    expect(toObserver).toEqual([found[0]]);
    const composerReuse = composer(owner).getByRole("region", { name: `Earlier expert answers you and ${handles[1]} can see`, exact: true });
    await expect(composerReuse.getByRole("listitem")).toHaveCount(1);
    await expect(composerReuse.locator("#composer-expert-reuse-author-0")).toHaveText(`Answered by: ${handles[1]}`);
    await expect(composerReuse.getByText(`Answer: ${answer}`, { exact: true })).toBeVisible();
    const toConsultant = await lookup(owner, body => body.question === question && body.recipient_id === fixture.consultantId, () =>
      expertForm.getByRole("radio", { name: handles[2], exact: true }).check());
    expect(toConsultant).toEqual([]);
    await expect(composer(owner).locator('[aria-labelledby="composer-expert-reuse-heading"]')).toHaveCount(0);
    await expect(composer(owner)).not.toContainText(answer);
    await expertForm.getByRole("button", { name: "Cancel", exact: true }).click();
    await expect(composer(owner)).toHaveCount(0);
    expect(writes.requests).toEqual([]);

    // The expert sees their own answer to the requester, not as someone else's contribution.
    await openSession(observer);
    const own = await findExpert(observer, question);
    expect(own).toEqual([{ request_id: sent.request_id, source: "your_answer", author: "You", requester: handles[0], question, answer, context_topic_version: found[0].context_topic_version, changed_context: [] }]);
    const ownEntry = expertReuse(observer).getByRole("listitem");
    await expect(ownEntry.getByText(`Source: Your answer to ${handles[0]}'s request`, { exact: true })).toBeVisible();
    await expect(ownEntry.locator("#private-expert-reuse-author-0")).toHaveText("Answered by: You");
    await expect(ownEntry.getByText(`Asked by: ${handles[0]}`, { exact: true })).toBeVisible();
    await expect(ownEntry.getByText(notUnderstanding, { exact: true })).toHaveCount(0);

    // A public material registered after the answer becomes a visible reason, not an exclusion.
    const title = `Context material ${fixture.unique}`;
    register(fixture.directory, fixture.topic, title);
    await expect(owner.getByRole("heading", { name: title, exact: true })).toBeVisible();
    const again = `Q-${fixture.unique}!`;
    const changed = await findExpert(owner, again);
    expect(changed).toEqual([{ ...found[0], changed_context: ["material"] }]);
    await expect(expertReuse(owner).getByText("Context changed since this answer: material", { exact: true })).toBeVisible();
    await expertReuse(owner).getByRole("button", { name: "Ask again", exact: true }).click();
    await expect(expertReuse(owner)).toHaveCount(0);
    await expect(questionInput(owner)).toHaveValue(again);
    await expect(remaining(owner)).toHaveText(`Remaining questions: ${left}`);
    expect(writes.requests).toEqual([]);
    writes.stop();
  } finally { await fixture.close(); }
});

test("declines, withdrawals and responder removal leave only states, never answer bodies", async ({ browser }) => {
  test.setTimeout(240_000);
  const fixture = await setup(browser);
  try {
    const [owner, observer] = fixture.pages;
    await openSession(owner);
    await ask(owner, `Private lifecycle question ${fixture.unique}`);
    const texts = [1, 2, 3, 4].map(index => ({
      question: `Expert question R${index} ${fixture.unique}`,
      reason: `Expert reason R${index} ${fixture.unique}`,
      answer: `Expert reply R${index} ${fixture.unique}`,
    }));
    const sent: ExpertRequest[] = [];
    for (const text of texts) sent.push(await sendRequest(owner, handles[1], text.question, text.reason));
    const left = questionLimit - 5;
    await expect(remaining(owner)).toHaveText(`Remaining questions: ${left}`);
    await expect(incoming(observer).getByRole("listitem")).toHaveCount(4);

    // R2: the requester withdraws an open request; it leaves the expert's list live.
    const r2 = sentItem(owner, texts[1].question);
    const withdrawRequest = r2.getByRole("button", { name: "Withdraw request", exact: true });
    await expect(withdrawRequest).toHaveAccessibleDescription(`Question: ${texts[1].question}`);
    await withdrawRequest.click();
    await expect(r2.getByText(`Withdraw this request? ${handles[1]} will no longer see it. The question it used is not returned.`, { exact: true })).toBeVisible();
    const [requestWithdrawal] = await Promise.all([
      owner.waitForResponse(response => response.request().method() === "POST" && response.url().includes("withdraw_expert_request")),
      r2.getByRole("button", { name: "Confirm withdrawal", exact: true }).click(),
    ]);
    expect(requestWithdrawal.ok()).toBe(true);
    expect(requestWithdrawal.request().postDataJSON()).toEqual({ session_id: sent[1].session_id, request_id: sent[1].request_id, command_id: commandId });
    expect((await requestWithdrawal.json() as ExpertRequest).response?.state).toBe("request_withdrawn");
    await expect(sentList(owner).getByRole("status")).toHaveText("Request withdrawn.");
    await expect(r2.getByText("Withdrawn — you withdrew this request. The question it used is not returned.", { exact: true })).toBeVisible();
    await expect(r2.getByRole("button")).toHaveCount(0);
    await expect(remaining(owner)).toHaveText(`Remaining questions: ${left}`);
    await expect(incoming(observer).getByRole("listitem")).toHaveCount(3);
    await expect(incomingItem(observer, texts[1].question)).toHaveCount(0);
    await noLeaks(observer, [texts[1].question, texts[1].reason]);

    // R3: only one response form is open at a time; "Cannot answer" with a note is final.
    await incomingItem(observer, texts[3].question).getByRole("button", { name: "Answer", exact: true }).click();
    await expect(answerForm(observer)).toHaveCount(1);
    const r3 = incomingItem(observer, texts[2].question);
    await r3.getByRole("button", { name: "Cannot answer", exact: true }).click();
    await expect(answerForm(observer)).toHaveCount(0);
    await expect(declineForm(observer)).toHaveCount(1);
    await expect(declineForm(observer).getByText(`${handles[0]} will see that you could not answer, and your note if you write one.`, { exact: true })).toBeVisible();
    const note = `Outside my review scope ${fixture.unique}`;
    await declineForm(observer).getByRole("textbox", { name: `Note for ${handles[0]} (optional)`, exact: true }).fill(note);
    const [declined] = await Promise.all([
      observer.waitForResponse(response => response.request().method() === "POST" && response.url().includes("decline_expert_request")),
      declineForm(observer).getByRole("button", { name: "Confirm cannot answer", exact: true }).click(),
    ]);
    expect(declined.ok()).toBe(true);
    expect(declined.request().postDataJSON()).toEqual({ request: { topic_id: fixture.topic, request_id: sent[2].request_id, command_id: commandId, note } });
    expect((await declined.json() as Incoming).response).toMatchObject({ state: "declined", note, available: true });
    await expect(incoming(observer).getByRole("status")).toHaveText(`${handles[0]} will see that you could not answer.`);
    await expect(incomingState(observer, sent[2])).toHaveText(`Not answered — you told ${handles[0]} you cannot answer.`);
    await expect(r3.getByText(`Your note: ${note}`, { exact: true })).toBeVisible();
    await expect(r3.getByRole("button")).toHaveCount(0);
    const o3 = sentItem(owner, texts[2].question);
    await expect(o3.getByText(`Not answered — ${handles[1]} could not answer this request.`, { exact: true })).toBeVisible();
    await expect(o3.getByText(`Note from ${handles[1]}: ${note}`, { exact: true })).toBeVisible();
    await expect(o3.getByRole("button")).toHaveCount(0);

    // R4: a listed candidate whose answer is then withdrawn is read again on Use and is gone.
    await answerRequest(observer, sent[3], texts[3].answer);
    const o4 = sentItem(owner, texts[3].question);
    await expect(o4.getByText(`Answer: ${texts[3].answer}`, { exact: true })).toBeVisible();
    expect(await findExpert(owner, texts[3].question)).toMatchObject([{ request_id: sent[3].request_id, answer: texts[3].answer }]);
    const staleUse = expertReuse(owner).getByRole("button", { name: "Use this answer", exact: true });
    const r4 = incomingItem(observer, texts[3].question);
    await r4.getByRole("button", { name: "Withdraw answer", exact: true }).click();
    await expect(r4.getByText(`Withdraw your answer? ${handles[0]} will no longer see it, but may already have read it.`, { exact: true })).toBeVisible();
    const [answerWithdrawal] = await Promise.all([
      observer.waitForResponse(response => response.request().method() === "POST" && response.url().includes("withdraw_expert_answer")),
      r4.getByRole("button", { name: "Confirm withdrawal", exact: true }).click(),
    ]);
    expect(answerWithdrawal.ok()).toBe(true);
    expect(answerWithdrawal.request().postDataJSON()).toEqual({ request: { topic_id: fixture.topic, request_id: sent[3].request_id, command_id: commandId } });
    const withdrawnAnswer = (await answerWithdrawal.json() as Incoming).response;
    expect(withdrawnAnswer?.state).toBe("answer_withdrawn");
    expect(withdrawnAnswer?.answer).toBeUndefined();
    await expect(incoming(observer).getByRole("status")).toHaveText("Answer withdrawn.");
    await expect(incomingState(observer, sent[3])).toHaveText(`Answer withdrawn — ${handles[0]} no longer sees it.`);
    await expect(r4).not.toContainText(texts[3].answer);
    await expect(r4.getByRole("button")).toHaveCount(0);
    await expect(o4.getByText(`Answer withdrawn by ${handles[1]}.`, { exact: true })).toBeVisible();
    await expect(o4).not.toContainText(texts[3].answer);
    const writes = observeWrites(owner);
    const reread = owner.waitForResponse(response => response.request().method() === "POST" && response.url().includes("read_expert_answer_candidate"));
    await staleUse.click();
    const used = await reread;
    expect(used.ok()).toBe(true);
    expect(await used.json()).toBeNull();
    await expect(privatePanel(owner).getByRole("status").filter({ hasText: new RegExp(`^${unavailable}$`) })).toBeVisible();
    await expect(reusedExpert(owner, handles[1])).toHaveCount(0);
    expect(await findExpert(owner, `${texts[3].question}?`)).toEqual([]);
    await noLeaks(owner, [texts[3].answer]);
    expect(writes.requests).toEqual([]);
    writes.stop();

    // R1: removing the responder hides their answer from the requester everywhere.
    await answerRequest(observer, sent[0], texts[0].answer);
    const o1 = sentItem(owner, texts[0].question);
    await expect(o1.getByText(`Answer: ${texts[0].answer}`, { exact: true })).toBeVisible();
    expect(await findExpert(owner, texts[0].question)).toMatchObject([{ request_id: sent[0].request_id, answer: texts[0].answer }]);
    fixture.membership("remove");
    await expect(observer.getByRole("heading", { name: "Topic unavailable", exact: true })).toBeVisible();
    await expect(o1.getByText("Answered — this answer is no longer available.", { exact: true })).toBeVisible();
    await expect(o1).not.toContainText(texts[0].answer);
    await expect(o1.locator(`#sent-expert-answer-label-${sent[0].request_id}`)).toHaveCount(0);
    await expect(o3).not.toContainText(note);
    expect(await findExpert(owner, `${texts[0].question}?`)).toEqual([]);
    await noLeaks(owner, [texts[0].answer, texts[3].answer, note]);
    await noLeaks(observer, texts.flatMap(text => [text.question, text.reason, text.answer]));
    await expect(remaining(owner)).toHaveText(`Remaining questions: ${left}`);
  } finally { await fixture.close(); }
});

async function setup(browser: Browser) {
  const directory = mkdtempSync(join(tmpdir(), "ideapot-expert-response-"));
  const contexts = await Promise.all(handles.map(() => browser.newContext()));
  try {
    const unique = randomUUID();
    const title = `Expert response ${unique}`;
    const related = [
      { handle: handles[1], reason: `Reviews pilot evidence ${unique}` },
      { handle: handles[2], reason: `Reviews pilot costs ${unique}` },
    ];
    const fixture = JSON.parse(readFileSync(join(__dirname, "fixtures", "tracer.json"), "utf8"));
    fixture.accounts.push({ handle: handles[2], password_env: "TRACER_CONSULTANT_PASSWORD" });
    fixture.topics = [
      { key: `expert-response-${unique}`, owner: handles[0], title, purpose: "Answer a clarification request without widening who can see it", members: handles.slice(1), related },
    ];
    fixture.data_processing.approved_topics = fixture.topics.map((topic: { key: string }) => topic.key);
    const path = join(directory, "fixture.json");
    writeFileSync(path, JSON.stringify(fixture));
    const seeded = JSON.parse(run(["seed", "--fixture", path, "--json"]));
    const topic: string | undefined = seeded.topics.find((entry: { key: string }) => entry.key === `expert-response-${unique}`)?.topic_id;
    if (!topic) throw new Error("Seed CLI omitted the expert response topic");
    const accountId = (handle: string): string => {
      const id = seeded.people.find((entry: { handle: string }) => entry.handle === handle)?.account_id;
      if (!id) throw new Error(`Seed CLI omitted ${handle}`);
      return id;
    };
    const ownerId = accountId(handles[0]);
    const pages = await Promise.all(contexts.map(context => context.newPage()));
    for (const [index, page] of pages.entries()) {
      await signIn(page, handles[index], passwords[index]!);
      await page.goto(`/topic/${topic}`); await ready(page);
    }
    const membership = (action: "remove") =>
      run(["admin", "topic-member", action, "--topic", topic, "--actor-id", ownerId, "--member-handle", handles[1]]);
    return {
      directory, unique, topic, ownerId, observerId: accountId(handles[1]), consultantId: accountId(handles[2]), pages, membership,
      close: async () => { await Promise.all(contexts.map(context => context.close())); rmSync(directory, { recursive: true, force: true }); },
    };
  } catch (error) {
    await Promise.all(contexts.map(context => context.close()));
    rmSync(directory, { recursive: true, force: true });
    throw error;
  }
}

function run(args: string[]): string {
  return execFileSync(cli!, args, { encoding: "utf8", env: process.env, stdio: ["ignore", "pipe", "pipe"] });
}

function register(directory: string, topic: string, title: string) {
  const path = join(directory, `${randomUUID()}.json`);
  writeFileSync(path, JSON.stringify({ command_id: randomUUID(), topic_id: topic, action: { RegisterMaterial: { filename: "fence.md", title, body: `# ${title}`, audience: "Topic members", original_location: null, source_revision: null, authored_at_micros: null } } }));
  return JSON.parse(run(["admin", "workbench", "--as", handles[0], "--command", path]));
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

/** The 4.5 flow from Q&A 1: choose `recipient`, preview, then send. */
async function sendRequest(page: Page, recipient: string, question: string, reason: string): Promise<ExpertRequest> {
  const listed = page.waitForResponse(response => response.request().method() === "POST" && response.url().includes("list_expert_candidates"));
  await opener(page, 1).click();
  expect((await listed).ok()).toBe(true);
  const expertForm = composer(page).getByRole("form", { name: "Expert request", exact: true });
  await expertForm.getByRole("radio", { name: recipient, exact: true }).check();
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
  expect(sent).toMatchObject({ status: "pending", recipient_handle: recipient, recipient_can_see: true, question, reason });
  expect(sent.response).toBeUndefined();
  await expect(composer(page)).toHaveCount(0);
  await expect(sentItem(page, question)).toHaveCount(1);
  return sent;
}

async function sendAnswer(page: Page): Promise<{ payload: AnswerCommand; result: Incoming }> {
  const [response] = await Promise.all([
    page.waitForResponse(response => response.request().method() === "POST" && response.url().includes("answer_expert_request")),
    answerPreview(page).getByRole("button", { name: "Send answer", exact: true }).click(),
  ]);
  expect(response.ok()).toBe(true);
  // The server-function body is the browser's own JSON encoding of the answer command.
  const body = response.request().postDataJSON() as { request: AnswerCommand };
  const payload = body.request;
  const result = await response.json() as Incoming;
  await expect(answerPreview(page)).toHaveCount(0);
  return { payload, result };
}

/** The recipient answers `request` through the form and its preview. */
async function answerRequest(page: Page, request: ExpertRequest, answer: string) {
  await incomingItem(page, request.question).getByRole("button", { name: "Answer", exact: true }).click();
  await answerForm(page).getByRole("textbox", { name: "Your answer", exact: true }).fill(answer);
  await answerForm(page).getByRole("button", { name: "Preview answer", exact: true }).click();
  await expect(answerPreview(page).getByText(`Answer: ${answer}`, { exact: true })).toBeVisible();
  const { payload, result } = await sendAnswer(page);
  expect(payload).toEqual({ topic_id: request.topic_id, request_id: request.request_id, command_id: commandId, answer });
  expect(result.response).toMatchObject({ state: "answered", answer, available: true });
  await expect(incomingState(page, request)).toHaveText(`Answered — ${handles[0]} can see your answer.`);
}

/** Runs `action` and returns the expert-answer lookup whose request body `accept`s. */
async function lookup(page: Page, accept: (body: FindBody) => boolean, action: () => Promise<unknown>): Promise<AnswerCandidate[]> {
  const pending = page.waitForResponse(response => {
    if (response.request().method() !== "POST" || !response.url().includes("find_expert_answer_candidates")) return false;
    const body = response.request().postDataJSON() as FindBody | null;
    return body !== null && accept(body);
  });
  await action();
  const response = await pending;
  expect(response.ok()).toBe(true);
  const found = await response.json() as AnswerCandidate[];
  for (const candidate of found) expect(Object.keys(candidate).sort()).toEqual(candidateKeys);
  return found;
}

/** Types `question` into the S-03 question box and waits for its expert-answer lookup and list. */
async function findExpert(page: Page, question: string): Promise<AnswerCandidate[]> {
  const found = await lookup(page, body => body.question === question && (body.recipient_id ?? null) === null, () => questionInput(page).fill(question));
  if (found.length) await expect(expertReuse(page).getByRole("listitem")).toHaveCount(found.length);
  else await expect(expertReuse(page)).toHaveCount(0);
  return found;
}

/** Waits for a settled sent-request read of `session` whose items satisfy `accept`. */
async function sentRead(page: Page, session: string, accept: (items: ExpertRequest[]) => boolean): Promise<{ items: ExpertRequest[]; text: string }> {
  const response: Response = await page.waitForResponse(async candidate => {
    if (!candidate.url().includes("read_sent_expert_requests_reflected") || !candidate.ok()) return false;
    if (candidate.request().postDataJSON()?.session_id !== session) return false;
    const body = await candidate.json().catch(() => null);
    return body?.status === "ready" && accept(body.value);
  });
  const text = await response.text();
  return { items: JSON.parse(text).value as ExpertRequest[], text };
}

/** Waits for a settled incoming read of `topic` whose items satisfy `accept`. */
async function incomingRead(page: Page, topic: string, accept: (items: Incoming[]) => boolean): Promise<{ items: Incoming[]; text: string }> {
  const response: Response = await page.waitForResponse(async candidate => {
    if (!candidate.url().includes("read_incoming_expert_requests_reflected") || !candidate.ok()) return false;
    if (candidate.request().postDataJSON()?.topic_id !== topic) return false;
    const body = await candidate.json().catch(() => null);
    return body?.status === "ready" && accept(body.value);
  });
  const text = await response.text();
  return { items: JSON.parse(text).value as Incoming[], text };
}

function observeWrites(page: Page) {
  const requests: string[] = [];
  const listener = (request: Request) => {
    if (request.method() === "POST" && /ask_topic_ai|request_expert_clarification|send_expert_request|answer_expert_request|decline_expert_request|withdraw_expert_|submit_workbench|submit_understanding|submit_agreement|save_private_insight|generate_sharing_summary|share_selected_items/.test(request.url())) requests.push(request.url());
  };
  page.on("request", listener);
  return { requests, stop: () => page.off("request", listener) };
}

/** No understanding check, stance or decision exists for this viewer. */
async function noUnderstanding(page: Page) {
  const record = page.locator('[data-component="alignment-record"]');
  await expect(record).toHaveAttribute("data-hydrated", "true");
  await expect(record.getByRole("article")).toHaveCount(0);
  await expect(page.getByText(/^Aligned at Topic/)).toHaveCount(0);
  await expect(page.getByText(/^Alignment held at Topic/)).toHaveCount(0);
  await expect(page.getByText("Current stance", { exact: true })).toHaveCount(0);
  await expect(page.getByText("No decision wording yet.", { exact: true })).toBeVisible();
}

async function noLeaks(page: Page, secrets: string[]) {
  for (const surface of [await page.content(), await page.locator("body").ariaSnapshot(), await page.title()]) {
    for (const secret of secrets) expect(surface).not.toContain(secret);
  }
}

async function events(page: Page) { return page.evaluate(() => window.responseProbeEvents); }
async function kinds(page: Page) { return (await events(page)).map(entry => entry.notification.kind); }

/** An independent notification stream that records every frame. */
async function probe(page: Page) {
  await page.evaluate(async () => {
    window.responseProbeAbort?.abort();
    const controller = new AbortController();
    window.responseProbeAbort = controller;
    window.responseProbeEvents = [];
    const response = await fetch("/api/events", { signal: controller.signal });
    if (!response.ok || !response.body) throw new Error("Notification stream unavailable");
    const reader = response.body.getReader();
    void (async () => {
      const decoder = new TextDecoder();
      let pending = "";
      try {
        while (true) {
          const { value, done } = await reader.read();
          if (done) return;
          pending += decoder.decode(value, { stream: true });
          let boundary: number;
          while ((boundary = pending.indexOf("\n\n")) >= 0) {
            const frame = pending.slice(0, boundary); pending = pending.slice(boundary + 2);
            const lines = frame.split("\n");
            const data = lines.find(line => line.startsWith("data: "))?.slice(6);
            if (!data || controller.signal.aborted) continue;
            window.responseProbeEvents.push({ id: lines.find(line => line.startsWith("id: "))?.slice(4) ?? "", event: lines.find(line => line.startsWith("event: "))?.slice(7) ?? "", notification: JSON.parse(data) });
          }
        }
      } catch (error) {
        if (!controller.signal.aborted) throw error;
      } finally { reader.releaseLock(); }
    })();
  });
}
