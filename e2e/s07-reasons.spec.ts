import { execFileSync } from "node:child_process";
import { mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { randomUUID } from "node:crypto";
import { expect as baseExpect, test } from "@playwright/test";
import type { Page } from "@playwright/test";
import { form, goToArea, openUnderstanding, readyUnderstandingVersion, resolutionCommit, signIn, submitForm, understanding } from "./support";

const cli = process.env.IDEAPOT_CLI;
const owner = "tracer_owner";
const password = process.env.TRACER_OWNER_PASSWORD;
if (!cli || !password || !process.env.TRACER_OBSERVER_PASSWORD) throw new Error("Set IDEAPOT_CLI and both tracer passwords");
const expect = baseExpect.configure({ timeout: 15_000 });
const question = "What does the current evidence establish?";
const genericReason = "Topic context changed — review your understanding again.";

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
      await goToArea(page, "evidence");

      const record = page.locator(`#material-${material}`);
      const revision = await form(record, "Register new version");
      await revision.getByLabel("Markdown file", { exact: true }).setInputFiles({ name: "memo.md", mimeType: "text/markdown", buffer: Buffer.from("# Public evidence version two") });
      await revision.getByLabel("Reason for new version", { exact: true }).fill("Correct the public evidence");
      await submitForm(page, revision, "Register new version", resolutionCommit("workbench"));
      await expect(record).toContainText("Version 2");

      await assertReloadedReason(page, before, `No longer current: “${title}” changed from v1 to v2 at Topic v${before + 1}. Reason: Correct the public evidence.`);
      await goToArea(page, "evidence");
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
      await goToArea(page, "evidence");

      const record = page.locator(`#claim-${claim}`);
      const raise = await form(record, "Raise objection");
      await raise.getByRole("combobox", { name: "Target cited evidence", exact: true }).selectOption(`${material}:1`);
      const reason = "Check the claim against the public evidence";
      await raise.getByLabel("Reason", { exact: true }).fill(reason);
      await submitForm(page, raise, "Raise objection", resolutionCommit("workbench"));
      const objection = record.locator('[id^="objection-"]').filter({ has: page.getByText(reason, { exact: true }) });
      await expect(objection).toContainText("Reviewing");
      const resolve = await form(objection, "Resolve objection");
      await resolve.getByRole("combobox", { name: "Resolution", exact: true }).selectOption("Accepted");
      await resolve.getByRole("combobox", { name: "Verification state", exact: true }).selectOption("Verified fact");
      await resolve.getByLabel("Review result", { exact: true }).fill("The public evidence confirms the assertion");
      await resolve.getByRole("checkbox", { name: `${title} v1`, exact: true }).check();
      await submitForm(page, resolve, "Resolve objection", resolutionCommit("workbench"));
      await expect(record).toContainText("Corrected after objection: Uncertainty → Verified fact; result The public evidence confirms the assertion");

      await assertReloadedReason(page, before, `A claim was corrected after an objection: “${body}” Uncertainty → Verified fact`);
      await goToArea(page, "evidence");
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
      await goToArea(page, "evidence");

      const statement = "Preserve exact source versions";
      const record = page.locator(`#invariant-${invariant}`);
      const revision = await form(record, "Revise invariant");
      await revision.getByLabel("Statement", { exact: true }).fill(statement);
      await revision.getByLabel("Source", { exact: true }).fill("Reviewed charter");
      await revision.getByLabel("Applicability", { exact: true }).fill("Every evidence-backed claim");
      await revision.getByLabel("Change reason", { exact: true }).fill("Make the original source version explicit");
      await submitForm(page, revision, "Revise invariant", resolutionCommit("workbench"));
      await expect(record.locator(":scope > p").first()).toHaveText(statement);

      await assertReloadedReason(page, before, `Invariant “${statement}” was revised to v2`);
      await goToArea(page, "evidence");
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
  await signIn(page, owner, password!, { waitHydrated: false });
  await openUnderstanding(page, topic, readyUnderstandingVersion);
}
async function align(page: Page): Promise<number> {
  const add = await form(understanding(page), "Add key question");
  await add.getByLabel("Key question", { exact: true }).fill(question);
  await submitForm(page, add, "Add key question", resolutionCommit("understanding"));
  const check = await form(understanding(page), "Check understanding");
  await check.getByLabel(question, { exact: true }).fill("Review the claim against the current public evidence and invariants");
  await check.getByLabel("Reason", { exact: true }).fill("Reviewed the present topic context");
  await submitForm(page, check, "Check understanding", resolutionCommit("understanding"));
  const version = Number((await understanding(page).locator("[data-reflected-cursor] > p").first().innerText()).match(/Topic v(\d+)/)![1]);
  await expect(understanding(page).getByText(`Aligned at Topic v${version}.`, { exact: true })).toBeVisible();
  await expect(understanding(page)).not.toContainText(genericReason);
  await expect(understanding(page)).not.toContainText("Invalidated at Topic");
  return version;
}
/** Reloads the understanding area (moving there from the evidence and claims area) and checks the panel's reason after the reload. */
async function assertReloadedReason(page: Page, before: number, reason: string) {
  await goToArea(page, "understanding");
  await page.reload();
  await readyUnderstandingVersion(page);
  const record = understanding(page);
  await expect(record.locator("[data-reflected-cursor] > p").first()).toContainText(`Topic v${before + 1} ·`);
  await expect(record.getByText(`Aligned at Topic v${before}.`, { exact: true })).toBeVisible();
  await expect(record.getByText(`Recorded for Topic v${before}; the topic is now at v${before + 1}.`, { exact: true })).toBeVisible();
  await expect(record.getByText(reason, { exact: true })).toHaveCount(1);
  await expect(record.getByText(reason, { exact: true })).toBeVisible();
  await expect(record).not.toContainText(genericReason);
  if (!reason.startsWith("No longer current:")) await expect(record).not.toContainText("No longer current:");
}
