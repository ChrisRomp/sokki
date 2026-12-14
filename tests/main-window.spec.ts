import { test, expect, type Page } from "@playwright/test";
import { open } from "./fake-app";

/**
 * The main window (design C, 2026-11-21) in a browser with a fake app
 * behind it: every Tauri call answers from the fixtures below. Nothing
 * starts Sokki and nothing opens on screen (headless Chromium).
 * Screenshots land in test-results/main-window/ (or $SHOT_DIR).
 *
 * The meeting titles, names and texts are invented filler.
 */

const SHOTS = process.env.SHOT_DIR ?? "test-results/main-window";

async function shot(page: Page, name: string) {
  // Let hover and colour transitions settle.
  await page.waitForTimeout(300);
  await page.screenshot({ path: `${SHOTS}/${name}.png` });
}

test.describe("main window", () => {
  test("first launch opens Meetings; six on top, three below (Leiste A)", async ({
    page,
  }) => {
    await open(page, { lang: "de", theme: "dark" });
    await expect(page.locator("[data-section]")).toHaveAttribute(
      "data-section",
      "meetings",
    );
    await expect(page.getByText("Wochenplanung Produkt").first()).toBeVisible();
    await expect(page.getByText("Nimmt nicht auf")).toBeVisible();
    await expect(page.getByText("⌥M", { exact: true })).toBeVisible();
    const nav = page.getByRole("navigation");
    // Robin 2026-12-07: on top only what you look into; Deine Daten and
    // Sprecher left the sidebar. 2026-12-08: Wörterbuch went into
    // Einstellungen (Leiste 1). Coach last, Workflows above it (8.12.).
    // Aufgaben under Meetings (10.12.).
    await expect(nav.getByRole("button")).toHaveText([
      "Suchen⌘K",
      "Meetings",
      "Notizen⇧⌘N",
      "Aufgaben",
      "Workflows",
      "Coach",
      "Einstellungen",
      "Modelle",
      "Spenden",
      "Slack beitreten",
    ]);
    await expect(nav.locator('[aria-current="page"]')).toHaveText("Meetings");
    await shot(page, "f6-start-dark");
  });

  test("light mode", async ({ page }) => {
    await open(page, { lang: "de", theme: "light" });
    await expect(page.getByText("Nimmt nicht auf")).toBeVisible();
    await shot(page, "f6-start-light");
  });

  test("English", async ({ page }) => {
    await open(page, { lang: "en", theme: "dark" });
    await expect(page.getByText("Not recording")).toBeVisible();
    // No "Meetings | People" switch over the list any more (Leiste 1).
    await expect(page.getByRole("radio", { name: "People" })).toHaveCount(0);
    await shot(page, "f6-start-en");
  });

  for (const left of ["history", "voice", "speakers", "vocabulary"]) {
    test(`a window last left on ${left} reopens on Meetings`, async ({
      page,
    }) => {
      await page.addInitScript(
        (l) => localStorage.setItem("sokki.section", l),
        left,
      );
      await open(page, { lang: "de", theme: "dark" });
      await expect(page.locator("[data-section]")).toHaveAttribute(
        "data-section",
        "meetings",
      );
    });
  }

  test("Einstellungen: nine entries with icons, Personen and Wörterbuch are pages", async ({
    page,
  }) => {
    await open(page, { lang: "de", theme: "dark", section: "settings" });
    const nav = page.locator("[data-settings-nav]");
    // Leiste 1 (Robin 2026-12-08, "ok passt").
    await expect(nav.getByRole("button")).toHaveText([
      "Allgemein",
      "Diktat",
      "Wörterbuch",
      "Meetings",
      "Personen",
      "Coach",
      "Daten & Teilen",
      "Prompts",
      "Entwickler",
    ]);
    await expect(nav.locator("svg")).toHaveCount(9);
    await shot(page, "einstellungen-leiste");
    await nav.getByRole("button", { name: "Personen" }).click();
    await expect(
      page.getByRole("heading", { name: "Ohne Namen" }),
    ).toBeVisible();
    await expect(
      page.locator('[data-settings-section="people"]'),
    ).toHaveAttribute("aria-current", "page");
    // The Sokki sidebar keeps Einstellungen lit.
    await expect(
      page
        .getByRole("navigation", { name: "Sections" })
        .locator('[aria-current="page"]'),
    ).toHaveText("Einstellungen");
    await shot(page, "personen");
    await nav.getByRole("button", { name: "Wörterbuch" }).click();
    await expect(
      page.getByRole("heading", { name: "Wörterbuch", exact: true }),
    ).toBeVisible();
    await expect(page.locator("[data-crumbs]")).toHaveText(
      /Einstellungen.*Wörterbuch/,
    );
    await nav.getByRole("button", { name: "Prompts" }).click();
    await page.locator('[data-prompt-entry="summary"]').click();
    await expect(page.locator("[data-crumbs]")).toHaveText(
      /Einstellungen.*Prompts.*Meeting-Zusammenfassung/,
    );
    await expect(
      page.locator('[data-settings-section="prompts"]'),
    ).toHaveAttribute("aria-current", "page");
    // A part of the long page: back to it, scrolled there.
    await nav.getByRole("button", { name: "Coach" }).click();
    await expect(page.locator("#settings-part-coach")).toBeInViewport();
  });

  test("Settings › Deine Daten: show the folder, delete own recordings", async ({
    page,
  }) => {
    await open(page, { lang: "de", theme: "dark", section: "settings" });
    const group = page.locator("#sokki-settings-data");
    await expect(
      group.getByRole("heading", { name: "Deine Daten" }),
    ).toBeVisible();
    await group.getByRole("button", { name: "Ordner zeigen" }).click();
    await expect
      .poll(() => page.evaluate(() => (window as any).__calls))
      .toContain("voice_data_open_folder");
    await group
      .getByRole("button", { name: "Meine Aufnahmen löschen" })
      .click();
    await expect(group.getByText(/endgültig löschen\?/)).toBeVisible();
    await group.scrollIntoViewIfNeeded();
    await shot(page, "s-deine-daten");
    await group.getByRole("button", { name: "Löschen", exact: true }).click();
    await expect
      .poll(() => page.evaluate(() => (window as any).__calls))
      .toContain("voice_data_delete");
  });

  test("Meetings is a split view (C1) and reopens where you left off", async ({
    page,
  }) => {
    await open(page, { lang: "de", theme: "dark" });
    await page.getByRole("navigation").getByText("Meetings").click();
    await expect(page.getByRole("heading", { name: "Heute" })).toBeVisible();
    await expect(page.getByRole("heading", { name: "Gestern" })).toBeVisible();
    // The summary first (no own notes); the transcript is one tab away
    // (own notes, Robin 2026-11-26).
    await expect(
      page.getByText("Release 1.4 geht am Donnerstag raus", { exact: false }),
    ).toBeVisible();
    await page.getByRole("tab", { name: "Transkript" }).click();
    await expect(page.getByText("[00:06]").first()).toBeVisible();
    await expect(
      page.getByRole("button", { name: "Transkript kopieren" }),
    ).toBeVisible();
    await shot(page, "c1-meetings");
    await page.getByRole("button", { name: "Mehr", exact: true }).click();
    await expect(
      page.getByRole("menuitem", { name: "Im Finder zeigen" }),
    ).toBeVisible();
    await shot(page, "c1-meetings-mehr");
    await page.reload();
    await expect(page.getByRole("heading", { name: "Heute" })).toBeVisible();
  });

  test("the gear opens the meeting settings", async ({ page }) => {
    await open(page, { lang: "de", theme: "dark", section: "meetings" });
    await page.getByRole("button", { name: "Meeting-Einstellungen" }).click();
    await expect(page.getByText("Notizordner")).toBeVisible();
  });

  test("Phone: pairing only by scanning the code, no copy button", async ({
    page,
  }) => {
    // A made-up QR-like pattern; the real one comes from Rust.
    const cells: string[] = [];
    for (let y = 0; y < 25; y++)
      for (let x = 0; x < 25; x++) {
        const finder = (cx: number, cy: number) =>
          x >= cx && x < cx + 7 && y >= cy && y < cy + 7
            ? Math.max(Math.abs(x - cx - 3), Math.abs(y - cy - 3)) !== 2
            : null;
        const f = finder(0, 0) ?? finder(18, 0) ?? finder(0, 18);
        if (f ?? (x * 7 + y * 13 + x * y) % 3 === 0)
          cells.push(`<rect x="${x}" y="${y}" width="1" height="1"/>`);
      }
    const qr_svg = `<svg xmlns="http://www.w3.org/2000/svg" viewBox="-1 -1 27 27">${cells.join("")}</svg>`;
    await open(page, {
      lang: "de",
      theme: "dark",
      section: "meetings",
      meetingSettings: { phone_link_enabled: true },
      extra: {
        get_phone_link_info: {
          enabled: true,
          running: true,
          ticket: "sokki1:examplekey:4821",
          qr_svg,
          code: "4821",
          phones: [
            {
              id: "p1",
              name: "Pixel 9",
              paired_at: "2026-11-28T10:00:00Z",
            },
          ],
        },
      },
    });
    await page.getByRole("button", { name: "Meeting-Einstellungen" }).click();
    const pair = page.getByText("Telefon koppeln", { exact: true });
    await pair.scrollIntoViewIfNeeded();
    await expect(
      page.getByText("Scanne diesen Code in der Sokki-App auf deinem Telefon."),
    ).toBeVisible();
    await expect(page.getByText(/kopiere|einfügen/i)).toHaveCount(0);
    await expect(
      page.getByRole("button", { name: "Code kopieren" }),
    ).toHaveCount(0);
    await expect(
      page.getByRole("button", { name: "Neuer Code" }),
    ).toBeVisible();
    await page
      .getByText("Telefon", { exact: true })
      .first()
      .scrollIntoViewIfNeeded();
    await shot(page, "s-telefon-koppeln");
  });

  test("the start menu opens upward with two items", async ({ page }) => {
    await open(page, { lang: "de", theme: "dark", section: "history" });
    await expect(page.getByRole("heading", { name: "Diktate" })).toBeVisible();
    await expect(
      page.getByText("Was du in anderen Apps diktiert hast."),
    ).toBeVisible();
    await page.getByRole("button", { name: "Weitere Aufnahmen" }).click();
    const items = page.getByRole("menuitem");
    await expect(items).toHaveText([
      "Meeting mit Bildschirm",
      "Datei transkribieren …⌘O",
    ]);
    await shot(page, "a2-diktate-menue");
  });

  test("Meeting with screen starts Sokki's own call window", async ({
    page,
  }) => {
    await open(page, { lang: "en", theme: "dark", section: "meetings" });
    await page.getByRole("button", { name: "More recordings" }).click();
    await page.getByRole("menuitem", { name: "Meeting with screen" }).click();
    await expect
      .poll(() => page.evaluate(() => (window as any).__calls))
      .toContain("start_meeting_with_screen");
  });

  test("a meeting's screen video opens from its … menu", async ({ page }) => {
    await open(page, {
      lang: "en",
      theme: "dark",
      section: "meetings",
      extra: {
        video_list: [
          {
            folder: "/tmp/sokki-videos/m1",
            meeting_id: "m1",
            started_at: "2026-11-24T10:00:00+01:00",
            duration_s: 2040,
            screen: null,
            rendered: "screen.mp4",
            status: "ready",
          },
        ],
      },
    });
    await page.getByRole("button", { name: "More", exact: true }).click();
    await page.getByRole("menuitem", { name: "Screen video" }).click();
    await expect
      .poll(() => page.evaluate(() => (window as any).__calls))
      .toContain("video_reveal");
  });

  test("a meeting without a screen video has no Screen video item", async ({
    page,
  }) => {
    await open(page, { lang: "en", theme: "dark", section: "meetings" });
    await page.getByRole("button", { name: "More", exact: true }).click();
    await expect(
      page.getByRole("menuitem", { name: "Show in Finder" }),
    ).toBeVisible();
    await expect(
      page.getByRole("menuitem", { name: "Screen video" }),
    ).toHaveCount(0);
  });

  test("recording: red bar, timer, levels, and the silence hints (C2, D1–D3)", async ({
    page,
  }) => {
    await page.clock.install();
    await open(page, {
      lang: "de",
      theme: "dark",
      recording: true,
      section: "meetings",
      extra: {
        get_available_microphones: [
          { index: "default", name: "Default", is_default: true },
          { index: "1", name: "MacBook Pro-Mikrofon", is_default: false },
          { index: "2", name: "AirPods Pro", is_default: false },
        ],
      },
    });
    await expect(page.getByText("Aufnahme läuft · Zoom")).toBeVisible();
    await expect(page.getByRole("button", { name: "Beenden" })).toBeVisible();
    await expect(page.getByRole("status").getByText("Mikrofon")).toBeVisible();
    // Both sides speak: meters move, no warning.
    for (let i = 0; i < 5; i++) {
      await page.evaluate(() =>
        (window as any).__emit("meeting-level", { mic: 0.05, system: 0.04 }),
      );
      await page.clock.runFor(100);
    }
    await expect(page.getByText("Sokki hört nichts von Zoom.")).toBeHidden();
    await shot(page, "c2-aufnahme");
    // Rust decides the hint (meeting/silence.rs); the bar shows what it says.
    const level = (hint: string | null, micName = "MacBook Pro-Mikrofon") =>
      page.evaluate(
        ([hint, micName]) =>
          (window as any).__emit("meeting-level", {
            // The call hint: the user speaks, the call track is dead; the
            // mic hint: the call speaks, the microphone brings nothing.
            mic: hint === "call" ? 0.05 : 0,
            system: hint === "call" ? 0 : 0.04,
            system_dead_ms: hint === "call" ? 40_000 : 0,
            hint,
            mic_name: micName,
          }),
        [hint, micName] as const,
      );
    await level("call");
    await expect(page.getByText("Sokki hört nichts von Zoom.")).toBeVisible();
    await shot(page, "d1-kein-ton");
    await level("mic");
    const hint = page.getByTestId("silence-hint");
    await expect(
      hint.getByText(
        "Sokki hört keine Sprache von „MacBook Pro-Mikrofon“. Richtiges Mikrofon?",
      ),
    ).toBeVisible();
    await shot(page, "d2-keine-sprache");
    // Switching: the menu lists the microphones, the choice shows at once.
    await hint.getByRole("button", { name: "Mikrofon wechseln" }).click();
    await expect(
      page.getByRole("menuitem", { name: "AirPods Pro" }),
    ).toBeVisible();
    await shot(page, "d3-mikrofon-wechseln");
    await page.getByRole("menuitem", { name: "AirPods Pro" }).click();
    await expect(
      hint.getByText(
        "Sokki hört keine Sprache von „AirPods Pro“. Richtiges Mikrofon?",
      ),
    ).toBeVisible();
    const args = await page.evaluate(() => (window as any).__args);
    expect(args).toContainEqual([
      "switch_meeting_microphone",
      { name: "AirPods Pro" },
    ]);
    // Speech arrives: Rust drops the hint.
    await level(null, "AirPods Pro");
    await expect(hint).toBeHidden();
    // The X hides a hint for the rest of the meeting.
    await level("call");
    await page.getByRole("button", { name: "Ausblenden" }).click();
    await expect(page.getByText("Sokki hört nichts von Zoom.")).toBeHidden();
    await level("call");
    await page.clock.runFor(1000);
    await expect(page.getByText("Sokki hört nichts von Zoom.")).toBeHidden();
  });

  test("recording: the no-speech hint in English", async ({ page }) => {
    await open(page, {
      lang: "en",
      theme: "dark",
      recording: true,
      section: "meetings",
      extra: {
        get_available_microphones: [
          { index: "default", name: "Default", is_default: true },
          { index: "1", name: "MacBook Pro Microphone", is_default: false },
          { index: "2", name: "AirPods Pro", is_default: false },
        ],
      },
    });
    await expect(page.getByText("Recording · Zoom")).toBeVisible();
    await page.evaluate(() =>
      (window as any).__emit("meeting-level", {
        mic: 0,
        system: 0.04,
        hint: "mic",
        mic_name: "MacBook Pro Microphone",
      }),
    );
    const hint = page.getByTestId("silence-hint");
    await expect(
      hint.getByText(
        "Sokki hears no speech from “MacBook Pro Microphone”. Right microphone?",
      ),
    ).toBeVisible();
    await shot(page, "d2-no-speech-en");
    await hint.getByRole("button", { name: "Switch microphone" }).click();
    await expect(
      page.getByRole("menuitem", { name: "MacBook Pro Microphone" }),
    ).toBeVisible();
    await shot(page, "d3-switch-microphone-en");
  });

  test("an important message is a window the user answers (D)", async ({
    page,
  }) => {
    const message = {
      id: 7,
      title: "Bitte aktualisiere Sokki.",
      text: "In 0.2.8 konnten sehr lange Meetings beim Verarbeiten verloren gehen. 0.2.10 behebt das. Deine Aufnahmen bleiben erhalten.",
      action_label: "Jetzt aktualisieren",
      action_url: null,
      action_update: true,
    };
    await open(page, {
      lang: "de",
      theme: "dark",
      extra: { pending_message: message },
    });
    const dialog = page.getByRole("alertdialog");
    await expect(dialog).toBeVisible();
    await expect(dialog.getByText("Bitte aktualisiere Sokki.")).toBeVisible();
    await expect(
      dialog.getByRole("button", { name: "Jetzt aktualisieren" }),
    ).toBeFocused();
    await shot(page, "d-nachricht");
    await dialog.getByRole("button", { name: "Später" }).click();
    await expect(dialog).toBeHidden();
  });

  test("a better model is offered in the message window and one click downloads and uses it", async ({
    page,
  }) => {
    const hf = (repo: string, file: string, size: number, on: boolean) => ({
      id: `${repo}/${file}`,
      name: file,
      description: "",
      filename: file,
      source: { HuggingFace: { repo_id: repo, revision: "main" } },
      size_mb: size,
      is_downloaded: on,
      is_downloading: false,
      partial_size: 0,
      accuracy_score: 0,
      speed_score: 0,
      supports_translation: false,
      is_recommended: false,
      supported_languages: ["de", "en"],
      supports_language_selection: true,
      is_custom: false,
      supports_streaming: false,
      supports_language_detection: true,
    });
    const cohere = hf(
      "handy-computer/cohere-transcribe-2.0-gguf",
      "cohere-transcribe-2.0-Q8_0.gguf",
      2243,
      false,
    );
    await open(page, {
      lang: "de",
      theme: "dark",
      extra: {
        get_available_models: [
          hf(
            "handy-computer/parakeet-ultra-gguf",
            "parakeet-ultra-Q8_0.gguf",
            705,
            true,
          ),
          cohere,
        ],
        download_model: null,
        set_active_model: null,
        pending_message: {
          id: -20261210,
          title: "Neues Spracherkennungsmodell: Cohere Transcribe 2",
          text: "In unseren Tests macht es bis zu halb so viele Fehler, vor allem in lauter Umgebung. Dafür ist es größer (2,3 GB statt 0,7 GB) und braucht pro Diktat einen Moment länger, bleibt aber viel schneller als Echtzeit.\n\nSokki lädt es einmal herunter und nutzt es dann für Diktate und Meetings. Zurück zu Parakeet geht es jederzeit unter Einstellungen › Modelle.",
          action_label: "Laden und nutzen",
          action_url: null,
          action_update: false,
          action_model: "cohere-transcribe-2.0",
        },
      },
    });
    const dialog = page.getByRole("alertdialog");
    await expect(dialog).toBeVisible();
    await shot(page, "d-modell-angebot");
    // Answered once the button is pressed; the window doesn't come back.
    await page.evaluate(
      () => ((window as any).__override = { pending_message: null }),
    );
    await dialog.getByRole("button", { name: "Laden und nutzen" }).click();
    await expect(dialog).toBeHidden();
    // The Models page shows the download at once.
    await expect(page.locator('[data-section="models"]')).toBeVisible();
    await shot(page, "d-modell-laedt");
    const args = await page.evaluate(
      () => (window as any).__args as [string, any][],
    );
    expect(args).toContainEqual(["download_model", { modelId: cohere.id }]);
    expect(args).toContainEqual(["set_active_model", { modelId: cohere.id }]);
    expect(args).toContainEqual([
      "answer_message",
      { id: -20261210, answer: "done" },
    ]);
  });

  test("no message window while a meeting records", async ({ page }) => {
    await open(page, {
      lang: "de",
      theme: "dark",
      recording: true,
      extra: {
        pending_message: {
          id: 7,
          title: "Bitte aktualisiere Sokki.",
          text: "…",
          action_label: null,
          action_url: null,
          action_update: false,
        },
      },
    });
    await expect(page.getByRole("button", { name: "Beenden" })).toBeVisible();
    await expect(page.getByRole("alertdialog")).toBeHidden();
  });
});

/** First start, with the real setup flow (not the debug preview). */
test.describe("setup", () => {
  const none = { mic: false, acc: false, scr: false };
  const calls = (page: Page) =>
    page.evaluate(() => (window as any).__calls as string[]);
  const row = (page: Page, name: string) =>
    page
      .locator("li, div")
      .filter({ has: page.getByText(name, { exact: true }) })
      .filter({ has: page.getByRole("button") })
      .last();

  test("starts with What for, dark even when macOS is light, no Back", async ({
    page,
  }) => {
    await open(page, { lang: "en", theme: "light", setup: {}, perms: none });
    await expect(
      page.getByRole("heading", { name: "What will you use Sokki for?" }),
    ).toBeVisible();
    await expect(page.getByRole("button", { name: "Back" })).toHaveCount(0);
    const bg = await page.evaluate(() =>
      getComputedStyle(document.documentElement)
        .getPropertyValue("--color-background")
        .trim()
        .toLowerCase(),
    );
    expect(bg).toBe("#17181b");
    await shot(page, "setup-1-purpose-light-mac");
  });

  test("Dictation only: two permissions, each button asks macOS, then on", async ({
    page,
  }) => {
    await open(page, { lang: "en", theme: "dark", setup: {}, perms: none });
    await page.getByRole("button", { name: /^Meetings/ }).click();
    await page.getByRole("button", { name: "Continue" }).click();
    await expect(
      page.getByRole("heading", { name: "Two permissions, then you're set" }),
    ).toBeVisible();
    await expect(page.getByText("System sound", { exact: true })).toHaveCount(
      0,
    );
    await expect(page.getByText("Screen", { exact: true })).toHaveCount(0);
    await page.getByRole("button", { name: "Allow" }).first().click();
    await expect
      .poll(() => calls(page))
      .toContain("plugin:macos-permissions|request_microphone_permission");
    await expect(page.getByText("Allowed").first()).toBeVisible({
      timeout: 5000,
    });
    await page.getByRole("button", { name: "Allow" }).first().click();
    await expect
      .poll(() => calls(page))
      .toContain("plugin:macos-permissions|request_accessibility_permission");
    await expect(page.getByText("Allowed")).toHaveCount(2, { timeout: 5000 });
    await shot(page, "setup-2-dictation-allowed");
    await page.getByRole("button", { name: "Continue" }).click();
    await expect(
      page.getByRole("heading", { name: "Two permissions, then you're set" }),
    ).toHaveCount(0);
    // Dictation needs no Screen: the check stops once both are allowed.
    const n = (await calls(page)).filter(
      (c) => c === "screen_permission",
    ).length;
    await page.waitForTimeout(2500);
    const m = (await calls(page)).filter(
      (c) => c === "screen_permission",
    ).length;
    expect(m - n).toBe(0);
  });

  test("Meetings only: microphone and system sound, then Screen Recording, optional", async ({
    page,
  }) => {
    await open(page, { lang: "en", theme: "dark", setup: {}, perms: none });
    await page.getByRole("button", { name: /^Dictation/ }).click();
    await page.getByRole("button", { name: /^Fix typos/ }).click();
    await page.getByRole("button", { name: "Continue" }).click();
    await expect(
      page.getByRole("heading", { name: "Two permissions, then you're set" }),
    ).toBeVisible();
    await expect(page.getByText("Accessibility", { exact: true })).toHaveCount(
      0,
    );
    for (const [i, cmd] of [
      "plugin:macos-permissions|request_microphone_permission",
      "request_system_audio_permission",
    ].entries()) {
      await page.getByRole("button", { name: "Allow" }).first().click();
      await expect.poll(() => calls(page)).toContain(cmd);
      // System sound says "Asked": macOS can't tell whether it was allowed.
      await expect(page.getByText(/^(Allowed|Asked)$/)).toHaveCount(i + 1, {
        timeout: 5000,
      });
    }
    // Screen Recording is optional: Continue works without it, and showing
    // the row counts as offered (no launch asks again; Robin 8.12.2026).
    await expect(page.getByRole("button", { name: "Continue" })).toBeEnabled();
    expect(await calls(page)).toContain("screen_permission_offered");
    expect(await calls(page)).not.toContain("request_screen_permission");
    const screenRow = page
      .locator("div.grid")
      .filter({ hasText: /^Screen recordingOptional/ });
    await expect(screenRow.getByText("Optional")).toBeVisible();
    await shot(page, "setup-2-meetings-screen");
    await screenRow.getByRole("button", { name: "Allow" }).click();
    await expect.poll(() => calls(page)).toContain("request_screen_permission");
    await expect(page.getByText(/^(Allowed|Asked)$/)).toHaveCount(3, {
      timeout: 5000,
    });
    const saved = await page.evaluate(() =>
      JSON.parse(localStorage.getItem("sokki.onboarding") ?? "null"),
    );
    expect(saved.uses).toEqual({
      dictation: false,
      meetings: true,
      autocorrect: false,
      // Workflows start unpicked: a coding CLI is an opt-in (3.12.2026).
      workflows: false,
    });
    await expect(page.getByRole("button", { name: "Continue" })).toBeEnabled();
    await shot(page, "setup-2-meetings-allowed");
  });

  test("after macOS reopens Sokki, setup is back on Permissions, all allowed", async ({
    page,
  }) => {
    await open(page, {
      lang: "en",
      theme: "dark",
      setup: {
        saved: {
          step: "permissions",
          uses: {
            dictation: false,
            meetings: true,
            autocorrect: false,
            workflows: false,
          },
          systemSoundAsked: true,
          welcomeBack: true,
        },
      },
      perms: { mic: true, acc: false, scr: false },
    });
    await expect(
      page.getByRole("heading", { name: "Two permissions, then you're set" }),
    ).toBeVisible();
    await expect(page.getByText(/^(Allowed|Asked)$/)).toHaveCount(2);
    await expect(page.getByRole("button", { name: "Continue" })).toBeEnabled();
    // Screen Recording, optional, still offered.
    await expect(page.getByText(/^Screen recording/)).toBeVisible();
    await shot(page, "setup-2-welcome-back");
  });

  test("with Dictation, setup ends with the practice and your shortcut", async ({
    page,
  }) => {
    await open(page, {
      lang: "en",
      theme: "dark",
      setup: {
        saved: { step: "try", uses: { dictation: true, meetings: true } },
      },
    });
    await expect(
      page.getByRole("heading", { name: "Give it a try!" }),
    ).toBeVisible();
    await expect(page.getByText(/^Hold/)).toBeVisible();
    await shot(page, "setup-5-try");
    await page.getByRole("button", { name: "Skip" }).click();
    await expect(
      page.getByRole("heading", { name: "You're all set" }),
    ).toBeVisible({ timeout: 5000 });
    await shot(page, "setup-6-all-set");
    await page.getByRole("button", { name: "Done" }).click();
    await expect.poll(() => calls(page)).toContain("complete_onboarding");
  });
});

/** The small window when a call starts or ends (meeting/prompt.rs), at its
 * real size. */
test.describe("call window", () => {
  const answers = (page: Page) =>
    page.evaluate(() =>
      ((window as any).__args as [string, any][])
        .filter(([c]) => c === "meeting_prompt_answer")
        .map(([, a]) => a.answer),
    );

  // One row like the reminder (docs/design/meeting-events.md, D1–D4,
  // Robin's picks 2026-11-30), in the clear window Rust opens (488 × 108).
  const CALL =
    "/src/meeting-prompt/index.html?kind=started&screen=1&secs=45&key=option%2Bm&app=Zoom";
  for (const lang of ["en", "de"] as const)
    test(`call started: one row with Sokki, the key and the screen half (${lang})`, async ({
      page,
    }) => {
      await open(page, { lang, theme: "dark", path: CALL });
      await page.setViewportSize({ width: 488, height: 108 });
      const row = page.getByRole("dialog");
      await expect(row).toBeVisible();
      // Who asks: the mark and "Sokki" over the title (D2).
      await expect(page.locator(".row-by")).toHaveText("Sokki");
      await expect(page.locator("#prompt-title")).toHaveText("Call in Zoom");
      // The meeting key in the primary button (D4).
      const record = page.getByRole("button", {
        name: lang === "en" ? "Record ⌥M" : "Aufnehmen ⌥M",
      });
      await expect(record).toBeVisible();
      await expect(record.locator("kbd")).toHaveText("⌥M");
      const size = await page.evaluate(() => {
        const t = document.querySelector<HTMLElement>("#prompt-title")!;
        return {
          w: document.documentElement.scrollWidth,
          h: document.documentElement.scrollHeight,
          cut: t.scrollWidth > t.clientWidth,
        };
      });
      expect(size.w).toBeLessThanOrEqual(488);
      expect(size.h).toBeLessThanOrEqual(108);
      expect(size.cut).toBe(false);
      // The X ("Not now") only with the mouse on the row.
      const notNow = page.getByRole("button", {
        name: lang === "en" ? "Not now" : "Nicht jetzt",
      });
      await expect(notNow).toBeHidden();
      await shot(page, `prompt-started-${lang}`);
      await row.hover();
      await expect(notNow).toBeVisible();
      await shot(page, `prompt-started-hover-${lang}`);
      await page
        .getByRole("button", {
          name:
            lang === "en"
              ? "Record sound and screen with Sokki"
              : "Ton und Bildschirm mit Sokki aufnehmen",
        })
        .click();
      await expect.poll(() => answers(page)).toEqual(["record_screen"]);
    });

  test("call started: Record, Not now (the X) and the gear", async ({
    page,
  }) => {
    await open(page, { lang: "en", theme: "dark", path: CALL });
    await page.getByRole("button", { name: "Record ⌥M" }).click();
    await page.getByRole("dialog").hover();
    await page.getByRole("button", { name: "Not now" }).click();
    await page.locator(".reminder-gear").click();
    await expect
      .poll(() => answers(page))
      .toEqual(["record", "not_now", "settings"]);
  });

  test("call started: the bar drains and stands still under the mouse", async ({
    page,
  }) => {
    await open(page, {
      lang: "en",
      theme: "dark",
      path: CALL.replace("secs=45", "secs=3"),
    });
    const bar = page.locator(".countdown-bar");
    const width = () => bar.evaluate((e) => e.getBoundingClientRect().width);
    const full = await width();
    // The app reports the mouse (a window that isn't key gets no hover).
    await page.evaluate(() =>
      (window as any).__emit?.("meeting-prompt-hover", true),
    );
    await page.getByRole("dialog").hover();
    // the bar settles on the exact time left within a frame of the hold
    await page.waitForTimeout(150);
    const held = await width();
    await page.waitForTimeout(800);
    expect(Math.abs((await width()) - held)).toBeLessThan(2);
    await page.mouse.move(0, 100);
    await page.evaluate(() =>
      (window as any).__emit?.("meeting-prompt-hover", false),
    );
    await page.waitForTimeout(800);
    expect(await width()).toBeLessThan(held - 20);
    expect(held).toBeLessThanOrEqual(full);
  });

  // The call-ended card has its own spec: tests/call-ended.spec.ts.

  for (const lang of ["en", "de"] as const)
    test(`started by itself: one line, X with the mouse, switch off (${lang})`, async ({
      page,
    }) => {
      await open(page, {
        lang,
        theme: "dark",
        path: "/src/meeting-prompt/index.html?kind=auto&app=",
      });
      // The clear window Rust opens for it (380 × 92).
      await page.setViewportSize({ width: 380, height: 92 });
      const card = page.getByRole("dialog");
      await expect(card).toHaveText(
        lang === "en"
          ? /Recording on its own.*Auto start/
          : /Von selbst aufgenommen.*Auto-Start/,
      );
      const size = await page.evaluate(() => ({
        w: document.documentElement.scrollWidth,
        h: document.documentElement.scrollHeight,
      }));
      expect(size.w).toBeLessThanOrEqual(380);
      expect(size.h).toBeLessThanOrEqual(92);
      const cut = await page.evaluate(() => {
        const t = document.querySelector(".auto-title") as HTMLElement;
        return t.scrollWidth > t.clientWidth;
      });
      expect(cut).toBe(false);
      const close = page.getByRole("button", {
        name: lang === "en" ? "Close" : "Schließen",
      });
      // Like a macOS notification: the X only with the mouse on the card.
      await expect(close).toBeHidden();
      await shot(page, `prompt-auto-${lang}`);
      const sw = page.getByRole("switch");
      await sw.hover();
      await expect(close).toBeVisible();
      for (const el of [sw, close])
        expect(await el.evaluate((e) => getComputedStyle(e).cursor)).toBe(
          "pointer",
        );
      await shot(page, `prompt-auto-hover-${lang}`);
      await sw.click();
      await expect(sw).toHaveAttribute("aria-checked", "false");
      await shot(page, `prompt-auto-off-${lang}`);
      // The answer comes a moment later, so the switch is seen going off.
      await expect.poll(() => answers(page)).toEqual(["off"]);
      await close.click();
      await expect.poll(() => answers(page)).toEqual(["off", "close"]);
    });
});
