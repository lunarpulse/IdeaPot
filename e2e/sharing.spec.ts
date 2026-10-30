import { execFileSync } from "node:child_process";
import { mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { randomUUID } from "node:crypto";
import { expect, test } from "@playwright/test";
import type { Locator, Page } from "@playwright/test";

const cli = process.env.IDEAPOT_CLI;
const passwords = {
  tracer_owner: process.env.TRACER_OWNER_PASSWORD,
  tracer_observer: process.env.TRACER_OBSERVER_PASSWORD,
  tracer_consultant: process.env.TRACER_CONSULTANT_PASSWORD,
};
if (!cli || Object.values(passwords).some(value => !value)) {
  throw new Error("Set IDEAPOT_CLI and all three TRACER account passwords");
}
const inputBudget = Number(process.env.IDEAPOT_CONTEXT_INPUT_BUDGET);
if (!Number.isSafeInteger(inputBudget) || inputBudget < 1 || inputBudget > 0xffff_ffff) {
  throw new Error("Set IDEAPOT_CONTEXT_INPUT_BUDGET to the e2e server's positive u32 budget");
}

test("selected sharing, derived-input boundaries, cancellation and withdrawal", async ({ browser }) => {
  test.setTimeout(180_000);
  const directory = mkdtempSync(join(tmpdir(), "ideapot-sharing-"));
  const unique = randomUUID();
  const key = `sharing-${unique}`;
  const memoTitle = `Restricted memo ${unique}`;
  const memoBody = `Consultant-only material body ${unique}`;
  const memoLocation = `https://example.test/memos/${unique}`;
  const memoRevision = `revision-${unique}`;
  const chosenInsight = `Selected insight ${unique}`;
  const omittedInsight = `Unselected insight ${unique}`;
  const questions = [`First private question ${unique}`, `Second private question ${unique}`];
  const contexts = await Promise.all([browser.newContext(), browser.newContext(), browser.newContext()]);
  try {
    const fixture = JSON.parse(readFileSync(join(__dirname, "fixtures", "tracer.json"), "utf8"));
    fixture.accounts.push({ handle: "tracer_consultant", password_env: "TRACER_CONSULTANT_PASSWORD" });
    fixture.topics = [{ key, owner: "tracer_owner", title: `Sharing boundaries ${unique}`, purpose: "Review only explicitly selected content", members: ["tracer_observer", "tracer_consultant"], related: [] }];
    fixture.data_processing.approved_topics = [key];
    const fixturePath = join(directory, "fixture.json");
    writeFileSync(fixturePath, JSON.stringify(fixture));
    const seeded = JSON.parse(execFileSync(cli!, ["seed", "--fixture", fixturePath, "--json"], { encoding: "utf8", env: process.env, stdio: ["ignore", "pipe", "pipe"] }));
    const topic = seeded.topics.find((entry: { key: string }) => entry.key === key)?.topic_id;
    if (!topic) throw new Error("Seed CLI omitted sharing topic");
    const ownerId = seeded.people.find((entry: { handle: string }) => entry.handle === "tracer_owner").account_id as string;
    const membership = (action: "admit" | "remove", handle: string) =>
      execFileSync(cli!, ["admin", "topic-member", action, "--topic", topic, "--actor-id", ownerId, "--member-handle", handle], { env: process.env, stdio: ["ignore", "pipe", "pipe"] });
    const [owner, observer, consultant] = await Promise.all(contexts.map(context => context.newPage()));
    await signIn(owner, "tracer_owner", passwords.tracer_owner!);
    await signIn(observer, "tracer_observer", passwords.tracer_observer!);
    await signIn(consultant, "tracer_consultant", passwords.tracer_consultant!);
    for (const page of [owner, observer, consultant]) { await page.goto(`/topic/${topic}`); await ready(page); }

    const registration = await form(consultant, "Register material");
    await registration.getByLabel("Material title").fill(memoTitle);
    await registration.getByLabel("Material file").setInputFiles({ name: "restricted.md", mimeType: "text/markdown", buffer: Buffer.from(memoBody) });
    await expect(registration.getByText(memoBody, { exact: true })).toBeVisible();
    await registration.getByLabel("Original location", { exact: true }).fill(memoLocation);
    await registration.getByLabel("Original version", { exact: true }).fill(memoRevision);
    await registration.getByLabel("Authored on (UTC date)", { exact: true }).fill("2026-10-01");
    await registration.getByLabel("Audience").selectOption({ label: "Only me" });
    const material = await commit(consultant, registration, "Register material");
    await consultant.getByRole("region", { name: "Materials", exact: true }).getByRole("button", { name: "Share", exact: true }).click();
    await chooseRecipients(consultant, ["tracer_owner"]);
    const consultantPreview = consultant.locator('[data-component="sharing-preview"]');
    await expect(consultantPreview.locator('[data-component="shared-material-metadata"]')).toContainText(memoLocation);
    await expect(consultantPreview.locator('[data-component="shared-material-metadata"]')).toContainText(memoRevision);
    await expect(consultantPreview.locator('[data-component="shared-material-metadata"]')).toContainText("2026-10-01");
    await confirmShare(consultant);
    await expect(consultant.locator(`#material-${material.target_id}`)).toContainText("Only me · shared with tracer_owner");

    await owner.getByRole("button", { name: "Reload workbench", exact: true }).click();
    await expect(owner.getByRole("region", { name: "Shared with you", exact: true }).locator('[data-component="shared-material-metadata"]')).toContainText(memoLocation);
    await expect(owner.getByRole("region", { name: "Materials", exact: true })).toContainText("Shared with you by tracer_consultant");
    await owner.getByRole("button", { name: "Open private session", exact: true }).click();
    await expect(owner.getByRole("button", { name: "Ask privately", exact: true })).toBeEnabled();

    // Successful workbench commits refresh the mounted summary-material picker.
    const freshPrivateTitle = `New private attachment ${unique}`;
    const freshPrivateBody = `New private attachment body ${unique}`;
    const ownerRegistration = await form(owner, "Register material");
    await ownerRegistration.getByLabel("Material title").fill(freshPrivateTitle);
    await ownerRegistration.getByLabel("Material file").setInputFiles({ name: "new-private.md", mimeType: "text/markdown", buffer: Buffer.from(freshPrivateBody) });
    await ownerRegistration.getByLabel("Audience").selectOption({ label: "Only me" });
    await commit(owner, ownerRegistration, "Register material");
    await expect(owner.getByRole("checkbox", { name: `Attach material: ${freshPrivateTitle}`, exact: true })).toBeVisible();
    await expect(owner.getByRole("checkbox", { name: `Attach material: ${freshPrivateTitle}`, exact: true })).not.toBeChecked();

    // Notifications refresh materials registered by another member without a reload.
    const freshTopicTitle = `New topic attachment ${unique}`;
    await registration.getByLabel("Material title").fill(freshTopicTitle);
    await registration.getByLabel("Material file").setInputFiles({ name: "new-topic.md", mimeType: "text/markdown", buffer: Buffer.from("New topic material") });
    await registration.getByLabel("Audience").selectOption({ label: "Topic members" });
    await commit(consultant, registration, "Register material");
    await expect(owner.getByRole("checkbox", { name: `Attach material: ${freshTopicTitle}`, exact: true })).toBeVisible();
    await expect(owner.getByRole("checkbox", { name: `Attach material: ${freshTopicTitle}`, exact: true })).not.toBeChecked();
    let sessionId = "";
    for (const question of questions) {
      await owner.getByRole("textbox", { name: "Question", exact: true }).fill(question);
      const [response] = await Promise.all([
        owner.waitForResponse(response => response.url().includes("ask_topic_ai") && response.request().method() === "POST"),
        owner.getByRole("button", { name: "Ask privately", exact: true }).click(),
      ]);
      expect(response.ok()).toBe(true);
      sessionId = (await response.json()).session_id;
      await expect(owner.getByRole("textbox", { name: "Question", exact: true })).toHaveValue("");
    }
    for (const body of [chosenInsight, omittedInsight]) {
      await owner.getByRole("textbox", { name: "Insight", exact: true }).fill(body);
      let releaseSave!: () => void;
      const saveGate = new Promise<void>(resolve => { releaseSave = resolve; });
      const saving = owner.waitForRequest(request => request.url().includes("save_private_insight"));
      await owner.route("**/*save_private_insight*", async route => { await saveGate; await route.continue(); });
      try {
        await owner.getByRole("button", { name: "Save insight", exact: true }).click();
        await saving;
        await expect(owner.getByRole("textbox", { name: "Insight", exact: true })).toBeDisabled();
        await expect(owner.getByRole("textbox", { name: "Insight", exact: true })).toHaveValue(body);
      } finally { releaseSave(); }
      await expect(owner.getByRole("textbox", { name: "Insight", exact: true })).toBeEnabled();
      await expect(owner.getByRole("textbox", { name: "Insight", exact: true })).toHaveValue("");
      await owner.unroute("**/*save_private_insight*");
    }
    const uncertainty = await form(owner, "Record claim");
    await uncertainty.getByLabel("Claim body").fill(`Omitted perspective ${unique} ${"x".repeat(inputBudget + 1)}`);
    await uncertainty.getByLabel("Contribution form").selectOption({ label: "Opinion" });
    await uncertainty.getByLabel("Verification state").selectOption({ label: "Uncertainty" });
    await commit(owner, uncertainty, "Record claim");
    await owner.getByRole("checkbox", { name: "Include Q&A 1", exact: true }).check();
    await owner.getByRole("checkbox", { name: `Attach material: ${memoTitle}`, exact: true }).check();
    await owner.getByRole("button", { name: "Generate summary", exact: true }).click();
    await expect(owner.getByRole("heading", { name: "AI summary 1", exact: true })).toBeVisible();
    await expect(owner.getByRole("article").filter({ has: owner.getByRole("heading", { name: "AI summary 1", exact: true }) }).locator('[data-component="partial-perspective"]')).toContainText("Some perspectives are missing.");
    await owner.getByRole("checkbox", { name: "Select insight 1 for sharing", exact: true }).check();
    await owner.getByRole("button", { name: "Review sharing", exact: true }).click();
    const preview = owner.locator('[data-component="sharing-preview"]');
    await expect(preview.getByRole("heading", { name: "Review before sharing", exact: true })).toBeVisible();
    await expect(preview).toContainText(chosenInsight);
    await expect(preview).toContainText("Not shared:");
    await expect(preview).toContainText("2 private Q&A turns");
    await expect(preview).toContainText("1 insight");
    await expect(preview).toContainText("1 summary");
    await expect(preview.getByRole("checkbox", { checked: true })).toHaveCount(0);
    await expect(preview).toContainText("This topic"); await expect(preview).toContainText("Read");
    await preview.getByRole("button", { name: "Cancel", exact: true }).click();
    await expect(owner.getByRole("checkbox", { name: "Select insight 1 for sharing", exact: true })).toBeChecked();
    await expect(owner.getByRole("button", { name: "Review sharing", exact: true })).toBeFocused();
    await owner.getByRole("button", { name: "Review sharing", exact: true }).click();
    await preview.press("Escape");
    await expect(preview).toHaveCount(0);
    await expect(owner.getByRole("checkbox", { name: "Select insight 1 for sharing", exact: true })).toBeChecked();
    await owner.getByRole("button", { name: "Review sharing", exact: true }).click();
    await chooseRecipients(owner, ["tracer_observer"]);
    // An earlier allowed preview must not authorize changed recipients or selections.
    await expect(preview.getByRole("button", { name: "Share", exact: true })).toBeEnabled();
    let releasePreview!: () => void;
    const previewGate = new Promise<void>(resolve => { releasePreview = resolve; });
    const delayedPreview = owner.waitForRequest(request => request.url().includes("preview_sharing"));
    let staleCommits = 0;
    const countStaleCommit = (request: { url(): string }) => { if (request.url().includes("share_selected_items")) staleCommits += 1; };
    owner.on("request", countStaleCommit);
    await owner.route("**/*preview_sharing*", async route => { await previewGate; await route.continue(); });
    try {
      await preview.getByRole("checkbox", { name: "tracer_consultant", exact: true }).check();
      await delayedPreview;
      const staleShare = preview.getByRole("button", { name: "Share", exact: true });
      await expect(staleShare).toBeDisabled();
      await staleShare.dispatchEvent("click");
      await owner.getByRole("checkbox", { name: "Select insight 2 for sharing", exact: true }).check();
      await expect(staleShare).toBeDisabled();
      await staleShare.dispatchEvent("click");
      expect(staleCommits).toBe(0);
    } finally { releasePreview(); }
    await expect(preview).toContainText(omittedInsight);
    await expect(preview.getByRole("button", { name: "Share", exact: true })).toBeEnabled();
    await owner.unroute("**/*preview_sharing*");
    owner.off("request", countStaleCommit);
    await owner.getByRole("checkbox", { name: "Select insight 2 for sharing", exact: true }).uncheck();
    await chooseRecipients(owner, ["tracer_observer"]);
    await confirmShare(owner);
    await observer.getByRole("button", { name: "Reload workbench", exact: true }).click();
    const received = observer.getByRole("region", { name: "Shared with you", exact: true });
    await expect(received).toContainText(chosenInsight);
    await expect(received.getByRole("article")).toHaveCount(1);
    const privateValues = [omittedInsight, ...questions, sessionId, memoTitle, memoBody, material.target_id, freshPrivateTitle, freshPrivateBody];
    await noLeaks(observer, privateValues);

    await owner.getByRole("checkbox", { name: "Select insight 1 for sharing", exact: true }).uncheck();
    await owner.getByRole("checkbox", { name: "Select summary 1 for sharing", exact: true }).check();
    await owner.getByRole("button", { name: "Review sharing", exact: true }).click();
    await chooseRecipients(owner, ["tracer_observer", "tracer_consultant"]);
    await expect(preview).toContainText("Sharing blocked");
    await expect(preview).toContainText(memoTitle);
    const share = preview.getByRole("button", { name: "Share", exact: true });
    await expect(share).toHaveAttribute("aria-disabled", "true");
    await expect(share).toHaveAttribute("aria-describedby", "sharing-reason");
    let attemptedCommits = 0;
    const listener = (request: { url(): string }) => { if (request.url().includes("share_selected_items")) attemptedCommits += 1; };
    owner.on("request", listener);
    // Exercise the handler guard despite Playwright treating aria-disabled as
    // non-actionable; the request-count assertion still requires zero commits.
    await share.click({ force: true });
    await preview.getByRole("button", { name: "Remove tracer_observer from recipients", exact: true }).click();
    await expect(preview).not.toContainText("Sharing blocked");
    // The remaining recipient owns the restricted input, so the derivative becomes shareable.
    await expect(preview.getByRole("checkbox", { checked: true })).toHaveCount(1);
    await expect(preview.getByRole("checkbox", { name: "tracer_consultant", exact: true })).toBeChecked();
    await expect(preview).toContainText("All recipients can access every input of the selected content.");
    await expect(share).toHaveAttribute("aria-disabled", "false");
    owner.off("request", listener);
    expect(attemptedCommits).toBe(0);
    await preview.getByRole("button", { name: "Back to edit", exact: true }).click();
    await observer.reload(); await ready(observer); await noLeaks(observer, privateValues);

    await stopShare(owner, chosenInsight, "tracer_observer");
    await observer.getByRole("button", { name: "Reload workbench", exact: true }).click();
    await expect(received).toContainText("Nothing has been shared with you in this topic.");
    await noLeaks(observer, [chosenInsight, ...privateValues]);

    // The memo's owner grants the observer a separate share, leaving the owner share active.
    await consultant.reload(); await ready(consultant);
    await consultant.locator(`#share-material-${material.target_id}`).click();
    await chooseRecipients(consultant, ["tracer_observer"]); await confirmShare(consultant);
    await owner.reload(); await ready(owner);
    await owner.getByRole("checkbox", { name: "Select summary 1 for sharing", exact: true }).check();
    await owner.getByRole("button", { name: "Review sharing", exact: true }).click();
    await chooseRecipients(owner, ["tracer_observer"]);
    await expect(preview).toContainText("All recipients can access every input");
    await confirmShare(owner);
    await observer.getByRole("button", { name: "Reload workbench", exact: true }).click();
    await expect(received.getByRole("heading", { name: "AI summary shared by tracer_owner", exact: true })).toBeVisible();
    await expect(received.locator('[data-component="partial-perspective"]')).toContainText("Some perspectives are missing.");
    await expect(received.locator('[data-component="shared-material-metadata"]')).toContainText(memoLocation);
    await expect(received.locator('[data-component="shared-material-metadata"]')).toContainText(memoRevision);
    await expect(received.locator('[data-component="shared-material-metadata"]')).toContainText("2026-10-01");

    // Membership notifications invalidate both outgoing recipients and incoming shares.
    const consultantShares = consultant.getByRole("region", { name: "Your shares", exact: true });
    const observerGrant = consultantShares.getByRole("article").filter({ hasText: memoBody }).filter({ hasText: "tracer_observer" });
    await expect(observerGrant).toHaveCount(1);
    membership("remove", "tracer_observer");
    await expect(observerGrant).toHaveCount(0);
    membership("admit", "tracer_observer");
    await expect(observerGrant).toHaveCount(1);
    await expect(received.locator('[data-component="shared-material-metadata"]')).toContainText(memoLocation);
    membership("remove", "tracer_consultant");
    const ownerReceived = owner.getByRole("region", { name: "Shared with you", exact: true });
    await expect(ownerReceived.locator('[data-component="shared-material-metadata"]')).toHaveCount(0);
    membership("admit", "tracer_consultant");
    await expect(ownerReceived.locator('[data-component="shared-material-metadata"]')).toContainText(memoLocation);
    await expect(received.locator('[data-component="shared-material-metadata"]')).toContainText(memoLocation);
    await stopShare(consultant, memoBody, "tracer_observer");
    await expect(consultant.locator(`#material-${material.target_id}`)).toContainText("Only me · shared with tracer_owner");
    await expect(consultant.locator(`#material-${material.target_id}`)).not.toContainText("tracer_observer");
    await observer.getByRole("button", { name: "Reload workbench", exact: true }).click();
    await expect(received.getByRole("heading", { name: "AI summary shared by tracer_owner", exact: true })).toHaveCount(0);
    await noLeaks(observer, [memoTitle, memoBody, material.target_id, ...questions, sessionId, omittedInsight]);
  } finally {
    await Promise.all(contexts.map(context => context.close()));
    rmSync(directory, { recursive: true, force: true });
  }
});

async function signIn(page: Page, handle: string, password: string) {
  await page.goto("/login"); await page.getByRole("textbox", { name: "Account handle" }).fill(handle);
  await page.getByLabel("Password", { exact: true }).fill(password);
  await page.getByRole("button", { name: "Sign in", exact: true }).click(); await page.waitForURL("**/");
  await expect(page.locator('main[data-hydrated="true"]')).toBeVisible();
}
async function ready(page: Page) { await expect(page.locator('[data-component="topic-workbench"][data-hydrated="true"]')).toBeVisible(); }
async function form(page: Page, name: string): Promise<Locator> {
  const disclosure = page.locator("details").filter({ has: page.locator(":scope > summary", { hasText: new RegExp(`^${name}$`) }) });
  if (!(await disclosure.evaluate(element => (element as HTMLDetailsElement).open))) await disclosure.locator(":scope > summary").click();
  return disclosure.getByRole("form", { name, exact: true });
}
async function commit(page: Page, target: Locator, name: string): Promise<{ target_id: string }> {
  const refresh = page.waitForResponse(response => response.ok() && response.url().includes("read_topic_workbench"));
  const [response] = await Promise.all([page.waitForResponse(response => response.request().method() === "POST" && response.url().includes("submit_workbench")), target.getByRole("button", { name, exact: true }).click()]);
  expect(response.ok()).toBe(true); const value = await response.json();
  await expect(target.getByRole("status")).toHaveText("Committed."); await (await refresh).finished(); await ready(page); return value;
}
async function chooseRecipients(page: Page, handles: string[]) {
  const preview = page.locator('[data-component="sharing-preview"]');
  await expect(preview.locator('[data-component="permission-panel"]')).toBeVisible();
  for (const handle of ["tracer_owner", "tracer_observer", "tracer_consultant"]) {
    const checkbox = preview.getByRole("checkbox", { name: handle, exact: true });
    if (await checkbox.count()) await checkbox.setChecked(handles.includes(handle));
  }
  await expect(preview.getByRole("checkbox", { checked: true })).toHaveCount(handles.length);
}
async function confirmShare(page: Page) {
  const preview = page.locator('[data-component="sharing-preview"]');
  await expect(preview.getByRole("button", { name: "Share", exact: true })).toHaveAttribute("aria-disabled", "false");
  await preview.getByRole("button", { name: "Share", exact: true }).click();
  await expect(page.getByRole("status").filter({ hasText: /^Shared\.$/ })).toBeVisible();
  await expect(preview).toHaveCount(0);
}
async function stopShare(page: Page, body: string, recipient: string) {
  const own = page.getByRole("region", { name: "Your shares", exact: true });
  const record = own.getByRole("article").filter({ hasText: body }).filter({ hasText: recipient });
  await record.getByRole("button", { name: "Stop sharing", exact: true }).click();
  await expect(own).toContainText("Content already read is not recalled.");
  await own.getByRole("button", { name: "Confirm stop sharing", exact: true }).click();
  await expect(page.getByRole("status").filter({ hasText: /^Sharing stopped\.$/ })).toBeVisible();
  await expect(record).toHaveCount(0);
}
async function noLeaks(page: Page, values: string[]) {
  for (const surface of [await page.content(), await page.locator("body").ariaSnapshot(), await page.title()]) {
    for (const value of values) expect(surface).not.toContain(value);
  }
}
