import { mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { randomUUID } from "node:crypto";
import { chromium, expect, test } from "@playwright/test";
import type { Browser, BrowserContext, Page, TestInfo } from "@playwright/test";
import { contextHeader, keyboardFocusReading, mainSettled, openTopic, reportLayout, routes, run, signIn } from "./support";

// 12.30: the opened navigation below 720px and a long purpose, with overlay and classic (space-taking) scrollbars, in English and Korean.
// Contract (style/tailwind.css, `max-width: 719.98px`): the scroll owner is `.app-frame` (the open navigation, the toggle's row, the header and the
// screen are one page that scrolls together, no height cap on the navigation); from 720px up nothing changes (the navigation column, the header
// and the toggle outside the screen's scroll box, the open panel folds the navigation behind the toggle below 1392px, the fold's navigation keeps
// its 60vh cap). The header's 200px height is a report-only target (`screen-measure-header-height`); it is never asserted. The width a classic
// scrollbar takes is measured as `offsetWidth - clientWidth` of the scroll owner and attached as `compact-nav-scrollbar-…`, never assumed.
const ownerPassword = process.env.TRACER_OWNER_PASSWORD;
const observerPassword = process.env.TRACER_OBSERVER_PASSWORD;
if (!process.env.IDEAPOT_CLI || !ownerPassword || !observerPassword) throw new Error("Set IDEAPOT_CLI and both TRACER account passwords");

type Locale = "en" | "ko";
type Mode = "overlay" | "classic";
type Kind = "short" | "long";
type Viewport = { width: number; height: number };

const v320 = { width: 320, height: 568 };
const v390 = { width: 390, height: 844 };
const v719 = { width: 719, height: 900 };
const v720 = { width: 720, height: 900 };
const v1280 = { width: 1280, height: 900 };
const label = (viewport: Viewport) => `${viewport.width}x${viewport.height}`;

const headerTarget = 200;
const FRAME = ".app-frame";
const SCREEN = ".screen";
const NAV = "#workspace-nav";
const TOGGLE = "#nav-toggle";
const PANEL_TOGGLE = "#private-facilitator-toggle";
const PANEL = "#private-facilitator";
const PURPOSE = "#context-purpose";

/** A purpose of `kind` in `locale`: one sentence, or several hundred characters (at least 600) of whole sentences, ending in `unique`. */
function purposeOf(kind: Kind, locale: Locale, unique: string): string {
  if (kind === "short") return locale === "en" ? `Keep the pilot small ${unique}` : `파일럿을 작게 유지합니다 ${unique}`;
  const sentence = locale === "en"
    ? "Agree what the pilot covers, who reviews each step, which evidence counts and when the team stops or continues."
    : "파일럿이 다루는 범위, 각 단계를 검토할 사람, 인정되는 근거, 팀이 멈추거나 계속하는 시점을 합의합니다.";
  let text = sentence;
  while (text.length < 600) text += ` ${sentence}`;
  return `${text} ${unique}`;
}

type Seeded = { topic: string; ownerHandle: string; purpose: string };

/** A topic owned by an account made for this test alone (own handle, the tracer owner password), so no other spec's lists see it. */
function seedTopic(directory: string, kind: Kind, locale: Locale): Seeded {
  const unique = randomUUID();
  const tag = unique.slice(0, 8);
  const ownerHandle = `cnav_owner_${tag}`;
  const observerHandle = `cnav_observer_${tag}`;
  const key = `compact-nav-${kind}-${locale}-${unique}`;
  const purpose = purposeOf(kind, locale, unique);
  const fixture = JSON.parse(readFileSync(join(__dirname, "fixtures", "tracer.json"), "utf8"));
  fixture.accounts = [{ handle: ownerHandle, password_env: "TRACER_OWNER_PASSWORD" }, { handle: observerHandle, password_env: "TRACER_OBSERVER_PASSWORD" }];
  fixture.topics = [{ key, owner: ownerHandle, title: `Compact navigation ${kind} ${unique}`, purpose, members: [observerHandle], related: [{ handle: ownerHandle, reason: `Owns the pilot ${unique}` }] }];
  fixture.data_processing.approver = ownerHandle;
  fixture.data_processing.approved_topics = [key];
  const path = join(directory, `${randomUUID()}.json`);
  writeFileSync(path, JSON.stringify(fixture));
  const seeded = JSON.parse(run(["seed", "--fixture", path, "--json"]));
  const topic: string | undefined = seeded.topics.find((entry: { key: string }) => entry.key === key)?.topic_id;
  if (!topic) throw new Error(`Seed CLI omitted topic ${key}`);
  return { topic, ownerHandle, purpose };
}

type Ctx = { testInfo: TestInfo; mode: Mode; locale: Locale; kind: Kind; purpose: string; topic: string };

/** Signs the topic's owner in at `viewport`, shows `locale` and opens the overview. */
async function visit(browser: Browser, contexts: BrowserContext[], seeded: Seeded, viewport: Viewport, locale: Locale): Promise<Page> {
  // A dedicated browser does not get the project's context defaults, so they are mirrored here (the fixture browser already has them).
  const { baseURL, locale: defaultLocale } = test.info().project.use;
  const context = await browser.newContext({ viewport, baseURL, locale: defaultLocale });
  contexts.push(context);
  const page = await context.newPage();
  await signIn(page, seeded.ownerHandle, ownerPassword!);
  if (locale === "ko") await context.addCookies([{ name: "ip_locale", value: "ko", url: new URL(page.url()).origin }]);
  await openTopic(page, seeded.topic);
  await expect(page.locator("html")).toHaveAttribute("lang", locale);
  await expect(page.locator(PURPOSE)).toBeVisible();
  return page;
}

const sizeOf = (page: Page) => page.viewportSize()!;
const isCompact = (page: Page) => sizeOf(page).width < 720;

/** Reports the header's height against the report-only 200px target; never an assertion. */
async function reportHeader(page: Page, ctx: Ctx, panel: boolean, navigation: boolean): Promise<void> {
  const box = (await contextHeader(page).boundingBox())!;
  await reportLayout(ctx.testInfo, {
    measure: "header-height", px: box.height, target: headerTarget, viewport: label(sizeOf(page)),
    context: { purpose: ctx.kind, locale: ctx.locale, scrollbars: ctx.mode, panel: panel ? "open" : "closed", navigation: navigation ? "open" : "closed" },
  });
}

/**
 * Measures what the scroll owner's scrollbar takes and attaches it: `.app-frame` below 720px, `.screen` from 720px up (it owns the screen's
 * scrollbar; `.app-content` is `overflow: hidden` there). The width is `offsetWidth - clientWidth` less the owner's own borders. Where the owner
 * really overflows vertically the two modes must differ: classic scrollbars take width, overlay ones take none; a classic run that measures 0 fails.
 */
async function reportScrollbar(page: Page, ctx: Ctx, panel: boolean, navigation: boolean): Promise<{ width: number; height: number }> {
  const owner = isCompact(page) ? FRAME : SCREEN;
  const taken = await page.locator(owner).first().evaluate(element => {
    const style = getComputedStyle(element);
    const html = element as HTMLElement;
    return {
      raw: html.offsetWidth - element.clientWidth,
      width: html.offsetWidth - element.clientWidth - Number.parseFloat(style.borderLeftWidth) - Number.parseFloat(style.borderRightWidth),
      height: html.offsetHeight - element.clientHeight - Number.parseFloat(style.borderTopWidth) - Number.parseFloat(style.borderBottomWidth),
      overflows: element.scrollHeight > element.clientHeight + 1, overflowY: style.overflowY,
    };
  });
  const entry = { owner, ...taken, viewport: label(sizeOf(page)), scrollbars: ctx.mode, locale: ctx.locale, purpose: ctx.kind, panel: panel ? "open" : "closed", navigation: navigation ? "open" : "closed" };
  await ctx.testInfo.attach(`compact-nav-scrollbar-${ctx.mode}-${label(sizeOf(page))}`, { body: JSON.stringify(entry, null, 2), contentType: "application/json" });
  console.log(`[compact-nav-scrollbar] ${JSON.stringify(entry)}`);
  if (taken.overflows && ["auto", "scroll"].includes(taken.overflowY)) {
    if (ctx.mode === "classic") expect(taken.width, `${owner} overflows vertically at ${label(sizeOf(page))} but the classic scrollbar took no width: the browser did not give space-taking scrollbars, so this run does not measure them`).toBeGreaterThan(0);
    else expect(taken.width, `${owner} at ${label(sizeOf(page))}: overlay scrollbars take no width`).toBe(0);
  }
  return taken;
}

/** The purpose is rendered in full: its text holds the seeded purpose (only the lead-in is added), nothing clamps or truncates it, and both ends can be scrolled into view. */
async function expectPurposeFull(page: Page, ctx: Ctx): Promise<void> {
  const purpose = page.locator(PURPOSE);
  const text = (await purpose.textContent()) ?? "";
  expect(text).toContain(ctx.purpose);
  expect(text.length - ctx.purpose.length, "only the lead-in is added to the purpose").toBeLessThan(20);
  const read = await purpose.evaluate(element => {
    const style = getComputedStyle(element);
    const lineHeight = Number.parseFloat(style.lineHeight) || Number.parseFloat(style.fontSize) * 1.2;
    return {
      scroll: element.scrollHeight, client: element.clientHeight, height: element.getBoundingClientRect().height, lineHeight,
      clamp: style.getPropertyValue("-webkit-line-clamp"), textOverflow: style.textOverflow, maxHeight: style.maxHeight,
    };
  });
  expect(read.scroll, "the purpose has no hidden overflow").toBeLessThanOrEqual(read.client + 1);
  expect(["none", ""], "no line clamp").toContain(read.clamp);
  expect(read.textOverflow, "no ellipsis").toBe("clip");
  expect(read.maxHeight, "no height cap").toBe("none");
  if (ctx.kind === "long") expect(read.height / read.lineHeight, "a long purpose takes several lines").toBeGreaterThanOrEqual(2);
  await expectReachable(page, PURPOSE, "the purpose's first line", ["start"]);
  await expectReachable(page, PURPOSE, "the purpose's last line", ["end"]);
}

/**
 * The visible box of an element, in window coordinates: the window narrowed by the client box of every ancestor that clips (overflow not
 * `visible`) on that axis. Serialized into the page (`new Function`) so that the reach and the focus checks read the same box.
 */
const SCROLLPORT = String(function scrollport(element: Element) {
  let top = 0;
  let left = 0;
  let bottom = window.innerHeight;
  let right = document.documentElement.clientWidth;
  for (let ancestor = element.parentElement; ancestor && ancestor !== document.documentElement; ancestor = ancestor.parentElement) {
    const style = getComputedStyle(ancestor);
    const clipsX = style.overflowX !== "visible";
    const clipsY = style.overflowY !== "visible";
    if (!clipsX && !clipsY) continue;
    const r = ancestor.getBoundingClientRect();
    if (clipsX) { left = Math.max(left, r.left + ancestor.clientLeft); right = Math.min(right, r.left + ancestor.clientLeft + ancestor.clientWidth); }
    if (clipsY) { top = Math.max(top, r.top + ancestor.clientTop); bottom = Math.min(bottom, r.top + ancestor.clientTop + ancestor.clientHeight); }
  }
  return { top, left, bottom, right };
});

/**
 * Scrolls `selector` (the nth match) into view aligned at its `start` or `end`, or `nearest`, and requires the requested edge to lie inside its
 * scrollport (the window narrowed by every clipping ancestor, see `SCROLLPORT`): `start` the top, `end` the bottom, `nearest` both. Both
 * horizontal edges must lie inside it for every alignment.
 */
async function expectReachable(page: Page, selector: string, at: string, edges: ("start" | "end" | "nearest")[] = ["nearest"], nth = 0): Promise<void> {
  for (const edge of edges) {
    const read = await page.locator(selector).nth(nth).evaluate((element, [block, source]) => {
      element.scrollIntoView({ block: block as ScrollLogicalPosition, inline: "nearest", behavior: "instant" });
      const port = (new Function(`return (${source})`)() as (element: Element) => { top: number; left: number; bottom: number; right: number })(element);
      const r = element.getBoundingClientRect();
      return { port, top: r.top, bottom: r.bottom, left: r.left, right: r.right };
    }, [edge, SCROLLPORT]);
    const inside = (value: number, from: number, to: number) => value >= from - 0.5 && value <= to + 0.5;
    const where = `${at} (${edge}): rect ${Math.round(read.top)}..${Math.round(read.bottom)} in scrollport ${Math.round(read.port.top)}..${Math.round(read.port.bottom)}`;
    if (edge !== "end") expect(inside(read.top, read.port.top, read.port.bottom), `${where}: the top edge is inside the scrollport`).toBe(true);
    if (edge !== "start") expect(inside(read.bottom, read.port.top, read.port.bottom), `${where}: the bottom edge is inside the scrollport`).toBe(true);
    expect(inside(read.left, read.port.left, read.port.right) && inside(read.right, read.port.left, read.port.right), `${where}: the horizontal edges are inside the scrollport`).toBe(true);
  }
}

/** No control or text block of the header, the navigation, the toggle or the screen reaches past the scroll owner's visible width (a classic scrollbar takes its own). */
async function expectNoHorizontalClip(page: Page, at: string): Promise<void> {
  const bad = await page.evaluate(() => {
    const compact = matchMedia("(max-width: 719.98px)").matches;
    const frame = document.querySelector(".app-frame")!;
    const f = frame.getBoundingClientRect();
    const box = compact
      ? { left: f.left + frame.clientLeft, right: f.left + frame.clientLeft + frame.clientWidth }
      : { left: 0, right: document.documentElement.clientWidth };
    const owner = compact ? frame : document.querySelector(".app-content")!;
    const problems: string[] = [];
    if (owner.scrollWidth > owner.clientWidth + 1) problems.push(`owner scrolls horizontally: ${owner.scrollWidth} > ${owner.clientWidth}`);
    const scopes = ["#workspace-nav", ".nav-toggle", ".context-header", "#main-content"];
    for (const element of Array.from(document.querySelectorAll(scopes.map(scope => `${scope} :is(a[href], button, input, select, textarea, summary, h1, h2, p)`).join(", ")))) {
      const r = element.getBoundingClientRect();
      if (r.width < 2 || r.height < 2 || getComputedStyle(element).visibility === "hidden" || element.closest(".visually-hidden, .skip-link, [hidden]")) continue;
      let inside = false;
      for (let ancestor = element.parentElement; ancestor && !ancestor.matches(".app-content, .app-frame"); ancestor = ancestor.parentElement) {
        const { overflowX } = getComputedStyle(ancestor);
        if (overflowX === "auto" || overflowX === "scroll") { inside = true; break; }
      }
      if (inside) continue;
      if (r.left < box.left - 0.5 || r.right > box.right + 0.5) problems.push(`${element.tagName.toLowerCase()}#${element.id} ${Math.round(r.left)}..${Math.round(r.right)} outside ${Math.round(box.left)}..${Math.round(box.right)}`);
    }
    return problems;
  });
  expect(bad, `${at}: nothing is clipped horizontally`).toEqual([]);
}

/** The known limits met by the running test (one per viewport, language and reason), logged once when it ends. */
const squeezes = new Map<string, { viewport: string; locale: string; purposeLength: number; screenHeight: number | null; reason: string }>();
/** The case the wide layout is being read for, so a known limit can be reported with its language and purpose. */
let squeezeContext: Ctx | null = null;

/** Logs the known limits the test met as one console line and forgets them. */
function logSqueezes(): void {
  if (squeezes.size === 0) return;
  console.log(`[known-limit] >=720px header and chrome leave little room (folded navigation open or screen under 100px): ${JSON.stringify([...squeezes.values()])}`);
  squeezes.clear();
}

/**
 * The focus ring of the focused control (12.26): visible, 3px solid, not clipped by any scroll owner, not covered by another element, the
 * document itself not scrolled. Two exemptions, each only for the vertical edges: a control taller than the window (annotated `tall-control`),
 * and, from 720px up (the S5 scope is below 720px), a control outside the folded navigation while that navigation is open, or one inside a
 * `.screen` squeezed under 100px (annotated `known-limit`; the control must still be inside its scrollport and focus-visible, and the hit test
 * is annotated instead of asserted). Left and right edges are always asserted.
 */
async function expectRing(page: Page, at: string): Promise<void> {
  const reading = await keyboardFocusReading(page);
  const focused = await page.evaluate(source => {
    const scrollport = new Function(`return (${source})`)() as (element: Element) => { top: number; left: number; bottom: number; right: number };
    const element = document.activeElement as HTMLElement;
    const r = element.getBoundingClientRect();
    const port = scrollport(element);
    const screen = document.querySelector(".screen");
    const toggle = document.querySelector("#nav-toggle");
    const nav = document.querySelector("#workspace-nav");
    const foldedOpen = Boolean(toggle && nav && getComputedStyle(toggle.parentElement!).display !== "none" && getComputedStyle(nav).display !== "none"
      && document.querySelector(".app-frame--assistant-open") && window.innerWidth >= 720);
    const left = Math.max(r.left, port.left);
    const right = Math.min(r.right, port.right);
    const top = Math.max(r.top, port.top);
    const bottom = Math.min(r.bottom, port.bottom);
    const visible = right > left && bottom > top;
    let hit: { tag: string; id: string; cls: string; ok: boolean } | null = null;
    if (visible) {
      const found = document.elementFromPoint((left + right) / 2, (top + bottom) / 2);
      if (found) hit = { tag: found.tagName.toLowerCase(), id: found.id, cls: String(found.className), ok: element.contains(found) || (found.tagName === "LABEL" && found.contains(element)) };
    }
    const round = (value: number) => Math.round(value * 100) / 100;
    return {
      foldedOpen, inNav: Boolean(element.closest("#workspace-nav")), inScreen: Boolean(element.closest(".screen")), screenHeight: screen ? screen.clientHeight : null,
      tag: element.tagName.toLowerCase(), id: element.id, name: (element.getAttribute("aria-label") ?? element.textContent ?? "").trim().slice(0, 60),
      rect: { top: round(r.top), bottom: round(r.bottom), left: round(r.left), right: round(r.right) },
      port: { top: round(port.top), bottom: round(port.bottom), left: round(port.left), right: round(port.right) }, visible, hit,
    };
  }, SCROLLPORT);
  const detail = `${focused.tag}#${focused.id} "${focused.name}" rect ${JSON.stringify(focused.rect)} scrollport ${JSON.stringify(focused.port)}`;
  const where = `${at}: ${reading.element} (owner ${reading.owner || "none"}) [${detail}]`;
  if (!reading.focusVisible || Object.values(reading.clipped).some(pixels => pixels > 0.1)) {
    test.info().annotations.push({ type: "focus-ring-diagnostic", description: `${at}: focusVisible ${reading.focusVisible}, clipped ${JSON.stringify(reading.clipped)}, ${detail}` });
    console.log(`[focus-ring-diagnostic] ${at}: focusVisible ${reading.focusVisible}, clipped ${JSON.stringify(reading.clipped)}, ${detail}`);
  }
  expect(reading.rootScrollTop, `${where}: the document did not scroll`).toBe(0);
  expect(reading.focusVisible, where).toBe(true);
  expect(reading.width, where).toBeGreaterThan(0);
  expect(reading.height, where).toBeGreaterThan(0);
  expect(reading.outlineStyle, where).toBe("solid");
  expect(reading.outlineWidth, where).toBe(3);
  if (isCompact(page)) expect([".app-frame", ""], `${where}: the frame is the scroll owner`).toContain(reading.owner);

  const squeezedScreen = focused.inScreen && focused.screenHeight !== null && focused.screenHeight < 100;
  const reason = isCompact(page) ? null : focused.foldedOpen && !focused.inNav ? "folded navigation open" : squeezedScreen ? "screen squeezed" : null;
  const tall = reading.height > sizeOf(page).height;
  if (tall) test.info().annotations.push({ type: "tall-control", description: `${where}: taller than the window (${Math.round(reading.height)}px); only its left and right edges are checked` });
  if (reason) {
    const note = `>=720px ${reason}: the screen is ${focused.screenHeight}px (S5 scope is below 720px; recorded as residual risk)`;
    test.info().annotations.push({ type: "known-limit", description: `${at}: ${note}` });
    expect(focused.rect.bottom, `${where}: the focused control is inside its scrollport (bottom), ${reason}`).toBeGreaterThan(focused.port.top);
    expect(focused.rect.top, `${where}: the focused control is inside its scrollport (top), ${reason}`).toBeLessThan(focused.port.bottom);
    const key = `${label(sizeOf(page))} ${squeezeContext?.locale} ${reason}`;
    if (!squeezes.has(key)) {
      squeezes.set(key, { viewport: label(sizeOf(page)), locale: squeezeContext?.locale ?? "", purposeLength: squeezeContext?.purpose.length ?? 0, screenHeight: focused.screenHeight, reason });
      if (focused.screenHeight !== null) await reportLayout(test.info(), { measure: "screen-height-squeezed", px: focused.screenHeight, target: 100, viewport: label(sizeOf(page)), context: { locale: squeezeContext?.locale ?? "", purpose: squeezeContext?.kind ?? "", reason } });
    }
  }
  const edges = Object.entries(reading.clipped).filter(([edge]) => !(edge === "top" || edge === "bottom") || !(reason || tall));
  for (const [edge, pixels] of edges) expect(pixels, `${where}: ${edge} outline clipped by ${pixels} CSS px`).toBeLessThanOrEqual(0.1);

  // Not covered: the element at the centre of the control's visible part is the control or inside it (or the label it sits in); nothing is scrolled to find out.
  if (!focused.visible) {
    if (reason) test.info().annotations.push({ type: "known-limit", description: `${where}: no visible part, hit test skipped` });
    else expect(focused.visible, `${where}: the focused control has a visible part`).toBe(true);
  } else if (focused.hit && !focused.hit.ok) {
    const covering = `${focused.hit.tag}#${focused.hit.id}.${focused.hit.cls}`;
    if (reason) test.info().annotations.push({ type: "known-limit", description: `${where}: covered by ${covering}` });
    else expect(focused.hit.ok, `${where}: the focused control is covered by ${covering}`).toBe(true);
  }
}

/** Opens the navigation through the toggle, by keyboard (below 720px, or the fold of the open panel): the toggle says expanded and the first link has focus. */
async function openNav(page: Page): Promise<void> {
  const toggle = page.locator(TOGGLE);
  await expect(toggle).toBeVisible();
  await expect(toggle).toHaveAttribute("aria-expanded", "false");
  // By keyboard: after a pointer press the app's own focus move to the first link would not match :focus-visible.
  await toggle.focus();
  await page.keyboard.press("Enter");
  await expect(toggle).toHaveAttribute("aria-expanded", "true");
  await expect(page.locator(NAV)).toBeVisible();
  await expect(page.locator(`${NAV} a[href]`).first()).toBeFocused();
}

/** Tab from the focused first navigation link through every navigation stop, then on into the screen (at most 80 presses); each stop's ring is read. */
async function tabThroughNav(page: Page, at: string): Promise<void> {
  const stops = await page.locator(`${NAV} :is(a[href], button)`).count();
  expect(stops, "the navigation has links").toBeGreaterThan(3);
  await expectRing(page, `${at} nav stop 1`);
  for (let stop = 2; stop <= stops; stop++) {
    await page.keyboard.press("Tab");
    expect(await page.evaluate(() => Boolean(document.activeElement?.closest("#workspace-nav"))), `${at}: nav stop ${stop} is inside the navigation`).toBe(true);
    await expectRing(page, `${at} nav stop ${stop}`);
  }
  let reached = false;
  for (let press = 1; press <= 80 && !reached; press++) {
    await page.keyboard.press("Tab");
    await expectRing(page, `${at} after the navigation, press ${press}`);
    reached = await page.evaluate(() => Boolean(document.activeElement?.closest("#main-content")));
  }
  expect(reached, `${at}: Tab reaches the screen`).toBe(true);
}

/** Below 720px: `.app-frame` is the one scroll owner, the content and the navigation are their own height with no cap and no scroll box. */
async function expectCompactOwner(page: Page, at: string): Promise<void> {
  const read = await page.evaluate(() => {
    const style = (selector: string) => getComputedStyle(document.querySelector(selector)!);
    const frame = document.querySelector(".app-frame")!;
    return {
      frameY: style(".app-frame").overflowY, frameX: style(".app-frame").overflowX, contentY: style(".app-content").overflowY,
      frameHeight: (frame as HTMLElement).offsetHeight, windowHeight: window.innerHeight,
      documentRange: document.documentElement.scrollHeight - document.documentElement.clientHeight,
    };
  });
  expect(["auto", "scroll"], `${at}: the frame scrolls`).toContain(read.frameY);
  expect(read.frameX, `${at}: the frame hides horizontal overflow`).toBe("hidden");
  expect(read.contentY, `${at}: the content is not a scroll box`).toBe("visible");
  expect(Math.abs(read.frameHeight - read.windowHeight), `${at}: the frame keeps the window's height`).toBeLessThanOrEqual(1);
  expect(read.documentRange, `${at}: the document itself does not scroll`).toBeLessThanOrEqual(1);
}

/** The opened navigation below 720px has its own height: no cap, no scroll box of its own. */
async function expectNavUncapped(page: Page, at: string): Promise<void> {
  const nav = await page.locator(NAV).evaluate(element => {
    const style = getComputedStyle(element);
    return { maxHeight: style.maxHeight, overflowY: style.overflowY, client: element.clientHeight, scroll: element.scrollHeight, height: element.getBoundingClientRect().height };
  });
  expect(nav.maxHeight, `${at}: no height cap`).toBe("none");
  expect(["auto", "scroll"], `${at}: no scroll box of its own`).not.toContain(nav.overflowY);
  expect(nav.scroll, `${at}: every link is laid out`).toBeLessThanOrEqual(nav.client + 1);
  expect(Math.abs(nav.height - nav.scroll), `${at}: the navigation is as tall as its links`).toBeLessThanOrEqual(2);
}

/** Scrolling `.app-frame` moves the navigation, the toggle and the header by the same amount. A 568px-high window must be able to scroll. */
async function expectScrollsWithPage(page: Page, at: string): Promise<void> {
  const tops = () => page.evaluate(() => {
    const top = (selector: string) => document.querySelector(selector)!.getBoundingClientRect().top;
    return { scroll: document.querySelector(".app-frame")!.scrollTop, nav: top("#workspace-nav"), toggle: top("#nav-toggle"), header: top(".context-header") };
  });
  const range = await page.locator(FRAME).evaluate(element => element.scrollHeight - element.clientHeight);
  if (sizeOf(page).height <= 568) expect(range, `${at}: the open page is longer than the window`).toBeGreaterThan(40);
  if (range < 1) return;
  // From a known position: earlier steps (Tab walk, scrollIntoView) leave the frame anywhere.
  await page.locator(FRAME).evaluate(element => element.scrollTo({ top: 0, behavior: "instant" }));
  const before = await tops();
  expect(before.scroll, `${at}: the frame starts at the top`).toBe(0);
  await page.locator(FRAME).evaluate((element, amount) => element.scrollTo({ top: amount, behavior: "instant" }), Math.min(range, 120));
  const after = await tops();
  const moved = after.scroll - before.scroll;
  expect(moved, `${at}: the frame scrolled`).toBeGreaterThan(0);
  expect(before.nav - after.nav, `${at}: the navigation moved with the page`).toBeCloseTo(moved, 0);
  expect(before.toggle - after.toggle, `${at}: the toggle moved with the page`).toBeCloseTo(moved, 0);
  expect(before.header - after.header, `${at}: the header moved with the page`).toBeCloseTo(moved, 0);
  await page.locator(FRAME).evaluate(element => element.scrollTo({ top: 0, behavior: "instant" }));
}

/** Every navigation link, and the end of the screen, can be scrolled into the frame's visible box. */
async function expectEverythingReachable(page: Page, at: string): Promise<void> {
  const stops = await page.locator(`${NAV} :is(a[href], button)`).count();
  for (let index = 0; index < stops; index++) await expectReachable(page, `${NAV} :is(a[href], button)`, `${at}: nav stop ${index + 1}`, ["nearest"], index);
  await expectReachable(page, "#main-content", `${at}: the screen's start`, ["start"]);
  await expectReachable(page, "#main-content", `${at}: the screen's end`, ["end"]);
}

/** The private panel opened from the header: toggle expanded, the panel shown, and the frame says so. */
async function openPanel(page: Page): Promise<void> {
  const toggle = page.locator(PANEL_TOGGLE);
  await expect(toggle).toHaveAttribute("aria-expanded", "false");
  await toggle.click();
  await expect(toggle).toHaveAttribute("aria-expanded", "true");
  await expect(page.locator(PANEL)).toBeVisible();
  await expect(page.locator(FRAME)).toHaveClass(/app-frame--assistant-open/);
}

async function closePanel(page: Page): Promise<void> {
  const toggle = page.locator(PANEL_TOGGLE);
  await toggle.click();
  await expect(toggle).toHaveAttribute("aria-expanded", "false");
  await expect(page.locator(FRAME)).not.toHaveClass(/app-frame--assistant-open/);
}

/**
 * Below 720px, with the panel closed or open: the page and the header with the navigation closed (report, purpose, no clipping), then the
 * navigation opened (uncapped, scrolls with the page, every link and the screen reachable, Tab and focus rings), Escape and a chosen destination.
 */
async function compactNavigation(page: Page, ctx: Ctx, panel: boolean): Promise<void> {
  const at = `${label(sizeOf(page))} ${ctx.locale} ${ctx.kind} ${ctx.mode} panel ${panel ? "open" : "closed"}`;
  const nav = page.locator(NAV);
  const toggle = page.locator(TOGGLE);

  await test.step(`${at}: navigation closed`, async () => {
    await expect(nav).toBeHidden();
    await expect(toggle).toHaveAttribute("aria-expanded", "false");
    await expectCompactOwner(page, at);
    await reportHeader(page, ctx, panel, false);
    await reportScrollbar(page, ctx, panel, false);
    await expectPurposeFull(page, ctx);
    await expectNoHorizontalClip(page, `${at} closed`);
    if (panel) {
      await expectReachable(page, PANEL, `${at}: the stacked panel's top`, ["start"]);
      await expectReachable(page, PANEL, `${at}: the stacked panel's end`, ["end"]);
    }
    await page.locator(FRAME).evaluate(element => element.scrollTo({ top: 0, behavior: "instant" }));
  });

  await test.step(`${at}: navigation open`, async () => {
    await openNav(page);
    await expectCompactOwner(page, `${at} open`);
    await expectNavUncapped(page, at);
    await reportHeader(page, ctx, panel, true);
    await reportScrollbar(page, ctx, panel, true);
    await expectNoHorizontalClip(page, `${at} open`);
    await tabThroughNav(page, at);
    await expectScrollsWithPage(page, at);
    await expectEverythingReachable(page, at);
    await expectPurposeFull(page, ctx);
    if (panel) await expectReachable(page, PANEL, `${at}: the stacked panel stays reachable with the navigation open`, ["start", "end"]);
  });

  await test.step(`${at}: Escape closes the navigation and focuses the toggle`, async () => {
    await page.locator(`${NAV} a[href]`).first().focus();
    await page.keyboard.press("Escape");
    await expect(nav).toBeHidden();
    await expect(toggle).toHaveAttribute("aria-expanded", "false");
    await expect(toggle).toBeFocused();
    await expectRing(page, `${at} toggle after Escape`);
  });

  await test.step(`${at}: a chosen destination closes the navigation and focuses the screen`, async () => {
    await page.evaluate(() => { document.documentElement.dataset.shellMarker = "kept"; });
    await openNav(page);
    await expectReachable(page, `${NAV} a[href="${routes.impact(ctx.topic)}"]`, `${at}: the destination link`);
    await page.locator(`${NAV} a[href="${routes.impact(ctx.topic)}"]`).click();
    await expect.poll(() => new URL(page.url()).pathname).toBe(routes.impact(ctx.topic));
    await expect(nav).toBeHidden();
    await expect(toggle).toHaveAttribute("aria-expanded", "false");
    await expect(page.locator("html")).toHaveAttribute("data-shell-marker", "kept");
    await mainSettled(page);
  });
}

/**
 * From 720px up, nothing of the compact contract applies: no scroll owner but the screen's, the navigation a column (or, with the panel open
 * below 1392px, folded behind the toggle with its own 60vh cap), the header and the toggle outside the screen's scroll box.
 */
async function wideLayout(page: Page, ctx: Ctx, panel: boolean): Promise<void> {
  squeezeContext = ctx;
  const viewport = sizeOf(page);
  const at = `${label(viewport)} ${ctx.locale} ${ctx.kind} ${ctx.mode} panel ${panel ? "open" : "closed"}`;
  const folded = panel && viewport.width < 1392;
  const nav = page.locator(NAV);
  const toggle = page.locator(TOGGLE);

  await test.step(`${at}: layout unchanged`, async () => {
    const read = await page.evaluate(() => {
      const style = (selector: string) => getComputedStyle(document.querySelector(selector)!);
      return {
        frameY: style(".app-frame").overflowY, display: style(".app-frame").display, contentY: style(".app-content").overflowY,
        navRight: document.querySelector("#workspace-nav")!.getBoundingClientRect().right, contentLeft: document.querySelector(".app-content")!.getBoundingClientRect().left,
      };
    });
    expect(read.frameY, `${at}: the frame is no scroll box`).toBe("visible");
    expect(read.display, `${at}: the frame is a grid`).toBe("grid");
    expect(read.contentY, `${at}: the content keeps its own clip`).toBe("hidden");
    if (folded) {
      await expect(toggle).toBeVisible();
      await expect(nav).toBeHidden();
    } else {
      await expect(toggle).toBeHidden();
      await expect(nav).toBeVisible();
      expect(read.navRight, `${at}: the navigation is a column beside the content`).toBeLessThanOrEqual(read.contentLeft + 1);
    }
    // The navigation column counts as open; a folded navigation is closed here and measured again once opened below.
    await reportHeader(page, ctx, panel, !folded);
    await reportScrollbar(page, ctx, panel, !folded);
    await expectPurposeFull(page, ctx);
    await expectNoHorizontalClip(page, at);
  });

  await test.step(`${at}: navigation stops and focus rings`, async () => {
    if (folded) {
      await openNav(page);
      await reportHeader(page, ctx, panel, true);
      await reportScrollbar(page, ctx, panel, true);
      const cap = await nav.evaluate(element => getComputedStyle(element).maxHeight);
      expect(Number.parseFloat(cap), `${at}: the fold's navigation keeps its 60vh cap`).toBeCloseTo(viewport.height * 0.6, 0);
      await expectNoHorizontalClip(page, `${at} navigation open`);
      // The header and the toggle stay put when the frame is asked to scroll: the frame is no scroll box here.
      const tops = () => page.evaluate(() => ({ scroll: document.querySelector(".app-frame")!.scrollTop, header: document.querySelector(".context-header")!.getBoundingClientRect().top, toggle: document.querySelector("#nav-toggle")!.getBoundingClientRect().top }));
      const before = await tops();
      await page.locator(FRAME).evaluate(element => element.scrollTo({ top: 100, behavior: "instant" }));
      expect(await tops(), `${at}: the header and the toggle do not scroll with the frame`).toEqual(before);
    } else {
      // By keyboard from the first stop of the page, so :focus-visible matches (a script focus after a pointer press would not).
      await page.locator(".skip-link").focus();
      await page.keyboard.press("Tab");
      await expect(page.locator(`${NAV} a[href]`).first()).toBeFocused();
    }
    await tabThroughNav(page, at);
    if (folded) {
      await page.locator(`${NAV} a[href]`).first().focus();
      await page.keyboard.press("Escape");
      await expect(nav).toBeHidden();
      await expect(toggle).toBeFocused();
    }
  });
}

/** Compact style contract only (no navigation use): used at 719px with the panel open or closed. */
async function compactLayout(page: Page, ctx: Ctx, panel: boolean): Promise<void> {
  const at = `${label(sizeOf(page))} ${ctx.locale} ${ctx.kind} ${ctx.mode} panel ${panel ? "open" : "closed"}`;
  await expect(page.locator(TOGGLE)).toBeVisible();
  await expect(page.locator(NAV)).toBeHidden();
  await expectCompactOwner(page, at);
  await reportHeader(page, ctx, panel, false);
  await reportScrollbar(page, ctx, panel, false);
  await expectPurposeFull(page, ctx);
  await expectNoHorizontalClip(page, at);
}

/** One suite per scrollbar mode: the same tests run with overlay scrollbars (Playwright hides them) and with classic, space-taking ones. */
function suite(mode: Mode) {
  /** Runs `body` with a scratch directory, the contexts it opens (all closed after) and the browser for this mode: the fixture's for overlay scrollbars, a dedicated one that takes space for classic (closed after). */
  const withDirectory = async (fixtureBrowser: Browser, body: (directory: string, contexts: BrowserContext[], browser: Browser) => Promise<void>) => {
    const directory = mkdtempSync(join(tmpdir(), "ideapot-compact-nav-"));
    const contexts: BrowserContext[] = [];
    const dedicated = mode === "classic" ? await chromium.launch({ ignoreDefaultArgs: ["--hide-scrollbars"] }) : null;
    try {
      await body(directory, contexts, dedicated ?? fixtureBrowser);
    } finally {
      logSqueezes();
      await Promise.all(contexts.map(context => context.close()));
      await dedicated?.close();
      rmSync(directory, { recursive: true, force: true });
    }
  };
  const ctxOf = (testInfo: TestInfo, seeded: Seeded, kind: Kind, locale: Locale): Ctx => ({ testInfo, mode, locale, kind, purpose: seeded.purpose, topic: seeded.topic });

  test(`a long purpose and the opened navigation scroll with the page below 720px, 320x568 in English and 390x844 in Korean (${mode} scrollbars)`, async ({ browser }, testInfo) => {
    test.setTimeout(240_000);
    await withDirectory(browser, async (directory, contexts, browser) => {
      for (const [viewport, locale] of [[v320, "en"], [v390, "ko"]] as const) {
        const seeded = seedTopic(directory, "long", locale);
        const page = await visit(browser, contexts, seeded, viewport, locale);
        await compactNavigation(page, ctxOf(testInfo, seeded, "long", locale), false);
      }
    });
  });

  test(`a short purpose and the opened navigation scroll with the page below 720px, 390x844 in English and 320x568 in Korean (${mode} scrollbars)`, async ({ browser }, testInfo) => {
    test.setTimeout(240_000);
    await withDirectory(browser, async (directory, contexts, browser) => {
      for (const [viewport, locale] of [[v390, "en"], [v320, "ko"]] as const) {
        const seeded = seedTopic(directory, "short", locale);
        const page = await visit(browser, contexts, seeded, viewport, locale);
        await compactNavigation(page, ctxOf(testInfo, seeded, "short", locale), false);
      }
    });
  });

  test(`the stacked private panel and the opened navigation share the one scroller, 320x568 in Korean, 390x844 and 719x900 in English with a long purpose (${mode} scrollbars)`, async ({ browser }, testInfo) => {
    test.setTimeout(240_000);
    await withDirectory(browser, async (directory, contexts, browser) => {
      for (const [viewport, locale] of [[v320, "ko"], [v390, "en"], [v719, "en"]] as const) {
        const seeded = seedTopic(directory, "long", locale);
        const page = await visit(browser, contexts, seeded, viewport, locale);
        await openPanel(page);
        await compactNavigation(page, ctxOf(testInfo, seeded, "long", locale), true);
      }
    });
  });

  test(`719px is the compact page and 720px keeps the existing layout, with the panel closed and open, in English and Korean (${mode} scrollbars)`, async ({ browser }, testInfo) => {
    test.setTimeout(240_000);
    await withDirectory(browser, async (directory, contexts, browser) => {
      const english = seedTopic(directory, "short", "en");
      const page = await visit(browser, contexts, english, v1280, "en");
      const en = ctxOf(testInfo, english, "short", "en");
      await test.step("1280x900 en: the navigation column, then the panel folds it", async () => {
        await wideLayout(page, en, false);
        await openPanel(page);
        await wideLayout(page, en, true);
      });
      await test.step("720x900 en: still the existing layout with the panel open, then closed", async () => {
        await page.setViewportSize(v720);
        await wideLayout(page, en, true);
        await closePanel(page);
        await wideLayout(page, en, false);
      });
      await test.step("719x900 en: the compact page, panel closed then open", async () => {
        await page.setViewportSize(v719);
        await compactLayout(page, en, false);
        await openPanel(page);
        await compactLayout(page, en, true);
        await page.setViewportSize(v720);
        await wideLayout(page, en, true);
      });

      const korean = seedTopic(directory, "long", "ko");
      const ko = ctxOf(testInfo, korean, "long", "ko");
      const koPage = await visit(browser, contexts, korean, v720, "ko");
      await test.step("720x900 ko long purpose: panel closed then open", async () => {
        await wideLayout(koPage, ko, false);
        await openPanel(koPage);
        await wideLayout(koPage, ko, true);
      });
      await test.step("1280x900 ko long purpose: panel closed then open", async () => {
        await koPage.setViewportSize(v1280);
        await wideLayout(koPage, ko, true);
        await closePanel(koPage);
        await wideLayout(koPage, ko, false);
        await koPage.setViewportSize(v719);
        await compactLayout(koPage, ko, false);
      });
    });
  });
}

test.describe("overlay scrollbars (Playwright hides them)", () => {
  suite("overlay");
});

test.describe("classic scrollbars (they take space)", () => {
  suite("classic");
});
