import { test, expect } from "@playwright/test";
import { open } from "./fake-app";

/**
 * Dictations cleaned with the person's own Claude Code (Robin, 3.12.2026:
 * "aufbereiten möglich wenn man CLI hinterlegt"): a switch under "Diktate
 * aufräumen" in Settings › Diktat, only while Claude Code is on this Mac,
 * signed in. A browser with a fake app; nothing starts Sokki or a CLI.
 */

const SHOTS = process.env.SHOT_DIR ?? "test-results/dictation-cleanup-claude";
const CLAUDE = {
  provider: "claude_cli",
  path: "/opt/homebrew/bin/claude",
  logged_in: true,
};

const calls = (page: import("@playwright/test").Page, cmd: string) =>
  page.evaluate(
    (c) => (window as any).__args.filter((x: any) => x[0] === c),
    cmd,
  );

test("with Claude Code signed in, the switch shows and turns it on", async ({
  page,
}) => {
  await open(page, {
    lang: "de",
    theme: "dark",
    section: "settings",
    extra: { find_llm_clis: [CLAUDE] },
  });
  const row = page.getByText("Mit Claude aufräumen");
  await expect(row).toBeVisible();
  await expect(page.getByText(/geht dafür an Anthropic/)).toBeVisible();
  await row.scrollIntoViewIfNeeded();
  await page.screenshot({ path: `${SHOTS}/settings-de.png` });
  await page
    .getByRole("checkbox", { name: "Mit Claude aufräumen" })
    .click({ force: true });
  const saved = await calls(page, "change_dictation_cleanup_cli_setting");
  expect(saved.at(-1)[1]).toEqual({ enabled: true });
});

test("without Claude Code, or signed out, there is no switch", async ({
  page,
}) => {
  await open(page, {
    lang: "de",
    theme: "dark",
    section: "settings",
    extra: { find_llm_clis: [{ ...CLAUDE, logged_in: false }] },
  });
  await expect(page.getByText("Diktate aufräumen")).toBeVisible();
  await expect(page.getByText("Mit Claude aufräumen")).toHaveCount(0);
});

test("Intel Mac: no built-in model, so a failed Claude pastes the dictation as it is", async ({
  page,
}) => {
  await open(page, {
    lang: "de",
    theme: "dark",
    section: "settings",
    extra: {
      find_llm_clis: [CLAUDE],
      summary_model_setup: {
        memory_bytes: 16 * 2 ** 30,
        builtin: "unavailable",
        download: null,
      },
    },
  });
  const row = page.getByText("Mit Claude aufräumen");
  await expect(row).toBeVisible();
  await expect(page.getByText(/so wie es ist/)).toBeVisible();
  await expect(page.getByText(/räumt dieser Mac auf/)).toHaveCount(0);
  await row.scrollIntoViewIfNeeded();
  await page.screenshot({ path: `${SHOTS}/settings-intel-de.png` });
});

const COPILOT = {
  provider: "copilot_cli",
  path: "/opt/homebrew/bin/copilot",
  logged_in: true,
};

test("with GitHub Copilot signed in, the switch shows GitHub privacy notice and turns it on", async ({
  page,
}) => {
  await open(page, {
    lang: "de",
    theme: "dark",
    section: "settings",
    extra: { find_llm_clis: [COPILOT] },
  });
  const row = page.getByText("Mit GitHub Copilot aufräumen");
  await expect(row).toBeVisible();
  await expect(page.getByText(/geht dafür an GitHub/)).toBeVisible();
  await row.scrollIntoViewIfNeeded();
  await page.screenshot({ path: `${SHOTS}/settings-copilot-de.png` });
  await page
    .getByRole("checkbox", { name: "Mit GitHub Copilot aufräumen" })
    .click({ force: true });
  const saved = await calls(page, "change_dictation_cleanup_cli_setting");
  expect(saved.at(-1)[1]).toEqual({ enabled: true });
});

test("with both Claude Code and GitHub Copilot signed in, the provider selector switches copy and persists", async ({
  page,
}) => {
  await open(page, {
    lang: "en",
    theme: "dark",
    section: "settings",
    extra: { find_llm_clis: [CLAUDE, COPILOT] },
  });
  const picker = page.getByLabel("CLI for dictation cleanup");
  await expect(picker).toBeVisible();
  await expect(picker).toHaveValue("claude_cli");
  await expect(page.getByText(/goes to Anthropic/)).toBeVisible();
  await picker.selectOption("copilot_cli");
  await expect(page.getByText("Clean up with GitHub Copilot")).toBeVisible();
  await expect(page.getByText(/goes to GitHub/)).toBeVisible();
  const saved = await calls(
    page,
    "change_dictation_cleanup_cli_provider_setting",
  );
  expect(saved.at(-1)[1]).toEqual({ provider: "copilot_cli" });
  await picker.scrollIntoViewIfNeeded();
  await page.screenshot({ path: `${SHOTS}/settings-both-en.png` });
});

test("when Claude is installed but signed out and Copilot is signed in, enabling pins copilot_cli and existing Claude opt-in stays on Claude", async ({
  page,
}) => {
  // Case 1: off, Claude signed out, Copilot signed in -> shows GitHub and persists copilot_cli when turned on.
  await open(page, {
    lang: "en",
    theme: "dark",
    section: "settings",
    extra: {
      find_llm_clis: [{ ...CLAUDE, logged_in: false }, COPILOT],
    },
  });
  await expect(page.getByText("Clean up with GitHub Copilot")).toBeVisible();
  await expect(page.getByText(/goes to GitHub/)).toBeVisible();
  await page
    .getByRole("checkbox", { name: "Clean up with GitHub Copilot" })
    .click({ force: true });
  const providerSaved = await calls(
    page,
    "change_dictation_cleanup_cli_provider_setting",
  );
  expect(providerSaved.at(-1)[1]).toEqual({ provider: "copilot_cli" });
  const enabledSaved = await calls(
    page,
    "change_dictation_cleanup_cli_setting",
  );
  expect(enabledSaved.at(-1)[1]).toEqual({ enabled: true });

  // Case 2: already enabled on claude_cli while Claude is signed out -> stays on Claude instead of flipping to GitHub.
  await open(page, {
    lang: "en",
    theme: "dark",
    section: "settings",
    appSettings: {
      dictation_cleanup_cli: true,
      dictation_cleanup_cli_provider: "claude_cli",
    },
    extra: {
      find_llm_clis: [{ ...CLAUDE, logged_in: false }, COPILOT],
    },
  });
  const picker = page.getByLabel("CLI for dictation cleanup");
  await expect(picker).toBeVisible();
  await expect(picker).toHaveValue("claude_cli");
  await expect(page.getByText("Clean up with Claude")).toBeVisible();
  await expect(page.getByText(/goes to Anthropic/)).toBeVisible();

  // Case 3: provider save fails -> toggle must abort and NOT persist dictation_cleanup_cli=true.
  await open(page, {
    lang: "en",
    theme: "dark",
    section: "settings",
    extra: {
      find_llm_clis: [{ ...CLAUDE, logged_in: false }, COPILOT],
      change_dictation_cleanup_cli_provider_setting: {
        __throw: "failed to write provider",
      },
    },
  });
  await expect(page.getByText("Clean up with GitHub Copilot")).toBeVisible();
  const toggle = page.getByRole("checkbox", {
    name: "Clean up with GitHub Copilot",
  });
  await toggle.click({ force: true });
  await expect(toggle).not.toBeChecked();
  const enabledAfterFail = await calls(
    page,
    "change_dictation_cleanup_cli_setting",
  );
  expect(enabledAfterFail).toHaveLength(0);

  // Case 4: already enabled on claude_cli, Claude is uninstalled, only Copilot is installed ->
  // shows Claude as unavailable (not Copilot as enabled), keeps selector visible to explicitly switch.
  await open(page, {
    lang: "en",
    theme: "dark",
    section: "settings",
    appSettings: {
      dictation_cleanup_cli: true,
      dictation_cleanup_cli_provider: "claude_cli",
    },
    extra: {
      find_llm_clis: [COPILOT],
    },
  });
  const missingPicker = page.getByLabel("CLI for dictation cleanup");
  await expect(missingPicker).toBeVisible();
  await expect(missingPicker).toHaveValue("claude_cli");
  await expect(page.getByText("Clean up with Claude")).toBeVisible();
  await expect(
    page.getByText(/Claude Code is not installed on this Mac/),
  ).toBeVisible();
  await missingPicker.selectOption("copilot_cli");
  await expect(page.getByText("Clean up with GitHub Copilot")).toBeVisible();
  await expect(page.getByText(/goes to GitHub/)).toBeVisible();
  const switchedProvider = await calls(
    page,
    "change_dictation_cleanup_cli_provider_setting",
  );
  expect(switchedProvider.at(-1)[1]).toEqual({ provider: "copilot_cli" });

  // Case 5: while CLI discovery is still loading (`found === null`), do not flash
  // the unavailable / not-installed state for an enabled pinned provider.
  await open(page, {
    lang: "en",
    theme: "dark",
    section: "settings",
    appSettings: {
      dictation_cleanup_cli: true,
      dictation_cleanup_cli_provider: "copilot_cli",
    },
    extra: {
      find_llm_clis: { __pending: true },
    },
  });
  await expect(page.getByText("Clean up dictations")).toBeVisible();
  await expect(page.getByText(/is not installed on this Mac/)).toHaveCount(0);
  await expect(page.getByLabel("CLI for dictation cleanup")).toHaveCount(0);
});

test("useFoundClis ignores stale find_llm_clis responses after refreshKey changes", async ({
  page,
}) => {
  // Simulate an older find_llm_clis IPC call resolving AFTER a newer one
  // triggered by changing `meetings.cli_path` (which updates `refreshKey`).
  await page.addInitScript(() => {
    const g = window as unknown as {
      __deferredFinds?: Array<(value: unknown) => void>;
      __customCliPath?: string;
      __origInvoke?: (cmd: string, args?: unknown) => Promise<unknown>;
    };
    g.__deferredFinds = [];
    g.__customCliPath = "";
    const installWrap = () => {
      const ti = (
        window as unknown as {
          __TAURI_INTERNALS__?: {
            invoke: (cmd: string, args?: unknown) => Promise<unknown>;
          };
        }
      ).__TAURI_INTERNALS__;
      if (!ti || g.__origInvoke) return;
      g.__origInvoke = ti.invoke;
      ti.invoke = async (cmd: string, args?: unknown) => {
        if (cmd === "find_llm_clis") {
          return new Promise((resolve) => {
            g.__deferredFinds!.push(resolve);
          });
        }
        const res = await g.__origInvoke!(cmd, args);
        if (
          cmd === "get_app_settings" &&
          g.__customCliPath &&
          res &&
          typeof res === "object"
        ) {
          const r = res as { meetings?: Record<string, unknown> };
          return {
            ...r,
            meetings: {
              ...(r.meetings ?? {}),
              llm_provider: "copilot_cli",
              cli_path: g.__customCliPath,
            },
          };
        }
        return res;
      };
    };
    const timer = setInterval(() => {
      if (
        (window as unknown as { __TAURI_INTERNALS__?: unknown })
          .__TAURI_INTERNALS__
      ) {
        installWrap();
        clearInterval(timer);
      }
    }, 1);
  });

  await open(page, {
    lang: "en",
    theme: "dark",
    section: "settings",
    appSettings: {
      dictation_cleanup_cli: true,
      dictation_cleanup_cli_provider: "copilot_cli",
    },
    extra: {
      find_llm_clis: [COPILOT],
    },
  });

  // Wait for initial Settings mount discovery scans to be in flight.
  await expect(page.getByText("Clean up dictations")).toBeVisible();
  await expect
    .poll(() =>
      page.evaluate(
        () =>
          (window as unknown as { __deferredFinds?: unknown[] }).__deferredFinds
            ?.length ?? 0,
      ),
    )
    .toBeGreaterThanOrEqual(1);
  const initialCount = await page.evaluate(
    () =>
      (window as unknown as { __deferredFinds: unknown[] }).__deferredFinds
        .length,
  );

  // Update `meetings.cli_path` and emit `settings-changed`, bumping
  // `DictationCleanupCli`'s `refreshKey` while the earlier scan is still
  // pending.
  await page.evaluate(() => {
    const w = window as unknown as {
      __customCliPath: string;
      __emit: (event: string, payload: unknown) => void;
    };
    w.__customCliPath = "/custom/bin/copilot";
    w.__emit("settings-changed", { setting: "meetings" });
  });

  await expect
    .poll(() =>
      page.evaluate(
        () =>
          (window as unknown as { __deferredFinds?: unknown[] }).__deferredFinds
            ?.length ?? 0,
      ),
    )
    .toBeGreaterThan(initialCount);

  // Resolve the NEWER scan (triggered by refreshKey) first with Copilot
  // installed, then resolve every OLDER scan last with [] (uninstalled).
  // The stale [] response must be ignored so the UI stays on Copilot.
  await page.evaluate(
    ({ copilot, count }) => {
      const list = (
        window as unknown as {
          __deferredFinds: Array<(value: unknown) => void>;
        }
      ).__deferredFinds;
      for (let i = count; i < list.length; i++) {
        list[i]([copilot]);
      }
      for (let i = 0; i < count; i++) {
        list[i]([]);
      }
    },
    { copilot: COPILOT, count: initialCount },
  );

  await expect(page.getByText("Clean up with GitHub Copilot")).toBeVisible();
  await expect(page.getByText(/goes to GitHub/)).toBeVisible();
  await expect(page.getByText(/is not installed on this Mac/)).toHaveCount(0);
});

test("trims surrounding whitespace in dictation_cleanup_cli_provider", async ({
  page,
}) => {
  await open(page, {
    lang: "en",
    theme: "dark",
    section: "settings",
    appSettings: {
      dictation_cleanup_cli: true,
      dictation_cleanup_cli_provider: " copilot_cli ",
      meetings: { llm_provider: "claude_cli" },
    },
    extra: {
      find_llm_clis: [CLAUDE, COPILOT],
    },
  });

  await expect(page.getByText("Clean up with GitHub Copilot")).toBeVisible();
  await expect(page.getByText(/goes to GitHub/)).toBeVisible();
  await expect(page.getByLabel("CLI for dictation cleanup")).toHaveValue(
    "copilot_cli",
  );
});
