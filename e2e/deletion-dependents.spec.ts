import { mkdtempSync, rmSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { randomUUID } from "node:crypto";
import { expect as baseExpect, test } from "@playwright/test";
import type { Locator, Page } from "@playwright/test";
import {
  admitScopeAdmin, aiStaleNotice, attentionText, commit, form, openEvidence, openSession, openTopic, pendingDeletionHeading, privatePanel, recordAnchor, registerMaterial,
  requestName, scopeAdmin, seedTopicAccounts, settledTopicText, shareHistoricalBlocked, shareItem, sharingPreview, signIn, workbench,
} from "./support";

const owner = process.env.TRACER_OWNER_PASSWORD;
const observer = process.env.TRACER_OBSERVER_PASSWORD;
const consultant = process.env.TRACER_CONSULTANT_PASSWORD;
const scopeAdminPassword = process.env.TRACER_SCOPE_ADMIN_PASSWORD;
if (!process.env.IDEAPOT_CLI || !owner || !observer || !consultant || !scopeAdminPassword) throw new Error("Set IDEAPOT_CLI and the TRACER owner, observer, consultant and scope administrator passwords");
const expect = baseExpect.configure({ timeout: 15_000 });

const reason = { en: "Made from an original whose deletion was requested", ko: "삭제가 요청된 원문으로 만든 결과입니다" } as const;
const note = { en: "The text of this output is withheld. It cannot be read, used as context, selected or shared. This does not mean it has been deleted.", ko: "이 결과의 본문은 열람할 수 없습니다. 맥락으로 쓰거나 고르거나 공유할 수 없습니다. 삭제되었다는 뜻은 아닙니다." } as const;
/** The other stale sentences: a deletion-dependent output carries its own reason alone. */
const evidenceReasons = ["Evidence changed — regenerate before use", "Source withdrawn", "Original location unavailable", "Depends on a stale answer"];
/**
 * What a reader who may not ask about the deletion (neither the registrant nor a persisted administrator) is shown instead: the reason and
 * note of an output whose source is gone, with no sentence that names a deletion.
 */
const neutral = { reason: "Source withdrawn", note: "This historical output cannot be used as context, selected, or shared." } as const;
const neutralOthers = evidenceReasons.filter(other => other !== neutral.reason);
/** The Korean form of the neutral reason and of the first sentence of its note. */
const neutralKo = { reason: "출처가 철회됨", note: "이 이전 결과는 맥락으로 쓰거나 고르거나 공유할 수 없습니다." } as const;

const summary = (page: Page, index: number) => privatePanel(page).getByRole("listitem").filter({ has: page.getByRole("heading", { name: `AI summary ${index}`, exact: true }) });
const answer = (page: Page, question: string) => privatePanel(page).getByRole("article").filter({ has: page.getByText(question, { exact: true }) });
const summaryForm = (page: Page) => form(page, "Generate summary");

async function ask(page: Page, question: string) {
  await page.getByRole("textbox", { name: "Question", exact: true }).fill(question);
  const response = page.waitForResponse(candidate => candidate.url().includes("ask_topic_ai") && candidate.request().method() === "POST");
  await page.getByRole("button", { name: "Ask privately", exact: true }).click();
  expect((await response).ok()).toBe(true);
  await expect(answer(page, question)).toBeVisible();
}

/** Generates a summary of Q&A `qa` with the material `title` attached (`null`: none attached) and waits for it as summary `index`. */
async function compose(page: Page, index: number, qa: number, title: string | null) {
  const composing = await summaryForm(page);
  await composing.getByRole("checkbox", { name: `Include Q&A ${qa}`, exact: true }).check();
  if (title) await composing.getByRole("checkbox", { name: `Attach material: ${title}`, exact: true }).check();
  const response = page.waitForResponse(candidate => candidate.url().includes("generate_sharing_summary") && candidate.request().method() === "POST");
  await composing.getByRole("button", { name: "Generate summary", exact: true }).click();
  expect((await response).ok()).toBe(true);
  await expect(summary(page, index)).toBeVisible();
}

async function share(page: Page, opener: string, ...recipients: string[]) {
  await shareItem(privatePanel(page), opener).click();
  const preview = sharingPreview(privatePanel(page));
  for (const recipient of recipients) await preview.getByRole("checkbox", { name: recipient, exact: true }).check();
  await preview.getByRole("button", { name: "Share", exact: true }).click();
  await expect(preview).toHaveCount(0);
}

/** The text a locator holds, closed disclosures included (`textContent`, not what is drawn). */
const everyText = async (target: Locator) => (await target.allTextContents()).join("\n");
/** The same text without the share control's transient `Shared.` status, which only the page that shared it shows until it is reloaded. */
const withoutShareStatus = (text: string) => text.replace(/Shared\.$/, "");
/** The non-empty paragraphs of an AI output: the text a withheld output must no longer show. */
const paragraphs = async (target: Locator) => (await target.locator("p.pre-wrap").allTextContents()).map(text => text.trim()).filter(Boolean);

async function requestDeletion(page: Page, topic: string, material: string, title: string) {
  await openEvidence(page, topic);
  const record = page.locator(`#${recordAnchor("material", material)}`);
  const request = await form(record, requestName, { title });
  await commit(page, request, requestName);
  await expect(record.getByRole("heading", { name: pendingDeletionHeading, exact: true })).toBeVisible();
}

test("outputs made from a material whose deletion was requested lose their text for the owner and the recipient, and stay so after a reload", async ({ browser }) => {
  test.setTimeout(300_000);
  const directory = mkdtempSync(join(tmpdir(), "ideapot-deletion-dependents-"));
  const contexts = await Promise.all([browser.newContext(), browser.newContext()]);
  try {
    const unique = randomUUID();
    const seeded = seedTopicAccounts(directory, `deletion-dependents-${unique}`, {
      owner: "tracer_owner", title: `Deletion dependents ${unique}`, purpose: `Withhold what a deleted source made ${unique}`, members: ["tracer_observer"], related: [],
    });
    const titleM = `Deleted source ${unique}`;
    const titleU = `Unrelated source ${unique}`;
    const [m, u] = [titleM, titleU].map(title => registerMaterial(directory, seeded.topic, "tracer_owner", { filename: "source.md", title, body: `# ${title}`, audience: "Topic members" }).target_id);
    const [ownerPage, memberPage] = await Promise.all(contexts.map(context => context.newPage()));
    await signIn(ownerPage, "tracer_owner", owner!, { waitHydrated: false });
    await signIn(memberPage, "tracer_observer", observer!, { waitHydrated: false });

    // Q&A 1 and summary 1 (the unrelated source U) carry no dependency on the source M to be deleted. Q&A 2 is asked after a claim cites M v1 and M
    // is revised to v2: its recorded provenance names M's revision event, so a deletion request withholds the turn itself. Summary 2 is made from
    // Q&A 2 with M attached. Both summaries are shared.
    await openEvidence(ownerPage, seeded.topic);
    await openSession(ownerPage);
    const unrelatedQuestion = "What does the unrelated source say?";
    const dependentQuestion = "What does the deleted source say?";
    await ask(ownerPage, unrelatedQuestion);
    // A summary's context carries every claim record too, so the unrelated one is also made before the claim exists.
    await compose(ownerPage, 1, 1, titleU);
    workbench(directory, seeded.topic, "tracer_owner", { RecordClaim: { body: "A short uncertain claim supported by the deleted source", form: "Claim", state: "Uncertainty", evidence: [{ material_id: m, version: 1 }], condition: null, scope: null, review_result: null } });
    workbench(directory, seeded.topic, "tracer_owner", { ReviseMaterial: { material_id: m, version: 1, filename: "source.md", body: `# ${titleM} v2`, reason: `Revised ${unique}` } });
    await openEvidence(ownerPage, seeded.topic);
    await openSession(ownerPage);
    await ask(ownerPage, dependentQuestion);
    await compose(ownerPage, 2, 2, titleM);
    await share(ownerPage, "Share summary 1", "tracer_observer");
    await share(ownerPage, "Share summary 2", "tracer_observer");
    // The asker's own question stays readable on a withheld turn; only what the model wrote is gone.
    const writtenM = [...(await paragraphs(summary(ownerPage, 2))), ...(await paragraphs(answer(ownerPage, dependentQuestion))).filter(text => text !== dependentQuestion)];
    expect(writtenM.length).toBeGreaterThan(0);
    // An output is told apart by the marker paragraph(s) its model call wrote (it hashes the call's data), read from the output's own card.
    const markersOf = async (target: Locator) => (await paragraphs(target)).filter(text => text.startsWith("Synthetic answer marker"));
    const dependentAnswerMarkers = await markersOf(answer(ownerPage, dependentQuestion));
    const dependentSummaryMarkers = await markersOf(summary(ownerPage, 2));
    const keptAnswerMarkers = await markersOf(answer(ownerPage, unrelatedQuestion));
    const keptSummaryMarkers = await markersOf(summary(ownerPage, 1));
    for (const markers of [dependentAnswerMarkers, dependentSummaryMarkers, keptAnswerMarkers, keptSummaryMarkers]) expect(markers.length).toBeGreaterThan(0);
    const [dependentAnswerMarker, dependentSummaryMarker, keptAnswerMarker, keptSummaryMarker] = [dependentAnswerMarkers, dependentSummaryMarkers, keptAnswerMarkers, keptSummaryMarkers].map(markers => markers.join("\n"));
    expect(new Set([dependentAnswerMarker, dependentSummaryMarker, keptAnswerMarker]).size).toBe(3);
    expect(new Set([dependentAnswerMarker, dependentSummaryMarker, keptSummaryMarker]).size).toBe(3);
    const keptMarker = keptSummaryMarkers[0];
    const keptSummary = withoutShareStatus(await everyText(summary(ownerPage, 1)));
    const keptAnswer = withoutShareStatus(await everyText(answer(ownerPage, unrelatedQuestion)));

    await openEvidence(memberPage, seeded.topic);
    const received = memberPage.getByRole("region", { name: "Shared with you", exact: true });
    const shares = received.locator("article.shared-content");
    await expect(shares).toHaveCount(2);
    const keptShare = shares.filter({ hasText: keptMarker });
    await expect(keptShare).toHaveCount(1);
    const keptShareBefore = await everyText(keptShare);
    await expect(aiStaleNotice(received)).toHaveCount(0);

    // The registrant requests the deletion of the first source.
    await requestDeletion(ownerPage, seeded.topic, m, titleM);

    const check = async (owners: Page, recipient: Page) => {
      await openEvidence(owners, seeded.topic);
      await openSession(owners);
      const composing = await summaryForm(owners);
      // The Q&A whose recorded provenance names the source: the turn itself is withheld (its own card, not the summary's); the question stays.
      const withheldAnswer = answer(owners, dependentQuestion);
      await expect(withheldAnswer).toBeVisible();
      await expect(withheldAnswer).toContainText(reason.en);
      await expect(withheldAnswer).toContainText(note.en);
      for (const other of evidenceReasons) await expect(withheldAnswer).not.toContainText(other);
      const heldAnswer = await everyText(withheldAnswer);
      for (const marker of [...dependentAnswerMarkers, ...dependentSummaryMarkers]) expect(heldAnswer).not.toContain(marker);
      for (const text of writtenM) expect(heldAnswer).not.toContain(text);
      await expect(shareItem(privatePanel(owners), "Share Q&A 2")).toHaveAttribute("aria-disabled", "true");
      await expect(shareItem(privatePanel(owners), "Share Q&A 2")).toHaveAccessibleDescription(shareHistoricalBlocked);
      // A withheld turn's box stays in the form, disabled and unchecked (`assistant_forms.rs`: `disabled: stale`).
      await expect(composing.getByRole("checkbox", { name: "Include Q&A 2", exact: true })).toBeDisabled();
      await expect(composing.getByRole("checkbox", { name: "Include Q&A 2", exact: true })).not.toBeChecked();
      // The summary made from the requested source: no text, one reason, no way to use it again.
      const withheld = summary(owners, 2);
      await expect(withheld).toContainText(reason.en);
      await expect(withheld).toContainText(note.en);
      for (const other of evidenceReasons) await expect(withheld).not.toContainText(other);
      const held = await everyText(withheld);
      for (const marker of [...dependentSummaryMarkers, ...dependentAnswerMarkers]) expect(held).not.toContain(marker);
      for (const text of writtenM) expect(held).not.toContain(text);
      await expect(shareItem(privatePanel(owners), "Share summary 2")).toHaveAttribute("aria-disabled", "true");
      await expect(shareItem(privatePanel(owners), "Share summary 2")).toHaveAccessibleDescription(shareHistoricalBlocked);
      // The material is no longer offered to attach, and the unrelated Q&A and summary are untouched and usable.
      await expect(composing.getByRole("checkbox", { name: `Attach material: ${titleM}`, exact: true })).toHaveCount(0);
      await expect(composing.getByRole("checkbox", { name: `Attach material: ${titleU}`, exact: true })).toBeVisible();
      const kept = summary(owners, 1);
      await expect(kept).not.toContainText(reason.en);
      expect(withoutShareStatus(await everyText(kept))).toBe(keptSummary);
      await expect(answer(owners, unrelatedQuestion)).not.toContainText(reason.en);
      expect(withoutShareStatus(await everyText(answer(owners, unrelatedQuestion)))).toBe(keptAnswer);
      await expect(composing.getByRole("checkbox", { name: "Include Q&A 1", exact: true })).toBeEnabled();
      await expect(shareItem(privatePanel(owners), "Share summary 1")).not.toHaveAttribute("aria-disabled");
      await expect(shareItem(privatePanel(owners), "Share Q&A 1")).not.toHaveAttribute("aria-disabled");

      // The recipient may not ask about the deletion: no text and the reason of a withdrawn source for the withheld one, never the deletion request; the kept one as it was.
      await openEvidence(recipient, seeded.topic);
      const inbox = recipient.getByRole("region", { name: "Shared with you", exact: true });
      await expect(inbox.locator("article.shared-content")).toHaveCount(2);
      await expect(aiStaleNotice(inbox)).toHaveCount(1);
      const gone = inbox.locator("article.shared-content").filter({ has: aiStaleNotice(recipient) });
      await expect(gone).toContainText(neutral.reason);
      await expect(gone).toContainText(neutral.note);
      await expect(gone).not.toContainText(reason.en);
      await expect(gone).not.toContainText(note.en);
      for (const other of neutralOthers) await expect(gone).not.toContainText(other);
      const text = await everyText(gone);
      expect(text).not.toMatch(/deletion/i);
      for (const written of writtenM) expect(text).not.toContain(written);
      expect(text).not.toContain("What does the deleted source say?");
      expect(text).not.toContain(titleM);
      const stay = inbox.locator("article.shared-content").filter({ hasText: keptMarker });
      await expect(stay).toHaveCount(1);
      expect(await everyText(stay)).toBe(keptShareBefore);
    };
    await check(ownerPage, memberPage);
    // Nothing of it is a state of the page: a reload reads the same.
    const panelBefore = await privatePanel(ownerPage).innerText();
    await ownerPage.reload();
    await check(ownerPage, memberPage);
    expect(await privatePanel(ownerPage).innerText()).toBe(panelBefore);
  } finally {
    await Promise.all(contexts.map(context => context.close()));
    rmSync(directory, { recursive: true, force: true });
  }
});

test("the withheld reason and its note are drawn in Korean too", async ({ browser }) => {
  test.setTimeout(240_000);
  const directory = mkdtempSync(join(tmpdir(), "ideapot-deletion-dependents-ko-"));
  const context = await browser.newContext();
  try {
    const unique = randomUUID();
    const seeded = seedTopicAccounts(directory, `deletion-dependents-ko-${unique}`, {
      owner: "tracer_owner", title: `Deletion dependents ko ${unique}`, purpose: `Withhold what a deleted source made ${unique}`, members: ["tracer_observer"], related: [],
    });
    const title = `Deleted source ${unique}`;
    const material = registerMaterial(directory, seeded.topic, "tracer_owner", { filename: "source.md", title, body: `# ${title}`, audience: "Topic members" }).target_id;
    const page = await context.newPage();
    await signIn(page, "tracer_owner", owner!, { waitHydrated: false });
    await openEvidence(page, seeded.topic);
    await openSession(page);
    await ask(page, "What does the source say?");
    await compose(page, 1, 1, title);
    await requestDeletion(page, seeded.topic, material, title);
    await context.addCookies([{ name: "ip_locale", value: "ko", url: new URL(page.url()).origin }]);
    await openEvidence(page, seeded.topic);
    await expect(page.locator("html")).toHaveAttribute("lang", "ko");
    const stale = aiStaleNotice(page.locator("main"));
    // The private panel is closed after the reload, so the notice is in the page but not drawn.
    await expect(stale.first()).toContainText(reason.ko);
    await expect(stale.first()).toContainText(note.ko);
  } finally {
    await context.close();
    rmSync(directory, { recursive: true, force: true });
  }
});

test("a persisted administrator and the registrant read the deletion reason of a received share; another member reads only the neutral one", async ({ browser }) => {
  test.setTimeout(300_000);
  const directory = mkdtempSync(join(tmpdir(), "ideapot-deletion-dependents-told-"));
  const contexts = await Promise.all([browser.newContext(), browser.newContext(), browser.newContext()]);
  try {
    const unique = randomUUID();
    const seeded = seedTopicAccounts(directory, `deletion-dependents-told-${unique}`, {
      owner: "tracer_owner", title: `Deletion dependents told ${unique}`, purpose: `Tell only those who may ask ${unique}`, members: ["tracer_observer"], related: [],
    });
    const title = `Told source ${unique}`;
    const material = registerMaterial(directory, seeded.topic, "tracer_owner", { filename: "source.md", title, body: `# ${title}`, audience: "Topic members" }).target_id;
    admitScopeAdmin(seeded.topic, seeded.accountId("tracer_owner"));
    const [ownerPage, memberPage, adminPage] = await Promise.all(contexts.map(context => context.newPage()));
    await signIn(ownerPage, "tracer_owner", owner!, { waitHydrated: false });
    await signIn(memberPage, "tracer_observer", observer!, { waitHydrated: false });
    await signIn(adminPage, scopeAdmin, scopeAdminPassword!, { waitHydrated: false });

    await openEvidence(ownerPage, seeded.topic);
    await openSession(ownerPage);
    await ask(ownerPage, "What does the told source say?");
    await compose(ownerPage, 1, 1, title);
    await share(ownerPage, "Share summary 1", "tracer_observer", scopeAdmin);
    const written = await paragraphs(summary(ownerPage, 1));
    expect(written.length).toBeGreaterThan(0);

    await requestDeletion(ownerPage, seeded.topic, material, title);

    const received = async (page: Page) => {
      await openEvidence(page, seeded.topic);
      const inbox = page.getByRole("region", { name: "Shared with you", exact: true });
      await expect(inbox.locator("article.shared-content")).toHaveCount(1);
      await expect(aiStaleNotice(inbox)).toHaveCount(1);
      return inbox.locator("article.shared-content");
    };
    // The administrator may ask about the deletion of a material they can see: the same reason the registrant reads.
    const told = await received(adminPage);
    await expect(told).toContainText(reason.en);
    await expect(told).toContainText(note.en);
    // A member who may not ask reads no sentence about a deletion, and the same text is absent.
    const neutralShare = await received(memberPage);
    await expect(neutralShare).toContainText(neutral.reason);
    await expect(neutralShare).not.toContainText(reason.en);
    await expect(neutralShare).not.toContainText(note.en);
    expect(await everyText(neutralShare)).not.toMatch(/deletion/i);
    for (const page of [adminPage, memberPage]) for (const text of written) expect(await everyText(page.locator("article.shared-content"))).not.toContain(text);
    // The same member in Korean: the neutral reason and note, and neither the deletion reason, its note nor a word for a deletion.
    await contexts[1].addCookies([{ name: "ip_locale", value: "ko", url: new URL(memberPage.url()).origin }]);
    await openEvidence(memberPage, seeded.topic);
    await expect(memberPage.locator("html")).toHaveAttribute("lang", "ko");
    const neutralShareKo = memberPage.locator("article.shared-content");
    await expect(neutralShareKo).toHaveCount(1);
    await expect(neutralShareKo).toContainText(neutralKo.reason);
    await expect(neutralShareKo).toContainText(neutralKo.note);
    await expect(neutralShareKo).not.toContainText(reason.ko);
    await expect(neutralShareKo).not.toContainText(note.ko);
    expect(await everyText(neutralShareKo)).not.toContain("삭제");
    // The registrant's own panel keeps telling the reason.
    await openEvidence(ownerPage, seeded.topic);
    await openSession(ownerPage);
    await expect(summary(ownerPage, 1)).toContainText(reason.en);
  } finally {
    await Promise.all(contexts.map(context => context.close()));
    rmSync(directory, { recursive: true, force: true });
  }
});

test("an administrator's request leaves no trace of a member's Only-me copy for the requester or a third member", async ({ browser }) => {
  test.setTimeout(300_000);
  const directory = mkdtempSync(join(tmpdir(), "ideapot-deletion-dependents-private-"));
  const contexts = await Promise.all([browser.newContext(), browser.newContext(), browser.newContext(), browser.newContext()]);
  try {
    const unique = randomUUID();
    const seeded = seedTopicAccounts(directory, `deletion-dependents-private-${unique}`, {
      owner: "tracer_owner", title: `Deletion dependents private ${unique}`, purpose: `Keep a private copy private ${unique}`, members: ["tracer_observer", "tracer_consultant"], related: [],
    });
    const title = `Administered source ${unique}`;
    const material = registerMaterial(directory, seeded.topic, "tracer_owner", { filename: "source.md", title, body: `# ${title}`, audience: "Topic members" }).target_id;
    // A second material no one asks to delete keeps the evidence screen from turning into its empty state when the first one leaves it.
    registerMaterial(directory, seeded.topic, "tracer_owner", { filename: "kept.md", title: `Kept source ${unique}`, body: "# Kept", audience: "Topic members" });
    admitScopeAdmin(seeded.topic, seeded.accountId("tracer_owner"));
    const [holder, admin, registrant, third] = await Promise.all(contexts.map(context => context.newPage()));
    await signIn(holder, "tracer_observer", observer!, { waitHydrated: false });
    await signIn(admin, scopeAdmin, scopeAdminPassword!, { waitHydrated: false });
    await signIn(registrant, "tracer_owner", owner!, { waitHydrated: false });
    await signIn(third, "tracer_consultant", consultant!, { waitHydrated: false });

    // One member keeps an Only-me answer and summary made from the material; nobody else can read them.
    await openEvidence(holder, seeded.topic);
    await openSession(holder);
    await ask(holder, "What does the administered source say?");
    await compose(holder, 1, 1, title);
    const written = await paragraphs(summary(holder, 1));
    expect(written.length).toBeGreaterThan(0);

    const lines = (text: string) => text.split("\n").map(line => line.trim()).filter(Boolean);
    const watched = [admin, registrant, third];
    const before: { evidence: string[]; attention: string }[] = [];
    for (const page of watched) {
      await openEvidence(page, seeded.topic);
      const evidence = lines(await settledTopicText(page));
      await openTopic(page, seeded.topic);
      before.push({ evidence, attention: await attentionText(page) });
    }
    // The third member keeps the evidence screen open while the request is made, so a live change would reach it.
    await openEvidence(third, seeded.topic);
    await expect(third.locator(`#${recordAnchor("material", material)}`).getByRole("heading", { name: title, exact: true })).toBeVisible();

    await requestDeletion(admin, seeded.topic, material, title);
    // The request itself arrives live for the third member: the record is gone, which is all that changes for them.
    await expect(third.locator(`#${recordAnchor("material", material)}`)).toHaveCount(0);

    // The member who holds the copy reads that it is withheld, but not that a deletion was requested: they may not ask about it.
    await openEvidence(holder, seeded.topic);
    await openSession(holder);
    await expect(summary(holder, 1)).toContainText(neutral.reason);
    await expect(summary(holder, 1)).toContainText(neutral.note);
    await expect(summary(holder, 1)).not.toContainText(reason.en);
    await expect(summary(holder, 1)).not.toContainText(note.en);
    for (const other of neutralOthers) await expect(summary(holder, 1)).not.toContainText(other);
    await expect(answer(holder, "What does the administered source say?")).toBeVisible();
    for (const text of written) expect(await everyText(summary(holder, 1))).not.toContain(text);

    const traces = [reason.en, note.en, "AI summary 1", "Private AI response", "What does the administered source say?", ...written];
    for (const [index, page] of watched.entries()) {
      await openEvidence(page, seeded.topic);
      const evidence = await settledTopicText(page);
      // No line of the evidence screen is new but the requester's own pending row, which no other member sees.
      const known = new Set(before[index].evidence);
      const added = lines(evidence).filter(line => !known.has(line));
      if (page === third) expect(added).toEqual([]);
      else expect(added.filter(line => line !== pendingDeletionHeading && !/deletion|Deletion|earlier versions cannot be opened|Removal confirmed, steps remain|Still open|Check again|The operator has not yet stated/.test(line))).toEqual([]);
      for (const trace of traces) expect(evidence).not.toContain(trace);
      await openTopic(page, seeded.topic);
      expect(await attentionText(page)).toBe(before[index].attention);
      expect(await attentionText(page)).not.toContain(reason.en);
    }
  } finally {
    await Promise.all(contexts.map(context => context.close()));
    rmSync(directory, { recursive: true, force: true });
  }
});
