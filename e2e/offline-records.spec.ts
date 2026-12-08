import { execFileSync } from "node:child_process";
import { randomUUID } from "node:crypto";
import { mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { expect, test } from "@playwright/test";
import type { Request } from "@playwright/test";
import { commit, form, materialAction, openEvidence, openSession, permissionPanel, readAgainButton, recordAnchor, reloadWorkbench, sharingPreview, signIn } from "./support";

const ownerPassword = process.env.TRACER_OWNER_PASSWORD;
const memberPassword = process.env.TRACER_OBSERVER_PASSWORD;
const cli = process.env.IDEAPOT_CLI;
if (!ownerPassword || !memberPassword || !cli) throw new Error("Set IDEAPOT_CLI and both TRACER account passwords");

test("S-05 offline records: recorder, known time and participation context, quote and interpretation apart, explanations and missing records never evidence or AI context", async ({ browser }) => {
  test.setTimeout(180_000);
  const directory = mkdtempSync(join(tmpdir(), "ideapot-offline-"));
  const unique = randomUUID();
  const recordTitle = `Kickoff minutes ${unique}`;
  const explanationTitle = `Hallway recap ${unique}`;
  const missingTitle = `Unrecorded call ${unique}`;
  const context = `Mina (chair), Joon (note-taker) ${unique}`;
  const quote = `"Circulate the draft by Friday" (minutes p. 2) ${unique}`;
  const interpretation = `Read as a firm deadline ${unique}`;
  const explanation = `Joon recalls the team agreed to pause ${unique}`;
  const reason = `Nobody took notes on the call ${unique}`;
  // The field has a hint, so its description is the hint, then the problem (the shared input-control order).
  const contextRequired = "Who took part and in which role, for example \"Mina (chair), Joon (note-taker)\". Enter who took part and in which role";
  const ownerContext = await browser.newContext();
  const memberContext = await browser.newContext();
  try {
    const topic = seedTopic(directory, `offline-${unique}`, `Offline records ${unique}`);
    const owner = await ownerContext.newPage();
    const member = await memberContext.newPage();
    await signIn(owner, "tracer_owner", ownerPassword, { defaultTimeout: null });
    await signIn(member, "tracer_observer", memberPassword, { defaultTimeout: null });
    for (const page of [owner, member]) { await openEvidence(page, topic); }
    const materials = member.getByRole("region", { name: "Materials", exact: true });

    const registration = await form(member, "Register material");
    const alert = registration.getByRole("alert");
    const file = registration.getByLabel("Material file", { exact: true });
    const fileInput = registration.getByRole("radio", { name: "File", exact: true });
    const offlineInput = registration.getByRole("radio", { name: "Offline record", exact: true });
    const kind = registration.getByLabel("Offline record kind");
    const contextField = registration.getByLabel("Participation context", { exact: true });
    const quoteField = registration.getByLabel("Direct quote", { exact: true });
    const interpretationField = registration.getByLabel("Recorder interpretation", { exact: true });
    const reasonField = registration.getByLabel("Reason no record exists", { exact: true });
    const authoredOn = registration.getByLabel("Authored on (UTC date)", { exact: true });
    // A file is the default input; an offline record has no file control.
    await expect(fileInput).toBeChecked();
    await expect(file).toBeVisible();
    await expect(kind).toHaveCount(0);
    await offlineInput.check();
    await expect(file).toHaveCount(0);
    await expect(kind).toBeVisible();
    await expect(contextField).toBeVisible();
    // Each kind renders only its own fields.
    await kind.selectOption({ label: "Direct record" });
    await expect(quoteField).toBeVisible();
    await expect(interpretationField).toBeVisible();
    await expect(reasonField).toHaveCount(0);
    await kind.selectOption({ label: "Recorder explanation" });
    await expect(quoteField).toHaveCount(0);
    await expect(interpretationField).toBeVisible();
    await expect(reasonField).toHaveCount(0);
    await kind.selectOption({ label: "Missing record" });
    await expect(quoteField).toHaveCount(0);
    await expect(interpretationField).toHaveCount(0);
    await expect(reasonField).toBeVisible();

    // A blank participation context is refused inline and commits nothing.
    let commits = 0;
    const countCommit = (sent: Request) => {
      if (sent.method() === "POST" && sent.url().includes("submit_workbench")) commits++;
    };
    member.on("request", countCommit);
    await registration.getByLabel("Material title").fill(missingTitle);
    await registration.getByLabel("Audience").selectOption({ label: "Topic members" });
    await reasonField.fill(reason);
    await contextField.fill("   ");
    await registration.getByRole("button", { name: "Register material", exact: true }).click();
    await expect(alert).toHaveText("Not submitted: 1 field needs attention.");
    await expect(contextField).toHaveAttribute("aria-invalid", "true");
    await expect(contextField).toHaveAccessibleDescription(contextRequired);
    await expect(reasonField).not.toHaveAttribute("aria-invalid");
    await expect(reasonField).toHaveValue(reason);
    member.off("request", countCommit);
    expect(commits).toBe(0);
    await expect(materials.getByRole("article")).toHaveCount(0);

    // A missing record without a known date: "Unknown", never evidence.
    await contextField.fill(context);
    await expect(contextField).not.toHaveAttribute("aria-invalid");
    const missing = await commit(member, registration, "Register material");
    const missingRecord = member.locator(`#${recordAnchor("material", missing.target_id)}`);
    await expect(missingRecord.getByRole("heading", { name: missingTitle, exact: true })).toBeVisible();
    await expect(missingRecord.getByText("Channel: Offline record", { exact: true })).toBeVisible();
    const missingGroup = missingRecord.getByRole("group", { name: "Offline record", exact: true });
    await expect(missingGroup.getByText("Kind: Missing record", { exact: true })).toBeVisible();
    await expect(missingGroup.getByText("Missing record — not evidence", { exact: true })).toBeVisible();
    await expect(missingGroup.getByText("Recorder: tracer_observer", { exact: true })).toBeVisible();
    await expect(missingGroup.getByText("Known time: Unknown", { exact: true })).toBeVisible();
    await expect(missingGroup.getByText(`Participation context: ${context}`, { exact: true })).toBeVisible();
    await materialAction(missingRecord, "Open material", { title: missingTitle }).click();
    await expect(missingGroup.getByRole("group", { name: "Reason no record exists", exact: true }).locator("pre")).toHaveText(reason);
    await expect(missingGroup.getByRole("group", { name: "Direct quote", exact: true })).toHaveCount(0);
    await expect(missingGroup.getByRole("group", { name: "Recorder interpretation", exact: true })).toHaveCount(0);
    await expect(missingRecord).not.toContainText("[missing record]");
    // An offline record is never revised; a new record is registered instead (its other action is offered).
    await expect(materialAction(missingRecord, "Withdraw this material", { title: missingTitle })).toBeVisible();
    await expect(materialAction(missingRecord, "Register a new version", { title: missingTitle })).toHaveCount(0);

    // A recorder explanation: the interpretation alone, never verified. The
    // success closed the form; reopened, the input choice survives the previous commit.
    await form(member, "Register material");
    await expect(offlineInput).toBeChecked();
    await registration.getByLabel("Material title").fill(explanationTitle);
    await registration.getByLabel("Audience").selectOption({ label: "Topic members" });
    await kind.selectOption({ label: "Recorder explanation" });
    await contextField.fill(context);
    await interpretationField.fill(explanation);
    const explained = await commit(member, registration, "Register material");
    const explanationRecord = member.locator(`#${recordAnchor("material", explained.target_id)}`);
    const explanationGroup = explanationRecord.getByRole("group", { name: "Offline record", exact: true });
    await expect(explanationGroup.getByText("Kind: Recorder explanation", { exact: true })).toBeVisible();
    await expect(explanationGroup.getByText("Recorder explanation — not verified", { exact: true })).toBeVisible();
    await expect(explanationGroup.getByText("Recorder: tracer_observer", { exact: true })).toBeVisible();
    await expect(explanationGroup.getByText("Known time: Unknown", { exact: true })).toBeVisible();
    await materialAction(explanationRecord, "Open material", { title: explanationTitle }).click();
    await expect(explanationGroup.getByRole("group", { name: "Recorder interpretation", exact: true }).locator("pre")).toHaveText(explanation);
    await expect(explanationGroup.getByRole("group", { name: "Direct quote", exact: true })).toHaveCount(0);
    await expect(explanationRecord).not.toContainText("[interpretation]");

    // A direct record: recorder, known time, participation context, and the
    // quote and the recorder's interpretation shown apart.
    await form(member, "Register material");
    await registration.getByLabel("Material title").fill(recordTitle);
    await registration.getByLabel("Audience").selectOption({ label: "Topic members" });
    await kind.selectOption({ label: "Direct record" });
    await contextField.fill(context);
    await quoteField.fill(quote);
    await interpretationField.fill(interpretation);
    await authoredOn.fill("2026-10-01");
    const recorded = await commit(member, registration, "Register material");
    const directRecord = member.locator(`#${recordAnchor("material", recorded.target_id)}`);
    await expect(directRecord.getByRole("heading", { name: recordTitle, exact: true })).toBeVisible();
    await expect(directRecord.getByText("Channel: Offline record", { exact: true })).toBeVisible();
    const directGroup = directRecord.getByRole("group", { name: "Offline record", exact: true });
    await expect(directGroup.getByText("Kind: Direct record", { exact: true })).toBeVisible();
    await expect(directGroup.getByText("Recorder: tracer_observer", { exact: true })).toBeVisible();
    await expect(directGroup.getByText("Known time: 2026-10-01 UTC", { exact: true })).toBeVisible();
    await expect(directGroup.getByText(`Participation context: ${context}`, { exact: true })).toBeVisible();
    await expect(directGroup).not.toContainText("not verified");
    await expect(directGroup).not.toContainText("not evidence");
    await materialAction(directRecord, "Open material", { title: recordTitle }).click();
    const quoted = directGroup.getByRole("group", { name: "Direct quote", exact: true });
    const interpreted = directGroup.getByRole("group", { name: "Recorder interpretation", exact: true });
    await expect(quoted.getByRole("heading", { name: "Direct quote", exact: true })).toBeVisible();
    await expect(quoted.locator("pre")).toHaveText(quote);
    await expect(interpreted.getByRole("heading", { name: "Recorder interpretation", exact: true })).toBeVisible();
    await expect(interpreted.locator("pre")).toHaveText(interpretation);
    await expect(quoted).not.toContainText(interpretation);
    await expect(directGroup.getByRole("group", { name: "Reason no record exists", exact: true })).toHaveCount(0);
    await expect(directRecord).not.toContainText("[quote]");
    await expect(directRecord).not.toContainText("[interpretation]");

    // Only the direct record is offered as claim evidence, and citing it commits.
    const claim = await form(member, "Record claim");
    await expect(claim.getByLabel(`${recordTitle} v1`, { exact: true })).toBeVisible();
    await expect(claim.getByLabel(`${explanationTitle} v1`, { exact: true })).toHaveCount(0);
    await expect(claim.getByLabel(`${missingTitle} v1`, { exact: true })).toHaveCount(0);
    const claimBody = `The draft circulates by Friday ${unique}`;
    await claim.getByLabel("Claim body").fill(claimBody);
    await claim.getByLabel("Contribution form").selectOption({ label: "Claim" });
    await claim.getByLabel("Verification state").selectOption({ label: "Verified fact" });
    await claim.getByLabel("Review result").fill("Checked against the quoted minutes");
    await claim.getByLabel(`${recordTitle} v1`, { exact: true }).check();
    const claimed = await commit(member, claim, "Record claim");
    const claimRecord = member.locator(`#${recordAnchor("claim", claimed.target_id)}`);
    await expect(claimRecord.getByRole("heading", { name: claimBody, exact: true })).toBeVisible();
    await expect(claimRecord.getByRole("link", { name: `${recordTitle} v1`, exact: true })).toBeVisible();

    // Only the direct record is offered as AI material.
    await reloadWorkbench(owner);
    for (const id of [missing.target_id, explained.target_id, recorded.target_id]) {
      await expect(owner.locator(`#${recordAnchor("material", id)}`)).toBeVisible();
    }
    await openSession(owner, "always");
    await expect(owner.getByRole("button", { name: "Ask privately", exact: true })).toBeEnabled();
    const composer = await form(owner, "Generate summary");
    await expect(composer.getByRole("checkbox", { name: `Attach material: ${recordTitle}`, exact: true })).toBeVisible();
    await expect(composer.getByRole("checkbox", { name: `Attach material: ${explanationTitle}`, exact: true })).toHaveCount(0);
    await expect(composer.getByRole("checkbox", { name: `Attach material: ${missingTitle}`, exact: true })).toHaveCount(0);

    // An "Only me" missing record shared directly keeps its status and shows
    // its reason without the block marker.
    const sharedTitle = `Private call ${unique}`;
    const sharedReason = `The call was not recorded ${unique}`;
    await form(member, "Register material");
    await registration.getByLabel("Material title").fill(sharedTitle);
    await registration.getByLabel("Audience").selectOption({ label: "Only me" });
    await kind.selectOption({ label: "Missing record" });
    await contextField.fill(context);
    await reasonField.fill(sharedReason);
    const privateMissing = await commit(member, registration, "Register material");
    await member.locator(`#${recordAnchor("share-material", privateMissing.target_id)}`).click();
    const preview = sharingPreview(member);
    await expect(permissionPanel(preview)).toBeVisible();
    await preview.getByRole("checkbox", { name: "tracer_owner", exact: true }).check();
    await expect(preview.getByRole("button", { name: "Share", exact: true })).not.toHaveAttribute("aria-disabled");
    await preview.getByRole("button", { name: "Share", exact: true }).click();
    await expect(member.getByRole("status").filter({ hasText: /^Shared\.$/ })).toBeVisible();
    await readAgainButton(owner).click();
    const sharedRecord = owner.getByRole("region", { name: "Shared with you", exact: true }).getByRole("article").filter({ hasText: sharedTitle });
    const sharedGroup = sharedRecord.getByRole("group", { name: "Offline record", exact: true });
    await expect(sharedGroup.getByText("Kind: Missing record", { exact: true })).toBeVisible();
    await expect(sharedGroup.getByText("Missing record — not evidence", { exact: true })).toBeVisible();
    await expect(sharedGroup.getByText(`Participation context: ${context}`, { exact: true })).toBeVisible();
    await expect(sharedRecord.getByRole("group", { name: "Reason no record exists", exact: true }).locator("pre")).toHaveText(sharedReason);
    await expect(sharedRecord).not.toContainText("[missing record]");
  } finally {
    await ownerContext.close(); await memberContext.close();
    rmSync(directory, { recursive: true, force: true });
  }
});

/** Seeds one topic owned by tracer_owner with tracer_observer as member and AI processing approved. */
function seedTopic(directory: string, key: string, title: string): string {
  const fixture = JSON.parse(readFileSync(join(__dirname, "fixtures", "tracer.json"), "utf8"));
  fixture.topics = [{ key, owner: "tracer_owner", title, purpose: "Keep offline records", members: ["tracer_observer"], related: [] }];
  fixture.data_processing.approved_topics = [key];
  const fixturePath = join(directory, "fixture.json");
  writeFileSync(fixturePath, JSON.stringify(fixture));
  const seeded = JSON.parse(execFileSync(cli!, ["seed", "--fixture", fixturePath, "--json"], { encoding: "utf8", env: process.env, stdio: ["ignore", "pipe", "pipe"] }));
  const topic = seeded.topics.find((entry: { key: string }) => entry.key === key)?.topic_id;
  if (!topic) throw new Error(`Seed CLI omitted topic ${key}`);
  return topic;
}
