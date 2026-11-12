import { createHash } from "node:crypto";
import { readFileSync } from "node:fs";
import { expect, test } from "@playwright/test";
import type { Locator, Page } from "@playwright/test";
import {
  artifactsRead, cliLive, commandId, conceptMaterialChoice, correctMeaning, createConcept, disclosures, endKey, events, expectTopicVersionOf, form, generatePrd, handoffExport, handoffForm,
  handoffPanel, handoffPreview, handoffRead, handoffRecords, live, loseNextResponse, noLeaks, officializedWithPremise, openArtifacts, openConcepts, openHandoff,
  openMembersFixture, probe, recordLink, recordRelation, register, reloadConcepts, routes, run, seedMembersTopic, signInMembers, targetCandidate, utcDay, utcMidnight, workbench,
} from "./support";

const handles = ["tracer_owner", "tracer_observer", "tracer_consultant"] as const;
const [OWNER, OBSERVER] = handles;
const passwords = [process.env.TRACER_OWNER_PASSWORD, process.env.TRACER_OBSERVER_PASSWORD, process.env.TRACER_CONSULTANT_PASSWORD];
if (!process.env.IDEAPOT_CLI || passwords.some(value => !value)) throw new Error("Set IDEAPOT_CLI and all three TRACER account passwords");

// The handoff wire shapes (crates/wire/src/delivery.rs).
type Meaning = { meaning: number; version: number };
type Item =
  | { kind: "official_record"; official_version: number }
  | { kind: "artifact_draft"; artifact_kind: string; version: number }
  | { kind: "concept"; concept: number; meanings: Meaning[] }
  | { kind: "relation"; relation: number; version: number };
type Candidate = { item: Item; title: string; lineage: string; note: string | null };
type DeliveryRecord = { delivery: number; confirmed_by: string; delivered_on_micros: number };
type ExportRecord = {
  export: number; context_version: number; item_count: number; exported_by: string; exported_at_micros: number; target: string; purpose: string; items: string[];
  bundle_sha256: string; delivery: DeliveryRecord | null;
};
type Candidates = { schema_version: number; topic_version: number; read_at_micros: number; items: Candidate[]; records: ExportRecord[]; records_total: number };
type Selection = { item: Item; confirmed: boolean };
type PreviewRequest = { topic_id: string; target: string; purpose: string; items: Selection[] };
type ExportRequest = PreviewRequest & { command_id: string; bundle_sha256: string };
type DeliveryRequest = { topic_id: string; command_id: string; export: number; delivered_on_micros: number; acknowledged: boolean };
type Preview = {
  schema_version: number; topic_version: number; read_at_micros: number; included: { title: string }[]; excluded: { title: string; reason: string }[];
  bundle_json: string | null; bundle_sha256: string | null; exportable: boolean;
};
type Receipt = { export: number; bundle_sha256: string; bundle_json: string | null; cursor: string };
type ArtifactsRead = { drafts: { version: number }[] };

// Exact strings (crates/web/src/artifacts/handoff/{export,records}.rs; the plan's fixed UI wording).
const exportNotice = "Exporting records the target, purpose, items and SHA-256 of this bundle for every topic member to see. IdeaPot never sends it anywhere; you give it to the recipient yourself.";
const confirmAndPreview = "Confirm every chosen item and preview again before exporting.";
const notDelivered = "Exported is not delivered. After you give this file to the recipient, record the delivery below.";
const bundleChanged = "Not exported: the bundle changed since your preview. Preview again before exporting.";
const notAllIncluded = "Not exported: some chosen items can no longer be included. Preview again to see why.";
const exportUnknown = "The export may or may not have been recorded.";
const deliveryUnknown = "The delivery may or may not have been recorded.";
const recordsHeading = "Exports and deliveries";
const noExports = "No bundle has been exported yet.";
const recordsBoundary = "A delivered bundle grants no permission to write to or execute anything in this product, and delivered copies cannot be recalled.";
const notRecorded = "Not recorded as delivered.";
const deliveryHelp = "IdeaPot records only what you state. It does not send, track or confirm delivery itself.";
const enterDate = "Enter the delivery date.";
const inFuture = "The delivery date cannot be later than today.";
const beforeExport = "The delivery date cannot be earlier than the day of the export.";
const confirmFile = "Confirm that you gave exactly this file to the recipient.";
const staleBanner = "The topic changed after this preview. Preview again before relying on it.";
const reachedResult = "Meaning corrected. Linked decision context changed.";
const exportedLine = (n: number, sha: string) => `Exported as export ${n}. Bundle SHA-256: ${sha}`;
const recordedLine = (n: number) => `Recorded as export ${n} earlier. The topic has changed since, so the bundle is not shown again. Preview again to export the current version.`;
const alreadyDelivered = "This export is already recorded as delivered.";
const loadFailed = "The handoff could not be loaded.";
const deliveredLine = (date: string, by: string, d: number) => `Delivered on ${date} (recorded by ${by} as delivery ${d}).`;
const deliveryForm = (n: number) => `Record the delivery of export ${n}`;
const acknowledgement = (sha: string) => `I gave exactly this exported file (SHA-256 ${sha.slice(0, 12)}…) to the recipient named in its target.`;
// Strings that exist on the screen only once an export answer was shown.
const exportedTraces = ["Exported as export", notDelivered, "Download JSON", "Copy JSON"];

const exportButton = (page: Page) => handoffPanel(page).locator("button#handoff-export-button");
const exportError = (page: Page) => handoffPanel(page).locator("p#handoff-export-error");
const exportResult = (page: Page) => handoffPanel(page).locator("section#handoff-export-result");
const exportSummary = (page: Page) => handoffPanel(page).locator("p#handoff-export-summary");
const exportJson = (page: Page) => handoffPanel(page).locator("pre#handoff-export-json");
const bundleJson = (page: Page) => handoffPanel(page).locator("pre#handoff-bundle-json");
const exportRecovery = (page: Page) => handoffPanel(page).locator("div#handoff-export-recovery");
const deliveryRecovery = (page: Page) => handoffPanel(page).locator("div#handoff-delivery-recovery");
const record = (page: Page, n: number) => handoffRecords(page).locator(`ol#handoff-records-list > li#handoff-record-${n}`);
const recordPart = (page: Page, n: number, part: "title" | "target" | "purpose" | "items" | "sha256" | "status") => record(page, n).locator(`#handoff-record-${n}-${part}`);
const selectBox = (page: Page, suffix: string) => handoffPanel(page).locator(`input#handoff-select-${suffix}`);
const confirmBox = (page: Page, suffix: string) => handoffPanel(page).locator(`input#handoff-confirm-${suffix}`);
const unavailable = (page: Page) => page.getByRole("alert").filter({ hasText: /^Topic unavailable$/ });

const sha256 = (text: string | Buffer) => createHash("sha256").update(text).digest("hex");
/** Every recorded export time is a minute label; rows compare apart from it. */
const withoutTimes = (text: string) => text.replace(/\d{4}-\d{2}-\d{2} \d{2}:\d{2} UTC/g, "<time> UTC");
const titlePattern = (n: number, version: number, count: number, by: string) =>
  new RegExp(`^Export ${n} — Topic v${version} — ${count} items — exported by ${by} at \\d{4}-\\d{2}-\\d{2} \\d{2}:\\d{2} UTC$`);

/** The `delivery` notifications of `topic` the page's independent stream recorded. */
async function deliveries(page: Page, topic: string): Promise<number> {
  return (await events(page)).filter(entry => entry.notification.kind === "delivery" && entry.notification.topic_id === topic).length;
}

/** The notifications of `kind` and `topic` the page's independent stream recorded. */
async function changes(page: Page, topic: string, kind: string): Promise<number> {
  return (await events(page)).filter(entry => entry.notification.kind === kind && entry.notification.topic_id === topic).length;
}

type Choice = { target?: string; purpose?: string; select?: string[]; unselect?: string[]; confirm?: string[] };

/** Opens the closed handoff form and changes what `choice` names, without previewing. */
async function choose(page: Page, choice: Choice) {
  const handoff = await form(handoffPanel(page), handoffForm);
  if (choice.target !== undefined) await handoff.getByRole("textbox", { name: "External target", exact: true }).fill(choice.target);
  if (choice.purpose !== undefined) await handoff.getByRole("textbox", { name: "Purpose", exact: true }).fill(choice.purpose);
  for (const suffix of choice.unselect ?? []) await selectBox(page, suffix).uncheck();
  for (const suffix of choice.select ?? []) await selectBox(page, suffix).check();
  for (const suffix of choice.confirm ?? []) await confirmBox(page, suffix).check();
}

/** A successful preview whose shown bytes are exactly the answer's JSON with the SHA-256 this test computes over them. */
async function previewed(page: Page): Promise<{ value: Preview; request: PreviewRequest }> {
  const sent = await handoffPreview<PreviewRequest>(page);
  expect(sent.response.ok(), sent.text).toBe(true);
  const value = JSON.parse(sent.text) as Preview;
  await expect(handoffPanel(page).locator("section#handoff-result")).toBeVisible();
  if (value.bundle_json !== null) {
    expect(await bundleJson(page).textContent()).toBe(value.bundle_json);
    expect(value.bundle_sha256).toBe(sha256(value.bundle_json));
  }
  return { value, request: sent.payload.request };
}

/** Fills the closed delivery form of export `n` and presses "Record delivery"; returns the form. */
async function stateDelivery(page: Page, n: number, date: string, acknowledged: boolean): Promise<Locator> {
  const target = await form(handoffRecords(page), deliveryForm(n));
  await target.locator(`input#handoff-delivery-${n}-date`).fill(date);
  const ack = target.locator(`input#handoff-delivery-${n}-ack`);
  if (acknowledged) await ack.check();
  else await ack.uncheck();
  await target.getByRole("button", { name: "Record delivery", exact: true }).click();
  return target;
}

/**
 * Presses "Copy JSON" and requires that the clipboard holds exactly `json`. The Clipboard API exists only in a secure context: there the
 * test grants clipboard access and reads it back; on a plain-HTTP origin the screen says the copy failed and selects exactly the JSON.
 */
async function copiedExactly(page: Page, json: string) {
  const secure = await page.evaluate(() => window.isSecureContext && "clipboard" in navigator);
  if (secure) await page.context().grantPermissions(["clipboard-read", "clipboard-write"], { origin: new URL(page.url()).origin });
  await handoffPanel(page).getByRole("button", { name: "Copy JSON", exact: true }).click();
  const status = handoffPanel(page).locator("p#handoff-copy-status");
  if (secure) {
    await expect(status).toHaveText("Copied.");
    expect(await page.evaluate(() => navigator.clipboard.readText())).toBe(json);
  } else {
    await expect(status).toHaveText("Copy failed. The JSON is selected; copy it with your keyboard.");
    expect(await page.evaluate(() => window.getSelection()?.toString() ?? "")).toBe(json);
  }
  await expect(status).toHaveAttribute("role", "status");
}

/**
 * Before the page loads, keeps every `EventSource` the app opens in `window.liveSources`, so a test can deliver the frame a reconnect starts
 * with. (The server side of the reconnect, `Last-Event-ID` -> first frame `access_recheck`, is proven by `live-updates.spec.ts`.)
 */
async function captureSources(page: Page) {
  await page.addInitScript(() => {
    const Native = window.EventSource;
    const sources: EventSource[] = [];
    Reflect.set(window, "liveSources", sources);
    function Captured(this: unknown, url: string | URL, init?: EventSourceInit) {
      const source = new Native(url, init);
      const types: string[] = [];
      Reflect.set(window, "listenerTypes", types);
      const add = source.addEventListener.bind(source) as (type: string, listener: EventListener) => void;
      source.addEventListener = ((type: string, listener: EventListener) => { types.push(type); const wrapped: EventListener = event => { Reflect.set(window, "handled", ((Reflect.get(window, "handled") as number) ?? 0) + 1); listener(event); }; add(type, wrapped); }) as typeof source.addEventListener;
      sources.push(source);
      return source;
    }
    Captured.prototype = Native.prototype;
    Object.assign(Captured, { CONNECTING: Native.CONNECTING, OPEN: Native.OPEN, CLOSED: Native.CLOSED });
    Reflect.set(window, "EventSource", Captured);
  });
}

/**
 * The live connection's reconnect starts with an `access_recheck` frame, which resets the app's protected state.
 * Delivers a frame the app cannot parse (the same reset) to every captured connection, then waits for the app's own connection to be back.
 */
async function reconnect(page: Page) {
  const delivered = await page.evaluate(() => {
    const sources = Reflect.get(window, "liveSources") as EventSource[];
    for (const source of sources) source.dispatchEvent(new MessageEvent("change", { data: "access recheck" }));
    return sources.length;
  });
  expect(delivered).toBeGreaterThan(0);
}

/** Before the page loads, replaces `navigator.clipboard` with one whose `writeText` succeeds and keeps the text in `window.copiedJson`. */
async function stubClipboard(page: Page) {
  await page.addInitScript(() => {
    let copied = "";
    Object.defineProperty(navigator, "clipboard", {
      configurable: true,
      value: { writeText: async (text: string) => { copied = text; Reflect.set(window, "copiedJson", text); }, readText: async () => copied },
    });
  });
}

test("a member exports the previewed official record, PRD draft, two concepts and relation: the downloaded, copied and shown bytes and SHA-256 are the preview's, one export is recorded without moving the topic and shown live to the other member, and a lost export and a lost delivery statement each survive a reconnect's access recheck and are confirmed by the byte-identical retry with one record", async ({ browser }) => {
  test.setTimeout(600_000);
  const { fixture, claims } = await officializedWithPremise(browser, "handoff-delivery");
  try {
    const [owner, observer] = fixture.pages;
    const { topic, directory, unique } = fixture;
    const tag = unique.slice(0, 8);

    // A PRD draft of official version 1, two concepts (the first citing the public pilot log) and a relation between them.
    await openArtifacts<ArtifactsRead>(owner, topic);
    const drafted = artifactsRead<ArtifactsRead>(owner, value => value.drafts.length === 1);
    const generated = await generatePrd(owner);
    expect(generated.response.ok(), await generated.response.text()).toBe(true);
    await drafted;
    await openConcepts(owner, topic);
    await createConcept(owner, { term: `Pilot ${tag}`, text: `A pilot is a bounded trial with every team ${tag}`, sources: [conceptMaterialChoice(claims.text.material)] });
    await createConcept(owner, { term: `Team ${tag}`, text: `A team is the people who share one folder ${tag}` });
    await reloadConcepts(owner);
    await recordRelation(owner, { from: endKey(1, 1, 1), relationType: "depends_on", to: endKey(2, 2, 1), condition: `Only while the pilot folder is shared ${tag}` });

    // Both members open the handoff screen: nothing is exported yet, for either of them.
    await captureSources(owner);
    const first = await openHandoff<Candidates>(owner, topic);
    const observerFirst = await openHandoff<Candidates>(observer, topic);
    expect([first.value.records, first.value.records_total]).toEqual([[], 0]);
    expect([observerFirst.value.records, observerFirst.value.records_total]).toEqual([[], 0]);
    for (const page of [owner, observer]) {
      await expect(handoffRecords(page).getByRole("heading", { name: recordsHeading, exact: true })).toBeVisible();
      await expect(handoffRecords(page).locator("p#handoff-records-boundary")).toHaveText(recordsBoundary);
      await expect(handoffRecords(page).locator("p#handoff-records-empty")).toHaveText(noExports);
    }
    // The observer's independent stream sees every recorded change from here on.
    await probe(observer);

    // All five chosen and confirmed: the preview is exportable.
    const all = ["official-1", "prd-1", "concept-1", "concept-2", "relation-1"];
    const target = `Implementation agent ${tag}`;
    const purpose = `Plan the pilot rollout ${tag}`;
    await expect(handoffPanel(owner).locator("div#handoff-export")).toHaveCount(0);
    await choose(owner, { target, purpose, select: all, confirm: all });
    const { value: preview, request: previewRequest } = await previewed(owner);
    expect(preview).toMatchObject({ exportable: true, excluded: [] });
    expect(preview.included).toHaveLength(5);
    const json = preview.bundle_json!;
    const sha = sha256(json);
    expect(preview.bundle_sha256).toBe(sha);
    expect(preview.topic_version).toBe(first.value.topic_version);
    await expect(handoffPanel(owner).locator("p#handoff-export-notice")).toHaveText(exportNotice);
    await expect(exportButton(owner)).toHaveText("Export bundle");
    await expect(exportButton(owner)).toBeEnabled();
    await expect(exportButton(owner)).toHaveAccessibleDescription(exportNotice);
    await expect(handoffPanel(owner).locator("p#handoff-export-guidance")).toHaveCount(0);

    // The export commits but its response is lost: the outcome is unknown, outside every form, and no new export can start.
    const lostExport = await loseNextResponse(owner, "export_handoff");
    await exportButton(owner).click();
    await expect(handoffPanel(owner).locator("p#handoff-export-recovery-unknown")).toHaveText(exportUnknown);
    await expect(handoffPanel(owner).locator("p#handoff-export-recovery-unknown")).toHaveAttribute("role", "alert");
    await expect(exportButton(owner)).toBeDisabled();
    await expect(exportResult(owner)).toHaveCount(0);
    const dropped = lostExport();
    const sentExport = JSON.parse(dropped.body) as { request: ExportRequest };
    expect(Object.keys(sentExport.request).sort()).toEqual(["bundle_sha256", "command_id", "items", "purpose", "target", "topic_id"]);
    expect(sentExport.request).toEqual({ ...previewRequest, command_id: commandId, bundle_sha256: sha });
    const lostReceipt = JSON.parse(dropped.text) as Receipt;
    expect(lostReceipt).toMatchObject({ export: 1, bundle_sha256: sha, bundle_json: json });

    // The recorded export reaches the other member live, without a reload, as not delivered.
    await expect(recordPart(observer, 1, "status")).toHaveText(notRecorded, live);
    await expect.poll(() => deliveries(observer, topic), live).toBe(1);

    // The live connection's reset frame (what a reconnect starts with) reaches the app: whether or not the screen remounts, the unknown export
    // stays recoverable with its exact request.
    await expect(handoffPanel(owner).locator("section#handoff-result")).toBeVisible();
    await reconnect(owner);
    await expect(handoffPanel(owner).locator("p#handoff-export-recovery-unknown")).toHaveText(exportUnknown);
    await expect(handoffRecords(owner).getByRole("heading", { name: recordsHeading, exact: true })).toBeVisible();

    // Retry export sends exactly the retained request and gets the same export and bytes back: still one export.
    const refreshed = handoffRead<Candidates>(owner, value => value.records_total === 1);
    const [retried] = await Promise.all([
      owner.waitForResponse(candidate => candidate.request().method() === "POST" && candidate.url().includes("export_handoff")),
      handoffPanel(owner).getByRole("button", { name: "Retry export", exact: true }).click(),
    ]);
    expect(retried.request().postData()).toBe(dropped.body);
    expect(retried.ok(), await retried.text()).toBe(true);
    const receipt = (await retried.json()) as Receipt;
    expect([receipt.export, receipt.bundle_sha256, receipt.bundle_json]).toEqual([lostReceipt.export, lostReceipt.bundle_sha256, lostReceipt.bundle_json]);
    await expect(exportRecovery(owner)).toHaveCount(0);
    await expect(exportResult(owner).getByRole("heading", { name: "Exported", exact: true })).toBeVisible();
    await expect(exportSummary(owner)).toHaveText(exportedLine(1, sha));
    await expect(exportSummary(owner)).toHaveAttribute("role", "status");
    await expect(handoffPanel(owner).locator("p#handoff-not-delivered")).toHaveText(notDelivered);
    // The exported bytes are the previewed bytes; the preview keeps its own copy.
    expect(await exportJson(owner).textContent()).toBe(json);
    expect(await bundleJson(owner).textContent()).toBe(json);

    // Exporting never moves the topic: the records are read on the same topic version for both members.
    const after = (await refreshed).value;
    expect(after.topic_version).toBe(first.value.topic_version);
    await expectTopicVersionOf(handoffPanel(observer), handoffPanel(owner));
    expect(after.records).toEqual([{
      export: 1, context_version: preview.topic_version, item_count: 5, exported_by: OWNER, exported_at_micros: after.records[0].exported_at_micros, target, purpose,
      items: ["Official record v1", "PRD draft v1", "Concept 1 (1 meanings)", "Concept 2 (1 meanings)", "Relation 1 v1"], bundle_sha256: sha, delivery: null,
    }]);

    // Download JSON saves exactly the bytes under the export's name; Copy JSON copies exactly them. Neither is recorded.
    const [download] = await Promise.all([owner.waitForEvent("download"), handoffPanel(owner).getByRole("button", { name: "Download JSON", exact: true }).click()]);
    expect(download.suggestedFilename()).toBe("ideapot-handoff-export-1.json");
    const downloaded = await download.path();
    expect(downloaded).toBeTruthy();
    const bytes = readFileSync(downloaded);
    expect(bytes.toString("utf8")).toBe(json);
    expect(sha256(bytes)).toBe(sha);
    await copiedExactly(owner, json);

    // Both members read the same row, live, with nothing delivered yet.
    for (const page of [owner, observer]) {
      await expect(recordPart(page, 1, "title")).toHaveText(titlePattern(1, preview.topic_version, 5, OWNER));
      await expect(recordPart(page, 1, "target")).toHaveText(`Target: ${target}`);
      await expect(recordPart(page, 1, "purpose")).toHaveText(`Purpose: ${purpose}`);
      await expect(recordPart(page, 1, "items")).toHaveText("Items: Official record v1, PRD draft v1, Concept 1 (1 meanings), Concept 2 (1 meanings), Relation 1 v1");
      await expect(recordPart(page, 1, "sha256")).toHaveText(`SHA-256: ${sha}`);
      await expect(recordPart(page, 1, "status")).toHaveText(notRecorded);
    }
    expect(await deliveries(observer, topic)).toBe(1);

    // The delivery statement commits but its response is lost; Retry recording the delivery sends exactly the retained request.
    const today = utcDay(0);
    const statement = await form(handoffRecords(owner), deliveryForm(1));
    await expect(statement.locator("input#handoff-delivery-1-ack")).toHaveAccessibleName(acknowledgement(sha));
    await expect(statement.locator("p#handoff-delivery-1-help")).toHaveText(deliveryHelp);
    const lostDelivery = await loseNextResponse(owner, "confirm_handoff_delivery");
    await stateDelivery(owner, 1, today, true);
    await expect(handoffPanel(owner).locator("p#handoff-delivery-recovery-unknown")).toHaveText(deliveryUnknown);
    await expect(handoffPanel(owner).locator("p#handoff-delivery-recovery-unknown")).toHaveAttribute("role", "alert");
    const droppedDelivery = lostDelivery();
    const sentDelivery = JSON.parse(droppedDelivery.body) as { request: DeliveryRequest };
    expect(Object.keys(sentDelivery.request).sort()).toEqual(["acknowledged", "command_id", "delivered_on_micros", "export", "topic_id"]);
    expect(sentDelivery.request).toEqual({ topic_id: topic, command_id: commandId, export: 1, delivered_on_micros: utcMidnight(today), acknowledged: true });
    expect(JSON.parse(droppedDelivery.text)).toMatchObject({ delivery: 1 });
    // The other member already reads the statement live, and so does this screen from its own notification: the delivery notification
    // never replaces the exported bytes, and "Exported is not delivered" goes once the statement is recorded.
    await expect(recordPart(observer, 1, "status")).toHaveText(deliveredLine(today, OWNER, 1), live);
    await expect(recordPart(owner, 1, "status")).toHaveText(deliveredLine(today, OWNER, 1), live);
    expect(await exportJson(owner).textContent()).toBe(json);
    await expect(handoffPanel(owner).locator("p#handoff-not-delivered")).toHaveCount(0);
    await expect(handoffPanel(owner).locator("p#handoff-delivery-recovery-unknown")).toHaveText(deliveryUnknown);
    // Another reset frame: the unknown statement stays recoverable with its exact request.
    await reconnect(owner);
    await expect(handoffPanel(owner).locator("p#handoff-delivery-recovery-unknown")).toHaveText(deliveryUnknown);
    await expect(recordPart(owner, 1, "status")).toHaveText(deliveredLine(today, OWNER, 1));
    const confirmed = handoffRead<Candidates>(owner, value => value.records.length === 1 && value.records[0].delivery !== null);
    const [retriedDelivery] = await Promise.all([
      owner.waitForResponse(candidate => candidate.request().method() === "POST" && candidate.url().includes("confirm_handoff_delivery")),
      deliveryRecovery(owner).getByRole("button", { name: "Retry recording the delivery", exact: true }).click(),
    ]);
    expect(retriedDelivery.request().postData()).toBe(droppedDelivery.body);
    expect(retriedDelivery.ok(), await retriedDelivery.text()).toBe(true);
    expect(await retriedDelivery.json()).toMatchObject({ delivery: 1 });
    await expect(deliveryRecovery(owner)).toHaveCount(0);
    const delivered = (await confirmed).value;
    expect(delivered.records_total).toBe(1);
    expect(delivered.records[0].delivery).toEqual({ delivery: 1, confirmed_by: OWNER, delivered_on_micros: utcMidnight(today) });
    expect(delivered.topic_version).toBe(first.value.topic_version);

    // Both members' rows are identical and in the fixed wording; a delivered export offers no further statement.
    for (const page of [owner, observer]) {
      await expect(recordPart(page, 1, "status")).toHaveText(deliveredLine(today, OWNER, 1));
      await expect(disclosures(record(page, 1))).toHaveCount(0);
    }
    const rows = await Promise.all([owner, observer].map(page => record(page, 1).innerText()));
    expect(withoutTimes(rows[0])).toBe(withoutTimes(rows[1]));
    expect(withoutTimes(rows[0])).toContain("exported by tracer_owner at <time> UTC");

    // Fence: a later change reaches the stream, and only one export and one delivery statement were ever recorded.
    register(directory, topic, `Delivery fence ${tag}`);
    await expect.poll(() => changes(observer, topic, "material"), cliLive).toBe(1);
    expect(await deliveries(observer, topic)).toBe(2);
  } finally {
    await fixture.close();
  }
});

test("an export is refused without a record when an item is unconfirmed, when another member's meaning correction changed the bundle after the preview and when a withdrawn source leaves an item out, a delivery date in the future is refused in the browser without a request, and a source withdrawn after an export replaces the shown bytes with the record's number while the record stays", async ({ browser }) => {
  test.setTimeout(600_000);
  let folderTitle = "";
  let folderSource = "";
  const { fixture, claims } = await officializedWithPremise(browser, "handoff-refused", (directory, topic, unique) => {
    folderTitle = `Team folder notes ${unique.slice(0, 8)}`;
    folderSource = register(directory, topic, folderTitle).target_id;
  });
  try {
    const [owner, observer, consultant] = fixture.pages;
    const { topic, directory, unique } = fixture;
    const tag = unique.slice(0, 8);
    let exportRequests = 0;
    let deliveryRequests = 0;
    owner.on("request", request => {
      if (request.url().includes("export_handoff")) exportRequests += 1;
      if (request.url().includes("confirm_handoff_delivery")) deliveryRequests += 1;
    });

    // Concept 1's meaning is linked to the official record and its premise P, so correcting it reaches the decision; concept 2 cites a public material.
    const log = `Decision log ${tag}`;
    const folder = `Team folder ${tag}`;
    await openConcepts(owner, topic);
    await createConcept(owner, { term: log, text: `A decision log is the record of every decision ${tag}` });
    await createConcept(owner, { term: folder, text: `A team folder is where each team keeps its notes ${tag}`, sources: [conceptMaterialChoice(folderTitle)] });
    const linking = await reloadConcepts(owner);
    await recordLink(owner, { meaning: endKey(1, 1, 1), target: targetCandidate(linking, "claim", claims.text.p).key });
    await recordLink(owner, { meaning: endKey(1, 1, 1), target: targetCandidate(linking, "official").key });

    await openHandoff<Candidates>(owner, topic);
    await openHandoff<Candidates>(consultant, topic);
    await probe(consultant);

    // An unconfirmed item: the preview is not exportable, so Export bundle is disabled with its guidance and nothing is sent.
    await choose(owner, { target: `Review agent ${tag}`, purpose: `Review the decision log ${tag}`, select: ["official-1", "concept-2"], confirm: ["official-1"] });
    const partial = await previewed(owner);
    expect(partial.value.exportable).toBe(false);
    expect(partial.value.bundle_json).not.toBeNull();
    await expect(exportButton(owner)).toBeDisabled();
    await expect(handoffPanel(owner).locator("p#handoff-export-guidance")).toHaveText(confirmAndPreview);
    await expect(exportButton(owner)).toHaveAccessibleDescription(`${exportNotice} ${confirmAndPreview}`);
    expect(exportRequests).toBe(0);

    // Confirmed and previewed again: exportable.
    await choose(owner, { confirm: ["concept-2"] });
    const before = await previewed(owner);
    expect(before.value.exportable).toBe(true);
    await expect(exportButton(owner)).toBeEnabled();
    await expect(handoffPanel(owner).locator("p#handoff-export-guidance")).toHaveCount(0);

    // Another member corrects meaning 1: the topic moves and the official record reopens, so the bundle the server rebuilds differs from the preview.
    await openConcepts(observer, topic);
    await correctMeaning(observer, 1, { text: `A decision log is the record of every decision and its rejected options ${tag}`, reason: `The log also keeps the rejected options ${tag}` }, reachedResult);
    await expect(handoffPanel(owner).locator("#handoff-stale")).toHaveText(staleBanner, live);
    await expect.poll(() => changes(consultant, topic, "concept"), live).toBeGreaterThan(0);
    const changed = await handoffExport<ExportRequest>(owner);
    expect(changed.payload.request).toEqual({ ...before.request, command_id: commandId, bundle_sha256: before.value.bundle_sha256 });
    expect(changed.response.ok()).toBe(false);
    expect(changed.text).toContain(bundleChanged);
    await expect(exportError(owner)).toHaveText(bundleChanged);
    await expect(exportError(owner)).toHaveAttribute("role", "alert");
    await expect(exportResult(owner)).toHaveCount(0);
    await expect(exportRecovery(owner)).toHaveCount(0);
    await expect(handoffRecords(owner).locator("p#handoff-records-empty")).toHaveText(noExports);
    await noLeaks(owner, exportedTraces);

    // Previewed again, then the material concept 2 cites is withdrawn: concept 2 can no longer be included.
    const current = await previewed(owner);
    expect(current.value.exportable).toBe(true);
    // The refusal stays shown until the next export attempt; previewing does not record or clear anything.
    await expect(exportError(owner)).toHaveText(bundleChanged);
    workbench(directory, topic, OWNER, { WithdrawMaterial: { material_id: folderSource, reason: `The folder notes were withdrawn ${tag}` } });
    await expect(handoffPanel(owner).locator("#handoff-item-concept-2-note")).toHaveText("Source unavailable", cliLive);
    await expect(handoffPanel(owner).locator("#handoff-stale")).toHaveText(staleBanner);
    await expect(confirmBox(owner, "concept-2")).toBeChecked();
    const excluded = await handoffExport<ExportRequest>(owner);
    expect(excluded.payload.request).toEqual({ ...current.request, command_id: commandId, bundle_sha256: current.value.bundle_sha256 });
    expect(excluded.response.ok()).toBe(false);
    expect(excluded.text).toContain(notAllIncluded);
    await expect(exportError(owner)).toHaveText(notAllIncluded);
    await expect(exportResult(owner)).toHaveCount(0);
    await expect(handoffRecords(owner).locator("p#handoff-records-empty")).toHaveText(noExports);
    await noLeaks(owner, exportedTraces);

    // Fence: the withdrawal reached the stream after both refusals, and neither refusal recorded anything.
    await expect.poll(() => changes(consultant, topic, "material"), cliLive).toBeGreaterThan(0);
    const withdrawals = await changes(consultant, topic, "material");
    expect(await deliveries(consultant, topic)).toBe(0);
    await expect(handoffRecords(consultant).locator("p#handoff-records-empty")).toHaveText(noExports);

    // Positive fence for the refusals: the official record alone exports, and the exported traces appear.
    await choose(owner, { unselect: ["concept-2"] });
    const alone = await previewed(owner);
    expect(alone.value.exportable).toBe(true);
    const exported = await handoffExport<ExportRequest>(owner);
    expect(exported.response.ok(), exported.text).toBe(true);
    const receipt = JSON.parse(exported.text) as Receipt;
    expect(receipt).toMatchObject({ export: 1, bundle_sha256: alone.value.bundle_sha256, bundle_json: alone.value.bundle_json });
    await expect(exportSummary(owner)).toHaveText(exportedLine(1, alone.value.bundle_sha256!));
    await expect(recordPart(owner, 1, "status")).toHaveText(notRecorded, live);
    await expect.poll(() => deliveries(consultant, topic), live).toBe(1);
    for (const trace of exportedTraces) expect(await owner.content()).toContain(trace);

    // The browser refuses an impossible delivery statement with the server's words and sends nothing: no date, a future date, a date before the export day, no acknowledgement.
    const refusals: [string, boolean, string][] = [["", true, enterDate], [utcDay(2), true, inFuture], [utcDay(-1), true, beforeExport], [utcDay(0), false, confirmFile]];
    for (const [date, acknowledged, message] of refusals) {
      const statement = await stateDelivery(owner, 1, date, acknowledged);
      await expect(statement.locator("p#handoff-delivery-1-error")).toHaveText(message);
      await expect(statement.locator("p#handoff-delivery-1-error")).toHaveAttribute("role", "alert");
    }
    expect(deliveryRequests).toBe(0);
    await expect(deliveryRecovery(owner)).toHaveCount(0);

    // A delivery statement refused in the browser leaves the exported bytes as they were.
    expect(await exportJson(owner).textContent()).toBe(alone.value.bundle_json);
    await expect(handoffPanel(owner).getByRole("button", { name: "Download JSON", exact: true })).toBeVisible();

    // A source of the exported official record is withdrawn: the bytes may no longer be what the topic would build, so the screen replaces them with the
    // record's number alone. The record row stays, and no delivery statement was recorded.
    workbench(directory, topic, OWNER, { WithdrawMaterial: { material_id: claims.material, reason: `The pilot log was withdrawn ${tag}` } });
    await expect.poll(() => changes(consultant, topic, "material"), cliLive).toBeGreaterThan(withdrawals);
    await expect(exportSummary(owner)).toHaveText(recordedLine(1), cliLive);
    for (const gone of ["pre#handoff-export-json", "button#handoff-export-download", "button#handoff-export-copy", "p#handoff-not-delivered"]) {
      await expect(handoffPanel(owner).locator(gone)).toHaveCount(0);
    }
    await expect(recordPart(owner, 1, "sha256")).toHaveText(`SHA-256: ${alone.value.bundle_sha256}`);
    await expect(recordPart(owner, 1, "status")).toHaveText(notRecorded);
    await expect(recordPart(consultant, 1, "status")).toHaveText(notRecorded, live);
    expect(await deliveries(consultant, topic)).toBe(1);
    expect(deliveryRequests).toBe(0);
  } finally {
    await fixture.close();
  }
});

test("a member removed while their export's outcome is unknown gets Topic unavailable from Retry export with no second record, and a removed member and a never-member see no export record, target or purpose while the remaining member still does", async ({ browser }) => {
  test.setTimeout(600_000);
  const fixture = await openMembersFixture(browser, "handoff-removed");
  try {
    const [owner, observer, consultant] = fixture.pages;
    const { directory, tag } = fixture;
    const { topic, ownerId } = seedMembersTopic(fixture, "handoff-removed");
    await signInMembers(fixture.pages);
    const term = `Pilot ${tag}`;
    await openConcepts(observer, topic);
    await createConcept(observer, { term, text: `A pilot is a bounded trial ${tag}` });

    // The observer's screen must not learn of the removal before Retry export reaches the server: its notification stream is held open
    // unanswered (a live access recheck would drop the retained request), and later candidate reads are refused below.
    await observer.route("**/api/events", () => {});
    await openHandoff<Candidates>(observer, topic);
    await openHandoff<Candidates>(owner, topic);
    await probe(owner);

    const target = `Review agent ${tag}`;
    const purpose = `Review the pilot terms ${tag}`;
    await choose(observer, { target, purpose, select: ["concept-1"], confirm: ["concept-1"] });
    const { value: preview } = await previewed(observer);
    expect(preview.exportable).toBe(true);
    const sha = preview.bundle_sha256!;

    // The export commits but its response is lost.
    const lost = await loseNextResponse(observer, "export_handoff");
    await exportButton(observer).click();
    await expect(handoffPanel(observer).locator("p#handoff-export-recovery-unknown")).toHaveText(exportUnknown);
    const dropped = lost();
    expect(JSON.parse(dropped.text)).toMatchObject({ export: 1, bundle_sha256: sha });
    let refusedReads = 0;
    await observer.route("**/*read_handoff_candidates_reflected*", async route => { refusedReads += 1; await route.abort("failed"); });

    // The remaining member reads the export live.
    await expect(recordPart(owner, 1, "title")).toHaveText(titlePattern(1, preview.topic_version, 1, OBSERVER), live);
    await expect(recordPart(owner, 1, "target")).toHaveText(`Target: ${target}`);
    await expect(recordPart(owner, 1, "purpose")).toHaveText(`Purpose: ${purpose}`);
    await expect.poll(() => deliveries(owner, topic), live).toBe(1);

    // The observer is removed; their screen still holds the unknown export, and Retry export reaches the server, which answers `not found`.
    run(["admin", "topic-member", "remove", "--topic", topic, "--actor-id", ownerId, "--member-handle", OBSERVER]);
    const retry = exportRecovery(observer).getByRole("button", { name: "Retry export", exact: true });
    await expect(retry).toBeEnabled();
    const [answer] = await Promise.all([
      observer.waitForResponse(candidate => candidate.request().method() === "POST" && candidate.url().includes("export_handoff")),
      retry.click(),
    ]);
    expect(answer.request().postData()).toBe(dropped.body);
    expect(answer.ok()).toBe(false);
    const answerText = await answer.text();
    expect(answerText).toContain("not found");
    for (const secret of [target, purpose, sha, term]) expect(answerText).not.toContain(secret);
    // Everything retained goes: only Topic unavailable stays.
    await expect(unavailable(observer)).toBeVisible();
    for (const gone of ["div#handoff-export-recovery", "section#handoff-export-result", "pre#handoff-bundle-json", "ul#handoff-items", "section#handoff-records"]) {
      await expect(observer.locator(gone)).toHaveCount(0);
    }
    await noLeaks(observer, [target, purpose, sha, term]);
    expect(refusedReads).toBe(0);

    // Fence: a later change reaches the remaining member's stream; the export was recorded once.
    register(directory, topic, `Removal fence ${tag}`);
    await expect.poll(() => changes(owner, topic, "material"), cliLive).toBe(1);
    expect(await deliveries(owner, topic)).toBe(1);

    // A never-member and the removed member opening the screen directly get `not found` and see no record, target or purpose.
    await observer.unrouteAll({ behavior: "ignoreErrors" });
    for (const page of [consultant, observer]) {
      const [read] = await Promise.all([
        page.waitForResponse(candidate => candidate.url().includes("read_handoff_candidates_reflected")),
        page.goto(routes.handoff(topic)),
      ]);
      expect(read.ok()).toBe(false);
      const readText = await read.text();
      expect(readText).toContain("not found");
      for (const secret of [target, purpose, sha, term]) expect(readText).not.toContain(secret);
      await expect(unavailable(page)).toBeVisible(cliLive);
      await expect(handoffRecords(page)).toHaveCount(0);
      await expect(page.locator("ol#handoff-records-list")).toHaveCount(0);
      await noLeaks(page, [target, purpose, sha, term]);
    }

    // Positive fence: the remaining member, opening the screen again, still reads the record with its target and purpose.
    const remaining = await openHandoff<Candidates>(owner, topic);
    expect(remaining.value.records_total).toBe(1);
    expect(remaining.value.records[0]).toMatchObject({ export: 1, item_count: 1, target, purpose, bundle_sha256: sha, delivery: null });
    await expect(recordPart(owner, 1, "target")).toHaveText(`Target: ${target}`);
    await expect(recordPart(owner, 1, "purpose")).toHaveText(`Purpose: ${purpose}`);
    await expect(recordPart(owner, 1, "status")).toHaveText(notRecorded);
  } finally {
    await fixture.close();
  }
});

test("the member's own delivery notification never marks the preview stale, a delivery statement racing another member's is refused on its row, a failed candidate read drops the exported bytes but keeps both unknown requests, and a retried export the topic no longer builds is confirmed by its number alone", async ({ browser }) => {
  test.setTimeout(600_000);
  const fixture = await openMembersFixture(browser, "handoff-recovery");
  try {
    const [owner, observer] = fixture.pages;
    const { directory, tag } = fixture;
    const { topic } = seedMembersTopic(fixture, "handoff-recovery");
    const brief = `Pilot brief ${tag}`;
    const briefSource = register(directory, topic, brief).target_id;
    // The owner's clipboard always accepts, so the successful copy path is exercised on any origin.
    await stubClipboard(owner);
    await signInMembers(fixture.pages);
    await openConcepts(owner, topic);
    await createConcept(owner, { term: `Pilot ${tag}`, text: `A pilot is a bounded trial ${tag}`, sources: [conceptMaterialChoice(brief)] });
    await createConcept(owner, { term: `Team ${tag}`, text: `A team shares one folder ${tag}` });
    // The observer's screen learns nothing live (its notification stream is held unanswered): it reads only when reloaded.
    await observer.route("**/api/events", () => {});
    await openHandoff<Candidates>(observer, topic);
    await openHandoff<Candidates>(owner, topic);
    await probe(owner);
    let refusedReads = 0;
    const refuseNextRead = () => owner.route("**/*read_handoff_candidates_reflected*", async route => { refusedReads += 1; await route.abort("failed"); }, { times: 1 });
    const both = ["concept-1", "concept-2"];

    // Export 1 succeeds. The owner's own `delivery` notification arrives and is read, yet the preview is not stale and the bytes stay.
    await choose(owner, { target: `Implementation agent ${tag}`, purpose: `Plan the pilot ${tag}`, select: both, confirm: both });
    const first = await previewed(owner);
    expect(first.value.exportable).toBe(true);
    const json = first.value.bundle_json!;
    const sha = sha256(json);
    const exported = await handoffExport<ExportRequest>(owner);
    expect(exported.response.ok(), exported.text).toBe(true);
    expect(JSON.parse(exported.text)).toMatchObject({ export: 1, bundle_sha256: sha, bundle_json: json });
    await expect(exportSummary(owner)).toHaveText(exportedLine(1, sha));
    await expect.poll(() => deliveries(owner, topic), live).toBe(1);
    await expect(recordPart(owner, 1, "status")).toHaveText(notRecorded);
    // Give the notification's debounced read time to land before requiring that nothing turned stale.
    await owner.waitForTimeout(1_000);
    await expect(handoffPanel(owner).locator("#handoff-stale")).toHaveCount(0);
    expect(await exportJson(owner).textContent()).toBe(json);
    expect(await bundleJson(owner).textContent()).toBe(json);
    // A clipboard that accepts: Copied., holding exactly the exported JSON.
    await handoffPanel(owner).getByRole("button", { name: "Copy JSON", exact: true }).click();
    await expect(handoffPanel(owner).locator("p#handoff-copy-status")).toHaveText("Copied.");
    expect(await owner.evaluate(() => Reflect.get(window, "copiedJson"))).toBe(json);

    // The observer reloads and reads export 1 undelivered, with its own delivery form.
    await handoffPanel(observer).getByRole("button", { name: "Reload handoff", exact: true }).click();
    await expect(recordPart(observer, 1, "status")).toHaveText(notRecorded);

    // The owner's statement commits but its response is lost; the owner's screen reads it from its own notification, and the bytes and preview stay.
    const today = utcDay(0);
    const lostDelivery = await loseNextResponse(owner, "confirm_handoff_delivery");
    await stateDelivery(owner, 1, today, true);
    await expect(handoffPanel(owner).locator("p#handoff-delivery-recovery-unknown")).toHaveText(deliveryUnknown);
    const droppedDelivery = lostDelivery();
    expect(JSON.parse(droppedDelivery.text)).toMatchObject({ delivery: 1 });
    await expect(recordPart(owner, 1, "status")).toHaveText(deliveredLine(today, OWNER, 1), live);
    await expect(handoffPanel(owner).locator("#handoff-stale")).toHaveCount(0);
    expect(await exportJson(owner).textContent()).toBe(json);

    // The observer, still showing the form, states the same delivery: the server refuses it definitely and the row shows why and what is recorded.
    const [raced] = await Promise.all([
      observer.waitForResponse(candidate => candidate.request().method() === "POST" && candidate.url().includes("confirm_handoff_delivery")),
      stateDelivery(observer, 1, today, true),
    ]);
    expect(raced.ok()).toBe(false);
    expect(await raced.text()).toContain(alreadyDelivered);
    await expect(record(observer, 1).locator("p#handoff-record-1-delivery-error")).toHaveText(alreadyDelivered);
    await expect(record(observer, 1).locator("p#handoff-record-1-delivery-error")).toHaveAttribute("role", "alert");
    await expect(recordPart(observer, 1, "status")).toHaveText(deliveredLine(today, OWNER, 1));
    await expect(deliveryRecovery(observer)).toHaveCount(0);

    // The observer exports concept 2 (export 2). The owner's read caused by that notification fails: the exported bytes, the preview and the
    // records leave the owner's screen, while the unknown delivery statement stays with its retry.
    await refuseNextRead();
    await choose(observer, { target: `Review agent ${tag}`, purpose: `Review the team term ${tag}`, select: ["concept-2"], confirm: ["concept-2"] });
    expect((await previewed(observer)).value.exportable).toBe(true);
    const observerExport = await handoffExport<ExportRequest>(observer);
    expect(observerExport.response.ok(), observerExport.text).toBe(true);
    expect(JSON.parse(observerExport.text)).toMatchObject({ export: 2 });
    await expect(handoffPanel(owner).locator("p#handoff-load-error")).toHaveText(loadFailed, live);
    expect(refusedReads).toBe(1);
    for (const gone of ["section#handoff-export-result", "pre#handoff-export-json", "section#handoff-result", "section#handoff-records"]) {
      await expect(handoffPanel(owner).locator(gone)).toHaveCount(0);
    }
    await expect(handoffPanel(owner).locator("p#handoff-delivery-recovery-unknown")).toHaveText(deliveryUnknown);
    // Read again: the export is named by its number alone; its bytes do not come back.
    await handoffPanel(owner).getByRole("button", { name: "Retry handoff", exact: true }).click();
    await expect(exportSummary(owner)).toHaveText(recordedLine(1));
    await expect(exportJson(owner)).toHaveCount(0);
    await expect(recordPart(owner, 2, "status")).toHaveText(notRecorded);
    await expect(handoffPanel(owner).locator("p#handoff-delivery-recovery-unknown")).toHaveText(deliveryUnknown);

    // Previewed again (the same choice gives the same bytes), export 3 commits but its response is lost: both requests are now unknown.
    await choose(owner, { select: both, confirm: both });
    const again = await previewed(owner);
    expect(again.value.bundle_json).toBe(json);
    const lostExport = await loseNextResponse(owner, "export_handoff");
    await exportButton(owner).click();
    await expect(handoffPanel(owner).locator("p#handoff-export-recovery-unknown")).toHaveText(exportUnknown);
    const droppedExport = lostExport();
    expect(JSON.parse(droppedExport.text)).toMatchObject({ export: 3, bundle_sha256: sha, bundle_json: json });
    await expect(recordPart(owner, 3, "status")).toHaveText(notRecorded, live);

    // A failed read keeps both unknown requests and their retries.
    await refuseNextRead();
    await handoffPanel(owner).getByRole("button", { name: "Reload handoff", exact: true }).click();
    await expect(handoffPanel(owner).locator("p#handoff-load-error")).toHaveText(loadFailed);
    expect(refusedReads).toBe(2);
    await expect(handoffPanel(owner).locator("p#handoff-export-recovery-unknown")).toHaveText(exportUnknown);
    await expect(handoffPanel(owner).locator("p#handoff-delivery-recovery-unknown")).toHaveText(deliveryUnknown);
    await expect(exportRecovery(owner).getByRole("button", { name: "Retry export", exact: true })).toBeEnabled();
    await expect(deliveryRecovery(owner).getByRole("button", { name: "Retry recording the delivery", exact: true })).toBeEnabled();
    await expect(handoffRecords(owner)).toHaveCount(0);
    await handoffPanel(owner).getByRole("button", { name: "Retry handoff", exact: true }).click();
    await expect(recordPart(owner, 3, "status")).toHaveText(notRecorded);

    // Positive fence for the banner: with a preview shown, the source concept 1 cites is withdrawn, and the preview is marked stale.
    await choose(owner, { select: both, confirm: both });
    expect((await previewed(owner)).value.bundle_json).toBe(json);
    await expect(handoffPanel(owner).locator("#handoff-stale")).toHaveCount(0);
    workbench(directory, topic, OWNER, { WithdrawMaterial: { material_id: briefSource, reason: `The pilot brief was withdrawn ${tag}` } });
    await expect(handoffPanel(owner).locator("#handoff-item-concept-1-note")).toHaveText("Source unavailable", cliLive);
    await expect(handoffPanel(owner).locator("#handoff-stale")).toHaveText(staleBanner);
    await expect.poll(() => changes(owner, topic, "material"), cliLive).toBeGreaterThan(0);
    const materials = await changes(owner, topic, "material");

    // Retry export sends the byte-identical request: export 3 was recorded, but the topic no longer builds its bytes, so only its number returns.
    const [replayed] = await Promise.all([
      owner.waitForResponse(candidate => candidate.request().method() === "POST" && candidate.url().includes("export_handoff")),
      exportRecovery(owner).getByRole("button", { name: "Retry export", exact: true }).click(),
    ]);
    expect(replayed.request().postData()).toBe(droppedExport.body);
    expect(replayed.ok(), await replayed.text()).toBe(true);
    expect(await replayed.json()).toMatchObject({ export: 3, bundle_sha256: sha, bundle_json: null });
    await expect(exportSummary(owner)).toHaveText(recordedLine(3));
    for (const gone of ["pre#handoff-export-json", "button#handoff-export-download", "button#handoff-export-copy", "div#handoff-export-recovery"]) {
      await expect(handoffPanel(owner).locator(gone)).toHaveCount(0);
    }

    // Retry recording the delivery sends the byte-identical request and returns the statement already recorded.
    const [retriedDelivery] = await Promise.all([
      owner.waitForResponse(candidate => candidate.request().method() === "POST" && candidate.url().includes("confirm_handoff_delivery")),
      deliveryRecovery(owner).getByRole("button", { name: "Retry recording the delivery", exact: true }).click(),
    ]);
    expect(retriedDelivery.request().postData()).toBe(droppedDelivery.body);
    expect(retriedDelivery.ok(), await retriedDelivery.text()).toBe(true);
    expect(await retriedDelivery.json()).toMatchObject({ delivery: 1 });
    await expect(deliveryRecovery(owner)).toHaveCount(0);

    // Fence: a later change reaches the stream; three exports and one delivery statement were recorded, none twice.
    register(directory, topic, `Recovery fence ${tag}`);
    await expect.poll(() => changes(owner, topic, "material"), cliLive).toBe(materials + 1);
    expect(await deliveries(owner, topic)).toBe(4);
    await expect(handoffRecords(owner).locator("ol#handoff-records-list > li")).toHaveCount(3);
    await expect(recordPart(owner, 1, "status")).toHaveText(deliveredLine(today, OWNER, 1));
    for (const n of [2, 3]) await expect(recordPart(owner, n, "status")).toHaveText(notRecorded);
  } finally {
    await fixture.close();
  }
});
