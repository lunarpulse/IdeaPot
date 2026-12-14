import { randomBytes } from "node:crypto";
import { readFileSync } from "node:fs";
import { join } from "node:path";
import { execFileSync } from "node:child_process";
import { expect, test } from "@playwright/test";
import type { Browser, Page } from "@playwright/test";
import {
  captureResponses, commandId, connectorSecret, connectorSecretsCleanup, containsJsonString, events, fakeAuthStats, fakeDocument, fakeHits, fakeRemove,
  grantScope, onlinePreview, onlineRegister, openEvidence, openMembersFixture, probe, recordAnchor, run, secretForms, seedMembersTopic, signInMembers, neverOffered,
} from "./support";
import type { FakeDocument, MembersFixture } from "./support";

// The fake source's checked-in documents; each test serves copies under its own unique paths through the control API.
const documents = JSON.parse(readFileSync(join(__dirname, "fixtures", "connector-web.json"), "utf8")).documents as Record<string, FakeDocument>;
const tracerDocument = documents["/docs/tracer.md"];
if (!tracerDocument?.body?.includes("\r\n")) throw new Error("The connector fixture's /docs/tracer.md must use CRLF line endings");

// The credentialed connection (`config/connectors-e2e.json`): its option label, origin and the operator's secret file.
const authSource = "Fake authenticated docs — Connection-internal document";
const authOrigin = "http://auth-docs.connector-fake.test:8090";
const secretFile = "fake-auth-docs-token";

// Exact sentences (ConnectorIssue::describe, the CredentialProblem lines of `connectors check`).
const reasons = {
  noCredentials: "The connection has no usable credentials",
  denied: "The source denied access",
  unreadable: "The source sent a response that could not be read",
};

type Online = { fixture: MembersFixture; topic: string; owner: Page; observer: Page; paths: string[] };

/** A fresh random secret each run (never committed): `ideapot-planted-<32 hex>`. */
const planted = () => `ideapot-planted-${randomBytes(16).toString("hex")}`;

/** `tracer_owner` (owner) and `tracer_observer` (member) on the topic's S-02, with the authenticated docs connection allowed for the topic (`/`). */
async function open(browser: Browser, label: string): Promise<Online> {
  const fixture = await openMembersFixture(browser, label);
  try {
    const { topic, ownerId } = seedMembersTopic(fixture, label);
    grantScope(topic, ownerId, "fake-auth-docs", authOrigin);
    await signInMembers(fixture.pages);
    const [owner, observer] = fixture.pages;
    for (const page of [owner, observer]) { await openEvidence(page, topic); }
    return { fixture, topic, owner, observer, paths: [] };
  } catch (error) {
    await fixture.close();
    throw error;
  }
}

/** Removes the documents and the operator's secret file, so no later test starts from this one's state. */
async function close(online: Online) {
  connectorSecretsCleanup(secretFile);
  await Promise.allSettled(online.paths.map(path => fakeRemove(path)));
  await online.fixture.close();
}

/** Serves `document` at `path` and removes it when the test closes. */
async function serve(online: Online, path: string, document: FakeDocument) {
  online.paths.push(path);
  await fakeDocument(path, document);
}

/** The Markdown fixture with a unique line, requiring `tokens` (when given) in `Authorization: Bearer`. */
function guarded(unique: string, tokens: string[] | undefined, extra: FakeDocument = {}): FakeDocument {
  return { ...tracerDocument, body: `${tracerDocument.body}Guarded marker ${unique}\r\n`, accept_bearer: tokens, ...extra };
}

/** The sentence a failed preview shows. */
const couldNotFetch = (reason: string) => `Could not fetch: ${reason}.`;

/** The page (content, accessibility snapshot, title) holds no form of any of `secrets`. */
async function noFormLeaks(page: Page, secrets: string[]) {
  for (const surface of [await page.content(), await page.locator("body").ariaSnapshot(), await page.title()]) {
    for (const secret of secrets) for (const form of secretForms(secret)) expect(surface).not.toContain(form);
  }
}

/** No collected text holds any form of any of `secrets`. */
function noFormsIn(texts: string[], secrets: string[]) {
  for (const text of texts) for (const secret of secrets) for (const form of secretForms(secret)) expect(text).not.toContain(form);
}

/**
 * Everything a member's browser and the notification stream received must carry no form of `secrets`. Each surface is first shown to
 * hold what it should: a response body with `expected`, and at least one notification frame for each page in `notified`.
 */
async function expectNone(responses: { settled: () => Promise<string[]> }, pages: Page[], notified: Page[], secrets: string[], expected: string) {
  const bodies = await responses.settled();
  expect(bodies.some(body => body.includes(expected)), `a response carried ${expected}`).toBe(true);
  for (const page of notified) await expect.poll(async () => (await events(page)).length, { timeout: 30_000 }).toBeGreaterThan(0);
  noFormsIn(bodies, secrets);
  for (const page of pages) {
    noFormsIn([JSON.stringify(await events(page))], secrets);
    for (const secret of secrets) expect(containsJsonString(await events(page), secret), "no notification carries it").toBe(false);
    await noFormLeaks(page, secrets);
  }
}

test("a missing secret file is no request, an installed one authenticates every fetch, a revoked one is denied without a retry, and a replaced file takes effect without a restart, with the secret in no response, event, page or CLI output", async ({ browser }) => {
  test.setTimeout(300_000);
  const online = await open(browser, "credentials-lifecycle");
  try {
    const { owner, observer, topic } = online;
    const { unique } = online.fixture;
    const [tokA, tokB] = [planted(), planted()];
    connectorSecret(secretFile, null);
    const responses = captureResponses(owner);
    await probe(owner);
    await probe(observer);
    const path = `/docs/auth-${unique}.md`;
    const address = `${authOrigin}${path}`;
    const title = `Authenticated notes ${unique}`;
    await serve(online, path, guarded(unique, [tokA]));

    // No file: the fixed sentence, and the fake saw no request at all (no hit, nothing judged).
    const missing = await onlinePreview(owner, { source: authSource, address, title });
    expect(missing.response.ok(), missing.text).toBe(true);
    expect(JSON.parse(missing.text)).toMatchObject({ outcome: "unconfirmed", address, source: "Fake authenticated docs", reason: reasons.noCredentials });
    await expect(missing.preview.getByText(couldNotFetch(reasons.noCredentials), { exact: true })).toBeVisible();
    expect(await fakeHits(path)).toBe(0);
    expect(await fakeAuthStats(path)).toEqual({ accepted: 0, rejected: 0, missing: 0, pending: 0 });
    await noFormLeaks(owner, [tokA, tokB]);

    // The operator installs the secret: the next preview authenticates and fetches once.
    connectorSecret(secretFile, tokA);
    const fetched = await onlinePreview(owner, { source: authSource, address, title });
    expect(fetched.response.ok(), fetched.text).toBe(true);
    expect(JSON.parse(fetched.text)).toMatchObject({ outcome: "fetched", address, source: "Fake authenticated docs", boundary: "Connection-internal document" });
    expect(await fakeAuthStats(path)).toEqual({ accepted: 1, rejected: 0, missing: 0, pending: 0 });
    expect(await fakeHits(path)).toBe(1);

    // Registering fetches again with the file's current value and records the same kind of material as any online document.
    const registered = await onlineRegister<{ connection: string }>(owner, "Register online material");
    expect(registered.response.ok(), registered.text).toBe(true);
    expect(registered.payload.request.connection).toBe("fake-auth-docs");
    expect(Object.keys(registered.payload.request).sort()).toEqual(["address", "command_id", "connection", "expectation", "title", "topic_id"]);
    expect(registered.payload.request).toMatchObject({ topic_id: topic, command_id: commandId, connection: "fake-auth-docs", address, title });
    const receipt = JSON.parse(registered.text) as { material_id: string; cursor: string };
    expect(Object.keys(receipt).sort()).toEqual(["cursor", "material_id"]);
    expect(await fakeAuthStats(path)).toEqual({ accepted: 2, rejected: 0, missing: 0, pending: 0 });
    const record = owner.locator(`#${recordAnchor("material", receipt.material_id)}`);
    await expect(record.getByRole("heading", { name: title, exact: true })).toBeVisible();
    const source = record.getByRole("group", { name: "Online source", exact: true });
    await expect(source.getByText("Source: Fake authenticated docs", { exact: true })).toBeVisible();
    // The provider's ETag is not trusted as the version marker on an authenticated connection: the content digest is.
    await expect(source.getByText("Version kind: content digest", { exact: true })).toBeVisible();
    await expect(source.getByText(/^Unconfirmed: /)).toHaveCount(0);

    // The provider now accepts only `tokB` while the file still holds `tokA`: denied, the file re-read, the same value, no retry.
    await serve(online, path, guarded(unique, [tokB]));
    const hitsBefore = await fakeHits(path);
    const denied = await onlinePreview(owner, { source: authSource, address, title });
    expect(JSON.parse(denied.text)).toMatchObject({ outcome: "unconfirmed", reason: reasons.denied });
    await expect(denied.preview.getByText(couldNotFetch(reasons.denied), { exact: true })).toBeVisible();
    expect(await fakeHits(path), "one request, no retry of an unchanged value").toBe(hitsBefore + 1);
    expect(await fakeAuthStats(path)).toEqual({ accepted: 2, rejected: 1, missing: 0, pending: 0 });
    await noFormLeaks(owner, [tokA, tokB]);

    // The operator replaces the file (atomic rename, no restart): the very next fetch uses the new value.
    connectorSecret(secretFile, tokB);
    const rotated = await onlinePreview(owner, { source: authSource, address, title });
    expect(JSON.parse(rotated.text)).toMatchObject({ outcome: "fetched" });
    expect(await fakeAuthStats(path)).toEqual({ accepted: 3, rejected: 1, missing: 0, pending: 0 });

    // The operator's check names each connection and never a value.
    const checked = run(["connectors", "check"]);
    expect(checked).toContain("fake-docs: no credential needed");
    expect(checked).toContain(`fake-auth-docs: credential ready`);
    noFormsIn([checked], [tokA, tokB]);

    await expectNone(responses, [owner, observer], [owner], [tokA, tokB], "Fake authenticated docs");
  } finally { await close(online); }
});

test("a secret rotated while a request is held is retried once with the new value, a second member's concurrent import uses the new value too, and each screen shows only a final answer and nothing of the other member's material", async ({ browser }) => {
  test.setTimeout(300_000);
  const online = await open(browser, "credentials-rotation");
  try {
    const { owner, observer } = online;
    const { unique } = online.fixture;
    const [tokA, tokB] = [planted(), planted()];
    connectorSecret(secretFile, tokA);
    const responses = [captureResponses(owner), captureResponses(observer)];
    await probe(owner);
    await probe(observer);
    const path = `/docs/auth-rotate-${unique}.md`;
    const address = `${authOrigin}${path}`;
    const ownerTitle = `Owner rotation notes ${unique}`;
    const observerTitle = `Observer rotation notes ${unique}`;
    // A short hold keeps the first request at the fake while the operator rotates; the whole import still fits the fetch time limit.
    await serve(online, path, guarded(unique, [tokA], { hold_ms: 1_800 }));

    // The owner's request waits at the fake (pending 1) until the operator revokes `tokA` and installs `tokB`.
    const first = onlinePreview(owner, { source: authSource, address, title: ownerTitle });
    await expect.poll(async () => (await fakeAuthStats(path)).pending, { timeout: 15_000 }).toBe(1);
    await serve(online, path, guarded(unique, [tokB]));
    connectorSecret(secretFile, tokB);

    // The second member imports meanwhile: the file already holds `tokB`, so their request is accepted at once.
    const second = await onlinePreview(observer, { source: authSource, address, title: observerTitle });
    expect(second.response.ok(), second.text).toBe(true);
    expect(JSON.parse(second.text)).toMatchObject({ outcome: "fetched" });

    // The held request is judged against the revoked value (401), the file re-read, and tried once more with `tokB`.
    const held = await first;
    expect(held.response.ok(), held.text).toBe(true);
    expect(JSON.parse(held.text)).toMatchObject({ outcome: "fetched", address });
    expect(await fakeAuthStats(path)).toEqual({ accepted: 2, rejected: 1, missing: 0, pending: 0 });
    expect(await fakeHits(path), "the held request, the second member's, and one retry").toBe(3);

    // Both register; each sees only their own material.
    const ownerReceipt = JSON.parse((await onlineRegister(owner, "Register online material")).text) as { material_id: string };
    const observerReceipt = JSON.parse((await onlineRegister(observer, "Register online material")).text) as { material_id: string };
    await expect(owner.getByRole("heading", { name: ownerTitle, exact: true })).toBeVisible();
    await expect(observer.getByRole("heading", { name: observerTitle, exact: true })).toBeVisible();
    await expect(owner.getByRole("heading", { name: observerTitle, exact: true })).toHaveCount(0);
    await expect(observer.getByRole("heading", { name: ownerTitle, exact: true })).toHaveCount(0);
    await expect(owner.locator(`#${recordAnchor("material", observerReceipt.material_id)}`)).toHaveCount(0);
    await expect(observer.locator(`#${recordAnchor("material", ownerReceipt.material_id)}`)).toHaveCount(0);
    for (const page of [owner, observer]) await noFormLeaks(page, [tokA, tokB]);
    for (const [index, capture] of responses.entries()) {
      await expectNone(capture, [[owner, observer][index]], [[owner, observer][index]], [tokA, tokB], index === 0 ? ownerTitle : observerTitle);
    }
  } finally { await close(online); }
});

test("a provider that reflects the token in a denial or a success is a fixed sentence with nothing stored, an unconfirmed registration shows only the denial, and a world-readable file is no credential, with the token in no surface and the check naming the reason", async ({ browser }) => {
  test.setTimeout(300_000);
  const online = await open(browser, "credentials-adversarial");
  try {
    const { owner, observer } = online;
    const { unique } = online.fixture;
    const tokA = planted();
    connectorSecret(secretFile, tokA);
    const responses = captureResponses(owner);
    await probe(owner);
    await probe(observer);

    // A 401 whose body, `WWW-Authenticate` and `Set-Cookie` reflect the token: the denial sentence, recorded as unconfirmed on request.
    const deniedPath = `/docs/auth-denied-${unique}.md`;
    const deniedAddress = `${authOrigin}${deniedPath}`;
    const deniedTitle = `Reflected denial ${unique}`;
    await serve(online, deniedPath, guarded(unique, [planted()], { echo_authorization: true }));
    const denied = await onlinePreview(owner, { source: authSource, address: deniedAddress, title: deniedTitle });
    expect(denied.response.ok(), denied.text).toBe(true);
    expect(JSON.parse(denied.text)).toMatchObject({ outcome: "unconfirmed", reason: reasons.denied });
    await expect(denied.preview.getByText(couldNotFetch(reasons.denied), { exact: true })).toBeVisible();
    expect(await fakeAuthStats(deniedPath)).toMatchObject({ accepted: 0, rejected: 1, missing: 0 });
    const recorded = await onlineRegister<{ expectation: { kind: string } }>(owner, "Register as unconfirmed");
    expect(recorded.response.ok(), recorded.text).toBe(true);
    expect(recorded.payload.request.expectation).toEqual({ kind: "unconfirmed" });
    const receipt = JSON.parse(recorded.text) as { material_id: string };
    const record = owner.locator(`#${recordAnchor("material", receipt.material_id)}`);
    await expect(record.getByRole("heading", { name: deniedTitle, exact: true })).toBeVisible();
    const source = record.getByRole("group", { name: "Online source", exact: true });
    await expect(source.getByText(`Unconfirmed: ${reasons.denied}`, { exact: true })).toBeVisible();
    await expect(source.getByText(neverOffered, { exact: true })).toBeVisible();
    await expect(observer.getByRole("heading", { name: deniedTitle, exact: true })).toHaveCount(0);
    await noFormLeaks(owner, [tokA]);

    // A 200 that reflects the token in its body and `ETag`: not a document, and nothing is stored.
    const echoPath = `/docs/auth-echo-${unique}.md`;
    await serve(online, echoPath, guarded(unique, [tokA], { echo_authorization: true }));
    const materials = owner.getByRole("region", { name: "Materials", exact: true }).getByRole("article");
    const materialCount = await materials.count();
    const echoed = await onlinePreview(owner, { source: authSource, address: `${authOrigin}${echoPath}`, title: `Reflected success ${unique}` });
    expect(echoed.response.ok(), echoed.text).toBe(true);
    expect(JSON.parse(echoed.text)).toMatchObject({ outcome: "unconfirmed", reason: reasons.unreadable });
    await expect(echoed.preview.getByText(couldNotFetch(reasons.unreadable), { exact: true })).toBeVisible();
    expect(await fakeAuthStats(echoPath)).toMatchObject({ accepted: 1, rejected: 0 });
    await expect(materials).toHaveCount(materialCount);
    await expect(owner.getByRole("heading", { name: `Reflected success ${unique}`, exact: true })).toHaveCount(0);
    await noFormLeaks(owner, [tokA]);

    // A world-readable file is no credential: the sentence, no request, and the operator's check names the reason.
    const okPath = `/docs/auth-mode-${unique}.md`;
    await serve(online, okPath, guarded(unique, [tokA]));
    connectorSecret(secretFile, tokA, 0o644);
    const open644 = await onlinePreview(owner, { source: authSource, address: `${authOrigin}${okPath}`, title: `World readable ${unique}` });
    expect(JSON.parse(open644.text)).toMatchObject({ outcome: "unconfirmed", reason: reasons.noCredentials });
    await expect(open644.preview.getByText(couldNotFetch(reasons.noCredentials), { exact: true })).toBeVisible();
    expect(await fakeHits(okPath)).toBe(0);
    let cliOutput = "";
    let cliStatus = 0;
    try {
      cliOutput = run(["connectors", "check"]);
    } catch (error) {
      const failure = error as { status: number; stdout: string; stderr: string };
      cliStatus = failure.status;
      cliOutput = `${failure.stdout}${failure.stderr}`;
    }
    expect(cliStatus).toBe(1);
    expect(cliOutput).toContain("fake-docs: no credential needed");
    expect(cliOutput).toContain("fake-auth-docs: no credential — permissions too open (allow owner and group read only)");
    noFormsIn([cliOutput], [tokA]);
    // Usage errors are a different status and print no connection line.
    expect(() => execFileSync(process.env.IDEAPOT_CLI!, ["connectors", "check", "--verbose"], { encoding: "utf8", stdio: "pipe" })).toThrow();

    await expectNone(responses, [owner, observer], [owner], [tokA], deniedTitle);
  } finally { await close(online); }
});
