import { randomUUID } from "node:crypto";
import { readFileSync } from "node:fs";
import { join } from "node:path";
import { expect, test } from "@playwright/test";
import type { Browser, Page, Request } from "@playwright/test";
import {
  addressNotAllowed, admitScopeAdmin, allowedPrefixes, chooseOnlineSource, cliLive, commitWorkbench, connectorScopeLine, connectorScopeLines, connectorScopes, escape, fakeDocument,
  fakeHits, fakeRemove, form, grantScope, importAgainButton, noConnectorScopes, noLeaks, noOnlineSources, notified, onlinePreview, onlineRegister, onlineRegistered,
  onlineSourceChoice, onlineSourcesDirect, openEvidence, openMembersFixture, openSettings, pin, probe, recordAnchor, register, reloadWorkbench, replay, revokeScope, routes,
  scopeRevoked, scopeRevokedCitation, scopeRevokedNote, seedMembersTopic, seedTopicAccounts, signInMembers, expectUnknownTarget, refusalCode,
} from "./support";
import type { FakeDocument, MembersFixture, WorkbenchPayload } from "./support";

// The fake source's checked-in documents; each test serves copies under its own unique paths through the control API.
const documents = JSON.parse(readFileSync(join(__dirname, "fixtures", "connector-web.json"), "utf8")).documents as Record<string, FakeDocument>;
const tracerDocument = documents["/docs/tracer.md"];
if (!tracerDocument?.body?.includes("\r\n")) throw new Error("The connector fixture's /docs/tracer.md must use CRLF line endings");

// The allowed sources (`config/connectors-e2e.json`) as the options and the S-12 lines name them.
const docsSource = "Fake team docs — Connection-internal document";
const publicSource = "Fake public web — Public web";
const docsOrigin = "http://connector-fake:8090";
const publicOrigin = "http://public-web.connector-fake.test:8090";
const prefix = "/docs/scoped/";
const granted = "connector scope grant recorded";
const alreadyGranted = "connector scope already granted";
const revoked = "connector scope revoke recorded";

type Grant = [connection: string, origin: string, pathPrefix?: string];
type Online = { fixture: MembersFixture; topic: string; ownerId: string; owner: Page; observer: Page; consultant: Page; paths: string[] };
type ClaimAction = { RecordClaim: { body: string; form: string; state: string; evidence: { material_id: string; version: number }[]; condition: string | null; scope: string | null; review_result: string | null } };

/** `tracer_owner` (owner) and `tracer_observer` (member) on the topic's S-02; `tracer_consultant` is signed in but no member. `grants` are made before any page loads. */
async function open(browser: Browser, label: string, grants: Grant[] = []): Promise<Online> {
  const fixture = await openMembersFixture(browser, label);
  try {
    const { topic, ownerId } = seedMembersTopic(fixture, label);
    for (const [connection, origin, pathPrefix] of grants) expect(grantScope(topic, ownerId, connection, origin, pathPrefix)).toBe(granted);
    await signInMembers(fixture.pages);
    const [owner, observer, consultant] = fixture.pages;
    for (const page of [owner, observer]) { await openEvidence(page, topic); }
    return { fixture, topic, ownerId, owner, observer, consultant, paths: [] };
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

/** The Markdown fixture with a unique line, so its stored copy can be traced. */
function markedCopy(unique: string): FakeDocument {
  return { ...tracerDocument, body: `${tracerDocument.body}Scope marker ${unique}\r\n` };
}

const materialsOf = (page: Page) => page.getByRole("region", { name: "Materials", exact: true });
/** The alert that says exactly `text` (a field's own description repeats it without the alert role). */
const alerted = (page: Page, text: string) => page.getByRole("alert").filter({ hasText: new RegExp(`^${escape(text)}$`) });

test("a scope the administrator grants with a path prefix shows to the topic's members on the settings and the online form and to no one else, reaches a member live, and only an address inside it registers", async ({ browser }) => {
  test.setTimeout(240_000);
  const online = await open(browser, "scope-grant");
  try {
    const { owner, observer, consultant, topic, ownerId } = online;
    const { unique } = online.fixture;
    const inside = `/docs/scoped/in-${unique}.md`;
    const outside = `/docs/other-${unique}.md`;
    const title = `Scoped notes ${unique}`;
    await serve(online, inside, markedCopy(unique));
    await serve(online, outside, markedCopy(unique));
    // The scope administrator is a member of the topic from here on; the grant itself is the only change below.
    admitScopeAdmin(topic, ownerId);

    // Before any grant the online form offers nothing, and the settings say so.
    const none = await chooseOnlineSource(owner);
    await expect(none.getByText(noOnlineSources, { exact: true })).toBeVisible();
    await expect(onlineSourceChoice(none)).toHaveCount(0);
    await openSettings(observer, topic);
    await expect(connectorScopes(observer).getByText(noConnectorScopes, { exact: true })).toBeVisible();

    // The grant reaches the member's open settings live (a `topic` notification, no reload) and shows the prefix.
    await probe(observer);
    const stillHere = await pin(observer);
    const before = await notified(observer, topic, "topic");
    expect(grantScope(topic, ownerId, "fake-docs", docsOrigin, prefix)).toBe(granted);
    expect(grantScope(topic, ownerId, "fake-docs", docsOrigin, prefix)).toBe(alreadyGranted);
    await expect.poll(() => notified(observer, topic, "topic"), cliLive).toBeGreaterThan(before);
    const line = connectorScopeLine("Fake team docs", "Connection-internal document", `${docsOrigin}${prefix}`);
    await expect(connectorScopeLines(observer)).toHaveText([line], cliLive);
    await expect(connectorScopes(observer).getByText(noConnectorScopes, { exact: true })).toHaveCount(0);
    await stillHere();

    // The owner reads the same line; the online form lists only the granted source and names the prefix.
    await openSettings(owner, topic);
    await expect(connectorScopeLines(owner)).toHaveText([line]);
    for (const member of [owner, observer]) {
      await openEvidence(member, topic);
      const registration = await chooseOnlineSource(member, docsSource);
      await expect(allowedPrefixes(registration, [`${docsOrigin}${prefix}`])).toBeVisible();
      await expect(onlineSourceChoice(registration).getByRole("option", { name: publicSource, exact: true })).toHaveCount(0);
    }

    // An address inside the prefix registers (fetched once to preview, once to register).
    const address = `${docsOrigin}${inside}`;
    const previewed = await onlinePreview(owner, { source: docsSource, address, title });
    expect(previewed.response.ok(), previewed.text).toBe(true);
    expect(JSON.parse(previewed.text)).toMatchObject({ outcome: "fetched", address });
    const registered = await onlineRegister(owner, "Register online material");
    expect(registered.response.ok(), registered.text).toBe(true);
    await onlineRegistered(owner, JSON.parse(registered.text));
    expect(await fakeHits(inside)).toBe(2);

    // The same origin outside the prefix is refused with the policy sentence, before any request to the document.
    const refused = await onlinePreview(owner, { source: docsSource, address: `${docsOrigin}${outside}`, title: `Out of scope ${unique}` });
    expect(refused.response.ok(), refused.text).toBe(false);
    expect(refusalCode(refused.text)).toEqual("OnlineAddressNotAllowed");
    await expect(alerted(owner, addressNotAllowed)).toBeVisible();
    for (const button of ["Register online material", "Register as unconfirmed"]) await expect(owner.getByRole("button", { name: button, exact: true })).toHaveCount(0);
    expect(await fakeHits(outside)).toBe(0);
    await expect(materialsOf(owner).getByRole("article")).toHaveCount(1);

    // A nonmember sees none of it: the settings are the topic-unavailable screen, and the source list and a preview answer as for a topic that does not exist.
    await consultant.goto(routes.sharingSettings(topic));
    await expect(consultant.getByRole("heading", { name: "Topic unavailable" })).toBeVisible();
    await noLeaks(consultant, [prefix, line]);
    const sources = await onlineSourcesDirect(consultant, previewed.request, topic);
    const missingSources = await onlineSourcesDirect(consultant, previewed.request, randomUUID());
    expect(sources.ok).toBe(false);
    expectUnknownTarget(sources.text);
    expect(sources).toEqual(missingSources);
    const body = (topicId: string) => ({ request: { topic_id: topicId, connection: "fake-docs", address } });
    const outsider = await replay(consultant, previewed.request, body(topic));
    expect(outsider.ok).toBe(false);
    expectUnknownTarget(outsider.text);
    expect(outsider).toEqual(await replay(consultant, previewed.request, body(randomUUID())));
    expect(await fakeHits(inside)).toBe(2);
  } finally { await close(online); }
});

test("every address outside the grants, however it differs, is refused with the same sentence before a request or a write, and so is a redirect out of them", async ({ browser }) => {
  test.setTimeout(240_000);
  const online = await open(browser, "scope-outside", [["fake-docs", docsOrigin, prefix]]);
  try {
    const { owner, topic } = online;
    const { unique, directory } = online.fixture;
    const existing = `/docs/other-${unique}.md`;
    const missing = `/docs/missing-${unique}.md`;
    const sibling = `/docs/scopedX/sibling-${unique}.md`;
    const encoded = `${docsOrigin}/docs/scoped/%2e%2e/other-${unique}.md`;
    const inside = `/docs/scoped/in-${unique}.md`;
    const hop = `/docs/scoped/hop-${unique}.md`;
    const away = `/docs/away-${unique}.md`;
    const bounce = `/docs/scoped/bounce-${unique}.md`;
    const final = `/docs/scoped/final-${unique}.md`;
    const forgeBase = `/docs/scoped/forge-${unique}.md`;
    for (const path of [existing, sibling, away, final, forgeBase]) await serve(online, path, markedCopy(unique));
    await serve(online, hop, { status: 302, location: `${docsOrigin}${away}` });
    await serve(online, bounce, { status: 302, location: `${docsOrigin}${final}` });

    // Another path of the origin (with and without a document), a sibling prefix and an encoded dot-dot all read the same refusal.
    const variants = [`${docsOrigin}${existing}`, `${docsOrigin}${missing}`, `${docsOrigin}${sibling}`, encoded];
    let template: Request | undefined;
    // The first refusal is the reference: every equivalent refusal below has its status and its whole body.
    let reference: { status: number; text: string } | undefined;
    const alike = (answer: { status: number; text: string }) => {
      const seen = { status: answer.status, text: answer.text };
      reference ??= seen;
      expect(seen).toEqual(reference);
    };
    for (const [index, address] of variants.entries()) {
      const refused = await onlinePreview(owner, { source: docsSource, address, title: `Refused ${index} ${unique}` });
      template ??= refused.request;
      expect(refused.response.ok(), `${address}: ${refused.text}`).toBe(false);
      expect(refusalCode(refused.text)).toEqual("OnlineAddressNotAllowed");
      alike({ status: refused.response.status(), text: refused.text });
      await expect(alerted(owner, addressNotAllowed)).toBeVisible();
      for (const button of ["Register online material", "Register as unconfirmed"]) await expect(owner.getByRole("button", { name: button, exact: true })).toHaveCount(0);
    }
    for (const path of [existing, missing, sibling]) expect(await fakeHits(path), path).toBe(0);

    // An unconfigured connection and a configured one with no grant of this topic are the same refusal (sent directly: the form never offers them).
    const direct = (connection: string, address: string) => replay(owner, template!, { request: { topic_id: topic, connection, address } });
    for (const forged of [await direct(`no-such-connection-${unique}`, `${docsOrigin}${inside}`), await direct("fake-public", `${publicOrigin}${inside}`)]) {
      expect(forged.ok, forged.text).toBe(false);
      expect(refusalCode(forged.text)).toEqual("OnlineAddressNotAllowed");
      alike(forged);
    }
    expect(await fakeHits(inside)).toBe(0);

    // A redirect from a granted document to a path outside the grant is refused after the first hop, the target never requested; one inside the grant is followed.
    const bounced = await onlinePreview(owner, { source: docsSource, address: `${docsOrigin}${hop}`, title: `Redirected out ${unique}` });
    expect(bounced.response.ok(), bounced.text).toBe(false);
    expect(refusalCode(bounced.text)).toEqual("OnlineAddressNotAllowed");
    await expect(alerted(owner, addressNotAllowed)).toBeVisible();
    expect(await fakeHits(hop)).toBe(1);
    expect(await fakeHits(away)).toBe(0);
    const followed = await onlinePreview(owner, { source: docsSource, address: `${docsOrigin}${bounce}`, title: `Redirected in ${unique}` });
    expect(followed.response.ok(), followed.text).toBe(true);
    expect(JSON.parse(followed.text)).toMatchObject({ outcome: "fetched", final_address: `${docsOrigin}${final}` });
    await expect(followed.preview.getByText(`Address: ${docsOrigin}${bounce}`, { exact: true })).toBeVisible();
    await expect(followed.preview.getByText(`Fetched from: ${docsOrigin}${final}`, { exact: true })).toBeVisible();
    expect(await fakeHits(final)).toBe(1);

    // A forged registration of an outside address, after a good preview, writes nothing and fetches nothing.
    const previewed = await onlinePreview(owner, { source: docsSource, address: `${docsOrigin}${forgeBase}`, title: `Forged ${unique}` });
    expect(previewed.response.ok(), previewed.text).toBe(true);
    await owner.route("**/*register_online_material*", async route => {
      const sent = route.request().postDataJSON() as { request: object };
      await route.continue({ postData: JSON.stringify({ request: { ...sent.request, address: `${docsOrigin}${existing}` } }) });
    }, { times: 1 });
    const forged = await onlineRegister(owner, "Register online material");
    expect(forged.response.ok(), forged.text).toBe(false);
    expect(refusalCode(forged.text)).toEqual("OnlineAddressNotAllowed");
    expect(await fakeHits(existing)).toBe(0);
    expect(await fakeHits(forgeBase)).toBe(1);

    // Another topic's grant does not carry over: the first topic's allowed path is refused in a topic that allowed only another prefix.
    const other = seedTopicAccounts(directory, `scope-other-${unique}`, {
      owner: "tracer_owner", title: `Other scope topic ${unique}`, purpose: "Hold a grant of its own", members: [], related: [],
    });
    expect(grantScope(other.topic, other.accountId("tracer_owner"), "fake-docs", docsOrigin, `/docs/elsewhere-${unique}/`)).toBe(granted);
    await openEvidence(owner, other.topic);
    const elsewhere = await onlinePreview(owner, { source: docsSource, address: `${docsOrigin}${forgeBase}`, title: `Not carried over ${unique}` });
    expect(elsewhere.response.ok(), elsewhere.text).toBe(false);
    expect(refusalCode(elsewhere.text)).toEqual("OnlineAddressNotAllowed");
    alike({ status: elsewhere.response.status(), text: elsewhere.text });
    await expect(alerted(owner, addressNotAllowed)).toBeVisible();
    expect(await fakeHits(forgeBase)).toBe(1);

    // Nothing was recorded anywhere: a later Topic members material is the only material of the first topic.
    await openEvidence(owner, topic);
    const fence = `Scope fence ${unique}`;
    register(directory, topic, fence);
    await expect(owner.getByRole("heading", { name: fence, exact: true })).toBeVisible(cliLive);
    await expect(materialsOf(owner).getByRole("article")).toHaveCount(1);
    await expect(owner.getByText("Channel: Online material", { exact: true })).toHaveCount(0);
  } finally { await close(online); }
});

test("a revoked scope marks the material it allowed without taking back its recorded version or its claim citation, closes it for new citations and imports, and a re-grant of the same scope reopens it while a narrower one does not", async ({ browser }) => {
  test.setTimeout(300_000);
  const online = await open(browser, "scope-revoke", [["fake-docs", docsOrigin, prefix]]);
  try {
    const { owner, topic, ownerId } = online;
    const { unique } = online.fixture;
    const keptPath = `/docs/scoped/kept-${unique}.md`;
    const outagePath = `/docs/scoped/outage-${unique}.md`;
    const deepPath = `/docs/scoped/narrow/deep-${unique}.md`;
    const keptTitle = `Kept notes ${unique}`;
    const outageTitle = `Outage notes ${unique}`;
    const deepTitle = `Deep notes ${unique}`;
    const keptAddress = `${docsOrigin}${keptPath}`;
    const copy = markedCopy(unique);
    await serve(online, keptPath, copy);
    await serve(online, outagePath, { status: 503, content_type: "text/plain; charset=utf-8", body: `Outage ${unique}` });
    await serve(online, deepPath, copy);

    // A fetched material and an unconfirmed one (the failed fetch registered as such, which can be imported again) under the grant.
    const kept = await onlinePreview(owner, { source: docsSource, address: keptAddress, title: keptTitle });
    expect(kept.response.ok(), kept.text).toBe(true);
    const keptRegistered = await onlineRegister(owner, "Register online material");
    expect(keptRegistered.response.ok(), keptRegistered.text).toBe(true);
    const keptReceipt: { material_id: string } = JSON.parse(keptRegistered.text);
    await onlineRegistered(owner, keptReceipt);
    const outage = await onlinePreview(owner, { source: docsSource, address: `${docsOrigin}${outagePath}`, title: outageTitle });
    expect(JSON.parse(outage.text)).toMatchObject({ outcome: "unconfirmed" });
    const outageRegistered = await onlineRegister(owner, "Register as unconfirmed");
    expect(outageRegistered.response.ok(), outageRegistered.text).toBe(true);
    const outageReceipt: { material_id: string } = JSON.parse(outageRegistered.text);
    const keptRecord = owner.locator(`#${recordAnchor("material", keptReceipt.material_id)}`);
    const outageRecord = owner.locator(`#${recordAnchor("material", outageReceipt.material_id)}`);
    await expect(outageRecord.getByRole("heading", { name: outageTitle, exact: true })).toBeVisible();
    // A third material lies under the sub-path a narrower grant would name.
    const deep = await onlinePreview(owner, { source: docsSource, address: `${docsOrigin}${deepPath}`, title: deepTitle });
    expect(deep.response.ok(), deep.text).toBe(true);
    const deepRegistered = await onlineRegister(owner, "Register online material");
    expect(deepRegistered.response.ok(), deepRegistered.text).toBe(true);
    const deepReceipt: { material_id: string } = JSON.parse(deepRegistered.text);
    const deepRecord = owner.locator(`#${recordAnchor("material", deepReceipt.material_id)}`);
    await expect(deepRecord.getByRole("heading", { name: deepTitle, exact: true })).toBeVisible();

    // A claim cites the fetched material (through the form, so its request can be sent again below).
    const claim = await form(owner, "Record claim");
    await claim.getByLabel("Claim body").fill(`Claim on kept notes ${unique}`);
    await claim.getByLabel("Contribution form").selectOption({ label: "Claim" });
    await claim.getByLabel("Verification state").selectOption({ label: "Verified fact" });
    await claim.getByLabel("Review result").fill("Checked against the stored copy");
    await claim.getByLabel(`${keptTitle} v1`, { exact: true }).check();
    const recorded = await commitWorkbench<ClaimAction>(owner, claim, "Record claim");
    const claimRecord = owner.locator(`#${recordAnchor("claim", recorded.result.target_id)}`);
    await expect(claimRecord.getByRole("link", { name: `${keptTitle} v1`, exact: true })).toBeVisible();
    await expect(scopeRevoked(keptRecord)).toHaveCount(0);
    await expect(importAgainButton(outageRecord)).toBeVisible();

    // The citation of the same material again, as it would be sent, is accepted while the grant stands.
    const cite = (action: ClaimAction, body: string): WorkbenchPayload<ClaimAction> => ({
      request: { ...recorded.payload.request, command_id: randomUUID(), action: { RecordClaim: { ...action.RecordClaim, body } } },
    });
    const accepted = await replay(owner, recorded.request, cite(recorded.payload.request.action, `Second claim on kept notes ${unique}`));
    expect(accepted.ok, accepted.text).toBe(true);

    // Revoked: both materials carry the mark and its explanation; the fetched one keeps its recorded version, source facts and claim citation;
    // nothing offers a new import or a new citation.
    expect(revokeScope(topic, ownerId, "fake-docs", docsOrigin, prefix)).toBe(revoked);
    await reloadWorkbench(owner);
    for (const record of [keptRecord, outageRecord, deepRecord]) {
      await expect(scopeRevoked(record)).toBeVisible();
      await expect(scopeRevokedNote(record)).toBeVisible();
      await expect(importAgainButton(record)).toHaveCount(0);
    }
    await expect(keptRecord.getByText(/^tracer_owner · Version 1 · /)).toBeVisible();
    await expect(keptRecord.getByText(`Original location: ${keptAddress}`, { exact: true })).toBeVisible();
    await expect(keptRecord.getByText(/^Stored copy SHA-256: [0-9a-f]+…$/)).toBeVisible();
    await expect(claimRecord.getByRole("link", { name: `${keptTitle} v1`, exact: true })).toBeVisible();
    await expect((await form(owner, "Record claim")).getByLabel(`${keptTitle} v1`, { exact: true })).toHaveCount(0);
    const refusedCitation = await replay(owner, recorded.request, cite(recorded.payload.request.action, `Third claim on kept notes ${unique}`));
    expect(refusedCitation.ok).toBe(false);
    expect(refusalCode(refusedCitation.text)).toEqual("EvidenceScopeRevoked");

    // A narrower grant never closes the mark, neither for the material outside it nor for the one inside it; only the identical scope does.
    expect(grantScope(topic, ownerId, "fake-docs", docsOrigin, `${prefix}narrow/`)).toBe(granted);
    await reloadWorkbench(owner);
    for (const record of [keptRecord, outageRecord, deepRecord]) await expect(scopeRevoked(record)).toBeVisible();
    expect(grantScope(topic, ownerId, "fake-docs", docsOrigin, prefix)).toBe(granted);
    await reloadWorkbench(owner);
    for (const record of [keptRecord, outageRecord, deepRecord]) await expect(scopeRevoked(record)).toHaveCount(0);
    await expect(importAgainButton(outageRecord)).toBeVisible();
    await expect(claimRecord.getByRole("link", { name: `${keptTitle} v1`, exact: true })).toBeVisible();
    const reopened = await replay(owner, recorded.request, cite(recorded.payload.request.action, `Fourth claim on kept notes ${unique}`));
    expect(reopened.ok, reopened.text).toBe(true);
  } finally { await close(online); }
});
