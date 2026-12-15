import { test, expect, type Page } from "@playwright/test";
import { open } from "./fake-app";

/**
 * The reminder three minutes before a calendar meeting (meeting/reminder.rs,
 * canvas 1N, Robin's pick 2026-11-29) and its switch in Settings › Meetings.
 * Headless, with the fake app from fake-app.ts; the meetings are made up.
 * Screenshots land in test-results/meeting-reminder/ (or $SHOT_DIR).
 */

const SHOTS = process.env.SHOT_DIR ?? "test-results/meeting-reminder";
const shot = (page: Page, name: string) =>
  page.screenshot({ path: `${SHOTS}/${name}.png` });

const now = Date.now() / 1000;
type Row = {
  key: string;
  title: string;
  start: number;
  end: number;
  service: string | null;
  place?:
    | { kind: "phone" | "in_person"; text: string }
    | { kind: "nothing" }
    | null;
};
const row = (
  title: string,
  startIn: number,
  minutes: number,
  service: string | null,
): Row => ({
  key: `${Math.round(now + startIn)}|${title}`,
  title,
  start: now + startIn,
  end: now + startIn + minutes * 60,
  service,
});

/** The window Rust opens for n rows (ROW_HEIGHT, ROW_GAP, MARGIN,
 * HINT_ROOM). */
const windowSize = (n: number) => ({
  width: 460 + 28,
  height: n * 56 + (n - 1) * 8 + 28 + 24,
});

/** `key`: the meeting key Rust passes for the chip (the other tests check
 * the buttons' text without it). */
const openReminder = async (
  page: Page,
  rows: Row[],
  lang: "de" | "en",
  key = "",
) => {
  await open(page, {
    lang,
    theme: "dark",
    path: `/src/meeting-prompt/index.html?kind=reminder&key=${encodeURIComponent(key)}&rows=${encodeURIComponent(JSON.stringify(rows))}`,
  });
  await page.setViewportSize(windowSize(rows.length));
};

const actions = (page: Page) =>
  page.evaluate(() =>
    ((window as any).__args as [string, any][])
      .filter(([c]) => c === "meeting_reminder_action")
      .map(([, a]) => `${a.action}:${a.key.split("|")[1]}`),
  );

const fits = async (page: Page, n: number) => {
  const size = await page.evaluate(() => ({
    w: document.documentElement.scrollWidth,
    h: document.documentElement.scrollHeight,
  }));
  expect(size.w).toBeLessThanOrEqual(windowSize(n).width);
  expect(size.h).toBeLessThanOrEqual(windowSize(n).height);
};

for (const lang of ["de", "en"] as const)
  test(`three minutes before: time, title, gear and the service's button (${lang})`, async ({
    page,
  }) => {
    await openReminder(
      page,
      [row("Wochenplanung Herbstaktion", 55, 30, "Meet")],
      lang,
    );
    const r = page.getByRole("dialog", { name: "Wochenplanung Herbstaktion" });
    await expect(r).toBeVisible();
    await expect(r.locator(".reminder-time")).toHaveText(
      /^\d{1,2}:\d{2}( [AP]M)? – \d{1,2}:\d{2}( [AP]M)?$/,
    );
    // The button names the service and says, for screen readers and on
    // hover, that it records.
    const go = r.locator(".reminder-go");
    await expect(go).toHaveText("Meet");
    await expect(go).toHaveAttribute(
      "aria-label",
      lang === "de"
        ? "In Meet beitreten und mit Sokki aufnehmen"
        : "Join in Meet and record with Sokki",
    );
    await expect(go.locator("svg")).toHaveCount(1);
    await expect(r.locator(".reminder-bar")).toHaveCount(0);
    // No red recording dot anywhere (Robin, 2026-11-29).
    await expect(page.locator(".dot")).toHaveCount(0);
    await fits(page, 1);
    // The X shows with the mouse only.
    await expect(r.locator(".auto-close")).toBeHidden();
    await r.hover();
    await expect(r.locator(".auto-close")).toBeVisible();
    await shot(page, `upcoming-${lang}`);
  });

test("with Sokki in the background: the app's mouse shows that row's X", async ({
  page,
}) => {
  // The window is never key, so the page gets no mouse moves of its own;
  // the app tracks the mouse and says which row it is on (reminder.rs
  // `track_pointer`; Robin 2026-12-01: "I have to click on the notification
  // first, and then the x appears on hover").
  await openReminder(
    page,
    [
      row("Design-Review Website", 40, 60, "Zoom"),
      row("Wochenplanung Herbstaktion", 40, 30, "Meet"),
    ],
    "de",
  );
  const rows = page.locator(".reminder-row");
  await expect(rows).toHaveCount(2);
  // The page told the app where its rows and buttons are.
  const areas = () =>
    page.evaluate(() =>
      ((window as any).__args as [string, any][])
        .filter(([c]) => c === "pointer_areas")
        .map(([, a]) => ({ click: a.click.length, rows: a.rows })),
    );
  await expect.poll(async () => (await areas()).at(-1)?.rows.length).toBe(2);
  const last = (await areas()).at(-1)!;
  // Two rows 56 high, 8 apart, 14 px in; X, gear and both halves each.
  expect(last.rows[0]).toMatchObject({ x: 14, y: 14, h: 56 });
  expect(last.rows[1]).toMatchObject({ x: 14, y: 78, h: 56 });
  expect(last.click).toBe(8);
  const emit = (row: number | null) =>
    page.evaluate(
      (r) => (window as any).__emit("meeting-reminder-hover", r),
      row,
    );
  await expect(rows.nth(0).locator(".auto-close")).toBeHidden();
  await emit(1);
  await expect(rows.nth(1).locator(".auto-close")).toBeVisible();
  await expect(rows.nth(0).locator(".auto-close")).toBeHidden();
  await shot(page, "hover-from-app-de");
  await emit(0);
  await expect(rows.nth(0).locator(".auto-close")).toBeVisible();
  await expect(rows.nth(1).locator(".auto-close")).toBeHidden();
  await emit(null);
  await expect(rows.locator(".auto-close")).toHaveCount(2);
  await expect(rows.nth(0).locator(".auto-close")).toBeHidden();
  await expect(rows.nth(1).locator(".auto-close")).toBeHidden();
  // Closing a row sends the rows again: one left.
  await emit(0);
  await rows.nth(0).locator(".auto-close").click();
  await expect(rows).toHaveCount(1);
  await expect.poll(async () => (await areas()).at(-1)?.rows.length).toBe(1);
});

test("running: since and left in amber, the bar fills", async ({ page }) => {
  await openReminder(
    page,
    [row("Wochenplanung Herbstaktion", -180, 30, "Teams")],
    "de",
  );
  const r = page.getByRole("dialog");
  await expect(r.locator(".reminder-time")).toHaveText(
    "seit 3 Min. · noch 27 Min.",
  );
  const share = await r
    .locator(".reminder-bar span")
    .evaluate((e) => parseFloat((e as HTMLElement).style.width));
  expect(share).toBeGreaterThan(8);
  expect(share).toBeLessThan(12);
  await expect(r.locator(".reminder-go")).toHaveText("Teams");
  await fits(page, 1);
  await shot(page, "running-de");
});

test("two at once: a row each, each with its own button", async ({ page }) => {
  await openReminder(
    page,
    [
      row("Design-Review Website", 40, 60, "Zoom"),
      row("Wochenplanung Herbstaktion", 40, 30, "Meet"),
    ],
    "de",
  );
  await expect(page.locator(".reminder-row")).toHaveCount(2);
  await expect(page.locator(".reminder-go")).toHaveText(["Zoom", "Meet"]);
  await fits(page, 2);
  await shot(page, "two-de");
  // Joining one leaves the other.
  await page.locator(".reminder-go").first().click();
  await expect(page.locator(".reminder-row")).toHaveCount(1);
  await expect
    .poll(() => actions(page))
    .toEqual(["join:Design-Review Website"]);
});

test("in person: microphone and Record, which only records", async ({
  page,
}) => {
  await openReminder(
    page,
    [
      {
        ...row("Kaffee mit Lena", 50, 30, null),
        place: { kind: "in_person", text: "Café am Markt" },
      },
    ],
    "de",
  );
  await expect(page.locator(".reminder-time")).toHaveText(/ · Vor Ort$/);
  const go = page.locator(".reminder-go");
  await expect(go).toHaveText("Aufnehmen");
  await expect(go).toHaveAttribute("aria-label", "Mit Sokki aufnehmen");
  await fits(page, 1);
  await shot(page, "in-person-de");
  await go.click();
  await expect.poll(() => actions(page)).toEqual(["record:Kaffee mit Lena"]);
});

// Robin 2026-12-15: a reminder for a call by phone showed "Aufnehmen ⌥M"
// and nothing else, so he took it for a Meet ("it wasn't clear to me that
// it's gonna be via phone"). Without a call link the time line says what
// the event offers; the button and the key only record.
for (const [name, place, kind, sub] of [
  [
    "phone",
    { kind: "phone", text: "+49 171 2345678" },
    "Telefonat",
    "Rückruf Angebot · +49 171 2345678",
  ],
  [
    "place",
    { kind: "in_person", text: "Café am Markt" },
    "Vor Ort",
    "Rückruf Angebot · Café am Markt",
  ],
  ["nothing", { kind: "nothing" }, "Kein Link", "Rückruf Angebot"],
] as const)
  test(`no call link (${name}): the row says what there is, the key records`, async ({
    page,
  }) => {
    await openReminder(
      page,
      [{ ...row("Rückruf Angebot", 50, 30, null), place }],
      "de",
      "option+m",
    );
    const r = page.getByRole("dialog", { name: "Rückruf Angebot" });
    await expect(r.locator(".reminder-time")).toHaveText(
      new RegExp(`^\\d{1,2}:\\d{2} · ${kind}$`),
    );
    await expect(r.locator(".reminder-title")).toHaveText(sub);
    const go = r.locator(".reminder-go");
    await expect(go).toHaveText("Aufnehmen⌥M");
    await expect(go).toHaveAttribute("aria-label", "Mit Sokki aufnehmen");
    await fits(page, 1);
    // Nothing is cut: the place fits next to the button.
    await shot(page, `no-link-${name}-de`);
    // The kind and the title are never cut; the number or place gets
    // what is left (here all of it for a short title, below).
    for (const part of [".reminder-time", ".reminder-sub-title"]) {
      for (const e of await r.locator(part).all()) {
        const [scroll, client] = await e.evaluate((e) => [
          e.scrollWidth,
          e.clientWidth,
        ]);
        expect(scroll, `${part} ${scroll}/${client}`).toBeLessThanOrEqual(
          client,
        );
      }
    }
    await go.click();
    await expect.poll(() => actions(page)).toEqual(["record:Rückruf Angebot"]);
  });

test("no call link, a short title: the whole number fits", async ({ page }) => {
  await openReminder(
    page,
    [
      {
        ...row("Anruf", 50, 30, null),
        place: { kind: "phone", text: "+49 171 2345678" },
      },
    ],
    "de",
    "option+m",
  );
  const detail = page.locator(".reminder-detail");
  await expect(detail).toHaveText(" · +49 171 2345678");
  const [scroll, client] = await detail.evaluate((e) => [
    e.scrollWidth,
    e.clientWidth,
  ]);
  expect(scroll).toBeLessThanOrEqual(client);
  await shot(page, "no-link-short-title-de");
});

test("no call link, running: what is left and the place", async ({ page }) => {
  await openReminder(
    page,
    [
      {
        ...row("Rückruf Angebot", -300, 30, null),
        place: { kind: "phone", text: "+49 171 2345678" },
      },
    ],
    "en",
  );
  await expect(page.locator(".reminder-time")).toHaveText(
    "25 min left · Phone call",
  );
  await expect(page.locator(".reminder-title")).toHaveText(
    "Rückruf Angebot · +49 171 2345678",
  );
  await shot(page, "no-link-running-en");
});

test("X closes, the gear opens the settings", async ({ page }) => {
  await openReminder(
    page,
    [
      row("Design-Review Website", 40, 60, "Zoom"),
      row("Wochenplanung Herbstaktion", 40, 30, "Meet"),
    ],
    "en",
  );
  const first = page.locator(".reminder-row").first();
  await first.hover();
  await first.getByRole("button", { name: "Close" }).click();
  await page
    .locator(".reminder-row")
    .first()
    .getByRole("button", { name: "Reminder settings" })
    .click();
  await expect
    .poll(() => actions(page))
    .toEqual([
      "close:Design-Review Website",
      "settings:Wochenplanung Herbstaktion",
    ]);
});

test("Settings › Meetings: the switch, and the gear lands on it", async ({
  page,
}) => {
  await open(page, {
    lang: "de",
    theme: "dark",
    section: "meetings",
    path: "/#meeting-reminders-setting",
    extra: { meeting_calendar_access: "not_determined" },
  });
  const box = page.locator("#meeting-reminders-setting");
  await expect(box).toBeVisible();
  await expect(box.getByText("Vor Meetings erinnern")).toBeVisible();
  await expect(box.getByRole("checkbox")).toBeChecked();
  // Marked for a moment, so the eye finds it.
  await expect(box).toHaveClass(/ring-2/);
  await expect(
    box.getByText("Sokki kann den Kalender des Mac noch nicht lesen."),
  ).toBeVisible();
  await shot(page, "settings-de");
  await box.getByRole("button", { name: "Kalender erlauben" }).click();
  await expect
    .poll(() =>
      page.evaluate(() =>
        ((window as any).__args as [string, any][])
          .filter(([c]) => c === "meeting_calendar_access")
          .map(([, a]) => a.ask),
      ),
    )
    .toContain(true);
  await expect(box).not.toHaveClass(/ring-2/, { timeout: 4000 });
});

test("Settings › Meetings: with calendar access, no extra line", async ({
  page,
}) => {
  await open(page, {
    lang: "en",
    theme: "dark",
    section: "meetings",
    path: "/#meeting-reminders-setting",
    extra: { meeting_calendar_access: "allowed" },
  });
  const box = page.locator("#meeting-reminders-setting");
  await expect(box.getByText("Remind me before meetings")).toBeVisible();
  await expect(
    box.getByRole("button", { name: /calendar|Settings/ }),
  ).toHaveCount(0);
});

for (const lang of ["de", "en"] as const)
  test(`the screen half: one click joins with the screen, its hint shows on hover (${lang})`, async ({
    page,
  }) => {
    await openReminder(
      page,
      [row("Wochenplanung Herbstaktion", 55, 30, "Meet")],
      lang,
    );
    const screen = page.locator(".reminder-screen");
    await expect(screen).toHaveAttribute(
      "aria-label",
      lang === "de"
        ? "In Meet beitreten und Ton und Bildschirm mit Sokki aufnehmen"
        : "Join in Meet and record sound and screen with Sokki",
    );
    const hint = screen.locator(".reminder-hint");
    await expect(hint).toBeHidden();
    await screen.hover();
    await expect(hint).toBeVisible();
    await expect(hint).toHaveText(
      lang === "de" ? "Mit Bildschirm beitreten" : "Join with screen",
    );
    // The hint stays inside the window Rust opens.
    const box = await hint.boundingBox();
    const size = windowSize(1);
    expect(box!.x).toBeGreaterThanOrEqual(0);
    expect(box!.x + box!.width).toBeLessThanOrEqual(size.width);
    expect(box!.y + box!.height).toBeLessThanOrEqual(size.height);
    await shot(page, `screen-hint-${lang}`);
    await screen.click();
    await expect
      .poll(() => actions(page))
      .toEqual(["join_screen:Wochenplanung Herbstaktion"]);
  });

test("in person, the screen half records the screen too", async ({ page }) => {
  await openReminder(page, [row("Kaffee mit Lena", 50, 30, null)], "de");
  const screen = page.locator(".reminder-screen");
  await screen.hover();
  await expect(screen.locator(".reminder-hint")).toHaveText(
    "Mit Bildschirm aufnehmen",
  );
  await screen.click();
  await expect
    .poll(() => actions(page))
    .toEqual(["record_screen:Kaffee mit Lena"]);
});

// Settings › Meetings › Calendar (canvas "Kalender A", Robin's pick
// 2026-11-30): Google Calendar read directly, next to the Mac's calendar.
test("Calendar: Google not connected, the Mac calendar asks", async ({
  page,
}) => {
  await open(page, {
    lang: "de",
    theme: "dark",
    section: "meetings",
    path: "/#meeting-reminders-setting",
    extra: {
      meeting_calendar_access: "not_determined",
      google_calendar_status: { available: true, accounts: [] },
      google_calendar_connect: "mara@example.com",
    },
  });
  await expect(
    page.getByRole("heading", { name: "Kalender des Mac" }),
  ).toBeVisible();
  await expect(
    page.getByText(/Termine direkt von Google, ohne den Kalender des Mac/),
  ).toBeVisible();
  await page
    .getByRole("heading", { name: "Kalender des Mac" })
    .scrollIntoViewIfNeeded();
  await shot(page, "calendar-off-de");
  await page.getByRole("button", { name: "Verbinden …" }).click();
  await expect
    .poll(() =>
      page.evaluate(() =>
        ((window as any).__args as [string, any][]).some(
          ([c]) => c === "google_calendar_connect",
        ),
      ),
    )
    .toBe(true);
});

test("Calendar: a connected Google account, the Mac calendar allowed", async ({
  page,
}) => {
  await open(page, {
    lang: "de",
    theme: "dark",
    section: "meetings",
    path: "/#meeting-reminders-setting",
    extra: {
      meeting_calendar_access: "allowed",
      google_calendar_status: {
        available: true,
        accounts: [
          {
            email: "mara@example.com",
            read_at: Date.now() / 1000 - 120,
            events: 3,
            error: null,
            sign_in_again: false,
            next_start: null,
          },
        ],
      },
    },
  });
  const account = page.getByTestId("google-calendar-account");
  await expect(account).toContainText(
    "mara@example.com · gelesen vor 2 Min. · heute und morgen: 3",
  );
  await expect(account.getByRole("button", { name: "Trennen" })).toBeVisible();
  await expect(
    page.getByRole("button", { name: "Konto hinzufügen …" }),
  ).toBeVisible();
  await expect(
    page.getByText("Termine aus der Kalender-App. Verbunden."),
  ).toBeVisible();
  await account.scrollIntoViewIfNeeded();
  await shot(page, "calendar-on-de");
  await account.getByRole("button", { name: "Trennen" }).click();
  await expect
    .poll(() =>
      page.evaluate(() =>
        ((window as any).__args as [string, any][])
          .filter(([c]) => c === "google_calendar_disconnect")
          .map(([, a]) => a.email),
      ),
    )
    .toEqual(["mara@example.com"]);
});

test("Calendar: Google wants a new sign-in", async ({ page }) => {
  await open(page, {
    lang: "en",
    theme: "dark",
    section: "meetings",
    path: "/#meeting-reminders-setting",
    extra: {
      meeting_calendar_access: "allowed",
      google_calendar_status: {
        available: true,
        accounts: [
          {
            email: "mara@example.com",
            read_at: null,
            events: 0,
            error: "Google needs you to connect again",
            sign_in_again: true,
            next_start: null,
          },
        ],
      },
    },
  });
  await expect(
    page.getByText("mara@example.com: Google wants you to sign in again."),
  ).toBeVisible();
  await expect(
    page.getByRole("button", { name: "Connect again" }),
  ).toBeVisible();
});

test("Calendar: before Google's review, only the Mac row", async ({ page }) => {
  await open(page, {
    lang: "en",
    theme: "dark",
    section: "meetings",
    path: "/#meeting-reminders-setting",
    extra: {
      meeting_calendar_access: "allowed",
      google_calendar_status: { available: false, accounts: [] },
    },
  });
  await expect(
    page.getByRole("heading", { name: "Mac calendar" }),
  ).toBeVisible();
  await expect(
    page.getByRole("heading", { name: "Google Calendar" }),
  ).toHaveCount(0);
});

// Setup's calendar step (canvas "Einrichtung 4", Robin's pick 2026-11-30):
// the reminder first, then Google Calendar or the Mac's calendar.
const setupAt = (meetings = true) => ({
  saved: { step: "calendar", uses: { dictation: true, meetings } },
});
const savedStep = (page: Page) =>
  page.evaluate(
    () => JSON.parse(localStorage.getItem("sokki.onboarding") ?? "{}").step,
  );

test("Setup › Calendar: the reminder first, then Google or the Mac", async ({
  page,
}) => {
  await open(page, {
    lang: "de",
    theme: "dark",
    setup: setupAt(),
    extra: {
      meeting_calendar_access: "not_determined",
      google_calendar_status: { available: true, accounts: [] },
      google_calendar_connect: "mara@example.com",
    },
  });
  await expect(
    page.getByRole("heading", { name: "Nie wieder ein Meeting ohne Notizen" }),
  ).toBeVisible();
  await expect(page.getByText("Wochenplanung")).toBeVisible();
  await expect(page.getByRole("button", { name: "Später" })).toBeVisible();
  await shot(page, "setup-calendar-off-de");
  await page.getByRole("button", { name: "Google Kalender verbinden" }).click();
  await expect
    .poll(() =>
      page.evaluate(() =>
        ((window as any).__calls as string[]).includes(
          "google_calendar_connect",
        ),
      ),
    )
    .toBe(true);
  await page.getByRole("button", { name: "Mac-Kalender" }).click();
  await expect
    .poll(() =>
      page.evaluate(() =>
        ((window as any).__args as [string, any][]).some(
          ([c, a]) => c === "meeting_calendar_access" && a?.ask === true,
        ),
      ),
    )
    .toBe(true);
});

test("Setup › Calendar: connected, with the next meeting; Continue goes on", async ({
  page,
}) => {
  const next = new Date();
  next.setHours(10, 0, 0, 0);
  next.setDate(next.getDate() + 1);
  await open(page, {
    lang: "de",
    theme: "dark",
    setup: setupAt(),
    extra: {
      meeting_calendar_access: "not_determined",
      google_calendar_status: {
        available: true,
        accounts: [
          {
            email: "mara@example.com",
            read_at: Date.now() / 1000,
            events: 3,
            error: null,
            sign_in_again: false,
            next_start: next.getTime() / 1000,
          },
        ],
      },
    },
  });
  await expect(
    page.getByText("Verbunden: mara@example.com · nächster Termin 10:00"),
  ).toBeVisible();
  await expect(
    page.getByRole("button", { name: "Google Kalender verbinden" }),
  ).toHaveCount(0);
  // Later turns into Continue with a colour transition.
  await page.waitForTimeout(300);
  await shot(page, "setup-calendar-on-de");
  await page.getByRole("button", { name: "Weiter" }).click();
  await expect.poll(() => savedStep(page)).toBe("model");
});

test("Setup › Calendar: Google failed, the Mac calendar is the way out", async ({
  page,
}) => {
  await open(page, {
    lang: "de",
    theme: "dark",
    setup: setupAt(),
    extra: {
      meeting_calendar_access: "not_determined",
      google_calendar_status: { available: true, accounts: [] },
      google_calendar_connect: { __throw: "cancelled: timed out" },
    },
  });
  await page.getByRole("button", { name: "Google Kalender verbinden" }).click();
  await expect(
    page.getByRole("button", { name: "Mac-Kalender stattdessen" }),
  ).toBeVisible();
  await expect(
    page.getByText(/lässt deine Firma Sokki noch nicht zu/),
  ).toBeVisible();
  await shot(page, "setup-calendar-blocked-de");
});

test("Setup › Calendar: before Google's review, only the Mac", async ({
  page,
}) => {
  await open(page, {
    lang: "en",
    theme: "dark",
    setup: setupAt(),
    extra: {
      meeting_calendar_access: "not_determined",
      google_calendar_status: { available: false, accounts: [] },
    },
  });
  await expect(
    page.getByRole("button", { name: "Connect Mac calendar" }),
  ).toBeVisible();
  await expect(
    page.getByRole("button", { name: "Connect Google Calendar" }),
  ).toHaveCount(0);
  await page.getByRole("button", { name: "Later" }).click();
  await expect.poll(() => savedStep(page)).toBe("model");
});

test("Setup › Calendar: not shown without Meetings", async ({ page }) => {
  await open(page, { lang: "en", theme: "dark", setup: setupAt(false) });
  await expect(page.locator("[data-onboarding]")).toBeVisible();
  await expect(
    page.getByRole("heading", { name: "Never a meeting without notes again" }),
  ).toHaveCount(0);
});

// docs/design/meeting-events.md, D2 and D4 (Robin's picks 2026-11-30):
// "Sokki" over every row, and the meeting key in the first row's button
// only (the key clicks that one, reminder.rs `answer_by_key`).
test("Sokki on every row, the meeting key on the first", async ({ page }) => {
  const rows = [
    row("Wochenplanung", 50, 30, "Zoom"),
    row("Kundencall", 50, 30, null),
  ];
  await openReminder(page, rows, "de", "option+m");
  await expect(page.locator(".row-by")).toHaveText(["Sokki", "Sokki"]);
  await expect(page.locator(".reminder-go kbd")).toHaveCount(1);
  await expect(page.locator(".reminder-go").first().locator("kbd")).toHaveText(
    "⌥M",
  );
  await fits(page, 2);
});
