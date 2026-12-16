import { test, expect, type Page } from "@playwright/test";
import { open, type Scenario } from "./fake-app";

/**
 * The person's own Claude Code or Codex as the language model (Robin,
 * 30.11.2026: version A in Models › Language model, version D in setup).
 * A browser with a fake app behind it; nothing starts Sokki or a CLI.
 * Screenshots land in test-results/cli-llm/ (or $SHOT_DIR).
 */

const SHOTS = process.env.SHOT_DIR ?? "test-results/cli-llm";

const CLAUDE = {
  provider: "claude_cli",
  path: "/opt/homebrew/bin/claude",
  logged_in: true,
};
const CODEX = {
  provider: "codex_cli",
  path: "/opt/homebrew/bin/codex",
  logged_in: true,
};
const COPILOT = {
  provider: "copilot_cli",
  path: "/opt/homebrew/bin/copilot",
  logged_in: true,
};

async function languageTab(page: Page, s: Partial<Scenario>) {
  await open(page, { lang: "de", theme: "dark", section: "models", ...s });
  await page.getByRole("tab", { name: "Sprachmodell" }).click();
}

const calls = (page: Page, cmd: string) =>
  page.evaluate(
    (c) => (window as any).__args.filter((x: any) => x[0] === c),
    cmd,
  );

test("every account model with its score; nothing changes before the consent", async ({
  page,
}) => {
  await languageTab(page, {
    meetingSettings: { summary_enabled: true, llm_provider: "builtin" },
    extra: { find_llm_clis: [CLAUDE, CODEX] },
  });
  const rows = page.locator("[data-note-models] b");
  await expect(rows).toHaveText([
    "Claude Sonnet 5.5",
    "GPT-6 Luna",
    "Copilot Fusion (Auto)",
    "Gemma 4 E4B",
    "Qwen 3.5 9B",
  ]);
  await expect(page.locator("[data-note-score]")).toHaveText([
    "4,9/5",
    "3,7/5",
    "wird gemessen",
    "2,4/5",
    "1,7/5",
  ]);
  // Local and free at a glance; the signed-in subscriptions marked.
  await expect(
    page.locator('[data-note-model="builtin|gemma-4-e4b"] [data-mark]'),
  ).toHaveText(["Lokal", "Kostenlos"]);
  await expect(
    page.locator('[data-note-model="codex_cli|"] [data-mark]'),
  ).toHaveText(["Kostenlos", "Dein Abo"]);
  await expect(
    page.locator('[data-note-model="claude_cli|sonnet"]'),
  ).toContainText("Claude Proab 20 $ / Monat");
  await expect(page.locator('[data-note-model="codex_cli|"]')).toContainText(
    "ChatGPT Free0 $, nur Konto",
  );
  // Ollama, API keys and "off" fold away.
  await expect(page.getByText("Gemma 4 E4B via Ollama")).toBeHidden();
  await page.screenshot({ path: `${SHOTS}/a-gefunden.png` });

  await page.getByText("Claude Sonnet 5.5", { exact: true }).click();
  await expect(
    page.getByText("Deine Transkripte gehen dann an Anthropic"),
  ).toBeVisible();
  expect(await calls(page, "set_meeting_settings")).toHaveLength(0);
  await page.screenshot({ path: `${SHOTS}/a-zustimmung.png` });

  await page.getByRole("button", { name: /Claude Sonnet 5\.5 nutzen/ }).click();
  const saved = await calls(page, "set_meeting_settings");
  expect(saved.at(-1)[1].settings).toMatchObject({
    llm_provider: "claude_cli",
    // Sonnet is Claude's default model (empty: the default).
    cli_model: "",
    summary_enabled: true,
  });

  await page.locator("[data-note-models-more]").click();
  await expect(page.getByText("Gemma 4 E4B via Ollama")).toBeVisible();
});

test("Esc closes the consent without switching", async ({ page }) => {
  await languageTab(page, {
    meetingSettings: { summary_enabled: true, llm_provider: "builtin" },
    extra: { find_llm_clis: [CLAUDE] },
  });
  await page.getByText("Claude Sonnet 5.5", { exact: true }).click();
  await page.keyboard.press("Escape");
  await expect(
    page.getByText("Deine Transkripte gehen dann an Anthropic"),
  ).toBeHidden();
  expect(await calls(page, "set_meeting_settings")).toHaveLength(0);
});

test("not installed: one click installs Codex, signs in and uses GPT-6 Luna", async ({
  page,
}) => {
  await languageTab(page, {
    meetingSettings: { summary_enabled: true, llm_provider: "builtin" },
    clis: [],
  });
  await page.getByText("GPT-6 Luna", { exact: true }).click();
  await expect(
    page.getByText(
      "Sokki installiert Codex und öffnet die Anmeldung im Browser.",
    ),
  ).toBeVisible();
  await page.getByRole("button", { name: /Einrichten und nutzen/ }).click();
  // At once, before the backend answers.
  await expect(page.locator("[data-account-setup]")).toBeVisible();
  await expect(
    page.getByText("Melde dich im Browser mit deinem ChatGPT-Konto an."),
  ).toBeVisible();
  await expect(page.getByRole("button", { name: "Link öffnen" })).toBeVisible();
  await page.screenshot({ path: `${SHOTS}/a-einrichten.png` });
  const setUp = await calls(page, "set_up_llm_cli");
  expect(setUp.at(-1)[1]).toMatchObject({
    provider: "codex_cli",
    useModel: "",
  });
  await expect(page.locator("[data-account-setup]")).toBeHidden();
  await expect(
    page.locator('[data-note-model="codex_cli|"] [data-mark="yours"]'),
  ).toHaveText("Dein Abo");
});

test("a failed set-up says so and can try again", async ({ page }) => {
  await languageTab(page, {
    meetingSettings: { summary_enabled: true, llm_provider: "builtin" },
    clis: [],
  });
  await page.evaluate(() => ((window as any).__setUpFails = true));
  await page.getByText("GPT-6 Luna", { exact: true }).click();
  await page.getByRole("button", { name: /Einrichten und nutzen/ }).click();
  await expect(
    page.getByText("Codex ließ sich nicht einrichten."),
  ).toBeVisible();
  await page.evaluate(() => ((window as any).__setUpFails = false));
  await page.getByRole("button", { name: "Erneut versuchen" }).click();
  await expect(page.locator("[data-account-setup]")).toBeHidden();
});

test("the selected account model shows what it writes", async ({ page }) => {
  await languageTab(page, {
    meetingSettings: {
      summary_enabled: true,
      llm_provider: "claude_cli",
      cli_model: "",
    },
    extra: {
      find_llm_clis: [CLAUDE, CODEX],
      meeting_llm_status: { state: "ready", detail: "opus" },
    },
  });
  await expect(
    page.getByText("Bereit. Transkripte gehen an Anthropic."),
  ).toBeVisible();
  await expect(page.getByText(/Diktate bleiben auf diesem Mac/)).toBeVisible();
  await page.screenshot({ path: `${SHOTS}/a-gewaehlt.png` });
});

test("signed out: the row says so and one click opens the sign-in", async ({
  page,
}) => {
  await languageTab(page, {
    meetingSettings: { summary_enabled: true, llm_provider: "claude_cli" },
    extra: {
      find_llm_clis: [{ ...CLAUDE, logged_in: false }],
      meeting_llm_status: { state: "logged_out", detail: "opus" },
    },
  });
  await expect(page.getByText("Abgemeldet", { exact: true })).toHaveCount(1);
  await expect(
    page.getByText(
      "Claude Code ist abgemeldet. Bis du dich anmeldest, schreibt Gemma auf diesem Mac.",
    ),
  ).toBeVisible();
  await page.screenshot({ path: `${SHOTS}/a-abgemeldet.png` });
  await page.getByRole("button", { name: "Im Terminal anmelden" }).click();
  const opened = await calls(page, "open_cli_login");
  expect(opened.at(-1)[1]).toMatchObject({ provider: "claude_cli" });
});

test("limit reached: the row says until when, and one click tries now", async ({
  page,
}) => {
  // 18:00 today on the browser's clock, whatever the time now.
  const six = new Date();
  six.setHours(18, 0, 0, 0);
  const resetsAt = Math.floor(six.getTime() / 1000);
  const time = six.toLocaleTimeString("de", {
    hour: "numeric",
    minute: "2-digit",
  });
  await languageTab(page, {
    meetingSettings: { summary_enabled: true, llm_provider: "claude_cli" },
    extra: {
      find_llm_clis: [CLAUDE],
      meeting_llm_status: { state: "limited", detail: String(resetsAt) },
      retry_cli_now: true,
    },
  });
  const line = `Claude Code hat sein Limit erreicht. Bis ${time} schreibt Gemma auf diesem Mac.`;
  await expect(page.getByText(line)).toBeVisible();
  // The notice Sokki raised when the limit was hit, with the same time.
  await page.evaluate(([e, p]) => (window as any).__emit(e, p), [
    "notices-changed",
    {
      notices: [
        {
          code: "CliLimitReached",
          level: "warning",
          source: "model",
          detail:
            "Claude Code reached its usage limit: You've hit your session limit",
          resets_at: resetsAt,
        },
      ],
      raised: {
        code: "CliLimitReached",
        level: "warning",
        source: "model",
        detail:
          "Claude Code reached its usage limit: You've hit your session limit",
        resets_at: resetsAt,
      },
    },
  ] as const);
  // .last(): the first copy is the screen reader's live region.
  await expect(page.getByText("KI-Abo-Limit erreicht").last()).toBeVisible();
  await expect(
    page
      .getByText(
        `Das Limit deines Abos ist bis ${time} aufgebraucht. Bis dahin nutzt Sokki das Modell auf dem Mac.`,
      )
      .last(),
  ).toBeVisible();
  await page.screenshot({ path: `${SHOTS}/a-limit.png` });
  await page.getByRole("button", { name: "Jetzt versuchen" }).click();
  expect(await calls(page, "retry_cli_now")).toHaveLength(1);
});

test("without a CLI every account model is still offered", async ({ page }) => {
  await languageTab(page, {
    meetingSettings: { summary_enabled: true, llm_provider: "builtin" },
    clis: [],
  });
  await expect(page.getByText("Gemma 4 E4B", { exact: true })).toBeVisible();
  await expect(page.getByText("GPT-6 Luna", { exact: true })).toBeVisible();
  await expect(page.locator('[data-mark="yours"]')).toHaveCount(0);
});

test("Intel Mac: no Gemma or Ollama, and nothing takes over when the CLI fails", async ({
  page,
}) => {
  await languageTab(page, {
    meetingSettings: { summary_enabled: false, llm_provider: "builtin" },
    extra: {
      find_llm_clis: [CLAUDE, CODEX],
      summary_model_setup: {
        memory_bytes: 16 * 2 ** 30,
        builtin: "unavailable",
        download: null,
      },
    },
  });
  await expect(page.getByText("Claude Code", { exact: true })).toBeVisible();
  await expect(page.getByText("Gemma 4 E4B", { exact: true })).toHaveCount(0);
  await expect(page.getByText(/via Ollama/)).toHaveCount(0);
  await page.getByText("Claude Code", { exact: true }).click();
  await expect(page.getByText(/sobald es wieder geht/)).toBeVisible();
  await expect(page.getByText(/Gemma/)).toHaveCount(0);
  await page.screenshot({ path: `${SHOTS}/intel-zustimmung.png` });
});

test("GitHub Copilot: consent, dynamic model selector, and no duplicate row", async ({
  page,
}) => {
  await languageTab(page, {
    meetingSettings: { summary_enabled: true, llm_provider: "builtin" },
    extra: { find_llm_clis: [COPILOT] },
  });
  await expect(
    page.locator('[data-note-model="copilot_cli|"] [data-mark]'),
  ).toHaveText(["Kostenlos", "Dein Abo"]);

  await page.getByText("Copilot Fusion (Auto)", { exact: true }).click();
  await expect(
    page.getByText("Deine Transkripte gehen dann an GitHub"),
  ).toBeVisible();
  expect(await calls(page, "set_meeting_settings")).toHaveLength(0);

  await page
    .getByRole("button", { name: /Copilot Fusion \(Auto\) nutzen/ })
    .click();
  let saved = await calls(page, "set_meeting_settings");
  expect(saved.at(-1)[1].settings).toMatchObject({
    llm_provider: "copilot_cli",
    cli_model: "",
    summary_enabled: true,
  });

  const select = page.locator("[data-copilot-model-select]");
  await expect(select).toBeVisible();
  await expect(select).toHaveValue("");
  await select.selectOption("gpt-5.4");
  saved = await calls(page, "set_meeting_settings");
  expect(saved.at(-1)[1].settings).toMatchObject({
    llm_provider: "copilot_cli",
    cli_model: "gpt-5.4",
    summary_enabled: true,
  });
  // Choosing a specific Copilot model keeps the single GitHub Copilot row.
  await expect(page.locator('[data-note-model^="copilot_cli|"]')).toHaveCount(
    1,
  );
  await select.selectOption("");
  saved = await calls(page, "set_meeting_settings");
  expect(saved.at(-1)[1].settings).toMatchObject({
    llm_provider: "copilot_cli",
    cli_model: "",
    summary_enabled: true,
  });
});

test("GitHub Copilot: single mount fetch, focus forces refresh, error keeps models with retry", async ({
  page,
}) => {
  await languageTab(page, {
    meetingSettings: {
      summary_enabled: true,
      llm_provider: "copilot_cli",
      cli_model: "gpt-5.4",
    },
    extra: { find_llm_clis: [COPILOT] },
  });
  const select = page.locator("[data-copilot-model-select]");
  await expect(select).toBeVisible();
  await expect(select.locator('option[value="gpt-5.4"]')).toHaveText("GPT-5.4");
  // Mount fetches the catalog once per CliSelected status refresh (no duplicate
  // mount effect in useCopilotModels; StrictMode may run effects twice in dev).
  const statusCalls = await calls(page, "meeting_llm_status");
  let modelCalls = await calls(page, "list_copilot_models");
  expect(modelCalls).toHaveLength(statusCalls.length);
  for (const call of modelCalls) {
    expect(call[1]).toEqual({ force: false });
  }

  // Simulate catalog failure on window focus (e.g. returning from Terminal):
  // focus calls list_copilot_models with force=true, keeps the loaded list,
  // and surfaces an error with a Recheck button.
  await page.evaluate(() => {
    (window as any).__copilotModelsError = "network timeout";
    window.dispatchEvent(new Event("focus"));
  });
  const errBanner = page.locator("[data-copilot-models-error]");
  await expect(errBanner).toBeVisible();
  await expect(select.locator('option[value="gpt-5.4"]')).toHaveText("GPT-5.4");
  await expect(select.locator('option[value="claude-sonnet-4.6"]')).toHaveText(
    "Claude Sonnet 4.6",
  );
  modelCalls = await calls(page, "list_copilot_models");
  expect(modelCalls.at(-1)[1]).toEqual({ force: true });

  // Clearing the error and clicking retry forces a refresh and clears the banner.
  await page.evaluate(() => {
    (window as any).__copilotModelsError = null;
  });
  await errBanner.getByRole("button").click();
  await expect(errBanner).toHaveCount(0);
  modelCalls = await calls(page, "list_copilot_models");
  expect(modelCalls.at(-1)[1]).toEqual({ force: true });
});
