import { mkdtempSync, rmSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { randomUUID } from "node:crypto";
import { expect, test } from "@playwright/test";
import type { Browser, Locator, Page, Request, Response } from "@playwright/test";
import {
  noSurfaceCodes, announced, answeredAttentionRequests, applicationNotifications, attention, attentionHrefs, attentionItems, attentionKeys, attentionRead, attentionReadsOf, attentionText, captureSources, cliLive, commandId, contextHeader, expectAttentionOrder, expectExperienceFloor,
  expectNextStep, failNextRequest, failRequestsUntil, feedbackMessage, followAttentionRequests, formOpener, formUnconfirmedEdited, goToArea, holdAttentionRead, holdNextResponse, impactActions, impactAttention, impactChange,
  impactRead, itemByKey, itemLines, itemParts, loseNextResponse, mainContent, markRead, memberSections, nextStep, noLeaks, officialTopic, openHome, openOfficialView, openSession,
  openTopic, openTopicAttention, pin, questionInput, reachesImpact, readAgainButton, ready, recordAnnouncements, redoAction, refusedTopicRead, primaryActionOf,
  reportDefaultViewBudget, plantedSurfaces, recordAnchor, routes, run, scanPolicy, seedTopic, signIn, surfacesOf, urlLine, uuid, uuids, workbench, workbenchRoot, reconsiderationReason,
} from "./support";
import type { AttentionItemRead, AttentionListRead, Settings, Surfaces } from "./support";

// The one attention-list component (crates/web/src/attention.rs) on the home (S-01), the topic overview (S-02: one list, its first item the next
// step) and the impact area (S-09), with the topic frame's attention read and read marks; sentences from crates/web/src/i18n/en.rs, items and
// their sentences from the server (crates/application/src/services/attention/items.rs), in the server's one order.
const OWNER = "tracer_owner";
const OBSERVER = "tracer_observer";
const CONSULTANT = "tracer_consultant";
for (const name of ["IDEAPOT_CLI", "TRACER_OWNER_PASSWORD", "TRACER_OBSERVER_PASSWORD", "TRACER_CONSULTANT_PASSWORD"]) {
  if (!process.env[name]) throw new Error("Set IDEAPOT_CLI and all three TRACER account passwords");
}

const understandingReason = "The topic changed after your understanding check at Topic v";
const disputeReason = `A claim by ${OBSERVER} disputes another claim.`;
const ownerDisputeReason = `A claim by ${OWNER} disputes another claim.`;
const reviewReason = "Evidence you cited changed after you recorded this claim.";
const categoryLabels: Record<string, string> = {
  expert_requests: "Expert requests", changes_affecting_me: "Changes that affect you", dissent_and_premises: "Dissent and conditional premises",
};
const since = /^Since -?\d{4,}-\d{2}-\d{2} \d{2}:\d{2}:\d{2} UTC$/;
const markedLine = "Marked as read.";
const failedLine = "Could not mark as read. Try again.";

type ImpactReviewRead = { topic_version: number; changes: { topic_version: number }[] };

type SurfacesFixture = {
  directory: string; unique: string; topic: string; ownerId: string; title: string; pages: Page[];
  /** The observer's two claims (the disputed one cites the public material) and the material. */
  claims: { cited: string; disputing: string }; material: string;
  /** The topic version of the material revision: the one change row, which opened reconsideration 1. */
  t: number;
  /**
   * The observer's items: the change made their understanding check not current, opened the reconsideration and asks them to review the
   * claim that cites the changed material; the dispute came before.
   */
  items: { understanding: AttentionItemRead; reconsideration: AttentionItemRead; review: AttentionItemRead; dispute: AttentionItemRead };
  /**
   * The keys of the observer's attention read that brought the dispute, before the change. The frame may have dropped that answer for a later
   * read (a live change restarts the read under way); then the dispute is new to the frame with the change, and older than every item of it.
   */
  seenBefore: Set<string>;
  /** The observer's attention read that brought the change's items onto the impact area. */
  revised: AttentionListRead;
  /** The observer's impact area was neither reloaded nor left since the revision. */
  stayed: () => Promise<void>;
  /** The owner records a claim disputing the observer's cited claim (a new item for every member but the owner, announced at once); returns its id. */
  ownerDispute: () => string;
  close: () => Promise<void>;
};

/** The one item of `list` whose reason `matches`. */
function itemOf(list: AttentionListRead, matches: (reason: string) => boolean): AttentionItemRead {
  const found = list.items.filter(item => matches(item.reason));
  expect(found, JSON.stringify(list.items.map(item => item.reason))).toHaveLength(1);
  return found[0];
}

/**
 * Takes a topic to official version 1 (`officialTopic`: owner and observer related and aligned, the consultant a member who is not; every page
 * ends on the impact area, whose first visit started the frame's attention read) and waits until the observer's frame has drawn that read, then
 * records a public material, the observer's verified claim citing it and the observer's second claim, which the owner relates as disputing it (an
 * item every member but the relation's recorder gets, linked only to the two claims: it does not reach the impact area), and the owner revises the
 * material: one change row at Topic v`t`, which opens reconsideration 1. Every page records its attention announcements.
 */
async function surfacesFixture(browser: Browser, label: string): Promise<SurfacesFixture> {
  const directory = mkdtempSync(join(tmpdir(), `ideapot-${label}-`));
  const contexts = await Promise.all([0, 1, 2].map(() => browser.newContext()));
  const close = async () => {
    await Promise.all(contexts.map(context => context.close()));
    rmSync(directory, { recursive: true, force: true });
  };
  try {
    for (const context of contexts) await context.addInitScript(recordAnnouncements);
    const pages = await Promise.all(contexts.map(context => context.newPage()));
    const observer = pages[1];
    const unique = randomUUID();
    const tag = unique.slice(0, 8);
    const official = await officialTopic(directory, unique, pages);
    const { topic } = official;
    // A frame announces only what a read after the first one it applies brings (`announce` in crates/web/src/attention.rs), and every live
    // change restarts the read under way, dropping an answer already on its way: without this wait a burst of the writes below can leave the
    // frame with no applied read until one that already holds the change, which then announces nothing.
    await attentionText(observer);
    const as = (handle: string, action: unknown) => workbench(directory, topic, handle, action).target_id;
    const materialTitle = `Pilot log ${tag}`;
    const material = as(OWNER, { RegisterMaterial: { filename: "pilot-log.md", title: materialTitle, body: `# ${materialTitle}`, audience: "Topic members", original_location: null, source_revision: null, authored_at_micros: null } });
    const cited = as(OBSERVER, { RecordClaim: { body: `Pilot covers two teams ${tag}`, form: "Claim", state: "Verified fact", evidence: [{ material_id: material, version: 1 }], condition: null, scope: null, review_result: `The pilot log lists two teams ${tag}` } });
    const disputing = as(OBSERVER, { RecordClaim: { body: `Only one team joins the pilot ${tag}`, form: "Claim", state: "Uncertainty", evidence: [], condition: null, scope: null, review_result: null } });
    // The observer's frame reads the dispute live on the impact area: it is known before the change.
    const disputed = attentionRead<AttentionListRead>(observer, topic, list => list.items.some(item => item.reason === disputeReason), cliLive.timeout);
    as(OWNER, { RelateClaim: { claim_id: disputing, related_claim_id: cited, kind: "Disputes" } });
    const disputedList = (await disputed).list;
    const dispute = itemOf(disputedList, reason => reason === disputeReason);
    expect(dispute.links).toEqual([{ label: "Open the disputing claim", anchor: `claim-${disputing}` }, { label: "Open the disputed claim", anchor: `claim-${cited}` }]);

    const stayed = await pin(observer);
    const changed = impactRead<ImpactReviewRead>(observer, value => value.changes.length === 1, cliLive.timeout);
    const revisedRead = attentionRead<AttentionListRead>(observer, topic, list => [reconsiderationReason, reviewReason].every(reason => list.items.some(item => item.reason === reason))
      && list.items.some(item => item.reason.startsWith(understandingReason)), cliLive.timeout);
    // The owner's read after the revision (it brings the owner the reconsideration) holds no item for the dispute the owner recorded.
    const ownerRevisedRead = attentionRead<AttentionListRead>(pages[0], topic, list => list.items.some(item => item.reason === reconsiderationReason), cliLive.timeout);
    as(OWNER, { ReviseMaterial: { material_id: material, version: 1, filename: "pilot-log.md", body: `# ${materialTitle} v2`, reason: `Second team dropped ${tag}` } });
    const impact = (await changed).value;
    const t = impact.changes[0].topic_version;
    const revised = (await revisedRead).list;
    expect((await ownerRevisedRead).list.items.map(item => item.reason)).not.toContain(disputeReason);
    const understanding = itemOf(revised, reason => reason.startsWith(understandingReason));
    const reconsideration = itemOf(revised, reason => reason === reconsiderationReason);
    expect(understanding).toMatchObject({
      category: "changes_affecting_me", importance: "normal", action: `Check your understanding again at Topic v${impact.topic_version}.`, read: false,
      links: [{ label: "Open understanding and stance", anchor: "understanding" }, { label: "Review the impact", anchor: `impact-change-v${t}`, screen: "impact" }],
    });
    expect(reconsideration).toMatchObject({
      category: "dissent_and_premises", importance: "high", read: false,
      action: "Review the causes, then confirm that no change is needed or state your position on the decision again.",
      links: [{ label: "Open decision and consensus", anchor: "decision" }, { label: "Review the impact", anchor: `impact-change-v${t}`, screen: "impact" }],
    });
    const review = itemOf(revised, reason => reason === reviewReason);
    expect(review).toMatchObject({
      category: "changes_affecting_me", importance: "normal", read: false, action: "Review your claim.",
      links: [{ label: "Open your claim", anchor: `claim-${cited}` }, { label: "Review the impact", anchor: `impact-change-v${t}`, screen: "impact" }],
    });
    expect(itemOf(revised, reason => reason === disputeReason).item_key).toBe(dispute.item_key);
    let disputes = 0;
    const ownerDispute = () => {
      const claim = as(OWNER, { RecordClaim: { body: `The pilot needs a third team ${tag} ${++disputes}`, form: "Claim", state: "Uncertainty", evidence: [], condition: null, scope: null, review_result: null } });
      as(OWNER, { RelateClaim: { claim_id: claim, related_claim_id: cited, kind: "Disputes" } });
      return claim;
    };
    return {
      directory, unique, topic, ownerId: official.ownerId, title: `Executions ${unique}`, pages, claims: { cited, disputing }, material, t,
      items: { understanding, reconsideration, review, dispute }, seenBefore: new Set(disputedList.items.map(item => item.item_key)), revised, stayed,
      ownerDispute, close,
    };
  } catch (error) {
    await close();
    throw error;
  }
}

/** The address of a claim of the topic, as an attention link and a change row name it: by the claim's pseudonym, never its identifier (AD-8). */
const claimHref = (topic: string, claim: string) => `${routes.evidence(topic)}#${recordAnchor("claim", claim)}`;

/**
 * `seen` names no record but the topic (and `others`, identifiers of other topics the viewer may see), with no address exempted: each of
 * `hrefs` is there as a link in the markup and the tree and carries no identifier but the topic's, and the former link address of each of
 * `records` (the `claim-`/`material-` fragment with the identifier the removed exemption used to hide), planted into the markup, the tree or
 * the title, is caught by the same scan configuration the page is held to.
 */
function onlyTopicAndTheseLinks(seen: Surfaces, unique: string, topic: string, hrefs: string[], records: { kind: "claim" | "material"; id: string }[], others: string[] = []) {
  const scan = scanPolicy(unique, topic, [], others);
  for (const href of hrefs) {
    expect(seen.html).toContain(`href="${href}"`);
    expect(seen.tree.split("\n").some(line => urlLine(line, href))).toBe(true);
    expect(href.replace(topic, "")).not.toMatch(uuid);
  }
  for (const { kind, id } of records) {
    for (const planted of plantedSurfaces(seen, `${routes.evidence(topic)}#${kind}-${id}`)) {
      expect(() => scan(planted), "positive control: the former link address is caught").toThrow();
    }
  }
  scan(seen);
}

/** The computed colour, weight and background of one line of an item. */
const look = (line: Locator) => line.evaluate(element => {
  const style = getComputedStyle(element);
  return { color: style.color, weight: style.fontWeight, background: style.backgroundColor };
});

/** The item's parts are drawn top to bottom in their DOM order: the next step's mark, the lines, the links, the next step's guidance. */
async function linesInOrder(item: Locator) {
  await expect(item.getByRole("link").first()).toBeVisible();
  const tops = await itemParts(item).evaluateAll(parts => parts.map(part => part.getBoundingClientRect().top));
  expect(tops.length).toBeGreaterThan(1);
  for (let index = 1; index < tops.length; index++) expect(tops[index], `part ${index} below part ${index - 1}`).toBeGreaterThan(tops[index - 1]);
}

/** Counts the read-mark POSTs the page sends from now on. */
function countMarks(page: Page): () => number {
  let posts = 0;
  page.on("request", (request: Request) => {
    if (request.method() === "POST" && request.url().includes("mark_attention_read")) posts++;
  });
  return () => posts;
}

test("the same change reads alike on the home, the overview and the impact area, reaches the same places, and is absent for a member who cannot see the topic", async ({ browser }, testInfo) => {
  test.setTimeout(600_000);
  const fixture = await surfacesFixture(browser, "attention-surfaces-alike");
  try {
    const [, observer, consultant] = fixture.pages;
    const { topic, unique, t, title, material } = fixture;
    const { understanding, reconsideration, dispute } = fixture.items;
    const { cited, disputing } = fixture.claims;
    const changeKeys = [understanding.item_key, reconsideration.item_key];
    const absolute = (path: string) => new URL(path, observer.url()).href;
    const impactRow = absolute(`${routes.impact(topic)}#impact-change-v${t}`);
    const destinations: Record<string, [string, string][]> = {
      [understanding.item_key]: [["Open understanding and stance", absolute(routes.understanding(topic))], ["Review the impact", impactRow]],
      [reconsideration.item_key]: [["Open decision and consensus", absolute(routes.decision(topic))], ["Review the impact", impactRow]],
    };

    // Live on the observer's impact area, without a reload: the change's two items, in the server's order of the items that reach it, and the
    // announcement of the newest one to be announced; the dispute does not reach the impact area.
    const onImpact = (key: string) => impactActions(observer).and(itemByKey(observer, key));
    for (const key of changeKeys) await expect(onImpact(key)).toHaveCount(1, cliLive);
    await fixture.stayed();
    const reaching = fixture.revised.items.filter(reachesImpact);
    expect(reaching.map(item => item.item_key)).toEqual(expect.arrayContaining(changeKeys));
    expect(reaching.map(item => item.item_key)).not.toContain(dispute.item_key);
    await expect.poll(() => impactActions(observer).evaluateAll(items => items.map(item => item.getAttribute("data-item-key")))).toEqual(reaching.map(item => item.item_key));
    await expect(itemByKey(observer, dispute.item_key)).toHaveCount(0);
    // The announcement is the newest of every item this read brought that the frame had not seen and that is announced at once (ties: the
    // smaller key), as `announce` in crates/web/src/attention.rs picks it.
    const immediate = (item: AttentionItemRead) =>
      item.category === "dissent_and_premises" || fixture.revised.settings[item.category as keyof Settings] === "immediate";
    const fresh = fixture.revised.items.filter(item => !fixture.seenBefore.has(item.item_key) && item.announce && immediate(item));
    expect(fresh.map(item => item.item_key)).toEqual(expect.arrayContaining([reconsideration.item_key]));
    const newest = [...fresh].sort((a, b) => b.since_micros - a.since_micros || (a.item_key < b.item_key ? -1 : 1))[0];
    await expect.poll(() => announced(observer)).toContain(`New for you: ${categoryLabels[newest.category]} — ${newest.reason}`);
    const lines: Record<string, string[]> = {};
    for (const item of [understanding, reconsideration]) {
      const shown = await onImpact(item.item_key).locator("p").allInnerTexts();
      expect(shown.slice(0, 4)).toEqual([
        `${item.importance === "high" ? "Important" : "Normal"} · ${categoryLabels[item.category]}`, `Reason: ${item.reason}`, `Impact: ${item.impact}`, `Needed action: ${item.action}`,
      ]);
      expect(shown.at(-2)).toMatch(since);
      expect(shown.at(-1)).toBe("Unread");
      lines[item.item_key] = shown;
      expect(await attentionHrefs(onImpact(item.item_key))).toEqual(destinations[item.item_key]);
      // On the impact area itself the S-09 row is a link on the same page.
      await expect(onImpact(item.item_key).getByRole("link", { name: "Review the impact", exact: true })).toHaveAttribute("href", `#impact-change-v${t}`);
    }
    const impactPrimary = onImpact(understanding.item_key).getByRole("link", { name: "Open understanding and stance", exact: true });
    await expectExperienceFloor(attention(observer), { present: [impactPrimary, onImpact(understanding.item_key).getByRole("button", { name: "Mark as read", exact: true })] });
    // AD-8: the impact area names no record but the topic apart from the change row's links to the cited claim and the material.
    onlyTopicAndTheseLinks(await surfacesOf(observer), unique, topic, [claimHref(topic, cited), `${routes.evidence(topic)}#${recordAnchor("material", material)}`], [{ kind: "claim", id: cited }, { kind: "material", id: material }]);

    // The home: the same lines with the topic's title, the same places; the dispute is listed here (positive control). The home also lists the
    // account's other topics and their items: their identifiers are collected from the reads that brought them (the topic list, and the home
    // attention read without this topic's items), and this topic's records are kept out of them.
    const others = new Set<string>();
    let topicLists = 0;
    const collect = async (response: Response) => {
      if (!response.ok() || !response.url().includes("list_topics_reflected")) return;
      const body = await response.json().catch(() => null);
      if (body?.status !== "ready") return;
      for (const id of JSON.stringify(body.value).match(uuids) ?? []) others.add(id.toLowerCase());
      topicLists++;
    };
    observer.on("response", collect);
    const homeRead = attentionRead<AttentionListRead>(observer, null, list => [...changeKeys, dispute.item_key].every(key => list.items.some(item => item.item_key === key)));
    await openHome(observer);
    const homeList = (await homeRead).list;
    await expect.poll(() => topicLists).toBeGreaterThan(0);
    observer.off("response", collect);
    for (const id of JSON.stringify(homeList.items.filter(item => item.topic_id !== topic)).match(uuids) ?? []) others.add(id.toLowerCase());
    others.delete(topic);
    for (const own of [cited, disputing, material]) expect(others.has(own), `${own} is this topic's record`).toBe(false);
    for (const key of changeKeys) {
      await expect(itemByKey(observer, key).locator("p")).toHaveText([lines[key][0], `Topic: ${title}`, ...lines[key].slice(1)]);
      expect(await attentionHrefs(itemByKey(observer, key))).toEqual(destinations[key]);
    }
    await expect(itemByKey(observer, dispute.item_key)).toHaveCount(1);
    // One order across the home's topics (12.25 S2): the viewer's own re-checks first, then Important before Normal, the newest, the key; the
    // home draws the read in that order.
    expectAttentionOrder(homeList.items);
    await expect.poll(() => attentionKeys(observer)).toEqual(homeList.items.map(item => item.item_key));
    const homePrimary = itemByKey(observer, understanding.item_key).getByRole("link", { name: "Open understanding and stance", exact: true });
    await expectExperienceFloor(attention(observer), {
      present: [homePrimary, itemByKey(observer, understanding.item_key).getByRole("button", { name: "Mark as read", exact: true }), attention(observer).getByRole("button", { name: "Mark all as read", exact: true })],
    });
    await reportDefaultViewBudget(observer, testInfo, "home", primaryActionOf(observer, "home"));
    // AD-8: the whole home names no record of this topic but the dispute's two claim links.
    onlyTopicAndTheseLinks(await surfacesOf(observer), unique, topic, [claimHref(topic, disputing), claimHref(topic, cited)], [{ kind: "claim", id: disputing }, { kind: "claim", id: cited }], [...others]);

    // The overview: one list in the server's order, the home's items of this topic in the same order (12.25 S3). The observer's own re-checks
    // (understanding and statement, the same change's time, so the key decides between them) lead it, before the Important reconsideration and
    // dispute (S2); the first is the next step; the same lines and places.
    const overview = await openTopicAttention<AttentionListRead>(observer, topic);
    await noSurfaceCodes(observer);
    expectAttentionOrder(overview.items);
    const first = overview.items[0];
    expect(first.action).toMatch(redoAction);
    const at = (key: string) => overview.items.findIndex(item => item.item_key === key);
    for (const later of [reconsideration.item_key, dispute.item_key]) expect(at(understanding.item_key)).toBeLessThan(at(later));
    expect(overview.items.map(item => item.item_key)).toEqual(homeList.items.filter(item => item.topic_id === topic).map(item => item.item_key));
    await expect.poll(() => attentionKeys(observer)).toEqual(overview.items.map(item => item.item_key));
    await expectNextStep(observer, first.item_key);
    for (const key of changeKeys) {
      await expect(itemLines(itemByKey(observer, key))).toHaveText(lines[key]);
      expect(await attentionHrefs(itemByKey(observer, key))).toEqual(destinations[key]);
    }
    await expect(attentionItems(observer).and(itemByKey(observer, dispute.item_key))).toHaveCount(1);
    const nextMark = nextStep(observer).getByRole("button", { name: "Mark as read", exact: true });
    await expectExperienceFloor(nextStep(observer), { present: [nextStep(observer).getByRole("link", { name: first.links[0].label, exact: true }), nextMark] });
    await expectExperienceFloor(attention(observer), {
      present: [
        itemByKey(observer, reconsideration.item_key).getByRole("link", { name: "Open decision and consensus", exact: true }),
        itemByKey(observer, reconsideration.item_key).getByRole("button", { name: "Mark as read", exact: true }),
        attention(observer).getByRole("button", { name: "Mark all as read", exact: true }),
        attention(observer).getByRole("link", { name: "Notification settings", exact: true }),
      ],
    });
    onlyTopicAndTheseLinks(await surfacesOf(observer), unique, topic, [claimHref(topic, disputing), claimHref(topic, cited)], [{ kind: "claim", id: disputing }, { kind: "claim", id: cited }]);

    // The impact area of this document, from the frame's read: the same lines and places.
    await goToArea(observer, "impact");
    for (const key of changeKeys) {
      await expect(onImpact(key).locator("p")).toHaveText(lines[key]);
      expect(await attentionHrefs(onImpact(key))).toEqual(destinations[key]);
    }
    await expect(itemByKey(observer, dispute.item_key)).toHaveCount(0);

    // Under the Official view the list (its next step first) and the impact area's items stay; a claim link turns the exploration view on.
    await goToArea(observer, "overview");
    await openOfficialView(observer);
    await expect(contextHeader(observer).getByRole("button", { name: "Official view", exact: true })).toHaveAttribute("aria-pressed", "true");
    await expectNextStep(observer, first.item_key);
    for (const key of [reconsideration.item_key, dispute.item_key]) await expect(attentionItems(observer).and(itemByKey(observer, key))).toBeVisible();
    await goToArea(observer, "impact");
    for (const key of changeKeys) await expect(onImpact(key)).toBeVisible();
    await goToArea(observer, "overview");
    await itemByKey(observer, dispute.item_key).getByRole("link", { name: "Open the disputing claim", exact: true }).click();
    await observer.waitForURL(url => url.pathname === routes.evidence(topic) && url.hash === `#${recordAnchor("claim", disputing)}`);
    await ready(observer);
    await expect(contextHeader(observer).getByRole("button", { name: "Exploration view", exact: true })).toHaveAttribute("aria-pressed", "true");
    await expect(observer.locator(`[id="${recordAnchor("claim", disputing)}"]`)).toBeInViewport();

    // The consultant is not related: neither of the change's items, on the overview or on the impact area, which says nothing needs the
    // consultant here while it shows the same change row; the dispute is the consultant's too (positive control).
    const consultantList = await openTopicAttention<AttentionListRead>(consultant, topic);
    await noSurfaceCodes(consultant);
    expect(consultantList.items.map(item => item.item_key)).toContain(dispute.item_key);
    for (const key of changeKeys) {
      expect(consultantList.items.map(item => item.item_key)).not.toContain(key);
      await expect(itemByKey(consultant, key)).toHaveCount(0);
    }
    await expect(itemByKey(consultant, dispute.item_key)).toHaveCount(1);
    await goToArea(consultant, "impact");
    await expect(impactAttention(consultant).getByText("Nothing here needs your action.", { exact: true })).toBeVisible();
    await expect(impactChange(consultant, t)).toBeVisible();
    for (const key of [...changeKeys, dispute.item_key]) await expect(itemByKey(consultant, key)).toHaveCount(0);

    // Removed from the topic, the consultant has none of its items on the home and the frame's one refusal screen on the overview and the impact area.
    run(["admin", "topic-member", "remove", "--topic", topic, "--actor-id", fixture.ownerId, "--member-handle", CONSULTANT]);
    const removedHome = attentionRead<AttentionListRead>(consultant, null, () => true);
    await openHome(consultant);
    expect((await removedHome).list.items.filter(item => item.topic_id === topic)).toEqual([]);
    await expect(itemByKey(consultant, dispute.item_key)).toHaveCount(0);
    await noLeaks(consultant, [title, topic, dispute.item_key, cited, disputing]);
    for (const path of [routes.topic(topic), routes.impact(topic)]) {
      await refusedTopicRead(consultant, path, topic);
      await expect(attention(consultant)).toHaveCount(0);
      await noLeaks(consultant, [title, dispute.item_key]);
    }
  } finally {
    await fixture.close();
  }
});

test("read marks and importance never read as agreement or alignment, and a mark made on the impact area holds everywhere", async ({ browser }) => {
  test.setTimeout(600_000);
  const fixture = await surfacesFixture(browser, "attention-surfaces-marks");
  try {
    const observer = fixture.pages[1];
    const { topic } = fixture;
    const { understanding, reconsideration, review, dispute } = fixture.items;

    // S-07 and S-08 as the observer sees them before any mark.
    const sections = await memberSections(observer, topic);

    // The impact area's first visit in this document shows the frame's read; the mark's outcome is the impact part's own line, focused.
    const listed = attentionRead<AttentionListRead>(observer, topic, list => list.items.some(item => item.item_key === understanding.item_key));
    await goToArea(observer, "impact");
    await listed;
    await markRead(observer, topic, understanding.item_key);
    const impactOutcome = impactAttention(observer).locator("#impact-attention-mark-outcome");
    await expect(impactOutcome).toHaveText(markedLine);
    await expect(impactOutcome).toBeFocused();

    // The overview and the home show it read, without the button.
    const overview = await openTopicAttention<AttentionListRead>(observer, topic);
    await noSurfaceCodes(observer);
    expect(overview.items.find(item => item.item_key === understanding.item_key)?.read).toBe(true);
    await expect(itemLines(itemByKey(observer, understanding.item_key)).last()).toHaveText("Read");
    await expect(itemByKey(observer, understanding.item_key).getByRole("button", { name: "Mark as read", exact: true })).toHaveCount(0);
    const homeRead = attentionRead<AttentionListRead>(observer, null, list => list.items.some(item => item.item_key === understanding.item_key && item.read));
    await openHome(observer);
    await homeRead;
    await expect(itemLines(itemByKey(observer, understanding.item_key)).last()).toHaveText("Read");
    await expect(itemByKey(observer, understanding.item_key).getByRole("button", { name: "Mark as read", exact: true })).toHaveCount(0);
    // A read mark records nothing on S-07 or S-08.
    expect(await memberSections(observer, topic)).toEqual(sections);

    // Read and Unread, Important and Normal differ only in their words: the same colour, weight and background, the state in the colour of the
    // Since line; no symbol and no feedback message in an item.
    const marked = await openTopicAttention<AttentionListRead>(observer, topic);
    await noSurfaceCodes(observer);
    const readItem = itemByKey(observer, understanding.item_key);
    const unreadItem = itemByKey(observer, dispute.item_key);
    await expect(readItem).toHaveAttribute("data-read", "true");
    await expect(unreadItem).toHaveAttribute("data-read", "false");
    await expect(itemLines(readItem).last()).toHaveText("Read");
    await expect(itemLines(unreadItem).last()).toHaveText("Unread");
    expect(await look(itemLines(readItem).last())).toEqual(await look(itemLines(unreadItem).last()));
    expect((await look(itemLines(unreadItem).last())).color).toBe((await look(itemLines(unreadItem).filter({ hasText: since }))).color);
    expect([understanding.importance, dispute.importance, reconsideration.importance]).toEqual(["normal", "high", "high"]);
    await expect(readItem).toHaveAttribute("data-importance", "normal");
    await expect(unreadItem).toHaveAttribute("data-importance", "high");
    await expect(itemLines(readItem).first()).toHaveText("Normal · Changes that affect you");
    await expect(itemLines(unreadItem).first()).toHaveText("Important · Dissent and conditional premises");
    expect(await look(itemLines(readItem).first())).toEqual(await look(itemLines(unreadItem).first()));
    for (const key of [understanding.item_key, dispute.item_key, reconsideration.item_key]) {
      await expect(itemByKey(observer, key)).toBeVisible();
      await expect(itemByKey(observer, key).locator('[aria-hidden="true"]')).toHaveCount(0);
      await expect(feedbackMessage(itemByKey(observer, key))).toHaveCount(0);
    }

    // The observer's own re-checks lead the list and the first is the next step. Both share the change's time, so the key decides which leads:
    // the re-check of understanding was marked read on the impact area above (no `Mark as read`), the statement's re-check never was. A mark
    // that never reaches the server is said by the list's one outcome line (the next step, the list's first item, has none of its own), and the
    // button stays; pressed again, the same request is sent and recorded.
    const first = marked.items[0];
    expect(first.action).toMatch(redoAction);
    await expectNextStep(observer, first.item_key);
    const firstMarked = first.item_key === understanding.item_key;
    expect(first.read).toBe(firstMarked);
    await expect(nextStep(observer)).toHaveAttribute("data-read", String(firstMarked));
    await expect(itemLines(nextStep(observer)).last()).toHaveText(firstMarked ? "Read" : "Unread");
    await expect(nextStep(observer).getByRole("button", { name: "Mark as read", exact: true })).toHaveCount(firstMarked ? 0 : 1);
    const reconsiderationItem = attentionItems(observer).and(itemByKey(observer, reconsideration.item_key));
    const reconsiderationMark = reconsiderationItem.getByRole("button", { name: "Mark as read", exact: true });
    const listOutcome = attention(observer).locator("#attention-mark-outcome");
    const failed = await failNextRequest(observer, "mark_attention_read");
    await reconsiderationMark.click();
    await expect(listOutcome).toHaveText(failedLine);
    await expect(listOutcome).toHaveAttribute("role", "alert");
    await expect(observer.getByRole("alert").filter({ hasText: failedLine })).toHaveCount(1);
    await expect(reconsiderationMark).toBeVisible();
    await expectExperienceFloor(attention(observer), { present: [reconsiderationMark, listOutcome] });
    const failedBody = failed();
    expect(JSON.parse(failedBody)).toEqual({ request: { command_id: commandId, topic_id: topic, item_keys: [reconsideration.item_key] } });
    const [again] = await Promise.all([
      observer.waitForResponse(response => response.request().method() === "POST" && response.url().includes("mark_attention_read")),
      reconsiderationMark.click(),
    ]);
    expect(again.ok()).toBe(true);
    expect(again.request().postData()).toBe(failedBody);
    await expect(listOutcome).toHaveText(markedLine);
    await expect(listOutcome).toHaveAttribute("role", "status");
    await expect(observer.getByRole("status").filter({ hasText: /^Marked as read\.$/ })).toHaveCount(1);
    await expect(itemLines(reconsiderationItem).last()).toHaveText("Read");
    await expect(reconsiderationMark).toHaveCount(0);

    // A mark whose answer is lost after the server recorded it: the list's failure line until the next read shows the key read, which settles it.
    const listItem = attentionItems(observer).and(itemByKey(observer, dispute.item_key));
    const listMark = listItem.getByRole("button", { name: "Mark as read", exact: true });
    const marks = countMarks(observer);
    const settled = attentionRead<AttentionListRead>(observer, topic, list => list.items.find(item => item.item_key === dispute.item_key)?.read === true);
    const releaseRead = await holdNextResponse(observer, "read_attention_reflected");
    const lost = await loseNextResponse(observer, "mark_attention_read");
    await listMark.click();
    await expect(listOutcome).toHaveText(failedLine);
    await expect(listOutcome).toHaveAttribute("role", "alert");
    await expect(observer.getByRole("alert").filter({ hasText: failedLine })).toHaveCount(1);
    // The unknown request can be sent again whatever the list shows: its own control, in the part's outcome line.
    const resendMark = attention(observer).getByRole("button", { name: "Send the mark again", exact: true });
    await expect(resendMark).toBeVisible();
    await expectExperienceFloor(attention(observer), { present: [listMark, listOutcome, resendMark] });
    expect(JSON.parse(lost().body)).toEqual({ request: { command_id: commandId, topic_id: topic, item_keys: [dispute.item_key] } });
    await releaseRead();
    await settled;
    await expect(resendMark).toHaveCount(0);
    await expect(listOutcome).toHaveCount(0);
    await expect(itemLines(listItem).last()).toHaveText("Read");
    await expect(listMark).toHaveCount(0);
    expect(marks()).toBe(1);

    // While a mark is unconfirmed (its answer lost, no read has confirmed it yet), another item cannot be marked: nothing is sent and the list's
    // line says the earlier submission must be confirmed first; the earlier one sent again unchanged is the same command, and then the other item
    // marks. A new dissent (the owner's dispute, Important and the newest) comes right after the observer's own re-checks, and the re-check of
    // understanding stays the next step (12.25 S2).
    const ownerDisputeRead = attentionRead<AttentionListRead>(observer, topic, list => list.items.some(item => item.reason === ownerDisputeReason), cliLive.timeout);
    fixture.ownerDispute();
    const disputed = (await ownerDisputeRead).list;
    const ownerItem = itemOf(disputed, reason => reason === ownerDisputeReason);
    expectAttentionOrder(disputed.items);
    const rechecks = disputed.items.filter(item => redoAction.test(item.action)).length;
    expect(rechecks).toBeGreaterThan(0);
    expect(disputed.items[rechecks].item_key).toBe(ownerItem.item_key);
    await expect.poll(() => attentionKeys(observer), cliLive).toEqual(disputed.items.map(item => item.item_key));
    expect(disputed.items[0].item_key).toBe(first.item_key);
    await expectNextStep(observer, first.item_key);
    const ownerMark = itemByKey(observer, ownerItem.item_key).getByRole("button", { name: "Mark as read", exact: true });
    const reviewItem = attentionItems(observer).and(itemByKey(observer, review.item_key));
    const reviewMark = reviewItem.getByRole("button", { name: "Mark as read", exact: true });
    const releaseHeld = await holdNextResponse(observer, "read_attention_reflected");
    const lostReview = await loseNextResponse(observer, "mark_attention_read");
    await reviewMark.click();
    await expect(listOutcome).toHaveText(failedLine);
    const lostReviewBody = lostReview().body;
    expect(JSON.parse(lostReviewBody)).toEqual({ request: { command_id: commandId, topic_id: topic, item_keys: [review.item_key] } });
    expect(marks()).toBe(2);
    await ownerMark.click();
    await expect(listOutcome).toHaveText(formUnconfirmedEdited);
    await expect(listOutcome).toHaveAttribute("role", "alert");
    await expect(ownerMark).toBeVisible();
    await expectExperienceFloor(attention(observer), { present: [ownerMark, listOutcome] });
    expect(marks()).toBe(2);
    const [resent] = await Promise.all([
      observer.waitForResponse(response => response.request().method() === "POST" && response.url().includes("mark_attention_read")),
      reviewMark.click(),
    ]);
    expect(resent.ok()).toBe(true);
    expect(resent.request().postData()).toBe(lostReviewBody);
    await expect(listOutcome).toHaveText(markedLine);
    const reviewRead = attentionRead<AttentionListRead>(observer, topic, list => list.items.find(item => item.item_key === review.item_key)?.read === true);
    await releaseHeld();
    await reviewRead;
    await expect(itemLines(reviewItem).last()).toHaveText("Read");
    await expect(reviewMark).toHaveCount(0);
    await markRead(observer, topic, ownerItem.item_key);
    await expect(listOutcome).toHaveText(markedLine);
    expect(marks()).toBe(4);
  } finally {
    await fixture.close();
  }
});

test("the frame keeps the attention read and marks across areas, and the attention list holds the floor at 390 wide", async ({ browser }) => {
  test.setTimeout(600_000);
  const fixture = await surfacesFixture(browser, "attention-surfaces-frame");
  try {
    const observer = fixture.pages[1];
    const { topic } = fixture;
    const { understanding, reconsideration, review, dispute } = fixture.items;

    // A first attention read that fails, on the home and on the overview: the error line and Read again, both on the floor; Read again reads the
    // list (on the overview it reads the whole frame again). Every attention read fails until the server is reachable again, so a live
    // update or a reconnect cannot hide the failure.
    const loadFailed = attention(observer).locator("#attention-load-failed");
    const listReadAgain = attention(observer).getByRole("button", { name: "Read again", exact: true });
    const homeFailing = await failRequestsUntil(observer, "read_attention_reflected");
    await openHome(observer);
    await expect(loadFailed).toHaveText("Attention items could not be loaded.");
    await expect(loadFailed).toHaveAttribute("role", "alert");
    await expect(listReadAgain).toHaveAttribute("id", "attention-read-again");
    await expectExperienceFloor(attention(observer), { present: [listReadAgain, loadFailed] });
    expect(homeFailing.aborted()).toBeGreaterThan(0);
    await homeFailing.restore();
    const homeRecovered = attentionRead<AttentionListRead>(observer, null, list => list.items.some(item => item.item_key === understanding.item_key));
    await listReadAgain.click();
    await homeRecovered;
    await expect(loadFailed).toHaveCount(0);
    await expect(listReadAgain).toHaveCount(0);
    await expect(itemByKey(observer, understanding.item_key)).toBeVisible();
    const topicFailing = await failRequestsUntil(observer, "read_attention_reflected");
    await openTopic(observer, topic);
    await expect(loadFailed).toHaveText("Attention items could not be loaded.");
    await expect(loadFailed).toHaveAttribute("role", "alert");
    await expect(listReadAgain).toHaveAttribute("id", "attention-read-again");
    await expect(nextStep(observer)).toHaveCount(0);
    await expectExperienceFloor(attention(observer), { present: [listReadAgain, loadFailed] });
    expect(topicFailing.aborted()).toBeGreaterThan(0);
    await topicFailing.restore();
    const topicRecovered = attentionRead<AttentionListRead>(observer, topic, list => list.items.some(item => item.item_key === dispute.item_key));
    await listReadAgain.click();
    const recovered = (await topicRecovered).list;
    await expect(loadFailed).toHaveCount(0);
    await expect(listReadAgain).toHaveCount(0);
    expectAttentionOrder(recovered.items);
    const first = recovered.items[0];
    expect(first.action).toMatch(redoAction);
    await expectNextStep(observer, first.item_key);

    // A mark pressed on the overview's list and answered while the observer works in another area: the answer settles the frame's state without
    // pulling the focus, and the overview shows it on return without taking the focus either.
    await openTopicAttention<AttentionListRead>(observer, topic);
    await noSurfaceCodes(observer);
    const listItem = attentionItems(observer).and(itemByKey(observer, dispute.item_key));
    const confirmed = attentionRead<AttentionListRead>(observer, topic, list => list.items.find(item => item.item_key === dispute.item_key)?.read === true);
    const release = await holdNextResponse(observer, "mark_attention_read");
    await listItem.getByRole("button", { name: "Mark as read", exact: true }).click();
    await goToArea(observer, "evidence");
    // The router move focuses the screen's main region twice: at once and again two animation frames after the area drew
    // (`focus_main_when_settled`). Only when both have happened is the opener's focus the person's own and not taken from them a moment later:
    // wait for the first, then for animation frames to pass, and see the main region still focused.
    await expect(mainContent(observer)).toBeFocused();
    await observer.evaluate(() => new Promise<void>(resolve => requestAnimationFrame(() => requestAnimationFrame(() => requestAnimationFrame(() => resolve())))));
    await expect(mainContent(observer)).toBeFocused();
    const opener = formOpener(workbenchRoot(observer), "Register material");
    const active = () => observer.evaluate(() => document.activeElement?.id || document.activeElement?.tagName);
    await opener.focus();
    await expect(opener).toBeFocused();
    const reread = attentionRead<AttentionListRead>(observer, topic, list => list.items.find(item => item.item_key === dispute.item_key)?.read === true);
    const answer = await release();
    expect(answer.ok()).toBe(true);
    await confirmed;
    await reread;
    // Away from the overview, the late answer drew nothing on this screen either.
    await expect(attention(observer).locator("#attention-mark-outcome")).toHaveCount(0);
    await expect.poll(active, { message: "the focus stays on the opener (the id or tag of what holds it is the value)" }).toBe("register-material-toggle");
    await expect(opener).toBeFocused();
    await goToArea(observer, "overview");
    await expect(itemLines(listItem).last()).toHaveText("Read");
    await expect(listItem.getByRole("button", { name: "Mark as read", exact: true })).toHaveCount(0);
    const listOutcome = attention(observer).locator("#attention-mark-outcome");
    // The answer was confirmed while the overview was away: its `Marked as read.` is never drawn on return (the item itself reads Read).
    await expect(listOutcome).toHaveCount(0);
    await expect(observer.getByText(markedLine, { exact: true })).toHaveCount(0);

    // An answer that arrives while the observer types in a field of the same page (the private panel's question) leaves the focus and the text
    // where they are; the list's outcome line says it without taking the focus.
    await openSession(observer);
    const field = questionInput(observer);
    const typed = `A question typed while a mark is answered ${fixture.unique}`;
    const reviewItem = attentionItems(observer).and(itemByKey(observer, review.item_key));
    const releaseMark = await holdNextResponse(observer, "mark_attention_read");
    await reviewItem.getByRole("button", { name: "Mark as read", exact: true }).click();
    await field.click();
    await field.fill(typed);
    await expect(field).toBeFocused();
    const reviewRead = attentionRead<AttentionListRead>(observer, topic, list => list.items.find(item => item.item_key === review.item_key)?.read === true);
    expect((await releaseMark()).ok()).toBe(true);
    await reviewRead;
    await expect(itemLines(reviewItem).last()).toHaveText("Read");
    await expect(listOutcome).toHaveText(markedLine);
    await expect(listOutcome).not.toBeFocused();
    await expect(field).toBeFocused();
    await expect(field).toHaveValue(typed);

    // 390 wide: one column on each surface, every control of the attention list on the floor, the lines and links in their order.
    await observer.setViewportSize({ width: 390, height: 844 });
    const homeRead = attentionRead<AttentionListRead>(observer, null, list => list.items.some(item => item.item_key === understanding.item_key));
    await openHome(observer);
    await homeRead;
    const homeItem = itemByKey(observer, understanding.item_key);
    await expectExperienceFloor(attention(observer), {
      present: [
        homeItem.getByRole("link", { name: "Open understanding and stance", exact: true }), homeItem.getByRole("button", { name: "Mark as read", exact: true }),
        attention(observer).getByRole("button", { name: "Mark all as read", exact: true }),
      ],
    });
    await linesInOrder(homeItem);
    await openTopicAttention<AttentionListRead>(observer, topic);
    await noSurfaceCodes(observer);
    const nextItem = nextStep(observer);
    await expectExperienceFloor(nextItem, {
      present: [nextItem.getByRole("link", { name: first.links[0].label, exact: true }), nextItem.getByRole("button", { name: "Mark as read", exact: true })],
    });
    await linesInOrder(nextItem);
    const overviewItem = attentionItems(observer).and(itemByKey(observer, reconsideration.item_key));
    await expectExperienceFloor(attention(observer), {
      present: [
        overviewItem.getByRole("link", { name: "Open decision and consensus", exact: true }), overviewItem.getByRole("button", { name: "Mark as read", exact: true }),
        attention(observer).getByRole("button", { name: "Mark all as read", exact: true }), attention(observer).getByRole("link", { name: "Notification settings", exact: true }),
      ],
    });
    await linesInOrder(overviewItem);
    await goToArea(observer, "impact");
    const impactItem = impactActions(observer).and(itemByKey(observer, understanding.item_key));
    await expectExperienceFloor(attention(observer), {
      present: [impactItem.getByRole("link", { name: "Open understanding and stance", exact: true }), impactItem.getByRole("button", { name: "Mark as read", exact: true })],
    });
    await linesInOrder(impactItem);

    // Announcements in this document: a new item is announced once; a read that brings nothing new clears the line; moving overview → impact →
    // overview announces nothing again (a part that mounts showing the frame's line is not an announcement); and the same sentence for the
    // next new item is recorded again (the recorder keeps repeats).
    await goToArea(observer, "overview");
    const start = await announced(observer);
    const ownerAnnouncement = `New for you: Dissent and conditional premises — ${ownerDisputeReason}`;
    const firstNew = attentionRead<AttentionListRead>(observer, topic, list => list.items.some(item => item.reason === ownerDisputeReason), cliLive.timeout);
    fixture.ownerDispute();
    const firstOwnerItem = itemOf((await firstNew).list, reason => reason === ownerDisputeReason);
    await expect(itemByKey(observer, firstOwnerItem.item_key)).toBeVisible(cliLive);
    await expect.poll(() => announced(observer), cliLive).toEqual([...start, ownerAnnouncement]);
    const cleared = attentionRead<AttentionListRead>(observer, topic, list => list.items.some(item => item.item_key === firstOwnerItem.item_key));
    await readAgainButton(observer).click();
    await cleared;
    await expect(attention(observer).locator("#attention-announcement")).toHaveText("");
    const settledHistory = await announced(observer);
    expect(settledHistory).toEqual([...start, ownerAnnouncement]);
    await goToArea(observer, "impact");
    for (const key of [understanding.item_key, reconsideration.item_key]) await expect(impactActions(observer).and(itemByKey(observer, key))).toBeVisible();
    await goToArea(observer, "overview");
    await expect(itemByKey(observer, firstOwnerItem.item_key)).toBeVisible();
    expect(await announced(observer)).toEqual(settledHistory);
    const secondNew = attentionRead<AttentionListRead>(observer, topic, list => list.items.filter(item => item.reason === ownerDisputeReason).length === 2, cliLive.timeout);
    fixture.ownerDispute();
    await secondNew;
    await expect.poll(() => announced(observer), cliLive).toEqual([...settledHistory, ownerAnnouncement]);
  } finally {
    await fixture.close();
  }
});

test("the topic's attention list keeps one read on the wire and is not starved by a burst of changes", async ({ page }) => {
  const directory = mkdtempSync(join(tmpdir(), "ideapot-attention-flight-"));
  try {
    const unique = randomUUID();
    const topic = seedTopic(directory, `attention-flight-${unique}`, {
      owner: OWNER, title: `Pilot scope ${unique}`, purpose: "Review what the pilot covers", members: [OBSERVER], related: [],
    });
    const claims = Array.from({ length: 7 }, (_, index) => workbench(directory, topic, OWNER, {
      RecordClaim: { body: `Pilot scope ${unique} proposal ${index}`, form: "Claim", state: "Uncertainty", evidence: [], condition: null, scope: null, review_result: null },
    }).target_id);
    await captureSources(page);
    await signIn(page, OBSERVER, process.env.TRACER_OBSERVER_PASSWORD!);
    await page.clock.install();
    const burstTime = (await page.evaluate(() => Date.now())) + 120_000;
    const visit = followAttentionRequests(page, topic).next();
    const disputes = attentionItems(page).filter({ has: page.getByText(`Reason: ${ownerDisputeReason}`, { exact: true }) });
    const recordDisputes = (claimIds: string[]) => {
      for (const claim of claimIds) workbench(directory, topic, OWNER, {
        RelateClaim: { claim_id: claim, related_claim_id: claims[0], kind: "Disputes" },
      });
    };

    // Install the hold before navigation. The overview loads independently of the held first attention read.
    const hold = await holdAttentionRead(page, topic);
    let newest: string;
    try {
      await openTopic(page, topic);
      const held = await hold.held;
      await expect(attention(page)).toContainText("Loading attention items…");
      const [first] = await applicationNotifications(page);
      expect(first?.kind).toBe("resync");
      expect(held.postDataJSON().minimum, "the first scoped read uses the first live frame").toBe(first.cursor);

      const before = (await applicationNotifications(page)).length;
      recordDisputes(claims.slice(1, 4));
      const changes = async () => (await applicationNotifications(page)).slice(before).filter(frame => frame.topic_id === topic && frame.kind === "claim");
      await expect.poll(async () => new Set((await changes()).map(frame => frame.cursor)).size,
        { message: "all three owner changes reach the observer while the response is held" }).toBe(3);
      newest = (await changes()).at(-1)!.cursor;
      // Advance the page's debounce timer, not wall time: without single-flight, a newer read can now get onto the wire.
      await page.clock.runFor(350);
      expect(visit.posts.map(post => post.request), "only the held scoped read was sent").toEqual([held]);
      expect(visit.most, "scoped attention reads on the wire at once").toBe(1);
      await expect(disputes).toHaveCount(0);
    } finally { await hold.release(); }

    await expect(disputes).toHaveCount(3);
    await expect(attention(page)).not.toContainText("Loading attention items…");
    await answeredAttentionRequests(visit);
    expect(attentionReadsOf(visit.posts).map(read => read.minimum), "one trailing read uses the latest change's cursor")
      .toEqual([(await applicationNotifications(page))[0].cursor, newest]);
    expect(visit.most, "scoped attention reads on the wire at once").toBe(1);

    const stayed = await pin(page);
    await page.clock.pauseAt(burstTime);
    const postsBeforeBurst = visit.posts.length;
    const seenBeforeBurst = (await applicationNotifications(page)).length;
    const burstFrames = async () => (await applicationNotifications(page)).slice(seenBeforeBurst)
      .filter(frame => frame.topic_id === topic && frame.kind === "claim");
    const ownerChange = async (index: number) => {
      recordDisputes([claims[index + 3]]);
      await expect.poll(async () => (await burstFrames()).length,
        { message: `owner change ${index} reached the observer` }).toBe(index);
    };

    // Deliver changes at 0, 200 and 400 ms on a paused browser clock. The
    // request must start at 300 ms, while the second change is still less
    // than 300 ms old and before the third change stops the burst.
    await ownerChange(1);
    await page.clock.runFor(200);
    await ownerChange(2);
    await page.clock.runFor(100);
    const secondCursor = (await burstFrames())[1].cursor;
    await expect.poll(() => visit.posts[postsBeforeBurst]?.minimum,
      { message: "the burst sends a read at the original deadline, before the stream goes quiet" }).toBe(secondCursor);
    await page.clock.runFor(100);
    await ownerChange(3);
    await page.clock.resume();
    await expect(disputes, "a further burst reaches the same list without a reload").toHaveCount(6);
    await stayed();
    expect(visit.most, "the unheld burst also sends at most one read at a time").toBe(1);
  } finally { rmSync(directory, { recursive: true, force: true }); }
});
