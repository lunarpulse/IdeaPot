import { randomUUID } from "node:crypto";
import { expect, test } from "@playwright/test";
import {
  affectedUndetermined, areaRoot, artifactDraft, artifactImpactKeys, artifactImpacts, artifactPanel, artifactsRead, correctClientStatement, correctionRow, executionItem, executionRequest,
  goToArea, generatedDrafts, generatedDraftsHeading, generatePrd, haltedOpen, haltedState, impactChange, impactLines, impactReview, impactReviewHeading, importArtifact, importedImpactText,
  importedImpacts, linkArtifact, live, noDraftImpacts, noLeaks, officializedWithPremise, onlyIds, openArtifacts, openChange, openClientRelay, openDraft, openImpactReview, readAgainApplied,
  readyArtifacts, readyImpact, recordClientOpinion, recordLaterStatement, refusedTopicRead, registerExecution, reloadArtifacts, routes, run, seedTopicAccounts, topicRevoked, utcDay, workbench,
} from "./support";
import type { ArtifactImpactRead, ArtifactImport } from "./support";

const handles = ["tracer_owner", "tracer_observer", "tracer_consultant"] as const;
const [OWNER, OBSERVER, CONSULTANT] = handles;
const passwords = [process.env.TRACER_OWNER_PASSWORD, process.env.TRACER_OBSERVER_PASSWORD, process.env.TRACER_CONSULTANT_PASSWORD];
if (!process.env.IDEAPOT_CLI || passwords.some(value => !value)) throw new Error("Set IDEAPOT_CLI and all three TRACER account passwords");

type Lineage = { source: string; state: string | null; version: number | null; member: string | null };
type Draft = {
  version: number; generated_topic_version: number; generated_by: string; standing: "current" | "review_needed" | "source_unavailable"; body: string | null;
  sections: { heading: string; lineage: Lineage[] }[]; impacts?: ArtifactImpactRead[];
};
type ArtifactsRead = { topic_version: number; read_at_micros: number; official_stream_version: number; generated_version: number; official: unknown; drafts: Draft[] };
type ImpactChangeRead = { topic_version: number; causes: string[]; artifacts: { number: number; artifact_version: number }[]; generated_drafts?: ArtifactImpactRead[] };
type ImpactReviewRead = { topic_version: number; changes: ImpactChangeRead[] };

// Exact strings of the S-10 template headings, lineage labels, causes and standing line (crates/application/src/services/artifact_generated).
const premisesPart = "Premises and evidence";
const dissentPart = "Open dissent and unresolved points";
const reviewNeeded = "Review needed — sources changed since generation.";
const unavailable = "Source unavailable; draft cannot be displayed.";
const citationSource = "Client statement cited by a claim (not verified)";
const invariantRevised = (from: number, to: number) => `Invariant 1 was revised: version ${from} → ${to}.`;
const unrelatedRevision = /^Invariant “.+” was revised to v2$/;
const neededOpen = (t: number, v: number, r: number) =>
  `Judgment needed since Topic v${t}: official version ${v} is under reconsideration (reconsideration ${r}). This execution is reversible, so it may continue while every required judge states a judgment with its risk and conditions.`;

const stripRead = (value: ArtifactsRead) => ({ ...value, read_at_micros: 0 });
/** An impact as read after the topic moved on: only its current topic version changes. */
const sameImpact = (impact: ArtifactImpactRead): ArtifactImpactRead => ({ ...impact, current_topic_version: 0 });
const impactsOf = (draft: Draft | undefined): ArtifactImpactRead[] => draft?.impacts ?? [];
const invariant = (unique: string, tag: string) => ({ statement: `${tag} rollback path ${unique}`, source: `Safety review ${unique}`, applicability: `Every pilot run ${unique}` });

test("a revised invariant a draft listed reaches only its part on S-10 and S-09 live, apart from an imported artifact's recorded impact, and a later unrelated invariant names no part", async ({ browser }) => {
  test.setTimeout(420_000);
  let proposed = "";
  let imported: ArtifactImport | undefined;
  const { fixture } = await officializedWithPremise(browser, "artifact-impact-invariant", (directory, topic, unique) => {
    proposed = workbench(directory, topic, OWNER, { ProposeInvariant: invariant(unique, "Keep a") }).target_id;
    imported = importArtifact(directory, OWNER, `# Imported pilot plan ${unique}\n\nA recorded import that links this invariant.\n`);
    linkArtifact(OWNER, imported.artifact_id, topic, proposed);
  });
  try {
    const [owner, , consultant] = fixture.pages;
    const { topic, directory, unique } = fixture;
    await openArtifacts<ArtifactsRead>(owner, topic);
    await openArtifacts<ArtifactsRead>(consultant, topic);

    // The owner generates the PRD: it lists the invariant under Premises and evidence and no impact is recorded.
    const ownerSees = artifactsRead<ArtifactsRead>(owner, value => value.drafts.length === 1);
    const consultantSees = artifactsRead<ArtifactsRead>(consultant, value => value.drafts.length === 1);
    const first = await generatePrd(owner);
    expect(first.response.ok(), await first.response.text()).toBe(true);
    await Promise.all([ownerSees, consultantSees]);
    const before = await reloadArtifacts<ArtifactsRead>(owner);
    const [draft] = before.drafts;
    expect(draft.standing).toBe("current");
    expect(draft.sections.find(section => section.heading === premisesPart)!.lineage.filter(entry => entry.source === "Invariant")).toEqual([{ source: "Invariant", state: null, version: 1, member: null }]);
    expect(draft.sections.flatMap(section => section.lineage).map(entry => entry.source)).not.toContain("Impact lineage");
    expect(draft.body).toContain(`- Invariant 1 (version 1):\n  > Keep a rollback path ${unique}`);
    expect(Object.keys(draft)).not.toContain("impacts");
    for (const page of [owner, consultant]) {
      await expect(artifactDraft(page, 1)).toContainText(impactReviewHeading);
      await expect(artifactDraft(page, 1).locator("#artifact-draft-1-no-impacts")).toHaveText(noDraftImpacts);
      await expect(artifactImpacts(page, 1)).toHaveCount(0);
    }

    // The invariant is revised: only the part that listed it is reached, with the exact versions, on both screens live.
    const ownerReached = artifactsRead<ArtifactsRead>(owner, value => impactsOf(value.drafts[0]).length === 1);
    const consultantReached = artifactsRead<ArtifactsRead>(consultant, value => impactsOf(value.drafts[0]).length === 1);
    workbench(directory, topic, OWNER, { ReviseInvariant: { invariant_id: proposed, version: 1, ...invariant(unique, "Keep a tested"), reason: `Tests were added ${unique}` } });
    const [ownerLive, consultantLive] = await Promise.all([ownerReached, consultantReached]);
    expect(stripRead(consultantLive.value)).toEqual(stripRead(ownerLive.value));
    const [reached] = ownerLive.value.drafts;
    expect(reached.standing).toBe("review_needed");
    expect(reached.sections).toEqual(draft.sections);
    expect(reached.body).toBe(draft.body);
    expect(ownerLive.value.generated_version).toBe(1);
    const [impact] = impactsOf(reached);
    expect(Object.keys(impact).sort()).toEqual(artifactImpactKeys);
    expect(impact).toMatchObject({
      draft_version: 1, official_version: 1, generated_topic_version: draft.generated_topic_version, part: premisesPart, cause: invariantRevised(1, 2), reconsideration: { number: 1, status: "open" },
    });
    expect(impact.current_topic_version).toBe(ownerLive.value.topic_version);
    const row = impact.change_topic_version!;
    expect(row).toBeGreaterThan(draft.generated_topic_version);
    onlyIds(ownerLive.text, unique, []);
    for (const page of [owner, consultant]) {
      const items = artifactImpacts(page, 1);
      await expect(items).toHaveCount(1, live);
      const lines = impactLines(impact);
      await expect(items.first().locator('[data-record-kind="impact_status"]')).toHaveText("Review needed");
      await expect(items.first().locator('[data-record-kind="impact_part"]')).toHaveText(lines.part);
      await expect(items.first().locator('[data-record-kind="impact_cause"]')).toHaveText(lines.cause);
      await expect(items.first().locator('[data-record-kind="impact_versions"]')).toHaveText(lines.versions);
      await expect(items.first().locator('[data-record-kind="impact_reconsideration"]')).toHaveText("Reconsideration 1 (open)");
      await expect(items.first().getByRole("link", { name: openChange, exact: true })).toHaveAttribute("href", `/topics/${topic}/impact#impact-change-v${row}`);
      // The general standing line stays its own, separate line.
      await expect(artifactDraft(page, 1).locator('[data-record-kind="draft_standing"]')).toHaveText(reviewNeeded);
      await expect(artifactDraft(page, 1).locator("#artifact-draft-1-no-impacts")).toHaveCount(0);
    }

    // S-09: the same cause and part on the row the link names; the import's recorded fact keeps its own number and version, undetermined.
    const review = await openImpactReview<ImpactReviewRead>(owner, topic, () => artifactImpacts(owner, 1).first().getByRole("link", { name: openChange, exact: true }).click());
    await expect(owner).toHaveURL(new RegExp(`/topics/${topic}/impact#impact-change-v${row}$`));
    const change = review.value.changes.find(candidate => candidate.topic_version === row)!;
    expect(change.generated_drafts).toEqual([impact]);
    expect(change.artifacts).toEqual([{ number: 1, artifact_version: 1 }]);
    const generatedItems = generatedDrafts(owner, row);
    await expect(generatedItems).toHaveCount(1);
    await expect(impactChange(owner, row).getByRole("heading", { name: generatedDraftsHeading, exact: true })).toBeVisible();
    for (const line of ["PRD draft v1", impactLines(impact).part, impactLines(impact).cause]) await expect(generatedItems.first()).toContainText(line);
    await expect(generatedItems.first()).not.toContainText("Linked artifact");
    await expect(generatedItems.first().getByRole("link", { name: openDraft, exact: true })).toHaveAttribute("href", `/topics/${topic}/artifacts#artifact-draft-1`);
    const imports = importedImpacts(owner, row);
    await expect(imports).toHaveCount(1);
    await expect(imports).toHaveText([importedImpactText(1, 1)]);
    await expect(imports.first()).not.toContainText("PRD draft");
    expect(review.text).not.toContain(imported!.artifact_id);

    // An invariant proposed and revised after the draft was never listed in it: no part is named, the first impact is unchanged.
    // The link is a router move inside the frame back to the artifact drafts (their read is the frame's since the first visit).
    await generatedItems.first().getByRole("link", { name: openDraft, exact: true }).click();
    await expect(owner).toHaveURL(new RegExp(`/topics/${topic}/artifacts#artifact-draft-1$`));
    await readyArtifacts(owner);
    // The deep link scrolls the draft's own heading into view.
    await expect(artifactDraft(owner, 1).getByRole("heading", { name: "PRD draft v1", exact: true })).toBeInViewport();
    const ownerNext = artifactsRead<ArtifactsRead>(owner, value => impactsOf(value.drafts[0]).length === 2);
    const consultantNext = artifactsRead<ArtifactsRead>(consultant, value => impactsOf(value.drafts[0]).length === 2);
    const later = workbench(directory, topic, OWNER, { ProposeInvariant: invariant(unique, "Spend at most a") }).target_id;
    workbench(directory, topic, OWNER, { ReviseInvariant: { invariant_id: later, version: 1, ...invariant(unique, "Spend at most half a"), reason: `The budget was halved ${unique}` } });
    const [nextOwner, nextConsultant] = await Promise.all([ownerNext, consultantNext]);
    expect(stripRead(nextConsultant.value)).toEqual(stripRead(nextOwner.value));
    const [next] = nextOwner.value.drafts;
    expect(next.sections).toEqual(draft.sections);
    expect(next.body).toBe(draft.body);
    expect(nextOwner.value.generated_version).toBe(1);
    expect(next.impacts!.map(sameImpact)[0]).toEqual(sameImpact(impact));
    const second = next.impacts![1];
    expect(second.part).toBeNull();
    expect(second.cause).toMatch(unrelatedRevision);
    expect(second.reconsideration).toEqual({ number: 1, status: "open" });
    expect(second.change_topic_version).toBeGreaterThan(row);
    for (const page of [owner, consultant]) {
      const items = artifactImpacts(page, 1);
      await expect(items).toHaveCount(2, live);
      await expect(items.nth(0)).toHaveAttribute("data-impact-part", "determined");
      await expect(items.nth(1)).toHaveAttribute("data-impact-part", "undetermined");
      await expect(items.nth(1).locator('[data-record-kind="impact_part"]')).toHaveText(affectedUndetermined);
      await expect(items.nth(0).locator('[data-record-kind="impact_part"]')).toHaveText(impactLines(impact).part);
    }
    // Back to the impact area by its link: the frame's impact read runs since the first visit, so the header's Read again names the read shown.
    await artifactImpacts(owner, 1).nth(1).getByRole("link", { name: openChange, exact: true }).click();
    await expect(owner).toHaveURL(new RegExp(`/topics/${topic}/impact#impact-change-v${second.change_topic_version}$`));
    await readyImpact(owner);
    const later09 = await readAgainApplied<ImpactReviewRead>(owner, impactReview(owner), "read_impact_review_reflected");
    expect(later09.value.changes.find(candidate => candidate.topic_version === second.change_topic_version)!.generated_drafts).toEqual([second]);
    await expect(generatedDrafts(owner, second.change_topic_version!).first()).toContainText(affectedUndetermined);
    await expect(importedImpacts(owner, second.change_topic_version!)).toHaveCount(0);
    // The earlier row keeps exactly its one generated draft.
    expect(later09.value.changes.find(candidate => candidate.topic_version === row)!.generated_drafts!.map(sameImpact)).toEqual([sameImpact(impact)]);
  } finally {
    await fixture.close();
  }
});

test("a corrected and a superseded client statement a claim cited, and an open reconsideration's follow-up cause, reach only their parts while the halted execution and the unrelated one stay as recorded", async ({ browser }) => {
  test.setTimeout(480_000);
  let proposed = "";
  const { fixture } = await officializedWithPremise(browser, "artifact-impact-statements", (directory, topic, unique) => {
    proposed = workbench(directory, topic, OWNER, { ProposeInvariant: invariant(unique, "Keep a") }).target_id;
  });
  try {
    const [owner, observer, consultant] = fixture.pages;
    const { topic, directory, unique } = fixture;
    // Two executions as the owner of the official decision sees them: one irreversible, one reversible. The list lives on the impact area: every page watches it there first.
    for (const page of fixture.pages) await goToArea(page, "impact");
    await registerExecution(observer, { name: `Vendor contract ${unique}`, description: `Sign the pilot vendor contract ${unique}`, assignee: OBSERVER, reversibility: "irreversible" });
    await registerExecution(observer, { name: `Pilot rollout ${unique}`, description: `Roll the pilot out to two teams ${unique}`, assignee: OWNER, reversibility: "reversible" });
    for (const page of fixture.pages) await expect(executionItem(page, 2)).toBeVisible(live);

    // The owner records a client opinion (statement 1); a claim cites it at wording v1.
    const said = `Roll out slowly ${unique}`;
    await openClientRelay(owner, topic);
    const opinion = await recordClientOpinion(owner, { quote: said, speaker: `Client lead ${unique}`, channel: "meeting", date: utcDay(-1) });
    expect(opinion.result.statement).toBe(1);
    workbench(directory, topic, OWNER, { RecordClaim: { body: `The client wants a slow rollout ${unique}`, form: "Claim", state: "Uncertainty", evidence: [], condition: null, scope: null, review_result: null, interprets: [{ statement: 1, version: 1 }] } });

    // The draft records the cited statement's number and wording version, never its words.
    await openArtifacts<ArtifactsRead>(owner, topic);
    await openArtifacts<ArtifactsRead>(consultant, topic);
    const sees = artifactsRead<ArtifactsRead>(consultant, value => value.drafts.length === 1);
    const generated = await generatePrd(owner);
    expect(generated.response.ok(), await generated.response.text()).toBe(true);
    await sees;
    const before = await reloadArtifacts<ArtifactsRead>(consultant);
    const [draft] = before.drafts;
    expect(draft.sections.find(section => section.heading === dissentPart)!.lineage.filter(entry => entry.source === citationSource)).toEqual([{ source: citationSource, state: null, version: 1, member: null }]);
    expect(draft.body).toContain("  - Cited client statement 1, wording v1 (cited by a claim; not verified)\n");
    expect(draft.body).not.toContain(said);
    expect(JSON.stringify(before)).not.toContain(said);
    expect(Object.keys(draft)).not.toContain("impacts");

    // The recorder corrects statement 1: the cited wording is now behind, only the part that cited it is reached, and the change has its S-09 row.
    const corrected = artifactsRead<ArtifactsRead>(consultant, value => impactsOf(value.drafts[0]).length === 1);
    await openClientRelay(owner, topic);
    const correction = await correctClientStatement(owner, 1, { quote: `${said} in two steps`, speaker: `Client lead ${unique}`, channel: "call", date: utcDay(-1), reason: `Transcribed wrongly ${unique}` });
    expect(correction.result.context_topic_version).toBeDefined();
    const correctedRead = (await corrected).value;
    const [firstImpact] = impactsOf(correctedRead.drafts[0]);
    expect(Object.keys(firstImpact).sort()).toEqual(artifactImpactKeys);
    // The correction is the first recorded cause after the official record: it opens reconsideration 1 in its own batch.
    expect(firstImpact).toMatchObject({ draft_version: 1, part: dissentPart, cause: "Client statement 1 was corrected: wording version 1 → 2.", reconsideration: { number: 1, status: "open" }, change_topic_version: correction.result.context_topic_version });
    const t = correction.result.context_topic_version!;
    await owner.goto(routes.impact(topic));
    await expect(executionItem(owner, 1)).toHaveAttribute("data-execution-state", "halted", live);
    await expect(owner.locator("#execution-1-state")).toHaveText(haltedState);
    await expect(executionRequest(owner, 1)).toHaveText(haltedOpen(t, 1, 1));
    await expect(executionItem(owner, 2)).toHaveAttribute("data-judgment-request", "judgment_needed");
    await expect(executionRequest(owner, 2)).toHaveText(neededOpen(t, 1, 1));
    const requests = [await executionRequest(owner, 1).innerText(), await executionRequest(owner, 2).innerText()];
    expect(correctedRead.drafts[0].sections).toEqual(draft.sections);
    expect(JSON.stringify(correctedRead)).not.toContain(said);

    // The client later said something else (statement 2 supersedes 1): a second cause for the same part.
    const superseded = artifactsRead<ArtifactsRead>(consultant, value => impactsOf(value.drafts[0]).length === 2);
    await openClientRelay(observer, topic);
    const later = await recordLaterStatement(observer, 1, { quote: `Roll out in one go ${unique}`, speaker: `Client lead ${unique}`, channel: "meeting", date: utcDay(-1) });
    expect(later.result).toMatchObject({ statement: 2, supersedes: 1 });
    expect(later.result.context_topic_version).toBeDefined();
    const supersededRead = (await superseded).value;
    expect(impactsOf(supersededRead.drafts[0])[1]).toMatchObject({ part: dissentPart, cause: "Client statement 1 was superseded by statement 2.", reconsideration: { number: 1, status: "open" }, change_topic_version: later.result.context_topic_version });

    // The client replaced statement 2 again: the chain from the cited statement is followed, each step is its own cause.
    const chained = artifactsRead<ArtifactsRead>(consultant, value => impactsOf(value.drafts[0]).length === 3);
    await openClientRelay(owner, topic);
    const again = await recordLaterStatement(owner, 2, { quote: `Roll out in three waves ${unique}`, speaker: `Client lead ${unique}`, channel: "email", date: utcDay(-1) });
    expect(again.result).toMatchObject({ statement: 3, supersedes: 2 });
    expect(again.result.context_topic_version).toBeDefined();
    const chainedRead = (await chained).value;
    expect(impactsOf(chainedRead.drafts[0])[2]).toMatchObject({ part: dissentPart, cause: "Client statement 2 was superseded by statement 3.", reconsideration: { number: 1, status: "open" }, change_topic_version: again.result.context_topic_version });
    await expect(artifactImpacts(consultant, 1)).toHaveCount(3, live);
    await expect(artifactImpacts(consultant, 1).nth(0).getByRole("link", { name: openChange, exact: true })).toHaveAttribute("href", `/topics/${topic}/impact#impact-change-v${correction.result.context_topic_version}`);
    await expect(artifactImpacts(consultant, 1).nth(1).getByRole("link", { name: openChange, exact: true })).toHaveAttribute("href", `/topics/${topic}/impact#impact-change-v${later.result.context_topic_version}`);
    await expect(artifactImpacts(consultant, 1).nth(2).getByRole("link", { name: openChange, exact: true })).toHaveAttribute("href", `/topics/${topic}/impact#impact-change-v${again.result.context_topic_version}`);
    await expect(artifactImpacts(consultant, 1).nth(2).locator('[data-record-kind="impact_part"]')).toHaveText(`Affected part: ${dissentPart}`);
    // Statement 1's part is the only part reached: nothing else in the draft changed.
    expect(chainedRead.drafts[0].sections).toEqual(draft.sections);

    // S-09: each row with a recorded cause lists exactly its impact, newest first.
    const review = await openImpactReview<ImpactReviewRead>(owner, topic);
    const listed = review.value.changes.flatMap(change => (change.generated_drafts ?? []).map(impact => [change.topic_version, impact.cause]));
    expect(listed).toEqual([
      [again.result.context_topic_version, "Client statement 2 was superseded by statement 3."],
      [later.result.context_topic_version, "Client statement 1 was superseded by statement 2."],
      [correction.result.context_topic_version, "Client statement 1 was corrected: wording version 1 → 2."],
    ]);
    await expect(impactChange(owner, correction.result.context_topic_version!)).toContainText(correctionRow(1, null, 2));
    await expect(generatedDrafts(owner, correction.result.context_topic_version!)).toHaveCount(1);
    await expect(generatedDrafts(owner, correction.result.context_topic_version!).first()).toContainText(`Affected part: ${dissentPart}`);

    // The invariant is revised while reconsideration 1 is open: one more cause of the same reconsideration, so the draft gains the
    // Premises and evidence impact and the executions keep their recorded requests.
    const opened = artifactsRead<ArtifactsRead>(consultant, value => impactsOf(value.drafts[0]).length === 4);
    workbench(directory, topic, OWNER, { ReviseInvariant: { invariant_id: proposed, version: 1, ...invariant(unique, "Keep a tested"), reason: `Tests were added ${unique}` } });
    const openedRead = (await opened).value;
    const revision = impactsOf(openedRead.drafts[0])[3];
    expect(revision).toMatchObject({ part: premisesPart, cause: invariantRevised(1, 2), reconsideration: { number: 1, status: "open" } });
    expect(revision.change_topic_version).toBeGreaterThan(later.result.context_topic_version!);
    await owner.goto(routes.impact(topic));
    await expect(executionItem(owner, 1)).toHaveAttribute("data-execution-state", "halted", live);
    await expect(executionRequest(owner, 1)).toHaveText(requests[0]);
    await expect(executionRequest(owner, 2)).toHaveText(requests[1]);

    // A further cause is one more impact line; no new reconsideration opens and the executions are untouched.
    const followed = artifactsRead<ArtifactsRead>(consultant, value => impactsOf(value.drafts[0]).length === 5);
    workbench(directory, topic, OWNER, { ReviseInvariant: { invariant_id: proposed, version: 2, ...invariant(unique, "Keep a twice tested"), reason: `More tests were added ${unique}` } });
    const followedRead = (await followed).value;
    const follow = impactsOf(followedRead.drafts[0])[4];
    expect(follow).toMatchObject({ part: premisesPart, cause: invariantRevised(1, 3), reconsideration: { number: 1, status: "open" } });
    expect(follow.change_topic_version).toBeGreaterThan(revision.change_topic_version!);
    expect(impactsOf(followedRead.drafts[0]).slice(0, 4).map(sameImpact)).toEqual(impactsOf(openedRead.drafts[0]).map(sameImpact));
    expect(followedRead.drafts[0].body).toBe(draft.body);
    expect(followedRead.drafts[0].sections).toEqual(draft.sections);
    expect(followedRead.generated_version).toBe(1);
    await owner.reload();
    await expect(executionItem(owner, 1)).toHaveAttribute("data-execution-state", "halted", live);
    await expect(executionRequest(owner, 1)).toHaveText(requests[0]);
    await expect(executionRequest(owner, 2)).toHaveText(requests[1]);
    await expect(artifactPanel(consultant).locator("#artifact-drafts > li")).toHaveCount(1);
    onlyIds(JSON.stringify(followedRead), unique, []);
  } finally {
    await fixture.close();
  }
});

test("a draft from before any invariant shows an undetermined impact only, private input and other topics stay out, and a withdrawn input, a removed member and a non-member see none", async ({ browser }) => {
  test.setTimeout(480_000);
  const { fixture, claims } = await officializedWithPremise(browser, "artifact-impact-guards");
  try {
    const [owner, observer, consultant] = fixture.pages;
    const { topic, directory, unique } = fixture;
    // A topic the observer does not belong to; it carries no draft and must read the same throughout.
    const outside = seedTopicAccounts(directory, `artifact-impact-outside-${unique}`, {
      owner: OWNER, title: `Artifacts outside ${unique}`, purpose: "Keep a topic apart", members: [CONSULTANT], related: [{ handle: OWNER, reason: `Owns the outside topic ${unique}` }],
    });
    const outsideBefore = (await openArtifacts<ArtifactsRead>(owner, outside.topic)).value;
    expect(outsideBefore).toMatchObject({ official: null, generated_version: 0, drafts: [] });
    // The observer's Only-me material and a claim citing it exist before anything is generated.
    const privateTitle = `Observer private notes ${unique}`;
    const privateMaterial = workbench(directory, topic, OBSERVER, { RegisterMaterial: { filename: "private.md", title: privateTitle, body: `# ${privateTitle}`, audience: "Only me", original_location: null, source_revision: null, authored_at_micros: null } }).target_id;
    // The claim is public; only the material it cites is Only-me, so its title must reach neither surface.
    workbench(directory, topic, OBSERVER, { RecordClaim: { body: `Observer public claim ${unique}`, form: "Claim", state: "Uncertainty", evidence: [{ material_id: privateMaterial, version: 1 }], condition: null, scope: null, review_result: null } });

    // The unrelated member generates the draft: the topic has no invariant and no cited statement, so its lineage lists none.
    await openArtifacts<ArtifactsRead>(consultant, topic);
    await openArtifacts<ArtifactsRead>(owner, topic);
    const sees = artifactsRead<ArtifactsRead>(owner, value => value.drafts.length === 1);
    const generated = await generatePrd(consultant);
    expect(generated.response.ok(), await generated.response.text()).toBe(true);
    await sees;
    const [draft] = (await reloadArtifacts<ArtifactsRead>(consultant)).drafts;
    expect(draft).toMatchObject({ generated_by: CONSULTANT, standing: "current" });
    expect(draft.sections.flatMap(section => section.lineage).map(entry => entry.source)).not.toContain("Invariant");
    expect(draft.body).toContain("- Invariants: none recorded for this topic.");

    // An invariant proposed and revised afterwards: the draft has no lineage for it, so only the recorded reconsideration is shown, undetermined.
    const ownerReached = artifactsRead<ArtifactsRead>(owner, value => impactsOf(value.drafts[0]).length === 1);
    const consultantReached = artifactsRead<ArtifactsRead>(consultant, value => impactsOf(value.drafts[0]).length === 1);
    const proposed = workbench(directory, topic, OWNER, { ProposeInvariant: invariant(unique, "Keep a") }).target_id;
    workbench(directory, topic, OWNER, { ReviseInvariant: { invariant_id: proposed, version: 1, ...invariant(unique, "Keep a tested"), reason: `Tests were added ${unique}` } });
    const [ownerLive, consultantLive] = await Promise.all([ownerReached, consultantReached]);
    expect(stripRead(consultantLive.value)).toEqual(stripRead(ownerLive.value));
    const [impact] = impactsOf(ownerLive.value.drafts[0]);
    expect(impact).toMatchObject({ draft_version: 1, part: null, reconsideration: { number: 1, status: "open" } });
    expect(impact.cause).toMatch(unrelatedRevision);
    expect(ownerLive.value.drafts[0].sections).toEqual(draft.sections);
    for (const page of [owner, consultant]) {
      await expect(artifactImpacts(page, 1)).toHaveCount(1, live);
      await expect(artifactImpacts(page, 1).first().locator('[data-record-kind="impact_part"]')).toHaveText(affectedUndetermined);
      await expect(artifactImpacts(page, 1).first().locator('[data-record-kind="impact_status"]')).toHaveText("Review needed");
      await expect(artifactDraft(page, 1).locator('[data-record-kind="draft_standing"]')).toHaveText(reviewNeeded);
    }
    const row = impact.change_topic_version!;
    const review = await openImpactReview<ImpactReviewRead>(owner, topic);
    expect(review.value.changes.find(change => change.topic_version === row)!.generated_drafts).toEqual([impact]);
    await expect(generatedDrafts(owner, row).first()).toContainText(affectedUndetermined);
    // No private input reaches either surface.
    for (const secret of [privateTitle]) {
      expect(ownerLive.text).not.toContain(secret);
      expect(JSON.stringify(review.value.changes.map(change => change.generated_drafts))).not.toContain(secret);
      await noLeaks(consultant, [secret]);
    }
    onlyIds(JSON.stringify(ownerLive.value.drafts), unique, []);

    // The observer is not a member of the outside topic: the same frame refusal and "not found" on S-10 and S-09, and the topic reads as before.
    const refusedArtifacts = await refusedTopicRead(observer, routes.artifacts(outside.topic), outside.topic);
    await noLeaks(observer, [impact.cause, "Artifact impact review"]);
    // S-09 is the frame's: its one refusal screen, the same answer as for a topic that does not exist, and no impact area at all.
    const refused = await refusedTopicRead(observer, routes.impact(outside.topic), outside.topic);
    await expect(impactReview(observer)).toHaveCount(0);
    await noLeaks(observer, [impact.cause, generatedDraftsHeading]);
    expect(refused).not.toContain(outside.topic);
    const unknown = randomUUID();
    expect(await refusedTopicRead(observer, routes.impact(unknown), unknown)).toBe(refused);
    expect(refusedArtifacts).toBe(refused);
    expect(stripRead((await openArtifacts<ArtifactsRead>(owner, outside.topic)).value)).toEqual(stripRead(outsideBefore));

    // A withdrawn input the draft cites blocks the draft and its protected impact on S-10 and on S-09.
    await openArtifacts<ArtifactsRead>(owner, topic);
    const hidden = artifactsRead<ArtifactsRead>(consultant, value => value.drafts[0]?.standing === "source_unavailable");
    workbench(directory, topic, OWNER, { WithdrawMaterial: { material_id: claims.material, reason: `The pilot log was withdrawn ${unique}` } });
    const hiddenRead = (await hidden).value;
    expect(hiddenRead.drafts[0]).toMatchObject({ version: 1, standing: "source_unavailable", body: null, sections: [] });
    expect(Object.keys(hiddenRead.drafts[0])).not.toContain("impacts");
    expect(JSON.stringify(hiddenRead)).not.toContain(impact.cause);
    for (const page of [owner, consultant]) {
      await expect(artifactDraft(page, 1)).toHaveAttribute("data-draft-standing", "source_unavailable", live);
      await expect(artifactDraft(page, 1)).toContainText(unavailable);
      await expect(artifactDraft(page, 1)).not.toContainText(impactReviewHeading);
      await expect(artifactDraft(page, 1)).not.toContainText(impact.cause);
    }
    const blocked = await openImpactReview<ImpactReviewRead>(owner, topic);
    expect(blocked.value.changes.every(change => (change.generated_drafts ?? []).length === 0)).toBe(true);
    expect(blocked.text).not.toContain("generated_drafts");
    await expect(impactChange(owner, row)).toHaveCount(1);
    await expect(generatedDrafts(owner, row)).toHaveCount(0);
    await expect(impactChange(owner, row)).not.toContainText(generatedDraftsHeading);

    // A removed member loses the drafts and their impacts at once.
    await openArtifacts<ArtifactsRead>(consultant, topic);
    run(["admin", "topic-member", "remove", "--topic", topic, "--actor-id", outside.accountId(OWNER), "--member-handle", CONSULTANT]);
    await expect(topicRevoked(consultant)).toBeVisible(live);
    await expect(consultant.locator("#artifact-drafts")).toHaveCount(0);
    await expect(areaRoot(consultant, "artifacts")).toHaveCount(0);
    await noLeaks(consultant, [impact.cause, impactReviewHeading, unavailable]);
  } finally {
    await fixture.close();
  }
});
