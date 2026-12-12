import { mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { randomUUID } from "node:crypto";
import { expect, test } from "@playwright/test";
import type { Browser, BrowserContext, Page } from "@playwright/test";
import {
  areaRoot, contextSummary, expandEverything, formOpener, homeReady, hydrated, ready, readyArtifacts, readyClientRelay, readyConcepts, readyDecision, readyHandoff, readyImpact, readyOverview,
  readyUnderstanding, routes, run, sharingPanel, signIn, skipLink, workModeSimple, workModeSwitch,
} from "./support";
import {
  attachHumanPending, attachKnownGap, headingProblems, koreanPresence, liveChangeProblems, liveRegionProblems, missingExpected, readFocusCover, readHeadings, readTabStop,
  readTextNodes, recordLiveText, recordedLiveText, walkTab,
} from "./structural";
import type { Reading, Region } from "./structural";

// 12.32: automated STRUCTURAL checks of the experience gate's blind spots, each with a planted failure that the same check must catch while the
// real screens pass: Tab order against the visual order at 720..1391px with the private panel open, a focused control covered while the content
// scrolls, the heading tree in loaded and expanded states in English and Korean, live-region state, and Korean sentence presence.
// Real screen-reader speech, the meaning of Korean sentences and the SM-C2 confirmation by the affected people are NOT judged here: the last test
// attaches them as `human-pending` entries (the experience report lists them under "Human confirmation pending (not passed)").
const ownerPassword = process.env.TRACER_OWNER_PASSWORD;
const observerPassword = process.env.TRACER_OBSERVER_PASSWORD;
if (!process.env.IDEAPOT_CLI || !ownerPassword || !observerPassword) throw new Error("Set IDEAPOT_CLI and both TRACER account passwords");

type Locale = "en" | "ko";
type Viewport = { width: number; height: number };

const TOGGLE = "#nav-toggle";
const NAV = "#workspace-nav";
const PANEL_TOGGLE = "#private-facilitator-toggle";
const PANEL = "#private-facilitator";
const WORK_MODE_STATUS = "#work-mode-announce";
const ATTENTION_STATUS = "#attention-announcement";

type Seeded = { topic: string; ownerHandle: string; observerHandle: string; tag: string };

/** A topic owned by an account made for this test alone (own handle, the tracer owner password), so no other spec's lists see it. */
function seedTopic(directory: string, label: string): Seeded {
  const unique = randomUUID();
  const tag = unique.slice(0, 8);
  const ownerHandle = `structural_owner_${tag}`;
  const observerHandle = `structural_observer_${tag}`;
  const key = `structural-${label}-${unique}`;
  const fixture = JSON.parse(readFileSync(join(__dirname, "fixtures", "tracer.json"), "utf8"));
  fixture.accounts = [{ handle: ownerHandle, password_env: "TRACER_OWNER_PASSWORD" }, { handle: observerHandle, password_env: "TRACER_OBSERVER_PASSWORD" }];
  fixture.topics = [{
    key, owner: ownerHandle, title: `Structural ${label} ${unique}`, purpose: `Structural evidence ${unique}`, members: [observerHandle],
    related: [{ handle: ownerHandle, reason: `Owns the pilot ${unique}` }, { handle: observerHandle, reason: `Reviews the pilot ${unique}` }],
  }];
  fixture.data_processing.approver = ownerHandle;
  fixture.data_processing.approved_topics = [key];
  const path = join(directory, `${randomUUID()}.json`);
  writeFileSync(path, JSON.stringify(fixture));
  const seeded = JSON.parse(run(["seed", "--fixture", path, "--json"]));
  const topic: string | undefined = seeded.topics.find((entry: { key: string }) => entry.key === key)?.topic_id;
  if (!topic) throw new Error(`Seed CLI omitted topic ${key}`);
  return { topic, ownerHandle, observerHandle, tag };
}

/** Signs the topic's owner in at `viewport`; Korean sets the display-language cookie. The context is closed by the caller's `finally`. */
async function visit(browser: Browser, contexts: BrowserContext[], seeded: Seeded, locale: Locale, viewport: Viewport): Promise<Page> {
  // A dedicated browser does not get the project's context defaults, so they are mirrored here.
  const { baseURL, locale: defaultLocale } = test.info().project.use;
  const context = await browser.newContext({ viewport, baseURL, locale: defaultLocale });
  contexts.push(context);
  const page = await context.newPage();
  await signIn(page, seeded.ownerHandle, ownerPassword!);
  if (locale === "ko") await context.addCookies([{ name: "ip_locale", value: "ko", url: new URL(page.url()).origin }]);
  return page;
}

async function cleanUp(contexts: BrowserContext[], directory: string): Promise<void> {
  for (const context of contexts) await context.close();
  rmSync(directory, { recursive: true, force: true });
}

/** The private panel opened from the header: toggle expanded and the panel shown. */
async function openPanel(page: Page): Promise<void> {
  const toggle = page.locator(PANEL_TOGGLE);
  await expect(toggle).toHaveAttribute("aria-expanded", "false");
  await toggle.click();
  await expect(toggle).toHaveAttribute("aria-expanded", "true");
  await expect(page.locator(PANEL)).toBeVisible();
  // The product moves the focus to the panel's heading once it is open; a Tab walk must not start before that move or it jumps into the panel mid-walk.
  await expect(page.locator("#private-ai-heading")).toBeFocused();
}

/** No stop has a problem, and each region in `minimum` has at least that many stops (so an empty traversal cannot pass). */
function expectOrdered(readings: Reading[], at: string, minimum: Partial<Record<Region, number>>): void {
  const stops = readings.map(reading => `${reading.region}:${reading.label}`).join(" | ");
  expect(readings.flatMap(reading => (reading.problem ? [reading.problem] : [])), `${at}: Tab order against the visual order; stops ${stops}`).toEqual([]);
  for (const [region, count] of Object.entries(minimum)) {
    expect(readings.filter(reading => reading.region === region).length, `${at}: stops in ${region}; stops ${stops}`).toBeGreaterThanOrEqual(count);
  }
}

/** Opens the folded navigation from its toggle by keyboard and Tabs through the navigation's stops (until the focus leaves it). */
async function walkNavigation(page: Page): Promise<Reading[]> {
  const toggle = page.locator(TOGGLE);
  await expect(toggle).toBeVisible();
  await expect(toggle).toHaveAttribute("aria-expanded", "false");
  await toggle.focus();
  await page.keyboard.press("Enter");
  await expect(toggle).toHaveAttribute("aria-expanded", "true");
  await expect(page.locator(`${NAV} a[href]`).first()).toBeFocused();
  try {
    return await walkTab(page, readTabStop, { until: reading => reading.region !== "nav" });
  } finally {
    await toggle.click();
    await expect(toggle).toHaveAttribute("aria-expanded", "false");
  }
}

/** Adds `css` as a throwaway style of the page and removes it again after `body`. */
async function withPlantedStyle(page: Page, css: string, body: () => Promise<void>): Promise<void> {
  const style = await page.addStyleTag({ content: css });
  try {
    await body();
  } finally {
    await style.evaluate(element => (element as Element).remove());
  }
}

test("Tab order follows the visual reading order at 720 to 1391px with the private panel open, and a planted reorder is caught", async ({ browser }) => {
  test.setTimeout(240_000);
  const directory = mkdtempSync(join(tmpdir(), "ideapot-structural-order-"));
  const contexts: BrowserContext[] = [];
  try {
    const seeded = seedTopic(directory, "order");
    const page = await visit(browser, contexts, seeded, "en", { width: 1280, height: 900 });
    // The evidence area: its openers are real tabbable controls (a fresh overview has none of its own).
    await page.goto(routes.evidence(seeded.topic));
    await ready(page);
    await expect(formOpener(areaRoot(page, "evidence"), "Record claim")).toBeVisible();
    await openPanel(page);

    for (const width of [720, 1000, 1280, 1391]) {
      await page.setViewportSize({ width, height: 900 });
      const at = `${width}px, panel open`;
      // The toggle, the header's controls, the main area and the panel, with the navigation folded behind the toggle.
      expectOrdered(await walkTab(page, readTabStop, { fromStart: true, last: "panel" }), at, { top: 2, area: 2, panel: 2 });
      // The folded navigation, opened by keyboard.
      expectOrdered(await walkNavigation(page), `${at}, navigation open`, { nav: 3 });
    }

    // Planted: the grid placement of the toggle and the header is swapped, so the toggle (first in the DOM and the Tab order) is drawn after the header.
    await page.setViewportSize({ width: 1000, height: 900 });
    await withPlantedStyle(page, `
      .app-frame--assistant-open .app-content > .nav-toggle { grid-column: 2 !important; }
      .app-frame--assistant-open .app-content > .context-header { grid-column: 1 !important; }
    `, async () => {
      const stops = await walkTab(page, readTabStop, { fromStart: true, last: "panel" });
      expect(stops.filter(stop => stop.region === "top" && stop.problem), "the swapped header and toggle are caught").not.toHaveLength(0);
    });
    // Planted: the navigation's lists are drawn bottom to top while the DOM and Tab order stay.
    await withPlantedStyle(page, `${NAV} ul, ${NAV} ol { display: flex !important; flex-direction: column-reverse !important; }`, async () => {
      const stops = await walkNavigation(page);
      expect(stops.filter(stop => stop.region === "nav" && stop.problem), "the reversed navigation is caught").not.toHaveLength(0);
    });
    // Planted: the whole private panel is drawn ahead of the area (CSS `order`) beside it (1280px) and stacked above it (720px) while the DOM and
    // Tab order stay: every within-region comparison stays green, only the order of the regions' entries shows it.
    for (const width of [1280, 720]) {
      await page.setViewportSize({ width, height: 900 });
      await withPlantedStyle(page, "#private-facilitator { order: -1 !important; }", async () => {
        const stops = await walkTab(page, readTabStop, { fromStart: true, last: "panel" });
        const detail = stops.map(stop => `${stop.region}:${stop.label}@${stop.at}${stop.problem ? ` [${stop.problem}]` : ""}`).join(" | ");
        expect(stops.flatMap(stop => (stop.problem ? [stop.problem] : [])).join("; "), `${width}px: the panel drawn before the area is caught; stops ${detail}`).toMatch(/region order: the first stop of panel/);
      });
    }
    // The planted styles are gone: the real screen passes again.
    await page.setViewportSize({ width: 1000, height: 900 });
    expectOrdered(await walkTab(page, readTabStop, { fromStart: true, last: "panel" }), "after the planted faults", { top: 2, area: 2, panel: 2 });
  } finally {
    await cleanUp(contexts, directory);
  }
});

test("the focused control is not covered while the content scrolls at 320, 390, 719 and 1280px, and a planted cover is caught", async ({ browser }) => {
  test.setTimeout(240_000);
  const directory = mkdtempSync(join(tmpdir(), "ideapot-structural-cover-"));
  const contexts: BrowserContext[] = [];
  try {
    const seeded = seedTopic(directory, "cover");
    const page = await visit(browser, contexts, seeded, "en", { width: 1280, height: 900 });
    const areas = [
      { name: "evidence", path: routes.evidence, ready: ready },
      { name: "decision", path: routes.decision, ready: readyDecision },
    ];
    const sizes: Viewport[] = [{ width: 320, height: 568 }, { width: 390, height: 844 }, { width: 719, height: 900 }, { width: 1280, height: 900 }];
    const expectUncovered = async (at: string, scrollExpected: boolean) => {
      const stops = await walkTab(page, readFocusCover, { focus: skipLink(page), max: 200 });
      const stopsText = stops.map(stop => `${stop.region}:${stop.label}`).join(" | ");
      expect(stops.length, `${at}: Tab reached controls; stops ${stopsText}`).toBeGreaterThan(5);
      for (const [region, count] of Object.entries({ top: 1, area: 2 })) {
        expect(stops.filter(stop => stop.region === region).length, `${at}: stops in ${region}; stops ${stopsText}`).toBeGreaterThanOrEqual(count);
      }
      expect(stops.flatMap(stop => (stop.problem ? [stop.problem] : [])), `${at}: a focused control is covered`).toEqual([]);
      if (scrollExpected) {
        // Where the content must scroll (a 320x568 window) the hit tests are only meaningful if the walk really moved a scroll owner.
        const offsets = stops.map(stop => stop.scroll ?? 0);
        expect(Math.max(...offsets) - Math.min(...offsets), `${at}: a scroll owner moved during the walk`).toBeGreaterThan(0);
      }
    };
    for (const size of sizes) {
      await page.setViewportSize(size);
      for (const area of areas) {
        await page.goto(area.path(seeded.topic));
        await area.ready(page);
        await expectUncovered(`${size.width}px ${area.name}`, size.width === 320);
      }
    }
    // The open panel adds its own scroll box beside (1280px) or below (719px) the area.
    for (const size of [sizes[2], sizes[3]]) {
      await page.setViewportSize(size);
      await page.goto(routes.evidence(seeded.topic));
      await ready(page);
      // The area's content is read asynchronously: its openers must be shown before the panel opens and the walk starts.
      await expect(formOpener(areaRoot(page, "evidence"), "Record claim")).toBeVisible();
      await openPanel(page);
      const column = page.locator(".screen-column");
      const tabbable = (await column.getByRole("button").count()) + (await column.getByRole("link").count());
      expect(tabbable, `${size.width}px evidence: controls inside the area before the walk`).toBeGreaterThan(1);
      await expectUncovered(`${size.width}px evidence, panel open`, false);
    }

    // Planted: a fixed element over the whole window, above everything; the very first stop is covered.
    await page.setViewportSize(sizes[1]);
    await page.goto(routes.topic(seeded.topic));
    await readyOverview(page);
    await page.evaluate(() => {
      const cover = document.createElement("div");
      cover.id = "structural-planted-cover";
      cover.style.cssText = "position: fixed; inset: 0; z-index: 2147483647;";
      document.body.append(cover);
    });
    const covered = await walkTab(page, readFocusCover, { focus: skipLink(page), until: stop => stop.problem !== null });
    expect(covered.at(-1)?.problem, "the planted cover is caught").toMatch(/structural-planted-cover covers its visible centre/);

    // Planted: a label over the whole window that names ANOTHER control. A hit inside a label passes only when that label names the focused
    // control, so the first stop is covered even though the label is "a label".
    await page.goto(routes.topic(seeded.topic));
    await readyOverview(page);
    await page.evaluate(() => {
      document.body.insertAdjacentHTML("beforeend",
        '<input id="structural-planted-other-input" style="position: fixed; top: 0; left: 0; width: 4px; height: 4px;" tabindex="-1">'
        + '<label id="structural-planted-label" for="structural-planted-other-input" style="position: fixed; inset: 0; z-index: 2147483647;"></label>');
    });
    const labelled = await walkTab(page, readFocusCover, { focus: skipLink(page), until: stop => stop.problem !== null });
    expect(labelled.at(-1)?.problem, "a label naming another control is caught").toMatch(/label#structural-planted-label covers its visible centre/);

    // Planted: nothing at the visible centre answers the hit test (every element ignores the pointer). The result is a blocking problem, never a pass.
    await page.goto(routes.topic(seeded.topic));
    await readyOverview(page);
    await page.evaluate(() => {
      const style = document.createElement("style");
      style.textContent = "html, body, body * { pointer-events: none !important; }";
      document.head.append(style);
    });
    const unanswered = await walkTab(page, readFocusCover, { focus: skipLink(page), until: stop => stop.problem !== null });
    expect(unanswered.at(-1)?.problem, "a visible centre nothing answers is caught").toMatch(/covers its visible centre/);
  } finally {
    await cleanUp(contexts, directory);
  }
});

/** The settings screen is loaded: its area root is hydrated and the sharing panel (by id) is shown; no language-dependent name is used. */
async function settingsLoaded(page: Page): Promise<void> {
  await hydrated(areaRoot(page, "settings"));
  await expect(sharingPanel(page)).toBeVisible();
}

type HeadingScreen = { name: string; path: (topic: string) => string; ready: (page: Page) => Promise<unknown> };
const headingScreens: HeadingScreen[] = [
  { name: "home", path: () => routes.home(), ready: homeReady },
  { name: "overview", path: routes.topic, ready: readyOverview },
  { name: "evidence", path: routes.evidence, ready: ready },
  { name: "understanding", path: routes.understanding, ready: readyUnderstanding },
  { name: "decision", path: routes.decision, ready: readyDecision },
  { name: "concepts", path: routes.concepts, ready: readyConcepts },
  { name: "impact", path: routes.impact, ready: readyImpact },
  { name: "artifacts", path: routes.artifacts, ready: readyArtifacts },
  { name: "client relay", path: routes.clientRelay, ready: readyClientRelay },
  { name: "handoff", path: routes.handoff, ready: readyHandoff },
  // Locale-neutral readiness (the area's hydration marker and the sharing panel's id), so the settings screen is read in Korean too.
  { name: "settings", path: routes.sharingSettings, ready: settingsLoaded },
];

/** The heading tree of every main screen when loaded and when everything is expanded (every disclosure open, the private panel open). */
async function expectHeadingTrees(page: Page, topic: string, locale: Locale): Promise<void> {
  for (const screen of headingScreens) {
    await page.goto(screen.path(topic));
    await screen.ready(page);
    await expect(page.locator("html")).toHaveAttribute("lang", locale);
    expect(headingProblems(await readHeadings(page)), `${locale} ${screen.name}, loaded`).toEqual([]);
    await expandEverything(page.getByRole("main"));
    const toggle = page.locator(PANEL_TOGGLE);
    if (await toggle.count() && (await toggle.getAttribute("aria-expanded")) === "false") await openPanel(page);
    expect(headingProblems(await readHeadings(page)), `${locale} ${screen.name}, expanded`).toEqual([]);
  }
}

test("the heading tree has one h1 and no skipped level on the main screens, loaded and expanded, in English; planted faults are caught", async ({ browser }) => {
  test.setTimeout(240_000);
  const directory = mkdtempSync(join(tmpdir(), "ideapot-structural-headings-en-"));
  const contexts: BrowserContext[] = [];
  try {
    const seeded = seedTopic(directory, "headings-en");
    const page = await visit(browser, contexts, seeded, "en", { width: 1280, height: 900 });
    await expectHeadingTrees(page, seeded.topic, "en");

    // Planted: an h3 right after the h1 (h1 to h3), then a second h1. The page is the last screen read above.
    await page.evaluate(() => document.querySelector("h1")!.insertAdjacentHTML("afterend", "<h3>Planted skip</h3>"));
    expect(headingProblems(await readHeadings(page)).join("; "), "the planted h1 to h3 skip is caught").toMatch(/h1 to h3 skips a level at "Planted skip"/);
    await page.evaluate(() => document.body.insertAdjacentHTML("beforeend", "<h1>Planted second</h1>"));
    expect(headingProblems(await readHeadings(page)).join("; "), "the planted second h1 is caught").toMatch(/expected exactly one h1, found 2/);
  } finally {
    await cleanUp(contexts, directory);
  }
});

test("the heading tree has one h1 and no skipped level on the main screens, loaded and expanded, in Korean", async ({ browser }) => {
  test.setTimeout(240_000);
  const directory = mkdtempSync(join(tmpdir(), "ideapot-structural-headings-ko-"));
  const contexts: BrowserContext[] = [];
  try {
    const seeded = seedTopic(directory, "headings-ko");
    const page = await visit(browser, contexts, seeded, "ko", { width: 1280, height: 900 });
    await expectHeadingTrees(page, seeded.topic, "ko");
  } finally {
    await cleanUp(contexts, directory);
  }
});

test("the work-mode status and the attention announcement are live regions that exist, start as they stand and change once on an action; planted faults are caught", async ({ browser }) => {
  test.setTimeout(240_000);
  const directory = mkdtempSync(join(tmpdir(), "ideapot-structural-live-"));
  const contexts: BrowserContext[] = [];
  try {
    const seeded = seedTopic(directory, "live");
    const page = await visit(browser, contexts, seeded, "en", { width: 1280, height: 900 });
    await page.goto(routes.topic(seeded.topic));
    await readyOverview(page);

    // 1. The work-mode switch: its status starts empty and says the new mode once. The attention announcement is NOT an echo of it.
    for (const selector of [WORK_MODE_STATUS, ATTENTION_STATUS]) {
      expect(await liveRegionProblems(page, selector), `${selector} exists as a live region`).toEqual([]);
      await recordLiveText(page, selector);
    }
    await workModeSwitch(page).click();
    await expect(page.locator(WORK_MODE_STATUS)).toHaveText(workModeSimple);
    expect(await recordedLiveText(page, WORK_MODE_STATUS), "the work-mode status changes once, from empty").toEqual(["", workModeSimple]);
    expect(await recordedLiveText(page, ATTENTION_STATUS), "the work-mode switch is not echoed in the attention announcement").toEqual([""]);
    expect(await liveRegionProblems(page, WORK_MODE_STATUS), "the work-mode status is still a live region after the change").toEqual([]);
    await workModeSwitch(page).click();
    await expect(page.locator(WORK_MODE_STATUS)).toHaveText("Work mode: Full work");

    // 2. The attention announcement: present, live (effective polite) and empty after the work-mode round trip. The announcement itself needs a
    // real attention item raised by another member under an immediate delivery setting; that flow (and its exact text) is covered end to end by
    // attention-list.spec.ts and attention-surfaces.spec.ts, so it is not re-triggered here.
    expect(await recordedLiveText(page, ATTENTION_STATUS), "the attention announcement is still empty").toEqual([""]);
    expect(await liveRegionProblems(page, ATTENTION_STATUS), "the attention announcement is still a live region").toEqual([]);
    await expect(page.locator(ATTENTION_STATUS)).toHaveAttribute("aria-live", "polite");
    test.info().annotations.push({ type: "live-announcement-trigger", description: "covered by attention-list.spec.ts and attention-surfaces.spec.ts" });

    // Planted: a region that changes twice is not "once".
    await page.evaluate(() => document.body.insertAdjacentHTML("beforeend", '<p id="structural-planted-live" role="status"></p>'));
    await recordLiveText(page, "#structural-planted-live");
    // Two separate page calls: the observer reports each change on its own.
    for (const text of ["one", "two"]) await page.evaluate(text => { document.querySelector("#structural-planted-live")!.textContent = text; }, text);
    expect(liveChangeProblems(await recordedLiveText(page, "#structural-planted-live"), "", 1), "a region changing twice is caught").not.toEqual([]);

    // Planted: the real status region hidden, then aria-hidden, then removed.
    const status = page.locator(WORK_MODE_STATUS);
    await status.evaluate(element => element.setAttribute("hidden", ""));
    expect((await liveRegionProblems(page, WORK_MODE_STATUS)).join("; "), "a hidden region is caught").toMatch(/hidden/);
    await status.evaluate(element => { element.removeAttribute("hidden"); element.setAttribute("aria-live", "off"); });
    expect((await liveRegionProblems(page, WORK_MODE_STATUS)).join("; "), "role=status with aria-live=off is caught").toMatch(/effective off/);
    await status.evaluate(element => element.removeAttribute("aria-live"));
    await status.evaluate(element => { element.removeAttribute("hidden"); element.setAttribute("aria-hidden", "true"); });
    expect((await liveRegionProblems(page, WORK_MODE_STATUS)).join("; "), "an aria-hidden region is caught").toMatch(/aria-hidden/);
    await status.evaluate(element => element.remove());
    expect((await liveRegionProblems(page, WORK_MODE_STATUS)).join("; "), "a missing region is caught").toMatch(/found 0/);
    expect((await liveRegionProblems(page, "#structural-no-such-region")).join("; "), "an absent selector is caught").toMatch(/found 0/);
  } finally {
    await cleanUp(contexts, directory);
  }
});

// The context summary's section headings are composed by the server (crates/application/src/services/workbench.rs `summarize`) and are English in the
// Korean render today (known product state; fixing it is a wire/domain change outside this ticket). They are ALLOWED exceptions, not required
// defects: each one that is still English is reported as a known gap (annotation and a `human-pending` entry, never as Korean or as passed), and the
// check passes just as well when one of them turns Korean. Any other English node in the summary fails.
const summaryAllowedEnglish = ["Current purpose", "Current judgments", "Key evidence", "Conditions", "Disagreements and limits", "Next actions"];

// Catalog sentences (crates/web/src/i18n/ko.rs) that a fresh topic's surfaces render, exact text. The summary hides its empty middle sections
// (judgments, evidence, conditions, disagreements) when they are all empty (context_summary.rs `nothing_between`), so only what is always drawn is
// expected: `ContextSummaryHeading`; on the overview `AttentionHeading`, `AreaStatusHeading` and `SummaryActionsAbove`; on the other areas the
// summary's link `SummaryActionsOnOverview` (a `p` holding only that link).
const expectedKorean = {
  overview: ["현재 맥락", "내게 필요한 행동", "영역별 상태", "지금 할 일은 이 페이지 맨 위 목록에 있습니다."],
  evidence: ["현재 맥락", "개요에서 지금 할 일 보기"],
  decision: ["현재 맥락", "개요에서 지금 할 일 보기"],
} as const;

test("the Korean render of the overview, decision and evidence surfaces carries Korean headings and summary lines; a planted English node is caught", async ({ browser }) => {
  test.setTimeout(240_000);
  const directory = mkdtempSync(join(tmpdir(), "ideapot-structural-korean-"));
  const contexts: BrowserContext[] = [];
  try {
    const seeded = seedTopic(directory, "korean");
    const page = await visit(browser, contexts, seeded, "ko", { width: 1280, height: 900 });
    // The topic's title, purpose and the test's handles are member-written text and are not read; the surfaces' own sentences are.
    const exclude = [seeded.tag];
    const surfaces = [
      { name: "overview", path: routes.topic, ready: readyOverview, area: "overview" as const },
      { name: "evidence", path: routes.evidence, ready: ready, area: "evidence" as const },
      { name: "decision", path: routes.decision, ready: readyDecision, area: "decision" as const },
    ];
    const allNodes = async (page: Page, area: "overview" | "evidence" | "decision") =>
      [...await readTextNodes(areaRoot(page, area), exclude, contextSummary(page)), ...await readTextNodes(contextSummary(page), exclude)];
    const observedGaps = new Set<string>();
    for (const surface of surfaces) {
      await page.goto(surface.path(seeded.topic));
      await surface.ready(page);
      await expect(page.locator("html")).toHaveAttribute("lang", "ko");
      await expect(contextSummary(page)).toBeVisible();
      // The catalog-driven part (area headings, labels, buttons, the surface's own sentences) is read strictly: no English is tolerated here.
      const area = await readTextNodes(areaRoot(page, surface.area), exclude, contextSummary(page));
      expect(koreanPresence(area, 3).problems, `${surface.name}: Korean headings and sentences outside the summary`).toEqual([]);
      // The server-composed context summary: only the allowed server headings may stay English (or be Korean); any other English node fails.
      const summary = await readTextNodes(contextSummary(page), exclude);
      expect(summary.filter(node => node.tag.startsWith("h")).length, `${surface.name}: the summary has headings`).toBeGreaterThan(1);
      const checked = koreanPresence(summary, 2, summaryAllowedEnglish);
      expect(checked.problems, `${surface.name}: Korean summary lines`).toEqual([]);
      for (const gap of checked.gaps) observedGaps.add(gap);
      if (checked.gaps.length) {
        test.info().annotations.push({ type: "known-gap", description: `${surface.name}: server-composed summary headings still English in the Korean render: ${checked.gaps.join(", ")}` });
      }
      // Every expected catalog sentence of the surface is rendered.
      expect(missingExpected([...area, ...summary], expectedKorean[surface.area]), `${surface.name}: expected Korean sentences are missing`).toEqual([]);
    }
    if (observedGaps.size) await attachKnownGap(test.info(), [...observedGaps].sort());

    // Planted: an expected Korean sentence is REMOVED from the overview (its catalog heading); the presence check names exactly that sentence.
    await page.goto(routes.topic(seeded.topic));
    await readyOverview(page);
    const removed = "내게 필요한 행동";
    expect(missingExpected(await allNodes(page, "overview"), expectedKorean.overview), "before the removal nothing is missing").toEqual([]);
    await page.getByRole("heading", { name: removed, exact: true }).first().evaluate(element => element.remove());
    expect(missingExpected(await allNodes(page, "overview"), expectedKorean.overview), "the removed expected sentence is identified").toEqual([removed]);

    // Planted: an English sentence and an empty heading in the catalog-driven area outside the summary ...
    await areaRoot(page, "overview").evaluate(root => root.insertAdjacentHTML("beforeend", "<p>No claim is marked as a verified fact yet.</p><h3></h3>"));
    const planted = koreanPresence(await readTextNodes(areaRoot(page, "overview"), exclude, contextSummary(page)), 3).problems.join("; ");
    expect(planted, "the planted English sentence is caught").toMatch(/p left in English: "No claim is marked as a verified fact yet\."/);
    expect(planted, "the planted empty heading is caught").toMatch(/empty h3/);
    // ... a NEW English node in the summary is not mistaken for an allowed server heading ...
    await contextSummary(page).evaluate(summary => summary.insertAdjacentHTML("beforeend", "<p>A new English sentence.</p>"));
    const newInSummary = koreanPresence(await readTextNodes(contextSummary(page), exclude), 2, summaryAllowedEnglish).problems.join("; ");
    expect(newInSummary, "a new English node in the summary is caught").toMatch(/p left in English: "A new English sentence\."/);
    // ... while an allowed heading that is Korean passes the same check.
    const korean = koreanPresence([{ tag: "h3", text: "현재 목적" }, { tag: "h3", text: "다음 행동" }], 2, summaryAllowedEnglish);
    expect([korean.problems, korean.gaps], "an allowed heading turned Korean is not a defect").toEqual([[], []]);
  } finally {
    await cleanUp(contexts, directory);
  }
});

test("what only people can confirm is attached as human confirmation pending and never as passed", async ({}, testInfo) => {
  await attachHumanPending(testInfo);
  const pending = testInfo.attachments.filter(attachment => attachment.name.startsWith("human-pending-"));
  expect(pending.map(attachment => attachment.name).sort()).toEqual([
    "human-pending-korean-meaning", "human-pending-screen-reader-speech", "human-pending-sm-c2-affected-people",
  ]);
  for (const attachment of pending) expect(JSON.parse(attachment.body!.toString("utf8")).status).toBe("pending");
});
