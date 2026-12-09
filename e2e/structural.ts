import type { Locator, Page, TestInfo } from "@playwright/test";

// Structural readings of the experience gate's blind spots (12.32): Tab order against the visual order, a focused control covered by another
// element, the heading tree, live-region state and Korean sentence presence. Every reading runs in the page and returns plain data; the
// problem lists are what the spec asserts empty on the real screens and non-empty on a planted fault. These are automated structural checks
// only: real screen-reader speech and the meaning of Korean sentences are NOT judged here (see `HUMAN_PENDING`).

/** The tested regions of the shell; the visual reading order is defined inside one region, never across them. */
export type Region = "top" | "nav" | "area" | "panel" | "other";

/**
 * One focus stop: a stable key, a short label, its region, the structural problem found at it (`null`: none), whether Tab left the page and
 * (focus-cover reading only) the sum of the scroll offsets of the window and every ancestor, so a walk can show that something scrolled.
 */
export type Reading = { key: string; label: string; region: Region; problem: string | null; ended: boolean; scroll?: number; at?: string };

/**
 * Presses Tab from `options.focus` (or the element that has focus, or the document start with `fromStart`) and reads every stop with `read`.
 * A walk is complete when Tab leaves the page or wraps back to the FIRST stop (and, with `last`, the final stop is in that region); `until`
 * ends it early on purpose. Focus coming back to any other earlier stop is a trap, an error: a premature cycle completes nothing. `max`
 * presses without an end are an error too.
 */
export async function walkTab(
  page: Page,
  read: (page: Page) => Promise<Reading>,
  options: { focus?: Locator; fromStart?: boolean; max?: number; until?: (reading: Reading) => boolean; last?: Region } = {},
): Promise<Reading[]> {
  const max = options.max ?? 160;
  await page.evaluate(() => {
    (window as Window & { structuralPrev?: unknown }).structuralPrev = {};
  });
  if (options.focus) await options.focus.focus();
  if (options.fromStart) {
    // Reset the sequential focus starting point to the document start (as the budget measurement does), then the first Tab reaches the first stop.
    await page.locator("body").evaluate(body => {
      const previous = body.getAttribute("tabindex");
      body.setAttribute("tabindex", "-1");
      body.focus();
      if (previous === null) body.removeAttribute("tabindex"); else body.setAttribute("tabindex", previous);
      window.scrollTo(0, 0);
    });
    await page.keyboard.press("Tab");
  }
  const readings: Reading[] = [];
  const seen = new Set<string>();
  const stops = () => readings.map(stop => `${stop.region}:${stop.label}`).join(" | ");
  const complete = () => {
    if (options.last && readings.at(-1)?.region !== options.last) {
      throw new Error(`the walk ended in ${readings.at(-1)?.region}, expected the last stop in ${options.last}; stops ${stops()}`);
    }
    return readings;
  };
  let reading = await read(page);
  for (let press = 0; press <= max; press++) {
    if (reading.ended) return complete();
    if (seen.has(reading.key)) {
      if (reading.key === readings[0].key) return complete();
      throw new Error(`premature cycle: focus came back to "${reading.label}" after ${readings.length} stops without leaving the page; stops ${stops()}`);
    }
    seen.add(reading.key);
    readings.push(reading);
    if (options.until?.(reading)) return readings;
    await page.keyboard.press("Tab");
    reading = await read(page);
  }
  throw new Error(`Tab did not leave the page or wrap within ${max} presses; stops ${stops()}`);
}

/**
 * The focused control, its region and whether it comes AFTER the previous stop of the same region in the region's visual reading order.
 * Regions: `top` (the navigation toggle, the context header with its work-mode control, a standalone work-mode row), `nav`, `panel` (the private
 * panel) and `area` (the rest of the main content). Inside a region two stops are compared at the children of their lowest common ancestor
 * (their boxes): the same row (at least half of the smaller height shared) reads start to end, different rows top to bottom. So a card grid is
 * compared card against card, not control against control, and a CSS `order` or grid placement that moves a box against the DOM order shows.
 */
export async function readTabStop(page: Page): Promise<Reading> {
  return page.evaluate(() => {
    const store = window as Window & { structuralPrev?: Partial<Record<string, Element>> };
    const previous = store.structuralPrev ?? (store.structuralPrev = {});
    const active = document.activeElement;
    if (!active || active === document.body) return { key: "", label: "", region: "other", problem: null, ended: true } as const;

    const regionOf = (element: Element) => {
      if (element.closest("#private-facilitator")) return "panel";
      if (element.closest("#workspace-nav")) return "nav";
      if (element.closest("#nav-toggle, .context-header, .app-content > .work-mode")) return "top";
      if (element.closest("#main-content")) return "area";
      return "other";
    };
    const boxOf = (node: Element): { left: number; top: number; right: number; bottom: number } | null => {
      let box: { left: number; top: number; right: number; bottom: number } | null = null;
      const merge = (next: { left: number; top: number; right: number; bottom: number }) => {
        box = box
          ? { left: Math.min(box.left, next.left), top: Math.min(box.top, next.top), right: Math.max(box.right, next.right), bottom: Math.max(box.bottom, next.bottom) }
          : next;
      };
      const rects = Array.from(node.getClientRects()).filter(rect => rect.width > 0 || rect.height > 0);
      if (rects.length) {
        for (const rect of rects) merge({ left: rect.left, top: rect.top, right: rect.right, bottom: rect.bottom });
        return box;
      }
      // `display: contents` has no box of its own: its children's boxes stand for it.
      for (const child of Array.from(node.children)) {
        const inner = boxOf(child);
        if (inner) merge(inner);
      }
      return box;
    };
    const lineage = (node: Element) => {
      const chain: Element[] = [];
      for (let at: Element | null = node; at; at = at.parentElement) chain.push(at);
      return chain;
    };
    const comesAfter = (before: Element, now: Element): boolean => {
      if (before.contains(now) || now.contains(before)) return true;
      const chain = lineage(before);
      let childNow: Element = now;
      while (childNow.parentElement && !chain.includes(childNow.parentElement)) childNow = childNow.parentElement;
      const common = childNow.parentElement;
      if (!common) return true;
      const childBefore = chain[chain.indexOf(common) - 1];
      // A sticky box is drawn where the scroll position holds it, not where the layout puts it (the open panel sticks to the top of the screen
      // and would overlap the area it follows): both boxes are read in their layout positions.
      const sticky = [childBefore, childNow].filter((box): box is HTMLElement => box instanceof HTMLElement && getComputedStyle(box).position === "sticky");
      const saved = sticky.map(box => box.style.position);
      for (const box of sticky) box.style.position = "relative";
      const a = boxOf(childBefore);
      const b = boxOf(childNow);
      sticky.forEach((box, index) => { box.style.position = saved[index]; });
      if (!a || !b) return true;
      const shared = Math.min(a.bottom, b.bottom) - Math.max(a.top, b.top);
      const smaller = Math.min(a.bottom - a.top, b.bottom - b.top);
      if (smaller > 0 && shared >= smaller / 2) {
        const direction = getComputedStyle(common).direction === "rtl" ? -1 : 1;
        return (b.left - a.left) * direction >= -1;
      }
      return (b.top + b.bottom) / 2 >= (a.top + a.bottom) / 2 - 1;
    };

    // Only real controls have a region: a scroll container Chrome makes focusable (`.screen`, the open panel) is no control and, being an
    // ancestor of the other regions, would hide their order.
    const region = active.matches("a[href], button, input, select, textarea, summary, [tabindex]") ? regionOf(active) : "other";
    const name = (active.getAttribute("aria-label") ?? active.textContent ?? "").trim().replace(/\s+/g, " ").slice(0, 40);
    const index = Array.from(document.querySelectorAll(active.tagName)).indexOf(active);
    const label = `${active.tagName.toLowerCase()}#${active.id}|${name}`;
    let problem: string | null = null;
    const before = previous[region];
    if (region !== "other" && before && before.isConnected && before !== active && !comesAfter(before, active)) {
      const beforeName = (before.getAttribute("aria-label") ?? before.textContent ?? "").trim().replace(/\s+/g, " ").slice(0, 40);
      problem = `${region}: focus moved from "${beforeName}" to "${name}" against the visual reading order`;
    }
    previous[region] = active;
    // The first stop of a region against the first stop of every region Tab reached before it: the regions' own visual order (top, navigation,
    // area, panel) must be the Tab order of their entries, so moving a whole region ahead of another is caught.
    if (region !== "other" && !previous[`first:${region}`]) {
      for (const earlier of ["top", "nav", "area", "panel"]) {
        const first = previous[`first:${earlier}`];
        if (first && first.isConnected && !comesAfter(first, active)) {
          problem ??= `region order: the first stop of ${region} ("${name}") is drawn before the first stop of ${earlier}, which Tab reached first`;
        }
      }
      previous[`first:${region}`] = active;
    }
    const at = active.getBoundingClientRect();
    return { key: `${label}|${index}`, label, region, problem, ended: false, at: `${Math.round(at.top)},${Math.round(at.left)}` } as const;
  });
}

/**
 * The focused control's visible centre is hit-tested WITHOUT scrolling (`elementFromPoint`): the control's box narrowed by the window and by
 * every clipping ancestor, then the topmost element at its centre must be the control, something inside it, or (for a field) its own label.
 * A control with no visible area, or covered, is a problem. Controls of 2px or less (visually hidden inputs) are not read.
 */
export async function readFocusCover(page: Page): Promise<Reading> {
  return page.evaluate(() => {
    const active = document.activeElement;
    if (!active || active === document.body) return { key: "", label: "", region: "other", problem: null, ended: true } as const;
    const name = (active.getAttribute("aria-label") ?? active.textContent ?? "").trim().replace(/\s+/g, " ").slice(0, 40);
    const index = Array.from(document.querySelectorAll(active.tagName)).indexOf(active);
    const label = `${active.tagName.toLowerCase()}#${active.id}|${name}`;
    let scroll = window.scrollY;
    for (let at: Element | null = active.parentElement; at; at = at.parentElement) scroll += at.scrollTop;
    const control = active.matches("a[href], button, input, select, textarea, summary, [tabindex]");
    const region = !control ? "other"
      : active.closest("#private-facilitator") ? "panel"
        : active.closest("#workspace-nav") ? "nav"
          : active.closest("#nav-toggle, .context-header, .app-content > .work-mode") ? "top"
            : active.closest("#main-content") ? "area" : "other";
    const result = (problem: string | null) => ({ key: `${label}|${index}`, label, region, problem, ended: false, scroll } as const);
    const rect = active.getBoundingClientRect();
    if (rect.width <= 2 || rect.height <= 2) return result(null);

    let left = Math.max(0, rect.left);
    let top = Math.max(0, rect.top);
    let right = Math.min(document.documentElement.clientWidth, rect.right);
    let bottom = Math.min(document.documentElement.clientHeight, rect.bottom);
    const viewport = `window ${document.documentElement.clientWidth}x${document.documentElement.clientHeight}`;
    const round = (value: number) => Math.round(value * 100) / 100;
    const clips = (overflow: string) => overflow !== "visible";
    const narrowedBy: string[] = [];
    for (let ancestor = active.parentElement; ancestor && ancestor !== document.documentElement; ancestor = ancestor.parentElement) {
      const { overflowX, overflowY } = getComputedStyle(ancestor);
      const box = ancestor.getBoundingClientRect();
      const describe = `${ancestor.tagName.toLowerCase()}#${ancestor.id}.${String(ancestor.className).slice(0, 40)} overflow ${overflowX}/${overflowY} port x ${round(box.left + ancestor.clientLeft)}..${round(box.left + ancestor.clientLeft + ancestor.clientWidth)} y ${round(box.top + ancestor.clientTop)}..${round(box.top + ancestor.clientTop + ancestor.clientHeight)}`;
      if (clips(overflowX)) {
        left = Math.max(left, box.left + ancestor.clientLeft);
        right = Math.min(right, box.left + ancestor.clientLeft + ancestor.clientWidth);
        narrowedBy.push(describe);
      }
      if (clips(overflowY)) {
        top = Math.max(top, box.top + ancestor.clientTop);
        bottom = Math.min(bottom, box.top + ancestor.clientTop + ancestor.clientHeight);
        narrowedBy.push(describe);
      }
    }
    if (right <= left || bottom <= top) {
      return result(`"${name}" has focus but no part of it lies in the visible scrollport (control x ${round(rect.left)}..${round(rect.right)} y ${round(rect.top)}..${round(rect.bottom)}, ${viewport}, visible x ${round(left)}..${round(right)} y ${round(top)}..${round(bottom)}, clipped by ${narrowedBy.join("; ")})`);
    }
    const hit = document.elementFromPoint((left + right) / 2, (top + bottom) / 2);
    const own = hit !== null && (hit === active || active.contains(hit) || (hit.closest("label") as HTMLLabelElement | null)?.control === active);
    if (own) return result(null);
    const covering = hit ? `${hit.tagName.toLowerCase()}${hit.id ? `#${hit.id}` : ""}` : "nothing";
    return result(`"${name}" has focus but ${covering} covers its visible centre`);
  });
}

export type Heading = { level: number; text: string };

/** Every rendered heading of the document in document order (`h1`-`h6` and `role=heading`, not hidden, not `aria-hidden` or inert). */
export async function readHeadings(page: Page): Promise<Heading[]> {
  return page.evaluate(() =>
    Array.from(document.querySelectorAll<HTMLElement>("h1, h2, h3, h4, h5, h6, [role='heading']"))
      .filter(element => element.checkVisibility({ checkVisibilityCSS: true }) && !element.closest("[aria-hidden='true'], [inert]"))
      .map(element => ({
        level: /^H[1-6]$/.test(element.tagName) ? Number(element.tagName[1]) : Number(element.getAttribute("aria-level") ?? 2),
        text: (element.textContent ?? "").trim().replace(/\s+/g, " ").slice(0, 60),
      })));
}

/** Exactly one level-one heading, and no heading more than one level deeper than the one before it (the document's first heading starts the tree). */
export function headingProblems(headings: Heading[]): string[] {
  const problems: string[] = [];
  const ones = headings.filter(heading => heading.level === 1).length;
  if (ones !== 1) problems.push(`expected exactly one h1, found ${ones}`);
  let previous = 0;
  for (const heading of headings) {
    if (previous > 0 && heading.level > previous + 1) problems.push(`h${previous} to h${heading.level} skips a level at "${heading.text}"`);
    previous = heading.level;
  }
  return problems;
}

/**
 * The one region `selector` names exists and is exposed as a live region: a `status`/`alert`/`log` role or an `aria-live` of `polite` or
 * `assertive` (an explicit `aria-live="off"` overrides the implicit setting of the role), rendered, and neither `hidden`, `inert` nor inside an
 * `aria-hidden` subtree (a hidden region is announced to nobody).
 */
export async function liveRegionProblems(page: Page, selector: string): Promise<string[]> {
  return page.evaluate(selector => {
    const found = document.querySelectorAll(selector);
    if (found.length !== 1) return [`${selector}: expected one live region, found ${found.length}`];
    const region = found[0];
    const problems: string[] = [];
    const role = region.getAttribute("role");
    const live = region.getAttribute("aria-live");
    const implicit = role !== null && ["status", "alert", "log"].includes(role) ? "polite" : "off";
    const effective = live !== null && ["polite", "assertive", "off"].includes(live) ? live : implicit;
    if (effective === "off") problems.push(`${selector}: not a live region (role ${role}, aria-live ${live}, effective off)`);
    if (region.closest("[hidden]")) problems.push(`${selector}: hidden`);
    if (region.closest("[aria-hidden='true']")) problems.push(`${selector}: aria-hidden`);
    if (region.closest("[inert]")) problems.push(`${selector}: inert`);
    if (!region.checkVisibility({ checkVisibilityCSS: true })) problems.push(`${selector}: not rendered`);
    return problems;
  }, selector);
}

/**
 * Starts recording the text of the region `selector` names (a MutationObserver on the body, so a re-created region is followed): the
 * sequence holds the text at the start and then every different text, `null` while the region is absent.
 */
export async function recordLiveText(page: Page, selector: string): Promise<void> {
  await page.evaluate(selector => {
    const store = window as Window & { structuralLive?: Record<string, (string | null)[]> };
    const texts = (store.structuralLive ??= {});
    const read = () => document.querySelector(selector)?.textContent ?? null;
    const sequence = (texts[selector] = [read()]);
    new MutationObserver(() => {
      const now = read();
      if (now !== sequence.at(-1)) sequence.push(now);
    }).observe(document.body, { childList: true, characterData: true, subtree: true });
  }, selector);
}

/** The texts recorded for `selector` since `recordLiveText`. */
export async function recordedLiveText(page: Page, selector: string): Promise<(string | null)[]> {
  return page.evaluate(selector => (window as Window & { structuralLive?: Record<string, (string | null)[]> }).structuralLive?.[selector] ?? [], selector);
}

/** A region that starts with `first` (`null`: whatever stands there) and changes its text at most `changes` times, never to an absent region. */
export function liveChangeProblems(sequence: (string | null)[], first: string | null, changes: number): string[] {
  const problems: string[] = [];
  if (first !== null && sequence[0] !== first) problems.push(`started as ${JSON.stringify(sequence[0])}, expected ${JSON.stringify(first)}`);
  if (sequence.includes(null)) problems.push("the region was absent while recording");
  if (sequence.length - 1 > changes) problems.push(`changed ${sequence.length - 1} times, expected at most ${changes}: ${JSON.stringify(sequence)}`);
  return problems;
}

export type TextNode = { tag: string; text: string };

/**
 * The heading, summary and sentence blocks of `scope` (its leaf `h2`-`h6`, `p`, `li`, `dt`, `dd`, `summary`, `legend`, rendered), without any
 * node that carries one of `exclude` (member-written text: the topic's title, purpose and the test's handles) and without anything inside
 * `apart` (a part read on its own).
 */
export async function readTextNodes(scope: Locator, exclude: string[], apart?: Locator): Promise<TextNode[]> {
  const skip = apart ? await apart.elementHandle() : null;
  try {
    return await scope.evaluateAll((roots, { exclude, skip }) => {
      const blocks = "h2, h3, h4, h5, h6, p, li, dt, dd, summary, legend";
      const seen = new Set<Element>();
      const nodes: { tag: string; text: string }[] = [];
      for (const root of roots) {
        for (const element of Array.from(root.querySelectorAll(blocks))) {
          if (seen.has(element) || element.querySelector(blocks) || !element.checkVisibility({ checkVisibilityCSS: true })) continue;
          if (skip?.contains(element)) continue;
          seen.add(element);
          const text = (element.textContent ?? "").trim().replace(/\s+/g, " ");
          if (exclude.some(part => text.includes(part))) continue;
          nodes.push({ tag: element.tagName.toLowerCase(), text });
        }
      }
      return nodes;
    }, { exclude, skip });
  } finally {
    await skip?.dispose();
  }
}

const HANGUL = /[\u3131-\u318E\uAC00-\uD7A3]/;
const ENGLISH_WORD = /[A-Za-z]{3,}/;

/**
 * Korean presence, not meaning: every heading-like node is non-empty, no node that has an English word is left without Hangul (an English
 * sentence), and at least `minimum` nodes carry Hangul. Whether the Korean says the right thing stays with a Korean reader.
 * `knownGaps` are the exact English texts a known product gap leaves in this part (server-composed text): they are returned as `gaps`, neither
 * as problems nor as Korean; any other English node is a problem, so a new one still shows.
 */
export function koreanPresence(nodes: TextNode[], minimum: number, knownGaps: readonly string[] = []): { problems: string[]; gaps: string[] } {
  const problems: string[] = [];
  const gaps: string[] = [];
  let korean = 0;
  for (const node of nodes) {
    const headingLike = /^(h[2-6]|summary|legend)$/.test(node.tag);
    if (headingLike && node.text === "") problems.push(`empty ${node.tag}`);
    if (HANGUL.test(node.text)) korean++;
    else if (knownGaps.includes(node.text)) gaps.push(node.text);
    else if (ENGLISH_WORD.test(node.text)) problems.push(`${node.tag} left in English: "${node.text.slice(0, 80)}"`);
  }
  if (korean < minimum) problems.push(`only ${korean} Korean nodes, expected at least ${minimum}`);
  return { problems, gaps };
}

/** The expected Korean sentences (exact text of a node) that no node carries: a catalog sentence that vanished from the render. */
export function missingExpected(nodes: TextNode[], expected: readonly string[]): string[] {
  return expected.filter(sentence => !nodes.some(node => node.text === sentence));
}

/**
 * Items only a person can confirm. They are attached as `human-pending-…` entries and listed by the experience report under
 * `Human confirmation pending (not passed)`; no check of this suite stands for them and none is ever reported as passed. The SM-C1/C2 human
 * waiver is carried forward unchanged.
 */
export const HUMAN_PENDING = [
  { name: "screen-reader-speech", pending: "Real screen-reader speech of the live regions (work-mode status, announcements) and of the focus and reading order", by: "screen-reader users", session: "14.10" },
  { name: "korean-meaning", pending: "The meaning of the Korean sentences on the overview, decision and evidence surfaces (the suite checks only that Korean is present)", by: "Korean-reading members", session: "13.9, 14.10" },
  { name: "sm-c2-affected-people", pending: "SM-C2 confirmation by the affected people (waived and carried forward; the existing SM-C1/C2 human waiver is unchanged)", by: "the affected people", session: "14.10, 13.9" },
] as const;

/** Attaches one `human-pending` entry per `HUMAN_PENDING` item to the running test. */
export async function attachHumanPending(testInfo: TestInfo): Promise<void> {
  for (const item of HUMAN_PENDING) {
    await testInfo.attach(`human-pending-${item.name}`, {
      body: JSON.stringify({ pending: item.pending, by: item.by, session: item.session, status: "pending" }),
      contentType: "application/json",
    });
  }
}

/**
 * A known product gap, listed (never passed) in the report next to the human items: `texts` stay English in the Korean render because the server
 * composes them. Fixing them is a wire or domain change and is not part of this suite.
 */
export async function attachKnownGap(testInfo: TestInfo, texts: string[]): Promise<void> {
  await testInfo.attach("human-pending-korean-summary-gap", {
    body: JSON.stringify({
      pending: `Server-composed context-summary headings are English in the Korean locale (known gap, not asserted as Korean): ${texts.join(", ")}`,
      by: "product owner (server-composed summary text)",
      session: "13.9",
      status: "pending",
    }),
    contentType: "application/json",
  });
}
