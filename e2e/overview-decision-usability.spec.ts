import { mkdtempSync, rmSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { randomUUID } from "node:crypto";
import { expect, test } from "@playwright/test";
import type { Browser, BrowserContext, Locator, Page, TestInfo } from "@playwright/test";
import {
  askButton, disclosureSummary, documentScrollReading, keyboardFocusReading, mainContent, openDecision, privatePanel, reliedEvidence, skipLink,
  summaryOf, workMode, workModeAnnounce, workModeFull, workModeSimple, workModeSwitch,
  agreeNeedsAlignment, areaRoot, attentionKeys, attentionRead, checkUnderstanding, cliLive, consensusLine, contextHeader, contextSummary, countedActions,
  countPosts, decisionBanner, decisionChangeHeading, decisionPanel, edgesAtScrollStart, expectAgreeBlocked, expectAttentionOrder, expectDecisionOrder, expectExperienceFloor,
  expectFormOutcome, expectHeaderBar, expectNextStep, expectOverviewLeadsWithList, expectTopicVersion, expectTopicVersionOf, expectUnderstandingStep, fillStatement, form,
  formOutcome, freshness, goToArea, headerBar, impactActions, itemByKey, keyQuestions, latestCheck, memberRow, nextStep, noHorizontalOverflow, openHome, openImpactReview,
  openPrivatePanel, openTopicAttention, ownCursor, privatePanelToggle, reachesImpact, readAgainReflected, readyDecision, redoAction, registerMaterial, reportLayout, reportTask,
  routes, seedTopicAccounts, shownTopicVersion, signIn, openUnderstanding, statementOpener, submitTo, summaryActionsAbove, summaryActionsLink, summaryEvidenceEmpty,
  summaryJudgmentsEmpty, summarySection, topicLine, topicVersion, understanding, wordingChange, wordingHeading, workbench, workspaceNav,
  answerQuestion, fillCheckReason,
} from "./support";
import type { AttentionItemRead, AttentionListRead, KeyboardFocusReading } from "./support";

/** The statement the app sent (`AgreementCommandWire` with `RecordDecisionStatement`), the fields these tests read. */
type StatementSent = { request: { action: { RecordDecisionStatement: { position: string; reason: string; audience: string } } } };
/** The decision read's related members, the fields these tests read. */
type AgreementRead = { related_members: { is_viewer: boolean; statement: { position: string; reason: string | null } | null }[] };

// The overview's one list, the decision area's order and what Agree needs (12.25 S3–S7, S9), with tracer_owner, tracer_observer (member A) and
// tracer_consultant (member B), all three related to the decision. Sentences from crates/web/src/i18n/en.rs and the server's attention items
// (crates/application/src/services/attention/items.rs); measurements are report only (`screen-measure-…` and `task-…` attachments).
const OWNER = "tracer_owner";
const MEMBER_A = "tracer_observer";
const MEMBER_B = "tracer_consultant";
const passwords: Record<string, string | undefined> = {
  [OWNER]: process.env.TRACER_OWNER_PASSWORD, [MEMBER_A]: process.env.TRACER_OBSERVER_PASSWORD, [MEMBER_B]: process.env.TRACER_CONSULTANT_PASSWORD,
};
if (!process.env.IDEAPOT_CLI || Object.values(passwords).some(value => !value)) throw new Error("Set IDEAPOT_CLI and all three TRACER account passwords");

// The window of the agent usability pass and of the plan's measurements (S9).
const viewport = { width: 1280, height: 900 };
const viewportLabel = "1280x900";
const upToDate = "Up to date";
const allStated = (wording: number) => `Every related member has stated on decision wording v${wording}.`;
const reviewNeeded = (wording: number, previous: number) =>
  `Review needed: decision wording v${wording} replaces v${previous}. Statements on earlier wording do not count; every related member must state on v${wording}.`;
const dissentReason = (wording: number) => `${MEMBER_A} dissents from decision wording v${wording}.`;
// Report-only targets (S9): the header at most 200px high, the wording's heading and the statement opener inside the first viewport, the banner at
// the top of the panel, no action to find what to do now, the Agree path in at most 10 actions.
const headerTarget = 200;
const agreeTarget = 10;

type Pages = { owner: Page; a: Page; b: Page };
type Fixture = {
  unique: string; topic: string; question: string; pages: Pages;
  /** The owner registers a new version of the material the topic's claim cites (a context change: Topic v+1). */
  revise: () => void;
  /** Another member records an unrelated claim (a live update that moves no topic version). */
  recordClaim: (body: string) => void;
  close: () => Promise<void>;
};

/**
 * One topic owned by tracer_owner with members A and B, all three related; the owner's public material and an uncertainty claim citing it; each
 * of the three signs in at 1280×900 and opens the understanding area.
 */
async function open(browser: Browser, label: string, title = `Overview and decision ${label}`): Promise<Fixture> {
  const directory = mkdtempSync(join(tmpdir(), `ideapot-overview-decision-${label}-`));
  const contexts: BrowserContext[] = [];
  const close = async () => { await Promise.all(contexts.map(context => context.close())); rmSync(directory, { recursive: true, force: true }); };
  try {
    const unique = randomUUID();
    const { topic } = seedTopicAccounts(directory, `overview-decision-${label}-${unique}`, {
      owner: OWNER, title: `${title} ${unique}`, purpose: `Find what to do now and decide the pilot ${unique}`, members: [MEMBER_A, MEMBER_B],
      related: [{ handle: OWNER, reason: `Owns the pilot ${unique}` }, { handle: MEMBER_A, reason: `Runs the pilot ${unique}` }, { handle: MEMBER_B, reason: `Funds the pilot ${unique}` }],
    });
    const material = registerMaterial(directory, topic, OWNER, { filename: "pilot-log.md", title: `Pilot log ${unique}`, body: `# Pilot log ${unique}`, audience: "Topic members" }).target_id;
    const claim = (as: string, body: string, evidence: { material_id: string; version: number }[]) =>
      workbench(directory, topic, as, { RecordClaim: { body, form: "Claim", state: "Uncertainty", evidence, condition: null, scope: null, review_result: null } });
    claim(OWNER, `The pilot log shows two teams ${unique}`, [{ material_id: material, version: 1 }]);
    const member = async (handle: string) => {
      const context = await browser.newContext({ viewport });
      contexts.push(context);
      const page = await context.newPage();
      await signIn(page, handle, passwords[handle]!);
      await openUnderstanding(page, topic);
      return page;
    };
    const pages = { owner: await member(OWNER), a: await member(MEMBER_A), b: await member(MEMBER_B) };
    return {
      unique, topic, question: `What does the pilot include ${unique}?`, pages,
      revise: () => { workbench(directory, topic, OWNER, { ReviseMaterial: { material_id: material, version: 1, filename: "pilot-log.md", body: `# Pilot log ${unique} v2`, reason: `One team left ${unique}` } }); },
      recordClaim: body => { claim(MEMBER_B, body, []); },
      close,
    };
  } catch (error) {
    await close();
    throw error;
  }
}

/** States `position` on the decision through the statement form (reason visible to the related members); lands on the member's own row. */
async function state(page: Page, position: "Dissent" | "Hold", reason: string) {
  const statement = await form(decisionPanel(page), "Your statement");
  await fillStatement(statement, position, "RelatedMembers", reason);
  await submitTo(page, statement, "Submit statement", "agreement");
}

/**
 * The owner adds the key question and B checks it (aligned); all three move to the decision area, where the owner proposes the wording (and,
 * with `revise`, revises it to v2); then, with `statements`, the owner holds, A dissents and B holds (B last, so B's page says `Statement
 * recorded.`). Returns the wording version. Every page ends on the decision area.
 */
async function decide(fixture: Fixture, options: { revise?: boolean; statements?: boolean } = {}): Promise<number> {
  const { owner, a, b } = fixture.pages;
  const all = [owner, a, b];
  const add = await form(understanding(owner), "Add key question");
  await add.getByLabel("Key question", { exact: true }).fill(fixture.question);
  await submitTo(owner, add, "Add key question", "understanding");
  for (const page of all) await expect(keyQuestions(understanding(page)).getByText(fixture.question, { exact: true })).toBeVisible();
  await expectTopicVersionOf(understanding(b), understanding(owner));
  await checkUnderstanding(b, fixture.question, `B understands the pilot ${fixture.unique}`, `B checked the pilot ${fixture.unique}`);
  const version = await topicVersion(b);
  for (const page of all) {
    await goToArea(page, "decision");
    await expectTopicVersion(decisionPanel(page), version);
  }
  const propose = await form(decisionPanel(owner), "Propose decision wording");
  await propose.getByLabel("Decision wording", { exact: true }).fill(`Run the pilot with two teams ${fixture.unique}`);
  await propose.getByLabel("Conditions (optional)", { exact: true }).fill(`Only reversible steps ${fixture.unique}`);
  await submitTo(owner, propose, "Propose decision wording", "agreement");
  let wording = 1;
  if (options.revise) {
    const revise = await form(decisionPanel(owner), "Revise wording");
    await revise.getByLabel("Decision wording", { exact: true }).fill(`Run the pilot with two teams for six weeks ${fixture.unique}`);
    await revise.getByLabel("Reason for revision", { exact: true }).fill(`Say how long the pilot runs ${fixture.unique}`);
    await submitTo(owner, revise, "Revise wording", "agreement");
    wording = 2;
  }
  for (const page of all) await expect(wordingHeading(page)).toHaveText(`Decision wording v${wording} · Topic v${version}`);
  if (options.statements ?? true) {
    await state(owner, "Hold", `The owner holds until the costs are known ${fixture.unique}`);
    await state(a, "Dissent", `A dissents: one team is not enough ${fixture.unique}`);
    await state(b, "Hold", `B holds until the log is complete ${fixture.unique}`);
  }
  return wording;
}

/** Reports the height of the context header of `page` in its current window as `measure` (`header-height-narrow` below 720px wide). */
async function reportHeader(testInfo: TestInfo, page: Page, target: number, context: Record<string, string>, measure: "header-height" | "header-height-narrow" = "header-height") {
  const box = (await contextHeader(page).boundingBox())!;
  const size = page.viewportSize()!;
  await reportLayout(testInfo, { measure, px: box.height, target, viewport: `${size.width}x${size.height}`, context });
}

/** Reports where the wording's heading starts and the statement opener ends in the decision area's first viewport. */
async function reportDecisionPlaces(testInfo: TestInfo, page: Page, change: string) {
  const heading = await edgesAtScrollStart(wordingHeading(page));
  const opener = await edgesAtScrollStart(statementOpener(page));
  await reportLayout(testInfo, { measure: "decision-wording-top", px: heading.top, target: viewport.height, viewport: viewportLabel, context: { change } });
  await reportLayout(testInfo, { measure: "statement-opener-bottom", px: opener.bottom, target: viewport.height, viewport: viewportLabel, context: { change } });
}

test("the header is one bar and the decision area leads with the change, the wording and the statement", async ({ browser }, testInfo) => {
  test.setTimeout(300_000);
  const fixture = await open(browser, "decision");
  try {
    const wording = await decide(fixture, { revise: true });
    const { b } = fixture.pages;
    const panel = decisionPanel(b);

    // The header: its controls in one bar; its height with the panel closed and open (report only).
    await expectHeaderBar(b, true);
    await reportHeader(testInfo, b, headerTarget, { area: "decision", panel: "closed", language: "en" });
    await openPrivatePanel(b);
    await expectHeaderBar(b, true);
    await reportHeader(testInfo, b, headerTarget, { area: "decision", panel: "open", language: "en" });
    await privatePanelToggle(b).click();
    await expect(privatePanelToggle(b)).toHaveAttribute("aria-expanded", "false");

    // Before the change: no banner, the wording and the statement opener above the summary; every related member stated on v2 and the tally
    // counts no one as not stated; B's own statement says it was recorded.
    await expectDecisionOrder(b, null);
    await reportDecisionPlaces(testInfo, b, "none");
    const before = await shownTopicVersion(panel);
    await expect(wordingChange(b).locator("#wording-review-status")).toHaveText(allStated(wording));
    await expect(consensusLine(b)).not.toContainText("not stated");
    await expectFormOutcome(b, "record-statement", "Statement recorded.");

    // The owner registers a new version of the cited material: B's decision area, without a reload, leads with the change.
    fixture.revise();
    const current = before + 1;
    await expectTopicVersion(panel, current, cliLive);
    await expect(panel.getByRole("heading", { name: decisionChangeHeading(current), exact: true })).toBeVisible();
    await expectDecisionOrder(b, decisionChangeHeading(current));
    // The banner's top against the top of the panel's content (inside its border and padding): 0 when nothing of the panel is above it.
    const bannerTop = (await edgesAtScrollStart(decisionBanner(b))).top;
    const panelInset = await panel.evaluate(element => parseFloat(getComputedStyle(element).borderTopWidth) + parseFloat(getComputedStyle(element).paddingTop));
    const panelTop = (await edgesAtScrollStart(panel)).top + panelInset;
    await reportLayout(testInfo, { measure: "decision-banner-offset", px: bannerTop - panelTop, target: 0, viewport: viewportLabel, context: { change: "material revised", from: "panel content top" } });
    await reportLayout(testInfo, { measure: "decision-banner-top", px: bannerTop, target: viewport.height, viewport: viewportLabel, context: { change: "material revised" } });
    await reportDecisionPlaces(testInfo, b, "material revised");

    // The header says the same version and that the read is current; "Not current" is only the failed read's sentence.
    await expect(freshness(b)).toHaveText(upToDate);
    await expect(topicLine(b)).toHaveText(new RegExp(`^Purpose v\\d+ · Topic v${current}$`));
    await expect(contextHeader(b)).not.toContainText("Not current");
    await expect(panel).not.toContainText("Not current");
    // The success sentence of B's statement went with the version it was recorded at.
    await expect(formOutcome(b, "record-statement")).toHaveCount(0);
    await expect(b.getByText("Statement recorded.", { exact: true })).toHaveCount(0);
    // The wording's review and the tally agree: no one has stated at this version, and nothing says that every member has.
    await expect(consensusLine(b)).toContainText("3 not stated");
    await expect(wordingChange(b).locator("#wording-review-status")).toHaveText(reviewNeeded(wording, wording - 1));
    await expect(panel).not.toContainText(allStated(wording));

    // The decision area's summary: its empty judgments and key evidence say what they hold, and its next actions lead to the overview.
    await expect(summarySection(b, "Current judgments").getByText(summaryJudgmentsEmpty, { exact: true })).toBeVisible();
    await expect(summarySection(b, "Key evidence").getByText(summaryEvidenceEmpty, { exact: true })).toBeVisible();
    await expect(summaryActionsLink(b)).toHaveAttribute("href", routes.topic(fixture.topic));
    await expect(contextSummary(b).getByText(summaryActionsAbove, { exact: true })).toHaveCount(0);
  } finally {
    await fixture.close();
  }
});

test("after a change the same list leads the overview, the home and the impact area with the re-check first", async ({ browser }, testInfo) => {
  test.setTimeout(300_000);
  const fixture = await open(browser, "list");
  try {
    const wording = await decide(fixture);
    const { b } = fixture.pages;
    const before = await shownTopicVersion(decisionPanel(b));
    fixture.revise();
    const current = before + 1;
    await expectTopicVersion(decisionPanel(b), current, cliLive);

    // What to do now, from the topic's first opening (the overview, its default load): nothing to press, scroll or open.
    const finding = countedActions();
    const overview = await openTopicAttention<AttentionListRead>(b, fixture.topic);
    const keys = overview.items.map(item => item.item_key);
    // B's own re-checks lead (S2): the understanding check and the statement, both at the current version, then A's older Important dissent.
    expectAttentionOrder(overview.items);
    const rechecks = overview.items.filter(item => redoAction.test(item.action));
    expect(rechecks.map(item => item.action).sort()).toEqual([`Check your understanding again at Topic v${current}.`, `State your position again at Topic v${current}.`]);
    expect(keys.slice(0, 2).sort()).toEqual(rechecks.map(item => item.item_key).sort());
    const dissent = overview.items.find((item: AttentionItemRead) => item.reason === dissentReason(wording));
    expect(dissent?.importance).toBe("high");
    expect(keys.indexOf(dissent!.item_key)).toBe(2);
    await expect.poll(() => attentionKeys(b)).toEqual(keys);
    await expectOverviewLeadsWithList(b);
    await expectNextStep(b, keys[0]);
    const firstLink = nextStep(b).getByRole("link").first();
    await expect(nextStep(b)).toBeInViewport();
    await expect(firstLink).toBeInViewport({ ratio: 1 });
    // The count is 0 by construction (nothing is pressed between the opening and the check); what guards the task is the two viewport
    // assertions above. The row says so.
    await reportTask(testInfo, {
      task: "find-next", actions: finding.count, target: 0,
      context: {
        start: "topic opened (overview, default load)", end: "the next step and its link in view",
        measured: "by construction; guarded by the viewport assertion",
      },
      viewport: viewportLabel,
    });
    await reportLayout(testInfo, {
      measure: "overview-next-step-link-bottom", px: (await edgesAtScrollStart(firstLink)).bottom, target: viewport.height, viewport: viewportLabel, context: { items: keys.length },
    });
    // Below the list: the current context, whose next actions point back up to it.
    const listBottom = (await edgesAtScrollStart(itemByKey(b, keys.at(-1)!))).bottom;
    expect((await edgesAtScrollStart(contextSummary(b))).top).toBeGreaterThan(listBottom);
    await expect(summarySection(b, "Next actions").getByText(summaryActionsAbove, { exact: true })).toBeVisible();
    await expect(summaryActionsLink(b)).toHaveCount(0);

    // The home: this topic's items are the same keys in the same order, inside the one order across topics.
    const homeRead = attentionRead<AttentionListRead>(b, null, list => keys.every(key => list.items.some(item => item.item_key === key)));
    await openHome(b);
    const home = (await homeRead).list;
    expectAttentionOrder(home.items);
    expect(home.items.filter(item => item.topic_id === fixture.topic).map(item => item.item_key)).toEqual(keys);
    await expect.poll(async () => (await attentionKeys(b)).filter(key => keys.includes(key!))).toEqual(keys);

    // The impact area: the items that reach it, in the same order — the two re-checks, not the dissent.
    const impactList = attentionRead<AttentionListRead>(b, fixture.topic, () => true);
    await openImpactReview(b, fixture.topic);
    expect((await impactList).list.items.map(item => item.item_key)).toEqual(keys);
    const reaching = overview.items.filter(reachesImpact).map(item => item.item_key);
    expect(reaching).toEqual(keys.slice(0, 2));
    await expect.poll(() => impactActions(b).evaluateAll(items => items.map(item => item.getAttribute("data-item-key")))).toEqual(reaching);
  } finally {
    await fixture.close();
  }
});

test("Agree says what it needs before submit and one link leads to the check", async ({ browser }, testInfo) => {
  test.setTimeout(300_000);
  const fixture = await open(browser, "agree");
  try {
    const wording = await decide(fixture);
    const { a } = fixture.pages;
    const version = await shownTopicVersion(decisionPanel(a));
    const needs = agreeNeedsAlignment(version);
    const posts = countPosts(a, "submit_agreement");
    const reason = `A agrees once the check is aligned ${fixture.unique}`;

    // From the decision area with the statement form closed and A's understanding not aligned at this version, to A's Agree recorded.
    const agreeing = countedActions();
    const statement = await agreeing.act(() => form(decisionPanel(a), "Your statement"));
    const position = statement.getByRole("combobox", { name: "Statement on this decision", exact: true });
    const visibility = statement.getByRole("combobox", { name: "Reason visibility", exact: true });
    const reasonBox = statement.getByLabel("Reason", { exact: true });
    const step = statement.getByRole("link", { name: `Check your understanding at Topic v${version}`, exact: true });
    // Before anything is chosen or sent, the form says what Agree needs and offers the one step to the check.
    await expect(position).toHaveAccessibleDescription(needs);
    await expect(step).toBeVisible();
    await agreeing.act(() => position.selectOption("Agree"));
    await agreeing.act(() => visibility.selectOption("RelatedMembers"));
    await agreeing.act(() => reasonBox.fill(reason));
    // With Agree chosen the reason stands beside the submit button; a press (a probe, not a step of the path) sends nothing and keeps the inputs.
    await expectAgreeBlocked(a, statement, version, posts);
    expect(posts()).toBe(0);

    // One link: the understanding area with the check form open and its first field focused.
    await agreeing.act(() => step.click());
    const check = await expectUnderstandingStep(a, fixture.topic);
    await agreeing.act(() => answerQuestion(check, fixture.question, `A understands the pilot ${fixture.unique}`));
    await agreeing.act(() => fillCheckReason(check, `A checked the pilot ${fixture.unique}`));
    await agreeing.act(() => submitTo(a, check, "Check understanding", "understanding"));
    await expect(latestCheck(a).locator("p").first()).toHaveText(`Aligned at Topic v${version}.`);

    // Back: the same draft, open, no longer blocked; submitted, it records A's Agree with the reason typed before the check.
    await agreeing.act(() => a.goBack());
    await a.waitForURL(url => url.pathname === routes.decision(fixture.topic));
    await readyDecision(a);
    await expect(statementOpener(a)).toHaveAttribute("aria-expanded", "true");
    await expect(position).toHaveValue("Agree");
    await expect(visibility).toHaveValue("RelatedMembers");
    await expect(reasonBox).toHaveValue(reason);
    await expect(position).not.toHaveAccessibleDescription(needs);
    await expect(step).toHaveCount(0);
    await expect(statement.getByRole("button", { name: "Submit statement", exact: true })).not.toHaveAttribute("aria-disabled");
    const sent = a.waitForRequest(request => request.method() === "POST" && request.url().includes("submit_agreement"));
    await agreeing.act(() => submitTo(a, statement, "Submit statement", "agreement"));
    const payload: StatementSent = (await sent).postDataJSON();
    expect(payload.request.action.RecordDecisionStatement).toMatchObject({ position: "Agree", reason, audience: "RelatedMembers" });
    expect(posts()).toBe(1);
    await expect(memberRow(decisionPanel(a), `${MEMBER_A} (you)`)).toContainText(`Agree (v${wording})`);
    await reportTask(testInfo, {
      task: "agree", actions: agreeing.count, target: agreeTarget,
      context: { start: "decision area, statement form closed, understanding not aligned", end: "Agree recorded" }, viewport: viewportLabel,
    });
  } finally {
    await fixture.close();
  }
});

test("a live update keeps the typed reason, also while the statement is being sent", async ({ browser }) => {
  test.setTimeout(300_000);
  const fixture = await open(browser, "live");
  try {
    await decide(fixture, { statements: false });
    const { a } = fixture.pages;
    const area = areaRoot(a, "decision");
    const statement = await form(decisionPanel(a), "Your statement");
    const position = statement.getByRole("combobox", { name: "Statement on this decision", exact: true });
    const visibility = statement.getByRole("combobox", { name: "Reason visibility", exact: true });
    const reasonBox = statement.getByLabel("Reason", { exact: true });
    const typed = `A dissents while others write ${fixture.unique}`;
    await fillStatement(statement, "Dissent", "RelatedMembers", typed);
    const kept = async () => {
      await expect(statementOpener(a)).toHaveAttribute("aria-expanded", "true");
      await expect(position).toHaveValue("Dissent");
      await expect(visibility).toHaveValue("RelatedMembers");
      await expect(reasonBox).toHaveValue(typed);
    };

    // Another member's claim reaches the open decision area through the live update: the area applies a new read and the form keeps its values.
    const first = `An unrelated claim recorded meanwhile ${fixture.unique}`;
    const read = await ownCursor(area);
    fixture.recordClaim(first);
    await expect(contextSummary(a).getByText(`${first} — Uncertainty`, { exact: true })).toBeVisible(cliLive);
    await expect.poll(() => ownCursor(area), cliLive).not.toBe(read);
    await kept();

    // The same while the statement is on its way: its request is held until the area has applied the next live read, then let through.
    const sends = countPosts(a, "submit_agreement");
    const isStatement = (url: string, method: string) => method === "POST" && url.includes("submit_agreement");
    const { promise: held, resolve: release } = Promise.withResolvers<void>();
    const sent = a.waitForRequest(request => isStatement(request.url(), request.method()));
    const answered = a.waitForResponse(response => isStatement(response.url(), response.request().method()));
    await a.route("**/*submit_agreement*", async route => { await held; await route.continue(); });
    try {
      await statement.getByRole("button", { name: "Submit statement", exact: true }).click();
      await sent;
      const during = await ownCursor(area);
      const second = `Another unrelated claim recorded meanwhile ${fixture.unique}`;
      fixture.recordClaim(second);
      await expect(contextSummary(a).getByText(`${second} — Uncertainty`, { exact: true })).toBeVisible(cliLive);
      await expect.poll(() => ownCursor(area), cliLive).not.toBe(during);
      await kept();
    } finally {
      release();
    }
    const response = await answered;
    expect(response.ok(), await response.text()).toBe(true);
    await a.unroute("**/*submit_agreement*");
    expect(sends()).toBe(1);
    const recorded: StatementSent = response.request().postDataJSON();
    expect(recorded.request.action.RecordDecisionStatement).toMatchObject({ position: "Dissent", reason: typed, audience: "RelatedMembers" });
    await expectFormOutcome(a, "record-statement", "Statement recorded.");
    // The recorded statement carries the typed reason, as the decision read says it.
    const agreement = await readAgainReflected<AgreementRead>(a, decisionPanel(a), "read_topic_agreement_reflected");
    expect(agreement.related_members.find(member => member.is_viewer)?.statement).toMatchObject({ position: "Dissent", reason: typed });
  } finally {
    await fixture.close();
  }
});

test("the header and the decision area hold at 390×844, 320×568 and in Korean", async ({ browser }, testInfo) => {
  test.setTimeout(300_000);
  const fixture = await open(browser, "narrow");
  try {
    await decide(fixture);
    const { b } = fixture.pages;
    const before = await shownTopicVersion(decisionPanel(b));
    fixture.revise();
    const current = before + 1;
    await expectTopicVersion(decisionPanel(b), current, cliLive);
    const banner = decisionChangeHeading(current);

    // Narrow windows: the bar wraps without overflowing sideways, every header control and the banner's actions are on the floor, and the
    // decision area keeps its order (the content column scrolls below 720px). The header's height as `header-height-narrow` (report only).
    for (const size of [{ width: 390, height: 844 }, { width: 320, height: 568 }]) {
      await b.setViewportSize(size);
      await expectHeaderBar(b, true);
      await noHorizontalOverflow(contextHeader(b));
      await noHorizontalOverflow(headerBar(b));
      await noHorizontalOverflow(areaRoot(b, "decision"));
      await expectExperienceFloor(contextHeader(b), {
        present: [
          contextHeader(b).getByRole("button", { name: "Read again", exact: true }), privatePanelToggle(b),
          contextHeader(b).getByRole("button", { name: "Official view", exact: true }), contextHeader(b).getByRole("button", { name: "Exploration view", exact: true }),
        ],
      });
      await expectDecisionOrder(b, banner);
      await expectExperienceFloor(decisionBanner(b), { present: [decisionBanner(b).getByRole("link", { name: "Re-check now", exact: true })] });
      // Below 720px the header scrolls with the page: its own measure, against the 1280×900 target (report only).
      await reportHeader(testInfo, b, headerTarget, { area: "decision", panel: "closed", language: "en", target: "the 1280×900 header target" }, "header-height-narrow");
    }

    // Korean at 1280×900, through the navigation's own switch: the same bar without overflow and on the floor; its height (report only).
    await b.setViewportSize(viewport);
    await workspaceNav(b).getByRole("button", { name: "한국어로 보기", exact: true }).click();
    await expect(b.locator("html")).toHaveAttribute("lang", "ko");
    await readyDecision(b);
    await expect(headerBar(b)).toBeVisible();
    await noHorizontalOverflow(contextHeader(b));
    await noHorizontalOverflow(areaRoot(b, "decision"));
    await expectExperienceFloor(contextHeader(b));
    await reportHeader(testInfo, b, headerTarget, { area: "decision", panel: "closed", language: "ko" });
  } finally {
    await fixture.close();
  }
});

type TabKey = "Tab" | "Shift+Tab";

/** Move only by keyboard, sampling each focus stop before taking the next step. */
async function tabTo(page: Page, key: TabKey, target: Locator, measure?: () => Promise<KeyboardFocusReading>): Promise<KeyboardFocusReading> {
  for (let step = 0; step < 60; step++) {
    await page.keyboard.press(key);
    const reading = measure && await measure();
    if (await target.evaluateAll(elements => elements.some(element => element === document.activeElement))) {
      return reading ?? await keyboardFocusReading(page);
    }
  }
  throw new Error(`${key} did not reach ${target} within 60 focus stops`);
}

async function showKoreanDecision(page: Page, topic: string) {
  await page.setViewportSize(viewport);
  await openDecision(page, topic);
  await tabTo(page, "Tab", workspaceNav(page).getByRole("button", { name: "한국어로 보기", exact: true }));
  await page.keyboard.press("Enter");
  await expect(page.locator("html")).toHaveAttribute("lang", "ko");
}

async function changedKeyboardDecision(fixture: Fixture) {
  await decide(fixture);
  const page = fixture.pages.b;
  const current = await shownTopicVersion(decisionPanel(page));
  fixture.revise();
  await expectTopicVersion(decisionPanel(page), current + 1, cliLive);
  return current + 1;
}

function ringProbe(page: Page, memberTable: Locator, size: { width: number; height: number }, key: TabKey) {
  return async () => {
    const reading = await keyboardFocusReading(page);
    const { element, owner, scrollTop } = reading;
    const at = `${key} ${element} (owner ${owner || "none"}, scrollTop ${scrollTop})`;
    expect(reading.rootScrollTop, `${at}: the document did not scroll`).toBe(0);
    expect(reading.focusVisible, at).toBe(true);
    expect(reading.width, at).toBeGreaterThan(0);
    expect(reading.height, at).toBeGreaterThan(0);
    expect(reading.outlineStyle, at).toBe("solid");
    expect(reading.outlineWidth, at).toBe(3);
    expect(reading.outlineOffset, at).toBe(4);
    // The focusable member table can be taller than the viewport. Only that case cannot
    // show its entire outline; its focus styling and every other stop are still checked.
    const oversizedTable = reading.height > size.height
      && await memberTable.evaluateAll(elements => elements.some(node => node === document.activeElement));
    if (!oversizedTable) {
      for (const [edge, pixels] of Object.entries(reading.clipped)) {
        expect(pixels, `${at}: ${edge} outline clipped by ${pixels} CSS px`).toBeLessThanOrEqual(0.1);
      }
    }
    return reading;
  };
}

test("Tab and Shift+Tab keep the focus ring inside the active scrollports", async ({ browser }) => {
  test.setTimeout(300_000);
  const fixture = await open(browser, "narrow");
  try {
    const current = await changedKeyboardDecision(fixture);
    const page = fixture.pages.b;
    for (const [width, height, panel, language] of [
      [320, 568, "closed", "en"], [390, 844, "closed", "en"],
      [719, 900, "closed", "en"], [720, 900, "closed", "en"],
      [1280, 900, "closed", "en"], [1280, 900, "open", "en"],
      [1391, 900, "open", "en"], [1440, 900, "closed", "en"],
      [1200, 800, "open", "en"], [320, 568, "closed", "ko"],
    ] as const) {
      await test.step(`${width}×${height} ${language}, panel ${panel}`, async () => {
        const korean = language === "ko";
        if (korean) await showKoreanDecision(page, fixture.topic);
        const size = { width, height };
        await page.setViewportSize(size);
        const panelBody = decisionPanel(page);
        const table = panelBody.getByRole("region", {
          name: korean ? "관련 구성원과 표명" : "Related members and their statements", exact: true,
        });
        const forward = ringProbe(page, table, size, "Tab");
        const reverse = ringProbe(page, table, size, "Shift+Tab");
        const skip = skipLink(page);
        const enterDecision = async () => {
          await openDecision(page, fixture.topic);
          await expectTopicVersion(panelBody, current);
          await expect(page.locator("html")).toHaveAttribute("lang", language);
        };

        // A fresh visit is essential: Tab, not a locator action, must reveal the skip link.
        await enterDecision();
        await page.keyboard.press("Tab");
        await expect(skip).toBeFocused();
        await expect(skip).toHaveAccessibleName(korean ? "본문으로 건너뛰기" : "Skip to main content");
        await forward();
        await page.keyboard.press("Enter");
        await expect(mainContent(page)).toBeFocused();
        expect(new URL(page.url()).hash).toBe("#main-content");

        await enterDecision();
        await page.keyboard.press("Tab");
        await expect(skip).toBeFocused();
        await forward();

        if (width === 1200) {
          // The 800px-tall desktop nav scrolls before opening the panel folds it.
          const nav = workspaceNav(page);
          const first = nav.getByRole("link", { name: "Home", exact: true });
          const lastLink = nav.getByRole("link", { name: "Client relay", exact: true });
          const end = nav.getByRole("button", { name: "한국어로 보기", exact: true });
          const start = await tabTo(page, "Tab", first, forward);
          await tabTo(page, "Tab", lastLink, forward);
          const bottom = await tabTo(page, "Tab", end, forward);
          await tabTo(page, "Shift+Tab", lastLink, reverse);
          const top = await tabTo(page, "Shift+Tab", first, reverse);
          for (const reading of [start, bottom, top]) expect(reading.owner).toBe(".workspace-nav");
          expect(bottom.scrollTop).toBeGreaterThan(start.scrollTop);
          expect(top.scrollTop).toBeLessThan(bottom.scrollTop);
        }

        const privateRegion = privatePanel(page);
        if (panel === "open") {
          const toggle = privatePanelToggle(page);
          await tabTo(page, "Tab", toggle, forward);
          await page.keyboard.press("Enter");
          await expect(toggle).toHaveAttribute("aria-expanded", "true");
          // Wait for the product's opening focus move, then rewind with the keyboard
          // so the forward body traversal happens with the panel already open.
          await expect(privateRegion.getByRole("heading", { name: "Private AI facilitation", exact: true })).toBeFocused();
          await tabTo(page, "Shift+Tab", skip, reverse);
        } else {
          await expect(privateRegion).toBeHidden();
        }

        const header = contextHeader(page).getByRole("button", { name: korean ? "다시 읽기" : "Read again", exact: true });
        const early = panelBody.getByRole("link", { name: korean ? "지금 다시 확인하기" : "Re-check now", exact: true });
        const late = korean
          ? page.getByRole("link", { name: "개요에서 지금 할 일 보기", exact: true })
          : summaryActionsLink(page);
        const evidence = summaryOf(reliedEvidence(page));
        await tabTo(page, "Tab", header, forward);
        const firstBody = await tabTo(page, "Tab", early, forward);
        await tabTo(page, "Tab", table, forward);
        await tabTo(page, "Tab", late, forward);
        const lastBody = await tabTo(page, "Tab", evidence, forward);

        if (panel === "open") {
          const close = privateRegion.getByRole("button", { name: "Close private questions", exact: true });
          const tools = disclosureSummary(privateRegion, "More private tools");
          const firstPrivate = await tabTo(page, "Tab", close, forward);
          const ask = await tabTo(page, "Tab", askButton(page), forward);
          // At 12.33 the panel's cap is the window height (800 at 1200x800), so its content may fit and the panel need not scroll inside itself.
          // Before the forward Tab to the last private stop, record whether that stop lies outside the panel's box or the window: if it does,
          // the Tab must move a scroller (the panel's own scroll when it has a range, else the frame's); either way, at that stop it is inside both.
          const fitting = async () => privateRegion.evaluate((element, stop) => {
            const panelRect = element.getBoundingClientRect();
            const rect = stop.getBoundingClientRect();
            const frame = document.querySelector(".app-frame")!;
            return {
              outside: rect.top < panelRect.top - 0.5 || rect.bottom > panelRect.bottom + 0.5 || rect.top < 0 || rect.bottom > window.innerHeight + 0.5,
              range: element.scrollHeight - element.clientHeight,
              panelTop: element.scrollTop,
              frameTop: frame.scrollTop,
            };
          }, await tools.elementHandle());
          const before = width === 1200 ? await fitting() : null;
          const lastPrivate = await tabTo(page, "Tab", tools, forward);
          if (before) {
            const after = await fitting();
            if (before.outside) {
              if (before.range > 1) expect(after.panelTop, "forward Tab scrolls the panel to its last stop").toBeGreaterThan(before.panelTop);
              else expect(after.frameTop, "forward Tab scrolls the page to the panel's last stop").toBeGreaterThan(before.frameTop);
            }
            expect(after.outside, "the last private stop is inside the panel's box and the window while focused").toBe(false);
          }
          const backToAsk = await tabTo(page, "Shift+Tab", askButton(page), reverse);
          const backToClose = await tabTo(page, "Shift+Tab", close, reverse);
          for (const reading of [firstPrivate, ask, lastPrivate, backToAsk, backToClose]) {
            expect(reading.owner).toBe(".private-facilitator");
          }
        }

        const backToBody = await tabTo(page, "Shift+Tab", panel === "open" ? evidence : late, reverse);
        const backToFirst = await tabTo(page, "Shift+Tab", early, reverse);
        await tabTo(page, "Shift+Tab", header, reverse);
        await tabTo(page, "Shift+Tab", skip, reverse);
        // Below 1392px the page scrolls as one (12.33): the frame when the navigation is folded (below 720px, or the panel open), the content column
        // when the navigation column stays fixed (720-1391px, panel closed); from 1392px the screen scrolls under the fixed header.
        const owner = width >= 1392 ? ".screen" : width < 720 || panel === "open" ? ".app-frame" : ".app-content";
        for (const reading of [firstBody, lastBody, backToBody, backToFirst]) expect(reading.owner).toBe(owner);
        expect(lastBody.scrollTop, "forward Tab scrolls the body").toBeGreaterThan(firstBody.scrollTop);
        expect(backToFirst.scrollTop, "reverse Tab scrolls the body back").toBeLessThan(backToBody.scrollTop);
      });
    }
  } finally {
    await fixture.close();
  }
});

test("the long compact decision scrolls within the app and announces explicit work mode changes", async ({ browser }) => {
  test.setTimeout(300_000);
  // The 12.25 seeded decision path, with a wrapping title so the header itself
  // (not just its bottom coordinate) exceeds the short English viewport.
  const fixture = await open(browser, "narrow", "Overview and decision for the cross-team pilot, its launch conditions, and the commitments each team can make before the review");
  try {
    const current = await changedKeyboardDecision(fixture);
    const page = fixture.pages.b;
    const size = { width: 320, height: 568 };
    for (const language of ["en", "ko"] as const) {
      await test.step(`${size.width}×${size.height} ${language}`, async () => {
        const korean = language === "ko";
        if (korean) await showKoreanDecision(page, fixture.topic);
        await page.setViewportSize(size);
        await openDecision(page, fixture.topic);
        await expectTopicVersion(decisionPanel(page), current);
        await expect(page.locator("html")).toHaveAttribute("lang", language);
        const readScroll = async () => {
          const reading = await documentScrollReading(page);
          expect(reading.vertical, "document vertical scroll range").toBe(0);
          expect(reading.horizontal, "document horizontal scroll range").toBe(0);
          expect(reading.rootTop, "document scrollTop").toBe(0);
          expect(reading.frameRange, "app frame can scroll vertically").toBeGreaterThan(0);
          return reading;
        };
        const initial = await documentScrollReading(page);
        if (!korean) expect(initial.headerHeight, "English header exceeds the viewport").toBeGreaterThan(size.height);
        await readScroll();

        const announce = workModeAnnounce(page);
        const assertStatus = async (text: string) => {
          await expect(workMode(page).getByRole("status", { includeHidden: true })).toHaveCount(1);
          // An accessible role query rejects hidden or aria-hidden status regions.
          await expect(announce.and(workMode(page).getByRole("status"))).toHaveText(text);
          await expect(announce).toBeVisible();
        };
        const toggle = workModeSwitch(page);
        const toSimple = korean ? "간단보기로 전환" : "Switch to simple view";
        const toFull = korean ? "전체작업으로 전환" : "Switch to full work";
        const simple = korean ? "작업 모드: 간단보기 · 읽기 전용" : workModeSimple;
        await expect(toggle).toHaveAccessibleName(toSimple);
        await assertStatus("");
        await tabTo(page, "Tab", toggle);
        await page.keyboard.press("Enter");
        await expect(toggle).toHaveAccessibleName(toFull);
        await assertStatus(simple);
        // The mode switch returns focus to itself after two animation frames. The
        // announcement renders first; don't start traversing while that move is pending.
        await toggle.evaluate(() => {
          const { promise, resolve } = Promise.withResolvers<void>();
          requestAnimationFrame(() => requestAnimationFrame(() => resolve()));
          return promise;
        });
        await expect(toggle).toBeFocused();
        await expect(toggle).toBeInViewport();
        await readScroll();

        const end = summaryOf(reliedEvidence(page));
        const atEnd = await tabTo(page, "Tab", end);
        await expect(end).toBeInViewport();
        await expect(end).toBeFocused();
        expect(atEnd.owner).toBe(".app-frame");
        expect(atEnd.scrollTop, "the end action requires body scrolling").toBeGreaterThan(0);
        await readScroll();
        await assertStatus(simple);

        await page.keyboard.press("End");
        const { frameRange } = await readScroll();
        await expect.poll(async () => {
          const { scrollTop, rootScrollTop } = await keyboardFocusReading(page);
          return { scrollTop, rootScrollTop };
        }, { message: "the keyboard reaches the full app-frame range without moving the document" })
          .toEqual({ scrollTop: frameRange, rootScrollTop: 0 });
        const back = await tabTo(page, "Shift+Tab", toggle);
        await expect(toggle).toBeInViewport();
        expect(back.owner).toBe(".app-frame");
        expect(back.scrollTop, "reverse traversal scrolls back to the toggle").toBeLessThan(atEnd.scrollTop);
        await readScroll();
        await assertStatus(simple);

        // The next explicit change re-renders the controls without adding a status region.
        await page.keyboard.press("Enter");
        await expect(toggle).toHaveAccessibleName(toSimple);
        await assertStatus(korean ? "작업 모드: 전체작업" : workModeFull);
        await readScroll();
      });
    }
  } finally {
    await fixture.close();
  }
});
