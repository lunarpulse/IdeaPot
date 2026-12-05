import { randomUUID } from "node:crypto";
import { expect, test } from "@playwright/test";
import type { Locator, Page, Request } from "@playwright/test";
import {
  addMeaning, cliLive, conceptItem, conceptLanding, conceptsHeading, conceptsPanel, conceptsRead, conceptSubmit, correctMeaning, createConcept, endKey, expectExperienceFloor, fillConcept,
  fillRetraction, form, formOpener, formOutcome, formRegion, formStatus, formUnconfirmedEdited, formUnknown, goToArea, holdNextResponse, impactChange, linkedClaim, linkItem, live,
  loseNextResponse, mainContent, markDocument, meaningItem, noLeaks, officializedWithPremise, onDemandUnit, onlyIds, openConcepts, openImpactReview, openMembersFixture, readAgainButton,
  ready, recordLink, recordRelation, relationItem, relationListSummary, relationsNote, relationsNoteLine, relationsPanel, reloadConcepts, primaryActionOf, reportDefaultViewBudget, retractRelation, routes, run,
  seedMembersTopic, selfRelation, signInMembers, summaryLeadsRelationList, targetCandidate, uuid, withoutConceptsReadTime, workbench, workspaceNav, reachedResult as reached,
} from "./support";
import type { ConceptResult, CreateConceptRequest, LinkResult, RecordRelationRequest, RelationResult, RetractLinkRequest } from "./support";

// The concepts area (S-06) as a relation-list inside the topic frame, and its nine forms on the shared form conventions
// (crates/web/src/{relation_list,concept_forms}.rs; sentences from crates/web/src/i18n/en.rs).
const OWNER = "tracer_owner";
const OBSERVER = "tracer_observer";
for (const name of ["IDEAPOT_CLI", "TRACER_OWNER_PASSWORD", "TRACER_OBSERVER_PASSWORD", "TRACER_CONSULTANT_PASSWORD"]) {
  if (!process.env[name]) throw new Error("Set IDEAPOT_CLI and all three TRACER account passwords");
}
const conflicted = "Not committed: Context changed since you loaded it; reload to compare. Your inputs are retained.";
const topicUnavailable = "Topic unavailable";

/** Counts the POSTs the page sends to a URL containing `fragment` from now on. */
function countPosts(page: Page, fragment: string): () => number {
  let posts = 0;
  page.on("request", (request: Request) => {
    if (request.method() === "POST" && request.url().includes(fragment)) posts++;
  });
  return () => posts;
}

/** The page's markup, accessibility tree and title name no record by its identifier: only `allowed` (the topic's id) and the test's marker are there. */
async function onlyTopicId(page: Page, unique: string, allowed: string[]) {
  for (const surface of [await page.content(), await page.locator("body").ariaSnapshot(), await page.title()]) onlyIds(surface, unique, allowed);
}

/** The open form `base` meets the floor together with its opener, and both are shown. */
async function formFloor(page: Page, scope: Locator, name: string, base: string) {
  await expectExperienceFloor(onDemandUnit(page, base), { present: [formOpener(scope, name), formRegion(page, base)] });
}

test("the concepts area is reached from the navigation with its place marked, leads with its summary and a relation's choices lead to the meaning, the evidence and the impact", async ({ browser }, testInfo) => {
  test.setTimeout(600_000);
  const label = "relation-list-reach";
  const { fixture, claims } = await officializedWithPremise(browser, label);
  try {
    const [owner] = fixture.pages;
    const { topic, unique } = fixture;
    const tag = unique.slice(0, 8);
    // An identifier planted in a meaning's text: the page-wide scan below must find it (positive control).
    const planted = randomUUID();

    // From the overview, the navigation's Concepts link moves the frame (the document stays), marks the place once and starts the concepts read;
    // the header keeps the topic's facts and Read again.
    await goToArea(owner, "overview");
    const sameDocument = await markDocument(owner);
    const nav = workspaceNav(owner);
    const link = nav.getByRole("link", { name: "Concepts", exact: true });
    await expect(link).not.toHaveAttribute("aria-current", "page");
    const opened = await openConcepts(owner, topic, () => goToArea(owner, "concepts"));
    expect(opened.value.concepts).toEqual([]);
    await sameDocument();
    await expect(owner).toHaveURL(new RegExp(`${routes.concepts(topic)}$`));
    await expect(link).toHaveAttribute("aria-current", "page");
    // `has` is queried inside each list item, so it names the link from the page, not from the navigation.
    await expect(nav.getByRole("listitem").filter({ has: owner.getByRole("link", { name: "Concepts", exact: true }) }).getByText("Current location", { exact: true })).toBeVisible();
    await expect(nav.getByText("Current location", { exact: true })).toHaveCount(1);
    await expect(owner).toHaveTitle(`Concepts · Officialization ${label} ${unique} · IdeaPot`);
    await expect(mainContent(owner)).toBeFocused();
    await expect(readAgainButton(owner)).toBeVisible();
    await expect(conceptsPanel(owner).getByRole("heading", { name: conceptsHeading, exact: true })).toBeVisible();

    // Two concepts and three meanings, a relation with a condition and a retracted one, links to the premise claim and the official record, and a
    // correction whose links reach the decision.
    const textA = `An account is the party that is billed ${tag}`;
    const condition = `Only while billing is monthly ${tag}`;
    await createConcept(owner, { term: "Account", text: textA });
    await addMeaning(owner, 1, { text: `An account is a login identity ${tag}` });
    await createConcept(owner, { term: "Order", text: `An order is a purchase ${planted}` });
    await recordRelation(owner, { from: endKey(1, 1, 1), relationType: "depends_on", to: endKey(2, 3, 1), condition });
    await recordRelation(owner, { from: endKey(1, 2, 1), relationType: "related_to", to: endKey(2, 3, 1) });
    await retractRelation(owner, 2, `Not a real relation ${tag}`);
    const linking = await reloadConcepts(owner);
    const premise = targetCandidate(linking, "claim", claims.text.p);
    await recordLink(owner, { meaning: endKey(1, 1, 1), target: premise.key });
    await recordLink(owner, { meaning: endKey(1, 1, 1), target: targetCandidate(linking, "official").key });
    const t = (await reloadConcepts(owner)).topic_version + 1;
    await correctMeaning(owner, 1, { text: `${textA} and the ledger it is billed on`, reason: `The ledger was missing ${tag}` }, reached);
    const read = await reloadConcepts(owner);
    expect(read.topic_version).toBe(t);
    expect(read.concepts[0].meanings[0].current.correction_impact).toMatchObject({ decision: "reached", change_anchor: `impact-change-v${t}` });

    // The relation-list leads with its summary: what the read holds in exact sentences, with the ways to the concept, the relations and the recorded change.
    expect(await summaryLeadsRelationList(owner)).toBe(true);
    const summary = relationListSummary(owner);
    await expect(summary.getByRole("heading", { name: "Summary", exact: true })).toBeVisible();
    await expect(summary.locator(":scope > p")).toHaveText([
      "Concepts: 2 · meanings: 3",
      "“Account” has 2 separate meanings.",
      "1 relation in force, 1 with a condition; 1 retracted.",
      "2 links to claims, the decision wording, the official record or client statements.",
      "Concept 1, meaning 1: the correction reached the decision. Review the impact",
    ]);
    await expect(summary.getByRole("link", { name: "“Account” has 2 separate meanings.", exact: true })).toHaveAttribute("href", "#concept-1");
    await expect(summary.getByRole("link", { name: "1 relation in force, 1 with a condition; 1 retracted.", exact: true })).toHaveAttribute("href", "#relations-links-heading");
    await expect(summary.getByRole("link", { name: "Review the impact", exact: true })).toHaveAttribute("href", `/topics/${topic}/impact#impact-change-v${t}`);
    await expect(relationsNoteLine(owner)).toHaveText(relationsNote);
    await expect(formOpener(conceptsPanel(owner), "Create concept")).toHaveAttribute("aria-expanded", "false");
    await expectExperienceFloor(conceptsPanel(owner));
    await reportDefaultViewBudget(owner, testInfo, "topic-concepts", primaryActionOf(owner, "topic-concepts"));

    // A relation says its direction in words with its condition; its end leads to the meaning on this screen, in the same document.
    const relation = relationItem(owner, 1);
    const sentence = relation.locator("#relation-1-current-sentence");
    await expect(sentence).toHaveText("Concept 1 “Account” · meaning 1 · version 1 depends on Concept 2 “Order” · meaning 3 · version 1");
    await expect(relation.getByText(`Condition: ${condition}`, { exact: true })).toBeVisible();
    await expect(relationItem(owner, 2).locator("#relation-2-retracted > dd").first()).toHaveText(`Version 1 retracted by ${OWNER}`);
    await expect(formOpener(relationItem(owner, 2), "Correct relation")).toHaveCount(0);
    await sentence.getByRole("link", { name: "Concept 2 “Order” · meaning 3 · version 1", exact: true }).click();
    await expect(owner).toHaveURL(new RegExp(`${routes.concepts(topic)}#meaning-3$`));
    await expect(meaningItem(owner, 3)).toBeInViewport();
    await sameDocument();

    // A link to a claim draws the claim as a claim-record from the read alone: its number, text, state and condition, and no identifier.
    const claimLink = linkItem(owner, 1);
    await expect(claimLink.locator("#link-1-current-sentence")).toHaveText(`Concept 1 “Account” · meaning 1 · version 1 links to claim ${premise.handle}`);
    const claim = linkedClaim(claimLink);
    await expect(claim).toHaveCount(1);
    await expect(claim.locator("p").first()).toHaveText(`Claim ${premise.handle}`);
    for (const fact of [claims.text.p, "Conditional assumption", claims.text.pCondition]) await expect(claim).toContainText(fact);
    // The test's own marker (a UUID inside the claim's text) is not an identifier of a record: it is removed before the scan, as `onlyIds` does.
    const claimHtml = (await claim.innerHTML()).split(unique).join("");
    expect(claimHtml).not.toMatch(uuid);
    expect(`${claimHtml}${randomUUID()}`, "positive control: the pattern finds a foreign identifier in the claim's markup").toMatch(uuid);
    await expect(linkedClaim(linkItem(owner, 2))).toHaveCount(0);

    // The page names no record by its identifier: the scan finds the planted one (positive control) and nothing but the topic's id besides.
    const content = await owner.content();
    expect(content).toContain(planted);
    expect(() => onlyIds(content, unique, [topic]), "positive control: the scan finds the identifier planted in a meaning").toThrow();
    await onlyTopicId(owner, unique, [topic, planted]);

    // The link's way to its target is a router move to the evidence and claims area; the navigation follows, and returns to the concepts.
    await claimLink.getByRole("link", { name: "Open claims in the topic", exact: true }).click();
    await owner.waitForURL(url => url.pathname === routes.evidence(topic));
    await ready(owner);
    await sameDocument();
    await expect(nav.getByRole("link", { name: "Evidence and claims", exact: true })).toHaveAttribute("aria-current", "page");
    await goToArea(owner, "concepts");
    await expect(link).toHaveAttribute("aria-current", "page");
    await onlyTopicId(owner, unique, [topic, planted]);

    // The summary's way to the recorded change opens its S-09 row.
    const review = await openImpactReview<{ topic_version: number }>(owner, topic, () => relationListSummary(owner).getByRole("link", { name: "Review the impact", exact: true }).click());
    await expect(owner).toHaveURL(new RegExp(`/topics/${topic}/impact#impact-change-v${t}$`));
    expect(review.value.topic_version).toBe(t);
    await expect(impactChange(owner, t)).toBeInViewport();
  } finally {
    await fixture.close();
  }
});

test("concept, relation and link forms report every problem at once, focus the first and land on the new record", async ({ browser }) => {
  test.setTimeout(420_000);
  const fixture = await openMembersFixture(browser, "relation-list-forms");
  try {
    const [owner] = fixture.pages;
    const { directory, unique, tag } = fixture;
    const { topic } = seedMembersTopic(fixture, "relation-list-forms");
    const claimText = `Accounts are billing entities ${tag}`;
    workbench(directory, topic, OWNER, { RecordClaim: { body: claimText, form: "Claim", state: "Uncertainty", evidence: [], condition: null, scope: null, review_result: null } });
    await signInMembers(fixture.pages);
    await openConcepts(owner, topic);
    const panel = conceptsPanel(owner);

    // Create a concept: opened in place with the focus on Term; an empty submission reports both fields, focuses Term and sends nothing.
    const creates = countPosts(owner, "create_concept");
    await expect(formOpener(panel, "Create concept")).toHaveAttribute("aria-expanded", "false");
    const create = await form(panel, "Create concept");
    await create.getByRole("button", { name: "Create concept", exact: true }).click();
    await expect(formStatus(owner, "create-concept")).toHaveText("Not submitted: 2 fields need attention.");
    await expect(create.getByLabel("Term", { exact: true })).toHaveAccessibleDescription("Enter the term.");
    await expect(create.getByLabel("Meaning", { exact: true })).toHaveAccessibleDescription("Enter the meaning.");
    await expect(create.getByLabel("Term", { exact: true })).toBeFocused();
    expect(creates()).toBe(0);
    await formFloor(owner, panel, "Create concept", "create-concept");
    const first = await createConcept(owner, { term: "Account", text: `An account is the party that is billed ${tag}` });
    expect(first.result).toMatchObject({ concept: 1, meaning: 1, version: 1 });
    await expect(formOpener(panel, "Create concept")).toHaveAttribute("aria-expanded", "false");
    await expect(formOutcome(owner, "create-concept")).toHaveText("Concept recorded.");
    await expect(conceptLanding(owner, "concept-1")).toBeFocused();
    const second = await createConcept(owner, { term: "Order", text: `An order is a purchase ${tag}` });
    expect(second.result).toMatchObject({ concept: 2, meaning: 2, version: 1 });
    await expect(conceptLanding(owner, "concept-2")).toBeFocused();

    // Add a meaning: an empty submission reports the meaning, focuses it and sends nothing.
    const additions = countPosts(owner, "add_meaning");
    const adding = await form(conceptItem(owner, 1), "Add meaning");
    await adding.getByRole("button", { name: "Add meaning", exact: true }).click();
    await expect(formStatus(owner, "add-meaning-1")).toHaveText("Not submitted: 1 field needs attention.");
    await expect(adding.getByLabel("Meaning", { exact: true })).toHaveAccessibleDescription("Enter the meaning.");
    await expect(adding.getByLabel("Meaning", { exact: true })).toBeFocused();
    expect(additions()).toBe(0);
    await formFloor(owner, conceptItem(owner, 1), "Add meaning", "add-meaning-1");

    // Record a relation: an empty submission reports its three choices with the focus on From meaning; the same meaning at both ends is To meaning's problem.
    const relations = countPosts(owner, "record_relation");
    const relate = await form(relationsPanel(owner), "Record relation");
    const from = relate.getByRole("combobox", { name: "From meaning", exact: true });
    const to = relate.getByRole("combobox", { name: "To meaning", exact: true });
    await relate.getByRole("button", { name: "Record relation", exact: true }).click();
    await expect(formStatus(owner, "record-relation")).toHaveText("Not submitted: 3 fields need attention.");
    await expect(from).toHaveAccessibleDescription("Choose a meaning.");
    await expect(relate.getByRole("combobox", { name: "Relation type", exact: true })).toHaveAccessibleDescription("Choose a relation type.");
    await expect(to).toHaveAccessibleDescription("Choose a meaning.");
    await expect(from).toBeFocused();
    await formFloor(owner, relationsPanel(owner), "Record relation", "record-relation");
    await from.selectOption(endKey(1, 1, 1));
    await to.selectOption(endKey(1, 1, 1));
    await relate.getByRole("combobox", { name: "Relation type", exact: true }).selectOption("depends_on");
    await relate.getByRole("button", { name: "Record relation", exact: true }).click();
    await expect(formStatus(owner, "record-relation")).toHaveText("Not submitted: 1 field needs attention.");
    await expect(to).toHaveAccessibleDescription(selfRelation);
    await expect(from).not.toHaveAttribute("aria-invalid");
    await expect(to).toBeFocused();
    expect(relations()).toBe(0);
    const recorded = await recordRelation(owner, { from: endKey(1, 1, 1), relationType: "depends_on", to: endKey(2, 2, 1) });
    expect(recorded.result).toMatchObject({ relation: 1, version: 1 });
    await expect(formOutcome(owner, "record-relation")).toHaveText("Relation recorded.");
    await expect(conceptLanding(owner, "relation-1")).toBeFocused();

    // Correct this relation: it starts from the relation's choices; without a change reason it reports that one field, focuses it and sends nothing.
    const relationCorrections = countPosts(owner, "correct_relation");
    const correctingRelation = await form(relationItem(owner, 1), "Correct relation");
    const relationFrom = correctingRelation.getByRole("combobox", { name: "From meaning", exact: true });
    await expect(relationFrom).toHaveValue(endKey(1, 1, 1));
    await correctingRelation.getByRole("button", { name: "Correct relation", exact: true }).click();
    await expect(formStatus(owner, "correct-relation-1")).toHaveText("Not submitted: 1 field needs attention.");
    await expect(correctingRelation.getByLabel("Change reason", { exact: true })).toHaveAccessibleDescription("Enter why this is changed.");
    await expect(correctingRelation.getByLabel("Change reason", { exact: true })).toBeFocused();
    await expect(relationFrom).not.toHaveAttribute("aria-invalid");
    expect(relationCorrections()).toBe(0);
    await formFloor(owner, relationItem(owner, 1), "Correct relation", "correct-relation-1");

    // Link a meaning: an empty submission reports the meaning and the target with the focus on From meaning; a recorded link lands on its new row.
    const links = countPosts(owner, "record_link");
    const linking = await form(relationsPanel(owner), "Link meaning");
    await linking.getByRole("button", { name: "Link meaning", exact: true }).click();
    await expect(formStatus(owner, "record-link")).toHaveText("Not submitted: 2 fields need attention.");
    await expect(linking.getByRole("combobox", { name: "From meaning", exact: true })).toHaveAccessibleDescription("Choose a meaning.");
    await expect(linking.getByRole("combobox", { name: "Linked target", exact: true })).toHaveAccessibleDescription("Choose a target.");
    await expect(linking.getByRole("combobox", { name: "From meaning", exact: true })).toBeFocused();
    expect(links()).toBe(0);
    await formFloor(owner, relationsPanel(owner), "Link meaning", "record-link");
    const claim = targetCandidate(await reloadConcepts(owner), "claim", claimText);
    await recordLink(owner, { meaning: endKey(1, 1, 1), target: claim.key });
    await expect(formOutcome(owner, "record-link")).toHaveText("Link recorded.");
    await expect(conceptLanding(owner, "link-1")).toBeFocused();
    await expect(linkItem(owner, 1).locator("#link-1-current-sentence")).toHaveText(`Concept 1 “Account” · meaning 1 · version 1 links to claim ${claim.handle}`);

    // Correct this link: it starts from the link's meaning; without a change reason it reports that one field, focuses it and sends nothing.
    const linkCorrections = countPosts(owner, "correct_link");
    const correctingLink = await form(linkItem(owner, 1), "Correct link");
    const linkFrom = correctingLink.getByRole("combobox", { name: "From meaning", exact: true });
    await expect(linkFrom).toHaveValue(endKey(1, 1, 1));
    await correctingLink.getByRole("button", { name: "Correct link", exact: true }).click();
    await expect(formStatus(owner, "correct-link-1")).toHaveText("Not submitted: 1 field needs attention.");
    await expect(correctingLink.getByLabel("Change reason", { exact: true })).toHaveAccessibleDescription("Enter why this is changed.");
    await expect(correctingLink.getByLabel("Change reason", { exact: true })).toBeFocused();
    await expect(linkFrom).not.toHaveAttribute("aria-invalid");
    expect(linkCorrections()).toBe(0);
    await formFloor(owner, linkItem(owner, 1), "Correct link", "correct-link-1");

    // Retract this link: without a reason it reports that one field, focuses it and sends nothing.
    const linkRetractions = countPosts(owner, "retract_link");
    const retractingLink = await form(linkItem(owner, 1), "Retract link");
    await retractingLink.getByRole("button", { name: "Retract link", exact: true }).click();
    await expect(formStatus(owner, "retract-link-1")).toHaveText("Not submitted: 1 field needs attention.");
    await expect(retractingLink.getByLabel("Change reason", { exact: true })).toHaveAccessibleDescription("Enter why this is changed.");
    await expect(retractingLink.getByLabel("Change reason", { exact: true })).toBeFocused();
    expect(linkRetractions()).toBe(0);
    await formFloor(owner, linkItem(owner, 1), "Retract link", "retract-link-1");

    // Correct this meaning: it starts from the current meaning; without a reason it reports that one field, focuses it and sends nothing.
    const corrections = countPosts(owner, "correct_meaning");
    const correcting = await form(meaningItem(owner, 1), "Correct meaning");
    await expect(correcting.getByLabel("Meaning", { exact: true })).toHaveValue(`An account is the party that is billed ${tag}`);
    await correcting.getByRole("button", { name: "Correct meaning", exact: true }).click();
    await expect(formStatus(owner, "correct-meaning-1")).toHaveText("Not submitted: 1 field needs attention.");
    await expect(correcting.getByLabel("Correction reason", { exact: true })).toHaveAccessibleDescription("Enter why the meaning is corrected.");
    await expect(correcting.getByLabel("Correction reason", { exact: true })).toBeFocused();
    await expect(correcting.getByLabel("Meaning", { exact: true })).not.toHaveAttribute("aria-invalid");
    expect(corrections()).toBe(0);
    await formFloor(owner, meaningItem(owner, 1), "Correct meaning", "correct-meaning-1");

    // Retract this relation: without a reason it reports that one field; retracted, both of its openers go, its state is named and the focus lands on it.
    const retractions = countPosts(owner, "retract_relation");
    const retracting = await form(relationItem(owner, 1), "Retract relation");
    await retracting.getByRole("button", { name: "Retract relation", exact: true }).click();
    await expect(formStatus(owner, "retract-relation-1")).toHaveText("Not submitted: 1 field needs attention.");
    await expect(retracting.getByLabel("Change reason", { exact: true })).toHaveAccessibleDescription("Enter why this is changed.");
    await expect(retracting.getByLabel("Change reason", { exact: true })).toBeFocused();
    expect(retractions()).toBe(0);
    await formFloor(owner, relationItem(owner, 1), "Retract relation", "retract-relation-1");
    await retractRelation(owner, 1, `Not a real dependency ${tag}`);
    await expect(formOpener(relationItem(owner, 1), "Retract relation")).toHaveCount(0);
    await expect(formOpener(relationItem(owner, 1), "Correct relation")).toHaveCount(0);
    await expect(formOutcome(owner, "retract-relation-1")).toHaveText("Relation retracted.");
    await expect(relationItem(owner, 1).locator("#relation-1-retracted > dt")).toHaveText(["Retracted", "Change reason"]);
    await expect(conceptLanding(owner, "relation-1")).toBeFocused();
    expect(retractions()).toBe(1);
    await onlyTopicId(owner, unique, [topic]);
  } finally {
    await fixture.close();
  }
});

test("a lost response keeps each concept form's inputs across an area move and Read again and confirms the record once", async ({ browser }) => {
  test.setTimeout(480_000);
  const fixture = await openMembersFixture(browser, "relation-list-lost");
  try {
    const [owner] = fixture.pages;
    const { directory, unique, tag } = fixture;
    const { topic } = seedMembersTopic(fixture, "relation-list-lost");
    const claimText = `Accounts are billing entities ${tag}`;
    workbench(directory, topic, OWNER, { RecordClaim: { body: claimText, form: "Claim", state: "Uncertainty", evidence: [], condition: null, scope: null, review_result: null } });
    await signInMembers(fixture.pages);
    await openConcepts(owner, topic);
    const panel = conceptsPanel(owner);
    const creates = countPosts(owner, "create_concept");

    // The creation commits but its response is lost: the form stays open with its inputs and the unknown line.
    const text = `A pilot is a first limited rollout ${tag}`;
    const lostCreation = await loseNextResponse(owner, "create_concept");
    const create = await fillConcept(panel, "Create concept", { term: "Pilot", text });
    await create.getByRole("button", { name: "Create concept", exact: true }).click();
    const createStatus = formStatus(owner, "create-concept");
    await expect(createStatus).toHaveText(formUnknown);
    const lost = lostCreation();
    const opener = formOpener(panel, "Create concept");
    const createKept = async () => {
      await expect(opener).toHaveAttribute("aria-expanded", "true");
      await expect(formRegion(owner, "create-concept")).toBeVisible();
      await expect(createStatus).toHaveText(formUnknown);
      await expect(create.getByLabel("Term", { exact: true })).toHaveValue("Pilot");
      await expect(create.getByLabel("Meaning", { exact: true })).toHaveValue(text);
    };
    await createKept();
    await formFloor(owner, panel, "Create concept", "create-concept");

    // Through an area move and the header's Read again, the same form, line and inputs stay.
    await goToArea(owner, "evidence");
    await goToArea(owner, "concepts");
    await createKept();
    await reloadConcepts(owner);
    await createKept();

    // A changed input is not sent; put back, the same request confirms the lost one: the same bytes, the same receipt, one concept.
    await create.getByLabel("Term", { exact: true }).fill("Pilot edited");
    await create.getByRole("button", { name: "Create concept", exact: true }).click();
    await expect(createStatus).toHaveText(formUnconfirmedEdited);
    expect(creates()).toBe(1);
    await create.getByLabel("Term", { exact: true }).fill("Pilot");
    const created = await conceptSubmit<CreateConceptRequest, ConceptResult>(owner, create, "Create concept", "create_concept");
    expect(created.request.postData()).toBe(lost.body);
    expect(created.result).toEqual(JSON.parse(lost.text));
    expect(creates()).toBe(2);
    expect((await reloadConcepts(owner)).concepts.map(concept => [concept.concept, concept.term])).toEqual([[1, "Pilot"]]);
    await createConcept(owner, { term: "Rollout", text: `A rollout is a staged release ${tag}` });

    // Recording a relation commits but its response is lost: the form keeps its choices and the unknown line, and the same submission confirms it once.
    const lostRelation = await loseNextResponse(owner, "record_relation");
    const relate = await form(relationsPanel(owner), "Record relation");
    await relate.getByRole("combobox", { name: "From meaning", exact: true }).selectOption(endKey(1, 1, 1));
    await relate.getByRole("combobox", { name: "Relation type", exact: true }).selectOption("depends_on");
    await relate.getByRole("combobox", { name: "To meaning", exact: true }).selectOption(endKey(2, 2, 1));
    await relate.getByRole("button", { name: "Record relation", exact: true }).click();
    await expect(formStatus(owner, "record-relation")).toHaveText(formUnknown);
    const lostRelationResponse = lostRelation();
    await expect(formOpener(relationsPanel(owner), "Record relation")).toHaveAttribute("aria-expanded", "true");
    await expect(relate.getByRole("combobox", { name: "From meaning", exact: true })).toHaveValue(endKey(1, 1, 1));
    await expect(relate.getByRole("combobox", { name: "Relation type", exact: true })).toHaveValue("depends_on");
    await expect(relate.getByRole("combobox", { name: "To meaning", exact: true })).toHaveValue(endKey(2, 2, 1));
    await formFloor(owner, relationsPanel(owner), "Record relation", "record-relation");
    const related = await conceptSubmit<RecordRelationRequest, RelationResult>(owner, relate, "Record relation", "record_relation");
    expect(related.request.postData()).toBe(lostRelationResponse.body);
    expect(related.result).toEqual(JSON.parse(lostRelationResponse.text));
    expect((await reloadConcepts(owner)).relations.map(entry => entry.relation)).toEqual([1]);

    // Retracting a link commits but its response is lost: the read then shows it retracted, yet its opener, form and unknown line stay until the same
    // submission confirms it; only then does the opener go.
    const claim = targetCandidate(await reloadConcepts(owner), "claim", claimText);
    await recordLink(owner, { meaning: endKey(1, 1, 1), target: claim.key });
    const reason = `Not relevant any more ${tag}`;
    const lostRetraction = await loseNextResponse(owner, "retract_link");
    const retract = await fillRetraction(linkItem(owner, 1), "Retract link", reason);
    await retract.getByRole("button", { name: "Retract link", exact: true }).click();
    await expect(formStatus(owner, "retract-link-1")).toHaveText(formUnknown);
    const lostRetractionResponse = lostRetraction();
    // A read already in flight can still report the link in force. Wait for the snapshot that includes the committed retraction.
    const [{ value: afterLoss }] = await Promise.all([
      conceptsRead(owner, value => value.links.some(entry => entry.link === 1 && entry.retracted !== null), 15_000),
      readAgainButton(owner).click(),
    ]);
    expect(afterLoss.links.map(({ link, retracted }) => ({ link, retracted }))).toEqual([
      { link: 1, retracted: { version: 1, recorded_by: OWNER, reason } },
    ]);
    await expect(linkItem(owner, 1).locator("dl#link-1-retracted")).toContainText(reason);
    await expect(formOpener(linkItem(owner, 1), "Retract link")).toHaveAttribute("aria-expanded", "true");
    await expect(formRegion(owner, "retract-link-1")).toBeVisible();
    await expect(formStatus(owner, "retract-link-1")).toHaveText(formUnknown);
    await expect(retract.getByLabel("Change reason", { exact: true })).toHaveValue(reason);
    await expect(formOpener(linkItem(owner, 1), "Correct link")).toHaveCount(0);
    await formFloor(owner, linkItem(owner, 1), "Retract link", "retract-link-1");
    const retracted = await conceptSubmit<RetractLinkRequest, LinkResult>(owner, retract, "Retract link", "retract_link");
    expect(retracted.request.postData()).toBe(lostRetractionResponse.body);
    expect(retracted.result).toEqual(JSON.parse(lostRetractionResponse.text));
    await expect(formOpener(linkItem(owner, 1), "Retract link")).toHaveCount(0);
    await expect(formOutcome(owner, "retract-link-1")).toHaveText("Link retracted.");

    // A correction confirmed after leaving the area: the form is closed with its sentence when the area is back, and the focus is not pulled to the meaning.
    const release = await holdNextResponse(owner, "correct_meaning");
    const correcting = await fillConcept(meaningItem(owner, 1), "Correct meaning", { text: `${text} with a rollback plan`, reason: `The rollback was missing ${tag}` });
    await correcting.getByRole("button", { name: "Correct meaning", exact: true }).click();
    await goToArea(owner, "overview");
    const settled = conceptsRead(owner, value => value.concepts[0].meanings[0].current.version === 2);
    const answered = await release();
    expect(answered.ok(), await answered.text()).toBe(true);
    await settled;
    await goToArea(owner, "concepts");
    await expect(formOpener(meaningItem(owner, 1), "Correct meaning")).toHaveAttribute("aria-expanded", "false");
    await expect(formRegion(owner, "correct-meaning-1")).toBeHidden();
    await expect(formOutcome(owner, "correct-meaning-1")).toHaveText("Meaning corrected.");
    await expect(mainContent(owner)).toBeFocused();
    await expect(conceptLanding(owner, "meaning-1")).not.toBeFocused();
    await onlyTopicId(owner, unique, [topic]);
  } finally {
    await fixture.close();
  }
});

test("a conflicted draft is kept until Read again, another member reads the same records and a refusal clears every draft", async ({ browser }) => {
  test.setTimeout(480_000);
  const fixture = await openMembersFixture(browser, "relation-list-conflict");
  try {
    const [owner, observer] = fixture.pages;
    const { unique, tag } = fixture;
    const { topic, ownerId } = seedMembersTopic(fixture, "relation-list-conflict");
    await signInMembers(fixture.pages);
    await openConcepts(owner, topic);
    await openConcepts(observer, topic);
    const original = `An account is the party that is billed ${tag}`;
    await createConcept(owner, { term: "Account", text: original });
    await expect(meaningItem(observer, 1)).toBeVisible(live);

    // The owner drafts a correction; the observer corrects the same meaning first.
    const ownerText = `An account is the party that pays ${tag}`;
    const ownerReason = `Paying matters, not billing ${tag}`;
    const draft = await fillConcept(meaningItem(owner, 1), "Correct meaning", { text: ownerText, reason: ownerReason });
    const observerText = `An account is the billed party and its ledger ${tag}`;
    await correctMeaning(observer, 1, { text: observerText, reason: `The ledger was missing ${tag}` });
    await expect(meaningItem(owner, 1).locator("#meaning-1-current")).toContainText(observerText, live);

    // The owner's submission is a conflict: the shared sentence, the inputs kept.
    await draft.getByRole("button", { name: "Correct meaning", exact: true }).click();
    const status = formStatus(owner, "correct-meaning-1");
    await expect(status).toHaveText(conflicted);
    await expect(draft.getByLabel("Meaning", { exact: true })).toHaveValue(ownerText);
    await expect(draft.getByLabel("Correction reason", { exact: true })).toHaveValue(ownerReason);
    await formFloor(owner, meaningItem(owner, 1), "Correct meaning", "correct-meaning-1");

    // The header's Read again on another area discards the conflicted draft: back on the concepts, the form starts again from the current version.
    await goToArea(owner, "overview");
    const reread = conceptsRead(owner, value => value.concepts[0].meanings[0].current.version === 2);
    await readAgainButton(owner).click();
    await reread;
    await goToArea(owner, "concepts");
    await expect(formOpener(meaningItem(owner, 1), "Correct meaning")).toHaveAttribute("aria-expanded", "true");
    await expect(formRegion(owner, "correct-meaning-1")).toBeVisible();
    await expect(status).toHaveCount(0);
    const restarted = await form(meaningItem(owner, 1), "Correct meaning");
    await expect(restarted.getByLabel("Meaning", { exact: true })).toHaveValue(observerText);
    await expect(restarted.getByLabel("Correction reason", { exact: true })).toHaveValue("");

    // The observer reads the same records and summary, and nothing of the owner's draft.
    const [ownerRead, observerRead] = [await reloadConcepts(owner), await reloadConcepts(observer)];
    expect(withoutConceptsReadTime(observerRead)).toEqual(withoutConceptsReadTime(ownerRead));
    for (const page of [owner, observer]) await expect(relationListSummary(page).locator(":scope > p")).toHaveText(["Concepts: 1 · meanings: 1"]);
    expect(await meaningItem(observer, 1).locator("#meaning-1-current").innerText()).toBe(await meaningItem(owner, 1).locator("#meaning-1-current").innerText());
    await expect(formOpener(meaningItem(observer, 1), "Correct meaning")).toHaveAttribute("aria-expanded", "false");
    await noLeaks(observer, [ownerText, ownerReason]);
    await onlyTopicId(owner, unique, [topic]);

    // The observer leaves a draft open and is removed: the frame's one refusal screen, nothing of the topic, the records or the draft.
    const observerDraft = `A draft the observer never sent ${tag}`;
    await fillConcept(conceptsPanel(observer), "Create concept", { term: "Draft term", text: observerDraft });
    run(["admin", "topic-member", "remove", "--topic", topic, "--actor-id", ownerId, "--member-handle", OBSERVER]);
    await expect(observer.getByRole("heading", { name: topicUnavailable, exact: true })).toBeVisible(cliLive);
    await expect(conceptsPanel(observer)).toHaveCount(0);
    const secrets = [`relation-list-conflict ${unique}`, "Account", observerText, original, observerDraft, "Draft term"];
    await noLeaks(observer, secrets);

    // Every address of the topic's five screens is the same refusal screen.
    const seen: string[] = [];
    for (const path of [routes.topic(topic), routes.evidence(topic), routes.understanding(topic), routes.decision(topic), routes.concepts(topic)]) {
      await observer.goto(path);
      await expect(observer.getByRole("main").getByRole("heading", { name: topicUnavailable, exact: true })).toBeVisible();
      await noLeaks(observer, secrets);
      seen.push(await observer.getByRole("main").ariaSnapshot());
    }
    expect(new Set(seen).size).toBe(1);
  } finally {
    await fixture.close();
  }
});
