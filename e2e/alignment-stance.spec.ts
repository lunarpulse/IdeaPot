import { execFileSync } from "node:child_process";
import { mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { randomUUID } from "node:crypto";
import { expect, test } from "@playwright/test";
import type { Locator, Page } from "@playwright/test";

const cli = process.env.IDEAPOT_CLI;
const ownerPassword = process.env.TRACER_OWNER_PASSWORD;
const observerPassword = process.env.TRACER_OBSERVER_PASSWORD;
if (!cli || !ownerPassword || !observerPassword) throw new Error("Set IDEAPOT_CLI and both TRACER account passwords");

test("S-07 records versioned private understanding and independent explicitly disclosed stances", async ({ browser }) => {
  const directory = mkdtempSync(join(tmpdir(), "ideapot-understanding-"));
  const unique = randomUUID();
  const ownerContext = await browser.newContext();
  const memberContext = await browser.newContext();
  try {
    const fixture = JSON.parse(readFileSync(join(__dirname, "fixtures", "tracer.json"), "utf8"));
    const key = `understanding-${unique}`;
    fixture.topics[0] = { key, owner: "tracer_owner", title: `Understanding ${unique}`, purpose: "Compare meanings", members: ["tracer_observer"], related: [] };
    fixture.topics.push({ key: `${key}-private`, owner: "tracer_owner", title: "Unrelated", purpose: "Private", members: [], related: [] });
    fixture.data_processing.approved_topics = [key];
    const path = join(directory, "fixture.json");
    writeFileSync(path, JSON.stringify(fixture));
    const seeded = JSON.parse(execFileSync(cli, ["seed", "--fixture", path, "--json"], { encoding: "utf8", env: process.env, stdio: ["ignore", "pipe", "pipe"] }));
    const topic = seeded.topics.find((value: { key: string }) => value.key === key).topic_id;
    const owner = await ownerContext.newPage();
    const member = await memberContext.newPage();
    await signIn(owner, "tracer_owner", ownerPassword);
    await signIn(member, "tracer_observer", observerPassword);
    await owner.goto(`/topic/${topic}`);
    await member.goto(`/topic/${topic}`);
    const ownerSurface = await ready(owner);
    const memberSurface = await ready(member);
    // Typing pins a draft to the version it was started on, so this rejected draft stays in the member's context.
    const noQuestions = await form(member, "Check understanding");
    await noQuestions.getByLabel("Reason", { exact: true }).fill("Cannot align without questions");
    await noQuestions.getByRole("button", { name: "Check understanding", exact: true }).click();
    await expect(noQuestions.getByRole("status")).toContainText("Add a key question");
    const add = await form(owner, "Add key question");
    await add.getByLabel("Key question", { exact: true }).fill(" ");
    await add.getByRole("button", { name: "Add key question", exact: true }).click();
    await expect(add.getByRole("status")).toContainText("Enter a key question");
    const first = `What is the scope ${unique}?`;
    const second = `What must stay unchanged ${unique}?`;
    for (const question of [first, second]) {
      await add.getByLabel("Key question", { exact: true }).fill(question);
      await commit(owner, add, "Add key question");
      await expect(memberSurface.getByRole("article").getByText(question, { exact: true })).toBeVisible();
    }
    const check = await form(owner, "Check understanding");
    const privateAnswer = `Private answer ${unique}`;
    const heldReason = `Private held reason ${unique}`;
    const alignedReason = `Private aligned reason ${unique}`;
    await check.getByLabel(first, { exact: true }).fill(privateAnswer);
    await check.getByLabel("Reason", { exact: true }).fill(heldReason);
    const held = await commit(owner, check, "Check understanding");
    await expect(ownerSurface.getByText(/^Alignment held at Topic v\d+: 1 key question/)).toBeVisible();
    await expect(ownerSurface.getByText(/^Aligned at Topic/)).toHaveCount(0);
    await check.getByLabel(first, { exact: true }).fill(privateAnswer);
    await check.getByLabel(second, { exact: true }).fill(`Private second answer ${unique}`);
    await check.getByLabel("Meaning still unclear", { exact: true }).first().check();
    await check.getByLabel("Reason", { exact: true }).fill("Meaning needs clarification");
    await commit(owner, check, "Check understanding");
    // The newest check renders first; the earlier held check stays in the collapsed history.
    await expect(ownerSurface.getByText(/^Alignment held at Topic v\d+: 1 key question/).first()).toBeVisible();
    await check.getByLabel(first, { exact: true }).fill(privateAnswer);
    await check.getByLabel(second, { exact: true }).fill(`Private second answer ${unique}`);
    await check.getByLabel("Reason", { exact: true }).fill(alignedReason);
    const aligned = await commit(owner, check, "Check understanding");
    await expect(ownerSurface.getByText(/^Aligned at Topic v\d+\.$/)).toBeVisible();
    const stance = await form(owner, "Record stance");
    await expect(stance.getByLabel("Position")).toHaveValue("");
    await expect(stance.getByLabel("Visibility")).toHaveValue("");
    await stance.getByLabel("Reason", { exact: true }).fill("Need explicit choices");
    await stance.getByRole("button", { name: "Record stance", exact: true }).click();
    await expect(stance.getByRole("status")).toContainText("Choose Position and Visibility explicitly");
    const sharedReason = `Shared opposition ${unique}`;
    await stance.getByLabel("Position").selectOption("Oppose");
    await stance.getByLabel("Visibility").selectOption({ label: "Topic members" });
    await stance.getByLabel("Reason", { exact: true }).fill(sharedReason);
    await commit(owner, stance, "Record stance");
    await expect(memberSurface.getByText("tracer_owner: Oppose", { exact: true })).toBeVisible();
    await expect(memberSurface.getByText(sharedReason, { exact: true })).toBeVisible();
    const privateReason = `Private undecided ${unique}`;
    await stance.getByLabel("Position").selectOption("Undecided");
    await stance.getByLabel("Visibility").selectOption({ label: "Only me" });
    await stance.getByLabel("Reason", { exact: true }).fill(privateReason);
    const privateStance = await commit(owner, stance, "Record stance");
    await expect(ownerSurface.getByText("tracer_owner: Undecided", { exact: true })).toBeVisible();
    await expect(ownerSurface.getByText(/^Aligned at Topic v\d+\.$/)).toBeVisible();
    await ownerSurface.getByText("Stance history", { exact: true }).click();
    await expect(ownerSurface.getByText("tracer_owner: Oppose", { exact: true })).toBeVisible();
    const reflected = member.waitForResponse(response => response.ok() && response.url().includes("read_topic_understanding"));
    await memberSurface.getByRole("button", { name: "Reload understanding", exact: true }).click();
    const dto = await (await reflected).text();
    const surfaces = [await member.content(), await member.locator("body").ariaSnapshot(), await member.title(), dto];
    for (const surface of surfaces) {
      for (const secret of [privateAnswer, heldReason, alignedReason, privateReason, held.target_id, aligned.target_id, privateStance.target_id, "Alignment held at Topic", "Aligned at Topic"]) expect(surface).not.toContain(secret);
    }
    expect(dto).not.toContain("Undecided");
    // A later question makes an old alignment historical, not current-version alignment.
    await stance.getByLabel("Position").selectOption("Support");
    await stance.getByLabel("Visibility").selectOption({ label: "Only me" });
    await stance.getByLabel("Reason", { exact: true }).fill("Preserve this stale draft");
    await add.getByLabel("Key question", { exact: true }).fill(`New question ${unique}?`);
    await commit(owner, add, "Add key question");
    await expect(ownerSurface.getByText(/^Recorded for Topic v\d+; the topic is now at v\d+\.$/)).toBeVisible();
    await stance.getByRole("button", { name: "Record stance", exact: true }).click();
    await expect(stance.getByRole("status")).toContainText("Context changed since you loaded it; reload to compare");
    await expect(stance.getByLabel("Reason", { exact: true })).toHaveValue("Preserve this stale draft");
    await ownerSurface.getByRole("button", { name: "Reload understanding", exact: true }).click();
    await expect(stance.getByLabel("Reason", { exact: true })).toHaveValue("Preserve this stale draft");
  } finally {
    await ownerContext.close();
    await memberContext.close();
    rmSync(directory, { recursive: true, force: true });
  }
});

async function signIn(page: Page, handle: string, password: string) {
  await page.goto("/login");
  await page.getByRole("textbox", { name: "Account handle" }).fill(handle);
  await page.getByLabel("Password", { exact: true }).fill(password);
  await page.getByRole("button", { name: "Sign in", exact: true }).click();
  await page.waitForURL("**/");
  await expect(page.locator('main[data-hydrated="true"]')).toBeVisible();
}
async function ready(page: Page) {
  const surface = page.locator('[data-component="alignment-record"][data-hydrated="true"]');
  await expect(surface).toBeVisible();
  await expect(surface.locator('[data-reflected-cursor]')).toHaveAttribute("data-reflected-cursor", /.+/);
  return surface;
}
async function form(page: Page, name: string): Promise<Locator> {
  const disclosure = page.locator('[data-component="alignment-record"] details').filter({ has: page.locator(":scope > summary", { hasText: new RegExp(`^${name}$`) }) });
  if (!(await disclosure.evaluate(element => (element as HTMLDetailsElement).open))) await disclosure.locator(":scope > summary").click();
  return disclosure.getByRole("form", { name, exact: true });
}
async function commit(page: Page, target: Locator, name: string): Promise<{ target_id: string }> {
  const refresh = page.waitForResponse(response => response.ok() && response.url().includes("read_topic_understanding"));
  const [response] = await Promise.all([
    page.waitForResponse(response => response.request().method() === "POST" && response.url().includes("submit_understanding")),
    target.getByRole("button", { name, exact: true }).click(),
  ]);
  expect(response.ok()).toBe(true);
  const result = await response.json();
  await expect(target.getByRole("status")).toHaveText("Committed.");
  await (await refresh).finished();
  await ready(page);
  return result;
}
