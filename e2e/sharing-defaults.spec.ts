import { spawnSync } from "node:child_process";
import { mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { randomUUID } from "node:crypto";
import { expect, test } from "@playwright/test";
import type { Page, Request } from "@playwright/test";
import { expectSharingSelection, getPolicy as readPolicy } from "./sharing-policy";
import type { Policy } from "./sharing-policy";
import {
  areaRoot, atBothWidths, canEditDefaults, countPosts, endpointCommit, expectExperienceFloor, expectFieldProblems, expectFormStatus, form, formOpener, formRegion, formUnknown, goToArea, jobCommit,
  impactSubmit,
  loseNextResponse, notSubmitted, onDemandUnit, onlyAdminsCanEdit, openEvidence, openSession, openTopic, openUnderstanding, permissionRow, readySettings, readyWithUnderstanding,
  refusedTopicRead, replay, routes, run, seedTopicAccounts, settingsCommit, sharingDefaultForm, sharingPanel, signIn, submitForm,
} from "./support";

const cli = process.env.IDEAPOT_CLI;
const handles = ["tracer_owner", "tracer_observer", "tracer_consultant"];
const passwords = [process.env.TRACER_OWNER_PASSWORD, process.env.TRACER_OBSERVER_PASSWORD, process.env.TRACER_CONSULTANT_PASSWORD];
if (!cli || passwords.some(value => !value)) throw new Error("Set IDEAPOT_CLI and all three TRACER account passwords");

// The settings' sharing panel sentences (crates/web/src/i18n/en.rs): its note, its past content row, its default row without a default and the
// one field rule of both sharing default forms.
const scopeNote = "Workspace means this entire deployment: one shared default, not separate workspaces or tenants. Topic defaults override the workspace default. Defaults only preselect visibility for new materials and stances; you can change that selection before submitting.";
const pastContent = "Changing defaults does not change existing materials, stances, shares, or AI conversations. AI conversations, summaries, and session insights still start private and require explicit sharing.";
const noDefault = "No sharing default is set. Choose explicitly.";
const chooseAudience = "Choose Only me or Topic members.";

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
    // Material registration is on the evidence and claims area, stances on the understanding area.
    await openEvidence(owner, topic);
    const materialForm = await form(owner, "Register material");
    await expectSharingSelection(materialForm, "Audience", baseline);
    const oldTitle = `Old private material ${unique}`;
    const oldBody = `Old private body ${unique}`;
    const oldReason = `Old private stance ${unique}`;
    const oldQuestion = `Old private AI question ${unique}`;
    const oldInsight = `Old private insight ${unique}`;
    await materialForm.getByLabel("Material title").fill(oldTitle);
    await materialForm.getByLabel("Material file").setInputFiles({ name: "old-private.md", mimeType: "text/markdown", buffer: Buffer.from(oldBody) });
    await materialForm.getByRole("combobox", { name: "Audience", exact: true }).selectOption({ label: "Only me" });
    const oldMaterial = await submitForm(owner, materialForm, "Register material", endpointCommit("submit_workbench"));
    await goToArea(owner, "understanding");
    const stanceForm = await form(owner, "Record stance");
    await expectSharingSelection(stanceForm, "Visibility", baseline);
    await stanceForm.getByRole("combobox", { name: "Position", exact: true }).selectOption("Undecided");
    await stanceForm.getByRole("combobox", { name: "Visibility", exact: true }).selectOption({ label: "Only me" });
    await stanceForm.getByLabel("Reason", { exact: true }).fill(oldReason);
    const oldStance = await submitForm(owner, stanceForm, "Record stance", endpointCommit("submit_understanding"));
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

    // S-12 reads expose precisely the policy DTO, never an administrator roster. Settings is the navigation's workspace group entry while a
    // topic is open; its first visit in the frame starts the policy read (its body taken as it arrives).
    await goToArea(admin, "overview");
    let initialPolicy: Policy | undefined;
    const initialRead = admin.waitForResponse(async response => {
      if (!response.url().includes("/api/read_sharing_policy") || !response.ok()) return false;
      initialPolicy = await response.json().catch(() => undefined) as Policy | undefined;
      return initialPolicy !== undefined;
    });
    await goToArea(admin, "settings");
    await expect(admin).toHaveURL(new RegExp(`/topics/${topic}/sharing-settings$`));
    const policyRead = (await initialRead).request();
    expect(initialPolicy).toEqual({ ...baseline, can_edit: true });
    await expect(areaRoot(admin, "settings").getByRole("heading", { level: 2, name: "Settings", exact: true })).toBeVisible();
    await expect(sharingPanel(admin).getByText(scopeNote, { exact: true })).toBeVisible();
    await expectPanel(admin, { ...baseline, can_edit: true });
    await expect(formOpener(sharingPanel(admin), sharingDefaultForm("Workspace"))).toBeVisible();
    const firstWorkspace = initialWorkspace.workspace_default === "Only me" ? "Topic members" : "Only me";
    const write = await savePolicy(admin, "Workspace", firstWorkspace);
    expect(JSON.parse(write.postData()!).request).toEqual({ command_id: expect.stringMatching(/^[0-9a-f-]{36}$/), topic_id: topic, scope: "Workspace", audience: firstWorkspace });
    expect(getPolicy(handles[1])).toEqual({ workspace_default: firstWorkspace, topic_default: null, effective_default: firstWorkspace, source: "Workspace default", can_edit: true });
    await preselection(owner, topic, firstWorkspace, "Workspace default");
    await preselection(admin, other, firstWorkspace, "Workspace default");
    // Keep the privacy/ceiling checks below on a private workspace default.
    // This second transition is needed only when the first real flip was public.
    if (firstWorkspace === "Topic members") {
      await admin.goto(routes.sharingSettings(topic));
      await expect(formOpener(sharingPanel(admin), sharingDefaultForm("Workspace"))).toBeVisible();
      await savePolicy(admin, "Workspace", "Only me");
      expect(getPolicy(handles[1])).toEqual({ workspace_default: "Only me", topic_default: null, effective_default: "Only me", source: "Workspace default", can_edit: true });
      await preselection(owner, topic, "Only me", "Workspace default");
      await preselection(admin, other, "Only me", "Workspace default");
    }
    const broaderMaterial = await form(admin, "Register material");
    await broaderMaterial.getByLabel("Material title").fill(`Broader explicit choice ${unique}`);
    await broaderMaterial.getByLabel("Material file").setInputFiles({ name: "broader.md", mimeType: "text/markdown", buffer: Buffer.from("Explicit topic-visible material") });
    await broaderMaterial.getByRole("combobox", { name: "Audience", exact: true }).selectOption({ label: "Topic members" });
    const broader = await submitForm(admin, broaderMaterial, "Register material", endpointCommit("submit_workbench"));
    const broaderDto = await snapshots(admin, other);
    expect(broaderDto.workbench.materials.find((value: { material_id: string }) => value.material_id === broader.target_id).audience).toBe("Topic members");
    await admin.goto(routes.sharingSettings(topic));
    await expect(formOpener(sharingPanel(admin), sharingDefaultForm("Topic"))).toBeVisible();

    // An ordinary member and the topic owner have no control to change a default (the panel says who can), and cannot forge a policy
    // write, even if a submitted body claims the persisted administrator's identity.
    for (const [page, handle] of [[owner, handles[0]], [member, handles[2]]] as const) {
      const before = getPolicy(handles[1], topic);
      await page.goto(routes.sharingSettings(topic));
      await readySettings(page);
      await expect(permissionRow(sharingPanel(page), "Who can change them")).toHaveText(onlyAdminsCanEdit);
      for (const scope of ["Workspace", "Topic"] as const) await expect(formOpener(sharingPanel(page), sharingDefaultForm(scope))).toHaveCount(0);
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
    await expectPanel(admin, getPolicy(handles[1], topic));
    await expect(permissionRow(sharingPanel(admin), "Default")).toHaveText("Topic members (Topic default)");
    await expect(permissionRow(sharingPanel(admin), "Workspace default")).toHaveText("Only me");
    await preselection(owner, topic, "Topic members", "Topic default");
    const newMaterial = await form(owner, "Register material");
    await newMaterial.getByLabel("Material title").fill(`Editable private choice ${unique}`);
    await newMaterial.getByLabel("Material file").setInputFiles({ name: "explicit-private.md", mimeType: "text/markdown", buffer: Buffer.from(`Explicit private body ${unique}`) });
    await newMaterial.getByRole("combobox", { name: "Audience", exact: true }).selectOption({ label: "Only me" });
    // The stance form is on the understanding area: a second tab of the same session holds its draft while this one keeps the material draft.
    const stancePage = await owner.context().newPage();
    await openUnderstanding(stancePage, topic, readyWithUnderstanding);
    const newStance = await form(stancePage, "Record stance");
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
    const explicit = await submitForm(owner, newMaterial, "Register material", endpointCommit("submit_workbench"));
    expect(JSON.parse((await materialRequest).postData()!).request.action.RegisterMaterial.audience).toBe("Only me");
    const stanceRequest = stancePage.waitForRequest(request => request.url().includes("submit_understanding") && request.method() === "POST");
    const stance = await submitForm(stancePage, newStance, "Record stance", endpointCommit("submit_understanding"));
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
      // The received shares are on the evidence and claims area.
      await goToArea(page, "evidence");
      await noLeaks(page, secrets, snapshot);
      await expect(page.getByRole("region", { name: "Shared with you", exact: true })).toContainText("Nothing has been shared with you in this topic.");
    }
    await noLeaks(owner, [newQuestion, newInsight, currentMember.ai[3].session_id, currentMember.ai[3].summaries[0].summary_id], await snapshots(owner, topic));
    await noLeaks(admin, [newQuestion, newInsight, currentMember.ai[3].session_id, currentMember.ai[3].summaries[0].summary_id], await snapshots(admin, topic));

    // The policy for a nonmember's real topic is indistinguishable from an absent topic: S-12's address is the frame's one refusal in the UI,
    // the title and the accessibility tree, the topic read answers alike, and so does the policy read RPC itself.
    const unavailable = [];
    for (const id of [other, randomUUID()]) {
      const refused = await refusedTopicRead(member, routes.sharingSettings(id), id);
      const denied = await replay(member, policyRead, { ...policyRead.postDataJSON(), topic_id: id });
      expect(denied.ok).toBe(false);
      unavailable.push({
        text: await member.locator("body").innerText(), aria: await member.locator("body").ariaSnapshot(), title: await member.title(), refused: refused.split(id).join(""),
        status: denied.status, dto: denied.text,
      });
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
    await admin.goto(routes.sharingSettings(topic));
    await readySettings(admin);
    await expect(permissionRow(sharingPanel(admin), "Who can change them")).toHaveText(onlyAdminsCanEdit);
    for (const scope of ["Workspace", "Topic"] as const) await expect(formOpener(sharingPanel(admin), sharingDefaultForm(scope))).toHaveCount(0);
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

test("an administrator changes a default from Settings with every problem at once, lands on the sharing panel and confirms a lost save with the same command", async ({ browser }) => {
  test.setTimeout(240_000);
  const directory = mkdtempSync(join(tmpdir(), "ideapot-sharing-settings-"));
  const context = await browser.newContext();
  const adminHandle = handles[1];
  let topic: string | undefined;
  let wasDesignated: boolean | undefined;
  let originalWorkspace: Policy["workspace_default"] | undefined;
  try {
    const unique = randomUUID();
    topic = seedTopicAccounts(directory, `sharing-settings-${unique}`, {
      owner: handles[0], title: `Sharing settings ${unique}`, purpose: "Change a sharing default from Settings", members: [adminHandle], related: [],
    }).topic;
    // Persisted deployment state first: the observer becomes a designated administrator only for this test.
    wasDesignated = getPolicy(adminHandle, topic).can_edit;
    if (!wasDesignated) run(["admin", "sharing", "admin", "add", "--as", handles[0], "--account", adminHandle]);
    const before = getPolicy(adminHandle, topic);
    originalWorkspace = before.workspace_default;
    expect(before).toMatchObject({ topic_default: null, can_edit: true });
    const admin = await context.newPage();
    await signIn(admin, adminHandle, passwords[1]!);
    await openTopic(admin, topic);
    await goToArea(admin, "settings");
    await expectPanel(admin, before);

    // An empty topic default reports its one problem, focuses the audience and sends nothing; the open form meets the floor at both widths.
    const saves = countPosts(admin, "set_sharing_default");
    const topicForm = await form(sharingPanel(admin), sharingDefaultForm("Topic"));
    const topicAudience = topicForm.getByRole("combobox", { name: "Topic audience", exact: true });
    await expect(topicAudience).toHaveValue("");
    await topicForm.getByRole("button", { name: "Save topic default", exact: true }).click();
    await expectFormStatus(admin, "settings-topic-default", notSubmitted(1));
    await expectFieldProblems([[topicAudience, chooseAudience]]);
    await expect(topicAudience).toBeFocused();
    expect(saves()).toBe(0);
    await atBothWidths(admin, areaRoot(admin, "settings"), () => expectExperienceFloor(onDemandUnit(admin, "settings-topic-default"), {
      present: [formOpener(sharingPanel(admin), sharingDefaultForm("Topic")), formRegion(admin, "settings-topic-default")],
    }));

    // Saved: the form closes, says so and the focus lands on the sharing panel once its read shows the topic default.
    await topicAudience.selectOption({ label: "Only me" });
    const saved = await impactSubmit<{ command_id: string; topic_id: string; scope: string; audience: string }, unknown>(
      admin, topicForm, sharingDefaultForm("Topic"), settingsCommit("set_sharing_default"),
    );
    expect(saved.payload.request).toEqual({ command_id: expect.stringMatching(/^[0-9a-f-]{36}$/), topic_id: topic, scope: "Topic", audience: "Only me" });
    expect(saves()).toBe(1);
    const afterTopic = getPolicy(adminHandle, topic);
    expect(afterTopic).toMatchObject({ topic_default: "Only me", effective_default: "Only me", source: "Topic default", can_edit: true });
    await expectPanel(admin, afterTopic);

    // A workspace default save commits but its answer is lost: the form stays open with its choice and the unknown outcome through an area move,
    // and the same submission sends the same command once; the policy holds the value once.
    const wanted = originalWorkspace === "Only me" ? "Topic members" : "Only me";
    const lostSave = await loseNextResponse(admin, "set_sharing_default");
    const workspaceForm = await form(sharingPanel(admin), sharingDefaultForm("Workspace"));
    const workspaceAudience = workspaceForm.getByRole("combobox", { name: "Workspace audience", exact: true });
    await workspaceAudience.selectOption({ label: wanted });
    await workspaceForm.getByRole("button", { name: "Save workspace default", exact: true }).click();
    const status = await expectFormStatus(admin, "settings-workspace-default", formUnknown);
    const lost = lostSave();
    expect(JSON.parse(lost.body).request).toMatchObject({ topic_id: topic, scope: "Workspace", audience: wanted });
    expect(getPolicy(adminHandle).workspace_default).toBe(wanted);
    await goToArea(admin, "overview");
    await goToArea(admin, "settings");
    await expect(formOpener(sharingPanel(admin), sharingDefaultForm("Workspace"))).toHaveAttribute("aria-expanded", "true");
    await expect(formRegion(admin, "settings-workspace-default")).toBeVisible();
    await expectFormStatus(admin, "settings-workspace-default", formUnknown);
    await expect(workspaceAudience.locator("option:checked")).toHaveText(wanted);
    await atBothWidths(admin, areaRoot(admin, "settings"), () => expectExperienceFloor(onDemandUnit(admin, "settings-workspace-default"), {
      present: [formOpener(sharingPanel(admin), sharingDefaultForm("Workspace")), formRegion(admin, "settings-workspace-default")],
    }));
    const posted = admin.waitForResponse(response => response.request().method() === "POST" && response.url().includes("set_sharing_default"));
    await impactSubmit(admin, workspaceForm, sharingDefaultForm("Workspace"), settingsCommit("set_sharing_default"));
    expect((await posted).request().postData()).toBe(lost.body);
    expect(saves()).toBe(3);
    await expect(status).toHaveCount(0);
    const afterWorkspace = getPolicy(adminHandle, topic);
    expect(afterWorkspace).toMatchObject({ workspace_default: wanted, topic_default: "Only me", effective_default: "Only me", source: "Topic default", can_edit: true });
    await expectPanel(admin, afterWorkspace);
  } finally {
    // Restore the deployment's workspace default (when it had one) and the observer's designation.
    if (originalWorkspace) run(["admin", "sharing", "default", "set", "--as", adminHandle, "--audience", originalWorkspace]);
    if (topic !== undefined && wasDesignated === false && getPolicy(adminHandle, topic).can_edit) {
      run(["admin", "sharing", "admin", "remove", "--as", handles[0], "--account", adminHandle]);
    }
    await context.close();
    rmSync(directory, { recursive: true, force: true });
  }
});

function fails(args: string[]) {
  const result = spawnSync(cli!, args, { encoding: "utf8", env: process.env, stdio: ["ignore", "pipe", "pipe"] });
  expect(result.error).toBeUndefined();
  expect(result.status).not.toBeNull();
  expect(result.status).not.toBe(0);
}
function getPolicy(handle: string, topic?: string): Policy {
  return readPolicy(cli!, handle, topic);
}
/** The effective default preselects the understanding area's stance form and the evidence and claims area's registration form; ends on the evidence and claims area. */
async function preselection(page: Page, topic: string, audience: string, source: string) {
  const policy = getPolicy(handles[0], topic);
  expect(policy.effective_default).toBe(audience);
  expect(policy.source).toBe(source);
  await openUnderstanding(page, topic, readyWithUnderstanding);
  await expectSharingSelection(await form(page, "Record stance"), "Visibility", policy);
  await goToArea(page, "evidence");
  await expectSharingSelection(await form(page, "Register material"), "Audience", policy);
}
/**
 * Opens the settings' `{scope} sharing default` form from its opener (a designated administrator's only), chooses `audience` and saves it: the
 * form closes, says so and the focus lands on the sharing panel once the policy read shows the value. Returns the request the browser sent.
 */
async function savePolicy(page: Page, scope: "Workspace" | "Topic", audience: string): Promise<Request> {
  const target = await form(sharingPanel(page), sharingDefaultForm(scope));
  const current = getPolicy(handles[1], new URL(page.url()).pathname.split("/")[2]);
  expect(scope === "Workspace" ? current.workspace_default : current.topic_default).not.toBe(audience);
  await target.getByRole("combobox", { name: `${scope} audience`, exact: true }).selectOption({ label: audience });
  const { request } = await impactSubmit(page, target, sharingDefaultForm(scope), settingsCommit("set_sharing_default"));
  return request;
}
/** The sharing panel's rows say who can change the defaults, the default and its source, both values and that past content does not change. */
async function expectPanel(page: Page, policy: Policy) {
  const panel = sharingPanel(page);
  await expect(permissionRow(panel, "Who can change them")).toHaveText(policy.can_edit ? canEditDefaults : onlyAdminsCanEdit);
  await expect(permissionRow(panel, "Default")).toHaveText(policy.effective_default === null ? noDefault : `${policy.effective_default} (${policy.source})`);
  await expect(permissionRow(panel, "Workspace default")).toHaveText(policy.workspace_default ?? "Not set");
  await expect(permissionRow(panel, "Topic default")).toHaveText(policy.topic_default ?? "Not set");
  await expect(permissionRow(panel, "Past content")).toHaveText(pastContent);
}
async function privateAi(page: Page, question: string, insight: string) {
  await openSession(page, "always");
  await expect(page.getByRole("button", { name: "Ask privately", exact: true })).toBeEnabled();
  await page.getByRole("textbox", { name: "Question", exact: true }).fill(question);
  const [answer] = await Promise.all([
    page.waitForResponse(response => response.url().includes("ask_topic_ai") && response.request().method() === "POST"),
    page.getByRole("button", { name: "Ask privately", exact: true }).click(),
  ]);
  expect(answer.ok()).toBe(true);
  await expect(page.getByRole("textbox", { name: "Question", exact: true })).toHaveValue("");
  const insightForm = await form(page, "Save insight");
  await insightForm.getByRole("textbox", { name: "Insight", exact: true }).fill(insight);
  await submitForm(page, insightForm, "Save insight", endpointCommit("save_private_insight"));
  await expect((await form(page, "Save insight")).getByRole("textbox", { name: "Insight", exact: true })).toHaveValue("");
  const summary = await form(page, "Generate summary");
  await summary.getByRole("checkbox", { name: "Include Q&A 1", exact: true }).check();
  await submitForm(page, summary, "Generate summary", jobCommit("generate_sharing_summary"));
  await expect(page.getByRole("heading", { name: "AI summary 1", exact: true })).toBeVisible();
}
async function snapshots(page: Page, topic: string, navigate = true) {
  let requests = snapshotRequests.get(page);
  if (navigate) {
    const reads = ["read_topic_workbench_reflected", "read_topic_understanding_reflected", "load_topic_ai_reflected"].map(endpoint => page.waitForResponse(response => response.url().includes(endpoint) && response.ok()));
    await openUnderstanding(page, topic, readyWithUnderstanding);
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
