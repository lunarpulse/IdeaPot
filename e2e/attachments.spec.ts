import { execFileSync } from "node:child_process";
import { createHash, randomUUID } from "node:crypto";
import { mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { expect, test } from "@playwright/test";
import type { Locator, Page, Request } from "@playwright/test";

const ownerPassword = process.env.TRACER_OWNER_PASSWORD;
const memberPassword = process.env.TRACER_OBSERVER_PASSWORD;
const cli = process.env.IDEAPOT_CLI;
if (!ownerPassword || !memberPassword || !cli) throw new Error("Set IDEAPOT_CLI and both TRACER account passwords");

// The versioned input budget the server enforces (`config/input-budget.json`,
// mounted at `/config` beside `/e2e` in compose; the repo root natively).
const PDF_MAX_BYTES: number = JSON.parse(readFileSync(join(__dirname, "..", "config", "input-budget.json"), "utf8")).pdf.max_bytes;
if (!Number.isSafeInteger(PDF_MAX_BYTES) || PDF_MAX_BYTES <= 0) throw new Error("config/input-budget.json pdf.max_bytes must be a positive integer");

function pdf(text: string, size?: number): Buffer {
  const head = Buffer.from(`%PDF-1.4\n% ${text}\n`);
  if (size === undefined) return Buffer.concat([head, Buffer.from("%%EOF\n")]);
  return Buffer.concat([head, Buffer.alloc(size - head.length, 0x20)]);
}

test("S-05 PDF originals: provenance, download, limits, access and AI-context exclusion", async ({ browser, request }) => {
  test.setTimeout(180_000);
  const directory = mkdtempSync(join(tmpdir(), "ideapot-attachments-"));
  const unique = randomUUID();
  const key = `attachments-${unique}`;
  const pdfTitle = `Signed brief ${unique}`;
  const privateTitle = `Private scan ${unique}`;
  const markdownTitle = `Meeting notes ${unique}`;
  const original = pdf(`brief ${unique}`);
  const digest = createHash("sha256").update(original).digest("hex");
  const ownerContext = await browser.newContext();
  const memberContext = await browser.newContext();
  try {
    const fixture = JSON.parse(readFileSync(join(__dirname, "fixtures", "tracer.json"), "utf8"));
    fixture.topics = [{ key, owner: "tracer_owner", title: `Attachments ${unique}`, purpose: "Keep original evidence", members: ["tracer_observer"], related: [] }];
    fixture.data_processing.approved_topics = [key];
    const fixturePath = join(directory, "fixture.json");
    writeFileSync(fixturePath, JSON.stringify(fixture));
    const seeded = JSON.parse(execFileSync(cli, ["seed", "--fixture", fixturePath, "--json"], { encoding: "utf8", env: process.env, stdio: ["ignore", "pipe", "pipe"] }));
    const topic = seeded.topics.find((entry: { key: string }) => entry.key === key)?.topic_id;
    if (!topic) throw new Error("Seed CLI omitted attachments topic");
    const owner = await ownerContext.newPage();
    const member = await memberContext.newPage();
    await signIn(owner, "tracer_owner", ownerPassword);
    await signIn(member, "tracer_observer", memberPassword);
    for (const page of [owner, member]) { await page.goto(`/topic/${topic}`); await ready(page); }
    const materials = member.getByRole("region", { name: "Materials", exact: true });

    const registration = await form(member, "Register material");
    await registration.getByLabel("Material title").fill(pdfTitle);
    await registration.getByLabel("Audience").selectOption({ label: "Topic members" });
    const file = registration.getByLabel("Material file", { exact: true });
    await expect(file).toHaveAttribute("accept", ".md,.pdf");

    // Client checks: unsupported extension and a .pdf name without the %PDF- signature.
    for (const [name, mimeType, buffer, reason] of [
      ["notes.txt", "text/plain", Buffer.from("Plain text"), "Only .md or .pdf files are supported."],
      ["fake.pdf", "application/pdf", Buffer.from("not a pdf"), "The file is not a PDF."],
    ] as const) {
      await file.setInputFiles({ name, mimeType, buffer });
      await expect(registration.getByRole("alert")).toHaveText(reason);
      await expect(file).toHaveAttribute("aria-invalid", "true");
      await expect(file).toHaveAccessibleDescription(reason);
      await expect(materials.getByRole("article")).toHaveCount(0);
    }

    // The upload route enforces the versioned input budget; nothing is committed.
    let commits = 0;
    const countCommit = (sent: Request) => {
      if (sent.method() === "POST" && sent.url().includes("submit_workbench")) commits++;
    };
    member.on("request", countCommit);
    await file.setInputFiles({ name: "oversize.pdf", mimeType: "application/pdf", buffer: pdf("oversize", PDF_MAX_BYTES + 1) });
    await expect(file).not.toHaveAttribute("aria-invalid");
    const [rejected] = await Promise.all([
      member.waitForResponse(response => response.request().method() === "POST" && response.url().includes(`/api/topics/${topic}/attachments`)),
      registration.getByRole("button", { name: "Register material", exact: true }).click(),
    ]);
    expect(rejected.status()).toBe(413);
    await expect(registration.getByRole("alert")).toHaveText("Not committed: The PDF exceeds the input size limit. Your inputs are retained.");
    await expect(file).toHaveAttribute("aria-invalid", "true");
    await expect(file).toHaveAccessibleDescription("The PDF exceeds the input size limit");
    await expect(registration.getByLabel("Material title")).toHaveValue(pdfTitle);
    member.off("request", countCommit);
    expect(commits).toBe(0);
    await expect(materials.getByRole("article")).toHaveCount(0);

    // A valid PDF uploads before commit and shows S-05 provenance.
    await file.setInputFiles({ name: "brief.pdf", mimeType: "application/pdf", buffer: original });
    await expect(registration.getByText(`PDF original: brief.pdf · ${original.length} bytes`, { exact: false })).toBeVisible();
    await expect(file).not.toHaveAttribute("aria-invalid");
    const upload = member.waitForResponse(response => response.request().method() === "POST" && response.url().includes(`/api/topics/${topic}/attachments`));
    const registered = await commit(member, registration, "Register material");
    expect((await upload).status()).toBe(200);
    const record = member.locator(`#material-${registered.target_id}`);
    await expect(record.getByRole("heading", { name: pdfTitle, exact: true })).toBeVisible();
    await expect(record).toContainText("tracer_observer · Version 1");
    await expect(record.getByText("Channel: PDF", { exact: true })).toBeVisible();
    await expect(record.getByText(`Digest: ${digest.slice(0, 12)}…`, { exact: true })).toHaveAttribute("title", digest);
    await expect(record.getByText(`Size: ${original.length} bytes`, { exact: true })).toBeVisible();
    await expect(record.getByText("Extraction unconfirmed", { exact: true })).toBeVisible();
    await expect(record.getByRole("form", { name: "Register new version", exact: true })).toHaveCount(0);
    const [download] = await Promise.all([
      member.waitForEvent("download"),
      record.getByRole("link", { name: "Open original", exact: true }).click(),
    ]);
    const downloaded = await download.path();
    expect(downloaded).toBeTruthy();
    expect(readFileSync(downloaded!).equals(original)).toBe(true);

    // A Markdown control material and a private PDF only its registrant can open.
    await registration.getByLabel("Material title").fill(markdownTitle);
    await file.setInputFiles({ name: "notes.md", mimeType: "text/markdown", buffer: Buffer.from(`# Notes ${unique}`) });
    await expect(registration.getByText(`# Notes ${unique}`, { exact: true })).toBeVisible();
    await registration.getByLabel("Audience").selectOption({ label: "Topic members" });
    const markdown = await commit(member, registration, "Register material");
    await expect(member.locator(`#material-${markdown.target_id}`).getByText("Channel: Markdown", { exact: true })).toBeVisible();
    await expect(member.locator(`#material-${markdown.target_id}`).getByRole("link", { name: "Open original", exact: true })).toHaveCount(0);
    await registration.getByLabel("Material title").fill(privateTitle);
    await file.setInputFiles({ name: "scan.pdf", mimeType: "application/pdf", buffer: pdf(`private ${unique}`) });
    await registration.getByLabel("Audience").selectOption({ label: "Only me" });
    const privatePdf = await commit(member, registration, "Register material");
    const privateUrl = `/api/topics/${topic}/materials/${privatePdf.target_id}/original`;
    expect((await member.request.get(privateUrl)).status()).toBe(200);

    // Unconfirmed extraction is never offered as claim evidence.
    const claim = await form(member, "Record claim");
    await expect(claim.getByLabel(`${markdownTitle} v1`, { exact: true })).toBeVisible();
    await expect(claim.getByLabel(`${pdfTitle} v1`, { exact: true })).toHaveCount(0);

    // Someone who cannot see the material gets the same 404 as for a missing one.
    await owner.getByRole("button", { name: "Reload workbench", exact: true }).click();
    await ready(owner);
    await expect(owner.locator(`#material-${registered.target_id}`)).toBeVisible();
    await expect(owner.locator(`#material-${privatePdf.target_id}`)).toHaveCount(0);
    const denied = await owner.request.get(privateUrl);
    expect(denied.status()).toBe(404);
    expect((await denied.body()).includes(Buffer.from(`private ${unique}`))).toBe(false);
    expect((await owner.request.get(`/api/topics/${topic}/materials/${randomUUID()}/original`)).status()).toBe(404);
    // Unauthenticated requests stop at the auth layer and never receive bytes.
    expect([401, 404]).toContain((await request.get(`/api/topics/${topic}/materials/${registered.target_id}/original`)).status());
    const visible = await owner.request.get(`/api/topics/${topic}/materials/${registered.target_id}/original`);
    expect(visible.status()).toBe(200);
    expect((await visible.body()).equals(original)).toBe(true);

    // The shared-summary composer lists the Markdown material but not the unconfirmed PDF.
    await owner.getByRole("button", { name: "Open private session", exact: true }).click();
    await expect(owner.getByRole("textbox", { name: "Question", exact: true })).toBeEnabled();
    await expect(owner.getByRole("checkbox", { name: `Attach material: ${markdownTitle}`, exact: true })).toBeVisible();
    await expect(owner.getByRole("checkbox", { name: `Attach material: ${pdfTitle}`, exact: true })).toHaveCount(0);
  } finally {
    await ownerContext.close(); await memberContext.close();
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
  await expect(page.locator('[data-component="topic-workbench"][data-hydrated="true"]')).toBeVisible();
}
async function form(page: Page, name: string): Promise<Locator> {
  // A form inside a closed <details> is hidden from role queries; locate its disclosure by summary.
  const disclosure = page.locator("details").filter({ has: page.locator(":scope > summary", { hasText: new RegExp(`^${name}$`) }) });
  if (!(await disclosure.evaluate(element => (element as HTMLDetailsElement).open))) await disclosure.locator(":scope > summary").click();
  return disclosure.getByRole("form", { name, exact: true });
}
async function commit(page: Page, target: Locator, name: string): Promise<{ target_id: string }> {
  // Register both listeners before submitting: the authorized read starts as soon as commit completes.
  const refresh = page.waitForResponse(response => response.ok() && response.url().includes("read_topic_workbench"));
  const [response] = await Promise.all([
    page.waitForResponse(response => response.request().method() === "POST" && response.url().includes("submit_workbench")),
    target.getByRole("button", { name, exact: true }).click(),
  ]);
  expect(response.ok()).toBe(true);
  const result = await response.json();
  await expect(target.getByRole("status")).toHaveText("Committed.");
  await (await refresh).finished();
  await ready(page);
  return result;
}
