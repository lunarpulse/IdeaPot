import { randomUUID } from "node:crypto";
import { expect, test } from "@playwright/test";
import type { Browser, Page, Request } from "@playwright/test";
import {
  artifactBadgeTexts, artifactBadgesOf, artifactCommit, artifactDraft, artifactDraftId, artifactDraftOf, artifactForm, artifactKinds, artifactMarkForm, artifactMarkOpen, artifactPanel,
  artifactStatus, artifactSubmit, artifactUpdateForm, artifactUpdateOpen, artifactsRead, commandId, containsJsonString, countPosts, decisionText, draftDetail, draftDetailClosed, draftSectionHeadings, fillGenerate,
  form, formOpener, formOutcome, formUnknown, freshCommand, generateKind, generatePrd, live, loseNextResponse, markBoundary, markConfirm, markedDraft, markFact, noLeaks, noOfficialReason,
  officializedWithPremise, onlyIds, openArtifacts, openOfficialView, partsOf, refusedTopicRead, reloadArtifacts, replay, routes, seedTopic, topicLine, updatedDraft,
  withoutParagraphs, workbench,
} from "./support";
import type { ArtifactKind, GenerateRequest, MarkRequest, UpdateRequest } from "./support";

const handles = ["tracer_owner", "tracer_observer", "tracer_consultant"] as const;
const [OWNER, OBSERVER, CONSULTANT] = handles;
const passwords = [process.env.TRACER_OWNER_PASSWORD, process.env.TRACER_OBSERVER_PASSWORD, process.env.TRACER_CONSULTANT_PASSWORD];
if (!process.env.IDEAPOT_CLI || passwords.some(value => !value)) throw new Error("Set IDEAPOT_CLI and all three TRACER account passwords");

type Basis = { rendered_version: number; topic_version: number; official_version: number; wording_version: number; official_topic_version: number };
type Lineage = { source: string; state: string | null; version: number | null; member: string | null };
type PartDiff = { heading: string; regenerated: boolean; changed: boolean; causes: string[]; before: string | null; after: string | null };
type Draft = {
  kind: string; version: number; generated_by: string; standing: "current" | "review_needed" | "source_unavailable"; status: "draft" | "official_marked"; superseded: boolean;
  mark?: { marked_by: string; marked_topic_version: number }; update?: { base_version: number; diff_hidden: boolean; parts: PartDiff[] };
  pending?: { parts: { heading: string; causes: string[] }[]; undetermined: boolean };
  body: string | null; sections: { heading: string; basis: Basis; lineage: Lineage[] }[];
};
type ArtifactsRead = {
  topic_version: number; read_at_micros: number; official_stream_version: number; generated_version: number;
  official: { official_version: number; wording_version: number; wording: string; conditions: string | null; uncertainty: string | null } | null; drafts: Draft[];
};
type OfficialContentRead = { current: unknown };
type Receipt = { version: number; cursor: string };

// The four new kinds and the purpose items of each kind's Unconfirmed part (crates/application/src/services/artifact_generated/kind.rs).
const purposes: Record<Exclude<ArtifactKind, "prd">, string[]> = {
  ux: ["Users and context of use", "Journeys and interactions", "Accessibility"],
  architecture: ["System boundaries and components", "Interfaces and data flows", "Quality attributes and constraints"],
  epic: ["Goals and scope", "Outcomes and success criteria", "Dependencies"],
  story: ["Users and needs", "Behavior and scope", "Acceptance criteria"],
};
const dissentPart = "Open dissent and unresolved points";
const reviewNeeded = "Review needed: update the draft before marking it as an official artifact.";
const notRelated = "Only related members can mark an artifact version as official.";
const alreadyMarked = "This artifact version is already marked as an official artifact.";
const unavailable = "Source unavailable; draft cannot be displayed.";
const versionsOf = (read: ArtifactsRead) => ({ topic_version: read.topic_version, official_version: read.official_stream_version, generated_version: read.generated_version });
const stripRead = (value: ArtifactsRead) => ({ ...value, read_at_micros: 0 });

/** The observer's Only-me material: input no other member may ever see in any kind of draft. */
type PrivateInputs = { title: string; body: string };

/** Registers the observer's Only-me material and a claim citing it; only the material is private. */
function privateInputs(directory: string, topic: string, unique: string): PrivateInputs {
  const title = `Observer private notes ${unique}`;
  const body = `Observer private note body ${unique}`;
  const material = workbench(directory, topic, OBSERVER, { RegisterMaterial: { filename: "private-notes.md", title, body: `# ${body}`, audience: "Only me", original_location: null, source_revision: null, authored_at_micros: null } }).target_id;
  const claim = `Observer private claim ${unique}`;
  workbench(directory, topic, OBSERVER, { RecordClaim: { body: claim, form: "Claim", state: "Uncertainty", evidence: [{ material_id: material, version: 1 }], condition: null, scope: null, review_result: null } });
  return { title, body };
}

/** An officialized topic, optionally with the observer's Only-me input, and S-10 opened by the owner and the unrelated consultant. */
async function officialized(browser: Browser, label: string, withPrivate = false) {
  let hidden: PrivateInputs | undefined;
  const { fixture, claims } = await officializedWithPremise(browser, label, (directory, topic, unique) => {
    if (withPrivate) hidden = privateInputs(directory, topic, unique);
  });
  try {
    const [owner, observer, consultant] = fixture.pages;
    const read = await openArtifacts<ArtifactsRead>(owner, fixture.topic);
    await openArtifacts<ArtifactsRead>(consultant, fixture.topic);
    expect(read.value).toMatchObject({ official_stream_version: 1, generated_version: 0, drafts: [] });
    return { fixture, claims, hidden, owner, observer, consultant, official: read.value.official! };
  } catch (error) {
    await fixture.close();
    throw error;
  }
}
type Context = Awaited<ReturnType<typeof officialized>>;

/** What the members read after the PRD and the chosen kind were generated, and the request (body and HTTP request) that generated the chosen kind. */
type Generated = { read: ArtifactsRead; sent: { request: Record<string, unknown> }; http: Request; receipt: Receipt };
/** An update or a mark: the read it left, its request body and its HTTP request. */
type Changed<R extends object> = { read: ArtifactsRead; sent: { request: R }; http: Request };

/**
 * The owner generates a PRD v1, then selects exactly `kind` and generates it: the chosen kind is its own number 1 beside the PRD's number 1, no other kind
 * is generated, both members read the same two drafts and the chosen draft shows the official conditions and uncertainty, the public sources, the
 * premise chain, the open points and its own purpose items as Unconfirmed. With `lose` the chosen generation's response is lost and recovered.
 */
async function generateBeside(context: Context, kind: Exclude<ArtifactKind, "prd">, lose = false): Promise<Generated> {
  const { fixture, claims, hidden, owner, consultant, official } = context;
  const { topic } = fixture;
  const { label } = artifactKinds[kind];
  const sees = (page: Page, count: number) => artifactsRead<ArtifactsRead>(page, value => value.drafts.length === count);
  let seen = Promise.all([sees(owner, 1), sees(consultant, 1)]);
  const prd = await generatePrd(owner);
  expect(prd.response.ok(), await prd.response.text()).toBe(true);
  await seen;
  const afterPrd = await reloadArtifacts<ArtifactsRead>(owner);
  await reloadArtifacts<ArtifactsRead>(consultant);
  expect(afterPrd.drafts.map(draft => [draft.kind, draft.version])).toEqual([["PRD", 1]]);

  // The selection is explicit: choosing the kind sends exactly that kind with the versions the read declared, and only that kind is generated.
  seen = Promise.all([sees(owner, 2), sees(consultant, 2)]);
  let sent: { request: Record<string, unknown> };
  let http: Request;
  let receipt: Receipt;
  if (lose) {
    const lost = await loseNextResponse(owner, "generate_artifact");
    const generating = await fillGenerate(owner, kind);
    await generating.getByRole("button", { name: "Generate draft", exact: true }).click();
    const error = generating.getByRole("alert");
    await expect(error).toHaveText(formUnknown);
    const lostResponse = lost();
    sent = JSON.parse(lostResponse.body) as { request: Record<string, unknown> };
    receipt = JSON.parse(lostResponse.text) as Receipt;
    http = lostResponse.request;
    await seen;
    // The live update shows the committed draft while the form stays open with its kind and its unknown outcome; nothing outside it offers a retry.
    await expect(artifactDraftOf(owner, kind, 1)).toBeVisible(live);
    const opener = formOpener(artifactPanel(owner), artifactForm);
    const expectKept = async () => {
      await expect(opener).toHaveAttribute("aria-expanded", "true");
      await expect(generating.getByRole("combobox", { name: "Draft kind", exact: true })).toHaveValue(artifactKinds[kind].request);
      await expect(error).toHaveText(formUnknown);
      await expect(artifactPanel(owner).getByRole("button", { name: /^Retry / })).toHaveCount(0);
    };
    await expectKept();
    expect((await reloadArtifacts<ArtifactsRead>(owner)).drafts.map(draft => [draft.kind, draft.version])).toEqual([[label, 1], ["PRD", 1]]);
    await expectKept();
    // The same submission sends the exact kept request, kind included, and returns the first receipt; the form closes and says so.
    const confirmed = await artifactSubmit<GenerateRequest>(owner, generating, artifactForm, artifactCommit("generate_artifact"));
    expect(confirmed.request.postData()).toBe(lostResponse.body);
    expect(confirmed.result).toEqual(receipt);
    await expect(artifactPanel(owner).getByText(formUnknown, { exact: true })).toHaveCount(0);
    await expect(opener).toHaveAttribute("aria-expanded", "false");
    // The original request still returns its receipt and writes nothing twice.
    const repeated = await replay(owner, lostResponse.request, sent);
    expect(repeated.ok, repeated.text).toBe(true);
    expect(JSON.parse(repeated.text)).toEqual(receipt);
  } else {
    const chosen = await generateKind(owner, kind);
    expect(chosen.response.ok(), await chosen.response.text()).toBe(true);
    sent = chosen.payload;
    http = chosen.request;
    receipt = chosen.result;
    await seen;
  }
  expect(sent.request).toEqual({ command_id: commandId, topic_id: topic, kind: artifactKinds[kind].request, topic_version: afterPrd.topic_version, official_version: 1, generated_version: 1 });
  expect(Object.keys(receipt).sort()).toEqual(["cursor", "version"]);
  expect(receipt.version).toBe(1);
  // The form closed and said so beside its opener; the focus is on the new draft of the chosen kind.
  const line = formOutcome(owner, "artifact-generate");
  await expect(line).toHaveText(`${label} draft v1 generated.`);
  await expect(line).toHaveAttribute("role", "status");
  await expect(artifactDraftOf(owner, kind, 1)).toBeFocused();

  // Both members read the same two drafts: the chosen kind's number 1 and the PRD's number 1, neither superseding the other.
  const ownerRead = await reloadArtifacts<ArtifactsRead>(owner);
  const consultantRead = await reloadArtifacts<ArtifactsRead>(consultant);
  expect(stripRead(consultantRead)).toEqual(stripRead(ownerRead));
  expect(ownerRead.generated_version).toBe(2);
  expect(ownerRead.drafts.map(draft => [draft.kind, draft.version, draft.superseded, draft.status, draft.standing])).toEqual([[label, 1, false, "draft", "current"], ["PRD", 1, false, "draft", "current"]]);
  const [chosenDraft, prdDraft] = ownerRead.drafts;
  expect(chosenDraft.generated_by).toBe(OWNER);
  expect(chosenDraft.body).toContain(`# ${label} draft`);
  expect(prdDraft.body).toContain("# PRD draft");
  expect(chosenDraft.sections.map(section => section.heading)).toEqual(draftSectionHeadings);
  // The same official inputs and lineage in both kinds; only the title and the purpose items differ.
  expect(chosenDraft.sections.map(section => section.lineage)).toEqual(prdDraft.sections.map(section => section.lineage));
  expect(partsOf(chosenDraft.body!).parts.slice(0, 4)).toEqual(partsOf(prdDraft.body!).parts.slice(0, 4));
  const text = claims.text;
  for (const part of [official.wording, official.conditions!, official.uncertainty!, text.p, text.pCondition, text.q, text.material, text.u, "Unconfirmed"]) expect(chosenDraft.body).toContain(part);
  const unconfirmed = partsOf(chosenDraft.body!).parts[4];
  expect(unconfirmed).toBe(`## Unconfirmed\n\n${purposes[kind].map(item => `- ${item}: Unconfirmed\n`).join("")}`);
  const sources = chosenDraft.sections.flatMap(section => section.lineage).map(entry => entry.source);
  for (const source of ["Official wording", "Official conditions", "Official uncertainty", "Agreed to the official wording", "Premise claim", "Evidence", "Conditional claim"]) expect(sources).toContain(source);
  onlyIds(JSON.stringify(ownerRead.drafts), fixture.unique, []);
  if (hidden) for (const secret of [hidden.title, hidden.body]) expect(containsJsonString(ownerRead, secret)).toBe(false);

  // The screen shows every part to both members, each draft under its own kind and number; only the unrelated member's mark opener says why it is
  // blocked (positive control: the owner's does not).
  const withoutMarkReason = (text: string) => withoutParagraphs(text, [notRelated]);
  await expect(artifactDraftOf(consultant, kind, 1)).toContainText(notRelated);
  const ownerText = await artifactDraftOf(owner, kind, 1).innerText();
  const consultantText = await artifactDraftOf(consultant, kind, 1).innerText();
  expect(ownerText).not.toContain(notRelated);
  expect(withoutMarkReason(consultantText)).toBe(ownerText);
  for (const page of [owner, consultant]) {
    const item = artifactDraftOf(page, kind, 1);
    await expect(item).toHaveAttribute("data-draft-kind", label);
    await expect(item).toHaveAttribute("data-draft-standing", "current");
    await expect(item.getByRole("heading", { name: `${label} draft v1`, exact: true })).toBeVisible();
    await expect(artifactDraft(page, 1).getByRole("heading", { name: "PRD draft v1", exact: true })).toBeVisible();
    await expect(artifactPanel(page).locator("#artifact-drafts > li")).toHaveCount(2);
    for (const marker of ["Draft — not official content", "Based on official decision content", "Lineage"]) await expect(item).toContainText(marker);
    await draftDetailClosed(page, kind, 1, "text");
    const rendered = await draftDetail(page, kind, 1, "text");
    await expect(rendered).toContainText(`# ${label} draft`);
    for (const part of [official.conditions!, official.uncertainty!, text.p, text.q, text.material]) await expect(rendered).toContainText(part);
    for (const purpose of purposes[kind]) await expect(rendered).toContainText(`- ${purpose}: Unconfirmed`);
    await expect(artifactBadgesOf(page, kind, 1)).toHaveText(artifactBadgeTexts(chosenDraft));
    await expect(artifactBadgesOf(page, "prd", 1)).toHaveText(artifactBadgeTexts(prdDraft));
    // No other kind was generated and nothing of the other kinds is listed.
    for (const other of Object.keys(purposes).filter(candidate => candidate !== kind)) await expect(artifactPanel(page).locator(`#${artifactDraftId(other as ArtifactKind, 1)}`)).toHaveCount(0);
    if (hidden) await noLeaks(page, [hidden.title, hidden.body]);
  }
  return { read: ownerRead, sent, http, receipt };
}

/**
 * A new public objection to the conditional claim U reaches only the open-points part of every draft that lists it; the owner updates only the chosen kind,
 * which renders again that part alone with every other byte, lineage and basis kept, and the PRD of the same number stays as it was, still asking for review.
 */
async function updateOnly(context: Context, kind: Exclude<ArtifactKind, "prd">, generated: Generated): Promise<Changed<UpdateRequest>> {
  const { fixture, claims, owner, consultant } = context;
  const { topic, directory, unique } = fixture;
  const { label } = artifactKinds[kind];
  const asked = artifactsRead<ArtifactsRead>(owner, value => value.drafts.length === 2 && value.drafts.every(draft => draft.pending !== undefined));
  workbench(directory, topic, CONSULTANT, { RaiseObjection: { claim_id: claims.u, version: 1, cited_evidence: null, reason: `Only one team signed up ${unique}` } });
  const pendingRead = (await asked).value;
  for (const draft of pendingRead.drafts) {
    expect(draft.standing).toBe("review_needed");
    expect(draft.pending).toEqual({ parts: [{ heading: dissentPart, causes: expect.any(Array) }], undetermined: false });
  }
  const base = pendingRead.drafts.find(draft => draft.kind === label)!;
  const prdBefore = pendingRead.drafts.find(draft => draft.kind === "PRD")!;
  for (const page of [owner, consultant]) {
    const item = artifactDraftOf(page, kind, 1);
    await expect(item.locator('[data-record-kind="pending_part"]')).toHaveText([`Affected part: ${dissentPart}`], live);
    await expect(artifactDraft(page, 1).locator('[data-record-kind="pending_part"]')).toHaveText([`Affected part: ${dissentPart}`], live);
    await expect(artifactBadgesOf(page, kind, 1)).toHaveText(artifactBadgeTexts(base));
  }
  // Both kinds of the same number ask: each newest draft offers its own update, whose form names it by its kind and number.
  await expect(artifactPanel(owner).getByRole("button", { name: artifactUpdateOpen, exact: true })).toHaveCount(2);
  await expect(formOpener(artifactDraft(owner, 1), artifactUpdateForm)).toHaveCount(1);
  const updating = await form(artifactDraftOf(owner, kind, 1), artifactUpdateForm);
  await expect(updating.getByRole("button", { name: /^Update / })).toHaveText([`Update ${label} draft v1`]);

  const reflected = artifactsRead<ArtifactsRead>(owner, value => value.drafts.some(draft => draft.kind === label && draft.version === 2));
  const update = await updatedDraft(owner, 1, kind);
  expect(update.payload.request).toEqual({ command_id: commandId, topic_id: topic, kind: artifactKinds[kind].request, base_version: 1, ...versionsOf(pendingRead) });
  const result = update.result;
  expect(Object.keys(result).sort()).toEqual(["cursor", "version"]);
  expect(result.version).toBe(2);
  // The form closed, its opener went (the new draft asks nothing), it said so and the focus is on the new draft.
  await expect(artifactDraftOf(owner, kind, 2).getByText(`${label} draft v2 created by the update.`, { exact: true })).toBeVisible();
  await expect(artifactDraftOf(owner, kind, 2)).toBeFocused();
  const read = (await reflected).value;
  expect(read.generated_version).toBe(generated.read.generated_version + 1);
  expect(read.drafts.map(draft => [draft.kind, draft.version, draft.superseded])).toEqual([[label, 2, false], [label, 1, true], ["PRD", 1, false]]);
  const [next, superseded, prd] = read.drafts;
  expect(next).toMatchObject({ status: "draft", standing: "current", generated_by: OWNER });
  expect(Object.keys(next)).not.toContain("pending");
  expect(superseded.body).toBe(base.body);
  // Only the open-points part was rendered again: every other part keeps its bytes, lineage and basis, and the preamble is the kind's own.
  const [before, after] = [partsOf(base.body!), partsOf(next.body!)];
  expect(after.preamble).toBe(before.preamble);
  expect(after.preamble).toContain(`# ${label} draft`);
  for (const [index, heading] of draftSectionHeadings.entries()) {
    const rendered = heading === dissentPart;
    expect(after.parts[index] === before.parts[index], heading).toBe(!rendered);
    expect(next.sections[index].basis.rendered_version, heading).toBe(rendered ? 2 : 1);
    if (!rendered) {
      expect(next.sections[index].basis).toEqual(base.sections[index].basis);
      expect(next.sections[index].lineage).toEqual(base.sections[index].lineage);
    }
  }
  expect(next.update!.base_version).toBe(1);
  expect(next.update!.parts.filter(part => part.regenerated).map(part => part.heading)).toEqual([dissentPart]);
  const part = next.update!.parts.find(candidate => candidate.heading === dissentPart)!;
  expect(part).toMatchObject({ regenerated: true, changed: true, before: before.parts[3], after: after.parts[3] });
  // The objection is listed by its status against the claim it names; its reason text is never copied into a draft.
  expect(part.before).not.toContain("Objection [");
  expect(part.after).toContain(`- Objection [Under review] to the claim:\n  > ${claims.text.u}`);
  expect(part.after).not.toContain(`Only one team signed up ${unique}`);
  expect(next.body).toBe(base.body!.replace(part.before!, part.after!));
  // The PRD of the same number is exactly as it was: not superseded, not updated, still asking for review.
  expect(prd).toEqual(prdBefore);
  expect(prd).toMatchObject({ version: 1, superseded: false, standing: "review_needed" });
  for (const page of [owner, consultant]) {
    const item = artifactDraftOf(page, kind, 2);
    await expect(item.locator(`#${artifactDraftId(kind, 2)}-update-base`)).toHaveText("Based on draft 1", live);
    const rows = item.locator(`ol#${artifactDraftId(kind, 2)}-parts > li`);
    await expect(rows).toHaveCount(draftSectionHeadings.length);
    for (const [index, row] of next.update!.parts.entries()) {
      await expect(rows.nth(index).locator("h5")).toHaveText(row.heading);
      await expect(rows.nth(index).locator('[data-record-kind="part_change"]')).toHaveText(row.changed ? "Changed" : "Unchanged");
      if (row.regenerated) {
        expect(await rows.nth(index).locator('pre[data-side="before"]').textContent()).toBe(row.before);
        expect(await rows.nth(index).locator('pre[data-side="after"]').textContent()).toBe(row.after);
      } else {
        await expect(rows.nth(index).locator("pre")).toHaveCount(0);
      }
    }
    expect(await (await draftDetail(page, kind, 2, "text")).textContent()).toBe(next.body);
    await expect(artifactBadgesOf(page, kind, 2)).toHaveText(artifactBadgeTexts(next));
    await expect(artifactBadgesOf(page, kind, 1)).toHaveText(artifactBadgeTexts(superseded));
    await expect(artifactBadgesOf(page, "prd", 1)).toHaveText(artifactBadgeTexts(prd));
    await expect(artifactDraft(page, 1).locator('[data-record-kind="pending_part"]')).toHaveText([`Affected part: ${dissentPart}`]);
    await expect(artifactPanel(page).locator("#artifact-drafts > li")).toHaveCount(3);
  }
  const consultantRead = await reloadArtifacts<ArtifactsRead>(consultant);
  expect(stripRead(consultantRead)).toEqual(stripRead(read));
  onlyIds(JSON.stringify(read.drafts), unique, []);
  return { read, sent: update.payload, http: update.request };
}

/**
 * A related member marks exactly the chosen kind's newest version after confirming its review: that draft alone becomes an official-marked artifact while the
 * PRD of the same number, the S-08 panel, the official content and the topic version stay as they were; an unrelated member, a second mark and the PRD that still
 * needs review are refused for their own reasons.
 */
async function markOnly(context: Context, kind: Exclude<ArtifactKind, "prd">, updated: { read: ArtifactsRead }): Promise<Changed<MarkRequest>> {
  const { fixture, owner, observer, consultant } = context;
  const { topic } = fixture;
  const { label } = artifactKinds[kind];
  const decisionBefore = await decisionText(owner, topic);
  const versionBefore = await topicLine(owner).innerText();
  const officialBefore = (await openOfficialView<OfficialContentRead>(owner)).value.current;
  expect(officialBefore).not.toBeNull();
  const observerRead = await openArtifacts<ArtifactsRead>(observer, topic);
  await openArtifacts<ArtifactsRead>(consultant, topic);
  expect(stripRead(observerRead.value)).toEqual(stripRead(updated.read));
  // Each newest unmarked draft offers its own mark, whose confirmation names its kind and number; the chosen one is the newest of its kind.
  await expect(artifactPanel(observer).getByRole("button", { name: artifactMarkOpen, exact: true })).toHaveCount(2);
  const prdMarking = await form(artifactDraft(observer, 1), artifactMarkForm);
  await expect(prdMarking.getByRole("checkbox")).toHaveCount(1);
  await expect(prdMarking.getByRole("checkbox", { name: markConfirm(1, "PRD"), exact: true })).not.toBeChecked();
  const marking = await form(artifactDraftOf(observer, kind, 2), artifactMarkForm);
  await expect(marking.getByRole("checkbox")).toHaveCount(1);
  await expect(marking.getByRole("checkbox", { name: markConfirm(2, label), exact: true })).not.toBeChecked();
  // The member who is not related cannot open a mark: its opener says why, does not open, and nothing is sent (the server's refusal is below).
  const consultantMarks = countPosts(consultant, "mark_artifact");
  const notRelatedOpener = formOpener(artifactDraftOf(consultant, kind, 2), artifactMarkForm);
  await expect(notRelatedOpener).toHaveAttribute("aria-disabled", "true");
  await expect(notRelatedOpener).toHaveAccessibleDescription(notRelated);
  await notRelatedOpener.click({ force: true });
  await expect(notRelatedOpener).toHaveAttribute("aria-expanded", "false");
  await expect(artifactPanel(consultant).getByRole("form", { name: artifactMarkForm, exact: true })).toHaveCount(0);
  expect(consultantMarks()).toBe(0);
  const seen = artifactsRead<ArtifactsRead>(consultant, value => value.drafts.some(draft => draft.kind === label && draft.status === "official_marked"));
  const marked = await markedDraft(observer, 2, kind);
  expect(marked.payload.request).toEqual({ command_id: commandId, topic_id: topic, kind: artifactKinds[kind].request, version: 2, ...versionsOf(observerRead.value) });
  const receipt = marked.result;
  expect(Object.keys(receipt).sort()).toEqual(["cursor", "version"]);
  expect(receipt.version).toBe(2);
  // The form closed, its opener went (the draft is marked), it said so and the focus is on the marked draft.
  await expect(artifactDraftOf(observer, kind, 2).getByText(`${label} draft v2 marked as an official artifact.`, { exact: true })).toBeVisible();
  await expect(artifactDraftOf(observer, kind, 2)).toBeFocused();
  await expect(formOpener(artifactDraftOf(observer, kind, 2), artifactMarkForm)).toHaveCount(0);
  const read = (await seen).value;
  expect(read.drafts.map(draft => [draft.kind, draft.version, draft.status])).toEqual([[label, 2, "official_marked"], [label, 1, "draft"], ["PRD", 1, "draft"]]);
  expect(read.drafts[0]).toMatchObject({ standing: "current", superseded: false, mark: { marked_by: OBSERVER, marked_topic_version: observerRead.value.topic_version } });
  expect(read.drafts[0].body).toBe(updated.read.drafts[0].body);
  expect(read.generated_version).toBe(observerRead.value.generated_version + 1);
  for (const page of [observer, consultant]) {
    await expect(artifactBadgesOf(page, kind, 2)).toHaveText([artifactStatus.marked], live);
    await expect(artifactDraftOf(page, kind, 2).locator(`#${artifactDraftId(kind, 2)}-mark`)).toHaveText(markFact(OBSERVER, observerRead.value.topic_version));
    await expect(artifactDraftOf(page, kind, 2).locator('[data-record-kind="mark_boundary"]')).toHaveText(markBoundary);
    // The PRD of the same number carries no mark and still asks for review.
    await expect(artifactDraft(page, 1).locator("#artifact-draft-1-mark")).toHaveCount(0);
    await expect(artifactBadgesOf(page, "prd", 1)).toHaveText([artifactStatus.draft, artifactStatus.reviewNeeded]);
  }
  // Marking is no decision, agreement or fact verification: S-08, the official content and the topic version are as they were.
  expect(await decisionText(owner, topic)).toBe(decisionBefore);
  await expect(topicLine(owner)).toHaveText(versionBefore);
  expect((await openOfficialView<OfficialContentRead>(owner)).value.current).toEqual(officialBefore);

  // An unrelated member, a second mark and the PRD that still needs review are refused in their own words and write nothing.
  const refused = async (page: Page, change: Partial<MarkRequest>, message: string) => {
    const attempt = await replay(page, marked.request, freshCommand(marked.payload, change));
    expect(attempt.ok, attempt.text).toBe(false);
    expect(attempt.text).toContain(message);
  };
  const versions = versionsOf((await openArtifacts<ArtifactsRead>(observer, topic)).value);
  await refused(consultant, versions, notRelated);
  await refused(observer, versions, alreadyMarked);
  await refused(observer, { ...versions, kind: "prd", version: 1 }, reviewNeeded);
  const settled = await reloadArtifacts<ArtifactsRead>(observer);
  expect(settled.generated_version).toBe(read.generated_version);
  expect(settled.drafts.map(draft => [draft.kind, draft.version, draft.status])).toEqual([[label, 2, "official_marked"], [label, 1, "draft"], ["PRD", 1, "draft"]]);
  return { read, sent: marked.payload, http: marked.request };
}

test("a UX draft is generated only when selected, beside the PRD of the same number, with its conditions, sources and Unconfirmed items, updated in the part an objection reaches and marked by a related member alone, and without official content nothing is generated", async ({ browser }) => {
  test.setTimeout(480_000);
  const context = await officialized(browser, "artifact-templates-ux");
  try {
    const { fixture, owner } = context;
    const { topic, directory, unique } = fixture;
    // A topic without official content: the generation's opener says why it is blocked and does not open, and a direct UX request is refused with no write.
    const emptyTitle = `Templates without official content ${unique}`;
    const empty = seedTopic(directory, `artifact-templates-empty-${unique}`, {
      owner: OWNER, title: emptyTitle, purpose: "Keep a topic without official content", members: [CONSULTANT], related: [{ handle: OWNER, reason: `Owns the empty topic ${unique}` }],
    });
    const emptyRead = await openArtifacts<ArtifactsRead>(owner, empty);
    expect(emptyRead.value).toMatchObject({ official: null, official_stream_version: 0, generated_version: 0, drafts: [] });
    const generations = countPosts(owner, "generate_artifact");
    const blocked = formOpener(artifactPanel(owner), artifactForm);
    await expect(blocked).toHaveAttribute("aria-disabled", "true");
    await expect(blocked).toHaveAccessibleDescription(noOfficialReason);
    await blocked.click({ force: true });
    await expect(blocked).toHaveAttribute("aria-expanded", "false");
    await expect(artifactPanel(owner).getByRole("form", { name: artifactForm, exact: true })).toHaveCount(0);
    expect(generations()).toBe(0);
    await openArtifacts<ArtifactsRead>(owner, topic);

    const generated = await generateBeside(context, "ux");
    const refusal = await replay(owner, generated.http, freshCommand(generated.sent, { topic_id: empty, topic_version: emptyRead.value.topic_version, official_version: 0, generated_version: 0 }));
    expect(refusal.ok).toBe(false);
    expect(refusal.text).toContain("Official content is required before generating a UX draft.");
    expect((await reloadArtifacts<ArtifactsRead>(owner)).drafts.map(draft => [draft.kind, draft.version])).toEqual([["UX", 1], ["PRD", 1]]);
    expect((await openArtifacts<ArtifactsRead>(owner, empty)).value.drafts).toEqual([]);
    await openArtifacts<ArtifactsRead>(owner, topic);

    const updated = await updateOnly(context, "ux", generated);
    await markOnly(context, "ux", updated);
  } finally {
    await context.fixture.close();
  }
});

test("an Architecture draft keeps the Only-me input and a non-member out, shares its conditions and sources with every member, and is updated and marked on its own", async ({ browser }) => {
  test.setTimeout(480_000);
  const context = await officialized(browser, "artifact-templates-architecture", true);
  try {
    const { fixture, owner, observer, consultant, hidden } = context;
    const { topic, directory, unique } = fixture;
    const generated = await generateBeside(context, "architecture");
    // Positive fence: the public material is in the draft; the Only-me material, its body and its evidence title are in no part, lineage or handle of any kind.
    const [draft] = generated.read.drafts;
    expect(draft.body).toContain(context.claims.text.material);
    expect(draft.body).not.toContain(hidden!.title);
    expect(draft.body).not.toContain(hidden!.body);
    expect(draft.sections.flatMap(section => section.lineage).filter(entry => entry.source === "Evidence")).toHaveLength(1);
    const updated = await updateOnly(context, "architecture", generated);
    const marked = await markOnly(context, "architecture", updated);
    for (const page of [owner, consultant]) {
      await noLeaks(page, [hidden!.title, hidden!.body]);
      for (const read of [generated.read, updated.read, marked.read]) for (const secret of [hidden!.title, hidden!.body]) expect(containsJsonString(read, secret)).toBe(false);
    }

    // A topic the observer does not belong to: the observer's generation, update and mark requests are the same "not found" as for a topic that does not exist.
    const otherTitle = `Templates of another team ${unique}`;
    const other = seedTopic(directory, `artifact-templates-other-${unique}`, {
      owner: OWNER, title: otherTitle, purpose: "Keep a topic the observer is not in", members: [CONSULTANT], related: [{ handle: OWNER, reason: `Owns the other topic ${unique}` }],
    });
    const forged = (topicId: string) => ({ topic_id: topicId, topic_version: 1, official_version: 0, generated_version: 0 });
    const refusals = async (from: Request, body: (topicId: string) => object) => {
      const outsider = await replay(observer, from, body(other));
      const missing = await replay(observer, from, body(randomUUID()));
      expect(outsider.ok).toBe(false);
      expect([outsider.status, outsider.text]).toEqual([missing.status, missing.text]);
      expect(outsider.text).toContain("not found");
      expect(outsider.text).not.toContain("Official content is required");
      expect(outsider.text).not.toContain(otherTitle);
    };
    await refusals(generated.http, topicId => freshCommand(generated.sent, forged(topicId)));
    await refusals(updated.http, topicId => freshCommand(updated.sent, { ...forged(topicId), base_version: 1 }));
    await refusals(marked.http, topicId => freshCommand(marked.sent, { ...forged(topicId), version: 2 }));
    // The topic frame refuses the other topic on its artifacts screen: the same answer as for a topic that does not exist.
    const nowhere = randomUUID();
    expect(await refusedTopicRead(observer, routes.artifacts(other), other)).toBe(await refusedTopicRead(observer, routes.artifacts(nowhere), nowhere));
    await refusedTopicRead(observer, routes.artifacts(other), other);
    await noLeaks(observer, [otherTitle, "Official content is required"]);
    // Nothing the refusals sent wrote a draft: the topic still has exactly its four events of drafts and the other topic none.
    expect((await openArtifacts<ArtifactsRead>(owner, topic)).value.generated_version).toBe(4);
    expect((await openArtifacts<ArtifactsRead>(owner, other)).value.generated_version).toBe(0);
  } finally {
    await context.fixture.close();
  }
});

test("an Epic draft is hidden from every member, with no text and no count, when a public source it cites is withdrawn, and cannot then be updated or marked", async ({ browser }) => {
  test.setTimeout(480_000);
  const context = await officialized(browser, "artifact-templates-epic");
  try {
    const { fixture, claims, owner, observer, consultant } = context;
    const { topic, directory, unique } = fixture;
    const generated = await generateBeside(context, "epic");
    const updated = await updateOnly(context, "epic", generated);
    const marked = await markOnly(context, "epic", updated);
    expect(marked.read.drafts[0].status).toBe("official_marked");

    // Withdrawing the public material every kind cites hides every stored draft live, whatever its kind and number.
    // The mark left the owner on S-08: S-10 is opened again, as the consultant still has it.
    await openArtifacts<ArtifactsRead>(owner, topic);
    const hides = (page: Page) => artifactsRead<ArtifactsRead>(page, value => value.drafts.length === 3 && value.drafts.every(draft => draft.standing === "source_unavailable"));
    const hidden = Promise.all([hides(owner), hides(consultant)]);
    workbench(directory, topic, OWNER, { WithdrawMaterial: { material_id: claims.material, reason: `The pilot log was withdrawn ${unique}` } });
    const [ownerHidden, consultantHidden] = await hidden;
    expect(stripRead(consultantHidden.value)).toEqual(stripRead(ownerHidden.value));
    expect(ownerHidden.value.drafts.map(draft => [draft.kind, draft.version])).toEqual([["Epic", 2], ["Epic", 1], ["PRD", 1]]);
    for (const draft of ownerHidden.value.drafts) {
      expect(draft).toMatchObject({ standing: "source_unavailable", body: null, sections: [] });
      for (const gone of ["mark", "update", "pending", "impacts"]) expect(Object.keys(draft)).not.toContain(gone);
    }
    for (const text of [claims.text.material, claims.text.q]) expect(containsJsonString(ownerHidden.value.drafts, text)).toBe(false);
    for (const page of [owner, consultant]) {
      for (const [kind, version] of [["epic", 2], ["epic", 1], ["prd", 1]] as const) {
        const item = artifactDraftOf(page, kind, version);
        await expect(item).toHaveAttribute("data-draft-standing", "source_unavailable", live);
        await expect(item).toContainText(unavailable);
        await expect(item.locator(`#${artifactDraftId(kind, version)}-body`)).toHaveCount(0);
        await expect(item).not.toContainText("Lineage");
        await expect(item).not.toContainText(claims.text.q);
        await expect(item.locator(`#${artifactDraftId(kind, version)}-mark`)).toHaveCount(0);
      }
      await noLeaks(page, [claims.text.material]);
    }
    // A direct update or mark of the Epic is refused with the same safe sentence and writes nothing.
    const versions = versionsOf(await reloadArtifacts<ArtifactsRead>(owner));
    const update = await replay(owner, updated.http, freshCommand(updated.sent, { base_version: 2, ...versions }));
    expect(update.ok).toBe(false);
    expect(update.text).toContain(unavailable);
    const mark = await replay(observer, marked.http, freshCommand(marked.sent, { version: 2, ...versions }));
    expect(mark.ok).toBe(false);
    expect(mark.text).toContain(unavailable);
    expect((await reloadArtifacts<ArtifactsRead>(owner)).generated_version).toBe(versions.generated_version);
  } finally {
    await context.fixture.close();
  }
});

test("a Story draft whose generation response is lost keeps its open form and is confirmed by the byte-identical same submission into one Story, then updated and marked beside the PRD of the same number", async ({ browser }) => {
  test.setTimeout(480_000);
  const context = await officialized(browser, "artifact-templates-story");
  try {
    const generated = await generateBeside(context, "story", true);
    expect(generated.read.drafts.filter(draft => draft.kind === "Story")).toHaveLength(1);
    const updated = await updateOnly(context, "story", generated);
    const marked = await markOnly(context, "story", updated);
    expect(marked.read.drafts.filter(draft => draft.kind === "Story").map(draft => draft.version)).toEqual([2, 1]);
    // The mark left the owner on S-08: S-10 is opened again, as the consultant still has it.
    await openArtifacts<ArtifactsRead>(context.owner, context.fixture.topic);
    for (const page of [context.owner, context.consultant]) {
      await expect(artifactPanel(page).getByText(formUnknown, { exact: true })).toHaveCount(0);
      await expect(formOpener(artifactPanel(page), artifactForm)).toHaveAttribute("aria-expanded", "false");
      await expect(artifactPanel(page).locator("#artifact-drafts > li")).toHaveCount(3);
    }
  } finally {
    await context.fixture.close();
  }
});
