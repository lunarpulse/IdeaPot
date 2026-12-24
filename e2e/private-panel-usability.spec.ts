import { mkdtempSync, rmSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { randomUUID } from "node:crypto";
import { expect, test } from "@playwright/test";
import type { Browser, BrowserContext, Page } from "@playwright/test";
import {
  answerMarker, ask, askButton, askSession, countedActions, endpointCommit, form, mainColumn, noLeaks, openEvidence, openPrivatePanel, openSession, ownCursor,
  permissionPanel, privatePanel, privatePanelToggle, questionInput, ready, recordAnchor, registerMaterial, remaining, reportTask, seedTopic,
  shareItem, sharingFailure, sharingOutcome, sharingPreview, sharingReason, showKorean, signIn, submitForm, visibleControls, workbench, workbenchRoot,
  workspaceNav,
} from "./support";

const OWNER = "tracer_owner";
const OBSERVER = "tracer_observer";
const CONSULTANT = "tracer_consultant";
const passwords: Record<string, string | undefined> = {
  [OWNER]: process.env.TRACER_OWNER_PASSWORD, [OBSERVER]: process.env.TRACER_OBSERVER_PASSWORD, [CONSULTANT]: process.env.TRACER_CONSULTANT_PASSWORD,
};
const questionLimit = Number(process.env.IDEAPOT_QUESTION_LIMIT ?? "10");
if (!process.env.IDEAPOT_CLI || Object.values(passwords).some(value => !value)) throw new Error("Set IDEAPOT_CLI and all three TRACER account passwords");
if (!Number.isSafeInteger(questionLimit) || questionLimit < 1) throw new Error("IDEAPOT_QUESTION_LIMIT must be a positive integer");

// The window the agent usability pass used (A2), and the sentences the panel says (crates/web/src/i18n/en.rs).
const viewport = { width: 1280, height: 900 };
const questionHint = "Other members see it only if you share it.";
const providerNotice = "Asking sends your questions and the claims, conditions and objections you can see to OpenAI under this topic's data-processing approval.";
const allCanAccess = "All recipients can access every input of the selected content.";
const previewUpdating = "The topic changed; this preview is being updated before you can share.";
const previewPressChanged = "The preview changed while you pressed Share, so nothing was shared. Review the updated preview and press Share again.";
const unconfirmed = "Sharing could not be confirmed. Your selections are retained; retry to confirm the same request.";
// Report-only targets (the ticket's verify reading): a question and a share each in at most 3 actions, at most 6 controls on opening the panel.
const actionTarget = 3;
const controlTarget = 6;

type Session = {
  session_id: string; remaining: number;
  turns: { turn_id: string; question: string; answer: { evidence: string[] } }[];
  insights: { insight_id: string; body: string }[];
};

/** One topic owned by tracer_owner with tracer_observer and tracer_consultant as members, processing approved; `member` signs in at 1280×900 and opens its evidence and claims area. */
async function open(browser: Browser, label: string) {
  const directory = mkdtempSync(join(tmpdir(), `ideapot-panel-usability-${label}-`));
  const contexts: BrowserContext[] = [];
  const close = async () => { await Promise.all(contexts.map(context => context.close())); rmSync(directory, { recursive: true, force: true }); };
  try {
    const unique = randomUUID();
    const topic = seedTopic(directory, `panel-usability-${label}-${unique}`, {
      owner: OWNER, title: `Private panel usability ${label} ${unique}`, purpose: `Ask and share privately ${unique}`, members: [OBSERVER, CONSULTANT], related: [],
    });
    const member = async (handle: string) => {
      const context = await browser.newContext({ viewport });
      contexts.push(context);
      const page = await context.newPage();
      await signIn(page, handle, passwords[handle]!);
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

/** Saves a private insight through `More private tools` (preparation: not a counted action); returns the session it answered with. */
async function saveInsight(page: Page, body: string): Promise<Session> {
  const insightForm = await form(page, "Save insight");
  await insightForm.getByRole("textbox", { name: "Insight", exact: true }).fill(body);
  return submitForm<Session>(page, insightForm, "Save insight", endpointCommit("save_private_insight"));
}

test("a new member asks and shares in three actions each, with the provider notice in view, and nobody else sees the panel", async ({ browser }, testInfo) => {
  test.setTimeout(240_000);
  const fixture = await open(browser, "paths");
  try {
    // The asker's own Only-me material: on the asker's page, on no one else's.
    const onlyMeTitle = `Asker's private notes ${fixture.unique}`;
    registerMaterial(fixture.directory, fixture.topic, CONSULTANT, { filename: "asker-notes.md", title: onlyMeTitle, body: `# Notes ${fixture.unique}`, audience: "Only me" });
    const page = await fixture.member(CONSULTANT);
    const opens = countPosts(page, "open_topic_ai_session");
    const asks = countPosts(page, "ask_topic_ai");

    // Asking, from the area screen with the panel closed and no session.
    const asking = countedActions();
    await expect(workspaceNav(page)).toBeVisible();
    await asking.act(() => privatePanelToggle(page).click());
    await expect(privatePanelToggle(page)).toHaveAttribute("aria-expanded", "true");
    await expect(privatePanel(page).getByRole("heading", { level: 2, name: "Private AI facilitation", exact: true })).toBeFocused();
    // 1280px: the navigation folds behind its toggle first, so the panel stands beside the area, over nothing, inside the visible screen.
    await expect(workspaceNav(page)).toBeHidden();
    await expect(page.getByRole("button", { name: "Open navigation", exact: true })).toBeVisible();
    const panelBox = (await privatePanel(page).boundingBox())!;
    const columnBox = (await mainColumn(page).boundingBox())!;
    expect(panelBox.x).toBeGreaterThanOrEqual(columnBox.x + columnBox.width - 0.5);
    expect(Math.abs(panelBox.width - 360)).toBeLessThanOrEqual(1);
    // The panel is sticky and capped at the window's height (12.33: the page scrolls, there is no screen box to cap it): it is never taller than the window.
    expect(panelBox.y).toBeGreaterThanOrEqual(0);
    expect(panelBox.height).toBeLessThanOrEqual(viewport.height + 0.5);
    await expect(askButton(page)).toBeInViewport();
    await reportTask(testInfo, {
      task: "controls-new", controls: await visibleControls(privatePanel(page)), target: controlTarget,
      context: { member: "new", session: "none", records: 0 }, viewport: "1280x900",
    });

    const question = `Which evidence would settle the pilot ${fixture.unique}?`;
    await asking.act(() => questionInput(page).fill(question));
    // The provider sentence stands right above the action, always shown, and describes the question with its hint.
    await expect(privatePanel(page).getByText(providerNotice, { exact: true })).toBeVisible();
    await expect(questionInput(page)).toHaveAccessibleDescription(`${questionHint} ${providerNotice}`);
    await expect(askButton(page)).toBeEnabled();
    await expect(askButton(page)).not.toHaveAttribute("aria-disabled");
    const answered = page.waitForResponse(response => response.request().method() === "POST" && response.url().includes("ask_topic_ai"));
    // The first `Ask privately` opens the session, then sends the same question.
    await asking.act(() => askButton(page).click());
    const response = await answered;
    const asked = await askSession<Session>(page, response);
    expect(opens()).toBe(1);
    expect(asks()).toBe(1);
    expect(asked.turns.map(turn => turn.question)).toEqual([question]);
    expect(asked.remaining).toBe(questionLimit - 1);
    const turn = page.locator(`#${recordAnchor("qa", asked.turns[0].turn_id)}`);
    await expect(turn).toBeFocused();
    await expect(turn).toContainText(question);
    await expect(remaining(page)).toHaveText(`Remaining questions: ${asked.remaining}`);
    await expect(questionInput(page)).toHaveValue("");
    const marker = answerMarker(asked);
    await reportTask(testInfo, {
      task: "ask", actions: asking.count, target: actionTarget,
      context: { start: "area screen, panel closed, no session", end: "answer shown" }, viewport: "1280x900",
    });

    // Preparation (not counted): one insight. Then the member comes back: the panel opens on the session and its records.
    const shared = `The pilot needs an owner for its costs ${fixture.unique}`;
    await saveInsight(page, shared);
    await page.reload();
    await ready(page);
    await openPrivatePanel(page);
    await expect(remaining(page)).toHaveText(`Remaining questions: ${asked.remaining}`);
    await expect(turn).toContainText(question);
    await expect(privatePanel(page).getByRole("heading", { name: "Insight 1", exact: true })).toBeVisible();
    await reportTask(testInfo, {
      task: "controls-returning", controls: await visibleControls(privatePanel(page)), target: controlTarget,
      context: { member: "returning", session: "open", qa: 1, insights: 1 }, viewport: "1280x900",
    });

    // Sharing the insight, from the open panel: its own Share opens the preview right there, recipients and Share in the same place.
    const sharing = countedActions();
    const scrolled = await page.evaluate(() => window.scrollY);
    const shareInsight = shareItem(privatePanel(page), "Share insight 1");
    await sharing.act(() => shareInsight.click());
    const preview = sharingPreview(privatePanel(page));
    const heading = preview.getByRole("heading", { name: "Review before sharing", exact: true });
    await expect(heading).toBeFocused();
    await expect(sharingPreview(mainColumn(page))).toHaveCount(0);
    await expect(preview.getByRole("article")).toHaveCount(1);
    await expect(preview.getByRole("article")).toContainText(shared);
    const inPanel = (await privatePanel(page).boundingBox())!;
    const previewBox = (await preview.boundingBox())!;
    const headingBox = (await heading.boundingBox())!;
    expect(previewBox.x).toBeGreaterThanOrEqual(inPanel.x - 0.5);
    expect(previewBox.x + previewBox.width).toBeLessThanOrEqual(inPanel.x + inPanel.width + 0.5);
    expect(headingBox.y).toBeGreaterThanOrEqual(inPanel.y - 0.5);
    expect(headingBox.y + headingBox.height).toBeLessThanOrEqual(inPanel.y + inPanel.height + 0.5);
    expect(await page.evaluate(() => window.scrollY)).toBe(scrolled);
    await expect(permissionPanel(preview)).toBeVisible();
    await sharing.act(() => preview.getByRole("checkbox", { name: OWNER, exact: true }).check());
    await expect(sharingReason(preview)).toHaveText(allCanAccess);
    const share = preview.getByRole("button", { name: "Share", exact: true });
    await expect(share).not.toHaveAttribute("aria-disabled");
    const shares = countPosts(page, "share_selected_items");
    const committed = page.waitForResponse(response => response.request().method() === "POST" && response.url().includes("share_selected_items"));
    await sharing.act(() => share.click());
    expect((await committed).ok()).toBe(true);
    await expect(sharingOutcome(page).and(page.getByRole("status"))).toHaveText("Shared.");
    // The confirmation is said where the share was made: in the panel right below the insight's share, in view, not at the head of the area.
    await expect(sharingOutcome(privatePanel(page))).toHaveCount(1);
    await expect(sharingOutcome(mainColumn(page))).toHaveCount(0);
    await expect(sharingOutcome(page)).toBeInViewport();
    await expect(preview).toHaveCount(0);
    await expect(shareInsight).toBeFocused();
    expect(shares()).toBe(1);
    await reportTask(testInfo, {
      task: "share", actions: sharing.count, target: actionTarget,
      context: { start: "panel open, 1 insight saved", end: "Shared." }, viewport: "1280x900",
    });
    // One way to share: no selection boxes and no `Review sharing` anywhere in the panel (hidden parts included).
    await expect(privatePanel(page)).not.toContainText("for sharing");
    await expect(privatePanel(page)).not.toContainText("Review sharing");
    await expect(privatePanel(page).getByRole("region", { name: "Your shares", exact: true }).getByRole("listitem")).toHaveCount(1);

    // A second insight stays private. Positive control: everything the others must not see is on the asker's own page.
    const kept = `The pilot hides a staffing gap ${fixture.unique}`;
    await saveInsight(page, kept);
    const secrets = [question, marker, kept, onlyMeTitle];
    const own = await page.content();
    for (const secret of secrets) expect(own).toContain(secret);

    // The recipient receives that one insight and nothing else of the panel; the other member sees nothing of it.
    const recipient = await fixture.member(OWNER);
    const received = recipient.getByRole("region", { name: "Shared with you", exact: true });
    await expect(received.getByRole("article")).toHaveCount(1);
    await expect(received.getByRole("article")).toContainText(shared);
    await noLeaks(recipient, secrets);
    const observer = await fixture.member(OBSERVER);
    await expect(observer.getByRole("region", { name: "Shared with you", exact: true })).toContainText("Nothing has been shared with you in this topic.");
    await noLeaks(observer, [...secrets, shared]);
  } finally {
    await fixture.close();
  }
});

test("another member's write refreshes an open preview so the first Share goes through, and a live update keeps the panel and the draft", async ({ browser }) => {
  test.setTimeout(240_000);
  const fixture = await open(browser, "live");
  try {
    const page = await fixture.member(OWNER);
    await openSession(page, "always");
    const insight = `Shared after another member's write ${fixture.unique}`;
    await saveInsight(page, insight);

    // A live update from another member's write keeps the open panel and the question being typed.
    const draft = `A question still being typed ${fixture.unique}`;
    await questionInput(page).fill(draft);
    const before = await ownCursor(workbenchRoot(page));
    const firstClaim = `An unrelated claim recorded meanwhile ${fixture.unique}`;
    workbench(fixture.directory, fixture.topic, OBSERVER, { RecordClaim: { body: firstClaim, form: "Claim", state: "Uncertainty", evidence: [], condition: null, scope: null, review_result: null } });
    await expect(page.getByRole("heading", { name: firstClaim, exact: true })).toBeVisible();
    await expect.poll(() => ownCursor(workbenchRoot(page))).not.toBe(before);
    await expect(privatePanelToggle(page)).toHaveAttribute("aria-expanded", "true");
    await expect(privatePanel(page)).toBeVisible();
    await expect(questionInput(page)).toHaveValue(draft);

    // The preview of the insight, with its recipient chosen and Share usable.
    const shareInsight = shareItem(privatePanel(page), "Share insight 1");
    await shareInsight.click();
    const preview = sharingPreview(privatePanel(page));
    await expect(permissionPanel(preview)).toBeVisible();
    await preview.getByRole("checkbox", { name: OBSERVER, exact: true }).check();
    await expect(sharingReason(preview)).toHaveText(allCanAccess);
    const share = preview.getByRole("button", { name: "Share", exact: true });
    await expect(share).not.toHaveAttribute("aria-disabled");
    const read = await ownCursor(preview);
    expect(read).toBeTruthy();

    // Another member's unrelated write: the open preview reads again by itself, and Share waits for that read and says why.
    const shares = countPosts(page, "share_selected_items");
    let release!: () => void;
    const held = new Promise<void>(resolve => { release = resolve; });
    const reread = page.waitForRequest(request => request.method() === "POST" && request.url().includes("preview_sharing"));
    await page.route("**/*preview_sharing*", async route => { await held; await route.continue(); });
    const secondClaim = `Another unrelated claim recorded meanwhile ${fixture.unique}`;
    try {
      workbench(fixture.directory, fixture.topic, OBSERVER, { RecordClaim: { body: secondClaim, form: "Claim", state: "Uncertainty", evidence: [], condition: null, scope: null, review_result: null } });
      await reread;
      await expect(sharingReason(preview)).toHaveText(previewUpdating);
      await expect(share).toHaveAttribute("aria-disabled", "true");
      await expect(share).toHaveAttribute("aria-describedby", "sharing-reason");
      // The press is kept while the read is open: nothing is sent, not right away and not a moment later.
      await share.dispatchEvent("click");
      const pressed = Date.now();
      await expect.poll(() => (shares() === 0 ? Date.now() - pressed : -1), { intervals: [100], timeout: 10_000 }).toBeGreaterThanOrEqual(1_000);
      expect(shares()).toBe(0);
    } finally {
      release();
    }
    await expect.poll(() => ownCursor(preview)).not.toBe(read);
    await page.unroute("**/*preview_sharing*");
    await expect(sharingReason(preview)).toHaveText(allCanAccess);
    await expect(share).not.toHaveAttribute("aria-disabled");
    // The write changed what the preview rests on, so the kept press shared nothing and says so (once); the next press shares what is shown now.
    await expect(preview.getByRole("alert").filter({ hasText: previewPressChanged })).toHaveCount(1);
    expect(shares()).toBe(0);
    await expect(page.getByRole("heading", { name: secondClaim, exact: true })).toBeVisible();

    // The Share pressed again goes through: one request, no failure line, and the panel and the draft are as they were.
    await expect(sharingFailure(preview)).toHaveCount(0);
    const committed = page.waitForResponse(response => response.request().method() === "POST" && response.url().includes("share_selected_items"));
    await share.click();
    expect((await committed).ok()).toBe(true);
    await expect(sharingOutcome(page).and(page.getByRole("status"))).toHaveText("Shared.");
    await expect(preview).toHaveCount(0);
    expect(shares()).toBe(1);
    await expect(shareInsight).toBeFocused();
    await expect(privatePanelToggle(page)).toHaveAttribute("aria-expanded", "true");
    await expect(questionInput(page)).toHaveValue(draft);

    const observer = await fixture.member(OBSERVER);
    const received = observer.getByRole("region", { name: "Shared with you", exact: true });
    await expect(received.getByRole("article")).toHaveCount(1);
    await expect(received.getByRole("article")).toContainText(insight);
    await noLeaks(observer, [draft]);
  } finally {
    await fixture.close();
  }
});

test("between 1152 and 1392px the navigation folds and the panel stands beside the area; narrower it stacks with no scroll box of its own and a share says Shared. in view", async ({ browser }) => {
  test.setTimeout(240_000);
  const fixture = await open(browser, "widths");
  try {
    const page = await fixture.member(OWNER);
    const openNavigation = page.getByRole("button", { name: "Open navigation", exact: true });
    // 1200×800 (the laptop window of DW :671; the one-bar header, 12.25 S5, leaves the panel's box room for `Ask privately`): once the navigation
    // folds, the frame keeps the area and the panel side by side, and `Ask privately` is inside the panel's box and the window.
    await page.setViewportSize({ width: 1200, height: 800 });
    await openPrivatePanel(page);
    await expect(workspaceNav(page)).toBeHidden();
    await expect(openNavigation).toBeVisible();
    await expect.poll(async () => Math.abs((await privatePanel(page).boundingBox())!.width - 360)).toBeLessThanOrEqual(1);
    const beside = (await privatePanel(page).boundingBox())!;
    const area = (await mainColumn(page).boundingBox())!;
    expect(beside.x).toBeGreaterThanOrEqual(area.x + area.width - 0.5);
    expect(beside.y).toBeLessThan(area.y + area.height);
    expect(beside.height).toBeLessThanOrEqual(800 + 0.5);
    await expect(askButton(page)).toBeInViewport();
    const askBox = (await askButton(page).boundingBox())!;
    expect(askBox.y).toBeGreaterThanOrEqual(beside.y - 0.5);
    expect(askBox.y + askBox.height).toBeLessThanOrEqual(beside.y + beside.height + 0.5);
    // The button itself is fully inside the window at rest (`toBeInViewport` passes for a partly visible one).
    expect(askBox.y).toBeGreaterThanOrEqual(0);
    expect(askBox.y + askBox.height).toBeLessThanOrEqual(800 + 0.5);

    // 1100×800: even with the navigation folded the area cannot keep its width beside the panel, so the panel stacks after it, as wide as
    // the area, and is no scroll box of its own: the screen scrolls through it.
    const stacked = async () => {
      const panel = (await privatePanel(page).boundingBox())!;
      const column = (await mainColumn(page).boundingBox())!;
      return panel.y >= column.y + column.height - 0.5 && Math.abs(panel.width - column.width) <= 1;
    };
    const ownScroll = () => privatePanel(page).evaluate(panel => panel.scrollHeight - panel.clientHeight);
    await page.setViewportSize({ width: 1100, height: 800 });
    await expect(workspaceNav(page)).toBeHidden();
    await expect(openNavigation).toBeVisible();
    await expect.poll(stacked).toBe(true);
    expect(await ownScroll()).toBeLessThanOrEqual(1);

    // 390×844: a share from the stacked panel says Shared. right below the item's share, in view, and not at the head of the area.
    await page.setViewportSize({ width: 390, height: 844 });
    await expect.poll(stacked).toBe(true);
    await openSession(page, "always");
    await ask<Session>(page, `Is the narrow share confirmed in view ${fixture.unique}?`);
    expect(await ownScroll()).toBeLessThanOrEqual(1);
    const shareFirst = shareItem(privatePanel(page), "Share Q&A 1");
    await shareFirst.click();
    const preview = sharingPreview(privatePanel(page));
    await expect(permissionPanel(preview)).toBeVisible();
    await preview.getByRole("checkbox", { name: OBSERVER, exact: true }).check();
    await expect(sharingReason(preview)).toHaveText(allCanAccess);
    const committed = page.waitForResponse(response => response.request().method() === "POST" && response.url().includes("share_selected_items"));
    await preview.getByRole("button", { name: "Share", exact: true }).click();
    expect((await committed).ok()).toBe(true);
    await expect(sharingOutcome(privatePanel(page)).and(page.getByRole("status"))).toHaveText("Shared.");
    await expect(sharingOutcome(mainColumn(page))).toHaveCount(0);
    await expect(shareFirst).toBeFocused();
    await expect(sharingOutcome(page)).toBeInViewport();
  } finally {
    await fixture.close();
  }
});

test("a share still on its way when the panel closes says its unconfirmed result at the head of the area, then below its item, and the same share confirms it", async ({ browser }) => {
  test.setTimeout(240_000);
  const fixture = await open(browser, "closed");
  try {
    const page = await fixture.member(OWNER);
    await openSession(page, "always");
    await saveInsight(page, `Shared while the panel closed ${fixture.unique}`);
    const shareInsight = shareItem(privatePanel(page), "Share insight 1");
    await shareInsight.click();
    const preview = sharingPreview(privatePanel(page));
    await expect(permissionPanel(preview)).toBeVisible();
    await preview.getByRole("checkbox", { name: OBSERVER, exact: true }).check();
    await expect(sharingReason(preview)).toHaveText(allCanAccess);
    const share = preview.getByRole("button", { name: "Share", exact: true });
    await expect(share).not.toHaveAttribute("aria-disabled");

    // The share's request is held on its way, and then lost: its result cannot be confirmed.
    let release!: () => void;
    const held = new Promise<void>(resolve => { release = resolve; });
    const sent = page.waitForRequest(request => request.method() === "POST" && request.url().includes("share_selected_items"));
    await page.route("**/*share_selected_items*", async route => { await held; await route.abort("failed"); });
    try {
      await share.click();
      await sent;
      // The panel closes while the share is on its way; the preview opened in it closes too.
      await privatePanel(page).getByRole("button", { name: "Close private questions", exact: true }).click();
      await expect(privatePanelToggle(page)).toHaveAttribute("aria-expanded", "false");
      await expect(sharingPreview(page)).toHaveCount(0);
    } finally {
      release();
    }
    // The result is not lost with the hidden panel: the head of the area says it could not be confirmed, in view, once.
    const said = sharingOutcome(mainColumn(page));
    await expect(said.and(page.getByRole("alert"))).toHaveText(unconfirmed);
    await expect(said).toBeInViewport();
    await expect(sharingOutcome(page)).toHaveCount(1);
    await page.unroute("**/*share_selected_items*");

    // Opened again, the panel says it right below the insight's share, and the head of the area no longer does.
    await openPrivatePanel(page);
    await expect(sharingOutcome(privatePanel(page)).and(page.getByRole("alert"))).toHaveText(unconfirmed);
    await expect(sharingOutcome(mainColumn(page))).toHaveCount(0);
    // Sharing again from the same item, with the retained recipient, confirms it: one share of the insight.
    await shareInsight.click();
    await expect(permissionPanel(preview)).toBeVisible();
    await expect(preview.getByRole("checkbox", { name: OBSERVER, exact: true })).toBeChecked();
    await expect(sharingReason(preview)).toHaveText(allCanAccess);
    const committed = page.waitForResponse(response => response.request().method() === "POST" && response.url().includes("share_selected_items"));
    await preview.getByRole("button", { name: "Share", exact: true }).click();
    expect((await committed).ok()).toBe(true);
    await expect(sharingOutcome(privatePanel(page)).and(page.getByRole("status"))).toHaveText("Shared.");
    await expect(privatePanel(page).getByRole("region", { name: "Your shares", exact: true }).getByRole("listitem")).toHaveCount(1);
  } finally {
    await fixture.close();
  }
});

test("in Korean at 1280×900 the opened panel's ask button is inside the panel and in view, for a new member and after a question", async ({ browser }) => {
  test.setTimeout(240_000);
  const fixture = await open(browser, "korean");
  try {
    const page = await fixture.member(CONSULTANT);
    // The display language from the navigation's own switch (every other test reads catalog English).
    await showKorean(page);
    await ready(page);
    const toggle = page.getByRole("button", { name: "개인 질문", exact: true });
    const panel = page.getByRole("region", { name: "개인 질문 · AI 퍼실리테이터", exact: true });
    const askKorean = panel.getByRole("button", { name: "비공개로 질문하기", exact: true });
    const askFits = async () => {
      await expect(askKorean).toBeVisible();
      await expect(askKorean).toBeInViewport();
      const box = (await panel.boundingBox())!;
      const button = (await askKorean.boundingBox())!;
      expect(button.y).toBeGreaterThanOrEqual(box.y - 0.5);
      expect(button.y + button.height).toBeLessThanOrEqual(box.y + box.height + 0.5);
      expect(box.height).toBeLessThanOrEqual(viewport.height + 0.5);
      // The button itself is fully inside the window at rest (`toBeInViewport` passes for a partly visible one).
      expect(button.y).toBeGreaterThanOrEqual(0);
      expect(button.y + button.height).toBeLessThanOrEqual(viewport.height + 0.5);
    };
    await toggle.click();
    await expect(toggle).toHaveAttribute("aria-expanded", "true");
    await askFits();

    // A question asked in Korean; back on the topic, the returning member's ask is inside the panel and in view too.
    const question = `한국어 질문 ${fixture.unique}`;
    await panel.getByRole("textbox", { name: "질문", exact: true }).fill(question);
    const answered = page.waitForResponse(response => response.request().method() === "POST" && response.url().includes("ask_topic_ai"));
    await askKorean.click();
    expect((await answered).ok()).toBe(true);
    await expect(panel.getByRole("article").filter({ hasText: question })).toBeVisible();
    await page.reload();
    await ready(page);
    await expect(page.locator("html")).toHaveAttribute("lang", "ko");
    await expect(toggle).toHaveAttribute("aria-expanded", "false");
    await toggle.click();
    await expect(toggle).toHaveAttribute("aria-expanded", "true");
    await askFits();
  } finally {
    await fixture.close();
  }
});
