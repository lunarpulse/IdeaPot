import { execFileSync } from "node:child_process";
import { mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { randomUUID } from "node:crypto";
import { expect, test } from "@playwright/test";
import type { Page, Locator, Request } from "@playwright/test";
import { expectSharingSelection, getPolicy } from "./sharing-policy";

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
    await signIn(owner, "tracer_owner", ownerPassword);
    await owner.goto(`/topic/${topic}`);
    await ready(owner);
    await expect(owner.getByRole("heading", { name: title, exact: true })).toBeVisible();
    await expect(owner.getByText("tracer_observer: Product decisions", { exact: true })).toBeVisible();
    await expect(owner.getByText(/^Read at .* UTC$/)).toBeVisible();

    const revisePurpose = await form(owner, "Revise purpose");
    await revisePurpose.getByLabel("Purpose", { exact: true }).fill(purpose);
    await revisePurpose.getByRole("button", { name: "Revise purpose", exact: true }).click();
    await expect(revisePurpose.getByRole("alert")).toHaveText("Not committed: A change reason is required. Your inputs are retained.");
    await expect(revisePurpose.getByLabel("Change reason")).toHaveAttribute("aria-invalid", "true");
    await expect(revisePurpose.getByLabel("Change reason")).toHaveAccessibleDescription("A change reason is required");
    await expect(revisePurpose.getByLabel("Purpose", { exact: true })).not.toHaveAttribute("aria-invalid");
    await expect(revisePurpose.getByLabel("Purpose", { exact: true })).toHaveValue(purpose);
    await revisePurpose.getByLabel("Change reason").fill("Clarify the target");
    await expect(revisePurpose.getByLabel("Change reason")).not.toHaveAttribute("aria-invalid");
    await expect(revisePurpose.getByLabel("Change reason")).not.toHaveAttribute("aria-describedby");
    await commit(owner, revisePurpose, "Revise purpose");
    await expect(revisePurpose.locator('[aria-invalid="true"]')).toHaveCount(0);
    await expect(owner.getByText("Purpose v2", { exact: false })).toBeVisible();
    await expect(owner.locator('[data-component="topic-workbench"] header').getByText(/^Changed by tracer_owner at .* UTC: Clarify the target$/)).toBeVisible();

    const propose = await form(owner, "Propose invariant");
    await propose.getByLabel("Statement").fill("Keep source provenance");
    await propose.getByLabel("Source", { exact: true }).fill("Team charter");
    await propose.getByLabel("Applicability").fill("Every claim");
    await commit(owner, propose, "Propose invariant");
    const invariants = owner.getByRole("region", { name: "Invariants", exact: true });
    const invariantHistory = invariants.getByRole("region", { name: "Change history", exact: true });
    const proposedVersion = invariantHistory.getByRole("listitem").filter({ has: owner.getByRole("heading", { name: "Version 1", exact: true }) });
    await expect(proposedVersion.getByText("Statement: Keep source provenance", { exact: true })).toBeVisible();
    await expect(proposedVersion.getByText("Source: Team charter", { exact: true })).toBeVisible();
    await expect(proposedVersion.getByText("Applicability: Every claim", { exact: true })).toBeVisible();
    await expect(proposedVersion.getByText(/^Changed by tracer_owner at .* UTC$/)).toBeVisible();
    await expect(proposedVersion.getByText(/^Reason:/)).toHaveCount(0);
    const reviseInvariant = invariants.getByRole("form", { name: "Revise invariant", exact: true });
    await invariants.locator("summary").filter({ hasText: /^Revise invariant$/ }).click();
    await reviseInvariant.getByLabel("Statement").fill("Keep exact version provenance");
    await reviseInvariant.getByLabel("Source", { exact: true }).fill("Team charter");
    await reviseInvariant.getByLabel("Applicability").fill("Every claim");
    await reviseInvariant.getByLabel("Change reason").fill("Versions matter");
    await commit(owner, reviseInvariant, "Revise invariant");
    await expect(invariants.getByText("Proposed", { exact: true })).toBeVisible();
    await expect(invariantHistory.getByRole("listitem")).toHaveCount(2);
    const revisedVersion = invariantHistory.getByRole("listitem").filter({ has: owner.getByRole("heading", { name: "Version 2", exact: true }) });
    await expect(revisedVersion.getByText("Statement: Keep exact version provenance", { exact: true })).toBeVisible();
    await expect(revisedVersion.getByText("Reason: Versions matter", { exact: true })).toBeVisible();
    await expect(revisedVersion.getByText(/^Changed by tracer_owner at .* UTC$/)).toBeVisible();

    const registration = await form(owner, "Register material");
    await expectSharingSelection(registration, "Audience", initialPolicy);
    await registration.getByLabel("Material title").fill("Shared source");
    for (const [name, bytes, reason] of [
      ["bad.txt", Buffer.from("Text"), "Only .md, .pdf, .docx, .png, .jpg or .webp files are supported."],
      ["empty.md", Buffer.from(" \n"), "The Markdown file must not be empty."],
      ["binary.md", Buffer.from([0xff, 0xfe, 0x80]), "The file must be valid UTF-8."],
    ] as const) {
      await registration.getByLabel("Material file").setInputFiles({ name, mimeType: "text/markdown", buffer: bytes });
      await expect(registration.getByRole("alert")).toHaveText(reason);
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
    await registration.getByRole("button", { name: "Register material", exact: true }).click();
    await expect(registration.getByRole("alert")).toBeVisible();
    await expect(registration.getByLabel("Audience")).toHaveAttribute("aria-invalid", "true");
    await expect(registration.getByLabel("Audience")).toHaveAccessibleDescription("Choose who can access this material");
    await expect(registration.getByLabel("Material title")).toHaveValue("Shared source");
    await registration.getByLabel("Audience").selectOption({ label: "Topic members" });
    await commit(owner, registration, "Register material");
    await expect(registration.locator('[aria-invalid="true"]')).toHaveCount(0);
    await expect(owner.getByRole("region", { name: "Materials", exact: true }).getByText("Original location: Unknown", { exact: true })).toBeVisible();
    await registration.getByLabel("Material title").fill(secretTitle);
    await registration.getByLabel("Material file").setInputFiles({ name: "private.md", mimeType: "text/markdown", buffer: Buffer.from(secretBody) });
    await expect(registration.getByText(secretBody, { exact: true })).toBeVisible();
    await registration.getByLabel("Audience").selectOption({ label: "Only me" });
    const privateResult = await commit(owner, registration, "Register material");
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
    await record.getByRole("button", { name: "Record claim", exact: true }).click();
    await expect(record.getByRole("alert")).toBeVisible();
    await expect(record.getByLabel("Review result")).toHaveAttribute("aria-invalid", "true");
    await expect(record.getByLabel("Review result")).toHaveAccessibleDescription("A review result is required for a verified fact");
    await expect(record.getByLabel("Claim body")).toHaveValue("The pilot is ready");
    await record.getByLabel("Review result").fill("Checked against shared source");
    await record.getByRole("button", { name: "Record claim", exact: true }).click();
    await expect(record.getByRole("alert")).toHaveText("Not committed: verified facts require at least one readable evidence item. Your inputs are retained.");
    await expect(record.getByRole("group", { name: "Readable evidence", exact: true })).toHaveAccessibleDescription("verified facts require at least one readable evidence item");
    await record.getByLabel("Shared source v1", { exact: true }).check();
    const fact = (await commit(owner, record, "Record claim")).target_id as string;
    await record.getByLabel("Shared source v1", { exact: true }).uncheck();
    await record.getByLabel("Review result").fill("");
    await record.getByLabel("Claim body").fill("Capacity will hold");
    await record.getByLabel("Contribution form").selectOption({ label: "Opinion" });
    await record.getByLabel("Verification state").selectOption({ label: "Conditional assumption" });
    await record.getByLabel("Confirmation condition").fill("Measure peak load");
    await record.getByLabel(`${secretTitle} v1`, { exact: true }).check();
    await record.getByLabel("Shared source v1", { exact: true }).check();
    const conditional = (await commit(owner, record, "Record claim")).target_id as string;
    await record.getByLabel(`${secretTitle} v1`, { exact: true }).uncheck();
    await record.getByLabel("Shared source v1", { exact: true }).uncheck();
    await record.getByLabel("Claim body").fill("If demand doubles");
    await record.getByLabel("Contribution form").selectOption({ label: "Insight" });
    await record.getByLabel("Verification state").selectOption({ label: "If premise" });
    await record.getByLabel("Confirmation condition").fill("");
    const premise = (await commit(owner, record, "Record claim")).target_id as string;
    await record.getByLabel("Claim body").fill("Operating cost is unknown");
    await record.getByLabel("Verification state").selectOption({ label: "Uncertainty" });
    const uncertainty = (await commit(owner, record, "Record claim")).target_id as string;
    const relations = await form(owner, "Relate claims");
    await relations.getByRole("button", { name: "Relate claims", exact: true }).click();
    await expect(relations.getByRole("alert")).toHaveText("Choose both claims.");
    for (const name of ["From claim", "To claim"]) {
      await expect(relations.getByLabel(name)).toHaveAttribute("aria-invalid", "true");
      await expect(relations.getByLabel(name)).toHaveAccessibleDescription("Choose a claim.");
    }
    for (const [from, kind, to] of [[fact, "Depends on", conditional], [fact, "Depends on", premise], [uncertainty, "Disputes", fact]]) {
      await relations.getByLabel("From claim").selectOption(from);
      await relations.getByLabel("Relation kind").selectOption({ label: kind });
      await relations.getByLabel("To claim").selectOption(to);
      await commit(owner, relations, "Relate claims");
      await expect(relations.locator('[aria-invalid="true"]')).toHaveCount(0);
    }
    // Duplicate/self-directed relations must not be shown as committed.
    await relations.getByRole("button", { name: "Relate claims", exact: true }).click();
    await expect(relations.getByRole("alert")).toBeVisible();
    await relations.getByLabel("From claim").selectOption(fact);
    await relations.getByLabel("To claim").selectOption(fact);
    await relations.getByRole("button", { name: "Relate claims", exact: true }).click();
    await expect(relations.getByRole("alert")).toBeVisible();

    await signIn(member, "tracer_observer", memberPassword);
    await member.goto(`/topic/${topic}`);
    await ready(member);
    const summary = member.getByRole("region", { name: "Core summary", exact: true });
    await expect(summary).toContainText("unresolved");
    await expect(summary).toContainText("Conditional assumption");
    await expect(summary).toContainText("Measure peak load");
    await expect(summary).toContainText("if-premise");
    await expect(summary.getByText("1 cited evidence item(s) you cannot access — a limit of independent review, not a rebuttal", { exact: true })).toBeVisible();
    await expect(member.locator(`#claim-${conditional}`).getByText("1 cited evidence item(s) you cannot access — a limit of independent review, not a rebuttal", { exact: true })).toBeVisible();
    await expect(member.locator('[data-component="topic-workbench"] header').getByText(/^Changed by tracer_owner at .* UTC: Clarify the target$/)).toBeVisible();
    const memberInvariantHistory = member.getByRole("region", { name: "Invariants", exact: true }).getByRole("region", { name: "Change history", exact: true });
    await expect(memberInvariantHistory.getByRole("listitem")).toHaveCount(2);
    const memberRevision = memberInvariantHistory.getByRole("listitem").filter({ has: member.getByRole("heading", { name: "Version 2", exact: true }) });
    await expect(memberRevision.getByText("Reason: Versions matter", { exact: true })).toBeVisible();
    await expect(memberRevision.getByText(/^Changed by tracer_owner at .* UTC$/)).toBeVisible();
    await expect(member.getByRole("region", { name: "Claims", exact: true })).toContainText("Not adopted as true");
    for (const text of ["Verified fact", "Conditional assumption", "If premise", "Uncertainty"]) {
      await expect(member.getByRole("region", { name: "Claims", exact: true })).toContainText(text);
    }
    for (const surface of [await member.content(), await member.locator("body").ariaSnapshot(), await member.title()]) {
      for (const secret of [secretTitle, secretBody, privateId, uncitedId, `Unreferenced secret ${unique}`, "Uncited private body"]) expect(surface).not.toContain(secret);
    }
    const materialRegion = member.getByRole("region", { name: "Materials", exact: true });
    await materialRegion.getByRole("button", { name: "Open material", exact: true }).click();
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
    await expect(member.getByText(/Officialization requires decision consent in S-08/)).toBeVisible();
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
    await materialRegion.getByRole("button", { name: "Close material", exact: true }).click();
    member.off("request", countViewWrite);
    expect(viewWrites).toBe(0);

    // Open the draft before the notification; its captured baseline must stay stale.
    const staleReviewArticle = member.locator(`#claim-${conditional}`);
    await staleReviewArticle.locator(":scope > details").last().locator("summary").click();
    const staleReview = staleReviewArticle.getByRole("form", { name: "Review claim", exact: true });
    await expect(staleReview.getByLabel("Shared source v1", { exact: true })).toBeChecked();
    await staleReview.getByLabel("Verification state").selectOption({ label: "Uncertainty" });
    await staleReview.getByLabel("Review result").fill("Stale review draft");
    // Review appends history and retains the previous verification state.
    const review = owner.locator(`#claim-${conditional}`).getByRole("form", { name: "Review claim", exact: true });
    await owner.locator(`#claim-${conditional} > details`).last().locator("summary").click();
    await expect(review.getByLabel(`${secretTitle} v1`, { exact: true })).toBeChecked();
    await expect(review.getByLabel("Shared source v1", { exact: true })).toBeChecked();
    await review.getByLabel("Verification state").selectOption({ label: "Verified fact" });
    await review.getByLabel("Review result").fill("Peak load measured");
    await commit(owner, review, "Review claim");
    await expect(owner.locator(`#claim-${conditional}`).getByRole("link", { name: `${secretTitle} v1`, exact: true })).toBeVisible();
    await expect(owner.locator(`#claim-${conditional}`).getByRole("link", { name: "Shared source v1", exact: true })).toBeVisible();
    await expect(review.getByLabel(`${secretTitle} v1`, { exact: true })).toBeChecked();
    await expect(review.getByLabel("Shared source v1", { exact: true })).toBeChecked();
    await owner.locator(`#claim-${conditional}`).getByText("Review history", { exact: true }).click();
    await expect(owner.locator(`#claim-${conditional}`)).toContainText("Conditional assumption → Verified fact");
    await expect(owner.locator(`#claim-${conditional}`)).toContainText("Peak load measured");
    const ifReview = owner.locator(`#claim-${premise}`).getByRole("form", { name: "Review claim", exact: true });
    await owner.locator(`#claim-${premise} > details`).last().locator("summary").click();
    await ifReview.getByLabel("Verification state").selectOption({ label: "Verified fact" });
    await ifReview.getByLabel("Shared source v1", { exact: true }).check();
    await ifReview.getByLabel("Review result").fill("Cannot adopt hypothetical premise");
    await ifReview.getByRole("button", { name: "Review claim", exact: true }).click();
    await expect(ifReview.getByRole("alert")).toBeVisible();
    await expect(ifReview.getByLabel("Review result")).toHaveValue("Cannot adopt hypothetical premise");

    // A claim recorded without a condition can acquire one during review.
    const uncertainArticle = owner.locator(`#claim-${uncertainty}`);
    await uncertainArticle.locator(":scope > details").last().locator("summary").click();
    const conditionReview = uncertainArticle.getByRole("form", { name: "Review claim", exact: true });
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
    await conditionReview.getByLabel("Confirmation condition").fill("Measure annual operating cost");
    await conditionReview.getByLabel("Review result").fill("Use the full operating year");
    await commit(owner, conditionReview, "Review claim");
    await expect(uncertainArticle.locator(":scope > p").filter({ hasText: /^Condition: Measure annual operating cost$/ })).toBeVisible();
    const uncertainHistory = uncertainArticle.locator("details").filter({ has: owner.locator(":scope > summary", { hasText: /^Review history$/ }) });
    await uncertainHistory.locator(":scope > summary").click();
    await expect(uncertainHistory.getByText("Condition: Measure monthly operating cost", { exact: true })).toBeVisible();

    await staleReview.getByRole("button", { name: "Review claim", exact: true }).click();
    await expect(staleReview.getByRole("alert")).toContainText("changed since you loaded it; reload to compare");
    await expect(staleReview.getByLabel("Review result")).toHaveValue("Stale review draft");

    // Jimin starts a purpose draft on v2, before Junho commits v3.
    const stalePurpose = await form(member, "Revise purpose");
    await stalePurpose.getByLabel("Purpose", { exact: true }).fill("Stale purpose draft");
    await stalePurpose.getByLabel("Change reason").fill("My intended change");
    await revisePurpose.getByLabel("Purpose", { exact: true }).fill("Owner's newer scope");
    await revisePurpose.getByLabel("Change reason").fill("Refine scope again");
    await commit(owner, revisePurpose, "Revise purpose");
    await expect(owner.locator('[data-component="topic-workbench"] header').getByText("Owner's newer scope", { exact: true })).toBeVisible();

    // An unrelated Jimin commit refreshes the workbench but must not rebase that draft.
    const memberInvariant = await form(member, "Propose invariant");
    await memberInvariant.getByLabel("Statement").fill("Preserve purpose drafts across refresh");
    await memberInvariant.getByLabel("Source", { exact: true }).fill("Team workflow");
    await memberInvariant.getByLabel("Applicability").fill("Concurrent edits");
    await commit(member, memberInvariant, "Propose invariant");
    const memberHeader = member.locator('[data-component="topic-workbench"] header');
    await expect(memberHeader.getByText("Owner's newer scope", { exact: true })).toBeVisible();
    await expect(memberHeader.getByText(/^Purpose v3 · Topic v\d+$/)).toBeVisible();
    await expect(stalePurpose.getByLabel("Purpose", { exact: true })).toHaveValue("Stale purpose draft");
    await expect(stalePurpose.getByLabel("Change reason")).toHaveValue("My intended change");
    await stalePurpose.getByRole("button", { name: "Revise purpose", exact: true }).click();
    await expect(stalePurpose.getByRole("alert")).toContainText("changed since you loaded it; reload to compare");
    await expect(stalePurpose.getByLabel("Purpose", { exact: true })).toHaveValue("Stale purpose draft");
    await expect(stalePurpose.getByLabel("Change reason")).toHaveValue("My intended change");
    await expect(memberHeader.getByText("Owner's newer scope", { exact: true })).toBeVisible();
    // A field rejection while conflicted is cleared by explicit reload, too.
    await stalePurpose.getByLabel("Change reason").fill("");
    await stalePurpose.getByRole("button", { name: "Revise purpose", exact: true }).click();
    await expect(stalePurpose.getByLabel("Change reason")).toHaveAttribute("aria-invalid", "true");
    const reloaded = member.waitForResponse(response => response.ok() && response.url().includes("read_topic_workbench"));
    await member.getByRole("button", { name: "Reload workbench", exact: true }).click();
    await reloaded;
    await expect(stalePurpose.locator('[aria-invalid="true"]')).toHaveCount(0);
    await expect(stalePurpose.getByLabel("Change reason")).not.toHaveAttribute("aria-describedby");

    const originalInvariantId = await member.getByRole("region", { name: "Invariants", exact: true }).getByRole("article").filter({ hasText: "Keep exact version provenance" }).getAttribute("id");
    const memberOriginalInvariant = member.locator(`#${originalInvariantId}`);
    await memberOriginalInvariant.locator("summary").filter({ hasText: /^Revise invariant$/ }).click();
    const staleInvariant = memberOriginalInvariant.getByRole("form", { name: "Revise invariant", exact: true });
    await staleInvariant.getByLabel("Statement").fill("Stale invariant draft");
    await staleInvariant.getByLabel("Source", { exact: true }).fill("Member charter");
    await staleInvariant.getByLabel("Applicability").fill("All evidence");
    await staleInvariant.getByLabel("Change reason").fill("My provenance change");
    await reviseInvariant.getByLabel("Statement").fill("Keep every exact source version");
    await reviseInvariant.getByLabel("Change reason").fill("Clarify provenance again");
    await commit(owner, reviseInvariant, "Revise invariant");
    await expect(invariants.getByText("Keep every exact source version", { exact: true })).toBeVisible();
    await staleInvariant.getByRole("button", { name: "Revise invariant", exact: true }).click();
    await expect(staleInvariant.getByRole("alert")).toContainText("changed since you loaded it; reload to compare");
    await expect(staleInvariant.getByLabel("Statement")).toHaveValue("Stale invariant draft");
    await expect(staleInvariant.getByLabel("Source", { exact: true })).toHaveValue("Member charter");

    // Lose a response after the server commits, then retry the exact logical request.
    const retryForm = await form(owner, "Propose invariant");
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
    await retryForm.getByLabel("Statement").fill("Refresh after lost purpose response");
    await commit(owner, retryForm, "Propose invariant");
    const ownerHeader = owner.locator('[data-component="topic-workbench"] header');
    await expect(ownerHeader.getByText(/^Purpose v4 · Topic v\d+$/)).toBeVisible();
    await expect(ownerHeader.getByText("Purpose confirmed after response loss", { exact: true })).toBeVisible();
    await expect(ownerHeader.getByText(/^Changed by tracer_owner at .* UTC: Retry must not revise twice$/)).toBeVisible();
    await expect(revisePurpose.getByLabel("Purpose", { exact: true })).toHaveValue("Purpose confirmed after response loss");
    await expect(revisePurpose.getByLabel("Change reason")).toHaveValue("Retry must not revise twice");
    const purposeRetry = owner.waitForRequest(request => request.method() === "POST" && request.url().includes("submit_workbench"));
    await commit(owner, revisePurpose, "Revise purpose");
    expect((await purposeRetry).postData()).toBe(lostPurposeBody);
    await expect(ownerHeader.getByText(/^Purpose v4 · Topic v\d+$/)).toBeVisible();

    // Existing S-03 remains independent and available below S-02.
    await expect(owner.getByRole("heading", { name: "Private AI facilitation", exact: true })).toBeVisible();
    await expect(owner.getByRole("button", { name: "Open private session", exact: true })).toBeVisible();
    await member.goto(`/topic/${deniedTopic}`);
    await expect(member.getByRole("heading", { name: "Topic unavailable", exact: true })).toBeVisible();
    const deniedText = await member.locator("body").innerText();
    const deniedAria = await member.locator("body").ariaSnapshot();
    await member.goto(`/topic/${randomUUID()}`);
    await expect(member.getByRole("heading", { name: "Topic unavailable", exact: true })).toBeVisible();
    expect(await member.locator("body").innerText()).toBe(deniedText);
    expect(await member.locator("body").ariaSnapshot()).toBe(deniedAria);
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
