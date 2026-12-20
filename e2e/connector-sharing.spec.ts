import { randomUUID } from "node:crypto";
import { mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { expect, test } from "@playwright/test";
import type { Browser, Locator, Page } from "@playwright/test";
import {
  appliedShareFrame, ask, boundaryNoAccess, boundaryNoOnward, boundaryWarning, chooseShareRecipients, confirmMaterialShare, connectionInternalBoundary, copyConfirmation, copyConfirmationNeeded,
  confirmShareButton, escape, fakeDocument, fakeHits, fakeRemove, form, grantScope, holdShareCommit, jobCommit, noLeaks, nothingShared, onlinePreview, onlineRegister, onlineRegistered,
  openEvidence, openMaterialShare, partialPerspectiveNotice, permissionRow, privatePanel, receivedMaterialHeading, receivedShares, recordAnchor, recordTail, registerMaterial,
  reloadWorkbench, replayText, revokeScope, routes, run, sharedMaterialMetadata, sharingBoundary, sharingBoundaryLine, sharingPreview, sharingPreviewUnavailable, sharingReason, signIn, stopSharingTo,
  storedCopyNote, citesOnlineNote, submitForm, materialShareButton, workbench, captureSources,
} from "./support";
import type { FakeDocument } from "./support";

// The fake source's checked-in documents; each test serves copies under its own unique paths through the control API.
const documents = JSON.parse(readFileSync(join(__dirname, "fixtures", "connector-web.json"), "utf8")).documents as Record<string, FakeDocument>;
const tracerDocument = documents["/docs/tracer.md"];
if (!tracerDocument?.body?.includes("\r\n")) throw new Error("The connector fixture's /docs/tracer.md must use CRLF line endings");

// The allowed source (`config/connectors-e2e.json`) as the options name it, and its origin.
const docsSource = "Fake team docs — Connection-internal document";
const docsOrigin = "http://connector-fake:8090";
const prefix = "/docs/scoped/";
const granted = "connector scope grant recorded";
const revoked = "connector scope revoke recorded";
const withheldCount = "1 record whose source is not sent to the AI";

const passwords = { owner: process.env.TRACER_OWNER_PASSWORD, observer: process.env.TRACER_OBSERVER_PASSWORD, consultant: process.env.TRACER_CONSULTANT_PASSWORD };
if (!process.env.IDEAPOT_CLI || Object.values(passwords).some(value => !value)) throw new Error("Set IDEAPOT_CLI and all three TRACER account passwords");

type Handles = { registrant: string; recipient: string; bystander: string; outsider: string };
type Sharing = {
  directory: string; unique: string; topic: string; ownerId: string; handles: Handles; paths: string[]; close: () => Promise<void>;
  registrant: Page; recipient: Page; bystander: Page; outsider: Page;
};

/**
 * A topic whose registrant owns it, with `recipient` and `bystander` as members, and `outsider` an account that belongs to another topic only.
 * Every account is made for the test alone: a share leaves attention items on the accounts it reaches, which must not be the shared tracer accounts.
 */
async function open(browser: Browser, label: string, grants: [string, string?][]): Promise<Sharing> {
  const directory = mkdtempSync(join(tmpdir(), `ideapot-connector-sharing-${label}-`));
  const unique = randomUUID();
  const tag = unique.slice(0, 8);
  const handles: Handles = { registrant: `cs_registrant_${tag}`, recipient: `cs_recipient_${tag}`, bystander: `cs_bystander_${tag}`, outsider: `cs_outsider_${tag}` };
  const contexts = await Promise.all([0, 1, 2, 3].map(() => browser.newContext()));
  const paths: string[] = [];
  const close = async () => {
    await Promise.allSettled(paths.map(path => fakeRemove(path)));
    await Promise.all(contexts.map(context => context.close()));
    rmSync(directory, { recursive: true, force: true });
  };
  try {
    const key = `connector-sharing-${label}-${unique}`;
    const fixture = JSON.parse(readFileSync(join(__dirname, "fixtures", "tracer.json"), "utf8"));
    fixture.accounts = [
      { handle: handles.registrant, password_env: "TRACER_OWNER_PASSWORD" }, { handle: handles.recipient, password_env: "TRACER_OBSERVER_PASSWORD" },
      { handle: handles.bystander, password_env: "TRACER_CONSULTANT_PASSWORD" }, { handle: handles.outsider, password_env: "TRACER_OBSERVER_PASSWORD" },
    ];
    fixture.topics = [
      {
        key, owner: handles.registrant, title: `Connector sharing ${label} ${unique}`, purpose: `Give members a stored copy ${unique}`,
        members: [handles.recipient, handles.bystander], related: [{ handle: handles.registrant, reason: `Owns the copy ${unique}` }],
      },
      { key: `${key}-outside`, owner: handles.outsider, title: `Outside ${label} ${unique}`, purpose: "Give the outsider an account", members: [], related: [] },
    ];
    fixture.data_processing.approver = handles.registrant;
    fixture.data_processing.approved_topics = [key];
    const path = join(directory, `${randomUUID()}.json`);
    writeFileSync(path, JSON.stringify(fixture));
    const seeded = JSON.parse(run(["seed", "--fixture", path, "--json"]));
    const topic: string | undefined = seeded.topics.find((entry: { key: string }) => entry.key === key)?.topic_id;
    const ownerId: string | undefined = seeded.people.find((entry: { handle: string }) => entry.handle === handles.registrant)?.account_id;
    if (!topic || !ownerId) throw new Error(`Seed CLI omitted ${key}`);
    for (const [origin, pathPrefix] of grants) expect(grantScope(topic, ownerId, "fake-docs", origin, pathPrefix)).toBe(granted);
    const [registrant, recipient, bystander, outsider] = await Promise.all(contexts.map(context => context.newPage()));
    await captureSources(registrant); await signIn(registrant, handles.registrant, passwords.owner!); // the page records the frames its own listener handles (`appliedShareFrame`)
    await signIn(recipient, handles.recipient, passwords.observer!);
    await signIn(bystander, handles.bystander, passwords.consultant!);
    await signIn(outsider, handles.outsider, passwords.observer!);
    for (const page of [registrant, recipient, bystander]) await openEvidence(page, topic);
    return { directory, unique, topic, ownerId, handles, paths, close, registrant, recipient, bystander, outsider };
  } catch (error) {
    await close();
    throw error;
  }
}

/** Serves `document` at `path` and removes it when the test closes. */
async function serve(sharing: Sharing, path: string, document: FakeDocument) {
  sharing.paths.push(path);
  await fakeDocument(path, document);
}

/** The Markdown fixture with a unique line, so its stored copy can be traced. */
function markedCopy(marker: string): FakeDocument {
  return { ...tracerDocument, body: `${tracerDocument.body}Sharing marker ${marker}\r\n` };
}

/** Registers the fetched document at `address` under `title` and returns its id and record. */
async function fetched(page: Page, title: string, address: string): Promise<{ id: string; record: Locator }> {
  const previewed = await onlinePreview(page, { source: docsSource, address, title });
  expect(previewed.response.ok(), previewed.text).toBe(true);
  const registered = await onlineRegister(page, "Register online material");
  expect(registered.response.ok(), registered.text).toBe(true);
  const receipt: { material_id: string } = JSON.parse(registered.text);
  await onlineRegistered(page, receipt);
  return { id: receipt.material_id, record: page.locator(`#${recordAnchor("material", receipt.material_id)}`) };
}

/** Opens the share of `record`, chooses the recipient, confirms the copy when the preview asks for it and shares. */
async function shareCopy(sharing: Sharing, record: Locator, confirmCopy: boolean): Promise<void> {
  const { registrant, handles, topic } = sharing;
  const preview = await openMaterialShare(registrant, record);
  await chooseShareRecipients(registrant, [handles.recipient, handles.bystander], [handles.recipient]);
  if (confirmCopy) await copyConfirmation(preview).check();
  await appliedShareFrame(registrant, topic, () => confirmMaterialShare(registrant)); // its frame wakes the next preview (`PREVIEW_WAKE_KINDS` has `share`): wait for it
}

const claimOn = (material: string, body: string) => ({
  RecordClaim: { body, form: "Claim", state: "Uncertainty", evidence: [{ material_id: material, version: 1 }], condition: null, scope: null, review_result: null },
});

test("the registrant shares the stored copy of an online document with one member after seeing its source boundary and confirming the copy, and only that member reads it, with its boundary and no way to the source", async ({ browser }) => {
  test.setTimeout(240_000);
  const sharing = await open(browser, "share-copy", [[docsOrigin]]);
  try {
    const { registrant, recipient, bystander, outsider, topic, unique, handles } = sharing;
    const path = `/docs/shared/copy-${unique}.md`;
    const outagePath = `/docs/shared/outage-${unique}.md`;
    const title = `Shared notes ${unique}`;
    const outageTitle = `Outage notes ${unique}`;
    const address = `${docsOrigin}${path}`;
    const marker = `Sharing marker ${unique}`;
    await serve(sharing, path, markedCopy(unique));
    await serve(sharing, outagePath, { status: 503, content_type: "text/plain; charset=utf-8", body: `Outage ${unique}` });

    const { id, record } = await fetched(registrant, title, address);
    // A failed fetch registered as unconfirmed offers no share.
    const outage = await onlinePreview(registrant, { source: docsSource, address: `${docsOrigin}${outagePath}`, title: outageTitle });
    expect(JSON.parse(outage.text)).toMatchObject({ outcome: "unconfirmed" });
    const unconfirmed = await onlineRegister(registrant, "Register as unconfirmed");
    expect(unconfirmed.response.ok(), unconfirmed.text).toBe(true);
    const unconfirmedRecord = registrant.locator(`#${recordAnchor("material", JSON.parse(unconfirmed.text).material_id)}`);
    await expect(unconfirmedRecord.getByRole("heading", { name: outageTitle, exact: true })).toBeVisible();
    await expect(materialShareButton(unconfirmedRecord)).toHaveCount(0);
    await expect(materialShareButton(record)).toBeVisible();
    const hits = await fakeHits(path);

    // The preview states the boundary and what the recipient does not get, and Share waits for the recipient and the copy confirmation.
    const preview = await openMaterialShare(registrant, record);
    const share = confirmShareButton(preview);
    await chooseShareRecipients(registrant, [handles.recipient, handles.bystander], [handles.recipient]);
    const boundary = sharingBoundary(preview);
    await expect(boundary).toBeVisible();
    await expect(boundary.getByText(sharingBoundaryLine(title, connectionInternalBoundary), { exact: true })).toBeVisible();
    await expect(boundary.getByText(boundaryNoAccess, { exact: true })).toBeVisible();
    await expect(boundary.getByText(boundaryNoOnward, { exact: true })).toBeVisible();
    await expect(boundaryWarning(preview)).toBeVisible();
    await expect(permissionRow(sharedMaterialMetadata(preview), "Source boundary")).toHaveText(connectionInternalBoundary);
    await expect(copyConfirmation(preview)).not.toBeChecked();
    await expect(share).toHaveAttribute("aria-disabled", "true");
    await expect(sharingReason(preview)).toHaveText(copyConfirmationNeeded);
    await copyConfirmation(preview).check();
    await expect(share).not.toHaveAttribute("aria-disabled");
    // A change of the recipients ends the confirmation: the copy is confirmed for what the preview shows.
    await chooseShareRecipients(registrant, [handles.recipient, handles.bystander], [handles.recipient, handles.bystander]);
    await expect(copyConfirmation(preview)).not.toBeChecked();
    await expect(share).toHaveAttribute("aria-disabled", "true");
    await chooseShareRecipients(registrant, [handles.recipient, handles.bystander], [handles.recipient]);
    await expect(share).toHaveAttribute("aria-disabled", "true");
    await copyConfirmation(preview).check();
    await confirmMaterialShare(registrant);

    // The recipient reads the stored copy with its boundary row and note; no one else does.
    await reloadWorkbench(recipient);
    const received = receivedShares(recipient);
    await expect(receivedMaterialHeading(received, handles.registrant)).toBeVisible();
    await expect(permissionRow(sharedMaterialMetadata(received), "Source boundary")).toHaveText(connectionInternalBoundary);
    await expect(received.getByText(storedCopyNote, { exact: true })).toBeVisible();
    await expect(received).toContainText(marker);
    await expect(sharedMaterialMetadata(received)).toContainText(address);
    const hidden = [title, address, marker, id, recordTail(id)];
    await reloadWorkbench(bystander);
    await expect(receivedShares(bystander)).toContainText(nothingShared);
    await noLeaks(bystander, hidden);
    await outsider.goto(routes.evidence(topic));
    await expect(outsider.getByRole("heading", { name: "Topic unavailable" })).toBeVisible();
    await noLeaks(outsider, hidden);
    // Neither the share nor the recipient's read reached the source again.
    expect(await fakeHits(path)).toBe(hits);
  } finally { await sharing.close(); }
});

test("a shared online document and the claim that cites it never reach the AI, while the same sharing of a file material is read as before", async ({ browser }) => {
  test.setTimeout(300_000);
  const sharing = await open(browser, "ai-boundary", [[docsOrigin]]);
  try {
    const { registrant, recipient, bystander, topic, unique, handles, directory } = sharing;
    const path = `/docs/shared/ai-${unique}.md`;
    const title = `Online evidence ${unique}`;
    const fileTitle = `File evidence ${unique}`;
    const marker = `Sharing marker ${unique}-ai`;
    const connectorClaim = `Claim on the online evidence ${unique}`;
    const fileClaim = `Claim on the file evidence ${unique}`;
    await serve(sharing, path, markedCopy(`${unique}-ai`));
    const { id: connectorId, record: connectorRecord } = await fetched(registrant, title, `${docsOrigin}${path}`);
    const fileId = registerMaterial(directory, topic, handles.registrant, { filename: "file.md", title: fileTitle, body: `File body ${unique}`, audience: "Only me" }).target_id;
    const connectorClaimId = workbench(directory, topic, handles.registrant, claimOn(connectorId, connectorClaim)).target_id;
    const fileClaimId = workbench(directory, topic, handles.registrant, claimOn(fileId, fileClaim)).target_id;
    await reloadWorkbench(registrant);

    // Both materials are shared the same way, the online one after its copy confirmation.
    await shareCopy(sharing, connectorRecord, true);
    await shareCopy(sharing, registrant.locator(`#${recordAnchor("material", fileId)}`), false);

    await reloadWorkbench(recipient);
    await expect(receivedShares(recipient).getByRole("article")).toHaveCount(2);
    type Answered = { remaining: number; turns: { answer: { partial_perspective: { missing: { kind: string }[] } } }[] };
    const { session } = await ask<Answered>(recipient, `What do we know so far ${unique}?`);
    // The claim on the file material is read; only the claim on the online document is withheld, and it is named without its source.
    expect(session.turns.at(-1)!.answer.partial_perspective.missing.map(missing => missing.kind)).toEqual(["source_not_sent"]);
    const panel = privatePanel(recipient);
    const notice = partialPerspectiveNotice(panel);
    await expect(notice).toContainText(withheldCount);
    await expect(notice.getByRole("link", { name: "View withheld record 1", exact: true })).toHaveAttribute("href", new RegExp(`${escape(recordAnchor("claim", connectorClaimId))}$`));
    await expect(notice.getByRole("link", { name: "View withheld record 2", exact: true })).toHaveCount(0);
    for (const secret of [marker, connectorClaim, title]) {
      expect(JSON.stringify(session)).not.toContain(secret);
      await expect(panel).not.toContainText(secret);
    }

    // A summary of that question withholds the same record.
    const summary = await form(recipient, "Generate summary");
    await summary.getByRole("checkbox", { name: "Include Q&A 1", exact: true }).check();
    await submitForm(recipient, summary, "Generate summary", jobCommit("generate_sharing_summary"));
    const summarized = panel.getByRole("listitem").filter({ has: recipient.getByRole("heading", { name: "AI summary 1", exact: true }) });
    await expect(partialPerspectiveNotice(summarized)).toContainText(withheldCount);
    for (const secret of [marker, connectorClaim]) await expect(summarized).not.toContainText(secret);

    // The claim that cites the online document says so to the members who can read it, the registrant and the recipient, and to nobody
    // else; the claim on the file material is the control and carries no such note for anyone.
    const claimRecord = (page: Page, claimId: string) => page.locator(`#${recordAnchor("claim", claimId)}`);
    for (const page of [registrant, recipient, bystander]) await reloadWorkbench(page);
    for (const page of [registrant, recipient]) {
      await expect(claimRecord(page, connectorClaimId).getByText(citesOnlineNote, { exact: true })).toBeVisible();
      await expect(claimRecord(page, fileClaimId).getByText(citesOnlineNote, { exact: true })).toHaveCount(0);
    }
    await expect(claimRecord(bystander, connectorClaimId)).toBeVisible();
    await expect(bystander.getByText(citesOnlineNote, { exact: true })).toHaveCount(0);
  } finally { await sharing.close(); }
});

test("a revoked scope refuses a share that was previewed before it, closes the share for the material, and leaves an earlier share readable and stoppable", async ({ browser }) => {
  test.setTimeout(300_000);
  const sharing = await open(browser, "share-revoke", [[docsOrigin, prefix]]);
  try {
    const { registrant, recipient, topic, unique, handles, ownerId } = sharing;
    const sharedPath = `${prefix}before-${unique}.md`;
    const heldPath = `${prefix}previewed-${unique}.md`;
    const sharedTitle = `Shared before ${unique}`;
    const heldTitle = `Previewed only ${unique}`;
    const sharedMarker = `Sharing marker ${unique}-before`;
    const heldMarker = `Sharing marker ${unique}-held`;
    await serve(sharing, sharedPath, markedCopy(`${unique}-before`));
    await serve(sharing, heldPath, markedCopy(`${unique}-held`));
    const shared = await fetched(registrant, sharedTitle, `${docsOrigin}${sharedPath}`);
    const held = await fetched(registrant, heldTitle, `${docsOrigin}${heldPath}`);

    await shareCopy(sharing, shared.record, true);
    // The second material's share is previewed and confirmed, but its commit is held back until after the revoke.
    const preview = await openMaterialShare(registrant, held.record);
    await chooseShareRecipients(registrant, [handles.recipient, handles.bystander], [handles.recipient]);
    await copyConfirmation(preview).check();
    const commit = await holdShareCommit(registrant);

    expect(revokeScope(topic, ownerId, "fake-docs", docsOrigin, prefix)).toBe(revoked);
    // The same request the preview produced is now refused and shares nothing.
    const refused = await replayText(registrant, commit.request, commit.body);
    expect(refused.ok, refused.text).toBe(false);

    await reloadWorkbench(recipient);
    const received = receivedShares(recipient);
    await expect(receivedMaterialHeading(received, handles.registrant)).toHaveCount(1);
    await expect(received).toContainText(sharedMarker);
    await expect(permissionRow(sharedMaterialMetadata(received), "Source boundary")).toHaveText(connectionInternalBoundary);
    await expect(received.getByText(storedCopyNote, { exact: true })).toBeVisible();
    await noLeaks(recipient, [heldTitle, heldMarker, `${docsOrigin}${heldPath}`]);

    // Share is no longer offered for either material, and the earlier share can still be stopped.
    await reloadWorkbench(registrant);
    // The open preview is held by the frame across the reload; read again for the revoked material it is refused and offers no Share.
    await expect(sharingPreviewUnavailable(sharingPreview(registrant))).toBeVisible();
    await expect(confirmShareButton(sharingPreview(registrant))).toHaveCount(0);
    for (const record of [shared.record, held.record]) {
      await expect(record).toBeVisible();
      await expect(materialShareButton(record)).toHaveCount(0);
    }
    // The own-shares entry shows the first characters of the stored copy, which every copy of the fixture shares; the earlier share is the only one.
    await stopSharingTo(registrant, tracerDocument.body!.split("\r\n")[0], handles.recipient);
    await reloadWorkbench(recipient);
    await expect(received).toContainText(nothingShared);
    await noLeaks(recipient, [sharedTitle, sharedMarker, heldTitle, heldMarker]);
  } finally { await sharing.close(); }
});
