import { execFileSync } from "node:child_process";
import { createHash, randomUUID } from "node:crypto";
import { mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { expect, test } from "@playwright/test";
import type { Page, Request } from "@playwright/test";
import { commit, form, materialAction, openEvidence, openSession, originalHref, recordAnchor, refusalCode, reloadWorkbench, signIn, versionReason } from "./support";

const ownerPassword = process.env.TRACER_OWNER_PASSWORD;
const memberPassword = process.env.TRACER_OBSERVER_PASSWORD;
const cli = process.env.IDEAPOT_CLI;
if (!ownerPassword || !memberPassword || !cli) throw new Error("Set IDEAPOT_CLI and both TRACER account passwords");

// The versioned input budget the server enforces (`config/input-budget.json`,
// mounted at `/config` beside `/e2e` in compose; the repo root natively).
const budget = JSON.parse(readFileSync(join(__dirname, "..", "config", "input-budget.json"), "utf8"));
if (budget.version !== 5) throw new Error("config/input-budget.json must be version 5");
const PDF_MAX_BYTES: number = budget.pdf.max_bytes;
const DOCX_MAX_BYTES: number = budget.docx.max_bytes;
const IMAGE_MAX_BYTES: number = budget.image.max_bytes;
for (const [name, value] of [["pdf.max_bytes", PDF_MAX_BYTES], ["docx.max_bytes", DOCX_MAX_BYTES], ["image.max_bytes", IMAGE_MAX_BYTES]] as const) {
  if (!Number.isSafeInteger(value) || value <= 0) throw new Error(`config/input-budget.json ${name} must be a positive integer`);
}
const UNSUPPORTED = "Only .md, .pdf, .docx, .png, .jpg or .webp files are supported.";

// Checked-in text originals the real extractor reads (`e2e/fixtures/`).
const textPdf = readFileSync(join(__dirname, "fixtures", "extraction-text.pdf"));
const revisedPdf = readFileSync(join(__dirname, "fixtures", "extraction-revised.pdf"));
const textDocx = readFileSync(join(__dirname, "fixtures", "extraction-text.docx"));
const PDF_TYPE = "application/pdf";
const DOCX_TYPE = "application/vnd.openxmlformats-officedocument.wordprocessingml.document";
const PNG_TYPE = "image/png";
const JPEG_TYPE = "image/jpeg";
const PNG_SIGNATURE = Buffer.from([0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a]);
/** A real 1×1 PNG. */
const onePixelPng = Buffer.from("iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAQAAAC1HAwCAAAAC0lEQVR42mNkYAAAAAYAAjCB0C8AAAAASUVORK5CYII=", "base64");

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

/** A JPEG by signature only (`FF D8 FF`); an image is never decoded. */
function jpeg(text: string): Buffer {
  return Buffer.concat([Buffer.from([0xff, 0xd8, 0xff, 0xe0]), Buffer.from(text)]);
}

/** Posts bytes straight to the upload route with the page's session and Origin. */
async function postAttachment(page: Page, topic: string, filename: string, data: Buffer) {
  const response = await page.request.post(`/api/topics/${topic}/attachments?filename=${encodeURIComponent(filename)}`, {
    headers: { Origin: new URL(page.url()).origin, "Content-Type": "application/octet-stream" },
    data,
  });
  return { status: response.status(), text: (await response.text()).trim() };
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
    await signIn(owner, "tracer_owner", ownerPassword, { defaultTimeout: null });
    await signIn(member, "tracer_observer", memberPassword, { defaultTimeout: null });
    for (const page of [owner, member]) { await openEvidence(page, topic); }
    const materials = member.getByRole("region", { name: "Materials", exact: true });

    const registration = await form(member, "Register material");
    await registration.getByLabel("Material title").fill(pdfTitle);
    await registration.getByLabel("Audience").selectOption({ label: "Topic members" });
    const file = registration.getByLabel("Material file", { exact: true });
    await expect(file).toHaveAttribute("accept", ".md,.pdf,.docx,.png,.jpg,.jpeg,.webp");

    // A rejected selection is blocked at submission too: the one problem is summarised and nothing is uploaded or committed.
    let blockedPosts = 0;
    const countBlocked = (sent: Request) => {
      if (sent.method() === "POST" && (sent.url().includes("submit_workbench") || sent.url().includes("/attachments"))) blockedPosts++;
    };
    member.on("request", countBlocked);
    // Client checks: unsupported extension and a .pdf/.docx name without the channel's signature.
    for (const [name, mimeType, buffer, reason] of [
      ["notes.txt", "text/plain", Buffer.from("Plain text"), UNSUPPORTED],
      ["fake.pdf", PDF_TYPE, Buffer.from("not a pdf"), "The file is not a PDF."],
      ["fake.docx", DOCX_TYPE, Buffer.from("not a docx"), "The file is not a DOCX."],
    ] as const) {
      await file.setInputFiles({ name, mimeType, buffer });
      // A refused file is the file control's own problem at once; no status line is drawn for it.
      await expect(file).toHaveAttribute("aria-invalid", "true");
      await expect(file).toHaveAccessibleDescription(reason);
      await expect(materials.getByRole("article")).toHaveCount(0);
      await registration.getByRole("button", { name: "Register material", exact: true }).click();
      await expect(registration.getByRole("alert")).toHaveText("Not submitted: 1 field needs attention.");
      await expect(file).toBeFocused();
      expect(blockedPosts).toBe(0);
    }
    member.off("request", countBlocked);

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
    const record = member.locator(`#${recordAnchor("material", registered.target_id)}`);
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
    await materialAction(record, "Open material", { title: pdfTitle }).click();
    await expect(sideBySide.getByText("No extracted text.", { exact: true })).toBeVisible();
    await materialAction(record, "Close material", { title: pdfTitle }).click();

    // A Markdown control material and a private PDF only its registrant can open. The success closed the form; it opens again for each.
    await form(member, "Register material");
    await registration.getByLabel("Material title").fill(markdownTitle);
    await file.setInputFiles({ name: "notes.md", mimeType: "text/markdown", buffer: Buffer.from(`# Notes ${unique}`) });
    await expect(registration.getByText(`# Notes ${unique}`, { exact: true })).toBeVisible();
    await registration.getByLabel("Audience").selectOption({ label: "Topic members" });
    const markdown = await commit(member, registration, "Register material");
    const markdownRecord = member.locator(`#${recordAnchor("material", markdown.target_id)}`);
    await expect(markdownRecord.getByText("Channel: Markdown", { exact: true })).toBeVisible();
    await expect(markdownRecord.getByRole("link", { name: "Open original", exact: true })).toHaveCount(0);
    await expect(markdownRecord.getByRole("group", { name: "Original and extraction", exact: true })).toHaveCount(0);
    await expect(markdownRecord.locator('input[type="file"]')).toHaveAttribute("accept", ".md");
    await form(member, "Register material");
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
    await reloadWorkbench(owner);
    await expect(owner.locator(`#${recordAnchor("material", registered.target_id)}`)).toBeVisible();
    await expect(owner.locator(`#${recordAnchor("material", privatePdf.target_id)}`)).toHaveCount(0);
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
    await openSession(owner, "always");
    await expect(owner.getByRole("button", { name: "Ask privately", exact: true })).toBeEnabled();
    const composer = await form(owner, "Generate summary");
    await expect(composer.getByRole("checkbox", { name: `Attach material: ${markdownTitle}`, exact: true })).toBeVisible();
    await expect(composer.getByRole("checkbox", { name: `Attach material: ${pdfTitle}`, exact: true })).toHaveCount(0);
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
    await signIn(owner, "tracer_owner", ownerPassword, { defaultTimeout: null });
    await signIn(member, "tracer_observer", memberPassword, { defaultTimeout: null });
    for (const page of [owner, member]) { await openEvidence(page, topic); }

    const registration = await form(member, "Register material");
    const file = registration.getByLabel("Material file", { exact: true });
    const register = async (title: string, name: string, mimeType: string, buffer: Buffer, label: string) => {
      await form(member, "Register material");
      await registration.getByLabel("Material title").fill(title);
      await file.setInputFiles({ name, mimeType, buffer });
      await expect(registration.getByText(`${label} original: ${name} · ${buffer.length} bytes`, { exact: false })).toBeVisible();
      await registration.getByLabel("Audience").selectOption({ label: "Topic members" });
      return (await commit(member, registration, "Register material")).target_id;
    };
    const pdfMaterial = await register(pdfTitle, "extraction-text.pdf", PDF_TYPE, textPdf, "PDF");
    const docxMaterial = await register(docxTitle, "extraction-text.docx", DOCX_TYPE, textDocx, "DOCX");

    // S-05: each original opens first, its position-marked extraction beside it.
    for (const [material, channel, bytes, blocks, title] of [
      [pdfMaterial, "PDF", textPdf, ["[page 1]\nIdeaPot extraction page one", "[page 2]\nIdeaPot extraction page two"], pdfTitle],
      [docxMaterial, "DOCX", textDocx, ["[paragraph 1]\nIdeaPot extraction paragraph one", "[paragraph 2]\nIdeaPot extraction paragraph two"], docxTitle],
    ] as const) {
      const record = member.locator(`#${recordAnchor("material", material)}`);
      await expect(record.getByText(`Channel: ${channel}`, { exact: true })).toBeVisible();
      const sideBySide = record.getByRole("group", { name: "Original and extraction", exact: true });
      await expect(sideBySide.getByText("Extracted", { exact: true })).toBeVisible();
      await expect(sideBySide.getByText(/^Extraction reason:/)).toHaveCount(0);
      await expect(sideBySide.getByText("Open material to read the extracted text.", { exact: true })).toBeVisible();
      await materialAction(record, "Open material", { title }).click();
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
    const claimRecord = member.locator(`#${recordAnchor("claim", recorded.target_id)}`);
    await expect(claimRecord.getByRole("link", { name: `${pdfTitle} v1`, exact: true })).toBeVisible();

    // Extracted materials are offered as AI material.
    await reloadWorkbench(owner);
    await openSession(owner, "always");
    await expect(owner.getByRole("button", { name: "Ask privately", exact: true })).toBeEnabled();
    const composer = await form(owner, "Generate summary");
    for (const title of [pdfTitle, docxTitle]) {
      await expect(composer.getByRole("checkbox", { name: `Attach material: ${title}`, exact: true })).toBeVisible();
    }

    // A new PDF version keeps the channel, is re-extracted, and version 1 still opens.
    const record = member.locator(`#${recordAnchor("material", pdfMaterial)}`);
    const revision = await form(record, "Register new version", { title: pdfTitle });
    const revisionFile = revision.getByLabel("Material file", { exact: true });
    await expect(revisionFile).toHaveAttribute("accept", ".pdf");
    await revisionFile.setInputFiles({ name: "extraction-text.docx", mimeType: DOCX_TYPE, buffer: textDocx });
    await expect(revisionFile).toHaveAttribute("aria-invalid", "true");
    await expect(revisionFile).toHaveAccessibleDescription("Only .pdf files are supported.");
    await revisionFile.setInputFiles({ name: "extraction-revised.pdf", mimeType: PDF_TYPE, buffer: revisedPdf });
    await expect(revision.getByText(`PDF original: extraction-revised.pdf · ${revisedPdf.length} bytes`, { exact: false })).toBeVisible();
    await versionReason(revision, { title: pdfTitle }).fill("Signed revision of the brief");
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
    await expect(sideBySide.getByRole("link", { name: "Open original", exact: true })).toHaveAttribute("href", originalHref(topic, pdfMaterial, 1));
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
    const unconfirmedRevision = await form(record, "Register new version", { title: pdfTitle });
    await unconfirmedRevision.getByLabel("Material file", { exact: true }).setInputFiles({ name: "scan.pdf", mimeType: PDF_TYPE, buffer: pdf(`scan ${unique}`) });
    await versionReason(unconfirmedRevision, { title: pdfTitle }).fill("Scanned copy of the brief");
    await commit(member, unconfirmedRevision, "Register new version");
    await expect(record).toContainText("tracer_observer · Version 3");
    const review = await form(claimRecord, "Review claim");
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

test("S-05 image originals: contributor interpretation beside the original, never evidence or AI context, revised with a new image", async ({ browser }) => {
  test.setTimeout(180_000);
  const directory = mkdtempSync(join(tmpdir(), "ideapot-images-"));
  const unique = randomUUID();
  const imageTitle = `Sign photo ${unique}`;
  const markdownTitle = `Site notes ${unique}`;
  const interpretation = `The sign reads "Exit" ${unique}`;
  const position = "top-right sign";
  const revisedImage = jpeg(`revised ${unique}`);
  const revisedInterpretation = `The sign now reads "Entrance" ${unique}`;
  const revisedPosition = "bottom-left door";
  const notImage = "The file is not a PNG, JPEG or WebP image";
  const required = "Enter the interpretation and its position in the image";
  const reason = "Extraction reason: Interpretation entered by a contributor; not verified";
  const ownerContext = await browser.newContext();
  const memberContext = await browser.newContext();
  try {
    const topic = seedTopic(directory, `images-${unique}`, `Images ${unique}`);
    const owner = await ownerContext.newPage();
    const member = await memberContext.newPage();
    await signIn(owner, "tracer_owner", ownerPassword, { defaultTimeout: null });
    await signIn(member, "tracer_observer", memberPassword, { defaultTimeout: null });
    for (const page of [owner, member]) { await openEvidence(page, topic); }
    const materials = member.getByRole("region", { name: "Materials", exact: true });

    const registration = await form(member, "Register material");
    await registration.getByLabel("Material title").fill(imageTitle);
    await registration.getByLabel("Audience").selectOption({ label: "Topic members" });
    const file = registration.getByLabel("Material file", { exact: true });
    const interpretationField = registration.getByLabel("Interpretation", { exact: true });
    const positionField = registration.getByLabel("Position in image", { exact: true });
    const alert = registration.getByRole("alert");
    // Only an image asks for an interpretation and its position.
    await expect(interpretationField).toHaveCount(0);

    // A rejected selection is blocked at submission too: the one problem is summarised and nothing is uploaded or committed.
    let blockedPosts = 0;
    const countBlocked = (sent: Request) => {
      if (sent.method() === "POST" && (sent.url().includes("submit_workbench") || sent.url().includes("/attachments"))) blockedPosts++;
    };
    member.on("request", countBlocked);
    // Client checks: GIF and SVG are not originals; an image name must match its signature.
    for (const [name, mimeType, buffer, rejection] of [
      ["anim.gif", "image/gif", Buffer.from("GIF89a"), UNSUPPORTED],
      ["logo.svg", "image/svg+xml", Buffer.from('<svg xmlns="http://www.w3.org/2000/svg"/>'), UNSUPPORTED],
      ["fake.png", PNG_TYPE, Buffer.from("not a png"), `${notImage}.`],
      ["photo.png", PNG_TYPE, jpeg("renamed"), `${notImage}.`],
    ] as const) {
      await file.setInputFiles({ name, mimeType, buffer });
      // A refused file is the file control's own problem at once; no status line is drawn for it.
      await expect(file).toHaveAttribute("aria-invalid", "true");
      await expect(file).toHaveAccessibleDescription(rejection);
      await expect(interpretationField).toHaveCount(0);
      await registration.getByRole("button", { name: "Register material", exact: true }).click();
      await expect(registration.getByRole("alert")).toHaveText("Not submitted: 1 field needs attention.");
      await expect(file).toBeFocused();
      expect(blockedPosts).toBe(0);
    }
    member.off("request", countBlocked);
    // The upload route checks the name and the signature again and stores nothing.
    for (const [name, buffer, code] of [
      ["fake.png", Buffer.from("not a png"), { NotOriginalOf: { kind: "Image" } }],
      ["photo.png", jpeg("renamed"), { NotOriginalOf: { kind: "Image" } }],
      ["anim.gif", Buffer.from("GIF89a"), "UnsupportedOriginal"],
    ] as const) {
      const refused = await postAttachment(member, topic, name, buffer);
      expect(refused.status).toBe(422);
      expect(refusalCode(refused.text)).toEqual(code);
    }

    // A missing interpretation or position, or an image over its budget, commits nothing.
    let commits = 0;
    const countCommit = (sent: Request) => {
      if (sent.method() === "POST" && sent.url().includes("submit_workbench")) commits++;
    };
    member.on("request", countCommit);
    await file.setInputFiles({ name: "sign.png", mimeType: PNG_TYPE, buffer: onePixelPng });
    await expect(registration.getByText(`Image original: sign.png · ${onePixelPng.length} bytes. The original is uploaded when you submit; no text is extracted from it.`, { exact: false })).toBeVisible();
    await registration.getByRole("button", { name: "Register material", exact: true }).click();
    await expect(alert).toHaveText("Not submitted: 2 fields need attention.");
    for (const field of [interpretationField, positionField]) {
      await expect(field).toHaveAttribute("aria-invalid", "true");
      await expect(field).toHaveAccessibleDescription(required);
    }
    await interpretationField.fill(interpretation);
    await registration.getByRole("button", { name: "Register material", exact: true }).click();
    await expect(alert).toHaveText("Not submitted: 1 field needs attention.");
    await expect(positionField).toHaveAccessibleDescription(required);
    await expect(interpretationField).not.toHaveAttribute("aria-invalid");
    await expect(positionField).toHaveAttribute("aria-invalid", "true");
    await positionField.fill(position);
    const oversize = Buffer.concat([PNG_SIGNATURE, Buffer.alloc(IMAGE_MAX_BYTES + 1 - PNG_SIGNATURE.length, 0x20)]);
    await file.setInputFiles({ name: "oversize.png", mimeType: PNG_TYPE, buffer: oversize });
    await expect(registration.getByText(`Image original: oversize.png · ${oversize.length} bytes`, { exact: false })).toBeVisible();
    const [rejected] = await Promise.all([
      member.waitForResponse(response => response.request().method() === "POST" && response.url().includes(`/api/topics/${topic}/attachments`)),
      registration.getByRole("button", { name: "Register material", exact: true }).click(),
    ]);
    expect(rejected.status()).toBe(413);
    await expect(alert).toHaveText("Not committed: The image exceeds the input size limit. Your inputs are retained.");
    await expect(file).toHaveAccessibleDescription("The image exceeds the input size limit");
    await expect(interpretationField).toHaveValue(interpretation);
    await expect(positionField).toHaveValue(position);
    member.off("request", countCommit);
    expect(commits).toBe(0);
    await expect(materials.getByRole("article")).toHaveCount(0);

    // The image registers with its interpretation recorded as unconfirmed.
    await file.setInputFiles({ name: "sign.png", mimeType: PNG_TYPE, buffer: onePixelPng });
    await expect(registration.getByText(`Image original: sign.png · ${onePixelPng.length} bytes`, { exact: false })).toBeVisible();
    const upload = member.waitForResponse(response => response.request().method() === "POST" && response.url().includes(`/api/topics/${topic}/attachments`));
    const registered = await commit(member, registration, "Register material");
    expect((await upload).status()).toBe(200);
    const record = member.locator(`#${recordAnchor("material", registered.target_id)}`);
    await expect(record.getByRole("heading", { name: imageTitle, exact: true })).toBeVisible();
    await expect(record).toContainText("tracer_observer · Version 1");
    await expect(record.getByText("Channel: Image", { exact: true })).toBeVisible();
    const digest = createHash("sha256").update(onePixelPng).digest("hex");
    await expect(record.getByText(`Digest: ${digest.slice(0, 12)}…`, { exact: true })).toHaveAttribute("title", digest);
    await expect(record.getByText(`Size: ${onePixelPng.length} bytes`, { exact: true })).toBeVisible();
    const sideBySide = record.getByRole("group", { name: "Original and interpretation", exact: true });
    await expect(sideBySide.getByRole("heading", { name: "Interpretation", exact: true })).toBeVisible();
    await expect(sideBySide.getByText("Extraction unconfirmed", { exact: true })).toBeVisible();
    await expect(sideBySide.getByText(reason, { exact: true })).toBeVisible();
    // Never shown as extracted or verified, and never previewed inline.
    await expect(record.getByText("Extracted", { exact: true })).toHaveCount(0);
    await expect(record.getByRole("group", { name: "Original and extraction", exact: true })).toHaveCount(0);
    await expect(record.locator("img")).toHaveCount(0);
    await materialAction(record, "Open material", { title: imageTitle }).click();
    await expect(sideBySide.getByText(`Position: ${position}`, { exact: true })).toBeVisible();
    const interpreted = sideBySide.locator("pre");
    await expect(interpreted).toHaveText(interpretation);
    const link = sideBySide.getByRole("link", { name: "Open original", exact: true });
    expect(await link.evaluate((anchor, pre) => Boolean(anchor.compareDocumentPosition(pre!) & Node.DOCUMENT_POSITION_FOLLOWING), await interpreted.elementHandle())).toBe(true);
    const [download] = await Promise.all([member.waitForEvent("download"), link.click()]);
    expect(download.suggestedFilename()).toMatch(/\.png$/);
    const downloaded = await download.path();
    expect(downloaded).toBeTruthy();
    expect(readFileSync(downloaded!).equals(onePixelPng)).toBe(true);
    const opened = await member.request.get(`/api/topics/${topic}/materials/${registered.target_id}/original`);
    expect(opened.status()).toBe(200);
    expect(opened.headers()["content-type"]).toBe(PNG_TYPE);
    expect(opened.headers()["content-disposition"]).toMatch(/^attachment;.*\.png"?$/);
    expect((await opened.body()).equals(onePixelPng)).toBe(true);

    // A Markdown control material is offered as evidence and AI material; the image never is. The success closed the form; it opens again.
    await form(member, "Register material");
    await registration.getByLabel("Material title").fill(markdownTitle);
    await file.setInputFiles({ name: "notes.md", mimeType: "text/markdown", buffer: Buffer.from(`# Notes ${unique}`) });
    await expect(registration.getByText(`# Notes ${unique}`, { exact: true })).toBeVisible();
    await expect(interpretationField).toHaveCount(0);
    await registration.getByLabel("Audience").selectOption({ label: "Topic members" });
    await commit(member, registration, "Register material");
    const claim = await form(member, "Record claim");
    await expect(claim.getByLabel(`${markdownTitle} v1`, { exact: true })).toBeVisible();
    await expect(claim.getByLabel(`${imageTitle} v1`, { exact: true })).toHaveCount(0);
    await reloadWorkbench(owner);
    await expect(owner.locator(`#${recordAnchor("material", registered.target_id)}`)).toBeVisible();
    await openSession(owner, "always");
    await expect(owner.getByRole("button", { name: "Ask privately", exact: true })).toBeEnabled();
    const composer = await form(owner, "Generate summary");
    await expect(composer.getByRole("checkbox", { name: `Attach material: ${markdownTitle}`, exact: true })).toBeVisible();
    await expect(composer.getByRole("checkbox", { name: `Attach material: ${imageTitle}`, exact: true })).toHaveCount(0);

    // A new version keeps the image channel: a PDF is refused before anything commits.
    const revision = await form(record, "Register new version", { title: imageTitle });
    const revisionFile = revision.getByLabel("Material file", { exact: true });
    await expect(revisionFile).toHaveAttribute("accept", ".png,.jpg,.jpeg,.webp");
    await expect(revision.getByLabel("Interpretation", { exact: true })).toBeVisible();
    await expect(revision.getByLabel("Position in image", { exact: true })).toBeVisible();
    commits = 0;
    member.on("request", countCommit);
    await revisionFile.setInputFiles({ name: "brief.pdf", mimeType: PDF_TYPE, buffer: pdf(`brief ${unique}`) });
    // A refused file is the file control's own problem at once; no status line is drawn for it.
    await expect(revisionFile).toHaveAttribute("aria-invalid", "true");
    await expect(revisionFile).toHaveAccessibleDescription("Only .png, .jpg or .webp files are supported.");
    await revision.getByLabel("Interpretation", { exact: true }).fill(revisedInterpretation);
    await revision.getByLabel("Position in image", { exact: true }).fill(revisedPosition);
    await versionReason(revision, { title: imageTitle }).fill("Retaken photo of the sign");
    await revision.getByRole("button", { name: "Register new version", exact: true }).click();
    // Submitted with the refused file, that file is the one problem; nothing is uploaded or committed.
    await expect(revision.getByRole("alert")).toHaveText("Not submitted: 1 field needs attention.");
    await expect(revisionFile).toHaveAccessibleDescription("Only .png, .jpg or .webp files are supported.");
    await expect(revisionFile).toBeFocused();
    member.off("request", countCommit);
    expect(commits).toBe(0);
    await expect(record).toContainText("tracer_observer · Version 1");

    // A new JPEG with a new interpretation and position becomes version 2; version 1 still opens.
    await revisionFile.setInputFiles({ name: "photo.jpg", mimeType: JPEG_TYPE, buffer: revisedImage });
    await expect(revision.getByText(`Image original: photo.jpg · ${revisedImage.length} bytes`, { exact: false })).toBeVisible();
    const revisedUpload = member.waitForResponse(response => response.request().method() === "POST" && response.url().includes(`/api/topics/${topic}/attachments`));
    await commit(member, revision, "Register new version");
    const revisedResponse = await revisedUpload;
    expect(revisedResponse.status()).toBe(200);
    // The revision's upload names the material it revises, so a deletion request reaches its bytes.
    expect(new URL(revisedResponse.request().url()).searchParams.get("material")).toBe(registered.target_id);
    await expect(record).toContainText("tracer_observer · Version 2");
    await expect(record.getByText("Showing version 2 (current).", { exact: true })).toBeVisible();
    await expect(sideBySide.getByText(`Position: ${revisedPosition}`, { exact: true })).toBeVisible();
    await expect(sideBySide.locator("pre")).toHaveText(revisedInterpretation);
    await expect(sideBySide.getByText("Extraction unconfirmed", { exact: true })).toBeVisible();
    await expect(record.getByText("Extracted", { exact: true })).toHaveCount(0);
    await record.getByText("Version history", { exact: true }).click();
    await expect(record.getByText("Extraction: Extraction unconfirmed · Interpretation entered by a contributor; not verified", { exact: true })).toHaveCount(2);
    await record.getByRole("button", { name: "Open version 1", exact: true }).click();
    await expect(record.getByText("Showing version 1; the current version is 2.", { exact: true })).toBeVisible();
    await expect(sideBySide.getByText(`Position: ${position}`, { exact: true })).toBeVisible();
    await expect(sideBySide.locator("pre")).toHaveText(interpretation);
    await expect(sideBySide.getByRole("link", { name: "Open original", exact: true })).toHaveAttribute("href", originalHref(topic, registered.target_id, 1));
    for (const [version, bytes, mediaType] of [[1, onePixelPng, PNG_TYPE], [2, revisedImage, JPEG_TYPE]] as const) {
      const original = await member.request.get(`/api/topics/${topic}/materials/${registered.target_id}/original?version=${version}`);
      expect(original.status()).toBe(200);
      expect(original.headers()["content-type"]).toBe(mediaType);
      expect((await original.body()).equals(bytes)).toBe(true);
    }
    const [revisedDownload] = await Promise.all([
      member.waitForEvent("download"),
      record.getByRole("link", { name: "Open original version 2", exact: true }).click(),
    ]);
    expect(revisedDownload.suggestedFilename()).toMatch(/\.jpg$/);
    const revisedPath = await revisedDownload.path();
    expect(revisedPath).toBeTruthy();
    expect(readFileSync(revisedPath!).equals(revisedImage)).toBe(true);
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
