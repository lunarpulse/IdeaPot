import { randomUUID } from "node:crypto";
import { expect, test } from "@playwright/test";
import type { Page } from "@playwright/test";
import {
  noSurfaceCodes, artifactDraft, artifactDraftOf, artifactsRead, attentionRead, attentionText, choose, cliLive, containsJsonString, correctMeaning, createConcept, deliveredChangedAction, deliveredChangedImpact,
  deliveredChangedReason, draftReviewAction, draftReviewImpact, draftReviewReason, generateKind, generatePrd, handoffExport, handoffPreview,
  goToArea, handoffRead, handoffRecord, handoffRecordPart, itemByKey, kinds, knownKinds, live, officializedWithPremise, openArtifacts, openConcepts, openHandoff, openSettings, prepareButton,
  openTopicAttention, pendingAction, pendingImpact, pendingReason, probe, readyArtifacts, readyHandoff, reloadArtifacts, replay, routes, run, saveSettings, seedTopicAccounts, stateDelivery,
  topicRefused, updateDraft, useSettings, utcDay, uuid, workbench, expectUnknownTarget,
} from "./support";
import type { AttentionLink } from "./support";

const handles = ["tracer_owner", "tracer_observer", "tracer_consultant"] as const;
const [OWNER, OBSERVER, CONSULTANT] = handles;
const passwords = [process.env.TRACER_OWNER_PASSWORD, process.env.TRACER_OBSERVER_PASSWORD, process.env.TRACER_CONSULTANT_PASSWORD];
if (!process.env.IDEAPOT_CLI || passwords.some(value => !value)) throw new Error("Set IDEAPOT_CLI and all three TRACER account passwords");

// The attention wire shapes (crates/wire/src/attention.rs) and the S-10 reads this spec compares them with.
type Item = {
  item_key: string; topic_id: string; reason: string; impact: string; action: string; category: string; importance: string; links: AttentionLink[]; read: boolean;
  announce: boolean; since_micros: number;
};
type List = { items: Item[]; settings: { expert_requests: string; changes_affecting_me: string }; summaries: unknown[] };
type Impact = { kind: string; draft_version: number; part: string | null; cause: string; change_topic_version: number | null };
type Draft = { kind: string; version: number; standing: "current" | "review_needed" | "source_unavailable"; impacts?: Impact[] };
type ArtifactsRead = { topic_version: number; drafts: Draft[] };
type Change = { item_title: string; text: string; part?: string };
type ExportRecord = { export: number; context_version: number; delivery: { delivery: number } | null; comparison?: { changes: Change[]; unavailable?: boolean } };
type Candidates = { records: ExportRecord[]; records_total: number };
type Preview = { exportable: boolean; excluded: { title: string; reason: string }[]; bundle_sha256: string | null };

const premisesPart = "Premises and evidence";
const link = (label: string, anchor: string, screen: AttentionLink["screen"]): AttentionLink => ({ label, anchor, screen });
const invariant = (unique: string, tag: string) => ({ statement: `${tag} rollback path ${unique}`, source: `Safety review ${unique}`, applicability: `Every pilot run ${unique}` });

/** The items of this entry in a list: those that link to an S-10 draft or a handoff record. */
const mine = (list: List) => list.items.filter(item => item.links.some(link => link.screen === "artifacts" || link.screen === "handoff"));
const only = (list: List): Item => {
  const items = mine(list);
  expect(items, JSON.stringify(items)).toHaveLength(1);
  return items[0];
};
const reasonsOf = (list: List) => mine(list).map(item => item.reason).sort();
/** A list whose only item of this entry is the delivered version's change (and not the pending item it replaces). */
const changedOnly = (list: List) => mine(list).length === 1 && mine(list)[0].reason.startsWith("Export 1, delivered on ");
const secondPage = (page: Page) => page.context().newPage();

/** A successful, exportable preview of what the form chose. */
async function previewed(page: Page): Promise<Preview> {
  const sent = await handoffPreview<unknown>(page);
  expect(sent.response.ok(), sent.text).toBe(true);
  const value = JSON.parse(sent.text) as Preview;
  expect(value, sent.text).toMatchObject({ exportable: true, excluded: [] });
  return value;
}

/** Chooses, previews and exports `suffixes` as `target`/`purpose` (a re-delivery only confirms: its target and items are carried); returns the export number. */
async function exportItems(page: Page, suffixes: string[], target: string, purpose: string, redelivery = false): Promise<number> {
  await choose(page, redelivery ? { confirm: suffixes } : { target, purpose, select: suffixes, confirm: suffixes });
  await previewed(page);
  const exported = await handoffExport<unknown>(page);
  expect(exported.response.ok(), exported.text).toBe(true);
  const receipt: { export: number } = JSON.parse(exported.text);
  return receipt.export;
}

/** The labels a comparison names, once each in its order: what S-10 says changed, independent of attention. */
const changedLabels = (exported: ExportRecord) => [...new Set(exported.comparison!.changes.map(change => change.item_title))].join(", ");

/** Every notification the page's independent stream recorded carries a kind the server already had: no item of this entry adds one. */
async function onlyKnownKinds(page: Page) {
  for (const kind of await kinds(page)) expect(knownKinds, kind).toContain(kind);
}

test("a revised invariant a draft listed makes it an item for the related members only, with its exact sentence and links, and a newer draft ends it live", async ({ browser }) => {
  test.setTimeout(900_000);
  let proposed = "";
  const { fixture } = await officializedWithPremise(browser, "artifact-attention-draft", (directory, topic, unique) => {
    proposed = workbench(directory, topic, OWNER, { ProposeInvariant: invariant(unique, "Keep a") }).target_id;
  });
  const { topic, directory, unique } = fixture;
  const [owner, observer, consultant] = fixture.pages;
  let restore: (() => Promise<void>) | undefined;
  try {
    const ownerArtifacts = await secondPage(owner);
    await openArtifacts<ArtifactsRead>(ownerArtifacts, topic);
    for (const [kind, count] of [["prd", 1], ["ux", 2]] as const) {
      const drafted = artifactsRead<ArtifactsRead>(ownerArtifacts, value => value.drafts.length === count);
      const generated = await generateKind(ownerArtifacts, kind);
      expect(generated.response.ok(), await generated.response.text()).toBe(true);
      await drafted;
      // The next generation declares the versions of the read the form shows.
      await reloadArtifacts<ArtifactsRead>(ownerArtifacts);
    }
    // The drafts are current: no member has an item of this entry.
    for (const page of fixture.pages) expect(mine(await openTopicAttention<List>(page, topic))).toEqual([]);

    // The observer revises the invariant both drafts listed. Both related members read one item per kind live, without reloading.
    const reads = [owner, observer].map(page => attentionRead<List>(page, topic, list => mine(list).length === 2));
    workbench(directory, topic, OBSERVER, { ReviseInvariant: { invariant_id: proposed, version: 1, ...invariant(unique, "Keep a tested"), reason: `Tests were added ${unique}` } });
    const [ownerRead, observerRead] = await Promise.all(reads);
    const ofKind = (list: List, kind: string) => {
      const found = mine(list).filter(entry => entry.reason.startsWith(`${kind} draft v1 needs review.`));
      expect(found, kind).toHaveLength(1);
      return found[0];
    };
    // The S-10 read of the same ledger names each draft's part and S-09 row.
    const s10 = await reloadArtifacts<ArtifactsRead>(ownerArtifacts);
    const items: Record<string, Item> = {};
    for (const [kind, anchor] of [["PRD", "artifact-draft-1"], ["UX", "artifact-draft-ux-1"]] as const) {
      const draft = s10.drafts.find(candidate => candidate.kind === kind)!;
      expect(draft.standing).toBe("review_needed");
      expect(draft.impacts).toHaveLength(1);
      expect(draft.impacts![0]).toMatchObject({ part: premisesPart });
      const row = draft.impacts![0].change_topic_version!;
      items[kind] = ofKind(ownerRead.list, kind);
      expect(items[kind]).toMatchObject({
        category: "changes_affecting_me", importance: "normal", reason: draftReviewReason(kind, 1, premisesPart), impact: draftReviewImpact(kind), action: draftReviewAction,
        read: false, announce: true,
        links: [link("Open the draft", anchor, "artifacts"), link("Review the impact", `impact-change-v${row}`, "impact")],
      });
      expect(ofKind(observerRead.list, kind)).toEqual(items[kind]);
    }
    expect(Object.keys(items)).toEqual(["PRD", "UX"]);
    const item = items.PRD;
    const uxItem = items.UX;
    const row = Number(item.links[1].anchor.replace("impact-change-v", ""));
    // The topic title carries the run's unique id: it is the one text of the topic an item names besides its own sentences.
    expect(JSON.stringify(mine(ownerRead.list)).split(topic).join("").split(unique).join("")).not.toMatch(uuid);
    for (const secret of ["Keep a tested rollback path", "Tests were added", "Safety review"]) expect(containsJsonString(mine(ownerRead.list), secret)).toBe(false);
    // The member the topic does not relate reads none, though S-10 shows them the same standing (a fresh read after the change is the fence).
    const consultantArtifacts = await secondPage(consultant);
    await openArtifacts<ArtifactsRead>(consultantArtifacts, topic);
    await expect(artifactDraft(consultantArtifacts, 1)).toContainText("Review needed", live);
    expect(mine(await openTopicAttention<List>(consultant, topic))).toEqual([]);
    await expect.poll(() => attentionText(consultant)).not.toContain("needs review");
    for (const page of [owner, observer]) {
      await openTopicAttention<List>(page, topic);
      await expect(itemByKey(page, item.item_key)).toContainText(item.reason);
      await noSurfaceCodes(page);
      await expect(itemByKey(page, item.item_key).getByRole("link", { name: "Open the draft", exact: true })).toHaveAttribute("href", `/topics/${topic}/artifacts#artifact-draft-1`);
      await noSurfaceCodes(page);
      await expect(itemByKey(page, item.item_key).getByRole("link", { name: "Review the impact", exact: true })).toHaveAttribute("href", `/topics/${topic}/impact#impact-change-v${row}`);
      await noSurfaceCodes(page);
      await expect(itemByKey(page, uxItem.item_key).getByRole("link", { name: "Open the draft", exact: true })).toHaveAttribute("href", `/topics/${topic}/artifacts#artifact-draft-ux-1`);
      await noSurfaceCodes(page);
    }
    // The links open the drafts on S-10 by a router move inside the frame and scroll them into view (a PRD's fragment is its number; another kind's
    // leads with its kind).
    const ownerHome = await secondPage(owner);
    await openTopicAttention<List>(ownerHome, topic);
    await itemByKey(ownerHome, uxItem.item_key).getByRole("link", { name: "Open the draft", exact: true }).click();
    await expect(ownerHome).toHaveURL(new RegExp(`/topics/${topic}/artifacts#artifact-draft-ux-1$`));
    await readyArtifacts(ownerHome);
    await expect(artifactDraftOf(ownerHome, "ux", 1).getByRole("heading", { name: "UX draft v1", exact: true })).toBeInViewport();
    await openTopicAttention<List>(ownerHome, topic);
    await itemByKey(ownerHome, item.item_key).getByRole("link", { name: "Open the draft", exact: true }).click();
    await expect(ownerHome).toHaveURL(new RegExp(`/topics/${topic}/artifacts#artifact-draft-1$`));
    await readyArtifacts(ownerHome);
    await expect(artifactDraft(ownerHome, 1).getByRole("heading", { name: "PRD draft v1", exact: true })).toBeInViewport();

    // Once a day is a setting of the person: the same items exist and are not announced; the setting is restored right after.
    const settings = await openSettings(ownerHome, topic);
    await saveSettings(ownerHome, { ...settings, changes_affecting_me: "daily_summary" });
    restore = () => useSettings(ownerHome, topic, settings);
    const batched = mine(await openTopicAttention<List>(owner, topic));
    expect(batched.map(entry => entry.item_key).sort()).toEqual([item.item_key, uxItem.item_key].sort());
    expect(batched.every(entry => !entry.announce && !entry.read)).toBe(true);
    await restore();
    restore = undefined;

    // A newer draft of one kind ends that kind's item only, then the other's, for both members, live and without a reload; the notifications
    // carry only known kinds.
    await openTopicAttention<List>(owner, topic);
    await openTopicAttention<List>(observer, topic);
    await probe(observer);
    for (const [kind, remaining] of [["prd", ["UX"]], ["ux", []]] as const) {
      const gone = [owner, observer].map(page => attentionRead<List>(page, topic, list => mine(list).length === remaining.length && remaining.every(left => mine(list)[0].reason.startsWith(`${left} draft`))));
      const updated = await updateDraft(ownerArtifacts, 1, kind);
      expect(updated.response.ok(), await updated.response.text()).toBe(true);
      await Promise.all(gone);
    }
    await expect.poll(async () => kinds(observer), live).toContain("artifact");
    await onlyKnownKinds(observer);
    const after = await reloadArtifacts<ArtifactsRead>(ownerArtifacts);
    expect(after.drafts.filter(draft => draft.version === 2).map(draft => [draft.kind, draft.standing]).sort()).toEqual([["PRD", "current"], ["UX", "current"]]);
    for (const page of fixture.pages) expect(mine(await openTopicAttention<List>(page, topic))).toEqual([]);
  } finally {
    await restore?.().catch(() => undefined);
    await fixture.close();
  }
});

test("an export is pending for its exporter alone, a delivered version that changed is one item for the related members, the exporter and the confirmer, and a confirmed re-delivery ends it", async ({ browser }) => {
  test.setTimeout(900_000);
  const { fixture } = await officializedWithPremise(browser, "artifact-attention-delivery");
  const { topic, unique } = fixture;
  const [owner, observer, consultant] = fixture.pages;
  const tag = unique.slice(0, 8);
  try {
    const ownerArtifacts = await secondPage(owner);
    await openArtifacts<ArtifactsRead>(ownerArtifacts, topic);
    const drafted = artifactsRead<ArtifactsRead>(ownerArtifacts, value => value.drafts.length === 1);
    expect((await generatePrd(ownerArtifacts)).response.ok()).toBe(true);
    await drafted;
    const ownerConcepts = await secondPage(owner);
    await openConcepts(ownerConcepts, topic);
    await createConcept(ownerConcepts, { term: `Pilot ${tag}`, text: `A pilot is a bounded trial with every team ${tag}` });
    const observerHandoff = await secondPage(observer);
    await openHandoff<Candidates>(observerHandoff, topic);
    for (const page of fixture.pages) expect(mine(await openTopicAttention<List>(page, topic))).toEqual([]);

    // The observer exports the official record, the draft and the concept: only the exporter is told that the delivery is not recorded.
    const target = `Implementation agent ${tag}`;
    const purpose = `Plan the pilot rollout ${tag}`;
    const items = ["official-1", "prd-1", "concept-1"];
    const pendingRead = attentionRead<List>(observer, topic, list => mine(list).length === 1);
    const exportedRead = handoffRead<Candidates>(observerHandoff, value => value.records_total === 1);
    expect(await exportItems(observerHandoff, items, target, purpose)).toBe(1);
    const pending = only((await pendingRead).list);
    const exported = (await exportedRead).value.records[0];
    expect(pending).toMatchObject({
      category: "changes_affecting_me", importance: "normal", reason: pendingReason(1, exported.context_version), impact: pendingImpact, action: pendingAction, read: false, announce: true,
      links: [link("Record the delivery", "handoff-record-1", "handoff")],
    });
    for (const secret of [target, purpose, "Pilot log"]) expect(containsJsonString(pending, secret)).toBe(false);
    for (const page of [owner, consultant]) expect(mine(await openTopicAttention<List>(page, topic))).toEqual([]);
    await openTopicAttention<List>(observer, topic);
    await expect(itemByKey(observer, pending.item_key).getByRole("link", { name: "Record the delivery", exact: true })).toHaveAttribute("href", `/topics/${topic}/handoff#handoff-record-1`);
    await noSurfaceCodes(observer);

    // The consultant (who is not related) records the delivery for the recipient: nothing is pending any more, live.
    const consultantHandoff = await secondPage(consultant);
    await openHandoff<Candidates>(consultantHandoff, topic);
    const cleared = attentionRead<List>(observer, topic, list => mine(list).length === 0);
    await stateDelivery(consultantHandoff, 1, utcDay(0));
    await cleared;
    for (const page of fixture.pages) expect(mine(await openTopicAttention<List>(page, topic))).toEqual([]);
    await probe(observer);

    // The owner corrects the delivered concept's meaning: the related members, the exporter and the confirmer read one and the same item, live.
    const lists = [owner, observer].map(page => attentionRead<List>(page, topic, changedOnly));
    const comparisonRead = handoffRead<Candidates>(observerHandoff, value => value.records[0]?.comparison?.changes.length === 1);
    await correctMeaning(ownerConcepts, 1, { text: `A pilot is a bounded trial with every team and its exit rule ${tag}`, reason: `The pilot also states its exit rule ${tag}` });
    const [ownerRead, observerRead] = await Promise.all(lists);
    const changed = only(ownerRead.list);
    expect(only(observerRead.list)).toEqual(changed);
    // The records list of the same ledger says the same change.
    const comparison = (await comparisonRead).value.records[0];
    expect(comparison.comparison!.changes.map(change => [change.item_title, change.text])).toEqual([["Concept 1 (1 meanings)", "Concept 1 meaning 1 was corrected from v1 to v2."]]);
    expect(changed).toMatchObject({
      category: "changes_affecting_me", importance: "normal", reason: deliveredChangedReason(1, utcDay(0), changedLabels(comparison)), impact: deliveredChangedImpact,
      action: deliveredChangedAction, read: false, announce: true, links: [link("Open the delivery record", "handoff-record-1", "handoff")],
    });
    expect(changed.reason).toBe(deliveredChangedReason(1, utcDay(0), "Concept 1 (1 meanings)"));
    for (const secret of [target, purpose, `A pilot is a bounded trial with every team`, "exit rule"]) expect(containsJsonString(changed, secret)).toBe(false);
    expect(only(await openTopicAttention<List>(consultant, topic))).toEqual(changed);
    // The change recorded no delivery, no export and no link, and added no notification kind.
    await expect.poll(async () => kinds(observer), live).toContain("concept");
    expect(await kinds(observer)).not.toContain("delivery");
    await onlyKnownKinds(observer);
    const home = await secondPage(owner);
    await openTopicAttention<List>(home, topic);
    await itemByKey(home, changed.item_key).getByRole("link", { name: "Open the delivery record", exact: true }).click();
    await expect(home).toHaveURL(new RegExp(`/topics/${topic}/handoff#handoff-record-1$`));
    await readyHandoff(home);
    await expect(handoffRecord(home, 1)).toBeInViewport();

    // The observer re-delivers the current items: Export 2 is pending with its own sentence while Export 1 keeps its item; stating Export 2's
    // delivery ends both, live (Export 2 carries the corrected meaning, so it has no change of its own).
    await openHandoff<Candidates>(observerHandoff, topic);
    await prepareButton(observerHandoff, 1).click();
    const twoItems = attentionRead<List>(observer, topic, list => mine(list).length === 2);
    const secondRead = handoffRead<Candidates>(observerHandoff, value => value.records_total === 2);
    expect(await exportItems(observerHandoff, items, target, purpose, true)).toBe(2);
    const both = (await twoItems).list;
    const second = (await secondRead).value.records[0];
    expect(second.export).toBe(2);
    expect(reasonsOf(both)).toEqual([changed.reason, pendingReason(2, second.context_version, 1)].sort());
    expect(mine(both).find(entry => entry.reason === changed.reason)!.item_key).toBe(changed.item_key);
    const settled = [owner, observer].map(page => attentionRead<List>(page, topic, list => mine(list).length === 0));
    await stateDelivery(observerHandoff, 2, utcDay(0));
    await Promise.all(settled);
    await expect(handoffRecordPart(observerHandoff, 2, "status")).toContainText("Delivered on", live);
    for (const page of fixture.pages) expect(mine(await openTopicAttention<List>(page, topic))).toEqual([]);
  } finally {
    await fixture.close();
  }
});

test("a withdrawn source leaves the draft without an item and the delivered item without any title, the list links the record from S-01, and a removed member reads nothing", async ({ browser }) => {
  test.setTimeout(900_000);
  const { fixture, claims } = await officializedWithPremise(browser, "artifact-attention-withdrawn");
  const { topic, directory, unique } = fixture;
  const [owner, observer, consultant] = fixture.pages;
  const tag = unique.slice(0, 8);
  try {
    const ownerArtifacts = await secondPage(owner);
    await openArtifacts<ArtifactsRead>(ownerArtifacts, topic);
    const drafted = artifactsRead<ArtifactsRead>(ownerArtifacts, value => value.drafts.length === 1);
    expect((await generatePrd(ownerArtifacts)).response.ok()).toBe(true);
    await drafted;

    // The consultant exports the official record and the draft: only the exporter is told that the delivery is not recorded (on the overview's list).
    await goToArea(consultant, "overview");
    const consultantHandoff = await secondPage(consultant);
    await openHandoff<Candidates>(consultantHandoff, topic);
    const target = `Implementation agent ${tag}`;
    const purpose = `Plan the pilot rollout ${tag}`;
    const pendingRead = attentionRead<List>(consultant, topic, list => mine(list).length === 1);
    expect(await exportItems(consultantHandoff, ["official-1", "prd-1"], target, purpose)).toBe(1);
    const pending = only((await pendingRead).list);
    expect(pending.links).toEqual([link("Record the delivery", "handoff-record-1", "handoff")]);
    for (const page of [owner, observer]) expect(mine(await openTopicAttention<List>(page, topic))).toEqual([]);

    // The premise chain's evidence material is withdrawn: the draft's source is unavailable, so neither related member has a draft item.
    workbench(directory, topic, OWNER, { WithdrawMaterial: { material_id: claims.material, reason: `The pilot log was withdrawn ${tag}` } });
    await openArtifacts<ArtifactsRead>(observer, topic);
    await expect(artifactDraft(observer, 1)).toContainText("Source unavailable; draft cannot be displayed.", cliLive);
    for (const page of [owner, observer]) {
      const list = await openTopicAttention<List>(page, topic);
      expect(mine(list)).toEqual([]);
      expect(containsJsonString(list, claims.text.material)).toBe(false);
    }

    // The consultant records the delivery after the withdrawal: the delivered version no longer matches, for the related members and for the
    // exporter, who is also the confirmer, in the labels S-10's own comparison names, with no title of the withdrawn source.
    const changedReads = [owner, observer, consultant].map(page => attentionRead<List>(page, topic, changedOnly));
    const comparisonRead = handoffRead<Candidates>(consultantHandoff, value => (value.records[0]?.comparison?.changes.length ?? 0) > 0);
    await stateDelivery(consultantHandoff, 1, utcDay(0));
    const lists = await Promise.all(changedReads);
    const record1 = (await comparisonRead).value.records[0];
    expect(record1.comparison!.unavailable).toBeUndefined();
    const labels = changedLabels(record1);
    expect(labels).toBe("Official record v1, PRD draft v1");
    const changed = only(lists[0].list);
    expect(changed.reason).toBe(deliveredChangedReason(1, utcDay(0), labels));
    expect(changed.links).toEqual([link("Open the delivery record", "handoff-record-1", "handoff")]);
    for (const response of lists) {
      expect(only(response.list)).toEqual(changed);
      for (const secret of [claims.text.material, target, purpose]) expect(response.text).not.toContain(secret);
    }
    await expect.poll(() => attentionText(consultant)).toContain(changed.reason);
    await expect.poll(() => attentionText(consultant)).not.toContain(claims.text.material);
    // The S-01 list links the same record from the home screen.
    const home = attentionRead<List>(owner, null, () => true);
    await owner.goto(routes.home());
    expect((await home).list.items.filter(item => item.topic_id === topic).map(item => item.item_key)).toContain(changed.item_key);
    await expect(itemByKey(owner, changed.item_key).getByRole("link", { name: "Open the delivery record", exact: true })).toHaveAttribute("href", `/topics/${topic}/handoff#handoff-record-1`);
    await noSurfaceCodes(owner);

    // The consultant is removed from the topic: the same `not found` as for a topic that never existed, no item on S-01 and none on S-02; the
    // related members keep the item.
    const outside = seedTopicAccounts(directory, `artifact-attention-outside-${unique}`, {
      owner: OWNER, title: `Attention outside ${unique}`, purpose: "Give the owner an account lookup", members: [], related: [{ handle: OWNER, reason: `Owns the outside topic ${unique}` }],
    });
    const scoped = attentionRead<List>(consultant, topic, () => true);
    await consultant.goto(routes.topic(topic));
    const { request } = await scoped;
    run(["admin", "topic-member", "remove", "--topic", topic, "--actor-id", outside.accountId(OWNER), "--member-handle", CONSULTANT]);
    await consultant.reload();
    await expect(topicRefused(consultant)).toBeVisible(cliLive);
    const body = request.postDataJSON();
    const denied = await replay(consultant, request, body);
    expect(denied.ok).toBe(false);
    expectUnknownTarget(denied.text);
    expect(await replay(consultant, request, { ...body, topic_id: randomUUID() })).toEqual(denied);
    for (const secret of [labels, pending.reason, changed.reason]) expect(denied.text).not.toContain(secret);
    const global = attentionRead<List>(consultant, null, () => true);
    await consultant.goto(routes.home());
    expect((await global).list.items.filter(item => item.topic_id === topic)).toEqual([]);
    for (const page of [owner, observer]) expect(only(await openTopicAttention<List>(page, topic))).toEqual(changed);
  } finally {
    await fixture.close();
  }
});
