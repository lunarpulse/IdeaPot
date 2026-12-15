import { createHash } from "node:crypto";
import { readFileSync } from "node:fs";
import { join } from "node:path";
import { expect, test } from "@playwright/test";
import type { Browser, Locator, Page } from "@playwright/test";
import {
  accessLossLines, accessLostReason, accessRestoredLines, adoptButton, adoptUnknown, adoptedLine, adoptedReason, cliLive, containsJsonString, decisionPanel, evidenceCandidate, events,
  fakeDocument, fakeHits, fakeRemove, form, goToArea, grantScope, kinds, live, loseNextResponse, materialAction, newerVersion, newerVersionText, noLeaks, notified, onlineFailure,
  onlinePreview, onlineRegister, onlineRegistered, onlineResult, openEvidence, openMembersFixture, privateCitationRevised, probe, recordAnchor, refreshButton, refreshOnline,
  refreshSentences, register, registerMaterial, reloadWorkbench, responseText, retryAdopting, retryRefreshing, seedMembersTopic, settledTopicText, shownTopicVersion, signInMembers, withdrawHint,
  workbench, workbenchRoot,
} from "./support";
import type { AdoptAnswer, AdoptRequest, FakeDocument, MembersFixture, RefreshAnswer } from "./support";

// The fake source's checked-in documents (`e2e/fixtures/connector-web.json`); each test serves copies under its own unique path through the control API.
const documents = JSON.parse(readFileSync(join(__dirname, "fixtures", "connector-web.json"), "utf8")).documents as Record<string, FakeDocument>;
const tracerDocument = documents["/docs/tracer.md"];
if (!tracerDocument?.body?.includes("\r\n")) throw new Error("The connector fixture's /docs/tracer.md must use CRLF line endings");

const docsSource = "Fake team docs — Connection-internal document";
const docsOrigin = "http://connector-fake:8090";
const utc = "-?\\d{4,}-\\d{2}-\\d{2} \\d{2}:\\d{2}:\\d{2} UTC";
const adoptRequestKeys = ["command_id", "expected_version", "material_id", "sha256", "topic_id"];
const refreshAnswerKeys = ["cursor", "newer", "outcome", "reason", "version"];
/** The fixed reason a source that answers 5xx is described with, independent of what the page echoes. */
const unreachableReason = "The source could not be reached or reported an error";

/** The probe's notification kinds without the connection's own `resync` frames: what the stream carried about the records. */
const recordKinds = async (page: Page) => (await kinds(page)).filter(kind => kind !== "resync");

type Online = { fixture: MembersFixture; topic: string; owner: Page; observer: Page; paths: string[] };
type Registered = { id: string; record: Locator; path: string; address: string; title: string };

/** The stored text the server derives from fetched bytes: no BOM, LF line endings. */
const normalize = (body: string) => body.replace(/^\uFEFF/, "").replace(/\r\n?/g, "\n");
/** An independent oracle for the stored copy's digest: SHA-256 of the normalized text's UTF-8 bytes. */
const sha256 = (text: string) => createHash("sha256").update(Buffer.from(text, "utf8")).digest("hex");

const claimOn = (material: string, body: string) => ({
  RecordClaim: { body, form: "Claim", state: "Uncertainty", evidence: [{ material_id: material, version: 1 }], condition: null, scope: null, review_result: null },
});

/** `tracer_owner` (owner, the registrant) and `tracer_observer` (member) on the topic's evidence area; the document source is allowed for the topic. */
async function open(browser: Browser, label: string): Promise<Online> {
  const fixture = await openMembersFixture(browser, label);
  try {
    const { topic, ownerId } = seedMembersTopic(fixture, label);
    grantScope(topic, ownerId, "fake-docs", docsOrigin);
    await signInMembers(fixture.pages);
    const [owner, observer] = fixture.pages;
    for (const page of [owner, observer]) await openEvidence(page, topic);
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

/** The fixture Markdown with a unique line, so the text can be traced in every response and DOM; `etag` names its version. */
function copyOf(marker: string, etag: string): { document: FakeDocument; text: string; marker: string } {
  const line = `Refresh marker ${marker}`;
  const document: FakeDocument = { ...tracerDocument, body: `${tracerDocument.body}${line}\r\n`, etag };
  return { document, text: normalize(document.body!), marker: line };
}

/** Serves `first` at a path of its own, registers it as the owner's online material and returns its record. */
async function registerOnline(online: Online, name: string, first: FakeDocument): Promise<Registered> {
  const { owner } = online;
  const { unique } = online.fixture;
  const path = `/docs/refresh-${name}-${unique}.md`;
  const address = `${docsOrigin}${path}`;
  const title = `Refresh ${name} ${unique}`;
  online.paths.push(path);
  await fakeDocument(path, first);
  const previewed = await onlinePreview(owner, { source: docsSource, address, title });
  expect(previewed.response.ok(), previewed.text).toBe(true);
  const registered = await onlineRegister(owner, "Register online material");
  expect(registered.response.ok(), registered.text).toBe(true);
  const receipt: { material_id: string } = JSON.parse(registered.text);
  await onlineRegistered(owner, receipt);
  return { id: receipt.material_id, record: owner.locator(`#${recordAnchor("material", receipt.material_id)}`), path, address, title };
}

/** The topic version the decision panel shows (a registrant-only material never moves it), returning to the evidence area. */
async function topicVersionOf(page: Page): Promise<number> {
  await goToArea(page, "decision");
  const version = await shownTopicVersion(decisionPanel(page));
  await goToArea(page, "evidence");
  return version;
}

test("a refresh that finds a changed document records only that observation for the registrant, repeating it records nothing, and the adopted version revises only the registrant's own citing claim, though the adoption's response was lost", async ({ browser }) => {
  test.setTimeout(300_000);
  const online = await open(browser, "refresh-newer");
  try {
    const { owner, observer, topic } = online;
    const { unique, directory } = online.fixture;
    const first = copyOf(`${unique}-one`, tracerDocument.etag!);
    const second = copyOf(`${unique}-two`, `"newer-${unique}"`);
    const secondDigest = sha256(second.text);
    const { id, record, path, address, title } = await registerOnline(online, "newer", first.document);

    // The registrant's claim on the online material, and another member's unrelated Topic members material and claim.
    const claim = workbench(directory, topic, "tracer_owner", claimOn(id, `Claim on refreshed notes ${unique}`)).target_id;
    const otherTitle = `Unrelated notes ${unique}`;
    const other = registerMaterial(directory, topic, "tracer_observer", { filename: "other.md", title: otherTitle, body: `# Unrelated ${unique}`, audience: "Topic members" }).target_id;
    const otherClaim = workbench(directory, topic, "tracer_observer", claimOn(other, `Claim on unrelated notes ${unique}`)).target_id;
    await reloadWorkbench(owner);
    await reloadWorkbench(observer);
    const ownClaim = owner.locator(`#${recordAnchor("claim", claim)}`);
    const unrelatedClaim = owner.locator(`#${recordAnchor("claim", otherClaim)}`);
    await expect(ownClaim).toBeVisible();
    await expect(unrelatedClaim).toBeVisible();
    const baseline = await topicVersionOf(owner);
    const unrelatedBefore = await unrelatedClaim.innerText();
    await probe(owner);
    await probe(observer);
    await expect(refreshButton(record)).toBeVisible();
    await expect(newerVersion(record)).toHaveCount(0);

    // The document changed: the refresh finds it, once, and records nothing else.
    await fakeDocument(path, second.document);
    const hits = await fakeHits(path);
    const refreshed = await refreshOnline(record);
    expect(refreshed.response.ok(), refreshed.text).toBe(true);
    expect(refreshed.payload.request).toEqual({ topic_id: topic, command_id: expect.any(String), material_id: id, expected_version: 1 });
    const found = JSON.parse(refreshed.text) as RefreshAnswer;
    expect(Object.keys(found).sort()).toEqual(refreshAnswerKeys);
    expect(found).toMatchObject({ outcome: "newer_version", newer: true, version: 1, reason: null });
    expect(typeof found.cursor).toBe("string");
    expect(await fakeHits(path)).toBe(hits + 1);
    await expect(onlineResult(owner, "refresh")).toHaveText(refreshSentences.newer(1));

    // Both versions are shown to the registrant; the newer text is read with the opened material, as written.
    const newer = newerVersion(record);
    await expect(newer).toBeVisible(live);
    await expect(newer.getByText(new RegExp(`^Found at the source on ${utc}\\. The topic still uses version 1\\.$`))).toBeVisible();
    await expect(newer.getByText(`Version in use: ${tracerDocument.etag}`, { exact: true })).toBeVisible();
    await expect(newer.getByText(`Latest at the source: "newer-${unique}" · SHA-256 ${secondDigest.slice(0, 12)}…`, { exact: true })).toBeVisible();
    await expect(newer.locator(`[title="${secondDigest}"]`)).toHaveCount(1);
    await materialAction(record, "Open material", { title }).click();
    expect(await (await newerVersionText(record)).textContent()).toBe(second.text);
    await expect(record.locator("pre").filter({ hasText: first.marker })).toHaveCount(1);

    // The topic, the claims and the unrelated records did not move; the registrant's stream carried one material notification.
    await expect.poll(() => recordKinds(owner), cliLive).toEqual(["material"]);
    expect(await topicVersionOf(owner)).toBe(baseline);
    await expect(ownClaim.getByText(/review needed/)).toHaveCount(0);
    expect(await unrelatedClaim.innerText()).toBe(unrelatedBefore);

    // Refreshing again finds the same newer version: one more request to the source, no event.
    const again = await refreshOnline(record);
    expect(again.response.ok(), again.text).toBe(true);
    expect(JSON.parse(again.text)).toMatchObject({ outcome: "still_newer", newer: true, version: 1, cursor: null });
    await expect(onlineResult(owner, "refresh")).toHaveText(refreshSentences.stillNewer);
    expect(await fakeHits(path)).toBe(hits + 2);
    expect(await recordKinds(owner)).toEqual(["material"]);

    // The adoption commits but its response is lost: the outcome is unknown, and a live update and a Reload keep what the click sent.
    const lostAdoption = await loseNextResponse(owner, "adopt_online_material_version");
    await adoptButton(record).click();
    await expect(onlineFailure(owner, "adopt")).toHaveText(adoptUnknown);
    const lost = lostAdoption();
    const lostRequest = JSON.parse(lost.body).request as AdoptRequest;
    expect(Object.keys(lostRequest).sort()).toEqual(adoptRequestKeys);
    expect(lostRequest).toMatchObject({ topic_id: topic, material_id: id, expected_version: 1, sha256: secondDigest });
    expect(JSON.parse(lost.text)).toMatchObject({ version: 2 });
    await expect(record.getByText(/^tracer_owner · Version 2 · /)).toBeVisible(cliLive);
    await expect(newerVersion(record)).toHaveCount(0);
    await expect(onlineFailure(owner, "adopt")).toHaveText(adoptUnknown);
    await reloadWorkbench(owner);
    await expect(record.getByText(/^tracer_owner · Version 2 · /)).toBeVisible();
    await expect(onlineFailure(owner, "adopt")).toHaveText(adoptUnknown);

    // The retry is the same request, byte for byte; it confirms the one revision without asking the source again.
    const [{ response: confirmed, text: confirmedText }] = await Promise.all([
      responseText(owner, candidate => candidate.request().method() === "POST" && candidate.url().includes("adopt_online_material_version")),
      retryAdopting(owner).click(),
    ]);
    expect(confirmed.ok(), confirmedText).toBe(true);
    expect(confirmed.request().postData()).toBe(lost.body);
    expect(JSON.parse(confirmedText)).toEqual(JSON.parse(lost.text) as AdoptAnswer);
    await expect(onlineResult(owner, "adopt")).toHaveText(adoptedLine(2));
    await expect(onlineFailure(owner, "adopt")).toHaveCount(0);
    await record.getByText("Version history", { exact: true }).click();
    await expect(record.getByRole("button", { name: "Open version 2", exact: true })).toBeVisible();
    await expect(record).toContainText(`Reason: ${adoptedReason}`);
    await expect(record.getByRole("button", { name: "Open version 3", exact: true })).toHaveCount(0);
    expect(await fakeHits(path)).toBe(hits + 2);

    // Only the registrant's own citing claim needs review; the topic and the other member's claim are where they were.
    await expect(ownClaim.getByText(privateCitationRevised(1, 2), { exact: true })).toBeVisible(live);
    expect(await unrelatedClaim.innerText()).toBe(unrelatedBefore);
    expect(await topicVersionOf(owner)).toBe(baseline);

    // Positive fence: a later Topic members material reaches the other member's stream and screen; nothing of the online material did.
    const fenceTitle = `Refresh fence ${unique}`;
    register(directory, topic, fenceTitle);
    await expect.poll(() => notified(observer, topic, "material"), cliLive).toBe(1);
    await expect(observer.getByRole("heading", { name: fenceTitle, exact: true })).toBeVisible(live);
    expect(await notified(observer, topic, "material")).toBe(1);
    const secrets = [title, address, first.marker, second.marker, secondDigest, sha256(first.text), `newer-${unique}`, adoptedReason];
    for (const secret of secrets) expect(containsJsonString(await events(observer), secret), secret).toBe(false);
    await reloadWorkbench(observer);
    await noLeaks(observer, secrets);
    const observed = await settledTopicText(observer, workbenchRoot(observer));
    expect(observed).toContain(fenceTitle);
    expect(observed).toContain(otherTitle);
  } finally { await close(online); }
});

test("a refused source records one access loss with its fixed reason even when the response is lost, still-no-access and no-verdict results write nothing, and the answering source closes only that loss and returns the material as evidence", async ({ browser }) => {
  test.setTimeout(300_000);
  const online = await open(browser, "refresh-lost");
  try {
    const { owner, topic } = online;
    const { unique, directory } = online.fixture;
    const first = copyOf(`${unique}-kept`, tracerDocument.etag!);
    const { id, record, path, title } = await registerOnline(online, "lost", first.document);
    const claim = workbench(directory, topic, "tracer_owner", claimOn(id, `Claim on kept notes ${unique}`)).target_id;
    await reloadWorkbench(owner);
    await expect(owner.locator(`#${recordAnchor("claim", claim)}`)).toBeVisible();
    await expect(await evidenceCandidate(owner, title, 1)).toBeVisible();
    await probe(owner);

    // The source refuses; the refresh records the loss and its response is lost.
    await fakeDocument(path, { status: 403, content_type: "text/plain; charset=utf-8", body: "denied" });
    const hits = await fakeHits(path);
    const lostRefresh = await loseNextResponse(owner, "refresh_online_material");
    await refreshButton(record).click();
    await expect(onlineFailure(owner, "refresh")).toHaveText(refreshSentences.unknown);
    const lost = lostRefresh();
    expect(JSON.parse(lost.text)).toMatchObject({ outcome: "access_lost", newer: false, version: 1, reason: null });
    expect(await fakeHits(path)).toBe(hits + 1);
    await expect(accessLossLines(record)).toHaveCount(1, cliLive);
    await expect(accessLossLines(record)).toContainText(`: ${accessLostReason}`);
    // The loss's own notification is the fence: what follows is counted from it.
    await expect.poll(() => recordKinds(owner), cliLive).toEqual(["material"]);

    // The retry is the same request: it returns the recorded answer without asking the source again, and the one loss stays one.
    const [{ response: retried, text: retriedText }] = await Promise.all([
      responseText(owner, candidate => candidate.request().method() === "POST" && candidate.url().includes("refresh_online_material")),
      retryRefreshing(owner).click(),
    ]);
    expect(retried.ok(), retriedText).toBe(true);
    expect(retried.request().postData()).toBe(lost.body);
    expect(retriedText).toBe(lost.text);
    await expect(onlineResult(owner, "refresh")).toHaveText(refreshSentences.lost);
    await expect(accessLossLines(record)).toHaveCount(1);
    expect(await fakeHits(path)).toBe(hits + 1);
    await expect(await evidenceCandidate(owner, title, 1)).toHaveCount(0);

    // A document that is now gone, and a source that cannot answer, change nothing; each asks the source once.
    const recorded = (await recordKinds(owner)).length;
    await fakeRemove(path);
    const gone = await refreshOnline(record);
    expect(gone.response.ok(), gone.text).toBe(true);
    expect(JSON.parse(gone.text)).toMatchObject({ outcome: "still_unavailable", newer: false, cursor: null });
    await expect(onlineResult(owner, "refresh")).toHaveText(refreshSentences.stillUnavailable);
    expect(await fakeHits(path)).toBe(hits + 2);
    await fakeDocument(path, { status: 503, content_type: "text/plain; charset=utf-8", body: "busy" });
    const busy = await refreshOnline(record);
    expect(busy.response.ok(), busy.text).toBe(true);
    const noVerdict = JSON.parse(busy.text) as RefreshAnswer;
    expect(noVerdict).toMatchObject({ outcome: "unchanged", newer: false, version: 1, cursor: null });
    expect(noVerdict.reason).toBe(unreachableReason);
    await expect(onlineFailure(owner, "refresh")).toHaveText(refreshSentences.couldNot(unreachableReason));
    expect(await fakeHits(path)).toBe(hits + 3);
    await expect(accessLossLines(record)).toHaveCount(1);

    // The source answers again with the version in use: the loss closes, its line gives way to the restoration line, and the material is evidence again.
    await fakeDocument(path, first.document);
    const restored = await refreshOnline(record);
    expect(restored.response.ok(), restored.text).toBe(true);
    expect(JSON.parse(restored.text)).toMatchObject({ outcome: "access_restored", newer: false, version: 1, reason: null });
    await expect(onlineResult(owner, "refresh")).toHaveText(refreshSentences.restored);
    await expect(accessLossLines(record)).toHaveCount(0, cliLive);
    await expect(accessRestoredLines(record)).toHaveCount(1);
    await expect(accessRestoredLines(record)).toHaveText(new RegExp(`^Original location available again \\(confirmed by tracer_owner on ${utc}\\)\\.$`));
    await expect(await evidenceCandidate(owner, title, 1)).toBeVisible();
    await expect(newerVersion(record)).toHaveCount(0);
    // The restoration's notification fences the attempts above: it is the one frame after the loss, so none of them wrote anything.
    await expect.poll(async () => (await recordKinds(owner)).slice(recorded), cliLive).toEqual(["material"]);
  } finally { await close(online); }
});

test("a document removed at its source is recorded as lost with a hint only its registrant gets, only the registrant's own Withdraw withdraws it, and then nothing can refresh it and no other member sees any of it", async ({ browser }) => {
  test.setTimeout(300_000);
  const online = await open(browser, "refresh-removed");
  try {
    const { owner, observer, topic } = online;
    const { unique, directory } = online.fixture;
    const first = copyOf(`${unique}-removed`, tracerDocument.etag!);
    const { record, path, address, title } = await registerOnline(online, "removed", first.document);
    await probe(observer);
    await expect(withdrawHint(record)).toHaveCount(0);

    // The document is deleted at the source: the refresh records the loss and the registrant is told what ends it.
    await fakeRemove(path);
    const hits = await fakeHits(path);
    const refreshed = await refreshOnline(record);
    expect(refreshed.response.ok(), refreshed.text).toBe(true);
    expect(JSON.parse(refreshed.text)).toMatchObject({ outcome: "access_lost", newer: false, version: 1 });
    expect(await fakeHits(path)).toBe(hits + 1);
    await expect(onlineResult(owner, "refresh")).toHaveText(refreshSentences.lost);
    await expect(accessLossLines(record)).toHaveCount(1, cliLive);
    await expect(accessLossLines(record)).toContainText(`: ${accessLostReason}`);
    await expect(withdrawHint(record)).toBeVisible();
    await expect(record).not.toContainText("Withdrawn by");

    // Nothing withdrew it by itself; the registrant's own Withdraw does, and then the refresh is gone.
    const reason = "The document no longer exists at its source";
    const withdrawal = await form(record, "Withdraw material", { title });
    await withdrawal.getByLabel("Reason", { exact: true }).fill(reason);
    await withdrawal.getByRole("button", { name: "Withdraw material", exact: true }).click();
    await expect(record).toContainText("Withdrawn by tracer_owner on");
    await expect(refreshButton(record)).toHaveCount(0);
    await expect(withdrawHint(record)).toHaveCount(0);

    // Positive fence: a later Topic members material reaches the other member's stream and screen; nothing of the online material, its loss or its withdrawal did.
    const fenceTitle = `Removed fence ${unique}`;
    register(directory, topic, fenceTitle);
    await expect.poll(() => notified(observer, topic, "material"), cliLive).toBe(1);
    await expect(observer.getByRole("heading", { name: fenceTitle, exact: true })).toBeVisible(live);
    expect(await notified(observer, topic, "material")).toBe(1);
    const secrets = [title, address, first.marker, accessLostReason, sha256(first.text), reason];
    for (const secret of secrets) expect(containsJsonString(await events(observer), secret), secret).toBe(false);
    await reloadWorkbench(observer);
    await noLeaks(observer, secrets);
    await expect(withdrawHint(observer.locator("main"))).toHaveCount(0);
    expect(await fakeHits(path)).toBe(hits + 1);
  } finally { await close(online); }
});
