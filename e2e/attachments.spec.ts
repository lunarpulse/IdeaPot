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
const budget = JSON.parse(readFileSync(join(__dirname, "..", "config", "input-budget.json"), "utf8"));
if (budget.version !== 2) throw new Error("config/input-budget.json must be version 2");
const PDF_MAX_BYTES: number = budget.pdf.max_bytes;
const DOCX_MAX_BYTES: number = budget.docx.max_bytes;
for (const [name, value] of [["pdf.max_bytes", PDF_MAX_BYTES], ["docx.max_bytes", DOCX_MAX_BYTES]] as const) {
  if (!Number.isSafeInteger(value) || value <= 0) throw new Error(`config/input-budget.json ${name} must be a positive integer`);
}

// Checked-in text originals the real extractor reads (`e2e/fixtures/`).
const textPdf = readFileSync(join(__dirname, "fixtures", "extraction-text.pdf"));
const revisedPdf = readFileSync(join(__dirname, "fixtures", "extraction-revised.pdf"));
const textDocx = readFileSync(join(__dirname, "fixtures", "extraction-text.docx"));
const PDF_TYPE = "application/pdf";
const DOCX_TYPE = "application/vnd.openxmlformats-officedocument.wordprocessingml.document";

/** A header-only PDF: it passes the `%PDF-` check but has no pages, so extraction stays unconfirmed. */
function pdf(text: string, size?: number): Buffer {
  const head = Buffer.from(`%PDF-1.4\n% ${text}\n`);
  if (size === undefined) return Buffer.concat([head, Buffer.from("%%EOF\n")]);
  return Buffer.concat([head, Buffer.alloc(size - head.length, 0x20)]);
}

/** A zip-signed body of `size` bytes: a DOCX by name and signature only. */
function docx(size: number): Buffer {
  const head = Buffer.from("PK\x03\x04", "latin1");
  return Buffer.concat([head, Buffer.alloc(size - head.length, 0x20)]);
}

test("S-05 PDF originals: provenance, download, limits, access and AI-context exclusion", async ({ browser, request }) => {
  test.setTimeout(180_000);
  const directory = mkdtempSync(join(tmpdir(), "ideapot-attachments-"));
  const unique = randomUUID();
  const pdfTitle = `Signed brief ${unique}`;
  const privateTitle = `Private scan ${unique}`;
  const markdownTitle = `Meeting notes ${unique}`;
  const original = pdf(`brief ${unique}`);
  const digest = createHash("sha256").update(original).digest("hex");
  const ownerContext = await browser.newContext();
  const memberContext = await browser.newContext();
  try {
    const topic = seedTopic(directory, `attachments-${unique}`, `Attachments ${unique}`);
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
    await expect(file).toHaveAttribute("accept", ".md,.pdf,.docx");

    // Client checks: unsupported extension and a .pdf/.docx name without the channel's signature.
    for (const [name, mimeType, buffer, reason] of [
      ["notes.txt", "text/plain", Buffer.from("Plain text"), "Only .md, .pdf or .docx files are supported."],
      ["fake.pdf", PDF_TYPE, Buffer.from("not a pdf"), "The file is not a PDF."],
      ["fake.docx", DOCX_TYPE, Buffer.from("not a docx"), "The file is not a DOCX."],
    ] as const) {
      await file.setInputFiles({ name, mimeType, buffer });
      await expect(registration.getByRole("alert")).toHaveText(reason);
      await expect(file).toHaveAttribute("aria-invalid", "true");
      await expect(file).toHaveAccessibleDescription(reason);
      await expect(materials.getByRole("article")).toHaveCount(0);
    }

    // The upload route enforces each channel's versioned input budget; nothing is committed.
    let commits = 0;
    const countCommit = (sent: Request) => {
      if (sent.method() === "POST" && sent.url().includes("submit_workbench")) commits++;
    };
    member.on("request", countCommit);
    for (const [name, mimeType, buffer, reason] of [
      ["oversize.pdf", PDF_TYPE, pdf("oversize", PDF_MAX_BYTES + 1), "The PDF exceeds the input size limit"],
      ["oversize.docx", DOCX_TYPE, docx(DOCX_MAX_BYTES + 1), "The DOCX exceeds the input size limit"],
    ] as const) {
      await file.setInputFiles({ name, mimeType, buffer });
      await expect(file).not.toHaveAttribute("aria-invalid");
      const [rejected] = await Promise.all([
        member.waitForResponse(response => response.request().method() === "POST" && response.url().includes(`/api/topics/${topic}/attachments`)),
        registration.getByRole("button", { name: "Register material", exact: true }).click(),
      ]);
      expect(rejected.status()).toBe(413);
      await expect(registration.getByRole("alert")).toHaveText(`Not committed: ${reason}. Your inputs are retained.`);
      await expect(file).toHaveAttribute("aria-invalid", "true");
      await expect(file).toHaveAccessibleDescription(reason);
      await expect(registration.getByLabel("Material title")).toHaveValue(pdfTitle);
    }
    member.off("request", countCommit);
    expect(commits).toBe(0);
    await expect(materials.getByRole("article")).toHaveCount(0);

    // A corrupt (header-only) PDF uploads before commit, registers, and stays unconfirmed.
    await file.setInputFiles({ name: "brief.pdf", mimeType: PDF_TYPE, buffer: original });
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
    const sideBySide = record.getByRole("group", { name: "Original and extraction", exact: true });
    await expect(sideBySide.getByText("Extraction unconfirmed", { exact: true })).toBeVisible();
    await expect(sideBySide.getByText("Extraction reason: The original could not be read", { exact: true })).toBeVisible();
    // A new version of a PDF material takes only another PDF.
    await expect(record.locator('input[type="file"]')).toHaveAttribute("accept", ".pdf");
    const [download] = await Promise.all([
      member.waitForEvent("download"),
      sideBySide.getByRole("link", { name: "Open original", exact: true }).click(),
    ]);
    const downloaded = await download.path();
    expect(downloaded).toBeTruthy();
    expect(readFileSync(downloaded!).equals(original)).toBe(true);
    // An unconfirmed extraction leaves the body empty.
    await record.getByRole("button", { name: "Open material", exact: true }).click();
    await expect(sideBySide.getByText("No extracted text.", { exact: true })).toBeVisible();
    await record.getByRole("button", { name: "Close material", exact: true }).click();

    // A Markdown control material and a private PDF only its registrant can open.
    await registration.getByLabel("Material title").fill(markdownTitle);
    await file.setInputFiles({ name: "notes.md", mimeType: "text/markdown", buffer: Buffer.from(`# Notes ${unique}`) });
    await expect(registration.getByText(`# Notes ${unique}`, { exact: true })).toBeVisible();
    await registration.getByLabel("Audience").selectOption({ label: "Topic members" });
    const markdown = await commit(member, registration, "Register material");
    const markdownRecord = member.locator(`#material-${markdown.target_id}`);
    await expect(markdownRecord.getByText("Channel: Markdown", { exact: true })).toBeVisible();
    await expect(markdownRecord.getByRole("link", { name: "Open original", exact: true })).toHaveCount(0);
    await expect(markdownRecord.getByRole("group", { name: "Original and extraction", exact: true })).toHaveCount(0);
    await expect(markdownRecord.locator('input[type="file"]')).toHaveAttribute("accept", ".md");
    await registration.getByLabel("Material title").fill(privateTitle);
    await file.setInputFiles({ name: "scan.pdf", mimeType: PDF_TYPE, buffer: pdf(`private ${unique}`) });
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
    expect((await owner.request.get(`${privateUrl}?version=1`)).status()).toBe(404);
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

test("S-05 extraction: text PDF and DOCX beside their originals, cited as evidence, re-extracted on revision", async ({ browser }) => {
  test.setTimeout(180_000);
  const directory = mkdtempSync(join(tmpdir(), "ideapot-extraction-"));
  const unique = randomUUID();
  const pdfTitle = `Extracted brief ${unique}`;
  const docxTitle = `Extracted memo ${unique}`;
  const claimBody = `The brief is extracted ${unique}`;
  const ownerContext = await browser.newContext();
  const memberContext = await browser.newContext();
  try {
    const topic = seedTopic(directory, `extraction-${unique}`, `Extraction ${unique}`);
    const owner = await ownerContext.newPage();
    const member = await memberContext.newPage();
    await signIn(owner, "tracer_owner", ownerPassword);
    await signIn(member, "tracer_observer", memberPassword);
    for (const page of [owner, member]) { await page.goto(`/topic/${topic}`); await ready(page); }

    const registration = await form(member, "Register material");
    const file = registration.getByLabel("Material file", { exact: true });
    const register = async (title: string, name: string, mimeType: string, buffer: Buffer, label: string) => {
      await registration.getByLabel("Material title").fill(title);
      await file.setInputFiles({ name, mimeType, buffer });
      await expect(registration.getByText(`${label} original: ${name} · ${buffer.length} bytes`, { exact: false })).toBeVisible();
      await registration.getByLabel("Audience").selectOption({ label: "Topic members" });
      return (await commit(member, registration, "Register material")).target_id;
    };
    const pdfMaterial = await register(pdfTitle, "extraction-text.pdf", PDF_TYPE, textPdf, "PDF");
    const docxMaterial = await register(docxTitle, "extraction-text.docx", DOCX_TYPE, textDocx, "DOCX");

    // S-05: each original opens first, its position-marked extraction beside it.
    for (const [material, channel, bytes, blocks] of [
      [pdfMaterial, "PDF", textPdf, ["[page 1]\nIdeaPot extraction page one", "[page 2]\nIdeaPot extraction page two"]],
      [docxMaterial, "DOCX", textDocx, ["[paragraph 1]\nIdeaPot extraction paragraph one", "[paragraph 2]\nIdeaPot extraction paragraph two"]],
    ] as const) {
      const record = member.locator(`#material-${material}`);
      await expect(record.getByText(`Channel: ${channel}`, { exact: true })).toBeVisible();
      const sideBySide = record.getByRole("group", { name: "Original and extraction", exact: true });
      await expect(sideBySide.getByText("Extracted", { exact: true })).toBeVisible();
      await expect(sideBySide.getByText(/^Extraction reason:/)).toHaveCount(0);
      await expect(sideBySide.getByText("Open material to read the extracted text.", { exact: true })).toBeVisible();
      await record.getByRole("button", { name: "Open material", exact: true }).click();
      const extracted = sideBySide.locator("pre");
      await expect(extracted).toHaveText(blocks.join("\n\n"));
      const link = sideBySide.getByRole("link", { name: "Open original", exact: true });
      await expect(link).toBeVisible();
      expect(await link.evaluate((anchor, pre) => Boolean(anchor.compareDocumentPosition(pre!) & Node.DOCUMENT_POSITION_FOLLOWING), await extracted.elementHandle())).toBe(true);
      const opened = await member.request.get(`/api/topics/${topic}/materials/${material}/original`);
      expect(opened.status()).toBe(200);
      expect((await opened.body()).equals(bytes)).toBe(true);
    }

    // Extracted materials are readable evidence.
    const claim = await form(member, "Record claim");
    await expect(claim.getByLabel(`${docxTitle} v1`, { exact: true })).toBeVisible();
    await claim.getByLabel("Claim body").fill(claimBody);
    await claim.getByLabel("Contribution form").selectOption({ label: "Claim" });
    await claim.getByLabel("Verification state").selectOption({ label: "Verified fact" });
    await claim.getByLabel("Review result").fill("Checked against the extracted pages");
    await claim.getByLabel(`${pdfTitle} v1`, { exact: true }).check();
    const recorded = await commit(member, claim, "Record claim");
    const claimRecord = member.locator(`#claim-${recorded.target_id}`);
    await expect(claimRecord.getByRole("link", { name: `${pdfTitle} v1`, exact: true })).toBeVisible();

    // Extracted materials are offered as AI material.
    await owner.getByRole("button", { name: "Reload workbench", exact: true }).click();
    await ready(owner);
    await owner.getByRole("button", { name: "Open private session", exact: true }).click();
    await expect(owner.getByRole("textbox", { name: "Question", exact: true })).toBeEnabled();
    for (const title of [pdfTitle, docxTitle]) {
      await expect(owner.getByRole("checkbox", { name: `Attach material: ${title}`, exact: true })).toBeVisible();
    }

    // A new PDF version keeps the channel, is re-extracted, and version 1 still opens.
    const record = member.locator(`#material-${pdfMaterial}`);
    const revision = await form(record, "Register new version");
    const revisionFile = revision.getByLabel("Material file", { exact: true });
    await expect(revisionFile).toHaveAttribute("accept", ".pdf");
    await revisionFile.setInputFiles({ name: "extraction-text.docx", mimeType: DOCX_TYPE, buffer: textDocx });
    await expect(revision.getByRole("alert")).toHaveText("Only .pdf files are supported.");
    await expect(revisionFile).toHaveAccessibleDescription("Only .pdf files are supported.");
    await revisionFile.setInputFiles({ name: "extraction-revised.pdf", mimeType: PDF_TYPE, buffer: revisedPdf });
    await expect(revision.getByText(`PDF original: extraction-revised.pdf · ${revisedPdf.length} bytes`, { exact: false })).toBeVisible();
    await revision.getByLabel("Reason for new version", { exact: true }).fill("Signed revision of the brief");
    const upload = member.waitForResponse(response => response.request().method() === "POST" && response.url().includes(`/api/topics/${topic}/attachments`));
    await commit(member, revision, "Register new version");
    expect((await upload).status()).toBe(200);
    await expect(record).toContainText("tracer_observer · Version 2");
    const revisedDigest = createHash("sha256").update(revisedPdf).digest("hex");
    await expect(record.getByText(`Digest: ${revisedDigest.slice(0, 12)}…`, { exact: true })).toHaveAttribute("title", revisedDigest);
    const sideBySide = record.getByRole("group", { name: "Original and extraction", exact: true });
    await expect(record.getByText("Showing version 2 (current).", { exact: true })).toBeVisible();
    await expect(sideBySide.locator("pre")).toHaveText("[page 1]\nIdeaPot revised extraction page one");
    await expect(sideBySide.getByText("Extracted", { exact: true })).toBeVisible();
    await record.getByText("Version history", { exact: true }).click();
    await expect(record.getByText("Extraction: Extracted").first()).toBeVisible();
    await record.getByRole("button", { name: "Open version 1", exact: true }).click();
    await expect(record.getByText("Showing version 1; the current version is 2.", { exact: true })).toBeVisible();
    await expect(sideBySide.locator("pre")).toHaveText("[page 1]\nIdeaPot extraction page one\n\n[page 2]\nIdeaPot extraction page two");
    await expect(sideBySide.getByRole("link", { name: "Open original", exact: true })).toHaveAttribute("href", `/api/topics/${topic}/materials/${pdfMaterial}/original?version=1`);
    const [download] = await Promise.all([
      member.waitForEvent("download"),
      record.getByRole("link", { name: "Open original version 1", exact: true }).click(),
    ]);
    const downloaded = await download.path();
    expect(downloaded).toBeTruthy();
    expect(readFileSync(downloaded!).equals(textPdf)).toBe(true);
    for (const [version, bytes] of [[1, textPdf], [2, revisedPdf]] as const) {
      const opened = await member.request.get(`/api/topics/${topic}/materials/${pdfMaterial}/original?version=${version}`);
      expect(opened.status()).toBe(200);
      expect((await opened.body()).equals(bytes)).toBe(true);
    }
    const current = await member.request.get(`/api/topics/${topic}/materials/${pdfMaterial}/original`);
    expect((await current.body()).equals(revisedPdf)).toBe(true);
    // The claim keeps citing the extracted version 1.
    await expect(claimRecord.getByRole("link", { name: `${pdfTitle} v1 (now v2)`, exact: true })).toBeVisible();

    // A version 3 that stays unconfirmed is not carried into a review, so the review still commits.
    const unconfirmedRevision = await form(record, "Register new version");
    await unconfirmedRevision.getByLabel("Material file", { exact: true }).setInputFiles({ name: "scan.pdf", mimeType: PDF_TYPE, buffer: pdf(`scan ${unique}`) });
    await unconfirmedRevision.getByLabel("Reason for new version", { exact: true }).fill("Scanned copy of the brief");
    await commit(member, unconfirmedRevision, "Register new version");
    await expect(record).toContainText("tracer_observer · Version 3");
    await claimRecord.locator(":scope > details").last().locator("summary").click();
    const review = claimRecord.getByRole("form", { name: "Review claim", exact: true });
    await expect(review.getByLabel(new RegExp(`^${pdfTitle} v`))).toHaveCount(0);
    await review.getByLabel("Verification state").selectOption({ label: "Uncertainty" });
    await review.getByLabel("Review result").fill("The brief is now only a scan");
    await commit(member, review, "Review claim");
    await claimRecord.getByText("Review history", { exact: true }).click();
    await expect(claimRecord).toContainText("Verified fact → Uncertainty");
  } finally {
    await ownerContext.close(); await memberContext.close();
    rmSync(directory, { recursive: true, force: true });
  }
});

/** Seeds one topic owned by tracer_owner with tracer_observer as member and AI processing approved. */
function seedTopic(directory: string, key: string, title: string): string {
  const fixture = JSON.parse(readFileSync(join(__dirname, "fixtures", "tracer.json"), "utf8"));
  fixture.topics = [{ key, owner: "tracer_owner", title, purpose: "Keep original evidence", members: ["tracer_observer"], related: [] }];
  fixture.data_processing.approved_topics = [key];
  const fixturePath = join(directory, "fixture.json");
  writeFileSync(fixturePath, JSON.stringify(fixture));
  const seeded = JSON.parse(execFileSync(cli!, ["seed", "--fixture", fixturePath, "--json"], { encoding: "utf8", env: process.env, stdio: ["ignore", "pipe", "pipe"] }));
  const topic = seeded.topics.find((entry: { key: string }) => entry.key === key)?.topic_id;
  if (!topic) throw new Error(`Seed CLI omitted topic ${key}`);
  return topic;
}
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
async function form(scope: Page | Locator, name: string): Promise<Locator> {
  // A form inside a closed <details> is hidden from role queries; locate its disclosure by summary.
  const page = "goto" in scope ? scope : scope.page();
  const disclosure = scope.locator("details").filter({ has: page.locator(":scope > summary", { hasText: new RegExp(`^${name}$`) }) });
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
