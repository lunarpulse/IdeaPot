import { mkdtempSync, rmSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { randomUUID } from "node:crypto";
import { expect, test } from "@playwright/test";
import type { Browser, Page, Request } from "@playwright/test";
import {
  cliLive, commandId, conflict, decisionPanel, differ, disclosure, escape, events, executionCommit, executionItem, executions, executionsRead, fillRegistration, form,
  formOpener, formOutcome, formRegion, formStatus, formUnknown, holds, impactSubmit, live, missing, noLeaks, notificationKeys, officialContent, officialTopic,
  openOfficialView, probe, readAgainReflected, recordProgress, registerExecution, replay, run, goToArea, stateJudgment, summaryOf, uuid, refusalCode,
} from "./support";
import type { ExecutionCommand, ExecutionResult, OfficialTopic, StateJudgmentInput } from "./support";

const handles = ["tracer_owner", "tracer_observer", "tracer_consultant"] as const;
const passwords = [process.env.TRACER_OWNER_PASSWORD, process.env.TRACER_OBSERVER_PASSWORD, process.env.TRACER_CONSULTANT_PASSWORD];
if (!process.env.IDEAPOT_CLI || passwords.some(value => !value)) throw new Error("Set IDEAPOT_CLI and all three TRACER account passwords");

type Judgment = "maintain" | "restrict" | "stop" | "resume";
type Statement = { judge: string; judgment: Judgment; reason: string; conditions: string | null; review_condition: string; topic_version: number; stated_at_micros: number };
type Held = { round: number; judgment: Judgment; topic_version: number; held_at_micros: number; statements: Statement[] };
type Judge = { handle: string; owner: boolean; related: boolean; statement: Statement | null };
type Progress = { note: string; recorded_by: string; recorded_at_micros: number; completes: boolean };
type Execution = {
  number: number; version: number; name: string; description: string; assignee: string; registered_by: string; registered_at_micros: number;
  official_version: number; reversibility: "reversible" | "irreversible" | "unclassified"; treated_as_irreversible: boolean;
  state: "not_judged" | "maintained" | "restricted" | "stopped" | "resumed"; completed: boolean; progress: Progress[]; round: number;
  round_status: "not_stated" | "pending"; pending_reason: string | null; judges: Judge[]; held: Held[];
  viewer_may_record_progress: boolean; allowed_judgments: Judgment[];
};
type ExecutionsRead = {
  schema_version: number; topic_version: number; read_at_micros: number; current_official_version: number | null;
  viewer_may_register: boolean; assignable: string[]; executions: Execution[];
};
type RegisterRequest = { command_id: string; topic_id: string; official_version: number; name: string; description: string; assignee: string; reversibility: string };
type ProgressRequest = { command_id: string; topic_id: string; number: number; version: number; note: string; completes: boolean };
type JudgmentRequest = {
  command_id: string; topic_id: string; number: number; version: number; judgment: Judgment; reason: string; conditions: string | null; review_condition: string;
};
type Fixture = { directory: string; unique: string; pages: Page[]; official: OfficialTopic; close: () => Promise<void> };

// Exact S-09 execution strings (crates/web/src/{execution_records,impact_forms,i18n/en}.rs) and server refusals (crates/domain/src/execution.rs,
// crates/application/src/services/execution.rs).
const separate = "Executions are work the team records. Their states and judgments are separate from agreement and official content: maintaining an execution is not agreement.";
const onlyRelated = "Only related members can register executions.";
const notRecorder = "Only related members and the assignee can record progress.";
const notJudge = "Only the topic owner and related members can state a judgment on an execution.";
const stopped = "This execution is stopped.";
const conditionsRequired = "State the risk and conditions for this judgment.";
const conditionsHint = "Required for Maintain, Restrict and Resume.";
const stateLines = {
  not_judged: "Execution state: Not judged",
  maintained: "Execution state: Maintained",
  restricted: "Execution state: Restricted. The conditions are in the judgment that holds.",
  stopped: "Execution state: Stopped. Progress and completion are refused until every required judge states Resume.",
  resumed: "Execution state: Resumed",
};
const OWNER = "topic owner, related member";
const RELATED = "related member";
const said = (input: StateJudgmentInput) => `${input.reason} · Risk and conditions: ${input.conditions ?? "None stated"} · Review when: ${input.review}`;
const judgeLine = (handle: string, role: string, input?: StateJudgmentInput) => `${handle} (${role}) — ${input ? `${input.judgment}: ${said(input)}` : "not stated in this round"}`;
const heldLine = (handle: string, input: StateJudgmentInput) => `${handle}: ${said(input)}`;
const readKeys = ["assignable", "current_official_version", "executions", "read_at_micros", "schema_version", "topic_version", "viewer_may_register"];
const executionKeys = [
  "allowed_judgments", "assignee", "completed", "description", "held", "judges", "name", "number", "official_version", "pending_reason", "progress",
  "registered_at_micros", "registered_by", "reversibility", "round", "round_status", "state", "treated_as_irreversible", "version", "viewer_may_record_progress",
];
const requestKeys = ["assignee", "command_id", "description", "name", "official_version", "reversibility", "topic_id"];
const resultKeys = ["cursor", "held", "number", "version"];
const utc = "-?\\d{4,}-\\d{2}-\\d{2} \\d{2}:\\d{2}:\\d{2} UTC";

/** The header's `Read again` on the impact area: the executions read its executions section then applied. */
const read = (page: Page) => readAgainReflected<ExecutionsRead>(page, executions(page), "read_executions_reflected");
/** A read without the per-viewer fields and the read time, to compare what members see. */
const shared = (value: ExecutionsRead) => ({
  ...value, read_at_micros: 0, viewer_may_register: false, assignable: [],
  executions: value.executions.map(execution => ({ ...execution, viewer_may_record_progress: false, allowed_judgments: [] })),
});
/** The read's text without the test's own UUID marker, which every name and note carries. */
const withoutMarker = (value: ExecutionsRead, unique: string) => JSON.stringify(value).split(unique).join("");

test("related members register executions every member reads live, the assignee records progress, and executions stay out of S-08 and the official view", async ({ browser }) => {
  test.setTimeout(240_000);
  const fixture = await setup(browser, "register");
  try {
    const [owner, observer, consultant] = fixture.pages;
    const { unique } = fixture;
    const { topic } = fixture.official;
    await probe(consultant);

    // The unrelated member reads the empty section but is offered no registration.
    const intro = executions(consultant);
    await expect(intro.getByRole("heading", { level: 2, name: "Executions", exact: true })).toBeVisible();
    await expect(intro.locator("#executions-separate")).toHaveText(separate);
    await expect(intro.getByText("No executions recorded.", { exact: true })).toBeVisible();
    const registerOpener = formOpener(executions(observer), "Register execution");
    await expect(registerOpener).toHaveCount(1, live);
    await expect(registerOpener).toHaveAttribute("aria-expanded", "false");
    await expect(intro.getByText(onlyRelated, { exact: true })).toBeVisible();
    await expect(formOpener(intro, "Register execution")).toHaveCount(0);

    // The related observer registers three executions linked to the current official version.
    const inputs = [
      { name: `Pilot rollout ${unique}`, description: `Roll the pilot out to the first two teams ${unique}`, assignee: handles[0], reversibility: "reversible" as const },
      { name: `Vendor contract ${unique}`, description: `Sign the pilot vendor contract ${unique}`, assignee: handles[0], reversibility: "irreversible" as const },
      { name: `Data migration ${unique}`, description: `Move the pilot records ${unique}`, assignee: handles[1], reversibility: "unclassified" as const },
    ];
    const first = await registerExecution<RegisterRequest>(observer, inputs[0]);
    expect(Object.keys(first.payload.request).sort()).toEqual(requestKeys);
    expect(first.payload.request).toEqual({ command_id: commandId, topic_id: topic, official_version: 1, ...inputs[0] });
    expect(Object.keys(first.result).sort()).toEqual(resultKeys);
    expect(first.result).toMatchObject({ number: 1, held: null });

    // The second registration commits but its response is lost. The form stays open with its inputs and the unknown line through Read
    // again, and its same submission resends the exact retained request, which returns the original receipt and records nothing new.
    await expect(executionItem(observer, 1)).toBeVisible();
    let lost: { body: string | null; ok: boolean; text: string } | undefined;
    await observer.route("**/*register_execution*", async route => {
      const response = await route.fetch();
      lost = { body: route.request().postData(), ok: response.ok(), text: await response.text() };
      await route.abort("failed");
    }, { times: 1 });
    const lostForm = await fillRegistration(observer, inputs[1]);
    const submit = lostForm.getByRole("button", { name: "Register execution", exact: true });
    await submit.click();
    const unknown = formStatus(observer, "register-execution");
    await expect(unknown).toHaveText(formUnknown);
    await expect(unknown).toHaveAttribute("role", "alert");
    expect(lost).toBeDefined();
    expect(lost!.ok, lost!.text).toBe(true);
    expect(lost!.body).not.toBeNull();
    const lostRequest = JSON.parse(lost!.body!).request as RegisterRequest;
    expect(lostRequest).toEqual({ command_id: commandId, topic_id: topic, official_version: 1, ...inputs[1] });
    expect(lostRequest.command_id).not.toBe(first.payload.request.command_id);
    const lostResult = JSON.parse(lost!.text) as ExecutionResult;
    expect(Object.keys(lostResult).sort()).toEqual(resultKeys);
    expect(lostResult).toMatchObject({ number: 2, held: null });
    const committed = await read(observer);
    expect(committed.executions.map(execution => [execution.number, execution.name])).toEqual([[1, inputs[0].name], [2, inputs[1].name]]);
    await expect(registerOpener).toHaveAttribute("aria-expanded", "true");
    await expect(formRegion(observer, "register-execution")).toBeVisible();
    await expect(unknown).toHaveText(formUnknown);
    await expect(lostForm.getByRole("textbox", { name: "Execution name", exact: true })).toHaveValue(inputs[1].name);
    await expect(lostForm.getByRole("textbox", { name: "Description", exact: true })).toHaveValue(inputs[1].description);
    await expect(lostForm.getByRole("combobox", { name: "Assignee", exact: true })).toHaveValue(inputs[1].assignee);
    await expect(lostForm.getByRole("combobox", { name: "Reversibility", exact: true })).toHaveValue(inputs[1].reversibility);
    await expect(submit).toBeEnabled();
    const registered = await impactSubmit<RegisterRequest, ExecutionResult>(observer, lostForm, "Register execution", executionCommit("register_execution"));
    expect(registered.request.postData()).toBe(lost!.body);
    expect(registered.result).toEqual(lostResult);
    await expect(formOutcome(observer, "register-execution")).toHaveText("Execution 2 registered.");
    await expect(executionItem(observer, 2)).toBeFocused();
    await expect(registerOpener).toHaveAttribute("aria-expanded", "false");
    await expect(unknown).toHaveCount(0);
    const confirmed = await read(observer);
    expect(confirmed.executions.map(execution => [execution.number, execution.name, execution.registered_by])).toEqual([
      [1, inputs[0].name, handles[1]], [2, inputs[1].name, handles[1]],
    ]);
    await expect(executions(observer).locator("#execution-list > li")).toHaveCount(2);

    const last = await registerExecution<RegisterRequest>(observer, inputs[2]);
    expect(last.result).toMatchObject({ number: 3, held: null });
    expect([first.payload.request.command_id, lostRequest.command_id]).not.toContain(last.payload.request.command_id);

    // Every member, related or not, sees the three executions without reloading.
    const reversibility = ["Reversible", "Irreversible", "Unclassified — treated as irreversible"];
    for (const page of fixture.pages) {
      for (const [index, input] of inputs.entries()) {
        const n = index + 1;
        const item = executionItem(page, n);
        await expect(item.getByRole("heading", { level: 3, name: `Execution ${n}: ${input.name}`, exact: true })).toBeVisible(live);
        await expect(item.getByText(input.description, { exact: true })).toBeVisible();
        await expect(item.getByText(new RegExp(`^Assignee: ${input.assignee} · Registered by tracer_observer · ${utc}$`))).toBeVisible();
        await expect(item.locator(`#execution-${n}-link`)).toHaveText("Linked to official version 1.");
        await expect(item.locator(`#execution-${n}-reversibility`)).toHaveText(reversibility[index]);
        await expect(item).toHaveAttribute("data-execution-state", "not_judged");
        await expect(item.locator(`#execution-${n}-state`)).toHaveText(stateLines.not_judged);
        await expect(item.locator(`#execution-${n}-progress`)).toHaveText("Progress: Not started");
        await expect(item.locator(`#execution-${n}-judgment`)).toHaveText("No judgment recorded.");
        await expect(item.locator(`#execution-${n}-judges > li`)).toHaveText([judgeLine(handles[0], OWNER), judgeLine(handles[1], RELATED)]);
      }
      await expect(executions(page).locator("#execution-list > li")).toHaveCount(3);
      await expect(executions(page).getByText("No executions recorded.", { exact: true })).toHaveCount(0);
    }

    // The bystander's notifications are content-free execution changes for this topic.
    const executionEvents = async () => (await events(consultant)).filter(entry => entry.notification.kind === "execution");
    await expect.poll(async () => (await executionEvents()).length, live).toBeGreaterThanOrEqual(3);
    for (const entry of await executionEvents()) {
      expect(Object.keys(entry.notification).sort()).toEqual(notificationKeys);
      expect(entry.notification.topic_id).toBe(topic);
    }

    // The owner, assignee of execution 1, records progress and then its completion.
    const onboarded = `First team onboarded ${unique}`;
    const finished = `Both teams use the pilot ${unique}`;
    await recordProgress<ProgressRequest>(owner, 1, onboarded, false);
    for (const page of fixture.pages) {
      await expect(executionItem(page, 1).locator("#execution-1-progress")).toHaveText("Progress: In progress", live);
      await expect(executionItem(page, 1).getByText(new RegExp(`^tracer_owner · ${utc}: ${escape(onboarded)}$`))).toBeVisible();
    }
    // The completion's response is held until the owner's own live read shows the execution completed: its progress form is gone, while
    // the completion form, whose request is not confirmed yet, stays open without a sentence. The released response then closes it, says
    // so and lands on the execution, and exactly one completion is recorded.
    let releaseCompletion!: () => void;
    const completionGate = new Promise<void>(resolve => { releaseCompletion = resolve; });
    let markHeld!: () => void;
    const completionHeld = new Promise<void>(resolve => { markHeld = resolve; });
    let heldCompletion: { ok: boolean; text: string } | undefined;
    await owner.route("**/*record_execution_progress*", async route => {
      const response = await route.fetch();
      heldCompletion = { ok: response.ok(), text: await response.text() };
      markHeld();
      await completionGate;
      await route.fulfill({ response });
    }, { times: 1 });
    let completion: Promise<ExecutionCommand<ProgressRequest>> | undefined;
    try {
      const completedRead = executionsRead<ExecutionsRead>(owner, topic, value => value.executions.some(execution => execution.number === 1 && execution.completed));
      completion = recordProgress<ProgressRequest>(owner, 1, finished, true);
      // Both are awaited below; these handlers only keep a failure before then from surfacing as an unhandled rejection.
      completedRead.catch(() => undefined);
      completion.catch(() => undefined);
      await completionHeld;
      expect(heldCompletion!.ok, heldCompletion!.text).toBe(true);
      const independent = await completedRead;
      expect(independent.value.executions[0].progress.map(entry => [entry.note, entry.completes])).toEqual([[onboarded, false], [finished, true]]);
      const ownerItem = executionItem(owner, 1);
      await expect(ownerItem.locator("#execution-1-progress")).toHaveText("Progress: Completed", live);
      await expect(formOpener(ownerItem, "Record progress")).toHaveCount(0);
      await expect(formOpener(ownerItem, "Record completion")).toHaveAttribute("aria-expanded", "true");
      await expect(formOutcome(owner, "record-completion-1")).toHaveCount(0);
    } finally {
      releaseCompletion();
    }
    const completed = await completion!;
    expect(completed.payload.request).toMatchObject({ command_id: commandId, topic_id: topic, number: 1, note: finished, completes: true });
    expect(completed.result).toEqual(JSON.parse(heldCompletion!.text));
    expect(completed.result).toMatchObject({ number: 1, version: 3, held: null });
    await expect(formOutcome(owner, "record-completion-1")).toHaveText("Completion recorded.");
    await expect(executionItem(owner, 1)).toBeFocused();
    await expect(formOpener(executionItem(owner, 1), "Record completion")).toHaveCount(0);
    await expect(formStatus(owner, "record-completion-1")).toHaveCount(0);
    await expect(executionItem(owner, 1).getByText(new RegExp(`: Completed — ${escape(finished)}$`))).toHaveCount(1);
    for (const page of fixture.pages) {
      const item = executionItem(page, 1);
      await expect(item.locator("#execution-1-progress")).toHaveText("Progress: Completed", live);
      await expect(item.getByText(new RegExp(`^tracer_owner · ${utc}: Completed — ${escape(finished)}$`))).toBeVisible();
      await expect(formOpener(item, "Record progress")).toHaveCount(0);
      await expect(formOpener(item, "Record completion")).toHaveCount(0);
    }

    // The observer, assignee of execution 3, records progress; the unrelated member who is not its assignee cannot.
    const migrated = await recordProgress<ProgressRequest>(observer, 3, `Half the records moved ${unique}`, false);
    await expect(executionItem(consultant, 3).locator("#execution-3-progress")).toHaveText("Progress: In progress", live);
    const consultantRead = await read(consultant);
    const third = consultantRead.executions.find(execution => execution.number === 3)!;
    expect(third.version).toBe(2);
    const refused = await replay(consultant, migrated.request, { request: { ...migrated.payload.request, version: third.version, command_id: randomUUID() } });
    expect(refused.ok).toBe(false);
    expect(refusalCode(refused.text)).toEqual("ExecutionNotRecorder");
    const after = await read(consultant);
    expect(after.executions.find(execution => execution.number === 3)!.version).toBe(2);

    // The read carries handles, never identifiers, and differs between members only in their own permissions.
    expect(Object.keys(consultantRead).sort()).toEqual(readKeys);
    for (const execution of consultantRead.executions) expect(Object.keys(execution).sort()).toEqual(executionKeys);
    expect(consultantRead).toMatchObject({ schema_version: 1, current_official_version: 1, viewer_may_register: false, assignable: [] });
    expect(consultantRead.executions.map(execution => [execution.number, execution.reversibility, execution.treated_as_irreversible, execution.state, execution.completed])).toEqual([
      [1, "reversible", false, "not_judged", true], [2, "irreversible", true, "not_judged", false], [3, "unclassified", true, "not_judged", false],
    ]);
    expect(consultantRead.executions[0]).toMatchObject({ name: inputs[0].name, assignee: handles[0], registered_by: handles[1], official_version: 1, version: 3, round: 1, held: [] });
    expect(consultantRead.executions[0].progress.map(entry => [entry.note, entry.recorded_by, entry.completes])).toEqual([[onboarded, handles[0], false], [finished, handles[0], true]]);
    expect(consultantRead.executions.every(execution => !execution.viewer_may_record_progress && execution.allowed_judgments.length === 0)).toBe(true);
    expect(withoutMarker(consultantRead, unique)).not.toMatch(uuid);
    const observerRead = await read(observer);
    expect(observerRead).toMatchObject({ viewer_may_register: true, assignable: [handles[1], handles[0]].sort() });
    // Execution 1 is complete and shows no form whatever the flag; executions 2 and 3 accept the related observer's progress.
    expect(observerRead.executions.slice(1).map(execution => execution.viewer_may_record_progress)).toEqual([true, true]);
    expect(shared(observerRead)).toEqual(shared(after));

    // The official view and S-08 carry no execution wording. S-08 is on the decision area; the executions are on the impact area, never
    // on the overview in either view, and the impact area (which has no content view) shows them while the official view stays on.
    for (const page of fixture.pages) {
      await goToArea(page, "decision");
      await expect(page.locator("#decision-official-status")).toBeVisible();
      await expect(decisionPanel(page).getByText(/\bexecutions?\b/i)).toHaveCount(0);
    }
    await goToArea(observer, "overview");
    await expect(executions(observer)).toHaveCount(0);
    await openOfficialView(observer);
    await expect(officialContent(observer).locator("#official-current-heading")).toHaveText("Official version 1 (current)");
    await expect(officialContent(observer).getByText(fixture.official.wording, { exact: true })).toBeVisible();
    await expect(officialContent(observer).getByText(/\bexecutions?\b/i)).toHaveCount(0);
    await expect(executions(observer)).toHaveCount(0);
    await goToArea(observer, "impact");
    await expect(executionItem(observer, 1)).toBeVisible();
    await goToArea(observer, "overview");
    await expect(observer.getByRole("button", { name: "Official view", exact: true })).toHaveAttribute("aria-pressed", "true");
    await observer.getByRole("button", { name: "Exploration view", exact: true }).click();
    await expect(observer.getByRole("button", { name: "Exploration view", exact: true })).toHaveAttribute("aria-pressed", "true");
    await expect(executions(observer)).toHaveCount(0);

    await noLeaks(consultant, fixture.official.secrets.observer);
  } finally { await fixture.close(); }
});

test("a judgment holds only when every required judge states the same one, a stop refuses progress until a joint resume, and retries are authorized first", async ({ browser }) => {
  test.setTimeout(240_000);
  const fixture = await setup(browser, "judgment");
  try {
    const [owner, observer, consultant] = fixture.pages;
    const { unique } = fixture;
    await registerExecution<RegisterRequest>(observer, { name: `Vendor contract ${unique}`, description: `Sign the pilot vendor contract ${unique}`, assignee: handles[1], reversibility: "irreversible" });
    await expect(executionItem(owner, 1)).toBeVisible(live);
    const progress = await recordProgress<ProgressRequest>(observer, 1, `Draft contract sent ${unique}`, false);
    const t = (await read(observer)).topic_version;

    // One statement leaves the judgment pending and the state unchanged.
    const ownerStop: StateJudgmentInput = { judgment: "Stop", reason: `Vendor contract unsigned ${unique}`, review: `When the contract is signed ${unique}` };
    await expect(executionItem(owner, 1).locator("#execution-1-progress")).toHaveText("Progress: In progress", live);
    const stopCommand = await stateJudgment<JudgmentRequest>(owner, 1, ownerStop);
    expect(stopCommand.result.held).toBeNull();
    for (const page of [owner, observer]) {
      const item = executionItem(page, 1);
      await expect(item.locator("#execution-1-judgment")).toHaveText(missing(1, 2), live);
      await expect(item.locator("#execution-1-judges > li")).toHaveText([judgeLine(handles[0], OWNER, ownerStop), judgeLine(handles[1], RELATED)]);
      await expect(item.locator("#execution-1-state")).toHaveText(stateLines.not_judged);
    }

    // Maintain needs risk and conditions: the browser reports that one field (its hint before the problem), focuses it and calls no server.
    const judgment = await form(executionItem(observer, 1), "State judgment");
    let sent = 0;
    const count = (request: Request) => { if (request.url().includes("state_execution_judgment")) sent += 1; };
    observer.on("request", count);
    try {
      await judgment.getByRole("radio", { name: "Maintain", exact: true }).check();
      await judgment.getByRole("textbox", { name: "Reason", exact: true }).fill(`Keep the draft moving ${unique}`);
      await judgment.getByRole("textbox", { name: "Risk and conditions", exact: true }).fill("");
      await judgment.getByRole("textbox", { name: "Review condition", exact: true }).fill(`When legal replies ${unique}`);
      await judgment.getByRole("button", { name: "State judgment", exact: true }).click();
      await expect(formStatus(observer, "state-judgment-1")).toHaveText("Not submitted: 1 field needs attention.");
      const conditions = judgment.getByRole("textbox", { name: "Risk and conditions", exact: true });
      await expect(judgment.getByText(conditionsRequired, { exact: true })).toBeVisible();
      await expect(conditions).toHaveAccessibleDescription(`${conditionsHint} ${conditionsRequired}`);
      await expect(conditions).toHaveAttribute("aria-invalid", "true");
      await expect(conditions).toBeFocused();
      expect(sent).toBe(0);
    } finally { observer.off("request", count); }

    // Different statements stay pending.
    const observerMaintain: StateJudgmentInput = { judgment: "Maintain", reason: `Keep the draft moving ${unique}`, conditions: `Nothing is signed yet ${unique}`, review: `When legal replies ${unique}` };
    expect((await stateJudgment<JudgmentRequest>(observer, 1, observerMaintain)).result.held).toBeNull();
    for (const page of [owner, observer]) {
      await expect(executionItem(page, 1).locator("#execution-1-judgment")).toHaveText(differ, live);
      await expect(executionItem(page, 1).locator("#execution-1-state")).toHaveText(stateLines.not_judged);
    }

    // The observer changes to Stop: the same commit records that the judgment holds.
    const observerStop: StateJudgmentInput = { judgment: "Stop", reason: `Legal review pending ${unique}`, review: `When legal approves ${unique}` };
    const held = await stateJudgment<JudgmentRequest>(observer, 1, observerStop);
    expect(held.result.held).toBe("stop");
    for (const page of [owner, observer]) {
      const item = executionItem(page, 1);
      await expect(item).toHaveAttribute("data-execution-state", "stopped", live);
      const holding = item.locator("#execution-1-held");
      await expect(holding).toContainText(holds("Stop", 1, t));
      await expect(holding.locator("ul > li")).toHaveCount(2);
      await expect(holding.locator("ul > li").filter({ hasText: heldLine(handles[0], ownerStop) })).toHaveCount(1);
      await expect(holding.locator("ul > li").filter({ hasText: heldLine(handles[1], observerStop) })).toHaveCount(1);
      await expect(item.locator("#execution-1-state")).toHaveText(stateLines.stopped);
      await expect(formOpener(item, "Record progress")).toHaveCount(0);
      await expect(formOpener(item, "Record completion")).toHaveCount(0);
    }

    // Progress is refused while stopped, and a stopped execution can only be kept stopped or resumed.
    const refuseProgress = async () => {
      const latest = (await read(observer)).executions[0];
      expect(latest.state).toBe("stopped");
      const refused = await replay(observer, progress.request, { request: { ...progress.payload.request, version: latest.version, command_id: randomUUID() } });
      expect(refused.ok).toBe(false);
      expect(refusalCode(refused.text)).toEqual("ExecutionStopped");
      expect((await read(observer)).executions[0].version).toBe(latest.version);
    };
    await refuseProgress();
    const options = await form(executionItem(observer, 1), "State judgment");
    await expect(options.getByRole("radio", { name: "Stop", exact: true })).toHaveCount(1);
    await expect(options.getByRole("radio", { name: "Resume", exact: true })).toHaveCount(1);
    await expect(options.getByRole("radio")).toHaveCount(2);
    await expect(options.getByRole("radio", { name: "Maintain", exact: true })).toHaveCount(0);
    await expect(options.getByRole("radio", { name: "Restrict", exact: true })).toHaveCount(0);

    // One Resume is not enough: the execution stays stopped and progress stays refused.
    const ownerResume: StateJudgmentInput = { judgment: "Resume", reason: `Contract signed ${unique}`, conditions: `Only the two pilot teams ${unique}`, review: `After the first month ${unique}` };
    await expect(executionItem(owner, 1)).toHaveAttribute("data-execution-state", "stopped");
    expect((await stateJudgment<JudgmentRequest>(owner, 1, ownerResume)).result.held).toBeNull();
    for (const page of [owner, observer]) {
      const item = executionItem(page, 1);
      await expect(item.locator("#execution-1-judgment")).toHaveText(missing(1, 2), live);
      await expect(item.locator("#execution-1-judges > li")).toHaveText([judgeLine(handles[0], OWNER, ownerResume), judgeLine(handles[1], RELATED)]);
      await expect(item).toHaveAttribute("data-execution-state", "stopped");
      await expect(item.locator("#execution-1-state")).toHaveText(stateLines.stopped);
    }
    await refuseProgress();

    // Every required judge states Resume: the execution resumes and progress is recorded again.
    const observerResume: StateJudgmentInput = { judgment: "Resume", reason: `Legal approved ${unique}`, conditions: `Weekly check-ins ${unique}`, review: `After the first month ${unique}` };
    expect((await stateJudgment<JudgmentRequest>(observer, 1, observerResume)).result.held).toBe("resume");
    for (const page of [owner, observer]) {
      const item = executionItem(page, 1);
      await expect(item).toHaveAttribute("data-execution-state", "resumed", live);
      await expect(item.locator("#execution-1-state")).toHaveText(stateLines.resumed);
      await expect(item.locator("#execution-1-held")).toContainText(holds("Resume", 2, t));
      const earlier = disclosure(item, "Earlier judgments");
      await summaryOf(earlier).click();
      await expect(earlier.locator("ol > li")).toHaveText([`Round 1: Stop at Topic v${t}`]);
    }
    await recordProgress<ProgressRequest>(observer, 1, `Contract countersigned ${unique}`, false);

    // A retry is authorized before its receipt: an unrelated member is refused, an outdated new command conflicts,
    // and only the same command returns its first receipt without recording anything.
    const beforeRetries = (await read(owner)).executions[0].version;
    const notAllowed = await replay(consultant, stopCommand.request, { request: { ...stopCommand.payload.request, command_id: randomUUID() } });
    expect(notAllowed.ok).toBe(false);
    expect(refusalCode(notAllowed.text)).toEqual("ExecutionNotJudge");
    const outdated = await replay(owner, stopCommand.request, { request: { ...stopCommand.payload.request, command_id: randomUUID() } });
    expect(outdated.ok).toBe(false);
    expect(refusalCode(outdated.text)).toEqual("ContextChanged");
    const again = await replay(owner, stopCommand.request, stopCommand.payload);
    expect(again.ok, again.text).toBe(true);
    const receipt = JSON.parse(again.text);
    expect({ number: receipt.number, version: receipt.version, held: receipt.held }).toEqual({ number: stopCommand.result.number, version: stopCommand.result.version, held: null });
    const settled = (await read(owner)).executions[0];
    expect(settled.version).toBe(beforeRetries);
    expect(settled.state).toBe("resumed");
  } finally { await fixture.close(); }
});

test("required judges follow the current related members while recorded judgments stay as they held", async ({ browser }) => {
  test.setTimeout(240_000);
  const fixture = await setup(browser, "judges");
  try {
    const [owner, observer, consultant] = fixture.pages;
    const { unique } = fixture;
    const { topic, ownerId } = fixture.official;
    const membership = (action: "relate" | "remove", extra: string[] = []) =>
      run(["admin", "topic-member", action, "--topic", topic, "--actor-id", ownerId, "--member-handle", handles[2], ...extra]);
    await registerExecution<RegisterRequest>(observer, { name: `Pilot rollout ${unique}`, description: `Roll the pilot out ${unique}`, assignee: handles[1], reversibility: "reversible" });
    await expect(executionItem(owner, 1)).toBeVisible(live);

    // Both judges maintain the execution.
    const t0 = (await read(owner)).topic_version;
    const maintain = (who: string): StateJudgmentInput => ({ judgment: "Maintain", reason: `${who} keeps the rollout ${unique}`, conditions: `Two teams only ${unique}`, review: `After two weeks ${unique}` });
    await stateJudgment<JudgmentRequest>(owner, 1, maintain("Owner"));
    await expect(executionItem(observer, 1).locator("#execution-1-judges > li").first()).toContainText("— Maintain:", live);
    expect((await stateJudgment<JudgmentRequest>(observer, 1, maintain("Observer"))).result.held).toBe("maintain");
    for (const page of fixture.pages) {
      await expect(executionItem(page, 1).locator("#execution-1-held")).toContainText(holds("Maintain", 1, t0), live);
      await expect(executionItem(page, 1).locator("#execution-1-state")).toHaveText(stateLines.maintained);
    }

    // A newly related member becomes a required judge; the recorded judgment stays.
    membership("relate", ["--reason", `Runs the pilot ${unique}`]);
    for (const page of fixture.pages) {
      const item = executionItem(page, 1);
      // The owner first, then the other judges by handle.
      await expect(item.locator("#execution-1-judges > li")).toHaveText([judgeLine(handles[0], OWNER), judgeLine(handles[2], RELATED), judgeLine(handles[1], RELATED)], cliLive);
      await expect(item.locator("#execution-1-held")).toContainText(holds("Maintain", 1, t0));
      await expect(item.locator("#execution-1-state")).toHaveText(stateLines.maintained);
      await expect(item.getByText("No judgment recorded.", { exact: true })).toHaveCount(0);
    }
    const t1 = (await read(owner)).topic_version;
    expect(t1).toBeGreaterThan(t0);

    // The new round waits for all three judges.
    const restrict = (who: string): StateJudgmentInput => ({ judgment: "Restrict", reason: `${who} limits the rollout ${unique}`, conditions: `No new teams ${unique}`, review: `After the audit ${unique}` });
    await stateJudgment<JudgmentRequest>(owner, 1, restrict("Owner"));
    for (const page of fixture.pages) await expect(executionItem(page, 1).locator("#execution-1-judgment")).toHaveText(missing(1, 3), live);
    await stateJudgment<JudgmentRequest>(observer, 1, restrict("Observer"));
    for (const page of fixture.pages) {
      const item = executionItem(page, 1);
      await expect(item.locator("#execution-1-judgment")).toHaveText(missing(2, 3), live);
      await expect(item.locator("#execution-1-judges > li").filter({ hasText: /^tracer_consultant / })).toHaveText(judgeLine(handles[2], RELATED));
      await expect(item.locator("#execution-1-state")).toHaveText(stateLines.maintained);
    }
    const consultantRestrict = restrict("Consultant");
    expect((await stateJudgment<JudgmentRequest>(consultant, 1, consultantRestrict)).result.held).toBe("restrict");
    for (const page of fixture.pages) {
      const item = executionItem(page, 1);
      await expect(item.locator("#execution-1-held")).toContainText(holds("Restrict", 2, t1), live);
      await expect(item.locator("#execution-1-held ul > li")).toHaveCount(3);
      await expect(item.locator("#execution-1-held ul > li").filter({ hasText: heldLine(handles[2], consultantRestrict) })).toHaveCount(1);
      await expect(item).toHaveAttribute("data-execution-state", "restricted");
      await expect(item.locator("#execution-1-state")).toHaveText(stateLines.restricted);
    }

    // A removed judge no longer counts: the round waits for the remaining judges, and removal alone records nothing.
    const ownerStop: StateJudgmentInput = { judgment: "Stop", reason: `The audit failed ${unique}`, review: `When the audit passes ${unique}` };
    await stateJudgment<JudgmentRequest>(owner, 1, ownerStop);
    for (const page of fixture.pages) await expect(executionItem(page, 1).locator("#execution-1-judgment")).toHaveText(missing(1, 3), live);
    membership("remove");
    for (const page of [owner, observer]) {
      const item = executionItem(page, 1);
      await expect(item.locator("#execution-1-judges > li")).toHaveText([judgeLine(handles[0], OWNER, ownerStop), judgeLine(handles[1], RELATED)], cliLive);
      await expect(item.locator("#execution-1-judgment")).toHaveText(missing(1, 2));
      await expect(item.locator("#execution-1-state")).toHaveText(stateLines.restricted);
    }
    const t2 = (await read(owner)).topic_version;
    expect(t2).toBeGreaterThan(t1);
    const observerStop: StateJudgmentInput = { judgment: "Stop", reason: `Observer agrees to stop ${unique}`, review: `When the audit passes ${unique}` };
    expect((await stateJudgment<JudgmentRequest>(observer, 1, observerStop)).result.held).toBe("stop");
    for (const page of [owner, observer]) {
      const item = executionItem(page, 1);
      await expect(item.locator("#execution-1-held")).toContainText(holds("Stop", 3, t2), live);
      await expect(item.locator("#execution-1-held ul > li")).toHaveCount(2);
      await expect(item).toHaveAttribute("data-execution-state", "stopped");
      const earlier = disclosure(item, "Earlier judgments");
      await summaryOf(earlier).click();
      await expect(earlier.locator("ol > li")).toHaveText([`Round 2: Restrict at Topic v${t1}`, `Round 1: Maintain at Topic v${t0}`]);
    }

    // The read records who held each round; the removed judge is a former member, never an identifier.
    const final = await read(observer);
    const [current, restricted, maintained] = final.executions[0].held;
    expect(current).toMatchObject({ round: 3, judgment: "stop", topic_version: t2 });
    expect(current.statements.map(statement => statement.judge).sort()).toEqual([handles[1], handles[0]].sort());
    expect(restricted).toMatchObject({ round: 2, judgment: "restrict", topic_version: t1 });
    expect(restricted.statements.map(statement => statement.judge).sort()).toEqual(["a former member", handles[1], handles[0]].sort());
    expect(maintained).toMatchObject({ round: 1, judgment: "maintain", topic_version: t0 });
    expect(final.executions[0].judges.map(judge => judge.handle)).toEqual([handles[0], handles[1]]);
    expect(withoutMarker(final, unique)).not.toMatch(uuid);
    expect(withoutMarker(final, unique)).not.toContain(handles[2]);
  } finally { await fixture.close(); }
});

/** Signs the owner, observer and consultant in and brings a fresh topic of their own to official version 1. */
async function setup(browser: Browser, label: string): Promise<Fixture> {
  const directory = mkdtempSync(join(tmpdir(), `ideapot-executions-${label}-`));
  const contexts = await Promise.all(handles.map(() => browser.newContext()));
  try {
    const unique = randomUUID();
    const pages = await Promise.all(contexts.map(context => context.newPage()));
    const official = await officialTopic(directory, unique, pages);
    return {
      directory, unique, pages, official,
      close: async () => { await Promise.all(contexts.map(context => context.close())); rmSync(directory, { recursive: true, force: true }); },
    };
  } catch (error) {
    await Promise.all(contexts.map(context => context.close()));
    rmSync(directory, { recursive: true, force: true });
    throw error;
  }
}
