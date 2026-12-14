import { mkdtempSync, rmSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { randomUUID } from "node:crypto";
import { expect, test } from "@playwright/test";
import type { Locator, Page, Request } from "@playwright/test";
import {
  commit, commitWorkbench, expectExperienceFloor, form, formOutcome, formUnconfirmedEdited, formUnknown, goToArea, grantScope, loseNextResponse, materialAction, materialName, materialState, noLeaks,
  openEvidence, permissionPanel, recordAnchor, recordTail, seedTopicAccounts, signIn, versionReason, workbench, limit,
} from "./support";
import type { LostResponse, TopicArea } from "./support";

const ownerPassword = process.env.TRACER_OWNER_PASSWORD;
const observerPassword = process.env.TRACER_OBSERVER_PASSWORD;
if (!process.env.IDEAPOT_CLI || !ownerPassword || !observerPassword) throw new Error("Set IDEAPOT_CLI and both TRACER account passwords");

const areas: TopicArea[] = ["overview", "evidence", "understanding", "decision"];
/** The context field has a hint; its description is the hint, then the problem (`aria-describedby` lists the hint first, as on every input-control). */
const contextDescription = "Who took part and in which role, for example \"Mina (chair), Joon (note-taker)\". Enter who took part and in which role";
/** A real 1×1 PNG. */
const onePixelPng = Buffer.from("iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAQAAAC1HAwCAAAAC0lEQVR42mNkYAAAAAYAAjCB0C8AAAAASUVORK5CYII=", "base64");

/** Counts the POSTs the page sends to a URL containing `fragment` from now on. */
function countPosts(page: Page, fragment: string): () => number {
  let posts = 0;
  page.on("request", (request: Request) => {
    if (request.method() === "POST" && request.url().includes(fragment)) posts++;
  });
  return () => posts;
}

/** A tracer topic with `tracer_observer` as a member; returns its id and a CLI command runner as `tracer_owner`. */
function seedMaterialsTopic(directory: string, unique: string, label: string) {
  const seeded = seedTopicAccounts(directory, `materials-screen-${label}-${unique}`, {
    owner: "tracer_owner", title: `Materials screen ${label} ${unique}`, purpose: `Keep sources apart ${unique}`, members: ["tracer_observer"], related: [],
  });
  const topic = seeded.topic;
  const material = (title: string, audience: "Topic members" | "Only me") =>
    workbench(directory, topic, "tracer_owner", { RegisterMaterial: { filename: "source.md", title, body: `# ${title}`, audience, original_location: null, source_revision: null, authored_at_micros: null } }).target_id;
  const claim = (body: string, material_id: string) =>
    workbench(directory, topic, "tracer_owner", { RecordClaim: { body, form: "Claim", state: "Uncertainty", evidence: [{ material_id, version: 1 }], condition: null, scope: null, review_result: null } }).target_id;
  return { topic, ownerId: seeded.accountId("tracer_owner"), material, claim };
}

/** Each named control of `scope` is invalid and described by its problem. */
async function expectProblems(scope: Locator, problems: [string, string][]) {
  for (const [name, problem] of problems) {
    await expect(scope.getByLabel(name, { exact: true })).toHaveAttribute("aria-invalid", "true");
    await expect(scope.getByLabel(name, { exact: true })).toHaveAccessibleDescription(problem);
  }
}

/** The confirming request is the lost one, byte for byte, and its result is the lost result: the command is recorded once. */
function expectSameCommand(confirmed: { request: Request; result: { target_id: string } }, lost: LostResponse) {
  expect(confirmed.request.postData()).toBe(lost.body);
  const lostResult: { target_id: string } = JSON.parse(lost.text);
  expect(confirmed.result.target_id).toBe(lostResult.target_id);
}

/** What an on-demand form draws as one unit: its opener beside its success sentence and the form's region, so the floor measures the opener too. */
const onDemandUnit = (page: Page, base: string) => page.locator(`#${base}-toggle`).locator("xpath=../..");
const materialsOf = (page: Page) => page.getByRole("region", { name: "Materials", exact: true });
const opener = (scope: Page | Locator, name: string) => scope.getByRole("button", { name, exact: true });

test("source records keep the original apart and name withdrawal and original-location loss differently", async ({ browser }) => {
  test.setTimeout(180_000);
  const directory = mkdtempSync(join(tmpdir(), "ideapot-materials-records-"));
  const ownerContext = await browser.newContext();
  const observerContext = await browser.newContext();
  try {
    const unique = randomUUID();
    const seeded = seedMaterialsTopic(directory, unique, "records");
    const titleA = `Pilot memo ${unique}`;
    const titleB = `Vendor brief ${unique}`;
    const titleC = `Private notes ${unique}`;
    const a = seeded.material(titleA, "Topic members");
    const b = seeded.material(titleB, "Topic members");
    const c = seeded.material(titleC, "Only me");
    const claimABody = `The memo supports the pilot ${unique}`;
    const claimA = seeded.claim(claimABody, a);
    seeded.claim(`The brief names the vendor ${unique}`, b);
    seeded.claim(`The notes hold the budget ${unique}`, c);

    const owner = await ownerContext.newPage();
    await signIn(owner, "tracer_owner", ownerPassword!);
    await openEvidence(owner, seeded.topic);
    // The closed materials section: its heading, the opener and the records meet the floor.
    await expect(opener(materialsOf(owner), "Register a material")).toHaveAttribute("aria-expanded", "false");
    await expectExperienceFloor(materialsOf(owner), { present: [opener(materialsOf(owner), "Register a material")] });
    const posts = countPosts(owner, "submit_workbench");

    // Withdrawing A: an empty reason is one problem, nothing is sent and the focus goes to it.
    const ownerA = owner.locator(`#${recordAnchor("material", a)}`);
    const withdraw = await form(ownerA, "Withdraw material", { title: titleA });
    const submitWithdrawal = withdraw.getByRole("button", { name: "Withdraw material", exact: true });
    await submitWithdrawal.click();
    await expect(withdraw.getByRole("alert")).toHaveText("Not submitted: 1 field needs attention.");
    await expectProblems(withdraw, [["Reason", "A reason is required"]]);
    await expect(withdraw.getByLabel("Reason", { exact: true })).toBeFocused();
    expect(posts()).toBe(0);
    await expectExperienceFloor(onDemandUnit(owner, recordAnchor("withdraw-material", a)), { present: [submitWithdrawal, materialAction(ownerA, "Withdraw this material", { title: titleA })] });
    await withdraw.getByLabel("Reason", { exact: true }).fill(`The memo was superseded ${unique}`);
    // `commit` checks that the opener is gone, `Material withdrawn.` beside where it was and the focus on A's record.
    await commit(owner, withdraw, "Withdraw material");
    expect(posts()).toBe(1);
    await expect(materialAction(ownerA, "Withdraw this material", { title: titleA })).toHaveCount(0);
    await expect(formOutcome(owner, recordAnchor("withdraw-material", a))).toHaveText("Material withdrawn.");
    await expect(ownerA).toBeFocused();
    await expect(materialState(ownerA)).toContainText("Withdrawn");
    await expect(materialState(ownerA)).not.toContainText("Available");
    const ownerB = owner.locator(`#${recordAnchor("material", b)}`);
    await expect(materialState(ownerB)).toContainText("Available");
    await expect(materialState(ownerB)).not.toContainText("Withdrawn");
    // The registrant's Only-me material says who can open it (the positive control for the observer's view below).
    const ownerC = owner.locator(`#${recordAnchor("material", c)}`);
    await expect(ownerC.getByRole("heading", { name: titleC, exact: true })).toBeVisible();
    await expect(permissionPanel(ownerC)).toContainText("Only you can open it, and anyone you explicitly share it with.");

    // The observer reports B's original location unavailable: a different named state from A's withdrawal.
    const observer = await observerContext.newPage();
    await signIn(observer, "tracer_observer", observerPassword!);
    await openEvidence(observer, seeded.topic);
    const observerA = observer.locator(`#${recordAnchor("material", a)}`);
    const observerB = observer.locator(`#${recordAnchor("material", b)}`);
    const report = await form(observerB, "Report original location unavailable");
    // An empty report is one problem, nothing is sent and the focus goes to it; the open form meets the floor.
    const observerPosts = countPosts(observer, "submit_workbench");
    const submitReport = report.getByRole("button", { name: "Report original location unavailable", exact: true });
    await submitReport.click();
    await expect(report.getByRole("alert")).toHaveText("Not submitted: 1 field needs attention.");
    await expectProblems(report, [["Reason", "A reason is required"]]);
    await expect(report.getByLabel("Reason", { exact: true })).toBeFocused();
    expect(observerPosts()).toBe(0);
    await expectExperienceFloor(onDemandUnit(observer, recordAnchor("report-location", b)), { present: [submitReport, opener(observerB, "Report the original location unavailable")] });
    await report.getByLabel("Reason", { exact: true }).fill(`The vendor removed the brief ${unique}`);
    await commit(observer, report, "Report original location unavailable");
    await expect(opener(observerB, "Report the original location unavailable")).toHaveCount(0);
    await expect(formOutcome(observer, recordAnchor("report-location", b))).toHaveText("Original location reported unavailable.");
    await expect(materialState(observerB)).toContainText("Original location unavailable");
    await expect(materialState(observerB)).not.toContainText("Withdrawn");
    await expect(materialState(observerA)).toContainText("Withdrawn");
    await expect(materialState(observerA)).not.toContainText("Original location unavailable");

    // A's linked claim is one claim-record whose body links to the claim's own record.
    const linked = observerA.getByRole("region", { name: "Claims citing this material", exact: true }).locator("li.claim-record");
    await expect(linked).toHaveCount(1);
    await expect(linked.getByRole("link", { name: claimABody, exact: true })).toHaveAttribute("href", new RegExp(`#${recordAnchor("claim", claimA)}$`));
    // A's permission panel: who can open it, and that a withdrawn material is no longer offered.
    await expect(permissionPanel(observerA)).toContainText("Every topic member can open it.");
    await expect(permissionPanel(observerA)).toContainText("Not offered as evidence or AI context.");

    // The observer cannot open C: only the count line names the limit; C's title, id and its id's tail are nowhere on any area.
    await expect(materialsOf(observer).getByText(limit, { exact: true })).toBeVisible();
    await expect(observer.locator(`#${recordAnchor("material", c)}`)).toHaveCount(0);
    for (const area of areas) {
      await goToArea(observer, area);
      await noLeaks(observer, [titleC, c, recordTail(c)]);
    }
  } finally {
    await ownerContext.close();
    await observerContext.close();
    rmSync(directory, { recursive: true, force: true });
  }
});

test("file and image registration show every problem at once and land on the new material", async ({ browser }) => {
  test.setTimeout(150_000);
  const directory = mkdtempSync(join(tmpdir(), "ideapot-materials-file-"));
  const context = await browser.newContext();
  try {
    const unique = randomUUID();
    const seeded = seedMaterialsTopic(directory, unique, "file");
    const page = await context.newPage();
    await signIn(page, "tracer_owner", ownerPassword!);
    await openEvidence(page, seeded.topic);
    const posts = countPosts(page, "submit_workbench");
    const uploads = countPosts(page, "/attachments");

    // An empty registration (no default audience either): three problems in field order, nothing uploaded or sent, the focus on the title.
    const registration = await form(page, "Register material");
    const submit = registration.getByRole("button", { name: "Register material", exact: true });
    await registration.getByLabel("Audience", { exact: true }).selectOption({ label: "Choose explicitly" });
    await submit.click();
    await expect(registration.getByRole("alert")).toHaveText("Not submitted: 3 fields need attention.");
    await expectProblems(registration, [
      ["Material title", "Material title is required"],
      ["Material file", "Choose a non-empty UTF-8 .md file, a .pdf or .docx file, or a .png, .jpg or .webp image."],
      ["Audience", "Choose who can access this material"],
    ]);
    await expect(registration.getByLabel("Material title", { exact: true })).toBeFocused();
    expect(posts()).toBe(0);
    expect(uploads()).toBe(0);
    await expectExperienceFloor(onDemandUnit(page, "register-material"), { present: [submit, opener(page, "Register a material")] });

    // Only an image asks for an interpretation and its position.
    const file = registration.getByLabel("Material file", { exact: true });
    const interpretation = registration.getByLabel("Interpretation", { exact: true });
    const position = registration.getByLabel("Position in image", { exact: true });
    await file.setInputFiles({ name: "notes.md", mimeType: "text/markdown", buffer: Buffer.from(`# Notes ${unique}`) });
    await expect(registration.getByText(`# Notes ${unique}`, { exact: true })).toBeVisible();
    await expect(interpretation).toHaveCount(0);
    await expect(position).toHaveCount(0);
    await file.setInputFiles({ name: "sign.png", mimeType: "image/png", buffer: onePixelPng });
    await expect(interpretation).toBeVisible();
    await expect(position).toBeVisible();
    const title = `Sign photo ${unique}`;
    await registration.getByLabel("Material title", { exact: true }).fill(title);
    await registration.getByLabel("Audience", { exact: true }).selectOption({ label: "Topic members" });
    // Both image fields empty: two problems, nothing uploaded or sent, the focus on the interpretation.
    await submit.click();
    await expect(registration.getByRole("alert")).toHaveText("Not submitted: 2 fields need attention.");
    await expectProblems(registration, [
      ["Interpretation", "Enter the interpretation and its position in the image"],
      ["Position in image", "Enter the interpretation and its position in the image"],
    ]);
    await expect(interpretation).toBeFocused();
    expect(posts()).toBe(0);
    expect(uploads()).toBe(0);
    await expectExperienceFloor(onDemandUnit(page, "register-material"), { present: [submit, opener(page, "Register a material")] });

    // Filled: the original uploads once, the form closes, says `Material registered.` and the focus lands on the new record.
    await interpretation.fill(`The sign reads "Exit" ${unique}`);
    await position.fill("top-right sign");
    const registered = await commit(page, registration, "Register material");
    expect(uploads()).toBe(1);
    expect(posts()).toBe(1);
    const record = page.locator(`#${recordAnchor("material", registered.target_id)}`);
    await expect(record.getByRole("heading", { name: title, exact: true })).toBeVisible();
    await expect(materialState(record)).toContainText("Unconfirmed");
    await expect(record.getByRole("group", { name: "Original and interpretation", exact: true })).toBeVisible();

    // Reopened, the draft is empty and the input kind is still a file.
    const again = await form(page, "Register material");
    await expect(again.getByLabel("Material title", { exact: true })).toHaveValue("");
    await expect(again.getByRole("radio", { name: "File", exact: true })).toBeChecked();
  } finally {
    await context.close();
    rmSync(directory, { recursive: true, force: true });
  }
});

test("offline and online inputs follow the same conventions", async ({ browser }) => {
  test.setTimeout(150_000);
  const directory = mkdtempSync(join(tmpdir(), "ideapot-materials-offline-"));
  const context = await browser.newContext();
  try {
    const unique = randomUUID();
    const seeded = seedMaterialsTopic(directory, unique, "offline");
    // The online form lists only the sources a sharing administrator allowed for the topic.
    grantScope(seeded.topic, seeded.ownerId, "fake-docs", "http://connector-fake:8090");
    const page = await context.newPage();
    await signIn(page, "tracer_owner", ownerPassword!);
    await openEvidence(page, seeded.topic);
    const posts = countPosts(page, "submit_workbench");
    const previews = countPosts(page, "preview_online_material");

    // An offline record has no file control; without a kind and a context, both are problems and the focus goes to the kind.
    const registration = await form(page, "Register material");
    const submit = registration.getByRole("button", { name: "Register material", exact: true });
    await expect(registration.getByLabel("Material file", { exact: true })).toBeVisible();
    await registration.getByRole("radio", { name: "Offline record", exact: true }).check();
    await expect(registration.getByLabel("Material file", { exact: true })).toHaveCount(0);
    const title = `Unrecorded call ${unique}`;
    await registration.getByLabel("Material title", { exact: true }).fill(title);
    await registration.getByLabel("Audience", { exact: true }).selectOption({ label: "Topic members" });
    await submit.click();
    await expect(registration.getByRole("alert")).toHaveText("Not submitted: 2 fields need attention.");
    await expectProblems(registration, [
      ["Offline record kind", "Choose the kind of offline record"],
      ["Participation context", contextDescription],
    ]);
    await expect(registration.getByLabel("Offline record kind", { exact: true })).toBeFocused();
    expect(posts()).toBe(0);
    await expectExperienceFloor(onDemandUnit(page, "register-material"), { present: [submit, opener(page, "Register a material")] });

    // A missing record asks only for its reason.
    await registration.getByLabel("Offline record kind", { exact: true }).selectOption({ label: "Missing record" });
    await expect(registration.getByLabel("Reason no record exists", { exact: true })).toBeVisible();
    await expect(registration.getByLabel("Direct quote", { exact: true })).toHaveCount(0);
    await expect(registration.getByLabel("Recorder interpretation", { exact: true })).toHaveCount(0);
    await registration.getByLabel("Participation context", { exact: true }).fill(`Mina (chair), Joon (note-taker) ${unique}`);
    await registration.getByLabel("Reason no record exists", { exact: true }).fill(`Nobody took notes ${unique}`);
    const recorded = await commit(page, registration, "Register material");
    expect(posts()).toBe(1);
    await expect(page.locator(`#${recordAnchor("material", recorded.target_id)}`).getByRole("heading", { name: title, exact: true })).toBeVisible();

    // Reopened, the offline input is still chosen.
    const again = await form(page, "Register material");
    await expect(again.getByRole("radio", { name: "Offline record", exact: true })).toBeChecked();

    // An online preview without a source and an address: both are problems, the focus on the source, and nothing is fetched.
    await again.getByRole("radio", { name: "Online material", exact: true }).check();
    const preview = again.getByRole("button", { name: "Preview online material", exact: true });
    await preview.click();
    await expect(again.getByRole("alert")).toHaveText("Not submitted: 2 fields need attention.");
    await expectProblems(again, [["Online source", "Choose an online source."], ["Address", "Enter the address of the document."]]);
    await expect(again.getByLabel("Online source", { exact: true })).toBeFocused();
    expect(previews()).toBe(0);
    expect(posts()).toBe(1);
    await expectExperienceFloor(onDemandUnit(page, "register-material"), { present: [preview, opener(page, "Register a material")] });
  } finally {
    await context.close();
    rmSync(directory, { recursive: true, force: true });
  }
});

test("a lost response keeps each material form's inputs across an area move and confirming records once", async ({ browser }) => {
  test.setTimeout(240_000);
  const directory = mkdtempSync(join(tmpdir(), "ideapot-materials-lost-"));
  const context = await browser.newContext();
  try {
    const unique = randomUUID();
    const seeded = seedMaterialsTopic(directory, unique, "lost");
    const revised = seeded.material(`Revised memo ${unique}`, "Topic members");
    const withdrawn = seeded.material(`Withdrawn memo ${unique}`, "Topic members");
    const page = await context.newPage();
    await signIn(page, "tracer_owner", ownerPassword!);
    await openEvidence(page, seeded.topic);
    const posts = countPosts(page, "submit_workbench");
    const uploads = countPosts(page, "/attachments");
    const registerOpener = opener(page, "Register a material");

    // Register (Markdown): the response is lost; the form stays open with its inputs and chosen file, also after a move away and back.
    const registration = await form(page, "Register material");
    const title = `Lost registration ${unique}`;
    const body = `# Lost registration body ${unique}`;
    await registration.getByLabel("Material title", { exact: true }).fill(title);
    await registration.getByLabel("Material file", { exact: true }).setInputFiles({ name: "lost.md", mimeType: "text/markdown", buffer: Buffer.from(body) });
    await expect(registration.getByText(body, { exact: true })).toBeVisible();
    await registration.getByLabel("Audience", { exact: true }).selectOption({ label: "Topic members" });
    const lostRegistration = await loseNextResponse(page, "submit_workbench");
    await registration.getByRole("button", { name: "Register material", exact: true }).click();
    await expect(registration.getByRole("alert")).toHaveText(formUnknown);
    const firstRegistration = lostRegistration();
    await expect(registerOpener).toHaveAttribute("aria-expanded", "true");
    await goToArea(page, "overview");
    await goToArea(page, "evidence");
    // Back on the screen the form is still open: the opener says so before anything reopens it.
    await expect(registerOpener).toHaveAttribute("aria-expanded", "true");
    const registrationBack = await form(page, "Register material");
    await expect(registrationBack.getByRole("alert")).toHaveText(formUnknown);
    await expect(registrationBack.getByLabel("Material title", { exact: true })).toHaveValue(title);
    await expect(registrationBack.getByText(body, { exact: true })).toBeVisible();
    // Changed input is not sent and is not reported as a problem; put back, the same request is confirmed.
    await registrationBack.getByLabel("Material title", { exact: true }).fill(`${title} edited`);
    await registrationBack.getByRole("button", { name: "Register material", exact: true }).click();
    await expect(registrationBack.getByRole("alert")).toHaveText(formUnconfirmedEdited);
    await expect(registrationBack.locator('[aria-invalid="true"]')).toHaveCount(0);
    expect(posts()).toBe(1);
    await registrationBack.getByLabel("Material title", { exact: true }).fill(title);
    const confirmedRegistration = await commitWorkbench(page, registrationBack, "Register material");
    expectSameCommand(confirmedRegistration, firstRegistration);
    await expect(materialsOf(page).getByRole("heading", { name: title, exact: true })).toHaveCount(1);
    await expect(materialsOf(page).getByRole("article")).toHaveCount(3);
    expect(posts()).toBe(2);

    // New version (Markdown): the lost revision is confirmed once.
    const revisedRecord = page.locator(`#${recordAnchor("material", revised)}`);
    const revisedTitle = `Revised memo ${unique}`;
    const withdrawnTitle = `Withdrawn memo ${unique}`;
    const revision = await form(revisedRecord, "Register new version", { title: revisedTitle });
    const reason = `Corrected figures ${unique}`;
    // Empty, the new version shows both problems with the focus on the file, nothing is sent, and the open form meets the floor.
    const submitRevision = revision.getByRole("button", { name: "Register new version", exact: true });
    const postsBeforeEmpty = posts();
    await submitRevision.click();
    await expect(revision.getByRole("alert")).toHaveText("Not submitted: 2 fields need attention.");
    await expectProblems(revision, [["Markdown file", "Choose a non-empty UTF-8 .md file."], [materialName("Reason for new version", { title: revisedTitle }), "Reason for new version is required"]]);
    await expect(revision.getByLabel("Markdown file", { exact: true })).toBeFocused();
    expect(posts()).toBe(postsBeforeEmpty);
    await expectExperienceFloor(onDemandUnit(page, recordAnchor("revise-material", revised)), { present: [submitRevision, materialAction(revisedRecord, "Register a new version", { title: revisedTitle })] });
    await revision.getByLabel("Markdown file", { exact: true }).setInputFiles({ name: "memo.md", mimeType: "text/markdown", buffer: Buffer.from(`# Revised memo two ${unique}`) });
    await versionReason(revision, { title: revisedTitle }).fill(reason);
    const lostRevision = await loseNextResponse(page, "submit_workbench");
    await revision.getByRole("button", { name: "Register new version", exact: true }).click();
    await expect(revision.getByRole("alert")).toHaveText(formUnknown);
    const firstRevision = lostRevision();
    await expect(materialAction(revisedRecord, "Register a new version", { title: revisedTitle })).toHaveAttribute("aria-expanded", "true");
    await expect(versionReason(revision, { title: revisedTitle })).toHaveValue(reason);
    const confirmedRevision = await commitWorkbench(page, revision, "Register new version");
    expectSameCommand(confirmedRevision, firstRevision);
    await expect(revisedRecord).toContainText("tracer_owner · Version 2");
    await expect(revisedRecord).not.toContainText("tracer_owner · Version 3");
    expect(posts()).toBe(4);

    // Withdraw: the next read shows the material withdrawn, yet the opener, the form and its line stay until the same request confirms it.
    const withdrawnRecord = page.locator(`#${recordAnchor("material", withdrawn)}`);
    const withdraw = await form(withdrawnRecord, "Withdraw material", { title: withdrawnTitle });
    const withdrawal = `The memo was retracted ${unique}`;
    await withdraw.getByLabel("Reason", { exact: true }).fill(withdrawal);
    const lostWithdrawal = await loseNextResponse(page, "submit_workbench");
    await withdraw.getByRole("button", { name: "Withdraw material", exact: true }).click();
    await expect(withdraw.getByRole("alert")).toHaveText(formUnknown);
    const firstWithdrawal = lostWithdrawal();
    await goToArea(page, "overview");
    await goToArea(page, "evidence");
    await expect(materialState(withdrawnRecord)).toContainText("Withdrawn");
    await expect(materialAction(withdrawnRecord, "Withdraw this material", { title: withdrawnTitle })).toHaveAttribute("aria-expanded", "true");
    const withdrawBack = await form(withdrawnRecord, "Withdraw material", { title: withdrawnTitle });
    await expect(withdrawBack.getByRole("alert")).toHaveText(formUnknown);
    await expect(withdrawBack.getByLabel("Reason", { exact: true })).toHaveValue(withdrawal);
    // `commit` checks that only the confirmation takes the opener away.
    const confirmedWithdrawal = await commitWorkbench(page, withdrawBack, "Withdraw material");
    expectSameCommand(confirmedWithdrawal, firstWithdrawal);
    await expect(materialAction(withdrawnRecord, "Withdraw this material", { title: withdrawnTitle })).toHaveCount(0);
    await expect(formOutcome(page, recordAnchor("withdraw-material", withdrawn))).toHaveText("Material withdrawn.");
    expect(posts()).toBe(6);

    // Register (PDF): the original uploads once; after the lost commit, confirming sends the same request without uploading again.
    const pdfRegistration = await form(page, "Register material");
    const pdfTitle = `Lost brief ${unique}`;
    await pdfRegistration.getByLabel("Material title", { exact: true }).fill(pdfTitle);
    // A header-only PDF: it passes the `%PDF-` check but has no pages, so its extraction stays unconfirmed.
    const pdf = Buffer.from(`%PDF-1.4\n% brief ${unique}\n%%EOF\n`);
    await pdfRegistration.getByLabel("Material file", { exact: true }).setInputFiles({ name: "brief.pdf", mimeType: "application/pdf", buffer: pdf });
    await pdfRegistration.getByLabel("Audience", { exact: true }).selectOption({ label: "Topic members" });
    const lostPdf = await loseNextResponse(page, "submit_workbench");
    await pdfRegistration.getByRole("button", { name: "Register material", exact: true }).click();
    await expect(pdfRegistration.getByRole("alert")).toHaveText(formUnknown);
    const firstPdf = lostPdf();
    expect(uploads()).toBe(1);
    await expect(registerOpener).toHaveAttribute("aria-expanded", "true");
    await expect(pdfRegistration.getByLabel("Material title", { exact: true })).toHaveValue(pdfTitle);
    const confirmedPdf = await commitWorkbench(page, pdfRegistration, "Register material");
    expectSameCommand(confirmedPdf, firstPdf);
    expect(uploads()).toBe(1);
    await expect(materialsOf(page).getByRole("heading", { name: pdfTitle, exact: true })).toHaveCount(1);
    expect(posts()).toBe(8);
  } finally {
    await context.close();
    rmSync(directory, { recursive: true, force: true });
  }
});
