import { execFileSync } from "node:child_process";
import { mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { randomUUID } from "node:crypto";
import { expect as baseExpect, test } from "@playwright/test";
import type { Locator, Page, Request } from "@playwright/test";
import { disclosureSummary, expectAlsoShare, form, openEvidence, openSession, privatePanel, ready, recordAnchor, recordTail, registerMaterial, settledTopicText, shareHistoricalBlocked as historicalBlocked, shareItem, sharingPreview, signIn, versionReason, workbench } from "./support";

const cli = process.env.IDEAPOT_CLI;
const handles = ["tracer_owner", "tracer_observer"];
const passwords = [process.env.TRACER_OWNER_PASSWORD, process.env.TRACER_OBSERVER_PASSWORD];
if (!cli || passwords.some(value => !value)) throw new Error("Set IDEAPOT_CLI and both tracer passwords");
const expect = baseExpect.configure({ timeout: 15_000 });
const reason = "Evidence changed — regenerate before use";
const summary = (page: Page, index: number) => privatePanel(page).getByRole("listitem").filter({ has: page.getByRole("heading", { name: `AI summary ${index}`, exact: true }) });
const answer = (page: Page, question: string) => privatePanel(page).getByRole("article").filter({ has: page.getByText(question, { exact: true }) });
/** The panel's summary form, opened (its boxes are only reachable while it is open). */
const summaryForm = (page: Page) => form(page, "Generate summary");

for (const change of ["revision", "withdrawal", "access loss"] as const) {
  test(`public cited-material ${change} makes AI derivatives historical, not reusable`, async ({ browser }) => {
    test.setTimeout(180_000);
    const directory = mkdtempSync(join(tmpdir(), "ideapot-ai-stale-"));
    const context = await browser.newContext();
    try {
      const { topic, other } = seed(directory);
      const material = register(directory, topic, "Public evidence", "Topic members");
      const claim = cite(directory, topic, material);
      const page = await context.newPage();
      await signIn(page, handles[0], passwords[0]!, { waitHydrated: false });
      await open(page, other);
      await ask(page, "Unrelated topic question");
      await (await summaryForm(page)).getByRole("checkbox", { name: "Include Q&A 1", exact: true }).check();
      await compose(page, 1);
      await open(page, other);
      const otherBefore = await stableText(page);
      await open(page, topic);
      const firstRequest = await ask(page, "Review the cited evidence");
      const composing = await summaryForm(page);
      await composing.getByRole("checkbox", { name: "Include Q&A 1", exact: true }).check();
      await composing.getByRole("checkbox", { name: "Attach material: Public evidence", exact: true }).check();
      const firstSummaryRequest = await compose(page, 1);
      await expect(answer(page, "Review the cited evidence")).not.toContainText(reason);
      await expect(summary(page, 1)).not.toContainText(reason);

      const record = page.locator(`#${recordAnchor("material", material)}`);
      let label: string;
      if (change === "revision") {
        await revise(record, "Public evidence");
        label = reason;
        await expect(page.locator(`#${recordAnchor("claim", claim)}`)).toContainText("Public evidence v1 (now v2)");
        await expect(page.locator(`#${recordAnchor("claim", claim)}`)).toContainText("Not current: cited evidence changed after this claim was recorded. Review needed.");
      } else {
        const name = change === "withdrawal" ? "Withdraw material" : "Report original location unavailable";
        const target = await form(record, name, change === "withdrawal" ? { title: "Public evidence" } : undefined);
        await target.getByLabel("Reason", { exact: true }).fill(`Public ${change} for evidence review`);
        await target.getByRole("button", { name, exact: true }).click();
        label = change === "withdrawal" ? "Source withdrawn" : "Original location unavailable";
        await expect(record).toContainText(change === "withdrawal" ? "Withdrawn by" : "Original location unavailable (reported by");
      }
      const old = answer(page, "Review the cited evidence");
      await expect(old).toContainText(label);
      await expect(summary(page, 1)).toContainText(label);
      const historical = await summaryForm(page);
      // A withdrawn or unavailable source is no longer offered to attach.
      if (change !== "revision") await expect(historical.getByRole("checkbox", { name: "Attach material: Public evidence", exact: true })).toHaveCount(0);
      await expect(page.getByRole("checkbox", { name: "Include Q&A 1", exact: true })).toBeDisabled();
      await expect(page.getByRole("checkbox", { name: "Include Q&A 1", exact: true })).not.toBeChecked();
      // Nothing current to summarize: generating sends nothing and says why on the Q&A group.
      let summaryPosts = 0;
      const countSummaryPosts = (request: Request) => { if (request.method() === "POST" && request.url().includes("generate_sharing_summary")) summaryPosts += 1; };
      page.on("request", countSummaryPosts);
      await historical.getByRole("button", { name: "Generate summary", exact: true }).click();
      await expect(historical.getByRole("alert").filter({ hasText: /^Not submitted: 1 field needs attention\.$/ })).toBeVisible();
      await expect(historical.getByRole("group", { name: "Q&A to summarize", exact: true })).toContainText("Choose at least one Q&A to summarize");
      page.off("request", countSummaryPosts);
      expect(summaryPosts).toBe(0);
      // A historical Q&A or summary cannot be shared: its own share is held and says why.
      for (const name of ["Share Q&A 1", "Share summary 1"]) {
        await expect(shareItem(privatePanel(page), name)).toHaveAttribute("aria-disabled", "true");
        await expect(shareItem(privatePanel(page), name)).toHaveAccessibleDescription(historicalBlocked);
      }
      await disclosureSummary(old, "Historical — evidence changed").click();
      await expect(old.getByRole("heading", { name: "Private AI response", exact: true })).toBeVisible();

      const freshRequest = await ask(page, "Regenerate using the current evidence state");
      expect(commandId(freshRequest)).not.toBe(commandId(firstRequest));
      const fresh = answer(page, "Regenerate using the current evidence state");
      for (const staleReason of [reason, "Source withdrawn", "Original location unavailable", "Depends on a stale answer"]) await expect(fresh).not.toContainText(staleReason);
      const marker = change === "revision" ? "cited evidence revised; review needed" : "cited evidence withdrawn or unavailable; review needed";
      await expect(fresh).toContainText(marker);
      await expect(old).toContainText(label);
      const current = await summaryForm(page);
      await current.getByRole("checkbox", { name: "Include Q&A 2", exact: true }).check();
      if (change === "revision") await current.getByRole("checkbox", { name: "Attach material: Public evidence", exact: true }).check();
      const freshSummaryRequest = await compose(page, 2);
      expect(commandId(freshSummaryRequest)).not.toBe(commandId(firstSummaryRequest));
      // From the current Q&A's preview, the historical items cannot be added and the current summary can.
      await expect(shareItem(privatePanel(page), "Share summary 2")).not.toHaveAttribute("aria-disabled");
      await expectAlsoShare(page, "Share Q&A 2", { "Select Q&A 1 for sharing": false, "Select summary 1 for sharing": false, "Select summary 2 for sharing": true });
      await expect(summary(page, 2)).not.toContainText(label);
      await expect(summary(page, 2)).toContainText(marker);
      if (change === "revision") {
        await expect(page.locator(`#${recordAnchor("claim", claim)}`)).toContainText("Public evidence v1 (now v2)");
        await expect(page.locator(`#${recordAnchor("claim", claim)}`)).toContainText("Not current: cited evidence changed after this claim was recorded. Review needed.");
      }
      await open(page, other);
      expect(await stableText(page)).toBe(otherBefore);
      await expect((await summaryForm(page)).getByRole("checkbox", { name: "Include Q&A 1", exact: true })).toBeEnabled();
      await expect(shareItem(privatePanel(page), "Share summary 1")).not.toHaveAttribute("aria-disabled");
      await expectAlsoShare(page, "Share Q&A 1", { "Select summary 1 for sharing": true });
    } finally {
      await context.close();
      rmSync(directory, { recursive: true, force: true });
    }
  });
}

test("Only-me revision changes registrant derivatives but not recipient shared-summary bytes or presentation", async ({ browser }) => {
  test.setTimeout(180_000);
  const directory = mkdtempSync(join(tmpdir(), "ideapot-ai-stale-private-"));
  const contexts = await Promise.all(handles.map(() => browser.newContext()));
  try {
    const { topic } = seed(directory);
    const material = register(directory, topic, "Private evidence", "Only me");
    const claim = cite(directory, topic, material);
    const [owner, member] = await Promise.all(contexts.map(context => context.newPage()));
    await signIn(owner, handles[0], passwords[0]!, { waitHydrated: false }); await signIn(member, handles[1], passwords[1]!, { waitHydrated: false });
    await open(owner, topic);
    await ask(owner, "Review the privately cited claim");
    await (await summaryForm(owner)).getByRole("checkbox", { name: "Include Q&A 1", exact: true }).check();
    // Claim-mediated input: do not attach or directly share the Only-me source.
    await compose(owner, 1);
    await shareItem(privatePanel(owner), "Share summary 1").click();
    const preview = sharingPreview(privatePanel(owner));
    await preview.getByRole("checkbox", { name: handles[1], exact: true }).check();
    await expect(preview.getByRole("button", { name: "Share", exact: true })).not.toHaveAttribute("aria-disabled");
    await preview.getByRole("button", { name: "Share", exact: true }).click();
    await expect(preview).toHaveCount(0);
    const loaded = member.waitForResponse(response => response.ok() && response.url().includes("read_received_shares_reflected"));
    await open(member, topic);
    const request = (await loaded).request();
    const received = member.getByRole("region", { name: "Shared with you", exact: true });
    await expect(received.getByRole("heading", { name: "AI summary shared by tracer_owner", exact: true })).toBeVisible();
    const beforeText = await received.innerText();
    const beforeDom = await received.innerHTML();
    const beforeAria = await received.ariaSnapshot();
    const beforeBytes = await dto(member, request);
    await revise(owner.locator(`#${recordAnchor("material", material)}`), "Private evidence");
    await expect(owner.locator(`#${recordAnchor("claim", claim)}`)).toContainText("your Only-me material");
    await expect(answer(owner, "Review the privately cited claim")).toContainText(reason);
    await expect(summary(owner, 1)).toContainText(reason);
    await expect(shareItem(privatePanel(owner), "Share summary 1")).toHaveAttribute("aria-disabled", "true");
    await expect(shareItem(privatePanel(owner), "Share summary 1")).toHaveAccessibleDescription(historicalBlocked);
    expect(await dto(member, request)).toBe(beforeBytes);
    await member.reload(); await ready(member);
    await expect(received.getByRole("heading", { name: "AI summary shared by tracer_owner", exact: true })).toBeVisible();
    expect(await received.innerText()).toBe(beforeText);
    expect(await received.innerHTML()).toBe(beforeDom);
    expect(await received.ariaSnapshot()).toBe(beforeAria);
    expect(await dto(member, request)).toBe(beforeBytes);
    for (const surface of [await member.content(), await member.locator("body").ariaSnapshot()]) {
      for (const secret of [material, recordTail(material), "Private evidence", "Private revision reason", reason, "your Only-me material"]) expect(surface).not.toContain(secret);
    }
  } finally {
    await Promise.all(contexts.map(context => context.close()));
    rmSync(directory, { recursive: true, force: true });
  }
});

function seed(directory: string): { topic: string; other: string } {
  const unique = randomUUID();
  const fixture = JSON.parse(readFileSync(join(__dirname, "fixtures", "tracer.json"), "utf8"));
  fixture.topics = ["a", "b"].map(key => ({ key: `${key}-${unique}`, owner: handles[0], title: `AI stale ${key} ${unique}`, purpose: "Review changed evidence", members: [handles[1]], related: [] }));
  fixture.data_processing.approved_topics = fixture.topics.map((topic: { key: string }) => topic.key);
  const path = join(directory, "fixture.json");
  writeFileSync(path, JSON.stringify(fixture));
  const seeded = JSON.parse(execFileSync(cli!, ["seed", "--fixture", path, "--json"], { encoding: "utf8", env: process.env }));
  const id = (key: string) => seeded.topics.find((entry: { key: string }) => entry.key === `${key}-${unique}`).topic_id;
  return { topic: id("a"), other: id("b") };
}
function register(directory: string, topic: string, title: string, audience: string) {
  return registerMaterial(directory, topic, handles[0], { filename: "memo.md", title, body: "# Original evidence", audience, original_location: "https://example.test/evidence" }).target_id;
}
function cite(directory: string, topic: string, material_id: string) {
  return workbench(directory, topic, handles[0], { RecordClaim: { body: "A short uncertain claim supported by the cited source", form: "Claim", state: "Uncertainty", evidence: [{ material_id, version: 1 }], condition: null, scope: null, review_result: null } }).target_id;
}
async function open(page: Page, topic: string) {
  await openEvidence(page, topic);
  await openSession(page);
}
async function ask(page: Page, question: string): Promise<Request> {
  await page.getByRole("textbox", { name: "Question", exact: true }).fill(question);
  const response = page.waitForResponse(response => response.url().includes("ask_topic_ai") && response.request().method() === "POST");
  await page.getByRole("button", { name: "Ask privately", exact: true }).click();
  const result = await response;
  expect(result.ok()).toBe(true);
  await expect(page.getByRole("textbox", { name: "Question", exact: true })).toHaveValue("");
  await expect(answer(page, question)).toBeVisible();
  return result.request();
}
function commandId(request: Request): string {
  // ask_topic_ai takes a request DTO; summary still takes positional arguments.
  expect(request.url()).toMatch(/ask_topic_ai|generate_sharing_summary/);
  const payload = request.postDataJSON();
  const id = request.url().includes("ask_topic_ai")
    ? payload.request.command_id
    : payload.command_id;
  expect(id).toMatch(/^[0-9a-f-]{36}$/);
  return id;
}
async function compose(page: Page, index: number) {
  const response = page.waitForResponse(response => response.url().includes("generate_sharing_summary") && response.request().method() === "POST");
  await (await summaryForm(page)).getByRole("button", { name: "Generate summary", exact: true }).click();
  const result = await response;
  expect(result.ok()).toBe(true);
  await expect(summary(page, index)).toBeVisible();
  await expect(page.getByRole("status").filter({ hasText: /^Summary generated\.$/ })).toBeVisible();
  return result.request();
}
async function revise(record: Locator, title: string) {
  const target = await form(record, "Register new version", { title });
  await target.getByLabel("Markdown file", { exact: true }).setInputFiles({ name: "memo.md", mimeType: "text/markdown", buffer: Buffer.from("# Revised evidence") });
  await versionReason(target, { title }).fill("Private revision reason");
  await target.getByRole("button", { name: "Register new version", exact: true }).click();
  await expect(record).toContainText("Version 2");
}
async function stableText(page: Page) {
  // The independent panels read asynchronously after navigation; compare only the settled evidence and claims area.
  await expect(page.locator("main")).not.toContainText("Reading shared content…");
  // The open private panel's own shares read too.
  await expect(page.locator("main")).not.toContainText("Reading your shares…");
  return settledTopicText(page);
}
async function dto(page: Page, request: Request) {
  const value = await page.evaluate(async input => {
    const response = await fetch(input.url, { method: input.method, headers: { "Content-Type": input.contentType }, body: input.body });
    if (!response.ok) throw new Error("Received shares read failed");
    return response.json();
  }, { url: request.url(), method: request.method(), contentType: request.headers()["content-type"] ?? "application/json", body: request.postData() });
  expect(value.status).toBe("ready");
  return JSON.stringify(value.value, (key, item) => key === "read_at_micros" ? undefined : item);
}
