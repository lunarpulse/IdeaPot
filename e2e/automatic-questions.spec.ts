import { randomUUID } from "node:crypto";
import { expect, test } from "@playwright/test";
import {
  answerAutomatic, answeredSession, ask, askButton, automaticContinued, automaticField, automaticAnswerForm, automaticNextCheck, automaticOpenMark, automaticQuestionItem, automaticQuestionItems, automaticQuestions, automaticRequestOf,
  automaticRunItem, automaticRunItems, automaticSession, automaticSteps, events, jobDirectly, jobRefusal, noLeaks, noUnderstanding, openEvidence,
  openMembersFixture, openPrivatePanel, openSession, privatePanel, privateSession, probe, registerMaterial, remaining, run as runCli, seedTopicAccounts, signInMembers, startAutomatic, startAutomaticButton,
  workbenchValue,
} from "./support";
import type { Page } from "@playwright/test";
import type { AutomaticPayload, AutomaticSession, ProbeEvent } from "./support";

if (!process.env.IDEAPOT_CLI || [process.env.TRACER_OWNER_PASSWORD, process.env.TRACER_OBSERVER_PASSWORD].some(value => !value)) {
  throw new Error("Set IDEAPOT_CLI and both TRACER account passwords");
}
const questionLimit = Number(process.env.IDEAPOT_QUESTION_LIMIT ?? "10");
if (!Number.isSafeInteger(questionLimit) || questionLimit < 4) throw new Error("Automatic question scenarios require IDEAPOT_QUESTION_LIMIT >= 4");

// The fake model's designated question and reason (crates/server/src/test_model.rs `automatic_question`); the topic text it names is not asserted.
const questionText = /^Synthetic automatic question: what is still unclear about /;
const reasonText = /^Synthetic reason: the recorded context of /;
const progressKeys = ["elapsed_s", "frame", "job", "schema_version", "stage"];
/** A human record or a private session the owner's private run must never produce for anyone's notification stream. */
const humanRecordKinds = /alignment|stance|agreement|consensus|material|claim|key_question|understanding|decision/;
/** What the owner's step lines say in words and codes; the observer's streams and page carry none of them. */
const stepWords = /answer_review|context_check|next_question|AI steps run|Stopped here, out of questions|Continues from the earlier run/;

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
    const first = await automaticSession(owner, started.response, 1, questionLimit - 1);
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

    // A manual question draws on the very same balance, whatever the run is waiting for; the open question stays unanswered. The balance is left at 3:
    // an answer carrying the open-scope marker runs all three steps (answer review, context check, next question), one unit each.
    let balance = questionLimit - 1;
    while (balance > 3) {
      const { session } = await ask<{ remaining: number }>(owner, `Manual question ${balance} ${tag}`);
      expect(session.remaining).toBe(balance - 1);
      balance = session.remaining;
    }
    await expect(remaining(owner)).toHaveText("Remaining questions: 3");
    await expect(item).toHaveAttribute("data-question-state", "unresolved");
    await openPrivatePanel(owner);

    // The owner answers: the answer is recorded, its review opens a scope, the scope is checked and the next question follows (three units, the last one
    // the balance had); the answered and the unanswered one stay apart, and the answered question lists the steps run for it.
    const firstAnswer = `Owner answer one ${unique} [ip-test:open-scope]`;
    const answered = await answerAutomatic(owner, one.question_id, firstAnswer);
    const answerRequest = automaticRequestOf(answered.payload);
    expect(Object.keys(answerRequest).sort()).toEqual(["answer", "command_id", "question_id", "run_id", "session_id"]);
    expect(answerRequest).toMatchObject({ session_id: first.session_id, run_id: run.run_id, question_id: one.question_id, answer: firstAnswer });
    const second = await automaticSession(owner, answered.response, 2, 0);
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
    // The three steps ran in their fixed order; the panel names them and shows no step output; the run stopped no step, so it names no next check.
    expect(recorded.steps).toEqual(["answer_review", "context_check", "next_question"]);
    expect(last.steps ?? []).toEqual([]);
    expect(secondRun.next_check).toBeUndefined();
    expect(secondRun.continued).toBeUndefined();
    await expect(automaticSteps(item)).toHaveText("AI steps run: answer review, context check, next question.");
    await expect(automaticSteps(lastItem)).toHaveCount(0);
    await expect(automaticNextCheck(automaticRunItem(owner, run.run_id))).toHaveCount(0);
    await expect(automaticContinued(automaticRunItem(owner, run.run_id))).toHaveCount(0);
    await expect(automaticAnswerForm(lastItem)).toBeVisible();

    // The last unit is spent: answering the last question records it and runs nothing more, the run stays exhausted with its question kept.
    const finalAnswer = `Owner answer two ${unique}`;
    const closing = await answerAutomatic(owner, last.question_id, finalAnswer);
    // This answer changes no question count: the recorded answer itself is what has landed.
    await expect(automaticField(lastItem, "answer")).toContainText(finalAnswer);
    await expect(automaticRunItem(owner, run.run_id)).toHaveAttribute("data-run-status", "exhausted");
    const third = await automaticSession(owner, closing.response, 2, 0);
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
    await expect(automaticNextCheck(automaticQuestions(observer))).toHaveCount(0);
    await expect(automaticContinued(automaticQuestions(observer))).toHaveCount(0);
    await expect(automaticSteps(automaticQuestions(observer))).toHaveCount(0);
    await noLeaks(observer, ["AI steps run", "Stopped here, out of questions", "Continues from the earlier run"]);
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
      expect(text).not.toMatch(stepWords);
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

test("an answer that runs out between its review and the next question stops at the next check; a resume alone continues nothing, a new explicit start continues from the target for one unit", async ({ browser }) => {
  test.setTimeout(300_000);
  const fixture = await openMembersFixture(browser, "automatic-continue");
  try {
    const { directory, unique, tag } = fixture;
    const seeded = seedTopicAccounts(directory, `automatic-continue-${unique}`, {
      owner: "tracer_owner", title: `Automatic continue ${unique}`, purpose: "Continue the owner's run from its next check", members: ["tracer_observer"],
      related: [{ handle: "tracer_owner", reason: `Owns the pilot ${unique}` }],
    });
    const { topic } = seeded;
    const ownerAccount = seeded.accountId("tracer_owner");
    const [owner, observer] = fixture.pages;
    await signInMembers([owner, observer]);
    await openEvidence(owner, topic);
    await openEvidence(observer, topic);
    await probe(observer);
    await expect.poll(async () => (await events(observer)).length).toBeGreaterThan(0);
    await openSession(owner);

    // One explicit start spends one unit; the balance is then spent down to a single unit with manual questions.
    const started = await startAutomatic(owner);
    const first = await automaticSession(owner, started.response, 1, questionLimit - 1);
    const run = runOf(first);
    const [one] = run.questions;
    expect(run.status).toBe("waiting_for_answer");
    let balance = questionLimit - 1;
    while (balance > 1) {
      const { session } = await ask<{ remaining: number }>(owner, `Manual question ${balance} ${tag}`);
      expect(session.remaining).toBe(balance - 1);
      balance = session.remaining;
    }
    await expect(remaining(owner)).toHaveText("Remaining questions: 1");
    await openPrivatePanel(owner);

    // An answer without the open-scope marker needs two units (review, next question) and the balance has one: the review runs, the next question does not.
    // No question is added, so the balance and the answer are what the read must show.
    const answerText = `Owner answer review ${unique}`;
    const answered = await answerAutomatic(owner, one.question_id, answerText);
    // The balance can show the spent unit before the run has ended: the ended run is what has landed here.
    await expect(automaticRunItem(owner, run.run_id)).toHaveAttribute("data-run-status", "exhausted");
    const stopped = await automaticSession(owner, answered.response, 1, 0);
    expect(stopped.remaining).toBe(0);
    const stoppedRun = runOf(stopped);
    expect(stoppedRun.run_id).toBe(run.run_id);
    expect(stoppedRun.status).toBe("exhausted");
    expect(stoppedRun.next_check).toBe("next_question");
    expect(stoppedRun.continued).toBeUndefined();
    expect(stoppedRun.questions).toHaveLength(1);
    expect(stoppedRun.questions[0]).toMatchObject({ question_id: one.question_id, answer: answerText, steps: ["answer_review"] });
    const runItem = automaticRunItem(owner, run.run_id);
    const item = automaticQuestionItem(owner, one.question_id);
    await expect(runItem).toHaveAttribute("data-run-status", "exhausted");
    await expect(automaticNextCheck(runItem)).toHaveText("Stopped here, out of questions: next question was not run.");
    await expect(automaticContinued(runItem)).toHaveCount(0);
    await expect(item).toHaveAttribute("data-question-state", "answered");
    await expect(automaticField(item, "answer")).toContainText(answerText);
    await expect(automaticSteps(item)).toHaveText("AI steps run: answer review.");
    await expect(automaticAnswerForm(item)).toHaveCount(0);
    await expect(automaticQuestionItems(owner)).toHaveCount(1);

    // Raising the limit and resuming the session alone continues nothing: no call, no new question, the same balance, the same stopped run.
    runCli(["admin", "session-limit", "--session", first.session_id, "--limit", String(questionLimit + 2), "--actor-id", ownerAccount]);
    await expect(remaining(owner)).toHaveText("Remaining questions: 2");
    const resumed = owner.waitForResponse(response => response.request().method() === "POST" && response.url().includes("resume_topic_ai_session"));
    await privatePanel(owner).getByRole("button", { name: "Resume session", exact: true }).click();
    expect((await resumed).ok()).toBe(true);
    await expect(startAutomaticButton(owner)).toBeEnabled();
    await expect(remaining(owner)).toHaveText("Remaining questions: 2");
    await expect(automaticQuestionItems(owner)).toHaveCount(1);
    await expect(automaticRunItems(owner)).toHaveCount(1);
    await expect(runItem).toHaveAttribute("data-run-status", "exhausted");
    await expect(automaticNextCheck(runItem)).toHaveText("Stopped here, out of questions: next question was not run.");
    const resting = (await privateSession<AutomaticSession>(owner))!;
    expect(resting.remaining).toBe(2);
    expect(runOf(resting)).toEqual(stoppedRun);

    // A new explicit start continues from the target: a new run that says where it continues, one new question, exactly one unit; the stopped run stays.
    const restarted = await startAutomatic(owner);
    expect(Object.keys(automaticRequestOf(restarted.payload)).sort()).toEqual(["command_id", "session_id"]);
    const continuedSession = await automaticSession(owner, restarted.response, 2, 1);
    expect(continuedSession.remaining).toBe(1);
    expect(continuedSession.automatic_runs).toHaveLength(2);
    const [before, after] = continuedSession.automatic_runs!;
    expect(before).toEqual(stoppedRun);
    expect(after.run_id).not.toBe(run.run_id);
    expect(after.continued).toBe("next_question");
    expect(after.next_check).toBeUndefined();
    expect(after.status).toBe("waiting_for_answer");
    expect(after.questions).toHaveLength(1);
    expect(after.questions[0].question).toMatch(questionText);
    expect(after.questions[0].question_id).not.toBe(one.question_id);
    const continuedItem = automaticRunItem(owner, after.run_id);
    await expect(automaticContinued(continuedItem)).toHaveText("Continues from the earlier run at: next question.");
    await expect(automaticNextCheck(continuedItem)).toHaveCount(0);
    await expect(automaticRunItem(owner, run.run_id)).toHaveAttribute("data-run-status", "exhausted");
    await expect(automaticNextCheck(automaticRunItem(owner, run.run_id))).toHaveText("Stopped here, out of questions: next question was not run.");
    await expect(automaticContinued(automaticRunItem(owner, run.run_id))).toHaveCount(0);
    await expect(remaining(owner)).toHaveText("Remaining questions: 1");

    // The observer sees none of it: no run, no step line, and no step word in the page or in its notification stream.
    await observer.reload();
    await probe(observer);
    await expect.poll(async () => (await events(observer))?.length ?? 0).toBeGreaterThan(0);
    await openPrivatePanel(observer);
    await expect(automaticRunItems(observer)).toHaveCount(0);
    await expect(automaticNextCheck(automaticQuestions(observer))).toHaveCount(0);
    await expect(automaticContinued(automaticQuestions(observer))).toHaveCount(0);
    await expect(automaticSteps(automaticQuestions(observer))).toHaveCount(0);
    await noLeaks(observer, [one.question!, one.question_id, run.run_id, after.run_id, first.session_id, answerText, "AI steps run", "Stopped here, out of questions", "Continues from the earlier run"]);
    const received = (await events(observer)) ?? [];
    expect(received.length).toBeGreaterThan(0);
    for (const entry of received) expect(Object.keys(entry.notification).sort()).toEqual(["cursor", "kind", "schema_version", "topic_id"]);
    const text = JSON.stringify(received);
    expect(text).not.toMatch(stepWords);
    for (const secret of [one.question!, one.question_id, run.run_id, after.run_id, first.session_id, answerText]) expect(text).not.toContain(secret);
    await noUnderstanding(owner);
    await noUnderstanding(observer);
  } finally {
    await fixture.close();
  }
});

test("a question the model judges already answered by a material the owner can read is not asked; the evidence is shown and the owner can still answer it", async ({ browser }) => {
  test.setTimeout(300_000);
  const fixture = await openMembersFixture(browser, "automatic-covered");
  try {
    const { directory, unique } = fixture;
    // The marker makes the fake model name every evidence item it was offered (crates/server/src/test_model.rs `COVERED_BY_EVIDENCE`).
    const seeded = seedTopicAccounts(directory, `automatic-covered-${unique}`, {
      owner: "tracer_owner", title: `Automatic covered [ip-test:covered-by-evidence] ${unique}`, purpose: "Skip what existing material already answers", members: ["tracer_observer"],
      related: [{ handle: "tracer_owner", reason: `Owns the pilot ${unique}` }],
    });
    const { topic } = seeded;
    const [owner, observer] = fixture.pages;
    const materialTitle = `Covering material ${unique}`;
    registerMaterial(directory, topic, "tracer_owner", { filename: "covering.md", title: materialTitle, body: `# ${materialTitle}\nThe answer is already written here.`, audience: "Topic members" });
    await signInMembers([owner, observer]);
    await openEvidence(owner, topic);
    await openSession(owner);

    // One explicit start spends one unit for the call, and the question is not asked: the run is complete, the evidence is shown, no answer form is open.
    const started = await startAutomatic(owner);
    const first = await automaticSession(owner, started.response, 1, questionLimit - 1);
    const run = runOf(first);
    expect(run.status).toBe("completed");
    const [covered] = run.questions;
    expect(covered.question).toMatch(questionText);
    expect(covered.answer).toBeNull();
    expect(covered.reused).toBe(false);
    expect(covered.covered_by).toEqual([{ material: { material_id: expect.any(String), version: 1 } }]);
    const item = automaticQuestionItem(owner, covered.question_id);
    await expect(item).toHaveAttribute("data-question-state", "covered");
    await expect(item.getByText("Not asked: the AI judged that the evidence below already answers this question.", { exact: true })).toBeVisible();
    await expect(item.getByRole("listitem").filter({ hasText: `${materialTitle} (version 1)` })).toBeVisible();
    await expect(automaticOpenMark(item, "unresolved")).toHaveCount(0);
    await expect(automaticAnswerForm(item)).toHaveCount(0);

    // The owner can still take the question: the answer form opens on request, the answer is recorded, and no model call follows (the balance holds).
    await item.getByRole("button", { name: "Ask me this question anyway", exact: true }).click();
    await expect(automaticAnswerForm(item)).toBeVisible();
    const answered = await answerAutomatic(owner, covered.question_id, `Owner answer ${unique}`);
    const after = await automaticSession(owner, answered.response, 1, questionLimit - 1);
    const [recorded] = runOf(after).questions;
    expect(recorded).toMatchObject({ question_id: covered.question_id, answer: `Owner answer ${unique}`, reused: false });
    expect(runOf(after).status).toBe("completed");
    await expect(remaining(owner)).toHaveText(`Remaining questions: ${questionLimit - 1}`);
    await noUnderstanding(owner);
  } finally {
    await fixture.close();
  }
});

// The refusal of a start without a finite configured budget is the application's (application tests): this stack always seeds `IDEAPOT_QUESTION_LIMIT`,
// and no browser-side policy path changes it without changing the shared deployment.
