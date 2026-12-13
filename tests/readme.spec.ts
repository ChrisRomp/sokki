import { test, expect } from "@playwright/test";
import { open } from "./fake-app";

/**
 * Pictures in README.md, from the fake app (invented data only), so they
 * can be taken again whenever the screen changes. To refresh them:
 *
 *   SHOT_DIR=docs/assets bunx playwright test tests/readme.spec.ts
 *
 * Without SHOT_DIR they land in test-results/readme/ (to compare first).
 */

const SHOTS = process.env.SHOT_DIR ?? "test-results/readme";

// 960×600 at 1.5×: a 1440 px picture, which README shows 720 wide, so the
// app's text stays readable there.
test.use({ deviceScaleFactor: 1.5 });

test("README › Asks before it records: Meeting settings", async ({ page }) => {
  await open(page, { lang: "en", theme: "dark", section: "meetings" });
  await page.setViewportSize({ width: 960, height: 600 });
  await page.getByRole("button", { name: "Meeting settings" }).click();
  await expect(page.getByText("Ask during calls")).toBeVisible();
  await page.mouse.move(5, 595);
  await page.waitForTimeout(400);
  await page.screenshot({ path: `${SHOTS}/settings.png` });
});
