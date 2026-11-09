import { randomUUID } from "node:crypto";
import { expect, test } from "@playwright/test";
import type { Locator, Page, Request } from "@playwright/test";
import {
  cliLive, commandId, conceptMaterialChoice, conceptStatementChoice, conceptsPanel, conceptsReadBody, conflict, duplicateLink, correctLink, correctRelation, createConcept, disclosure, duplicateRelation,
  endKey, events, fillLink, fillRelation, fillRetraction, linkItem, live, loseNextResponse, noLeaks, openClientRelay, openConcepts, openMembersFixture, officialTopic, poseClientQuestion, probe, recordClientAnswer, recordLink,
  recordRelation, register, relationConflict, relationItem, relationWarning, relationsHeading, relationsNote, relationsPanel, reloadConcepts, replayText, retractLink, retractRelation,
  retractedRelation, run, seedMembersTopic, selfRelation, signInMembers, targetKey, targetUnavailable, utcDay, uuid, workbench, noRelations,
} from "./support";
import type {
  ConceptSourceChoice, ConceptsRead, CorrectLinkRequest, CorrectRelationRequest, LinkResult, MeaningLinkRead, RecordLinkRequest, RecordRelationRequest, RelationRead, RelationResult,
  RetractLinkRequest, RetractRelationRequest, TargetCandidateRead,
} from "./support";

const [OWNER, OBSERVER] = ["tracer_owner", "tracer_observer"] as const;
for (const name of ["IDEAPOT_CLI", "TRACER_OWNER_PASSWORD", "TRACER_OBSERVER_PASSWORD", "TRACER_CONSULTANT_PASSWORD"]) {
  if (!process.env[name]) throw new Error("Set IDEAPOT_CLI and all three TRACER account passwords");
}

// The fixed key sets of the relation and link requests, results and reads (crates/wire/src/concept.rs).
const readKeys = ["candidate_snapshot", "concepts", "link_snapshot", "links", "material_candidates", "read_at_micros", "relations", "schema_version", "statement_candidates", "target_candidates", "target_snapshot", "topic_version"];
const recordRelationKeys = ["candidate_snapshot", "command_id", "condition", "from", "relation_type", "sources", "to", "topic_id"];
const correctRelationKeys = [...recordRelationKeys, "reason", "relation", "version"].sort();
const retractRelationKeys = ["command_id", "reason", "relation", "topic_id", "version"];
const recordLinkKeys = ["candidate_snapshot", "command_id", "condition", "meaning", "sources", "target", "target_snapshot", "topic_id"];
const correctLinkKeys = [...recordLinkKeys, "link", "link_snapshot", "reason", "version"].sort();
const retractLinkKeys = ["command_id", "link", "link_snapshot", "reason", "topic_id", "version"];
const relationResultKeys = ["cursor", "relation", "version"];
const linkResultKeys = ["cursor", "version"];
const relationVersionKeys = ["condition", "from", "reason", "recorded_by", "relation_type", "sources", "to", "version"];
const linkVersionKeys = ["condition", "meaning", "reason", "recorded_by", "sources", "target", "version"];
const targetKeys = ["changed", "condition", "current_version", "epistemic_state", "handle", "kind", "recorded_version", "standing", "superseded", "text", "uncertainty"];
const notificationKeys = ["cursor", "kind", "schema_version", "topic_id"];

const formerMember = "a former member";
// The screen's recovery wording per command (crates/web/src/concept/relations.rs).
const recovery = {
  recordRelation: { unknown: "Outcome unknown. Retry recording the relation to confirm it before recording another.", button: "Retry recording the relation to confirm", reason: "Retry recording the relation to confirm sends your earlier request unchanged; it cannot record a second relation." },
  correctRelation: { unknown: "Outcome unknown. Retry correcting the relation to confirm it before correcting again.", button: "Retry correcting the relation to confirm", reason: "Retry correcting the relation to confirm sends your earlier request unchanged; it cannot record a second correction." },
  retractRelation: { unknown: "Outcome unknown. Retry retracting the relation to confirm it before retracting again.", button: "Retry retracting the relation to confirm", reason: "Retry retracting the relation to confirm sends your earlier request unchanged; it cannot record a second retraction." },
  recordLink: { unknown: "Outcome unknown. Retry linking the meaning to confirm it before linking another.", button: "Retry linking the meaning to confirm", reason: "Retry linking the meaning to confirm sends your earlier request unchanged; it cannot record a second link." },
  correctLink: { unknown: "Outcome unknown. Retry correcting the link to confirm it before correcting again.", button: "Retry correcting the link to confirm", reason: "Retry correcting the link to confirm sends your earlier request unchanged; it cannot record a second correction." },
  retractLink: { unknown: "Outcome unknown. Retry retracting the link to confirm it before retracting again.", button: "Retry retracting the link to confirm", reason: "Retry retracting the link to confirm sends your earlier request unchanged; it cannot record a second retraction." },
} as const;

/** How many content-free `concept` notifications of `topic` the page's probe has seen. */
const conceptEvents = async (page: Page, topic: string) => (await events(page)).filter(entry => entry.notification.kind === "concept" && entry.notification.topic_id === topic).length;

/** The text of the source list a version's definition list shows. */
const sourceLines = (locator: Locator) => locator.locator("dd ul > li");

/** The target candidate of `kind` whose text is `text` (any text when omitted). */
function candidateOf(read: ConceptsRead, kind: TargetCandidateRead["kind"], text?: string): TargetCandidateRead {
  const found = read.target_candidates.find(entry => entry.kind === kind && (text === undefined || entry.text === text));
  expect(found, `${kind} candidate ${text ?? ""}`).toBeDefined();
  return found!;
}
const keyOf = (candidate: TargetCandidateRead) => targetKey(candidate.kind, candidate.handle, candidate.version);
const choiceOf = (candidate: TargetCandidateRead) => ({ kind: candidate.kind, handle: candidate.handle, version: candidate.version });

/** The request body's sources of the materials named by `titles` (in candidate-number order), then the statements named by `statements`. */
function chosen(read: ConceptsRead, titles: string[], statements: number[] = []): ConceptSourceChoice[] {
  const materials = titles.map(title => read.material_candidates.find(entry => entry.title === title)!).sort((a, b) => a.handle - b.handle).map((entry): ConceptSourceChoice => ({ kind: "material", handle: entry.handle, version: entry.version }));
  return [...materials, ...statements.map((statement): ConceptSourceChoice => ({ kind: "statement", handle: statement, version: read.statement_candidates.find(entry => entry.statement === statement)!.version }))];
}

/** A copy of the raw posted body `body` (`{ request }`) with a new command id and the given changes. */
function reissue(body: string, change: Record<string, unknown> = {}): string {
  const posted: { request: Record<string, unknown> } = JSON.parse(body);
  return JSON.stringify({ request: { ...posted.request, command_id: randomUUID(), ...change } });
}

/** The page's S-06 DOM without the topic id its link hrefs carry (the only identifier the screen may hold) and without the test's own UUID-shaped text. */
async function panelHtml(page: Page, topic: string, ...own: string[]) {
  return own.reduce((html, text) => html.split(text).join(""), (await conceptsPanel(page).innerHTML()).split(topic).join("")).replace(/data-reflected-cursor="[^"]*"/g, "");
}

/**
 * Loses the response of the command `trigger` sends to `endpoint` (the server commits), then proves the recovery: the form is gone while the outcome is
 * unknown, the alert and the recovery action stay through a live update and a Reload, and sending the recovery resends the byte-identical request and
 * gets the first receipt, with no second record. Returns the lost body and receipt.
 */
async function lostThenRecovered<R extends object>(
  page: Page,
  scope: Locator,
  config: { id: string; endpoint: string; wording: { unknown: string; button: string; reason: string }; form: string; formAfter?: number; result: string; keys: string[]; trigger: () => Promise<void>; between?: () => Promise<void> },
): Promise<{ body: string; receipt: R; request: Request }> {
  const lost = await loseNextResponse(page, config.endpoint);
  await config.trigger();
  const error = scope.locator(`#${config.id}-error`);
  await expect(error).toHaveText(config.wording.unknown);
  await expect(error).toHaveAttribute("role", "alert");
  const lostResponse = lost();
  const receipt = JSON.parse(lostResponse.text) as R;
  expect(Object.keys(receipt).sort()).toEqual(config.keys);
  if (config.between) await config.between();
  const retry = scope.getByRole("button", { name: config.wording.button, exact: true });
  await expect(retry).toHaveAttribute("id", `${config.id}-recovery`);
  await expect(retry).toHaveAccessibleDescription(config.wording.reason);
  await expect(retry).toBeEnabled();
  await expect(disclosure(scope, config.form)).toHaveCount(0);
  await reloadConcepts(page);
  await expect(retry).toBeVisible();
  await expect(error).toHaveText(config.wording.unknown);
  await expect(disclosure(scope, config.form)).toHaveCount(0);
  const [confirmed] = await Promise.all([
    page.waitForResponse(candidate => candidate.request().method() === "POST" && candidate.url().includes(config.endpoint)),
    retry.click(),
  ]);
  expect(confirmed.ok(), await confirmed.text()).toBe(true);
  expect(confirmed.request().postData()).toBe(lostResponse.body);
  expect(await confirmed.json()).toEqual(receipt);
  const line = scope.locator(`#${config.id}-result`);
  await expect(line).toHaveText(config.result);
  await expect(line).toHaveAttribute("role", "status");
  await expect(line).toBeFocused();
  await expect(retry).toHaveCount(0);
  await expect(error).toHaveCount(0);
  await expect(disclosure(scope, config.form)).toHaveCount(config.formAfter ?? 1);
  const repeated = await replayText(page, lostResponse.request, lostResponse.body);
  expect(repeated.ok, repeated.text).toBe(true);
  expect(JSON.parse(repeated.text)).toEqual(receipt);
  return { body: lostResponse.body, receipt, request: lostResponse.request };
}

test("two independent meanings get a conditional directed relation and links to a claim, the decision, the official record and a client statement; targets move on, histories and reasons stay, and nothing is inferred", async ({ browser }) => {
  test.setTimeout(900_000);
  const fixture = await openMembersFixture(browser, "relations");
  try {
    const [owner, observer] = fixture.pages;
    const { directory, unique, tag } = fixture;
    // An official topic: decision wording v1 agreed by both related members and officialized; every member's page is signed in.
    const official = await officialTopic(directory, unique, fixture.pages);
    const { topic } = official;
    const claimAText = `Accounts are billing entities ${tag}`;
    const claimACondition = `Only for paying customers ${tag}`;
    const claimBText = `Orders are never deleted ${tag}`;
    const claimA = workbench(directory, topic, OWNER, { RecordClaim: { body: claimAText, form: "Claim", state: "Conditional assumption", evidence: [], condition: claimACondition, scope: null, review_result: null } }).target_id;
    workbench(directory, topic, OBSERVER, { RecordClaim: { body: claimBText, form: "Claim", state: "Uncertainty", evidence: [], condition: null, scope: null, review_result: null } });
    // One client statement any member may cite and link.
    const quote = `The billing accounts matter first ${tag}.`;
    await openClientRelay(owner, topic);
    await poseClientQuestion(owner, `Which accounts matter first ${tag}?`);
    await recordClientAnswer(owner, 1, { quote, speaker: `Ms. Han ${tag}`, channel: "email", date: utcDay(-1) });

    const opened = await openConcepts(owner, topic);
    await openConcepts(observer, topic);
    await probe(observer);
    expect(Object.keys(opened.value).sort()).toEqual(readKeys);
    expect(opened.value).toMatchObject({ concepts: [], relations: [], links: [] });
    // Five targets, each as it stands: two claims (a conditional assumption with its condition and an uncertainty), the decision, the official record and the statement.
    expect(opened.value.target_candidates.map(entry => entry.kind).sort()).toEqual(["claim", "claim", "decision", "official", "statement"]);
    expect(candidateOf(opened.value, "claim", claimAText)).toMatchObject({ epistemic_state: "Conditional assumption", condition: claimACondition });
    expect(candidateOf(opened.value, "claim", claimBText)).toMatchObject({ epistemic_state: "Uncertainty", condition: null });
    expect(candidateOf(opened.value, "decision")).toMatchObject({ handle: 0, version: 1, text: official.wording, standing: null });
    expect(candidateOf(opened.value, "official")).toMatchObject({ handle: 0, version: 1, standing: "Current" });
    expect(candidateOf(opened.value, "statement")).toMatchObject({ handle: 1, version: 1, text: quote });
    for (const number of [opened.value.link_snapshot, opened.value.target_snapshot]) expect(Number.isSafeInteger(number)).toBe(true);

    // The section opens with its heading, note and empty public state; no link text, list, count or placeholder exists.
    for (const page of [owner, observer]) {
      await expect(relationsPanel(page).getByRole("heading", { name: relationsHeading, exact: true, level: 2 })).toBeVisible();
      await expect(relationsPanel(page).locator("#relations-links-note")).toHaveText(relationsNote);
      await expect(relationsPanel(page).locator("#relations-none")).toHaveText(noRelations);
      await expect(relationsPanel(page).locator("ol#link-list")).toHaveCount(0);
      await expect(relationsPanel(page).getByText(/no links|0 links|links? (recorded|found)/i)).toHaveCount(0);
    }
    // Every form is a closed disclosure with the public-sharing warning right before its save action.
    const closedForm = disclosure(relationsPanel(owner), "Record relation");
    await expect(closedForm).toHaveCount(1);
    expect(await closedForm.evaluate(element => (element as HTMLDetailsElement).open)).toBe(false);

    // Two independent concepts of different recorders.
    const textA = `An account is the party that is billed ${tag}`;
    const textB = `An order is a purchase ${tag}`;
    await createConcept(owner, { term: "Account", text: textA });
    await createConcept(observer, { term: "Order", text: textB });
    await expect(relationsPanel(owner)).toBeVisible();
    await expect(conceptsPanel(owner).locator("li#meaning-2")).toBeVisible(live);
    await expect(conceptsPanel(observer).locator("li#meaning-1")).toBeVisible(live);
    const ends = { from: endKey(1, 1, 1), to: endKey(2, 2, 1) };

    // The browser refuses the same input as the server and sends nothing: no choice, a meaning related to itself, raw control characters at the edges and an overlong condition.
    let posted = 0;
    const count = (request: Request) => { if (request.method() === "POST" && request.url().includes("record_relation")) posted += 1; };
    owner.on("request", count);
    const draft = await fillRelation(relationsPanel(owner), "Record relation", {});
    const save = draft.getByRole("button", { name: "Record relation", exact: true });
    await expect(draft.getByText(relationWarning, { exact: true })).toBeVisible();
    await expect(save).toHaveAccessibleDescription(relationWarning);
    await save.click();
    await expect(draft.getByRole("combobox", { name: /^From meaning/ })).toHaveAccessibleDescription("Choose a meaning.");
    await expect(draft.getByRole("combobox", { name: /^Relation type/ })).toHaveAccessibleDescription("Choose a relation type.");
    await draft.getByRole("combobox", { name: /^From meaning/ }).selectOption(ends.from);
    await draft.getByRole("combobox", { name: /^To meaning/ }).selectOption(ends.from);
    await draft.getByRole("combobox", { name: /^Relation type/ }).selectOption("depends_on");
    await save.click();
    await expect(draft.getByRole("combobox", { name: /^To meaning/ })).toHaveAccessibleDescription(selfRelation);
    await draft.getByRole("combobox", { name: /^To meaning/ }).selectOption(ends.to);
    const condition = draft.getByRole("textbox", { name: /^Condition \(optional\)/ });
    await condition.fill("\u0007edge");
    await save.click();
    await expect(condition).toHaveAccessibleDescription("Remove control characters from the condition.");
    await condition.fill("c".repeat(4001));
    await save.click();
    await expect(condition).toHaveAccessibleDescription("Keep the condition to 4000 characters or fewer.");
    expect(posted).toBe(0);
    owner.off("request", count);
    await condition.fill("");

    // The owner records A -> B `depends on` with a condition and a statement source; the same read pins the request.
    const beforeRelation = await reloadConcepts(owner);
    const relationCondition = `Only while billing is monthly ${tag}`;
    const recorded = await recordRelation(owner, { from: ends.from, relationType: "depends_on", to: ends.to, condition: relationCondition, sources: [conceptStatementChoice(1)] });
    expect(Object.keys(recorded.payload.request).sort()).toEqual(recordRelationKeys);
    expect(recorded.payload.request).toEqual({
      command_id: commandId, topic_id: topic, from: { concept: 1, meaning: 1, version: 1 }, to: { concept: 2, meaning: 2, version: 1 }, relation_type: "depends_on",
      condition: relationCondition, candidate_snapshot: beforeRelation.candidate_snapshot, sources: chosen(beforeRelation, [], [1]),
    } satisfies RecordRelationRequest);
    expect(Object.keys(recorded.result).sort()).toEqual(relationResultKeys);
    expect(recorded.result).toMatchObject({ relation: 1, version: 1 });
    await expect(relationItem(observer, 1)).toBeVisible(live);
    const firstRead = await reloadConcepts(observer);
    expect(firstRead.relations).toHaveLength(1);
    const [relation] = firstRead.relations;
    expect(Object.keys(relation.current).sort()).toEqual(relationVersionKeys);
    expect(relation).toEqual({
      relation: 1, recorded_by: OWNER, previous: [], retracted: null,
      current: {
        version: 1, from: { concept: 1, meaning: 1, version: 1 }, to: { concept: 2, meaning: 2, version: 1 }, relation_type: "depends_on", condition: relationCondition, recorded_by: OWNER, reason: null,
        sources: [{ kind: "statement", handle: 1, title: null, version: 1, current_version: 1 }],
      },
    } satisfies RelationRead);
    // The direction is a sentence, and the facts are labelled; the condition is context, never a verified fact; nothing else was created.
    for (const page of [owner, observer]) {
      const row = relationItem(page, 1);
      await expect(row.locator("#relation-1-current-sentence")).toHaveText("Concept 1 “Account” · meaning 1 · version 1 depends on Concept 2 “Order” · meaning 2 · version 1");
      await expect(row.locator("#relation-1-current > dt")).toHaveText(["Relation type", "From meaning", "To meaning", "Condition", "Version", "Recorded by", "Sources"]);
      await expect(row.locator("#relation-1-current > dd").nth(3)).toHaveText(relationCondition);
      await expect(row.locator("#relation-1-current > dd").nth(5)).toHaveText(OWNER);
      await expect(sourceLines(row.locator("#relation-1-current"))).toHaveText(["Statement 1 · Version 1"]);
      await expect(row.locator(":scope > p").first()).toHaveText(`Recorded by ${OWNER}`);
      await expect(relationsPanel(page).locator("ol#relation-list > li")).toHaveCount(1);
      await expect(relationsPanel(page).locator("#relations-none")).toHaveCount(0);
      await expect(relationsPanel(page).locator("ol#link-list")).toHaveCount(0);
    }
    expect(firstRead.links).toEqual([]);
    expect(firstRead.concepts.map(entry => entry.meanings.map(meaning => meaning.current.version))).toEqual([[1], [1]]);

    // The same key is a duplicate, whoever asks and whatever the condition; the reverse direction is a different relation (a cycle shows both direct rows).
    const duplicate = await fillRelation(relationsPanel(observer), "Record relation", { from: ends.from, relationType: "depends_on", to: ends.to, condition: "A different condition" });
    await duplicate.getByRole("button", { name: "Record relation", exact: true }).click();
    await expect(relationsPanel(observer).locator("#relation-record-error")).toHaveText(duplicateRelation);
    // The refused form keeps what the observer typed; the reverse relation clears the condition explicitly.
    const reverse = await recordRelation(observer, { from: ends.to, relationType: "depends_on", to: ends.from, condition: "" });
    expect(reverse.result).toMatchObject({ relation: 2, version: 1 });
    await expect(relationItem(owner, 2)).toBeVisible(live);
    await expect(relationItem(owner, 2).locator("#relation-2-current-sentence")).toHaveText("Concept 2 “Order” · meaning 2 · version 1 depends on Concept 1 “Account” · meaning 1 · version 1");
    await expect(relationItem(owner, 2).locator("#relation-2-current > dt")).toHaveText(["Relation type", "From meaning", "To meaning", "Version", "Recorded by"]);
    await expect(relationsPanel(owner).locator("ol#relation-list > li")).toHaveCount(2);

    // Links: the owner links meaning 1 to claim A, the observer meaning 2 to the decision wording, the owner meaning 1 to the official record and the observer meaning 2 to the statement.
    const readyForLinks = await reloadConcepts(owner);
    const claimACandidate = candidateOf(readyForLinks, "claim", claimAText);
    const linkCondition = `While the account is active ${tag}`;
    const linkedClaim = await recordLink(owner, { meaning: ends.from, target: keyOf(claimACandidate), condition: linkCondition });
    expect(Object.keys(linkedClaim.payload.request).sort()).toEqual(recordLinkKeys);
    expect(linkedClaim.payload.request).toEqual({
      command_id: commandId, topic_id: topic, meaning: { concept: 1, meaning: 1, version: 1 }, target: choiceOf(claimACandidate), target_snapshot: readyForLinks.target_snapshot,
      condition: linkCondition, candidate_snapshot: readyForLinks.candidate_snapshot, sources: [],
    } satisfies RecordLinkRequest);
    expect(Object.keys(linkedClaim.result).sort()).toEqual(linkResultKeys);
    expect(linkedClaim.result).toMatchObject({ version: 1 });
    await expect(linkItem(observer, 1)).toBeVisible(live);
    const decisionLink = await recordLink(observer, { meaning: ends.to, target: keyOf(candidateOf(await reloadConcepts(observer), "decision")) });
    expect(decisionLink.result).toMatchObject({ version: 1 });
    await expect(linkItem(owner, 2)).toBeVisible(live);
    await recordLink(owner, { meaning: ends.from, target: keyOf(candidateOf(await reloadConcepts(owner), "official")) });
    await expect(linkItem(observer, 3)).toBeVisible(live);
    await recordLink(observer, { meaning: ends.to, target: keyOf(candidateOf(await reloadConcepts(observer), "statement")) });
    await expect(linkItem(owner, 4)).toBeVisible(live);

    // The same meaning and target is a duplicate link, whoever asks and whatever the condition.
    const repeatedLink = await fillLink(relationsPanel(observer), "Link meaning", { meaning: ends.from, target: keyOf(claimACandidate), condition: "Another condition" });
    await repeatedLink.getByRole("button", { name: "Link meaning", exact: true }).click();
    await expect(relationsPanel(observer).locator("#link-record-error")).toHaveText(duplicateLink);

    const linked = await reloadConcepts(observer);
    expect(linked.links.map(entry => entry.link)).toEqual([1, 2, 3, 4]);
    expect(Object.keys(linked.links[0].current).sort()).toEqual(linkVersionKeys);
    expect(Object.keys(linked.links[0].current.target).sort()).toEqual(targetKeys);
    expect(linked.links.map(entry => [entry.recorded_by, entry.current.meaning.meaning, entry.current.target.kind])).toEqual([[OWNER, 1, "claim"], [OBSERVER, 2, "decision"], [OWNER, 1, "official"], [OBSERVER, 2, "statement"]]);
    // Each target as it stood when linked: a claim keeps its conditional state and condition; the decision its conditions and uncertainty; the official record its standing.
    expect(linked.links[0].current.target).toMatchObject({ handle: claimACandidate.handle, recorded_version: 1, current_version: 1, changed: false, text: claimAText, epistemic_state: "Conditional assumption", condition: claimACondition });
    expect(linked.links[1].current.target).toMatchObject({ handle: 0, recorded_version: 1, changed: false, text: official.wording, condition: `Only reversible operations ${unique}`, uncertainty: `Pilot duration under review ${unique}` });
    expect(linked.links[2].current.target).toMatchObject({ handle: 0, recorded_version: 1, changed: false, standing: "Current" });
    expect(linked.links[3].current.target).toMatchObject({ handle: 1, recorded_version: 1, changed: false, text: quote });
    expect(linked.links[0].current).toMatchObject({ version: 1, condition: linkCondition, reason: null, sources: [] });
    expect(JSON.stringify(linked).split(unique).join("")).not.toMatch(uuid);
    for (const page of [owner, observer]) {
      await expect(linkItem(page, 1).locator("#link-1-current-sentence")).toHaveText(`Concept 1 “Account” · meaning 1 · version 1 links to claim ${claimACandidate.handle}`);
      await expect(linkItem(page, 2).locator("#link-2-current-sentence")).toHaveText("Concept 2 “Order” · meaning 2 · version 1 links to the decision wording");
      await expect(linkItem(page, 3).locator("#link-3-current-sentence")).toHaveText("Concept 1 “Account” · meaning 1 · version 1 links to the official record");
      await expect(linkItem(page, 4).locator("#link-4-current-sentence")).toHaveText("Concept 2 “Order” · meaning 2 · version 1 links to client statement 1");
      await expect(linkItem(page, 1).locator("#link-1-current-target > dt")).toHaveText(["Recorded version", "Current version", "Target text", "Claim state", "Condition"]);
      await expect(linkItem(page, 1).locator("#link-1-current-target > dd").nth(2)).toHaveText(claimAText);
      await expect(linkItem(page, 1).locator("#link-1-current-target > dd").nth(3)).toHaveText("Conditional assumption");
      await expect(linkItem(page, 1).locator("#link-1-current-target > dd").nth(4)).toHaveText(claimACondition);
      await expect(linkItem(page, 2).locator("#link-2-current-target > dt")).toHaveText(["Recorded version", "Current version", "Target text", "Condition", "Uncertainty"]);
      await expect(linkItem(page, 3).locator("#link-3-current-target > dt")).toHaveText(["Recorded version", "Current version", "Target text", "Condition", "Uncertainty", "Standing"]);
      await expect(linkItem(page, 1).locator("#link-1-current-changed")).toHaveCount(0);
      await expect(linkItem(page, 1).locator("#link-1-current > dt").first()).toHaveText("From meaning");
      // Real navigation to the topic and to the client relay: section-level, no id of a claim, member, event or content in any URL or DOM.
      await expect(linkItem(page, 1).locator("#link-1-open")).toHaveAttribute("href", `/topic/${topic}`);
      await expect(linkItem(page, 4).locator("#link-4-open")).toHaveAttribute("href", `/topics/${topic}/client-relay`);
      expect(await panelHtml(page, topic, unique)).not.toMatch(uuid);
    }
    // The shared rows read word for word the same for both members, and nothing was inferred: no further relation, an unchanged decision and official record.
    for (const id of ["#link-1-current", "#link-2-current-target", "#relation-1-current"]) expect(await conceptsPanel(owner).locator(id).innerText()).toBe(await conceptsPanel(observer).locator(id).innerText());
    expect(linked.relations).toHaveLength(2);
    await owner.goto(`/topic/${topic}`);
    await expect(owner.locator("#decision-official-status")).toHaveText(`Official version 1 records decision wording v1 at Topic v${official.topicVersion}. Read it in the Official view of the topic workbench.`, live);

    // The claim moves on: the link keeps the version and state it recorded, and says what the target is now.
    workbench(directory, topic, OWNER, { ReviewClaim: { claim_id: claimA, version: 1, condition: claimACondition, state: "If premise", evidence: [], result: `Checked again ${tag}` } });
    // The observer's open S-06 shows it live on the `claim` notification, without a Reload.
    await expect(linkItem(observer, 1).locator("#link-1-current-changed")).toHaveText("Changed", cliLive);
    await openConcepts(owner, topic);
    const moved = await reloadConcepts(owner);
    expect(moved.links[0].current.target).toMatchObject({ recorded_version: 1, current_version: 2, changed: true, epistemic_state: "Conditional assumption", condition: claimACondition, text: claimAText });
    await expect(linkItem(owner, 1).locator("#link-1-current-changed")).toHaveText("Changed");
    await expect(linkItem(owner, 1).locator("#link-1-current-target > dd").nth(1)).toHaveText("2");
    await expect(linkItem(owner, 1).locator("#link-1-current-target > dd").first()).toHaveText("1");
    // The old target is not offered again as it was, and a candidate set from before the move is a definite conflict.
    expect(candidateOf(moved, "claim", claimAText)).toMatchObject({ version: 2, epistemic_state: "If premise" });
    expect(moved.target_snapshot).not.toBe(linked.target_snapshot);
    const stale = await replayText(owner, linkedClaim.request, reissue(linkedClaim.request.postData()!, { meaning: { concept: 2, meaning: 2, version: 1 }, target: choiceOf(candidateOf(moved, "claim", claimBText)), target_snapshot: linked.target_snapshot }));
    expect(stale.ok, stale.text).toBe(false);
    expect(stale.text).toContain(conflict);

    // The observer corrects relation 1 as a whole with a reason; the first version, its author, condition and source stay.
    const beforeCorrection = await reloadConcepts(observer);
    const correctionReason = `They actually disagree ${tag}`;
    const corrected = await correctRelation(observer, 1, { relationType: "disputes", condition: "", reason: correctionReason });
    expect(Object.keys(corrected.payload.request).sort()).toEqual(correctRelationKeys);
    expect(corrected.payload.request).toEqual({
      command_id: commandId, topic_id: topic, relation: 1, version: 1, from: { concept: 1, meaning: 1, version: 1 }, to: { concept: 2, meaning: 2, version: 1 }, relation_type: "disputes",
      condition: "", reason: correctionReason, candidate_snapshot: beforeCorrection.candidate_snapshot, sources: chosen(beforeCorrection, [], [1]),
    } satisfies CorrectRelationRequest);
    expect(corrected.result).toMatchObject({ relation: 1, version: 2 });
    await expect(relationItem(owner, 1).locator("#relation-1-current-sentence")).toContainText("disputes", live);
    const afterCorrection = await reloadConcepts(owner);
    const history = afterCorrection.relations[0];
    expect(history.recorded_by).toBe(OWNER);
    expect(history.current).toMatchObject({ version: 2, relation_type: "disputes", condition: null, recorded_by: OBSERVER, reason: correctionReason });
    expect(history.previous).toHaveLength(1);
    expect(history.previous[0]).toMatchObject({ version: 1, relation_type: "depends_on", condition: relationCondition, recorded_by: OWNER, reason: null, sources: [{ kind: "statement", handle: 1 }] });
    for (const page of [owner, observer]) {
      await expect(relationItem(page, 1).locator("#relation-1-current > dt")).toHaveText(["Relation type", "From meaning", "To meaning", "Version", "Recorded by", "Change reason", "Sources"]);
      await expect(relationItem(page, 1).locator("details#relation-1-previous > summary")).toHaveText("Previous versions");
      await expect(relationItem(page, 1).locator("#relation-1-v1-record > dd").first()).toHaveText("Depends on");
      await expect(relationItem(page, 1).locator("#relation-1-v1-record")).toContainText(relationCondition);
    }
    // A stale version is a definite conflict and writes nothing.
    const staleCorrection = await replayText(observer, corrected.request, reissue(corrected.request.postData()!, { version: 1 }));
    expect(staleCorrection.ok, staleCorrection.text).toBe(false);
    expect(staleCorrection.text).toContain(conflict);

    // The owner retracts relation 2 with a reason; it stays as history, takes no further change, and its key is free again.
    const retracted = await retractRelation(owner, 2, `Not a real dependency ${tag}`);
    expect(Object.keys(retracted.payload.request).sort()).toEqual(retractRelationKeys);
    expect(retracted.payload.request).toEqual({ command_id: commandId, topic_id: topic, relation: 2, version: 1, reason: `Not a real dependency ${tag}` } satisfies RetractRelationRequest);
    expect(retracted.result).toMatchObject({ relation: 2, version: 1 });
    for (const page of [owner, observer]) {
      await expect(relationItem(page, 2).locator("dl#relation-2-retracted")).toBeVisible(live);
      await expect(relationItem(page, 2).locator("#relation-2-retracted > dt")).toHaveText(["Retracted", "Change reason"]);
      await expect(relationItem(page, 2).locator("#relation-2-retracted > dd").first()).toHaveText(`Version 1 retracted by ${OWNER}`);
      await expect(relationItem(page, 2).locator("#relation-2-retracted > dd").nth(1)).toHaveText(`Not a real dependency ${tag}`);
      await expect(disclosure(relationItem(page, 2), "Correct relation")).toHaveCount(0);
      await expect(disclosure(relationItem(page, 2), "Retract relation")).toHaveCount(0);
    }
    const again = await replayText(owner, corrected.request, reissue(corrected.request.postData()!, { relation: 2, version: 1 }));
    expect(again.ok, again.text).toBe(false);
    expect(again.text).toContain(retractedRelation);
    const recreated = await recordRelation(observer, { from: ends.to, relationType: "depends_on", to: ends.from, condition: "" });
    expect(recreated.result).toMatchObject({ relation: 3, version: 1 });
    await expect(relationItem(owner, 3)).toBeVisible(live);
    expect((await reloadConcepts(owner)).relations.map(entry => [entry.relation, entry.retracted !== null])).toEqual([[1, false], [2, true], [3, false]]);

    // The observer corrects link 1 to claim B with a reason; the first target, its text, state, author and condition stay as history; the owner retracts the link.
    const beforeLinkCorrection = await reloadConcepts(observer);
    const claimBCandidate = candidateOf(beforeLinkCorrection, "claim", claimBText);
    const linkReason = `Wrong claim ${tag}`;
    const correctedLink = await correctLink(observer, 1, { target: keyOf(claimBCandidate), condition: "", reason: linkReason });
    expect(Object.keys(correctedLink.payload.request).sort()).toEqual(correctLinkKeys);
    expect(correctedLink.payload.request).toEqual({
      command_id: commandId, topic_id: topic, link: 1, link_snapshot: beforeLinkCorrection.link_snapshot, version: 1, meaning: { concept: 1, meaning: 1, version: 1 }, target: choiceOf(claimBCandidate),
      target_snapshot: beforeLinkCorrection.target_snapshot, condition: "", reason: linkReason, candidate_snapshot: beforeLinkCorrection.candidate_snapshot, sources: [],
    } satisfies CorrectLinkRequest);
    expect(correctedLink.result).toMatchObject({ version: 2 });
    await expect(linkItem(owner, 1).locator("#link-1-current-sentence")).toContainText(`links to claim ${claimBCandidate.handle}`, live);
    const linkHistory = (await reloadConcepts(owner)).links[0] as MeaningLinkRead;
    expect(linkHistory.recorded_by).toBe(OWNER);
    expect(linkHistory.current).toMatchObject({ version: 2, recorded_by: OBSERVER, reason: linkReason, condition: null, target: { text: claimBText, epistemic_state: "Uncertainty" } });
    expect(linkHistory.previous[0]).toMatchObject({ version: 1, recorded_by: OWNER, condition: linkCondition, target: { text: claimAText, epistemic_state: "Conditional assumption", condition: claimACondition, recorded_version: 1 } });
    await expect(linkItem(observer, 1).locator("#link-1-v1-record")).toContainText(claimAText);
    const currentLinks = await reloadConcepts(owner);
    const closedLink = await retractLink(owner, 1, `Not relevant any more ${tag}`);
    expect(Object.keys(closedLink.payload.request).sort()).toEqual(retractLinkKeys);
    expect(closedLink.payload.request).toEqual({ command_id: commandId, topic_id: topic, link: 1, link_snapshot: currentLinks.link_snapshot, version: 2, reason: `Not relevant any more ${tag}` } satisfies RetractLinkRequest);
    for (const page of [owner, observer]) {
      await expect(linkItem(page, 1).locator("dl#link-1-retracted")).toBeVisible(live);
      await expect(linkItem(page, 1).locator("#link-1-retracted > dd").first()).toHaveText(`Version 2 retracted by ${OWNER}`);
      await expect(disclosure(linkItem(page, 1), "Correct link")).toHaveCount(0);
    }
    const retractedLinkAgain = await replayText(owner, closedLink.request, reissue(closedLink.request.postData()!, { link_snapshot: (await reloadConcepts(owner)).link_snapshot }));
    expect(retractedLinkAgain.ok, retractedLinkAgain.text).toBe(false);
    expect(retractedLinkAgain.text).toContain(retractedRelation);

    // Every recorded command was one content-free `concept` notification of this topic on the observer's stream: two concepts, three relations, four links, one relation
    // correction, one relation retraction, one link correction and one link retraction (the refused duplicate wrote nothing).
    await expect.poll(() => conceptEvents(observer, topic)).toBe(2 + 3 + 4 + 1 + 1 + 1 + 1);
    for (const entry of (await events(observer)).filter(item => item.notification.kind === "concept")) expect(Object.keys(entry.notification).sort()).toEqual(notificationKeys);
  } finally {
    await fixture.close();
  }
});

test("a private source or an access change shows nothing to anyone else: no source, title, number, count or placeholder, no relation or link to a non-member, and nothing after a withdrawal or a removal", async ({ browser }) => {
  test.setTimeout(900_000);
  const fixture = await openMembersFixture(browser, "relations-private");
  try {
    const [owner, observer, consultant] = fixture.pages;
    const { directory, tag } = fixture;
    const { topic, ownerId } = seedMembersTopic(fixture, "relations-private");
    const publicTitle = `Public brief ${tag}`;
    const privateTitle = `Owner private notes ${tag}`;
    const privateBody = `Owner private note body ${tag}`;
    const observerPrivateTitle = `Observer private notes ${tag}`;
    register(directory, topic, publicTitle);
    const privateMaterial = workbench(directory, topic, OWNER, {
      RegisterMaterial: { filename: "private-notes.md", title: privateTitle, body: `# ${privateBody}`, audience: "Only me", original_location: null, source_revision: null, authored_at_micros: null },
    }).target_id;
    const claimText = `Accounts are billing entities ${tag}`;
    workbench(directory, topic, OWNER, { RecordClaim: { body: claimText, form: "Claim", state: "Uncertainty", evidence: [], condition: null, scope: null, review_result: null } });
    await signInMembers(fixture.pages);
    await openConcepts(owner, topic);
    await openConcepts(observer, topic);
    await createConcept(owner, { term: "Account", text: `A billing party ${tag}` });
    await createConcept(observer, { term: "Order", text: `A purchase ${tag}` });
    await expect(conceptsPanel(observer).locator("li#meaning-1")).toBeVisible(live);
    await expect(conceptsPanel(owner).locator("li#meaning-2")).toBeVisible(live);
    await probe(observer);
    await probe(consultant);

    // The owner cites the public brief and her own Only-me notes on a relation and on a link.
    const condition = `Only while the notes hold ${tag}`;
    const ownerRead = await reloadConcepts(owner);
    const relation = await recordRelation(owner, { from: endKey(1, 1, 1), relationType: "depends_on", to: endKey(2, 2, 1), condition, sources: [conceptMaterialChoice(publicTitle), conceptMaterialChoice(privateTitle)] });
    expect(relation.payload.request.sources).toEqual(chosen(ownerRead, [publicTitle, privateTitle]));
    const claim = candidateOf(await reloadConcepts(owner), "claim", claimText);
    const linkCondition = `Anchored in the private notes ${tag}`;
    const link = await recordLink(owner, { meaning: endKey(1, 1, 1), target: keyOf(claim), condition: linkCondition, sources: [conceptMaterialChoice(privateTitle)] });
    await expect(relationItem(observer, 1)).toBeVisible(live);
    await expect(linkItem(observer, 1)).toBeVisible(live);

    // The owner sees both private sources while they are current; the observer sees the same shared rows with no trace of them.
    const ownerNow = await reloadConcepts(owner);
    const observerNow = await reloadConcepts(observer);
    expect(ownerNow.relations[0].current.sources.map(source => source.title).sort()).toEqual([privateTitle, publicTitle].sort());
    expect(ownerNow.links[0].current.sources.map(source => source.title)).toEqual([privateTitle]);
    expect(observerNow.relations[0].current.sources.map(source => source.title)).toEqual([publicTitle]);
    expect(observerNow.links[0].current.sources).toEqual([]);
    expect(observerNow.material_candidates.map(entry => entry.title)).toEqual([publicTitle]);
    expect(ownerNow.candidate_snapshot).not.toBe(observerNow.candidate_snapshot);
    await expect(sourceLines(relationItem(owner, 1).locator("#relation-1-current"))).toHaveCount(2);
    await expect(sourceLines(relationItem(observer, 1).locator("#relation-1-current"))).toHaveText([`Material: ${publicTitle} · Version 1`]);
    await expect(linkItem(owner, 1).locator("#link-1-current > dt")).toContainText(["Sources"]);
    await expect(linkItem(observer, 1).locator("#link-1-current > dt")).toHaveText(["From meaning", "Linked target", "Condition", "Version", "Recorded by"]);
    await expect(linkItem(observer, 1)).toContainText(linkCondition);
    const observerWire = JSON.stringify(observerNow);
    for (const secret of [privateTitle, privateBody, "Only me", observerPrivateTitle]) expect(observerWire, secret).not.toContain(secret);
    await noLeaks(observer, [privateTitle, privateBody, "Only me"]);
    expect((await panelHtml(observer, topic)).includes(privateTitle)).toBe(false);
    // The shared rows are otherwise identical for every member, sources aside.
    const strip = (read: ConceptsRead) => JSON.stringify({ relations: read.relations.map(entry => ({ ...entry, current: { ...entry.current, sources: [] }, previous: [] })), links: read.links.map(entry => ({ ...entry, current: { ...entry.current, sources: [] }, previous: [] })) });
    expect(strip(ownerNow)).toBe(strip(observerNow));
    expect(JSON.stringify(ownerNow)).not.toMatch(uuid);

    // Hidden activity never moves another viewer's numbers: the observer's own private material changes only the observer's candidates.
    const targetBefore = observerNow.target_snapshot;
    const linkBefore = observerNow.link_snapshot;
    workbench(directory, topic, OBSERVER, { RegisterMaterial: { filename: "observer-private.md", title: observerPrivateTitle, body: "# private", audience: "Only me", original_location: null, source_revision: null, authored_at_micros: null } });
    const ownerMoved = await (async () => { await expect.poll(async () => (await reloadConcepts(observer)).material_candidates.length).toBe(2); return reloadConcepts(owner); })();
    expect(ownerMoved.target_snapshot).toBe(targetBefore);
    expect(ownerMoved.link_snapshot).toBe(linkBefore);
    expect(ownerMoved.candidate_snapshot).toBe(ownerNow.candidate_snapshot);
    expect(JSON.stringify(ownerMoved)).not.toContain(observerPrivateTitle);

    // The observer cannot reach the owner's private material by guessing a number: it is the one unavailable-source sentence, the same as a number that names nothing.
    const guessed = await replayText(observer, relation.request, reissue(relation.request.postData()!, { from: { concept: 2, meaning: 2, version: 1 }, to: { concept: 1, meaning: 1, version: 1 }, relation_type: "related_to", candidate_snapshot: (await reloadConcepts(observer)).candidate_snapshot, sources: [{ kind: "material", handle: 3, version: 1 }] }));
    const nothing = await replayText(observer, relation.request, reissue(relation.request.postData()!, { from: { concept: 2, meaning: 2, version: 1 }, to: { concept: 1, meaning: 1, version: 1 }, relation_type: "related_to", candidate_snapshot: (await reloadConcepts(observer)).candidate_snapshot, sources: [{ kind: "material", handle: 99, version: 1 }] }));
    expect(guessed.ok).toBe(false);
    expect(guessed.text).toContain("The selected source is unavailable.");
    expect(guessed).toEqual(nothing);

    // The owner's private material is withdrawn: nobody sees it on the owner's rows either, and the shared rows stay.
    workbench(directory, topic, OWNER, { WithdrawMaterial: { material_id: privateMaterial, reason: `Not usable any more ${tag}` } });
    await expect(sourceLines(relationItem(owner, 1).locator("#relation-1-current"))).toHaveCount(1, cliLive);
    await expect(linkItem(owner, 1).locator("#link-1-current > dt")).not.toContainText(["Sources"]);
    const afterWithdrawal = await reloadConcepts(owner);
    expect(afterWithdrawal.relations[0].current.sources.map(source => source.title)).toEqual([publicTitle]);
    expect(afterWithdrawal.links[0].current.sources).toEqual([]);
    expect(JSON.stringify(afterWithdrawal)).not.toContain(privateTitle);
    await noLeaks(owner, [privateTitle, privateBody]);
    expect(afterWithdrawal.relations[0].current.condition).toBe(condition);

    // A person with an account but no membership gets the one `not found`: no section, no relation, link or number; the commands and the read answer exactly as for an unknown topic.
    const consultantRead = consultant.waitForRequest(sent => sent.url().includes("read_concepts_reflected") && sent.postDataJSON()?.topic_id === topic);
    await consultant.goto(`/topics/${topic}/concepts`);
    const readRequest = await consultantRead;
    await expect(consultant.getByRole("alert").filter({ hasText: /^Topic unavailable$/ })).toBeVisible(cliLive);
    await expect(relationsPanel(consultant).locator("ol")).toHaveCount(0);
    await noLeaks(consultant, [condition, linkCondition, publicTitle, claimText, "Account", "Order"]);
    const rawRelation = relation.request.postData()!;
    const rawLink = link.request.postData()!;
    for (const [request, raw] of [[relation.request, rawRelation], [link.request, rawLink]] as const) {
      const denied = await replayText(consultant, request, reissue(raw));
      const unknown = await replayText(consultant, request, reissue(raw, { topic_id: randomUUID() }));
      expect(denied.ok).toBe(false);
      expect(denied.text).toContain("not found");
      expect(denied).toEqual(unknown);
      expect(denied.text).not.toContain(condition);
    }
    // The consultant's own really captured read request, replayed, answers `not found` and names nothing.
    const readDenied = await replayText(consultant, readRequest, conceptsReadBody(topic));
    expect(readDenied.text).toContain("not found");
    expect(readDenied.text).not.toContain(publicTitle);
    expect(readDenied.text).not.toContain(condition);

    // The observer is removed: the screen drops the relations and links at once; a replay of the observer's own earlier command is `not found`, like one for an unknown topic.
    const observerLink = await recordLink(observer, { meaning: endKey(2, 2, 1), target: keyOf(candidateOf(await reloadConcepts(observer), "claim", claimText)) });
    await expect(linkItem(owner, 2)).toBeVisible(live);
    const eventsBefore = (await reloadConcepts(owner)).links.length;
    run(["admin", "topic-member", "remove", "--topic", topic, "--actor-id", ownerId, "--member-handle", OBSERVER]);
    await expect(observer.getByRole("alert").filter({ hasText: /^Topic unavailable$/ })).toBeVisible(cliLive);
    await expect(conceptsPanel(observer).locator("ol#relation-list")).toHaveCount(0);
    await expect(conceptsPanel(observer).locator("ol#link-list")).toHaveCount(0);
    await noLeaks(observer, [condition, linkCondition, claimText, publicTitle]);
    const rawObserverLink = observerLink.request.postData()!;
    const revoked = await replayText(observer, observerLink.request, rawObserverLink);
    const unknown = await replayText(observer, observerLink.request, reissue(rawObserverLink, { topic_id: randomUUID() }));
    expect(revoked.ok).toBe(false);
    expect(revoked.text).toContain("not found");
    expect(revoked).toEqual(unknown);
    // Nothing was recorded twice and the removed author reads as a former member; the owner still reads everything.
    const finalRead = await reloadConcepts(owner);
    expect(finalRead.links).toHaveLength(eventsBefore);
    expect(finalRead.links[1].recorded_by).toBe(formerMember);
    expect(finalRead.relations).toHaveLength(1);
    await expect(conceptsPanel(owner).getByText(targetUnavailable)).toHaveCount(0);
  } finally {
    await fixture.close();
  }
});

test("a lost response to any relation or link command is recovered by the byte-identical request through live updates, Reload and a moved target set, with no second record, and a removed member's replay is not found", async ({ browser }) => {
  test.setTimeout(900_000);
  const fixture = await openMembersFixture(browser, "relations-lost");
  try {
    const [owner, observer] = fixture.pages;
    const { directory, tag } = fixture;
    const { topic, ownerId } = seedMembersTopic(fixture, "relations-lost");
    const claimAText = `Accounts are billing entities ${tag}`;
    const claimBText = `Orders are never deleted ${tag}`;
    workbench(directory, topic, OWNER, { RecordClaim: { body: claimAText, form: "Claim", state: "Uncertainty", evidence: [], condition: null, scope: null, review_result: null } });
    workbench(directory, topic, OWNER, { RecordClaim: { body: claimBText, form: "Claim", state: "Conditional assumption", evidence: [], condition: `Only while orders stay ${tag}`, scope: null, review_result: null } });
    const brief = `Pilot brief ${tag}`;
    register(directory, topic, brief);
    await signInMembers(fixture.pages);
    const ownerOpen = await openConcepts(owner, topic);
    await openConcepts(observer, topic);
    await probe(observer);
    await createConcept(owner, { term: "Account", text: `A billing party ${tag}` });
    await createConcept(owner, { term: "Order", text: `A purchase ${tag}` });
    await expect(conceptsPanel(observer).locator("li#meaning-2")).toBeVisible(live);
    expect(ownerOpen.value.target_candidates.length).toBeGreaterThan(0);
    const ends = { from: endKey(1, 1, 1), to: endKey(2, 2, 1) };
    const panel = relationsPanel(owner);

    // 1. Recording a relation commits but its response is lost; a late material changes the candidate set the request's snapshot names.
    const beforeRecord = await reloadConcepts(owner);
    const recordedRelation = await lostThenRecovered<RelationResult>(owner, panel, {
      id: "relation-record", endpoint: "record_relation", wording: recovery.recordRelation, form: "Record relation", result: "Relation recorded.", keys: relationResultKeys,
      trigger: async () => {
        const target = await fillRelation(panel, "Record relation", { from: ends.from, relationType: "depends_on", to: ends.to, condition: `Only while billing is monthly ${tag}`, sources: [conceptMaterialChoice(brief)] });
        await target.getByRole("button", { name: "Record relation", exact: true }).click();
      },
      between: async () => { register(directory, topic, `Late notes ${tag}`); await expect(relationItem(owner, 1)).toBeVisible(live); },
    });
    expect(JSON.parse(recordedRelation.body).request).toEqual({
      command_id: commandId, topic_id: topic, from: { concept: 1, meaning: 1, version: 1 }, to: { concept: 2, meaning: 2, version: 1 }, relation_type: "depends_on",
      condition: `Only while billing is monthly ${tag}`, candidate_snapshot: beforeRecord.candidate_snapshot, sources: chosen(beforeRecord, [brief]),
    });
    expect(recordedRelation.receipt).toMatchObject({ relation: 1, version: 1 });
    expect(Object.keys(JSON.parse(recordedRelation.body).request).sort()).toEqual(recordRelationKeys);
    // A new request still naming the earlier candidate set is a definite conflict and writes nothing.
    const staleSet = await replayText(owner, recordedRelation.request, reissue(recordedRelation.body, { from: { concept: 2, meaning: 2, version: 1 }, to: { concept: 1, meaning: 1, version: 1 } }));
    expect(staleSet.ok, staleSet.text).toBe(false);
    expect(staleSet.text).toContain(conflict);

    // 2. Correcting it commits but its response is lost.
    const correctedRelation = await lostThenRecovered<RelationResult>(owner, relationItem(owner, 1), {
      id: "relation-1-correct", endpoint: "correct_relation", wording: recovery.correctRelation, form: "Correct relation", result: "Relation corrected.", keys: relationResultKeys,
      trigger: async () => {
        const target = await fillRelation(relationItem(owner, 1), "Correct relation", { relationType: "disputes", reason: `They disagree ${tag}` });
        await target.getByRole("button", { name: "Correct relation", exact: true }).click();
      },
    });
    expect(correctedRelation.receipt).toMatchObject({ relation: 1, version: 2 });
    expect(Object.keys(JSON.parse(correctedRelation.body).request).sort()).toEqual(correctRelationKeys);
    expect(JSON.parse(correctedRelation.body).request).toMatchObject({ relation: 1, version: 1, relation_type: "disputes", reason: `They disagree ${tag}` });

    // 3. A second relation, then retracting it commits but its response is lost.
    await recordRelation(owner, { from: ends.to, relationType: "related_to", to: ends.from });
    await expect(relationItem(owner, 2)).toBeVisible(live);
    const retractedRelationLost = await lostThenRecovered<RelationResult>(owner, relationItem(owner, 2), {
      id: "relation-2-retract", endpoint: "retract_relation", wording: recovery.retractRelation, form: "Retract relation", formAfter: 0, result: "Relation retracted.", keys: relationResultKeys,
      trigger: async () => {
        const target = await fillRetraction(relationItem(owner, 2), "Retract relation", `Not needed ${tag}`);
        await target.getByRole("button", { name: "Retract relation", exact: true }).click();
      },
    });
    expect(retractedRelationLost.receipt).toMatchObject({ relation: 2, version: 1 });
    expect(Object.keys(JSON.parse(retractedRelationLost.body).request).sort()).toEqual(retractRelationKeys);
    // Exactly the two relations exist, one corrected and one retracted: no retry wrote twice.
    const relationsFinal = await reloadConcepts(owner);
    expect(relationsFinal.relations.map(entry => [entry.relation, entry.current.version, entry.previous.length, entry.retracted !== null])).toEqual([[1, 2, 1, false], [2, 1, 0, true]]);

    // 4. Linking commits but its response is lost; a new claim moves the target set the request's snapshot names.
    const beforeLink = await reloadConcepts(owner);
    const claimACandidate = candidateOf(beforeLink, "claim", claimAText);
    const linkLost = await lostThenRecovered<LinkResult>(owner, panel, {
      id: "link-record", endpoint: "record_link", wording: recovery.recordLink, form: "Link meaning", result: "Link recorded.", keys: linkResultKeys,
      trigger: async () => {
        const target = await fillLink(panel, "Link meaning", { meaning: ends.from, target: keyOf(claimACandidate), condition: `While active ${tag}` });
        await target.getByRole("button", { name: "Link meaning", exact: true }).click();
      },
      between: async () => { workbench(directory, topic, OWNER, { RecordClaim: { body: `A late claim ${tag}`, form: "Claim", state: "Uncertainty", evidence: [], condition: null, scope: null, review_result: null } }); await expect(linkItem(owner, 1)).toBeVisible(live); },
    });
    expect(JSON.parse(linkLost.body).request).toEqual({
      command_id: commandId, topic_id: topic, meaning: { concept: 1, meaning: 1, version: 1 }, target: choiceOf(claimACandidate), target_snapshot: beforeLink.target_snapshot,
      condition: `While active ${tag}`, candidate_snapshot: beforeLink.candidate_snapshot, sources: [],
    });
    expect(linkLost.receipt).toMatchObject({ version: 1 });
    const movedTargets = await reloadConcepts(owner);
    expect(movedTargets.target_snapshot).not.toBe(beforeLink.target_snapshot);
    // The target set moved: a new request naming the earlier set is a definite conflict, the pinned retry above was the original receipt.
    const staleTargets = await replayText(owner, linkLost.request, reissue(linkLost.body, { meaning: { concept: 2, meaning: 2, version: 1 } }));
    expect(staleTargets.ok, staleTargets.text).toBe(false);
    expect(staleTargets.text).toContain(conflict);
    expect(movedTargets.links).toHaveLength(1);

    // 5. Correcting the link to claim B commits but its response is lost.
    const claimBCandidate = candidateOf(movedTargets, "claim", claimBText);
    const linkCorrection = await lostThenRecovered<LinkResult>(owner, linkItem(owner, 1), {
      id: "link-1-correct", endpoint: "correct_link", wording: recovery.correctLink, form: "Correct link", result: "Link corrected.", keys: linkResultKeys,
      trigger: async () => {
        const target = await fillLink(linkItem(owner, 1), "Correct link", { target: keyOf(claimBCandidate), reason: `Wrong claim ${tag}` });
        await target.getByRole("button", { name: "Correct link", exact: true }).click();
      },
    });
    expect(linkCorrection.receipt).toMatchObject({ version: 2 });
    expect(Object.keys(JSON.parse(linkCorrection.body).request).sort()).toEqual(correctLinkKeys);
    expect(JSON.parse(linkCorrection.body).request).toMatchObject({ link: 1, version: 1, target: choiceOf(claimBCandidate), reason: `Wrong claim ${tag}` });

    // 6. A second link, then retracting it commits but its response is lost.
    const secondTarget = candidateOf(await reloadConcepts(owner), "claim", claimAText);
    await recordLink(owner, { meaning: ends.to, target: keyOf(secondTarget) });
    await expect(linkItem(owner, 2)).toBeVisible(live);
    const linkRetraction = await lostThenRecovered<LinkResult>(owner, linkItem(owner, 2), {
      id: "link-2-retract", endpoint: "retract_link", wording: recovery.retractLink, form: "Retract link", formAfter: 0, result: "Link retracted.", keys: linkResultKeys,
      trigger: async () => {
        const target = await fillRetraction(linkItem(owner, 2), "Retract link", `Not needed ${tag}`);
        await target.getByRole("button", { name: "Retract link", exact: true }).click();
      },
    });
    expect(linkRetraction.receipt).toMatchObject({ version: 1 });
    expect(Object.keys(JSON.parse(linkRetraction.body).request).sort()).toEqual(retractLinkKeys);

    // Exactly two links exist (one corrected, one retracted) and each shows its recorded versions; no retry wrote twice.
    for (const page of [owner, observer]) {
      const final = await reloadConcepts(page);
      expect(final.links.map(entry => [entry.link, entry.current.version, entry.previous.length, entry.retracted !== null])).toEqual([[1, 2, 1, false], [2, 1, 0, true]]);
      expect(final.relations).toHaveLength(2);
      await expect(relationsPanel(page).locator("ol#link-list > li")).toHaveCount(2);
    }
    // Six commands (and the two plain ones) were each exactly one notification of this topic.
    await expect.poll(() => conceptEvents(observer, topic)).toBe(2 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1);

    // A removed member's replay is `not found`, like one for an unknown topic, and records nothing.
    const claimAgain = candidateOf(await reloadConcepts(observer), "claim", claimAText);
    const observerCommand = await recordLink(observer, { meaning: endKey(2, 2, 1), target: keyOf(claimAgain) });
    await expect(linkItem(owner, 3)).toBeVisible(live);
    run(["admin", "topic-member", "remove", "--topic", topic, "--actor-id", ownerId, "--member-handle", OBSERVER]);
    await expect(observer.getByRole("alert").filter({ hasText: /^Topic unavailable$/ })).toBeVisible(cliLive);
    const raw = observerCommand.request.postData()!;
    const revoked = await replayText(observer, observerCommand.request, raw);
    const unknown = await replayText(observer, observerCommand.request, reissue(raw, { topic_id: randomUUID() }));
    expect(revoked.ok).toBe(false);
    expect(revoked.text).toContain("not found");
    expect(revoked).toEqual(unknown);
    const afterRemoval = await reloadConcepts(owner);
    expect(afterRemoval.links.map(entry => [entry.link, entry.recorded_by])).toEqual([[1, OWNER], [2, OWNER], [3, formerMember]]);
    // The links keep their number order and no relation was added.
    expect(afterRemoval.relations).toHaveLength(2);
    // An unavailable-target sentence is never shown for a valid retry.
    await expect(conceptsPanel(owner).getByText(targetUnavailable)).toHaveCount(0);
    await expect(conceptsPanel(owner).getByText(relationConflict)).toHaveCount(0);
  } finally {
    await fixture.close();
  }
});
