import { createHash, randomBytes, randomUUID } from "node:crypto";
import { mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { expect, test } from "@playwright/test";
import type { Browser, Locator, Page, Response } from "@playwright/test";
import {
  accessLossLines, addressNotAllowed, attentionRead, adoptNewer, adoptedLine, agreementNote, agreementNotice, allowedPrefixes, areaRoot, ask, atBothWidths, bodyFloor, captureResponses,
  chooseOnlineSource, cliLive, compareVersions, conceptMaterialChoice, confirmMaterialShare, connectionInternalBoundary, connectorScopeLine, connectorScopeLines, connectorScopes,
  connectorSecret, containsJsonString, copyConfirmation, createConcept, decisionPanel, escape, events, evidenceCandidate, fakeDocument, fakeGitCommit, fakeGitHits, fakeHits,
  fakeRemove, fakeSlackChannel, fakeSlackDelete, fakeSlackMessage, fakeSlackTokens, fakeSlackUser, form, gitPreview, gitRecordSource, gitRegister, gitRegistered, gitSecretFile,
  goToArea, grantChannelScope, grantGitScope, grantScope, holdNextResponse, kinds, live, materialAction, newerVersion, newerVersionText, neverOffered, noConnectorScopes,
  noLeaks, noOnlineSources, nothingShared, notified, onlinePreview, onlineRegister, onlineRegistered, onlineResult, onlyIds, openConcepts, openEvidence, openHandoff,
  openMaterialShare, openSession, openSettings, partialPerspectiveNotice, permissionPanel, permissionRow, privateCitationRevised, privatePanel, probe, receivedMaterialHeading,
  receivedShares, recordAnchor, refreshButton, refreshOnline, refusedTopicRead, registerMaterial, reloadWorkbench, revokeScope, routes, run, settledTopicText, sharedMaterialMetadata,
  sharedStancesText, shownTopicVersion, signIn, slackPreview, slackRegister, slackRegistered, slackSecretFile, storedCopyNote, surfacesOf, understanding, versionDiff, visitGateScreen,
  withdrawHint, workbench, refusalCode,
} from "./support";
import type { AttentionListRead, FakeDocument } from "./support";

// The fake source's checked-in documents; each test serves copies under its own unique paths, branches and channels through the control APIs, so reruns
// and the two backend profiles never share a resource, and only added tokens are ever written.
const documents = JSON.parse(readFileSync(join(__dirname, "fixtures", "connector-web.json"), "utf8")).documents as Record<string, FakeDocument>;
const tracerDocument = documents["/docs/tracer.md"];
if (!tracerDocument?.body?.includes("\r\n")) throw new Error("The connector fixture's /docs/tracer.md must use CRLF line endings");

// The allowed connections (`config/connectors-e2e.json`) as the options and the scope lines name them, and the workspace a Slack permalink names.
const docsSource = "Fake team docs — Connection-internal document";
const docsLabel = "Fake team docs";
const docsOrigin = "http://connector-fake:8090";
const gitSource = "Fake Git host";
const handbook = "team/handbook";
const slackSource = "Fake Slack";
const channelBoundary = "Public or private channel";
const workspace = "https://fake-workspace.slack.test";
const root = "1762765920.000100";
const granted = "connector scope grant recorded";
const utc = "-?\\d{4,}-\\d{2}-\\d{2} \\d{2}:\\d{2}:\\d{2} UTC";
const withheldCount = "1 record whose source is not sent to the AI";
const claimUnavailable = "Evidence withdrawn/unavailable — 1 cited evidence item(s). Review needed.";

const passwords = { owner: process.env.TRACER_OWNER_PASSWORD, observer: process.env.TRACER_OBSERVER_PASSWORD, consultant: process.env.TRACER_CONSULTANT_PASSWORD };
if (!process.env.IDEAPOT_CLI || Object.values(passwords).some(value => !value)) throw new Error("Set IDEAPOT_CLI and all three TRACER account passwords");

type Handles = { owner: string; registrant: string; bystander: string; outsider: string };
type Ids = { owner: string; registrant: string; bystander: string; outsider: string };
/**
 * The topic's owner (`owner`, who is also the one the copy is shared with), the registrant (a member who is not the owner), a bystander member and a
 * nonmember (`outsider`, the owner of a topic of their own; `denied` is a second page of the same session, because the first keeps the event stream).
 */
type Journey = {
  directory: string; unique: string; tag: string; topic: string; outsideTopic: string; ids: Ids; handles: Handles; paths: string[]; tokens: { git?: string; slack?: string };
  close: () => Promise<void>; owner: Page; registrant: Page; bystander: Page; outsider: Page; denied: Page;
};
type Registered = { id: string; record: Locator; title: string };
type Unrelated = { title: string; claim: Locator; material: Locator; claimBefore: string; materialBefore: string };
type Candidates = { topic_version: number; items: { item: { kind: string; concept?: number }; title: string }[]; records: unknown[]; records_total: number };
type Answered = { remaining: number; turns: { answer: { partial_perspective: { missing: { kind: string }[] } } }[] };
/** What one page is scanned for at a fence: planted literals (stream, answers, page) and identifiers (stream, answers, page) that must not be there. */
type Scan = { page: Page; secrets: string[]; ids: string[] };

const sha256 = (text: string) => createHash("sha256").update(Buffer.from(text, "utf8")).digest("hex");
const normalize = (body: string) => body.replace(/^\uFEFF/, "").replace(/\r\n?/g, "\n");
const short = (sha: string) => sha.slice(0, 12);

/**
 * A topic owned by `owner` with `registrant` and `bystander` as members, and `outsider` an account of another topic only. Every account is made for the
 * test alone: the per-member connector admission window is never spent from the shared `tracer_owner`. No scope is allowed yet: the tests grant theirs.
 * The owner, the registrant and the bystander have the topic's evidence area open; the outsider's first page has the event stream's page (the home).
 */
async function open(browser: Browser, label: string, { git = false, slack = false } = {}): Promise<Journey> {
  const directory = mkdtempSync(join(tmpdir(), `ideapot-connector-journey-${label}-`));
  const unique = randomUUID();
  const tag = unique.slice(0, 8);
  const handles: Handles = { owner: `cj_owner_${tag}`, registrant: `cj_registrant_${tag}`, bystander: `cj_bystander_${tag}`, outsider: `cj_outsider_${tag}` };
  const contexts = await Promise.all([0, 1, 2, 3].map(() => browser.newContext()));
  const paths: string[] = [];
  const close = async () => {
    await Promise.allSettled(paths.map(path => fakeRemove(path)));
    await Promise.all(contexts.map(context => context.close()));
    rmSync(directory, { recursive: true, force: true });
  };
  try {
    const key = `connector-journey-${label}-${unique}`;
    const fixture = JSON.parse(readFileSync(join(__dirname, "fixtures", "tracer.json"), "utf8"));
    fixture.accounts = [
      { handle: handles.owner, password_env: "TRACER_OWNER_PASSWORD" }, { handle: handles.registrant, password_env: "TRACER_OBSERVER_PASSWORD" },
      { handle: handles.bystander, password_env: "TRACER_CONSULTANT_PASSWORD" }, { handle: handles.outsider, password_env: "TRACER_OBSERVER_PASSWORD" },
    ];
    fixture.topics = [
      {
        key, owner: handles.owner, title: `Connector journey ${label} ${unique}`, purpose: `Follow what the sources say ${unique}`,
        members: [handles.registrant, handles.bystander], related: [{ handle: handles.owner, reason: `Owns the topic ${unique}` }],
      },
      { key: `${key}-outside`, owner: handles.outsider, title: `Outside ${label} ${unique}`, purpose: "Give the outsider an account", members: [], related: [] },
    ];
    fixture.data_processing.approver = handles.owner;
    fixture.data_processing.approved_topics = [key];
    const path = join(directory, `${randomUUID()}.json`);
    writeFileSync(path, JSON.stringify(fixture));
    const seeded = JSON.parse(run(["seed", "--fixture", path, "--json"]));
    const topicOf = (name: string): string | undefined => seeded.topics.find((entry: { key: string }) => entry.key === name)?.topic_id;
    const idOf = (handle: string): string | undefined => seeded.people.find((entry: { handle: string }) => entry.handle === handle)?.account_id;
    const topic = topicOf(key);
    const outsideTopic = topicOf(`${key}-outside`);
    const ids = { owner: idOf(handles.owner), registrant: idOf(handles.registrant), bystander: idOf(handles.bystander), outsider: idOf(handles.outsider) };
    if (!topic || !outsideTopic || !ids.owner || !ids.registrant || !ids.bystander || !ids.outsider) throw new Error(`Seed CLI omitted ${key}`);
    const tokens: Journey["tokens"] = {};
    if (git) {
      tokens.git = `ideapot-git-${randomBytes(16).toString("hex")}`;
      connectorSecret(gitSecretFile, tokens.git);
    }
    if (slack) {
      tokens.slack = `ideapot-slack-${randomBytes(16).toString("hex")}`;
      connectorSecret(slackSecretFile, tokens.slack);
      await fakeSlackTokens([tokens.slack]);
    }
    const [owner, registrant, bystander, outsider] = await Promise.all(contexts.map(context => context.newPage()));
    const denied = await contexts[3].newPage();
    await signIn(owner, handles.owner, passwords.owner!);
    await signIn(registrant, handles.registrant, passwords.observer!);
    await signIn(bystander, handles.bystander, passwords.consultant!);
    await signIn(outsider, handles.outsider, passwords.observer!);
    for (const page of [owner, registrant, bystander]) await openEvidence(page, topic);
    return {
      directory, unique, tag, topic, outsideTopic, ids: { owner: ids.owner, registrant: ids.registrant, bystander: ids.bystander, outsider: ids.outsider }, handles, paths, tokens, close,
      owner, registrant, bystander, outsider, denied,
    };
  } catch (error) {
    await close();
    throw error;
  }
}

/** Serves `document` at `path` (removed when the test closes). */
async function serve(journey: Journey, path: string, document: FakeDocument): Promise<void> {
  journey.paths.push(path);
  await fakeDocument(path, document);
}

/** The Markdown fixture with a unique line, so its stored copy can be traced; `etag` names its version. */
function copyOf(marker: string, etag: string): { document: FakeDocument; text: string; marker: string } {
  const line = `Journey marker ${marker}`;
  const document: FakeDocument = { ...tracerDocument, body: `${tracerDocument.body}${line}\r\n`, etag };
  return { document, text: normalize(document.body!), marker: line };
}

const claimOn = (material: string, body: string) => ({
  RecordClaim: { body, form: "Claim", state: "Uncertainty", evidence: [{ material_id: material, version: 1 }], condition: null, scope: null, review_result: null },
});

/** The alert that says exactly `text` (a field's own description repeats it without the alert role). */
const alerted = (page: Page, text: string) => page.getByRole("alert").filter({ hasText: new RegExp(`^${escape(text)}$`) });
/** The probe's notification kinds without the connection's own `resync` frames: what the stream carried about the records. */
const recordKinds = async (page: Page) => (await kinds(page)).filter(kind => kind !== "resync");

/** The topic version the decision panel shows (a registrant-only material never moves it), returning to the evidence area. */
async function topicVersionOf(page: Page): Promise<number> {
  await goToArea(page, "decision");
  const version = await shownTopicVersion(decisionPanel(page));
  await goToArea(page, "evidence");
  return version;
}

/** The read timestamps of the member panels, which differ between two reads of the same records. */
const readAt = /Read at -?\d{4,}-\d{2}-\d{2} \d{2}:\d{2}:\d{2} UTC/g;
/**
 * What the member's position areas show: the understanding check and the shared stances of the understanding area, and the decision panel. A conversation
 * records none of them, so the three read the same before and after one is registered, changes at its source or is lost. Returns to the evidence area.
 */
async function positionsOf(page: Page) {
  await goToArea(page, "understanding");
  const alignment = (await settledTopicText(page, understanding(page))).replace(readAt, "Read at [read timestamp]");
  // A collapsed list is hidden text, which `innerText` leaves out.
  const stances = await sharedStancesText(page);
  await goToArea(page, "decision");
  const decision = await settledTopicText(page, decisionPanel(page));
  await goToArea(page, "evidence");
  return { alignment, stances, decision };
}

/** The labels (surface and position, never the value) of the planted `secrets` that `has` finds on a surface: a leak names where it was, not what it was. */
const carried = (surface: string, secrets: string[], has: (secret: string) => boolean) => secrets.flatMap((secret, index) => (has(secret) ? [`${surface} #${index}`] : []));

/**
 * None of `secrets` is on the surface made of `texts`. The scan is shown to bite: given a literal planted in the surface it names it. A `control` the
 * surface must carry (a literal that does not come from the thing being judged) is checked present when one is given.
 */
function expectNoneOf(surface: string, texts: string[], secrets: string[], control?: string): void {
  const planted = `planted-${randomUUID()}`;
  const hasIn = (surfaceTexts: string[]) => (secret: string) => surfaceTexts.some(text => text.includes(secret));
  const has = hasIn(texts);
  // The same detector over a copy of the scanned text that carries the planted literal must name it (and the real text must not carry it).
  expect(texts.length, `${surface}: there is something to scan`).toBeGreaterThan(0);
  expect(has(planted), `${surface}: the planted literal is not on the real surface`).toBe(false);
  expect(carried(surface, [planted], hasIn(texts.map(text => `${text} ${planted}`))), `${surface}: the scan finds a planted literal`).toEqual([`${surface} #0`]);
  if (control !== undefined) expect(has(control), `${surface}: the control literal is on the surface`).toBe(true);
  expect(carried(surface, secrets, has)).toEqual([]);
}

/** The CLI's refusal text of `args` (the command must exit non-zero). */
function refusalOf(args: string[]): string {
  try {
    run(args);
  } catch (error) {
    return error instanceof Error && "stderr" in error ? String(error.stderr) : String(error);
  }
  throw new Error("The command was accepted");
}

/**
 * The topic's owner's material and claim, made before anything is watched (a registration of theirs is announced to every member): an unrelated record the
 * registrant sees, whose lines must not move with any change of a connector material, and an eligible source for the control concept.
 */
async function seedUnrelated(journey: Journey): Promise<Unrelated> {
  const { directory, topic, handles, unique, registrant } = journey;
  const title = `Unrelated notes ${unique}`;
  const material = registerMaterial(directory, topic, handles.owner, { filename: "other.md", title, body: `# Unrelated ${unique}`, audience: "Topic members" }).target_id;
  const claim = workbench(directory, topic, handles.owner, claimOn(material, `Claim on unrelated notes ${unique}`)).target_id;
  await reloadWorkbench(registrant);
  const claimRecord = registrant.locator(`#${recordAnchor("claim", claim)}`);
  const materialRecord = registrant.locator(`#${recordAnchor("material", material)}`);
  await expect(claimRecord).toBeVisible();
  await expect(materialRecord.getByText(new RegExp(`^${handles.owner} · Version 1 · ${utc} · Topic members$`))).toBeVisible();
  return { title, claim: claimRecord, material: materialRecord, claimBefore: await claimRecord.innerText(), materialBefore: await materialRecord.innerText() };
}

/** What the change under test left alone: the unrelated claim and material read as they did and the topic is at the version it was. */
async function expectUntouched(journey: Journey, unrelated: Unrelated, baseline: number): Promise<void> {
  expect(await unrelated.claim.innerText()).toBe(unrelated.claimBefore);
  expect(await unrelated.material.innerText()).toBe(unrelated.materialBefore);
  await expect(unrelated.material.getByText(new RegExp(`^${journey.handles.owner} · Version 1 · `))).toBeVisible();
  expect(await topicVersionOf(journey.registrant)).toBe(baseline);
}

/** A fence: scans each page's stream, answers since the last fence and screen, and the nonmember's stream; returns the fence's title. */
type Fence = (label: string, scans: Scan[], nonmember: string[]) => Promise<string>;

/**
 * Starts watching the owner's, the bystander's and the nonmember's pages (their own notification streams and every answer they receive), before the first
 * registration. Each call of the returned fence registers a later Topic members material of the topic (and one of the nonmember's own topic, the nonmember's
 * positive control), waits until the member pages drew the first and the nonmember's stream carried the second, and scans what each page was given since
 * the previous fence. The fence is repeated after every state-changing step.
 */
async function watch(journey: Journey): Promise<Fence> {
  const { owner, bystander, outsider, topic, outsideTopic, directory, handles, unique, ids } = journey;
  const pages = [owner, bystander, outsider];
  for (const page of pages) await probe(page);
  const answers = new Map(pages.map(page => [page, captureResponses(page)] as const));
  const taken = new Map<Page, number>(pages.map(page => [page, 0] as const));
  const counted = new Map<Page, number>(pages.map(page => [page, 0] as const));
  let fences = 0;
  const since = async (page: Page): Promise<string[]> => {
    const all = await answers.get(page)!.settled();
    const fresh = all.slice(taken.get(page)!);
    taken.set(page, all.length);
    return fresh;
  };
  return async (label, scans, nonmember) => {
    fences += 1;
    const fence = `Journey fence ${label} ${unique}`;
    // The nonmember's page re-reads its home when its own topic's frame arrives: that read is the known response the nonmember's scan is anchored to.
    const known = attentionRead<AttentionListRead>(outsider, null, () => true);
    registerMaterial(directory, topic, handles.owner, { filename: "fence.md", title: fence, body: `# ${fence}`, audience: "Topic members" });
    registerMaterial(directory, outsideTopic, handles.outsider, { filename: "fence.md", title: `Outside ${fence}`, body: `# ${fence}`, audience: "Topic members" });
    await expect.poll(() => notified(outsider, outsideTopic, "material"), cliLive).toBe(fences);
    for (const scan of scans) {
      await expect(scan.page.getByRole("heading", { name: fence, exact: true })).toBeVisible(live);
      // The only `material` frame this member's probe received since the previous fence is the fence's own: a private import, adoption or loss and a share send none.
      const expected = (counted.get(scan.page) ?? 0) + 1;
      await expect.poll(() => notified(scan.page, topic, "material"), cliLive).toBeGreaterThanOrEqual(expected);
      expect(await notified(scan.page, topic, "material"), `${label}: material frames of a member`).toBe(expected);
      counted.set(scan.page, expected);
      const others = [ids.owner, ids.registrant, ids.bystander, ids.outsider].filter(id => id !== (scan.page === owner ? ids.owner : ids.bystander));
      const streamSecrets = [...scan.secrets, ...scan.ids, ...others];
      const answerSecrets = [...scan.secrets, ...scan.ids, ids.registrant, ids.outsider];
      expectNoneOf(`${label}: member stream`, [JSON.stringify(await events(scan.page))], streamSecrets, topic);
      expectNoneOf(`${label}: member answers`, await since(scan.page), answerSecrets, fence);
      await noLeaks(scan.page, answerSecrets);
    }
    const knownRead = await known;
    const everyone = [ids.owner, ids.registrant, ids.bystander, topic];
    expectNoneOf(`${label}: nonmember stream`, [JSON.stringify(await events(outsider))], [...nonmember, ...everyone], outsideTopic);
    expectNoneOf(`${label}: nonmember answers`, await since(outsider), [...nonmember, ...everyone], knownRead.text);
    for (const page of [owner, bystander]) if (!scans.some(scan => scan.page === page)) await since(page);
    return fence;
  };
}

/**
 * The nonmember reads nothing of the topic: the refusal is a 500 `not found` with the closed code `TopicUnavailable`, and its read, every answer, the
 * page, its accessibility tree and its title carry none of `secrets` and no identifier but the topic's; each of the granted scope `values` (a Web prefix, a
 * repository path, a channel id) is scanned singly on the settings screen's answers and page.
 */
async function expectDenied(journey: Journey, secrets: string[], values: string[], materialIds: string[]): Promise<void> {
  const { denied, topic, unique, ids } = journey;
  const people = [ids.owner, ids.registrant, ids.bystander, ...materialIds];
  const bodies = captureResponses(denied);
  const refused = await refusedTopicRead(denied, routes.evidence(topic), topic);
  expect(refused).toMatch(/^500 /);
  expect(refused).toContain("not found");
  expect(refused).toContain("TopicUnavailable");
  const seen = await surfacesOf(denied);
  expect(() => onlyIds(`${seen.html} ${randomUUID()}`, unique, [topic])).toThrow();
  for (const surface of [seen.html, seen.tree, seen.title, refused]) onlyIds(surface, unique, [topic]);
  expectNoneOf("nonmember page", [seen.html, seen.tree, seen.title, refused], [...secrets, ...people]);
  await denied.goto(routes.sharingSettings(topic));
  await expect(denied.getByRole("heading", { name: "Topic unavailable" })).toBeVisible();
  const settings = await surfacesOf(denied);
  for (const surface of [settings.html, settings.tree, settings.title]) onlyIds(surface, unique, [topic]);
  const captured = await bodies.settled();
  const answers = [...captured, settings.html, settings.tree, settings.title];
  expectNoneOf("nonmember answers", answers, [...secrets, ...people], "TopicUnavailable");
  expect(captured.some(text => text.includes("not found")), "the settings refusal was captured").toBe(true);
  for (const value of values) expectNoneOf("nonmember settings value", answers, [value]);
  await noLeaks(denied, [...secrets, ...values, ...people]);
}

/**
 * Shares the stored copy of `record` with the owner alone, after the copy confirmation the preview asks for. Live Material and Topic notifications
 * re-read the preview while it is open, so it is the applied read being one of the reads of exactly that recipient set that is waited for, not the first
 * response of it.
 */
async function shareCopy(journey: Journey, record: Locator): Promise<void> {
  const { registrant, handles } = journey;
  const preview = await openMaterialShare(registrant, record);
  const forOwner = new Set<string>();
  const remember = async (response: Response) => {
    if (response.request().method() !== "POST" || !response.url().includes("preview_sharing_reflected") || !response.ok()) return;
    const body = await response.json().catch(() => null) as { status?: string; cursor: string; value: { recipients: { handle: string }[] } } | null;
    if (body?.status === "ready" && body.value.recipients.length === 1 && body.value.recipients[0].handle === handles.owner) forOwner.add(body.cursor);
  };
  registrant.on("response", remember);
  try {
    await expect(permissionPanel(preview)).toBeVisible();
    await preview.getByRole("checkbox", { name: handles.bystander, exact: true }).setChecked(false);
    await preview.getByRole("checkbox", { name: handles.owner, exact: true }).setChecked(true);
    await expect.poll(async () => forOwner.has((await preview.getAttribute("data-reflected-cursor")) ?? ""), cliLive).toBe(true);
  } finally {
    registrant.off("response", remember);
  }
  await copyConfirmation(preview).check();
  await confirmMaterialShare(registrant);
}

/**
 * After a share: the owner reads the stored copy under its origin boundary and its note, and the copy's text is the adopted version's (`marker`), not the
 * superseded one (`superseded`); the bystander, who was not chosen, reads and sees nothing of it.
 */
async function expectShared(journey: Journey, marker: string, superseded: string, secrets: string[]): Promise<void> {
  const { owner, bystander, handles } = journey;
  await reloadWorkbench(owner);
  const received = receivedShares(owner);
  await expect(receivedMaterialHeading(received, handles.registrant)).toBeVisible(cliLive);
  await expect(permissionRow(sharedMaterialMetadata(received), "Source boundary")).toHaveText(connectionInternalBoundary);
  await expect(received.getByText(storedCopyNote, { exact: true })).toBeVisible();
  await expect(received).toContainText(marker);
  await expect(received).not.toContainText(superseded);
  await reloadWorkbench(bystander);
  await expect(receivedShares(bystander)).toContainText(nothingShared);
  await noLeaks(bystander, secrets);
}

/**
 * The shared copy is still outside the AI's context: the claim that cites it is withheld from the owner's answer, named without its source, and neither
 * the claim's text nor any planted source literal is in the answer or on the panel (a credential is reported by surface and position only).
 */
async function expectWithheld(journey: Journey, claim: { id: string; body: string }, secrets: string[], credentials: string[]): Promise<void> {
  const { owner, unique } = journey;
  await reloadWorkbench(owner);
  const { session } = await ask<Answered>(owner, `What do we know so far ${unique}?`);
  expect(session.turns.at(-1)!.answer.partial_perspective.missing.map(missing => missing.kind)).toContain("source_not_sent");
  const panel = privatePanel(owner);
  const notice = partialPerspectiveNotice(panel);
  await expect(notice).toContainText(withheldCount);
  await expect(notice.getByRole("link", { name: "View withheld record 1", exact: true })).toHaveAttribute("href", new RegExp(`${escape(recordAnchor("claim", claim.id))}$`));
  const answer = JSON.stringify(session);
  for (const secret of [claim.body, ...secrets]) {
    expect(answer).not.toContain(secret);
    await expect(panel).not.toContainText(secret);
  }
  const shown = await panel.innerText();
  expect(carried("answer", credentials, secret => answer.includes(secret))).toEqual([]);
  expect(carried("panel", credentials, secret => shown.includes(secret))).toEqual([]);
  expect(carried("answer values", credentials, secret => containsJsonString(session, secret))).toEqual([]);
}

/**
 * Handoff exclusion by identity: the registrant records a control concept resting on the owner's file material and one resting on the connector material;
 * the owner's candidate read lists the control (by number and title) and not the connector-backed one (by number, title or text).
 */
async function expectHandoffExcludes(journey: Journey, unrelated: Unrelated, connector: Registered, secrets: string[]): Promise<void> {
  const { registrant, owner, topic, tag, unique } = journey;
  const read = await openConcepts(registrant, topic);
  const versionOf = (title: string) => {
    const candidate = read.value.material_candidates.find(entry => entry.title === title);
    expect(candidate, `source candidate ${title.length}`).toBeDefined();
    return candidate!.version;
  };
  const controlTerm = `Control term ${tag}`;
  const backedTerm = `Connector term ${tag}`;
  const control = await createConcept(registrant, { term: controlTerm, text: `A control meaning ${unique}`, sources: [conceptMaterialChoice(unrelated.title, versionOf(unrelated.title))] });
  const backed = await createConcept(registrant, { term: backedTerm, text: `A connector meaning ${unique}`, sources: [conceptMaterialChoice(connector.title, versionOf(connector.title))] });
  const candidates = await openHandoff<Candidates>(owner, topic);
  const concepts = candidates.value.items.filter(entry => entry.item.kind === "concept");
  expect(concepts.map(entry => [entry.item.concept, entry.title])).toContainEqual([control.result.concept, `Concept ${control.result.concept}: ${controlTerm}`]);
  expect(concepts.some(entry => entry.item.concept === backed.result.concept)).toBe(false);
  expect(candidates.value.items.some(entry => entry.title.includes(backedTerm))).toBe(false);
  expectNoneOf("delivery candidates", [candidates.text], [backedTerm, `A connector meaning ${unique}`, ...secrets], controlTerm);
}

/** Opens each of `records`, so its stored copy is on the screen, and measures the whole evidence screen at both widths. */
async function expectFloor(page: Page, topic: string, records: { record: Locator; title: string; unconfirmed?: boolean }[]): Promise<void> {
  await visitGateScreen(page, "topic-evidence", topic);
  for (const { record, title } of records) await materialAction(record, "Open material", { title }).click();
  // Each opened record shows its content (its stored copy, or the unconfirmed state) before anything is measured, at each width.
  const expanded = async () => {
    for (const { record, unconfirmed } of records) {
      if (unconfirmed) await expect(record.getByText("Showing version 1", { exact: false })).toBeVisible();
      else await expect(record.locator("pre").first()).toBeVisible();
    }
  };
  await atBothWidths(page, areaRoot(page, "evidence"), async () => {
    await expanded();
    await bodyFloor(page);
  });
}

const branchOf = (unique: string) => `e2e-${unique}`;
const pathIn = (unique: string, name: string) => `docs/e2e-${unique}/${name}`;
const crlf = (...lines: string[]) => `${lines.join("\r\n")}\r\n`;

/** Commits `files` (path to raw content) to the test's own branch; the first commit starts the branch from `main`. */
function commitFiles(unique: string, files: Record<string, string>, first = false): Promise<string> {
  return fakeGitCommit(handbook, {
    branch: branchOf(unique), ...(first ? { from: "main" } : {}),
    files: Object.fromEntries(Object.entries(files).map(([path, content]) => [path, { content }])),
  });
}

/**
 * Presses **Refresh from source** with its response held: the control shows the pending state (disabled, "Checking the source…") before the response is
 * released; returns the refresh's answer.
 */
async function refreshPending(record: Locator): Promise<{ ok: boolean; text: string }> {
  const page = record.page();
  const release = await holdNextResponse(page, "refresh_online_material");
  await refreshButton(record).click();
  await expect(record.getByRole("button", { name: "Checking the source…", exact: true })).toBeDisabled();
  const response = await release();
  return { ok: response.ok(), text: await response.text() };
}

/** Opens the material, so the newer text is on the screen, and adopts the newer version. */
async function adopt(record: Locator, title: string): Promise<void> {
  await materialAction(record, "Open material", { title }).click();
  await newerVersionText(record);
  const adopted = await adoptNewer(record);
  expect(adopted.response.ok(), adopted.text).toBe(true);
  await expect(onlineResult(record.page(), "adopt")).toHaveText(adoptedLine(2));
}

test("an administrator's grants show to the topic's members and a nonmember sees none, a non-administrator, a revoked scope, an outside and a private address are refused alike with no write, a member's Web page registers for them alone and an unconfirmed one is never evidence, a source change is adopted by revising only the claim that cites it, and the page, once shared with the owner, stays outside the AI and the handoff", async ({ browser }) => {
  test.setTimeout(420_000);
  const journey = await open(browser, "web");
  try {
    const { owner, registrant, bystander, topic, outsideTopic, unique, tag, directory, handles, ids } = journey;
    const prefix = "/docs/journey/";
    const channel = `C0${tag.toUpperCase()}J`;
    const lines = {
      web: connectorScopeLine(docsLabel, connectionInternalBoundary, `${docsOrigin}${prefix}`),
      git: connectorScopeLine(gitSource, connectionInternalBoundary, `${handbook}:/docs/`),
      slack: connectorScopeLine(slackSource, channelBoundary, `Channel ${channel}`),
    };
    await fakeSlackChannel(channel, { name: `journey-${tag}`, kind: "private" });

    // Before any grant the owner's settings and the registrant's online form say that nothing is allowed.
    await openSettings(owner, topic);
    await expect(connectorScopes(owner).getByText(noConnectorScopes, { exact: true })).toBeVisible();
    const none = await chooseOnlineSource(registrant);
    await expect(none.getByText(noOnlineSources, { exact: true })).toBeVisible();

    // The administrator allows a Web prefix: a non-administrator's attempt for another prefix is refused and writes nothing, and a prefix granted and then
    // revoked is refused like an address outside any grant, with the same status and body and no request to the fake host's document.
    await probe(owner);
    const before = await notified(owner, topic, "topic");
    expect(grantScope(topic, ids.owner, "fake-docs", docsOrigin, prefix)).toBe(granted);
    const forbiddenPath = `/docs/forbidden/page-${unique}.md`;
    const revokedPath = `/docs/revoked/page-${unique}.md`;
    const page = copyOf(`${unique}-gate`, tracerDocument.etag!);
    await serve(journey, forbiddenPath, page.document);
    await serve(journey, revokedPath, page.document);
    expect(refusalOf([
      "admin", "connector-scope", "grant", "--as", handles.registrant, "--topic", topic, "--connection", "fake-docs", "--origin", docsOrigin, "--path-prefix", "/docs/forbidden/",
    ])).toContain("ideapot-cli: connector scope request failed");
    expect(grantScope(topic, ids.owner, "fake-docs", docsOrigin, "/docs/revoked/")).toBe(granted);
    expect(revokeScope(topic, ids.owner, "fake-docs", docsOrigin, "/docs/revoked/")).toBe("connector scope revoke recorded");
    grantGitScope(topic, ids.owner, "fake-git", handbook, "/docs/");
    expect(grantChannelScope(topic, ids.owner, "fake-slack", channel)).toBe(granted);
    await expect.poll(() => notified(owner, topic, "topic"), cliLive).toBeGreaterThan(before);
    await expect(connectorScopeLines(owner)).toHaveCount(3, cliLive);
    for (const line of Object.values(lines)) await expect(connectorScopeLines(owner).filter({ hasText: new RegExp(`^${escape(line)}$`) })).toHaveCount(1);
    const unrelated = await seedUnrelated(journey);
    for (const member of [owner, registrant, bystander]) await openEvidence(member, topic);
    const registration = await chooseOnlineSource(registrant, docsSource);
    await expect(allowedPrefixes(registration, [`${docsOrigin}${prefix}`])).toBeVisible();
    // Every rejected preview below (two gates, an outside address, two private ones) is judged against the first one's status and body.
    const refusedTexts: string[] = [];
    const expectRefused = (refused: { response: Response; text: string }, label: string) => {
      expect(refused.response.status(), `${label}: ${refused.text}`).toBe(500);
      expect(refusalCode(refused.text)).toEqual("OnlineAddressNotAllowed");
      expectNoneOf(`refusal body ${label}`, [refused.text], [ids.owner, ids.registrant, ids.bystander, ids.outsider, topic, outsideTopic]);
      refusedTexts.push(refused.text);
      expect(refused.text).toBe(refusedTexts[0]);
    };
    for (const path of [forbiddenPath, revokedPath]) {
      expectRefused(await onlinePreview(registrant, { source: docsSource, address: `${docsOrigin}${path}`, title: `Gate ${path.length} ${unique}` }), "gate");
      expect(await fakeHits(path)).toBe(0);
    }

    // An address outside the grant and two private ones are refused with the one policy sentence and with no record. The fake host's counters see only
    // requests to its own paths (the outside address's document stays at zero); the private hosts are not monitored, so they are shown refused by their
    // refusal and by the absence of any record.
    const docPath = `${prefix}plan-${unique}.md`;
    const outsidePath = `/docs/elsewhere-${unique}.md`;
    const address = `${docsOrigin}${docPath}`;
    const first = copyOf(`${unique}-one`, tracerDocument.etag!);
    const second = copyOf(`${unique}-two`, `newer-${unique}`);
    await serve(journey, docPath, first.document);
    await serve(journey, outsidePath, first.document);
    const refusals = [`${docsOrigin}${outsidePath}`, `http://10.0.0.7:8090${docPath}`, "http://169.254.169.254/latest/meta-data/"];
    for (const [index, refusedAddress] of refusals.entries()) {
      expectRefused(await onlinePreview(registrant, { source: docsSource, address: refusedAddress, title: `Refused ${index} ${unique}` }), `address ${index}`);
      await expect(alerted(registrant, addressNotAllowed)).toBeVisible();
      for (const button of ["Register online material", "Register as unconfirmed"]) await expect(registrant.getByRole("button", { name: button, exact: true })).toHaveCount(0);
    }
    expect(await fakeHits(outsidePath)).toBe(0);
    expect(await fakeHits(docPath)).toBe(0);
    // A fresh applied read of the evidence list: no online material was added, and the unrelated control is there as it was.
    await reloadWorkbench(registrant);
    await expect(registrant.getByText("Channel: Online material", { exact: true })).toHaveCount(0);
    await expect(registrant.getByRole("region", { name: "Materials", exact: true }).getByRole("article")).toHaveCount(1);
    expect(await unrelated.claim.innerText()).toBe(unrelated.claimBefore);
    expect(await unrelated.material.innerText()).toBe(unrelated.materialBefore);

    // From here every other account's streams and answers are watched, the nonmember's included. The preview and the registration each show a progress
    // status while they run.
    const title = `Journey plan ${unique}`;
    const fence = await watch(journey);
    await openEvidence(registrant, topic);
    const entry = await chooseOnlineSource(registrant, docsSource);
    await entry.getByRole("textbox", { name: "Address", exact: true }).fill(address);
    await entry.getByLabel("Material title").fill(title);
    const releasePreview = await holdNextResponse(registrant, "preview_online_material");
    await entry.getByRole("button", { name: "Preview online material", exact: true }).click();
    await expect(entry.getByRole("button", { name: "Fetching…", exact: true })).toBeDisabled();
    const previewed = await releasePreview();
    expect(previewed.ok(), await previewed.text()).toBe(true);
    for (const line of ["Source: Fake team docs", "Source boundary: Connection-internal document", `Address: ${address}`, `Version: ETag ${tracerDocument.etag}`]) {
      await expect(entry.getByText(line, { exact: true })).toBeVisible();
    }
    const releaseRegister = await holdNextResponse(registrant, "register_online_material");
    await entry.getByRole("button", { name: "Register online material", exact: true }).click();
    await expect(entry.getByRole("button", { name: "Submitting…", exact: true })).toBeDisabled();
    const registeredResponse = await releaseRegister();
    const registeredText = await registeredResponse.text();
    expect(registeredResponse.ok(), registeredText).toBe(true);
    const receipt: { material_id: string } = JSON.parse(registeredText);
    await onlineRegistered(registrant, receipt);
    const plan: Registered = { id: receipt.material_id, record: registrant.locator(`#${recordAnchor("material", receipt.material_id)}`), title };
    expect(await fakeHits(docPath)).toBe(2);

    // The record shows where the copy came from and that it is the registrant's alone.
    const { record } = plan;
    await expect(record.getByRole("heading", { name: title, exact: true })).toBeVisible();
    await expect(record.getByText(new RegExp(`^${handles.registrant} · Version 1 · ${utc} · Only me$`))).toBeVisible();
    await expect(record.getByText("Channel: Online material", { exact: true })).toBeVisible();
    const source = record.getByRole("group", { name: "Online source", exact: true });
    for (const line of [`Source: ${docsLabel}`, "Source boundary: Connection-internal document", "Version kind: ETag"]) await expect(source.getByText(line, { exact: true })).toBeVisible();
    await expect(source.getByText(new RegExp(`^Collected at: ${utc}$`))).toBeVisible();
    await expect(source.locator(`[title="${sha256(first.text)}"]`)).toHaveCount(1);
    await expect(record.getByText(`Original location: ${address}`, { exact: true })).toBeVisible();
    await expect(record.getByText(`Original version: ${tracerDocument.etag}`, { exact: true })).toBeVisible();

    // A page whose source fails registers only as unconfirmed, with its reason, and is not offered as evidence; the fetched page is.
    const outagePath = `${prefix}outage-${unique}.md`;
    const outageTitle = `Journey outage ${unique}`;
    await serve(journey, outagePath, { status: 503, content_type: "text/plain; charset=utf-8", body: `Outage ${unique}` });
    const outage = await onlinePreview(registrant, { source: docsSource, address: `${docsOrigin}${outagePath}`, title: outageTitle });
    expect(JSON.parse(outage.text)).toMatchObject({ outcome: "unconfirmed" });
    const outageRegistered = await onlineRegister(registrant, "Register as unconfirmed");
    expect(outageRegistered.response.ok(), outageRegistered.text).toBe(true);
    const outageReceipt: { material_id: string } = JSON.parse(outageRegistered.text);
    const outageRecord = registrant.locator(`#${recordAnchor("material", outageReceipt.material_id)}`);
    await expect(outageRecord.getByRole("heading", { name: outageTitle, exact: true })).toBeVisible();
    const outageSource = outageRecord.getByRole("group", { name: "Online source", exact: true });
    await expect(outageSource.getByText(/^Unconfirmed: .+/)).toBeVisible();
    await expect(outageSource.getByText(neverOffered, { exact: true })).toBeVisible();
    await expect(await evidenceCandidate(registrant, title, 1)).toBeVisible();
    await expect(await evidenceCandidate(registrant, outageTitle, 1)).toHaveCount(0);

    // The registrant cites the page in a claim: the topic's version is the baseline nothing below may move.
    const claimBody = `Claim on the journey plan ${unique}`;
    const claim = workbench(directory, topic, handles.registrant, claimOn(plan.id, claimBody)).target_id;
    await reloadWorkbench(registrant);
    const ownClaim = registrant.locator(`#${recordAnchor("claim", claim)}`);
    await expect(ownClaim).toBeVisible();
    const baseline = await topicVersionOf(registrant);

    // Nobody else's streams or answers carry any of it: the owner (before any share), the bystander and the nonmember.
    const literals = [title, outageTitle, address, docPath, outagePath, first.marker, sha256(first.text), "fake-docs"];
    const materialIds = [plan.id, outageReceipt.material_id];
    const members = (extra: string[] = []): Scan[] => [
      { page: owner, secrets: [...literals, ...extra], ids: [ids.outsider, outsideTopic, ...materialIds] },
      { page: bystander, secrets: [...literals, ...extra], ids: [ids.outsider, outsideTopic, ...materialIds] },
    ];
    await fence("registered", members(), [...literals, ...materialIds]);
    await expectDenied(journey, literals, [prefix, handbook, channel], materialIds);
    await probe(registrant);

    // The page changes at its source and the registrant refreshes (the response is held: the pending state shows first); both versions are told apart.
    await fakeDocument(docPath, second.document);
    const hits = await fakeHits(docPath);
    const refreshed = await refreshPending(record);
    expect(refreshed.ok, refreshed.text).toBe(true);
    expect(JSON.parse(refreshed.text)).toMatchObject({ outcome: "newer_version", newer: true, version: 1, reason: null });
    expect(await fakeHits(docPath)).toBe(hits + 1);
    const newer = newerVersion(record);
    await expect(newer).toBeVisible(live);
    await expect(newer.getByText(`Version in use: ${tracerDocument.etag}`, { exact: true })).toBeVisible();
    await expect(newer.getByText(`Latest at the source: newer-${unique} · SHA-256 ${short(sha256(second.text))}…`, { exact: true })).toBeVisible();
    await expect.poll(() => recordKinds(registrant), cliLive).toEqual(["material"]);
    await expect(ownClaim.getByText(/review needed/)).toHaveCount(0);
    await expectUntouched(journey, unrelated, baseline);

    // Adopting the version revises the citing claim alone.
    await adopt(record, title);
    await expect(ownClaim.getByText(privateCitationRevised(1, 2), { exact: true })).toBeVisible(live);
    await expectUntouched(journey, unrelated, baseline);
    const changed = [second.marker, `newer-${unique}`, sha256(second.text)];
    await fence("adopted", members(changed), [...literals, ...changed, ...materialIds]);

    // The registrant shares the copy with the owner: the origin boundary is shown to them and to them alone, with the adopted text and not the superseded one.
    await openEvidence(registrant, topic);
    await shareCopy(journey, record);
    await expectShared(journey, second.marker, first.marker, [...literals, ...changed]);
    await fence("shared", [
      { page: owner, secrets: [outageTitle, outagePath, outageReceipt.material_id], ids: [ids.outsider, outsideTopic] },
      { page: bystander, secrets: [...literals, ...changed], ids: [ids.outsider, outsideTopic, ...materialIds] },
    ], [...literals, ...changed, ...materialIds]);

    // The AI and the handoff still never read it: the claim that cites it is withheld from the owner's answer, the registrant's composer offers neither
    // page, and a control concept (resting on a file material) is a handoff candidate while the one resting on the page is not.
    await expectWithheld(journey, { id: claim, body: claimBody }, [...literals, ...changed], []);
    await openSession(registrant);
    const composer = await form(registrant, "Generate summary");
    await expect(composer.getByRole("checkbox", { name: `Attach material: ${unrelated.title}`, exact: true })).toBeVisible();
    for (const hidden of [title, outageTitle]) await expect(composer.getByRole("checkbox", { name: `Attach material: ${hidden}`, exact: true })).toHaveCount(0);
    await expectHandoffExcludes(journey, unrelated, plan, [...literals, ...changed]);

    // The evidence screen with the connector records opened passes the shared floor.
    await expectFloor(registrant, topic, [plan, { record: outageRecord, title: outageTitle, unconfirmed: true }]);
  } finally { await journey.close(); }
});

test("a Git document registers at a pinned commit for its registrant alone, a commit to another file observes nothing, a commit to the cited file is compared and adopted by revising only its claim, and the shared copy stays outside the AI and the handoff", async ({ browser }) => {
  test.setTimeout(420_000);
  const journey = await open(browser, "git", { git: true });
  try {
    const { owner, registrant, bystander, topic, outsideTopic, unique, directory, handles, ids, tokens } = journey;
    const branch = branchOf(unique);
    const path = pathIn(unique, "plan.md");
    const other = pathIn(unique, "other.md");
    const title = `Journey Git plan ${unique}`;
    const marker = (name: string) => `${name} marker ${unique}`;
    const raw1 = crlf(`# Git notes ${unique}`, "", marker("Reviewed"), "shared line");
    const raw2 = crlf(`# Git notes ${unique}`, "", marker("Changed"), "shared line");
    const [text1, text2] = [raw1, raw2].map(normalize);

    // The administrator allows a repository prefix: the owner's settings list the line.
    grantGitScope(topic, ids.owner, "fake-git", handbook, "/docs/");
    await openSettings(owner, topic);
    await expect(connectorScopeLines(owner).filter({ hasText: connectorScopeLine(gitSource, connectionInternalBoundary, `${handbook}:/docs/`) })).toHaveCount(1);
    const sha1 = await commitFiles(unique, { [path]: raw1 }, true);
    const unrelated = await seedUnrelated(journey);
    for (const page of [owner, registrant, bystander]) await openEvidence(page, topic);

    // The registrant registers the document at the branch: the pinned commit, its time and the branch are shown, and it is theirs alone.
    const fence = await watch(journey);
    const previewed = await gitPreview(registrant, { source: gitSource, repository: handbook, path, kind: "Branch", reference: branch, title });
    expect(previewed.response.ok(), previewed.text).toBe(true);
    expect(JSON.parse(previewed.text)).toMatchObject({ outcome: "fetched", repository: handbook, path, ref_kind: "branch", reference: branch, tracked: true, commit: sha1, sha256: sha256(text1) });
    const registered = await gitRegister(registrant, "Register Git document");
    expect(registered.response.ok(), registered.text).toBe(true);
    const receipt: { material_id: string } = JSON.parse(registered.text);
    await gitRegistered(registrant, receipt);
    const record = registrant.locator(`#${recordAnchor("material", receipt.material_id)}`);
    await expect(record.getByRole("heading", { name: title, exact: true })).toBeVisible();
    await expect(record.getByText(new RegExp(`^${handles.registrant} · Version 1 · ${utc} · Only me$`))).toBeVisible();
    await expect(record.getByText("Channel: Git document", { exact: true })).toBeVisible();
    const block = gitRecordSource(record);
    for (const line of [
      `Source: ${gitSource}`, "Source boundary: Connection-internal document", `Repository: ${handbook}`, `Path: ${path}`, `Requested: branch ${branch}`, `Reviewed commit: ${sha1}`,
      "Version kind: Git commit",
    ]) await expect(block.getByText(line, { exact: true })).toBeVisible();
    await expect(block.getByText(new RegExp(`^Committed at: ${utc}$`))).toBeVisible();
    await expect(block.getByText(new RegExp(`^Collected at: ${utc}$`))).toBeVisible();
    await expect(record.getByText(`Original location: ${handbook}:${path}`, { exact: true })).toBeVisible();
    const plan: Registered = { id: receipt.material_id, record, title };

    // The registrant cites it in a claim: the topic's version is the baseline nothing below may move.
    const claimBody = `Claim on the Git plan ${unique}`;
    const claim = workbench(directory, topic, handles.registrant, claimOn(plan.id, claimBody)).target_id;
    await reloadWorkbench(registrant);
    const ownClaim = registrant.locator(`#${recordAnchor("claim", claim)}`);
    await expect(ownClaim).toBeVisible();
    const baseline = await topicVersionOf(registrant);

    // Nobody else's streams or answers carry any of it.
    const literals = [title, path, other, branch, handbook, sha1, marker("Reviewed"), sha256(text1), tokens.git!, "fake-git"];
    const members = (extra: string[] = []): Scan[] => [
      { page: owner, secrets: [...literals, ...extra], ids: [ids.outsider, outsideTopic, plan.id] },
      { page: bystander, secrets: [...literals, ...extra], ids: [ids.outsider, outsideTopic, plan.id] },
    ];
    await fence("registered", members(), [...literals, plan.id]);
    await probe(registrant);

    // A commit that changed only another file observes nothing: the host is asked about the document, and nothing is newer.
    await commitFiles(unique, { [other]: "Another document\n" });
    const reads = await fakeGitHits(handbook, path);
    const same = await refreshPending(record);
    expect(same.ok, same.text).toBe(true);
    expect(JSON.parse(same.text)).toMatchObject({ outcome: "up_to_date", newer: false, version: 1, reason: null, cursor: null });
    expect(await fakeGitHits(handbook, path)).toBe(reads + 1);
    await expect(newerVersion(record)).toHaveCount(0);
    expect(await recordKinds(registrant)).toEqual([]);

    // A commit that changed the cited file makes its latest version newer: the reviewed and latest commits are told apart and compared, and nothing moved.
    const sha2 = await commitFiles(unique, { [path]: raw2 });
    const found = await refreshPending(record);
    expect(found.ok, found.text).toBe(true);
    expect(JSON.parse(found.text)).toMatchObject({ outcome: "newer_version", newer: true, version: 1, reason: null });
    const newer = newerVersion(record);
    await expect(newer).toBeVisible(live);
    await expect(newer.getByText(new RegExp(`^Reviewed version: commit ${short(sha1)} · committed ${utc}$`))).toBeVisible();
    await expect(newer.getByText(new RegExp(`^Latest at the source: commit ${short(sha2)} · committed ${utc} · found ${utc}$`))).toBeVisible();
    await expect.poll(() => recordKinds(registrant), cliLive).toEqual(["material"]);
    await expect(ownClaim.getByText(/review needed/)).toHaveCount(0);
    const compared = await compareVersions(record);
    expect(compared.response.ok(), compared.text).toBe(true);
    const diff = JSON.parse(compared.text) as { reviewed: { commit: { sha: string } }; latest: { commit: { sha: string } } };
    expect([diff.reviewed.commit.sha, diff.latest.commit.sha]).toEqual([sha1, sha2]);
    await expect(versionDiff(record).getByText("0 added · 0 removed · 1 changed", { exact: true })).toBeVisible(live);
    await expectUntouched(journey, unrelated, baseline);

    // Adopting the latest commit revises the citing claim alone.
    await adopt(record, title);
    await expect(block.getByText(`Reviewed commit: ${sha2}`, { exact: true })).toBeVisible(live);
    await expect(ownClaim.getByText(privateCitationRevised(1, 2), { exact: true })).toBeVisible(live);
    await expectUntouched(journey, unrelated, baseline);
    const changed = [sha2, marker("Changed"), sha256(text2)];
    await fence("adopted", members(changed), [...literals, ...changed, plan.id]);
    await expectDenied(journey, [...literals, ...changed], [handbook], [plan.id]);

    // The registrant shares the copy with the owner alone, with the adopted text and not the superseded one; it and the claim that cites it stay outside
    // the AI and the handoff.
    await openEvidence(registrant, topic);
    await shareCopy(journey, record);
    await expectShared(journey, marker("Changed"), marker("Reviewed"), [...literals, ...changed]);
    await fence("shared", [
      { page: owner, secrets: [tokens.git!], ids: [ids.outsider, outsideTopic] },
      { page: bystander, secrets: [...literals, ...changed], ids: [ids.outsider, outsideTopic, plan.id] },
    ], [...literals, ...changed, plan.id]);
    await expectWithheld(journey, { id: claim, body: claimBody }, [...literals, ...changed].filter(secret => secret !== tokens.git), [tokens.git!]);
    await expectHandoffExcludes(journey, unrelated, plan, [...literals, ...changed]);

    // The evidence screen with the Git record opened passes the shared floor.
    await expectFloor(registrant, topic, [plan]);
  } finally { await journey.close(); }
});

test("a Slack thread registers for its registrant alone, a message in it that says the team agrees never becomes an agreement or a stance, and a first message deleted at the source is an access loss that rebuts nothing and marks the claim that cites it, with no member id, address, reaction or token on any account's surfaces", async ({ browser }) => {
  test.setTimeout(420_000);
  const journey = await open(browser, "slack", { slack: true });
  try {
    const { owner, registrant, bystander, topic, outsideTopic, directory, unique, tag, handles, ids, tokens } = journey;
    const upper = tag.toUpperCase();
    const [channel, mina] = [`C0${upper}J`, `U0${upper}1`];
    const name = `journey-${tag}`;
    const title = `Journey thread ${unique}`;
    const email = `mina.${tag}@leak.test`;
    const reactions = [`plusone${tag}`, `eyes${tag}`];
    const agreed = `We all agree that option A is the team decision ${tag}`;
    const link = `${workspace}/archives/${channel}/p${root.replace(".", "")}`;
    await fakeSlackUser(mina, { name: `mina${tag}`, display_name: `Mina ${tag}`, real_name: `Mina Kim ${tag}`, email });
    await fakeSlackChannel(channel, { name, kind: "private" });
    await fakeSlackMessage(channel, root, { user: mina, text: agreed, reactions });

    // The administrator allows the channel: the owner's settings list the line.
    expect(grantChannelScope(topic, ids.owner, "fake-slack", channel)).toBe(granted);
    await openSettings(owner, topic);
    await expect(connectorScopeLines(owner).filter({ hasText: connectorScopeLine(slackSource, channelBoundary, `Channel ${channel}`) })).toHaveCount(1);
    for (const page of [owner, registrant, bystander]) await openEvidence(page, topic);
    const positionsBefore = await positionsOf(registrant);

    // The registrant registers the thread; what says "we agree" in it records nothing in the topic, and the page says so.
    await probe(registrant);
    const ownAnswers = captureResponses(registrant);
    const fence = await watch(journey);
    const previewed = await slackPreview(registrant, { source: slackSource, channel, thread: link, title });
    expect(previewed.response.ok(), previewed.text).toBe(true);
    expect(JSON.parse(previewed.text)).toMatchObject({ outcome: "fetched", source: slackSource, channel_name: name, boundary: "Private channel" });
    const registered = await slackRegister(registrant, "Register conversation");
    expect(registered.response.ok(), registered.text).toBe(true);
    const receipt: { material_id: string } = JSON.parse(registered.text);
    await slackRegistered(registrant, receipt);
    const record = registrant.locator(`#${recordAnchor("material", receipt.material_id)}`);
    await expect(record.getByText(new RegExp(`^${handles.registrant} · Version 1 · ${utc} · Only me$`))).toBeVisible();
    await expect(record.getByText("Channel: Slack conversation", { exact: true })).toBeVisible();
    const block = record.getByRole("group", { name: "Conversation source", exact: true });
    for (const line of [`Source: ${slackSource}`, "Source boundary: Private channel", agreementNotice, agreementNote]) await expect(block.getByText(line, { exact: true })).toBeVisible();
    await materialAction(record, "Open material", { title }).click();
    await expect(record.locator("pre").filter({ hasText: agreed })).toHaveCount(1);
    await expect.poll(() => recordKinds(registrant), cliLive).toEqual(["material"]);
    expect(await positionsOf(registrant)).toEqual(positionsBefore);

    // The registrant cites the thread in a claim (the claim's own record moves the positions' baseline once, here).
    const claimBody = `Claim on the journey thread ${unique}`;
    const claim = workbench(directory, topic, handles.registrant, claimOn(receipt.material_id, claimBody)).target_id;
    await reloadWorkbench(registrant);
    const ownClaim = registrant.locator(`#${recordAnchor("claim", claim)}`);
    await expect(ownClaim).toBeVisible();
    await expect(ownClaim.getByText(/review needed/)).toHaveCount(0);
    const positionsCited = await positionsOf(registrant);

    // No member id, address, reaction or token is on any account's streams, answers, pages or titles; the thread's text is on the registrant's alone.
    const identifiers = [mina, email, ...reactions, tokens.slack!];
    const content = [title, channel, name, link, agreed, `Mina ${tag}`];
    const members = (): Scan[] => [
      { page: owner, secrets: [...identifiers, ...content], ids: [ids.outsider, outsideTopic, receipt.material_id] },
      { page: bystander, secrets: [...identifiers, ...content], ids: [ids.outsider, outsideTopic, receipt.material_id] },
    ];
    await fence("registered", members(), [...identifiers, ...content, receipt.material_id]);
    await noLeaks(registrant, identifiers);
    expectNoneOf("registrant stream", [JSON.stringify(await events(registrant))], identifiers, topic);
    expectNoneOf("registrant answers", await ownAnswers.settled(), identifiers, `Slack conversation in #${name}`);
    await expectDenied(journey, [...identifiers, ...content], [channel], [receipt.material_id]);

    // The first message is deleted at the source and the registrant refreshes (the response held: the pending state shows first): an access loss, recorded
    // once, which rebuts nothing; the claim that cites the thread says its evidence is unavailable, apart from the loss notice and the unchanged positions.
    const recorded = (await recordKinds(registrant)).length;
    await fakeSlackDelete(channel, root);
    const lost = await refreshPending(record);
    expect(lost.ok, lost.text).toBe(true);
    expect(JSON.parse(lost.text)).toMatchObject({ outcome: "access_lost", newer: false, version: 1 });
    await expect(accessLossLines(record)).toHaveCount(1, cliLive);
    await expect(withdrawHint(record)).toBeVisible();
    await expect.poll(async () => (await recordKinds(registrant)).slice(recorded), cliLive).toEqual(["material"]);
    await expect(ownClaim.getByText(claimUnavailable, { exact: true })).toBeVisible(live);
    await expect(ownClaim.getByText(/Cited material revised/)).toHaveCount(0);
    expect(await positionsOf(registrant)).toEqual(positionsCited);
    await noLeaks(registrant, identifiers);
    await fence("lost", members(), [...identifiers, ...content, receipt.material_id]);
    // The registrant's own surfaces again, through the loss: the observed refresh answer and the material frame are the controls.
    expectNoneOf("registrant answers after the loss", await ownAnswers.settled(), identifiers, lost.text);
    expectNoneOf("registrant stream after the loss", [JSON.stringify(await events(registrant))], identifiers, '"kind":"material"');
    await expectDenied(journey, [...identifiers, ...content], [channel], [receipt.material_id]);

    // The evidence screen with the conversation opened passes the shared floor.
    await expectFloor(registrant, topic, [{ record, title }]);
  } finally { await journey.close(); }
});
