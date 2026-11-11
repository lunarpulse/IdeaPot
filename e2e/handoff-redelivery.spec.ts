import { createHash } from "node:crypto";
import { expect, test } from "@playwright/test";
import type { Browser, Page } from "@playwright/test";
import {
  artifactsRead, cliLive, commandId, correctMeaning, createConcept, endKey, events, expectTopicVersionOf, form, generatePrd, handoffExport, handoffForm,
  handoffPanel, handoffPreview, handoffRead, handoffRecord, handoffRecords, live, loseNextResponse, noLeaks, officializedWithPremise, openArtifacts, openConcepts, openHandoff, probe,
  recordLink, recordRelation, reloadConcepts, retractRelation, run, seedTopicAccounts, targetCandidate, utcDay, workbench,
} from "./support";

const OWNER = "tracer_owner";
const passwords = [process.env.TRACER_OWNER_PASSWORD, process.env.TRACER_OBSERVER_PASSWORD, process.env.TRACER_CONSULTANT_PASSWORD];
if (!process.env.IDEAPOT_CLI || passwords.some(value => !value)) throw new Error("Set IDEAPOT_CLI and all three TRACER account passwords");

// The handoff wire shapes (crates/wire/src/delivery.rs) this spec reads.
type Item = { kind: string };
type Candidate = { item: Item; title: string; lineage: string; note: string | null };
type Change = { item_title: string; text: string; part?: string };
type ExportRecord = {
  export: number; items: string[]; target: string; purpose: string; bundle_sha256: string; delivery: { delivery: number; confirmed_by: string } | null;
  item_refs?: Item[]; redelivers?: number; redelivered_as?: { export: number; delivered: boolean }[]; comparison?: { changes: Change[]; withdrawn_sources: boolean; unavailable?: boolean };
};
type Candidates = { topic_version: number; items: Candidate[]; records: ExportRecord[]; records_total: number };
type Preview = {
  included: { title: string }[]; excluded: { title: string; reason: string }[]; bundle_json: string | null; bundle_sha256: string | null; exportable: boolean;
  redelivery?: { previous_export: number; rows: string[]; identical: boolean };
};
type Receipt = { export: number; bundle_sha256: string; bundle_json: string | null };
type ArtifactsRead = { drafts: { version: number }[] };

// Exact strings (crates/web/src/artifacts/handoff/{compare,redelivery}.rs; the plan's fixed UI wording).
const compareHeading = "Delivered version vs current";
const compareScope = "Only recorded changes to the delivered items are compared.";
const noChange = "No recorded change to the delivered items since export.";
const changedHead = "Changed since delivery. The recipient still has the delivered version.";
const noRecall = "IdeaPot did not notify anyone outside and cannot recall, change or delete copies already given outside. A re-delivery adds a new copy; it does not replace earlier ones.";
const copiesKept = "Withdrawing or deleting something here does not remove it from copies already given outside. How long records are kept and how they are deleted is not decided yet.";
const prepare = "Prepare a re-delivery";
const redeliveryNotice = (n: number) => `Re-delivery of Export ${n} to the same external target. Choose and confirm every item again; nothing carries over from the earlier confirmation.`;
const notConfirmed = "Not included: external sharing was not confirmed for this item.";
const exportUnknown = "The export may or may not have been recorded.";
const confirmAndPreview = "Confirm every chosen item and preview again before exporting.";
const reachedResult = "Meaning corrected. Linked decision context changed.";
const deliveredLine = (date: string, by: string, d: number) => `Delivered on ${date} (recorded by ${by} as delivery ${d}).`;
const notRecorded = "Not recorded as delivered.";

const all = ["official-1", "prd-1", "concept-1", "concept-2", "relation-1"];
const labels = ["Official record v1", "PRD draft v1", "Concept 1 (1 meanings)", "Concept 2 (1 meanings)", "Relation 1 v1"];

const sha256 = (text: string) => createHash("sha256").update(text).digest("hex");
const selectBox = (page: Page, suffix: string) => handoffPanel(page).locator(`input#handoff-select-${suffix}`);
const confirmBox = (page: Page, suffix: string) => handoffPanel(page).locator(`input#handoff-confirm-${suffix}`);
const exportButton = (page: Page) => handoffPanel(page).locator("button#handoff-export-button");
const exportRecovery = (page: Page) => handoffPanel(page).locator("div#handoff-export-recovery");
const part = (page: Page, n: number, name: "title" | "target" | "purpose" | "items" | "sha256" | "status") => handoffRecord(page, n).locator(`#handoff-record-${n}-${name}`);
const compare = (page: Page, n: number) => handoffRecord(page, n).locator(`#handoff-record-${n}-compare`);
const changes = (page: Page, n: number) => handoffRecord(page, n).locator(`ul#handoff-record-${n}-changes > li`);
const prepareButton = (page: Page, n: number) => handoffRecord(page, n).getByRole("button", { name: prepare, exact: true });
const unavailable = (page: Page) => page.getByRole("alert").filter({ hasText: /^Topic unavailable$/ });

/** The notifications of `kind` and `topic` the page's independent stream recorded. */
async function notified(page: Page, topic: string, kind: string): Promise<number> {
  return (await events(page)).filter(entry => entry.notification.kind === kind && entry.notification.topic_id === topic).length;
}

type Choice = { target?: string; purpose?: string; select?: string[]; confirm?: string[] };

/** Opens the closed handoff form and changes what `choice` names, without previewing. */
async function choose(page: Page, choice: Choice) {
  const handoff = await form(handoffPanel(page), handoffForm);
  if (choice.target !== undefined) await handoff.getByRole("textbox", { name: "External target", exact: true }).fill(choice.target);
  if (choice.purpose !== undefined) await handoff.getByRole("textbox", { name: "Purpose", exact: true }).fill(choice.purpose);
  for (const suffix of choice.select ?? []) await selectBox(page, suffix).check();
  for (const suffix of choice.confirm ?? []) await confirmBox(page, suffix).check();
}

/** A successful preview whose shown bytes are exactly the answer's JSON. */
async function previewed(page: Page) {
  const sent = await handoffPreview<{ topic_id: string; target: string; purpose: string; items: unknown[]; redelivers?: number }>(page);
  expect(sent.response.ok(), sent.text).toBe(true);
  const value = JSON.parse(sent.text) as Preview;
  await expect(handoffPanel(page).locator("section#handoff-result")).toBeVisible();
  return { value, request: sent.payload.request };
}

/** Fills the closed delivery form of export `n` and presses "Record delivery". */
async function stateDelivery(page: Page, n: number, date: string): Promise<void> {
  const statement = await form(handoffRecords(page), `Record the delivery of export ${n}`);
  await statement.locator(`input#handoff-delivery-${n}-date`).fill(date);
  await statement.locator(`input#handoff-delivery-${n}-ack`).check();
  await statement.getByRole("button", { name: "Record delivery", exact: true }).click();
}

/**
 * An official record, a PRD draft, two concepts and a relation, exported (Export 1) and stated delivered by the owner; the observer reads it live.
 * `linked` links concept 1's meaning to the premise claim and to the official record, so correcting it reaches the decision and the draft.
 */
async function delivered(browser: Browser, label: string, linked: boolean) {
  const built = await officializedWithPremise(browser, label);
  const { fixture, claims } = built;
  const [owner, observer] = fixture.pages;
  const { topic, directory, unique } = fixture;
  const tag = unique.slice(0, 8);
  await openArtifacts<ArtifactsRead>(owner, topic);
  const drafted = artifactsRead<ArtifactsRead>(owner, value => value.drafts.length === 1);
  const generated = await generatePrd(owner);
  expect(generated.response.ok(), await generated.response.text()).toBe(true);
  await drafted;
  await openConcepts(owner, topic);
  await createConcept(owner, { term: `Pilot ${tag}`, text: `A pilot is a bounded trial with every team ${tag}` });
  await createConcept(owner, { term: `Team ${tag}`, text: `A team is the people who share one folder ${tag}` });
  const read = await reloadConcepts(owner);
  await recordRelation(owner, { from: endKey(1, 1, 1), relationType: "depends_on", to: endKey(2, 2, 1), condition: `Only while the pilot folder is shared ${tag}` });
  if (linked) {
    await recordLink(owner, { meaning: endKey(1, 1, 1), target: targetCandidate(read, "claim", claims.text.p).key });
    await recordLink(owner, { meaning: endKey(1, 1, 1), target: targetCandidate(read, "official").key });
  }
  await openHandoff<Candidates>(owner, topic);
  await openHandoff<Candidates>(observer, topic);
  await probe(observer);

  const target = `Implementation agent ${tag}`;
  const purpose = `Plan the pilot rollout ${tag}`;
  await choose(owner, { target, purpose, select: all, confirm: all });
  const first = await previewed(owner);
  expect(first.value).toMatchObject({ exportable: true, excluded: [] });
  const json = first.value.bundle_json!;
  const sha = sha256(json);
  const exported = await handoffExport<{ bundle_sha256: string }>(owner);
  expect(exported.response.ok(), exported.text).toBe(true);
  expect(JSON.parse(exported.text)).toMatchObject({ export: 1, bundle_sha256: sha, bundle_json: json });
  const today = utcDay(0);
  await stateDelivery(owner, 1, today);
  for (const page of [owner, observer]) await expect(part(page, 1, "status")).toHaveText(deliveredLine(today, OWNER, 1), live);
  expect(await notified(observer, topic, "delivery")).toBe(2);
  return { fixture, claims, owner, observer, topic, directory, tag, target, purpose, sha, today, json, close: () => fixture.close() };
}

/** The five blocks of a record that the first delivery fixed: what a re-delivery must leave byte-identical. */
async function core(page: Page, n: number): Promise<string[]> {
  return Promise.all((["title", "target", "purpose", "items", "sha256", "status"] as const).map(async name => (await part(page, n, name).textContent()) ?? ""));
}

test("a delivered export shows its recorded changes since delivery — a corrected meaning, a retracted relation, a newer draft and a reopened official record — in the exact wording for every member, and nothing is exported, delivered, linked or notified because of them", async ({ browser }) => {
  test.setTimeout(600_000);
  const d = await delivered(browser, "handoff-compare", true);
  try {
    const { owner, observer, topic, sha } = d;
    // Nothing changed yet: the comparison says so, the fixed statements about copies are there, and a withdrawal notice is not.
    for (const page of [owner, observer]) {
      await expect(compare(page, 1).getByRole("heading", { name: compareHeading, exact: true })).toBeVisible();
      await expect(compare(page, 1).locator("p.handoff-compare-scope")).toHaveText(compareScope);
      await expect(compare(page, 1).locator("p#handoff-record-1-compare-none")).toHaveText(noChange);
      await expect(compare(page, 1).locator("p.handoff-no-recall")).toHaveText(noRecall);
      await expect(compare(page, 1).locator("p.handoff-copies-kept")).toHaveCount(0);
    }
    const before = await core(owner, 1);
    const baseline = await notified(observer, topic, "delivery");
    expect(baseline).toBe(2);
    const exportedBefore = (await openHandoff<Candidates>(owner, topic)).value;
    expect(exportedBefore.records_total).toBe(1);

    // The changes: the linked meaning is corrected, a newer PRD draft is generated, the relation is retracted.
    await openConcepts(owner, topic);
    await correctMeaning(owner, 1, { text: `A pilot is a bounded trial with every team and its exit rule ${d.tag}`, reason: `The pilot also states its exit rule ${d.tag}` }, reachedResult);
    await openArtifacts<ArtifactsRead>(owner, topic);
    const redrafted = artifactsRead<ArtifactsRead>(owner, value => value.drafts.length === 2);
    const generated = await generatePrd(owner);
    expect(generated.response.ok(), await generated.response.text()).toBe(true);
    await redrafted;
    await openConcepts(owner, topic);
    await reloadConcepts(owner);
    await retractRelation(owner, 1, `The relation no longer holds ${d.tag}`);
    // The owner opens the handoff screen again; the observer's screen has been open all along and reads the changes live.
    await openHandoff<Candidates>(owner, topic);

    // Export 1 keeps its recorded block and adds the closed rows, in their fixed order, for both members.
    const cause = "PRD draft v1 needs review: Concept 1, meaning 1 corrected (v1 → v2).";
    const expectedRows = [
      "Official record v1 is under reconsideration.",
      cause, cause, cause, cause,
      "PRD draft v1 was followed by draft v2.",
      "Concept 1 meaning 1 was corrected from v1 to v2.",
      "Relation 1 was retracted.",
    ];
    const parts = ["Conditions and uncertainty", "Premises and evidence", "Open dissent and unresolved points", "undetermined"];
    for (const page of [owner, observer]) {
      await expect(compare(page, 1).locator("p#handoff-record-1-compare-changed")).toHaveText(changedHead, live);
      const rows = changes(page, 1);
      await expect(rows).toHaveCount(expectedRows.length, live);
      const texts = await rows.allTextContents();
      expect(texts.map(text => text.replace(/ Affected part: .*$/, ""))).toEqual(expectedRows);
      expect(texts.slice(1, 5).map(text => text.replace(/^.* Affected part: /, ""))).toEqual(parts);
      for (const text of [texts[0], ...texts.slice(5)]) expect(text).not.toContain("Affected part");
      await expect(compare(page, 1).locator("p.handoff-no-recall")).toHaveText(noRecall);
      await expect(compare(page, 1).locator("p.handoff-copies-kept")).toHaveCount(0);
      await expect(compare(page, 1).locator("p#handoff-record-1-compare-none")).toHaveCount(0);
      expect(await core(page, 1)).toEqual(before);
    }
    const same = await Promise.all([owner, observer].map(page => compare(page, 1).innerText()));
    expect(same[0]).toBe(same[1]);
    await expectTopicVersionOf(handoffPanel(observer), handoffPanel(owner));

    // The records the screens read: one export and one delivery statement, unchanged, no link, no new notification kind.
    const after = (await openHandoff<Candidates>(owner, topic)).value;
    expect(after.records_total).toBe(1);
    expect(after.records[0]).toMatchObject({ export: 1, bundle_sha256: sha, items: labels, delivery: { delivery: 1, confirmed_by: OWNER } });
    expect(after.records[0].redelivers).toBeUndefined();
    expect(after.records[0].redelivered_as).toBeUndefined();
    expect(after.records[0].comparison?.changes.map(change => change.item_title)).toEqual(["Official record v1", "PRD draft v1", "PRD draft v1", "PRD draft v1", "PRD draft v1", "PRD draft v1", "Concept 1 (1 meanings)", "Relation 1 v1"]);
    expect(await notified(observer, topic, "delivery")).toBe(baseline);

    // A re-delivery prepared now compares with the server's own rows: the retracted relation is no candidate any more, so the earlier item is
    // named as not available, chosen for nobody, and shown as left out; the newer draft and the corrected concept are chosen at their current versions.
    await prepareButton(owner, 1).click();
    await expect(handoffPanel(owner).locator("ul#handoff-redelivery-missing > li")).toHaveText(["Delivered before but not available now: Relation 1 v1"]);
    await expect(selectBox(owner, "relation-1")).toHaveCount(0);
    await expect(selectBox(owner, "prd-2")).toBeChecked();
    await expect(confirmBox(owner, "prd-2")).not.toBeChecked();
    await choose(owner, { confirm: ["official-1", "prd-2", "concept-1", "concept-2"] });
    const redelivery = await previewed(owner);
    expect(redelivery.value.redelivery?.previous_export).toBe(1);
    expect(redelivery.value.redelivery?.rows).toContain("Delivered: Relation 1 v1 → Not included");
    expect(redelivery.value.redelivery?.rows.some(row => row.startsWith("Delivered: PRD draft v1 → "))).toBe(true);
    await expect(handoffPanel(owner).locator("ul#handoff-compared > li").filter({ hasText: "Delivered: Relation 1 v1 → Not included" })).toHaveCount(1);
  } finally {
    await d.close();
  }
});

test("a re-delivery opens from the delivered head with its target locked and every confirmation cleared, previews what changed, survives a lost export response through the byte-identical retry outside the form, links both exports with their numbers, and leaves the earlier record's text unchanged with no way to re-deliver it again", async ({ browser }) => {
  test.setTimeout(600_000);
  const d = await delivered(browser, "handoff-redeliver", false);
  try {
    const { owner, observer, topic, target, purpose, sha } = d;
    await expect(prepareButton(owner, 1)).toBeVisible();
    await expect(prepareButton(observer, 1)).toBeVisible();
    const before = await core(owner, 1);

    // The form opens as a re-delivery: the target is the earlier one and read-only, the purpose its earlier text, every earlier item chosen at its
    // current version and none of them confirmed.
    await prepareButton(owner, 1).click();
    const handoff = await form(handoffPanel(owner), handoffForm);
    await expect(handoffPanel(owner).locator("p#handoff-redelivery")).toHaveText(redeliveryNotice(1));
    await expect(handoff.getByRole("textbox", { name: "External target", exact: true })).toHaveValue(target);
    await expect(handoff.getByRole("textbox", { name: "External target", exact: true })).toHaveJSProperty("readOnly", true);
    await expect(handoff.getByRole("textbox", { name: "Purpose", exact: true })).toHaveValue(purpose);
    for (const suffix of all) {
      await expect(selectBox(owner, suffix)).toBeChecked();
      await expect(confirmBox(owner, suffix)).not.toBeChecked();
    }
    await expect(handoffPanel(owner).locator("ul#handoff-redelivery-missing")).toHaveCount(0);

    // Nothing carries over: previewed as it opens, every item is left out for want of the member's confirmation.
    const unconfirmed = await previewed(owner);
    expect(unconfirmed.request.redelivers).toBe(1);
    expect(unconfirmed.request.items).toHaveLength(5);
    expect(unconfirmed.value.exportable).toBe(false);
    expect(unconfirmed.value.excluded).toHaveLength(5);
    // The 7.8 reasons, in item order: the official record and both concepts lack the confirmation; the draft and the relation also need the
    // items they rest on to be confirmed.
    expect(unconfirmed.value.excluded.map(row => row.reason)).toEqual([
      notConfirmed, "Not included: also select and confirm the official record it is based on.", notConfirmed, notConfirmed, "Not included: also select and confirm both related concepts.",
    ]);
    await expect(exportButton(owner)).toBeDisabled();
    await expect(handoffPanel(owner).locator("p#handoff-export-guidance")).toHaveText(confirmAndPreview);

    // Confirmed again and previewed: the preview is compared with Export 1 (nothing moved, so the bytes are the same).
    await choose(owner, { confirm: all });
    const confirmed = await previewed(owner);
    expect(confirmed.value.exportable).toBe(true);
    expect(confirmed.request).toMatchObject({ redelivers: 1, target, purpose });
    expect(confirmed.value.redelivery).toEqual({ previous_export: 1, rows: labels.map(label => `Unchanged: ${label}`), identical: true });
    await expect(handoffPanel(owner).getByRole("heading", { name: "Compared with Export 1", exact: true })).toBeVisible();
    await expect(handoffPanel(owner).locator("ul#handoff-compared > li")).toHaveText(labels.map(label => `Unchanged: ${label}`));
    await expect(handoffPanel(owner).locator("p#handoff-compared-identical")).toHaveText("This bundle is identical to the one delivered as Export 1.");
    expect(confirmed.value.bundle_sha256).toBe(sha);

    // The export commits but its response is lost: the outcome is unknown outside the form, with the exact retained request, earlier export included.
    const lost = await loseNextResponse(owner, "export_handoff");
    await exportButton(owner).click();
    await expect(handoffPanel(owner).locator("p#handoff-export-recovery-unknown")).toHaveText(exportUnknown);
    await expect(exportButton(owner)).toBeDisabled();
    const dropped = lost();
    const sent = (JSON.parse(dropped.body) as { request: Record<string, unknown> }).request;
    expect(Object.keys(sent).sort()).toEqual(["bundle_sha256", "command_id", "items", "purpose", "redelivers", "target", "topic_id"]);
    expect(sent).toMatchObject({ command_id: commandId, redelivers: 1, bundle_sha256: sha, target, purpose });
    expect((JSON.parse(dropped.text) as Receipt).export).toBe(2);

    // Both members read the link live: Export 2 re-delivers Export 1; Export 1 says a re-delivery was exported and is not delivered yet.
    for (const page of [owner, observer]) {
      await expect(handoffRecord(page, 2).locator("p.handoff-chain")).toHaveText("Re-delivers Export 1.", live);
      await expect(handoffRecord(page, 1).locator("p.handoff-chain")).toHaveText("A re-delivery was exported as Export 2; its delivery is not recorded yet.", live);
      await expect(part(page, 2, "status")).toHaveText(notRecorded);
      expect(await core(page, 1)).toEqual(before);
    }
    // An export that is not delivered has no comparison block, and shows no change of its own.
    await expect(compare(owner, 2)).toHaveCount(0);
    await expect(compare(observer, 2)).toHaveCount(0);
    // The earlier export stays the head until Export 2 is delivered.
    await expect(prepareButton(owner, 1)).toBeVisible();

    // Retry export, outside every form, sends the byte-identical request and returns the same export once.
    const [retried] = await Promise.all([
      owner.waitForResponse(candidate => candidate.request().method() === "POST" && candidate.url().includes("export_handoff")),
      exportRecovery(owner).getByRole("button", { name: "Retry export", exact: true }).click(),
    ]);
    expect(retried.request().postData()).toBe(dropped.body);
    expect(retried.ok(), await retried.text()).toBe(true);
    expect(((await retried.json()) as Receipt).export).toBe(2);
    await expect(exportRecovery(owner)).toHaveCount(0);
    const read = (await handoffRead<Candidates>(owner, value => value.records_total === 2)).value;
    expect(read.records.map(record => record.export)).toEqual([2, 1]);
    expect(read.records[0]).toMatchObject({ export: 2, redelivers: 1, delivery: null });
    expect(read.records[1].redelivered_as).toEqual([{ export: 2, delivered: false }]);

    // Export 2 is stated delivered: the chain now says so on both records, only Export 2 can be re-delivered, and Export 1 is byte-identical.
    const today = utcDay(0);
    await stateDelivery(owner, 2, today);
    for (const page of [owner, observer]) {
      await expect(part(page, 2, "status")).toHaveText(deliveredLine(today, OWNER, 2), live);
      await expect(handoffRecord(page, 1).locator("p.handoff-chain")).toHaveText("Re-delivered as Export 2.", live);
      await expect(handoffRecord(page, 2).locator("p.handoff-chain")).toHaveText("Re-delivers Export 1.");
      await expect(prepareButton(page, 1)).toHaveCount(0);
      await expect(prepareButton(page, 2)).toHaveCount(1);
      expect(await core(page, 1)).toEqual(before);
      await expect(compare(page, 1).locator("p#handoff-record-1-compare-none")).toHaveText(noChange);
      await expect(compare(page, 2).locator("p#handoff-record-2-compare-none")).toHaveText(noChange);
      await expect(compare(page, 1).locator("p.handoff-no-recall")).toHaveText(noRecall);
    }
    const delivered = (await openHandoff<Candidates>(owner, topic)).value;
    expect(delivered.records[0].delivery).not.toBeNull();
    expect(delivered.records[1].delivery?.delivery).toBe(1);
    expect(delivered.records[1].redelivered_as).toEqual([{ export: 2, delivered: true }]);
    expect(delivered.records[1].item_refs).toBeUndefined();
    expect(delivered.records[0].item_refs?.length).toBe(5);
    expect(sha256(d.json)).toBe(sha);
    await expectTopicVersionOf(handoffPanel(observer), handoffPanel(owner));
  } finally {
    await d.close();
  }
});

test("a source withdrawn after delivery shows the withdrawn-sources count and the copies notice without any title, a re-delivery preview leaves the unavailable PRD draft out, and a removed member gets Topic unavailable with no record", async ({ browser }) => {
  test.setTimeout(600_000);
  const d = await delivered(browser, "handoff-withdrawn", false);
  try {
    const { owner, observer, topic, directory, claims, target, purpose, sha } = d;
    // The evidence material of the premise chain the official record and the PRD draft rest on is withdrawn.
    workbench(directory, topic, OWNER, { WithdrawMaterial: { material_id: claims.material, reason: `The pilot log was withdrawn ${d.tag}` } });
    const rows = [
      "PRD draft v1 can no longer be read here.",
      "Sources used by Official record v1 were withdrawn or can no longer be read here: 1.",
      "Sources used by PRD draft v1 were withdrawn or can no longer be read here: 1.",
    ];
    // The observer's screen has no preview or exported bytes of the earlier export on it and reads the change live; the owner opens the screen again
    // for the same reason (a preview and exported bytes shown before the withdrawal still hold the title until the screen is read again).
    await openHandoff<Candidates>(owner, topic);
    for (const page of [observer, owner]) {
      const lines = changes(page, 1);
      await expect(lines.filter({ hasText: /^Sources used by PRD draft v1 / })).toHaveCount(1, cliLive);
      const texts = await lines.allTextContents();
      for (const row of rows) expect(texts.map(text => text.replace(/ Affected part: .*$/, ""))).toContain(row);
      await expect(compare(page, 1).locator("p.handoff-copies-kept")).toHaveText(copiesKept);
      await expect(compare(page, 1).locator("p.handoff-no-recall")).toHaveText(noRecall);
      // Neither the material's title nor any text of it is on this screen.
      await noLeaks(page, [claims.text.material]);
    }
    const read = (await openHandoff<Candidates>(owner, topic)).value;
    expect(read.records[0].comparison?.withdrawn_sources).toBe(true);
    expect(JSON.stringify(read)).not.toContain(claims.text.material);

    // A re-delivery of the same items: the PRD draft is left out as unavailable, and the member still has to confirm every item.
    await prepareButton(owner, 1).click();
    await choose(owner, { confirm: all });
    const preview = await previewed(owner);
    expect(preview.value.exportable).toBe(false);
    expect(preview.value.excluded.map(row => row.title)).toContain("PRD draft v1");
    expect(preview.value.excluded.find(row => row.title === "PRD draft v1")?.reason).toBe("Not included: a source was withdrawn or can no longer be read.");
    expect(preview.value.redelivery?.rows).toContain("Delivered: PRD draft v1 → Not included");
    await expect(handoffPanel(owner).locator("ul#handoff-compared > li").filter({ hasText: "Delivered: PRD draft v1 → Not included" })).toHaveCount(1);
    await expect(exportButton(owner)).toBeDisabled();
    await noLeaks(owner, [claims.text.material]);

    // The observer is removed from the topic: the screen answers Topic unavailable and shows no record, target, purpose or digest.
    const outside = seedTopicAccounts(directory, `handoff-withdrawn-outside-${d.fixture.unique}`, {
      owner: OWNER, title: `Handoff outside ${d.fixture.unique}`, purpose: "Give the owner an account lookup", members: [], related: [{ handle: OWNER, reason: `Owns the outside topic ${d.fixture.unique}` }],
    });
    run(["admin", "topic-member", "remove", "--topic", topic, "--actor-id", outside.accountId(OWNER), "--member-handle", "tracer_observer"]);
    const [denied] = await Promise.all([
      observer.waitForResponse(candidate => candidate.url().includes("read_handoff_candidates_reflected")),
      observer.goto(`/topics/${topic}/handoff`),
    ]);
    expect(denied.ok()).toBe(false);
    const deniedText = await denied.text();
    expect(deniedText).toContain("not found");
    for (const secret of [target, purpose, sha, "Sources used by"]) expect(deniedText).not.toContain(secret);
    await expect(unavailable(observer)).toBeVisible(cliLive);
    await expect(handoffRecords(observer)).toHaveCount(0);
    await noLeaks(observer, [target, purpose, sha, "Sources used by", compareHeading, noRecall]);
    // Positive fence: the remaining member still reads the record and its comparison.
    await expect(handoffRecords(owner).getByRole("heading", { name: "Exports and deliveries", exact: true })).toBeVisible();
    await expect(compare(owner, 1).locator("p.handoff-copies-kept")).toHaveText(copiesKept);
  } finally {
    await d.close();
  }
});
