import { execFileSync } from "node:child_process";
import { mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { randomUUID } from "node:crypto";
import { expect as baseExpect, test } from "@playwright/test";
import type { Locator, Page } from "@playwright/test";
import {
  commit, decisionPanel as panel, evidenceChoice, expectAlsoShare, expectTopicVersion, form, goToArea, limit, openDecision, openPrivatePanel, openSession, privatePanel, readAgainButton,
  recordAnchor, recordTail, registerMaterial, relationAnchor, shareHistoricalBlocked, shareItem, shownTopicVersion, signIn, submitForm, topicCommit, understanding, versionShown, workbench,
} from "./support";

const cli = process.env.IDEAPOT_CLI;
const handles = ["tracer_owner", "tracer_observer"];
const passwords = [process.env.TRACER_OWNER_PASSWORD, process.env.TRACER_OBSERVER_PASSWORD];
if (!cli || passwords.some(value => !value)) throw new Error("Set IDEAPOT_CLI and both tracer passwords");
const expect = baseExpect.configure({ timeout: 15_000 });
const corrected = "Claim corrected after an objection";
const answer = (page: Page, question: string) => privatePanel(page).getByRole("article").filter({ has: page.getByText(question, { exact: true }) });
const summary = (page: Page, index: number) => privatePanel(page).getByRole("listitem").filter({ has: page.getByRole("heading", { name: `AI summary ${index}`, exact: true }) });
/** The panel's summary form, opened (its boxes are only reachable while it is open). */
const summaryForm = (page: Page) => form(page, "Generate summary");

test("raise, explicit maintained position and rejection record facts without changing claim or topic", async ({ browser }) => {
  const directory = mkdtempSync(join(tmpdir(), "ideapot-objection-reject-"));
  const contexts = await Promise.all(handles.map(() => browser.newContext()));
  try {
    const { topic, other } = seed(directory);
    const material = register(directory, topic, "Public evidence", "Topic members");
    const claim = cite(directory, topic, material, "Claim under review");
    const disputed = cite(directory, topic, material, "Distinct directed dissent");
    workbench(directory, topic, handles[0], { RelateClaim: { claim_id: disputed, related_claim_id: claim, kind: "Disputes" } });
    const [owner, member] = await Promise.all(contexts.map(context => context.newPage()));
    await signIn(owner, handles[0], passwords[0]!, { waitHydrated: false }); await signIn(member, handles[1], passwords[1]!, { waitHydrated: false });
    await open(member, other);
    const otherVersion = await shownTopicVersion(panel(member));
    await open(owner, topic); await open(member, topic);
    await ask(owner, "Before rejection");
    const before = await shownTopicVersion(panel(owner));
    // Claims, objections and relations stand on the evidence and claims area; the topic version on the decision area.
    for (const page of [owner, member]) await goToArea(page, "evidence");
    const record = owner.locator(`#${recordAnchor("claim", claim)}`);
    const historyBefore = await record.locator(`#${recordAnchor("claim-history", claim)}`).textContent();
    const objection = await raise(record, "The cited conclusion needs a closer look", material);
    await expect(member.locator(`#${await objection.getAttribute("id")}`)).toContainText("Reviewing");
    const maintain = await form(objection, "Maintain objection");
    await commit(maintain.page(), maintain, "Maintain objection");
    await expect(objection).toContainText(`${handles[0]} maintained their position`);
    await expect(objection.getByText("No reason recorded", { exact: true })).toHaveCount(1);
    const resolve = await form(objection, "Resolve objection");
    await resolve.getByRole("combobox", { name: "Resolution", exact: true }).selectOption("Rejected");
    await resolve.getByLabel("Known reason", { exact: true }).fill("Existing evidence still supports this claim");
    await resolve.getByRole("button", { name: "Resolve objection", exact: true }).click();
    await expect(objection).toContainText(`Rejected · Resolved by ${handles[0]}`);
    await expect(objection).toContainText("Existing evidence still supports this claim");
    await expect(record.getByText(`Uncertainty · Claim · Contributor: ${handles[0]}`, { exact: true })).toBeVisible();
    expect(await record.locator(`#${recordAnchor("claim-history", claim)}`).textContent()).toBe(historyBefore);
    for (const page of [owner, member]) await goToArea(page, "decision");
    expect(await shownTopicVersion(panel(owner))).toBe(before);
    expect(await shownTopicVersion(panel(member))).toBe(before);
    await expect(answer(owner, "Before rejection")).not.toContainText(corrected);
    await goToArea(owner, "evidence");
    await expect(owner.locator(`#${relationAnchor("Disputes", disputed, claim)}`)).toContainText("Disputes");
    await expect(owner.locator(`#${relationAnchor("Disputes", disputed, claim)}`)).toContainText("unresolved");
    await goToArea(member, "evidence");
    await expect(member.locator(`#${await objection.getAttribute("id")}`)).toContainText("Existing evidence still supports this claim");
    await open(member, other);
    expect(await shownTopicVersion(panel(member))).toBe(otherVersion);
    await goToArea(member, "evidence");
    await expect(member.getByRole("region", { name: "Claims", exact: true })).not.toContainText("The cited conclusion");
  } finally {
    await Promise.all(contexts.map(context => context.close()));
    rmSync(directory, { recursive: true, force: true });
  }
});

test("accepted public-evidence objection corrects history, refreshes another member, invalidates context and stales only old AI lineage", async ({ browser }) => {
  test.setTimeout(180_000);
  const directory = mkdtempSync(join(tmpdir(), "ideapot-objection-accept-"));
  const contexts = await Promise.all(handles.map(() => browser.newContext()));
  try {
    const { topic, other } = seed(directory);
    const material = register(directory, topic, "Public evidence", "Topic members");
    const claim = cite(directory, topic, material, "Claim corrected through review");
    const otherMaterial = register(directory, other, "Unrelated evidence", "Topic members");
    const otherClaim = cite(directory, other, otherMaterial, "Unrelated claim stays uncertain");
    const [owner, member] = await Promise.all(contexts.map(context => context.newPage()));
    await signIn(owner, handles[0], passwords[0]!, { waitHydrated: false }); await signIn(member, handles[1], passwords[1]!, { waitHydrated: false });
    await open(owner, other); await ask(owner, "Unrelated question");
    const otherVersion = await shownTopicVersion(panel(owner));
    await goToArea(owner, "evidence");
    const otherClaimBefore = await owner.locator(`#${recordAnchor("claim", otherClaim)}`).textContent();
    await open(owner, topic); await open(member, topic);
    for (const page of [owner, member]) await goToArea(page, "understanding");
    const add = await form(understanding(owner), "Add key question");
    await add.getByLabel("Key question", { exact: true }).fill("What does the evidence establish?");
    await submitForm(add.page(), add, "Add key question", topicCommit("understanding"));
    for (const page of [owner, member]) await expect(understanding(page)).toContainText("What does the evidence establish?");
    // The decision area shows the topic version the understanding commit produced.
    const understood = await shownTopicVersion(understanding(owner));
    await goToArea(owner, "decision");
    await expect.poll(() => shownTopicVersion(panel(owner))).toBe(understood);
    const propose = await form(panel(owner), "Propose decision wording");
    await propose.getByLabel("Decision wording", { exact: true }).fill("Proceed after checking public evidence");
    await submitForm(propose.page(), propose, "Propose decision wording", topicCommit("agreement"));
    // The confirmed proposal's wording is drawn before the next commit starts.
    await expect(panel(owner).getByRole("heading", { name: /^Decision wording v1/ })).toBeVisible();
    for (const page of [owner, member]) {
      await align(page);
      await agree(page);
    }
    await expect(panel(member).getByRole("status").filter({ hasText: /^Consensus —/ })).toBeVisible();
    await panel(member).getByRole("button", { name: "Preview official content", exact: true }).click();
    await expect(member.getByRole("region", { name: "Official content preview", exact: true })).toBeVisible();
    await ask(owner, "Before accepted correction");
    await (await summaryForm(owner)).getByRole("checkbox", { name: "Include Q&A 1", exact: true }).check();
    await compose(owner, 1);
    const before = await shownTopicVersion(panel(owner));
    // The member keeps the official content preview open on the decision area, where its claim records stand in the closed relied-on
    // evidence; the owner raises and resolves on the evidence and claims area.
    await goToArea(owner, "evidence");
    const objection = await raise(owner.locator(`#${recordAnchor("claim", claim)}`), "Please verify the uncertainty against the public record", material);
    const memberObjection = member.locator(`#${await objection.getAttribute("id")}`);
    await expect(memberObjection).toContainText("Reviewing");
    // The second principal remains on the same document: its update must be delivered live.
    const documentToken = randomUUID();
    await member.evaluate(token => { document.documentElement.dataset.objectionLiveToken = token; }, documentToken);
    await probe(member);
    const resolve = await form(objection, "Resolve objection");
    await resolve.getByRole("combobox", { name: "Resolution", exact: true }).selectOption("Accepted");
    await resolve.getByRole("combobox", { name: "Verification state", exact: true }).selectOption("Verified fact");
    await resolve.getByLabel("Review result", { exact: true }).fill("The public evidence confirms the assertion");
    await resolve.getByRole("checkbox", { name: "Public evidence v1", exact: true }).check();
    await resolve.getByRole("button", { name: "Resolve objection", exact: true }).click();
    const correction = "A claim was corrected after an objection: “Claim corrected through review” Uncertainty → Verified fact";
    // The member's decision area, still showing the preview, takes the change live.
    await expectTopicVersion(panel(member), before + 1);
    await expect(panel(member).getByText(correction, { exact: true })).toBeVisible();
    await expect(panel(member).getByRole("alert")).toContainText("This preview is no longer valid: the topic context changed");
    for (const page of [owner, member]) {
      await goToArea(page, "evidence");
      const record = page.locator(`#${recordAnchor("claim", claim)}`);
      await expect(record).toContainText("Corrected after objection: Uncertainty → Verified fact; result The public evidence confirms the assertion");
      const historyLink = record.getByRole("link", { name: "View previous state in review history", exact: true });
      await expect(historyLink).toHaveAttribute("href", `#${recordAnchor("claim-history-content", claim)}`);
      const history = record.locator(`#${recordAnchor("claim-history", claim)}`);
      await expect(history).toHaveJSProperty("open", false);
      await historyLink.click();
      await expect(history).toHaveJSProperty("open", true);
      await expect(history.locator("p").filter({ hasText: /^Uncertainty → Verified fact ·/ })).toBeVisible();
      await goToArea(page, "understanding");
      await expect(understanding(page).getByText(correction, { exact: true })).toBeVisible();
    }
    await goToArea(owner, "decision");
    await expectTopicVersion(panel(owner), before + 1);
    await expect(panel(owner).getByText(correction, { exact: true })).toBeVisible();
    // Area moves are router moves: the member is still on the document the token marked.
    expect(await member.evaluate(() => document.documentElement.dataset.objectionLiveToken)).toBe(documentToken);
    await expect.poll(() => member.evaluate(() => JSON.parse(document.documentElement.dataset.objectionEvents ?? "[]").map((event: { kind: string }) => event.kind))).toEqual(expect.arrayContaining(["claim", "topic"]));
    await expect(answer(owner, "Before accepted correction")).toContainText(corrected);
    await expect(summary(owner, 1)).toContainText(corrected);
    await expect((await summaryForm(owner)).getByRole("checkbox", { name: "Include Q&A 1", exact: true })).toBeDisabled();
    await expect(shareItem(privatePanel(owner), "Share summary 1")).toHaveAttribute("aria-disabled", "true");
    await expect(shareItem(privatePanel(owner), "Share summary 1")).toHaveAccessibleDescription(shareHistoricalBlocked);
    await ask(owner, "Regenerate after accepted correction");
    await expect(answer(owner, "Regenerate after accepted correction")).not.toContainText(corrected);
    await (await summaryForm(owner)).getByRole("checkbox", { name: "Include Q&A 2", exact: true }).check();
    await compose(owner, 2);
    await expect(summary(owner, 2)).not.toContainText(corrected);
    await expect(shareItem(privatePanel(owner), "Share summary 2")).not.toHaveAttribute("aria-disabled");
    await expectAlsoShare(owner, "Share Q&A 2", { "Select summary 1 for sharing": false, "Select summary 2 for sharing": true });
    await open(owner, other);
    expect(await shownTopicVersion(panel(owner))).toBe(otherVersion);
    await goToArea(owner, "evidence");
    expect(await owner.locator(`#${recordAnchor("claim", otherClaim)}`).textContent()).toBe(otherClaimBefore);
    await openPrivatePanel(owner);
    await expect(answer(owner, "Unrelated question")).not.toContainText(corrected);
    await expect((await summaryForm(owner)).getByRole("checkbox", { name: "Include Q&A 1", exact: true })).toBeEnabled();
  } finally {
    await Promise.all(contexts.map(context => context.close()));
    rmSync(directory, { recursive: true, force: true });
  }
});

test("hidden citation exposes only a count to a second viewer and private evidence cannot accept an objection", async ({ browser }) => {
  const directory = mkdtempSync(join(tmpdir(), "ideapot-objection-private-"));
  const contexts = await Promise.all(handles.map(() => browser.newContext()));
  try {
    const { topic } = seed(directory);
    const secretTitle = `Private original ${randomUUID()}`;
    const material = register(directory, topic, secretTitle, "Only me");
    const claim = cite(directory, topic, material, "Claim with restricted citation");
    const [owner, member] = await Promise.all(contexts.map(context => context.newPage()));
    await signIn(owner, handles[0], passwords[0]!, { waitHydrated: false }); await signIn(member, handles[1], passwords[1]!, { waitHydrated: false });
    await open(owner, topic); await open(member, topic);
    const before = await shownTopicVersion(panel(owner));
    for (const page of [owner, member]) await goToArea(page, "evidence");
    const objection = await raise(owner.locator(`#${recordAnchor("claim", claim)}`), "Topic-visible reason without source contents", material);
    const visible = member.locator(`#${await objection.getAttribute("id")}`);
    await expect(visible).toContainText("Topic-visible reason without source contents");
    await expect(visible.getByText(limit, { exact: true })).toBeVisible();
    const reflected = member.waitForResponse(response => response.ok() && response.url().includes("read_topic_workbench"));
    await readAgainButton(member).click();
    const payload = await (await reflected).text();
    for (const surface of [payload, await member.content(), await member.locator("body").ariaSnapshot()]) {
      expect(surface).not.toContain(material);
      expect(surface).not.toContain(recordTail(material));
      expect(surface).not.toContain(secretTitle);
    }
    const resolve = await form(objection, "Resolve objection");
    await resolve.getByRole("combobox", { name: "Resolution", exact: true }).selectOption("Accepted");
    await resolve.getByRole("combobox", { name: "Verification state", exact: true }).selectOption("Verified fact");
    await resolve.getByLabel("Review result", { exact: true }).fill("A private source is not a topic-wide basis");
    await resolve.getByRole("checkbox", { name: `${secretTitle} v1`, exact: true }).check();
    await resolve.getByRole("button", { name: "Resolve objection", exact: true }).click();
    await expect(resolve.getByRole("alert")).toContainText("Use evidence that every topic member can see to accept an objection");
    await expect(resolve.getByRole("group", { name: "Readable evidence", exact: true })).toHaveAttribute("aria-invalid", "true");
    await expect(resolve.getByLabel("Review result", { exact: true })).toHaveValue("A private source is not a topic-wide basis");
    await goToArea(owner, "decision");
    expect(await shownTopicVersion(panel(owner))).toBe(before);
    await goToArea(member, "decision");
    expect(await shownTopicVersion(panel(member))).toBe(before);
    // The member's understanding and decision areas, once on the same page as the workbench, show neither the material nor its title.
    for (const area of ["decision", "understanding"] as const) {
      await goToArea(member, area);
      for (const surface of [await member.content(), await member.locator("body").ariaSnapshot()]) {
        expect(surface).not.toContain(material);
        expect(surface).not.toContain(recordTail(material));
        expect(surface).not.toContain(secretTitle);
      }
    }
    await goToArea(member, "evidence");
    await expect(visible).toContainText("Reviewing");
    await expect(visible).not.toContainText("Corrected after objection");
    await goToArea(owner, "evidence");
    await expect(owner.locator(`#${recordAnchor("claim-history", claim)}`)).toContainText("Recorded → Uncertainty");
    await expect(owner.locator(`#${recordAnchor("claim", claim)}`).getByText(`Uncertainty · Claim · Contributor: ${handles[0]}`, { exact: true })).toBeVisible();
  } finally {
    await Promise.all(contexts.map(context => context.close()));
    rmSync(directory, { recursive: true, force: true });
  }
});

function seed(directory: string): { topic: string; other: string } {
  const unique = randomUUID();
  const fixture = JSON.parse(readFileSync(join(__dirname, "fixtures", "tracer.json"), "utf8"));
  fixture.topics = ["a", "b"].map(key => ({ key: `${key}-${unique}`, owner: handles[0], title: `Objections ${key} ${unique}`, purpose: "Review objections without inferring motives", members: [handles[1]], related: handles.map(handle => ({ handle, reason: "Reviews evidence" })) }));
  fixture.data_processing.approved_topics = fixture.topics.map((topic: { key: string }) => topic.key);
  const path = join(directory, "fixture.json");
  writeFileSync(path, JSON.stringify(fixture));
  const seeded = JSON.parse(execFileSync(cli!, ["seed", "--fixture", path, "--json"], { encoding: "utf8", env: process.env }));
  return {
    topic: seeded.topics.find((entry: { key: string }) => entry.key === `a-${unique}`).topic_id,
    other: seeded.topics.find((entry: { key: string }) => entry.key === `b-${unique}`).topic_id,
  };
}
function register(directory: string, topic: string, title: string, audience: string) {
  return registerMaterial(directory, topic, handles[0], { filename: "memo.md", title, body: "# Original evidence", audience, original_location: "https://example.test/evidence" }).target_id;
}
function cite(directory: string, topic: string, material_id: string, body: string) {
  return workbench(directory, topic, handles[0], { RecordClaim: { body, form: "Claim", state: "Uncertainty", evidence: [{ material_id, version: 1 }], condition: null, scope: null, review_result: null } }).target_id;
}
async function open(page: Page, topic: string) {
  await openDecision(page, topic);
  await versionShown(panel(page));
}
async function raise(record: Locator, reason: string, material: string) {
  const target = await form(record, "Raise objection");
  await expect(target).toContainText("Audience: Topic members");
  await expect(target).toContainText("Target claim:");
  await target.getByRole("combobox", { name: "Target cited evidence", exact: true }).selectOption(evidenceChoice(material, 1));
  await target.getByLabel("Reason", { exact: true }).fill(reason);
  await commit(target.page(), target, "Raise objection");
  const result = record.locator('[id^="objection-"]').filter({ has: record.page().getByText(reason, { exact: true }) });
  await expect(result).toContainText("Reviewing");
  return result;
}
async function align(page: Page) {
  await goToArea(page, "understanding");
  const target = await form(understanding(page), "Check understanding");
  await target.getByLabel("What does the evidence establish?", { exact: true }).fill("The claim is still uncertain until reviewed");
  await target.getByLabel("Reason", { exact: true }).fill("Reviewed the current topic context");
  await submitForm(target.page(), target, "Check understanding", topicCommit("understanding"));
}
async function agree(page: Page) {
  await goToArea(page, "decision");
  const target = await form(panel(page), "Your statement");
  await target.getByRole("combobox", { name: "Statement on this decision", exact: true }).selectOption("Agree");
  await target.getByRole("combobox", { name: "Reason visibility", exact: true }).selectOption("Holder");
  await target.getByLabel("Reason", { exact: true }).fill("Agree on this version");
  await submitForm(target.page(), target, "Submit statement", topicCommit("agreement"));
}
async function ask(page: Page, question: string) {
  await openSession(page);
  await expect(page.getByRole("button", { name: "Ask privately", exact: true })).toBeEnabled();
  await page.getByRole("textbox", { name: "Question", exact: true }).fill(question);
  await page.getByRole("button", { name: "Ask privately", exact: true }).click();
  await expect(page.getByRole("textbox", { name: "Question", exact: true })).toHaveValue("");
  await expect(answer(page, question)).toBeVisible();
}
async function compose(page: Page, index: number) {
  await (await summaryForm(page)).getByRole("button", { name: "Generate summary", exact: true }).click();
  await expect(summary(page, index)).toBeVisible();
}
async function probe(page: Page) {
  await page.evaluate(async () => {
    document.documentElement.dataset.objectionEvents = "[]";
    const response = await fetch("/api/events");
    if (!response.ok || !response.body) throw new Error("Notification stream unavailable");
    const reader = response.body.getReader();
    void (async () => {
      const decoder = new TextDecoder();
      let pending = "";
      for (;;) {
        const chunk = await reader.read();
        if (chunk.done) return;
        pending += decoder.decode(chunk.value, { stream: true }).replace(/\r\n/g, "\n");
        let boundary: number;
        while ((boundary = pending.indexOf("\n\n")) >= 0) {
          const frame = pending.slice(0, boundary); pending = pending.slice(boundary + 2);
          const data = frame.split("\n").filter(line => line.startsWith("data: ")).map(line => line.slice(6)).join("\n");
          if (data) {
            const events = JSON.parse(document.documentElement.dataset.objectionEvents ?? "[]");
            events.push(JSON.parse(data));
            document.documentElement.dataset.objectionEvents = JSON.stringify(events);
          }
        }
      }
    })();
  });
  await expect.poll(() => page.evaluate(() => JSON.parse(document.documentElement.dataset.objectionEvents ?? "[]").length)).toBeGreaterThan(0);
}
