import { randomUUID } from "node:crypto";
import { expect, test } from "@playwright/test";
import {
  answerAutomatic, answeredSession, ask, askButton, automaticField, automaticAnswerForm, automaticOpenMark, automaticQuestionItem, automaticQuestionItems, automaticQuestions, automaticRequestOf,
  automaticRunItem, automaticRunItems, automaticSession, events, jobDirectly, jobRefusal, noLeaks, noUnderstanding, openEvidence,
  openMembersFixture, openPrivatePanel, openSession, privateSession, probe, remaining, seedTopicAccounts, signInMembers, startAutomatic, startAutomaticButton,
  workbenchValue,
} from "./support";
import type { Page } from "@playwright/test";
import type { AutomaticPayload, AutomaticSession, ProbeEvent } from "./support";

if (!process.env.IDEAPOT_CLI || [process.env.TRACER_OWNER_PASSWORD, process.env.TRACER_OBSERVER_PASSWORD].some(value => !value)) {
  throw new Error("Set IDEAPOT_CLI and both TRACER account passwords");
}
const questionLimit = Number(process.env.IDEAPOT_QUESTION_LIMIT ?? "10");
if (!Number.isSafeInteger(questionLimit) || questionLimit < 3) throw new Error("Automatic question scenarios require IDEAPOT_QUESTION_LIMIT >= 3");

// The fake model's designated question and reason (crates/server/src/test_model.rs `automatic_question`); the topic text it names is not asserted.
const questionText = /^Synthetic automatic question: what is still unclear about /;
const reasonText = /^Synthetic reason: the recorded context of /;
const progressKeys = ["elapsed_s", "frame", "job", "schema_version", "stage"];
/** A human record or a private session the owner's private run must never produce for anyone's notification stream. */
const humanRecordKinds = /alignment|stance|agreement|consensus|material|claim|key_question|understanding|decision/;

/** The request DTO sent again as a new command (a fresh command id, the same session and content), wrapped as the app wrapped it. */
const asNewCommand = (payload: AutomaticPayload): AutomaticPayload => {
  const next = { ...automaticRequestOf(payload), command_id: randomUUID() };
  return payload.request ? { request: next } : next;
};
const runOf = (session: AutomaticSession) => {
  expect(session.automatic_runs).toHaveLength(1);
  return session.automatic_runs![0];
};

test("an explicit owner start spends one unit of the shared balance for one private question; the last unit leaves it unresolved and never restarts", async ({ browser }) => {
  test.setTimeout(300_000);
  const fixture = await openMembersFixture(browser, "automatic-questions");
  try {
    const { directory, unique, tag } = fixture;
    const seeded = seedTopicAccounts(directory, `automatic-questions-${unique}`, {
      owner: "tracer_owner", title: `Automatic questions ${unique}`, purpose: "Ask the next question for the owner", members: ["tracer_observer"],
      related: [{ handle: "tracer_owner", reason: `Owns the pilot ${unique}` }],
    });
    const { topic } = seeded;
    const ownerAccount = seeded.accountId("tracer_owner");
    const [owner, observer] = fixture.pages;
    await signInMembers([owner, observer]);
    await openEvidence(owner, topic);
    await openEvidence(observer, topic);
    // The observer's own stream, proven live by its first frame before anything starts.
    await probe(observer);
    await expect.poll(async () => (await events(observer)).length).toBeGreaterThan(0);
    await probe(owner);
    await expect.poll(async () => (await events(owner)).length).toBeGreaterThan(0);
    // Each member's independent stream over the whole scenario: a reload resets the page's buffer, so its frames are kept first and the stream is re-armed.
    const ownerStream: ProbeEvent[] = [];
    const observerStream: ProbeEvent[] = [];
    const reload = async (page: Page, stream: ProbeEvent[]) => {
      stream.push(...((await events(page)) ?? []));
      await page.reload();
      await probe(page);
      await expect.poll(async () => (await events(page))?.length ?? 0).toBeGreaterThan(0);
    };
    const claimsBefore = (await workbenchValue(owner, topic)).value.claims;

    // Nothing starts by itself: the session and its whole budget exist, no run, no question, and no model call (the balance is unchanged).
    await openSession(owner);
    await expect(remaining(owner)).toHaveText(`Remaining questions: ${questionLimit}`);
    await expect(automaticRunItems(owner)).toHaveCount(0);
    await expect(startAutomaticButton(owner)).toBeEnabled();
    const idle = await privateSession<AutomaticSession>(owner);
    expect(idle!.remaining).toBe(questionLimit);
    expect(idle!.automatic_runs ?? []).toHaveLength(0);
    await reload(owner, ownerStream);
    await openSession(owner);
    await expect(remaining(owner)).toHaveText(`Remaining questions: ${questionLimit}`);
    await expect(automaticRunItems(owner)).toHaveCount(0);
    expect((await privateSession<AutomaticSession>(owner))!.automatic_runs ?? []).toHaveLength(0);

    // One explicit start: the app's own request, one private question with its reason, its recipient and its scope, one unit spent.
    const started = await startAutomatic(owner);
    const startRequest = automaticRequestOf(started.payload);
    expect(Object.keys(startRequest).sort()).toEqual(["command_id", "session_id"]);
    const first = await automaticSession(owner, started.response, 1);
    expect(startRequest.session_id).toBe(first.session_id);
    expect(first.remaining).toBe(questionLimit - 1);
    const run = runOf(first);
    expect(run.status).toBe("waiting_for_answer");
    expect(run.questions).toHaveLength(1);
    const [one] = run.questions;
    expect(one.question).toMatch(questionText);
    expect(one.reason).toMatch(reasonText);
    expect(one.answer).toBeNull();
    expect(one.reused).toBe(false);
    // Neither the run nor its question carries a person: the recipient and scope are the owner's, drawn by the app.
    expect(JSON.stringify(first.automatic_runs)).not.toContain(ownerAccount);
    await expect(remaining(owner)).toHaveText(`Remaining questions: ${questionLimit - 1}`);
    await expect(automaticRunItems(owner)).toHaveCount(1);
    await expect(automaticRunItem(owner, run.run_id)).toHaveAttribute("data-run-status", run.status);
    const item = automaticQuestionItem(owner, one.question_id);
    await expect(item).toHaveAttribute("data-question-state", "unresolved");
    await expect(automaticOpenMark(item, "unresolved")).toBeVisible();
    await expect(automaticField(item, "text")).toHaveText(one.question!);
    await expect(automaticField(item, "reason")).toHaveText(`Why this was asked: ${one.reason}`);
    await expect(automaticRunItem(owner, run.run_id)).toContainText("Asked of: You");
    await expect(automaticRunItem(owner, run.run_id)).toContainText("Visible to: Only me");
    await expect(automaticAnswerForm(item)).toBeVisible();

    // The same command sent again (a lost answer, a replay) is the recorded run: no second run, no second question, no spent unit, and its progress
    // frames name only a stage and the seconds spent.
    const replayed = await jobDirectly(owner, started.request, started.payload);
    for (const frame of replayed.filter(candidate => candidate.frame === "Progress")) {
      expect(Object.keys(frame).sort()).toEqual(progressKeys);
      expect(JSON.stringify(frame)).not.toContain(run.run_id);
      expect(JSON.stringify(frame)).not.toContain(one.question_id);
      expect(JSON.stringify(frame)).not.toContain(first.session_id);
    }
    const again = answeredSession<AutomaticSession>(replayed);
    expect(again.remaining).toBe(questionLimit - 1);
    expect(runOf(again).run_id).toBe(run.run_id);
    expect(runOf(again).questions.map(question => question.question_id)).toEqual([one.question_id]);
    await expect(remaining(owner)).toHaveText(`Remaining questions: ${questionLimit - 1}`);

    // A manual question draws on the very same balance, whatever the run is waiting for; the open question stays unanswered.
    let balance = questionLimit - 1;
    while (balance > 1) {
      const { session } = await ask<{ remaining: number }>(owner, `Manual question ${balance} ${tag}`);
      expect(session.remaining).toBe(balance - 1);
      balance = session.remaining;
    }
    await expect(remaining(owner)).toHaveText("Remaining questions: 1");
    await expect(item).toHaveAttribute("data-question-state", "unresolved");
    await openPrivatePanel(owner);

    // The owner answers: the answer is recorded, and the next question is the last unit's; the answered and the unanswered one stay apart.
    const firstAnswer = `Owner answer one ${unique}`;
    const answered = await answerAutomatic(owner, one.question_id, firstAnswer);
    const answerRequest = automaticRequestOf(answered.payload);
    expect(Object.keys(answerRequest).sort()).toEqual(["answer", "command_id", "question_id", "run_id", "session_id"]);
    expect(answerRequest).toMatchObject({ session_id: first.session_id, run_id: run.run_id, question_id: one.question_id, answer: firstAnswer });
    const second = await automaticSession(owner, answered.response, 2);
    expect(second.remaining).toBe(0);
    const secondRun = runOf(second);
    expect(secondRun.run_id).toBe(run.run_id);
    expect(secondRun.status).toBe("exhausted");
    expect(secondRun.questions).toHaveLength(2);
    const [recorded, last] = secondRun.questions;
    expect(recorded).toMatchObject({ question_id: one.question_id, answer: firstAnswer, reused: false });
    expect(last.question_id).not.toBe(one.question_id);
    expect(last.question).toMatch(questionText);
    expect(last.reason).toMatch(reasonText);
    expect(last.answer).toBeNull();
    await expect(remaining(owner)).toHaveText("Remaining questions: 0");
    await expect(item).toHaveAttribute("data-question-state", "answered");
    await expect(automaticField(item, "answer")).toContainText(firstAnswer);
    await expect(automaticAnswerForm(item)).toHaveCount(0);
    const lastItem = automaticQuestionItem(owner, last.question_id);
    await expect(lastItem).toHaveAttribute("data-question-state", "exhausted");
    await expect(automaticOpenMark(lastItem, "exhausted")).toBeVisible();
    await expect(automaticRunItem(owner, run.run_id)).toHaveAttribute("data-run-status", "exhausted");
    await expect(automaticField(lastItem, "text")).toHaveText(last.question!);
    await expect(automaticRunItem(owner, run.run_id)).toContainText("Asked of: You");
    await expect(automaticRunItem(owner, run.run_id)).toContainText("Visible to: Only me");
    await expect(automaticAnswerForm(lastItem)).toBeVisible();

    // The last unit is spent: answering the last question records it and runs nothing more, the run stays exhausted with its question kept.
    const finalAnswer = `Owner answer two ${unique}`;
    const closing = await answerAutomatic(owner, last.question_id, finalAnswer);
    // This answer changes no question count: the recorded answer itself is what has landed.
    await expect(automaticField(lastItem, "answer")).toContainText(finalAnswer);
    const third = await automaticSession(owner, closing.response, 2);
    expect(third.remaining).toBe(0);
    const thirdRun = runOf(third);
    expect(thirdRun.status).toBe("exhausted");
    expect(thirdRun.questions.map(question => question.answer)).toEqual([firstAnswer, finalAnswer]);
    await expect(automaticRunItem(owner, run.run_id)).toHaveAttribute("data-run-status", "exhausted");
    await expect(automaticQuestionItems(owner)).toHaveCount(2);
    await expect(remaining(owner)).toHaveText("Remaining questions: 0");
    // The very same answer sent again records nothing new either.
    const replayedAnswer = answeredSession<AutomaticSession>(await jobDirectly(owner, closing.request, closing.payload));
    expect(replayedAnswer.remaining).toBe(0);
    expect(runOf(replayedAnswer).questions).toHaveLength(2);
    // A new start with no unit left is refused in the stream and starts nothing.
    const refused = await jobRefusal(owner, started.request, asNewCommand(started.payload));
    expect(refused).toBeTruthy();
    const refusedSession = (await privateSession<AutomaticSession>(owner))!;
    expect(refusedSession.remaining).toBe(0);
    expect(runOf(refusedSession).status).toBe("exhausted");
    expect(runOf(refusedSession).questions).toHaveLength(2);
    // Nothing resumes by itself: a reload and a reopened panel show the same exhausted run and the same empty balance.
    await reload(owner, ownerStream);
    await openPrivatePanel(owner);
    // The same empty balance holds the manual question too.
    await expect(askButton(owner)).toBeDisabled();
    await expect(remaining(owner)).toHaveText("Remaining questions: 0");
    await expect(automaticRunItems(owner)).toHaveCount(1);
    await expect(automaticQuestionItems(owner)).toHaveCount(2);
    await expect(automaticRunItem(owner, run.run_id)).toHaveAttribute("data-run-status", "exhausted");
    await expect(automaticQuestions(owner)).toBeVisible();
    await expect(remaining(owner)).toHaveText("Remaining questions: 0");
    expect((await privateSession<AutomaticSession>(owner))!.remaining).toBe(0);

    // The observer sees no run, no question, no answer and no balance of the owner, and cannot start or answer for the owner's session.
    await reload(observer, observerStream);
    await openPrivatePanel(observer);
    await expect(automaticRunItems(observer)).toHaveCount(0);
    await expect(automaticQuestionItems(observer)).toHaveCount(0);
    await expect(remaining(observer)).toHaveCount(0);
    const own = await privateSession<AutomaticSession>(observer);
    expect(own?.automatic_runs ?? []).toHaveLength(0);
    expect(own?.session_id ?? null).not.toBe(first.session_id);
    await noLeaks(observer, [one.question!, one.reason!, one.question_id, last.question_id, run.run_id, first.session_id, firstAnswer, finalAnswer]);
    expect(await jobRefusal(observer, started.request, asNewCommand(started.payload))).toBeTruthy();
    expect(await jobRefusal(observer, closing.request, asNewCommand(closing.payload))).toBeTruthy();
    expect((await privateSession<AutomaticSession>(owner))!.remaining).toBe(0);
    expect(runOf((await privateSession<AutomaticSession>(owner))!).questions.map(question => question.answer)).toEqual([firstAnswer, finalAnswer]);

    // The frames each stream actually received: no human record kind (and for the observer no AI session kind), only the four notification fields, and no private value.
    for (const [page, stream] of [[observer, observerStream], [owner, ownerStream]] as const) {
      const received = [...stream, ...((await events(page)) ?? [])];
      expect(received.length).toBeGreaterThan(0);
      const kinds = received.map(entry => entry.notification.kind);
      if (page === observer) expect(kinds).not.toContain("ai_session");
      for (const kind of kinds) expect(kind).not.toMatch(humanRecordKinds);
      for (const entry of received) expect(Object.keys(entry.notification).sort()).toEqual(["cursor", "kind", "schema_version", "topic_id"]);
      const text = JSON.stringify(received);
      for (const secret of [one.question!, last.question!, one.reason!, run.run_id, one.question_id, last.question_id, first.session_id, firstAnswer, finalAnswer]) expect(text).not.toContain(secret);
    }

    // No human record exists from any of it: the claims are unchanged and the owner has no understanding check, stance or decision.
    expect((await workbenchValue(owner, topic)).value.claims).toEqual(claimsBefore);
    expect((await workbenchValue(observer, topic)).value.claims).toEqual(claimsBefore);
    await noUnderstanding(owner);
    await noUnderstanding(observer);
  } finally {
    await fixture.close();
  }
});

// The refusal of a start without a finite configured budget is the application's (application tests): this stack always seeds `IDEAPOT_QUESTION_LIMIT`,
// and no browser-side policy path changes it without changing the shared deployment.
