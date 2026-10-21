import { execFileSync } from "node:child_process";
import { mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { randomUUID } from "node:crypto";
import { expect, test } from "@playwright/test";
import type { Locator, Page } from "@playwright/test";

const cli = process.env.IDEAPOT_CLI;
const passwords = [process.env.TRACER_OWNER_PASSWORD, process.env.TRACER_OBSERVER_PASSWORD, process.env.TRACER_CONSULTANT_PASSWORD];
if (!cli || passwords.some(value => !value)) throw new Error("Set IDEAPOT_CLI and all three TRACER account passwords");

test("S-08 requires explicit versioned agreement, protects reasons, and previews only consensus", async ({ browser }) => {
  const directory = mkdtempSync(join(tmpdir(), "ideapot-consensus-"));
  const unique = randomUUID();
  const contexts = await Promise.all(passwords.map(() => browser.newContext()));
  try {
    const fixture = JSON.parse(readFileSync(join(__dirname, "fixtures", "tracer.json"), "utf8"));
    const key = `consensus-${unique}`;
    const handles = ["tracer_owner", "tracer_observer", "tracer_consultant"];
    const reasons = ["Maintains implementation", "Checks product meaning", "Represents client context"];
    fixture.accounts.push({ handle: "tracer_consultant", password_env: "TRACER_CONSULTANT_PASSWORD" });
    fixture.topics = [{ key, owner: handles[0], title: `Consensus ${unique}`, purpose: "Review a precise decision", members: handles.slice(1), related: handles.map((handle, index) => ({ handle, reason: reasons[index] })) }];
    fixture.data_processing.approved_topics = [key];
    const path = join(directory, "fixture.json");
    writeFileSync(path, JSON.stringify(fixture));
    const seeded = JSON.parse(execFileSync(cli, ["seed", "--fixture", path, "--json"], { encoding: "utf8", env: process.env, stdio: ["ignore", "pipe", "pipe"] }));
    const topic = seeded.topics.find((value: { key: string }) => value.key === key).topic_id;
    const pages = await Promise.all(contexts.map(context => context.newPage()));
    for (const [index, page] of pages.entries()) {
      await signIn(page, handles[index], passwords[index]!);
      await page.goto(`/topic/${topic}`);
      await ready(page);
    }
    const [owner, member, consultant] = pages;
    const question = `What does this decision include ${unique}?`;
    const add = await form(owner, "alignment-record", "Add key question");
    await add.getByLabel("Key question", { exact: true }).fill(question);
    await commit(owner, add, "Add key question", "understanding");
    for (const page of pages) await expect(page.locator('[data-component="alignment-record"]').getByRole("article").getByText(question, { exact: true })).toBeVisible();
    const wording = `Use a bounded pilot ${unique}`;
    const conditions = "Only reversible operations are included.";
    const propose = await form(owner, "consensus-panel", "Propose decision wording");
    await propose.getByLabel("Decision wording", { exact: true }).fill(wording);
    await propose.getByLabel("Conditions (optional)", { exact: true }).fill(conditions);
    await commit(owner, propose, "Propose decision wording", "agreement");
    for (const page of pages) await expect(panel(page).getByRole("heading", { name: /^Decision wording v1/ })).toBeVisible();
    const ownerStatement = await form(owner, "consensus-panel", "Your statement");
    await expect(ownerStatement.getByRole("combobox", { name: "Statement on this decision", exact: true })).toHaveValue("");
    await expect(ownerStatement.getByRole("combobox", { name: "Reason visibility", exact: true })).toHaveValue("");
    await fillStatement(ownerStatement, "Agree", "Holder", "I agree before checking understanding");
    const rejected = owner.waitForResponse(response => response.url().includes("submit_agreement"));
    await ownerStatement.getByRole("button", { name: "Submit statement", exact: true }).click();
    await rejected;
    await expect(ownerStatement.getByRole("status")).toContainText("Agreeing requires your aligned understanding check at Topic v");
    await expect(ownerStatement.getByLabel("Reason", { exact: true })).toHaveValue("I agree before checking understanding");

    const privateAnswer = `Private alignment answer ${unique}`;
    const privateCheckReason = `Private alignment reason ${unique}`;
    await align(member, question, privateAnswer, privateCheckReason);
    const sharedReason = `Shared decision reason ${unique}`;
    const memberStatement = await form(member, "consensus-panel", "Your statement");
    await fillStatement(memberStatement, "Agree", "RelatedMembers", sharedReason);
    await commit(member, memberStatement, "Submit statement", "agreement");
    const privateReason = `Private hold reason ${unique}`;
    const consultantStatement = await form(consultant, "consensus-panel", "Your statement");
    await fillStatement(consultantStatement, "Hold", "Holder", privateReason);
    await commit(consultant, consultantStatement, "Submit statement", "agreement");
    const ownerPanel = panel(owner);
    await expect(ownerPanel.getByText("Not consensus — of 3 related members: 1 agree, 1 hold, 1 not stated", { exact: true })).toBeVisible();
    for (const reason of reasons) await expect(ownerPanel.getByText(reason, { exact: true })).toBeVisible();
    const ownerRow = ownerPanel.getByRole("row").filter({ hasText: "tracer_owner" });
    await expect(ownerRow).toContainText("Not stated");
    const memberRow = ownerPanel.getByRole("row").filter({ hasText: "tracer_observer" });
    await expect(memberRow).toContainText("Agree (v1)");
    await expect(memberRow).toContainText(sharedReason);
    await expect(memberRow).toContainText("Cannot be confirmed with your access");
    const consultantRow = ownerPanel.getByRole("row").filter({ hasText: "tracer_consultant" });
    await expect(consultantRow).toContainText("Hold (v1)");
    await expect(consultantRow).toContainText("Reason not shared.");
    const preview = ownerPanel.getByRole("button", { name: "Preview official content", exact: true });
    await expect(preview).toHaveAttribute("aria-disabled", "true");
    await expect(preview).toHaveAccessibleDescription("Explicit agreement from all related members has not been collected. Silence or a product owner's sole declaration is not consensus.");
    await preview.click({ force: true });
    await expect(ownerPanel.getByRole("region", { name: "Official content preview" })).toHaveCount(0);
    for (const page of [owner, member]) {
      const response = page.waitForResponse(value => value.ok() && value.url().includes("read_topic_agreement_reflected"));
      await panel(page).getByRole("button", { name: "Reload decision", exact: true }).click();
      const dto = await (await response).text();
      for (const surface of [await page.content(), await page.locator("body").ariaSnapshot(), await page.title(), dto]) {
        expect(surface).not.toContain(privateReason);
        if (page === owner) { expect(surface).not.toContain(privateAnswer); expect(surface).not.toContain(privateCheckReason); }
      }
    }
    await align(consultant, question, "I understand the pilot", "Understood independently");
    await fillStatement(consultantStatement, "Agree", "RelatedMembers", "The bounded pilot is appropriate");
    await commit(consultant, consultantStatement, "Submit statement", "agreement");
    await align(owner, question, "I understand the implementation scope", "Scope checked");
    await fillStatement(ownerStatement, "Agree", "RelatedMembers", "Implementation scope is explicit");
    await commit(owner, ownerStatement, "Submit statement", "agreement");
    await expect(ownerPanel.getByText("Consensus — all 3 related members agree to wording v1.", { exact: true })).toBeVisible();
    await expect(preview).toHaveAttribute("aria-disabled", "false");
    await preview.click();
    const official = ownerPanel.getByRole("region", { name: "Official content preview" });
    await expect(official).toBeFocused();
    await owner.keyboard.press("Escape");
    await expect(official).toHaveCount(0);
    await expect(preview).toBeFocused();
    await preview.click();
    await expect(official).toBeFocused();
    await official.getByRole("button", { name: "Close preview", exact: true }).click();
    await expect(official).toHaveCount(0);
    await expect(preview).toBeFocused();
    await preview.click();
    await expect(official).toContainText(wording);
    await expect(official).toContainText(conditions);
    await expect(official).toContainText("Agreed by");
    for (const handle of handles) await expect(official).toContainText(handle);
    await expect(official).toContainText("This preview does not formalize the decision.");
    const revise = await form(owner, "consensus-panel", "Revise wording");
    await revise.getByLabel("Decision wording", { exact: true }).fill(`${wording}, with an explicit review`);
    await revise.getByLabel("Reason for revision", { exact: true }).fill("Clarify the review boundary");
    await commit(owner, revise, "Revise wording", "agreement");
    await expect(ownerPanel.getByRole("heading", { name: /^Decision wording v2/ })).toBeVisible();
    await expect(ownerPanel.getByText("Not consensus — of 3 related members: 3 not stated", { exact: true })).toBeVisible();
    await expect(official).toHaveCount(0);
    await ownerPanel.getByText("Statement history", { exact: true }).click();
    await expect(ownerPanel.getByText("tracer_observer: Agree (v1)", { exact: true })).toBeVisible();
    await expect(ownerPanel.getByText("tracer_consultant: Hold (v1)", { exact: true })).toBeVisible();
    await ownerPanel.getByText("Earlier wording versions", { exact: true }).click();
    await expect(ownerPanel.getByRole("heading", { name: /^Decision wording v1/ })).toBeVisible();
  } finally {
    await Promise.all(contexts.map(context => context.close()));
    rmSync(directory, { recursive: true, force: true });
  }
});

function panel(page: Page) { return page.locator('[data-component="consensus-panel"]'); }
async function ready(page: Page) {
  const surface = page.locator('[data-component="consensus-panel"][data-hydrated="true"]');
  await expect(surface).toBeVisible();
  await expect(surface.locator("[data-reflected-cursor]")).toHaveAttribute("data-reflected-cursor", /.+/);
  return surface;
}
async function signIn(page: Page, handle: string, password: string) {
  await page.goto("/login");
  await page.getByRole("textbox", { name: "Account handle" }).fill(handle);
  await page.getByLabel("Password", { exact: true }).fill(password);
  await page.getByRole("button", { name: "Sign in", exact: true }).click();
  await page.waitForURL("**/");
  await expect(page.locator('main[data-hydrated="true"]')).toBeVisible();
}
async function form(page: Page, component: string, name: string): Promise<Locator> {
  const disclosure = page.locator(`[data-component="${component}"] details`).filter({ has: page.locator(":scope > summary", { hasText: new RegExp(`^${name}$`) }) });
  if (!(await disclosure.evaluate(element => (element as HTMLDetailsElement).open))) await disclosure.locator(":scope > summary").click();
  return disclosure.getByRole("form", { name, exact: true });
}
async function fillStatement(target: Locator, position: string, audience: string, reason: string) {
  await target.getByRole("combobox", { name: "Statement on this decision", exact: true }).selectOption(position);
  await target.getByRole("combobox", { name: "Reason visibility", exact: true }).selectOption(audience);
  await target.getByLabel("Reason", { exact: true }).fill(reason);
}
async function align(page: Page, question: string, answer: string, reason: string) {
  const check = await form(page, "alignment-record", "Check understanding");
  await check.getByLabel(question, { exact: true }).fill(answer);
  await check.getByLabel("Reason", { exact: true }).fill(reason);
  await commit(page, check, "Check understanding", "understanding");
}
async function commit(page: Page, target: Locator, name: string, kind: "understanding" | "agreement") {
  const refresh = page.waitForResponse(response => response.ok() && response.url().includes(`read_topic_${kind}_reflected`));
  const [response] = await Promise.all([
    page.waitForResponse(value => value.request().method() === "POST" && value.url().includes(`submit_${kind}`)),
    target.getByRole("button", { name, exact: true }).click(),
  ]);
  expect(response.ok()).toBe(true);
  // A successful proposal replaces its form with the revision form.
  if (name !== "Propose decision wording") await expect(target.getByRole("status")).toHaveText("Committed.");
  await (await refresh).finished();
  await ready(page);
}
