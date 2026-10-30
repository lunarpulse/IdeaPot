import { execFileSync } from "node:child_process";
import { mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { randomUUID } from "node:crypto";
import { expect, test } from "@playwright/test";
import type { Page } from "@playwright/test";

const ownerAccount = {
  handle: "tracer_owner",
  password: process.env.TRACER_OWNER_PASSWORD,
};
const observerAccount = {
  handle: "tracer_observer",
  password: process.env.TRACER_OBSERVER_PASSWORD,
};
const questionLimit = Number(process.env.IDEAPOT_QUESTION_LIMIT ?? "10");

if (!ownerAccount.password || !observerAccount.password) {
  throw new Error("TRACER_OWNER_PASSWORD and TRACER_OBSERVER_PASSWORD must be set");
}
if (!Number.isSafeInteger(questionLimit) || questionLimit < 1) {
  throw new Error("IDEAPOT_QUESTION_LIMIT must be a positive integer");
}

test("private AI answers exhaust the configured budget and stay hidden from another account", async ({ browser }) => {
  const cliPath = process.env.IDEAPOT_CLI;
  if (!cliPath) {
    throw new Error("IDEAPOT_CLI must point to a built ideapot-cli binary");
  }
  const tempDir = mkdtempSync(join(tmpdir(), "ideapot-ai-session-"));
  try {
    const fixture = JSON.parse(readFileSync(join(__dirname, "fixtures", "tracer.json"), "utf8"));
    const unique = randomUUID();
    const topicKey = `ai-session-${unique}`;
    const topicTitle = `AI private topic ${unique}`;
    const topicPurpose = `Private AI purpose ${unique}`;
    fixture.topics[0].key = topicKey;
    fixture.topics[0].title = topicTitle;
    fixture.topics[0].purpose = topicPurpose;
    fixture.data_processing.approved_topics = [topicKey];
    const actualFixturePath = join(tempDir, "fixture.json");
    writeFileSync(actualFixturePath, JSON.stringify(fixture));
    const cliEnv = { ...process.env };
    const seedOutput = execFileSync(cliPath, ["seed", "--fixture", actualFixturePath, "--json"], {
      encoding: "utf8",
      env: cliEnv,
      stdio: ["ignore", "pipe", "pipe"],
    });
    const seeded = JSON.parse(seedOutput);
    const topicId = seeded.topics.find((topic: { key: string }) => topic.key === topicKey)?.topic_id;
    if (!topicId) throw new Error("Seed CLI did not return the newly created topic ID");

    const ownerContext = await browser.newContext();
    const observerContext = await browser.newContext();
    try {
      const owner = await ownerContext.newPage();
      await signIn(owner, ownerAccount.handle, ownerAccount.password!);
      await owner.getByRole("link", { name: topicTitle, exact: true }).click();
      await expect(owner.getByRole("heading", { name: topicTitle, exact: true })).toBeVisible();
      await owner.getByRole("button", { name: "Open private session" }).click();
      await expect(owner.getByRole("button", { name: "Ask privately", exact: true })).toBeEnabled();

      let preanswered = 0;
      if (questionLimit >= 2) {
        const writer = await ownerContext.newPage();
        await writer.goto(`/topic/${topicId}`);
        await expect(writer.getByRole("button", { name: "Ask privately", exact: true })).toBeEnabled();
        let releaseResponse!: () => void;
        let responseCaptured!: () => void;
        const held = new Promise<void>(resolve => { releaseResponse = resolve; });
        const captured = new Promise<void>(resolve => { responseCaptured = resolve; });
        await owner.route("**/*ask_topic_ai*", async route => {
          const response = await route.fetch();
          responseCaptured();
          await held;
          await route.fulfill({ response });
        });
        try {
          await owner.getByRole("textbox", { name: "Question" }).fill("Private test question 1");
          await owner.getByRole("button", { name: "Ask privately" }).click();
          await captured;
          await expect(writer.getByText("Private test question 1", { exact: true })).toBeVisible();
          await writer.getByRole("textbox", { name: "Question" }).fill("Private test question 2");
          await writer.getByRole("button", { name: "Ask privately" }).click();
          await expect(owner.getByText("Private test question 2", { exact: true })).toBeVisible();
          releaseResponse();
          await expect(owner.getByRole("textbox", { name: "Question" })).toHaveValue("");
          await expect(owner.getByText("Private test question 2", { exact: true })).toBeVisible();
          await expect(owner.getByText(`Remaining questions: ${questionLimit - 2}`, { exact: true })).toBeVisible();
          preanswered = 2;
        } finally {
          releaseResponse();
          await owner.unroute("**/*ask_topic_ai*");
          await writer.close();
        }
      }

      for (let index = 0; index < questionLimit; index += 1) {
        const question = `Private test question ${index + 1}`;
        if (index >= preanswered) {
          await owner.getByRole("textbox", { name: "Question" }).fill(question);
          await owner.getByRole("button", { name: "Ask privately" }).click();
        }
        await expect(owner.getByText(question, { exact: true })).toBeVisible();
        const response = owner.getByRole("article").nth(index);
        await expect(response.getByText(question, { exact: true })).toBeVisible();
        await expect(response.getByRole("heading", { name: "Private AI response", exact: true })).toBeVisible();
        await expect(response.getByRole("heading", { name: "Evidence", exact: true })).toBeVisible();
        await expect(response.getByText("이 사안에서 확인된 내용을 바탕으로 살펴보세요.", { exact: true })).toBeVisible();
        await expect(response.getByRole("heading", { name: "Hypotheses", exact: true })).toBeVisible();
        await expect(response.getByText("가능한 설명을 검토할 수 있습니다.", { exact: true })).toBeVisible();
        await expect(response.getByRole("heading", { name: "Unknowns", exact: true })).toBeVisible();
        await expect(response.getByText("추가 확인이 필요한 정보가 있습니다.", { exact: true })).toBeVisible();
        await expect(response.getByRole("heading", { name: "Follow-up question", exact: true })).toBeVisible();
        await expect(response.getByText("어떤 근거를 더 확인하면 좋을까요?", { exact: true })).toBeVisible();
        await expect(response.getByText("남은 불확실성을 구체화하기 위해서입니다.", { exact: true })).toBeVisible();
      }

      await expect(owner.getByRole("region", { name: "Private AI facilitation", exact: true }).getByRole("status")).toContainText("Question budget exhausted. Unresolved questions remain.");
      await expect(owner.getByRole("textbox", { name: "Question" })).toBeDisabled();
      await expect(owner.getByRole("button", { name: "Ask privately" })).toBeDisabled();

      const observer = await observerContext.newPage();
      await signIn(observer, observerAccount.handle, observerAccount.password!);
      await expect(observer.getByRole("heading", { name: topicTitle })).toHaveCount(0);
      const homeText = await observer.locator("body").innerText();
      const homeAria = await observer.locator("body").ariaSnapshot();
      expect(homeText).not.toContain(topicTitle);
      expect(homeText).not.toContain(topicPurpose);
      expect(homeAria).not.toContain(topicTitle);
      expect(homeAria).not.toContain(topicPurpose);
      expect(await observer.title()).not.toContain(topicTitle);
      await expect(observer.getByRole("link", { name: topicTitle, exact: true })).toHaveCount(0);

      const baseUrl = process.env.PLAYWRIGHT_BASE_URL ?? "http://app:8080";
      const privateValues = [topicTitle, topicPurpose, "Private test question 1", "이 사안에서 확인된 내용을 바탕으로 살펴보세요."];
      const unavailable = [];
      for (const path of [`/topic/${topicId}`, `/topic/${randomUUID()}`]) {
        await observer.goto(new URL(path, baseUrl).toString());
        await expect(observer.getByRole("heading", { name: "Topic unavailable", exact: true })).toBeVisible();
        const text = await observer.locator("body").innerText();
        const aria = await observer.locator("body").ariaSnapshot();
        const title = await observer.title();
        unavailable.push({ text, aria, title });
        for (const privateValue of privateValues) {
          expect(text).not.toContain(privateValue);
          expect(aria).not.toContain(privateValue);
          expect(title).not.toContain(privateValue);
        }
      }
      expect(unavailable[0].text).toBe(unavailable[1].text);
      expect(unavailable[0].aria).toBe(unavailable[1].aria);
      expect(unavailable[0].title).toBe(unavailable[1].title);
    } finally {
      await ownerContext.close();
      await observerContext.close();
    }
  } finally {
    rmSync(tempDir, { recursive: true, force: true });
  }
});

async function signIn(page: Page, handle: string, password: string) {
  await page.goto("/login");
  await page.getByRole("textbox", { name: "Account handle" }).fill(handle);
  await page.getByLabel("Password").fill(password);
  await page.getByRole("button", { name: "Sign in" }).click();
  await page.waitForURL("**/");
  await expect(page.locator('main[data-hydrated="true"]')).toBeVisible();
}
