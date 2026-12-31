import { readFileSync } from "node:fs";
import { join } from "node:path";
import { expect, test } from "@playwright/test";
import type { Browser, Page } from "@playwright/test";
import {
  cliLive, commandId, containsJsonString, disclosureSummaryContaining, escape, events, fakeDocument, fakeHits, fakeRemove, form, formUnknown, grantScope, importAgain, live, noLeaks,
  notified, onlinePreview, onlineRegister, openEvidence, openMembersFixture, probe, recordAnchor, register, seedMembersTopic, signInMembers, neverOffered, refusalCode,
} from "./support";
import type { FakeDocument, MembersFixture } from "./support";

// The versioned input budget the server enforces (`config/input-budget.json`, mounted at `/config` beside `/e2e` in compose).
const budget = JSON.parse(readFileSync(join(__dirname, "..", "config", "input-budget.json"), "utf8"));
if (budget.version !== 5) throw new Error("config/input-budget.json must be version 5");
for (const [section, keys] of [["web", ["max_bytes", "max_chars", "timeout_ms", "max_redirects"]], ["connector", ["max_concurrent", "max_concurrent_per_connection", "max_concurrent_per_member", "member_fetches_per_window", "member_window_ms"]]] as const) {
  for (const key of keys) {
    const value = budget[section]?.[key];
    if (!Number.isSafeInteger(value) || value <= 0) throw new Error(`config/input-budget.json ${section}.${key} must be a positive integer`);
  }
}
const web = budget.web as { max_bytes: number; max_chars: number; timeout_ms: number; max_redirects: number };

// The fake source's checked-in documents; each test serves copies under its own unique paths through the control API.
const documents = JSON.parse(readFileSync(join(__dirname, "fixtures", "connector-web.json"), "utf8")).documents as Record<string, FakeDocument>;
const tracerDocument = documents["/docs/tracer.md"];
if (!tracerDocument?.body?.includes("\r\n")) throw new Error("The connector fixture's /docs/tracer.md must use CRLF line endings");

const docsSource = "Fake team docs — Connection-internal document";
const docsOrigin = "http://connector-fake:8090";
const publicOrigin = "http://public-web.connector-fake.test:8090";

// Exact sentences (ConnectorIssue::describe, crates/wire/src/connector.rs, crates/application/src/services/connector/admission.rs).
const notAllowed = "This address is not among the allowed online sources.";
const reasons = {
  denied: "The source denied access",
  notFound: "The source has no document at this address",
  slow: "The source asked to slow down",
  providerError: "The source could not be reached or reported an error",
  unreadable: "The source sent a response that could not be read",
};
const memberBusy = "You already have an import in progress. Wait for it to finish, then try again.";
const unknownImport = "Outcome unknown: the import may have been recorded.";
const retryImport = "Retry importing the online material";
const noStoredCopy = "No stored copy: the import is unconfirmed.";

type Online = { fixture: MembersFixture; topic: string; owner: Page; observer: Page; paths: string[] };

/** `tracer_owner` (owner) and `tracer_observer` (member) on the topic's S-02, with the team docs connection allowed for the topic (`/`). */
async function open(browser: Browser, label: string): Promise<Online> {
  const fixture = await openMembersFixture(browser, label);
  try {
    const { topic, ownerId } = seedMembersTopic(fixture, label);
    grantScope(topic, ownerId, "fake-docs", docsOrigin);
    await signInMembers(fixture.pages);
    const [owner, observer] = fixture.pages;
    for (const page of [owner, observer]) { await openEvidence(page, topic); }
    return { fixture, topic, owner, observer, paths: [] };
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

/** The Markdown fixture under a test's own path with a unique line, so its text can be traced. */
function markedCopy(unique: string): { document: FakeDocument; marker: string } {
  const marker = `Recovered marker ${unique}`;
  return { document: { ...tracerDocument, body: `${tracerDocument.body}${marker}\r\n` }, marker };
}

const materialsOf = (page: Page) => page.getByRole("region", { name: "Materials", exact: true });
/** The alert that says exactly `text` (a field's own description repeats it without the alert role). */
const alerted = (page: Page, text: string) => page.getByRole("alert").filter({ hasText: new RegExp(`^${escape(text)}$`) });

test("every failed fetch is one fixed reason with a single hit, nothing recorded or notified and no provider text anywhere, and a redirect carrying a query to a private origin is refused before its target is requested", async ({ browser }) => {
  test.setTimeout(240_000);
  const online = await open(browser, "failures-preview");
  try {
    const { owner, observer, topic } = online;
    const { unique, directory } = online.fixture;
    await probe(owner);
    await probe(observer);
    const marker = `PROVIDER-MARKER-${unique}`;
    const planted = { "x-provider-note": `${marker} header`, "www-authenticate": `Bearer ${marker}` };
    const failures = [
      { status: 401, reason: reasons.denied }, { status: 403, reason: reasons.denied },
      { status: 404, reason: reasons.notFound }, { status: 410, reason: reasons.notFound },
      { status: 429, reason: reasons.slow },
      { status: 500, reason: reasons.providerError }, { status: 503, reason: reasons.providerError },
    ];
    for (const failure of failures) {
      const path = `/docs/status-${failure.status}-${unique}.md`;
      await serve(online, path, { status: failure.status, content_type: "text/plain; charset=utf-8", body: `${marker} body ${failure.status}`, headers: planted });
      const address = `${docsOrigin}${path}`;
      const previewed = await onlinePreview(owner, { source: docsSource, address, title: `Failing ${failure.status} ${unique}` });
      expect(previewed.response.ok(), previewed.text).toBe(true);
      expect(JSON.parse(previewed.text)).toMatchObject({ outcome: "unconfirmed", address, source: "Fake team docs", reason: failure.reason });
      expect(previewed.text).not.toContain(marker);
      await expect(previewed.preview.getByText(`Could not fetch: ${failure.reason}.`, { exact: true })).toBeVisible();
      expect(await fakeHits(path), `${failure.status} was fetched once`).toBe(1);
      await noLeaks(owner, [marker]);
    }

    // Bytes that are not UTF-8 are a response that cannot be read.
    const latin1 = `/docs/latin1-${unique}.md`;
    await serve(online, latin1, { body_base64: Buffer.from("caf\u00e9", "latin1").toString("base64"), headers: planted });
    const unreadable = await onlinePreview(owner, { source: docsSource, address: `${docsOrigin}${latin1}`, title: `Latin ${unique}` });
    expect(unreadable.response.ok(), unreadable.text).toBe(true);
    expect(JSON.parse(unreadable.text)).toMatchObject({ outcome: "unconfirmed", reason: reasons.unreadable });
    await expect(unreadable.preview.getByText(`Could not fetch: ${reasons.unreadable}.`, { exact: true })).toBeVisible();
    expect(await fakeHits(latin1)).toBe(1);

    // A redirect to a private origin (its Location carries a query with a marker) is refused as a policy matter, not a failure: the
    // target is never requested and no marker reaches the answer or the page.
    const target = `/docs/private-target-${unique}.md`;
    const bounce = `/docs/bounce-${unique}.md`;
    await serve(online, target, markedCopy(unique).document);
    await serve(online, bounce, { status: 302, location: `${publicOrigin}${target}?token=${marker}`, headers: planted });
    const refused = await onlinePreview(owner, { source: docsSource, address: `${docsOrigin}${bounce}`, title: `Bounce ${unique}` });
    expect(refused.response.ok(), refused.text).toBe(false);
    expect(refusalCode(refused.text)).toEqual("OnlineAddressNotAllowed");
    expect(refused.text).not.toContain(marker);
    await expect(alerted(owner, notAllowed)).toBeVisible();
    for (const button of ["Register online material", "Register as unconfirmed"]) await expect(owner.getByRole("button", { name: button, exact: true })).toHaveCount(0);
    expect(await fakeHits(bounce)).toBe(1);
    expect(await fakeHits(target), "the private target never got a request").toBe(0);
    await noLeaks(owner, [marker, `${target}?token`]);

    // Positive fence: a later Topic members material is notified to both members; none of the failures was.
    for (const page of [owner, observer]) expect(await notified(page, topic, "material"), "no failed fetch was notified").toBe(0);
    const fenceTitle = `Failure fence ${unique}`;
    register(directory, topic, fenceTitle);
    await expect(owner.getByRole("heading", { name: fenceTitle, exact: true })).toBeVisible(cliLive);
    // Each member has a stream of its own: the fence arrives on one before the other.
    for (const page of [owner, observer]) {
      await expect.poll(() => notified(page, topic, "material"), cliLive).toBeGreaterThanOrEqual(1);
      expect(await notified(page, topic, "material")).toBe(1);
      expect(containsJsonString(await events(page), marker), "no marker in any notification").toBe(false);
    }
    await expect(materialsOf(owner).getByRole("article")).toHaveCount(1);
    await expect(owner.getByText("Channel: Online material", { exact: true })).toHaveCount(0);
  } finally { await close(online); }
});

test("an outage registered as unconfirmed survives a lost response, stays out of evidence and other members' view, is imported again with its failures changing nothing and its lost success replayed once, and then becomes version 2 evidence", async ({ browser }) => {
  test.setTimeout(300_000);
  const online = await open(browser, "failures-import");
  try {
    const { owner, observer, topic } = online;
    const { unique, directory } = online.fixture;
    await probe(owner);
    await probe(observer);
    const path = `/docs/outage-${unique}.md`;
    const address = `${docsOrigin}${path}`;
    const title = `Outage notes ${unique}`;
    const providerMarker = `Outage body ${unique}`;
    const copy = markedCopy(unique);
    await serve(online, path, { status: 503, content_type: "text/plain; charset=utf-8", body: providerMarker, headers: { "x-provider-note": providerMarker } });

    // Register as unconfirmed with the response lost: one server fetch, confirmed by pressing the same button again in the form that stayed
    // open, without another fetch or a second material.
    const previewed = await onlinePreview(owner, { source: docsSource, address, title });
    expect(JSON.parse(previewed.text)).toMatchObject({ outcome: "unconfirmed", reason: reasons.providerError });
    expect(await fakeHits(path)).toBe(1);
    let lost: { body: string | null; ok: boolean; text: string } | undefined;
    await owner.route("**/*register_online_material*", async route => {
      const response = await route.fetch();
      lost = { body: route.request().postData(), ok: response.ok(), text: await response.text() };
      await route.abort("failed");
    }, { times: 1 });
    const registerUnconfirmed = previewed.preview.getByRole("button", { name: "Register as unconfirmed", exact: true });
    await registerUnconfirmed.click();
    await expect(previewed.form.getByRole("alert")).toHaveText(formUnknown);
    expect(lost?.ok, lost?.text).toBe(true);
    const lostRegistration = JSON.parse(lost!.text) as { material_id: string; cursor: string };
    expect(await fakeHits(path)).toBe(2);
    const [receipt] = await Promise.all([
      owner.waitForResponse(candidate => candidate.request().method() === "POST" && candidate.url().includes("register_online_material")),
      registerUnconfirmed.click(),
    ]);
    expect(receipt.request().postData()).toBe(lost!.body);
    expect(await receipt.json()).toEqual(lostRegistration);
    expect(await fakeHits(path), "the retry replayed without a fetch").toBe(2);
    await expect.poll(() => notified(owner, topic, "material"), cliLive).toBe(1);

    // S-05 shows it unconfirmed with its reason to its registrant only.
    const record = owner.locator(`#${recordAnchor("material", lostRegistration.material_id)}`);
    await expect(record.getByRole("heading", { name: title, exact: true })).toBeVisible();
    const source = record.getByRole("group", { name: "Online source", exact: true });
    await expect(source.getByText(`Unconfirmed: ${reasons.providerError}`, { exact: true })).toBeVisible();
    await expect(source.getByText(neverOffered, { exact: true })).toBeVisible();
    await expect(source.getByRole("button", { name: "Import again", exact: true })).toBeVisible();
    await expect(observer.getByRole("heading", { name: title, exact: true })).toHaveCount(0);
    expect(await notified(observer, topic, "material")).toBe(0);
    await noLeaks(owner, [providerMarker]);
    await noLeaks(observer, [title, address, providerMarker]);

    // A confirmed online material is offered as claim evidence; the unconfirmed one is not.
    const goodPath = `/docs/confirmed-${unique}.md`;
    const goodTitle = `Confirmed notes ${unique}`;
    await serve(online, goodPath, markedCopy(`${unique}-good`).document);
    await onlinePreview(owner, { source: docsSource, address: `${docsOrigin}${goodPath}`, title: goodTitle });
    const registeredGood = await onlineRegister(owner, "Register online material");
    expect(registeredGood.response.ok(), registeredGood.text).toBe(true);
    await expect.poll(() => notified(owner, topic, "material"), cliLive).toBe(2);
    let claim = await form(owner, "Record claim");
    await expect(claim.getByLabel(`${goodTitle} v1`, { exact: true })).toBeVisible();
    await expect(claim.getByLabel(`${title} v1`, { exact: true })).toHaveCount(0);

    // The outage persists: Import again fetches once, says so and changes nothing (no version, no notification, no event).
    const hitsBefore = await fakeHits(path);
    const failed = await importAgain<{ topic_id: string; command_id: string; material_id: string; expected_version: number }>(record);
    expect(failed.response.ok(), failed.text).toBe(true);
    expect(Object.keys(failed.payload.request).sort()).toEqual(["command_id", "expected_version", "material_id", "topic_id"]);
    expect(failed.payload.request).toEqual({ topic_id: topic, command_id: commandId, material_id: lostRegistration.material_id, expected_version: 1 });
    expect(JSON.parse(failed.text)).toEqual({ outcome: "unconfirmed", version: null, reason: reasons.providerError, cursor: null });
    await expect(owner.getByText(`Still unconfirmed: ${reasons.providerError}. Nothing was changed.`, { exact: true })).toBeVisible();
    expect(await fakeHits(path)).toBe(hitsBefore + 1);
    await expect(record.getByText(/ · Version 1 · /)).toBeVisible();
    await expect(source.getByText(`Unconfirmed: ${reasons.providerError}`, { exact: true })).toBeVisible();
    const fenceOne = `Import fence ${unique}`;
    register(directory, topic, fenceOne);
    await expect(owner.getByRole("heading", { name: fenceOne, exact: true })).toBeVisible(cliLive);
    await expect.poll(() => notified(observer, topic, "material"), cliLive).toBe(1);
    await expect.poll(() => notified(owner, topic, "material"), { ...cliLive, message: "the failed import was not notified; only the fence was" }).toBe(3);

    // The outage ends. The import's success commits but its response is lost: the retry returns the same version 2 with no second fetch.
    await fakeDocument(path, copy.document);
    const hitsRecovered = await fakeHits(path);
    let lostImport: { body: string | null; ok: boolean; text: string } | undefined;
    await owner.route("**/*import_online_material_again*", async route => {
      const response = await route.fetch();
      lostImport = { body: route.request().postData(), ok: response.ok(), text: await response.text() };
      await route.abort("failed");
    }, { times: 1 });
    await source.getByRole("button", { name: "Import again", exact: true }).click();
    await expect(owner.getByText(unknownImport, { exact: true })).toBeVisible();
    expect(lostImport?.ok, lostImport?.text).toBe(true);
    const lostAnswer = JSON.parse(lostImport!.text) as { outcome: string; version: number; reason: string | null; cursor: string };
    expect(lostAnswer).toMatchObject({ outcome: "imported", version: 2, reason: null });
    expect(await fakeHits(path)).toBe(hitsRecovered + 1);
    const retry = owner.getByRole("button", { name: retryImport, exact: true });
    await expect(retry).toBeEnabled();
    const [replayed] = await Promise.all([
      owner.waitForResponse(candidate => candidate.request().method() === "POST" && candidate.url().includes("import_online_material_again")),
      retry.click(),
    ]);
    expect(replayed.request().postData()).toBe(lostImport!.body);
    expect(await replayed.json()).toEqual(lostAnswer);
    await expect(owner.getByText("Imported as version 2.", { exact: true })).toBeVisible();
    await expect(retry).toHaveCount(0);
    expect(await fakeHits(path), "the retry replayed without a fetch").toBe(hitsRecovered + 1);

    // Exactly one `material` notification for the revision: it sits between the two fences.
    const fenceTwo = `Import fence 2 ${unique}`;
    register(directory, topic, fenceTwo);
    await expect(owner.getByRole("heading", { name: fenceTwo, exact: true })).toBeVisible(cliLive);
    await expect.poll(() => notified(owner, topic, "material"), cliLive).toBe(5);
    await expect.poll(() => notified(observer, topic, "material"), cliLive).toBe(2);

    // Version 2 is confirmed evidence with its own marker; version 1 keeps its reason and has no stored copy.
    await expect(record.getByText(/ · Version 2 · /)).toBeVisible(live);
    await expect(source.getByText(/^Unconfirmed: /)).toHaveCount(0);
    await expect(source.getByText("Version kind: ETag", { exact: true })).toBeVisible();
    await expect(source.getByRole("button", { name: "Import again", exact: true })).toHaveCount(0);
    await expect(record.getByText(`Original version: ${tracerDocument.etag}`, { exact: true })).toBeVisible();
    await disclosureSummaryContaining(record, "Version history").click();
    await expect(record.getByText(`Unconfirmed: ${reasons.providerError}`, { exact: true })).toBeVisible();
    await record.getByRole("button", { name: "Open version 1", exact: true }).click();
    await expect(record.getByText(noStoredCopy, { exact: true })).toBeVisible();
    await record.getByRole("button", { name: "Open version 2", exact: true }).click();
    await expect(record.locator("pre").filter({ hasText: copy.marker })).toHaveCount(1);
    claim = await form(owner, "Record claim");
    await expect(claim.getByLabel(`${title} v2`, { exact: true })).toBeVisible();
    await expect(claim.getByLabel(`${title} v1`, { exact: true })).toHaveCount(0);
    await noLeaks(owner, [providerMarker]);
  } finally { await close(online); }
});

test("a member's second import while their first is still fetching is refused at once without touching its target, and succeeds once the first completes", async ({ browser }) => {
  test.setTimeout(240_000);
  const online = await open(browser, "failures-busy");
  try {
    const { owner, topic } = online;
    const { unique } = online.fixture;
    // The same member in a second tab; both tabs are `tracer_owner`.
    const second = await owner.context().newPage();
    await openEvidence(second, topic);
    const slowPath = `/docs/slow-busy-${unique}.md`;
    const otherPath = `/docs/second-busy-${unique}.md`;
    // Two thirds of the fetch budget: slow enough to overlap the second tab, fast enough to complete.
    await serve(online, slowPath, { ...tracerDocument, delay_ms: Math.floor((web.timeout_ms * 2) / 3) });
    await serve(online, otherPath, markedCopy(unique).document);

    // Prepare the second tab's form first, so only the press is left to do while the first fetch runs.
    const registration = await form(second, "Register material");
    await registration.getByRole("radio", { name: "Online material", exact: true }).check();
    await registration.getByRole("combobox", { name: "Online source", exact: true }).selectOption({ label: docsSource });
    await registration.getByRole("textbox", { name: "Address", exact: true }).fill(`${docsOrigin}${otherPath}`);

    const first = onlinePreview(owner, { source: docsSource, address: `${docsOrigin}${slowPath}`, title: `Slow ${unique}` });
    await expect.poll(() => fakeHits(slowPath), { timeout: 15_000 }).toBe(1);
    const [refusal] = await Promise.all([
      second.waitForResponse(candidate => candidate.request().method() === "POST" && candidate.url().includes("preview_online_material")),
      registration.getByRole("button", { name: "Preview online material", exact: true }).click(),
    ]);
    expect(refusal.ok(), await refusal.text()).toBe(false);
    expect(refusalCode(await refusal.text())).toEqual("ImportInProgress");
    await expect(alerted(second, memberBusy)).toBeVisible();
    expect(await fakeHits(otherPath), "the refused request never reached its target").toBe(0);

    // The first preview completes; the same press now fetches.
    const done = await first;
    expect(done.response.ok(), done.text).toBe(true);
    expect(JSON.parse(done.text)).toMatchObject({ outcome: "fetched" });
    const [answer] = await Promise.all([
      second.waitForResponse(candidate => candidate.request().method() === "POST" && candidate.url().includes("preview_online_material")),
      registration.getByRole("button", { name: "Preview online material", exact: true }).click(),
    ]);
    expect(answer.ok(), await answer.text()).toBe(true);
    expect(await fakeHits(otherPath)).toBe(1);
    expect(await fakeHits(slowPath)).toBe(1);
  } finally { await close(online); }
});
