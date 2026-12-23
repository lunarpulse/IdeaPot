import { randomUUID } from "node:crypto";
import { expect, test } from "@playwright/test";
import type { Browser, Page } from "@playwright/test";
import {
  agreeOnWording, artifactCommit, artifactDraft, artifactForm, artifactPanel, artifactSubmit, artifactsRead, ask, commandId, containsJsonString, countPosts, decisionPanel, decisionPanelText,
  draftDetail, events, fillGenerate, formOpener, formOutcome, formUnknown, freshCommand, kinds, live, generatePrd, loseNextResponse, noLeaks, noOfficialReason, notificationKeys,
  officializeFrom, openArtifacts, openDecision, openOfficialView, openSession, probe, reflected, refusedTopicRead, reloadArtifacts, replay, routes, seedPremiseClaims, onlyIds, seedTopic,
  setupDecisionTopic, topicLine, withoutParagraphs, workbench, workspaceNav, notRelated, unavailable, refusalCode, expectUnknownTarget,
} from "./support";
import type { DecisionFixture, GenerateRequest, PremiseClaims } from "./support";

const handles = ["tracer_owner", "tracer_observer", "tracer_consultant"] as const;
const passwords = [process.env.TRACER_OWNER_PASSWORD, process.env.TRACER_OBSERVER_PASSWORD, process.env.TRACER_CONSULTANT_PASSWORD];
if (!process.env.IDEAPOT_CLI || passwords.some(value => !value)) throw new Error("Set IDEAPOT_CLI and all three TRACER account passwords");

type Lineage = { source: string; state: string | null; version: number | null; member: string | null };
type Draft = {
  kind: string; version: number; generated_topic_version: number; official_version: number; wording_version: number; official_topic_version: number; generated_by: string;
  standing: "current" | "review_needed" | "source_unavailable"; body: string | null; sections: { heading: string; lineage: Lineage[] }[];
};
type Official = { official_version: number; wording_version: number; topic_version: number; wording: string; conditions: string | null; uncertainty: string | null };
type ArtifactsRead = {
  schema_version: number; topic_version: number; read_at_micros: number; official_stream_version: number; generated_version: number; official: Official | null; drafts: Draft[];
};
type OfficialContentRead = { current: unknown };

// Exact S-10 strings (crates/web/src/{artifact_panel,artifact_forms}.rs) and the template headings and lineage labels the application renders.
const heading = "Artifacts";
const boundary = "Generation is not agreement or fact verification.";
const notOfficial = "Draft — not official content";
const basedOn = "Based on official decision content";
const noOfficial = "No official content yet";
// The server judges the kind it was sent, so its own refusal names it.
const serverNoOfficial = "Official content is required before generating the PRD draft.";
const noDrafts = "No artifact drafts yet";
const reviewNeeded = "Review needed — sources changed since generation.";
const generated = (version: number) => `PRD draft v${version} generated.`;
const conditional = "Conditional assumption";
const sectionHeadings = ["Official decision", "Conditions and uncertainty", "Premises and evidence", "Open dissent and unresolved points", "Unconfirmed"];
// Fixed key sets: every optional field is serialized as null.
const readKeys = ["drafts", "generated_version", "official", "official_stream_version", "read_at_micros", "schema_version", "topic_version"];
const officialKeys = ["conditions", "official_version", "topic_version", "uncertainty", "wording", "wording_version"];
const draftKeys = ["body", "generated_by", "generated_topic_version", "kind", "official_topic_version", "official_version", "sections", "standing", "status", "superseded", "version", "wording_version"];
const lineageKeys = ["member", "source", "state", "version"];

type Seeded = {
  claims: PremiseClaims; ifPremise: string; objection: string; privateTitle: string; privateBody: string; privateClaim: string;
};

/** The topic's CLI-seeded inputs: a conditional premise chain with public versioned evidence, an If premise claim, an unresolved objection and Only-me input. */
function seed(directory: string, topic: string, unique: string): Seeded {
  const claims = seedPremiseClaims(directory, topic, unique);
  const as = (handle: string, action: unknown) => workbench(directory, topic, handle, action).target_id;
  const ifPremise = `If the pilot folder is shared every team can read it ${unique}`;
  as(handles[0], { RecordClaim: { body: ifPremise, form: "Claim", state: "If premise", evidence: [], condition: `The folder is shared with every team ${unique}`, scope: null, review_result: null } });
  const objection = `Only one team signed up ${unique}`;
  as(handles[2], { RaiseObjection: { claim_id: claims.u, version: 1, cited_evidence: null, reason: objection } });
  const privateTitle = `Observer private notes ${unique}`;
  const privateBody = `Observer private note body ${unique}`;
  const privateMaterial = as(handles[1], { RegisterMaterial: { filename: "private-notes.md", title: privateTitle, body: `# ${privateBody}`, audience: "Only me", original_location: null, source_revision: null, authored_at_micros: null } });
  const privateClaim = `Observer private claim ${unique}`;
  as(handles[1], { RecordClaim: { body: privateClaim, form: "Claim", state: "Uncertainty", evidence: [{ material_id: privateMaterial, version: 1 }], condition: null, scope: null, review_result: null } });
  return { claims, ifPremise, objection, privateTitle, privateBody, privateClaim };
}

/** A decision topic whose official version 1 links the conditional premise chain, officialized by the observer, with every page showing it. */
async function officialized(browser: Browser, label: string): Promise<{ fixture: DecisionFixture; seeded: Seeded; wording: string; conditions: string; uncertainty: string }> {
  let seeded: Seeded | undefined;
  const fixture = await setupDecisionTopic(browser, label, (directory, topic, unique) => { seeded = seed(directory, topic, unique); });
  try {
    const agreed = await agreeOnWording(fixture, "Agree", { premise: { state: conditional, claim: seeded!.claims.text.p } });
    await officializeFrom(fixture.pages[1], 1);
    for (const page of fixture.pages) await expect(page.locator("#decision-official-status")).toContainText("Official version 1 records decision wording v1", live);
    return { fixture, seeded: seeded!, wording: agreed.wording, conditions: agreed.conditions, uncertainty: agreed.uncertainty };
  } catch (error) {
    await fixture.close();
    throw error;
  }
}

const stripRead = (value: ArtifactsRead) => ({ ...value, read_at_micros: 0 });

/** Follows the navigation's Artifacts link from the topic to S-10 and returns the read the screen applied. */
async function openFromTopic(page: Page, topic: string): Promise<{ value: ArtifactsRead; text: string; cursor: string }> {
  const read = await openArtifacts<ArtifactsRead>(page, topic, () => workspaceNav(page).getByRole("link", { name: "Artifacts", exact: true }).click());
  await expect(page).toHaveURL(new RegExp(`/topics/${topic}/artifacts$`));
  await expect(artifactPanel(page).getByRole("heading", { name: heading, exact: true, level: 2 })).toBeVisible();
  return read;
}

test("two current members read the same PRD draft and lineage of the official content, and the S-08 panel and S-02 stay unchanged", async ({ browser }) => {
  test.setTimeout(300_000);
  const { fixture, seeded, wording, conditions, uncertainty } = await officialized(browser, "artifact-prd");
  try {
    const [owner, , consultant] = fixture.pages;
    const { topic } = fixture;
    const { text } = seeded.claims;

    // The S-08 panel, the official content and the topic version before anything is generated.
    // A fresh load of the decision area, so the capture and the later one both come from a page with no form state left from setup.
    await openDecision(owner, topic);
    await reflected(decisionPanel(owner));
    await expect(decisionPanel(owner)).not.toContainText("Loading decision");
    const decisionBefore = await decisionPanelText(owner);
    const versionBefore = await topicLine(owner).innerText();
    const officialBefore = (await openOfficialView<OfficialContentRead>(owner)).value.current;
    expect(officialBefore).not.toBeNull();
    await probe(consultant);

    // S-10 opens from the navigation's one Artifacts link, with no draft, PRD only and a closed form.
    const ownerRead = await openFromTopic(owner, topic);
    const consultantRead = await openFromTopic(consultant, topic);
    expect(Object.keys(ownerRead.value).sort()).toEqual(readKeys);
    expect(Object.keys(ownerRead.value.official!).sort()).toEqual(officialKeys);
    expect(ownerRead.value).toMatchObject({ official_stream_version: 1, generated_version: 0, drafts: [], official: { official_version: 1, wording_version: 1, wording, conditions, uncertainty } });
    expect(stripRead(consultantRead.value)).toEqual(stripRead(ownerRead.value));
    for (const page of [owner, consultant]) {
      const panel = artifactPanel(page);
      await expect(panel.getByText(boundary, { exact: true })).toBeVisible();
      await expect(panel.getByText(noDrafts, { exact: true })).toBeVisible();
      await expect(panel.locator("#artifact-official-wording")).toHaveText(wording);
      await expect(panel.locator("#artifact-official-conditions")).toHaveText(conditions);
      await expect(panel.locator("#artifact-official-uncertainty")).toHaveText(uncertainty);
      await expect(panel.getByRole("link", { name: "Open the official content", exact: true })).toHaveAttribute("href", `/topic/${topic}#official-content-heading`);
      await expect(panel.getByRole("link", { name: /\(S-\d+\)/ })).toHaveCount(0);
      await expect(formOpener(panel, artifactForm)).toHaveAttribute("aria-expanded", "false");
      await expect(panel.getByRole("form", { name: artifactForm, exact: true })).toHaveCount(0);
      await expect(panel.locator("article")).toHaveCount(0);
      await expect(panel.getByText(noOfficial, { exact: true })).toHaveCount(0);
    }

    // The owner generates a PRD with the versions the read declared.
    const ownerSees = artifactsRead<ArtifactsRead>(owner, value => value.drafts.length === 1);
    const consultantSees = artifactsRead<ArtifactsRead>(consultant, value => value.drafts.length === 1);
    const first = await generatePrd(owner);
    expect(first.response.ok(), await first.response.text()).toBe(true);
    expect(first.payload.request).toEqual({
      command_id: commandId, topic_id: topic, kind: "prd", topic_version: ownerRead.value.topic_version, official_version: ownerRead.value.official_stream_version, generated_version: 0,
    });
    expect(Object.keys(first.result).sort()).toEqual(["cursor", "version"]);
    expect(first.result.version).toBe(1);
    // The form closed and said so beside its opener; the focus is on the new draft (`generatePrd` waited for it).
    const line = formOutcome(owner, "artifact-generate");
    await expect(line).toHaveText(generated(1));
    await expect(line).toHaveAttribute("role", "status");
    await expect(artifactDraft(owner, 1)).toBeFocused();
    await Promise.all([ownerSees, consultantSees]);

    // Both members read one draft with identical text, lineage and labels, live.
    const ownerAfter = await reloadArtifacts<ArtifactsRead>(owner);
    const consultantAfter = await reloadArtifacts<ArtifactsRead>(consultant);
    expect(stripRead(consultantAfter)).toEqual(stripRead(ownerAfter));
    expect(ownerAfter).toMatchObject({ generated_version: 1, official_stream_version: 1, topic_version: ownerRead.value.topic_version });
    expect(ownerAfter.drafts.map(draft => draft.kind)).toEqual(["PRD"]);
    const [draft] = ownerAfter.drafts;
    expect(Object.keys(draft).sort()).toEqual(draftKeys);
    expect(draft).toMatchObject({ kind: "PRD", version: 1, standing: "current", generated_by: "tracer_owner", official_version: 1, wording_version: 1 });
    expect(draft.body).toContain("# PRD draft");
    for (const part of [wording, conditions, uncertainty, text.p, text.q, text.material, text.u, seeded.ifPremise, "Unconfirmed"]) expect(draft.body).toContain(part);
    expect(draft.sections.map(section => section.heading)).toEqual(expect.arrayContaining(["Official decision", "Premises and evidence", "Open dissent and unresolved points"]));
    expect(sectionHeadings).toEqual(expect.arrayContaining(draft.sections.map(section => section.heading)));
    const lineage = draft.sections.flatMap(section => section.lineage);
    for (const entry of lineage) expect(Object.keys(entry).sort()).toEqual(lineageKeys);
    const sources = lineage.map(entry => entry.source);
    for (const source of ["Official wording", "Official conditions", "Official uncertainty", "Agreed to the official wording", "Premise claim", "Evidence", "Conditional claim", "Objection"]) expect(sources).toContain(source);
    expect(lineage.filter(entry => entry.source === "Premise claim").map(entry => entry.state)).toContain(conditional);
    expect(lineage.map(entry => entry.state)).toContain("If premise");
    expect(lineage.find(entry => entry.source === "Objection")?.state).toMatch(/Under review|Unresolved/);
    expect(lineage.find(entry => entry.source === "Objection")?.member).toBe("tracer_consultant");
    expect(lineage.filter(entry => entry.source === "Agreed to the official wording").map(entry => entry.member).sort()).toEqual(["tracer_observer", "tracer_owner"]);
    // A person is a handle, never an id; no source id, content id or private input is in the read.
    onlyIds(JSON.stringify(ownerAfter.drafts), fixture.unique, []);
    for (const secret of [seeded.privateTitle, seeded.privateBody]) expect(containsJsonString(ownerAfter, secret)).toBe(false);

    // Both members read the same draft; only the unrelated member's mark opener says why it is blocked (positive control: the owner's does not).
    await expect(artifactDraft(consultant, 1)).toContainText(notRelated);
    const ownerDraft = await artifactDraft(owner, 1).innerText();
    expect(ownerDraft).not.toContain(notRelated);
    expect(withoutParagraphs(await artifactDraft(consultant, 1).innerText(), [notRelated])).toBe(ownerDraft);
    for (const page of [owner, consultant]) {
      const item = artifactDraft(page, 1);
      await expect(item).toHaveAttribute("data-draft-standing", "current");
      await expect(item.getByRole("heading", { name: "PRD draft v1", exact: true })).toBeVisible();
      for (const marker of [notOfficial, basedOn, "Lineage", "Unconfirmed"]) await expect(item).toContainText(marker);
      await expect(item).not.toContainText(reviewNeeded);
      await expect(item).not.toContainText(unavailable);
      await expect(await draftDetail(page, "prd", 1, "text")).toContainText("# PRD draft");
      await expect(artifactPanel(page).locator("#artifact-drafts > li")).toHaveCount(1);
      await expect(artifactPanel(page).getByText(noDrafts, { exact: true })).toHaveCount(0);
      await expect(artifactPanel(page).locator("article")).toHaveCount(0);
      onlyIds(ownerDraft, fixture.unique, []);
    }

    // Only content-free `artifact` notifications with the existing four fields reach the unrelated member.
    await expect.poll(() => kinds(consultant), live).toContain("artifact");
    for (const entry of (await events(consultant)).filter(candidate => candidate.notification.kind === "artifact")) {
      expect(Object.keys(entry.notification).sort()).toEqual(notificationKeys);
      expect(entry.notification.topic_id).toBe(topic);
    }

    // Generating changed neither the S-08 panel, the official content nor the topic version.
    await openDecision(owner, topic);
    await reflected(decisionPanel(owner));
    await expect(decisionPanel(owner)).not.toContainText("Loading decision");
    expect(await decisionPanelText(owner)).toBe(decisionBefore);
    await expect(topicLine(owner)).toHaveText(versionBefore);
    expect((await openOfficialView<OfficialContentRead>(owner)).value.current).toEqual(officialBefore);
    await expect(owner.getByRole("link", { name: "Artifacts", exact: true })).toHaveCount(1);
  } finally {
    await fixture.close();
  }
});

test("generation is refused without official content, for unsupported and control-character kinds and for non-members, shows no Only-me input, and a withdrawn input hides the draft", async ({ browser }) => {
  test.setTimeout(300_000);
  const { fixture, seeded } = await officialized(browser, "artifact-prd-guards");
  try {
    const [owner, observer, consultant] = fixture.pages;
    const { topic, directory, unique } = fixture;
    const { text } = seeded.claims;
    // The observer's private AI session and Only-me material exist before anything is generated; asked before the next seed; a seed's processing approval covers only the topics it names, so no seed changes this topic's approval.
    const privateQuestion = `What did my private notes say about the pilot ${unique}?`;
    await openSession(observer);
    await ask(observer, privateQuestion);

    // A topic the observer does not belong to and that has no official content.
    const emptyTitle = `Artifacts without official content ${unique}`;
    const empty = seedTopic(directory, `artifact-prd-empty-${unique}`, {
      owner: handles[0], title: emptyTitle, purpose: "Keep a topic without official content", members: [handles[2]], related: [{ handle: handles[0], reason: `Owns the empty topic ${unique}` }],
    });

    // No official content: the screen says so, the generation's opener says why it is blocked and does not open, and a direct request writes nothing.
    const emptyRead = await openArtifacts<ArtifactsRead>(owner, empty);
    expect(emptyRead.value).toMatchObject({ official: null, official_stream_version: 0, generated_version: 0, drafts: [] });
    await expect(artifactPanel(owner).getByRole("heading", { name: noOfficial, exact: true })).toBeVisible();
    await expect(artifactPanel(owner).getByText(noOfficialReason, { exact: true }).first()).toBeVisible();
    await expect(artifactPanel(owner).getByText(noDrafts, { exact: true })).toBeVisible();
    const generations = countPosts(owner, "generate_artifact");
    const blocked = formOpener(artifactPanel(owner), artifactForm);
    await expect(blocked).toHaveAttribute("aria-disabled", "true");
    await expect(blocked).toHaveAccessibleDescription(noOfficialReason);
    await blocked.click({ force: true });
    await expect(blocked).toHaveAttribute("aria-expanded", "false");
    await expect(artifactPanel(owner).getByRole("form", { name: artifactForm, exact: true })).toHaveCount(0);
    expect(generations()).toBe(0);
    await expect(artifactPanel(owner).locator("article")).toHaveCount(0);

    // The owner generates the topic's first draft; its request is the template for the direct requests below.
    await openArtifacts<ArtifactsRead>(owner, topic);
    const template = await generatePrd(owner);
    expect(template.response.ok(), await template.response.text()).toBe(true);
    const sent = template.payload;
    await expect(formOutcome(owner, "artifact-generate")).toHaveText(generated(1));
    const sameRead = await reloadArtifacts<ArtifactsRead>(owner);
    expect(sameRead.drafts).toHaveLength(1);

    const emptyRequest = freshCommand(sent, { topic_id: empty, topic_version: emptyRead.value.topic_version, official_version: 0, generated_version: 0 });
    const noOfficialRefusal = await replay(owner, template.request, emptyRequest);
    expect(noOfficialRefusal.ok).toBe(false);
    expect(refusalCode(noOfficialRefusal.text)).toEqual({ DraftNeedsOfficial: {"kind": "Prd"} });
    // Unsupported, empty and control-character kinds are refused and write nothing.
    const kindRefusals: [string, string][] = [
      ...["PRD", "Ux", "design", "tasks", "prd ux"].map((kind): [string, string] => [kind, "Choose PRD, UX, Architecture, Epic or Story."]),
      ["", "Choose the kind of artifact to generate."],
      ...["prd\u0000", "p\nrd", "prd\u0007", "\tprd"].map((kind): [string, string] => [kind, "Remove control characters from the artifact kind."]),
    ];
    for (const [kind, message] of kindRefusals) {
      const refused = await replay(owner, template.request, freshCommand(sent, { kind, generated_version: 1 }));
      expect(refused.ok, `kind ${JSON.stringify(kind)}: ${refused.text}`).toBe(false);
      expect(refused.text, `kind ${JSON.stringify(kind)}`).toContain(message);
    }
    // A member who is not in the topic and a topic that does not exist are the same "not found", with no word of the official content.
    const outsider = await replay(observer, template.request, emptyRequest);
    const missing = await replay(observer, template.request, freshCommand(sent, { topic_id: randomUUID(), topic_version: 1, official_version: 0, generated_version: 0 }));
    expect(outsider.ok).toBe(false);
    expect([outsider.status, outsider.text]).toEqual([missing.status, missing.text]);
    expectUnknownTarget(outsider.text);
    expect(refusalCode(outsider.text)).not.toEqual({ DraftNeedsOfficial: {"kind": "Prd"} });
    // The topic frame refuses the topic on its artifacts screen as on every other address: the same answer as for a topic that does not exist.
    const refused = await refusedTopicRead(observer, routes.artifacts(empty), empty);
    const nowhere = randomUUID();
    expect(await refusedTopicRead(observer, routes.artifacts(nowhere), nowhere)).toBe(refused);
    await refusedTopicRead(observer, routes.artifacts(empty), empty);
    await noLeaks(observer, [emptyTitle, noOfficialReason, serverNoOfficial]);

    // Nothing the refusals sent wrote a draft: still exactly one, read the same by the unrelated member.
    await openArtifacts<ArtifactsRead>(consultant, topic);
    const settled = await reloadArtifacts<ArtifactsRead>(consultant);
    expect(settled.drafts).toHaveLength(1);
    expect(settled.generated_version).toBe(1);

    // Positive fence: the public premise, its evidence title and the objection are in the draft; the Only-me material, the private claim's evidence and the private session are not.
    const [draft] = settled.drafts;
    expect(draft.body).toContain(text.material);
    expect(draft.body).toContain(text.p);
    for (const page of [owner, consultant]) {
      await expect(artifactDraft(page, 1)).toContainText(text.material);
      // The draft's text and lineage are on demand: opened, every part the member can read is in the panel's rendered text.
      await draftDetail(page, "prd", 1, "text");
      await draftDetail(page, "prd", 1, "sources");
      const rendered = await artifactPanel(page).innerText();
      expect(rendered).toContain(text.material);
      for (const secret of [seeded.privateTitle, seeded.privateBody, privateQuestion]) expect(rendered).not.toContain(secret);
      await noLeaks(page, [seeded.privateTitle, seeded.privateBody, privateQuestion]);
    }
    for (const read of [settled, sameRead]) for (const secret of [seeded.privateTitle, seeded.privateBody, privateQuestion]) expect(containsJsonString(read, secret)).toBe(false);

    // Withdrawing a public input the draft cites hides the stored text live, for every member.
    const ownerHides = artifactsRead<ArtifactsRead>(owner, value => value.drafts[0]?.standing === "source_unavailable");
    const consultantHides = artifactsRead<ArtifactsRead>(consultant, value => value.drafts[0]?.standing === "source_unavailable");
    workbench(directory, topic, handles[0], { WithdrawMaterial: { material_id: seeded.claims.material, reason: `The pilot log was withdrawn ${unique}` } });
    const [hidden] = await Promise.all([ownerHides, consultantHides]);
    expect(hidden.value.drafts[0]).toMatchObject({ version: 1, standing: "source_unavailable", body: null, sections: [] });
    expect(containsJsonString(hidden.value.drafts, text.q)).toBe(false);
    expect(containsJsonString(hidden.value.drafts, text.material)).toBe(false);
    for (const page of [owner, consultant]) {
      const item = artifactDraft(page, 1);
      await expect(item).toHaveAttribute("data-draft-standing", "source_unavailable", live);
      await expect(item).toContainText(unavailable);
      await expect(item.locator("#artifact-draft-1-body")).toHaveCount(0);
      await expect(item).not.toContainText("Lineage");
      await expect(item).not.toContainText(text.q);
      await expect(item).not.toContainText(reviewNeeded);
    }
  } finally {
    await fixture.close();
  }
});

test("a lost generation response keeps the open form with its kind through live updates and Read again, and its same submission is the byte-identical request, giving one draft and the same receipt", async ({ browser }) => {
  test.setTimeout(300_000);
  const { fixture } = await officialized(browser, "artifact-prd-recovery");
  try {
    const [owner, , consultant] = fixture.pages;
    const { topic } = fixture;
    const ownerRead = await openFromTopic(owner, topic);
    await openFromTopic(consultant, topic);
    const consultantSees = artifactsRead<ArtifactsRead>(consultant, value => value.drafts.length === 1);

    // The generation commits but its response is lost: the form stays open with its kind and says the outcome is unknown.
    const lost = await loseNextResponse(owner, "generate_artifact");
    const generating = await fillGenerate(owner, "prd");
    await generating.getByRole("button", { name: "Generate draft", exact: true }).click();
    const error = generating.getByRole("alert");
    await expect(error).toHaveText(formUnknown);
    const lostResponse = lost();
    const lostBody = JSON.parse(lostResponse.body) as { request: GenerateRequest };
    expect(lostBody.request).toEqual({
      command_id: commandId, topic_id: topic, kind: "prd", topic_version: ownerRead.value.topic_version, official_version: ownerRead.value.official_stream_version, generated_version: 0,
    });
    const lostResult = JSON.parse(lostResponse.text) as { version: number; cursor: string };
    expect(Object.keys(lostResult).sort()).toEqual(["cursor", "version"]);
    expect(lostResult.version).toBe(1);
    await consultantSees;

    // The live update shows the committed draft while the form stays open, unconfirmed, with its kind: nothing outside it offers a retry.
    await expect(artifactDraft(owner, 1)).toBeVisible(live);
    const opener = formOpener(artifactPanel(owner), artifactForm);
    const expectKept = async () => {
      await expect(opener).toHaveAttribute("aria-expanded", "true");
      await expect(generating).toBeVisible();
      await expect(generating.getByRole("combobox", { name: "Draft kind", exact: true })).toHaveValue("prd");
      await expect(error).toHaveText(formUnknown);
      await expect(artifactPanel(owner).getByRole("button", { name: /^Retry / })).toHaveCount(0);
    };
    await expectKept();
    const reloaded = await reloadArtifacts<ArtifactsRead>(owner);
    expect(reloaded.drafts.map(draft => draft.version)).toEqual([1]);
    expect(reloaded.generated_version).toBe(1);
    await expectKept();

    // The same submission sends the exact kept request and returns the first receipt: the form closes, says so and the focus lands on the draft.
    const confirmed = await artifactSubmit<GenerateRequest>(owner, generating, artifactForm, artifactCommit("generate_artifact"));
    expect(confirmed.request.postData()).toBe(lostResponse.body);
    expect(confirmed.result).toEqual(lostResult);
    const line = formOutcome(owner, "artifact-generate");
    await expect(line).toHaveText(generated(1));
    await expect(line).toHaveAttribute("role", "status");
    await expect(artifactDraft(owner, 1)).toBeFocused();
    await expect(artifactPanel(owner).getByText(formUnknown, { exact: true })).toHaveCount(0);
    await expect(opener).toHaveCount(1);
    await expect(opener).toHaveAttribute("aria-expanded", "false");

    // The original request still returns its receipt and writes nothing twice: one draft for everyone.
    const repeated = await replay(owner, lostResponse.request, lostBody);
    expect(repeated.ok, repeated.text).toBe(true);
    expect(JSON.parse(repeated.text)).toEqual(lostResult);
    for (const page of [owner, consultant]) {
      const final = await reloadArtifacts<ArtifactsRead>(page);
      expect(final.drafts.map(draft => draft.version)).toEqual([1]);
      expect(final.generated_version).toBe(1);
      await expect(artifactPanel(page).locator("#artifact-drafts > li")).toHaveCount(1);
    }
  } finally {
    await fixture.close();
  }
});
