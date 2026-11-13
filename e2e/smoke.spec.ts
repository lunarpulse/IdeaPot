import { expect, test } from "@playwright/test";
import { readFileSync } from "node:fs";
import { resolve } from "node:path";
import { goToArea, openLogin, readyOverview, submitLogin } from "./support";

const fixture = JSON.parse(
  readFileSync(resolve(__dirname, "../demo/fixture.json"), "utf8"),
) as {
  accounts: { handle: string; password_env: string }[];
  topics: { owner: string; title: string; materials: { title: string }[] }[];
};
const topic = fixture.topics[0];
const owner = fixture.accounts.find(({ handle }) => handle === topic.owner)!;
const password = process.env[owner.password_env];
if (!password) {
  throw new Error(`${owner.password_env} must be set for the demo smoke test`);
}

test("the demo owner can open the seeded topic and materials over HTTP", async ({ page }) => {
  await openLogin(page);
  await expect(page.getByRole("heading", { name: "Sign in to IdeaPot" })).toBeVisible();
  await submitLogin(page, owner.handle, password);
  await expect(page.getByRole("heading", { name: "Topics", exact: true })).toBeVisible();
  await page.getByRole("link", { name: topic.title, exact: true }).click();
  await readyOverview(page);
  await goToArea(page, "evidence");
  await expect(page.locator("h1")).toHaveText(topic.title);
  const materials = page.getByRole("region", { name: "Materials", exact: true });
  for (const material of topic.materials) {
    await expect(materials.getByRole("heading", { name: material.title, exact: true })).toBeVisible();
  }
});
