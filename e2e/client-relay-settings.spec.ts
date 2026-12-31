import { expect, test } from "@playwright/test";
import type { Locator, Page, Route } from "@playwright/test";
import { getPolicy } from "./sharing-policy";
import type { Policy } from "./sharing-policy";
import {
  agreeOnWording, areaRoot, ask, atBothWidths, clientAnswerFormName, clientNoResponseForm, clientQuestion, clientRelay, clientRelayForm, clientReview,
  clientReviewForm, clientStatement, cliLive, confirmEarlierFirst, conflict, contextHeader, corrections, correctForm, correctClientStatement, countPosts, deliveryChoice,
  evidenceChoice, plantedSurfaces, recordAnchor, scanPolicy,
  disclosureText, dissentRow, earlierWordings, earlierWordingsOf, expectExperienceFloor, expectFieldProblems, expectFormStatus, fillClientCorrection, fillClientNoResponse,
  fillClientOpinion, fillClientRelay, fillLaterStatement, form, formOpener, formRegion, formRejected, formStatus, formUnconfirmedEdited, formUnknown, goToArea,
  interpretations, isOpen, laterForm, live, loseNextResponse, mainSettled, markDocument, NAMED_COMPONENT_SCREENS, namedComponent, noLeaks, notificationForm, notificationsRegion,
  notRecorder, notSubmitted, officializeFrom, onDemandUnit, onlyAdminsCanEdit, onlyIds, openClientRelay, openHome, openOfficialView, openPrivatePanel,
  openResultPreview,
  openSession, openTopic, opinionForm, permissionRow, poseClientQuestion, poseForm, privatePanel, privatePanelToggle, readAgainButton, recordClientAnswer, recordClientOpinion,
  readySettings, recordClientRelay, recordLaterStatement, recordResultRelay, register, relayAreaCounts, relayAreaReview, relayAreaSummary, relayCounts, relayHistory,
  relayHistoryOf, relaySources, relaySourcesLine, relaySubmit, relaySummary, relaySummaryCounts, relaySummaryReview, reloadClientRelay, primaryActionOf, reportDefaultViewBudget,
  resultPreview, resultRelay, resultRelayFormName, resultReview, reviewRelayed, routes, run, sameFocusOrder, saveSettings, seedTopicAccounts, settingsForm, shareItem,
  setupDecisionTopic, sharingDefaultForm, sharingPanel, stageRelayed, summaryLeadsClientRelay, surfacesOf, teamInterpretation, topicRevoked, utcDay, waitingLine, waitingLines,
  workbench, workspaceNav, answerKind,
} from "./support";
import type { ClientOpinionResult, ClientRelayResult, NamedComponentScreen, Settings } from "./support";

// The client relay area (S-11) and the settings (S-12) inside the topic frame (crates/web/src/{client_relay_area,client_relay_forms,settings_area,
// settings_forms}.rs; sentences from crates/web/src/i18n/en.rs and the server's own).
const OWNER = "tracer_owner";
const OBSERVER = "tracer_observer";
const CONSULTANT = "tracer_consultant";
const cli = process.env.IDEAPOT_CLI;
for (const name of ["IDEAPOT_CLI", "TRACER_OWNER_PASSWORD", "TRACER_OBSERVER_PASSWORD", "TRACER_CONSULTANT_PASSWORD"]) {
  if (!process.env[name]) throw new Error("Set IDEAPOT_CLI and all three TRACER account passwords");
}

type ClientRelayView = { topic_version: number; questions: { question: number; answers: { statement: number }[] }[]; opinions?: { statement: number; superseded_by?: number }[] } & Record<string, unknown>;
const boundaryLine = "A client statement is what the client said, in their own words. It is not the team's interpretation and not the client's acceptance. Recording questions and answers does not change the topic, its agreement or its official content.";
const titleOf = (label: string, unique: string) => `Officialization ${label} ${unique}`;
const said = (unique: string, words: string) => ({ quote: `${words} ${unique}`, speaker: `Ms. Han, client PM ${unique}`, channel: "meeting" as const, date: utcDay(-1) });
/** One word with no space or hyphen to break at: `stem`, `repeat` times `Unbroken`, then the run's unique tail without its hyphens. */
const unbroken = (stem: string, unique: string, repeat: number) => `${stem}${"Unbroken".repeat(repeat)}${unique.replace(/-/g, "")}`;

/**
 * The open form `base` meets the floor together with its opener, both shown, and the `controls` this state draws (a conditional field, a field
 * with its problem), at the default width and at 390x844, with nothing overflowing the page or the screen sideways.
 */
async function formFloor(page: Page, scope: Locator, name: string, base: string, controls: Locator[] = []) {
  await atBothWidths(page, clientRelay(page), () => expectExperienceFloor(onDemandUnit(page, base), { present: [formOpener(scope, name), formRegion(page, base), ...controls] }));
}

/** An opener of a record that waits for another request: its reason beside it, it opens nothing and its form is not shown. */
async function waits(page: Page, scope: Locator, name: string, base: string, reason: string) {
  const opener = formOpener(scope, name);
  await expect(opener).toHaveAttribute("aria-disabled", "true");
  await expect(opener).toHaveAccessibleDescription(reason);
  await opener.click({ force: true });
  await expect(opener).toHaveAttribute("aria-expanded", "false");
  await expect(formRegion(page, base)).toBeHidden();
}

test("the client relay is reached from the navigation with its place marked, leads with what waits for the client and keeps the client's words apart from team interpretations, with relay history and earlier wordings on demand under the Official view", async ({ browser }, testInfo) => {
  test.setTimeout(600_000);
  const label = "relay-settings-reach";
  const fixture = await setupDecisionTopic(browser, label, () => {});
  try {
    const [owner, observer, consultant] = fixture.pages;
    const { topic, unique, directory } = fixture;
    const today = utcDay(0);
    const flow = await agreeOnWording(fixture, "Agree");
    expect(await officializeFrom(observer, 1)).toBe(flow.topicVersion);

    // The owner keeps two questions, relays the first, records the answer to the second (then corrects it), an opinion and a later statement,
    // and relays the official result; the observer interprets the answer on S-02.
    await openClientRelay<ClientRelayView>(owner, topic);
    await poseClientQuestion(owner, `Which teams use the pilot first ${unique}?`);
    await poseClientQuestion(owner, `When does the client need the report ${unique}?`);
    await recordClientRelay(owner, 1, { channel: "email", date: today });
    await recordClientAnswer(owner, 2, said(unique, "Every Monday morning"));
    await correctClientStatement(owner, 1, { ...said(unique, "Every Monday and Thursday morning"), reason: `The day was misheard ${unique}` });
    await recordClientOpinion(owner, said(unique, "We would rather wait"));
    await recordLaterStatement(owner, 2, said(unique, "We can start now"));
    const claim = workbench(directory, topic, OBSERVER, {
      RecordClaim: { body: `The client reports twice a week ${unique}`, form: "Claim", state: "Uncertainty", evidence: [], condition: null, scope: null, review_result: null, interprets: [{ statement: 1, version: 2 }] },
    }).target_id;
    await form(resultReview(owner), resultRelayFormName);
    await recordResultRelay(owner, { channel: "email", date: today });
    // Three statements are recorded, but the later statement supersedes the opinion: the counts sentence, the same on the overview and the
    // summary, counts the two current statements; the sources line keeps all three in the client's words.
    const counts = relayCounts(2, 1, 0, 2);

    // The consultant's fresh overview names the client relay as its area status line, with the review line and its way in.
    await openTopic(consultant, topic);
    await expect(relaySummaryCounts(consultant)).toHaveText(counts, live);
    await expect(relaySummaryReview(consultant)).toHaveText(reviewRelayed(1, today, 1));
    await expect(relaySummary(consultant).getByRole("link", { name: "Open Client relay", exact: true })).toHaveAttribute("href", routes.clientRelay(topic));
    const sameDocument = await markDocument(consultant);
    const nav = workspaceNav(consultant);
    const link = nav.getByRole("link", { name: "Client relay", exact: true });
    await expect(link).not.toHaveAttribute("aria-current", "page");
    await expect(contextHeader(consultant).getByRole("button", { name: "Official view", exact: true })).toBeVisible();

    // The navigation's Client relay moves the frame (the document stays), marks the place once and starts the client relay read.
    await openClientRelay<ClientRelayView>(consultant, topic, () => goToArea(consultant, "client-relay"));
    await sameDocument();
    await expect(consultant).toHaveURL(new RegExp(`${routes.clientRelay(topic)}$`));
    await expect(link).toHaveAttribute("aria-current", "page");
    await expect(nav.getByRole("listitem").filter({ has: consultant.getByRole("link", { name: "Client relay", exact: true }) }).getByText("Current location", { exact: true })).toBeVisible();
    await expect(nav.getByText("Current location", { exact: true })).toHaveCount(1);
    await expect(consultant).toHaveTitle(`Client relay · ${titleOf(label, unique)} · IdeaPot`);
    await mainSettled(consultant);
    await expect(readAgainButton(consultant)).toBeVisible();
    await expect(privatePanelToggle(consultant)).toHaveAttribute("aria-expanded", "false");
    for (const view of ["Official view", "Exploration view"]) await expect(contextHeader(consultant).getByRole("button", { name: view, exact: true })).toHaveCount(0);
    await expect(clientRelay(consultant).getByRole("heading", { level: 2, name: "Client relay", exact: true })).toBeVisible();

    // The summary leads: the counts, what waits for the client, the source counts, the review line and the boundary.
    expect(await summaryLeadsClientRelay(consultant)).toBe(true);
    await expect(relayAreaSummary(consultant).getByRole("heading", { level: 3, name: "Where the client relay stands", exact: true })).toBeVisible();
    await expect(relayAreaCounts(consultant)).toHaveText(counts);
    await expect(relayAreaSummary(consultant).getByRole("heading", { level: 3, name: "Waiting for the client", exact: true })).toBeVisible();
    await expect(waitingLines(consultant)).toHaveText([waitingLine(1, stageRelayed)]);
    await expect(relaySources(consultant)).toHaveText(relaySourcesLine(3, 1, 2));
    await expect(relayAreaReview(consultant)).toHaveText(reviewRelayed(1, today, 1));
    await expect(relayAreaSummary(consultant).locator("#client-relay-boundary")).toHaveText(boundaryLine);

    // The default state meets the floor at both widths with one focus order; its budget is reported.
    const poseOpener = formOpener(clientRelay(consultant), poseForm);
    const waitingLink = waitingLines(consultant).getByRole("link");
    await atBothWidths(consultant, clientRelay(consultant), () => expectExperienceFloor(clientRelay(consultant), {
      present: [poseOpener, formOpener(clientRelay(consultant), opinionForm), waitingLink],
    }));
    await sameFocusOrder(consultant, clientRelay(consultant));
    await reportDefaultViewBudget(consultant, testInfo, "topic-client-relay", primaryActionOf(consultant, "topic-client-relay"));

    // The waiting line opens its question: in view and focused.
    await waitingLink.click();
    await expect(clientQuestion(consultant, 1)).toBeFocused();
    await expect(clientQuestion(consultant, 1)).toBeInViewport();

    // The relay history and the earlier wordings are on demand, mounted but closed; the client's words and the team's interpretation stand apart.
    const history = relayHistoryOf(consultant, 1);
    await expect(disclosureText(history)).toHaveText("Relay records (1)");
    expect(await isOpen(history)).toBe(false);
    await expect(clientQuestion(consultant, 1).locator("li#client-question-relay-1")).toBeHidden();
    await relayHistory(consultant, 1);
    await expect(clientQuestion(consultant, 1).locator("li#client-question-relay-1")).toBeVisible();
    const earlier = earlierWordingsOf(consultant, 1);
    await expect(disclosureText(earlier)).toHaveText("Earlier wordings (1)");
    expect(await isOpen(earlier)).toBe(false);
    await expect(corrections(consultant, 1)).toBeHidden();
    await expect(await earlierWordings(consultant, 1)).toBeVisible();
    await expect(clientStatement(consultant, 1).locator("#client-statement-1-kind")).toHaveText(answerKind);
    await expect(interpretations(consultant, 1)).toHaveCount(1);
    await expect(interpretations(consultant, 1).first()).toBeVisible();
    await expect(interpretations(consultant, 1).first().locator("#client-statement-1-interpretation-1-label")).toHaveText(teamInterpretation);

    // No identifier but the topic's (the claim's link is its pseudonym). Positive controls, through the one scan configuration the page is held
    // to (no address exempted): the scan finds identifiers, and the former link address of the claim (with its identifier), planted into the
    // markup, the tree or the title, is caught.
    const seen = await surfacesOf(consultant);
    const scan = scanPolicy(unique, topic);
    expect(() => onlyIds(seen.html, unique, [])).toThrow();
    expect(seen.html).toContain(`href="${routes.evidence(topic)}#${recordAnchor("claim", claim)}"`);
    for (const planted of plantedSurfaces(seen, `${routes.evidence(topic)}#claim-${claim}`)) expect(() => scan(planted), "positive control: the former claim link is caught").toThrow();
    scan(seen);

    // Under the Official view the area shows as it is and a new question lands on its record without waiting; the overview keeps the view.
    await goToArea(consultant, "overview");
    await openOfficialView(consultant);
    const official = contextHeader(consultant).getByRole("button", { name: "Official view", exact: true });
    await expect(official).toHaveAttribute("aria-pressed", "true");
    await goToArea(consultant, "client-relay");
    await mainSettled(consultant);
    for (const view of ["Official view", "Exploration view"]) await expect(contextHeader(consultant).getByRole("button", { name: view, exact: true })).toHaveCount(0);
    await poseClientQuestion(consultant, `Does the client read the official view ${unique}?`);
    await goToArea(consultant, "overview");
    await expect(official).toHaveAttribute("aria-pressed", "true");
    await sameDocument();
  } finally {
    await fixture.close();
  }
});

test("client relay forms report every problem at once, focus the first, show conditional fields only when they apply, land on the new record, block a correction by a member who did not record the statement and hold a record's other forms while one request is unconfirmed", async ({ browser }) => {
  test.setTimeout(600_000);
  // A material every member can cite, its title one long unbroken word.
  let evidence = { id: "", title: "" };
  const fixture = await setupDecisionTopic(browser, "relay-settings-forms", (directory, topic, unique) => {
    const title = unbroken("Evidence", unique, 20);
    evidence = { id: register(directory, topic, title).target_id, title };
  });
  try {
    const [owner, observer, consultant] = fixture.pages;
    const { topic, unique } = fixture;
    // The client's words and who said them as long unbroken words: the screen wraps them rather than overflowing at either width.
    const long = { quote: unbroken("Quote", unique, 40), speaker: unbroken("Speaker", unique, 8) };
    expect(long.speaker.length).toBeLessThanOrEqual(120);
    const today = utcDay(0);
    const flow = await agreeOnWording(fixture, "Agree");
    expect(await officializeFrom(observer, 1)).toBe(flow.topicVersion);
    for (const page of fixture.pages) await openClientRelay<ClientRelayView>(page, topic);

    // The question form: an empty submission reports its one problem, focuses it and sends nothing; then a question lands.
    const poses = countPosts(consultant, "pose_client_question");
    const pose = await form(clientRelay(consultant), poseForm);
    await pose.getByRole("button", { name: "Save question", exact: true }).click();
    await expectFormStatus(consultant, "client-question", notSubmitted(1));
    const question = pose.getByRole("textbox", { name: "Question for the client", exact: true });
    await expectFieldProblems([[question, "Enter the question for the client."]]);
    await expect(question).toBeFocused();
    expect(poses()).toBe(0);
    await formFloor(consultant, clientRelay(consultant), poseForm, "client-question");
    await poseClientQuestion(consultant, `Which teams use the pilot first ${unique}?`);
    await poseClientQuestion(consultant, `When does the client need the report ${unique}?`);

    // The answer form: four problems at once, the first focused, nothing sent; then the answer lands on its statement.
    const answers = countPosts(consultant, "record_client_answer");
    const answer = await form(clientQuestion(consultant, 1), clientAnswerFormName(1));
    await answer.getByRole("button", { name: "Record answer", exact: true }).click();
    await expectFormStatus(consultant, "client-answer-1", notSubmitted(4));
    const quote = answer.getByRole("textbox", { name: "Client's words (verbatim)", exact: true });
    await expectFieldProblems([
      [quote, "Enter the client's words."], [answer.getByRole("textbox", { name: "Who said it (client side)", exact: true }), "Enter who said it."],
      [answer.getByRole("combobox", { name: "Channel", exact: true }), "Choose the channel."],
      [answer.getByRole("textbox", { name: "Said on (UTC date)", exact: true }), "Enter the date the client said it as YYYY-MM-DD."],
    ]);
    await expect(quote).toBeFocused();
    expect(answers()).toBe(0);
    await formFloor(consultant, clientQuestion(consultant, 1), clientAnswerFormName(1), "client-answer-1");
    await recordClientAnswer(consultant, 1, said(unique, "Only the finance team"));

    // A member who did not record statement 1 sees why beside the correction's opener, which opens nothing; its recorder corrects it.
    await expect(clientStatement(observer, 1)).toBeVisible(live);
    const corrects = countPosts(observer, "correct_client_statement");
    await waits(observer, clientStatement(observer, 1), correctForm, "client-statement-1-correct", notRecorder);
    expect(corrects()).toBe(0);
    await fillClientCorrection(consultant, 1, { ...said(unique, "Only the finance and audit teams"), reason: `The audit team was missed ${unique}` });
    await formFloor(consultant, clientStatement(consultant, 1), correctForm, "client-statement-1-correct");
    await relaySubmit(consultant, formRegion(consultant, "client-statement-1-correct").getByRole("form", { name: correctForm, exact: true }), correctForm, "correct_client_statement");
    // The later statement's and opinion's forms meet the floor too.
    await fillLaterStatement(consultant, 1, said(unique, "Finance first after all"));
    await formFloor(consultant, clientStatement(consultant, 1), laterForm, "client-statement-1-later");
    // The opinion form with the long unbroken words, then with one problem beside them: both states meet the floor at both widths.
    const opinions = countPosts(consultant, "record_client_opinion");
    const longOpinion = await fillClientOpinion(consultant, { quote: long.quote, speaker: long.speaker, channel: "meeting", date: utcDay(-1) });
    await formFloor(consultant, clientRelay(consultant), opinionForm, "client-opinion");
    const saidOn = longOpinion.getByRole("textbox", { name: "Said on (UTC date)", exact: true });
    await saidOn.fill("");
    await longOpinion.getByRole("button", { name: "Record opinion", exact: true }).click();
    await expectFormStatus(consultant, "client-opinion", notSubmitted(1));
    await expectFieldProblems([[saidOn, "Enter the date the client said it as YYYY-MM-DD."]]);
    await expect(longOpinion.getByRole("textbox", { name: "Client's words (verbatim)", exact: true })).toHaveValue(long.quote);
    await formFloor(consultant, clientRelay(consultant), opinionForm, "client-opinion", [saidOn]);
    expect(opinions()).toBe(0);

    // The client's response: only the fields that apply are shown; an empty response reports every visible problem; a hidden field is not sent.
    await form(resultReview(owner), resultRelayFormName);
    await formFloor(owner, resultReview(owner), resultRelayFormName, "client-result-relay");
    await recordResultRelay(owner, { channel: "email", date: today });
    await expect(resultRelay(consultant, 1)).toBeVisible(live);
    const review = await form(resultRelay(consultant, 1), clientReviewForm(1));
    const outcome = review.getByRole("combobox", { name: "Client's response", exact: true });
    const conditions = review.getByRole("textbox", { name: "Conditions the client stated", exact: true });
    const marks = review.getByRole("group", { name: "What the client's response changes (optional)", exact: true });
    await expect(conditions).toHaveCount(0);
    await expect(marks).toHaveCount(0);
    await expect(review.getByRole("combobox", { name: /^How this response relates to response/ })).toHaveCount(0);
    const reviews = countPosts(consultant, "record_client_review");
    await review.getByRole("button", { name: "Record client response", exact: true }).click();
    await expectFormStatus(consultant, "client-result-relay-1-review", notSubmitted(5));
    await expectFieldProblems([[outcome, "Choose the client's response."]]);
    await expect(outcome).toBeFocused();
    await formFloor(consultant, resultRelay(consultant, 1), clientReviewForm(1), "client-result-relay-1-review");
    await outcome.selectOption("conditionally_accepted");
    await expect(conditions).toBeVisible();
    await expect(marks).toHaveCount(0);
    await review.getByRole("textbox", { name: "Client's words (verbatim)", exact: true }).fill(long.quote);
    await review.getByRole("textbox", { name: "Who said it (client side)", exact: true }).fill(long.speaker);
    const evidenceSelect = review.getByRole("combobox", { name: "Evidence material (optional)", exact: true });
    await evidenceSelect.selectOption(evidenceChoice(evidence.id, 1));
    await expect(evidenceSelect.locator("option:checked")).toHaveText(`“${evidence.title}” v1`);
    await review.getByRole("combobox", { name: "Channel", exact: true }).selectOption("email");
    await review.getByRole("textbox", { name: "Said on (UTC date)", exact: true }).fill(today);
    await review.getByRole("button", { name: "Record client response", exact: true }).click();
    await expectFormStatus(consultant, "client-result-relay-1-review", notSubmitted(1));
    await expectFieldProblems([[conditions, "Enter the conditions the client stated."]]);
    await expect(conditions).toBeFocused();
    expect(reviews()).toBe(0);
    // The conditional field with its problem, beside the long words and the long material title, meets the floor at both widths.
    await formFloor(consultant, resultRelay(consultant, 1), clientReviewForm(1), "client-result-relay-1-review", [conditions, evidenceSelect]);
    await conditions.fill(`Only after legal ${unique}`);
    await outcome.selectOption("not_accepted");
    await expect(conditions).toHaveCount(0);
    await expect(marks).toBeVisible();
    // The marks shown for a response that does not accept meet the floor too.
    await formFloor(consultant, resultRelay(consultant, 1), clientReviewForm(1), "client-result-relay-1-review", [marks]);
    const recorded = await relaySubmit<{ conditions: string | null }, unknown>(consultant, review, clientReviewForm(1), "record_client_review");
    expect(recorded.payload.request.conditions).toBeNull();
    // The recorded response shows the long words, who said them and the long material title, wrapped inside the screen at both widths.
    const response = clientReview(consultant, 1);
    await expect(response.locator("#client-review-1-quote")).toHaveText(long.quote);
    await expect(response.locator("#client-review-1-source")).toContainText(long.speaker);
    await expect(response.locator("#client-review-1-evidence")).toHaveText(`Evidence: “${evidence.title}” v1`);
    await atBothWidths(consultant, clientRelay(consultant), () => expectExperienceFloor(response, { present: [response.locator("#client-review-1-quote")] }));
    // With a current response, the relation shows, and only a correction asks why.
    const again = await form(resultRelay(consultant, 1), clientReviewForm(1));
    const relation = again.getByRole("combobox", { name: "How this response relates to response 1", exact: true });
    await expect(relation).toBeVisible();
    await relation.selectOption("correction");
    const reason = again.getByRole("textbox", { name: "Why the record is corrected", exact: true });
    await expect(reason).toBeVisible();
    // The relation and the reason it asks for, with every problem of an empty submission, meet the floor at both widths; nothing is sent.
    await again.getByRole("button", { name: "Record client response", exact: true }).click();
    await expectFormStatus(consultant, "client-result-relay-1-review", notSubmitted(6));
    await expectFieldProblems([[reason, "Enter why the record is corrected."]]);
    await formFloor(consultant, resultRelay(consultant, 1), clientReviewForm(1), "client-result-relay-1-review", [relation, reason]);
    expect(reviews()).toBe(1);
    await relation.selectOption("later_response");
    await expect(again.getByRole("textbox", { name: "Why the record is corrected", exact: true })).toHaveCount(0);

    // A relay of question 2 whose answer is lost holds the question's answer and no-response openers with their reason; question 1's do not wait.
    const lostRelay = await loseNextResponse(owner, "record_client_question_relayed");
    const relay = await fillClientRelay(owner, 2, { channel: "call", date: today });
    await formFloor(owner, clientQuestion(owner, 2), clientRelayForm(2), "client-question-2-relay");
    await relay.getByRole("button", { name: "Record relay", exact: true }).click();
    await expectFormStatus(owner, "client-question-2-relay", formUnknown);
    const lost = lostRelay();
    const held = { answers: countPosts(owner, "record_client_answer"), noResponses: countPosts(owner, "record_client_no_response") };
    await expect(formOpener(clientQuestion(owner, 2), clientNoResponseForm(2))).toHaveCount(1, live);
    await waits(owner, clientQuestion(owner, 2), clientAnswerFormName(2), "client-answer-2", confirmEarlierFirst);
    await waits(owner, clientQuestion(owner, 2), clientNoResponseForm(2), "client-question-2-no-response", confirmEarlierFirst);
    expect([held.answers(), held.noResponses()]).toEqual([0, 0]);
    await expect(formOpener(clientQuestion(owner, 1), clientAnswerFormName(1))).not.toHaveAttribute("aria-disabled", "true");
    const posted = owner.waitForResponse(response => response.request().method() === "POST" && response.url().includes("record_client_question_relayed"));
    await relaySubmit(owner, relay, clientRelayForm(2), "record_client_question_relayed");
    expect((await posted).request().postData()).toBe(lost.body);
    for (const name of [clientAnswerFormName(2), clientNoResponseForm(2)]) await expect(formOpener(clientQuestion(owner, 2), name)).not.toHaveAttribute("aria-disabled", "true");
    await fillClientNoResponse(owner, 2, { reason: `No reply yet ${unique}`, date: today });
    await formFloor(owner, clientQuestion(owner, 2), clientNoResponseForm(2), "client-question-2-no-response");
  } finally {
    await fixture.close();
  }
});

test("lost answers keep each client relay request through an area move and Read again and confirm it once, a superseded statement keeps its unconfirmed later statement, a conflicted correction waits for Read again and a refusal clears every draft", async ({ browser }) => {
  test.setTimeout(600_000);
  let ownerId = "";
  const label = "relay-settings-lost";
  const fixture = await setupDecisionTopic(browser, label, (directory, _topic, unique) => {
    ownerId = seedTopicAccounts(directory, `relay-settings-outside-${unique}`, {
      owner: OWNER, title: `Relay outside ${unique}`, purpose: "Give the owner an account lookup", members: [CONSULTANT], related: [{ handle: OWNER, reason: `Owns the outside topic ${unique}` }],
    }).accountId(OWNER);
  });
  try {
    const [owner, observer, consultant] = fixture.pages;
    const { topic, unique } = fixture;
    // Official content, so the consultant can hold the result relay preview open when the refusal comes.
    const flow = await agreeOnWording(fixture, "Agree");
    expect(await officializeFrom(observer, 1)).toBe(flow.topicVersion);
    for (const page of [owner, consultant]) await openClientRelay<ClientRelayView>(page, topic);

    // An opinion commits but its answer is lost: the form stays open with its words through an area move and Read again.
    const opinions = countPosts(consultant, "record_client_opinion");
    const lostOpinion = await loseNextResponse(consultant, "record_client_opinion");
    const words = said(unique, "We would rather wait for the audit");
    const opinion = await fillClientOpinion(consultant, words);
    await opinion.getByRole("button", { name: "Record opinion", exact: true }).click();
    await expectFormStatus(consultant, "client-opinion", formUnknown);
    const lost = lostOpinion();
    await expect(clientStatement(owner, 1)).toBeVisible(live);
    const quote = opinion.getByRole("textbox", { name: "Client's words (verbatim)", exact: true });
    const kept = async () => {
      await expect(formOpener(clientRelay(consultant), opinionForm)).toHaveAttribute("aria-expanded", "true");
      await expect(formRegion(consultant, "client-opinion")).toBeVisible();
      await expectFormStatus(consultant, "client-opinion", formUnknown);
      await expect(quote).toHaveValue(words.quote);
    };
    await kept();
    await goToArea(consultant, "overview");
    await goToArea(consultant, "client-relay");
    await kept();
    await reloadClientRelay<ClientRelayView>(consultant);
    await kept();
    await formFloor(consultant, clientRelay(consultant), opinionForm, "client-opinion");
    // A changed word is not sent; put back, the same submission is the byte-identical request with the original receipt: one statement.
    await quote.fill(`${words.quote}.`);
    await opinion.getByRole("button", { name: "Record opinion", exact: true }).click();
    await expectFormStatus(consultant, "client-opinion", formUnconfirmedEdited);
    expect(opinions()).toBe(1);
    await quote.fill(words.quote);
    const posted = consultant.waitForResponse(response => response.request().method() === "POST" && response.url().includes("record_client_opinion"));
    const confirmed = await relaySubmit<unknown, ClientOpinionResult>(consultant, opinion, opinionForm, "record_client_opinion");
    expect((await posted).request().postData()).toBe(lost.body);
    expect(confirmed.result.statement).toBe((JSON.parse(lost.text) as ClientOpinionResult).statement);
    expect(((await reloadClientRelay<ClientRelayView>(consultant)).opinions ?? []).map(item => item.statement)).toEqual([1]);

    // A later statement whose answer is lost stays offered after the read shows its statement superseded.
    const lostLater = await loseNextResponse(consultant, "supersede_client_statement");
    const laterWords = said(unique, "We can start now");
    const later = await fillLaterStatement(consultant, 1, laterWords);
    await later.getByRole("button", { name: "Record later statement", exact: true }).click();
    await expectFormStatus(consultant, "client-statement-1-later", formUnknown);
    const lostSupersede = lostLater();
    await expect(clientStatement(owner, 1)).toHaveAttribute("data-statement-state", "superseded", live);
    await reloadClientRelay<ClientRelayView>(consultant);
    await expect(formOpener(clientStatement(consultant, 1), laterForm)).toHaveAttribute("aria-expanded", "true");
    await expectFormStatus(consultant, "client-statement-1-later", formUnknown);
    // Absence is no confirmation: a read that does not show statement 1 (the server's own read with that statement left out) draws its later
    // statement apart, under the requests waiting for confirmation, with its status line and words; the same submit there confirms it once.
    const retained = clientRelay(consultant).locator("section#client-relay-retained");
    await expect(retained).toHaveCount(0);
    const relayRead = "**/*read_client_relay_reflected*";
    const withoutStatement1 = async (route: Route) => {
      const response = await route.fetch();
      const body = await response.json() as { status: string; value?: ClientRelayView };
      if (body.status === "ready") body.value!.opinions = (body.value!.opinions ?? []).filter(item => item.statement !== 1);
      await route.fulfill({ response, json: body });
    };
    await consultant.route(relayRead, withoutStatement1);
    const gone = await reloadClientRelay<ClientRelayView>(consultant);
    expect((gone.opinions ?? []).map(item => item.statement)).toEqual([2]);
    await expect(clientStatement(consultant, 2)).toBeVisible();
    await expect(clientStatement(consultant, 1)).toHaveCount(0);
    await expect(retained.getByRole("heading", { level: 3, name: "Requests waiting for confirmation", exact: true })).toBeVisible();
    await expect(formOpener(retained, laterForm)).toHaveAttribute("aria-expanded", "true");
    await expect(retained.locator('[id="client-statement-1-later-status"]')).toHaveText(formUnknown);
    await expect(retained.locator('[id="client-statement-1-later-status"]')).toHaveAttribute("role", "alert");
    const retainedLater = retained.getByRole("form", { name: laterForm, exact: true });
    await expect(retainedLater.getByRole("textbox", { name: "Client's words (verbatim)", exact: true })).toHaveValue(laterWords.quote);
    await consultant.unroute(relayRead, withoutStatement1);
    // The screen already shows statement 2, so the focus lands there before the read that shows statement 1 again answers: the success is
    // still said at statement 1 (13.32; on a slow read the landing used to take the sentence with it).
    const afterLanding = async (route: Route) => {
      await expect(clientStatement(consultant, 2)).toBeFocused();
      await route.continue();
    };
    await consultant.route(relayRead, afterLanding);
    const laterPosted = consultant.waitForResponse(response => response.request().method() === "POST" && response.url().includes("supersede_client_statement"));
    await relaySubmit(consultant, retainedLater, laterForm, "supersede_client_statement");
    expect((await laterPosted).request().postData()).toBe(lostSupersede.body);
    await consultant.unroute(relayRead, afterLanding);
    await expect(retained).toHaveCount(0);
    await expect(clientStatement(consultant, 1)).toBeVisible();
    await expect(formOpener(clientStatement(consultant, 1), laterForm)).toHaveCount(0);

    // A correction is pinned to the wording it started from: another tab corrects first, the submission is the shared conflict with the inputs
    // kept, and Read again restarts it from the current wording.
    const draft = await fillClientCorrection(consultant, 2, { ...said(unique, "We can start next week"), reason: `Misheard the week ${unique}` });
    const tab = await consultant.context().newPage();
    await openClientRelay<ClientRelayView>(tab, topic);
    const first = said(unique, "We can start on Monday");
    await correctClientStatement(tab, 2, { ...first, reason: `Misheard the day ${unique}` });
    await tab.close();
    await expect(clientStatement(consultant, 2)).toHaveAttribute("data-statement-version", "2", live);
    await draft.getByRole("button", { name: "Correct record", exact: true }).click();
    await expectFormStatus(consultant, "client-statement-2-correct", formRejected(conflict));
    await expect(draft.getByRole("textbox", { name: "Client's words (verbatim)", exact: true })).toHaveValue(`We can start next week ${unique}`);
    await reloadClientRelay<ClientRelayView>(consultant);
    await expect(formStatus(consultant, "client-statement-2-correct")).toHaveCount(0);
    const restarted = await form(clientStatement(consultant, 2), correctForm);
    await expect(restarted.getByRole("textbox", { name: "Client's words (verbatim)", exact: true })).toHaveValue(first.quote);

    // Before the refusal the consultant holds a draft on each screen: a notification settings draft, a correction whose answer is lost (a
    // retained request), the open result relay preview and an unsent opinion.
    await goToArea(consultant, "settings");
    await readySettings(consultant);
    await form(notificationsRegion(consultant), notificationForm);
    const changes = settingsForm(consultant).getByRole("group", { name: "Changes that affect you", exact: true });
    const savedDaily = await changes.getByRole("radio", { name: deliveryChoice.daily_summary, exact: true }).isChecked();
    const savedChoice = changes.getByRole("radio", { name: deliveryChoice[savedDaily ? "daily_summary" : "immediate"], exact: true });
    const draftedChoice = changes.getByRole("radio", { name: deliveryChoice[savedDaily ? "immediate" : "daily_summary"], exact: true });
    await expect(savedChoice).toBeChecked();
    await draftedChoice.check();
    await expect(draftedChoice).toBeChecked();
    await goToArea(consultant, "client-relay");
    const lostCorrection = await loseNextResponse(consultant, "correct_client_statement");
    const correcting = await form(clientStatement(consultant, 2), correctForm);
    await correcting.getByRole("textbox", { name: "Client's words (verbatim)", exact: true }).fill(`We can start on Tuesday ${unique}`);
    await correcting.getByRole("textbox", { name: "Reason for the correction", exact: true }).fill(`Misheard the day again ${unique}`);
    await correcting.getByRole("button", { name: "Correct record", exact: true }).click();
    await expectFormStatus(consultant, "client-statement-2-correct", formUnknown);
    lostCorrection();
    await openResultPreview(consultant);
    const unsent = `An unsent opinion ${unique}`;
    await (await form(clientRelay(consultant), opinionForm)).getByRole("textbox", { name: "Client's words (verbatim)", exact: true }).fill(unsent);

    // Removed: the frame's one refusal, nothing of the topic.
    const sameDocument = await markDocument(consultant);
    const atRelay = consultant.url();
    run(["admin", "topic-member", "remove", "--topic", topic, "--actor-id", ownerId, "--member-handle", CONSULTANT]);
    await expect(topicRevoked(consultant)).toBeVisible(cliLive);
    await expect(clientRelay(consultant)).toHaveCount(0);
    await noLeaks(consultant, [titleOf(label, unique), unsent, words.quote]);
    // Admitted again: the admission is a Topic change, every read the frame started (the summary and the policy too) follows it and the
    // refusal lifts in place, on the same screen and in the same frame: no opinion draft, retained correction, preview or settings draft is left.
    run(["admin", "topic-member", "admit", "--topic", topic, "--actor-id", ownerId, "--member-handle", CONSULTANT]);
    await expect(topicRevoked(consultant)).toHaveCount(0, cliLive);
    await expect(consultant).toHaveURL(atRelay);
    await expect(clientStatement(consultant, 2)).toBeVisible(cliLive);
    await sameDocument();
    await expect(formOpener(clientRelay(consultant), opinionForm)).toHaveAttribute("aria-expanded", "false");
    await expect(formStatus(consultant, "client-opinion")).toHaveCount(0);
    await expect(formOpener(clientStatement(consultant, 2), correctForm)).toHaveAttribute("aria-expanded", "false");
    await expect(formStatus(consultant, "client-statement-2-correct")).toHaveCount(0);
    await expect(retained).toHaveCount(0);
    await expect(formOpener(resultReview(consultant), resultRelayFormName)).toHaveAttribute("aria-expanded", "false");
    await expect(resultPreview(consultant)).toHaveCount(0);
    await expect((await form(clientRelay(consultant), opinionForm)).getByRole("textbox", { name: "Client's words (verbatim)", exact: true })).toHaveValue("");
    await goToArea(consultant, "settings");
    await readySettings(consultant);
    await expect(formOpener(notificationsRegion(consultant), notificationForm)).toHaveAttribute("aria-expanded", "false");
    await form(notificationsRegion(consultant), notificationForm);
    await expect(savedChoice).toBeChecked();
    await expect(draftedChoice).not.toBeChecked();
  } finally {
    await fixture.close();
  }
});

test("settings are reached from the workspace navigation, lead with who can change the sharing defaults, the effective default and the person's notifications, offer no change control to a member who cannot change defaults, and save notifications with a landing", async ({ browser }, testInfo) => {
  test.setTimeout(300_000);
  const label = "relay-settings-settings";
  const fixture = await setupDecisionTopic(browser, label, () => {});
  try {
    const { topic, unique } = fixture;
    // The member is one who is not a designated sharing administrator (read, never written, in this project).
    const index = [OBSERVER, CONSULTANT].findIndex(handle => !getPolicy(cli!, handle, topic).can_edit);
    expect(index).toBeGreaterThanOrEqual(0);
    const page = fixture.pages[index + 1];
    const handle = [OBSERVER, CONSULTANT][index];
    await openTopic(page, topic);
    const sameDocument = await markDocument(page);
    let policy: Policy | undefined;
    let settings: Settings | undefined;
    const policyRead = page.waitForResponse(async response => {
      if (!response.url().includes("read_sharing_policy") || !response.ok()) return false;
      policy = await response.json().catch(() => undefined) as Policy | undefined;
      return policy !== undefined;
    });
    const settingsRead = page.waitForResponse(async response => {
      if (!response.url().includes("read_notification_settings") || !response.ok()) return false;
      settings = await response.json().catch(() => undefined) as Settings | undefined;
      return settings !== undefined;
    });
    const nav = workspaceNav(page);
    const link = nav.getByRole("link", { name: "Settings", exact: true });
    await expect(link).not.toHaveAttribute("aria-current", "page");
    await goToArea(page, "settings");
    await Promise.all([policyRead, settingsRead]);
    expect(policy).toEqual(getPolicy(cli!, handle, topic));
    await sameDocument();
    await expect(link).toHaveAttribute("aria-current", "page");
    await expect(nav.locator('[aria-current="page"]')).toHaveCount(1);
    await expect(nav.getByText("Current location", { exact: true })).toHaveCount(1);
    await expect(page).toHaveTitle(`Settings · ${titleOf(label, unique)} · IdeaPot`);
    await mainSettled(page);
    await expect(readAgainButton(page)).toBeVisible();
    await expect(privatePanelToggle(page)).toHaveAttribute("aria-expanded", "false");

    // The sharing panel says who can change the defaults, the effective default with its source, both values and that nothing past changes;
    // this member has no control to change them.
    const sharing = sharingPanel(page);
    await expect(permissionRow(sharing, "Who can change them")).toHaveText(onlyAdminsCanEdit);
    await expect(permissionRow(sharing, "Default")).toHaveText(policy!.effective_default === null ? "No sharing default is set. Choose explicitly." : `${policy!.effective_default} (${policy!.source})`);
    await expect(permissionRow(sharing, "Workspace default")).toHaveText(policy!.workspace_default ?? "Not set");
    await expect(permissionRow(sharing, "Topic default")).toHaveText(policy!.topic_default ?? "Not set");
    for (const scope of ["Workspace", "Topic"] as const) await expect(formOpener(sharing, sharingDefaultForm(scope))).toHaveCount(0);
    await expect(page.getByRole("form", { name: /sharing default/ })).toHaveCount(0);
    // The notification panel: both categories, the dissent line no one turns off and the opener of the form.
    const notifications = notificationsRegion(page);
    await expect(permissionRow(notifications, "Expert requests")).toHaveText(deliveryChoice[settings!.expert_requests]);
    await expect(permissionRow(notifications, "Changes that affect you")).toHaveText(deliveryChoice[settings!.changes_affecting_me]);
    await expect(permissionRow(notifications, "Dissent and conditional premises")).toHaveText(dissentRow);
    const opener = formOpener(notifications, notificationForm);
    await atBothWidths(page, areaRoot(page, "settings"), () => expectExperienceFloor(areaRoot(page, "settings"), { present: [sharing, opener] }));
    // The default view's one control is the notifications opener (this member has no sharing control): its focus order is checked below
    // with the form open, where the panel has more than one control.
    await reportDefaultViewBudget(page, testInfo, "topic-settings", primaryActionOf(page, "topic-settings"));
    for (const surface of Object.values(await surfacesOf(page))) onlyIds(surface, unique, [topic]);

    // Saving the notifications lands on their panel with the new values; the original ones are put back.
    await form(notifications, notificationForm);
    await atBothWidths(page, areaRoot(page, "settings"), () => expectExperienceFloor(onDemandUnit(page, "settings-notifications"), { present: [opener, formRegion(page, "settings-notifications")] }));
    await sameFocusOrder(page, areaRoot(page, "settings"));
    const original = settings!;
    await saveSettings(page, { ...original, changes_affecting_me: original.changes_affecting_me === "immediate" ? "daily_summary" : "immediate" });
    await saveSettings(page, original);

    // The home has no Settings entry: there is no topic to read a policy for (positive control: the topic's navigation had one).
    await openHome(page);
    await expect(workspaceNav(page).getByRole("link", { name: "Settings", exact: true })).toHaveCount(0);
  } finally {
    await fixture.close();
  }
});

test("every named component of the experience contract is visible on the screen that uses it", async ({ browser }) => {
  test.setTimeout(600_000);
  const fixture = await setupDecisionTopic(browser, "relay-settings-named", (directory, topic, unique) => {
    register(directory, topic, `Named components material ${unique}`);
    workbench(directory, topic, OWNER, {
      RecordClaim: { body: `The pilot covers finance ${unique}`, form: "Claim", state: "Uncertainty", evidence: [], condition: null, scope: null, review_result: null },
    });
  });
  try {
    const [owner] = fixture.pages;
    const { topic, unique } = fixture;
    await openTopic(owner, topic);
    const shown = new Set<NamedComponentScreen>();
    const open = async (screen: NamedComponentScreen) => {
      if (screen === "private-panel") return openPrivatePanel(owner);
      if (screen === "sharing-preview") {
        if (shown.has(screen)) return;
        await openSession(owner);
        await ask(owner, `Which teams use the pilot ${unique}?`);
        await shareItem(privatePanel(owner), "Share Q&A 1").click();
        return;
      }
      // The other screens are checked as a page load leaves them, with the panel closed: open below 1392px, it folds the navigation.
      if ((await privatePanelToggle(owner).getAttribute("aria-expanded")) === "true") {
        await privatePanelToggle(owner).click();
        await expect(privatePanelToggle(owner)).toHaveAttribute("aria-expanded", "false");
      }
      if (screen === "client-relay-invalid") {
        await goToArea(owner, "client-relay");
        const pose = await form(clientRelay(owner), poseForm);
        await pose.getByRole("button", { name: "Save question", exact: true }).click();
        await expectFormStatus(owner, "client-question", notSubmitted(1));
        return;
      }
      await goToArea(owner, screen);
    };
    for (const [name, screen] of Object.entries(NAMED_COMPONENT_SCREENS) as [keyof typeof NAMED_COMPONENT_SCREENS, NamedComponentScreen][]) {
      await open(screen);
      shown.add(screen);
      await expect(namedComponent(owner, name).first(), name).toBeVisible();
    }
    expect(Object.keys(NAMED_COMPONENT_SCREENS)).toHaveLength(19);
  } finally {
    await fixture.close();
  }
});
