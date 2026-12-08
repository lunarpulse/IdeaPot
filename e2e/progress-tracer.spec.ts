import { mkdtempSync, rmSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { randomUUID } from "node:crypto";
import { expect, test } from "@playwright/test";
import type { Browser, BrowserContext, Locator, Page, Request, Response, TestInfo } from "@playwright/test";
import {
  answeredSession, askButton, askForm, askSession, countPosts, jobDirectly, openEvidence, openPrivatePanel, openSession, privatePanel, privateSession,
  progressElapsed, progressLayout, progressLine, progressLog, progressStatus, progressWrites, qaArticle, questionInput, ready, remaining, seedTopic, signIn, workspaceNav,
} from "./support";
import type { JobFrame, ProgressLayout } from "./support";

const OWNER = "tracer_owner";
const OBSERVER = "tracer_observer";
const passwords: Record<string, string | undefined> = { [OWNER]: process.env.TRACER_OWNER_PASSWORD, [OBSERVER]: process.env.TRACER_OBSERVER_PASSWORD };
const questionLimit = Number(process.env.IDEAPOT_QUESTION_LIMIT ?? "10");
if (!process.env.IDEAPOT_CLI || Object.values(passwords).some(value => !value)) throw new Error("Set IDEAPOT_CLI and the TRACER owner and observer passwords");
if (!Number.isSafeInteger(questionLimit) || questionLimit < 7) throw new Error("IDEAPOT_QUESTION_LIMIT must be an integer of at least 7");

// The test-kit server (AI_TEST_SCENARIO=fixed-answer) holds each stage of a question carrying this marker for 1.2 s (crates/server/src/test_model.rs).
const SLOW_STAGES = "[ip-test:slow-stages]";
// The stage sentences in the order the question enters them, the busy ask's label and the seconds (crates/web/src/i18n/en.rs).
const stages = ["Gathering the topic context", "Waiting for the AI model", "Checking and saving the answer"];
const working = "Working…";
const seconds = /^(?:1 second|(?!1 )\d+ seconds)$/;
// The test-kit model fails a question carrying this marker in its own text as unavailable after 3 s (crates/server/src/test_model.rs); the admitted call uses one question.
const MODEL_TIMEOUT = "[ip-test:model-timeout]";
// The refusal an admitted model call that gave no usable result ends in (`ModelCallUnavailable`, crates/web/src/i18n/en.rs).
const aiUnavailable = "The AI call did not produce a usable result. One question was used. Your input is kept.";
// The wire's codes (crates/wire/src/progress.rs); the saving stage's is quoted, as a frame carries it, since `Recording…` is an ordinary busy label.
const codes = ["ContextAssembly", "ModelWait", '"Recording"', "PrivateQuestion", "elapsed_s"];
const uuid = /[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}/i;

/** The part of the private session these tests read. */
type Session = { session_id: string; remaining: number; turns: { turn_id: string; question: string }[] };
type Progress = Extract<JobFrame, { frame: "Progress" }>;
const isAskRequest = (request: Request) => request.method() === "POST" && request.url().includes("ask_topic_ai");
const isAsk = (response: Response) => isAskRequest(response.request());

/** What one display language's panel says and where its controls are: English through the support helpers, Korean by its own names. */
type Speech = {
  panel: (page: Page) => Locator;
  /** Where the progress line is looked for. */
  form: (page: Page) => Locator;
  ask: (page: Page) => Locator;
  question: (page: Page) => Locator;
  remaining: (page: Page) => Locator;
  remainingText: (left: number) => string;
  article: (page: Page, question: string) => Locator;
  /** The stage sentences in order, the busy ask's label, the seconds, the seconds at three digits and the failed model's refusal. */
  stages: string[]; working: string; seconds: RegExp; wideSeconds: RegExp; aiUnavailable: string;
};
const english: Speech = {
  panel: privatePanel, form: askForm, ask: askButton, question: questionInput, remaining, remainingText: left => `Remaining questions: ${left}`,
  article: qaArticle, stages, working, seconds, wideSeconds: /^\d{3} seconds$/, aiUnavailable,
};
// The same in Korean (crates/web/src/i18n/ko.rs): the panel `개인 질문 · AI 퍼실리테이터`, `비공개로 질문하기`, `질문`, `남은 질문: N`, the stage
// sentences, `처리 중…`, `N초` and `ModelCallUnavailable`.
const koreanPanel = (page: Page) => page.getByRole("region", { name: "개인 질문 · AI 퍼실리테이터", exact: true });
const korean: Speech = {
  panel: koreanPanel,
  form: koreanPanel,
  ask: page => koreanPanel(page).getByRole("button", { name: "비공개로 질문하기", exact: true }),
  question: page => koreanPanel(page).getByRole("textbox", { name: "질문", exact: true }),
  remaining: page => koreanPanel(page).getByText(/^남은 질문: \d+$/),
  remainingText: left => `남은 질문: ${left}`,
  article: (page, question) => koreanPanel(page).getByRole("article").filter({ has: page.getByText(question, { exact: true }) }),
  stages: ["사안 맥락을 모으는 중", "AI 모델의 답을 기다리는 중", "답을 확인하고 저장하는 중"],
  working: "처리 중…",
  seconds: /^\d+초$/,
  wideSeconds: /^\d{3}초$/,
  aiUnavailable: "AI 호출에서 쓸 수 있는 결과를 받지 못했습니다. 질문 한 회를 사용했습니다. 입력은 그대로 있습니다.",
};

/**
 * One topic owned by tracer_owner with tracer_observer as a member, processing approved; `member` signs in at `viewport` and opens its evidence and
 * claims area. With `clock` the page's timers run on Playwright's clock from the first load (in real time until a test moves it).
 */
async function open(browser: Browser, label: string) {
  const directory = mkdtempSync(join(tmpdir(), `ideapot-progress-${label}-`));
  const contexts: BrowserContext[] = [];
  const close = async () => { await Promise.all(contexts.map(context => context.close())); rmSync(directory, { recursive: true, force: true }); };
  try {
    const unique = randomUUID();
    const topic = seedTopic(directory, `progress-tracer-${label}-${unique}`, {
      owner: OWNER, title: `Progress tracer ${label} ${unique}`, purpose: `Show a private question's stages ${unique}`, members: [OBSERVER], related: [],
    });
    const member = async (handle: string, viewport: { width: number; height: number }, clock = false) => {
      const context = await browser.newContext({ viewport });
      contexts.push(context);
      const page = await context.newPage();
      if (clock) await page.clock.install();
      await signIn(page, handle, passwords[handle]!);
      await openEvidence(page, topic);
      return page;
    };
    return { unique, member, close };
  } catch (error) {
    await close();
    throw error;
  }
}

/** `inner` lies inside `outer`, to half a pixel. */
function inside(inner: { x: number; y: number; width: number; height: number }, outer: { x: number; y: number; width: number; height: number }, what: string) {
  expect(inner.x, `${what}: left`).toBeGreaterThanOrEqual(outer.x - 0.5);
  expect(inner.y, `${what}: top`).toBeGreaterThanOrEqual(outer.y - 0.5);
  expect(inner.x + inner.width, `${what}: right`).toBeLessThanOrEqual(outer.x + outer.width + 0.5);
  expect(inner.y + inner.height, `${what}: bottom`).toBeLessThanOrEqual(outer.y + outer.height + 0.5);
}

type Box = { x: number; y: number; width: number; height: number };

/**
 * `reading`, taken while a stage is shown, keeps the row as it was `before` the question: the status says the stage alone, the seconds are outside it
 * and the focus is not in the line; `Ask privately` (busy) keeps its top and bottom to 1px, and it and the progress line beside it (at most two
 * lines within the button's height, the row unwrapped) are inside the panel's box and the window.
 */
function rowHolds(reading: ProgressLayout, before: ProgressLayout, speech: Speech, stage: string, viewportBox: Box, what: string) {
  expect(reading.status, what).toBe(stage);
  expect(reading.elapsed, what).toMatch(speech.seconds);
  expect(reading.elapsedInStatus, what).toBe(false);
  expect(reading.focusInLine, what).toBe(false);
  expect(reading.buttonLabel, what).toBe(speech.working);
  expect(reading.buttonBusy, what).toBe("true");
  // `Ask privately` does not move.
  expect(Math.abs(reading.button.y - before.button.y), `${what}: Ask top moved`).toBeLessThanOrEqual(1);
  expect(Math.abs(reading.button.y + reading.button.height - (before.button.y + before.button.height)), `${what}: Ask bottom moved`).toBeLessThanOrEqual(1);
  // The line stands beside it in the same unwrapped row, in at most two lines within the button's height.
  expect(reading.rowWrap, what).toBe("nowrap");
  expect(reading.line.x, `${what}: line beside Ask`).toBeGreaterThanOrEqual(reading.button.x + reading.button.width);
  expect(reading.lines, `${what}: line count`).toBeLessThanOrEqual(2.01);
  expect(reading.line.y, `${what}: line top`).toBeGreaterThanOrEqual(reading.button.y - 0.5);
  expect(reading.line.y + reading.line.height, `${what}: line bottom`).toBeLessThanOrEqual(reading.button.y + reading.button.height + 0.5);
  // Both inside the panel's box and the window.
  for (const [name, box] of [["Ask privately", reading.button], ["progress line", reading.line]] as const) {
    inside(box, reading.scope, `${what}: ${name} in the panel`);
    inside(box, viewportBox, `${what}: ${name} in the window`);
  }
}

/** Fills `question` in, brings the ask into view and reads the row before asking: nothing under way, the ask inside the panel. */
async function fillAndMeasure(page: Page, speech: Speech, question: string, window: string): Promise<ProgressLayout> {
  await speech.question(page).fill(question);
  await speech.ask(page).scrollIntoViewIfNeeded();
  await expect(speech.ask(page)).toBeInViewport();
  await expect(progressStatus(page, speech.form(page))).toHaveText("");
  await expect(progressElapsed(page, speech.form(page))).toHaveCount(0);
  const before = await progressLayout(speech.panel(page), "ask-ai");
  inside(before.button, before.scope, `${window} before: Ask privately in the panel`);
  return before;
}

/**
 * Asks `question` (it carries `SLOW_STAGES`) with `Ask privately` and reads the action row before, at each stage and after; `left` is the
 * remaining questions once it is answered. Each stage shown keeps the row (`rowHolds`).
 */
async function askAndMeasure(page: Page, speech: Speech, question: string, left: number, testInfo: TestInfo, window: string): Promise<void> {
  const viewportBox = { x: 0, y: 0, ...page.viewportSize()! };
  const before = await fillAndMeasure(page, speech, question, window);

  const answered = page.waitForResponse(response => response.request().method() === "POST" && response.url().includes("ask_topic_ai"));
  await speech.ask(page).click();
  // Every stage as it is shown, each read in one frame; polled often enough to see each 1.2 s stage.
  const during = new Map<string, ProgressLayout>();
  await expect.poll(async () => {
    const reading = await progressLayout(speech.panel(page), "ask-ai");
    if (reading.status && !during.has(reading.status)) during.set(reading.status, reading);
    return [...during.keys()];
  }, { intervals: [50] }).toEqual(speech.stages);
  const measured = { window, before, during: Object.fromEntries(during) };
  await testInfo.attach(`layout-${window}`, { body: JSON.stringify(measured, null, 2), contentType: "application/json" });
  console.log(`[layout] ${window} ${JSON.stringify(measured)}`);

  for (const [stage, reading] of during) rowHolds(reading, before, speech, stage, viewportBox, `${window} ${stage}`);

  expect((await answered).ok()).toBe(true);
  await expect(speech.article(page, question)).toBeVisible();
  await expect(speech.remaining(page)).toHaveText(speech.remainingText(left));
  // The question settled: the status is empty and the seconds are gone.
  await expect(progressStatus(page, speech.form(page))).toHaveText("");
  await expect(progressElapsed(page, speech.form(page))).toHaveCount(0);
  const after = await progressLayout(speech.panel(page), "ask-ai");
  console.log(`[layout] ${window} after ${JSON.stringify(after)}`);
  await testInfo.attach(`layout-${window}-after`, { body: JSON.stringify(after, null, 2), contentType: "application/json" });
}

/**
 * Asks `question`, which carries both markers: its model wait lasts about four seconds (held 1.2 s, then the model fails after 3 s) and uses one
 * question. While the model is awaited the page's clock runs two minutes on, so the line's own one-second tick counts the seconds to three digits
 * (the server's stage and seconds are untouched); that reading keeps the row (`rowHolds`). Then the refusal shows, the question stays and `left`
 * is the remaining questions after the used one.
 */
async function askWideAndMeasure(page: Page, speech: Speech, question: string, left: number, testInfo: TestInfo, window: string): Promise<void> {
  const viewportBox = { x: 0, y: 0, ...page.viewportSize()! };
  const before = await fillAndMeasure(page, speech, question, window);

  const failed = page.waitForResponse(isAsk);
  await speech.ask(page).click();
  const waiting = speech.stages[1];
  await expect(progressStatus(page, speech.form(page))).toHaveText(waiting);
  // From here on every change to the status and to the seconds is recorded: a tick must change the seconds and leave the status untouched.
  const writes = await progressWrites(page);
  // Two minutes of the page's timers in a moment: every pending one fires in order, the progress tick each second.
  await page.clock.runFor(120_000);
  let wide: ProgressLayout | undefined;
  await expect.poll(async () => {
    wide = await progressLayout(speech.panel(page), "ask-ai");
    return [wide.status, wide.elapsed];
  }, { intervals: [50] }).toEqual([waiting, expect.stringMatching(speech.wideSeconds)]);
  const measured = { window, before, during: { [waiting]: wide } };
  await testInfo.attach(`layout-${window}`, { body: JSON.stringify(measured, null, 2), contentType: "application/json" });
  console.log(`[layout] ${window} ${JSON.stringify(measured)}`);
  rowHolds(wide!, before, speech, waiting, viewportBox, `${window} ${waiting} ${wide!.elapsed}`);
  // The ticks changed the seconds; the status was not rewritten with the text it already held (no new announcement), whatever stage changes came.
  const written = await writes();
  expect(written.elapsed.length, `${window}: the seconds changed`).toBeGreaterThan(0);
  expect(new Set(written.elapsed).size, `${window}: the seconds took different texts`).toBeGreaterThan(1);
  written.status.forEach((text, index) => expect(text, `${window}: status write ${index} repeats the text before it`).not.toBe(index === 0 ? written.initial : written.status[index - 1]));

  // The model then fails: the refusal, the line empty, the question kept and one question used.
  await expect(speech.panel(page).getByRole("alert")).toHaveText(speech.aiUnavailable);
  await expect(progressStatus(page, speech.form(page))).toHaveText("");
  await expect(progressElapsed(page, speech.form(page))).toHaveCount(0);
  expect((await failed).ok()).toBe(true);
  await expect(speech.question(page)).toHaveValue(question);
  await expect(speech.remaining(page)).toHaveText(speech.remainingText(left));
}

test("the private ask shows its stages beside Ask privately without moving it, in English and Korean at 1280×900, 390×844 and 320×568, three-digit seconds included", async ({ browser }, testInfo) => {
  test.setTimeout(360_000);
  const fixture = await open(browser, "layout");
  try {
    // 1280×900, a member without a session: the panel stands beside the area and its first `Ask privately` opens the session and asks.
    const page = await fixture.member(OWNER, { width: 1280, height: 900 }, true);
    await openPrivatePanel(page);
    await expect(privatePanel(page)).toBeVisible();
    await askAndMeasure(page, english, `Which stage is the wide question in ${SLOW_STAGES} ${fixture.unique}?`, questionLimit - 1, testInfo, "1280x900");

    // 390×844: the panel stacks under the area; the same row with the session open.
    await page.setViewportSize({ width: 390, height: 844 });
    await askAndMeasure(page, english, `Which stage is the narrow question in ${SLOW_STAGES} ${fixture.unique}?`, questionLimit - 2, testInfo, "390x844");

    // 320×568, the narrowest window, with the seconds at three digits beside the longest wait.
    await page.setViewportSize({ width: 320, height: 568 });
    await askWideAndMeasure(page, english, `Which stage counts a long wait in ${SLOW_STAGES} ${MODEL_TIMEOUT} ${fixture.unique}?`, questionLimit - 3, testInfo, "320x568-wide");

    // The same member in Korean, switched with the navigation's own control on a page of its own: the three Korean stage sentences at each size.
    const ko = await fixture.member(OWNER, { width: 1280, height: 900 }, true);
    await workspaceNav(ko).getByRole("button", { name: "한국어로 보기", exact: true }).click();
    await expect(ko.locator("html")).toHaveAttribute("lang", "ko");
    await ready(ko);
    const toggle = ko.getByRole("button", { name: "개인 질문", exact: true });
    await toggle.click();
    await expect(toggle).toHaveAttribute("aria-expanded", "true");
    await expect(korean.panel(ko)).toBeVisible();
    await askAndMeasure(ko, korean, `넓은 창의 단계 질문 ${SLOW_STAGES} ${fixture.unique}`, questionLimit - 4, testInfo, "ko-1280x900");
    await ko.setViewportSize({ width: 390, height: 844 });
    await askAndMeasure(ko, korean, `좁은 창의 단계 질문 ${SLOW_STAGES} ${fixture.unique}`, questionLimit - 5, testInfo, "ko-390x844");
    await ko.setViewportSize({ width: 320, height: 568 });
    await askAndMeasure(ko, korean, `가장 좁은 창의 단계 질문 ${SLOW_STAGES} ${fixture.unique}`, questionLimit - 6, testInfo, "ko-320x568");
    await askWideAndMeasure(ko, korean, `오래 기다리는 단계 질문 ${SLOW_STAGES} ${MODEL_TIMEOUT} ${fixture.unique}`, questionLimit - 7, testInfo, "ko-320x568-wide");
  } finally {
    await fixture.close();
  }
});

/** Nothing of a question someone else asked is on `page`: no question, stage sentence or stage code in its markup, accessibility tree or title, and its own progress line is empty. */
async function nothingOfTheQuestion(page: Page, question: string, when: string) {
  const surfaces = { markup: await page.content(), tree: await page.locator("body").ariaSnapshot(), title: await page.title() };
  for (const [name, surface] of Object.entries(surfaces)) {
    for (const secret of [question, ...stages, ...codes]) expect(surface, `${when}: ${name}`).not.toContain(secret);
  }
  await expect(progressStatus(page)).toHaveText("");
  await expect(progressElapsed(page)).toHaveCount(0);
}

test("the requester sees the stages in order and another member gets nothing", async ({ browser }) => {
  test.setTimeout(180_000);
  const fixture = await open(browser, "members");
  try {
    const owner = await fixture.member(OWNER, { width: 1280, height: 900 });
    const observer = await fixture.member(OBSERVER, { width: 1280, height: 900 });
    const observerAsks = countPosts(observer, "ask_topic_ai");
    await openPrivatePanel(observer);
    await openSession(owner);
    await expect(remaining(owner)).toHaveText(`Remaining questions: ${questionLimit}`);
    const ownerLog = await progressLog(owner);
    const observerLog = await progressLog(observer);

    const question = `Which stage is the shared topic in ${SLOW_STAGES} ${fixture.unique}?`;
    await questionInput(owner).fill(question);
    const answered = owner.waitForResponse(isAsk);
    await askButton(owner).click();
    // While the requester waits for the model, the other member's page shows nothing of it.
    await expect(progressStatus(owner)).toHaveText(stages[1]);
    await nothingOfTheQuestion(observer, question, "while asked");
    const response = await answered;
    await expect(qaArticle(owner, question)).toBeVisible();
    await expect(progressStatus(owner)).toHaveText("");
    await expect(progressElapsed(owner)).toHaveCount(0);
    await expect(remaining(owner)).toHaveText(`Remaining questions: ${questionLimit - 1}`);
    // The requester's status said each stage once, in order, then nothing once the answer was in.
    expect(await ownerLog()).toEqual([...stages, ""]);
    const asked = await askSession<Session>(owner, response);
    expect(asked.remaining).toBe(questionLimit - 1);
    expect(asked.turns.map(turn => turn.question)).toEqual([question]);
    await nothingOfTheQuestion(observer, question, "after the answer");
    expect(await observerLog()).toEqual([]);
    expect(observerAsks()).toBe(0);

    // The wire: the app's own request, sent directly with the requester's cookies and read whole once it ended. It carries a question of its
    // own, so it uses one more.
    const sent = response.request();
    const body = sent.postDataJSON();
    const wired = `Which stages does the wire carry ${SLOW_STAGES} ${fixture.unique}?`;
    const command = randomUUID();
    const frames = await jobDirectly(owner, sent, { request: { ...body.request, command_id: command, question: wired } });
    expect(frames, JSON.stringify(frames)).toHaveLength(4);
    const progress = frames.slice(0, 3).filter((frame): frame is Progress => frame.frame === "Progress");
    expect(progress.map(frame => frame.stage)).toEqual(["ContextAssembly", "ModelWait", "Recording"]);
    for (const frame of progress) {
      // Codes and seconds only: exactly these keys, and no question, sentence or identifier.
      expect(Object.keys(frame).sort()).toEqual(["elapsed_s", "frame", "job", "schema_version", "stage"]);
      expect(frame).toMatchObject({ schema_version: 1, job: "PrivateQuestion" });
      expect(Number.isInteger(frame.elapsed_s), JSON.stringify(frame)).toBe(true);
      const text = JSON.stringify(frame);
      for (const secret of [wired, question, ...stages, body.request.session_id, command, fixture.unique]) expect(text).not.toContain(secret);
      expect(text).not.toMatch(uuid);
    }
    // Whole seconds since the server took the request, never going back; each held stage adds at least 1.2 s.
    const [first, second, third] = progress.map(frame => frame.elapsed_s);
    expect(first).toBeGreaterThanOrEqual(0);
    expect(second).toBeGreaterThanOrEqual(Math.max(first, 1));
    expect(third).toBeGreaterThanOrEqual(Math.max(second, 2));
    // Exactly one Completed, last, carrying the session with both questions.
    expect(Object.keys(frames[3]).sort()).toEqual(["frame", "outcome", "schema_version"]);
    expect(frames[3]).toMatchObject({ frame: "Completed", schema_version: 1 });
    const session = answeredSession<Session>(frames);
    expect(session.session_id).toBe(body.request.session_id);
    expect(session.turns.map(turn => turn.question)).toEqual([question, wired]);
    expect(session.remaining).toBe(questionLimit - 2);
    // Neither page saw the direct question.
    await expect(progressStatus(owner)).toHaveText("");
    expect(await ownerLog()).toEqual([...stages, ""]);
    await nothingOfTheQuestion(observer, wired, "after the direct question");
    expect(await observerLog()).toEqual([]);
    expect(observerAsks()).toBe(0);
  } finally {
    await fixture.close();
  }
});

test("a model timeout ends the progress as an error with the question kept, and asking again works", async ({ browser }) => {
  test.setTimeout(120_000);
  const fixture = await open(browser, "timeout");
  try {
    const page = await fixture.member(OWNER, { width: 1280, height: 900 });
    await openSession(page);
    await expect(remaining(page)).toHaveText(`Remaining questions: ${questionLimit}`);
    const log = await progressLog(page);
    const question = `Which answer comes too late ${MODEL_TIMEOUT} ${fixture.unique}?`;
    await questionInput(page).fill(question);
    const failed = page.waitForResponse(isAsk);
    await askButton(page).click();
    // The model wait is shown while it lasts; then the refusal, as an alert of its own, once the progress line is empty.
    await expect(progressStatus(page)).toHaveText(stages[1]);
    const alert = privatePanel(page).getByRole("alert");
    await expect(alert).toHaveText(aiUnavailable);
    await expect(progressStatus(page)).toHaveText("");
    await expect(progressElapsed(page)).toHaveCount(0);
    await expect(progressLine(page).getByRole("alert")).toHaveCount(0);
    // The stages it entered, then empty: never the saving stage, never the refusal.
    expect([[stages[0], stages[1], ""], [stages[1], ""]]).toContainEqual(await log());
    // A refusal is the stream's outcome, so its response is a 200.
    expect((await failed).ok()).toBe(true);
    await expect(questionInput(page)).toHaveValue(question);
    await expect(askButton(page)).toBeEnabled();
    await expect(remaining(page)).toHaveText(`Remaining questions: ${questionLimit - 1}`);
    await expect(privatePanel(page).getByRole("article")).toHaveCount(0);

    // The kept question without the marker, from the same form: answered, and it uses one more.
    const again = question.replace(` ${MODEL_TIMEOUT}`, "");
    await questionInput(page).fill(again);
    const answered = page.waitForResponse(isAsk);
    await askButton(page).click();
    const session = await askSession<Session>(page, await answered);
    await expect(qaArticle(page, again)).toBeVisible();
    await expect(alert).toHaveCount(0);
    await expect(questionInput(page)).toHaveValue("");
    await expect(remaining(page)).toHaveText(`Remaining questions: ${questionLimit - 2}`);
    expect(session.remaining).toBe(questionLimit - 2);
    expect(session.turns.map(turn => turn.question)).toEqual([again]);
  } finally {
    await fixture.close();
  }
});

test("leaving during progress does not cancel the question", async ({ browser }) => {
  test.setTimeout(120_000);
  const fixture = await open(browser, "leave");
  try {
    const page = await fixture.member(OWNER, { width: 1280, height: 900 });
    await openSession(page);
    await expect(remaining(page)).toHaveText(`Remaining questions: ${questionLimit}`);
    const question = `Which question outlives its page ${SLOW_STAGES} ${fixture.unique}?`;
    await questionInput(page).fill(question);
    const sent = page.waitForRequest(isAskRequest);
    await askButton(page).click();
    await sent;
    // Leaving while the model is awaited: the outcome has not reached the page (the stage is still shown, no turn has landed).
    await expect(progressStatus(page)).toHaveText(stages[1]);
    await expect(qaArticle(page, question)).toHaveCount(0);
    const asks = countPosts(page, "ask_topic_ai");
    await page.reload();
    await ready(page);
    // The new page knows nothing of the question it left: no outcome, no draft, no refusal.
    await openPrivatePanel(page);
    await expect(questionInput(page)).toHaveValue("");
    await expect(privatePanel(page).getByRole("alert")).toHaveCount(0);
    // The server finishes the question anyway: its one turn appears in the member's session (read without using a question).
    await expect.poll(async () => (await privateSession<Session>(page))?.turns.filter(turn => turn.question === question).length ?? 0).toBe(1);
    expect((await privateSession<Session>(page))?.remaining).toBe(questionLimit - 1);
    // Reopened, the panel shows that turn once and one question used, and nothing sent the question again.
    await page.reload();
    await ready(page);
    await openPrivatePanel(page);
    await expect(qaArticle(page, question)).toHaveCount(1);
    await expect(privatePanel(page).getByRole("article")).toHaveCount(1);
    await expect(remaining(page)).toHaveText(`Remaining questions: ${questionLimit - 1}`);
    await expect(progressStatus(page)).toHaveText("");
    await expect(progressElapsed(page)).toHaveCount(0);
    expect(asks()).toBe(0);
  } finally {
    await fixture.close();
  }
});
