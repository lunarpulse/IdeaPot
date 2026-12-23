import { mkdtempSync, rmSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { randomUUID } from "node:crypto";
import { expect, test } from "@playwright/test";
import type { Browser, Page } from "@playwright/test";
import {
  noSurfaceCodes, attentionRead, attentionReasons, checkUnderstanding, cliLive, closedByOfficial, commandId, confirmNoChange, conflict, decisionPanel, differ, events, executionCommit,
  executionItem, executionRequest, executions, executionsRead, expectTopicVersionOf, form, formOpener, formOutcome, formRegion, formStatus, formUnknown, goToArea,
  haltedClosed, haltedOpen, haltedState, holds, impactChange, impactSubmit, live, missing, officialContent, officialize, officialTopic, openDecision, openHeading,
  openImpactReview, openOfficialView, openPreview, openTopicAttention, probe, readAgainReflected, reconsiderationPanel, recordProgress,
  registerExecution, replay, settledTopicText, stateDecision, stateJudgment, statusLine, topicLine, understanding, uuid, workbench, consensusOn, refusalCode,
} from "./support";
import { pin } from "./support";
import type { ExecutionCommand, ExecutionResult, OfficialTopic, StateJudgmentInput } from "./support";

const handles = ["tracer_owner", "tracer_observer", "tracer_consultant"] as const;
const passwords = [process.env.TRACER_OWNER_PASSWORD, process.env.TRACER_OBSERVER_PASSWORD, process.env.TRACER_CONSULTANT_PASSWORD];
if (!process.env.IDEAPOT_CLI || passwords.some(value => !value)) throw new Error("Set IDEAPOT_CLI and all three TRACER account passwords");

type Judgment = "maintain" | "restrict" | "stop" | "resume";
type JudgmentRequest = {
  reconsideration: number; official_version: number; effect: "halted" | "judgment_needed"; topic_version: number; requested_at_micros: number; reconsideration_open: boolean;
};
type Execution = {
  number: number; version: number; official_version: number; completed: boolean; round: number;
  state: "not_judged" | "maintained" | "restricted" | "stopped" | "resumed" | "halted";
  held: { round: number; judgment: Judgment; topic_version: number }[]; allowed_judgments: Judgment[]; judgment_request?: JudgmentRequest;
} & Record<string, unknown>;
type ExecutionsRead = { topic_version: number; current_official_version: number | null; executions: Execution[] } & Record<string, unknown>;
type RegisterRequest = { command_id: string; topic_id: string; official_version: number; name: string; description: string; assignee: string; reversibility: string };
type ProgressRequest = { command_id: string; topic_id: string; number: number; version: number; note: string; completes: boolean };
type JudgmentCommandRequest = {
  command_id: string; topic_id: string; number: number; version: number; judgment: Judgment; reason: string; conditions: string | null; review_condition: string;
};
type AttentionList = { items: { reason: string; links: { label: string; anchor: string; screen?: string }[] }[] };
type ImpactReviewRead = { changes: { topic_version: number; executions: ({ number: number; state: string; judgment_request?: JudgmentRequest } & Record<string, unknown>)[] }[] } & Record<string, unknown>;
type Fixture = { directory: string; unique: string; pages: Page[]; official: OfficialTopic; topic: string; material: string; title: string; close: () => Promise<void> };

// Exact S-09 execution, impact and attention strings (crates/web/src/{execution_records,impact_review,i18n/en}.rs, crates/domain/src/execution.rs,
// crates/application/src/services/attention/items.rs).
const stoppedState = "Execution state: Stopped. Progress and completion are refused until every required judge states Resume.";
const neededOpen = (t: number, v: number, r: number) =>
  `Judgment needed since Topic v${t}: official version ${v} is under reconsideration (reconsideration ${r}). This execution is reversible, so it may continue while every required judge states a judgment with its risk and conditions.`;
const impactHalted = (r: number, v: number) => `Halted pending judgment since reconsideration ${r} of official version ${v}.`;
const impactNeeded = (r: number, v: number) => `Judgment needed since reconsideration ${r} of official version ${v}; reversible, so it may continue.`;
const haltedReason = (n: number, r: number, v: number) => `Execution ${n} is halted pending a joint judgment after reconsideration ${r} of official version ${v} opened.`;
const neededReason = (n: number, r: number, v: number) => `Execution ${n} needs a joint judgment after reconsideration ${r} of official version ${v} opened.`;
const haltedRefusal = "This execution is halted pending a joint judgment. Progress and completion are recorded again only after every required judge states Resume.";
const stoppedRefusal = "This execution is stopped.";
const OWNER = "topic owner, related member";
const RELATED = "related member";
const notStated = [`${handles[0]} (${OWNER}) — not stated in this round`, `${handles[1]} (${RELATED}) — not stated in this round`];
const requestKeys = ["effect", "official_version", "reconsideration", "reconsideration_open", "requested_at_micros", "topic_version"];
// The 5.3 key set: an execution without an open request carries no `judgment_request` key.
const executionKeys = [
  "allowed_judgments", "assignee", "completed", "description", "held", "judges", "name", "number", "official_version", "pending_reason", "progress",
  "registered_at_micros", "registered_by", "reversibility", "round", "round_status", "state", "treated_as_irreversible", "version", "viewer_may_record_progress",
];

/** The header's `Read again` on the impact area: the executions read its executions section then applied. */
const read = (page: Page) => readAgainReflected<ExecutionsRead>(page, executions(page), "read_executions_reflected");
const numbered = (value: ExecutionsRead, number: number) => value.executions.find(execution => execution.number === number)!;
const executionReasons = (list: AttentionList) => attentionReasons(list).filter(reason => reason.startsWith("Execution "));

test("a reconsideration halts irreversible and unclassified executions and asks a judgment of reversible ones in its own commit, while completed executions and another topic stay as they were", async ({ browser }) => {
  test.setTimeout(240_000);
  const fixture = await setup(browser, "opened", 3);
  let other: Fixture | undefined;
  try {
    const [owner, observer, consultant] = fixture.pages;
    const { topic, unique } = fixture;
    const a = fixture.official.topicVersion;

    // The observer registers four executions on official version 1 and completes the fourth.
    const inputs = [
      { name: `Vendor contract ${unique}`, description: `Sign the pilot vendor contract ${unique}`, assignee: handles[1], reversibility: "irreversible" as const },
      { name: `Data migration ${unique}`, description: `Move the pilot records ${unique}`, assignee: handles[0], reversibility: "unclassified" as const },
      { name: `Pilot rollout ${unique}`, description: `Roll the pilot out to two teams ${unique}`, assignee: handles[1], reversibility: "reversible" as const },
      { name: `Kickoff mail ${unique}`, description: `Send the kickoff mail ${unique}`, assignee: handles[1], reversibility: "irreversible" as const },
    ];
    for (const [index, input] of inputs.entries()) {
      const registered = await registerExecution<RegisterRequest>(observer, input);
      expect(registered.result).toMatchObject({ number: index + 1, held: null });
    }
    await recordProgress<ProgressRequest>(observer, 4, `Mail drafted ${unique}`, false);
    await expect(executionItem(observer, 4).locator("#execution-4-progress")).toHaveText("Progress: In progress");
    await recordProgress<ProgressRequest>(observer, 4, `Mail sent ${unique}`, true);
    await expect(executionItem(observer, 4).locator("#execution-4-progress")).toHaveText("Progress: Completed");
    const contract = await recordProgress<ProgressRequest>(observer, 1, `Draft contract sent ${unique}`, false);

    // Another topic of the same members reaches its own official version 1 with an irreversible execution.
    other = await setup(browser, "unrelated", 2);
    const [otherOwner, otherObserver] = other.pages;
    await registerExecution<RegisterRequest>(otherObserver, { name: `Other contract ${other.unique}`, description: `Sign the other contract ${other.unique}`, assignee: handles[1], reversibility: "irreversible" });
    await expect(executionItem(otherOwner, 1)).toBeVisible(live);
    await probe(consultant);

    // The material revision opens reconsideration 1 and, in the same commit, the judgment requests. The attention is read on the overview
    // only, so every page waits there for the revision (the frame keeps the executions read the impact area started live); the executions
    // are then read on the impact area.
    for (const page of fixture.pages) await goToArea(page, "overview");
    const reads = fixture.pages.map(page => executionsRead<ExecutionsRead>(page, topic, value => numbered(value, 1)?.state === "halted"));
    const expectedReasons = [haltedReason(1, 1, 1), haltedReason(2, 1, 1), neededReason(3, 1, 1)].sort();
    const judges = [owner, observer].map(page => attentionRead<AttentionList>(page, topic, list => executionReasons(list).length === 3));
    // The observer's decision tab is open before the revision: the reconsideration heading must arrive on it live, without navigation.
    const observerDecision = await secondTab(observer, topic, "decision");
    const observerDecisionStays = await pin(observerDecision);
    revise(fixture, 1, `Log corrected ${unique}`);
    const t = a + 1;
    await topicAt(fixture, t);
    const [ownerRead, , consultantRead] = await Promise.all(reads);
    expect(consultantRead.value.topic_version).toBe(t);
    const judged = await Promise.all(judges);
    for (const page of fixture.pages) await goToArea(page, "impact");

    for (const page of fixture.pages) {
      for (const n of [1, 2]) {
        const item = executionItem(page, n);
        await expect(item).toHaveAttribute("data-execution-state", "halted", cliLive);
        await expect(item).toHaveAttribute("data-judgment-request", "halted");
        await expect(item.locator(`#execution-${n}-state`)).toHaveText(haltedState);
        await expect(executionRequest(page, n)).toHaveText(haltedOpen(t, 1, 1));
        await expect(item.locator(`#execution-${n}-judges > li`)).toHaveText(notStated);
      }
      await expect(executionItem(page, 2).locator("#execution-2-reversibility")).toHaveText("Unclassified — treated as irreversible");
      const reversible = executionItem(page, 3);
      await expect(reversible).toHaveAttribute("data-execution-state", "not_judged");
      await expect(reversible).toHaveAttribute("data-judgment-request", "judgment_needed");
      await expect(reversible.locator("#execution-3-state")).toHaveText("Execution state: Not judged");
      await expect(executionRequest(page, 3)).toHaveText(neededOpen(t, 1, 1));
      await expect(reversible.locator("#execution-3-judges > li")).toHaveText(notStated);
      // The completed execution is shown as it was, without a request (after the positive progress line).
      const completed = executionItem(page, 4);
      await expect(completed).toBeVisible();
      await expect(completed.locator("#execution-4-progress")).toHaveText("Progress: Completed");
      await expect(completed).not.toHaveAttribute("data-judgment-request");
      await expect(executionRequest(page, 4)).toHaveCount(0);
    }

    // Halted executions accept only Stop or Resume and offer no progress form; the reversible one keeps both.
    const ownerHalted = await form(executionItem(owner, 1), "State judgment");
    await expect(ownerHalted.getByRole("radio", { name: "Stop", exact: true })).toHaveCount(1);
    await expect(ownerHalted.getByRole("radio", { name: "Resume", exact: true })).toHaveCount(1);
    await expect(ownerHalted.getByRole("radio")).toHaveCount(2);
    const ownerReversible = await form(executionItem(owner, 3), "State judgment");
    await expect(ownerReversible.getByRole("radio", { name: "Maintain", exact: true })).toHaveCount(1);
    await expect(formOpener(executionItem(observer, 3), "Record progress")).toHaveAttribute("aria-expanded", "false");
    for (const n of [1, 2]) {
      await expect(formOpener(executionItem(observer, n), "Record progress")).toHaveCount(0);
      await expect(formOpener(executionItem(observer, n), "Record completion")).toHaveCount(0);
    }

    // The read carries the requests without identifiers; the completed execution keeps the 5.3 key set.
    const value = consultantRead.value;
    const request = numbered(value, 1).judgment_request!;
    expect(Object.keys(request).sort()).toEqual(requestKeys);
    expect(request).toEqual({ effect: "halted", official_version: 1, reconsideration: 1, reconsideration_open: true, requested_at_micros: expect.any(Number), topic_version: t });
    expect(numbered(value, 2).judgment_request).toEqual({ ...request, requested_at_micros: expect.any(Number) });
    expect(numbered(value, 3).judgment_request).toMatchObject({ effect: "judgment_needed", official_version: 1, reconsideration: 1, reconsideration_open: true, topic_version: t });
    expect(value.executions.map(execution => [execution.number, execution.state])).toEqual([[1, "halted"], [2, "halted"], [3, "not_judged"], [4, "not_judged"]]);
    expect(Object.keys(numbered(value, 4)).sort()).toEqual(executionKeys);
    expect(Object.keys(numbered(value, 1)).sort()).toEqual([...executionKeys, "judgment_request"].sort());
    // The read carries no identifier at all (the test's own UUID marker is inside every name and note).
    expect(JSON.stringify(value).split(unique).join("")).not.toMatch(uuid);
    expect(numbered(ownerRead.value, 1).allowed_judgments).toEqual(["stop", "resume"]);

    // The progress request retained before the reconsideration is refused at the latest version under a new command.
    await refuse(observer, contract, 1, "ExecutionHalted");
    // The reversible execution continues.
    await recordProgress<ProgressRequest>(observer, 3, `First team onboarded ${unique}`, false);

    // Only the two required judges get one content-free item per open request.
    for (const { list } of judged) {
      expect(executionReasons(list)).toEqual(expectedReasons);
      const first = list.items.find(item => item.reason === haltedReason(1, 1, 1))!;
      expect(first.links).toEqual([
        { label: "Open execution", anchor: "execution-1" },
        { label: "Review the impact", anchor: `impact-change-v${t}`, screen: "impact" },
      ]);
    }
    // The unrelated member's notifications for this topic name the execution, agreement and topic changes, nothing more.
    await expect.poll(async () => {
      const seen = new Set((await events(consultant)).filter(entry => entry.notification.topic_id === topic).map(entry => entry.notification.kind));
      return ["execution", "agreement", "topic"].every(kind => seen.has(kind));
    }, cliLive).toBe(true);
    // The unrelated member sees the halted execution (above) but gets no request item.
    const bystander = await openTopicAttention<AttentionList>(consultant, topic);
    await noSurfaceCodes(consultant);
    await goToArea(consultant, "impact");
    await expect(executionItem(consultant, 1)).toHaveAttribute("data-execution-state", "halted");
    expect(executionReasons(bystander)).toEqual([]);

    // S-09 shows the request line of every requested execution of the opening change.
    const impact = await openImpactReview<ImpactReviewRead>(owner, topic);
    const row = impactChange(owner, t);
    for (const n of [1, 2]) {
      const item = row.locator(`#impact-change-v${t}-execution-${n}`);
      await expect(item).toHaveAttribute("data-execution-state", "halted");
      await expect(item).toContainText(haltedState);
      await expect(row.locator(`#impact-change-v${t}-execution-${n}-request`)).toHaveText(impactHalted(1, 1));
    }
    await expect(row.locator(`#impact-change-v${t}-execution-3`)).toHaveAttribute("data-execution-state", "not_judged");
    await expect(row.locator(`#impact-change-v${t}-execution-3-request`)).toHaveText(impactNeeded(1, 1));
    await expect(row.locator(`#impact-change-v${t}-execution-4`)).toContainText("Progress: Completed");
    await expect(row.locator(`#impact-change-v${t}-execution-4-request`)).toHaveCount(0);
    const rowRead = impact.value.changes.find(change => change.topic_version === t)!;
    expect(rowRead.executions.map(execution => [execution.number, execution.judgment_request?.effect ?? null])).toEqual([[1, "halted"], [2, "halted"], [3, "judgment_needed"], [4, null]]);

    // The other topic's execution is unchanged and still records progress.
    const untouched = executionItem(otherOwner, 1);
    await expect(untouched).toBeVisible();
    await expect(untouched).toHaveAttribute("data-execution-state", "not_judged");
    await expect(untouched.locator("#execution-1-state")).toHaveText("Execution state: Not judged");
    await expect(untouched).not.toHaveAttribute("data-judgment-request");
    await expect(executionRequest(otherOwner, 1)).toHaveCount(0);
    await recordProgress<ProgressRequest>(otherObserver, 1, `Other draft sent ${other.unique}`, false);

    await expect(reconsiderationPanel(observerDecision).locator("#decision-reconsideration-heading")).toHaveText(openHeading(1, 1), cliLive);
    await observerDecisionStays();
    // S-08 and the official view carry no execution wording (after their positive reconsideration lines); both are on the decision area.
    await goToArea(observer, "decision");
    await expect(reconsiderationPanel(observer).locator("#decision-reconsideration-heading")).toHaveText(openHeading(1, 1));
    await expect(decisionPanel(observer).getByText(/\bexecutions?\b/i)).toHaveCount(0);
    await openOfficialView(observer);
    await expect(officialContent(observer).locator("#official-current-heading")).toHaveText("Official version 1 (under reconsideration)");
    await expect(officialContent(observer).getByText(/\bexecutions?\b/i)).toHaveCount(0);
  } finally {
    await fixture.close();
    await other?.close();
  }
});

test("a halted execution resumes only on every required judge's Resume after the request, stays halted when the reconsideration closes, and a lost judgment response is confirmed with the same request", async ({ browser }) => {
  test.setTimeout(240_000);
  const fixture = await setup(browser, "resume", 2);
  try {
    const [owner, observer] = fixture.pages;
    const { topic, unique } = fixture;
    const a = fixture.official.topicVersion;
    await registerExecution<RegisterRequest>(observer, { name: `Vendor contract ${unique}`, description: `Sign the pilot vendor contract ${unique}`, assignee: handles[1], reversibility: "irreversible" });
    await expect(executionItem(owner, 1)).toBeVisible(live);
    const contract = await recordProgress<ProgressRequest>(observer, 1, `Draft contract sent ${unique}`, false);

    // The owner's Maintain before the reconsideration is pending in round 1.
    const ownerMaintain: StateJudgmentInput = { judgment: "Maintain", reason: `Keep the draft moving ${unique}`, conditions: `Nothing is signed yet ${unique}`, review: `When legal replies ${unique}` };
    await expect(executionItem(owner, 1).locator("#execution-1-progress")).toHaveText("Progress: In progress", live);
    const maintained = await stateJudgment<JudgmentCommandRequest>(owner, 1, ownerMaintain);
    expect(maintained.result.held).toBeNull();
    for (const page of fixture.pages) await expect(executionItem(page, 1).locator("#execution-1-judgment")).toHaveText(missing(1, 2), live);

    // A reported access loss opens reconsideration 1: the request closes round 1, so the earlier Maintain does not count.
    const reads = fixture.pages.map(page => executionsRead<ExecutionsRead>(page, topic, value => numbered(value, 1)?.state === "halted"));
    workbench(fixture.directory, topic, handles[0], { ReportMaterialAccessLost: { material_id: fixture.material, reason: `The original log location is gone ${unique}` } });
    const t = a + 1;
    await topicAt(fixture, t);
    for (const halted of await Promise.all(reads)) expect(numbered(halted.value, 1)).toMatchObject({ round: 2, judgment_request: { effect: "halted", reconsideration: 1, topic_version: t } });
    for (const page of fixture.pages) {
      const item = executionItem(page, 1);
      await expect(item).toHaveAttribute("data-execution-state", "halted", cliLive);
      await expect(executionRequest(page, 1)).toHaveText(haltedOpen(t, 1, 1));
      await expect(item.locator("#execution-1-judges > li")).toHaveText(notStated);
      await expect(item.locator("#execution-1-judgment")).toHaveText("No judgment recorded.");
    }

    // The retained Maintain under a new command conflicts with the request; the halted form offers no Maintain.
    const stale = await replay(owner, maintained.request, { request: { ...maintained.payload.request, command_id: randomUUID() } });
    expect(stale.ok).toBe(false);
    expect(refusalCode(stale.text)).toEqual("ContextChanged");
    const options = await form(executionItem(owner, 1), "State judgment");
    await expect(options.getByRole("radio", { name: "Resume", exact: true })).toHaveCount(1);
    await expect(options.getByRole("radio", { name: "Maintain", exact: true })).toHaveCount(0);

    // One Resume leaves it halted and progress refused.
    const ownerResume: StateJudgmentInput = { judgment: "Resume", reason: `Contract terms unchanged ${unique}`, conditions: `Only the two pilot teams ${unique}`, review: `After the first month ${unique}` };
    expect((await stateJudgment<JudgmentCommandRequest>(owner, 1, ownerResume)).result.held).toBeNull();
    for (const page of fixture.pages) {
      await expect(executionItem(page, 1).locator("#execution-1-judgment")).toHaveText(missing(1, 2), live);
      await expect(executionItem(page, 1)).toHaveAttribute("data-execution-state", "halted");
    }
    await refuse(observer, contract, 1, "ExecutionHalted");

    // Every related member confirms on the decision area, in a second tab of the same session, that no change is needed: the
    // reconsideration closes, and the impact area each member kept open before the confirmations shows the execution still halted
    // without navigating.
    const stays = await Promise.all(fixture.pages.map(pin));
    const deciders = await Promise.all(fixture.pages.map(page => secondTab(page, topic, "decision")));
    await confirmNoChange(deciders[0]!, `The log is mirrored elsewhere ${unique}`);
    const closing = await confirmNoChange(deciders[1]!, `The mirror is kept current ${unique}`);
    expect(closing.result).toMatchObject({ reconsideration: 1, closed: true });
    for (const [index, page] of fixture.pages.entries()) {
      await expect(executionRequest(page, 1)).toHaveText(haltedClosed(t, 1, 1), live);
      await expect(executionItem(page, 1)).toHaveAttribute("data-execution-state", "halted");
      await expect(executionItem(page, 1).locator("#execution-1-state")).toHaveText(haltedState);
      await stays[index]!();
    }
    for (const decider of deciders) await decider.close();
    expect(numbered(await read(observer), 1).judgment_request).toMatchObject({ reconsideration: 1, reconsideration_open: false });
    await refuse(observer, contract, 1, "ExecutionHalted");

    // The observer still has the request item; the owner, who stated in this round, has none (after the positive item).
    const observerItems = await openTopicAttention<AttentionList>(observer, topic);
    await noSurfaceCodes(observer);
    expect(executionReasons(observerItems)).toEqual([haltedReason(1, 1, 1)]);
    expect(executionReasons(await openTopicAttention<AttentionList>(owner, topic))).toEqual([]);
    await noSurfaceCodes(owner);

    // Different judgments stay pending (the executions are on the impact area).
    for (const page of fixture.pages) await goToArea(page, "impact");
    const observerStop: StateJudgmentInput = { judgment: "Stop", reason: `Legal review pending ${unique}`, review: `When legal approves ${unique}` };
    expect((await stateJudgment<JudgmentCommandRequest>(observer, 1, observerStop)).result.held).toBeNull();
    for (const page of fixture.pages) {
      await expect(executionItem(page, 1).locator("#execution-1-judgment")).toHaveText(differ, live);
      await expect(executionItem(page, 1)).toHaveAttribute("data-execution-state", "halted");
    }

    // The observer's Resume commits and holds but its response is lost. The form stays open with its inputs and the unknown line through
    // the live refresh and Read again, and its same submission resends the exact retained request, which returns the original receipt.
    const before = await read(observer);
    const resumedAt = before.topic_version;
    const observerResume: StateJudgmentInput = { judgment: "Resume", reason: `Legal approved ${unique}`, conditions: `Weekly check-ins ${unique}`, review: `After the first month ${unique}` };
    let lost: { body: string | null; ok: boolean; text: string } | undefined;
    await observer.route("**/*state_execution_judgment*", async route => {
      const response = await route.fetch();
      lost = { body: route.request().postData(), ok: response.ok(), text: await response.text() };
      await route.abort("failed");
    }, { times: 1 });
    const judgment = await form(executionItem(observer, 1), "State judgment");
    await judgment.getByRole("radio", { name: "Resume", exact: true }).check();
    await judgment.getByRole("textbox", { name: "Reason", exact: true }).fill(observerResume.reason);
    await judgment.getByRole("textbox", { name: "Risk and conditions", exact: true }).fill(observerResume.conditions!);
    await judgment.getByRole("textbox", { name: "Review condition", exact: true }).fill(observerResume.review);
    const submit = judgment.getByRole("button", { name: "State judgment", exact: true });
    await submit.click();
    const unknown = formStatus(observer, "state-judgment-1");
    await expect(unknown).toHaveText(formUnknown);
    await expect(unknown).toHaveAttribute("role", "alert");
    expect(lost).toBeDefined();
    expect(lost!.ok, lost!.text).toBe(true);
    expect(lost!.body).not.toBeNull();
    const lostRequest = JSON.parse(lost!.body!).request as JudgmentCommandRequest;
    expect(lostRequest).toEqual({
      command_id: commandId, topic_id: topic, number: 1, version: numbered(before, 1).version, judgment: "resume",
      reason: observerResume.reason, conditions: observerResume.conditions, review_condition: observerResume.review,
    });
    const lostResult = JSON.parse(lost!.text) as ExecutionResult;
    expect(lostResult).toMatchObject({ number: 1, held: "resume" });
    for (const page of fixture.pages) await expect(executionItem(page, 1)).toHaveAttribute("data-execution-state", "resumed", live);
    const committed = await read(observer);
    expect(numbered(committed, 1)).toMatchObject({ state: "resumed", version: lostResult.version });
    expect(numbered(committed, 1).held.map(held => [held.round, held.judgment])).toEqual([[2, "resume"]]);
    // The read shows the Resume held, yet the opener, the form (still offering the Resume it was drafted with), the inputs and the unknown line stay.
    await expect(formOpener(executionItem(observer, 1), "State judgment")).toHaveAttribute("aria-expanded", "true");
    await expect(formRegion(observer, "state-judgment-1")).toBeVisible();
    await expect(unknown).toHaveText(formUnknown);
    await expect(judgment.getByRole("radio", { name: "Resume", exact: true })).toBeChecked();
    await expect(judgment.getByRole("textbox", { name: "Reason", exact: true })).toHaveValue(observerResume.reason);
    await expect(judgment.getByRole("textbox", { name: "Risk and conditions", exact: true })).toHaveValue(observerResume.conditions!);
    await expect(judgment.getByRole("textbox", { name: "Review condition", exact: true })).toHaveValue(observerResume.review);
    await expect(submit).toBeEnabled();
    const confirmed = await impactSubmit<JudgmentCommandRequest, ExecutionResult>(observer, judgment, "State judgment", executionCommit("state_execution_judgment"));
    expect(confirmed.request.postData()).toBe(lost!.body);
    expect({ number: confirmed.result.number, version: confirmed.result.version, held: confirmed.result.held }).toEqual({ number: 1, version: lostResult.version, held: "resume" });
    await expect(formOutcome(observer, "state-judgment-1")).toHaveText("Judgment recorded. The judgment now holds: Resume.");
    await expect(executionItem(observer, 1)).toBeFocused();
    await expect(unknown).toHaveCount(0);
    expect(numbered(await read(observer), 1).version).toBe(lostResult.version);

    // Both screens show the held Resume in round 2 and no request; progress is recorded again.
    for (const page of fixture.pages) {
      const item = executionItem(page, 1);
      await expect(item).toHaveAttribute("data-execution-state", "resumed", live);
      await expect(item.locator("#execution-1-state")).toHaveText("Execution state: Resumed");
      await expect(item.locator("#execution-1-held")).toContainText(holds("Resume", 2, resumedAt));
      await expect(item).not.toHaveAttribute("data-judgment-request");
      await expect(executionRequest(page, 1)).toHaveCount(0);
    }
    await recordProgress<ProgressRequest>(observer, 1, `Contract countersigned ${unique}`, false);
    for (const page of [owner, observer]) expect(executionReasons(await openTopicAttention<AttentionList>(page, topic))).toEqual([]);
  } finally { await fixture.close(); }
});

test("an execution registered while a reconsideration is open starts halted, a new reconsideration requests only executions of its official version, and a joint Stop keeps the 5.3 refusal", async ({ browser }) => {
  test.setTimeout(240_000);
  const fixture = await setup(browser, "versions", 2);
  try {
    const [owner, observer] = fixture.pages;
    const { topic, unique } = fixture;
    const a = fixture.official.topicVersion;
    await registerExecution<RegisterRequest>(observer, { name: `Pilot rollout ${unique}`, description: `Roll the pilot out ${unique}`, assignee: handles[0], reversibility: "reversible" });
    await expect(executionItem(owner, 1)).toBeVisible(live);

    // Reconsideration 1 asks a judgment of the reversible execution; a joint Maintain after the request answers it.
    revise(fixture, 1, `Log corrected ${unique}`);
    const t1 = a + 1;
    await topicAt(fixture, t1);
    for (const page of fixture.pages) {
      await expect(executionItem(page, 1)).toHaveAttribute("data-judgment-request", "judgment_needed", cliLive);
      await expect(executionItem(page, 1)).toHaveAttribute("data-execution-state", "not_judged");
      await expect(executionRequest(page, 1)).toHaveText(neededOpen(t1, 1, 1));
    }
    const maintain = (who: string): StateJudgmentInput => ({ judgment: "Maintain", reason: `${who} keeps the rollout ${unique}`, conditions: `Two teams only ${unique}`, review: `After two weeks ${unique}` });
    expect((await stateJudgment<JudgmentCommandRequest>(owner, 1, maintain("Owner"))).result.held).toBeNull();
    await expect(executionItem(observer, 1).locator("#execution-1-judgment")).toHaveText(missing(1, 2), live);
    expect((await stateJudgment<JudgmentCommandRequest>(observer, 1, maintain("Observer"))).result.held).toBe("maintain");
    for (const page of fixture.pages) {
      const item = executionItem(page, 1);
      await expect(item.locator("#execution-1-held")).toContainText(holds("Maintain", 2, t1), live);
      await expect(item.locator("#execution-1-state")).toHaveText("Execution state: Maintained");
      await expect(item).not.toHaveAttribute("data-judgment-request");
      await expect(executionRequest(page, 1)).toHaveCount(0);
    }
    const rollout = await recordProgress<ProgressRequest>(observer, 1, `First team onboarded ${unique}`, false);

    // An irreversible execution registered while reconsideration 1 is open is halted by its own registration commit.
    const registered = await registerExecution<RegisterRequest>(observer, { name: `Vendor contract ${unique}`, description: `Sign the pilot vendor contract ${unique}`, assignee: handles[1], reversibility: "irreversible" });
    expect(registered.payload.request.official_version).toBe(1);
    expect(registered.result).toMatchObject({ number: 2, held: null });
    for (const page of fixture.pages) {
      await expect(executionItem(page, 2)).toHaveAttribute("data-execution-state", "halted", live);
      await expect(executionItem(page, 2).locator("#execution-2-state")).toHaveText(haltedState);
      await expect(executionRequest(page, 2)).toHaveText(haltedOpen(t1, 1, 1));
    }
    // The same registration request returns its first receipt and records neither a second execution nor a second request.
    const registeredRead = numbered(await read(observer), 2);
    expect(registeredRead).toMatchObject({ round: 2, state: "halted", judgment_request: { effect: "halted", reconsideration: 1, official_version: 1, topic_version: t1 } });
    const repeated = await replay(observer, registered.request, registered.payload);
    expect(repeated.ok, repeated.text).toBe(true);
    const receipt = JSON.parse(repeated.text) as ExecutionResult;
    expect({ number: receipt.number, version: receipt.version, held: receipt.held }).toEqual({ number: 2, version: registered.result.version, held: null });
    const repeatedRead = await read(observer);
    expect(repeatedRead.executions.map(execution => execution.number)).toEqual([1, 2]);
    expect(numbered(repeatedRead, 2)).toMatchObject({ version: registeredRead.version, round: 2 });

    // Both related members agree again and the owner officializes version 2: reconsideration 1 closes, the execution stays halted.
    // Each understanding panel shows the topic version of the owner's decision panel.
    await goToArea(owner, "decision");
    await goToArea(observer, "understanding");
    await expectTopicVersionOf(understanding(observer), decisionPanel(owner));
    await goToArea(owner, "understanding");
    await expectTopicVersionOf(understanding(owner), understanding(observer));
    const question = `What does the pilot include ${unique}?`;
    await checkUnderstanding(owner, question, `Owner understands the corrected log ${unique}`, `Owner rechecked the corrected log ${unique}`);
    await checkUnderstanding(observer, question, `Observer understands the corrected log ${unique}`, `Observer rechecked the corrected log ${unique}`);
    for (const page of fixture.pages) await goToArea(page, "decision");
    await stateDecision(owner, "Agree", "RelatedMembers", `Owner agrees again ${unique}`);
    await stateDecision(observer, "Agree", "Holder", `Observer agrees again ${unique}`);
    for (const page of fixture.pages) await expect(decisionPanel(page).getByText(consensusOn, { exact: true })).toBeVisible();
    // A second tab of each member keeps the impact area open from before the officialization: its executions update live.
    const watchers = await Promise.all(fixture.pages.map(page => secondTab(page, topic, "impact")));
    for (const watcher of watchers) {
      await settledTopicText(watcher);
      for (const n of [1, 2]) await expect(executionItem(watcher, n).locator(`#execution-${n}-link`)).toHaveText("Linked to official version 1.");
    }
    const watched = await Promise.all(watchers.map(pin));
    await openPreview(owner);
    const again = await officialize(owner);
    expect(again.response.ok(), await again.response.text()).toBe(true);
    expect((await again.response.json()).official_version).toBe(2);
    for (const page of fixture.pages) {
      await expect(page.locator("#decision-official-status")).toHaveText(statusLine(2, t1));
      await expect(decisionPanel(page).locator("#decision-reconsideration-closed")).toHaveText(closedByOfficial(1, 2), live);
    }
    for (const [index, watcher] of watchers.entries()) {
      for (const n of [1, 2]) await expect(executionItem(watcher, n).locator(`#execution-${n}-link`)).toHaveText("Linked to official version 1. The current official version is 2.", live);
      await expect(executionRequest(watcher, 2)).toHaveText(haltedClosed(t1, 1, 1));
      await expect(executionItem(watcher, 2)).toHaveAttribute("data-execution-state", "halted");
      await watched[index]!();
      await watcher.close();
    }
    for (const page of fixture.pages) await goToArea(page, "impact");

    // An unclassified execution on official version 2, registered with nothing open, has no request.
    const third = await registerExecution<RegisterRequest>(observer, { name: `Data migration ${unique}`, description: `Move the pilot records ${unique}`, assignee: handles[1], reversibility: "unclassified" });
    expect(third.payload.request.official_version).toBe(2);
    expect(third.result).toMatchObject({ number: 3, held: null });
    for (const page of fixture.pages) {
      const item = executionItem(page, 3);
      await expect(item.locator("#execution-3-link")).toHaveText("Linked to official version 2.", live);
      await expect(item).toHaveAttribute("data-execution-state", "not_judged");
      await expect(item).not.toHaveAttribute("data-judgment-request");
      await expect(executionRequest(page, 3)).toHaveCount(0);
    }

    // Reconsideration 2 of official version 2 halts only the execution linked to it. A second tab of each member keeps the
    // decision area open from before the change and shows reconsideration 2 open live; the impact areas stay where they are.
    const decisions = await Promise.all(fixture.pages.map(page => secondTab(page, topic, "decision")));
    for (const decision of decisions) await settledTopicText(decision);
    const impactsStay = await Promise.all(fixture.pages.map(pin));
    const decisionsStay = await Promise.all(decisions.map(pin));
    revise(fixture, 2, `Log extended ${unique}`);
    const t2 = t1 + 1;
    await topicAt(fixture, t2);
    for (const [index, page] of fixture.pages.entries()) {
      await expect(executionItem(page, 3)).toHaveAttribute("data-execution-state", "halted", cliLive);
      await expect(executionRequest(page, 3)).toHaveText(haltedOpen(t2, 2, 2));
      // The executions of official version 1 keep their state and request (after the positive line above).
      await expect(executionItem(page, 1).locator("#execution-1-state")).toHaveText("Execution state: Maintained");
      await expect(executionRequest(page, 1)).toHaveCount(0);
      await expect(executionRequest(page, 2)).toHaveText(haltedClosed(t1, 1, 1));
      await impactsStay[index]!();
      // The decision area shows reconsideration 2 open.
      await expect(reconsiderationPanel(decisions[index]!).locator("#decision-reconsideration-heading")).toHaveText(openHeading(2, 2), cliLive);
      await decisionsStay[index]!();
      await decisions[index]!.close();
    }
    const requests = await read(owner);
    expect(numbered(requests, 1)).not.toHaveProperty("judgment_request");
    expect(numbered(requests, 2).judgment_request).toMatchObject({ reconsideration: 1, official_version: 1, reconsideration_open: false, topic_version: t1 });
    expect(numbered(requests, 3).judgment_request).toMatchObject({ effect: "halted", reconsideration: 2, official_version: 2, reconsideration_open: true, topic_version: t2 });

    // A joint Stop after the request keeps the execution stopped under the 5.3 rule.
    const stop = (who: string): StateJudgmentInput => ({ judgment: "Stop", reason: `${who} stops the contract ${unique}`, review: `When the log is final ${unique}` });
    expect((await stateJudgment<JudgmentCommandRequest>(owner, 2, stop("Owner"))).result.held).toBeNull();
    await expect(executionItem(observer, 2).locator("#execution-2-judgment")).toHaveText(missing(1, 2), live);
    expect((await stateJudgment<JudgmentCommandRequest>(observer, 2, stop("Observer"))).result.held).toBe("stop");
    for (const page of fixture.pages) {
      const item = executionItem(page, 2);
      await expect(item).toHaveAttribute("data-execution-state", "stopped", live);
      await expect(item.locator("#execution-2-held")).toContainText(holds("Stop", 2, t2));
      await expect(item.locator("#execution-2-state")).toHaveText(stoppedState);
      await expect(executionRequest(page, 2)).toHaveCount(0);
    }
    await refuse(observer, rollout, 2, "ExecutionStopped");
  } finally { await fixture.close(); }
});

/** Replays `progress` on execution `number` at its latest version under a new command and requires the refusal `code` and no write. */
async function refuse(page: Page, progress: ExecutionCommand<ProgressRequest>, number: number, code: unknown) {
  const latest = numbered(await read(page), number);
  const refused = await replay(page, progress.request, { request: { ...progress.payload.request, number, version: latest.version, command_id: randomUUID() } });
  expect(refused.ok).toBe(false);
  expect(refusalCode(refused.text)).toEqual(code);
  expect(numbered(await read(page), number).version).toBe(latest.version);
}

/** Signs `count` of the owner, observer and consultant in, brings a fresh topic to official version 1 and records a Topic members material. */
async function setup(browser: Browser, label: string, count: number): Promise<Fixture> {
  const directory = mkdtempSync(join(tmpdir(), `ideapot-execution-freeze-${label}-`));
  const contexts = await Promise.all(handles.slice(0, count).map(() => browser.newContext()));
  try {
    const unique = randomUUID();
    const pages = await Promise.all(contexts.map(context => context.newPage()));
    const official = await officialTopic(directory, unique, pages);
    const title = `Pilot log ${unique}`;
    const material = workbench(directory, official.topic, handles[0], {
      RegisterMaterial: { filename: "pilot-log.md", title, body: `# ${title}`, audience: "Topic members", original_location: null, source_revision: null, authored_at_micros: null },
    }).target_id;
    return {
      directory, unique, pages, official, topic: official.topic, material, title,
      close: async () => { await Promise.all(contexts.map(context => context.close())); rmSync(directory, { recursive: true, force: true }); },
    };
  } catch (error) {
    await Promise.all(contexts.map(context => context.close()));
    rmSync(directory, { recursive: true, force: true });
    throw error;
  }
}

/** Revises `Pilot log` from `version` to the next version through the CLI as the topic owner. */
function revise(fixture: Fixture, version: number, reason: string) {
  workbench(fixture.directory, fixture.topic, handles[0], { ReviseMaterial: { material_id: fixture.material, version, filename: "pilot-log.md", body: `# ${fixture.title} v${version + 1}`, reason } });
}

/** Waits until every page's context header shows `version` after a CLI change, whatever area the page is on. */
async function topicAt(fixture: Fixture, version: number) {
  for (const page of fixture.pages) await expect(topicLine(page)).toHaveText(new RegExp(` · Topic v${version}$`), cliLive);
}

/** A second tab of `page`'s session, open on `area` of `topic`. */
async function secondTab(page: Page, topic: string, area: "impact" | "decision"): Promise<Page> {
  const tab = await page.context().newPage();
  if (area === "impact") await openImpactReview(tab, topic);
  else await openDecision(tab, topic);
  return tab;
}

