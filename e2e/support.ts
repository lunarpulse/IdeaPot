import { execFileSync } from "node:child_process";
import { createHash, randomUUID } from "node:crypto";
import { chmodSync, mkdtempSync, readdirSync, readFileSync, renameSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { basename, join } from "node:path";
import { expect } from "@playwright/test";
import type { Browser, ElementHandle, Locator, Page, Request, Response, Route, TestInfo } from "@playwright/test";

type ProbeNotification = { schema_version: number; kind: string; topic_id: string | null; cursor: string };
/** One frame the independent notification stream (`probe`) recorded. */
export type ProbeEvent = { id: string; event: string; notification: ProbeNotification };
declare global {
  interface Window {
    sseProbeEvents: ProbeEvent[];
    sseProbeAbort?: AbortController;
    /** Native change frames delivered to the application's own EventSource listener (`captureSources`). */
    applicationNotifications: ProbeNotification[];
    /** Every non-empty text the attention announcement showed in this document (`recordAnnouncements`). */
    attentionAnnouncements: string[];
  }
}

/**
 * The S-07 and S-08 panels carry the topic version of the read they show as `data-topic-version` on their root, the impact review (S-09), the
 * two S-10 screens (the artifact panel and the external handoff) and the client relay (S-11) on the root of the read they applied
 * (`[data-reflected-cursor]`); every other reflected surface says it in its `Topic v… · Read at …` line.
 */
const versionPanels = '[data-component="alignment-record"], [data-component="consensus-panel"]';
const versionReads = '[data-component="impact-review"], [data-component="artifact-panel"], [data-component="handoff"], [data-component="client-relay"]';
/** The element whose `data-topic-version` names the topic version `surface` shows, or `null` when it says it in a `Topic v` line. */
async function versionCarrier(surface: Locator): Promise<Locator | null> {
  const kind = await surface.evaluate((element, selectors) => element.matches(selectors.panels) ? "root" : element.matches(selectors.reads) ? "read" : "line", { panels: versionPanels, reads: versionReads });
  return kind === "root" ? surface : kind === "read" ? surface.locator("[data-reflected-cursor]") : null;
}

/** The topic version `surface` shows once a read is applied: an S-07, S-08, S-09 or S-10 `data-topic-version`, otherwise its `Topic v` line. */
export async function shownTopicVersion(surface: Locator): Promise<number> {
  const carrier = await versionCarrier(surface);
  if (carrier) {
    await expect(carrier).toHaveAttribute("data-topic-version", /^\d+$/);
    return Number(await carrier.getAttribute("data-topic-version"));
  }
  return Number((await surface.locator("[data-reflected-cursor] > p").first().innerText()).match(/Topic v(\d+)/)![1]);
}

/** `surface` shows topic version `version` (as `shownTopicVersion` reads it). */
export async function expectTopicVersion(surface: Locator, version: number, options?: { timeout: number }): Promise<void> {
  const carrier = await versionCarrier(surface);
  if (carrier) await expect(carrier).toHaveAttribute("data-topic-version", String(version), options);
  else await expect(surface.locator("[data-reflected-cursor] > p").first()).toContainText(`Topic v${version} ·`, options);
}

/** A draft pins the topic version its panel shows when typing starts, and each panel refreshes from its own notification. After committing through `source`, wait for `target` to show the same topic version. */
export async function expectTopicVersionOf(target: Locator, source: Locator): Promise<void> {
  await expectTopicVersion(target, await shownTopicVersion(source));
}

// ---- Screen structure ---------------------------------------------------------------------------------------------------------
// Specs reach screen structure (paths, hydration markers, disclosures, form-submission waits) only through this section, so a screen
// rework changes one place. `e2e/check-helpers.mjs` fails a spec that re-introduces a structure selector, a literal path or a local
// copy of one of these helpers. Every variant a spec used to carry has one named helper or preset below; none is a stronger or weaker
// wait than the copy it replaced.
type Scope = Page | Locator;

/** Every in-app path a spec visits. */
export const routes = {
  login: () => "/login",
  home: () => "/",
  topic: (topic: string) => `/topic/${topic}`,
  evidence: (topic: string) => `/topics/${topic}/evidence`,
  understanding: (topic: string) => `/topics/${topic}/understanding`,
  decision: (topic: string) => `/topics/${topic}/decision`,
  impact: (topic: string) => `/topics/${topic}/impact`,
  clientRelay: (topic: string) => `/topics/${topic}/client-relay`,
  artifacts: (topic: string) => `/topics/${topic}/artifacts`,
  concepts: (topic: string) => `/topics/${topic}/concepts`,
  handoff: (topic: string) => `/topics/${topic}/handoff`,
  sharingSettings: (topic: string) => `/topics/${topic}/sharing-settings`,
  /** An address that leads to no page. */
  unknown: () => "/no-such-page",
  /** The retired session screen's address. */
  retiredSession: (id: string) => `/session/${id}`,
};

// Surface locators.
const hydratedMarker = (page: Page) => page.locator('[data-hydrated="true"]');
/**
 * The areas of a topic: the overview (`/topic/{id}`) and the evidence and claims, understanding and stance, decision, concepts, impact,
 * artifacts and client relay areas, and the settings (`/topics/{id}/sharing-settings`, the navigation's workspace group `Settings` while a topic
 * is open). The artifacts area has two screens (ten addresses in all): the artifact drafts (`/topics/{id}/artifacts`) and the external handoff
 * (`/topics/{id}/handoff`); the navigation's `Artifacts` is the current location on both.
 */
export type TopicArea = "overview" | "evidence" | "understanding" | "decision" | "concepts" | "impact" | "artifacts" | "client-relay" | "settings";
/** Each area's name in the navigation, the `main` landmark and the page title. */
const areaNames: Record<TopicArea, string> = {
  overview: "Overview", evidence: "Evidence and claims", understanding: "Understanding and stance", decision: "Decision", concepts: "Concepts", impact: "Impact", artifacts: "Artifacts",
  "client-relay": "Client relay", settings: "Settings",
};
const areaPaths: Record<TopicArea, (topic: string) => string> = {
  overview: routes.topic, evidence: routes.evidence, understanding: routes.understanding, decision: routes.decision, concepts: routes.concepts, impact: routes.impact,
  artifacts: routes.artifacts, "client-relay": routes.clientRelay, settings: routes.sharingSettings,
};
/** The root of one area screen (both screens of the artifacts area); it exists once the topic frame has applied its first workbench read. */
export const areaRoot = (page: Page, area: TopicArea) => page.locator(`section[data-area="${area}"]`);
const hydratedArea = (page: Page, area: TopicArea) => page.locator(`section[data-area="${area}"][data-hydrated="true"]`);
/** One of the artifacts area's two screens, by the id of its root: the artifact drafts (`artifacts`) or the external handoff (`handoff`). */
const artifactsScreen = (page: Page, screen: "artifacts" | "handoff") => page.locator(`section#${screen}[data-area="artifacts"]`);
/** The evidence and claims area (the S-02 workbench content). */
export const workbenchRoot = (page: Page) => areaRoot(page, "evidence");
/** The context-summary of the current area (overview, evidence and claims, understanding, decision). */
export const contextSummary = (page: Page) => page.locator('section[data-component="context-summary"]');
/** One section of the context-summary by its heading (the server's words): its items, and under the disagreements section the open objections. */
export const summarySection = (page: Page, heading: string) =>
  contextSummary(page).locator("div.context-summary__section").filter({ has: page.getByRole("heading", { name: heading, exact: true }) });
// The summary's sentences for its empty sections (12.25 D3b) and its next actions without a server item (crates/web/src/i18n/en.rs).
/** An empty `Current judgments`. */
export const summaryJudgmentsEmpty = "No claim is used as a judgment yet: a judgment is a claim that depends on other claims, linked with Depends on.";
/** An empty `Key evidence`. */
export const summaryEvidenceEmpty = "No claim is marked as a verified fact yet.";
/** An empty `Next actions` on the overview, whose one list is at its top. */
export const summaryActionsAbove = "What to do now is the list at the top of this page.";
/** An empty `Next actions` on another area: the link to the overview (`a#summary-actions-link`). */
export const summaryActionsLink = (page: Page) => summarySection(page, "Next actions").getByRole("link", { name: "See what to do now on the overview", exact: true });
/**
 * The overview's next step (12.25 S3): the first item of its one attention list, the only item marked `data-next-step`. It matches only while it
 * is the list's first item; `expectNextStep` checks its mark and its guidance.
 */
export const nextStep = (page: Page) => attentionItems(page).and(page.locator('li:first-child[data-next-step="true"]'));
/** The guidance line that closes the next step (crates/web/src/i18n/en.rs `OverviewGuidance`). */
export const nextStepGuidance = "This is guidance, not an order: you can use every area and every action you are allowed without following it.";
/**
 * The overview's next step is the attention item `key`, the first item of the one list and the only one marked: its first child is the level-three
 * heading `Next step` and its last child the guidance line; no other item of the list carries either.
 */
export async function expectNextStep(page: Page, key: string): Promise<void> {
  const item = nextStep(page);
  await expect(item).toHaveAttribute("data-item-key", key);
  await expect(attentionItems(page).first()).toHaveAttribute("data-item-key", key);
  await expect(attention(page).locator("[data-next-step]")).toHaveCount(1);
  await expect(attention(page).getByRole("heading", { name: "Next step", exact: true })).toHaveCount(1);
  await expect(item.locator(":scope > :first-child").and(page.getByRole("heading", { level: 3, name: "Next step", exact: true }))).toBeVisible();
  await expect(item.locator(":scope > :last-child")).toHaveText(nextStepGuidance);
  await expect(attention(page).getByText(nextStepGuidance, { exact: true })).toHaveCount(1);
}
/** The overview's first element is its one attention list (12.25 S3): before the current context and the areas, in the DOM. */
export async function expectOverviewLeadsWithList(page: Page): Promise<void> {
  await expect(areaRoot(page, "overview").locator(":scope > :first-child").and(attention(page))).toHaveCount(1);
}
/** The overview's state of each area, with the links that open them. */
export const areaStatus = (page: Page) => page.locator('section[data-component="area-status"]');
/** The understanding or decision area's closed-by-default disclosure of the claims the judgment relies on. */
export const reliedEvidence = (page: Page) => page.locator('details#relied-evidence[data-component="detail-disclosure"]');
/** The context header's one "how current is this" line. */
export const freshness = (page: Page) => page.locator("#topic-freshness");
/** The freshness line once an update could not be loaded and the last view is kept. */
export const notCurrent = "Not current: updates could not be loaded. Your current view has been kept.";
/** The context header's read-again control (reads the topic and its workbench again). */
export const readAgainButton = (page: Page) => contextHeader(page).getByRole("button", { name: "Read again", exact: true });
/** The topic frame's parts beside the area screen, on every area: the private AI panel (closed: hidden, never unmounted) and the sharing preview. */
export const topicFrameParts = (page: Page) => page.locator('main [data-component="private-facilitator"], main [data-component="sharing-preview"]');
/** The topic frame's main column: a material's sharing preview and the sharing outcome line at its head (a share from the private panel says its outcome there only while the panel is closed), then the area screen. The private AI panel stands beside it (or after it, when the column cannot keep its width even with the navigation folded). */
export const mainColumn = (page: Page) => page.locator("main .topic-workspace > .screen-column");
/** A material record's state line (`State: Available`, `Withdrawn`, `Original location unavailable`, `Unconfirmed`). */
export const materialState = (record: Locator) => record.locator(".source-record__state");
/** A source record is identified by its visible title, never by a guessed record id. */
export const materialRecord = (page: Page, title: string) => page.locator('article[data-component="source-record"]').filter({ has: page.getByRole("heading", { name: title, exact: true }) });
/** The region controlled by a source record's open/close action. */
export const materialContent = (record: Locator) => record.locator('[id^="material-"][id$="-content"]');
/** The body of the version a source-record shows: the one `pre` of its content region (not the preview of a form drawn in the same record). */
export const materialBody = (record: Locator) => record.locator('[id^="material-"][id$="-content"] > pre.source-record__body');
/** The count line of cited evidence the reader cannot open (on a claim record, in the summaries and in the materials list). */
export const limit = "1 cited evidence item(s) you cannot access — a limit of independent review, not a rebuttal";
export const sharingPreview = (scope: Scope) => scope.locator('[data-component="sharing-preview"]');
export const permissionPanel = (scope: Scope) => scope.locator('[data-component="permission-panel"]');
/** The value of a permission-panel row (`Scope` → `This topic`, `Permission` → `Read`): the `dd` after the `dt` named exactly `label` (regex characters in the label are literal). */
export const permissionRow = (scope: Scope, label: string) => scope.locator("dt").filter({ hasText: new RegExp(`^${label.replace(/[.*+?^${}()|[\]\\]/g, "\\$&")}$`) }).locator("+ dd");
/**
 * The line that says what the last share did (`Shared.`, that it could not be confirmed, or that the item is gone and nothing was shared),
 * a status in one place at a time: in the private panel right below the share button of the item it was sent from while the panel is
 * open; at the head of the main column for a material's share and for any share while the panel is closed. `Shared.` and `Sharing stopped.`
 * are the member's own record: they end on a follow-up share, or when the member moves to another area; the unconfirmed sentence stays.
 */
export const sharingOutcome = (scope: Scope) => scope.locator("#sharing-outcome");
/**
 * The share of one item (`Share Q&A 1`, `Share insight 1`, `Share summary 1`, a material's `Share`): it opens the preview of that item. A
 * private panel item's preview opens inside the panel, right below that item's actions, where `alsoShare` adds the member's other items; a
 * material's opens at the head of the main column.
 */
export const shareItem = (scope: Scope, label: string) => scope.getByRole("button", { name: label, exact: true });
/** In an open panel preview, the box that adds one more of the member's items to it (`Select Q&A 2 for sharing`): the `Also share` group. */
export const alsoShare = (preview: Locator, label: string) =>
  preview.getByRole("group", { name: "Also share", exact: true }).getByRole("checkbox", { name: label, exact: true });
/** The preview's line that says why `Share` can or cannot be used (`The topic changed; this preview is being updated …`). */
export const sharingReason = (preview: Locator) => preview.locator("#sharing-reason");
/** The preview's line after a share that did not go through (`This preview changed after another update …`). */
export const sharingFailure = (preview: Locator) => preview.locator("#sharing-failure");
/** The preview's sentence when its read is refused (the held selection stays, with no `Share`): `The sharing preview is unavailable. Your selections are retained.` */
export const sharingPreviewUnavailable = (preview: Locator) => preview.locator("#sharing-preview-unavailable");
/** The cursor of the read `surface` itself applied (its own `data-reflected-cursor`): it changes each time the surface applies a new read. */
export const ownCursor = (surface: Locator) => surface.getAttribute("data-reflected-cursor");
export const aiGeneratedNotice = (scope: Scope) => scope.locator('[data-component="ai-generated-notice"]');
export const aiStaleNotice = (scope: Scope) => scope.locator('[data-component="ai-stale"]');
export const partialPerspectiveNotice = (scope: Scope) => scope.locator('[data-component="partial-perspective"]');
/** The shape symbol a partial-perspective notice draws before its first line: the stylesheet's `::before` content (`"◐" / ""`, empty alternative text), never text in the page. */
export async function partialPerspectiveSymbol(notice: Locator): Promise<string> {
  return notice.locator(".partial-perspective__symbol").evaluate(element => getComputedStyle(element, "::before").content);
}
export const sharedMaterialMetadata = (scope: Scope) => scope.locator('[data-component="shared-material-metadata"]');
export const feedbackMessage = (scope: Scope) => scope.locator('[data-component="feedback-message"]');
/** The breadth and depth check results inside the private panel (4.8). */
export const breadthDepthChecks = (page: Page) => privatePanel(page).locator('section[data-component="breadth-depth-check"]');
export const missingMemberPerspectives = (check: Locator) => check.locator('[data-component="missing-member-perspectives"]');
/** Whether `block` is the last child of a breadth and depth check result. */
export const endsBreadthDepthCheck = (block: Locator) => block.evaluate(element => element.nextElementSibling === null && element.parentElement?.getAttribute("data-component") === "breadth-depth-check");

// Readiness primitives: one assertion each.
/** `surface` carries the hydration marker (`how: "attribute"`), or is visible together with it (`"visible"`). */
export async function hydrated(surface: Locator, how: "attribute" | "visible" = "attribute"): Promise<void> {
  if (how === "attribute") await expect(surface).toHaveAttribute("data-hydrated", "true");
  else await expect(surface.and(hydratedMarker(surface.page()))).toBeVisible();
}

/** `surface` (`at: "root"`) or the reflected read inside it (`"inside"`) has a cursor, i.e. a read was applied. */
export async function reflected(surface: Locator, at: "inside" | "root" = "inside"): Promise<void> {
  await expect(at === "inside" ? surface.locator("[data-reflected-cursor]") : surface).toHaveAttribute("data-reflected-cursor", /.+/);
}

/** The reflected read inside `surface` shows its topic version (an S-07, S-08 or S-09 `data-topic-version`, otherwise its `Topic v` line). */
export async function versionShown(surface: Locator): Promise<void> {
  const carrier = await versionCarrier(surface);
  if (carrier) await expect(carrier).toHaveAttribute("data-topic-version", /^\d+$/);
  else await expect(surface.locator("[data-reflected-cursor] > p").first()).toContainText("Topic v");
}

export async function homeReady(page: Page): Promise<void> {
  await expect(page.locator('main[data-hydrated="true"]')).toBeVisible();
}
/** The home's card of the topic titled `title` in the signed-in person's topic list. */
export const homeTopicCard = (page: Page, title: string) =>
  page.getByRole("main").locator("li[data-topic-id]").filter({ has: page.getByRole("link", { name: title, exact: true }) });

// The application shell around every screen.
/** The signed-in shell's workspace navigation. */
export const workspaceNav = (page: Page) => page.getByRole("navigation", { name: "Workspace and topic", exact: true });
/** The shell's first keyboard stop; activating it moves focus to `mainContent`. */
export const skipLink = (page: Page) => page.locator(".skip-link");
/** The header of a topic surface: the area's name and the topic's title (its one level-one heading). */
export const contextHeader = (page: Page) => page.locator('[data-component="context-header"]');
/** The signed-out shell's app bar. */
export const appBar = (page: Page) => page.getByRole("banner");
/** The wrapper every screen renders in; the skip link and the navigation links move focus to it. */
export const mainContent = (page: Page) => page.locator("#main-content");

export type KeyboardFocusReading = {
  element: string;
  focusVisible: boolean;
  width: number;
  height: number;
  outlineWidth: number;
  outlineOffset: number;
  outlineStyle: string;
  clipped: { top: number; right: number; bottom: number; left: number };
  owner: string;
  scrollTop: number;
  rootScrollTop: number;
};

/**
 * Snapshot of the current focus, without moving it. `element` is the DOM id or tag name, never a label.
 * `owner` names the nearest ancestor with a scrollable range, or is empty if there is none.
 * Compare positions across key presses to show which owner actually moved. The rectangular outline check
 * covers viewport and overflow clipping, not occlusion by other elements or the shape of painted pixels.
 */
export async function keyboardFocusReading(page: Page): Promise<KeyboardFocusReading> {
  return page.evaluate(() => {
    const active = document.activeElement;
    const root = document.scrollingElement;
    if (!active || !root) throw new Error("Expected an active element and a document scrolling element");

    const rect = active.getBoundingClientRect();
    const style = getComputedStyle(active);
    const outlineWidth = Number.parseFloat(style.outlineWidth);
    const outlineOffset = Number.parseFloat(style.outlineOffset);
    const outset = outlineWidth + outlineOffset;
    let left = 0;
    let top = 0;
    let right = document.documentElement.clientWidth;
    let bottom = document.documentElement.clientHeight;
    let owner: Element | null = null;
    const clips = (overflow: string) =>
      overflow === "clip" || overflow === "hidden" || overflow === "auto" || overflow === "scroll";

    // The document scroller clips at the viewport, not at its scrolled border box.
    for (let ancestor = active.parentElement; ancestor && ancestor !== root; ancestor = ancestor.parentElement) {
      const { overflowX, overflowY } = getComputedStyle(ancestor);
      const clipsX = clips(overflowX);
      const clipsY = clips(overflowY);
      if (!clipsX && !clipsY) continue;

      const { clientLeft, clientTop, clientWidth, clientHeight } = ancestor;
      if (!owner && (
        (clipsX && overflowX !== "clip" && ancestor.scrollWidth > clientWidth) ||
        (clipsY && overflowY !== "clip" && ancestor.scrollHeight > clientHeight)
      )) {
        owner = ancestor;
      }

      const box = ancestor.getBoundingClientRect();
      if (clipsX) {
        const clientX = box.left + clientLeft;
        left = Math.max(left, clientX);
        right = Math.min(right, clientX + clientWidth);
      }
      if (clipsY) {
        const clientY = box.top + clientTop;
        top = Math.max(top, clientY);
        bottom = Math.min(bottom, clientY + clientHeight);
      }
    }

    const ownerClass = owner?.classList.item(0);
    return {
      element: active.id || active.tagName,
      focusVisible: active.matches(":focus-visible"),
      width: rect.width,
      height: rect.height,
      outlineWidth,
      outlineOffset,
      outlineStyle: style.outlineStyle,
      clipped: {
        top: Math.max(0, top - (rect.top - outset)),
        right: Math.max(0, rect.right + outset - right),
        bottom: Math.max(0, rect.bottom + outset - bottom),
        left: Math.max(0, left - (rect.left - outset)),
      },
      owner: ownerClass ? `.${ownerClass}` : owner?.id || owner?.tagName || "",
      scrollTop: owner?.scrollTop ?? 0,
      rootScrollTop: root.scrollTop,
    };
  });
}

/** Document and compact app-frame scroll ranges, current document offset, and the topic header's own height. Below 720px the frame is the page's scroll box (navigation, toggle, header and screen scroll together). */
export async function documentScrollReading(page: Page): Promise<{
  vertical: number; horizontal: number; rootTop: number; frameRange: number; headerHeight: number;
}> {
  return contextHeader(page).evaluate(header => {
    const root = document.scrollingElement;
    const frame = header.closest(".app-frame");
    if (!root || !frame) throw new Error("Expected the document scroller and the topic's app-frame");

    return {
      vertical: root.scrollHeight - root.clientHeight,
      horizontal: root.scrollWidth - root.clientWidth,
      rootTop: root.scrollTop,
      frameRange: frame.scrollHeight - frame.clientHeight,
      headerHeight: header.getBoundingClientRect().height,
    };
  });
}

/** The application's own marker that its client is running (set from a client-only effect at the app root; the server render never sets it). */
export async function clientReady(page: Page): Promise<void> {
  await expect(page.locator("html")).toHaveAttribute("data-client-ready", "true");
}

/** Signs out through the navigation (a same-origin form post) and waits for the sign-in screen. At compact widths the navigation is folded behind its toggle, so it is opened first. */
export async function signOut(page: Page): Promise<void> {
  const toggle = page.locator("#nav-toggle");
  if (await toggle.isVisible()) await toggle.click();
  await workspaceNav(page).getByRole("button", { name: "Sign out", exact: true }).click();
  await page.waitForURL("**/login");
}

// Readiness combinations, one per variant a spec waited on.
/** The evidence and claims area is hydrated and visible. */
export async function ready(page: Page): Promise<void> {
  await expect(hydratedArea(page, "evidence")).toBeVisible();
}

/** `ready`, then the evidence and claims root has applied its read. */
export async function readyWorkbenchCursor(page: Page): Promise<void> {
  await reflected(hydratedArea(page, "evidence"), "root");
}

/** `surface` is hydrated and visible and has applied its read; returns the hydrated surface. */
export async function readySurface(surface: Locator): Promise<Locator> {
  const hydratedSurface = surface.and(hydratedMarker(surface.page()));
  await expect(hydratedSurface).toBeVisible();
  await reflected(hydratedSurface);
  return hydratedSurface;
}

/** The overview is hydrated and visible and its root has applied the workbench read. */
export async function readyOverview(page: Page): Promise<void> {
  await expect(hydratedArea(page, "overview")).toBeVisible();
  await reflected(hydratedArea(page, "overview"), "root");
}

/** The understanding and stance area is hydrated and visible, and its S-07 panel is hydrated and has applied its read. */
export async function readyUnderstanding(page: Page): Promise<void> {
  await expect(hydratedArea(page, "understanding")).toBeVisible();
  await hydrated(understanding(page));
  await reflected(understanding(page));
}

/** The decision area is hydrated and visible, and its S-08 panel is hydrated and has applied its read. */
export async function readyDecision(page: Page): Promise<void> {
  await expect(hydratedArea(page, "decision")).toBeVisible();
  await hydrated(decisionPanel(page));
  await reflected(decisionPanel(page));
}

/** The decision area root and its S-08 panel carry the hydration marker. */
export async function readyDecisionHydrated(page: Page): Promise<void> {
  await hydrated(areaRoot(page, "decision"));
  await hydrated(decisionPanel(page));
}

/** The understanding area root has hydrated and read, and its S-07 panel is hydrated and shows its topic version. */
export async function readyUnderstandingVersion(page: Page): Promise<void> {
  await hydrated(areaRoot(page, "understanding"));
  await reflected(areaRoot(page, "understanding"), "root");
  await hydrated(understanding(page));
  await versionShown(understanding(page));
}

/** The understanding area and its S-07 panel are hydrated and visible. */
export async function readyWithUnderstanding(page: Page): Promise<void> {
  await expect(hydratedArea(page, "understanding")).toBeVisible();
  await hydrated(understanding(page), "visible");
}

/** The concepts area is hydrated and visible and its root has applied the frame's concepts read (which its first visit starts). */
export async function readyConcepts(page: Page): Promise<void> {
  await expect(hydratedArea(page, "concepts")).toBeVisible();
  await reflected(hydratedArea(page, "concepts"), "root");
}

/**
 * The impact area is hydrated and visible, its impact review is hydrated and has applied the frame's impact read, and its executions section is
 * hydrated and has applied the frame's executions read (both reads start on the area's first visit).
 */
export async function readyImpact(page: Page): Promise<void> {
  await expect(hydratedArea(page, "impact")).toBeVisible();
  await hydrated(impactReview(page));
  await reflected(impactReview(page));
  await hydrated(executions(page));
  await reflected(executions(page));
}

/**
 * The artifact drafts screen of the artifacts area is hydrated and visible, and its artifact panel is hydrated and has applied the frame's
 * artifacts read (the frame starts the artifacts and handoff reads on the first visit to either screen of the area).
 */
export async function readyArtifacts(page: Page): Promise<void> {
  await expect(artifactsScreen(page, "artifacts").and(hydratedMarker(page))).toBeVisible();
  await hydrated(artifactPanel(page));
  await reflected(artifactPanel(page));
}

/** The external handoff screen of the artifacts area is hydrated and visible and has applied the frame's handoff read. */
export async function readyHandoff(page: Page): Promise<void> {
  await expect(artifactsScreen(page, "handoff").and(hydratedMarker(page))).toBeVisible();
  await hydrated(handoffPanel(page));
  await reflected(handoffPanel(page));
}

/** The client relay area is hydrated and visible and has applied the frame's client relay read (which its first visit starts). */
export async function readyClientRelay(page: Page): Promise<void> {
  await expect(hydratedArea(page, "client-relay")).toBeVisible();
  await reflected(hydratedArea(page, "client-relay"));
}

/** The settings screen is hydrated and visible and shows both of its permission panels: the sharing defaults and the person's notifications. */
export async function readySettings(page: Page): Promise<void> {
  await expect(hydratedArea(page, "settings")).toBeVisible();
  await expect(sharingPanel(page)).toBeVisible();
  await expect(notificationsRegion(page)).toBeVisible();
}

/** Each area's readiness, as its `open…` helper waits for it; the artifacts area's is that of the screen `page` shows. */
const areaReady: Record<TopicArea, (page: Page) => Promise<void>> = {
  overview: readyOverview, evidence: ready, understanding: readyUnderstanding, decision: readyDecision, concepts: readyConcepts, impact: readyImpact,
  artifacts: page => (new URL(page.url()).pathname.endsWith("/handoff") ? readyHandoff(page) : readyArtifacts(page)),
  "client-relay": readyClientRelay, settings: readySettings,
};

/** The topic and area of the screen `page` shows, or `null` off a topic's ten addresses (both screens of the artifacts area are its `artifacts`). */
function topicAreaOf(page: Page): { topic: string; area: TopicArea } | null {
  const path = new URL(page.url()).pathname;
  const overview = /^\/topic\/([^/]+)$/.exec(path);
  if (overview) return { topic: overview[1], area: "overview" };
  const area = /^\/topics\/([^/]+)\/(evidence|understanding|decision|concepts|impact|artifacts|handoff|client-relay|sharing-settings)$/.exec(path);
  if (!area) return null;
  const screen = area[2];
  return { topic: area[1], area: screen === "handoff" ? "artifacts" : screen === "sharing-settings" ? "settings" : screen as TopicArea };
}

/** The readiness of the area `page` shows. */
async function readyCurrentArea(page: Page): Promise<void> {
  const here = topicAreaOf(page);
  if (!here) throw new Error(`${page.url()} is not one of a topic's ten addresses`);
  await areaReady[here.area](page);
}

// Moving between screens.
export type SignInOptions = {
  /** Page-wide default timeout set before the visit; `null` keeps the page's own default. */
  defaultTimeout?: number | null;
  /** Wait for the hydrated home page after the login redirect. */
  waitHydrated?: boolean;
};

/** The app's origin as the specs reach it. */
const baseUrl = process.env.PLAYWRIGHT_BASE_URL ?? "http://app:8080";

/** Visits the sign-in screen with the display language fixed to English (the specs assert catalog English; the language switch is exercised by its own spec). */
export async function openLogin(page: Page): Promise<void> {
  await page.context().addCookies([{ name: "ip_locale", value: "en", url: baseUrl }]);
  await page.goto(routes.login());
}

/** Fills and submits the login form shown by `openLogin`. */
export async function submitLogin(page: Page, handle: string, password: string, options: Pick<SignInOptions, "waitHydrated"> = {}): Promise<void> {
  await page.getByRole("textbox", { name: "Account handle", exact: true }).fill(handle);
  await page.getByLabel("Password", { exact: true }).fill(password);
  await page.getByRole("button", { name: "Sign in", exact: true }).click();
  await page.waitForURL("**/");
  if (options.waitHydrated ?? true) await homeReady(page);
}

export async function signIn(page: Page, handle: string, password: string, options: SignInOptions = {}) {
  const defaultTimeout = options.defaultTimeout === undefined ? 15_000 : options.defaultTimeout;
  if (defaultTimeout !== null) page.setDefaultTimeout(defaultTimeout);
  await openLogin(page);
  await submitLogin(page, handle, password, options);
}

/** Visits the home page (S-01) and waits for its hydration. */
export async function openHome(page: Page): Promise<void> {
  await page.goto(routes.home());
  await homeReady(page);
}

type Settle = ((page: Page) => Promise<unknown>) | null;

/** Visits the overview of `topic`, then waits with `settle` (`null`: only the visit). */
export async function openTopic(page: Page, topic: string, settle: Settle = readyOverview): Promise<void> {
  await page.goto(routes.topic(topic));
  if (settle) await settle(page);
}

/** Visits the evidence and claims area of `topic`, then waits with `settle` (`null`: only the visit). */
export async function openEvidence(page: Page, topic: string, settle: Settle = ready): Promise<void> {
  await page.goto(routes.evidence(topic));
  if (settle) await settle(page);
}

/** Visits the understanding and stance area of `topic`, then waits with `settle` (`null`: only the visit). */
export async function openUnderstanding(page: Page, topic: string, settle: Settle = readyUnderstanding): Promise<void> {
  await page.goto(routes.understanding(topic));
  if (settle) await settle(page);
}

/** Visits the decision area of `topic`, then waits with `settle` (`null`: only the visit). */
export async function openDecision(page: Page, topic: string, settle: Settle = readyDecision): Promise<void> {
  await page.goto(routes.decision(topic));
  if (settle) await settle(page);
}

/**
 * Moves the open topic screen to `area` through the navigation's area link (a router move: the frame, its private AI panel open or closed, the
 * sharing selection and the content view stay; the settings link is the workspace group's `Settings`), opening the compact navigation first
 * when it is collapsed, then waits for that area's readiness. Already at the area's address (for the artifacts area: its artifact drafts
 * screen): no move, only the readiness wait; from the external handoff the navigation's `Artifacts` (its current location) moves to the
 * artifact drafts.
 */
export async function goToArea(page: Page, area: TopicArea): Promise<void> {
  const here = topicAreaOf(page);
  if (!here) throw new Error(`goToArea: ${page.url()} is not one of a topic's ten addresses`);
  if (new URL(page.url()).pathname !== areaPaths[area](here.topic)) {
    const link = workspaceNav(page).getByRole("link", { name: areaNames[area], exact: true });
    const toggle = page.getByRole("button", { name: "Open navigation", exact: true });
    if (!(await link.isVisible()) && (await toggle.isVisible()) && (await toggle.getAttribute("aria-expanded")) === "false") await toggle.click();
    await link.click();
    await page.waitForURL(url => url.pathname === areaPaths[area](here.topic));
  }
  await areaReady[area](page);
}

/** Reads the open topic again through the context header's `Read again`, waits for the workbench read it starts to finish, then `settle`s (default: the current area's readiness). */
export async function reloadWorkbench(page: Page, settle: (page: Page) => Promise<unknown> = readyCurrentArea): Promise<void> {
  const refresh = page.waitForResponse(response => response.ok() && response.url().includes("read_topic_workbench"));
  await readAgainButton(page).click();
  await (await refresh).finished();
  await settle(page);
}

// ---- Named components ---------------------------------------------------------------------------------------------------------
/**
 * The 19 named components of the experience contract (EXPERIENCE.md Component Patterns, in the table's order), each with the screen that shows
 * it: a topic area, the private AI panel opened from the header (`private-panel`), the sharing preview of one asked question
 * (`sharing-preview`), or the client relay's `Add a question` form submitted empty (`client-relay-invalid`: its opener, its input and its
 * count of problems). `cargo xtask experience-check` (N2) requires these keys to be exactly the table's names.
 */
export const NAMED_COMPONENT_SCREENS = {
  "workspace-nav": "overview",
  "context-header": "overview",
  "context-summary": "overview",
  "context-views": "overview",
  "claim-record": "evidence",
  "relation-list": "concepts",
  "source-record": "evidence",
  "private-facilitator": "private-panel",
  "sharing-preview": "sharing-preview",
  "alignment-record": "understanding",
  "consensus-panel": "decision",
  "impact-review": "impact",
  "artifact-panel": "artifacts",
  "permission-panel": "settings",
  "attention-list": "overview",
  "feedback-message": "client-relay-invalid",
  "action-control": "client-relay-invalid",
  "input-control": "client-relay-invalid",
  "detail-disclosure": "evidence",
} as const;
export type NamedComponent = keyof typeof NAMED_COMPONENT_SCREENS;
export type NamedComponentScreen = (typeof NAMED_COMPONENT_SCREENS)[NamedComponent];
/** The elements a screen draws as the named component `name` (the product's own `data-component` marker). */
export const namedComponent = (page: Page, name: NamedComponent) => page.locator(`[data-component="${name}"]`);

// ---- Experience contract ------------------------------------------------------------------------------------------------------
// The floor every migrated screen meets (EXPERIENCE.md Accessibility Floor, DESIGN.md contrast and focus targets): visible, 44px
// targets, visible focus ring, WCAG contrast. Measured in the page on computed styles, so a token or class regression fails here.
type FloorMode = "floor" | "text" | "boundary" | "target" | "ring";

/** Runs in the page and must stay self-contained. Returns one sentence per violated measurement. */
function inspectInPage(root: Element, spec: { mode: FloorMode }): string[] {
  type Rgb = [number, number, number];
  const problems: string[] = [];
  const describe = (element: Element) => `${element.tagName.toLowerCase()}${element.id ? `#${element.id}` : ""} "${(element.textContent ?? "").trim().replace(/\s+/g, " ").slice(0, 30)}"`;
  const channels = (value: string): number[] | null => {
    const match = /^rgba?\((.+)\)$/.exec(value);
    if (!match) return null;
    const numbers = match[1].split(/[\s,/]+/).filter(Boolean).map(Number);
    return numbers.length >= 3 && numbers.every(Number.isFinite) ? numbers : null;
  };
  const over = (top: number[], bottom: Rgb): Rgb => {
    const alpha = top.length > 3 ? top[3] : 1;
    return [0, 1, 2].map(index => top[index] * alpha + bottom[index] * (1 - alpha)) as Rgb;
  };
  const luminance = (color: Rgb) => {
    const [r, g, b] = color.map(value => {
      const scaled = value / 255;
      return scaled <= 0.03928 ? scaled / 12.92 : ((scaled + 0.055) / 1.055) ** 2.4;
    });
    return 0.2126 * r + 0.7152 * g + 0.0722 * b;
  };
  const ratio = (a: Rgb, b: Rgb) => {
    const [light, dark] = [luminance(a), luminance(b)].sort((x, y) => y - x);
    return (light + 0.05) / (dark + 0.05);
  };
  /** The opaque colour behind `element`'s content (own background included when `own`); a string when it cannot be measured. */
  const backdrop = (element: Element, own: boolean): Rgb | string => {
    const chain: Element[] = [];
    for (let node: Element | null = own ? element : element.parentElement; node; node = node.parentElement) chain.unshift(node);
    let color: Rgb = [255, 255, 255];
    for (const node of chain) {
      const style = getComputedStyle(node);
      if (style.backgroundImage !== "none") return `a background image on ${describe(node)} cannot be measured`;
      const background = channels(style.backgroundColor);
      if (!background) return `an unreadable background ${style.backgroundColor} on ${describe(node)}`;
      color = over(background, color);
    }
    return color;
  };
  /** An element or an ancestor that is not fully opaque cannot be measured: reject it. */
  const opaque = (element: Element) => {
    let opacity = 1;
    for (let node: Element | null = element; node; node = node.parentElement) opacity *= Number(getComputedStyle(node).opacity);
    if (opacity < 0.999) problems.push(`${describe(element)}: opacity ${opacity.toFixed(2)} (element or ancestor)`);
    return opacity >= 0.999;
  };
  const checkText = (element: Element) => {
    if (!opaque(element)) return;
    const style = getComputedStyle(element);
    const background = backdrop(element, true);
    const foreground = channels(style.color);
    if (typeof background === "string" || !foreground) {
      problems.push(`${describe(element)}: text contrast not measurable (${typeof background === "string" ? background : style.color})`);
      return;
    }
    const size = parseFloat(style.fontSize);
    const weight = Number(style.fontWeight) || 400;
    const needed = size >= 24 || (size >= 18.66 && weight >= 700) ? 3 : 4.5;
    const got = ratio(over(foreground, background), background);
    if (got < needed) problems.push(`${describe(element)}: text contrast ${got.toFixed(2)} is below ${needed}`);
  };
  const sides = ["Top", "Right", "Bottom", "Left"];
  const boundarySide = (style: CSSStyleDeclaration) => sides.find(side => style.getPropertyValue(`border-${side.toLowerCase()}-style`) !== "none" && parseFloat(style.getPropertyValue(`border-${side.toLowerCase()}-width`)) > 0);
  const checkBoundary = (element: Element) => {
    if (!opaque(element)) return;
    const style = getComputedStyle(element);
    const side = boundarySide(style);
    if (!side) {
      // A borderless control is bounded by its fill alone.
      const fill = channels(style.backgroundColor);
      const around = backdrop(element, false);
      if (!fill || typeof around === "string" || (fill.length > 3 && fill[3] === 0) || ratio(over(fill, around), around) < 3) problems.push(`${describe(element)}: no visible boundary`);
      return;
    }
    const color = channels(style.getPropertyValue(`border-${side.toLowerCase()}-color`));
    const adjacent = backdrop(element, false);
    if (!color || typeof adjacent === "string") {
      problems.push(`${describe(element)}: boundary contrast not measurable`);
      return;
    }
    const got = ratio(over(color, adjacent), adjacent);
    if (got < 3) problems.push(`${describe(element)}: boundary contrast ${got.toFixed(2)} is below 3`);
  };
  const checkTarget = (element: Element) => {
    const box = element.getBoundingClientRect();
    if (box.width < 43.99 || box.height < 43.99) problems.push(`${describe(element)}: target ${Math.round(box.width)}x${Math.round(box.height)} is below 44x44`);
  };
  const checkRing = (element: Element) => {
    if (!opaque(element)) return;
    (element as HTMLElement).focus();
    if (document.activeElement !== element) {
      problems.push(`${describe(element)}: cannot take focus`);
      return;
    }
    if (!element.matches(":focus-visible")) problems.push(`${describe(element)}: focus is not shown as keyboard focus`);
    // Native textarea focus scrolls the caret, not necessarily its box. Center the control inside every scrollport before hit-testing:
    // otherwise its center can remain below the viewport (null hit) or behind the shell header even though the field is reachable.
    element.scrollIntoView({ block: "center", inline: "nearest", behavior: "instant" });
    const style = getComputedStyle(element);
    const box = element.getBoundingClientRect();
    if (box.right <= 0 || box.bottom <= 0 || box.left >= innerWidth || box.top >= innerHeight) {
      problems.push(`${describe(element)}: outside the viewport when focused`);
    } else {
      const top = document.elementFromPoint(box.left + box.width / 2, box.top + box.height / 2);
      if (!top || !(top === element || element.contains(top))) problems.push(`${describe(element)}: covered when focused by ${top ? describe(top) : "nothing"}`);
    }
    if (style.clipPath !== "none" || style.clip !== "auto") problems.push(`${describe(element)}: clipped`);
    const color = channels(style.outlineColor);
    const adjacent = backdrop(element, false);
    if (style.outlineStyle === "none" || parseFloat(style.outlineWidth) < 3) problems.push(`${describe(element)}: focus outline ${style.outlineStyle} ${style.outlineWidth} is below 3px`);
    else if (!color || typeof adjacent === "string") problems.push(`${describe(element)}: focus outline contrast not measurable`);
    else if (ratio(over(color, adjacent), adjacent) < 3) problems.push(`${describe(element)}: focus outline contrast is below 3`);
    (element as HTMLElement).blur();
  };
  const visible = (element: Element) => {
    const box = element.getBoundingClientRect();
    return box.width > 1 && box.height > 1 && (element as HTMLElement).checkVisibility({ checkVisibilityCSS: true });
  };

  if (spec.mode === "text") checkText(root);
  else if (spec.mode === "boundary") checkBoundary(root);
  else if (spec.mode === "target") checkTarget(root);
  else if (spec.mode === "ring") checkRing(root);
  else {
    const candidates = Array.from(root.querySelectorAll("button, a[href], input, select, textarea, summary")).filter(element => !(element instanceof HTMLInputElement && element.type === "hidden"));
    const controls: Element[] = [];
    for (const element of candidates) {
      if (!(element as HTMLElement).checkVisibility({ checkVisibilityCSS: true })) continue;
      if (!visible(element)) {
        problems.push(`${describe(element)}: rendered but without a usable size`);
        continue;
      }
      controls.push(element);
    }
    for (const element of controls) {
      checkTarget(element);
      if (!(element as HTMLButtonElement).disabled) checkRing(element);
      checkText(element);
      const tag = element.tagName;
      if (tag === "INPUT" || tag === "TEXTAREA" || tag === "SELECT" || tag === "BUTTON") checkBoundary(element);
    }
    const texts = Array.from(root.querySelectorAll("h1, h2, h3, p, label, li, span")).filter(element => visible(element) && Array.from(element.childNodes).some(node => node.nodeType === Node.TEXT_NODE && (node.textContent ?? "").trim() !== ""));
    for (const element of texts) checkText(element);
  }
  return problems;
}

/** Runs one measurement on the whole requested scope, without excluded regions. */
async function floorProblems(target: Locator, mode: FloorMode): Promise<string[]> {
  return target.evaluate(inspectInPage, { mode });
}

/** The primary action is shown and usable: visible, enabled (or blocked with a stated reason), outside a closed disclosure, inside the viewport, not covered, fully opaque. */
export async function expectPrimaryAction(action: Locator): Promise<void> {
  await expect(action).toBeVisible();
  if ((await action.getAttribute("aria-disabled")) === "true") await expect(action).toHaveAttribute("aria-describedby", /.+/);
  else await expect(action).toBeEnabled();
  // Client-loaded sections above the action can still be growing: scroll and measure again until the layout holds still. A truly covered, off-screen, translucent or disclosed action keeps failing until the timeout.
  await expect(async () => {
    await action.evaluate(element => element.scrollIntoView({ block: "center", inline: "nearest", behavior: "instant" }));
    const problems = await action.evaluate((element): string[] => {
      const found: string[] = [];
      for (let node = element.parentElement; node; node = node.parentElement) {
        if (node.tagName === "DETAILS" && !(node as HTMLDetailsElement).open) found.push("inside a closed disclosure");
      }
      const box = element.getBoundingClientRect();
      if (box.left < 0 || box.top < 0 || box.right > window.innerWidth || box.bottom > window.innerHeight) found.push("outside the viewport");
      const top = document.elementFromPoint(box.left + box.width / 2, box.top + box.height / 2);
      if (!top || !(top === element || element.contains(top))) found.push("covered by another element");
      let opacity = 1;
      for (let node: Element | null = element; node; node = node.parentElement) opacity *= Number(getComputedStyle(node).opacity);
      if (opacity !== 1) found.push(`opacity ${opacity}`);
      if (getComputedStyle(element).visibility !== "visible") found.push("not visible");
      return found;
    });
    expect(problems, "primary action").toEqual([]);
  }).toPass({ timeout: 10_000 });
}

/** Text (`kind: "text"`: 4.5:1, or 3:1 for large text) or the control boundary (`"boundary"`: 3:1 against the surface next to it), measured on computed styles with the ancestors' backgrounds composited. */
export async function expectContrast(element: Locator, kind: "text" | "boundary"): Promise<void> {
  expect(await floorProblems(element, kind), `${kind} contrast`).toEqual([]);
}

/** The control's box is at least 44px wide and tall. */
export async function expectMinTarget(control: Locator): Promise<void> {
  expect(await floorProblems(control, "target"), "target size").toEqual([]);
}

/** After a key press (keyboard modality), focusing the control shows a 3px outline with 3:1 contrast. */
export async function expectFocusRing(control: Locator): Promise<void> {
  await control.page().keyboard.press("Shift");
  expect(await floorProblems(control, "ring"), "focus ring").toEqual([]);
}

/** Every visible action, input and text in `scope` meets the target, focus, contrast and focused-visibility floor. */
export async function expectExperienceFloor(scope: Locator, options: { present?: Locator[] } = {}): Promise<void> {
  // The controls this state is expected to offer are shown before anything is measured, so a control that vanished or collapsed fails.
  for (const control of options.present ?? []) await expect(control).toBeVisible({ timeout: 2_000 });
  await scope.page().keyboard.press("Shift");
  expect(await floorProblems(scope, "floor"), "experience floor").toEqual([]);
}

/** The complete surface inventory; report names never contain topic titles or record identifiers. */
export const GATE_SCREENS = [
  "sign-in", "home", "not-found", "topic-refused", "topic-overview", "topic-evidence", "topic-understanding",
  "topic-decision", "topic-concepts", "topic-impact", "topic-artifacts", "topic-handoff", "topic-client-relay", "topic-settings",
] as const;
export type GateScreen = typeof GATE_SCREENS[number];

/** One primary-action table for both contract and existing spec measurements. */
export function primaryActionOf(page: Page, screen: GateScreen): Locator | null {
  const actions: Record<GateScreen, () => Locator | null> = {
    "sign-in": () => page.getByRole("button", { name: "Sign in", exact: true }),
    home: () => page.getByRole("button", { name: "Open a topic", exact: true }),
    "not-found": () => page.getByRole("link", { name: "Go to the home page", exact: true }),
    "topic-refused": () => null,
    "topic-overview": () => nextStep(page).getByRole("link").or(areaStatus(page).getByRole("link", { name: "Open Evidence and claims", exact: true })).first(),
    "topic-evidence": () => formOpener(workbenchRoot(page), "Record claim"),
    "topic-understanding": () => formOpener(understanding(page), "Check understanding"),
    "topic-decision": () => formOpener(decisionPanel(page), "Your statement").or(formOpener(decisionPanel(page), "Propose decision wording")).first(),
    "topic-concepts": () => formOpener(conceptsPanel(page), "Create concept"),
    "topic-impact": () => formOpener(executions(page), "Register execution"),
    "topic-artifacts": () => formOpener(artifactPanel(page), "Generate an artifact draft"),
    "topic-handoff": () => formOpener(handoffPanel(page), "Choose the handoff"),
    "topic-client-relay": () => formOpener(clientRelay(page), "Add a question for the client"),
    "topic-settings": () => formOpener(notificationsRegion(page), "Your notification settings"),
  };
  return actions[screen]();
}

export const BUDGET_LIMITS = { length: 2700, inputs: 1, buttons: 8, tabStops: 15 } as const;
export type BudgetEntry = {
  screen: GateScreen; condition: "contract" | "spec"; origin: string; viewport: "1440x900";
  measured: { length: number; inputs: number; buttons: number; tabStops: number | null };
  limits: typeof BUDGET_LIMITS; verdict: Record<keyof typeof BUDGET_LIMITS, "within" | "over">;
  context: { topics?: number; attention?: number };
};

/** Reset the sequential keyboard starting point without leaving a permanent DOM attribute. */
async function focusDocumentStart(page: Page): Promise<void> {
  await page.locator("body").evaluate(body => {
    const previous = body.getAttribute("tabindex");
    body.setAttribute("tabindex", "-1");
    body.focus();
    if (previous === null) body.removeAttribute("tabindex"); else body.setAttribute("tabindex", previous);
    window.scrollTo(0, 0);
  });
}

/** Measures the real default state; over-budget or unreachable actions are reported, never thrown. */
export async function reportDefaultViewBudget(page: Page, testInfo: TestInfo, screen: GateScreen, primary: Locator | null, options: { condition?: "contract" | "spec" } = {}): Promise<BudgetEntry> {
  const previous = page.viewportSize();
  await page.setViewportSize({ width: 1440, height: 900 });
  try {
    const measured = await page.getByRole("main").evaluate(main => {
      const shown = (element: Element) => element.getBoundingClientRect().width > 0 && (element as HTMLElement).checkVisibility({ checkVisibilityCSS: true });
      const within = (selector: string) => Array.from(main.querySelectorAll(selector)).filter(shown);
      const box = main.getBoundingClientRect();
      return {
        length: Math.max(document.documentElement.scrollHeight, Math.round(box.top + main.scrollHeight)),
        inputs: within("input:not([type=hidden]), select, textarea").length,
        buttons: within("button").length,
        tabStops: null as number | null,
      };
    });
    await focusDocumentStart(page);
    await page.keyboard.press("Tab");
    const skip = page.getByRole("link", { name: "Skip to main content", exact: true });
    await expect(skip).toBeFocused();
    await page.keyboard.press("Enter");
    await expect(mainContent(page)).toBeFocused();
    if (primary) {
      for (let step = 1; step <= 60; step++) {
        await page.keyboard.press("Tab");
        if (await primary.evaluateAll(elements => elements.some(element => element === document.activeElement))) {
          measured.tabStops = step;
          break;
        }
      }
    }
    const context: BudgetEntry["context"] = {};
    if (screen === "home") context.topics = await page.getByRole("main").locator("li[data-topic-id]").count();
    if (await attention(page).filter({ visible: true }).count()) context.attention = await attentionItems(page).filter({ visible: true }).count();
    const verdict = (key: keyof typeof BUDGET_LIMITS): "within" | "over" => measured[key] !== null && measured[key]! <= BUDGET_LIMITS[key] ? "within" : "over";
    const report: BudgetEntry = {
      screen, condition: options.condition ?? "spec", origin: `${basename(testInfo.file)}: ${testInfo.title}`, viewport: "1440x900",
      measured, limits: BUDGET_LIMITS,
      verdict: { length: verdict("length"), inputs: verdict("inputs"), buttons: verdict("buttons"), tabStops: verdict("tabStops") }, context,
    };
    onlyIds(JSON.stringify(report), "experience budget", []);
    await testInfo.attach(`budget-${screen}`, { body: JSON.stringify(report, null, 2), contentType: "application/json" });
    console.log(`[budget] ${screen}: length ${measured.length}px (<= ${BUDGET_LIMITS.length}), inputs ${measured.inputs} (<= ${BUDGET_LIMITS.inputs}), buttons ${measured.buttons} (<= ${BUDGET_LIMITS.buttons}), tab stops to the primary action ${measured.tabStops ?? "not reached within 60"} (<= ${BUDGET_LIMITS.tabStops})`);
    return report;
  } finally {
    await focusDocumentStart(page);
    if (previous) await page.setViewportSize(previous);
  }
}

const GATE_DISCLOSURE_BUTTONS = 'button[aria-expanded]:not(#nav-toggle):not(#work-mode-switch):not(#private-facilitator-toggle)';

/** Expansion alone can precede the lazy read's first effect; its controlled region owns the applied-content fence. */
async function expectDisclosureApplied(button: ElementHandle<Node>): Promise<void> {
  await expect.poll(() => button.evaluate(node => {
    const opener = node as Element;
    if (opener.getAttribute("aria-expanded") !== "true" || opener.getAttribute("aria-busy") === "true") return false;
    const controlled = (opener.getAttribute("aria-controls") ?? "").split(/\s+/).filter(Boolean);
    return controlled.every(id => {
      const region = document.getElementById(id);
      return region !== null && region.checkVisibility({ checkVisibilityCSS: true }) && region.getAttribute("aria-busy") !== "true";
    });
  }), { message: "expanded disclosure has applied its lazy content" }).toBe(true);
}

/** Every operable disclosure is open; a blocked opener must retain its visible explanation. */
export async function expectEverythingExpanded(scope: Locator): Promise<void> {
  const closed: string[] = [];
  for (const button of await scope.locator(GATE_DISCLOSURE_BUTTONS).elementHandles()) {
    if (!await button.isVisible()) continue;
    if (await button.getAttribute("aria-expanded") === "true") {
      await expectDisclosureApplied(button);
      continue;
    }
    if (!await button.isEnabled() || await button.getAttribute("aria-disabled") === "true") {
      const describedBy = await button.getAttribute("aria-describedby");
      expect(describedBy, "a blocked disclosure explains why it cannot open").toMatch(/\S+/);
      for (const id of describedBy!.split(/\s+/)) await expect(scope.page().locator(`[id="${id}"]`)).toBeVisible();
    } else closed.push((await button.innerText()).trim());
  }
  for (const detail of await scope.locator("details").elementHandles()) {
    if (await detail.getAttribute("open") !== null) continue;
    const summary = await detail.$(":scope > summary");
    if (summary && await summary.isVisible()) closed.push((await summary.innerText()).trim());
  }
  expect(closed, "every available disclosure is expanded").toEqual([]);
}

/** Snapshots state-independent identities, so opening one disclosure cannot shift another's index. */
export async function expandEverything(scope: Locator): Promise<number> {
  let opened = 0;
  for (let pass = 0; pass < 3; pass++) {
    let changed = 0;
    for (const button of await scope.locator(GATE_DISCLOSURE_BUTTONS).elementHandles()) {
      if (!await button.isVisible() || await button.getAttribute("aria-expanded") !== "false") continue;
      if (!await button.isEnabled() || await button.getAttribute("aria-disabled") === "true") continue;
      await button.click();
      await expect.poll(() => button.getAttribute("aria-expanded")).toBe("true");
      await expectDisclosureApplied(button);
      changed++;
    }
    for (const detail of await scope.locator("details").elementHandles()) {
      if (await detail.getAttribute("open") !== null) continue;
      const summary = await detail.$(":scope > summary");
      if (!summary || !await summary.isVisible()) continue;
      await summary.click();
      await expect.poll(() => detail.getAttribute("open")).toBe("");
      changed++;
    }
    opened += changed;
    if (!changed) break;
  }
  await expectEverythingExpanded(scope);
  return opened;
}

/** Positive control for complete expansion: three sibling toggles and two nested native disclosures. */
export async function plantGateDisclosures(page: Page): Promise<{ scope: Locator; remove: () => Promise<void> }> {
  await page.getByRole("main").evaluate(main => {
    const host = document.createElement("section");
    host.id = "experience-disclosure-controls";
    for (let index = 0; index < 3; index++) {
      const button = document.createElement("button");
      const region = document.createElement("div");
      region.id = `experience-disclosure-region-${index}`;
      region.hidden = true;
      region.textContent = `Disclosure content ${index}`;
      button.textContent = `Planted disclosure ${index}`;
      button.className = "action-control";
      button.setAttribute("aria-expanded", "false");
      button.setAttribute("aria-controls", region.id);
      button.addEventListener("click", () => { button.setAttribute("aria-expanded", "true"); region.hidden = false; });
      host.append(button, region);
    }
    let parent: HTMLElement = host;
    for (let index = 0; index < 2; index++) {
      const detail = document.createElement("details");
      const summary = document.createElement("summary");
      summary.textContent = `Planted native disclosure ${index}`;
      summary.className = "detail-disclosure__summary";
      detail.append(summary);
      parent.append(detail);
      parent = detail;
    }
    main.append(host);
  });
  return {
    scope: page.locator("#experience-disclosure-controls"),
    remove: async () => { await page.locator("#experience-disclosure-controls").evaluate(element => element.remove()); },
  };
}

export type SameNamedGroup = { name: string; contexts: string[] };
/** Inventory only: remove the fixture's authored marker from prose, never real ids; the attached report still passes the strict empty-allowlist scan. */
export async function sameNamedActions(page: Page, screen: GateScreen, testInfo: TestInfo, unique: string): Promise<SameNamedGroup[]> {
  const groups = await page.getByRole("main").evaluate((main, marker) => {
    const normalize = (text: string | null) => (text ?? "").split(marker).join("").replace(/\s+/g, " ").trim();
    const refs = (element: Element, attribute: string) => normalize((element.getAttribute(attribute) ?? "").split(/\s+/).map(id => document.getElementById(id)?.textContent ?? "").join(" "));
    const name = (element: Element) => normalize(element.getAttribute("aria-label")) || refs(element, "aria-labelledby");
    const names = new Map<string, string[]>();
    for (const button of Array.from(main.querySelectorAll("button"))) {
      if (!button.checkVisibility({ checkVisibilityCSS: true }) || !button.getBoundingClientRect().width) continue;
      const label = name(button) || normalize(button.textContent);
      let context = "";
      for (let ancestor = button.parentElement; ancestor && ancestor !== main; ancestor = ancestor.parentElement) {
        if (ancestor.matches('article, section, li, [role="group"]') && name(ancestor)) { context = name(ancestor); break; }
      }
      context ||= refs(button, "aria-describedby") || "none";
      names.set(label, [...(names.get(label) ?? []), context]);
    }
    return [...names].filter(([, contexts]) => contexts.length > 1).map(([name, contexts]) => ({ name, contexts }));
  }, unique);
  const report = { screen, groups };
  onlyIds(JSON.stringify(report), "same-named actions", []);
  await testInfo.attach(`same-named-${screen}`, { body: JSON.stringify(report, null, 2), contentType: "application/json" });
  return groups;
}

/** The whole-surface browser floor, including shell, navigation, header and work mode. */
export async function bodyFloor(page: Page, present: Locator[] = []): Promise<void> {
  await expectExperienceFloor(page.locator("body"), { present });
}

/** Fresh-frame visits leave assistance closed and wait for settled attention before a contract measurement. */
export async function visitGateScreen(page: Page, screen: GateScreen, topic?: string): Promise<void> {
  const paths: Record<GateScreen, () => string> = {
    "sign-in": routes.login, home: routes.home, "not-found": routes.unknown,
    "topic-refused": () => routes.topic(topic!), "topic-overview": () => routes.topic(topic!),
    "topic-evidence": () => routes.evidence(topic!), "topic-understanding": () => routes.understanding(topic!),
    "topic-decision": () => routes.decision(topic!), "topic-concepts": () => routes.concepts(topic!),
    "topic-impact": () => routes.impact(topic!), "topic-artifacts": () => routes.artifacts(topic!),
    "topic-handoff": () => routes.handoff(topic!), "topic-client-relay": () => routes.clientRelay(topic!),
    "topic-settings": () => routes.sharingSettings(topic!),
  };
  if (screen.startsWith("topic-") && !topic) throw new Error(`A topic is required for ${screen}`);
  if (screen === "sign-in") { await openLogin(page); await clientReady(page); return; }
  if (screen === "topic-refused") { await refusedTopicRead(page, paths[screen](), topic!); return; }
  const showsAttention = screen === "home" || screen === "topic-overview" || screen === "topic-impact";
  const settled = showsAttention ? attentionRead<AttentionListRead>(page, screen === "home" ? null : topic!, () => true) : null;
  await page.goto(paths[screen]());
  await clientReady(page);
  if (screen === "home") {
    await homeReady(page);
    await reflected(page.getByRole("main"), "root");
  }
  else if (screen.startsWith("topic-")) {
    await readyCurrentArea(page);
    await expect(privatePanelToggle(page)).toHaveAttribute("aria-expanded", "false");
  } else await expect(page.getByRole("main").getByRole("heading", { level: 1 })).toBeVisible();
  if (settled) {
    const { list } = await settled;
    await expectGateAttentionApplied(page, screen, list);
  }
}

/**
 * A ready HTTP body is not a rendered list: match all visible keys, in order, and the loaded/empty state. The overview's one list holds every item
 * and marks its first as the next step (12.25 S3); with no item it says so once and marks none.
 */
export async function expectGateAttentionApplied(page: Page, screen: GateScreen, list: AttentionListRead): Promise<void> {
  await attentionText(page);
  const items = screen === "topic-impact" ? list.items.filter(reachesImpact) : list.items;
  await expect.poll(() => attention(page).locator("li[data-item-key]").filter({ visible: true }).evaluateAll(
    elements => elements.map(element => element.getAttribute("data-item-key")),
  )).toEqual(items.map(item => item.item_key));
  await expect(attentionItems(page)).toHaveCount(items.length);
  if (!items.length) await expect(attention(page).getByText(
    screen === "topic-impact" ? "Nothing here needs your action." : "Nothing needs your attention right now.",
    { exact: true },
  )).toBeVisible();
  if (screen === "topic-overview") {
    if (items.length) await expectNextStep(page, items[0].item_key);
    else await expect(attention(page).locator("[data-next-step]")).toHaveCount(0);
    for (const gone of ["No action is needed from you right now.", "No other actions."]) await expect(page.getByText(gone, { exact: true })).toHaveCount(0);
  }
}

/** The gate's mutation controls are isolated and always removed by their caller's finally block. */
export async function plantControl(page: Page, kind: "invisible" | "zero-size" | "off-screen" | "covered" | "transparent" | "undersized" | "translucent" | "clipped"): Promise<() => Promise<void>> {
  await page.evaluate(kind => {
    const host = document.createElement("div");
    host.id = "experience-planted-control";
    const button = document.createElement("button");
    button.className = "action-control action-control--secondary";
    button.textContent = "Planted experience control";
    button.style.cssText = "width:240px;height:48px";
    if (kind === "invisible") button.style.opacity = "0";
    if (kind === "translucent") button.style.opacity = "0.5";
    if (kind === "zero-size") button.style.cssText = "width:0;height:0;min-width:0;min-height:0;padding:0;border:0;overflow:hidden";
    if (kind === "off-screen") button.style.cssText += ";position:absolute;left:-9999px";
    if (kind === "transparent") button.style.color = "transparent";
    if (kind === "undersized") button.style.cssText = "width:30px;height:30px;min-width:0;min-height:0;padding:0;overflow:hidden";
    if (kind === "clipped") button.style.clipPath = "inset(50%)";
    host.append(button);
    document.querySelector("main")!.append(host);
    if (kind === "covered") {
      host.style.cssText = "position:fixed;left:10px;top:10px;z-index:2147483646";
      const cover = document.createElement("div");
      cover.style.cssText = "position:absolute;inset:0;z-index:1;background:white";
      host.append(cover);
    }
  }, kind);
  return async () => { await page.locator("#experience-planted-control").evaluate(element => element.remove()); };
}

export async function coverPrimary(action: Locator): Promise<() => Promise<void>> {
  await action.evaluate(element => element.scrollIntoView({ block: "center", inline: "nearest", behavior: "instant" }));
  await action.evaluate(element => {
    const box = element.getBoundingClientRect();
    const cover = document.createElement("div");
    cover.id = "experience-primary-cover";
    cover.style.cssText = `position:fixed;left:${box.left}px;top:${box.top}px;width:${box.width}px;height:${box.height}px;z-index:2147483647;background:white`;
    document.body.append(cover);
  });
  return async () => { await action.page().locator("#experience-primary-cover").evaluate(element => element.remove()); };
}

/** An untouched, empty, mounted textarea uses the same field class as product forms. */
export async function plantEmptyField(page: Page): Promise<{ control: Locator; remove: () => Promise<void> }> {
  await page.getByRole("main").evaluate(main => {
    const field = document.createElement("textarea");
    field.id = "experience-empty-field";
    field.className = "input-control__field";
    field.rows = 6;
    field.setAttribute("aria-label", "Planted empty field");
    main.append(field);
  });
  return {
    control: page.locator("#experience-empty-field"),
    remove: async () => { await page.locator("#experience-empty-field").evaluate(field => field.remove()); },
  };
}

export async function plantBudgetButtons(page: Page): Promise<{ unreachable: Locator; remove: () => Promise<void> }> {
  await page.getByRole("main").evaluate(main => {
    const host = document.createElement("div");
    host.id = "experience-budget-controls";
    for (let index = 0; index < 9; index++) {
      const button = document.createElement("button");
      button.className = "action-control";
      button.textContent = `Budget control ${index + 1}`;
      if (!index) button.tabIndex = -1;
      host.append(button);
    }
    main.append(host);
  });
  return {
    unreachable: page.locator("#experience-budget-controls > button").first(),
    remove: async () => { await page.locator("#experience-budget-controls").evaluate(element => element.remove()); },
  };
}

/** Reads the JSON attachments through a support seam so spec files never encode attachment-name structure. */
export function budgetAttachments(testInfo: TestInfo): string[] {
  return testInfo.attachments.filter(attachment => attachment.name.startsWith("budget-") && attachment.body).map(attachment => attachment.body!.toString());
}

/** The compact viewport of the I/O matrices: one column, the same focus order. */
export const compactViewport = { width: 390, height: 844 };

/** Nothing overflows sideways: neither the page nor `root` (an area screen), which stays inside the viewport's width. */
export async function noHorizontalOverflow(root: Locator): Promise<void> {
  const widths = await root.evaluate(area => {
    const box = area.getBoundingClientRect();
    return { page: document.documentElement.scrollWidth, viewport: document.documentElement.clientWidth, left: box.left, right: box.right, area: area.scrollWidth, areaClient: area.clientWidth };
  });
  expect(widths.page, "page width").toBeLessThanOrEqual(widths.viewport);
  expect(widths.left, "area left edge").toBeGreaterThanOrEqual(0);
  expect(widths.right, "area right edge").toBeLessThanOrEqual(widths.viewport + 0.5);
  expect(widths.area, "area content width").toBeLessThanOrEqual(widths.areaClient);
}

/** Runs `check` at the context's default width and again at 390x844, each time with nothing overflowing `root` sideways; then restores the viewport. */
export async function atBothWidths(page: Page, root: Locator, check: () => Promise<void>): Promise<void> {
  const previous = page.viewportSize()!;
  // Positive control: the default is the wide layout, so the second pass is the only compact one.
  expect(previous.width).toBeGreaterThan(compactViewport.width);
  await check();
  await noHorizontalOverflow(root);
  await page.setViewportSize(compactViewport);
  try {
    await check();
    await noHorizontalOverflow(root);
  } finally {
    await page.setViewportSize(previous);
  }
}

/**
 * A router move focuses the main region twice: at once and again two animation frames after the area drew. Waits for the first, lets animation
 * frames pass and sees the main region still focused, so the next focus is the test's own and not taken from it a moment later.
 */
export async function mainSettled(page: Page): Promise<void> {
  await expect(mainContent(page)).toBeFocused();
  await page.evaluate(() => {
    const { promise, resolve } = Promise.withResolvers<void>();
    requestAnimationFrame(() => requestAnimationFrame(() => requestAnimationFrame(() => resolve())));
    return promise;
  });
  await expect(mainContent(page)).toBeFocused();
}

/**
 * The sequential focus order of the controls in `scope`: from its first tabbable control, `Tab` until the focus leaves it. (A scroll container
 * the browser makes focusable when it overflows is no control, so only links, buttons, fields, summaries and tabbable elements are named.)
 */
export async function focusOrder(page: Page, scope: Locator): Promise<string[]> {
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
export async function sameFocusOrder(page: Page, scope: Locator): Promise<void> {
  const previous = page.viewportSize()!;
  const wide = await focusOrder(page, scope);
  await page.setViewportSize(compactViewport);
  try {
    expect(await focusOrder(page, scope)).toEqual(wide);
  } finally {
    await page.setViewportSize(previous);
  }
}

/** Opens the home's on-demand topic form (when closed) and checks that focus moved to its title input. */
export async function openTopicForm(page: Page): Promise<void> {
  const toggle = page.getByRole("button", { name: "Open a topic", exact: true });
  const title = page.getByRole("textbox", { name: "Title", exact: true });
  if ((await toggle.getAttribute("aria-expanded")) === "false") {
    await toggle.click();
    await expect(toggle).toHaveAttribute("aria-expanded", "true");
    await expect(title).toBeFocused();
  }
  await expect(title).toBeVisible();
}

/** Opens a topic through the home form and returns its id. */
export async function openTopicFromHome(page: Page, title: string, purpose: string): Promise<string> {
  await openTopicForm(page);
  await page.getByRole("textbox", { name: "Title", exact: true }).fill(title);
  await page.getByRole("textbox", { name: "Purpose", exact: true }).fill(purpose);
  const opened = page.waitForResponse(response => response.request().method() === "POST" && /\/api\/open_topic(?!_)/.test(new URL(response.url()).pathname));
  await page.getByRole("button", { name: "Open topic", exact: true }).click();
  const response = await opened;
  expect(response.ok()).toBe(true);
  const result: { topic_id: string } = await response.json();
  return result.topic_id;
}

// Disclosures. A form inside a closed <details> is hidden from role queries; locate its disclosure by summary.
export const summaryOf = (details: Locator) => details.locator(":scope > summary");
export const disclosures = (scope: Scope) => scope.locator("details");
export const isOpen = (details: Locator) => details.evaluate(element => (element as HTMLDetailsElement).open);
const pageOf = (scope: Scope): Page => ("goto" in scope ? scope : scope.page());
/** A summary's own text: the whole summary, or the text part of a detail-disclosure summary (beside its direction symbol and limit note). */
const summaryNamed = (scope: Scope, summary: string, name: string) => {
  const exact = new RegExp(`^${name}$`);
  return scope.locator(summary, { hasText: exact }).or(scope.locator(summary, { has: pageOf(scope).locator(".detail-disclosure__text", { hasText: exact }) }));
};
/** The summary of any descendant disclosure whose text is exactly `name`; clicks it whether or not it is open. */
export const disclosureSummary = (scope: Scope, name: string) => summaryNamed(scope, "summary", name);
export const disclosureSummaryContaining = (scope: Scope, text: string | RegExp) => scope.locator("details > summary", { hasText: text });
/** The S-04 relation's earlier-versions disclosure. */
export const relationPrevious = (scope: Scope, number: number) => scope.locator(`details#relation-${number}-previous`);

/** The `<details>` whose own summary is exactly `name`. */
export function disclosure(scope: Scope, name: string): Locator {
  return disclosures(scope).filter({ has: summaryNamed(pageOf(scope), ":scope > summary", name) });
}

/** The `<details>` whose own summary is exactly `name`, opened if it was closed. */
export async function openDisclosure(scope: Scope, name: string): Promise<Locator> {
  const details = disclosure(scope, name);
  if (!(await isOpen(details))) await summaryOf(details).click();
  return details;
}

/** One sent workbench action, keyed by its variant (`{ ReviewClaim: { claim_id, … } }`). */
type SentAction = Record<string, Record<string, unknown>>;
/**
 * An on-demand authoring form on the shared form conventions (S-02, S-05, S-06, S-07, S-08, S-09, S-10): its opener's name, its first field (a
 * label, or a locator inside the form's region), the sentence beside the opener after a commit, and the id of the element the focus lands on.
 */
type OnDemandForm = {
  opener: string;
  /** A per-material form: its opener's accessible name is the visible label, `: ` and the material's title (`materialName`), so the caller names the material. */
  material?: true;
  /** The submit button's name when it differs from the form's name (`SubmitWait.submit` names one that carries the record, an S-10 update or mark). */
  submit?: string;
  first: string | ((region: Locator) => Locator);
  /** The form can open with no usable field (every box disabled, none to attach): then the opener keeps the focus. */
  mayOpenWithoutField?: true;
  /** The success sentence, or (S-09, S-10) the one the server's answer and the sent request decide. */
  outcome: string | ((result: CommitResult, sent: SentBody) => string);
  /**
   * `read` is the value of the ready read the refresh surface applied after the commit (`SubmitWait.refresh.applied`), when it waited for one;
   * `drafted` the link numbers of the read the form was drafted against (`fillChange` captures them for `Link meaning`).
   */
  landing: (action: SentAction, result: CommitResult, sent: SentBody, read: unknown, drafted: readonly number[] | undefined) => string;
  /** The commit ends the target's need for this form, so its opener is no longer drawn (a finished resolution, a decided objection, a marked draft). */
  removesOpener?: (action: SentAction, result: CommitResult) => boolean;
  /** The summary of the closed-by-default disclosure the opener sits in (`More private tools`): `form` opens it first. */
  within?: string;
};
/**
 * What a form's commit answered: a workbench command's target, (the private panel's insight and summary forms) the member's session, (S-06)
 * the public numbers and version of the concept, meaning or relation it recorded, (S-09) the participation objection, execution or
 * reconsideration it recorded with what the commit decided, (S-10) the number of the draft generated, updated or marked (`version`) or of
 * the delivery statement recorded, (S-11) the numbers of the question, statement, relay, no response, result relay or client response it
 * recorded (a correction's new wording `version`), or (S-12) the person's notification settings it saved (a sharing default answers nothing).
 */
type CommitResult = {
  target_id?: string; insights?: { insight_id: string; body: string }[]; summaries?: { summary_id: string }[];
  concept?: number; meaning?: number; relation?: number; version?: number;
  objection?: number; outcome?: ScopeObjectionResult["outcome"]; number?: number; held?: ExecutionResult["held"]; reconsideration?: number; closed?: boolean;
  delivery?: number;
  question?: number; statement?: number | null; supersedes?: number; relay?: number; no_response?: number; result_relay?: number; official_version?: number;
  review?: number; context_topic_version?: number;
};
/**
 * The request body the browser sent: a command (`request.action`, or the S-06, S-09, S-10 and S-11 request's own fields: an S-10 draft's `kind`
 * request text and the marked `version`, a delivery statement's `export`, an S-11 no response's `relay`), or the private panel forms' named
 * arguments (`body` of an insight).
 */
type SentBody = {
  request?: {
    action?: SentAction; meaning?: number | MeaningEndRead; target?: TargetChoice; target_snapshot?: number; relation?: number; link?: number;
    kind?: string; version?: number; export?: number; relay?: number;
  };
  body?: string;
};
/**
 * The element id a screen gives a record it must not name (the topic's claims, objections, invariants, materials and relations, S-07, the
 * private AI panel, the expert requests and the S-11 evidence material choices): its kind and the random tail (the last 12 hex digits) of its
 * id; the page carries no record identifier (AD-8). The two exceptions are the topic's id and the original download's address
 * (`originalHref`).
 */
export type RecordKind =
  | "claim" | "objection" | "invariant" | "material" | "share-material" | "claim-history" | "claim-history-content" | "invariant-history" | "objections-heading"
  | "review-claim" | "raise-objection" | "maintain-objection" | "resolve-objection" | "revise-invariant" | "revise-material" | "withdraw-material" | "delete-material" | "delete-progress" | "report-location"
  | "key-question" | "check" | "stance" | "qa" | "insight" | "summary" | "own-share" | "sent-request" | "incoming-request" | "breadth-depth-check" | "key-question-adopted";
/** The random tail of a record's identifier: the last 12 hex digits. */
export const recordTail = (id: string) => id.replace(/-/g, "").slice(-12);
export const recordAnchor = (kind: RecordKind, id: string) => `${kind}-${recordTail(id)}`;
/** The id of a relation's list item: its kind in lower case and hyphenated, then the tails of the two claims. */
export const relationAnchor = (kind: "Depends on" | "Disputes", from: string, to: string) =>
  `relation-${kind === "Depends on" ? "depends-on" : "disputes"}-${recordTail(from)}-${recordTail(to)}`;
/** The download address of a material's original (a server route, named by the material: the one record address the page carries). */
export const originalHref = (topic: string, material: string, version?: number) =>
  `/api/topics/${topic}/materials/${material}/original${version === undefined ? "" : `?version=${version}`}`;

/** The summary of the private AI panel's closed-by-default disclosure of its less frequent tools (opening a session, the check, insights, summaries). */
const PRIVATE_TOOLS = "More private tools";

/** The on-demand authoring forms by name. Each opens in place from its opener, closes on the server's confirmation and moves the focus to the new or changed item. */
const WORKBENCH_FORMS: Record<string, OnDemandForm> = {
  "Record claim": { opener: "Record a claim", first: "Claim body", outcome: "Claim recorded.", landing: (_, result) => recordAnchor("claim", result.target_id!) },
  "Review claim": { opener: "Review this claim", first: "Verification state", outcome: "Review recorded.", landing: action => recordAnchor("claim", String(action.ReviewClaim.claim_id)) },
  "Raise objection": { opener: "Raise an objection", first: "Target cited evidence", outcome: "Objection raised.", landing: (_, result) => recordAnchor("objection", result.target_id!) },
  "Maintain objection": { opener: "Maintain this objection", first: "Known reason", outcome: "Position recorded.", landing: action => recordAnchor("objection", String(action.MaintainObjection.objection_id)) },
  "Resolve objection": {
    opener: "Resolve this objection", first: "Resolution", outcome: "Resolution recorded.", landing: action => recordAnchor("objection", String(action.ResolveObjection.objection_id)),
    removesOpener: action => action.ResolveObjection.status === "Accepted" || action.ResolveObjection.status === "Rejected",
  },
  "Revise purpose": { opener: "Revise the purpose", first: "Purpose", outcome: "Purpose revised.", landing: () => "context-purpose" },
  "Revise profile": { opener: "Revise the profile", first: "Requirements", outcome: "Profile revised.", landing: () => "topic-profile" },
  "Propose invariant": { opener: "Propose an invariant", first: "Statement", outcome: "Invariant proposed.", landing: (_, result) => recordAnchor("invariant", result.target_id!) },
  "Revise invariant": { opener: "Revise this invariant", first: "Statement", outcome: "Invariant revised.", landing: action => recordAnchor("invariant", String(action.ReviseInvariant.invariant_id)) },
  "Relate claims": {
    opener: "Relate two claims", first: "From claim", outcome: "Relation recorded.",
    landing: ({ RelateClaim: relation }) => relationAnchor(relation.kind as "Depends on" | "Disputes", String(relation.claim_id), String(relation.related_claim_id)),
  },
  "Register material": {
    opener: "Register a material", first: region => region.getByRole("group", { name: "Material input", exact: true }).getByRole("radio", { checked: true }),
    outcome: "Material registered.", landing: (_, result) => recordAnchor("material", result.target_id!),
  },
  "Register new version": {
    opener: "Register a new version", material: true, first: region => region.locator('input[type="file"], textarea').first(), outcome: "New version registered.",
    landing: action => recordAnchor("material", String(action.ReviseMaterial.material_id)),
  },
  "Withdraw material": {
    opener: "Withdraw this material", material: true, first: "Reason", outcome: "Material withdrawn.", landing: action => recordAnchor("material", String(action.WithdrawMaterial.material_id)), removesOpener: () => true,
  },
  // It has no field: opening leaves the focus on the opener, and confirming turns the record into the progress row at the same anchor.
  "Request deletion of the original text": {
    opener: "Request deletion of the original text", material: true, submit: "Confirm deletion request", first: "Reason", mayOpenWithoutField: true,
    outcome: "Deletion requested. The original text can no longer be used; deletion is not confirmed yet.",
    landing: action => recordAnchor("material", String(action.RequestMaterialDeletion.material_id)), removesOpener: () => true,
  },
  "Report original location unavailable": {
    opener: "Report the original location unavailable", first: "Reason", outcome: "Original location reported unavailable.",
    landing: action => recordAnchor("material", String(action.ReportMaterialAccessLost.material_id)), removesOpener: () => true,
  },
  "Add key question": { opener: "Add a key question", first: "Key question", outcome: "Key question added.", landing: (_, result) => recordAnchor("key-question", result.target_id!) },
  "Check understanding": {
    opener: "Check your understanding", first: region => region.getByRole("textbox").first(), outcome: "Understanding check recorded.", landing: (_, result) => recordAnchor("check", result.target_id!),
  },
  "Record stance": { opener: "Record your stance", first: "Position", outcome: "Stance recorded.", landing: (_, result) => recordAnchor("stance", result.target_id!) },
  "Propose decision wording": {
    opener: "Propose a decision wording", first: "Decision wording", outcome: "Decision wording proposed.", landing: () => "decision-wording", removesOpener: () => true,
  },
  "Revise wording": { opener: "Revise the wording", first: "Decision wording", outcome: "New wording version recorded.", landing: () => "decision-wording" },
  "Your statement": { opener: "Record your statement", submit: "Submit statement", first: "Statement on this decision", outcome: "Statement recorded.", landing: () => "alignment-member-you" },
  // The private AI panel's on-demand forms, behind its `More private tools` disclosure: the commit answers with the member's session, and the
  // focus lands on the record it added.
  "Save insight": {
    opener: "Write a private insight", within: PRIVATE_TOOLS, first: "Insight", outcome: "Insight saved.",
    landing: (_, result, sent) => recordAnchor("insight", result.insights!.filter(item => item.body === sent.body).at(-1)!.insight_id),
  },
  "Generate summary": {
    // The form focuses its first usable box: Q&A 1 of the group `Q&A to summarize` (a historical Q&A's box is disabled and skipped), or (no Q&A yet) the first material to attach.
    opener: "Generate a summary", within: PRIVATE_TOOLS, first: region => region.locator("input:not([disabled])").first(), mayOpenWithoutField: true,
    outcome: "Summary generated.", landing: (_, result) => recordAnchor("summary", result.summaries!.at(-1)!.summary_id),
  },
  // The S-06 forms (crates/web/src/concept_forms.rs): the commit answers with public numbers, and the focus lands on the new or changed
  // concept, meaning, relation or link record of the concepts read that holds it. A retraction ends both forms of its record.
  "Create concept": { opener: "Create a concept", first: "Term", outcome: "Concept recorded.", landing: (_, result) => `concept-${result.concept}` },
  "Add meaning": { opener: "Add a meaning", first: "Meaning", outcome: "Meaning added.", landing: (_, result) => `meaning-${result.meaning}` },
  "Correct meaning": { opener: "Correct this meaning", first: "Meaning", outcome: "Meaning corrected.", landing: (_, result) => `meaning-${result.meaning}` },
  "Record relation": { opener: "Record a relation", first: "From meaning", outcome: "Relation recorded.", landing: (_, result) => `relation-${result.relation}` },
  "Correct relation": { opener: "Correct this relation", first: "From meaning", outcome: "Relation corrected.", landing: (_, result) => `relation-${result.relation}` },
  "Retract relation": {
    opener: "Retract this relation", first: "Change reason", outcome: "Relation retracted.", landing: (_, result) => `relation-${result.relation}`, removesOpener: () => true,
  },
  "Link meaning": { opener: "Link a meaning", first: "From meaning", outcome: "Link recorded.", landing: (_, __, sent, read, drafted) => recordedLink(sent, read, drafted) },
  "Correct link": { opener: "Correct this link", first: "From meaning", outcome: "Link corrected.", landing: (_, __, sent) => `link-${sent.request!.link}` },
  "Retract link": { opener: "Retract this link", first: "Change reason", outcome: "Link retracted.", landing: (_, __, sent) => `link-${sent.request!.link}`, removesOpener: () => true },
  // The S-09 forms (crates/web/src/impact_forms.rs): the commit answers with the public number of the participation objection, execution or
  // reconsideration, and the focus lands on that record once the read that holds it is drawn. The judgment form of objection `n` is in
  // `NUMBERED_FORMS` below (its name carries the number).
  "Object to the participation scope": {
    opener: "Raise a participation objection", submit: "Submit objection", first: "How the decision affects you", outcome: result => scopeRaisedLine(result.objection!),
    landing: (_, result) => `impact-scope-objection-${result.objection}`, removesOpener: () => true,
  },
  "Register execution": {
    opener: "Register an execution", first: "Execution name", outcome: result => `Execution ${result.number} registered.`, landing: (_, result) => `execution-${result.number}`,
  },
  "Record progress": { opener: "Add a progress note", first: "Progress note", outcome: "Progress recorded.", landing: (_, result) => `execution-${result.number}` },
  // A completion ends the execution: neither its progress nor its completion form is offered any more.
  "Record completion": {
    opener: "Record the completion", first: "Completion note", outcome: "Completion recorded.", landing: (_, result) => `execution-${result.number}`, removesOpener: () => true,
  },
  "State judgment": {
    opener: "State your judgment", first: region => region.getByRole("group", { name: "Judgment", exact: true }).getByRole("radio").first(),
    outcome: result => judgmentOutcome(result.held ?? null), landing: (_, result) => `execution-${result.number}`,
  },
  // The decision area's confirmation that no change is needed, after the open reconsideration's section; a confirmation that closed the
  // reconsideration lands on the official status line that says so.
  "Confirm no change needed": {
    opener: "Confirm that no change is needed", first: "Why no change is needed", outcome: result => noChangeOutcome(result.reconsideration!, result.closed!),
    landing: (_, result) => result.closed ? "decision-reconsideration-closed" : "decision-reconsideration", removesOpener: () => true,
  },
  // The S-10 forms (crates/web/src/{artifact_forms,handoff_area}.rs): a generation, update or mark answers with the number of the draft of the
  // kind its request names, and the focus lands on that draft (`li#artifact-draft-{slug}{n}`) once the artifacts read that holds it is drawn. An
  // update or a mark is drawn on its kind's newest draft and its submit button names the pinned version (passed as `SubmitWait.submit`); a
  // confirmed update leaves the newest draft with nothing to update, a confirmed mark leaves it marked, so neither opener is drawn after it.
  "Generate an artifact draft": {
    opener: "Generate a draft", submit: "Generate draft", first: "Draft kind",
    outcome: (result, sent) => `${artifactKinds[sent.request!.kind as ArtifactKind].label} draft v${result.version} generated.`,
    landing: (_, result, sent) => artifactDraftId(sent.request!.kind as ArtifactKind, result.version!),
  },
  "Update affected parts": {
    opener: "Update the affected parts", first: region => region.getByRole("button", { name: /^Update .+ draft v\d+$/ }),
    outcome: (result, sent) => `${artifactKinds[sent.request!.kind as ArtifactKind].label} draft v${result.version} created by the update.`,
    landing: (_, result, sent) => artifactDraftId(sent.request!.kind as ArtifactKind, result.version!), removesOpener: () => true,
  },
  "Mark as official artifact": {
    opener: "Mark this version as an official artifact", first: region => region.getByRole("checkbox"),
    outcome: (result, sent) => `${artifactKinds[sent.request!.kind as ArtifactKind].label} draft v${result.version} marked as an official artifact.`,
    landing: (_, result, sent) => artifactDraftId(sent.request!.kind as ArtifactKind, result.version!), removesOpener: () => true,
  },
  // The external handoff's choice: its submit previews the bundle (a read, `handoffPreview`), never a commit, so it has no success sentence;
  // the preview's result section takes the focus when it arrives.
  "Choose the handoff": {
    opener: "Choose what to hand off", submit: "Preview bundle", first: "External target",
    outcome: () => { throw new Error("Choose the handoff: a preview is a read with no success sentence; preview with handoffPreview"); },
    landing: () => "handoff-result",
  },
  // The S-11 forms (crates/web/src/{client_relay_area,client_relay_forms}.rs): each answers with the topic's own number of the question,
  // statement, relay or response it recorded, and the focus lands on that record once the client relay read that holds it is drawn (a relay or
  // no response record inside its question's closed `Relay records` history is shown first). The forms of question `n`, statement `s` and
  // result relay `k` are in `NUMBERED_FORMS` below when their name carries the number. A later statement supersedes its statement, which then
  // offers no later statement any more.
  "Add a question for the client": {
    opener: "Add a question", submit: "Save question", first: "Question for the client",
    outcome: result => `Question ${result.question} saved. No client answer is recorded yet.`, landing: (_, result) => `client-question-${result.question}`,
  },
  "Record a client opinion": {
    opener: "Record an opinion", submit: "Record opinion", first: "Client's words (verbatim)",
    outcome: result => opinionResult(result.statement!, result.context_topic_version),
    landing: (_, result) => `client-statement-${result.statement}`,
  },
  "Correct this record": {
    opener: "Correct a transcription error", submit: "Correct record", first: "Client's words (verbatim)",
    outcome: result => correctionResult(result.statement!, result.version!, result.context_topic_version), landing: (_, result) => `client-statement-${result.statement}`,
  },
  "Record what the client said later": {
    opener: "Record a later statement", submit: "Record later statement", first: "Client's words (verbatim)",
    outcome: result => laterResult(result.statement!, result.supersedes!, result.context_topic_version), landing: (_, result) => `client-statement-${result.statement}`,
    removesOpener: () => true,
  },
  // The result relay is recorded from its preview, drawn in the region its opener (`Preview the result relay`) opens; a confirmed relay closes it.
  // Opening it moves the focus to the preview region itself (its first field takes the focus only on a refused submit).
  "Record that this result was relayed to the client": {
    opener: "Preview the result relay", submit: "Record result relay", first: region => region.getByRole("region", { name: "Result relay preview", exact: true }),
    outcome: result => `Relay ${result.result_relay} of official version ${result.official_version} recorded. No client response is recorded yet.`,
    landing: (_, result) => `client-result-relay-${result.result_relay}`,
  },
  // The S-12 forms (crates/web/src/{settings_area,settings_forms}.rs): a sharing default is changed only by a designated administrator (no opener
  // otherwise) and lands on its permission-panel once the policy read shows the saved value; the notification settings land on theirs.
  "Workspace sharing default": {
    opener: "Change the workspace default", submit: "Save workspace default", first: "Workspace audience", outcome: "Sharing default saved.", landing: () => "settings-sharing",
  },
  "Topic sharing default": {
    opener: "Change the topic default", submit: "Save topic default", first: "Topic audience", outcome: "Sharing default saved.", landing: () => "settings-sharing",
  },
  "Your notification settings": {
    opener: "Change your notification settings", submit: "Save notification settings",
    first: region => region.getByRole("group", { name: "Expert requests", exact: true }).getByRole("radio", { checked: true }),
    outcome: "Notification settings saved.", landing: () => "notification-settings",
  },
};

/**
 * The on-demand forms whose name carries a number: the judgment form of participation objection `n` (`Judge objection {n}`; an accepted
 * judgment's sentence names the objector, so its caller passes it as `SubmitWait.outcome`), the delivery statement of export `n` on its
 * record row (`Record the delivery of export {n}`; a recorded delivery ends the row's need for it), and the S-11 forms of question `n` (its
 * answer, relay and no response: a recorded no response ends the relayed stage that offers it) and of result relay `k` (the client's response).
 */
const NUMBERED_FORMS: { name: RegExp; form: OnDemandForm }[] = [
  {
    name: /^Judge objection \d+$/,
    form: {
      opener: "Judge this objection", submit: "Submit judgment", first: region => region.getByRole("group", { name: "Judgment", exact: true }).getByRole("radio").first(),
      outcome: result => {
        if (result.outcome === "accepted") throw new Error("Judge objection: an accepted judgment names the objector; pass it as SubmitWait.outcome");
        return scopeJudgedLine(result.outcome ?? null, "");
      },
      landing: (_, result) => `impact-scope-objection-${result.objection}`, removesOpener: (_, result) => result.outcome !== null && result.outcome !== undefined,
    },
  },
  {
    name: /^Record the delivery of export \d+$/,
    form: {
      opener: "Record the delivery", submit: "Record delivery", first: "Delivered on", outcome: (_, sent) => `Delivery of export ${sent.request!.export} recorded.`,
      landing: (_, __, sent) => `handoff-record-${sent.request!.export}`, removesOpener: () => true,
    },
  },
  {
    name: /^Record the client's answer to question \d+$/,
    form: {
      opener: "Record the client's answer", submit: "Record answer", first: "Client's words (verbatim)",
      outcome: result => result.context_topic_version === undefined
        ? `Client answer recorded for question ${result.question} as statement ${result.statement}.`
        : contextResult(result.question!, result.statement!, result.context_topic_version),
      landing: (_, result) => `client-statement-${result.statement}`,
    },
  },
  {
    name: /^Record that question \d+ was relayed to the client$/,
    form: {
      opener: "Record a relay", submit: "Record relay", first: "Channel", outcome: result => relayResult(result.question!, result.relay!),
      landing: (_, result) => `client-question-relay-${result.relay}`,
    },
  },
  {
    name: /^Record that the client did not respond to question \d+$/,
    form: {
      opener: "Record no response", submit: "Record no response", first: "Checked on (UTC date)", outcome: (result, sent) => noResponseResult(result.question!, sent.request!.relay!),
      landing: (_, result) => `client-question-no-response-${result.no_response}`, removesOpener: () => true,
    },
  },
  {
    name: /^Record the client's response to relay \d+$/,
    form: {
      opener: "Record the client's response", submit: "Record client response", first: "Client's response",
      outcome: result => reviewResult(result.result_relay!, result.review!, result.context_topic_version), landing: (_, result) => `client-review-${result.review}`,
    },
  },
];

/**
 * Where a recorded link lands, by the product's rule (crates/web/src/form.rs `Landing::resolve`): a link's receipt carries no number (link
 * numbers belong to one read), so the read the page applied after the commit names it. The links that fit are those the drafted-against read
 * did not hold whose first version has the request's meaning end, target kind and recorded version, and — only when the read numbers the claims
 * as the request's `target_snapshot` did (or the target is no claim) — its target number. One that is still in force is the row; otherwise
 * (it was retracted since, or the claims were numbered anew and none or several fit) the focus is on the list of links itself.
 */
function recordedLink(sent: SentBody, read: unknown, drafted: readonly number[] | undefined): string {
  const { meaning, target, target_snapshot } = sent.request as { meaning: MeaningEndRead; target: TargetChoice; target_snapshot: number };
  if (!drafted) throw new Error("Link meaning: the links of the read the form was drafted against were not captured (fill it with fillLink)");
  const concepts = read as ConceptsRead | undefined;
  if (!concepts) throw new Error("Link meaning: no concepts read was applied after the commit");
  const numberedAlike = target.kind !== "claim" || concepts.target_snapshot === target_snapshot;
  const fits = concepts.links.filter(link => {
    const first = link.previous.at(-1) ?? link.current;
    return !drafted.includes(link.link)
      && first.meaning.concept === meaning.concept && first.meaning.meaning === meaning.meaning && first.meaning.version === meaning.version
      && first.target.kind === target.kind && first.target.recorded_version === target.version
      && (!numberedAlike || first.target.handle === target.handle);
  });
  if (fits.length === 1 && fits[0].retracted === null) return `link-${fits[0].link}`;
  // The read compares the numbers yet holds no such link: it is from before the commit, and the page would not have landed on it.
  if (fits.length === 0 && numberedAlike) throw new Error(`Link meaning: the read applied after the commit holds no new link of ${JSON.stringify({ meaning, target })}`);
  return "link-list";
}

/** The link numbers the page showed when each `Link meaning` form was filled (`fillChange`): the links of the read it was drafted against. */
const draftedLinks = new WeakMap<Locator, readonly number[]>();

/** The on-demand form named `name`. */
const namedForm = (name: string): OnDemandForm | undefined => WORKBENCH_FORMS[name] ?? NUMBERED_FORMS.find(entry => entry.name.test(name))?.form;

/** The on-demand form whose name or submit button is `name`. */
const onDemandForm = (name: string): OnDemandForm | undefined =>
  namedForm(name) ?? [...Object.values(WORKBENCH_FORMS), ...NUMBERED_FORMS.map(entry => entry.form)].find(entry => entry.submit === name);

/**
 * The material a per-material control acts on: its title and, when two or more materials the viewer sees share that title, its 1-based position
 * `n` among the `of` same-titled ones in list order.
 */
export type MaterialRef = { title: string; position?: { n: number; of: number } };

/** The accessible name of a per-material control (12.28): the visible `label` first, then `: {title}` and, for a repeated title, ` (n of m)`; Korean: ` (n/m)`. */
export function materialName(label: string, { title, position }: MaterialRef, locale: "en" | "ko" = "en"): string {
  const suffix = position ? (locale === "ko" ? ` (${position.n}/${position.of})` : ` (${position.n} of ${position.of})`) : "";
  return `${label}: ${title}${suffix}`;
}

/** The button `label` (`Open material`, `Close material`, `Register a new version`, `Withdraw this material`) of the material `material`, by its exact accessible name. */
export const materialAction = (scope: Scope, label: string, material: MaterialRef, locale: "en" | "ko" = "en"): Locator =>
  scope.getByRole("button", { name: materialName(label, material, locale), exact: true });

/** The `Reason for new version` field of the material `material`'s open version form, by its exact accessible name. */
export const versionReason = (scope: Scope, material: MaterialRef, locale: "en" | "ko" = "en"): Locator =>
  scope.getByLabel(materialName(locale === "ko" ? "새 버전의 이유" : "Reason for new version", material, locale), { exact: true });

/**
 * The opener of the on-demand form named `name` in `scope` (for asserting a blocked or open opener without opening it): the button of that name
 * that controls the form's region (an S-11 no response's opener and submit button share their name).
 */
export function formOpener(scope: Scope, name: string, material?: MaterialRef): Locator {
  const onDemand = namedForm(name);
  if (!onDemand) throw new Error(`formOpener: ${name} is not an on-demand form`);
  if (!!onDemand.material !== !!material) throw new Error(`formOpener: ${name} ${onDemand.material ? "needs the material it acts on" : "is not a per-material form"}`);
  return scope.getByRole("button", { name: material ? materialName(onDemand.opener, material) : onDemand.opener, exact: true }).and(pageOf(scope).locator("[aria-controls]"));
}

/**
 * The form named `name`, shown. An on-demand authoring form (`WORKBENCH_FORMS`) opens in place: when closed, its opener in `scope` opens it
 * (after the disclosure it sits in, when it has one), `aria-expanded` turns true and focus moves to its first field; the form is the one in
 * the region the opener controls. Every other form opens the disclosure whose summary is its name.
 */
export async function form(scope: Scope, name: string, material?: MaterialRef): Promise<Locator> {
  const onDemand = namedForm(name);
  if (!onDemand) return (await openDisclosure(scope, name)).getByRole("form", { name, exact: true });
  if (onDemand.within) await openDisclosure(scope, onDemand.within);
  const toggle = formOpener(scope, name, material);
  const region = pageOf(scope).locator(`[id="${await toggle.getAttribute("aria-controls")}"]`);
  if ((await toggle.getAttribute("aria-expanded")) === "false") {
    await toggle.click();
    await expect(toggle).toHaveAttribute("aria-expanded", "true");
    const field = typeof onDemand.first === "string" ? region.getByLabel(onDemand.first, { exact: true }) : onDemand.first(region);
    if (onDemand.mayOpenWithoutField && (await field.count()) === 0) await expect(toggle).toBeFocused();
    else await expect(field).toBeFocused();
  }
  const found = region.getByRole("form", { name, exact: true });
  await expect(found).toBeVisible();
  return found;
}

// Submitting a form. The wait differs per screen; `submitForm` performs one wait and each preset below is one old variant.
export type SubmitWait = {
  /** The POST whose response is awaited (registered before the click): the landing comes from the command and its result. */
  post: string;
  /**
   * A read that must finish after the commit; `afterPost`: only a read first issued after the POST response counts. `applied`: the surface whose
   * root `data-reflected-cursor` names the reflected read it applied; the landing then gets the ready read of that cursor issued in that window.
   */
  refresh?: { read: string; afterPost?: boolean; applied?: (page: Page) => Locator };
  settle?: (page: Page) => Promise<unknown>;
  /** The record the commit confirmed is no longer in the read that follows (a statement on a wording that was replaced meanwhile), so the focus has no record to land on. */
  noLanding?: true;
  /**
   * The success sentence when it depends on what the following read shows (an S-06 correction whose impact reached the decision says so), or on
   * the server's answer (an S-09 judgment that accepted an objection names its objector): then computed from the answer once it arrived.
   */
  outcome?: string | ((result: unknown, sent: SentBody) => string);
  /** The submit button's name when it carries the record the form is pinned to (an S-10 update or mark: `Update PRD draft v2`). */
  submit?: string;
  /**
   * Whether the opener stays after the commit when the form's own rule cannot tell from the answer: an S-10 update whose new draft is already
   * asked again by a change recorded meanwhile keeps its opener (`kept`).
   */
  opener?: "kept" | "removed";
  /**
   * The POST answers with an AI job's progress stream (`generate_sharing_summary`), whose body a spec never reads: the result is the member's
   * session, read the app's way once the form has closed on the outcome (`jobSession`).
   */
  streamed?: true;
};

/**
 * Submits the on-demand form `target` through its submit button (`name` is the form's name or, where they differ, its submit button's) and
 * waits for the server's confirmation: the form closes, its success sentence is beside its opener and the focus lands on the new or changed
 * item once the read that holds it is applied.
 */
export async function submitForm<R = { target_id: string }>(page: Page, target: Locator, name: string, wait: SubmitWait): Promise<R> {
  const onDemand = onDemandForm(name);
  if (!onDemand) throw new Error(`submitForm: ${name} is not an on-demand form`);
  // An on-demand form's id base: its region `{base}-form` holds the form (read before the commit, which may stop drawing the region).
  const base = (await target.evaluate(element => element.parentElement?.closest('div[id$="-form"]')?.id ?? "")).replace(/-form$/, "");
  expect(base, `${name}: the form is not inside its on-demand region`).toBeTruthy();
  // The check's submit button is drawn on the last question's step only (12.27): the press happens there.
  if (name === "Check understanding") await toLastQuestion(target);
  // Collect every candidate refresh read from before the click on (the read starts as soon as the commit completes and may arrive before the POST
  // response is handled here); the one waited for is picked once the POST's timing is known.
  const reads = wait.refresh ? collectReads(page, wait.refresh.read) : undefined;
  try {
    const [response] = await Promise.all([
      page.waitForResponse(candidate => candidate.request().method() === "POST" && candidate.url().includes(wait.post)),
      target.getByRole("button", { name: wait.submit ?? onDemand.submit ?? name, exact: true }).click(),
    ]);
    if (wait.streamed) expect(response.ok()).toBe(true);
    else expect(response.ok(), await response.text()).toBe(true);
    const submitted = response.request().timing();
    // `afterPost`: only a read first issued after the server answered the POST counts (it holds the commit: the server answers once it has committed);
    // otherwise any read from the click on. The answer's first byte is the mark, not the end of its body: the page reads again as soon as it has the
    // whole body, which for a small answer (a replayed receipt) is before the network stack reports the response finished.
    const after = wait.refresh?.afterPost ? submitted.startTime + Math.max(submitted.responseStart, 0) : -Infinity;
    const result = wait.streamed ? await jobSession(page, response, () => expect(target).toBeHidden()) : await response.json();
    const sent: SentBody = response.request().postDataJSON();
    // A command's action; the private panel's forms send named arguments, not an action.
    const action: SentAction = sent.request?.action ?? {};
    // The form closes on the server's confirmation, says so beside its opener, then moves the focus to the new or changed item once the read that holds it is applied.
    const toggle = page.locator(`#${base}-toggle`);
    const answer = result as CommitResult;
    if (wait.opener ? wait.opener === "removed" : onDemand.removesOpener?.(action, answer)) await expect(toggle).toHaveCount(0);
    else await expect(toggle).toHaveAttribute("aria-expanded", "false");
    await expect(target).toBeHidden();
    // The sentence is the shared form outcome (crates/web/src/form.rs `FormOutcome`: a success `FeedbackMessage`), announced as a status.
    const sentence = wait.outcome ?? onDemand.outcome;
    await expectFormOutcome(page, base, typeof sentence === "function" ? sentence(answer, sent) : sentence);
    const refreshed = reads ? await reads.first(after) : undefined;
    if (refreshed) await refreshed.finished();
    if (wait.settle) await wait.settle(page);
    if (wait.noLanding) return result as R;
    // The ready read the surface applied, for a landing that only a read can name (a recorded S-06 link).
    const surface = wait.refresh?.applied?.(page);
    const read: unknown = reads && surface ? await reads.applied(after, surface) : undefined;
    const landing = page.locator(`[id="${onDemand.landing(action, answer, sent, read, draftedLinks.get(target))}"]`);
    await expect(landing).toBeFocused();
    await expect(landing).toBeInViewport();
    return result as R;
  } finally {
    reads?.detach();
  }
}

/**
 * Collects the successful responses of `read` on `page` from now on. A reflected read answers `{"status":"pending"}` until it reflects its
 * minimum and the page then reads again, so such an answer is never the refresh. `first(after)` is the first collected response that is not
 * pending whose request started after `after` (ms since the epoch), waiting for one if none came yet; `applied(after, surface)` is the value of
 * the ready response started after `after` whose cursor `surface` shows it applied (as `appliedAfter` picks it); `detach` stops collecting.
 */
function collectReads(page: Page, read: string): {
  first: (after: number) => Promise<Response>; applied: (after: number, surface: Locator) => Promise<unknown>; detach: () => void;
} {
  type Collected = { response: Response; started: number; body: Promise<{ status?: string; cursor?: string; value?: unknown } | null> };
  const seen: Collected[] = [];
  const collect = (response: Response) => {
    // A read still in flight when the page closes rejects; that must not fail the test.
    if (response.ok() && response.url().includes(read)) seen.push({ response, started: response.request().timing().startTime, body: response.json().catch(() => null) });
  };
  page.on("response", collect);
  return {
    first: async after => {
      let found: Response | undefined;
      await expect.poll(async () => {
        for (const entry of seen) {
          if (entry.started > after && (await entry.body)?.status !== "pending") { found = entry.response; return true; }
        }
        return false;
      }, { message: `a ${read} response that is not pending, issued after ${after}` }).toBe(true);
      return found!;
    },
    applied: async (after, surface) => {
      let value: unknown;
      await expect.poll(async () => {
        const cursor = await surface.getAttribute("data-reflected-cursor");
        for (const entry of seen) {
          const body = entry.started > after ? await entry.body : null;
          if (cursor && body?.status === "ready" && body.cursor === cursor) { value = body.value; return true; }
        }
        return false;
      }, { message: `the ${read} read issued after ${after} that the surface applied` }).toBe(true);
      return value;
    },
    detach: () => { page.off("response", collect); },
  };
}

/** A workbench form: the authorized workbench read finishes and the workbench is ready. */
export const workbenchCommit: SubmitWait = { post: "submit_workbench", refresh: { read: "read_topic_workbench" }, settle: ready };
/** An S-07 form: the understanding read finishes and the understanding panel is ready. */
export const understandingCommit: SubmitWait = { post: "submit_understanding", refresh: { read: "read_topic_understanding" }, settle: page => readySurface(understanding(page)) };
/** An S-07 or S-08 form: the reflected read finishes and the form's panel (understanding or decision, each on its own area) is ready. */
export const decisionCommit = (kind: "understanding" | "agreement"): SubmitWait => ({
  post: `submit_${kind}`, refresh: { read: `read_topic_${kind}_reflected` },
  settle: page => readySurface(kind === "understanding" ? understanding(page) : decisionPanel(page)),
});
/** A form of any module whose refresh read must start after the POST response, then the form's area is ready (`ready`, `readyUnderstanding` or `readyDecision`). */
export const topicCommit = (kind: "workbench" | "understanding" | "agreement"): SubmitWait => ({
  post: `submit_${kind}`, refresh: { read: kind === "workbench" ? "read_topic_workbench" : `read_topic_${kind}_reflected`, afterPost: true },
  settle: kind === "workbench" ? ready : kind === "understanding" ? readyUnderstanding : readyDecision,
});
/** An S-07 or S-08 form: the reflected read finishes and the panel has applied it (`submitTo`). */
export const panelCommit = (kind: "understanding" | "agreement"): SubmitWait => ({
  post: `submit_${kind}`, refresh: { read: `read_topic_${kind}_reflected` },
  settle: page => reflected(kind === "understanding" ? understanding(page) : decisionPanel(page)),
});
/** A POST to `endpoint` only. */
export const endpointCommit = (endpoint: string): SubmitWait => ({ post: endpoint });
/** A POST to an AI job's `endpoint`, answered by its progress stream (`SubmitWait.streamed`). */
export const jobCommit = (endpoint: string): SubmitWait => ({ post: endpoint, streamed: true });
/** A POST to `submit_{module}` only. */
export const moduleCommit = (module: string): SubmitWait => ({ post: `submit_${module}` });
/**
 * An S-06 form posting to `endpoint`: the frame's concepts read issued after the POST response finishes (it holds the commit), then the concepts
 * area is ready; `outcome` is the success sentence when the read decides it.
 */
export const conceptCommit = (endpoint: string, outcome?: string): SubmitWait => ({
  post: endpoint, refresh: { read: "read_concepts_reflected", afterPost: true, applied: conceptsPanel }, settle: readyConcepts, outcome,
});
/**
 * An S-09 participation scope form posting to `endpoint`: the frame's impact read issued after the POST response finishes (it holds the
 * commit), then the impact area is ready; `outcome` is the success sentence when the caller knows more than the answer (the objector).
 */
export const impactCommit = (endpoint: string, outcome?: SubmitWait["outcome"]): SubmitWait => ({
  post: endpoint, refresh: { read: "read_impact_review_reflected", afterPost: true }, settle: readyImpact, outcome,
});
/** An S-09 execution form posting to `endpoint`: the frame's executions read issued after the POST response finishes, then the impact area is ready. */
export const executionCommit = (endpoint: string): SubmitWait => ({
  post: endpoint, refresh: { read: "read_executions_reflected", afterPost: true }, settle: readyImpact,
});
/** The decision area's confirmation that no change is needed: the decision read issued after the POST response finishes, then the decision area is ready. */
export const noChangeCommit: SubmitWait = {
  post: "confirm_no_change_needed", refresh: { read: "read_topic_agreement_reflected", afterPost: true }, settle: readyDecision,
};
/**
 * An S-10 artifact form (generation, update, mark) posting to `endpoint`: the frame's artifacts read issued after the POST response finishes (it
 * holds the commit), then the artifact drafts screen is ready; `submit` names an update's or a mark's pinned version.
 */
export const artifactCommit = (endpoint: "generate_artifact" | "update_artifact" | "mark_artifact", submit?: string): SubmitWait => ({
  post: endpoint, refresh: { read: "read_artifacts_reflected", afterPost: true }, settle: readyArtifacts, submit,
});
/** The delivery statement of an export: the frame's handoff read issued after the POST response finishes, then the external handoff screen is ready. */
export const deliveryCommit: SubmitWait = {
  post: "confirm_handoff_delivery", refresh: { read: "read_handoff_candidates_reflected", afterPost: true }, settle: readyHandoff,
};
/**
 * An S-12 form posting to `endpoint` (`set_sharing_default` or `set_notification_settings`): the settings screen is ready; the landing waits for
 * the read that shows the saved value.
 */
export const settingsCommit = (endpoint: "set_sharing_default" | "set_notification_settings"): SubmitWait => ({ post: endpoint, settle: readySettings });

/**
 * Submits the filled S-09 form `target` named `name` as `submitForm` does with `wait` (it closes, says so beside its opener and the focus lands
 * on the new or changed record) and returns the request the browser sent with the server's answer.
 */
export async function impactSubmit<P, R>(page: Page, target: Locator, name: string, wait: SubmitWait): Promise<{ payload: { request: P }; request: Request; result: R }> {
  const posted = page.waitForResponse(candidate => candidate.request().method() === "POST" && candidate.url().includes(wait.post));
  const result = await submitForm<R>(page, target, name, wait);
  const request = (await posted).request();
  return { payload: request.postDataJSON() as { request: P }, request, result };
}

export function commit(page: Page, target: Locator, name: string): Promise<{ target_id: string }> {
  return submitForm(page, target, name, workbenchCommit);
}

/** Submits an S-07 or S-08 form, then waits for its committed status and the panel's refreshed read. */
export function submitTo(page: Page, target: Locator, name: string, kind: "understanding" | "agreement"): Promise<{ target_id: string }> {
  return submitForm(page, target, name, panelCommit(kind));
}

/**
 * Captures topic text only after the independent sections of the current area settle (the overview's client relay line of its area status;
 * the decision area's decision panel, wording suggestions and open reconsideration; the impact area's impact review and executions); keeps
 * all role-specific content unchanged.
 */
export async function settledTopicText(page: Page, scope: Locator = page.locator("main")): Promise<string> {
  const area = topicAreaOf(page)?.area;
  if (area === "overview") {
    // The overview always draws the client relay line; the frame's summary read behind it settles after the overview's.
    const summary = relaySummary(page);
    await expect(summary).toBeVisible();
    await expect(relaySummaryCounts(page)).toBeVisible();
    await expect(summary).not.toContainText(relayStatusLoading);
  }
  if (area === "impact") await readyImpact(page);
  if (area === "evidence") {
    // The received shares load after the workbench read; a snapshot taken before that differs from one taken after.
    const shared = page.getByRole("region", { name: "Shared with you", exact: true });
    await expect(shared).toBeVisible();
    await expect(shared).not.toContainText("Reading shared content…");
  }
  if (area === "decision") {
    const decision = decisionPanel(page);
    await expect(decision).not.toContainText("Loading decision");
    if (await decision.getByRole("heading", { name: /^Decision wording v/ }).count()) {
      await expect(wordingClarification(page).getByRole("heading", { name: "AI wording suggestions (private)", exact: true })).toBeVisible();
    }
    // An open reconsideration (5.8) renders its causes and tally from the same decision read; wait until its section is complete.
    const reconsideration = reconsiderationPanel(page);
    if (await reconsideration.count()) {
      await expect(reconsideration.locator("#decision-reconsideration-causes > li").first()).toBeVisible();
      await expect(reconsideration.locator("#decision-no-change-tally")).toBeVisible();
    }
  }
  return scope.innerText();
}

export function run(args: string[], env: NodeJS.ProcessEnv = process.env): string {
  return execFileSync(process.env.IDEAPOT_CLI!, args, { encoding: "utf8", env, stdio: ["ignore", "pipe", "pipe"] });
}

export async function noLeaks(page: Page, secrets: string[]) {
  // A failure names the surface and the position of the value, never the value: it may be a credential.
  for (const [surface, text] of [["page content", await page.content()], ["accessibility snapshot", await page.locator("body").ariaSnapshot()], ["title", await page.title()]]) {
    const found = secrets.flatMap((secret, index) => (text.includes(secret) ? [`${surface} #${index}`] : []));
    expect(found).toEqual([]);
  }
}

export const SURFACE_CODE = /(?<![A-Za-z0-9_])S-(0[1-9]|1[0-2])(?![A-Za-z0-9_])/;
export const LEGACY_STYLE_NAMES = ["--color-surface-page", "--color-ink-soft", "--color-rule", "--color-focus-ring", "--font-document", ".dark", ".epistemic-badge", ".text-doc-body"];

/** Checks the same three user-facing surfaces as noLeaks. */
export async function noSurfaceCodes(page: Page): Promise<void> {
  for (const surface of [await page.content(), await page.locator("body").ariaSnapshot(), await page.title()]) {
    expect(surface).not.toMatch(SURFACE_CODE);
  }
}

/** Reads the stylesheet linked by the page, rather than a source-tree copy. */
export async function servedStylesheet(page: Page): Promise<string> {
  const href = await page.locator('link[rel="stylesheet"]').getAttribute("href");
  expect(href).not.toBeNull();
  const response = await page.request.get(new URL(href!, page.url()).href);
  expect(response.status()).toBe(200);
  return response.text();
}

/** An isolated owner for the strict home scan; its password exists only in the seed CLI's child environment. */
export function seedResidualScanAccount(): { handle: string; password: string } {
  const handle = `residual_scan_${randomUUID().replaceAll("-", "")}`;
  const password = randomUUID();
  run(["admin", "account", "create", "--handle", handle, "--password-env", "IDEAPOT_RESIDUAL_SCAN_PASSWORD"],
    { ...process.env, IDEAPOT_RESIDUAL_SCAN_PASSWORD: password });
  return { handle, password };
}

/** Visits an address that the router does not recognize. */
export async function openUnknown(page: Page): Promise<void> {
  await page.goto(routes.unknown());
  await expect(page.getByRole("main")).toBeVisible();
}


export async function replay(page: Page, request: Request, body: unknown) {
  return replayText(page, request, JSON.stringify(body));
}

/** No understanding check, stance or decision wording yet: the understanding area shows none, the decision area says so; then returns to the area it started on. */
export async function noUnderstanding(page: Page) {
  const start = topicAreaOf(page)?.area;
  if (!start) throw new Error(`noUnderstanding: ${page.url()} is not one of a topic's ten addresses`);
  const noneShown = async () => {
    await expect(page.getByText(/^Aligned at Topic/)).toHaveCount(0);
    await expect(page.getByText(/^Not aligned yet at Topic/)).toHaveCount(0);
    await expect(page.getByText("Current stance", { exact: true })).toHaveCount(0);
  };
  await goToArea(page, "understanding");
  const record = understanding(page);
  await expect(record).toHaveAttribute("data-hydrated", "true");
  await expect(record.getByRole("article")).toHaveCount(0);
  await expect(keyQuestions(record)).toHaveCount(0);
  await noneShown();
  await goToArea(page, "decision");
  await noneShown();
  await expect(decisionPanel(page).getByRole("heading", { name: "No decision wording yet", exact: true })).toBeVisible();
  await goToArea(page, start);
}

/** The environment of the operator's commands: `process.env` with the recovery record the test-only `IDEAPOT_E2E_RECOVERY_S3_*` variables name (a deletion request is recorded only with it). */
export function recoveryEnv(): NodeJS.ProcessEnv {
  const env: NodeJS.ProcessEnv = { ...process.env };
  for (const name of ["ENDPOINT", "BUCKET", "ALLOW_HTTP", "ACCESS_KEY_ID", "SECRET_ACCESS_KEY"]) {
    const value = process.env[`IDEAPOT_E2E_RECOVERY_S3_${name}`];
    if (!value) throw new Error(`Set IDEAPOT_E2E_RECOVERY_S3_${name} (docker-compose.yml, e2e/compose-pilot-e2e.yml)`);
    env[`IDEAPOT_RECOVERY_S3_${name}`] = value;
  }
  return env;
}

/**
 * Runs one workbench command through the CLI as `as` and returns its JSON result (the target record and the commit's cursor).
 * `options.commandId` names the command (a spec that must compute what the command's id derives); `options.env` is the CLI's environment (default `process.env`).
 */
export function workbench(directory: string, topic: string, as: string, action: unknown, options: { env?: NodeJS.ProcessEnv; commandId?: string } = {}): { target_id: string; cursor: string } {
  const path = join(directory, `${randomUUID()}.json`);
  writeFileSync(path, JSON.stringify({ command_id: options.commandId ?? randomUUID(), topic_id: topic, action }));
  return JSON.parse(run(["admin", "workbench", "--as", as, "--command", path], options.env ?? process.env));
}

/** The material a `RegisterMaterial` command registers; no original location unless `original_location` is given. */
export type RegisteredMaterial = { filename: string; title: string; body: string; audience: string; original_location?: string };

/** Registers `material` through the CLI as `as` (no source revision or authoring time). */
export function registerMaterial(directory: string, topic: string, as: string, material: RegisteredMaterial) {
  const { filename, title, body, audience, original_location = null } = material;
  return workbench(directory, topic, as, { RegisterMaterial: { filename, title, body, audience, original_location, source_revision: null, authored_at_micros: null } });
}

export function register(directory: string, topic: string, title: string) {
  return registerMaterial(directory, topic, "tracer_owner", { filename: "fence.md", title, body: `# ${title}`, audience: "Topic members" });
}

/** The private AI panel. Closed it is hidden (its contents stay mounted but are outside the accessibility tree), so every role query inside it needs `openPrivatePanel` first after a page load. */
export const privatePanel = (page: Page) => page.getByRole("region", { name: "Private AI facilitation", exact: true });
export const askButton = (page: Page) => privatePanel(page).getByRole("button", { name: "Ask privately", exact: true });
export const questionInput = (page: Page) => privatePanel(page).getByRole("textbox", { name: "Question", exact: true });
export const remaining = (page: Page) => privatePanel(page).getByText(/^Remaining questions: \d+$/);
/** The session block's status line saying exactly `sentence` (`Question budget exhausted. …`, `The session is paused. …`): the same sentence also explains the blocked actions, and the panel's empty lists are statuses too. */
export const sessionStatus = (page: Page, sentence: string) => privatePanel(page).getByRole("status").filter({ hasText: new RegExp(`^${escape(sentence)}$`) });
/** The panel's question form (always drawn, never closed): its status line says a refused, lost or unconfirmed-edited question. */
export const askForm = (page: Page) => privatePanel(page).getByRole("form", { name: "Ask the AI privately", exact: true });
/** The context header's button that opens and closes the private AI panel (on the topic's ten addresses). */
export const privatePanelToggle = (page: Page) => contextHeader(page).getByRole("button", { name: "Private questions", exact: true });

/** Opens the private AI panel from the context header when it is closed (a page load or another topic starts it closed; an area move keeps it open), then requires it open and shown. */
export async function openPrivatePanel(page: Page): Promise<void> {
  const toggle = privatePanelToggle(page);
  if ((await toggle.getAttribute("aria-expanded")) === "false") await toggle.click();
  await expect(toggle).toHaveAttribute("aria-expanded", "true");
  await expect(privatePanel(page)).toBeVisible();
}

/** Opens the private AI panel and its closed-by-default `More private tools` disclosure (opening a session, the check, insights, summaries); returns the disclosure. */
export async function openPrivateTools(page: Page): Promise<Locator> {
  await openPrivatePanel(page);
  const tools = await openDisclosure(privatePanel(page), PRIVATE_TOOLS);
  await expect(tools).toHaveJSProperty("open", true);
  return tools;
}

/**
 * Opens the member's private session from `More private tools`: `always` presses `Open private session` (there must be none yet);
 * `if-shown` presses it only while the panel offers it (no session yet) and does nothing when the session is open. Either way the session's
 * budget line is then shown and `Ask privately` can be used. (The first `Ask privately` also opens the session; `ask` relies on that.)
 */
export async function openSession(page: Page, start: "if-shown" | "always" = "if-shown") {
  await openPrivatePanel(page);
  // The opener stays mounted inside the closed disclosure, so its presence is read from the markup, not the accessibility tree.
  if (start === "always" || (await privatePanel(page).locator("#open-private-session").count())) {
    await openPrivateTools(page);
    await privatePanel(page).getByRole("button", { name: "Open private session", exact: true }).click();
  }
  await expect(remaining(page)).toBeVisible();
  await expect(askButton(page)).toBeEnabled();
}

/** Opens the question form's closed-by-default `Advanced: facilitation mode` disclosure; returns its mode box (`facilitationMode`). */
export async function openFacilitationMode(page: Page): Promise<Locator> {
  await openPrivatePanel(page);
  const options = await openDisclosure(privatePanel(page), "Advanced: facilitation mode");
  await expect(options).toHaveJSProperty("open", true);
  return facilitationMode(page);
}

/** Chooses the facilitation mode `value` (`""`: General, no particular mode) in the question form's advanced disclosure. */
export async function chooseFacilitationMode(page: Page, value: string): Promise<void> {
  await (await openFacilitationMode(page)).selectOption(value);
}

// Task measurements of the private panel (report only, `task-…` attachments in the experience report).
/** One measurement: the user inputs a scripted minimum path took (`actions`) or the controls visible in the panel (`controls`), against its target. */
export type TaskMeasurement = { task: string; target: number; context: Record<string, string | number>; viewport: string } & ({ actions: number } | { controls: number });

/** Counts the user inputs of a task: `act` performs one (a click, a fill of the whole text, a check, a choice or a key press) and adds 1. */
export function countedActions() {
  let count = 0;
  return {
    async act<T>(input: () => Promise<T>): Promise<T> {
      count += 1;
      return input();
    },
    get count() { return count; },
  };
}

/** The controls a person sees in `region`: the visible buttons, links, text boxes, choice boxes, checkboxes, radios and disclosure summaries. */
export async function visibleControls(region: Locator): Promise<number> {
  let count = 0;
  for (const role of ["button", "link", "textbox", "combobox", "checkbox", "radio"] as const) {
    for (const control of await region.getByRole(role).all()) if (await control.isVisible()) count += 1;
  }
  for (const summary of await region.locator("summary").all()) if (await summary.isVisible()) count += 1;
  return count;
}

/** Attaches one task measurement as `task-{task}` with the test it came from (no record identifier may be in it); the test's result never depends on it. */
export async function reportTask(testInfo: TestInfo, entry: TaskMeasurement): Promise<void> {
  const report = { ...entry, origin: `${basename(testInfo.file)}: ${testInfo.title}` };
  onlyIds(JSON.stringify(report), "task measurement", []);
  await testInfo.attach(`task-${entry.task}`, { body: JSON.stringify(report, null, 2), contentType: "application/json" });
  const measured = "actions" in entry ? `${entry.actions} actions` : `${entry.controls} controls`;
  console.log(`[task] ${entry.task}: ${measured} (target <= ${entry.target})`);
}

// Layout measurements (12.25 S9, report only, `screen-measure-…` attachments in the experience report; progress-tracer.spec.ts's own `layout-…`
// attachments are not the report's).
/** One measurement in CSS pixels (a box's height, or an edge in window coordinates) against its report-only target (`px` at most `target`). */
export type LayoutMeasurement = { measure: string; px: number; target: number; viewport: string; context: Record<string, string | number> };

/** Attaches one layout measurement as `screen-measure-{measure}` with the test it came from (no record identifier may be in it); the test's result never depends on it. */
export async function reportLayout(testInfo: TestInfo, entry: LayoutMeasurement): Promise<void> {
  const report = { ...entry, px: Math.round(entry.px * 100) / 100, origin: `${basename(testInfo.file)}: ${testInfo.title}` };
  onlyIds(JSON.stringify(report), "layout measurement", []);
  await testInfo.attach(`screen-measure-${entry.measure}`, { body: JSON.stringify(report, null, 2), contentType: "application/json" });
  console.log(`[screen-measure] ${entry.measure}: ${report.px}px (target <= ${entry.target}) ${entry.viewport} ${JSON.stringify(entry.context)}`);
}

// An AI job's response (14.1, 14.2): a progress stream the page reads as it arrives (crates/wire/src/progress.rs) — the private question's
// `ask_topic_ai`, the summary's `generate_sharing_summary`, the check's `check_topic_breadth_depth` and the wording suggestion's
// `suggest_wording_clarification`. Chromium keeps no body of a stream the page reads, and never reports one finished when the page stops reading
// at its outcome, so no spec reads such a response's body or waits for it to finish: `jobSession` reads the session the app's way once the
// outcome has landed on the screen, `jobDirectly` sends the app's request itself and reads the whole stream, and `jobRefusal` reads the code a
// request is refused with that way. A refusal is the stream's outcome, so the response is a 200 whatever the outcome.
/** One frame of a job's stream: a stage the job entered, or its one outcome, last. */
export type JobFrame =
  | { frame: "Progress"; schema_version: number; job: string; stage: string; elapsed_s: number }
  | { frame: "Completed"; schema_version: number; outcome: { Answered: { session: unknown } } | { Refused: string } };

/** Reads a whole job stream: the magic `IPF1`, then per frame a big-endian u32 length and that many bytes of JSON; anything else fails. */
export function decodeJobFrames(body: Buffer): JobFrame[] {
  if (body.subarray(0, 4).toString("latin1") !== "IPF1") throw new Error(`The job response is not a progress stream: ${body.toString("utf8")}`);
  const frames: JobFrame[] = [];
  let at = 4;
  while (at < body.length) {
    if (at + 4 > body.length) throw new Error(`The job response ends inside a frame length at byte ${at}`);
    const length = body.readUInt32BE(at);
    at += 4;
    if (at + length > body.length) throw new Error(`The job response ends inside a ${length}-byte frame at byte ${at}`);
    frames.push(JSON.parse(body.subarray(at, at + length).toString("utf8")));
    at += length;
  }
  return frames;
}

/** The one `Completed` of `frames`, which must be their last. */
function completedOf(frames: JobFrame[]): Extract<JobFrame, { frame: "Completed" }> {
  const completed = frames.filter((frame): frame is Extract<JobFrame, { frame: "Completed" }> => frame.frame === "Completed");
  expect(completed, JSON.stringify(frames)).toHaveLength(1);
  expect(frames.at(-1), JSON.stringify(frames)).toBe(completed[0]);
  return completed[0];
}

/** The session a whole stream answered with: exactly one `Completed`, last, saying `Answered`. */
export function answeredSession<S>(frames: JobFrame[]): S {
  const { outcome } = completedOf(frames);
  if (!("Answered" in outcome)) throw new Error(`The job was not answered: ${JSON.stringify(outcome)}`);
  // The stream's session is the app's `AiSessionWire`; each spec names the part of it it reads.
  return outcome.Answered.session as S;
}

/**
 * Sends `body` to the job's server function as the app sent `request` (its address and content type, with the page's cookies and Origin) and
 * reads the whole stream once it has ended. Refusals arrive in the stream too, so the status is 200 whatever the outcome.
 */
export async function jobDirectly(page: Page, request: Request, body: unknown): Promise<JobFrame[]> {
  const response = await page.request.post(request.url(), {
    headers: { Origin: new URL(page.url()).origin, "Content-Type": request.headers()["content-type"] ?? "application/json" },
    data: JSON.stringify(body),
  });
  expect(response.status()).toBe(200);
  return decodeJobFrames(await response.body());
}

/** The code `body`, sent directly as the app sent `request` (`jobDirectly`), is refused with: the stream's one `Completed`, last, says `Refused`. */
export async function jobRefusal(page: Page, request: Request, body: unknown): Promise<string> {
  const { outcome } = completedOf(await jobDirectly(page, request, body));
  if (!("Refused" in outcome)) throw new Error(`The job was not refused: ${JSON.stringify(outcome)}`);
  return outcome.Refused;
}

/**
 * The private session the member of `page` has on the topic it shows (`null`: none yet), read as the app reads it: through the read that uses no
 * question, `load_topic_ai_reflected`, with the page's cookies, at the address the page itself used (every topic page reads it when it opens).
 * Not for a page whose clock is Playwright's (`page.clock`): its `performance` keeps no resource entries, so the address is never found.
 */
export async function privateSession<S>(page: Page): Promise<S | null> {
  const here = topicAreaOf(page);
  if (!here) throw new Error(`privateSession: ${page.url()} is not one of a topic's ten addresses`);
  // A topic page reads its private session when it opens; under load the page's own record of that request can land a moment after the
  // caller gets here, so the address is waited for (bounded and positive) instead of read once. No other request replaces it. `expect.poll`
  // hands nothing back, so the address is kept by the poll itself.
  const failure = `privateSession: ${page.url()} has not read its private session (no load_topic_ai_reflected request)`;
  let address: string | null = null;
  await expect.poll(async () => {
    address = await page.evaluate(() => performance.getEntriesByType("resource").map(entry => entry.name).find(name => name.includes("load_topic_ai_reflected")) ?? null);
    return address;
  }, { message: failure }).not.toBeNull();
  if (!address) throw new Error(failure);
  const response = await page.request.post(address, {
    headers: { Origin: new URL(page.url()).origin, "Content-Type": "application/json" },
    data: JSON.stringify({ topic_id: here.topic, minimum: null }),
  });
  const text = await response.text();
  expect(response.ok(), text).toBe(true);
  // `ReflectedReadWire` of (topic id, title, purpose, the member's session).
  const read = JSON.parse(text);
  expect(read.status, text).toBe("ready");
  return read.value[3];
}

/**
 * The session after the job `response` answered: once `landed` has seen its outcome on the screen, the session is read as the app reads it
 * (`privateSession`, no question used). It is the session the job's request named.
 */
export async function jobSession<S>(page: Page, response: Response, landed: () => Promise<unknown>): Promise<S> {
  expect(response.ok()).toBe(true);
  await landed();
  const sent = response.request().postDataJSON();
  // The question, check and suggestion send a request DTO; the summary sends its arguments by name.
  const sessionId: string = sent.request?.session_id ?? sent.session_id;
  const session = await privateSession<S & { session_id: string }>(page);
  expect(session?.session_id).toBe(sessionId);
  return session!;
}

/** The session after the question `response` answered: its Q&A has landed in the panel (`jobSession`), and the session holds the question. */
export async function askSession<S>(page: Page, response: Response): Promise<S> {
  const { request: asked } = response.request().postDataJSON();
  const session = await jobSession<S & { turns: { question: string }[] }>(page, response, () => expect(qaArticle(page, asked.question)).toBeVisible());
  expect(session.turns.map(turn => turn.question)).toContain(asked.question);
  return session;
}

/**
 * The code the question `response` was refused with: once the refusal is shown in the panel (its outcome reached the page), the same request (the same
 * command, which a refusal never records) is sent again directly (`jobRefusal`).
 */
export async function askRefusal(page: Page, response: Response): Promise<string> {
  expect(response.ok()).toBe(true);
  await expect(privatePanel(page).getByRole("alert")).toBeVisible();
  return jobRefusal(page, response.request(), response.request().postDataJSON());
}

export async function ask<S extends { remaining: number }>(page: Page, question: string): Promise<{ session: S }> {
  await openPrivatePanel(page);
  await expect(askButton(page)).toBeEnabled();
  await questionInput(page).fill(question);
  const pending = page.waitForResponse(response => response.request().method() === "POST" && response.url().includes("ask_topic_ai"));
  await askButton(page).click();
  const response = await pending;
  const session = await askSession<S>(page, response);
  await expect(questionInput(page)).toHaveValue("");
  await expect(privatePanel(page).getByRole("article").filter({ has: page.getByText(question, { exact: true }) })).toBeVisible();
  await expect(remaining(page)).toHaveText(`Remaining questions: ${session.remaining}`);
  return { session };
}

// The progress of an AI job (14.1, 14.2): the stages at the control that started it while its progress stream runs — beside `Ask privately` in
// its row, below every other job's control. `base` names the job's line: `ask-ai` (the private question's `Ask privately`), `breadth-depth`
// (`Run check`), `sharing-summary` (`Generate summary`) and `wording-clarification` (the decision screen's suggestion request, or its
// confirmation while that is shown).
/**
 * The progress line `base` (always drawn while the budget allows the job): the stage status, then the seconds outside it. `within` is the question
 * form by default; a spec reading another job or display language passes the region that holds that job's line.
 */
export const progressLine = (page: Page, within: Locator = askForm(page), base = "ask-ai") => within.locator(`[id="${base}-progress-line"]`);
/** The progress line's live region: the stage sentence only, empty while nothing is under way. */
export const progressStatus = (page: Page, within?: Locator, base?: string) => progressLine(page, within, base).getByRole("status");
/** The seconds waited, beside the status and outside it; absent while nothing is under way. */
export const progressElapsed = (page: Page, within?: Locator, base?: string) => progressLine(page, within, base).locator(".form-progress__elapsed");

/**
 * Records every text the progress status of line `base` takes from now on, a change at a time (the text it has now is not included); the getter
 * returns them in order. A page load ends the record. A line a job draws only while it runs (the automatic questions') is not on the page yet:
 * `optional` records it from the start, an absent line reading as empty text; the default requires the line to be there.
 */
export async function progressLog(page: Page, base = "ask-ai", presence: "required" | "optional" = "required"): Promise<() => Promise<string[]>> {
  const key = `ipProgressLog${randomUUID().replaceAll("-", "")}`;
  await page.evaluate(({ key, id, optional }) => {
    const read = () => document.getElementById(id)?.textContent ?? null;
    let last = read();
    if (last === null && !optional) throw new Error(`The page has no progress status #${id}`);
    last ??= "";
    const log: string[] = [];
    new MutationObserver(() => {
      const text = read() ?? "";
      if (text !== last) { log.push(text); last = text; }
    }).observe(document.body, { subtree: true, childList: true, characterData: true });
    Reflect.set(window, key, log);
  }, { key, id: `${base}-progress`, optional: presence === "optional" });
  return () => page.evaluate(key => [...Reflect.get(window, key)], key);
}

/** What `progressWrites` read: the status text when it began, then the text of the status after each batch of changes inside it, and of the seconds after each batch of changes beside it. */
export type ProgressWrites = { initial: string; status: string[]; elapsed: string[] };

/**
 * Records from now on every batch of DOM changes inside the progress status of line `base` (the text it holds afterwards, whether or not the
 * text differs from the one before: a rewrite of equal text is what a screen reader may announce again) and every batch of changes in the line
 * outside it (the seconds' text afterwards, empty when they are gone). A page load ends the record.
 */
export async function progressWrites(page: Page, base = "ask-ai"): Promise<() => Promise<ProgressWrites>> {
  const key = `ipProgressWrites${randomUUID().replaceAll("-", "")}`;
  await page.evaluate(({ key, id }) => {
    const status = () => document.getElementById(id);
    const line = document.getElementById(`${id}-line`);
    if (!line) throw new Error(`The page has no progress line #${id}-line`);
    // The node the status is now: replacing it (even with identical text) is a write to the live region, so its removal counts as a status change.
    const original = status();
    const writes = { initial: original?.textContent ?? "", status: [] as string[], elapsed: [] as string[] };
    new MutationObserver(records => {
      const inside = status();
      const replaced = records.some(record => original !== null && [...record.removedNodes].some(node => node === original || node.contains(original)));
      if (replaced || inside !== original || records.some(record => original !== null && original.contains(record.target))) writes.status.push(inside?.textContent ?? "");
      if (records.some(record => original === null || !original.contains(record.target))) writes.elapsed.push(line.querySelector(".form-progress__elapsed")?.textContent ?? "");
    }).observe(line, { subtree: true, childList: true, characterData: true, attributes: true });
    Reflect.set(window, key, writes);
  }, { key, id: `${base}-progress` });
  return () => page.evaluate(key => structuredClone(Reflect.get(window, key)) as { initial: string; status: string[]; elapsed: string[] }, key);
}

type Box = { x: number; y: number; width: number; height: number };
/** One reading of a job's progress line and the action row of its control, all taken in the same frame (viewport pixels). */
export type ProgressLayout = {
  viewport: { width: number; height: number };
  /**
   * Where the line stands: `beside` the control inside its row (the private question's), or `below` it, the row's next sibling (every other job's).
   * The box of the scope it was read in (a private panel, or the region of the decision screen's suggestions), the control (whatever its busy
   * label says), its row, the progress line, and the line's parent (the row beside, the form or the control's block below).
   */
  placement: "beside" | "below"; scope: Box; button: Box; row: Box; line: Box; container: Box;
  /** The control's id: which control the line belongs to. */
  control: string;
  /** The status's text, the seconds' text (`null`: not drawn), whether the seconds are inside the status and the focus inside the line. */
  status: string; elapsed: string | null; elapsedInStatus: boolean; focusInLine: boolean;
  /** The status's own `aria-live` (`null`: none, the polite default of `role=status`) and every id in the line, the line's own first. */
  statusLive: string | null; lineIds: string[];
  /** The control's text and its `aria-busy`. */
  buttonLabel: string; buttonBusy: string | null;
  /**
   * The line's computed line height and font size (px), its height in those lines, whether its text runs past its box, and the row's wrapping
   * and alignment.
   */
  lineHeight: number; fontSize: number; lines: number; lineOverflows: boolean; rowWrap: string; rowAlign: string;
};

/**
 * Measures the progress line `base` inside `scope` and its control's row at once, so a stage that changes between two reads cannot mix two
 * layouts. The row is the action row holding the line, or else the action row right before it; the control is the button the row holds directly.
 */
export async function progressLayout(scope: Locator, base: string): Promise<ProgressLayout> {
  return scope.evaluate((scope, base) => {
    const box = (element: Element) => { const rect = element.getBoundingClientRect(); return { x: rect.x, y: rect.y, width: rect.width, height: rect.height }; };
    const line = scope.querySelector(`[id="${base}-progress-line"]`);
    const status = line?.querySelector(`[id="${base}-progress"][role=status]`);
    const holding = line?.closest(".action-row");
    const before = line?.previousElementSibling;
    const row = holding ?? (before?.matches(".action-row") ? before : null);
    const button = row?.querySelector(":scope > button");
    const container = line?.parentElement;
    if (!line || !status || !row || !button || !container) throw new Error(`No progress line, status, row or control of ${base}`);
    const elapsed = line.querySelector(".form-progress__elapsed");
    const style = getComputedStyle(line);
    const rowStyle = getComputedStyle(row);
    const lineHeight = parseFloat(style.lineHeight);
    return {
      viewport: { width: window.innerWidth, height: window.innerHeight },
      placement: holding ? "beside" as const : "below" as const,
      scope: box(scope), button: box(button), row: box(row), line: box(line), container: box(container),
      control: button.id,
      status: status.textContent ?? "", elapsed: elapsed ? elapsed.textContent ?? "" : null,
      elapsedInStatus: elapsed !== null && status.contains(elapsed), focusInLine: line.contains(document.activeElement),
      statusLive: status.getAttribute("aria-live"), lineIds: [line, ...line.querySelectorAll("[id]")].map(element => element.id),
      buttonLabel: (button.textContent ?? "").trim(), buttonBusy: button.getAttribute("aria-busy"),
      lineHeight, fontSize: parseFloat(style.fontSize), lines: line.getBoundingClientRect().height / lineHeight,
      lineOverflows: line.scrollWidth > line.clientWidth + 1, rowWrap: rowStyle.flexWrap, rowAlign: rowStyle.alignItems,
    };
  }, base);
}

/**
 * Waits for the next response that `matches` takes whose body `accept` takes, and returns it with that body's text. The body is read once,
 * inside the predicate, as the response arrives: read again later it can be gone (a navigation drops the bodies of the document it leaves), so
 * the text returned is the one the predicate accepted. A response whose body cannot be read (one of a document already left) is not taken.
 */
export async function responseText(
  page: Page, matches: (candidate: Response) => boolean | Promise<boolean>, accept: (text: string) => boolean = () => true, timeout?: number,
): Promise<{ response: Response; text: string }> {
  const texts = new Map<Response, string>();
  const response = await page.waitForResponse(async candidate => {
    if (!(await matches(candidate))) return false;
    const text = await candidate.text().catch(() => null);
    if (text === null || !accept(text)) return false;
    texts.set(candidate, text);
    return true;
  }, { timeout });
  return { response, text: texts.get(response)! };
}

/**
 * Waits for the next response that `matches` takes whose body is a settled reflected read (`status: "ready"`) whose value `accept` takes, and
 * returns it with its body, read once as it arrived (`responseText`).
 */
export async function readyResponse<T>(
  page: Page, matches: (candidate: Response) => boolean | Promise<boolean>, accept: (value: T) => boolean, timeout?: number,
): Promise<{ response: Response; text: string; body: { status: "ready"; value: T; cursor: string } }> {
  const settled = (text: string) => {
    let body;
    try { body = JSON.parse(text); } catch { return false; }
    return body?.status === "ready" && accept(body.value);
  };
  const { response, text } = await responseText(page, matches, settled, timeout);
  return { response, text, body: JSON.parse(text) };
}

export async function incomingRead<T>(page: Page, topic: string, accept: (items: T[]) => boolean): Promise<{ items: T[]; text: string }> {
  const { text, body } = await readyResponse<T[]>(page, candidate => candidate.url().includes("read_incoming_expert_requests_reflected") && candidate.ok()
    && candidate.request().postDataJSON()?.topic_id === topic, accept);
  return { items: body.value, text };
}

/** Load a reflected read through its reload button and return the snapshot the surface applied: every ready read is remembered by cursor, and the surface's `data-reflected-cursor` picks which one was applied (see `appliedAfter`). */
export async function reloadReflected<T>(page: Page, surface: Locator, button: string, endpoint: string): Promise<T> {
  return (await appliedAfter<T>(page, surface, endpoint, () => surface.getByRole("button", { name: button, exact: true }).click())).value;
}

/**
 * The S-07, S-08, S-06, S-09 and S-10 panels have no reload of their own: the topic frame reads them, and the context header's `Read again`
 * reads every read the frame has started again. Presses it and returns the `endpoint` snapshot the panel `surface` applied, as `reloadReflected`
 * picks it (`at: "root"`: the surface itself carries the cursor, as the concepts area does).
 */
export async function readAgainReflected<T>(page: Page, surface: Locator, endpoint: string, at: "inside" | "root" = "inside"): Promise<T> {
  return (await readAgainApplied<T>(page, surface, endpoint, at)).value;
}

/**
 * `readAgainReflected` with the applied read's JSON text and cursor: what a screen reached by a router move inside the frame shows after its
 * reads were started on an earlier visit (the move itself starts no read, so `open…` helpers that wait for one do not apply).
 */
export async function readAgainApplied<T>(page: Page, surface: Locator, endpoint: string, at: "inside" | "root" = "inside"): Promise<AppliedRead<T>> {
  return appliedAfter<T>(page, surface, endpoint, () => readAgainButton(page).click(), at);
}

/**
 * Runs `reload`, then waits until the surface applies one of the ready `endpoint` reads that arrived meanwhile and returns it. Every ready
 * read is remembered by cursor (only those whose value `accept` takes, when it is given: a set of reads the surface may apply, whichever
 * of them comes last), and the surface's `data-reflected-cursor` picks which one was applied. A read the page applies that `accept` does
 * not take is not a result: the wait goes on until the surface shows one it does.
 */
async function appliedAfter<T>(
  page: Page, surface: Locator, endpoint: string, reload: () => Promise<void>, at: "inside" | "root" = "inside", accept: (value: T) => boolean = () => true,
): Promise<AppliedRead<T>> {
  const snapshots = new Map<string, AppliedRead<T>>();
  const remember = async (response: Response) => {
    if (!response.ok() || !response.url().includes(endpoint)) return;
    // A read still in flight when the page closes rejects; that must not fail the test.
    const dto = await response.json().catch(() => null);
    if (dto?.status === "ready" && accept(dto.value)) snapshots.set(dto.cursor, { value: dto.value, text: JSON.stringify(dto), cursor: dto.cursor });
  };
  page.on("response", remember);
  try {
    await reload();
    let applied: AppliedRead<T> | undefined;
    await expect.poll(async () => {
      const cursor = await (at === "root" ? surface : surface.locator("[data-reflected-cursor]")).getAttribute("data-reflected-cursor");
      applied = cursor ? snapshots.get(cursor) : undefined;
      return applied !== undefined;
    }).toBe(true);
    return applied!;
  } finally {
    page.off("response", remember);
  }
}

export async function events(page: Page) { return page.evaluate(() => window.sseProbeEvents); }
export async function kinds(page: Page) { return (await events(page)).map(entry => entry.notification.kind); }

/** Searches decoded JSON string values, including multiline text that serialization would escape. */
export function containsJsonString(value: unknown, text: string): boolean {
  if (typeof value === "string") return value.includes(text);
  if (Array.isArray(value)) return value.some(item => containsJsonString(item, text));
  if (value !== null && typeof value === "object") {
    return Object.values(value as Record<string, unknown>).some(item => containsJsonString(item, text));
  }
  return false;
}

/** An independent notification stream that records every frame; `lastEventId` resumes a stored cursor. */
export async function probe(page: Page, lastEventId?: string) {
  await page.evaluate(async token => {
    window.sseProbeAbort?.abort();
    const controller = new AbortController();
    window.sseProbeAbort = controller;
    window.sseProbeEvents = [];
    const response = await fetch("/api/events", { signal: controller.signal, headers: token ? { "Last-Event-ID": token } : {} });
    if (!response.ok || !response.body) throw new Error("Notification stream unavailable");
    const reader = response.body.getReader();
    void (async () => {
      const decoder = new TextDecoder();
      let pending = "";
      try {
        while (true) {
          const { value, done } = await reader.read();
          if (done) return;
          pending += decoder.decode(value, { stream: true });
          let boundary: number;
          while ((boundary = pending.indexOf("\n\n")) >= 0) {
            const frame = pending.slice(0, boundary); pending = pending.slice(boundary + 2);
            const lines = frame.split("\n");
            const data = lines.find(line => line.startsWith("data: "))?.slice(6);
            if (!data || controller.signal.aborted) continue;
            window.sseProbeEvents.push({ id: lines.find(line => line.startsWith("id: "))?.slice(4) ?? "", event: lines.find(line => line.startsWith("event: "))?.slice(7) ?? "", notification: JSON.parse(data) });
          }
        }
      } catch (error) {
        if (!controller.signal.aborted) throw error;
      } finally { reader.releaseLock(); }
    })();
  }, lastEventId);
}

export const commandId = expect.stringMatching(/^[0-9a-f-]{36}$/) as unknown as string;

// Answer reuse (4.3): the facilitation mode, earlier-answer candidates and sharing of one Q&A.
export const facilitationMode = (page: Page) => privatePanel(page).getByRole("combobox", { name: "Facilitation mode", exact: true });
export const reuseCandidates = (page: Page) => privatePanel(page).getByRole("region", { name: "Earlier answers you can see", exact: true });
export const earlierAnswer = (page: Page, author: string) => privatePanel(page).getByRole("region", { name: `Earlier answer by ${author} · not your understanding check`, exact: true });
export const perspectiveReason = "Another member's answer — your own question is asked from your perspective";

export function answerMarker(session: { turns: { answer: { evidence: string[] } }[] }): string {
  const marker = session.turns[0].answer.evidence.find(value => /^Synthetic answer marker [0-9a-f]{16}$/.test(value));
  if (!marker) throw new Error("Deterministic model omitted its answer-only marker");
  return marker;
}

export async function findReuseCandidates<C>(page: Page, question: string): Promise<C[]> {
  await openPrivatePanel(page);
  const pending = page.waitForResponse(response => response.request().method() === "POST" && response.url().includes("find_reuse_candidates"));
  await questionInput(page).fill(question);
  const response = await pending;
  expect(response.ok()).toBe(true);
  const result = await response.json() as C[];
  if (result.length) await expect(reuseCandidates(page).getByRole("listitem")).toHaveCount(result.length);
  else await expect(reuseCandidates(page)).toHaveCount(0);
  return result;
}

/**
 * Shares Q&A 1 alone with `recipient` through its own `Share Q&A 1`: its preview opens in the panel, every other of `members` is offered and
 * left unchecked, and nothing is added through `Also share`.
 */
export async function shareQaWith(page: Page, members: readonly string[], recipient: string) {
  await openPrivatePanel(page);
  await shareItem(privatePanel(page), "Share Q&A 1").click();
  const preview = sharingPreview(privatePanel(page));
  await expect(permissionPanel(preview)).toBeVisible();
  for (const handle of members) await preview.getByRole("checkbox", { name: handle, exact: true }).setChecked(handle === recipient);
  await expect(preview.getByRole("checkbox", { checked: true })).toHaveCount(1);
  const share = preview.getByRole("button", { name: "Share", exact: true });
  await expect(share).toBeEnabled();
  await expect(share).not.toHaveAttribute("aria-disabled");
  const pending = page.waitForResponse(response => response.request().method() === "POST" && response.url().includes("share_selected_items"));
  await share.click();
  expect((await pending).ok()).toBe(true);
  await expect(sharingOutcome(page).and(page.getByRole("status"))).toHaveText("Shared.");
  await expect(preview).toHaveCount(0);
}

/** Why a historical Q&A's or summary's own `Share …` is held (its accessible description). */
export const shareHistoricalBlocked = "Historical content cannot be shared. Ask again or generate a new summary.";

/**
 * Opens the preview of the panel item shared by `opener`, requires each named `Also share` box enabled (`true`) or disabled (`false`) and
 * unchecked, then cancels it, which returns the focus to `opener`.
 */
export async function expectAlsoShare(page: Page, opener: string, boxes: Record<string, boolean>) {
  const share = shareItem(privatePanel(page), opener);
  await share.click();
  const preview = sharingPreview(privatePanel(page));
  await expect(preview.getByRole("heading", { name: "Review before sharing", exact: true })).toBeFocused();
  for (const [name, enabled] of Object.entries(boxes)) {
    const box = alsoShare(preview, name);
    if (enabled) await expect(box).toBeEnabled();
    else await expect(box).toBeDisabled();
    await expect(box).not.toBeChecked();
  }
  await preview.getByRole("button", { name: "Cancel", exact: true }).click();
  await expect(preview).toHaveCount(0);
  await expect(share).toBeFocused();
}

// Expert requests (4.5).
export const notShared = "Not shared: your private AI session, its other questions and answers, and its evidence.";
export const composer = (page: Page) => page.locator('[data-component="expert-request-composer"]');
export const requestPreview = (page: Page) => page.locator('[data-component="expert-request-preview"]');
export const sentList = (page: Page) => page.locator('[data-component="sent-expert-requests"]');
export const sentItem = (page: Page, question: string) => sentList(page).getByRole("listitem").filter({ hasText: question });
export const incoming = (page: Page) => page.locator('[data-component="incoming-expert-requests"]');
export const expertOpener = (page: Page, index: number) => privatePanel(page).getByRole("button", { name: `Ask an expert about Q&A ${index}`, exact: true });
/** The composer's form (drawn in place of its preview). */
export const expertRequestForm = (page: Page) => composer(page).getByRole("form", { name: "Expert request", exact: true });
/** The line of an owner's sent request that names it (its question): the landing of a confirmed request and the target of a link to it. */
export const sentRecord = (page: Page, request: { request_id: string }) => sentList(page).locator(`#${recordAnchor("sent-request", request.request_id)}`);
/** The expert answer label of an owner's sent request. */
export const sentAnswerLabel = (page: Page, request: { request_id: string }) => sentList(page).locator(`#${recordAnchor("sent-request", request.request_id)}-answer-label`);

/**
 * Opens the composer for Q&A `index` when it is closed (opening reads the candidates once): its opener then says it is open, and the first
 * recipient takes the focus once the candidates are read (the first radio). An open composer is left as it is. Returns its form.
 */
export async function openExpertComposer(page: Page, index: number): Promise<Locator> {
  await openPrivatePanel(page);
  const opener = expertOpener(page, index);
  await expect(opener).toHaveAttribute("aria-controls", "expert-request-composer");
  if ((await opener.getAttribute("aria-expanded")) === "false") {
    const listed = page.waitForResponse(response => response.request().method() === "POST" && response.url().includes("list_expert_candidates"));
    await opener.click();
    expect((await listed).ok()).toBe(true);
    await expect(opener).toHaveAttribute("aria-expanded", "true");
    await expect(expertRequestForm(page).getByRole("radio").first()).toBeFocused();
  }
  await expect(opener).toHaveAttribute("aria-expanded", "true");
  await expect(composer(page)).toBeVisible();
  return expertRequestForm(page);
}

/** Presses the composer form's `Preview request` (every problem is shown at once; nothing is sent). */
export async function previewExpertRequest(page: Page): Promise<void> {
  await expertRequestForm(page).getByRole("button", { name: "Preview request", exact: true }).click();
}

/** Goes back from the request preview to its form, with its input. */
export async function editExpertRequest(page: Page): Promise<Locator> {
  await requestPreview(page).getByRole("button", { name: "Edit request", exact: true }).click();
  await expect(requestPreview(page)).toHaveCount(0);
  await expect(expertRequestForm(page)).toBeVisible();
  return expertRequestForm(page);
}

/** Presses the preview's `Send request` without waiting for an answer (a lost response, or an edited input that sends nothing). */
export async function pressSendRequest(page: Page): Promise<void> {
  await requestPreview(page).getByRole("button", { name: "Send request", exact: true }).click();
}

/** Opens the composer for Q&A `index`, chooses `recipient`, and previews the given text. */
export async function composeExpertRequest(page: Page, index: number, recipient: string, question: string, reason: string) {
  const expertForm = await openExpertComposer(page, index);
  await expertForm.getByRole("radio", { name: recipient, exact: true }).check();
  await expertForm.getByRole("textbox", { name: "Question for the expert", exact: true }).fill(question);
  await expertForm.getByRole("textbox", { name: "Reason for asking", exact: true }).fill(reason);
  await previewExpertRequest(page);
  await expect(requestPreview(page).getByText(`Question: ${question}`, { exact: true })).toBeVisible();
  await expect(requestPreview(page).getByText(`Reason: ${reason}`, { exact: true })).toBeVisible();
  await expect(requestPreview(page).getByText(notShared, { exact: true })).toBeVisible();
}

/** Sends the previewed request: the composer closes and the focus lands on the sent request's question line, in view. */
export async function sendExpertRequest<P, R extends { question: string; request_id: string }>(page: Page): Promise<{ payload: P; sent: R }> {
  const [response] = await Promise.all([
    page.waitForResponse(response => response.request().method() === "POST" && response.url().includes("request_expert_clarification")),
    pressSendRequest(page),
  ]);
  expect(response.ok()).toBe(true);
  // The server-function body is the browser's own JSON encoding of the create command.
  const body = response.request().postDataJSON() as { request: P };
  const payload = body.request;
  const sent = await response.json() as R;
  await expect(composer(page)).toHaveCount(0);
  await expect(sentItem(page, sent.question)).toHaveCount(1);
  const landing = sentRecord(page, sent);
  await expect(landing).toBeFocused();
  await expect(landing).toBeInViewport();
  return { payload, sent };
}

// Expert responses (4.6).
type ExpertFindBody = { topic_id: string; question: string; recipient_id?: string | null };
export const expertCandidateKeys = ["answer", "author", "changed_context", "context_topic_version", "question", "request_id", "requester", "source"];
export const incomingItem = (page: Page, question: string) => incoming(page).getByRole("listitem").filter({ hasText: `Question: ${question}` });
export const incomingState = (page: Page, request: { request_id: string }) => incoming(page).locator(`#${recordAnchor("incoming-request", request.request_id)}-state`);
/** The recipient's record of `request` (its question line carries the record's anchor). */
export const incomingRecord = (page: Page, request: { request_id: string }) => incoming(page).getByRole("listitem").filter({ has: page.locator(`#${recordAnchor("incoming-request", request.request_id)}`) });
/** The region the answer form of `request` opens into (hidden, never unmounted, while closed). */
export const answerRegion = (page: Page, request: { request_id: string }) => incoming(page).locator(`#${recordAnchor("incoming-request", request.request_id)}-answer-form`);
/** The region the "cannot answer" form of `request` opens into (hidden, never unmounted, while closed). */
export const declineRegion = (page: Page, request: { request_id: string }) => incoming(page).locator(`#${recordAnchor("incoming-request", request.request_id)}-decline-form`);
/** The open answer form (a closed one is hidden, so outside every role query). */
export const answerForm = (page: Page) => incoming(page).getByRole("form", { name: "Expert answer", exact: true });
/** The open "cannot answer" form. */
export const expertDeclineForm = (page: Page) => incoming(page).getByRole("form", { name: "Cannot answer", exact: true });
export const answerPreview = (page: Page) => page.locator('[data-component="expert-answer-preview"]');
export const expertReuse = (page: Page) => privatePanel(page).getByRole("region", { name: "Earlier expert answers you can see", exact: true });
export const reusedExpert = (page: Page, author: string) => privatePanel(page).getByRole("region", { name: `Expert answer by ${author} · not your understanding check`, exact: true });

/** Opens one response form of `request` (`Answer` or `Cannot answer`) when it is closed; its first field takes the focus. Only one is open at a time. */
async function openResponseForm(page: Page, request: { request_id: string }, name: "Answer" | "Cannot answer", form: Locator): Promise<Locator> {
  const anchor = recordAnchor("incoming-request", request.request_id);
  const toggle = incomingRecord(page, request).getByRole("button", { name, exact: true });
  await expect(toggle).toHaveAttribute("aria-controls", `${anchor}-${name === "Answer" ? "answer" : "decline"}-form`);
  if ((await toggle.getAttribute("aria-expanded")) === "false") {
    await toggle.click();
    await expect(toggle).toHaveAttribute("aria-expanded", "true");
    await expect(form.getByRole("textbox")).toBeFocused();
  }
  await expect(toggle).toHaveAttribute("aria-expanded", "true");
  await expect(form).toBeVisible();
  return form;
}

/** Opens the answer form of `request` (see `openResponseForm`). */
export const openExpertAnswer = (page: Page, request: { request_id: string }) => openResponseForm(page, request, "Answer", answerForm(page));
/** Opens the "cannot answer" form of `request` (see `openResponseForm`). */
export const openExpertDecline = (page: Page, request: { request_id: string }) => openResponseForm(page, request, "Cannot answer", expertDeclineForm(page));

/** Presses the open answer form's `Preview answer` (its problem is shown; nothing is sent). */
export async function previewExpertAnswer(page: Page): Promise<void> {
  await answerForm(page).getByRole("button", { name: "Preview answer", exact: true }).click();
}

/** Presses the answer preview's `Send answer` without waiting for an answer (a lost response). */
export async function pressSendAnswer(page: Page): Promise<void> {
  await answerPreview(page).getByRole("button", { name: "Send answer", exact: true }).click();
}

/** Sends the previewed answer: the form closes and the focus lands on the request's state line. */
export async function sendExpertAnswer<P extends { request_id: string }, I>(page: Page): Promise<{ payload: P; result: I }> {
  const [response] = await Promise.all([
    page.waitForResponse(response => response.request().method() === "POST" && response.url().includes("answer_expert_request")),
    pressSendAnswer(page),
  ]);
  expect(response.ok()).toBe(true);
  // The server-function body is the browser's own JSON encoding of the answer command.
  const body = response.request().postDataJSON() as { request: P };
  const payload = body.request;
  const result = await response.json() as I;
  await expect(answerPreview(page)).toHaveCount(0);
  await expect(incomingState(page, payload)).toBeFocused();
  return { payload, result };
}

/** The recipient answers `request` through the form and its preview. */
export async function answerExpertRequest(page: Page, request: { request_id: string; topic_id: string; question: string }, answer: string, requester: string) {
  const form = await openExpertAnswer(page, request);
  await form.getByRole("textbox", { name: "Your answer", exact: true }).fill(answer);
  await previewExpertAnswer(page);
  await expect(answerPreview(page).getByText(`Answer: ${answer}`, { exact: true })).toBeVisible();
  const { payload, result } = await sendExpertAnswer<{ topic_id: string; request_id: string; command_id: string; answer: string }, { response?: unknown }>(page);
  expect(payload).toEqual({ topic_id: request.topic_id, request_id: request.request_id, command_id: commandId, answer });
  expect(result.response).toMatchObject({ state: "answered", answer, available: true });
  await expect(incomingState(page, request)).toHaveText(`Answered — ${requester} can see your answer.`);
  await expect(incomingState(page, request)).toBeFocused();
}

/** Runs `action` and returns the expert-answer lookup whose request body `accept`s. */
export async function lookupExpertAnswers<C extends object>(page: Page, accept: (body: ExpertFindBody) => boolean, action: () => Promise<unknown>): Promise<C[]> {
  const pending = page.waitForResponse(response => {
    if (response.request().method() !== "POST" || !response.url().includes("find_expert_answer_candidates")) return false;
    const body = response.request().postDataJSON() as ExpertFindBody | null;
    return body !== null && accept(body);
  });
  await action();
  const response = await pending;
  expect(response.ok()).toBe(true);
  const found = await response.json() as C[];
  for (const candidate of found) expect(Object.keys(candidate).sort()).toEqual(expertCandidateKeys);
  return found;
}

/** Types `question` into the S-03 question box and waits for its expert-answer lookup and list. */
export async function findExpertAnswers<C extends object>(page: Page, question: string): Promise<C[]> {
  await openPrivatePanel(page);
  const found = await lookupExpertAnswers<C>(page, body => body.question === question && (body.recipient_id ?? null) === null, () => questionInput(page).fill(question));
  if (found.length) await expect(expertReuse(page).getByRole("listitem")).toHaveCount(found.length);
  else await expect(expertReuse(page)).toHaveCount(0);
  return found;
}

// Attention list (4.7): the one attention-list component of the home (S-01), the overview's list (S-02) and the impact area (S-09).
/** The attention list of the page: the home list, the overview's one list (its first item the next step) or the impact area's part (`#impact-actions`). */
export const attention = (page: Page) => page.locator('[data-component="attention-list"]');
export const attentionItems = (page: Page) => attention(page).getByRole("list", { name: "Attention items", exact: true }).getByRole("listitem");
/** The keys of the attention items `page` shows, top to bottom. */
export const attentionKeys = (page: Page) => attentionItems(page).evaluateAll(items => items.map(item => item.getAttribute("data-item-key")));
/** The attention reason of an official version under reconsideration. */
export const reconsiderationReason = "Official version 1 is under reconsideration after a recorded change.";
/** The attention item `key` of the page's list. */
export const itemByKey = (page: Page, key: string) => attention(page).locator(`li[data-item-key="${key}"]`);
/** An attention item's lines top to bottom: its paragraphs, without the guidance that closes the overview's next step and without the mark's outcome line drawn inside the item (the state is the last). */
export const itemLines = (item: Locator) => item.locator(':scope > p:not([data-component="feedback-message"])').filter({ hasNotText: nextStepGuidance });
/** An attention item's parts top to bottom in the DOM: the next step's mark, the lines, the links and the next step's guidance. */
export const itemParts = (item: Locator) => item.locator(":scope > *");
/** The links of an attention item as `[name, absolute address]` pairs, in order (the `href` property, so a same-page `#…` is resolved too). */
export async function attentionHrefs(item: Locator): Promise<[string, string][]> {
  await expect(item).toHaveCount(1);
  return item.getByRole("link").evaluateAll(links => links.map(link => [(link.textContent ?? "").trim(), (link as HTMLAnchorElement).href] as [string, string]));
}

/** The needed action of an item that asks the viewer to redo their own record at the current topic version (C1, C4). */
export const redoAction = /^(?:Check your understanding|State your position) again at Topic v\d+\.$/;
/**
 * `items` (one attention read, of the home's every topic or of one topic) are in the one order of every list (12.25 S2): the viewer's own
 * re-checks first, then Important before Normal, then the newest, then the key.
 */
export function expectAttentionOrder(items: AttentionItemRead[]): void {
  const rank = (item: AttentionItemRead) => [redoAction.test(item.action) ? 0 : 1, item.importance === "high" ? 0 : 1, -item.since_micros] as const;
  const ordered = [...items].sort((a, b) => {
    const [left, right] = [rank(a), rank(b)];
    for (let index = 0; index < left.length; index++) if (left[index] !== right[index]) return left[index] - right[index];
    return a.item_key < b.item_key ? -1 : a.item_key > b.item_key ? 1 : 0;
  });
  expect(items.map(item => item.item_key), JSON.stringify(items.map(item => [item.action, item.importance, item.since_micros]))).toEqual(ordered.map(item => item.item_key));
}

/** One attention item as the server sends it. */
export type AttentionItemRead = {
  item_key: string; category: string; importance: string; topic_id: string; topic_title: string; reason: string; impact: string; action: string;
  links: AttentionLink[]; since_micros: number; read: boolean; announce: boolean;
};
/** An attention read as the server sends it. */
export type AttentionListRead = { scope_topic_id: string | null; settings: Settings; items: AttentionItemRead[] };
/** Whether `item` is one the impact area lists: one of its links opens an S-09 row, or a record the impact area shows (an `impact-…` or `execution-…` anchor). */
export const reachesImpact = (item: { links: AttentionLink[] }) =>
  item.links.some(link => link.screen === "impact" || (link.screen === undefined && /^(impact|execution)-/.test(link.anchor)));

// Connector attention items (ticket 11.11; crates/application/src/services/attention/items/connector.rs): at most one item per connector material,
// of one of five kinds, drawn in the same home and topic lists as every other item. They carry fixed sentences and version numbers only, and one
// link, `Open the material`, to the material's record in the evidence area.
export type ConnectorSentences = { reason: string; impact: string; action: string };
export const connectorLinkLabel = "Open the material";
/** The fixed sentences of the five kinds; `who` is the viewer: the registrant, or a member the copy is shared with. */
export const connectorSentences = {
  newer: (version: number, { reviewedGone = false, shared = false } = {}): ConnectorSentences => ({
    reason: `A newer version of a material you imported was found at its source. The topic still uses version ${version}.${reviewedGone ? " The reviewed commit is no longer on the tracked branch." : ""}`,
    impact: `Nothing changes until you adopt it: your claims that cite this material still rely on version ${version}.`,
    action: shared
      ? "This material is shared. To adopt the newer version, stop sharing it first, then compare and adopt."
      : "Compare the newer version with the one in use, then adopt it if it should replace it.",
  }),
  reviewedUnavailable: (version: number): ConnectorSentences => ({
    reason: "The reviewed version of a material you imported is no longer on its tracked branch at the source.",
    impact: `The topic keeps using the stored copy of version ${version}, but it can no longer be checked against the source.`,
    action: "Refresh from the source later, or keep relying on the stored copy.",
  }),
  accessLost: (who: "registrant" | "recipient", version: number): ConnectorSentences => ({
    reason: who === "registrant" ? "The source of a material you imported no longer gives access to it." : "The source of a material shared with you no longer gives access to it.",
    impact: who === "registrant" ? `Version ${version} stays stored, but it is unavailable as evidence until access is restored.` : "The stored copy is unavailable as evidence until access is restored.",
    action: who === "registrant"
      ? "Refresh from the source when access may be back. If the document was removed at its source, withdraw the material."
      : "Do not rely on it as current evidence until access is restored.",
  }),
  scopeRevoked: (who: "registrant" | "recipient"): ConnectorSentences => ({
    reason: who === "registrant" ? "The connector scope of a material you imported was revoked." : "The connector scope of a material shared with you was revoked.",
    impact: "Its recorded versions stay, but it cannot be imported again, refreshed, or cited as new evidence.",
    action: who === "registrant"
      ? "Ask a sharing administrator to allow the scope again if you still need this material."
      : "Rely only on its recorded versions; it cannot be cited as new evidence.",
  }),
  unconfirmed: (): ConnectorSentences => ({
    reason: "A material you imported was recorded as unconfirmed because its source could not be fetched.",
    impact: "It cannot be cited as evidence or used as input until an import succeeds.",
    action: "Use Import again on the material when the source may be reachable.",
  }),
};
const attentionSince = /^Since -?\d{4,}-\d{2}-\d{2} \d{2}:\d{2}:\d{2} UTC$/;
/** The lines of a connector item (`itemLines`): its category, the topic line the home list adds, the three sentences, the time and the read state. */
export const connectorItemLines = (sentences: ConnectorSentences, { topicTitle, read = false }: { topicTitle?: string; read?: boolean } = {}): (string | RegExp)[] => [
  "Normal · Changes that affect you",
  ...(topicTitle === undefined ? [] : [`Topic: ${topicTitle}`]),
  `Reason: ${sentences.reason}`, `Impact: ${sentences.impact}`, `Needed action: ${sentences.action}`,
  attentionSince, read ? "Read" : "Unread",
];
/** The viewer's item for the material `materialId` in the page's list (found by its one link, which names the record the page draws). */
export const connectorItem = (page: Page, materialId: string) => attentionItems(page).filter({ has: page.locator(`a[href$="#${recordAnchor("material", materialId)}"]`) });
export const connectorLink = (item: Locator) => item.getByRole("link", { name: connectorLinkLabel, exact: true });
/** The item of `list` (an attention read) for the material `materialId`, and every connector item of it. */
export const connectorItemOf = (list: AttentionListRead, materialId: string) => list.items.find(item => item.links.some(link => link.anchor === `material-${materialId}`));
export const connectorItemsOf = (list: AttentionListRead) => list.items.filter(item => item.links.some(link => link.anchor.startsWith("material-")));
/** Follows the item's link: a router move to the evidence area, which draws the material's record and scrolls to it. */
export async function followConnectorLink(page: Page, item: Locator, topic: string, materialId: string): Promise<void> {
  await connectorLink(item).click();
  await page.waitForURL(url => url.pathname === routes.evidence(topic) && url.hash === `#${recordAnchor("material", materialId)}`);
  await ready(page);
  const record = page.locator(`[id="${recordAnchor("material", materialId)}"]`);
  await expect(record).toBeVisible();
  await expect(record).toBeInViewport();
}

/** The text of the page's attention list; assert on it with `expect.poll(() => attentionText(page))`. */
export async function attentionText(page: Page): Promise<string> {
  const list = attention(page);
  // A page without the attention list (not a surface that shows it, or its read not drawn) fails here, so an absence check asserted on this
  // text never passes on a surface that is not there; and the text counts only once the read has settled.
  await expect(list.first(), "attentionText: the attention list must be on the page").toBeVisible();
  await expect.poll(async () => (await list.allInnerTexts()).join("\n"), { message: "attentionText: the attention read must have settled" }).not.toContain("Loading attention items…");
  return (await list.allInnerTexts()).join("\n");
}

/** Waits for a settled attention read of `scope` (null = S-01) whose list satisfies `accept`; its body is the one taken as it arrived (`readyResponse`). */
export async function attentionRead<L>(page: Page, scope: string | null, accept: (list: L) => boolean, timeout = 60_000): Promise<{ list: L; text: string; request: Request }> {
  const { response, text, body } = await readyResponse<L>(page, candidate => candidate.url().includes("read_attention_reflected") && candidate.ok()
    && (candidate.request().postDataJSON()?.topic_id ?? null) === scope, accept, timeout);
  return { list: body.value, text, request: response.request() };
}

const isAttentionRead = (request: Request, scope: string | null) =>
  request.method() === "POST" && request.url().includes("read_attention_reflected") && (request.postDataJSON()?.topic_id ?? null) === scope;

/** A scoped attention POST: its minimum, when it was sent, and the status read from its answer. */
type AttentionPost = { request: Request; minimum: string | null; at: number; status?: string };
/** One document's scoped reads, peak concurrency, and all its still-open requests (its own, from the request that loads it on). */
export type AttentionVisit = { posts: AttentionPost[]; most: number; live: () => string[] };
export type AttentionTraffic = { next: () => AttentionVisit };

/**
 * Follows `page`'s requests by document. `next()` announces the visit of the document the page loads next; the visit takes over at that
 * document's commit: its own main-frame navigation request is already its, but every other request until `framenavigated` (a read the
 * document being left started a moment before, which the navigation aborts without an end) stays with the previous visit. Before the
 * first commit after the first `next()`, nothing is followed.
 */
export function followAttentionRequests(page: Page, scope: string | null): AttentionTraffic {
  type Followed = { visit: AttentionVisit; open: Set<Request>; reading: number };
  let current: Followed | undefined;
  // The visit `next()` announced, and whether its document's navigation request has been sent (its commit then makes it current).
  let upcoming: Followed | undefined;
  let navigating = false;
  const followed = new Map<Request, Followed>();
  const isRead = (request: Request) => isAttentionRead(request, scope);
  page.on("request", request => {
    const loads = upcoming !== undefined && request.isNavigationRequest() && request.frame() === page.mainFrame();
    if (loads) navigating = true;
    const owner = loads ? upcoming : current;
    if (!owner) return;
    followed.set(request, owner);
    owner.open.add(request);
    if (!isRead(request)) return;
    owner.visit.posts.push({ request, minimum: request.postDataJSON()?.minimum ?? null, at: performance.now() });
    owner.visit.most = Math.max(owner.visit.most, ++owner.reading);
  });
  page.on("framenavigated", frame => {
    if (!navigating || frame !== page.mainFrame()) return;
    current = upcoming;
    upcoming = undefined;
    navigating = false;
  });
  // Read the answer as it arrives: read later, it can be gone with its document.
  page.on("response", async response => {
    const post = followed.get(response.request())?.visit.posts.find(entry => entry.request === response.request());
    if (!post) return;
    try { post.status = String(JSON.parse(await response.text())?.status); } catch { post.status = "unreadable"; }
  });
  const ended = (request: Request) => {
    const owner = followed.get(request);
    if (owner?.open.delete(request) && isRead(request)) owner.reading--;
  };
  page.on("requestfinished", ended);
  page.on("requestfailed", ended);
  return {
    next: (): AttentionVisit => {
      const open = new Set<Request>();
      const visit: AttentionVisit = {
        posts: [], most: 0,
        live: () => [...open].map(request => request.url().includes("/api/events") ? "events"
          : isRead(request) ? scope === null ? "home read" : "topic read" : `${request.method()} ${new URL(request.url()).pathname}`).sort(),
      };
      upcoming = { visit, open, reading: 0 };
      navigating = false;
      return visit;
    },
  };
}

/** Waits until every scoped attention POST the visit sent has its answer. */
export async function answeredAttentionRequests(visit: AttentionVisit) {
  await expect.poll(() => visit.posts.every(post => post.status !== undefined), { message: "every scoped attention read the page sent has its answer" }).toBe(true);
}

/** The reads among answered `posts`: each run repeats under one minimum while `pending` and ends `ready`. */
export function attentionReadsOf(posts: AttentionPost[]): { minimum: string | null; request: Request }[] {
  const reads: { minimum: string | null; request: Request }[] = [];
  let run: AttentionPost[] = [];
  for (const post of posts) {
    run.push(post);
    if (post.status !== "ready") continue;
    expect(run.map(entry => [entry.minimum, entry.status]), "a pending read is sent again under its minimum").toEqual(run.map((_, index) => [post.minimum, index === run.length - 1 ? "ready" : "pending"]));
    reads.push({ minimum: post.minimum, request: post.request });
    run = [];
  }
  expect(run.map(entry => entry.status), "every attention read ends with a ready answer").toEqual([]);
  return reads;
}

export type HeldAttentionRead = { held: Promise<Request>; release: () => Promise<void> };

/**
 * Holds the next attention read of `scope` until `release`: the server answers it meanwhile, but the page does not get the answer.
 * Other reads pass. `release` lets the answer through if the page is still waiting for it, and calling it again does nothing.
 */
export async function holdAttentionRead(page: Page, scope: string | null): Promise<HeldAttentionRead> {
  const gate = Promise.withResolvers<void>();
  const held = Promise.withResolvers<Request>();
  let claimed = false;
  const pattern = "**/*read_attention_reflected*";
  const handler = async (route: Route) => {
    if (claimed || !isAttentionRead(route.request(), scope)) return route.fallback();
    claimed = true;
    held.resolve(route.request());
    // A page that left the document or closed has dropped the request. Its route can disappear at any stage.
    const response = await route.fetch().catch(() => undefined);
    await gate.promise;
    if (response) await route.fulfill({ response }).catch(() => {});
    else await route.abort().catch(() => {});
  };
  await page.route(pattern, handler);
  let releasing: Promise<void> | undefined;
  return {
    held: held.promise,
    release: () => releasing ??= (async () => {
      gate.resolve();
      await page.unroute(pattern, handler);
    })(),
  };
}

/**
 * Presses `Mark as read` on the item `key` of `scope`'s list: the button is described by the item's reason, the browser posts exactly that key,
 * and the outcome line of the part that holds the item (the list, the next step's included, or the impact area's part) says `Marked as read.` and
 * takes the focus; the item then reads `Read` without the button.
 */
export async function markRead(page: Page, scope: string, key: string) {
  const item = itemByKey(page, key);
  const button = item.getByRole("button", { name: "Mark as read", exact: true });
  await expect(button).toHaveAccessibleDescription(await item.locator('[id^="attention-reason-"]').innerText());
  const [response] = await Promise.all([
    page.waitForResponse(response => response.request().method() === "POST" && response.url().includes("mark_attention_read")),
    button.click(),
  ]);
  expect(response.ok()).toBe(true);
  expect(response.request().postDataJSON()).toEqual({ request: { command_id: commandId, topic_id: scope, item_keys: [key] } });
  // The one outcome line stands inside the marked item's own list item (the next step being the list's first item), or in the impact area's part.
  const outcome = page.getByRole("status").filter({ hasText: /^Marked as read\.$/ });
  await expect(outcome).toBeVisible();
  await expect(outcome).toBeFocused();
  await expect(item.locator('[id$="attention-mark-outcome"]')).toHaveCount(1);
  await expect(item.getByRole("status").filter({ hasText: /^Marked as read\.$/ })).toBeFocused();
  await expect(itemLines(item).last()).toHaveText("Read");
  await expect(button).toHaveCount(0);
}

/**
 * Records every announcement in this document (add it as an init script): each time the text of the live announcement element turns into a
 * non-empty text — from empty or from another text, so the same text announced again after it was cleared is recorded again. An element's text at
 * the moment it is first seen (a part that mounts showing the text it already holds) is not an announcement: a live region announces changes only.
 */
export function recordAnnouncements() {
  window.attentionAnnouncements = [];
  const last = new WeakMap<Element, string>();
  const record = () => {
    const element = document.getElementById("attention-announcement");
    if (!element) return;
    const text = element.textContent ?? "";
    const before = last.get(element);
    last.set(element, text);
    if (before !== undefined && text && text !== before) window.attentionAnnouncements.push(text);
  };
  new MutationObserver(record).observe(document, { childList: true, subtree: true, characterData: true });
}

/** The announcements `recordAnnouncements` recorded in the page's current document. */
export async function announced(page: Page): Promise<string[]> {
  return page.evaluate(() => window.attentionAnnouncements);
}

const readAt = /Read at -?\d{4,}-\d{2}-\d{2} \d{2}:\d{2}:\d{2} UTC/g;

/** The S-07 and S-08 sections as shown (each on its own area of `topic`), without their read timestamps. */
export async function memberSections(page: Page, topic: string): Promise<string[]> {
  const texts: string[] = [];
  for (const [open, id] of [[openUnderstanding, "understanding"], [openDecision, "decision"]] as const) {
    await open(page, topic);
    const section = page.locator(`section#${id}`);
    await hydrated(section);
    await versionShown(section);
    texts.push((await section.innerText()).replace(readAt, "Read at [read timestamp]"));
  }
  return texts;
}

// Breadth and depth check, private key questions and the S-07 understanding check (4.8, 4.9).
export const understanding = (page: Page) => page.locator('[data-component="alignment-record"]');
export const privateBlock = (page: Page) => understanding(page).locator("#private-key-questions");
/** The newest understanding check record (the one the S-07 panel marks as latest; older ones are in the collapsed history). */
export const latestCheck = (page: Page) => understanding(page).locator('article[data-latest="true"]');
/** The member's own summary at the top of the S-07 area (12.27): the outcome sentence of the latest check (the record below repeats it), the first action. */
export const understandingSummary = (page: Page) => understanding(page).locator("#understanding-summary");
/** The S-07 panel's key questions (list items, in posed order). */
export const keyQuestions = (scope: Scope) => scope.locator('ol > li[id^="key-question-"]');
/** The S-07 disclosure of the stances other members shared with the viewer (`Stances shared by other members ({n})`, closed by default), opened. */
export async function openSharedStances(page: Page): Promise<Locator> {
  const details = understanding(page).locator("details#shared-stances");
  if (!(await isOpen(details))) await summaryOf(details).click();
  return details;
}
/** The cursor of the read `surface` applied: it names the exact read the surface shows. */
export async function appliedCursor(surface: Locator): Promise<string | null> {
  return surface.locator("[data-reflected-cursor]").getAttribute("data-reflected-cursor");
}
/**
 * The button that opens and closes the check form in place (`aria-expanded`; pressing it while open closes the form). It sits in the panel's
 * `More private tools` disclosure: `openPrivateTools` (or `openCheckForm`) shows it.
 */
export const checkOpener = (page: Page) => privatePanel(page).getByRole("button", { name: "Check breadth and depth", exact: true });
/** The region the check form opens into (hidden, never unmounted, while closed). */
export const checkRegion = (page: Page) => privatePanel(page).locator("#breadth-depth-form");
/** The open check form (a closed one is hidden, so outside every role query). */
export const checkForm = (page: Page) => privatePanel(page).getByRole("form", { name: "Breadth and depth check", exact: true });
export const checkResult = (page: Page, number: number) => breadthDepthChecks(page).filter({ has: page.getByRole("heading", { name: `Breadth and depth check ${number}`, exact: true }) });
/** The heading of check `number`: where the focus lands once the check is made. */
export const checkHeading = (page: Page, number: number) => checkResult(page, number).getByRole("heading", { name: `Breadth and depth check ${number}`, exact: true });
export const proposalsOf = (page: Page, number: number) => checkResult(page, number).locator('[data-component="key-question-proposals"]');
/** The open review form of a proposals block (a closed one is hidden, so outside every role query). */
export const reviewForm = (block: Locator) => block.getByRole("form", { name: "Review proposed key questions", exact: true });
/** The region a proposals block's review form opens into. */
export const reviewRegion = (block: Locator) => block.locator('div[id^="key-question-review-"][id$="-form"]');
export const understand = (scope: Locator, point: string) => scope.getByRole("radio", { name: `I understand: ${point}`, exact: true });
export const disagree = (scope: Locator, point: string) => scope.getByRole("radio", { name: `I disagree or have an objection: ${point}`, exact: true });

/** The topic version of the understanding read the S-07 panel shows. */
export async function topicVersion(page: Page): Promise<number> {
  return shownTopicVersion(understanding(page));
}

/** Opens the check form in the private panel's tools when it is closed (the opener is a toggle: it is pressed only while it says it is closed). */
export async function openCheckForm(page: Page): Promise<Locator> {
  await openPrivateTools(page);
  const opener = checkOpener(page);
  await expect(opener).toHaveAttribute("aria-controls", "breadth-depth-form");
  if ((await opener.getAttribute("aria-expanded")) === "false") await opener.click();
  await expect(opener).toHaveAttribute("aria-expanded", "true");
  await expect(checkForm(page)).toBeVisible();
  return checkForm(page);
}

/** Presses the open check form's `Run check` without waiting for an answer (a refused input, a lost response or an edited input). */
export async function pressRunCheck(page: Page): Promise<void> {
  await checkForm(page).getByRole("button", { name: "Run check", exact: true }).click();
}

/**
 * Submits the check form (opening it when closed) and returns the browser's request body and the member's session once the check has landed
 * (`jobSession`): the form closes, its opener says so, and the focus lands on the new check's heading.
 */
export async function runBreadthDepthCheck<P, S extends { breadth_depth_checks?: unknown[] }>(page: Page): Promise<{ payload: P; response: S }> {
  await openCheckForm(page);
  const [response] = await Promise.all([
    page.waitForResponse(candidate => candidate.request().method() === "POST" && candidate.url().includes("check_topic_breadth_depth")),
    pressRunCheck(page),
  ]);
  // The form closes only on the check's own answer.
  const session = await jobSession<S>(page, response, () => expect(checkForm(page)).toHaveCount(0));
  const checks = session.breadth_depth_checks ?? [];
  expect(checks.length).toBeGreaterThan(0);
  await expect(checkRegion(page)).toBeHidden();
  await expect(checkOpener(page)).toHaveAttribute("aria-expanded", "false");
  await expect(checkHeading(page, checks.length)).toBeFocused();
  return { payload: response.request().postDataJSON() as P, response: session };
}

/** Opens the review form of a proposals block when it is closed; the first include box then takes the focus. */
export async function openReview(block: Locator, name: "Review proposed questions" | "Review again"): Promise<Locator> {
  await openPrivatePanel(block.page());
  const toggle = block.getByRole("button", { name, exact: true });
  const review = reviewForm(block);
  if ((await toggle.getAttribute("aria-expanded")) === "false") {
    await toggle.click();
    await expect(toggle).toHaveAttribute("aria-expanded", "true");
    await expect(review.getByRole("checkbox").first()).toBeFocused();
  }
  await expect(toggle).toHaveAttribute("aria-expanded", "true");
  await expect(review).toBeVisible();
  return review;
}

/** Presses the open review's `Add to my understanding check` without waiting for an answer (a refused selection sends nothing). */
export async function pressAdoptKeyQuestions(review: Locator): Promise<void> {
  await review.getByRole("button", { name: "Add to my understanding check", exact: true }).click();
}

/**
 * Submits the review (on the understanding area) and returns the browser's request body, the server response and the request: the review
 * closes and the focus lands on the check's line that says its questions were added.
 */
export async function adoptKeyQuestions<P extends { request: { check_id: string } }, S>(page: Page, review: Locator): Promise<{ payload: P; response: S; request: Request }> {
  await openPrivatePanel(page);
  await goToArea(page, "understanding");
  const [response] = await Promise.all([
    page.waitForResponse(candidate => candidate.request().method() === "POST" && candidate.url().includes("adopt_key_questions")),
    pressAdoptKeyQuestions(review),
  ]);
  expect(response.ok()).toBe(true);
  const payload = response.request().postDataJSON() as P;
  const checkId = payload.request.check_id;
  await expect(review).toHaveCount(0);
  await expect(privatePanel(page).locator(`#${recordAnchor("key-question-adopted", checkId)}`)).toBeFocused();
  return { payload, response: await response.json() as S, request: response.request() };
}

/** Submits the open S-07 check form (`submitForm`: it closes, says `Understanding check recorded.` and lands on the new check) and returns the RecordAlignment action the browser sent. */
export async function submitUnderstanding<A>(page: Page, target: Locator): Promise<A> {
  await goToArea(page, "understanding");
  const sent = page.waitForRequest(candidate => candidate.method() === "POST" && candidate.url().includes("submit_understanding"));
  await submitForm(page, target, "Check understanding", topicCommit("understanding"));
  const action = (await sent).postDataJSON() as { request: { action: { RecordAlignment: A } } };
  return action.request.action.RecordAlignment;
}

/** The reasons of one attention list, sorted, to compare a viewer's items as a set. */
export const attentionReasons = (list: { items: { reason: string }[] }) => list.items.map(item => item.reason).sort();

/** The private Q&A article whose question is exactly `question`. */
export const qaArticle = (page: Page, question: string) => privatePanel(page).getByRole("article").filter({ has: page.getByText(question, { exact: true }) });

// Decision officialization (5.1).
export const decisionPanel = (page: Page) => page.locator('[data-component="consensus-panel"]');
export const officialContent = (page: Page) => page.locator('[data-component="official-content"]');

// The alignment-record's table of members on the S-07 and S-08 panels: a row per related member of the decision (and the viewer's own when
// they are not one), a cell per record (understanding, stance, statement), each a named state with its symbol.
/** The table of members inside `scope` (an S-07 or S-08 panel). */
export const memberTable = (scope: Scope) => scope.locator("table.member-states");
/** The row whose row header starts with `name`: a handle (any row of that member), or `{handle} (you)` for the viewer's own row; the header goes on with the participation reason. */
export const memberRow = (scope: Scope, name: string) =>
  memberTable(scope).getByRole("row").filter({ has: pageOf(scope).getByRole("rowheader", { name: new RegExp(`^${escape(name)}(?: |$)`) }) });
const memberColumns = { Understanding: 0, Stance: 1, "Statement on this decision": 2 } as const;
/** The named state in `row`'s `column`: `data-state` is its token, the text its name. */
export const stateCell = (row: Locator, column: keyof typeof memberColumns) => row.getByRole("cell").nth(memberColumns[column]).locator(".state-mark");
/** The one line under the table of members: how many members' understanding the viewer's access cannot confirm. */
export const limitLine = (scope: Scope) => scope.locator(".limit-line");
/** The S-08 consensus line under the table (`data-state` is `consensus` or `not-consensus`). */
export const consensusLine = (page: Page) => decisionPanel(page).locator("p.consensus-panel__tally");

// The decision area's order, its change banner and the statement form's Agree guidance (12.25 S4, S6, S7).
/** The heading of the S-08 change banner once the topic context has moved to Topic v`version` since the members stated. */
export const decisionChangeHeading = (version: number) => `Changed at Topic v${version}: re-check before you state`;
/** The statement form's sentence while the viewer's understanding is not aligned at Topic v`version`: the `Statement`'s hint and, with Agree chosen, the submit button's reason. */
export const agreeNeedsAlignment = (version: number) => `Agree needs your aligned understanding check at Topic v${version}. Dissent and Hold do not.`;
/** The S-08 change banner: the first element of the panel's read while the topic context has moved since the members stated. */
export const decisionBanner = (page: Page) => decisionPanel(page).locator(":scope > div.stack[data-reflected-cursor] > section.consensus-panel__change:first-child");
/** The decision wording's heading (`Decision wording v{w} · Topic v{t}`) and the statement form's opener (`Record your statement`). */
export const wordingHeading = (page: Page) => decisionPanel(page).locator("#decision-wording");
export const statementOpener = (page: Page) => formOpener(decisionPanel(page), "Your statement");

/**
 * The window coordinates of `element`'s top and bottom as they are with every scroll box around it at its start (the screen's `main`, or below
 * 720px the content column): where the element is in the first viewport of the screen, however far the page was scrolled.
 */
export async function edgesAtScrollStart(element: Locator): Promise<{ top: number; bottom: number }> {
  return element.evaluate(node => {
    let scrolled = 0;
    for (let box = node.parentElement; box; box = box.parentElement) scrolled += box.scrollTop;
    const rect = node.getBoundingClientRect();
    return { top: rect.top + scrolled, bottom: rect.bottom + scrolled };
  });
}

/**
 * The change banner's `Re-check now` in its one role: a link (`a#decision-recheck` to the understanding area) when the understanding step is due, a
 * button (`button#decision-recheck`, opening the statement form in place) when the viewer is aligned and a statement is offered (12.27).
 */
export const recheckControl = (page: Page, role: "link" | "button", name = "Re-check now") => decisionPanel(page).getByRole(role, { name, exact: true });

/** Exactly one `#decision-recheck` is drawn, in `role`, and it is not drawn in the other role. */
export async function expectRecheckRole(page: Page, role: "link" | "button", name = "Re-check now"): Promise<Locator> {
  const other = role === "link" ? "button" : "link";
  const control = recheckControl(page, role, name);
  await expect(control).toHaveCount(1);
  await expect(recheckControl(page, other, name)).toHaveCount(0);
  await expect(decisionPanel(page).locator("#decision-recheck")).toHaveCount(1);
  await expect(control).toHaveAttribute("id", "decision-recheck");
  await expect(control).toHaveJSProperty("tagName", role === "link" ? "A" : "BUTTON");
  return control;
}

/**
 * The decision area leads with what to do (12.25 S4): with `banner` (its heading) the change banner is the panel's first element and holds the one
 * `Re-check now` (a link by default; `recheck: "button"` for the in-place statement step); without it there is no banner. Then the wording's heading
 * and the statement opener come before the context summary, the summary (not folded into any disclosure) before `Evidence on this topic`, each in
 * the DOM and down the screen.
 */
export async function expectDecisionOrder(page: Page, banner: string | null, recheck: "link" | "button" = "link"): Promise<void> {
  const panel = decisionPanel(page);
  const first = panel.locator(":scope > div.stack[data-reflected-cursor] > :first-child");
  if (banner === null) await expect(panel.getByRole("heading", { name: /^Changed at Topic v\d+: re-check before you state$/ })).toHaveCount(0);
  else {
    await expect(first.getByRole("heading", { name: banner, exact: true })).toBeVisible();
    await expectRecheckRole(page, recheck);
    await expect(first.getByRole(recheck, { name: "Re-check now", exact: true })).toBeVisible();
  }
  const parts = [panel.locator("#decision-wording"), panel.locator("#record-statement-toggle"), contextSummary(page), reliedEvidence(page)];
  for (const part of parts) await expect(part).toBeVisible();
  const placed = await areaRoot(page, "decision").evaluate((area, selectors) => {
    const elements = selectors.map(selector => area.querySelector(selector)!);
    return elements.map((element, index) => {
      const box = element.getBoundingClientRect();
      return {
        element: selectors[index], top: box.top, bottom: box.bottom, folded: !!element.parentElement?.closest("details"),
        after: index === 0 || !!(elements[index - 1].compareDocumentPosition(element) & Node.DOCUMENT_POSITION_FOLLOWING),
      };
    });
  }, ["#decision-wording", "#record-statement-toggle", 'section[data-component="context-summary"]', "details#relied-evidence"]);
  for (const [index, part] of placed.entries()) {
    expect(part.after, `${part.element} follows ${placed[index - 1]?.element}`).toBe(true);
    if (index > 0) expect(part.top, `${part.element} is below ${placed[index - 1].element}`).toBeGreaterThanOrEqual(placed[index - 1].bottom - 0.5);
  }
  expect(placed[2].folded, "the context summary is not folded").toBe(false);
}

/**
 * Follows the change banner's `Re-check now` link for a member whose understanding is not aligned at the current topic version (12.25 S6, 12.27):
 * the link is a real link to the understanding area, and an ordinary click moves the router there, where the `Check understanding` form is open with
 * the focus on its first field (the first key question's answer). Returns that form.
 */
export async function recheckNow(page: Page): Promise<Locator> {
  const here = topicAreaOf(page);
  if (here?.area !== "decision") throw new Error(`recheckNow: ${page.url()} is not a topic's decision area`);
  const link = await expectRecheckRole(page, "link");
  await expect(link).toHaveAttribute("href", areaPaths.understanding(here.topic));
  await link.click();
  return expectUnderstandingStep(page, here.topic);
}

/**
 * After a step to the check (the change banner's `Re-check now`, or the statement form's `Check your understanding at Topic v…`): the router has
 * moved to the understanding area of `topic`, where the `Check understanding` form is open with the focus on its first field (the first key
 * question's answer). Returns that form.
 */
export async function expectUnderstandingStep(page: Page, topic: string): Promise<Locator> {
  await page.waitForURL(url => url.pathname === areaPaths.understanding(topic));
  await readyUnderstanding(page);
  await expect(formOpener(understanding(page), "Check understanding")).toHaveAttribute("aria-expanded", "true");
  const check = understanding(page).getByRole("form", { name: "Check understanding", exact: true });
  await expect(check).toBeVisible();
  await expect(check.getByRole("textbox").first()).toBeFocused();
  return check;
}

/**
 * With Agree chosen in the S-08 statement form `statement` of a member whose understanding is not aligned at Topic v`version` (12.25 S7), the form
 * says why before anything is sent: the `Statement`'s description, the reason beside the submit button and the one step to the check. Pressing the
 * submit button keeps it focused and sends nothing — `sent` (the page's `submit_agreement` POSTs) is unchanged once a read the page sends after the
 * press has been applied — and the inputs stay as they were.
 */
export async function expectAgreeBlocked(page: Page, statement: Locator, version: number, sent: () => number): Promise<void> {
  const needs = agreeNeedsAlignment(version);
  const position = statement.getByRole("combobox", { name: "Statement on this decision", exact: true });
  const visibility = statement.getByRole("combobox", { name: "Reason visibility", exact: true });
  const reason = statement.getByLabel("Reason", { exact: true });
  const submit = statement.getByRole("button", { name: "Submit statement", exact: true });
  await expect(position).toHaveValue("Agree");
  await expect(position).toHaveAccessibleDescription(needs);
  await expect(statement.locator("#record-statement-position-hint")).toHaveText(needs);
  await expect(statement.locator("#record-statement-position-hint")).toBeVisible();
  await expect(statement.getByRole("link", { name: `Check your understanding at Topic v${version}`, exact: true })).toBeVisible();
  await expect(submit).toHaveAttribute("aria-disabled", "true");
  await expect(submit).toHaveAccessibleDescription(needs);
  await expect(statement.locator("#record-statement-submit-reason")).toHaveText(needs);
  await expect(statement.locator("#record-statement-submit-reason")).toBeVisible();
  const inputs = { audience: await visibility.inputValue(), reason: await reason.inputValue() };
  const before = sent();
  // `aria-disabled` reads as not enabled to Playwright's actionability check; the press itself is a real click on the focusable button.
  await submit.click({ force: true });
  await expect(submit).toBeFocused();
  await readAgainReflected(page, decisionPanel(page), "read_topic_agreement_reflected");
  expect(sent()).toBe(before);
  await expect(position).toHaveValue("Agree");
  await expect(visibility).toHaveValue(inputs.audience);
  await expect(reason).toHaveValue(inputs.reason);
  await expect(statement.locator("#record-statement-submit-reason")).toHaveText(needs);
}

/** The JSON of an S-08 statement request (`AgreementCommandWire` with `RecordDecisionStatement`). */
type StatementPayload = {
  request: {
    command_id: string; topic_id: string;
    action: { RecordDecisionStatement: { topic_version: number; wording_version: number; position: string; reason: string; audience: string } };
  };
};

/**
 * Sends from `page` (its session) the S-08 statement request the app sent as `sent` again as a new command: the same address, content type, topic
 * and versions, a fresh command id and `statement`'s position, reason and audience. Returns the server's answer, whatever it is — the server, not
 * the form's guidance, is the authority on what it records.
 */
export async function sendStatementDirectly(page: Page, sent: Request, statement: { position: string; reason: string; audience: string }) {
  const { request } = sent.postDataJSON() as StatementPayload;
  expect(Object.keys(request.action)).toEqual(["RecordDecisionStatement"]);
  return replay(page, sent, {
    request: { ...request, command_id: randomUUID(), action: { RecordDecisionStatement: { ...request.action.RecordDecisionStatement, ...statement } } },
  });
}

type SeedTopic = { owner: string; title: string; purpose: string; members: string[]; related: { handle: string; reason: string }[]; approved?: boolean };

/** Seeds a tracer topic (processing-approved unless `approved: false`), adds the consultant when needed, and returns its id and account lookup. */
export function seedTopicAccounts(directory: string, key: string, topic: SeedTopic, env: NodeJS.ProcessEnv = process.env): { topic: string; accountId: (handle: string) => string } {
  const fixture = JSON.parse(readFileSync(join(__dirname, "fixtures", "tracer.json"), "utf8"));
  const people = [topic.owner, ...topic.members, ...topic.related.map(member => member.handle)];
  if (people.includes("tracer_consultant")) fixture.accounts.push({ handle: "tracer_consultant", password_env: "TRACER_CONSULTANT_PASSWORD" });
  const { approved = true, ...seededTopic } = topic;
  const approvalKey = `approval-only-${key}`;
  fixture.topics = approved ? [{ key, ...seededTopic }] : [
    { key, ...seededTopic },
    // The seed CLI requires a nonempty approval scope. Approve a different
    // topic so the topic under test is genuinely outside that scope.
    { key: approvalKey, ...seededTopic, title: `Processing approval sentinel ${key}`, related: [] },
  ];
  fixture.data_processing.approved_topics = [approved ? key : approvalKey];
  const path = join(directory, `${randomUUID()}.json`);
  writeFileSync(path, JSON.stringify(fixture));
  const seeded = JSON.parse(run(["seed", "--fixture", path, "--json"], env));
  const id: string | undefined = seeded.topics.find((entry: { key: string }) => entry.key === key)?.topic_id;
  if (!id) throw new Error(`Seed CLI omitted topic ${key}`);
  const accountId = (handle: string): string => {
    const account: string | undefined = seeded.people.find((entry: { handle: string }) => entry.handle === handle)?.account_id;
    if (!account) throw new Error(`Seed CLI omitted ${handle}`);
    return account;
  };
  return { topic: id, accountId };
}

/** Seeds a tracer topic (processing-approved unless `approved: false`) and returns its id. */
export function seedTopic(directory: string, key: string, topic: SeedTopic): string {
  return seedTopicAccounts(directory, key, topic).topic;
}

export async function fillStatement(target: Locator, position: "Agree" | "Dissent" | "Hold", audience: "Holder" | "RelatedMembers", reason: string) {
  await target.getByRole("combobox", { name: "Statement on this decision", exact: true }).selectOption(position);
  await target.getByRole("combobox", { name: "Reason visibility", exact: true }).selectOption(audience);
  await target.getByLabel("Reason", { exact: true }).fill(reason);
}

/** The check form's step indicator (`Question {i} of {n}`); it is drawn only with two or more questions. */
export const checkStepStatus = (check: Locator) => check.locator("#check-understanding-step");
export const checkPreviousQuestion = (check: Locator) => check.getByRole("button", { name: "Previous question", exact: true });
export const checkNextQuestion = (check: Locator) => check.getByRole("button", { name: "Next question", exact: true });

/**
 * One press on `Previous question`/`Next question` of the open check form; waits until the step indicator shows the new step and the focus has landed on
 * its answer. The page moves the focus two animation frames after the press, and `fill` focuses a field and sends its text apart: a fill that starts
 * before the move lands can write its text into the answer.
 */
export async function moveCheckStep(check: Locator, direction: "previous" | "next"): Promise<void> {
  const before = await checkStepStatus(check).innerText();
  await (direction === "next" ? checkNextQuestion(check) : checkPreviousQuestion(check)).click();
  await expect(checkStepStatus(check)).not.toHaveText(before);
  await expect(check.locator('textarea[id^="check-understanding-answer-"], textarea[id^="check-understanding-private-answer-"]').filter({ visible: true })).toBeFocused();
}

/** Moves the check form to its first question's step (no move without a pager). */
export async function toFirstQuestion(check: Locator): Promise<void> {
  while ((await checkPreviousQuestion(check).count()) > 0) await moveCheckStep(check, "previous");
}

/** Moves the check form to its last question's step, where the reason and the submit button are (no move without a pager). */
export async function toLastQuestion(check: Locator): Promise<void> {
  while ((await checkNextQuestion(check).count()) > 0) await moveCheckStep(check, "next");
}

/** Moves the check form, from its first step on, to the step on which `field` is visible (any control of a question's step: answer, mark, point). */
export async function toStepShowing(check: Locator, field: Locator): Promise<Locator> {
  await toFirstQuestion(check);
  while (!(await field.isVisible())) {
    if ((await checkNextQuestion(check).count()) === 0) throw new Error(`toStepShowing: no step of the check shows ${field}`);
    await moveCheckStep(check, "next");
  }
  return field;
}

/** Moves the check form to the step whose answer field is labelled `label` and returns that field. */
export const toQuestion = (check: Locator, label: string): Promise<Locator> => toStepShowing(check, check.getByLabel(label, { exact: true }));

/** Marks the private question's possible misunderstanding `point` as understood or disagreed, on the step that shows it. */
export async function markPoint(check: Locator, point: string, mark: "understood" | "disagree"): Promise<void> {
  const radio = (mark === "understood" ? understand : disagree)(check, point);
  await toStepShowing(check, radio);
  await radio.check();
}

/** Fills the answer of the question labelled `question` on its step of the open check form. */
export async function answerQuestion(check: Locator, question: string, answer: string): Promise<void> {
  await (await toQuestion(check, question)).fill(answer);
}

/** Marks (or clears) "I don't understand this question" for `question` on its step. */
export async function markUnclear(check: Locator, question: string, unclear = true): Promise<void> {
  await toQuestion(check, question);
  await check.getByLabel(`I don't understand this question: ${question}`, { exact: true }).setChecked(unclear);
}

/** Fills the check's reason on the last question's step. */
export async function fillCheckReason(check: Locator, reason: string): Promise<void> {
  await toLastQuestion(check);
  await check.getByLabel("Reason", { exact: true }).fill(reason);
}

/** Answers the topic's one shared key question in S-07 and waits until the check is Aligned at the panel's topic version. */
export async function checkUnderstanding(page: Page, question: string, answer: string, reason: string) {
  const check = await form(understanding(page), "Check understanding");
  await answerQuestion(check, question, answer);
  await fillCheckReason(check, reason);
  await submitTo(page, check, "Check understanding", "understanding");
  await expect(latestCheck(page).locator("p").first()).toHaveText(`Aligned at Topic v${await topicVersion(page)}.`);
}

export type OfficialRead<T> = { value: T; text: string; cursor: string };

/** Switches a closed S-02 official view on and returns the official content read it applied (picked by `data-reflected-cursor`). */
export async function openOfficialView<T>(page: Page): Promise<OfficialRead<T>> {
  const reads = new Map<string, OfficialRead<T>>();
  const remember = async (response: Response) => {
    if (!response.ok() || !response.url().includes("read_official_content_reflected")) return;
    // A read still in flight when the page closes rejects; that must not fail the test.
    const dto = await response.json().catch(() => null);
    if (dto?.status === "ready") reads.set(dto.cursor, { value: dto.value, text: JSON.stringify(dto), cursor: dto.cursor });
  };
  page.on("response", remember);
  try {
    const toggle = page.getByRole("button", { name: "Official view", exact: true });
    await expect(toggle).toHaveAttribute("aria-pressed", "false");
    await toggle.click();
    await expect(toggle).toHaveAttribute("aria-pressed", "true");
    await expect(officialContent(page)).toHaveAttribute("data-hydrated", "true");
    let applied: OfficialRead<T> | undefined;
    await expect.poll(async () => {
      const cursor = await officialContent(page).locator("[data-reflected-cursor]").getAttribute("data-reflected-cursor");
      applied = cursor ? reads.get(cursor) : undefined;
      return applied !== undefined;
    }).toBe(true);
    return applied!;
  } finally {
    page.off("response", remember);
  }
}

// Execution records (5.3), the impact area's executions section (`section#impact-executions`, after the impact review).
export const executions = (page: Page) => page.locator('section[data-component="executions"]');
export const executionItem = (page: Page, number: number) => executions(page).locator(`li#execution-${number}`);
/** The open judgment request line of execution `number` (5.9); absent while it has no open request. */
export const executionRequest = (page: Page, number: number) => executionItem(page, number).locator(`#execution-${number}-request`);

export type ExecutionJudgmentKind = "Maintain" | "Restrict" | "Stop" | "Resume";
export type RegisterExecutionInput = { name: string; description: string; assignee: string; reversibility: "reversible" | "irreversible" | "unclassified" };
export type StateJudgmentInput = { judgment: ExecutionJudgmentKind; reason: string; conditions?: string; review: string };
export type ExecutionResult = { number: number; version: number; held: "maintain" | "restrict" | "stop" | "resume" | null; cursor: string };
export type ExecutionCommand<P> = { payload: { request: P }; request: Request; result: ExecutionResult };

const judgmentKinds: Record<NonNullable<ExecutionResult["held"]>, ExecutionJudgmentKind> = { maintain: "Maintain", restrict: "Restrict", stop: "Stop", resume: "Resume" };

/** The success sentence of a stated judgment: whether it now holds (`held`, from the server's answer). */
export function judgmentOutcome(held: ExecutionResult["held"]): string {
  return held
    ? `Judgment recorded. The judgment now holds: ${judgmentKinds[held]}.`
    : "Judgment recorded. It holds only when every required judge states the same judgment.";
}

/** Moves to the impact area, opens its `Register an execution` form (once the executions read offers it) and fills it with `input`, without submitting. */
export async function fillRegistration(page: Page, input: RegisterExecutionInput): Promise<Locator> {
  await goToArea(page, "impact");
  await expect(formOpener(executions(page), "Register execution")).toHaveCount(1, { timeout: 30_000 });
  const register = await form(executions(page), "Register execution");
  await register.getByRole("textbox", { name: "Execution name", exact: true }).fill(input.name);
  await register.getByRole("textbox", { name: "Description", exact: true }).fill(input.description);
  await register.getByRole("combobox", { name: "Assignee", exact: true }).selectOption(input.assignee);
  await register.getByRole("combobox", { name: "Reversibility", exact: true }).selectOption(input.reversibility);
  return register;
}

/** Registers an execution through the impact area's form: it closes, says `Execution {n} registered.` and the focus lands on `li#execution-{n}`. */
export async function registerExecution<P>(page: Page, input: RegisterExecutionInput): Promise<ExecutionCommand<P>> {
  const register = await fillRegistration(page, input);
  return impactSubmit<P, ExecutionResult>(page, register, "Register execution", executionCommit("register_execution"));
}

/** Records a progress note, or the completion when `completes`, on execution `number`: the form closes, says so and the focus lands on the execution. */
export async function recordProgress<P>(page: Page, number: number, note: string, completes: boolean): Promise<ExecutionCommand<P>> {
  await goToArea(page, "impact");
  const name = completes ? "Record completion" : "Record progress";
  const record = await form(executionItem(page, number), name);
  await record.getByRole("textbox", { name: completes ? "Completion note" : "Progress note", exact: true }).fill(note);
  return impactSubmit<P, ExecutionResult>(page, record, name, executionCommit("record_execution_progress"));
}

/** Moves to the impact area, opens the `State your judgment` form of execution `number` and fills it with `input`, without submitting. */
export async function fillExecutionJudgment(page: Page, number: number, input: StateJudgmentInput): Promise<Locator> {
  await goToArea(page, "impact");
  const judgment = await form(executionItem(page, number), "State judgment");
  await judgment.getByRole("radio", { name: input.judgment, exact: true }).check();
  await judgment.getByRole("textbox", { name: "Reason", exact: true }).fill(input.reason);
  await judgment.getByRole("textbox", { name: "Risk and conditions", exact: true }).fill(input.conditions ?? "");
  await judgment.getByRole("textbox", { name: "Review condition", exact: true }).fill(input.review);
  return judgment;
}

/** States a judgment on execution `number`: the form closes, says whether the judgment now holds and the focus lands on the execution. */
export async function stateJudgment<P>(page: Page, number: number, input: StateJudgmentInput): Promise<ExecutionCommand<P>> {
  const judgment = await fillExecutionJudgment(page, number, input);
  return impactSubmit<P, ExecutionResult>(page, judgment, "State judgment", executionCommit("state_execution_judgment"));
}

/** Waits for a settled executions read of `topic` whose value satisfies `accept` (its body taken as it arrived); start it before the action that causes the read. */
export async function executionsRead<E>(page: Page, topic: string, accept: (value: E) => boolean, timeout = 60_000): Promise<{ value: E; text: string; request: Request }> {
  const { response, text, body } = await readyResponse<E>(page, candidate => candidate.url().includes("read_executions_reflected") && candidate.ok()
    && candidate.request().postDataJSON()?.topic_id === topic, accept, timeout);
  return { value: body.value, text, request: response.request() };
}

/** States a decision position through S-08 and waits for the refreshed decision read. */
export async function stateDecision(page: Page, position: "Agree" | "Hold", audience: "Holder" | "RelatedMembers", reason: string) {
  const statement = await form(decisionPanel(page), "Your statement");
  await fillStatement(statement, position, audience, reason);
  await submitTo(page, statement, "Submit statement", "agreement");
}

export type OfficialTopic = {
  topic: string; ownerId: string; topicVersion: number; wording: string;
  /** Strings only their author may see: the S-07 answers and check reasons and the S-08 reasons. */
  secrets: { owner: string[]; observer: string[] };
};

/**
 * Seeds a topic owned by `tracer_owner` with `tracer_owner` and `tracer_observer` related and `tracer_consultant` a member who is not
 * related, signs the three `pages` in (in that order), opens the topic's understanding area, and takes it through S-07 alignment and
 * S-08 consent (decision area) to official version 1, officialized by the observer from the preview; every page ends on the impact area
 * with its impact review and executions reads applied. Accounts are seeded before sign-in so this helper works alone.
 */
export async function officialTopic(directory: string, unique: string, pages: Page[]): Promise<OfficialTopic> {
  const [owner, observer] = pages;
  const seeded = seedTopicAccounts(directory, `executions-${unique}`, {
    owner: "tracer_owner", title: `Executions ${unique}`, purpose: "Record the team's work on an official decision", members: ["tracer_observer", "tracer_consultant"],
    related: [{ handle: "tracer_owner", reason: `Owns the pilot scope ${unique}` }, { handle: "tracer_observer", reason: `Reviews the pilot evidence ${unique}` }],
  });
  const accounts = [
    ["tracer_owner", process.env.TRACER_OWNER_PASSWORD],
    ["tracer_observer", process.env.TRACER_OBSERVER_PASSWORD],
    ["tracer_consultant", process.env.TRACER_CONSULTANT_PASSWORD],
  ] as const;
  for (const [index, page] of pages.entries()) {
    const [handle, password] = accounts[index];
    if (!password) throw new Error(`Set the password for ${handle}`);
    await signIn(page, handle, password);
  }
  for (const page of pages) {
    await openUnderstanding(page, seeded.topic);
  }
  const question = `What does the pilot include ${unique}?`;
  const wording = `Run the pilot with two teams ${unique}`;
  const owned = { answer: `Owner understands the pilot ${unique}`, check: `Owner checked the pilot ${unique}`, reason: `Owner agrees to the pilot ${unique}` };
  const observed = { answer: `Observer understands the pilot ${unique}`, check: `Observer checked the pilot ${unique}`, reason: `Observer private reason ${unique}` };

  const add = await form(understanding(owner), "Add key question");
  await add.getByLabel("Key question", { exact: true }).fill(question);
  await submitTo(owner, add, "Add key question", "understanding");
  for (const page of pages) await expect(keyQuestions(understanding(page)).getByText(question, { exact: true })).toBeVisible();
  for (const page of pages.slice(1)) await expectTopicVersionOf(understanding(page), understanding(owner));
  await checkUnderstanding(owner, question, owned.answer, owned.check);
  await checkUnderstanding(observer, question, observed.answer, observed.check);
  await decisionsAt(pages, observer);

  const propose = await form(decisionPanel(owner), "Propose decision wording");
  await propose.getByLabel("Decision wording", { exact: true }).fill(wording);
  await propose.getByLabel("Conditions (optional)", { exact: true }).fill(`Only reversible operations ${unique}`);
  await propose.getByLabel("Known uncertainty (optional)", { exact: true }).fill(`Pilot duration under review ${unique}`);
  await submitTo(owner, propose, "Propose decision wording", "agreement");
  const topicVersion = await shownTopicVersion(decisionPanel(owner));
  for (const page of pages) await expect(decisionPanel(page).getByRole("heading", { name: `Decision wording v1 · Topic v${topicVersion}`, exact: true })).toBeVisible();
  await stateDecision(owner, "Agree", "RelatedMembers", owned.reason);
  await stateDecision(observer, "Agree", "Holder", observed.reason);
  for (const page of pages) await expect(decisionPanel(page).getByText("Consensus — all 2 related members agree to wording v1.", { exact: true })).toBeVisible();

  const opener = decisionPanel(observer).getByRole("button", { name: "Preview official content", exact: true });
  await expectActionAllowed(opener);
  await opener.click();
  const preview = decisionPanel(observer).getByRole("region", { name: "Official content preview", exact: true });
  await expect(preview).toBeFocused();
  const [response] = await Promise.all([
    observer.waitForResponse(candidate => candidate.request().method() === "POST" && candidate.url().includes("officialize_decision")),
    preview.getByRole("button", { name: "Officialize decision", exact: true }).click(),
  ]);
  expect(response.ok(), await response.text()).toBe(true);
  expect((await response.json()).official_version).toBe(1);
  for (const page of pages) {
    await expect(page.locator("#decision-official-status")).toHaveText(`Official version 1 records decision wording v1 at Topic v${topicVersion}. Read it in the Official view of the topic workbench.`);
    // The executions are the impact area's; its first visit starts the frame's impact and executions reads.
    await goToArea(page, "impact");
  }
  return {
    topic: seeded.topic, ownerId: seeded.accountId("tracer_owner"), topicVersion, wording,
    secrets: { owner: [owned.answer, owned.check], observer: [observed.answer, observed.check, observed.reason] },
  };
}

// Decision preview and officialization fixtures (5.1; shared by officialization and wording refinement).
export type DecisionFixture = { directory: string; unique: string; topic: string; pages: Page[]; workbenchRequest: Request; close: () => Promise<void> };
export type AgreedWording = {
  question: string; wording: string; conditions: string; uncertainty: string; topicVersion: number;
  ownerReason: string; observerReason: string; ownerAnswer: string; ownerCheckReason: string; observerAnswer: string; observerCheckReason: string;
};
export type OfficializePayload = { request: { command_id: string; topic_id: string; topic_version: number; wording_version: number } };

const decisionHandles = ["tracer_owner", "tracer_observer", "tracer_consultant"] as const;
const decisionPasswordEnv = ["TRACER_OWNER_PASSWORD", "TRACER_OBSERVER_PASSWORD", "TRACER_CONSULTANT_PASSWORD"] as const;
export const officializeDescription = "Officializing is not verification. Claims keep their own review states, and unresolved objections and disputes stay open.";
const previewNotice = "This preview does not formalize the decision.";
/** The decision panel's consensus line once both related members agree to wording v1. */
export const consensusOn = "Consensus — all 2 related members agree to wording v1.";

/**
 * Moves every page from the understanding area to the decision area and waits until each decision panel shows the topic version that
 * `source`'s understanding panel shows (the read after the last understanding commit).
 */
async function decisionsAt(pages: Page[], source: Page): Promise<void> {
  const version = await topicVersion(source);
  for (const page of pages) {
    await goToArea(page, "decision");
    await expectTopicVersion(decisionPanel(page), version);
  }
}

/**
 * Seeds `tracer_owner` and `tracer_observer` as related members and `tracer_consultant` as a member who is not related, runs `prepare`'s
 * CLI commands before anyone signs in, and opens the topic's decision area in three pages (owner, observer, consultant) with the frame's
 * workbench read and the S-08 read applied. With `clock` every page's timers run on Playwright's clock from before its first load (in real
 * time until a test moves it).
 */
export async function setupDecisionTopic(browser: Browser, label: string, prepare: (directory: string, topic: string, unique: string) => void, options: { approved?: boolean; clock?: boolean } = {}): Promise<DecisionFixture> {
  const passwords = decisionPasswordEnv.map(name => process.env[name]);
  if (passwords.some(value => !value)) throw new Error("Set all three TRACER account passwords");
  const directory = mkdtempSync(join(tmpdir(), `ideapot-officialization-${label}-`));
  const contexts = await Promise.all(decisionHandles.map(() => browser.newContext()));
  try {
    const unique = randomUUID();
    const topic = seedTopic(directory, `officialization-${label}-${unique}`, {
      owner: decisionHandles[0], title: `Officialization ${label} ${unique}`, purpose: "Officialize an agreed pilot decision", members: [decisionHandles[1], decisionHandles[2]],
      related: [{ handle: decisionHandles[0], reason: `Owns pilot scope ${unique}` }, { handle: decisionHandles[1], reason: `Reviews pilot evidence ${unique}` }],
      approved: options.approved,
    });
    prepare(directory, topic, unique);
    const pages = await Promise.all(contexts.map(context => context.newPage()));
    if (options.clock) await Promise.all(pages.map(page => page.clock.install()));
    const requests: Request[] = [];
    for (const [index, page] of pages.entries()) {
      await signIn(page, decisionHandles[index], passwords[index]!);
      // Capture the real workbench read request rather than guessing its URL and encoding.
      const loaded = page.waitForResponse(response => response.url().includes("read_topic_workbench_reflected") && response.ok());
      await page.goto(routes.decision(topic));
      requests.push((await loaded).request());
      await readyDecision(page);
    }
    return {
      directory, unique, topic, pages, workbenchRequest: requests[0],
      close: async () => { await Promise.all(contexts.map(context => context.close())); rmSync(directory, { recursive: true, force: true }); },
    };
  } catch (error) {
    await Promise.all(contexts.map(context => context.close()));
    rmSync(directory, { recursive: true, force: true });
    throw error;
  }
}

/**
 * The shared flow: a key question and both related members aligned on the understanding area, then, on the decision area, a proposed
 * wording, the owner's Agree and the observer's first statement. Every page ends on the decision area.
 */
export async function agreeOnWording(fixture: DecisionFixture, observerPosition: "Agree" | "Hold", options: { wording?: string; uncertainty?: string; premise?: { state: string; claim: string } } = {}): Promise<AgreedWording> {
  const [owner, observer] = fixture.pages;
  const { unique } = fixture;
  const flow = {
    question: `What does the bounded pilot include ${unique}?`,
    wording: options.wording ?? `Officialize a bounded pilot ${unique}`,
    conditions: `Only reversible operations ${unique}`,
    uncertainty: options.uncertainty ?? `Pilot duration under review ${unique}`,
    ownerReason: `Owner agrees to the bounded pilot ${unique}`,
    observerReason: `Observer private reason ${unique}`,
    ownerAnswer: `Owner understands the pilot scope ${unique}`,
    ownerCheckReason: `Owner checked the pilot scope ${unique}`,
    observerAnswer: `Observer understands the pilot evidence ${unique}`,
    observerCheckReason: `Observer checked the pilot evidence ${unique}`,
  };
  for (const page of fixture.pages) await goToArea(page, "understanding");
  const add = await form(understanding(owner), "Add key question");
  await add.getByLabel("Key question", { exact: true }).fill(flow.question);
  await submitTo(owner, add, "Add key question", "understanding");
  for (const page of fixture.pages) await expect(keyQuestions(understanding(page)).getByText(flow.question, { exact: true })).toBeVisible();
  for (const page of fixture.pages.slice(1)) await expectTopicVersionOf(understanding(page), understanding(owner));
  await checkUnderstanding(owner, flow.question, flow.ownerAnswer, flow.ownerCheckReason);
  await checkUnderstanding(observer, flow.question, flow.observerAnswer, flow.observerCheckReason);
  await decisionsAt(fixture.pages, observer);
  const propose = await form(decisionPanel(owner), "Propose decision wording");
  await propose.getByLabel("Decision wording", { exact: true }).fill(flow.wording);
  await propose.getByLabel("Conditions (optional)", { exact: true }).fill(flow.conditions);
  await propose.getByLabel("Known uncertainty (optional)", { exact: true }).fill(flow.uncertainty);
  if (options.premise) await premiseBox(propose, options.premise.state, options.premise.claim).check();
  await submitTo(owner, propose, "Propose decision wording", "agreement");
  const topicVersion = await shownTopicVersion(decisionPanel(owner));
  for (const page of fixture.pages) await expect(decisionPanel(page).getByRole("heading", { name: `Decision wording v1 · Topic v${topicVersion}`, exact: true })).toBeVisible();
  await stateDecision(owner, "Agree", "RelatedMembers", flow.ownerReason);
  if (observerPosition === "Agree") {
    await stateDecision(observer, "Agree", "Holder", flow.observerReason);
    for (const page of fixture.pages) await expect(decisionPanel(page).getByText("Consensus — all 2 related members agree to wording v1.", { exact: true })).toBeVisible();
  } else {
    await stateDecision(observer, "Hold", "Holder", `Observer hold reason ${unique}`);
  }
  return { ...flow, topicVersion };
}

export const previewOpener = (page: Page) => decisionPanel(page).getByRole("button", { name: "Preview official content", exact: true });
export const previewRegion = (page: Page) => decisionPanel(page).getByRole("region", { name: "Official content preview", exact: true });

/**
 * An action-control that may be used now: drawn, enabled (waits, as a blocked control counts as disabled) and not blocked. A blocked
 * control carries `aria-disabled="true"` and its reason; an allowed one carries no `aria-disabled` at all.
 */
export async function expectActionAllowed(action: Locator): Promise<void> {
  await expect(action).toBeVisible();
  await expect(action).toBeEnabled();
  await expect(action).not.toHaveAttribute("aria-disabled", "true");
}

export async function openPreview(page: Page): Promise<Locator> {
  const opener = previewOpener(page);
  await expectActionAllowed(opener);
  await opener.click();
  const region = previewRegion(page);
  await expect(region).toBeFocused();
  await expect(region.getByText(previewNotice, { exact: true })).toBeVisible();
  return region;
}

/** Presses "Officialize decision" in the open preview and returns the request the browser sent and its response. */
export async function officialize(page: Page) {
  await goToArea(page, "decision");
  const button = previewRegion(page).getByRole("button", { name: "Officialize decision", exact: true });
  await expect(button).toBeEnabled();
  await expect(button).toHaveAccessibleDescription(officializeDescription);
  const [response] = await Promise.all([
    page.waitForResponse(candidate => candidate.request().method() === "POST" && candidate.url().includes("officialize_decision")),
    button.click(),
  ]);
  return { response, request: response.request(), payload: response.request().postDataJSON() as OfficializePayload };
}

// Decision premises (5.4).
export type PremiseClaims = {
  material: string; p: string; q: string; u: string;
  text: { material: string; p: string; pCondition: string; q: string; qCondition: string; u: string; uCondition: string };
};

/** The S-08 proposal or revision checkbox that links one candidate claim, by its accessible name `{state}: “{claim}”`. */
export const premiseBox = (scope: Page | Locator, state: string, claim: string) => scope.getByRole("checkbox", { name: `${state}: “${claim}”`, exact: true });

/** The S-08 status line of the current wording's premise changes. */
export const premiseStatus = (page: Page) => decisionPanel(page).locator("#decision-premise-status");

/**
 * Submits an S-08 form whose server commit succeeds but whose response is lost (`route.fetch()` then abort), waits for the
 * form's outcome-unknown status and returns the exact request body and the committed result the browser never saw.
 */
export async function loseAgreementAcknowledgement(page: Page, target: Locator, name: string): Promise<{ body: string; result: { target_id: string } }> {
  let body: string | null = null;
  let result: { target_id: string } | undefined;
  await page.route("**/*submit_agreement*", async route => {
    body = route.request().postData();
    const response = await route.fetch();
    expect(response.ok(), await response.text()).toBe(true);
    result = await response.json();
    await route.abort("failed");
  }, { times: 1 });
  await target.getByRole("button", { name, exact: true }).click();
  await expect(target.getByRole("alert")).toContainText("Outcome unknown:");
  expect(body).not.toBeNull();
  expect(result).toBeDefined();
  expect(JSON.parse(body!).request.command_id).toMatch(/^[0-9a-f-]{36}$/);
  return { body: body!, result: result! };
}

/**
 * As `tracer_owner`, records a Topic members material `Pilot log`, three conditional assumptions P, Q (citing the material)
 * and U, each with its own condition, and `P Depends on Q`; returns their ids and texts.
 */
export function seedPremiseClaims(directory: string, topic: string, unique: string): PremiseClaims {
  const as = (action: unknown) => workbench(directory, topic, "tracer_owner", action).target_id;
  const text = {
    material: `Pilot log ${unique}`,
    p: `Most decisions are written down ${unique}`, pCondition: `Confirm with the decision log audit ${unique}`,
    q: `Teams keep meeting notes ${unique}`, qCondition: `Check three team folders ${unique}`,
    u: `Lunch moved to noon ${unique}`, uCondition: `Confirm the noon slot ${unique}`,
  };
  const material = as({ RegisterMaterial: { filename: "pilot-log.md", title: text.material, body: `# ${text.material}`, audience: "Topic members", original_location: null, source_revision: null, authored_at_micros: null } });
  const claim = (body: string, condition: string, evidence: { material_id: string; version: number }[]) =>
    as({ RecordClaim: { body, form: "Claim", state: "Conditional assumption", evidence, condition, scope: null, review_result: null } });
  const p = claim(text.p, text.pCondition, []);
  const q = claim(text.q, text.qCondition, [{ material_id: material, version: 1 }]);
  const u = claim(text.u, text.uCondition, []);
  as({ RelateClaim: { claim_id: p, related_claim_id: q, kind: "Depends on" } });
  return { material, p, q, u, text };
}

// Wording refinement (5.5).
export type RefinementPayload = {
  request: {
    command_id: string; topic_id: string;
    action: { ReviseDecision: { topic_version: number; wording_version: number; wording: string; conditions: string | null; uncertainty: string | null; reason: string; premises?: string[] } };
  };
};

/** The S-08 refinement editor, rendered after the preview so it outlives the preview. */
export const refinementRegion = (page: Page) => decisionPanel(page).getByRole("region", { name: "Refine official wording", exact: true });
/** The S-08 change section of the current wording against the previous wording version. */
export const wordingChange = (page: Page) => decisionPanel(page).locator("#wording-change");

/** Presses "Refine wording" in the open preview and returns the editor once it has focus. */
export async function openRefinement(page: Page): Promise<Locator> {
  const button = previewRegion(page).getByRole("button", { name: "Refine wording", exact: true });
  await expect(button).toBeEnabled();
  await button.click();
  const region = refinementRegion(page);
  await expect(region).toBeFocused();
  await expect(previewRegion(page).getByRole("button", { name: "Refine wording", exact: true })).toHaveCount(0);
  return region;
}

/** Presses "Submit as new wording version" and returns the request body the browser sent and the server's response, whatever it is. */
export async function submitRefinement(page: Page): Promise<{ payload: RefinementPayload; response: Response; request: Request }> {
  const [response] = await Promise.all([
    page.waitForResponse(candidate => candidate.request().method() === "POST" && candidate.url().includes("submit_agreement")),
    refinementRegion(page).getByRole("button", { name: "Submit as new wording version", exact: true }).click(),
  ]);
  return { payload: response.request().postDataJSON() as RefinementPayload, response, request: response.request() };
}

// Private official-wording clarification (5.6).
export type WordingClarificationPayload = {
  request: { session_id: string; command_id: string; topic_version: number; wording_version: number };
};
export const wordingClarification = (page: Page) => page.locator('[data-component="wording-clarification"]');
/** The shared draft provenance head (origin mark, then source-use and scope notes) inside a private AI draft `scope`. */
export const draftProvenance = (scope: Locator) => scope.locator("[data-component='draft-provenance']");
/** The region's request button (`aria-disabled` while the last request's outcome is unknown or the session is spent or paused). */
export const wordingRequest = (page: Page) => wordingClarification(page).locator("#wording-clarification-request");
/** The button that sends the retained request again to confirm an unknown outcome, and the region's error line. */
export const wordingRecover = (page: Page) => wordingClarification(page).locator("#wording-clarification-recover");
export const wordingError = (page: Page) => wordingClarification(page).locator("#wording-clarification-error");
/** The line saying the last request's suggestion is ready (gone while another request is under way). */
export const wordingReady = (page: Page) => wordingClarification(page).locator("#wording-clarification-ready");

/** The session after the suggestion `response` answered (`jobSession`): the request is no longer under way and its suggestion is said to be ready. */
export async function wordingSession<S>(page: Page, response: Response): Promise<S> {
  return jobSession<S>(page, response, async () => {
    await expect(wordingRequest(page)).not.toHaveAttribute("aria-busy", "true");
    await expect(wordingReady(page)).toBeVisible();
  });
}

/** Presses the request button without waiting for an answer (a lost response). */
export async function pressSuggestWording(page: Page): Promise<void> {
  await wordingRequest(page).click();
}

/** Confirms an unknown outcome by sending the retained request again, and captures its actual transport. */
export async function recoverWordingSuggestion(page: Page): Promise<{ payload: WordingClarificationPayload; response: Response; request: Request }> {
  const [response] = await Promise.all([
    page.waitForResponse(candidate => candidate.request().method() === "POST" && candidate.url().includes("suggest_wording_clarification")),
    wordingRecover(page).click(),
  ]);
  return { payload: response.request().postDataJSON() as WordingClarificationPayload, response, request: response.request() };
}

/** Sends one explicit private suggestion request and captures its actual transport. */
export async function suggestWording(page: Page): Promise<{ payload: WordingClarificationPayload; response: Response; request: Request }> {
  const [response] = await Promise.all([
    page.waitForResponse(candidate => candidate.request().method() === "POST" && candidate.url().includes("suggest_wording_clarification")),
    pressSuggestWording(page),
  ]);
  return { payload: response.request().postDataJSON() as WordingClarificationPayload, response, request: response.request() };
}

// Private AI claim drafts (14.4; crates/web/src/claim_drafts.rs, crates/wire/src/lib.rs `ClaimDraftProposalWire`).
export type ClaimDraftCitation = { material: { material_id: string; version: number }; start_byte: number; end_byte: number; excerpt: string };
export type ClaimDraftRead = {
  proposal_id: string; status: string; text: string | null; citations: ClaimDraftCitation[]; inputs_used: number;
  perspective_omissions?: Record<string, number>; topic_recordable: boolean;
};
/** The request the app sends to `propose_claim_draft_job`; the DTO may be wrapped in `request`. */
export type ClaimDraftPayload = { request?: ClaimDraftRequest } & Partial<ClaimDraftRequest>;
export type ClaimDraftRequest = { session_id: string; command_id: string; materials: { material_id: string; version: number }[] };
/** The request DTO of a sent claim draft payload. */
export const claimDraftRequestOf = (payload: ClaimDraftPayload): ClaimDraftRequest => (payload.request ?? payload) as ClaimDraftRequest;
/** `payload` with `request` replaced by `next` (same wrapping the app used). */
export const withClaimDraftRequest = (payload: ClaimDraftPayload, next: ClaimDraftRequest): ClaimDraftPayload => (payload.request ? { request: next } : next);

export const claimDrafts = (page: Page) => page.locator('section#claim-drafts[data-component="claim-drafts"]');
export const claimDraftRequestButton = (page: Page) => claimDrafts(page).locator("#claim-draft-request");
export const claimDraftReady = (page: Page) => claimDrafts(page).locator("#claim-draft-ready");
export const claimDraftItem = (page: Page, proposal: string) => claimDrafts(page).locator(`li#claim-draft-${recordTail(proposal)}`);
export const claimDraftItems = (page: Page) => claimDrafts(page).locator('li[data-component="claim-draft"]');
/** The source checkbox of the material `title` at `version` in the claim draft request. */
export const claimDraftSource = (page: Page, title: string, version = 1) =>
  claimDrafts(page).locator("#claim-draft-materials").getByRole("checkbox", { name: `${title} v${version}`, exact: true });

/** Sends one explicit claim draft request for the checked sources and captures the app's actual transport. */
export async function requestClaimDraft(page: Page): Promise<{ payload: ClaimDraftPayload; response: Response; request: Request }> {
  const [response] = await Promise.all([
    page.waitForResponse(candidate => candidate.request().method() === "POST" && candidate.url().includes("propose_claim_draft_job")),
    claimDraftRequestButton(page).click(),
  ]);
  return { payload: response.request().postDataJSON() as ClaimDraftPayload, response, request: response.request() };
}

/** The session after the draft `response` answered: the request is no longer under way and its draft is said to be ready (`jobSession`). */
export async function claimDraftSession<S>(page: Page, response: Response): Promise<S> {
  return jobSession<S>(page, response, async () => {
    await expect(claimDraftRequestButton(page)).not.toHaveAttribute("aria-busy", "true");
    await expect(claimDraftReady(page)).toBeVisible();
  });
}

/** The topic workbench as the member of `page` reads it (the app's own `read_topic_workbench_reflected`, no session question used). */
export async function workbenchValue<T = { claims: { claim_id: string; body: string; form: string; state: string; contributor: string; ai_proposed?: boolean; evidence: unknown[] }[] } & Record<string, unknown>>(page: Page, topic: string): Promise<{ value: T; text: string }> {
  const address = await page.evaluate(() => performance.getEntriesByType("resource").map(entry => entry.name).find(name => name.includes("read_topic_workbench_reflected")) ?? null);
  if (!address) throw new Error(`workbenchValue: ${page.url()} has not read its workbench`);
  const response = await page.request.post(address, {
    headers: { Origin: new URL(page.url()).origin, "Content-Type": "application/json" },
    data: JSON.stringify({ topic_id: topic, minimum: null }),
  });
  const text = await response.text();
  expect(response.ok(), text).toBe(true);
  const read = JSON.parse(text);
  expect(read.status, text).toBe("ready");
  return { value: read.value as T, text };
}

export const claimDraftReviewButton = (page: Page, proposal: string) => claimDraftItem(page, proposal).locator(`#claim-draft-review-${recordTail(proposal)}`);
export const claimDraftProvenance = (page: Page, proposal: string) => draftProvenance(claimDraftItem(page, proposal));
export const claimDraftNotAdoptable = (page: Page, proposal: string) => claimDraftItem(page, proposal).locator(`#claim-draft-private-${recordTail(proposal)}`);
export const claimDraftCitationRows = (page: Page, proposal: string) => claimDraftItem(page, proposal).locator('ul[data-component="claim-draft-citations"] > li');
export const claimDraftText = (page: Page, proposal: string) => claimDraftItem(page, proposal).locator('p[data-component="claim-draft-text"]');
/** The existing claim form (`Record claim`) with the AI draft's notice that appears while a draft is loaded in it. */
export const claimFormElement = (page: Page) => page.locator("#record-claim-form-element");
export const claimAdoptionNotice = (page: Page) => claimFormElement(page).locator('[data-component="claim-draft-adoption"]');
/** The owner's drafts whose source was withdrawn or can no longer be read (their text is not shown). */
export const claimDraftsRevoked = (page: Page) => claimDraftItems(page).and(page.locator('[data-claim-draft-status="revoked"]'));
/** The claim editor's recovery shell after its AI draft's source went away: only the blocked alert and the way out remain. */
export const claimDraftBlocked = (page: Page) => claimFormElement(page).locator("#claim-draft-adoption-blocked");
export const claimDraftDetach = (page: Page) => claimFormElement(page).getByRole("button", { name: "Discard AI draft and start a blank claim", exact: true });
export const claimDraftDiscardConfirm = (page: Page) => claimFormElement(page).getByRole("button", { name: "Discard and start blank", exact: true });
/** The public claim record's AI-origin line for the claim `claim` (absent for a claim not adopted from a draft). */
export const claimAiOrigin = (page: Page, claim: string) => page.locator(`[id="${recordAnchor("claim", claim)}"]`).locator('p[data-component="claim-ai-origin"]');

// Artifact links (3.13; shared by invariant impact and impact review).
export type ArtifactImport = { artifact_id: string; artifact_version: number };
export type ArtifactLink = { artifact_id: string; artifact_version: number; topic_id: string; event_ids: string[] };

/** Imports `body` as a new Markdown artifact through the trusted CLI as `as`; the first import is version 1. */
export function importArtifact(directory: string, as: string, body: string): ArtifactImport {
  const path = join(directory, `${randomUUID()}.md`);
  writeFileSync(path, body);
  const result = JSON.parse(run(["admin", "artifact", "import", "--as", as, "--file", path])) as ArtifactImport;
  expect(result.artifact_id).toMatch(/^[0-9a-f-]{36}$/);
  expect(result.artifact_version).toBe(1);
  return result;
}

/** Links version 1 of `artifact` to `invariant` of `topic` through the trusted CLI as `as`. */
export function linkArtifact(as: string, artifact: string, topic: string, invariant: string): ArtifactLink {
  return JSON.parse(run(["admin", "artifact", "link", "--as", as, "--artifact", artifact, "--version", "1", "--topic", topic, "--invariant", invariant])) as ArtifactLink;
}

// Impact review (5.7, S-09: the topic frame's impact area at `/topics/{topic}/impact`; the impact review, then the executions section).
export const impactReview = (page: Page) => page.locator('[data-component="impact-review"]');
/** One S-09 change row, keyed by the first topic version of its source event. */
export const impactChange = (page: Page, version: number) => impactReview(page).locator(`li#impact-change-v${version}`);
/** The impact review's summary, its first part: the attention items that reach the impact area, then what changed. */
export const impactSummary = (page: Page) => impactReview(page).locator("#impact-summary");
/** The summary's attention part (`Needs your attention`): the attention list of the items that reach the impact area. */
export const impactAttention = (page: Page) => impactSummary(page).locator('#impact-actions[data-component="attention-list"]');
/** The attention part's items, each with its links to where it is done; absent when nothing here needs the member's action. */
export const impactActions = (page: Page) => impactAttention(page).getByRole("list", { name: "Attention items", exact: true }).getByRole("listitem");
/** The summary's lines of what changed, each a link to its part of the screen; absent without a recorded change. */
export const impactSummaryLines = (page: Page) => impactSummary(page).locator("ul#impact-summary-lines > li");
/** Whether the summary is the first part of the read the impact review applied. */
export const summaryLeadsImpactReview = (page: Page) =>
  impactSummary(page).evaluate(summary => summary.parentElement?.matches("[data-reflected-cursor]") === true
    && summary.parentElement.parentElement?.matches('[data-component="impact-review"]') === true && summary.parentElement.firstElementChild === summary);
/** The impact area's on-demand forms whose landing waits for the official view to be left (none should: the impact area has no content view). */
export const impactFocusDeferred = (page: Page) => areaRoot(page, "impact").locator("[data-focus-deferred]");

export type ImpactRead<T> = AppliedRead<T>;

/**
 * Runs `navigate` (by default a visit to the topic's S-09) and returns the impact review read the screen applied, picked by its
 * `data-reflected-cursor`. `navigate` may instead follow a link or the navigation to S-09, but it must start an impact read: the frame starts
 * it on the impact area's first visit and keeps it, so a later router move back applies no new read (use `readAgainReflected` then).
 */
export async function openImpactReview<T>(page: Page, topic: string, navigate: () => Promise<unknown> = () => page.goto(routes.impact(topic))): Promise<ImpactRead<T>> {
  return openAppliedRead<T>(page, impactReview(page), "read_impact_review_reflected", topic, navigate);
}

/** Waits for the open S-09's next settled read whose value satisfies `accept`; start it before the action that causes the read. */
export async function impactRead<T>(page: Page, accept: (value: T) => boolean, timeout = 60_000): Promise<ImpactRead<T>> {
  return settledRead<T>(page, "read_impact_review_reflected", accept, timeout);
}

/** A reflected read a screen applied or settled on, with its JSON text and cursor. */
type AppliedRead<T> = { value: T; text: string; cursor: string };

/**
 * Runs `navigate` and returns the `endpoint` read of `topic` that `surface` applied, picked by its `data-reflected-cursor` (on a descendant, or
 * `at: "root"` on the surface itself): every ready read of that topic is remembered by cursor.
 */
async function openAppliedRead<T>(
  page: Page, surface: Locator, endpoint: string, topic: string, navigate: () => Promise<unknown>, at: "inside" | "root" = "inside",
): Promise<AppliedRead<T>> {
  const reads = new Map<string, AppliedRead<T>>();
  const remember = async (response: Response) => {
    if (!response.ok() || !response.url().includes(endpoint)) return;
    if (response.request().postDataJSON()?.topic_id !== topic) return;
    // A read still in flight when the page closes rejects; that must not fail the test.
    const dto = await response.json().catch(() => null);
    if (dto?.status === "ready") reads.set(dto.cursor, { value: dto.value, text: JSON.stringify(dto), cursor: dto.cursor });
  };
  page.on("response", remember);
  try {
    await navigate();
    await expect(surface).toHaveAttribute("data-hydrated", "true");
    let applied: AppliedRead<T> | undefined;
    await expect.poll(async () => {
      const cursor = await (at === "root" ? surface : surface.locator("[data-reflected-cursor]")).getAttribute("data-reflected-cursor");
      applied = cursor ? reads.get(cursor) : undefined;
      return applied !== undefined;
    }).toBe(true);
    return applied!;
  } finally {
    page.off("response", remember);
  }
}

/** Waits for the next settled `endpoint` read whose value satisfies `accept` (its body taken as it arrived); start it before the action that causes the read. */
async function settledRead<T>(page: Page, endpoint: string, accept: (value: T) => boolean, timeout: number): Promise<AppliedRead<T>> {
  const { body } = await readyResponse<T>(page, candidate => candidate.url().includes(endpoint) && candidate.ok(), accept, timeout);
  return { value: body.value, text: JSON.stringify(body), cursor: body.cursor };
}

// Reconsideration (5.8).
export type NoChangePayload = { request: { command_id: string; topic_id: string; reconsideration: number; topic_version: number; reason: string } };
export type NoChangeResult = { reconsideration: number; closed: boolean; cursor: string };

/** The S-08 section of the open reconsideration; it is absent while no reconsideration is open. */
export const reconsiderationPanel = (page: Page) => decisionPanel(page).locator("section#decision-reconsideration");
/** The decision area's official status line that says the reconsideration closed (the landing of the confirmation that closed it). */
export const reconsiderationClosed = (page: Page) => decisionPanel(page).locator("p#decision-reconsideration-closed");
/** Reconsideration `number` in one screen's reconsideration list (`prefix` = the screen's id prefix). */
export const reconsiderationRecord = (scope: Locator, prefix: "decision" | "official" | "impact", number: number) =>
  scope.locator(`ol#${prefix}-reconsiderations > li#${prefix}-reconsideration-${number}`);

/** The success sentence of a confirmation that no change is needed: whether it closed reconsideration `reconsideration` (from the server's answer). */
export function noChangeOutcome(reconsideration: number, closed: boolean): string {
  return closed
    ? `No change needed recorded. Reconsideration ${reconsideration} is closed: every related member confirmed that no change is needed.`
    : `No change needed recorded. Reconsideration ${reconsideration} stays open until every related member confirms.`;
}

/**
 * Moves to the decision area, opens its `Confirm that no change is needed` form (after the open reconsideration's section) and fills its
 * reason, without submitting.
 */
export async function fillNoChange(page: Page, reason: string): Promise<Locator> {
  await goToArea(page, "decision");
  const confirm = await form(decisionPanel(page), "Confirm no change needed");
  await confirm.getByRole("textbox", { name: "Why no change is needed", exact: true }).fill(reason);
  return confirm;
}

/**
 * Confirms that no change is needed: the form closes, says whether the reconsideration closed, and the focus lands on the open
 * reconsideration's section or, when this confirmation closed it, on the official status line that says so.
 */
export async function confirmNoChange(page: Page, reason: string): Promise<{ payload: NoChangePayload; request: Request; result: NoChangeResult }> {
  const confirm = await fillNoChange(page, reason);
  return impactSubmit<NoChangePayload["request"], NoChangeResult>(page, confirm, "Confirm no change needed", noChangeCommit);
}

// Participation scope objections (5.10, `section#impact-scope` of S-09).
export type RaiseScopeObjectionRequest = { command_id: string; topic_id: string; impact: string; reason: string };
export type JudgeScopeObjectionRequest = { command_id: string; topic_id: string; objection: number; version: number; judgment: "accept" | "reject"; reason: string };
export type ScopeObjectionResult = { objection: number; version: number; outcome: "accepted" | "rejected" | null; cursor: string };
export type ScopeObjectionCommand<P> = { payload: { request: P }; request: Request; result: ScopeObjectionResult };

export const impactScope = (page: Page) => impactReview(page).locator("section#impact-scope");
/** Participation objection `number` in the open S-09's objection list. */
export const scopeObjection = (page: Page, number: number) => impactScope(page).locator(`ol#impact-scope-objections > li#impact-scope-objection-${number}`);
export const scopeRaisedLine = (number: number) =>
  `Participation objection ${number} recorded. The participation scope is unchanged until the topic owner, you and every related member state the same judgment.`;
export function scopeJudgedLine(outcome: ScopeObjectionResult["outcome"], objector: string): string {
  if (outcome === "accepted") return `Judgment recorded. The objection is accepted: ${objector} is now a related member.`;
  if (outcome === "rejected") return "Judgment recorded. The objection is rejected; the participation scope is unchanged.";
  return "Judgment recorded. The objection stays unresolved until every required party states the same judgment.";
}

/** Moves to the impact area, opens its `Raise a participation objection` form and fills it, without submitting. */
export async function fillScopeObjection(page: Page, impact: string, reason: string): Promise<Locator> {
  await goToArea(page, "impact");
  const raise = await form(impactScope(page), "Object to the participation scope");
  await raise.getByRole("textbox", { name: "How the decision affects you", exact: true }).fill(impact);
  await raise.getByRole("textbox", { name: "Why you should take part", exact: true }).fill(reason);
  return raise;
}

/** Raises a participation objection: the form closes, its opener goes, it says so and the focus lands on `li#impact-scope-objection-{n}`. */
export async function raiseScopeObjection(page: Page, impact: string, reason: string): Promise<ScopeObjectionCommand<RaiseScopeObjectionRequest>> {
  const raise = await fillScopeObjection(page, impact, reason);
  return impactSubmit<RaiseScopeObjectionRequest, ScopeObjectionResult>(page, raise, "Object to the participation scope", impactCommit("raise_scope_objection"));
}

/** Moves to the impact area, opens the `Judge this objection` form of objection `number` and fills it (the judgment by its name), without submitting. */
export async function fillScopeJudgment(page: Page, number: number, judgment: "Accept" | "Reject", reason: string): Promise<Locator> {
  await goToArea(page, "impact");
  const judge = await form(scopeObjection(page, number), `Judge objection ${number}`);
  await judge.getByRole("radio", { name: judgment, exact: true }).check();
  await judge.getByRole("textbox", { name: "Reason for your judgment", exact: true }).fill(reason);
  return judge;
}

/**
 * Judges objection `number` (raised by `objector`): the form closes (its opener goes once the objection is decided), says what the judgment
 * decided and the focus lands on the objection.
 */
export async function judgeScopeObjection(page: Page, number: number, judgment: "Accept" | "Reject", reason: string, objector: string): Promise<ScopeObjectionCommand<JudgeScopeObjectionRequest>> {
  const judge = await fillScopeJudgment(page, number, judgment, reason);
  const outcome = (result: unknown) => scopeJudgedLine((result as ScopeObjectionResult).outcome, objector);
  return impactSubmit<JudgeScopeObjectionRequest, ScopeObjectionResult>(page, judge, `Judge objection ${number}`, impactCommit("judge_scope_objection", outcome));
}

/** Opens the topic overview and returns the attention list its fresh load read, once the overview has applied its read. */
export async function openTopicAttention<L>(page: Page, topic: string): Promise<L> {
  const loaded = attentionRead<L>(page, topic, () => true);
  await page.goto(routes.topic(topic));
  const { list } = await loaded;
  await readyOverview(page);
  return list;
}

/** The overview's related-member reasons (`#related-member-{handle}`, in the context-summary). */
export const relatedMembers = (page: Page) => page.locator('p[id^="related-member-"]');

/** The open S-09 shows `version` as the topic version of the impact read it applied. */
export async function impactAt(page: Page, version: number, options?: { timeout: number }) {
  await expect(impactReview(page).locator("[data-reflected-cursor]")).toHaveAttribute("data-topic-version", String(version), options);
}

/** The heading of the frame's one refusal screen (`Topic unavailable`), the same on every address of a topic the member may not open. */
export const topicRefused = (page: Page) => page.getByRole("main").getByRole("heading", { name: "Topic unavailable", exact: true });
/** The same heading announced: a live revocation replaces the shown topic with the refusal as one alert (an arrival is no alert). */
export const topicRevoked = (page: Page) => page.getByRole("main").getByRole("alert").getByRole("heading", { name: "Topic unavailable", exact: true });

/**
 * Visits `path` of `topic` as a member who may not open it and returns the topic read's answer (`{status} {body}`): the frame's one refusal
 * screen (`Topic unavailable`), and no impact, artifacts, client relay or settings screen (their reads never start in a refused frame).
 */
export async function refusedTopicRead(page: Page, path: string, topic: string): Promise<string> {
  // The read of THIS topic that can still be read: the body is taken inside the predicate, before anything can navigate. A response of the
  // document being left (a live read in flight when the page is told to go) has lost its body to the navigation and is not the read being waited for.
  let body = "";
  const read = page.waitForResponse(async response => {
    if (!response.url().includes("load_topic_ai_reflected") || !(response.request().postData() ?? response.url()).includes(topic)) return false;
    try {
      body = await response.text();
      return true;
    } catch {
      return false;
    }
  });
  await page.goto(path);
  const response = await read;
  await expect(topicRefused(page)).toBeVisible();
  await expect(page.getByRole("main").getByRole("alert")).toHaveCount(0);
  await expect(areaRoot(page, "impact")).toHaveCount(0);
  await expect(areaRoot(page, "artifacts")).toHaveCount(0);
  await expect(areaRoot(page, "client-relay")).toHaveCount(0);
  await expect(areaRoot(page, "settings")).toHaveCount(0);
  return `${response.status()} ${body}`;
}

// Shared expectations (epic 5).
// Waits for another browser's live refresh, or a CLI-triggered one.
export const live = { timeout: 30_000 };
export const cliLive = { timeout: 60_000 };
export const conflict = "Context changed since you loaded it; reload to compare";
export const notificationKeys = ["cursor", "kind", "schema_version", "topic_id"];
export const uuid = /[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}/i;
export const uuids = /[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}/gi;
/** Every identifier outside the test's unique marker belongs to the allowed set. */
export function onlyIds(json: string, unique: string, allowed: string[]) {
  expect((json.split(unique).join("").match(uuids) ?? []).filter(id => !allowed.includes(id.toLowerCase()))).toEqual([]);
}

/** What a page shows: its markup, its accessibility tree and its title. */
export type Surfaces = { html: string; tree: string; title: string };

export async function surfacesOf(page: Page): Promise<Surfaces> {
  return { html: await page.content(), tree: await page.locator("body").ariaSnapshot(), title: await page.title() };
}

/** The accessibility-tree property line of a link whose address is exactly `href` (quoted when the snapshot quotes it). */
export const urlLine = (line: string, href: string) => [`- /url: ${href}`, `- /url: "${href}"`].includes(line.trim());

/** The attributes of an opening tag (`<a …>`): each name with its value (quotes dropped; `""` for one with no value), as the browser's markup serializes them. */
const attributesOf = (tag: string) =>
  [...tag.replace(/^<[^\s>/]+/, "").matchAll(/\s+([^\s"'<>/=]+)(?:\s*=\s*(?:"([^"]*)"|'([^']*)'|([^\s"'=<>`]+)))?/g)].map(match => ({
    text: match[0],
    name: match[1].toLowerCase(),
    value: match[2] ?? match[3] ?? match[4] ?? "",
  }));

/**
 * The markup without the `href="…"` attribute of the download anchors: an `<a>` that has a real `download` attribute (judged by attribute names,
 * never by the word in another attribute's value) and whose `href` is exactly one of `hrefs`; any other attribute or element stays.
 */
export const withoutDownloadHrefs = (html: string, hrefs: string[]) =>
  html.replace(/<a\b[^>]*>/g, tag => {
    const attributes = attributesOf(tag);
    if (!attributes.some(attribute => attribute.name === "download")) return tag;
    return attributes.reduce((rest, attribute) => (attribute.name === "href" && hrefs.includes(attribute.value) ? rest.replace(attribute.text, "") : rest), tag);
  });

/**
 * `surfaces` name no record by its identifier: once exactly the `href="…"` attribute of each download anchor (`<a … download>`) whose address is
 * in `hrefs` and the accessibility tree's `/url:` lines of those addresses are removed (and the test's marker, as `onlyIds` does), the topic's id
 * is the only identifier left. The same address anywhere else — visible text, `data-href` or another attribute, a link that is no download, the
 * title — is still scanned. `others` are identifiers a surface shows of other topics the viewer may see (the home lists every topic of the
 * account); the caller must keep this topic's records out of them.
 */
export function onlyTopicAndLinks(surfaces: Surfaces, unique: string, topic: string, hrefs: string[], others: string[] = []) {
  const allowed = [topic, ...others];
  onlyIds(withoutDownloadHrefs(surfaces.html, hrefs), unique, allowed);
  onlyIds(surfaces.tree.split("\n").filter(line => !hrefs.some(href => urlLine(line, href))).join("\n"), unique, allowed);
  onlyIds(surfaces.title, unique, allowed);
}

/** The one scan configuration of a spec: the real page and every planted control go through it, so a control exercises the policy the page is held to. */
export const scanPolicy = (unique: string, topic: string, hrefs: string[] = [], others: string[] = []) => (surfaces: Surfaces) =>
  onlyTopicAndLinks(surfaces, unique, topic, hrefs, others);

/**
 * Plants `shape` (the exact text of an address or identifier that a removed exemption used to hide) into the markup as a link, into the
 * accessibility tree as a `/url:` line and into the title, one surface at a time; each is a copy of `seen` that `scan` must refuse.
 */
export const plantedSurfaces = (seen: Surfaces, shape: string): Surfaces[] => [
  { ...seen, html: `${seen.html}<a href="${shape}">planted</a>` },
  { ...seen, tree: `${seen.tree}\n- link "planted":\n  - /url: ${shape}` },
  { ...seen, title: `${seen.title} ${shape}` },
];
export const escape = (text: string) => text.replace(/[.*+?^${}()|[\]\\]/g, "\\$&");
export const holdsOnly = "A judgment holds only when every required judge states the same judgment.";
export const missing = (stated: number, required: number) => `Judgment pending: ${stated} of ${required} required judges stated. ${holdsOnly}`;
export const differ = `Judgment pending: the required judges stated different judgments. ${holdsOnly}`;
export const holds = (kind: string, round: number, topic: number) => `Judgment holds: ${kind}. Every required judge stated ${kind} in round ${round} at Topic v${topic}.`;
export const haltedState = "Execution state: Halted pending judgment. Progress and completion are refused until every required judge states the same judgment: Stop or Resume.";
export const haltedOpen = (t: number, v: number, r: number) =>
  `Judgment requested at Topic v${t}: official version ${v} is under reconsideration (reconsideration ${r}). This execution is treated as irreversible, so it is halted until every required judge states the same judgment.`;
export const haltedClosed = (t: number, v: number, r: number) =>
  `Judgment requested at Topic v${t} for reconsideration ${r} of official version ${v}. The reconsideration is closed, but this execution stays halted until every required judge states the same judgment.`;
export const openHeading = (r: number, n: number) => `Reconsideration ${r} is open for official version ${n}`;
export const closedByOfficial = (r: number, m: number) => `Reconsideration ${r} closed when the decision was officialized again as official version ${m}.`;
export const statusLine = (official: number, topic: number) => `Official version ${official} records decision wording v1 at Topic v${topic}. Read it in the Official view of the topic workbench.`;
export const opened = (x: number, text: string) => `Opened reconsideration — Topic v${x}: ${text}`;
export const reofficializedLine = (r: number, n: number, m: number, c: number) => `Reconsideration ${r} of official version ${n} — closed by official version ${m} at Topic v${c}`;

// Client relay (6.1, S-11 at `/topics/{topic}/client-relay`).
/** `marks` are the exact accessible names of the context-change checkboxes (6.3) to check; without them nothing is marked. */
export type ClientAnswerInput = { quote: string; speaker: string; channel: "meeting" | "call" | "email" | "message" | "other"; date: string; marks?: string[] };
/** `context_topic_version` is present only when the answer marked records it changes (6.3). */
export type ClientRelayResult = { question: number; statement: number | null; cursor: string; context_topic_version?: number };
export type ClientRelayCommand<P, R = ClientRelayResult> = { payload: { request: P }; request: Request; result: R };
/** The kind line of a client answer. */
export const answerKind = "Client answer (client statement, verbatim)";
/** The response line of a client question or relayed result while no client response is recorded. */
export const noResponse = "No client response recorded";

// The overview's client relay line (its area status's fourth line) and the client relay area's summary (6.9, 12.18).
/** The overview's client relay line of its area status: the counts, the client review line (with official content) and `Open Client relay`. */
export const relaySummary = (page: Page) => areaStatus(page).locator('li#client-relay-summary[data-component="client-relay-summary"]');
/** The counts sentence of the overview's client relay line, and its client review line. */
export const relaySummaryCounts = (page: Page) => relaySummary(page).locator("#client-relay-summary-counts");
export const relaySummaryReview = (page: Page) => relaySummary(page).locator("#client-relay-summary-review");
/** The overview's client relay line before the frame's summary read arrived. */
export const relayStatusLoading = "Loading client relay status…";
export async function relaySummaryRead<T>(page: Page, accept: (value: T) => boolean, timeout = 60_000): Promise<AppliedRead<T>> {
  return settledRead<T>(page, "read_client_relay_summary_reflected", accept, timeout);
}
export const noRelayRecords = "No client questions or client statements are recorded yet.";
/** The client relay area's summary, the first part of the read it applied: the counts, what waits for the client, the source counts and the review line. */
export const relayAreaSummary = (page: Page) => clientRelay(page).locator("section#relay-summary");
export const relayAreaCounts = (page: Page) => relayAreaSummary(page).locator("p#relay-summary-counts");
export const relaySources = (page: Page) => relayAreaSummary(page).locator("p#relay-summary-sources");
export const relayAreaReview = (page: Page) => relayAreaSummary(page).locator("p#relay-summary-review");
/** The summary's questions that wait for the client (each a link to its question), in list order; absent when none waits. */
export const waitingLines = (page: Page) => relayAreaSummary(page).locator("ul#relay-waiting > li");
export const nothingWaiting = "No question is waiting for the client.";
/** The summary's line of question `n` that waits for the client, at stage `stage` (`stageRelayed`, …). */
export const waitingLine = (n: number, stage: string) => `Question ${n}: ${stage}`;
/** The summary's source counts: client statements in the client's own words, team interpretations apart from them, statements without one. */
export const relaySourcesLine = (s: number, i: number, u: number) =>
  `${s} client ${s === 1 ? "statement" : "statements"} in the client's own words; ${i} team ${i === 1 ? "interpretation" : "interpretations"} recorded apart from them; ${u} ${u === 1 ? "statement has" : "statements have"} no team interpretation.`;
/** Whether the summary is the first part of the client relay read the area applied. */
export const summaryLeadsClientRelay = (page: Page) =>
  relayAreaSummary(page).evaluate(summary => summary.parentElement?.matches("[data-reflected-cursor]") === true
    && summary.parentElement.closest('[data-area="client-relay"]') !== null && summary.parentElement.firstElementChild === summary);
export const relayCounts = (q: number, u: number, r: number, s: number) =>
  `Client questions: ${q} kept · ${u} unconfirmed by client · ${r} with no response recorded (not an answer, agreement or acceptance). Client statements recorded: ${s}.`;
export type AttentionLink = { label: string; anchor: string; screen?: "impact" | "client_relay" | "artifacts" | "handoff" };
// Artifact and handoff attention (entry 11; crates/application/src/services/attention/items/artifacts.rs): the fixed sentences of the three items.
/** `{kind}` is the draft kind's label (PRD, UX, Architecture, Epic or Story); `parts` the headings in template order, an undetermined one last. */
export const draftReviewReason = (kind: string, version: number, parts: string) => `${kind} draft v${version} needs review. Recorded changes since it was generated reach: ${parts}.`;
export const draftReviewImpact = (kind: string) => `It is the latest ${kind} draft of this topic. It is a draft, not the team's agreement or the official content, and it describes an earlier context until it is updated.`;
export const draftReviewAction = "Compare the affected parts with the current context, then update the draft or generate a new one.";
export const deliveredChangedReason = (n: number, date: string, labels: string) => `Export ${n}, delivered on ${date}, no longer matches the topic: ${labels} changed since delivery.`;
export const deliveredChangedImpact = "The recipient still has the delivered version. IdeaPot did not notify anyone outside and cannot recall or change copies already given.";
export const deliveredChangedAction = "Review the changes in the delivery record. If the recipient needs the current version, prepare a re-delivery; nothing is sent automatically.";
export const pendingReason = (n: number, topicVersion: number, previous?: number) =>
  previous === undefined
    ? `You exported Export ${n} at Topic v${topicVersion}; its delivery is not recorded.`
    : `You exported Export ${n}, a re-delivery of Export ${previous}, at Topic v${topicVersion}; its delivery is not recorded.`;
export const pendingImpact = "Exported is not delivered. IdeaPot does not send the file and does not know whether the recipient has it.";
export const pendingAction = "If you gave this file to the recipient, record its delivery. If you did not, nothing else is needed.";
/** Every notification kind the server can send; no attention item adds one (`unknown` is only what a client cannot read). */
export const knownKinds = ["resync", "access_recheck", "topic", "material", "claim", "share", "ai_session", "expert_request", "understanding", "agreement", "execution", "participation_scope", "client_relay", "artifact", "concept", "delivery"];
export const statementChangedImpact = (t: number) => `You are a related member. Understanding checks and decision statements from before Topic v${t} are no longer current.`;
export const recheckAction = (t: number) => `Read what the client said, then check your understanding or state your position again at Topic v${t}.`;
export const answerReason = (actor: string, q: number, s: number) => `${actor} recorded the client's answer to your question ${q} as client statement ${s}.`;
export const answerImpact = "It is the client's answer in their own words, recorded by the team; it is not a team interpretation or the team's agreement.";
export const readAnswer = "Read the client's answer.";
export const reviewReason = (outcome: ClientReviewOutcome, recorder: string, n: number, k: number, v: number) => {
  const verb = { accepted: "accepted", conditionally_accepted: "accepted", not_accepted: "did not accept", change_requested: "requested changes to" }[outcome];
  return `${recorder} recorded that the client ${verb} official version ${v}${outcome === "conditionally_accepted" ? " with conditions" : ""} (client review response ${n} to relay ${k}).`;
};
export const acceptanceImpact = (v: number, conditional = false) =>
  `The client's acceptance is recorded only for official version ${v}. It does not change the team's agreement or the official content.${conditional ? " The client's conditions are in the client relay." : ""}`;
export const unmarkedReviewImpact = "It is not marked as changing the existing context, so the topic, its agreement and its official content are unchanged.";
export const markedReviewImpact = (t: number) => `It changed the existing context at Topic v${t}. Understanding checks and decision statements from before it are no longer current.`;
export const readResponse = "Read the client's response.";

/** The client relay area (S-11): its root, inside the topic frame. */
export const clientRelay = (page: Page) => areaRoot(page, "client-relay");
/** Client question `number` in the open S-11's question list. */
export const clientQuestion = (page: Page, number: number) => clientRelay(page).locator(`ol#client-questions-list > li#client-question-${number}`);
/** Client statement `statement` (a recorded answer or opinion) in the open S-11. */
export const clientStatement = (page: Page, statement: number) => clientRelay(page).locator(`li#client-statement-${statement}`);
/** The answer-form checkbox that marks one record the client's words change, by its exact accessible name (6.3). */
export const clientContextBox = (scope: Page | Locator, name: string) => scope.getByRole("checkbox", { name, exact: true });
/** The closed-by-default detail-disclosure of question `n`'s relay and no-response records (`Relay records (k)`); absent while it has none. */
export const relayHistoryOf = (page: Page, n: number) => clientQuestion(page, n).locator(`details#client-question-${n}-history[data-component="detail-disclosure"]`);
/** The closed-by-default detail-disclosure of statement `s`'s earlier wordings (`Earlier wordings (k)`); absent while it was never corrected. */
export const earlierWordingsOf = (page: Page, s: number) => clientStatement(page, s).locator(`details#client-statement-${s}-earlier[data-component="detail-disclosure"]`);
/** The summary text of a relay history or an earlier-wordings disclosure. */
export const disclosureText = (details: Locator) => summaryOf(details).locator(".detail-disclosure__text");
/**
 * Opens question `n`'s relay history (a detail-disclosure, closed by default, its content mounted) when it is closed and returns it: its
 * `ul#client-question-{n}-relays` and `ul#client-question-{n}-no-responses` are then shown.
 */
export async function relayHistory(page: Page, n: number): Promise<Locator> {
  const details = relayHistoryOf(page, n);
  if (!(await isOpen(details))) await summaryOf(details).click();
  await expect(details).toHaveJSProperty("open", true);
  return details;
}
/** Opens statement `s`'s earlier wordings (closed by default) when it is closed and returns its corrections, oldest first. */
export async function earlierWordings(page: Page, s: number): Promise<Locator> {
  const details = earlierWordingsOf(page, s);
  if (!(await isOpen(details))) await summaryOf(details).click();
  await expect(details).toHaveJSProperty("open", true);
  return corrections(page, s);
}

// Client statements that change the existing context (6.3; crates/web/src/client_relay.rs, crates/domain/src/client_relay.rs,
// crates/application/src/services/{context_reason,impact}.rs).
/** The S-07, S-08, attention and reconsideration cause sentence of a statement that changed the context at Topic v`t`. */
export const contextCause = (s: number, recorder: string, t: number) => `Client statement ${s} recorded by ${recorder} changed the existing context at Topic v${t}.`;
/** The S-09 cause sentence of that statement's row. */
export const contextRowCause = (s: number, q: number) => `Client statement ${s} (an answer to question ${q}) changes the existing context.`;
/** The S-11 result line of a marked answer. */
export const contextResult = (n: number, s: number, t: number) => `Client answer recorded for question ${n} as statement ${s}. It changed the existing context at Topic v${t}.`;
export const notMarked = "Not marked as changing the existing context.";
export const noSuchTarget = "Choose what the client's words change from this topic's claims, invariants and decision.";
export const tooMany = "Mark at most 8 records the client's words change.";
export const duplicate = "Mark each claim, invariant or the decision only once.";

/** The UTC calendar date `days` from now, as the answer form takes it. */
export const utcDay = (days: number) => new Date(Date.now() + days * 86_400_000).toISOString().slice(0, 10);
/** The UTC midnight of `date` in microseconds, as the browser sends it. */
export const utcMidnight = (date: string) => Date.parse(`${date}T00:00:00Z`) * 1000;
/** A new command with the same body except `change`. */
export const freshCommand = <P extends object>(body: { request: P }, change: Partial<P> = {}) => ({ request: { ...body.request, command_id: randomUUID(), ...change } });

/** The open S-11 shows `version` as the topic version of the client relay read it applied. */
export async function clientRelayAt(page: Page, version: number, options?: { timeout: number }) {
  await expect(clientRelay(page).locator("div.client-relay__body[data-reflected-cursor]")).toHaveAttribute("data-topic-version", String(version), options);
}

/**
 * Runs `navigate` (by default a visit to the topic's S-11) and returns the client relay read the screen applied, picked by its
 * `data-reflected-cursor`. `navigate` may instead follow the navigation or a link to the screen, but it must start a client relay read: the frame
 * starts it on the area's first visit and keeps it, so a later router move back applies no new read (use `reloadClientRelay` then).
 */
export async function openClientRelay<T>(page: Page, topic: string, navigate: () => Promise<unknown> = () => page.goto(routes.clientRelay(topic))): Promise<AppliedRead<T>> {
  return openAppliedRead<T>(page, clientRelay(page), "read_client_relay_reflected", topic, navigate);
}

/** Waits for the open S-11's next settled read whose value satisfies `accept`; start it before the action that causes the read. */
export async function clientRelayRead<T>(page: Page, accept: (value: T) => boolean, timeout = 60_000): Promise<AppliedRead<T>> {
  return settledRead<T>(page, "read_client_relay_reflected", accept, timeout);
}

/** Reads the open S-11 again through the context header's `Read again` and returns the client relay read it applied. */
export async function reloadClientRelay<T>(page: Page): Promise<T> {
  return readAgainReflected<T>(page, clientRelay(page), "read_client_relay_reflected");
}

/**
 * An S-11 form posting to `endpoint`: the frame's client relay read issued after the POST response finishes (it holds the commit), then the
 * client relay area is ready.
 */
export const relayCommit = (endpoint: string): SubmitWait => ({
  post: endpoint, refresh: { read: "read_client_relay_reflected", afterPost: true }, settle: readyClientRelay,
});

/**
 * Submits the filled S-11 form `target` named `name` as `submitForm` does (it closes, says so beside its opener and the focus lands on the new
 * or changed record) and returns the request the browser sent with the server's answer.
 */
export async function relaySubmit<P, R>(page: Page, target: Locator, name: string, endpoint: string): Promise<ClientRelayCommand<P, R>> {
  const { payload, request, result } = await impactSubmit<P, R>(page, target, name, relayCommit(endpoint));
  return { payload, request, result };
}

/** The name of the S-11 question form (its opener is `Add a question`). */
export const poseForm = "Add a question for the client";

/** Opens the S-11 question form and fills `question`, without submitting. */
export async function fillClientQuestion(page: Page, question: string): Promise<Locator> {
  const pose = await form(clientRelay(page), poseForm);
  await pose.getByRole("textbox", { name: "Question for the client", exact: true }).fill(question);
  return pose;
}

/** Saves `question` through the S-11 question form: it closes, says so beside its opener and the focus lands on the new question. */
export async function poseClientQuestion<P>(page: Page, question: string): Promise<ClientRelayCommand<P>> {
  const pose = await fillClientQuestion(page, question);
  return relaySubmit<P, ClientRelayResult>(page, pose, poseForm, "pose_client_question");
}

/** Opens the answer form of question `number` and fills it with `input`, without submitting. */
export async function fillClientAnswer(page: Page, number: number, input: ClientAnswerInput): Promise<Locator> {
  const answer = await form(clientQuestion(page, number), clientAnswerFormName(number));
  await answer.getByRole("textbox", { name: "Client's words (verbatim)", exact: true }).fill(input.quote);
  await answer.getByRole("textbox", { name: "Who said it (client side)", exact: true }).fill(input.speaker);
  await answer.getByRole("combobox", { name: "Channel", exact: true }).selectOption(input.channel);
  await answer.getByRole("textbox", { name: "Said on (UTC date)", exact: true }).fill(input.date);
  for (const mark of input.marks ?? []) await clientContextBox(answer, mark).check();
  return answer;
}

/** Records a client answer to question `number` through S-11: the form closes, says so and the focus lands on the new statement. */
export async function recordClientAnswer<P>(page: Page, number: number, input: ClientAnswerInput): Promise<ClientRelayCommand<P>> {
  const answer = await fillClientAnswer(page, number, input);
  return relaySubmit<P, ClientRelayResult>(page, answer, clientAnswerFormName(number), "record_client_answer");
}

// Client opinions and team interpretations (6.4; crates/web/src/{client_relay,workbench}.rs, crates/domain/src/client_relay.rs,
// crates/application/src/services/{client_relay,workbench}.rs).
/** `context_topic_version` is present only when the opinion marked records it changes (6.3). */
export type ClientOpinionResult = { statement: number; cursor: string; context_topic_version?: number };
export type ClientOpinionCommand<P> = { payload: { request: P }; request: Request; result: ClientOpinionResult };
/** A workbench command as the browser sends it to `submit_workbench`. */
export type WorkbenchPayload<A> = { request: { command_id: string; topic_id: string; action: A } };

export const clientOpinionKind = "Client opinion (client statement, verbatim)";
/** The fixed S-11 label of a claim that cites a client statement, and the S-11 line of a statement no claim cites. */
export const teamInterpretation = "Team interpretation (written by the team, not a client statement)";
export const noInterpretation = "No team interpretation recorded";
/** The one answer to a cited number that is not this topic's client statement (unknown, another topic's, version 0). */
export const noSuchStatement = "Choose client statements recorded in this topic's client relay.";
export const tooManyStatements = "Cite at most 8 client statements.";
export const duplicateStatement = "Cite each client statement only once.";
/** An S-02 authoring form's line of a command whose response was lost (the form stays open, its inputs kept). */
export const formUnknown = "Outcome unknown: the result could not be confirmed. Your inputs are retained; submit again to confirm (the same request is reused).";
/** The display languages the deletion specs read. */
export type Locale = "en" | "ko";
/** The name of the material's deletion form and of its opener button. */
export const requestName = "Request deletion of the original text";
/** The accessible name of the materials region, per locale. */
export const materialsName = { en: "Materials", ko: "자료" } as const;
/** The sentence of the reason "the recovery record does not hold this deletion" (`Msg::DeletionReasonRecordNotDurable`), per locale. */
export const recordNotDurable = {
  en: "The recovery record does not yet durably hold this deletion.",
  ko: "복구용 기록에 이 삭제가 아직 안전하게 반영되지 않았습니다.",
} as const;
/** The heading and the state of a material whose deletion is requested but not confirmed (S-05): the row names nothing else of the material. */
export const pendingDeletionHeading = "Material awaiting deletion confirmation";
export const pendingDeletionState = "Deletion not confirmed yet";
/**
 * What the row of a requested deletion says once the server's judgment is read (S-05): the state names (only `confirmed` says the deletion is done),
 * the one "check again" button, the sentence a check that found the removal confirmed announces, and the sentence of the reason every request
 * keeps open until an operator states the copy lists.
 */
export const deletionStage = {
  en: {
    removing: "Removing, not confirmed yet", remaining: "Removal confirmed, steps remain", confirmed: "Deletion confirmed", retry: "Check again",
    checked: "Checked again. The removal is confirmed; the steps below remain.", open: "Still open",
    unattested: "The operator has not yet stated that every backup and provider copy is listed.",
  },
  ko: {
    removing: "제거 중, 아직 확인되지 않음", remaining: "제거 확인됨, 남은 항목 있음", confirmed: "삭제 확인됨", retry: "다시 확인",
    checked: "다시 확인했습니다. 제거는 확인되었고, 아래 항목이 남아 있습니다.", open: "남은 항목",
    unattested: "운영자가 모든 백업·제공자 사본을 목록에 올렸다고 아직 진술하지 않았습니다.",
  },
} as const;
/** An S-02 authoring form's line when the input changed while the earlier submission is unconfirmed. */
export const formUnconfirmedEdited = "The earlier submission is not confirmed yet. Submit it unchanged to confirm it before changing anything.";
/** The claim form's help under the client statements it can cite. */
export const recordCitationHelp = "Citing a client statement records this claim as the team's interpretation of what the client said. A citation is not evidence: a verified fact still needs readable evidence. The client's words on the client relay do not change.";
/** The claims section marks the new claim whose focus it deferred because its record is hidden (the official view); the marker is the app's own, not user text. */
export const claimFocusDeferred = (page: Page, claim: string) => page.locator(`section[data-focus-deferred="${recordAnchor("claim", claim)}"]`);
/**
 * The success sentence beside the opener of the S-02 authoring form whose ids start with `base` (`review-claim-{tail}`, `revise-purpose`, …) after a confirmed commit.
 * It is the member's own record: it ends when the member changes something else on the surface, leaves the screen and returns, or the topic version passes the one it
 * belongs to (a success confirmed while the screen was away is never drawn on return); failures, unknown outcomes and their resend stay.
 */
export const formOutcome = (page: Page, base: string) => page.locator(`[id="${base}-outcome"]`);
/** The status line of the on-demand form whose ids start with `base`: the count of problems, a refusal, a conflict or an unknown outcome. */
export const formStatus = (page: Page, base: string) => page.locator(`[id="${base}-status"]`);
/**
 * The status line of the on-demand form `base` says `text` and is announced at once: every form status (the count of problems, a refusal, a
 * conflict, an unknown or unconfirmed outcome) is an error or warning `FeedbackMessage` (crates/web/src/form.rs `FormStatusLine`), so
 * `role="alert"`. Returns the line.
 */
export async function expectFormStatus(page: Page, base: string, text: string): Promise<Locator> {
  const line = formStatus(page, base);
  await expect(line).toHaveText(text);
  await expect(line).toHaveAttribute("role", "alert");
  return line;
}
/**
 * The success sentence of the on-demand form `base` says `text` and is announced politely: a success `FeedbackMessage` (crates/web/src/form.rs
 * `FormOutcome`), so `role="status"`. Returns the sentence.
 */
export async function expectFormOutcome(page: Page, base: string, text: string): Promise<Locator> {
  const line = formOutcome(page, base);
  await expect(line).toHaveText(text);
  await expect(line).toHaveAttribute("role", "status");
  return line;
}
/** The region the on-demand form whose ids start with `base` opens into (hidden while closed, never unmounted). */
export const formRegion = (page: Page, base: string) => page.locator(`[id="${base}-form"]`);
/** What an on-demand form draws as one unit: its opener beside its success sentence and the form's region, so the floor measures the opener too. */
export const onDemandUnit = (page: Page, base: string) => page.locator(`[id="${base}-toggle"]`).locator("xpath=../..");
/** The success sentence beside the claim form's toggle after a confirmed record. */
export const recordClaimOutcome = (page: Page) => formOutcome(page, "record-claim");
/**
 * What the on-demand form named `name` draws as one unit in `scope` (its opener, its success sentence and its region), found from its opener: the
 * scope of the floor of a form whose ids carry a kind or a number (an S-10 update, mark or delivery statement).
 */
export const formUnit = (scope: Scope, name: string) => formOpener(scope, name).locator("xpath=../..");
/** The status line of a form that sent nothing because `count` of its fields need attention (the shared batch validation). */
export const notSubmitted = (count: number) => `Not submitted: ${count} ${count === 1 ? "field needs" : "fields need"} attention.`;
/** A form's status line after the server refused its submission with `sentence` (no field to name): the inputs stay. */
/**
 * The closed refusal code a server function answered with: the `code` of the error payload's `details` (a name, or `{ Name: { argument: value } }`),
 * never a sentence. The payload's `message` is only the code's name and is not read.
 */
export function refusalCode(text: string): unknown {
  // A server function nests the payload under `data.ServerError`; the auth
  // layer carries `details`; an attachment route answers the payload itself.
  type Payload = { schema_version?: number; code?: unknown };
  const answer = JSON.parse(text) as Payload & { details?: Payload; data?: { ServerError?: { details?: Payload } } };
  const payload = answer.data?.ServerError?.details ?? answer.details ?? answer;
  expect(payload.schema_version, text).toBe(1);
  return payload.code;
}
/** The two codes by which a missing and an out-of-scope target answer; the response of one is the response of the other. */
const unknownTargetCodes = ["NotFound", "TopicUnavailable"];
/** The answer refuses a target the caller may not know with the code that says no more than that. */
export function expectUnknownTarget(text: string): void {
  expect(unknownTargetCodes).toContain(refusalCode(text));
}
export const formRejected = (sentence: string) => `Not committed: ${sentence.replace(/\.$/, "")}. Your inputs are retained.`;
/** Each control (a field, or a group of choices) is marked invalid and described by its problem (beside any hint it also carries). */
export async function expectFieldProblems(problems: [Locator, string][]): Promise<void> {
  for (const [control, problem] of problems) {
    await expect(control).toHaveAttribute("aria-invalid", "true");
    await expect(control).toHaveAccessibleDescription(new RegExp(escape(problem)));
  }
}
/** Counts the POST requests `page` sends whose address contains `fragment`, from now on. */
export function countPosts(page: Page, fragment: string): () => number {
  let posts = 0;
  page.on("request", request => {
    if (request.method() === "POST" && request.url().includes(fragment)) posts++;
  });
  return () => posts;
}

/** The context header's versions `Purpose v{p} · Topic v{t}`: the meta line's span after the area's name. */
export const topicLine = (page: Page) => contextHeader(page).locator(":scope > p.context-header__meta > span.context-header__versions").filter({ hasText: /^Purpose v\d+ · Topic v\d+$/ });
/** The context header's one tool bar (12.25 S5), its last child. */
export const headerBar = (page: Page) => contextHeader(page).locator(":scope > div.context-header__bar:last-child");
/**
 * The header's controls are in its one tool bar, in order: the freshness line with `Read again`, the content views (where the area has them),
 * `Private questions` and the work mode; the header has none of them outside the bar.
 */
export async function expectHeaderBar(page: Page, views: boolean): Promise<void> {
  await expect(headerBar(page)).toBeVisible();
  const groups = await headerBar(page).evaluate(bar => Array.from(bar.children).map(child => child.id || child.getAttribute("data-component")));
  expect(groups).toEqual(["freshness", ...(views ? ["context-views"] : []), "private-facilitator-toggle", "work-mode"]);
  for (const name of ["Read again", "Private questions"]) {
    await expect(contextHeader(page).getByRole("button", { name, exact: true })).toHaveCount(1);
    await expect(headerBar(page).getByRole("button", { name, exact: true })).toHaveCount(1);
  }
}
/** The open S-11's opinion list, newest first; absent while the topic has no client opinion. */
export const clientOpinions = (page: Page) => clientRelay(page).locator("ol#client-opinions-list");
/** The team interpretations shown under client statement `statement` in the open S-11, in claim record order. */
export const interpretations = (page: Page, statement: number) => clientRelay(page).locator(`ul#client-statement-${statement}-interpretations > li`);
/** The S-02 `Record claim` or `Review claim` group that cites client statements; absent while there is nothing to cite. */
export const statementCitations = (scope: Locator) => scope.getByRole("group", { name: "Client statements this claim interprets (optional)", exact: true });
/** The exact accessible name of the S-02 checkbox that cites client statement `statement`. */
export function statementChoice(statement: number, kind: "answer" | "opinion", question: number | null, date: string, recorder: string): string {
  const what = kind === "answer" ? `client answer to question ${question}` : "client opinion";
  return `Client statement ${statement} — ${what} · said on ${date} · recorded by ${recorder}`;
}

/** The name of the S-11 opinion form (its opener is `Record an opinion`). */
export const opinionForm = "Record a client opinion";
/** The S-11 success sentence of opinion `s`, and the context it changed when it marked records. */
export const opinionResult = (s: number, t?: number) => `Client opinion recorded as statement ${s}.${t === undefined ? "" : ` It changed the existing context at Topic v${t}.`}`;

/** Opens the S-11 opinion form and fills it with `input`, without submitting. */
export async function fillClientOpinion(page: Page, input: ClientAnswerInput): Promise<Locator> {
  const opinion = await form(clientRelay(page), opinionForm);
  await opinion.getByRole("textbox", { name: "Client's words (verbatim)", exact: true }).fill(input.quote);
  await opinion.getByRole("textbox", { name: "Who said it (client side)", exact: true }).fill(input.speaker);
  await opinion.getByRole("combobox", { name: "Channel", exact: true }).selectOption(input.channel);
  await opinion.getByRole("textbox", { name: "Said on (UTC date)", exact: true }).fill(input.date);
  for (const mark of input.marks ?? []) await clientContextBox(opinion, mark).check();
  return opinion;
}

/** Records a client opinion through S-11: the form closes, says so and the focus lands on the new statement. */
export async function recordClientOpinion<P>(page: Page, input: ClientAnswerInput): Promise<ClientOpinionCommand<P>> {
  const opinion = await fillClientOpinion(page, input);
  return relaySubmit<P, ClientOpinionResult>(page, opinion, opinionForm, "record_client_opinion");
}

/** Waits for the open S-02's next settled workbench read whose value satisfies `accept`; start it before the action that causes the read. */
export async function workbenchRead<T>(page: Page, accept: (value: T) => boolean, timeout = 60_000): Promise<AppliedRead<T>> {
  return settledRead<T>(page, "read_topic_workbench_reflected", accept, timeout);
}

/** `commit`, also returning the workbench command the browser sent and its request (for exact-body checks and replays). */
export async function commitWorkbench<A>(page: Page, target: Locator, name: string): Promise<{ payload: WorkbenchPayload<A>; request: Request; result: { target_id: string } }> {
  const sent = page.waitForRequest(request => request.method() === "POST" && request.url().includes("submit_workbench"));
  const result = await commit(page, target, name);
  const request = await sent;
  return { payload: request.postDataJSON() as WorkbenchPayload<A>, request, result };
}

// Client statement corrections and later statements (6.5; crates/web/src/{client_relay,workbench,impact}.rs, crates/domain/src/client_relay.rs,
// crates/application/src/services/{client_relay,context_reason,impact,attention/items}.rs).
/** `context_topic_version` is present only when the correction advanced the existing context. */
export type ClientCorrectionResult = { statement: number; version: number; cursor: string; context_topic_version?: number };
/** `statement` is the new statement's number; `context_topic_version` is present only when recording it advanced the existing context. */
export type ClientSupersessionResult = { statement: number; supersedes: number; cursor: string; context_topic_version?: number };
export type ClientStatementCommand<P, R = ClientCorrectionResult> = { payload: { request: P }; request: Request; result: R };
/** A correction replaces the whole transcribed wording and gives its reason. */
export type ClientCorrectionInput = Omit<ClientAnswerInput, "marks"> & { reason: string };

export const notRecorder = "Only the member who recorded this client statement can correct it.";
/** The one answer to a correction or later statement of a number that is not this topic's statement (unknown, 0, another topic's). */
export const noSuchClientStatement = "There is no such client statement in this topic.";
export const alreadySuperseded = "This client statement was already superseded. Record what the client said later against the latest statement.";
export const reasonControl = "Remove control characters from the reason.";
/** The browser's own refusal of a correction that changes nothing; no request is sent. */
export const nothingToCorrect = "Nothing to correct: change the client's words, who said it, the channel or the date.";
/** The S-02 line of a claim whose cited client statement was corrected or superseded. */
export const statementChanged = "Not current: a client statement this claim interprets was corrected, or the client later superseded it. Review needed.";
/** The attention reason of that claim, shown to its author only. */
export const statementChangedReason = "A client statement your claim interprets was corrected or superseded.";
/** The S-07, S-08, attention and reconsideration cause sentence of a correction that advanced the context at Topic v`t`. */
export const correctionCause = (s: number, by: string, v: number, t: number) =>
  `Client statement ${s} corrected by ${by} to wording v${v} changed the existing context at Topic v${t}.`;
/** The same cause sentence of later statement `n` that superseded statement `s`. */
export const supersedeCause = (n: number, recorder: string, s: number, t: number) =>
  `Client statement ${n} recorded by ${recorder}, which supersedes client statement ${s}, changed the existing context at Topic v${t}.`;
const statementWhat = (q: number | null) => q === null ? "a client opinion" : `an answer to question ${q}`;
/** The S-09 cause line of a correction row (`q` null for an opinion). */
export const correctionRow = (s: number, q: number | null, v: number) => `Client statement ${s} (${statementWhat(q)}) was corrected to wording v${v}.`;
/** The S-09 cause line of a later statement's row (`q` null for an opinion). */
export const supersedeRow = (n: number, q: number | null, s: number) => `Client statement ${n} (${statementWhat(q)}) supersedes client statement ${s}.`;
const advanced = (t: number | undefined) => t === undefined ? "" : ` It advanced the existing context at Topic v${t}.`;
/** The S-11 result line of a correction. */
export const correctionResult = (s: number, v: number, t?: number) => `Statement ${s} corrected to wording v${v}.${advanced(t)}`;
/** The S-11 result line of a later statement `n` that supersedes statement `s`. */
export const laterResult = (n: number, s: number, t?: number) => `The client's later statement is recorded as statement ${n}; it supersedes statement ${s}.${advanced(t)}`;

/** The corrections of statement `s` in the open S-11, oldest first (inside its `Earlier wordings` disclosure: `earlierWordings` opens it). */
export const corrections = (page: Page, s: number) => clientRelay(page).locator(`ol#client-statement-${s}-corrections > li`);
/** The names of the S-11 correction and later-statement forms (their openers are `Correct a transcription error` and `Record a later statement`). */
export const correctForm = "Correct this record";
export const laterForm = "Record what the client said later";

/** Opens the correction form of statement `s` and replaces its wording with `input`, without submitting. */
export async function fillClientCorrection(page: Page, s: number, input: ClientCorrectionInput): Promise<Locator> {
  const correct = await form(clientStatement(page, s), correctForm);
  await correct.getByRole("textbox", { name: "Client's words (verbatim)", exact: true }).fill(input.quote);
  await correct.getByRole("textbox", { name: "Who said it (client side)", exact: true }).fill(input.speaker);
  await correct.getByRole("combobox", { name: "Channel", exact: true }).selectOption(input.channel);
  await correct.getByRole("textbox", { name: "Said on (UTC date)", exact: true }).fill(input.date);
  await correct.getByRole("textbox", { name: "Reason for the correction", exact: true }).fill(input.reason);
  return correct;
}

/** Corrects statement `s` through S-11: the form closes, says so and the focus lands on the corrected statement. */
export async function correctClientStatement<P>(page: Page, s: number, input: ClientCorrectionInput): Promise<ClientStatementCommand<P>> {
  const correct = await fillClientCorrection(page, s, input);
  return relaySubmit<P, ClientCorrectionResult>(page, correct, correctForm, "correct_client_statement");
}

/** Opens the later-statement form of statement `s` and fills it with `input`, without submitting. */
export async function fillLaterStatement(page: Page, s: number, input: ClientAnswerInput): Promise<Locator> {
  const later = await form(clientStatement(page, s), laterForm);
  await later.getByRole("textbox", { name: "Client's words (verbatim)", exact: true }).fill(input.quote);
  await later.getByRole("textbox", { name: "Who said it (client side)", exact: true }).fill(input.speaker);
  await later.getByRole("combobox", { name: "Channel", exact: true }).selectOption(input.channel);
  await later.getByRole("textbox", { name: "Said on (UTC date)", exact: true }).fill(input.date);
  for (const mark of input.marks ?? []) await clientContextBox(later, mark).check();
  return later;
}

/**
 * Records what the client said later than statement `s` through S-11: the form closes, its opener goes (the statement is superseded), it says
 * so and the focus lands on the new statement.
 */
export async function recordLaterStatement<P>(page: Page, s: number, input: ClientAnswerInput): Promise<ClientStatementCommand<P, ClientSupersessionResult>> {
  const later = await fillLaterStatement(page, s, input);
  return relaySubmit<P, ClientSupersessionResult>(page, later, laterForm, "supersede_client_statement");
}

// Question relays and recorded no responses (6.6; crates/web/src/client_relay.rs, crates/domain/src/client_relay.rs,
// crates/application/src/services/client_relay.rs).
export type ClientRelayInput = { channel: ClientAnswerInput["channel"]; date: string };
export type ClientNoResponseInput = { reason: string; date: string };
export type ClientQuestionRelayedResult = { question: number; relay: number; cursor: string };
export type ClientNoResponseResult = { question: number; no_response: number; cursor: string };
/** A command whose response was dropped after the server answered it, with the exact body the browser sent. */
export type LostResponse = { request: Request; body: string; ok: boolean; text: string; bytes: Buffer };

/** The line under every unanswered question, and the S-11 stage line of each unanswered status. */
export const clientUnconfirmed = "Unconfirmed by client";
export const stageKept = "Not relayed to the client yet.";
export const stageRelayed = "Relayed to the client; no client answer recorded yet.";
export const stageNoResponse = "No response recorded for the latest relay. A recorded no response is not an answer, an agreement or an acceptance.";
/** The kind lines of a relay record and a no-response record. */
export const relayedKind = "Relayed to the client (recorded by the team)";
export const noResponseKind = "No response recorded (not an answer, agreement or acceptance)";
/** The server's refusals of a no response. */
export const notRelayed = "Record that this question was relayed to the client before recording no response.";
export const alreadyAnswered = "A client answer to this question is already recorded; record no response only for an unanswered question.";
export const noSuchRelay = "There is no such relay of this question.";
export const noResponseTwice = "No response is already recorded for the latest relay of this question. Record a new relay first.";
export const checkedBeforeRelay = "The date you checked for a response cannot be earlier than the date of the latest relay.";
/** The reason beside an opener of a record (a question, a statement, the result relays) while another of its forms waits for confirmation. */
export const confirmEarlierFirst = "Confirm the earlier request on this record first.";
/** The form names of the relay and no-response forms of question `n` (their openers are `Record a relay` and `Record no response`). */
export const clientRelayForm = (n: number) => `Record that question ${n} was relayed to the client`;
export const clientNoResponseForm = (n: number) => `Record that the client did not respond to question ${n}`;
/** The S-11 result lines of relay `r` and of a no response after relay `r` of question `n`. */
export const relayResult = (n: number, r: number) => `Relay ${r} recorded for question ${n}.`;
export const noResponseResult = (n: number, r: number) => `No response recorded for question ${n} after relay ${r}. It is not an answer, an agreement or an acceptance.`;

/** Routes the next `endpoint` request through to the server, then drops its response; the getter requires that the server succeeded. */
export async function loseNextResponse(page: Page, endpoint: string): Promise<() => LostResponse> {
  let lost: LostResponse | undefined;
  await page.route(`**/*${endpoint}*`, async route => {
    const response = await route.fetch();
    const bytes = await response.body();
    lost = { request: route.request(), body: route.request().postData() ?? "", ok: response.ok(), text: bytes.toString("utf8"), bytes };
    await route.abort("failed");
  }, { times: 1 });
  return () => {
    expect(lost).toBeDefined();
    expect(lost!.ok, lost!.text).toBe(true);
    return lost!;
  };
}

/**
 * Aborts the next `endpoint` request before it reaches the server (the pair of `loseNextResponse`: nothing is recorded); the getter returns the
 * exact body the browser sent and requires that the request was made.
 */
export async function failNextRequest(page: Page, endpoint: string): Promise<() => string> {
  let body: string | undefined;
  await page.route(`**/*${endpoint}*`, async route => {
    body = route.request().postData() ?? "";
    await route.abort("failed");
  }, { times: 1 });
  return () => {
    expect(body).toBeDefined();
    return body!;
  };
}

/**
 * Aborts every `endpoint` request before it reaches the server until the returned `restore` is called: a read that failed stays failed though a
 * live update or a reconnect starts it again; `aborted` counts the aborted requests.
 */
export async function failRequestsUntil(page: Page, endpoint: string): Promise<{ restore: () => Promise<void>; aborted: () => number }> {
  const pattern = `**/*${endpoint}*`;
  let aborted = 0;
  const handler = async (route: Route) => {
    aborted++;
    await route.abort("failed");
  };
  await page.route(pattern, handler);
  return { restore: () => page.unroute(pattern, handler), aborted: () => aborted };
}

/** The accessible name of the client answer form of question `n` on S-11. */
export const clientAnswerFormName = (n: number) => `Record the client's answer to question ${n}`;
/** The accessible name of the claim box of `claim` in `state` on S-11. */
export const claimBox = (claim: string, state: string) => `Claim: “${claim}” (${state})`;
/** The relayed client review block of the S-02 official view. */
export const officialReview = (page: Page) => officialContent(page).locator("#official-client-review");

/** Opens the decision area of `topic` with its decision read applied, as the decision fixture leaves it. */
export async function openWorkbench(page: Page, topic: string) {
  await openDecision(page, topic);
}

/** Opens the S-08 preview of `page`, officializes it and returns the topic version of the request the browser sent. */
export async function officializeFrom(page: Page, expected: number): Promise<number> {
  await openPreview(page);
  const { response, payload } = await officialize(page);
  expect(response.ok(), await response.text()).toBe(true);
  expect((await response.json()).official_version).toBe(expected);
  return payload.request.topic_version;
}

/** Opens the relay form of question `n` and fills it with `input`, without submitting. */
export async function fillClientRelay(page: Page, n: number, input: ClientRelayInput): Promise<Locator> {
  const relay = await form(clientQuestion(page, n), clientRelayForm(n));
  await relay.getByRole("combobox", { name: "Channel", exact: true }).selectOption(input.channel);
  await relay.getByRole("textbox", { name: "Relayed on (UTC date)", exact: true }).fill(input.date);
  return relay;
}

/** Records that question `n` was relayed to the client through S-11: the form closes, says so and the focus lands on the new relay record. */
export async function recordClientRelay<P>(page: Page, n: number, input: ClientRelayInput): Promise<ClientRelayCommand<P, ClientQuestionRelayedResult>> {
  const relay = await fillClientRelay(page, n, input);
  return relaySubmit<P, ClientQuestionRelayedResult>(page, relay, clientRelayForm(n), "record_client_question_relayed");
}

/** Opens the no-response form of question `n` and fills it with `input`, without submitting. */
export async function fillClientNoResponse(page: Page, n: number, input: ClientNoResponseInput): Promise<Locator> {
  const record = await form(clientQuestion(page, n), clientNoResponseForm(n));
  await record.getByRole("textbox", { name: "Reason for recording no response", exact: true }).fill(input.reason);
  await record.getByRole("textbox", { name: "Checked on (UTC date)", exact: true }).fill(input.date);
  return record;
}

/**
 * Records that the client did not respond to the latest relay of question `n` through S-11: the form closes, its opener goes (the question is no
 * longer at its relayed stage), it says so and the focus lands on the new no-response record.
 */
export async function recordClientNoResponse<P extends { relay: number }>(page: Page, n: number, input: ClientNoResponseInput): Promise<ClientRelayCommand<P, ClientNoResponseResult>> {
  const record = await fillClientNoResponse(page, n, input);
  return relaySubmit<P, ClientNoResponseResult>(page, record, clientNoResponseForm(n), "record_client_no_response");
}

// Result review relays (6.7; crates/web/src/{client_relay,official}.rs, crates/domain/src/client_relay.rs,
// crates/application/src/services/{client_relay,official}.rs).
export type ResultRelayInput = { channel: ClientAnswerInput["channel"]; date: string };
export type ResultRelayResult = { result_relay: number; official_version: number; cursor: string };

/** The fixed sentence of the preview, its form description and every client review line. */
export const resultBoundary = "Internal agreement and client acceptance are separate.";
export const resultExcluded =
  "Only the official wording, conditions, uncertainty and version are relayed. Positions, reasons, member handles, private content and execution state are not part of the relay.";
/** The preview's standing lines of a current official version and of one under reconsideration `r` since Topic v`s`. */
export const standingCurrent = "This is the current official content.";
export const standingReconsidered = (n: number, r: number, s: number) =>
  `Under reconsideration: official version ${n} is being reconsidered (reconsideration ${r}, since Topic v${s}). Tell the client that this result is under reconsideration.`;
/** The S-11 `#client-result-review-status` and S-02 `#official-client-review` lines (one function); `date` is `YYYY-MM-DD`. */
const reviewEnd = ` — no client response recorded. ${resultBoundary}`;
export const reviewNotRelayed = (m: number) => `Client review: official version ${m} has not been relayed to the client${reviewEnd}`;
export const reviewNotRelayedSince = (m: number, kVersion: number, date: string, k: number) =>
  `Client review: official version ${m} has not been relayed to the client; the last relay was of official version ${kVersion} on ${date} UTC (relay ${k})${reviewEnd}`;
export const reviewRelayed = (m: number, date: string, k: number) => `Client review: official version ${m} relayed to the client on ${date} UTC (relay ${k})${reviewEnd}`;
export const reviewRelayedAs = (m: number, date: string, k: number, r: number) =>
  `Client review: official version ${m} relayed to the client on ${date} UTC (relay ${k}) as under reconsideration ${r}${reviewEnd}`;
export const reviewBeforeReconsideration = (m: number, date: string, k: number, r: number) =>
  `Client review: official version ${m} was relayed to the client on ${date} UTC (relay ${k}), before reconsideration ${r} opened${reviewEnd}`;
/** The currency line of a relay of official version `n`. */
export const currencyCurrent = (n: number) => `Official version ${n} is still the current official content.`;
export const currencyReconsidered = (n: number, s: number, r: number) =>
  `Official version ${n} has been under reconsideration since Topic v${s} (reconsideration ${r}); this relay was recorded before it opened.`;
export const currencyReplaced = (n: number, m: number) => `Relayed official version v${n}; current is v${m}.`;
/** The S-11 line of a topic without official content, and the server's refusal of its relay. */
export const noOfficialToRelay = "There is no official content to relay yet. A result can be relayed to the client only after the decision is officialized.";
export const relayedBeforeOfficialization = "The date the result was relayed cannot be earlier than the day this official version was officialized.";
/** The server's refusal of a relay whose preview is stale (the shared Conflict sentence). */
export const resultRelayConflict = conflict;
/** The server's refusal of a relay without a previewed official version or reconsideration number. */
export const previewFirst = "Preview the current official version before recording a relay.";

/** The S-11 result review section. */
export const resultReview = (page: Page) => clientRelay(page).locator("section#client-result-review");
/** Result relay `k` in the open S-11's result relay list (newest first). */
export const resultRelay = (page: Page, k: number) => resultReview(page).locator(`ol#client-result-relays > li#client-result-relay-${k}`);
/** The name of the result relay form, drawn under the preview its opener (`Preview the result relay`) opens. */
export const resultRelayFormName = "Record that this result was relayed to the client";
/** The open result relay preview region; not shown while it is closed. */
export const resultPreview = (page: Page) => resultReview(page).getByRole("region", { name: "Result relay preview", exact: true });
/** The preview's form, by its exact accessible name. */
export const resultRelayForm = (page: Page) => resultReview(page).getByRole("form", { name: resultRelayFormName, exact: true });

/**
 * Opens the result relay preview of the open S-11 from its opener (`Preview the result relay`): the opener is expanded, the focus is on the
 * preview region and the preview shows the fixed sentence; returns the preview region.
 */
export async function openResultPreview(page: Page): Promise<Locator> {
  await form(resultReview(page), resultRelayFormName);
  const region = resultPreview(page);
  await expect(region).toBeFocused();
  await expect(region.locator("#client-result-preview-boundary")).toHaveText(resultBoundary);
  return region;
}

/** Fills the open preview's form with `input`, without submitting. */
export async function fillResultRelay(page: Page, input: ResultRelayInput): Promise<Locator> {
  const relay = resultRelayForm(page);
  await relay.getByRole("combobox", { name: "Channel", exact: true }).selectOption(input.channel);
  await relay.getByRole("textbox", { name: "Relayed on (UTC date)", exact: true }).fill(input.date);
  return relay;
}

/** Records the open preview's result relay through S-11: the preview closes, it says so and the focus lands on the new result relay. */
export async function recordResultRelay<P>(page: Page, input: ResultRelayInput): Promise<ClientRelayCommand<P, ResultRelayResult>> {
  const relay = await fillResultRelay(page, input);
  const command = await relaySubmit<P, ResultRelayResult>(page, relay, resultRelayFormName, "record_result_review_relay");
  await expect(resultPreview(page)).toHaveCount(0);
  return command;
}
// Client review responses and acceptance (6.8; crates/web/src/{client_relay,official,impact}.rs,
// crates/domain/src/client_relay.rs, crates/application/src/services/client_relay.rs).
export type ClientReviewOutcome = "accepted" | "conditionally_accepted" | "not_accepted" | "change_requested";
export type ClientReviewInput = {
  outcome: ClientReviewOutcome;
  conditions?: string;
  quote: string;
  speaker: string;
  channel: ClientAnswerInput["channel"];
  date: string;
  evidence?: { material: string; version: number };
  replaces?: { review: number; kind: "later_response" | "correction"; reason?: string };
  marks?: string[];
};
export type ClientReviewResult = { review: number; result_relay: number; official_version: number; context_topic_version?: number; cursor: string };

/** Response `n` in the open S-11, and the client review status line. */
export const clientReview = (page: Page, n: number) => clientRelay(page).locator(`li#client-review-${n}`);
export const reviewStatus = (page: Page) => clientRelay(page).locator("#client-result-review-status");
/** The response form name of result relay `k`. */
export const clientReviewForm = (k: number) => `Record the client's response to relay ${k}`;

/** The fixed outcome label of a response about official version `n` (S-11 and S-09). */
export const outcomeLabel = (outcome: ClientReviewOutcome, n: number) =>
  ({
    accepted: `Client accepted official version ${n}`,
    conditionally_accepted: `Client accepted official version ${n} with conditions`,
    not_accepted: `Client did not accept official version ${n}`,
    change_requested: `Client requested changes to official version ${n}`,
  })[outcome];
/** The client review line of current official version `m` with response `n` to relay `k`; `date` is `YYYY-MM-DD`. */
export const reviewLine = (outcome: ClientReviewOutcome, m: number, n: number, k: number, date: string, reconsidered?: { r: number; s: number }) => {
  const at = `(response ${n} to relay ${k}, said on ${date} UTC).`;
  const said = {
    accepted: `the client accepted official version ${m} ${at}`,
    conditionally_accepted: `the client accepted official version ${m} with conditions ${at} The conditions are in the client relay.`,
    not_accepted: `the client did not accept official version ${m} ${at}`,
    change_requested: `the client requested changes to official version ${m} ${at}`,
  }[outcome];
  const since = reconsidered ? ` Official version ${m} has been under reconsideration since Topic v${reconsidered.s} (reconsideration ${reconsidered.r}).` : "";
  return `Client review: ${said}${since} ${resultBoundary}`;
};
/** The past-version sentence appended to the entry 7 line of current official version `m`. */
export const pastReview = (outcome: ClientReviewOutcome, v: number, n: number, date: string, m: number) =>
  `${({
    accepted: `Client accepted past official version ${v}`,
    conditionally_accepted: `Client accepted past official version ${v} with conditions`,
    not_accepted: `Client did not accept past official version ${v}`,
    change_requested: `Client requested changes to past official version ${v}`,
  })[outcome]} (response ${n}, said on ${date} UTC) — the current official version ${m} has not been reviewed by the client.`;
/** The binding line of a response about official version `n`. */
export const reviewBinding = (currency: "current" | "reconsidered_since" | "replaced", n: number, m?: number, r?: number, s?: number) =>
  currency === "current"
    ? `About official version ${n}, still the current official content.`
    : currency === "reconsidered_since"
      ? `About official version ${n}, under reconsideration since Topic v${s} (reconsideration ${r}).`
      : `Past official version v${n}; current is v${m}. This response does not review the current official version.`;
export const reviewBoundary = (n: number) => `The client's acceptance is recorded only for official version ${n}. It does not change the team's agreement or the official content.`;
/** The cause sentence of a marked response (S-07, S-08, 5.8). */
export const reviewCause = (n: number, recorder: string, t: number) => `Client review response ${n} recorded by ${recorder} changed the existing context at Topic v${t}.`;
/** The S-09 cause sentence of a marked response. */
export const impactReviewCause = (outcome: "not_accepted" | "change_requested", n: number, v: number, k: number) =>
  outcome === "not_accepted"
    ? `Client review response ${n} (the client did not accept official version ${v}, relay ${k}) changes the existing context.`
    : `Client review response ${n} (the client requested changes to official version ${v}, relay ${k}) changes the existing context.`;
/** The server's refusals of a response. */
export const noSuchEvidence = "Choose evidence from this topic's materials that every topic member can see.";
export const noSuchResultRelay = "There is no such result relay in this topic.";
export const noSuchReview = "There is no such client response to this relay.";
export const notTheRecorder = "Only the member who recorded a client response can correct it. If the client said something new, record it as the client's later response.";
export const marksNotAllowed = "Mark what the client's response changes only when the client did not accept or requested changes.";
export const conditionsRequired = "Enter the conditions the client stated.";
export const conditionsOnlyForConditional = "Conditions apply only to an acceptance with conditions.";
export const saidBeforeRelay = "The date the client responded cannot be earlier than the day the result was relayed.";
export const reviewDateFormat = "Enter the date the client responded as YYYY-MM-DD.";
/** The S-11 result line of response `n` to relay `k`. */
export const reviewResult = (k: number, n: number, t?: number) =>
  `Client response recorded for relay ${k} as response ${n}.${t === undefined ? "" : ` It changed the existing context at Topic v${t}.`}`;
/** The value of the response form's choice of evidence material `material` at version `version`: a pseudonym, never the material's id. */
export const evidenceChoice = (material: string, version: number) => `${recordAnchor("material", material)}-v${version}`;

/**
 * Opens the response form of result relay `k` and fills it with `input`, without submitting: the response first (it decides which of the
 * conditions, relation, correction reason and marks fields are shown), then each field `input` gives.
 */
export async function fillClientReview(page: Page, k: number, input: ClientReviewInput): Promise<Locator> {
  const review = await form(resultRelay(page, k), clientReviewForm(k));
  await review.getByRole("combobox", { name: "Client's response", exact: true }).selectOption(input.outcome);
  if (input.conditions !== undefined) await review.getByRole("textbox", { name: "Conditions the client stated", exact: true }).fill(input.conditions);
  await review.getByRole("textbox", { name: "Client's words (verbatim)", exact: true }).fill(input.quote);
  await review.getByRole("textbox", { name: "Who said it (client side)", exact: true }).fill(input.speaker);
  await review.getByRole("combobox", { name: "Channel", exact: true }).selectOption(input.channel);
  await review.getByRole("textbox", { name: "Said on (UTC date)", exact: true }).fill(input.date);
  if (input.evidence) await review.getByRole("combobox", { name: "Evidence material (optional)", exact: true }).selectOption(evidenceChoice(input.evidence.material, input.evidence.version));
  if (input.replaces) {
    await review.getByRole("combobox", { name: `How this response relates to response ${input.replaces.review}`, exact: true }).selectOption(input.replaces.kind);
    if (input.replaces.reason !== undefined) await review.getByRole("textbox", { name: "Why the record is corrected", exact: true }).fill(input.replaces.reason);
  }
  for (const mark of input.marks ?? []) await clientContextBox(review, mark).check();
  return review;
}

/** Records a client review response to result relay `k` through S-11: the form closes, says so and the focus lands on the new response. */
export async function recordClientReview<P>(page: Page, k: number, input: ClientReviewInput): Promise<ClientRelayCommand<P, ClientReviewResult>> {
  const review = await fillClientReview(page, k, input);
  return relaySubmit<P, ClientReviewResult>(page, review, clientReviewForm(k), "record_client_review");
}

// Artifacts (S-10: the topic frame's artifacts area, its artifact drafts screen at `/topics/{topic}/artifacts`; crates/web/src/{artifact_panel,artifact_forms}.rs).
/** The named artifact-panel component of the artifact drafts screen: its summary, the generation, the official content and the drafts. */
export const artifactPanel = (page: Page) => page.locator('div#artifact-panel[data-component="artifact-panel"]');
/** The artifact panel's summary, its first part: what needs the member's review, the artifact status and the external handoff lines. */
export const artifactSummary = (page: Page) => artifactPanel(page).locator("section#artifacts-summary");
/** The summary's lines of what needs review (each a link to its draft); absent when no draft needs review. */
export const artifactReviewLines = (page: Page) => artifactSummary(page).locator("ul#artifacts-review > li");
/** The summary's artifact status lines (the official content, then each kind's newest draft) and its external handoff lines. */
export const artifactStatusLines = (page: Page) => artifactSummary(page).locator("ul#artifacts-status > li");
export const artifactHandoffLines = (page: Page) => artifactSummary(page).locator("ul#artifacts-handoff > li");
/** Whether the summary is the first part of the artifacts read the artifact panel applied. */
export const summaryLeadsArtifactPanel = (page: Page) =>
  artifactSummary(page).evaluate(summary => summary.parentElement?.matches("[data-reflected-cursor]") === true
    && summary.parentElement.parentElement?.matches('[data-component="artifact-panel"]') === true && summary.parentElement.firstElementChild === summary);
/** The artifacts area's on-demand forms whose landing waits for the official view to be left (none should: the area has no content view). */
export const artifactsFocusDeferred = (page: Page) => areaRoot(page, "artifacts").locator("[data-focus-deferred]");
/** One listed PRD draft of S-10, by its number (the PRD keeps its earlier anchors). */
export const artifactDraft = (page: Page, number: number) => artifactPanel(page).locator(`ol#artifact-drafts > li#artifact-draft-${number}`);
/** The five draft kinds: the request text, the label every draft shows and the anchor slug (the PRD keeps `artifact-draft-{n}`). */
export const artifactKinds = {
  prd: { request: "prd", label: "PRD", slug: "" },
  ux: { request: "ux", label: "UX", slug: "ux-" },
  architecture: { request: "architecture", label: "Architecture", slug: "architecture-" },
  epic: { request: "epic", label: "Epic", slug: "epic-" },
  story: { request: "story", label: "Story", slug: "story-" },
} as const;
export type ArtifactKind = keyof typeof artifactKinds;
/** The DOM id of draft `number` of `kind`: a kind and a number name a draft, never the number alone. */
export const artifactDraftId = (kind: ArtifactKind, number: number) => `artifact-draft-${artifactKinds[kind].slug}${number}`;
/** One listed draft of S-10 of `kind`, by its number. */
export const artifactDraftOf = (page: Page, kind: ArtifactKind, number: number) => artifactPanel(page).locator(`ol#artifact-drafts > li#${artifactDraftId(kind, number)}`);
/** The status badges of draft `number` of `kind` on the open S-10, in order. */
export const artifactBadgesOf = (page: Page, kind: ArtifactKind, number: number) => artifactDraftOf(page, kind, number).locator(`ul#${artifactDraftId(kind, number)}-status > li`);
/** The summaries of a draft's two on-demand details: its generated text and its lineage. */
export const draftDetailNames = { text: "Draft text (generated, not the official wording)", sources: "Lineage" } as const;
/**
 * Opens the detail-disclosure of draft `number` of `kind` that holds its generated text (`text`) or its lineage (`sources`) — both closed by
 * default, their content mounted — and returns what it shows: the body `pre` or the lineage list.
 */
export async function draftDetail(page: Page, kind: ArtifactKind, number: number, part: keyof typeof draftDetailNames): Promise<Locator> {
  const id = artifactDraftId(kind, number);
  const details = artifactDraftOf(page, kind, number).locator(`details#${id}-${part}[data-component="detail-disclosure"]`);
  await expect(summaryOf(details).locator(".detail-disclosure__text")).toHaveText(draftDetailNames[part]);
  if (!(await isOpen(details))) await summaryOf(details).click();
  await expect(details).toHaveJSProperty("open", true);
  const shown = details.locator(part === "text" ? `pre#${id}-body` : `ul#${id}-lineage`);
  await expect(shown).toBeVisible();
  return shown;
}
/** The closed detail-disclosure of draft `number` of `kind` that holds its text or its lineage (its content mounted but not shown). */
export const draftDetailClosed = async (page: Page, kind: ArtifactKind, number: number, part: keyof typeof draftDetailNames) => {
  const id = artifactDraftId(kind, number);
  await expect(artifactDraftOf(page, kind, number).locator(`details#${id}-${part}[data-component="detail-disclosure"]`)).toHaveJSProperty("open", false);
  await expect(artifactDraftOf(page, kind, number).locator(part === "text" ? `pre#${id}-body` : `ul#${id}-lineage`)).toBeHidden();
};
/** The five template section headings of a generated draft, in order. */
export const draftSectionHeadings = ["Official decision", "Conditions and uncertainty", "Premises and evidence", "Open dissent and unresolved points", "Unconfirmed"];
export const dissentPart = "Open dissent and unresolved points";
/** A draft whose source the reader cannot open. */
export const unavailable = "Source unavailable; draft cannot be displayed.";

/** The fixed preamble and the five part texts of a generated body, cut where each `## ` heading starts a line (quoted user text never does). */
export function partsOf(body: string): { preamble: string; parts: string[] } {
  const starts = [...body.matchAll(/^## /gm)].map(match => match.index!);
  expect(starts).toHaveLength(draftSectionHeadings.length);
  return { preamble: body.slice(0, starts[0]), parts: starts.map((start, index) => body.slice(start, starts[index + 1] ?? body.length)) };
}

/**
 * The S-08 panel's text after every section settled, headed by the topic version of the read it shows (the panel carries that version as
 * `data-topic-version`, not in its text), to compare what the panel shows at two moments.
 */
export async function decisionPanelText(page: Page): Promise<string> {
  const text = await settledTopicText(page, decisionPanel(page));
  return `Topic v${await shownTopicVersion(decisionPanel(page))}\n${text}`;
}

/** The S-08 panel text of `topic` (`decisionPanelText`), after every section settled. */
export async function decisionText(page: Page, topic: string) {
  await openWorkbench(page, topic);
  await expect(decisionPanel(page)).not.toContainText("Loading decision");
  return decisionPanelText(page);
}

/** The accessible name of the S-10 generation form, and the names of the openers of the S-10 forms (`WORKBENCH_FORMS`, the delivery's `NUMBERED_FORMS`). */
export const artifactForm = "Generate an artifact draft";
export const generateOpen = WORKBENCH_FORMS[artifactForm].opener;
export const chooseOpen = WORKBENCH_FORMS["Choose the handoff"].opener;
export const deliveryOpen = NUMBERED_FORMS[1].form.opener;
/** The generation's reason while there is no official content: its opener is blocked with it and does not open. */
export const noOfficialReason = "Official content is required before generating an artifact draft.";

/**
 * Runs `navigate` (by default a visit to the topic's artifact drafts screen) and returns the artifacts read the screen applied, picked by its
 * `data-reflected-cursor`. `navigate` may instead follow the navigation or a link to the screen, but it must start an artifacts read: the frame
 * starts it on the first visit to either screen of the artifacts area and keeps it, so a later router move back applies no new read (use
 * `readAgainApplied` then).
 */
export async function openArtifacts<T>(page: Page, topic: string, navigate: () => Promise<unknown> = () => page.goto(routes.artifacts(topic))): Promise<AppliedRead<T>> {
  return openAppliedRead<T>(page, artifactPanel(page), "read_artifacts_reflected", topic, navigate);
}

/** Waits for the open S-10's next settled read whose value satisfies `accept`; start it before the action that causes the read. */
export async function artifactsRead<T>(page: Page, accept: (value: T) => boolean, timeout = 60_000): Promise<AppliedRead<T>> {
  return settledRead<T>(page, "read_artifacts_reflected", accept, timeout);
}

/** Reads the open artifact drafts screen again through the context header's `Read again` and returns the artifacts read it applied. */
export async function reloadArtifacts<T>(page: Page): Promise<T> {
  return readAgainReflected<T>(page, artifactPanel(page), "read_artifacts_reflected");
}

/** The request body the S-10 generation form sends. */
export type GenerateRequest = { command_id: string; topic_id: string; kind: string; topic_version: number; official_version: number; generated_version: number };
/** The answer to a generation, an update or a mark: the number of the draft generated, created or marked. */
export type ArtifactReceipt = { version: number; cursor: string };
/** A confirmed S-10 command: the server's response, the request the browser sent, its body and the parsed answer. */
export type ArtifactCommand<P> = { response: Response; request: Request; payload: { request: P }; result: ArtifactReceipt };

/** Opens the generation form (when closed) and chooses `kind` explicitly, without submitting. */
export async function fillGenerate(page: Page, kind: ArtifactKind): Promise<Locator> {
  const generating = await form(artifactPanel(page), artifactForm);
  await generating.getByRole("combobox", { name: "Draft kind", exact: true }).selectOption(artifactKinds[kind].request);
  return generating;
}

/** Chooses `kind` explicitly in the generation form and presses Generate, without waiting for the response. */
export async function submitGenerate(page: Page, kind: ArtifactKind) {
  await (await fillGenerate(page, kind)).getByRole("button", { name: "Generate draft", exact: true }).click();
}

/**
 * Submits the filled S-10 form `target` named `name` as `submitForm` does with `wait` (it closes, says so beside its opener and the focus lands
 * on the generated, updated or marked draft) and returns the server's response with the request the browser sent (an unknown outcome's same
 * submission is confirmed through it: its request is the kept one, byte for byte).
 */
export async function artifactSubmit<P>(page: Page, target: Locator, name: string, wait: SubmitWait): Promise<ArtifactCommand<P>> {
  const posted = page.waitForResponse(candidate => candidate.request().method() === "POST" && candidate.url().includes(wait.post));
  const result = await submitForm<ArtifactReceipt>(page, target, name, wait);
  const response = await posted;
  return { response, request: response.request(), payload: response.request().postDataJSON() as { request: P }, result };
}

/**
 * Generates a draft of `kind` through the generation form: it closes, says `{Kind} draft v{n} generated.` and the focus lands on the new draft
 * once the artifacts read that holds it is drawn. Returns the response, the request the browser sent and its body.
 */
export async function generateKind(page: Page, kind: ArtifactKind): Promise<ArtifactCommand<GenerateRequest>> {
  const generating = await fillGenerate(page, kind);
  return artifactSubmit<GenerateRequest>(page, generating, artifactForm, artifactCommit("generate_artifact"));
}

/** Generates a PRD draft as `generateKind` does. */
export const generatePrd = (page: Page) => generateKind(page, "prd");

// Artifact impact review (S-10 and S-09, entry 2; crates/web/src/{artifacts,impact}.rs, crates/application/src/services/artifact_generated/impact.rs).
/** The fixed key set of one recorded change that reaches a draft; every optional field is serialized as null. */
export const artifactImpactKeys = ["cause", "change_topic_version", "current_topic_version", "draft_version", "generated_topic_version", "kind", "official_version", "part", "reconsideration"];
export type ArtifactImpactRead = {
  kind: string; draft_version: number; official_version: number; generated_topic_version: number; current_topic_version: number;
  part: string | null; reconsideration: { number: number; status: "open" | "no_change_needed" | "reofficialized" } | null; cause: string; change_topic_version: number | null;
};
/** The listed impacts of draft `number` on the open S-10, one list item each. */
export const artifactImpacts = (page: Page, number: number) => artifactDraft(page, number).locator(`ul#artifact-draft-${number}-impacts > li`);
/** The S-09 generated-draft items of the change row keyed by `version`. */
export const generatedDrafts = (page: Page, version: number) => impactChange(page, version).locator(`ul#impact-change-v${version}-generated-drafts > li`);
/** The S-09 linked import items of the change row keyed by `version`. */
export const importedImpacts = (page: Page, version: number) => impactChange(page, version).locator(`ul#impact-change-v${version}-artifacts > li`);
/** The exact S-10 lines of one impact. */
export const impactLines = (impact: ArtifactImpactRead) => ({
  part: `Affected part: ${impact.part ?? "undetermined"}`,
  cause: `Cause: ${impact.cause}`,
  versions: `${impact.kind} draft v${impact.draft_version} · based on official v${impact.official_version} · generated at Topic v${impact.generated_topic_version} · current Topic v${impact.current_topic_version}`,
});
export const impactReviewHeading = "Artifact impact review";
export const noDraftImpacts = "No recorded impacts for this draft.";
/** The link of an impact of a draft to the impact area's change row that records it. */
export const openChange = "Open the recorded change";
/** The link of a generated draft part on an impact row or a concept correction's impact to the draft on the artifacts screen. */
export const openDraft = "Open the artifact draft";
export const generatedDraftsHeading = "Generated artifact drafts";
export const recordedImpact = "Recorded artifact impact";
export const affectedUndetermined = "Affected part: undetermined";
/** The S-09 line of an import's recorded impact: its own number and version, and no part. */
export const importedImpactText = (number: number, version: number) => `${recordedImpact} Linked artifact ${number}, version ${version}: marked affected by this change. The artifact itself is unchanged. ${affectedUndetermined}`;

// Artifact update and official mark (S-10, entry 3; crates/web/src/artifact_forms.rs, crates/application/src/services/artifact_generated/revise.rs).
/** The accessible names of the S-10 update and mark forms, and of their openers on each kind's newest draft. */
export const artifactUpdateForm = "Update affected parts";
export const artifactMarkForm = "Mark as official artifact";
export const artifactUpdateOpen = WORKBENCH_FORMS[artifactUpdateForm].opener;
export const artifactMarkOpen = WORKBENCH_FORMS[artifactMarkForm].opener;
/** The independent status badges of a draft. */
export const artifactStatus = {
  draft: "Artifact status: Draft", marked: "Artifact status: Official-marked artifact", superseded: "Artifact status: Superseded", reviewNeeded: "Review needed", undetermined: affectedUndetermined,
} as const;
/** The sentence beside every draft's status and above the mark form (it names no surface code: crates/web/src/i18n/en.rs `MarkBoundary`). */
export const markBoundary = "Official-marked artifact is a member's artifact label, not an official decision, agreement, or fact verification.";
/** Why the mark opener is blocked for a member who is not related. */
export const notRelated = "Only related members can mark an artifact version as official.";
/** The mark form's confirmation of the exact version on screen. */
export const markConfirm = (version: number, label = "PRD") => `I reviewed ${label} draft v${version} as shown and mark this exact version`;
/** The recorded mark of a draft. */
export const markFact = (handle: string, topicVersion: number) => `Marked as an official artifact by ${handle} at Topic v${topicVersion}.`;
/** The update form's line of the draft its request is pinned to (from the first touch on, whatever later reads show). */
export const reviewedRequest = (version: number, label = "PRD") => `Your request is for ${label} draft v${version} as you reviewed it.`;
/** The submit buttons of the update and mark forms: they name the pinned draft. */
export const updateButton = (version: number, label = "PRD") => `Update ${label} draft v${version}`;
export const markButton = (version: number, label = "PRD") => `Mark ${label} draft v${version} as an official artifact`;
/** The request bodies the S-10 update and mark forms send. */
export type UpdateRequest = { command_id: string; topic_id: string; kind: string; base_version: number; topic_version: number; official_version: number; generated_version: number };
export type MarkRequest = { command_id: string; topic_id: string; kind: string; version: number; topic_version: number; official_version: number; generated_version: number };
/** What decides a draft's status badges. */
export type ArtifactStatusRead = { status: "draft" | "official_marked"; superseded: boolean; standing: "current" | "review_needed" | "source_unavailable"; pending?: { undetermined: boolean }; impacts?: unknown[] };
/** The status badges of draft `number` on the open S-10, in order. */
export const artifactBadges = (page: Page, number: number) => artifactDraft(page, number).locator(`ul#artifact-draft-${number}-status > li`);
/** The badges a draft read shows, in order: its mark status, then superseded, review needed and an undetermined scope. */
export function artifactBadgeTexts(draft: ArtifactStatusRead): string[] {
  return [
    draft.status === "official_marked" ? artifactStatus.marked : artifactStatus.draft,
    ...(draft.superseded ? [artifactStatus.superseded] : []),
    ...(draft.standing === "review_needed" || draft.pending !== undefined || (draft.impacts?.length ?? 0) > 0 ? [artifactStatus.reviewNeeded] : []),
    ...(draft.pending?.undetermined ? [artifactStatus.undetermined] : []),
  ];
}

/** Opens the update form on newest draft `version` of `kind` (when closed); it has no field, only the draft and parts it is pinned to. */
export async function fillUpdate(page: Page, version: number, kind: ArtifactKind = "prd"): Promise<Locator> {
  return form(artifactDraftOf(page, kind, version), artifactUpdateForm);
}

/** Opens the update form on newest draft `version` of `kind` and presses its update, without waiting for the response. */
export async function submitUpdate(page: Page, version: number, kind: ArtifactKind = "prd") {
  await (await fillUpdate(page, version, kind)).getByRole("button", { name: updateButton(version, artifactKinds[kind].label), exact: true }).click();
}

/** Updates newest draft `version` of `kind` through S-10; returns the browser's request body and the server response, whatever it is. */
export async function updateDraft(page: Page, version: number, kind: ArtifactKind = "prd") {
  const [response] = await Promise.all([
    page.waitForResponse(candidate => candidate.request().method() === "POST" && candidate.url().includes("update_artifact")),
    submitUpdate(page, version, kind),
  ]);
  return { response, request: response.request(), payload: response.request().postDataJSON() as { request: UpdateRequest } };
}

/**
 * Updates newest draft `version` of `kind` and requires the confirmation: the form closes, its opener goes (the new draft asks nothing), it says
 * `{Kind} draft v{n} created by the update.` and the focus lands on the new draft once the artifacts read that holds it is drawn.
 */
export async function updatedDraft(page: Page, version: number, kind: ArtifactKind = "prd"): Promise<ArtifactCommand<UpdateRequest>> {
  const updating = await fillUpdate(page, version, kind);
  return artifactSubmit<UpdateRequest>(page, updating, artifactUpdateForm, artifactCommit("update_artifact", updateButton(version, artifactKinds[kind].label)));
}

/** Opens the mark form on newest draft `version` of `kind` (when closed) and confirms the review of exactly that version, without submitting. */
export async function fillMark(page: Page, version: number, kind: ArtifactKind = "prd"): Promise<Locator> {
  const marking = await form(artifactDraftOf(page, kind, version), artifactMarkForm);
  await marking.getByRole("checkbox", { name: markConfirm(version, artifactKinds[kind].label), exact: true }).check();
  return marking;
}

/** Confirms the review of newest draft `version` of `kind` in its mark form and presses its mark, without waiting for the response. */
export async function submitMark(page: Page, version: number, kind: ArtifactKind = "prd") {
  await (await fillMark(page, version, kind)).getByRole("button", { name: markButton(version, artifactKinds[kind].label), exact: true }).click();
}

/** Marks newest draft `version` of `kind` through S-10; returns the browser's request body and the server response, whatever it is. */
export async function markDraft(page: Page, version: number, kind: ArtifactKind = "prd") {
  const [response] = await Promise.all([
    page.waitForResponse(candidate => candidate.request().method() === "POST" && candidate.url().includes("mark_artifact")),
    submitMark(page, version, kind),
  ]);
  return { response, request: response.request(), payload: response.request().postDataJSON() as { request: MarkRequest } };
}

/**
 * Marks newest draft `version` of `kind` and requires the confirmation: the form closes, its opener goes (the draft is marked), it says
 * `{Kind} draft v{n} marked as an official artifact.` and the focus lands on the marked draft once the artifacts read that shows it is drawn.
 */
export async function markedDraft(page: Page, version: number, kind: ArtifactKind = "prd"): Promise<ArtifactCommand<MarkRequest>> {
  const marking = await fillMark(page, version, kind);
  return artifactSubmit<MarkRequest>(page, marking, artifactMarkForm, artifactCommit("mark_artifact", markButton(version, artifactKinds[kind].label)));
}

/**
 * A decision topic whose official version 1 links the conditional premise P (with its chain), officialized by the observer, with
 * every page showing it. `prepare` runs more CLI commands before anyone signs in, after the premise claims exist.
 */
export async function officializedWithPremise(
  browser: Browser, label: string, prepare: (directory: string, topic: string, unique: string, claims: PremiseClaims) => void = () => {},
  wording: { wording?: string; uncertainty?: string } = {},
): Promise<{ fixture: DecisionFixture; claims: PremiseClaims; agreed: AgreedWording }> {
  let claims: PremiseClaims | undefined;
  const fixture = await setupDecisionTopic(browser, label, (directory, topic, unique) => {
    claims = seedPremiseClaims(directory, topic, unique);
    prepare(directory, topic, unique, claims);
  });
  try {
    const agreed = await agreeOnWording(fixture, "Agree", { ...wording, premise: { state: "Conditional assumption", claim: claims!.text.p } });
    await officializeFrom(fixture.pages[1], 1);
    for (const page of fixture.pages) await expect(page.locator("#decision-official-status")).toContainText("Official version 1 records decision wording v1", { timeout: 30_000 });
    return { fixture, claims: claims!, agreed };
  } catch (error) {
    await fixture.close();
    throw error;
  }
}

// Concepts and meanings (S-06, the topic frame's concepts area; crates/web/src/{relation_list,concept_forms}.rs, crates/application/src/services/concept/).
/** The fixed S-06 sentences: the heading, the public-sharing warning shown before every save action and the empty state. */
export const conceptsHeading = "Concepts and relations";
export const conceptsDescription = "Different meanings remain separate; recording a meaning is not agreement or verification.";
export const conceptWarning = "This term, meaning and correction reason will be visible to all current topic members.";
export const noConcepts = "No concepts in this topic yet.";
/** The way from a correction impact to its recorded change on S-09. */
export const openRecordedChange = "Open the recorded change";
/** The server's one sentence for a source that is missing, withdrawn, not the viewer's to use, of another topic or not at the chosen version. */
export const sourceUnavailable = "The selected source is unavailable.";
/** The concepts area: its root carries the hydration marker and the cursor of the frame's concepts read it applied. */
export const conceptsPanel = (page: Page) => areaRoot(page, "concepts");
/** The relation-list's summary, its first part: the counts, the concepts with several meanings and the corrections that reached the decision or need a claim review. */
export const relationListSummary = (page: Page) => conceptsPanel(page).locator("section#concepts-summary");
/** Whether the summary is the first part of the relation-list. */
export const summaryLeadsRelationList = (page: Page) =>
  relationListSummary(page).evaluate(summary => summary.parentElement?.matches('[data-component="relation-list"]') === true && summary.parentElement.firstElementChild === summary);
/** The empty state the relation-list shows instead of the summary for a topic without concepts. */
export const conceptsEmpty = (page: Page) => conceptsPanel(page).locator('[data-component="empty-state"]');
/** The note that conditions and if premises are not verified facts, right after the summary. */
export const relationsNoteLine = (page: Page) => conceptsPanel(page).locator("p#relations-links-note");
/** The earlier versions of meaning `meaning` (a detail-disclosure, closed by default) inside `item`. */
export const meaningPrevious = (item: Locator, meaning: number) => item.locator(`details#meaning-${meaning}-previous`);
/** The S-06 record a confirmed form lands on (`concept-{n}`, `meaning-{m}`, `relation-{r}`, `link-{n}`). */
export const conceptLanding = (page: Page, id: string) => page.locator(`[id="${id}"]`);
/** The claim-record a link's target is drawn as when it is a claim (the S-06 read's facts of it, no identifier). */
export const linkedClaim = (item: Locator) => item.locator('div.claim-record[data-component="claim-record"]');
/** Concept `concept` of the open S-06 (concept numbers and meaning numbers are separate topic-wide handles). */
export const conceptItem = (page: Page, concept: number) => conceptsPanel(page).locator(`ol#concept-list > li#concept-${concept}`);
/** Meaning `meaning` of the open S-06, in whichever concept holds it. */
export const meaningItem = (page: Page, meaning: number) => conceptsPanel(page).locator(`li#meaning-${meaning}`);
/** The accessible label of a selectable material candidate and of a selectable statement candidate. */
export const conceptMaterialChoice = (title: string, version = 1) => `${title} · Source version ${version}`;
export const conceptStatementChoice = (statement: number, version = 1) => `Statement ${statement} · Source version ${version}`;

export type ConceptSourceRead = { kind: "material" | "statement"; handle: number; title: string | null; version: number; current_version: number };
/** What the correction that recorded a version reached (7.7); omitted for version 1. Claims are numbered as in this read's target candidates, each with its state and condition at the linked version; `not_applicable` once a relink or retraction ended the review need. */
export type CorrectionImpactRead = {
  decision: "reached" | "undetermined" | "not_reached";
  claims: { claim: number; linked_version: number; text: string; epistemic_state: string | null; condition: string | null; review: "review_needed" | "reviewed_since" | "not_applicable" }[];
  wordings: number[]; officials: number[]; statements: { statement: number; version: number }[]; dependent_meanings: { concept: number; meaning: number }[];
  generated_drafts?: ArtifactImpactRead[]; generated_drafts_unavailable?: boolean;
  reconsideration?: { reconsideration: number; opened_by_this_change: boolean }; change_anchor?: string;
};
export type MeaningVersionRead = { version: number; text: string; recorded_by: string; reason: string | null; sources: ConceptSourceRead[]; correction_impact?: CorrectionImpactRead };
export type MeaningRead = { meaning: number; current: MeaningVersionRead; previous: MeaningVersionRead[] };
export type ConceptRead = { concept: number; term: string; recorded_by: string; meanings: MeaningRead[] };
export type ConceptsRead = {
  schema_version: number; topic_version: number; read_at_micros: number; candidate_snapshot: number; concepts: ConceptRead[];
  material_candidates: { handle: number; title: string; version: number }[]; statement_candidates: { statement: number; version: number }[];
  relations: RelationRead[]; links: MeaningLinkRead[]; link_snapshot: number; target_snapshot: number; target_candidates: TargetCandidateRead[];
};
export type ConceptResult = { concept: number; meaning: number; version: number; cursor: string };
export type ConceptSourceChoice = { kind: "material" | "statement"; handle: number; version: number };
/** The keys every S-06 request carries; `P` adds the command's own. */
export type ConceptRequest<P = object> = { command_id: string; topic_id: string; candidate_snapshot: number; sources: ConceptSourceChoice[] } & P;
export type CreateConceptRequest = ConceptRequest<{ term: string; text: string }>;
export type AddMeaningRequest = ConceptRequest<{ concept: number; text: string }>;
export type CorrectMeaningRequest = ConceptRequest<{ concept: number; meaning: number; version: number; text: string; reason: string }>;
export type ConceptCommand<P> = { payload: { request: P }; request: Request; result: ConceptResult };

/**
 * Runs `navigate` (by default a visit to the topic's concepts area, whose first visit starts the frame's concepts read) and returns the concepts
 * read the area applied, picked by its root's `data-reflected-cursor`. `navigate` may instead follow the navigation's `Concepts` link.
 */
export async function openConcepts<T = ConceptsRead>(page: Page, topic: string, navigate: () => Promise<unknown> = () => page.goto(routes.concepts(topic))): Promise<AppliedRead<T>> {
  return openAppliedRead<T>(page, conceptsPanel(page), "read_concepts_reflected", topic, navigate, "root");
}

/** Waits for the open S-06's next settled read whose value satisfies `accept`; start it before the action that causes the read. */
export async function conceptsRead<T = ConceptsRead>(page: Page, accept: (value: T) => boolean, timeout = 60_000): Promise<AppliedRead<T>> {
  return settledRead<T>(page, "read_concepts_reflected", accept, timeout);
}

/** Reads the open concepts area again through the context header's `Read again` and returns the concepts read it applied. */
export async function reloadConcepts<T = ConceptsRead>(page: Page): Promise<T> {
  return readAgainReflected<T>(page, conceptsPanel(page), "read_concepts_reflected", "root");
}

/** The text of a read with its read time normalized, to compare what two viewers were shown. */
export const withoutConceptsReadTime = (read: ConceptsRead) => ({ ...read, read_at_micros: 0 });

/**
 * Opens the on-demand form `name` inside `scope` (its opener, when closed), fills its fields and checks the sources whose checkbox labels are
 * `input.sources`, without submitting. A correction starts from the current meaning: filling replaces it.
 */
export async function fillConcept(scope: Locator, name: "Create concept" | "Add meaning" | "Correct meaning", input: { term?: string; text: string; reason?: string; sources?: string[] }): Promise<Locator> {
  const target = await form(scope, name);
  if (input.term !== undefined) await target.getByRole("textbox", { name: "Term", exact: true }).fill(input.term);
  await target.getByRole("textbox", { name: "Meaning", exact: true }).fill(input.text);
  if (input.reason !== undefined) await target.getByRole("textbox", { name: "Correction reason", exact: true }).fill(input.reason);
  for (const source of input.sources ?? []) await target.getByRole("checkbox", { name: source, exact: true }).check();
  return target;
}

/**
 * Submits the filled S-06 form `target` named `name` as `submitForm` does with `conceptCommit(endpoint, outcome)` (it closes, says so beside its
 * opener and the focus lands on the new or changed record) and returns the request the browser sent with the server's receipt.
 */
export async function conceptSubmit<P, R>(page: Page, target: Locator, name: string, endpoint: string, outcome?: string): Promise<{ payload: { request: P }; request: Request; result: R }> {
  const posted = page.waitForResponse(candidate => candidate.request().method() === "POST" && candidate.url().includes(endpoint));
  const result = await submitForm<R>(page, target, name, conceptCommit(endpoint, outcome));
  const request = (await posted).request();
  return { payload: request.postDataJSON() as { request: P }, request, result };
}

/** Creates a concept and its first meaning through the area's `Create a concept` form; the focus lands on the new concept. */
export async function createConcept(page: Page, input: { term: string; text: string; sources?: string[] }): Promise<ConceptCommand<CreateConceptRequest>> {
  const target = await fillConcept(conceptsPanel(page), "Create concept", input);
  return conceptSubmit<CreateConceptRequest, ConceptResult>(page, target, "Create concept", "create_concept");
}

/** Adds a new independent meaning under concept `concept` through its `Add a meaning` form; the focus lands on the new meaning. */
export async function addMeaning(page: Page, concept: number, input: { text: string; sources?: string[] }): Promise<ConceptCommand<AddMeaningRequest>> {
  const target = await fillConcept(conceptItem(page, concept), "Add meaning", input);
  return conceptSubmit<AddMeaningRequest, ConceptResult>(page, target, "Add meaning", "add_meaning");
}

/**
 * Corrects meaning `meaning` through its `Correct this meaning` form, with the sources `input.sources` checked in addition to the ones the form starts
 * with; the success sentence is `result` (a correction whose recorded links reach the decision says so once the re-read shows its recorded change)
 * and the focus lands on the meaning.
 */
export async function correctMeaning(page: Page, meaning: number, input: { text: string; reason: string; sources?: string[] }, result = "Meaning corrected."): Promise<ConceptCommand<CorrectMeaningRequest>> {
  const target = await fillConcept(meaningItem(page, meaning), "Correct meaning", input);
  return conceptSubmit<CorrectMeaningRequest, ConceptResult>(page, target, "Correct meaning", "correct_meaning", result);
}
/** The success sentence of a correction whose recorded links reach the decision (`correctMeaning`'s `result`). */
export const reachedResult = "Meaning corrected. Linked decision context changed.";

/** Posts the raw text `body` to the server function `request` called, with that request's method and content type, and returns the status and response text. */
export async function replayText(page: Page, request: Request, body: string) {
  return page.evaluate(async input => {
    const response = await fetch(input.url, { method: input.method, headers: { "Content-Type": input.contentType }, body: input.body });
    return { ok: response.ok, status: response.status, text: await response.text() };
  }, { url: request.url(), method: request.method(), contentType: request.headers()["content-type"] ?? "application/json", body });
}

// Relations between meanings and links to claims, decision wording, the official record and client statements (S-06;
// crates/web/src/{relation_list,concept_forms}.rs, crates/application/src/services/concept/{relations,links,targets}.rs).
export const relationsHeading = "Relations and links";
export const relationsNote = "Conditions and if premises are not verified facts.";
export const noRelations = "No relations recorded yet.";
export const relationWarning = "This relation, condition and change reason will be visible to all current topic members.";
/** The public-sharing warning of the two retraction forms. */
export const retractWarning = "This change reason will be visible to all current topic members.";
export const selfRelation = "A meaning cannot be related to itself.";
export const duplicateRelation = "That relation is already recorded. Correct the existing relation instead.";
export const duplicateLink = "That link is already recorded. Correct the existing link instead.";
export const retractedRelation = "A retracted relation or link cannot be changed.";
/** The server's sentence for a link target that is missing, hidden or not at the chosen version (on the form's `Linked target`). */
export const targetGone = "The selected target is unavailable.";
export const relationsPanel = (page: Page) => conceptsPanel(page).locator("section#relations-links");
/** Relation `relation` (its public number) and link `link` (a number of one read only) of the open S-06. */
export const relationItem = (page: Page, relation: number) => relationsPanel(page).locator(`ol#relation-list > li#relation-${relation}`);
export const linkItem = (page: Page, link: number) => relationsPanel(page).locator(`ol#link-list > li#link-${link}`);
/** The select values of a meaning at a version, a relation type and a link target, as the forms' options carry them. */
export const endKey = (concept: number, meaning: number, version: number) => `${concept}-${meaning}-${version}`;
export const targetKey = (kind: LinkTargetKind, handle: number, version: number) => `${kind}-${handle}-${version}`;
/** The link target candidate of `kind` in `read` whose text is `text` (any text when omitted), and its select value. */
export function targetCandidate(read: ConceptsRead, kind: LinkTargetKind, text?: string): TargetCandidateRead & { key: string } {
  const found = read.target_candidates.find(entry => entry.kind === kind && (text === undefined || entry.text === text));
  expect(found, `${kind} candidate ${text ?? ""}`).toBeDefined();
  return { ...found!, key: targetKey(found!.kind, found!.handle, found!.version) };
}

export type RelationType = "depends_on" | "disputes" | "related_to";
export type LinkTargetKind = "claim" | "decision" | "official" | "statement";
export type MeaningEndRead = { concept: number; meaning: number; version: number };
export type RelationVersionRead = { version: number; from: MeaningEndRead; to: MeaningEndRead; relation_type: RelationType; condition: string | null; recorded_by: string; reason: string | null; sources: ConceptSourceRead[] };
export type RetractionRead = { version: number; recorded_by: string; reason: string };
export type RelationRead = { relation: number; recorded_by: string; current: RelationVersionRead; previous: RelationVersionRead[]; retracted: RetractionRead | null };
export type LinkedTargetRead = {
  kind: LinkTargetKind; handle: number; recorded_version: number; current_version: number; changed: boolean;
  text: string | null; epistemic_state: string | null; condition: string | null; uncertainty: string | null; standing: string | null;
};
export type LinkVersionRead = { version: number; meaning: MeaningEndRead; target: LinkedTargetRead; condition: string | null; recorded_by: string; reason: string | null; sources: ConceptSourceRead[] };
export type MeaningLinkRead = { link: number; recorded_by: string; current: LinkVersionRead; previous: LinkVersionRead[]; retracted: RetractionRead | null };
export type TargetCandidateRead = { kind: LinkTargetKind; handle: number; version: number; text: string | null; epistemic_state: string | null; condition: string | null; uncertainty: string | null; standing: string | null };
export type RelationResult = { relation: number; version: number; cursor: string };
export type LinkResult = { version: number; cursor: string };
export type RelationCommand<P, R> = { payload: { request: P }; request: Request; result: R };
export type TargetChoice = { kind: LinkTargetKind; handle: number; version: number };
export type RecordRelationRequest = { command_id: string; topic_id: string; from: MeaningEndRead; to: MeaningEndRead; relation_type: RelationType; condition: string; candidate_snapshot: number; sources: ConceptSourceChoice[] };
export type CorrectRelationRequest = RecordRelationRequest & { relation: number; version: number; reason: string };
export type RetractRelationRequest = { command_id: string; topic_id: string; relation: number; version: number; reason: string };
export type RecordLinkRequest = { command_id: string; topic_id: string; meaning: MeaningEndRead; target: TargetChoice; target_snapshot: number; condition: string; candidate_snapshot: number; sources: ConceptSourceChoice[] };
export type CorrectLinkRequest = RecordLinkRequest & { link: number; link_snapshot: number; version: number; reason: string };
export type RetractLinkRequest = { command_id: string; topic_id: string; link: number; link_snapshot: number; version: number; reason: string };

type RelationInput = { from?: string; relationType?: RelationType; to?: string; condition?: string; reason?: string; sources?: string[] };
type LinkInput = { meaning?: string; target?: string; condition?: string; reason?: string; sources?: string[] };

/**
 * Opens the on-demand form `name` inside `scope` (its opener, when closed) and fills what `input` names (select values, texts, the sources whose
 * checkbox labels are listed), without submitting. A correction starts from the current relation or link: filling a text replaces it.
 */
async function fillChange(scope: Locator, name: string, input: RelationInput & LinkInput): Promise<Locator> {
  const target = await form(scope, name);
  // A new link's draft is pinned to the read the page shows when it is first filled (the product's `ReadPins`): its link numbers name the
  // links that are not the new one, as its landing needs (`recordedLink`).
  const drafted = name === "Link meaning" ? await linkNumbers(scope.page()) : undefined;
  const select = async (label: string, value: string | undefined) => { if (value !== undefined) await target.getByRole("combobox", { name: label, exact: true }).selectOption(value); };
  await select("From meaning", input.from ?? input.meaning);
  await select("Relation type", input.relationType);
  await select("To meaning", input.to);
  await select("Linked target", input.target);
  if (input.condition !== undefined) await target.getByRole("textbox", { name: "Condition (optional)", exact: true }).fill(input.condition);
  if (input.reason !== undefined) await target.getByRole("textbox", { name: "Change reason", exact: true }).fill(input.reason);
  for (const source of input.sources ?? []) await target.getByRole("checkbox", { name: source, exact: true }).check();
  if (drafted) {
    // A read applied while filling would leave the pinned read unknown.
    expect(await linkNumbers(scope.page()), `${name}: the links changed while the form was filled`).toEqual(drafted);
    draftedLinks.set(target, drafted);
  }
  return target;
}

/** The numbers of the link rows the open S-06 shows, in order. */
async function linkNumbers(page: Page): Promise<number[]> {
  const ids = await relationsPanel(page).locator("ol#link-list > li").evaluateAll(items => items.map(item => item.id));
  return ids.map(id => {
    const number = /^link-(\d+)$/.exec(id)?.[1];
    if (number === undefined) throw new Error(`a link row without a link id: ${id}`);
    return Number(number);
  });
}

export const fillRelation = (scope: Locator, name: "Record relation" | "Correct relation", input: RelationInput) => fillChange(scope, name, input);
export const fillLink = (scope: Locator, name: "Link meaning" | "Correct link", input: LinkInput) => fillChange(scope, name, input);
export const fillRetraction = (scope: Locator, name: "Retract relation" | "Retract link", reason: string) => fillChange(scope, name, { reason });

/** Records a relation through `Record a relation`; the focus lands on the new relation. */
export async function recordRelation(page: Page, input: RelationInput): Promise<RelationCommand<RecordRelationRequest, RelationResult>> {
  const target = await fillRelation(relationsPanel(page), "Record relation", input);
  return conceptSubmit<RecordRelationRequest, RelationResult>(page, target, "Record relation", "record_relation");
}

/** Corrects relation `relation` through `Correct this relation`; the focus lands on the relation. */
export async function correctRelation(page: Page, relation: number, input: RelationInput): Promise<RelationCommand<CorrectRelationRequest, RelationResult>> {
  const target = await fillRelation(relationItem(page, relation), "Correct relation", input);
  return conceptSubmit<CorrectRelationRequest, RelationResult>(page, target, "Correct relation", "correct_relation");
}

/** Retracts relation `relation` through `Retract this relation`: both of its openers go and the focus lands on the relation. */
export async function retractRelation(page: Page, relation: number, reason: string): Promise<RelationCommand<RetractRelationRequest, RelationResult>> {
  const target = await fillRetraction(relationItem(page, relation), "Retract relation", reason);
  return conceptSubmit<RetractRelationRequest, RelationResult>(page, target, "Retract relation", "retract_relation");
}

/** Links a meaning through `Link a meaning`; the focus lands on the new link's row. */
export async function recordLink(page: Page, input: LinkInput): Promise<RelationCommand<RecordLinkRequest, LinkResult>> {
  const target = await fillLink(relationsPanel(page), "Link meaning", input);
  return conceptSubmit<RecordLinkRequest, LinkResult>(page, target, "Link meaning", "record_link");
}

/** Corrects link `link` through `Correct this link`; the focus lands on the link. */
export async function correctLink(page: Page, link: number, input: LinkInput): Promise<RelationCommand<CorrectLinkRequest, LinkResult>> {
  const target = await fillLink(linkItem(page, link), "Correct link", input);
  return conceptSubmit<CorrectLinkRequest, LinkResult>(page, target, "Correct link", "correct_link");
}

/** Retracts link `link` through `Retract this link`: both of its openers go and the focus lands on the link. */
export async function retractLink(page: Page, link: number, reason: string): Promise<RelationCommand<RetractLinkRequest, LinkResult>> {
  const target = await fillRetraction(linkItem(page, link), "Retract link", reason);
  return conceptSubmit<RetractLinkRequest, LinkResult>(page, target, "Retract link", "retract_link");
}

/** The one S-06 reflected read the open page last applied, as the page's own request would be replayed with other bodies. */
export const conceptsReadBody = (topic: string) => JSON.stringify({ topic_id: topic, minimum: null });

/** Three signed-out pages (`tracer_owner`, `tracer_observer`, `tracer_consultant`) and a temporary directory; `tag` is a short marker that is not UUID-shaped. */
export type MembersFixture = { directory: string; unique: string; tag: string; pages: Page[]; close: () => Promise<void> };

export async function openMembersFixture(browser: Browser, label: string): Promise<MembersFixture> {
  const directory = mkdtempSync(join(tmpdir(), `ideapot-${label}-`));
  const contexts = await Promise.all([0, 1, 2].map(() => browser.newContext()));
  try {
    const pages = await Promise.all(contexts.map(context => context.newPage()));
    const unique = randomUUID();
    return {
      directory, unique, tag: unique.slice(0, 8), pages,
      close: async () => { await Promise.all(contexts.map(context => context.close())); rmSync(directory, { recursive: true, force: true }); },
    };
  } catch (error) {
    await Promise.all(contexts.map(context => context.close()));
    rmSync(directory, { recursive: true, force: true });
    throw error;
  }
}

/**
 * Seeds a topic owned (and related) by `tracer_owner` with `tracer_observer` a member, and a second topic only `tracer_consultant`
 * belongs to, so the consultant has an account but is no member of the first. The topics are keyed by `label`; their titles start with
 * `title` (by default `label`) and the first topic's purpose is `purpose`.
 */
export function seedMembersTopic(fixture: MembersFixture, label: string, { title = label, purpose = "Record how meanings relate" }: { title?: string; purpose?: string } = {}): { topic: string; ownerId: string } {
  const { unique, directory } = fixture;
  const seeded = seedTopicAccounts(directory, `${label}-${unique}`, {
    owner: "tracer_owner", title: `${title} ${unique}`, purpose, members: ["tracer_observer"], related: [{ handle: "tracer_owner", reason: `Owns the glossary ${unique}` }],
  });
  seedTopic(directory, `${label}-outside-${unique}`, {
    owner: "tracer_owner", title: `${title} outside ${unique}`, purpose: "Give the consultant an account outside the topic", members: ["tracer_consultant"], related: [{ handle: "tracer_owner", reason: `Owns the outside topic ${unique}` }],
  });
  return { topic: seeded.topic, ownerId: seeded.accountId("tracer_owner") };
}

/** Signs `pages` in as the three tracer accounts, in order. */
export async function signInMembers(pages: Page[]) {
  const accounts = [["tracer_owner", process.env.TRACER_OWNER_PASSWORD], ["tracer_observer", process.env.TRACER_OBSERVER_PASSWORD], ["tracer_consultant", process.env.TRACER_CONSULTANT_PASSWORD]] as const;
  for (const [index, page] of pages.entries()) {
    const [handle, password] = accounts[index];
    if (!password) throw new Error(`Set the password for ${handle}`);
    await signIn(page, handle, password);
  }
}

// External handoff (S-10: the artifacts area's external handoff screen at `/topics/{topic}/handoff`; crates/web/src/{handoff_area,handoff_forms}.rs,
// crates/wire/src/delivery.rs).
export const handoffPanel = (page: Page) => page.locator('section[data-component="handoff"]');
/** The handoff screen's summary, its first part: the same export and delivery lines as the artifact panel's summary. */
export const handoffSummary = (page: Page) => handoffPanel(page).locator("section#handoff-summary");
/** The accessible name of the on-demand choice form (`Choose what to hand off` opens it). */
export const handoffForm = "Choose the handoff";
/** The artifact summary's link to this screen. */
export const prepareName = "Prepare an external handoff";
/** The preview's reason for leaving out a chosen item whose external sharing was not confirmed. */
export const notConfirmed = "Not included: external sharing was not confirmed for this item.";
/** The preview's result section (focused when it arrives while no field of the choice is being edited). */
export const handoffResult = (page: Page) => handoffPanel(page).locator("section#handoff-result");
/** The execution area after a shown preview, or while an export's outcome is unknown: its notice, `Export bundle` and its status line. */
export const exportArea = (page: Page) => handoffPanel(page).locator("section#handoff-export");
export const exportButton = (page: Page) => handoffPanel(page).locator("button#handoff-export-button");
export const exportStatus = (page: Page) => handoffPanel(page).locator("#handoff-export-status");
/** The answer of a confirmed export: its line, the bytes and their download and copy (focused when the export is confirmed). */
export const exportResult = (page: Page) => handoffPanel(page).locator("section#handoff-export-result");

/**
 * Runs `navigate` (by default a visit to the topic's handoff screen) and returns the candidate read the screen applied, picked by its
 * `data-reflected-cursor`. `navigate` may instead follow a link to the screen, but it must start a handoff read: the frame starts it on the first
 * visit to either screen of the artifacts area and keeps it, so a move from the artifact drafts applies no new read (use `readAgainApplied` then).
 */
export async function openHandoff<T>(page: Page, topic: string, navigate: () => Promise<unknown> = () => page.goto(routes.handoff(topic))): Promise<AppliedRead<T>> {
  return openAppliedRead<T>(page, handoffPanel(page), "read_handoff_candidates_reflected", topic, navigate);
}

/** Waits for the open handoff screen's next settled candidate read whose value satisfies `accept`; start it before the action that causes the read. */
export async function handoffRead<T>(page: Page, accept: (value: T) => boolean, timeout = 60_000): Promise<AppliedRead<T>> {
  return settledRead<T>(page, "read_handoff_candidates_reflected", accept, timeout);
}

/**
 * Starts before the command and waits for the application's ready handoff read under that command's notification cursor, then for that exact
 * minimum and reflected cursor to reach the rendered snapshot. A command-settlement refresh under an earlier minimum cannot satisfy this.
 */
export async function handoffNotificationRead<T>(page: Page, minimum: Promise<string>, accept: (value: T) => boolean): Promise<AppliedRead<T>> {
  const { body: dto } = await readyResponse<T>(page, async candidate => candidate.ok() && candidate.request().method() === "POST" && candidate.url().includes("read_handoff_candidates_reflected")
    && candidate.request().postDataJSON()?.minimum === await minimum, accept);
  const applied = handoffPanel(page).locator("[data-reflected-cursor]");
  await expect(applied).toHaveAttribute("data-notification-minimum", await minimum);
  await expect(applied).toHaveAttribute("data-reflected-cursor", dto.cursor);
  return { value: dto.value as T, text: JSON.stringify(dto), cursor: dto.cursor };
}

/** The notification minimum of the handoff snapshot actually on screen, not the live signal or command receipt. */
export async function handoffNotificationMinimum(page: Page): Promise<string | null> {
  return handoffPanel(page).locator("[data-reflected-cursor]").getAttribute("data-notification-minimum");
}

/** A resync, another topic, or any cursor other than this exact delivered notification cannot fence the read. */
export function isHandoffDeliveryMinimum(notification: ProbeNotification, topic: string, minimum: unknown): boolean {
  return notification.schema_version === 1 && notification.kind === "delivery" && notification.topic_id === topic
    && notification.cursor.length > 0 && notification.cursor === minimum;
}

/** Native frames the application's own listener received; this is not the independent probe. */
export async function applicationNotifications(page: Page): Promise<ProbeNotification[]> {
  return page.evaluate(() => window.applicationNotifications);
}

/**
 * Runs `command` (which must commit a share in `topic`), then waits until the page's own live listener has handled a frame of kind `share` for
 * `topic` that arrived after the command began (`captureSources` must be installed before the page loads). On Turso the commit's frame
 * reaches the page only when the server's reconcile poll next runs (the 250 ms interval is the polling period, not a delivery deadline; the
 * page was seen applying a commit 250-320 ms after the response) and wakes any open sharing preview, so a second preview opened before it
 * restarts its read as `Share` is pressed. The command's response, an applied preview or a frame of another kind or topic cannot satisfy this.
 * The browser must also have sent exactly one `share_selected_items` request while `command` ran.
 */
export async function appliedShareFrame<T>(page: Page, topic: string, command: () => Promise<T>): Promise<T> {
  const after = (await applicationNotifications(page)).length;
  const commits: Request[] = [];
  const record = (request: Request) => { if (request.method() === "POST" && request.url().includes("share_selected_items")) commits.push(request); };
  page.on("request", record);
  let result: T;
  try { result = await command(); } finally { page.off("request", record); }
  expect(commits, "Share sends exactly one commit request").toHaveLength(1);
  await expect.poll(
    async () => (await applicationNotifications(page)).slice(after).some(notification => notification.kind === "share" && notification.topic_id === topic),
    { message: `the application's live listener handled the \`share\` frame of topic ${topic} that the share's commit rang` },
  ).toBe(true);
  return result;
}

/** Hold only the read under the exact delivery cursor received by the application's own EventSource. */
export async function holdHandoffNotificationRead<T>(page: Page, topic: string, accept: (value: T) => boolean): Promise<{
  previousMinimum: string | null; arrived: () => Promise<string>; applied: Promise<AppliedRead<T>>; release: () => Promise<void>;
}> {
  // Subscribe before the command: a connection opened after it would receive only a covering resync, not its delivery frame.
  await expect.poll(async () => (await applicationNotifications(page)).some(notification => notification.schema_version === 1 && notification.kind === "resync"),
    { message: "the application's native notification connection is subscribed before export" }).toBe(true);
  const previousMinimum = await handoffNotificationMinimum(page);
  const after = (await applicationNotifications(page)).length;
  const observed = Promise.withResolvers<string>();
  const gate = Promise.withResolvers<void>();
  let minimum: string | null = null;
  const claimed = new WeakSet<Route>();
  const active = new Set<Promise<void>>();
  let releasing: Promise<void> | undefined;
  const pattern = "**/*read_handoff_candidates_reflected*";
  const handler = async (route: Route) => {
    if (claimed.has(route)) return;
    claimed.add(route);
    const done = Promise.withResolvers<void>();
    active.add(done.promise);
    try {
      const requested = route.request().postDataJSON()?.minimum;
      const delivery = (await applicationNotifications(page)).slice(after).find(notification => isHandoffDeliveryMinimum(notification, topic, requested));
      if (!delivery) {
        await route.continue();
        return;
      }
      const response = await route.fetch();
      const dto = await response.json();
      if (dto?.status === "ready" && accept(dto.value as T)) {
        if (minimum === null) {
          minimum = delivery.cursor;
          observed.resolve(delivery.cursor);
        }
        // Concurrent reads under the same delivery cursor must not bypass the held response.
        await gate.promise;
      }
      await route.fulfill({ response });
    } finally {
      active.delete(done.promise);
      done.resolve();
    }
  };
  await page.route(pattern, handler);
  return {
    previousMinimum,
    arrived: async () => {
      let delivery: ProbeNotification | undefined;
      await expect.poll(async () => {
        delivery = (await applicationNotifications(page)).slice(after).find(notification => notification.kind === "delivery" && notification.topic_id === topic);
        return delivery?.cursor;
      }, { message: "the application's own EventSource received the delivery notification" }).toEqual(expect.stringMatching(/\S+/));
      await expect.poll(() => minimum, { message: "the application's read uses that exact delivery notification cursor" }).toBe(delivery!.cursor);
      return delivery!.cursor;
    },
    applied: handoffNotificationRead(page, observed.promise, accept),
    release: () => releasing ??= (async () => {
      gate.resolve();
      while (active.size) await Promise.all(active);
      await page.unroute(pattern, handler);
    })(),
  };
}

/** Reads the open handoff screen again through the context header's `Read again` and returns the candidate read it applied. */
export async function reloadHandoff<T>(page: Page): Promise<T> {
  return readAgainReflected<T>(page, handoffPanel(page), "read_handoff_candidates_reflected");
}

/** Presses "Preview bundle" in the choice form (opened when closed) and returns the request body the browser sent and the server's answer, whatever it is. */
export async function handoffPreview<P>(page: Page): Promise<{ payload: { request: P }; request: Request; response: Response; text: string }> {
  const choose = await form(handoffPanel(page), handoffForm);
  const [response] = await Promise.all([
    page.waitForResponse(candidate => candidate.request().method() === "POST" && candidate.url().includes("preview_handoff")),
    choose.getByRole("button", { name: "Preview bundle", exact: true }).click(),
  ]);
  return { payload: response.request().postDataJSON() as { request: P }, request: response.request(), response, text: await response.text() };
}

/** The preview read currently on its way (editing the choice cancels its display). */
export const handoffPreviewPending = (page: Page) => handoffPanel(page).locator("#handoff-pending");

/** The number of preview answers the frame has not consumed, even after editing cancels their display. */
export async function expectHandoffPreviewReads(page: Page, count: number): Promise<void> {
  await expect(handoffPanel(page)).toHaveAttribute("data-preview-reads-pending", String(count));
}

/** Waits for the frame to consume every sent preview answer, not merely cancel its pending display. */
export async function settleHandoffPreview(page: Page, response: Response): Promise<void> {
  await response.finished();
  await expectHandoffPreviewReads(page, 0);
  await expect(handoffPreviewPending(page)).toHaveCount(0);
}

/** The handoff screen's export and delivery records (7.9), the same for every current member. */
export const handoffRecords = (page: Page) => handoffPanel(page).locator('section#handoff-records[data-component="handoff-records"]');
/** Export `n` of the handoff screen's records (a delivered one also shows its comparison with the topic now and its re-delivery chain, 7.10). */
export const handoffRecord = (page: Page, n: number) => handoffRecords(page).locator(`ol#handoff-records-list > li#handoff-record-${n}`);
/** The delivery statement form of export `n` (on its row, or at the end of the records when an unconfirmed one's row is outside the window). */
export const deliveryForm = (page: Page, n: number) => handoffRecords(page).getByRole("form", { name: `Record the delivery of export ${n}`, exact: true });

/** Presses "Export bundle" in the execution area and returns the request body the browser sent and the server's answer, whatever it is. */
export async function handoffExport<P>(page: Page): Promise<{ payload: { request: P }; request: Request; response: Response; text: string }> {
  const [response] = await Promise.all([
    page.waitForResponse(candidate => candidate.request().method() === "POST" && candidate.url().includes("export_handoff")),
    exportButton(page).click(),
  ]);
  return { payload: response.request().postDataJSON() as { request: P }, request: response.request(), response, text: await response.text() };
}

// Settings (S-12 inside the topic frame at `/topics/{topic}/sharing-settings`, the navigation's workspace group `Settings` while a topic is open;
// crates/web/src/{settings_area,settings_forms}.rs): two permission-panels, the sharing defaults and the person's own notifications, each with
// its on-demand forms beside it.
export type Delivery = "immediate" | "daily_summary";
export type Settings = { expert_requests: Delivery; changes_affecting_me: Delivery };
/** What each delivery is called: the notification panel's row value and the form's radio. */
export const deliveryChoice: Record<Delivery, string> = { immediate: "Immediately", daily_summary: "Once a day, as a one-line summary" };
const settingGroups = [["Expert requests", "expert_requests"], ["Changes that affect you", "changes_affecting_me"]] as const;
const settingKeys = ["changes_affecting_me", "expert_requests"];
/** The sharing defaults permission-panel: who can change them, the default and its source, the workspace and topic values and past content. */
export const sharingPanel = (page: Page) => page.locator('section#settings-sharing[data-component="permission-panel"]');
/** The person's notifications permission-panel (`Your notifications`): the two categories' delivery and the dissent line no one can turn off. */
export const notificationsRegion = (page: Page) => page.getByRole("region", { name: "Your notifications", exact: true });
/** The names of the S-12 forms: the notification settings and the two sharing defaults (a designated administrator's only). */
export const notificationForm = "Your notification settings";
export const sharingDefaultForm = (scope: "Workspace" | "Topic") => `${scope} sharing default`;
export const settingsForm = (page: Page) => notificationsRegion(page).getByRole("form", { name: notificationForm, exact: true });
const choice = (page: Page, legend: string, delivery: Delivery) =>
  settingsForm(page).getByRole("group", { name: legend, exact: true }).getByRole("radio", { name: deliveryChoice[delivery], exact: true });
/** The sharing panel's `Who can change them` values: for a designated administrator, and for every other member. */
export const canEditDefaults = "You can edit sharing defaults. Administrator designation is managed only through the CLI.";
export const onlyAdminsCanEdit = "Only designated sharing administrators can change defaults.";
/** The notification panel's fixed row: dissent and conditional premises are always shown at once. */
export const dissentRow = "Always shown immediately; this cannot be turned off.";

/**
 * Runs `navigate` (by default a visit to the topic's settings) and returns the person's settings read it started (its body read as it arrives),
 * once the screen is ready and its notification panel shows them.
 */
export async function openSettings(page: Page, topic: string, navigate: () => Promise<unknown> = () => page.goto(routes.sharingSettings(topic))): Promise<Settings> {
  let settings: Settings | undefined;
  const read = page.waitForResponse(async response => {
    if (!response.url().includes("read_notification_settings") || !response.ok()) return false;
    settings = await response.json().catch(() => undefined) as Settings | undefined;
    return settings !== undefined;
  });
  await navigate();
  await read;
  expect(Object.keys(settings!).sort()).toEqual(settingKeys);
  await readySettings(page);
  await expectSelection(page, settings!);
  return settings!;
}

/** The notification panel's rows show `settings`; while its form is open, its radios are chosen alike. */
export async function expectSelection(page: Page, settings: Settings) {
  for (const [legend, field] of settingGroups) await expect(permissionRow(notificationsRegion(page), legend)).toHaveText(deliveryChoice[settings[field]]);
  if ((await formOpener(notificationsRegion(page), notificationForm).getAttribute("aria-expanded")) !== "true") return;
  for (const [legend, field] of settingGroups) {
    for (const delivery of ["immediate", "daily_summary"] as const) {
      if (delivery === settings[field]) await expect(choice(page, legend, delivery)).toBeChecked();
      else await expect(choice(page, legend, delivery)).not.toBeChecked();
    }
  }
}

/**
 * Opens the notification form from `Change your notification settings`, chooses `wanted` and saves it: the exact request, the saved settings
 * as the answer, the form closes, says so and the focus lands on the notification panel, whose rows show `wanted`.
 */
export async function saveSettings(page: Page, wanted: Settings) {
  const settings = await form(notificationsRegion(page), notificationForm);
  for (const [legend, field] of settingGroups) await choice(page, legend, wanted[field]).check();
  const saved = await impactSubmit<Settings & { command_id: string }, Settings>(page, settings, notificationForm, settingsCommit("set_notification_settings"));
  expect(saved.payload).toEqual({ request: { command_id: commandId, ...wanted } });
  expect(Object.keys(saved.result).sort()).toEqual(settingKeys);
  expect(saved.result).toEqual(wanted);
  await expectSelection(page, wanted);
}

export async function useSettings(page: Page, topic: string, wanted: Settings) {
  const current = await openSettings(page, topic);
  if (current.expert_requests !== wanted.expert_requests || current.changes_affecting_me !== wanted.changes_affecting_me) await saveSettings(page, wanted);
}

// Handoff form and records helpers shared by the handoff specs.
export const selectBox = (page: Page, suffix: string) => handoffPanel(page).locator(`input#handoff-select-${suffix}`);
export const confirmBox = (page: Page, suffix: string) => handoffPanel(page).locator(`input#handoff-confirm-${suffix}`);
/** One block of export `n`'s record (the title, target, purpose, items, digest or the delivery status line). */
export const handoffRecordPart = (page: Page, n: number, name: "title" | "target" | "purpose" | "items" | "sha256" | "status") => handoffRecord(page, n).locator(`#handoff-record-${n}-${name}`);
export const prepareButton = (page: Page, n: number) => handoffRecord(page, n).getByRole("button", { name: "Prepare a re-delivery", exact: true });

export type Choice = { target?: string; purpose?: string; select?: string[]; unselect?: string[]; confirm?: string[]; unconfirm?: string[] };

/** Opens the choice form (when closed) and changes what `choice` names, without previewing. */
export async function choose(page: Page, choice: Choice) {
  const handoff = await form(handoffPanel(page), handoffForm);
  if (choice.target !== undefined) await handoff.getByRole("textbox", { name: "External target", exact: true }).fill(choice.target);
  if (choice.purpose !== undefined) await handoff.getByRole("textbox", { name: "Purpose", exact: true }).fill(choice.purpose);
  for (const suffix of choice.unselect ?? []) await selectBox(page, suffix).uncheck();
  for (const suffix of choice.select ?? []) await selectBox(page, suffix).check();
  for (const suffix of choice.unconfirm ?? []) await confirmBox(page, suffix).uncheck();
  for (const suffix of choice.confirm ?? []) await confirmBox(page, suffix).check();
}

/** Opens the delivery statement form of export `n` from its row (when closed) and fills its date and acknowledgement, without submitting. */
export async function fillDelivery(page: Page, n: number, date: string, acknowledged = true): Promise<Locator> {
  const statement = await form(handoffRecord(page, n), `Record the delivery of export ${n}`);
  await statement.getByLabel("Delivered on", { exact: true }).fill(date);
  await statement.getByRole("checkbox").setChecked(acknowledged);
  return statement;
}

/**
 * States the delivery of export `n` on `date`: the form closes, its opener goes, it says `Delivery of export {n} recorded.` and the focus lands
 * on the row once the handoff read that shows the delivery is drawn.
 */
export async function stateDelivery(page: Page, n: number, date: string): Promise<void> {
  await submitForm(page, await fillDelivery(page, n, date), `Record the delivery of export ${n}`, deliveryCommit);
}

/**
 * A successful preview whose shown bytes are exactly the answer's JSON and whose SHA-256 this helper computes over those bytes, its result
 * focused (nothing in the choice was being edited); returns the parsed answer and the request the browser sent.
 */
export async function previewedHandoff<V extends { bundle_json: string | null; bundle_sha256: string | null }, R = object>(page: Page): Promise<{ value: V; request: R }> {
  const sent = await handoffPreview<R>(page);
  expect(sent.response.ok(), sent.text).toBe(true);
  const value = JSON.parse(sent.text) as V;
  await expect(handoffResult(page)).toBeVisible();
  await expect(handoffResult(page)).toBeFocused();
  if (value.bundle_json !== null) {
    expect(await handoffPanel(page).locator("pre#handoff-bundle-json").textContent()).toBe(value.bundle_json);
    expect(value.bundle_sha256).toBe(createHash("sha256").update(value.bundle_json).digest("hex"));
  }
  return { value, request: sent.payload.request };
}

/** A successful export: the answer's receipt, after the browser sent the request, with the export's result focused. */
export async function exportedHandoff<P = object>(page: Page): Promise<{ receipt: { export: number; bundle_sha256: string; bundle_json: string | null }; request: P }> {
  const sent = await handoffExport<P>(page);
  expect(sent.response.ok(), sent.text).toBe(true);
  await expect(exportResult(page)).toBeFocused();
  return { receipt: JSON.parse(sent.text) as { export: number; bundle_sha256: string; bundle_json: string | null }, request: sent.payload.request };
}

/** The notifications of `kind` and `topic` the page's independent stream (`probe`) recorded. */
export async function notified(page: Page, topic: string, kind: string): Promise<number> {
  return (await events(page)).filter(entry => entry.notification.kind === kind && entry.notification.topic_id === topic).length;
}

/**
 * Before the page loads, keeps every `EventSource` the app opens in `window.liveSources`, so a test can deliver the frame a reconnect starts
 * with. (The server side of the reconnect, `Last-Event-ID` -> first frame `access_recheck`, is proven by `live-updates.spec.ts`.)
 */
export async function captureSources(page: Page) {
  await page.addInitScript(() => {
    const Native = window.EventSource;
    const sources: EventSource[] = [];
    Reflect.set(window, "liveSources", sources);
    window.applicationNotifications = [];
    function Captured(this: unknown, url: string | URL, init?: EventSourceInit) {
      const source = new Native(url, init);
      const types: string[] = [];
      Reflect.set(window, "listenerTypes", types);
      const add = source.addEventListener.bind(source) as (type: string, listener: EventListener) => void;
      source.addEventListener = ((type: string, listener: EventListener) => {
        types.push(type);
        const wrapped: EventListener = event => {
          Reflect.set(window, "handled", ((Reflect.get(window, "handled") as number) ?? 0) + 1);
          listener(event);
          if (type === "change" && event.isTrusted && event instanceof MessageEvent) {
            try { window.applicationNotifications.push(JSON.parse(String(event.data)) as ProbeNotification); }
            catch { /* Malformed frames still reach the application's fail-closed handler. */ }
          }
        };
        add(type, wrapped);
      }) as typeof source.addEventListener;
      sources.push(source);
      return source;
    }
    Captured.prototype = Native.prototype;
    Object.assign(Captured, { CONNECTING: Native.CONNECTING, OPEN: Native.OPEN, CLOSED: Native.CLOSED });
    Reflect.set(window, "EventSource", Captured);
  });
}

/**
 * The live connection's reconnect starts with an `access_recheck` frame, which resets the app's protected state (every protected read reads again and a refusal clears the frame; nothing remounts, and
 * the app layout's kept handoff commands survive a move to another topic). Delivers a frame the app cannot parse (the same reset) to every connection
 * `captureSources` captured.
 */
export async function reconnect(page: Page) {
  const delivered = await page.evaluate(() => {
    const sources = Reflect.get(window, "liveSources") as EventSource[];
    for (const source of sources) source.dispatchEvent(new MessageEvent("change", { data: "access recheck" }));
    return sources.length;
  });
  expect(delivered).toBeGreaterThan(0);
}

/**
 * `text` (an element's `innerText`) without the paragraphs that read exactly one of `sentences`, each with the blank line that separates it from
 * what comes before it (a `p` is set apart by one blank line in `innerText`): what one member reads beside a shared record (its own success
 * sentence, why it cannot use an action) taken out, the rest is compared byte for byte, blank lines included.
 */
export function withoutParagraphs(text: string, sentences: string[]): string {
  const kept: string[] = [];
  for (const line of text.split("\n")) {
    if (!sentences.includes(line)) {
      kept.push(line);
      continue;
    }
    expect(kept.at(-1), `a blank line before "${line}"`).toBe("");
    kept.pop();
  }
  return kept.join("\n");
}

/** The comparison block of delivered export `n` (what changed since delivery) and its rows. */
export const handoffCompare = (page: Page, n: number) => handoffRecord(page, n).locator(`#handoff-record-${n}-compare`);
export const handoffChanges = (page: Page, n: number) => handoffRecord(page, n).locator(`ul#handoff-record-${n}-changes > li`);
/** The fixed sentences of a delivered export's record and its comparison block (crates/web/src/handoff_area.rs). */
export const notRecorded = "Not recorded as delivered.";
export const compareHeading = "Delivered version vs current";
export const noChange = "No recorded change to the delivered items since export.";
export const changedHead = "Changed since delivery. The recipient still has the delivered version.";
export const noRecall = "IdeaPot did not notify anyone outside and cannot recall, change or delete copies already given outside. A re-delivery adds a new copy; it does not replace earlier ones.";
/** The execution area's blocked reasons: before a shown preview there is no area at all; a preview with an unconfirmed item blocks the export. */
export const confirmAndPreview = "Confirm every chosen item and preview again before exporting.";
/** The export's line once it is confirmed, and its line once the bytes can no longer be shown (only the record's number is). */
export const exportedLine = (n: number, sha: string) => `Exported as export ${n}. Bundle SHA-256: ${sha}`;
export const recordedLine = (n: number) => `Recorded as export ${n} earlier. The topic has changed since, so the bundle is not shown again. Preview again to export the current version.`;

// Online material (S-05 "Online material" input; crates/web/src/online_material.rs, crates/wire/src/connector.rs) and the
// test-kit fake source `connector-fake` (documents on 8090 behind the allowed origins, control API on 8091 for Playwright only).
const connectorControl = process.env.CONNECTOR_FAKE_CONTROL_URL ?? "http://connector-fake:8091";
/** An online material's line that it is never offered as evidence or AI context. */
export const neverOffered = "Never offered as evidence or AI context.";
/** One document the fake source serves at a path; omitted keys take the fake's defaults (200, `text/markdown; charset=utf-8`, empty body, no ETag, no delay, the body itself, no `Location`). */
export type FakeDocument = {
  status?: number; content_type?: string; body?: string; etag?: string | null; delay_ms?: number; size_bytes?: number; location?: string | null;
  /** Further response headers (a test plants markers here) and a body given as standard base64 bytes (not necessarily UTF-8). */
  headers?: Record<string, string>; body_base64?: string;
  /** Credentials (entry 3): only a request presenting one of these `Authorization: Bearer` values gets the document (401 otherwise), after waiting `hold_ms`; `echo_authorization` makes the fake reflect the presented token. */
  accept_bearer?: string[]; hold_ms?: number; echo_authorization?: boolean;
};

/** Calls the fake source's control API for the document path `path` (starting with `/`). */
async function fakeControl(method: "PUT" | "DELETE" | "GET", kind: "documents" | "hits" | "auth", path: string, document?: FakeDocument) {
  if (!path.startsWith("/")) throw new Error(`A fake document path starts with /: ${path}`);
  const response = await fetch(`${connectorControl}/__control/${kind}${path}`, {
    method, headers: document ? { "Content-Type": "application/json" } : {}, body: document ? JSON.stringify(document) : undefined,
  });
  if (!response.ok) throw new Error(`connector-fake ${method} ${kind}${path}: ${response.status} ${await response.text()}`);
  return response;
}

/** Serves `document` at `path` from now on (replacing what was there). */
export async function fakeDocument(path: string, document: FakeDocument): Promise<void> {
  await fakeControl("PUT", "documents", path, document);
}

/** Stops serving `path` (the fake then answers 404). */
export async function fakeRemove(path: string): Promise<void> {
  await fakeControl("DELETE", "documents", path);
}

/** How many document requests reached `path` on the fake source, from any host name it answers to. */
export async function fakeHits(path: string): Promise<number> {
  const { hits } = await (await fakeControl("GET", "hits", path)).json() as { hits: number };
  return hits;
}

/** What the fake's authentication judged for `path`: counts only, never a token. */
export async function fakeAuthStats(path: string): Promise<{ accepted: number; rejected: number; missing: number; pending: number }> {
  return await (await fakeControl("GET", "auth", path)).json() as { accepted: number; rejected: number; missing: number; pending: number };
}

/**
 * Installs (or, for `null`, deletes) the operator's secret file `name` in the directory the server reads
 * (`IDEAPOT_E2E_CONNECTOR_SECRETS_DIR`, a volume Playwright may write and the app mounts read-only): a staging file in the same
 * directory with `mode`, then an atomic rename — how an operator rotates without a restart.
 */
export function connectorSecret(name: string, value: string | null, mode = 0o600): void {
  const directory = process.env.IDEAPOT_E2E_CONNECTOR_SECRETS_DIR;
  if (!directory) throw new Error("Set IDEAPOT_E2E_CONNECTOR_SECRETS_DIR");
  const target = join(directory, name);
  if (value === null) { rmSync(target, { force: true }); return; }
  const staged = join(directory, `.staged-${randomUUID()}`);
  try {
    writeFileSync(staged, `${value}\n`, { mode });
    chmodSync(staged, mode);
    renameSync(staged, target);
  } catch (error) {
    rmSync(staged, { force: true });
    throw error;
  }
}

/** Removes the secret file `name` and every staging file a failed or interrupted rotation left in the volume. */
export function connectorSecretsCleanup(name: string): void {
  connectorSecret(name, null);
  const directory = process.env.IDEAPOT_E2E_CONNECTOR_SECRETS_DIR!;
  for (const entry of readdirSync(directory)) if (entry.startsWith(".staged-")) rmSync(join(directory, entry), { force: true });
}

/**
 * Every form a secret could take in a response, page or event: the plain value; hex (both cases, plain and `:`/`-`/space delimited);
 * percent-encoded (both cases); base32 (both cases, unpadded and padded); base64 in both alphabets, whole and at each of three byte
 * alignments reduced to the characters the secret alone determines. Encoded forms shorter than 8 characters are left out (the same
 * set as the Rust `secret_forms`).
 */
export function secretForms(secret: string): string[] {
  const bytes = Buffer.from(secret, "utf8");
  const alphabet = "ABCDEFGHIJKLMNOPQRSTUVWXYZ234567";
  const base32 = (padded: boolean) => {
    let out = "";
    for (let start = 0; start < bytes.length; start += 5) {
      const chunk = bytes.subarray(start, start + 5);
      let value = 0n;
      for (let index = 0; index < 5; index++) value = (value << 8n) | BigInt(chunk[index] ?? 0);
      const symbols = Math.ceil((chunk.length * 8) / 5);
      for (let index = 0; index < 8; index++) out += index < symbols ? alphabet[Number((value >> BigInt(35 - 5 * index)) & 31n)] : padded ? "=" : "";
    }
    return out;
  };
  const encoded: string[] = [];
  for (const upper of [false, true]) {
    const byteText = (byte: number) => (upper ? byte.toString(16).toUpperCase() : byte.toString(16)).padStart(2, "0");
    for (const separator of ["", ":", "-", " "]) encoded.push([...bytes].map(byteText).join(separator));
    encoded.push([...bytes].map(byte => `%${byteText(byte)}`).join(""));
    for (const padded of [false, true]) encoded.push(upper ? base32(padded) : base32(padded).toLowerCase());
  }
  for (const url of [false, true]) {
    const alphabetFor = (text: string) => (url ? text.replace(/\+/g, "-").replace(/\//g, "_") : text);
    encoded.push(alphabetFor(bytes.toString("base64").replace(/=+$/, "")));
    for (const offset of [0, 1, 2]) {
      const shifted = Buffer.concat([Buffer.alloc(offset, 0x2e), bytes]);
      encoded.push(alphabetFor(shifted.toString("base64")).slice(Math.ceil((offset * 8) / 6), Math.floor((shifted.length * 8) / 6)));
    }
  }
  return [secret, ...encoded.filter(form => form.replace(/=+$/, "").length >= 8)];
}

/**
 * Collects the body of every non-streaming response `page` receives from now on (the notification stream never ends and is covered by
 * `events`). `settled()` waits for every body and returns them, so a test can assert that a value is in none of them.
 */
export function captureResponses(page: Page): { settled: () => Promise<string[]> } {
  const bodies: Promise<string>[] = [];
  page.on("response", response => {
    const type = response.headers()["content-type"] ?? "";
    if (type.includes("text/event-stream") || !/json|text|html|javascript|xml/.test(type)) return;
    bodies.push(response.text().catch(() => ""));
  });
  return { settled: async () => await Promise.all(bodies) };
}

export type OnlinePreviewRequest = { topic_id: string; connection: string; address: string };
export type OnlineExchange<P> = { payload: { request: P }; request: Request; response: Response; text: string };
const onlinePreviewSection = (page: Page) => page.locator('section[data-component="online-preview"]');

/**
 * Opens **Register material**, chooses **Online material**, the source whose option label is `input.source`, fills **Address** (and
 * **Material title** when given) and presses **Preview online material**; returns the form, the preview section, and the request the
 * browser sent with the server's answer, whatever it is.
 */
export async function onlinePreview(page: Page, input: { source: string; address: string; title?: string }): Promise<OnlineExchange<OnlinePreviewRequest> & { form: Locator; preview: Locator }> {
  const registration = await chooseOnlineSource(page, input.source);
  await registration.getByRole("textbox", { name: "Address", exact: true }).fill(input.address);
  if (input.title !== undefined) await registration.getByLabel("Material title").fill(input.title);
  const [response] = await Promise.all([
    page.waitForResponse(candidate => candidate.request().method() === "POST" && candidate.url().includes("preview_online_material")),
    registration.getByRole("button", { name: "Preview online material", exact: true }).click(),
  ]);
  return { form: registration, preview: onlinePreviewSection(page), payload: response.request().postDataJSON(), request: response.request(), response, text: await response.text() };
}

/** Presses `button` under the shown preview and returns the register request the browser sent and the server's answer, whatever it is. */
export async function onlineRegister<P = object>(page: Page, button: "Register online material" | "Register as unconfirmed"): Promise<OnlineExchange<P>> {
  const [response] = await Promise.all([
    page.waitForResponse(candidate => candidate.request().method() === "POST" && candidate.url().includes("register_online_material")),
    onlinePreviewSection(page).getByRole("button", { name: button, exact: true }).click(),
  ]);
  return { payload: response.request().postDataJSON(), request: response.request(), response, text: await response.text() };
}

/** After a confirmed online registration (`receipt` is its answer): the registration form closed, says so beside its opener, and the focus is on the new material's record. */
export async function onlineRegistered(page: Page, receipt: { material_id: string }): Promise<void> {
  const toggle = page.locator("#register-material-toggle");
  await expect(toggle).toHaveAttribute("aria-expanded", "false");
  await expect(page.locator(`[id="${await toggle.getAttribute("aria-controls")}"]`)).toBeHidden();
  await expect(formOutcome(page, "register-material")).toHaveText("Online material registered.");
  const record = page.locator(`[id="${recordAnchor("material", receipt.material_id)}"]`);
  await expect(record).toBeFocused();
  await expect(record).toBeInViewport();
}

/** Presses **Import again** in the online material `record` and returns the request the browser sent and the server's answer, whatever it is. */
export async function importAgain<P = object>(record: Locator): Promise<OnlineExchange<P>> {
  const page = record.page();
  const [{ response, text }] = await Promise.all([
    responseText(page, candidate => candidate.request().method() === "POST" && candidate.url().includes("import_online_material_again")),
    record.getByRole("button", { name: "Import again", exact: true }).click(),
  ]);
  return { payload: response.request().postDataJSON(), request: response.request(), response, text };
}

// Refresh from source (ticket 11.6; crates/web/src/{online_material,materials}.rs, crates/wire/src/connector.rs). Only the registrant of a confirmed
// online material sees `Refresh from source`; a newer version the source has shows in its own group with the text behind a disclosure.
export type RefreshRequest = { topic_id: string; command_id: string; material_id: string; expected_version: number };
export type AdoptRequest = RefreshRequest & { sha256: string };
export type RefreshAnswer = {
  outcome: "up_to_date" | "newer_version" | "still_newer" | "access_lost" | "still_unavailable" | "access_restored" | "unchanged" | "reviewed_unavailable" | "reviewed_available" | "still_reviewed_unavailable" | "boundary_changed";
  newer: boolean; version: number; reason: string | null; cursor: string | null;
};
export type AdoptAnswer = { version: number; cursor: string };
/** The result sentences of a refresh and an adoption, as S-05 says them. */
export const refreshSentences = {
  upToDate: "The source has the version this topic uses. Nothing was changed.",
  newer: (version: number) => `A newer version was found at the source. The topic still uses version ${version} until you adopt it.`,
  stillNewer: "The newer version found earlier is still the latest. Nothing was changed.",
  lost: "The source no longer gives access to this document. Access loss was recorded.",
  stillUnavailable: "The source still gives no access. Nothing was changed.",
  restored: "Access to the source was restored.",
  couldNot: (reason: string) => `Could not refresh: ${reason}. Nothing was changed.`,
  unknown: "Outcome unknown: the refresh may have been recorded.",
  /** A Git document whose reviewed commit left the tracked branch, stayed away, or came back; and a document registered at a tag or a commit. */
  reviewedUnavailable: "The reviewed version is no longer available at the source. The stored copy and the version this topic uses were not changed.",
  stillReviewedUnavailable: "The reviewed version is still unavailable at the source. Nothing was changed.",
  reviewedAvailable: "The reviewed version is available at the source again. Nothing else was changed.",
  pinned: "This document is pinned to a fixed revision and is not tracked.",
  /** A conversation whose channel moved between public and private at the source: nothing was recorded. */
  boundaryChanged: "The channel changed between public and private at the source. Nothing was changed. Register the conversation again to record the new boundary.",
};
export const adoptedLine = (version: number) => `Adopted as version ${version}.`;
export const adoptUnknown = "Outcome unknown: the newer version may have been adopted.";
/** The reason every recorded access loss of a refresh carries, whatever the status was; and the reason of an adopted version. */
export const accessLostReason = "The source denied access or no longer has this document.";
export const adoptedReason = "Adopted the newer version found at the source.";
/** The registrant's hint after an access loss, and the claim mark an adopted version puts on the registrant's own citing claim. */
export const withdrawHintLine = "If the document was removed at its source, you can withdraw this material.";
export const privateCitationRevised = (from: number, to: number) => `Cited material revised: v${from} → v${to} (your Only-me material) — review needed`;

export const refreshButton = (record: Locator) => record.getByRole("button", { name: "Refresh from source", exact: true });
export const newerVersion = (record: Locator) => record.getByRole("group", { name: "Newer version at the source", exact: true });
export const adoptButton = (record: Locator) => newerVersion(record).getByRole("button", { name: "Adopt this version", exact: true });
/** The newer version's text (shown as written) once the record is opened; opens its disclosure when it is closed. */
export async function newerVersionText(record: Locator): Promise<Locator> {
  const section = newerVersion(record);
  const text = section.locator("pre");
  if (!(await text.isVisible())) await section.getByText("Show the newer version", { exact: true }).click();
  return text;
}
/** The page's one refresh or adoption result (a success, in a status) or failure (an alert, an unconfirmed outcome included). */
export const onlineResult = (page: Page, command: "refresh" | "adopt") => page.locator(`#online-${command}-result`);
export const onlineFailure = (page: Page, command: "refresh" | "adopt") => page.locator(`#online-${command}-error`);
export const retryRefreshing = (page: Page) => page.getByRole("button", { name: "Retry refreshing the online material", exact: true });
export const retryAdopting = (page: Page) => page.getByRole("button", { name: "Retry adopting the newer version", exact: true });
/** The record's lines for an open access loss, its restoration and the registrant's hint to withdraw. */
export const accessLossLines = (record: Locator) => record.getByText(/^Original location unavailable \(reported by /);
export const accessRestoredLines = (record: Locator) => record.getByText(/^Original location available again \(confirmed by \S+ on /);
export const withdrawHint = (record: Locator) => record.getByText(withdrawHintLine, { exact: true });
/** The claim form's evidence choice of `title` at `version`: absent while the material is unavailable as evidence. */
export async function evidenceCandidate(page: Page, title: string, version: number): Promise<Locator> {
  return (await form(page, "Record claim")).getByLabel(`${title} v${version}`, { exact: true });
}

/** Presses **Refresh from source** in the online material `record` and returns the request the browser sent and the server's answer, whatever it is. */
export async function refreshOnline(record: Locator): Promise<OnlineExchange<RefreshRequest>> {
  const page = record.page();
  const [{ response, text }] = await Promise.all([
    responseText(page, candidate => candidate.request().method() === "POST" && candidate.url().includes("refresh_online_material")),
    refreshButton(record).click(),
  ]);
  return { payload: response.request().postDataJSON(), request: response.request(), response, text };
}

/** Presses **Adopt this version** in the newer version group of `record` and returns the request the browser sent and the server's answer, whatever it is. */
export async function adoptNewer(record: Locator): Promise<OnlineExchange<AdoptRequest>> {
  const page = record.page();
  const [{ response, text }] = await Promise.all([
    responseText(page, candidate => candidate.request().method() === "POST" && candidate.url().includes("adopt_online_material_version")),
    adoptButton(record).click(),
  ]);
  return { payload: response.request().postDataJSON(), request: response.request(), response, text };
}

// Connector scopes (ticket 11.4; crates/application/src/services/connector_scope.rs, crates/web/src/{settings_area,online_material,materials}.rs). An online source
// is offered to a topic's members only under a grant a sharing administrator who is a member made through the CLI. The e2e deployment seeds one
// such account (`tracer_scope_admin`, designated a sharing administrator by the seed, never signed in); the helpers admit it to the topic the
// test owns and run the grant as it, so no spec toggles the deployment-global designations the `sharing-defaults` project owns.
/** The seeded e2e scope administrator: a sharing administrator from seed time that no spec signs in as. */
export const scopeAdmin = "tracer_scope_admin";
/** The one sentence every refusal of an address outside the topic's grants carries (an unknown connection, another path, a redirect, a missing grant). */
export const addressNotAllowed = "This address is not among the allowed online sources.";
/** The reader's sentence for an online material whose scope was revoked, and the claim refusal of a new citation of it. */
export const scopeRevokedMark = "Connector scope revoked";
export const scopeRevokedCitation = "Material whose connector scope was revoked cannot be cited as evidence";
/** The S-05 online form's sentence when no source is allowed for the topic. */
export const noOnlineSources = "No online sources are allowed for this topic. A sharing administrator can allow them.";
/** The S-12 section's sentence when the topic has no active grant. */
export const noConnectorScopes = "No connector scopes are allowed for this topic.";

const admittedScopeAdmin = new Set<string>();

/**
 * Makes `tracer_scope_admin` a member of `topic` through the CLI as the topic's owner (`ownerId`, the owner's account id), once per topic and
 * process. A topic the account already belongs to answers the admission with a conflict; the grant that follows proves membership either way.
 */
export function admitScopeAdmin(topic: string, ownerId: string): void {
  if (admittedScopeAdmin.has(topic)) return;
  try {
    run(["admin", "topic-member", "admit", "--topic", topic, "--actor-id", ownerId, "--member-handle", scopeAdmin]);
  } catch (error) {
    const stderr = error instanceof Error && "stderr" in error ? String(error.stderr) : "";
    if (!stderr.includes("topic membership changed; retry")) throw error;
  }
  admittedScopeAdmin.add(topic);
}

function changeScope(action: "grant" | "revoke", topic: string, ownerId: string, connection: string, origin: string, pathPrefix?: string): string {
  admitScopeAdmin(topic, ownerId);
  return run([
    "admin", "connector-scope", action, "--as", scopeAdmin, "--topic", topic, "--connection", connection, "--origin", origin,
    ...(pathPrefix === undefined ? [] : ["--path-prefix", pathPrefix]),
  ]).trim();
}

/**
 * Allows the scope `origin` + `pathPrefix` (the whole origin when omitted) of the configured `connection` for `topic`, as the seeded scope
 * administrator (admitted to the topic first by its owner `ownerId`). Returns the CLI's line: `connector scope grant recorded`, or
 * `connector scope already granted` for a scope that is active already.
 */
export function grantScope(topic: string, ownerId: string, connection: string, origin: string, pathPrefix?: string): string {
  return changeScope("grant", topic, ownerId, connection, origin, pathPrefix);
}

/** Withdraws the active grant of that scope (the same arguments as the grant): the CLI's line `connector scope revoke recorded`. */
export function revokeScope(topic: string, ownerId: string, connection: string, origin: string, pathPrefix?: string): string {
  return changeScope("revoke", topic, ownerId, connection, origin, pathPrefix);
}

/** S-12's `Connector scopes` section (read only) and its lines, one per active scope: `{source} — {boundary}: {allowed}`. */
export const connectorScopes = (page: Page) => page.getByRole("region", { name: "Connector scopes", exact: true });
export const connectorScopeLines = (page: Page) => connectorScopes(page).getByRole("listitem");
export const connectorScopeLine = (source: string, boundary: string, allowed: string) => `${source} — ${boundary}: ${allowed}`;

/**
 * Opens **Register material** and chooses **Online material** and, when given, the source whose option label is `source`; returns the form.
 * Without a source allowed for the topic the form holds only `noOnlineSources`.
 */
export async function chooseOnlineSource(page: Page, source?: string): Promise<Locator> {
  const registration = await form(page, "Register material");
  await registration.getByRole("radio", { name: "Online material", exact: true }).check();
  if (source !== undefined) await registration.getByRole("combobox", { name: "Online source", exact: true }).selectOption({ label: source });
  return registration;
}

/** The online form's source choice and its options (the sources the topic's grants allow). */
export const onlineSourceChoice = (registration: Locator) => registration.getByRole("combobox", { name: "Online source", exact: true });
/** The line under the chosen source: the address prefixes the connection and the grants both allow. */
export const allowedPrefixes = (registration: Locator, prefixes: string[]) => registration.getByText(`Allowed addresses start with: ${prefixes.join(", ")}`, { exact: true });

/** The reader's mark on an online material whose connector scope was revoked, its explanation and its (absent) **Import again**. */
export const scopeRevoked = (record: Locator) => record.getByText(scopeRevokedMark, { exact: true });
export const scopeRevokedNote = (record: Locator) => record.getByText(/^An administrator revoked the scope this material was fetched under\. /);
export const importAgainButton = (record: Locator) => record.getByRole("button", { name: "Import again", exact: true });

/** What `online_sources` answers `page` for `topic` (its address drawn from a preview request the app sent): the status and text. */
export async function onlineSourcesDirect(page: Page, preview: Request, topic: string): Promise<{ ok: boolean; status: number; text: string }> {
  const response = await page.request.post(preview.url().replace("preview_online_material", "online_sources"), {
    headers: { Origin: new URL(page.url()).origin, "Content-Type": "application/json" },
    data: JSON.stringify({ topic_id: topic }),
  });
  return { ok: response.ok(), status: response.status(), text: await response.text() };
}

// Git documents (ticket 11.7; crates/web/src/git_material.rs, crates/wire/src/connector.rs) and the test-kit fake Git host that `connector-fake`
// serves beside the fake web source (API on 8092 behind `git.connector-fake.test`, control routes on the same 8091 control port). A Git
// connection needs its bearer token in the operator's secret file; the deployment-wide baseline is installed by `global-setup.ts`.
/** The operator's secret file of the `fake-git` connection (`config/connectors-e2e.json`). */
export const gitSecretFile = "fake-git-token";
export const slackSecretFile = "fake-slack-token";
/** The fixed sentence of every refusal of a Git connection, repository or path outside what the operator and the topic allow. */
export const gitNotAllowed = "This document is not among the allowed Git sources.";
/** The S-05 Git form's sentence when no Git source is allowed for the topic. */
export const noGitSources = "No Git sources are allowed for this topic. A sharing administrator can allow them.";
/** What a fake Git repository serves: only a request presenting one of `accept_bearer` gets an answer (any other gets `deny_status`, 404 by default); tokens are only ever added. */
export type FakeGitAccess = { accept_bearer?: string[]; deny_status?: number };
/** One file of a fake Git commit; exactly one key is set. */
export type FakeGitFile = { content?: string; content_base64?: string; symlink?: string; submodule?: boolean; size_bytes?: number };
/** A commit on `branch` (a new branch starts from `from`, a branch or commit id), changing files of its parent. */
export type FakeGitCommit = { branch: string; from?: string; committed_at?: string; files?: Record<string, FakeGitFile>; deletes?: string[] };

async function fakeGitControl(method: "GET" | "PUT" | "POST" | "DELETE", repository: string, suffix: string, body?: object) {
  const response = await fetch(`${connectorControl}/__control/git/${repository}${suffix}`, {
    method, headers: body ? { "Content-Type": "application/json" } : {}, body: body ? JSON.stringify(body) : undefined,
  });
  if (!response.ok) throw new Error(`connector-fake ${method} git/${repository}${suffix}: ${response.status} ${await response.text()}`);
  return response;
}

/** Sets the access of the fake repository `repository` (created when new); tokens are only added, so two runs never take each other's away. */
export async function fakeGitRepo(repository: string, access: FakeGitAccess): Promise<void> {
  await fakeGitControl("PUT", repository, "", access);
}

/** Commits `commit` to the fake repository and returns the new commit's id. */
export async function fakeGitCommit(repository: string, commit: FakeGitCommit): Promise<string> {
  const { sha } = await (await fakeGitControl("POST", repository, "/commits", { files: {}, deletes: [], ...commit })).json() as { sha: string };
  return sha;
}

/** The requests that reached a fake repository: commit lookups, contents reads, path-history reads and compares. */
export type FakeGitHits = { commits: number; contents: number; history: number; compare: number };
/** How many requests reached `repository` (every run of both backends shares it, so a count is exact only for the document path of one test), or, with `path`, how many contents requests reached that path of it. */
export async function fakeGitHits(repository: string): Promise<FakeGitHits>;
export async function fakeGitHits(repository: string, path: string): Promise<number>;
export async function fakeGitHits(repository: string, path?: string): Promise<FakeGitHits | number> {
  if (path === undefined) return await (await fakeGitControl("GET", repository, "/hits")).json() as FakeGitHits;
  const { contents } = await (await fakeGitControl("GET", repository, `/hits/${path.split("/").map(encodeURIComponent).join("/")}`)).json() as { contents: number };
  return contents;
}

/** The Git form's section of the preview of what would be stored. */
const gitPreviewSection = (page: Page) => page.locator('section[data-component="git-preview"]');
/** The Git form's source choice (the options are the Git connections the topic's grants allow). */
export const gitSourceChoice = (registration: Locator) => registration.getByRole("combobox", { name: "Git source", exact: true });
/** An S-05 record's Git block: repository, path, requested reference, reviewed commit and what is tracked. */
export const gitRecordSource = (record: Locator) => record.getByRole("group", { name: "Git source", exact: true });
/** The result line of the page's Git registration (it stands outside the form, so it is there whether the form is open or not) and its refusal. */
export const gitResult = (page: Page) => page.locator("#git-register-result");
export const gitFailure = (page: Page) => page.locator("#git-register-error");
/** The recovery of a Git registration whose answer was lost, outside the form. */
export const retryRegisteringGit = (page: Page) => page.getByRole("button", { name: "Retry registering the Git document", exact: true });
export const gitUnknown = "Outcome unknown: the Git document may have been registered.";

/** Allows `repository` (restricted to `pathPrefix`, the whole repository when omitted) of the configured Git `connection` for `topic`, as the seeded scope administrator. */
export function grantGitScope(topic: string, ownerId: string, connection: string, repository: string, pathPrefix?: string): string {
  admitScopeAdmin(topic, ownerId);
  return run([
    "admin", "connector-scope", "grant", "--as", scopeAdmin, "--topic", topic, "--connection", connection, "--repository", repository,
    ...(pathPrefix === undefined ? [] : ["--path-prefix", pathPrefix]),
  ]).trim();
}

/** Opens **Register material**, chooses **Git document** and, when given, the source whose option label is `source`; returns the form. */
export async function chooseGitSource(page: Page, source?: string): Promise<Locator> {
  const registration = await form(page, "Register material");
  await registration.getByRole("radio", { name: "Git document", exact: true }).check();
  if (source !== undefined) await gitSourceChoice(registration).selectOption({ label: source });
  return registration;
}

export type GitPreviewRequest = { topic_id: string; connection: string; repository: string; path: string; ref_kind: "branch" | "tag" | "commit"; reference: string };
export type GitPreviewInput = { source: string; repository: string; path: string; kind: "Branch" | "Tag" | "Commit"; reference: string; title?: string };

/**
 * Chooses **Git document**, the source, repository, path, reference kind and reference (and **Material title** when given) and presses
 * **Preview Git document**; returns the form, the preview section and the request the browser sent with the server's answer, whatever it is.
 */
export async function gitPreview(page: Page, input: GitPreviewInput): Promise<OnlineExchange<GitPreviewRequest> & { form: Locator; preview: Locator }> {
  const registration = await chooseGitSource(page, input.source);
  await registration.getByRole("combobox", { name: "Repository", exact: true }).selectOption({ label: input.repository });
  await registration.getByRole("textbox", { name: "Path", exact: true }).fill(input.path);
  await registration.getByRole("combobox", { name: "Reference kind", exact: true }).selectOption({ label: input.kind });
  await registration.getByRole("textbox", { name: "Reference", exact: true }).fill(input.reference);
  if (input.title !== undefined) await registration.getByLabel("Material title", { exact: true }).fill(input.title);
  const [{ response, text }] = await Promise.all([
    responseText(page, candidate => candidate.request().method() === "POST" && candidate.url().includes("preview_git_document")),
    registration.getByRole("button", { name: "Preview Git document", exact: true }).click(),
  ]);
  return { form: registration, preview: gitPreviewSection(page), payload: response.request().postDataJSON(), request: response.request(), response, text };
}

/** Presses `button` under the shown Git preview and returns the register request the browser sent and the server's answer, whatever it is. */
export async function gitRegister<P = object>(page: Page, button: "Register Git document" | "Register as unconfirmed"): Promise<OnlineExchange<P>> {
  const [{ response, text }] = await Promise.all([
    responseText(page, candidate => candidate.request().method() === "POST" && candidate.url().includes("register_git_document")),
    gitPreviewSection(page).getByRole("button", { name: button, exact: true }).click(),
  ]);
  return { payload: response.request().postDataJSON(), request: response.request(), response, text };
}

/** After a confirmed Git registration (`receipt` is its answer): the registration form closed and the page says so beside the records, one of which is the new material's. */
export async function gitRegistered(page: Page, receipt: { material_id: string }): Promise<void> {
  const toggle = page.locator("#register-material-toggle");
  await expect(toggle).toHaveAttribute("aria-expanded", "false");
  await expect(page.locator(`[id="${await toggle.getAttribute("aria-controls")}"]`)).toBeHidden();
  await expect(gitResult(page)).toHaveText("Git document registered.");
  await expect(page.locator(`[id="${recordAnchor("material", receipt.material_id)}"]`)).toBeVisible();
}

/** What a Git server function answers `page` for `data`, sent straight to its endpoint (a value the form's choices never offer); `preview` is a preview request the app sent. */
export async function gitDirect(page: Page, preview: Request, endpoint: "preview_git_document" | "register_git_document" | "git_sources", data: object): Promise<{ ok: boolean; status: number; text: string }> {
  const response = await page.request.post(preview.url().replace("preview_git_document", endpoint), {
    headers: { Origin: new URL(page.url()).origin, "Content-Type": "application/json" },
    data: JSON.stringify(data),
  });
  return { ok: response.ok(), status: response.status(), text: await response.text() };
}

// Slack conversations (ticket 11.9; crates/web/src/conversation.rs, crates/wire/src/connector.rs) and the test-kit fake Slack workspace that
// `connector-fake` serves beside the others (API on 8093 behind `slack.connector-fake.test`, control routes under `/__control/slack` on the same
// 8091 control port). A Slack connection needs its bot token in the operator's secret file (`slackSecretFile`); `global-setup.ts` installs the baseline.
/** The fixed sentence of every refusal of a connection, channel or range outside what the operator and the topic allow. */
export const conversationNotAllowed = "This conversation is not among the allowed sources.";
/** The S-05 conversation form's sentence when no channel is allowed for the topic. */
export const noConversationSources = "No conversations are allowed for this topic. A sharing administrator can allow channels.";
/** The fixed statement of every conversation, and what it says it never does. */
export const agreementNotice = "Agreement in a message is not team agreement";
export const agreementNote = "Messages that agree, and reactions, never become claims, stances, decision agreement or alignment, and IdeaPot never asks the AI to look for agreement in them. Record your own position in the topic.";
export const conversationChanged = "The conversation changed since your preview. Preview it again.";
export const conversationDirectRefused = "Direct messages and group direct messages cannot be imported.";
export const conversationUnknown = "Outcome unknown: the conversation may have been registered.";

/** One message of a fake channel; omitted keys: no author, empty text, a top-level message, not edited, no files, no reactions. */
export type FakeSlackMessage = {
  user?: string; bot_name?: string; username?: string; subtype?: string; text?: string; thread_ts?: string; edited?: boolean; files?: number; reactions?: string[]; deleted?: boolean;
};
/** A fake channel; omitted keys: public, the bot is a member, no page cut. */
export type FakeSlackChannel = { name?: string; kind?: "public" | "private" | "im" | "mpim"; bot_member?: boolean; page_size?: number };
/** A fake workspace member; omitted keys: blank names, no e-mail, not deactivated. */
export type FakeSlackUser = { name?: string; display_name?: string; real_name?: string; email?: string; deleted?: boolean };
/** The Web API methods the fake counts per channel. */
export type FakeSlackStats = { info: number; replies: number; history: number };

async function fakeSlackControl(method: "GET" | "PUT" | "PATCH" | "DELETE", suffix: string, body?: object) {
  const response = await fetch(`${connectorControl}/__control/slack${suffix}`, {
    method, headers: body ? { "Content-Type": "application/json" } : {}, body: body ? JSON.stringify(body) : undefined,
  });
  if (!response.ok) throw new Error(`connector-fake ${method} slack${suffix}: ${response.status} ${await response.text()}`);
  return response;
}

/** Accepts `tokens` as bot tokens too; tokens are only ever added, so two runs never take each other's away. */
export async function fakeSlackTokens(tokens: string[]): Promise<void> {
  await fakeSlackControl("PUT", "/tokens", { tokens });
}

/** Creates or replaces the workspace member `id`. */
export async function fakeSlackUser(id: string, user: FakeSlackUser): Promise<void> {
  await fakeSlackControl("PUT", `/users/${id}`, user);
}

/** Creates the channel `id` or replaces its attributes; messages already there stay. */
export async function fakeSlackChannel(id: string, channel: FakeSlackChannel): Promise<void> {
  await fakeSlackControl("PUT", `/channels/${id}`, channel);
}

/** Changes only the given attributes of the channel `id` (its name, its privacy or the bot's membership). */
export async function fakeSlackPatch(id: string, patch: Pick<FakeSlackChannel, "name" | "kind" | "bot_member">): Promise<void> {
  await fakeSlackControl("PATCH", `/channels/${id}`, patch);
}

/** Creates or replaces the message `ts` of the channel (an edit is the same message put again with `edited`). */
export async function fakeSlackMessage(channel: string, ts: string, message: FakeSlackMessage): Promise<void> {
  await fakeSlackControl("PUT", `/channels/${channel}/messages/${ts}`, message);
}

/** Deletes the message as Slack does: a thread's first message that has replies stays as a tombstone, any other message is gone. */
export async function fakeSlackDelete(channel: string, ts: string): Promise<void> {
  await fakeSlackControl("DELETE", `/channels/${channel}/messages/${ts}`);
}

/** The requests that named `channel`, per method (every run of both backends shares the fake, so only a channel of one test counts exactly). */
export async function fakeSlackStats(channel: string): Promise<FakeSlackStats> {
  const { methods } = await (await fakeSlackControl("GET", `/hits/${channel}`)).json() as { methods: Record<string, number> };
  return { info: methods["conversations.info"] ?? 0, replies: methods["conversations.replies"] ?? 0, history: methods["conversations.history"] ?? 0 };
}

/** How many `users.info` requests reached the fake in all (the fake counts them per workspace, not per channel). */
export async function fakeSlackUserRequests(): Promise<number> {
  const { users } = await (await fakeSlackControl("GET", "/hits")).json() as { users: number };
  return users;
}

/** The fake's authentication counts (never a token). */
export async function fakeSlackAuth(): Promise<{ accepted: number; rejected: number; missing: number }> {
  return await (await fakeSlackControl("GET", "/auth")).json() as { accepted: number; rejected: number; missing: number };
}

/** Allows `channel` of the configured Slack `connection` for `topic`, as the seeded scope administrator. */
export function grantChannelScope(topic: string, ownerId: string, connection: string, channel: string): string {
  admitScopeAdmin(topic, ownerId);
  return run(["admin", "connector-scope", "grant", "--as", scopeAdmin, "--topic", topic, "--connection", connection, "--channel", channel]).trim();
}

/** Withdraws the active grant of `channel` (the same arguments as the grant). */
export function revokeChannelScope(topic: string, ownerId: string, connection: string, channel: string): string {
  admitScopeAdmin(topic, ownerId);
  return run(["admin", "connector-scope", "revoke", "--as", scopeAdmin, "--topic", topic, "--connection", connection, "--channel", channel]).trim();
}

/** The conversation form's section of the preview of what would be stored. */
const conversationPreviewSection = (page: Page) => page.locator('section[data-component="conversation-preview"]');
/** The conversation form's source and channel choices (the options are what the topic's grants allow). */
export const conversationSourceChoice = (registration: Locator) => registration.getByRole("combobox", { name: "Conversation source", exact: true });
export const conversationChannelChoice = (registration: Locator) => registration.getByRole("combobox", { name: "Channel", exact: true });
/** An S-05 record's conversation block: scope, counts, boundary and the fixed statement about agreement. */
export const conversationRecordSource = (record: Locator) => record.getByRole("group", { name: "Conversation source", exact: true });
/** The result line of the page's conversation registration (it stands outside the form, so it is there whether the form is open or not) and its refusal. */
export const conversationResult = (page: Page) => page.locator("#conversation-register-result");
export const conversationFailure = (page: Page) => page.locator("#conversation-register-error");
/** The recovery of a conversation registration whose answer was lost, outside the form. */
export const retryRegisteringConversation = (page: Page) => page.getByRole("button", { name: "Retry registering the conversation", exact: true });

/** Opens **Register material**, chooses **Slack conversation** and, when given, the source whose option label is `source`; returns the form. */
export async function chooseConversationSource(page: Page, source?: string): Promise<Locator> {
  const registration = await form(page, "Register material");
  await registration.getByRole("radio", { name: "Slack conversation", exact: true }).check();
  if (source !== undefined) await conversationSourceChoice(registration).selectOption({ label: source });
  return registration;
}

export type ConversationPreviewRequest = {
  topic_id: string; connection: string; channel: string; unit: { kind: "thread"; link: string } | { kind: "window"; from_utc: string; to_utc: string };
};
/** What to import: a thread by its link (or timestamp), or a UTC time window as `YYYY-MM-DD HH:MM`. */
export type SlackPreviewInput = { source: string; channel: string; title?: string } & ({ thread: string } | { from: string; to: string });

/**
 * Chooses **Slack conversation**, the source, channel and range (and **Material title** when given) and presses **Preview conversation**; returns the
 * form, the preview section and the request the browser sent with the server's answer, whatever it is.
 */
export async function slackPreview(page: Page, input: SlackPreviewInput): Promise<OnlineExchange<ConversationPreviewRequest> & { form: Locator; preview: Locator }> {
  const registration = await chooseConversationSource(page, input.source);
  await conversationChannelChoice(registration).selectOption({ label: `Channel ${input.channel}` });
  if ("thread" in input) {
    await registration.getByRole("radio", { name: "One thread", exact: true }).check();
    await registration.getByRole("textbox", { name: "Thread link", exact: true }).fill(input.thread);
  } else {
    await registration.getByRole("radio", { name: "A time window", exact: true }).check();
    await registration.getByRole("textbox", { name: "From (UTC, YYYY-MM-DD HH:MM)", exact: true }).fill(input.from);
    await registration.getByRole("textbox", { name: "To (UTC, YYYY-MM-DD HH:MM)", exact: true }).fill(input.to);
  }
  if (input.title !== undefined) await registration.getByLabel("Material title", { exact: true }).fill(input.title);
  const [{ response, text }] = await Promise.all([
    responseText(page, candidate => candidate.request().method() === "POST" && candidate.url().includes("preview_conversation")),
    registration.getByRole("button", { name: "Preview conversation", exact: true }).click(),
  ]);
  return { form: registration, preview: conversationPreviewSection(page), payload: response.request().postDataJSON(), request: response.request(), response, text };
}

/** Presses `button` under the shown conversation preview and returns the register request the browser sent and the server's answer, whatever it is. */
export async function slackRegister<P = object>(page: Page, button: "Register conversation" | "Register as unconfirmed"): Promise<OnlineExchange<P>> {
  const [{ response, text }] = await Promise.all([
    responseText(page, candidate => candidate.request().method() === "POST" && candidate.url().includes("register_conversation")),
    conversationPreviewSection(page).getByRole("button", { name: button, exact: true }).click(),
  ]);
  return { payload: response.request().postDataJSON(), request: response.request(), response, text };
}

/** After a confirmed conversation registration (`receipt` is its answer): the registration form closed and the page says so beside the records, one of which is the new material's. */
export async function slackRegistered(page: Page, receipt: { material_id: string }): Promise<void> {
  const toggle = page.locator("#register-material-toggle");
  await expect(toggle).toHaveAttribute("aria-expanded", "false");
  await expect(page.locator(`[id="${await toggle.getAttribute("aria-controls")}"]`)).toBeHidden();
  await expect(conversationResult(page)).toHaveText("Conversation registered.");
  await expect(page.locator(`[id="${recordAnchor("material", receipt.material_id)}"]`)).toBeVisible();
}

/** What a conversation server function answers `page` for `data`, sent straight to its endpoint (a value the form's choices never offer); `preview` is a preview request the app sent. */
export async function slackDirect(page: Page, preview: Request, endpoint: "preview_conversation" | "register_conversation" | "conversation_sources", data: object): Promise<{ ok: boolean; status: number; text: string }> {
  const response = await page.request.post(preview.url().replace("preview_conversation", endpoint), {
    headers: { Origin: new URL(page.url()).origin, "Content-Type": "application/json" },
    data: JSON.stringify(data),
  });
  return { ok: response.ok(), status: response.status(), text: await response.text() };
}

// Git document versions (ticket 11.8; crates/web/src/{version_diff,git_material,materials}.rs). A document registered at a branch is tracked: its
// latest version is the newest commit that changed its path, and the registrant compares it with the reviewed one from the stored texts alone.
/** Moves (or creates) `branch` of the fake repository to `sha`, as a force push does. */
export async function fakeGitBranch(repository: string, branch: string, sha: string): Promise<void> {
  await fakeGitControl("PUT", repository, `/branches/${branch.split("/").map(encodeURIComponent).join("/")}`, { sha });
}

/** Points the tag `tag` of the fake repository at `sha`. */
export async function fakeGitTag(repository: string, tag: string, sha: string): Promise<void> {
  await fakeGitControl("PUT", repository, `/tags/${tag.split("/").map(encodeURIComponent).join("/")}`, { sha });
}

/** Drops the commit `sha` as a garbage collection would; the host refuses while a branch or tag still reaches it. */
export async function fakeGitRemoveCommit(repository: string, sha: string): Promise<void> {
  await fakeGitControl("DELETE", repository, `/commits/${sha}`);
}

/** Makes the contents answer of `path` fail with `status` (`null` clears it). */
export async function fakeGitFault(repository: string, path: string, status: number | null): Promise<void> {
  const suffix = `/faults/${path.split("/").map(encodeURIComponent).join("/")}`;
  if (status === null) await fakeGitControl("DELETE", repository, suffix);
  else await fakeGitControl("PUT", repository, suffix, { status });
}

/** The members of a Git test, made for it alone, and the topic they share. */
export type GitMembers = { fixture: MembersFixture; topic: string; owner: Page; observer: Page; token: string; handles: { owner: string; observer: string } };

/**
 * Two accounts made for the test alone (a unique handle suffix, the tracer passwords): the owner (the registrant) and an observer (member), both on
 * the topic's evidence area. Their own fetch budget is the test's own: the per-member connector admission window is never spent from the shared
 * `tracer_owner`. The Git connection's token is this run's own random one (never committed); the topic allows `/docs/` of `team/handbook` and nothing else.
 */
export async function openGitMembers(browser: Browser, label: string): Promise<GitMembers> {
  const members = await openMembersFixture(browser, label);
  try {
    const { unique, tag, directory } = members;
    const handles = { owner: `gitv_owner_${tag}`, observer: `gitv_observer_${tag}` };
    const key = `${label}-${unique}`;
    const seed = JSON.parse(readFileSync(join(__dirname, "fixtures", "tracer.json"), "utf8"));
    seed.accounts = [
      { handle: handles.owner, password_env: "TRACER_OWNER_PASSWORD" },
      { handle: handles.observer, password_env: "TRACER_OBSERVER_PASSWORD" },
    ];
    seed.topics = [{
      key, owner: handles.owner, title: `${label} ${unique}`, purpose: "Follow the handbook", members: [handles.observer],
      related: [{ handle: handles.owner, reason: `Owns the handbook ${unique}` }],
    }];
    seed.data_processing.approver = handles.owner;
    seed.data_processing.approved_topics = [key];
    const path = join(directory, `${randomUUID()}.json`);
    writeFileSync(path, JSON.stringify(seed));
    const seeded = JSON.parse(run(["seed", "--fixture", path, "--json"]));
    const topic: string | undefined = seeded.topics.find((entry: { key: string }) => entry.key === key)?.topic_id;
    const ownerId: string | undefined = seeded.people.find((entry: { handle: string }) => entry.handle === handles.owner)?.account_id;
    if (!topic || !ownerId) throw new Error(`Seed CLI omitted topic ${key} or its owner`);
    const token = `ideapot-git-${randomUUID()}`;
    connectorSecret(gitSecretFile, token);
    grantGitScope(topic, ownerId, "fake-git", "team/handbook", "/docs/");
    const passwords = [process.env.TRACER_OWNER_PASSWORD, process.env.TRACER_OBSERVER_PASSWORD];
    for (const [index, handle] of [handles.owner, handles.observer].entries()) {
      const password = passwords[index];
      if (!password) throw new Error(`Set the tracer password for ${handle}`);
      await signIn(members.pages[index], handle, password);
    }
    const [owner, observer] = members.pages;
    for (const page of [owner, observer]) await openEvidence(page, topic);
    return { fixture: members, topic, owner, observer, token, handles };
  } catch (error) {
    await members.close();
    throw error;
  }
}

/** The lines of a Git record that say the reviewed commit left the tracked branch, and what stays true then. */
export const reviewedUnavailableLine = (record: Locator) => record.getByText("Reviewed version unavailable at the source", { exact: true });
export const sameTextNote = (record: Locator) => record.getByText("The tracked branch still has the same text.", { exact: true });
export const movedHint = (record: Locator) => record.getByText("If the document was moved or renamed, register it again from its new path.", { exact: true });
/** The registrant's stored copy line of a record (its digest prefix names the stored text). */
export const storedCopyLine = (record: Locator) => record.getByText(/^Stored copy SHA-256: [0-9a-f]+…$/);

// The comparison panel (`Compare with the newer version`): the stored texts of the version in use and the newer one side by side, drawn as a table
// of text, one row per line pair, the row's state as a word first.
export type VersionDiffRequest = { topic_id: string; material_id: string };
export type VersionDiffSide = { version: number | null; sha256: string; lines: number; commit?: { sha: string; committed_at_micros: number } };
export type VersionDiffAnswer = {
  reviewed: VersionDiffSide; latest: VersionDiffSide;
  comparison: { kind: "lines"; added: number; removed: number; changed: number; rows: object[] } | { kind: "too_long"; max_lines: number } | { kind: "too_different"; max_changed_lines: number };
};
/** One drawn row: its state word (`unchanged`, `changed`, `removed`, `added`) with each side's line number and text, or the folded stretch's sentence. */
export type VersionDiffRow = { state: string; left: { number: number; text: string } | null; right: { number: number; text: string } | null } | { state: "skipped"; text: string };

export const compareButton = (record: Locator) => record.getByRole("button", { name: "Compare with the newer version", exact: true });
export const versionDiff = (record: Locator) => record.getByRole("group", { name: "Comparison with the newer version", exact: true });
export const versionDiffTable = (record: Locator) => versionDiff(record).getByRole("table", { name: "Reviewed and latest versions side by side", exact: true });
export const closeComparisonButton = (record: Locator) => versionDiff(record).getByRole("button", { name: "Close the comparison", exact: true });
/** The sentence the panel shows in place of rows (stale, vanished, failed or over budget). */
export const versionDiffNotice = (record: Locator, text: string) => versionDiff(record).getByText(text, { exact: true });
export const diffSentences = {
  stale: "A newer version was found since this comparison. Compare again.",
  noNewer: "There is no newer version to compare.",
  failed: "The comparison could not be loaded. Try again.",
};

/** Presses **Compare with the newer version** in `record` and returns the request the browser sent and the server's answer, whatever it is. */
export async function compareVersions(record: Locator): Promise<OnlineExchange<VersionDiffRequest>> {
  const page = record.page();
  const [{ response, text }] = await Promise.all([
    responseText(page, candidate => candidate.request().method() === "POST" && candidate.url().includes("online_version_diff")),
    compareButton(record).click(),
  ]);
  return { payload: response.request().postDataJSON(), request: response.request(), response, text };
}

/** The rows the open comparison of `record` draws, in order. A line whose text is empty reads as `""`. */
export async function versionDiffRows(record: Locator): Promise<VersionDiffRow[]> {
  return await versionDiffTable(record).locator("tbody tr").evaluateAll(rows => rows.map(row => {
    const cells = [...row.querySelectorAll("td")];
    if (cells.length === 1) return { state: "skipped" as const, text: cells[0].textContent ?? "" };
    const line = (cell: Element) => {
      const text = cell.querySelector(".version-diff__text");
      if (!text) return null;
      return { number: Number(cell.querySelector(".version-diff__number")?.textContent), text: text.querySelector(".visually-hidden") ? "" : text.textContent ?? "" };
    };
    return { state: (cells[0].textContent ?? "").trim(), left: line(cells[1]), right: line(cells[2]) };
  }));
}

/** Whether the open comparison of `record` drew any element a text could have injected (markup or a script), instead of text only. */
export async function versionDiffDrewMarkup(record: Locator): Promise<boolean> {
  return await versionDiff(record).evaluate(panel => panel.querySelector("b, i, em, strong, script, a, img") !== null);
}

/** Marks `page` and returns a check that it was neither reloaded nor routed elsewhere since: what it shows then arrived live. */
export async function pin(page: Page): Promise<() => Promise<void>> {
  const url = page.url();
  await page.evaluate(() => { Reflect.set(window, "__pinned", true); });
  return async () => {
    expect(page.url()).toBe(url);
    expect(await page.evaluate(() => Reflect.get(window, "__pinned"))).toBe(true);
  };
}

/** Marks `page`'s document and returns a check that the document is still the same one: a router move keeps it, a document load drops it. */
export async function markDocument(page: Page): Promise<() => Promise<void>> {
  await page.evaluate(() => { Reflect.set(window, "__sameDocument", true); });
  return async () => {
    expect(await page.evaluate(() => Reflect.get(window, "__sameDocument"))).toBe(true);
  };
}

/**
 * Holds the response to the next request to `endpoint` (the server answers meanwhile) until the returned `release` is called; `release` resolves
 * with the response once the browser has it.
 */
export async function holdNextResponse(page: Page, endpoint: string): Promise<() => Promise<Response>> {
  const gate = Promise.withResolvers<void>();
  await page.route(`**/*${endpoint}*`, async route => {
    const response = await route.fetch();
    await gate.promise;
    await route.fulfill({ response });
  }, { times: 1 });
  return async () => {
    const answered = page.waitForResponse(candidate => candidate.request().method() === "POST" && candidate.url().includes(endpoint));
    gate.resolve();
    return answered;
  };
}


// Work mode (12.10): one browser choice, outside main, on every signed-in surface.
export const WORK_MODE_COOKIE = "ip_work_mode";
export const workModeFull = "Work mode: Full work";
export const workModeSimple = "Work mode: Simple view · read-only";
export const workModeSimpleNote = "Simple view is read-only: you can read, change the content view, move between topics and areas and open details. To write, state a position or raise an objection, choose “Switch to full work”.";
export const workMode = (page: Page) => page.locator("#work-mode");
export const workModeState = (page: Page) => workMode(page).locator("#work-mode-state");
export const workModeNote = (page: Page) => workMode(page).locator("#work-mode-note");
export const workModeAnnounce = (page: Page) => workMode(page).locator("#work-mode-announce");
export const workModeSwitch = (page: Page) => workMode(page).locator("#work-mode-switch");
export const workModeConfirm = (page: Page) => workMode(page).locator("#work-mode-confirm");
export const workModeStay = (page: Page) => workModeConfirm(page).getByRole("button", { name: "Stay in full work", exact: true });
export const workModeKeep = (page: Page) => workModeConfirm(page).getByRole("button", { name: "Switch and keep the input", exact: true });
export const workModeUnsent = (forms: number) => `${forms} form(s) have input you have not sent. Simple view hides them and keeps the input until you switch back to full work. It is not saved: refreshing the page, or going to another topic or the home page, loses it.`;
export const workModeUnconfirmed = (requests: number) => `${requests} sent request(s) have no confirmed result yet. You can see their result and send them again only in full work.`;

/** The confirmation's exact sentences retain their alert role, not merely their text. */
export async function expectWorkModeConfirm(page: Page, held: { unsent?: number; unconfirmed?: number }): Promise<void> {
  await expect(workModeConfirm(page)).toHaveAccessibleName("Before switching to simple view");
  for (const [id, count, sentence] of [
    ["work-mode-unsent", held.unsent, workModeUnsent],
    ["work-mode-unconfirmed", held.unconfirmed, workModeUnconfirmed],
  ] as const) {
    const line = workModeConfirm(page).locator(`#${id}`);
    if (count) {
      await expect(line).toHaveAttribute("role", "alert");
      await expect(line).toHaveText(sentence(count));
    } else await expect(line).toHaveCount(0);
  }
  await expect(workModeStay(page)).toBeFocused();
  await expect(workModeSwitch(page)).toHaveAttribute("aria-expanded", "true");
  await expect(workModeSwitch(page)).toHaveAttribute("aria-controls", "work-mode-confirm");
}

/**
 * A topic page's shell is complete: the server draws the document without the viewer's topic list and the browser
 * reads it a moment later, and only then does the shell name the topic. Until then the language form's `return_to` is
 * `/` and the work-mode control stands outside the context header (and is drawn again inside it when the list lands).
 * On a topic address this waits for the context header (`showKorean` also waits for the navigation's `return_to`, which a folded
 * navigation does not draw); on any other address the shell is already complete.
 */
export async function shellNamesTopic(page: Page): Promise<void> {
  const { pathname } = new URL(page.url());
  if (!pathname.startsWith("/topics/")) return;
  await expect(contextHeader(page)).toBeVisible();
}

/** Switches to Korean with the navigation's own control once the shell names the topic; resolves when `html` is Korean. */
export async function showKorean(page: Page): Promise<void> {
  await shellNamesTopic(page);
  const { pathname } = new URL(page.url());
  if (pathname.startsWith("/topics/")) await expect(workspaceNav(page).locator('input[name="return_to"]')).toHaveValue(pathname);
  await workspaceNav(page).getByRole("button", { name: "한국어로 보기", exact: true }).click();
  await expect(page.locator("html")).toHaveAttribute("lang", "ko");
}

/** An explicit switch, optionally resolving the required retained-input confirmation. */
export async function switchToSimpleView(page: Page, options: { held?: "keep" | "stay" } = {}): Promise<void> {
  await shellNamesTopic(page);
  await expect(workModeSwitch(page)).toHaveAccessibleName("Switch to simple view");
  await workModeSwitch(page).click();
  if (options.held) {
    await expect(workModeConfirm(page)).toBeVisible();
    await (options.held === "keep" ? workModeKeep(page) : workModeStay(page)).click();
  }
  const stays = options.held === "stay";
  await expect(workModeState(page)).toHaveText(stays ? workModeFull : workModeSimple);
  await expect(workModeConfirm(page)).toHaveCount(0);
  await expect(workModeSwitch(page)).toBeFocused();
  if (!stays) {
    await expect(workModeNote(page)).toHaveText(workModeSimpleNote);
    await expect(workModeAnnounce(page)).toHaveText(workModeSimple);
    await expect(workModeSwitch(page)).toHaveAccessibleName("Switch to full work");
    await expect(workModeSwitch(page)).toHaveAttribute("aria-describedby", "work-mode-note");
  }
}

export async function switchToFullWork(page: Page): Promise<void> {
  await expect(workModeSwitch(page)).toHaveAccessibleName("Switch to full work");
  await workModeSwitch(page).click();
  await expect(workModeState(page)).toHaveText(workModeFull);
  await expect(workModeAnnounce(page)).toHaveText(workModeFull);
  await expect(workModeConfirm(page)).toHaveCount(0);
  await expect(workModeSwitch(page)).toBeFocused();
}

export const READ_ONLY_CONTROLS: Readonly<Record<string, true>> = {
  "Switch to full work": true, "Open navigation": true, "Sign out": true, "한국어로 보기": true, "Read again": true,
  "Exploration view": true, "Official view": true, "Private questions": true, "Close private questions": true,
  "Open material": true, "Close material": true, "Try again": true, "Retry topic refresh": true, "Retry expert requests": true,
  "Download JSON": true, "Copy JSON": true, "Reload official content": true, "Retry official content": true,
};
export const isReadOnlyControl = (name: string) => Object.hasOwn(READ_ONLY_CONTROLS, name) || /^Open version [1-9]\d*$/.test(name);

/**
 * Every write control even inside CLOSED details; unlike visibility queries, this excludes only hidden/display:none ancestors.
 * Button names come from textContent, input names from their first label (or aria-label).
 */
export async function writeControls(scope: Locator): Promise<string[]> {
  const names = await scope.evaluate(root => {
    const normalize = (value: string | null | undefined) => (value ?? "").replace(/\s+/g, " ").trim();
    return [...root.querySelectorAll<HTMLElement>("button, input:not([type=hidden]), select, textarea")]
      .filter(element => {
        for (let ancestor: Element | null = element; ancestor; ancestor = ancestor.parentElement) {
          if (ancestor.hasAttribute("hidden") || getComputedStyle(ancestor).display === "none") return false;
        }
        return true;
      }).map(element => element.tagName === "BUTTON" ? normalize(element.textContent)
        : normalize((element as HTMLInputElement).labels?.[0]?.textContent ?? element.getAttribute("aria-label")));
  });
  return names.filter(name => !isReadOnlyControl(name)).sort();
}

export async function cookieOf(page: Page, name: string) {
  return (await page.context().cookies()).find(cookie => cookie.name === name);
}

/** Cookie values are deliberately tokens; specifications do not duplicate the cookie's structure. */
export async function setWorkModeCookie(page: Page, value: "full" | "simple" | "bogus"): Promise<void> {
  await page.context().addCookies([{ name: WORK_MODE_COOKIE, value, url: baseUrl }]);
}

/** Proves a write sweep sees a button, ignores hidden parents, and still sees closed-details content. */
export async function proveWriteControls(page: Page): Promise<void> {
  for (const place of ["ordinary", "hidden", "details"] as const) {
    await page.evaluate(place => {
      const parent = document.createElement(place === "details" ? "details" : "div");
      parent.id = "work-mode-test-control";
      parent.hidden = place === "hidden";
      if (place === "details") {
        const summary = document.createElement("summary");
        summary.textContent = "Planted detail";
        parent.append(summary);
      }
      const button = document.createElement("button");
      button.textContent = "Planted write";
      parent.append(button);
      document.querySelector("main")!.append(parent);
    }, place);
    try {
      await expect.poll(() => writeControls(page.locator("main"))).toEqual(place === "hidden" ? [] : ["Planted write"]);
    } finally {
      await page.locator("#work-mode-test-control").evaluate(element => element.remove());
    }
  }
}

/** The mode area is once per screen, before main, and either the last child of the header's tool bar (the bar being the header's last child) or standalone. */
export async function expectWorkModePlace(page: Page, place: "header" | "standalone"): Promise<void> {
  await expect(workMode(page)).toHaveCount(1);
  await expect.poll(() => workMode(page).evaluate(element => ({
    outsideMain: !element.closest("main"),
    beforeMain: !!(element.compareDocumentPosition(document.getElementById("main-content")!) & Node.DOCUMENT_POSITION_FOLLOWING),
    header: !!element.closest('[data-component="context-header"]'),
    last: element.parentElement?.lastElementChild === element && element.parentElement.matches('[data-component="context-header"] > .context-header__bar:last-child'),
  }))).toMatchObject({ outsideMain: true, beforeMain: true, header: place === "header", ...(place === "header" ? { last: true } : {}) });
}

/** Both widths measure the mode control and its surface; a compact layout cannot silently change mode. */
export async function workModeFloor(page: Page, scope: Locator, options: { present?: Locator[] } = {}): Promise<void> {
  const previous = page.viewportSize()!;
  const state = await workModeState(page).innerText();
  if (previous.width <= compactViewport.width) await page.setViewportSize({ width: 1440, height: 900 });
  try {
    await atBothWidths(page, scope, async () => {
      await expect(workModeState(page)).toHaveText(state);
      await expectExperienceFloor(workMode(page), { present: [workModeSwitch(page)] });
      await noHorizontalOverflow(workMode(page));
      await expectExperienceFloor(scope, options);
    });
  } finally {
    await page.setViewportSize(previous);
  }
  await expect(workModeState(page)).toHaveText(state);
}

/** The first ready document response on reload, read inside its predicate before hydration can change the DOM. */
export async function reloadWorkModeDocument(page: Page): Promise<string> {
  let html = "";
  await Promise.all([
    page.waitForResponse(async response => {
      if (!response.request().isNavigationRequest() || response.request().resourceType() !== "document" || !response.ok()) return false;
      html = await response.text();
      return true;
    }),
    page.reload(),
  ]);
  await homeReady(page);
  return html;
}

/** Router movement from a topic to home, preserving the App-level mode. */
export async function homeViaNavigation(page: Page): Promise<void> {
  const link = workspaceNav(page).getByRole("link", { name: "Home", exact: true });
  const toggle = page.getByRole("button", { name: "Open navigation", exact: true });
  if (!(await link.isVisible()) && await toggle.isVisible()) await toggle.click();
  await link.click();
  await homeReady(page);
}

// Automatic questions (14.5): the owner's explicit, private run inside the private AI panel (`propose_automatic_questions_job` starts one,
// `answer_automatic_question_job` answers the open question, `stop_automatic_questions` ends it; the first two answer a job progress stream).
// Markup contract (no uuid is in the page): a region named `Automatic questions` in the panel; its button `Start automatic questions`; per run an
// `li#automatic-run-{tail}` with `data-run-status` (the wire's snake_case status) whose text says `Asked of: You` and `Visible to: Only me`; per
// question an `li#automatic-question-{tail}` with `data-question-state` (`answered` once recorded) holding its text, reason and `Your answer: …`;
// the open question holds the answer form (textbox `Your answer`, button `Record answer`).
export type AutomaticStep = "answer_review" | "context_check" | "next_question";
export type AutomaticQuestion = { question_id: string; question: string | null; reason: string | null; answer: string | null; reused: boolean; covered_by?: ({ material: { material_id: string; version: number } } | { understanding_check: { topic_version: number } })[]; steps?: AutomaticStep[] };
export type AutomaticRun = { run_id: string; status: "generating" | "waiting_for_answer" | "exhausted" | "stopped" | "interrupted" | "completed"; topic_version: number; questions: AutomaticQuestion[]; next_check?: AutomaticStep; continued?: AutomaticStep };
/** The part of the owner's private session (`AiSessionWire`) the automatic runs add; absent for a session without a run. */
export type AutomaticSession = { session_id: string; remaining: number; automatic_runs?: AutomaticRun[] };
/** The request DTO of a start or an answer, with or without the `request` wrapper the app's job requests use. */
export type AutomaticPayload = { request?: Record<string, unknown> } & Record<string, unknown>;
export const automaticRequestOf = (payload: AutomaticPayload): Record<string, unknown> => (payload.request ?? payload) as Record<string, unknown>;

export const automaticQuestions = (page: Page) => privatePanel(page).getByRole("region", { name: "Automatic questions", exact: true });
export const startAutomaticButton = (page: Page) => automaticQuestions(page).getByRole("button", { name: "Start automatic questions", exact: true });
export const stopAutomaticButton = (page: Page) => automaticQuestions(page).getByRole("button", { name: "Stop automatic questions", exact: true });

/** Presses `Stop automatic questions` and waits for the app's own `stop_automatic_questions` request to be answered. */
export async function stopAutomatic(page: Page): Promise<void> {
  const [{ response, text }] = await Promise.all([
    responseText(page, candidate => candidate.request().method() === "POST" && candidate.url().includes("stop_automatic_questions")),
    stopAutomaticButton(page).click(),
  ]);
  expect(response.ok(), text).toBe(true);
}

// The automation limit (S-12's `Automation limit` permission-panel and S-03's automatic questions area; crates/web/src/{automation_policy,
// settings_area,automatic_questions}.rs). One read-only policy — the deployment's `IDEAPOT_QUESTION_LIMIT` as the server applies it when it opens a
// session, read by `read_automation_limit_policy` — drawn by both: S-12 as four rows (`Applies to`, `Question limit`, `Expert requests`, `Resuming`),
// S-03 as a progress line (`data-automatic-progress`), a limit line and the path to S-12's panel. `data-limit` is `set`|`unset`; `data-question-limit`
// the number, only when set. The expected value comes from the session's own `question_limit`, never from a literal.
export type AutomaticProgress = "before_start" | "in_progress" | "exhausted";
export type AutomationPolicy = { question_limit: number | null };
export const automationPanel = (page: Page) => page.locator('section#settings-automation[data-component="permission-panel"]');
export const automationLimitRow = (page: Page) => automationPanel(page).locator("#settings-automation-limit");
/** The panel's four rows' values by their labels, in the panel's order. */
export const automationRowLabels = ["Applies to", "Question limit", "Expert requests", "Resuming"] as const;
export const automaticProgressLine = (page: Page) => automaticQuestions(page).locator('[data-component="automatic-progress"]');
export const automaticLimitLine = (page: Page) => automaticQuestions(page).locator('[data-component="automatic-limit"]');
/** S-03's path to S-12's panel: a control (the address is never in the private panel's markup), found by its marker and activated by its button name. */
export const automaticSettingsLink = (page: Page) => automaticQuestions(page).locator('[data-component="automatic-settings-link"]').getByRole("button", { name: "Automation limit settings", exact: true });

/** The address of the policy read the page made (`read_automation_limit_policy`); the page must have drawn S-12 or S-03's automatic questions. */
export async function automationPolicyAddress(page: Page): Promise<string> {
  const address = await page.evaluate(() => performance.getEntriesByType("resource").map(entry => entry.name).find(name => name.includes("read_automation_limit_policy")) ?? null);
  if (!address) throw new Error(`automationPolicyAddress: ${page.url()} has made no read_automation_limit_policy request`);
  return address;
}

/** The policy read of `topic` sent at `address` as the person `page` is signed in as: the status and the body the server answered. */
export async function readAutomationPolicyAs(page: Page, address: string, topic: string): Promise<{ ok: boolean; status: number; text: string }> {
  const response = await page.request.post(address, {
    headers: { Origin: new URL(page.url()).origin, "Content-Type": "application/json" },
    data: JSON.stringify({ topic_id: topic }),
  });
  return { ok: response.ok(), status: response.status(), text: await response.text() };
}

/** Opens S-12 of `topic`, takes the policy read the screen made (its exact keys) and waits for the panel to show it. */
export async function openAutomationPolicy(page: Page, topic: string, navigate?: () => Promise<unknown>): Promise<AutomationPolicy> {
  let policy: AutomationPolicy | undefined;
  const read = page.waitForResponse(async response => {
    if (!response.url().includes("read_automation_limit_policy") || !response.ok()) return false;
    policy = await response.json().catch(() => undefined) as AutomationPolicy | undefined;
    return policy !== undefined;
  });
  await openSettings(page, topic, navigate);
  await read;
  expect(Object.keys(policy!)).toEqual(["question_limit"]);
  await expect(automationPanel(page)).toBeVisible();
  await expect(automationLimitRow(page)).toHaveAttribute("data-limit", policy!.question_limit === null ? "unset" : "set");
  return policy!;
}
export const automaticRunItem = (page: Page, run: string) => automaticQuestions(page).locator(`li[id="automatic-run-${recordTail(run)}"]`);
export const automaticRunItems = (page: Page) => automaticQuestions(page).locator('li[id^="automatic-run-"]');
export const automaticQuestionItem = (page: Page, question: string) => automaticQuestions(page).locator(`li[id="automatic-question-${recordTail(question)}"]`);
export const automaticQuestionItems = (page: Page) => automaticQuestions(page).locator('li[id^="automatic-question-"]');
/** One field of an automatic question: its `text`, `reason` or (once recorded) `answer`. */
export const automaticField = (item: Locator, field: "text" | "reason" | "answer") => item.locator(`[data-component="automatic-question-${field}"]`);
/** The answer form the open question holds. */
export const automaticAnswerForm = (item: Locator) => item.locator('[data-component="automatic-answer-form"]');
/** The line an unanswered question carries: `unresolved` while its run waits, `exhausted` once its run ended with it open. */
export const automaticOpenMark = (item: Locator, mark: "unresolved" | "exhausted") => item.locator(`[data-component="automatic-question-${mark}"]`);
/** The line a run that ran out of questions carries: the step it stopped before (`data-component="automatic-run-next-check"`). */
export const automaticNextCheck = (run: Locator) => run.locator('[data-component="automatic-run-next-check"]');
/** The line a run that took over from an earlier exhausted run carries: the step it continues at (`data-component="automatic-run-continued"`). */
export const automaticContinued = (run: Locator) => run.locator('[data-component="automatic-run-continued"]');
/** The line of a question that lists the AI steps run for it, in the order they finished (`data-component="automatic-question-steps"`); never a step's output. */
export const automaticSteps = (item: Locator) => item.locator('[data-component="automatic-question-steps"]');
/** The job progress line of the start (`automatic-questions`) or of an answer (`automatic-answer`). */
export const automaticProgress = (page: Page, base: "automatic-questions" | "automatic-answer") => progressLine(page, automaticQuestions(page), base);

/** Presses `Start automatic questions` and returns the app's own request and response (a progress stream whose body no spec reads). */
export async function startAutomatic(page: Page): Promise<{ payload: AutomaticPayload; response: Response; request: Request }> {
  const [response] = await Promise.all([
    page.waitForResponse(candidate => candidate.request().method() === "POST" && candidate.url().includes("propose_automatic_questions_job")),
    startAutomaticButton(page).click(),
  ]);
  return { payload: response.request().postDataJSON() as AutomaticPayload, response, request: response.request() };
}

/** Fills the open question's answer form and presses `Record answer`; returns the app's own request and response. */
export async function answerAutomatic(page: Page, question: string, answer: string): Promise<{ payload: AutomaticPayload; response: Response; request: Request }> {
  const answering = automaticAnswerForm(automaticQuestionItem(page, question));
  await answering.getByRole("textbox", { name: "Your answer", exact: true }).fill(answer);
  const [response] = await Promise.all([
    page.waitForResponse(candidate => candidate.request().method() === "POST" && candidate.url().includes("answer_automatic_question_job")),
    answering.getByRole("button", { name: "Record answer", exact: true }).click(),
  ]);
  return { payload: response.request().postDataJSON() as AutomaticPayload, response, request: response.request() };
}

/**
 * The session after an automatic job `response` answered: the run list shows `questions` questions in all, the balance shows `left` questions
 * and no start is under way (`jobSession`). The balance is waited on as well because a step that adds no question (an answer review that ran
 * out before the next question) changes only the balance and the run, so the question count alone could not tell the session read landed.
 */
export async function automaticSession(page: Page, response: Response, questions: number, left: number): Promise<AutomaticSession> {
  return jobSession<AutomaticSession>(page, response, async () => {
    await expect(automaticQuestionItems(page)).toHaveCount(questions);
    await expect(remaining(page)).toHaveText(`Remaining questions: ${left}`);
    await expect(startAutomaticButton(page)).not.toHaveAttribute("aria-busy", "true");
  });
}

// The epic's integration suite (14.7; epic-facilitation-initiative.spec.ts): requests that left the app, a live-proven public fence, a job stream's
// content-free frames, the automatic questions' session read and the limit screens.
/**
 * Starts collecting the origin of every request each of `pages` makes (a `data:`, `blob:` or `about:` address is no origin); the getter returns the
 * origins other than the app's own (`PLAYWRIGHT_BASE_URL`'s, as the Playwright config defaults it), one entry per origin. Call it before the first navigation.
 */
export function watchExternalRequests(pages: Page[]): () => string[] {
  const seen = new Set<string>();
  for (const page of pages) {
    page.on("request", request => {
      const address = new URL(request.url());
      if (!["data:", "blob:", "about:"].includes(address.protocol)) seen.add(address.origin);
    });
  }
  // The app's origin is the one the run was configured with, never where a page ended up.
  const own = new URL(baseUrl).origin;
  return () => [...seen].filter(origin => origin !== own);
}

/** Starts a notification stream on `page` and waits for its first frame: the stream is live, so what it has not received did not happen to it. */
export async function probeLive(page: Page): Promise<void> {
  await probe(page);
  await expect.poll(async () => (await events(page)).length).toBeGreaterThan(0);
}

/**
 * Registers a public material titled `title` through the CLI as the owner and waits until every page of `pages` has received a `material`
 * notification of `topic` that came after the call and shows the material on its evidence area: whatever was committed before it has been judged
 * for those pages, so an absence asserted after this is an absence.
 */
export async function publicFence(directory: string, topic: string, title: string, pages: Page[]): Promise<void> {
  const seen = await Promise.all(pages.map(async page => (await events(page)).length));
  register(directory, topic, title);
  for (const [index, page] of pages.entries()) {
    await expect.poll(async () => (await events(page)).slice(seen[index]).some(entry => entry.notification.kind === "material" && entry.notification.topic_id === topic)).toBe(true);
    await goToArea(page, "evidence");
    await expect(page.getByRole("heading", { name: title, exact: true })).toBeVisible();
  }
}

/**
 * The frames of a job stream that must carry no content: `stages` as progress frames in order (each exactly `elapsed_s`, `frame`, `job`,
 * `schema_version` and `stage`, whole seconds that never go back, no secret and no identifier in it) and then exactly one `Completed`, the only
 * frame holding a result. Returns the `Completed` frame.
 */
export function expectContentFreeProgress(frames: JobFrame[], job: string, stages: string[], secrets: string[]): Extract<JobFrame, { frame: "Completed" }> {
  expect(frames, JSON.stringify(frames)).toHaveLength(stages.length + 1);
  const progress = frames.slice(0, stages.length).filter((frame): frame is Extract<JobFrame, { frame: "Progress" }> => frame.frame === "Progress");
  expect(progress.map(frame => frame.stage)).toEqual(stages);
  let before = 0;
  for (const frame of progress) {
    expect(Object.keys(frame).sort()).toEqual(["elapsed_s", "frame", "job", "schema_version", "stage"]);
    expect(frame).toMatchObject({ schema_version: 1, job });
    expect(Number.isInteger(frame.elapsed_s), JSON.stringify(frame)).toBe(true);
    expect(frame.elapsed_s).toBeGreaterThanOrEqual(before);
    before = frame.elapsed_s;
    const text = JSON.stringify(frame);
    for (const secret of secrets) expect(text).not.toContain(secret);
    expect(text).not.toMatch(/[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}/i);
  }
  const completed = frames[stages.length];
  if (completed.frame !== "Completed") throw new Error(`The job stream does not end with its outcome: ${JSON.stringify(frames)}`);
  expect(Object.keys(completed).sort()).toEqual(["frame", "outcome", "schema_version"]);
  expect(completed.schema_version).toBe(1);
  return completed;
}

/** A start of automatic questions sent again as a new command: a fresh command id, the same session, wrapped as the app wrapped it. */
export function automaticAsNewCommand(payload: AutomaticPayload): AutomaticPayload {
  const next = { ...automaticRequestOf(payload), command_id: randomUUID() };
  return payload.request ? { request: next } : next;
}

/** Presses `Resume session` of the private panel and waits for the app's own `resume_topic_ai_session` request to be answered. */
export async function resumeAiSession(page: Page): Promise<void> {
  const resumed = page.waitForResponse(response => response.request().method() === "POST" && response.url().includes("resume_topic_ai_session"));
  await privatePanel(page).getByRole("button", { name: "Resume session", exact: true }).click();
  expect((await resumed).ok()).toBe(true);
}

/** What S-03 draws of the automation limit and of the automatic progress of the open topic (`_topic` names it for the caller): the same value S-12 shows, the progress state and the path to S-12's panel. */
export async function expectAutomatic(page: Page, _topic: string, progress: AutomaticProgress, limit: number): Promise<void> {
  await expect(automaticProgressLine(page)).toHaveAttribute("data-automatic-progress", progress);
  await expect(automaticLimitLine(page)).toHaveAttribute("data-limit", "set");
  await expect(automaticLimitLine(page)).toHaveAttribute("data-question-limit", String(limit));
  await expect(automaticLimitLine(page)).toHaveText(`Question limit: ${limit} per session`);
  await expect(automaticSettingsLink(page)).toBeVisible();
}

/** S-12's automation panel: its four read-only rows with the deployment's value, and nothing of anyone's session. */
export async function expectAutomationPanel(page: Page, limit: number): Promise<void> {
  const panel = automationPanel(page);
  await expect(panel.getByRole("heading", { name: "Automation limit", exact: true })).toBeVisible();
  await expect(automationLimitRow(page)).toHaveAttribute("data-question-limit", String(limit));
  await expect(automationLimitRow(page)).toHaveText(`${limit} per session`);
  await expect(permissionRow(panel, "Applies to")).toContainText("Each member's own private AI session");
  await expect(permissionRow(panel, "Expert requests")).toContainText("Included: a request to an expert spends one of the session's questions.");
  await expect(permissionRow(panel, "Resuming")).toContainText("the session's owner resumes it explicitly; nothing resumes by itself.");
  await expect(panel.locator("dt")).toHaveText([...automationRowLabels]);
  await expect(panel.locator("form, button, input, select, textarea")).toHaveCount(0);
  // No one's balance is on S-12: neither the question counter nor a spent or paused session.
  await expect(page.locator("#settings")).not.toContainText(/remaining|exhausted|paused/i);
}

/** The AI-origin lines of the claims `page` shows: one for each claim that began as an AI draft. */
export const claimAiOrigins = (page: Page) => page.locator('p[data-component="claim-ai-origin"]');

/** The `AdoptClaimDraft` command the browser sent from the claim form: the topic, a command id and the claim as the person chose it. */
export type ClaimAdoption = { command_id: string; topic_id: string; action: { AdoptClaimDraft: Record<string, unknown> & { claim: Record<string, unknown> } } };

/**
 * The person's own part of adopting a draft loaded in the claim form (`claimFormElement`): the claim body they write and the contribution form and
 * verification state they choose (the form never preselects either), then the form's own submit. Returns the app's response and the command it sent.
 */
export async function submitClaimDraft(page: Page, claim: { body: string; form: string; state: string }): Promise<{ response: Response; adoption: ClaimAdoption }> {
  const record = claimFormElement(page);
  await record.getByLabel("Claim body", { exact: true }).fill(claim.body);
  await record.getByLabel("Contribution form", { exact: true }).selectOption({ label: claim.form });
  await record.getByLabel("Verification state", { exact: true }).selectOption({ label: claim.state });
  const [{ response, text }] = await Promise.all([
    responseText(page, candidate => candidate.request().method() === "POST" && candidate.url().includes("submit_workbench")),
    record.locator("#record-claim-submit").click(),
  ]);
  expect(response.ok(), text).toBe(true);
  const sent: { request: ClaimAdoption } = response.request().postDataJSON();
  return { response, adoption: sent.request };
}

// Model data-processing approvals (S-12's `Model data processing` permission-panel; crates/web/src/{data_processing_forms,data_processing_policy,
// settings_area}.rs, crates/wire/src/data_processing.rs). One panel per topic: a nested panel for each `(provider, purpose)` key with its state,
// settings, approver, version, criteria and latest change, and — for a shared administrator who is a member only — the controls to approve,
// replace and withdraw. A change is previewed first (the approval in force and the one that would replace it, with the key's version) and the
// confirmation carries that version.
export type ApprovalCriteriaRead = { training_use_excluded: boolean | null; abuse_log_retention_accepted: boolean | null; abuse_log_note: string | null; subprocessors_reviewed_on: string | null };
export type ApprovalSettingsRead = { provider: string; purpose: string; model_id: string; store_responses: boolean; hosted_tools: string[]; criteria: ApprovalCriteriaRead };
export type ApprovalKeyRead = {
  approval: ApprovalSettingsRead; version: number; withdrawn: boolean; approver_handle: string | null; approved_at_micros: number | null;
  last_change: { kind: "approved" | "replaced" | "withdrawn"; by_handle: string | null; at_micros: number } | null;
};
export type ApprovalsRead = { keys: ApprovalKeyRead[]; can_edit: boolean };
export type ApprovalPreview = { version: number; before: ApprovalSettingsRead | null; after: ApprovalSettingsRead | null };
/** What the approval form asks: the model and the three criteria (the date is `YYYY-MM-DD`). */
export type ApprovalDraft = { model: string; note: string; reviewedOn: string };

export const approvalsPanel = (page: Page) => page.locator("section#settings-data-processing");
/** The nested panel of the topic's `index`th key (keys are ordered by provider and purpose). */
export const approvalKeyPanel = (page: Page, index = 0) => page.locator(`section#settings-data-processing-${index}`);
/** The value of row `label` in key `index`'s panel. */
export const approvalRow = (page: Page, label: string, index = 0) => permissionRow(approvalKeyPanel(page, index), label);
export const approvalButton = (page: Page, name: string) => approvalsPanel(page).getByRole("button", { name, exact: true });
/** The panel's success line: `The approval was recorded.` or `The approval was withdrawn.` */
export const approvalOutcome = (page: Page) => approvalsPanel(page).locator("#settings-data-processing-saved");
/** The panel's first row, the nested panels' controls and the sentences the specs compare. */
export const approvalWhoCanEdit = "You can approve, replace and withdraw approvals.";
export const approvalOnlyAdmins = "Only sharing administrators who are members of this topic can change approvals.";
export const approvalNone = "No model data processing is approved for this topic: nothing from it is sent to a model.";
export const approvalNoCriteria = "No criteria recorded";
export const approvalConflict = "The approval changed after this preview, so nothing was recorded. The approvals were read again: preview the change again.";
export const approvalForms = { first: "Approve model data processing for this topic", replace: "Replace the approval of this topic" } as const;
const approvalFields = {
  model: "Model", training: "The provider does not use these requests to train its models",
  abuse: "I accept that the provider keeps abuse logs for 30 days and may keep them longer for legal or harm-prevention reasons",
  note: "The legal and harm-prevention exceptions you accept, in your words", reviewed: "Date you checked the provider's subprocessor list (YYYY-MM-DD)",
} as const;

/** The form named `name` of the approvals panel, opened by the button `opener`. */
export async function openApprovalForm(page: Page, opener: string, name: string): Promise<Locator> {
  await approvalButton(page, opener).click();
  const opened = approvalsPanel(page).getByRole("form", { name, exact: true });
  await expect(opened).toBeVisible();
  return opened;
}

/** Fills `draft` into the opened approval form `target`, ticking both criteria boxes; the model is replaced only when `draft.model` is not empty. */
export async function fillApprovalForm(target: Locator, draft: ApprovalDraft): Promise<void> {
  if (draft.model !== "") await target.getByLabel(approvalFields.model, { exact: true }).fill(draft.model);
  await target.getByLabel(approvalFields.training, { exact: true }).check();
  await target.getByLabel(approvalFields.abuse, { exact: true }).check();
  await target.getByLabel(approvalFields.note, { exact: true }).fill(draft.note);
  await target.getByLabel(approvalFields.reviewed, { exact: true }).fill(draft.reviewedOn);
}

/** The approval form's fields as the specs check their problems. */
export const approvalField = (target: Locator, field: keyof typeof approvalFields) => target.getByLabel(approvalFields[field], { exact: true });

/**
 * Runs `trigger` (the form's `Preview the change`, or `Withdraw this approval`, which previews) and returns the preview the server issued, read as it
 * arrives; the panel then shows it in place of the form.
 */
export async function approvalPreview(page: Page, trigger: () => Promise<unknown>): Promise<{ request: Request; preview: ApprovalPreview }> {
  let preview: ApprovalPreview | undefined;
  const answered = page.waitForResponse(async response => {
    if (response.request().method() !== "POST" || !response.url().includes("preview_data_processing_change") || !response.ok()) return false;
    preview = await response.json().catch(() => undefined) as ApprovalPreview | undefined;
    return preview !== undefined;
  });
  await trigger();
  const response = await answered;
  await expect(approvalsPanel(page).locator('section[id$="-preview"]')).toBeVisible();
  return { request: response.request(), preview: preview! };
}

/**
 * Presses the confirmation `label` of the shown preview. Returns the write's response (its status only) once the panel read again: a recorded change
 * or a refused one both make the panel read the approvals once more.
 */
export async function confirmApproval(page: Page, label: "Confirm approval" | "Confirm withdrawal"): Promise<{ request: Request; ok: boolean }> {
  const [written] = await Promise.all([
    page.waitForResponse(response => response.request().method() === "POST" && response.url().includes("apply_data_processing_change")),
    page.waitForResponse(response => response.request().method() === "POST" && response.url().includes("read_data_processing_policy") && response.ok()),
    approvalButton(page, label).click(),
  ]);
  return { request: written.request(), ok: written.ok() };
}

/** Opens S-12 of `topic` and returns the approvals read the screen made, once the panel is drawn. */
export async function openApprovals(page: Page, topic: string): Promise<ApprovalsRead> {
  let read: ApprovalsRead | undefined;
  const answered = page.waitForResponse(async response => {
    if (response.request().method() !== "POST" || !response.url().includes("read_data_processing_policy") || !response.ok()) return false;
    read = await response.json().catch(() => undefined) as ApprovalsRead | undefined;
    return read !== undefined;
  });
  await page.goto(routes.sharingSettings(topic));
  await answered;
  await readySettings(page);
  await expect(approvalsPanel(page)).toBeVisible();
  return read!;
}

/** The preview of the change the open editor shows, and its two sides: the approval in force (or that none is) and what the change would leave. */
export const approvalPreviewSection = (page: Page) => approvalsPanel(page).locator('section[id$="-preview"]');
export const approvalBefore = (page: Page) => approvalPreviewSection(page).locator('[id$="-before"]');
export const approvalAfter = (page: Page) => approvalPreviewSection(page).locator('[id$="-after"]');

/** The address of an approvals server function: the page must have read its approvals once (S-12 drawn). */
async function approvalAddress(page: Page, endpoint: "read_data_processing_policy" | "preview_data_processing_change" | "apply_data_processing_change"): Promise<string> {
  const address = await page.evaluate(() => performance.getEntriesByType("resource").map(entry => entry.name).find(name => name.includes("read_data_processing_policy")) ?? null);
  if (!address) throw new Error(`approvalAddress: ${page.url()} has made no read_data_processing_policy request`);
  return address.replace("read_data_processing_policy", endpoint);
}

/** `body` posted to an approvals server function as the person `page` is signed in as (at the address `addressFrom` drew S-12 with): the status and the text the server answered. */
export async function approvalDirect(
  page: Page, endpoint: "read_data_processing_policy" | "preview_data_processing_change" | "apply_data_processing_change", body: unknown, addressFrom: Page = page,
): Promise<{ ok: boolean; status: number; text: string }> {
  const response = await page.request.post(await approvalAddress(addressFrom, endpoint), {
    headers: { Origin: new URL(page.url()).origin, "Content-Type": "application/json" },
    data: JSON.stringify(body),
  });
  return { ok: response.ok(), status: response.status(), text: await response.text() };
}

/** Designates (or removes) `account` as a shared administrator through the trusted CLI, `by` naming the operator. */
export function setSharingAdmin(by: string, account: string, designated: boolean): void {
  run(["admin", "sharing", "admin", designated ? "add" : "remove", "--as", by, "--account", account]);
}

/** Withdraws the topic's approval of the deployment's provider through the trusted CLI (the way a spec makes a withdrawn key without the panel). */
export function revokeApprovalCli(revoker: string, topic: string): string {
  return run(["admin", "data-processing", "revoke", "--revoker-id", revoker, "--provider", "openai", "--purpose", "demo", "--topic-id", topic]);
}

/** Asks `question` privately on `topic` and expects the model call to be refused: `Denied`, the sentence says AI is not available and no question was used. */
export async function askDenied(page: Page, topic: string, question: string): Promise<void> {
  await openEvidence(page, topic);
  await openSession(page, "always");
  const before = await remaining(page).innerText();
  await expect(askButton(page)).toBeEnabled();
  await questionInput(page).fill(question);
  const pending = page.waitForResponse(response => response.request().method() === "POST" && response.url().includes("ask_topic_ai"));
  await askButton(page).click();
  expect(await askRefusal(page, await pending)).toBe("Denied");
  await expect(privatePanel(page).getByRole("alert")).toHaveText("Not asked: AI is not available for this topic. No question was used.");
  await expect(remaining(page)).toHaveText(before);
}

// Sharing online material (S-04 preview of a connector material and the recipient's stored copy; crates/web/src/{materials,sharing_preview}.rs). The
// registrant gives the members they choose the stored copy only: the preview names the closed source boundary and asks for the copy confirmation,
// and the recipient reads the copy with its boundary row and a note, never the source.
/** The closed boundary labels of the two implemented source boundaries. */
export const publicWebBoundary = "Public web";
export const connectionInternalBoundary = "Connection-internal document";
/** The preview's `Source boundary` section (present only while a preview holds an online material) and its fixed sentences. */
export const sharingBoundary = (preview: Locator) => preview.getByRole("region", { name: "Source boundary", exact: true });
export const sharingBoundaryLine = (title: string, boundary: string) => `“${title}” comes from this source boundary: ${boundary}.`;
export const boundaryNoAccess = "The members you choose will see the stored copy and its source address. Sharing it does not give them access to the original, and the copy does not follow later changes at the source.";
export const boundaryNoOnward = "Sharing inside this topic never allows sending this material, or anything that cites it, to an AI provider or handing it off outside the topic.";
export const boundaryPrivateWarning = "Warning: the source is not public. Make sure the members you choose may read this content; IdeaPot cannot check their access at the source.";
/** The warning (an alert) of a source that is not public. */
export const boundaryWarning = (preview: Locator) => sharingBoundary(preview).getByRole("alert").filter({ hasText: boundaryPrivateWarning });
/** The copy confirmation (the `Confirm the copy` group's checkbox) and the line that says `Share` waits for it. */
export const copyAcknowledgement = "I am giving the members I choose a copy of this material. They do not get access to its source.";
export const copyConfirmation = (preview: Locator) => sharingBoundary(preview).getByRole("group", { name: "Confirm the copy", exact: true }).getByRole("checkbox", { name: copyAcknowledgement, exact: true });
export const copyConfirmationNeeded = "Confirm that you are giving a copy of this material before you share it.";
/** The recipient's note under a shared online material. */
export const storedCopyNote = "This is a stored copy of online material. It does not give you access to the original, and it is never sent to an AI provider or handed off outside the topic.";
/** The note a viewer who can read an online material sees on a claim or concept source that cites it. */
export const citesOnlineNote = "This cites online material, so it is never sent to the AI or handed off outside the topic.";
/** A material record's own `Share` (offered only for a fetched, in-scope material its registrant owns) and the preview's `Share`. */
export const materialShareButton = (record: Locator) => record.getByRole("button", { name: "Share", exact: true });
export const confirmShareButton = (preview: Locator) => preview.getByRole("button", { name: "Share", exact: true });
/** The recipient's `Shared with you` list, a shared material's heading in it and its sentence while nothing is shared. */
export const receivedShares = (page: Page) => page.getByRole("region", { name: "Shared with you", exact: true });
export const receivedMaterialHeading = (scope: Scope, sharer: string) => scope.getByRole("heading", { name: `Material shared by ${sharer}`, exact: true });
export const nothingShared = "Nothing has been shared with you in this topic.";

/** Presses a material record's `Share` and returns the preview it opens (read once a recipient is chosen). */
export async function openMaterialShare(page: Page, record: Locator): Promise<Locator> {
  await materialShareButton(record).click();
  const preview = sharingPreview(page);
  await expect(preview.getByRole("heading", { name: "Review before sharing", exact: true })).toBeVisible();
  return preview;
}

/**
 * Checks exactly the `chosen` members among the `candidates` the open preview offers. When that changes the selection, it then waits until
 * the preview applies a ready read of exactly that set (reads are matched by the recipients they name; the preview's `data-reflected-cursor`
 * picks which of them it applied, as a live frame can make it apply a newer read than the first one that arrived), so a confirmation made
 * afterwards is made on, and judged against, a read for this set. A selection that already matches starts no read and waits for none.
 */
export async function chooseShareRecipients(page: Page, candidates: string[], chosen: string[]): Promise<void> {
  const preview = sharingPreview(page);
  await expect(permissionPanel(preview)).toBeVisible();
  const boxes: { handle: string; box: Locator }[] = [];
  for (const handle of candidates) {
    const box = preview.getByRole("checkbox", { name: handle, exact: true });
    if (await box.count()) boxes.push({ handle, box });
  }
  let changes = false;
  for (const { handle, box } of boxes) if ((await box.isChecked()) !== chosen.includes(handle)) changes = true;
  const wanted = JSON.stringify([...chosen].sort());
  const choose = async () => {
    for (const { handle, box } of boxes) await box.setChecked(chosen.includes(handle));
    for (const handle of chosen) await expect(preview.getByRole("checkbox", { name: handle, exact: true })).toBeChecked();
  };
  if (!changes) return choose();
  await appliedAfter<{ recipients: { handle: string }[] }>(
    page, preview, "preview_sharing_reflected", choose, "root",
    value => JSON.stringify(value.recipients.map(recipient => recipient.handle).sort()) === wanted,
  );
}

/** Presses the open preview's `Share` (which must be usable) and requires the commit to be accepted; returns the request the browser sent. */
export async function confirmMaterialShare(page: Page): Promise<Request> {
  const preview = sharingPreview(page);
  const share = confirmShareButton(preview);
  await expect(share).not.toHaveAttribute("aria-disabled");
  const pending = page.waitForResponse(response => response.request().method() === "POST" && response.url().includes("share_selected_items"));
  await share.click();
  const response = await pending;
  expect(response.ok()).toBe(true);
  await expect(sharingOutcome(page).and(page.getByRole("status"))).toHaveText("Shared.");
  await expect(preview).toHaveCount(0);
  return response.request();
}

/**
 * Presses the open preview's `Share` but aborts the commit before it reaches the server (nothing is recorded); returns the request and the
 * exact body the browser sent, to be sent again later with `replayText`.
 */
export async function holdShareCommit(page: Page): Promise<{ request: Request; body: string }> {
  const sentBody = await failNextRequest(page, "share_selected_items");
  const sent = page.waitForRequest(request => request.method() === "POST" && request.url().includes("share_selected_items"));
  await confirmShareButton(sharingPreview(page)).click();
  const request = await sent;
  return { request, body: sentBody() };
}

/** Stops the share whose entry in the member's own shares holds `text` and names `recipient`, confirming the stop. */
export async function stopSharingTo(page: Page, text: string, recipient: string): Promise<void> {
  await openPrivatePanel(page);
  const own = privatePanel(page).getByRole("region", { name: "Your shares", exact: true });
  const record = own.getByRole("listitem").filter({ hasText: text }).filter({ hasText: recipient });
  await record.getByRole("button", { name: "Stop sharing", exact: true }).click();
  await expect(own).toContainText("Content already read is not recalled.");
  await own.getByRole("button", { name: "Confirm stop sharing", exact: true }).click();
  await expect(page.getByRole("status").filter({ hasText: /^Sharing stopped\.$/ })).toBeVisible();
  await expect(record).toHaveCount(0);
}

/** The text of the understanding area's collapsed shared-stances list (hidden text, which `innerText` leaves out), for before/after comparisons. */
export async function sharedStancesText(page: Page): Promise<Array<string | null>> {
  return understanding(page).locator("details#shared-stances").evaluateAll(lists => lists.map(list => list.textContent));
}
