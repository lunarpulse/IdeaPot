import { execFileSync } from "node:child_process";
import { mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { randomUUID } from "node:crypto";
import { expect, test } from "@playwright/test";
import type { Page } from "@playwright/test";
import { askSession, openDecision, openEvidence, openPrivatePanel, openSession, openTopic, openUnderstanding, readyOverview, routes, signIn } from "./support";

const ownerHandle = "tracer_owner";
const memberHandle = "tracer_observer";
const ownerPassword = process.env.TRACER_OWNER_PASSWORD;
const memberPassword = process.env.TRACER_OBSERVER_PASSWORD;
const cliPath = process.env.IDEAPOT_CLI;
if (!ownerPassword || !memberPassword) {
  throw new Error("TRACER_OWNER_PASSWORD and TRACER_OBSERVER_PASSWORD must be set");
}
if (!cliPath) throw new Error("IDEAPOT_CLI must point to a built ideapot-cli binary");

test("topic membership grants topic access but never another person's private session", async ({ browser }) => {
  const tempDir = mkdtempSync(join(tmpdir(), "ideapot-access-boundary-"));
  const unique = randomUUID();
  const memberTopicTitle = `Member-visible topic ${unique}`;
  const privateTopicTitle = `Private topic ${unique}`;
  const privateQuestion = `Owner-only question ${unique}`;
  const memberQuestion = `Member-only question ${unique}`;
  try {
    const fixture = JSON.parse(readFileSync(join(__dirname, "fixtures", "tracer.json"), "utf8"));
    const memberTopicKey = `access-member-${unique}`;
    const privateTopicKey = `access-private-${unique}`;
    fixture.topics[0] = {
      ...fixture.topics[0],
      key: memberTopicKey,
      title: memberTopicTitle,
      purpose: `Member topic purpose ${unique}`,
      members: [memberHandle],
    };
    fixture.topics.push({
      key: privateTopicKey,
      owner: ownerHandle,
      title: privateTopicTitle,
      purpose: `Private purpose ${unique}`,
      members: [],
      related: [],
    });
    fixture.data_processing.approved_topics = [memberTopicKey, privateTopicKey];
    const fixturePath = join(tempDir, "fixture.json");
    writeFileSync(fixturePath, JSON.stringify(fixture));
    const output = execFileSync(cliPath, ["seed", "--fixture", fixturePath, "--json"], {
      encoding: "utf8",
      env: process.env,
      stdio: ["ignore", "pipe", "pipe"],
    });
    const seeded = JSON.parse(output);
    const topicId = (key: string) => seeded.topics.find((topic: { key: string }) => topic.key === key)?.topic_id;
    const memberTopicId = topicId(memberTopicKey);
    const privateTopicId = topicId(privateTopicKey);
    const ownerId = seeded.people.find((person: { handle: string }) => person.handle === ownerHandle)?.account_id;
    if (!memberTopicId || !privateTopicId || !ownerId) throw new Error("Seed omitted access fixture IDs");

    const ownerContext = await browser.newContext();
    const memberContext = await browser.newContext();
    try {
      const owner = await ownerContext.newPage();
      await signIn(owner, ownerHandle, ownerPassword, { defaultTimeout: null });
      await owner.getByRole("link", { name: memberTopicTitle, exact: true }).click();
      await readyOverview(owner);
      const [openSessionResponse] = await Promise.all([
        owner.waitForResponse(response =>
          response.request().method() === "POST" &&
          response.url().includes("open_topic_ai_session")),
        openSession(owner, "always"),
      ]);
      const ownerSessionId = (await openSessionResponse.json()).session_id as string;
      expect(ownerSessionId).toBeTruthy();
      await expect(owner.getByRole("button", { name: "Ask privately", exact: true })).toBeEnabled();
      const ownerAnswerMarker = await askPrivately(owner, privateQuestion);
      // This secret exists only in the answer, not in either submitted question.
      expect(ownerAnswerMarker).not.toContain(unique);
      expect(privateQuestion).not.toContain(ownerAnswerMarker);
      expect(memberQuestion).not.toContain(ownerAnswerMarker);

      const member = await memberContext.newPage();
      await signIn(member, memberHandle, memberPassword, { defaultTimeout: null });
      await expect(member.getByRole("link", { name: memberTopicTitle, exact: true })).toBeVisible();
      await expect(member.getByRole("link", { name: privateTopicTitle, exact: true })).toHaveCount(0);
      await member.goto(routes.topic(memberTopicId));
      await expect(member.getByRole("heading", { name: memberTopicTitle, exact: true })).toBeVisible();
      await readyOverview(member);
      await openSession(member, "always");
      await expect(member.getByRole("button", { name: "Ask privately", exact: true })).toBeEnabled();
      const memberAnswerMarker = await askPrivately(member, memberQuestion);
      expect(memberAnswerMarker).not.toBe(ownerAnswerMarker);
      await expect(member.getByText(privateQuestion, { exact: true })).toHaveCount(0);
      const memberHtml = await member.content();
      const memberAria = await member.locator("body").ariaSnapshot();
      const memberPageTitle = await member.title();
      for (const secret of [privateTopicTitle, privateQuestion, ownerAnswerMarker, privateTopicId, ownerSessionId]) {
        expect(memberHtml).not.toContain(secret);
        expect(memberAria).not.toContain(secret);
        expect(memberPageTitle).not.toContain(secret);
      }

      await assertUnavailableIsIndistinguishable(member, privateTopicId, randomUUID(), privateTopicTitle, privateQuestion);
      const removalEnv = process.env;
      execFileSync(cliPath, [
        "admin", "topic-member", "remove", "--topic", memberTopicId,
        "--actor-id", ownerId, "--member-handle", memberHandle,
      ], { env: removalEnv, stdio: "pipe" });
      await member.goto(routes.home());
      await expect(member.locator("body")).not.toContainText(memberTopicTitle);
      await assertUnavailableIsIndistinguishable(member, memberTopicId, randomUUID(), memberTopicTitle, memberQuestion);
      execFileSync(cliPath, [
        "admin", "topic-member", "admit", "--topic", memberTopicId,
        "--actor-id", ownerId, "--member-handle", memberHandle,
      ], { env: removalEnv, stdio: "pipe" });
      await member.goto(routes.topic(memberTopicId));
      await expect(member.getByRole("heading", { name: memberTopicTitle, exact: true })).toBeVisible();
      await readyOverview(member);
      await openPrivatePanel(member);
      await expect(member.getByText(memberQuestion, { exact: true })).toBeVisible();
      await expect(member.getByText(privateQuestion, { exact: true })).toHaveCount(0);
      await expect(member.getByText(memberAnswerMarker, { exact: true })).toBeVisible();
      await expect(member.getByText(ownerAnswerMarker, { exact: true })).toHaveCount(0);
    } finally {
      await ownerContext.close();
      await memberContext.close();
    }
  } finally {
    rmSync(tempDir, { recursive: true, force: true });
  }
});

async function askPrivately(page: Page, question: string): Promise<string> {
  await page.getByRole("textbox", { name: "Question" }).fill(question);
  const [response] = await Promise.all([
    page.waitForResponse(response =>
      response.request().method() === "POST" &&
      response.url().includes("ask_topic_ai")),
    page.getByRole("button", { name: "Ask privately" }).click(),
  ]);
  expect(response.ok()).toBe(true);
  const session = await askSession<{ turns: { question: string; answer: { evidence: string[] } }[] }>(page, response);
  const turn = session.turns.find((turn: { question: string }) => turn.question === question)!;
  expect(turn).toBeDefined();
  const marker = turn.answer.evidence.find((value: string) =>
    /^Synthetic answer marker [0-9a-f]{16}$/.test(value))!;
  expect(marker).toBeDefined();
  await expect(page.getByText(question, { exact: true })).toBeVisible();
  await expect(page.getByText(marker, { exact: true })).toBeVisible();
  return marker;
}

/**
 * Someone else's topic and a random id refuse alike on the overview and on the evidence and claims, understanding and decision areas:
 * the same body text, accessibility tree and title as the overview's refusal of the denied topic, and nothing of the denied topic.
 */
async function assertUnavailableIsIndistinguishable(
  page: Page,
  deniedId: string,
  missingId: string,
  privateTitle: string,
  privateQuestion: string,
) {
  await openTopic(page, deniedId, null);
  await expect(page.getByRole("heading", { name: "Topic unavailable" })).toBeVisible();
  const deniedText = await page.locator("body").innerText();
  const deniedAria = await page.locator("body").ariaSnapshot();
  const deniedTitle = await page.title();
  for (const open of [openTopic, openEvidence, openUnderstanding, openDecision]) {
    await open(page, deniedId, null);
    await expect(page.getByRole("heading", { name: "Topic unavailable" })).toBeVisible();
    const deniedHtml = await page.content();
    const deniedAreaAria = await page.locator("body").ariaSnapshot();
    const deniedAreaTitle = await page.title();
    for (const secret of [deniedId, privateTitle, privateQuestion]) {
      expect(deniedHtml).not.toContain(secret);
      expect(deniedAreaAria).not.toContain(secret);
      expect(deniedAreaTitle).not.toContain(secret);
    }
    expect(await page.locator("body").innerText()).toBe(deniedText);
    expect(deniedAreaAria).toBe(deniedAria);
    expect(deniedAreaTitle).toBe(deniedTitle);
    await open(page, missingId, null);
    await expect(page.getByRole("heading", { name: "Topic unavailable" })).toBeVisible();
    expect(await page.locator("body").innerText()).toBe(deniedText);
    expect(await page.locator("body").ariaSnapshot()).toBe(deniedAria);
    expect(await page.title()).toBe(deniedTitle);
  }
}
