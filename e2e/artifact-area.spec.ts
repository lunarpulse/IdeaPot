import { createHash, randomUUID } from "node:crypto";
import { expect, test } from "@playwright/test";
import type { Locator, Page } from "@playwright/test";
import {
  artifactCommit, artifactDraft, artifactDraftOf, artifactForm, artifactHandoffLines, artifactMarkForm, artifactPanel, artifactReviewLines, artifactsFocusDeferred, artifactsRead,
  artifactStatus, artifactStatusLines, artifactSubmit, artifactSummary, artifactUpdateForm, areaRoot, artifactBadgesOf, captureSources, choose, cliLive, confirmAndPreview, conflict,
  contextHeader, countPosts, deliveryCommit, deliveryForm, draftDetail, draftDetailClosed, expectExperienceFloor, expectFieldProblems, exportArea, exportButton, exportedHandoff,
  exportedLine, exportResult, exportStatus, fillDelivery, fillGenerate, fillUpdate, form, formOpener, formOutcome, formRegion, formRejected, formStatus, formUnconfirmedEdited, formUnknown,
  generateKind, generatePrd, goToArea, handoffExport, handoffForm, handoffPanel, handoffRead, handoffRecord, handoffRecordPart, handoffRecords, handoffResult, homeReady, live,
  loseNextResponse, mainContent, markButton, markConfirm, markDocument, markedDraft, noLeaks, notSubmitted, officializedWithPremise, onDemandUnit, onlyIds, openArtifacts, openHandoff,
  openOfficialView, openTopic, permissionPanel, permissionRow, previewedHandoff, privatePanelToggle, readAgainButton, readyArtifacts, readyHandoff, readyOverview, reconnect,
  refusedTopicRead, reloadArtifacts, reportDefaultViewBudget, reviewedRequest, routes, run, seedTopicAccounts, stateDelivery, submitForm, summaryLeadsArtifactPanel,
  surfacesOf, updateButton, utcDay, workbench, workspaceNav, escape,
} from "./support";
import type { GenerateRequest, MarkRequest, UpdateRequest } from "./support";

// The artifacts area (S-10) inside the topic frame: the artifact drafts screen with its artifact-panel and the external handoff screen, and their
// five forms on the shared form conventions (crates/web/src/{artifact_panel,artifact_forms,handoff_area,handoff_forms}.rs; sentences from
// crates/web/src/i18n/en.rs and crates/wire/src/delivery.rs).
const OWNER = "tracer_owner";
const CONSULTANT = "tracer_consultant";
for (const name of ["IDEAPOT_CLI", "TRACER_OWNER_PASSWORD", "TRACER_OBSERVER_PASSWORD", "TRACER_CONSULTANT_PASSWORD"]) {
  if (!process.env[name]) throw new Error("Set IDEAPOT_CLI and all three TRACER account passwords");
}

type Draft = { kind: string; version: number; status: string; standing: string; body: string | null };
type ArtifactsRead = { topic_version: number; official_stream_version: number; generated_version: number; drafts: Draft[] };
type ExportRecord = { export: number; delivery: { delivery: number } | null };
type Candidates = { topic_version: number; records: ExportRecord[]; records_total: number };
type Preview = { bundle_json: string | null; bundle_sha256: string | null; exportable: boolean; excluded: { title: string; reason: string }[] };
type PreviewRequest = { topic_id: string; target: string; purpose: string; items: unknown[] };
type ExportRequest = PreviewRequest & { command_id: string; bundle_sha256: string };
type Receipt = { export: number; bundle_sha256: string; bundle_json: string | null };

const premisesPart = "Premises and evidence";
const dissentPart = "Open dissent and unresolved points";
const reviewLine = `PRD draft v1 needs review: 1 affected part — ${premisesPart}.`;
const officialLine = "Official version 1 · Decision wording v1 is the current official content.";
const noReview = "No draft needs your review.";
const noExports = "No bundle has been exported yet.";
const prepareName = "Prepare an external handoff";
const chooseKind = "Choose the draft kind.";
const confirmMissing = "Confirm that you reviewed this exact version before marking it.";
const notRelated = "Only related members can mark an artifact version as official.";
const enterTarget = "Enter the external target.";
const enterPurpose = "Enter the purpose.";
const noItem = "Choose at least one item.";
const enterDate = "Enter the delivery date.";
const confirmFile = "Confirm that you gave exactly this file to the recipient.";
const permissionHeading = "Who receives this and what it allows";
const permissionValues = {
  included: "Only the items you selected and confirmed",
  allows: "Reading only; it grants no permission to write to or execute anything in IdeaPot",
  copies: "Copies given outside cannot be recalled",
};
/** The title the decision fixture gives a topic (`setupDecisionTopic`). */
const titleOf = (label: string, unique: string) => `Officialization ${label} ${unique}`;
const invariant = (unique: string, tag: string) => ({ statement: `${tag} rollback path ${unique}`, source: `Safety review ${unique}`, applicability: `Every pilot run ${unique}` });
const sha256 = (text: string) => createHash("sha256").update(text).digest("hex");

/** The compact row of the I/O matrix: one column, `Before` above `After`, the same focus order. */
const compact = { width: 390, height: 844 };

/** Nothing overflows sideways: neither the page nor the artifacts area screen, which stays inside the viewport's width. */
async function noHorizontalOverflow(page: Page) {
  const widths = await areaRoot(page, "artifacts").evaluate(area => {
    const box = area.getBoundingClientRect();
    return { page: document.documentElement.scrollWidth, viewport: document.documentElement.clientWidth, left: box.left, right: box.right, area: area.scrollWidth, areaClient: area.clientWidth };
  });
  expect(widths.page, "page width").toBeLessThanOrEqual(widths.viewport);
  expect(widths.left, "area left edge").toBeGreaterThanOrEqual(0);
  expect(widths.right, "area right edge").toBeLessThanOrEqual(widths.viewport + 0.5);
  expect(widths.area, "area content width").toBeLessThanOrEqual(widths.areaClient);
}

/** Runs `check` at the context's default width and again at 390x844, each time with nothing overflowing sideways; then restores the viewport. */
async function atBothWidths(page: Page, check: () => Promise<void>) {
  const previous = page.viewportSize()!;
  // Positive control: the default is the wide layout, so the second pass is the only compact one.
  expect(previous.width).toBeGreaterThan(compact.width);
  await check();
  await noHorizontalOverflow(page);
  await page.setViewportSize(compact);
  try {
    await check();
    await noHorizontalOverflow(page);
  } finally {
    await page.setViewportSize(previous);
  }
}

/** The open form `base` meets the floor together with its opener, and both are shown, at the default width and at 390x844. */
async function formFloor(page: Page, scope: Locator, name: string, base: string) {
  await atBothWidths(page, () => expectExperienceFloor(onDemandUnit(page, base), { present: [formOpener(scope, name), formRegion(page, base)] }));
}

/**
 * The sequential focus order of the controls in `scope`: from its first tabbable control, `Tab` until the focus leaves it. (A scroll container
 * the browser makes focusable when it overflows is no control, so only links, buttons, fields, summaries and tabbable elements are named.)
 */
async function focusOrder(page: Page, scope: Locator): Promise<string[]> {
  const controls = 'a[href], button, input, select, textarea, summary, [tabindex]';
  await scope.evaluate((root, selector) => {
    const first = Array.from(root.querySelectorAll<HTMLElement>(selector))
      .find(element => element.tabIndex >= 0 && !(element as HTMLButtonElement).disabled && element.checkVisibility({ checkVisibilityCSS: true }));
    first!.focus();
  }, controls);
  const order: string[] = [];
  for (let step = 0; step < 200; step++) {
    const here = await scope.evaluate((root, selector) => {
      const active = document.activeElement as HTMLElement | null;
      if (!active || !root.contains(active)) return null;
      if (!active.matches(selector) || active.tabIndex < 0) return "";
      const name = (active.getAttribute("aria-label") ?? active.textContent ?? "").trim().replace(/\s+/g, " ").slice(0, 80);
      return `${active.tagName.toLowerCase()}#${active.id}|${name}`;
    }, controls);
    if (here === null) break;
    if (here) order.push(here);
    await page.keyboard.press("Tab");
  }
  expect(order.length, "controls in the focus order").toBeGreaterThan(1);
  return order;
}

/** The focus order of the controls in `scope` at 390x844 is the one at the default width; then restores the viewport. */
async function sameFocusOrder(page: Page, scope: Locator) {
  const previous = page.viewportSize()!;
  const wide = await focusOrder(page, scope);
  await page.setViewportSize(compact);
  try {
    expect(await focusOrder(page, scope)).toEqual(wide);
  } finally {
    await page.setViewportSize(previous);
  }
}

/**
 * Draft `draft`'s comparison with its base puts `Before` and `After` of a part rendered again side by side at the default width (the positive
 * control) and one above the other, in one column, at 390x844.
 */
async function comparisonStacks(page: Page, draft: Locator) {
  const compare = draft.locator(".draft-record__compare").filter({ has: page.locator('pre[data-side="before"]') }).filter({ has: page.locator('pre[data-side="after"]') }).first();
  await expect(compare).toBeVisible();
  // Each side is one direct child of the comparison: `div > (h6 + pre[data-side])` (artifact_panel.rs `DraftComparison`).
  const sides = async () => {
    const [before, after] = await Promise.all(["before", "after"].map(name =>
      compare.locator("xpath=./div").filter({ has: page.locator(`pre[data-side="${name}"]`) }).boundingBox()));
    return { before: before!, after: after! };
  };
  const wide = await sides();
  expect(Math.abs(wide.after.y - wide.before.y), "Before and After on one line").toBeLessThanOrEqual(1);
  expect(wide.after.x, "After beside Before").toBeGreaterThanOrEqual(wide.before.x + wide.before.width);
  const previous = page.viewportSize()!;
  await page.setViewportSize(compact);
  try {
    await expect.poll(async () => {
      const { before, after } = await sides();
      return after.y >= before.y + before.height && Math.abs(after.x - before.x) <= 1 && after.x + after.width <= compact.width;
    }, { message: "After below Before in one column" }).toBe(true);
    await noHorizontalOverflow(page);
  } finally {
    await page.setViewportSize(previous);
  }
}

/**
 * A router move focuses the main region twice: at once and again two animation frames after the area drew. Waits for the first, lets animation
 * frames pass and sees the main region still focused, so the next focus is the test's own and not taken from it a moment later.
 */
async function mainSettled(page: Page) {
  await expect(mainContent(page)).toBeFocused();
  await page.evaluate(() => {
    const { promise, resolve } = Promise.withResolvers<void>();
    requestAnimationFrame(() => requestAnimationFrame(() => requestAnimationFrame(() => resolve())));
    return promise;
  });
  await expect(mainContent(page)).toBeFocused();
}

/** Follows the artifact panel's summary link to the external handoff screen: a router move inside the frame, the navigation's place kept. */
async function toHandoff(page: Page, topic: string) {
  const link = artifactSummary(page).getByRole("link", { name: prepareName, exact: true });
  await expect(link).toHaveAttribute("href", routes.handoff(topic));
  await link.click();
  await expect(page).toHaveURL(new RegExp(`${routes.handoff(topic)}$`));
  await readyHandoff(page);
  await expect(workspaceNav(page).getByRole("link", { name: "Artifacts", exact: true })).toHaveAttribute("aria-current", "page");
  await mainSettled(page);
}

test("the artifacts area is reached from the navigation with its place marked, leads with what needs review and the affected parts, opens a draft from the summary and shows its text and lineage on demand under the Official view", async ({ browser }, testInfo) => {
  test.setTimeout(600_000);
  const label = "artifact-area-reach";
  let proposed = "";
  const { fixture } = await officializedWithPremise(browser, label, (directory, topic, unique) => {
    proposed = workbench(directory, topic, OWNER, { ProposeInvariant: invariant(unique, "Keep a") }).target_id;
  });
  try {
    const [owner, , consultant] = fixture.pages;
    const { topic, directory, unique } = fixture;
    const title = titleOf(label, unique);

    // The owner generates the PRD draft: it lists the invariant under Premises and evidence.
    await openArtifacts<ArtifactsRead>(owner, topic);
    await generatePrd(owner);

    // From a fresh overview, the navigation's Artifacts link moves the frame (the document stays), marks the place once and starts the artifacts
    // read; the header keeps the topic's facts, Read again and the assistance panel's opener (closed), and has no content view to choose.
    await openTopic(consultant, topic);
    const sameDocument = await markDocument(consultant);
    const nav = workspaceNav(consultant);
    const link = nav.getByRole("link", { name: "Artifacts", exact: true });
    await expect(link).not.toHaveAttribute("aria-current", "page");
    // Positive control for the header without a content view below: the overview offers it.
    await expect(contextHeader(consultant).getByRole("button", { name: "Official view", exact: true })).toBeVisible();
    const opened = await openArtifacts<ArtifactsRead>(consultant, topic, () => goToArea(consultant, "artifacts"));
    expect(opened.value.drafts.map(draft => [draft.kind, draft.version, draft.standing])).toEqual([["PRD", 1, "current"]]);
    await sameDocument();
    await expect(consultant).toHaveURL(new RegExp(`${routes.artifacts(topic)}$`));
    await expect(link).toHaveAttribute("aria-current", "page");
    // `has` is queried inside each list item, so it names the link from the page, not from the navigation.
    await expect(nav.getByRole("listitem").filter({ has: consultant.getByRole("link", { name: "Artifacts", exact: true }) }).getByText("Current location", { exact: true })).toBeVisible();
    await expect(nav.getByText("Current location", { exact: true })).toHaveCount(1);
    await expect(consultant).toHaveTitle(`Artifacts · ${title} · IdeaPot`);
    await mainSettled(consultant);
    await expect(readAgainButton(consultant)).toBeVisible();
    await expect(privatePanelToggle(consultant)).toHaveAttribute("aria-expanded", "false");
    for (const view of ["Official view", "Exploration view"]) await expect(contextHeader(consultant).getByRole("button", { name: view, exact: true })).toHaveCount(0);
    await expect(artifactPanel(consultant).getByRole("heading", { level: 2, name: "Artifacts", exact: true })).toBeVisible();

    // The panel leads with its summary: nothing needs review yet (the positive control of the line below), then the status and the handoff.
    expect(await summaryLeadsArtifactPanel(consultant)).toBe(true);
    const summary = artifactSummary(consultant);
    for (const heading of ["What needs your review", "Artifact status", "External handoff"]) {
      await expect(summary.getByRole("heading", { level: 3, name: heading, exact: true })).toBeVisible();
    }
    await expect(summary.getByText(noReview, { exact: true })).toBeVisible();
    await expect(artifactReviewLines(consultant)).toHaveCount(0);
    await expect(artifactStatusLines(consultant)).toHaveText([officialLine, "PRD draft v1: Draft."]);
    await expect(summary.getByText(noExports, { exact: true })).toBeVisible();
    await expect(artifactHandoffLines(consultant).filter({ hasText: /^Export \d+ / })).toHaveCount(0);
    await expect(summary.getByRole("link", { name: prepareName, exact: true })).toHaveAttribute("href", routes.handoff(topic));

    // The invariant is revised: the draft needs review, and the summary says so live, before anything is read again, naming the affected part.
    workbench(directory, topic, OWNER, { ReviseInvariant: { invariant_id: proposed, version: 1, ...invariant(unique, "Keep a tested"), reason: `Tests were added ${unique}` } });
    await expect(artifactReviewLines(consultant)).toHaveText([reviewLine], cliLive);
    await expect(summary.getByText(noReview, { exact: true })).toHaveCount(0);
    await expect(artifactStatusLines(consultant)).toHaveText([officialLine, "PRD draft v1: Draft."]);
    const read = await reloadArtifacts<ArtifactsRead>(consultant);
    expect(read.drafts.map(draft => [draft.kind, draft.version, draft.standing])).toEqual([["PRD", 1, "review_needed"]]);
    await expect(artifactReviewLines(consultant)).toHaveText([reviewLine]);
    const reviewLink = artifactReviewLines(consultant).getByRole("link", { name: reviewLine, exact: true });
    await expect(reviewLink).toHaveAttribute("href", "#artifact-draft-1");

    // The default state meets the floor at the default width and at 390x844 (one column, nothing sideways), with the same focus order at both;
    // its length, actions and tab stops are reported against the budget.
    const generateOpener = formOpener(artifactPanel(consultant), artifactForm);
    await atBothWidths(consultant, () => expectExperienceFloor(areaRoot(consultant, "artifacts"), { present: [generateOpener, reviewLink] }));
    await sameFocusOrder(consultant, areaRoot(consultant, "artifacts"));
    await reportDefaultViewBudget(consultant, testInfo, "topic-artifacts", generateOpener);

    // The review line opens its draft: the record takes the focus and is shown; its text and lineage are on demand, mounted but closed.
    await reviewLink.click();
    await expect(consultant).toHaveURL(new RegExp(`${routes.artifacts(topic)}#artifact-draft-1$`));
    await expect(artifactDraft(consultant, 1)).toBeFocused();
    await expect(artifactDraft(consultant, 1)).toBeInViewport();
    await draftDetailClosed(consultant, "prd", 1, "text");
    await draftDetailClosed(consultant, "prd", 1, "sources");
    const body = await draftDetail(consultant, "prd", 1, "text");
    expect(await body.textContent()).toBe(read.drafts[0].body);
    await expect(await draftDetail(consultant, "prd", 1, "sources")).toBeVisible();

    // The page, its accessibility tree and its title name no identifier but the topic's (positive control: the scan finds the topic's).
    const seen = await surfacesOf(consultant);
    expect(() => onlyIds(seen.html, unique, [])).toThrow();
    for (const surface of [seen.html, seen.tree, seen.title]) onlyIds(surface, unique, [topic]);

    // Under the Official view the artifacts area shows as it is and offers no content view; the overview keeps the Official view.
    await goToArea(consultant, "overview");
    await openOfficialView(consultant);
    const official = contextHeader(consultant).getByRole("button", { name: "Official view", exact: true });
    await expect(official).toHaveAttribute("aria-pressed", "true");
    await goToArea(consultant, "artifacts");
    await expect(artifactReviewLines(consultant)).toHaveText([reviewLine]);
    await expect(artifactDraft(consultant, 1)).toBeVisible();
    for (const view of ["Official view", "Exploration view"]) await expect(contextHeader(consultant).getByRole("button", { name: view, exact: true })).toHaveCount(0);
    await goToArea(consultant, "overview");
    await expect(official).toHaveAttribute("aria-pressed", "true");
    await sameDocument();
  } finally {
    await fixture.close();
  }
});

test("generate, update and mark report every problem at once, focus the first, land on the new or marked draft under the Official view, and a member who is not related cannot open the mark", async ({ browser }) => {
  test.setTimeout(600_000);
  const { fixture, claims } = await officializedWithPremise(browser, "artifact-area-forms");
  try {
    const [owner, observer, consultant] = fixture.pages;
    const { topic, directory, unique } = fixture;
    for (const page of fixture.pages) await openArtifacts<ArtifactsRead>(page, topic);

    // A PRD draft whose open-points part an objection asks again: every member reads it live, before anything is read again.
    await generatePrd(owner);
    workbench(directory, topic, CONSULTANT, { RaiseObjection: { claim_id: claims.u, version: 1, cited_evidence: null, reason: `Only one team signed up ${unique}` } });
    for (const page of fixture.pages) await expect(artifactDraftOf(page, "prd", 1).locator("#artifact-draft-1-pending")).toBeVisible(cliLive);

    // The owner works under the Official view: the artifacts area has no content view, so no landing waits for it.
    await goToArea(owner, "overview");
    await openOfficialView(owner);
    await goToArea(owner, "artifacts");
    await mainSettled(owner);

    // Generate: an empty submission reports the kind, focuses it and sends nothing; then a UX draft lands.
    const generates = countPosts(owner, "generate_artifact");
    const generating = await form(artifactPanel(owner), artifactForm);
    await formFloor(owner, artifactPanel(owner), artifactForm, "artifact-generate");
    const kind = generating.getByRole("combobox", { name: "Draft kind", exact: true });
    await expect(kind).toHaveValue("");
    await generating.getByRole("button", { name: "Generate draft", exact: true }).click();
    await expect(formStatus(owner, "artifact-generate")).toHaveText(notSubmitted(1));
    await expectFieldProblems([[kind, chooseKind]]);
    await expect(kind).toBeFocused();
    expect(generates()).toBe(0);
    await formFloor(owner, artifactPanel(owner), artifactForm, "artifact-generate");
    await kind.selectOption("ux");
    const ux = await artifactSubmit<GenerateRequest>(owner, generating, artifactForm, artifactCommit("generate_artifact"));
    expect(ux.payload.request.kind).toBe("ux");
    expect(ux.result.version).toBe(1);
    expect(generates()).toBe(1);
    await expect(formOutcome(owner, "artifact-generate")).toHaveText("UX draft v1 generated.");
    await expect(artifactDraftOf(owner, "ux", 1)).toBeFocused();
    await expect(artifactsFocusDeferred(owner)).toHaveCount(0);

    // Update: the form names the draft and parts it is pinned to; the update lands on the new draft.
    const updating = await fillUpdate(owner, 1);
    await expect(updating.getByText(reviewedRequest(1), { exact: true })).toBeVisible();
    await expect(updating.getByText(`Affected part: ${dissentPart}`, { exact: true })).toBeVisible();
    await formFloor(owner, artifactDraftOf(owner, "prd", 1), artifactUpdateForm, "artifact-update-prd");
    const update = await artifactSubmit<UpdateRequest>(owner, updating, artifactUpdateForm, artifactCommit("update_artifact", updateButton(1)));
    expect(update.payload.request).toMatchObject({ kind: "prd", base_version: 1 });
    expect(update.result.version).toBe(2);
    await expect(formOutcome(owner, "artifact-update-prd")).toHaveText("PRD draft v2 created by the update.");
    await expect(artifactDraft(owner, 2)).toBeFocused();
    await expect(artifactsFocusDeferred(owner)).toHaveCount(0);
    // The update's comparison stands Before beside After at the default width and stacks them at 390x844, where the screen keeps one column and
    // its focus order.
    await comparisonStacks(owner, artifactDraft(owner, 2));
    await sameFocusOrder(owner, areaRoot(owner, "artifacts"));

    // Mark: the related observer reads the new draft live; an empty submission reports the confirmation, focuses it and sends nothing; the mark
    // lands on the marked draft and its opener goes.
    await expect(artifactDraftOf(observer, "prd", 2)).toBeVisible(live);
    const marks = countPosts(observer, "mark_artifact");
    const marking = await form(artifactDraftOf(observer, "prd", 2), artifactMarkForm);
    const confirm = marking.getByRole("checkbox", { name: markConfirm(2), exact: true });
    await formFloor(observer, artifactDraftOf(observer, "prd", 2), artifactMarkForm, "artifact-mark-prd");
    await marking.getByRole("button", { name: markButton(2), exact: true }).click();
    await expect(formStatus(observer, "artifact-mark-prd")).toHaveText(notSubmitted(1));
    await expectFieldProblems([[confirm, confirmMissing]]);
    await expect(confirm).toBeFocused();
    expect(marks()).toBe(0);
    await formFloor(observer, artifactDraftOf(observer, "prd", 2), artifactMarkForm, "artifact-mark-prd");
    const marked = await markedDraft(observer, 2);
    expect(marked.payload.request).toMatchObject({ kind: "prd", version: 2 });
    expect(marks()).toBe(1);
    await expect(formOutcome(observer, "artifact-mark-prd")).toHaveText("PRD draft v2 marked as an official artifact.");
    await expect(artifactDraft(observer, 2)).toBeFocused();
    await expect(artifactBadgesOf(observer, "prd", 2)).toHaveText([artifactStatus.marked]);

    // The consultant is a member who is not related: the mark's opener says why beside it, does not open and sends nothing (positive control: the
    // owner's opener of the same draft is not blocked).
    await expect(artifactDraftOf(consultant, "ux", 1)).toBeVisible(live);
    const consultantMarks = countPosts(consultant, "mark_artifact");
    const blocked = formOpener(artifactDraftOf(consultant, "ux", 1), artifactMarkForm);
    await expect(blocked).toHaveAttribute("aria-disabled", "true");
    await expect(blocked).toHaveAccessibleDescription(notRelated);
    await expect(artifactDraftOf(consultant, "ux", 1).getByText(notRelated, { exact: true })).toBeVisible();
    await blocked.click({ force: true });
    await expect(blocked).toHaveAttribute("aria-expanded", "false");
    await expect(formRegion(consultant, "artifact-mark-ux")).toBeHidden();
    expect(consultantMarks()).toBe(0);
    await expectExperienceFloor(onDemandUnit(consultant, "artifact-mark-ux"), { present: [blocked] });
    const ownerOpener = formOpener(artifactDraftOf(owner, "ux", 1), artifactMarkForm);
    await expect(ownerOpener).toBeVisible();
    await expect(ownerOpener).not.toHaveAttribute("aria-disabled", "true");
  } finally {
    await fixture.close();
  }
});

test("a handoff is chosen with every problem reported at once, exported only by an explicit action after its preview, which names the recipient, purpose and effect, and its delivery is recorded on its row", async ({ browser }, testInfo) => {
  test.setTimeout(600_000);
  const { fixture } = await officializedWithPremise(browser, "artifact-area-handoff");
  try {
    const [owner, observer] = fixture.pages;
    const { topic, unique } = fixture;
    const tag = unique.slice(0, 8);
    await openArtifacts<ArtifactsRead>(owner, topic);
    await generatePrd(owner);
    await openHandoff<Candidates>(observer, topic);

    // The summary's link moves to the handoff screen inside the frame; the navigation's Artifacts stays the current location.
    const sameDocument = await markDocument(owner);
    await toHandoff(owner, topic);
    await sameDocument();
    const panel = handoffPanel(owner);
    await expect(panel.getByRole("heading", { level: 2, name: "External handoff", exact: true })).toBeVisible();
    await expect(panel.getByRole("link", { name: "Back to the artifact drafts", exact: true })).toHaveAttribute("href", routes.artifacts(topic));
    const chooseOpener = formOpener(panel, handoffForm);
    await expect(chooseOpener).toHaveAttribute("aria-expanded", "false");
    // Nothing is previewed: there is no execution area and no Export bundle at all.
    await expect(exportArea(owner)).toHaveCount(0);
    await expect(panel.getByRole("button", { name: "Export bundle", exact: true })).toHaveCount(0);
    await atBothWidths(owner, () => expectExperienceFloor(areaRoot(owner, "artifacts"), { present: [chooseOpener, panel.getByRole("link", { name: "Back to the artifact drafts", exact: true })] }));
    await sameFocusOrder(owner, areaRoot(owner, "artifacts"));
    await reportDefaultViewBudget(owner, testInfo, "topic-handoff", chooseOpener);

    // An empty choice reports the target, the purpose and the items at once, focuses the target and previews nothing.
    const previews = countPosts(owner, "preview_handoff");
    const choosing = await form(panel, handoffForm);
    const fields = {
      target: choosing.getByRole("textbox", { name: "External target", exact: true }),
      purpose: choosing.getByRole("textbox", { name: "Purpose", exact: true }),
      items: choosing.getByRole("group", { name: "Items", exact: true }),
    };
    await formFloor(owner, panel, handoffForm, "handoff-choose");
    await choosing.getByRole("button", { name: "Preview bundle", exact: true }).click();
    await expect(formStatus(owner, "handoff-choose")).toHaveText(notSubmitted(3));
    await expectFieldProblems([[fields.target, enterTarget], [fields.purpose, enterPurpose], [fields.items, noItem]]);
    await expect(fields.target).toBeFocused();
    expect(previews()).toBe(0);
    await formFloor(owner, panel, handoffForm, "handoff-choose");

    // A preview with an unconfirmed item: Export bundle is blocked with its reason beside it and sends nothing.
    const exports = countPosts(owner, "export_handoff");
    const target = `Implementation agent ${tag}`;
    const purpose = `Plan the pilot rollout ${tag}`;
    await choose(owner, { target, purpose, select: ["official-1", "prd-1"], confirm: ["official-1"] });
    const partial = await previewedHandoff<Preview, PreviewRequest>(owner);
    expect(partial.value.exportable).toBe(false);
    await expect(exportButton(owner)).toHaveAttribute("aria-disabled", "true");
    await expect(exportButton(owner)).toHaveAccessibleDescription(new RegExp(escape(confirmAndPreview)));
    await expect(exportArea(owner).getByText(confirmAndPreview, { exact: true })).toBeVisible();
    await exportButton(owner).click({ force: true });
    await expect(exportResult(owner)).toHaveCount(0);
    expect(exports()).toBe(0);

    // Confirmed and previewed: the result takes the focus, and its permission-panel names the recipient and purpose of this request and what the
    // handoff allows.
    await choose(owner, { confirm: ["prd-1"] });
    await expect(handoffResult(owner)).toHaveCount(0);
    const full = await previewedHandoff<Preview, PreviewRequest>(owner);
    expect(full.value.exportable).toBe(true);
    const permission = permissionPanel(handoffResult(owner));
    await expect(permission).toHaveAttribute("id", "handoff-permission");
    await expect(permission.getByRole("heading", { name: permissionHeading, exact: true })).toBeVisible();
    await expect(permissionRow(permission, "Recipient")).toHaveText(target);
    await expect(permissionRow(permission, "Purpose")).toHaveText(purpose);
    await expect(permissionRow(permission, "What is included")).toHaveText(permissionValues.included);
    await expect(permissionRow(permission, "What it allows")).toHaveText(permissionValues.allows);
    await expect(permissionRow(permission, "Copies")).toHaveText(permissionValues.copies);
    await expect(exportButton(owner)).toBeEnabled();
    // The result and the execution area hold the floor at the default width and at 390x844, where the shown bundle JSON scrolls inside its own
    // box and nothing overflows the page sideways.
    await atBothWidths(owner, async () => {
      await expectExperienceFloor(handoffResult(owner), { present: [permission] });
      await expectExperienceFloor(exportArea(owner), { present: [exportButton(owner)] });
    });

    // An edit of one character takes the result and the execution area away.
    await choose(owner, { purpose: `${purpose}.` });
    await expect(handoffResult(owner)).toHaveCount(0);
    await expect(exportArea(owner)).toHaveCount(0);
    expect(exports()).toBe(0);

    // Previewed again, the explicit Export bundle exports exactly what is shown; the export's result takes the focus.
    const shown = await previewedHandoff<Preview, PreviewRequest>(owner);
    await expect(permissionRow(permissionPanel(handoffResult(owner)), "Purpose")).toHaveText(`${purpose}.`);
    const exported = await exportedHandoff<ExportRequest>(owner);
    expect(exported.request).toEqual({ ...shown.request, command_id: exported.request.command_id, bundle_sha256: shown.value.bundle_sha256 });
    expect(exported.receipt).toMatchObject({ export: 1, bundle_sha256: sha256(shown.value.bundle_json!) });
    expect(exports()).toBe(1);
    await expect(exportResult(owner)).toContainText(exportedLine(1, shown.value.bundle_sha256!));
    // The other member reads the record live.
    await expect(handoffRecordPart(observer, 1, "status")).toHaveText("Not recorded as delivered.", live);

    // The row's delivery statement: an empty submission reports the date and the acknowledgement, focuses the date and sends nothing; the
    // statement lands on the row and its opener goes.
    const deliveries = countPosts(owner, "confirm_handoff_delivery");
    const row = handoffRecord(owner, 1);
    const deliveryOpener = formOpener(row, "Record the delivery of export 1");
    await expect(deliveryOpener).toHaveAttribute("aria-expanded", "false");
    const statement = await form(row, "Record the delivery of export 1");
    await formFloor(owner, row, "Record the delivery of export 1", "handoff-delivery-1");
    await statement.getByRole("button", { name: "Record delivery", exact: true }).click();
    await expect(formStatus(owner, "handoff-delivery-1")).toHaveText(notSubmitted(2));
    const date = statement.getByLabel("Delivered on", { exact: true });
    await expectFieldProblems([[date, enterDate], [statement.getByRole("checkbox"), confirmFile]]);
    await expect(date).toBeFocused();
    expect(deliveries()).toBe(0);
    await formFloor(owner, row, "Record the delivery of export 1", "handoff-delivery-1");
    await stateDelivery(owner, 1, utcDay(0));
    expect(deliveries()).toBe(1);
    await expect(deliveryOpener).toHaveCount(0);

    // The artifact panel's summary counts the export and its delivery, with no line of an undelivered export.
    await goToArea(owner, "artifacts");
    await expect(artifactHandoffLines(owner).first()).toHaveText("1 bundle exported; 1 recorded as delivered.");
    await expect(artifactSummary(owner).getByText(/^Export \d+ is not recorded as delivered\.$/)).toHaveCount(0);
    await sameDocument();
  } finally {
    await fixture.close();
  }
});

test("lost answers keep each S-10 request through an area move, Read again and a reconnect and confirm it once, a conflicted draft waits for Read again and a refusal clears every S-10 draft and kept request", async ({ browser }) => {
  test.setTimeout(900_000);
  const label = "artifact-area-lost";
  let ownerId = "";
  const { fixture } = await officializedWithPremise(browser, label, (directory, _topic, unique) => {
    ownerId = seedTopicAccounts(directory, `artifact-area-outside-${unique}`, {
      owner: OWNER, title: `Artifacts outside ${unique}`, purpose: "Give the owner an account lookup", members: [CONSULTANT], related: [{ handle: OWNER, reason: `Owns the outside topic ${unique}` }],
    }).accountId(OWNER);
  });
  try {
    const [owner, observer, consultant] = fixture.pages;
    const { topic, unique } = fixture;
    const tag = unique.slice(0, 8);
    const title = titleOf(label, unique);
    // The owner's live connections are kept, so the test can deliver the frame a reconnect starts with.
    await captureSources(owner);
    await openArtifacts<ArtifactsRead>(owner, topic);
    await openArtifacts<ArtifactsRead>(observer, topic);

    // A generation commits but its answer is lost: the form stays open with its kind and says the outcome is unknown, through an area move and
    // Read again, while the live update already shows the draft.
    const generates = countPosts(owner, "generate_artifact");
    const lostGeneration = await loseNextResponse(owner, "generate_artifact");
    const generating = await fillGenerate(owner, "prd");
    await generating.getByRole("button", { name: "Generate draft", exact: true }).click();
    const generateStatus = formStatus(owner, "artifact-generate");
    await expect(generateStatus).toHaveText(formUnknown);
    const lost = lostGeneration();
    const kind = generating.getByRole("combobox", { name: "Draft kind", exact: true });
    const generationKept = async () => {
      await expect(formOpener(artifactPanel(owner), artifactForm)).toHaveAttribute("aria-expanded", "true");
      await expect(formRegion(owner, "artifact-generate")).toBeVisible();
      await expect(generateStatus).toHaveText(formUnknown);
      await expect(kind).toHaveValue("prd");
    };
    await expect(artifactDraft(owner, 1)).toBeVisible(live);
    await generationKept();
    await formFloor(owner, artifactPanel(owner), artifactForm, "artifact-generate");
    await goToArea(owner, "overview");
    await goToArea(owner, "artifacts");
    await generationKept();
    expect((await reloadArtifacts<ArtifactsRead>(owner)).generated_version).toBe(1);
    await generationKept();
    // A changed kind is not sent; put back, the same submission is the byte-identical request with the same receipt: one draft.
    await kind.selectOption("ux");
    await generating.getByRole("button", { name: "Generate draft", exact: true }).click();
    await expect(generateStatus).toHaveText(formUnconfirmedEdited);
    expect(generates()).toBe(1);
    await kind.selectOption("prd");
    const generated = await artifactSubmit<GenerateRequest>(owner, generating, artifactForm, artifactCommit("generate_artifact"));
    expect(generated.request.postData()).toBe(lost.body);
    expect(generated.result).toEqual(JSON.parse(lost.text));
    expect(generates()).toBe(2);
    expect((await reloadArtifacts<ArtifactsRead>(owner)).drafts.map(draft => [draft.kind, draft.version])).toEqual([["PRD", 1]]);

    // A mark commits but its answer is lost: the read then shows the draft marked, yet the opener, the form and the unknown line stay until the
    // same submission confirms it; only then does the opener go.
    await expect(artifactDraftOf(observer, "prd", 1)).toBeVisible(live);
    const lostMarking = await loseNextResponse(observer, "mark_artifact");
    const marking = await form(artifactDraftOf(observer, "prd", 1), artifactMarkForm);
    await marking.getByRole("checkbox", { name: markConfirm(1), exact: true }).check();
    await marking.getByRole("button", { name: markButton(1), exact: true }).click();
    const markStatus = formStatus(observer, "artifact-mark-prd");
    await expect(markStatus).toHaveText(formUnknown);
    const lostMark = lostMarking();
    await expect(artifactBadgesOf(observer, "prd", 1)).toHaveText([artifactStatus.marked], live);
    const markOpener = formOpener(artifactDraftOf(observer, "prd", 1), artifactMarkForm);
    await expect(markOpener).toHaveAttribute("aria-expanded", "true");
    await expect(formRegion(observer, "artifact-mark-prd")).toBeVisible();
    await expect(markStatus).toHaveText(formUnknown);
    await formFloor(observer, artifactDraftOf(observer, "prd", 1), artifactMarkForm, "artifact-mark-prd");
    const confirmedMark = await artifactSubmit<MarkRequest>(observer, marking, artifactMarkForm, artifactCommit("mark_artifact", markButton(1)));
    expect(confirmedMark.request.postData()).toBe(lostMark.body);
    expect(confirmedMark.result).toEqual(JSON.parse(lostMark.text));
    await expect(markOpener).toHaveCount(0);

    // An export commits but its answer is lost; the live connection's reset frame (a reconnect's access recheck) reaches the app: the execution
    // area keeps the unknown export with its same Export bundle (with or without a preview), and it confirms the kept request once.
    await openHandoff<Candidates>(owner, topic);
    const target = `Implementation agent ${tag}`;
    const purpose = `Plan the pilot rollout ${tag}`;
    await choose(owner, { target, purpose, select: ["official-1", "prd-1"], confirm: ["official-1", "prd-1"] });
    expect((await previewedHandoff<Preview, PreviewRequest>(owner)).value.exportable).toBe(true);
    const exports = countPosts(owner, "export_handoff");
    const lostExporting = await loseNextResponse(owner, "export_handoff");
    await exportButton(owner).click();
    await expect(exportStatus(owner)).toHaveText(formUnknown);
    const lostExport = lostExporting();
    await expect(handoffRecordPart(owner, 1, "status")).toHaveText("Not recorded as delivered.", live);
    // Whether or not the reset frame remounts the screen (and with it the shown preview), the unknown export stays in the execution area with
    // its same Export bundle; that it does so with no preview shown is the frame state's own unit test.
    await reconnect(owner);
    await expect(exportArea(owner)).toBeVisible();
    await expect(exportStatus(owner)).toHaveText(formUnknown);
    await expect(exportButton(owner)).toBeEnabled();
    await expectExperienceFloor(exportArea(owner), { present: [exportButton(owner)] });
    const recorded = handoffRead<Candidates>(owner, value => value.records_total === 1);
    const resent = await handoffExport<ExportRequest>(owner);
    expect(resent.request.postData()).toBe(lostExport.body);
    expect(resent.response.ok(), resent.text).toBe(true);
    const receipt = JSON.parse(resent.text) as Receipt;
    expect([receipt.export, receipt.bundle_sha256]).toEqual([1, (JSON.parse(lostExport.text) as Receipt).bundle_sha256]);
    expect(exports()).toBe(2);
    await expect(exportStatus(owner)).toHaveCount(0);
    expect((await recorded).value.records_total).toBe(1);

    // A delivery statement commits but its answer is lost; after a reconnect its row's form is open again with the kept date and acknowledgement,
    // and the same submission confirms it once.
    const today = utcDay(0);
    const lostDelivering = await loseNextResponse(owner, "confirm_handoff_delivery");
    const statement = await fillDelivery(owner, 1, today);
    await statement.getByRole("button", { name: "Record delivery", exact: true }).click();
    await expect(formStatus(owner, "handoff-delivery-1")).toHaveText(formUnknown);
    const lostDelivery = lostDelivering();
    await reconnect(owner);
    await expect(formOpener(handoffRecord(owner, 1), "Record the delivery of export 1")).toHaveAttribute("aria-expanded", "true");
    await expect(deliveryForm(owner, 1).getByLabel("Delivered on", { exact: true })).toHaveValue(today);
    await expect(deliveryForm(owner, 1).getByRole("checkbox")).toBeChecked();
    await expect(formStatus(owner, "handoff-delivery-1")).toHaveText(formUnknown);
    await formFloor(owner, handoffRecord(owner, 1), "Record the delivery of export 1", "handoff-delivery-1");
    const delivered = handoffRead<Candidates>(owner, value => value.records[0]?.delivery !== null && value.records[0]?.delivery !== undefined);
    const posted = owner.waitForResponse(candidate => candidate.request().method() === "POST" && candidate.url().includes("confirm_handoff_delivery"));
    await submitForm<{ delivery: number }>(owner, deliveryForm(owner, 1), "Record the delivery of export 1", deliveryCommit);
    expect((await posted).request().postData()).toBe(lostDelivery.body);
    const records = (await delivered).value;
    expect(records.records.map(entry => [entry.export, entry.delivery?.delivery])).toEqual([[1, 1]]);
    await expect(handoffRecords(owner).locator("ol#handoff-records-list > li")).toHaveCount(1);

    // A conflict: the owner's generation is pinned at the first touch; the observer generates first, which the owner reads live; the owner's
    // submission is the shared conflict with the kind kept, and Read again on another area discards it.
    await goToArea(owner, "artifacts");
    await mainSettled(owner);
    const drafting = await fillGenerate(owner, "ux");
    await generateKind(observer, "story");
    await expect(artifactDraftOf(owner, "story", 1)).toBeVisible(live);
    await drafting.getByRole("button", { name: "Generate draft", exact: true }).click();
    await expect(generateStatus).toHaveText(formRejected(conflict));
    await expect(drafting.getByRole("combobox", { name: "Draft kind", exact: true })).toHaveValue("ux");
    await formFloor(owner, artifactPanel(owner), artifactForm, "artifact-generate");
    await goToArea(owner, "overview");
    const reread = artifactsRead<ArtifactsRead>(owner, value => value.drafts.some(draft => draft.kind === "Story"));
    await readAgainButton(owner).click();
    await reread;
    await goToArea(owner, "artifacts");
    await expect(generateStatus).toHaveCount(0);
    const restarted = await form(artifactPanel(owner), artifactForm);
    await expect(restarted.getByRole("combobox", { name: "Draft kind", exact: true })).toHaveValue("");

    // The consultant leaves a generation draft open and an export unknown, and is removed: the frame's one refusal screen, nothing of the topic.
    await openArtifacts<ArtifactsRead>(consultant, topic);
    const unsent = await fillGenerate(consultant, "epic");
    await expect(unsent.getByRole("combobox", { name: "Draft kind", exact: true })).toHaveValue("epic");
    await toHandoff(consultant, topic);
    const consultantTarget = `Review agent ${tag}`;
    const consultantPurpose = `Review the pilot plan ${tag}`;
    await choose(consultant, { target: consultantTarget, purpose: consultantPurpose, select: ["official-1"], confirm: ["official-1"] });
    expect((await previewedHandoff<Preview, PreviewRequest>(consultant)).value.exportable).toBe(true);
    const lostConsultant = await loseNextResponse(consultant, "export_handoff");
    await exportButton(consultant).click();
    await expect(exportStatus(consultant)).toHaveText(formUnknown);
    lostConsultant();
    run(["admin", "topic-member", "remove", "--topic", topic, "--actor-id", ownerId, "--member-handle", CONSULTANT]);
    const refusedHeading = consultant.getByRole("main").getByRole("heading", { name: "Topic unavailable", exact: true });
    await expect(refusedHeading).toBeVisible(cliLive);
    await expect(areaRoot(consultant, "artifacts")).toHaveCount(0);
    const secrets = [title, consultantTarget, consultantPurpose];
    await noLeaks(consultant, secrets);
    expect(await consultant.title()).not.toContain(title);
    await expect(workspaceNav(consultant)).not.toContainText(title);

    // On another page of the same account, every address of the topic is the same refusal screen, and the topic read answers as for a topic
    // that does not exist.
    const other = await consultant.context().newPage();
    try {
      const seen: string[] = [];
      for (const path of [routes.topic(topic), routes.evidence(topic), routes.understanding(topic), routes.decision(topic), routes.concepts(topic), routes.impact(topic), routes.artifacts(topic), routes.handoff(topic)]) {
        await other.goto(path);
        await expect(other.getByRole("main").getByRole("heading", { name: "Topic unavailable", exact: true })).toBeVisible();
        await noLeaks(other, secrets);
        seen.push(await other.getByRole("main").ariaSnapshot());
      }
      expect(new Set(seen).size).toBe(1);
      const refused = await refusedTopicRead(other, routes.artifacts(topic), topic);
      const nowhere = randomUUID();
      expect(await refusedTopicRead(other, routes.artifacts(nowhere), nowhere)).toBe(refused);
      expect(refused).not.toContain(topic);
    } finally {
      await other.close();
    }

    // Admitted again, the same page (the app layout and its kept commands live on) opens the topic through the home: no generation draft, no
    // execution area and no unknown line is left.
    const samePage = await markDocument(consultant);
    run(["admin", "topic-member", "admit", "--topic", topic, "--actor-id", ownerId, "--member-handle", CONSULTANT]);
    await workspaceNav(consultant).getByRole("link", { name: "Home", exact: true }).click();
    await homeReady(consultant);
    await consultant.getByRole("link", { name: title, exact: true }).click();
    await readyOverview(consultant);
    await goToArea(consultant, "artifacts");
    await readyArtifacts(consultant);
    await expect(formOpener(artifactPanel(consultant), artifactForm)).toHaveAttribute("aria-expanded", "false");
    await expect(formStatus(consultant, "artifact-generate")).toHaveCount(0);
    await toHandoff(consultant, topic);
    await expect(exportArea(consultant)).toHaveCount(0);
    await expect(exportStatus(consultant)).toHaveCount(0);
    await expect(handoffPanel(consultant).getByText(formUnknown, { exact: true })).toHaveCount(0);
    await samePage();
    // Positive fence: the consultant's unknown export was recorded once on the server, and the owner reads both exports.
    expect((await openHandoff<Candidates>(owner, topic)).value.records_total).toBe(2);
  } finally {
    await fixture.close();
  }
});
