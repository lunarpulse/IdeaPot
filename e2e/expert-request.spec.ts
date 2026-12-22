import { mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { randomUUID } from "node:crypto";
import { expect, test } from "@playwright/test";
import type { Browser, Page, Request } from "@playwright/test";
import { answerMarker, askButton, askSession, composeExpertRequest, composer, events, expertOpener as opener, goToArea, incoming, incomingRead as readIncoming, kinds, noLeaks, notificationKeys, notShared, openSession, openTopic, privatePanel, probe, questionInput, readyOverview, register, remaining, requestPreview as preview, run, sendExpertRequest, sentItem, sentList, signIn } from "./support";

const cli = process.env.IDEAPOT_CLI;
const handles = ["tracer_owner", "tracer_observer", "tracer_consultant"];
const passwords = [process.env.TRACER_OWNER_PASSWORD, process.env.TRACER_OBSERVER_PASSWORD, process.env.TRACER_CONSULTANT_PASSWORD];
const questionLimit = Number(process.env.IDEAPOT_QUESTION_LIMIT ?? "10");
if (!cli || passwords.some(value => !value)) throw new Error("Set IDEAPOT_CLI and all three TRACER account passwords");
if (!Number.isSafeInteger(questionLimit) || questionLimit < 2) throw new Error("Expert request scenarios require IDEAPOT_QUESTION_LIMIT >= 2");

type FollowUp = { question: string; reason: string };
type Session = { session_id: string; remaining: number; turns: { turn_id: string; question: string; answer: { evidence: string[]; follow_up: FollowUp | null } }[] };
type Candidate = { member_id: string; handle: string; reason: string };
type CreateRequest = { session_id: string; command_id: string; recipient_id: string; source_turn_id: string; question: string; reason: string };
type ExpertRequest = { request_id: string; session_id: string; recipient_id: string; source_turn_id: string; question: string; reason: string; context_topic_version: number; status: "pending" | "unresolved"; blocked_by?: string; remaining: number; recipient_handle?: string; recipient_can_see: boolean; sent_at_micros?: number };
type Incoming = { request_id: string; requester: string; question: string; reason: string; context_topic_version: number; sent_at_micros: number };

const incomingKeys = ["context_topic_version", "question", "reason", "request_id", "requester", "sent_at_micros"];
const pendingVisible = `Pending — ${handles[1]} can see this request. No response yet.`;
const pendingHidden = "Pending — the recipient can no longer see this request. The question it used is not returned.";

test("a previewed expert request reaches only the chosen related member without exposing the private session", async ({ browser }) => {
  test.setTimeout(180_000);
  const fixture = await setup(browser);
  try {
    const [owner, observer, consultant] = fixture.pages;
    await probe(observer);
    await probe(consultant);
    for (const page of [observer, consultant]) {
      await expect.poll(async () => (await events(page)).length).toBe(1);
      expect((await events(page))[0].notification).toMatchObject({ kind: "resync", topic_id: null });
    }
    await openSession(owner);
    const privateQuestion = `Private pilot question ${fixture.unique}`;
    const { session } = await ask(owner, privateQuestion);
    const marker = answerMarker(session);
    const followUp = session.turns[0].answer.follow_up;
    if (!followUp) throw new Error("Deterministic model omitted its follow-up suggestion");
    await expect(incoming(observer)).toHaveCount(0);

    // The composer and preview exist only after their buttons are pressed.
    await expect(composer(owner)).toHaveCount(0);
    const listed = owner.waitForResponse(response => response.request().method() === "POST" && response.url().includes("list_expert_candidates"));
    await opener(owner, 1).click();
    const candidatesResponse = await listed;
    expect(candidatesResponse.ok()).toBe(true);
    expect(candidatesResponse.request().postDataJSON()).toEqual({ session_id: session.session_id });
    expect(await candidatesResponse.json() as Candidate[]).toEqual([{ member_id: fixture.observerId, handle: handles[1], reason: fixture.relatedReason }]);
    const draft = composer(owner);
    await expect(draft.getByRole("heading", { name: "Ask an expert", exact: true })).toBeVisible();
    await expect(draft.getByText("Choose one related member of this topic. Suggestions are the topic's related members with the reason each was added; you decide who receives the request.", { exact: true })).toBeVisible();
    const expertForm = draft.getByRole("form", { name: "Expert request", exact: true });
    await expect(expertForm.getByRole("group", { name: "Recipient", exact: true })).toBeVisible();
    await expect(expertForm.getByRole("radio")).toHaveCount(1);
    const recipient = expertForm.getByRole("radio", { name: handles[1], exact: true });
    await expect(recipient).not.toBeChecked();
    await expect(recipient).toHaveAccessibleDescription(`Related because: ${fixture.relatedReason}`);
    const questionBox = expertForm.getByRole("textbox", { name: "Question for the expert", exact: true });
    const reasonBox = expertForm.getByRole("textbox", { name: "Reason for asking", exact: true });
    await expect(questionBox).toHaveValue(followUp.question);
    await expect(reasonBox).toHaveValue(followUp.reason);
    await expect(expertForm.getByText("Prefilled from the AI's follow-up suggestion. Edit it before you preview.", { exact: true })).toBeVisible();

    // An incomplete draft is rejected in the browser without any write.
    const writes = observeWrites(owner);
    await expertForm.getByRole("button", { name: "Preview request", exact: true }).click();
    await expect(draft.getByRole("alert")).toHaveText("Not submitted: 1 field needs attention.");
    const recipientGroup = expertForm.getByRole("group", { name: "Recipient", exact: true });
    await expect(recipientGroup).toHaveAttribute("aria-invalid", "true");
    await expect(recipientGroup).toHaveAccessibleDescription("Choose a recipient");
    await expect(recipient).toBeFocused();
    await expect(questionBox).not.toHaveAttribute("aria-invalid", "true");
    await expect(reasonBox).not.toHaveAttribute("aria-invalid", "true");
    await expect(preview(owner)).toHaveCount(0);
    expect(writes.requests).toEqual([]);

    const question = `Which pilot evidence should the expert review ${fixture.unique}?`;
    const reason = `The rollout depends on an expert reading ${fixture.unique}`;
    await recipient.check();
    await questionBox.fill(question);
    await reasonBox.fill(reason);
    await expertForm.getByRole("button", { name: "Preview request", exact: true }).click();
    await expect(draft.getByRole("alert")).toHaveCount(0);
    await expect(expertForm).toHaveCount(0);
    const previewLines = [
      `Topic: ${fixture.title}`,
      `To: ${handles[1]}`,
      `Related because: ${fixture.relatedReason}`,
      `Question: ${question}`,
      `Reason: ${reason}`,
      `Visible to: you and ${handles[1]} only`,
      notShared,
      `Sending uses 1 of the ${questionLimit - 1} questions left in this private session.`,
    ];
    await expect(preview(owner).getByRole("heading", { name: "Request preview", exact: true })).toBeVisible();
    await expect(preview(owner).locator("p")).toHaveText(previewLines);
    await preview(owner).getByRole("button", { name: "Edit request", exact: true }).click();
    await expect(preview(owner)).toHaveCount(0);
    await expect(recipient).toBeChecked();
    await expect(questionBox).toHaveValue(question);
    await expect(reasonBox).toHaveValue(reason);
    await expertForm.getByRole("button", { name: "Preview request", exact: true }).click();
    await expect(preview(owner).locator("p")).toHaveText(previewLines);
    expect(writes.requests).toEqual([]);
    writes.stop();

    // The recipient's page stays open: the request must arrive without a reload.
    const delivered = incomingRead(observer, fixture.topic, items => items.length === 1);
    const { payload, sent } = await sendRequest(owner);
    expect(payload).toEqual({ session_id: session.session_id, command_id: expect.stringMatching(/^[0-9a-f-]{36}$/), recipient_id: fixture.observerId, source_turn_id: session.turns[0].turn_id, question, reason });
    expect(sent).toMatchObject({ status: "pending", recipient_id: fixture.observerId, recipient_handle: handles[1], recipient_can_see: true, question, reason, session_id: session.session_id, source_turn_id: session.turns[0].turn_id });
    expect(sent.blocked_by).toBeUndefined();
    expect(sent.sent_at_micros).toEqual(expect.any(Number));
    await expect(remaining(owner)).toHaveText(`Remaining questions: ${questionLimit - 2}`);
    await expect(sentList(owner).getByRole("heading", { name: "Expert requests you sent", exact: true })).toBeVisible();
    await expect(sentList(owner).getByRole("status")).toHaveText(`Request sent to ${handles[1]}.`);
    await expect(sentList(owner).getByRole("listitem")).toHaveCount(1);
    await expect(sentItem(owner, question).locator("p")).toHaveText([
      `To: ${handles[1]}`,
      `Question: ${question}`,
      `Reason: ${reason}`,
      `Visible to: you and ${handles[1]} only`,
      `Asked at topic version ${sent.context_topic_version}`,
      pendingVisible,
    ]);

    const received = incoming(observer);
    await expect(received.getByRole("heading", { name: "Expert requests for you", exact: true })).toBeVisible();
    await expect(received.getByText("Only you and the requester can see each request. Their private AI session is not shared with you.", { exact: true })).toBeVisible();
    await expect(received.getByRole("listitem")).toHaveCount(1);
    // The record's own lines (its answer and "cannot answer" forms are mounted hidden inside it).
    await expect(received.getByRole("listitem").locator(":scope > p")).toHaveText([
      `From: ${handles[0]}`,
      `Question: ${question}`,
      `Reason: ${reason}`,
      `Visible to: you and ${handles[0]} only`,
      new RegExp(`^Asked at topic version ${sent.context_topic_version} · sent .+ UTC$`),
      "Pending — no response recorded yet.",
    ]);
    const read = await delivered;
    expect(read.items).toEqual([{ request_id: sent.request_id, requester: handles[0], question, reason, context_topic_version: sent.context_topic_version, sent_at_micros: sent.sent_at_micros }]);
    for (const item of read.items) expect(Object.keys(item).sort()).toEqual(incomingKeys);
    const secrets = [privateQuestion, marker, followUp.question, session.session_id, session.turns[0].turn_id, payload.command_id];
    for (const secret of secrets) expect(read.text).not.toContain(secret);
    await noLeaks(observer, secrets);

    await expect.poll(async () => kinds(observer)).toContain("expert_request");
    for (const entry of (await events(observer)).filter(value => value.notification.kind === "expert_request")) {
      expect(entry.notification.topic_id).toBe(fixture.topic);
      expect(Object.keys(entry.notification).sort()).toEqual(notificationKeys);
      expect(entry.id).toBe(entry.notification.cursor);
    }

    // Fence: a later public material notification proves the request and the
    // owner's session commits were already judged for the unrelated member.
    const fenceTitle = `Fence material ${fixture.unique}`;
    register(fixture.directory, fixture.topic, fenceTitle);
    for (const page of [consultant, observer]) {
      await expect.poll(async () => (await events(page)).some(entry => entry.notification.kind === "material" && entry.notification.topic_id === fixture.topic)).toBe(true);
    }
    expect(await kinds(consultant)).not.toContain("expert_request");
    expect(await kinds(consultant)).not.toContain("ai_session");
    expect(await kinds(observer)).not.toContain("ai_session");
    // The fence material is on the evidence and claims area; the incoming requests are on the overview.
    await goToArea(consultant, "evidence");
    await expect(consultant.getByRole("heading", { name: fenceTitle, exact: true })).toBeVisible();
    await goToArea(consultant, "overview");
    await expect(incoming(consultant)).toHaveCount(0);
    await noLeaks(consultant, [question, reason, ...secrets]);
    // The unrelated member's read is the same empty answer as a recipient with nothing addressed to them.
    const unrelatedRead = incomingRead(consultant, fixture.topic, () => true);
    await consultant.reload(); await readyOverview(consultant);
    expect((await unrelatedRead).items).toEqual([]);
    await expect(incoming(consultant)).toHaveCount(0);
    await noLeaks(consultant, [question, reason, ...secrets]);

    // The same recipient sees nothing in another topic with the same composition.
    const otherRead = incomingRead(observer, fixture.other, () => true);
    await openTopic(observer, fixture.other);
    expect((await otherRead).items).toEqual([]);
    await expect(incoming(observer)).toHaveCount(0);
    await noLeaks(observer, [question, reason, ...secrets]);
  } finally { await fixture.close(); }
});

test("removing the recipient revokes the request everywhere, including Last-Event-ID replay, until they are related again", async ({ browser }) => {
  test.setTimeout(180_000);
  const fixture = await setup(browser);
  try {
    const [owner, observer] = fixture.pages;
    await openSession(owner);
    await ask(owner, `Private revocation question ${fixture.unique}`);
    await probe(observer);
    await expect.poll(async () => (await events(observer)).length).toBe(1);
    const beforeSend = (await events(observer))[0].id;

    const question = `Please check the revoked pilot evidence ${fixture.unique}`;
    const reason = `Only the related reviewer can confirm it ${fixture.unique}`;
    await compose(owner, 1, question, reason);
    const { sent } = await sendRequest(owner);
    expect(sent).toMatchObject({ status: "pending", recipient_can_see: true });
    await expect(remaining(owner)).toHaveText(`Remaining questions: ${questionLimit - 2}`);
    await expect(incoming(observer).getByRole("listitem")).toHaveCount(1);
    await expect(incoming(observer).getByText(`Question: ${question}`, { exact: true })).toBeVisible();
    await expect.poll(async () => kinds(observer)).toContain("expert_request");

    fixture.membership("remove");
    await expect(observer.getByRole("heading", { name: "Topic unavailable", exact: true })).toBeVisible();
    const item = sentItem(owner, question);
    await expect(item.locator("p")).toHaveText([
      "To: a former topic member",
      `Question: ${question}`,
      `Reason: ${reason}`,
      "Visible to: you and the recipient only",
      `Asked at topic version ${sent.context_topic_version}`,
      pendingHidden,
    ]);
    await expect(remaining(owner)).toHaveText(`Remaining questions: ${questionLimit - 2}`);
    await noLeaks(observer, [question, reason]);

    // Replay from before the send re-judges the dispatch with current facts.
    // The removal's own access recheck is the fence after the dispatch.
    await probe(observer, beforeSend);
    await expect.poll(async () => (await kinds(observer)).filter(kind => kind === "access_recheck").length).toBeGreaterThanOrEqual(2);
    const replayed = await events(observer);
    expect(replayed[0].notification).toMatchObject({ kind: "access_recheck", topic_id: null });
    expect(replayed.map(entry => entry.notification.kind)).not.toContain("expert_request");
    expect(replayed.map(entry => entry.notification.kind)).not.toContain("ai_session");

    // Admission alone does not restore relatedness.
    fixture.membership("admit");
    await expect(item.locator("p").first()).toHaveText(`To: ${handles[1]}`);
    await expect(item.locator("p").last()).toHaveText(pendingHidden);
    const readmitted = incomingRead(observer, fixture.topic, () => true);
    await openTopic(observer, fixture.topic);
    expect((await readmitted).items).toEqual([]);
    await expect(incoming(observer)).toHaveCount(0);
    await noLeaks(observer, [question, reason]);

    fixture.membership("relate", ["--reason", `Reviews pilot evidence again ${fixture.unique}`]);
    await expect(incoming(observer).getByRole("listitem")).toHaveCount(1);
    await expect(incoming(observer).getByText(`Question: ${question}`, { exact: true })).toBeVisible();
    await expect(incoming(observer).getByText(`Reason: ${reason}`, { exact: true })).toBeVisible();
    await expect(item.locator("p").last()).toHaveText(pendingVisible);
    await expect(remaining(owner)).toHaveText(`Remaining questions: ${questionLimit - 2}`);
  } finally { await fixture.close(); }
});

test("a request blocked by the question limit stays unresolved and private until an explicit send after raise and resume", async ({ browser }) => {
  test.setTimeout(240_000);
  const fixture = await setup(browser);
  try {
    const [owner, observer] = fixture.pages;
    await openSession(owner);
    let session: Session | undefined;
    for (let index = 1; index < questionLimit; index += 1) {
      session = (await ask(owner, `Private budget question ${index} ${fixture.unique}`)).session;
    }
    if (!session) throw new Error("No private question was asked");
    await expect(remaining(owner)).toHaveText("Remaining questions: 1");

    const first = { question: `First expert request ${fixture.unique}`, reason: `First reason ${fixture.unique}` };
    await compose(owner, 1, first.question, first.reason);
    await expect(preview(owner).locator("p").last()).toHaveText("Sending uses 1 of the 1 questions left in this private session.");
    expect((await sendRequest(owner)).sent).toMatchObject({ status: "pending", recipient_can_see: true });
    await expect(remaining(owner)).toHaveText("Remaining questions: 0");
    await expect(incoming(observer).getByRole("listitem")).toHaveCount(1);
    await expect(incoming(observer).getByText(`Question: ${first.question}`, { exact: true })).toBeVisible();

    const second = { question: `Second expert request ${fixture.unique}`, reason: `Second reason ${fixture.unique}` };
    await compose(owner, 1, second.question, second.reason);
    await expect(preview(owner).locator("p").last()).toHaveText("Not sent now: your question limit is used up. It will be saved as unresolved until you send it later.");
    const blocked = (await sendRequest(owner)).sent;
    expect(blocked).toMatchObject({ status: "unresolved", blocked_by: "question_limit", recipient_can_see: false, question: second.question });
    expect(blocked.sent_at_micros).toBeUndefined();
    await expect(sentList(owner).getByRole("status")).toHaveText("Request saved as unresolved; it was not sent.");
    await expect(remaining(owner)).toHaveText("Remaining questions: 0");
    const item = sentItem(owner, second.question);
    await expect(item.locator("p").last()).toHaveText("Unresolved — not sent because the question limit is used up. After an admin raises the limit and you resume the session, send it.");
    await expect(item.getByRole("button", { name: "Send now", exact: true })).toHaveCount(0);

    const reloaded = incomingRead(observer, fixture.topic, () => true);
    await observer.reload(); await readyOverview(observer);
    expect((await reloaded).items.map(entry => entry.question)).toEqual([first.question]);
    await expect(incoming(observer).getByRole("listitem")).toHaveCount(1);
    await expect(incoming(observer)).not.toContainText(second.question);

    run(["admin", "session-limit", "--session", session.session_id, "--limit", String(questionLimit + 1), "--actor-id", fixture.ownerId]);
    await expect(item.locator("p").last()).toHaveText("Unresolved — not sent because the session is paused. Resume the session, then send it.");
    await expect(item.getByRole("button", { name: "Send now", exact: true })).toHaveCount(0);
    await expect(remaining(owner)).toHaveText("Remaining questions: 1");

    const resumed = owner.waitForResponse(response => response.request().method() === "POST" && response.url().includes("resume_topic_ai_session"));
    await privatePanel(owner).getByRole("button", { name: "Resume session", exact: true }).click();
    expect((await resumed).ok()).toBe(true);
    await expect(item.locator("p").last()).toHaveText("Unresolved — ready to send.");
    const sendNow = item.getByRole("button", { name: "Send now", exact: true });
    await expect(sendNow).toBeEnabled();
    await expect(observer.getByText(`Question: ${second.question}`, { exact: true })).toHaveCount(0);

    const [response] = await Promise.all([
      owner.waitForResponse(response => response.request().method() === "POST" && response.url().includes("send_expert_request")),
      sendNow.click(),
    ]);
    expect(response.ok()).toBe(true);
    expect(response.request().postDataJSON()).toEqual({ session_id: session.session_id, request_id: blocked.request_id, command_id: expect.stringMatching(/^[0-9a-f-]{36}$/) });
    expect(await response.json()).toMatchObject({ request_id: blocked.request_id, status: "pending", recipient_handle: handles[1], recipient_can_see: true });
    await expect(sentList(owner).getByRole("status")).toHaveText(`Request sent to ${handles[1]}.`);
    await expect(item.locator("p").last()).toHaveText(pendingVisible);
    await expect(remaining(owner)).toHaveText("Remaining questions: 0");
    await expect(incoming(observer).getByRole("listitem")).toHaveCount(2);
    await expect(incoming(observer).getByText(`Question: ${second.question}`, { exact: true })).toBeVisible();
    await expect(incoming(observer).getByText(`Question: ${first.question}`, { exact: true })).toBeVisible();
  } finally { await fixture.close(); }
});

test("an explicit AI suggestion orders only the related candidates, selects nobody and leaves the choice to the author", async ({ browser }) => {
  test.setTimeout(180_000);
  const fixture = await setup(browser);
  try {
    const [owner, observer] = fixture.pages;
    await openSession(owner);
    const { session } = await ask(owner, `Private pilot question ${fixture.unique}`);
    const listed = owner.waitForResponse(response => response.request().method() === "POST" && response.url().includes("list_expert_candidates"));
    await opener(owner, 1).click();
    expect((await listed).ok()).toBe(true);
    const draft = composer(owner);
    const expertForm = draft.getByRole("form", { name: "Expert request", exact: true });
    const recipient = expertForm.getByRole("radio", { name: handles[1], exact: true });
    const questionBox = expertForm.getByRole("textbox", { name: "Question for the expert", exact: true });
    const question = `Who can confirm the pilot numbers ${fixture.unique}?`;
    await questionBox.fill(question);

    // Never automatic: nothing was asked and nothing is shown before the press.
    const suggest = expertForm.getByRole("button", { name: "Suggest an order with AI", exact: true });
    await expect(suggest).toBeVisible();
    await expect(draft.getByRole("region", { name: "AI-suggested order", exact: true })).toHaveCount(0);
    await expect(remaining(owner)).toHaveText(`Remaining questions: ${session.remaining}`);

    const answered = owner.waitForResponse(response => response.request().method() === "POST" && response.url().includes("suggest_expert_recipients"));
    await suggest.click();
    const response = await answered;
    expect(response.ok()).toBe(true);
    const payload = response.request().postDataJSON() as { request: { session_id: string; command_id: string; question: string } };
    expect(payload.request).toEqual({ session_id: session.session_id, command_id: expect.stringMatching(/^[0-9a-f-]{36}$/), question });
    const body = await response.json() as { suggestions: Candidate[]; remaining: number };
    expect(body.suggestions).toEqual([{ member_id: fixture.observerId, handle: handles[1], reason: expect.stringContaining(handles[1]) }]);
    expect(body.remaining).toBe(session.remaining - 1);
    const suggestion = draft.getByRole("region", { name: "AI-suggested order", exact: true });
    await expect(suggestion.getByRole("listitem")).toHaveText([`1. ${handles[1]}: ${body.suggestions[0].reason}`]);
    await expect(suggestion.getByText(`Nothing is selected. Choose who receives the request yourself. ${body.remaining} questions left in this private session.`, { exact: true })).toBeVisible();
    await expect(remaining(owner)).toHaveText(`Remaining questions: ${body.remaining}`);

    // The order selected nobody: sending still needs the human's choice.
    await expect(recipient).not.toBeChecked();
    await expect(expertForm.getByRole("radio", { checked: true })).toHaveCount(0);
    const writes = observeWrites(owner);
    await expertForm.getByRole("button", { name: "Preview request", exact: true }).click();
    await expect(draft.getByRole("alert")).toHaveText("Not submitted: 1 field needs attention.");
    await expect(preview(owner)).toHaveCount(0);
    expect(writes.requests).toEqual([]);
    writes.stop();
    await recipient.check();
    await expect(recipient).toBeChecked();

    // The suggestion is the requester's alone and is not kept: the recipient sees nothing.
    await expect(incoming(observer)).toHaveCount(0);
    await expect(observer.getByText(body.suggestions[0].reason, { exact: false })).toHaveCount(0);

    // Editing the question hides an order made for the old text.
    await questionBox.fill(`${question} again`);
    await expect(suggestion).toHaveCount(0);
  } finally {
    await fixture.close();
  }
});

async function setup(browser: Browser) {
  const directory = mkdtempSync(join(tmpdir(), "ideapot-expert-request-"));
  const contexts = await Promise.all(handles.map(() => browser.newContext()));
  try {
    const unique = randomUUID();
    const relatedReason = `Reviews pilot evidence ${unique}`;
    const title = `Expert request ${unique}`;
    const fixture = JSON.parse(readFileSync(join(__dirname, "fixtures", "tracer.json"), "utf8"));
    fixture.accounts.push({ handle: handles[2], password_env: "TRACER_CONSULTANT_PASSWORD" });
    fixture.topics = [
      { key: `expert-${unique}`, owner: handles[0], title, purpose: "Ask a related member to clarify without sharing the private session", members: handles.slice(1), related: [{ handle: handles[1], reason: relatedReason }] },
      { key: `expert-other-${unique}`, owner: handles[0], title: `Expert request other ${unique}`, purpose: "Keep requests scoped to their topic", members: handles.slice(1), related: [{ handle: handles[1], reason: relatedReason }] },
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
    const accountId = (handle: string): string => {
      const id = seeded.people.find((entry: { handle: string }) => entry.handle === handle)?.account_id;
      if (!id) throw new Error(`Seed CLI omitted ${handle}`);
      return id;
    };
    const topic = topicId(`expert-${unique}`);
    const ownerId = accountId(handles[0]);
    const pages = await Promise.all(contexts.map(context => context.newPage()));
    for (const [index, page] of pages.entries()) {
      await signIn(page, handles[index], passwords[index]!);
      await openTopic(page, topic);
    }
    const membership = (action: "admit" | "remove" | "relate", extra: string[] = []) =>
      run(["admin", "topic-member", action, "--topic", topic, "--actor-id", ownerId, "--member-handle", handles[1], ...extra]);
    return {
      directory, unique, title, relatedReason, topic, other: topicId(`expert-other-${unique}`), ownerId, observerId: accountId(handles[1]), pages, membership,
      close: async () => { await Promise.all(contexts.map(context => context.close())); rmSync(directory, { recursive: true, force: true }); },
    };
  } catch (error) {
    await Promise.all(contexts.map(context => context.close()));
    rmSync(directory, { recursive: true, force: true });
    throw error;
  }
}

async function ask(page: Page, question: string): Promise<{ session: Session }> {
  await expect(askButton(page)).toBeEnabled();
  await questionInput(page).fill(question);
  const pending = page.waitForResponse(response => response.request().method() === "POST" && response.url().includes("ask_topic_ai"));
  await askButton(page).click();
  const response = await pending;
  expect(response.ok()).toBe(true);
  const payload = response.request().postDataJSON() as { request: { command_id: string; question: string } };
  expect(payload.request.command_id).toMatch(/^[0-9a-f-]{36}$/);
  expect(payload.request.question).toBe(question);
  const session = await askSession<Session>(page, response);
  await expect(questionInput(page)).toHaveValue("");
  await expect(privatePanel(page).getByRole("article").filter({ has: page.getByText(question, { exact: true }) })).toBeVisible();
  await expect(remaining(page)).toHaveText(`Remaining questions: ${session.remaining}`);
  return { session };
}

const compose = (page: Page, index: number, question: string, reason: string) => composeExpertRequest(page, index, handles[1], question, reason);

const sendRequest = (page: Page) => sendExpertRequest<CreateRequest, ExpertRequest>(page);

/** Waits for a settled (not reflection-pending) incoming read of `topic` whose items satisfy `accept`. */
const incomingRead = (page: Page, topic: string, accept: (items: Incoming[]) => boolean) => readIncoming<Incoming>(page, topic, accept);

function observeWrites(page: Page) {
  const requests: string[] = [];
  const listener = (request: Request) => {
    if (request.method() === "POST" && /request_expert_clarification|send_expert_request/.test(request.url())) requests.push(request.url());
  };
  page.on("request", listener);
  return { requests, stop: () => page.off("request", listener) };
}
