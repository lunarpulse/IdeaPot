import { expect, test } from "@playwright/test";
import type { Page } from "@playwright/test";
import { expectContrast, expectExperienceFloor, expectFocusRing, expectMinTarget, expectPrimaryAction, feedbackMessage, openHome, openLogin, openTopic, openTopicForm, openTopicFromHome, primaryActionOf, readyResponse, reportDefaultViewBudget, responseText, routes, signIn, refusalCode } from "./support";

const accounts = [
  { handle: "tracer_owner", password: process.env.TRACER_OWNER_PASSWORD },
  { handle: "tracer_observer", password: process.env.TRACER_OBSERVER_PASSWORD },
];

if (accounts.some(({ password }) => !password)) {
  throw new Error("TRACER_OWNER_PASSWORD and TRACER_OBSERVER_PASSWORD must be set");
}

const [owner, observer] = accounts;
// Dioxus wraps the serialized server error in the payload `data`; the coded refusal is its `details` (the `message` is only the code's name, never read).
const refusalError = { code: 500, details: { schema_version: 1, code: "TopicUnavailable" } };

/** Opens `target` as the signed-in `page` and returns what the coded refusal of its read looks like on the wire and on the screen. */
async function visitRefused(page: Page, target: string) {
  // The read of THIS topic: a late response of the page being left (an earlier visit's refresh) would have its body discarded by the navigation.
  const read = page.waitForResponse(response => response.url().includes("load_topic_ai_reflected") && (response.request().postData() ?? response.url()).includes(target));
  await openTopic(page, target, null);
  const response = await read;
  // A response body is only readable until the page navigates; read it before anything else.
  const body = await response.text();
  const main = page.getByRole("main");
  await expect(main.getByRole("heading", { level: 1 })).toBeVisible();
  await expect(main.getByRole("button")).toHaveCount(0);
  return {
    status: response.status(),
    body,
    text: await page.locator("body").innerText(),
    tree: await page.locator("body").ariaSnapshot(),
    title: await page.title(),
  };
}
/**
 * A read body with every cursor replaced by a placeholder. Cursors are encrypted tokens with a fresh nonce per encoding (two reads of an unchanged state differ byte for byte), so
 * they are asserted present and non-empty rather than compared; ids, titles, versions and everything else are compared exactly.
 */
function withoutCursorBytes(body: string): string {
  return JSON.stringify(JSON.parse(body), (key, value) => {
    if (key !== "cursor") return value;
    expect(typeof value === "string" && value.length > 0, "a reflected read carries its cursor").toBe(true);
    return "<cursor>";
  });
}

test("the sign-in screen meets the experience floor", async ({ page }, testInfo) => {
  await openLogin(page);
  await expect(page.locator("html")).toHaveAttribute("lang", "en");
  await expect(page).toHaveTitle("Sign in · IdeaPot");
  await expect(page.getByRole("heading", { name: "Sign in to IdeaPot", level: 1 })).toBeVisible();
  const signInButton = page.getByRole("button", { name: "Sign in", exact: true });
  await expectPrimaryAction(signInButton);
  await expectExperienceFloor(page.locator("main"), { present: [signInButton, page.getByRole("textbox", { name: "Account handle", exact: true }), page.getByLabel("Password", { exact: true })] });
  await reportDefaultViewBudget(page, testInfo, "sign-in", primaryActionOf(page, "sign-in"));

  await page.getByRole("textbox", { name: "Account handle", exact: true }).fill(owner.handle);
  await page.getByLabel("Password", { exact: true }).fill("an-incorrect-password");
  await signInButton.click();
  await page.waitForURL("**/login?error=invalid");
  await expect(page.getByRole("alert")).toContainText("Invalid account handle or password. Please try again.");
  await expect(feedbackMessage(page)).toBeVisible();
  await expectExperienceFloor(page.locator("main"), { present: [signInButton, page.getByRole("textbox", { name: "Account handle", exact: true }), page.getByLabel("Password", { exact: true })] });

  // Negative controls: each planted fixture must make its helper throw, and a compliant control must pass.
  const plant = (html: string) => page.setContent(`<!doctype html><body style="margin:0;padding:16px;background:#f6f8f7">${html}</body>`);
  const planted = page.locator("#planted");
  await plant(`<button id="planted" style="width:20px;height:20px;border:1px solid #687873;background:#fff">x</button>`);
  await expect(expectMinTarget(planted)).rejects.toThrow();
  await plant(`<p id="planted" style="margin:0;color:#cccccc">Pale text</p>`);
  await expect(expectContrast(planted, "text")).rejects.toThrow();
  await plant(`<div style="opacity:0.1"><input id="planted" style="min-height:44px;border:1px solid #687873;background:#fff"></div>`);
  await expect(expectContrast(planted, "boundary")).rejects.toThrow();
  await plant(`<button id="planted" style="min-width:44px;min-height:44px;border:0;background:#ffffff;color:#172321">Plain</button>`);
  await expect(expectContrast(planted, "boundary")).rejects.toThrow();
  await plant(`<button id="planted" style="min-width:44px;min-height:44px;outline:none;border:1px solid #687873;background:#fff;color:#172321">No ring</button>`);
  await expect(expectFocusRing(planted)).rejects.toThrow();
  await plant(`<button id="planted" style="width:0;height:0;padding:0;border:0;overflow:hidden">Collapsed</button>`);
  await expect(expectExperienceFloor(page.locator("body"), { present: [planted] })).rejects.toThrow();
  await expect(expectExperienceFloor(page.locator("body"))).rejects.toThrow();
  await plant(`<button id="planted" style="min-width:44px;min-height:44px;border:1px solid #687873;background:#ffffff;color:#172321;outline:3px solid #005fcc;outline-offset:4px">Fine</button>`);
  await expectMinTarget(planted);
  await expectContrast(planted, "text");
  await expectContrast(planted, "boundary");
  await expectFocusRing(planted);
  await expectExperienceFloor(page.locator("body"), { present: [planted] });
});

test("the home shows topics and opens the topic form on demand", async ({ page }, testInfo) => {
  await signIn(page, owner.handle, owner.password!);
  await expect(page).toHaveTitle("Topics · IdeaPot");
  const titleInput = page.getByRole("textbox", { name: "Title", exact: true });
  const toggle = page.getByRole("button", { name: "Open a topic", exact: true });
  await expect(titleInput).toBeHidden();
  await expect(toggle).toHaveAttribute("aria-expanded", "false");
  await expectPrimaryAction(toggle);
  await expectExperienceFloor(page.locator("main"), { present: [toggle] });
  await reportDefaultViewBudget(page, testInfo, "home", primaryActionOf(page, "home"));

  await openTopicForm(page);
  await expect(titleInput).toBeFocused();
  await expectExperienceFloor(page.locator("main"), { present: [toggle, titleInput, page.getByRole("textbox", { name: "Purpose", exact: true }), page.getByRole("button", { name: "Open topic", exact: true }), page.getByRole("button", { name: "Close the form", exact: true })] });
  await titleInput.fill("Typed before closing");
  await page.getByRole("button", { name: "Close the form", exact: true }).click();
  await expect(titleInput).toBeHidden();
  await expect(toggle).toBeFocused();
  await expect(toggle).toHaveAttribute("aria-expanded", "false");
  await openTopicForm(page);
  await expect(titleInput).toHaveValue("Typed before closing");

  const title = `Experience home topic ${Date.now()}`;
  await openTopicFromHome(page, title, "Opened from the on-demand form");
  await expect(page.getByRole("link", { name: title, exact: true })).toBeVisible();
});

test("inaccessible, missing and malformed topics get the same coded refusal", async ({ browser }) => {
  const ownerContext = await browser.newContext();
  const observerContext = await browser.newContext();
  try {
    const ownerPage = await ownerContext.newPage();
    const observerPage = await observerContext.newPage();
    const title = `Experience private topic ${Date.now()}`;
    await signIn(ownerPage, owner.handle, owner.password!);
    const topic = await openTopicFromHome(ownerPage, title, "Visible to its owner only");
    await signIn(observerPage, observer.handle, observer.password!);

    const denied = await visitRefused(observerPage, topic);
    await expectExperienceFloor(observerPage.locator("main"));
    const missing = await visitRefused(observerPage, crypto.randomUUID());
    const malformed = await visitRefused(observerPage, "not-a-topic");

    for (const refusal of [denied, missing, malformed]) {
      expect(refusal.status).toBe(500);
      expect(JSON.parse(refusal.body).data.ServerError).toMatchObject(refusalError);
      expect(refusalCode(refusal.body)).toEqual("TopicUnavailable");
      expect(refusal.title).toBe("IdeaPot");
      expect(refusal.text).toContain("Topic unavailable");
      expect(refusal.text).not.toContain(title);
      expect(refusal.text).not.toContain(topic);
    }
    expect(missing.body).toBe(denied.body);
    expect(malformed.body).toBe(denied.body);
    expect(missing.text).toBe(denied.text);
    expect(malformed.text).toBe(denied.text);
    expect(missing.tree).toBe(denied.tree);
    expect(malformed.tree).toBe(denied.tree);
  } finally {
    await ownerContext.close();
    await observerContext.close();
  }
});

test("switching the language changes only the language", async ({ browser }) => {
  const ownerContext = await browser.newContext();
  const observerContext = await browser.newContext();
  try {
    const ownerPage = await ownerContext.newPage();
    const page = await observerContext.newPage();
    await signIn(ownerPage, owner.handle, owner.password!);
    const foreign = await openTopicFromHome(ownerPage, `Experience foreign topic ${Date.now()}`, "Not visible to the observer");
    await signIn(page, observer.handle, observer.password!);
    const title = `Experience observer topic ${Date.now()}`;
    const own = await openTopicFromHome(page, title, "Visible to the observer");

    // What the observer's screens read, with cursors and versions as the server sent them (nothing moves between the reads); each body is
    // taken as it arrives, before anything else can navigate.
    const listBody = async () => {
      // Leave the home first, so no read of the page we came from can be taken for this one.
      await page.goto(routes.login());
      const read = responseText(page, response => response.url().includes("list_topics_reflected") && response.ok()).then(read => read.text);
      await openHome(page);
      await expect(page.getByRole("link", { name: title, exact: true })).toBeVisible();
      return read;
    };
    const ownTopicBody = async () => {
      const read = responseText(page, response => response.url().includes("load_topic_ai_reflected") && response.ok()).then(read => read.text);
      await openTopic(page, own);
      return read;
    };
    const listEnglish = await listBody();
    expect(listEnglish).toContain(own);
    expect(listEnglish).toContain(title);
    const ownEnglish = await ownTopicBody();
    expect(ownEnglish).toContain(title);
    const deniedEnglish = (await visitRefused(page, foreign)).body;

    await openHome(page);
    await expect(page.getByRole("link", { name: title, exact: true })).toBeVisible();
    // The Korean page's own list read, its body taken as it arrives: a list read of the English page still on its way when the switch reloads
    // the page (the list reads again once the live connection's first frame comes) is not it, and its body is gone with that page.
    const koreanList = readyResponse(page, async response => response.url().includes("list_topics_reflected") && response.ok()
      && /(?:^|;\s*)ip_locale=ko(?:;|$)/.test(await response.request().headerValue("cookie") ?? ""), () => true).then(read => read.text);
    await page.getByRole("button", { name: "한국어로 보기", exact: true }).click();
    await expect(page.locator("html")).toHaveAttribute("lang", "ko");
    expect(withoutCursorBytes(await koreanList)).toBe(withoutCursorBytes(listEnglish));
    expect(withoutCursorBytes(await ownTopicBody())).toBe(withoutCursorBytes(ownEnglish));
    expect((await visitRefused(page, foreign)).body).toBe(deniedEnglish);

    await openHome(page);
    await page.getByRole("button", { name: "View in English", exact: true }).click();
    await expect(page.locator("html")).toHaveAttribute("lang", "en");
  } finally {
    await ownerContext.close();
    await observerContext.close();
  }
});
