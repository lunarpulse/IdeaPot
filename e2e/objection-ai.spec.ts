import { execFileSync } from "node:child_process";
import { mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { randomUUID } from "node:crypto";
import { expect as baseExpect, test } from "@playwright/test";
import type { Locator, Page, Request } from "@playwright/test";

const cli = process.env.IDEAPOT_CLI;
const handles = ["tracer_owner", "tracer_observer"];
const passwords = [process.env.TRACER_OWNER_PASSWORD, process.env.TRACER_OBSERVER_PASSWORD];
if (!cli || passwords.some(value => !value)) throw new Error("Set IDEAPOT_CLI and both tracer passwords");
const expect = baseExpect.configure({ timeout: 15_000 });
const answer = (page: Page, question: string) => page.getByRole("article").filter({ has: page.getByText(question, { exact: true }) });
const remaining = (page: Page) => page.getByText(/^Remaining questions: \d+$/);

for (const resolution of ["Rejected", "Accepted"] as const) {
  test(`${resolution} objection reaches the model only after explicit submission and follow-up stays passive`, async ({ browser }) => {
    test.setTimeout(180_000);
    const directory = mkdtempSync(join(tmpdir(), "ideapot-objection-ai-"));
    const context = await browser.newContext();
    try {
      const { topic, other } = seed(directory);
      const material = register(directory, topic, "Public evidence", "Topic members");
      const claim = cite(directory, topic, material);
      const otherMaterial = register(directory, other, "Unrelated evidence", "Topic members");
      const otherClaim = cite(directory, other, otherMaterial);
      const page = await context.newPage();
      await signIn(page, 0); await open(page, other);
      const otherBefore = await page.locator(`#claim-${otherClaim}`).textContent();
      const otherVersion = await topicVersion(page);
      await open(page, topic);
      const objection = await raise(page.locator(`#claim-${claim}`), "Recorded concern about the inference", material);
      const maintain = await form(objection, "Maintain objection");
      await commit(maintain, "Maintain objection");
      const requests: Request[] = [];
      page.on("request", request => {
        if (request.method() === "POST" && /ask_topic_ai|open_topic_ai_session/.test(request.url())) requests.push(request);
      });
      await objection.getByRole("button", { name: "Ask AI about this objection", exact: true }).click();
      await expect(page.getByRole("status").filter({ hasText: /^Selected objection:/ })).toHaveText(`Selected objection: ${(await objection.getAttribute("id"))!.replace("objection-", "")}`);
      await expect(page.getByRole("textbox", { name: "Question", exact: true })).toBeFocused();
      await expect(page.getByRole("button", { name: "Open private session", exact: true })).toBeVisible();
      await expect(page.getByRole("heading", { name: "Private AI response", exact: true })).toHaveCount(0);
      expect(requests).toHaveLength(0);
      await page.getByRole("button", { name: "Open private session", exact: true }).click();
      await expect(remaining(page)).toBeVisible();
      const budget = Number((await remaining(page).innerText()).match(/\d+/)![0]);
      await objection.getByRole("button", { name: "Ask AI about this objection", exact: true }).click();
      await expect(remaining(page)).toHaveText(`Remaining questions: ${budget}`);
      expect(requests.filter(request => request.url().includes("ask_topic_ai"))).toHaveLength(0);
      expect(budget).toBeGreaterThan(1);
      await ask(page, "What uncertainty should we investigate?");
      const reviewing = answer(page, "What uncertainty should we investigate?");
      for (const fact of ["[Objection]", "Status: Reviewing", "Recorded concern about the inference", "The person who raised the objection", "No reason recorded"]) await expect(reviewing).toContainText(fact);
      await expect(remaining(page)).toHaveText(`Remaining questions: ${budget - 1}`);
      expect(requests.filter(request => request.url().includes("ask_topic_ai"))).toHaveLength(1);
      await expect(reviewing.getByRole("heading", { name: "Follow-up question", exact: true })).toBeVisible();
      await expect(reviewing.getByText("어떤 근거를 더 확인하면 좋을까요?", { exact: true })).toBeVisible();
      await reviewing.getByText("어떤 근거를 더 확인하면 좋을까요?", { exact: true }).click();
      await expect(page.getByRole("textbox", { name: "Question", exact: true })).toHaveValue("");
      await expect(remaining(page)).toHaveText(`Remaining questions: ${budget - 1}`);
      expect(requests.filter(request => request.url().includes("ask_topic_ai"))).toHaveLength(1);

      const resolve = await form(objection, "Resolve objection");
      await resolve.getByRole("combobox", { name: "Resolution", exact: true }).selectOption(resolution);
      if (resolution === "Accepted") {
        await resolve.getByRole("combobox", { name: "Verification state", exact: true }).selectOption("Verified fact");
        await resolve.getByLabel("Review result", { exact: true }).fill("Recorded review supports the correction");
        await resolve.getByRole("checkbox", { name: "Public evidence v1", exact: true }).check();
      } else {
        await resolve.getByLabel("Known reason", { exact: true }).fill("Recorded review retains the claim");
      }
      await resolve.getByRole("button", { name: "Resolve objection", exact: true }).click();
      await expect(objection.getByText(`${resolution} · Resolved by ${handles[0]}`, { exact: false })).toBeVisible();
      await objection.getByRole("button", { name: "Ask AI about this objection", exact: true }).click();
      await ask(page, "Explain the recorded review, not a new verdict");
      const resolved = answer(page, "Explain the recorded review, not a new verdict");
      await expect(resolved).toContainText(`Status: ${resolution}`);
      if (resolution === "Accepted") {
        await expect(resolved).toContainText("Recorded review supports the correction");
        await expect(resolved).toContainText("Uncertainty");
        await expect(resolved).toContainText("Verified fact");
      } else {
        await expect(resolved).toContainText("Recorded review retains the claim");
        await expect(resolved).not.toContainText("Recorded correction:");
      }
      await expect(remaining(page)).toHaveText(`Remaining questions: ${budget - 2}`);
      // Navigating away must not carry the selected objection into another topic.
      await open(page, other);
      expect(await page.locator(`#claim-${otherClaim}`).textContent()).toBe(otherBefore);
      expect(await topicVersion(page)).toBe(otherVersion);
      await page.getByRole("button", { name: "Open private session", exact: true }).click();
      await ask(page, "Ordinary question in another topic");
      await expect(answer(page, "Ordinary question in another topic")).not.toContainText("[Objection]");
      await expect(answer(page, "Ordinary question in another topic")).not.toContainText("Recorded concern about the inference");
      await open(page, topic);
      await ask(page, "Ordinary question without a selected objection");
      await expect(answer(page, "Ordinary question without a selected objection")).not.toContainText("[Objection]");
    } finally {
      await context.close(); rmSync(directory, { recursive: true, force: true });
    }
  });
}

test("second viewer receives the objection reason but no hidden citation identity or contents", async ({ browser }) => {
  const directory = mkdtempSync(join(tmpdir(), "ideapot-objection-ai-hidden-"));
  const contexts = await Promise.all(handles.map(() => browser.newContext()));
  try {
    const { topic } = seed(directory);
    const title = `Private citation ${randomUUID()}`;
    const material = register(directory, topic, title, "Only me");
    const claim = cite(directory, topic, material);
    const [owner, member] = await Promise.all(contexts.map(context => context.newPage()));
    await signIn(owner, 0); await signIn(member, 1);
    await open(owner, topic);
    const objection = await raise(owner.locator(`#claim-${claim}`), "Topic-visible objection reason", material);
    const id = await objection.getAttribute("id");
    await open(member, topic);
    const visible = member.locator(`#${id}`);
    await expect(visible).toContainText("Topic-visible objection reason");
    await visible.getByRole("button", { name: "Ask AI about this objection", exact: true }).click();
    await member.getByRole("button", { name: "Open private session", exact: true }).click();
    const response = await ask(member, "Help identify the next evidence question");
    const result = answer(member, "Help identify the next evidence question");
    await expect(result).toContainText("Status: Reviewing");
    await expect(result).toContainText("Topic-visible objection reason");
    for (const surface of [await response.text(), await result.innerText(), await member.content()]) {
      for (const secret of [material, title, "SECRET ORIGINAL CONTENT"]) expect(surface).not.toContain(secret);
    }
  } finally {
    await Promise.all(contexts.map(context => context.close())); rmSync(directory, { recursive: true, force: true });
  }
});

function seed(directory: string): { topic: string; other: string } {
  const unique = randomUUID();
  const fixture = JSON.parse(readFileSync(join(__dirname, "fixtures", "tracer.json"), "utf8"));
  fixture.topics = ["a", "b"].map(key => ({ key: `${key}-${unique}`, owner: handles[0], title: `Objection AI ${key} ${unique}`, purpose: "Facilitate without verdicts", members: [handles[1]], related: [] }));
  fixture.data_processing.approved_topics = fixture.topics.map((topic: { key: string }) => topic.key);
  const path = join(directory, "fixture.json"); writeFileSync(path, JSON.stringify(fixture));
  const seeded = JSON.parse(execFileSync(cli!, ["seed", "--fixture", path, "--json"], { encoding: "utf8", env: process.env }));
  const id = (key: string) => seeded.topics.find((entry: { key: string }) => entry.key === `${key}-${unique}`).topic_id;
  return { topic: id("a"), other: id("b") };
}
function command(directory: string, topic_id: string, action: unknown): string {
  const path = join(directory, `${randomUUID()}.json`);
  writeFileSync(path, JSON.stringify({ command_id: randomUUID(), topic_id, action }));
  return JSON.parse(execFileSync(cli!, ["admin", "workbench", "--as", handles[0], "--command", path], { encoding: "utf8", env: process.env })).target_id;
}
function register(directory: string, topic: string, title: string, audience: string) {
  return command(directory, topic, { RegisterMaterial: { filename: "memo.md", title, body: "SECRET ORIGINAL CONTENT", audience, original_location: "https://example.test/evidence", source_revision: null, authored_at_micros: null } });
}
function cite(directory: string, topic: string, material_id: string) {
  return command(directory, topic, { RecordClaim: { body: "A claim requiring review", form: "Claim", state: "Uncertainty", evidence: [{ material_id, version: 1 }], condition: null, scope: null, review_result: null } });
}
async function signIn(page: Page, index: number) {
  page.setDefaultTimeout(15_000); await page.goto("/login");
  await page.getByRole("textbox", { name: "Account handle" }).fill(handles[index]);
  await page.getByLabel("Password", { exact: true }).fill(passwords[index]!);
  await page.getByRole("button", { name: "Sign in", exact: true }).click(); await page.waitForURL("**/");
}
async function open(page: Page, topic: string) {
  await page.goto(`/topic/${topic}`);
  await expect(page.locator('[data-component="topic-workbench"][data-hydrated="true"]')).toBeVisible();
}
async function topicVersion(page: Page) {
  const panel = page.locator('[data-component="consensus-panel"]');
  const version = panel.locator("[data-reflected-cursor] > p").first();
  await expect(version).toContainText("Topic v");
  return Number((await version.innerText()).match(/Topic v(\d+)/)![1]);
}
async function form(root: Locator, name: string) {
  const disclosure = root.locator("details").filter({ has: root.page().locator(":scope > summary", { hasText: new RegExp(`^${name}$`) }) });
  if (!(await disclosure.evaluate(element => (element as HTMLDetailsElement).open))) await disclosure.locator(":scope > summary").click();
  return disclosure.getByRole("form", { name, exact: true });
}
async function commit(target: Locator, name: string) {
  await target.getByRole("button", { name, exact: true }).click();
  await expect(target.getByRole("status")).toContainText("Committed.");
}
async function raise(record: Locator, reason: string, material: string) {
  const target = await form(record, "Raise objection");
  await target.getByRole("combobox", { name: "Target cited evidence", exact: true }).selectOption(`${material}:1`);
  await target.getByLabel("Reason", { exact: true }).fill(reason); await commit(target, "Raise objection");
  const result = record.locator('[id^="objection-"]').filter({ has: record.page().getByText(reason, { exact: true }) });
  await expect(result).toContainText("Reviewing"); return result;
}
async function ask(page: Page, question: string) {
  await page.getByRole("textbox", { name: "Question", exact: true }).fill(question);
  const response = page.waitForResponse(response => response.url().includes("ask_topic_ai") && response.request().method() === "POST");
  await page.getByRole("button", { name: "Ask privately", exact: true }).click();
  const result = await response; expect(result.ok()).toBe(true);
  await expect(page.getByRole("textbox", { name: "Question", exact: true })).toHaveValue("");
  await expect(answer(page, question)).toBeVisible(); return result;
}
