import { expect, test } from "@playwright/test";
import type { Page } from "@playwright/test";
import {
  LEGACY_STYLE_NAMES, SURFACE_CODE, expectFocusRing, goToArea, noSurfaceCodes, onlyIds, openArtifacts, openClientRelay,
  openHandoff, openHome, openImpactReview, openLogin, openPrivatePanel, openSettings, openTopic, openTopicFromHome,
  openUnknown, seedResidualScanAccount, servedStylesheet, signIn, signOut, surfacesOf,
} from "./support";

const password = process.env.TRACER_OWNER_PASSWORD;
if (!password) throw new Error("TRACER_OWNER_PASSWORD must be set");

async function cleanScreen(page: Page, topic: string): Promise<void> {
  await noSurfaceCodes(page);
  const { html, tree, title } = await surfacesOf(page);
  onlyIds(html + tree + title, "", [topic]);
}

test("no screen, accessible name or page title shows a surface code or another record's identifier", async ({ page }) => {
  expect("Open the draft (S-10)").toMatch(SURFACE_CODE);
  expect("PS-12, S-13, S-1").not.toMatch(SURFACE_CODE);
  const isolated = seedResidualScanAccount();
  await signIn(page, isolated.handle, isolated.password);
  const topic = await openTopicFromHome(page, `Residual cleanup ${Date.now()}`, "Only this topic's records belong on its screens");
  await openHome(page);
  await cleanScreen(page, topic);
  await openTopic(page, topic);
  for (const area of ["overview", "evidence", "understanding", "decision", "concepts"] as const) {
    await goToArea(page, area);
    await cleanScreen(page, topic);
  }
  for (const open of [openImpactReview, openArtifacts, openHandoff, openClientRelay, openSettings]) {
    await open(page, topic);
    await cleanScreen(page, topic);
  }
  await goToArea(page, "overview");
  await openPrivatePanel(page);
  await cleanScreen(page, topic);
  await signOut(page);
  await openLogin(page);
  await cleanScreen(page, topic);
  await openUnknown(page);
  await cleanScreen(page, topic);
});

test("the served stylesheet holds the DESIGN tokens and none of the previous generation's, and the page draws from them", async ({ page }) => {
  await signIn(page, "tracer_owner", password!);
  await openHome(page);
  const css = await servedStylesheet(page);
  expect(css).toContain("--ds-color-primary:");
  for (const name of LEGACY_STYLE_NAMES) expect(css).not.toContain(name);
  const computed = await page.locator("html").evaluate(element => {
    const style = getComputedStyle(element);
    return { background: style.backgroundColor, color: style.color, family: style.fontFamily.split(",")[0].trim().replace(/["']/g, "") };
  });
  expect(computed).toEqual({ background: "rgb(246, 248, 247)", color: "rgb(23, 35, 33)", family: "system-ui" });
  await expectFocusRing(page.getByRole("button", { name: "Open a topic", exact: true }));
});
