import { randomUUID } from "node:crypto";
import { expect, test } from "@playwright/test";
import type { Page, Request } from "@playwright/test";
import {
  areaRoot, artifactBadgeTexts, artifactBadges, artifactCommit, artifactDraft, artifactMarkForm, artifactPanel, artifactSubmit, artifactsRead, artifactStatus, artifactUpdateForm,
  artifactUpdateOpen, artifactMarkOpen, commandId, conflict, countPosts, decisionPanel, decisionText, draftDetail, events, fillUpdate, formOpener, formRejected, formUnknown,
  freshCommand, generatePrd, kinds, live, loseNextResponse, markBoundary, markButton, markConfirm, markDraft, markedDraft, markFact, noLeaks, notificationKeys, officialize,
  officializedWithPremise, onlyIds, openArtifacts, openOfficialView, openPreview, openRefinement, openWorkbench, partsOf, probe, refusedTopicRead, register, reloadArtifacts, replay,
  reviewedRequest, run, seedTopicAccounts, routes, stateDecision, submitMark, submitRefinement, submitUpdate, topicLine, topicRefused, updateButton, updateDraft,
  withoutParagraphs, workbench,
} from "./support";
import type { DecisionFixture, MarkRequest, PremiseClaims, UpdateRequest } from "./support";

const handles = ["tracer_owner", "tracer_observer", "tracer_consultant"] as const;
const [OWNER, OBSERVER, CONSULTANT] = handles;
const passwords = [process.env.TRACER_OWNER_PASSWORD, process.env.TRACER_OBSERVER_PASSWORD, process.env.TRACER_CONSULTANT_PASSWORD];
if (!process.env.IDEAPOT_CLI || passwords.some(value => !value)) throw new Error("Set IDEAPOT_CLI and all three TRACER account passwords");

type Lineage = { source: string; state: string | null; version: number | null; member: string | null };
type Basis = { rendered_version: number; topic_version: number; official_version: number; wording_version: number; official_topic_version: number };
type PartDiff = { heading: string; regenerated: boolean; changed: boolean; causes: string[]; before: string | null; after: string | null };
type Pending = { parts: { heading: string; causes: string[] }[]; undetermined: boolean };
type Draft = {
  version: number; official_version: number; generated_topic_version: number; generated_by: string; standing: "current" | "review_needed" | "source_unavailable";
  status: "draft" | "official_marked"; superseded: boolean; mark?: { marked_by: string; marked_topic_version: number };
  update?: { base_version: number; diff_hidden: boolean; parts: PartDiff[] }; pending?: Pending;
  body: string | null; sections: { heading: string; basis: Basis; lineage: Lineage[] }[];
};
type ArtifactsRead = {
  topic_version: number; read_at_micros: number; official_stream_version: number; generated_version: number;
  official: { official_version: number; wording_version: number; wording: string } | null; drafts: Draft[];
};
type OfficialContentRead = { current: unknown };
type Receipt = { version: number; cursor: string };

// Exact S-10 strings (crates/web/src/{artifact_panel,artifact_forms}.rs) and the server's refusals (crates/application/src/services/artifact_generated/revise.rs).
const officialPart = "Official decision";
const premisesPart = "Premises and evidence";
const dissentPart = "Open dissent and unresolved points";
const unconfirmedPart = "Unconfirmed";
const sectionHeadings = [officialPart, "Conditions and uncertainty", premisesPart, dissentPart, unconfirmedPart];
const unavailable = "Source unavailable; draft cannot be displayed.";
const updateUndetermined = "Affected part: undetermined. The draft cannot be updated until the affected part is known.";
const markUndetermined = "Affected part: undetermined. This version cannot be marked as an official artifact until the affected part is known.";
const notRelated = "Only related members can mark an artifact version as official.";
const alreadyMarked = "This artifact version is already marked as an official artifact.";
const pendingUndetermined = "Affected part: undetermined. A recorded change reaches this draft but names no part, so it cannot be updated or marked as an official artifact until the affected part is known.";
const updated = (version: number) => `PRD draft v${version} created by the update.`;
const marked = (version: number) => `PRD draft v${version} marked as an official artifact.`;
const noDrafts = "No artifact drafts yet";
/** The S-10 forms' lines of a draft or an update request the member reviewed (the update form pins them). */
const reviewedPart = (heading: string) => `Affected part: ${heading}`;

const stripRead = (value: ArtifactsRead) => ({ ...value, read_at_micros: 0 });
const versionsOf = (read: ArtifactsRead) => ({ topic_version: read.topic_version, official_version: read.official_stream_version, generated_version: read.generated_version });
const causesOf = (pending: Pending) => pending.parts.flatMap(part => part.causes.map(cause => `Cause: ${cause}`));
const section = (draft: Draft, heading: string) => draft.sections.find(candidate => candidate.heading === heading)!;
const basisText = (basis: Basis) => `Rendered in draft ${basis.rendered_version}, judged at topic version ${basis.topic_version}`;

/** The objection that reaches only the open-points part: on the conditional claim U, which no other part consumes. */
function objectToU(directory: string, topic: string, claims: PremiseClaims, as: string, reason: string) {
  workbench(directory, topic, as, { RaiseObjection: { claim_id: claims.u, version: 1, cited_evidence: null, reason } });
}

/** A new Topic members material cited by a review of the official premise P that keeps its state and condition (a citation-only review). */
function citeOnP(directory: string, topic: string, claims: PremiseClaims, title: string, unique: string) {
  const late = register(directory, topic, title).target_id;
  workbench(directory, topic, OWNER, {
    ReviewClaim: { claim_id: claims.p, version: 1, condition: claims.text.pCondition, state: "Conditional assumption", evidence: [{ material_id: late, version: 1 }], result: `Checked against the late notes ${unique}` },
  });
}

/** An invariant proposed and revised after the draft: its recorded change names no part, so the scope is undetermined. */
function undeterminedChange(directory: string, topic: string, unique: string) {
  const invariant = (tag: string) => ({ statement: `${tag} rollback path ${unique}`, source: `Safety review ${unique}`, applicability: `Every pilot run ${unique}` });
  const proposed = workbench(directory, topic, OWNER, { ProposeInvariant: invariant("Keep a") }).target_id;
  workbench(directory, topic, OWNER, { ReviseInvariant: { invariant_id: proposed, version: 1, ...invariant("Keep a tested"), reason: `Tests were added ${unique}` } });
}

/** The comparison of `next` with its base: only `asked` parts were rendered again, with the exact text before and after; the preamble and every other part keep their bytes, lineage and basis. */
function expectPartUpdate(base: Draft, next: Draft, asked: string[]) {
  const update = next.update!;
  expect(update).toMatchObject({ base_version: base.version, diff_hidden: false });
  expect(update.parts.map(part => part.heading)).toEqual(sectionHeadings);
  expect(update.parts.filter(part => part.regenerated).map(part => part.heading)).toEqual(asked);
  const [before, after] = [partsOf(base.body!), partsOf(next.body!)];
  expect(after.preamble).toBe(before.preamble);
  for (const [index, part] of update.parts.entries()) {
    const kept = section(base, part.heading);
    const now = section(next, part.heading);
    if (part.regenerated) {
      expect(part.before).toBe(before.parts[index]);
      expect(part.after).toBe(after.parts[index]);
      expect(part.changed).toBe(before.parts[index] !== after.parts[index]);
      expect(part.causes.length).toBeGreaterThan(0);
      expect(now.basis.rendered_version).toBe(next.version);
    } else {
      expect(part).toEqual({ heading: part.heading, regenerated: false, changed: false, causes: [], before: null, after: null });
      expect(after.parts[index]).toBe(before.parts[index]);
      expect(now.basis).toEqual(kept.basis);
      expect(now.lineage).toEqual(kept.lineage);
    }
  }
}

/** The S-10 comparison of `next` on `page`: its base, each part's heading, Changed/Unchanged, causes and exact Before/After text, and each part's own basis. */
async function expectComparison(page: Page, next: Draft) {
  const item = artifactDraft(page, next.version);
  await expect(item.locator(`#artifact-draft-${next.version}-update-base`)).toHaveText(`Based on draft ${next.update!.base_version}`, live);
  const rows = item.locator(`ol#artifact-draft-${next.version}-parts > li`);
  await expect(rows).toHaveCount(sectionHeadings.length);
  for (const [index, part] of next.update!.parts.entries()) {
    const row = rows.nth(index);
    await expect(row.locator("h5")).toHaveText(part.heading);
    await expect(row.locator('[data-record-kind="part_change"]')).toHaveText(part.changed ? "Changed" : "Unchanged");
    await expect(row.locator('[data-record-kind="part_cause"]')).toHaveText(part.causes.map(cause => `Cause: ${cause}`));
    if (part.regenerated) {
      expect(await row.locator('pre[data-side="before"]').textContent()).toBe(part.before);
      expect(await row.locator('pre[data-side="after"]').textContent()).toBe(part.after);
    } else {
      await expect(row.locator("pre")).toHaveCount(0);
    }
  }
  expect(await (await draftDetail(page, "prd", next.version, "text")).textContent()).toBe(next.body);
  await expect(item.locator('[data-record-kind="section_basis"]')).toHaveText(next.sections.map(part => basisText(part.basis)));
}

/**
 * Updates the newest draft of `read` through the open S-10 of `page` after checking the parts and causes it lists and the draft the form is pinned
 * to, then checks the request, the form's success and landing and the reflected comparison; returns the base, the new draft and the reflected read.
 */
async function updateFrom(page: Page, topic: string, read: ArtifactsRead): Promise<{ base: Draft; next: Draft; read: ArtifactsRead; request: Request }> {
  const base = read.drafts[0];
  const asked = base.pending!.parts.map(part => part.heading);
  const pending = artifactDraft(page, base.version).locator(`#artifact-draft-${base.version}-pending`);
  await expect(pending.locator('[data-record-kind="pending_part"]')).toHaveText(asked.map(heading => `Affected part: ${heading}`), live);
  await expect(pending.locator('[data-record-kind="pending_cause"]')).toHaveText(causesOf(base.pending!));
  await expect(artifactBadges(page, base.version)).toHaveText(artifactBadgeTexts(base));
  const updating = await fillUpdate(page, base.version);
  await expect(updating.getByText(reviewedRequest(base.version), { exact: true })).toBeVisible();
  for (const heading of asked) await expect(updating.getByText(reviewedPart(heading), { exact: true })).toBeVisible();
  const reflected = artifactsRead<ArtifactsRead>(page, value => value.drafts[0]?.version === base.version + 1);
  const sent = await artifactSubmit<UpdateRequest>(page, updating, artifactUpdateForm, artifactCommit("update_artifact", updateButton(base.version)));
  expect(sent.payload.request).toEqual({ command_id: commandId, topic_id: topic, kind: "prd", base_version: base.version, ...versionsOf(read) });
  const result = sent.result;
  expect(Object.keys(result).sort()).toEqual(["cursor", "version"]);
  expect(result.version).toBe(base.version + 1);
  // The form closed and its opener went (the new draft asks nothing); its status sentence is on the new newest draft, which has the focus.
  await expect(artifactDraft(page, base.version + 1).getByRole("status").filter({ hasText: updated(base.version + 1) })).toHaveText(updated(base.version + 1));
  await expect(artifactDraft(page, base.version + 1)).toBeFocused();
  const after = (await reflected).value;
  expect(after.generated_version).toBe(read.generated_version + 1);
  const next = after.drafts[0];
  expect(next).toMatchObject({ version: base.version + 1, status: "draft", superseded: false, standing: "current" });
  expect(Object.keys(next)).not.toContain("pending");
  expect(after.drafts[1]).toMatchObject({ version: base.version, superseded: true, body: base.body });
  expect(Object.keys(after.drafts[1])).not.toContain("pending");
  expectPartUpdate(base, next, asked);
  await expectComparison(page, next);
  for (const draft of after.drafts) await expect(artifactBadges(page, draft.version)).toHaveText(artifactBadgeTexts(draft));
  await expect(artifactPanel(page).getByRole("button", { name: artifactUpdateOpen, exact: true })).toHaveCount(0);
  return { base, next, read: after, request: sent.request };
}

/** Refines the official wording from the owner's S-08 preview into wording v2, lets both related members agree and officializes it as official version 2. */
async function reofficialize(fixture: DecisionFixture, wording: string) {
  const [owner, observer] = fixture.pages;
  const { topic, unique } = fixture;
  for (const page of [owner, observer]) await openWorkbench(page, topic);
  await openPreview(owner);
  const editor = await openRefinement(owner);
  await editor.getByLabel("Refined wording", { exact: true }).fill(wording);
  await editor.getByLabel("Reason for the new wording version", { exact: true }).fill(`Split the pilot in two steps ${unique}`);
  const revision = await submitRefinement(owner);
  expect(revision.response.ok(), await revision.response.text()).toBe(true);
  for (const page of [owner, observer]) await expect(decisionPanel(page).getByRole("heading", { name: /^Decision wording v2 · Topic v\d+$/ })).toBeVisible(live);
  await stateDecision(owner, "Agree", "RelatedMembers", `Owner agrees to two steps ${unique}`);
  await stateDecision(observer, "Agree", "Holder", `Observer agrees to two steps ${unique}`);
  for (const page of [owner, observer]) await expect(decisionPanel(page).getByText("Consensus — all 2 related members agree to wording v2.", { exact: true })).toBeVisible(live);
  await openPreview(observer);
  const officialized = await officialize(observer);
  expect(officialized.response.ok(), await officialized.response.text()).toBe(true);
  expect((await officialized.response.json()).official_version).toBe(2);
}

test("an update renders again only the parts a re-officialization, a new objection and new evidence reach, keeping every other byte, and a related member's mark changes no decision, agreement or fact", async ({ browser }) => {
  test.setTimeout(600_000);
  const { fixture, claims } = await officializedWithPremise(browser, "artifact-update-parts");
  try {
    const [owner, observer, consultant] = fixture.pages;
    const { topic, directory, unique } = fixture;
    await openArtifacts<ArtifactsRead>(owner, topic);
    await openArtifacts<ArtifactsRead>(consultant, topic);
    // Before any draft the panels say there is none and offer no update or mark (the generation is the one action; positive control).
    for (const page of [owner, consultant]) {
      await expect(artifactPanel(page).getByText(noDrafts, { exact: true })).toBeVisible();
      await expect(artifactPanel(page).getByRole("button", { name: artifactUpdateOpen, exact: true })).toHaveCount(0);
      await expect(artifactPanel(page).getByRole("button", { name: artifactMarkOpen, exact: true })).toHaveCount(0);
      await expect(formOpener(artifactPanel(page), "Generate an artifact draft")).toHaveCount(1);
    }
    const sees = artifactsRead<ArtifactsRead>(consultant, value => value.drafts.length === 1);
    const generated = await generatePrd(owner);
    expect(generated.response.ok(), await generated.response.text()).toBe(true);
    await sees;

    // A whole generation: a draft with no comparison, nothing asked of it, each part rendered by draft 1, and no update form.
    const first = (await reloadArtifacts<ArtifactsRead>(owner)).drafts[0];
    expect(first).toMatchObject({ version: 1, status: "draft", superseded: false, standing: "current" });
    for (const key of ["mark", "update", "pending"]) expect(Object.keys(first)).not.toContain(key);
    expect(first.sections.map(part => part.heading)).toEqual(sectionHeadings);
    expect(first.sections.map(part => part.basis.rendered_version)).toEqual([1, 1, 1, 1, 1]);
    for (const page of [owner, consultant]) {
      const item = artifactDraft(page, 1);
      await expect(artifactBadges(page, 1)).toHaveText([artifactStatus.draft]);
      await expect(item.locator('[data-record-kind="mark_boundary"]')).toHaveText(markBoundary);
      await expect(item.locator('[data-record-kind="draft_label"]')).toHaveText("Draft — not official content");
      await expect(item.locator('[data-record-kind="section_basis"]')).toHaveText(first.sections.map(part => basisText(part.basis)));
      await expect(item.locator("#artifact-draft-1-update")).toHaveCount(0);
      await expect(item.locator("#artifact-draft-1-pending")).toHaveCount(0);
      await expect(formOpener(artifactPanel(page), artifactUpdateForm)).toHaveCount(0);
      await expect(formOpener(item, artifactMarkForm)).toHaveAttribute("aria-expanded", "false");
      await expect(artifactPanel(page).getByRole("form", { name: artifactMarkForm, exact: true })).toHaveCount(0);
    }

    // Re-officialization: official version 2 reaches the Official decision part, never the template-only part.
    const wording = `Officialize a bounded pilot in two steps ${unique}`;
    await reofficialize(fixture, wording);
    const reofficialized = await openArtifacts<ArtifactsRead>(owner, topic);
    expect(reofficialized.value.official).toMatchObject({ official_version: 2, wording_version: 2, wording });
    const asked = reofficialized.value.drafts[0].pending!;
    expect(asked.undetermined).toBe(false);
    expect(asked.parts.map(part => part.heading)).toContain(officialPart);
    expect(asked.parts.map(part => part.heading)).not.toContain(unconfirmedPart);
    const second = await updateFrom(owner, topic, reofficialized.value);
    expect(second.next.official_version).toBe(2);
    expect(section(second.next, officialPart).basis).toMatchObject({ rendered_version: 2, official_version: 2, wording_version: 2 });
    expect(second.next.update!.parts.find(part => part.heading === officialPart)!.after).toContain(wording);
    expect(second.next.update!.parts.find(part => part.heading === officialPart)!.before).not.toContain(wording);

    // A new public objection reaches only the open-points part: every other part keeps its bytes.
    await openArtifacts<ArtifactsRead>(consultant, topic);
    const objection = `Only one team signed up ${unique}`;
    const objected = artifactsRead<ArtifactsRead>(owner, value => value.drafts[0]?.version === 2 && value.drafts[0].pending !== undefined);
    objectToU(directory, topic, claims, CONSULTANT, objection);
    const objectedRead = (await objected).value;
    expect(objectedRead.drafts[0].pending).toEqual({ parts: [{ heading: dissentPart, causes: expect.any(Array) }], undetermined: false });
    const third = await updateFrom(owner, topic, objectedRead);
    const dissent = third.next.update!.parts.find(part => part.heading === dissentPart)!;
    expect(dissent).toMatchObject({ regenerated: true, changed: true });
    expect(third.next.body).toBe(third.base.body!.replace(dissent.before!, dissent.after!));
    // Every member reads the same comparison.
    const thirdSeen = await reloadArtifacts<ArtifactsRead>(consultant);
    expect(stripRead(thirdSeen)).toEqual(stripRead(third.read));
    await expectComparison(consultant, third.next);
    // The draft reads the same for both members apart from each one's own form lines: the owner's update sentence and the unrelated member's
    // blocked mark reason (positive controls: each is on its own member's draft only).
    await expect(artifactDraft(consultant, 3)).toContainText(notRelated);
    const ownLines = (text: string) => withoutParagraphs(text, [notRelated, updated(3)]);
    const [ownerThird, consultantThird] = [await artifactDraft(owner, 3).innerText(), await artifactDraft(consultant, 3).innerText()];
    expect(ownerThird).toContain(updated(3));
    expect(ownerThird).not.toContain(notRelated);
    expect(consultantThird).not.toContain(updated(3));
    expect(ownLines(consultantThird)).toBe(ownLines(ownerThird));

    // New evidence on the conditional premise P (same state and condition) reaches every part that consumes P, and no other.
    const lateTitle = `Late notes ${unique}`;
    const cited = artifactsRead<ArtifactsRead>(owner, value => value.drafts[0]?.version === 3 && value.drafts[0].pending !== undefined);
    citeOnP(directory, topic, claims, lateTitle, unique);
    const citedRead = (await cited).value;
    const citedParts = citedRead.drafts[0].pending!.parts.map(part => part.heading);
    expect(citedRead.drafts[0].pending!.undetermined).toBe(false);
    expect(citedParts).toContain(premisesPart);
    for (const untouched of [officialPart, unconfirmedPart]) expect(citedParts).not.toContain(untouched);
    const fourth = await updateFrom(owner, topic, citedRead);
    const premises = fourth.next.update!.parts.find(part => part.heading === premisesPart)!;
    expect(premises.after).toContain(lateTitle);
    expect(premises.before).not.toContain(lateTitle);
    expect(section(fourth.next, premisesPart).lineage.map(entry => entry.source)).toContain("Evidence");
    onlyIds(JSON.stringify(fourth.read.drafts), unique, []);
    onlyIds(await artifactPanel(owner).innerText(), unique, []);

    // The S-08 panel, the official content and the topic version before the mark.
    const decisionBefore = await decisionText(owner, topic);
    const versionBefore = await topicLine(owner).innerText();
    const officialBefore = (await openOfficialView<OfficialContentRead>(owner)).value.current;

    // A related member marks the newest, unchanged version after confirming the review of exactly that version.
    const observerRead = await openArtifacts<ArtifactsRead>(observer, topic);
    await openArtifacts<ArtifactsRead>(consultant, topic);
    await probe(consultant);
    const consultantSees = artifactsRead<ArtifactsRead>(consultant, value => value.drafts[0]?.status === "official_marked");
    const marking = await markedDraft(observer, 4);
    expect(marking.payload.request).toEqual({ command_id: commandId, topic_id: topic, kind: "prd", version: 4, ...versionsOf(observerRead.value) });
    const receipt = marking.result;
    expect(Object.keys(receipt).sort()).toEqual(["cursor", "version"]);
    expect(receipt.version).toBe(4);
    // The form closed and its opener went; its status sentence is on the marked draft, which has the focus.
    await expect(artifactDraft(observer, 4).getByRole("status").filter({ hasText: marked(4) })).toHaveText(marked(4));
    await expect(artifactDraft(observer, 4)).toBeFocused();
    const markedRead = (await consultantSees).value;
    const markedOne = markedRead.drafts[0];
    expect(markedOne).toMatchObject({ version: 4, status: "official_marked", superseded: false, standing: "current", mark: { marked_by: OBSERVER, marked_topic_version: observerRead.value.topic_version } });
    // The mark is no new draft and leaves the text as it was.
    expect(markedRead.drafts.map(draft => draft.version)).toEqual([4, 3, 2, 1]);
    expect(markedRead.generated_version).toBe(observerRead.value.generated_version + 1);
    expect(markedOne.body).toBe(fourth.next.body);
    for (const page of [observer, consultant]) {
      await expect(artifactBadges(page, 4)).toHaveText([artifactStatus.marked], live);
      await expect(artifactDraft(page, 4).locator("#artifact-draft-4-mark")).toHaveText(markFact(OBSERVER, observerRead.value.topic_version));
      await expect(artifactDraft(page, 4).locator('[data-record-kind="mark_boundary"]')).toHaveText(markBoundary);
      await expect(artifactDraft(page, 3).locator("#artifact-draft-3-mark")).toHaveCount(0);
      await expect(artifactPanel(page).getByRole("button", { name: artifactMarkOpen, exact: true })).toHaveCount(0);
      await expect(artifactPanel(page).getByRole("form", { name: artifactMarkForm, exact: true })).toHaveCount(0);
    }
    await expect.poll(() => kinds(consultant), live).toContain("artifact");
    for (const entry of (await events(consultant)).filter(candidate => candidate.notification.kind === "artifact")) {
      expect(Object.keys(entry.notification).sort()).toEqual(notificationKeys);
      expect(entry.notification.topic_id).toBe(topic);
    }

    // The mark records no decision, agreement or fact verification: S-08, the official content and the topic version are as they were.
    expect(await decisionText(owner, topic)).toBe(decisionBefore);
    await expect(topicLine(owner)).toHaveText(versionBefore);
    await expect(decisionPanel(owner)).not.toContainText("Verified fact");
    await expect(decisionPanel(owner)).not.toContainText("Official-marked");
    expect((await openOfficialView<OfficialContentRead>(owner)).value.current).toEqual(officialBefore);
  } finally {
    await fixture.close();
  }
});

test("an undetermined scope, a withdrawn input, an unrelated member, an older version, a second mark and another topic are refused or protected, and a later change keeps a mark beside Review needed and Superseded", async ({ browser }) => {
  test.setTimeout(600_000);
  const { fixture, claims } = await officializedWithPremise(browser, "artifact-update-guards");
  try {
    const [owner, observer, consultant] = fixture.pages;
    const { topic, directory, unique } = fixture;
    // A topic the observer does not belong to; it must read the same throughout.
    const outside = seedTopicAccounts(directory, `artifact-update-outside-${unique}`, {
      owner: OWNER, title: `Artifacts outside ${unique}`, purpose: "Keep a topic apart", members: [CONSULTANT], related: [{ handle: OWNER, reason: `Owns the outside topic ${unique}` }],
    });
    const outsideBefore = (await openArtifacts<ArtifactsRead>(owner, outside.topic)).value;
    expect(outsideBefore).toMatchObject({ official: null, generated_version: 0, drafts: [] });
    for (const page of [owner, observer, consultant]) await openArtifacts<ArtifactsRead>(page, topic);
    const sees = artifactsRead<ArtifactsRead>(consultant, value => value.drafts.length === 1);
    expect((await generatePrd(owner)).response.ok()).toBe(true);
    await sees;
    const generatedRead = await reloadArtifacts<ArtifactsRead>(consultant);

    // A member who is not related can read and update but not mark: the mark's opener says why, does not open and sends nothing.
    const consultantMarks = countPosts(consultant, "mark_artifact");
    const notRelatedOpener = formOpener(artifactDraft(consultant, 1), artifactMarkForm);
    await expect(notRelatedOpener).toHaveAttribute("aria-disabled", "true");
    await expect(notRelatedOpener).toHaveAccessibleDescription(notRelated);
    await notRelatedOpener.click({ force: true });
    await expect(notRelatedOpener).toHaveAttribute("aria-expanded", "false");
    await expect(artifactPanel(consultant).getByRole("form", { name: artifactMarkForm, exact: true })).toHaveCount(0);
    expect(consultantMarks()).toBe(0);
    expect((await reloadArtifacts<ArtifactsRead>(consultant)).generated_version).toBe(generatedRead.generated_version);

    // A related member marks version 1; the same command replays its receipt and a new command for the same version is a clear no-op refusal.
    const marking = await markedDraft(observer, 1);
    const receipt = marking.result;
    expect(receipt.version).toBe(1);
    await expect(artifactDraft(observer, 1).getByRole("status").filter({ hasText: marked(1) })).toHaveText(marked(1));
    const markedRead = await reloadArtifacts<ArtifactsRead>(owner);
    expect(markedRead.drafts[0]).toMatchObject({ status: "official_marked", mark: { marked_by: OBSERVER } });
    const t = markedRead.drafts[0].mark!.marked_topic_version;
    const again = await replay(observer, marking.request, marking.payload);
    expect(again.ok, again.text).toBe(true);
    expect(JSON.parse(again.text)).toEqual(receipt);
    const second = await replay(owner, marking.request, freshCommand(marking.payload, versionsOf(markedRead)));
    expect(second.ok).toBe(false);
    expect(second.text).toContain(alreadyMarked);
    // The server refuses the member who is not related in its own wording, whatever the version, and writes nothing.
    const unrelated = await replay(consultant, marking.request, freshCommand(marking.payload, versionsOf(markedRead)));
    expect(unrelated.ok).toBe(false);
    expect(unrelated.text).toContain(notRelated);
    expect((await reloadArtifacts<ArtifactsRead>(owner)).generated_version).toBe(markedRead.generated_version);

    // The input changes after the mark: the mark stays beside Review needed, and the version is not marked again.
    const changed = artifactsRead<ArtifactsRead>(consultant, value => value.drafts[0]?.pending !== undefined);
    objectToU(directory, topic, claims, CONSULTANT, `Only one team signed up ${unique}`);
    const changedRead = (await changed).value;
    expect(changedRead.drafts[0]).toMatchObject({ version: 1, status: "official_marked", superseded: false, mark: { marked_by: OBSERVER, marked_topic_version: t } });
    for (const page of [owner, consultant]) {
      await expect(artifactBadges(page, 1)).toHaveText([artifactStatus.marked, artifactStatus.reviewNeeded], live);
      await expect(artifactDraft(page, 1).locator("#artifact-draft-1-mark")).toHaveText(markFact(OBSERVER, t));
      await expect(artifactDraft(page, 1).locator('[data-record-kind="mark_boundary"]')).toHaveText(markBoundary);
    }
    const stillMarked = await replay(owner, marking.request, freshCommand(marking.payload, versionsOf(changedRead)));
    expect(stillMarked.text).toContain(alreadyMarked);

    // Any current member updates, related or not; the marked version is superseded and keeps its mark.
    const update = await updateFrom(consultant, topic, changedRead);
    expect(update.read.drafts[1]).toMatchObject({ version: 1, status: "official_marked", superseded: true, mark: { marked_by: OBSERVER, marked_topic_version: t } });
    for (const page of [owner, consultant]) {
      await expect(artifactBadges(page, 1)).toHaveText(artifactBadgeTexts(update.read.drafts[1]), live);
      await expect(artifactBadges(page, 1)).toContainText([artifactStatus.marked, artifactStatus.superseded]);
      await expect(artifactDraft(page, 1).locator("#artifact-draft-1-mark")).toHaveText(markFact(OBSERVER, t));
      await expect(artifactBadges(page, 2)).toHaveText([artifactStatus.draft]);
    }
    // A mark of the older version and an update of the old base are conflicts, with nothing written.
    const older = await replay(observer, marking.request, freshCommand(marking.payload, { version: 1, ...versionsOf(update.read) }));
    expect(older.ok).toBe(false);
    expect(older.text).toContain(conflict);
    const updateRequest = update.request;
    const staleBase = await replay(consultant, updateRequest, { request: { command_id: randomUUID(), topic_id: topic, kind: "prd", base_version: 1, ...versionsOf(update.read) } });
    expect(staleBase.ok).toBe(false);
    expect(staleBase.text).toContain(conflict);
    expect((await reloadArtifacts<ArtifactsRead>(owner)).generated_version).toBe(update.read.generated_version);

    // A recorded change that names no part: Affected part: undetermined; an update and a mark are refused and the text stays.
    const undetermined = artifactsRead<ArtifactsRead>(owner, value => value.drafts[0]?.pending?.undetermined === true);
    undeterminedChange(directory, topic, unique);
    const undeterminedRead = (await undetermined).value;
    const kept = undeterminedRead.drafts[0];
    expect(kept).toMatchObject({ version: 2, body: update.next.body });
    await expect(artifactBadges(owner, 2)).toHaveText(artifactBadgeTexts(kept), live);
    await expect(artifactBadges(owner, 2)).toContainText([artifactStatus.undetermined]);
    await expect(artifactDraft(owner, 2).locator('[data-record-kind="pending_undetermined"]')).toHaveText(pendingUndetermined);
    const refusedUpdate = await updateDraft(owner, 2);
    expect(refusedUpdate.response.ok()).toBe(false);
    expect(await refusedUpdate.response.text()).toContain(updateUndetermined);
    // The refusal names no field: the form stays open with its status line in the server's words.
    const ownerUpdate = artifactPanel(owner).getByRole("form", { name: artifactUpdateForm, exact: true });
    await expect(ownerUpdate.getByRole("alert")).toHaveText(formRejected(updateUndetermined));
    await expect(formOpener(artifactDraft(owner, 2), artifactUpdateForm)).toHaveAttribute("aria-expanded", "true");
    await openArtifacts<ArtifactsRead>(observer, topic);
    const refusedUndetermined = await markDraft(observer, 2);
    expect(refusedUndetermined.response.ok()).toBe(false);
    const observerMark = artifactPanel(observer).getByRole("form", { name: artifactMarkForm, exact: true });
    await expect(observerMark.getByRole("alert")).toHaveText(formRejected(markUndetermined));
    await expect(observerMark.getByRole("checkbox", { name: markConfirm(2), exact: true })).toBeChecked();
    const afterRefusals = await reloadArtifacts<ArtifactsRead>(owner);
    expect(afterRefusals.generated_version).toBe(update.read.generated_version);
    expect(afterRefusals.drafts.map(draft => [draft.version, draft.status])).toEqual([[2, "draft"], [1, "official_marked"]]);
    expect(afterRefusals.drafts[0].body).toBe(update.next.body);

    // A withdrawn input the drafts cite blocks both, hides every text, comparison and mark fact, and refuses both commands.
    const hidden = artifactsRead<ArtifactsRead>(consultant, value => value.drafts[0]?.standing === "source_unavailable");
    workbench(directory, topic, OWNER, { WithdrawMaterial: { material_id: claims.material, reason: `The pilot log was withdrawn ${unique}` } });
    const hiddenRead = (await hidden).value;
    for (const draft of hiddenRead.drafts) {
      expect(draft).toMatchObject({ standing: "source_unavailable", body: null, sections: [] });
      for (const key of ["mark", "update", "pending"]) expect(Object.keys(draft)).not.toContain(key);
    }
    expect(hiddenRead.drafts.map(draft => draft.status)).toEqual(["draft", "official_marked"]);
    for (const page of [owner, consultant]) {
      await expect(artifactDraft(page, 2)).toHaveAttribute("data-draft-standing", "source_unavailable", live);
      await expect(artifactDraft(page, 2)).toContainText(unavailable);
      await expect(artifactDraft(page, 2).locator("#artifact-draft-2-update")).toHaveCount(0);
      await expect(artifactDraft(page, 1).locator("#artifact-draft-1-mark")).toHaveCount(0);
      await expect(artifactPanel(page).getByRole("button", { name: artifactUpdateOpen, exact: true })).toHaveCount(0);
      await expect(artifactPanel(page).getByRole("button", { name: artifactMarkOpen, exact: true })).toHaveCount(0);
      await expect(artifactPanel(page).getByRole("form")).toHaveCount(0);
      await noLeaks(page, [claims.text.q, claims.text.material, changedRead.drafts[0].pending!.parts[0].causes[0]]);
    }
    const blockedUpdate = await replay(owner, updateRequest, { request: { command_id: randomUUID(), topic_id: topic, kind: "prd", base_version: 2, ...versionsOf(hiddenRead) } });
    expect(blockedUpdate.ok).toBe(false);
    expect(blockedUpdate.text).toContain(unavailable);
    const blockedMark = await replay(observer, marking.request, freshCommand(marking.payload, { version: 2, ...versionsOf(hiddenRead) }));
    expect(blockedMark.ok).toBe(false);
    expect(blockedMark.text).toContain(unavailable);
    expect((await reloadArtifacts<ArtifactsRead>(owner)).generated_version).toBe(hiddenRead.generated_version);

    // A topic the member is not in and a random topic are the same "not found" for both commands, with nothing of the topic shown.
    const outsideUpdate = { request: { command_id: randomUUID(), topic_id: outside.topic, kind: "prd", base_version: 1, topic_version: outsideBefore.topic_version, official_version: 0, generated_version: 0 } };
    const randomUpdate = { request: { ...outsideUpdate.request, command_id: randomUUID(), topic_id: randomUUID() } };
    const [outsiderUpdate, missingUpdate] = [await replay(observer, updateRequest, outsideUpdate), await replay(observer, updateRequest, randomUpdate)];
    expect(outsiderUpdate.ok).toBe(false);
    expect([outsiderUpdate.status, outsiderUpdate.text]).toEqual([missingUpdate.status, missingUpdate.text]);
    expect(outsiderUpdate.text).toContain("not found");
    const outsideMark = { request: { command_id: randomUUID(), topic_id: outside.topic, kind: "prd", version: 1, topic_version: outsideBefore.topic_version, official_version: 0, generated_version: 0 } };
    const randomMark = { request: { ...outsideMark.request, command_id: randomUUID(), topic_id: randomUUID() } };
    const [outsiderMark, missingMark] = [await replay(observer, marking.request, outsideMark), await replay(observer, marking.request, randomMark)];
    expect(outsiderMark.ok).toBe(false);
    expect([outsiderMark.status, outsiderMark.text]).toEqual([missingMark.status, missingMark.text]);
    expect(outsiderMark.text).toContain("not found");
    // The topic frame refuses the outside topic on its artifacts screen: the same answer as for a topic that does not exist, and no drafts.
    const nowhere = randomUUID();
    expect(await refusedTopicRead(observer, routes.artifacts(outside.topic), outside.topic)).toBe(await refusedTopicRead(observer, routes.artifacts(nowhere), nowhere));
    await refusedTopicRead(observer, routes.artifacts(outside.topic), outside.topic);
    await expect(observer.locator("#artifact-drafts")).toHaveCount(0);
    await noLeaks(observer, [`Artifacts outside ${unique}`, markBoundary]);
    expect(stripRead((await openArtifacts<ArtifactsRead>(owner, outside.topic)).value)).toEqual(stripRead(outsideBefore));
  } finally {
    await fixture.close();
  }
});

test("a lost update response keeps its open form pinned to the reviewed draft and parts after live updates replace them and Read again, and its same submission is the byte-identical request, giving one draft and no second event", async ({ browser }) => {
  test.setTimeout(480_000);
  const { fixture, claims } = await officializedWithPremise(browser, "artifact-update-replaced");
  try {
    const [owner, , consultant] = fixture.pages;
    const { topic, directory, unique } = fixture;
    for (const page of [owner, consultant]) await openArtifacts<ArtifactsRead>(page, topic);
    const sees = artifactsRead<ArtifactsRead>(consultant, value => value.drafts.length === 1);
    expect((await generatePrd(owner)).response.ok()).toBe(true);
    await sees;
    const asked = artifactsRead<ArtifactsRead>(consultant, value => value.drafts[0]?.pending !== undefined);
    objectToU(directory, topic, claims, CONSULTANT, `Only one team signed up ${unique}`);
    const read = (await asked).value;
    const reviewed = read.drafts[0].pending!;
    expect(reviewed.parts.map(part => part.heading)).toEqual([dissentPart]);
    await probe(owner);

    // The consultant's update commits but its response is lost: the form stays open, pinned to the draft and parts it was reviewed against.
    const lost = await loseNextResponse(consultant, "update_artifact");
    await submitUpdate(consultant, 1);
    const updating = artifactPanel(consultant).getByRole("form", { name: artifactUpdateForm, exact: true });
    const error = updating.getByRole("alert");
    await expect(error).toHaveText(formUnknown);
    const lostResponse = lost();
    const lostBody = JSON.parse(lostResponse.body) as { request: UpdateRequest };
    expect(lostBody.request).toEqual({ command_id: commandId, topic_id: topic, kind: "prd", base_version: 1, ...versionsOf(read) });
    const lostResult = JSON.parse(lostResponse.text) as Receipt;
    expect(lostResult.version).toBe(2);

    // Another member's change lands: the live read replaces the newest draft and what the current input asks of it. The open form keeps the draft
    // and the parts its member reviewed and its same submission, on the kind's newest draft; nothing outside it offers a retry.
    const lateTitle = `Late notes ${unique}`;
    const replaced = artifactsRead<ArtifactsRead>(consultant, value => value.drafts[0]?.version === 2 && value.drafts[0].pending !== undefined);
    citeOnP(directory, topic, claims, lateTitle, unique);
    const replacedRead = (await replaced).value;
    const now = replacedRead.drafts[0].pending!;
    expect(now.parts.map(part => part.heading)).toContain(premisesPart);
    expect(now).not.toEqual(reviewed);
    const opener = formOpener(artifactDraft(consultant, 2), artifactUpdateForm);
    const expectRetained = async () => {
      await expect(opener).toHaveAttribute("aria-expanded", "true");
      await expect(updating).toBeVisible();
      await expect(updating.getByText(reviewedRequest(1), { exact: true })).toBeVisible();
      await expect(updating.getByText(/^Affected part: /)).toHaveText([reviewedPart(dissentPart)]);
      await expect(updating.getByText(/^Cause: /)).toHaveText(causesOf(reviewed));
      await expect(updating.getByRole("button", { name: updateButton(1), exact: true })).toBeEnabled();
      await expect(error).toHaveText(formUnknown);
      await expect(artifactPanel(consultant).getByRole("button", { name: /^Retry / })).toHaveCount(0);
      // The screen shows the replaced draft: its own comparison and what the input asks of it now.
      await expect(artifactDraft(consultant, 2).locator("#artifact-draft-2-pending").locator('[data-record-kind="pending_part"]')).toHaveText(now.parts.map(part => `Affected part: ${part.heading}`));
      await expect(artifactDraft(consultant, 1).locator("#artifact-draft-1-pending")).toHaveCount(0);
      await expect(artifactDraft(consultant, 2).locator("#artifact-draft-2-update-base")).toHaveText("Based on draft 1");
    };
    await expectRetained();
    const reloaded = await reloadArtifacts<ArtifactsRead>(consultant);
    expect(reloaded.drafts.map(draft => draft.version)).toEqual([2, 1]);
    expect(reloaded.generated_version).toBe(read.generated_version + 1);
    await expectRetained();

    // The same submission sends the exact kept request and returns the first receipt; the form closes and stays offered for the current input.
    const confirmed = await artifactSubmit<UpdateRequest>(consultant, updating, artifactUpdateForm, { ...artifactCommit("update_artifact", updateButton(1)), opener: "kept" });
    expect(confirmed.request.postData()).toBe(lostResponse.body);
    expect(confirmed.result).toEqual(lostResult);
    await expect(artifactDraft(consultant, 2).getByRole("status").filter({ hasText: updated(2) })).toHaveText(updated(2));
    await expect(artifactDraft(consultant, 2)).toBeFocused();
    await expect(artifactPanel(consultant).getByText(reviewedRequest(1), { exact: true })).toBeHidden();
    await expect(artifactPanel(consultant).getByText(formUnknown, { exact: true })).toHaveCount(0);
    await expect(opener).toHaveCount(1);
    await expect(opener).toHaveAttribute("aria-expanded", "false");

    // The original request replays the same receipt; exactly one new draft and one artifact notification exist for everyone.
    const repeated = await replay(consultant, lostResponse.request, lostBody);
    expect(repeated.ok, repeated.text).toBe(true);
    expect(JSON.parse(repeated.text)).toEqual(lostResult);
    for (const page of [owner, consultant]) {
      const final = await reloadArtifacts<ArtifactsRead>(page);
      expect(final.drafts.map(draft => draft.version)).toEqual([2, 1]);
      expect(final.generated_version).toBe(read.generated_version + 1);
      expect(final.drafts[0].update!.base_version).toBe(1);
      await expect(artifactPanel(page).locator("#artifact-drafts > li")).toHaveCount(2);
    }
    await expect.poll(async () => (await kinds(owner)).filter(kind => kind === "artifact").length, live).toBe(1);
    expect((await kinds(owner)).filter(kind => kind === "artifact")).toHaveLength(1);
  } finally {
    await fixture.close();
  }
});

test("a lost update response stays offered and pinned after the reflected read clears the parts it asked for and is confirmed by its same submission, a lost mark stays offered after the read shows it marked and is confirmed once, and a removed member's replay is refused", async ({ browser }) => {
  test.setTimeout(480_000);
  const { fixture, claims } = await officializedWithPremise(browser, "artifact-update-cleared");
  try {
    const [owner, observer, consultant] = fixture.pages;
    const { topic, directory, unique } = fixture;
    // Another topic only to look up the owner's account for the membership change.
    const outside = seedTopicAccounts(directory, `artifact-update-cleared-outside-${unique}`, {
      owner: OWNER, title: `Artifacts apart ${unique}`, purpose: "Keep a topic apart", members: [CONSULTANT], related: [{ handle: OWNER, reason: `Owns the other topic ${unique}` }],
    });
    for (const page of [owner, consultant]) await openArtifacts<ArtifactsRead>(page, topic);
    const sees = artifactsRead<ArtifactsRead>(consultant, value => value.drafts.length === 1);
    expect((await generatePrd(owner)).response.ok()).toBe(true);
    await sees;
    const asked = artifactsRead<ArtifactsRead>(owner, value => value.drafts[0]?.pending !== undefined);
    objectToU(directory, topic, claims, CONSULTANT, `Only one team signed up ${unique}`);
    const read = (await asked).value;
    const reviewed = read.drafts[0].pending!;
    await probe(consultant);

    // The owner's update commits but its response is lost; the committed draft arrives live and nothing is asked any more: the parts the
    // owner reviewed are gone from every draft, while the open form (still offered: its outcome is unknown) keeps them.
    const cleared = artifactsRead<ArtifactsRead>(owner, value => value.drafts[0]?.version === 2);
    const lost = await loseNextResponse(owner, "update_artifact");
    await submitUpdate(owner, 1);
    const updating = artifactPanel(owner).getByRole("form", { name: artifactUpdateForm, exact: true });
    const error = updating.getByRole("alert");
    await expect(error).toHaveText(formUnknown);
    const lostResponse = lost();
    const lostBody = JSON.parse(lostResponse.body) as { request: UpdateRequest };
    expect(lostBody.request).toEqual({ command_id: commandId, topic_id: topic, kind: "prd", base_version: 1, ...versionsOf(read) });
    const lostResult = JSON.parse(lostResponse.text) as Receipt;
    const clearedRead = (await cleared).value;
    for (const draft of clearedRead.drafts) expect(Object.keys(draft)).not.toContain("pending");
    const opener = formOpener(artifactDraft(owner, 2), artifactUpdateForm);
    const expectRetained = async () => {
      await expect(artifactPanel(owner).locator('[id$="-pending"]')).toHaveCount(0, live);
      await expect(artifactPanel(owner).locator('[data-record-kind="pending_part"]')).toHaveCount(0);
      await expect(opener).toHaveAttribute("aria-expanded", "true");
      await expect(updating.getByText(reviewedRequest(1), { exact: true })).toBeVisible();
      await expect(updating.getByText(/^Affected part: /)).toHaveText(reviewed.parts.map(part => reviewedPart(part.heading)));
      await expect(updating.getByText(/^Cause: /)).toHaveText(causesOf(reviewed));
      await expect(updating.getByRole("button", { name: updateButton(1), exact: true })).toBeEnabled();
      await expect(error).toHaveText(formUnknown);
      await expect(artifactPanel(owner).getByRole("button", { name: /^Retry / })).toHaveCount(0);
    };
    await expectRetained();
    expect((await reloadArtifacts<ArtifactsRead>(owner)).drafts.map(draft => draft.version)).toEqual([2, 1]);
    await expectRetained();
    // The same submission is the exact kept request with the first receipt; then nothing is asked, so the opener goes.
    const confirmed = await artifactSubmit<UpdateRequest>(owner, updating, artifactUpdateForm, artifactCommit("update_artifact", updateButton(1)));
    expect(confirmed.request.postData()).toBe(lostResponse.body);
    expect(confirmed.result).toEqual(lostResult);
    await expect(artifactDraft(owner, 2).getByRole("status").filter({ hasText: updated(2) })).toHaveText(updated(2));
    await expect(artifactPanel(owner).getByText(reviewedRequest(1), { exact: true })).toHaveCount(0);
    await expect(artifactPanel(owner).getByRole("button", { name: artifactUpdateOpen, exact: true })).toHaveCount(0);
    const afterUpdate = await reloadArtifacts<ArtifactsRead>(owner);
    expect(afterUpdate.drafts.map(draft => draft.version)).toEqual([2, 1]);
    expect(afterUpdate.generated_version).toBe(read.generated_version + 1);

    // The observer's mark commits but its response is lost; it shows live, yet the form stays open and offered with its confirmation, and only its
    // same submission (the exact kept request) confirms it, once.
    const observerRead = await openArtifacts<ArtifactsRead>(observer, topic);
    const markShown = artifactsRead<ArtifactsRead>(observer, value => value.drafts[0]?.status === "official_marked");
    const lostMark = await loseNextResponse(observer, "mark_artifact");
    await submitMark(observer, 2);
    const marking = artifactPanel(observer).getByRole("form", { name: artifactMarkForm, exact: true });
    const markError = marking.getByRole("alert");
    await expect(markError).toHaveText(formUnknown);
    const lostMarkResponse = lostMark();
    const lostMarkBody = JSON.parse(lostMarkResponse.body) as { request: MarkRequest };
    expect(lostMarkBody.request).toEqual({ command_id: commandId, topic_id: topic, kind: "prd", version: 2, ...versionsOf(observerRead.value) });
    const lostMarkResult = JSON.parse(lostMarkResponse.text) as Receipt;
    expect(lostMarkResult.version).toBe(2);
    await markShown;
    const markOpener = formOpener(artifactDraft(observer, 2), artifactMarkForm);
    const expectMarkKept = async () => {
      await expect(artifactBadges(observer, 2)).toHaveText([artifactStatus.marked], live);
      await expect(markOpener).toHaveAttribute("aria-expanded", "true");
      await expect(marking.getByRole("checkbox", { name: markConfirm(2), exact: true })).toBeChecked();
      await expect(marking.getByRole("button", { name: markButton(2), exact: true })).toBeEnabled();
      await expect(markError).toHaveText(formUnknown);
      await expect(artifactPanel(observer).getByRole("button", { name: /^Retry / })).toHaveCount(0);
    };
    await expectMarkKept();
    const markReloaded = await reloadArtifacts<ArtifactsRead>(observer);
    expect(markReloaded.generated_version).toBe(afterUpdate.generated_version + 1);
    await expectMarkKept();
    const markConfirmed = await artifactSubmit<MarkRequest>(observer, marking, artifactMarkForm, artifactCommit("mark_artifact", markButton(2)));
    expect(markConfirmed.request.postData()).toBe(lostMarkResponse.body);
    expect(markConfirmed.result).toEqual(lostMarkResult);
    await expect(artifactDraft(observer, 2).getByRole("status").filter({ hasText: marked(2) })).toHaveText(marked(2));
    await expect(markOpener).toHaveCount(0);
    const markedRead = await reloadArtifacts<ArtifactsRead>(owner);
    expect(markedRead.generated_version).toBe(afterUpdate.generated_version + 1);
    expect(markedRead.drafts[0]).toMatchObject({ version: 2, status: "official_marked", mark: { marked_by: OBSERVER } });
    await expect.poll(async () => (await kinds(consultant)).filter(kind => kind === "artifact").length, live).toBe(2);

    // The observer is removed from the topic: the drafts leave the screen at once and the replay of the same request is refused.
    run(["admin", "topic-member", "remove", "--topic", topic, "--actor-id", outside.accountId(OWNER), "--member-handle", OBSERVER]);
    await expect(topicRefused(observer)).toBeVisible(live);
    await expect(observer.locator("#artifact-drafts")).toHaveCount(0);
    await expect(areaRoot(observer, "artifacts")).toHaveCount(0);
    await noLeaks(observer, [claims.text.p, claims.text.u, markBoundary, causesOf(reviewed)[0].slice("Cause: ".length)]);
    const refused = await replay(observer, lostMarkResponse.request, lostMarkBody);
    expect(refused.ok).toBe(false);
    expect(refused.text).toContain("not found");
    const final = await reloadArtifacts<ArtifactsRead>(owner);
    expect(final.generated_version).toBe(markedRead.generated_version);
    expect(final.drafts[0]).toMatchObject({ version: 2, status: "official_marked", mark: { marked_by: "a former member" } });
    expect((await kinds(consultant)).filter(kind => kind === "artifact")).toHaveLength(2);
  } finally {
    await fixture.close();
  }
});
