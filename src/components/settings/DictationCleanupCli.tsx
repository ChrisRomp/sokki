import React from "react";
import { useTranslation } from "react-i18next";
import { SettingContainer } from "../ui/SettingContainer";
import { Switch } from "../ui/Switch";
import { useSettings } from "../../hooks/useSettings";
import { useFoundClis } from "./models/CliModels";
import { useNoBuiltinModel } from "../../hooks/useSummaryModel";

interface DictationCleanupCliProps {
  descriptionMode?: "inline" | "tooltip";
  grouped?: boolean;
}

/** Cleans dictations with the person's own Claude Code or GitHub Copilot CLI
 * instead of the built-in model (`dictation_cleanup_cli`, Robin 3.12.2026:
 * "aufbereiten möglich wenn man CLI hinterlegt"). Shown only while the cleanup
 * is on and at least one supported CLI is on this Mac, signed in. */
export const DictationCleanupCli: React.FC<DictationCleanupCliProps> =
  React.memo(({ descriptionMode = "inline", grouped = false }) => {
    const { t } = useTranslation();
    const { getSetting, updateSetting, isUpdating } = useSettings();
    const meetingsSettings = getSetting("meetings");
    const meetingsProvider = (meetingsSettings?.llm_provider ?? "").trim();
    const meetingsCliPath = (meetingsSettings?.cli_path ?? "").trim();
    const { found } = useFoundClis(
      true,
      meetingsCliPath ? `${meetingsProvider}|${meetingsCliPath}` : "",
    );
    // No built-in model (Intel Macs): nothing cleans when the CLI fails.
    const none = useNoBuiltinModel() === true;
    const cleanup = getSetting("dictation_cleanup_enabled") ?? true;
    const enabled = getSetting("dictation_cleanup_cli") ?? false;
    const claude = found?.find((c) => c.provider === "claude_cli");
    const copilot = found?.find((c) => c.provider === "copilot_cli");
    const signedIn = [claude, copilot].filter((c): c is NonNullable<typeof c> =>
      Boolean(c && c.logged_in !== false),
    );
    const installed = [claude, copilot].filter(
      (c): c is NonNullable<typeof c> => Boolean(c),
    );
    const rawProvider = (
      getSetting("dictation_cleanup_cli_provider") ?? ""
    ).trim();
    const explicitProvider =
      rawProvider === "claude_cli" || rawProvider === "copilot_cli"
        ? rawProvider
        : null;
    const pinnedMissing =
      found !== null &&
      enabled &&
      explicitProvider !== null &&
      !installed.some((c) => c.provider === explicitProvider);
    // Signed out: offered again once signed in (Modelle › Sprachmodell
    // shows the sign-in). Kept while on, so it can be turned off or switched
    // explicitly without silently flipping to another installed provider.
    // When an explicitly pinned CLI was uninstalled while enabled, keep showing
    // that pinned provider as unavailable and let the user explicitly switch.
    const choices = enabled ? installed : signedIn;
    if (!cleanup || (choices.length === 0 && !pinnedMissing)) {
      return null;
    }
    const preferredOrder =
      meetingsProvider === "copilot_cli"
        ? (["copilot_cli", "claude_cli"] as const)
        : (["claude_cli", "copilot_cli"] as const);
    const activeProvider = pinnedMissing
      ? explicitProvider
      : explicitProvider !== null
        ? choices.some((c) => c.provider === explicitProvider)
          ? explicitProvider
          : choices[0].provider
        : (preferredOrder.find((p) => choices.some((c) => c.provider === p)) ??
          choices[0].provider);
    const providerName = (provider: string) =>
      provider === "copilot_cli" ? "GitHub Copilot" : "Claude Code";
    const selectOptions = pinnedMissing
      ? [
          { provider: explicitProvider, unavailable: true },
          ...choices.map((c) => ({ provider: c.provider, unavailable: false })),
        ]
      : choices.map((c) => ({ provider: c.provider, unavailable: false }));
    const isCopilot = activeProvider === "copilot_cli";
    const label = t(
      isCopilot
        ? "sokki.settings.cleanupCopilot"
        : "sokki.settings.cleanupClaude",
    );
    const description = pinnedMissing
      ? t(
          none
            ? "sokki.settings.cleanupCliUnavailableDescriptionNone"
            : "sokki.settings.cleanupCliUnavailableDescription",
          { provider: providerName(activeProvider) },
        )
      : t(
          isCopilot
            ? none
              ? "sokki.settings.cleanupCopilotDescriptionNone"
              : "sokki.settings.cleanupCopilotDescription"
            : none
              ? "sokki.settings.cleanupClaudeDescriptionNone"
              : "sokki.settings.cleanupClaudeDescription",
        );
    return (
      <SettingContainer
        title={label}
        description={description}
        descriptionMode={descriptionMode}
        grouped={grouped}
      >
        <div className="flex items-center gap-2">
          {selectOptions.length > 1 && (
            <select
              aria-label={t("sokki.settings.cleanupCliProvider")}
              className="h-7 rounded-md bg-wash text-[12px] px-2 cursor-pointer"
              value={activeProvider}
              disabled={isUpdating("dictation_cleanup_cli_provider")}
              onChange={(e) =>
                updateSetting("dictation_cleanup_cli_provider", e.target.value)
              }
            >
              {selectOptions.map((c) => (
                <option key={c.provider} value={c.provider}>
                  {c.unavailable
                    ? t("sokki.settings.cleanupCliUnavailableOption", {
                        provider: providerName(c.provider),
                      })
                    : providerName(c.provider)}
                </option>
              ))}
            </select>
          )}
          <Switch
            checked={enabled}
            onChange={async (next) => {
              if (next && rawProvider !== activeProvider) {
                const ok = await updateSetting(
                  "dictation_cleanup_cli_provider",
                  activeProvider,
                );
                if (!ok) {
                  return;
                }
              }
              await updateSetting("dictation_cleanup_cli", next);
            }}
            disabled={
              isUpdating("dictation_cleanup_cli") ||
              isUpdating("dictation_cleanup_cli_provider")
            }
            ariaLabel={label}
          />
        </div>
      </SettingContainer>
    );
  });
