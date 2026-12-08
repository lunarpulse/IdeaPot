import { mkdtempSync, rmSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { randomUUID } from "node:crypto";
import { expect, test } from "@playwright/test";
import type { Browser, Locator, Page, Response, TestInfo } from "@playwright/test";
import {
  agreeOnWording, answeredSession, ask, askButton, askSession, commit, countPosts, decisionPanel, evidenceChoice, failNextRequest, form, formOutcome,
  jobDirectly, openDisclosure, openEvidence, openPrivatePanel, openSession, privatePanel, privatePanelToggle, privateSession, progressElapsed,
  progressLayout, progressLog, progressStatus, qaArticle, questionInput, ready, readyDecision, recordAnchor, registerMaterial, remaining,
  runBreadthDepthCheck, seedTopic, setupDecisionTopic, signIn, submitTo, suggestWording, uuid, wordingClarification, wordingError, wordingSession,
  workbench, workspaceNav,
} from "./support";
import type { JobFrame, ProgressLayout } from "./support";

const OWNER = "tracer_owner";
const OBSERVER = "tracer_observer";
const passwords: Record<string, string | undefined> = { [OWNER]: process.env.TRACER_OWNER_PASSWORD, [OBSERVER]: process.env.TRACER_OBSERVER_PASSWORD };
const questionLimit = Number(process.env.IDEAPOT_QUESTION_LIMIT ?? "10");
if (!process.env.IDEAPOT_CLI || Object.values(passwords).some(value => !value) || !process.env.TRACER_CONSULTANT_PASSWORD) {
  throw new Error("Set IDEAPOT_CLI and all three TRACER account passwords");
}
// The wording test asks for eight suggestions in one session; the others use fewer.
if (!Number.isSafeInteger(questionLimit) || questionLimit < 8) throw new Error("IDEAPOT_QUESTION_LIMIT must be an integer of at least 8");

// The test-kit server (AI_TEST_SCENARIO=fixed-answer) holds each stage of a job whose probe carries this marker for 1.2 s
// (crates/server/src/test_model.rs): a check's requested area names, a summary's chosen Q&A questions, a wording suggestion's topic title.
const SLOW_STAGES = "[ip-test:slow-stages]";
// The three sizes every job is measured at, in each display language.
const sizes = [{ width: 1280, height: 900 }, { width: 390, height: 844 }, { width: 320, height: 568 }];

type Job = "check" | "summary" | "wording";
/**
 * What one display language says (crates/web/src/i18n/{en,ko}.rs): the private panel and its tools disclosure, the busy label every job's control
 * reads, the seconds, the remaining questions, and per job its stage sentences in order and the names of its controls and landing sentences.
 */
type Language = {
  prefix: string;
  panel: (page: Page) => Locator;
  /** Opens the private panel when it is closed. */
  openPanel: (page: Page) => Promise<void>;
  tools: string;
  working: string; seconds: RegExp;
  remainingText: (left: number) => string;
  stages: Record<Job, string[]>;
  check: { opener: string; name: string; addArea: string; area: string; run: string; made: (n: number) => string };
  summary: { opener: string; name: string; include: string; run: string; made: string };
  wording: { request: string; recover: string; left: (n: number) => string; made: (n: number) => string };
};
const english: Language = {
  prefix: "",
  panel: privatePanel,
  openPanel: openPrivatePanel,
  tools: "More private tools",
  working: "Working…",
  seconds: /^(?:1 second|(?!1 )\d+ seconds)$/,
  remainingText: left => `Remaining questions: ${left}`,
  stages: {
    check: ["Gathering the topic context", "Waiting for the AI model", "Checking and saving the check"],
    summary: ["Gathering the topic context", "Waiting for the AI model", "Checking and saving the summary"],
    wording: ["Gathering the topic context", "Waiting for the AI model", "Checking and saving the suggestion"],
  },
  check: {
    opener: "Check breadth and depth", name: "Breadth and depth check", addArea: "Add area", area: "Area 1", run: "Run check",
    made: n => `Breadth and depth check ${n} is ready. Only you can see it.`,
  },
  summary: { opener: "Generate a summary", name: "Generate summary", include: "Include Q&A 1", run: "Generate summary", made: "Summary generated." },
  wording: {
    request: "Suggest clearer wording for decision wording v1", recover: "Request again to confirm",
    left: n => `Questions left in your private session: ${n}`, made: n => `AI suggestion ${n} is ready. Only you can see it.`,
  },
};
const koreanPanel = (page: Page) => page.getByRole("region", { name: "개인 질문 · AI 퍼실리테이터", exact: true });
const korean: Language = {
  prefix: "ko-",
  panel: koreanPanel,
  openPanel: async page => {
    const toggle = page.getByRole("button", { name: "개인 질문", exact: true });
    if ((await toggle.getAttribute("aria-expanded")) === "false") await toggle.click();
    await expect(toggle).toHaveAttribute("aria-expanded", "true");
    await expect(koreanPanel(page)).toBeVisible();
  },
  tools: "다른 비공개 도구",
  working: "처리 중…",
  seconds: /^\d+초$/,
  remainingText: left => `남은 질문: ${left}`,
  stages: {
    check: ["사안 맥락을 모으는 중", "AI 모델의 답을 기다리는 중", "점검 결과를 확인하고 저장하는 중"],
    summary: ["사안 맥락을 모으는 중", "AI 모델의 답을 기다리는 중", "요약을 확인하고 저장하는 중"],
    wording: ["사안 맥락을 모으는 중", "AI 모델의 답을 기다리는 중", "제안을 확인하고 저장하는 중"],
  },
  check: {
    opener: "폭과 깊이 점검", name: "폭과 깊이 점검", addArea: "영역 더하기", area: "영역 1", run: "점검 실행",
    made: n => `폭과 깊이 점검 ${n} 준비 완료. 나만 볼 수 있습니다.`,
  },
  summary: { opener: "요약 만들기", name: "요약 만들기", include: "Q&A 1 포함", run: "요약 만들기", made: "요약을 만들었습니다." },
  wording: {
    request: "결정 문구 v1에 더 분명한 문구 제안 받기", recover: "확인하려고 다시 요청",
    left: n => `내 비공개 세션에 남은 질문: ${n}`, made: n => `AI 제안 ${n} 준비 완료. 나만 볼 수 있습니다.`,
  },
};

/**
 * One topic owned by tracer_owner with tracer_observer as a member, processing approved; `prepare` runs its CLI commands before anyone signs in;
 * the owner signs in at 1280×900 on its evidence and claims area. With `clock` the page's timers run on Playwright's clock from its first load
 * (in real time until a test moves it).
 */
async function open(browser: Browser, label: string, prepare: (directory: string, topic: string) => void = () => {}, options: { clock?: boolean } = {}) {
  const directory = mkdtempSync(join(tmpdir(), `ideapot-progress-jobs-${label}-`));
  const context = await browser.newContext({ viewport: sizes[0] });
  const close = async () => { await context.close(); rmSync(directory, { recursive: true, force: true }); };
  try {
    const unique = randomUUID();
    const topic = seedTopic(directory, `progress-jobs-${label}-${unique}`, {
      owner: OWNER, title: `Progress of every job ${label} ${unique}`, purpose: `Show every AI job's stages ${unique}`, members: [OBSERVER], related: [],
    });
    prepare(directory, topic);
    const page = await context.newPage();
    if (options.clock) await page.clock.install();
    await signIn(page, OWNER, passwords[OWNER]!);
    await openEvidence(page, topic);
    return { unique, page, close };
  } catch (error) {
    await close();
    throw error;
  }
}

/** Switches `page` to Korean with the navigation's own control at 1280×900 (the private panel closed first, so the navigation is unfolded); the page reloads. */
async function switchToKorean(page: Page, settle: (page: Page) => Promise<void>) {
  await page.setViewportSize(sizes[0]);
  if ((await privatePanelToggle(page).getAttribute("aria-expanded")) === "true") await privatePanelToggle(page).click();
  await workspaceNav(page).getByRole("button", { name: "한국어로 보기", exact: true }).click();
  await expect(page.locator("html")).toHaveAttribute("lang", "ko");
  await settle(page);
}

/** Opens the private panel and its tools disclosure, then the on-demand form `opener` controls when it is closed; returns the form named `name`. */
async function openToolForm(page: Page, language: Language, opener: string, name: string): Promise<Locator> {
  await language.openPanel(page);
  const panel = language.panel(page);
  await openDisclosure(panel, language.tools);
  // The opener is the button of that name that controls the form's region (a summary's opener and submit share their Korean name).
  const toggle = panel.getByRole("button", { name: opener, exact: true }).and(page.locator("[aria-controls]"));
  if ((await toggle.getAttribute("aria-expanded")) === "false") await toggle.click();
  await expect(toggle).toHaveAttribute("aria-expanded", "true");
  const found = panel.getByRole("form", { name, exact: true });
  await expect(found).toBeVisible();
  return found;
}

type Box = { x: number; y: number; width: number; height: number };
const round = (value: number) => Math.round(value * 100) / 100;
const within = (inner: Box, outer: Box) => inner.x >= outer.x - 0.5 && inner.y >= outer.y - 0.5
  && inner.x + inner.width <= outer.x + outer.width + 0.5 && inner.y + inner.height <= outer.y + outer.height + 0.5;

/** One press of a job's control, measured. */
type Run = {
  job: Job; window: string; base: string;
  /** Where the line is read: the private panel (whose box the control and line must stay in) or the decision screen's suggestions region. */
  scope: Locator; inPanel: boolean;
  /** The control pressed and the id of the control whose row the line follows. */
  control: Locator; controlId: string;
};

// While a job runs its line adds at most two lines of meta text (2 × 18.85 px) below the control's row, to 1 px. Only English at the 320px
// window may take a third (12.29 S4, the unit is spelled out as `12 seconds`): a long stage and the unbroken seconds do not share a line there.
const TWO_LINES = 37.7;
const THREE_LINES = 56.55;

/**
 * The numbers one stage's reading is judged by, against the reading before the press (px, rounded to 0.01): the control's top, bottom and width
 * moves, its height and how far its row exceeds it (and the row's height move); the line's offset below the row, its left edge and width against
 * the row's, its height, lines and overflow; how far the content below moved (the bottom of the line's parent); and whether the control and line
 * are inside the scope's box and the window.
 */
type Measured = {
  stage: string; elapsed: string | null; label: string; placement: string;
  controlTop: number; controlBottom: number; controlWidth: number; controlHeight: number; rowOverControl: number; rowHeight: number;
  lineGap: number; lineLeft: number; lineWidth: number; lineHeight: number; lines: number; lineOverflows: boolean; shift: number;
  inScope: boolean; inWindow: boolean;
};

const bottom = (box: Box) => box.y + box.height;

function numbers(reading: ProgressLayout, before: ProgressLayout, viewport: Box): Measured {
  return {
    stage: reading.status, elapsed: reading.elapsed, label: reading.buttonLabel, placement: reading.placement,
    controlTop: round(reading.button.y - before.button.y), controlBottom: round(bottom(reading.button) - bottom(before.button)),
    controlWidth: round(reading.button.width - before.button.width), controlHeight: round(reading.button.height),
    rowOverControl: round(reading.row.height - reading.button.height), rowHeight: round(reading.row.height - before.row.height),
    lineGap: round(reading.line.y - bottom(reading.row)), lineLeft: round(reading.line.x - reading.row.x), lineWidth: round(reading.line.width - reading.row.width),
    lineHeight: round(reading.line.height), lines: round(reading.lines), lineOverflows: reading.lineOverflows,
    shift: round(bottom(reading.container) - bottom(before.container)),
    inScope: within(reading.button, reading.scope) && within(reading.line, reading.scope),
    inWindow: within(reading.button, viewport) && within(reading.line, viewport),
  };
}

/**
 * `reading`, taken while `stage` is shown, keeps the control as it was before the press and puts the line right below its row: the status (polite)
 * says the stage alone and the line holds no other id, the seconds are outside it and the focus is not in the line; the control (busy, `Working…`)
 * keeps its top, bottom and width to 1px and its row is no taller than it (unwrapped, unchanged); the line starts at the row's bottom, spans the
 * row's width, in at most two lines (three for English at 320px, where the spelled-out unit needs a third) without running past its box, so the content below moves by those lines only; control and line are inside the
 * window and, for a panel's form, inside the panel's box. Soft, so every window and language is measured before the test fails.
 */
function lineHolds(reading: ProgressLayout, measured: Measured, language: Language, run: Run, stage: string, what: string) {
  const allowThirdLine = language.prefix === "" && run.window.startsWith("320x568");
  const lines = allowThirdLine ? 3.01 : 2.01;
  const shift = (allowThirdLine ? THREE_LINES : TWO_LINES) + 1;
  expect.soft(reading.control, what).toBe(run.controlId);
  expect.soft(reading.placement, `${what}: the line follows the control's row`).toBe("below");
  expect.soft(reading.status, what).toBe(stage);
  expect.soft(reading.elapsed, what).toMatch(language.seconds);
  expect.soft(reading.elapsedInStatus, what).toBe(false);
  expect.soft([null, "polite"], `${what}: the status is polite`).toContain(reading.statusLive);
  expect.soft(reading.lineIds, `${what}: ids in the line`).toEqual([`${run.base}-progress-line`, `${run.base}-progress`]);
  expect.soft(reading.focusInLine, what).toBe(false);
  expect.soft(reading.buttonLabel, what).toBe(language.working);
  expect.soft(reading.buttonBusy, what).toBe("true");
  expect.soft(Math.abs(measured.controlTop), `${what}: control top moved`).toBeLessThanOrEqual(1);
  expect.soft(Math.abs(measured.controlBottom), `${what}: control bottom moved`).toBeLessThanOrEqual(1);
  expect.soft(Math.abs(measured.controlWidth), `${what}: control width changed`).toBeLessThanOrEqual(1);
  expect.soft(Math.abs(measured.rowHeight), `${what}: row height changed`).toBeLessThanOrEqual(1);
  expect.soft(measured.rowOverControl, `${what}: row taller than the control`).toBeLessThanOrEqual(1);
  expect.soft(measured.lineGap, `${what}: line top below the row`).toBeGreaterThanOrEqual(-0.5);
  expect.soft(measured.lineGap, `${what}: line right below the row`).toBeLessThanOrEqual(1);
  expect.soft(Math.abs(measured.lineLeft), `${what}: line left edge`).toBeLessThanOrEqual(1);
  expect.soft(Math.abs(measured.lineWidth), `${what}: line width`).toBeLessThanOrEqual(1);
  expect.soft(measured.lines, `${what}: line count`).toBeLessThanOrEqual(lines);
  expect.soft(measured.lineOverflows, `${what}: line overflows`).toBe(false);
  expect.soft(measured.shift, `${what}: content below moved up`).toBeGreaterThanOrEqual(-0.5);
  expect.soft(measured.shift, `${what}: content below moved down`).toBeLessThanOrEqual(shift);
  expect.soft(measured.inWindow, `${what}: control and line in the window`).toBe(true);
  if (run.inPanel) expect.soft(measured.inScope, `${what}: control and line in the panel`).toBe(true);
}

/**
 * Brings `run`'s control to the middle of the window (room below it for the line), reads its row and line with nothing under way (the line takes
 * no height), presses it, checks that the busy control's whole accessible name is the busy label, and reads its row and line at each stage (each
 * reading in one frame, polled often enough to see each 1.2 s stage); the numbers go to a `jobs-layout-` attachment and the log, then each stage
 * is judged (`lineHolds`). Returns the reading before the press.
 */
async function pressAndMeasure(page: Page, language: Language, run: Run, testInfo: TestInfo): Promise<ProgressLayout> {
  const viewport = { x: 0, y: 0, ...page.viewportSize()! };
  const stages = language.stages[run.job];
  await run.control.evaluate(element => element.scrollIntoView({ block: "center" }));
  await expect(run.control).toBeInViewport();
  await expect(run.control).toBeEnabled();
  await expect(progressStatus(page, run.scope, run.base)).toHaveText("");
  await expect(progressElapsed(page, run.scope, run.base)).toHaveCount(0);
  const before = await progressLayout(run.scope, run.base);
  expect(before.control).toBe(run.controlId);
  expect.soft(before.placement, `${run.window} before: the line follows the control's row`).toBe("below");
  expect.soft(before.line.height, `${run.window} before: the idle line takes no height`).toBeLessThanOrEqual(0.5);
  expect.soft(within(before.button, viewport), `${run.window} before: control in the window`).toBe(true);
  if (run.inPanel) expect.soft(within(before.button, before.scope), `${run.window} before: control in the panel`).toBe(true);

  await run.control.click();
  // Found by its id, not by its idle name: nothing hidden may add to the busy label in the control's name.
  await expect(page.locator(`#${run.controlId}`)).toHaveAccessibleName(language.working);
  const during = new Map<string, ProgressLayout>();
  await expect.poll(async () => {
    const reading = await progressLayout(run.scope, run.base);
    if (reading.status && !during.has(reading.status)) during.set(reading.status, reading);
    return [...during.keys()];
  }, { intervals: [50] }).toEqual(stages);
  const judged = [...during].map(([stage, reading]) => ({ stage, reading, measured: numbers(reading, before, viewport) }));
  const report = { job: run.job, window: run.window, control: run.controlId, numbers: judged.map(entry => entry.measured), before, during: Object.fromEntries(during) };
  await testInfo.attach(`jobs-layout-${run.job}-${run.window}`, { body: JSON.stringify(report, null, 2), contentType: "application/json" });
  console.log(`[jobs-layout] ${run.job} ${run.window} ${run.controlId} ${JSON.stringify(report.numbers)}`);
  for (const { stage, reading, measured } of judged) lineHolds(reading, measured, language, run, stage, `${run.job} ${run.window} ${stage}`);
  return before;
}

/**
 * Once the job has landed and its line is empty again: the line takes no height and what lies below the control's row is where it was before the
 * press (to half a pixel).
 */
async function lineSettled(run: Run, before: ProgressLayout, testInfo: TestInfo): Promise<void> {
  const after = await progressLayout(run.scope, run.base);
  const settled = {
    lineHeight: round(after.line.height),
    belowRow: round((bottom(after.container) - bottom(after.row)) - (bottom(before.container) - bottom(before.row))),
  };
  await testInfo.attach(`jobs-layout-${run.job}-${run.window}-after`, { body: JSON.stringify({ settled, after }, null, 2), contentType: "application/json" });
  console.log(`[jobs-layout] ${run.job} ${run.window} after ${JSON.stringify(settled)}`);
  expect.soft(after.placement, `${run.window} after: the line follows the control's row`).toBe("below");
  expect.soft(settled.lineHeight, `${run.window} after: the idle line takes no height`).toBeLessThanOrEqual(0.5);
  expect.soft(Math.abs(settled.belowRow), `${run.window} after: content below back in place`).toBeLessThanOrEqual(0.5);
}

// Seconds of the page's own timers run in a moment while a stage lasts: more than a stage held for 1.2 s can show without the page's tick.
const OWN_TICKS = 7;
// Real seconds that may also pass between the reading before the timers run and the one right after (the page's clock keeps flowing once it
// was moved, and a loaded machine is slow to read), with room for rounding; a tick faster than one second adds far more than this.
const REAL_SLACK = 3;

/**
 * The line's own one-second tick for the job `control` starts, read where its line stands (`scope`, `base`), on a page whose clock is
 * Playwright's (`open` or `setupDecisionTopic` with `clock`). The control is pressed and the line is read, stage and seconds in one reading,
 * until the job has landed (the line is empty again). The first time a stage is seen, `OWN_TICKS` seconds of the page's timers run in a
 * moment, and the very next reading, when it is still that stage, must show that many seconds more: the server's seconds of a stage do not
 * change while the stage lasts and it sends no heartbeat, so only the page's own tick adds them, one per second (a dead tick adds none, a
 * faster one adds far more than `REAL_SLACK` beyond; a real second may pass between the two readings). A stage lasts 1.2 s of real time, which
 * the page's clock does not hold, so a stage that ended before that reading is no evidence and the next one gets the chance; one stage
 * showing the count is enough.
 */
async function pressAndCountOwnTicks(page: Page, control: Locator, scope: Locator, base: string, job: string): Promise<void> {
  const seconds = (reading: ProgressLayout) => Number(/\d+/.exec(reading.elapsed ?? "")?.[0]);
  const run = new Set<string>();
  const tried: { stage: string; before: number; after: number | null }[] = [];
  let moved: { stage: string; before: number } | undefined;
  await control.click();
  await expect.poll(async () => {
    const reading = await progressLayout(scope, base);
    if (!reading.status) return tried.length > 0 || moved !== undefined;
    if (moved) {
      tried.push({ ...moved, after: reading.status === moved.stage ? seconds(reading) : null });
      moved = undefined;
    }
    if (!run.has(reading.status)) {
      run.add(reading.status);
      moved = { stage: reading.status, before: seconds(reading) };
      await page.clock.runFor(OWN_TICKS * 1000);
    }
    return false;
  }, { message: `${job}: the job lands`, intervals: [50], timeout: 30_000 }).toBe(true);
  const counted = tried.some(({ before, after }) => after !== null && after - before >= OWN_TICKS && after - before <= OWN_TICKS + REAL_SLACK);
  expect(counted, `${job}: the line's own seconds tick (seconds before and after ${OWN_TICKS} s of timers, per stage: ${JSON.stringify(tried)})`).toBe(true);
}

test("the breadth and depth check shows its stages below Run check without moving it, in English and Korean at 1280×900, 390×844 and 320×568", async ({ browser }, testInfo) => {
  test.setTimeout(240_000);
  const fixture = await open(browser, "check");
  try {
    const { page } = fixture;
    await openSession(page);
    let left = questionLimit;
    let made = 0;
    for (const language of [english, korean]) {
      if (language === korean) await switchToKorean(page, ready);
      for (const size of sizes) {
        await page.setViewportSize(size);
        const window = `${language.prefix}${size.width}x${size.height}`;
        const checkForm = await openToolForm(page, language, language.check.opener, language.check.name);
        // The check's probe is its requested area names: one carrying the marker holds each stage.
        await checkForm.getByRole("button", { name: language.check.addArea, exact: true }).click();
        await checkForm.getByRole("textbox", { name: language.check.area, exact: true }).fill(`Pilot scope ${SLOW_STAGES}`);
        const run: Run = {
          job: "check", window, base: "breadth-depth", scope: language.panel(page), inPanel: true,
          control: checkForm.getByRole("button", { name: language.check.run, exact: true }), controlId: "breadth-depth-submit",
        };
        const before = await pressAndMeasure(page, language, run, testInfo);
        // The check lands as before, one question used; its line is empty again, with no height, once the form is opened anew.
        left -= 1;
        made += 1;
        await expect(language.panel(page).getByText(language.remainingText(left), { exact: true })).toBeVisible();
        await expect(formOutcome(page, "breadth-depth")).toHaveText(language.check.made(made));
        await openToolForm(page, language, language.check.opener, language.check.name);
        await expect(progressStatus(page, language.panel(page), "breadth-depth")).toHaveText("");
        await expect(progressElapsed(page, language.panel(page), "breadth-depth")).toHaveCount(0);
        await lineSettled(run, before, testInfo);
      }
    }
  } finally {
    await fixture.close();
  }
});

test("the summary shows its stages below Generate summary without moving it, in English and Korean at 1280×900, 390×844 and 320×568", async ({ browser }, testInfo) => {
  test.setTimeout(240_000);
  const fixture = await open(browser, "summary");
  try {
    const { page } = fixture;
    // The summary's probe is the questions of the Q&A it summarizes: this question carries the marker (and is held at each stage itself).
    const { session } = await ask<{ remaining: number }>(page, `Which stage is the summarized question in ${SLOW_STAGES} ${fixture.unique}?`);
    expect(session.remaining).toBe(questionLimit - 1);
    let left = session.remaining;
    for (const language of [english, korean]) {
      if (language === korean) await switchToKorean(page, ready);
      for (const size of sizes) {
        await page.setViewportSize(size);
        const window = `${language.prefix}${size.width}x${size.height}`;
        const summaryForm = await openToolForm(page, language, language.summary.opener, language.summary.name);
        await summaryForm.getByRole("checkbox", { name: language.summary.include, exact: true }).check();
        const run: Run = {
          job: "summary", window, base: "sharing-summary", scope: language.panel(page), inPanel: true,
          control: summaryForm.getByRole("button", { name: language.summary.run, exact: true }), controlId: "sharing-summary-submit",
        };
        const before = await pressAndMeasure(page, language, run, testInfo);
        left -= 1;
        await expect(language.panel(page).getByText(language.remainingText(left), { exact: true })).toBeVisible();
        await expect(formOutcome(page, "sharing-summary")).toHaveText(language.summary.made);
        await openToolForm(page, language, language.summary.opener, language.summary.name);
        await expect(progressStatus(page, language.panel(page), "sharing-summary")).toHaveText("");
        await expect(progressElapsed(page, language.panel(page), "sharing-summary")).toHaveCount(0);
        await lineSettled(run, before, testInfo);
      }
    }
  } finally {
    await fixture.close();
  }
});

test("the wording suggestion shows its stages below its request and its confirmation without moving them, in English and Korean at 1280×900, 390×844 and 320×568", async ({ browser }, testInfo) => {
  test.setTimeout(300_000);
  // The wording suggestion's probe is the topic's title (it has no text of the requester's own): this label puts the marker in it.
  const fixture = await setupDecisionTopic(browser, `progress-wording-${SLOW_STAGES}`, () => {});
  try {
    const [owner] = fixture.pages;
    await agreeOnWording(fixture, "Agree");
    await openSession(owner);
    const region = wordingClarification(owner);
    let left = questionLimit;
    let made = 0;
    /** The press of `control` measured, and its landing: the next suggestion is ready, one question used and the line empty, with no height. */
    const suggest = async (language: Language, control: Locator, controlId: string, window: string) => {
      await expect(region.getByText(language.wording.left(left), { exact: true })).toBeVisible();
      const run: Run = { job: "wording", window, base: "wording-clarification", scope: region, inPanel: false, control, controlId };
      const before = await pressAndMeasure(owner, language, run, testInfo);
      left -= 1;
      made += 1;
      await expect(region.getByText(language.wording.made(made), { exact: true })).toBeVisible();
      await expect(region.getByText(language.wording.left(left), { exact: true })).toBeVisible();
      await expect(progressStatus(owner, region, "wording-clarification")).toHaveText("");
      await expect(progressElapsed(owner, region, "wording-clarification")).toHaveCount(0);
      await lineSettled(run, before, testInfo);
    };
    for (const language of [english, korean]) {
      if (language === korean) await switchToKorean(owner, readyDecision);
      const request = region.getByRole("button", { name: language.wording.request, exact: true });
      for (const size of sizes) {
        await owner.setViewportSize(size);
        await suggest(language, request, "wording-clarification-request", `${language.prefix}${size.width}x${size.height}`);
      }
      // At 320×568 a request whose answer never arrives (it never reached the server) shows the confirmation; the line then follows its row.
      const lost = await failNextRequest(owner, "suggest_wording_clarification");
      await request.click();
      await expect(wordingError(owner)).toBeVisible();
      lost();
      const recover = region.getByRole("button", { name: language.wording.recover, exact: true });
      await suggest(language, recover, "wording-clarification-recover", `${language.prefix}320x568-confirm`);
      await expect(recover).toHaveCount(0);
    }
  } finally {
    await fixture.close();
  }
});

// The wire's codes (crates/wire/src/progress.rs): the three jobs' kinds, the stages (the saving stage's quoted, as a frame carries it, since
// `Recording…` is an ordinary busy label) and the seconds' key.
const codes = ["ShareSummary", "BreadthDepthCheck", "WordingClarification", "ContextAssembly", "ModelWait", '"Recording"', "elapsed_s"];
// Every stage sentence any of the three jobs shows (crates/web/src/i18n/en.rs).
const everyStage = [...new Set(Object.values(english.stages).flat())];
// The test-kit model fails a job carrying this marker in its requester's own text as unavailable after 3 s (crates/server/src/test_model.rs):
// a check's area names, a wording suggestion's decision wording (written by whoever proposed it).
const MODEL_TIMEOUT = "[ip-test:model-timeout]";
// Every job's own sentence for an admitted model call that gave no usable result (crates/web/src/i18n/en.rs `ModelCallUnavailable`): one question was used.
const modelCallUnavailable = "The AI call did not produce a usable result. One question was used. Your input is kept.";
// The private question's stages (crates/web/src/i18n/en.rs).
const questionStages = ["Gathering the topic context", "Waiting for the AI model", "Checking and saving the answer"];
/** The part of the private session these tests read. */
type Session = {
  session_id: string; remaining: number; turns: { turn_id: string; question: string }[];
  breadth_depth_checks?: { check_id: string }[]; summaries?: { summary_id: string }[]; wording_clarifications?: unknown[];
};
type Progress = Extract<JobFrame, { frame: "Progress" }>;
/** A POST to the job server function `endpoint`. */
const isJob = (endpoint: string) => (response: Response) => response.request().method() === "POST" && response.url().includes(endpoint);

/**
 * Nothing of another member's jobs is on `page`: none of `secrets` (their own text), no stage sentence and no stage code in its markup,
 * accessibility tree or title, and its own lines of the three jobs are empty.
 */
async function nothingOfTheJobs(page: Page, secrets: string[], when: string) {
  const surfaces = { markup: await page.content(), tree: await page.locator("body").ariaSnapshot(), title: await page.title() };
  for (const [name, surface] of Object.entries(surfaces)) {
    for (const secret of [...secrets, ...everyStage, ...codes]) expect(surface, `${when}: ${name}`).not.toContain(secret);
  }
  for (const [scope, base] of [[privatePanel(page), "breadth-depth"], [privatePanel(page), "sharing-summary"], [wordingClarification(page), "wording-clarification"]] as const) {
    await expect(progressStatus(page, scope, base), `${when}: ${base}`).toHaveText("");
    await expect(progressElapsed(page, scope, base), `${when}: ${base}`).toHaveCount(0);
  }
}

/**
 * The whole stream of a job sent directly (`jobDirectly`): the three stages in order, each frame codes and whole non-decreasing seconds only
 * (exactly these keys, `job` the job's kind, none of `secrets` and no identifier), then one `Completed`, last, answering with the session.
 */
function wireHolds(frames: JobFrame[], job: string, secrets: string[]): Session {
  expect(frames, JSON.stringify(frames)).toHaveLength(4);
  const progress = frames.slice(0, 3).filter((frame): frame is Progress => frame.frame === "Progress");
  expect(progress.map(frame => frame.stage), job).toEqual(["ContextAssembly", "ModelWait", "Recording"]);
  for (const frame of progress) {
    expect(Object.keys(frame).sort()).toEqual(["elapsed_s", "frame", "job", "schema_version", "stage"]);
    expect(frame).toMatchObject({ schema_version: 1, job });
    expect(Number.isInteger(frame.elapsed_s), JSON.stringify(frame)).toBe(true);
    const text = JSON.stringify(frame);
    for (const secret of [...secrets, ...everyStage]) expect(text).not.toContain(secret);
    expect(text).not.toMatch(uuid);
  }
  const [first, second, third] = progress.map(frame => frame.elapsed_s);
  expect(first).toBeGreaterThanOrEqual(0);
  expect(second).toBeGreaterThanOrEqual(Math.max(first, 1));
  expect(third).toBeGreaterThanOrEqual(Math.max(second, 2));
  expect(Object.keys(frames[3]).sort()).toEqual(["frame", "outcome", "schema_version"]);
  return answeredSession<Session>(frames);
}

test("another member sees no stage of any job", async ({ browser }) => {
  test.setTimeout(300_000);
  // The topic title carries the marker for the wording suggestion's stages; the check's area and the summarized question carry their own.
  const fixture = await setupDecisionTopic(browser, `progress-members-${SLOW_STAGES}`, () => {});
  try {
    const [owner, observer] = fixture.pages;
    await agreeOnWording(fixture, "Agree");
    // Both related members on the decision screen at 1280×900 with their private sessions open and the check and summary forms shown: every
    // job's line is on each page.
    for (const page of [owner, observer]) {
      await page.setViewportSize(sizes[0]);
      await openSession(page);
    }
    const area = `Members' pilot scope ${SLOW_STAGES} ${fixture.unique}`;
    const question = `Which stage is the members' summarized question in ${SLOW_STAGES} ${fixture.unique}?`;
    const secrets = [area, question, "Synthetic clarified wording", "Breadth and depth check 1", "AI summary 1"];
    const { session: asked } = await ask<Session>(owner, question);
    for (const page of [owner, observer]) {
      await openToolForm(page, english, english.check.opener, english.check.name);
      await openToolForm(page, english, english.summary.opener, english.summary.name);
    }
    const observerPosts = ["check_topic_breadth_depth", "generate_sharing_summary", "suggest_wording_clarification"].map(endpoint => countPosts(observer, endpoint));
    const logs = async (page: Page) => ({ check: await progressLog(page, "breadth-depth"), summary: await progressLog(page, "sharing-summary"), wording: await progressLog(page, "wording-clarification") });
    const ownerLogs = await logs(owner);
    const observerLogs = await logs(observer);
    let left = asked.remaining;

    // The check: while the requester waits for the model, the other member's page shows nothing of it.
    const checkForm = await openToolForm(owner, english, english.check.opener, english.check.name);
    await checkForm.getByRole("button", { name: english.check.addArea, exact: true }).click();
    await checkForm.getByRole("textbox", { name: english.check.area, exact: true }).fill(area);
    const checked = owner.waitForResponse(isJob("check_topic_breadth_depth"));
    await checkForm.getByRole("button", { name: english.check.run, exact: true }).click();
    await expect(progressStatus(owner, privatePanel(owner), "breadth-depth")).toHaveText(english.stages.check[1]);
    await nothingOfTheJobs(observer, secrets, "while checked");
    const checkResponse = await checked;
    await expect(formOutcome(owner, "breadth-depth")).toHaveText(english.check.made(1));
    left -= 1;
    await expect(privatePanel(owner).getByText(english.remainingText(left), { exact: true })).toBeVisible();
    expect(await ownerLogs.check()).toEqual([...english.stages.check, ""]);

    // The summary of the question.
    const summaryForm = await openToolForm(owner, english, english.summary.opener, english.summary.name);
    await summaryForm.getByRole("checkbox", { name: english.summary.include, exact: true }).check();
    const summarized = owner.waitForResponse(isJob("generate_sharing_summary"));
    await summaryForm.getByRole("button", { name: english.summary.run, exact: true }).click();
    await expect(progressStatus(owner, privatePanel(owner), "sharing-summary")).toHaveText(english.stages.summary[1]);
    await nothingOfTheJobs(observer, secrets, "while summarized");
    const summaryResponse = await summarized;
    await expect(formOutcome(owner, "sharing-summary")).toHaveText(english.summary.made);
    left -= 1;
    await expect(privatePanel(owner).getByText(english.remainingText(left), { exact: true })).toBeVisible();
    expect(await ownerLogs.summary()).toEqual([...english.stages.summary, ""]);

    // The wording suggestion.
    const suggested = owner.waitForResponse(isJob("suggest_wording_clarification"));
    await wordingClarification(owner).getByRole("button", { name: english.wording.request, exact: true }).click();
    await expect(progressStatus(owner, wordingClarification(owner), "wording-clarification")).toHaveText(english.stages.wording[1]);
    await nothingOfTheJobs(observer, secrets, "while suggested");
    const wordingResponse = await suggested;
    const suggestedSession = await wordingSession<Session>(owner, wordingResponse);
    left -= 1;
    expect(suggestedSession.remaining).toBe(left);
    expect(await ownerLogs.wording()).toEqual([...english.stages.wording, ""]);

    await nothingOfTheJobs(observer, secrets, "after the three jobs");
    for (const log of Object.values(observerLogs)) expect(await log()).toEqual([]);
    for (const posts of observerPosts) expect(posts()).toBe(0);

    // The wire: each job's own request, sent directly with the requester's cookies as a new command and read whole once it ended; each uses one
    // more question. A summary with nothing chosen is refused before any stage and uses none.
    const sent = (response: Response) => response.request().postDataJSON();
    const checkBody = sent(checkResponse);
    const summaryBody = sent(summaryResponse);
    const wordingBody = sent(wordingResponse);
    const sessionId: string = checkBody.request.session_id;
    const wired: [Response, unknown, string][] = [
      [checkResponse, { request: { ...checkBody.request, command_id: randomUUID() } }, "BreadthDepthCheck"],
      [summaryResponse, { ...summaryBody, command_id: randomUUID() }, "ShareSummary"],
      [wordingResponse, { request: { ...wordingBody.request, command_id: randomUUID() } }, "WordingClarification"],
    ];
    for (const [response, body, job] of wired) {
      const session = wireHolds(await jobDirectly(owner, response.request(), body), job, [area, question, sessionId, fixture.unique]);
      left -= 1;
      expect(session.session_id).toBe(sessionId);
      expect(session.remaining, job).toBe(left);
    }
    expect(await jobDirectly(owner, summaryResponse.request(), { ...summaryBody, command_id: randomUUID(), turn_ids: [] }))
      .toEqual([{ frame: "Completed", schema_version: 1, outcome: { Refused: "Denied" } }]);
    expect((await privateSession<Session>(owner))?.remaining).toBe(left);

    // Neither page saw the direct jobs.
    expect(await ownerLogs.check()).toEqual([...english.stages.check, ""]);
    expect(await ownerLogs.summary()).toEqual([...english.stages.summary, ""]);
    expect(await ownerLogs.wording()).toEqual([...english.stages.wording, ""]);
    await nothingOfTheJobs(observer, secrets, "after the direct jobs");
    for (const log of Object.values(observerLogs)) expect(await log()).toEqual([]);
    for (const posts of observerPosts) expect(posts()).toBe(0);
  } finally {
    await fixture.close();
  }
});

test("a model timeout ends each job's progress as that job's own error with the input kept, and trying again works", async ({ browser }) => {
  test.setTimeout(300_000);
  // The check carries the timeout marker in its area name. The wording suggestion carries it in the decision wording, its stages' marker in the
  // topic title. (A summary cannot carry it: its marker is looked for in the chosen Q&A's question, and a question carrying it never gets an answer
  // to choose; the summary's timeout is proven by the server tests, ai_jobs_progress_access.)
  const fixture = await setupDecisionTopic(browser, `progress-timeout-${SLOW_STAGES}`, () => {});
  try {
    const [owner] = fixture.pages;
    await agreeOnWording(fixture, "Agree", { wording: `Officialize a bounded pilot ${MODEL_TIMEOUT} ${fixture.unique}` });
    await owner.setViewportSize(sizes[0]);
    await openSession(owner);
    let left = questionLimit;
    await expect(privatePanel(owner).getByText(english.remainingText(left), { exact: true })).toBeVisible();

    // The check: the model wait is shown while it lasts; then the check's own refusal, as an alert, once the line is empty; the areas stay.
    const checkForm = await openToolForm(owner, english, english.check.opener, english.check.name);
    const checkLog = await progressLog(owner, "breadth-depth");
    const areaBox = checkForm.getByRole("textbox", { name: english.check.area, exact: true });
    const late = `Late pilot scope ${SLOW_STAGES} ${MODEL_TIMEOUT}`;
    await checkForm.getByRole("button", { name: english.check.addArea, exact: true }).click();
    await areaBox.fill(late);
    const failedCheck = owner.waitForResponse(isJob("check_topic_breadth_depth"));
    await checkForm.getByRole("button", { name: english.check.run, exact: true }).click();
    await expect(progressStatus(owner, privatePanel(owner), "breadth-depth")).toHaveText(english.stages.check[1]);
    await expect(checkForm.getByRole("alert")).toHaveText(modelCallUnavailable);
    await expect(progressStatus(owner, privatePanel(owner), "breadth-depth")).toHaveText("");
    await expect(progressElapsed(owner, privatePanel(owner), "breadth-depth")).toHaveCount(0);
    expect([[english.stages.check[0], english.stages.check[1], ""], [english.stages.check[1], ""]]).toContainEqual(await checkLog());
    // A refusal is the stream's outcome, so its response is a 200.
    expect((await failedCheck).ok()).toBe(true);
    await expect(areaBox).toHaveValue(late);
    await expect(checkForm.getByRole("button", { name: english.check.run, exact: true })).toBeEnabled();
    left -= 1;
    await expect(privatePanel(owner).getByText(english.remainingText(left), { exact: true })).toBeVisible();
    await expect(privatePanel(owner).getByRole("heading", { name: "Breadth and depth check 1", exact: true })).toHaveCount(0);
    // The kept area without the markers, from the same form: the check is made and uses one.
    await areaBox.fill(`Pilot scope ${fixture.unique}`);
    const { response: checked } = await runBreadthDepthCheck<unknown, Session>(owner);
    left -= 1;
    expect(checked.remaining).toBe(left);
    await expect(formOutcome(owner, "breadth-depth")).toHaveText(english.check.made(1));
    await expect(privatePanel(owner).getByText(english.remainingText(left), { exact: true })).toBeVisible();

    // The wording suggestion: the same, with its own refusal in its region; the failed request used one, and the request can be sent again.
    const region = wordingClarification(owner);
    const wordingLog = await progressLog(owner, "wording-clarification");
    const request = region.getByRole("button", { name: english.wording.request, exact: true });
    const failedWording = owner.waitForResponse(isJob("suggest_wording_clarification"));
    await request.click();
    await expect(progressStatus(owner, region, "wording-clarification")).toHaveText(english.stages.wording[1]);
    await expect(wordingError(owner)).toHaveText(modelCallUnavailable);
    await expect(wordingError(owner)).toHaveAttribute("role", "alert");
    await expect(progressStatus(owner, region, "wording-clarification")).toHaveText("");
    await expect(progressElapsed(owner, region, "wording-clarification")).toHaveCount(0);
    expect([[english.stages.wording[0], english.stages.wording[1], ""], [english.stages.wording[1], ""]]).toContainEqual(await wordingLog());
    expect((await failedWording).ok()).toBe(true);
    await expect(request).not.toHaveAttribute("aria-disabled", "true");
    left -= 1;
    await expect(region.getByText(english.wording.left(left), { exact: true })).toBeVisible();
    await expect(region.locator("#wording-clarifications > li")).toHaveCount(0);
    // The marker is the decision wording's: revised without it, the request for the new version is answered and uses one more.
    const revise = await form(decisionPanel(owner), "Revise wording");
    await revise.getByLabel("Decision wording", { exact: true }).fill(`Officialize a bounded pilot ${fixture.unique}`);
    await revise.getByLabel("Reason for revision", { exact: true }).fill(`Drop the late marker ${fixture.unique}`);
    await submitTo(owner, revise, "Revise wording", "agreement");
    const again = await suggestWording(owner);
    expect(again.payload.request.wording_version).toBe(2);
    const suggestedSession = await wordingSession<Session>(owner, again.response);
    left -= 1;
    expect(suggestedSession.remaining).toBe(left);
    await expect(wordingError(owner)).toHaveCount(0);
    await expect(region.getByText(english.wording.left(left), { exact: true })).toBeVisible();
  } finally {
    await fixture.close();
  }
});

test("leaving during a check's progress does not cancel it", async ({ browser }) => {
  test.setTimeout(120_000);
  const fixture = await open(browser, "leave");
  try {
    const { page } = fixture;
    await openSession(page);
    await expect(privatePanel(page).getByText(english.remainingText(questionLimit), { exact: true })).toBeVisible();
    const checkForm = await openToolForm(page, english, english.check.opener, english.check.name);
    await checkForm.getByRole("button", { name: english.check.addArea, exact: true }).click();
    await checkForm.getByRole("textbox", { name: english.check.area, exact: true }).fill(`Pilot scope that outlives its page ${SLOW_STAGES}`);
    const sent = page.waitForRequest(request => request.method() === "POST" && request.url().includes("check_topic_breadth_depth"));
    await checkForm.getByRole("button", { name: english.check.run, exact: true }).click();
    await sent;
    // Leaving while the model is awaited: the outcome has not reached the page (the stage is still shown, no check has landed).
    await expect(progressStatus(page, privatePanel(page), "breadth-depth")).toHaveText(english.stages.check[1]);
    await expect(privatePanel(page).getByRole("heading", { name: "Breadth and depth check 1", exact: true })).toHaveCount(0);
    const checks = countPosts(page, "check_topic_breadth_depth");
    await page.reload();
    await ready(page);
    // The new page knows nothing of the check it left: no outcome and no refusal.
    await openPrivatePanel(page);
    await expect(privatePanel(page).getByRole("alert")).toHaveCount(0);
    // The server finishes the check anyway: it appears in the member's session (read without using a question), once, with one question used.
    await expect.poll(async () => (await privateSession<Session>(page))?.breadth_depth_checks?.length ?? 0).toBe(1);
    expect((await privateSession<Session>(page))?.remaining).toBe(questionLimit - 1);
    // Reopened, the panel shows that check once and one question used, and nothing sent the check again.
    await page.reload();
    await ready(page);
    await openPrivatePanel(page);
    await expect(privatePanel(page).getByRole("heading", { name: "Breadth and depth check 1", exact: true })).toHaveCount(1);
    await expect(privatePanel(page).getByRole("heading", { name: "Breadth and depth check 2", exact: true })).toHaveCount(0);
    await expect(privatePanel(page).getByText(english.remainingText(questionLimit - 1), { exact: true })).toBeVisible();
    await openToolForm(page, english, english.check.opener, english.check.name);
    await expect(progressStatus(page, privatePanel(page), "breadth-depth")).toHaveText("");
    await expect(progressElapsed(page, privatePanel(page), "breadth-depth")).toHaveCount(0);
    expect(checks()).toBe(0);
  } finally {
    await fixture.close();
  }
});

test("an objection question shows the question's stages beside Ask privately", async ({ browser }) => {
  test.setTimeout(180_000);
  const claimBody = "A claim the objection is raised on";
  let material = "";
  let claim = "";
  const fixture = await open(browser, "objection", (directory, topic) => {
    material = registerMaterial(directory, topic, OWNER, { filename: "memo.md", title: "Objection evidence", body: "Evidence body", audience: "Topic members" }).target_id;
    claim = workbench(directory, topic, OWNER, {
      RecordClaim: { body: claimBody, form: "Claim", state: "Uncertainty", evidence: [{ material_id: material, version: 1 }], condition: null, scope: null, review_result: null },
    }).target_id;
  });
  try {
    const { page } = fixture;
    // An objection raised on the claim, then selected for the private question.
    const record = page.locator(`#${recordAnchor("claim", claim)}`);
    const raise = await form(record, "Raise objection");
    await raise.getByRole("combobox", { name: "Target cited evidence", exact: true }).selectOption(evidenceChoice(material, 1));
    const reason = `Recorded concern about the inference ${fixture.unique}`;
    await raise.getByLabel("Reason", { exact: true }).fill(reason);
    await commit(page, raise, "Raise objection");
    const objection = record.locator('[id^="objection-"]').filter({ has: page.getByText(reason, { exact: true }) });
    await expect(objection).toContainText("Reviewing");
    await openSession(page);
    await objection.getByRole("button", { name: "Ask AI about this objection", exact: true }).click();
    const selected = page.getByRole("status").filter({ hasText: /^Selected objection/ });
    const selectedLine = `Selected objection: objection 1 on “${claimBody}”`;
    await expect(selected).toHaveText(selectedLine);
    await expect(questionInput(page)).toBeFocused();

    // The question about it carries the marker: its three stages beside Ask privately, the selected objection's line unchanged meanwhile.
    const log = await progressLog(page);
    const question = `What should we check about this objection ${SLOW_STAGES} ${fixture.unique}?`;
    await questionInput(page).fill(question);
    const answered = page.waitForResponse(isJob("ask_topic_ai"));
    await askButton(page).click();
    await expect(progressStatus(page)).toHaveText(questionStages[1]);
    const reading = await progressLayout(privatePanel(page), "ask-ai");
    expect(reading.placement).toBe("beside");
    expect(reading.control).toBe("ask-ai-submit");
    expect(questionStages.slice(1)).toContain(reading.status);
    expect(reading.elapsedInStatus).toBe(false);
    expect(reading.buttonLabel).toBe(english.working);
    await expect(selected).toHaveText(selectedLine);
    const session = await askSession<Session>(page, await answered);
    await expect(qaArticle(page, question)).toContainText("[Objection]");
    await expect(qaArticle(page, question)).toContainText(reason);
    await expect(progressStatus(page)).toHaveText("");
    await expect(progressElapsed(page)).toHaveCount(0);
    expect(await log()).toEqual([...questionStages, ""]);
    expect(session.remaining).toBe(questionLimit - 1);
    await expect(remaining(page)).toHaveText(`Remaining questions: ${questionLimit - 1}`);
  } finally {
    await fixture.close();
  }
});

test("the breadth and depth check's line counts seconds with its own tick while a stage lasts", async ({ browser }) => {
  const fixture = await open(browser, "tick-check", () => {}, { clock: true });
  try {
    const { page } = fixture;
    await openSession(page);
    const checkForm = await openToolForm(page, english, english.check.opener, english.check.name);
    // The check's probe is its requested area names: one carrying the marker holds each stage.
    await checkForm.getByRole("button", { name: english.check.addArea, exact: true }).click();
    await checkForm.getByRole("textbox", { name: english.check.area, exact: true }).fill(`Pilot scope ${SLOW_STAGES}`);
    await pressAndCountOwnTicks(page, checkForm.getByRole("button", { name: english.check.run, exact: true }), english.panel(page), "breadth-depth", "check");
    // The check lands as before, one question used; its line is empty again once the form is opened anew.
    await expect(english.panel(page).getByText(english.remainingText(questionLimit - 1), { exact: true })).toBeVisible();
    await expect(formOutcome(page, "breadth-depth")).toHaveText(english.check.made(1));
    await openToolForm(page, english, english.check.opener, english.check.name);
    await expect(progressElapsed(page, english.panel(page), "breadth-depth")).toHaveCount(0);
  } finally {
    await fixture.close();
  }
});

test("the summary's line counts seconds with its own tick while a stage lasts", async ({ browser }) => {
  const fixture = await open(browser, "tick-summary", () => {}, { clock: true });
  try {
    const { page } = fixture;
    // The summary's probe is the questions of the Q&A it summarizes: this question carries the marker (and is held at each stage itself).
    // Asked as `ask` does, without its session read: the page's clock is Playwright's, whose `performance` keeps no resource entries.
    await openPrivatePanel(page);
    await expect(askButton(page)).toBeEnabled();
    await questionInput(page).fill(`Which stage is the summarized question in ${SLOW_STAGES} ${fixture.unique}?`);
    const answered = page.waitForResponse(response => response.request().method() === "POST" && response.url().includes("ask_topic_ai"));
    await askButton(page).click();
    expect((await answered).ok()).toBe(true);
    await expect(questionInput(page)).toHaveValue("");
    await expect(remaining(page)).toHaveText(english.remainingText(questionLimit - 1));
    const summaryForm = await openToolForm(page, english, english.summary.opener, english.summary.name);
    await summaryForm.getByRole("checkbox", { name: english.summary.include, exact: true }).check();
    await pressAndCountOwnTicks(page, summaryForm.getByRole("button", { name: english.summary.run, exact: true }), english.panel(page), "sharing-summary", "summary");
    // The summary lands as before, one question used; its line is empty again once the form is opened anew.
    await expect(english.panel(page).getByText(english.remainingText(questionLimit - 2), { exact: true })).toBeVisible();
    await expect(formOutcome(page, "sharing-summary")).toHaveText(english.summary.made);
    await openToolForm(page, english, english.summary.opener, english.summary.name);
    await expect(progressElapsed(page, english.panel(page), "sharing-summary")).toHaveCount(0);
  } finally {
    await fixture.close();
  }
});

test("the wording suggestion's line counts seconds with its own tick while a stage lasts", async ({ browser }) => {
  // The wording suggestion's probe is the topic's title (it has no text of the requester's own): this label puts the marker in it.
  const fixture = await setupDecisionTopic(browser, `progress-wording-${SLOW_STAGES}`, () => {}, { clock: true });
  try {
    const [owner] = fixture.pages;
    await agreeOnWording(fixture, "Agree");
    await openSession(owner);
    const region = wordingClarification(owner);
    await expect(region.getByText(english.wording.left(questionLimit), { exact: true })).toBeVisible();
    await pressAndCountOwnTicks(owner, region.getByRole("button", { name: english.wording.request, exact: true }), region, "wording-clarification", "wording");
    // The next suggestion is ready, one question used, and the line is empty again.
    await expect(region.getByText(english.wording.made(1), { exact: true })).toBeVisible();
    await expect(region.getByText(english.wording.left(questionLimit - 1), { exact: true })).toBeVisible();
    await expect(progressElapsed(owner, region, "wording-clarification")).toHaveCount(0);
  } finally {
    await fixture.close();
  }
});
