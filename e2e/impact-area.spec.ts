import { mkdtempSync, rmSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { randomUUID } from "node:crypto";
import { expect, test } from "@playwright/test";
import type { Browser, Locator, Page, Request } from "@playwright/test";
import {
  areaRoot, attentionRead, cliLive, contextHeader, decisionPanel, executionCommit, executionItem, executionRequest, executions, executionsRead, expectExperienceFloor, fillExecutionJudgment,
  fillNoChange, fillScopeObjection, form, formOpener, formOutcome, formRegion, formStatus, formUnconfirmedEdited, formUnknown, goToArea, holdNextResponse, impactActions, impactAt,
  impactChange, impactCommit, impactFocusDeferred, impactReview, impactScope, impactSubmit, impactSummary, impactSummaryLines, itemByKey, live, loseNextResponse, mainContent, markDocument,
  noChangeCommit, noLeaks, officialTopic, onDemandUnit, openImpactReview, openOfficialView, openTopic, reachesImpact, readAgainButton, readAgainReflected, ready,
  reconsiderationClosed, reconsiderationPanel, refusedTopicRead, registerExecution, primaryActionOf, reportDefaultViewBudget, routes, run, scopeObjection, stateJudgment, summaryLeadsImpactReview,
  plantedSurfaces, recordAnchor, scanPolicy, surfacesOf, urlLine, uuid, workbench, workspaceNav, confirmNoChange, raiseScopeObjection,
} from "./support";
import type { AttentionListRead, ExecutionResult, NoChangePayload, NoChangeResult, RaiseScopeObjectionRequest, ScopeObjectionResult, StateJudgmentInput } from "./support";

// The impact area (S-09) as an impact-review inside the topic frame, its executions section and its seven forms on the shared form conventions
// (crates/web/src/{impact_review,participation_scope,execution_records,reconsideration_records,impact_forms}.rs; sentences from
// crates/web/src/i18n/en.rs).
const OWNER = "tracer_owner";
const OBSERVER = "tracer_observer";
const CONSULTANT = "tracer_consultant";
for (const name of ["IDEAPOT_CLI", "TRACER_OWNER_PASSWORD", "TRACER_OBSERVER_PASSWORD", "TRACER_CONSULTANT_PASSWORD"]) {
  if (!process.env[name]) throw new Error("Set IDEAPOT_CLI and all three TRACER account passwords");
}
const conflicted = "Not committed: Context changed since you loaded it; reload to compare. Your inputs are retained.";
const topicUnavailable = "Topic unavailable";
const conditionsHint = "Required for Maintain, Restrict and Resume.";

type ImpactReviewRead = {
  topic_version: number; read_at_micros: number;
  changes: { topic_version: number; claims: { claim_id: string }[]; my_understanding: unknown }[];
  reconsiderations?: { viewer_may_confirm: boolean; viewer_confirmed: boolean }[];
  scope: { viewer_may_raise: boolean; viewer_open_objection: number | null; objections: { objection: number; viewer_may_judge: boolean }[] };
};
type ExecutionsRead = { executions: { number: number; progress: unknown[] }[] };

type ImpactFixture = {
  directory: string; unique: string; tag: string; topic: string; ownerId: string; title: string; pages: Page[];
  /** The observer's claim citing the public material (and the observer's own memo, when the fixture has one). */
  claim: { id: string; text: string }; material: string;
  /** The topic version of the material revision: the one change row, which opened reconsideration 1. */
  t: number;
  close: () => Promise<void>;
};

/**
 * Takes a topic to official version 1 (`officialTopic`: owner and observer related, the consultant a member who is not), then records a public
 * material, the observer's verified claim citing it (and, with `memo`, also the observer's own memo of that title), and the observer's
 * execution 1 of `reversibility` assigned to the observer; then the owner revises the material: one change row at Topic v`t`, which opens
 * reconsideration 1 and asks for a judgment on the execution. Every page ends on the impact area showing that change.
 */
async function impactFixture(browser: Browser, label: string, options: { reversibility: "reversible" | "irreversible"; memo?: string }): Promise<ImpactFixture> {
  const directory = mkdtempSync(join(tmpdir(), `ideapot-${label}-`));
  const contexts = await Promise.all([0, 1, 2].map(() => browser.newContext()));
  const close = async () => {
    await Promise.all(contexts.map(context => context.close()));
    rmSync(directory, { recursive: true, force: true });
  };
  try {
    const pages = await Promise.all(contexts.map(context => context.newPage()));
    const unique = randomUUID();
    const tag = unique.slice(0, 8);
    const official = await officialTopic(directory, unique, pages);
    const { topic } = official;
    const as = (handle: string, action: unknown) => workbench(directory, topic, handle, action).target_id;
    const materialTitle = `Pilot log ${tag}`;
    const material = as(OWNER, { RegisterMaterial: { filename: "pilot-log.md", title: materialTitle, body: `# ${materialTitle}`, audience: "Topic members", original_location: null, source_revision: null, authored_at_micros: null } });
    const evidence = [{ material_id: material, version: 1 }];
    if (options.memo) {
      const memo = as(OBSERVER, { RegisterMaterial: { filename: "observer-memo.md", title: options.memo, body: `# ${options.memo}`, audience: "Only me", original_location: null, source_revision: null, authored_at_micros: null } });
      evidence.push({ material_id: memo, version: 1 });
    }
    const claimText = `Pilot covers two teams ${tag}`;
    const claim = as(OBSERVER, { RecordClaim: { body: claimText, form: "Claim", state: "Verified fact", evidence, condition: null, scope: null, review_result: `The pilot log lists two teams ${tag}` } });
    await registerExecution(pages[1], { name: `Pilot rollout ${tag}`, description: `Roll the pilot out to two teams ${tag}`, assignee: OBSERVER, reversibility: options.reversibility });
    as(OWNER, { ReviseMaterial: { material_id: material, version: 1, filename: "pilot-log.md", body: `# ${materialTitle} v2`, reason: `Second team dropped ${tag}` } });
    const t = official.topicVersion + 1;
    for (const page of pages) {
      await impactAt(page, t, cliLive);
      await expect(executionRequest(page, 1)).toBeVisible(cliLive);
    }
    return { directory, unique, tag, topic, ownerId: official.ownerId, title: `Executions ${unique}`, pages, claim: { id: claim, text: claimText }, material, t, close };
  } catch (error) {
    await close();
    throw error;
  }
}

/** Counts the POSTs the page sends to a URL containing `fragment` from now on. */
function countPosts(page: Page, fragment: string): () => number {
  let posts = 0;
  page.on("request", (request: Request) => {
    if (request.method() === "POST" && request.url().includes(fragment)) posts++;
  });
  return () => posts;
}

/** The open form `base` meets the floor together with its opener, and both are shown. */
async function formFloor(page: Page, scope: Locator, name: string, base: string) {
  await expectExperienceFloor(onDemandUnit(page, base), { present: [formOpener(scope, name), formRegion(page, base)] });
}

/** The address of the claim and of the source material a row links to: each record is named by its pseudonym, never by its identifier (AD-8). */
const claimHref = (topic: string, claim: string) => `${routes.evidence(topic)}#${recordAnchor("claim", claim)}`;
const materialHref = (topic: string, material: string) => `${routes.evidence(topic)}#${recordAnchor("material", material)}`;

/** The read without the read time and the viewer's own understanding check, reconsideration and participation-scope permissions, to compare what members see. */
function shared(value: ImpactReviewRead) {
  return {
    ...value, read_at_micros: 0, changes: value.changes.map(change => ({ ...change, my_understanding: null })),
    reconsiderations: value.reconsiderations?.map(item => ({ ...item, viewer_may_confirm: false, viewer_confirmed: false })),
    scope: { ...value.scope, viewer_may_raise: false, viewer_open_objection: null, objections: value.scope.objections.map(item => ({ ...item, viewer_may_judge: false })) },
  };
}

test("the impact area is reached from the navigation with its place marked, leads with what each member needs to do, counts only what a member cannot open and works under the Official view", async ({ browser }, testInfo) => {
  test.setTimeout(600_000);
  const memo = `Observer memo ${randomUUID()}`;
  const fixture = await impactFixture(browser, "impact-area-reach", { reversibility: "irreversible", memo });
  try {
    const [owner, observer, consultant] = fixture.pages;
    const { topic, unique, t, claim, material } = fixture;
    const claimSentence = `“${claim.text}” — Verified fact. Cites the changed source. Review needed.`;
    const changed = [
      `1 recorded change; the newest is at Topic v${t}.`,
      "1 affected claim; 1 needs review.",
      "Affected claims cite 1 source you cannot open; it is counted, not shown.",
      "1 change leaves the decision premise undetermined.",
      "Reconsideration 1 of official version 1 is open.",
      "1 execution is halted pending judgment.",
      "2 members are affected.",
    ];

    // From a fresh overview, the navigation's Impact link moves the frame (the document stays), marks the place once and starts the impact and
    // executions reads; the header keeps the topic's facts and Read again, and has no content view to choose.
    await openTopic(consultant, topic);
    const sameDocument = await markDocument(consultant);
    const nav = workspaceNav(consultant);
    const link = nav.getByRole("link", { name: "Impact", exact: true });
    await expect(link).not.toHaveAttribute("aria-current", "page");
    // Positive control for the header without a content view below: the overview offers it.
    await expect(contextHeader(consultant).getByRole("button", { name: "Official view", exact: true })).toBeVisible();
    const opened = await openImpactReview<ImpactReviewRead>(consultant, topic, () => goToArea(consultant, "impact"));
    expect(opened.value.topic_version).toBe(t);
    expect(opened.value.changes.map(change => change.topic_version)).toEqual([t]);
    expect(opened.value.changes[0].claims.map(entry => entry.claim_id)).toEqual([claim.id]);
    await sameDocument();
    await expect(consultant).toHaveURL(new RegExp(`${routes.impact(topic)}$`));
    await expect(link).toHaveAttribute("aria-current", "page");
    // `has` is queried inside each list item, so it names the link from the page, not from the navigation.
    await expect(nav.getByRole("listitem").filter({ has: consultant.getByRole("link", { name: "Impact", exact: true }) }).getByText("Current location", { exact: true })).toBeVisible();
    await expect(nav.getByText("Current location", { exact: true })).toHaveCount(1);
    await expect(consultant).toHaveTitle(`Impact · ${fixture.title} · IdeaPot`);
    await expect(mainContent(consultant)).toBeFocused();
    await expect(readAgainButton(consultant)).toBeVisible();
    for (const view of ["Official view", "Exploration view"]) await expect(contextHeader(consultant).getByRole("button", { name: view, exact: true })).toHaveCount(0);
    await expect(impactReview(consultant).getByRole("heading", { level: 2, name: "Impact review", exact: true })).toBeVisible();

    // The review leads with its summary: nothing the consultant needs to do, then what changed in exact sentences, the sources the affected claim
    // cites that the consultant cannot open counted among them.
    expect(await summaryLeadsImpactReview(consultant)).toBe(true);
    const summary = impactSummary(consultant);
    await expect(summary.getByRole("heading", { level: 3, name: "Needs your attention", exact: true })).toBeVisible();
    await expect(summary.getByText("Nothing here needs your action.", { exact: true })).toBeVisible();
    await expect(impactActions(consultant)).toHaveCount(0);
    await expect(summary.getByRole("heading", { level: 3, name: "What changed", exact: true })).toBeVisible();
    await expect(impactSummaryLines(consultant)).toHaveText(changed);
    await expect(summary.getByRole("link", { name: changed[0], exact: true })).toHaveAttribute("href", `#impact-change-v${t}`);
    await expect(summary.getByRole("link", { name: changed[5], exact: true })).toHaveAttribute("href", "#impact-executions");
    // The row's affected claim is a claim-record row: its sentence, the way to it, and the count of the sources it cites that cannot be opened.
    const consultantClaim = impactChange(consultant, t).locator(`#impact-change-v${t}-claims > li`);
    await expect(consultantClaim).toHaveCount(1);
    await expect(consultantClaim).toHaveAttribute("data-claim-role", "cites_source");
    await expect(consultantClaim).toContainText(claimSentence);
    await expect(consultantClaim.getByRole("link", { name: "Open claim", exact: true })).toHaveAttribute("href", claimHref(topic, claim.id));
    await expect(consultantClaim.getByText("1 cited source you cannot open.", { exact: true })).toBeVisible();
    // The memo is counted, never named: no title, and the page names no record but the topic: the claim's and the public material's links
    // are their pseudonyms, with no address exempted from the scan.
    await noLeaks(consultant, [memo]);
    const hrefs = [claimHref(topic, claim.id), materialHref(topic, material)];
    const seen = await surfacesOf(consultant);
    // Positive controls, through the one scan configuration the page itself is held to (no address is exempted): both addresses are links in
    // the markup and the tree and carry no identifier but the topic's; and the former link addresses (the claim's and the material's, with
    // their identifiers), planted into the markup, the tree or the title, are caught.
    const scan = scanPolicy(unique, topic);
    for (const href of hrefs) {
      expect(seen.html).toContain(`href="${href}"`);
      expect(seen.tree.split("\n").some(line => urlLine(line, href))).toBe(true);
      expect(href.replace(topic, "")).not.toMatch(uuid);
    }
    for (const former of [`${routes.evidence(topic)}#claim-${claim.id}`, `${routes.evidence(topic)}#material-${material}`]) {
      for (const planted of plantedSurfaces(seen, former)) expect(() => scan(planted), `positive control: the former address ${former} is caught`).toThrow();
    }
    scan(seen);

    // The observer can open the memo: neither count line, while the same row and claim line are there.
    await expect(impactSummaryLines(observer)).toHaveText(changed.filter(line => line !== changed[2]));
    const observerClaim = impactChange(observer, t).locator(`#impact-change-v${t}-claims > li`);
    await expect(observerClaim).toContainText(claimSentence);
    await expect(observerClaim.getByText("1 cited source you cannot open.", { exact: true })).toHaveCount(0);
    await expect(summary.getByText(changed[2], { exact: true })).toBeVisible();

    // The owner needs to check again, confirm or state a position again, and judge the halted execution; the owner also stated a position on the
    // decision before the change, so the server lists "your statement no longer counts" with its S-09 row: the attention items that reach the impact
    // area, in the server's order, each with the way to where it is done. That statement item is one the former client-computed list never had.
    // The live list is there first; then a read the header's Read again starts.
    const needed = {
      understanding: `Check your understanding again at Topic v${t}.`,
      reconsideration: "Review the causes, then confirm that no change is needed or state your position on the decision again.",
      execution: "State your judgment on Execution 1.",
      statement: `State your position again at Topic v${t}.`,
    };
    await expect(impactActions(owner)).toHaveCount(4, live);
    // Waits for the four items that reach the area, so a different fourth sentence fails the exact set below with the real texts.
    const ownerRead = attentionRead<AttentionListRead>(owner, topic, list => list.items.filter(reachesImpact).length === 4);
    await readAgainButton(owner).click();
    const reaching = (await ownerRead).list.items.filter(reachesImpact);
    expect(reaching.map(item => item.action).sort()).toEqual(Object.values(needed).sort());
    await expect.poll(() => impactActions(owner).evaluateAll(items => items.map(item => item.getAttribute("data-item-key")))).toEqual(reaching.map(item => item.item_key));
    const ownerItem = (action: string) => impactActions(owner).and(itemByKey(owner, reaching.find(item => item.action === action)!.item_key));
    for (const action of Object.values(needed)) await expect(ownerItem(action).getByText(`Needed action: ${action}`, { exact: true })).toBeVisible();
    const primary = ownerItem(needed.understanding).getByRole("link", { name: "Open understanding and stance", exact: true });
    await expect(primary).toHaveAttribute("href", routes.understanding(topic));
    const ownerDocument = await markDocument(owner);
    const openExecution = ownerItem(needed.execution).getByRole("link", { name: "Open execution", exact: true });
    await expectExperienceFloor(areaRoot(owner, "impact"), { present: [primary, openExecution, ownerItem(needed.understanding).getByRole("button", { name: "Mark as read", exact: true })] });
    await reportDefaultViewBudget(owner, testInfo, "topic-impact", primaryActionOf(owner, "topic-impact"));
    await openExecution.click();
    await expect(owner).toHaveURL(new RegExp(`${routes.impact(topic)}#execution-1$`));
    await expect(executionItem(owner, 1)).toBeInViewport();
    // The reconsideration item leads to the decision area itself (its server anchor is the area): the area is entered with its entry point focused.
    await ownerItem(needed.reconsideration).getByRole("link", { name: "Open decision and consensus", exact: true }).click();
    await owner.waitForURL(url => url.pathname === routes.decision(topic) && url.hash === "");
    await expect(reconsiderationPanel(owner)).toBeVisible();
    await expect(mainContent(owner)).toBeFocused();
    await ownerDocument();

    // Under the Official view the impact area shows as it is; a claim's way turns the exploration view on, which the overview then keeps.
    await goToArea(owner, "overview");
    const official = contextHeader(owner).getByRole("button", { name: "Official view", exact: true });
    const exploration = contextHeader(owner).getByRole("button", { name: "Exploration view", exact: true });
    await openOfficialView(owner);
    await goToArea(owner, "impact");
    await expect(impactSummary(owner)).toBeVisible();
    await expect(impactChange(owner, t)).toBeVisible();
    await expect(executionItem(owner, 1)).toBeVisible();
    await impactChange(owner, t).locator(`#impact-change-v${t}-claims > li`).getByRole("link", { name: "Open claim", exact: true }).click();
    await owner.waitForURL(url => url.pathname === routes.evidence(topic) && url.hash === `#${recordAnchor("claim", claim.id)}`);
    await ready(owner);
    await expect(exploration).toHaveAttribute("aria-pressed", "true");
    await expect(owner.locator(`[id="${recordAnchor("claim", claim.id)}"]`)).toBeVisible();
    await expect(owner.locator(`[id="${recordAnchor("claim", claim.id)}"]`)).toBeInViewport();
    await goToArea(owner, "overview");
    await expect(exploration).toHaveAttribute("aria-pressed", "true");
    // A move through the impact area alone leaves the Official view as it was.
    await openOfficialView(owner);
    await goToArea(owner, "impact");
    await goToArea(owner, "overview");
    await expect(official).toHaveAttribute("aria-pressed", "true");
    await ownerDocument();
  } finally {
    await fixture.close();
  }
});

test("objection, execution and no-change forms report every problem at once, focus the first and land on the new or changed record", async ({ browser }) => {
  test.setTimeout(600_000);
  const fixture = await impactFixture(browser, "impact-area-forms", { reversibility: "reversible" });
  try {
    const [owner, observer, consultant] = fixture.pages;
    const { tag, unique, topic, claim, material } = fixture;

    // Raise a participation objection: opened in place with the focus on its first field; an empty submission reports both fields, focuses the
    // first and sends nothing; raised, the form closes, its opener goes and the focus lands on the new objection.
    const raises = countPosts(consultant, "raise_scope_objection");
    const raiseOpener = formOpener(impactScope(consultant), "Object to the participation scope");
    await expect(raiseOpener).toHaveAttribute("aria-expanded", "false");
    const raise = await form(impactScope(consultant), "Object to the participation scope");
    await expect(raiseOpener).toHaveAttribute("aria-expanded", "true");
    await formFloor(consultant, impactScope(consultant), "Object to the participation scope", "raise-scope-objection");
    await raise.getByRole("button", { name: "Submit objection", exact: true }).click();
    await expect(formStatus(consultant, "raise-scope-objection")).toHaveText("Not submitted: 2 fields need attention.");
    await expect(raise.getByLabel("How the decision affects you", { exact: true })).toHaveAccessibleDescription("Describe how the decision affects you.");
    await expect(raise.getByLabel("Why you should take part", { exact: true })).toHaveAccessibleDescription("Explain why you should take part in the decision.");
    await expect(raise.getByLabel("How the decision affects you", { exact: true })).toBeFocused();
    expect(raises()).toBe(0);
    await formFloor(consultant, impactScope(consultant), "Object to the participation scope", "raise-scope-objection");
    const raised = await raiseScopeObjection(consultant, `The decision changes my audits ${tag}`, `I audit the pilot teams ${tag}`);
    expect(raised.result).toMatchObject({ objection: 1, outcome: null });
    await expect(raiseOpener).toHaveCount(0);
    await expect(formOutcome(consultant, "raise-scope-objection")).toHaveText(
      "Participation objection 1 recorded. The participation scope is unchanged until the topic owner, you and every related member state the same judgment.",
    );
    await expect(scopeObjection(consultant, 1)).toBeFocused();
    await expect(impactScope(consultant).getByText("Your participation objection 1 is open.", { exact: true })).toBeVisible();
    expect(raises()).toBe(1);

    // Judge this objection: the focus is on the first judgment; an empty submission reports the judgment group and the reason, focuses the first
    // judgment and sends nothing.
    await expect(scopeObjection(owner, 1)).toBeVisible(live);
    const judgments = countPosts(owner, "judge_scope_objection");
    const judgeOpener = formOpener(scopeObjection(owner, 1), "Judge objection 1");
    await expect(judgeOpener).toHaveAttribute("aria-expanded", "false");
    const judge = await form(scopeObjection(owner, 1), "Judge objection 1");
    await formFloor(owner, scopeObjection(owner, 1), "Judge objection 1", "judge-scope-objection-1");
    await judge.getByRole("button", { name: "Submit judgment", exact: true }).click();
    await expect(formStatus(owner, "judge-scope-objection-1")).toHaveText("Not submitted: 2 fields need attention.");
    await expect(judge.getByRole("group", { name: "Judgment", exact: true })).toHaveAccessibleDescription("Choose Accept or Reject.");
    await expect(judge.getByLabel("Reason for your judgment", { exact: true })).toHaveAccessibleDescription("Give a reason for your judgment.");
    await expect(judge.getByRole("radio", { name: "Accept", exact: true })).toBeFocused();
    expect(judgments()).toBe(0);
    await formFloor(owner, scopeObjection(owner, 1), "Judge objection 1", "judge-scope-objection-1");

    // Register an execution: an empty submission reports all four fields with the focus on the name; under the Official view the registration
    // lands on the new execution at once (the impact area has no content view to wait for).
    const registrations = countPosts(observer, "register_execution");
    const registerOpener = formOpener(executions(observer), "Register execution");
    await expect(registerOpener).toHaveAttribute("aria-expanded", "false");
    const register = await form(executions(observer), "Register execution");
    await formFloor(observer, executions(observer), "Register execution", "register-execution");
    await register.getByRole("button", { name: "Register execution", exact: true }).click();
    await expect(formStatus(observer, "register-execution")).toHaveText("Not submitted: 4 fields need attention.");
    await expect(register.getByLabel("Execution name", { exact: true })).toHaveAccessibleDescription("Name the execution.");
    await expect(register.getByLabel("Description", { exact: true })).toHaveAccessibleDescription("Describe the execution.");
    await expect(register.getByRole("combobox", { name: "Assignee", exact: true })).toHaveAccessibleDescription("Choose a related member as the assignee.");
    await expect(register.getByRole("combobox", { name: "Reversibility", exact: true })).toHaveAccessibleDescription("Choose whether the execution can be reversed.");
    await expect(register.getByLabel("Execution name", { exact: true })).toBeFocused();
    expect(registrations()).toBe(0);
    await formFloor(observer, executions(observer), "Register execution", "register-execution");
    await goToArea(observer, "overview");
    await openOfficialView(observer);
    const registered = await registerExecution<unknown>(observer, { name: `Pilot review ${tag}`, description: `Review the pilot weekly ${tag}`, assignee: OWNER, reversibility: "reversible" });
    expect(registered.result.number).toBe(2);
    await expect(executionItem(observer, 2)).toBeFocused();
    await expect(impactFocusDeferred(observer)).toHaveCount(0);
    expect(registrations()).toBe(1);

    // State your judgment: an empty submission reports the judgment, the reason and the review condition; Maintain without risk and conditions
    // reports that one field (its hint before the problem) and focuses it; stated, the focus lands on the execution.
    const statements = countPosts(observer, "state_execution_judgment");
    const judgmentOpener = formOpener(executionItem(observer, 1), "State judgment");
    await expect(judgmentOpener).toHaveAttribute("aria-expanded", "false");
    const judgment = await form(executionItem(observer, 1), "State judgment");
    const conditions = judgment.getByLabel("Risk and conditions", { exact: true });
    await formFloor(observer, executionItem(observer, 1), "State judgment", "state-judgment-1");
    await judgment.getByRole("button", { name: "State judgment", exact: true }).click();
    await expect(formStatus(observer, "state-judgment-1")).toHaveText("Not submitted: 3 fields need attention.");
    await expect(judgment.getByRole("group", { name: "Judgment", exact: true })).toHaveAccessibleDescription("Choose a judgment.");
    await expect(judgment.getByLabel("Reason", { exact: true })).toHaveAccessibleDescription("Give a reason for your judgment.");
    await expect(judgment.getByLabel("Review condition", { exact: true })).toHaveAccessibleDescription("State when this judgment should be reviewed.");
    await expect(conditions).toHaveAccessibleDescription(conditionsHint);
    await expect(conditions).not.toHaveAttribute("aria-invalid");
    await expect(judgment.getByRole("radio", { name: "Maintain", exact: true })).toBeFocused();
    await judgment.getByRole("radio", { name: "Maintain", exact: true }).check();
    await judgment.getByLabel("Reason", { exact: true }).fill(`The pilot stays useful ${tag}`);
    await judgment.getByLabel("Review condition", { exact: true }).fill(`Review after the first week ${tag}`);
    await judgment.getByRole("button", { name: "State judgment", exact: true }).click();
    await expect(formStatus(observer, "state-judgment-1")).toHaveText("Not submitted: 1 field needs attention.");
    await expect(conditions).toHaveAccessibleDescription(`${conditionsHint} State the risk and conditions for this judgment.`);
    await expect(conditions).toBeFocused();
    expect(statements()).toBe(0);
    await formFloor(observer, executionItem(observer, 1), "State judgment", "state-judgment-1");
    const stated = await stateJudgment<unknown>(observer, 1, {
      judgment: "Maintain", reason: `The pilot stays useful ${tag}`, conditions: `Only while both teams take part ${tag}`, review: `Review after the first week ${tag}`,
    });
    expect(stated.result).toMatchObject({ number: 1, held: null });
    await expect(executionItem(observer, 1)).toBeFocused();
    expect(statements()).toBe(1);

    // Add a progress note and Record the completion: opened in place with the focus on the note; an empty submission reports the note, focuses it
    // and sends nothing (nothing is recorded, so the execution stays open).
    const progressPosts = countPosts(observer, "record_execution_progress");
    for (const [name, base, label, problem] of [
      ["Record progress", "record-progress-1", "Progress note", "Write a progress note."],
      ["Record completion", "record-completion-1", "Completion note", "Write a completion note."],
    ] as const) {
      const opener = formOpener(executionItem(observer, 1), name);
      await expect(opener).toHaveAttribute("aria-expanded", "false");
      const note = await form(executionItem(observer, 1), name);
      await expect(opener).toHaveAttribute("aria-expanded", "true");
      await formFloor(observer, executionItem(observer, 1), name, base);
      await note.getByRole("button", { name, exact: true }).click();
      await expect(formStatus(observer, base)).toHaveText("Not submitted: 1 field needs attention.");
      await expect(note.getByLabel(label, { exact: true })).toHaveAccessibleDescription(problem);
      await expect(note.getByLabel(label, { exact: true })).toBeFocused();
      expect(progressPosts()).toBe(0);
      await formFloor(observer, executionItem(observer, 1), name, base);
    }

    // Confirm that no change is needed, in the decision area after the open reconsideration: an empty submission reports the reason and sends
    // nothing; confirmed while another related member has not, the focus lands on the open reconsideration.
    await goToArea(owner, "decision");
    const confirmations = countPosts(owner, "confirm_no_change_needed");
    const noChangeOpener = formOpener(decisionPanel(owner), "Confirm no change needed");
    await expect(noChangeOpener).toHaveAttribute("aria-expanded", "false");
    const confirm = await form(decisionPanel(owner), "Confirm no change needed");
    await formFloor(owner, decisionPanel(owner), "Confirm no change needed", "confirm-no-change-1");
    await confirm.getByRole("button", { name: "Confirm no change needed", exact: true }).click();
    await expect(formStatus(owner, "confirm-no-change-1")).toHaveText("Not submitted: 1 field needs attention.");
    await expect(confirm.getByLabel("Why no change is needed", { exact: true })).toHaveAccessibleDescription("Give a reason why no change is needed.");
    await expect(confirm.getByLabel("Why no change is needed", { exact: true })).toBeFocused();
    expect(confirmations()).toBe(0);
    await formFloor(owner, decisionPanel(owner), "Confirm no change needed", "confirm-no-change-1");
    const confirmed = await confirmNoChange(owner, `The second team was never a premise ${tag}`);
    expect(confirmed.result).toMatchObject({ reconsideration: 1, closed: false });
    await expect(reconsiderationPanel(owner)).toBeFocused();
    await expect(noChangeOpener).toHaveCount(0);
    expect(confirmations()).toBe(1);
    scanPolicy(unique, topic)(await surfacesOf(observer));
  } finally {
    await fixture.close();
  }
});

test("a lost response keeps each S-09 form's inputs across an area move and Read again and confirms the record once", async ({ browser }) => {
  test.setTimeout(600_000);
  const fixture = await impactFixture(browser, "impact-area-lost", { reversibility: "reversible" });
  try {
    const [owner, observer, consultant] = fixture.pages;
    const { tag, topic } = fixture;

    // The raise commits but its response is lost: the form stays open with its inputs and the unknown line.
    const raises = countPosts(consultant, "raise_scope_objection");
    const impactText = `The decision changes my audits ${tag}`;
    const reasonText = `I audit the pilot teams ${tag}`;
    const lostRaise = await loseNextResponse(consultant, "raise_scope_objection");
    const raise = await fillScopeObjection(consultant, impactText, reasonText);
    await raise.getByRole("button", { name: "Submit objection", exact: true }).click();
    const raiseStatus = formStatus(consultant, "raise-scope-objection");
    await expect(raiseStatus).toHaveText(formUnknown);
    const lost = lostRaise();
    const raiseOpener = formOpener(impactScope(consultant), "Object to the participation scope");
    const raiseKept = async () => {
      await expect(raiseOpener).toHaveAttribute("aria-expanded", "true");
      await expect(formRegion(consultant, "raise-scope-objection")).toBeVisible();
      await expect(raiseStatus).toHaveText(formUnknown);
      await expect(raise.getByLabel("How the decision affects you", { exact: true })).toHaveValue(impactText);
      await expect(raise.getByLabel("Why you should take part", { exact: true })).toHaveValue(reasonText);
    };
    await raiseKept();
    await formFloor(consultant, impactScope(consultant), "Object to the participation scope", "raise-scope-objection");

    // The read then shows the objection open, yet the opener, the form and the unknown line stay: through Read again and an area move.
    const reread = await readAgainReflected<ImpactReviewRead>(consultant, impactReview(consultant), "read_impact_review_reflected");
    expect(reread.scope.viewer_open_objection).toBe(1);
    await expect(impactScope(consultant).getByText("Your participation objection 1 is open.", { exact: true })).toBeVisible();
    await raiseKept();
    await goToArea(consultant, "overview");
    await goToArea(consultant, "impact");
    await raiseKept();

    // A changed input is not sent; put back, the same request confirms the lost one: the same bytes, the same receipt, one objection.
    await raise.getByLabel("How the decision affects you", { exact: true }).fill(`${impactText} edited`);
    await raise.getByRole("button", { name: "Submit objection", exact: true }).click();
    await expect(raiseStatus).toHaveText(formUnconfirmedEdited);
    expect(raises()).toBe(1);
    await raise.getByLabel("How the decision affects you", { exact: true }).fill(impactText);
    const raised = await impactSubmit<RaiseScopeObjectionRequest, ScopeObjectionResult>(consultant, raise, "Object to the participation scope", impactCommit("raise_scope_objection"));
    expect(raised.request.postData()).toBe(lost.body);
    expect(raised.result).toEqual(JSON.parse(lost.text));
    expect(raises()).toBe(2);
    await expect(raiseOpener).toHaveCount(0);
    expect((await readAgainReflected<ImpactReviewRead>(consultant, impactReview(consultant), "read_impact_review_reflected")).scope.objections.map(item => item.objection)).toEqual([1]);

    // A judgment on the execution commits but its response is lost: kept through an area move and Read again, confirmed once by the same request.
    const statements = countPosts(observer, "state_execution_judgment");
    const input: StateJudgmentInput = { judgment: "Maintain", reason: `The pilot stays useful ${tag}`, conditions: `Only while both teams take part ${tag}`, review: `Review after a week ${tag}` };
    const lostStatement = await loseNextResponse(observer, "state_execution_judgment");
    const judgment = await fillExecutionJudgment(observer, 1, input);
    await judgment.getByRole("button", { name: "State judgment", exact: true }).click();
    const judgmentStatus = formStatus(observer, "state-judgment-1");
    await expect(judgmentStatus).toHaveText(formUnknown);
    const lostJudgment = lostStatement();
    const judgmentKept = async () => {
      await expect(formOpener(executionItem(observer, 1), "State judgment")).toHaveAttribute("aria-expanded", "true");
      await expect(formRegion(observer, "state-judgment-1")).toBeVisible();
      await expect(judgmentStatus).toHaveText(formUnknown);
      await expect(judgment.getByRole("radio", { name: "Maintain", exact: true })).toBeChecked();
      await expect(judgment.getByLabel("Reason", { exact: true })).toHaveValue(input.reason);
      await expect(judgment.getByLabel("Risk and conditions", { exact: true })).toHaveValue(input.conditions!);
    };
    await judgmentKept();
    await formFloor(observer, executionItem(observer, 1), "State judgment", "state-judgment-1");
    await goToArea(observer, "overview");
    const rereadExecutions = executionsRead<ExecutionsRead>(observer, topic, () => true);
    await readAgainButton(observer).click();
    await rereadExecutions;
    await goToArea(observer, "impact");
    await judgmentKept();
    await judgment.getByLabel("Reason", { exact: true }).fill(`${input.reason} edited`);
    await judgment.getByRole("button", { name: "State judgment", exact: true }).click();
    await expect(judgmentStatus).toHaveText(formUnconfirmedEdited);
    expect(statements()).toBe(1);
    await judgment.getByLabel("Reason", { exact: true }).fill(input.reason);
    const stated = await impactSubmit<unknown, ExecutionResult>(observer, judgment, "State judgment", executionCommit("state_execution_judgment"));
    expect(stated.request.postData()).toBe(lostJudgment.body);
    expect(stated.result).toEqual(JSON.parse(lostJudgment.text));
    expect(statements()).toBe(2);

    // The last confirmation that no change is needed commits but its response is lost: the read then shows the reconsideration closed, yet its
    // opener, form and unknown line stay until the same submission confirms it; only then does the opener go.
    await confirmNoChange(owner, `The second team was never a premise ${tag}`);
    const noChangeReason = `Two teams were never required ${tag}`;
    const lostConfirmation = await loseNextResponse(observer, "confirm_no_change_needed");
    const confirm = await fillNoChange(observer, noChangeReason);
    await confirm.getByRole("button", { name: "Confirm no change needed", exact: true }).click();
    const confirmStatus = formStatus(observer, "confirm-no-change-1");
    await expect(confirmStatus).toHaveText(formUnknown);
    const lostNoChange = lostConfirmation();
    await expect(reconsiderationClosed(observer)).toBeVisible(live);
    await expect(reconsiderationPanel(observer)).toHaveCount(0);
    const noChangeOpener = formOpener(decisionPanel(observer), "Confirm no change needed");
    await expect(noChangeOpener).toHaveAttribute("aria-expanded", "true");
    await expect(formRegion(observer, "confirm-no-change-1")).toBeVisible();
    await expect(confirmStatus).toHaveText(formUnknown);
    await expect(confirm.getByLabel("Why no change is needed", { exact: true })).toHaveValue(noChangeReason);
    await formFloor(observer, decisionPanel(observer), "Confirm no change needed", "confirm-no-change-1");
    const confirmed = await impactSubmit<NoChangePayload["request"], NoChangeResult>(observer, confirm, "Confirm no change needed", noChangeCommit);
    expect(confirmed.request.postData()).toBe(lostNoChange.body);
    expect(confirmed.result).toEqual(JSON.parse(lostNoChange.text));
    expect(confirmed.result).toMatchObject({ reconsideration: 1, closed: true });
    await expect(noChangeOpener).toHaveCount(0);
    await expect(reconsiderationClosed(observer)).toBeFocused();

    // A progress note confirmed after leaving the area: back on it, the form is closed with its sentence and the focus is not pulled to the execution.
    const release = await holdNextResponse(observer, "record_execution_progress");
    await goToArea(observer, "impact");
    const progress = await form(executionItem(observer, 1), "Record progress");
    await progress.getByLabel("Progress note", { exact: true }).fill(`The second team started ${tag}`);
    // The read that holds the note may come from the live update before the held answer is released: wait for it from before the submission.
    const settled = executionsRead<ExecutionsRead>(observer, topic, value => value.executions.find(execution => execution.number === 1)?.progress.length === 1);
    await progress.getByRole("button", { name: "Record progress", exact: true }).click();
    await goToArea(observer, "overview");
    const answered = await release();
    expect(answered.ok(), await answered.text()).toBe(true);
    await settled;
    await goToArea(observer, "impact");
    await expect(formOpener(executionItem(observer, 1), "Record progress")).toHaveAttribute("aria-expanded", "false");
    await expect(formRegion(observer, "record-progress-1")).toBeHidden();
    // The note itself is listed; its receipt, confirmed while the area was away, is never drawn on return.
    await expect(executionItem(observer, 1)).toContainText(`The second team started ${tag}`);
    await expect(formOutcome(observer, "record-progress-1")).toHaveCount(0);
    await expect(observer.getByText("Progress recorded.", { exact: true })).toHaveCount(0);
    await expect(mainContent(observer)).toBeFocused();
    await expect(executionItem(observer, 1)).not.toBeFocused();
  } finally {
    await fixture.close();
  }
});

test("a conflicted draft is kept until Read again, another member reads the same impact review and a refusal clears every S-09 draft", async ({ browser }) => {
  test.setTimeout(600_000);
  const fixture = await impactFixture(browser, "impact-area-conflict", { reversibility: "reversible" });
  try {
    const [owner, observer, consultant] = fixture.pages;
    const { tag, topic, t, ownerId } = fixture;

    // The owner drafts a judgment on the execution; the observer states one first, which changes the execution's version.
    const ownerInput: StateJudgmentInput = { judgment: "Restrict", reason: `Only one team for now ${tag}`, conditions: `Hold the second team back ${tag}`, review: `Review in a month ${tag}` };
    const draft = await fillExecutionJudgment(owner, 1, ownerInput);
    await stateJudgment(observer, 1, { judgment: "Maintain", reason: `The pilot stays useful ${tag}`, conditions: `Only while both teams take part ${tag}`, review: `Review after a week ${tag}` });
    await expect(executionItem(owner, 1).locator("#execution-1-judges")).toContainText(`${OBSERVER} (related member) — Maintain`, live);

    // The owner's submission is a conflict: the shared sentence, the inputs kept; the observer sees nothing of the owner's draft.
    await draft.getByRole("button", { name: "State judgment", exact: true }).click();
    const status = formStatus(owner, "state-judgment-1");
    await expect(status).toHaveText(conflicted);
    await expect(draft.getByRole("radio", { name: "Restrict", exact: true })).toBeChecked();
    await expect(draft.getByLabel("Reason", { exact: true })).toHaveValue(ownerInput.reason);
    await formFloor(owner, executionItem(owner, 1), "State judgment", "state-judgment-1");
    await noLeaks(observer, [ownerInput.reason, ownerInput.conditions!]);

    // The header's Read again on another area discards the conflicted draft: back on the impact area, the form starts again from the current version.
    await goToArea(owner, "overview");
    const reread = executionsRead<ExecutionsRead>(owner, topic, () => true);
    await readAgainButton(owner).click();
    await reread;
    await goToArea(owner, "impact");
    await expect(formOpener(executionItem(owner, 1), "State judgment")).toHaveAttribute("aria-expanded", "true");
    await expect(formRegion(owner, "state-judgment-1")).toBeVisible();
    await expect(status).toHaveCount(0);
    const restarted = await form(executionItem(owner, 1), "State judgment");
    await expect(restarted.getByRole("radio", { name: "Restrict", exact: true })).not.toBeChecked();
    await expect(restarted.getByLabel("Reason", { exact: true })).toHaveValue("");

    // The three members read the same impact review (but for their own understanding check and permissions) and the same lines of what changed.
    const reads: ImpactReviewRead[] = [];
    for (const page of fixture.pages) reads.push(await readAgainReflected<ImpactReviewRead>(page, impactReview(page), "read_impact_review_reflected"));
    expect(shared(reads[1])).toEqual(shared(reads[0]));
    expect(shared(reads[2])).toEqual(shared(reads[0]));
    const changed = [
      `1 recorded change; the newest is at Topic v${t}.`,
      "1 affected claim; 1 needs review.",
      "1 change leaves the decision premise undetermined.",
      "Reconsideration 1 of official version 1 is open.",
      "1 execution needs a judgment.",
      "2 members are affected.",
    ];
    for (const page of fixture.pages) await expect(impactSummaryLines(page)).toHaveText(changed);

    // The consultant leaves an objection draft open and is removed: the frame's one refusal screen, nothing of the topic, its records or the draft.
    const draftImpact = `A draft the consultant never sent ${tag}`;
    const draftReason = `A reason the consultant never sent ${tag}`;
    await fillScopeObjection(consultant, draftImpact, draftReason);
    run(["admin", "topic-member", "remove", "--topic", topic, "--actor-id", ownerId, "--member-handle", CONSULTANT]);
    await expect(consultant.getByRole("main").getByRole("heading", { name: topicUnavailable, exact: true })).toBeVisible(cliLive);
    await expect(areaRoot(consultant, "impact")).toHaveCount(0);
    const secrets = [fixture.title, fixture.claim.text, draftImpact, draftReason, `Pilot rollout ${tag}`];
    await noLeaks(consultant, secrets);

    // Every address of the topic's six screens is the same refusal screen, and the topic read answers as for a topic that does not exist.
    const seen: string[] = [];
    for (const path of [routes.topic(topic), routes.evidence(topic), routes.understanding(topic), routes.decision(topic), routes.concepts(topic), routes.impact(topic)]) {
      await consultant.goto(path);
      await expect(consultant.getByRole("main").getByRole("heading", { name: topicUnavailable, exact: true })).toBeVisible();
      await noLeaks(consultant, secrets);
      seen.push(await consultant.getByRole("main").ariaSnapshot());
    }
    expect(new Set(seen).size).toBe(1);
    const refused = await refusedTopicRead(consultant, routes.impact(topic), topic);
    const unknown = randomUUID();
    expect(await refusedTopicRead(consultant, routes.impact(unknown), unknown)).toBe(refused);
    expect(refused).not.toContain(topic);

    // Admitted again, the frame opens the topic and no objection draft is left.
    run(["admin", "topic-member", "admit", "--topic", topic, "--actor-id", ownerId, "--member-handle", CONSULTANT]);
    await openTopic(consultant, topic);
    await goToArea(consultant, "impact");
    const raiseOpener = formOpener(impactScope(consultant), "Object to the participation scope");
    await expect(raiseOpener).toHaveAttribute("aria-expanded", "false");
    await expect(formStatus(consultant, "raise-scope-objection")).toHaveCount(0);
    const fresh = await form(impactScope(consultant), "Object to the participation scope");
    await expect(fresh.getByLabel("How the decision affects you", { exact: true })).toHaveValue("");
    await expect(fresh.getByLabel("Why you should take part", { exact: true })).toHaveValue("");
  } finally {
    await fixture.close();
  }
});
