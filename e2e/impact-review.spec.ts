import { mkdtempSync, rmSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { randomUUID } from "node:crypto";
import { expect, test } from "@playwright/test";
import type { Page } from "@playwright/test";
import {
  agreeOnWording, attentionItems, checkUnderstanding, cliLive, decisionPanel, expectTopicVersionOf, form, goToArea, impactChange, impactRead, impactReview, importArtifact,
  linkArtifact, live, nextStep, noLeaks, officialize, officialTopic, openDecision, openEvidence, openImpactReview, openPreview, registerExecution, replay, routes, seedPremiseClaims,
  seedTopic, setupDecisionTopic, stateDecision, understanding, uuids, workbench, workspaceNav,
  importedImpactText,
} from "./support";
import type { DecisionFixture, PremiseClaims } from "./support";

const handles = ["tracer_owner", "tracer_observer", "tracer_consultant"] as const;
const passwords = [process.env.TRACER_OWNER_PASSWORD, process.env.TRACER_OBSERVER_PASSWORD, process.env.TRACER_CONSULTANT_PASSWORD];
if (!process.env.IDEAPOT_CLI || passwords.some(value => !value)) throw new Error("Set IDEAPOT_CLI and all three TRACER account passwords");

type Agreement = { wording_version: number; topic_version: number; outcome: "agreement" | "no_agreement" | "too_few_related_members"; related: number; agree: number; agreed_by: string[] };
type OfficialRecord = { official_version: number; wording_version: number; topic_version: number };
type ImpactClaim = { claim_id: string; claim: string; state: string; previous_state: string | null; role: string; review: string };
type ImpactObjection = {
  claim_id: string; claim: string; raised_by: string; reason: string; status: string;
  resolution: { status: string; resolved_by: string; reason: string | null } | null; made_this_change: boolean;
};
type ImpactChange = {
  topic_version: number; topic_versions: number[]; recorded_at_micros: number; kinds: string[]; causes: string[]; reason: string | null;
  changed_by: string | null; material_id: string | null; claims: ImpactClaim[]; objections: ImpactObjection[];
  my_understanding: { checked_at_topic_version: number; checked_again_at_topic_version: number | null } | null;
  decision: { wording_version: number; determined: boolean; premise_changes: string[]; chain: string[]; before: Agreement } | null;
  official: (OfficialRecord & { current: boolean; replaced_by: number | null; determined: boolean; reconsideration?: { reconsideration: number; opened_by_this_change: boolean } }) | null;
  executions: Record<string, unknown>[]; artifacts: { number: number; artifact_version: number }[];
  people: { handle: string; owner: boolean; related: boolean; assignee_of: number[] }[];
};
type ImpactReviewRead = {
  schema_version: number; topic_version: number; read_at_micros: number;
  current: { agreement: Agreement | null; official: OfficialRecord | null } | null; changes: ImpactChange[];
  reconsiderations?: { viewer_may_confirm: boolean; viewer_confirmed: boolean }[];
  scope: { viewer_may_raise: boolean; viewer_open_objection: number | null; objections: { viewer_may_judge: boolean }[] };
};
type WorkbenchRead = { claims: { claim_id: string; version: number }[]; invariants: { invariant_id: string; version: number }[] };

// Exact S-09 strings (crates/web/src/impact.rs) and the attention link (crates/application/src/services/attention/items.rs).
const conditional = "Conditional assumption";
const consensusOn = "Consensus — all 2 related members agree to wording v1.";
const agreedBy = "Agreed by: tracer_observer, tracer_owner";
const impactLink = "Review the impact (S-09)";
const scope = "Changes with a recorded cause in this topic, newest first, each followed by what it affects. You see only what your access allows; other members' understanding checks are never shown.";
const uncaused = "Topic changes without a recorded cause (purpose, key questions, members and relatedness) also make earlier statements and understanding checks not current. They are not listed here.";
const empty = "No changes with a recorded cause in this topic yet. Material revisions, withdrawals and lost original locations, corrected claims, invariant revisions and premise changes appear here.";
const ownerRole = "topic owner and required judge for the affected executions";
const relatedRole = (topic: number) => `related member: statements and understanding checks before Topic v${topic} do not count`;
const determined = (wording: number) => `Determined: this change reaches a premise of decision wording v${wording}.`;
const undetermined = (wording: number, topic: number) =>
  `Undetermined: no premise of decision wording v${wording} is linked to this change. Statements and understanding checks from before Topic v${topic} no longer count because the topic context changed.`;
const pastAgreement = (wording: number, before: number) => `Past agreement: every related member agreed on decision wording v${wording} at Topic v${before}. It does not count after this change.`;
const noPastAgreement = (wording: number, before: number, agree: number, related: number) =>
  `Before this change there was no agreement on decision wording v${wording} at Topic v${before}: ${agree} of ${related} related members agreed.`;
const newAgreement = (wording: number, topic: number) => `New agreement: every related member agreed on decision wording v${wording} at Topic v${topic}.`;
const noAgreement = (topic: number, agree: number, related: number, wording: number) => `No agreement at Topic v${topic} yet: ${agree} of ${related} related members agreed on decision wording v${wording}.`;
const currentOfficial = (official: number, wording: number, topic: number) => `Current official version ${official}: decision wording v${wording}, officialized at Topic v${topic}.`;
const officialWhen = (official: number, wording: number, topic: number) =>
  `Official version ${official} was the current official content when this change happened: decision wording v${wording}, officialized at Topic v${topic}.`;
const stillCurrent = "It is still the current official version.";
const replacedBy = (official: number) => `It is a past official version now; official version ${official} replaced it.`;
const officialDetermined = "Determined: this change reaches a premise of its decision wording.";
const officialUndetermined = "Undetermined: no premise of its decision wording is linked to this change.";
const checkedBefore = (topic: number) => `Your understanding check at Topic v${topic} no longer counts after this change.`;
const changedBy = /^Changed by tracer_owner · .+ UTC$/;

// Fixed key sets: every optional field is serialized as null.
const readKeys = ["changes", "current", "read_at_micros", "schema_version", "scope", "topic_version"].sort();
const changeKeys = [
  "artifacts", "causes", "changed_by", "claims", "decision", "executions", "kinds", "material_id", "my_understanding", "objections", "official", "people", "reason",
  "recorded_at_micros", "topic_version", "topic_versions",
].sort();
const agreementKeys = ["agree", "agreed_by", "outcome", "related", "topic_version", "wording_version"].sort();
const officialRecordKeys = ["official_version", "topic_version", "wording_version"].sort();
const claimKeys = ["claim", "claim_id", "previous_state", "review", "role", "state"].sort();
const objectionKeys = ["claim", "claim_id", "made_this_change", "raised_by", "reason", "resolution", "status"].sort();
const resolutionKeys = ["reason", "resolved_by", "status"].sort();
const understandingKeys = ["checked_again_at_topic_version", "checked_at_topic_version"].sort();
const decisionKeys = ["before", "chain", "determined", "premise_changes", "wording_version"].sort();
const officialKeys = ["current", "determined", "official_version", "replaced_by", "topic_version", "wording_version"].sort();
const executionKeys = ["assignee", "completed", "held", "name", "number", "reversibility", "round_status", "state", "treated_as_irreversible"].sort();
// Present only while the execution has an open judgment request (5.9).
const judgmentRequestKeys = ["effect", "official_version", "reconsideration", "reconsideration_open", "requested_at_micros", "topic_version"];
const artifactKeys = ["artifact_version", "number"].sort();
const personKeys = ["assignee_of", "handle", "owner", "related"].sort();

test("a material revision shows its cause, the affected claim and objection, the undetermined decision, past and new agreement, the official version, execution and people alike to every member, reached from attention", async ({ browser }) => {
  test.setTimeout(240_000);
  const directory = mkdtempSync(join(tmpdir(), "ideapot-impact-review-material-"));
  const contexts = await Promise.all(handles.map(() => browser.newContext()));
  try {
    const unique = randomUUID();
    const other = seedTopic(directory, `impact-review-other-${unique}`, {
      owner: handles[0], title: `Impact review other ${unique}`, purpose: "Keep an unrelated topic", members: [handles[2]],
      related: [{ handle: handles[0], reason: `Owns the other topic ${unique}` }],
    });
    const pages = await Promise.all(contexts.map(context => context.newPage()));
    const [owner, observer, consultant] = pages;
    const official = await officialTopic(directory, unique, pages);
    const { topic, topicVersion: t0 } = official;
    const as = (handle: string, action: unknown) => workbench(directory, topic, handle, action).target_id;
    const text = {
      material: `Pilot log ${unique}`, a: `Pilot covers two teams ${unique}`, b: `Lunch moved to noon ${unique}`, objection: `Only one team signed up ${unique}`,
      notes: `Private notes ${unique}`, reason: `Second team dropped ${unique}`, execution: `Pilot rollout ${unique}`,
    };
    const material = as(handles[0], { RegisterMaterial: { filename: "pilot-log.md", title: text.material, body: `# ${text.material}`, audience: "Topic members", original_location: null, source_revision: null, authored_at_micros: null } });
    const a = as(handles[0], { RecordClaim: { body: text.a, form: "Claim", state: "Verified fact", evidence: [{ material_id: material, version: 1 }], condition: null, scope: null, review_result: `The pilot log lists two teams ${unique}` } });
    as(handles[0], { RecordClaim: { body: text.b, form: "Claim", state: "Uncertainty", evidence: [], condition: null, scope: null, review_result: null } });
    as(handles[2], { RaiseObjection: { claim_id: a, version: 1, cited_evidence: null, reason: text.objection } });
    const notes = as(handles[1], { RegisterMaterial: { filename: "private-notes.md", title: text.notes, body: `# ${text.notes}`, audience: "Only me", original_location: null, source_revision: null, authored_at_micros: null } });
    const notesClaim = as(handles[1], { RecordClaim: { body: `Observer notes back the pilot ${unique}`, form: "Claim", state: "Uncertainty", evidence: [{ material_id: notes, version: 1 }], condition: null, scope: null, review_result: null } });
    await registerExecution(observer, { name: text.execution, description: `Roll the pilot out to two teams ${unique}`, assignee: handles[1], reversibility: "irreversible" });

    // Before any caused change the unrelated member's S-09 is empty: officialization and key questions are not rows.
    const initial = await openImpactReview<ImpactReviewRead>(consultant, topic);
    expect(initial.value.changes).toEqual([]);
    expect(initial.value.current).toBeNull();
    expectShape(initial.value);
    const view = impactReview(consultant);
    await expect(view.getByRole("heading", { level: 2, name: "Impact review", exact: true })).toBeVisible();
    await expect(view.locator("#impact-review-scope")).toHaveText(scope);
    await expect(view.locator("#impact-review-empty")).toHaveText(empty);
    await expect(view.locator("#impact-review-uncaused")).toHaveText(uncaused);
    await expect(view.locator("ol#impact-changes > li")).toHaveCount(0);
    await expect(view.locator("#impact-current")).toHaveCount(0);
    await expect(view.getByRole("status")).toHaveCount(0);
    await expect(view.getByRole("alert")).toHaveCount(0);

    // The revision arrives on the open S-09 without navigation (the owner watches the decision area).
    await goToArea(owner, "decision");
    const revised = impactRead<ImpactReviewRead>(consultant, value => value.changes.length === 1);
    as(handles[0], { ReviseMaterial: { material_id: material, version: 1, filename: "pilot-log.md", body: `# ${text.material} v2`, reason: text.reason } });
    const t = t0 + 1;
    await expect(decisionPanel(owner).locator("[data-reflected-cursor] > p").first()).toContainText(`Topic v${t} ·`, cliLive);
    await expectTopicVersionOf(view, decisionPanel(owner));
    const read = await revised;
    expect(read.value.topic_version).toBe(t);
    expectShape(read.value);
    const cause = `“${text.material}” changed from v1 to v2.`;
    expect(read.value.changes).toEqual([{
      topic_version: t, topic_versions: [t], recorded_at_micros: expect.any(Number), kinds: ["material_revised"], causes: [cause], reason: text.reason,
      changed_by: handles[0], material_id: material,
      claims: [{ claim_id: a, claim: text.a, state: "Verified fact", previous_state: null, role: "cites_source", review: "review_needed" }],
      objections: [{ claim_id: a, claim: text.a, raised_by: handles[2], reason: text.objection, status: "reviewing", resolution: null, made_this_change: false }],
      my_understanding: null,
      decision: {
        wording_version: 1, determined: false, premise_changes: [], chain: [],
        before: { wording_version: 1, topic_version: t0, outcome: "agreement", related: 2, agree: 2, agreed_by: [handles[1], handles[0]] },
      },
      official: { official_version: 1, wording_version: 1, topic_version: t0, current: true, replaced_by: null, determined: false, reconsideration: { reconsideration: 1, opened_by_this_change: true } },
      // The reconsideration this change opened halts the irreversible execution in the same commit (5.9).
      executions: [{
        number: 1, name: text.execution, assignee: handles[1], state: "halted", reversibility: "irreversible", treated_as_irreversible: true,
        round_status: "not_stated", held: null, completed: false,
        judgment_request: { reconsideration: 1, official_version: 1, effect: "halted", topic_version: t, requested_at_micros: expect.any(Number), reconsideration_open: true },
      }],
      artifacts: [],
      people: [
        { handle: handles[1], owner: false, related: true, assignee_of: [1] },
        { handle: handles[0], owner: true, related: true, assignee_of: [] },
      ],
    }]);
    expect(read.value.current).toEqual({
      agreement: { wording_version: 1, topic_version: t, outcome: "no_agreement", related: 2, agree: 0, agreed_by: [] },
      official: { official_version: 1, wording_version: 1, topic_version: t0 },
    });
    onlyIds(read.value, unique, [a, material]);

    const row = impactChange(consultant, t);
    await expect(row).toHaveAttribute("data-change-kinds", "material_revised");
    await expect(row.getByRole("heading", { level: 2, name: `Change at Topic v${t}`, exact: true })).toBeVisible();
    await expect(row.locator(`#impact-change-v${t}-causes > li`)).toHaveText([cause]);
    await expect(row.locator(`#impact-change-v${t}-reason`)).toHaveText(`Reason: ${text.reason}`);
    await expect(row.locator(`#impact-change-v${t}-by`)).toHaveText(changedBy);
    await expect(row.getByRole("link", { name: "Open the source in the topic workbench", exact: true })).toHaveAttribute("href", `${routes.evidence(topic)}#material-${material}`);
    const claims = row.locator(`#impact-change-v${t}-claims > li`);
    await expect(claims).toHaveCount(1);
    await expect(claims).toHaveAttribute("data-claim-role", "cites_source");
    await expect(claims).toContainText(`“${text.a}” — Verified fact. Cites the changed source. Review needed.`);
    await expect(claims.getByRole("link", { name: "Open claim", exact: true })).toHaveAttribute("href", `${routes.evidence(topic)}#claim-${a}`);
    // The claim that does not cite the source is not affected (after the positive claim line above).
    await expect(row).not.toContainText(text.b);
    const objections = row.locator(`#impact-change-v${t}-objections > li`);
    await expect(objections).toHaveCount(1);
    await expect(objections).toHaveAttribute("data-objection-status", "reviewing");
    await expect(objections).toContainText(`Objection by tracer_consultant to “${text.a}”: ${text.objection} — under review.`);
    await expect(row.locator(`#impact-change-v${t}-decision-impact`)).toHaveText(undetermined(1, t));
    await expect(row.locator(`#impact-change-v${t}-past-agreement`)).toHaveText(pastAgreement(1, t0));
    await expect(row.locator(`#impact-change-v${t}-decision`).getByText(agreedBy, { exact: true })).toBeVisible();
    const officialItem = row.locator(`#impact-change-v${t}-official-1`);
    await expect(officialItem).toHaveAttribute("data-official-state", "current");
    for (const line of [officialWhen(1, 1, t0), stillCurrent, officialUndetermined]) await expect(officialItem).toContainText(line);
    await expect(row.getByText("Execution states are separate from agreement and official content.", { exact: true })).toBeVisible();
    const execution = row.locator(`#impact-change-v${t}-execution-1`);
    await expect(execution).toHaveAttribute("data-execution-state", "halted");
    for (const line of [
      `Execution 1: ${text.execution}`,
      "Execution state: Halted pending judgment. Progress and completion are refused until every required judge states the same judgment: Stop or Resume.",
      "Irreversible", "No judgment recorded.", `Assignee: ${handles[1]}`,
    ]) {
      await expect(execution).toContainText(line);
    }
    await expect(row.locator(`#impact-change-v${t}-execution-1-request`)).toHaveText("Halted pending judgment since reconsideration 1 of official version 1.");
    await expect(execution).not.toContainText("Progress: Completed");
    await expect(execution.getByRole("link", { name: "Open execution (S-02)", exact: true })).toHaveAttribute("href", `/topic/${topic}#execution-1`);
    await expect(row.locator(`#impact-change-v${t}-people > li`)).toHaveText([
      `tracer_observer — ${relatedRole(t)}; assignee of Execution 1`,
      `tracer_owner — ${ownerRole}; ${relatedRole(t)}`,
    ]);
    // The unrelated member never checked understanding: no own-check section (after the people list above).
    await expect(row.locator(`#impact-change-v${t}-my-understanding`)).toHaveCount(0);
    await expect(row.getByRole("heading", { name: "Your understanding", exact: true })).toHaveCount(0);
    await expect(view.locator("#impact-current-agreement")).toHaveText(noAgreement(t, 0, 2, 1));
    await expect(view.locator("#impact-current-official")).toHaveText(currentOfficial(1, 1, t0));
    await expect(view.locator("#impact-current").getByRole("link", { name: "Open decision and consensus (S-08)", exact: true })).toHaveAttribute("href", routes.decision(topic));
    await expect(view.locator("ol#impact-changes > li")).toHaveCount(1);

    // The owner follows the attention item's appended S-09 link to the row (on the overview: the next step or the list).
    await goToArea(owner, "overview");
    const outdated = attentionItem(owner).filter({ hasText: `Reason: The topic changed after your understanding check at Topic v${t0}` });
    await expect(outdated.getByRole("link")).toHaveText(["Open understanding and stance", impactLink], cliLive);
    const link = outdated.getByRole("link", { name: impactLink, exact: true });
    await expect(link).toHaveAttribute("href", `/topics/${topic}/impact#impact-change-v${t}`);
    const ownerRead = await openImpactReview<ImpactReviewRead>(owner, topic, () => link.click());
    await expect(owner).toHaveURL(new RegExp(`/topics/${topic}/impact#impact-change-v${t}$`));
    await expect(impactChange(owner, t)).toBeInViewport();
    const ownCheck = impactChange(owner, t).locator(`#impact-change-v${t}-my-understanding`);
    await expect(ownCheck).toContainText(checkedBefore(t0));
    await expect(ownCheck).toContainText(`Check your understanding again at Topic v${t}.`);
    await expect(impactChange(owner, t).getByRole("link", { name: "Open understanding and stance (S-07)", exact: true })).toHaveAttribute("href", routes.understanding(topic));
    expect(ownerRead.value.changes[0].my_understanding).toEqual({ checked_at_topic_version: t0, checked_again_at_topic_version: null });
    expectShape(ownerRead.value);
    expect(shared(ownerRead.value)).toEqual(shared(read.value));

    // Both related members check again and agree: the new agreement replaces the current state, the row's past agreement stays.
    await openDecision(owner, topic);
    for (const page of [owner, observer]) {
      await goToArea(page, "decision");
      await expect(decisionPanel(page).locator("[data-reflected-cursor] > p").first()).toContainText(`Topic v${t} ·`, live);
      await goToArea(page, "understanding");
      await expect(understanding(page).locator("[data-reflected-cursor] > p").first()).toContainText(`Topic v${t} ·`, live);
    }
    const question = `What does the pilot include ${unique}?`;
    const observed = { answer: `Observer understands the revised pilot ${unique}`, check: `Observer rechecked the revised pilot ${unique}`, reason: `Observer private reason again ${unique}` };
    await checkUnderstanding(owner, question, `Owner understands the revised pilot ${unique}`, `Owner rechecked the revised pilot ${unique}`);
    await checkUnderstanding(observer, question, observed.answer, observed.check);
    for (const page of [owner, observer]) await goToArea(page, "decision");
    await stateDecision(owner, "Agree", "RelatedMembers", `Owner agrees again ${unique}`);
    await stateDecision(observer, "Agree", "Holder", observed.reason);
    for (const page of [owner, observer]) await expect(decisionPanel(page).getByText(consensusOn, { exact: true })).toBeVisible();
    await expect(view.locator("#impact-current-agreement")).toHaveText(newAgreement(1, t), cliLive);
    const ownerAgain = await openImpactReview<ImpactReviewRead>(owner, topic);
    const observerRead = await openImpactReview<ImpactReviewRead>(observer, topic);
    for (const page of pages) {
      const screen = impactReview(page);
      await expect(screen.locator("#impact-current-agreement")).toHaveText(newAgreement(1, t));
      await expect(screen.locator("#impact-current").getByText(agreedBy, { exact: true })).toBeVisible();
      await expect(screen.locator("#impact-current-official")).toHaveText(currentOfficial(1, 1, t0));
      await expect(screen.locator(`#impact-change-v${t}-past-agreement`)).toHaveText(pastAgreement(1, t0));
    }
    for (const page of [owner, observer]) {
      const again = impactChange(page, t).locator(`#impact-change-v${t}-my-understanding`);
      await expect(again).toContainText(checkedBefore(t0));
      await expect(again).toContainText(`You checked again at Topic v${t}.`);
    }
    await expect(impactChange(consultant, t).locator(`#impact-change-v${t}-my-understanding`)).toHaveCount(0);
    for (const current of [ownerAgain, observerRead]) {
      expect(current.value.changes[0].my_understanding).toEqual({ checked_at_topic_version: t0, checked_again_at_topic_version: t });
      expect(current.value.current?.agreement).toEqual({ wording_version: 1, topic_version: t, outcome: "agreement", related: 2, agree: 2, agreed_by: [handles[1], handles[0]] });
    }
    expect(shared(ownerAgain.value)).toEqual(shared(observerRead.value));

    // The observer's Only-me revision shows only the observer's private S-02 line and makes no row anywhere.
    await openEvidence(observer, topic);
    as(handles[1], { ReviseMaterial: { material_id: notes, version: 1, filename: "private-notes.md", body: `# ${text.notes} v2`, reason: `Private correction ${unique}` } });
    await expect(observer.locator(`#claim-${notesClaim}`).getByText("Cited material revised: v1 → v2 (your Only-me material) — review needed", { exact: true })).toBeVisible(cliLive);
    const fenced = [owner, consultant].map(page => impactRead<ImpactReviewRead>(page, () => true));
    as(handles[0], { RecordClaim: { body: `Fence claim ${unique}`, form: "Claim", state: "Uncertainty", evidence: [], condition: null, scope: null, review_result: null } });
    const settled = [...await Promise.all(fenced), await openImpactReview<ImpactReviewRead>(observer, topic)];
    for (const [index, page] of [owner, consultant, observer].entries()) {
      expect(settled[index].value.topic_version).toBe(t);
      expect(settled[index].value.changes).toHaveLength(1);
      expect(settled[index].text).not.toContain(text.notes);
      await expect(impactReview(page).locator("ol#impact-changes > li")).toHaveCount(1);
      await noLeaks(page, [text.notes]);
    }

    // Neither the unrelated member nor the owner sees the observer's understanding answers, check reasons or Holder reasons.
    const observerSecrets = [...official.secrets.observer, observed.answer, observed.check, observed.reason];
    for (const [index, page] of [owner, consultant].entries()) {
      for (const secret of observerSecrets) expect(settled[index].text).not.toContain(secret);
      await noLeaks(page, observerSecrets);
    }

    // Another topic of the owner without caused changes stays empty.
    const elsewhere = await openImpactReview<ImpactReviewRead>(owner, other);
    expect(elsewhere.value.changes).toEqual([]);
    await expect(impactReview(owner).locator("#impact-review-empty")).toHaveText(empty);
    await expect(impactReview(owner).locator("ol#impact-changes > li")).toHaveCount(0);
  } finally {
    await Promise.all(contexts.map(context => context.close()));
    rmSync(directory, { recursive: true, force: true });
  }
});

test("an accepted objection's correction and an invariant revision show corrected and dependent claims, objection rulings, the linked artifact and past and current official versions", async ({ browser }) => {
  test.setTimeout(240_000);
  const ids = { invariant: "", artifact: "", b: "", c: "" };
  let artifactTitle = "";
  const fixture = await setupDecisionTopic(browser, "impact-correction", (directory, topic, unique) => {
    const as = (action: unknown) => workbench(directory, topic, handles[0], action).target_id;
    ids.invariant = as({ ProposeInvariant: { statement: `Keep an audit trail ${unique}`, source: `Audit charter ${unique}`, applicability: `Every recorded decision ${unique}` } });
    artifactTitle = `# Audit artifact ${unique}`;
    ids.artifact = importArtifact(directory, handles[0], `${artifactTitle}\n\nThe original stays unchanged when its invariant changes.\n`).artifact_id;
    expect(linkArtifact(handles[0], ids.artifact, topic, ids.invariant)).toMatchObject({ artifact_id: ids.artifact, artifact_version: 1, topic_id: topic });
    // Public evidence for accepting the objection on B.
    as({ RegisterMaterial: { filename: "audit-notes.md", title: `Audit notes ${unique}`, body: `# Audit notes ${unique}`, audience: "Topic members", original_location: null, source_revision: null, authored_at_micros: null } });
    ids.b = as({ RecordClaim: { body: `Most decisions are written down ${unique}`, form: "Claim", state: conditional, evidence: [], condition: `Confirm with the decision log audit ${unique}`, scope: null, review_result: null } });
    ids.c = as({ RecordClaim: { body: `Decision log is complete ${unique}`, form: "Claim", state: "Uncertainty", evidence: [], condition: null, scope: null, review_result: null } });
    as({ RelateClaim: { claim_id: ids.c, related_claim_id: ids.b, kind: "Depends on" } });
  });
  try {
    const [owner, observer, consultant] = fixture.pages;
    const { unique, topic } = fixture;
    const text = {
      b: `Most decisions are written down ${unique}`, c: `Decision log is complete ${unique}`, invariant: `Keep an audit trail ${unique}`,
      bObjection: `Slack threads hold decisions ${unique}`, correction: `Audit found Slack decisions ${unique}`,
      cObjection: `Logs miss hallway talks ${unique}`, unresolved: `Members disagree on hallway talks ${unique}`, invariantReason: `Audit scope widened ${unique}`,
    };
    const agreed = await agreeOnWording(fixture, "Agree");
    const t0 = agreed.topicVersion;
    await officializeVersion(observer, fixture.pages, 1, t0);

    // The unrelated member opens S-09 from the topic screen's navigation: the invariant proposal and key question have no recorded cause.
    const entry = workspaceNav(consultant).getByRole("link", { name: "Impact", exact: true });
    await expect(entry).toHaveAttribute("href", `/topics/${topic}/impact`);
    const initial = await openImpactReview<ImpactReviewRead>(consultant, topic, () => entry.click());
    await expect(consultant).toHaveURL(new RegExp(`/topics/${topic}/impact$`));
    expect(initial.value).toMatchObject({ topic_version: t0, changes: [], current: null });
    const view = impactReview(consultant);
    await expect(view.locator("#impact-review-empty")).toHaveText(empty);
    await expect(view.locator("#impact-review-uncaused")).toHaveText(uncaused);

    // The consultant objects to B; the owner accepts it with public evidence on the evidence and claims area, correcting B (the objection.spec path).
    await goToArea(owner, "evidence");
    workbench(fixture.directory, topic, handles[2], { RaiseObjection: { claim_id: ids.b, version: claimVersion(await freshWorkbench(fixture), ids.b), cited_evidence: null, reason: text.bObjection } });
    const bObjection = owner.locator(`#claim-${ids.b} article[id^="objection-"]`).filter({ hasText: text.bObjection });
    await expect(bObjection).toContainText("Reviewing", cliLive);
    const corrected = impactRead<ImpactReviewRead>(consultant, value => value.changes.length === 1);
    const accept = await form(bObjection, "Resolve objection");
    await accept.getByRole("combobox", { name: "Resolution", exact: true }).selectOption("Accepted");
    await accept.getByRole("combobox", { name: "Verification state", exact: true }).selectOption("Uncertainty");
    await accept.getByLabel("Review result", { exact: true }).fill(text.correction);
    await accept.getByLabel("Known reason", { exact: true }).fill(text.correction);
    await accept.getByRole("checkbox", { name: `Audit notes ${unique} v1`, exact: true }).check();
    await accept.getByRole("button", { name: "Resolve objection", exact: true }).click();
    await expect(owner.locator(`#claim-${ids.b}`)).toContainText(`Corrected after objection: ${conditional} → Uncertainty; result ${text.correction}`, live);
    const t1 = t0 + 1;
    const correctedRead = await corrected;
    expect(correctedRead.value.topic_version).toBe(t1);
    expect(correctedRead.value.changes[0]).toMatchObject({
      topic_version: t1, topic_versions: [t1], kinds: ["claim_corrected"], reason: text.correction, changed_by: handles[0], material_id: null,
      claims: [
        { claim_id: ids.b, claim: text.b, state: "Uncertainty", previous_state: conditional, role: "corrected", review: "not_applicable" },
        { claim_id: ids.c, claim: text.c, state: "Uncertainty", previous_state: null, role: "depends_on_corrected", review: "review_needed" },
      ],
      objections: [{
        claim_id: ids.b, claim: text.b, raised_by: handles[2], reason: text.bObjection, status: "accepted",
        resolution: { status: "accepted", resolved_by: handles[0], reason: text.correction }, made_this_change: true,
      }],
      official: { official_version: 1, wording_version: 1, topic_version: t0, current: true, replaced_by: null, determined: false },
      executions: [], artifacts: [],
    });
    const row1 = impactChange(consultant, t1);
    await expect(row1).toHaveAttribute("data-change-kinds", "claim_corrected");
    await expect(row1.locator(`#impact-change-v${t1}-causes > li`)).toHaveText([`“${text.b}” was corrected after an objection: ${conditional} → Uncertainty.`]);
    await expect(row1.locator(`#impact-change-v${t1}-reason`)).toHaveText(`Reason: ${text.correction}`);
    await expect(row1.locator(`#impact-change-v${t1}-by`)).toHaveText(changedBy);
    const claims = row1.locator(`#impact-change-v${t1}-claims > li`);
    await expect(claims).toHaveCount(2);
    await expect(claims.nth(0)).toHaveAttribute("data-claim-role", "corrected");
    await expect(claims.nth(0)).toContainText(`“${text.b}” — corrected from ${conditional} to Uncertainty.`);
    await expect(claims.nth(1)).toHaveAttribute("data-claim-role", "depends_on_corrected");
    await expect(claims.nth(1)).toContainText(`“${text.c}” — Uncertainty. Depends on the corrected claim. Review needed.`);
    // A corrected claim carries no review marker (after the dependent claim's marker above).
    await expect(claims.nth(0)).not.toContainText("Review needed.");
    await expect(claims.nth(0)).not.toContainText("Reviewed since this change.");
    const objections = row1.locator(`#impact-change-v${t1}-objections > li`);
    await expect(objections).toHaveCount(1);
    await expect(objections).toHaveAttribute("data-objection-status", "accepted");
    await expect(objections).toContainText(`Objection by tracer_consultant to “${text.b}”: ${text.bObjection} — accepted.`);
    await expect(objections.getByText(`Accepted by tracer_owner: ${text.correction}.`, { exact: true })).toBeVisible();
    await expect(objections.getByText("Accepting this objection made this change.", { exact: true })).toBeVisible();
    await expect(row1.locator(`#impact-change-v${t1}-decision-impact`)).toHaveText(undetermined(1, t1));
    await expect(row1.locator(`#impact-change-v${t1}-past-agreement`)).toHaveText(pastAgreement(1, t0));
    await expect(row1.locator(`#impact-change-v${t1}-official-1`)).toHaveAttribute("data-official-state", "current");
    // Without executions the owner is listed only as a related member, and the row has no execution or artifact section.
    await expect(row1.locator(`#impact-change-v${t1}-people > li`)).toHaveText([`tracer_observer — ${relatedRole(t1)}`, `tracer_owner — ${relatedRole(t1)}`]);
    await expect(row1.getByRole("heading", { name: "Executions", exact: true })).toHaveCount(0);
    await expect(row1.getByRole("heading", { name: "Linked artifacts", exact: true })).toHaveCount(0);
    await expect(row1.getByRole("link", { name: "Open the source in the topic workbench", exact: true })).toHaveCount(0);

    // The observer objects to the dependent claim C; an Unresolved ruling does not advance the topic.
    workbench(fixture.directory, topic, handles[1], { RaiseObjection: { claim_id: ids.c, version: claimVersion(await freshWorkbench(fixture), ids.c), cited_evidence: null, reason: text.cObjection } });
    const cObjection = owner.locator(`#claim-${ids.c} article[id^="objection-"]`).filter({ hasText: text.cObjection });
    await expect(cObjection).toContainText("Reviewing", cliLive);
    const ruled = impactRead<ImpactReviewRead>(consultant, value => value.changes[0]?.objections.some(objection => objection.claim_id === ids.c && objection.status === "unresolved") ?? false);
    const rule = await form(cObjection, "Resolve objection");
    await rule.getByRole("combobox", { name: "Resolution", exact: true }).selectOption("Unresolved");
    await rule.getByLabel("Known reason", { exact: true }).fill(text.unresolved);
    await rule.getByRole("button", { name: "Resolve objection", exact: true }).click();
    await expect(cObjection).toContainText(`Unresolved · Resolved by ${handles[0]}`, live);
    const ruledRead = await ruled;
    expect(ruledRead.value.topic_version).toBe(t1);
    expect(ruledRead.value.changes).toHaveLength(1);
    expect(ruledRead.value.changes[0].objections[1]).toEqual({
      claim_id: ids.c, claim: text.c, raised_by: handles[1], reason: text.cObjection, status: "unresolved",
      resolution: { status: "unresolved", resolved_by: handles[0], reason: text.unresolved }, made_this_change: false,
    });
    await expect(view.locator("[data-reflected-cursor] > p").first()).toContainText(`Topic v${t1} ·`);
    await expect(objections).toHaveCount(2);
    await expect(objections.nth(1)).toHaveAttribute("data-objection-status", "unresolved");
    await expect(objections.nth(1)).toContainText(`Objection by tracer_observer to “${text.c}”: ${text.cObjection} — unresolved.`);
    await expect(objections.nth(1).getByText(`Unresolved by tracer_owner: ${text.unresolved}.`, { exact: true })).toBeVisible();
    await expect(objections.nth(1).getByText("Accepting this objection made this change.", { exact: true })).toHaveCount(0);

    // Both related members check again, agree and officialize version 2: the row's official version 1 becomes past.
    for (const page of [owner, observer]) {
      await goToArea(page, "decision");
      await expect(decisionPanel(page).locator("[data-reflected-cursor] > p").first()).toContainText(`Topic v${t1} ·`, live);
      await goToArea(page, "understanding");
      await expect(understanding(page).locator("[data-reflected-cursor] > p").first()).toContainText(`Topic v${t1} ·`, live);
    }
    await checkUnderstanding(owner, agreed.question, `Owner understands the corrected pilot ${unique}`, `Owner rechecked the corrected pilot ${unique}`);
    await checkUnderstanding(observer, agreed.question, `Observer understands the corrected pilot ${unique}`, `Observer rechecked the corrected pilot ${unique}`);
    for (const page of [owner, observer]) await goToArea(page, "decision");
    await stateDecision(owner, "Agree", "RelatedMembers", `Owner agrees after the correction ${unique}`);
    await stateDecision(observer, "Agree", "Holder", `Observer agrees after the correction ${unique}`);
    for (const page of [owner, observer]) await expect(decisionPanel(page).getByText(consensusOn, { exact: true })).toBeVisible();
    const replaced = impactRead<ImpactReviewRead>(consultant, value => value.current?.official?.official_version === 2);
    await officializeVersion(observer, [owner, observer], 2, t1);
    expect((await replaced).value.changes[0].official).toEqual({ official_version: 1, wording_version: 1, topic_version: t0, current: false, replaced_by: 2, determined: false, reconsideration: { reconsideration: 1, opened_by_this_change: true } });
    const past = row1.locator(`#impact-change-v${t1}-official-1`);
    await expect(past).toHaveAttribute("data-official-state", "past");
    for (const line of [officialWhen(1, 1, t0), replacedBy(2), officialUndetermined]) await expect(past).toContainText(line);
    await expect(view.locator("#impact-current-official")).toHaveText(currentOfficial(2, 1, t1));
    await expect(view.locator("#impact-current-agreement")).toHaveText(newAgreement(1, t1));

    // Revising the invariant adds a newer row with the linked artifact's impact fact and no claim section.
    const workbenchNow = await freshWorkbench(fixture);
    const invariant = workbenchNow.invariants.find(entry => entry.invariant_id === ids.invariant)!;
    const revised = impactRead<ImpactReviewRead>(consultant, value => value.changes.length === 2);
    workbench(fixture.directory, topic, handles[0], {
      ReviseInvariant: {
        invariant_id: ids.invariant, version: invariant.version, statement: text.invariant, source: `Audit charter v2 ${unique}`,
        applicability: `Every recorded decision and meeting ${unique}`, reason: text.invariantReason,
      },
    });
    const t2 = t1 + 1;
    const final = await revised;
    expect(final.value.topic_version).toBe(t2);
    expectShape(final.value);
    expect(final.value.changes.map(change => change.topic_version)).toEqual([t2, t1]);
    expect(final.value.changes[0]).toMatchObject({
      topic_version: t2, topic_versions: [t2], kinds: ["invariant_revised"], reason: text.invariantReason, changed_by: handles[0], material_id: null,
      claims: [], objections: [], artifacts: [{ number: 1, artifact_version: 1 }], executions: [],
      official: { official_version: 2, wording_version: 1, topic_version: t1, current: true, replaced_by: null, determined: false },
    });
    expect(final.value.changes[1].artifacts).toEqual([]);
    await expect.poll(() => view.locator("ol#impact-changes > li").evaluateAll(items => items.map(item => item.id)), cliLive).toEqual([`impact-change-v${t2}`, `impact-change-v${t1}`]);
    const row2 = impactChange(consultant, t2);
    await expect(row2).toHaveAttribute("data-change-kinds", "invariant_revised");
    await expect(row2.locator(`#impact-change-v${t2}-causes > li`)).toHaveText([`Invariant “${text.invariant}” was revised to v2.`]);
    await expect(row2.locator(`#impact-change-v${t2}-reason`)).toHaveText(`Reason: ${text.invariantReason}`);
    await expect(row2.locator(`#impact-change-v${t2}-by`)).toHaveText(changedBy);
    await expect(row2.locator(`#impact-change-v${t2}-artifacts > li`)).toHaveText([importedImpactText(1, 1)]);
    const current = row2.locator(`#impact-change-v${t2}-official-2`);
    await expect(current).toHaveAttribute("data-official-state", "current");
    for (const line of [officialWhen(2, 1, t1), stillCurrent, officialUndetermined]) await expect(current).toContainText(line);
    await expect(row2.locator(`#impact-change-v${t2}-past-agreement`)).toHaveText(pastAgreement(1, t1));
    // An invariant cause affects no claim (after the artifact line above), and only its own row carries the artifact fact.
    await expect(row2.getByRole("heading", { name: "Affected claims", exact: true })).toHaveCount(0);
    await expect(row2.locator(`#impact-change-v${t2}-claims`)).toHaveCount(0);
    await expect(row2.getByRole("heading", { name: "Objections on these claims", exact: true })).toHaveCount(0);
    await expect(row1.locator(`#impact-change-v${t1}-artifacts`)).toHaveCount(0);
    await expect(view.locator("#impact-current-agreement")).toHaveText(noAgreement(t2, 0, 2, 1));
    await expect(view.locator("#impact-current-official")).toHaveText(currentOfficial(2, 1, t1));

    // The read and the page carry no artifact id or content, and no identifier but the affected claims'.
    for (const secret of [ids.artifact, artifactTitle, "The original stays unchanged"]) expect(final.text).not.toContain(secret);
    await noLeaks(consultant, [ids.artifact, artifactTitle, "The original stays unchanged"]);
    onlyIds(final.value, unique, [ids.b, ids.c]);
  } finally {
    await fixture.close();
  }
});

test("a premise chain change and an overlapping material revision determine the decision and its official version, one row per source, and a nonmember gets the unknown-topic answer", async ({ browser }) => {
  test.setTimeout(240_000);
  let seeded: PremiseClaims | undefined;
  let outside = "";
  const fixture = await setupDecisionTopic(browser, "impact-premise", (directory, topic, unique) => {
    seeded = seedPremiseClaims(directory, topic, unique);
    outside = seedTopic(directory, `impact-review-outside-${unique}`, {
      owner: handles[0], title: `Impact review outside ${unique}`, purpose: "Keep a topic the consultant is not in", members: [handles[1]],
      related: [{ handle: handles[0], reason: `Owns the outside topic ${unique}` }],
    });
  });
  try {
    const [owner, observer, consultant] = fixture.pages;
    const { unique, topic } = fixture;
    const claims = seeded!;
    const { text } = claims;
    const agreed = await agreeOnWording(fixture, "Agree", { premise: { state: conditional, claim: text.p } });
    const t0 = agreed.topicVersion;
    await officializeVersion(observer, fixture.pages, 1, t0);
    await goToArea(observer, "overview");
    await registerExecution(observer, { name: `Pilot rollout ${unique}`, description: `Roll the pilot out to the first teams ${unique}`, assignee: handles[0], reversibility: "reversible" });
    const initial = await openImpactReview<ImpactReviewRead>(consultant, topic);
    expect(initial.value.changes).toEqual([]);
    const view = impactReview(consultant);

    // Reviewing Q, on which the premise P depends, records a premise change (Q keeps citing the pilot log).
    const q = claimVersion(await freshWorkbench(fixture), claims.q);
    const reviewed = impactRead<ImpactReviewRead>(consultant, value => value.changes.length === 1);
    workbench(fixture.directory, topic, handles[0], {
      ReviewClaim: { claim_id: claims.q, version: q, condition: text.qCondition, state: "Uncertainty", evidence: [{ material_id: claims.material, version: 1 }], result: `Two folders had no notes ${unique}` },
    });
    const t = t0 + 1;
    const read = await reviewed;
    expect(read.value.topic_version).toBe(t);
    expectShape(read.value);
    const premiseCause = `Premise changed — review needed: “${text.q}”, on which decision premise “${text.p}” depends, changed from ${conditional} to Uncertainty at Topic v${t}.`;
    expect(read.value.changes[0]).toMatchObject({
      topic_version: t, topic_versions: [t], kinds: ["premise_changed"], causes: [premiseCause], material_id: null,
      claims: [
        { claim_id: claims.p, claim: text.p, state: conditional, previous_state: null, role: "premise", review: "review_needed" },
        { claim_id: claims.q, claim: text.q, state: "Uncertainty", previous_state: null, role: "premise_chain" },
      ],
      decision: { wording_version: 1, determined: true, premise_changes: [premiseCause], chain: [text.p, text.q] },
      official: { official_version: 1, wording_version: 1, topic_version: t0, current: true, replaced_by: null, determined: true },
      executions: [{
        number: 1, assignee: handles[0], reversibility: "reversible", treated_as_irreversible: false, state: "not_judged",
        judgment_request: { reconsideration: 1, official_version: 1, effect: "judgment_needed", topic_version: t, reconsideration_open: true },
      }],
    });
    const row = impactChange(consultant, t);
    await expect(row).toHaveAttribute("data-change-kinds", "premise_changed");
    await expect(row.getByRole("heading", { level: 2, name: `Change at Topic v${t}`, exact: true })).toBeVisible();
    await expect(row.locator(`#impact-change-v${t}-causes > li`)).toHaveText([premiseCause]);
    const rowClaims = row.locator(`#impact-change-v${t}-claims > li`);
    await expect(rowClaims).toHaveCount(2);
    await expect(rowClaims.nth(0)).toHaveAttribute("data-claim-role", "premise");
    await expect(rowClaims.nth(0)).toContainText(`“${text.p}” — ${conditional}. Decision premise. Review needed.`);
    await expect(rowClaims.nth(1)).toHaveAttribute("data-claim-role", "premise_chain");
    await expect(rowClaims.nth(1)).toContainText(`“${text.q}” — Uncertainty. In the premise chain of the decision.`);
    const decision = row.locator(`#impact-change-v${t}-decision`);
    await expect(row.locator(`#impact-change-v${t}-decision-impact`)).toHaveText(determined(1));
    await expect(decision.getByRole("listitem").filter({ hasText: premiseCause })).toHaveCount(1);
    await expect(decision.getByText(`Chain: “${text.p}” → “${text.q}”`, { exact: true })).toBeVisible();
    await expect(row.locator(`#impact-change-v${t}-past-agreement`)).toHaveText(pastAgreement(1, t0));
    const officialItem = row.locator(`#impact-change-v${t}-official-1`);
    await expect(officialItem).toHaveAttribute("data-official-state", "current");
    for (const line of [officialWhen(1, 1, t0), stillCurrent, officialDetermined]) await expect(officialItem).toContainText(line);
    const execution = row.locator(`#impact-change-v${t}-execution-1`);
    for (const line of [`Execution 1: Pilot rollout ${unique}`, "Execution state: Not judged", "Reversible", `Assignee: ${handles[0]}`]) await expect(execution).toContainText(line);
    // The reconsideration this premise change opened asks a judgment of the reversible execution without stopping it (5.9).
    await expect(execution).toHaveAttribute("data-execution-state", "not_judged");
    await expect(row.locator(`#impact-change-v${t}-execution-1-request`)).toHaveText("Judgment needed since reconsideration 1 of official version 1; reversible, so it may continue.");
    await expect(row.locator(`#impact-change-v${t}-people > li`)).toHaveText([
      `tracer_observer — ${relatedRole(t)}`,
      `tracer_owner — ${ownerRole}; ${relatedRole(t)}; assignee of Execution 1`,
    ]);

    // The observer's decision-premise attention item (on the overview: the next step or the list) ends with the link to this row.
    const premiseItem = attentionItem(observer).filter({ hasText: "Reason: A premise of the decision changed — review needed." });
    await expect(premiseItem.getByRole("link")).toHaveText(["Open decision and consensus", "Open the premise", impactLink], cliLive);
    await expect(premiseItem.getByRole("link", { name: impactLink, exact: true })).toHaveAttribute("href", `/topics/${topic}/impact#impact-change-v${t}`);

    // Revising the pilot log Q cites records the material cause and a premise cause from one source: one row, two versions.
    const overlapped = impactRead<ImpactReviewRead>(consultant, value => value.changes.length === 2);
    workbench(fixture.directory, topic, handles[0], { ReviseMaterial: { material_id: claims.material, version: 1, filename: "pilot-log.md", body: `# ${text.material} v2`, reason: `The pilot log gained a second week ${unique}` } });
    await expect(decisionPanel(owner).locator("[data-reflected-cursor] > p").first()).toContainText(`Topic v${t + 2} ·`, cliLive);
    await expectTopicVersionOf(view, decisionPanel(owner));
    const both = await overlapped;
    expect(both.value.topic_version).toBe(t + 2);
    expectShape(both.value);
    const materialPremise = `Premise changed — review needed: “${text.material}” changed from v1 to v2 at Topic v${t + 2}; it is cited by “${text.q}”, on which decision premise “${text.p}” depends.`;
    expect(both.value.changes.map(change => change.topic_version)).toEqual([t + 1, t]);
    expect(both.value.changes[0]).toMatchObject({
      topic_version: t + 1, topic_versions: [t + 1, t + 2], kinds: ["material_revised", "premise_changed"],
      causes: [`“${text.material}” changed from v1 to v2.`, materialPremise], material_id: claims.material, changed_by: handles[0],
      decision: { wording_version: 1, determined: true, before: { wording_version: 1, topic_version: t, outcome: "no_agreement", related: 2, agree: 0, agreed_by: [] } },
      official: { official_version: 1, current: true, determined: true },
      // Joining the open reconsideration as a cause makes no new judgment request (5.9).
      executions: [{ number: 1, state: "not_judged", judgment_request: { reconsideration: 1, topic_version: t, reconsideration_open: true } }],
    });
    const joined = impactChange(consultant, t + 1);
    await expect(joined).toHaveAttribute("data-change-kinds", "material_revised premise_changed");
    await expect(joined.getByRole("heading", { level: 2, name: `Change at Topic v${t + 1}–v${t + 2}`, exact: true })).toBeVisible();
    await expect(joined.locator(`#impact-change-v${t + 1}-causes > li`)).toHaveText([`“${text.material}” changed from v1 to v2.`, materialPremise]);
    await expect(joined.locator(`#impact-change-v${t + 1}-claims > li[data-claim-role="cites_source"]`)).toContainText(`“${text.q}” — Uncertainty. Cites the changed source.`);
    await expect(joined.locator(`#impact-change-v${t + 1}-decision-impact`)).toHaveText(determined(1));
    await expect(joined.locator(`#impact-change-v${t + 1}-past-agreement`)).toHaveText(noPastAgreement(1, t, 0, 2));
    await expect(joined.locator(`#impact-change-v${t + 1}-official-1`)).toContainText(officialDetermined);
    await expect(view.locator("ol#impact-changes > li")).toHaveCount(2);
    await expect(view.locator(`li#impact-change-v${t + 2}`)).toHaveCount(0);
    onlyIds(both.value, unique, [claims.p, claims.q, claims.material]);

    // A topic the consultant is not a member of and an unknown topic give the same answer.
    const outsideAnswer = await unavailable(consultant, outside);
    const unknown = randomUUID();
    const unknownAnswer = await unavailable(consultant, unknown);
    expect(unknownAnswer).toBe(outsideAnswer);
    expect(outsideAnswer).not.toContain(outside);
    await noLeaks(consultant, [`Impact review outside ${unique}`]);
  } finally {
    await fixture.close();
  }
});

/** The overview's attention item, whether it is the next step (the first item) or in the attention list (the rest). */
const attentionItem = (page: Page) => nextStep(page).getByRole("listitem").or(attentionItems(page));

/** Opens the preview as `page` (a related member), officializes the agreed wording v1 and waits until every page states official `version`. */
async function officializeVersion(page: Page, pages: Page[], version: number, topicVersion: number) {
  await openPreview(page);
  const { response } = await officialize(page);
  expect(response.ok(), await response.text()).toBe(true);
  expect((await response.json()).official_version).toBe(version);
  for (const each of pages) {
    await expect(each.locator("#decision-official-status")).toHaveText(`Official version ${version} records decision wording v1 at Topic v${topicVersion}. Read it in the Official view of the topic workbench.`, live);
  }
}

/** A fresh authorized workbench read through the owner's captured request, for the versions CLI commands must name. */
async function freshWorkbench(fixture: DecisionFixture): Promise<WorkbenchRead> {
  const read = await replay(fixture.pages[0], fixture.workbenchRequest, fixture.workbenchRequest.postDataJSON());
  expect(read.ok, read.text).toBe(true);
  const body = JSON.parse(read.text);
  expect(body.status).toBe("ready");
  return body.value as WorkbenchRead;
}

function claimVersion(read: WorkbenchRead, claim: string): number {
  return read.claims.find(entry => entry.claim_id === claim)!.version;
}

/** Opens S-09 of `topic` and returns the server's answer, which must render only the unknown-topic alert. */
async function unavailable(page: Page, topic: string): Promise<string> {
  const answered = page.waitForResponse(candidate => candidate.url().includes("read_impact_review_reflected") && candidate.request().postDataJSON()?.topic_id === topic);
  await page.goto(routes.impact(topic));
  const response = await answered;
  const body = await response.text();
  await expect(page.getByRole("alert").filter({ hasText: /^Topic unavailable$/ })).toBeVisible();
  await expect(page.locator("ol#impact-changes")).toHaveCount(0);
  await expect(page.locator("#impact-review-empty")).toHaveCount(0);
  return `${response.status()} ${body}`;
}

/** The read without the read time and the viewer's own understanding check, reconsideration and participation-scope permissions, to compare what members see. */
function shared(value: ImpactReviewRead) {
  return {
    ...value, read_at_micros: 0, changes: value.changes.map(change => ({ ...change, my_understanding: null })),
    reconsiderations: value.reconsiderations?.map(item => ({ ...item, viewer_may_confirm: false, viewer_confirmed: false })),
    scope: { ...value.scope, viewer_may_raise: false, viewer_open_objection: null, objections: value.scope.objections.map(item => ({ ...item, viewer_may_judge: false })) },
  };
}

/** Every identifier in the read is one of `allowed` (the test's unique marker inside texts is not an identifier of the read). */
function onlyIds(value: ImpactReviewRead, unique: string, allowed: string[]) {
  const found = JSON.stringify(value).split(unique).join("").match(uuids) ?? [];
  const permitted = new Set(allowed.map(id => id.toLowerCase()));
  expect(found.length).toBeGreaterThan(0);
  for (const id of found) expect(permitted.has(id.toLowerCase()), id).toBe(true);
}

const keys = (value: object) => Object.keys(value).sort();

function expectShape(value: ImpactReviewRead) {
  // A reconsideration list (5.8) is present only once a recorded change reached official content.
  expect(keys(value)).toEqual(value.reconsiderations ? [...readKeys, "reconsiderations"].sort() : readKeys);
  expect(value.schema_version).toBe(1);
  if (value.current) {
    expect(keys(value.current)).toEqual(["agreement", "official"]);
    if (value.current.agreement) expect(keys(value.current.agreement)).toEqual(agreementKeys);
    if (value.current.official) expect(keys(value.current.official)).toEqual(officialRecordKeys);
  }
  for (const change of value.changes) {
    expect(keys(change)).toEqual(changeKeys);
    for (const claim of change.claims) expect(keys(claim)).toEqual(claimKeys);
    for (const objection of change.objections) {
      expect(keys(objection)).toEqual(objectionKeys);
      if (objection.resolution) expect(keys(objection.resolution)).toEqual(resolutionKeys);
    }
    if (change.my_understanding) expect(keys(change.my_understanding)).toEqual(understandingKeys);
    if (change.decision) {
      expect(keys(change.decision)).toEqual(decisionKeys);
      expect(keys(change.decision.before)).toEqual(agreementKeys);
    }
    if (change.official) {
      expect(keys(change.official)).toEqual(change.official.reconsideration ? [...officialKeys, "reconsideration"].sort() : officialKeys);
      if (change.official.reconsideration) expect(keys(change.official.reconsideration)).toEqual(["opened_by_this_change", "reconsideration"]);
    }
    for (const execution of change.executions) {
      expect(keys(execution)).toEqual("judgment_request" in execution ? [...executionKeys, "judgment_request"].sort() : executionKeys);
      if ("judgment_request" in execution) expect(keys(execution.judgment_request as object)).toEqual(judgmentRequestKeys);
    }
    for (const artifact of change.artifacts) expect(keys(artifact)).toEqual(artifactKeys);
    for (const person of change.people) expect(keys(person)).toEqual(personKeys);
  }
}
