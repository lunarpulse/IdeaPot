import { randomUUID } from "node:crypto";
import { expect, test } from "@playwright/test";
import type { Page, Request } from "@playwright/test";
import {
  noSurfaceCodes, addMeaning, agreeOnWording, answerMarker, areaRoot, artifactBadgeTexts, artifactBadgesOf, artifactDraft, artifactDraftOf, artifactImpacts, artifactSummary, artifactsRead, artifactStatus,
  ask, changedHead, compareHeading, exportStatus, formOutcome, formRejected, mainContent, markedDraft, noChange, noRecall, notRecorded, readAgainApplied, readyArtifacts, readyHandoff, refusedTopicRead,
  routes, topicRefused as unavailable, topicRevoked, updatedDraft,
  attentionRead, checkUnderstanding, choose, cliLive, closedByOfficial, commit, conceptMaterialChoice, conceptsDescription, conceptsPanel, conceptsRead, containsJsonString,
  correctMeaning, createConcept, decisionPanel, decisionText, deliveredChangedAction, deliveredChangedImpact, deliveredChangedReason, draftReviewAction, draftReviewImpact,
  draftReviewReason, draftSectionHeadings, endKey, events, expectTopicVersionOf, exportedHandoff, form, generatedDrafts, generateKind, generatePrd, goToArea, handoffChanges, handoffCompare, materialAction,
  handoffExport, handoffPanel, handoffPreview, handoffRead, handoffRecord, handoffRecordPart, handoffRecords, impactChange, kinds, live, markBoundary, markFact, noLeaks,
  notified, officialContent, officializedWithPremise, officializeFrom, officialReview, onlyIds, openArtifacts, openChange, openClientRelay, openConcepts, openDraft, openHandoff,
  openEvidence, openHeading, openImpactReview, openOfficialView, openResultPreview, openSession, openTopicAttention, openWorkbench, partsOf, pendingAction, pendingImpact, pendingReason,
  prepareButton, previewedHandoff, probe, qaArticle, reconsiderationPanel, recordAnchor, recordClientReview, recordLink, recordRelation, recordResultRelay, register, relationsNote, relationsNoteLine, relationsPanel,
  reloadArtifacts, reloadConcepts, replay, reviewLine, reviewStatus, run, seedPremiseClaims, seedTopicAccounts, selectBox, setupDecisionTopic, shownTopicVersion, stateDecision, stateDelivery,
  targetCandidate, topicLine, topicVersion, understanding, utcDay, uuid, withoutConceptsReadTime, withoutParagraphs, workbench, workspaceNav,
  dissentPart, notConfirmed, prepareName as linkName, reachedResult, refusalCode, expectUnknownTarget,
} from "./support";
import type { AttentionLink, PremiseClaims, ProbeEvent } from "./support";

const handles = ["tracer_owner", "tracer_observer", "tracer_consultant"] as const;
const [OWNER, OBSERVER, CONSULTANT] = handles;
const passwords = [process.env.TRACER_OWNER_PASSWORD, process.env.TRACER_OBSERVER_PASSWORD, process.env.TRACER_CONSULTANT_PASSWORD];
if (!process.env.IDEAPOT_CLI || passwords.some(value => !value)) throw new Error("Set IDEAPOT_CLI and all three TRACER account passwords");

// The wire shapes this spec reads (crates/wire/src/{artifact,delivery,attention}.rs); only the fields it asserts.
type Impact = { kind: string; draft_version: number; part: string | null; cause: string; reconsideration: { number: number; status: string } | null; change_topic_version: number | null };
type Draft = {
  kind: string; version: number; standing: "current" | "review_needed" | "source_unavailable"; status: "draft" | "official_marked"; superseded: boolean; body: string | null;
  sections: { heading: string }[]; impacts?: Impact[]; pending?: { parts: { heading: string; causes: string[] }[]; undetermined: boolean };
  update?: { base_version: number; parts: { heading: string; regenerated: boolean }[] }; mark?: { marked_by: string; marked_topic_version: number };
};
type ArtifactsRead = {
  topic_version: number; read_at_micros: number; official_stream_version: number; generated_version: number;
  official: { official_version: number; wording: string; conditions: string | null; uncertainty: string | null } | null; drafts: Draft[];
};
type ImpactReviewRead = { topic_version: number; changes: { topic_version: number; generated_drafts?: Impact[] }[] };
type Change = { item_title: string; text: string; part?: string };
type Record = {
  export: number; context_version: number; items: string[]; target: string; purpose: string; bundle_sha256: string; delivery: { delivery: number; confirmed_by: string } | null;
  redelivers?: number; redelivered_as?: { export: number; delivered: boolean }[]; comparison?: { changes: Change[]; withdrawn_sources: boolean };
};
type Item = { kind: string; [key: string]: unknown };
type Candidate = { item: Item; title: string; lineage: string; note: string | null };
type Candidates = { topic_version: number; read_at_micros: number; items: Candidate[]; records: Record[]; records_total: number };
type Preview = {
  topic_version: number; included: { title: string }[]; excluded: { title: string; reason: string }[]; bundle_json: string | null; bundle_sha256: string | null; exportable: boolean;
  redelivery?: { previous_export: number; rows: string[]; identical: boolean };
};
type PreviewRequest = { topic_id: string; target: string; purpose: string; items: { item: Item; confirmed: boolean }[]; redelivers?: number };
type Bundle = {
  handoff: { target: string; purpose: string }; topic: { context_version: number }; states_notice: string;
  allowed_scope: { included: string[]; grants_write: boolean; grants_execution: boolean; recallable: boolean };
  official_record: {
    official_version: number; wording: string; conditions: string | null; uncertainty: string | null; agreement: { state: string; agreed_members: number };
    client_review: { state: string; official_version: number | null }; invariants: { number: number; version: number; statement: string }[];
    premises: { text: string; state: string; condition: string | null }[]; open_points: { kind: string; text: string; state: string }[];
  } | null;
  artifacts: { kind: string; version: number; marking: string; body: string }[];
  concepts: { concept: number; term: string; meanings: { meaning: number; version: number; text: string }[] }[];
  relations: { relation: number; kind: string; condition: string | null }[];
};
type AttentionItem = { item_key: string; reason: string; impact: string; action: string; links: AttentionLink[] };
type AttentionList = { items: AttentionItem[] };

// Exact strings (crates/web/src/{artifact_panel,artifact_forms,handoff_area}.rs and crates/wire/src/delivery.rs; the other epic-7 specs assert the same sentences).
const premisesPart = "Premises and evidence";
const conditionsPart = "Conditions and uncertainty";
const unconfirmedPart = "Unconfirmed";
const draftLabel = "Draft — not official content";
const invariantRevised = "Invariant 1 was revised: version 1 → 2.";
const statesNotice = "Each item keeps its recorded state. Conditional assumptions, if premises and uncertainty are not facts; drafts are not official content; team agreement is not client acceptance.";
const redeliveryNotice = (n: number) => `Re-delivery of Export ${n} to the same external target. Choose and confirm every item again; nothing carries over from the earlier confirmation.`;
const needOfficial = "Not included: also select and confirm the official record it is based on.";
const needConcepts = "Not included: also select and confirm both related concepts.";
const notAllIncluded = "Not exported: some chosen items can no longer be included. Preview again to see why.";
// The server's refusal of a selection that names an item the member cannot hand off (a server sentence, kept as the wire says it).
const selectionChanged = "The selection changed. Reload the handoff and choose again.";
const privateReason = (title: string) => `Not included: ${title} is not shared with every member so it is never shared externally.`;
const deliveredLine = (date: string, by: string, n: number) => `Delivered on ${date} (recorded by ${by} as delivery ${n}).`;
const invariant = (tag: string, text: string) => ({ statement: `${text} rollback path ${tag}`, source: `Safety review ${tag}`, applicability: `Every pilot run ${tag}` });

const secondPage = (page: Page) => page.context().newPage();
const strip = <T extends { read_at_micros: number }>(value: T): T => ({ ...value, read_at_micros: 0 });
const draftOf = (read: ArtifactsRead, kind: string, version: number): Draft => {
  const found = read.drafts.find(draft => draft.kind === kind && draft.version === version);
  expect(found, `${kind} draft v${version}`).toBeDefined();
  return found!;
};
/** The attention items of this entry's two families: a draft to review (links S-10) and an export's delivery (links the handoff record). */
const draftItems = (list: AttentionList) => list.items.filter(item => item.links.some(link => link.screen === "artifacts"));
const deliveryItems = (list: AttentionList) => list.items.filter(item => item.links.some(link => link.screen === "handoff"));
/** The six blocks of a record that the first delivery fixed (title, target, purpose, items, SHA-256, status): what a later change or a re-delivery must leave byte-identical. */
async function core(page: Page, n: number): Promise<string[]> {
  return Promise.all((["title", "target", "purpose", "items", "sha256", "status"] as const).map(async name => (await handoffRecordPart(page, n, name).textContent()) ?? ""));
}
const bundleOf = (preview: { bundle_json: string | null }): Bundle => JSON.parse(preview.bundle_json!) as Bundle;
/** Whether any string value of the JSON `text` (decoded, so multi-line values count) contains `secret`. */
const jsonHas = (text: string, secret: string) => containsJsonString(JSON.parse(text), secret);
const link = (label: string, anchor: string, screen: AttentionLink["screen"]): AttentionLink => ({ label, anchor, screen });
/** The handoff section's markup without the topic id (the back link) and the run's unique marker carries no UUID. */
async function noUuidIn(page: Page, allowed: string[]) {
  let html = await handoffPanel(page).innerHTML();
  for (const id of allowed) html = html.split(id).join("");
  expect(html).not.toMatch(uuid);
}
/** The rows of the comparison block of export `n`, in the read's order and wording. */
async function expectRows(page: Page, n: number, changes: Change[]) {
  const rows = handoffChanges(page, n);
  await expect(rows).toHaveCount(changes.length, live);
  const texts = await rows.allTextContents();
  expect(texts.map(text => text.replace(/ Affected part: .*$/, ""))).toEqual(changes.map(change => change.text));
  expect(texts.map(text => /Affected part: (.*)$/.exec(text)?.[1])).toEqual(changes.map(change => change.part));
}
/** Chooses, previews and exports what `choice` names as one member; returns the parsed preview and the receipt. */
async function exportChoice(page: Page, choice: Parameters<typeof choose>[1]) {
  await choose(page, choice);
  const preview = await previewedHandoff<Preview, PreviewRequest>(page);
  expect(preview.value, JSON.stringify(preview.value.excluded)).toMatchObject({ exportable: true, excluded: [] });
  const exported = await exportedHandoff(page);
  expect(exported.receipt).toMatchObject({ bundle_sha256: preview.value.bundle_sha256, bundle_json: preview.value.bundle_json });
  return { preview: preview.value, receipt: exported.receipt };
}
/**
 * Runs `check` on each of the open topic's areas that hold what the single topic page used to show at once (its executions are the impact
 * area's now); ends on the decision area.
 */
async function onEveryArea(page: Page, check: () => Promise<void>) {
  for (const area of ["overview", "evidence", "understanding", "impact", "decision"] as const) {
    await goToArea(page, area);
    await check();
  }
}

test("the official content becomes selected drafts, a client acceptance apart from team agreement, an invariant change updates only the affected parts and a marked version, and concepts, a delivered bundle, a later meaning correction and a separate re-delivery keep every version apart", async ({ browser }) => {
  test.setTimeout(600_000);
  const tag = randomUUID().slice(0, 8);
  const wording = `Officialize a bounded pilot ${tag}\nOnly reversible steps ${tag}`;
  const uncertainty = `Pilot duration under review ${tag}\nThe team folder audit is not done ${tag}`;
  let proposed = "";
  const { fixture, claims, agreed } = await officializedWithPremise(browser, "epic-kf-main", (directory, topic) => {
    proposed = workbench(directory, topic, OWNER, { ProposeInvariant: invariant(tag, "Keep a") }).target_id;
  }, { wording, uncertainty });
  const { topic, unique } = fixture;
  const [owner, observer, consultant] = fixture.pages;
  const [ow, rw, cw] = await Promise.all([secondPage(owner), secondPage(observer), secondPage(consultant)]);
  const today = utcDay(0);
  const seen: unknown[] = [];
  const seenText: string[] = [];
  const frames: ProbeEvent[] = [];
  const secondAnswer = `Observer understands the revised rollback path ${tag}`;
  const secondCheck = `Observer rechecked the rollback path ${tag}`;
  const secondReason = `Observer agrees again after the revision ${tag}`;
  try {
    // Positive fences for the observer's first-round private values: they are on the observer's own S-02 now, before anything below is scanned for them.
    await goToArea(observer, "understanding");
    await expect(understanding(observer)).toContainText(agreed.observerAnswer);
    await expect(understanding(observer)).toContainText(agreed.observerCheckReason);
    await goToArea(observer, "decision");
    await expect(decisionPanel(observer)).toContainText(agreed.observerReason);
    const first = {} as { prd: Draft; ux: Draft; read: ArtifactsRead };
    await test.step("1: only the selected drafts are generated, with the official conditions and uncertainty, and nothing decides", async () => {
      const decisionBefore = await decisionText(owner, topic);
      const lineBefore = await topicLine(owner).innerText();
      await openWorkbench(ow, topic);
      const opened = await openArtifacts<ArtifactsRead>(ow, topic, () => workspaceNav(ow).getByRole("link", { name: "Artifacts", exact: true }).click());
      await expect(ow).toHaveURL(new RegExp(`/topics/${topic}/artifacts$`));
      await openArtifacts<ArtifactsRead>(rw, topic);
      await openArtifacts<ArtifactsRead>(cw, topic);
      expect(opened.value.drafts).toEqual([]);
      for (const [kind, count] of [["prd", 1], ["ux", 2]] as const) {
        const members = [rw, cw].map(page => artifactsRead<ArtifactsRead>(page, value => value.drafts.length === count));
        const generated = await generateKind(ow, kind);
        expect(generated.response.ok(), await generated.response.text()).toBe(true);
        const reads = await Promise.all(members);
        // The next generation declares the versions of the read the form shows.
        const mine = await reloadArtifacts<ArtifactsRead>(ow);
        for (const read of reads) expect(strip(read.value)).toEqual(strip(mine));
        first.read = mine;
      }
      first.prd = draftOf(first.read, "PRD", 1);
      first.ux = draftOf(first.read, "UX", 1);
      expect(first.read.drafts.map(draft => [draft.kind, draft.version]).sort()).toEqual([["PRD", 1], ["UX", 1]]);
      expect(first.read.topic_version).toBe(opened.value.topic_version);
      expect(first.read.official_stream_version).toBe(opened.value.official_stream_version);
      for (const draft of [first.prd, first.ux]) {
        expect(draft).toMatchObject({ standing: "current", status: "draft", superseded: false });
        expect(draft.sections.map(section => section.heading)).toEqual(draftSectionHeadings);
        // The official conditions and every line of the multi-line uncertainty are in the draft as written; nothing is a fact.
        for (const line of [agreed.conditions, ...uncertainty.split("\n")]) expect(draft.body, line).toContain(line);
        expect(draft.body).not.toContain("Verified fact");
      }
      expect(first.prd.body).toContain(claims.text.p);
      expect(first.prd.body).toContain("Conditional assumption");
      expect(first.prd.body).toContain("Invariant 1 (version 1)");
      for (const page of [ow, rw, cw]) {
        for (const kind of ["prd", "ux"] as const) {
          await expect(artifactDraftOf(page, kind, 1).locator('[data-record-kind="draft_label"]')).toHaveText(draftLabel, live);
          await expect(artifactBadgesOf(page, kind, 1)).toHaveText([artifactStatus.draft]);
        }
        for (const kind of ["architecture", "epic", "story"] as const) await expect(artifactDraftOf(page, kind, 1)).toHaveCount(0);
      }
      seen.push(first.read);
      // Generating changed no decision: the S-08 text, the header line and the topic version are as they were.
      expect(await decisionText(owner, topic)).toBe(decisionBefore);
      await expect(topicLine(owner)).toHaveText(lineBefore);
    });

    await test.step("2: a client's explicit acceptance of the relayed result is its own record, apart from the team's agreement and from the drafts", async () => {
      await openOfficialView<unknown>(owner);
      await expect(officialReview(owner)).toHaveAttribute("data-client-review", "not_relayed");
      await openClientRelay(cw, topic);
      await openResultPreview(cw);
      await recordResultRelay(cw, { channel: "email", date: today });
      await recordClientReview(cw, 1, { outcome: "accepted", quote: `We accept this result ${tag}`, speaker: `Ms. Han, client PM ${tag}`, channel: "meeting", date: today });
      const accepted = reviewLine("accepted", 1, 1, 1, today);
      await expect(reviewStatus(cw)).toHaveText(accepted);
      await expect(officialReview(owner)).toHaveText(accepted, cliLive);
      await expect(officialReview(owner)).toHaveAttribute("data-client-review", "accepted");
      // The team's own lines are other elements and still say what the team did; the acceptance changed no official content and no draft.
      await expect(owner.locator("#decision-official-status")).toContainText("Official version 1 records decision wording v1");
      await expect(officialContent(owner).locator("#official-current-heading")).toHaveText("Official version 1 (current)");
      expect(await decisionPanel(owner).innerText()).not.toContain(accepted);
      expect(strip(await reloadArtifacts<ArtifactsRead>(ow))).toEqual(strip(first.read));
    });

    const reached = {} as { row: number };
    await test.step("3: revising an invariant both drafts listed marks only their part, opens a reconsideration and reaches the related members' attention", async () => {
      await openArtifacts<ArtifactsRead>(cw, topic);
      await openTopicAttention<AttentionList>(owner, topic);
      await noSurfaceCodes(owner);
      await openTopicAttention<AttentionList>(observer, topic);
      await noSurfaceCodes(observer);
      const impacted = (value: ArtifactsRead) => value.drafts.length === 2 && value.drafts.every(draft => draft.impacts?.length === 1);
      const drafts = [ow, cw].map(page => artifactsRead<ArtifactsRead>(page, impacted));
      const attention = [owner, observer].map(page => attentionRead<AttentionList>(page, topic, list => draftItems(list).length === 2));
      await goToArea(observer, "evidence");
      const revise = await form(observer.locator(`#${recordAnchor("invariant", proposed)}`), "Revise invariant");
      await revise.getByLabel("Statement", { exact: true }).fill(`Keep a tested rollback path ${tag}`);
      await revise.getByLabel("Source", { exact: true }).fill(`Safety review v2 ${tag}`);
      await revise.getByLabel("Change reason", { exact: true }).fill(`Tests were added ${tag}`);
      await commit(observer, revise, "Revise invariant");
      const [ownerDrafts, consultantDrafts] = await Promise.all(drafts);
      expect(strip(consultantDrafts.value)).toEqual(strip(ownerDrafts.value));
      seen.push(ownerDrafts.value);
      seenText.push(ownerDrafts.text);
      for (const [kind, before] of [["PRD", first.prd], ["UX", first.ux]] as const) {
        const draft = draftOf(ownerDrafts.value, kind, 1);
        expect(draft.standing).toBe("review_needed");
        expect(draft.impacts).toHaveLength(1);
        expect(draft.impacts![0]).toMatchObject({ kind, draft_version: 1, part: premisesPart, cause: invariantRevised, reconsideration: { number: 1, status: "open" } });
        // Nothing was generated again: the draft's text and sections are exactly what step 1 read.
        expect([draft.body, draft.sections]).toEqual([before.body, before.sections]);
        reached.row = draft.impacts![0].change_topic_version!;
        for (const page of [ow, cw]) {
          const kindDraft = artifactDraftOf(page, kind.toLowerCase() as "prd" | "ux", 1);
          await expect(kindDraft.locator('[data-record-kind="impact_part"]')).toHaveText(`Affected part: ${premisesPart}`, live);
          await expect(kindDraft.locator('[data-record-kind="impact_cause"]')).toHaveText(`Cause: ${invariantRevised}`);
        }
      }
      // The observer's attention read after the revision is the overview's; both related members then read the reopened decision.
      await goToArea(observer, "overview");
      const [ownerList, observerList] = await Promise.all(attention);
      for (const page of [owner, observer]) {
        await goToArea(page, "decision");
        await expect(reconsiderationPanel(page).locator("#decision-reconsideration-heading")).toHaveText(openHeading(1, 1), live);
      }
      // S-09 names both drafts under the one recorded change.
      const review = await openImpactReview<ImpactReviewRead>(ow, topic, () => artifactImpacts(ow, 1).first().getByRole("link", { name: openChange, exact: true }).click());
      expect(review.value.changes.find(change => change.topic_version === reached.row)!.generated_drafts!.map(impact => impact.kind).sort()).toEqual(["PRD", "UX"]);
      await expect(generatedDrafts(ow, reached.row)).toHaveCount(2);
      await expect(impactChange(ow, reached.row)).toBeVisible();
      for (const label of ["PRD draft v1", "UX draft v1"]) await expect(generatedDrafts(ow, reached.row).filter({ hasText: label })).toHaveCount(1);
      // Back to the artifact drafts by the impact row's link: a router move inside the frame (the artifacts read runs since step 1's visit), which
      // scrolls the draft into view.
      await generatedDrafts(ow, reached.row).first().getByRole("link", { name: openDraft, exact: true }).click();
      await expect(ow).toHaveURL(new RegExp(`/topics/${topic}/artifacts#artifact-draft-1$`));
      await readyArtifacts(ow);
      await expect(artifactDraft(ow, 1)).toBeInViewport();
      // Attention: the two related members each read one item per draft; the member the topic does not relate reads none (the S-10 standing is the fence).
      for (const { list } of [ownerList, observerList]) {
        expect(draftItems(list)).toHaveLength(2);
        for (const [kind, anchor] of [["PRD", "artifact-draft-1"], ["UX", "artifact-draft-ux-1"]] as const) {
          const items = draftItems(list).filter(item => item.reason === draftReviewReason(kind, 1, premisesPart));
          expect(items, kind).toHaveLength(1);
          expect(items[0]).toMatchObject({
            impact: draftReviewImpact(kind), action: draftReviewAction,
            links: [link("Open the draft", anchor, "artifacts"), link("Review the impact", `impact-change-v${reached.row}`, "impact")],
          });
        }
      }
      await expect(artifactDraft(cw, 1)).toContainText("Review needed", live);
      expect(draftItems(await openTopicAttention<AttentionList>(consultant, topic))).toEqual([]);
      await noSurfaceCodes(consultant);
    });

    const pending = {} as { parts: string[] };
    await test.step("4: the related members agree again and the reconsideration closes with official version 2", async () => {
      for (const page of [owner, observer]) await openWorkbench(page, topic);
      await goToArea(consultant, "decision");
      for (const [index, page] of [owner, observer].entries()) {
        await expect(reconsiderationPanel(page).locator("#decision-reconsideration-heading")).toHaveText(openHeading(1, 1), live);
        const decided = await shownTopicVersion(decisionPanel(page));
        await goToArea(page, "understanding");
        await expect.poll(() => topicVersion(page)).toBe(decided);
        const who = index === 0 ? "Owner" : "Observer";
        await checkUnderstanding(page, agreed.question, index === 0 ? `Owner understands the revised rollback path ${tag}` : secondAnswer, index === 0 ? `Owner rechecked the rollback path ${tag}` : secondCheck);
        await goToArea(page, "decision");
        await stateDecision(page, "Agree", index === 0 ? "RelatedMembers" : "Holder", index === 0 ? `${who} agrees again after the revision ${tag}` : secondReason);
      }
      await officializeFrom(observer, 2);
      for (const page of [owner, observer, consultant]) {
        await expect(page.locator("#decision-reconsideration-closed")).toHaveText(closedByOfficial(1, 2), live);
        await expect(page.locator("#decision-official-status")).toContainText("Official version 2 records decision wording v1", live);
      }
      // The PRD draft now asks for exactly the parts the changes reached; the template-only part is never asked, and the scope is determined.
      const read = (await openArtifacts<ArtifactsRead>(ow, topic)).value;
      const prd = draftOf(read, "PRD", 1);
      pending.parts = prd.pending!.parts.map(part => part.heading);
      expect(prd.pending!.undetermined).toBe(false);
      expect(pending.parts).toContain(premisesPart);
      expect(pending.parts).not.toContain(unconfirmedPart);
    });

    const updated = {} as { read: ArtifactsRead; prd: Draft };
    await test.step("5: only the affected parts of the PRD are rendered again, a related member marks the reviewed version, and the UX draft keeps asking for review", async () => {
      await openTopicAttention<AttentionList>(owner, topic);
      await noSurfaceCodes(owner);
      await openTopicAttention<AttentionList>(observer, topic);
      await noSurfaceCodes(observer);
      const attention = [owner, observer].map(page => attentionRead<AttentionList>(page, topic, list => draftItems(list).length === 1 && draftItems(list)[0].reason.startsWith("UX draft v1")));
      const reflected = artifactsRead<ArtifactsRead>(ow, value => value.drafts.some(draft => draft.kind === "PRD" && draft.version === 2));
      const sent = await updatedDraft(ow, 1, "prd");
      expect(sent.response.ok(), await sent.response.text()).toBe(true);
      await expect(formOutcome(ow, "artifact-update-prd")).toHaveText("PRD draft v2 created by the update.");
      await expect(artifactDraft(ow, 2)).toBeFocused();
      updated.read = (await reflected).value;
      const base = draftOf(updated.read, "PRD", 1);
      updated.prd = draftOf(updated.read, "PRD", 2);
      expect(updated.prd).toMatchObject({ standing: "current", status: "draft", superseded: false });
      expect(updated.prd.update!.base_version).toBe(1);
      expect(updated.prd.update!.parts.filter(part => part.regenerated).map(part => part.heading)).toEqual(pending.parts);
      const [before, after] = [partsOf(base.body!), partsOf(updated.prd.body!)];
      expect(after.preamble).toBe(before.preamble);
      for (const [index, heading] of draftSectionHeadings.entries()) {
        if (!pending.parts.includes(heading)) expect(after.parts[index], heading).toBe(before.parts[index]);
      }
      // Symmetric to step 1: the part the revision reached now shows the revised invariant (version 2 and its text) and differs from version 1's part.
      const premisesIndex = draftSectionHeadings.indexOf(premisesPart);
      expect(before.parts[premisesIndex]).toContain("Invariant 1 (version 1)");
      expect(after.parts[premisesIndex]).toContain("Invariant 1 (version 2)");
      expect(after.parts[premisesIndex]).toContain(`Keep a tested rollback path ${tag}`);
      expect(after.parts[premisesIndex]).not.toBe(before.parts[premisesIndex]);
      expect(base.superseded).toBe(true);
      const ux = draftOf(updated.read, "UX", 1);
      expect(ux).toMatchObject({ standing: "review_needed", superseded: false });
      expect([ux.body, ux.sections]).toEqual([first.ux.body, first.ux.sections]);
      await expect(artifactBadgesOf(ow, "ux", 1)).toHaveText(artifactBadgeTexts(ux), live);
      await expect(artifactBadgesOf(ow, "prd", 1)).toHaveText(artifactBadgeTexts(base));
      await expect(artifactBadgesOf(ow, "ux", 1).filter({ hasText: artifactStatus.reviewNeeded })).toHaveCount(1);
      const [ownerList, observerList] = await Promise.all(attention);
      for (const { list } of [ownerList, observerList]) expect(draftItems(list).map(item => item.reason)).toEqual([draftReviewReason("UX", 1, premisesPart)]);

      // The official mark is a member's label: it records no decision, agreement or verification.
      const decisionBefore = await decisionText(owner, topic);
      const lineBefore = await topicLine(owner).innerText();
      const officialBefore = (await openOfficialView<{ current: unknown }>(owner)).value.current;
      const rRead = (await openArtifacts<ArtifactsRead>(rw, topic)).value;
      await probe(cw);
      const marked = artifactsRead<ArtifactsRead>(cw, value => draftOf(value, "PRD", 2).status === "official_marked");
      const marking = await markedDraft(rw, 2);
      expect(marking.response.ok(), await marking.response.text()).toBe(true);
      await expect(formOutcome(rw, "artifact-mark-prd")).toHaveText("PRD draft v2 marked as an official artifact.");
      await expect(artifactDraft(rw, 2)).toBeFocused();
      const markedRead = draftOf((await marked).value, "PRD", 2);
      expect(markedRead).toMatchObject({ status: "official_marked", standing: "current", mark: { marked_by: OBSERVER, marked_topic_version: rRead.topic_version } });
      expect(markedRead.body).toBe(updated.prd.body);
      for (const page of [rw, cw]) {
        await expect(artifactBadgesOf(page, "prd", 2)).toHaveText([artifactStatus.marked], live);
        await expect(artifactDraftOf(page, "prd", 2).locator("#artifact-draft-2-mark")).toHaveText(markFact(OBSERVER, rRead.topic_version));
        await expect(artifactDraftOf(page, "prd", 2).locator('[data-record-kind="mark_boundary"]')).toHaveText(markBoundary);
      }
      await expect.poll(() => kinds(cw), live).toContain("artifact");
      expect(await decisionText(owner, topic)).toBe(decisionBefore);
      await expect(topicLine(owner)).toHaveText(lineBefore);
      await expect(decisionPanel(owner)).not.toContainText("Verified fact");
      expect((await openOfficialView<{ current: unknown }>(owner)).value.current).toEqual(officialBefore);
      updated.read = (await reloadArtifacts<ArtifactsRead>(ow));
      updated.prd = draftOf(updated.read, "PRD", 2);
      seen.push(updated.read);
    });

    const pilot = `Pilot ${tag}`;
    const team = `Team ${tag}`;
    const meaningA = `A pilot is a bounded trial with every team ${tag}`;
    const meaningB = `A pilot is the first month of the new onboarding ${tag}`;
    const teamMeaning = `A team is the people who share one folder ${tag}`;
    const relationCondition = `Only while the pilot folder is shared ${tag}`;
    let teamEnd = 0;
    await test.step("6: the same term keeps two authors' meanings apart, with a conditional relation and links to the premise and the official record", async () => {
      await openConcepts(ow, topic);
      await openConcepts(rw, topic);
      const observerSees = conceptsRead(rw, value => value.concepts.length === 1);
      await createConcept(ow, { term: pilot, text: meaningA, sources: [conceptMaterialChoice(claims.text.material)] });
      await observerSees;
      await reloadConcepts(rw);
      await addMeaning(rw, 1, { text: meaningB });
      await createConcept(ow, { term: team, text: teamMeaning });
      const forObserver = await reloadConcepts(rw);
      teamEnd = forObserver.concepts.find(concept => concept.term === team)!.meanings[0].meaning;
      await recordRelation(rw, { from: endKey(1, 1, 1), relationType: "depends_on", to: endKey(2, teamEnd, 1), condition: relationCondition });
      const linking = await reloadConcepts(ow);
      await recordLink(ow, { meaning: endKey(1, 1, 1), target: targetCandidate(linking, "claim", claims.text.p).key });
      await recordLink(ow, { meaning: endKey(1, 1, 1), target: targetCandidate(linking, "official").key });
      const read = await reloadConcepts(ow);
      seen.push(read);
      expect(read.concepts.map(concept => concept.term)).toEqual([pilot, team]);
      const [pilotConcept] = read.concepts;
      expect(pilotConcept.meanings.map(meaning => [meaning.current.recorded_by, meaning.current.version, meaning.current.text])).toEqual([[OWNER, 1, meaningA], [OBSERVER, 1, meaningB]]);
      expect(pilotConcept.meanings[0].current.sources.map(source => source.title)).toEqual([claims.text.material]);
      expect(pilotConcept.meanings[1].current.sources).toEqual([]);
      expect(read.relations).toHaveLength(1);
      expect(read.relations[0].current).toMatchObject({ relation_type: "depends_on", condition: relationCondition, recorded_by: OBSERVER });
      expect(read.links).toHaveLength(2);
      expect(withoutConceptsReadTime(await reloadConcepts(rw))).toEqual(withoutConceptsReadTime(read));
      for (const page of [ow, rw]) {
        await expect(conceptsPanel(page)).toContainText(conceptsDescription);
        await expect(relationsNoteLine(page)).toHaveText(relationsNote);
        await expect(relationsPanel(page)).toContainText(relationCondition);
      }
    });

    const bundle1 = {} as { preview: Preview; receipt: { export: number; bundle_sha256: string; bundle_json: string | null }; candidates: Candidates; bundle: Bundle; items: string[] };
    const all = ["official-2", "prd-2", "concept-1", "concept-2", "relation-1"];
    const target = `Implementation agent ${tag}`;
    const purpose = `Plan the pilot rollout ${tag}`;
    await test.step("7–8: a consultant previews and exports the official record, the marked PRD, the concepts and the relation; the other members read the record live", async () => {
      // The consultant reaches the handoff screen from the artifact panel's summary: a router move inside the frame, whose handoff read the
      // frame started on the artifacts area's first visit, so the header's Read again names the read shown.
      await openArtifacts<ArtifactsRead>(cw, topic);
      const prepare = artifactSummary(cw).getByRole("link", { name: linkName, exact: true });
      await expect(prepare).toHaveAttribute("href", `/topics/${topic}/handoff`);
      await prepare.click();
      await expect(cw).toHaveURL(new RegExp(`/topics/${topic}/handoff$`));
      await readyHandoff(cw);
      await expect(mainContent(cw)).toBeFocused();
      await expect(workspaceNav(cw).getByRole("link", { name: "Artifacts", exact: true })).toHaveAttribute("aria-current", "page");
      const consultantRead = await readAgainApplied<Candidates>(cw, handoffPanel(cw), "read_handoff_candidates_reflected");
      const ownerRead = await openHandoff<Candidates>(ow, topic);
      const observerRead = await openHandoff<Candidates>(rw, topic);
      expect(strip(ownerRead.value)).toEqual(strip(consultantRead.value));
      expect(strip(observerRead.value)).toEqual(strip(consultantRead.value));
      expect(consultantRead.value.items.map(candidate => candidate.title).sort()).toEqual([
        "Official record v2", "PRD draft v2", "UX draft v1", `Concept 1: ${pilot}`, `Concept 2: ${team}`, `Relation 1: Concept 1 meaning 1 depends on Concept 2 meaning ${teamEnd}`,
      ].sort());
      bundle1.candidates = consultantRead.value;
      seen.push(consultantRead.value);
      seenText.push(consultantRead.text);
      await probe(ow);
      // The exporter's attention list is read only on the overview: the consultant's first tab (on the decision area since step 4) moves there before the export.
      await openTopicAttention<AttentionList>(consultant, topic);
      await noSurfaceCodes(consultant);
      const pendingItem = attentionRead<AttentionList>(consultant, topic, list => deliveryItems(list).length === 1);
      const recorded = handoffRead<Candidates>(ow, value => value.records_total === 1);
      await expect(selectBox(cw, "ux-1")).toHaveCount(1);
      await expect(selectBox(cw, "ux-1")).not.toBeChecked();
      const exported = await exportChoice(cw, { target, purpose, select: all, confirm: all });
      bundle1.preview = exported.preview;
      bundle1.receipt = exported.receipt;
      bundle1.bundle = bundleOf(exported.preview);
      expect(exported.receipt.export).toBe(1);
      expect(exported.preview.included.map(row => row.title)).toEqual(["Official record v2", "PRD draft v2", `Concept 1: ${pilot}`, `Concept 2: ${team}`, `Relation 1: Concept 1 meaning 1 depends on Concept 2 meaning ${teamEnd}`]);
      // The bundle: purpose, topic, context version, allowed scope, official state, conditions, uncertainty, the agreement and the client's review apart.
      const bundle = bundle1.bundle;
      expect(bundle.handoff).toEqual({ target, purpose });
      expect(bundle.states_notice).toBe(statesNotice);
      expect(bundle.topic.context_version).toBe(consultantRead.value.topic_version);
      expect(bundle.allowed_scope).toMatchObject({ included: ["official-record-v2", "prd-draft-v2", "concept-1", "concept-2", "relation-1"], grants_write: false, grants_execution: false, recallable: false });
      const official = updated.read.official!;
      expect(bundle.official_record).toMatchObject({ official_version: 2, wording: official.wording, conditions: official.conditions, uncertainty: official.uncertainty });
      expect(containsJsonString(bundle.official_record, uncertainty)).toBe(true);
      expect(containsJsonString(bundle.official_record, wording)).toBe(true);
      expect(bundle.official_record!.agreement).toMatchObject({ state: "current", agreed_members: 2 });
      // The acceptance is the client's, of the past official version 1; the team's agreement is of version 2.
      expect(bundle.official_record!.client_review).toEqual({ state: "accepted", official_version: 1 });
      expect(bundle.official_record!.invariants).toEqual([{ number: 1, version: 2, statement: `Keep a tested rollback path ${tag}` }]);
      const premise = (text: string) => bundle.official_record!.premises.find(entry => entry.text === text);
      expect(premise(claims.text.p)).toMatchObject({ state: "conditional_assumption", condition: claims.text.pCondition });
      expect(premise(claims.text.q)).toMatchObject({ state: "conditional_assumption", condition: claims.text.qCondition });
      expect(bundle.official_record!.premises.map(entry => entry.state)).not.toContain("verified_fact");
      expect(bundle.official_record!.open_points.find(point => point.text === claims.text.u)).toMatchObject({ kind: "conditional_claim", state: "conditional_assumption" });
      expect(bundle.artifacts).toHaveLength(1);
      expect(bundle.artifacts[0]).toMatchObject({ kind: "prd", version: 2, marking: "official_marked", body: updated.prd.body });
      expect(bundle.concepts.map(concept => [concept.concept, concept.term, concept.meanings.map(meaning => meaning.text)])).toEqual([[1, pilot, [meaningA, meaningB]], [2, team, [teamMeaning]]]);
      expect(bundle.relations).toHaveLength(1);
      expect(bundle.relations[0]).toMatchObject({ kind: "depends_on", condition: relationCondition });
      expect(containsJsonString(bundle, "tracer_")).toBe(false);
      onlyIds(exported.preview.bundle_json!, unique, []);
      seenText.push(exported.preview.bundle_json!);

      // Exporting records a row for everyone; nothing is delivered yet and the topic did not move.
      const row = (await recorded).value;
      expect(row.records[0]).toMatchObject({ export: 1, bundle_sha256: exported.receipt.bundle_sha256, delivery: null, target, purpose });
      expect(row.topic_version).toBe(consultantRead.value.topic_version);
      for (const page of [ow, rw, cw]) await expect(handoffRecordPart(page, 1, "status")).toHaveText(notRecorded, live);
      await expectTopicVersionOf(handoffPanel(rw), handoffPanel(ow));
      await expect.poll(() => notified(ow, topic, "delivery"), live).toBe(1);
      // Only the exporter is told that the delivery is not recorded.
      const pendingList = (await pendingItem).list;
      expect(deliveryItems(pendingList)).toHaveLength(1);
      expect(deliveryItems(pendingList)[0]).toMatchObject({ reason: pendingReason(1, row.records[0].context_version), impact: pendingImpact, action: pendingAction });
      for (const secret of [target, purpose, claims.text.material]) expect(containsJsonString(pendingList, secret)).toBe(false);
      expect(deliveryItems(await openTopicAttention<AttentionList>(owner, topic))).toEqual([]);
      await noSurfaceCodes(owner);
    });

    const core1 = {} as { rows: string[] };
    await test.step("9: the exporter states the delivery for the recipient: every member reads it, and the delivered version has no change yet", async () => {
      await openTopicAttention<AttentionList>(consultant, topic);
      await noSurfaceCodes(consultant);
      const cleared = attentionRead<AttentionList>(consultant, topic, list => deliveryItems(list).length === 0);
      await stateDelivery(cw, 1, today);
      for (const page of [ow, rw, cw]) {
        await expect(handoffRecordPart(page, 1, "status")).toHaveText(deliveredLine(today, CONSULTANT, 1), live);
        await expect(handoffCompare(page, 1).getByRole("heading", { name: compareHeading, exact: true })).toBeVisible();
        await expect(handoffCompare(page, 1).locator("p#handoff-record-1-compare-none")).toHaveText(noChange);
        await expect(handoffCompare(page, 1).locator("p.handoff-no-recall")).toHaveText(noRecall);
      }
      await cleared;
      core1.rows = await core(cw, 1);
      for (const page of [ow, rw]) expect(await core(page, 1)).toEqual(core1.rows);
      await expect.poll(() => notified(ow, topic, "delivery"), live).toBe(2);
    });

    const changed = {} as { read: Candidates; labels: string };
    await test.step("10: another member's meaning correction after delivery shows as a change to the delivered version, exports and delivers nothing", async () => {
      await openTopicAttention<AttentionList>(owner, topic);
      await noSurfaceCodes(owner);
      await openTopicAttention<AttentionList>(consultant, topic);
      await noSurfaceCodes(consultant);
      await openConcepts(observer, topic);
      const comparisons = [ow, rw, cw].map(page => handoffRead<Candidates>(page, value => (value.records[0]?.comparison?.changes.length ?? 0) > 0));
      const delivered = (value: AttentionList) => deliveryItems(value).length === 1 && deliveryItems(value)[0].reason.startsWith("Export 1, delivered on ");
      const attention = [owner, consultant].map(page => attentionRead<AttentionList>(page, topic, delivered));
      await correctMeaning(observer, 1, { text: `${meaningA} and its exit rule`, reason: `The pilot also states its exit rule ${tag}` }, reachedResult);
      const reads = await Promise.all(comparisons);
      changed.read = reads[0].value;
      seen.push(changed.read);
      const rows = changed.read.records[0].comparison!.changes;
      // The exact rows, in the fixed order of the comparison (as handoff-redelivery.spec.ts pins its own): the reopened record, the PRD draft once per part the correction reached, the corrected meaning.
      const cause = "PRD draft v2 needs review: Concept 1, meaning 1 corrected (v1 → v2).";
      expect(rows.map(row => [row.item_title, row.text, row.part])).toEqual([
        ["Official record v2", "Official record v2 is under reconsideration.", undefined],
        ["PRD draft v2", cause, conditionsPart],
        ["PRD draft v2", cause, premisesPart],
        ["PRD draft v2", cause, dissentPart],
        ["PRD draft v2", cause, "undetermined"],
        ["Concept 1 (2 meanings)", "Concept 1 meaning 1 was corrected from v1 to v2.", undefined],
      ]);
      expect(changed.read.records_total).toBe(1);
      expect(changed.read.records[0]).toMatchObject({ export: 1, bundle_sha256: bundle1.receipt.bundle_sha256, delivery: { delivery: 1, confirmed_by: CONSULTANT } });
      expect(changed.read.records[0].redelivers).toBeUndefined();
      expect(changed.read.records[0].redelivered_as).toBeUndefined();
      for (const read of reads) expect(read.value.records[0].comparison).toEqual(changed.read.records[0].comparison);
      for (const page of [ow, rw, cw]) {
        await expect(handoffCompare(page, 1).locator("p#handoff-record-1-compare-changed")).toHaveText(changedHead, live);
        await expect(handoffCompare(page, 1).locator("p#handoff-record-1-compare-none")).toHaveCount(0);
        await expect(handoffCompare(page, 1).locator("p.handoff-no-recall")).toHaveText(noRecall);
        await expectRows(page, 1, rows);
        // The delivered version itself is untouched: the recipient still has what was exported.
        expect(await core(page, 1)).toEqual(core1.rows);
      }
      const texts = await Promise.all([ow, rw, cw].map(page => handoffCompare(page, 1).innerText()));
      expect(texts[1]).toBe(texts[0]);
      expect(texts[2]).toBe(texts[0]);
      // S-08 and S-10 say the same thing in their own words.
      const [ownerList, consultantList] = await Promise.all(attention);
      await goToArea(owner, "decision");
      await expect(reconsiderationPanel(owner).locator("#decision-reconsideration-heading")).toHaveText(openHeading(2, 2), live);
      const s10 = (await openArtifacts<ArtifactsRead>(observer, topic)).value;
      const prd2 = draftOf(s10, "PRD", 2);
      // The correction is a recorded impact on the draft (S-10 "Review needed"); the draft's own sources did not move, so its standing stays current.
      expect(prd2).toMatchObject({ status: "official_marked", standing: "current" });
      expect(prd2.impacts!.some(impact => impact.cause === "Concept 1, meaning 1 corrected (v1 → v2).")).toBe(true);
      await expect(artifactBadgesOf(observer, "prd", 2)).toHaveText(artifactBadgeTexts(prd2), live);
      expect(artifactBadgeTexts(prd2)).toContain(artifactStatus.reviewNeeded);
      // No export, no delivery and no link came of it: the stream saw the concept change and no new delivery notification.
      await expect.poll(() => kinds(ow), live).toContain("concept");
      expect(await notified(ow, topic, "delivery")).toBe(2);
      // Attention: the related member, the exporter and the confirmer read one and the same item, in the labels S-10 names.
      changed.labels = "Official record v2, PRD draft v2, Concept 1 (2 meanings)";
      const expected = deliveredChangedReason(1, today, changed.labels);
      for (const { list } of [ownerList, consultantList]) {
        expect(deliveryItems(list)).toHaveLength(1);
        expect(deliveryItems(list)[0]).toMatchObject({
          reason: expected, impact: deliveredChangedImpact, action: deliveredChangedAction, links: [{ label: "Open the delivery record", anchor: "handoff-record-1", screen: "handoff" }],
        });
        for (const secret of [target, purpose, meaningA]) expect(containsJsonString(list, secret)).toBe(false);
      }
    });

    await test.step("11: a separate re-delivery confirms every item again, leaves the review-needed draft out, links both exports and keeps the earlier record as it was", async () => {
      await openTopicAttention<AttentionList>(owner, topic);
      await noSurfaceCodes(owner);
      await prepareButton(cw, 1).click();
      await expect(handoffPanel(cw).locator("p#handoff-redelivery")).toHaveText(redeliveryNotice(1));
      const handoff = await form(handoffPanel(cw), "Choose the handoff");
      await expect(handoff.getByRole("textbox", { name: "External target", exact: true })).toHaveValue(target);
      await expect(handoff.getByRole("textbox", { name: "External target", exact: true })).toHaveJSProperty("readOnly", true);
      for (const suffix of all) {
        await expect(selectBox(cw, suffix)).toBeChecked();
        await expect(handoffPanel(cw).locator(`input#handoff-confirm-${suffix}`)).not.toBeChecked();
      }
      await expect(handoffPanel(cw).locator("ul#handoff-redelivery-missing")).toHaveCount(0);
      // Nothing carries over: previewed as it opens, every item is left out for want of the member's confirmation.
      const unconfirmed = await previewedHandoff<Preview, PreviewRequest>(cw);
      expect(unconfirmed.request.redelivers).toBe(1);
      expect(unconfirmed.value.exportable).toBe(false);
      expect(unconfirmed.value.excluded.map(row => row.reason)).toEqual([notConfirmed, needOfficial, notConfirmed, notConfirmed, needConcepts]);
      // Confirmed again: the preview is compared with Export 1 and is exportable; the corrected concept is the only item that moved.
      await choose(cw, { confirm: all });
      const second = await exportChoice(cw, {});
      expect(second.preview.redelivery!.previous_export).toBe(1);
      expect(second.preview.redelivery!.identical).toBe(false);
      expect(second.preview.redelivery!.rows.filter(row => row.startsWith("Unchanged: "))).toEqual(["Unchanged: Official record v2", "Unchanged: PRD draft v2", "Unchanged: Concept 2 (1 meanings)", "Unchanged: Relation 1 v1"]);
      expect(second.preview.redelivery!.rows.filter(row => !row.startsWith("Unchanged: "))).toHaveLength(1);
      expect(second.preview.redelivery!.rows.find(row => !row.startsWith("Unchanged: "))).toMatch(/^Delivered: Concept 1 \(\d+ meanings\) → Now: Concept 1 \(\d+ meanings\)$/);
      expect(second.receipt.export).toBe(2);
      expect(second.receipt.bundle_sha256).not.toBe(bundle1.receipt.bundle_sha256);
      const bundle2 = bundleOf(second.preview);
      expect(bundle2.allowed_scope.included).toEqual(["official-record-v2", "prd-draft-v2", "concept-1", "concept-2", "relation-1"]);
      expect(bundle2.artifacts).toHaveLength(1);
      expect(bundle2.artifacts[0]).toMatchObject({ kind: "prd", version: 2, marking: "official_marked", body: updated.prd.body });
      // The corrected meaning is in the new bundle; the state is the recorded one, and the client's review is neither carried nor promoted.
      expect(bundle2.concepts[0].meanings.map(meaning => [meaning.meaning, meaning.version])).toEqual([[1, 2], [2, 1]]);
      expect(bundle2.official_record!.agreement.state).toBe("under_reconsideration");
      expect(bundle2.official_record!.client_review).toEqual(bundle1.bundle.official_record!.client_review);
      seenText.push(second.preview.bundle_json!);
      // Both members read the link live; the earlier record is as it was, and it is not the head to re-deliver while Export 2 is not delivered.
      for (const page of [ow, rw, cw]) {
        await expect(handoffRecord(page, 2).locator("p.handoff-chain")).toHaveText("Re-delivers Export 1.", live);
        await expect(handoffRecord(page, 1).locator("p.handoff-chain")).toHaveText("A re-delivery was exported as Export 2; its delivery is not recorded yet.", live);
        expect(await core(page, 1)).toEqual(core1.rows);
      }
      const stated = [owner, consultant].map(page => attentionRead<AttentionList>(page, topic, list => deliveryItems(list).length === 0));
      await stateDelivery(cw, 2, today);
      for (const page of [ow, rw, cw]) {
        await expect(handoffRecordPart(page, 2, "status")).toHaveText(deliveredLine(today, CONSULTANT, 2), live);
        await expect(handoffRecord(page, 1).locator("p.handoff-chain")).toHaveText("Re-delivered as Export 2.", live);
        await expect(handoffRecord(page, 2).locator("p.handoff-chain")).toHaveText("Re-delivers Export 1.");
        await expect(prepareButton(page, 1)).toHaveCount(0);
        await expect(prepareButton(page, 2)).toHaveCount(1);
        await expect(handoffCompare(page, 2).locator("p#handoff-record-2-compare-none")).toHaveText(noChange);
        expect(await core(page, 1)).toEqual(core1.rows);
      }
      // The re-delivery ended the earlier export's item: nobody reads a delivery item of this topic now.
      await Promise.all(stated);
      // The independent stream's frames so far (probe on the owner's handoff screen since step 8), scanned in step 12 before the next navigation resets them.
      frames.push(...(await events(ow)));
      const final = (await openHandoff<Candidates>(ow, topic)).value;
      seen.push(final);
      expect(final.records_total).toBe(2);
      expect(final.records.map(record => record.export)).toEqual([2, 1]);
      expect(final.records[0]).toMatchObject({ export: 2, redelivers: 1, delivery: { delivery: 2, confirmed_by: CONSULTANT } });
      expect(final.records[1].redelivered_as).toEqual([{ export: 2, delivered: true }]);
      expect(final.topic_version).toBe(changed.read.topic_version);
    });

    await test.step("12: neither a member's private reason nor an identifier of any member is in a bundle, a read, the event stream or another member's screen", async () => {
      await openWorkbench(observer, topic);
      // Positive fences: the latest round's values are on the member's own screen right now; the first round's were fenced on that screen before step 1.
      await expect(decisionPanel(observer)).toContainText(secondReason);
      await goToArea(observer, "understanding");
      await expect(understanding(observer)).toContainText(secondAnswer);
      await expect(understanding(observer)).toContainText(secondCheck);
      const secrets = [agreed.observerReason, agreed.observerAnswer, agreed.observerCheckReason, secondReason, secondAnswer, secondCheck];
      for (const secret of secrets) {
        expect(containsJsonString(seen, secret), secret).toBe(false);
        for (const text of seenText) expect(jsonHas(text, secret), secret).toBe(false);
        expect(containsJsonString(frames, secret), secret).toBe(false);
      }
      // The stream carried frames of this journey (positive fence), and they name no identifier but the topic.
      expect(frames.map(frame => frame.notification.kind)).toEqual(expect.arrayContaining(["delivery", "concept"]));
      onlyIds(JSON.stringify(frames), unique, [topic]);
      for (const text of seenText) onlyIds(text, unique, [topic]);
      for (const read of seen) onlyIds(JSON.stringify(read), unique, [topic]);
      for (const page of [owner, consultant]) await onEveryArea(page, () => noLeaks(page, secrets));
      for (const page of [ow, cw]) await noLeaks(page, secrets);
      for (const page of [ow, rw, cw]) await noUuidIn(page, [topic, unique]);
    });
  } finally {
    await fixture.close();
  }
});

test("several members' conflicting and conditional inputs stay conditions, uncertainty and separate meanings: no merged meaning, no agreement counted from them, only the chosen Architecture draft, and a bundle that keeps each apart", async ({ browser }) => {
  test.setTimeout(420_000);
  const tag = randomUUID().slice(0, 8);
  const uncertainty = `Pilot duration under review ${tag}\nThe team folder audit is not done ${tag}`;
  const objection = `Only one team signed up for the pilot ${tag}`;
  const ifPremise = `If the pilot folder is shared every team can read it ${tag}`;
  const ifCondition = `The folder is shared with every team ${tag}`;
  let claims!: PremiseClaims;
  const fixture = await setupDecisionTopic(browser, "epic-kf-conflict", (directory, topic, unique) => {
    claims = seedPremiseClaims(directory, topic, unique);
    // An If premise P depends on, and the consultant's open objection to the conditional claim U: input that was already there, not a journey step.
    const ifClaim = workbench(directory, topic, OWNER, { RecordClaim: { body: ifPremise, form: "Claim", state: "If premise", evidence: [], condition: ifCondition, scope: null, review_result: null } }).target_id;
    workbench(directory, topic, OWNER, { RelateClaim: { claim_id: claims.p, related_claim_id: ifClaim, kind: "Depends on" } });
    workbench(directory, topic, CONSULTANT, { RaiseObjection: { claim_id: claims.u, version: 1, cited_evidence: null, reason: objection } });
  });
  const { topic, unique } = fixture;
  const [owner, observer, consultant] = fixture.pages;
  const [ow, rw, cw] = await Promise.all([secondPage(owner), secondPage(observer), secondPage(consultant)]);
  const seen: unknown[] = [];
  const seenText: string[] = [];
  try {
    const pilot = `Pilot ${tag}`;
    const meanings = [`A pilot is a bounded trial with every team ${tag}`, `A pilot is the first month of the new onboarding ${tag}`, `A pilot is whatever the client says it is ${tag}`];
    const relationCondition = `Only while the client has not changed the scope ${tag}`;
    await test.step("1–2: three members give one term three meanings and the second disputes the first under a condition; none is merged", async () => {
      for (const page of [ow, rw, cw]) await openConcepts(page, topic);
      const observerSees = conceptsRead(rw, value => value.concepts.length === 1);
      await createConcept(ow, { term: pilot, text: meanings[0], sources: [conceptMaterialChoice(claims.text.material)] });
      await observerSees;
      await reloadConcepts(rw);
      await reloadConcepts(cw);
      await addMeaning(rw, 1, { text: meanings[1] });
      await reloadConcepts(cw);
      await addMeaning(cw, 1, { text: meanings[2] });
      const read = await reloadConcepts(rw);
      const numbers = read.concepts[0].meanings.map(meaning => meaning.meaning);
      expect(numbers).toHaveLength(3);
      await recordRelation(rw, { from: endKey(1, numbers[1], 1), relationType: "disputes", to: endKey(1, numbers[0], 1), condition: relationCondition });
      const reads = await Promise.all([ow, rw, cw].map(page => reloadConcepts(page)));
      for (const each of reads) expect(withoutConceptsReadTime(each)).toEqual(withoutConceptsReadTime(reads[0]));
      seen.push(reads[0]);
      expect(reads[0].concepts).toHaveLength(1);
      expect(reads[0].concepts[0].meanings.map(meaning => [meaning.current.recorded_by, meaning.current.version, meaning.current.text])).toEqual([[OWNER, 1, meanings[0]], [OBSERVER, 1, meanings[1]], [CONSULTANT, 1, meanings[2]]]);
      expect(reads[0].relations).toHaveLength(1);
      expect(reads[0].relations[0].current).toMatchObject({
        relation_type: "disputes", condition: relationCondition, recorded_by: OBSERVER, from: { concept: 1, meaning: numbers[1] }, to: { concept: 1, meaning: numbers[0] },
      });
      expect(reads[0].links).toEqual([]);
      for (const page of [ow, rw, cw]) {
        await expect(conceptsPanel(page)).toContainText(conceptsDescription);
        await expect(relationsPanel(page)).toContainText(relationCondition);
        await expect(relationsNoteLine(page)).toHaveText(relationsNote);
      }
    });

    const agreed = {} as { uncertainty: string; conditions: string };
    await test.step("3: only the two related members' explicit agreement is counted, and the meanings are not in the official content", async () => {
      const wording = await agreeOnWording(fixture, "Agree", { uncertainty, premise: { state: "Conditional assumption", claim: claims.text.p } });
      agreed.uncertainty = wording.uncertainty;
      agreed.conditions = wording.conditions;
      await officializeFrom(observer, 1);
      for (const page of fixture.pages) await expect(page.locator("#decision-official-status")).toContainText("Official version 1 records decision wording v1", live);
      // Agreement was the two related members'; the consultant's meaning and objection are not agreement.
      await expect(decisionPanel(owner)).toContainText("Official version 1");
      const official = await openOfficialView<unknown>(owner);
      await expect(officialContent(owner)).toContainText(claims.text.p, live);
      expect(containsJsonString(official.value, claims.text.p)).toBe(true);
      for (const meaning of meanings) expect(containsJsonString(official.value, meaning)).toBe(false);
    });

    const draft = {} as { architecture: Draft; read: ArtifactsRead };
    await test.step("4: only the Architecture draft is generated, with the conditions, the uncertainty, the conditional and if premises and the open objection", async () => {
      for (const page of [ow, rw, cw]) await openArtifacts<ArtifactsRead>(page, topic);
      const members = [rw, cw].map(page => artifactsRead<ArtifactsRead>(page, value => value.drafts.length === 1));
      const generated = await generateKind(ow, "architecture");
      expect(generated.response.ok(), await generated.response.text()).toBe(true);
      const reads = await Promise.all(members);
      draft.read = await reloadArtifacts<ArtifactsRead>(ow);
      for (const read of reads) expect(strip(read.value)).toEqual(strip(draft.read));
      seen.push(draft.read);
      expect(draft.read.drafts.map(entry => [entry.kind, entry.version])).toEqual([["Architecture", 1]]);
      draft.architecture = draftOf(draft.read, "Architecture", 1);
      expect(draft.architecture).toMatchObject({ standing: "current", status: "draft", superseded: false });
      for (const page of [ow, rw, cw]) {
        await expect(artifactDraftOf(page, "architecture", 1).locator('[data-record-kind="draft_label"]')).toHaveText(draftLabel, live);
        for (const kind of ["prd", "ux", "epic", "story"] as const) await expect(artifactDraftOf(page, kind, 1)).toHaveCount(0);
      }
      const parts = partsOf(draft.architecture.body!).parts;
      for (const line of [agreed.conditions, ...agreed.uncertainty.split("\n")]) expect(parts[draftSectionHeadings.indexOf(conditionsPart)], line).toContain(line);
      const premises = parts[draftSectionHeadings.indexOf(premisesPart)];
      for (const text of [claims.text.p, "Conditional assumption", ifPremise, "If premise"]) expect(premises, text).toContain(text);
      // The consultant's open objection is listed with the claim it names and its review state, apart from the conditional claims.
      expect(parts[draftSectionHeadings.indexOf(dissentPart)]).toContain(`- Objection [Under review] to the claim:\n  > ${claims.text.u}`);
      expect(draft.architecture.body).not.toContain("Verified fact");
      for (const meaning of meanings) expect(draft.architecture.body).not.toContain(meaning);
    });

    await test.step("5–6: the same selection previews to the same bytes for two members, with the three meanings, the dispute, the states and the objection apart", async () => {
      const reads = await Promise.all([ow, rw, cw].map(page => openHandoff<Candidates>(page, topic)));
      for (const read of reads) expect(strip(read.value)).toEqual(strip(reads[0].value));
      seen.push(reads[0].value);
      seenText.push(reads[0].text);
      expect(reads[0].value.items.map(candidate => candidate.title).sort()).toEqual(["Architecture draft v1", "Official record v1", `Concept 1: ${pilot}`, "Relation 1: Concept 1 meaning 2 disputes Concept 1 meaning 1"].sort());
      const choice = { target: `Review agent ${tag}`, purpose: `Review the pilot architecture ${tag}`, select: ["official-1", "architecture-1", "concept-1", "relation-1"], confirm: ["official-1", "architecture-1", "concept-1", "relation-1"] };
      await choose(rw, choice);
      const byObserver = await previewedHandoff<Preview, PreviewRequest>(rw);
      await choose(cw, choice);
      const byConsultant = await previewedHandoff<Preview, PreviewRequest>(cw);
      expect(byObserver.value).toMatchObject({ exportable: true, excluded: [] });
      expect([byConsultant.value.bundle_json, byConsultant.value.bundle_sha256]).toEqual([byObserver.value.bundle_json, byObserver.value.bundle_sha256]);
      const bundle = bundleOf(byObserver.value);
      expect(bundle.concepts).toHaveLength(1);
      expect(bundle.concepts[0].meanings.map(meaning => meaning.text)).toEqual(meanings);
      expect(bundle.relations).toHaveLength(1);
      expect(bundle.relations[0]).toMatchObject({ kind: "disputes", condition: relationCondition });
      const record = bundle.official_record!;
      expect(record.premises.find(entry => entry.text === claims.text.p)).toMatchObject({ state: "conditional_assumption", condition: claims.text.pCondition });
      expect(record.premises.find(entry => entry.text === ifPremise)).toMatchObject({ state: "if_premise", condition: ifCondition });
      expect(record.premises.map(entry => entry.state)).not.toContain("verified_fact");
      expect(record.open_points.find(point => point.kind === "objection")).toEqual({ kind: "objection", text: claims.text.u, state: "under_review", disputes: null });
      expect(record.open_points.filter(point => point.text === claims.text.u).map(point => point.kind).sort()).toEqual(["conditional_claim", "objection"]);
      expect(containsJsonString(record, agreed.uncertainty)).toBe(true);
      // Two related members agreed; the consultant's meaning and objection are no agreement, and no client has responded.
      expect(record.agreement).toMatchObject({ state: "current", agreed_members: 2 });
      expect(record.client_review).toEqual({ state: "not_relayed", official_version: null });
      expect(bundle.artifacts).toHaveLength(1);
      expect(bundle.artifacts[0]).toMatchObject({ kind: "architecture", version: 1, marking: "draft", body: draft.architecture.body });
      expect(bundle.allowed_scope).toMatchObject({ included: ["official-record-v1", "architecture-draft-v1", "concept-1", "relation-1"], grants_write: false, grants_execution: false });
      // No identifier of a member and no handle is in the bytes or on the screen.
      expect(containsJsonString(bundle, "tracer_")).toBe(false);
      expect(bundle.states_notice).toBe(statesNotice);
      onlyIds(byObserver.value.bundle_json!, unique, []);
      seenText.push(byObserver.value.bundle_json!);
      for (const text of seenText) onlyIds(text, unique, [topic]);
      for (const read of seen) onlyIds(JSON.stringify(read), unique, [topic]);
      for (const page of [ow, rw, cw]) await noUuidIn(page, [topic, unique]);
    });
  } finally {
    await fixture.close();
  }
});

type Session = { remaining: number; turns: { answer: { evidence: string[] } }[] };

test("an Only-me source and a private AI session reach no other member through drafts, concepts, bundles, records or errors, a withdrawn source stops an export, and a removed member reads nothing", async ({ browser }) => {
  test.setTimeout(480_000);
  const tag = randomUUID().slice(0, 8);
  const privateTitle = `Observer private notes ${tag}`;
  const privateBody = `Observer private note body ${tag}`;
  const briefTitle = `Pilot brief ${tag}`;
  const privateQuestion = `What do my private pilot notes ${tag} say about the rollout?`;
  let privateId = "";
  let briefId = "";
  const { fixture, claims } = await officializedWithPremise(browser, "epic-kf-private", (directory, topic) => {
    privateId = workbench(directory, topic, OBSERVER, { RegisterMaterial: { filename: "private-notes.md", title: privateTitle, body: `# ${privateBody}`, audience: "Only me", original_location: null, source_revision: null, authored_at_micros: null } }).target_id;
    briefId = register(directory, topic, briefTitle).target_id;
  });
  const { topic, directory, unique } = fixture;
  const [owner, observer, consultant] = fixture.pages;
  const [ow, rw, cw] = await Promise.all([secondPage(owner), secondPage(observer), secondPage(consultant)]);
  const today = utcDay(0);
  // What the two members who may not see the private input were shown, scanned at the end; the owner of the input is the positive control.
  const others: unknown[] = [];
  const othersText: string[] = [];
  try {
    let secrets: string[] = [];
    await test.step("1: the observer holds an Only-me material and a private AI exchange the other members cannot see", async () => {
      await goToArea(observer, "evidence");
      await expect(observer.locator(`#${recordAnchor("material", privateId)}`)).toContainText(privateTitle);
      // Positive fence for the body too: its owner opens the material and reads it on their own S-02.
      await materialAction(observer.locator(`#${recordAnchor("material", privateId)}`), "Open material", { title: privateTitle }).click();
      await expect(observer.locator(`#${recordAnchor("material", privateId)}`)).toContainText(privateBody);
      // The owner's evidence and claims area lists the shared brief (positive control) and not the observer's Only-me notes.
      await goToArea(owner, "evidence");
      await expect(owner.locator(`#${recordAnchor("material", briefId)}`)).toBeVisible();
      await expect(owner.locator(`#${recordAnchor("material", privateId)}`)).toHaveCount(0);
      await openSession(observer);
      const { session } = await ask<Session>(observer, privateQuestion);
      await expect(qaArticle(observer, privateQuestion)).toBeVisible();
      secrets = [privateTitle, privateBody, "Only me", privateQuestion, answerMarker(session)];
      for (const page of [owner, consultant]) await onEveryArea(page, () => noLeaks(page, [privateTitle, privateBody, privateQuestion, secrets[4]]));
    });

    await test.step("2: a draft the private member generates is the one every member reads, without a trace of either input", async () => {
      for (const page of [ow, rw, cw]) await openArtifacts<ArtifactsRead>(page, topic);
      const members = [ow, cw].map(page => artifactsRead<ArtifactsRead>(page, value => value.drafts.length === 1));
      const generated = await generatePrd(rw);
      expect(generated.response.ok(), await generated.response.text()).toBe(true);
      const [ownerRead, consultantRead] = await Promise.all(members);
      const observerRead = await reloadArtifacts<ArtifactsRead>(rw);
      expect(strip(ownerRead.value)).toEqual(strip(observerRead));
      expect(strip(consultantRead.value)).toEqual(strip(observerRead));
      expect(observerRead.drafts.map(entry => [entry.kind, entry.version])).toEqual([["PRD", 1]]);
      others.push(ownerRead.value, consultantRead.value);
      othersText.push(ownerRead.text, consultantRead.text);
      for (const secret of secrets) expect(containsJsonString(observerRead, secret), secret).toBe(false);
      for (const page of [ow, cw]) await expect(artifactDraft(page, 1)).toBeVisible(live);
      await noLeaks(ow, [privateTitle, privateBody]);
      await noLeaks(cw, [privateTitle, privateBody]);
    });

    const brief = `A pilot brief is the one page every team reads first ${tag}`;
    await test.step("3: a concept citing the private notes shows them to their owner alone, and a concept citing only the shared brief shows it to all", async () => {
      for (const page of [ow, rw, cw]) await openConcepts(page, topic);
      const ownerSees = conceptsRead(ow, value => value.concepts.length === 1);
      const consultantSees = conceptsRead(cw, value => value.concepts.length === 1);
      await createConcept(rw, { term: `Pilot ${tag}`, text: `A pilot is a bounded trial with every team ${tag}`, sources: [conceptMaterialChoice(privateTitle), conceptMaterialChoice(briefTitle)] });
      await ownerSees;
      await consultantSees;
      await createConcept(ow, { term: `Brief ${tag}`, text: brief, sources: [conceptMaterialChoice(briefTitle)] });
      const observerRead = await reloadConcepts(rw);
      const [ownerRead, consultantRead] = await Promise.all([reloadConcepts(ow), reloadConcepts(cw)]);
      // Positive control: the private member's own read names the notes as a source.
      expect(containsJsonString(observerRead, privateTitle)).toBe(true);
      expect(observerRead.concepts[0].meanings[0].current.sources.map(source => source.title).sort()).toEqual([briefTitle, privateTitle].sort());
      expect(containsJsonString(observerRead, privateBody)).toBe(false);
      others.push(ownerRead, consultantRead);
      for (const secret of secrets) for (const read of [ownerRead, consultantRead]) expect(containsJsonString(read, secret), secret).toBe(false);
      expect(withoutConceptsReadTime(consultantRead)).toEqual(withoutConceptsReadTime(ownerRead));
      await expect(conceptsPanel(rw)).toContainText(privateTitle);
      await noLeaks(ow, [privateTitle, privateBody]);
      await noLeaks(cw, [privateTitle, privateBody]);
    });

    const exportChoiceItems = ["official-1", "prd-1", "concept-2"];
    const target = `Implementation agent ${tag}`;
    const purpose = `Plan the pilot rollout ${tag}`;
    const bytes = {} as { json: string; sha: string; consultantHttp: Request; consultantRequest: PreviewRequest; candidatesHttp: Request };
    await test.step("4: the candidates are the same for everyone and the concept citing the notes is offered to nobody; only its owner is told why the notes are left out", async () => {
      const reads = await Promise.all([ow, rw, cw].map(page => openHandoff<Candidates>(page, topic)));
      for (const read of reads) expect(strip(read.value)).toEqual(strip(reads[0].value));
      others.push(reads[0].value, reads[2].value);
      othersText.push(reads[0].text, reads[2].text);
      expect(jsonHas(reads[1].text, privateTitle)).toBe(false);
      expect(reads[0].value.items.map(candidate => [candidate.title, candidate.lineage])).toEqual([
        ["Official record v1", expect.stringMatching(/^Lineage: \d+ premise claims, \d+ evidence materials, \d+ open points$/)],
        ["PRD draft v1", expect.stringMatching(/^Lineage: official record v1, \d+ recorded inputs$/)],
        [`Concept 2: Brief ${tag}`, "Lineage: 1 sources every member can see"],
      ]);
      const choice = { target, purpose, select: exportChoiceItems, confirm: exportChoiceItems };
      await choose(rw, choice);
      const observerPreview = await previewedHandoff<Preview, PreviewRequest>(rw);
      // Only the owner of the notes is told, once, titled by the source itself.
      expect(observerPreview.value.included.map(row => row.title)).toEqual(["Official record v1", "PRD draft v1", `Concept 2: Brief ${tag}`]);
      expect(observerPreview.value.excluded).toEqual([{ title: privateTitle, reason: privateReason(privateTitle) }]);
      expect(observerPreview.value.exportable).toBe(true);
      bytes.json = observerPreview.value.bundle_json!;
      bytes.sha = observerPreview.value.bundle_sha256!;
      expect(bundleOf(observerPreview.value).concepts.map(concept => concept.concept)).toEqual([2]);
      expect(bundleOf(observerPreview.value).states_notice).toBe(statesNotice);
      // Another member sends the same request and reads the same bytes, with no row, title, count or placeholder.
      await choose(ow, choice);
      const ownerSent = await handoffPreviewOf(ow);
      expect(ownerSent.request).toEqual(observerPreview.request);
      expect([ownerSent.value.bundle_json, ownerSent.value.bundle_sha256]).toEqual([bytes.json, bytes.sha]);
      expect(ownerSent.value.excluded).toEqual([]);
      await expect(handoffPanel(ow).locator("ul#handoff-excluded > li")).toHaveCount(0);
      await choose(cw, choice);
      const consultantSent = await handoffPreviewOf(cw);
      expect([consultantSent.value.bundle_json, consultantSent.value.bundle_sha256, consultantSent.value.excluded]).toEqual([bytes.json, bytes.sha, []]);
      bytes.consultantHttp = consultantSent.http;
      bytes.consultantRequest = consultantSent.request;
      for (const sent of [ownerSent, consultantSent]) {
        others.push(sent.value);
        othersText.push(sent.text);
        for (const secret of secrets) expect(jsonHas(sent.text, secret), secret).toBe(false);
      }
      expect(containsJsonString(JSON.parse(bytes.json), "tracer_")).toBe(false);
      for (const page of [ow, cw]) await noLeaks(page, secrets);
      // The hidden concept and a concept that does not exist are the one and the same refusal: no existence oracle.
      const named = (concept: number) => ({ item: { kind: "concept", concept, meanings: [{ meaning: concept, version: 1 }] }, confirmed: true });
      const hidden = await replay(ow, ownerSent.http, { request: { ...ownerSent.request, items: [...ownerSent.request.items, named(1)] } });
      const absent = await replay(ow, ownerSent.http, { request: { ...ownerSent.request, items: [...ownerSent.request.items, named(9)] } });
      expect(hidden.ok).toBe(false);
      expect(refusalCode(hidden.text)).toEqual("HandoffSelectionChanged");
      expect(hidden).toEqual(absent);
      for (const secret of secrets) expect(hidden.text).not.toContain(secret);
      expect(hidden.text).not.toContain(`Pilot ${tag}`);
    });

    await test.step("5: the export and its delivery are one row for every member, with the same count and no trace of the notes", async () => {
      await probe(ow);
      const exported = await exportedHandoff(rw);
      expect([exported.receipt.export, exported.receipt.bundle_sha256, exported.receipt.bundle_json]).toEqual([1, bytes.sha, bytes.json]);
      await stateDelivery(rw, 1, today);
      for (const page of [ow, rw, cw]) await expect(handoffRecordPart(page, 1, "status")).toHaveText(deliveredLine(today, OBSERVER, 1), live);
      const normalize = (text: string) => text.replace(/\d{4}-\d{2}-\d{2} \d{2}:\d{2} UTC/g, "<time> UTC");
      const rows = await Promise.all([ow, rw, cw].map(async page => normalize(await handoffRecord(page, 1).innerText())));
      // Only the member who stated the delivery reads its success sentence on the row; apart from that paragraph every member's row reads the
      // same, byte for byte.
      const recordedSentence = "Delivery of export 1 recorded.";
      await expect(handoffRecord(rw, 1).locator("#handoff-delivery-1-outcome")).toHaveText(recordedSentence);
      for (const page of [ow, cw]) await expect(handoffRecord(page, 1).getByText(recordedSentence, { exact: true })).toHaveCount(0);
      expect(rows[1].split("\n").filter(line => line === recordedSentence)).toHaveLength(1);
      const shared = withoutParagraphs(rows[1], [recordedSentence]);
      expect(rows[0]).toBe(shared);
      expect(rows[2]).toBe(shared);
      expect(rows[1]).toContain("— 3 items —");
      expect(rows[1]).toContain("Items: Official record v1, PRD draft v1, Concept 2 (1 meanings)");
      for (const page of [ow, cw]) await expect(handoffRecord(page, 1)).not.toContainText(privateTitle);
      const reads = await Promise.all([ow, cw].map(page => openHandoff<Candidates>(page, topic)));
      expect(reads[0].value.records_total).toBe(1);
      expect(strip(reads[1].value)).toEqual(strip(reads[0].value));
      others.push(reads[0].value, reads[1].value);
      othersText.push(reads[0].text, reads[1].text);
      // The earlier screens were reloaded: the owner of the notes previews the same request again for the next step.
      await choose(rw, {});
    });

    await test.step("6: a source withdrawn after the preview stops the export without a record, a delivery notification or a trace of the withdrawn title", async () => {
      const again = await previewedHandoff<Preview, PreviewRequest>(rw);
      expect(again.value.exportable).toBe(true);
      await probe(ow);
      await openEvidence(owner, topic);
      const record = owner.locator(`#${recordAnchor("material", briefId)}`);
      const withdraw = await form(record, "Withdraw material", { title: briefTitle });
      await withdraw.getByLabel("Reason", { exact: true }).fill(`The pilot brief was withdrawn ${tag}`);
      await withdraw.getByRole("button", { name: "Withdraw material", exact: true }).click();
      await expect(record).toContainText(`Withdrawn by ${OWNER} on`);
      await expect(handoffPanel(rw).locator("#handoff-item-concept-2-note")).toHaveText("Source unavailable", live);
      const refused = await handoffExport<PreviewRequest>(rw);
      expect(refused.response.ok()).toBe(false);
      expect(refusalCode(refused.text)).toEqual("HandoffNotAllIncluded");
      await expect(exportStatus(rw)).toHaveText(formRejected(notAllIncluded));
      await expect(handoffPanel(rw).locator("section#handoff-export-result")).toHaveCount(0);
      // Positive fence: the withdrawal reached the other member's stream; no export or delivery notification came with it.
      await expect.poll(() => kinds(ow), live).toContain("material");
      expect(await notified(ow, topic, "delivery")).toBe(0);
      const candidatesRead = ow.waitForResponse(response => response.url().includes("read_handoff_candidates_reflected") && response.ok());
      const after = await openHandoff<Candidates>(ow, topic);
      bytes.candidatesHttp = (await candidatesRead).request();
      expect(after.value.records_total).toBe(1);
      expect(after.value.items.find(candidate => candidate.title === `Concept 2: Brief ${tag}`)!.note).toBe("Source unavailable");
      expect(jsonHas(after.text, briefTitle)).toBe(false);
      others.push(after.value);
      othersText.push(after.text);
    });

    await test.step("7: a removed member gets the frame's one refusal and the one not-found answer, with nothing of the topic on the screen or in the answer", async () => {
      const outside = seedTopicAccounts(directory, `epic-kf-private-outside-${unique}`, {
        owner: OWNER, title: `Handoff outside ${unique}`, purpose: "Give the owner an account lookup", members: [CONSULTANT], related: [{ handle: OWNER, reason: `Owns the outside topic ${unique}` }],
      });
      await expect(handoffRecords(cw)).toBeVisible();
      // The removed member's own stream is observed from before the removal, so frames the removal itself emits are seen too.
      await probe(consultant);
      await probe(ow);
      run(["admin", "topic-member", "remove", "--topic", topic, "--actor-id", outside.accountId(OWNER), "--member-handle", CONSULTANT]);
      await expect(topicRevoked(cw)).toBeVisible(cliLive);
      await expect(areaRoot(cw, "artifacts")).toHaveCount(0);
      for (const gone of ["section#handoff-records", "section#handoff-result", "pre#handoff-bundle-json", "#handoff-bundle-sha256", "ul#handoff-items"]) await expect(cw.locator(gone)).toHaveCount(0);
      const topicSecrets = [...secrets, target, purpose, bytes.sha, brief, briefTitle, claims.text.p];
      await noLeaks(cw, topicSecrets);
      const preview = await replay(cw, bytes.consultantHttp, { request: bytes.consultantRequest });
      const unknown = await replay(cw, bytes.consultantHttp, { request: { ...bytes.consultantRequest, topic_id: randomUUID() } });
      expect(preview.ok).toBe(false);
      expectUnknownTarget(preview.text);
      expect(preview).toEqual(unknown);
      // Positive control: the very same request is a valid preview for a member who stays.
      const stays = await replay(ow, bytes.consultantHttp, { request: bytes.consultantRequest });
      expect(stays.ok, stays.text).toBe(true);
      expect((JSON.parse(stays.text) as Preview).bundle_json).not.toBeNull();
      // Opening the handoff address again is the frame's one refusal, the same as for a topic that does not exist (its reads never start); the
      // candidate read itself is the one `not found` for the removed member, the same as for an unknown topic, and still answers a member who stays.
      const nowhere = randomUUID();
      const refusedPage = await refusedTopicRead(cw, routes.handoff(topic), topic);
      expect(refusedPage).toBe(await refusedTopicRead(cw, routes.handoff(nowhere), nowhere));
      await refusedTopicRead(cw, routes.handoff(topic), topic);
      const readBody = bytes.candidatesHttp.postDataJSON() as { topic_id: string };
      const denied = await replay(cw, bytes.candidatesHttp, readBody);
      expect(denied.ok).toBe(false);
      const deniedText = denied.text;
      expect(deniedText).toContain("not found");
      const absent = await replay(cw, bytes.candidatesHttp, { ...readBody, topic_id: randomUUID() });
      expect(absent).toMatchObject({ ok: false });
      expect(absent.text).toBe(deniedText);
      const staysRead = await replay(ow, bytes.candidatesHttp, readBody);
      expect(staysRead.ok, staysRead.text).toBe(true);
      for (const text of [preview.text, deniedText, refusedPage]) for (const secret of topicSecrets) expect(text).not.toContain(secret);
      await expect(unavailable(cw)).toBeVisible(cliLive);
      await noLeaks(cw, topicSecrets);
      // No notification of the topic reaches the removed member's stream, though a later change reaches the member who stays.
      register(directory, topic, `Removal fence ${tag}`);
      await expect.poll(() => notified(ow, topic, "material"), cliLive).toBeGreaterThan(0);
      expect((await events(consultant)).filter(entry => entry.notification.topic_id === topic)).toEqual([]);
      // The stream carries no identifier but the topic and nothing of the private input (the frames above are the positive fence).
      const frames = await events(ow);
      expect(frames.map(frame => frame.notification.kind)).toContain("material");
      for (const secret of secrets) expect(containsJsonString(frames, secret), secret).toBe(false);
      onlyIds(JSON.stringify(frames), unique, [topic]);
    });

    await test.step("8: nothing the other members or the removed member read or saw names the private input, and only the notes' owner read it", async () => {
      for (const secret of secrets) {
        expect(containsJsonString(others, secret), secret).toBe(false);
        for (const text of othersText) expect(jsonHas(text, secret), secret).toBe(false);
      }
      for (const text of othersText) onlyIds(text, unique, [topic]);
      for (const read of others) onlyIds(JSON.stringify(read), unique, [topic]);
      await onEveryArea(owner, () => noLeaks(owner, [privateTitle, privateBody, privateQuestion, secrets[4]]));
      await noLeaks(ow, secrets);
      await expect(observer.locator(`#${recordAnchor("material", privateId)}`)).toContainText(privateTitle);
      await expect(observer.locator(`#${recordAnchor("material", privateId)}`)).toContainText(privateBody);
      await noUuidIn(ow, [topic, unique]);
    });
  } finally {
    await fixture.close();
  }
});

/** A preview as another member's request sees it: the parsed answer, its request body, the raw text and the browser request to replay. */
async function handoffPreviewOf(page: Page) {
  const sent = await handoffPreview<PreviewRequest>(page);
  expect(sent.response.ok(), sent.text).toBe(true);
  return { value: JSON.parse(sent.text) as Preview, request: sent.payload.request, text: sent.text, response: sent.response, http: sent.request };
}
