import { execFileSync } from "node:child_process";
import { mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { randomUUID } from "node:crypto";
import { expect as baseExpect, test } from "@playwright/test";
import type { Locator, Page } from "@playwright/test";
import {
  aiStaleNotice, decisionChangeHeading, decisionPanel, expectAlsoShare, expectDecisionOrder, expectTopicVersion, form, goToArea, importArtifact, keyQuestions, moduleCommit, openDecision,
  openDisclosure, openPrivatePanel, openSession, partialPerspectiveNotice, privatePanel, readAgainButton, recheckNow, recordAnchor, settledTopicText, shareHistoricalBlocked, shareItem,
  shownTopicVersion, signIn, submitForm, topicVersion as understandingVersion, understanding, versionShown, workbenchRoot,
} from "./support";
import type { TopicArea } from "./support";

const cli = process.env.IDEAPOT_CLI;
const handles = ["tracer_owner", "tracer_observer"];
const passwords = [process.env.TRACER_OWNER_PASSWORD, process.env.TRACER_OBSERVER_PASSWORD];
if (!cli || passwords.some(value => !value)) throw new Error("Set IDEAPOT_CLI and both tracer passwords");
const expect = baseExpect.configure({ timeout: 15_000 });
const question = "What boundary does this decision preserve?";
const staleReason = "Invariant revised";
const answer = (page: Page, text: string) => privatePanel(page).getByRole("article").filter({ has: page.getByText(text, { exact: true }) });
const summary = (page: Page, index: number) => privatePanel(page).getByRole("listitem").filter({ has: page.getByRole("heading", { name: `AI summary ${index}`, exact: true }) });
/** The panel's summary form, opened (its boxes are only reachable while it is open). */
const summaryForm = (page: Page) => form(page, "Generate summary");
const versions = [
  { statement: "Preserve source provenance", source: "Initial charter", applicability: "Every claim", reason: null },
  { statement: "Preserve exact source versions", source: "Versioned charter", applicability: "Every evidence-backed claim", reason: "Make the original version explicit" },
  { statement: "Preserve source versions and review boundaries", source: "Reviewed charter", applicability: "Every decision and evidence-backed claim", reason: "Carry provenance into decisions" },
];
/** The topic's four screens; a whole-topic text or leak check reads each of them. */
const areas: TopicArea[] = ["overview", "evidence", "understanding", "decision"];

test("invariant revision preserves history, invalidates current understanding and consensus, stales included AI and records only explicitly linked artifact impact", async ({ browser }) => {
  test.setTimeout(240_000);
  const directory = mkdtempSync(join(tmpdir(), "ideapot-invariant-impact-"));
  const contexts = await Promise.all(handles.map(() => browser.newContext()));
  try {
    const { topic, other } = seed(directory);
    const [owner, member] = await Promise.all(contexts.map(context => context.newPage()));
    await signIn(owner, handles[0], passwords[0]!, { waitHydrated: false }); await signIn(member, handles[1], passwords[1]!, { waitHydrated: false });
    await open(owner, topic);
    const proposal = await form(workbenchRoot(owner), "Propose invariant");
    await fillInvariant(proposal, versions[0]);
    const invariant = (await submitForm(owner, proposal, "Propose invariant", moduleCommit("workbench"))).target_id as string;
    expect(invariant).toMatch(/^[0-9a-f-]{36}$/);
    const card = owner.locator(`#${recordAnchor("invariant", invariant)}`);
    await expect(card.locator(":scope > p").first()).toHaveText(versions[0].statement);
    await revise(card, versions[1]);

    const linkedBody = `# Linked imported artifact ${randomUUID()}\n\nDo not rewrite this original when its invariant changes.\n`;
    const unrelatedBody = `# Unrelated imported artifact ${randomUUID()}\n\nThis artifact has no explicit invariant link.\n`;
    const linked = importArtifact(directory, handles[0], linkedBody);
    const unrelated = importArtifact(directory, handles[0], unrelatedBody);
    const link = runCli(["admin", "artifact", "link", "--as", handles[0], "--artifact", linked.artifact_id, "--version", "1", "--topic", topic, "--invariant", invariant]);
    expect(link).toMatchObject({ artifact_id: linked.artifact_id, artifact_version: 1, topic_id: topic });
    expect(link.event_ids).toHaveLength(1);
    // The first revision preceded the explicit link: it must not gain a retrospective impact fact.
    expect(runCli(["admin", "artifact", "impacts", "--as", handles[0], "--topic", topic, "--invariant", invariant])).toEqual([]);

    // Both topics start with actual current understanding checks and consensus, not empty controls.
    for (const id of [other, topic]) {
      await open(owner, id); await open(member, id);
      await establishConsensus(owner, member);
    }
    const untouched = await contexts[0].newPage();
    await open(untouched, other);
    await ask(untouched, "Unrelated topic question");
    await (await summaryForm(untouched)).getByRole("checkbox", { name: "Include Q&A 1", exact: true }).check();
    await compose(untouched, 1);
    await open(untouched, other);
    await expect(answer(untouched, "Unrelated topic question")).toBeVisible();
    await expect(summary(untouched, 1)).toBeVisible();
    const otherReadsBefore = await topicReads(untouched);
    const otherBefore = await stableText(untouched);

    await ask(owner, "Review the current invariant");
    const oldAnswer = answer(owner, "Review the current invariant");
    // A short invariant is the only perspective: no omission notice means it was included.
    await expect(partialPerspectiveNotice(oldAnswer)).toHaveCount(0);
    await expect(aiStaleNotice(oldAnswer)).toHaveCount(0);
    await (await summaryForm(owner)).getByRole("checkbox", { name: "Include Q&A 1", exact: true }).check();
    await compose(owner, 1);
    await expect(aiStaleNotice(summary(owner, 1))).toHaveCount(0);
    await expect(decisionPanel(member).getByRole("status").filter({ hasText: /^Consensus —/ })).toBeVisible();
    await decisionPanel(member).getByRole("button", { name: "Preview official content", exact: true }).click();
    await expect(member.getByRole("region", { name: "Official content preview", exact: true })).toBeVisible();
    const before = await shownTopicVersion(decisionPanel(owner));
    // The member keeps the decision area, and its open preview, through the revision made on the evidence area.
    await goToArea(owner, "evidence");
    await revise(card, versions[2]);
    for (const page of [owner, member]) {
      await goToArea(page, "decision");
      await expectTopicVersion(decisionPanel(page), before + 1);
      await expect(decisionPanel(page).getByRole("heading", { name: decisionChangeHeading(before + 1), exact: true })).toBeVisible();
      await expectDecisionOrder(page, decisionChangeHeading(before + 1));
      await expect(decisionPanel(page).getByRole("status").filter({ hasText: /^Not consensus —/ })).toBeVisible();
      await expect(decisionPanel(page).getByRole("button", { name: "Preview official content", exact: true })).toHaveAttribute("aria-disabled", "true");
      for (const handle of handles) {
        await expect(decisionPanel(page).getByRole("row").filter({ hasText: handle })).toContainText(`Not stated at Topic v${before + 1} (earlier: Agree (v1) at Topic v${before})`);
      }
    }
    await expect(decisionPanel(member).getByRole("alert")).toContainText("This preview is no longer valid: the topic context changed");
    await expect(member.getByRole("region", { name: "Official content preview", exact: true })).toHaveCount(0);
    await decisionPanel(owner).getByText("Statement history", { exact: true }).click();
    for (const handle of handles) await expect(decisionPanel(owner).getByText(`${handle}: Agree (v1)`, { exact: true })).toBeVisible();
    for (const page of [owner, member]) {
      // Both checks are from before the revision: `Re-check now` opens the check on the understanding area, its first answer focused.
      await recheckNow(page);
      await expect(understanding(page).getByText(`Invalidated at Topic v${before + 1}`, { exact: true })).toHaveCount(0);
      await expect(understanding(page).getByText(`Invariant “${versions[2].statement}” was revised to v3`, { exact: true })).toBeVisible();
      await goToArea(page, "evidence");
      const history = await openDisclosure(page.locator(`#${recordAnchor("invariant", invariant)}`), "Change history");
      await expect(history.getByRole("listitem")).toHaveCount(3);
      for (const [index, version] of versions.entries()) {
        const entry = history.getByRole("listitem").filter({ has: page.getByRole("heading", { name: `Version ${index + 1}`, exact: true }) });
        await expect(entry.getByText(`Statement: ${version.statement}`, { exact: true })).toBeVisible();
        await expect(entry.getByText(`Source: ${version.source}`, { exact: true })).toBeVisible();
        await expect(entry.getByText(`Applicability: ${version.applicability}`, { exact: true })).toBeVisible();
        await expect(entry.getByText(/^Changed by tracer_owner at -?\d{4,}-\d{2}-\d{2} \d{2}:\d{2}:\d{2} UTC$/)).toBeVisible();
        if (version.reason) await expect(entry.getByText(`Reason: ${version.reason}`, { exact: true })).toBeVisible();
        else await expect(entry.getByText(/^Reason:/)).toHaveCount(0);
      }
    }

    const facts = runCli(["admin", "artifact", "impacts", "--as", handles[0], "--topic", topic, "--invariant", invariant]);
    expect(facts).toHaveLength(1);
    expect(facts[0]).toMatchObject({ artifact_id: linked.artifact_id, artifact_version: 1, topic_id: topic, invariant_id: invariant, cause: { kind: "InvariantRevised", target: { Invariant: { id: invariant } } } });
    expect(facts.some((fact: { artifact_id: string }) => fact.artifact_id === unrelated.artifact_id)).toBe(false);
    expect(facts[0].recorded_at).toEqual(expect.any(Number));
    expect(facts[0].recorded_at).toBeGreaterThan(0);
    expect(facts[0].event_id).toMatch(/^[0-9a-f-]{36}$/);
    expect(facts[0].cause.event_id).toMatch(/^[0-9a-f-]{36}$/);
    expect(facts[0].event_id).not.toBe(facts[0].cause.event_id);
    for (const page of [owner, member]) {
      await goToArea(page, "understanding");
      const current = await reloadRead(readAgainButton(page), "read_topic_understanding_reflected");
      expect(current.my_checks[0]).toMatchObject({ topic_version: before, context_changed: true, invalidation: null });
      const currentWorkbench = await reloadRead(readAgainButton(page), "read_topic_workbench_reflected");
      const surfaces = [JSON.stringify(currentWorkbench)];
      for (const area of areas) {
        await goToArea(page, area);
        surfaces.push(await page.content(), await page.locator("body").ariaSnapshot());
      }
      for (const surface of surfaces) {
        expect(surface).not.toContain(linkedBody.split("\n")[0]);
        expect(surface).not.toContain(unrelatedBody.split("\n")[0]);
      }
    }

    await expect(aiStaleNotice(oldAnswer).getByText(staleReason, { exact: true })).toBeVisible();
    await expect(aiStaleNotice(summary(owner, 1)).getByText(staleReason, { exact: true })).toBeVisible();
    const historical = await summaryForm(owner);
    await expect(owner.getByRole("checkbox", { name: "Include Q&A 1", exact: true })).toBeDisabled();
    await expect(owner.getByRole("checkbox", { name: "Include Q&A 1", exact: true })).not.toBeChecked();
    // A historical Q&A or summary cannot be shared: its own share is held and says why.
    for (const name of ["Share Q&A 1", "Share summary 1"]) {
      await expect(shareItem(privatePanel(owner), name)).toHaveAttribute("aria-disabled", "true");
      await expect(shareItem(privatePanel(owner), name)).toHaveAccessibleDescription(shareHistoricalBlocked);
    }
    // Nothing current to summarize: generating sends nothing and says why on the Q&A group.
    let summaryPosts = 0;
    const countSummaryPosts = (request: { method(): string; url(): string }) => { if (request.method() === "POST" && request.url().includes("generate_sharing_summary")) summaryPosts += 1; };
    owner.on("request", countSummaryPosts);
    await historical.getByRole("button", { name: "Generate summary", exact: true }).click();
    await expect(historical.getByRole("alert").filter({ hasText: /^Not submitted: 1 field needs attention\.$/ })).toBeVisible();
    await expect(historical.getByRole("group", { name: "Q&A to summarize", exact: true })).toContainText("Choose at least one Q&A to summarize");
    owner.off("request", countSummaryPosts);
    expect(summaryPosts).toBe(0);
    await ask(owner, "Regenerate using the revised invariant");
    const fresh = answer(owner, "Regenerate using the revised invariant");
    await expect(fresh.getByRole("heading", { name: "Private AI response", exact: true })).toBeVisible();
    await expect(partialPerspectiveNotice(fresh)).toHaveCount(0);
    await expect(aiStaleNotice(fresh)).toHaveCount(0);
    const current = await summaryForm(owner);
    await expect(current.getByRole("checkbox", { name: "Include Q&A 2", exact: true })).toBeEnabled();
    await current.getByRole("checkbox", { name: "Include Q&A 2", exact: true }).check();
    await compose(owner, 2);
    await expect(aiStaleNotice(summary(owner, 2))).toHaveCount(0);
    // From the current Q&A's preview, the historical items cannot be added and the current summary can.
    await expect(shareItem(privatePanel(owner), "Share summary 2")).not.toHaveAttribute("aria-disabled");
    await expectAlsoShare(owner, "Share Q&A 2", { "Select Q&A 1 for sharing": false, "Select summary 1 for sharing": false, "Select summary 2 for sharing": true });
    await expect(aiStaleNotice(oldAnswer).getByText(staleReason, { exact: true })).toBeVisible();

    // Reload the unaffected topic through production reads: an unchanged open DOM alone is insufficient.
    await open(untouched, other);
    await expect(answer(untouched, "Unrelated topic question")).toBeVisible();
    await expect(summary(untouched, 1)).toBeVisible();
    expect(await topicReads(untouched)).toEqual(otherReadsBefore);
    expect(await stableText(untouched)).toBe(otherBefore);
    await expect(decisionPanel(untouched).getByRole("status").filter({ hasText: /^Consensus —/ })).toBeVisible();
    await goToArea(untouched, "understanding");
    await expect(understanding(untouched)).not.toContainText("Topic context changed");
    await expect(aiStaleNotice(answer(untouched, "Unrelated topic question"))).toHaveCount(0);
    await expect((await summaryForm(untouched)).getByRole("checkbox", { name: "Include Q&A 1", exact: true })).toBeEnabled();
    await expect(shareItem(privatePanel(untouched), "Share summary 1")).not.toHaveAttribute("aria-disabled");
    await expectAlsoShare(untouched, "Share Q&A 1", { "Select summary 1 for sharing": true });
  } finally {
    await Promise.all(contexts.map(context => context.close()));
    rmSync(directory, { recursive: true, force: true });
  }
});

function runCli(args: string[]) {
  return JSON.parse(execFileSync(cli!, args, { encoding: "utf8", env: process.env, stdio: ["ignore", "pipe", "pipe"] }));
}
function seed(directory: string): { topic: string; other: string } {
  const unique = randomUUID();
  const fixture = JSON.parse(readFileSync(join(__dirname, "fixtures", "tracer.json"), "utf8"));
  fixture.topics = ["a", "b"].map(key => ({ key: `${key}-${unique}`, owner: handles[0], title: `Invariant impact ${key} ${unique}`, purpose: "Preserve provenance", members: [handles[1]], related: handles.map(handle => ({ handle, reason: "Reviews provenance" })) }));
  fixture.data_processing.approved_topics = fixture.topics.map((entry: { key: string }) => entry.key);
  const path = join(directory, "fixture.json");
  writeFileSync(path, JSON.stringify(fixture));
  const seeded = runCli(["seed", "--fixture", path, "--json"]);
  return {
    topic: seeded.topics.find((entry: { key: string }) => entry.key === `a-${unique}`).topic_id,
    other: seeded.topics.find((entry: { key: string }) => entry.key === `b-${unique}`).topic_id,
  };
}
/** Opens the topic's decision area, then its understanding area, and ends on its evidence and claims area with the share lists read. */
async function open(page: Page, topic: string) {
  await openDecision(page, topic);
  await versionShown(decisionPanel(page));
  await goToArea(page, "understanding");
  await versionShown(understanding(page));
  await goToArea(page, "evidence");
  await expect(page.getByRole("region", { name: "Shared with you", exact: true })).toContainText("Nothing has been shared with you in this topic.");
  // The member's own shares are in the private panel (a page load starts it closed).
  await openPrivatePanel(page);
  await expect(privatePanel(page).getByRole("region", { name: "Your shares", exact: true })).toContainText("You have no active shares in this topic.");
}
async function fillInvariant(target: Locator, version: typeof versions[number]) {
  await target.getByLabel("Statement", { exact: true }).fill(version.statement);
  await target.getByLabel("Source", { exact: true }).fill(version.source);
  await target.getByLabel("Applicability", { exact: true }).fill(version.applicability);
  if (version.reason) await target.getByLabel("Change reason", { exact: true }).fill(version.reason);
}
async function revise(card: Locator, version: typeof versions[number]) {
  const target = await form(card, "Revise invariant");
  await fillInvariant(target, version);
  await submitForm(target.page(), target, "Revise invariant", moduleCommit("workbench"));
  await expect(card.locator(":scope > p").first()).toHaveText(version.statement);
}
/** Aligns both members on the understanding area and agrees on the decision area; both pages end on the decision area. */
async function establishConsensus(owner: Page, member: Page) {
  for (const page of [owner, member]) await goToArea(page, "understanding");
  const add = await form(understanding(owner), "Add key question");
  await add.getByLabel("Key question", { exact: true }).fill(question);
  await submitForm(owner, add, "Add key question", moduleCommit("understanding"));
  for (const page of [owner, member]) await expect(keyQuestions(understanding(page)).getByText(question, { exact: true })).toBeVisible();
  const aligned = await understandingVersion(owner);
  await goToArea(owner, "decision");
  await expectTopicVersion(decisionPanel(owner), aligned);
  const propose = await form(decisionPanel(owner), "Propose decision wording");
  await propose.getByLabel("Decision wording", { exact: true }).fill("Proceed within the recorded provenance boundary");
  await submitForm(owner, propose, "Propose decision wording", moduleCommit("agreement"));
  for (const page of [owner, member]) {
    await goToArea(page, "decision");
    await expect(decisionPanel(page).getByRole("heading", { name: /^Decision wording v1/ })).toBeVisible();
    await goToArea(page, "understanding");
    const check = await form(understanding(page), "Check understanding");
    await check.getByLabel(question, { exact: true }).fill("Keep each original source and its version identifiable");
    await check.getByLabel("Reason", { exact: true }).fill(`Private understanding for ${page === owner ? handles[0] : handles[1]}`);
    await submitForm(page, check, "Check understanding", moduleCommit("understanding"));
    await goToArea(page, "decision");
    const statement = await form(decisionPanel(page), "Your statement");
    await statement.getByRole("combobox", { name: "Statement on this decision", exact: true }).selectOption("Agree");
    await statement.getByRole("combobox", { name: "Reason visibility", exact: true }).selectOption("Holder");
    await statement.getByLabel("Reason", { exact: true }).fill("Agree on the current topic version");
    await submitForm(page, statement, "Submit statement", moduleCommit("agreement"));
  }
  for (const page of [owner, member]) await expect(decisionPanel(page).getByRole("status").filter({ hasText: /^Consensus —/ })).toBeVisible();
}
async function ask(page: Page, text: string) {
  await openSession(page);
  await expect(page.getByRole("button", { name: "Ask privately", exact: true })).toBeEnabled();
  await page.getByRole("textbox", { name: "Question", exact: true }).fill(text);
  const response = page.waitForResponse(response => response.request().method() === "POST" && response.url().includes("ask_topic_ai"));
  await page.getByRole("button", { name: "Ask privately", exact: true }).click();
  expect((await response).ok()).toBe(true);
  await expect(page.getByRole("textbox", { name: "Question", exact: true })).toHaveValue("");
  await expect(answer(page, text).getByRole("heading", { name: "Private AI response", exact: true })).toBeVisible();
}
async function compose(page: Page, index: number) {
  const response = page.waitForResponse(response => response.request().method() === "POST" && response.url().includes("generate_sharing_summary"));
  await (await summaryForm(page)).getByRole("button", { name: "Generate summary", exact: true }).click();
  expect((await response).ok()).toBe(true);
  await expect(summary(page, index)).toBeVisible();
  await expect(page.getByRole("status").filter({ hasText: /^Summary generated\.$/ })).toBeVisible();
}
async function reloadRead(control: Locator, endpoint: string) {
  const response = control.page().waitForResponse(response => response.ok() && response.url().includes(endpoint));
  await control.click();
  const result = await (await response).json();
  expect(result.status).toBe("ready");
  return result.value;
}
/** Reads the workbench and the understanding panel on the understanding area, then the decision panel on the decision area (each through the header's `Read again`, which reads all of the frame's reads). */
async function topicReads(page: Page) {
  await goToArea(page, "understanding");
  const values = [
    await reloadRead(readAgainButton(page), "read_topic_workbench_reflected"),
    await reloadRead(readAgainButton(page), "read_topic_understanding_reflected"),
  ];
  await goToArea(page, "decision");
  values.push(await reloadRead(readAgainButton(page), "read_topic_agreement_reflected"));
  return JSON.stringify(values, (key, value) => key === "read_at_micros" ? undefined : value);
}
/** The settled text of the topic's four screens, in order; ends on the decision area. */
async function stableText(page: Page) {
  const texts: string[] = [];
  for (const area of areas) {
    await goToArea(page, area);
    if (area === "overview") {
      // The independent panels read asynchronously after navigation; compare only the settled page.
      await expect(page.locator("main")).not.toContainText("Loading attention items…");
      await expect(page.getByRole("heading", { name: "Needs your attention", exact: true })).toBeVisible();
    }
    if (area === "evidence") await expect(page.getByRole("region", { name: "Shared with you", exact: true })).toContainText("Nothing has been shared with you in this topic.");
    await expect(privatePanel(page).getByRole("region", { name: "Your shares", exact: true })).toContainText("You have no active shares in this topic.");
    texts.push(await settledTopicText(page));
  }
  return texts.join("\n").replace(/Read at -?\d{4,}-\d{2}-\d{2} \d{2}:\d{2}:\d{2} UTC/g, "Read at [read timestamp]");
}
