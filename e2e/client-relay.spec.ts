import { mkdtempSync, rmSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { randomUUID } from "node:crypto";
import { expect, test } from "@playwright/test";
import type { Browser, Page, Request } from "@playwright/test";
import {
  clientQuestion, clientRelay, clientRelayRead, clientRelayUnknown, cliLive, commandId, decisionPanel, disclosure, escape, events, fillClientAnswer, form,
  live, noLeaks, notificationKeys, openClientRelay, poseClientQuestion, probe, ready, recordClientAnswer, reloadClientRelay, replay, run, seedTopicAccounts,
  settledTopicText, signIn, uuid,
} from "./support";
import type { ClientRelayResult } from "./support";

const handles = ["tracer_owner", "tracer_consultant"] as const;
const passwords = [process.env.TRACER_OWNER_PASSWORD, process.env.TRACER_CONSULTANT_PASSWORD];
// The seed fixture also carries `tracer_observer`, so every tracer password is required.
if (!process.env.IDEAPOT_CLI || !process.env.TRACER_OBSERVER_PASSWORD || passwords.some(value => !value)) throw new Error("Set IDEAPOT_CLI and all three TRACER account passwords");
const [OWNER, CONSULTANT] = handles;

type PoseRequest = { command_id: string; topic_id: string; question: string };
type RecordRequest = { command_id: string; topic_id: string; question: number; quote: string; speaker: string; channel: string; source_time_micros: number };
type ClientAnswerRead = {
  statement: number; quote: string; speaker: string; channel: string; source_time_micros: number; recorder: string; topic_version: number; recorded_at_micros: number;
};
type ClientQuestionRead = {
  question: number; text: string; author: string; topic_version: number; posed_at_micros: number; status: "no_answer_recorded" | "answer_recorded"; answers: ClientAnswerRead[];
};
type ClientRelayView = { schema_version: number; topic_version: number; read_at_micros: number; questions: ClientQuestionRead[] };
type Lost = { request: Request; body: string; ok: boolean; text: string };
type Fixture = { directory: string; unique: string; pages: Page[]; close: () => Promise<void> };

// Exact S-11 and S-02 strings (crates/web/src/client_relay.rs, crates/web/src/routes.rs, crates/domain/src/client_relay.rs,
// crates/application/src/services/client_relay.rs).
const scopeLine = "Questions the team keeps for the client and what the client said, recorded by topic members. The client has no account and does not see this screen. Every topic member sees the same records.";
const boundaryLine = "A client statement is what the client said, in their own words. It is not the team's interpretation and not the client's acceptance. Recording questions and answers does not change the topic, its agreement or its official content.";
const noQuestions = "No client questions in this topic yet.";
const teamKind = "Team question (written by the team)";
const answerKind = "Client answer (client statement, verbatim)";
const noAnswer = "No client answer recorded";
const answerRecoveryReason = "Record answer again to confirm sends your earlier request unchanged; it cannot record a second answer.";
const saidLater = "The date the client said it cannot be later than today.";
const formerMember = "a former member";
const poseKeys = ["command_id", "question", "topic_id"];
const recordKeys = ["channel", "command_id", "question", "quote", "source_time_micros", "speaker", "topic_id"];
const resultKeys = ["cursor", "question", "statement"];
const readKeys = ["questions", "read_at_micros", "schema_version", "topic_version"];
const questionKeys = ["answers", "author", "posed_at_micros", "question", "status", "text", "topic_version"];
const answerKeys = ["channel", "quote", "recorded_at_micros", "recorder", "source_time_micros", "speaker", "statement", "topic_version"];
const readAt = /Read at -?\d{4,}-\d{2}-\d{2} \d{2}:\d{2}:\d{2} UTC/g;

const writtenBy = (handle: string, topic: number) => new RegExp(`^${escape(`Written by ${handle} at Topic v${topic} · `)}.+ UTC$`);
/** The UTC calendar date `days` from now, as the answer form takes it. */
const utcDay = (days: number) => new Date(Date.now() + days * 86_400_000).toISOString().slice(0, 10);
/** The UTC midnight of `date` in microseconds, as the browser sends it. */
const midnight = (date: string) => Date.parse(`${date}T00:00:00Z`) * 1000;
/** The S-02 header line `Purpose v{p} · Topic v{t}`. */
const topicLine = (page: Page) => page.locator('[data-component="topic-workbench"] > header > p').filter({ hasText: /^Purpose v\d+ · Topic v\d+$/ });
/** A new command with the same body except `change`. */
const fresh = <P extends object>(body: { request: P }, change: Partial<P> = {}) => ({ request: { ...body.request, command_id: randomUUID(), ...change } });

async function relayAt(page: Page, version: number, options?: { timeout: number }) {
  await expect(clientRelay(page).locator("[data-reflected-cursor] > p").first()).toHaveText(new RegExp(`^Topic v${version} · Read at .+ UTC$`), options);
}

test("a member who is not related keeps client questions and the owner records a client answer, shown alike and live to both with distinct record kinds while the topic stays as it was", async ({ browser }) => {
  test.setTimeout(180_000);
  const fixture = await open(browser, "recorded");
  try {
    const [owner, consultant] = fixture.pages;
    const { unique } = fixture;
    const { topic } = seed(fixture);
    await signInAll(fixture.pages);
    const text = {
      q1: `Which teams use the pilot first ${unique}?`,
      q2: `When does the client need the first report ${unique}?`,
      quote: `Only the finance team uses it at first ${unique}.`,
      speaker: `Ms. Han, client PM ${unique}`,
    };
    const date = utcDay(-1);

    // Baselines from a freshly loaded S-02: its topic version line and the S-08 decision panel.
    await owner.goto(`/topic/${topic}`);
    await ready(owner);
    await expect(decisionPanel(owner).locator("[data-reflected-cursor]")).toHaveAttribute("data-reflected-cursor", /.+/);
    const versionLine = await topicLine(owner).innerText();
    const a = Number(versionLine.match(/Topic v(\d+)$/)![1]);
    const decisionBefore = (await settledTopicText(owner, decisionPanel(owner))).replace(readAt, "Read at [read timestamp]");

    // The consultant opens S-11 from the S-02 link: no questions yet, at the current topic version.
    await consultant.goto(`/topic/${topic}`);
    await ready(consultant);
    const link = consultant.getByRole("link", { name: "Client relay (S-11)", exact: true });
    await expect(link).toHaveAttribute("id", "client-relay-link");
    await expect(link).toHaveAttribute("href", `/topics/${topic}/client-relay`);
    const initial = await openClientRelay<ClientRelayView>(consultant, topic, () => link.click());
    await expect(consultant).toHaveURL(new RegExp(`/topics/${topic}/client-relay$`));
    expect(initial.value).toMatchObject({ schema_version: 1, topic_version: a, questions: [] });
    const view = clientRelay(consultant);
    await expect(view.getByRole("heading", { level: 1, name: "Client relay", exact: true })).toBeVisible();
    await expect(view.locator("#client-relay-scope")).toHaveText(scopeLine);
    await expect(view.locator("#client-relay-boundary")).toHaveText(boundaryLine);
    await expect(view.locator("section#client-questions").getByRole("heading", { level: 2, name: "Client questions and answers", exact: true })).toBeVisible();
    await expect(view.locator("#client-questions-none")).toHaveText(noQuestions);
    await relayAt(consultant, a);
    await openClientRelay<ClientRelayView>(owner, topic);
    await expect(clientRelay(owner).locator("#client-questions-none")).toHaveText(noQuestions);
    await relayAt(owner, a);
    for (const page of fixture.pages) await probe(page);

    // Question 1: the exact request and result keys, and the owner's open S-11 shows it live as a team question without an answer.
    const ownerSeesFirst = clientRelayRead<ClientRelayView>(owner, value => value.questions.length === 1);
    const first = await poseClientQuestion<PoseRequest>(consultant, text.q1);
    expect(Object.keys(first.payload.request).sort()).toEqual(poseKeys);
    expect(first.payload.request).toEqual({ command_id: commandId, topic_id: topic, question: text.q1 });
    expect(Object.keys(first.result).sort()).toEqual(resultKeys);
    expect(first.result).toMatchObject({ question: 1, statement: null });
    await ownerSeesFirst;
    const ownerFirst = clientQuestion(owner, 1);
    await expect(ownerFirst).toHaveAttribute("data-question-status", "no_answer_recorded", live);
    await expect(ownerFirst.locator("#client-question-1-kind")).toHaveText(teamKind);
    await expect(ownerFirst.locator("#client-question-1-kind")).toHaveAttribute("data-record-kind", "team_question");
    await expect(ownerFirst.getByRole("heading", { level: 3, name: "Question 1", exact: true })).toBeVisible();
    await expect(ownerFirst.locator("#client-question-1-text")).toHaveText(text.q1);
    await expect(ownerFirst.locator("#client-question-1-by")).toHaveText(writtenBy(CONSULTANT, a));
    await expect(ownerFirst.locator("#client-question-1-status")).toHaveText(noAnswer);
    await expect(ownerFirst.locator("#client-question-1-status")).toHaveAttribute("data-record-kind", "no_answer_recorded");

    // Question 2 gets the next number and is listed first on both screens.
    const ownerSeesSecond = clientRelayRead<ClientRelayView>(owner, value => value.questions.length === 2);
    const second = await poseClientQuestion<PoseRequest>(consultant, text.q2);
    expect(second.payload.request).toEqual({ command_id: commandId, topic_id: topic, question: text.q2 });
    expect(second.result).toMatchObject({ question: 2, statement: null });
    await ownerSeesSecond;
    for (const page of fixture.pages) {
      await expect(clientQuestion(page, 2)).toHaveAttribute("data-question-status", "no_answer_recorded", live);
      await expect(clientQuestion(page, 2).locator("#client-question-2-by")).toHaveText(writtenBy(CONSULTANT, a));
      expect(await clientRelay(page).locator("ol#client-questions-list > li").evaluateAll(items => items.map(item => item.id))).toEqual(["client-question-2", "client-question-1"]);
    }

    // The owner, who did not write it, records the client's answer to question 1 with the exact request it sends.
    const consultantSeesAnswer = clientRelayRead<ClientRelayView>(consultant, value => value.questions.some(question => question.answers.length === 1));
    const recorded = await recordClientAnswer<RecordRequest>(owner, 1, { quote: text.quote, speaker: text.speaker, channel: "email", date });
    expect(Object.keys(recorded.payload.request).sort()).toEqual(recordKeys);
    expect(recorded.payload.request).toEqual({
      command_id: commandId, topic_id: topic, question: 1, quote: text.quote, speaker: text.speaker, channel: "email", source_time_micros: midnight(date),
    });
    expect(Object.keys(recorded.result).sort()).toEqual(resultKeys);
    expect(recorded.result).toMatchObject({ question: 1, statement: 1 });
    await expect(clientQuestion(owner, 1).locator("#client-answer-1-result")).toHaveText("Client answer recorded for question 1 as statement 1.");
    await consultantSeesAnswer;

    // Both screens show the team question, the verbatim client answer with its source and recorder, and the unanswered question 2.
    for (const page of fixture.pages) {
      const item = clientQuestion(page, 1);
      await expect(item).toHaveAttribute("data-question-status", "answer_recorded", live);
      const answers = item.locator("ul#client-question-1-answers > li");
      await expect(answers).toHaveCount(1);
      await expect(answers).toHaveAttribute("id", "client-statement-1");
      await expect(answers).toHaveAttribute("data-record-kind", "client_answer");
      await expect(item.locator("#client-question-1-kind")).toHaveText(teamKind);
      await expect(item.locator("#client-statement-1-kind")).toHaveText(answerKind);
      await expect(item.locator("blockquote#client-statement-1-quote")).toHaveText(text.quote);
      await expect(item.locator("#client-statement-1-source")).toHaveText(`Said by ${text.speaker} · Email · said on ${date} UTC`);
      await expect(item.locator("#client-statement-1-recorder")).toHaveText(new RegExp(`^${escape(`Recorded by ${OWNER} at Topic v${a} · `)}.+ UTC$`));
      // Positive control first: question 2 still shows its no-answer marker; question 1 no longer has one.
      await expect(clientQuestion(page, 2).locator("#client-question-2-status")).toHaveText(noAnswer);
      await expect(item.locator("#client-question-1-status")).toHaveCount(0);
      await relayAt(page, a);
    }

    // Both members read the same records by handle, with a fixed key set and no identifiers.
    const reads = [await reloadClientRelay<ClientRelayView>(owner), await reloadClientRelay<ClientRelayView>(consultant)];
    expect({ ...reads[0], read_at_micros: 0 }).toEqual({ ...reads[1], read_at_micros: 0 });
    for (const read of reads) {
      expect(Object.keys(read).sort()).toEqual(readKeys);
      for (const question of read.questions) {
        expect(Object.keys(question).sort()).toEqual(questionKeys);
        for (const answer of question.answers) expect(Object.keys(answer).sort()).toEqual(answerKeys);
      }
      // The test's marker is inside every text.
      expect(JSON.stringify(read).split(unique).join("")).not.toMatch(uuid);
    }
    expect(reads[0]).toMatchObject({ schema_version: 1, topic_version: a });
    expect(reads[0].questions.map(question => [question.question, question.text, question.author, question.topic_version, question.status, question.answers.length])).toEqual([
      [2, text.q2, CONSULTANT, a, "no_answer_recorded", 0],
      [1, text.q1, CONSULTANT, a, "answer_recorded", 1],
    ]);
    expect(reads[0].questions[1].answers[0]).toMatchObject({
      statement: 1, quote: text.quote, speaker: text.speaker, channel: "email", source_time_micros: midnight(date), recorder: OWNER, topic_version: a,
    });

    // Every member got content-free `client_relay` notifications for this topic, and nothing else for it.
    for (const page of fixture.pages) {
      const relayed = async () => (await events(page)).filter(entry => entry.notification.kind === "client_relay" && entry.notification.topic_id === topic);
      await expect.poll(async () => (await relayed()).length, live).toBeGreaterThanOrEqual(3);
      for (const entry of await relayed()) expect(Object.keys(entry.notification).sort()).toEqual(notificationKeys);
      const kinds = new Set((await events(page)).filter(entry => entry.notification.topic_id === topic).map(entry => entry.notification.kind));
      expect([...kinds]).toEqual(["client_relay"]);
    }
    expect(JSON.stringify(await events(owner))).not.toContain(text.q1);
    expect(JSON.stringify(await events(consultant))).not.toContain(text.quote);

    // The topic is unchanged: both S-11 still read the same topic version, and a fresh S-02 shows the baselines.
    for (const page of fixture.pages) await relayAt(page, a);
    await owner.goto(`/topic/${topic}`);
    await ready(owner);
    await expect(decisionPanel(owner).locator("[data-reflected-cursor]")).toHaveAttribute("data-reflected-cursor", /.+/);
    await expect(topicLine(owner)).toHaveText(versionLine);
    expect((await settledTopicText(owner, decisionPanel(owner))).replace(readAt, "Read at [read timestamp]")).toBe(decisionBefore);
  } finally { await fixture.close(); }
});

test("refused input writes nothing, a lost answer is confirmed with its exact request after a live update and Reload, retries are authorized first and a nonmember cannot tell the topic from an unknown one", async ({ browser }) => {
  test.setTimeout(180_000);
  const fixture = await open(browser, "recovered");
  try {
    const [owner, consultant] = fixture.pages;
    const { unique } = fixture;
    // A topic the consultant is not a member of, seeded first; the topic under test seeds the consultant's account.
    const outsideText = { title: `Client relay outside ${unique}`, reason: `Owns the outside topic ${unique}` };
    const outside = seedTopicAccounts(fixture.directory, `client-relay-outside-${unique}`, {
      owner: OWNER, title: outsideText.title, purpose: "Keep a topic without the consultant", members: [], related: [{ handle: OWNER, reason: outsideText.reason }],
    }).topic;
    const { topic, ownerId } = seed(fixture);
    await signInAll(fixture.pages);
    const text = {
      question: `Does the client keep the weekly review ${unique}?`,
      quote: `Yes, every Monday morning ${unique}.`,
      speaker: `Mr. Park, client lead ${unique}`,
    };
    const date = utcDay(-1);
    const opened = await Promise.all(fixture.pages.map(page => openClientRelay<ClientRelayView>(page, topic)));
    const a = opened[0].value.topic_version;

    // The consultant keeps question 1; its request is the template for the refused retries below.
    const ownerSeesQuestion = clientRelayRead<ClientRelayView>(owner, value => value.questions.length === 1);
    const posed = await poseClientQuestion<PoseRequest>(consultant, text.question);
    expect(posed.result).toMatchObject({ question: 1, statement: null });
    await ownerSeesQuestion;
    await expect(clientQuestion(owner, 1)).toHaveAttribute("data-question-status", "no_answer_recorded", live);

    // A blank question is refused in the browser without a request.
    let poses = 0;
    const countPoses = (request: Request) => { if (request.method() === "POST" && request.url().includes("pose_client_question")) poses += 1; };
    consultant.on("request", countPoses);
    try {
      const pose = await form(clientRelay(consultant), "Add a question for the client");
      const box = pose.getByRole("textbox", { name: "Question for the client", exact: true });
      await box.fill("   ");
      await pose.getByRole("button", { name: "Save question", exact: true }).click();
      await expect(box).toHaveAccessibleDescription("Enter the question for the client.");
      await expect(box).toHaveAttribute("aria-invalid", "true");
      expect(poses).toBe(0);
      await box.fill("\tBoundary question");
      await pose.getByRole("button", { name: "Save question", exact: true }).click();
      await expect(box).toHaveAccessibleDescription("Remove control characters from the question.");
      await expect(box).toHaveAttribute("aria-invalid", "true");
      expect(poses).toBe(0);
    } finally { consultant.off("request", countPoses); }

    // The server refuses a control character in the question.
    const control = await replay(consultant, posed.request, fresh(posed.payload, { question: "Line\u0007bell" }));
    expect(control.ok).toBe(false);
    expect(control.text).toContain("Remove control characters from the question.");

    // Boundary controls and an oversized date are refused by the answer form before any command request.
    let answers = 0;
    const countAnswers = (request: Request) => { if (request.method() === "POST" && request.url().includes("record_client_answer")) answers += 1; };
    owner.on("request", countAnswers);
    try {
      for (const invalid of [
        { quote: `\t${text.quote}`, speaker: text.speaker, date, field: "Client's words (verbatim)", message: "Remove control characters from the client's words." },
        { quote: text.quote, speaker: `\t${text.speaker}`, date, field: "Who said it (client side)", message: "Remove control characters and line breaks from who said it." },
        { quote: text.quote, speaker: text.speaker, date: "9223372036854775807-03-01", field: "Said on (UTC date)", message: "Enter the date the client said it as YYYY-MM-DD." },
      ]) {
        const answer = await fillClientAnswer(owner, 1, { quote: invalid.quote, speaker: invalid.speaker, channel: "meeting", date: invalid.date });
        await answer.getByRole("button", { name: "Record answer", exact: true }).click();
        const field = answer.getByRole("textbox", { name: invalid.field, exact: true });
        await expect(field).toHaveAccessibleDescription(invalid.message);
        await expect(field).toHaveAttribute("aria-invalid", "true");
        expect(answers).toBe(0);
      }
    } finally { owner.off("request", countAnswers); }

    // A date after today is refused by the server and its wording is shown as is; that request is the template for the answer retries.
    const future = utcDay(3);
    const later = await fillClientAnswer(owner, 1, { quote: text.quote, speaker: text.speaker, channel: "meeting", date: future });
    const [refused] = await Promise.all([
      owner.waitForResponse(candidate => candidate.request().method() === "POST" && candidate.url().includes("record_client_answer")),
      later.getByRole("button", { name: "Record answer", exact: true }).click(),
    ]);
    expect(refused.ok()).toBe(false);
    expect(await refused.text()).toContain(saidLater);
    const refusedLine = clientQuestion(owner, 1).locator("#client-answer-1-error");
    await expect(refusedLine).toHaveText(saidLater);
    await expect(refusedLine).toHaveAttribute("role", "alert");
    const refusedBody = refused.request().postDataJSON() as { request: RecordRequest };
    expect(refusedBody.request).toEqual({
      command_id: commandId, topic_id: topic, question: 1, quote: text.quote, speaker: text.speaker, channel: "meeting", source_time_micros: midnight(future),
    });
    const refusals: [Partial<RecordRequest>, string][] = [
      [{ quote: "   ", source_time_micros: midnight(date) }, "Enter the client's words."],
      [{ speaker: "Ms.\nHan", source_time_micros: midnight(date) }, "Remove control characters and line breaks from who said it."],
      [{ question: 9, source_time_micros: midnight(date) }, "There is no such client question in this topic."],
      [{ source_time_micros: 1 }, "Enter the date the client said it as YYYY-MM-DD."],
    ];
    for (const [change, message] of refusals) {
      const answered = await replay(owner, refused.request(), fresh(refusedBody, change));
      expect(answered.ok).toBe(false);
      expect(answered.text).toContain(message);
    }
    const untouched = await reloadClientRelay<ClientRelayView>(owner);
    expect(untouched.questions.map(question => [question.question, question.answers.length])).toEqual([[1, 0]]);
    expect(untouched.topic_version).toBe(a);

    // The answer commits but its response is lost. The recovery outside the hidden form survives the live refresh and an explicit
    // reload, and resends the exact retained request, which returns the original receipt without a second statement.
    let lost: Lost | undefined;
    await owner.route("**/*record_client_answer*", async route => {
      const response = await route.fetch();
      lost = { request: route.request(), body: route.request().postData() ?? "", ok: response.ok(), text: await response.text() };
      await route.abort("failed");
    }, { times: 1 });
    const consultantSeesAnswer = clientRelayRead<ClientRelayView>(consultant, value => value.questions[0]?.answers.length === 1);
    const answer = await fillClientAnswer(owner, 1, { quote: text.quote, speaker: text.speaker, channel: "meeting", date });
    await answer.getByRole("button", { name: "Record answer", exact: true }).click();
    const error = clientQuestion(owner, 1).locator("#client-answer-1-error");
    await expect(error).toHaveText(clientRelayUnknown);
    await expect(error).toHaveAttribute("role", "alert");
    expect(lost).toBeDefined();
    expect(lost!.ok, lost!.text).toBe(true);
    const lostBody = JSON.parse(lost!.body) as { request: RecordRequest };
    expect(lostBody.request).toEqual({
      command_id: commandId, topic_id: topic, question: 1, quote: text.quote, speaker: text.speaker, channel: "meeting", source_time_micros: midnight(date),
    });
    const lostResult = JSON.parse(lost!.text) as ClientRelayResult;
    expect(lostResult).toMatchObject({ question: 1, statement: 1 });
    await consultantSeesAnswer;
    for (const page of fixture.pages) await expect(clientQuestion(page, 1).locator("ul#client-question-1-answers > li#client-statement-1")).toBeVisible(live);
    const reloaded = await reloadClientRelay<ClientRelayView>(owner);
    expect(reloaded.questions.map(question => [question.question, question.answers.map(item => item.statement)])).toEqual([[1, [1]]]);
    const recovery = clientQuestion(owner, 1).getByRole("button", { name: "Record answer again to confirm", exact: true });
    await expect(recovery).toHaveAttribute("id", "client-answer-1-recovery");
    await expect(clientQuestion(owner, 1).locator("#client-answer-1-recovery-reason")).toHaveText(answerRecoveryReason);
    await expect(recovery).toHaveAccessibleDescription(answerRecoveryReason);
    await expect(error).toHaveText(clientRelayUnknown);
    await expect(disclosure(clientQuestion(owner, 1), "Record the client's answer to question 1")).toHaveCount(0);
    await expect(recovery).toBeEnabled();
    const [receipt] = await Promise.all([
      owner.waitForResponse(candidate => candidate.request().method() === "POST" && candidate.url().includes("record_client_answer")),
      recovery.click(),
    ]);
    expect(receipt.ok(), await receipt.text()).toBe(true);
    expect(receipt.request().postData()).toBe(lost!.body);
    const confirmed = await receipt.json() as ClientRelayResult;
    expect({ question: confirmed.question, statement: confirmed.statement }).toEqual({ question: 1, statement: 1 });
    const result = clientQuestion(owner, 1).locator("#client-answer-1-result");
    await expect(result).toHaveText("Client answer recorded for question 1 as statement 1.");
    await expect(result).toHaveAttribute("role", "status");
    await expect(result).toBeFocused();
    await expect(recovery).toHaveCount(0);
    await expect(error).toHaveCount(0);
    expect((await reloadClientRelay<ClientRelayView>(owner)).questions[0].answers.map(item => item.statement)).toEqual([1]);
    await expect(clientQuestion(owner, 1).locator("ul#client-question-1-answers > li")).toHaveCount(1);

    // The original answer request returns its first receipt and records no second statement.
    const repeated = await replay(owner, lost!.request, lostBody);
    expect(repeated.ok, repeated.text).toBe(true);
    expect(JSON.parse(repeated.text)).toMatchObject({ question: 1, statement: 1 });
    expect((await reloadClientRelay<ClientRelayView>(owner)).questions[0].answers.map(item => item.statement)).toEqual([1]);
    await expect(clientQuestion(owner, 1).locator("ul#client-question-1-answers > li")).toHaveCount(1);

    // A topic the consultant is not a member of answers like an unknown topic, for both commands and the screen.
    const foreignPose = await replay(consultant, posed.request, fresh(posed.payload, { topic_id: outside }));
    const unknownPose = await replay(consultant, posed.request, fresh(posed.payload, { topic_id: randomUUID() }));
    const foreignAnswer = await replay(consultant, lost!.request, fresh(lostBody, { topic_id: outside }));
    const unknownAnswer = await replay(consultant, lost!.request, fresh(lostBody, { topic_id: randomUUID() }));
    for (const [foreign, unknown] of [[foreignPose, unknownPose], [foreignAnswer, unknownAnswer]]) {
      expect(foreign.ok).toBe(false);
      expect(foreign.text).toContain("not found");
      expect(foreign).toEqual(unknown);
      expect(foreign.text).not.toContain(outside);
    }
    const outsideAnswer = await unavailable(consultant, outside);
    expect(await unavailable(consultant, randomUUID())).toBe(outsideAnswer);
    await noLeaks(consultant, [outsideText.title, outsideText.reason]);

    // Replay is authorized first: once the consultant is removed, their original question request is `not found`, not its receipt.
    await openClientRelay<ClientRelayView>(consultant, topic);
    await expect(clientQuestion(consultant, 1)).toBeVisible();
    run(["admin", "topic-member", "remove", "--topic", topic, "--actor-id", ownerId, "--member-handle", CONSULTANT]);
    await expect(consultant.getByRole("alert").filter({ hasText: /^Topic unavailable$/ })).toBeVisible(cliLive);
    await expect(consultant.locator("section#client-questions")).toHaveCount(0);
    await noLeaks(consultant, [text.question, text.quote, text.speaker]);
    const revoked = await replay(consultant, posed.request, posed.payload);
    expect(revoked.ok).toBe(false);
    expect(revoked.text).toContain("not found");
    expect(revoked).toEqual(unknownPose);
    await relayAt(owner, a + 1, cliLive);
    await expect(clientQuestion(owner, 1).locator("#client-question-1-by")).toHaveText(writtenBy(formerMember, a));
    const final = await reloadClientRelay<ClientRelayView>(owner);
    expect(final.questions.map(question => [question.question, question.author, question.answers.length])).toEqual([[1, formerMember, 1]]);
  } finally { await fixture.close(); }
});

/** Two signed-out pages (owner, consultant) and a temporary directory. */
async function open(browser: Browser, label: string): Promise<Fixture> {
  const directory = mkdtempSync(join(tmpdir(), `ideapot-client-relay-${label}-`));
  const contexts = await Promise.all(handles.map(() => browser.newContext()));
  try {
    const pages = await Promise.all(contexts.map(context => context.newPage()));
    return {
      directory, unique: randomUUID(), pages,
      close: async () => { await Promise.all(contexts.map(context => context.close())); rmSync(directory, { recursive: true, force: true }); },
    };
  } catch (error) {
    await Promise.all(contexts.map(context => context.close()));
    rmSync(directory, { recursive: true, force: true });
    throw error;
  }
}

/** Seeds a topic owned by `tracer_owner`, who is related, with `tracer_consultant` a member who is not related. */
function seed(fixture: Fixture): { topic: string; ownerId: string } {
  const { unique } = fixture;
  const seeded = seedTopicAccounts(fixture.directory, `client-relay-${unique}`, {
    owner: OWNER, title: `Client relay ${unique}`, purpose: "Confirm the pilot scope with the client", members: [CONSULTANT],
    related: [{ handle: OWNER, reason: `Owns the client pilot ${unique}` }],
  });
  return { topic: seeded.topic, ownerId: seeded.accountId(OWNER) };
}

async function signInAll(pages: Page[]) {
  for (const [index, page] of pages.entries()) await signIn(page, handles[index], passwords[index]!);
}

/** Opens S-11 of `topic` and returns the server's answer, which must render only the unknown-topic alert. */
async function unavailable(page: Page, topic: string): Promise<string> {
  const answered = page.waitForResponse(candidate => candidate.url().includes("read_client_relay_reflected") && candidate.request().postDataJSON()?.topic_id === topic);
  await page.goto(`/topics/${topic}/client-relay`);
  const response = await answered;
  const body = await response.text();
  await expect(page.getByRole("alert").filter({ hasText: /^Topic unavailable$/ })).toBeVisible();
  await expect(page.locator("section#client-questions")).toHaveCount(0);
  return `${response.status()} ${body}`;
}
