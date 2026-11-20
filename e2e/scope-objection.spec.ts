import { mkdtempSync, rmSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { randomUUID } from "node:crypto";
import { expect, test } from "@playwright/test";
import type { Browser, Page, Request } from "@playwright/test";
import {
  noSurfaceCodes, attentionReasons, checkUnderstanding, cliLive, commandId, conflict, decisionPanel, escape, events, executionItem,
  executionRequest, executionsRead, fillScopeJudgment, fillScopeObjection, formOpener, formOutcome, formRegion, formStatus, formUnknown, haltedClosed, haltedOpen,
  haltedState, impactChange, impactCommit, impactRead, impactReview, impactScope, impactSubmit, judgeScopeObjection, live, noLeaks, notificationKeys, officialContent,
  officialize, officialTopic, opened, openImpactReview, openOfficialView, openPreview, previewOpener, probe, raiseScopeObjection, readAgainReflected,
  reconsiderationRecord, refusedTopicRead, registerExecution, reofficializedLine, replay, routes, run, scopeJudgedLine,
  scopeObjection, scopeRaisedLine, seedTopicAccounts, signIn, stateDecision, statusLine, uuid,
  goToArea, itemByKey, openTopic, openTopicAttention, relatedMembers, impactAt,
} from "./support";
import type { JudgeScopeObjectionRequest, RaiseScopeObjectionRequest, ScopeObjectionResult } from "./support";

const handles = ["tracer_owner", "tracer_observer", "tracer_consultant"] as const;
const passwords = [process.env.TRACER_OWNER_PASSWORD, process.env.TRACER_OBSERVER_PASSWORD, process.env.TRACER_CONSULTANT_PASSWORD];
if (!process.env.IDEAPOT_CLI || passwords.some(value => !value)) throw new Error("Set IDEAPOT_CLI and all three TRACER account passwords");
const [OWNER, OBSERVER, CONSULTANT] = handles;

type Statement = { party: string; judgment: "accept" | "reject"; reason: string; topic_version: number; stated_at_micros: number };
type Party = { handle: string; owner: boolean; objector: boolean; related: boolean; judgment: Statement | null };
type ScopeObjection = {
  objection: number; version: number; objector: string; raised_topic_version: number; raised_at_micros: number; impact: string; reason: string;
  status: "reviewing" | "unresolved" | "accepted" | "rejected" | "superseded"; pending: string | null; stated: number; required: number; parties: Party[];
  resolution: { outcome: "accepted" | "rejected"; topic_version: number; related_from_topic_version: number | null; resolved_at_micros: number; judgments: Statement[] } | null;
  viewer_may_judge: boolean;
};
type ParticipationScope = { related: { handle: string; reason: string }[]; viewer_may_raise: boolean; viewer_open_objection: number | null; objections: ScopeObjection[] };
type ImpactChangeRead = {
  topic_version: number; kinds: string[]; causes: string[]; reason: string | null; changed_by: string | null; scope_objection?: number;
  official: { official_version: number; reconsideration?: { reconsideration: number; opened_by_this_change: boolean } } | null;
} & Record<string, unknown>;
type ImpactReviewRead = { topic_version: number; changes: ImpactChangeRead[]; scope: ParticipationScope } & Record<string, unknown>;
type AttentionList = { items: { item_key: string; reason: string; links: { label: string; anchor: string; screen?: string }[] }[] };
type ExecutionsRead = { executions: { number: number; state: string }[] } & Record<string, unknown>;
type Lost = { request: Request; body: string; ok: boolean; text: string };
type Fixture = { directory: string; unique: string; pages: Page[]; close: () => Promise<void> };

// Exact S-09, S-02, S-08, official view and attention strings (crates/web/src/{participation_scope,impact_review,execution_records,workbench,official}.rs,
// crates/domain/src/topic/scope_objection.rs, crates/application/src/services/{context_reason,attention/items}.rs).
const ROLES = { owner: "topic owner, related member", objector: "objector", related: "related member" };
const reviewing = (o: string) =>
  `Under review: only ${o} has stated a judgment. The participation scope is unchanged until the topic owner, ${o} and every related member state the same judgment.`;
const missing = (k: number, m: number) =>
  `Unresolved: ${k} of ${m} required parties stated a judgment. The participation scope is unchanged until every required party states the same judgment.`;
const differ = "Unresolved: the required parties stated different judgments. The participation scope is unchanged.";
const partiesChanged = "Unresolved: the required parties changed. A required party must state a judgment again for the objection to be decided.";
const acceptedLine = (t: number, o: string, r: number) => `Accepted at Topic v${t}: every required party accepted it. ${o} is a related member from Topic v${r}.`;
const rejectedLine = (t: number) => `Rejected at Topic v${t}: every required party rejected it. The participation scope is unchanged.`;
const openNotice = (n: number) => `Your participation objection ${n} is open.`;
const noObjections = "No participation objections in this topic.";
const judgmentReason = (o: string, n: number) => `${o} objects to being left out of the related members (participation objection ${n}).`;
const unresolvedReason = (n: number, o: string) => `Participation objection ${n} by ${o} is unresolved: the required parties stated different judgments.`;
const acceptedReason = (n: number) => `Your participation objection ${n} was accepted.`;
const rejectedReason = (n: number) => `Your participation objection ${n} was rejected.`;
const objectionLink = "Open the participation objection";
const rowCause = (o: string, n: number) => `${o} became a related member after participation objection ${n} was accepted by every required party.`;
const scopeCause = (o: string, t: number, n: number) => `Participation scope changed: ${o} became a related member at Topic v${t} after participation objection ${n} was accepted.`;
const alreadyRelated = "You are already a related member of this topic.";
const alreadyOpen = "You already have an open participation objection on this topic.";
const alreadyDecided = "This participation objection is already decided.";
const raiseKeys = ["command_id", "impact", "reason", "topic_id"];
const judgeKeys = ["command_id", "judgment", "objection", "reason", "topic_id", "version"];
const resultKeys = ["cursor", "objection", "outcome", "version"];
const scopeKeys = ["objections", "related", "viewer_may_raise", "viewer_open_objection"];
const objectionKeys = [
  "impact", "objection", "objector", "parties", "pending", "raised_at_micros", "raised_topic_version", "reason", "required", "resolution", "stated", "status", "version",
  "viewer_may_judge",
];
const partyKeys = ["handle", "judgment", "objector", "owner", "related"];
const statementKeys = ["judgment", "party", "reason", "stated_at_micros", "topic_version"];
const resolutionKeys = ["judgments", "outcome", "related_from_topic_version", "resolved_at_micros", "topic_version"];

const notStated = (handle: string, roles: string) => `${handle} (${roles}) — not stated`;
const stated = (handle: string, roles: string, judgment: "Accept" | "Reject", reason: string, topic: number) =>
  new RegExp(`^${escape(`${handle} (${roles}) — ${judgment}: ${reason} · Topic v${topic} · `)}.+ UTC$`);
const decidedBy = (handle: string, judgment: "Accept" | "Reject", reason: string, topic: number) =>
  new RegExp(`^${escape(`${handle}: ${judgment} — ${reason} · Topic v${topic} · `)}.+ UTC$`);
const scopeReasons = (list: AttentionList) => attentionReasons(list).filter(reason => /participation objection/i.test(reason));
const parties = (page: Page, n: number) => scopeObjection(page, n).locator(`ul#impact-scope-objection-${n}-parties > li`);
const status = (page: Page, n: number) => scopeObjection(page, n).locator(`#impact-scope-objection-${n}-status`);
const related = (page: Page) => impactScope(page).locator("ul#impact-scope-related > li");
const objection = (value: ImpactReviewRead, n: number) => value.scope.objections.find(item => item.objection === n)!;
/** The header's `Read again` on the impact area: the impact read the review then applied. */
const reloadImpact = (page: Page) => readAgainReflected<ImpactReviewRead>(page, impactReview(page), "read_impact_review_reflected");

test("an objection every required party accepts makes the objector a related member in its own commit, reopens the official decision, halts the irreversible execution and takes part in the new agreement", async ({ browser }) => {
  test.setTimeout(240_000);
  const fixture = await open(browser, "accepted");
  try {
    const [owner, observer, consultant] = fixture.pages;
    const { unique } = fixture;
    const official = await officialTopic(fixture.directory, unique, fixture.pages);
    const { topic } = official;
    const a = official.topicVersion;
    await registerExecution(observer, { name: `Vendor contract ${unique}`, description: `Sign the pilot vendor contract ${unique}`, assignee: OBSERVER, reversibility: "irreversible" });
    await expect(executionItem(owner, 1)).toBeVisible(live);
    const text = {
      ownerReason: `Owns the pilot scope ${unique}`, observerReason: `Reviews the pilot evidence ${unique}`,
      impact: `My team runs the pilot rollout ${unique}`, reason: `I operate the rollout scripts ${unique}`,
      ownerAccept: `Pilot needs operators ${unique}`, observerReject: `Scope is already wide ${unique}`, observerAccept: `Operators are affected ${unique}`,
    };
    const relatedBefore = [`${OBSERVER}: ${text.observerReason}`, `${OWNER}: ${text.ownerReason}`];

    // Before any objection: the current scope with reasons, no objections, and the objection form only for the unrelated member.
    const reads = await Promise.all(fixture.pages.map(page => openImpactReview<ImpactReviewRead>(page, topic)));
    expect(Object.keys(reads[2].value.scope).sort()).toEqual(scopeKeys);
    expect(reads[2].value.scope).toEqual({
      related: [{ handle: OBSERVER, reason: text.observerReason }, { handle: OWNER, reason: text.ownerReason }],
      viewer_may_raise: true, viewer_open_objection: null, objections: [],
    });
    expect(reads[0].value.scope).toMatchObject({ viewer_may_raise: false, viewer_open_objection: null, objections: [] });
    await expect(impactScope(consultant).getByRole("heading", { level: 2, name: "Participation scope", exact: true })).toBeVisible();
    await expect(related(consultant)).toHaveText(relatedBefore);
    await expect(impactScope(consultant).locator("#impact-scope-none")).toHaveText(noObjections);
    const raiseOpener = formOpener(impactScope(consultant), "Object to the participation scope");
    await expect(raiseOpener).toHaveAttribute("aria-expanded", "false");
    await expect(formRegion(consultant, "raise-scope-objection")).toHaveCount(1);
    await expect(formRegion(consultant, "raise-scope-objection")).toBeHidden();
    await expect(related(owner)).toHaveText(relatedBefore);
    await expect(formOpener(impactScope(owner), "Object to the participation scope")).toHaveCount(0);
    await expect(impactScope(owner).locator("#scope-objection-open")).toHaveCount(0);

    // The consultant raises objection 1: it counts as their own Accept and changes neither the topic version nor the scope.
    await probe(consultant);
    const raisedReads = fixture.pages.map(page => impactRead<ImpactReviewRead>(page, value => value.scope.objections.length === 1));
    const raised = await raiseScopeObjection(consultant, text.impact, text.reason);
    expect(Object.keys(raised.payload.request).sort()).toEqual(raiseKeys);
    expect(raised.payload.request).toEqual({ command_id: commandId, topic_id: topic, impact: text.impact, reason: text.reason });
    expect(Object.keys(raised.result).sort()).toEqual(resultKeys);
    expect(raised.result).toMatchObject({ objection: 1, version: 2, outcome: null });
    await expect(impactScope(consultant).locator("#scope-objection-open")).toHaveText(openNotice(1));
    await expect(raiseOpener).toHaveCount(0);
    const afterRaise = await Promise.all(raisedReads);
    for (const page of fixture.pages) {
      const item = scopeObjection(page, 1);
      await expect(item).toHaveAttribute("data-objection-status", "reviewing", live);
      await expect(item.getByRole("heading", { level: 4, name: `Participation objection 1 by ${CONSULTANT}`, exact: true })).toBeVisible();
      await expect(item.locator("#impact-scope-objection-1-impact")).toHaveText(`How the decision affects ${CONSULTANT}: ${text.impact}`);
      await expect(item.locator("#impact-scope-objection-1-reason")).toHaveText(`Why ${CONSULTANT} should take part: ${text.reason}`);
      await expect(status(page, 1)).toHaveText(reviewing(CONSULTANT));
      await expect(parties(page, 1)).toHaveText([
        notStated(OWNER, ROLES.owner), stated(CONSULTANT, ROLES.objector, "Accept", text.reason, a), notStated(OBSERVER, ROLES.related),
      ]);
      await impactAt(page, a);
      await expect(related(page)).toHaveText(relatedBefore);
    }
    for (const read of afterRaise) expect(read.value.topic_version).toBe(a);
    const first = objection(afterRaise[2].value, 1);
    expect(Object.keys(first).sort()).toEqual(objectionKeys);
    for (const party of first.parties) expect(Object.keys(party).sort()).toEqual(partyKeys);
    expect(Object.keys(first.parties[1].judgment!).sort()).toEqual(statementKeys);
    expect(first).toMatchObject({
      objection: 1, version: 2, objector: CONSULTANT, raised_topic_version: a, impact: text.impact, reason: text.reason, status: "reviewing", pending: null,
      stated: 1, required: 3, resolution: null, viewer_may_judge: true,
    });
    expect(first.parties.map(party => [party.handle, party.owner, party.objector, party.related, party.judgment?.judgment ?? null])).toEqual([
      [OWNER, true, false, true, null], [CONSULTANT, false, true, false, "accept"], [OBSERVER, false, false, true, null],
    ]);
    expect(afterRaise[2].value.scope).toMatchObject({ viewer_may_raise: false, viewer_open_objection: 1 });
    // The scope part of the read carries handles, never identifiers (the test's marker is inside every text).
    expect(JSON.stringify(afterRaise[2].value.scope).split(unique).join("")).not.toMatch(uuid);
    await expect.poll(async () => (await events(consultant)).filter(entry => entry.notification.kind === "participation_scope" && entry.notification.topic_id === topic).length, live).toBeGreaterThan(0);
    const notification = (await events(consultant)).find(entry => entry.notification.kind === "participation_scope")!.notification;
    expect(Object.keys(notification).sort()).toEqual(notificationKeys);

    // The owner and the observer are asked to judge it; the objector, who already stated, is not.
    const ownerAttention = await openTopicAttention<AttentionList>(owner, topic);
    await noSurfaceCodes(owner);
    expect(scopeReasons(ownerAttention)).toEqual([judgmentReason(CONSULTANT, 1)]);
    const observerAttention = await openTopicAttention<AttentionList>(observer, topic);
    await noSurfaceCodes(observer);
    expect(scopeReasons(observerAttention)).toEqual([judgmentReason(CONSULTANT, 1)]);
    expect(observerAttention.items.find(item => item.reason === judgmentReason(CONSULTANT, 1))!.links).toEqual([{ label: objectionLink, anchor: "impact-scope-objection-1", screen: "impact" }]);
    const consultantAttention = await openTopicAttention<AttentionList>(consultant, topic);
    await noSurfaceCodes(consultant);
    expect(attentionReasons(consultantAttention)).not.toContain(judgmentReason(CONSULTANT, 1));
    expect(scopeReasons(consultantAttention)).toEqual([]);
    // The item is in the overview's next step or in its attention list.
    const judgmentItem = ownerAttention.items.find(item => item.reason === judgmentReason(CONSULTANT, 1))!;
    const link = itemByKey(owner, judgmentItem.item_key).getByRole("link", { name: objectionLink, exact: true });
    await expect(link).toHaveAttribute("href", `/topics/${topic}/impact#impact-scope-objection-1`);
    await openImpactReview(owner, topic, () => link.click());
    await expect(owner).toHaveURL(new RegExp(`/topics/${topic}/impact#impact-scope-objection-1$`));
    await expect(scopeObjection(owner, 1)).toBeInViewport();
    await openImpactReview(observer, topic);
    await openImpactReview(consultant, topic);

    // The owner's Accept leaves it unresolved: one related member has not stated.
    const ownerJudged = await judgeScopeObjection(owner, 1, "Accept", text.ownerAccept, CONSULTANT);
    expect(Object.keys(ownerJudged.payload.request).sort()).toEqual(judgeKeys);
    expect(ownerJudged.payload.request).toEqual({ command_id: commandId, topic_id: topic, objection: 1, version: 2, judgment: "accept", reason: text.ownerAccept });
    expect(ownerJudged.result).toMatchObject({ objection: 1, version: 3, outcome: null });
    for (const page of fixture.pages) {
      await expect(status(page, 1)).toHaveText(missing(2, 3), live);
      await expect(scopeObjection(page, 1)).toHaveAttribute("data-objection-status", "unresolved");
    }

    // The observer's Reject: the judgments differ and the scope stays as it was.
    const observerRejected = await judgeScopeObjection(observer, 1, "Reject", text.observerReject, CONSULTANT);
    expect(observerRejected.result.outcome).toBeNull();
    for (const page of fixture.pages) {
      await expect(status(page, 1)).toHaveText(differ, live);
      await expect(parties(page, 1)).toHaveText([
        stated(OWNER, ROLES.owner, "Accept", text.ownerAccept, a), stated(CONSULTANT, ROLES.objector, "Accept", text.reason, a),
        stated(OBSERVER, ROLES.related, "Reject", text.observerReject, a),
      ]);
      await impactAt(page, a);
    }
    for (const page of fixture.pages) {
      expect(scopeReasons(await openTopicAttention<AttentionList>(page, topic))).toEqual([unresolvedReason(1, CONSULTANT)]);
      await noSurfaceCodes(page);
      await expect(relatedMembers(page)).toHaveCount(2);
      // The executions are on the impact area.
      await goToArea(page, "impact");
      await expect(executionItem(page, 1).locator("#execution-1-state")).toHaveText("Execution state: Not judged");
    }
    // The content views are chosen on the overview.
    await goToArea(consultant, "overview");
    await openOfficialView(consultant);
    await expect(officialContent(consultant).locator("#official-current-heading")).toHaveText("Official version 1 (current)");
    for (const page of fixture.pages) await openImpactReview(page, topic);

    // The observer's Accept makes every required party agree: one commit accepts it, relates the objector and opens reconsideration 1.
    const acceptedReads = fixture.pages.map(page => impactRead<ImpactReviewRead>(page, value => objection(value, 1)?.status === "accepted"));
    const observerAccepted = await judgeScopeObjection(observer, 1, "Accept", text.observerAccept, CONSULTANT);
    expect(observerAccepted.result).toMatchObject({ objection: 1, outcome: "accepted" });
    const t = a + 2;
    const relatedAfter = [`${CONSULTANT}: ${text.reason}`, ...relatedBefore];
    for (const page of fixture.pages) {
      await impactAt(page, t, live);
      const item = scopeObjection(page, 1);
      await expect(item).toHaveAttribute("data-objection-status", "accepted");
      await expect(status(page, 1)).toHaveText(acceptedLine(a, CONSULTANT, t));
      const resolution = item.locator("#impact-scope-objection-1-resolution");
      await expect(resolution.getByRole("heading", { level: 5, name: "Judgments that decided it", exact: true })).toBeVisible();
      await expect(resolution.locator("li")).toHaveCount(3);
      for (const line of [decidedBy(OWNER, "Accept", text.ownerAccept, a), decidedBy(OBSERVER, "Accept", text.observerAccept, a), decidedBy(CONSULTANT, "Accept", text.reason, a)]) {
        await expect(resolution.locator("li").filter({ hasText: line })).toHaveCount(1);
      }
      await expect(related(page)).toHaveText(relatedAfter);
      const row = impactChange(page, t);
      await expect(row).toHaveAttribute("data-change-kinds", "participation_scope_accepted");
      await expect(row.locator(`#impact-change-v${t}-causes > li`)).toHaveText([rowCause(CONSULTANT, 1)]);
      await expect(row.locator(`#impact-change-v${t}-reason`)).toHaveText(`Reason: ${text.reason}`);
      await expect(row.getByRole("link", { name: "Open the participation objection", exact: true })).toHaveAttribute("href", /#impact-scope-objection-1$/);
      await expect(row.locator(`#impact-change-v${t}-official-1-reconsideration`)).toHaveText("This change opened reconsideration 1.");
      // No one is named as the changer of an accepted objection (after the positive row lines above).
      await expect(row.locator(`#impact-change-v${t}-by`)).toHaveCount(0);
    }
    const accepted = await Promise.all(acceptedReads);
    for (const read of accepted) expect(read.value.topic_version).toBe(t);
    const decided = objection(accepted[2].value, 1);
    expect(decided.version).toBe(observerAccepted.result.version);
    expect(Object.keys(decided.resolution!).sort()).toEqual(resolutionKeys);
    expect(decided.resolution).toMatchObject({ outcome: "accepted", topic_version: a, related_from_topic_version: t });
    expect(decided.resolution!.judgments.map(judgment => [judgment.party, judgment.judgment]).sort()).toEqual([[CONSULTANT, "accept"], [OBSERVER, "accept"], [OWNER, "accept"]]);
    expect(accepted[2].value.scope.related.map(member => member.handle)).toEqual([CONSULTANT, OBSERVER, OWNER]);
    expect(accepted[2].value.scope).toMatchObject({ viewer_may_raise: false, viewer_open_objection: null });
    expect(accepted[2].value.changes[0]).toMatchObject({
      topic_version: t, kinds: ["participation_scope_accepted"], causes: [rowCause(CONSULTANT, 1)], reason: text.reason, changed_by: null, scope_objection: 1,
      official: { official_version: 1, reconsideration: { reconsideration: 1, opened_by_this_change: true } },
    });

    // S-02: the consultant is a related member with their participation reason, the irreversible execution is halted with the
    // 5.9 request, the official view shows the reconsideration this change opened, and the objector is told the result.
    for (const page of fixture.pages) {
      const halted = executionsRead<ExecutionsRead>(page, topic, value => value.executions.find(execution => execution.number === 1)?.state === "halted");
      const list = await openTopicAttention<AttentionList>(page, topic);
      await noSurfaceCodes(page);
      await expect(page.locator(`#related-member-${CONSULTANT}`)).toHaveText(`${CONSULTANT}: ${text.reason}`);
      await expect(relatedMembers(page)).toHaveCount(3);
      // The executions are on the impact area: its first visit after the overview's load reads them.
      await goToArea(page, "impact");
      await halted;
      await expect(executionItem(page, 1)).toHaveAttribute("data-execution-state", "halted");
      await expect(executionItem(page, 1).locator("#execution-1-state")).toHaveText(haltedState);
      await expect(executionRequest(page, 1)).toHaveText(haltedOpen(t, 1, 1));
      expect(scopeReasons(list)).toEqual(page === consultant ? [acceptedReason(1)] : []);
    }
    await goToArea(consultant, "overview");
    await openOfficialView(consultant);
    const view = officialContent(consultant);
    await expect(view.locator("#official-current-heading")).toHaveText("Official version 1 (under reconsideration)");
    await expect(reconsiderationRecord(view, "official", 1).locator("li[data-opened]")).toHaveText([opened(t, scopeCause(CONSULTANT, t, 1))]);
    await consultant.getByRole("button", { name: "Exploration view", exact: true }).click();
    await expect(consultant.getByRole("button", { name: "Exploration view", exact: true })).toHaveAttribute("aria-pressed", "true");

    // The new agreement needs all three related members: two agreements do not enable the preview, the third does. The understanding
    // checks are on the understanding area, the statements and the preview on the decision area.
    const question = `What does the pilot include ${unique}?`;
    const observerSecrets = [`Observer understands the new scope ${unique}`, `Observer rechecked the new scope ${unique}`, `Observer agrees with the operators ${unique}`];
    for (const page of fixture.pages) await goToArea(page, "understanding");
    await checkUnderstanding(owner, question, `Owner understands the new scope ${unique}`, `Owner rechecked the new scope ${unique}`);
    await checkUnderstanding(observer, question, observerSecrets[0], observerSecrets[1]);
    for (const page of [owner, observer]) await goToArea(page, "decision");
    await stateDecision(owner, "Agree", "RelatedMembers", `Owner agrees with the operators ${unique}`);
    await stateDecision(observer, "Agree", "Holder", observerSecrets[2]);
    await expect(previewOpener(owner)).toHaveAttribute("aria-disabled", "true");
    await checkUnderstanding(consultant, question, `Consultant understands the pilot ${unique}`, `Consultant checked the pilot ${unique}`);
    await goToArea(consultant, "decision");
    await stateDecision(consultant, "Agree", "Holder", `Consultant agrees to run the rollout ${unique}`);
    for (const page of fixture.pages) await expect(decisionPanel(page).getByText("Consensus — all 3 related members agree to wording v1.", { exact: true })).toBeVisible(live);
    // A second tab of the consultant keeps the overview open from before the reofficialization, with the halt request still open.
    const watcher = await consultant.context().newPage();
    await openTopic(watcher, topic);
    await goToArea(watcher, "impact");
    await expect(executionItem(watcher, 1)).toHaveAttribute("data-execution-state", "halted");
    await expect(executionRequest(watcher, 1)).toHaveText(haltedOpen(t, 1, 1));
    const watcherUrl = watcher.url();
    await watcher.evaluate(() => { Reflect.set(window, "__pinned", true); });
    await openPreview(observer);
    const again = await officialize(observer);
    expect(again.response.ok(), await again.response.text()).toBe(true);
    expect((await again.response.json()).official_version).toBe(2);
    for (const page of fixture.pages) await expect(page.locator("#decision-official-status")).toHaveText(statusLine(2, t), live);

    // Reofficializing closes reconsideration 1 but does not lift the halt (5.9); the consultant's overview, open since before, shows
    // it live without navigating.
    await expect(executionRequest(watcher, 1)).toHaveText(haltedClosed(t, 1, 1), live);
    await expect(executionItem(watcher, 1)).toHaveAttribute("data-execution-state", "halted");
    expect(watcher.url()).toBe(watcherUrl);
    expect(await watcher.evaluate(() => Reflect.get(window, "__pinned"))).toBe(true);
    await watcher.close();
    await goToArea(consultant, "impact");
    await expect(executionItem(consultant, 1)).toHaveAttribute("data-execution-state", "halted");
    await expect(executionRequest(consultant, 1)).toHaveText(haltedClosed(t, 1, 1));
    await goToArea(consultant, "overview");
    await openOfficialView(consultant);
    await expect(view.locator("#official-current-heading")).toHaveText("Official version 2 (current)", live);
    await expect(reconsiderationRecord(view, "official", 1)).toHaveAttribute("data-reconsideration-state", "reofficialized");
    await expect(reconsiderationRecord(view, "official", 1)).toContainText(reofficializedLine(1, 1, 2, t));
    await noLeaks(consultant, [...official.secrets.observer, ...observerSecrets]);
  } finally { await fixture.close(); }
});

test("a rejected objection leaves the scope and topic as they were, a lost raise is confirmed with the same request, retries are authorized first and a later objection gets a new number", async ({ browser }) => {
  test.setTimeout(240_000);
  const fixture = await open(browser, "rejected");
  try {
    const [owner, observer, consultant] = fixture.pages;
    const { unique } = fixture;
    // A topic the consultant is not a member of, seeded first; the topic under test seeds the consultant's account.
    const outside = seedTopicAccounts(fixture.directory, `scope-objection-outside-${unique}`, {
      owner: OWNER, title: `Scope objection outside ${unique}`, purpose: "Keep a topic without the consultant", members: [OBSERVER],
      related: [{ handle: OWNER, reason: `Owns the outside topic ${unique}` }],
    }).topic;
    const { topic } = seed(fixture);
    await signInAll(fixture.pages);
    const text = {
      impact: `The decision changes my weekly reports ${unique}`, reason: `I compile the pilot reports ${unique}`, ownerReject: `Reports stay as they are ${unique}`,
      observerReject: `The reports are out of scope ${unique}`, consultantReject: `I can follow the decision without joining ${unique}`,
      impact2: `The decision now changes my audits ${unique}`, reason2: `I audit the pilot teams ${unique}`,
    };
    const reads = await Promise.all(fixture.pages.map(page => openImpactReview<ImpactReviewRead>(page, topic)));
    const a = reads[0].value.topic_version;

    // The raise commits but its response is lost. The form stays open with its inputs and the unknown line through the live refresh that
    // shows the objection open, Read again and an area move, and its same submission resends the exact retained request, which returns the
    // original receipt without a second objection.
    let lost: Lost | undefined;
    await consultant.route("**/*raise_scope_objection*", async route => {
      const response = await route.fetch();
      lost = { request: route.request(), body: route.request().postData() ?? "", ok: response.ok(), text: await response.text() };
      await route.abort("failed");
    }, { times: 1 });
    const raise = await fillScopeObjection(consultant, text.impact, text.reason);
    await raise.getByRole("button", { name: "Submit objection", exact: true }).click();
    const raiseStatus = formStatus(consultant, "raise-scope-objection");
    await expect(raiseStatus).toHaveText(formUnknown);
    await expect(raiseStatus).toHaveAttribute("role", "alert");
    expect(lost).toBeDefined();
    expect(lost!.ok, lost!.text).toBe(true);
    const raiseBody = JSON.parse(lost!.body) as { request: RaiseScopeObjectionRequest };
    expect(raiseBody.request).toEqual({ command_id: commandId, topic_id: topic, impact: text.impact, reason: text.reason });
    const lostResult = JSON.parse(lost!.text) as ScopeObjectionResult;
    expect(lostResult).toMatchObject({ objection: 1, version: 2, outcome: null });
    for (const page of fixture.pages) await expect(scopeObjection(page, 1)).toHaveAttribute("data-objection-status", "reviewing", live);
    const reloaded = await reloadImpact(consultant);
    expect(reloaded.scope.objections.map(item => item.objection)).toEqual([1]);
    const raiseOpener = formOpener(impactScope(consultant), "Object to the participation scope");
    const submit = raise.getByRole("button", { name: "Submit objection", exact: true });
    // The read shows the objection open, yet its opener, form, inputs and unknown line stay until the same submission confirms it.
    const kept = async () => {
      await expect(impactScope(consultant).locator("#scope-objection-open")).toHaveText(openNotice(1));
      await expect(raiseOpener).toHaveAttribute("aria-expanded", "true");
      await expect(formRegion(consultant, "raise-scope-objection")).toBeVisible();
      await expect(raiseStatus).toHaveText(formUnknown);
      await expect(raise.getByRole("textbox", { name: "How the decision affects you", exact: true })).toHaveValue(text.impact);
      await expect(raise.getByRole("textbox", { name: "Why you should take part", exact: true })).toHaveValue(text.reason);
      await expect(submit).toBeEnabled();
    };
    await kept();
    await goToArea(consultant, "overview");
    await goToArea(consultant, "impact");
    await kept();
    const confirmed = await impactSubmit<RaiseScopeObjectionRequest, ScopeObjectionResult>(consultant, raise, "Object to the participation scope", impactCommit("raise_scope_objection"));
    expect(confirmed.request.postData()).toBe(lost!.body);
    expect({ objection: confirmed.result.objection, version: confirmed.result.version, outcome: confirmed.result.outcome }).toEqual({ objection: 1, version: 2, outcome: null });
    await expect(formOutcome(consultant, "raise-scope-objection")).toHaveText(scopeRaisedLine(1));
    await expect(scopeObjection(consultant, 1)).toBeFocused();
    await expect(raiseOpener).toHaveCount(0);
    await expect(raiseStatus).toHaveCount(0);
    expect((await reloadImpact(consultant)).scope.objections.map(item => item.objection)).toEqual([1]);

    // The owner's and the observer's Reject leave it unresolved while the objector's own Accept stands.
    await judgeScopeObjection(owner, 1, "Reject", text.ownerReject, CONSULTANT);
    for (const page of fixture.pages) await expect(status(page, 1)).toHaveText(differ, live);
    const observerRejected = await judgeScopeObjection(observer, 1, "Reject", text.observerReject, CONSULTANT);
    expect(observerRejected.result.outcome).toBeNull();
    for (const page of fixture.pages) {
      await expect(parties(page, 1)).toHaveText([
        stated(OWNER, ROLES.owner, "Reject", text.ownerReject, a), stated(CONSULTANT, ROLES.objector, "Accept", text.reason, a),
        stated(OBSERVER, ROLES.related, "Reject", text.observerReject, a),
      ], live);
      await expect(status(page, 1)).toHaveText(differ);
    }

    // The objector's own Reject makes every judgment the same: rejected, with the topic and the scope unchanged.
    const rejected = await judgeScopeObjection(consultant, 1, "Reject", text.consultantReject, CONSULTANT);
    expect(rejected.result).toMatchObject({ objection: 1, outcome: "rejected" });
    for (const page of fixture.pages) {
      await expect(scopeObjection(page, 1)).toHaveAttribute("data-objection-status", "rejected", live);
      await expect(status(page, 1)).toHaveText(rejectedLine(a));
      await impactAt(page, a);
      await expect(impactReview(page).locator("#impact-review-empty")).toBeVisible();
      await expect(impactReview(page).locator("ol#impact-changes > li")).toHaveCount(0);
    }
    const list = await openTopicAttention<AttentionList>(consultant, topic);
    await noSurfaceCodes(consultant);
    expect(scopeReasons(list)).toEqual([rejectedReason(1)]);
    await expect(relatedMembers(consultant)).toHaveCount(2);
    await expect(consultant.locator(`#related-member-${CONSULTANT}`)).toHaveCount(0);
    await openImpactReview(consultant, topic);

    // The original raise request returns its first receipt and records no second objection.
    const repeated = await replay(consultant, lost!.request, raiseBody);
    expect(repeated.ok, repeated.text).toBe(true);
    expect(JSON.parse(repeated.text)).toMatchObject({ objection: 1, version: 2, outcome: null });
    expect((await reloadImpact(consultant)).scope.objections.map(item => item.objection)).toEqual([1]);
    await expect(impactScope(consultant).locator("ol#impact-scope-objections > li")).toHaveCount(1);

    // After the rejection the consultant may object again; the new objection is number 2, listed first.
    const second = await raiseScopeObjection(consultant, text.impact2, text.reason2);
    expect(second.result).toMatchObject({ objection: 2, version: 2, outcome: null });
    await expect(scopeObjection(consultant, 2)).toHaveAttribute("data-objection-status", "reviewing", live);
    await expect(impactScope(consultant).locator("ol#impact-scope-objections > li")).toHaveCount(2);
    expect(await impactScope(consultant).locator("ol#impact-scope-objections > li").evaluateAll(items => items.map(item => item.id))).toEqual(["impact-scope-objection-2", "impact-scope-objection-1"]);

    // Retries under new commands are judged on current facts.
    const fresh = (body: { request: object }, change: object = {}) => ({ request: { ...body.request, command_id: randomUUID(), ...change } });
    const open2 = await replay(consultant, lost!.request, fresh(raiseBody));
    expect(open2.ok).toBe(false);
    expect(open2.text).toContain(alreadyOpen);
    const ownRelated = await replay(owner, lost!.request, fresh(raiseBody));
    expect(ownRelated.ok).toBe(false);
    expect(ownRelated.text).toContain(alreadyRelated);
    await expect(scopeObjection(observer, 2)).toHaveAttribute("data-objection-status", "reviewing", live);
    const latest = await reloadImpact(observer);
    const decidedAgain = await replay(observer, observerRejected.request, fresh(observerRejected.payload, { version: objection(latest, 1).version }));
    expect(decidedAgain.ok).toBe(false);
    expect(decidedAgain.text).toContain(alreadyDecided);
    const stale = await replay(observer, observerRejected.request, fresh(observerRejected.payload, { objection: 2, version: 1 }));
    expect(stale.ok).toBe(false);
    expect(stale.text).toContain(conflict);
    const unchanged = await reloadImpact(observer);
    expect(objection(unchanged, 2)).toMatchObject({ version: 2, status: "reviewing", stated: 1 });
    expect(objection(unchanged, 1)).toMatchObject({ version: objection(latest, 1).version, status: "rejected" });
    await expect(status(observer, 2)).toHaveText(reviewing(CONSULTANT));
    await expect(parties(observer, 2)).toHaveText([
      notStated(OWNER, ROLES.owner), stated(CONSULTANT, ROLES.objector, "Accept", text.reason2, a), notStated(OBSERVER, ROLES.related),
    ]);

    // A topic the consultant is not a member of answers like an unknown topic, for the command and the screen.
    const foreign = await replay(consultant, lost!.request, fresh(raiseBody, { topic_id: outside }));
    const unknown = await replay(consultant, lost!.request, fresh(raiseBody, { topic_id: randomUUID() }));
    expect(foreign.ok).toBe(false);
    expect(foreign.text).toContain("not found");
    expect(foreign).toEqual(unknown);
    expect(foreign.text).not.toContain(outside);
    const outsideAnswer = await unavailable(consultant, outside);
    expect(await unavailable(consultant, randomUUID())).toBe(outsideAnswer);
    await noLeaks(consultant, [`Scope objection outside ${unique}`, `Owns the outside topic ${unique}`]);
  } finally { await fixture.close(); }
});

test("a removed party's judgment stops counting, the remaining parties decide again, an accepted objection without official content opens nothing, a lost judgment is confirmed with the same request and later scope changes leave the record as decided", async ({ browser }) => {
  test.setTimeout(240_000);
  const fixture = await open(browser, "parties");
  try {
    const [owner, observer, consultant] = fixture.pages;
    const { unique } = fixture;
    const { topic, ownerId } = seed(fixture);
    await signInAll(fixture.pages);
    const text = {
      ownerReason: `Owns pilot scope ${unique}`, observerReason: `Reviews pilot evidence ${unique}`,
      impact: `The decision moves my support shifts ${unique}`, reason: `I staff the pilot support desk ${unique}`,
      ownerAccept: `Support is part of the pilot ${unique}`, observerReject: `Support joins later ${unique}`, ownerAgain: `Support still belongs in the pilot ${unique}`,
    };
    const membership = (action: "remove" | "admit" | "relate", extra: string[] = []) =>
      run(["admin", "topic-member", action, "--topic", topic, "--actor-id", ownerId, "--member-handle", OBSERVER, ...extra]);
    const reads = await Promise.all(fixture.pages.map(page => openImpactReview<ImpactReviewRead>(page, topic)));
    const a = reads[0].value.topic_version;
    await raiseScopeObjection(consultant, text.impact, text.reason);
    for (const page of [owner, observer]) await expect(status(page, 1)).toHaveText(reviewing(CONSULTANT), live);
    await judgeScopeObjection(owner, 1, "Accept", text.ownerAccept, CONSULTANT);
    await expect(status(observer, 1)).toHaveText(missing(2, 3), live);
    await judgeScopeObjection(observer, 1, "Reject", text.observerReject, CONSULTANT);
    for (const page of [owner, consultant]) await expect(status(page, 1)).toHaveText(differ, live);

    // Removing the observer drops their Reject: the two remaining parties agree but no judgment decided it, so it stays unresolved.
    const removedReads = [owner, consultant].map(page => impactRead<ImpactReviewRead>(page, value => objection(value, 1)?.parties.length === 2));
    membership("remove");
    for (const page of [owner, consultant]) {
      await impactAt(page, a + 1, cliLive);
      await expect(parties(page, 1)).toHaveText([
        stated(OWNER, ROLES.owner, "Accept", text.ownerAccept, a), stated(CONSULTANT, ROLES.objector, "Accept", text.reason, a),
      ], live);
      await expect(status(page, 1)).toHaveText(partiesChanged);
      await expect(scopeObjection(page, 1)).toHaveAttribute("data-objection-status", "unresolved");
    }
    for (const read of await Promise.all(removedReads)) expect(objection(read.value, 1)).toMatchObject({ status: "unresolved", pending: "parties_changed", stated: 2, required: 2 });
    const ownerList = await openTopicAttention<AttentionList>(owner, topic);
    await noSurfaceCodes(owner);
    expect(scopeReasons(ownerList)).toEqual([]);

    // The overview's context summary links to the participation scope section of S-09.
    const scopeLink = owner.locator("a#participation-scope-link");
    await expect(scopeLink).toHaveText("Participation scope and objections");
    await expect(scopeLink).toHaveAttribute("href", `/topics/${topic}/impact#impact-scope`);
    const linked = await openImpactReview<ImpactReviewRead>(owner, topic, () => scopeLink.click());
    await expect(owner).toHaveURL(new RegExp(`/topics/${topic}/impact#impact-scope$`));
    await expect(impactScope(owner)).toBeInViewport();
    const version = objection(linked.value, 1).version;

    // The owner states Accept again; the commit is accepted but its response is lost. The form stays open with its inputs and the unknown
    // line through the live refresh that shows the objection accepted and Read again, and its same submission resends the exact retained
    // request, which returns the original receipt.
    let lost: Lost | undefined;
    await owner.route("**/*judge_scope_objection*", async route => {
      const response = await route.fetch();
      lost = { request: route.request(), body: route.request().postData() ?? "", ok: response.ok(), text: await response.text() };
      await route.abort("failed");
    }, { times: 1 });
    const judge = await fillScopeJudgment(owner, 1, "Accept", text.ownerAgain);
    await judge.getByRole("button", { name: "Submit judgment", exact: true }).click();
    const unknown = formStatus(owner, "judge-scope-objection-1");
    await expect(unknown).toHaveText(formUnknown);
    await expect(unknown).toHaveAttribute("role", "alert");
    expect(lost).toBeDefined();
    expect(lost!.ok, lost!.text).toBe(true);
    const lostBody: { request: JudgeScopeObjectionRequest } = JSON.parse(lost!.body);
    expect(lostBody.request).toEqual({ command_id: commandId, topic_id: topic, objection: 1, version, judgment: "accept", reason: text.ownerAgain });
    const lostResult = JSON.parse(lost!.text) as ScopeObjectionResult;
    expect(lostResult).toMatchObject({ objection: 1, outcome: "accepted" });
    for (const page of [owner, consultant]) await expect(scopeObjection(page, 1)).toHaveAttribute("data-objection-status", "accepted", live);
    expect(objection(await reloadImpact(owner), 1)).toMatchObject({ status: "accepted", version: lostResult.version });
    // The read shows the objection decided, yet its judgment opener, form, inputs and unknown line stay.
    const judgeOpener = formOpener(scopeObjection(owner, 1), "Judge objection 1");
    await expect(judgeOpener).toHaveAttribute("aria-expanded", "true");
    await expect(formRegion(owner, "judge-scope-objection-1")).toBeVisible();
    await expect(unknown).toHaveText(formUnknown);
    await expect(judge.getByRole("radio", { name: "Accept", exact: true })).toBeChecked();
    await expect(judge.getByRole("textbox", { name: "Reason for your judgment", exact: true })).toHaveValue(text.ownerAgain);
    await expect(judge.getByRole("button", { name: "Submit judgment", exact: true })).toBeEnabled();
    const confirmed = await impactSubmit<JudgeScopeObjectionRequest, ScopeObjectionResult>(
      owner, judge, "Judge objection 1", impactCommit("judge_scope_objection", scopeJudgedLine("accepted", CONSULTANT)),
    );
    expect(confirmed.request.postData()).toBe(lost!.body);
    expect({ objection: confirmed.result.objection, version: confirmed.result.version, outcome: confirmed.result.outcome }).toEqual({ objection: 1, version: lostResult.version, outcome: "accepted" });
    await expect(formOutcome(owner, "judge-scope-objection-1")).toHaveText(scopeJudgedLine("accepted", CONSULTANT));
    await expect(scopeObjection(owner, 1)).toBeFocused();
    await expect(judgeOpener).toHaveCount(0);
    await expect(unknown).toHaveCount(0);

    // Accepted once: the consultant is related from Topic v{a+3}; without official content no reconsideration opens.
    const t = a + 3;
    for (const page of [owner, consultant]) {
      await impactAt(page, t, live);
      await expect(status(page, 1)).toHaveText(acceptedLine(a + 1, CONSULTANT, t));
      await expect(scopeObjection(page, 1).locator("#impact-scope-objection-1-resolution li")).toHaveCount(2);
      await expect(impactReview(page).locator('ol#impact-changes > li[data-change-kinds="participation_scope_accepted"]')).toHaveCount(1);
      const row = impactChange(page, t);
      await expect(row.locator(`#impact-change-v${t}-causes > li`)).toHaveText([rowCause(CONSULTANT, 1)]);
      // No official content was recorded: no official section and no reconsideration line (after the positive cause above).
      await expect(row.getByRole("heading", { name: "Official content", exact: true })).toHaveCount(0);
      await expect(row.locator('[id$="-reconsideration"]')).toHaveCount(0);
      await expect(impactReview(page).locator("#impact-reconsideration")).toHaveCount(0);
    }
    const settled = await reloadImpact(owner);
    expect(objection(settled, 1).resolution).toMatchObject({ outcome: "accepted", topic_version: a + 1, related_from_topic_version: t });
    expect(objection(settled, 1).resolution!.judgments.map(judgment => [judgment.party, judgment.judgment, judgment.reason]).sort()).toEqual([
      [CONSULTANT, "accept", text.reason], [OWNER, "accept", text.ownerAgain],
    ]);
    await openTopicAttention<AttentionList>(owner, topic);
    await noSurfaceCodes(owner);
    await expect.poll(async () => (await relatedMembers(owner).allInnerTexts()).sort()).toEqual([`${CONSULTANT}: ${text.reason}`, `${OWNER}: ${text.ownerReason}`]);
    await openImpactReview(owner, topic);

    // Admitting and relating the observer again changes the scope, not the decided objection.
    membership("admit");
    membership("relate", ["--reason", text.observerReason]);
    await impactAt(owner, t + 2, cliLive);
    await expect(related(owner)).toHaveText([`${CONSULTANT}: ${text.reason}`, `${OBSERVER}: ${text.observerReason}`, `${OWNER}: ${text.ownerReason}`], live);
    await expect(scopeObjection(owner, 1)).toHaveAttribute("data-objection-status", "accepted");
    await expect(status(owner, 1)).toHaveText(acceptedLine(a + 1, CONSULTANT, t));
    await expect(scopeObjection(owner, 1).locator("#impact-scope-objection-1-resolution li")).toHaveCount(2);
    await expect(impactScope(owner).locator("ol#impact-scope-objections > li")).toHaveCount(1);
  } finally { await fixture.close(); }
});

/** Three signed-out pages (owner, observer, consultant) and a temporary directory. */
async function open(browser: Browser, label: string): Promise<Fixture> {
  const directory = mkdtempSync(join(tmpdir(), `ideapot-scope-objection-${label}-`));
  const contexts = await Promise.all(handles.map(() => browser.newContext()));
  try {
    const pages = await Promise.all(contexts.map(context => context.newPage()));
    return {
      directory, unique: randomUUID(), pages,
      close: async () => { await Promise.all(contexts.map(context => context.close())); rmSync(directory, { recursive: true, force: true }); },
    };
  } catch (error) {
    await Promise.all(contexts.map(context => context.close()));
    rmSync(directory, { recursive: true, force: true });
    throw error;
  }
}

/** Seeds a topic owned by `tracer_owner` with the owner and the observer related and the consultant a member who is not related. */
function seed(fixture: Fixture): { topic: string; ownerId: string } {
  const { unique } = fixture;
  const seeded = seedTopicAccounts(fixture.directory, `scope-objection-${unique}`, {
    owner: OWNER, title: `Scope objection ${unique}`, purpose: "Decide who takes part in the pilot decision", members: [OBSERVER, CONSULTANT],
    related: [{ handle: OWNER, reason: `Owns pilot scope ${unique}` }, { handle: OBSERVER, reason: `Reviews pilot evidence ${unique}` }],
  });
  return { topic: seeded.topic, ownerId: seeded.accountId(OWNER) };
}

async function signInAll(pages: Page[]) {
  for (const [index, page] of pages.entries()) await signIn(page, handles[index], passwords[index]!);
}

/**
 * Visits S-09 of `topic` and returns the topic read's answer: the frame's one refusal screen, with no impact area or participation scope
 * (the impact read never starts in a refused frame).
 */
async function unavailable(page: Page, topic: string): Promise<string> {
  const answer = await refusedTopicRead(page, routes.impact(topic), topic);
  await expect(page.locator("section#impact-scope")).toHaveCount(0);
  return answer;
}
