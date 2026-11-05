import { randomUUID } from "node:crypto";
import { expect, test } from "@playwright/test";
import type { Page, Request } from "@playwright/test";
import {
  agreeOnWording, alreadyAnswered, checkedBeforeRelay, clientNoResponseForm, clientQuestion, clientRelay, clientRelayAt, clientRelayForm, clientRelayRead,
  clientRelayUnknown, clientUnconfirmed, cliLive, commandId, conflict, containsJsonString, decisionPanel, disclosure, escape, events, fillClientNoResponse, fillClientRelay, form,
  freshCommand, live, loseNextResponse, noLeaks, noResponseKind, noResponseResult, noResponseTwice, noSuchRelay, notificationKeys, notRelayed, officialContent,
  officialize, openClientRelay, openOfficialView, openPreview, poseClientQuestion, probe, ready, readyUnderstanding, reasonControl, recordClientAnswer,
  recordClientNoResponse, recordClientRelay, relayedKind, relayResult, reloadClientRelay, replay, run, seedTopicAccounts, setupDecisionTopic, stageKept,
  stageNoResponse, stageRelayed, statusLine, topicLine, utcDay, utcMidnight, uuid,
} from "./support";
import type { ClientNoResponseResult, ClientQuestionRelayedResult } from "./support";

const handles = ["tracer_owner", "tracer_observer", "tracer_consultant"] as const;
const passwords = [process.env.TRACER_OWNER_PASSWORD, process.env.TRACER_OBSERVER_PASSWORD, process.env.TRACER_CONSULTANT_PASSWORD];
if (!process.env.IDEAPOT_CLI || passwords.some(value => !value)) throw new Error("Set IDEAPOT_CLI and all three TRACER account passwords");
const [OWNER, OBSERVER, CONSULTANT] = handles;

type PoseRequest = { command_id: string; topic_id: string; question: string };
type AnswerRequest = { command_id: string; topic_id: string; question: number; quote: string; speaker: string; channel: string; source_time_micros: number };
type RelayRequest = { command_id: string; topic_id: string; question: number; channel: string; relayed_on_micros: number };
type NoResponseRequest = { command_id: string; topic_id: string; question: number; relay: number; checked_on_micros: number; reason: string };
type RelayRead = { relay: number; channel: string; relayed_on_micros: number; relayer: string; topic_version: number; recorded_at_micros: number };
type NoResponseRead = {
  no_response: number; relay: number; checked_on_micros: number; reason: string; recorder: string; topic_version: number; recorded_at_micros: number;
};
type ClientQuestionRead = {
  question: number; text: string; author: string; topic_version: number; posed_at_micros: number;
  status: "no_answer_recorded" | "relayed" | "no_response_recorded" | "answer_recorded";
  answers: { statement: number }[]; relays?: RelayRead[]; no_responses?: NoResponseRead[];
};
type ClientRelayView = { schema_version: number; topic_version: number; read_at_micros: number; questions: ClientQuestionRead[] } & Record<string, unknown>;

// Exact S-11 strings (crates/web/src/client_relay.rs, crates/domain/src/client_relay.rs, crates/application/src/services/client_relay.rs).
const noAnswer = "No client answer recorded";
const unconfirmedHelp = "A question stays unconfirmed by client until a client answer is recorded for it. Relaying it, a recorded no response, time passing, team agreement and officialization never confirm it.";
const relayHelp = "Record only that a topic member passed this question to the client, how and on which day. Nothing is sent from here. Relaying is not an answer: the question stays unconfirmed by client until a client answer is recorded. Your handle is shown as the member who relayed it.";
const noResponseHelp = (r: number) =>
  `Record only that the client has not responded to the latest relay of this question (relay ${r}). Nothing records this on its own: no deadline or elapsed time does. A recorded no response is not an answer, an agreement or an acceptance, and a later client answer can still be recorded. Your handle is shown as the recorder, and the record is visible to every topic member.`;
const relayRecoveryReason = "Record relay again to confirm sends your earlier request unchanged; it cannot record a second relay.";
const noResponseRecoveryReason = "Record no response again to confirm sends your earlier request unchanged; it cannot record a second no response.";
const answerForm = (n: number) => `Record the client's answer to question ${n}`;
const relayDate = "Enter the date the question was relayed as YYYY-MM-DD.";
const checkedDate = "Enter the date you checked for a response as YYYY-MM-DD.";
const relayedLater = "The date the question was relayed cannot be later than today.";
const checkedLater = "The date you checked for a response cannot be later than today.";
const noReason = "Enter why you are recording no response.";
const noSuchQuestion = "There is no such client question in this topic.";
const formerMember = "a former member";
const questionKeys = ["answers", "author", "posed_at_micros", "question", "status", "text", "topic_version"];
const relayedQuestionKeys = [...questionKeys, "relays"].sort();
const answeredQuestionKeys = [...questionKeys, "no_responses", "relays"].sort();
const relayKeys = ["channel", "command_id", "question", "relayed_on_micros", "topic_id"];
const noResponseKeys = ["checked_on_micros", "command_id", "question", "reason", "relay", "topic_id"];
const relayResultKeys = ["cursor", "question", "relay"];
const noResponseResultKeys = ["cursor", "no_response", "question"];
const relayReadKeys = ["channel", "recorded_at_micros", "relay", "relayed_on_micros", "relayer", "topic_version"];
const noResponseReadKeys = ["checked_on_micros", "no_response", "reason", "recorded_at_micros", "recorder", "relay", "topic_version"];

const questionOf = (view: ClientRelayView, n: number) => view.questions.find(question => question.question === n);
const checkedLine = (date: string, r: number, recorder: string, t: number) =>
  new RegExp(`^${escape(`Checked on ${date} UTC for relay ${r} · recorded by ${recorder} at Topic v${t} · `)}.+ UTC$`);

/** Opens S-02 of `topic` with its understanding and decision reads applied, as the decision fixture leaves it. */
async function openWorkbench(page: Page, topic: string) {
  await page.goto(`/topic/${topic}`);
  await readyUnderstanding(page);
  await expect(decisionPanel(page)).toHaveAttribute("data-hydrated", "true");
  await expect(decisionPanel(page).locator("[data-reflected-cursor]")).toHaveAttribute("data-reflected-cursor", /.+/);
}

/** Counts the relay and no-response command requests `pages` send until the returned stop is called. */
function countRelayCommands(pages: Page[]): { sent: () => number; stop: () => void } {
  let sent = 0;
  const count = (request: Request) => {
    if (request.method() === "POST" && (request.url().includes("record_client_question_relayed") || request.url().includes("record_client_no_response"))) sent += 1;
  };
  for (const page of pages) page.on("request", count);
  return { sent: () => sent, stop: () => { for (const page of pages) page.off("request", count); } };
}

test("members relay questions and record a no response, a 400-day-old relay stays unconfirmed by client, team agreement and officialization change nothing on S-11, and only a later client answer changes the answer status", async ({ browser }) => {
  test.setTimeout(240_000);
  const fixture = await setupDecisionTopic(browser, "client-record", () => {});
  try {
    const [owner, observer, consultant] = fixture.pages;
    const { topic, unique } = fixture;
    const text = {
      q1: `Does the client keep the weekly review ${unique}?`,
      q2: `Which teams use the pilot first ${unique}?`,
      q3: `When does the client need the first report ${unique}?`,
      reason: `No reply to the meeting follow-up email\nand no call back ${unique}`,
      quote: `Yes, every Monday morning ${unique}.`,
      speaker: `Mr. Park, client lead ${unique}`,
    };
    const old = utcDay(-400);
    const yesterday = utcDay(-1);
    const today = utcDay(0);

    // The owner's freshly loaded S-02 is the topic version baseline; then all three members open S-11.
    await ready(owner);
    const baseLine = await topicLine(owner).innerText();
    const a0 = Number(baseLine.match(/Topic v(\d+)$/)![1]);
    for (const page of fixture.pages) await openClientRelay<ClientRelayView>(page, topic);
    await expect(clientRelay(owner).locator("section#client-questions p#client-questions-unconfirmed-help")).toHaveText(unconfirmedHelp);

    // The consultant, who is not related, keeps questions 1, 2 and 3.
    for (const [index, asked] of [text.q1, text.q2, text.q3].entries()) {
      const othersSee = [owner, observer].map(page => clientRelayRead<ClientRelayView>(page, value => value.questions.length === index + 1));
      expect((await poseClientQuestion<PoseRequest>(consultant, asked)).result).toMatchObject({ question: index + 1, statement: null });
      await Promise.all(othersSee);
    }

    // Capture both relays and the no-response write, not just the later answer.
    for (const page of [owner, consultant]) await probe(page);

    // The owner records that question 2 was relayed by email 400 days ago, with the exact request and result.
    await form(clientQuestion(owner, 2), clientRelayForm(2));
    await expect(clientQuestion(owner, 2).locator("#client-question-2-relay-help")).toHaveText(relayHelp);
    const othersSeeRelay = [observer, consultant].map(page => clientRelayRead<ClientRelayView>(page, value => questionOf(value, 2)?.status === "relayed"));
    const relayed = await recordClientRelay<RelayRequest>(owner, 2, { channel: "email", date: old });
    expect(Object.keys(relayed.payload.request).sort()).toEqual(relayKeys);
    expect(relayed.payload.request).toEqual({ command_id: commandId, topic_id: topic, question: 2, channel: "email", relayed_on_micros: utcMidnight(old) });
    expect(Object.keys(relayed.result).sort()).toEqual(relayResultKeys);
    expect(relayed.result).toMatchObject({ question: 2, relay: 1 });
    await expect(clientQuestion(owner, 2).locator("#client-question-2-relay-result")).toHaveText("Relay 1 recorded for question 2.");
    await Promise.all(othersSeeRelay);

    // All three screens: question 2 is relayed and still unconfirmed by client; question 3 is kept and was never relayed.
    for (const page of fixture.pages) {
      const q2 = clientQuestion(page, 2);
      await expect(q2).toHaveAttribute("data-question-status", "relayed", live);
      await expect(q2.locator("#client-question-2-status")).toHaveText(noAnswer);
      await expect(q2.locator("#client-question-2-status")).toHaveAttribute("data-record-kind", "no_answer_recorded");
      await expect(q2.locator("#client-question-2-unconfirmed")).toHaveText(clientUnconfirmed);
      await expect(q2.locator("#client-question-2-unconfirmed")).toHaveAttribute("data-record-kind", "client_unconfirmed");
      await expect(q2.locator("#client-question-2-stage")).toHaveText(stageRelayed);
      const relays = q2.locator("ul#client-question-2-relays > li");
      await expect(relays).toHaveCount(1);
      await expect(relays).toHaveAttribute("id", "client-question-relay-1");
      await expect(relays).toHaveAttribute("data-record-kind", "question_relayed");
      await expect(relays.locator("#client-question-relay-1-kind")).toHaveText(relayedKind);
      await expect(relays.locator("#client-question-relay-1-source")).toHaveText(`Relay 1: relayed by ${OWNER} · Email · relayed on ${old} UTC`);
      await expect(relays.locator("#client-question-relay-1-recorded")).toHaveText(new RegExp(`^${escape(`Recorded at Topic v${a0} · `)}.+ UTC$`));
      const q3 = clientQuestion(page, 3);
      await expect(q3).toHaveAttribute("data-question-status", "no_answer_recorded");
      await expect(q3.locator("#client-question-3-status")).toHaveText(noAnswer);
      await expect(q3.locator("#client-question-3-unconfirmed")).toHaveText(clientUnconfirmed);
      await expect(q3.locator("#client-question-3-stage")).toHaveText(stageKept);
      // Positive control first: question 2 lists its relay; question 3 has no relay list.
      await expect(q3.locator("#client-question-3-relays")).toHaveCount(0);
      await clientRelayAt(page, a0);
    }

    // The consultant relays question 1 in a meeting yesterday (relay 2); the observer sees it, then records that the client did not respond.
    const observerSeesRelay2 = clientRelayRead<ClientRelayView>(observer, value => questionOf(value, 1)?.relays?.[0]?.relay === 2);
    const second = await recordClientRelay<RelayRequest>(consultant, 1, { channel: "meeting", date: yesterday });
    expect(second.payload.request).toEqual({ command_id: commandId, topic_id: topic, question: 1, channel: "meeting", relayed_on_micros: utcMidnight(yesterday) });
    expect(second.result).toMatchObject({ question: 1, relay: 2 });
    await observerSeesRelay2;
    await expect(clientQuestion(observer, 1)).toHaveAttribute("data-question-status", "relayed", live);
    await form(clientQuestion(observer, 1), clientNoResponseForm(1));
    await expect(clientQuestion(observer, 1).locator("#client-question-1-no-response-help")).toHaveText(noResponseHelp(2));
    const othersSeeNoResponse = [owner, consultant].map(page => clientRelayRead<ClientRelayView>(page, value => questionOf(value, 1)?.status === "no_response_recorded"));
    const recorded = await recordClientNoResponse<NoResponseRequest>(observer, 1, { reason: text.reason, date: today });
    expect(Object.keys(recorded.payload.request).sort()).toEqual(noResponseKeys);
    expect(recorded.payload.request).toEqual({
      command_id: commandId, topic_id: topic, question: 1, relay: 2, checked_on_micros: utcMidnight(today), reason: text.reason,
    });
    expect(Object.keys(recorded.result).sort()).toEqual(noResponseResultKeys);
    expect(recorded.result).toMatchObject({ question: 1, no_response: 1 });
    await expect(clientQuestion(observer, 1).locator("#client-question-1-no-response-result"))
      .toHaveText("No response recorded for question 1 after relay 2. It is not an answer, an agreement or an acceptance.");
    await Promise.all(othersSeeNoResponse);

    // All three screens: question 1 has a recorded no response for relay 2 and stays unconfirmed by client.
    for (const page of fixture.pages) {
      const q1 = clientQuestion(page, 1);
      await expect(q1).toHaveAttribute("data-question-status", "no_response_recorded", live);
      await expect(q1.locator("#client-question-1-status")).toHaveText(noAnswer);
      await expect(q1.locator("#client-question-1-unconfirmed")).toHaveText(clientUnconfirmed);
      await expect(q1.locator("#client-question-1-stage")).toHaveText(stageNoResponse);
      const relays = q1.locator("ul#client-question-1-relays > li");
      await expect(relays).toHaveCount(1);
      await expect(relays).toHaveAttribute("id", "client-question-relay-2");
      await expect(relays.locator("#client-question-relay-2-source")).toHaveText(`Relay 2: relayed by ${CONSULTANT} · Meeting · relayed on ${yesterday} UTC`);
      const noResponses = q1.locator("ul#client-question-1-no-responses > li");
      await expect(noResponses).toHaveCount(1);
      await expect(noResponses).toHaveAttribute("id", "client-question-no-response-1");
      await expect(noResponses).toHaveAttribute("data-record-kind", "no_response_recorded");
      await expect(noResponses.locator("#client-question-no-response-1-kind")).toHaveText(noResponseKind);
      await expect(noResponses.locator("p#client-question-no-response-1-reason")).toHaveText(text.reason);
      await expect(noResponses.locator("#client-question-no-response-1-source")).toHaveText(checkedLine(today, 2, OBSERVER, a0));
      // Positive control first: question 2 (relayed) offers the no-response form; question 1 (no response recorded) does not, but still offers a relay.
      await expect(disclosure(clientQuestion(page, 2), clientNoResponseForm(2))).toHaveCount(1);
      await expect(disclosure(q1, clientNoResponseForm(1))).toHaveCount(0);
      await expect(disclosure(q1, clientRelayForm(1))).toHaveCount(1);
      await clientRelayAt(page, a0);
    }

    // Every member reads the same JSON apart from its read time, with exact key sets and no identifiers.
    const reads: ClientRelayView[] = [];
    for (const page of fixture.pages) reads.push(await reloadClientRelay<ClientRelayView>(page));
    for (const read of reads) {
      expect({ ...read, read_at_micros: 0 }).toEqual({ ...reads[0], read_at_micros: 0 });
      expect(JSON.stringify(read).split(unique).join("")).not.toMatch(uuid);
    }
    const [read] = reads;
    expect(read.topic_version).toBe(a0);
    expect(read.questions.map(question => [question.question, question.status])).toEqual([[3, "no_answer_recorded"], [2, "relayed"], [1, "no_response_recorded"]]);
    expect(Object.keys(questionOf(read, 3)!).sort()).toEqual(questionKeys);
    expect(Object.keys(questionOf(read, 2)!).sort()).toEqual(relayedQuestionKeys);
    expect(Object.keys(questionOf(read, 1)!).sort()).toEqual(answeredQuestionKeys);
    for (const question of read.questions) {
      for (const relay of question.relays ?? []) expect(Object.keys(relay).sort()).toEqual(relayReadKeys);
      for (const noResponse of question.no_responses ?? []) expect(Object.keys(noResponse).sort()).toEqual(noResponseReadKeys);
    }
    expect(questionOf(read, 2)!.relays).toEqual([
      { relay: 1, channel: "email", relayed_on_micros: utcMidnight(old), relayer: OWNER, topic_version: a0, recorded_at_micros: expect.any(Number) },
    ]);
    expect(questionOf(read, 1)!.relays).toEqual([
      { relay: 2, channel: "meeting", relayed_on_micros: utcMidnight(yesterday), relayer: CONSULTANT, topic_version: a0, recorded_at_micros: expect.any(Number) },
    ]);
    expect(questionOf(read, 1)!.no_responses).toEqual([{
      no_response: 1, relay: 2, checked_on_micros: utcMidnight(today), reason: text.reason, recorder: OBSERVER, topic_version: a0, recorded_at_micros: expect.any(Number),
    }]);
    // Positive control: the same helper must find the complete multiline
    // reason in the member's decoded no-response history.
    expect(text.reason).toContain("\n");
    expect(containsJsonString(questionOf(read, 1)!.no_responses, text.reason)).toBe(true);
    for (const page of [owner, consultant]) {
      await expect.poll(async () => (await events(page)).filter(entry => entry.notification.topic_id === topic).length, live).toBe(3);
      const recordedNotifications = (await events(page)).filter(entry => entry.notification.topic_id === topic);
      expect(recordedNotifications).toHaveLength(3);
      expect([...new Set(recordedNotifications.map(entry => entry.notification.kind))]).toEqual(["client_relay"]);
      for (const entry of recordedNotifications) expect(Object.keys(entry.notification).sort()).toEqual(notificationKeys);
      const probed = await events(page);
      for (const secret of Object.values(text)) expect(containsJsonString(probed, secret)).toBe(false);
    }
    const before = read.questions;

    // The topic did not move: the owner's fresh S-02 shows the baseline line.
    await openWorkbench(owner, topic);
    await expect(topicLine(owner)).toHaveText(baseLine);
    await openWorkbench(observer, topic);
    await openWorkbench(consultant, topic);

    // The team agrees and officializes; official version 1 is current.
    const flow = await agreeOnWording(fixture, "Agree");
    const a = flow.topicVersion;
    await openPreview(observer);
    const { response: officialized } = await officialize(observer);
    expect(officialized.ok(), await officialized.text()).toBe(true);
    for (const page of fixture.pages) await expect(page.locator("#decision-official-status")).toHaveText(statusLine(1, a), live);
    await expect(topicLine(owner)).toHaveText(new RegExp(`Topic v${a}$`), live);
    const agreedLine = await topicLine(owner).innerText();
    await openOfficialView(owner);
    await expect(officialContent(owner).locator("#official-current-heading")).toHaveText("Official version 1 (current)");

    // S-11 is unchanged for everyone: the same questions, statuses and history, all three unconfirmed by client.
    const reopened: ClientRelayView[] = [];
    for (const page of fixture.pages) reopened.push((await openClientRelay<ClientRelayView>(page, topic)).value);
    for (const [index, page] of fixture.pages.entries()) {
      expect(reopened[index].questions).toEqual(before);
      expect(reopened[index].topic_version).toBe(a);
      await expect(clientQuestion(page, 1)).toHaveAttribute("data-question-status", "no_response_recorded");
      await expect(clientQuestion(page, 2)).toHaveAttribute("data-question-status", "relayed");
      await expect(clientQuestion(page, 3)).toHaveAttribute("data-question-status", "no_answer_recorded");
      for (const n of [1, 2, 3]) await expect(clientQuestion(page, n).locator(`#client-question-${n}-unconfirmed`)).toHaveText(clientUnconfirmed);
      await expect(clientQuestion(page, 2).locator("#client-question-2-stage")).toHaveText(stageRelayed);
      await expect(clientQuestion(page, 1).locator("ul#client-question-1-no-responses > li")).toHaveCount(1);
    }

    // The question relayed 400 days ago is still only relayed: no record appeared with time, and reading again writes nothing.
    const oldQuestion = questionOf(reopened[0], 2)!;
    expect(oldQuestion.status).toBe("relayed");
    expect("no_responses" in oldQuestion).toBe(false);
    await probe(owner);
    const again = [await reloadClientRelay<ClientRelayView>(owner), await reloadClientRelay<ClientRelayView>(owner)];
    expect(again[0].questions).toEqual(again[1].questions);
    expect(again[1].questions).toEqual(before);
    expect((await events(owner)).filter(entry => entry.notification.topic_id === topic)).toEqual([]);

    // A later client answer changes question 1 to answer_recorded; its relay and no-response history stay.
    await probe(owner);
    await probe(consultant);
    const othersSeeAnswer = [owner, observer].map(page => clientRelayRead<ClientRelayView>(page, value => questionOf(value, 1)?.status === "answer_recorded"));
    const answered = await recordClientAnswer<AnswerRequest>(consultant, 1, { quote: text.quote, speaker: text.speaker, channel: "call", date: today });
    expect(answered.result).toMatchObject({ question: 1, statement: 1 });
    await Promise.all(othersSeeAnswer);
    for (const page of fixture.pages) {
      const q1 = clientQuestion(page, 1);
      await expect(q1).toHaveAttribute("data-question-status", "answer_recorded", live);
      await expect(q1.locator("ul#client-question-1-answers > li")).toHaveCount(1);
      const noResponses = q1.locator("ul#client-question-1-no-responses > li");
      await expect(noResponses).toHaveCount(1);
      await expect(noResponses.locator("#client-question-no-response-1-kind")).toHaveText(noResponseKind);
      await expect(noResponses.locator("p#client-question-no-response-1-reason")).toHaveText(text.reason);
      await expect(noResponses.locator("#client-question-no-response-1-source")).toHaveText(checkedLine(today, 2, OBSERVER, a0));
      // Question 1 has exactly one relay of its own (relay 2); relay 1 belongs to question 2.
      await expect(q1.locator("ul#client-question-1-relays > li")).toHaveCount(1);
      await expect(q1.locator("ul#client-question-1-relays > li")).toHaveAttribute("id", "client-question-relay-2");
      await expect(clientQuestion(page, 2).locator("ul#client-question-2-relays > li")).toHaveCount(1);
      // Positive control first: question 2 is still unconfirmed by client; question 1 no longer has the unconfirmed, stage or no-answer lines.
      await expect(clientQuestion(page, 2).locator("#client-question-2-unconfirmed")).toHaveText(clientUnconfirmed);
      await expect(q1.locator("#client-question-1-unconfirmed")).toHaveCount(0);
      await expect(q1.locator("#client-question-1-stage")).toHaveCount(0);
      await expect(q1.locator("#client-question-1-status")).toHaveCount(0);
    }
    const settled = await reloadClientRelay<ClientRelayView>(observer);
    expect(settled.questions.map(question => [question.question, question.status])).toEqual([[3, "no_answer_recorded"], [2, "relayed"], [1, "answer_recorded"]]);
    expect(questionOf(settled, 1)!.no_responses).toEqual(questionOf(read, 1)!.no_responses);
    expect(questionOf(settled, 1)!.relays).toEqual(questionOf(read, 1)!.relays);

    // Members got content-free `client_relay` notifications for this topic only.
    for (const page of [owner, consultant]) {
      const forTopic = async () => (await events(page)).filter(entry => entry.notification.topic_id === topic);
      await expect.poll(async () => (await forTopic()).filter(entry => entry.notification.kind === "client_relay").length, live).toBeGreaterThanOrEqual(1);
      expect([...new Set((await forTopic()).map(entry => entry.notification.kind))]).toEqual(["client_relay"]);
      for (const entry of await forTopic()) expect(Object.keys(entry.notification).sort()).toEqual(notificationKeys);
      const probed = await events(page);
      for (const secret of Object.values(text)) expect(containsJsonString(probed, secret)).toBe(false);
    }

    // The topic stayed where the agreement left it and official version 1 is current, with no reconsideration.
    await owner.goto(`/topic/${topic}`);
    await ready(owner);
    await expect(topicLine(owner)).toHaveText(agreedLine);
    await openOfficialView(owner);
    const official = officialContent(owner);
    await expect(official.locator("#official-current-heading")).toHaveText("Official version 1 (current)");
    await expect(official.locator("#official-reconsideration")).toHaveCount(0);
    await expect(official.locator("ol#official-reconsiderations")).toHaveCount(0);
  } finally { await fixture.close(); }
});

test("refused relays and no responses write nothing, a no response needs the latest unanswered relay, a stale relay number conflicts, a nonmember cannot tell the topic from an unknown one and a removed member's retry is not found", async ({ browser }) => {
  test.setTimeout(240_000);
  const outside = { topic: "", title: "", ownerId: "" };
  const fixture = await setupDecisionTopic(browser, "client-record-refused", (directory, _topic, unique) => {
    // A topic the consultant is not a member of; the accounts are the same in every seed.
    outside.title = `Client record outside ${unique}`;
    const seeded = seedTopicAccounts(directory, `client-record-outside-${unique}`, {
      owner: OWNER, title: outside.title, purpose: "Keep a topic without the consultant", members: [], related: [{ handle: OWNER, reason: `Owns the outside topic ${unique}` }],
    });
    outside.topic = seeded.topic;
    outside.ownerId = seeded.accountId(OWNER);
  });
  try {
    const [owner, , consultant] = fixture.pages;
    const { topic, unique } = fixture;
    const reason = `The client did not answer the call follow-up ${unique}`;
    const yesterday = utcDay(-1);
    const today = utcDay(0);
    const a = (await openClientRelay<ClientRelayView>(owner, topic)).value.topic_version;
    await openClientRelay<ClientRelayView>(consultant, topic);
    for (const [index, asked] of [`Does the client keep the weekly review ${unique}?`, `Which teams use the pilot first ${unique}?`].entries()) {
      const ownerSees = clientRelayRead<ClientRelayView>(owner, value => value.questions.length === index + 1);
      expect((await poseClientQuestion<PoseRequest>(consultant, asked)).result).toMatchObject({ question: index + 1 });
      await ownerSees;
    }

    // The relay form refuses a missing channel and a malformed date in the browser, without a request.
    const counter = countRelayCommands([owner, consultant]);
    try {
      const relay = await form(clientQuestion(owner, 1), clientRelayForm(1));
      const channel = relay.getByRole("combobox", { name: "Channel", exact: true });
      const relayedOn = relay.getByRole("textbox", { name: "Relayed on (UTC date)", exact: true });
      await relayedOn.fill(yesterday);
      await relay.getByRole("button", { name: "Record relay", exact: true }).click();
      await expect(channel).toHaveAccessibleDescription("Choose the channel.");
      await expect(channel).toHaveAttribute("aria-invalid", "true");
      expect(counter.sent()).toBe(0);
      await channel.selectOption("call");
      await relayedOn.fill("2025-1-3");
      await relay.getByRole("button", { name: "Record relay", exact: true }).click();
      await expect(relayedOn).toHaveAccessibleDescription(relayDate);
      await expect(relayedOn).toHaveAttribute("aria-invalid", "true");
      await expect(channel).not.toHaveAttribute("aria-invalid");
      expect(counter.sent()).toBe(0);
    } finally { counter.stop(); }

    // The owner relays question 1 by call yesterday (relay 1); its request is the template for the refused relays below.
    const consultantSeesRelay = clientRelayRead<ClientRelayView>(consultant, value => questionOf(value, 1)?.status === "relayed");
    const relayReq = await recordClientRelay<RelayRequest>(owner, 1, { channel: "call", date: yesterday });
    expect(relayReq.payload.request).toEqual({ command_id: commandId, topic_id: topic, question: 1, channel: "call", relayed_on_micros: utcMidnight(yesterday) });
    expect(relayReq.result).toMatchObject({ question: 1, relay: 1 });
    await consultantSeesRelay;
    // Positive control first: the relayed question 1 offers the no-response form; question 2, never relayed, does not.
    await expect(disclosure(clientQuestion(consultant, 1), clientNoResponseForm(1))).toHaveCount(1, live);
    await expect(disclosure(clientQuestion(consultant, 2), clientNoResponseForm(2))).toHaveCount(0);

    // The no-response form refuses a leading TAB and a blank reason in the browser, without a request.
    const noResponseCounter = countRelayCommands([owner, consultant]);
    try {
      for (const [input, message] of [["\tNo reply", reasonControl], ["   ", noReason]] as const) {
        const record = await fillClientNoResponse(consultant, 1, { reason: input, date: today });
        await record.getByRole("button", { name: "Record no response", exact: true }).click();
        const box = record.getByRole("textbox", { name: "Reason for recording no response", exact: true });
        await expect(box).toHaveAccessibleDescription(message);
        await expect(box).toHaveAttribute("aria-invalid", "true");
        expect(noResponseCounter.sent()).toBe(0);
      }
    } finally { noResponseCounter.stop(); }

    // The consultant records no response for relay 1 today; its request is the template for the refused no responses below.
    const ownerSeesNoResponse = clientRelayRead<ClientRelayView>(owner, value => questionOf(value, 1)?.status === "no_response_recorded");
    const noResponseReq = await recordClientNoResponse<NoResponseRequest>(consultant, 1, { reason, date: today });
    expect(noResponseReq.payload.request).toEqual({ command_id: commandId, topic_id: topic, question: 1, relay: 1, checked_on_micros: utcMidnight(today), reason });
    expect(noResponseReq.result).toMatchObject({ question: 1, no_response: 1 });
    await ownerSeesNoResponse;

    // The server refuses every changed request and writes nothing.
    const refuseNoResponse = (change: Partial<NoResponseRequest>) => replay(consultant, noResponseReq.request, freshCommand(noResponseReq.payload, change));
    const refuseRelay = (change: Partial<RelayRequest>) => replay(owner, relayReq.request, freshCommand(relayReq.payload, change));
    // Each request is sent only after the previous refusal returned.
    const refusals: [() => Promise<{ ok: boolean; status: number; text: string }>, string][] = [
      [() => refuseNoResponse({ question: 2, relay: 1 }), notRelayed],
      [() => refuseNoResponse({}), noResponseTwice],
      [() => refuseNoResponse({ reason: "Line\u0007bell" }), reasonControl],
      [() => refuseNoResponse({ reason: "No reply\t" }), reasonControl],
      [() => refuseNoResponse({ checked_on_micros: utcMidnight(today) + 1 }), checkedDate],
      [() => refuseNoResponse({ checked_on_micros: utcMidnight(utcDay(3)) }), checkedLater],
      [() => refuseNoResponse({ relay: 0 }), noSuchRelay],
      [() => refuseNoResponse({ relay: 9 }), noSuchRelay],
      [() => refuseRelay({ question: 9 }), noSuchQuestion],
      [() => refuseRelay({ relayed_on_micros: utcMidnight(utcDay(3)) }), relayedLater],
      [() => refuseRelay({ relayed_on_micros: utcMidnight(yesterday) + 1 }), relayDate],
    ];
    for (const [send, message] of refusals) {
      const refused = await send();
      expect(refused.ok).toBe(false);
      expect(refused.text).toContain(message);
      expect(refused.text).not.toMatch(uuid);
    }
    const untouched = await reloadClientRelay<ClientRelayView>(owner);
    expect(questionOf(untouched, 1)!.relays?.map(item => item.relay)).toEqual([1]);
    expect(questionOf(untouched, 1)!.no_responses?.map(item => item.no_response)).toEqual([1]);
    expect("relays" in questionOf(untouched, 2)!).toBe(false);
    expect("no_responses" in questionOf(untouched, 2)!).toBe(false);

    // The owner relays question 1 again today (relay 2): it is relayed again, no response 1 stays as the history of relay 1.
    const consultantSeesRelay2 = clientRelayRead<ClientRelayView>(consultant, value => questionOf(value, 1)?.status === "relayed");
    const again = await recordClientRelay<RelayRequest>(owner, 1, { channel: "email", date: today });
    expect(again.result).toMatchObject({ question: 1, relay: 2 });
    await consultantSeesRelay2;
    for (const page of [owner, consultant]) {
      const q1 = clientQuestion(page, 1);
      await expect(q1).toHaveAttribute("data-question-status", "relayed", live);
      await expect(q1.locator("#client-question-1-stage")).toHaveText(stageRelayed);
      await expect(q1.locator("ul#client-question-1-relays > li")).toHaveCount(2);
      await expect(q1.locator("ul#client-question-1-no-responses > li")).toHaveCount(1);
      await expect(q1.locator("#client-question-no-response-1-source")).toHaveText(checkedLine(today, 1, CONSULTANT, a));
    }
    await form(clientQuestion(consultant, 1), clientNoResponseForm(1));
    await expect(clientQuestion(consultant, 1).locator("#client-question-1-no-response-help")).toHaveText(noResponseHelp(2));

    // A no response for the earlier relay 1 conflicts; one checked before relay 2 is refused; neither writes.
    const stale = await refuseNoResponse({ relay: 1 });
    expect(stale.ok).toBe(false);
    expect(stale.text).toContain(conflict);
    const early = await refuseNoResponse({ relay: 2, checked_on_micros: utcMidnight(utcDay(-3)) });
    expect(early.ok).toBe(false);
    expect(early.text).toContain(checkedBeforeRelay);
    expect(questionOf(await reloadClientRelay<ClientRelayView>(owner), 1)!.no_responses?.map(item => item.no_response)).toEqual([1]);

    // Once the client's answer is recorded, question 1 still takes a relay but no longer a no response.
    const ownerSeesAnswer = clientRelayRead<ClientRelayView>(owner, value => questionOf(value, 1)?.status === "answer_recorded");
    const answered = await recordClientAnswer<AnswerRequest>(consultant, 1, { quote: `Yes, every Monday ${unique}.`, speaker: `Ms. Han, client PM ${unique}`, channel: "email", date: today });
    expect(answered.result).toMatchObject({ question: 1, statement: 1 });
    await ownerSeesAnswer;
    for (const page of [owner, consultant]) {
      const q1 = clientQuestion(page, 1);
      await expect(q1).toHaveAttribute("data-question-status", "answer_recorded", live);
      await expect(disclosure(q1, clientRelayForm(1))).toHaveCount(1);
      await expect(disclosure(q1, clientNoResponseForm(1))).toHaveCount(0);
    }
    const afterAnswer = await refuseNoResponse({ relay: 2, checked_on_micros: utcMidnight(today) });
    expect(afterAnswer.ok).toBe(false);
    expect(afterAnswer.text).toContain(alreadyAnswered);
    expect(questionOf(await reloadClientRelay<ClientRelayView>(owner), 1)!.no_responses?.map(item => item.no_response)).toEqual([1]);

    // A topic the consultant is not a member of answers both commands like an unknown topic.
    const unknownNoResponse = await refuseNoResponse({ topic_id: randomUUID() });
    for (const [foreign, unknown] of [
      [await replay(consultant, relayReq.request, freshCommand(relayReq.payload, { topic_id: outside.topic })), await replay(consultant, relayReq.request, freshCommand(relayReq.payload, { topic_id: randomUUID() }))],
      [await refuseNoResponse({ topic_id: outside.topic }), unknownNoResponse],
    ]) {
      expect(foreign.ok).toBe(false);
      expect(foreign.text).toContain("not found");
      expect(foreign).toEqual(unknown);
      expect(foreign.text).not.toContain(outside.topic);
    }
    await noLeaks(consultant, [outside.title]);

    // Replay is authorized first: once the consultant is removed, their original no-response request is `not found`, not its receipt.
    run(["admin", "topic-member", "remove", "--topic", topic, "--actor-id", outside.ownerId, "--member-handle", CONSULTANT]);
    await expect(consultant.getByRole("alert").filter({ hasText: /^Topic unavailable$/ })).toBeVisible(cliLive);
    await expect(consultant.locator("section#client-questions")).toHaveCount(0);
    await noLeaks(consultant, [reason]);
    const revoked = await replay(consultant, noResponseReq.request, noResponseReq.payload);
    expect(revoked.ok).toBe(false);
    expect(revoked.text).toContain("not found");
    expect(revoked).toEqual(unknownNoResponse);
    await expect(clientQuestion(owner, 1).locator("#client-question-no-response-1-source")).toHaveText(/recorded by a former member at Topic v\d+ · .+ UTC$/, cliLive);
    const final = await reloadClientRelay<ClientRelayView>(owner);
    expect(questionOf(final, 1)!.no_responses?.map(item => [item.no_response, item.recorder])).toEqual([[1, formerMember]]);
    expect(questionOf(final, 1)!.relays?.map(item => [item.relay, item.relayer])).toEqual([[1, OWNER], [2, OWNER]]);
  } finally { await fixture.close(); }
});

test("a relay and a no response whose responses are lost are confirmed by resending their exact requests after a live update and Reload, recording each once, even after the no-response form is gone", async ({ browser }) => {
  test.setTimeout(240_000);
  const fixture = await setupDecisionTopic(browser, "client-record-lost", () => {});
  try {
    const [owner, , consultant] = fixture.pages;
    const { topic, unique } = fixture;
    const reason = `The client has not replied to the email ${unique}`;
    const yesterday = utcDay(-1);
    const today = utcDay(0);

    // The owner's freshly loaded S-02 is the topic version baseline.
    await ready(owner);
    const versionLine = await topicLine(owner).innerText();
    const a = Number(versionLine.match(/Topic v(\d+)$/)![1]);
    await openClientRelay<ClientRelayView>(owner, topic);
    await openClientRelay<ClientRelayView>(consultant, topic);
    const ownerSeesQuestion = clientRelayRead<ClientRelayView>(owner, value => value.questions.length === 1);
    expect((await poseClientQuestion<PoseRequest>(consultant, `Does the client keep the weekly review ${unique}?`)).result).toMatchObject({ question: 1 });
    await ownerSeesQuestion;

    // The relay commits but its response is lost.
    const lostRelay = await loseNextResponse(owner, "record_client_question_relayed");
    const consultantSeesRelay = clientRelayRead<ClientRelayView>(consultant, value => questionOf(value, 1)?.relays?.length === 1);
    const relay = await fillClientRelay(owner, 1, { channel: "email", date: yesterday });
    await relay.getByRole("button", { name: "Record relay", exact: true }).click();
    const relayError = clientQuestion(owner, 1).locator("#client-question-1-relay-error");
    await expect(relayError).toHaveText(clientRelayUnknown);
    await expect(relayError).toHaveAttribute("role", "alert");
    const lost = lostRelay();
    const lostBody = JSON.parse(lost.body) as { request: RelayRequest };
    expect(lostBody.request).toEqual({ command_id: commandId, topic_id: topic, question: 1, channel: "email", relayed_on_micros: utcMidnight(yesterday) });
    const lostResult = JSON.parse(lost.text) as ClientQuestionRelayedResult;
    expect(Object.keys(lostResult).sort()).toEqual(relayResultKeys);
    expect(lostResult).toMatchObject({ question: 1, relay: 1 });
    await consultantSeesRelay;

    // Both screens show relay 1 live. The consultant's question 1 offers all three forms; the owner's offers none, only the recovery.
    for (const page of [owner, consultant]) await expect(clientQuestion(page, 1).locator("ul#client-question-1-relays > li#client-question-relay-1")).toBeVisible(live);
    for (const name of [clientRelayForm(1), clientNoResponseForm(1), answerForm(1)]) await expect(disclosure(clientQuestion(consultant, 1), name)).toHaveCount(1, live);
    const relayRecovery = clientQuestion(owner, 1).getByRole("button", { name: "Record relay again to confirm", exact: true });
    await expect(relayRecovery).toHaveAttribute("id", "client-question-1-relay-recovery");
    await expect(clientQuestion(owner, 1).locator("#client-question-1-relay-recovery-reason")).toHaveText(relayRecoveryReason);
    await expect(relayRecovery).toHaveAccessibleDescription(relayRecoveryReason);
    await expect(relayError).toHaveText(clientRelayUnknown);
    for (const name of [clientRelayForm(1), clientNoResponseForm(1), answerForm(1)]) await expect(disclosure(clientQuestion(owner, 1), name)).toHaveCount(0);

    // Reload keeps the retained request; the recovery resends it unchanged and gets the original receipt.
    expect(questionOf(await reloadClientRelay<ClientRelayView>(owner), 1)!.relays?.map(item => item.relay)).toEqual([1]);
    await expect(relayRecovery).toBeEnabled();
    const [relayReceipt] = await Promise.all([
      owner.waitForResponse(candidate => candidate.request().method() === "POST" && candidate.url().includes("record_client_question_relayed")),
      relayRecovery.click(),
    ]);
    expect(relayReceipt.ok(), await relayReceipt.text()).toBe(true);
    expect(relayReceipt.request().postData()).toBe(lost.body);
    const confirmed = await relayReceipt.json() as ClientQuestionRelayedResult;
    expect({ question: confirmed.question, relay: confirmed.relay }).toEqual({ question: lostResult.question, relay: lostResult.relay });
    const relayLine = clientQuestion(owner, 1).locator("#client-question-1-relay-result");
    await expect(relayLine).toHaveText(relayResult(1, 1));
    await expect(relayLine).toHaveAttribute("role", "status");
    await expect(relayLine).toBeFocused();
    await expect(relayRecovery).toHaveCount(0);
    await expect(relayError).toHaveCount(0);
    expect(questionOf(await reloadClientRelay<ClientRelayView>(owner), 1)!.relays?.map(item => item.relay)).toEqual([1]);
    await expect(clientQuestion(owner, 1).locator("ul#client-question-1-relays > li")).toHaveCount(1);

    // The no response commits but its response is lost.
    const lostNoResponse = await loseNextResponse(consultant, "record_client_no_response");
    const ownerSeesNoResponse = clientRelayRead<ClientRelayView>(owner, value => questionOf(value, 1)?.status === "no_response_recorded");
    const record = await fillClientNoResponse(consultant, 1, { reason, date: today });
    await record.getByRole("button", { name: "Record no response", exact: true }).click();
    const noResponseError = clientQuestion(consultant, 1).locator("#client-question-1-no-response-error");
    await expect(noResponseError).toHaveText(clientRelayUnknown);
    await expect(noResponseError).toHaveAttribute("role", "alert");
    const lostRecord = lostNoResponse();
    const lostRecordBody = JSON.parse(lostRecord.body) as { request: NoResponseRequest };
    expect(lostRecordBody.request).toEqual({ command_id: commandId, topic_id: topic, question: 1, relay: 1, checked_on_micros: utcMidnight(today), reason });
    const lostRecordResult = JSON.parse(lostRecord.text) as ClientNoResponseResult;
    expect(Object.keys(lostRecordResult).sort()).toEqual(noResponseResultKeys);
    expect(lostRecordResult).toMatchObject({ question: 1, no_response: 1 });
    await ownerSeesNoResponse;

    // The live update makes question 1 `no_response_recorded`, so its no-response form is gone, yet the recovery stays, also after Reload.
    await expect(clientQuestion(owner, 1).locator("li#client-question-no-response-1")).toBeVisible(live);
    await expect(clientQuestion(consultant, 1)).toHaveAttribute("data-question-status", "no_response_recorded", live);
    const noResponseRecovery = clientQuestion(consultant, 1).getByRole("button", { name: "Record no response again to confirm", exact: true });
    await expect(noResponseRecovery).toHaveAttribute("id", "client-question-1-no-response-recovery");
    await expect(noResponseRecovery).toHaveAccessibleDescription(noResponseRecoveryReason);
    await expect(disclosure(clientQuestion(consultant, 1), clientNoResponseForm(1))).toHaveCount(0);
    expect(questionOf(await reloadClientRelay<ClientRelayView>(consultant), 1)!.no_responses?.map(item => item.no_response)).toEqual([1]);
    await expect(clientQuestion(consultant, 1)).toHaveAttribute("data-question-status", "no_response_recorded");
    await expect(noResponseRecovery).toBeVisible();
    await expect(noResponseError).toHaveText(clientRelayUnknown);
    await expect(noResponseRecovery).toBeEnabled();
    const [noResponseReceipt] = await Promise.all([
      consultant.waitForResponse(candidate => candidate.request().method() === "POST" && candidate.url().includes("record_client_no_response")),
      noResponseRecovery.click(),
    ]);
    expect(noResponseReceipt.ok(), await noResponseReceipt.text()).toBe(true);
    expect(noResponseReceipt.request().postData()).toBe(lostRecord.body);
    const confirmedRecord = await noResponseReceipt.json() as ClientNoResponseResult;
    expect({ question: confirmedRecord.question, no_response: confirmedRecord.no_response }).toEqual({ question: 1, no_response: 1 });
    const noResponseLine = clientQuestion(consultant, 1).locator("#client-question-1-no-response-result");
    await expect(noResponseLine).toHaveText(noResponseResult(1, 1));
    await expect(noResponseLine).toHaveAttribute("role", "status");
    await expect(noResponseLine).toBeFocused();
    await expect(noResponseRecovery).toHaveCount(0);
    await expect(noResponseError).toHaveCount(0);
    expect(questionOf(await reloadClientRelay<ClientRelayView>(consultant), 1)!.no_responses?.map(item => item.no_response)).toEqual([1]);
    await expect(clientQuestion(consultant, 1).locator("ul#client-question-1-no-responses > li")).toHaveCount(1);

    // The original requests return their first receipts and record nothing twice.
    const repeatedRelay = await replay(owner, lost.request, lostBody);
    expect(repeatedRelay.ok, repeatedRelay.text).toBe(true);
    expect(JSON.parse(repeatedRelay.text)).toMatchObject({ question: 1, relay: 1 });
    const repeatedRecord = await replay(consultant, lostRecord.request, lostRecordBody);
    expect(repeatedRecord.ok, repeatedRecord.text).toBe(true);
    expect(JSON.parse(repeatedRecord.text)).toMatchObject({ question: 1, no_response: 1 });
    const final = await reloadClientRelay<ClientRelayView>(owner);
    expect(questionOf(final, 1)!.relays?.map(item => item.relay)).toEqual([1]);
    expect(questionOf(final, 1)!.no_responses?.map(item => item.no_response)).toEqual([1]);
    expect(questionOf(final, 1)!.status).toBe("no_response_recorded");

    // A reason drafted for relay 2 stays bound to it even if relay 3 arrives
    // live before the first submit; Reload alone must not replace that baseline.
    const seesSecondRelay = clientRelayRead<ClientRelayView>(consultant, value => questionOf(value, 1)?.relays?.at(-1)?.relay === 2);
    await recordClientRelay<RelayRequest>(owner, 1, { channel: "email", date: today });
    await seesSecondRelay;
    const staleReason = `${reason} after the second relay`;
    await fillClientNoResponse(consultant, 1, { reason: staleReason, date: today });
    const seesThirdRelay = clientRelayRead<ClientRelayView>(consultant, value => questionOf(value, 1)?.relays?.at(-1)?.relay === 3);
    await recordClientRelay<RelayRequest>(owner, 1, { channel: "call", date: today });
    await seesThirdRelay;
    await reloadClientRelay<ClientRelayView>(consultant);
    const staleForm = await form(clientQuestion(consultant, 1), clientNoResponseForm(1));
    await expect(staleForm.getByRole("textbox", { name: "Reason for recording no response", exact: true })).toHaveValue(staleReason);
    const [staleResponse] = await Promise.all([
      consultant.waitForResponse(candidate => candidate.request().method() === "POST" && candidate.url().includes("record_client_no_response")),
      staleForm.getByRole("button", { name: "Record no response", exact: true }).click(),
    ]);
    expect(staleResponse.ok()).toBe(false);
    expect(await staleResponse.text()).toContain(conflict);
    const staleRequest = staleResponse.request().postDataJSON() as { request: NoResponseRequest };
    expect(staleRequest.request.relay).toBe(2);
    await expect(clientQuestion(consultant, 1).locator("#client-question-1-no-response-error")).toHaveText(
      "Not recorded: the topic or the client relay changed. Reload the client relay and try again.",
    );
    expect(questionOf(await reloadClientRelay<ClientRelayView>(consultant), 1)!.no_responses?.map(item => item.no_response)).toEqual([1]);
    const latestRecord = await recordClientNoResponse<NoResponseRequest>(consultant, 1, { reason: staleReason, date: today });
    expect(latestRecord.payload.request.relay).toBe(3);
    expect(latestRecord.payload.request.command_id).not.toBe(staleRequest.request.command_id);
    expect(latestRecord.result).toMatchObject({ question: 1, no_response: 2 });

    // Relays and no responses do not move the topic.
    for (const page of [owner, consultant]) await clientRelayAt(page, a);
    await owner.goto(`/topic/${topic}`);
    await ready(owner);
    await expect(topicLine(owner)).toHaveText(versionLine);
  } finally { await fixture.close(); }
});
