import { mkdtempSync, rmSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { randomUUID } from "node:crypto";
import { expect, test } from "@playwright/test";
import type { Browser, Locator, Page, Request } from "@playwright/test";
import {
  addMeaning, cliLive, commandId, conceptItem, conceptSubmit, conceptWarning, conceptsDescription, conceptsEmpty, conceptsHeading, conceptsPanel, conceptsRead, conflict, containsJsonString,
  correctMeaning, createConcept, disclosure, events, fillConcept, formOpener, formRegion, formStatus, formUnknown, goToArea, live, loseNextResponse, conceptMaterialChoice, meaningItem,
  meaningPrevious, noConcepts, noLeaks, openConcepts, openDisclosure, openTopic, probe, recordClientAnswer, form,
  poseClientQuestion, openClientRelay, register, reloadConcepts, replay, replayText, routes, run, seedTopic, seedTopicAccounts, signIn, sourceUnavailable, conceptStatementChoice, utcDay, uuid, withoutConceptsReadTime, workbench, workspaceNav,
} from "./support";
import type { AddMeaningRequest, ConceptResult, ConceptsRead, ConceptSourceChoice, ConceptSourceRead, CorrectMeaningRequest, CreateConceptRequest } from "./support";

const handles = ["tracer_owner", "tracer_observer", "tracer_consultant"] as const;
const [OWNER, OBSERVER, CONSULTANT] = handles;
const passwords = [process.env.TRACER_OWNER_PASSWORD, process.env.TRACER_OBSERVER_PASSWORD, process.env.TRACER_CONSULTANT_PASSWORD];
if (!process.env.IDEAPOT_CLI || passwords.some(value => !value)) throw new Error("Set IDEAPOT_CLI and all three TRACER account passwords");

// Exact S-06 strings (crates/web/src/i18n/en.rs) and the fixed key sets of its requests, results and read (crates/wire/src/concept.rs).
const formerMember = "a former member";
const topicUnavailable = "Topic unavailable";
const resultKeys = ["concept", "cursor", "meaning", "version"];
const readKeys = ["candidate_snapshot", "concepts", "link_snapshot", "links", "material_candidates", "read_at_micros", "relations", "schema_version", "statement_candidates", "target_candidates", "target_snapshot", "topic_version"];
const createKeys = ["candidate_snapshot", "command_id", "sources", "term", "text", "topic_id"];
const addKeys = ["candidate_snapshot", "command_id", "concept", "sources", "text", "topic_id"];
const correctKeys = ["candidate_snapshot", "command_id", "concept", "meaning", "reason", "sources", "text", "topic_id", "version"];
const versionKeys = ["reason", "recorded_by", "sources", "text", "version"];
const sourceKeys = ["current_version", "handle", "kind", "title", "version"];
const notificationKeys = ["cursor", "kind", "schema_version", "topic_id"];

type Fixture = { directory: string; unique: string; tag: string; pages: Page[]; close: () => Promise<void> };

/** Three signed-out pages (owner, observer, consultant) and a temporary directory. `tag` is a short marker that is not UUID-shaped. */
async function open(browser: Browser, label: string): Promise<Fixture> {
  const directory = mkdtempSync(join(tmpdir(), `ideapot-concepts-${label}-`));
  const contexts = await Promise.all(handles.map(() => browser.newContext()));
  try {
    const pages = await Promise.all(contexts.map(context => context.newPage()));
    const unique = randomUUID();
    return {
      directory, unique, tag: unique.slice(0, 8), pages,
      close: async () => { await Promise.all(contexts.map(context => context.close())); rmSync(directory, { recursive: true, force: true }); },
    };
  } catch (error) {
    await Promise.all(contexts.map(context => context.close()));
    rmSync(directory, { recursive: true, force: true });
    throw error;
  }
}

/**
 * Seeds a topic owned by `tracer_owner` (related) with `tracer_observer` a member, and a second topic that only `tracer_consultant` belongs to,
 * so the consultant has an account but is no member of the first.
 */
function seed(fixture: Fixture): { topic: string; ownerId: string } {
  const { unique, directory } = fixture;
  const seeded = seedTopicAccounts(directory, `concepts-${unique}`, {
    owner: OWNER, title: `Concepts ${unique}`, purpose: "Record what each member means by the same term", members: [OBSERVER], related: [{ handle: OWNER, reason: `Owns the glossary ${unique}` }],
  });
  seedTopic(directory, `concepts-outside-${unique}`, {
    owner: OWNER, title: `Concepts outside ${unique}`, purpose: "Give the consultant an account outside the topic", members: [CONSULTANT], related: [{ handle: OWNER, reason: `Owns the outside topic ${unique}` }],
  });
  return { topic: seeded.topic, ownerId: seeded.accountId(OWNER) };
}

async function signInAll(pages: Page[]) {
  for (const [index, page] of pages.entries()) await signIn(page, handles[index], passwords[index]!);
}

/** The material a candidate list names by `title`. */
function candidate(read: ConceptsRead, title: string) {
  const found = read.material_candidates.find(material => material.title === title);
  expect(found, `candidate ${title}`).toBeDefined();
  return found!;
}

/** The request body's sources of the materials named by `titles` (in candidate-number order) and then the statements named by `statements`. */
function chosen(read: ConceptsRead, titles: string[], statements: number[] = []): ConceptSourceChoice[] {
  const materials = titles.map(title => candidate(read, title)).sort((a, b) => a.handle - b.handle).map((material): ConceptSourceChoice => ({ kind: "material", handle: material.handle, version: material.version }));
  return [...materials, ...statements.map((statement): ConceptSourceChoice => ({ kind: "statement", handle: statement, version: read.statement_candidates.find(entry => entry.statement === statement)!.version }))];
}

/** The text of the source list shown by the version `locator` is a definition list of. */
const sourceLines = (locator: Locator) => locator.locator("dd ul > li");

/**
 * The form `name` (ids `base`) in `scope` stays open after a lost response: its opener says so, its region shows, its status line is the unknown
 * outcome and every input is what was typed (`values`: label and value) or chosen (`checked`: source labels). Returns the form.
 */
async function keptUnknown(page: Page, scope: Locator, name: string, base: string, values: [string, string][], checked: string[] = []): Promise<Locator> {
  await expect(formOpener(scope, name)).toHaveAttribute("aria-expanded", "true");
  await expect(formRegion(page, base)).toBeVisible();
  await expect(formStatus(page, base)).toHaveText(formUnknown);
  await expect(formStatus(page, base)).toHaveAttribute("role", "alert");
  const target = await form(scope, name);
  for (const [label, value] of values) await expect(target.getByLabel(label, { exact: true })).toHaveValue(value);
  for (const label of checked) await expect(target.getByRole("checkbox", { name: label, exact: true })).toBeChecked();
  return target;
}

/** Opens the concepts area by following the navigation's Concepts link from the topic overview, marked as the current place, and returns the read it applied. */
async function openFromTopic(page: Page, topic: string) {
  return openConcepts(page, topic, async () => {
    await openTopic(page, topic);
    const link = workspaceNav(page).getByRole("link", { name: "Concepts", exact: true });
    await expect(link).toHaveAttribute("href", routes.concepts(topic));
    await expect(link).not.toHaveAttribute("aria-current", "page");
    await link.click();
    await expect(page).toHaveURL(new RegExp(`/topics/${topic}/concepts$`));
    await expect(link).toHaveAttribute("aria-current", "page");
  });
}

/**
 * The reflected-read request the page's concepts area sends for `topic` when it is opened, to replay with other bodies. Only a member's frame
 * draws the area (a non-member's frame refuses first), so a non-member replays a member's request with its own session.
 */
async function readRequest(page: Page, topic: string): Promise<Request> {
  const sent = page.waitForRequest(candidateRequest => candidateRequest.url().includes("read_concepts_reflected") && candidateRequest.postDataJSON()?.topic_id === topic);
  await page.goto(routes.concepts(topic));
  return sent;
}

/** How many content-free `concept` notifications of `topic` the page's probe has seen. */
const conceptEvents = async (page: Page, topic: string) => (await events(page)).filter(entry => entry.notification.kind === "concept" && entry.notification.topic_id === topic).length;

type ReplayedRequest = { command_id: string; topic_id: string; candidate_snapshot: number; sources: ConceptSourceChoice[] };

/** A copy of the raw posted body `body` (`{ request }`) with a new command id and the given changes. */
function reissue(body: string, change: { topic?: string; snapshot?: number; sources?: ConceptSourceChoice[] } = {}): string {
  const posted: { request: ReplayedRequest } = JSON.parse(body);
  const request = posted.request;
  request.command_id = randomUUID();
  if (change.topic) request.topic_id = change.topic;
  if (change.snapshot !== undefined) request.candidate_snapshot = change.snapshot;
  if (change.sources) request.sources = change.sources;
  return JSON.stringify(posted);
}

test("two members record independent meanings of the same spelling and an independent concept, see sources, authors and versions, and one corrects the other's meaning with a reason and a new source", async ({ browser }) => {
  test.setTimeout(420_000);
  const fixture = await open(browser, "independent");
  try {
    const [owner, observer] = fixture.pages;
    const { directory, tag } = fixture;
    const { topic } = seed(fixture);
    const interview = `Interview notes ${tag}`;
    const callLog = `Call log ${tag}`;
    register(directory, topic, interview);
    register(directory, topic, callLog);
    await signInAll(fixture.pages);

    // The client's words are a source any member may cite: one statement on S-11.
    await openClientRelay(owner, topic);
    await poseClientQuestion(owner, `Which accounts matter first ${tag}?`);
    await recordClientAnswer(owner, 1, { quote: `The billing accounts matter first ${tag}.`, speaker: `Ms. Han ${tag}`, channel: "email", date: utcDay(-1) });

    // The concepts area is reached from the navigation and starts empty, with the fixed heading and description, and no relation, claim or decision is shown.
    const opened = await openFromTopic(owner, topic);
    await openConcepts(observer, topic);
    expect(Object.keys(opened.value).sort()).toEqual(readKeys);
    expect(opened.value).toMatchObject({ schema_version: 1, concepts: [] });
    expect(opened.value.material_candidates.map(material => material.title).sort()).toEqual([callLog, interview].sort());
    expect(opened.value.statement_candidates).toEqual([{ statement: 1, version: 1 }]);
    await expect(conceptsPanel(owner).getByRole("heading", { name: conceptsHeading, exact: true })).toBeVisible();
    await expect(conceptsPanel(owner).getByText(conceptsDescription, { exact: true })).toBeVisible();
    await expect(conceptsEmpty(owner)).toHaveText(noConcepts);
    await expect(conceptsPanel(owner).locator("article")).toHaveCount(0);

    // Every form opens in place from its opener, closed by default, with the public-sharing warning right before its save action.
    const closed = formOpener(conceptsPanel(owner), "Create concept");
    await expect(closed).toHaveCount(1);
    await expect(closed).toHaveAttribute("aria-expanded", "false");
    await expect(formRegion(owner, "create-concept")).toBeHidden();

    // The browser refuses the same input as the server and sends nothing: a blank term and meaning, raw control characters (also at the edges) and an overlong term.
    // Every problem is reported at once with their count, and the focus goes to the first.
    let posted = 0;
    const count = (request: Request) => { if (request.method() === "POST" && request.url().includes("create_concept")) posted += 1; };
    owner.on("request", count);
    const create = await fillConcept(conceptsPanel(owner), "Create concept", { term: "   ", text: " \n " });
    await expect(create.getByText(conceptWarning, { exact: true })).toBeVisible();
    const save = create.getByRole("button", { name: "Create concept", exact: true });
    await expect(save).toHaveAccessibleDescription(conceptWarning);
    await save.click();
    const term = create.getByRole("textbox", { name: "Term", exact: true });
    const meaning = create.getByRole("textbox", { name: "Meaning", exact: true });
    const createStatus = formStatus(owner, "create-concept");
    await expect(createStatus).toHaveText("Not submitted: 2 fields need attention.");
    await expect(term).toHaveAccessibleDescription("Enter the term.");
    await expect(meaning).toHaveAccessibleDescription("Enter the meaning.");
    await expect(term).toBeFocused();
    await term.fill("\u0007Account");
    await meaning.fill("A billing party\u0007");
    await save.click();
    await expect(createStatus).toHaveText("Not submitted: 2 fields need attention.");
    await expect(term).toHaveAccessibleDescription("Remove control characters and line breaks from the term.");
    await expect(meaning).toHaveAccessibleDescription("Remove control characters from the meaning.");
    await expect(term).toBeFocused();
    await term.fill("a".repeat(121));
    await meaning.fill("ok");
    await save.click();
    await expect(createStatus).toHaveText("Not submitted: 1 field needs attention.");
    await expect(term).toHaveAccessibleDescription("Keep the term to 120 characters or fewer.");
    await expect(meaning).not.toHaveAttribute("aria-invalid");
    await expect(term).toBeFocused();
    expect(posted).toBe(0);
    owner.off("request", count);

    // Both members' notification streams start now: each command below is one content-free `concept` notification of this topic.
    await probe(owner);
    await probe(observer);

    // The owner creates the concept `Account` with a first meaning citing the interview notes and client statement 1.
    const textA = `An account is the party that is billed ${tag}`;
    const ownerSees = conceptsRead(owner, value => value.concepts.length === 1);
    const observerSees = conceptsRead(observer, value => value.concepts.length === 1);
    const created = await createConcept(owner, { term: "Account", text: textA, sources: [conceptMaterialChoice(interview), conceptStatementChoice(1)] });
    expect(Object.keys(created.payload.request).sort()).toEqual(createKeys);
    expect(created.payload.request).toEqual({
      command_id: commandId, topic_id: topic, term: "Account", text: textA, candidate_snapshot: opened.value.candidate_snapshot,
      sources: chosen(opened.value, [interview], [1]),
    });
    // The server's candidate snapshot is exactly representable by a JSON number read as a double.
    expect(opened.value.candidate_snapshot).toBeLessThanOrEqual(Number.MAX_SAFE_INTEGER);
    expect(Number.isSafeInteger(opened.value.candidate_snapshot)).toBe(true);
    expect(Object.keys(created.result).sort()).toEqual(resultKeys);
    expect(created.result).toMatchObject({ concept: 1, meaning: 1, version: 1 });
    await ownerSees;
    await observerSees;

    // The observer reads it live, as recorded by the owner, with both sources by title and number, never by a candidate number or id.
    await expect(conceptItem(observer, 1)).toBeVisible(live);
    const firstRead = await reloadConcepts(observer);
    expect(Object.keys(firstRead.concepts[0]).sort()).toEqual(["concept", "meanings", "recorded_by", "term"]);
    expect(Object.keys(firstRead.concepts[0].meanings[0].current).sort()).toEqual(versionKeys);
    for (const source of firstRead.concepts[0].meanings[0].current.sources) expect(Object.keys(source).sort()).toEqual(sourceKeys);
    expect(firstRead.concepts).toEqual([{
      concept: 1, term: "Account", recorded_by: OWNER,
      meanings: [{
        meaning: 1, previous: [],
        current: {
          version: 1, text: textA, recorded_by: OWNER, reason: null,
          sources: [
            { kind: "material", handle: candidate(firstRead, interview).handle, title: interview, version: 1, current_version: 1 },
            { kind: "statement", handle: 1, title: null, version: 1, current_version: 1 },
          ],
        },
      }],
    }]);

    // The observer adds a new, independent meaning under the chosen concept (citing the call log) and creates a separate concept with the same spelling.
    const textB = `An account is a login identity ${tag}`;
    const added = await addMeaning(observer, 1, { text: textB, sources: [conceptMaterialChoice(callLog)] });
    expect(Object.keys(added.payload.request).sort()).toEqual(addKeys);
    expect(added.payload.request).toEqual({
      command_id: commandId, topic_id: topic, concept: 1, text: textB, candidate_snapshot: firstRead.candidate_snapshot, sources: chosen(firstRead, [callLog]),
    });
    expect(added.result).toMatchObject({ concept: 1, meaning: 2, version: 1 });
    const textC = `An account is a ledger heading ${tag}`;
    const second = await createConcept(observer, { term: "Account", text: textC });
    expect(second.payload.request).toEqual({ command_id: commandId, topic_id: topic, term: "Account", text: textC, candidate_snapshot: firstRead.candidate_snapshot, sources: [] });
    expect(second.result).toMatchObject({ concept: 2, meaning: 3, version: 1 });
    await expect(conceptItem(owner, 2)).toBeVisible(live);
    await expect(meaningItem(owner, 2)).toBeVisible(live);

    // Nothing was merged by spelling: two concepts named Account, three meanings, each with its own recorder, in number order.
    for (const page of [owner, observer]) {
      await expect(conceptsPanel(page).locator("ol#concept-list > li")).toHaveCount(2);
      await expect(conceptItem(page, 1).getByRole("heading", { level: 3 })).toHaveText("Concept 1: Account");
      await expect(conceptItem(page, 2).getByRole("heading", { level: 3 })).toHaveText("Concept 2: Account");
      await expect(conceptItem(page, 1).locator("ol#concept-1-meanings > li")).toHaveText([new RegExp(`^Meaning 1[\\s\\S]*${textA}`), new RegExp(`^Meaning 2[\\s\\S]*${textB}`)]);
      await expect(conceptItem(page, 2).locator("ol#concept-2-meanings > li")).toHaveText([new RegExp(`^Meaning 3[\\s\\S]*${textC}`)]);
      await expect(conceptItem(page, 1).locator(":scope > p").first()).toHaveText(`Recorded by ${OWNER}`);
      await expect(conceptItem(page, 2).locator(":scope > p").first()).toHaveText(`Recorded by ${OBSERVER}`);
    }

    // The observer corrects the owner's meaning 1: the form starts with that version's selectable sources checked, and the observer adds one more with the reason.
    const correction = await fillConcept(meaningItem(observer, 1), "Correct meaning", { text: "x", reason: "x" });
    await expect(correction.getByRole("checkbox", { name: conceptMaterialChoice(interview), exact: true })).toBeChecked();
    await expect(correction.getByRole("checkbox", { name: conceptStatementChoice(1), exact: true })).toBeChecked();
    await expect(correction.getByRole("checkbox", { name: conceptMaterialChoice(callLog), exact: true })).not.toBeChecked();
    await expect(correction.getByText(conceptWarning, { exact: true })).toBeVisible();
    const preCorrection = await reloadConcepts(observer);
    const textA2 = `An account is the party that is billed and the ledger it is billed on ${tag}`;
    const reason = `The first wording missed the ledger ${tag}`;
    const corrected = await correctMeaning(observer, 1, { text: textA2, reason, sources: [conceptMaterialChoice(callLog)] });
    expect(Object.keys(corrected.payload.request).sort()).toEqual(correctKeys);
    expect(corrected.payload.request).toEqual({
      command_id: commandId, topic_id: topic, concept: 1, meaning: 1, version: 1, text: textA2, reason,
      candidate_snapshot: preCorrection.candidate_snapshot, sources: chosen(preCorrection, [interview, callLog], [1]),
    });
    expect(corrected.result).toMatchObject({ concept: 1, meaning: 1, version: 2 });

    // Both members read the same v2 with its recorder, reason and sources, v1 with its original recorder and sources, the other meaning and the other concept unchanged.
    await expect(meaningItem(owner, 1)).toContainText(textA2, live);
    const [ownerRead, observerRead] = [await reloadConcepts(owner), await reloadConcepts(observer)];
    expect(withoutConceptsReadTime(ownerRead)).toEqual(withoutConceptsReadTime(observerRead));
    const [account, ledger] = ownerRead.concepts;
    expect(account.meanings.map(entry => [entry.meaning, entry.current.version, entry.current.recorded_by, entry.previous.length])).toEqual([[1, 2, OBSERVER, 1], [2, 1, OBSERVER, 0]]);
    const [current] = account.meanings;
    const sourceOf = (title: string | null, kind: ConceptSourceRead["kind"] = "material") => ({ kind, handle: kind === "statement" ? 1 : candidate(ownerRead, title!).handle, title, version: 1, current_version: 1 });
    // A correction no recorded link reaches still says what it reached (nothing linked), never "no impact" (7.7).
    const noLinks = { decision: "not_reached", claims: [], wordings: [], officials: [], statements: [], dependent_meanings: [] };
    expect(current.current).toEqual({ version: 2, text: textA2, recorded_by: OBSERVER, reason, correction_impact: noLinks, sources: [sourceOf(interview), sourceOf(callLog), sourceOf(null, "statement")].sort((a, b) => (a.kind === b.kind ? a.handle - b.handle : a.kind === "material" ? -1 : 1)) });
    expect(current.previous).toEqual([{ version: 1, text: textA, recorded_by: OWNER, reason: null, sources: firstRead.concepts[0].meanings[0].current.sources }]);
    expect(account.meanings[1].current).toMatchObject({ version: 1, text: textB, recorded_by: OBSERVER, reason: null });
    expect(ledger).toMatchObject({ concept: 2, term: "Account", recorded_by: OBSERVER });
    expect(ledger.meanings).toEqual([{ meaning: 3, previous: [], current: { version: 1, text: textC, recorded_by: OBSERVER, reason: null, sources: [] } }]);
    expect(withoutConceptsReadTime(ownerRead).concepts.length).toBe(2);
    expect(JSON.stringify(ownerRead)).not.toMatch(uuid);

    for (const page of [owner, observer]) {
      // Labels of a version: the sources block exists only for a version that has sources, and the earlier versions are a labelled list, on demand.
      await expect(meaningItem(page, 1).locator("#meaning-1-current > dt")).toHaveText(["Meaning", "Version", "Recorded by", "Correction reason", "Sources"]);
      await expect(meaningItem(page, 1).locator("#meaning-1-current > dd").nth(1)).toHaveText("2");
      await expect(meaningItem(page, 1).locator("#meaning-1-current > dd").nth(2)).toHaveText(OBSERVER);
      await expect(meaningItem(page, 1).locator("#meaning-1-current > dd").nth(3)).toHaveText(reason);
      await expect(sourceLines(meaningItem(page, 1).locator("#meaning-1-current"))).toHaveText(
        current.current.sources.map(source => (source.kind === "material" ? `Material: ${source.title} · Version ${source.version}` : `Statement ${source.handle} · Version ${source.version}`)),
      );
      const earlier = meaningPrevious(meaningItem(page, 1), 1);
      await expect(earlier).toHaveCount(1);
      await openDisclosure(meaningItem(page, 1), "Previous versions");
      const previous = meaningItem(page, 1).getByRole("list", { name: "Previous versions", exact: true });
      await expect(previous.locator(":scope > li")).toHaveCount(1);
      await expect(previous.locator("#meaning-1-v1 > dl > dt")).toHaveText(["Meaning", "Version", "Recorded by", "Sources"]);
      await expect(previous.locator("#meaning-1-v1 > dl > dd").first()).toHaveText(textA);
      await expect(previous.locator("#meaning-1-v1 > dl > dd").nth(2)).toHaveText(OWNER);
      await expect(meaningItem(page, 2).locator("#meaning-2-current > dt")).toHaveText(["Meaning", "Version", "Recorded by", "Sources"]);
      await expect(meaningItem(page, 3).locator("#meaning-3-current > dt")).toHaveText(["Meaning", "Version", "Recorded by"]);
      await expect(disclosure(conceptsPanel(page), "Previous versions")).toHaveCount(1);
      await expect(conceptsPanel(page).getByText("No visible sources.")).toHaveCount(0);
      expect((await conceptsPanel(page).innerHTML()).replace(/data-reflected-cursor="[^"]*"/g, "")).not.toMatch(uuid);
    }
    // Both viewers read the same recorded versions, word for word (the observer's own success sentence is not part of the record).
    for (const record of ["#meaning-1-current", "#meaning-1-previous"]) expect(await meaningItem(owner, 1).locator(record).innerText()).toBe(await meaningItem(observer, 1).locator(record).innerText());

    // Four commands, four content-free notifications of this topic on each member's stream.
    for (const page of [owner, observer]) {
      await expect.poll(() => conceptEvents(page, topic)).toBe(4);
      const notifications = (await events(page)).filter(entry => entry.notification.kind === "concept");
      for (const entry of notifications) expect(Object.keys(entry.notification).sort()).toEqual(notificationKeys);
    }
  } finally {
    await fixture.close();
  }
});

test("an Only-me material chosen as an explicit source is shown only to its owner while it is current, leaves no placeholder or count for anyone else, and the shared meaning stays apart from the private original", async ({ browser }) => {
  test.setTimeout(420_000);
  const fixture = await open(browser, "private");
  try {
    const [owner, observer, consultant] = fixture.pages;
    const { directory, tag } = fixture;
    const { topic } = seed(fixture);
    const publicTitle = `Public brief ${tag}`;
    const privateTitle = `Observer private notes ${tag}`;
    const privateBody = `Observer private note body ${tag}`;
    register(directory, topic, publicTitle);
    const privateMaterial = workbench(directory, topic, OBSERVER, {
      RegisterMaterial: { filename: "private-notes.md", title: privateTitle, body: `# ${privateBody}`, audience: "Only me", original_location: null, source_revision: null, authored_at_micros: null },
    }).target_id;
    await signInAll(fixture.pages);

    // Positive fences: the owner of the Only-me material may choose it, another member's candidates are the public material alone, and the consultant is no member.
    const observerOpen = await openConcepts(observer, topic);
    const ownerRequest = await readRequest(owner, topic);
    const ownerOpen = await openConcepts(owner, topic);
    expect(observerOpen.value.material_candidates.map(material => material.title).sort()).toEqual([privateTitle, publicTitle].sort());
    expect(ownerOpen.value.material_candidates.map(material => material.title)).toEqual([publicTitle]);
    expect(containsJsonString(ownerOpen.value, privateTitle)).toBe(false);
    const observerForm = await fillConcept(conceptsPanel(observer), "Create concept", { text: "x" });
    await expect(observerForm.getByRole("checkbox", { name: conceptMaterialChoice(privateTitle), exact: true })).toBeVisible();
    const ownerForm = await fillConcept(conceptsPanel(owner), "Create concept", { text: "x" });
    await expect(ownerForm.getByRole("checkbox", { name: conceptMaterialChoice(publicTitle), exact: true })).toBeVisible();
    await expect(ownerForm.getByRole("checkbox", { name: conceptMaterialChoice(privateTitle), exact: true })).toHaveCount(0);
    // A non-member's frame refuses before any area is drawn: the concepts read is never sent from that page, so its replays below reuse the owner's request.
    await consultant.goto(routes.concepts(topic));
    await expect(consultant.getByRole("heading", { name: topicUnavailable, exact: true })).toBeVisible();
    await expect(conceptsPanel(consultant)).toHaveCount(0);

    // The observer publishes three concepts: one citing the private notes and the public brief, one citing only the brief, one citing only the private notes.
    const mixed = `A ledger is the book of accounts ${tag}`;
    const publicOnly = `A ledger is also a shared brief ${tag}`;
    const privateOnly = `A balance is what the book shows ${tag}`;
    const ownerSees = conceptsRead(owner, value => value.concepts.length === 3);
    await createConcept(observer, { term: "Ledger", text: mixed, sources: [conceptMaterialChoice(privateTitle), conceptMaterialChoice(publicTitle)] });
    await createConcept(observer, { term: "Ledger", text: publicOnly, sources: [conceptMaterialChoice(publicTitle)] });
    await createConcept(observer, { term: "Balance", text: privateOnly, sources: [conceptMaterialChoice(privateTitle)] });
    await ownerSees;

    // The owner of the private notes sees them by title and version where they were chosen, beside the public brief.
    const observerRead = await reloadConcepts(observer);
    const titlesOf = (sources: ConceptSourceRead[]) => sources.map(source => source.title);
    expect(observerRead.concepts.map(entry => titlesOf(entry.meanings[0].current.sources).sort())).toEqual([[privateTitle, publicTitle].sort(), [publicTitle], [privateTitle]]);
    for (const [number, title] of [[1, privateTitle], [3, privateTitle]] as const) await expect(meaningItem(observer, number).locator("#meaning-" + number + "-current")).toContainText(`Material: ${title} · Version 1`);
    await expect(sourceLines(meaningItem(observer, 1).locator("#meaning-1-current"))).toHaveCount(2);

    // Every other member's read is the same shared meanings, with the private notes absent: the same source list a concept citing only the brief has, and no Sources block at all
    // where only the private notes were chosen. Nothing marks the difference: no placeholder, count, number or timing line.
    const ownerRead = await reloadConcepts(owner);
    expect(ownerRead.concepts.map(entry => [entry.concept, entry.term, entry.meanings[0].current.text])).toEqual(observerRead.concepts.map(entry => [entry.concept, entry.term, entry.meanings[0].current.text]));
    const [mixedMeaning, publicMeaning, privateMeaning] = ownerRead.concepts.map(entry => entry.meanings[0].current);
    expect(mixedMeaning.sources).toEqual([{ kind: "material", handle: candidate(ownerRead, publicTitle).handle, title: publicTitle, version: 1, current_version: 1 }]);
    expect(mixedMeaning.sources).toEqual(publicMeaning.sources);
    expect(privateMeaning.sources).toEqual([]);
    expect(ownerRead.material_candidates).toEqual([{ handle: 1, title: publicTitle, version: 1 }]);
    expect(ownerRead.statement_candidates).toEqual([]);
    await expect(sourceLines(meaningItem(owner, 1).locator("#meaning-1-current"))).toHaveText([`Material: ${publicTitle} · Version 1`]);
    await expect(sourceLines(meaningItem(owner, 2).locator("#meaning-2-current"))).toHaveText([`Material: ${publicTitle} · Version 1`]);
    await expect(meaningItem(owner, 1).locator("#meaning-1-current > dt")).toHaveText(["Meaning", "Version", "Recorded by", "Sources"]);
    await expect(meaningItem(owner, 3).locator("#meaning-3-current > dt")).toHaveText(["Meaning", "Version", "Recorded by"]);
    await expect(conceptsPanel(owner).getByText("No visible sources.")).toHaveCount(0);

    // Neither the raw responses nor the DOM of anyone but the owner of the notes carry the title, the original or the Only-me audience; the non-member gets the unknown-topic answer.
    const body = { topic_id: topic, minimum: null };
    const ownerRaw = await replay(owner, ownerRequest, body);
    expect(ownerRaw.ok, ownerRaw.text).toBe(true);
    for (const secret of [privateTitle, privateBody, "Only me"]) expect(ownerRaw.text).not.toContain(secret);
    const observerRaw = await replay(observer, ownerRequest, body);
    expect(observerRaw.text).toContain(privateTitle);
    expect(observerRaw.text).not.toContain(privateBody);
    const outsider = await replay(consultant, ownerRequest, body);
    const unknown = await replay(consultant, ownerRequest, { topic_id: randomUUID(), minimum: null });
    expect(outsider.ok).toBe(false);
    expect(outsider.text).toContain("not found");
    expect(outsider).toEqual(unknown);
    for (const secret of [privateTitle, privateBody, publicTitle, "Ledger", mixed]) expect(outsider.text).not.toContain(secret);
    await noLeaks(owner, [privateTitle, privateBody]);
    await noLeaks(consultant, [privateTitle, privateBody, publicTitle, "Ledger", mixed]);
    // The shared meaning bodies are the observer's explicit input: the private original is never copied into any read, even the observer's own.
    for (const read of [ownerRead, observerRead]) expect(containsJsonString(read, privateBody)).toBe(false);
    await noLeaks(observer, [privateBody]);

    // After withdrawal nobody sees the private notes: not their owner either, in a source or a candidate, while the shared meanings and the public source stay.
    const dropped = conceptsRead(observer, value => !containsJsonString(value, privateTitle) && value.concepts.length === 3);
    workbench(directory, topic, OBSERVER, { WithdrawMaterial: { material_id: privateMaterial, reason: `Private notes withdrawn ${tag}` } });
    const after = (await dropped).value;
    expect(after.material_candidates.map(material => material.title)).toEqual([publicTitle]);
    expect(after.concepts.map(entry => titlesOf(entry.meanings[0].current.sources))).toEqual([[publicTitle], [publicTitle], []]);
    expect(after.concepts.map(entry => entry.meanings[0].current.text)).toEqual([mixed, publicOnly, privateOnly]);
    await expect(conceptsPanel(observer)).not.toContainText(privateTitle, live);
    await expect(meaningItem(observer, 3).locator("#meaning-3-current > dt")).toHaveText(["Meaning", "Version", "Recorded by"]);
    await expect(sourceLines(meaningItem(observer, 1).locator("#meaning-1-current"))).toHaveText([`Material: ${publicTitle} · Version 1`]);
    await expect(conceptsPanel(observer)).toContainText(privateOnly);
    // The creation form, opened again after the three confirmed creations, offers the public brief and no longer the withdrawn notes.
    const reopened = await form(conceptsPanel(observer), "Create concept");
    await expect(reopened.getByRole("checkbox", { name: conceptMaterialChoice(publicTitle), exact: true })).toBeVisible();
    await expect(reopened.getByRole("checkbox", { name: conceptMaterialChoice(privateTitle), exact: true })).toHaveCount(0);
    const finalOwner = await replay(owner, ownerRequest, body);
    const finalObserver = await replay(observer, ownerRequest, body);
    for (const raw of [finalOwner, finalObserver]) {
      expect(raw.ok, raw.text).toBe(true);
      for (const secret of [privateTitle, privateBody]) expect(raw.text).not.toContain(secret);
    }
    // The owner's view of the shared meanings did not move at all.
    expect(JSON.parse(finalOwner.text).value.concepts).toEqual(ownerRead.concepts);
    await noLeaks(observer, [privateTitle, privateBody]);
    await noLeaks(owner, [privateTitle, privateBody]);
    await noLeaks(consultant, [privateTitle, privateBody]);
    expect(ownerRead.concepts).toHaveLength(3);
  } finally {
    await fixture.close();
  }
});

test("lost S-06 responses are recovered with the byte-identical request through live updates, Reload and a changed candidate set, giving one concept and one correction, and a removed member's replay is not found", async ({ browser }) => {
  test.setTimeout(480_000);
  const fixture = await open(browser, "recovery");
  try {
    const [owner, observer] = fixture.pages;
    const { directory, tag } = fixture;
    const { topic, ownerId } = seed(fixture);
    const brief = `Pilot brief ${tag}`;
    const memo = `Rollout memo ${tag}`;
    register(directory, topic, brief);
    register(directory, topic, memo);
    await signInAll(fixture.pages);
    const ownerOpen = await openConcepts(owner, topic);
    // The last reflected-read request the owner's S-06 sent, to replay a read as it is.
    let lastRead: Request | undefined;
    owner.on("request", sent => { if (sent.url().includes("read_concepts_reflected")) lastRead = sent; });
    await openConcepts(observer, topic);
    await probe(observer);

    // The creation commits but its response is lost: the form stays open with the unknown outcome on its status line.
    const text = `A pilot is a first limited rollout ${tag}`;
    const lost = await loseNextResponse(owner, "create_concept");
    const observerSees = conceptsRead(observer, value => value.concepts.length === 1);
    const filled = await fillConcept(conceptsPanel(owner), "Create concept", { term: "Pilot", text, sources: [conceptMaterialChoice(brief)] });
    await filled.getByRole("button", { name: "Create concept", exact: true }).click();
    const createStatus = formStatus(owner, "create-concept");
    await expect(createStatus).toHaveText(formUnknown);
    await expect(createStatus).toHaveAttribute("role", "alert");
    const lostResponse = lost();
    const lostBody = JSON.parse(lostResponse.body) as { request: CreateConceptRequest };
    expect(lostBody.request).toEqual({
      command_id: commandId, topic_id: topic, term: "Pilot", text, candidate_snapshot: ownerOpen.value.candidate_snapshot, sources: chosen(ownerOpen.value, [brief]),
    });
    const lostResult = JSON.parse(lostResponse.text) as { concept: number; meaning: number; version: number; cursor: string };
    expect(Object.keys(lostResult).sort()).toEqual(resultKeys);
    expect(lostResult).toMatchObject({ concept: 1, meaning: 1, version: 1 });
    await observerSees;

    // The live update shows the committed concept while the form stays open with its inputs and the unknown line, also after Read again and an area move.
    await expect(conceptItem(owner, 1)).toBeVisible(live);
    const createKept = () => keptUnknown(owner, conceptsPanel(owner), "Create concept", "create-concept", [["Term", "Pilot"], ["Meaning", text]], [conceptMaterialChoice(brief)]);
    await createKept();
    const reloaded = await reloadConcepts(owner);
    expect(reloaded.concepts.map(entry => entry.concept)).toEqual([1]);
    await createKept();
    await goToArea(owner, "evidence");
    await goToArea(owner, "concepts");
    const createAgain = await createKept();

    // Submitting again sends the exact retained request and returns the first receipt; the form closes and the focus lands on the concept.
    const receipt = await conceptSubmit<CreateConceptRequest, ConceptResult>(owner, createAgain, "Create concept", "create_concept");
    expect(receipt.request.postData()).toBe(lostResponse.body);
    expect(receipt.result).toEqual(lostResult);
    await expect(createStatus).toHaveCount(0);
    await expect(formOpener(conceptsPanel(owner), "Create concept")).toHaveCount(1);
    const repeated = await replayText(owner, lostResponse.request, lostResponse.body);
    expect(repeated.ok, repeated.text).toBe(true);
    expect(JSON.parse(repeated.text)).toEqual(lostResult);
    for (const page of [owner, observer]) {
      const final = await reloadConcepts(page);
      expect(final.concepts.map(entry => [entry.concept, entry.meanings.length, entry.meanings[0].previous.length])).toEqual([[1, 1, 0]]);
      await expect(conceptsPanel(page).locator("ol#concept-list > li")).toHaveCount(1);
    }
    await expect.poll(() => conceptEvents(observer, topic)).toBe(1);

    // A correction with a source commits but its response is lost; meanwhile another public material changes the candidate set the request's snapshot names.
    const textB = `A pilot is a first limited rollout with a rollback plan ${tag}`;
    const why = `The first wording left out the rollback ${tag}`;
    const lostCorrection = await loseNextResponse(owner, "correct_meaning");
    const beforeLoss = await reloadConcepts(owner);
    const correcting = await fillConcept(meaningItem(owner, 1), "Correct meaning", { text: textB, reason: why, sources: [conceptMaterialChoice(memo)] });
    await expect(correcting.getByRole("checkbox", { name: conceptMaterialChoice(brief), exact: true })).toBeChecked();
    await correcting.getByRole("button", { name: "Correct meaning", exact: true }).click();
    const correctStatus = formStatus(owner, "correct-meaning-1");
    await expect(correctStatus).toHaveText(formUnknown);
    await expect(correctStatus).toHaveAttribute("role", "alert");
    const correctLost = lostCorrection();
    const correctBody = JSON.parse(correctLost.body) as { request: { candidate_snapshot: number } };
    expect(correctBody.request).toEqual({
      command_id: commandId, topic_id: topic, concept: 1, meaning: 1, version: 1, text: textB, reason: why,
      candidate_snapshot: beforeLoss.candidate_snapshot, sources: chosen(beforeLoss, [brief, memo]),
    });
    const correctReceipt = JSON.parse(correctLost.text);
    expect(correctReceipt).toMatchObject({ concept: 1, meaning: 1, version: 2 });
    expect(Object.keys(correctReceipt).sort()).toEqual(resultKeys);
    const late = `Late addendum ${tag}`;
    const moved = conceptsRead(owner, value => value.candidate_snapshot !== beforeLoss.candidate_snapshot && value.material_candidates.some(material => material.title === late) && value.concepts[0].meanings[0].current.version === 2);
    register(directory, topic, late);
    const movedRead = (await moved).value;
    expect(movedRead.candidate_snapshot).not.toBe(beforeLoss.candidate_snapshot);
    // A new request still naming the earlier candidate set is a definite conflict, and a number that names no candidate is the one unavailable-source sentence: neither writes anything.
    const stale = await replayText(owner, lostResponse.request, reissue(lostResponse.body, { sources: chosen(beforeLoss, [brief]) }));
    expect(stale.ok, stale.text).toBe(false);
    expect(stale.text).toContain(conflict);
    const currentRead = await replayText(owner, lastRead!, JSON.stringify({ topic_id: topic, minimum: null }));
    const current: ConceptsRead = JSON.parse(currentRead.text).value;
    const nameless = await replayText(owner, lostResponse.request, reissue(lostResponse.body, { snapshot: current.candidate_snapshot, sources: [{ kind: "material", handle: 99, version: 1 }] }));
    expect(nameless.ok, nameless.text).toBe(false);
    expect(nameless.text).toContain(sourceUnavailable);
    expect((await reloadConcepts(owner)).concepts.map(entry => entry.concept)).toEqual([1]);

    // The form stays open with its inputs, its pinned sources and the unknown line through the live update, Read again and an area move; the committed v2 shows.
    const correctKept = () => keptUnknown(owner, meaningItem(owner, 1), "Correct meaning", "correct-meaning-1", [["Meaning", textB], ["Correction reason", why]], [conceptMaterialChoice(brief), conceptMaterialChoice(memo)]);
    await correctKept();
    await expect(meaningItem(owner, 1).locator("#meaning-1-current")).toContainText(textB, live);
    await reloadConcepts(owner);
    await correctKept();
    await goToArea(owner, "evidence");
    await goToArea(owner, "concepts");
    const correctAgain = await correctKept();

    // Submitting again resends the identical request, with its old snapshot and sources, and returns the first receipt: one v2, never a v3.
    const confirmed = await conceptSubmit<CorrectMeaningRequest, ConceptResult>(owner, correctAgain, "Correct meaning", "correct_meaning");
    expect(confirmed.request.postData()).toBe(correctLost.body);
    expect(confirmed.result).toEqual(correctReceipt);
    await expect(correctStatus).toHaveCount(0);
    await expect(formOpener(meaningItem(owner, 1), "Correct meaning")).toHaveCount(1);
    const correctRepeated = await replayText(owner, correctLost.request, correctLost.body);
    expect(correctRepeated.ok, correctRepeated.text).toBe(true);
    expect(JSON.parse(correctRepeated.text)).toEqual(correctReceipt);
    for (const page of [owner, observer]) {
      const final = await reloadConcepts(page);
      expect(final.concepts[0].meanings.map(entry => [entry.meaning, entry.current.version, entry.previous.map(earlier => earlier.version)])).toEqual([[1, 2, [1]]]);
      expect(final.concepts[0].meanings[0].current).toMatchObject({ text: textB, reason: why, recorded_by: OWNER });
    }
    await expect.poll(() => conceptEvents(observer, topic)).toBe(2);

    // An added meaning commits but its response is lost: live updates and a Reload keep the recovery, which resends the identical request and returns the first receipt.
    const textD = `A pilot is also a staged rollout ${tag}`;
    const beforeAdd = await reloadConcepts(owner);
    const lostAdd = await loseNextResponse(owner, "add_meaning");
    const adding = await fillConcept(conceptItem(owner, 1), "Add meaning", { text: textD, sources: [conceptMaterialChoice(late)] });
    await adding.getByRole("button", { name: "Add meaning", exact: true }).click();
    const addStatus = formStatus(owner, "add-meaning-1");
    await expect(addStatus).toHaveText(formUnknown);
    await expect(addStatus).toHaveAttribute("role", "alert");
    const addLost = lostAdd();
    const addBody = JSON.parse(addLost.body) as { request: AddMeaningRequest };
    expect(addBody.request).toEqual({ command_id: commandId, topic_id: topic, concept: 1, text: textD, candidate_snapshot: beforeAdd.candidate_snapshot, sources: chosen(beforeAdd, [late]) });
    const addReceipt = JSON.parse(addLost.text) as { concept: number; meaning: number; version: number; cursor: string };
    expect(Object.keys(addReceipt).sort()).toEqual(resultKeys);
    expect(addReceipt).toMatchObject({ concept: 1, meaning: 2, version: 1 });
    await expect(meaningItem(owner, 2)).toBeVisible(live);
    const addKept = () => keptUnknown(owner, conceptItem(owner, 1), "Add meaning", "add-meaning-1", [["Meaning", textD]], [conceptMaterialChoice(late)]);
    await addKept();
    await reloadConcepts(owner);
    await addKept();
    await goToArea(owner, "evidence");
    await goToArea(owner, "concepts");
    const addAgain = await addKept();
    const addConfirmed = await conceptSubmit<AddMeaningRequest, ConceptResult>(owner, addAgain, "Add meaning", "add_meaning");
    expect(addConfirmed.request.postData()).toBe(addLost.body);
    expect(addConfirmed.result).toEqual(addReceipt);
    await expect(addStatus).toHaveCount(0);
    await expect(formOpener(conceptItem(owner, 1), "Add meaning")).toHaveCount(1);
    const addRepeated = await replayText(owner, addLost.request, addLost.body);
    expect(addRepeated.ok, addRepeated.text).toBe(true);
    expect(JSON.parse(addRepeated.text)).toEqual(addReceipt);
    for (const page of [owner, observer]) expect((await reloadConcepts(page)).concepts[0].meanings.map(entry => entry.meaning)).toEqual([1, 2]);
    await expect.poll(() => conceptEvents(observer, topic)).toBe(3);

    // The observer adds a meaning, is removed, and the same request is then `not found`, like one for an unknown topic; nothing is recorded twice.
    const textC = `A pilot is also a trial run ${tag}`;
    const added = await addMeaning(observer, 1, { text: textC });
    expect(added.result).toMatchObject({ concept: 1, meaning: 3, version: 1 });
    await expect(meaningItem(owner, 3)).toBeVisible(live);
    run(["admin", "topic-member", "remove", "--topic", topic, "--actor-id", ownerId, "--member-handle", OBSERVER]);
    await expect(observer.getByRole("heading", { name: topicUnavailable, exact: true })).toBeVisible(cliLive);
    await expect(conceptsPanel(observer).locator("ol#concept-list")).toHaveCount(0);
    await noLeaks(observer, [text, textB, textC]);
    const raw = added.request.postData()!;
    const revoked = await replayText(observer, added.request, raw);
    const unknown = await replayText(observer, added.request, reissue(raw, { topic: randomUUID() }));
    expect(revoked.ok).toBe(false);
    expect(revoked.text).toContain("not found");
    expect(revoked).toEqual(unknown);
    expect(revoked.text).not.toContain(textC);
    const afterRemoval = await reloadConcepts(owner);
    expect(afterRemoval.concepts[0].meanings.map(entry => [entry.meaning, entry.current.version, entry.current.recorded_by, entry.current.text])).toEqual([[1, 2, OWNER, textB], [2, 1, OWNER, textD], [3, 1, formerMember, textC]]);
    await expect(meaningItem(owner, 3).locator("#meaning-3-current > dd").nth(2)).toHaveText(formerMember);
    // Exactly the three recorded meanings: neither replay wrote anything.
    expect(afterRemoval.concepts[0].meanings).toHaveLength(3);
  } finally {
    await fixture.close();
  }
});
