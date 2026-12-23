import { readFileSync } from "node:fs";
import { join } from "node:path";
import { randomUUID } from "node:crypto";
import { expect, test } from "@playwright/test";
import { getPolicy } from "./sharing-policy";
import {
  approvalAfter, approvalBefore, approvalButton, approvalConflict, approvalDirect, approvalField, approvalForms, approvalNoCriteria, approvalNone, approvalOnlyAdmins, approvalOutcome,
  approvalPreview, approvalPreviewSection, approvalRow, approvalWhoCanEdit, approvalsPanel, ask, askDenied, confirmApproval, countPosts, expectFieldProblems, fillApprovalForm,
  openApprovalForm, openApprovals, openEvidence, openMembersFixture, openSession, permissionRow, seedMembersTopic, seedTopicAccounts, setSharingAdmin, signIn, signInMembers, refusalCode, expectUnknownTarget,
} from "./support";
import type { ApprovalDraft } from "./support";

const cli = process.env.IDEAPOT_CLI;
if (!cli || [process.env.TRACER_OWNER_PASSWORD, process.env.TRACER_OBSERVER_PASSWORD, process.env.TRACER_CONSULTANT_PASSWORD].some(value => !value)) {
  throw new Error("Set IDEAPOT_CLI and all three TRACER account passwords");
}
/** The model the seed approves and the deployment's fake model answers as. */
const approved = JSON.parse(readFileSync(join(__dirname, "fixtures", "tracer.json"), "utf8")).data_processing.model_id as string;
const previewButton = "Preview the change";
const timeAt = /\d{4}-\d{2}-\d{2} \d{2}:\d{2}:\d{2} UTC$/;

/**
 * Makes `tracer_observer` the one shared administrator among the topic's two accounts and the topic owner none (a topic owner is no administrator
 * by that fact), and returns what puts the earlier designations back: they are deployment-global.
 */
function designate(topic: string): () => void {
  const wanted: Record<string, boolean> = { tracer_owner: false, tracer_observer: true };
  const original: Record<string, boolean> = {};
  for (const [handle, designated] of Object.entries(wanted)) {
    original[handle] = getPolicy(cli!, handle, topic).can_edit;
    if (original[handle] !== designated) setSharingAdmin("tracer_owner", handle, designated);
  }
  return () => {
    for (const [handle, designated] of Object.entries(wanted)) if (original[handle] !== designated) setSharingAdmin("tracer_owner", handle, original[handle]);
  };
}

test("a shared administrator previews, approves, replaces and withdraws one topic's model approval; a stale preview records nothing, another topic is untouched and the private question follows", async ({ browser }) => {
  const fixture = await openMembersFixture(browser, "data-approval");
  const secondContext = await browser.newContext();
  let restore: (() => void) | undefined;
  try {
    const { unique } = fixture;
    const topics = ["a", "b"].map(key => seedTopicAccounts(fixture.directory, `data-approval-${key}-${unique}`, {
      owner: "tracer_owner", title: `Data approval ${key.toUpperCase()} ${unique}`, purpose: "Approve model data processing", members: ["tracer_observer"],
      related: [{ handle: "tracer_owner", reason: `Owns the topic ${key} ${unique}` }],
    }).topic);
    const [a, b] = topics;
    restore = designate(a);
    const [owner, observer] = fixture.pages;
    await signInMembers([owner, observer]);

    // The seed's approval: key version 1 by the seeding operator, in force, with no criteria on record, and the controls for the administrator.
    const read = await openApprovals(observer, a);
    expect(read.can_edit).toBe(true);
    expect(read.keys).toHaveLength(1);
    expect(read.keys[0]).toMatchObject({ version: 1, withdrawn: false, approver_handle: "tracer_owner", last_change: { kind: "approved", by_handle: "tracer_owner" } });
    expect(read.keys[0].approval).toMatchObject({ provider: "openai", purpose: "demo", model_id: approved, store_responses: false, hosted_tools: [] });
    await expect(permissionRow(approvalsPanel(observer), "Who can change")).toHaveText(approvalWhoCanEdit);
    await expect(approvalRow(observer, "State")).toHaveText("In force");
    await expect(approvalRow(observer, "Model")).toHaveText(approved);
    await expect(approvalRow(observer, "Response storage")).toHaveText("Off: the provider keeps no stored responses");
    await expect(approvalRow(observer, "Hosted tools")).toHaveText("None");
    await expect(approvalRow(observer, "Approved by")).toContainText("tracer_owner");
    await expect(approvalRow(observer, "Version")).toHaveText("Approval version 1");
    await expect(approvalRow(observer, "Criteria")).toHaveText(approvalNoCriteria);
    await expect(approvalRow(observer, "Last change")).toHaveText(new RegExp(`^Approved by tracer_owner on ${timeAt.source}`));
    await expect(approvalButton(observer, "Replace this approval")).toBeVisible();
    await expect(approvalButton(observer, "Withdraw this approval")).toBeVisible();
    await expect(approvalsPanel(observer).getByRole("form")).toHaveCount(0);

    // A replacement needs the model and all three criteria: an empty submit tells each problem and sends nothing.
    const replacement: ApprovalDraft = { model: "", note: `Legal holds only ${unique}`, reviewedOn: "2026-12-07" };
    const form = await openApprovalForm(observer, "Replace this approval", approvalForms.replace);
    await expect(approvalField(form, "model")).toHaveValue(approved);
    const previews = countPosts(observer, "preview_data_processing_change");
    await form.getByRole("button", { name: previewButton, exact: true }).click();
    await expectFieldProblems([
      [approvalField(form, "training"), "Confirm that the provider does not train on these requests."],
      [approvalField(form, "abuse"), "Confirm that you accept the abuse log retention and its exceptions."],
      [approvalField(form, "note"), "Write the exceptions you accept."],
      [approvalField(form, "reviewed"), "Enter the date as YYYY-MM-DD."],
    ]);
    expect(previews()).toBe(0);

    // The preview shows the approval in force and what would replace it, tied to the key's version, and records nothing.
    await fillApprovalForm(form, replacement);
    const first = await approvalPreview(observer, () => form.getByRole("button", { name: previewButton, exact: true }).click());
    expect(first.preview.version).toBe(1);
    expect(first.preview.before).toMatchObject({ model_id: approved, criteria: { training_use_excluded: null, abuse_log_retention_accepted: null, abuse_log_note: null, subprocessors_reviewed_on: null } });
    expect(first.preview.after).toMatchObject({ model_id: approved, store_responses: false, hosted_tools: [], criteria: { training_use_excluded: true, abuse_log_retention_accepted: true, abuse_log_note: replacement.note, subprocessors_reviewed_on: replacement.reviewedOn } });
    await expect(approvalPreviewSection(observer)).toContainText("Shown for approval version 1.");
    await expect(permissionRow(approvalBefore(observer), "Criteria")).toHaveText(approvalNoCriteria);
    await expect(permissionRow(approvalAfter(observer), "Abuse log (30 days)")).toContainText(replacement.note);
    await expect(permissionRow(approvalAfter(observer), "Subprocessors")).toHaveText(`List reviewed on ${replacement.reviewedOn}`);

    // Meanwhile another session of the administrator replaces the same key: version 2.
    const other = await secondContext.newPage();
    await signIn(other, "tracer_observer", process.env.TRACER_OBSERVER_PASSWORD!);
    await openApprovals(other, a);
    const otherForm = await openApprovalForm(other, "Replace this approval", approvalForms.replace);
    await fillApprovalForm(otherForm, { model: "", note: `Second administrator ${unique}`, reviewedOn: "2026-12-06" });
    await approvalPreview(other, () => otherForm.getByRole("button", { name: previewButton, exact: true }).click());
    await confirmApproval(other, "Confirm approval");
    await expect(approvalOutcome(other)).toHaveText("The approval was recorded.");
    await expect(approvalRow(other, "Version")).toHaveText("Approval version 2");

    // The stale preview is refused and records nothing: the screen reads again and asks for a new preview.
    const stale = await confirmApproval(observer, "Confirm approval");
    expect(stale.ok).toBe(false);
    await expect(approvalsPanel(observer).getByRole("alert")).toHaveText(approvalConflict);
    await expect(approvalPreviewSection(observer)).toHaveCount(0);
    await expect(approvalRow(observer, "Version")).toHaveText("Approval version 2");
    await expect(approvalRow(observer, "Abuse log (30 days)")).toContainText(`Second administrator ${unique}`);
    await expect(approvalOutcome(observer)).toHaveCount(0);

    // Previewed again against version 2, the same draft is recorded as version 3 by this administrator, with its criteria and one history line.
    const reopened = await openApprovalForm(observer, "Replace this approval", approvalForms.replace);
    const second = await approvalPreview(observer, () => reopened.getByRole("button", { name: previewButton, exact: true }).click());
    expect(second.preview.version).toBe(2);
    expect(second.preview.before).toMatchObject({ criteria: { abuse_log_note: `Second administrator ${unique}` } });
    await confirmApproval(observer, "Confirm approval");
    await expect(approvalOutcome(observer)).toHaveText("The approval was recorded.");
    await expect(approvalRow(observer, "Version")).toHaveText("Approval version 3");
    await expect(approvalRow(observer, "Abuse log (30 days)")).toContainText(replacement.note);
    await expect(approvalRow(observer, "Training use")).toContainText("does not train");
    await expect(approvalRow(observer, "Approved by")).toContainText("tracer_observer");
    await expect(approvalRow(observer, "Last change")).toHaveText(new RegExp(`^Replaced by tracer_observer on ${timeAt.source}`));

    // Another topic's approval did not move.
    const untouched = await openApprovals(observer, b);
    expect(untouched.keys[0]).toMatchObject({ version: 1, withdrawn: false, approver_handle: "tracer_owner" });
    await expect(approvalRow(observer, "Version")).toHaveText("Approval version 1");
    await expect(approvalRow(observer, "Approved by")).toContainText("tracer_owner");

    // A withdrawal: the preview leaves nothing in force; afterwards the key is withdrawn, it is a new version and the owner's question is refused.
    await openApprovals(observer, a);
    const withdrawal = await approvalPreview(observer, () => approvalButton(observer, "Withdraw this approval").click());
    expect(withdrawal.preview.version).toBe(3);
    expect(withdrawal.preview.before).not.toBeNull();
    expect(withdrawal.preview.after).toBeNull();
    await expect(approvalAfter(observer)).toHaveText("No approval: nothing is sent for this provider and purpose.");
    await confirmApproval(observer, "Confirm withdrawal");
    await expect(approvalOutcome(observer)).toHaveText("The approval was withdrawn.");
    await expect(approvalRow(observer, "State")).toHaveText("Withdrawn: nothing is sent for this approval");
    await expect(approvalRow(observer, "Version")).toHaveText("Approval version 4");
    await expect(approvalRow(observer, "Last change")).toHaveText(new RegExp(`^Withdrawn by tracer_observer on ${timeAt.source}`));
    await expect(approvalButton(observer, "Withdraw this approval")).toHaveCount(0);
    await askDenied(owner, a, `Is anything sent while the approval is withdrawn ${unique}?`);

    // The other topic's private question is still answered.
    await openEvidence(owner, b);
    await openSession(owner);
    await ask(owner, `Is the other topic still approved ${unique}?`);

    // Approving again starts from nothing in force (version 4) and brings the question back.
    await openApprovals(observer, a);
    const again = await openApprovalForm(observer, "Approve model data processing", approvalForms.first);
    await fillApprovalForm(again, { model: "", note: `Approved again ${unique}`, reviewedOn: "2026-12-08" });
    const reapproval = await approvalPreview(observer, () => again.getByRole("button", { name: previewButton, exact: true }).click());
    expect(reapproval.preview.version).toBe(4);
    expect(reapproval.preview.before).toBeNull();
    await expect(approvalBefore(observer)).toHaveText("No approval is in force for this provider and purpose.");
    await confirmApproval(observer, "Confirm approval");
    await expect(approvalRow(observer, "State")).toHaveText("In force");
    await expect(approvalRow(observer, "Version")).toHaveText("Approval version 5");
    await openEvidence(owner, a);
    await openSession(owner);
    await ask(owner, `Is the approval back ${unique}?`);
  } finally {
    restore?.();
    await secondContext.close();
    await fixture.close();
  }
});

test("a member without authority sees the approvals and no control, the server refuses their writes like an unknown topic, a forged approver is the actor and an unapproved topic is approved from its panel", async ({ browser }) => {
  const fixture = await openMembersFixture(browser, "data-approval-authority");
  let restore: (() => void) | undefined;
  try {
    const { unique } = fixture;
    const { topic: a, ownerId } = seedMembersTopic(fixture, "data-approval-authority");
    const c = seedTopicAccounts(fixture.directory, `data-approval-unapproved-${unique}`, {
      owner: "tracer_owner", title: `Data approval unapproved ${unique}`, purpose: "Start without approval", members: ["tracer_observer"],
      related: [{ handle: "tracer_owner", reason: `Owns the unapproved topic ${unique}` }], approved: false,
    }).topic;
    restore = designate(a);
    await signInMembers(fixture.pages);
    const [owner, observer, consultant] = fixture.pages;

    // The topic owner reads the approval and is offered nothing: ownership grants no authority.
    const ownerRead = await openApprovals(owner, a);
    expect(ownerRead.can_edit).toBe(false);
    expect(ownerRead.keys).toHaveLength(1);
    await expect(permissionRow(approvalsPanel(owner), "Who can change")).toHaveText(approvalOnlyAdmins);
    await expect(approvalRow(owner, "State")).toHaveText("In force");
    await expect(approvalRow(owner, "Model")).toHaveText(approved);
    await expect(approvalRow(owner, "Approved by")).toContainText("tracer_owner");
    await expect(approvalsPanel(owner).getByRole("button")).toHaveCount(0);
    await expect(approvalsPanel(owner).locator("form, input, textarea")).toHaveCount(0);

    // Direct requests: the owner (no administrator) and the consultant (no member) are refused, preview and write alike, as an unknown topic is.
    const request = {
      command_id: randomUUID(), topic_id: a, provider: "openai", purpose: "demo", expected_version: 1,
      settings: { model_id: approved, store_responses: false, hosted_tools: [], criteria: { training_use_excluded: true, abuse_log_retention_accepted: true, abuse_log_note: "Direct request", subprocessors_reviewed_on: "2026-12-07" } },
    };
    const refusals: string[] = [];
    for (const page of [owner, consultant]) {
      for (const endpoint of ["preview_data_processing_change", "apply_data_processing_change"] as const) {
        const refused = await approvalDirect(page, endpoint, { request }, owner);
        expect(refused.ok, `${endpoint}: ${refused.text}`).toBe(false);
        refusals.push(refused.text);
      }
    }
    const unknown = await approvalDirect(observer, "apply_data_processing_change", { request: { ...request, topic_id: randomUUID() } }, owner);
    expect(unknown.ok).toBe(false);
    for (const text of [...refusals, unknown.text]) expectUnknownTarget(text);
    expect(new Set([...refusals, unknown.text]).size).toBe(1);
    const unchanged = await openApprovals(observer, a);
    expect(unchanged.keys[0]).toMatchObject({ version: 1, approver_handle: "tracer_owner" });

    // The administrator's request can name another approver and the topic owner's account: the record carries the signed-in person.
    const forged = await approvalDirect(observer, "apply_data_processing_change", {
      request: { ...request, command_id: randomUUID(), approver_id: ownerId, settings: { ...request.settings, approver_id: ownerId } },
    }, observer);
    expect(forged.ok, forged.text).toBe(true);
    const recorded = await openApprovals(observer, a);
    expect(recorded.keys[0]).toMatchObject({ version: 2, approver_handle: "tracer_observer", last_change: { kind: "replaced", by_handle: "tracer_observer" } });
    // The same version again is a stale request: refused, nothing recorded.
    const stale = await approvalDirect(observer, "apply_data_processing_change", { request: { ...request, command_id: randomUUID() } }, observer);
    expect(stale.ok).toBe(false);
    expect(refusalCode(stale.text)).toEqual("DataApprovalConflict");
    expect((await openApprovals(observer, a)).keys[0].version).toBe(2);

    // A topic nobody approved: the panel says so, the owner's private question is refused, and the administrator approves it from the panel.
    const nothing = await openApprovals(observer, c);
    expect(nothing.keys).toEqual([]);
    await expect(approvalsPanel(observer)).toContainText(approvalNone);
    await askDenied(owner, c, `Is anything sent before an approval ${unique}?`);
    await openApprovals(observer, c);
    const firstForm = await openApprovalForm(observer, "Approve model data processing", approvalForms.first);
    await fillApprovalForm(firstForm, { model: approved, note: `First approval ${unique}`, reviewedOn: "2026-12-07" });
    const first = await approvalPreview(observer, () => firstForm.getByRole("button", { name: previewButton, exact: true }).click());
    expect(first.preview.version).toBe(0);
    expect(first.preview.before).toBeNull();
    await expect(approvalBefore(observer)).toHaveText("No approval is in force for this provider and purpose.");
    await expect(approvalPreviewSection(observer)).toContainText("Shown for approval version 0.");
    await confirmApproval(observer, "Confirm approval");
    await expect(approvalOutcome(observer)).toHaveText("The approval was recorded.");
    await expect(approvalRow(observer, "Version")).toHaveText("Approval version 1");
    await expect(approvalRow(observer, "Approved by")).toContainText("tracer_observer");
    await openEvidence(owner, c);
    await openSession(owner);
    await ask(owner, `Is the first approval enough ${unique}?`);
  } finally {
    restore?.();
    await fixture.close();
  }
});
