import { execFileSync } from "node:child_process";
import { mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { randomUUID } from "node:crypto";
import { expect, test } from "@playwright/test";
import type { Locator, Request } from "@playwright/test";
import { expectSharingSelection, getPolicy } from "./sharing-policy";
import { commit, contextHeader, contextSummary, disclosure, form, freshness, goToArea, materialAction, openDisclosure, openEvidence, openPrivatePanel, openPrivateTools, openTopic, privatePanel, recordAnchor, recordTail, reloadWorkbench, signIn, summaryOf } from "./support";

const ownerPassword = process.env.TRACER_OWNER_PASSWORD;
const memberPassword = process.env.TRACER_OBSERVER_PASSWORD;
const cli = process.env.IDEAPOT_CLI;
if (!ownerPassword || !memberPassword || !cli) throw new Error("Set IDEAPOT_CLI and both TRACER account passwords");

test("S-02 preserves evidence boundaries, conditional judgments, reviews, and explicit writes", async ({ browser }) => {
  const directory = mkdtempSync(join(tmpdir(), "ideapot-workbench-"));
  const unique = randomUUID();
  const title = `Workbench ${unique}`;
  const purpose = `Current scope ${unique}`;
  const secretTitle = `Private source ${unique}`;
  const secretBody = `Private original body ${unique}`;
  const ownerContext = await browser.newContext();
  const memberContext = await browser.newContext();
  try {
    const fixture = JSON.parse(readFileSync(join(__dirname, "fixtures", "tracer.json"), "utf8"));
    const key = `workbench-${unique}`;
    fixture.topics[0] = { key, owner: "tracer_owner", title, purpose: "Initial scope", members: ["tracer_observer"], related: [{ handle: "tracer_observer", reason: "Product decisions" }] };
    fixture.topics.push({ key: `${key}-private`, owner: "tracer_owner", title: `Unrelated ${unique}`, purpose: "Unrelated scope", members: [], related: [] });
    fixture.data_processing.approved_topics = [key];
    const fixturePath = join(directory, "fixture.json");
    writeFileSync(fixturePath, JSON.stringify(fixture));
    const seeded = JSON.parse(execFileSync(cli, ["seed", "--fixture", fixturePath, "--json"], { encoding: "utf8", env: process.env, stdio: ["ignore", "pipe", "pipe"] }));
    const topic = seeded.topics.find((t: { key: string }) => t.key === key).topic_id;
    const deniedTopic = seeded.topics.find((t: { key: string }) => t.key === `${key}-private`).topic_id;
    const initialPolicy = getPolicy(cli, "tracer_owner", topic);
    const owner = await ownerContext.newPage();
    const member = await memberContext.newPage();
    await signIn(owner, "tracer_owner", ownerPassword, { defaultTimeout: null });
    // The related members are on the overview; the evidence and claims area carries the forms this test uses.
    await openTopic(owner, topic);
    await expect(owner.getByRole("heading", { name: title, exact: true })).toBeVisible();
    await expect(owner.getByText("tracer_observer: Product decisions", { exact: true })).toBeVisible();
    await expect(freshness(owner)).toHaveText("Up to date");
    await goToArea(owner, "evidence");

    // Every problem is shown at once and nothing is sent.
    let workbenchPosts = 0;
    const countWorkbenchPost = (request: Request) => {
      if (request.method() === "POST" && request.url().includes("submit_workbench")) workbenchPosts++;
    };
    owner.on("request", countWorkbenchPost);
    let revisePurpose = await form(owner, "Revise purpose");
    await revisePurpose.getByLabel("Purpose", { exact: true }).fill(purpose);
    await revisePurpose.getByRole("button", { name: "Revise purpose", exact: true }).click();
    await expect(revisePurpose.getByRole("alert")).toHaveText("Not submitted: 1 field needs attention.");
    await expect(revisePurpose.getByLabel("Change reason")).toHaveAttribute("aria-invalid", "true");
    await expect(revisePurpose.getByLabel("Change reason")).toHaveAccessibleDescription("A change reason is required");
    await expect(revisePurpose.getByLabel("Purpose", { exact: true })).not.toHaveAttribute("aria-invalid");
    await expect(revisePurpose.getByLabel("Purpose", { exact: true })).toHaveValue(purpose);
    expect(workbenchPosts).toBe(0);
    owner.off("request", countWorkbenchPost);
    await revisePurpose.getByLabel("Change reason").fill("Clarify the target");
    await expect(revisePurpose.getByLabel("Change reason")).not.toHaveAttribute("aria-invalid");
    await expect(revisePurpose.getByLabel("Change reason")).not.toHaveAttribute("aria-describedby");
    await commit(owner, revisePurpose, "Revise purpose");
    // Opened again after the commit, the form starts from the new purpose without the earlier problems.
    revisePurpose = await form(owner, "Revise purpose");
    await expect(revisePurpose.locator('[aria-invalid="true"]')).toHaveCount(0);
    await expect(owner.getByText("Purpose v2", { exact: false })).toBeVisible();
    await expect(contextHeader(owner).getByText(/^Changed by tracer_owner at .* UTC: Clarify the target$/)).toBeVisible();

    const propose = await form(owner, "Propose invariant");
    await propose.getByLabel("Statement").fill("Keep source provenance");
    await propose.getByLabel("Source", { exact: true }).fill("Team charter");
    await propose.getByLabel("Applicability").fill("Every claim");
    await commit(owner, propose, "Propose invariant");
    const invariants = owner.getByRole("region", { name: "Invariants", exact: true });
    const invariantHistory = await openDisclosure(invariants, "Change history");
    const proposedVersion = invariantHistory.getByRole("listitem").filter({ has: owner.getByRole("heading", { name: "Version 1", exact: true }) });
    await expect(proposedVersion.getByText("Statement: Keep source provenance", { exact: true })).toBeVisible();
    await expect(proposedVersion.getByText("Source: Team charter", { exact: true })).toBeVisible();
    await expect(proposedVersion.getByText("Applicability: Every claim", { exact: true })).toBeVisible();
    await expect(proposedVersion.getByText(/^Changed by tracer_owner at .* UTC$/)).toBeVisible();
    await expect(proposedVersion.getByText(/^Reason:/)).toHaveCount(0);
    let reviseInvariant = await form(invariants, "Revise invariant");
    await reviseInvariant.getByLabel("Statement").fill("Keep exact version provenance");
    await reviseInvariant.getByLabel("Source", { exact: true }).fill("Team charter");
    await reviseInvariant.getByLabel("Applicability").fill("Every claim");
    await reviseInvariant.getByLabel("Change reason").fill("Versions matter");
    await commit(owner, reviseInvariant, "Revise invariant");
    await expect(invariants.getByText("Proposed", { exact: true })).toBeVisible();
    await openDisclosure(invariants, "Change history");
    await expect(invariantHistory.getByRole("listitem")).toHaveCount(2);
    const revisedVersion = invariantHistory.getByRole("listitem").filter({ has: owner.getByRole("heading", { name: "Version 2", exact: true }) });
    await expect(revisedVersion.getByText("Statement: Keep exact version provenance", { exact: true })).toBeVisible();
    await expect(revisedVersion.getByText("Reason: Versions matter", { exact: true })).toBeVisible();
    await expect(revisedVersion.getByText(/^Changed by tracer_owner at .* UTC$/)).toBeVisible();

    let registration = await form(owner, "Register material");
    await expectSharingSelection(registration, "Audience", initialPolicy);
    await registration.getByLabel("Material title").fill("Shared source");
    for (const [name, bytes, reason] of [
      ["bad.txt", Buffer.from("Text"), "Only .md, .pdf, .docx, .png, .jpg or .webp files are supported."],
      ["empty.md", Buffer.from(" \n"), "The Markdown file must not be empty."],
      ["binary.md", Buffer.from([0xff, 0xfe, 0x80]), "The file must be valid UTF-8."],
    ] as const) {
      await registration.getByLabel("Material file").setInputFiles({ name, mimeType: "text/markdown", buffer: bytes });
      // A refused file is the file control's own problem at once; no status line is drawn for it.
      await expect(registration.getByLabel("Material file")).toHaveAttribute("aria-invalid", "true");
      await expect(registration.getByLabel("Material file")).toHaveAccessibleDescription(reason);
      await expect(registration.getByLabel("Material title")).toHaveValue("Shared source");
      await expect(owner.getByRole("region", { name: "Materials", exact: true }).getByRole("article")).toHaveCount(0);
    }
    await registration.getByLabel("Material file").setInputFiles({ name: "shared.md", mimeType: "text/markdown", buffer: Buffer.from("# Shared original") });
    await expect(registration.getByText("# Shared original", { exact: true })).toBeVisible();
    await expect(registration.getByLabel("Material file")).not.toHaveAttribute("aria-invalid");
    // Exercise required-audience validation even when a persisted default exists.
    await registration.getByLabel("Audience").selectOption({ label: "Choose explicitly" });
    await expect(registration.getByLabel("Audience")).toHaveValue("");
    let materialPosts = 0;
    const countMaterialPost = (request: Request) => {
      if (request.method() === "POST" && request.url().includes("submit_workbench")) materialPosts++;
    };
    owner.on("request", countMaterialPost);
    await registration.getByRole("button", { name: "Register material", exact: true }).click();
    await expect(registration.getByRole("alert")).toHaveText("Not submitted: 1 field needs attention.");
    await expect(registration.getByLabel("Audience")).toHaveAttribute("aria-invalid", "true");
    await expect(registration.getByLabel("Audience")).toHaveAccessibleDescription("Choose who can access this material");
    await expect(registration.getByLabel("Material title")).toHaveValue("Shared source");
    owner.off("request", countMaterialPost);
    expect(materialPosts).toBe(0);
    await registration.getByLabel("Audience").selectOption({ label: "Topic members" });
    await commit(owner, registration, "Register material");
    // The success closes the form; reopened, it holds no problem.
    registration = await form(owner, "Register material");
    await expect(registration.locator('[aria-invalid="true"]')).toHaveCount(0);
    await expect(owner.getByRole("region", { name: "Materials", exact: true }).getByText("Original location: Unknown", { exact: true })).toBeVisible();
    await registration.getByLabel("Material title").fill(secretTitle);
    await registration.getByLabel("Material file").setInputFiles({ name: "private.md", mimeType: "text/markdown", buffer: Buffer.from(secretBody) });
    await expect(registration.getByText(secretBody, { exact: true })).toBeVisible();
    await registration.getByLabel("Audience").selectOption({ label: "Only me" });
    const privateResult = await commit(owner, registration, "Register material");
    registration = await form(owner, "Register material");
    const privateId = privateResult.target_id as string;
    expect(privateId).toBeTruthy();
    await registration.getByLabel("Material title").fill(`Unreferenced secret ${unique}`);
    await registration.getByLabel("Material file").setInputFiles({ name: "uncited.md", mimeType: "text/markdown", buffer: Buffer.from("Uncited private body") });
    await expect(registration.getByText("Uncited private body", { exact: true })).toBeVisible();
    await registration.getByLabel("Audience").selectOption({ label: "Only me" });
    const uncitedId = (await commit(owner, registration, "Register material")).target_id;

    const record = await form(owner, "Record claim");
    await record.getByLabel("Claim body").fill("The pilot is ready");
    await record.getByLabel("Contribution form").selectOption({ label: "Claim" });
    await record.getByLabel("Verification state").selectOption({ label: "Verified fact" });
    // Every problem is shown at once, nothing is sent, and the focus goes to the first problem on the screen.
    let claimPosts = 0;
    const countClaimPost = (request: Request) => {
      if (request.method() === "POST" && request.url().includes("submit_workbench")) claimPosts++;
    };
    owner.on("request", countClaimPost);
    await record.getByRole("button", { name: "Record claim", exact: true }).click();
    await expect(record.getByRole("alert")).toHaveText("Not submitted: 2 fields need attention.");
    await expect(record.getByLabel("Review result")).toHaveAttribute("aria-invalid", "true");
    await expect(record.getByLabel("Review result")).toHaveAccessibleDescription("A review result is required for a verified fact");
    await expect(record.getByRole("group", { name: "Readable evidence", exact: true })).toHaveAccessibleDescription("A verified fact requires readable evidence");
    await expect(record.getByLabel("Review result")).toBeFocused();
    await expect(record.getByLabel("Claim body")).toHaveValue("The pilot is ready");
    expect(claimPosts).toBe(0);
    owner.off("request", countClaimPost);
    await record.getByLabel("Review result").fill("Checked against shared source");
    await expect(record.getByLabel("Review result")).not.toHaveAttribute("aria-invalid");
    await expect(record.getByRole("alert")).toHaveText("Not submitted: 1 field needs attention.");
    await record.getByLabel("Shared source v1", { exact: true }).check();
    await expect(record.getByRole("alert")).toHaveCount(0);
    const fact = (await commit(owner, record, "Record claim")).target_id as string;
    // A recorded claim closes the form and clears it: the next one starts from empty fields.
    const conditionalForm = await form(owner, "Record claim");
    await conditionalForm.getByLabel("Claim body").fill("Capacity will hold");
    await conditionalForm.getByLabel("Contribution form").selectOption({ label: "Opinion" });
    await conditionalForm.getByLabel("Verification state").selectOption({ label: "Conditional assumption" });
    await conditionalForm.getByLabel("Confirmation condition").fill("Measure peak load");
    await conditionalForm.getByLabel(`${secretTitle} v1`, { exact: true }).check();
    await conditionalForm.getByLabel("Shared source v1", { exact: true }).check();
    const conditional = (await commit(owner, conditionalForm, "Record claim")).target_id as string;
    const premiseForm = await form(owner, "Record claim");
    await premiseForm.getByLabel("Claim body").fill("If demand doubles");
    await premiseForm.getByLabel("Contribution form").selectOption({ label: "Insight" });
    await premiseForm.getByLabel("Verification state").selectOption({ label: "If premise" });
    const premise = (await commit(owner, premiseForm, "Record claim")).target_id as string;
    const uncertaintyForm = await form(owner, "Record claim");
    await uncertaintyForm.getByLabel("Claim body").fill("Operating cost is unknown");
    await uncertaintyForm.getByLabel("Contribution form").selectOption({ label: "Insight" });
    await uncertaintyForm.getByLabel("Verification state").selectOption({ label: "Uncertainty" });
    const uncertainty = (await commit(owner, uncertaintyForm, "Record claim")).target_id as string;
    let relations = await form(owner, "Relate claims");
    await relations.getByRole("button", { name: "Relate claims", exact: true }).click();
    await expect(relations.getByRole("alert")).toHaveText("Not submitted: 3 fields need attention.");
    for (const name of ["From claim", "To claim"]) {
      await expect(relations.getByLabel(name)).toHaveAttribute("aria-invalid", "true");
      await expect(relations.getByLabel(name)).toHaveAccessibleDescription("Choose a claim.");
    }
    await expect(relations.getByLabel("Relation kind")).toHaveAttribute("aria-invalid", "true");
    await expect(relations.getByLabel("Relation kind")).toHaveAccessibleDescription("Choose a relation kind");
    for (const [from, kind, to] of [[fact, "Depends on", conditional], [fact, "Depends on", premise], [uncertainty, "Disputes", fact]]) {
      // A commit closes the form; opened again it starts empty, without the earlier problems.
      relations = await form(owner, "Relate claims");
      await relations.getByLabel("From claim").selectOption(recordAnchor("claim", from));
      await relations.getByLabel("Relation kind").selectOption({ label: kind });
      await relations.getByLabel("To claim").selectOption(recordAnchor("claim", to));
      await expect(relations.locator('[aria-invalid="true"]')).toHaveCount(0);
      await commit(owner, relations, "Relate claims");
    }
    // A relation that already exists passes the client's check and is the server's to refuse: its sentence is tied to the To claim.
    relations = await form(owner, "Relate claims");
    await relations.getByLabel("From claim").selectOption(recordAnchor("claim", uncertainty));
    await relations.getByLabel("Relation kind").selectOption({ label: "Disputes" });
    await relations.getByLabel("To claim").selectOption(recordAnchor("claim", fact));
    await relations.getByRole("button", { name: "Relate claims", exact: true }).click();
    await expect(relations.getByRole("alert")).toHaveText("Not committed: this claim relation already exists. Your inputs are retained.");
    await expect(relations.getByLabel("To claim")).toHaveAttribute("aria-invalid", "true");
    await expect(relations.getByLabel("To claim")).toHaveAccessibleDescription("this claim relation already exists");
    await expect(relations.getByLabel("To claim")).toBeFocused();
    await expect(relations.getByLabel("From claim")).toHaveValue(recordAnchor("claim", uncertainty));
    // The refused form stays open with its inputs; the empty and self-directed checks start from nothing chosen.
    for (const name of ["From claim", "Relation kind", "To claim"]) await relations.getByLabel(name).selectOption("");
    // Duplicate/self-directed relations must not be shown as committed.
    relations = await form(owner, "Relate claims");
    owner.on("request", countWorkbenchPost);
    await relations.getByRole("button", { name: "Relate claims", exact: true }).click();
    await expect(relations.getByRole("alert")).toBeVisible();
    await relations.getByLabel("From claim").selectOption(recordAnchor("claim", fact));
    await relations.getByLabel("To claim").selectOption(recordAnchor("claim", fact));
    await relations.getByRole("button", { name: "Relate claims", exact: true }).click();
    await expect(relations.getByRole("alert")).toBeVisible();
    await expect(relations.getByLabel("To claim")).toHaveAttribute("aria-invalid", "true");
    await expect(relations.getByLabel("To claim")).toHaveAccessibleDescription("a claim cannot relate to itself");
    expect(workbenchPosts).toBe(0);
    owner.off("request", countWorkbenchPost);

    await signIn(member, "tracer_observer", memberPassword, { defaultTimeout: null });
    await openEvidence(member, topic);
    const summary = contextSummary(member);
    await expect(summary).toContainText("unresolved");
    await expect(summary).toContainText("Conditional assumption");
    await expect(summary).toContainText("Measure peak load");
    await expect(summary).toContainText("if-premise");
    await expect(summary.getByText("1 cited evidence item(s) you cannot access — a limit of independent review, not a rebuttal", { exact: true })).toBeVisible();
    await expect(member.locator(`#${recordAnchor("claim", conditional)}`).getByText("1 cited evidence item(s) you cannot access — a limit of independent review, not a rebuttal", { exact: true })).toBeVisible();
    await expect(contextHeader(member).getByText(/^Changed by tracer_owner at .* UTC: Clarify the target$/)).toBeVisible();
    const memberInvariantHistory = await openDisclosure(member.getByRole("region", { name: "Invariants", exact: true }), "Change history");
    await expect(memberInvariantHistory.getByRole("listitem")).toHaveCount(2);
    const memberRevision = memberInvariantHistory.getByRole("listitem").filter({ has: member.getByRole("heading", { name: "Version 2", exact: true }) });
    await expect(memberRevision.getByText("Reason: Versions matter", { exact: true })).toBeVisible();
    await expect(memberRevision.getByText(/^Changed by tracer_owner at .* UTC$/)).toBeVisible();
    await expect(member.getByRole("region", { name: "Claims", exact: true })).toContainText("Not adopted as true");
    for (const text of ["Verified fact", "Conditional assumption", "If premise", "Uncertainty"]) {
      await expect(member.getByRole("region", { name: "Claims", exact: true })).toContainText(text);
    }
    for (const surface of [await member.content(), await member.locator("body").ariaSnapshot(), await member.title()]) {
      for (const secret of [secretTitle, secretBody, privateId, recordTail(privateId), uncitedId, recordTail(uncitedId), `Unreferenced secret ${unique}`, "Uncited private body"]) expect(surface).not.toContain(secret);
    }
    const materialRegion = member.getByRole("region", { name: "Materials", exact: true });
    await materialAction(materialRegion, "Open material", { title: "Shared source" }).click();
    await expect(materialRegion.getByText("# Shared original", { exact: true })).toBeVisible();
    const relationText = await member.getByRole("region", { name: "Directed relations", exact: true }).innerText();
    const draft = await form(member, "Record claim");
    await draft.getByLabel("Claim body").fill("Unsubmitted exploration draft");
    await draft.getByLabel("Shared source v1", { exact: true }).check();
    const draftMaterial = await form(member, "Register material");
    await draftMaterial.getByLabel("Material title").fill("Unsubmitted material");
    await draftMaterial.getByLabel("Material file").setInputFiles({ name: "draft.md", mimeType: "text/markdown", buffer: Buffer.from("# Preserved file preview") });
    await expect(draftMaterial.getByText("# Preserved file preview", { exact: true })).toBeVisible();
    await draftMaterial.getByLabel("Audience").selectOption({ label: "Only me" });
    let viewWrites = 0;
    const countViewWrite = (request: Request) => {
      if (request.method() === "POST" && request.url().includes("submit_workbench")) viewWrites++;
    };
    member.on("request", countViewWrite);
    await member.getByRole("button", { name: "Official view", exact: true }).click();
    await expect(member.getByRole("heading", { name: "No official content yet" })).toBeVisible();
    await expect(member.getByText("Officialization requires decision consent in the Decision area. Switching views does not publish or commit content.", { exact: true })).toBeVisible();
    await expect(member.getByRole("button", { name: "Official view", exact: true })).toHaveAttribute("aria-pressed", "true");
    await expect(member.getByRole("region", { name: "Claims", exact: true })).toHaveCount(0);
    await expect(member.getByRole("form", { name: "Record claim", exact: true })).toHaveCount(0);
    await member.getByRole("button", { name: "Exploration view", exact: true }).click();
    expect(await member.getByRole("region", { name: "Directed relations", exact: true }).innerText()).toBe(relationText);
    await expect(draft.getByLabel("Claim body")).toHaveValue("Unsubmitted exploration draft");
    await expect(draft.getByLabel("Shared source v1", { exact: true })).toBeChecked();
    await expect(draftMaterial.getByLabel("Material title")).toHaveValue("Unsubmitted material");
    await expect(draftMaterial.getByLabel("Audience")).toHaveValue("Only me");
    await expect(draftMaterial.getByText("# Preserved file preview", { exact: true })).toBeVisible();
    expect(await draftMaterial.getByLabel("Material file").evaluate((element: HTMLInputElement) => element.files?.[0]?.name)).toBe("draft.md");
    await expect(materialRegion.getByText("# Shared original", { exact: true })).toBeVisible();
    await materialAction(materialRegion, "Close material", { title: "Shared source" }).click();
    member.off("request", countViewWrite);
    expect(viewWrites).toBe(0);

    // Open the draft before the notification; its captured baseline must stay stale.
    const staleReviewArticle = member.locator(`#${recordAnchor("claim", conditional)}`);
    const staleReview = await form(staleReviewArticle, "Review claim");
    await expect(staleReview.getByLabel("Shared source v1", { exact: true })).toBeChecked();
    await staleReview.getByLabel("Verification state").selectOption({ label: "Uncertainty" });
    await staleReview.getByLabel("Review result").fill("Stale review draft");
    // Review appends history and retains the previous verification state.
    const review = await form(owner.locator(`#${recordAnchor("claim", conditional)}`), "Review claim");
    await expect(review.getByLabel(`${secretTitle} v1`, { exact: true })).toBeChecked();
    await expect(review.getByLabel("Shared source v1", { exact: true })).toBeChecked();
    await review.getByLabel("Verification state").selectOption({ label: "Verified fact" });
    await review.getByLabel("Review result").fill("Peak load measured");
    await commit(owner, review, "Review claim");
    await expect(owner.locator(`#${recordAnchor("claim", conditional)}`).getByRole("link", { name: `${secretTitle} v1`, exact: true })).toBeVisible();
    await expect(owner.locator(`#${recordAnchor("claim", conditional)}`).getByRole("link", { name: "Shared source v1", exact: true })).toBeVisible();
    // Opened again, the review starts from the citations the commit kept.
    const reviewAgain = await form(owner.locator(`#${recordAnchor("claim", conditional)}`), "Review claim");
    await expect(reviewAgain.getByLabel(`${secretTitle} v1`, { exact: true })).toBeChecked();
    await expect(reviewAgain.getByLabel("Shared source v1", { exact: true })).toBeChecked();
    await owner.locator(`#${recordAnchor("claim", conditional)}`).getByText("Review history", { exact: true }).click();
    await expect(owner.locator(`#${recordAnchor("claim", conditional)}`)).toContainText("Conditional assumption → Verified fact");
    await expect(owner.locator(`#${recordAnchor("claim", conditional)}`)).toContainText("Peak load measured");
    const ifReview = await form(owner.locator(`#${recordAnchor("claim", premise)}`), "Review claim");
    await ifReview.getByLabel("Verification state").selectOption({ label: "Verified fact" });
    await ifReview.getByLabel("Shared source v1", { exact: true }).check();
    await ifReview.getByLabel("Review result").fill("Cannot adopt hypothetical premise");
    await ifReview.getByRole("button", { name: "Review claim", exact: true }).click();
    await expect(ifReview.getByRole("alert")).toBeVisible();
    await expect(ifReview.getByLabel("Review result")).toHaveValue("Cannot adopt hypothetical premise");

    // A claim recorded without a condition can acquire one during review.
    const uncertainArticle = owner.locator(`#${recordAnchor("claim", uncertainty)}`);
    const conditionReview = await form(uncertainArticle, "Review claim");
    await conditionReview.getByLabel("Verification state").selectOption({ label: "Conditional assumption" });
    await conditionReview.getByLabel("Review result").fill("Needs a cost measurement");
    await conditionReview.getByRole("button", { name: "Review claim", exact: true }).click();
    await expect(conditionReview.getByRole("alert")).toBeVisible();
    await expect(conditionReview.getByLabel("Confirmation condition")).toHaveAttribute("aria-invalid", "true");
    await expect(conditionReview.getByLabel("Confirmation condition")).toHaveAccessibleDescription("conditional assumptions require a confirmation condition");
    await expect(conditionReview.getByLabel("Review result")).toHaveValue("Needs a cost measurement");
    await conditionReview.getByLabel("Confirmation condition").fill("Measure monthly operating cost");
    await commit(owner, conditionReview, "Review claim");
    await expect(uncertainArticle.locator(":scope > p").filter({ hasText: /^Condition: Measure monthly operating cost$/ })).toBeVisible();
    // Opened again after the commit, the review starts empty: the state is chosen again with the new condition.
    const secondConditionReview = await form(uncertainArticle, "Review claim");
    await secondConditionReview.getByLabel("Verification state").selectOption({ label: "Conditional assumption" });
    await secondConditionReview.getByLabel("Confirmation condition").fill("Measure annual operating cost");
    await secondConditionReview.getByLabel("Review result").fill("Use the full operating year");
    await commit(owner, secondConditionReview, "Review claim");
    await expect(uncertainArticle.locator(":scope > p").filter({ hasText: /^Condition: Measure annual operating cost$/ })).toBeVisible();
    const uncertainHistory = disclosure(uncertainArticle, "Review history");
    await summaryOf(uncertainHistory).click();
    await expect(uncertainHistory.getByText("Condition: Measure monthly operating cost", { exact: true })).toBeVisible();

    await staleReview.getByRole("button", { name: "Review claim", exact: true }).click();
    await expect(staleReview.getByRole("alert")).toContainText("changed since you loaded it; reload to compare");
    await expect(staleReview.getByLabel("Review result")).toHaveValue("Stale review draft");

    // Jimin starts a purpose draft on v2, before Junho commits v3.
    const stalePurpose = await form(member, "Revise purpose");
    await stalePurpose.getByLabel("Purpose", { exact: true }).fill("Stale purpose draft");
    await stalePurpose.getByLabel("Change reason").fill("My intended change");
    revisePurpose = await form(owner, "Revise purpose");
    await revisePurpose.getByLabel("Purpose", { exact: true }).fill("Owner's newer scope");
    await revisePurpose.getByLabel("Change reason").fill("Refine scope again");
    await commit(owner, revisePurpose, "Revise purpose");
    await expect(contextHeader(owner).getByText("Purpose: Owner's newer scope", { exact: true })).toBeVisible();

    // An unrelated Jimin commit refreshes the workbench but must not rebase that draft.
    const memberInvariant = await form(member, "Propose invariant");
    await memberInvariant.getByLabel("Statement").fill("Preserve purpose drafts across refresh");
    await memberInvariant.getByLabel("Source", { exact: true }).fill("Team workflow");
    await memberInvariant.getByLabel("Applicability").fill("Concurrent edits");
    await commit(member, memberInvariant, "Propose invariant");
    const memberHeader = contextHeader(member);
    await expect(memberHeader.getByText("Purpose: Owner's newer scope", { exact: true })).toBeVisible();
    await expect(memberHeader.getByText(/^Purpose v3 · Topic v\d+$/)).toBeVisible();
    await expect(stalePurpose.getByLabel("Purpose", { exact: true })).toHaveValue("Stale purpose draft");
    await expect(stalePurpose.getByLabel("Change reason")).toHaveValue("My intended change");
    await stalePurpose.getByRole("button", { name: "Revise purpose", exact: true }).click();
    await expect(stalePurpose.getByRole("alert")).toContainText("changed since you loaded it; reload to compare");
    await expect(stalePurpose.getByLabel("Purpose", { exact: true })).toHaveValue("Stale purpose draft");
    await expect(stalePurpose.getByLabel("Change reason")).toHaveValue("My intended change");
    await expect(memberHeader.getByText("Purpose: Owner's newer scope", { exact: true })).toBeVisible();
    // A field rejection while conflicted is cleared by explicit reload, too.
    await stalePurpose.getByLabel("Change reason").fill("");
    await stalePurpose.getByRole("button", { name: "Revise purpose", exact: true }).click();
    await expect(stalePurpose.getByLabel("Change reason")).toHaveAttribute("aria-invalid", "true");
    await reloadWorkbench(member);
    await expect(stalePurpose.locator('[aria-invalid="true"]')).toHaveCount(0);
    await expect(stalePurpose.getByLabel("Change reason")).not.toHaveAttribute("aria-describedby");

    const originalInvariantId = await member.getByRole("region", { name: "Invariants", exact: true }).getByRole("listitem").filter({ has: member.getByText("Keep exact version provenance", { exact: true }) }).getAttribute("id");
    const memberOriginalInvariant = member.locator(`#${originalInvariantId}`);
    const staleInvariant = await form(memberOriginalInvariant, "Revise invariant");
    await staleInvariant.getByLabel("Statement").fill("Stale invariant draft");
    await staleInvariant.getByLabel("Source", { exact: true }).fill("Member charter");
    await staleInvariant.getByLabel("Applicability").fill("All evidence");
    await staleInvariant.getByLabel("Change reason").fill("My provenance change");
    reviseInvariant = await form(owner.locator(`#${originalInvariantId}`), "Revise invariant");
    await reviseInvariant.getByLabel("Statement").fill("Keep every exact source version");
    await reviseInvariant.getByLabel("Change reason").fill("Clarify provenance again");
    await commit(owner, reviseInvariant, "Revise invariant");
    await expect(invariants.getByText("Keep every exact source version", { exact: true })).toBeVisible();
    await staleInvariant.getByRole("button", { name: "Revise invariant", exact: true }).click();
    await expect(staleInvariant.getByRole("alert")).toContainText("changed since you loaded it; reload to compare");
    await expect(staleInvariant.getByLabel("Statement")).toHaveValue("Stale invariant draft");
    await expect(staleInvariant.getByLabel("Source", { exact: true })).toHaveValue("Member charter");

    // Lose a response after the server commits, then retry the exact logical request.
    let retryForm = await form(owner, "Propose invariant");
    await retryForm.getByLabel("Statement").fill("Response-loss invariant");
    await retryForm.getByLabel("Source", { exact: true }).fill("Test");
    await retryForm.getByLabel("Applicability").fill("Retry");
    let originalBody: string | null = null;
    await owner.route("**/*submit_workbench*", async route => {
      originalBody = route.request().postData();
      await route.fetch();
      await route.abort("failed");
    }, { times: 1 });
    await retryForm.getByRole("button", { name: "Propose invariant", exact: true }).click();
    await expect(retryForm.getByRole("alert")).toBeVisible();
    await owner.getByRole("button", { name: "Official view", exact: true }).click();
    await expect(owner.getByRole("heading", { name: "No official content yet" })).toBeVisible();
    await owner.getByRole("button", { name: "Exploration view", exact: true }).click();
    await expect(retryForm.getByLabel("Statement")).toHaveValue("Response-loss invariant");
    const retriedRequest = owner.waitForRequest(request => request.method() === "POST" && request.url().includes("submit_workbench"));
    await commit(owner, retryForm, "Propose invariant");
    expect((await retriedRequest).postData()).toBe(originalBody);
    await expect(owner.getByRole("region", { name: "Invariants", exact: true }).getByText("Response-loss invariant", { exact: true })).toHaveCount(1);
    // A committed purpose response can be lost while its original draft version stays pinned.
    revisePurpose = await form(owner, "Revise purpose");
    await revisePurpose.getByLabel("Purpose", { exact: true }).fill("Purpose confirmed after response loss");
    await revisePurpose.getByLabel("Change reason").fill("Retry must not revise twice");
    let lostPurposeBody: string | null = null;
    await owner.route("**/*submit_workbench*", async route => {
      lostPurposeBody = route.request().postData();
      const response = await route.fetch();
      expect(response.ok()).toBe(true);
      await route.abort("failed");
    }, { times: 1 });
    await revisePurpose.getByRole("button", { name: "Revise purpose", exact: true }).click();
    await expect(revisePurpose.getByRole("alert")).toContainText("Outcome unknown:");
    expect(lostPurposeBody).not.toBeNull();

    // A different form's commit performs a real refresh, unlike a view-only round trip.
    retryForm = await form(owner, "Propose invariant");
    await retryForm.getByLabel("Statement").fill("Refresh after lost purpose response");
    await retryForm.getByLabel("Source", { exact: true }).fill("Test");
    await retryForm.getByLabel("Applicability").fill("Retry");
    await commit(owner, retryForm, "Propose invariant");
    const ownerHeader = contextHeader(owner);
    await expect(ownerHeader.getByText(/^Purpose v4 · Topic v\d+$/)).toBeVisible();
    await expect(ownerHeader.getByText("Purpose: Purpose confirmed after response loss", { exact: true })).toBeVisible();
    await expect(ownerHeader.getByText(/^Changed by tracer_owner at .* UTC: Retry must not revise twice$/)).toBeVisible();
    await expect(revisePurpose.getByLabel("Purpose", { exact: true })).toHaveValue("Purpose confirmed after response loss");
    await expect(revisePurpose.getByLabel("Change reason")).toHaveValue("Retry must not revise twice");
    const purposeRetry = owner.waitForRequest(request => request.method() === "POST" && request.url().includes("submit_workbench"));
    await commit(owner, revisePurpose, "Revise purpose");
    expect((await purposeRetry).postData()).toBe(lostPurposeBody);
    await expect(ownerHeader.getByText(/^Purpose v4 · Topic v\d+$/)).toBeVisible();

    // Existing S-03 remains independent and available beside S-02, from the context header.
    await openPrivatePanel(owner);
    await expect(owner.getByRole("heading", { name: "Private AI facilitation", exact: true })).toBeVisible();
    // No session yet: the panel offers to open one in its private tools.
    await openPrivateTools(owner);
    await expect(privatePanel(owner).getByRole("button", { name: "Open private session", exact: true })).toBeVisible();
    await openTopic(member, deniedTopic, null);
    await expect(member.getByRole("heading", { name: "Topic unavailable", exact: true })).toBeVisible();
    const deniedText = await member.locator("body").innerText();
    const deniedAria = await member.locator("body").ariaSnapshot();
    await openTopic(member, randomUUID(), null);
    await expect(member.getByRole("heading", { name: "Topic unavailable", exact: true })).toBeVisible();
    expect(await member.locator("body").innerText()).toBe(deniedText);
    expect(await member.locator("body").ariaSnapshot()).toBe(deniedAria);
  } finally {
    await ownerContext.close(); await memberContext.close();
    rmSync(directory, { recursive: true, force: true });
  }
});

/** One line of a profile's current values: the section's own paragraphs, never the change history's copies of the same text. */
const currentProfile = (profile: Locator, text: string) =>
  profile.locator(":scope > p").filter({ hasText: new RegExp(`^${text.replace(/[.*+?^${}()|[\]\\]/g, "\\$&")}$`) });

test("S-02 shares requirements, constraints, desired outputs and the product owner as versioned context; only the owner reassigns, only to a member", async ({ browser }) => {
  const directory = mkdtempSync(join(tmpdir(), "ideapot-profile-"));
  const unique = randomUUID();
  const ownerContext = await browser.newContext();
  const memberContext = await browser.newContext();
  try {
    const fixture = JSON.parse(readFileSync(join(__dirname, "fixtures", "tracer.json"), "utf8"));
    const key = `profile-${unique}`;
    fixture.topics[0] = { key, owner: "tracer_owner", title: `Profile ${unique}`, purpose: "Initial scope", members: ["tracer_observer"], related: [] };
    fixture.data_processing.approved_topics = [key];
    const fixturePath = join(directory, "fixture.json");
    writeFileSync(fixturePath, JSON.stringify(fixture));
    const seeded = JSON.parse(execFileSync(cli, ["seed", "--fixture", fixturePath, "--json"], { encoding: "utf8", env: process.env, stdio: ["ignore", "pipe", "pipe"] }));
    const topic = seeded.topics.find((t: { key: string }) => t.key === key).topic_id;
    const owner = await ownerContext.newPage();
    const member = await memberContext.newPage();
    await signIn(owner, "tracer_owner", ownerPassword, { defaultTimeout: null });
    await openEvidence(owner, topic);
    const ownerProfile = owner.getByRole("region", { name: "Topic profile", exact: true });
    // Nothing is stated yet; the topic's creator is the first product owner.
    await expect(currentProfile(ownerProfile, "Requirements: Not stated")).toBeVisible();
    await expect(currentProfile(ownerProfile, "Product owner: tracer_owner")).toBeVisible();

    // All four values are changed with a reason; naming someone who is not a member is refused where the name is typed.
    const requirements = `Ship the pilot by March ${unique}`;
    const constraints = `No new vendors ${unique}`;
    const outputs = `PRD and rollout plan ${unique}`;
    const revision = await form(ownerProfile, "Revise profile");
    await revision.getByLabel("Requirements", { exact: true }).fill(requirements);
    await revision.getByLabel("Constraints", { exact: true }).fill(constraints);
    await revision.getByLabel("Desired outputs", { exact: true }).fill(outputs);
    await revision.getByLabel("Product owner", { exact: true }).fill("nobody_here");
    await revision.getByLabel("Change reason", { exact: true }).fill("Kick-off decisions");
    await revision.getByRole("button", { name: "Revise profile", exact: true }).click();
    await expect(revision.getByLabel("Product owner", { exact: true })).toHaveAttribute("aria-invalid", "true");
    await expect(revision.getByLabel("Product owner", { exact: true })).toHaveAccessibleDescription("The product owner must be a current topic member");
    await expect(currentProfile(ownerProfile, "Requirements: Not stated")).toBeVisible();
    await revision.getByLabel("Product owner", { exact: true }).fill("tracer_owner");
    await commit(owner, revision, "Revise profile");
    await expect(currentProfile(ownerProfile, `Requirements: ${requirements}`)).toBeVisible();
    await expect(currentProfile(ownerProfile, `Constraints: ${constraints}`)).toBeVisible();
    await expect(currentProfile(ownerProfile, `Desired outputs: ${outputs}`)).toBeVisible();
    await expect(currentProfile(ownerProfile, "Product owner: tracer_owner")).toBeVisible();
    await expect(currentProfile(ownerProfile, "Profile v1")).toBeVisible();

    // Another member reads the new values and the change record.
    await signIn(member, "tracer_observer", memberPassword, { defaultTimeout: null });
    await openEvidence(member, topic);
    const memberProfile = member.getByRole("region", { name: "Topic profile", exact: true });
    await expect(currentProfile(memberProfile, `Requirements: ${requirements}`)).toBeVisible();
    await expect(currentProfile(memberProfile, `Constraints: ${constraints}`)).toBeVisible();
    await expect(currentProfile(memberProfile, `Desired outputs: ${outputs}`)).toBeVisible();
    await expect(currentProfile(memberProfile, "Product owner: tracer_owner")).toBeVisible();
    const memberHistory = await openDisclosure(memberProfile, "Change history");
    await expect(memberHistory.getByRole("listitem")).toHaveCount(1);
    await expect(memberHistory.getByText("Reason: Kick-off decisions", { exact: true })).toBeVisible();
    await expect(memberHistory.getByText(/^Changed by tracer_owner at .* UTC$/)).toBeVisible();

    // A member who is not the product owner cannot take the ownership.
    const takeOver = await form(memberProfile, "Revise profile");
    await takeOver.getByLabel("Product owner", { exact: true }).fill("tracer_observer");
    await takeOver.getByLabel("Change reason", { exact: true }).fill("I will lead");
    await takeOver.getByRole("button", { name: "Revise profile", exact: true }).click();
    await expect(takeOver.getByLabel("Product owner", { exact: true })).toHaveAttribute("aria-invalid", "true");
    await expect(takeOver.getByLabel("Product owner", { exact: true })).toHaveAccessibleDescription("Only the current product owner can reassign the product owner");
    await expect(currentProfile(memberProfile, "Product owner: tracer_owner")).toBeVisible();

    // The same member may change the texts; the owner stays.
    await openEvidence(member, topic);
    const edit = await form(memberProfile, "Revise profile");
    await edit.getByLabel("Constraints", { exact: true }).fill(`Budget capped ${unique}`);
    await edit.getByLabel("Change reason", { exact: true }).fill("Finance input");
    await commit(member, edit, "Revise profile");
    await expect(currentProfile(memberProfile, `Constraints: Budget capped ${unique}`)).toBeVisible();
    await expect(currentProfile(memberProfile, "Product owner: tracer_owner")).toBeVisible();

    // The owner reloads, reads the member's change, and hands the ownership to a member.
    await reloadWorkbench(owner);
    await expect(currentProfile(ownerProfile, `Constraints: Budget capped ${unique}`)).toBeVisible();
    await expect(currentProfile(ownerProfile, "Profile v2")).toBeVisible();
    const handOver = await form(ownerProfile, "Revise profile");
    await handOver.getByLabel("Product owner", { exact: true }).fill("tracer_observer");
    await handOver.getByLabel("Change reason", { exact: true }).fill("Jimin leads the pilot");
    await commit(owner, handOver, "Revise profile");
    await expect(currentProfile(ownerProfile, "Product owner: tracer_observer")).toBeVisible();
    const ownerHistory = await openDisclosure(ownerProfile, "Change history");
    await expect(ownerHistory.getByRole("listitem")).toHaveCount(3);

    // Reassignment changes no access: the former owner still reads, and the new owner sees it on reload.
    await reloadWorkbench(member);
    await expect(currentProfile(memberProfile, "Product owner: tracer_observer")).toBeVisible();
    await reloadWorkbench(owner);
    await expect(currentProfile(ownerProfile, "Product owner: tracer_observer")).toBeVisible();
  } finally {
    await ownerContext.close(); await memberContext.close();
    rmSync(directory, { recursive: true, force: true });
  }
});
