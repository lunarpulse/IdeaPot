import { expect, test } from "@playwright/test";
import type { Page } from "@playwright/test";
import { appBar, areaStatus, clientReady, contextHeader, expectExperienceFloor, expectFocusRing, expectMinTarget, homeReady, mainContent, mainSettled, openHome, openTopic, openTopicFromHome, primaryActionOf, reportDefaultViewBudget, routes, servedStylesheet, signIn, signOut, workspaceNav } from "./support";

const accounts = [
  { handle: "tracer_owner", password: process.env.TRACER_OWNER_PASSWORD },
  { handle: "tracer_observer", password: process.env.TRACER_OBSERVER_PASSWORD },
];

if (accounts.some(({ password }) => !password)) {
  throw new Error("TRACER_OWNER_PASSWORD and TRACER_OBSERVER_PASSWORD must be set");
}

const [owner, observer] = accounts;
const baseUrl = process.env.PLAYWRIGHT_BASE_URL ?? "http://app:8080";
const pathOf = (page: Page) => new URL(page.url()).pathname;

test("the signed-in shell names the person, offers sign out and no retired chrome", async ({ page }) => {
  await signIn(page, owner.handle, owner.password!);
  const nav = workspaceNav(page);
  await expect(nav).toBeVisible();
  await expect(nav.getByText(`Signed in as ${owner.handle}`, { exact: true })).toBeVisible();
  const home = nav.getByRole("link", { name: "Home", exact: true });
  await expect(home).toHaveAttribute("aria-current", "page");
  await expect(nav.getByText("Current location", { exact: true })).toBeVisible();
  await expect(nav.getByText("Current topic", { exact: true })).toHaveCount(0);
  const signOutButton = nav.getByRole("button", { name: "Sign out", exact: true });
  const localeButton = nav.getByRole("button", { name: "한국어로 보기", exact: true });
  await expectExperienceFloor(nav, { present: [home, signOutButton, localeButton] });
  // The home itself offers neither a sign-in link nor a second language switch.
  await expect(page.getByRole("main").getByRole("link", { name: "Sign in", exact: true })).toHaveCount(0);
  await expect(page.getByRole("main").getByRole("button", { name: "한국어로 보기", exact: true })).toHaveCount(0);
  await expect(page).toHaveTitle("Topics · IdeaPot");

  // The skip link is the first tab stop and lands on the screen's wrapper.
  await openHome(page);
  const skip = page.getByRole("link", { name: "Skip to main content", exact: true });
  await page.keyboard.press("Tab");
  await expect(skip).toBeFocused();
  await expectMinTarget(skip);
  await expectFocusRing(skip);
  // The ring check moves focus away; put it back on the skip link before activating it.
  await skip.focus();
  await expect(skip).toBeFocused();
  await page.keyboard.press("Enter");
  await expect(mainContent(page)).toBeFocused();

  // The retired chrome: no palette chord, no theme or palette buttons, no dark preference.
  const dialogs = page.getByRole("dialog");
  for (const chord of ["Control+k", "Meta+k"]) {
    await page.keyboard.press(chord);
    await expect(dialogs).toHaveCount(0);
  }
  // Positive control: a dialog in the page is counted.
  await page.evaluate(() => {
    const dialog = document.createElement("div");
    dialog.setAttribute("role", "dialog");
    dialog.setAttribute("aria-label", "Planted");
    dialog.textContent = "Planted";
    document.body.append(dialog);
  });
  await expect(dialogs).toHaveCount(1);
  await openHome(page);
  await expect(page.getByRole("button", { name: /theme/i })).toHaveCount(0);
  await expect(page.getByRole("button", { name: "⌘K" })).toHaveCount(0);
  await expect(page.getByTitle("Toggle light/dark theme")).toHaveCount(0);
  const background = () => page.evaluate(() => getComputedStyle(document.documentElement).backgroundColor);
  const light = await background();
  await page.emulateMedia({ colorScheme: "dark" });
  expect(await background()).toBe(light);
  // The retired dark class is inert too: neither mechanism overrides the DESIGN background.
  await page.evaluate(() => document.documentElement.classList.add("dark"));
  expect(await background()).toBe(light);
  await page.evaluate(() => document.documentElement.classList.remove("dark"));
  await page.emulateMedia({ colorScheme: "light" });
  // Positive control: read the linked stylesheet and require DESIGN CSS, not an empty response.
  const css = await servedStylesheet(page);
  expect(css).toContain("--ds-color-primary:");
  expect(css).not.toContain(".dark");

  // Sign out ends the session: the home asks for the sign-in screen and the old cookie no longer opens the event stream.
  const cookie = (await page.context().cookies(baseUrl)).find(({ name }) => name === "ip_session");
  expect(cookie).toBeDefined();
  await signOut(page);
  await expect(page).toHaveTitle("Sign in · IdeaPot");
  await page.goto(routes.home());
  await page.waitForURL("**/login");
  const replay = await page.request.get(`${baseUrl}/api/events`, { headers: { Cookie: `${cookie!.name}=${cookie!.value}` } });
  expect(replay.status()).toBe(401);
});

test("topic navigation and titles name only topics the viewer can open", async ({ browser }) => {
  const ownerContext = await browser.newContext();
  const observerContext = await browser.newContext();
  try {
    const ownerPage = await ownerContext.newPage();
    const page = await observerContext.newPage();
    const secretTitle = `Shell private topic ${Date.now()}`;
    await signIn(ownerPage, owner.handle, owner.password!);
    const secret = await openTopicFromHome(ownerPage, secretTitle, "Visible to its owner only");
    await signIn(page, observer.handle, observer.password!);
    const ownTitle = `Shell observer topic ${Date.now()}`;
    const own = await openTopicFromHome(page, ownTitle, "Visible to the observer");

    // A topic the viewer can open: named in the navigation, the header and the page title.
    await openTopic(page, own);
    const nav = workspaceNav(page);
    await expect(nav.getByText("Current topic", { exact: true })).toBeVisible();
    await expect(nav.getByText(ownTitle, { exact: true })).toBeVisible();
    await expect(nav.getByRole("link", { name: "Overview", exact: true })).toHaveAttribute("aria-current", "page");
    const header = contextHeader(page);
    await expect(header.getByRole("heading", { level: 1, name: ownTitle, exact: true })).toBeVisible();
    await expect(page.getByRole("heading", { level: 1 })).toHaveCount(1);
    await expect(page).toHaveTitle(`Overview · ${ownTitle} · IdeaPot`);
    await expectExperienceFloor(header);
    // The populated navigation meets the floor too, with the topic's links present.
    const areaLinks = ["Overview", "Evidence and claims", "Understanding and stance", "Decision", "Impact", "Artifacts", "Concepts", "Client relay"].map(name => nav.getByRole("link", { name, exact: true }));
    await expectExperienceFloor(nav, { present: areaLinks });

    // Moving to an area through the navigation updates the title and the current place and moves focus to the screen.
    await nav.getByRole("link", { name: "Impact", exact: true }).click();
    await expect.poll(() => pathOf(page)).toBe(routes.impact(own));
    await expect(page).toHaveTitle(`Impact · ${ownTitle} · IdeaPot`);
    await expect(nav.getByRole("link", { name: "Impact", exact: true })).toHaveAttribute("aria-current", "page");
    await expect(header.getByText("Impact", { exact: true })).toBeVisible();
    await expect(mainContent(page)).toBeFocused();

    // A failed read of the shell's topic list leaves no topic information, and moving to another area of the same topic reads again.
    // The server render never reads the list, and the stream's connect-time resync notification also re-reads it, so every read is
    // refused until the navigation: only the navigation (the effect's route trigger) can recover the shell.
    let listReads = 0;
    let blockReads = true;
    await page.route(/list_topics_reflected/, route => {
      listReads += 1;
      return blockReads ? route.abort("failed") : route.continue();
    });
    await openTopic(page, own);
    await expect.poll(() => listReads).toBeGreaterThanOrEqual(1);
    await expect(nav.getByText("Current topic", { exact: true })).toHaveCount(0);
    await expect(contextHeader(page)).toHaveCount(0);
    await expect(page).toHaveTitle("IdeaPot");
    blockReads = false;
    const readsBefore = listReads;
    await areaStatus(page).getByRole("link", { name: "Open Evidence and claims", exact: true }).click();
    await expect.poll(() => listReads).toBeGreaterThan(readsBefore);
    await expect(nav.getByText(ownTitle, { exact: true })).toBeVisible();
    await expect(header.getByRole("heading", { level: 1, name: ownTitle, exact: true })).toBeVisible();
    await expect(page).toHaveTitle(`Evidence and claims · ${ownTitle} · IdeaPot`);
    await page.unroute(/list_topics_reflected/);

    // A topic the viewer cannot open, one that does not exist and a malformed id are the same shell, with no trace of the topic.
    const seen: { text: string; tree: string }[] = [];
    for (const target of [secret, crypto.randomUUID(), "not-a-topic"]) {
      await openTopic(page, target, null);
      await expect(page.getByRole("main").getByRole("heading", { level: 1, name: "Topic unavailable", exact: true })).toBeVisible();
      await expect(nav.getByText("Current topic", { exact: true })).toHaveCount(0);
      await expect(contextHeader(page)).toHaveCount(0);
      await expect(page).toHaveTitle("IdeaPot");
      const content = await page.content();
      for (const hidden of [secretTitle, secret, target]) expect(content).not.toContain(hidden);
      for (const surface of [await page.locator("body").innerText(), await page.locator("body").ariaSnapshot()]) {
        for (const hidden of [secretTitle, secret, target]) expect(surface).not.toContain(hidden);
      }
      seen.push({ text: await page.locator("body").innerText(), tree: await page.locator("body").ariaSnapshot() });
    }
    expect(seen[1]).toEqual(seen[0]);
    expect(seen[2]).toEqual(seen[0]);

    // Positive control: the owner opens the same topic and does get it named.
    await openTopic(ownerPage, secret);
    await expect(workspaceNav(ownerPage).getByText(secretTitle, { exact: true })).toBeVisible();
    await expect(contextHeader(ownerPage).getByRole("heading", { level: 1, name: secretTitle, exact: true })).toBeVisible();
    await expect(ownerPage).toHaveTitle(`Overview · ${secretTitle} · IdeaPot`);
  } finally {
    await ownerContext.close();
    await observerContext.close();
  }
});

test("unknown addresses and retired screens show the not-found screen", async ({ page, browser }, testInfo) => {
  // Positive control for the absence asserted below: a signed-in page opens the event stream, seen by the same kind of listener.
  const signedInEvents: string[] = [];
  page.on("request", request => {
    if (request.url().includes("/api/events")) signedInEvents.push(request.url());
  });
  await signIn(page, owner.handle, owner.password!);
  await expect.poll(() => signedInEvents.length).toBeGreaterThan(0);
  const unknown = await page.goto(routes.unknown());
  expect(unknown!.status()).toBe(404);
  const main = page.getByRole("main");
  await expect(main.getByRole("heading", { level: 1, name: "Page not found", exact: true })).toBeVisible();
  await expect(main.getByText("This address does not lead to a page in IdeaPot.", { exact: true })).toBeVisible();
  await expect(page).toHaveTitle("Page not found · IdeaPot");
  const content = await page.content();
  for (const internal of ["Route did not match", "Failed to parse", "Attempted"]) expect(content).not.toContain(internal);
  await expect(workspaceNav(page)).toBeVisible();
  const homeLink = main.getByRole("link", { name: "Go to the home page", exact: true });
  await expectExperienceFloor(main, { present: [homeLink] });
  await reportDefaultViewBudget(page, testInfo, "not-found", primaryActionOf(page, "not-found"));
  await homeLink.click();
  await homeReady(page);
  expect(pathOf(page)).toBe(routes.home());

  // The retired session screen is gone: its address is an unknown address. Positive control: the home still answers 200.
  const retired = await page.goto(routes.retiredSession(crypto.randomUUID()));
  expect(retired!.status()).toBe(404);
  await expect(page.getByRole("main").getByRole("heading", { level: 1, name: "Page not found", exact: true })).toBeVisible();
  const home = await page.goto(routes.home());
  expect(home!.status()).toBe(200);

  // A visitor without a session gets the same status with the app bar only.
  const visitorContext = await browser.newContext();
  try {
    const visitor = await visitorContext.newPage();
    const events: string[] = [];
    visitor.on("request", request => {
      if (request.url().includes("/api/events")) events.push(request.url());
    });
    // The client is running before the absence is asserted: the application's own marker, set from a client-only effect after hydration.
    const missing = await visitor.goto(routes.unknown());
    expect(missing!.status()).toBe(404);
    await clientReady(visitor);
    await expect(visitor.getByRole("main").getByRole("heading", { level: 1, name: "Page not found", exact: true })).toBeVisible();
    await expect(visitor.getByRole("navigation")).toHaveCount(0);
    await expect(visitor.getByRole("button", { name: "Sign out", exact: true })).toHaveCount(0);
    const bar = appBar(visitor);
    await expect(bar.getByText("IdeaPot", { exact: true })).toBeVisible();
    const localeButton = bar.getByRole("button", { name: "한국어로 보기", exact: true });
    await expectExperienceFloor(bar, { present: [localeButton] });
    expect(events).toEqual([]);
  } finally {
    await visitorContext.close();
  }
});

test("the compact navigation opens and closes without trapping focus", async ({ page }) => {
  await signIn(page, owner.handle, owner.password!);
  const topic = await openTopicFromHome(page, `Shell compact topic ${Date.now()}`, "Opened to try the compact navigation");
  await page.setViewportSize({ width: 390, height: 844 });
  await openTopic(page, topic);
  const nav = workspaceNav(page);
  const toggle = page.getByRole("button", { name: "Open navigation", exact: true });
  await expect(nav).toBeHidden();
  await expect(toggle).toHaveAttribute("aria-expanded", "false");
  await expect(toggle).toHaveAttribute("aria-controls", "workspace-nav");
  await expectExperienceFloor(toggle.locator(".."), { present: [toggle] });

  await toggle.click();
  await expect(nav).toBeVisible();
  await expect(toggle).toHaveAttribute("aria-expanded", "true");
  await expect(nav.getByRole("link", { name: "Home", exact: true })).toBeFocused();

  // Below 720px the open navigation is part of the page: the frame is the scroll box, so scrolling moves the navigation together with
  // the header, and the navigation has no height cap or scroll box of its own.
  const frame = page.locator(".app-frame");
  const header = contextHeader(page);
  const frameRange = () => frame.evaluate(element => element.scrollHeight - element.clientHeight);
  expect(await frameRange(), "the open navigation and the screen exceed the window").toBeGreaterThan(0);
  const tops = async () => ({ nav: (await nav.boundingBox())!.y, header: (await header.boundingBox())!.y });
  const before = await tops();
  const delta = Math.min(120, await frameRange());
  await frame.evaluate((element, top) => { element.scrollTop = top; }, delta);
  const after = await tops();
  expect(before.nav - after.nav, "the navigation scrolls with the page").toBeCloseTo(delta, 0);
  expect(before.header - after.header, "the header scrolls with the page").toBeCloseTo(delta, 0);
  expect(await page.evaluate(() => document.scrollingElement!.scrollTop), "the document itself does not scroll").toBe(0);
  await frame.evaluate(element => { element.scrollTop = 0; });
  await page.setViewportSize({ width: 320, height: 568 });
  const navBox = await nav.boundingBox();
  expect(navBox!.height, "the open navigation is taller than 60vh at 320×568").toBeGreaterThan(568 * 0.6);
  expect(await nav.evaluate(element => getComputedStyle(element).maxHeight), "no height cap").toBe("none");
  expect(await nav.evaluate(element => element.scrollHeight - element.clientHeight), "the navigation has no scroll range of its own").toBe(0);
  await page.setViewportSize({ width: 390, height: 844 });
  await page.keyboard.press("Escape");
  await expect(nav).toBeHidden();
  await expect(toggle).toHaveAttribute("aria-expanded", "false");
  await expect(toggle).toBeFocused();

  await toggle.click();
  await nav.getByRole("link", { name: "Impact", exact: true }).click();
  await expect.poll(() => pathOf(page)).toBe(routes.impact(topic));
  await expect(nav).toBeHidden();
  await expect(mainContent(page)).toBeFocused();

  // A main-flow link followed from another area is a route link that goes through the router (no document reload), then closes the
  // navigation and focuses the screen.
  await page.evaluate(() => { document.documentElement.dataset.shellMarker = "kept"; });
  await toggle.click();
  const decisionLink = nav.getByRole("link", { name: "Decision", exact: true });
  await decisionLink.click();
  await expect.poll(() => pathOf(page)).toBe(routes.decision(topic));
  await expect.poll(() => new URL(page.url()).hash).toBe("");
  // No document reload happened (the marker survives), then the navigation is closed and the screen holds focus, and keeps it.
  await expect(page.locator("html")).toHaveAttribute("data-shell-marker", "kept");
  await expect(nav).toBeHidden();
  await expect(mainContent(page)).toBeFocused();
  await mainSettled(page);
  await expect(mainContent(page)).toBeFocused();
  await toggle.click();
  // The link is only in the accessibility tree while the navigation is open.
  await expect(decisionLink).toHaveAttribute("aria-current", "page");
  await nav.getByRole("link", { name: "Impact", exact: true }).click();
  await expect.poll(() => pathOf(page)).toBe(routes.impact(topic));

  // The main-flow links between the topic's own areas are route links too: they close the navigation and move focus to the screen.
  await toggle.click();
  await nav.getByRole("link", { name: "Overview", exact: true }).click();
  await expect.poll(() => pathOf(page)).toBe(routes.topic(topic));
  await expect(nav).toBeHidden();
  await toggle.click();
  const evidenceLink = nav.getByRole("link", { name: "Evidence and claims", exact: true });
  await evidenceLink.click();
  await expect(nav).toBeHidden();
  await expect(mainContent(page)).toBeFocused();
  await expect.poll(() => pathOf(page)).toBe(routes.evidence(topic));
  await expect.poll(() => new URL(page.url()).hash).toBe("");
  await toggle.click();
  await expect(evidenceLink).toHaveAttribute("aria-current", "page");
  await expect(page.locator("html")).toHaveAttribute("data-shell-marker", "kept");

  await page.setViewportSize({ width: 1440, height: 900 });
  await expect(toggle).toBeHidden();
  await expect(nav).toBeVisible();
});
