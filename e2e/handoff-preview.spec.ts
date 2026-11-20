import { createHash, randomUUID } from "node:crypto";
import { expect, test } from "@playwright/test";
import type { Page, Response } from "@playwright/test";
import {
  areaRoot, artifactPanel, artifactSummary, artifactsRead, cliLive, conceptMaterialChoice, correctMeaning, countPosts, createConcept, endKey, escape, expectFieldProblems, expectHandoffPreviewReads, form, formOpener, generatePrd,
  handoffForm, handoffPanel, handoffPreview, handoffPreviewPending, handoffRead, kinds, live, loseNextResponse, noLeaks, notSubmitted, officializedWithPremise, onlyIds, openArtifacts, openConcepts, openHandoff, probe,
  readAgainApplied, readyHandoff, recordLink, recordRelation, refusedTopicRead, register, reloadConcepts, reloadHandoff, replay, routes, run, seedTopicAccounts, targetCandidate, topicRevoked,
  settleHandoffPreview, uuid, workbench,
} from "./support";

const handles = ["tracer_owner", "tracer_observer", "tracer_consultant"] as const;
const [OWNER, OBSERVER, CONSULTANT] = handles;
const passwords = [process.env.TRACER_OWNER_PASSWORD, process.env.TRACER_OBSERVER_PASSWORD, process.env.TRACER_CONSULTANT_PASSWORD];
if (!process.env.IDEAPOT_CLI || passwords.some(value => !value)) throw new Error("Set IDEAPOT_CLI and all three TRACER account passwords");

// The handoff wire shapes (crates/wire/src/delivery.rs).
type Meaning = { meaning: number; version: number };
type Item =
  | { kind: "official_record"; official_version: number }
  | { kind: "artifact_draft"; artifact_kind: string; version: number }
  | { kind: "concept"; concept: number; meanings: Meaning[] }
  | { kind: "relation"; relation: number; version: number };
type Candidate = { item: Item; title: string; lineage: string; note: string | null };
type Candidates = { schema_version: number; topic_version: number; read_at_micros: number; items: Candidate[]; records: unknown[]; records_total: number };
type PreviewRequest = { topic_id: string; target: string; purpose: string; items: { item: Item; confirmed: boolean }[] };
type End = { concept: number; meaning: number; recorded_meaning_version: number; current_meaning_version: number };
type Bundle = {
  schema_version: number; format: string; handoff: { target: string; purpose: string }; topic: { title: string; purpose: string; context_version: number };
  allowed_scope: { included: string[]; grants_write: boolean; grants_execution: boolean; recallable: boolean; notice: string }; states_notice: string;
  official_record: {
    official_version: number; wording_version: number; agreed_topic_version: number; wording: string; conditions: string | null; uncertainty: string | null;
    agreement: { state: string; agreed_members: number; since_topic_version: number | null }; client_review: { state: string; official_version: number | null };
    invariants: unknown[]; premises: { number: number; text: string; state: string; depth: number; condition: string | null; evidence: { title: string; version: number }[] }[];
    open_points: { kind: string; text: string; state: string; disputes: string | null }[];
  } | null;
  artifacts: { kind: string; version: number; marking: string; based_on_official_version: number; generated_topic_version: number; body: string; lineage: Record<string, unknown>[] }[];
  concepts: { concept: number; term: string; meanings: { meaning: number; version: number; text: string; sources: unknown[] }[] }[];
  relations: { relation: number; version: number; kind: string; from: End; to: End; condition: string | null }[];
  omissions: { kind: string; count: number }[];
};
type Preview = {
  schema_version: number; topic_version: number; read_at_micros: number; included: { title: string }[]; excluded: { title: string; reason: string }[];
  bundle: Bundle | null; bundle_json: string | null; bundle_sha256: string | null; exportable: boolean;
};
type ArtifactsRead = { topic_version: number; official: { wording: string; conditions: string | null; uncertainty: string | null } | null; drafts: { version: number; standing: string; body: string | null }[] };
type Sent = { payload: { request: PreviewRequest }; response: Response; text: string };

// Exact handoff strings (crates/web/src/{handoff_area,handoff_forms}.rs; the plan's fixed UI wording) and the bundle notices (crates/wire/src/delivery.rs).
const linkName = "Prepare an external handoff";
const heading = "External handoff";
const scopeText = "Choose what an external agent receives for its planning, implementation or review. Only items you select and confirm are included. Being visible to topic members never makes anything shareable outside.";
const boundaryText = "A handoff grants no permission to write to or execute anything in this product. Copies given outside cannot be recalled.";
const previewOnly = "Preview only. Nothing is exported, sent or recorded.";
const confirmName = "Allow external sharing of this item and the lineage listed with it";
const staleBanner = "The topic changed after this preview. Preview again before relying on it.";
const nothingIncluded = "Nothing would be included. See the reasons below.";
const previewFailed = "Not previewed: the preview could not be completed. Preview again.";
const notConfirmed = "Not included: external sharing was not confirmed for this item.";
const changedReason = "Not included: it changed after you chose it. Check it and confirm again.";
const unavailableReason = "Not included: a source was withdrawn or can no longer be read.";
const needOfficial = "Not included: also select and confirm the official record it is based on.";
const needConcepts = "Not included: also select and confirm both related concepts.";
const privateReason = (title: string) => `Not included: ${title} is not shared with every member so it is never shared externally.`;
const notice = "Read-only context for the stated purpose. It grants no permission to write to or execute anything in IdeaPot, and copies cannot be recalled.";
const statesNotice = "Each item keeps its recorded state. Conditional assumptions, if premises and uncertainty are not facts; drafts are not official content; team agreement is not client acceptance.";
const reachedResult = "Meaning corrected. Linked decision context changed.";
// Fixed key sets; the bundle's keys are in declaration order, which is its JSON order.
const candidatesKeys = ["items", "read_at_micros", "records", "records_total", "schema_version", "topic_version"];
const candidateKeys = ["item", "lineage", "note", "title"];
const previewKeys = ["bundle_json", "bundle_sha256", "excluded", "exportable", "included", "read_at_micros", "schema_version", "topic_version"];
const bundleKeys = ["schema_version", "format", "handoff", "topic", "allowed_scope", "states_notice", "official_record", "artifacts", "concepts", "relations", "omissions"];

const result = (page: Page) => handoffPanel(page).locator("section#handoff-result");
const includedRows = (page: Page) => result(page).locator("ul#handoff-included > li");
const excludedRows = (page: Page) => result(page).locator("ul#handoff-excluded > li");
const bundleJson = (page: Page) => handoffPanel(page).locator("pre#handoff-bundle-json");
const shaLine = (page: Page) => handoffPanel(page).locator("#handoff-bundle-sha256");
const contextLine = (page: Page) => handoffPanel(page).locator("#handoff-context-version");
const banner = (page: Page) => handoffPanel(page).locator("#handoff-stale");
/** The choice form's status line: the count of its problems, or a preview the server or the network did not answer. */
const choiceStatus = (page: Page) => handoffPanel(page).getByRole("form", { name: handoffForm, exact: true }).getByRole("alert");
const candidateItem = (page: Page, suffix: string) => handoffPanel(page).locator(`ul#handoff-items > li#handoff-item-${suffix}`);
const selectBox = (page: Page, suffix: string) => handoffPanel(page).locator(`input#handoff-select-${suffix}`);
const confirmBox = (page: Page, suffix: string) => handoffPanel(page).locator(`input#handoff-confirm-${suffix}`);

/** The public-handle suffix of a candidate's DOM ids: never a UUID. */
function suffixOf(item: Item): string {
  if (item.kind === "official_record") return `official-${item.official_version}`;
  if (item.kind === "artifact_draft") return `${item.artifact_kind}-${item.version}`;
  if (item.kind === "concept") return `concept-${item.concept}`;
  return `relation-${item.relation}`;
}

const sha256 = (text: string) => createHash("sha256").update(text, "utf8").digest("hex");
const stripRead = (value: Candidates) => ({ ...value, read_at_micros: 0 });

/** Every handoff server-function answer the page receives, as text (an aborted one is skipped). */
function handoffResponses(page: Page): string[] {
  const texts: string[] = [];
  page.on("response", async response => {
    if (!/read_handoff_candidates|preview_handoff/.test(response.url())) return;
    const text = await response.text().catch(() => null);
    if (text !== null) texts.push(text);
  });
  return texts;
}

/** The handoff section's markup without the topic id (the back link) and the test marker carries no UUID. */
async function noUuidIn(page: Page, allowed: string[]) {
  let html = await handoffPanel(page).innerHTML();
  for (const id of allowed) html = html.split(id).join("");
  expect(html).not.toMatch(uuid);
}

type Choice = { target?: string; purpose?: string; select?: string[]; unselect?: string[]; confirm?: string[]; unconfirm?: string[] };

/** Opens the closed handoff form and changes what `choice` names, without previewing. */
async function choose(page: Page, choice: Choice) {
  const handoff = await form(handoffPanel(page), handoffForm);
  if (choice.target !== undefined) await handoff.getByRole("textbox", { name: "External target", exact: true }).fill(choice.target);
  if (choice.purpose !== undefined) await handoff.getByRole("textbox", { name: "Purpose", exact: true }).fill(choice.purpose);
  for (const suffix of choice.unselect ?? []) await selectBox(page, suffix).uncheck();
  for (const suffix of choice.select ?? []) await selectBox(page, suffix).check();
  for (const suffix of choice.unconfirm ?? []) await confirmBox(page, suffix).uncheck();
  for (const suffix of choice.confirm ?? []) await confirmBox(page, suffix).check();
}

/** Presses "Preview bundle" without waiting for any answer (a refused pre-check sends nothing). */
async function press(page: Page) {
  await (await form(handoffPanel(page), handoffForm)).getByRole("button", { name: "Preview bundle", exact: true }).click();
}

/**
 * Requires a successful preview answer and that the screen shows exactly it: the included titles, each excluded title with its reason, the context
 * version and, when something is included, the JSON text byte for byte with the SHA-256 this test computes over that text. No UUID in the answer.
 */
async function shown(page: Page, sent: Sent, ids: { topic: string; unique: string }): Promise<Preview> {
  expect(sent.response.ok(), sent.text).toBe(true);
  const value = JSON.parse(sent.text) as Preview;
  expect(Object.keys(value).sort()).toEqual(previewKeys);
  // The bundle is exactly the JSON text; the typed form is derived from it here.
  value.bundle = value.bundle_json === null ? null : (JSON.parse(value.bundle_json) as Bundle);
  expect(value.schema_version).toBe(1);
  onlyIds(sent.text, ids.unique, []);
  await expect(result(page)).toBeVisible();
  // The result arrived while no field of the choice was being edited: it takes the focus.
  await expect(result(page)).toBeFocused();
  await expect(contextLine(page)).toHaveText(`Context version: Topic v${value.topic_version}`);
  await expect(includedRows(page)).toHaveText(value.included.map(row => row.title));
  await expect(excludedRows(page)).toHaveCount(value.excluded.length);
  for (const [index, row] of value.excluded.entries()) {
    await expect(excludedRows(page).nth(index)).toContainText(row.title);
    await expect(excludedRows(page).nth(index)).toContainText(row.reason);
  }
  if (value.bundle_json === null) {
    expect([value.bundle, value.bundle_sha256]).toEqual([null, null]);
    expect(value.included).toEqual([]);
    await expect(result(page).getByText(nothingIncluded, { exact: true })).toBeVisible();
    await expect(bundleJson(page)).toHaveCount(0);
    await expect(shaLine(page)).toHaveCount(0);
  } else {
    expect(Object.keys(JSON.parse(value.bundle_json))).toEqual(bundleKeys);
    await expect(result(page).getByRole("heading", { name: "Included", exact: true })).toBeVisible();
    await expect(result(page).getByRole("heading", { name: "Bundle JSON (schema version 1)", exact: true })).toBeVisible();
    await expect(bundleJson(page)).toBeVisible();
    const text = await bundleJson(page).textContent();
    expect(text).toBe(value.bundle_json);
    const digest = sha256(text!);
    expect(value.bundle_sha256).toBe(digest);
    await expect(shaLine(page)).toHaveText(`Bundle SHA-256: ${digest}`);
    await expect(result(page).getByText(nothingIncluded, { exact: true })).toHaveCount(0);
    // No person handle and no time is in the bundle.
    expect(value.bundle_json).not.toContain("tracer_");
    onlyIds(value.bundle_json, ids.unique, []);
  }
  if (value.excluded.length) await expect(result(page).getByRole("heading", { name: "Excluded and why", exact: true })).toBeVisible();
  await expect(banner(page)).toHaveCount(0);
  await expect(choiceStatus(page)).toHaveCount(0);
  await noUuidIn(page, [ids.topic, ids.unique]);
  return value;
}

test("a member chooses, confirms and previews an external handoff: only confirmed, current items with their lineage are included, conditions, if premises and uncertainty keep their states, the bytes and SHA-256 are deterministic, nothing is recorded, and a late or lost answer is recovered by previewing again", async ({ browser }) => {
  test.setTimeout(600_000);
  let ifPremise = "";
  let ifCondition = "";
  const { fixture, claims } = await officializedWithPremise(browser, "handoff-preview", (directory, topic, unique, seeded) => {
    // An If premise P depends on, so the official premise chain carries a conditional assumption with evidence and an if premise.
    ifPremise = `If the pilot folder is shared every team can read it ${unique}`;
    ifCondition = `The folder is shared with every team ${unique}`;
    const premise = workbench(directory, topic, OWNER, { RecordClaim: { body: ifPremise, form: "Claim", state: "If premise", evidence: [], condition: ifCondition, scope: null, review_result: null } }).target_id;
    workbench(directory, topic, OWNER, { RelateClaim: { claim_id: seeded.p, related_claim_id: premise, kind: "Depends on" } });
  });
  try {
    const [owner, , consultant] = fixture.pages;
    const { topic, directory, unique } = fixture;
    const ids = { topic, unique };
    const tag = unique.slice(0, 8);
    const { text } = claims;
    const ownerTexts = handoffResponses(owner);

    // A PRD draft of official version 1, two concepts (the first citing the public pilot log) and a relation between them with a condition.
    const official = (await openArtifacts<ArtifactsRead>(owner, topic)).value.official!;
    expect(official).not.toBeNull();
    const drafted = artifactsRead<ArtifactsRead>(owner, value => value.drafts.length === 1);
    const generated = await generatePrd(owner);
    expect(generated.response.ok(), await generated.response.text()).toBe(true);
    const [draft] = (await drafted).value.drafts;
    expect(draft).toMatchObject({ version: 1, standing: "current" });
    const pilot = `Pilot ${tag}`;
    const team = `Team ${tag}`;
    const pilotMeaning = `A pilot is a bounded trial with every team ${tag}`;
    const teamMeaning = `A team is the people who share one folder ${tag}`;
    const relationCondition = `Only while the pilot folder is shared ${tag}`;
    await openConcepts(owner, topic);
    await createConcept(owner, { term: pilot, text: pilotMeaning, sources: [conceptMaterialChoice(text.material)] });
    await createConcept(owner, { term: team, text: teamMeaning });
    await reloadConcepts(owner);
    await recordRelation(owner, { from: endKey(1, 1, 1), relationType: "depends_on", to: endKey(2, 2, 1), condition: relationCondition });
    const titles = {
      official: "Official record v1", prd: "PRD draft v1", c1: `Concept 1: ${pilot}`, c2: `Concept 2: ${team}`, r1: "Relation 1: Concept 1 meaning 1 depends on Concept 2 meaning 2",
    };

    // The artifact panel's summary has the one link to the handoff screen, a router move inside the frame: the handoff read the frame started on
    // the area's first visit is read again through the header's Read again.
    await openArtifacts<ArtifactsRead>(owner, topic);
    const link = owner.getByRole("link", { name: linkName, exact: true });
    await expect(link).toHaveCount(1);
    await expect(link).toHaveAttribute("href", `/topics/${topic}/handoff`);
    await expect(artifactSummary(owner).getByRole("link", { name: linkName, exact: true })).toHaveCount(1);
    await expect(artifactPanel(owner).getByRole("link", { name: /\(S-\d+\)/ })).toHaveCount(0);
    await link.click();
    await expect(owner).toHaveURL(new RegExp(`/topics/${topic}/handoff$`));
    await readyHandoff(owner);
    const first = await readAgainApplied<Candidates>(owner, handoffPanel(owner), "read_handoff_candidates_reflected");
    const panel = handoffPanel(owner);
    await expect(panel.getByRole("heading", { name: heading, level: 2, exact: true })).toBeVisible();
    await expect(panel.locator("p#handoff-scope")).toHaveText(scopeText);
    await expect(panel.locator("p#handoff-boundary")).toHaveText(boundaryText);
    await expect(panel.locator("p#handoff-preview-only")).toHaveText(previewOnly);
    await expect(panel.getByRole("link", { name: "Back to the artifact drafts", exact: true })).toHaveAttribute("href", `/topics/${topic}/artifacts`);
    await expect(owner.getByRole("link", { name: /\(S-\d+\)|^← / })).toHaveCount(0);
    await expect(formOpener(panel, handoffForm)).toHaveAttribute("aria-expanded", "false");
    await expect(panel.getByRole("form", { name: handoffForm, exact: true })).toHaveCount(0);
    await expect(owner.getByRole("button", { name: /download|copy|send|export/i })).toHaveCount(0);
    await expect(panel.locator("article")).toHaveCount(0);
    await expect(result(owner)).toHaveCount(0);

    // The candidates: every member reads the same list, in fixed order, named by public numbers and versions only.
    expect(Object.keys(first.value).sort()).toEqual(candidatesKeys);
    expect(first.value.schema_version).toBe(1);
    const items = first.value.items;
    for (const candidate of items) expect(Object.keys(candidate).sort()).toEqual(candidateKeys);
    expect(items.map(candidate => [candidate.item, candidate.title, candidate.note])).toEqual([
      [{ kind: "official_record", official_version: 1 }, titles.official, null],
      [{ kind: "artifact_draft", artifact_kind: "prd", version: 1 }, titles.prd, null],
      [{ kind: "concept", concept: 1, meanings: [{ meaning: 1, version: 1 }] }, titles.c1, null],
      [{ kind: "concept", concept: 2, meanings: [{ meaning: 2, version: 1 }] }, titles.c2, null],
      [{ kind: "relation", relation: 1, version: 1 }, titles.r1, null],
    ]);
    expect(items[0].lineage).toMatch(/^Lineage: \d+ premise claims, \d+ evidence materials, \d+ open points$/);
    expect(items[1].lineage).toMatch(/^Lineage: official record v1, \d+ recorded inputs$/);
    expect(items.slice(2).map(candidate => candidate.lineage)).toEqual(["Lineage: 1 sources every member can see", "Lineage: 0 sources every member can see", "Lineage: concepts 1 and 2"]);
    onlyIds(first.text, unique, []);
    const consultantFirst = await openHandoff<Candidates>(consultant, topic);
    expect(stripRead(consultantFirst.value)).toEqual(stripRead(first.value));
    // Previewing must not record anything: the unrelated member's independent stream sees no change from here on.
    await probe(consultant);

    // Every candidate offers its own choice and its own confirmation, described by its title and lineage; nothing is chosen or confirmed for the member.
    await form(panel, handoffForm);
    await expect(panel.getByRole("group", { name: "Items", exact: true })).toBeVisible();
    await expect(panel.locator("ul#handoff-items > li")).toHaveCount(items.length);
    for (const candidate of items) {
      const suffix = suffixOf(candidate.item);
      await expect(candidateItem(owner, suffix).locator(`#handoff-item-${suffix}-title`)).toHaveText(candidate.title);
      await expect(candidateItem(owner, suffix).locator(`#handoff-item-${suffix}-lineage`)).toHaveText(candidate.lineage);
      await expect(selectBox(owner, suffix)).toHaveAccessibleName(candidate.title);
      await expect(confirmBox(owner, suffix)).toHaveAccessibleName(confirmName);
      await expect(confirmBox(owner, suffix)).toHaveAccessibleDescription(`${candidate.title} ${candidate.lineage}`);
      await expect(selectBox(owner, suffix)).not.toBeChecked();
      await expect(confirmBox(owner, suffix)).not.toBeChecked();
      // Nothing can be confirmed before the item is chosen.
      await expect(confirmBox(owner, suffix)).toBeDisabled();
    }

    // The browser refuses what the server would refuse, with the server's words, for every field at once (in field order, the first one focused),
    // and sends nothing.
    const previews = countPosts(owner, "preview_handoff");
    const target = `Implementation agent ${tag}`;
    const purpose = `Plan the pilot rollout ${tag}\nKeep every step reversible ${tag}`;
    const choosing = panel.getByRole("form", { name: handoffForm, exact: true });
    const fields = {
      target: choosing.getByRole("textbox", { name: "External target", exact: true }),
      purpose: choosing.getByRole("textbox", { name: "Purpose", exact: true }),
      items: choosing.getByRole("group", { name: "Items", exact: true }),
    };
    // A group takes the focus at its first usable box.
    const focusOf = { target: fields.target, purpose: fields.purpose, items: selectBox(owner, "official-1") };
    const noItem = "Choose at least one item.";
    const refusals: [Choice, [keyof typeof fields, string][]][] = [
      [{}, [["target", "Enter the external target."], ["purpose", "Enter the purpose."], ["items", noItem]]],
      [{ target: "   " }, [["target", "Enter the external target."], ["purpose", "Enter the purpose."], ["items", noItem]]],
      [{ target: `Implementation\u0007agent ${tag}` }, [["target", "The external target must be one line without control characters."], ["purpose", "Enter the purpose."], ["items", noItem]]],
      [{ target: "x".repeat(201) }, [["target", "The external target is too long (200 characters at most)."], ["purpose", "Enter the purpose."], ["items", noItem]]],
      [{ target }, [["purpose", "Enter the purpose."], ["items", noItem]]],
      [{ purpose: `Plan\u0007the pilot ${tag}` }, [["purpose", "The purpose can't contain control characters."], ["items", noItem]]],
      [{ purpose: "y".repeat(2001) }, [["purpose", "The purpose is too long (2000 characters at most)."], ["items", noItem]]],
      [{ purpose }, [["items", noItem]]],
    ];
    for (const [choice, problems] of refusals) {
      await choose(owner, choice);
      await press(owner);
      await expect(choiceStatus(owner)).toHaveText(notSubmitted(problems.length));
      await expectFieldProblems(problems.map(([field, message]) => [fields[field], message]));
      for (const field of Object.keys(fields) as (keyof typeof fields)[]) {
        if (!problems.some(([invalid]) => invalid === field)) await expect(fields[field]).not.toHaveAttribute("aria-invalid", "true");
      }
      await expect(focusOf[problems[0][0]]).toBeFocused();
    }
    expect(previews()).toBe(0);
    await expect(result(owner)).toHaveCount(0);

    // All five chosen, concept 2 left unconfirmed: the relation then lacks one of its concepts.
    const all = items.map(candidate => suffixOf(candidate.item));
    await choose(owner, { select: all, confirm: ["official-1", "prd-1", "concept-1", "relation-1"] });
    const partialSent = await handoffPreview<PreviewRequest>(owner);
    expect(Object.keys(partialSent.payload.request).sort()).toEqual(["items", "purpose", "target", "topic_id"]);
    expect(partialSent.payload.request).toEqual({ topic_id: topic, target, purpose, items: items.map(candidate => ({ item: candidate.item, confirmed: suffixOf(candidate.item) !== "concept-2" })) });
    const partial = await shown(owner, partialSent, ids);
    expect(partial.topic_version).toBe(first.value.topic_version);
    expect(partial.included).toEqual([{ title: titles.official }, { title: titles.prd }, { title: titles.c1 }]);
    expect(partial.excluded).toEqual([{ title: titles.c2, reason: notConfirmed }, { title: titles.r1, reason: needConcepts }]);
    const bundle = partial.bundle!;
    expect(bundle).toMatchObject({
      schema_version: 1, format: "ideapot.handoff-bundle", handoff: { target, purpose },
      topic: { title: `Officialization handoff-preview ${unique}`, purpose: "Officialize an agreed pilot decision", context_version: first.value.topic_version },
      allowed_scope: { included: ["official-record-v1", "prd-draft-v1", "concept-1"], grants_write: false, grants_execution: false, recallable: false, notice },
      states_notice: statesNotice, relations: [],
    });
    // The official record keeps its conditions, uncertainty and every premise state as recorded: nothing becomes a fact.
    const record = bundle.official_record!;
    expect(record).toMatchObject({
      official_version: 1, wording_version: 1, wording: official.wording, conditions: official.conditions, uncertainty: official.uncertainty,
      agreement: { state: "current", agreed_members: 2 }, client_review: { state: "not_relayed", official_version: null },
    });
    const premise = (body: string) => record.premises.find(entry => entry.text === body);
    expect(premise(text.p)).toMatchObject({ state: "conditional_assumption", condition: text.pCondition });
    expect(premise(text.q)).toMatchObject({ state: "conditional_assumption", condition: text.qCondition, evidence: [{ title: text.material, version: 1 }] });
    expect(premise(ifPremise)).toMatchObject({ state: "if_premise", condition: ifCondition, evidence: [] });
    expect(record.premises.map(entry => entry.state)).not.toContain("verified_fact");
    expect(record.open_points.find(point => point.text === text.u)).toMatchObject({ kind: "conditional_claim", state: "conditional_assumption" });
    // The draft is the stored draft text, still marked a draft and bound to the official version it was based on.
    expect(bundle.artifacts).toHaveLength(1);
    expect(bundle.artifacts[0]).toMatchObject({ kind: "prd", version: 1, marking: "draft", based_on_official_version: 1, body: draft.body });
    for (const entry of bundle.artifacts[0].lineage) expect(Object.keys(entry)).toEqual(["section", "source", "state", "version"]);
    expect(bundle.artifacts[0].lineage.map(entry => entry.source)).toEqual(expect.arrayContaining(["Official wording", "Premise claim", "Evidence"]));
    expect(bundle.concepts).toEqual([{ concept: 1, term: pilot, meanings: [{ meaning: 1, version: 1, text: pilotMeaning, sources: [{ kind: "material", title: text.material, version: 1 }] }] }]);
    // Included and excluded rows differ in words, not only in color.
    await expect(includedRows(owner).first()).toHaveText(titles.official);
    await expect(excludedRows(owner).first()).toContainText(notConfirmed);

    // Any change to the choice removes the result at once: stale bytes are never shown against a changed request.
    await choose(owner, { confirm: ["concept-2"] });
    await expect(result(owner)).toHaveCount(0);
    await expect(bundleJson(owner)).toHaveCount(0);
    const fullSent = await handoffPreview<PreviewRequest>(owner);
    expect(fullSent.payload.request.items.every(entry => entry.confirmed)).toBe(true);
    const full = await shown(owner, fullSent, ids);
    expect(full.included).toEqual(Object.values(titles).map(title => ({ title })));
    expect(full.excluded).toEqual([]);
    expect(full.bundle!.allowed_scope.included).toEqual(["official-record-v1", "prd-draft-v1", "concept-1", "concept-2", "relation-1"]);
    expect(full.bundle!.concepts.map(concept => [concept.concept, concept.term])).toEqual([[1, pilot], [2, team]]);
    expect(full.bundle!.relations).toEqual([{
      relation: 1, version: 1, kind: "depends_on",
      from: { concept: 1, meaning: 1, recorded_meaning_version: 1, current_meaning_version: 1 },
      to: { concept: 2, meaning: 2, recorded_meaning_version: 1, current_meaning_version: 1 },
      condition: relationCondition,
    }]);
    expect([full.bundle!.official_record, full.bundle!.artifacts]).toEqual([bundle.official_record, bundle.artifacts]);

    // A late answer to a request the member has since changed is discarded: the result shown always belongs to the request that produced it.
    const purpose2 = `Review the pilot rollout ${tag}\nKeep every step reversible ${tag}`;
    let release: () => void = () => {};
    const held = new Promise<void>(resolve => { release = resolve; });
    let lateText = "";
    await owner.route("**/*preview_handoff*", async route => {
      const response = await route.fetch();
      lateText = await response.text();
      await held;
      await route.fulfill({ response });
    }, { times: 1 });
    const late = owner.waitForResponse(candidate => candidate.url().includes("preview_handoff"));
    await press(owner);
    await expect(result(owner)).toHaveCount(0);
    await expect(handoffPreviewPending(owner)).toBeVisible();
    await expect.poll(() => lateText).not.toBe("");
    await choose(owner, { purpose: purpose2 });
    // Editing has cleared the pending display, but cannot consume the response still held by the route.
    await expect(handoffPreviewPending(owner)).toHaveCount(0);
    await expectHandoffPreviewReads(owner, 1);
    release();
    expect((JSON.parse((JSON.parse(lateText) as Preview).bundle_json!) as Bundle).handoff.purpose).toBe(purpose);
    // Require the frame's consumption of the released stale response before asserting its result stayed absent.
    await settleHandoffPreview(owner, await late);
    await expect(result(owner)).toHaveCount(0);
    await expect(bundleJson(owner)).toHaveCount(0);
    const changedSent = await handoffPreview<PreviewRequest>(owner);
    expect(changedSent.payload.request).toEqual({ ...fullSent.payload.request, purpose: purpose2 });
    const changed = await shown(owner, changedSent, ids);
    expect(changed.bundle!.handoff).toEqual({ target, purpose: purpose2 });
    expect({ ...changed.bundle!, handoff: full.bundle!.handoff }).toEqual(full.bundle);

    // A lost answer: the preview is a read, so pressing "Preview bundle" again recovers the identical bytes and hash. The choice form says why
    // nothing was previewed, with every input kept.
    const lost = await loseNextResponse(owner, "preview_handoff");
    await press(owner);
    await expect(choiceStatus(owner)).toHaveText(new RegExp(escape(previewFailed)));
    await expect(choosing.getByRole("textbox", { name: "Purpose", exact: true })).toHaveValue(purpose2);
    await expect(result(owner)).toHaveCount(0);
    const dropped = lost();
    expect(dropped.body).toBe(changedSent.response.request().postData());
    const againSent = await handoffPreview<PreviewRequest>(owner);
    expect(againSent.response.request().postData()).toBe(dropped.body);
    const again = await shown(owner, againSent, ids);
    expect((JSON.parse(dropped.text) as Preview).bundle_json).toBe(changed.bundle_json);
    expect([again.bundle_json, again.bundle_sha256]).toEqual([changed.bundle_json, changed.bundle_sha256]);

    // Reading again keeps the result and the choice; the same request gives the same bytes, and the topic version never moved.
    const reloaded = await reloadHandoff<Candidates>(owner);
    expect(stripRead(reloaded)).toEqual(stripRead(first.value));
    expect(await bundleJson(owner).textContent()).toBe(again.bundle_json);
    const afterReload = await shown(owner, await handoffPreview<PreviewRequest>(owner), ids);
    expect([afterReload.bundle_json, afterReload.bundle_sha256, afterReload.topic_version]).toEqual([again.bundle_json, again.bundle_sha256, first.value.topic_version]);
    // The stream's only notification is the connect-time resync: previewing and reloading record nothing.
    expect((await kinds(consultant)).filter(kind => kind !== "resync")).toEqual([]);

    // Positive fence for the probe and the banner: a real change reaches the stream, and the open preview only says it is stale, keeping its bytes; nothing is previewed for the member.
    const before = previews();
    // A registered material is its own stream: the topic version stays, the candidates are simply read again.
    const refetched = handoffRead<Candidates>(owner, value => value.topic_version === first.value.topic_version);
    register(directory, topic, `Handoff fence ${tag}`);
    await expect.poll(() => kinds(consultant), cliLive).toContain("material");
    await expect(banner(owner)).toHaveText(staleBanner, cliLive);
    await expect(banner(owner)).toHaveAttribute("role", "status");
    await refetched;
    expect(await bundleJson(owner).textContent()).toBe(again.bundle_json);
    await expect(shaLine(owner)).toHaveText(`Bundle SHA-256: ${again.bundle_sha256}`);
    expect(previews()).toBe(before);
    for (const suffix of all) await expect(confirmBox(owner, suffix)).toBeChecked();

    // No UUID in any handoff answer or in either screen beyond the topic id of the back link and the test marker.
    expect(ownerTexts.length).toBeGreaterThan(0);
    for (const answer of ownerTexts) onlyIds(answer, unique, []);
    await noUuidIn(owner, [topic, unique]);
    await noUuidIn(consultant, [topic, unique]);
  } finally {
    await fixture.close();
  }
});

test("an Only-me meaning source is never handed off: only its owner sees why it is left out, every other member gets the same bundle bytes with no trace of it, a non-member gets not found, and a draft without its official record or with a withdrawn source is left out with its reason", async ({ browser }) => {
  test.setTimeout(600_000);
  let privateTitle = "";
  let privateBody = "";
  let ownerId = "";
  const { fixture, claims } = await officializedWithPremise(browser, "handoff-private", (directory, topic, unique) => {
    const tag = unique.slice(0, 8);
    privateTitle = `Observer private notes ${tag}`;
    privateBody = `Observer private note body ${tag}`;
    workbench(directory, topic, OBSERVER, { RegisterMaterial: { filename: "private-notes.md", title: privateTitle, body: `# ${privateBody}`, audience: "Only me", original_location: null, source_revision: null, authored_at_micros: null } });
    ownerId = seedTopicAccounts(directory, `handoff-private-outside-${unique}`, {
      owner: OWNER, title: `Handoff outside ${unique}`, purpose: "Keep a topic apart", members: [CONSULTANT], related: [{ handle: OWNER, reason: `Owns the outside topic ${unique}` }],
    }).accountId(OWNER);
  });
  try {
    const [owner, observer, consultant] = fixture.pages;
    const { topic, directory, unique } = fixture;
    const ids = { topic, unique };
    const tag = unique.slice(0, 8);
    const { text } = claims;
    const ownerTexts = handoffResponses(owner);
    const consultantTexts = handoffResponses(consultant);

    // A PRD draft, and the observer's concept whose one meaning cites the observer's Only-me notes and the public pilot log.
    await openArtifacts<ArtifactsRead>(owner, topic);
    const drafted = artifactsRead<ArtifactsRead>(owner, value => value.drafts.length === 1);
    const generated = await generatePrd(owner);
    expect(generated.response.ok(), await generated.response.text()).toBe(true);
    await drafted;
    const term = `Pilot ${tag}`;
    const meaningText = `A pilot is a bounded trial with every team ${tag}`;
    await openConcepts(observer, topic);
    await createConcept(observer, { term, text: meaningText, sources: [conceptMaterialChoice(privateTitle), conceptMaterialChoice(text.material)] });
    // Positive fence: the observer does see the private notes, by title, as a source of the meaning.
    await expect(reloadConcepts(observer).then(read => JSON.stringify(read.concepts))).resolves.toContain(privateTitle);

    // The consultant is no longer a member: the frame's one refusal on the handoff address, the same answer as for a topic that does not exist,
    // with nothing of the topic.
    run(["admin", "topic-member", "remove", "--topic", topic, "--actor-id", ownerId, "--member-handle", CONSULTANT]);
    const nowhere = randomUUID();
    expect(await refusedTopicRead(consultant, routes.handoff(topic), topic)).toBe(await refusedTopicRead(consultant, routes.handoff(nowhere), nowhere));
    await refusedTopicRead(consultant, routes.handoff(topic), topic);
    await expect(consultant.locator("ul#handoff-items")).toHaveCount(0);

    // Every member reads the same candidates; the concept's lineage counts only what every member can see.
    const observerRead = await openHandoff<Candidates>(observer, topic);
    const ownerRead = await openHandoff<Candidates>(owner, topic);
    expect(stripRead(observerRead.value)).toEqual(stripRead(ownerRead.value));
    // The concept rests on a source that is not written for every member: nobody is offered it, and nothing of it is counted.
    expect(ownerRead.value.items.map(candidate => candidate.title)).toEqual(["Official record v1", "PRD draft v1"]);
    for (const read of [observerRead, ownerRead]) expect(read.text).not.toContain(term);
    for (const read of [observerRead, ownerRead]) for (const secret of [privateTitle, privateBody, "Only me"]) expect(read.text).not.toContain(secret);

    // The owner of the notes previews the official record and the concept: the concept is included without the private source, and only they see why.
    const target = `Implementation agent ${tag}`;
    const purpose = `Plan the pilot rollout ${tag}`;
    const choice: Choice = { target, purpose, select: ["official-1"], confirm: ["official-1"] };
    await choose(observer, choice);
    const observerSent = await handoffPreview<PreviewRequest>(observer);
    const observerSees = await shown(observer, observerSent, ids);
    expect(observerSees.included).toEqual([{ title: "Official record v1" }]);
    // Only the owner of the notes is told, once, titled by the source itself.
    expect(observerSees.excluded).toEqual([{ title: privateTitle, reason: privateReason(privateTitle) }]);
    await expect(excludedRows(observer).first()).toContainText(privateReason(privateTitle));
    expect(observerSees.bundle!.concepts).toEqual([]);
    expect(observerSees.bundle_json).not.toContain(term);
    expect(observerSees.bundle_json).not.toContain(privateTitle);
    await expect(bundleJson(observer)).not.toContainText(privateTitle);
    await expect(result(observer).locator("ul#handoff-included")).not.toContainText(privateTitle);
    await expect(handoffPanel(observer).locator("ul#handoff-items")).not.toContainText(privateTitle);
    for (const secret of [privateBody]) expect(observerSent.text).not.toContain(secret);

    // Another member sends the same request and gets the same bytes and hash, with no row, title, count or placeholder of the private source.
    await choose(owner, choice);
    const ownerSent = await handoffPreview<PreviewRequest>(owner);
    expect(ownerSent.payload.request).toEqual(observerSent.payload.request);
    const ownerSees = await shown(owner, ownerSent, ids);
    expect(ownerSees.included).toEqual(observerSees.included);
    expect(ownerSees.excluded).toEqual([]);
    await expect(excludedRows(owner)).toHaveCount(0);
    expect([ownerSees.bundle_json, ownerSees.bundle_sha256]).toEqual([observerSees.bundle_json, observerSees.bundle_sha256]);
    for (const secret of [privateTitle, privateBody, "Only me"]) expect(ownerSent.text).not.toContain(secret);
    await noLeaks(owner, [privateTitle, privateBody, "Only me"]);

    // The non-member's replay of the exact request is the same `not found` as one for an unknown topic, with nothing of the topic in it.
    const outsider = await replay(consultant, observerSent.response.request(), observerSent.payload);
    const unknownTopic = await replay(consultant, observerSent.response.request(), { request: { ...observerSent.payload.request, topic_id: randomUUID() } });
    expect(outsider.ok).toBe(false);
    expect(outsider.text).toContain("not found");
    expect(outsider).toEqual(unknownTopic);
    const topicSecrets = [privateTitle, privateBody, term, meaningText, observerSees.bundle_sha256!, observerSees.bundle!.official_record!.wording];
    for (const secret of topicSecrets) expect(outsider.text).not.toContain(secret);
    await noLeaks(consultant, topicSecrets);
    for (const answer of consultantTexts) for (const secret of topicSecrets) expect(answer).not.toContain(secret);

    // A request that names the hidden concept is the one Invalid, the same as one naming a concept that does not exist.
    const hiddenItem = (concept: number): { item: Item; confirmed: boolean } => ({ item: { kind: "concept", concept, meanings: [{ meaning: concept, version: 1 }] }, confirmed: true });
    const named = await replay(owner, ownerSent.response.request(), { request: { ...ownerSent.payload.request, items: [...ownerSent.payload.request.items, hiddenItem(1)] } });
    const missing = await replay(owner, ownerSent.response.request(), { request: { ...ownerSent.payload.request, items: [...ownerSent.payload.request.items, hiddenItem(9)] } });
    expect(named.ok).toBe(false);
    expect(named.text).toContain("The selection changed. Reload the handoff and choose again.");
    expect(named).toEqual(missing);
    expect(named.text).not.toContain(term);

    // A draft without the official record it is based on: nothing would be included, and there are no bytes.
    await choose(owner, { unselect: ["official-1"], select: ["prd-1"], confirm: ["prd-1"] });
    await expect(result(owner)).toHaveCount(0);
    const lineageSent = await handoffPreview<PreviewRequest>(owner);
    expect(lineageSent.payload.request.items).toEqual([{ item: { kind: "artifact_draft", artifact_kind: "prd", version: 1 }, confirmed: true }]);
    const lineage = await shown(owner, lineageSent, ids);
    expect(lineage.excluded).toEqual([{ title: "PRD draft v1", reason: needOfficial }]);

    // The public evidence the draft cites is withdrawn: the open screen marks the draft live, and previewing it again leaves it out as unavailable.
    const marked = handoffRead<Candidates>(owner, value => value.items.find(candidate => candidate.title === "PRD draft v1")?.note === "Source unavailable");
    workbench(directory, topic, OWNER, { WithdrawMaterial: { material_id: claims.material, reason: `The pilot log was withdrawn ${tag}` } });
    await marked;
    await expect(handoffPanel(owner).locator("#handoff-item-prd-1-note")).toHaveText("Source unavailable", cliLive);
    await expect(banner(owner)).toHaveText(staleBanner);
    await expect(selectBox(owner, "prd-1")).toBeChecked();
    await expect(confirmBox(owner, "prd-1")).toBeChecked();
    const withdrawn = await shown(owner, await handoffPreview<PreviewRequest>(owner), ids);
    expect(withdrawn.excluded).toEqual([{ title: "PRD draft v1", reason: unavailableReason }]);
    expect(withdrawn.bundle_json).toBeNull();

    for (const answer of ownerTexts) {
      onlyIds(answer, unique, []);
      for (const secret of [privateTitle, privateBody, "Only me"]) expect(answer).not.toContain(secret);
    }
    await noLeaks(owner, [privateTitle, privateBody, "Only me"]);
  } finally {
    await fixture.close();
  }
});

test("after a preview, another member's meaning correction that reopens the official record shows only a stale banner; previewing again leaves the changed concept out as stale with the reconsideration state, confirming it again takes its new version, and a removed member's retained result disappears", async ({ browser }) => {
  test.setTimeout(600_000);
  let ownerId = "";
  const { fixture, claims } = await officializedWithPremise(browser, "handoff-stale", (directory, _topic, unique) => {
    ownerId = seedTopicAccounts(directory, `handoff-stale-outside-${unique}`, {
      owner: OWNER, title: `Handoff outside ${unique}`, purpose: "Keep a topic apart", members: [CONSULTANT], related: [{ handle: OWNER, reason: `Owns the outside topic ${unique}` }],
    }).accountId(OWNER);
  });
  try {
    const [owner, observer, consultant] = fixture.pages;
    const { topic, unique } = fixture;
    const ids = { topic, unique };
    const tag = unique.slice(0, 8);
    const { text } = claims;

    // Two concepts; the first meaning is linked to the official record and its premise P, so correcting it reaches the decision.
    const log = `Decision log ${tag}`;
    const folder = `Team folder ${tag}`;
    const logMeaning = `A decision log is the record of every decision ${tag}`;
    const folderMeaning = `A team folder is where each team keeps its notes ${tag}`;
    await openConcepts(owner, topic);
    await createConcept(owner, { term: log, text: logMeaning });
    await createConcept(owner, { term: folder, text: folderMeaning });
    const linking = await reloadConcepts(owner);
    await recordLink(owner, { meaning: endKey(1, 1, 1), target: targetCandidate(linking, "claim", text.p).key });
    await recordLink(owner, { meaning: endKey(1, 1, 1), target: targetCandidate(linking, "official").key });
    const titles = { official: "Official record v1", c1: `Concept 1: ${log}`, c2: `Concept 2: ${folder}` };

    // The owner and the consultant preview the same choice and see the same bytes.
    const choice: Choice = { target: `Review agent ${tag}`, purpose: `Review the decision log ${tag}`, select: ["official-1", "concept-1", "concept-2"], confirm: ["official-1", "concept-1", "concept-2"] };
    const opened = await openHandoff<Candidates>(owner, topic);
    await openHandoff<Candidates>(consultant, topic);
    await choose(owner, choice);
    await choose(consultant, choice);
    const ownerFirst = await shown(owner, await handoffPreview<PreviewRequest>(owner), ids);
    const consultantSent = await handoffPreview<PreviewRequest>(consultant);
    const consultantFirst = await shown(consultant, consultantSent, ids);
    expect(ownerFirst.topic_version).toBe(opened.value.topic_version);
    expect(ownerFirst.included).toEqual([{ title: titles.official }, { title: titles.c1 }, { title: titles.c2 }]);
    expect([consultantFirst.bundle_json, consultantFirst.bundle_sha256]).toEqual([ownerFirst.bundle_json, ownerFirst.bundle_sha256]);
    expect(ownerFirst.bundle!.official_record!.agreement.state).toBe("current");
    expect(ownerFirst.bundle!.concepts[0].meanings).toEqual([{ meaning: 1, version: 1, text: logMeaning, sources: [] }]);

    // The observer corrects meaning 1 on S-06: the topic moves and reconsideration 1 opens in the same commit.
    let previews = 0;
    owner.on("request", request => { if (request.url().includes("preview_handoff")) previews += 1; });
    const refetched = handoffRead<Candidates>(owner, value => value.items.some(candidate => candidate.item.kind === "concept" && candidate.item.concept === 1 && candidate.item.meanings[0]?.version === 2));
    const corrected = `A decision log is the record of every decision and its rejected options ${tag}`;
    await openConcepts(observer, topic);
    await correctMeaning(observer, 1, { text: corrected, reason: `The log also keeps the rejected options ${tag}` }, reachedResult);

    // Both open previews only say they are stale: their bytes stay and nothing is requested again for the member.
    for (const page of [owner, consultant]) {
      await expect(banner(page)).toHaveText(staleBanner, live);
      await expect(banner(page)).toHaveAttribute("role", "status");
    }
    const moved = (await refetched).value;
    expect(moved.topic_version).toBeGreaterThan(ownerFirst.topic_version);
    expect(await bundleJson(owner).textContent()).toBe(ownerFirst.bundle_json);
    expect(await bundleJson(consultant).textContent()).toBe(consultantFirst.bundle_json);
    await expect(shaLine(owner)).toHaveText(`Bundle SHA-256: ${ownerFirst.bundle_sha256}`);
    expect(previews).toBe(0);
    // The changed concept stays chosen as it was confirmed, but its confirmation is gone: confirming is never automatic.
    await expect(selectBox(owner, "concept-1")).toBeChecked();
    await expect(confirmBox(owner, "concept-1")).not.toBeChecked();
    await expect(confirmBox(owner, "concept-2")).toBeChecked();
    await expect(confirmBox(owner, "official-1")).toBeChecked();

    // Previewing again: the corrected concept is left out as stale, the official record keeps its reconsideration state, and the banner is gone.
    const staleSent = await handoffPreview<PreviewRequest>(owner);
    expect(staleSent.payload.request.items).toEqual([
      { item: { kind: "official_record", official_version: 1 }, confirmed: true },
      { item: { kind: "concept", concept: 1, meanings: [{ meaning: 1, version: 1 }] }, confirmed: false },
      { item: { kind: "concept", concept: 2, meanings: [{ meaning: 2, version: 1 }] }, confirmed: true },
    ]);
    const stale = await shown(owner, staleSent, ids);
    expect(stale.topic_version).toBe(moved.topic_version);
    expect(stale.included).toEqual([{ title: titles.official }, { title: titles.c2 }]);
    expect(stale.excluded).toEqual([{ title: titles.c1, reason: changedReason }]);
    expect(stale.bundle!.official_record!.agreement).toMatchObject({ state: "under_reconsideration", since_topic_version: moved.topic_version });
    expect(stale.bundle!.official_record!.wording).toBe(ownerFirst.bundle!.official_record!.wording);
    expect(stale.bundle!.allowed_scope.included).toEqual(["official-record-v1", "concept-2"]);
    expect(stale.bundle!.concepts.map(concept => concept.concept)).toEqual([2]);
    for (const meaning of [logMeaning, corrected]) expect(stale.bundle_json).not.toContain(meaning);

    // Confirming it again takes the version the member now sees.
    await choose(owner, { confirm: ["concept-1"] });
    await expect(result(owner)).toHaveCount(0);
    const reconfirmedSent = await handoffPreview<PreviewRequest>(owner);
    expect(reconfirmedSent.payload.request.items[1]).toEqual({ item: { kind: "concept", concept: 1, meanings: [{ meaning: 1, version: 2 }] }, confirmed: true });
    const reconfirmed = await shown(owner, reconfirmedSent, ids);
    expect(reconfirmed.excluded).toEqual([]);
    expect(reconfirmed.bundle!.concepts[0]).toEqual({ concept: 1, term: log, meanings: [{ meaning: 1, version: 2, text: corrected, sources: [] }] });

    // The consultant is removed: the retained result, its bytes and the candidates leave the screen at once; the same request is now `not found`.
    const wording = ownerFirst.bundle!.official_record!.wording;
    await expect(bundleJson(consultant)).toBeVisible();
    run(["admin", "topic-member", "remove", "--topic", topic, "--actor-id", ownerId, "--member-handle", CONSULTANT]);
    await expect(topicRevoked(consultant)).toBeVisible(cliLive);
    await expect(areaRoot(consultant, "artifacts")).toHaveCount(0);
    for (const gone of ["section#handoff-result", "pre#handoff-bundle-json", "#handoff-bundle-sha256", "ul#handoff-items", "#handoff-stale"]) await expect(consultant.locator(gone)).toHaveCount(0);
    await noLeaks(consultant, [wording, log, folder, logMeaning, folderMeaning, corrected, consultantFirst.bundle_sha256!]);
    const revoked = await replay(consultant, consultantSent.response.request(), consultantSent.payload);
    const unknownTopic = await replay(consultant, consultantSent.response.request(), { request: { ...consultantSent.payload.request, topic_id: randomUUID() } });
    expect(revoked.ok).toBe(false);
    expect(revoked.text).toContain("not found");
    expect(revoked).toEqual(unknownTopic);
    // The owner is unaffected and still previews.
    await expect(bundleJson(owner)).toBeVisible();
  } finally {
    await fixture.close();
  }
});
