import { test, expect, type Page } from "@playwright/test";
import { open, type Scenario } from "./fake-app";

/**
 * Aufgaben (design 1 "Liste + Erledigen lassen", standard A, Robin
 * 2026-12-10): every task from every meeting in the sidebar, ticked off in
 * the note, one task handed to an agent, what it prepared checked at the
 * task itself. Fake app, invented meetings (`tasks_list` in fake-app.ts).
 *
 * The pictures go to test-results/tasks/ (docs/canvas-boards.json).
 */

const SHOTS = process.env.SHOT_DIR ?? "test-results/tasks";
const de: Scenario = { lang: "de", theme: "dark", section: "tasks" };

async function shot(page: Page, name: string) {
  await page.setViewportSize({ width: 1280, height: 800 });
  await page.waitForTimeout(300);
  await page.screenshot({ path: `${SHOTS}/${name}.png` });
}

test("Aufgaben in the sidebar: all meetings, open first, quote and time", async ({
  page,
}) => {
  await open(page, de);
  await expect(page.getByRole("button", { name: "Aufgaben" })).toHaveAttribute(
    "aria-current",
    "page",
  );
  const rows = page.getByTestId("task-row");
  // Open: four of five; the ticked one only under "Erledigt".
  await expect(rows).toHaveCount(4);
  await expect(page.getByTestId("tasks-group")).toHaveCount(2);
  await expect(rows.first()).toContainText(
    "Checkout-Formular auf dem Handy durchtesten",
  );
  await expect(rows.first()).toContainText("Ich");
  await expect(rows.first()).toContainText("bis Freitag");
  await expect(rows.first()).toContainText("12:04");
  await expect(rows.first()).toContainText("Formular auf dem Handy");
  await page.getByTestId("tasks-filter-done").click();
  await expect(rows).toHaveCount(1);
  await expect(rows.first()).toContainText("Plakatentwurf");
  await page.getByTestId("tasks-filter-open").click();
});

test("the standard for new tasks: one line on top, nothing by default", async ({
  page,
}) => {
  await open(page, de);
  const standard = page.getByTestId("tasks-standard");
  // The fake has it on with Claude Code; back to nothing.
  await expect(standard).toHaveText("Mit Claude Code vorbereiten");
  await standard.click();
  await expect(page.getByRole("menu")).toContainText(
    "Was soll mit neuen Aufgaben passieren?",
  );
  await expect(page.getByTestId("tasks-standard-codex")).toBeDisabled();
  await page.getByTestId("tasks-standard-none").click();
  await expect(standard).toHaveText("Nichts tun");
  expect(await page.evaluate(() => (window as any).__wf.tasks.on)).toBe(false);
  await standard.click();
  await shot(page, "standard");
  await page.keyboard.press("Escape");
  await page.mouse.click(10, 790);
  await shot(page, "liste");
});

test("tick off: at once, into the note", async ({ page }) => {
  await open(page, de);
  const row = page
    .getByTestId("task-row")
    .filter({ hasText: "PR für das neue Checkout" });
  await row.getByRole("checkbox").check();
  // It stays, struck through, so a slip can be undone.
  await expect(row.getByRole("checkbox")).toBeChecked();
  await row.getByRole("checkbox").uncheck();
  await expect(row.getByRole("checkbox")).not.toBeChecked();
  const ticks = await page.evaluate(() => (window as any).__taskTicks);
  expect(ticks).toEqual([
    "x:PR für das neue Checkout fertig machen",
    "-:PR für das neue Checkout fertig machen",
  ]);
});

test("get it done: the agent prepares, you check at the task", async ({
  page,
}) => {
  await open(page, de);
  await page.evaluate(() => ((window as any).__handOffMs = 1500));
  const row = page
    .getByTestId("task-row")
    .filter({ hasText: "Checkout-Formular" });
  await row.hover();
  await shot(page, "erledigen-lassen");
  await row.getByTestId("task-hand-off").click();
  await expect(row.getByTestId("task-running")).toContainText(
    "Claude Code ist dran",
  );
  await expect(row.getByTestId("waiting-item")).toContainText(
    "Testbericht an Alex",
    { timeout: 5000 },
  );
  // What waited before sits at its own task.
  const herbst = page
    .getByTestId("task-row")
    .filter({ hasText: "Angebot für 500 Plakate" });
  await expect(herbst.getByTestId("waiting-item")).toContainText(
    "angebote@druckerei-kranich.example",
  );
  await shot(page, "vorbereitet");
  await herbst.getByRole("button", { name: "Senden" }).click();
  await expect(herbst.getByTestId("waiting-item")).toHaveCount(0);
  const acts = await page.evaluate(() => (window as any).__wfActions);
  expect(acts).toEqual(["send:1"]);
  const handed = await page.evaluate(() => (window as any).__handOffs);
  expect(handed).toEqual([
    "claude:Checkout-Formular auf dem Handy durchtesten",
  ]);
});

test("Workflows' review button leads to Aufgaben", async ({ page }) => {
  await open(page, { ...de, section: "workflows" });
  await page.getByTestId("workflows-review").click();
  await expect(page.getByTestId("tasks-page")).toBeVisible();
});
