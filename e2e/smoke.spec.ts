import { expect, test } from "@playwright/test";
import { readFileSync } from "node:fs";
import { resolve } from "node:path";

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
  await page.goto("/login");
  await expect(page.getByRole("heading", { name: "Sign in to IdeaPot" })).toBeVisible();
  await page.getByRole("textbox", { name: "Account handle" }).fill(owner.handle);
  await page.getByLabel("Password", { exact: true }).fill(password);
  await page.getByRole("button", { name: "Sign in", exact: true }).click();
  await page.waitForURL("**/");
  await expect(page.locator('main[data-hydrated="true"]')).toBeVisible();
  await expect(page.getByRole("heading", { name: "Topics", exact: true })).toBeVisible();
  await page.getByRole("link", { name: topic.title, exact: true }).click();
  await expect(page.locator('[data-component="topic-workbench"][data-hydrated="true"]')).toBeVisible();
  await expect(page.locator("h1")).toHaveText(topic.title);
  const materials = page.getByRole("region", { name: "Materials", exact: true });
  for (const material of topic.materials) {
    await expect(materials.getByRole("heading", { name: material.title, exact: true })).toBeVisible();
  }
});
