import { randomUUID } from "node:crypto";
import { expect, test } from "@playwright/test";
import type { Page, Request } from "@playwright/test";
import {
  agreeOnWording, alreadyAnswered, checkedBeforeRelay, clientAnswerFormName as answerForm, clientNoResponseForm, clientQuestion, clientRelay, clientRelayAt, clientRelayForm, clientRelayRead,
  clientUnconfirmed, cliLive, commandId, confirmEarlierFirst, conflict, containsJsonString, countPosts, disclosureText, escape, events, fillClientNoResponse, fillClientRelay,
  expectFormOutcome, expectFormStatus, form, formOpener, formRegion, formRejected, formUnknown, freshCommand, live, loseNextResponse, noLeaks, noResponseKind, noResponseResult,
  noResponseTwice, noSuchRelay, notificationKeys, notRelayed, notSubmitted, officialContent, officialize, openClientRelay, openOfficialView, openPreview, openTopic, openWorkbench,
  poseClientQuestion, probe, readyDecision, reasonControl, recordClientAnswer, recordClientNoResponse, recordClientRelay, relayedKind, relayHistory, relayHistoryOf, relayResult,
  relaySubmit, reloadClientRelay, replay, run, seedTopicAccounts, setupDecisionTopic, stageKept, stageNoResponse, stageRelayed, statusLine, topicLine, topicRevoked, utcDay,
  utcMidnight, uuid, expectUnknownTarget, refusalCode,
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

// Exact S-11 strings (crates/web/src/i18n/en.rs, crates/domain/src/client_relay.rs, crates/application/src/services/client_relay.rs).
const noAnswer = "No client answer recorded";
const unconfirmedHelp = "A question stays unconfirmed by client until a client answer is recorded for it. Relaying it, a recorded no response, time passing, team agreement and officialization never confirm it.";
const relayHelp = "Record only that a topic member passed this question to the client, how and on which day. Nothing is sent from here. Relaying is not an answer: the question stays unconfirmed by client until a client answer is recorded. Your handle is shown as the member who relayed it.";
const noResponseHelp = (r: number) =>
  `Record only that the client has not responded to the latest relay of this question (relay ${r}). Nothing records this on its own: no deadline or elapsed time does. A recorded no response is not an answer, an agreement or an acceptance, and a later client answer can still be recorded. Your handle is shown as the recorder, and the record is visible to every topic member.`;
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

    // The owner's freshly loaded decision area is the topic version baseline (its header line); then all three members open S-11.
    await readyDecision(owner);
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
    await expect(formRegion(owner, "client-question-2-relay").locator("#client-question-2-relay-note")).toHaveText(relayHelp);
    const othersSeeRelay = [observer, consultant].map(page => clientRelayRead<ClientRelayView>(page, value => questionOf(value, 2)?.status === "relayed"));
    const relayed = await recordClientRelay<RelayRequest>(owner, 2, { channel: "email", date: old });
    expect(Object.keys(relayed.payload.request).sort()).toEqual(relayKeys);
    expect(relayed.payload.request).toEqual({ command_id: commandId, topic_id: topic, question: 2, channel: "email", relayed_on_micros: utcMidnight(old) });
    expect(Object.keys(relayed.result).sort()).toEqual(relayResultKeys);
    expect(relayed.result).toMatchObject({ question: 2, relay: 1 });
    await expectFormOutcome(owner, "client-question-2-relay", "Relay 1 recorded for question 2.");
    await expect(clientQuestion(owner, 2).locator("li#client-question-relay-1")).toBeFocused();
    await Promise.all(othersSeeRelay);

    // All three screens: question 2 is relayed and still unconfirmed by client, its relay record on demand; question 3 is kept and was never relayed.
    for (const page of fixture.pages) {
      const q2 = clientQuestion(page, 2);
      await expect(q2).toHaveAttribute("data-question-status", "relayed", live);
      await expect(q2.locator("#client-question-2-status")).toHaveText(noAnswer);
      await expect(q2.locator("#client-question-2-status")).toHaveAttribute("data-record-kind", "no_answer_recorded");
      await expect(q2.locator("#client-question-2-unconfirmed")).toHaveText(clientUnconfirmed);
      await expect(q2.locator("#client-question-2-unconfirmed")).toHaveAttribute("data-record-kind", "client_unconfirmed");
      await expect(q2.locator("#client-question-2-stage")).toHaveText(stageRelayed);
      await expect(disclosureText(relayHistoryOf(page, 2))).toHaveText("Relay records (1)");
      await relayHistory(page, 2);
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
      // Positive control first: question 2 has its relay history; question 3 has no relay list and no history at all.
      await expect(q3.locator("#client-question-3-relays")).toHaveCount(0);
      await expect(relayHistoryOf(page, 3)).toHaveCount(0);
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
    await expect(formRegion(observer, "client-question-1-no-response").locator("#client-question-1-no-response-note")).toHaveText(noResponseHelp(2));
    const othersSeeNoResponse = [owner, consultant].map(page => clientRelayRead<ClientRelayView>(page, value => questionOf(value, 1)?.status === "no_response_recorded"));
    const recorded = await recordClientNoResponse<NoResponseRequest>(observer, 1, { reason: text.reason, date: today });
    expect(Object.keys(recorded.payload.request).sort()).toEqual(noResponseKeys);
    expect(recorded.payload.request).toEqual({
      command_id: commandId, topic_id: topic, question: 1, relay: 2, checked_on_micros: utcMidnight(today), reason: text.reason,
    });
    expect(Object.keys(recorded.result).sort()).toEqual(noResponseResultKeys);
    expect(recorded.result).toMatchObject({ question: 1, no_response: 1 });
    await expectFormOutcome(observer, "client-question-1-no-response", "No response recorded for question 1 after relay 2. It is not an answer, an agreement or an acceptance.");
    await expect(clientQuestion(observer, 1).locator("li#client-question-no-response-1")).toBeFocused();
    await Promise.all(othersSeeNoResponse);

    // All three screens: question 1 has a recorded no response for relay 2 and stays unconfirmed by client; both records are on demand.
    for (const page of fixture.pages) {
      const q1 = clientQuestion(page, 1);
      await expect(q1).toHaveAttribute("data-question-status", "no_response_recorded", live);
      await expect(q1.locator("#client-question-1-status")).toHaveText(noAnswer);
      await expect(q1.locator("#client-question-1-unconfirmed")).toHaveText(clientUnconfirmed);
      await expect(q1.locator("#client-question-1-stage")).toHaveText(stageNoResponse);
      await expect(disclosureText(relayHistoryOf(page, 1))).toHaveText("Relay records (2)");
      await relayHistory(page, 1);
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
      // Positive control first: question 2 (relayed) offers the no-response opener; question 1 (no response recorded) does not, but still offers a relay.
      await expect(formOpener(clientQuestion(page, 2), clientNoResponseForm(2))).toHaveCount(1);
      await expect(formOpener(q1, clientNoResponseForm(1))).toHaveCount(0);
      await expect(formOpener(q1, clientRelayForm(1))).toHaveCount(1);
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

    // The topic did not move: the owner's fresh decision area shows the baseline line.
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
      await relayHistory(page, 1);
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
    await openTopic(owner, topic);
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

    // The relay form reports a missing channel, then a malformed date, in the browser, at once with the count of problems and the focus on the
    // field, without a request.
    const counter = countRelayCommands([owner, consultant]);
    try {
      const relay = await form(clientQuestion(owner, 1), clientRelayForm(1));
      const channel = relay.getByRole("combobox", { name: "Channel", exact: true });
      const relayedOn = relay.getByRole("textbox", { name: "Relayed on (UTC date)", exact: true });
      await relayedOn.fill(yesterday);
      await relay.getByRole("button", { name: "Record relay", exact: true }).click();
      await expectFormStatus(owner, "client-question-1-relay", notSubmitted(1));
      await expect(channel).toHaveAccessibleDescription("Choose the channel.");
      await expect(channel).toHaveAttribute("aria-invalid", "true");
      await expect(channel).toBeFocused();
      expect(counter.sent()).toBe(0);
      await channel.selectOption("call");
      await relayedOn.fill("2025-1-3");
      await relay.getByRole("button", { name: "Record relay", exact: true }).click();
      await expectFormStatus(owner, "client-question-1-relay", notSubmitted(1));
      await expect(relayedOn).toHaveAccessibleDescription(relayDate);
      await expect(relayedOn).toHaveAttribute("aria-invalid", "true");
      await expect(relayedOn).toBeFocused();
      await expect(channel).not.toHaveAttribute("aria-invalid");
      expect(counter.sent()).toBe(0);
    } finally { counter.stop(); }

    // The owner relays question 1 by call yesterday (relay 1); its request is the template for the refused relays below.
    const consultantSeesRelay = clientRelayRead<ClientRelayView>(consultant, value => questionOf(value, 1)?.status === "relayed");
    const relayReq = await recordClientRelay<RelayRequest>(owner, 1, { channel: "call", date: yesterday });
    expect(relayReq.payload.request).toEqual({ command_id: commandId, topic_id: topic, question: 1, channel: "call", relayed_on_micros: utcMidnight(yesterday) });
    expect(relayReq.result).toMatchObject({ question: 1, relay: 1 });
    await consultantSeesRelay;
    // Positive control first: the relayed question 1 offers the no-response opener; question 2, never relayed, does not.
    await expect(formOpener(clientQuestion(consultant, 1), clientNoResponseForm(1))).toHaveCount(1, live);
    await expect(formOpener(clientQuestion(consultant, 2), clientNoResponseForm(2))).toHaveCount(0);

    // The no-response form reports a leading TAB and a blank reason in the browser, with the count of problems and the focus on the reason,
    // without a request.
    const noResponseCounter = countRelayCommands([owner, consultant]);
    try {
      for (const [input, message] of [["\tNo reply", reasonControl], ["   ", noReason]] as const) {
        const record = await fillClientNoResponse(consultant, 1, { reason: input, date: today });
        await record.getByRole("button", { name: "Record no response", exact: true }).click();
        const box = record.getByRole("textbox", { name: "Reason for recording no response", exact: true });
        await expectFormStatus(consultant, "client-question-1-no-response", notSubmitted(1));
        await expect(box).toHaveAccessibleDescription(message);
        await expect(box).toHaveAttribute("aria-invalid", "true");
        await expect(box).toBeFocused();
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
    const refusals: [() => Promise<{ ok: boolean; status: number; text: string }>, unknown][] = [
      [() => refuseNoResponse({ question: 2, relay: 1 }), "QuestionNotRelayed"],
      [() => refuseNoResponse({}), "NoResponseRecorded"],
      [() => refuseNoResponse({ reason: "Line\u0007bell" }), { ControlCharacters: {"field": "ClientNoResponseReason"} }],
      [() => refuseNoResponse({ reason: "No reply\t" }), { ControlCharacters: {"field": "ClientNoResponseReason"} }],
      [() => refuseNoResponse({ checked_on_micros: utcMidnight(today) + 1 }), { DateFormat: {"field": "ClientCheckedOn"} }],
      [() => refuseNoResponse({ checked_on_micros: utcMidnight(utcDay(3)) }), "ClientCheckedInFuture"],
      [() => refuseNoResponse({ relay: 0 }), "NoSuchRelay"],
      [() => refuseNoResponse({ relay: 9 }), "NoSuchRelay"],
      [() => refuseRelay({ question: 9 }), "NoSuchClientQuestion"],
      [() => refuseRelay({ relayed_on_micros: utcMidnight(utcDay(3)) }), "ClientRelayedInFuture"],
      [() => refuseRelay({ relayed_on_micros: utcMidnight(yesterday) + 1 }), { DateFormat: {"field": "ClientRelayedOn"} }],
    ];
    for (const [send, message] of refusals) {
      const refused = await send();
      expect(refused.ok).toBe(false);
      expect(refusalCode(refused.text)).toEqual(message);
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
      await expect(disclosureText(relayHistoryOf(page, 1))).toHaveText("Relay records (3)", live);
      await relayHistory(page, 1);
      await expect(q1.locator("ul#client-question-1-relays > li")).toHaveCount(2);
      await expect(q1.locator("ul#client-question-1-no-responses > li")).toHaveCount(1);
      await expect(q1.locator("#client-question-no-response-1-source")).toHaveText(checkedLine(today, 1, CONSULTANT, a));
    }
    await form(clientQuestion(consultant, 1), clientNoResponseForm(1));
    await expect(formRegion(consultant, "client-question-1-no-response").locator("#client-question-1-no-response-note")).toHaveText(noResponseHelp(2));

    // A no response for the earlier relay 1 conflicts; one checked before relay 2 is refused; neither writes.
    const stale = await refuseNoResponse({ relay: 1 });
    expect(stale.ok).toBe(false);
    expect(refusalCode(stale.text)).toEqual("ContextChanged");
    const early = await refuseNoResponse({ relay: 2, checked_on_micros: utcMidnight(utcDay(-3)) });
    expect(early.ok).toBe(false);
    expect(refusalCode(early.text)).toEqual("ClientCheckedBeforeRelay");
    expect(questionOf(await reloadClientRelay<ClientRelayView>(owner), 1)!.no_responses?.map(item => item.no_response)).toEqual([1]);

    // Once the client's answer is recorded, question 1 still takes a relay but no longer a no response.
    const ownerSeesAnswer = clientRelayRead<ClientRelayView>(owner, value => questionOf(value, 1)?.status === "answer_recorded");
    const answered = await recordClientAnswer<AnswerRequest>(consultant, 1, { quote: `Yes, every Monday ${unique}.`, speaker: `Ms. Han, client PM ${unique}`, channel: "email", date: today });
    expect(answered.result).toMatchObject({ question: 1, statement: 1 });
    await ownerSeesAnswer;
    for (const page of [owner, consultant]) {
      const q1 = clientQuestion(page, 1);
      await expect(q1).toHaveAttribute("data-question-status", "answer_recorded", live);
      await expect(formOpener(q1, clientRelayForm(1))).toHaveCount(1);
      await expect(formOpener(q1, clientNoResponseForm(1))).toHaveCount(0);
    }
    const afterAnswer = await refuseNoResponse({ relay: 2, checked_on_micros: utcMidnight(today) });
    expect(afterAnswer.ok).toBe(false);
    expect(refusalCode(afterAnswer.text)).toEqual("QuestionAnswered");
    expect(questionOf(await reloadClientRelay<ClientRelayView>(owner), 1)!.no_responses?.map(item => item.no_response)).toEqual([1]);

    // A topic the consultant is not a member of answers both commands like an unknown topic.
    const unknownNoResponse = await refuseNoResponse({ topic_id: randomUUID() });
    for (const [foreign, unknown] of [
      [await replay(consultant, relayReq.request, freshCommand(relayReq.payload, { topic_id: outside.topic })), await replay(consultant, relayReq.request, freshCommand(relayReq.payload, { topic_id: randomUUID() }))],
      [await refuseNoResponse({ topic_id: outside.topic }), unknownNoResponse],
    ]) {
      expect(foreign.ok).toBe(false);
      expectUnknownTarget(foreign.text);
      expect(foreign).toEqual(unknown);
      expect(foreign.text).not.toContain(outside.topic);
    }
    await noLeaks(consultant, [outside.title]);

    // Replay is authorized first: once the consultant is removed, their original no-response request is `not found`, not its receipt.
    run(["admin", "topic-member", "remove", "--topic", topic, "--actor-id", outside.ownerId, "--member-handle", CONSULTANT]);
    await expect(topicRevoked(consultant)).toBeVisible(cliLive);
    await expect(consultant.locator("section#client-questions")).toHaveCount(0);
    await noLeaks(consultant, [reason]);
    const revoked = await replay(consultant, noResponseReq.request, noResponseReq.payload);
    expect(revoked.ok).toBe(false);
    expectUnknownTarget(revoked.text);
    expect(revoked).toEqual(unknownNoResponse);
    await relayHistory(owner, 1);
    await expect(clientQuestion(owner, 1).locator("#client-question-no-response-1-source")).toHaveText(/recorded by a former member at Topic v\d+ · .+ UTC$/, cliLive);
    const final = await reloadClientRelay<ClientRelayView>(owner);
    expect(questionOf(final, 1)!.no_responses?.map(item => [item.no_response, item.recorder])).toEqual([[1, formerMember]]);
    expect(questionOf(final, 1)!.relays?.map(item => [item.relay, item.relayer])).toEqual([[1, OWNER], [2, OWNER]]);
  } finally { await fixture.close(); }
});

test("a relay and a no response whose responses are lost are confirmed by resending their exact requests after a live update and Read again, recording each once, while the question's other forms wait and even after the no-response stage is over", async ({ browser }) => {
  test.setTimeout(240_000);
  const fixture = await setupDecisionTopic(browser, "client-record-lost", () => {});
  try {
    const [owner, , consultant] = fixture.pages;
    const { topic, unique } = fixture;
    const reason = `The client has not replied to the email ${unique}`;
    const yesterday = utcDay(-1);
    const today = utcDay(0);

    // The owner's freshly loaded decision area is the topic version baseline (its header line).
    await readyDecision(owner);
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
    const relayStatus = await expectFormStatus(owner, "client-question-1-relay", formUnknown);
    const lost = lostRelay();
    const lostBody = JSON.parse(lost.body) as { request: RelayRequest };
    expect(lostBody.request).toEqual({ command_id: commandId, topic_id: topic, question: 1, channel: "email", relayed_on_micros: utcMidnight(yesterday) });
    const lostResult = JSON.parse(lost.text) as ClientQuestionRelayedResult;
    expect(Object.keys(lostResult).sort()).toEqual(relayResultKeys);
    expect(lostResult).toMatchObject({ question: 1, relay: 1 });
    await consultantSeesRelay;

    // Both screens show relay 1 live (in the question's relay history). The consultant's question 1 offers all three forms; the owner's keeps its
    // relay form open with the unknown outcome, and its answer and no-response openers wait with their reason beside them, open nothing and send
    // nothing.
    for (const page of [owner, consultant]) {
      await expect(relayHistoryOf(page, 1)).toHaveCount(1, live);
      await relayHistory(page, 1);
      await expect(clientQuestion(page, 1).locator("ul#client-question-1-relays > li#client-question-relay-1")).toBeVisible();
    }
    for (const name of [clientRelayForm(1), clientNoResponseForm(1), answerForm(1)]) {
      const opener = formOpener(clientQuestion(consultant, 1), name);
      await expect(opener).toHaveCount(1, live);
      await expect(opener).not.toHaveAttribute("aria-disabled", "true");
    }
    const relayKept = async () => {
      await expect(formOpener(clientQuestion(owner, 1), clientRelayForm(1))).toHaveAttribute("aria-expanded", "true");
      await expect(formRegion(owner, "client-question-1-relay")).toBeVisible();
      await expectFormStatus(owner, "client-question-1-relay", formUnknown);
      await expect(relay.getByRole("textbox", { name: "Relayed on (UTC date)", exact: true })).toHaveValue(yesterday);
    };
    await relayKept();
    const waiting = { answers: countPosts(owner, "record_client_answer"), noResponses: countPosts(owner, "record_client_no_response") };
    for (const [name, base] of [[answerForm(1), "client-answer-1"], [clientNoResponseForm(1), "client-question-1-no-response"]] as const) {
      const opener = formOpener(clientQuestion(owner, 1), name);
      await expect(opener).toHaveAttribute("aria-disabled", "true");
      await expect(opener).toHaveAccessibleDescription(confirmEarlierFirst);
      await opener.click({ force: true });
      await expect(opener).toHaveAttribute("aria-expanded", "false");
      await expect(formRegion(owner, base)).toBeHidden();
    }
    await expect(clientQuestion(owner, 1).getByText(confirmEarlierFirst, { exact: true })).toHaveCount(2);
    expect([waiting.answers(), waiting.noResponses()]).toEqual([0, 0]);

    // Read again keeps the retained request; the same submission resends it unchanged and gets the original receipt, and the other openers
    // no longer wait.
    expect(questionOf(await reloadClientRelay<ClientRelayView>(owner), 1)!.relays?.map(item => item.relay)).toEqual([1]);
    await relayKept();
    const relayPosted = owner.waitForResponse(candidate => candidate.request().method() === "POST" && candidate.url().includes("record_client_question_relayed"));
    const confirmed = (await relaySubmit<RelayRequest, ClientQuestionRelayedResult>(owner, relay, clientRelayForm(1), "record_client_question_relayed")).result;
    expect((await relayPosted).request().postData()).toBe(lost.body);
    expect({ question: confirmed.question, relay: confirmed.relay }).toEqual({ question: lostResult.question, relay: lostResult.relay });
    await expectFormOutcome(owner, "client-question-1-relay", relayResult(1, 1));
    await expect(clientQuestion(owner, 1).locator("li#client-question-relay-1")).toBeFocused();
    await expect(relayStatus).toHaveCount(0);
    for (const name of [answerForm(1), clientNoResponseForm(1)]) await expect(formOpener(clientQuestion(owner, 1), name)).not.toHaveAttribute("aria-disabled", "true");
    await expect(clientQuestion(owner, 1).getByText(confirmEarlierFirst, { exact: true })).toHaveCount(0);
    expect(questionOf(await reloadClientRelay<ClientRelayView>(owner), 1)!.relays?.map(item => item.relay)).toEqual([1]);
    await expect(clientQuestion(owner, 1).locator("ul#client-question-1-relays > li")).toHaveCount(1);

    // The no response commits but its response is lost.
    const lostNoResponse = await loseNextResponse(consultant, "record_client_no_response");
    const ownerSeesNoResponse = clientRelayRead<ClientRelayView>(owner, value => questionOf(value, 1)?.status === "no_response_recorded");
    const record = await fillClientNoResponse(consultant, 1, { reason, date: today });
    await record.getByRole("button", { name: "Record no response", exact: true }).click();
    const noResponseStatus = await expectFormStatus(consultant, "client-question-1-no-response", formUnknown);
    const lostRecord = lostNoResponse();
    const lostRecordBody = JSON.parse(lostRecord.body) as { request: NoResponseRequest };
    expect(lostRecordBody.request).toEqual({ command_id: commandId, topic_id: topic, question: 1, relay: 1, checked_on_micros: utcMidnight(today), reason });
    const lostRecordResult = JSON.parse(lostRecord.text) as ClientNoResponseResult;
    expect(Object.keys(lostRecordResult).sort()).toEqual(noResponseResultKeys);
    expect(lostRecordResult).toMatchObject({ question: 1, no_response: 1 });
    await ownerSeesNoResponse;

    // The live update makes question 1 `no_response_recorded`, which offers no no-response form, yet the unconfirmed one keeps its opener, form,
    // inputs and unknown outcome, also after Read again.
    await relayHistory(owner, 1);
    await expect(clientQuestion(owner, 1).locator("li#client-question-no-response-1")).toBeVisible(live);
    await expect(clientQuestion(consultant, 1)).toHaveAttribute("data-question-status", "no_response_recorded", live);
    const noResponseKept = async () => {
      await expect(formOpener(clientQuestion(consultant, 1), clientNoResponseForm(1))).toHaveAttribute("aria-expanded", "true");
      await expect(formRegion(consultant, "client-question-1-no-response")).toBeVisible();
      await expectFormStatus(consultant, "client-question-1-no-response", formUnknown);
      await expect(record.getByRole("textbox", { name: "Reason for recording no response", exact: true })).toHaveValue(reason);
      await expect(record.getByRole("button", { name: "Record no response", exact: true })).toBeEnabled();
    };
    await noResponseKept();
    expect(questionOf(await reloadClientRelay<ClientRelayView>(consultant), 1)!.no_responses?.map(item => item.no_response)).toEqual([1]);
    await expect(clientQuestion(consultant, 1)).toHaveAttribute("data-question-status", "no_response_recorded");
    await noResponseKept();
    const noResponsePosted = consultant.waitForResponse(candidate => candidate.request().method() === "POST" && candidate.url().includes("record_client_no_response"));
    const confirmedRecord = (await relaySubmit<NoResponseRequest, ClientNoResponseResult>(consultant, record, clientNoResponseForm(1), "record_client_no_response")).result;
    expect((await noResponsePosted).request().postData()).toBe(lostRecord.body);
    expect({ question: confirmedRecord.question, no_response: confirmedRecord.no_response }).toEqual({ question: 1, no_response: 1 });
    await expectFormOutcome(consultant, "client-question-1-no-response", noResponseResult(1, 1));
    await expect(clientQuestion(consultant, 1).locator("li#client-question-no-response-1")).toBeFocused();
    await expect(formOpener(clientQuestion(consultant, 1), clientNoResponseForm(1))).toHaveCount(0);
    await expect(noResponseStatus).toHaveCount(0);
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

    // A reason drafted for relay 2 stays bound to it even if relay 3 arrives live before the first submit; Read again alone must not replace
    // that baseline. The conflict keeps the inputs until Read again discards the draft; the next draft is pinned to relay 3.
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
    const staleBox = staleForm.getByRole("textbox", { name: "Reason for recording no response", exact: true });
    await expect(staleBox).toHaveValue(staleReason);
    const [staleResponse] = await Promise.all([
      consultant.waitForResponse(candidate => candidate.request().method() === "POST" && candidate.url().includes("record_client_no_response")),
      staleForm.getByRole("button", { name: "Record no response", exact: true }).click(),
    ]);
    expect(staleResponse.ok()).toBe(false);
    expect(refusalCode(await staleResponse.text())).toEqual("ContextChanged");
    const staleRequest = staleResponse.request().postDataJSON() as { request: NoResponseRequest };
    expect(staleRequest.request.relay).toBe(2);
    await expectFormStatus(consultant, "client-question-1-no-response", formRejected(conflict));
    await expect(staleBox).toHaveValue(staleReason);
    expect(questionOf(await reloadClientRelay<ClientRelayView>(consultant), 1)!.no_responses?.map(item => item.no_response)).toEqual([1]);
    await expect(noResponseStatus).toHaveCount(0);
    const latestRecord = await recordClientNoResponse<NoResponseRequest>(consultant, 1, { reason: staleReason, date: today });
    expect(latestRecord.payload.request.relay).toBe(3);
    expect(latestRecord.payload.request.command_id).not.toBe(staleRequest.request.command_id);
    expect(latestRecord.result).toMatchObject({ question: 1, no_response: 2 });

    // Relays and no responses do not move the topic.
    for (const page of [owner, consultant]) await clientRelayAt(page, a);
    await openTopic(owner, topic);
    await expect(topicLine(owner)).toHaveText(versionLine);
  } finally { await fixture.close(); }
});
