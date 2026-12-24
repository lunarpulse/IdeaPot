import { expect, test } from "@playwright/test";
import { randomUUID } from "node:crypto";
import { applicationNotifications, captureSources, openHome, openTopicForm, openTopicFromHome, ownCursor, pin, routes, signIn } from "./support";

const accounts = [
  { handle: "tracer_owner", password: process.env.TRACER_OWNER_PASSWORD },
  { handle: "tracer_observer", password: process.env.TRACER_OBSERVER_PASSWORD },
];

if (accounts.some(({ password }) => !password)) {
  throw new Error("TRACER_OWNER_PASSWORD and TRACER_OBSERVER_PASSWORD must be set");
}

test("an older initial topic list cannot overwrite the post-submit refresh", async ({ page }) => {
  const [ownerAccount] = accounts;
  const topicTitle = `List generation topic ${Date.now()}`;
  const holds = Array.from({ length: 2 }, () => ({
    // Record preparation errors as results so cleanup never leaves a
    // rejected promise for a route the test did not get as far as awaiting.
    ready: Promise.withResolvers<{ minimum: string | null; body: { status: string; cursor: string; value: { topic_id: string }[] } } | Error>(),
    release: Promise.withResolvers<void>(),
  }));
  let listRequests = 0;
  await captureSources(page);
  const endpoint = "**/api/list_topics*";
  await page.route(endpoint, async route => {
    const request = route.request();
    if (request.method() !== "POST") return route.fallback();
    const hold = holds[listRequests++];
    if (!hold) return route.fallback();
    try {
      const response = await route.fetch();
      hold.ready.resolve({ minimum: request.postDataJSON().minimum, body: await response.json() });
      await hold.release.promise;
      await route.fulfill({ response });
    } catch (error) {
      hold.ready.resolve(error instanceof Error ? error : new Error(String(error)));
      await route.abort().catch(() => {});
    }
  });

  try {
    await signIn(page, ownerAccount.handle, ownerAccount.password!, { defaultTimeout: null });
    const stayed = await pin(page);
    const initial = await holds[0].ready.promise;
    if (initial instanceof Error) throw initial;
    expect(initial.body.status).toBe("ready");
    const topic = await openTopicFromHome(page, topicTitle, "The post-command refresh must win");
    expect(initial.body.value.some(row => row.topic_id === topic), "the held initial answer is stale").toBe(false);
    await expect(page.getByRole("textbox", { name: "Title", exact: true })).toHaveValue("");
    const changes = async () => (await applicationNotifications(page)).filter(frame => frame.kind === "topic" && frame.topic_id === topic);
    await expect.poll(async () => (await changes()).length, { message: "the opened topic reaches the home through SSE" }).toBeGreaterThan(0);
    const newest = (await changes()).at(-1)!.cursor;
    const heading = page.getByRole("heading", { name: topicTitle, exact: true });
    expect(listRequests, "the confirmed submit and its live change queue behind the held read").toBe(1);
    await expect(heading).toHaveCount(0);

    holds[0].release.resolve();
    const trailing = await holds[1].ready.promise;
    if (trailing instanceof Error) throw trailing;
    expect(trailing.minimum, "the one trailing request reflects the newest live change").toBe(newest);
    expect(trailing.body.status).toBe("ready");
    expect(trailing.body.value.some(row => row.topic_id === topic)).toBe(true);
    // The next request has reached the server, proving the stale response
    // reached the client. Until the new response arrives, no list was applied.
    const home = page.getByRole("main");
    expect(await ownCursor(home)).toBe("");
    await expect(heading).toHaveCount(0);

    holds[1].release.resolve();
    await expect(heading).toBeVisible();
    await expect.poll(() => ownCursor(home)).toBe(trailing.body.cursor);
    expect(listRequests, "exactly one trailing refresh").toBe(2);
    await stayed();
  } finally {
    for (const hold of holds) hold.release.resolve();
    await page.unroute(endpoint);
  }
});
test("topic submission retries preserve the request and pending fields", async ({ page }) => {
  const [ownerAccount] = accounts;
  let releaseFirstResponse!: () => void;
  let markFirstResponseReady!: () => void;
  const firstResponseReady = new Promise<void>((resolve) => {
    markFirstResponseReady = resolve;
  });
  const releaseResponse = new Promise<void>((resolve) => {
    releaseFirstResponse = resolve;
  });
  const commandIds: string[] = [];
  let submissions = 0;
  await page.route("**/api/open_topic*", async (route) => {
    submissions += 1;
    const payload = route.request().postDataJSON() as { request: { command_id: string } };
    commandIds.push(payload.request.command_id);
    if (submissions === 1) {
      await route.fetch();
      markFirstResponseReady();
      await releaseResponse;
      await route.abort("connectionfailed");
    } else {
      await route.continue();
    }
  });

  await signIn(page, ownerAccount.handle, ownerAccount.password!, { defaultTimeout: null });
  const submittedTitle = `Retry topic ${Date.now()}`;
  await openTopicForm(page);
  await page.getByRole("textbox", { name: "Title" }).fill(submittedTitle);
  await page.getByRole("textbox", { name: "Purpose" }).fill("Retain this purpose across an unresolved response");
  await page.getByRole("button", { name: "Open topic" }).click();
  await firstResponseReady;
  await expect(page.getByRole("textbox", { name: "Title" })).toBeDisabled();
  await expect(page.getByRole("textbox", { name: "Purpose" })).toBeDisabled();
  await expect(page.getByRole("textbox", { name: "Title" })).toHaveValue(submittedTitle);
  releaseFirstResponse();

  await expect(page.getByRole("alert")).toBeVisible();
  await expect(page.getByRole("textbox", { name: "Title" })).toBeEnabled();
  await page.getByRole("button", { name: "Open topic" }).click();
  await expect(page.getByRole("heading", { name: submittedTitle })).toBeVisible();
  expect(commandIds).toHaveLength(2);
  expect(commandIds[1]).toBe(commandIds[0]);

  const newTitle = `New logical submission ${Date.now()}`;
  await page.getByRole("textbox", { name: "Title" }).fill(newTitle);
  await page.getByRole("textbox", { name: "Purpose" }).fill("A distinct topic");
  await page.getByRole("button", { name: "Open topic" }).click();
  await expect(page.getByRole("heading", { name: newTitle })).toBeVisible();
  expect(commandIds).toHaveLength(3);
  expect(commandIds[2]).not.toBe(commandIds[1]);
});

test("a topic opened by one account is visible only to its owner", async ({ browser }) => {
  const [ownerAccount, observerAccount] = accounts;
  const owner = await browser.newContext();
  const observer = await browser.newContext();
  try {
    const ownerPage = await owner.newPage();
    const observerPage = await observer.newPage();
    const topicTitle = `Tracer private topic ${Date.now()}`;

    await signIn(ownerPage, ownerAccount.handle, ownerAccount.password!, { defaultTimeout: null });
    await openTopicForm(ownerPage);
    await ownerPage.getByRole("textbox", { name: "Title" }).fill(topicTitle);
    await ownerPage.getByRole("textbox", { name: "Purpose" }).fill("Owner-only tracer e2e topic");
    await ownerPage.getByRole("button", { name: "Open topic" }).click();
    await expect(ownerPage.getByRole("heading", { name: topicTitle })).toBeVisible();

    await signIn(observerPage, observerAccount.handle, observerAccount.password!, { defaultTimeout: null });
    await expect(observerPage.getByRole("heading", { name: topicTitle })).toHaveCount(0);

    const baseUrl = process.env.PLAYWRIGHT_BASE_URL ?? "http://app:8080";
    const cookie = (await owner.cookies(baseUrl)).find(({ name }) => name === "ip_session");
    expect(cookie).toBeDefined();
    const origin = new URL(baseUrl).origin;
    const logout = await ownerPage.request.post(`${baseUrl}/api/logout`, {
      headers: { Origin: origin },
      maxRedirects: 0,
    });
    expect(logout.status()).toBe(303);
    const replay = await ownerPage.request.get(`${baseUrl}/api/events`, {
      headers: { Cookie: `${cookie!.name}=${cookie!.value}` },
    });
    expect(replay.status()).toBe(401);
  } finally {
    await owner.close();
    await observer.close();
  }
});

test("anonymous OpenTopic uses its registered endpoint and cannot persist", async ({ browser, page }) => {
  const [ownerAccount] = accounts;
  const baseUrl = process.env.PLAYWRIGHT_BASE_URL ?? "http://app:8080";
  const origin = new URL(baseUrl).origin;
  const owner = await browser.newContext();
  try {
    // An area of a topic sends a visitor without a session to the sign-in page, as the topic's own address and the home do.
    for (const address of [routes.topic(randomUUID()), routes.impact(randomUUID()), routes.home()]) {
      await page.goto(address);
      await expect(page).toHaveURL(/\/login$/);
    }
    await page.getByRole("textbox", { name: "Account handle" }).fill(ownerAccount.handle);
    await page.getByLabel("Password").fill("incorrect-tracer-password");
    await page.getByRole("button", { name: "Sign in" }).click();
    await page.waitForURL("**/login?error=invalid");
    await expect(page.getByRole("alert")).toBeVisible();
    await expect(page.getByRole("button", { name: "Sign in" })).toBeVisible();

    const wrongPassword = await page.request.post(`${baseUrl}/api/login`, {
      headers: { Origin: origin },
      form: { handle: ownerAccount.handle, password: "incorrect-tracer-password" },
      maxRedirects: 0,
    });
    const missingAccount = await page.request.post(`${baseUrl}/api/login`, {
      headers: { Origin: origin },
      form: { handle: "tracer_missing_account", password: "incorrect-tracer-password" },
      maxRedirects: 0,
    });
    expect(wrongPassword.status()).toBe(missingAccount.status());
    expect(wrongPassword.headers().location).toBe(missingAccount.headers().location);
    expect(wrongPassword.headers().location).toContain("/login?error=");
    expect(wrongPassword.headers()["set-cookie"]).toBeUndefined();
    expect(missingAccount.headers()["set-cookie"]).toBeUndefined();

    const topicTitle = `Anonymous private topic ${Date.now()}`;
    const successfulTitle = `Capture source topic ${Date.now()}`;
    const ownerPage = await owner.newPage();
    await signIn(ownerPage, ownerAccount.handle, ownerAccount.password!, { defaultTimeout: null });
    await openTopicForm(ownerPage);
    await ownerPage.getByRole("textbox", { name: "Title" }).fill(successfulTitle);
    await ownerPage.getByRole("textbox", { name: "Purpose" }).fill("Capture a real OpenTopic request");
    let captured: { url: string; body: string; contentType: string } | undefined;
    ownerPage.on("request", (request) => {
      if (request.method() === "POST" && new URL(request.url()).pathname.startsWith("/api/open_topic")) {
        captured = {
          url: request.url(),
          body: request.postData() ?? "",
          contentType: request.headers()["content-type"] ?? "application/octet-stream",
        };
      }
    });
    await ownerPage.getByRole("button", { name: "Open topic" }).click();
    await expect(ownerPage.getByRole("heading", { name: successfulTitle })).toBeVisible();
    expect(captured).toBeDefined();

    const payload = JSON.parse(captured!.body) as {
      request: {
        schema_version: number;
        command_id: string;
        title: string;
        purpose: string;
      };
    };
    payload.request.command_id = "00000000-0000-4000-8000-000000000001";
    payload.request.title = topicTitle;
    payload.request.purpose = "Must not be persisted";
    const openTopic = await page.request.post(captured!.url, {
      headers: { Origin: origin, "Content-Type": captured!.contentType },
      data: JSON.stringify(payload),
    });
    expect(openTopic.status()).toBe(401);

    const events = await page.request.get(`${baseUrl}/api/events`);
    expect(events.status()).toBe(401);

    await openHome(ownerPage);
    await expect(ownerPage.getByRole("heading", { name: successfulTitle })).toBeVisible();
    await expect(ownerPage.getByRole("heading", { name: topicTitle })).toHaveCount(0);
  } finally {
    await owner.close();
  }
});
