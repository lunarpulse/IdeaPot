import { execFileSync, spawnSync } from "node:child_process";
import { mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { randomUUID } from "node:crypto";
import { expect, test } from "@playwright/test";
import type { Locator, Page, Request } from "@playwright/test";
import { expectSharingSelection, getPolicy as readPolicy } from "./sharing-policy";
import type { Policy } from "./sharing-policy";

const cli = process.env.IDEAPOT_CLI;
const handles = ["tracer_owner", "tracer_observer", "tracer_consultant"];
const passwords = [process.env.TRACER_OWNER_PASSWORD, process.env.TRACER_OBSERVER_PASSWORD, process.env.TRACER_CONSULTANT_PASSWORD];
if (!cli || passwords.some(value => !value)) throw new Error("Set IDEAPOT_CLI and all three TRACER account passwords");

const snapshotRequests = new WeakMap<Page, Request[]>();

// Run policy writes after the existing suites. Read persisted deployment state
// first; a repeated run must exercise real transitions without a policy-unset API.
test("S-12 CLI designation, editable defaults, authorization and non-retroactive privacy", async ({ browser }) => {
  const directory = mkdtempSync(join(tmpdir(), "ideapot-sharing-defaults-"));
  const contexts = await Promise.all(handles.map(() => browser.newContext()));
  const originalDesignations = new Map<string, boolean>();
  let cleanupTopic: string | undefined;
  try {
    const unique = randomUUID();
    const fixture = JSON.parse(readFileSync(join(__dirname, "fixtures", "tracer.json"), "utf8"));
    fixture.accounts.push({ handle: handles[2], password_env: "TRACER_CONSULTANT_PASSWORD" });
    fixture.topics = [
      { key: `defaults-a-${unique}`, owner: handles[0], title: `Sharing defaults A ${unique}`, purpose: "Defaults are editable preselection, not permission", members: [handles[1], handles[2]], related: [] },
      { key: `defaults-b-${unique}`, owner: handles[0], title: `Sharing defaults B ${unique}`, purpose: "Workspace fallback and nonmember isolation", members: [handles[1]], related: [] },
    ];
    fixture.data_processing.approved_topics = fixture.topics.map((topic: { key: string }) => topic.key);
    const fixturePath = join(directory, "fixture.json");
    writeFileSync(fixturePath, JSON.stringify(fixture));
    const seeded = JSON.parse(run(["seed", "--fixture", fixturePath, "--json"]));
    const topic = seeded.topics.find((value: { key: string }) => value.key === `defaults-a-${unique}`).topic_id as string;
    const other = seeded.topics.find((value: { key: string }) => value.key === `defaults-b-${unique}`).topic_id as string;
    const adminId = seeded.people.find((value: { handle: string }) => value.handle === handles[1]).account_id as string;
    cleanupTopic = topic;
    for (const handle of handles) originalDesignations.set(handle, getPolicy(handle, topic).can_edit);
    // Workspace reads are administrator-only. Bootstrap through the trusted CLI
    // only if needed, then restore all three roles before testing authorization.
    if (!originalDesignations.get(handles[1])) run(["admin", "sharing", "admin", "add", "--as", handles[0], "--account", handles[1]]);
    const initialWorkspace = getPolicy(handles[1]);
    expect(initialWorkspace).toEqual({
      workspace_default: initialWorkspace.workspace_default,
      topic_default: null,
      effective_default: initialWorkspace.workspace_default,
      source: initialWorkspace.workspace_default === null ? null : "Workspace default",
      can_edit: true,
    });
    for (const handle of handles) {
      if (handle === handles[1] || originalDesignations.get(handle)) run(["admin", "sharing", "admin", "remove", "--as", handles[0], "--account", handle]);
    }
    const baseline: Policy = { ...initialWorkspace, can_edit: false };
    const [owner, admin, member] = await Promise.all(contexts.map(context => context.newPage()));
    await Promise.all([owner, admin, member].map((page, index) => signIn(page, handles[index], passwords[index]!)));

    // Topic ownership grants no designation. Unset policy requires explicit
    // choices; otherwise the exact CLI effective default and source must appear.
    expect(getPolicy(handles[0], topic)).toEqual(baseline);
    await owner.goto(`/topic/${topic}`); await ready(owner);
    const materialForm = await form(owner, "Register material");
    const stanceForm = await form(owner, "Record stance");
    for (const [target, label] of [[materialForm, "Audience"], [stanceForm, "Visibility"]] as const) {
      await expectSharingSelection(target, label, baseline);
    }
    const oldTitle = `Old private material ${unique}`;
    const oldBody = `Old private body ${unique}`;
    const oldReason = `Old private stance ${unique}`;
    const oldQuestion = `Old private AI question ${unique}`;
    const oldInsight = `Old private insight ${unique}`;
    await materialForm.getByLabel("Material title").fill(oldTitle);
    await materialForm.getByLabel("Material file").setInputFiles({ name: "old-private.md", mimeType: "text/markdown", buffer: Buffer.from(oldBody) });
    await materialForm.getByRole("combobox", { name: "Audience", exact: true }).selectOption({ label: "Only me" });
    const oldMaterial = await commit(owner, materialForm, "Register material", "submit_workbench");
    await stanceForm.getByRole("combobox", { name: "Position", exact: true }).selectOption("Undecided");
    await stanceForm.getByRole("combobox", { name: "Visibility", exact: true }).selectOption({ label: "Only me" });
    await stanceForm.getByLabel("Reason", { exact: true }).fill(oldReason);
    const oldStance = await commit(owner, stanceForm, "Record stance", "submit_understanding");
    await privateAi(owner, oldQuestion, oldInsight);
    const oldOwner = await snapshots(owner, topic);
    expect(oldOwner.workbench.materials).toEqual(expect.arrayContaining([expect.objectContaining({ material_id: oldMaterial.target_id, audience: "Only me" })]));
    expect(oldOwner.understanding.my_stances).toEqual(expect.arrayContaining([expect.objectContaining({ stance_id: oldStance.target_id, audience: "Holder", reason: oldReason })]));
    expect(oldOwner.ai[3].turns).toHaveLength(1);
    expect(oldOwner.ai[3].insights).toHaveLength(1);
    expect(oldOwner.ai[3].summaries).toHaveLength(1);
    const oldMember = await snapshots(member, topic);
    const oldAdmin = await snapshots(admin, topic);
    expect(oldMember.ai[3]).toBeNull(); expect(oldAdmin.ai[3]).toBeNull();

    // CLI is the designation trust boundary, not --as on an ordinary policy
    // write. Unknown handles and UUIDs are not silently made Human accounts.
    for (const handle of [handles[0], handles[2]]) {
      fails(["admin", "sharing", "default", "set", "--as", handle, "--topic", topic, "--audience", "Topic members"]);
      expect(getPolicy(handle, topic)).toEqual(baseline);
    }
    fails(["admin", "sharing", "admin", "add", "--as", handles[0], "--account", randomUUID()]);
    fails(["admin", "sharing", "admin", "add", "--as", `absent-${unique}`, "--account", handles[1]]);
    expect(getPolicy(handles[1], topic)).toEqual(baseline);
    expect(run(["admin", "sharing", "admin", "add", "--as", handles[0], "--account", handles[1]]).trim()).toBe(`sharing admin add recorded for ${adminId}`);
    expect(getPolicy(handles[1])).toEqual({ ...baseline, can_edit: true });
    fails(["admin", "sharing", "default", "get", "--as", handles[0]]);

    // S-12 reads expose precisely the policy DTO, never an administrator roster.
    const initialRead = admin.waitForResponse(response => response.url().includes("/api/read_sharing_policy") && response.ok());
    await admin.getByRole("link", { name: "Sharing settings", exact: true }).click();
    await expect(admin).toHaveURL(new RegExp(`/topics/${topic}/sharing-settings$`));
    expect(await (await initialRead).json()).toEqual({ ...baseline, can_edit: true });
    await expect(admin.getByRole("heading", { name: "Sharing settings", exact: true })).toBeVisible();
    await expect(admin.getByText("Workspace means this entire deployment: one shared default, not separate workspaces or tenants.", { exact: true })).toBeVisible();
    const workspaceForm = admin.getByRole("form", { name: "Workspace sharing default", exact: true });
    await expect(workspaceForm).toBeVisible();
    const firstWorkspace = initialWorkspace.workspace_default === "Only me" ? "Topic members" : "Only me";
    const write = await savePolicy(admin, "Workspace", firstWorkspace);
    expect(JSON.parse(write.postData()!).request).toEqual({ command_id: expect.stringMatching(/^[0-9a-f-]{36}$/), topic_id: topic, scope: "Workspace", audience: firstWorkspace });
    expect(getPolicy(handles[1])).toEqual({ workspace_default: firstWorkspace, topic_default: null, effective_default: firstWorkspace, source: "Workspace default", can_edit: true });
    await preselection(owner, topic, firstWorkspace, "Workspace default");
    await preselection(admin, other, firstWorkspace, "Workspace default");
    // Keep the privacy/ceiling checks below on a private workspace default.
    // This second transition is needed only when the first real flip was public.
    if (firstWorkspace === "Topic members") {
      await admin.goto(`/topics/${topic}/sharing-settings`);
      await expect(admin.getByRole("form", { name: "Workspace sharing default", exact: true })).toBeVisible();
      await savePolicy(admin, "Workspace", "Only me");
      expect(getPolicy(handles[1])).toEqual({ workspace_default: "Only me", topic_default: null, effective_default: "Only me", source: "Workspace default", can_edit: true });
      await preselection(owner, topic, "Only me", "Workspace default");
      await preselection(admin, other, "Only me", "Workspace default");
    }
    const broaderMaterial = await form(admin, "Register material");
    await broaderMaterial.getByLabel("Material title").fill(`Broader explicit choice ${unique}`);
    await broaderMaterial.getByLabel("Material file").setInputFiles({ name: "broader.md", mimeType: "text/markdown", buffer: Buffer.from("Explicit topic-visible material") });
    await broaderMaterial.getByRole("combobox", { name: "Audience", exact: true }).selectOption({ label: "Topic members" });
    const broader = await commit(admin, broaderMaterial, "Register material", "submit_workbench");
    const broaderDto = await snapshots(admin, other);
    expect(broaderDto.workbench.materials.find((value: { material_id: string }) => value.material_id === broader.target_id).audience).toBe("Topic members");
    await admin.goto(`/topics/${topic}/sharing-settings`);
    await expect(admin.getByRole("form", { name: "Topic sharing default", exact: true })).toBeVisible();

    // An ordinary member and the topic owner cannot forge a policy write,
    // even if a submitted body claims the persisted administrator's identity.
    for (const [page, handle] of [[owner, handles[0]], [member, handles[2]]] as const) {
      const before = getPolicy(handles[1], topic);
      await page.goto(`/topics/${topic}/sharing-settings`);
      await expect(page.getByText("Only designated sharing administrators can change defaults.", { exact: true })).toBeVisible();
      await expect(page.getByRole("form", { name: /sharing default/ })).toHaveCount(0);
      const result = await replay(page, write, { request: { command_id: randomUUID(), topic_id: topic, scope: "Topic", audience: "Topic members" }, principal: { actor: { kind: "Human", id: adminId } } });
      expect(result.ok).toBe(false);
      fails(["admin", "sharing", "default", "set", "--as", handle, "--audience", "Topic members"]);
      fails(["admin", "sharing", "default", "set", "--as", handle, "--topic", topic, "--audience", "Topic members"]);
      expect(getPolicy(handles[1], topic)).toEqual(before);
    }
    fails(["admin", "sharing", "default", "set", "--as", handles[1], "--audience", "Everyone"]);
    expect(getPolicy(handles[1])).toEqual({ workspace_default: "Only me", topic_default: null, effective_default: "Only me", source: "Workspace default", can_edit: true });

    // A topic override wins only for that topic; the fallback remains visible
    // and both choices remain editable (the default is not a sharing ceiling).
    await savePolicy(admin, "Topic", "Topic members");
    expect(getPolicy(handles[1], topic)).toEqual({ workspace_default: "Only me", topic_default: "Topic members", effective_default: "Topic members", source: "Topic default", can_edit: true });
    expect(getPolicy(handles[1], other)).toEqual({ workspace_default: "Only me", topic_default: null, effective_default: "Only me", source: "Workspace default", can_edit: true });
    await expect(admin.locator("dt").filter({ hasText: /^Effective default$/ }).locator("+ dd")).toHaveText("Topic members");
    await expect(admin.locator("dt").filter({ hasText: /^Source$/ }).locator("+ dd")).toHaveText("Topic default");
    await expect(admin.locator("dt").filter({ hasText: /^Workspace default$/ }).locator("+ dd")).toHaveText("Only me");
    await preselection(owner, topic, "Topic members", "Topic default");
    const newMaterial = await form(owner, "Register material");
    await newMaterial.getByLabel("Material title").fill(`Editable private choice ${unique}`);
    await newMaterial.getByLabel("Material file").setInputFiles({ name: "explicit-private.md", mimeType: "text/markdown", buffer: Buffer.from(`Explicit private body ${unique}`) });
    await newMaterial.getByRole("combobox", { name: "Audience", exact: true }).selectOption({ label: "Only me" });
    const newStance = await form(owner, "Record stance");
    await newStance.getByRole("combobox", { name: "Position", exact: true }).selectOption("Support");
    await newStance.getByRole("combobox", { name: "Visibility", exact: true }).selectOption({ label: "Only me" });
    await newStance.getByLabel("Reason", { exact: true }).fill(`Editable private stance ${unique}`);

    // Policy changes after form load do not replace concrete submitted values.
    // CLI sets are observable through the same S-12 read, with command replay.
    const command = randomUUID();
    const setWorkspace = ["admin", "sharing", "default", "set", "--as", handles[1], "--audience", "Topic members", "--command-id", command];
    expect(run(setWorkspace).trim()).toBe("sharing default recorded");
    expect(run(setWorkspace).trim()).toBe("sharing default recorded");
    fails(["admin", "sharing", "default", "set", "--as", handles[1], "--audience", "Only me", "--command-id", command]);
    expect(getPolicy(handles[1], other)).toEqual({ workspace_default: "Topic members", topic_default: null, effective_default: "Topic members", source: "Workspace default", can_edit: true });
    await expect(newMaterial.getByRole("combobox", { name: "Audience", exact: true })).toHaveValue("Only me");
    await expect(newStance.getByRole("combobox", { name: "Visibility", exact: true })).toHaveValue("Holder");

    // Widening defaults alone changes no old content or per-viewer DTO at all.
    // Only a read timestamp is omitted, not persisted versions or access data.
    expect(await snapshots(owner, topic, false)).toEqual(oldOwner);
    expect(await snapshots(member, topic)).toEqual(oldMember);
    expect(await snapshots(admin, topic)).toEqual(oldAdmin);
    const materialRequest = owner.waitForRequest(request => request.url().includes("submit_workbench") && request.method() === "POST");
    const explicit = await commit(owner, newMaterial, "Register material", "submit_workbench");
    expect(JSON.parse((await materialRequest).postData()!).request.action.RegisterMaterial.audience).toBe("Only me");
    const stanceRequest = owner.waitForRequest(request => request.url().includes("submit_understanding") && request.method() === "POST");
    const stance = await commit(owner, newStance, "Record stance", "submit_understanding");
    expect(JSON.parse((await stanceRequest).postData()!).request.action.RecordStance.audience).toBe("Holder");
    const currentOwner = await snapshots(owner, topic);
    expect(currentOwner.workbench.materials.find((value: { material_id: string }) => value.material_id === explicit.target_id).audience).toBe("Only me");
    expect(currentOwner.understanding.my_stances.find((value: { stance_id: string }) => value.stance_id === stance.target_id).audience).toBe("Holder");
    expect(currentOwner.ai).toEqual(oldOwner.ai);

    // With a public workspace default, a newly opened AI session, its summary
    // and saved insight still start private, without any automatic ItemShared.
    await preselection(member, topic, "Topic members", "Topic default");
    const newQuestion = `New private AI under public default ${unique}`;
    const newInsight = `New private insight under public default ${unique}`;
    await privateAi(member, newQuestion, newInsight);
    const currentMember = await snapshots(member, topic);
    expect(currentMember.ai[3].turns).toHaveLength(1);
    expect(currentMember.ai[3].insights).toHaveLength(1);
    expect(currentMember.ai[3].summaries).toHaveLength(1);
    const secrets = [oldTitle, oldBody, oldMaterial.target_id, oldReason, oldStance.target_id, oldQuestion, oldInsight, oldOwner.ai[3].session_id, oldOwner.ai[3].summaries[0].summary_id, explicit.target_id, stance.target_id, `Editable private choice ${unique}`, `Editable private stance ${unique}`];
    for (const page of [member, admin]) {
      const snapshot = await snapshots(page, topic);
      await noLeaks(page, secrets, snapshot);
      await expect(page.getByRole("region", { name: "Shared with you", exact: true })).toContainText("Nothing has been shared with you in this topic.");
    }
    await noLeaks(owner, [newQuestion, newInsight, currentMember.ai[3].session_id, currentMember.ai[3].summaries[0].summary_id], await snapshots(owner, topic));
    await noLeaks(admin, [newQuestion, newInsight, currentMember.ai[3].session_id, currentMember.ai[3].summaries[0].summary_id], await snapshots(admin, topic));

    // The policy for a nonmember's real topic is indistinguishable from an
    // absent topic, in S-12's UI, title/accessibility and read RPC response.
    const unavailable = [];
    for (const id of [other, randomUUID()]) {
      const response = member.waitForResponse(response => response.url().includes("/api/read_sharing_policy"));
      await member.goto(`/topics/${id}/sharing-settings`);
      await expect(member.getByRole("heading", { name: "Topic unavailable", exact: true })).toBeVisible();
      const denied = await response;
      expect(denied.ok()).toBe(false);
      unavailable.push({ text: await member.locator("body").innerText(), aria: await member.locator("body").ariaSnapshot(), title: await member.title(), status: denied.status(), dto: await denied.text() });
      await expect(member.getByRole("form")).toHaveCount(0);
    }
    expect(unavailable[0]).toEqual(unavailable[1]);
    fails(["admin", "sharing", "default", "get", "--as", handles[2], "--topic", other]);

    // Revocation immediately removes edit capability and prevents further writes.
    expect(run(["admin", "sharing", "admin", "remove", "--as", handles[0], "--account", handles[1]]).trim()).toBe(`sharing admin remove recorded for ${adminId}`);
    const afterRevoke = getPolicy(handles[1], topic);
    expect(afterRevoke).toEqual({ workspace_default: "Topic members", topic_default: "Topic members", effective_default: "Topic members", source: "Topic default", can_edit: false });
    fails(["admin", "sharing", "default", "set", "--as", handles[1], "--topic", topic, "--audience", "Only me"]);
    expect(getPolicy(handles[1], topic)).toEqual(afterRevoke);
    await admin.goto(`/topics/${topic}/sharing-settings`);
    await expect(admin.getByText("Only designated sharing administrators can change defaults.", { exact: true })).toBeVisible();
    await expect(admin.getByRole("form", { name: /sharing default/ })).toHaveCount(0);
  } finally {
    for (const [handle, wasDesignated] of originalDesignations) {
      if (getPolicy(handle, cleanupTopic).can_edit !== wasDesignated) {
        run(["admin", "sharing", "admin", wasDesignated ? "add" : "remove", "--as", handles[0], "--account", handle]);
      }
    }
    await Promise.all(contexts.map(context => context.close()));
    rmSync(directory, { recursive: true, force: true });
  }
});

function run(args: string[]): string {
  return execFileSync(cli!, args, { encoding: "utf8", env: process.env, stdio: ["ignore", "pipe", "pipe"] });
}
function fails(args: string[]) {
  const result = spawnSync(cli!, args, { encoding: "utf8", env: process.env, stdio: ["ignore", "pipe", "pipe"] });
  expect(result.error).toBeUndefined();
  expect(result.status).not.toBeNull();
  expect(result.status).not.toBe(0);
}
function getPolicy(handle: string, topic?: string): Policy {
  return readPolicy(cli!, handle, topic);
}
async function signIn(page: Page, handle: string, password: string) {
  page.setDefaultTimeout(15_000);
  await page.goto("/login");
  await page.getByRole("textbox", { name: "Account handle" }).fill(handle);
  await page.getByLabel("Password", { exact: true }).fill(password);
  await page.getByRole("button", { name: "Sign in", exact: true }).click();
  await page.waitForURL("**/");
  await expect(page.locator('main[data-hydrated="true"]')).toBeVisible();
}
async function ready(page: Page) {
  await expect(page.locator('[data-component="topic-workbench"][data-hydrated="true"]')).toBeVisible();
  await expect(page.locator('[data-component="alignment-record"][data-hydrated="true"]')).toBeVisible();
}
async function form(page: Page, name: string): Promise<Locator> {
  const disclosure = page.locator("details").filter({ has: page.locator(":scope > summary", { hasText: new RegExp(`^${name}$`) }) });
  if (!(await disclosure.evaluate(element => (element as HTMLDetailsElement).open))) await disclosure.locator(":scope > summary").click();
  return disclosure.getByRole("form", { name, exact: true });
}
async function commit(page: Page, target: Locator, name: string, endpoint: string): Promise<{ target_id: string }> {
  const [response] = await Promise.all([
    page.waitForResponse(response => response.url().includes(endpoint) && response.request().method() === "POST"),
    target.getByRole("button", { name, exact: true }).click(),
  ]);
  expect(response.ok()).toBe(true);
  await expect(target.getByRole("status")).toHaveText("Committed.");
  return response.json();
}
async function preselection(page: Page, topic: string, audience: string, source: string) {
  await page.goto(`/topic/${topic}`); await ready(page);
  const material = await form(page, "Register material");
  const stance = await form(page, "Record stance");
  const policy = getPolicy(handles[0], topic);
  expect(policy.effective_default).toBe(audience);
  expect(policy.source).toBe(source);
  await expectSharingSelection(material, "Audience", policy);
  await expectSharingSelection(stance, "Visibility", policy);
}
async function savePolicy(page: Page, scope: "Workspace" | "Topic", audience: string): Promise<Request> {
  const target = page.getByRole("form", { name: `${scope} sharing default`, exact: true });
  const current = getPolicy(handles[1], new URL(page.url()).pathname.split("/")[2]);
  expect(scope === "Workspace" ? current.workspace_default : current.topic_default).not.toBe(audience);
  await target.getByRole("combobox", { name: `${scope} audience`, exact: true }).selectOption({ label: audience });
  const [response] = await Promise.all([
    page.waitForResponse(response => response.url().includes("/api/set_sharing_default") && response.request().method() === "POST"),
    target.getByRole("button", { name: `Save ${scope.toLowerCase()} default`, exact: true }).click(),
  ]);
  expect(response.ok()).toBe(true);
  await expect(page.getByRole("status").filter({ hasText: /^Sharing default saved\.$/ }).first()).toBeVisible();
  return response.request();
}
async function replay(page: Page, request: Request, body: unknown) {
  return page.evaluate(async input => {
    const response = await fetch(input.url, { method: input.method, headers: { "Content-Type": input.contentType }, body: JSON.stringify(input.body) });
    return { ok: response.ok, status: response.status, text: await response.text() };
  }, { url: request.url(), method: request.method(), contentType: request.headers()["content-type"] ?? "application/json", body });
}
async function privateAi(page: Page, question: string, insight: string) {
  await page.getByRole("button", { name: "Open private session", exact: true }).click();
  await expect(page.getByRole("button", { name: "Ask privately", exact: true })).toBeEnabled();
  await page.getByRole("textbox", { name: "Question", exact: true }).fill(question);
  const [answer] = await Promise.all([
    page.waitForResponse(response => response.url().includes("ask_topic_ai") && response.request().method() === "POST"),
    page.getByRole("button", { name: "Ask privately", exact: true }).click(),
  ]);
  expect(answer.ok()).toBe(true);
  await expect(page.getByRole("textbox", { name: "Question", exact: true })).toHaveValue("");
  await page.getByRole("textbox", { name: "Insight", exact: true }).fill(insight);
  await page.getByRole("button", { name: "Save insight", exact: true }).click();
  await expect(page.getByRole("textbox", { name: "Insight", exact: true })).toHaveValue("");
  await page.getByRole("checkbox", { name: "Include Q&A 1", exact: true }).check();
  await page.getByRole("button", { name: "Generate summary", exact: true }).click();
  await expect(page.getByRole("heading", { name: "AI summary 1", exact: true })).toBeVisible();
}
async function snapshots(page: Page, topic: string, navigate = true) {
  let requests = snapshotRequests.get(page);
  if (navigate) {
    const reads = ["read_topic_workbench_reflected", "read_topic_understanding_reflected", "load_topic_ai_reflected"].map(endpoint => page.waitForResponse(response => response.url().includes(endpoint) && response.ok()));
    await page.goto(`/topic/${topic}`); await ready(page);
    requests = (await Promise.all(reads)).map(response => response.request());
    snapshotRequests.set(page, requests);
  }
  if (!requests) throw new Error("Capture the actual read RPCs before reading without navigation");
  const [workbench, understanding, ai] = await Promise.all(requests.map(async request => {
    const response = await replay(page, request, JSON.parse(request.postData()!));
    expect(response.ok).toBe(true);
    const reflected = JSON.parse(response.text);
    expect(reflected.status).toBe("ready");
    return reflected.value;
  }));
  delete workbench.read_at_micros;
  delete understanding.read_at_micros;
  return { workbench, understanding, ai };
}
async function noLeaks(page: Page, secrets: string[], dto: unknown) {
  for (const surface of [await page.content(), await page.locator("body").ariaSnapshot(), await page.title(), JSON.stringify(dto)]) {
    for (const secret of secrets) expect(surface).not.toContain(secret);
  }
}
