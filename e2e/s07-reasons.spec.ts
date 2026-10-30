import { execFileSync } from "node:child_process";
import { mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { randomUUID } from "node:crypto";
import { expect as baseExpect, test } from "@playwright/test";
import type { Locator, Page } from "@playwright/test";

const cli = process.env.IDEAPOT_CLI;
const owner = "tracer_owner";
const password = process.env.TRACER_OWNER_PASSWORD;
if (!cli || !password || !process.env.TRACER_OBSERVER_PASSWORD) throw new Error("Set IDEAPOT_CLI and both tracer passwords");
const expect = baseExpect.configure({ timeout: 15_000 });
const question = "What does the current evidence establish?";
const genericReason = "Topic context changed — review your understanding again.";
const workbench = (page: Page) => page.locator('[data-component="topic-workbench"]');
const understanding = (page: Page) => page.locator('[data-component="alignment-record"]');

test.describe("S-07 invalidation reasons survive a server-backed reload", () => {
  test.setTimeout(120_000);

  test("material revision explains the original and current versions", async ({ page }) => {
    const directory = mkdtempSync(join(tmpdir(), "ideapot-s07-material-"));
    try {
      const topic = seed(directory);
      const title = "Public versioned evidence";
      const material = command(directory, topic, { RegisterMaterial: { filename: "memo.md", title, body: "# Public evidence version one", audience: "Topic members", original_location: "https://example.test/evidence", source_revision: null, authored_at_micros: null } });
      await open(page, topic);
      const before = await align(page);

      const record = page.locator(`#material-${material}`);
      const revision = await form(record, "Register new version");
      await revision.getByLabel("Markdown file", { exact: true }).setInputFiles({ name: "memo.md", mimeType: "text/markdown", buffer: Buffer.from("# Public evidence version two") });
      await revision.getByLabel("Reason for new version", { exact: true }).fill("Correct the public evidence");
      await submit(revision, "Register new version", "workbench");
      await expect(record).toContainText("Version 2");

      await assertReloadedReason(page, before, `No longer current: “${title}” changed from v1 to v2 at Topic v${before + 1}. Reason: Correct the public evidence.`);
      await expect(page.locator(`#material-${material}`)).toContainText("Version 2");
    } finally {
      rmSync(directory, { recursive: true, force: true });
    }
  });

  test("accepted objection with public evidence explains the corrected claim state", async ({ page }) => {
    const directory = mkdtempSync(join(tmpdir(), "ideapot-s07-claim-"));
    try {
      const topic = seed(directory);
      const title = "Public review evidence";
      const material = command(directory, topic, { RegisterMaterial: { filename: "memo.md", title, body: "# Public review evidence", audience: "Topic members", original_location: "https://example.test/evidence", source_revision: null, authored_at_micros: null } });
      const body = "The public record supports the assertion";
      const claim = command(directory, topic, { RecordClaim: { body, form: "Claim", state: "Uncertainty", evidence: [{ material_id: material, version: 1 }], condition: null, scope: null, review_result: null } });
      await open(page, topic);
      const before = await align(page);

      const record = page.locator(`#claim-${claim}`);
      const raise = await form(record, "Raise objection");
      await raise.getByRole("combobox", { name: "Target cited evidence", exact: true }).selectOption(`${material}:1`);
      const reason = "Check the claim against the public evidence";
      await raise.getByLabel("Reason", { exact: true }).fill(reason);
      await submit(raise, "Raise objection", "workbench");
      const objection = record.locator('[id^="objection-"]').filter({ has: page.getByText(reason, { exact: true }) });
      await expect(objection).toContainText("Reviewing");
      const resolve = await form(objection, "Resolve objection");
      await resolve.getByRole("combobox", { name: "Resolution", exact: true }).selectOption("Accepted");
      await resolve.getByRole("combobox", { name: "Verification state", exact: true }).selectOption("Verified fact");
      await resolve.getByLabel("Review result", { exact: true }).fill("The public evidence confirms the assertion");
      await resolve.getByRole("checkbox", { name: `${title} v1`, exact: true }).check();
      await submit(resolve, "Resolve objection", "workbench");
      await expect(record).toContainText("Corrected after objection: Uncertainty → Verified fact; result The public evidence confirms the assertion");

      await assertReloadedReason(page, before, `A claim was corrected after an objection: “${body}” Uncertainty → Verified fact`);
      await expect(page.locator(`#claim-${claim}`)).toContainText("Corrected after objection: Uncertainty → Verified fact");
    } finally {
      rmSync(directory, { recursive: true, force: true });
    }
  });

  test("invariant revision explains the revised statement and version", async ({ page }) => {
    const directory = mkdtempSync(join(tmpdir(), "ideapot-s07-invariant-"));
    try {
      const topic = seed(directory);
      const invariant = command(directory, topic, { ProposeInvariant: { statement: "Preserve source provenance", source: "Initial charter", applicability: "Every claim" } });
      await open(page, topic);
      const before = await align(page);

      const statement = "Preserve exact source versions";
      const record = page.locator(`#invariant-${invariant}`);
      const revision = await form(record, "Revise invariant");
      await revision.getByLabel("Statement", { exact: true }).fill(statement);
      await revision.getByLabel("Source", { exact: true }).fill("Reviewed charter");
      await revision.getByLabel("Applicability", { exact: true }).fill("Every evidence-backed claim");
      await revision.getByLabel("Change reason", { exact: true }).fill("Make the original source version explicit");
      await submit(revision, "Revise invariant", "workbench");
      await expect(record.locator(":scope > p").first()).toHaveText(statement);

      await assertReloadedReason(page, before, `Invariant “${statement}” was revised to v2`);
      await expect(page.locator(`#invariant-${invariant}`).locator(":scope > p").first()).toHaveText(statement);
    } finally {
      rmSync(directory, { recursive: true, force: true });
    }
  });
});

// The existing seed accepts topic setup and material registrations, not historical
// events. Current commands attach causes; cause-less legacy-event wording is
// covered below the browser layer rather than by fabricating persisted events.
function seed(directory: string): string {
  const unique = randomUUID();
  const key = `s07-reasons-${unique}`;
  const fixture = JSON.parse(readFileSync(join(__dirname, "fixtures", "tracer.json"), "utf8"));
  fixture.topics = [{ key, owner, title: `S-07 reasons ${unique}`, purpose: "Explain why understanding needs another review", members: ["tracer_observer"], related: [] }];
  fixture.data_processing.approved_topics = [key];
  const path = join(directory, "fixture.json");
  writeFileSync(path, JSON.stringify(fixture));
  const seeded = JSON.parse(execFileSync(cli!, ["seed", "--fixture", path, "--json"], { encoding: "utf8", env: process.env }));
  const topic = seeded.topics.find((entry: { key: string }) => entry.key === key)?.topic_id;
  if (!topic) throw new Error("Seed CLI omitted the S-07 reasons topic");
  return topic;
}
function command(directory: string, topic_id: string, action: unknown): string {
  const path = join(directory, `${randomUUID()}.json`);
  writeFileSync(path, JSON.stringify({ command_id: randomUUID(), topic_id, action }));
  return JSON.parse(execFileSync(cli!, ["admin", "workbench", "--as", owner, "--command", path], { encoding: "utf8", env: process.env })).target_id;
}
async function open(page: Page, topic: string) {
  page.setDefaultTimeout(15_000);
  await page.goto("/login");
  await page.getByRole("textbox", { name: "Account handle" }).fill(owner);
  await page.getByLabel("Password", { exact: true }).fill(password!);
  await page.getByRole("button", { name: "Sign in", exact: true }).click();
  await page.waitForURL("**/");
  await page.goto(`/topic/${topic}`);
  await ready(page);
}
async function ready(page: Page) {
  await expect(workbench(page)).toHaveAttribute("data-hydrated", "true");
  await expect(workbench(page)).toHaveAttribute("data-reflected-cursor", /.+/);
  await expect(understanding(page)).toHaveAttribute("data-hydrated", "true");
  await expect(understanding(page).locator("[data-reflected-cursor] > p").first()).toContainText("Topic v");
}
async function form(root: Locator, name: string): Promise<Locator> {
  const disclosure = root.locator("details").filter({ has: root.page().locator(":scope > summary", { hasText: new RegExp(`^${name}$`) }) });
  if (!(await disclosure.evaluate(element => (element as HTMLDetailsElement).open))) await disclosure.locator(":scope > summary").click();
  return disclosure.getByRole("form", { name, exact: true });
}
async function submit(target: Locator, name: string, module: "workbench" | "understanding") {
  const response = target.page().waitForResponse(response => response.request().method() === "POST" && response.url().includes(`submit_${module}`));
  await target.getByRole("button", { name, exact: true }).click();
  expect((await response).ok()).toBe(true);
  // Accepted resolution removes its form after the workbench refresh.
  if (name !== "Resolve objection") await expect(target.getByRole("status")).toHaveText("Committed.");
}
async function align(page: Page): Promise<number> {
  const add = await form(understanding(page), "Add key question");
  await add.getByLabel("Key question", { exact: true }).fill(question);
  await submit(add, "Add key question", "understanding");
  const check = await form(understanding(page), "Check understanding");
  await check.getByLabel(question, { exact: true }).fill("Review the claim against the current public evidence and invariants");
  await check.getByLabel("Reason", { exact: true }).fill("Reviewed the present topic context");
  await submit(check, "Check understanding", "understanding");
  const version = Number((await understanding(page).locator("[data-reflected-cursor] > p").first().innerText()).match(/Topic v(\d+)/)![1]);
  await expect(understanding(page).getByText(`Aligned at Topic v${version}.`, { exact: true })).toBeVisible();
  await expect(understanding(page)).not.toContainText(genericReason);
  await expect(understanding(page)).not.toContainText("Invalidated at Topic");
  return version;
}
async function assertReloadedReason(page: Page, before: number, reason: string) {
  await page.reload();
  await ready(page);
  const record = understanding(page);
  await expect(record.locator("[data-reflected-cursor] > p").first()).toContainText(`Topic v${before + 1} ·`);
  await expect(record.getByText(`Aligned at Topic v${before}.`, { exact: true })).toBeVisible();
  await expect(record.getByText(`Recorded for Topic v${before}; the topic is now at v${before + 1}.`, { exact: true })).toBeVisible();
  await expect(record.getByText(reason, { exact: true })).toHaveCount(1);
  await expect(record.getByText(reason, { exact: true })).toBeVisible();
  await expect(record).not.toContainText(genericReason);
  if (!reason.startsWith("No longer current:")) await expect(record).not.toContainText("No longer current:");
}
