import { test, expect, type Page } from "@playwright/test";
import { open } from "./fake-app";

/**
 * Fix it in place (docs/design/fix-in-place.md; Robin, 14 Dec 2026: "It
 * should right there be a one click that starts exactly the resetup …
 * open a popup and pull the user's attentions to this"). Gmail's sign-in
 * ran out and the notes weren't sent: the row top right (meeting/prompt.rs
 * Kind::Fix), the notice in the window and the note's line each have one
 * button, "Gmail verbinden", that runs the fix (`run_fix`). Headless, with
 * the fake app and invented people. Screenshots land in
 * test-results/fix-in-place/ (or $SHOT_DIR).
 */

const SHOTS = process.env.SHOT_DIR ?? "test-results/fix-in-place";

/** The clear window Rust opens for it (ROW_WIDTH × ROW_HEIGHT). */
const WINDOW = { width: 488, height: 84 };

const TEXT = {
  de: {
    title: "Notizen nicht gesendet",
    hint: "Gmail ist abgemeldet",
    button: "Gmail verbinden",
    line: "Notizen nicht gesendet: Gmail ist nicht mehr verbunden.",
    explain: "Gmail ist abgemeldet. Melde dich neu an, dann sendet Sokki sie.",
    waiting: "Warte auf die Anmeldung …",
  },
  en: {
    title: "Notes not sent",
    hint: "Gmail is signed out",
    button: "Reconnect Gmail",
    line: "Notes not sent: Gmail is no longer connected.",
    explain: "Gmail is signed out. Sign in again and Sokki sends them.",
    waiting: "Waiting for the sign-in…",
  },
};

const calls = (page: Page, command: string) =>
  page.evaluate(
    (c) =>
      ((window as any).__args as [string, any][])
        .filter(([name]) => name === c)
        .map(([, a]) => a),
    command,
  );

for (const lang of ["de", "en"] as const) {
  test(`fix row top right: one line, one button, nothing cut (${lang})`, async ({
    page,
  }) => {
    await open(page, {
      lang,
      theme: "dark",
      path: "/src/meeting-prompt/index.html?kind=fix&what=gmail_notes&secs=0&app=",
    });
    await page.setViewportSize(WINDOW);
    await expect(page.locator(".reminder-time")).toHaveText(TEXT[lang].title);
    await expect(page.locator(".reminder-title")).toHaveText(TEXT[lang].hint);
    const button = page.getByRole("button", { name: TEXT[lang].button });
    await expect(button).toBeVisible();
    // No bar: it stays until it's answered.
    await expect(page.locator(".countdown")).toHaveCount(0);
    await page.screenshot({ path: `${SHOTS}/row-${lang}.png` });
    if (lang === "de") {
      await page
        .locator(".reminder-row")
        .hover({ position: { x: 120, y: 20 } });
      await page.waitForTimeout(250);
      await page.screenshot({ path: `${SHOTS}/row-de-hover.png` });
      await page.mouse.move(0, 0);
    }
    const fit = await page.evaluate(() => {
      const row = document
        .querySelector(".reminder-row")!
        .getBoundingClientRect();
      const go = document.querySelector<HTMLElement>(".reminder-go")!;
      const title = document.querySelector<HTMLElement>(".reminder-time")!;
      return {
        w: document.documentElement.scrollWidth,
        right: row.right,
        goCut: go.scrollWidth > go.clientWidth,
        titleCut: title.scrollWidth > title.clientWidth,
      };
    });
    expect(fit.w).toBeLessThanOrEqual(WINDOW.width);
    expect(fit.right).toBeLessThanOrEqual(WINDOW.width);
    expect(fit.goCut).toBe(false);
    expect(fit.titleCut).toBe(false);
    await button.click();
    expect(await calls(page, "meeting_prompt_answer")).toContainEqual({
      answer: "fix",
    });
  });
}

test("fix row for Slack says Slack", async ({ page }) => {
  await open(page, {
    lang: "de",
    theme: "dark",
    path: "/src/meeting-prompt/index.html?kind=fix&what=slack_notes&secs=0&app=",
  });
  await page.setViewportSize(WINDOW);
  await expect(page.locator(".reminder-time")).toHaveText(
    "Notizen nicht in Slack",
  );
  await expect(
    page.getByRole("button", { name: "Slack verbinden" }),
  ).toBeVisible();
  await page.screenshot({ path: `${SHOTS}/row-slack-de.png` });
});

const notice = {
  code: "NotesNotSent",
  level: "error",
  source: "mail",
  detail: "Wochenplanung Produkt",
  resets_at: null,
  fix: { kind: "reconnect_gmail" },
};

for (const lang of ["de", "en"] as const) {
  test(`the notice has the button and stays until answered (${lang})`, async ({
    page,
  }) => {
    await open(page, {
      lang,
      theme: "dark",
      section: "meetings",
      extra: { run_fix: null },
    });
    await page.evaluate(
      (n) =>
        (window as any).__emit("notices-changed", { notices: [n], raised: n }),
      notice,
    );
    const card = page.locator("[data-notices]");
    await expect(card.getByText(TEXT[lang].explain)).toBeVisible();
    await expect(card.getByText("Wochenplanung Produkt")).toBeVisible();
    await page.waitForTimeout(300);
    await card.screenshot({ path: `${SHOTS}/notice-${lang}.png` });
    if (lang === "de")
      await page.screenshot({ path: `${SHOTS}/notice-window-de.png` });
    // A usual toast goes after 8 s; one that waits for a sign-in stays.
    await page.waitForTimeout(9000);
    await expect(card.getByText(TEXT[lang].explain)).toBeVisible();
    await card.getByRole("button", { name: TEXT[lang].button }).click();
    expect(await calls(page, "run_fix")).toContainEqual({
      fix: { kind: "reconnect_gmail" },
    });
  });
}

test("the note's line has the button; it waits for the sign-in", async ({
  page,
}) => {
  const line = TEXT.de.line;
  await open(page, {
    lang: "de",
    theme: "dark",
    section: "meetings",
    m1: {
      warnings: [line],
      warning_fixes: { [line]: { kind: "reconnect_gmail" } },
    },
  });
  // The sign-in takes a while: the button says it waits.
  await page.evaluate(() => {
    (window as any).__override = { run_fix: new Promise(() => {}) };
  });
  await page
    .getByRole("button", { name: /^Wochenplanung Produkt/ })
    .first()
    .click();
  await expect(page.getByText(line)).toBeVisible();
  const button = page
    .locator("[data-fix=reconnect_gmail]")
    .getByRole("button", { name: TEXT.de.button });
  await expect(button).toBeVisible();
  await page.waitForTimeout(300);
  await page.screenshot({ path: `${SHOTS}/note-line-de.png` });
  await button.click();
  await expect(
    page.locator("[data-fix=reconnect_gmail]").getByText(TEXT.de.waiting),
  ).toBeVisible();
  expect(await calls(page, "run_fix")).toContainEqual({
    fix: { kind: "reconnect_gmail" },
  });
  await page.screenshot({ path: `${SHOTS}/note-line-waiting-de.png` });
});
