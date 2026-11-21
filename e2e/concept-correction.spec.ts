import { randomUUID } from "node:crypto";
import { expect, test } from "@playwright/test";
import type { Page, Request } from "@playwright/test";
import {
  noSurfaceCodes, artifactImpacts, artifactsRead, attentionReasons, cliLive, commandId, conceptMaterialChoice, conceptSubmit, conceptsPanel, containsJsonString, correctLink, correctMeaning, createConcept,
  endKey, events, executionItem, executionRequest, fillConcept, formOpener, formRegion, formStatus, formUnknown, generatePrd, haltedOpen, impactAt, impactChange, impactReview, linkItem, live,
  loseNextResponse, meaningItem, noLeaks, goToArea, officializedWithPremise, onlyIds, openArtifacts, openChange, openClientRelay, openConcepts, openHeading, openImpactReview, opened,
  openRecordedChange, openTopicAttention, poseClientQuestion, probe, reconsiderationPanel, recordAnchor, recordClientAnswer, recordLink, recordProgress, registerExecution, reloadConcepts, replayText, retractLink,
  run, seedTopic, seedTopicAccounts, targetCandidate, routes, utcDay, uuid, workbench, dissentPart, reachedResult,
} from "./support";
import type { ArtifactImpactRead, CorrectionImpactRead } from "./support";

const handles = ["tracer_owner", "tracer_observer", "tracer_consultant"] as const;
const [OWNER, OBSERVER, CONSULTANT] = handles;
const passwords = [process.env.TRACER_OWNER_PASSWORD, process.env.TRACER_OBSERVER_PASSWORD, process.env.TRACER_CONSULTANT_PASSWORD];
if (!process.env.IDEAPOT_CLI || passwords.some(value => !value)) throw new Error("Set IDEAPOT_CLI and all three TRACER account passwords");

type ImpactChangeRead = {
  topic_version: number; kinds: string[]; causes: string[]; reason: string | null; changed_by: string | null;
  claims: { claim_id: string; claim: string; role: string; review: string }[];
  official: { official_version: number; reconsideration?: { reconsideration: number; opened_by_this_change: boolean } } | null;
  executions: { number: number; state: string; judgment_request?: { effect: string; reconsideration: number; official_version: number; topic_version: number } }[];
  concept_correction?: { concept: number; meaning: number; previous_version: number; version: number; statements: { statement: number; version: number }[]; dependent_meanings: { concept: number; meaning: number }[] };
} & Record<string, unknown>;
type ImpactReviewRead = { topic_version: number; read_at_micros: number; changes: ImpactChangeRead[]; reconsiderations?: unknown[] } & Record<string, unknown>;
type AttentionList = { items: { reason: string; links: { label: string; anchor: string; screen?: string }[] }[] };
type Lineage = { source: string; state: string | null; version: number | null; member: string | null };
type Draft = { version: number; standing: string; sections: { heading: string; lineage: Lineage[] }[]; impacts?: ArtifactImpactRead[] };
type ArtifactsRead = { topic_version: number; drafts: Draft[] };

// Exact S-06, S-09, S-02, S-08, S-10 and attention strings (crates/web/src/{concept,impact,workbench}.rs,
// crates/application/src/services/{context_reason,impact,attention/items,artifact_generated/impact}.rs).
const corrected = "Meaning corrected.";
const impactHeading = "Correction impact";
const linksLabel = "Recorded links at the earlier meaning";
const noLinks = "No recorded links reach claims or decisions; other dependence is not known.";
const decisionReached = "Decision impact: reached";
const decisionNotReached = "Decision impact: not reached by recorded links; other dependence is not known.";
const claimLine = "A concept meaning this claim is linked to was corrected.";
const attentionReason = "A concept meaning your claim is linked to was corrected.";
/** The way to the corrected meaning, alike from the S-09 row and from the claim (12.6 `OpenConceptLink`). */
const openConcept = "Open concept";
const topicUnavailable = "Topic unavailable";
const conditional = "Conditional assumption";
const impactHalted = (r: number, v: number) => `Halted pending judgment since reconsideration ${r} of official version ${v}.`;
/** The S-09 cause sentence of a correction's row. */
const rowCause = (c: number, m: number, p: number, n: number) => `Concept ${c}, meaning ${m} was corrected from v${p} to v${n}.`;
/** The S-07, S-08 and reconsideration cause sentence of a correction that advanced the topic. */
const conceptCause = (c: number, m: number, p: number, n: number) => `${rowCause(c, m, p, n).slice(0, -1)}; recorded links to it may depend on the earlier meaning.`;
/** The S-10 cause of a correction that reached a draft part. */
const draftCause = (c: number, m: number, p: number, n: number) => `Concept ${c}, meaning ${m} corrected (v${p} → v${n}).`;
// Fixed key sets: a correction that reached the decision carries its reconsideration and row anchor; the S-09 row block (crates/wire/src/{concept,impact}.rs).
const reachedKeys = ["change_anchor", "claims", "decision", "dependent_meanings", "officials", "reconsideration", "statements", "wordings"];
const rowCorrectionKeys = ["concept", "dependent_meanings", "meaning", "previous_version", "statements", "version"];
const nothingLinked: CorrectionImpactRead = { decision: "not_reached", claims: [], wordings: [], officials: [], statements: [], dependent_meanings: [] };

/** The correction impact section of version `version` of meaning `meaning` on the open S-06. */
const impactOf = (page: Page, meaning: number, version: number) => conceptsPanel(page).locator(`section#meaning-${meaning}-v${version}-impact`);

/** How many content-free notifications of each kind the page's probe has seen for `topic`. */
async function kindCounts(page: Page, topic: string): Promise<Record<string, number>> {
  const counts: Record<string, number> = {};
  for (const entry of await events(page)) if (entry.notification.topic_id === topic) counts[entry.notification.kind] = (counts[entry.notification.kind] ?? 0) + 1;
  return counts;
}

/** Runs `open` and returns its result with the `endpoint` read request the page sent for `topic`, to replay with other bodies. */
async function captured<T>(page: Page, topic: string, endpoint: string, open: () => Promise<T>): Promise<{ value: T; request: Request }> {
  const sent = page.waitForRequest(candidate => candidate.url().includes(endpoint) && candidate.postDataJSON()?.topic_id === topic);
  const value = await open();
  return { value, request: await sent };
}

/** The captured read request's own body for `topic`. */
const bodyFor = (request: Request, topic: string) => JSON.stringify({ ...request.postDataJSON(), topic_id: topic });

/** A copy of the raw posted command body `body` (`{ request }`) with a new command id and the given changes. */
function reissue(body: string, change: Record<string, unknown> = {}): string {
  const posted: { request: Record<string, unknown> } = JSON.parse(body);
  return JSON.stringify({ request: { ...posted.request, command_id: randomUUID(), ...change } });
}

test("a corrected meaning linked to the official premise chain and the official record advances the topic once, opens reconsideration 1 and halts the irreversible execution in one commit, shown on S-06, S-09, S-08, S-02 and attention; relinking and retracting clear the claim review while the recorded change stays", async ({ browser }) => {
  test.setTimeout(600_000);
  let outside = "";
  const { fixture, claims } = await officializedWithPremise(browser, "concept-correction-reach", (directory, _topic, unique) => {
    // Another topic of the same owner that the consultant belongs to; it must not move.
    outside = seedTopic(directory, `concept-correction-other-${unique}`, {
      owner: OWNER, title: `Concept correction other ${unique}`, purpose: "Keep another topic of the same members", members: [CONSULTANT], related: [{ handle: OWNER, reason: `Owns the other topic ${unique}` }],
    });
  });
  try {
    const [owner, observer, consultant] = fixture.pages;
    const { topic, unique } = fixture;
    const { text } = claims;
    // Two executions on official version 1 (on the impact area): an open irreversible one and an already completed one.
    await goToArea(observer, "impact");
    await registerExecution(observer, { name: `Vendor contract ${unique}`, description: `Sign the pilot vendor contract ${unique}`, assignee: OBSERVER, reversibility: "irreversible" });
    await registerExecution(observer, { name: `Kickoff mail ${unique}`, description: `Send the kickoff mail ${unique}`, assignee: OBSERVER, reversibility: "irreversible" });
    await recordProgress(observer, 2, `Mail sent ${unique}`, true);
    await expect(executionItem(observer, 2).locator("#execution-2-progress")).toHaveText("Progress: Completed");
    const otherBefore = await openImpactReview<ImpactReviewRead>(owner, outside);
    expect(otherBefore.value.changes).toEqual([]);

    // The owner records a meaning and links it to the premise P, the official record and P's dependency Q (both in the premise chain).
    await openConcepts(owner, topic);
    await openConcepts(consultant, topic);
    await createConcept(owner, { term: "Decision log", text: `A decision log is the record of every decision ${unique}` });
    const linking = await reloadConcepts(owner);
    const [p, q, record] = [targetCandidate(linking, "claim", text.p), targetCandidate(linking, "claim", text.q), targetCandidate(linking, "official")];
    await recordLink(owner, { meaning: endKey(1, 1, 1), target: p.key });
    await recordLink(owner, { meaning: endKey(1, 1, 1), target: record.key });
    await recordLink(owner, { meaning: endKey(1, 1, 1), target: q.key });
    await expect(linkItem(consultant, 3)).toBeVisible(live);
    const before = await reloadConcepts(owner);
    expect(before.concepts[0].meanings[0].current.correction_impact).toBeUndefined();
    const t = before.topic_version + 1;
    await probe(consultant);

    // The correction reaches the decision: the status line says so once the re-read shows the recorded change.
    const reason = `The log also keeps the rejected options ${unique}`;
    const correction = await correctMeaning(owner, 1, { text: `A decision log is the record of every decision and its rejected options ${unique}`, reason }, reachedResult);
    expect(correction.result).toMatchObject({ concept: 1, meaning: 1, version: 2 });

    // One commit: the concept event, the topic advance, reconsideration 1 and one judgment request (the completed execution gets none), and nothing for the other topic.
    await expect.poll(() => kindCounts(consultant, topic), cliLive).toEqual({ concept: 1, topic: 1, agreement: 1, execution: 1 });
    expect(await kindCounts(consultant, outside)).toEqual({});
    await expect(executionItem(observer, 1)).toHaveAttribute("data-execution-state", "halted", cliLive);
    await expect(executionRequest(observer, 1)).toHaveText(haltedOpen(t, 1, 1));

    // S-06: every member reads the same impact of version 2; claims by their read numbers, never by id, each with its state and condition at the linked version.
    const conditionOf = new Map([[p.handle, text.pCondition], [q.handle, text.qCondition]]);
    const expected: CorrectionImpactRead = {
      decision: "reached",
      claims: [p, q].sort((x, y) => x.handle - y.handle).map(claim => ({
        claim: claim.handle, linked_version: 1, text: claim.text!, epistemic_state: conditional, condition: conditionOf.get(claim.handle)!, review: "review_needed",
      })),
      wordings: [], officials: [1], statements: [], dependent_meanings: [],
      reconsideration: { reconsideration: 1, opened_by_this_change: true }, change_anchor: `impact-change-v${t}`,
    };
    for (const page of [owner, consultant]) {
      const read = await reloadConcepts(page);
      expect(read.topic_version).toBe(t);
      const [meaning] = read.concepts[0].meanings;
      expect(meaning.current.version).toBe(2);
      expect(Object.keys(meaning.current.correction_impact!).sort()).toEqual(reachedKeys);
      expect(meaning.current.correction_impact).toEqual(expected);
      expect(meaning.previous[0].correction_impact).toBeUndefined();
      expect(JSON.stringify(meaning.current.correction_impact).split(unique).join("")).not.toMatch(uuid);
      const section = impactOf(page, 1, 2);
      await expect(section).toHaveAttribute("data-correction-decision", "reached");
      await expect(section.locator("#meaning-1-v2-impact-heading")).toHaveText(impactHeading);
      await expect(section.locator("#meaning-1-v2-impact-links-label")).toHaveText(linksLabel);
      await expect(section.locator("ul#meaning-1-v2-impact-links > li")).toHaveCount(3);
      for (const claim of [p, q]) {
        const item = section.locator(`li#meaning-1-v2-impact-claim-${claim.handle}`);
        await expect(item).toHaveAttribute("data-claim-review", "review_needed");
        await expect(item.locator("p")).toHaveText([`Linked claim ${claim.handle} v1`, claim.text!, `Claim state: ${conditional}`, `Condition: ${conditionOf.get(claim.handle)!}`, "Review needed"]);
      }
      await expect(section.locator("ul#meaning-1-v2-impact-links > li").nth(2)).toHaveText("Official record v1");
      await expect(section.locator("#meaning-1-v2-impact-decision")).toHaveText(decisionReached);
      await expect(section.locator("#meaning-1-v2-impact-reconsideration")).toHaveText("Opened reconsideration 1");
      await expect(section.locator("#meaning-1-v2-impact-change")).toHaveText(openRecordedChange);
      await expect(section.locator("#meaning-1-v2-impact-change")).toHaveAttribute("href", `/topics/${topic}/impact#impact-change-v${t}`);
      // Positive lines first, then what must be absent: no none-sentence, dependents or draft list.
      await expect(section.locator("#meaning-1-v2-impact-none")).toHaveCount(0);
      await expect(section.locator("#meaning-1-v2-impact-dependents")).toHaveCount(0);
      await expect(section.locator("#meaning-1-v2-impact-generated-drafts")).toHaveCount(0);
      await expect(meaningItem(page, 1).locator("section#meaning-1-v1-impact")).toHaveCount(0);
      expect((await section.innerHTML()).split(topic).join("").split(unique).join("")).not.toMatch(uuid);
    }
    expect(await impactOf(owner, 1, 2).innerText()).toBe(await impactOf(consultant, 1, 2).innerText());

    // S-09: the S-06 link opens the row with the cause, the meaning block, the two linked claims, the reconsideration and the halted execution.
    const review = await openImpactReview<ImpactReviewRead>(owner, topic, () => impactOf(owner, 1, 2).locator("#meaning-1-v2-impact-change").click());
    await expect(owner).toHaveURL(new RegExp(`/topics/${topic}/impact#impact-change-v${t}$`));
    await expect(impactChange(owner, t)).toBeInViewport();
    expect(review.value.topic_version).toBe(t);
    const change = review.value.changes.find(entry => entry.topic_version === t)!;
    expect(change).toMatchObject({
      kinds: ["concept_corrected"], causes: [rowCause(1, 1, 1, 2)], reason, changed_by: OWNER,
      concept_correction: { concept: 1, meaning: 1, previous_version: 1, version: 2, statements: [], dependent_meanings: [] },
      official: { official_version: 1, reconsideration: { reconsideration: 1, opened_by_this_change: true } },
    });
    expect(Object.keys(change.concept_correction!).sort()).toEqual(rowCorrectionKeys);
    expect(change.claims.map(claim => `${claim.claim_id} ${claim.role}`).sort()).toEqual([`${claims.p} linked_to_corrected_meaning`, `${claims.q} linked_to_corrected_meaning`].sort());
    expect(change.executions.map(execution => [execution.number, execution.judgment_request?.effect ?? null])).toEqual([[1, "halted"], [2, null]]);
    expect(change.executions[0].judgment_request).toMatchObject({ reconsideration: 1, official_version: 1, topic_version: t });
    expect(review.value.changes.filter(entry => entry.concept_correction !== undefined)).toHaveLength(1);
    expect(review.value.reconsiderations).toHaveLength(1);
    onlyIds(review.text, unique, [claims.p, claims.q]);
    const row = impactChange(owner, t);
    await expect(row).toHaveAttribute("data-change-kinds", "concept_corrected");
    await expect(row.locator(`#impact-change-v${t}-causes > li`)).toHaveText([rowCause(1, 1, 1, 2)]);
    await expect(row.locator(`#impact-change-v${t}-reason`)).toHaveText(`Reason: ${reason}`);
    await expect(row.locator(`#impact-change-v${t}-by`)).toHaveText(new RegExp(`^Changed by ${OWNER} · .+$`));
    const block = row.locator(`#impact-change-v${t}-concept-correction`);
    await expect(block.locator("p").first()).toHaveText("Concept correction");
    await expect(block.locator(`#impact-change-v${t}-concept-correction-meaning`)).toHaveText("Concept 1, meaning 1: v1 → v2");
    await expect(block.locator(`#impact-change-v${t}-concept-correction-open`)).toHaveText(openConcept);
    await expect(block.locator(`#impact-change-v${t}-concept-correction-open`)).toHaveAttribute("href", `/topics/${topic}/concepts#meaning-1`);
    await expect(block.locator(`#impact-change-v${t}-concept-correction-statements`)).toHaveCount(0);
    await expect(block.locator(`#impact-change-v${t}-concept-correction-dependents`)).toHaveCount(0);
    expect((await block.innerHTML()).split(topic).join("")).not.toMatch(uuid);
    const affected = row.locator(`ul#impact-change-v${t}-claims > li`);
    await expect(affected).toHaveCount(2);
    for (const body of [text.p, text.q]) {
      await expect(affected.filter({ hasText: `“${body}” — ${conditional}. Linked to the corrected meaning.` })).toHaveAttribute("data-claim-role", "linked_to_corrected_meaning");
    }
    await expect(row.locator(`#impact-change-v${t}-official-1-reconsideration`)).toHaveText("This change opened reconsideration 1.");
    await expect(row.locator(`#impact-change-v${t}-execution-1`)).toHaveAttribute("data-execution-state", "halted");
    await expect(row.locator(`#impact-change-v${t}-execution-1-request`)).toHaveText(impactHalted(1, 1));
    await expect(row.locator(`#impact-change-v${t}-execution-2`)).toContainText("Progress: Completed");
    await expect(row.locator(`#impact-change-v${t}-execution-2-request`)).toHaveCount(0);
    // The unrelated claim U is not listed (after the positive claim lines).
    await expect(row).not.toContainText(text.u);

    // S-02 of P's and Q's contributor: one attention item per claim with its row link, the halted execution (impact area), the claim lines
    // (evidence and claims) and the open reconsideration (decision).
    const ownerList = await openTopicAttention<AttentionList>(owner, topic);
    await noSurfaceCodes(owner);
    const linked = ownerList.items.filter(item => item.reason === attentionReason);
    expect(linked.map(item => item.links[0].anchor).sort()).toEqual([`claim-${claims.p}`, `claim-${claims.q}`].sort());
    for (const item of linked) {
      expect(item.links).toEqual([{ label: "Open your claim", anchor: item.links[0].anchor }, { label: "Review the impact", anchor: `impact-change-v${t}`, screen: "impact" }]);
    }
    await goToArea(owner, "impact");
    await expect(executionItem(owner, 1)).toHaveAttribute("data-execution-state", "halted");
    await expect(executionRequest(owner, 1)).toHaveText(haltedOpen(t, 1, 1));
    await expect(executionItem(owner, 2).locator("#execution-2-progress")).toHaveText("Progress: Completed");
    await expect(executionRequest(owner, 2)).toHaveCount(0);
    await goToArea(owner, "evidence");
    for (const claim of [claims.p, claims.q]) {
      await expect(owner.locator(`#${recordAnchor("claim", claim)}-meaning-corrected`)).toHaveText(claimLine);
      await expect(owner.locator(`ul#${recordAnchor("claim", claim)}-meaning-corrections > li`)).toHaveText(["Concept 1, meaning 1: linked v1 (now v2)"]);
      await expect(owner.locator(`#${recordAnchor("claim", claim)}-meaning-corrected-open`)).toHaveText(openConcept);
      await expect(owner.locator(`#${recordAnchor("claim", claim)}-meaning-corrected-open`)).toHaveAttribute("href", `/topics/${topic}/concepts#meaning-1`);
    }
    await expect(owner.locator(`#${recordAnchor("claim", claims.u)}`)).toBeVisible();
    await expect(owner.locator(`#${recordAnchor("claim", claims.u)}-meaning-corrected`)).toHaveCount(0);
    await goToArea(owner, "decision");
    await expect(reconsiderationPanel(owner).locator("#decision-reconsideration-heading")).toHaveText(openHeading(1, 1));
    await expect(reconsiderationPanel(owner).locator("#decision-reconsideration-causes > li")).toHaveText([opened(t, conceptCause(1, 1, 1, 2))]);
    // A member who contributed neither claim gets no such item.
    expect(attentionReasons(await openTopicAttention<AttentionList>(consultant, topic))).not.toContain(attentionReason);
    await noSurfaceCodes(consultant);

    // Relinking P to the corrected meaning and retracting Q's link end both claim reviews; the recorded change and the S-06 history stay, without `Review needed`.
    await openConcepts(owner, topic);
    const history = await impactOf(owner, 1, 2).innerText();
    const relinkFrom = await reloadConcepts(owner);
    const relinked = await correctLink(owner, 1, { meaning: endKey(1, 1, 2), target: targetCandidate(relinkFrom, "claim", text.p).key, reason: `Linked to the corrected meaning ${unique}` });
    expect(relinked.payload.request).toMatchObject({ link: 1, version: 1, meaning: { concept: 1, meaning: 1, version: 2 } });
    // The retraction names the link set of the read it was drafted from: the page's own live refresh of the relink must have landed first.
    await reloadConcepts(owner);
    await retractLink(owner, 3, `Q no longer depends on this meaning ${unique}`);
    const settled = await reloadConcepts(owner);
    expect(settled.topic_version).toBe(t);
    const ended: CorrectionImpactRead = { ...expected, claims: expected.claims.map(claim => ({ ...claim, review: "not_applicable" })) };
    expect(settled.concepts[0].meanings[0].current.correction_impact).toEqual(ended);
    for (const claim of [p, q]) {
      const item = impactOf(owner, 1, 2).locator(`li#meaning-1-v2-impact-claim-${claim.handle}`);
      await expect(item).toHaveAttribute("data-claim-review", "not_applicable", live);
      await expect(item.locator("p")).toHaveText([`Linked claim ${claim.handle} v1`, claim.text!, `Claim state: ${conditional}`, `Condition: ${conditionOf.get(claim.handle)!}`]);
    }
    await expect(impactOf(owner, 1, 2)).not.toContainText("Review needed");
    expect(await impactOf(owner, 1, 2).innerText()).toBe(history.replace(/\n+Review needed/g, ""));
    const cleared = await openTopicAttention<AttentionList>(owner, topic);
    await noSurfaceCodes(owner);
    expect(attentionReasons(cleared)).not.toContain(attentionReason);
    await goToArea(owner, "evidence");
    for (const claim of [claims.p, claims.q]) {
      await expect(owner.locator(`#${recordAnchor("claim", claim)}`)).toBeVisible();
      await expect(owner.locator(`#${recordAnchor("claim", claim)}-meaning-corrected`)).toHaveCount(0);
    }
    const kept = await openImpactReview<ImpactReviewRead>(owner, topic);
    expect(kept.value.topic_version).toBe(t);
    const keptRow = kept.value.changes.find(entry => entry.topic_version === t)!;
    expect([keptRow.kinds, keptRow.causes, keptRow.concept_correction]).toEqual([change.kinds, change.causes, change.concept_correction]);
    await expect(impactChange(owner, t).locator(`#impact-change-v${t}-concept-correction-meaning`)).toHaveText("Concept 1, meaning 1: v1 → v2");

    // The other topic did not move.
    const otherAfter = await openImpactReview<ImpactReviewRead>(owner, outside);
    expect([otherAfter.value.topic_version, otherAfter.value.changes]).toEqual([otherBefore.value.topic_version, []]);
  } finally {
    await fixture.close();
  }
});

test("a correction whose links reach only a claim outside the premise chain and a client statement records nothing beyond the concept stream, asks the claim's author to review it on S-02 and in S-10's one reached part, and a meaning without links says that no link reached anything", async ({ browser }) => {
  test.setTimeout(600_000);
  const { fixture, claims } = await officializedWithPremise(browser, "concept-correction-outside");
  try {
    const [owner, observer, consultant] = fixture.pages;
    const { topic, directory, unique } = fixture;
    const { text } = claims;
    // One client statement (an unmarked answer changes nothing), then a PRD draft that lists the conditional claim U as an open point.
    await openClientRelay(owner, topic);
    await poseClientQuestion(owner, `Which slot suits the pilot ${unique}?`);
    await recordClientAnswer(owner, 1, { quote: `Noon suits us ${unique}.`, speaker: `Ms. Han ${unique}`, channel: "email", date: utcDay(-1) });
    await openArtifacts<ArtifactsRead>(owner, topic);
    const drafted = artifactsRead<ArtifactsRead>(owner, value => value.drafts.length === 1);
    const generated = await generatePrd(owner);
    expect(generated.response.ok(), await generated.response.text()).toBe(true);
    const [draft] = (await drafted).value.drafts;
    expect(draft.sections.find(section => section.heading === dissentPart)!.lineage.map(entry => entry.source)).toContain("Conditional claim");
    expect(draft.impacts ?? []).toEqual([]);

    // Meaning 1 is linked to U (outside the premise chain) and to client statement 1; meaning 2 has no link.
    await openConcepts(owner, topic);
    await openConcepts(consultant, topic);
    await createConcept(owner, { term: "Lunch slot", text: `The lunch slot is the hour the teams eat ${unique}` });
    await createConcept(owner, { term: "Pilot team", text: `A pilot team is a team in the pilot ${unique}` });
    const linking = await reloadConcepts(owner);
    const u = targetCandidate(linking, "claim", text.u);
    await recordLink(owner, { meaning: endKey(1, 1, 1), target: u.key });
    await recordLink(owner, { meaning: endKey(1, 1, 1), target: targetCandidate(linking, "statement").key });
    await expect(linkItem(consultant, 2)).toBeVisible(live);
    const before = await reloadConcepts(owner);
    const a = before.topic_version;
    const impactBefore = await openImpactReview<ImpactReviewRead>(observer, topic);
    expect(impactBefore.value.topic_version).toBe(a);
    await probe(consultant);
    // A second tab of the owner keeps S-10 open from before the correction: no part needs review yet.
    const s10 = await owner.context().newPage();
    await openArtifacts<ArtifactsRead>(s10, topic);
    await expect(artifactImpacts(s10, 1)).toHaveCount(0);
    const s10Url = s10.url();
    let s10Navigations = 0;
    s10.on("framenavigated", frame => { if (frame === s10.mainFrame()) s10Navigations += 1; });
    const s10Reached = artifactsRead<ArtifactsRead>(s10, value => (value.drafts[0].impacts ?? []).length > 0);

    const lunch = await correctMeaning(owner, 1, { text: `The lunch slot is the hour every pilot team eats ${unique}`, reason: `It is set per team ${unique}` }, corrected);
    const team = await correctMeaning(owner, 2, { text: `A pilot team is a team that runs the pilot ${unique}`, reason: `Membership alone is not enough ${unique}` }, corrected);
    expect([lunch.result, team.result]).toMatchObject([{ concept: 1, meaning: 1, version: 2 }, { concept: 2, meaning: 2, version: 2 }]);
    // Only the two concept events: no topic advance, reconsideration or execution change.
    await expect.poll(() => kindCounts(consultant, topic), cliLive).toEqual({ concept: 2 });

    // S-10, still open in the second tab, shows the reached part live: no navigation, no reload.
    const s10Live = await s10Reached;
    expect(s10Live.value.drafts[0].impacts).toEqual([expect.objectContaining({ draft_version: 1, part: dissentPart, cause: draftCause(1, 1, 1, 2), change_topic_version: null, reconsideration: null })]);
    const liveParts = artifactImpacts(s10, 1);
    await expect(liveParts).toHaveCount(1);
    await expect(liveParts.first()).toHaveAttribute("data-impact-part", "determined");
    await expect(liveParts.first().locator('[data-record-kind="impact_status"]')).toHaveText("Review needed");
    await expect(liveParts.first().locator('[data-record-kind="impact_part"]')).toHaveText(`Affected part: ${dissentPart}`);
    expect([s10.url(), s10Navigations]).toEqual([s10Url, 0]);
    await s10.close();

    // S-06: the claim, the statement and the reached draft part, decision not reached; the meaning without links says no link reached anything.
    const after = await reloadConcepts(owner);
    expect(after.topic_version).toBe(a);
    const [lunchImpact, teamImpact] = after.concepts.map(entry => entry.meanings[0].current.correction_impact!);
    expect(lunchImpact).toMatchObject({
      decision: "not_reached", claims: [{ claim: u.handle, linked_version: 1, text: u.text, epistemic_state: conditional, condition: text.uCondition, review: "review_needed" }], wordings: [], officials: [], statements: [{ statement: 1, version: 1 }], dependent_meanings: [],
    });
    expect([lunchImpact.reconsideration, lunchImpact.change_anchor]).toEqual([undefined, undefined]);
    expect(lunchImpact.generated_drafts).toEqual([expect.objectContaining({ kind: "PRD", draft_version: 1, part: dissentPart, cause: draftCause(1, 1, 1, 2), change_topic_version: null, reconsideration: null })]);
    expect(teamImpact).toEqual(nothingLinked);
    for (const page of [owner, consultant]) {
      if (page === consultant) await reloadConcepts(consultant);
      const section = impactOf(page, 1, 2);
      await expect(section).toHaveAttribute("data-correction-decision", "not_reached");
      const claim = section.locator(`li#meaning-1-v2-impact-claim-${u.handle}`);
      await expect(claim).toHaveAttribute("data-claim-review", "review_needed");
      await expect(claim.locator("p")).toHaveText([`Linked claim ${u.handle} v1`, u.text!, `Claim state: ${conditional}`, `Condition: ${text.uCondition}`, "Review needed"]);
      await expect(section.locator("ul#meaning-1-v2-impact-links > li")).toHaveText([/^Linked claim/, "Client statement 1 v1"]);
      await expect(section.locator("#meaning-1-v2-impact-decision")).toHaveText(decisionNotReached);
      await expect(section.getByText("Generated artifact drafts", { exact: true })).toBeVisible();
      const parts = section.locator("ul#meaning-1-v2-impact-generated-drafts > li");
      await expect(parts).toHaveCount(1);
      const part = section.locator("li#meaning-1-v2-impact-generated-draft-1-open-dissent-and-unresolved-points");
      await expect(part).toHaveAttribute("data-impact-part", "determined");
      for (const line of ["PRD draft v1", `Affected part: ${dissentPart}`, `Cause: ${draftCause(1, 1, 1, 2)}`]) await expect(part).toContainText(line);
      await expect(section.locator("#meaning-1-v2-impact-reconsideration")).toHaveCount(0);
      await expect(section.locator("#meaning-1-v2-impact-change")).toHaveCount(0);
      const none = impactOf(page, 2, 2);
      await expect(none).toHaveAttribute("data-correction-decision", "not_reached");
      await expect(none.locator("#meaning-2-v2-impact-heading")).toHaveText(impactHeading);
      await expect(none.locator("#meaning-2-v2-impact-none")).toHaveText(noLinks);
      await expect(none.locator("#meaning-2-v2-impact-links")).toHaveCount(0);
      await expect(none.locator("#meaning-2-v2-impact-decision")).toHaveCount(0);
      await expect(conceptsPanel(page)).not.toContainText(/no impact/i);
    }

    // S-09: the topic did not move and no row names the correction (the same read lists concept corrections in the first scenario).
    const impactAfter = await openImpactReview<ImpactReviewRead>(observer, topic);
    await impactAt(observer, a);
    expect(impactAfter.value.topic_version).toBe(a);
    expect(impactAfter.value.changes.map(entry => entry.topic_version)).toEqual(impactBefore.value.changes.map(entry => entry.topic_version));
    expect(impactAfter.value.changes.filter(entry => entry.concept_correction !== undefined || entry.kinds.includes("concept_corrected"))).toEqual([]);
    expect(impactAfter.text).not.toContain("concept_correct");
    await expect(impactReview(observer).locator('[data-change-kinds~="concept_corrected"]')).toHaveCount(0);

    // S-02: U's contributor gets the review line and the attention item without an S-09 link; P is not affected.
    const list = await openTopicAttention<AttentionList>(owner, topic);
    await noSurfaceCodes(owner);
    expect(list.items.filter(item => item.reason === attentionReason).map(item => item.links)).toEqual([[{ label: "Open your claim", anchor: `claim-${claims.u}` }]]);
    await goToArea(owner, "evidence");
    await expect(owner.locator(`#${recordAnchor("claim", claims.u)}-meaning-corrected`)).toHaveText(claimLine);
    await expect(owner.locator(`ul#${recordAnchor("claim", claims.u)}-meaning-corrections > li`)).toHaveText(["Concept 1, meaning 1: linked v1 (now v2)"]);
    await expect(owner.locator(`#${recordAnchor("claim", claims.p)}`)).toBeVisible();
    await expect(owner.locator(`#${recordAnchor("claim", claims.p)}-meaning-corrected`)).toHaveCount(0);

    // S-10: review is needed only on the part whose lineage names U; S-06 lists the same impact.
    const artifacts = await openArtifacts<ArtifactsRead>(owner, topic);
    const impacts = artifacts.value.drafts[0].impacts ?? [];
    expect(impacts).toHaveLength(1);
    expect(impacts[0]).toMatchObject({ draft_version: 1, part: dissentPart, cause: draftCause(1, 1, 1, 2), change_topic_version: null, reconsideration: null });
    expect(lunchImpact.generated_drafts).toEqual(impacts);
    expect(artifacts.value.drafts[0].sections).toEqual(draft.sections);
    const items = artifactImpacts(owner, 1);
    await expect(items).toHaveCount(1);
    await expect(items.first()).toHaveAttribute("data-impact-part", "determined");
    await expect(items.first().locator('[data-record-kind="impact_status"]')).toHaveText("Review needed");
    await expect(items.first().locator('[data-record-kind="impact_part"]')).toHaveText(`Affected part: ${dissentPart}`);
    await expect(items.first().locator('[data-record-kind="impact_cause"]')).toHaveText(`Cause: ${draftCause(1, 1, 1, 2)}`);
    await expect(items.first().getByRole("link", { name: openChange, exact: true })).toHaveCount(0);

    // Reviewing U clears its S-02 need and attention item; the correction's recorded links stay, now reviewed since.
    await openConcepts(owner, topic);
    workbench(directory, topic, OWNER, { ReviewClaim: { claim_id: claims.u, version: 1, condition: text.uCondition, state: conditional, evidence: [], result: `Checked the noon slot again ${unique}` } });
    const reviewedClaim = impactOf(owner, 1, 2).locator(`li#meaning-1-v2-impact-claim-${u.handle}`);
    await expect(reviewedClaim).toHaveAttribute("data-claim-review", "reviewed_since", cliLive);
    await expect(reviewedClaim.locator("p").last()).toHaveText("Reviewed since");
    expect((await reloadConcepts(owner)).concepts[0].meanings[0].current.correction_impact).toMatchObject({
      decision: "not_reached", claims: [{ claim: u.handle, linked_version: 1, review: "reviewed_since" }], statements: [{ statement: 1, version: 1 }],
    });
    const cleared = await openTopicAttention<AttentionList>(owner, topic);
    await noSurfaceCodes(owner);
    expect(attentionReasons(cleared)).not.toContain(attentionReason);
    await goToArea(owner, "evidence");
    await expect(owner.locator(`#${recordAnchor("claim", claims.u)}`)).toBeVisible();
    await expect(owner.locator(`#${recordAnchor("claim", claims.u)}-meaning-corrected`)).toHaveCount(0);
  } finally {
    await fixture.close();
  }
});

test("an Only-me link source stays its owner's while every member reads the same correction impact without identifiers, a non-member and a removed member get not found, and a lost reacting correction is confirmed by the byte-identical retry with one reaction", async ({ browser }) => {
  test.setTimeout(600_000);
  const secret = { title: "", body: "" };
  let outside: { topic: string; accountId: (handle: string) => string } | undefined;
  const { fixture, claims } = await officializedWithPremise(browser, "concept-correction-lost", (directory, topic, unique) => {
    secret.title = `Observer private notes ${unique}`;
    secret.body = `Observer private note body ${unique}`;
    workbench(directory, topic, OBSERVER, {
      RegisterMaterial: { filename: "private-notes.md", title: secret.title, body: `# ${secret.body}`, audience: "Only me", original_location: null, source_revision: null, authored_at_micros: null },
    });
    // A topic the observer is not a member of.
    outside = seedTopicAccounts(directory, `concept-correction-outside-${unique}`, {
      owner: OWNER, title: `Concept correction outside ${unique}`, purpose: "Keep a topic the observer is not in", members: [CONSULTANT], related: [{ handle: OWNER, reason: `Owns the outside topic ${unique}` }],
    });
  });
  try {
    const [owner, observer, consultant] = fixture.pages;
    const { topic, unique } = fixture;
    const tag = unique.slice(0, 8);
    const other = outside!.topic;
    await goToArea(observer, "impact");
    await registerExecution(observer, { name: `Vendor contract ${unique}`, description: `Sign the pilot vendor contract ${unique}`, assignee: OBSERVER, reversibility: "irreversible" });
    await goToArea(owner, "impact");
    await expect(executionItem(owner, 1)).toBeVisible(live);

    // A non-member: the owner corrects a meaning in the outside topic and reads it; the observer's same reads are the unknown-topic `not found`.
    const outsideText = `An outside term ${tag}`;
    const outsideConcepts = await captured(owner, other, "read_concepts_reflected", () => openConcepts(owner, other));
    await createConcept(owner, { term: "Outside", text: outsideText });
    await correctMeaning(owner, 1, { text: `${outsideText} corrected`, reason: `Outside reason ${tag}` }, corrected);
    const outsideImpact = await captured(owner, other, "read_impact_review_reflected", () => openImpactReview<ImpactReviewRead>(owner, other));
    for (const request of [outsideConcepts.request, outsideImpact.request]) {
      const own = await replayText(owner, request, bodyFor(request, other));
      expect(own.ok, own.text).toBe(true);
      expect(JSON.parse(own.text).status).toBe("ready");
      const denied = await replayText(observer, request, bodyFor(request, other));
      const unknown = await replayText(observer, request, bodyFor(request, randomUUID()));
      expect(denied.ok).toBe(false);
      expect(denied.text).toContain("not found");
      expect(denied).toEqual(unknown);
      expect(denied.text).not.toContain(outsideText);
    }
    expect((await replayText(owner, outsideConcepts.request, bodyFor(outsideConcepts.request, other))).text).toContain("correction_impact");
    await observer.goto(routes.concepts(other));
    await expect(observer.getByRole("heading", { name: topicUnavailable, exact: true })).toBeVisible(cliLive);
    await noLeaks(observer, [outsideText]);

    // The main topic: the owner's meaning, the observer's link to P citing the observer's Only-me notes, the owner's link to the official record.
    await openConcepts(owner, topic);
    await openConcepts(observer, topic);
    const consultantConcepts = await captured(consultant, topic, "read_concepts_reflected", () => openConcepts(consultant, topic));
    const meaningText = `A decision log is the record of every decision ${tag}`;
    await createConcept(owner, { term: "Decision log", text: meaningText });
    await expect(meaningItem(observer, 1)).toBeVisible(live);
    const observerRead = await reloadConcepts(observer);
    expect(observerRead.material_candidates.map(material => material.title)).toContain(secret.title);
    const p = targetCandidate(observerRead, "claim", claims.text.p);
    await recordLink(observer, { meaning: endKey(1, 1, 1), target: p.key, sources: [conceptMaterialChoice(secret.title)] });
    await expect(linkItem(owner, 1)).toBeVisible(live);
    await recordLink(owner, { meaning: endKey(1, 1, 1), target: targetCandidate(await reloadConcepts(owner), "official").key });
    await expect(linkItem(consultant, 2)).toBeVisible(live);

    // Positive fence: the observer sees the private source on the link; the owner and the consultant see the same link with no trace of it.
    const [ownerFence, observerFence, consultantFence] = [await reloadConcepts(owner), await reloadConcepts(observer), await reloadConcepts(consultant)];
    expect(observerFence.links[0].current.sources.map(source => source.title)).toEqual([secret.title]);
    await expect(linkItem(observer, 1)).toContainText(secret.title);
    for (const read of [ownerFence, consultantFence]) {
      expect(read.links[0].current.sources).toEqual([]);
      expect(containsJsonString(read, secret.title)).toBe(false);
    }
    for (const page of [owner, consultant]) await noLeaks(page, [secret.title, secret.body, "Only me"]);

    // The reacting correction commits but its response is lost.
    const beforeLoss = await reloadConcepts(owner);
    const t = beforeLoss.topic_version + 1;
    await probe(consultant);
    const lost = await loseNextResponse(owner, "correct_meaning");
    const correctedText = `A decision log is the record of every decision and its rejected options ${tag}`;
    const why = `The log also keeps the rejected options ${tag}`;
    const filled = await fillConcept(meaningItem(owner, 1), "Correct meaning", { text: correctedText, reason: why });
    await filled.getByRole("button", { name: "Correct meaning", exact: true }).click();
    const status = formStatus(owner, "correct-meaning-1");
    await expect(status).toHaveText(formUnknown);
    await expect(status).toHaveAttribute("role", "alert");
    const lostResponse = lost();
    expect(JSON.parse(lostResponse.body).request).toEqual({
      command_id: commandId, topic_id: topic, concept: 1, meaning: 1, version: 1, text: correctedText, reason: why, candidate_snapshot: beforeLoss.candidate_snapshot, sources: [],
    });
    const receipt = JSON.parse(lostResponse.text);
    expect(receipt).toMatchObject({ concept: 1, meaning: 1, version: 2 });

    // The frame's correction form keeps the retained request open, with its inputs and the unknown line, through the live update that shows the
    // committed version and its impact, Read again and an area move.
    const kept = async () => {
      await expect(formOpener(meaningItem(owner, 1), "Correct meaning")).toHaveAttribute("aria-expanded", "true");
      await expect(formRegion(owner, "correct-meaning-1")).toBeVisible();
      await expect(status).toHaveText(formUnknown);
      await expect(filled.getByRole("textbox", { name: "Meaning", exact: true })).toHaveValue(correctedText);
      await expect(filled.getByRole("textbox", { name: "Correction reason", exact: true })).toHaveValue(why);
    };
    await expect(meaningItem(owner, 1).locator("#meaning-1-current")).toContainText(correctedText, live);
    await expect(impactOf(owner, 1, 2)).toHaveAttribute("data-correction-decision", "reached", live);
    await kept();
    await reloadConcepts(owner);
    await kept();
    await goToArea(owner, "evidence");
    await goToArea(owner, "concepts");
    await kept();

    // Submitting again resends the byte-identical request and gets the original receipt; the success sentence says the linked decision context
    // changed and the focus lands on the meaning.
    const confirmed = await conceptSubmit<object, unknown>(owner, filled, "Correct meaning", "correct_meaning", reachedResult);
    expect(confirmed.request.postData()).toBe(lostResponse.body);
    expect(confirmed.result).toEqual(receipt);
    await expect(status).toHaveCount(0);
    await expect(formOpener(meaningItem(owner, 1), "Correct meaning")).toHaveCount(1);
    const repeated = await replayText(owner, lostResponse.request, lostResponse.body);
    expect(repeated.ok, repeated.text).toBe(true);
    expect(JSON.parse(repeated.text)).toEqual(receipt);

    // Exactly one reaction: one concept event, one topic advance, one reconsideration and one judgment request.
    await expect.poll(() => kindCounts(consultant, topic), cliLive).toEqual({ concept: 1, topic: 1, agreement: 1, execution: 1 });
    const review = await openImpactReview<ImpactReviewRead>(owner, topic);
    expect(review.value.topic_version).toBe(t);
    const reacted = review.value.changes.filter(entry => entry.kinds.includes("concept_corrected"));
    expect(reacted.map(entry => entry.topic_version)).toEqual([t]);
    expect(review.value.changes.filter(entry => entry.concept_correction !== undefined)).toHaveLength(1);
    expect(review.value.reconsiderations).toHaveLength(1);
    expect(reacted[0].executions.map(execution => [execution.number, execution.judgment_request?.effect ?? null])).toEqual([[1, "halted"]]);
    expect(reacted[0].claims.map(claim => [claim.claim_id, claim.role])).toEqual([[claims.p, "linked_to_corrected_meaning"]]);
    // No identifier but the claim's: the S-09 read, the row's concept block and the new DTO.
    onlyIds(review.text, unique, [claims.p]);
    expect(JSON.stringify(reacted[0].concept_correction)).not.toMatch(uuid);
    const block = impactChange(owner, t).locator(`#impact-change-v${t}-concept-correction`);
    await expect(block.locator(`#impact-change-v${t}-concept-correction-meaning`)).toHaveText("Concept 1, meaning 1: v1 → v2");
    expect((await block.innerHTML()).split(topic).join("")).not.toMatch(uuid);
    await noLeaks(owner, [secret.title, secret.body]);

    // Every member reads the identical correction impact on S-06; only the observer's own link source differs.
    await openConcepts(owner, topic);
    const views = [await reloadConcepts(owner), await reloadConcepts(observer), await reloadConcepts(consultant)];
    const impacts = views.map(view => view.concepts[0].meanings[0].current.correction_impact);
    expect(impacts[0]).toEqual({
      decision: "reached", claims: [{ claim: p.handle, linked_version: 1, text: p.text, epistemic_state: conditional, condition: claims.text.pCondition, review: "review_needed" }], wordings: [], officials: [1], statements: [], dependent_meanings: [],
      reconsideration: { reconsideration: 1, opened_by_this_change: true }, change_anchor: `impact-change-v${t}`,
    });
    for (const view of views) {
      expect(view.topic_version).toBe(t);
      expect(view.concepts[0].meanings[0].current.version).toBe(2);
      expect(JSON.stringify(view.concepts).split(unique).join("")).not.toMatch(uuid);
    }
    expect(impacts[1]).toEqual(impacts[0]);
    expect(impacts[2]).toEqual(impacts[0]);
    const shown: string[] = [];
    for (const page of fixture.pages) {
      const section = impactOf(page, 1, 2);
      await expect(section).toHaveAttribute("data-correction-decision", "reached");
      await expect(section.locator("#meaning-1-v2-impact-change")).toHaveAttribute("href", `/topics/${topic}/impact#impact-change-v${t}`);
      expect((await section.innerHTML()).split(topic).join("").split(unique).join("")).not.toMatch(uuid);
      shown.push(await section.innerText());
    }
    expect(new Set(shown).size).toBe(1);
    await expect(linkItem(observer, 1)).toContainText(secret.title);
    for (const page of [owner, consultant]) await noLeaks(page, [secret.title, secret.body]);
    expect(containsJsonString(views[2], secret.title)).toBe(false);

    // The consultant reads the same S-09 row, then is removed: the screen drops at once and every captured read and the correction command are the unknown-topic `not found`.
    const consultantImpact = await captured(consultant, topic, "read_impact_review_reflected", () => openImpactReview<ImpactReviewRead>(consultant, topic));
    expect(consultantImpact.value.value.changes.find(entry => entry.topic_version === t)!.concept_correction).toEqual(reacted[0].concept_correction);
    await openConcepts(consultant, topic);
    const allowed = await replayText(consultant, consultantConcepts.request, bodyFor(consultantConcepts.request, topic));
    expect(allowed.ok, allowed.text).toBe(true);
    expect(allowed.text).toContain("correction_impact");
    run(["admin", "topic-member", "remove", "--topic", topic, "--actor-id", outside!.accountId(OWNER), "--member-handle", CONSULTANT]);
    await expect(consultant.getByRole("heading", { name: topicUnavailable, exact: true })).toBeVisible(cliLive);
    await expect(conceptsPanel(consultant).locator("ol#concept-list")).toHaveCount(0);
    await noLeaks(consultant, [correctedText, why, meaningText]);
    for (const request of [consultantConcepts.request, consultantImpact.request]) {
      const denied = await replayText(consultant, request, bodyFor(request, topic));
      const unknown = await replayText(consultant, request, bodyFor(request, randomUUID()));
      expect(denied.ok).toBe(false);
      expect(denied.text).toContain("not found");
      expect(denied).toEqual(unknown);
      expect(denied.text).not.toContain(correctedText);
    }
    const command = await replayText(consultant, lostResponse.request, reissue(lostResponse.body));
    const unknownCommand = await replayText(consultant, lostResponse.request, reissue(lostResponse.body, { topic_id: randomUUID() }));
    expect(command.ok).toBe(false);
    expect(command.text).toContain("not found");
    expect(command).toEqual(unknownCommand);
    // Nothing more was recorded: the removal alone moved the topic version.
    const final = await reloadConcepts(owner);
    expect(final.topic_version).toBe(t + 1);
    expect(final.concepts[0].meanings[0].current.version).toBe(2);
  } finally {
    await fixture.close();
  }
});
