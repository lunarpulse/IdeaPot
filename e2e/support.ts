import { expect } from "@playwright/test";
import type { Locator, Page } from "@playwright/test";

export async function disclosedForm(root: Locator, name: string): Promise<Locator> {
  const disclosure = root.locator("details").filter({ has: root.page().locator(":scope > summary", { hasText: new RegExp(`^${name}$`) }) });
  if (!(await disclosure.evaluate(element => (element as HTMLDetailsElement).open))) await disclosure.locator(":scope > summary").click();
  return disclosure.getByRole("form", { name, exact: true });
}

/** A draft pins the topic version its panel shows when typing starts, and each panel refreshes from its own notification. After committing through `source`, wait for `target` to show the same topic version. */
export async function expectTopicVersionOf(target: Locator, source: Locator): Promise<void> {
  const version = (await source.locator("[data-reflected-cursor] > p").first().innerText()).match(/Topic v(\d+)/)![1];
  await expect(target.locator("[data-reflected-cursor] > p").first()).toContainText(`Topic v${version} ·`);
}

export async function ready(page: Page): Promise<void> {
  await expect(page.locator('[data-component="topic-workbench"][data-hydrated="true"]')).toBeVisible();
}

export async function form(scope: Page | Locator, name: string): Promise<Locator> {
  // A form inside a closed <details> is hidden from role queries; locate its disclosure by summary.
  const page = "goto" in scope ? scope : scope.page();
  const disclosure = scope.locator("details").filter({ has: page.locator(":scope > summary", { hasText: new RegExp(`^${name}$`) }) });
  if (!(await disclosure.evaluate(element => (element as HTMLDetailsElement).open))) await disclosure.locator(":scope > summary").click();
  return disclosure.getByRole("form", { name, exact: true });
}

export async function commit(page: Page, target: Locator, name: string): Promise<{ target_id: string }> {
  // Register both listeners before submitting: the authorized read starts as soon as commit completes.
  const refresh = page.waitForResponse(response => response.ok() && response.url().includes("read_topic_workbench"));
  const [response] = await Promise.all([
    page.waitForResponse(response => response.request().method() === "POST" && response.url().includes("submit_workbench")),
    target.getByRole("button", { name, exact: true }).click(),
  ]);
  expect(response.ok()).toBe(true);
  const result = await response.json();
  await expect(target.getByRole("status")).toHaveText("Committed.");
  await (await refresh).finished();
  await ready(page);
  return result;
}
