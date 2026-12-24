import { mkdtempSync, rmSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { randomUUID } from "node:crypto";
import { expect, test } from "@playwright/test";
import type { Browser, Locator, Page } from "@playwright/test";
import {
  answerQuestion, checkNextQuestion, checkPreviousQuestion, checkStepStatus, checkUnderstanding, cliLive, countPosts, decisionChangeHeading, decisionPanel,
  expectDecisionOrder, expectRecheckRole, expectTopicVersion, expectUnderstandingStep, fillCheckReason, fillStatement, form, formOpener, goToArea, latestCheck,
  markUnclear, moveCheckStep, openUnderstanding, readyDecision, readyUnderstanding, recheckNow, registerMaterial, routes, seedTopicAccounts, signIn, submitForm,
  shownTopicVersion, submitTo, toFirstQuestion, topicVersion, understanding, understandingCommit, understandingSummary, workbench, showKorean,
} from "./support";

// The understanding-check journey (12.27): the member's summary and first action lead the understanding area; the check shows one question at a
// time with Previous/Next and keeps every key question in the request; an empty or `?`-only question text has a display-only fallback label; the
// decision banner's `Re-check now` is a link when it goes to the understanding step and a button when it opens the statement form in place.
// Behavior is the same on both persistence backends: every expectation reads the page or the request the page sent.
const OWNER = "tracer_owner";
const ownerPassword = process.env.TRACER_OWNER_PASSWORD;
if (!process.env.IDEAPOT_CLI || !ownerPassword) throw new Error("Set IDEAPOT_CLI and TRACER_OWNER_PASSWORD");

const noText = "Question without text";
const unclearName = (label: string) => `I don't understand this question: ${label}`;
const aligned = (version: number) => `Aligned at Topic v${version}.`;
const held = (version: number, unresolved: number) => `Not aligned yet at Topic v${version}: ${unresolved} key question(s) unanswered or marked as not understood.`;

/** The `RecordAlignment` action the page sent (`CheckSpec`'s request: every posed question id in order, the answers, the unclear marks and the reason). */
type Alignment = { topic_version: number; answers: { question_id: string; answer: string; meaning_unclear: boolean }[]; reason: string };
type Sent = { request: { action: { RecordAlignment: Alignment } } };

/** One topic owned by `tracer_owner` (alone), who is signed in on its understanding area. */
async function setup(browser: Browser, label: string) {
  const directory = mkdtempSync(join(tmpdir(), `ideapot-understanding-journey-${label}-`));
  const context = await browser.newContext();
  const unique = randomUUID();
  const { topic } = seedTopicAccounts(directory, `understanding-journey-${label}-${unique}`, {
    owner: OWNER, title: `Understanding journey ${label} ${unique}`, purpose: `Check one question at a time ${unique}`, members: [],
    related: [{ handle: OWNER, reason: `Owns the pilot ${unique}` }],
  });
  const page = await context.newPage();
  await signIn(page, OWNER, ownerPassword!);
  await openUnderstanding(page, topic);
  return { unique, topic, directory, page, close: async () => { await context.close(); rmSync(directory, { recursive: true, force: true }); } };
}

/** The owner adds each question through the Add key question form (a confirmed question closes the form; it is opened again for the next one). */
async function addQuestions(page: Page, questions: string[]) {
  for (const question of questions) {
    const add = await form(understanding(page), "Add key question");
    await add.getByLabel("Key question", { exact: true }).fill(question);
    await submitForm(page, add, "Add key question", understandingCommit);
  }
}

/** Submits the open check form on its last step and returns the action the page sent. */
async function submitCheck(page: Page, check: Locator): Promise<Alignment> {
  const sent = page.waitForRequest(request => request.method() === "POST" && request.url().includes("submit_understanding"));
  await submitForm(page, check, "Check understanding", understandingCommit);
  return ((await sent).postDataJSON() as Sent).request.action.RecordAlignment;
}

/** The verdict the server recorded, as the summary at the top of the area and the newest record below it say it: the same sentence in both. */
async function expectVerdict(page: Page, sentence: string) {
  await expect(understandingSummary(page).locator("p").first()).toHaveText(sentence);
  await expect(latestCheck(page).locator("p").first()).toHaveText(sentence);
}

/** The check opened from the summary's first action: a link, whose ordinary click opens the form with its first field focused. */
async function openCheckFromSummary(page: Page, topic: string, version: number): Promise<Locator> {
  const next = understandingSummary(page).getByRole("link", { name: `Check your understanding at Topic v${version}`, exact: true });
  await expect(next).toHaveAttribute("id", "understanding-next-action");
  await expect(next).toHaveAttribute("href", routes.understanding(topic));
  await next.click();
  return expectUnderstandingStep(page, topic);
}

const answerField = (check: Locator, index: number) => check.locator(`#check-understanding-answer-${index}`);

test("with no key question the area leads with the member's summary and the one way forward; the check stays blocked", async ({ browser }) => {
  test.setTimeout(180_000);
  const fixture = await setup(browser, "zero");
  try {
    const { page, topic } = fixture;
    const area = understanding(page);
    const summary = understandingSummary(page);
    await expect(summary.getByRole("heading", { name: "Where you stand", exact: true })).toBeVisible();
    await expect(summary).toContainText("You have not checked your understanding yet.");
    // The summary comes before the member-state table, in the DOM and down the screen.
    await expect(area.locator(".member-states")).toHaveCount(1);
    const order = await area.evaluate(root => {
      const first = root.querySelector("#understanding-summary")!;
      const table = root.querySelector(".member-states")!;
      return { before: !!(first.compareDocumentPosition(table) & Node.DOCUMENT_POSITION_FOLLOWING), above: first.getBoundingClientRect().bottom <= table.getBoundingClientRect().top + 0.5 };
    });
    expect(order).toEqual({ before: true, above: true });

    // Nothing to check against: the check is blocked as before (the opener says why), and there is no pager.
    const blocked = formOpener(area, "Check understanding");
    await expect(blocked).toHaveAttribute("aria-disabled", "true");
    await expect(blocked).toHaveAccessibleDescription("Add a key question before checking understanding.");
    await expect(checkStepStatus(area)).toHaveCount(0);
    await expect(checkNextQuestion(area)).toHaveCount(0);

    // The first action is a link to the step that is due: the key question form, opened with its field focused.
    const action = summary.getByRole("link", { name: "Add a key question", exact: true });
    await expect(action).toHaveAttribute("id", "understanding-next-action");
    await expect(action).toHaveAttribute("href", routes.understanding(topic));
    await expect(summary.getByRole("button")).toHaveCount(0);
    await action.click();
    await expect(formOpener(area, "Add key question")).toHaveAttribute("aria-expanded", "true");
    await expect(area.locator("#add-key-question-form").getByLabel("Key question", { exact: true })).toBeFocused();
    // A blank key question is refused: no question without text is ever posed.
    const add = area.locator("#add-key-question-form").getByRole("form", { name: "Add key question", exact: true });
    await add.getByLabel("Key question", { exact: true }).fill("   ");
    await add.getByRole("button", { name: "Add key question", exact: true }).click();
    await expect(add.getByRole("alert")).toHaveText("Not submitted: 1 field needs attention.");
    await expect(add.getByLabel("Key question", { exact: true })).toHaveAttribute("aria-invalid", "true");
  } finally { await fixture.close(); }
});

test("one question is a single page without pager chrome; a ? answer counts, a blank or unclear one holds, as the server says", async ({ browser }) => {
  test.setTimeout(240_000);
  const fixture = await setup(browser, "one");
  try {
    const { page, topic, unique } = fixture;
    const question = `What does the pilot include ${unique}?`;
    await addQuestions(page, [question]);
    const version = await topicVersion(page);
    await expect(understandingSummary(page).locator("p").first()).toHaveText("You have not checked your understanding yet.");

    let check = await openCheckFromSummary(page, topic, version);
    // Single page: the question, its unclear mark, the reason and the submit button, and nothing to page through.
    await expect(checkStepStatus(check)).toHaveCount(0);
    await expect(check.getByRole("group", { name: "Question navigation", exact: true })).toHaveCount(0);
    await expect(checkNextQuestion(check)).toHaveCount(0);
    await expect(checkPreviousQuestion(check)).toHaveCount(0);
    await expect(check.getByLabel(question, { exact: true })).toBeVisible();
    await expect(check.getByLabel(unclearName(question), { exact: true })).toBeVisible();
    await expect(check.getByLabel("Reason", { exact: true })).toBeVisible();
    await expect(check.getByRole("button", { name: "Check understanding", exact: true })).toBeVisible();

    // A `?` answer is an answer: the request carries it and the server aligns.
    await answerQuestion(check, question, "?");
    await fillCheckReason(check, `A question mark is my answer ${unique}`);
    let sent = await submitCheck(page, check);
    expect(sent.answers).toEqual([expect.objectContaining({ answer: "?", meaning_unclear: false })]);
    await expectVerdict(page, aligned(sent.topic_version));
    // Aligned and nothing offered to state: the summary has no next action.
    await expect(understandingSummary(page).locator("#understanding-next-action")).toHaveCount(0);

    // "I don't understand" holds, whatever was typed; the request carries the mark.
    check = await form(understanding(page), "Check understanding");
    await answerQuestion(check, question, `Typed but unclear ${unique}`);
    await markUnclear(check, question);
    await fillCheckReason(check, `The meaning is unclear ${unique}`);
    sent = await submitCheck(page, check);
    expect(sent.answers).toEqual([expect.objectContaining({ answer: `Typed but unclear ${unique}`, meaning_unclear: true })]);
    await expectVerdict(page, held(sent.topic_version, 1));
    await expect(understandingSummary(page).getByRole("link", { name: `Check your understanding at Topic v${sent.topic_version}`, exact: true })).toBeVisible();

    // A blank answer, unmarked, is never an answer: the server holds it.
    check = await form(understanding(page), "Check understanding");
    await answerQuestion(check, question, "");
    await markUnclear(check, question, false);
    await fillCheckReason(check, `Left blank ${unique}`);
    sent = await submitCheck(page, check);
    expect(sent.answers.filter(entry => entry.answer.trim() !== "")).toEqual([]);
    await expectVerdict(page, held(sent.topic_version, 1));
  } finally { await fixture.close(); }
});

test("with many questions the check shows one at a time; drafts survive Previous and Next and the request carries every question", async ({ browser }) => {
  test.setTimeout(300_000);
  const fixture = await setup(browser, "many");
  try {
    const { page, topic, unique } = fixture;
    const questions = [`What is the scope ${unique}?`, `What must stay unchanged ${unique}?`, `Who decides ${unique}?`];
    await addQuestions(page, questions);
    const version = await topicVersion(page);
    const check = await openCheckFromSummary(page, topic, version);
    const posts = countPosts(page, "submit_understanding");
    const status = checkStepStatus(check);
    const step = async (current: number) => {
      await expect(status).toHaveText(`Question ${current} of 3`);
      for (const [index, label] of questions.entries()) {
        const here = index + 1 === current;
        if (here) await expect(answerField(check, index)).toBeVisible();
        else await expect(answerField(check, index)).toBeHidden();
        // A hidden step is not in the accessibility tree: no textbox, checkbox or button of it can be reached by name.
        await expect(check.getByRole("textbox", { name: label, exact: true })).toHaveCount(here ? 1 : 0);
        await expect(check.getByRole("checkbox", { name: unclearName(label), exact: true })).toHaveCount(here ? 1 : 0);
      }
      // The reason and the submit button belong to the last step only; the first step has no Previous, the last no Next.
      await expect(check.getByRole("textbox", { name: "Reason", exact: true })).toHaveCount(current === 3 ? 1 : 0);
      await expect(check.getByRole("button", { name: "Check understanding", exact: true })).toHaveCount(current === 3 ? 1 : 0);
      await expect(checkPreviousQuestion(check)).toHaveCount(current === 1 ? 0 : 1);
      await expect(checkNextQuestion(check)).toHaveCount(current === 3 ? 0 : 1);
    };
    await expect(status).toHaveAttribute("role", "status");
    await expect(check.getByRole("group", { name: "Question navigation", exact: true })).toBeVisible();
    await step(1);
    await expect(checkNextQuestion(check)).toHaveAttribute("type", "button");

    // Tab from the first field reaches Next without stopping in any hidden step, the reason or the submit button.
    await expect(answerField(check, 0)).toBeFocused();
    const stops: string[] = [];
    for (let press = 0; press < 5; press++) {
      await page.keyboard.press("Tab");
      stops.push(await page.evaluate(() => document.activeElement?.id ?? ""));
      if (stops.at(-1) === "check-understanding-next") break;
    }
    expect(stops.at(-1)).toBe("check-understanding-next");
    for (const hiddenStop of ["check-understanding-answer-1", "check-understanding-answer-2", "check-understanding-unclear-1", "check-understanding-unclear-2", "check-understanding-reason", "check-understanding-submit"]) {
      expect(stops).not.toContain(hiddenStop);
    }

    // Typing on each step; Next asks the focus for the new step's first field and never sends.
    await answerQuestion(check, questions[0], `Scope answer ${unique}`);
    await markUnclear(check, questions[0]);
    await moveCheckStep(check, "next");
    await step(2);
    await expect(answerField(check, 1)).toBeFocused();
    await answerQuestion(check, questions[1], "?");
    await moveCheckStep(check, "next");
    await step(3);
    await expect(answerField(check, 2)).toBeFocused();
    await answerQuestion(check, questions[2], `Owner decides ${unique}`);
    await fillCheckReason(check, `Paged check ${unique}`);

    // Back through the steps: every typed value, the unclear mark and the reason are as they were typed.
    await moveCheckStep(check, "previous");
    await step(2);
    await expect(answerField(check, 1)).toHaveValue("?");
    await moveCheckStep(check, "previous");
    await step(1);
    await expect(answerField(check, 0)).toHaveValue(`Scope answer ${unique}`);
    await expect(check.getByLabel(unclearName(questions[0]), { exact: true })).toBeChecked();
    await moveCheckStep(check, "next");
    await moveCheckStep(check, "next");
    await step(3);
    await expect(answerField(check, 2)).toHaveValue(`Owner decides ${unique}`);
    await expect(check.getByLabel("Reason", { exact: true })).toHaveValue(`Paged check ${unique}`);
    expect(posts()).toBe(0);

    // The request holds every posed question in order; the first is marked unclear, so the server holds exactly that one.
    const first = await submitCheck(page, check);
    expect(posts()).toBe(1);
    expect(first.answers).toHaveLength(3);
    expect(first.answers.map(entry => [entry.answer, entry.meaning_unclear])).toEqual([[`Scope answer ${unique}`, true], ["?", false], [`Owner decides ${unique}`, false]]);
    expect(first.reason).toBe(`Paged check ${unique}`);
    await expectVerdict(page, held(first.topic_version, 1));

    // Cleared and re-sent, the same three questions go in the same order and the server aligns.
    const again = await form(understanding(page), "Check understanding");
    await answerQuestion(again, questions[0], `Scope answer ${unique}`);
    await markUnclear(again, questions[0], false);
    await answerQuestion(again, questions[1], `Unchanged answer ${unique}`);
    await answerQuestion(again, questions[2], `Owner decides ${unique}`);
    await fillCheckReason(again, `All answered ${unique}`);
    const second = await submitCheck(page, again);
    expect(second.answers.map(entry => entry.question_id)).toEqual(first.answers.map(entry => entry.question_id));
    expect(new Set(second.answers.map(entry => entry.question_id)).size).toBe(3);
    expect(second.answers.every(entry => !entry.meaning_unclear && entry.answer !== "")).toBe(true);
    await expectVerdict(page, aligned(second.topic_version));
  } finally { await fixture.close(); }
});

test("a question whose text is empty or only question marks has a fallback label and stays in the request", async ({ browser }) => {
  test.setTimeout(300_000);
  const fixture = await setup(browser, "fallback");
  try {
    const { page, topic, unique } = fixture;
    const real = `What is the scope ${unique}?`;
    // A key question must have text, so a blank one cannot be posed (the form refuses it); a `?` (also the full-width one) is text.
    await addQuestions(page, ["?", "？", real]);
    const version = await topicVersion(page);
    const check = await openCheckFromSummary(page, topic, version);
    await expect(checkStepStatus(check)).toHaveText("Question 1 of 3");

    // The fallback labels the answer field and the unclear mark of the first two steps; the real question keeps its own text.
    await expect(check.getByRole("textbox", { name: noText, exact: true })).toHaveCount(1);
    await expect(answerField(check, 0)).toBeVisible();
    await expect(check.getByRole("checkbox", { name: unclearName(noText), exact: true })).toHaveCount(1);
    await answerField(check, 0).fill("?");
    await moveCheckStep(check, "next");
    await expect(checkStepStatus(check)).toHaveText("Question 2 of 3");
    await expect(check.getByRole("textbox", { name: noText, exact: true })).toHaveCount(1);
    await expect(answerField(check, 1)).toBeVisible();
    await answerField(check, 1).fill(`Answer to the full-width mark ${unique}`);
    await moveCheckStep(check, "next");
    await expect(check.getByRole("textbox", { name: real, exact: true })).toHaveCount(1);
    await answerQuestion(check, real, `Scope answer ${unique}`);
    await fillCheckReason(check, `Fallback answered ${unique}`);

    // Every question is in the request, the `?` ones included, and the server counts all three as answered.
    let sent = await submitCheck(page, check);
    expect(sent.answers.map(entry => entry.answer)).toEqual(["?", `Answer to the full-width mark ${unique}`, `Scope answer ${unique}`]);
    expect(new Set(sent.answers.map(entry => entry.question_id)).size).toBe(3);
    await expectVerdict(page, aligned(sent.topic_version));

    // A blank answer to a question without text is left out of the request and the server holds it ...
    let again = await form(understanding(page), "Check understanding");
    await toFirstQuestion(again);
    await answerField(again, 0).fill("");
    await moveCheckStep(again, "next");
    await answerField(again, 1).fill("?");
    await answerQuestion(again, real, `Scope answer ${unique}`);
    await fillCheckReason(again, `First left blank ${unique}`);
    sent = await submitCheck(page, again);
    expect(sent.answers.map(entry => entry.answer)).toEqual(["?", `Scope answer ${unique}`]);
    await expectVerdict(page, held(sent.topic_version, 1));

    // ... unless it is marked as not understood: then its id is in the request, with the mark, and the server still holds it.
    again = await form(understanding(page), "Check understanding");
    await toFirstQuestion(again);
    await answerField(again, 0).fill("");
    await again.getByRole("checkbox", { name: unclearName(noText), exact: true }).check();
    await moveCheckStep(again, "next");
    await answerField(again, 1).fill("?");
    await answerQuestion(again, real, `Scope answer ${unique}`);
    await fillCheckReason(again, `First marked unclear ${unique}`);
    sent = await submitCheck(page, again);
    expect(sent.answers).toHaveLength(3);
    expect(sent.answers[0]).toMatchObject({ answer: "", meaning_unclear: true });
    await expectVerdict(page, held(sent.topic_version, 1));
  } finally { await fixture.close(); }
});

test("in Korean the check pages through its questions and the fallback and summary are Korean", async ({ browser }) => {
  test.setTimeout(300_000);
  const fixture = await setup(browser, "korean");
  try {
    const { page, topic, unique } = fixture;
    const real = `What is the scope ${unique}?`;
    await addQuestions(page, ["?", real]);
    await showKorean(page);
    await readyUnderstanding(page);
    const area = understanding(page);
    const summary = understandingSummary(page);
    await expect(summary.getByRole("heading", { name: "내 현재 상태", exact: true })).toBeVisible();
    await expect(summary).toContainText("아직 이해를 확인하지 않았습니다.");

    // The summary's first action is a link to the step that is due; its ordinary click opens the check on its first question.
    const action = summary.locator("a#understanding-next-action");
    await expect(action).toHaveAttribute("href", routes.understanding(topic));
    await action.click();
    const check = area.locator("form#check-understanding-form-element");
    await expect(check).toBeVisible();
    await expect(answerField(check, 0)).toBeFocused();
    await expect(checkStepStatus(check)).toHaveText("질문 2개 중 1번째");
    await expect(check.getByRole("group", { name: "질문 이동", exact: true })).toBeVisible();
    await expect(check.getByRole("textbox", { name: "내용 없는 질문", exact: true })).toHaveCount(1);
    await expect(check.getByRole("checkbox", { name: /내용 없는 질문/ })).toHaveCount(1);
    await expect(check.getByRole("button", { name: "이전 질문", exact: true })).toHaveCount(0);
    await expect(check.locator("#check-understanding-reason")).toBeHidden();
    await expect(check.locator("#check-understanding-submit")).toHaveCount(0);

    // Typing, Next and Previous: the draft stays; the last step has the reason and the submit button.
    await answerField(check, 0).fill("?");
    await check.getByRole("button", { name: "다음 질문", exact: true }).click();
    await expect(checkStepStatus(check)).toHaveText("질문 2개 중 2번째");
    await expect(answerField(check, 1)).toBeFocused();
    await expect(check.getByRole("button", { name: "다음 질문", exact: true })).toHaveCount(0);
    await check.getByRole("button", { name: "이전 질문", exact: true }).click();
    await expect(checkStepStatus(check)).toHaveText("질문 2개 중 1번째");
    await expect(answerField(check, 0)).toHaveValue("?");
    await check.getByRole("button", { name: "다음 질문", exact: true }).click();
    await expect(checkStepStatus(check)).toHaveText("질문 2개 중 2번째");
    await answerField(check, 1).fill(`Scope answer ${unique}`);
    await check.locator("#check-understanding-reason").fill(`Korean check ${unique}`);

    // The server's verdict, in Korean: a `?` answer is an answer, so the check aligns.
    const sent = page.waitForRequest(request => request.method() === "POST" && request.url().includes("submit_understanding"));
    await check.locator("#check-understanding-submit").click();
    const alignment = ((await sent).postDataJSON() as Sent).request.action.RecordAlignment;
    expect(alignment.answers.map(entry => entry.answer)).toEqual(["?", `Scope answer ${unique}`]);
    await expect(summary.locator("p").first()).toHaveText(`맥락 v${alignment.topic_version}에서 정렬 확인됨.`);
    await expect(latestCheck(page).locator("p").first()).toHaveText(`맥락 v${alignment.topic_version}에서 정렬 확인됨.`);
  } finally { await fixture.close(); }
});

test("Re-check now is a link to the understanding step and a button only where it opens the statement form in place", async ({ browser }) => {
  test.setTimeout(360_000);
  const directory = mkdtempSync(join(tmpdir(), "ideapot-understanding-journey-recheck-"));
  const context = await browser.newContext();
  try {
    const unique = randomUUID();
    const { topic } = seedTopicAccounts(directory, `understanding-journey-recheck-${unique}`, {
      owner: OWNER, title: `Understanding journey recheck ${unique}`, purpose: `Re-check before stating ${unique}`, members: [],
      related: [{ handle: OWNER, reason: `Owns the pilot ${unique}` }],
    });
    const material = registerMaterial(directory, topic, OWNER, { filename: "pilot-log.md", title: `Pilot log ${unique}`, body: `# Pilot log ${unique}`, audience: "Topic members" }).target_id;
    workbench(directory, topic, OWNER, { RecordClaim: { body: `The pilot log shows two teams ${unique}`, form: "Claim", state: "Uncertainty", evidence: [{ material_id: material, version: 1 }], condition: null, scope: null, review_result: null } });
    const page = await context.newPage();
    await signIn(page, OWNER, ownerPassword!);
    await openUnderstanding(page, topic);
    const question = `What does the pilot include ${unique}?`;
    await addQuestions(page, [question]);
    await checkUnderstanding(page, question, `Two teams ${unique}`, `Checked the pilot ${unique}`);

    // The owner proposes the decision wording and states on it.
    await goToArea(page, "decision");
    const propose = await form(decisionPanel(page), "Propose decision wording");
    await propose.getByLabel("Decision wording", { exact: true }).fill(`Run the pilot with two teams ${unique}`);
    await submitTo(page, propose, "Propose decision wording", "agreement");
    const statement = await form(decisionPanel(page), "Your statement");
    await fillStatement(statement, "Hold", "RelatedMembers", `Holding until the log is final ${unique}`);
    await submitTo(page, statement, "Submit statement", "agreement");
    const before = await shownTopicVersion(decisionPanel(page));
    await expectDecisionOrder(page, null);

    // The material changes: the banner leads the area and, with the understanding not aligned at the new version, `Re-check now` is a link.
    workbench(directory, topic, OWNER, { ReviseMaterial: { material_id: material, version: 1, filename: "pilot-log.md", body: `# Pilot log ${unique} v2`, reason: `One team left ${unique}` } });
    const current = before + 1;
    await expectTopicVersion(decisionPanel(page), current, cliLive);
    await expect(decisionPanel(page).getByRole("heading", { name: decisionChangeHeading(current), exact: true })).toBeVisible();
    await expectDecisionOrder(page, decisionChangeHeading(current));
    const link = await expectRecheckRole(page, "link");
    await expect(link).toHaveAttribute("href", routes.understanding(topic));
    await expect(decisionPanel(page).getByRole("button", { name: "Re-check now", exact: true })).toHaveCount(0);

    // An ordinary click moves to the understanding area with the check open and its first field focused; the summary leads with that step.
    const check = await recheckNow(page);
    await expect(understandingSummary(page).getByRole("link", { name: `Check your understanding at Topic v${current}`, exact: true })).toBeVisible();
    await answerQuestion(check, question, `One team left; still scoped ${unique}`);
    await fillCheckReason(check, `Rechecked at the new version ${unique}`);
    await submitTo(page, check, "Check understanding", "understanding");
    await expectVerdict(page, aligned(current));

    // Aligned at the new version and a statement offered: the summary's first action is a link to the statement; the banner's is a button.
    const toStatement = understandingSummary(page).getByRole("link", { name: "Record your statement", exact: true });
    await expect(toStatement).toBeVisible();
    await expect(toStatement).toHaveAttribute("id", "understanding-next-action");
    await goToArea(page, "decision");
    await readyDecision(page);
    await expectDecisionOrder(page, decisionChangeHeading(current), "button");
    const button = await expectRecheckRole(page, "button");
    await expect(decisionPanel(page).getByRole("link", { name: "Re-check now", exact: true })).toHaveCount(0);
    const here = new URL(page.url()).pathname;
    await button.click();
    // The statement form opens in place, with the focus on its first field; the page did not move.
    await expect(formOpener(decisionPanel(page), "Your statement")).toHaveAttribute("aria-expanded", "true");
    await expect(decisionPanel(page).getByRole("combobox", { name: "Statement on this decision", exact: true })).toBeFocused();
    expect(new URL(page.url()).pathname).toBe(here);

    // From the understanding area the same step is the summary's link: it goes to the decision area and opens the form there.
    await goToArea(page, "understanding");
    await readyUnderstanding(page);
    await understandingSummary(page).getByRole("link", { name: "Record your statement", exact: true }).click();
    await page.waitForURL(url => url.pathname === routes.decision(topic));
    await readyDecision(page);
    await expect(decisionPanel(page).getByRole("combobox", { name: "Statement on this decision", exact: true })).toBeFocused();
  } finally {
    await context.close();
    rmSync(directory, { recursive: true, force: true });
  }
});

/**
 * Holds the focus moves that paging schedules (two animation frames after the press): the inner frame callback, the one that would focus, waits until
 * `release`, which runs it synchronously.
 * Every focus, input, pointer, click and submit event of the page is recorded in `window.__events`.
 */
async function holdFocusMoves(page: Page) {
  await page.evaluate(() => {
    const w = window as unknown as { __held: (() => void)[]; __events: string[]; __holding: boolean; __release: () => void };
    w.__held = [];
    w.__events = [];
    w.__holding = true;
    const native = window.requestAnimationFrame.bind(window);
    window.requestAnimationFrame = callback => native(time => {
      const source = String(callback);
      if (w.__holding && /\.focus\(\)/.test(source) && !source.includes("requestAnimationFrame")) w.__held.push(() => callback(time));
      else callback(time);
    });
    w.__release = () => {
      w.__holding = false;
      for (const run of w.__held.splice(0)) run();
    };
    const note = (event: Event) => {
      const target = event.target as HTMLElement | null;
      w.__events.push(`${event.type}:${target?.id || target?.tagName}`);
    };
    for (const type of ["focusin", "input", "pointerdown", "mousedown", "mouseup", "click", "submit"]) document.addEventListener(type, note, true);
  });
}
const releaseFocusMoves = (page: Page) => page.evaluate(() => (window as unknown as { __release: () => void }).__release());
const heldFocusMoves = (page: Page) => page.evaluate(() => (window as unknown as { __held: unknown[] }).__held.length);
const recordedEvents = (page: Page) => page.evaluate(() => (window as unknown as { __events: string[] }).__events);

/** The check form with two questions, opened and answered on its first step, and the focus move of its next press on `Next question` held. */
async function checkWithHeldMove(browser: Browser, label: string) {
  const fixture = await setup(browser, label);
  const { page, topic, unique } = fixture;
  await addQuestions(page, [`What is the scope ${unique}?`, `Who decides ${unique}?`]);
  const check = await openCheckFromSummary(page, topic, await topicVersion(page));
  await answerField(check, 0).fill(`Scope ${unique}`);
  await holdFocusMoves(page);
  await checkNextQuestion(check).click();
  await expect(checkStepStatus(check)).toHaveText("Question 2 of 2");
  await expect.poll(() => heldFocusMoves(page)).toBe(1);
  await answerField(check, 1).fill(`Decider ${unique}`);
  await page.evaluate(() => { (window as unknown as { __events: string[] }).__events = []; });
  return { ...fixture, check };
}

test("a focus move still waiting after paging does not take the focus from the reason being typed", async ({ browser }) => {
  test.setTimeout(300_000);
  const fixture = await checkWithHeldMove(browser, "late-focus-typing");
  try {
    const { page, check, unique } = fixture;
    const reason = check.getByLabel("Reason", { exact: true });
    const typed = `Late move ${unique}`;
    await reason.click();
    await page.keyboard.type(typed.slice(0, 3));
    // The held move arrives in the middle of the typing.
    await releaseFocusMoves(page);
    await page.keyboard.type(typed.slice(3));
    await expect(reason, `the reason lost characters; events ${(await recordedEvents(page)).join(" ")}`).toHaveValue(typed);
    await expect(reason).toBeFocused();
    expect(await recordedEvents(page)).not.toContain("focusin:check-understanding-answer-1");
  } finally { await fixture.close(); }
});

test("a focus move still waiting after paging does not take over from the press on Check understanding", async ({ browser }) => {
  test.setTimeout(300_000);
  const fixture = await checkWithHeldMove(browser, "late-focus-press");
  try {
    const { page, check, unique } = fixture;
    await check.getByLabel("Reason", { exact: true }).fill(`Late press ${unique}`);
    const submit = check.getByRole("button", { name: "Check understanding", exact: true });
    const posts = countPosts(page, "submit_understanding");
    const box = (await submit.boundingBox())!;
    await page.mouse.move(box.x + box.width / 2, box.y + box.height / 2);
    await page.mouse.down();
    // The held move arrives between the press and its release: it must not take the focus from the button.
    await releaseFocusMoves(page);
    await expect(submit, `the move took the focus; events ${(await recordedEvents(page)).join(" ")}`).toBeFocused();
    expect(await recordedEvents(page)).not.toContain("focusin:check-understanding-answer-1");
    await page.mouse.up();
    await expect.poll(posts, { message: `the press sent no check; events ${(await recordedEvents(page)).join(" ")}` }).toBe(1);
  } finally { await fixture.close(); }
});

test("paging with the keyboard alone lands on the new step's answer; two quick steps land on the last", async ({ browser }) => {
  test.setTimeout(300_000);
  const fixture = await setup(browser, "late-focus-lands");
  try {
    const { page, topic, unique } = fixture;
    await addQuestions(page, [`What is the scope ${unique}?`, `Who decides ${unique}?`, `What stays ${unique}?`]);
    const check = await openCheckFromSummary(page, topic, await topicVersion(page));
    // Nothing else is done after the key press: the focus lands on the new answer.
    await checkNextQuestion(check).focus();
    await page.keyboard.press("Enter");
    await expect(checkStepStatus(check)).toHaveText("Question 2 of 3");
    await expect(answerField(check, 1)).toBeFocused();
    await checkPreviousQuestion(check).focus();
    await page.keyboard.press("Enter");
    await expect(checkStepStatus(check)).toHaveText("Question 1 of 3");
    await expect(answerField(check, 0)).toBeFocused();

    // Two steps with both moves waiting: only the last lands.
    await holdFocusMoves(page);
    await checkNextQuestion(check).click();
    await expect(checkStepStatus(check)).toHaveText("Question 2 of 3");
    await checkNextQuestion(check).click();
    await expect(checkStepStatus(check)).toHaveText("Question 3 of 3");
    await expect.poll(() => heldFocusMoves(page)).toBe(2);
    await releaseFocusMoves(page);
    await expect(answerField(check, 2)).toBeFocused();
    expect(await recordedEvents(page)).not.toContain("focusin:check-understanding-answer-1");
  } finally { await fixture.close(); }
});

test("a key held down while a focus move waits is not interrupted by the move", async ({ browser }) => {
  test.setTimeout(300_000);
  const fixture = await setup(browser, "late-focus-key");
  try {
    const { page, topic, unique } = fixture;
    await addQuestions(page, [`What is the scope ${unique}?`, `Who decides ${unique}?`, `What stays ${unique}?`]);
    const check = await openCheckFromSummary(page, topic, await topicVersion(page));
    await holdFocusMoves(page);
    await checkNextQuestion(check).focus();
    await page.keyboard.press("Enter");
    await expect(checkStepStatus(check)).toHaveText("Question 2 of 3");
    await expect.poll(() => heldFocusMoves(page)).toBe(1);
    await expect(checkNextQuestion(check)).toBeFocused();
    // Space goes down while the move waits; the move arrives; Space goes up on the button: the step advances.
    await page.keyboard.down("Space");
    await releaseFocusMoves(page);
    await expect(checkNextQuestion(check)).toBeFocused();
    await page.keyboard.up("Space");
    await expect(checkStepStatus(check)).toHaveText("Question 3 of 3");
  } finally { await fixture.close(); }
});
