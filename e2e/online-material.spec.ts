import { createHash, randomUUID } from "node:crypto";
import { readFileSync } from "node:fs";
import { join } from "node:path";
import { expect, test } from "@playwright/test";
import type { Browser, Page, Request, Response } from "@playwright/test";
import {
  cliLive, commandId, containsJsonString, escape, events, fakeDocument, fakeHits, fakeRemove, form, formUnknown, goToArea, grantScope, live, materialAction, noLeaks, notified, onlinePreview,
  onlineRegister, onlineRegistered, openEvidence, openMembersFixture, openSession, probe, readAgainButton, ready, recordAnchor, register, reloadWorkbench, replay, routes, seedMembersTopic,
  signInMembers, neverOffered, refusalCode, expectUnknownTarget,
} from "./support";
import type { FakeDocument, MembersFixture } from "./support";

// The versioned input budget the server enforces (`config/input-budget.json`, mounted at `/config` beside `/e2e` in compose).
const budget = JSON.parse(readFileSync(join(__dirname, "..", "config", "input-budget.json"), "utf8"));
if (budget.version !== 5) throw new Error("config/input-budget.json must be version 5");
const web = budget.web as { max_bytes: number; max_chars: number; timeout_ms: number; max_redirects: number };
for (const [name, value] of Object.entries(web)) {
  if (!Number.isSafeInteger(value) || value <= 0) throw new Error(`config/input-budget.json web.${name} must be a positive integer`);
}

// The fake source's checked-in documents (`e2e/fixtures/connector-web.json`, loaded by `connector-fake` at start). Each test serves
// copies under its own unique paths through the control API, so reruns and the two backend profiles never share a document.
const documents = JSON.parse(readFileSync(join(__dirname, "fixtures", "connector-web.json"), "utf8")).documents as Record<string, FakeDocument>;
const tracerDocument = documents["/docs/tracer.md"];
if (!tracerDocument?.body?.includes("\r\n")) throw new Error("The connector fixture's /docs/tracer.md must use CRLF line endings");

// The allowed sources (`config/connectors-e2e.json`) as the **Online source** options name them, and their origins.
const docsSource = "Fake team docs — Connection-internal document";
const publicSource = "Fake public web — Public web";
const docsOrigin = "http://connector-fake:8090";
const publicOrigin = "http://public-web.connector-fake.test:8090";

// Exact S-05 sentences (crates/wire/src/connector.rs, crates/web/src/online_material.rs, ConnectorIssue::describe).
const notAllowed = "This address is not among the allowed online sources.";
const removeQuery = "Remove the query (the part after ?) from the address.";
const removeUser = "Remove the user name or password from the address.";
/** The code each of those sentences words: the server answers with the code, the screen words it. */
const refusalCodes = new Map([[notAllowed, "OnlineAddressNotAllowed"], [removeQuery, "OnlineAddressQuery"], [removeUser, "OnlineAddressUserinfo"]]);
const changed = "The document changed since your preview. Preview it again.";
const fetchableNow = "The document can be fetched now. Preview it again before registering.";
const stored = "What will be stored: the address, the source, the collection time, the version and the text copy below.";
const storedUnconfirmed = "What will be stored: the address, the source, the collection time and this reason. The material is marked unconfirmed and is never offered as evidence or AI context.";
const reasons = {
  denied: "The source denied access",
  tooLarge: "The document exceeds the size limit",
  timedOut: "The source did not answer in time",
  format: "The document is not plain text or Markdown",
  notFound: "The source has no document at this address",
};
const utc = "-?\\d{4,}-\\d{2}-\\d{2} \\d{2}:\\d{2}:\\d{2} UTC";
const receiptKeys = ["cursor", "material_id"];
const requestKeys = ["address", "command_id", "connection", "expectation", "title", "topic_id"];

type RegisterRequest = { topic_id: string; command_id: string; connection: string; address: string; title: string; expectation: { kind: "fetched"; sha256: string } | { kind: "unconfirmed" } };
type Receipt = { material_id: string; cursor: string };
type Online = { fixture: MembersFixture; topic: string; owner: Page; observer: Page; consultant: Page; paths: string[] };

/** The stored text the server derives from fetched bytes: no BOM, LF line endings. */
const normalize = (body: string) => body.replace(/^\uFEFF/, "").replace(/\r\n?/g, "\n");
/** An independent oracle for the stored copy's digest: SHA-256 of the normalized text's UTF-8 bytes. */
const sha256 = (text: string) => createHash("sha256").update(Buffer.from(text, "utf8")).digest("hex");

/** `tracer_owner` (owner) and `tracer_observer` (member) on the topic's S-02; `tracer_consultant` is signed in but no member. Both web connections are allowed for the topic (`/`). */
async function open(browser: Browser, label: string): Promise<Online> {
  const fixture = await openMembersFixture(browser, label);
  try {
    const { topic, ownerId } = seedMembersTopic(fixture, label);
    grantScope(topic, ownerId, "fake-docs", docsOrigin);
    grantScope(topic, ownerId, "fake-public", publicOrigin);
    await signInMembers(fixture.pages);
    const [owner, observer, consultant] = fixture.pages;
    for (const page of [owner, observer]) { await openEvidence(page, topic); }
    return { fixture, topic, owner, observer, consultant, paths: [] };
  } catch (error) {
    await fixture.close();
    throw error;
  }
}

async function close(online: Online) {
  await Promise.allSettled(online.paths.map(path => fakeRemove(path)));
  await online.fixture.close();
}

/** Serves `document` at `path` and removes it when the test closes. */
async function serve(online: Online, path: string, document: FakeDocument) {
  online.paths.push(path);
  await fakeDocument(path, document);
}

/** The Markdown fixture under a test's own path, with a unique line so its text can be traced in every response and DOM. */
function markedCopy(unique: string): { document: FakeDocument; text: string; marker: string } {
  const marker = `Rollout marker ${unique}`;
  const document = { ...tracerDocument, body: `${tracerDocument.body}${marker}\r\n` };
  return { document, text: normalize(document.body!), marker };
}

const materialsOf = (page: Page) => page.getByRole("region", { name: "Materials", exact: true });
/** The alert that says exactly `text` (a field's own description repeats it without the alert role). */
const alerted = (page: Page, text: string) => page.getByRole("alert").filter({ hasText: new RegExp(`^${escape(text)}$`) });

test("a member previews an allowed online document and registers it for themselves only, with its source, boundary, collection time, ETag and stored copy, and no trace for other members or a nonmember", async ({ browser }) => {
  test.setTimeout(240_000);
  const online = await open(browser, "online-own");
  try {
    const { owner, observer, consultant, topic } = online;
    const { unique, directory } = online.fixture;
    const path = `/docs/online-${unique}.md`;
    const address = `${docsOrigin}${path}`;
    const title = `Online pilot notes ${unique}`;
    const copy = markedCopy(unique);
    const digest = sha256(copy.text);
    expect(copy.text).not.toContain("\r");
    await serve(online, path, copy.document);
    await probe(observer);

    // The preview fetches once and shows what will be stored; nothing is recorded.
    const previewed = await onlinePreview(owner, { source: docsSource, address, title });
    expect(previewed.response.ok(), previewed.text).toBe(true);
    expect(previewed.payload.request).toEqual({ topic_id: topic, connection: "fake-docs", address });
    const value = JSON.parse(previewed.text);
    expect(value).toMatchObject({
      outcome: "fetched", address, final_address: null, source: "Fake team docs", boundary: "Connection-internal document", version_kind: "ETag",
      version: tracerDocument.etag, sha256: digest, format: "Markdown", chars: copy.text.length, body: copy.text,
    });
    expect(await fakeHits(path)).toBe(1);
    const { preview } = previewed;
    await expect(preview.getByRole("heading", { name: "Preview", exact: true })).toBeVisible();
    for (const line of [
      "Source: Fake team docs", "Source boundary: Connection-internal document", `Address: ${address}`, `Version: ETag ${tracerDocument.etag}`, `SHA-256: ${digest}`,
      `Format: Markdown · ${value.size_bytes} bytes · ${value.chars} characters`, stored,
    ]) await expect(preview.getByText(line, { exact: true })).toBeVisible();
    await expect(preview.getByText(new RegExp(`^Collected at: ${utc}$`))).toBeVisible();
    await expect(preview.getByText(/^Fetched from: /)).toHaveCount(0);
    expect(await preview.locator("pre").textContent()).toBe(copy.text);
    await expect(materialsOf(owner).getByRole("heading", { name: title, exact: true })).toHaveCount(0);

    // Registering fetches again, compares the digest the member saw and records the material for its registrant only.
    const registered = await onlineRegister<RegisterRequest>(owner, "Register online material");
    expect(registered.response.ok(), registered.text).toBe(true);
    expect(Object.keys(registered.payload.request).sort()).toEqual(requestKeys);
    expect(registered.payload.request).toEqual({ topic_id: topic, command_id: commandId, connection: "fake-docs", address, title, expectation: { kind: "fetched", sha256: digest } });
    const receipt = JSON.parse(registered.text) as Receipt;
    expect(Object.keys(receipt).sort()).toEqual(receiptKeys);
    expect(await fakeHits(path)).toBe(2);
    // The form closed on the receipt, says so beside its opener and moved the focus to the new record.
    await onlineRegistered(owner, receipt);

    const record = owner.locator(`#${recordAnchor("material", receipt.material_id)}`);
    await expect(record.getByRole("heading", { name: title, exact: true })).toBeVisible();
    await expect(record.getByText(new RegExp(`^tracer_owner · Version 1 · ${utc} · Only me$`))).toBeVisible();
    await expect(record.getByText("Channel: Online material", { exact: true })).toBeVisible();
    const source = record.getByRole("group", { name: "Online source", exact: true });
    for (const line of ["Source: Fake team docs", "Source boundary: Connection-internal document", "Version kind: ETag"]) {
      await expect(source.getByText(line, { exact: true })).toBeVisible();
    }
    await expect(source.getByText(new RegExp(`^Collected at: ${utc}$`))).toBeVisible();
    const storedDigest = source.getByText(/^Stored copy SHA-256: [0-9a-f]+…$/);
    await expect(storedDigest).toBeVisible();
    expect(digest.startsWith((await storedDigest.innerText()).match(/^Stored copy SHA-256: ([0-9a-f]+)…$/)![1])).toBe(true);
    await expect(source.locator(`[title="${digest}"]`)).toHaveCount(1);
    await expect(source.getByText(/^Unconfirmed: /)).toHaveCount(0);
    await expect(record.getByText(`Original location: ${address}`, { exact: true })).toBeVisible();
    await expect(record.getByText(`Original version: ${tracerDocument.etag}`, { exact: true })).toBeVisible();
    // An online material is never revised (its other action is offered).
    await expect(materialAction(record, "Withdraw this material", { title })).toBeVisible();
    await expect(materialAction(record, "Register a new version", { title })).toHaveCount(0);
    await materialAction(record, "Open material", { title }).click();
    await expect(record.getByText("Stored copy", { exact: true })).toBeVisible();
    const storedCopy = record.locator("pre").filter({ hasText: copy.marker });
    await expect(storedCopy).toHaveCount(1);
    expect(await storedCopy.textContent()).toBe(copy.text);

    // Positive fence: the owner's later Topic members material reaches the observer's stream and S-02; the online material did not.
    const fenceTitle = `Online fence ${unique}`;
    register(directory, topic, fenceTitle);
    await expect.poll(() => notified(observer, topic, "material"), cliLive).toBe(1);
    await expect(observer.getByRole("heading", { name: fenceTitle, exact: true })).toBeVisible(live);
    expect(await notified(observer, topic, "material")).toBe(1);
    const secrets = [title, address, copy.marker, digest];
    for (const secret of secrets) expect(containsJsonString(await events(observer), secret), secret).toBe(false);
    const [observerRead] = await Promise.all([
      observer.waitForResponse(response => response.ok() && response.url().includes("read_topic_workbench")),
      readAgainButton(observer).click(),
    ]);
    const observerText = await observerRead.text();
    expect(observerText).toContain(fenceTitle);
    for (const secret of secrets) expect(observerText, secret).not.toContain(secret);
    await ready(observer);
    await noLeaks(observer, secrets);

    // A nonmember reads no topic at all: no server function answer and no DOM carries the material or the fence.
    const answers: Promise<string>[] = [];
    const collect = (response: Response) => {
      const url = response.url();
      if (url.includes("/api/") && !url.includes("/api/events")) answers.push(response.text().catch(() => ""));
    };
    consultant.on("response", collect);
    await consultant.goto(routes.evidence(topic));
    await expect(consultant.getByRole("heading", { name: "Topic unavailable" })).toBeVisible();
    consultant.off("response", collect);
    expect(answers.length).toBeGreaterThan(0);
    const deniedText = (await Promise.all(answers)).join("\n");
    for (const secret of [...secrets, fenceTitle]) expect(deniedText, secret).not.toContain(secret);
    await noLeaks(consultant, secrets);

    // The registrant may cite it as claim evidence, but it is never offered as AI context (the fence is).
    await expect(owner.getByRole("heading", { name: fenceTitle, exact: true })).toBeVisible(cliLive);
    const claim = await form(owner, "Record claim");
    await expect(claim.getByLabel(`${title} v1`, { exact: true })).toBeVisible();
    await openSession(owner);
    const composer = await form(owner, "Generate summary");
    await expect(composer.getByRole("checkbox", { name: `Attach material: ${fenceTitle}`, exact: true })).toBeVisible();
    await expect(composer.getByRole("checkbox", { name: `Attach material: ${title}`, exact: true })).toHaveCount(0);
    expect(await fakeHits(path)).toBe(2);
  } finally { await close(online); }
});

test("addresses outside the allowed sources, private resolutions, redirects outside the source and query or user name addresses are refused alike before any write, and a nonmember's preview is not found", async ({ browser }) => {
  test.setTimeout(240_000);
  const online = await open(browser, "online-policy");
  try {
    const { owner, consultant, topic } = online;
    const { unique, directory } = online.fixture;
    // One document both host names of the fake serve; only `fake-docs` on `connector-fake` may fetch it.
    const target = `/docs/policy-${unique}.md`;
    await serve(online, target, markedCopy(unique).document);
    const redirects = {
      toPublic: [`/docs/to-public-${unique}`, `${publicOrigin}${target}`],
      toApp: [`/docs/to-app-${unique}`, "http://app-e2e:8080/"],
      toMetadata: [`/docs/to-metadata-${unique}`, "http://169.254.169.254/latest/meta-data/"],
    } as const;
    for (const [path, location] of Object.values(redirects)) await serve(online, path, { status: 302, location });
    const refusals = [
      { source: docsSource, address: `${publicOrigin}${target}`, refusal: notAllowed, hit: null },
      { source: publicSource, address: `${publicOrigin}${target}`, refusal: notAllowed, hit: null },
      { source: docsSource, address: `${docsOrigin}${redirects.toPublic[0]}`, refusal: notAllowed, hit: redirects.toPublic[0] },
      { source: docsSource, address: `${docsOrigin}${redirects.toApp[0]}`, refusal: notAllowed, hit: redirects.toApp[0] },
      { source: docsSource, address: `${docsOrigin}${redirects.toMetadata[0]}`, refusal: notAllowed, hit: redirects.toMetadata[0] },
      { source: docsSource, address: `${docsOrigin}${target}?token=${unique}`, refusal: removeQuery, hit: null },
      { source: docsSource, address: `http://reader:${unique}@connector-fake:8090${target}`, refusal: removeUser, hit: null },
    ];
    for (const [index, entry] of refusals.entries()) {
      const refused = await onlinePreview(owner, { source: entry.source, address: entry.address, title: `Refused ${index} ${unique}` });
      expect(refused.response.ok(), `${entry.address}: ${refused.text}`).toBe(false);
      expect(refusalCode(refused.text)).toEqual(refusalCodes.get(entry.refusal));
      await expect(alerted(owner, entry.refusal)).toBeVisible();
      for (const button of ["Register online material", "Register as unconfirmed"]) await expect(owner.getByRole("button", { name: button, exact: true })).toHaveCount(0);
      // Only the redirecting document itself was requested; the target behind the allowed source never was.
      if (entry.hit) expect(await fakeHits(entry.hit)).toBe(1);
      expect(await fakeHits(target)).toBe(0);
    }

    // A forged registration to a refused address writes nothing and fetches nothing outside the source.
    const allowedPath = `/docs/allowed-${unique}.md`;
    const allowed = `${docsOrigin}${allowedPath}`;
    await serve(online, allowedPath, markedCopy(unique).document);
    const forgeries = [
      { address: `${publicOrigin}${target}`, hit: target, hits: 0 },
      { address: `${docsOrigin}${redirects.toMetadata[0]}`, hit: redirects.toMetadata[0], hits: 2 },
    ];
    let previewRequest: Request | undefined;
    for (const [index, forgery] of forgeries.entries()) {
      const previewed = await onlinePreview(owner, { source: docsSource, address: allowed, title: `Forged ${index} ${unique}` });
      expect(previewed.response.ok(), previewed.text).toBe(true);
      previewRequest = previewed.request;
      await owner.route("**/*register_online_material*", async route => {
        const body = route.request().postDataJSON() as { request: RegisterRequest };
        await route.continue({ postData: JSON.stringify({ request: { ...body.request, address: forgery.address } }) });
      }, { times: 1 });
      const forged = await onlineRegister(owner, "Register online material");
      expect(forged.response.ok(), forged.text).toBe(false);
      expect(refusalCode(forged.text)).toEqual("OnlineAddressNotAllowed");
      expect(await fakeHits(forgery.hit)).toBe(forgery.hits);
      expect(await fakeHits(allowedPath)).toBe(index + 1);
    }

    // A nonmember's preview of this topic is the same `not found` as one of a topic that does not exist, and fetches nothing.
    const body = (topicId: string) => ({ request: { topic_id: topicId, connection: "fake-docs", address: allowed } });
    const outsider = await replay(consultant, previewRequest!, body(topic));
    const missing = await replay(consultant, previewRequest!, body(randomUUID()));
    expect(outsider.ok).toBe(false);
    expectUnknownTarget(outsider.text);
    expect(outsider).toEqual(missing);
    expect(await fakeHits(allowedPath)).toBe(forgeries.length);

    // Fence: a later Topic members material is the only material of the topic; no refusal recorded anything.
    const fenceTitle = `Policy fence ${unique}`;
    register(directory, topic, fenceTitle);
    await expect(owner.getByRole("heading", { name: fenceTitle, exact: true })).toBeVisible(cliLive);
    await expect(materialsOf(owner).getByRole("article")).toHaveCount(1);
    await expect(owner.getByText("Channel: Online material", { exact: true })).toHaveCount(0);
  } finally { await close(online); }
});

test("failed fetches show their reason and register only as unconfirmed, never as evidence or AI context, while a changed or recovered document is refused without a write", async ({ browser }) => {
  test.setTimeout(240_000);
  const online = await open(browser, "online-failures");
  try {
    const { owner, topic } = online;
    const { unique, directory } = online.fixture;
    const providerBody = `Provider says no ${unique}`;
    const failures = [
      { path: `/docs/too-large-${unique}.md`, document: { size_bytes: web.max_bytes + 1 }, reason: reasons.tooLarge },
      { path: `/docs/slow-${unique}.md`, document: { ...tracerDocument, delay_ms: web.timeout_ms + 1000 }, reason: reasons.timedOut },
      { path: `/docs/page-${unique}.html`, document: { content_type: "text/html; charset=utf-8", body: `<p>${providerBody}</p>` }, reason: reasons.format },
      { path: `/docs/denied-${unique}.md`, document: { status: 403, content_type: "text/plain; charset=utf-8", body: providerBody }, reason: reasons.denied },
    ];
    for (const failure of failures) {
      await serve(online, failure.path, failure.document);
      const address = `${docsOrigin}${failure.path}`;
      const previewed = await onlinePreview(owner, { source: docsSource, address, title: `Unconfirmed notes ${unique}` });
      expect(previewed.response.ok(), previewed.text).toBe(true);
      expect(JSON.parse(previewed.text)).toMatchObject({ outcome: "unconfirmed", address, source: "Fake team docs", boundary: "Connection-internal document", reason: failure.reason });
      await expect(previewed.preview.getByText(`Could not fetch: ${failure.reason}.`, { exact: true })).toBeVisible();
      await expect(previewed.preview.getByText(storedUnconfirmed, { exact: true })).toBeVisible();
      await expect(previewed.preview.getByRole("button", { name: "Register as unconfirmed", exact: true })).toBeVisible();
      await expect(previewed.preview.getByRole("button", { name: "Register online material", exact: true })).toHaveCount(0);
      expect(await fakeHits(failure.path)).toBe(1);
      await noLeaks(owner, [providerBody]);
    }

    // The last failure (403) is registered as unconfirmed: it is fetched again and keeps the reason of that second fetch.
    const denied = failures[failures.length - 1];
    const deniedTitle = `Unconfirmed notes ${unique}`;
    const registered = await onlineRegister<RegisterRequest>(owner, "Register as unconfirmed");
    expect(registered.response.ok(), registered.text).toBe(true);
    expect(registered.payload.request).toEqual({ topic_id: topic, command_id: commandId, connection: "fake-docs", address: `${docsOrigin}${denied.path}`, title: deniedTitle, expectation: { kind: "unconfirmed" } });
    const receipt = JSON.parse(registered.text) as Receipt;
    expect(Object.keys(receipt).sort()).toEqual(receiptKeys);
    expect(await fakeHits(denied.path)).toBe(2);
    const record = owner.locator(`#${recordAnchor("material", receipt.material_id)}`);
    await expect(record.getByRole("heading", { name: deniedTitle, exact: true })).toBeVisible();
    await expect(record.getByText("Channel: Online material", { exact: true })).toBeVisible();
    const source = record.getByRole("group", { name: "Online source", exact: true });
    await expect(source.getByText("Source: Fake team docs", { exact: true })).toBeVisible();
    await expect(source.getByText(`Unconfirmed: ${reasons.denied}`, { exact: true })).toBeVisible();
    await expect(source.getByText(neverOffered, { exact: true })).toBeVisible();
    await expect(source.getByText(/^Stored copy SHA-256: /)).toHaveCount(0);
    await expect(source.getByText(/^Version kind: /)).toHaveCount(0);
    // Opened, an unconfirmed material has no stored copy to head.
    await materialAction(record, "Open material", { title: deniedTitle }).click();
    await expect(record.getByText("Showing version 1", { exact: false })).toBeVisible();
    await expect(record.getByText("Stored copy", { exact: true })).toHaveCount(0);
    await noLeaks(owner, [providerBody]);

    // Never claim evidence or AI context; the Topic members fence is both.
    const fenceTitle = `Failure fence ${unique}`;
    register(directory, topic, fenceTitle);
    await expect(owner.getByRole("heading", { name: fenceTitle, exact: true })).toBeVisible(cliLive);
    const claim = await form(owner, "Record claim");
    await expect(claim.getByLabel(`${fenceTitle} v1`, { exact: true })).toBeVisible();
    await expect(claim.getByLabel(`${deniedTitle} v1`, { exact: true })).toHaveCount(0);
    await openSession(owner);
    const composer = await form(owner, "Generate summary");
    await expect(composer.getByRole("checkbox", { name: `Attach material: ${fenceTitle}`, exact: true })).toBeVisible();
    await expect(composer.getByRole("checkbox", { name: `Attach material: ${deniedTitle}`, exact: true })).toHaveCount(0);

    // A document that changed after the preview is refused: fetched again, nothing written.
    const changedPath = `/docs/changed-${unique}.md`;
    const changedTitle = `Changed notes ${unique}`;
    const original = markedCopy(unique);
    await serve(online, changedPath, original.document);
    const before = await onlinePreview(owner, { source: docsSource, address: `${docsOrigin}${changedPath}`, title: changedTitle });
    expect(JSON.parse(before.text)).toMatchObject({ outcome: "fetched", sha256: sha256(original.text) });
    await fakeDocument(changedPath, { ...original.document, body: `${original.document.body}Changed after the preview ${unique}\r\n` });
    const refusedChange = await onlineRegister(owner, "Register online material");
    expect(refusedChange.response.ok(), refusedChange.text).toBe(false);
    expect(refusalCode(refusedChange.text)).toEqual("OnlineChanged");
    await expect(alerted(owner, `Not committed: ${changed} Your inputs are retained.`)).toBeVisible();
    expect(await fakeHits(changedPath)).toBe(2);

    // A document that fails in the preview but answers at registration is refused as unconfirmed.
    const laterPath = `/docs/later-${unique}.md`;
    const laterTitle = `Later notes ${unique}`;
    online.paths.push(laterPath);
    const missing = await onlinePreview(owner, { source: docsSource, address: `${docsOrigin}${laterPath}`, title: laterTitle });
    expect(JSON.parse(missing.text)).toMatchObject({ outcome: "unconfirmed", reason: reasons.notFound });
    await expect(missing.preview.getByText(`Could not fetch: ${reasons.notFound}.`, { exact: true })).toBeVisible();
    await fakeDocument(laterPath, markedCopy(unique).document);
    const refusedRecovery = await onlineRegister(owner, "Register as unconfirmed");
    expect(refusedRecovery.response.ok(), refusedRecovery.text).toBe(false);
    expect(refusalCode(refusedRecovery.text)).toEqual("OnlineNowFetchable");
    await expect(alerted(owner, `Not committed: ${fetchableNow} Your inputs are retained.`)).toBeVisible();
    expect(await fakeHits(laterPath)).toBe(2);

    // Fence: a second Topic members material arrives after both refusals; the topic has the unconfirmed material and two fences only.
    const lastFence = `Failure fence 2 ${unique}`;
    register(directory, topic, lastFence);
    await expect(owner.getByRole("heading", { name: lastFence, exact: true })).toBeVisible(cliLive);
    await expect(materialsOf(owner).getByRole("article")).toHaveCount(3);
    for (const title of [changedTitle, laterTitle]) await expect(owner.getByRole("heading", { name: title, exact: true })).toHaveCount(0);
  } finally { await close(online); }
});

test("a lost registration response keeps its recovery through live updates and Reload, and the retry sends the byte-identical request for one material", async ({ browser }) => {
  test.setTimeout(240_000);
  const online = await open(browser, "online-lost");
  try {
    const { owner, topic } = online;
    const { unique, directory } = online.fixture;
    const path = `/docs/lost-${unique}.md`;
    const address = `${docsOrigin}${path}`;
    const title = `Lost online notes ${unique}`;
    const copy = markedCopy(unique);
    await serve(online, path, copy.document);
    const previewed = await onlinePreview(owner, { source: docsSource, address, title });
    expect(previewed.response.ok(), previewed.text).toBe(true);

    // The registration commits but its response is lost.
    let lost: { body: string | null; ok: boolean; text: string } | undefined;
    await owner.route("**/*register_online_material*", async route => {
      const response = await route.fetch();
      lost = { body: route.request().postData(), ok: response.ok(), text: await response.text() };
      await route.abort("failed");
    }, { times: 1 });
    await previewed.preview.getByRole("button", { name: "Register online material", exact: true }).click();
    // The form stays open with its preview and says the outcome is unknown.
    await expect(previewed.form.getByRole("alert")).toHaveText(formUnknown);
    await expect(owner.getByRole("button", { name: "Register a material", exact: true })).toHaveAttribute("aria-expanded", "true");
    expect(lost).toBeDefined();
    expect(lost!.ok, lost!.text).toBe(true);
    expect(lost!.body).not.toBeNull();
    const lostPayload: { request: RegisterRequest } = JSON.parse(lost!.body!);
    expect(lostPayload.request).toEqual({
      topic_id: topic, command_id: commandId, connection: "fake-docs", address, title, expectation: { kind: "fetched", sha256: sha256(copy.text) },
    });
    const lostResult = JSON.parse(lost!.text) as Receipt;
    expect(Object.keys(lostResult).sort()).toEqual(receiptKeys);
    expect(await fakeHits(path)).toBe(2);
    // Confirming is pressing the same register button again, under the kept preview.
    const retry = previewed.preview.getByRole("button", { name: "Register online material", exact: true });
    await expect(retry).toBeEnabled();

    // A live update and an explicit Reload keep the retained request and its recovery.
    const fenceTitle = `Lost fence ${unique}`;
    register(directory, topic, fenceTitle);
    await expect(owner.getByRole("heading", { name: fenceTitle, exact: true })).toBeVisible(cliLive);
    await expect(previewed.form.getByRole("alert")).toHaveText(formUnknown);
    await expect(retry).toBeEnabled();
    await reloadWorkbench(owner);
    await expect(owner.locator(`#${recordAnchor("material", lostResult.material_id)}`).getByRole("heading", { name: title, exact: true })).toBeVisible();
    await expect(previewed.form.getByRole("alert")).toHaveText(formUnknown);
    await expect(retry).toBeEnabled();

    // A move to another area and back: the form is still open before anything reopens it, and keeps its preview, inputs and unknown status.
    await goToArea(owner, "overview");
    await goToArea(owner, "evidence");
    await expect(owner.getByRole("button", { name: "Register a material", exact: true })).toHaveAttribute("aria-expanded", "true");
    await expect(previewed.form.getByRole("alert")).toHaveText(formUnknown);
    await expect(previewed.preview).toBeVisible();
    await expect(previewed.form.getByLabel("Address", { exact: true })).toHaveValue(address);
    await expect(previewed.form.getByLabel("Material title", { exact: true })).toHaveValue(title);
    await expect(retry).toBeEnabled();

    // The retry is the same request; it returns the original receipt without fetching again or recording a second material.
    const [receipt] = await Promise.all([
      owner.waitForResponse(candidate => candidate.request().method() === "POST" && candidate.url().includes("register_online_material")),
      retry.click(),
    ]);
    expect(receipt.ok(), await receipt.text()).toBe(true);
    expect(receipt.request().postData()).toBe(lost!.body);
    expect(await receipt.json()).toEqual(lostResult);
    await onlineRegistered(owner, lostResult);
    await expect(retry).toBeHidden();
    await expect(owner.getByText(formUnknown, { exact: true })).toHaveCount(0);
    await expect(materialsOf(owner).getByRole("heading", { name: title, exact: true })).toHaveCount(1);
    await expect(materialsOf(owner).getByRole("article")).toHaveCount(2);
    expect(await fakeHits(path)).toBe(2);
  } finally { await close(online); }
});
