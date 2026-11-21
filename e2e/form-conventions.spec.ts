import { mkdtempSync, rmSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { randomUUID } from "node:crypto";
import { expect, test } from "@playwright/test";
import type { Page, Request } from "@playwright/test";
import {
  commit, commitWorkbench, claimFocusDeferred, expectExperienceFloor, form, formUnconfirmedEdited, formUnknown, goToArea, loseNextResponse, openEvidence, recordAnchor, recordClaimOutcome, register, seedTopic, signIn,
} from "./support";

const ownerPassword = process.env.TRACER_OWNER_PASSWORD;
if (!process.env.IDEAPOT_CLI || !ownerPassword) throw new Error("Set IDEAPOT_CLI and TRACER_OWNER_PASSWORD");

type RecordClaimAction = { RecordClaim: { body: string; form: string; state: string; evidence: { material_id: string; version: number }[]; condition: string | null } };

/** Counts the workbench commands the page sends from now on. */
function countWorkbenchPosts(page: Page): () => number {
  let posts = 0;
  page.on("request", (request: Request) => {
    if (request.method() === "POST" && request.url().includes("submit_workbench")) posts++;
  });
  return () => posts;
}

/** A tracer topic whose owner has one readable material, signed in on its evidence and claims area. */
async function openClaimTopic(page: Page, directory: string, unique: string, withMemo = true): Promise<{ topic: string; memo: string }> {
  const topic = seedTopic(directory, `form-conventions-${unique}`, { owner: "tracer_owner", title: `Form conventions ${unique}`, purpose: `Claim form conventions ${unique}`, members: [], related: [] });
  const memo = `Form memo ${unique}`;
  if (withMemo) register(directory, topic, memo);
  await signIn(page, "tracer_owner", ownerPassword!);
  await openEvidence(page, topic);
  return { topic, memo };
}

test("the claim form shows every problem at once and moves focus to the first", async ({ browser }) => {
  test.setTimeout(120_000);
  const directory = mkdtempSync(join(tmpdir(), "ideapot-form-problems-"));
  const context = await browser.newContext();
  try {
    const unique = randomUUID();
    const page = await context.newPage();
    const { memo } = await openClaimTopic(page, directory, unique);
    const posts = countWorkbenchPosts(page);
    const record = await form(page, "Record claim");
    const submit = record.getByRole("button", { name: "Record claim", exact: true });

    // The confirmation condition exists only for a conditional assumption.
    await expect(record.getByLabel("Confirmation condition", { exact: true })).toHaveCount(0);
    await record.getByLabel("Verification state", { exact: true }).selectOption({ label: "Conditional assumption" });
    await expect(record.getByLabel("Confirmation condition", { exact: true })).toBeVisible();
    await record.getByLabel("Contribution form", { exact: true }).selectOption({ label: "Claim" });

    // An empty body and an empty condition: both are shown at once, nothing is sent, and the focus goes to the first on the screen.
    await submit.click();
    await expect(record.getByRole("alert")).toHaveText("Not submitted: 2 fields need attention.");
    for (const [name, reason] of [["Claim body", "Claim body is required"], ["Confirmation condition", "A confirmation condition is required for a conditional assumption"]]) {
      await expect(record.getByLabel(name, { exact: true })).toHaveAttribute("aria-invalid", "true");
      await expect(record.getByLabel(name, { exact: true })).toHaveAccessibleDescription(reason);
    }
    await expect(record.getByLabel("Claim body", { exact: true })).toBeFocused();
    expect(posts()).toBe(0);

    // Fixing the first leaves the second, and the focus goes to it on the next submit.
    await record.getByLabel("Claim body", { exact: true }).fill(`Capacity may hold ${unique}`);
    await expect(record.getByLabel("Claim body", { exact: true })).not.toHaveAttribute("aria-invalid");
    await expect(record.getByRole("alert")).toHaveText("Not submitted: 1 field needs attention.");
    await submit.click();
    await expect(record.getByRole("alert")).toHaveText("Not submitted: 1 field needs attention.");
    await expect(record.getByLabel("Confirmation condition", { exact: true })).toBeFocused();
    expect(posts()).toBe(0);

    // The condition is kept while it is hidden and comes back as typed.
    await record.getByLabel("Confirmation condition", { exact: true }).fill("Measure peak load");
    await expect(record.getByRole("alert")).toHaveCount(0);
    await record.getByLabel("Verification state", { exact: true }).selectOption({ label: "Uncertainty" });
    await expect(record.getByLabel("Confirmation condition", { exact: true })).toHaveCount(0);
    await record.getByLabel("Verification state", { exact: true }).selectOption({ label: "Conditional assumption" });
    await expect(record.getByLabel("Confirmation condition", { exact: true })).toHaveValue("Measure peak load");

    // A verified fact without a review result and evidence: two problems in screen order, the focus on the first.
    await record.getByLabel("Verification state", { exact: true }).selectOption({ label: "Verified fact" });
    await submit.click();
    await expect(record.getByRole("alert")).toHaveText("Not submitted: 2 fields need attention.");
    await expect(record.getByLabel("Review result", { exact: true })).toHaveAccessibleDescription("A review result is required for a verified fact");
    await expect(record.getByRole("group", { name: "Readable evidence", exact: true })).toHaveAccessibleDescription("A verified fact requires readable evidence");
    await expect(record.getByLabel("Review result", { exact: true })).toBeFocused();
    expect(posts()).toBe(0);
    // The error state of the open form (the form and its Close button) meets the experience floor, the checkbox included.
    await expectExperienceFloor(page.locator("#record-claim-form"), { present: [submit, record.getByRole("checkbox", { name: `${memo} v1`, exact: true })] });

    // Positive control: with the problem gone the same submit sends one request, and the hidden condition is not in it.
    await record.getByLabel("Verification state", { exact: true }).selectOption({ label: "Uncertainty" });
    const sent = await commitWorkbench<RecordClaimAction>(page, record, "Record claim");
    expect(posts()).toBe(1);
    expect(sent.payload.request.action.RecordClaim.state).toBe("Uncertainty");
    expect(sent.payload.request.action.RecordClaim.condition).toBeNull();
  } finally {
    await context.close();
    rmSync(directory, { recursive: true, force: true });
  }
});

test("a recorded claim closes the form and takes the focus", async ({ browser }) => {
  test.setTimeout(120_000);
  const directory = mkdtempSync(join(tmpdir(), "ideapot-form-recorded-"));
  const context = await browser.newContext();
  try {
    const unique = randomUUID();
    const page = await context.newPage();
    const { memo } = await openClaimTopic(page, directory, unique);
    const body = `Capacity will hold ${unique}`;
    const condition = `Measure peak load ${unique}`;
    const record = await form(page, "Record claim");
    await record.getByLabel("Claim body", { exact: true }).fill(body);
    await record.getByLabel("Contribution form", { exact: true }).selectOption({ label: "Opinion" });
    await record.getByLabel("Verification state", { exact: true }).selectOption({ label: "Conditional assumption" });
    await record.getByLabel("Confirmation condition", { exact: true }).fill(condition);
    await record.getByLabel("Review result", { exact: true }).fill(`Reviewed ${unique}`);
    await record.getByLabel("Valid scope", { exact: true }).fill(`Pilot only ${unique}`);
    await record.getByLabel(`${memo} v1`, { exact: true }).check();
    // `commit` checks that the form closed, the sentence beside its toggle, and the focus on the new claim.
    const recorded = await commit(page, record, "Record claim");
    const claim = page.locator(`#${recordAnchor("claim", recorded.target_id)}`);
    await expect(claim).toBeFocused();
    await expect(claim).toBeInViewport();
    await expect(claim.getByRole("heading", { name: body, exact: true })).toBeVisible();
    await expect(claim).toContainText(condition);
    await expect(recordClaimOutcome(page)).toHaveText("Claim recorded.");

    // Opening it again gives an empty form: nothing chosen, no condition, no sentence.
    const again = await form(page, "Record claim");
    await expect(again.getByLabel("Claim body", { exact: true })).toHaveValue("");
    await expect(again.getByLabel("Contribution form", { exact: true })).toHaveValue("");
    await expect(again.getByLabel("Verification state", { exact: true })).toHaveValue("");
    await expect(again.getByLabel("Review result", { exact: true })).toHaveValue("");
    await expect(again.getByLabel("Valid scope", { exact: true })).toHaveValue("");
    await expect(again.getByLabel("Confirmation condition", { exact: true })).toHaveCount(0);
    await expect(again.getByLabel(`${memo} v1`, { exact: true })).not.toBeChecked();
    // The condition was cleared with the rest, not only hidden.
    await again.getByLabel("Verification state", { exact: true }).selectOption({ label: "Conditional assumption" });
    await expect(again.getByLabel("Confirmation condition", { exact: true })).toHaveValue("");
    await expect(recordClaimOutcome(page)).toHaveCount(0);
  } finally {
    await context.close();
    rmSync(directory, { recursive: true, force: true });
  }
});

test("a lost response keeps the inputs and confirming records the claim once", async ({ browser }) => {
  test.setTimeout(120_000);
  const directory = mkdtempSync(join(tmpdir(), "ideapot-form-lost-"));
  const context = await browser.newContext();
  try {
    const unique = randomUUID();
    const page = await context.newPage();
    await openClaimTopic(page, directory, unique);
    const body = `The pilot starts on Monday ${unique}`;
    const posts = countWorkbenchPosts(page);
    const lost = await loseNextResponse(page, "submit_workbench");
    const record = await form(page, "Record claim");
    await record.getByLabel("Claim body", { exact: true }).fill(body);
    await record.getByLabel("Contribution form", { exact: true }).selectOption({ label: "Claim" });
    await record.getByLabel("Verification state", { exact: true }).selectOption({ label: "Uncertainty" });
    await record.getByRole("button", { name: "Record claim", exact: true }).click();
    await expect(record.getByRole("alert")).toHaveText(formUnknown);
    const first = lost();
    expect(posts()).toBe(1);

    // The form stays open with every input kept.
    await expect(page.getByRole("button", { name: "Record a claim", exact: true })).toHaveAttribute("aria-expanded", "true");
    await expect(record.getByLabel("Claim body", { exact: true })).toHaveValue(body);
    await expect(record.getByLabel("Contribution form", { exact: true })).toHaveValue("Claim");
    await expect(record.getByLabel("Verification state", { exact: true })).toHaveValue("Uncertainty");

    // Changed input that is also invalid is not sent either, and is not reported as a problem of its own: the earlier submission comes first.
    await record.getByLabel("Claim body", { exact: true }).fill("");
    await record.getByRole("button", { name: "Record claim", exact: true }).click();
    await expect(record.getByRole("alert")).toHaveText(formUnconfirmedEdited);
    await expect(record.getByLabel("Claim body", { exact: true })).not.toHaveAttribute("aria-invalid");
    await expect(record.getByLabel("Claim body", { exact: true })).not.toBeFocused();
    expect(posts()).toBe(1);

    // Changed input is not sent while the earlier submission is unconfirmed.
    await record.getByLabel("Claim body", { exact: true }).fill(`${body} (changed)`);
    await record.getByRole("button", { name: "Record claim", exact: true }).click();
    await expect(record.getByRole("alert")).toHaveText(formUnconfirmedEdited);
    expect(posts()).toBe(1);

    // Put back as it was, the same submit sends the very same request, and the claim is recorded once.
    await record.getByLabel("Claim body", { exact: true }).fill(body);
    const confirmed = await commitWorkbench<RecordClaimAction>(page, record, "Record claim");
    expect(confirmed.request.postData()).toBe(first.body);
    const lostResult: { target_id: string } = JSON.parse(first.text);
    expect(confirmed.result.target_id).toBe(lostResult.target_id);
    await expect(page.getByRole("heading", { name: body, exact: true })).toHaveCount(1);
  } finally {
    await context.close();
    rmSync(directory, { recursive: true, force: true });
  }
});

test("a draft and an unconfirmed submission outlive a move to another area", async ({ browser }) => {
  test.setTimeout(120_000);
  const directory = mkdtempSync(join(tmpdir(), "ideapot-form-areas-"));
  const context = await browser.newContext();
  try {
    const unique = randomUUID();
    const page = await context.newPage();
    const { memo } = await openClaimTopic(page, directory, unique);
    const body = `The pilot follows the audit ${unique}`;
    const record = await form(page, "Record claim");
    await record.getByLabel("Claim body", { exact: true }).fill(body);
    await record.getByLabel("Contribution form", { exact: true }).selectOption({ label: "Opinion" });
    await record.getByLabel("Verification state", { exact: true }).selectOption({ label: "Uncertainty" });
    await record.getByLabel(`${memo} v1`, { exact: true }).check();

    // A move to the overview and back keeps the open form and everything typed.
    await goToArea(page, "overview");
    await goToArea(page, "evidence");
    const back = await form(page, "Record claim");
    await expect(back.getByLabel("Claim body", { exact: true })).toHaveValue(body);
    await expect(back.getByLabel("Contribution form", { exact: true })).toHaveValue("Opinion");
    await expect(back.getByLabel("Verification state", { exact: true })).toHaveValue("Uncertainty");
    await expect(back.getByLabel(`${memo} v1`, { exact: true })).toBeChecked();

    // A lost response, then a move away and back: the form still says so, and confirming sends the very same request, once.
    const lost = await loseNextResponse(page, "submit_workbench");
    await back.getByRole("button", { name: "Record claim", exact: true }).click();
    await expect(back.getByRole("alert")).toHaveText(formUnknown);
    const first = lost();
    await goToArea(page, "decision");
    await goToArea(page, "evidence");
    const again = await form(page, "Record claim");
    await expect(again.getByRole("alert")).toHaveText(formUnknown);
    await expect(again.getByLabel("Claim body", { exact: true })).toHaveValue(body);
    const confirmed = await commitWorkbench<RecordClaimAction>(page, again, "Record claim");
    expect(confirmed.request.postData()).toBe(first.body);
    const lostResult: { target_id: string } = JSON.parse(first.text);
    expect(confirmed.result.target_id).toBe(lostResult.target_id);
    await expect(page.getByRole("heading", { name: body, exact: true })).toHaveCount(1);
  } finally {
    await context.close();
    rmSync(directory, { recursive: true, force: true });
  }
});

test("a problem in an empty evidence group takes the focus to the group", async ({ browser }) => {
  test.setTimeout(120_000);
  const directory = mkdtempSync(join(tmpdir(), "ideapot-form-empty-group-"));
  const context = await browser.newContext();
  try {
    const unique = randomUUID();
    const page = await context.newPage();
    await openClaimTopic(page, directory, unique, false);
    const record = await form(page, "Record claim");
    const group = record.getByRole("group", { name: "Readable evidence", exact: true });
    await expect(group.getByRole("checkbox")).toHaveCount(0);
    await record.getByLabel("Claim body", { exact: true }).fill(`Verified without material ${unique}`);
    await record.getByLabel("Contribution form", { exact: true }).selectOption({ label: "Claim" });
    await record.getByLabel("Verification state", { exact: true }).selectOption({ label: "Verified fact" });
    await record.getByLabel("Review result", { exact: true }).fill("Checked");
    await record.getByRole("button", { name: "Record claim", exact: true }).click();
    await expect(record.getByRole("alert")).toHaveText("Not submitted: 1 field needs attention.");
    await expect(group).toHaveAttribute("aria-invalid", "true");
    await expect(group).toHaveAccessibleDescription("A verified fact requires readable evidence");
    await expect(group).toBeFocused();
  } finally {
    await context.close();
    rmSync(directory, { recursive: true, force: true });
  }
});

test("a new claim takes the focus once it is shown, also when the official view was on while it arrived", async ({ browser }) => {
  test.setTimeout(120_000);
  const directory = mkdtempSync(join(tmpdir(), "ideapot-form-official-"));
  const context = await browser.newContext();
  try {
    const unique = randomUUID();
    const page = await context.newPage();
    await openClaimTopic(page, directory, unique);
    const body = `Recorded while the official view is on ${unique}`;
    const record = await form(page, "Record claim");
    await record.getByLabel("Claim body", { exact: true }).fill(body);
    await record.getByLabel("Contribution form", { exact: true }).selectOption({ label: "Claim" });
    await record.getByLabel("Verification state", { exact: true }).selectOption({ label: "Uncertainty" });

    // Hold the read that brings the new claim until the official view is on.
    let holding = false;
    let release: () => void = () => {};
    const gate = new Promise<void>(resolve => { release = resolve; });
    await page.route("**/*read_topic_workbench_reflected*", async route => {
      if (holding) await gate;
      await route.continue();
    });
    holding = true;
    const [posted] = await Promise.all([
      page.waitForResponse(candidate => candidate.request().method() === "POST" && candidate.url().includes("submit_workbench")),
      record.getByRole("button", { name: "Record claim", exact: true }).click(),
    ]);
    expect(posted.ok()).toBe(true);
    const recorded: { target_id: string } = await posted.json();
    await page.getByRole("button", { name: "Official view", exact: true }).click();
    await expect(page.getByRole("button", { name: "Official view", exact: true })).toHaveAttribute("aria-pressed", "true");
    holding = false;
    release();

    // The claim arrives while its record is hidden; going back to exploration shows it and moves the focus there.
    const claim = page.locator(`#${recordAnchor("claim", recorded.target_id)}`);
    await expect(claim).toHaveCount(1);
    // The app has seen the claim in the read while its record is hidden and deferred the focus: that, not elapsed time, is the barrier.
    await expect(claimFocusDeferred(page, recorded.target_id)).toHaveCount(1);
    await expect(claim).not.toBeFocused();
    await page.getByRole("button", { name: "Exploration view", exact: true }).click();
    await expect(claim).toBeFocused();
    await expect(claim).toBeInViewport();
  } finally {
    await context.close();
    rmSync(directory, { recursive: true, force: true });
  }
});
