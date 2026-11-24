import { execFileSync } from "node:child_process";
import { mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { randomUUID } from "node:crypto";
import { expect, test } from "@playwright/test";
import type { Locator, Page, Request } from "@playwright/test";
import {
  agreeNeedsAlignment, decisionCommit, decisionPanel as panel, expectActionAllowed, expectAgreeBlocked, form, formOpener, goToArea, keyQuestions, openDecision, openUnderstanding,
  readAgainButton, readAgainReflected, sendStatementDirectly, shownTopicVersion, signIn, submitForm, understanding,
} from "./support";

const cli = process.env.IDEAPOT_CLI;
const passwords = [process.env.TRACER_OWNER_PASSWORD, process.env.TRACER_OBSERVER_PASSWORD, process.env.TRACER_CONSULTANT_PASSWORD];
if (!cli || passwords.some(value => !value)) throw new Error("Set IDEAPOT_CLI and all three TRACER account passwords");

const handles = ["tracer_owner", "tracer_observer", "tracer_consultant"];
const reasons = ["Maintains implementation", "Checks product meaning", "Represents client context"];

/** Counts the POSTs the page sends to a URL containing `fragment` from now on. */
function countPosts(page: Page, fragment: string): () => number {
  let posts = 0;
  page.on("request", (request: Request) => {
    if (request.method() === "POST" && request.url().includes(fragment)) posts++;
  });
  return () => posts;
}
test("S-08 requires explicit versioned agreement, protects reasons, and previews only consensus", async ({ browser }) => {
  const directory = mkdtempSync(join(tmpdir(), "ideapot-consensus-"));
  const unique = randomUUID();
  const contexts = await Promise.all(passwords.map(() => browser.newContext()));
  try {
    const topic = seedTopic(directory, unique);
    const pages = await Promise.all(contexts.map(context => context.newPage()));
    for (const [index, page] of pages.entries()) {
      await signIn(page, handles[index], passwords[index]!, { defaultTimeout: null });
      await openDecision(page, topic);
    }
    const [owner, member, consultant] = pages;
    const question = `What does this decision include ${unique}?`;
    // The key question is added on the understanding area; the wording and statements are on the decision area.
    for (const page of pages) await goToArea(page, "understanding");
    const add = await form(understanding(owner), "Add key question");
    await add.getByLabel("Key question", { exact: true }).fill(question);
    await submitForm(owner, add, "Add key question", decisionCommit("understanding"));
    for (const page of pages) await expect(keyQuestions(understanding(page)).getByText(question, { exact: true })).toBeVisible();
    for (const page of pages) await goToArea(page, "decision");
    await reloadAgreement(owner);
    const wording = `Use a bounded pilot ${unique}`;
    const conditions = "Only reversible operations are included.";
    const uncertainty = "The pilot duration still needs review.";
    const ownerPosts = countPosts(owner, "submit_agreement");
    const propose = await form(panel(owner), "Propose decision wording");
    await propose.getByRole("button", { name: "Propose decision wording", exact: true }).click();
    await expect(propose.getByRole("alert")).toHaveText("Not submitted: 1 field needs attention.");
    await expect(propose.getByLabel("Decision wording", { exact: true })).toHaveAttribute("aria-invalid", "true");
    await expect(propose.getByLabel("Decision wording", { exact: true })).toHaveAccessibleDescription("Decision wording is required");
    await expect(propose.getByLabel("Decision wording", { exact: true })).toBeFocused();
    expect(ownerPosts()).toBe(0);
    await propose.getByLabel("Decision wording", { exact: true }).fill(wording);
    await propose.getByLabel("Conditions (optional)", { exact: true }).fill(conditions);
    await propose.getByLabel("Known uncertainty (optional)", { exact: true }).fill(uncertainty);
    await submitForm(owner, propose, "Propose decision wording", decisionCommit("agreement"));
    for (const page of pages) await expect(panel(page).getByRole("heading", { name: /^Decision wording v1/ })).toBeVisible();
    const ownerStatement = await form(panel(owner), "Your statement");
    await expect(ownerStatement.getByRole("combobox", { name: "Statement on this decision", exact: true })).toHaveValue("");
    // S-12 defaults apply to material registration and stances, not decision reasons.
    await expect(ownerStatement.getByRole("combobox", { name: "Reason visibility", exact: true })).toHaveValue("");
    const postsBeforeStatement = ownerPosts();
    // The owner has no aligned understanding: the Statement's description starts with what Agree needs, before any problem.
    const ownerVersion = await shownTopicVersion(panel(owner));
    const needs = agreeNeedsAlignment(ownerVersion);
    await ownerStatement.getByRole("button", { name: "Submit statement", exact: true }).click();
    // Every problem at once, in field order, with the focus on the first; nothing is sent.
    await expect(ownerStatement.getByRole("alert")).toHaveText("Not submitted: 3 fields need attention.");
    for (const [role, name, description] of [
      ["combobox", "Statement on this decision", `${needs} Choose a position`],
      ["textbox", "Reason", "Reason is required"],
      ["combobox", "Reason visibility", "Choose who can see your reason"],
    ] as const) {
      await expect(ownerStatement.getByRole(role, { name, exact: true })).toHaveAttribute("aria-invalid", "true");
      await expect(ownerStatement.getByRole(role, { name, exact: true })).toHaveAccessibleDescription(description);
    }
    await expect(ownerStatement.getByRole("combobox", { name: "Statement on this decision", exact: true })).toBeFocused();
    expect(ownerPosts()).toBe(postsBeforeStatement);
    // This invalidated form stays mounted until its errors are cleared below: the owner's other area visits use a second tab.
    await ownerStatement.evaluate(element => { Reflect.set(element, "invalidated", true); });
    await fillStatement(ownerStatement, "Agree", "Holder", "I agree before checking understanding");
    // Agree is blocked in the form before anything is sent (the server's refusal is checked directly below, once an Agree request exists).
    await expectAgreeBlocked(owner, ownerStatement, ownerVersion, ownerPosts);
    expect(ownerPosts()).toBe(postsBeforeStatement);
    await expect(ownerStatement.getByLabel("Reason", { exact: true })).toHaveValue("I agree before checking understanding");

    const privateAnswer = `Private alignment answer ${unique}`;
    const privateCheckReason = `Private alignment reason ${unique}`;
    await align(member, question, privateAnswer, privateCheckReason);
    const sharedReason = `Shared decision reason ${unique}`;
    const memberStatement = await form(panel(member), "Your statement");
    await fillStatement(memberStatement, "Agree", "RelatedMembers", sharedReason);
    const memberAgree = member.waitForRequest(request => request.method() === "POST" && request.url().includes("submit_agreement"));
    await submitForm(member, memberStatement, "Submit statement", decisionCommit("agreement"));
    // The server stays the authority: the app's own Agree request, sent again as a new command in the owner's session, is refused in its words.
    const direct = await sendStatementDirectly(owner, await memberAgree, { position: "Agree", reason: "I agree before checking understanding", audience: "Holder" });
    expect(direct.ok, direct.text).toBe(false);
    expect(direct.text).toContain(`Agreeing requires your aligned understanding check at Topic v${ownerVersion}.`);
    const privateReason = `Private hold reason ${unique}`;
    const consultantStatement = await form(panel(consultant), "Your statement");
    await fillStatement(consultantStatement, "Hold", "Holder", privateReason);
    await submitForm(consultant, consultantStatement, "Submit statement", decisionCommit("agreement"));
    const ownerPanel = panel(owner);
    await expect(ownerPanel.getByText("Not consensus — of 3 related members: 1 agree, 1 hold, 1 not stated", { exact: true })).toBeVisible();
    for (const reason of reasons) await expect(ownerPanel.getByText(reason, { exact: true })).toBeVisible();
    const ownerRow = ownerPanel.getByRole("row").filter({ hasText: "tracer_owner" });
    await expect(ownerRow).toContainText("Not stated");
    const memberRow = ownerPanel.getByRole("row").filter({ hasText: "tracer_observer" });
    await expect(memberRow).toContainText("Agree (v1)");
    await expect(memberRow).toContainText(sharedReason);
    await expect(memberRow).toContainText("Not shared with you");
    const consultantRow = ownerPanel.getByRole("row").filter({ hasText: "tracer_consultant" });
    await expect(consultantRow).toContainText("Hold (v1)");
    await expect(consultantRow).toContainText("Reason not shared.");
    const preview = ownerPanel.getByRole("button", { name: "Preview official content", exact: true });
    await expect(preview).toHaveAttribute("aria-disabled", "true");
    await expect(preview).toHaveAccessibleDescription("Explicit agreement from all related members has not been collected. Silence or a product owner's sole declaration is not consensus.");
    await preview.click({ force: true });
    await expect(ownerPanel.getByRole("region", { name: "Official content preview" })).toHaveCount(0);
    for (const page of [owner, member]) {
      const response = page.waitForResponse(value => value.ok() && value.url().includes("read_topic_agreement_reflected"));
      await readAgainButton(page).click();
      const dto = await (await response).text();
      for (const surface of [await page.content(), await page.locator("body").ariaSnapshot(), await page.title(), dto]) {
        expect(surface).not.toContain(privateReason);
        if (page === owner) { expect(surface).not.toContain(privateAnswer); expect(surface).not.toContain(privateCheckReason); }
      }
    }
    // The understanding panel is on its own area now: its screen carries no one else's private reason or check either.
    // The owner looks in a second tab of the same session, so the invalidated statement form stays mounted on the first.
    const ownerTab = await contexts[0]!.newPage();
    await openUnderstanding(ownerTab, topic);
    await goToArea(member, "understanding");
    for (const page of [ownerTab, member]) {
      for (const surface of [await page.content(), await page.locator("body").ariaSnapshot(), await page.title()]) {
        expect(surface).not.toContain(privateReason);
        if (page === ownerTab) { expect(surface).not.toContain(privateAnswer); expect(surface).not.toContain(privateCheckReason); }
      }
    }
    await goToArea(member, "decision");
    await align(consultant, question, "I understand the pilot", "Understood independently");
    // The consultant's confirmed statement closed the form: it is opened again for the new statement.
    await form(panel(consultant), "Your statement");
    await fillStatement(consultantStatement, "Agree", "RelatedMembers", "The bounded pilot is appropriate");
    await submitForm(consultant, consultantStatement, "Submit statement", decisionCommit("agreement"));
    await align(ownerTab, question, "I understand the implementation scope", "Scope checked");
    // The owner's first tab never left the decision area: the statement form invalidated above is the same mounted form.
    await expect(ownerStatement).toHaveJSProperty("invalidated", true);
    await fillStatement(ownerStatement, "Agree", "RelatedMembers", "Implementation scope is explicit");
    await submitForm(owner, ownerStatement, "Submit statement", decisionCommit("agreement"));
    // The confirmed statement closed the form, but it stays mounted: a role query no longer reaches it, so the mounted node is addressed by its id.
    await expect(formOpener(panel(owner), "Your statement")).toHaveAttribute("aria-expanded", "false");
    const mountedStatement = owner.locator("#record-statement-form-element");
    await expect(mountedStatement).toBeHidden();
    await expect(ownerStatement).toHaveCount(0);
    // Positive control: the mounted form still holds its controls, so the absence checks below look at real controls.
    await expect(mountedStatement.locator("select, textarea")).toHaveCount(3);
    await expect(mountedStatement.locator('[aria-invalid="true"]')).toHaveCount(0);
    await expect(mountedStatement.locator("#record-statement-position")).not.toHaveAttribute("aria-describedby");
    await expect(mountedStatement).toHaveJSProperty("invalidated", true);
    await expect(ownerPanel.getByText("Consensus — all 3 related members agree to wording v1.", { exact: true })).toBeVisible();
    await expectActionAllowed(preview);
    await preview.click();
    const official = ownerPanel.getByRole("region", { name: "Official content preview" });
    await expect(official).toBeFocused();
    await owner.keyboard.press("Escape");
    await expect(official).toHaveCount(0);
    await expect(preview).toBeFocused();
    await preview.click();
    await expect(official).toBeFocused();
    await official.getByRole("button", { name: "Close preview", exact: true }).click();
    await expect(official).toHaveCount(0);
    await expect(preview).toBeFocused();
    await preview.click();
    await expect(official).toContainText(wording);
    await expect(official).toContainText(conditions);
    await expect(official).toContainText("Agreed by");
    for (const handle of handles) await expect(official).toContainText(handle);
    await expect(official).toContainText("This preview does not formalize the decision.");
    const revise = await form(panel(owner), "Revise wording");
    await expect(revise.getByLabel("Decision wording", { exact: true })).toHaveValue(wording);
    await expect(revise.getByLabel("Conditions (optional)", { exact: true })).toHaveValue(conditions);
    await expect(revise.getByLabel("Known uncertainty (optional)", { exact: true })).toHaveValue(uncertainty);
    await revise.getByLabel("Decision wording", { exact: true }).fill(`${wording}, with an explicit review`);
    const postsBeforeRevision = ownerPosts();
    await revise.getByRole("button", { name: "Revise wording", exact: true }).click();
    await expect(revise.getByRole("alert")).toHaveText("Not submitted: 1 field needs attention.");
    await expect(revise.getByLabel("Reason for revision", { exact: true })).toHaveAttribute("aria-invalid", "true");
    await expect(revise.getByLabel("Reason for revision", { exact: true })).toHaveAccessibleDescription("Reason for revision is required");
    await expect(revise.getByLabel("Reason for revision", { exact: true })).toBeFocused();
    expect(ownerPosts()).toBe(postsBeforeRevision);
    await revise.getByLabel("Reason for revision", { exact: true }).fill("Clarify the review boundary");
    await submitForm(owner, revise, "Revise wording", decisionCommit("agreement"));
    await expect(ownerPanel.getByRole("heading", { name: /^Decision wording v2/ })).toBeVisible();
    const revised = await reloadAgreement(owner);
    expect(revised.decision).toMatchObject({ wording: `${wording}, with an explicit review`, conditions, uncertainty });
    await expect(ownerPanel.getByText("Not consensus — of 3 related members: 3 not stated", { exact: true })).toBeVisible();
    await expect(official).toHaveCount(0);
    await ownerPanel.getByText("Statement history", { exact: true }).click();
    await expect(ownerPanel.getByText("tracer_observer: Agree (v1)", { exact: true })).toBeVisible();
    await expect(ownerPanel.getByText("tracer_consultant: Hold (v1)", { exact: true })).toBeVisible();
    await ownerPanel.getByText("Earlier wording versions", { exact: true }).click();
    await expect(ownerPanel.getByRole("heading", { name: /^Decision wording v1/ })).toBeVisible();
    // Optional context can still be removed deliberately from the next revision (the confirmed revision closed the form; opened again, it follows the read).
    const reviseAgain = await form(panel(owner), "Revise wording");
    await expect(reviseAgain.getByLabel("Decision wording", { exact: true })).toHaveValue(`${wording}, with an explicit review`);
    await expect(reviseAgain.getByLabel("Conditions (optional)", { exact: true })).toHaveValue(conditions);
    await reviseAgain.getByLabel("Conditions (optional)", { exact: true }).fill("");
    await reviseAgain.getByLabel("Known uncertainty (optional)", { exact: true }).fill("");
    await reviseAgain.getByLabel("Reason for revision", { exact: true }).fill("Remove the pilot limitations explicitly");
    await submitForm(owner, reviseAgain, "Revise wording", decisionCommit("agreement"));
    expect((await reloadAgreement(owner)).decision).toMatchObject({ wording_version: 3, conditions: null, uncertainty: null });
  } finally {
    await Promise.all(contexts.map(context => context.close()));
    rmSync(directory, { recursive: true, force: true });
  }
});

test("S-08 retains competing drafts and recovers pinned versions only after explicit reload", async ({ browser }) => {
  const directory = mkdtempSync(join(tmpdir(), "ideapot-consensus-conflict-"));
  const contexts = await Promise.all([browser.newContext(), browser.newContext()]);
  try {
    const topic = seedTopic(directory, randomUUID());
    const [owner, member] = await Promise.all(contexts.map(context => context.newPage()));
    for (const [index, page] of [owner, member].entries()) {
      await signIn(page, handles[index], passwords[index]!, { defaultTimeout: null });
      await openDecision(page, topic);
    }
    const before = await reloadAgreement(owner);
    const draft = await form(panel(owner), "Propose decision wording");
    await draft.getByLabel("Decision wording", { exact: true }).fill("Retained competing wording");
    await draft.getByLabel("Conditions (optional)", { exact: true }).fill("Retained draft condition");
    const winner = await form(panel(member), "Propose decision wording");
    await winner.getByLabel("Decision wording", { exact: true }).fill("Winning first proposal");
    await winner.getByLabel("Conditions (optional)", { exact: true }).fill("Winning condition");
    await winner.getByLabel("Known uncertainty (optional)", { exact: true }).fill("Winning uncertainty");
    await submitForm(member, winner, "Propose decision wording", decisionCommit("agreement"));
    await expect(panel(owner).getByRole("heading", { name: /^Decision wording v1/ })).toBeVisible();
    await expect(draft.getByLabel("Decision wording", { exact: true })).toHaveValue("Retained competing wording");
    const rejected = owner.waitForResponse(response => response.url().includes("submit_agreement"));
    await draft.getByRole("button", { name: "Propose decision wording", exact: true }).click();
    const losing = (await rejected).request().postDataJSON().request.action.ProposeDecision;
    expect(losing.topic_version).toBe(before.topic_version);
    await expect(draft.getByRole("alert")).toContainText("Context changed since you loaded it");
    await reloadAgreement(owner);
    // Read again finds the decision the conflicted proposal lost to: the proposal's draft moves into the revision, and the proposal is no longer offered.
    await expect(formOpener(panel(owner), "Propose decision wording")).toHaveCount(0);
    const recovered = await form(panel(owner), "Revise wording");
    await expect(recovered.getByLabel("Decision wording", { exact: true })).toHaveValue("Retained competing wording");
    await expect(recovered.getByLabel("Conditions (optional)", { exact: true })).toHaveValue("Retained draft condition");
    await recovered.getByLabel("Reason for revision", { exact: true }).fill("Use the retained proposal");
    await submitForm(owner, recovered, "Revise wording", decisionCommit("agreement"));
    await expect(panel(member).getByRole("heading", { name: /^Decision wording v2/ })).toBeVisible();
    const memberDraft = await form(panel(member), "Revise wording");
    await expect(memberDraft.getByLabel("Decision wording", { exact: true })).toHaveValue("Retained competing wording");
    await memberDraft.getByLabel("Decision wording", { exact: true }).fill("Member edit started on v2");
    await memberDraft.getByLabel("Reason for revision", { exact: true }).fill("Retain a stale edit");
    const advance = await form(panel(owner), "Revise wording");
    await advance.getByLabel("Decision wording", { exact: true }).fill("Owner advances to v3");
    await advance.getByLabel("Reason for revision", { exact: true }).fill("Advance while member is editing");
    await submitForm(owner, advance, "Revise wording", decisionCommit("agreement"));
    await expect(panel(member).getByRole("heading", { name: /^Decision wording v3/ })).toBeVisible();
    await expect(memberDraft.getByLabel("Decision wording", { exact: true })).toHaveValue("Member edit started on v2");
    const stale = member.waitForResponse(response => response.url().includes("submit_agreement"));
    await memberDraft.getByRole("button", { name: "Revise wording", exact: true }).click();
    expect((await stale).request().postDataJSON().request.action.ReviseDecision.wording_version).toBe(2);
    await expect(memberDraft.getByRole("alert")).toContainText("Context changed since you loaded it");
    await expect(memberDraft.getByLabel("Reason for revision", { exact: true })).toHaveValue("Retain a stale edit");
    await memberDraft.getByLabel("Reason for revision", { exact: true }).fill("");
    await memberDraft.getByRole("button", { name: "Revise wording", exact: true }).click();
    // A conflict is no unknown outcome: the field rules come first.
    await expect(memberDraft.getByLabel("Reason for revision", { exact: true })).toHaveAttribute("aria-invalid", "true");
    await expect(memberDraft.getByRole("alert")).toHaveText("Not submitted: 1 field needs attention.");
    await reloadAgreement(member);
    await expect(memberDraft.locator('[aria-invalid="true"]')).toHaveCount(0);
    await expect(memberDraft.getByRole("alert")).toHaveCount(0);
    await expect(memberDraft.getByLabel("Reason for revision", { exact: true })).not.toHaveAttribute("aria-describedby");
    await memberDraft.getByLabel("Reason for revision", { exact: true }).fill("Retain a stale edit");
    await submitForm(member, memberDraft, "Revise wording", decisionCommit("agreement"));
    expect((await reloadAgreement(member)).decision).toMatchObject({ wording_version: 4, wording: "Member edit started on v2", conditions: "Retained draft condition" });
  } finally {
    await Promise.all(contexts.map(context => context.close()));
    rmSync(directory, { recursive: true, force: true });
  }
});

test("S-08 reuses outcome-unknown proposal and statement requests across live wording changes", async ({ browser }) => {
  const directory = mkdtempSync(join(tmpdir(), "ideapot-consensus-retry-"));
  const contexts = await Promise.all([browser.newContext(), browser.newContext()]);
  try {
    const topic = seedTopic(directory, randomUUID());
    const [owner, member] = await Promise.all(contexts.map(context => context.newPage()));
    for (const [index, page] of [owner, member].entries()) {
      await signIn(page, handles[index], passwords[index]!, { defaultTimeout: null });
      await openDecision(page, topic);
    }
    const proposal = await form(panel(owner), "Propose decision wording");
    await proposal.getByLabel("Decision wording", { exact: true }).fill("Proposal with a lost acknowledgement");
    await proposal.getByLabel("Conditions (optional)", { exact: true }).fill("Keep this condition");
    const lostProposal = await loseAcknowledgement(owner, proposal, "Propose decision wording");
    await expect(panel(owner).getByRole("heading", { name: /^Decision wording v1/ })).toBeVisible();
    await expect(panel(member).getByRole("heading", { name: /^Decision wording v1/ })).toBeVisible();
    // The decision the lost proposal made is on the screen, yet the unconfirmed proposal keeps its opener, form and line (no revision form takes its place).
    await expect(formOpener(panel(owner), "Propose decision wording")).toHaveAttribute("aria-expanded", "true");
    await expect(proposal).toBeVisible();
    const revision = await form(panel(member), "Revise wording");
    await revision.getByLabel("Decision wording", { exact: true }).fill("Newer wording before receipt recovery");
    await revision.getByLabel("Reason for revision", { exact: true }).fill("Advance while the proposal outcome is unknown");
    await submitForm(member, revision, "Revise wording", decisionCommit("agreement"));
    await expect(panel(owner).getByRole("heading", { name: /^Decision wording v2/ })).toBeVisible();
    await reloadAgreement(owner);
    await expect(proposal.getByRole("alert")).toContainText("Outcome unknown:");
    await expect(proposal.getByLabel("Decision wording", { exact: true })).toHaveValue("Proposal with a lost acknowledgement");
    await expect(proposal.getByLabel("Conditions (optional)", { exact: true })).toHaveValue("Keep this condition");
    const proposalRetry = owner.waitForRequest(request => request.method() === "POST" && request.url().includes("submit_agreement"));
    const proposalResult = await submitForm(owner, proposal, "Propose decision wording", decisionCommit("agreement"));
    expect((await proposalRetry).postData()).toBe(lostProposal.body);
    expect(proposalResult.target_id).toBe(lostProposal.result.target_id);
    const afterProposal = await reloadAgreement(owner);
    expect(afterProposal.decision).toMatchObject({ wording_version: 2, wording: "Newer wording before receipt recovery" });
    expect(afterProposal.decision!.earlier_versions).toHaveLength(1);
    const statement = await form(panel(owner), "Your statement");
    const reason = `Hold with a lost acknowledgement ${randomUUID()}`;
    await fillStatement(statement, "Hold", "Holder", reason);
    const lostStatement = await loseAcknowledgement(owner, statement, "Submit statement");
    await expect(panel(member).getByRole("row").filter({ hasText: "tracer_owner" })).toContainText("Hold (v2)");
    const nextRevision = await form(panel(member), "Revise wording");
    await nextRevision.getByLabel("Decision wording", { exact: true }).fill("Wording v3 before statement recovery");
    await nextRevision.getByLabel("Reason for revision", { exact: true }).fill("Advance after the statement committed");
    await submitForm(member, nextRevision, "Revise wording", decisionCommit("agreement"));
    await expect(panel(owner).getByRole("heading", { name: /^Decision wording v3/ })).toBeVisible();
    const beforeRetry = await reloadAgreement(owner);
    await expect(statement.getByRole("alert")).toContainText("Outcome unknown:");
    await expect(statement.getByLabel("Reason", { exact: true })).toHaveValue(reason);
    await expect(statement.getByRole("combobox", { name: "Statement on this decision", exact: true })).toHaveValue("Hold");
    await expect(statement.getByRole("combobox", { name: "Reason visibility", exact: true })).toHaveValue("Holder");
    const statementRetry = owner.waitForRequest(request => request.method() === "POST" && request.url().includes("submit_agreement"));
    // The confirmed statement is on wording v2, which v3 replaced: the read no longer shows it in the owner's row, so the focus has no record to land on.
    const statementResult = await submitForm(owner, statement, "Submit statement", { ...decisionCommit("agreement"), noLanding: true });
    expect((await statementRetry).postData()).toBe(lostStatement.body);
    expect(statementResult.target_id).toBe(lostStatement.result.target_id);
    const afterRetry = await reloadAgreement(owner);
    expect(afterRetry.history).toEqual(beforeRetry.history);
    expect(afterRetry.history.filter(record => record.reason === reason)).toEqual([
      expect.objectContaining({ handle: "tracer_owner", position: "Hold", wording_version: 2 }),
    ]);
  } finally {
    await Promise.all(contexts.map(context => context.close()));
    rmSync(directory, { recursive: true, force: true });
  }
});

function seedTopic(directory: string, unique: string): string {
  const fixture = JSON.parse(readFileSync(join(__dirname, "fixtures", "tracer.json"), "utf8"));
  const key = `consensus-${unique}`;
  fixture.accounts.push({ handle: "tracer_consultant", password_env: "TRACER_CONSULTANT_PASSWORD" });
  fixture.topics = [{ key, owner: handles[0], title: `Consensus ${unique}`, purpose: "Review a precise decision", members: handles.slice(1), related: handles.map((handle, index) => ({ handle, reason: reasons[index] })) }];
  fixture.data_processing.approved_topics = [key];
  const path = join(directory, "fixture.json");
  writeFileSync(path, JSON.stringify(fixture));
  const seeded = JSON.parse(execFileSync(cli!, ["seed", "--fixture", path, "--json"], { encoding: "utf8", env: process.env, stdio: ["ignore", "pipe", "pipe"] }));
  return seeded.topics.find((value: { key: string }) => value.key === key).topic_id;
}

async function loseAcknowledgement(page: Page, target: Locator, name: string) {
  let body: string | null = null;
  let result: { target_id: string } | undefined;
  await page.route("**/*submit_agreement*", async route => {
    body = route.request().postData();
    const response = await route.fetch();
    expect(response.ok()).toBe(true);
    result = await response.json();
    await route.abort("failed");
  }, { times: 1 });
  await target.getByRole("button", { name, exact: true }).click();
  await expect(target.getByRole("alert")).toContainText("Outcome unknown:");
  expect(body).not.toBeNull();
  expect(result).toBeDefined();
  expect(JSON.parse(body!).request.command_id).toMatch(/^[0-9a-f-]{36}$/);
  return { body: body!, result: result! };
}

type AgreementSnapshot = {
  topic_version: number;
  decision: { wording_version: number; wording: string; conditions: string | null; uncertainty: string | null; earlier_versions: unknown[] } | null;
  history: { handle: string; reason: string | null; position: string; wording_version: number }[];
};
/** The S-08 read the panel applied after the header's `Read again`. */
const reloadAgreement = (page: Page) => readAgainReflected<AgreementSnapshot>(page, panel(page), "read_topic_agreement_reflected");

async function fillStatement(target: Locator, position: string, audience: string, reason: string) {
  await target.getByRole("combobox", { name: "Statement on this decision", exact: true }).selectOption(position);
  await target.getByRole("combobox", { name: "Reason visibility", exact: true }).selectOption(audience);
  await target.getByLabel("Reason", { exact: true }).fill(reason);
}
/** Checks understanding on the understanding area, then returns to the decision area. */
async function align(page: Page, question: string, answer: string, reason: string) {
  await goToArea(page, "understanding");
  const check = await form(understanding(page), "Check understanding");
  await check.getByLabel(question, { exact: true }).fill(answer);
  await check.getByLabel("Reason", { exact: true }).fill(reason);
  await submitForm(page, check, "Check understanding", decisionCommit("understanding"));
  await goToArea(page, "decision");
}
