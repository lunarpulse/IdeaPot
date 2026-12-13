// Runs only in the `pilot-https` project, over HTTPS against the pilot proxy (scripts/verify-pilot.sh).
// It reads the shared tracer owner account and creates nothing. The browser trusts the throwaway test CA
// through its certificate database; certificate verification is never switched off. Session cookie values are
// held in memory only and never logged or attached.
import { request as httpRequest } from "node:http";
import { request as httpsRequest } from "node:https";
import { expect, test } from "@playwright/test";
import { homeTopicCard, openLogin, routes, signIn, signOut } from "./support";

const owner = { handle: "tracer_owner", password: process.env.TRACER_OWNER_PASSWORD };
if (!owner.password) {
  throw new Error("TRACER_OWNER_PASSWORD must be set");
}

const SESSION_COOKIE = "ip_session";
const SESSION_SECONDS = 43_200;
const seededTopic = "Tracer private topic";
const seededPurpose = "Verify topic visibility is limited to its owner";
const secureBase = new URL(process.env.PLAYWRIGHT_BASE_URL ?? "https://pilot.test");

/** A login POST over HTTPS with Node's client (HTTP/1.1, certificate verification on, no redirect followed). */
function secureLogin(origin: string): Promise<{ status: number; cookies: string[] }> {
  const body = new URLSearchParams({ handle: owner.handle, password: owner.password! }).toString();
  return new Promise((resolve, reject) => {
    const req = httpsRequest(
      new URL("/api/login", secureBase),
      {
        method: "POST",
        headers: { "Content-Type": "application/x-www-form-urlencoded", "Content-Length": Buffer.byteLength(body), Origin: origin },
        timeout: 10_000,
      },
      res => {
        res.resume();
        resolve({ status: res.statusCode ?? 0, cookies: res.headers["set-cookie"] ?? [] });
      },
    );
    req.on("timeout", () => req.destroy(new Error("login timeout")));
    req.on("error", reject);
    req.end(body);
  });
}

/** The status of an authenticated GET over HTTPS with the given `name=value` cookie (no redirect followed, body dropped). */
function secureStatus(path: string, cookie: string): Promise<number> {
  return new Promise((resolve, reject) => {
    const req = httpsRequest(new URL(path, secureBase), { method: "GET", headers: { Cookie: cookie }, timeout: 10_000 }, res => {
      res.resume();
      resolve(res.statusCode ?? 0);
      req.destroy();
    });
    req.on("timeout", () => req.destroy(new Error("request timeout")));
    req.on("error", error => {
      if (!req.destroyed) reject(error);
    });
    req.end();
  });
}

const sessionCookies = (cookies: string[]) => cookies.filter(header => header.startsWith(`${SESSION_COOKIE}=`));

test("the page is served over HTTPS from the pilot name in a secure context", async ({ page }) => {
  await openLogin(page);
  expect(new URL(page.url()).protocol).toBe("https:");
  expect(new URL(page.url()).hostname).toBe("pilot.test");
  expect(await page.evaluate(() => window.isSecureContext)).toBe(true);
});

test("login over HTTPS sets the session cookie with every protective attribute and keeps the session", async ({ page, context }) => {
  // The raw header as the proxy delivers it, attribute by attribute (the value itself is never printed).
  const login = await secureLogin(secureBase.origin);
  const [header] = sessionCookies(login.cookies);
  expect(header).toBeDefined();
  expect(header.split("; ").slice(1).sort()).toEqual(["HttpOnly", "Max-Age=43200", "Path=/", "SameSite=Strict", "Secure"]);

  await signIn(page, owner.handle, owner.password!, { defaultTimeout: null });
  const cookie = (await context.cookies()).find(({ name }) => name === SESSION_COOKIE);
  expect(cookie).toBeDefined();
  expect(cookie!.path).toBe("/");
  expect(cookie!.httpOnly).toBe(true);
  expect(cookie!.sameSite).toBe("Strict");
  expect(cookie!.secure).toBe(true);
  expect(Math.abs(cookie!.expires - (Date.now() / 1000 + SESSION_SECONDS))).toBeLessThan(120);

  await homeTopicCard(page, seededTopic).first().getByRole("link", { name: seededTopic, exact: true }).click();
  await page.waitForURL("**/topic/**");
  await expect(page.getByRole("heading", { name: seededTopic, exact: true, level: 1 })).toBeVisible();
  await expect(page.getByText(seededPurpose).first()).toBeVisible();
  expect(new URL(page.url()).pathname).not.toBe(routes.login());
});

test("logout revokes the session: the cookie is gone, the old value is refused and a protected page asks for a login", async ({ page, context }) => {
  await signIn(page, owner.handle, owner.password!, { defaultTimeout: null });
  const before = (await context.cookies()).find(({ name }) => name === SESSION_COOKIE);
  expect(before).toBeDefined();
  const replay = `${SESSION_COOKIE}=${before!.value}`;
  expect(await secureStatus("/api/events", replay)).toBe(200);
  await signOut(page);
  expect((await context.cookies()).some(({ name }) => name === SESSION_COOKIE)).toBe(false);
  expect(await secureStatus("/api/events", replay)).toBe(401);
  await page.goto(routes.home());
  await expect(page).toHaveURL(/\/login$/);
});

test("a plain-HTTP login with valid credentials gets no session cookie", async () => {
  const plain = new URL(process.env.IDEAPOT_PILOT_PLAIN_URL ?? "http://pilot.test");
  const body = new URLSearchParams({ handle: owner.handle, password: owner.password! }).toString();
  const outcome = await new Promise<{ status: number; location: string; cookies: string[] } | { failure: string }>(resolve => {
    const req = httpRequest(
      new URL("/api/login", plain),
      {
        method: "POST",
        headers: { "Content-Type": "application/x-www-form-urlencoded", "Content-Length": Buffer.byteLength(body), Origin: plain.origin },
        timeout: 10_000,
      },
      res => {
        res.resume();
        resolve({ status: res.statusCode ?? 0, location: String(res.headers.location ?? ""), cookies: res.headers["set-cookie"] ?? [] });
      },
    );
    req.on("timeout", () => req.destroy(new Error("timeout")));
    req.on("error", (error: NodeJS.ErrnoException) => resolve({ failure: error.code ?? error.message }));
    req.end(body);
  });
  if ("failure" in outcome) {
    // Nothing answered: refused or reset. A DNS error or a timeout is not an answer and fails here.
    expect(["ECONNREFUSED", "ECONNRESET", "EPIPE"]).toContain(outcome.failure);
    return;
  }
  expect(sessionCookies(outcome.cookies)).toEqual([]);
  const toHttps = outcome.status >= 300 && outcome.status < 400 && outcome.location !== "" && new URL(outcome.location, plain).protocol === "https:";
  expect(outcome.status === 400 || toHttps).toBe(true);
});

test("the unauthenticated metrics path is not served through the proxy while the health path is", async () => {
  // `/metrics` has no login in the app; participants must not reach it. `/health` is the proxy's upstream check.
  expect(await secureStatus("/metrics", "")).toBe(404);
  expect(await secureStatus("/metrics/anything", "")).toBe(404);
  expect(await secureStatus("/health", "")).toBe(200);
});

test("the event stream is delivered chunked over HTTP/1.1 through the proxy", async () => {
  const login = await secureLogin(secureBase.origin);
  const [header] = sessionCookies(login.cookies);
  expect(header).toBeDefined();
  const cookie = header.split(";")[0];

  const firstChunk = await new Promise<{ status: number; type: string; encoding: string; version: string; bytes: number }>((resolve, reject) => {
    const req = httpsRequest(new URL("/api/events", secureBase), { method: "GET", headers: { Accept: "text/event-stream", Cookie: cookie } }, res => {
      res.on("error", () => {}); // destroying the request after the first chunk aborts the response
      res.once("data", (chunk: Buffer) => {
        resolve({
          status: res.statusCode ?? 0,
          type: String(res.headers["content-type"] ?? ""),
          encoding: String(res.headers["transfer-encoding"] ?? ""),
          version: res.httpVersion,
          bytes: chunk.length,
        });
        req.destroy();
      });
    });
    const timer = setTimeout(() => {
      req.destroy();
      reject(new Error("no event-stream bytes within 25 s"));
    }, 25_000);
    req.on("close", () => clearTimeout(timer));
    req.on("error", error => {
      if (!req.destroyed) reject(error);
    });
    req.end();
  });
  expect(firstChunk.status).toBe(200);
  expect(firstChunk.type).toContain("text/event-stream");
  expect(firstChunk.version).toBe("1.1");
  expect(firstChunk.encoding).toContain("chunked");
  expect(firstChunk.bytes).toBeGreaterThan(0);
});

test("the Origin check survives the proxy: a foreign Origin is refused, the pilot Origin signs in", async () => {
  const foreign = await secureLogin("https://not-pilot.test");
  expect(foreign.status).toBe(403);
  expect(sessionCookies(foreign.cookies)).toEqual([]);

  const own = await secureLogin(secureBase.origin);
  expect(own.status).toBeLessThan(400);
  expect(sessionCookies(own.cookies)).toHaveLength(1);
});
