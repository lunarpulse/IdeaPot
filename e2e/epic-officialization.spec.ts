import { mkdtempSync, rmSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { randomUUID } from "node:crypto";
import { expect, test } from "@playwright/test";
import type { Browser, BrowserContext, Page, Request } from "@playwright/test";
import {
  noSurfaceCodes, agreeOnWording, attentionRead, attentionReasons, attentionText, checkUnderstanding, commandId, commit, contextHeader, contextSummary, decisionPanel,
  executionItem, executionRequest, executions, executionsRead, expectTopicVersion, expectTopicVersionOf, form, formOpener, formOutcome, formRegion, goToArea, haltedClosed, haltedOpen, haltedState, holds,
  impactAt, impactChange, impactRead, impactReview, impactScope, importArtifact, itemByKey, judgeScopeObjection, kinds, linkArtifact, live, missing,
  noLeaks, officialContent, officialize, opened, openDecision, openDisclosure, openEvidence, openHeading, openImpactReview, openOfficialView, openPreview,
  openRefinement, openSession, openTopic, openTopicAttention, premiseStatus, previewOpener, previewRegion, probe, raiseScopeObjection,
  readAgainReflected, reconsiderationPanel, reconsiderationRecord, recordProgress, refinementRegion, refusedTopicRead, registerExecution, relatedMembers,
  remaining, reofficializedLine, routes, run, scopeJudgedLine, scopeObjection, seedPremiseClaims, seedTopicAccounts,
  settledTopicText, shownTopicVersion, signIn, stateDecision, stateJudgment, submitRefinement, suggestWording, topicVersion, wordingClarification, workbench,
  workbenchRoot, workspaceNav,
  closedByOfficial,
  importedImpactText,
} from "./support";
import { pin } from "./support";
import type { DecisionFixture } from "./support";

const handles = ["tracer_owner", "tracer_observer", "tracer_consultant", "minseo"] as const;
const [OWNER, OBSERVER, CONSULTANT] = handles;
const passwords = [process.env.TRACER_OWNER_PASSWORD, process.env.TRACER_OBSERVER_PASSWORD, process.env.TRACER_CONSULTANT_PASSWORD, process.env.DEMO_MINSEO_PASSWORD];
if (!process.env.IDEAPOT_CLI || passwords.some(value => !value) || !process.env.DEMO_JIMIN_PASSWORD) {
  throw new Error("Set IDEAPOT_CLI, all three TRACER account passwords, DEMO_MINSEO_PASSWORD and DEMO_JIMIN_PASSWORD");
}
type AttentionList = { items: { item_key: string; reason: string }[] };
type ExecutionRead = { executions: { number: number; state: string; held: { round: number }[]; judgment_request?: { topic_version: number } }[] };
type ImpactRead = {
  topic_version: number;
  changes: { topic_version: number; kinds: string[]; artifacts: { number: number; artifact_version: number }[]; claims: unknown[];
    executions: { judgment_request?: { topic_version: number } }[]; scope_objection?: number; changed_by: string | null;
    official: { official_version: number; reconsideration: { reconsideration: number; opened_by_this_change: boolean } } | null }[];
  scope: { objections: { objection: number; status: string }[] };
};
// Exact component/service strings: agreement.rs, official.rs, impact.rs, premise.rs,
// context_reason.rs, execution.rs and scope_objection.rs; sibling specs exercise the base variants.
const statusLine = (o: number, w: number, t: number) => `Official version ${o} records decision wording v${w} at Topic v${t}. Read it in the Official view of the topic workbench.`;
const consensusOn = (n: number, w: number) => `Consensus — all ${n} related members agree to wording v${w}.`;
const statusNeeded = (w: number, t: number) => `Premise changed — review needed. A premise of decision wording v${w} changed at Topic v${t}.`;
const premiseCause = (q: string, p: string, t: number) => `Premise changed — review needed: “${q}”, on which decision premise “${p}” depends, changed from Conditional assumption to Uncertainty at Topic v${t}.`;
const conditionCause = (q: string, p: string, t: number) => `Premise changed — review needed: the condition of “${q}”, on which decision premise “${p}” depends, changed at Topic v${t}.`;
const added = (t: number, s: string) => `Added while open — Topic v${t}: ${s}`;
const scopeCause = (o: string, t: number, n: number) => `Participation scope changed: ${o} became a related member at Topic v${t} after participation objection ${n} was accepted.`;
const pastAgreement = (a: number, r: number, t: number) => `This is the past agreement, recorded at Topic v${a}. Reconsideration ${r} opened at Topic v${t} after a recorded change; the official content stays recorded and is not deleted. A new agreement becomes official only when every related member agrees again and it is officialized.`;
const closesOnOfficialize = (r: number, n: number) => `Officializing closes reconsideration ${r}. Official version ${n} then stays as a past official version.`;
const newAgreement = (t: number, r: number, p: number) => `New agreement: officialized at Topic v${t} after reconsideration ${r} of official version ${p}.`;
const reconsidered = (r: number, m: number, t: number) => `Reconsidered after a recorded change (reconsideration ${r}); replaced by official version ${m} at Topic v${t}.`;
const openLine = (r: number, n: number, t: number) => `Reconsideration ${r} of official version ${n} — open since Topic v${t}`;
const base = (w: number, t: number) => `Refining decision wording v${w} at Topic v${t}. Any difference from it, even a typo fix, is a change of meaning or conditions: it is submitted as a new wording version, every related member must state on it again, and it cannot be officialized directly.`;
const changed = (w: number, fields: string) => `Changed from decision wording v${w}: ${fields}. This cannot be officialized directly.`;
const blocked = "Your refinement changes the agreed wording, conditions or uncertainty, so this preview cannot be officialized. Submit the refinement as a new wording version, or discard it to officialize the preview as it is.";
const submitted = (w: number) => `Submitted as decision wording v${w}. It is not official: every related member must state on it again before it can be officialized.`;
const reviewNeeded = (w: number, p: number) => `Review needed: decision wording v${w} replaces v${p}. Statements on earlier wording do not count; every related member must state on v${w}.`;
const allStated = (w: number) => `Every related member has stated on decision wording v${w}.`;
const stoppedState = "Execution state: Stopped. Progress and completion are refused until every required judge states Resume.";
const neededOpen = (t: number, v: number, r: number) => `Judgment needed since Topic v${t}: official version ${v} is under reconsideration (reconsideration ${r}). This execution is reversible, so it may continue while every required judge states a judgment with its risk and conditions.`;
const impactHalted = (r: number, v: number) => `Halted pending judgment since reconsideration ${r} of official version ${v}.`;
const impactNeeded = (r: number, v: number) => `Judgment needed since reconsideration ${r} of official version ${v}; reversible, so it may continue.`;
const haltedReason = (n: number, r: number, v: number) => `Execution ${n} is halted pending a joint judgment after reconsideration ${r} of official version ${v} opened.`;
const neededReason = (n: number, r: number, v: number) => `Execution ${n} needs a joint judgment after reconsideration ${r} of official version ${v} opened.`;
const ownerRole = "topic owner and required judge for the affected executions";
const relatedRole = (t: number) => `related member: statements and understanding checks before Topic v${t} do not count`;
const determined = (w: number) => `Determined: this change reaches a premise of decision wording v${w}.`;
const undetermined = (w: number, t: number) => `Undetermined: no premise of decision wording v${w} is linked to this change. Statements and understanding checks from before Topic v${t} no longer count because the topic context changed.`;
const pastAgreement2 = (w: number, t: number) => `Past agreement: every related member agreed on decision wording v${w} at Topic v${t}. It does not count after this change.`;
const newAgreement2 = (w: number, t: number) => `New agreement: every related member agreed on decision wording v${w} at Topic v${t}.`;
const noAgreement = (t: number, a: number, n: number, w: number) => `No agreement at Topic v${t} yet: ${a} of ${n} related members agreed on decision wording v${w}.`;
const currentOfficial = (o: number, w: number, t: number) => `Current official version ${o}: decision wording v${w}, officialized at Topic v${t}.`;
const officialWhen = (o: number, w: number, t: number) => `Official version ${o} was the current official content when this change happened: decision wording v${w}, officialized at Topic v${t}.`;
const replacedBy = (o: number) => `It is a past official version now; official version ${o} replaced it.`;
const officialUndetermined = "Undetermined: no premise of its decision wording is linked to this change.";
const checkedBefore = (t: number) => `Your understanding check at Topic v${t} no longer counts after this change.`;
const empty = "No changes with a recorded cause in this topic yet. Material revisions, withdrawals and lost original locations, corrected claims, invariant revisions and premise changes appear here.";
const reviewing = (o: string) => `Under review: only ${o} has stated a judgment. The participation scope is unchanged until the topic owner, ${o} and every related member state the same judgment.`;
const scopeMissing = (k: number, m: number) => `Unresolved: ${k} of ${m} required parties stated a judgment. The participation scope is unchanged until every required party states the same judgment.`;
const acceptedLine = (t: number, o: string, r: number) => `Accepted at Topic v${t}: every required party accepted it. ${o} is a related member from Topic v${r}.`;
const judgmentReason = (o: string, n: number) => `${o} objects to being left out of the related members (participation objection ${n}).`;
const acceptedReason = (n: number) => `Your participation objection ${n} was accepted.`;
const rowCause = (o: string, n: number) => `${o} became a related member after participation objection ${n} was accepted by every required party.`;
const premiseReason = "A premise of the decision changed — review needed.";
const reconsiderationReason = "Official version 1 is under reconsideration after a recorded change.";
const joined = "Reconsideration 1 was already open; this change was added to its causes.";

/** The key of the attention item whose reason is `reason` (the overview shows the first item as the next step and the rest in the list). */
function keyOf(list: AttentionList, reason: string): string {
  const item = list.items.find(candidate => candidate.reason === reason);
  expect(item, reason).toBeDefined();
  return item!.item_key;
}

/** The topic version the decision panel of `page` (on the decision area) shows. */
async function decisionVersion(page: Page): Promise<number> {
  return shownTopicVersion(decisionPanel(page));
}

/**
 * `noLeaks` on each of the open topic's areas that hold what the single topic page used to show at once (its executions are the impact
 * area's now); ends on the decision area.
 */
async function noLeaksOnAreas(page: Page, secrets: string[]) {
  for (const area of ["overview", "evidence", "understanding", "impact", "decision"] as const) {
    await goToArea(page, area);
    await noLeaks(page, secrets);
  }
}


/** What the old workbench root showed of `topic`: the evidence and claims area, the overview's context summary (related members) and the impact area's executions. */
async function otherTopicText(page: Page, topic: string): Promise<string> {
  await openEvidence(page, topic);
  const evidence = await settledTopicText(page, workbenchRoot(page));
  await openTopic(page, topic);
  const summary = await settledTopicText(page, contextSummary(page));
  await goToArea(page, "impact");
  return [evidence, summary, await settledTopicText(page, executions(page))].join("\n");
}

async function setup(browser: Browser, label: string, options: { other?: boolean }) {
  const directory = mkdtempSync(join(tmpdir(), `ideapot-epic-officialization-${label}-`));
  const contexts = await Promise.all(handles.map(() => browser.newContext()));
  try {
    const unique = randomUUID();
    const other = options.other ? seedTopicAccounts(directory, `kf3-other-${unique}`, {
      owner: OWNER, title: `KF-3 other topic ${unique}`, purpose: "Keep an unrelated topic unchanged", members: [OBSERVER, CONSULTANT],
      related: [{ handle: OWNER, reason: `Owns the other topic ${unique}` }],
    }).topic : undefined;
    const { topic, accountId } = seedTopicAccounts(directory, `kf3-${label}-${unique}`, {
      owner: OWNER, title: `KF-3 ${label} ${unique}`, purpose: "Change only the plan a wrong assumption affects", members: [OBSERVER, CONSULTANT],
      related: [{ handle: OWNER, reason: `Owns the pilot plan ${unique}` }, { handle: OBSERVER, reason: `Builds the pilot ${unique}` }],
    });
    const ownerId = accountId(OWNER);
    const claims = seedPremiseClaims(directory, topic, unique);
    const invariantStatement = `Keep every pilot decision auditable ${unique}`;
    const invariant = options.other ? workbench(directory, topic, OWNER, { ProposeInvariant: {
      statement: invariantStatement, source: `Audit charter ${unique}`, applicability: `Every pilot decision ${unique}`,
    } }).target_id : undefined;
    const artifact = options.other ? importArtifact(directory, OWNER, `# Pilot plan ${unique}\n\nThe plan stays unchanged when its invariant changes.\n`) : undefined;
    if (artifact && invariant) linkArtifact(OWNER, artifact.artifact_id, topic, invariant);
    run(["admin", "topic-member", "admit", "--topic", topic, "--actor-id", ownerId, "--member-handle", "minseo"]);
    const pages = await Promise.all(contexts.map(context => context.newPage()));
    const requests: Request[] = [];
    let otherBefore: string | undefined;
    for (const [index, page] of pages.entries()) {
      await signIn(page, handles[index], passwords[index]!);
      if (index === 2 && other) otherBefore = await otherTopicText(page, other);
      const loaded = page.waitForResponse(response => response.url().includes("read_topic_workbench_reflected") && response.ok());
      await openDecision(page, topic);
      requests.push((await loaded).request());
    }
    const fixture: DecisionFixture = {
      directory, unique, topic, pages, workbenchRequest: requests[0],
      close: async () => { await Promise.all(contexts.map(context => context.close())); rmSync(directory, { recursive: true, force: true }); },
    };
    return { fixture, directory, unique, topic, ownerId, claims, invariant, invariantStatement, artifact, other, otherBefore, pages, close: fixture.close };
  } catch (error) {
    await Promise.all(contexts.map(context => context.close()));
    rmSync(directory, { recursive: true, force: true });
    throw error;
  }
}

test("a premise change found by a related expert reopens the official decision, halts the irreversible execution for a joint judgment, takes in an accepted participation objection and ends in a refined new official version that only the topic's members see", async ({ browser }) => {
  test.setTimeout(360_000);
  const fixture = await setup(browser, "climax", { other: true });
  let outsiderContext: BrowserContext | undefined;
  try {
    const { topic, unique, claims, pages, invariant, invariantStatement, artifact, other, otherBefore } = fixture;
    const [owner, observer, consultant, member] = pages;
    const { p, q } = claims.text;
    const flow = await agreeOnWording(fixture.fixture, "Agree", { premise: { state: "Conditional assumption", claim: p } });
    const a = flow.topicVersion;
    await test.step("1–4: explicit consensus and the expert's officialization, two executions", async () => {
      await expect(decisionPanel(member)).toContainText("Only related members can propose wording or state on this decision.");
      await openPreview(observer);
      const result = await officialize(observer);
      expect(result.response.ok()).toBe(true);
      expect(await result.response.json()).toMatchObject({ official_version: 1 });
      for (const page of pages) await expect(page.locator("#decision-official-status")).toHaveText(statusLine(1, 1, a), live);
      for (const page of pages) await goToArea(page, "impact");
      await registerExecution(observer, { name: `Vendor contract ${unique}`, description: `Sign the pilot vendor contract ${unique}`, assignee: OBSERVER, reversibility: "irreversible" });
      await registerExecution(observer, { name: `Pilot rollout ${unique}`, description: `Roll the pilot out to two teams ${unique}`, assignee: OWNER, reversibility: "reversible" });
      for (const page of pages) await expect(executionItem(page, 2)).toBeVisible(live);
      await goToArea(member, "decision");
      await openOfficialView(member);
      await expect(member.locator("#official-current-heading")).toHaveText("Official version 1 (current)");
      await probe(member); await probe(consultant);
    });
    let t = 0;
    let premiseKey = "";
    await test.step("5–8: Topic members evidence and UI premise review atomically reopen and halt", async () => {
      await goToArea(observer, "evidence");
      const registration = await form(observer, "Register material");
      await registration.getByLabel("Material title").fill(`Team folder audit ${unique}`);
      await registration.getByLabel("Material file").setInputFiles({ name: "team-folder-audit.md", mimeType: "text/markdown", buffer: Buffer.from(`# Team folder audit ${unique}`) });
      await expect(registration).toContainText(`# Team folder audit ${unique}`);
      await registration.getByLabel("Audience").selectOption({ label: "Topic members" });
      const audit = await commit(observer, registration, "Register material");
      expect(audit.target_id).toBeTruthy();
      await goToArea(observer, "decision");
      await expectTopicVersion(decisionPanel(observer), a);
      await expect(contextHeader(observer)).toContainText(`Topic v${a}`);
      // Every member keeps the decision area and the overview open from before the review, the page itself where it already is and
      // a second tab of the same session otherwise; R reviews the claim in another tab, so R's own decision area stays open too. Each
      // overview's frame has visited the impact area once, so its executions read runs (and follows live) while the overview is shown.
      const secondTab = async (page: Page, open: (tab: Page) => Promise<void>) => {
        const tab = await page.context().newPage();
        await open(tab);
        await settledTopicText(tab);
        return tab;
      };
      const overviewTab = async (tab: Page) => { await openTopic(tab, topic); await goToArea(tab, "impact"); await goToArea(tab, "overview"); };
      for (const page of [owner, consultant]) await goToArea(page, "overview");
      const decisionViews = [await secondTab(owner, tab => openDecision(tab, topic)), observer, await secondTab(consultant, tab => openDecision(tab, topic)), member];
      const overviews = [owner, await secondTab(observer, overviewTab), consultant, await secondTab(member, overviewTab)];
      const reviewer = await secondTab(observer, tab => openEvidence(tab, topic));
      const stays = await Promise.all([...decisionViews, ...overviews].map(pin));
      const executionReads = overviews.map(page => executionsRead<ExecutionRead>(page, topic, value => value.executions.find(e => e.number === 1)?.state === "halted"));
      const attentionReads = overviews.map((page, index) => attentionRead<AttentionList>(page, topic, list => attentionReasons(list).includes(index < 2 ? reconsiderationReason : premiseReason)));
      const review = await form(reviewer.locator(`#claim-${claims.q}`), "Review claim");
      await review.getByRole("combobox", { name: "Verification state", exact: true }).selectOption("Uncertainty");
      await review.getByRole("checkbox", { name: `Team folder audit ${unique} v1`, exact: true }).check();
      await review.getByLabel("Review result", { exact: true }).fill(`Two team folders have no notes ${unique}`);
      await commit(reviewer, review, "Review claim");
      await expectTopicVersion(decisionPanel(observer), a + 1, live);
      t = await decisionVersion(observer);
      expect(t).toBe(a + 1);
      for (const page of [decisionViews[0]!, decisionViews[2]!, member]) await expectTopicVersionOf(decisionPanel(page), decisionPanel(observer));
      for (const page of decisionViews) {
        await expect(premiseStatus(page)).toHaveText(statusNeeded(1, t), live);
        await expect(page.locator("#decision-premise-changes > li")).toHaveCount(1);
        await expect(page.locator("#decision-premise-changes > li")).toContainText(premiseCause(q, p, t));
        await expect(page.locator("#decision-premise-changes")).toContainText(`Chain: “${p}” → “${q}”`);
        await expect(page.locator("#decision-reconsideration-heading")).toHaveText(openHeading(1, 1));
        await expect(page.locator("#decision-reconsideration-causes > li")).toHaveText([opened(t, premiseCause(q, p, t))]);
      }
      await expect(member.locator("#official-current-heading")).toHaveText("Official version 1 (under reconsideration)", live);
      await expect(member.locator("#official-reconsideration")).toHaveText(pastAgreement(a, 1, t));
      for (const text of [flow.wording, flow.conditions, flow.uncertainty]) await expect(officialContent(member)).toContainText(text);
      await expect(member.locator("#official-premises > li")).toHaveText([`Conditional assumption: “${p}”`]);
      await Promise.all(executionReads);
      const lists = await Promise.all(attentionReads);
      for (const stayed of stays) await stayed();
      // The executions themselves are the impact area's.
      for (const page of overviews) {
        await goToArea(page, "impact");
        await expect(executionItem(page, 1)).toHaveAttribute("data-execution-state", "halted", live);
        await expect(page.locator("#execution-1-state")).toHaveText(haltedState);
        await expect(executionRequest(page, 1)).toHaveText(haltedOpen(t, 1, 1));
        await expect(page.locator("#execution-1-judges > li")).toHaveText([`${OWNER} (topic owner, related member) — not stated in this round`, `${OBSERVER} (related member) — not stated in this round`]);
        await expect(executionItem(page, 2)).toHaveAttribute("data-judgment-request", "judgment_needed");
        await expect(page.locator("#execution-2-state")).toHaveText("Execution state: Not judged");
        await expect(executionRequest(page, 2)).toHaveText(neededOpen(t, 1, 1));
      }
      for (const tab of [decisionViews[0]!, overviews[1]!, decisionViews[2]!, overviews[3]!, reviewer]) await tab.close();
      for (const page of pages) await goToArea(page, "overview");
      for (const [index, { list }] of lists.entries()) {
        const reasons = attentionReasons(list);
        if (index < 2) expect(reasons).toEqual(expect.arrayContaining([reconsiderationReason, haltedReason(1, 1, 1), neededReason(2, 1, 1)]));
        else { expect(reasons).toContain(premiseReason); expect(reasons).not.toContain(reconsiderationReason); expect(reasons.filter(reason => /^Execution /.test(reason))).toEqual([]); }
      }
      premiseKey = keyOf(lists[1].list, premiseReason);
      for (const page of [consultant, member]) await expect.poll(() => page.evaluate(() => window.sseProbeEvents.map(event => event.notification.kind)), live).toEqual(expect.arrayContaining(["agreement", "topic", "execution"]));
      await recordProgress(owner, 2, `First team onboarded ${unique}`, false);
      await expect(executionItem(owner, 2)).toContainText("Progress: In progress");
      await goToArea(observer, "impact");
      for (const name of ["Record progress", "Record completion"]) await expect(formOpener(executionItem(observer, 1), name)).toHaveCount(0);
      await goToArea(observer, "overview");
    });
    const people = [`${OBSERVER} — ${relatedRole(t)}; assignee of Execution 1`, `${OWNER} — ${ownerRole}; ${relatedRole(t)}; assignee of Execution 2`];
    await test.step("9–10: expert and unrelated member see cause-to-impact with viewer-scoped understanding", async () => {
      const item = itemByKey(observer, premiseKey);
      await expect(item).toContainText(`Reason: ${premiseReason}`);
      await expect(item.getByRole("link")).toHaveText(["Open decision and consensus", "Open the premise", "Review the impact"]);
      // A router move inside the frame, which has read S-09 since its impact area was first visited: the read it kept while away has
      // followed the premise change live, so the row is there at once — no Read again, which would hide a read that stopped updating.
      await item.getByRole("link", { name: "Review the impact", exact: true }).click();
      await impactAt(observer, t, live);
      await expect(observer).toHaveURL(new RegExp(`/topics/${topic}/impact#impact-change-v${t}$`));
      await expect(impactChange(observer, t)).toHaveAttribute("data-change-kinds", "premise_changed");
      await expect(impactChange(observer, t).getByRole("heading", { name: `Change at Topic v${t}`, exact: true })).toBeVisible();
      await expect(observer.locator(`#impact-change-v${t}-causes > li`)).toHaveText([premiseCause(q, p, t)]);
      await expect(observer.locator(`#impact-change-v${t}-by`)).toHaveText(/^Changed by tracer_observer · .+ UTC$/);
      const claimsList = observer.locator(`#impact-change-v${t}-claims > li`);
      await expect(claimsList).toHaveText([`“${p}” — Conditional assumption. Decision premise. Review needed. Open claim`, `“${q}” — Uncertainty. In the premise chain of the decision. Review needed. Open claim`]);
      await expect(claimsList.nth(0)).toHaveAttribute("data-claim-role", "premise");
      await expect(claimsList.nth(1)).toHaveAttribute("data-claim-role", "premise_chain");
      await expect(observer.locator(`#impact-change-v${t}-decision-impact`)).toHaveText(determined(1));
      await expect(observer.locator(`#impact-change-v${t}-past-agreement`)).toHaveText(pastAgreement2(1, a));
      await expect(impactChange(observer, t)).toContainText("Agreed by: tracer_observer, tracer_owner");
      await expect(observer.locator(`#impact-change-v${t}-official-1`)).toHaveAttribute("data-official-state", "current");
      for (const text of [officialWhen(1, 1, a), "It is still the current official version.", "Determined: this change reaches a premise of its decision wording."]) await expect(observer.locator(`#impact-change-v${t}-official-1`)).toContainText(text);
      await expect(observer.locator(`#impact-change-v${t}-execution-1-request`)).toHaveText(impactHalted(1, 1));
      await expect(observer.locator(`#impact-change-v${t}-execution-2-request`)).toHaveText(impactNeeded(1, 1));
      await expect(observer.locator(`#impact-change-v${t}-my-understanding`)).toContainText(checkedBefore(a));
      await expect(observer.locator(`#impact-change-v${t}-my-understanding`)).toContainText(`Check your understanding again at Topic v${t}.`);
      await expect(observer.locator("#impact-current-agreement")).toHaveText(noAgreement(t, 0, 2, 1));
      await expect(observer.locator("#impact-current-official")).toHaveText(currentOfficial(1, 1, a));
      await expect(reconsiderationRecord(impactReview(observer), "impact", 1)).toHaveAttribute("data-reconsideration-state", "open");
      await expect(reconsiderationRecord(impactReview(observer), "impact", 1)).toContainText(openLine(1, 1, t));
      await member.getByRole("button", { name: "Exploration view", exact: true }).click();
      await expect(member.getByRole("button", { name: "Exploration view", exact: true })).toHaveAttribute("aria-pressed", "true");
      await workspaceNav(member).getByRole("link", { name: "Impact", exact: true }).click();
      await impactAt(member, t, live);
      await expect(impactChange(member, t)).toHaveAttribute("data-change-kinds", "premise_changed");
      for (const page of [observer, member]) {
        await expect(page.locator(`#impact-change-v${t}-people > li`)).toHaveText(people);
        await expect(page.locator(`#impact-change-v${t}-official-1-reconsideration`)).toHaveText("This change opened reconsideration 1.");
        await expect(reconsiderationRecord(impactReview(page), "impact", 1).locator("li[data-opened]")).toHaveText([opened(t, premiseCause(q, p, t))]);
      }
      await expect(member.locator(`#impact-change-v${t}-my-understanding`)).toHaveCount(0);
    });
    let ti = 0;
    const invariantCause = `Invariant “${invariantStatement}” was revised to v2`;
    await test.step("11–12: invariant revision joins the open reconsideration and records artifact impact only", async () => {
      const reads = [observer, member].map(page => impactRead<ImpactRead>(page, value => value.changes.length === 2));
      await expect(contextHeader(owner)).toContainText(`Topic v${t}`, live);
      await goToArea(owner, "evidence");
      const revise = await form(owner.locator(`#invariant-${invariant}`), "Revise invariant");
      await revise.getByLabel("Source", { exact: true }).fill(`Audit charter v2 ${unique}`);
      await revise.getByLabel("Applicability", { exact: true }).fill(`Every pilot decision and release ${unique}`);
      await revise.getByLabel("Change reason", { exact: true }).fill(`The audit now covers releases ${unique}`);
      await commit(owner, revise, "Revise invariant");
      const results = await Promise.all(reads);
      ti = results[0].value.topic_version;
      expect(ti).toBe(t + 1);
      for (const { value, text } of results) {
        expect(value.changes.map(change => change.topic_version)).toEqual([ti, t]);
        expect(value.changes[0]).toMatchObject({ kinds: ["invariant_revised"], artifacts: [{ number: 1, artifact_version: 1 }], claims: [], official: { official_version: 1, reconsideration: { reconsideration: 1, opened_by_this_change: false } } });
        expect(value.changes[0].executions).toHaveLength(2);
        for (const execution of value.changes[0].executions) expect(execution.judgment_request?.topic_version).toBe(t);
        for (const secret of [artifact!.artifact_id, `# Pilot plan ${unique}`, "The plan stays unchanged"]) expect(text).not.toContain(secret);
      }
      await expect(member.locator(`#impact-change-v${ti}-causes > li`)).toHaveText([`${invariantCause}.`]);
      await expect(member.locator(`#impact-change-v${ti}-reason`)).toHaveText(`Reason: The audit now covers releases ${unique}`);
      await expect(member.locator(`#impact-change-v${ti}-by`)).toHaveText(/^Changed by tracer_owner · .+ UTC$/);
      await expect(member.locator(`#impact-change-v${ti}-artifacts > li`)).toHaveText([importedImpactText(1, 1)]);
      await expect(member.locator(`#impact-change-v${ti}-decision-impact`)).toHaveText(undetermined(1, ti));
      await expect(member.locator(`#impact-change-v${ti}-official-1`)).toContainText(officialUndetermined);
      await expect(member.locator(`#impact-change-v${ti}-official-1-reconsideration`)).toHaveText(joined);
      await expect(reconsiderationRecord(impactReview(member), "impact", 1).locator("li[data-opened]")).toHaveText([opened(t, premiseCause(q, p, t)), added(ti, invariantCause)]);
      await expect(member.locator("ol#impact-reconsiderations > li")).toHaveCount(1);
      await noLeaks(member, [artifact!.artifact_id, `# Pilot plan ${unique}`, "The plan stays unchanged"]);
    });
    let t2 = 0;
    let causes: string[] = [];
    await test.step("13–18: every required party accepts the excluded operator, adding a third judge and current reason access", async () => {
      await expect(consultant.locator("a#participation-scope-link")).toHaveText("Participation scope and objections");
      await consultant.locator("a#participation-scope-link").click();
      // The frame's kept read followed the invariant revision while the consultant was away.
      await impactAt(consultant, ti, live);
      await expect(consultant).toHaveURL(/#impact-scope$/);
      await expect(consultant.locator("ul#impact-scope-related > li")).toHaveText([`${OBSERVER}: Builds the pilot ${unique}`, `${OWNER}: Owns the pilot plan ${unique}`]);
      await expect(consultant.locator("#impact-scope-none")).toHaveText("No participation objections in this topic.");
      await expect(formOpener(impactScope(consultant), "Object to the participation scope")).toHaveAttribute("aria-expanded", "false");
      await expect(formRegion(consultant, "raise-scope-objection")).toBeHidden();
      await expect(impactChange(consultant, t)).toHaveAttribute("data-change-kinds", "premise_changed");
      await expect(consultant.locator(`#impact-change-v${t}-my-understanding`)).toHaveCount(0);
      const raisedReads = [observer, member].map(page => impactRead<ImpactRead>(page, value => value.scope.objections.length === 1));
      await goToArea(owner, "overview");
      const judgmentAttention = attentionRead<AttentionList>(owner, topic, list => attentionReasons(list).includes(judgmentReason(CONSULTANT, 1)));
      expect((await raiseScopeObjection(consultant, `My team runs the pilot rollout ${unique}`, `I operate the rollout scripts ${unique}`)).result).toMatchObject({ objection: 1, outcome: null });
      await Promise.all(raisedReads);
      for (const page of [observer, member, consultant]) {
        await expect(scopeObjection(page, 1)).toHaveAttribute("data-objection-status", "reviewing", live);
        await expect(page.locator("#impact-scope-objection-1-status")).toHaveText(reviewing(CONSULTANT));
        await impactAt(page, ti);
      }
      const judgmentKey = keyOf((await judgmentAttention).list, judgmentReason(CONSULTANT, 1));
      const link = itemByKey(owner, judgmentKey).getByRole("link", { name: "Open the participation objection", exact: true });
      await expect(link).toHaveAttribute("href", `/topics/${topic}/impact#impact-scope-objection-1`);
      await noSurfaceCodes(owner);
      await link.click();
      // The frame's kept read followed the raised objection while the owner was away.
      await expect(scopeObjection(owner, 1)).toHaveAttribute("data-objection-status", "reviewing", live);
      await impactAt(owner, ti);
      await judgeScopeObjection(owner, 1, "Accept", `The rollout team must agree ${unique}`, CONSULTANT);
      for (const page of pages) {
        await expect(page.locator("#impact-scope-objection-1-status")).toHaveText(scopeMissing(2, 3), live);
        await expect(scopeObjection(page, 1)).toHaveAttribute("data-objection-status", "unresolved");
      }
      const acceptedReads = pages.map(page => impactRead<ImpactRead>(page, value => value.scope.objections.find(objection => objection.objection === 1)?.status === "accepted"));
      expect((await judgeScopeObjection(observer, 1, "Accept", `Operators are affected ${unique}`, CONSULTANT)).result.outcome).toBe("accepted");
      await expect(formOutcome(observer, "judge-scope-objection-1")).toHaveText(scopeJudgedLine("accepted", CONSULTANT));
      const accepted = await Promise.all(acceptedReads);
      t2 = accepted[0].value.topic_version;
      expect(t2).toBe(ti + 2);
      causes = [opened(t, premiseCause(q, p, t)), added(ti, invariantCause), added(t2, scopeCause(CONSULTANT, t2, 1))];
      for (const [index, page] of pages.entries()) {
        await impactAt(page, t2);
        await expect(page.locator("#impact-scope-objection-1-status")).toHaveText(acceptedLine(ti, CONSULTANT, t2));
        await expect(page.locator("ul#impact-scope-related > li")).toHaveText([`${CONSULTANT}: I operate the rollout scripts ${unique}`, `${OBSERVER}: Builds the pilot ${unique}`, `${OWNER}: Owns the pilot plan ${unique}`]);
        await expect(impactChange(page, t2)).toHaveAttribute("data-change-kinds", "participation_scope_accepted");
        await expect(page.locator(`#impact-change-v${t2}-causes > li`)).toHaveText([rowCause(CONSULTANT, 1)]);
        await expect(page.locator(`#impact-change-v${t2}-reason`)).toHaveText(`Reason: I operate the rollout scripts ${unique}`);
        await expect(page.locator(`#impact-change-v${t2}-official-1-reconsideration`)).toHaveText(joined);
        await expect(page.locator(`#impact-change-v${t2}-by`)).toHaveCount(0);
        await expect(reconsiderationRecord(impactReview(page), "impact", 1).locator("li[data-opened]")).toHaveText(causes);
        await expect(page.locator("ol#impact-reconsiderations > li")).toHaveCount(1);
        expect(accepted[index].value.changes[0]).toMatchObject({ topic_version: t2, kinds: ["participation_scope_accepted"], scope_objection: 1, changed_by: null, official: { official_version: 1, reconsideration: { reconsideration: 1, opened_by_this_change: false } } });
      }
      const lists = await Promise.all(pages.map(page => openTopicAttention<AttentionList>(page, topic)));
      for (const [index, page] of pages.entries()) {
        await expect(page.locator("#related-member-tracer_consultant")).toHaveText(`tracer_consultant: I operate the rollout scripts ${unique}`);
        await expect(relatedMembers(page)).toHaveCount(3);
        const reasons = attentionReasons(lists[index]);
        if (index === 2) expect(reasons).toEqual(expect.arrayContaining([acceptedReason(1), reconsiderationReason, haltedReason(1, 1, 1), neededReason(2, 1, 1)]));
        if (index === 3) { expect(reasons).toContain(premiseReason); expect(reasons).not.toContain(reconsiderationReason); expect(reasons.filter(reason => /^Execution |participation objection/i.test(reason))).toEqual([]); }
        if (index < 2) expect(reasons.filter(reason => /participation objection/i.test(reason))).toEqual([]);
        await goToArea(page, "impact");
        await expect(page.locator("#execution-1-judges > li")).toHaveText([`${OWNER} (topic owner, related member) — not stated in this round`, `${CONSULTANT} (related member) — not stated in this round`, `${OBSERVER} (related member) — not stated in this round`]);
        await expect(executionRequest(page, 1)).toHaveText(haltedOpen(t, 1, 1));
        await expect(page.locator("#execution-1-judgment")).toHaveText("No judgment recorded.");
      }
      await goToArea(consultant, "decision");
      const consultantHistory = await openDisclosure(decisionPanel(consultant), "Statement history");
      await expect(consultantHistory).toContainText("tracer_owner: Agree (v1)");
      await expect(consultantHistory).toContainText(flow.ownerReason);
      await expect(consultantHistory).toContainText("Reason not shared.");
      await noLeaks(consultant, [flow.observerReason]);
      await goToArea(member, "decision");
      const memberHistory = await openDisclosure(decisionPanel(member), "Statement history");
      await expect(memberHistory).toContainText("tracer_owner: Agree (v1)");
      await expect(memberHistory).not.toContainText(flow.ownerReason);
    });
    await test.step("19–21: three-party Stop and Maintain hold without manufacturing agreement", async () => {
      for (const page of pages) await goToArea(page, "impact");
      for (const [index, page] of [owner, observer, consultant].entries()) {
        const stated = await stateJudgment(page, 1, { judgment: "Stop", reason: `Hold the contract until the plan is agreed ${unique}`, review: `When the new plan is official ${unique}` });
        expect(stated.result.held).toBe(index === 2 ? "stop" : null);
        for (const viewer of pages) {
          if (index < 2) {
            await expect(viewer.locator("#execution-1-judgment")).toHaveText(missing(index + 1, 3), live);
            await expect(executionItem(viewer, 1)).toHaveAttribute("data-execution-state", "halted");
          } else {
            await expect(executionItem(viewer, 1)).toHaveAttribute("data-execution-state", "stopped", live);
            await expect(viewer.locator("#execution-1-state")).toHaveText(stoppedState);
            await expect(executionRequest(viewer, 1)).toHaveCount(0);
          }
        }
      }
      let read = await readAgainReflected<ExecutionRead>(owner, executions(owner), "read_executions_reflected");
      const stopRound = read.executions.find(e => e.number === 1)!.held[0].round;
      for (const page of pages) await expect(page.locator("#execution-1-held")).toContainText(holds("Stop", stopRound, t2));
      await expect(member.locator("#execution-1-held ul > li")).toHaveCount(3, live);
      for (const handle of [OWNER, OBSERVER, CONSULTANT]) {
        await expect(member.locator("#execution-1-held ul > li").filter({ hasText: `${handle}:` })).toHaveText(`${handle}: Hold the contract until the plan is agreed ${unique} · Risk and conditions: None stated · Review when: When the new plan is official ${unique}`);
      }
      for (const [index, page] of [owner, observer, consultant].entries()) {
        const stated = await stateJudgment(page, 2, { judgment: "Maintain", reason: `${handles[index]} keeps the rollout ${unique}`, conditions: `Two teams only ${unique}`, review: `After the audit ${unique}` });
        expect(stated.result.held).toBe(index === 2 ? "maintain" : null);
        for (const viewer of pages) {
          if (index < 2) await expect(viewer.locator("#execution-2-judgment")).toHaveText(missing(index + 1, 3), live);
          else { await expect(viewer.locator("#execution-2-state")).toHaveText("Execution state: Maintained", live); await expect(executionRequest(viewer, 2)).toHaveCount(0); }
        }
      }
      read = await readAgainReflected<ExecutionRead>(owner, executions(owner), "read_executions_reflected");
      const maintainRound = read.executions.find(e => e.number === 2)!.held[0].round;
      for (const page of pages) await expect(page.locator("#execution-2-held")).toContainText(holds("Maintain", maintainRound, t2));
      await expect(member.locator("#execution-2-held ul > li")).toHaveCount(3, live);
      for (const handle of [OWNER, OBSERVER, CONSULTANT]) {
        await expect(member.locator("#execution-2-held ul > li").filter({ hasText: `${handle}:` })).toHaveText(`${handle}: ${handle} keeps the rollout ${unique} · Risk and conditions: Two teams only ${unique} · Review when: After the audit ${unique}`);
      }
      for (const page of pages) {
        await goToArea(page, "decision");
        await expect(decisionPanel(page)).toContainText("Not consensus — of 3 related members: 3 not stated");
        await expect(reconsiderationPanel(page)).toBeVisible();
      }
      await openImpactReview(member, topic);
      await expect(member.locator("#impact-current-agreement")).toHaveText(noAgreement(t2, 0, 3, 1));
      await expect(member.locator("#impact-current-official")).toHaveText(currentOfficial(1, 1, a));
      await openTopicAttention<AttentionList>(member, topic);
      await noSurfaceCodes(member);
      for (const page of [owner, observer, consultant]) {
        const list = await openTopicAttention<AttentionList>(page, topic);
        await noSurfaceCodes(page);
        expect(list.items.filter(item => item.reason === reconsiderationReason)).toHaveLength(1);
        await expect(itemByKey(page, keyOf(list, reconsiderationReason))).toHaveCount(1);
        await noSurfaceCodes(page);
        await expect.poll(() => attentionText(page), live).not.toMatch(/^Reason: Execution /m);
      }
    });
    const checkedAnswers = ["Owner", "Observer", "Consultant"].map(who => `${who} understands the audited plan ${unique}`);
    const checkedReasons = ["Owner", "Observer", "Consultant"].map(who => `${who} checked the audited plan ${unique}`);
    const reasonsV1 = ["Owner", "Observer", "Consultant"].map(who => `${who} agrees to the audited plan ${unique}`);
    const reasonsV2 = ["Owner", "Observer", "Consultant"].map(who => `${who} agrees to wording v2 ${unique}`);
    const refinedConditions = `${flow.conditions} after the team folder audit ${unique}`;
    await test.step("22–25: private AI suggestion, conditions-only preview refinement, three restatements and official v2", async () => {
      await goToArea(owner, "decision");
      await goToArea(member, "decision");
      for (const [index, page] of [owner, observer, consultant].entries()) {
        const decided = await decisionVersion(owner);
        await goToArea(page, "understanding");
        await expect.poll(() => topicVersion(page)).toBe(decided);
        await checkUnderstanding(page, flow.question, checkedAnswers[index], checkedReasons[index]);
        await goToArea(page, "decision");
        await stateDecision(page, "Agree", index === 0 ? "RelatedMembers" : "Holder", reasonsV1[index]);
        if (index === 1) await expect(previewOpener(owner)).toHaveAttribute("aria-disabled", "true");
      }
      for (const page of pages) await expect(decisionPanel(page)).toContainText(consensusOn(3, 1), live);
      await probe(consultant); await probe(member);
      await openSession(observer);
      const before = Number((await remaining(observer).innerText()).match(/\d+/)![0]);
      const suggestion = await suggestWording(observer);
      expect(suggestion.response.ok()).toBe(true);
      expect(suggestion.payload.request).toMatchObject({ wording_version: 1, topic_version: t2 });
      await expect(observer.locator("#wording-clarification-1")).toHaveAttribute("data-clarification-status", "current");
      for (const text of [`AI suggestion 1 for decision wording v1 at Topic v${t2}`, "AI generated (not agreement)", `Synthetic clarified wording: ${flow.wording}`, "Inputs used: decision wording v1, its conditions and uncertainty, and 1 premise(s)."]) await expect(observer.locator("#wording-clarification-1")).toContainText(text);
      await expect(observer.locator("#wording-clarification-1")).toContainText("Wording: Synthetic point: the clarified wording may narrow who the decision covers.");
      await expect(observer.locator("#wording-clarification-1")).toContainText("Conditions: Synthetic point: the clarified conditions may change when the decision applies.");
      await expect(remaining(observer)).toHaveText(`Remaining questions: ${before - 1}`);
      for (const page of [consultant, member]) {
        await expect(wordingClarification(page).getByRole("heading", { name: "AI wording suggestions (private)", exact: true })).toBeVisible();
        await expect(wordingClarification(page)).toContainText(page === consultant ? "Open your private session in Private AI facilitation to request a suggestion." : "Only related members can request an AI wording suggestion.");
        await expect(page.locator("#wording-clarifications > li")).toHaveCount(0);
      }
      await openPreview(observer);
      await expect(observer.locator("#officialize-closes-reconsideration")).toHaveText(closesOnOfficialize(1, 1));
      await openRefinement(observer);
      await expect(observer.locator("#wording-refinement-base")).toHaveText(base(1, t2));
      await refinementRegion(observer).getByLabel("Refined conditions (optional)", { exact: true }).fill(refinedConditions);
      await expect(observer.locator("#wording-refinement-state")).toHaveText(changed(1, "conditions"));
      await expect(previewRegion(observer).locator("#officialize-blocked")).toHaveText(blocked);
      const reason = `The audit changed the pilot conditions ${unique}`;
      await refinementRegion(observer).getByLabel("Reason for the new wording version", { exact: true }).fill(reason);
      const refined = await submitRefinement(observer);
      expect(refined.response.ok()).toBe(true);
      expect(refined.payload.request.action.ReviseDecision).toEqual({ topic_version: t2, wording_version: 1, wording: flow.wording, conditions: refinedConditions, uncertainty: flow.uncertainty, reason, premises: [claims.p] });
      await expect(observer.locator("#wording-refinement-status")).toHaveText(submitted(2));
      for (const page of pages) {
        await expect(decisionPanel(page).getByRole("heading", { name: `Decision wording v2 · Topic v${t2}`, exact: true })).toBeVisible(live);
        await expect(page.locator("#wording-review-status")).toHaveText(reviewNeeded(2, 1));
        await expect(page.locator("#wording-changes > li")).toHaveCount(1);
        await expect(page.locator('li[data-field="conditions"] p[data-side="before"]')).toHaveText(`Before (v1): ${flow.conditions}`);
        await expect(page.locator('li[data-field="conditions"] p[data-side="after"]')).toHaveText(`After (v2): ${refinedConditions}`);
        expect((await page.locator("#wording-review-pending > li").allTextContents()).sort()).toEqual([CONSULTANT, OBSERVER, OWNER]);
        await expect(previewOpener(page)).toHaveAttribute("aria-disabled", "true");
      }
      await expect(observer.locator("#wording-clarification-1")).toHaveAttribute("data-clarification-status", "stale");
      await expect(observer.locator("#wording-clarification-1")).toContainText("Stale: the decision wording is now v2. This suggestion was made for v1.");
      for (const page of [consultant, member]) {
        await expect.poll(() => page.evaluate(id => window.sseProbeEvents.some(event => event.notification.kind === "agreement" && event.notification.topic_id === id), topic), live).toBe(true);
        await noLeaks(page, ["Synthetic clarified wording", "Synthetic point"]);
        expect(await kinds(page)).not.toContain("ai_session");
      }
      for (const [index, page] of [owner, observer, consultant].entries()) await stateDecision(page, "Agree", index === 0 ? "RelatedMembers" : "Holder", reasonsV2[index]);
      for (const page of pages) { await expect(page.locator("#wording-review-status")).toHaveText(allStated(2), live); await expect(decisionPanel(page)).toContainText(consensusOn(3, 2)); }
      await openPreview(owner);
      await expect(owner.locator("#officialize-closes-reconsideration")).toHaveText(closesOnOfficialize(1, 1));
      const result = await officialize(owner);
      expect(result.payload.request).toEqual({ command_id: commandId, topic_id: topic, topic_version: t2, wording_version: 2 });
      expect(result.response.ok()).toBe(true);
      expect(await result.response.json()).toMatchObject({ official_version: 2 });
      for (const page of pages) {
        await expect(page.locator("#decision-official-status")).toHaveText(statusLine(2, 2, t2), live);
        await expect(page.locator("#decision-reconsideration-closed")).toHaveText(closedByOfficial(1, 2));
        await expect(reconsiderationPanel(page)).toHaveCount(0);
      }
    });
    let outsider: Page;
    await test.step("26: officialization never resumes a stopped execution; only all three Resume judgments do", async () => {
      for (const page of pages) {
        await goToArea(page, "impact");
        await expect(page.locator("#execution-1-link")).toHaveText("Linked to official version 1. The current official version is 2.", live);
        await expect(executionItem(page, 1)).toHaveAttribute("data-execution-state", "stopped");
      }
      for (const [index, page] of [owner, observer, consultant].entries()) {
        expect((await stateJudgment(page, 1, { judgment: "Resume", reason: `The audited plan allows the contract ${unique}`, conditions: `Only the audited teams ${unique}`, review: `After the first release ${unique}` })).result.held).toBe(index === 2 ? "resume" : null);
        for (const viewer of pages) {
          if (index < 2) await expect(viewer.locator("#execution-1-judgment")).toHaveText(missing(index + 1, 3), live);
          else await expect(viewer.locator("#execution-1-state")).toHaveText("Execution state: Resumed", live);
        }
      }
      const read = await readAgainReflected<ExecutionRead>(owner, executions(owner), "read_executions_reflected");
      const round = read.executions.find(e => e.number === 1)!.held[0].round;
      for (const page of pages) await expect(page.locator("#execution-1-held")).toContainText(holds("Resume", round, t2));
      await expect(member.locator("#execution-1-held ul > li")).toHaveCount(3, live);
      for (const handle of [OWNER, OBSERVER, CONSULTANT]) {
        await expect(member.locator("#execution-1-held ul > li").filter({ hasText: `${handle}:` })).toHaveText(`${handle}: The audited plan allows the contract ${unique} · Risk and conditions: Only the audited teams ${unique} · Review when: After the first release ${unique}`);
      }
      outsiderContext = await browser.newContext();
      outsider = await outsiderContext.newPage();
      await signIn(outsider, "jimin", process.env.DEMO_JIMIN_PASSWORD!);
      await probe(outsider); await probe(owner);
      await recordProgress(observer, 1, `Contract signed ${unique}`, false);
      await expect(executionItem(observer, 1)).toContainText("Progress: In progress");
    });
    await test.step("27–30: past/new official versions, positive privacy controls, outsider indistinguishability and other-topic isolation", async () => {
      await goToArea(member, "overview");
      await openOfficialView(member);
      await expect(member.locator("#official-current-heading")).toHaveText("Official version 2 (current)");
      await expect(member.locator("#official-new-agreement")).toHaveText(newAgreement(t2, 1, 1));
      await expect(officialContent(member)).toContainText(refinedConditions);
      for (const text of [`Official version 1 · Decision wording v1 · Topic v${a} — replaced by official version 2`, reconsidered(1, 2, t2), `Conditions: ${flow.conditions}`]) await expect(member.locator("#official-past-versions > li#official-version-1")).toContainText(text);
      await expect(reconsiderationRecord(officialContent(member), "official", 1)).toHaveAttribute("data-reconsideration-state", "reofficialized");
      await expect(reconsiderationRecord(officialContent(member), "official", 1)).toContainText(reofficializedLine(1, 1, 2, t2));
      await expect(reconsiderationRecord(officialContent(member), "official", 1).locator("li[data-opened]")).toHaveText(causes);
      await expect(member.locator("#official-premises > li")).toHaveText([`Conditional assumption: “${p}”`]);
      await openImpactReview(consultant, topic);
      await expect(consultant.locator("#impact-current-official")).toHaveText(currentOfficial(2, 2, t2));
      await expect(consultant.locator("#impact-current-agreement")).toHaveText(newAgreement2(2, t2));
      await expect(consultant.locator(`#impact-change-v${t}-official-1`)).toHaveAttribute("data-official-state", "past");
      await expect(consultant.locator(`#impact-change-v${t}-official-1`)).toContainText(replacedBy(2));
      await expect(consultant.locator(`#impact-change-v${t}-past-agreement`)).toHaveText(pastAgreement2(1, a));
      expect(await consultant.locator("ol#impact-changes > li").evaluateAll(elements => elements.map(element => element.id))).toEqual([`impact-change-v${t2}`, `impact-change-v${ti}`, `impact-change-v${t}`]);
      await noLeaksOnAreas(member, [flow.ownerReason, flow.observerReason, flow.ownerAnswer, flow.ownerCheckReason, flow.observerAnswer, flow.observerCheckReason, ...reasonsV1, ...reasonsV2, ...checkedAnswers, ...checkedReasons, "Synthetic clarified wording", "Synthetic point"]);
      await noLeaks(consultant, [flow.observerReason, flow.ownerAnswer, flow.ownerCheckReason, flow.observerAnswer, flow.observerCheckReason, reasonsV1[1], reasonsV2[1], checkedAnswers[0], checkedAnswers[1], checkedReasons[0], checkedReasons[1], "Synthetic clarified wording", "Synthetic point"]);
      await expect.poll(() => owner.evaluate(id => window.sseProbeEvents.some(event => event.notification.kind === "execution" && event.notification.topic_id === id), topic), live).toBe(true);
      expect(await outsider!.evaluate(id => window.sseProbeEvents.filter(event => event.notification.topic_id === id), topic)).toEqual([]);
      const lists = await Promise.all(pages.map(page => openTopicAttention<AttentionList>(page, topic)));
      for (const [index, list] of lists.entries()) {
        const reasons = attentionReasons(list);
        expect(reasons).not.toContain(reconsiderationReason);
        expect(reasons.filter(reason => /^Execution /.test(reason))).toEqual([]);
        if (index === 2) expect(reasons).toContain(acceptedReason(1));
        if (index === 3) expect(reasons.filter(reason => /participation objection/i.test(reason))).toEqual([]);
      }
      await noLeaksOnAreas(consultant, [flow.observerReason, flow.ownerAnswer, flow.ownerCheckReason, flow.observerAnswer, flow.observerCheckReason, reasonsV1[1], reasonsV2[1], checkedAnswers[0], checkedAnswers[1], checkedReasons[0], checkedReasons[1], "Synthetic clarified wording", "Synthetic point"]);
      for (const page of pages) {
        await goToArea(page, "decision");
        await expect(page.locator("#decision-official-status")).toHaveText(statusLine(2, 2, t2));
      }
      const answers: string[] = [];
      for (const id of [topic, randomUUID()]) {
        const answer = await refusedTopicRead(outsider!, routes.impact(id), id);
        answers.push(answer);
        await noLeaks(outsider!, [`KF-3 climax ${unique}`, flow.wording, refinedConditions, `I operate the rollout scripts ${unique}`]);
        expect(answer).not.toContain(topic);
      }
      expect(answers[0]).toBe(answers[1]);
      expect(await otherTopicText(consultant, other!)).toBe(otherBefore);
      const otherRead = await openImpactReview<ImpactRead>(consultant, other!);
      await expect(consultant.locator("#impact-review-empty")).toHaveText(empty);
      expect(otherRead.value.changes).toEqual([]);
    });
  } finally { await outsiderContext?.close(); await fixture.close(); }
});

test("an unresolved participation objection, a hold and silent judges settle nothing, and officializing again leaves the unclassified execution halted", async ({ browser }) => {
  test.setTimeout(240_000);
  const fixture = await setup(browser, "silence", {});
  try {
    const { topic, unique, claims, pages } = fixture;
    const [owner, observer, consultant, member] = pages;
    const { p, q } = claims.text;
    const flow = await agreeOnWording(fixture.fixture, "Agree", { premise: { state: "Conditional assumption", claim: p } });
    const a = flow.topicVersion;
    await test.step("1–3: condition-only premise change halts an unclassified execution", async () => {
      await openPreview(owner);
      const result = await officialize(owner);
      expect(result.response.ok()).toBe(true);
      expect(await result.response.json()).toMatchObject({ official_version: 1 });
      for (const page of pages) await expect(page.locator("#decision-official-status")).toHaveText(statusLine(1, 1, a), live);
      for (const page of pages) await goToArea(page, "impact");
      await registerExecution(owner, { name: `Data migration ${unique}`, description: `Move the pilot records ${unique}`, assignee: OBSERVER, reversibility: "unclassified" });
      for (const page of pages) await expect(page.locator("#execution-1-reversibility")).toHaveText("Unclassified — treated as irreversible", live);
    });
    const reads = pages.map(page => executionsRead<ExecutionRead>(page, topic, value => value.executions.find(e => e.number === 1)?.state === "halted"));
    await goToArea(observer, "evidence");
    const review = await form(observer.locator(`#claim-${claims.q}`), "Review claim");
    await review.getByRole("combobox", { name: "Verification state", exact: true }).selectOption("Conditional assumption");
    await review.getByLabel("Confirmation condition").fill(`Check five team folders ${unique}`);
    await review.getByLabel("Review result", { exact: true }).fill(`Three folders are not enough ${unique}`);
    await commit(observer, review, "Review claim");
    await goToArea(observer, "decision");
    await expectTopicVersion(decisionPanel(observer), a + 1, live);
    const t = await decisionVersion(observer);
    expect(t).toBe(a + 1);
    for (const page of pages) {
      await goToArea(page, "decision");
      await expect(premiseStatus(page)).toHaveText(statusNeeded(1, t), live);
      await expect(page.locator("#decision-premise-changes > li")).toContainText(conditionCause(q, p, t));
      await expect(page.locator("#decision-reconsideration-causes > li")).toHaveText([opened(t, conditionCause(q, p, t))]);
    }
    for (const page of pages) {
      await goToArea(page, "impact");
      await expect(executionItem(page, 1)).toHaveAttribute("data-execution-state", "halted");
      await expect(executionRequest(page, 1)).toHaveText(haltedOpen(t, 1, 1));
    }
    await Promise.all(reads);
    await test.step("4: only the owner accepts; the silent related member leaves the objection unresolved", async () => {
      await workspaceNav(consultant).getByRole("link", { name: "Impact", exact: true }).click();
      await impactAt(consultant, t, live);
      await expect(consultant.locator(`#impact-change-v${t}-causes > li`)).toHaveText([conditionCause(q, p, t)]);
      await expect(consultant.locator(`#impact-change-v${t}-by`)).toHaveText(/^Changed by tracer_observer · .+ UTC$/);
      await raiseScopeObjection(consultant, `The migration moves my records ${unique}`, `I own the pilot records ${unique}`);
      const list = await openTopicAttention<AttentionList>(owner, topic);
      await noSurfaceCodes(owner);
      expect(attentionReasons(list)).toContain(judgmentReason(CONSULTANT, 1));
      await openImpactReview(owner, topic, () => itemByKey(owner, keyOf(list, judgmentReason(CONSULTANT, 1))).getByRole("link", { name: "Open the participation objection", exact: true }).click());
      await judgeScopeObjection(owner, 1, "Accept", `Records owners should agree ${unique}`, CONSULTANT);
      await expect(owner.locator("#impact-scope-objection-1-status")).toHaveText(scopeMissing(2, 3));
      for (const page of [owner, consultant]) await openTopicAttention<AttentionList>(page, topic);
    });
    const answers = ["Owner", "Observer"].map(who => `${who} understands the folder check ${unique}`);
    const checkReasons = ["Owner", "Observer"].map(who => `${who} checked the folder count ${unique}`);
    const holdReason = `Observer holds for the folder count ${unique}`;
    const agreeReason = `Observer agrees after the folder check ${unique}`;
    await test.step("5–6: Hold prevents consensus; only explicit agreement permits officialization", async () => {
      await goToArea(owner, "decision");
      for (const [index, page] of [owner, observer].entries()) {
        const decided = await decisionVersion(owner);
        await goToArea(page, "understanding");
        await expect.poll(() => topicVersion(page)).toBe(decided);
        await checkUnderstanding(page, flow.question, answers[index], checkReasons[index]);
        await goToArea(page, "decision");
      }
      for (const page of [consultant, member]) await goToArea(page, "decision");
      await stateDecision(owner, "Agree", "RelatedMembers", `Owner agrees after the folder check ${unique}`);
      await stateDecision(observer, "Hold", "Holder", holdReason);
      for (const page of pages) await expect(decisionPanel(page)).toContainText("Not consensus — of 2 related members: 1 agree, 1 hold", live);
      await expect(previewOpener(owner)).toHaveAttribute("aria-disabled", "true");
      await expect(previewOpener(owner)).toHaveAccessibleDescription("Explicit agreement from all related members has not been collected. Silence or a product owner's sole declaration is not consensus.");
      await openOfficialView(member);
      await expect(member.locator("#official-current-heading")).toHaveText("Official version 1 (under reconsideration)");
      await expect(member.locator("#official-reconsideration")).toHaveText(pastAgreement(a, 1, t));
      await member.getByRole("button", { name: "Exploration view", exact: true }).click();
      await stateDecision(observer, "Agree", "Holder", agreeReason);
      for (const page of pages) await expect(decisionPanel(page)).toContainText(consensusOn(2, 1), live);
      await openPreview(owner);
      await expect(owner.locator("#officialize-closes-reconsideration")).toHaveText(closesOnOfficialize(1, 1));
      const result = await officialize(owner);
      expect(result.response.ok()).toBe(true);
      expect(await result.response.json()).toMatchObject({ official_version: 2 });
      for (const page of pages) {
        await expect(page.locator("#decision-official-status")).toHaveText(statusLine(2, 1, t), live);
        await expect(page.locator("#decision-reconsideration-closed")).toHaveText(closedByOfficial(1, 2));
      }
    });
    await test.step("7–9: officialization closes neither the objection nor the silent execution judgment", async () => {
      await openImpactReview(consultant, topic);
      await expect(scopeObjection(consultant, 1)).toHaveAttribute("data-objection-status", "unresolved");
      await expect(consultant.locator("#impact-scope-objection-1-status")).toHaveText(scopeMissing(2, 3));
      await expect(consultant.locator("ul#impact-scope-related > li")).toHaveText([`${OBSERVER}: Builds the pilot ${unique}`, `${OWNER}: Owns the pilot plan ${unique}`]);
      await expect(consultant.locator("#impact-current-official")).toHaveText(currentOfficial(2, 1, t));
      await expect(consultant.locator(`#impact-change-v${t}-official-1`)).toContainText(replacedBy(2));
      const lists = await Promise.all(pages.map(page => openTopicAttention<AttentionList>(page, topic)));
      for (const page of pages) {
        await expect(relatedMembers(page)).toHaveCount(2);
        await expect(page.locator("#related-member-tracer_consultant")).toHaveCount(0);
        await goToArea(page, "impact");
        await expect(executionItem(page, 1)).toHaveAttribute("data-execution-state", "halted");
        await expect(page.locator("#execution-1-state")).toHaveText(haltedState);
        await expect(executionRequest(page, 1)).toHaveText(haltedClosed(t, 1, 1));
        await expect(page.locator("#execution-1-judgment")).toHaveText("No judgment recorded.");
      }
      await expect(formOpener(executionItem(observer, 1), "Record progress")).toHaveCount(0);
      expect(attentionReasons(lists[1])).toEqual(expect.arrayContaining([judgmentReason(CONSULTANT, 1), haltedReason(1, 1, 1)]));
      expect(attentionReasons(lists[0])).toContain(haltedReason(1, 1, 1));
      expect(attentionReasons(lists[0])).not.toContain(judgmentReason(CONSULTANT, 1));
      expect(attentionReasons(lists[2]).filter(reason => /participation objection/i.test(reason))).toEqual([]);
      expect(attentionReasons(lists[3]).filter(reason => /^Execution |participation objection/i.test(reason))).toEqual([]);
      expect(attentionReasons(lists[3])).not.toContain(reconsiderationReason);
      await noLeaksOnAreas(member, [flow.ownerReason, flow.observerReason, holdReason, agreeReason, ...answers, ...checkReasons]);
      for (const page of pages) {
        await goToArea(page, "decision");
        await expect(page.locator("#decision-official-status")).toHaveText(statusLine(2, 1, t));
      }
    });
  } finally { await fixture.close(); }
});
