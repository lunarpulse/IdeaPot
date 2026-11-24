import { mkdtempSync, rmSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { randomUUID } from "node:crypto";
import { expect, test } from "@playwright/test";
import type { Locator, Page } from "@playwright/test";
import {
  agreeOnWording, areaRoot, areaStatus, attention, attentionKeys, commit, contextHeader, contextSummary, decisionPanel, expectExperienceFloor, expectNextStep,
  expectPrimaryAction, form, formOpener, freshness, goToArea, isOpen, itemByKey, noLeaks, officialContent, openDecision, openEvidence, openOfficialView, openTopic, openTopicAttention,
  summaryActionsAbove, summaryEvidenceEmpty, summaryJudgmentsEmpty, summarySection,
  openUnderstanding, primaryActionOf, readAgainButton, ready, relaySummary, reliedEvidence, reloadWorkbench, reportDefaultViewBudget, routes, seedPremiseClaims, seedTopic, setupDecisionTopic,
  openPrivatePanel, privatePanelToggle, questionInput, sharingPreview, signIn, summaryOf, topicFrameParts, topicLine, understanding, workbench, workbenchRoot, workspaceNav, limit,
  notCurrent, recordAnchor,
} from "./support";
import type { PremiseClaims } from "./support";

const ownerPassword = process.env.TRACER_OWNER_PASSWORD;
const memberPassword = process.env.TRACER_OBSERVER_PASSWORD;
if (!process.env.IDEAPOT_CLI || !ownerPassword || !memberPassword) throw new Error("Set IDEAPOT_CLI, TRACER_OWNER_PASSWORD and TRACER_OBSERVER_PASSWORD");

// Exact catalog sentence (crates/web/src/i18n/en.rs).
const upToDate = "Up to date";

/** Records a claim of `topic` as `tracer_owner` through the trusted CLI and returns its id. */
function recordClaim(directory: string, topic: string, body: string, state: string, condition: string | null = null, evidence: { material_id: string; version: number }[] = []): string {
  return workbench(directory, topic, "tracer_owner", { RecordClaim: { body, form: "Claim", state, evidence, condition, scope: null, review_result: null } }).target_id;
}

function relate(directory: string, topic: string, from: string, to: string, kind: "Depends on" | "Disputes") {
  workbench(directory, topic, "tracer_owner", { RelateClaim: { claim_id: from, related_claim_id: to, kind } });
}

/** The vertical positions of `parts`, top to bottom as rendered. */
async function tops(parts: Locator[]): Promise<number[]> {
  const found: number[] = [];
  for (const part of parts) found.push((await part.boundingBox())!.y);
  return found;
}

function expectTopToBottom(order: number[]) {
  for (let index = 1; index < order.length; index++) expect(order[index], `part ${index} below part ${index - 1}`).toBeGreaterThan(order[index - 1]);
}

test("the overview leads with the next step and the current context", async ({ browser }, testInfo) => {
  test.setTimeout(120_000);
  const directory = mkdtempSync(join(tmpdir(), "ideapot-topic-overview-"));
  const context = await browser.newContext({ viewport: { width: 1440, height: 900 } });
  try {
    const unique = randomUUID();
    const topic = seedTopic(directory, `topic-overview-${unique}`, { owner: "tracer_owner", title: `Overview ${unique}`, purpose: `Lead with the next step ${unique}`, members: ["tracer_observer"], related: [] });
    const capacity = recordClaim(directory, topic, `Capacity holds ${unique}`, "Conditional assumption", `Measure the load ${unique}`);
    const demand = recordClaim(directory, topic, `Demand doubles ${unique}`, "If premise");
    const costs = recordClaim(directory, topic, `Costs are unknown ${unique}`, "Uncertainty");
    // Two disputes: two items that need the member's attention.
    relate(directory, topic, costs, capacity, "Disputes");
    relate(directory, topic, costs, demand, "Disputes");

    const page = await context.newPage();
    await signIn(page, "tracer_observer", memberPassword);
    const list = await openTopicAttention<{ items: { item_key: string }[] }>(page, topic);
    expect(list.items).toHaveLength(2);
    const [first, second] = list.items.map(item => item.item_key);
    await expect(page.getByRole("main", { name: "Overview", exact: true })).toBeVisible();

    // One list leads the overview (12.25 S3): it holds both items in the server's order, each once, and its first item is the next step.
    await expectNextStep(page, first);
    await expect.poll(() => attentionKeys(page)).toEqual([first, second]);
    for (const key of [first, second]) await expect(itemByKey(page, key)).toHaveCount(1);

    // Order: what needs attention (the next step first), the current context, areas; the client relay is the areas' last line, not a section of its own.
    const core = [attention(page), contextSummary(page), areaStatus(page)];
    expectTopToBottom(await tops(core));
    // The summary's next actions are the server's review of the conditional assumption and no fixed action; the empty judgments and key
    // evidence say what those sections hold instead of `None yet`.
    await expect(summarySection(page, "Next actions").locator("p")).toHaveText([`Review conditional assumption: Capacity holds ${unique}`]);
    for (const [heading, sentence] of [["Current judgments", summaryJudgmentsEmpty], ["Key evidence", summaryEvidenceEmpty]]) {
      await expect(summarySection(page, heading).getByText(sentence, { exact: true })).toBeVisible();
      await expect(summarySection(page, heading).getByText("None yet", { exact: true })).toHaveCount(0);
    }
    for (const gone of ["Register evidence", "Record a claim", "Ask AI privately", summaryActionsAbove]) await expect(contextSummary(page).getByText(gone, { exact: true })).toHaveCount(0);
    await expect(relaySummary(page)).toBeVisible();
    await expect(contextSummary(page).getByRole("heading", { level: 2, name: "Current context", exact: true })).toBeVisible();
    await expect(areaStatus(page).getByRole("heading", { level: 2, name: "Areas", exact: true })).toBeVisible();
    await expect(areaStatus(page)).toContainText("0 materials · 3 claims");
    for (const [name, path] of [
      ["Open Evidence and claims", routes.evidence(topic)], ["Open Understanding and stance", routes.understanding(topic)], ["Open Decision", routes.decision(topic)],
      ["Open Client relay", routes.clientRelay(topic)],
    ]) {
      await expect(areaStatus(page).getByRole("link", { name, exact: true })).toHaveAttribute("href", path);
    }
    // No input or form in the core; positive control: the frame's private AI panel beside it (closed, so hidden and outside this floor) has one.
    for (const part of core) await expect(part.locator("input, textarea, select, form")).toHaveCount(0);
    await expect(topicFrameParts(page).locator("input, textarea, select")).not.toHaveCount(0);
    await expect(privatePanelToggle(page)).toHaveAttribute("aria-expanded", "false");

    const nextLink = itemByKey(page, first).getByRole("link", { name: "Open the disputing claim", exact: true });
    const openEvidenceLink = areaStatus(page).getByRole("link", { name: "Open Evidence and claims", exact: true });
    await expectPrimaryAction(nextLink);
    // The attention item, the list and the client relay line are inside this screen's floor with their Mark as read and the line's way in; the frame's closed panel is hidden, so nothing of it is measured.
    const openRelayLink = relaySummary(page).getByRole("link", { name: "Open Client relay", exact: true });
    await expectExperienceFloor(page.locator("main"), { present: [nextLink, openEvidenceLink, openRelayLink, itemByKey(page, first).getByRole("button", { name: "Mark as read", exact: true })] });
    await reportDefaultViewBudget(page, testInfo, "topic-overview", primaryActionOf(page, "topic-overview"));

    // An attention link followed from the Official overview lands on a claim the reader can see: the link chooses the exploration view, which stays until the reader picks Official again.
    await openOfficialView(page);
    const viewHeader = contextHeader(page);
    await expect(viewHeader.getByRole("button", { name: "Official view", exact: true })).toHaveAttribute("aria-pressed", "true");
    await expect(nextLink).toBeVisible();
    await nextLink.click();
    await expect(page).toHaveURL(/\/evidence#claim-[0-9a-f]{12}$/);
    const claimId = new URL(page.url()).hash.slice(1);
    await expect(page.locator(`[id="${claimId}"]`)).toBeVisible();
    await expect(viewHeader.getByRole("button", { name: "Exploration view", exact: true })).toHaveAttribute("aria-pressed", "true");
    await expect(viewHeader.getByRole("button", { name: "Official view", exact: true })).toHaveAttribute("aria-pressed", "false");

    // Guidance, not an order: the navigation still reaches every area without following the next step.
    await goToArea(page, "decision");
    await expect(workspaceNav(page).getByRole("link", { name: "Decision", exact: true })).toHaveAttribute("aria-current", "page");
    await expect(page.getByRole("main", { name: "Decision", exact: true })).toBeVisible();
  } finally {
    await context.close();
    rmSync(directory, { recursive: true, force: true });
  }
});

test("summaries keep disagreements, conditions, uncertainty and access limits with their paths", async ({ browser }) => {
  test.setTimeout(180_000);
  const directory = mkdtempSync(join(tmpdir(), "ideapot-topic-e2-"));
  const memberContext = await browser.newContext();
  const ownerContext = await browser.newContext();
  try {
    const unique = randomUUID();
    const secretTitle = `Owner-only capacity log ${unique}`;
    const topic = seedTopic(directory, `topic-e2-${unique}`, { owner: "tracer_owner", title: `Summary ${unique}`, purpose: `Keep every disagreement ${unique}`, members: ["tracer_observer"], related: [] });
    const material = workbench(directory, topic, "tracer_owner", {
      RegisterMaterial: { filename: "capacity.md", title: secretTitle, body: `# ${secretTitle}`, audience: "Only me", original_location: null, source_revision: null, authored_at_micros: null },
    }).target_id;
    const text = {
      judgment: `Run the pilot ${unique}`, judgmentCondition: `Confirm the pilot owner ${unique}`,
      assumption: `Capacity holds ${unique}`, assumptionCondition: `Measure the peak load ${unique}`,
      premise: `Demand doubles ${unique}`, uncertainty: `Costs are unknown ${unique}`,
    };
    const ids = {
      assumption: recordClaim(directory, topic, text.assumption, "Conditional assumption", text.assumptionCondition, [{ material_id: material, version: 1 }]),
      premise: recordClaim(directory, topic, text.premise, "If premise"),
      uncertainty: recordClaim(directory, topic, text.uncertainty, "Uncertainty"),
      judgment: recordClaim(directory, topic, text.judgment, "Conditional assumption", text.judgmentCondition),
    };
    relate(directory, topic, ids.judgment, ids.assumption, "Depends on");
    relate(directory, topic, ids.judgment, ids.premise, "Depends on");
    relate(directory, topic, ids.uncertainty, ids.premise, "Disputes");

    const member = await memberContext.newPage();
    await signIn(member, "tracer_observer", memberPassword);
    const toEvidence = (claim: string) => `${routes.evidence(topic)}#${recordAnchor("claim", claim)}`;
    const inPlace = (claim: string) => `#${recordAnchor("claim", claim)}`;
    const areas: [string, (page: Page, topic: string) => Promise<void>, (claim: string) => string][] = [
      ["Overview", openTopic, toEvidence],
      ["Evidence and claims", openEvidence, inPlace],
      ["Understanding and stance", openUnderstanding, inPlace],
      ["Decision", openDecision, inPlace],
    ];
    for (const [name, open, href] of areas) {
      await open(member, topic);
      await expect(member.getByRole("main", { name, exact: true })).toBeVisible();
      const summary = contextSummary(member);
      // Every server section and item, unfiltered: judgments with their unverified and if premises, conditions, uncertainty, the unresolved dispute, the access limit.
      const judgment = summary.getByText(`${text.judgment} — Conditional assumption; condition: ${text.judgmentCondition}`);
      await expect(judgment).toContainText(`depends on an unverified conditional assumption: ${text.assumption} [Conditional assumption]; condition: ${text.assumptionCondition}`);
      await expect(judgment).toContainText(`depends on an if-premise (not adopted as true): ${text.premise} [If premise]`);
      for (const item of [
        `${text.assumption} — Conditional assumption (unverified); condition: ${text.assumptionCondition}`,
        `${text.premise} — If premise (not adopted as true); condition: none recorded`,
        `${text.uncertainty} — Uncertainty`,
        `${text.uncertainty} disputes ${text.premise} — unresolved`,
        limit,
      ]) await expect(summary.getByText(item, { exact: true })).toBeVisible();
      for (const claim of ["judgment", "assumption", "premise", "uncertainty"] as const) {
        await expect(summary.getByRole("link", { name: `View claim: ${text[claim]}`, exact: true }).first()).toHaveAttribute("href", href(ids[claim]));
      }
      if (name === "Understanding and stance" || name === "Decision") {
        // The relied-on evidence starts closed, and its summary line keeps the access limit. With no decision wording, the decision area
        // offers every claim of the topic as the evidence on this topic.
        expect(await isOpen(reliedEvidence(member))).toBe(false);
        await expect(summaryOf(reliedEvidence(member))).toContainText(name === "Decision" ? "Evidence on this topic (4)" : "Evidence and claims this relies on (4)");
        await expect(summaryOf(reliedEvidence(member))).toContainText(limit);
      }
      await noLeaks(member, [secretTitle]);
    }

    // The overview's claim link leads to that claim on the evidence and claims area.
    await openTopic(member, topic);
    await contextSummary(member).getByRole("link", { name: `View claim: ${text.assumption}`, exact: true }).first().click();
    await expect(member).toHaveURL(new URL(toEvidence(ids.assumption), member.url()).toString());
    await ready(member);
    const record = member.locator(`#${recordAnchor("claim", ids.assumption)}`);
    await expect(record).toBeInViewport();
    // With the review history closed, the state, condition, valid scope and access limit stay visible.
    expect(await isOpen(member.locator(`#${recordAnchor("claim-history", ids.assumption)}`))).toBe(false);
    for (const line of ["Conditional assumption · Claim · Contributor: tracer_owner", `Condition: ${text.assumptionCondition}`, "Valid scope: Unknown", limit]) {
      // The record's own rows; the folded review history repeats the condition line, so it is not searched.
      await expect(record.locator(":scope > p").getByText(line, { exact: true })).toBeVisible();
    }
    await noLeaks(member, [secretTitle]);

    // Positive control: the material's owner sees its title where the member sees only the count.
    const owner = await ownerContext.newPage();
    await signIn(owner, "tracer_owner", ownerPassword);
    await openEvidence(owner, topic);
    // The record's own citation link; the owner's evidence form inside the record names the same material in a label and an option.
    await expect(owner.locator(`#${recordAnchor("claim", ids.assumption)}`).locator("a.claim-record__row").filter({ hasText: `${secretTitle} v1` })).toBeVisible();
    await expect(owner.locator(`#${recordAnchor("claim", ids.assumption)}`).getByText(limit, { exact: true })).toHaveCount(0);
  } finally {
    await memberContext.close();
    await ownerContext.close();
    rmSync(directory, { recursive: true, force: true });
  }
});

test("a claim is recorded from the form next to the claim list", async ({ browser }, testInfo) => {
  test.setTimeout(120_000);
  const directory = mkdtempSync(join(tmpdir(), "ideapot-topic-record-"));
  const context = await browser.newContext();
  try {
    const unique = randomUUID();
    const topic = seedTopic(directory, `topic-record-${unique}`, { owner: "tracer_owner", title: `Record ${unique}`, purpose: `Record claims in place ${unique}`, members: [], related: [] });
    const page = await context.newPage();
    await signIn(page, "tracer_owner", ownerPassword);
    await openEvidence(page, topic);
    await expect(page.getByRole("main", { name: "Evidence and claims", exact: true })).toBeVisible();
    const toggle = page.getByRole("button", { name: "Record a claim", exact: true });
    await expect(toggle).toHaveAttribute("aria-expanded", "false");
    await expect(page.getByRole("form", { name: "Record claim", exact: true })).toBeHidden();
    // The toggle controls the container that holds the form, by id.
    const controls = await toggle.getAttribute("aria-controls");
    expect(controls).toBeTruthy();
    const container = page.locator(`[id="${controls}"]`);
    await expect(container).toHaveCount(1);
    await expect(container.getByRole("form", { name: "Record claim", exact: true, includeHidden: true })).toHaveCount(1);
    await expect(container).toBeHidden();
    // Nothing is open by default: no input in the area.
    await expect(workbenchRoot(page).getByRole("textbox")).toHaveCount(0);

    // Opening moves focus to the first input (checked by `form`); closing returns it to the toggle and keeps the draft.
    const body = `Pilot teams meet weekly ${unique}`;
    const record = await form(page, "Record claim");
    await expect(toggle).toHaveAttribute("aria-expanded", "true");
    await expect(container).toBeVisible();
    await record.getByRole("textbox", { name: "Claim body", exact: true }).fill(body);
    await page.locator("#record-claim-close").click();
    await expect(toggle).toBeFocused();
    await expect(toggle).toHaveAttribute("aria-expanded", "false");
    await expect(record).toBeHidden();
    const reopened = await form(page, "Record claim");
    await expect(reopened.getByRole("textbox", { name: "Claim body", exact: true })).toHaveValue(body);

    await reopened.getByLabel("Contribution form").selectOption({ label: "Claim" });
    await reopened.getByLabel("Verification state").selectOption({ label: "Uncertainty" });
    const claim = (await commit(page, reopened, "Record claim")).target_id;
    await expect(page.locator(`#${recordAnchor("claim", claim)}`).getByRole("heading", { name: body, exact: true })).toBeVisible();

    // The commit already closed the form (`commit` checks that and the new claim's focus).
    await expect(toggle).toHaveAttribute("aria-expanded", "false");
    await expectExperienceFloor(workbenchRoot(page), { present: [toggle] });
    await reportDefaultViewBudget(page, testInfo, "topic-evidence", primaryActionOf(page, "topic-evidence"));
  } finally {
    await context.close();
    rmSync(directory, { recursive: true, force: true });
  }
});

test("the header keeps the content view and freshness across areas", async ({ browser }) => {
  test.setTimeout(120_000);
  const directory = mkdtempSync(join(tmpdir(), "ideapot-topic-header-"));
  const context = await browser.newContext();
  try {
    const unique = randomUUID();
    const purpose = `Keep the view across areas ${unique}`;
    const topic = seedTopic(directory, `topic-header-${unique}`, { owner: "tracer_owner", title: `Header ${unique}`, purpose, members: [], related: [] });
    recordClaim(directory, topic, `Weekly reviews help ${unique}`, "Uncertainty");
    const materialTitle = `Header evidence ${unique}`;
    const material = workbench(directory, topic, "tracer_owner", { RegisterMaterial: { filename: "header-evidence.md", title: materialTitle, body: "Evidence the owner may share", audience: "Only me", original_location: "https://example.test/header-evidence", source_revision: null, authored_at_micros: null } }).target_id;
    const page = await context.newPage();
    await signIn(page, "tracer_owner", ownerPassword);
    await openTopic(page, topic);
    const header = contextHeader(page);
    await expect(header.getByText(`Purpose: ${purpose}`, { exact: true })).toBeVisible();
    await expect(topicLine(page)).toHaveText(/^Purpose v1 · Topic v\d+$/);
    await expect(freshness(page)).toHaveText(upToDate);

    // What the frame owns survives every move between the four areas and a failed read: a private AI draft and a sharing selection.
    const draft = `Private draft kept across areas ${unique}`;
    const preview = sharingPreview(page);
    const frameStateIntact = async () => {
      await expect(privatePanelToggle(page)).toHaveAttribute("aria-expanded", "true");
      await expect(questionInput(page)).toHaveValue(draft);
      await expect(preview).toBeVisible();
      // The selection itself, not only the preview shell: the registered material is the selected content.
      await expect(preview.getByRole("heading", { name: "Selected content", exact: true })).toBeVisible();
      await expect(preview).toContainText(materialTitle);
    };
    await goToArea(page, "evidence");
    await openPrivatePanel(page);
    await questionInput(page).fill(draft);
    await expect(preview).toHaveCount(0);
    await page.locator(`#${recordAnchor("share-material", material)}`).click();
    await frameStateIntact();
    for (const area of ["overview", "understanding", "decision", "evidence"] as const) {
      await goToArea(page, area);
      await frameStateIntact();
    }
    await goToArea(page, "overview");

    // The content view is the header's and stays through area moves.
    const official = header.getByRole("button", { name: "Official view", exact: true });
    await openOfficialView(page);
    await goToArea(page, "evidence");
    await frameStateIntact();
    await expect(official).toHaveAttribute("aria-pressed", "true");
    await expect(officialContent(page)).toBeVisible();
    // The exploration content is hidden, not unmounted.
    await expect(contextSummary(page)).toHaveCount(1);
    await expect(contextSummary(page)).toBeHidden();
    await goToArea(page, "decision");
    await expect(official).toHaveAttribute("aria-pressed", "true");
    await expect(officialContent(page)).toBeVisible();
    await frameStateIntact();
    // The exploration content is hidden in the official view, not unmounted: the decision panel's premise links name claims in it.
    await expect(reliedEvidence(page)).toHaveCount(1);
    await expect(reliedEvidence(page)).toBeHidden();
    await expect(decisionPanel(page)).toBeVisible();

    // One failed workbench read: the header says so and the view stays; reading again brings it back up to date.
    await page.route(url => url.pathname.includes("read_topic_workbench"), route => route.abort("failed"), { times: 1 });
    await readAgainButton(page).click();
    await expect(freshness(page)).toHaveText(notCurrent);
    await expect(officialContent(page)).toBeVisible();
    await expect(decisionPanel(page)).toBeVisible();
    await expect(topicLine(page)).toBeVisible();
    await frameStateIntact();
    await reloadWorkbench(page);
    await expect(freshness(page)).toHaveText(upToDate);
    await frameStateIntact();
    await expectExperienceFloor(header, { present: [readAgainButton(page), official] });

    // Positive control for the hidden relied-on evidence: the exploration view of the decision area shows it.
    await header.getByRole("button", { name: "Exploration view", exact: true }).click();
    await expect(header.getByRole("button", { name: "Exploration view", exact: true })).toHaveAttribute("aria-pressed", "true");
    await expect(reliedEvidence(page)).toHaveCount(1);
  } finally {
    await context.close();
    rmSync(directory, { recursive: true, force: true });
  }
});

test("understanding and decision show the evidence they rely on without leaving", async ({ browser }, testInfo) => {
  test.setTimeout(300_000);
  let claims: PremiseClaims | undefined;
  const fixture = await setupDecisionTopic(browser, "topic-screen", (directory, topic, unique) => {
    claims = seedPremiseClaims(directory, topic, unique);
  });
  try {
    const [owner, observer] = fixture.pages;
    const { topic, unique } = fixture;
    await agreeOnWording(fixture, "Agree", { premise: { state: "Conditional assumption", claim: claims!.text.p } });

    // Understanding and stance: the summary, the closed relied-on evidence, then the panel as it is.
    await openUnderstanding(owner, topic);
    await expect(owner.getByRole("main", { name: "Understanding and stance", exact: true })).toBeVisible();
    expectTopToBottom(await tops([contextSummary(owner), reliedEvidence(owner), understanding(owner)]));
    expect(await isOpen(reliedEvidence(owner))).toBe(false);
    await expect(summaryOf(reliedEvidence(owner))).toContainText("Evidence and claims this relies on (3)");
    await expectExperienceFloor(areaRoot(owner, "understanding"), { present: [summaryOf(reliedEvidence(owner))] });
    await reportDefaultViewBudget(owner, testInfo, "topic-understanding", primaryActionOf(owner, "topic-understanding"));
    // Opening and closing the evidence leaves the panel's draft and the address alone.
    const draft = `Which teams join first ${unique}?`;
    const add = await form(understanding(owner), "Add key question");
    await add.getByLabel("Key question", { exact: true }).fill(draft);
    await summaryOf(reliedEvidence(owner)).click();
    await expect.poll(() => isOpen(reliedEvidence(owner))).toBe(true);
    await expect(reliedEvidence(owner).locator(`#${recordAnchor("claim", claims!.p)}`)).toBeVisible();
    await summaryOf(reliedEvidence(owner)).click();
    await expect.poll(() => isOpen(reliedEvidence(owner))).toBe(false);
    await expect(add.getByLabel("Key question", { exact: true })).toHaveValue(draft);
    expect(new URL(owner.url()).pathname).toBe(routes.understanding(topic));

    // Decision: the panel leads (12.25 S4), then the summary and the closed relied-on evidence; the panel's "Open premise" opens the evidence in
    // place and shows that claim.
    await openDecision(owner, topic);
    await expect(owner.getByRole("main", { name: "Decision", exact: true })).toBeVisible();
    expectTopToBottom(await tops([decisionPanel(owner), contextSummary(owner), reliedEvidence(owner)]));
    expect(await isOpen(reliedEvidence(owner))).toBe(false);
    // The decision's own premise comes first in the evidence it relies on.
    await expect(summaryOf(reliedEvidence(owner))).toContainText("Evidence this decision relies on (1 premises)");
    await expectExperienceFloor(areaRoot(owner, "decision"), { present: [summaryOf(reliedEvidence(owner))] });
    await reportDefaultViewBudget(owner, testInfo, "topic-decision", primaryActionOf(owner, "topic-decision"));
    await decisionPanel(owner).getByRole("link", { name: "Open premise", exact: true }).click();
    await expect.poll(() => isOpen(reliedEvidence(owner))).toBe(true);
    const premise = reliedEvidence(owner).locator(`#${recordAnchor("claim", claims!.p)}`);
    await expect(premise).toBeVisible();
    await expect(premise).toBeInViewport();
    expect(new URL(owner.url()).pathname).toBe(routes.decision(topic));
    expect(new URL(owner.url()).hash).toBe(`#${recordAnchor("claim", claims!.p)}`);

    // The three area addresses refuse exactly as the overview does: someone else's topic, a random id, a malformed id.
    const privateTitle = `Observer-only topic ${unique}`;
    const privateTopic = seedTopic(fixture.directory, `topic-screen-private-${unique}`, { owner: "tracer_observer", title: privateTitle, purpose: "Visible to its owner only", members: [], related: [] });
    // Positive control: its owner sees the title.
    await openTopic(observer, privateTopic);
    await expect(contextHeader(observer).getByRole("heading", { level: 1, name: privateTitle, exact: true })).toBeVisible();
    for (const target of [privateTopic, randomUUID(), "not-a-topic"]) {
      const overview = await refused(owner, () => openTopic(owner, target, null));
      for (const open of [openEvidence, openUnderstanding, openDecision]) {
        await refused(owner, () => open(owner, target, null));
        await expect.poll(() => owner.locator("body").innerText()).toBe(overview.text);
        await expect.poll(() => owner.locator("body").ariaSnapshot()).toBe(overview.tree);
        await expect(owner).toHaveTitle("IdeaPot");
        await noLeaks(owner, [privateTitle, privateTopic]);
      }
    }
  } finally {
    await fixture.close();
  }
});

/** Runs `visit` and waits for the coded topic refusal; returns the page's text and accessibility tree. */
async function refused(page: Page, visit: () => Promise<void>): Promise<{ text: string; tree: string }> {
  await visit();
  await expect(page.getByRole("heading", { level: 1, name: "Topic unavailable", exact: true })).toBeVisible();
  await expect(page).toHaveTitle("IdeaPot");
  return { text: await page.locator("body").innerText(), tree: await page.locator("body").ariaSnapshot() };
}
