import { execFileSync } from "node:child_process";
import { mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { randomUUID } from "node:crypto";
import { expect as baseExpect, test } from "@playwright/test";
import type { Locator, Page } from "@playwright/test";
import { disclosedForm as form, expectTopicVersionOf } from "./support";

const cli = process.env.IDEAPOT_CLI;
const handles = ["tracer_owner", "tracer_observer"];
const passwords = [process.env.TRACER_OWNER_PASSWORD, process.env.TRACER_OBSERVER_PASSWORD];
if (!cli || passwords.some(value => !value)) throw new Error("Set IDEAPOT_CLI and both tracer passwords");
const expect = baseExpect.configure({ timeout: 15_000 });
const question = "What boundary does this decision preserve?";
const staleReason = "Invariant revised";
const workbench = (page: Page) => page.locator('[data-component="topic-workbench"]');
const understanding = (page: Page) => page.locator('[data-component="alignment-record"]');
const consensus = (page: Page) => page.locator('[data-component="consensus-panel"]');
const answer = (page: Page, text: string) => page.getByRole("article").filter({ has: page.getByText(text, { exact: true }) });
const summary = (page: Page, index: number) => page.getByRole("article").filter({ has: page.getByRole("heading", { name: `AI summary ${index}`, exact: true }) });
const versions = [
  { statement: "Preserve source provenance", source: "Initial charter", applicability: "Every claim", reason: null },
  { statement: "Preserve exact source versions", source: "Versioned charter", applicability: "Every evidence-backed claim", reason: "Make the original version explicit" },
  { statement: "Preserve source versions and review boundaries", source: "Reviewed charter", applicability: "Every decision and evidence-backed claim", reason: "Carry provenance into decisions" },
];

test("invariant revision preserves history, invalidates current understanding and consensus, stales included AI and records only explicitly linked artifact impact", async ({ browser }) => {
  test.setTimeout(240_000);
  const directory = mkdtempSync(join(tmpdir(), "ideapot-invariant-impact-"));
  const contexts = await Promise.all(handles.map(() => browser.newContext()));
  try {
    const { topic, other } = seed(directory);
    const [owner, member] = await Promise.all(contexts.map(context => context.newPage()));
    await signIn(owner, 0); await signIn(member, 1);
    await open(owner, topic);
    const proposal = await form(workbench(owner), "Propose invariant");
    await fillInvariant(proposal, versions[0]);
    const invariant = (await submit(proposal, "Propose invariant", "workbench")).target_id as string;
    expect(invariant).toMatch(/^[0-9a-f-]{36}$/);
    const card = owner.locator(`#invariant-${invariant}`);
    await expect(card.locator(":scope > p").first()).toHaveText(versions[0].statement);
    await revise(card, versions[1]);

    const linkedBody = `# Linked imported artifact ${randomUUID()}\n\nDo not rewrite this original when its invariant changes.\n`;
    const unrelatedBody = `# Unrelated imported artifact ${randomUUID()}\n\nThis artifact has no explicit invariant link.\n`;
    const linked = importArtifact(directory, linkedBody);
    const unrelated = importArtifact(directory, unrelatedBody);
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
    await untouched.getByRole("checkbox", { name: "Include Q&A 1", exact: true }).check();
    await compose(untouched, 1);
    await open(untouched, other);
    await expect(answer(untouched, "Unrelated topic question")).toBeVisible();
    await expect(summary(untouched, 1)).toBeVisible();
    const otherReadsBefore = await topicReads(untouched);
    const otherBefore = await stableText(untouched);

    await ask(owner, "Review the current invariant");
    const oldAnswer = answer(owner, "Review the current invariant");
    // A short invariant is the only perspective: no omission notice means it was included.
    await expect(oldAnswer.locator('[data-component="partial-perspective"]')).toHaveCount(0);
    await expect(oldAnswer.locator('[data-component="ai-stale"]')).toHaveCount(0);
    await owner.getByRole("checkbox", { name: "Include Q&A 1", exact: true }).check();
    await compose(owner, 1);
    await expect(summary(owner, 1).locator('[data-component="ai-stale"]')).toHaveCount(0);
    await expect(consensus(member).getByRole("status").filter({ hasText: /^Consensus —/ })).toBeVisible();
    await consensus(member).getByRole("button", { name: "Preview official content", exact: true }).click();
    await expect(member.getByRole("region", { name: "Official content preview", exact: true })).toBeVisible();
    const before = await topicVersion(owner);

    await revise(card, versions[2]);
    for (const page of [owner, member]) {
      await expect(consensus(page).locator("[data-reflected-cursor] > p").first()).toContainText(`Topic v${before + 1} ·`);
      await expect(understanding(page).getByText(`Invalidated at Topic v${before + 1}`, { exact: true })).toHaveCount(0);
      await expect(understanding(page).getByText(`Invariant “${versions[2].statement}” was revised to v3`, { exact: true })).toBeVisible();
      await expect(consensus(page).getByRole("heading", { name: `Not current — the topic context changed to Topic v${before + 1}`, exact: true })).toBeVisible();
      await expect(consensus(page).getByRole("status").filter({ hasText: /^Not consensus —/ })).toBeVisible();
      await expect(consensus(page).getByRole("button", { name: "Preview official content", exact: true })).toHaveAttribute("aria-disabled", "true");
      for (const handle of handles) {
        await expect(consensus(page).getByRole("row").filter({ hasText: handle })).toContainText(`Not stated at Topic v${before + 1} (earlier: Agree (v1) at Topic v${before})`);
      }
      const history = page.locator(`#invariant-${invariant}`).getByRole("region", { name: "Change history", exact: true });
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
    await expect(consensus(member).getByRole("alert")).toContainText("This preview is no longer valid: the topic context changed");
    await expect(member.getByRole("region", { name: "Official content preview", exact: true })).toHaveCount(0);
    await consensus(owner).getByText("Statement history", { exact: true }).click();
    for (const handle of handles) await expect(consensus(owner).getByText(`${handle}: Agree (v1)`, { exact: true })).toBeVisible();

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
      const current = await reloadRead(understanding(page), "Reload understanding", "read_topic_understanding_reflected");
      expect(current.my_checks[0]).toMatchObject({ topic_version: before, context_changed: true, invalidation: null });
      const currentWorkbench = await reloadRead(workbench(page), "Reload workbench", "read_topic_workbench_reflected");
      for (const surface of [JSON.stringify(currentWorkbench), await page.content(), await page.locator("body").ariaSnapshot()]) {
        expect(surface).not.toContain(linkedBody.split("\n")[0]);
        expect(surface).not.toContain(unrelatedBody.split("\n")[0]);
      }
    }

    await expect(oldAnswer.locator('[data-component="ai-stale"]').getByText(staleReason, { exact: true })).toBeVisible();
    await expect(summary(owner, 1).locator('[data-component="ai-stale"]').getByText(staleReason, { exact: true })).toBeVisible();
    for (const name of ["Include Q&A 1", "Select Q&A 1 for sharing", "Select summary 1 for sharing"]) {
      await expect(owner.getByRole("checkbox", { name, exact: true })).toBeDisabled();
      await expect(owner.getByRole("checkbox", { name, exact: true })).not.toBeChecked();
    }
    await expect(owner.getByRole("button", { name: "Generate summary", exact: true })).toBeDisabled();
    await ask(owner, "Regenerate using the revised invariant");
    const fresh = answer(owner, "Regenerate using the revised invariant");
    await expect(fresh.getByRole("heading", { name: "Private AI response", exact: true })).toBeVisible();
    await expect(fresh.locator('[data-component="partial-perspective"]')).toHaveCount(0);
    await expect(fresh.locator('[data-component="ai-stale"]')).toHaveCount(0);
    await expect(owner.getByRole("checkbox", { name: "Include Q&A 2", exact: true })).toBeEnabled();
    await owner.getByRole("checkbox", { name: "Include Q&A 2", exact: true }).check();
    await compose(owner, 2);
    await expect(summary(owner, 2).locator('[data-component="ai-stale"]')).toHaveCount(0);
    await expect(owner.getByRole("checkbox", { name: "Select summary 2 for sharing", exact: true })).toBeEnabled();
    await expect(oldAnswer.locator('[data-component="ai-stale"]').getByText(staleReason, { exact: true })).toBeVisible();

    // Reload the unaffected topic through production reads: an unchanged open DOM alone is insufficient.
    await open(untouched, other);
    await expect(answer(untouched, "Unrelated topic question")).toBeVisible();
    await expect(summary(untouched, 1)).toBeVisible();
    expect(await topicReads(untouched)).toEqual(otherReadsBefore);
    expect(await stableText(untouched)).toBe(otherBefore);
    await expect(consensus(untouched).getByRole("status").filter({ hasText: /^Consensus —/ })).toBeVisible();
    await expect(understanding(untouched)).not.toContainText("Topic context changed");
    await expect(answer(untouched, "Unrelated topic question").locator('[data-component="ai-stale"]')).toHaveCount(0);
    await expect(untouched.getByRole("checkbox", { name: "Include Q&A 1", exact: true })).toBeEnabled();
    await expect(untouched.getByRole("checkbox", { name: "Select summary 1 for sharing", exact: true })).toBeEnabled();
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
function importArtifact(directory: string, body: string): { artifact_id: string; artifact_version: number } {
  const path = join(directory, `${randomUUID()}.md`);
  writeFileSync(path, body);
  const result = runCli(["admin", "artifact", "import", "--as", handles[0], "--file", path]);
  expect(result.artifact_id).toMatch(/^[0-9a-f-]{36}$/);
  expect(result.artifact_version).toBe(1);
  return result;
}
async function signIn(page: Page, index: number) {
  page.setDefaultTimeout(15_000);
  await page.goto("/login");
  await page.getByRole("textbox", { name: "Account handle" }).fill(handles[index]);
  await page.getByLabel("Password", { exact: true }).fill(passwords[index]!);
  await page.getByRole("button", { name: "Sign in", exact: true }).click();
  await page.waitForURL("**/");
}
async function open(page: Page, topic: string) {
  await page.goto(`/topic/${topic}`);
  await expect(page.locator('[data-component="topic-workbench"][data-hydrated="true"]')).toBeVisible();
  for (const panel of [understanding(page), consensus(page)]) await expect(panel.locator("[data-reflected-cursor] > p").first()).toContainText("Topic v");
  await expect(page.getByRole("region", { name: "Shared with you", exact: true })).toContainText("Nothing has been shared with you in this topic.");
  await expect(page.getByRole("region", { name: "Your shares", exact: true })).toContainText("You have no active shares in this topic.");
}
async function submit(target: Locator, name: string, module: string) {
  const response = target.page().waitForResponse(response => response.request().method() === "POST" && response.url().includes(`submit_${module}`));
  await target.getByRole("button", { name, exact: true }).click();
  const result = await response;
  expect(result.ok()).toBe(true);
  if (name !== "Propose decision wording") await expect(target.getByRole("status")).toHaveText("Committed.");
  return result.json();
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
  await submit(target, "Revise invariant", "workbench");
  await expect(card.locator(":scope > p").first()).toHaveText(version.statement);
}
async function establishConsensus(owner: Page, member: Page) {
  const add = await form(understanding(owner), "Add key question");
  await add.getByLabel("Key question", { exact: true }).fill(question);
  await submit(add, "Add key question", "understanding");
  for (const page of [owner, member]) await expect(understanding(page).getByRole("article").getByText(question, { exact: true })).toBeVisible();
  await expectTopicVersionOf(consensus(owner), understanding(owner));
  const propose = await form(consensus(owner), "Propose decision wording");
  await propose.getByLabel("Decision wording", { exact: true }).fill("Proceed within the recorded provenance boundary");
  await submit(propose, "Propose decision wording", "agreement");
  for (const page of [owner, member]) {
    await expect(consensus(page).getByRole("heading", { name: /^Decision wording v1/ })).toBeVisible();
    const check = await form(understanding(page), "Check understanding");
    await check.getByLabel(question, { exact: true }).fill("Keep each original source and its version identifiable");
    await check.getByLabel("Reason", { exact: true }).fill(`Private understanding for ${page === owner ? handles[0] : handles[1]}`);
    await submit(check, "Check understanding", "understanding");
    const statement = await form(consensus(page), "Your statement");
    await statement.getByRole("combobox", { name: "Statement on this decision", exact: true }).selectOption("Agree");
    await statement.getByRole("combobox", { name: "Reason visibility", exact: true }).selectOption("Holder");
    await statement.getByLabel("Reason", { exact: true }).fill("Agree on the current topic version");
    await submit(statement, "Submit statement", "agreement");
  }
  for (const page of [owner, member]) await expect(consensus(page).getByRole("status").filter({ hasText: /^Consensus —/ })).toBeVisible();
}
async function topicVersion(page: Page) {
  return Number((await consensus(page).locator("[data-reflected-cursor] > p").first().innerText()).match(/Topic v(\d+)/)![1]);
}
async function ask(page: Page, text: string) {
  const start = page.getByRole("button", { name: "Open private session", exact: true });
  if (await start.count()) await start.click();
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
  await page.getByRole("button", { name: "Generate summary", exact: true }).click();
  expect((await response).ok()).toBe(true);
  await expect(summary(page, index)).toBeVisible();
  await expect(page.getByRole("status").filter({ hasText: /^Summary generated\.$/ })).toBeVisible();
}
async function reloadRead(root: Locator, button: string, endpoint: string) {
  const response = root.page().waitForResponse(response => response.ok() && response.url().includes(endpoint));
  await root.getByRole("button", { name: button, exact: true }).click();
  const result = await (await response).json();
  expect(result.status).toBe("ready");
  return result.value;
}
async function topicReads(page: Page) {
  const values = [
    await reloadRead(workbench(page), "Reload workbench", "read_topic_workbench_reflected"),
    await reloadRead(understanding(page), "Reload understanding", "read_topic_understanding_reflected"),
    await reloadRead(consensus(page), "Reload decision", "read_topic_agreement_reflected"),
  ];
  return JSON.stringify(values, (key, value) => key === "read_at_micros" ? undefined : value);
}
async function stableText(page: Page) {
  await expect(page.getByRole("region", { name: "Shared with you", exact: true })).toContainText("Nothing has been shared with you in this topic.");
  await expect(page.getByRole("region", { name: "Your shares", exact: true })).toContainText("You have no active shares in this topic.");
  // The attention list reads asynchronously after navigation; compare only the settled page.
  await expect(page.locator("main")).not.toContainText("Loading attention items…");
  await expect(page.getByRole("heading", { name: "Needs your attention", exact: true })).toBeVisible();
  return (await page.locator("main").innerText()).replace(/Read at -?\d{4,}-\d{2}-\d{2} \d{2}:\d{2}:\d{2} UTC/g, "Read at [read timestamp]");
}
