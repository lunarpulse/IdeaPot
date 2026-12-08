import { mkdtempSync, rmSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { randomUUID } from "node:crypto";
import { expect, test } from "@playwright/test";
import type { Browser, Locator, Page, Request } from "@playwright/test";
import {
  agreeNeedsAlignment, areaStatus, checkUnderstanding, consensusLine, decisionPanel, expectAgreeBlocked, expectExperienceFloor, form, formOpener, formUnconfirmedEdited, formUnknown,
  goToArea, limitLine, loseNextResponse, memberRow, noLeaks, openUnderstanding, readAgainButton, readAgainReflected, seedTopic, sendStatementDirectly, shownTopicVersion, signIn,
  stateCell, submitForm, topicCommit, topicVersion, understanding, answerQuestion, fillCheckReason, toLastQuestion,
} from "./support";
import type { LostResponse } from "./support";

const ownerPassword = process.env.TRACER_OWNER_PASSWORD;
const observerPassword = process.env.TRACER_OBSERVER_PASSWORD;
if (!process.env.IDEAPOT_CLI || !ownerPassword || !observerPassword) throw new Error("Set IDEAPOT_CLI and both TRACER account passwords");

const OWNER = "tracer_owner";
const OBSERVER = "tracer_observer";
const limitSentence = "1 member's understanding cannot be confirmed with your access — a limit of confirmation, not missing understanding.";
const separation = "Each column is its own record: an understanding check is not a stance, and neither is agreement with this decision.";
/** The key question field has a hint; its description is the hint, then the problem. */
const keyQuestionHint = "Every key question must be answered for alignment.";

type UnderstandingRead = { topic_version: number; my_checks: { alignment_id: string; reason: string }[]; my_stances: { stance_id: string; reason: string }[] };
type AgreementRead = { history: { handle: string; reason: string | null; position: string; wording_version: number }[] };

/** Counts the POSTs the page sends to a URL containing `fragment` from now on. */
function countPosts(page: Page, fragment: string): () => number {
  let posts = 0;
  page.on("request", (request: Request) => {
    if (request.method() === "POST" && request.url().includes(fragment)) posts++;
  });
  return () => posts;
}

/** What an on-demand form draws as one unit: its opener beside its success sentence and the form's region, so the floor measures the opener too. */
const onDemandUnit = (page: Page, base: string) => page.locator(`#${base}-toggle`).locator("xpath=../..");

/** Each named control of `scope` is invalid and described by exactly its problem. */
async function expectProblems(scope: Locator, problems: [string, string][]) {
  for (const [name, problem] of problems) {
    await expect(scope.getByLabel(name, { exact: true })).toHaveAttribute("aria-invalid", "true");
    await expect(scope.getByLabel(name, { exact: true })).toHaveAccessibleDescription(problem);
  }
}

/** The confirming request is the lost one, byte for byte, and its result is the lost result: the command is recorded once. */
function expectSameCommand(request: Request, result: { target_id: string }, lost: LostResponse) {
  expect(request.postData()).toBe(lost.body);
  const lostResult: { target_id: string } = JSON.parse(lost.text);
  expect(result.target_id).toBe(lostResult.target_id);
}

/** A topic where `tracer_owner` and `tracer_observer` are both related members of the decision; both are signed in on its understanding area. */
async function setup(browser: Browser, label: string) {
  const directory = mkdtempSync(join(tmpdir(), `ideapot-alignment-consensus-${label}-`));
  const contexts = await Promise.all([browser.newContext(), browser.newContext()]);
  const unique = randomUUID();
  const topic = seedTopic(directory, `alignment-consensus-${label}-${unique}`, {
    owner: OWNER, title: `Alignment and consensus ${label} ${unique}`, purpose: `Keep the three records apart ${unique}`, members: [OBSERVER],
    related: [{ handle: OWNER, reason: `Owns the pilot scope ${unique}` }, { handle: OBSERVER, reason: `Reviews the pilot evidence ${unique}` }],
  });
  const [owner, observer] = await Promise.all(contexts.map(context => context.newPage()));
  await signIn(owner, OWNER, ownerPassword!);
  await signIn(observer, OBSERVER, observerPassword!);
  for (const page of [owner, observer]) await openUnderstanding(page, topic);
  return {
    unique, topic, owner, observer,
    close: async () => { await Promise.all(contexts.map(context => context.close())); rmSync(directory, { recursive: true, force: true }); },
  };
}

/** The owner adds `question` through the S-07 form. */
async function addQuestion(page: Page, question: string) {
  const add = await form(understanding(page), "Add key question");
  await add.getByLabel("Key question", { exact: true }).fill(question);
  return submitForm(page, add, "Add key question", topicCommit("understanding"));
}

test("the member table keeps understanding, stance and statement apart and others' alignment a limit", async ({ browser }) => {
  test.setTimeout(240_000);
  const fixture = await setup(browser, "table");
  try {
    const { owner, observer, unique } = fixture;
    const question = `What does the pilot include ${unique}?`;
    const answer = `Owner answer kept private ${unique}`;
    const checkReason = `Owner check reason kept private ${unique}`;
    await addQuestion(owner, question);
    await checkUnderstanding(owner, question, answer, checkReason);
    const v = await topicVersion(owner);

    // The owner's table: three records per member, each a named state; the observer's alignment is a limit of the owner's access.
    for (const area of ["understanding", "decision"] as const) {
      await goToArea(owner, area);
      const scope = area === "understanding" ? understanding(owner) : decisionPanel(owner);
      const own = memberRow(scope, `${OWNER} (you)`);
      const other = memberRow(scope, OBSERVER);
      for (const [row, column, state, name] of [
        [own, "Understanding", "aligned", `Aligned at Topic v${v}`],
        [own, "Stance", "none", "No stance recorded"],
        [own, "Statement on this decision", "no-decision", "No decision wording yet"],
        [other, "Understanding", "limit", "Not shared with you"],
        [other, "Stance", "none-shared", "No stance shared with you"],
        [other, "Statement on this decision", "no-decision", "No decision wording yet"],
      ] as const) {
        await expect(stateCell(row, column)).toHaveAttribute("data-state", state);
        await expect(stateCell(row, column)).toHaveText(name);
      }
      await expect(limitLine(scope)).toHaveText(limitSentence);
      await expect(scope.getByText(separation, { exact: true })).toBeVisible();
      // Colour carries no state: the two states share the colour and differ by their symbol.
      const styles = await Promise.all([stateCell(own, "Understanding"), stateCell(other, "Understanding")].map(cell => cell.evaluate(element => ({
        color: getComputedStyle(element).color, symbol: getComputedStyle(element, "::before").content,
      }))));
      expect(styles[0].color).toBe(styles[1].color);
      expect(styles[0].symbol).not.toBe(styles[1].symbol);
      for (const style of styles) expect(["none", "normal", ""]).not.toContain(style.symbol);
      await expectExperienceFloor(scope);
    }
    await goToArea(owner, "understanding");

    // The observer's view: the owner's alignment is the limit, the observer's own row has no check, and nothing of the owner's check exists for the observer.
    const observerUnderstanding = await readAgainReflected<UnderstandingRead>(observer, understanding(observer), "read_topic_understanding_reflected");
    await expect(stateCell(memberRow(understanding(observer), OWNER), "Understanding")).toHaveAttribute("data-state", "limit");
    await expect(stateCell(memberRow(understanding(observer), `${OBSERVER} (you)`), "Understanding")).toHaveText("No understanding check yet");
    await expect(limitLine(understanding(observer))).toHaveText(limitSentence);
    await goToArea(observer, "decision");
    const observerAgreement = await readAgainReflected<AgreementRead>(observer, decisionPanel(observer), "read_topic_agreement_reflected");
    for (const surface of [JSON.stringify(observerUnderstanding), JSON.stringify(observerAgreement)]) {
      for (const secret of [answer, checkReason, "Aligned at Topic"]) expect(surface).not.toContain(secret);
    }
    for (const area of ["understanding", "decision"] as const) {
      await goToArea(observer, area);
      await noLeaks(observer, [answer, checkReason, "Aligned at Topic"]);
    }
    // Positive control: the owner's own page shows the reason and the aligned state.
    await expect(understanding(owner).getByText(checkReason, { exact: true })).toBeVisible();

    // An Only-me stance of the observer is not shared: the owner's cell says so and names nothing of it.
    const privateReason = `Observer private stance ${unique}`;
    await goToArea(observer, "understanding");
    let stance = await form(understanding(observer), "Record stance");
    await stance.getByLabel("Position", { exact: true }).selectOption("Undecided");
    await stance.getByLabel("Reason", { exact: true }).fill(privateReason);
    await stance.getByLabel("Visibility", { exact: true }).selectOption({ label: "Only me" });
    await submitForm(observer, stance, "Record stance", topicCommit("understanding"));
    await expect(stateCell(memberRow(understanding(observer), `${OBSERVER} (you)`), "Stance")).toHaveText("Undecided");
    const ownerRead = await readAgainReflected<UnderstandingRead>(owner, understanding(owner), "read_topic_understanding_reflected");
    expect(JSON.stringify(ownerRead)).not.toContain(privateReason);
    await expect(stateCell(memberRow(understanding(owner), OBSERVER), "Stance")).toHaveAttribute("data-state", "none-shared");
    await noLeaks(owner, [privateReason]);

    // A stance shared with topic members is the observer's cell: its name and its reason.
    const sharedReason = `Observer shared opposition ${unique}`;
    stance = await form(understanding(observer), "Record stance");
    await stance.getByLabel("Position", { exact: true }).selectOption("Oppose");
    await stance.getByLabel("Reason", { exact: true }).fill(sharedReason);
    await stance.getByLabel("Visibility", { exact: true }).selectOption({ label: "Topic members" });
    await submitForm(observer, stance, "Record stance", topicCommit("understanding"));
    const shared = memberRow(understanding(owner), OBSERVER);
    await expect(stateCell(shared, "Stance")).toHaveAttribute("data-state", "oppose");
    await expect(stateCell(shared, "Stance")).toHaveText("Oppose");
    await expect(shared).toContainText(sharedReason);
    await expect(stateCell(shared, "Understanding")).toHaveAttribute("data-state", "limit");
  } finally { await fixture.close(); }
});

test("understanding forms show every problem at once and land on the new record", async ({ browser }) => {
  test.setTimeout(240_000);
  const fixture = await setup(browser, "understanding-forms");
  try {
    const { owner, observer, unique } = fixture;
    const posts = countPosts(owner, "submit_understanding");
    const observerPosts = countPosts(observer, "submit_understanding");

    // No key question yet: checking is blocked with its reason and does not open; nothing is sent.
    const blocked = formOpener(understanding(observer), "Check understanding");
    await expect(blocked).toHaveAttribute("aria-disabled", "true");
    await expect(blocked).toHaveAccessibleDescription("Add a key question before checking understanding.");
    await blocked.click({ force: true });
    await expect(blocked).toHaveAttribute("aria-expanded", "false");
    expect(observerPosts()).toBe(0);
    await expectExperienceFloor(understanding(owner), { present: [formOpener(understanding(owner), "Add key question")] });

    // Who can see what, in the panel.
    const visibility = understanding(owner).locator("#understanding-visibility");
    for (const line of ["Every topic member.", "Only you, including that you have them.", "The audience you choose for each stance: only you, or every topic member.", "Related members of the decision see each statement; its reason only as you choose."]) {
      await expect(visibility).toContainText(line);
    }

    // A key question: an empty one is one problem with the focus on it; the open form meets the floor; then it lands on the new question.
    const add = await form(understanding(owner), "Add key question");
    const submitQuestion = add.getByRole("button", { name: "Add key question", exact: true });
    await submitQuestion.click();
    await expect(add.getByRole("alert")).toHaveText("Not submitted: 1 field needs attention.");
    await expectProblems(add, [["Key question", `${keyQuestionHint} Key question is required`]]);
    await expect(add.getByLabel("Key question", { exact: true })).toBeFocused();
    expect(posts()).toBe(0);
    await expectExperienceFloor(onDemandUnit(owner, "add-key-question"), { present: [submitQuestion, formOpener(understanding(owner), "Add key question")] });
    const question = `What does the pilot include ${unique}?`;
    await add.getByLabel("Key question", { exact: true }).fill(question);
    // `submitForm` checks the closed form, `Key question added.` and the focus on `#key-question-{id}`.
    await submitForm(owner, add, "Add key question", topicCommit("understanding"));
    expect(posts()).toBe(1);

    // A stance with nothing chosen: three problems in field order, the focus on the first; choosing the position removes only its problem.
    const stance = await form(understanding(owner), "Record stance");
    await stance.getByLabel("Visibility", { exact: true }).selectOption({ label: "Choose explicitly" });
    const submitStance = stance.getByRole("button", { name: "Record stance", exact: true });
    await submitStance.click();
    await expect(stance.getByRole("alert")).toHaveText("Not submitted: 3 fields need attention.");
    await expectProblems(stance, [["Position", "Choose a position"], ["Reason", "Reason is required"], ["Visibility", "Choose who can see your stance"]]);
    expect(await stance.locator('[aria-invalid="true"]').evaluateAll(fields => fields.map(field => field.id))).toEqual(["record-stance-position", "record-stance-reason", "record-stance-visibility"]);
    await expect(stance.getByLabel("Position", { exact: true })).toBeFocused();
    expect(posts()).toBe(1);
    await expectExperienceFloor(onDemandUnit(owner, "record-stance"), { present: [submitStance, formOpener(understanding(owner), "Record stance")] });
    await stance.getByLabel("Position", { exact: true }).selectOption("Support");
    await expect(stance.getByLabel("Position", { exact: true })).not.toHaveAttribute("aria-invalid");
    await expect(stance.getByRole("alert")).toHaveText("Not submitted: 2 fields need attention.");
    await stance.getByLabel("Reason", { exact: true }).fill(`The pilot is bounded ${unique}`);
    await stance.getByLabel("Visibility", { exact: true }).selectOption({ label: "Topic members" });
    await submitForm(owner, stance, "Record stance", topicCommit("understanding"));
    await expect(stateCell(memberRow(understanding(owner), `${OWNER} (you)`), "Stance")).toHaveAttribute("data-state", "support");

    // An understanding check without a reason: one problem, the focus on it; then it lands on the new check and the table says aligned.
    const check = await form(understanding(owner), "Check understanding");
    await answerQuestion(check, question, `Two teams, reversible steps ${unique}`);
    await toLastQuestion(check);
    const submitCheck = check.getByRole("button", { name: "Check understanding", exact: true });
    await submitCheck.click();
    await expect(check.getByRole("alert")).toHaveText("Not submitted: 1 field needs attention.");
    await expectProblems(check, [["Reason", "Reason is required"]]);
    await expect(check.getByLabel("Reason", { exact: true })).toBeFocused();
    expect(posts()).toBe(2);
    await expectExperienceFloor(onDemandUnit(owner, "check-understanding"), { present: [submitCheck, formOpener(understanding(owner), "Check understanding")] });
    await fillCheckReason(check, `Checked the scope ${unique}`);
    await submitForm(owner, check, "Check understanding", topicCommit("understanding"));
    await expect(stateCell(memberRow(understanding(owner), `${OWNER} (you)`), "Understanding")).toHaveAttribute("data-state", "aligned");
    expect(posts()).toBe(3);
  } finally { await fixture.close(); }
});

test("decision forms follow the conventions and the table shows each statement", async ({ browser }) => {
  test.setTimeout(240_000);
  const fixture = await setup(browser, "decision-forms");
  try {
    const { owner, observer, unique } = fixture;
    const question = `What does the pilot include ${unique}?`;
    await addQuestion(owner, question);
    await checkUnderstanding(owner, question, `Two teams ${unique}`, `Checked ${unique}`);
    for (const page of [owner, observer]) await goToArea(page, "decision");
    const posts = countPosts(owner, "submit_agreement");
    await expectExperienceFloor(decisionPanel(owner), { present: [formOpener(decisionPanel(owner), "Propose decision wording")] });

    // A proposal: an empty wording is one problem; then the proposal opener is gone, the revision is offered and the focus is on the wording.
    const propose = await form(decisionPanel(owner), "Propose decision wording");
    const submitProposal = propose.getByRole("button", { name: "Propose decision wording", exact: true });
    await submitProposal.click();
    await expect(propose.getByRole("alert")).toHaveText("Not submitted: 1 field needs attention.");
    await expectProblems(propose, [["Decision wording", "Decision wording is required"]]);
    await expect(propose.getByLabel("Decision wording", { exact: true })).toBeFocused();
    expect(posts()).toBe(0);
    await expectExperienceFloor(onDemandUnit(owner, "propose-wording"), { present: [submitProposal, formOpener(decisionPanel(owner), "Propose decision wording")] });
    await propose.getByLabel("Decision wording", { exact: true }).fill(`Run a two-team pilot ${unique}`);
    await submitForm(owner, propose, "Propose decision wording", topicCommit("agreement"));
    await expect(formOpener(decisionPanel(owner), "Propose decision wording")).toHaveCount(0);
    await expect(formOpener(decisionPanel(owner), "Revise wording")).toBeVisible();
    await expect(decisionPanel(owner).getByRole("heading", { name: /^Decision wording v1 · Topic v\d+$/ })).toBeFocused();

    // A revision with the wording and the reason emptied: both problems, the focus on the wording; then version 2.
    const revise = await form(decisionPanel(owner), "Revise wording");
    await revise.getByLabel("Decision wording", { exact: true }).fill("");
    const submitRevision = revise.getByRole("button", { name: "Revise wording", exact: true });
    await submitRevision.click();
    await expect(revise.getByRole("alert")).toHaveText("Not submitted: 2 fields need attention.");
    await expectProblems(revise, [["Decision wording", "Decision wording is required"], ["Reason for revision", "Reason for revision is required"]]);
    await expect(revise.getByLabel("Decision wording", { exact: true })).toBeFocused();
    expect(posts()).toBe(1);
    await expectExperienceFloor(onDemandUnit(owner, "revise-wording"), { present: [submitRevision, formOpener(decisionPanel(owner), "Revise wording")] });
    await revise.getByLabel("Decision wording", { exact: true }).fill(`Run a reversible two-team pilot ${unique}`);
    await revise.getByLabel("Reason for revision", { exact: true }).fill(`Say that every step is reversible ${unique}`);
    await submitForm(owner, revise, "Revise wording", topicCommit("agreement"));
    await expect(decisionPanel(owner).getByRole("heading", { name: /^Decision wording v2 · Topic v\d+$/ })).toBeFocused();

    // A statement with nothing chosen: three problems; then Agree lands on the owner's own row of the table.
    const statement = await form(decisionPanel(owner), "Your statement");
    const submitStatement = statement.getByRole("button", { name: "Submit statement", exact: true });
    await submitStatement.click();
    await expect(statement.getByRole("alert")).toHaveText("Not submitted: 3 fields need attention.");
    await expectProblems(statement, [["Statement on this decision", "Choose a position"], ["Reason", "Reason is required"], ["Reason visibility", "Choose who can see your reason"]]);
    await expect(statement.getByLabel("Statement on this decision", { exact: true })).toBeFocused();
    expect(posts()).toBe(2);
    await expectExperienceFloor(onDemandUnit(owner, "record-statement"), { present: [submitStatement, formOpener(decisionPanel(owner), "Your statement")] });
    await statement.getByLabel("Statement on this decision", { exact: true }).selectOption("Agree");
    await statement.getByLabel("Reason", { exact: true }).fill(`The pilot is reversible ${unique}`);
    await statement.getByLabel("Reason visibility", { exact: true }).selectOption("RelatedMembers");
    // `submitForm` checks `Statement recorded.` and the focus on `#alignment-member-you`. Its request is the app's own Agree, sent again below.
    const ownerAgree = owner.waitForRequest(request => request.method() === "POST" && request.url().includes("submit_agreement"));
    await submitForm(owner, statement, "Submit statement", topicCommit("agreement"));
    const agreeSent = await ownerAgree;
    const ownRow = memberRow(decisionPanel(owner), `${OWNER} (you)`);
    await expect(stateCell(ownRow, "Statement on this decision")).toHaveAttribute("data-state", "agree");
    await expect(stateCell(ownRow, "Statement on this decision")).toHaveText("Agree (v2)");
    await expect(stateCell(memberRow(decisionPanel(owner), OBSERVER), "Statement on this decision")).toHaveText("Not stated");
    await expect(consensusLine(owner)).toHaveAttribute("data-state", "not-consensus");
    await expect(consensusLine(owner)).toHaveText("Not consensus — of 2 related members: 1 agree, 1 not stated");

    // The observer has no aligned understanding: the form says so before anything is sent and keeps the inputs; Agree is not sent.
    const refused = await form(decisionPanel(observer), "Your statement");
    const observerReason = `Observer agrees without a check ${unique}`;
    const observerPosts = countPosts(observer, "submit_agreement");
    await refused.getByLabel("Statement on this decision", { exact: true }).selectOption("Agree");
    await refused.getByLabel("Reason", { exact: true }).fill(observerReason);
    await refused.getByLabel("Reason visibility", { exact: true }).selectOption("Holder");
    const observerVersion = await shownTopicVersion(decisionPanel(observer));
    await expectAgreeBlocked(observer, refused, observerVersion, observerPosts);
    expect(observerPosts()).toBe(0);
    await expect(refused.getByLabel("Reason", { exact: true })).toHaveValue(observerReason);
    await expect(refused.getByLabel("Statement on this decision", { exact: true })).toHaveValue("Agree");
    // The server stays the authority: the same Agree, sent directly in the observer's session, is refused in the server's own words.
    const direct = await sendStatementDirectly(observer, agreeSent, { position: "Agree", reason: observerReason, audience: "Holder" });
    expect(direct.ok, direct.text).toBe(false);
    expect(direct.text).toContain(`Agreeing requires your aligned understanding check at Topic v${observerVersion}.`);
    await expect(refused.getByRole("combobox", { name: "Statement on this decision", exact: true })).toHaveAccessibleDescription(agreeNeedsAlignment(observerVersion));

    // The overview says only each member's own state and the counts.
    await goToArea(owner, "overview");
    await expect(areaStatus(owner)).toContainText("Your statement: Agree (v2) · Not consensus — 1 of 2 related members agree");
    await expect(areaStatus(owner)).not.toContainText(OBSERVER);
    await goToArea(observer, "overview");
    await expect(areaStatus(observer)).toContainText("Your statement: Not stated · Not consensus — 1 of 2 related members agree");
    await expect(areaStatus(observer)).not.toContainText(OWNER);
  } finally { await fixture.close(); }
});

test("a lost response keeps S-07 and S-08 drafts across an area move and read again, confirming once", async ({ browser }) => {
  test.setTimeout(240_000);
  const fixture = await setup(browser, "lost");
  try {
    const { owner, unique } = fixture;
    await addQuestion(owner, `What does the pilot include ${unique}?`);
    const understandingPosts = countPosts(owner, "submit_understanding");

    // The stance commits but its response is lost: the form stays open with its inputs and the unknown line, also after an area move.
    const stance = await form(understanding(owner), "Record stance");
    const reason = `Opposed until the scope is fixed ${unique}`;
    await stance.getByLabel("Position", { exact: true }).selectOption("Oppose");
    await stance.getByLabel("Reason", { exact: true }).fill(reason);
    await stance.getByLabel("Visibility", { exact: true }).selectOption({ label: "Only me" });
    const lostStance = await loseNextResponse(owner, "submit_understanding");
    await stance.getByRole("button", { name: "Record stance", exact: true }).click();
    await expect(stance.getByRole("alert")).toHaveText(formUnknown);
    const firstStance = lostStance();
    await expect(formOpener(understanding(owner), "Record stance")).toHaveAttribute("aria-expanded", "true");
    await goToArea(owner, "overview");
    // The overview's line follows the read: the stance was recorded.
    await expect(areaStatus(owner)).toContainText("Your stance: Oppose");
    await goToArea(owner, "understanding");
    await expect(formOpener(understanding(owner), "Record stance")).toHaveAttribute("aria-expanded", "true");
    const stanceBack = await form(understanding(owner), "Record stance");
    await expect(stanceBack.getByRole("alert")).toHaveText(formUnknown);
    await expect(stanceBack.getByLabel("Reason", { exact: true })).toHaveValue(reason);
    // A changed input is not sent; put back, the same request confirms the lost one.
    await stanceBack.getByLabel("Reason", { exact: true }).fill(`${reason} edited`);
    await stanceBack.getByRole("button", { name: "Record stance", exact: true }).click();
    await expect(stanceBack.getByRole("alert")).toHaveText(formUnconfirmedEdited);
    expect(understandingPosts()).toBe(1);
    await stanceBack.getByLabel("Reason", { exact: true }).fill(reason);
    const confirmingStance = owner.waitForRequest(request => request.method() === "POST" && request.url().includes("submit_understanding"));
    // The first attempt already committed. Confirm its receipt and focus, not a new read's timing.
    const stanceResult = await submitForm(owner, stanceBack, "Record stance", { post: "submit_understanding" });
    expectSameCommand(await confirmingStance, stanceResult, firstStance);
    expect(understandingPosts()).toBe(2);
    const afterStance = await readAgainReflected<UnderstandingRead>(owner, understanding(owner), "read_topic_understanding_reflected");
    expect(afterStance.my_stances.filter(record => record.reason === reason)).toEqual([
      expect.objectContaining({ stance_id: stanceResult.target_id }),
    ]);

    // A statement on a proposed wording: its response is lost, then read again and an area move keep the draft and its line.
    await goToArea(owner, "decision");
    const propose = await form(decisionPanel(owner), "Propose decision wording");
    await propose.getByLabel("Decision wording", { exact: true }).fill(`Run a two-team pilot ${unique}`);
    await submitForm(owner, propose, "Propose decision wording", topicCommit("agreement"));
    const agreementPosts = countPosts(owner, "submit_agreement");
    const statement = await form(decisionPanel(owner), "Your statement");
    const holdReason = `Holding until the dates are known ${unique}`;
    await statement.getByLabel("Statement on this decision", { exact: true }).selectOption("Hold");
    await statement.getByLabel("Reason", { exact: true }).fill(holdReason);
    await statement.getByLabel("Reason visibility", { exact: true }).selectOption("Holder");
    const lostStatement = await loseNextResponse(owner, "submit_agreement");
    await statement.getByRole("button", { name: "Submit statement", exact: true }).click();
    await expect(statement.getByRole("alert")).toHaveText(formUnknown);
    const firstStatement = lostStatement();
    await readAgainButton(owner).click();
    await expect(statement.getByRole("alert")).toHaveText(formUnknown);
    await goToArea(owner, "overview");
    await goToArea(owner, "decision");
    await expect(formOpener(decisionPanel(owner), "Your statement")).toHaveAttribute("aria-expanded", "true");
    const statementBack = await form(decisionPanel(owner), "Your statement");
    await expect(statementBack.getByRole("alert")).toHaveText(formUnknown);
    await expect(statementBack.getByLabel("Reason", { exact: true })).toHaveValue(holdReason);
    await expect(statementBack.getByLabel("Statement on this decision", { exact: true })).toHaveValue("Hold");
    const confirmingStatement = owner.waitForRequest(request => request.method() === "POST" && request.url().includes("submit_agreement"));
    const statementResult = await submitForm(owner, statementBack, "Submit statement", { post: "submit_agreement" });
    expectSameCommand(await confirmingStatement, statementResult, firstStatement);
    expect(agreementPosts()).toBe(2);
    await expect(stateCell(memberRow(decisionPanel(owner), `${OWNER} (you)`), "Statement on this decision")).toHaveAttribute("data-state", "hold");
    const afterStatement = await readAgainReflected<AgreementRead>(owner, decisionPanel(owner), "read_topic_agreement_reflected");
    expect(afterStatement.history.filter(record => record.handle === OWNER && record.reason === holdReason)).toHaveLength(1);
  } finally { await fixture.close(); }
});
