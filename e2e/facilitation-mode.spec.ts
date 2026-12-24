import { execFileSync } from "node:child_process";
import { mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { randomUUID } from "node:crypto";
import { expect, test } from "@playwright/test";
import type { Page } from "@playwright/test";
import { aiGeneratedNotice, askButton, askForm, askRefusal, askSession, chooseFacilitationMode, commit, disclosure, facilitationMode as mode, form, formUnconfirmedEdited, formUnknown, goToArea, isOpen, openEvidence, openFacilitationMode, openPrivatePanel, openPrivateTools, openSession, permissionPanel, privatePanel, questionInput, ready, remaining, responseText, sessionStatus, shareItem, sharingPreview, signIn } from "./support";

const cli = process.env.IDEAPOT_CLI;
const handles = ["tracer_owner", "tracer_observer"];
const passwords = [process.env.TRACER_OWNER_PASSWORD, process.env.TRACER_OBSERVER_PASSWORD];
const questionLimit = Number(process.env.IDEAPOT_QUESTION_LIMIT ?? "10");
if (!cli || passwords.some(value => !value)) throw new Error("Set IDEAPOT_CLI and both tracer passwords");
if (!Number.isSafeInteger(questionLimit) || questionLimit < 1) throw new Error("IDEAPOT_QUESTION_LIMIT must be a positive integer");

const modeLabel = "Facilitation mode: Clarification";
const modelMarker = "Facilitation mode: clarification";
const generatedNotice = "Generated content (not verified)";
const general = "General (no particular mode)";
const modeHelp = "Optional. General gives an ordinary answer; a mode asks the AI to clarify, find conflicts, gather minority views, generate insights or question you Socratically.";
const answer = (page: Page, question: string) => privatePanel(page).getByRole("article").filter({ has: page.getByText(question, { exact: true }) });
/** The part of the private session these tests read. */
type Session = { session_id: string; turns: { facilitation_mode?: string }[] };

test("unselected questions retain the ordinary answer without a facilitation mode", async ({ browser }) => {
  const directory = mkdtempSync(join(tmpdir(), "ideapot-mode-unselected-"));
  const context = await browser.newContext();
  try {
    const { approved } = seed(directory);
    const page = await context.newPage();
    await signIn(page, handles[0], passwords[0]!);
    await openTopicSession(page, approved);
    // The mode waits behind the question form's closed `Advanced: facilitation mode`; opened, it says General and what a mode does.
    expect(await isOpen(disclosure(privatePanel(page), "Advanced: facilitation mode"))).toBe(false);
    await expect(mode(page)).toHaveCount(0);
    await openFacilitationMode(page);
    await expect(mode(page)).toHaveValue("");
    await expect(mode(page).locator("option:checked")).toHaveText(general);
    await expect(mode(page).locator("option")).toHaveText([general, "Clarification", "Conflict detection", "Minority views", "Insight generation", "Socratic questioning"]);
    await expect(mode(page)).toHaveAccessibleDescription(modeHelp);
    const question = `Ordinary private question ${randomUUID()}`;
    const payload = await ask(page, question);
    expect(payload.turns).toHaveLength(1);
    expect(payload.turns[0].facilitation_mode).toBeUndefined();
    const result = answer(page, question);
    await expect(result.getByRole("heading", { name: "Private AI response", exact: true })).toBeVisible();
    for (const heading of ["Evidence", "Hypotheses", "Unknowns", "Follow-up question"]) {
      await expect(result.getByRole("heading", { name: heading, exact: true })).toBeVisible();
    }
    for (const text of ["이 사안에서 확인된 내용을 바탕으로 살펴보세요.", "가능한 설명을 검토할 수 있습니다.", "추가 확인이 필요한 정보가 있습니다.", "어떤 근거를 더 확인하면 좋을까요?", "남은 불확실성을 구체화하기 위해서입니다."]) {
      await expect(result.getByText(text, { exact: true })).toBeVisible();
    }
    await expect(aiGeneratedNotice(result)).toHaveText(generatedNotice);
    await expect(result.getByText(modeLabel, { exact: true })).toHaveCount(0);
    await expect(result.getByText(modelMarker, { exact: true })).toHaveCount(0);
    await expect(remaining(page)).toHaveText(`Remaining questions: ${questionLimit - 1}`);
    await page.reload();
    await ready(page);
    await openPrivatePanel(page);
    await expect(aiGeneratedNotice(result)).toHaveText(generatedNotice);
    await expect(result.getByText(modeLabel, { exact: true })).toHaveCount(0);
    await expect(await openFacilitationMode(page)).toHaveValue("");
  } finally {
    await context.close();
    rmSync(directory, { recursive: true, force: true });
  }
});

for (const [value, label] of [
  ["conflict_detection", "Conflict detection"],
  ["minority_views", "Minority views"],
  ["insight_generation", "Insight generation"],
  ["socratic", "Socratic questioning"],
]) {
  test(`${label} reaches the model and persists without creating claims`, async ({ browser }) => {
    const directory = mkdtempSync(join(tmpdir(), "ideapot-mode-expanded-"));
    const context = await browser.newContext();
    try {
      const { approved } = seed(directory);
      const page = await context.newPage();
      page.setDefaultTimeout(15_000);
      await signIn(page, handles[0], passwords[0]!);
      await openTopicSession(page, approved);
      const claims = page.getByRole("region", { name: "Claims", exact: true }).locator('li[id^="claim-"]');
      const before = await claims.count();
      await chooseFacilitationMode(page, value);
      const question = `${label} question ${randomUUID()}`;
      const payload = await ask(page, question);
      expect(payload.turns[0].facilitation_mode).toBe(value);
      const result = answer(page, question);
      await expect(result.getByText(`Facilitation mode: ${label}`, { exact: true })).toBeVisible();
      await expect(result.getByText(`Facilitation mode: ${value}`, { exact: true })).toBeVisible();
      await expect(aiGeneratedNotice(result)).toHaveText(generatedNotice);
      await expect(mode(page)).toHaveValue("");
      await page.reload();
      await ready(page);
      await openPrivatePanel(page);
      await expect(result.getByText(`Facilitation mode: ${label}`, { exact: true })).toBeVisible();
      await expect(claims).toHaveCount(before);
      if (value === "insight_generation") {
        const record = await form(page, "Record claim");
        const body = `Direct human contribution ${randomUUID()}`;
        await record.getByLabel("Claim body", { exact: true }).fill(body);
        await record.getByLabel("Contribution form").selectOption({ label: "Claim" });
        await record.getByLabel("Verification state").selectOption({ label: "Uncertainty" });
        await commit(page, record, "Record claim");
        await expect(page.getByRole("heading", { name: body, exact: true })).toBeVisible();
        await expect(claims).toHaveCount(before + 1);
      }
    } finally {
      await context.close();
      rmSync(directory, { recursive: true, force: true });
    }
  });
}

test("explicit clarification reaches the model, persists on reopen and resets only after submission", async ({ browser }) => {
  const directory = mkdtempSync(join(tmpdir(), "ideapot-mode-selected-"));
  const context = await browser.newContext();
  try {
    const { approved } = seed(directory);
    const page = await context.newPage();
    await signIn(page, handles[0], passwords[0]!);
    await openTopicSession(page, approved);
    await expect(await openFacilitationMode(page)).toHaveValue("");
    await mode(page).selectOption("clarification");
    // The chosen mode is also named on the disclosure's own summary line (the line that stays shown when it is closed).
    await expect(privatePanel(page).getByText(modeLabel, { exact: true })).toBeVisible();
    const question = `Clarify the recorded evidence ${randomUUID()}`;
    await questionInput(page).fill(question);
    await expect(mode(page)).toHaveValue("clarification");
    await expect(privatePanel(page).getByRole("article")).toHaveCount(0);
    await expect(remaining(page)).toHaveText(`Remaining questions: ${questionLimit}`);

    let release!: () => void;
    const gate = new Promise<void>(resolve => { release = resolve; });
    await page.route("**/*ask_topic_ai*", async route => { await gate; await route.continue(); });
    const request = page.waitForRequest(request => request.method() === "POST" && request.url().includes("ask_topic_ai"));
    const response = page.waitForResponse(response => response.request().method() === "POST" && response.url().includes("ask_topic_ai"));
    try {
      await askButton(page).click();
      await request;
      await expect(mode(page)).toBeDisabled();
      await expect(questionInput(page)).toBeDisabled();
      await expect(mode(page)).toHaveValue("clarification");
    } finally {
      release();
    }
    const resultResponse = await response;
    expect(resultResponse.ok()).toBe(true);
    const payload = await askSession<Session>(page, resultResponse);
    expect(payload.turns[0].facilitation_mode).toBe("clarification");
    await expect(questionInput(page)).toHaveValue("");
    await expect(mode(page)).toHaveValue("");
    await expect(mode(page).locator("option:checked")).toHaveText(general);
    await page.unroute("**/*ask_topic_ai*");
    const result = answer(page, question);
    await expect(result.getByText(modeLabel, { exact: true })).toBeVisible();
    await expect(result.getByText(modelMarker, { exact: true })).toBeVisible();
    await expect(aiGeneratedNotice(result)).toHaveText(generatedNotice);
    await expect(remaining(page)).toHaveText(`Remaining questions: ${questionLimit - 1}`);

    await page.reload();
    await ready(page);
    await openPrivatePanel(page);
    await expect(result.getByText(modeLabel, { exact: true })).toBeVisible();
    await expect(result.getByText(modelMarker, { exact: true })).toBeVisible();
    await expect(aiGeneratedNotice(result)).toHaveText(generatedNotice);
    await expect(await openFacilitationMode(page)).toHaveValue("");
  } finally {
    await context.close();
    rmSync(directory, { recursive: true, force: true });
  }
});

test("failed question retries retain command identity until the explicit mode changes", async ({ browser }) => {
  const directory = mkdtempSync(join(tmpdir(), "ideapot-mode-retry-"));
  const context = await browser.newContext();
  try {
    const { approved } = seed(directory);
    const page = await context.newPage();
    await signIn(page, handles[0], passwords[0]!);
    await openTopicSession(page, approved);
    expect(questionLimit, "the confirmed retry and the changed question each use the budget").toBeGreaterThanOrEqual(2);
    const question = `Retry the same private question ${randomUUID()}`;
    await questionInput(page).fill(question);
    type AskRequest = { command_id: string; question: string; facilitation_mode?: string };
    const rejected: AskRequest[] = [];
    let posts = 0;
    page.on("request", request => { if (request.method() === "POST" && request.url().includes("ask_topic_ai")) posts += 1; });
    // A lost response is an unknown outcome: the inputs stay and the same request is reused to confirm it.
    for (let attempt = 0; attempt < 2; attempt += 1) {
      await page.route("**/*ask_topic_ai*", async route => {
        rejected.push(route.request().postDataJSON().request as AskRequest);
        await route.abort("failed");
      }, { times: 1 });
      await askButton(page).click();
      await expect(askForm(page).getByRole("alert")).toHaveText(formUnknown);
      await expect(askButton(page)).toBeEnabled();
      await expect(questionInput(page)).toHaveValue(question);
      await expect(await openFacilitationMode(page)).toHaveValue("");
      expect(rejected).toHaveLength(attempt + 1);
    }
    expect(rejected[1].command_id).toBe(rejected[0].command_id);
    expect(rejected[1].question).toBe(question);
    expect(rejected[1].facilitation_mode ?? null).toBeNull();
    expect(posts).toBe(2);
    // While the outcome is unknown a changed mode is not sent: the earlier request must be confirmed unchanged first.
    await chooseFacilitationMode(page, "clarification");
    await askButton(page).click();
    await expect(askForm(page).getByRole("alert")).toHaveText(formUnconfirmedEdited);
    await expect(questionInput(page)).toHaveValue(question);
    await expect(privatePanel(page).getByRole("article")).toHaveCount(0);
    expect(posts).toBe(2);
    // Back to the unchanged inputs: the same command confirms the question once.
    await chooseFacilitationMode(page, "");
    const confirmed = page.waitForRequest(request => request.method() === "POST" && request.url().includes("ask_topic_ai"));
    const confirmation = page.waitForResponse(response => response.request().method() === "POST" && response.url().includes("ask_topic_ai"));
    await askButton(page).click();
    const resent = (await confirmed).postDataJSON().request as AskRequest;
    expect(resent.command_id).toBe(rejected[0].command_id);
    expect(resent.question).toBe(question);
    expect(resent.facilitation_mode ?? null).toBeNull();
    expect((await confirmation).ok()).toBe(true);
    await expect(answer(page, question)).toBeVisible();
    await expect(answer(page, question).getByText(modeLabel, { exact: true })).toHaveCount(0);
    await expect(privatePanel(page).getByRole("article")).toHaveCount(1);
    await expect(remaining(page)).toHaveText(`Remaining questions: ${questionLimit - 1}`);
    // Once confirmed, an explicit mode is new input: a new command.
    const followUp = `Clarify the retried question ${randomUUID()}`;
    await chooseFacilitationMode(page, "clarification");
    await questionInput(page).fill(followUp);
    const submitted = page.waitForRequest(request => request.method() === "POST" && request.url().includes("ask_topic_ai"));
    const response = page.waitForResponse(response => response.request().method() === "POST" && response.url().includes("ask_topic_ai"));
    await askButton(page).click();
    const changed = (await submitted).postDataJSON().request as AskRequest;
    expect(changed.command_id).not.toBe(rejected[0].command_id);
    expect(changed.question).toBe(followUp);
    expect(changed.facilitation_mode).toBe("clarification");
    expect((await response).ok()).toBe(true);
    await expect(answer(page, followUp).getByText(modeLabel, { exact: true })).toBeVisible();
    await expect(privatePanel(page).getByRole("article")).toHaveCount(2);
    await expect(remaining(page)).toHaveText(`Remaining questions: ${questionLimit - 2}`);
  } finally {
    await context.close();
    rmSync(directory, { recursive: true, force: true });
  }
});

test("another member cannot read a private turn and a shared recipient sees no private mode label", async ({ browser }) => {
  const directory = mkdtempSync(join(tmpdir(), "ideapot-mode-sharing-"));
  const contexts = await Promise.all(handles.map(() => browser.newContext()));
  try {
    const { approved } = seed(directory);
    const [owner, member] = await Promise.all(contexts.map(context => context.newPage()));
    await signIn(owner, handles[0], passwords[0]!);
    await signIn(member, handles[1], passwords[1]!);
    await openTopicSession(owner, approved);
    await chooseFacilitationMode(owner, "clarification");
    const question = `Owner-only clarification question ${randomUUID()}`;
    const payload = await ask(owner, question);
    await expect(answer(owner, question).getByText(modeLabel, { exact: true })).toBeVisible();
    await openEvidence(member, approved);
    await openPrivateTools(member);
    await expect(member.getByRole("button", { name: "Open private session", exact: true })).toBeEnabled();
    await expect(privatePanel(member).getByRole("article")).toHaveCount(0);
    // The understanding and decision panels stand on their own areas now; none of the member's areas shows the private turn.
    for (const area of ["understanding", "decision", "evidence"] as const) {
      await goToArea(member, area);
      for (const surface of [await member.content(), await member.locator("body").ariaSnapshot()]) {
        for (const secret of [question, payload.session_id, modeLabel, modelMarker]) expect(surface).not.toContain(secret);
      }
    }

    await shareItem(privatePanel(owner), "Share Q&A 1").click();
    const preview = sharingPreview(owner);
    await expect(permissionPanel(preview)).toBeVisible();
    await preview.getByRole("checkbox", { name: handles[1], exact: true }).check();
    await expect(preview.getByText(modeLabel, { exact: true })).toHaveCount(0);
    await expect(aiGeneratedNotice(preview)).toHaveText(generatedNotice);
    const share = preview.getByRole("button", { name: "Share", exact: true });
    await expect(share).toBeEnabled();
    await expect(share).not.toHaveAttribute("aria-disabled");
    await share.click();
    await expect(owner.getByRole("status").filter({ hasText: /^Shared\.$/ })).toBeVisible();
    await expect(preview).toHaveCount(0);
    // The body is taken as it arrives: a received-shares read of the page the reload leaves has lost its body to the reload and is not taken.
    const receivedRead = responseText(member, response => response.ok() && response.url().includes("read_received_shares_reflected"));
    await member.reload();
    await ready(member);
    const receivedWire = (await receivedRead).text;
    expect(receivedWire).toContain(question);
    expect(receivedWire).not.toContain('"facilitation_mode"');
    const received = member.getByRole("region", { name: "Shared with you", exact: true });
    await expect(received.getByText(question, { exact: true })).toBeVisible();
    await expect(aiGeneratedNotice(received)).toHaveText(generatedNotice);
    await expect(received.getByRole("heading", { name: "Evidence", exact: true })).toBeVisible();
    await expect(received.getByText(modeLabel, { exact: true })).toHaveCount(0);
    await openPrivatePanel(member);
    await expect(privatePanel(member).getByRole("article")).toHaveCount(0);
    await expect(member.getByText(modeLabel, { exact: true })).toHaveCount(0);
  } finally {
    await Promise.all(contexts.map(context => context.close()));
    rmSync(directory, { recursive: true, force: true });
  }
});

test("clarification consumes the existing question budget and the exhausted form disables mode selection", async ({ browser }) => {
  test.setTimeout(180_000);
  const directory = mkdtempSync(join(tmpdir(), "ideapot-mode-limit-"));
  const context = await browser.newContext();
  try {
    const { approved } = seed(directory);
    const page = await context.newPage();
    await signIn(page, handles[0], passwords[0]!);
    await openTopicSession(page, approved);
    for (let index = 0; index < questionLimit; index += 1) {
      const select = await openFacilitationMode(page);
      await expect(select).toBeEnabled();
      await expect(select).toHaveValue("");
      await select.selectOption("clarification");
      const question = `Budgeted clarification ${index + 1}`;
      await ask(page, question);
      await expect(answer(page, question).getByText(modeLabel, { exact: true })).toBeVisible();
      await expect(remaining(page)).toHaveText(`Remaining questions: ${questionLimit - index - 1}`);
      await expect(mode(page)).toHaveValue("");
    }
    await expect(sessionStatus(page, "Question budget exhausted. Unresolved questions remain.")).toBeVisible();
    await expect(mode(page)).toBeDisabled();
    await expect(questionInput(page)).toBeDisabled();
    await expect(askButton(page)).toBeDisabled();
    await page.reload();
    await ready(page);
    await openPrivatePanel(page);
    await expect(await openFacilitationMode(page)).toBeDisabled();
    await expect(remaining(page)).toHaveText("Remaining questions: 0");
  } finally {
    await context.close();
    rmSync(directory, { recursive: true, force: true });
  }
});

test("choosing clarification cannot bypass processing approval and preserves the rejected draft", async ({ browser }) => {
  const directory = mkdtempSync(join(tmpdir(), "ideapot-mode-approval-"));
  const context = await browser.newContext();
  try {
    const { unapproved } = seed(directory);
    const page = await context.newPage();
    await signIn(page, handles[0], passwords[0]!);
    await openTopicSession(page, unapproved);
    await chooseFacilitationMode(page, "clarification");
    const question = `Question without processing approval ${randomUUID()}`;
    await questionInput(page).fill(question);
    const response = page.waitForResponse(response => response.request().method() === "POST" && response.url().includes("ask_topic_ai"));
    await askButton(page).click();
    expect(await askRefusal(page, await response)).toBe("Denied");
    await expect(privatePanel(page).getByRole("alert")).toHaveText("Not asked: AI is not available for this topic. No question was used.");
    await expect(askButton(page)).toBeEnabled();
    await expect(mode(page)).toBeEnabled();
    await expect(mode(page)).toHaveValue("clarification");
    await expect(questionInput(page)).toHaveValue(question);
    await expect(remaining(page)).toHaveText(`Remaining questions: ${questionLimit}`);
    await expect(privatePanel(page).getByRole("article")).toHaveCount(0);
    await expect(aiGeneratedNotice(privatePanel(page))).toHaveCount(0);
    await page.reload();
    await ready(page);
    await openPrivatePanel(page);
    await expect(askButton(page)).toBeEnabled();
    await expect(remaining(page)).toHaveText(`Remaining questions: ${questionLimit}`);
    await expect(privatePanel(page).getByRole("article")).toHaveCount(0);
  } finally {
    await context.close();
    rmSync(directory, { recursive: true, force: true });
  }
});

function seed(directory: string): { approved: string; unapproved: string } {
  const unique = randomUUID();
  const fixture = JSON.parse(readFileSync(join(__dirname, "fixtures", "tracer.json"), "utf8"));
  fixture.topics = ["approved", "unapproved"].map(key => ({ key: `${key}-${unique}`, owner: handles[0], title: `Facilitation mode ${key} ${unique}`, purpose: "Clarify recorded evidence without a verdict", members: [handles[1]], related: [] }));
  fixture.data_processing.approved_topics = [`approved-${unique}`];
  const path = join(directory, "fixture.json");
  writeFileSync(path, JSON.stringify(fixture));
  const seeded = JSON.parse(execFileSync(cli!, ["seed", "--fixture", path, "--json"], { encoding: "utf8", env: process.env, stdio: ["ignore", "pipe", "pipe"] }));
  const id = (key: string): string => {
    const topic = seeded.topics.find((entry: { key: string }) => entry.key === `${key}-${unique}`);
    if (!topic) throw new Error(`Seed CLI omitted ${key} facilitation-mode topic`);
    return topic.topic_id;
  };
  return { approved: id("approved"), unapproved: id("unapproved") };
}

async function openTopicSession(page: Page, topic: string) {
  await openEvidence(page, topic);
  await openSession(page, "always");
}

async function ask(page: Page, question: string) {
  await expect(askButton(page)).toBeEnabled();
  await questionInput(page).fill(question);
  const response = page.waitForResponse(response => response.request().method() === "POST" && response.url().includes("ask_topic_ai"));
  await askButton(page).click();
  const result = await response;
  expect(result.ok()).toBe(true);
  const payload = await askSession<Session>(page, result);
  await expect(questionInput(page)).toHaveValue("");
  await expect(answer(page, question)).toBeVisible();
  return payload;
}
