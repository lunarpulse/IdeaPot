import { mkdtempSync, rmSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { randomUUID } from "node:crypto";
import { expect, test } from "@playwright/test";
import type { Browser, BrowserContext, Locator, Page } from "@playwright/test";
import {
  alsoShare, answeredSession, ask, askButton, askForm, askSession, chooseFacilitationMode, contextHeader, contextSummary, decodeJobFrames, endpointCommit,
  expectExperienceFloor, form, formOpener, formOutcome, jobCommit,
  formUnconfirmedEdited, formUnknown, goToArea, loseNextResponse, mainColumn, onlyIds, openEvidence, openOfficialView, openPrivatePanel, openPrivateTools, openSession,
  partialPerspectiveNotice, permissionPanel, permissionRow, privatePanel, privatePanelToggle, questionInput, recordAnchor, reloadWorkbench, remaining, seedTopic, shareItem,
  sharingOutcome, sharingPreview, signIn, submitForm, workbench, workbenchRoot, workspaceNav,
} from "./support";

const ownerPassword = process.env.TRACER_OWNER_PASSWORD;
const observerPassword = process.env.TRACER_OBSERVER_PASSWORD;
const consultantPassword = process.env.TRACER_CONSULTANT_PASSWORD;
if (!process.env.IDEAPOT_CLI || !ownerPassword || !observerPassword || !consultantPassword) throw new Error("Set IDEAPOT_CLI, TRACER_OWNER_PASSWORD, TRACER_OBSERVER_PASSWORD and TRACER_CONSULTANT_PASSWORD");

const OWNER = "tracer_owner";
const OBSERVER = "tracer_observer";
const CONSULTANT = "tracer_consultant";

// Exact catalog sentences (crates/web/src/i18n/en.rs).
const privateScope = "Private — other topic members do not see this until you choose to share it.";
const privateNotice = "This conversation is private to you. AI responses do not represent agreement or shared decisions.";
const noSession = "A private AI session has not been opened for this topic.";
const providerNotice = "Asking sends your questions and the claims, conditions and objections you can see to OpenAI under this topic's data-processing approval.";
const notSubmitted = "Not submitted: 1 field needs attention.";
const fromQuestions = "Opened from your private questions";
const fromInsights = "Opened from your insights and summaries";
const chooseRecipientLine = "Choose at least one recipient.";
const allCanAccess = "All recipients can access every input of the selected content.";
const blocked = "Sharing blocked — a recipient cannot access an input";

type Session = {
  session_id: string; remaining: number;
  turns: { turn_id: string; question: string; answer: { evidence: string[] } }[];
  insights: { insight_id: string; body: string }[];
  summaries: { summary_id: string }[];
};
/** The body the browser sends to `ask_topic_ai`. */
type AskBody = { request: { command_id: string; question: string } };

/** What an on-demand form draws as one unit: its opener beside its success sentence and the form's region, so the floor measures the opener too. */
const onDemandUnit = (page: Page, base: string) => page.locator(`#${base}-toggle`).locator("xpath=../..");
/** The panel's root, also while it is closed (hidden, so outside the accessibility tree and every role query). */
const panelRoot = (page: Page) => page.locator("#private-facilitator");
const panelHeading = (page: Page) => privatePanel(page).getByRole("heading", { level: 2, name: "Private AI facilitation", exact: true });
const turnOf = (session: Session, question: string) => session.turns.filter(turn => turn.question === question).at(-1)!;

/** One topic owned by tracer_owner with tracer_observer as member, processing approved; members sign in and open its evidence and claims area. */
async function open(browser: Browser, label: string, viewport?: { width: number; height: number }, members: string[] = [OBSERVER]) {
  const directory = mkdtempSync(join(tmpdir(), `ideapot-assistance-${label}-`));
  const contexts: BrowserContext[] = [];
  const close = async () => { await Promise.all(contexts.map(context => context.close())); rmSync(directory, { recursive: true, force: true }); };
  try {
    const unique = randomUUID();
    const topic = seedTopic(directory, `assistance-${label}-${unique}`, {
      owner: OWNER, title: `Assistance panel ${label} ${unique}`, purpose: `Ask privately beside the topic ${unique}`, members, related: [],
    });
    const member = async (handle: string, password: string) => {
      const context = await browser.newContext(viewport ? { viewport } : {});
      contexts.push(context);
      const page = await context.newPage();
      await signIn(page, handle, password);
      await openEvidence(page, topic);
      return page;
    };
    return { directory, unique, topic, member, close };
  } catch (error) {
    await close();
    throw error;
  }
}

/** Counts the POSTs `page` sends to `endpoint` from now on. */
function countPosts(page: Page, endpoint: string): () => number {
  let posts = 0;
  page.on("request", request => { if (request.method() === "POST" && request.url().includes(endpoint)) posts += 1; });
  return () => posts;
}

async function remainingCount(page: Page): Promise<number> {
  return Number((await remaining(page).innerText()).match(/\d+$/)![0]);
}

/** The page's markup, accessibility tree and title name no record by its identifier: only the topic's id (and the test's marker) is there. */
async function onlyTopicId(page: Page, unique: string, topic: string) {
  for (const surface of [await page.content(), await page.locator("body").ariaSnapshot(), await page.title()]) onlyIds(surface, unique, [topic]);
}

/** The same for one part of the page: its markup and its accessibility tree. */
async function onlyTopicIdIn(scope: Locator, unique: string, topic: string) {
  for (const surface of [await scope.evaluate(element => element.outerHTML), await scope.ariaSnapshot()]) onlyIds(surface, unique, [topic]);
}

/** Chooses `handle` as a recipient in the open preview (recipients chosen earlier stay chosen). */
async function chooseRecipient(preview: Locator, handle: string) {
  await expect(permissionPanel(preview)).toBeVisible();
  await preview.getByRole("checkbox", { name: handle, exact: true }).setChecked(true);
}

test("the private panel opens beside the topic, answers there and leads to the sharing preview and back", async ({ browser }) => {
  test.setTimeout(180_000);
  const fixture = await open(browser, "beside", { width: 1440, height: 900 });
  try {
    const page = await fixture.member(OWNER, ownerPassword!);
    const toggle = privatePanelToggle(page);

    // A page load starts with the panel closed: hidden, its contents outside the accessibility tree.
    await expect(toggle).toHaveAttribute("aria-expanded", "false");
    await expect(toggle).toHaveAttribute("aria-controls", "private-facilitator");
    await expect(panelRoot(page)).toBeHidden();
    await expect(privatePanel(page)).toHaveCount(0);

    // Opening moves the focus to the panel's heading; the panel is a column beside the area, not over it.
    await toggle.click();
    await expect(toggle).toHaveAttribute("aria-expanded", "true");
    await expect(panelHeading(page)).toBeFocused();
    await expect(contextSummary(page)).toBeVisible();
    const panelBox = (await privatePanel(page).boundingBox())!;
    const columnBox = (await mainColumn(page).boundingBox())!;
    expect(panelBox.x).toBeGreaterThanOrEqual(columnBox.x + columnBox.width - 0.5);
    expect(Math.abs(panelBox.width - 360)).toBeLessThanOrEqual(1);
    await expect(privatePanel(page).getByText(privateScope, { exact: true })).toBeVisible();
    await expect(privatePanel(page).getByText(privateNotice, { exact: true })).toBeVisible();

    // No session yet: a question can be drafted and asked at once (asking opens the session); the provider sentence stands right above
    // `Ask privately`, and the way to open the session alone waits behind `More private tools`, closed.
    const openButton = privatePanel(page).getByRole("button", { name: "Open private session", exact: true });
    await expect(askButton(page)).toBeEnabled();
    await expect(askButton(page)).not.toHaveAttribute("aria-disabled");
    await expect(privatePanel(page).getByText(providerNotice, { exact: true })).toBeVisible();
    await expect(privatePanel(page).getByText(noSession, { exact: true })).toBeHidden();
    await expect(openButton).toHaveCount(0);
    await openPrivateTools(page);
    await expect(privatePanel(page).getByText(noSession, { exact: true })).toBeVisible();
    const close = privatePanel(page).getByRole("button", { name: "Close private questions", exact: true });
    await expectExperienceFloor(privatePanel(page), { present: [openButton, askButton(page), close] });

    await openSession(page, "always");
    const budget = await remainingCount(page);
    expect(budget).toBeGreaterThanOrEqual(3);
    await expectExperienceFloor(privatePanel(page), { present: [askButton(page), questionInput(page), close] });

    // An empty question is refused in the browser: one problem, on the field, which takes the focus; nothing is sent.
    const asks = countPosts(page, "ask_topic_ai");
    await askButton(page).click();
    await expect(askForm(page).getByRole("alert")).toHaveText(notSubmitted);
    await expect(questionInput(page)).toBeFocused();
    await expect(questionInput(page)).toHaveAttribute("aria-invalid", "true");
    await expect(page.locator("#private-ai-question-error")).toHaveText("Question is required");
    expect(asks()).toBe(0);
    await expectExperienceFloor(privatePanel(page), { present: [askButton(page), questionInput(page)] });

    // A confirmed question lands on its Q&A turn, named by its anchor (never by its identifier).
    const first = `Which evidence is still missing ${fixture.unique}?`;
    const asked = (await ask<Session>(page, first)).session;
    expect(asked.remaining).toBe(budget - 1);
    await expect(remaining(page)).toHaveText(`Remaining questions: ${budget - 1}`);
    await expect(page.locator(`#${recordAnchor("qa", turnOf(asked, first).turn_id)}`)).toBeFocused();

    // Under the official view the panel stays, and a confirmed question lands at once on its turn.
    await openOfficialView(page);
    await expect(privatePanel(page)).toBeVisible();
    const second = `What would change the decision ${fixture.unique}?`;
    const again = (await ask<Session>(page, second)).session;
    await expect(page.locator(`#${recordAnchor("qa", turnOf(again, second).turn_id)}`)).toBeFocused();
    await expect(remaining(page)).toHaveText(`Remaining questions: ${budget - 2}`);
    const exploration = contextHeader(page).getByRole("button", { name: "Exploration view", exact: true });
    await exploration.click();
    await expect(exploration).toHaveAttribute("aria-pressed", "true");

    // A direct share previews that one Q&A inside its turn in the panel, never at the head of the main column; the draft and the panel stay,
    // and the other Q&A is only offered to add (`Also share`), unchecked.
    const draft = `A third question kept as a draft ${fixture.unique}`;
    await questionInput(page).fill(draft);
    const shareFirst = shareItem(privatePanel(page), "Share Q&A 1");
    const firstTurn = page.locator(`#${recordAnchor("qa", turnOf(asked, first).turn_id)}`);
    const preview = sharingPreview(page);
    const selectFirst = privatePanel(page).getByRole("checkbox", { name: "Select Q&A 1 for sharing", exact: true });
    const previewShown = async () => {
      await expect(sharingPreview(firstTurn)).toBeVisible();
      await expect(sharingPreview(mainColumn(page))).toHaveCount(0);
      await expect(preview.getByRole("heading", { name: "Review before sharing", exact: true })).toBeFocused();
      await expect(preview.getByText(fromQuestions, { exact: true })).toBeVisible();
      await expect(preview.getByRole("article")).toHaveCount(1);
      await expect(preview.getByRole("article")).toContainText(first);
      await expect(preview).not.toContainText(second);
      await expect(alsoShare(preview, "Select Q&A 2 for sharing")).not.toBeChecked();
      await expect(selectFirst).toHaveCount(0);
      await expect(toggle).toHaveAttribute("aria-expanded", "true");
      await expect(questionInput(page)).toHaveValue(draft);
    };
    const previewClosed = async () => {
      await expect(preview).toHaveCount(0);
      await expect(shareFirst).toBeFocused();
      await expect(questionInput(page)).toHaveValue(draft);
      await expect(privatePanel(page).getByRole("checkbox", { name: /for sharing$/ })).toHaveCount(0);
      await expect(privatePanel(page)).toBeVisible();
    };
    await shareFirst.click();
    await previewShown();
    const turnBox = (await firstTurn.boundingBox())!;
    const previewBox = (await preview.boundingBox())!;
    expect(previewBox.x).toBeGreaterThanOrEqual(turnBox.x - 0.5);
    expect(previewBox.x + previewBox.width).toBeLessThanOrEqual(turnBox.x + turnBox.width + 0.5);
    await expect(workbenchRoot(page)).toBeVisible();
    await expect(workspaceNav(page)).toBeVisible();
    await preview.getByRole("button", { name: "Cancel", exact: true }).click();
    await previewClosed();
    await shareFirst.click();
    await previewShown();
    await page.keyboard.press("Escape");
    await previewClosed();

    // An area move keeps the panel open with its draft; closing it returns the focus to the header's button.
    await goToArea(page, "decision");
    await expect(toggle).toHaveAttribute("aria-expanded", "true");
    await expect(privatePanel(page)).toBeVisible();
    await expect(questionInput(page)).toHaveValue(draft);
    await close.click();
    await expect(toggle).toBeFocused();
    await expect(toggle).toHaveAttribute("aria-expanded", "false");
    await expect(panelRoot(page)).toBeHidden();
    await onlyTopicId(page, fixture.unique, fixture.topic);
  } finally {
    await fixture.close();
  }
});

test("another member sees nothing of the panel and receives only what the preview shared", async ({ browser }) => {
  test.setTimeout(180_000);
  const fixture = await open(browser, "observer");
  try {
    const owner = await fixture.member(OWNER, ownerPassword!);
    await openSession(owner, "always");
    const first = `Which pilot evidence should the team read ${fixture.unique}?`;
    const second = `What does the owner privately doubt ${fixture.unique}?`;
    await chooseFacilitationMode(owner, "clarification");
    await ask<Session>(owner, first);
    const { session } = await ask<Session>(owner, second);
    expect(session.turns).toHaveLength(2);
    const markers = session.turns.map(turn => turn.answer.evidence.find(value => /^Synthetic answer marker [0-9a-f]{16}$/.test(value))!);
    expect(markers.every(Boolean) && new Set(markers).size === 2, "each answer has its own marker").toBe(true);
    await expect(privatePanel(owner).getByText("Facilitation mode: Clarification", { exact: true })).toBeVisible();

    // The observer's own panel holds no session; nothing of the owner's is on any of the observer's four screens.
    const observer = await fixture.member(OBSERVER, observerPassword!);
    await openPrivateTools(observer);
    await expect(privatePanel(observer).getByText(noSession, { exact: true })).toBeVisible();
    await expect(privatePanel(observer).getByRole("button", { name: "Open private session", exact: true })).toBeVisible();
    await expect(privatePanel(observer).getByRole("article")).toHaveCount(0);
    // Each owner answer carries its own marker: it is on the owner's page (positive control) and on none of the observer's.
    for (const marker of markers) await expect(privatePanel(owner).getByText(marker, { exact: true })).toBeVisible();
    for (const area of ["overview", "understanding", "decision", "evidence"] as const) {
      await goToArea(observer, area);
      for (const surface of [await observer.content(), await observer.locator("body").ariaSnapshot(), await observer.title()]) {
        for (const secret of [first, second, session.session_id, ...markers]) expect(surface).not.toContain(secret);
      }
    }

    // The owner's preview names the scope and the permission, offers the members unchosen and says why Share waits.
    const shareFirst = shareItem(privatePanel(owner), "Share Q&A 1");
    await shareFirst.click();
    const preview = sharingPreview(owner);
    await expect(permissionPanel(preview)).toBeVisible();
    await expect(permissionRow(preview, "Scope")).toHaveText("This topic");
    await expect(permissionRow(preview, "Permission")).toHaveText("Read");
    await expect(preview.getByText("Not shared: 1 private Q&A turn you did not select.", { exact: true })).toBeVisible();
    const recipient = preview.getByRole("checkbox", { name: OBSERVER, exact: true });
    await expect(recipient).not.toBeChecked();
    await expect(preview.getByRole("checkbox", { checked: true })).toHaveCount(0);
    const share = preview.getByRole("button", { name: "Share", exact: true });
    await expect(preview.getByText(chooseRecipientLine, { exact: true })).toBeVisible();
    await expect(share).toHaveAttribute("aria-disabled", "true");
    await expect(share).toHaveAttribute("aria-describedby", "sharing-reason");
    await recipient.check();
    await expect(preview.getByText(allCanAccess, { exact: true })).toBeVisible();
    await expect(share).not.toHaveAttribute("aria-disabled");
    await expectExperienceFloor(preview, { present: [share, recipient, preview.getByRole("button", { name: "Cancel", exact: true })] });

    // Shared: the preview closes, the line at the head of the main column says so and the focus returns to the Q&A's share.
    const shared = owner.waitForResponse(response => response.request().method() === "POST" && response.url().includes("share_selected_items"));
    await share.click();
    expect((await shared).ok()).toBe(true);
    await expect(sharingOutcome(owner).and(owner.getByRole("status"))).toHaveText("Shared.");
    await expect(preview).toHaveCount(0);
    await expect(shareFirst).toBeFocused();

    // The observer receives that one Q&A: not the other one and no private facilitation mode.
    await goToArea(observer, "evidence");
    await reloadWorkbench(observer);
    const received = observer.getByRole("region", { name: "Shared with you", exact: true });
    await expect(received.getByRole("article")).toHaveCount(1);
    await expect(received.getByRole("article")).toContainText(first);
    await expect(received).not.toContainText(second);
    // The model's own evidence line (lowercase) is shared answer content; the private mode label of the owner's panel is not shared.
    await expect(received.getByText("Facilitation mode: clarification", { exact: true })).toHaveCount(1);
    await expect(received.getByText("Facilitation mode: Clarification", { exact: true })).toHaveCount(0);
    await expect(observer.getByText("Facilitation mode: Clarification", { exact: true })).toHaveCount(0);
    for (const surface of [await observer.content(), await observer.locator("body").ariaSnapshot()]) {
      for (const secret of [second, session.session_id]) expect(surface).not.toContain(secret);
    }
    // The owner's own share and the observer's received one are on the pages now: neither names a record by its identifier.
    await openPrivatePanel(owner);
    await expect(privatePanel(owner).getByRole("region", { name: "Your shares", exact: true }).getByRole("listitem")).toHaveCount(1);
    await onlyTopicId(owner, fixture.unique, fixture.topic);
    await onlyTopicId(observer, fixture.unique, fixture.topic);
  } finally {
    await fixture.close();
  }
});

test("at 390px the panel stacks after the area and every action stays reachable", async ({ browser }) => {
  test.setTimeout(180_000);
  const fixture = await open(browser, "narrow", { width: 390, height: 844 });
  try {
    const page = await fixture.member(OWNER, ownerPassword!);
    const toggle = privatePanelToggle(page);
    await expect(toggle).toHaveAttribute("aria-expanded", "false");
    await toggle.click();
    await expect(toggle).toHaveAttribute("aria-expanded", "true");
    await expect(panelHeading(page)).toBeFocused();

    // Too narrow for two columns: the panel comes after the main column, as wide as it, over nothing.
    const panelBox = (await privatePanel(page).boundingBox())!;
    const columnBox = (await mainColumn(page).boundingBox())!;
    expect(panelBox.y).toBeGreaterThanOrEqual(columnBox.y + columnBox.height - 0.5);
    expect(Math.abs(panelBox.width - columnBox.width)).toBeLessThanOrEqual(1);

    await openSession(page, "always");
    const question = `Is the narrow layout complete ${fixture.unique}?`;
    const { session } = await ask<Session>(page, question);
    await expect(page.locator(`#${recordAnchor("qa", turnOf(session, question).turn_id)}`)).toBeFocused();
    await expectExperienceFloor(privatePanel(page), { present: [askButton(page), questionInput(page)] });

    // The preview opens inside the Q&A's turn in the stacked panel, never at the head of the main column; Back to edit returns to the Q&A's
    // share with the panel as it was.
    const shareFirst = shareItem(privatePanel(page), "Share Q&A 1");
    await shareFirst.click();
    const turn = page.locator(`#${recordAnchor("qa", turnOf(session, question).turn_id)}`);
    const preview = sharingPreview(page);
    await expect(sharingPreview(turn)).toBeVisible();
    await expect(sharingPreview(mainColumn(page))).toHaveCount(0);
    await expect(preview.getByRole("heading", { name: "Review before sharing", exact: true })).toBeFocused();
    await expect(preview.getByText(fromQuestions, { exact: true })).toBeVisible();
    const previewBox = (await preview.boundingBox())!;
    const panel = (await privatePanel(page).boundingBox())!;
    expect(previewBox.y).toBeGreaterThanOrEqual((await workbenchRoot(page).boundingBox())!.y);
    expect(previewBox.x).toBeGreaterThanOrEqual(panel.x - 0.5);
    expect(previewBox.x + previewBox.width).toBeLessThanOrEqual(panel.x + panel.width + 0.5);
    await expectExperienceFloor(preview, { present: [preview.getByRole("button", { name: "Back to edit", exact: true }), preview.getByRole("button", { name: "Cancel", exact: true })] });
    await preview.getByRole("button", { name: "Back to edit", exact: true }).click();
    await expect(preview).toHaveCount(0);
    await expect(shareFirst).toBeFocused();
    await expect(toggle).toHaveAttribute("aria-expanded", "true");
    await expect(privatePanel(page).getByRole("article")).toHaveCount(1);

    // At 1280px the area cannot keep its width beside the panel and the navigation: the navigation folds behind its toggle first, and the
    // panel stands beside the area at its own width, over nothing.
    await page.setViewportSize({ width: 1280, height: 900 });
    await expect(page.getByRole("button", { name: "Open navigation", exact: true })).toBeVisible();
    await expect(workspaceNav(page)).toBeHidden();
    await expect.poll(async () => Math.abs((await privatePanel(page).boundingBox())!.width - 360)).toBeLessThanOrEqual(1);
    const beside = (await privatePanel(page).boundingBox())!;
    const area = (await mainColumn(page).boundingBox())!;
    expect(beside.x).toBeGreaterThanOrEqual(area.x + area.width - 0.5);
    expect(beside.y).toBeLessThan(area.y + area.height);
    // Sticky and capped at the window's height (12.33: the page scrolls, the screen is no box to cap it).
    expect(beside.height).toBeLessThanOrEqual(900 + 0.5);
    // Closing the panel gives the navigation its place back.
    await privatePanel(page).getByRole("button", { name: "Close private questions", exact: true }).click();
    await expect(toggle).toHaveAttribute("aria-expanded", "false");
    await expect(workspaceNav(page)).toBeVisible();
    // Opened again at 1280px (the panel's own scroll no longer at the Q&A the focus came back to), it folds the navigation again and
    // `Ask privately` is in view beside the area.
    await toggle.click();
    await expect(toggle).toHaveAttribute("aria-expanded", "true");
    await expect(panelHeading(page)).toBeFocused();
    await expect(workspaceNav(page)).toBeHidden();
    const reopened = (await privatePanel(page).boundingBox())!;
    const reopenedArea = (await mainColumn(page).boundingBox())!;
    expect(Math.abs(reopened.width - 360)).toBeLessThanOrEqual(1);
    expect(reopened.x).toBeGreaterThanOrEqual(reopenedArea.x + reopenedArea.width - 0.5);
    expect(reopened.y).toBeLessThan(reopenedArea.y + reopenedArea.height);
    expect(reopened.height).toBeLessThanOrEqual(900 + 0.5);
    await expect(askButton(page)).toBeInViewport();
    // And closing it again gives the navigation its place back.
    await privatePanel(page).getByRole("button", { name: "Close private questions", exact: true }).click();
    await expect(toggle).toHaveAttribute("aria-expanded", "false");
    await expect(workspaceNav(page)).toBeVisible();
  } finally {
    await fixture.close();
  }
});

test("insight and summary forms follow the conventions and a lost question is confirmed once", async ({ browser }) => {
  test.setTimeout(240_000);
  const fixture = await open(browser, "forms", undefined, [OBSERVER, CONSULTANT]);
  try {
    // An Only-me note of the consultant, shared with the owner only: the owner's summary uses it, so widening that summary to the observer
    // (who cannot read it, and is not its owner) is blocked. (The owner's own note would not block: an owner may share their own derivative.)
    const notesTitle = `Consultant's private notes ${fixture.unique}`;
    workbench(fixture.directory, fixture.topic, CONSULTANT, {
      RegisterMaterial: { filename: "private-notes.md", title: notesTitle, body: `# Private notes ${fixture.unique}`, audience: "Only me", original_location: null, source_revision: null, authored_at_micros: null },
    });
    const consultant = await fixture.member(CONSULTANT, consultantPassword!);
    await shareItem(consultant.getByRole("region", { name: "Materials", exact: true }), "Share").click();
    const notesPreview = sharingPreview(consultant);
    await chooseRecipient(notesPreview, OWNER);
    await notesPreview.getByRole("button", { name: "Share", exact: true }).click();
    await expect(sharingOutcome(consultant).and(consultant.getByRole("status"))).toHaveText("Shared.");
    const page = await fixture.member(OWNER, ownerPassword!);
    await openSession(page, "always");
    const question = `What does the pilot leave open ${fixture.unique}?`;
    const asked = (await ask<Session>(page, question)).session;

    // Insight: an empty insight is refused on its field and nothing is sent; a saved one closes the form and lands on the new insight.
    const insights = countPosts(page, "save_private_insight");
    const insightForm = await form(page, "Save insight");
    const insightField = insightForm.getByRole("textbox", { name: "Insight", exact: true });
    await insightForm.getByRole("button", { name: "Save insight", exact: true }).click();
    await expect(insightForm.getByRole("alert")).toHaveText(notSubmitted);
    await expect(insightField).toHaveAttribute("aria-invalid", "true");
    await expect(insightField).toBeFocused();
    await expect(insightForm.getByText("Insight is required", { exact: true })).toBeVisible();
    expect(insights()).toBe(0);
    await expectExperienceFloor(onDemandUnit(page, "private-insight"), { present: [insightForm.getByRole("button", { name: "Save insight", exact: true }), formOpener(page, "Save insight")] });
    const insight = `The pilot leaves the cost owner open ${fixture.unique}`;
    await insightField.fill(insight);
    const saved = await submitForm<Session>(page, insightForm, "Save insight", endpointCommit("save_private_insight"));
    expect(insights()).toBe(1);
    await expect(formOutcome(page, "private-insight")).toHaveText("Insight saved.");
    const insightItem = page.locator(`#${recordAnchor("insight", saved.insights.filter(item => item.body === insight).at(-1)!.insight_id)}`);
    await expect(insightItem.getByRole("heading", { name: "Insight 1", exact: true })).toBeVisible();
    await expect(insightItem).toContainText(insight);
    await expect(insightItem).toBeFocused();

    // Its direct share opens the preview of that insight alone; Cancel returns to it.
    const shareInsight = shareItem(privatePanel(page), "Share insight 1");
    await shareInsight.click();
    const preview = sharingPreview(page);
    await expect(preview.getByRole("heading", { name: "Review before sharing", exact: true })).toBeFocused();
    await expect(preview.getByText(fromInsights, { exact: true })).toBeVisible();
    await expect(preview.getByRole("article")).toHaveCount(1);
    await expect(preview.getByRole("article")).toContainText(insight);
    await chooseRecipient(preview, OBSERVER);
    await expect(preview.getByText(allCanAccess, { exact: true })).toBeVisible();
    await onlyTopicIdIn(preview, fixture.unique, fixture.topic);
    await expectExperienceFloor(preview, { present: [preview.getByRole("button", { name: "Share", exact: true }), preview.getByRole("button", { name: "Cancel", exact: true })] });
    await preview.getByRole("button", { name: "Cancel", exact: true }).click();
    await expect(preview).toHaveCount(0);
    await expect(shareInsight).toBeFocused();

    // Summary: no Q&A chosen is refused on its group, whose first box takes the focus; nothing is sent.
    const summaries = countPosts(page, "generate_sharing_summary");
    const summaryForm = await form(page, "Generate summary");
    const turns = summaryForm.getByRole("group", { name: "Q&A to summarize", exact: true });
    await summaryForm.getByRole("button", { name: "Generate summary", exact: true }).click();
    await expect(summaryForm.getByRole("alert").filter({ hasText: /^Not submitted: 1 field needs attention\.$/ })).toBeVisible();
    await expect(turns).toContainText("Choose at least one Q&A to summarize");
    await expect(turns.getByRole("checkbox", { name: "Include Q&A 1", exact: true })).toBeFocused();
    expect(summaries()).toBe(0);
    await expectExperienceFloor(onDemandUnit(page, "sharing-summary"), { present: [summaryForm.getByRole("button", { name: "Generate summary", exact: true }), formOpener(page, "Generate summary")] });
    await turns.getByRole("checkbox", { name: "Include Q&A 1", exact: true }).check();
    await summaryForm.getByRole("checkbox", { name: `Attach material: ${notesTitle}`, exact: true }).check();
    const generated = await submitForm<Session>(page, summaryForm, "Generate summary", jobCommit("generate_sharing_summary"));
    expect(summaries()).toBe(1);
    await expect(formOutcome(page, "sharing-summary")).toHaveText("Summary generated.");
    const summaryAnchor = recordAnchor("summary", generated.summaries.at(-1)!.summary_id);
    const summaryItem = page.locator(`#${summaryAnchor}`);
    await expect(summaryItem.getByRole("heading", { name: "AI summary 1", exact: true })).toBeVisible();
    await expect(summaryItem).toBeFocused();
    // A missing perspective, when the summary has one, is the first thing after its heading.
    const missing = partialPerspectiveNotice(summaryItem);
    if (await missing.count()) expect(await missing.evaluate(element => element.previousElementSibling?.textContent)).toBe("AI summary 1");

    // The summary widened to someone who cannot read one of its inputs: the preview says why and Share stays held.
    const shareSummary = shareItem(privatePanel(page), "Share summary 1");
    await shareSummary.click();
    await expect(preview.getByText(fromInsights, { exact: true })).toBeVisible();
    await chooseRecipient(preview, OBSERVER);
    await expect(preview.getByText(blocked, { exact: true })).toBeVisible();
    const share = preview.getByRole("button", { name: "Share", exact: true });
    await expect(share).toHaveAttribute("aria-disabled", "true");
    await expect(share).toHaveAttribute("aria-describedby", "sharing-reason");
    const remove = preview.getByRole("button", { name: `Remove ${OBSERVER} from recipients`, exact: true });
    await expectExperienceFloor(preview, { present: [share, remove, preview.getByRole("button", { name: "Cancel", exact: true })] });
    await onlyTopicIdIn(preview, fixture.unique, fixture.topic);
    await preview.getByRole("button", { name: "Cancel", exact: true }).click();
    await expect(preview).toHaveCount(0);
    await expect(shareSummary).toBeFocused();

    // A question whose response is lost: the line says so and the draft stays, also across an area move.
    const lostQuestion = `What is the riskiest assumption ${fixture.unique}?`;
    const lost = await loseNextResponse(page, "ask_topic_ai");
    const asks = countPosts(page, "ask_topic_ai");
    await questionInput(page).fill(lostQuestion);
    await askButton(page).click();
    await expect(askForm(page).getByRole("alert")).toHaveText(formUnknown);
    await expect(questionInput(page)).toHaveValue(lostQuestion);
    const lostRequest: AskBody = JSON.parse(lost().body);
    const lostSession = answeredSession<Session>(decodeJobFrames(lost().bytes));
    expect(lostRequest.request.question).toBe(lostQuestion);
    expect(asks()).toBe(1);
    await goToArea(page, "overview");
    await goToArea(page, "evidence");
    await expect(askForm(page).getByRole("alert")).toHaveText(formUnknown);
    await expect(questionInput(page)).toHaveValue(lostQuestion);

    // A changed question is not sent while the earlier one is unconfirmed.
    await questionInput(page).fill(`${lostQuestion} (edited)`);
    await askButton(page).click();
    await expect(askForm(page).getByRole("alert")).toHaveText(formUnconfirmedEdited);
    expect(asks()).toBe(1);

    // Back to the unchanged question: the same command confirms it, and the session gained exactly one turn.
    await questionInput(page).fill(lostQuestion);
    const [confirmed] = await Promise.all([
      page.waitForResponse(response => response.request().method() === "POST" && response.url().includes("ask_topic_ai")),
      askButton(page).click(),
    ]);
    expect(confirmed.ok()).toBe(true);
    expect(asks()).toBe(2);
    const resent: AskBody = confirmed.request().postDataJSON();
    expect(resent.request.command_id).toBe(lostRequest.request.command_id);
    expect(resent.request.question).toBe(lostQuestion);
    const confirmedSession = await askSession<Session>(page, confirmed);
    expect(confirmedSession.turns).toHaveLength(asked.turns.length + 1);
    expect(confirmedSession.turns.filter(turn => turn.question === lostQuestion)).toHaveLength(1);
    expect(confirmedSession.remaining).toBe(lostSession.remaining);
    await expect(questionInput(page)).toHaveValue("");
    await expect(privatePanel(page).getByRole("article")).toHaveCount(2);
    await expect(remaining(page)).toHaveText(`Remaining questions: ${confirmedSession.remaining}`);
    await expect(page.locator(`#${recordAnchor("qa", turnOf(confirmedSession, lostQuestion).turn_id)}`)).toBeFocused();
    // After the insight, the summary, the questions and the lost-ask confirmation: the panel names no record by its identifier.
    await expect(insightItem).toBeVisible();
    await expect(summaryItem).toBeVisible();
    await onlyTopicIdIn(privatePanel(page), fixture.unique, fixture.topic);
    expect(() => onlyIds(`panel-${randomUUID()}`, fixture.unique, [fixture.topic]), "positive control: the scan finds an identifier").toThrow();
  } finally {
    await fixture.close();
  }
});
