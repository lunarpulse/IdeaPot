import { execFileSync } from "node:child_process";
import { mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { randomUUID } from "node:crypto";
import { expect, test } from "@playwright/test";
import type { Locator, Page, Response } from "@playwright/test";

const cli = process.env.IDEAPOT_CLI;
const passwords = [process.env.TRACER_OWNER_PASSWORD, process.env.TRACER_OBSERVER_PASSWORD, process.env.TRACER_CONSULTANT_PASSWORD];
if (!cli || passwords.some(value => !value)) throw new Error("Set IDEAPOT_CLI and all three TRACER account passwords");

const handles = ["tracer_owner", "tracer_observer", "tracer_consultant"];
const reasons = ["Maintains implementation", "Checks product meaning", "Represents client context"];
test("S-08 requires explicit versioned agreement, protects reasons, and previews only consensus", async ({ browser }) => {
  const directory = mkdtempSync(join(tmpdir(), "ideapot-consensus-"));
  const unique = randomUUID();
  const contexts = await Promise.all(passwords.map(() => browser.newContext()));
  try {
    const topic = seedTopic(directory, unique);
    const pages = await Promise.all(contexts.map(context => context.newPage()));
    for (const [index, page] of pages.entries()) {
      await signIn(page, handles[index], passwords[index]!);
      await page.goto(`/topic/${topic}`);
      await ready(page);
    }
    const [owner, member, consultant] = pages;
    const question = `What does this decision include ${unique}?`;
    const add = await form(owner, "alignment-record", "Add key question");
    await add.getByLabel("Key question", { exact: true }).fill(question);
    await commit(owner, add, "Add key question", "understanding");
    for (const page of pages) await expect(page.locator('[data-component="alignment-record"]').getByRole("article").getByText(question, { exact: true })).toBeVisible();
    await reloadAgreement(owner);
    const wording = `Use a bounded pilot ${unique}`;
    const conditions = "Only reversible operations are included.";
    const uncertainty = "The pilot duration still needs review.";
    const propose = await form(owner, "consensus-panel", "Propose decision wording");
    await propose.getByRole("button", { name: "Propose decision wording", exact: true }).click();
    await expect(propose.getByRole("status")).toHaveText("Enter decision wording. Your inputs are retained.");
    await expect(propose.getByLabel("Decision wording", { exact: true })).toHaveAttribute("aria-invalid", "true");
    await expect(propose.getByLabel("Decision wording", { exact: true })).toHaveAccessibleDescription("Enter decision wording.");
    await propose.getByLabel("Decision wording", { exact: true }).fill(wording);
    await propose.getByLabel("Conditions (optional)", { exact: true }).fill(conditions);
    await propose.getByLabel("Known uncertainty (optional)", { exact: true }).fill(uncertainty);
    await commit(owner, propose, "Propose decision wording", "agreement");
    for (const page of pages) await expect(panel(page).getByRole("heading", { name: /^Decision wording v1/ })).toBeVisible();
    const ownerStatement = await form(owner, "consensus-panel", "Your statement");
    await expect(ownerStatement.getByRole("combobox", { name: "Statement on this decision", exact: true })).toHaveValue("");
    // S-12 defaults apply to material registration and stances, not decision reasons.
    await expect(ownerStatement.getByRole("combobox", { name: "Reason visibility", exact: true })).toHaveValue("");
    await ownerStatement.getByRole("button", { name: "Submit statement", exact: true }).click();
    await expect(ownerStatement.getByRole("status")).toHaveText("Choose Statement on this decision and Reason visibility explicitly and enter a Reason. Your inputs are retained.");
    for (const [role, name, description] of [
      ["combobox", "Statement on this decision", "Choose a statement explicitly."],
      ["combobox", "Reason visibility", "Choose reason visibility explicitly."],
      ["textbox", "Reason", "Enter a reason."],
    ] as const) {
      await expect(ownerStatement.getByRole(role, { name, exact: true })).toHaveAttribute("aria-invalid", "true");
      await expect(ownerStatement.getByRole(role, { name, exact: true })).toHaveAccessibleDescription(description);
    }
    await fillStatement(ownerStatement, "Agree", "Holder", "I agree before checking understanding");
    const rejected = owner.waitForResponse(response => response.url().includes("submit_agreement"));
    await ownerStatement.getByRole("button", { name: "Submit statement", exact: true }).click();
    await rejected;
    await expect(ownerStatement.getByRole("status")).toContainText("Agreeing requires your aligned understanding check at Topic v");
    await expect(ownerStatement.getByLabel("Reason", { exact: true })).toHaveValue("I agree before checking understanding");

    const privateAnswer = `Private alignment answer ${unique}`;
    const privateCheckReason = `Private alignment reason ${unique}`;
    await align(member, question, privateAnswer, privateCheckReason);
    const sharedReason = `Shared decision reason ${unique}`;
    const memberStatement = await form(member, "consensus-panel", "Your statement");
    await fillStatement(memberStatement, "Agree", "RelatedMembers", sharedReason);
    await commit(member, memberStatement, "Submit statement", "agreement");
    const privateReason = `Private hold reason ${unique}`;
    const consultantStatement = await form(consultant, "consensus-panel", "Your statement");
    await fillStatement(consultantStatement, "Hold", "Holder", privateReason);
    await commit(consultant, consultantStatement, "Submit statement", "agreement");
    const ownerPanel = panel(owner);
    await expect(ownerPanel.getByText("Not consensus — of 3 related members: 1 agree, 1 hold, 1 not stated", { exact: true })).toBeVisible();
    for (const reason of reasons) await expect(ownerPanel.getByText(reason, { exact: true })).toBeVisible();
    const ownerRow = ownerPanel.getByRole("row").filter({ hasText: "tracer_owner" });
    await expect(ownerRow).toContainText("Not stated");
    const memberRow = ownerPanel.getByRole("row").filter({ hasText: "tracer_observer" });
    await expect(memberRow).toContainText("Agree (v1)");
    await expect(memberRow).toContainText(sharedReason);
    await expect(memberRow).toContainText("Cannot be confirmed with your access");
    const consultantRow = ownerPanel.getByRole("row").filter({ hasText: "tracer_consultant" });
    await expect(consultantRow).toContainText("Hold (v1)");
    await expect(consultantRow).toContainText("Reason not shared.");
    const preview = ownerPanel.getByRole("button", { name: "Preview official content", exact: true });
    await expect(preview).toHaveAttribute("aria-disabled", "true");
    await expect(preview).toHaveAccessibleDescription("Explicit agreement from all related members has not been collected. Silence or a product owner's sole declaration is not consensus.");
    await preview.click({ force: true });
    await expect(ownerPanel.getByRole("region", { name: "Official content preview" })).toHaveCount(0);
    for (const page of [owner, member]) {
      const response = page.waitForResponse(value => value.ok() && value.url().includes("read_topic_agreement_reflected"));
      await panel(page).getByRole("button", { name: "Reload decision", exact: true }).click();
      const dto = await (await response).text();
      for (const surface of [await page.content(), await page.locator("body").ariaSnapshot(), await page.title(), dto]) {
        expect(surface).not.toContain(privateReason);
        if (page === owner) { expect(surface).not.toContain(privateAnswer); expect(surface).not.toContain(privateCheckReason); }
      }
    }
    await align(consultant, question, "I understand the pilot", "Understood independently");
    await fillStatement(consultantStatement, "Agree", "RelatedMembers", "The bounded pilot is appropriate");
    await commit(consultant, consultantStatement, "Submit statement", "agreement");
    await align(owner, question, "I understand the implementation scope", "Scope checked");
    await fillStatement(ownerStatement, "Agree", "RelatedMembers", "Implementation scope is explicit");
    await commit(owner, ownerStatement, "Submit statement", "agreement");
    await expect(ownerStatement.locator('[aria-invalid="true"]')).toHaveCount(0);
    await expect(ownerStatement.getByRole("combobox", { name: "Statement on this decision", exact: true })).not.toHaveAttribute("aria-describedby");
    await expect(ownerPanel.getByText("Consensus — all 3 related members agree to wording v1.", { exact: true })).toBeVisible();
    await expect(preview).toHaveAttribute("aria-disabled", "false");
    await preview.click();
    const official = ownerPanel.getByRole("region", { name: "Official content preview" });
    await expect(official).toBeFocused();
    await owner.keyboard.press("Escape");
    await expect(official).toHaveCount(0);
    await expect(preview).toBeFocused();
    await preview.click();
    await expect(official).toBeFocused();
    await official.getByRole("button", { name: "Close preview", exact: true }).click();
    await expect(official).toHaveCount(0);
    await expect(preview).toBeFocused();
    await preview.click();
    await expect(official).toContainText(wording);
    await expect(official).toContainText(conditions);
    await expect(official).toContainText("Agreed by");
    for (const handle of handles) await expect(official).toContainText(handle);
    await expect(official).toContainText("This preview does not formalize the decision.");
    const revise = await form(owner, "consensus-panel", "Revise wording");
    await expect(revise.getByLabel("Decision wording", { exact: true })).toHaveValue(wording);
    await expect(revise.getByLabel("Conditions (optional)", { exact: true })).toHaveValue(conditions);
    await expect(revise.getByLabel("Known uncertainty (optional)", { exact: true })).toHaveValue(uncertainty);
    await revise.getByLabel("Decision wording", { exact: true }).fill(`${wording}, with an explicit review`);
    await revise.getByRole("button", { name: "Revise wording", exact: true }).click();
    await expect(revise.getByRole("status")).toHaveText("Enter a reason for revision. Your inputs are retained.");
    await expect(revise.getByLabel("Reason for revision", { exact: true })).toHaveAttribute("aria-invalid", "true");
    await expect(revise.getByLabel("Reason for revision", { exact: true })).toHaveAccessibleDescription("Enter a reason for revision.");
    await revise.getByLabel("Reason for revision", { exact: true }).fill("Clarify the review boundary");
    await commit(owner, revise, "Revise wording", "agreement");
    await expect(ownerPanel.getByRole("heading", { name: /^Decision wording v2/ })).toBeVisible();
    const revised = await reloadAgreement(owner);
    expect(revised.decision).toMatchObject({ wording: `${wording}, with an explicit review`, conditions, uncertainty });
    await expect(ownerPanel.getByText("Not consensus — of 3 related members: 3 not stated", { exact: true })).toBeVisible();
    await expect(official).toHaveCount(0);
    await ownerPanel.getByText("Statement history", { exact: true }).click();
    await expect(ownerPanel.getByText("tracer_observer: Agree (v1)", { exact: true })).toBeVisible();
    await expect(ownerPanel.getByText("tracer_consultant: Hold (v1)", { exact: true })).toBeVisible();
    await ownerPanel.getByText("Earlier wording versions", { exact: true }).click();
    await expect(ownerPanel.getByRole("heading", { name: /^Decision wording v1/ })).toBeVisible();
    // Optional context can still be removed deliberately from the next revision.
    await expect(revise.getByLabel("Decision wording", { exact: true })).toHaveValue(`${wording}, with an explicit review`);
    await expect(revise.getByLabel("Conditions (optional)", { exact: true })).toHaveValue(conditions);
    await revise.getByLabel("Conditions (optional)", { exact: true }).fill("");
    await revise.getByLabel("Known uncertainty (optional)", { exact: true }).fill("");
    await revise.getByLabel("Reason for revision", { exact: true }).fill("Remove the pilot limitations explicitly");
    await commit(owner, revise, "Revise wording", "agreement");
    expect((await reloadAgreement(owner)).decision).toMatchObject({ wording_version: 3, conditions: null, uncertainty: null });
  } finally {
    await Promise.all(contexts.map(context => context.close()));
    rmSync(directory, { recursive: true, force: true });
  }
});

test("S-08 retains competing drafts and recovers pinned versions only after explicit reload", async ({ browser }) => {
  const directory = mkdtempSync(join(tmpdir(), "ideapot-consensus-conflict-"));
  const contexts = await Promise.all([browser.newContext(), browser.newContext()]);
  try {
    const topic = seedTopic(directory, randomUUID());
    const [owner, member] = await Promise.all(contexts.map(context => context.newPage()));
    for (const [index, page] of [owner, member].entries()) {
      await signIn(page, handles[index], passwords[index]!);
      await page.goto(`/topic/${topic}`);
      await ready(page);
    }
    const before = await reloadAgreement(owner);
    const draft = await form(owner, "consensus-panel", "Propose decision wording");
    await draft.getByLabel("Decision wording", { exact: true }).fill("Retained competing wording");
    await draft.getByLabel("Conditions (optional)", { exact: true }).fill("Retained draft condition");
    const winner = await form(member, "consensus-panel", "Propose decision wording");
    await winner.getByLabel("Decision wording", { exact: true }).fill("Winning first proposal");
    await winner.getByLabel("Conditions (optional)", { exact: true }).fill("Winning condition");
    await winner.getByLabel("Known uncertainty (optional)", { exact: true }).fill("Winning uncertainty");
    await commit(member, winner, "Propose decision wording", "agreement");
    await expect(panel(owner).getByRole("heading", { name: /^Decision wording v1/ })).toBeVisible();
    await expect(draft.getByLabel("Decision wording", { exact: true })).toHaveValue("Retained competing wording");
    const rejected = owner.waitForResponse(response => response.url().includes("submit_agreement"));
    await draft.getByRole("button", { name: "Propose decision wording", exact: true }).click();
    const losing = (await rejected).request().postDataJSON().request.action.ProposeDecision;
    expect(losing.topic_version).toBe(before.topic_version);
    await expect(draft.getByRole("status")).toContainText("Context changed since you loaded it");
    await reloadAgreement(owner);
    const recovered = await form(owner, "consensus-panel", "Revise wording");
    await expect(recovered.getByLabel("Decision wording", { exact: true })).toHaveValue("Retained competing wording");
    await expect(recovered.getByLabel("Conditions (optional)", { exact: true })).toHaveValue("Retained draft condition");
    await recovered.getByLabel("Reason for revision", { exact: true }).fill("Use the retained proposal");
    await commit(owner, recovered, "Revise wording", "agreement");
    await expect(panel(member).getByRole("heading", { name: /^Decision wording v2/ })).toBeVisible();
    const memberDraft = await form(member, "consensus-panel", "Revise wording");
    await expect(memberDraft.getByLabel("Decision wording", { exact: true })).toHaveValue("Retained competing wording");
    await memberDraft.getByLabel("Decision wording", { exact: true }).fill("Member edit started on v2");
    await memberDraft.getByLabel("Reason for revision", { exact: true }).fill("Retain a stale edit");
    await recovered.getByLabel("Decision wording", { exact: true }).fill("Owner advances to v3");
    await recovered.getByLabel("Reason for revision", { exact: true }).fill("Advance while member is editing");
    await commit(owner, recovered, "Revise wording", "agreement");
    await expect(panel(member).getByRole("heading", { name: /^Decision wording v3/ })).toBeVisible();
    await expect(memberDraft.getByLabel("Decision wording", { exact: true })).toHaveValue("Member edit started on v2");
    const stale = member.waitForResponse(response => response.url().includes("submit_agreement"));
    await memberDraft.getByRole("button", { name: "Revise wording", exact: true }).click();
    expect((await stale).request().postDataJSON().request.action.ReviseDecision.wording_version).toBe(2);
    await expect(memberDraft.getByRole("status")).toContainText("Context changed since you loaded it");
    await expect(memberDraft.getByLabel("Reason for revision", { exact: true })).toHaveValue("Retain a stale edit");
    await memberDraft.getByLabel("Reason for revision", { exact: true }).fill("");
    await memberDraft.getByRole("button", { name: "Revise wording", exact: true }).click();
    await expect(memberDraft.getByLabel("Reason for revision", { exact: true })).toHaveAttribute("aria-invalid", "true");
    await reloadAgreement(member);
    await expect(memberDraft.locator('[aria-invalid="true"]')).toHaveCount(0);
    await expect(memberDraft.getByLabel("Reason for revision", { exact: true })).not.toHaveAttribute("aria-describedby");
    await memberDraft.getByLabel("Reason for revision", { exact: true }).fill("Retain a stale edit");
    await commit(member, memberDraft, "Revise wording", "agreement");
    expect((await reloadAgreement(member)).decision).toMatchObject({ wording_version: 4, wording: "Member edit started on v2", conditions: "Retained draft condition" });
  } finally {
    await Promise.all(contexts.map(context => context.close()));
    rmSync(directory, { recursive: true, force: true });
  }
});

test("S-08 reuses outcome-unknown proposal and statement requests across live wording changes", async ({ browser }) => {
  const directory = mkdtempSync(join(tmpdir(), "ideapot-consensus-retry-"));
  const contexts = await Promise.all([browser.newContext(), browser.newContext()]);
  try {
    const topic = seedTopic(directory, randomUUID());
    const [owner, member] = await Promise.all(contexts.map(context => context.newPage()));
    for (const [index, page] of [owner, member].entries()) {
      await signIn(page, handles[index], passwords[index]!);
      await page.goto(`/topic/${topic}`);
      await ready(page);
    }
    const proposal = await form(owner, "consensus-panel", "Propose decision wording");
    await proposal.getByLabel("Decision wording", { exact: true }).fill("Proposal with a lost acknowledgement");
    await proposal.getByLabel("Conditions (optional)", { exact: true }).fill("Keep this condition");
    const lostProposal = await loseAcknowledgement(owner, proposal, "Propose decision wording");
    await expect(panel(owner).getByRole("heading", { name: /^Decision wording v1/ })).toBeVisible();
    await expect(panel(member).getByRole("heading", { name: /^Decision wording v1/ })).toBeVisible();
    const revision = await form(member, "consensus-panel", "Revise wording");
    await revision.getByLabel("Decision wording", { exact: true }).fill("Newer wording before receipt recovery");
    await revision.getByLabel("Reason for revision", { exact: true }).fill("Advance while the proposal outcome is unknown");
    await commit(member, revision, "Revise wording", "agreement");
    await expect(panel(owner).getByRole("heading", { name: /^Decision wording v2/ })).toBeVisible();
    await reloadAgreement(owner);
    await expect(proposal.getByRole("status")).toContainText("Outcome unknown:");
    await expect(proposal.getByLabel("Decision wording", { exact: true })).toHaveValue("Proposal with a lost acknowledgement");
    await expect(proposal.getByLabel("Conditions (optional)", { exact: true })).toHaveValue("Keep this condition");
    const proposalRetry = owner.waitForRequest(request => request.method() === "POST" && request.url().includes("submit_agreement"));
    const proposalResult = await commit(owner, proposal, "Propose decision wording", "agreement");
    expect((await proposalRetry).postData()).toBe(lostProposal.body);
    expect(proposalResult.target_id).toBe(lostProposal.result.target_id);
    const afterProposal = await reloadAgreement(owner);
    expect(afterProposal.decision).toMatchObject({ wording_version: 2, wording: "Newer wording before receipt recovery" });
    expect(afterProposal.decision!.earlier_versions).toHaveLength(1);
    const statement = await form(owner, "consensus-panel", "Your statement");
    const reason = `Hold with a lost acknowledgement ${randomUUID()}`;
    await fillStatement(statement, "Hold", "Holder", reason);
    const lostStatement = await loseAcknowledgement(owner, statement, "Submit statement");
    await expect(panel(member).getByRole("row").filter({ hasText: "tracer_owner" })).toContainText("Hold (v2)");
    await revision.getByLabel("Decision wording", { exact: true }).fill("Wording v3 before statement recovery");
    await revision.getByLabel("Reason for revision", { exact: true }).fill("Advance after the statement committed");
    await commit(member, revision, "Revise wording", "agreement");
    await expect(panel(owner).getByRole("heading", { name: /^Decision wording v3/ })).toBeVisible();
    const beforeRetry = await reloadAgreement(owner);
    await expect(statement.getByRole("status")).toContainText("Outcome unknown:");
    await expect(statement.getByLabel("Reason", { exact: true })).toHaveValue(reason);
    await expect(statement.getByRole("combobox", { name: "Statement on this decision", exact: true })).toHaveValue("Hold");
    await expect(statement.getByRole("combobox", { name: "Reason visibility", exact: true })).toHaveValue("Holder");
    const statementRetry = owner.waitForRequest(request => request.method() === "POST" && request.url().includes("submit_agreement"));
    const statementResult = await commit(owner, statement, "Submit statement", "agreement");
    expect((await statementRetry).postData()).toBe(lostStatement.body);
    expect(statementResult.target_id).toBe(lostStatement.result.target_id);
    const afterRetry = await reloadAgreement(owner);
    expect(afterRetry.history).toEqual(beforeRetry.history);
    expect(afterRetry.history.filter(record => record.reason === reason)).toEqual([
      expect.objectContaining({ handle: "tracer_owner", position: "Hold", wording_version: 2 }),
    ]);
  } finally {
    await Promise.all(contexts.map(context => context.close()));
    rmSync(directory, { recursive: true, force: true });
  }
});

function seedTopic(directory: string, unique: string): string {
  const fixture = JSON.parse(readFileSync(join(__dirname, "fixtures", "tracer.json"), "utf8"));
  const key = `consensus-${unique}`;
  fixture.accounts.push({ handle: "tracer_consultant", password_env: "TRACER_CONSULTANT_PASSWORD" });
  fixture.topics = [{ key, owner: handles[0], title: `Consensus ${unique}`, purpose: "Review a precise decision", members: handles.slice(1), related: handles.map((handle, index) => ({ handle, reason: reasons[index] })) }];
  fixture.data_processing.approved_topics = [key];
  const path = join(directory, "fixture.json");
  writeFileSync(path, JSON.stringify(fixture));
  const seeded = JSON.parse(execFileSync(cli!, ["seed", "--fixture", path, "--json"], { encoding: "utf8", env: process.env, stdio: ["ignore", "pipe", "pipe"] }));
  return seeded.topics.find((value: { key: string }) => value.key === key).topic_id;
}

async function loseAcknowledgement(page: Page, target: Locator, name: string) {
  let body: string | null = null;
  let result: { target_id: string } | undefined;
  await page.route("**/*submit_agreement*", async route => {
    body = route.request().postData();
    const response = await route.fetch();
    expect(response.ok()).toBe(true);
    result = await response.json();
    await route.abort("failed");
  }, { times: 1 });
  await target.getByRole("button", { name, exact: true }).click();
  await expect(target.getByRole("status")).toContainText("Outcome unknown:");
  expect(body).not.toBeNull();
  expect(result).toBeDefined();
  expect(JSON.parse(body!).request.command_id).toMatch(/^[0-9a-f-]{36}$/);
  return { body: body!, result: result! };
}

type AgreementSnapshot = {
  topic_version: number;
  decision: { wording_version: number; wording: string; conditions: string | null; uncertainty: string | null; earlier_versions: unknown[] } | null;
  history: { handle: string; reason: string | null; position: string; wording_version: number }[];
};
async function reloadAgreement(page: Page): Promise<AgreementSnapshot> {
  const snapshots = new Map<string, AgreementSnapshot>();
  const remember = async (response: Response) => {
    if (!response.ok() || !response.url().includes("read_topic_agreement_reflected")) return;
    // A read still in flight when the page closes rejects; that must not fail the test.
    const dto = await response.json().catch(() => null);
    if (dto?.status === "ready") snapshots.set(dto.cursor, dto.value);
  };
  page.on("response", remember);
  try {
    await panel(page).getByRole("button", { name: "Reload decision", exact: true }).click();
    let applied: AgreementSnapshot | undefined;
    await expect.poll(async () => {
      const cursor = await panel(page).locator("[data-reflected-cursor]").getAttribute("data-reflected-cursor");
      applied = cursor ? snapshots.get(cursor) : undefined;
      return applied !== undefined;
    }).toBe(true);
    return applied!;
  } finally {
    page.off("response", remember);
  }
}

function panel(page: Page) { return page.locator('[data-component="consensus-panel"]'); }
async function ready(page: Page) {
  const surface = page.locator('[data-component="consensus-panel"][data-hydrated="true"]');
  await expect(surface).toBeVisible();
  await expect(surface.locator("[data-reflected-cursor]")).toHaveAttribute("data-reflected-cursor", /.+/);
  return surface;
}
async function signIn(page: Page, handle: string, password: string) {
  await page.goto("/login");
  await page.getByRole("textbox", { name: "Account handle" }).fill(handle);
  await page.getByLabel("Password", { exact: true }).fill(password);
  await page.getByRole("button", { name: "Sign in", exact: true }).click();
  await page.waitForURL("**/");
  await expect(page.locator('main[data-hydrated="true"]')).toBeVisible();
}
async function form(page: Page, component: string, name: string): Promise<Locator> {
  const disclosure = page.locator(`[data-component="${component}"] details`).filter({ has: page.locator(":scope > summary", { hasText: new RegExp(`^${name}$`) }) });
  if (!(await disclosure.evaluate(element => (element as HTMLDetailsElement).open))) await disclosure.locator(":scope > summary").click();
  return disclosure.getByRole("form", { name, exact: true });
}
async function fillStatement(target: Locator, position: string, audience: string, reason: string) {
  await target.getByRole("combobox", { name: "Statement on this decision", exact: true }).selectOption(position);
  await target.getByRole("combobox", { name: "Reason visibility", exact: true }).selectOption(audience);
  await target.getByLabel("Reason", { exact: true }).fill(reason);
}
async function align(page: Page, question: string, answer: string, reason: string) {
  const check = await form(page, "alignment-record", "Check understanding");
  await check.getByLabel(question, { exact: true }).fill(answer);
  await check.getByLabel("Reason", { exact: true }).fill(reason);
  await commit(page, check, "Check understanding", "understanding");
}
async function commit(page: Page, target: Locator, name: string, kind: "understanding" | "agreement") {
  const refresh = page.waitForResponse(response => response.ok() && response.url().includes(`read_topic_${kind}_reflected`));
  const [response] = await Promise.all([
    page.waitForResponse(value => value.request().method() === "POST" && value.url().includes(`submit_${kind}`)),
    target.getByRole("button", { name, exact: true }).click(),
  ]);
  expect(response.ok(), await response.text()).toBe(true);
  const result = await response.json() as { target_id: string };
  // A successful proposal replaces its form with the revision form.
  if (name !== "Propose decision wording") await expect(target.getByRole("status")).toHaveText("Committed.");
  await (await refresh).finished();
  await ready(page);
  return result;
}
