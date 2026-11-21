import { mkdtempSync, rmSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { randomUUID } from "node:crypto";
import { expect, test } from "@playwright/test";
import type { Locator, Page, Request } from "@playwright/test";
import {
  commit, commitWorkbench, evidenceChoice, expectExperienceFloor, form, formOutcome, formUnconfirmedEdited, formUnknown, goToArea, loseNextResponse, openDisclosure, openEvidence,
  recordAnchor, register, relationAnchor, seedTopic, signIn, workbench,
} from "./support";
import type { LostResponse } from "./support";

const ownerPassword = process.env.TRACER_OWNER_PASSWORD;
if (!process.env.IDEAPOT_CLI || !ownerPassword) throw new Error("Set IDEAPOT_CLI and TRACER_OWNER_PASSWORD");

type FormsTopic = { purpose: string; memo: string; material: string; cited: string; plain: string; invariant: string; invariantStatement: string };

/** Counts the workbench commands the page sends from now on. */
function countWorkbenchPosts(page: Page): () => number {
  let posts = 0;
  page.on("request", (request: Request) => {
    if (request.method() === "POST" && request.url().includes("submit_workbench")) posts++;
  });
  return () => posts;
}

/**
 * A tracer topic with one public material, a claim citing it, a claim without evidence and one invariant, all seeded through the CLI;
 * its owner is signed in on the evidence and claims area.
 */
async function openFormsTopic(page: Page, directory: string, unique: string): Promise<FormsTopic> {
  const purpose = `Forms purpose ${unique}`;
  const topic = seedTopic(directory, `workbench-forms-${unique}`, { owner: "tracer_owner", title: `Workbench forms ${unique}`, purpose, members: ["tracer_observer"], related: [] });
  const memo = `Forms memo ${unique}`;
  const material = register(directory, topic, memo).target_id;
  const claim = (body: string, evidence: { material_id: string; version: number }[]) =>
    workbench(directory, topic, "tracer_owner", { RecordClaim: { body, form: "Claim", state: "Uncertainty", evidence, condition: null, scope: null, review_result: null } }).target_id;
  const cited = claim(`The memo supports the pilot ${unique}`, [{ material_id: material, version: 1 }]);
  const plain = claim(`The pilot needs a second team ${unique}`, []);
  const invariantStatement = `Keep source provenance ${unique}`;
  const invariant = workbench(directory, topic, "tracer_owner", { ProposeInvariant: { statement: invariantStatement, source: "Team charter", applicability: "Every claim" } }).target_id;
  await signIn(page, "tracer_owner", ownerPassword!);
  await openEvidence(page, topic);
  return { purpose, memo, material, cited, plain, invariant, invariantStatement };
}

/** The confirming request is the lost one, byte for byte, and its result is the lost result: the command is recorded once. */
function expectSameCommand(confirmed: { request: Request; result: { target_id: string } }, lost: LostResponse) {
  expect(confirmed.request.postData()).toBe(lost.body);
  const lostResult: { target_id: string } = JSON.parse(lost.text);
  expect(confirmed.result.target_id).toBe(lostResult.target_id);
}

/** Each named control of `scope` is invalid and described by its problem. */
async function expectProblems(scope: Locator, problems: [string, string | RegExp][]) {
  for (const [name, problem] of problems) {
    await expect(scope.getByLabel(name, { exact: true })).toHaveAttribute("aria-invalid", "true");
    await expect(scope.getByLabel(name, { exact: true })).toHaveAccessibleDescription(problem);
  }
}

/** What an on-demand form draws as one unit: its opener beside its success sentence and the form's region (`{base}-toggle`, its row, and `{base}-form` are children of it), so the floor measures the opener too. */
const disclosure = (page: Page, base: string) => page.locator(`#${base}-toggle`).locator("xpath=../..");

test("purpose and invariant forms show every problem at once and land on what changed", async ({ browser }) => {
  test.setTimeout(150_000);
  const directory = mkdtempSync(join(tmpdir(), "ideapot-workbench-forms-topic-"));
  const context = await browser.newContext();
  try {
    const unique = randomUUID();
    const page = await context.newPage();
    const seeded = await openFormsTopic(page, directory, unique);
    const posts = countWorkbenchPosts(page);

    // Purpose: the form starts from the current purpose; emptied with no reason, both problems are shown and the focus goes to the first.
    const purpose = await form(page, "Revise purpose");
    const submitPurpose = purpose.getByRole("button", { name: "Revise purpose", exact: true });
    await expect(purpose.getByLabel("Purpose", { exact: true })).toHaveValue(seeded.purpose);
    await purpose.getByLabel("Purpose", { exact: true }).fill("");
    await submitPurpose.click();
    await expect(purpose.getByRole("alert")).toHaveText("Not submitted: 2 fields need attention.");
    await expectProblems(purpose, [["Purpose", "Purpose is required"], ["Change reason", "A change reason is required"]]);
    await expect(purpose.getByLabel("Purpose", { exact: true })).toBeFocused();
    expect(posts()).toBe(0);
    await expectExperienceFloor(disclosure(page, "revise-purpose"), { present: [submitPurpose, page.getByRole("button", { name: "Revise the purpose", exact: true })] });
    const newPurpose = `Pilot with two teams ${unique}`;
    await purpose.getByLabel("Purpose", { exact: true }).fill(newPurpose);
    await purpose.getByLabel("Change reason", { exact: true }).fill("Scope grew");
    // `commit` checks that the form closed, `Purpose revised.` beside its opener and the focus on the header's purpose line.
    await commit(page, purpose, "Revise purpose");
    expect(posts()).toBe(1);
    const purposeAgain = await form(page, "Revise purpose");
    await expect(purposeAgain.getByLabel("Purpose", { exact: true })).toHaveValue(newPurpose);
    await expect(purposeAgain.getByLabel("Change reason", { exact: true })).toHaveValue("");

    // Propose: three empty fields, three problems, the focus on the statement; the new invariant takes the focus after the commit.
    const propose = await form(page, "Propose invariant");
    const submitProposal = propose.getByRole("button", { name: "Propose invariant", exact: true });
    await submitProposal.click();
    await expect(propose.getByRole("alert")).toHaveText("Not submitted: 3 fields need attention.");
    await expectProblems(propose, [
      ["Statement", "Invariant statement is required"], ["Source", "Invariant source is required"], ["Applicability", "Invariant applicability is required"],
    ]);
    await expect(propose.getByLabel("Statement", { exact: true })).toBeFocused();
    expect(posts()).toBe(1);
    await expectExperienceFloor(disclosure(page, "propose-invariant"), { present: [submitProposal, page.getByRole("button", { name: "Propose an invariant", exact: true })] });
    const proposedStatement = `Record every pilot team ${unique}`;
    await propose.getByLabel("Statement", { exact: true }).fill(proposedStatement);
    await propose.getByLabel("Source", { exact: true }).fill("Pilot charter");
    await propose.getByLabel("Applicability", { exact: true }).fill("Pilot claims");
    const proposed = await commit(page, propose, "Propose invariant");
    await expect(page.locator(`#${recordAnchor("invariant", proposed.target_id)}`)).toContainText(proposedStatement);

    // Revise: the form starts from the current invariant; an emptied statement and no reason are two problems, the focus on the statement.
    const record = page.locator(`#${recordAnchor("invariant", seeded.invariant)}`);
    const revise = await form(record, "Revise invariant");
    const submitRevision = revise.getByRole("button", { name: "Revise invariant", exact: true });
    await expect(revise.getByLabel("Statement", { exact: true })).toHaveValue(seeded.invariantStatement);
    await revise.getByLabel("Statement", { exact: true }).fill("");
    await submitRevision.click();
    await expect(revise.getByRole("alert")).toHaveText("Not submitted: 2 fields need attention.");
    await expectProblems(revise, [["Statement", "Invariant statement is required"], ["Change reason", "A change reason is required"]]);
    await expect(revise.getByLabel("Statement", { exact: true })).toBeFocused();
    expect(posts()).toBe(2);
    await expectExperienceFloor(disclosure(page, recordAnchor("revise-invariant", seeded.invariant)), { present: [submitRevision, record.getByRole("button", { name: "Revise this invariant", exact: true })] });
    const revisedStatement = `Keep exact source versions ${unique}`;
    await revise.getByLabel("Statement", { exact: true }).fill(revisedStatement);
    await revise.getByLabel("Change reason", { exact: true }).fill("Versions matter");
    await commit(page, revise, "Revise invariant");
    await expect(record.locator(":scope > p").first()).toHaveText(revisedStatement);
    const reviseAgain = await form(record, "Revise invariant");
    await expect(reviseAgain.getByLabel("Statement", { exact: true })).toHaveValue(revisedStatement);
    await expect(reviseAgain.getByLabel("Change reason", { exact: true })).toHaveValue("");
  } finally {
    await context.close();
    rmSync(directory, { recursive: true, force: true });
  }
});

test("claim review and relation forms show every problem at once and land on the claim or relation", async ({ browser }) => {
  test.setTimeout(150_000);
  const directory = mkdtempSync(join(tmpdir(), "ideapot-workbench-forms-claims-"));
  const context = await browser.newContext();
  try {
    const unique = randomUUID();
    const page = await context.newPage();
    const seeded = await openFormsTopic(page, directory, unique);
    const posts = countWorkbenchPosts(page);

    // Review: the confirmation condition exists only for a conditional assumption.
    const claim = page.locator(`#${recordAnchor("claim", seeded.plain)}`);
    const review = await form(claim, "Review claim");
    const submitReview = review.getByRole("button", { name: "Review claim", exact: true });
    await expect(review.getByLabel("Confirmation condition", { exact: true })).toHaveCount(0);
    await review.getByLabel("Verification state", { exact: true }).selectOption({ label: "Conditional assumption" });
    await expect(review.getByLabel("Confirmation condition", { exact: true })).toBeVisible();
    // A verified fact with no result and no evidence: two problems in screen order, nothing sent, the focus on the first.
    await review.getByLabel("Verification state", { exact: true }).selectOption({ label: "Verified fact" });
    await expect(review.getByLabel("Confirmation condition", { exact: true })).toHaveCount(0);
    await submitReview.click();
    await expect(review.getByRole("alert")).toHaveText("Not submitted: 2 fields need attention.");
    await expectProblems(review, [["Review result", "A review result is required"]]);
    const evidence = review.getByRole("group", { name: "Readable evidence", exact: true });
    await expect(evidence).toHaveAttribute("aria-invalid", "true");
    await expect(evidence).toHaveAccessibleDescription(/A verified fact requires readable evidence/);
    await expect(review.getByLabel("Review result", { exact: true })).toBeFocused();
    expect(posts()).toBe(0);
    await expectExperienceFloor(disclosure(page, recordAnchor("review-claim", seeded.plain)), { present: [submitReview, claim.getByRole("button", { name: "Review this claim", exact: true })] });
    // Leaving the verified fact clears the evidence problem, and the count follows.
    await review.getByLabel("Verification state", { exact: true }).selectOption({ label: "Uncertainty" });
    await expect(evidence).not.toHaveAttribute("aria-invalid");
    await expect(review.getByRole("alert")).toHaveText("Not submitted: 1 field needs attention.");
    await review.getByLabel("Review result", { exact: true }).fill(`Still unmeasured ${unique}`);
    await expect(review.getByRole("alert")).toHaveCount(0);
    // `commit` checks the closed form, `Review recorded.` beside its opener and the focus on the reviewed claim.
    await commit(page, review, "Review claim");
    expect(posts()).toBe(1);
    const reviewAgain = await form(claim, "Review claim");
    await expect(reviewAgain.getByLabel("Verification state", { exact: true })).toHaveValue("");
    await expect(reviewAgain.getByLabel("Review result", { exact: true })).toHaveValue("");

    // Relate: an empty submit is three problems, the focus on the first claim.
    const relate = await form(page, "Relate claims");
    const submitRelation = relate.getByRole("button", { name: "Relate claims", exact: true });
    await submitRelation.click();
    await expect(relate.getByRole("alert")).toHaveText("Not submitted: 3 fields need attention.");
    await expectProblems(relate, [["From claim", "Choose a claim."], ["Relation kind", "Choose a relation kind"], ["To claim", "Choose a claim."]]);
    await expect(relate.getByLabel("From claim", { exact: true })).toBeFocused();
    expect(posts()).toBe(1);
    await expectExperienceFloor(disclosure(page, "relate-claims"), { present: [submitRelation, page.getByRole("button", { name: "Relate two claims", exact: true })] });
    // The same claim on both sides is a problem of the second claim; nothing is sent.
    await relate.getByLabel("From claim", { exact: true }).selectOption(recordAnchor("claim", seeded.cited));
    await relate.getByLabel("Relation kind", { exact: true }).selectOption({ label: "Depends on" });
    await relate.getByLabel("To claim", { exact: true }).selectOption(recordAnchor("claim", seeded.cited));
    await submitRelation.click();
    await expect(relate.getByRole("alert")).toHaveText("Not submitted: 1 field needs attention.");
    await expectProblems(relate, [["To claim", "a claim cannot relate to itself"]]);
    await expect(relate.getByLabel("To claim", { exact: true })).toBeFocused();
    expect(posts()).toBe(1);
    await relate.getByLabel("To claim", { exact: true }).selectOption(recordAnchor("claim", seeded.plain));
    // `commit` checks the focus on the new relation's row.
    await commit(page, relate, "Relate claims");
    await expect(page.locator(`#${relationAnchor("Depends on", seeded.cited, seeded.plain)}`)).toContainText("Depends on");
  } finally {
    await context.close();
    rmSync(directory, { recursive: true, force: true });
  }
});

test("objection forms raise, maintain and resolve with the same conventions", async ({ browser }) => {
  test.setTimeout(150_000);
  const directory = mkdtempSync(join(tmpdir(), "ideapot-workbench-forms-objections-"));
  const context = await browser.newContext();
  try {
    const unique = randomUUID();
    const page = await context.newPage();
    const seeded = await openFormsTopic(page, directory, unique);
    const posts = countWorkbenchPosts(page);
    const claim = page.locator(`#${recordAnchor("claim", seeded.cited)}`);

    // Raise: a missing reason is one problem; nothing is sent and the focus goes to it.
    const raise = await form(claim, "Raise objection");
    const submitObjection = raise.getByRole("button", { name: "Raise objection", exact: true });
    await raise.getByLabel("Target cited evidence", { exact: true }).selectOption(evidenceChoice(seeded.material, 1));
    await submitObjection.click();
    await expect(raise.getByRole("alert")).toHaveText("Not submitted: 1 field needs attention.");
    await expectProblems(raise, [["Reason", "An objection reason is required"]]);
    await expect(raise.getByLabel("Reason", { exact: true })).toBeFocused();
    expect(posts()).toBe(0);
    await expectExperienceFloor(disclosure(page, recordAnchor("raise-objection", seeded.cited)), { present: [submitObjection, claim.getByRole("button", { name: "Raise an objection", exact: true })] });
    const reason = `The memo predates the pilot ${unique}`;
    await raise.getByLabel("Reason", { exact: true }).fill(reason);
    // `commit` checks `Objection raised.` and the focus on the new objection.
    const raised = await commit(page, raise, "Raise objection");
    const objection = page.locator(`#${recordAnchor("objection", raised.target_id)}`);
    await expect(objection).toContainText(reason);
    await expect(objection).toContainText("Reviewing");

    // Maintain: no rule of its own; the commit lands on the objection.
    const maintain = await form(objection, "Maintain objection");
    await expectExperienceFloor(disclosure(page, recordAnchor("maintain-objection", raised.target_id)), { present: [maintain.getByRole("button", { name: "Maintain objection", exact: true }), objection.getByRole("button", { name: "Maintain this objection", exact: true })] });
    await commit(page, maintain, "Maintain objection");
    await expect(objection).toContainText("tracer_owner maintained their position");

    // Resolve: the acceptance fields exist only for an accepted objection.
    const resolve = await form(objection, "Resolve objection");
    const submitResolution = resolve.getByRole("button", { name: "Resolve objection", exact: true });
    const acceptance = resolve.getByRole("group", { name: "Readable evidence", exact: true });
    await expect(resolve.getByLabel("Verification state", { exact: true })).toHaveCount(0);
    await expect(resolve.getByLabel("Review result", { exact: true })).toHaveCount(0);
    await expect(acceptance).toHaveCount(0);
    await resolve.getByLabel("Resolution", { exact: true }).selectOption("Accepted");
    await expect(resolve.getByLabel("Verification state", { exact: true })).toBeVisible();
    await expect(acceptance).toBeVisible();
    // An empty acceptance: three problems, the focus on the verification state.
    await submitResolution.click();
    await expect(resolve.getByRole("alert")).toHaveText("Not submitted: 3 fields need attention.");
    await expectProblems(resolve, [["Verification state", /Choose a verification state/], ["Review result", "A review result is required"]]);
    await expect(acceptance).toHaveAttribute("aria-invalid", "true");
    await expect(acceptance).toHaveAccessibleDescription(/Accepting an objection requires readable evidence/);
    await expect(resolve.getByLabel("Verification state", { exact: true })).toBeFocused();
    expect(posts()).toBe(2);
    await expectExperienceFloor(disclosure(page, recordAnchor("resolve-objection", raised.target_id)), { present: [submitResolution, objection.getByRole("button", { name: "Resolve this objection", exact: true })] });
    // Accepted with public evidence and an Uncertainty review: the objection corrects the claim's state, which the record shows.
    await resolve.getByLabel("Verification state", { exact: true }).selectOption({ label: "Uncertainty" });
    const accepted = `The memo was checked again ${unique}`;
    await resolve.getByLabel("Review result", { exact: true }).fill(accepted);
    await acceptance.getByRole("checkbox", { name: `${seeded.memo} v1`, exact: true }).check();
    // `commit` checks that the finished objection no longer offers the form, `Resolution recorded.` and the focus on the objection.
    await commit(page, resolve, "Resolve objection");
    await expect(objection).toContainText("Accepted · Resolved by tracer_owner");
    await expect(objection).toContainText(`Corrected after objection: Uncertainty → Uncertainty; result ${accepted}`);
    await expect(objection.getByRole("button", { name: "Resolve this objection", exact: true })).toHaveCount(0);
    await expect(formOutcome(page, recordAnchor("resolve-objection", raised.target_id))).toHaveText("Resolution recorded.");
  } finally {
    await context.close();
    rmSync(directory, { recursive: true, force: true });
  }
});

test("a lost response keeps each form's inputs across an area move and confirming records once", async ({ browser }) => {
  test.setTimeout(180_000);
  const directory = mkdtempSync(join(tmpdir(), "ideapot-workbench-forms-lost-"));
  const context = await browser.newContext();
  try {
    const unique = randomUUID();
    const page = await context.newPage();
    const seeded = await openFormsTopic(page, directory, unique);
    const posts = countWorkbenchPosts(page);

    // Revise invariant: the response is lost; the form stays open with its inputs, also after a move to the overview and back.
    const record = page.locator(`#${recordAnchor("invariant", seeded.invariant)}`);
    const revise = await form(record, "Revise invariant");
    const revisedStatement = `Keep exact source versions ${unique}`;
    await revise.getByLabel("Statement", { exact: true }).fill(revisedStatement);
    await revise.getByLabel("Change reason", { exact: true }).fill("Versions matter");
    const lostRevision = await loseNextResponse(page, "submit_workbench");
    await revise.getByRole("button", { name: "Revise invariant", exact: true }).click();
    await expect(revise.getByRole("alert")).toHaveText(formUnknown);
    const firstRevision = lostRevision();
    await expect(record.getByRole("button", { name: "Revise this invariant", exact: true })).toHaveAttribute("aria-expanded", "true");
    await goToArea(page, "overview");
    await goToArea(page, "evidence");
    // Back on the screen the form is still open: the opener says so before anything reopens it.
    await expect(record.getByRole("button", { name: "Revise this invariant", exact: true })).toHaveAttribute("aria-expanded", "true");
    const reviseBack = await form(record, "Revise invariant");
    await expect(reviseBack.getByRole("alert")).toHaveText(formUnknown);
    await expect(reviseBack.getByLabel("Statement", { exact: true })).toHaveValue(revisedStatement);
    await expect(reviseBack.getByLabel("Change reason", { exact: true })).toHaveValue("Versions matter");
    const confirmedRevision = await commitWorkbench(page, reviseBack, "Revise invariant");
    expectSameCommand(confirmedRevision, firstRevision);
    // One revision: the history holds the proposal and this version only.
    const history = await openDisclosure(page.getByRole("region", { name: "Invariants", exact: true }), "Change history");
    await expect(history.getByRole("listitem")).toHaveCount(2);
    expect(posts()).toBe(2);

    // Relate: after a lost response, changed input is not sent and is not reported as a problem; put back, the same request is confirmed.
    const relate = await form(page, "Relate claims");
    await relate.getByLabel("From claim", { exact: true }).selectOption(recordAnchor("claim", seeded.cited));
    await relate.getByLabel("Relation kind", { exact: true }).selectOption({ label: "Depends on" });
    await relate.getByLabel("To claim", { exact: true }).selectOption(recordAnchor("claim", seeded.plain));
    const lostRelation = await loseNextResponse(page, "submit_workbench");
    await relate.getByRole("button", { name: "Relate claims", exact: true }).click();
    await expect(relate.getByRole("alert")).toHaveText(formUnknown);
    const firstRelation = lostRelation();
    await expect(page.getByRole("button", { name: "Relate two claims", exact: true })).toHaveAttribute("aria-expanded", "true");
    await relate.getByLabel("Relation kind", { exact: true }).selectOption({ label: "Disputes" });
    await relate.getByRole("button", { name: "Relate claims", exact: true }).click();
    await expect(relate.getByRole("alert")).toHaveText(formUnconfirmedEdited);
    await expect(relate.locator('[aria-invalid="true"]')).toHaveCount(0);
    expect(posts()).toBe(3);
    await relate.getByLabel("Relation kind", { exact: true }).selectOption({ label: "Depends on" });
    const confirmedRelation = await commitWorkbench(page, relate, "Relate claims");
    expectSameCommand(confirmedRelation, firstRelation);
    await expect(page.locator(`#${relationAnchor("Depends on", seeded.cited, seeded.plain)}`)).toHaveCount(1);
    await expect(page.locator(`#${relationAnchor("Disputes", seeded.cited, seeded.plain)}`)).toHaveCount(0);

    // Raise: the lost objection is confirmed once.
    const claim = page.locator(`#${recordAnchor("claim", seeded.cited)}`);
    const raise = await form(claim, "Raise objection");
    const reason = `The memo predates the pilot ${unique}`;
    await raise.getByLabel("Reason", { exact: true }).fill(reason);
    const lostObjection = await loseNextResponse(page, "submit_workbench");
    await raise.getByRole("button", { name: "Raise objection", exact: true }).click();
    await expect(raise.getByRole("alert")).toHaveText(formUnknown);
    const firstObjection = lostObjection();
    await expect(claim.getByRole("button", { name: "Raise an objection", exact: true })).toHaveAttribute("aria-expanded", "true");
    await expect(raise.getByLabel("Reason", { exact: true })).toHaveValue(reason);
    const confirmedObjection = await commitWorkbench(page, raise, "Raise objection");
    expectSameCommand(confirmedObjection, firstObjection);
    await expect(claim.locator('article[id^="objection-"]').filter({ hasText: reason })).toHaveCount(1);
    const objection = page.locator(`#${recordAnchor("objection", confirmedObjection.result.target_id)}`);

    // Maintain: the lost position is confirmed once.
    const maintain = await form(objection, "Maintain objection");
    const maintained = `Still holds after the audit ${unique}`;
    await maintain.getByLabel("Known reason", { exact: true }).fill(maintained);
    const lostPosition = await loseNextResponse(page, "submit_workbench");
    await maintain.getByRole("button", { name: "Maintain objection", exact: true }).click();
    await expect(maintain.getByRole("alert")).toHaveText(formUnknown);
    const firstPosition = lostPosition();
    await expect(objection.getByRole("button", { name: "Maintain this objection", exact: true })).toHaveAttribute("aria-expanded", "true");
    await expect(maintain.getByLabel("Known reason", { exact: true })).toHaveValue(maintained);
    const confirmedPosition = await commitWorkbench(page, maintain, "Maintain objection");
    expectSameCommand(confirmedPosition, firstPosition);
    await expect(objection.getByText(maintained, { exact: false })).toHaveCount(1);

    // Resolve as unresolved: the lost resolution is confirmed once and the opener stays for a later resolution.
    const resolve = await form(objection, "Resolve objection");
    const unresolved = `Waiting for the second team ${unique}`;
    await resolve.getByLabel("Resolution", { exact: true }).selectOption("Unresolved");
    await resolve.getByLabel("Known reason", { exact: true }).fill(unresolved);
    const lostResolution = await loseNextResponse(page, "submit_workbench");
    await resolve.getByRole("button", { name: "Resolve objection", exact: true }).click();
    await expect(resolve.getByRole("alert")).toHaveText(formUnknown);
    const firstResolution = lostResolution();
    await expect(objection.getByRole("button", { name: "Resolve this objection", exact: true })).toHaveAttribute("aria-expanded", "true");
    await expect(resolve.getByLabel("Resolution", { exact: true })).toHaveValue("Unresolved");
    await expect(resolve.getByLabel("Known reason", { exact: true })).toHaveValue(unresolved);
    const confirmedResolution = await commitWorkbench(page, resolve, "Resolve objection");
    expectSameCommand(confirmedResolution, firstResolution);
    await expect(objection).toContainText("Unresolved · Resolved by tracer_owner");
    await expect(objection.getByText(unresolved, { exact: false })).toHaveCount(1);
    // A final resolution whose response is lost: the objection is already accepted in the next read, yet the recovery form stays
    // open with its inputs and message, and submitting it unchanged confirms the same request once.
    const resolveFinal = await form(objection, "Resolve objection");
    const finalReason = `Checked against the memo ${unique}`;
    await resolveFinal.getByLabel("Resolution", { exact: true }).selectOption("Accepted");
    await resolveFinal.getByLabel("Known reason", { exact: true }).fill(finalReason);
    await resolveFinal.getByLabel("Verification state", { exact: true }).selectOption({ label: "Uncertainty" });
    await resolveFinal.getByLabel("Review result", { exact: true }).fill(`Confirmed ${unique}`);
    await resolveFinal.getByRole("group", { name: "Readable evidence", exact: true }).getByRole("checkbox", { name: `${seeded.memo} v1`, exact: true }).check();
    const lostFinal = await loseNextResponse(page, "submit_workbench");
    await resolveFinal.getByRole("button", { name: "Resolve objection", exact: true }).click();
    await expect(resolveFinal.getByRole("alert")).toHaveText(formUnknown);
    const firstFinal = lostFinal();
    // The server recorded it: the read shows the objection finished, but the form is not taken away.
    await expect(objection).toContainText("Accepted · Resolved by tracer_owner");
    await expect(objection.getByRole("button", { name: "Resolve this objection", exact: true })).toHaveAttribute("aria-expanded", "true");
    await expect(resolveFinal.getByRole("alert")).toHaveText(formUnknown);
    await expect(resolveFinal.getByLabel("Known reason", { exact: true })).toHaveValue(finalReason);
    const confirmedFinal = await commitWorkbench(page, resolveFinal, "Resolve objection");
    expectSameCommand(confirmedFinal, firstFinal);
    await expect(objection.getByRole("button", { name: "Resolve this objection", exact: true })).toHaveCount(0);
    // Six lost commands and their six confirmations; the changed relation sent nothing.
    expect(posts()).toBe(12);
  } finally {
    await context.close();
    rmSync(directory, { recursive: true, force: true });
  }
});
