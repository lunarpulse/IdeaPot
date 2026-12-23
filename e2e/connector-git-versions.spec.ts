import { createHash, randomUUID } from "node:crypto";
import { readFileSync } from "node:fs";
import { join } from "node:path";
import { expect, test } from "@playwright/test";
import type { Locator, Page } from "@playwright/test";
import {
  accessLossLines, accessRestoredLines, adoptButton, adoptNewer, adoptUnknown, adoptedLine, cliLive, closeComparisonButton, compareButton, compareVersions, containsJsonString, decisionPanel, diffSentences,
  evidenceCandidate, events, fakeGitBranch, fakeGitCommit, fakeGitFault, fakeGitHits, fakeGitRemoveCommit, fakeGitTag, gitPreview, gitRecordSource, gitRegister,
  gitRegistered, goToArea, kinds, live, loseNextResponse, materialAction, movedHint, newerVersion, newerVersionText, noLeaks, notified, onlineFailure, onlineResult, openGitMembers,
  privateCitationRevised, probe, readAgainButton, readyResponse, recordAnchor, refreshButton, refreshOnline, refreshSentences, registerMaterial, reloadWorkbench, replay, responseText, retryAdopting, retryRefreshing,
  reviewedUnavailableLine, sameTextNote, settledTopicText, shownTopicVersion, storedCopyLine, versionDiff, versionDiffDrewMarkup, versionDiffNotice, versionDiffRows, versionDiffTable, workbench,
  workbenchRoot, refusalCode,
} from "./support";
import type { AdoptAnswer, AdoptRequest, GitMembers, RefreshAnswer, VersionDiffAnswer, VersionDiffRow } from "./support";

// The versioned input budget the server enforces (`config/input-budget.json`, mounted at `/config` beside `/e2e` in compose).
const budget = JSON.parse(readFileSync(join(__dirname, "..", "config", "input-budget.json"), "utf8"));
if (budget.version !== 5) throw new Error("config/input-budget.json must be version 5");
const diffBudget = budget.version_diff as { max_lines: number; max_changed_lines: number; context_lines: number };
for (const [name, value] of Object.entries(diffBudget)) {
  if (!Number.isSafeInteger(value) || value <= 0) throw new Error(`config/input-budget.json version_diff.${name} must be a positive integer`);
}

// The allowed Git connection (`config/connectors-e2e.json`) as the **Git source** option names it, and the repository the topic is granted `/docs/` of.
// Each test commits its own branch (`e2e-{unique}`) and paths through the fake host's control API, so reruns and the two backend profiles never share
// a document, and only added tokens are ever written.
const source = "Fake Git host";
const handbook = "team/handbook";
const utc = "-?\\d{4,}-\\d{2}-\\d{2} \\d{2}:\\d{2}:\\d{2} UTC";
/** The fixed reason a source that answers 5xx is described with, independent of what the page echoes. */
const unreachableReason = "The source could not be reached or reported an error";
const adoptRequestKeys = ["command_id", "expected_version", "material_id", "sha256", "topic_id"];
const refreshAnswerKeys = ["cursor", "newer", "outcome", "reason", "version"];
const diffAnswerKeys = ["comparison", "latest", "reviewed"];

/** The probe's notification kinds without the connection's own `resync` frames: what the stream carried about the records. */
const recordKinds = async (page: Page) => (await kinds(page)).filter(kind => kind !== "resync");
/** An independent oracle for the stored copy's digest: SHA-256 of the normalized text's UTF-8 bytes. */
const sha256 = (text: string) => createHash("sha256").update(Buffer.from(text, "utf8")).digest("hex");
const normalize = (body: string) => body.replace(/^\uFEFF/, "").replace(/\r\n?/g, "\n");
const short = (sha: string) => sha.slice(0, 12);

const branchOf = (unique: string) => `e2e-${unique}`;
const pathIn = (unique: string, name: string) => `docs/e2e-${unique}/${name}`;
/** A document with CRLF line endings, as a host may serve it. */
const crlf = (...lines: string[]) => `${lines.join("\r\n")}\r\n`;

/** Commits `files` (path to raw content) to the test's own branch; the first commit starts the branch from `main`. */
async function commitFiles(unique: string, files: Record<string, string>, { first = false, deletes = [] }: { first?: boolean; deletes?: string[] } = {}): Promise<string> {
  return fakeGitCommit(handbook, {
    branch: branchOf(unique), ...(first ? { from: "main" } : {}), deletes,
    files: Object.fromEntries(Object.entries(files).map(([path, content]) => [path, { content }])),
  });
}

/** Commits `files` as a commit with no parent on a branch of its own, which a force push can then make the tracked branch's head. */
async function orphanCommit(unique: string, name: string, files: Record<string, string>): Promise<string> {
  return fakeGitCommit(handbook, {
    branch: `orphan-${name}-${unique}`, files: Object.fromEntries(Object.entries(files).map(([path, content]) => [path, { content }])),
  });
}

type Registered = { id: string; record: Locator; title: string };

/** Previews and registers `path` of the test's own branch (or `kind`/`reference` when given) as the owner's Git document and returns its record. */
async function registerDocument(git: GitMembers, path: string, title: string, target: { kind?: "Branch" | "Tag"; reference?: string } = {}): Promise<Registered> {
  const { owner } = git;
  const { kind = "Branch", reference = branchOf(git.fixture.unique) } = target;
  const previewed = await gitPreview(owner, { source, repository: handbook, path, kind, reference, title });
  expect(previewed.response.ok(), previewed.text).toBe(true);
  const registered = await gitRegister(owner, "Register Git document");
  expect(registered.response.ok(), registered.text).toBe(true);
  const receipt = JSON.parse(registered.text) as { material_id: string };
  await gitRegistered(owner, receipt);
  return { id: receipt.material_id, record: owner.locator(`#${recordAnchor("material", receipt.material_id)}`), title };
}

/** The topic version the decision panel shows (a registrant-only material never moves it), returning to the evidence area. */
async function topicVersionOf(page: Page): Promise<number> {
  await goToArea(page, "decision");
  const version = await shownTopicVersion(decisionPanel(page));
  await goToArea(page, "evidence");
  return version;
}

const claimOn = (material: string, body: string) => ({
  RecordClaim: { body, form: "Claim", state: "Uncertainty", evidence: [{ material_id: material, version: 1 }], condition: null, scope: null, review_result: null },
});

/** Opens the material, then the newer version's disclosure: the text the registrant must have on the screen before adopting it. */
async function readNewerText(record: Locator, title: string): Promise<string> {
  await materialAction(record, "Open material", { title }).click();
  return (await (await newerVersionText(record)).textContent()) ?? "";
}

test("a refresh follows the commits that changed the document, not the branch, and the registrant compares the reviewed and the latest text from the stored copies and adopts the latest, though the adoption's response was lost", async ({ browser }) => {
  test.setTimeout(420_000);
  const git = await openGitMembers(browser, "gitv-newer");
  try {
    const { owner, observer, topic, handles } = git;
    const { unique, directory } = git.fixture;
    const path = pathIn(unique, "plan.md");
    const other = pathIn(unique, "other.md");
    const title = `Versioned plan ${unique}`;
    const marker = (name: string) => `${name} marker ${unique}`;
    const raw1 = crlf(`# Git notes ${unique}`, "", marker("Reviewed"), "shared line");
    const raw2 = crlf(`# Git notes ${unique}`, "", marker("Changed"), "shared line", `<b>raw</b> line ${unique}`);
    const raw3 = crlf(`# Git notes ${unique}`, "", marker("Changed"), "shared line", `<b>raw</b> line ${unique}`, `third line ${unique}`);
    const [text1, text2, text3] = [raw1, raw2, raw3].map(normalize);
    const lines = (text: string) => text.split("\n");
    const sha1 = await commitFiles(unique, { [path]: raw1 }, { first: true });
    const { id, record } = await registerDocument(git, path, title);

    // The registrant's claim cites the document; the topic's version is the baseline nothing below may move.
    const claim = workbench(directory, topic, handles.owner, claimOn(id, `Claim on the plan ${unique}`)).target_id;
    await reloadWorkbench(owner);
    const ownClaim = owner.locator(`#${recordAnchor("claim", claim)}`);
    await expect(ownClaim).toBeVisible();
    const baseline = await topicVersionOf(owner);
    await probe(owner);
    await probe(observer);
    await expect(newerVersion(record)).toHaveCount(0);

    // A commit that changed only another file does not make anything newer: the host is asked (the document's own contents reads are counted exactly
    // by path; the fake host counts history and compare reads per repository only, shared with every other run, so those are checked as lower bounds), and the registrant's stream carries nothing.
    await commitFiles(unique, { [other]: "Another document\n" });
    const before = await fakeGitHits(handbook);
    const readsBefore = await fakeGitHits(handbook, path);
    const same = await refreshOnline(record);
    expect(same.response.ok(), same.text).toBe(true);
    expect(JSON.parse(same.text)).toMatchObject({ outcome: "up_to_date", newer: false, version: 1, reason: null, cursor: null });
    await expect(onlineResult(owner, "refresh")).toHaveText(refreshSentences.upToDate);
    expect(await fakeGitHits(handbook, path)).toBe(readsBefore + 1);
    const after = await fakeGitHits(handbook);
    expect(after.history).toBeGreaterThan(before.history);
    expect(after.compare).toBeGreaterThan(before.compare);
    await expect(newerVersion(record)).toHaveCount(0);
    expect(await recordKinds(owner)).toEqual([]);

    // A commit that changed the document makes its latest version newer: the reviewed and the latest commit are told apart, and the topic did not move.
    const sha2 = await commitFiles(unique, { [path]: raw2 });
    const found = await refreshOnline(record);
    expect(found.response.ok(), found.text).toBe(true);
    const answer = JSON.parse(found.text) as RefreshAnswer;
    expect(Object.keys(answer).sort()).toEqual(refreshAnswerKeys);
    expect(answer).toMatchObject({ outcome: "newer_version", newer: true, version: 1, reason: null });
    expect(await fakeGitHits(handbook, path)).toBe(readsBefore + 2);
    const newer = newerVersion(record);
    await expect(newer).toBeVisible(live);
    await expect(newer.getByText(new RegExp(`^Reviewed version: commit ${short(sha1)} · committed ${utc}$`))).toBeVisible();
    await expect(newer.getByText(new RegExp(`^Latest at the source: commit ${short(sha2)} · committed ${utc} · found ${utc}$`))).toBeVisible();
    await expect(newer.getByText("Only commits that changed this document count as newer.", { exact: true })).toBeVisible();
    await expect.poll(() => recordKinds(owner), cliLive).toEqual(["material"]);
    expect(await topicVersionOf(owner)).toBe(baseline);
    await expect(ownClaim.getByText(/review needed/)).toHaveCount(0);

    // Comparing reads the two stored texts only: the host is not asked again, and the rows are the lines as written, in the order of the texts.
    const readsAtFound = await fakeGitHits(handbook, path);
    const compared = await compareVersions(record);
    expect(compared.response.ok(), compared.text).toBe(true);
    expect(compared.payload.request).toEqual({ topic_id: topic, material_id: id });
    const diff = JSON.parse(compared.text) as VersionDiffAnswer;
    expect(Object.keys(diff).sort()).toEqual(diffAnswerKeys);
    expect(diff.reviewed).toMatchObject({ version: 1, sha256: sha256(text1), lines: lines(text1).length, commit: { sha: sha1 } });
    expect(diff.latest).toMatchObject({ version: null, sha256: sha256(text2), lines: lines(text2).length, commit: { sha: sha2 } });
    expect(diff.comparison).toMatchObject({ kind: "lines", added: 1, removed: 0, changed: 1 });
    expect(await fakeGitHits(handbook, path)).toBe(readsAtFound);
    const panel = versionDiff(record);
    await expect(panel).toBeVisible(live);
    await expect(panel.getByRole("heading", { name: "Comparison with the newer version", exact: true })).toBeFocused();
    await expect(panel.getByText("1 added · 0 removed · 1 changed", { exact: true })).toBeVisible();
    await expect(versionDiffTable(record).getByRole("columnheader")).toHaveText(["Change", `Reviewed version · v1 · ${short(sha1)}`, `Latest at the source · ${short(sha2)}`]);
    const line = (number: number, text: string) => ({ number, text });
    const rows: VersionDiffRow[] = [
      { state: "unchanged", left: line(1, `# Git notes ${unique}`), right: line(1, `# Git notes ${unique}`) },
      { state: "unchanged", left: line(2, ""), right: line(2, "") },
      { state: "changed", left: line(3, marker("Reviewed")), right: line(3, marker("Changed")) },
      { state: "unchanged", left: line(4, "shared line"), right: line(4, "shared line") },
      { state: "added", left: null, right: line(5, `<b>raw</b> line ${unique}`) },
      { state: "unchanged", left: line(5, ""), right: line(6, "") },
    ];
    expect(await versionDiffRows(record)).toEqual(rows);
    // The line that looks like markup is text: no element came of it, and the lines are isolated from each other.
    expect(await versionDiffDrewMarkup(record)).toBe(false);
    await expect(panel.getByText(`<b>raw</b> line ${unique}`, { exact: true })).toBeVisible();

    // A third version of the document supersedes the second: the open panel drops its rows for a sentence, and comparing again shows the new ones.
    const sha3 = await commitFiles(unique, { [path]: raw3 });
    const moved = await refreshOnline(record);
    expect(moved.response.ok(), moved.text).toBe(true);
    expect(JSON.parse(moved.text)).toMatchObject({ outcome: "newer_version", newer: true, version: 1 });
    await expect(versionDiffNotice(record, diffSentences.stale)).toBeVisible(live);
    await expect(versionDiffTable(record)).toHaveCount(0);
    const again = await compareVersions(record);
    expect(again.response.ok(), again.text).toBe(true);
    expect((JSON.parse(again.text) as VersionDiffAnswer).latest).toMatchObject({ sha256: sha256(text3), commit: { sha: sha3 } });
    await expect(versionDiffNotice(record, diffSentences.stale)).toHaveCount(0);
    await expect(panel.getByText("2 added · 0 removed · 1 changed", { exact: true })).toBeVisible();
    expect(await versionDiffRows(record)).toEqual([
      ...rows.slice(0, 4),
      { state: "added", left: null, right: line(5, `<b>raw</b> line ${unique}`) },
      { state: "added", left: null, right: line(6, `third line ${unique}`) },
      { state: "unchanged", left: line(5, ""), right: line(7, "") },
    ]);

    // The adoption's response is lost: the outcome is unknown, and a live update and a Reload keep what the click sent. The text it names was on the
    // screen (the comparison does not stand for reading it), and the comparison never touched the request.
    expect(await readNewerText(record, title)).toBe(text3);
    const lostAdoption = await loseNextResponse(owner, "adopt_online_material_version");
    await adoptButton(record).click();
    await expect(onlineFailure(owner, "adopt")).toHaveText(adoptUnknown);
    const lost = lostAdoption();
    const lostRequest = JSON.parse(lost.body).request as AdoptRequest;
    expect(Object.keys(lostRequest).sort()).toEqual(adoptRequestKeys);
    expect(lostRequest).toMatchObject({ topic_id: topic, material_id: id, expected_version: 1, sha256: sha256(text3) });
    expect(JSON.parse(lost.text)).toMatchObject({ version: 2 });
    await expect(record.getByText(new RegExp(`^${handles.owner} · Version 2 · `))).toBeVisible(cliLive);
    await expect(newerVersion(record)).toHaveCount(0);
    await reloadWorkbench(owner);
    await expect(onlineFailure(owner, "adopt")).toHaveText(adoptUnknown);
    const [{ response: confirmed, text: confirmedText }] = await Promise.all([
      responseText(owner, candidate => candidate.request().method() === "POST" && candidate.url().includes("adopt_online_material_version")),
      retryAdopting(owner).click(),
    ]);
    expect(confirmed.ok(), confirmedText).toBe(true);
    expect(confirmed.request().postData()).toBe(lost.body);
    expect(JSON.parse(confirmedText)).toEqual(JSON.parse(lost.text) as AdoptAnswer);
    await expect(onlineResult(owner, "adopt")).toHaveText(adoptedLine(2));
    await record.getByText("Version history", { exact: true }).click();
    await expect(record.getByRole("button", { name: "Open version 3", exact: true })).toHaveCount(0);

    // The reviewed commit is now the commit adopted, the registrant's own citing claim needs review, the topic did not move, and the host was not
    // asked for anything the adoption needed.
    await expect(gitRecordSource(record).getByText(`Reviewed commit: ${sha3}`, { exact: true })).toBeVisible(live);
    await expect(ownClaim.getByText(privateCitationRevised(1, 2), { exact: true })).toBeVisible(live);
    expect(await topicVersionOf(owner)).toBe(baseline);
    await expect(compareButton(record)).toHaveCount(0);
    await expect(versionDiffNotice(record, diffSentences.noNewer)).toBeVisible();
    await expect(versionDiffTable(record)).toHaveCount(0);

    // A document too long to compare line by line is told so, with the budget's own number and no rows.
    const long = crlf(`# Git notes ${unique}`, ...Array.from({ length: diffBudget.max_lines }, (_, index) => `long line ${index}`));
    await commitFiles(unique, { [path]: long });
    const longFound = await refreshOnline(record);
    expect(JSON.parse(longFound.text)).toMatchObject({ outcome: "newer_version", newer: true, version: 2 });
    const tooLong = await compareVersions(record);
    expect(tooLong.response.ok(), tooLong.text).toBe(true);
    expect((JSON.parse(tooLong.text) as VersionDiffAnswer).comparison).toEqual({ kind: "too_long", max_lines: diffBudget.max_lines });
    await expect(versionDiffNotice(record, `These versions are too long to compare line by line (${diffBudget.max_lines} lines each at most). Use Show the newer version to read it in full.`)).toBeVisible(live);
    await expect(versionDiffTable(record)).toHaveCount(0);

    // Positive fence: a later Topic members material reaches the observer's stream and screen; nothing of the document, its commits or the comparison did.
    const fenceTitle = `Versions fence ${unique}`;
    registerMaterial(directory, topic, handles.owner, { filename: "fence.md", title: fenceTitle, body: `# ${fenceTitle}`, audience: "Topic members" });
    await expect.poll(() => notified(observer, topic, "material"), cliLive).toBe(1);
    await expect(observer.getByRole("heading", { name: fenceTitle, exact: true })).toBeVisible(live);
    expect(await notified(observer, topic, "material")).toBe(1);
    const secrets = [title, path, handbook, marker("Reviewed"), marker("Changed"), `third line ${unique}`, `<b>raw</b>`, sha1, sha2, sha3, short(sha2), sha256(text1), sha256(text2), sha256(text3)];
    for (const secret of secrets) expect(containsJsonString(await events(observer), secret), secret).toBe(false);
    const [{ text: reflected }] = await Promise.all([
      readyResponse<unknown>(observer, candidate => candidate.url().includes("read_topic_workbench_reflected") && candidate.ok() && candidate.request().postDataJSON()?.topic_id === topic, value => containsJsonString(value, fenceTitle)),
      readAgainButton(observer).click(),
    ]);
    // The read the observer applied carries the public fence and none of the private markers.
    expect(reflected).toContain(fenceTitle);
    for (const secret of secrets) expect(reflected, secret).not.toContain(secret);
    const observed = await settledTopicText(observer, workbenchRoot(observer));
    await noLeaks(observer, secrets);
    expect(observed).toContain(fenceTitle);
    for (const secret of secrets) expect(observed, secret).not.toContain(secret);
  } finally { await git.fixture.close(); }
});

test("a force push that keeps the text, one that changes it and a removed reviewed commit only say the reviewed version is unavailable and keep the stored copy, a document registered at a tag is not tracked, and the comparison closes back to its button", async ({ browser }) => {
  test.setTimeout(420_000);
  const git = await openGitMembers(browser, "gitv-force");
  try {
    const { owner } = git;
    const { unique } = git.fixture;
    const branch = branchOf(unique);
    const path = pathIn(unique, "plan.md");
    const title = `Force plan ${unique}`;
    const raw1 = crlf(`# Git notes ${unique}`, "", `Original marker ${unique}`);
    const raw4 = crlf(`# Git notes ${unique}`, "", `Rewritten marker ${unique}`);
    const sha1 = await commitFiles(unique, { [path]: raw1 }, { first: true });
    const { record } = await registerDocument(git, path, title);
    const block = gitRecordSource(record);
    await expect(reviewedUnavailableLine(record)).toHaveCount(0);
    const storedBefore = await storedCopyLine(block).innerText();
    await probe(owner);

    // The branch is force-pushed to a commit with no history that has the same text: the reviewed commit is no longer on it, and that is all that changes.
    const orphan = await orphanCommit(unique, "same", { [path]: raw1 });
    await fakeGitBranch(handbook, branch, orphan);
    const gone = await refreshOnline(record);
    expect(gone.response.ok(), gone.text).toBe(true);
    expect(JSON.parse(gone.text)).toMatchObject({ outcome: "reviewed_unavailable", newer: false, version: 1, reason: null });
    expect(typeof (JSON.parse(gone.text) as RefreshAnswer).cursor).toBe("string");
    await expect(onlineResult(owner, "refresh")).toHaveText(refreshSentences.reviewedUnavailable);
    await expect(reviewedUnavailableLine(record)).toBeVisible(live);
    await expect(sameTextNote(record)).toBeVisible();
    await expect(newerVersion(record)).toHaveCount(0);
    await expect(adoptButton(record)).toHaveCount(0);
    await expect(compareButton(record)).toHaveCount(0);
    await expect(block.getByText(`Reviewed commit: ${sha1}`, { exact: true })).toBeVisible();
    expect(await storedCopyLine(block).innerText()).toBe(storedBefore);
    await expect.poll(() => recordKinds(owner), cliLive).toEqual(["material"]);

    // Asking again records nothing; the branch back over the reviewed commit records the return.
    const still = await refreshOnline(record);
    expect(JSON.parse(still.text)).toMatchObject({ outcome: "still_reviewed_unavailable", newer: false, cursor: null });
    await expect(onlineResult(owner, "refresh")).toHaveText(refreshSentences.stillReviewedUnavailable);
    expect(await recordKinds(owner)).toEqual(["material"]);
    await fakeGitBranch(handbook, branch, sha1);
    const back = await refreshOnline(record);
    expect(JSON.parse(back.text)).toMatchObject({ outcome: "reviewed_available", newer: false });
    await expect(onlineResult(owner, "refresh")).toHaveText(refreshSentences.reviewedAvailable);
    await expect(reviewedUnavailableLine(record)).toHaveCount(0, live);
    await expect.poll(() => recordKinds(owner), cliLive).toEqual(["material", "material"]);

    // A document registered at a tag names a fixed commit and is not tracked: no Refresh, and a refresh sent anyway is refused without asking the host.
    const tag = `v-${unique}`;
    await fakeGitTag(handbook, tag, orphan);
    const pinned = await registerDocument(git, path, `Pinned plan ${unique}`, { kind: "Tag", reference: tag });
    await expect(refreshButton(pinned.record)).toHaveCount(0);
    await expect(gitRecordSource(pinned.record).getByText("Not tracked: registered at a tag.", { exact: true })).toBeVisible();
    await expect(gitRecordSource(pinned.record).getByText("This document is pinned to a fixed revision and is not tracked.", { exact: true })).toBeVisible();
    const readsBefore = await fakeGitHits(handbook, path);
    const refused = await replay(owner, back.request, { request: { ...back.payload.request, command_id: randomUUID(), material_id: pinned.id } });
    expect(refused.ok).toBe(false);
    expect(refusalCode(refused.text)).toEqual("GitFixedRef");
    expect(await fakeGitHits(handbook, path)).toBe(readsBefore);

    // The branch is force-pushed again, now to different text, and the reviewed commit is removed at the host: the reviewed version is unavailable
    // (not an access loss) and the newer text is offered beside it, with its comparison.
    const orphanChanged = await orphanCommit(unique, "changed", { [path]: raw4 });
    await fakeGitBranch(handbook, branch, orphanChanged);
    await fakeGitRemoveCommit(handbook, sha1);
    const compareReads = (await fakeGitHits(handbook)).compare;
    const both = await refreshOnline(record);
    expect(both.response.ok(), both.text).toBe(true);
    expect(JSON.parse(both.text)).toMatchObject({ outcome: "reviewed_unavailable", newer: true, version: 1 });
    expect((await fakeGitHits(handbook)).compare).toBeGreaterThan(compareReads);
    await expect(reviewedUnavailableLine(record)).toBeVisible(live);
    await expect(sameTextNote(record)).toHaveCount(0);
    await expect(accessLossLines(record)).toHaveCount(0);
    await expect(newerVersion(record).getByText(new RegExp(`^Latest at the source: commit ${short(orphanChanged)} · `))).toBeVisible();
    await expect(compareButton(record)).toBeVisible();
    await expect(block.getByText(`Reviewed commit: ${sha1}`, { exact: true })).toBeVisible();

    // The comparison names the reviewed commit that is gone; closing it brings the focus back to its button.
    const compared = await compareVersions(record);
    expect(compared.response.ok(), compared.text).toBe(true);
    expect((JSON.parse(compared.text) as VersionDiffAnswer).reviewed.commit?.sha).toBe(sha1);
    await expect(versionDiff(record).getByText("0 added · 0 removed · 1 changed", { exact: true })).toBeVisible(live);
    expect(await versionDiffRows(record)).toEqual([
      { state: "unchanged", left: { number: 1, text: `# Git notes ${unique}` }, right: { number: 1, text: `# Git notes ${unique}` } },
      { state: "unchanged", left: { number: 2, text: "" }, right: { number: 2, text: "" } },
      { state: "changed", left: { number: 3, text: `Original marker ${unique}` }, right: { number: 3, text: `Rewritten marker ${unique}` } },
      { state: "unchanged", left: { number: 4, text: "" }, right: { number: 4, text: "" } },
    ]);
    await closeComparisonButton(record).click();
    await expect(versionDiff(record)).toHaveCount(0);
    await expect(compareButton(record)).toBeFocused();

    // Adopting the newer text moves the reviewed commit to it and closes the unavailable line; the stored copy is now the text adopted.
    await readNewerText(record, title);
    const adopted = await adoptNewer(record);
    expect(adopted.response.ok(), adopted.text).toBe(true);
    await expect(onlineResult(owner, "adopt")).toHaveText(adoptedLine(2));
    await expect(block.getByText(`Reviewed commit: ${orphanChanged}`, { exact: true })).toBeVisible(live);
    await expect(reviewedUnavailableLine(record)).toHaveCount(0);
  } finally { await git.fixture.close(); }
});

test("a document that is deleted, moved or renamed is an access loss that never names the new path and says where to register it again, a failing host changes nothing, and the document's return is a restoration", async ({ browser }) => {
  test.setTimeout(420_000);
  const git = await openGitMembers(browser, "gitv-moved");
  try {
    const { owner, topic } = git;
    const { unique, directory } = git.fixture;
    const path = pathIn(unique, "plan.md");
    const movedName = `secret-name-${unique}`;
    const movedPath = pathIn(unique, `moved/${movedName}.md`);
    const title = `Moved plan ${unique}`;
    const raw = crlf(`# Git notes ${unique}`, "", `Plan marker ${unique}`);
    await commitFiles(unique, { [path]: raw }, { first: true });
    const { id, record } = await registerDocument(git, path, title);
    workbench(directory, topic, git.handles.owner, claimOn(id, `Claim on the moved plan ${unique}`));
    await reloadWorkbench(owner);
    await expect(await evidenceCandidate(owner, title, 1)).toBeVisible();
    await probe(owner);

    // The document is moved to another path: the registrant's refresh cannot find it, records the one loss though its response is lost, and is told
    // what to do. Neither the response nor the page ever carries the new name.
    await commitFiles(unique, { [movedPath]: raw }, { deletes: [path] });
    const readsBefore = await fakeGitHits(handbook, path);
    const lostRefresh = await loseNextResponse(owner, "refresh_online_material");
    await refreshButton(record).click();
    await expect(onlineFailure(owner, "refresh")).toHaveText(refreshSentences.unknown);
    const lost = lostRefresh();
    expect(JSON.parse(lost.text)).toMatchObject({ outcome: "access_lost", newer: false, version: 1, reason: null });
    expect(lost.text).not.toContain(movedName);
    await expect(accessLossLines(record)).toHaveCount(1, cliLive);
    await expect(movedHint(record)).toBeVisible();
    await expect.poll(() => recordKinds(owner), cliLive).toEqual(["material"]);
    const [{ response: retried, text: retriedText }] = await Promise.all([
      responseText(owner, candidate => candidate.request().method() === "POST" && candidate.url().includes("refresh_online_material")),
      retryRefreshing(owner).click(),
    ]);
    expect(retried.ok(), retriedText).toBe(true);
    expect(retried.request().postData()).toBe(lost.body);
    expect(retriedText).toBe(lost.text);
    await expect(onlineResult(owner, "refresh")).toHaveText(refreshSentences.lost);
    await expect(accessLossLines(record)).toHaveCount(1);
    expect(await fakeGitHits(handbook, path)).toBe(readsBefore + 1);
    await expect(await evidenceCandidate(owner, title, 1)).toHaveCount(0);
    await noLeaks(owner, [movedName]);
    expect(await recordKinds(owner)).toEqual(["material"]);

    // A host that fails changes nothing and is asked once; the loss stays one.
    await fakeGitFault(handbook, path, 503);
    try {
      const busy = await refreshOnline(record);
      expect(busy.response.ok(), busy.text).toBe(true);
      const noVerdict = JSON.parse(busy.text) as RefreshAnswer;
      expect(noVerdict).toMatchObject({ outcome: "unchanged", newer: false, version: 1, cursor: null });
      expect(noVerdict.reason).toBe(unreachableReason);
      expect(busy.text).not.toContain(movedName);
      await expect(onlineFailure(owner, "refresh")).toHaveText(refreshSentences.couldNot(unreachableReason));
      await expect(accessLossLines(record)).toHaveCount(1);
    } finally { await fakeGitFault(handbook, path, null); }

    // The document is back at its path: the loss closes with a restoration, and the material is evidence again.
    await commitFiles(unique, { [path]: raw });
    const restored = await refreshOnline(record);
    expect(restored.response.ok(), restored.text).toBe(true);
    expect(JSON.parse(restored.text)).toMatchObject({ outcome: "access_restored", newer: false, version: 1, reason: null });
    await expect(onlineResult(owner, "refresh")).toHaveText(refreshSentences.restored);
    await expect(accessLossLines(record)).toHaveCount(0, cliLive);
    await expect(accessRestoredLines(record)).toHaveCount(1);
    await expect(await evidenceCandidate(owner, title, 1)).toBeVisible();
    await expect(movedHint(record)).toHaveCount(0);
    await expect.poll(async () => (await recordKinds(owner)).length, cliLive).toBe(2);
    await expect(newerVersion(record)).toHaveCount(0);
  } finally { await git.fixture.close(); }
});
