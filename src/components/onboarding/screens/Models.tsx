import React, { useState } from "react";
import { useTranslation } from "react-i18next";
import { Mic } from "lucide-react";
import { Button } from "../../ui/Button";
import { GradeChip } from "../../shared/GradeChip";
import { OnboardingShell, ScreenHeader, ScreenMain } from "../OnboardingShell";
import { useOnboardingStore } from "../onboardingStore";
import { CLI_INFO, useFoundClis } from "../../settings/models/CliModels";
import {
  ACCOUNT_MODELS,
  Mark,
  NOTE_SCORES,
  NoteModelRow,
  ScoreBar,
} from "../../settings/models/notePaths";
import { commands } from "@/bindings";
import { useSettings } from "@/hooks/useSettings";
import {
  SUMMARY_DOWNLOAD_BYTES,
  SUMMARY_NEEDS_BYTES,
  gigabytes,
  macMemory,
  useSummaryModel,
} from "@/hooks/useSummaryModel";
import { formatModelSize } from "@/lib/utils/format";
import { Model } from "./Model";
import type { useOnboardingModels } from "../useOnboardingModels";

/** Gemma's key in NOTE_SCORES. */
const BUILTIN = "builtin|gemma-4-e4b";

type Models = ReturnType<typeof useOnboardingModels>;
/** "gemma", "later", or an account model ("claude_cli|sonnet"). */
type NotesPick = string;

interface ModelsProps {
  progress?: { index: number; count: number };
  models: Models;
  onBack?: () => void;
  /** Speech model picked (catalog id): the flow starts its download. */
  onContinue: (speechId: string) => void;
}

/** With Meetings: the speech model and who writes the meeting notes, on
 * one screen (Robin, 3.12.2026, canvas "Einrichtung-Kurz-A"). Gemma stays
 * picked as before; the person's own Claude Code or Codex sits beside it
 * as an equal tile, and picking it says where the transcripts go. Dictation
 * alone keeps the speech model screen (Model). */
export const ModelsStep: React.FC<ModelsProps> = ({
  progress,
  models,
  onBack,
  onContinue,
}) => {
  const { t, i18n } = useTranslation();
  const lang = i18n.language;
  const { modelId, downloadId, preview, set } = useOnboardingStore();
  const summary = useSummaryModel(preview);
  const { settings, refreshSettings } = useSettings();
  const { found } = useFoundClis();
  // Too little memory for Gemma: nothing picked. A coding CLI is an opt-in
  // the person makes, with where the transcript goes beside it (Robin,
  // 3.12.2026, docs/strategy.md); on such a Mac it is recommended.
  const small = summary.state !== "ready" && !summary.fits;
  // An Intel Mac: no Gemma at all; notes come only from the person's CLI
  // (Robin, 4.12.2026), recommended and picked by them, as on a small Mac.
  const noGemma = summary.state === "unavailable";
  const gemmaReady = summary.state === "ready";
  const [speechOpen, setSpeechOpen] = useState(false);
  const [notes, setNotes] = useState<NotesPick | null>(null);
  // A signed-in subscription writes the notes unless the person picks
  // otherwise (Robin, 3.12.2026: "if a subscription is active, use that for
  // summaries by default"); else Gemma, or nothing on a Mac too small for it.
  // An Intel Mac keeps the choice theirs: nothing leaves it unasked.
  const subscription = noGemma
    ? undefined
    : ACCOUNT_MODELS.find((o) =>
        found?.some((c) => c.provider === o.provider && c.logged_in),
      );
  const pickedNotes: NotesPick =
    notes ?? subscription?.value ?? (small || noGemma ? "later" : "gemma");

  const pick = models.picks.find((p) => p.role === "pick") ?? models.picks[0];
  const speechId = modelId ?? downloadId ?? pick?.model.id ?? null;
  const speech = models.offered.find((m) => m.id === speechId);
  if (!speech || !speechId) return null;

  if (speechOpen)
    return (
      <Model
        progress={progress}
        models={models}
        onBack={() => setSpeechOpen(false)}
        onChoose={(id) => {
          set({ modelId: id });
          setSpeechOpen(false);
        }}
      />
    );

  const speechMb = Number(models.infoFor(speech)?.size_mb ?? 0);
  const speechOnDisk = !!models.infoFor(speech)?.is_downloaded;
  const totalBytes =
    (speechOnDisk ? 0 : speechMb * 1e6) +
    // Only what was picked counts; with an account Gemma follows quietly
    // as its stand-in at the limit (Robin, 3.12.2026: the button matches
    // the choice).
    (pickedNotes === "gemma" && !gemmaReady ? SUMMARY_DOWNLOAD_BYTES : 0);
  const account = ACCOUNT_MODELS.find((o) => o.value === pickedNotes);
  const accountCli = account
    ? found?.find((c) => c.provider === account.provider)
    : undefined;
  const grade = models.grading.overall(speech);
  const isPick = models.picks.find((p) => p.model.id === speechId);

  const go = async () => {
    if (!preview) {
      const m = settings?.meetings;
      // Gemma writes, or stands in when the account's limit is used up.
      if (pickedNotes !== "later" && !small && !noGemma) void summary.start();
      if (account && m) {
        if (accountCli?.logged_in) {
          await commands.setMeetingSettings({
            ...m,
            summary_enabled: true,
            llm_provider: account.provider,
            cli_model: account.model,
          });
        } else {
          // Installs the CLI if needed and opens its sign-in; the notes
          // switch to the model once signed in, setup goes on meanwhile.
          void commands.setUpLlmCli(account.provider, account.model);
        }
        // Without Gemma, Claude Code or GitHub Copilot cleans the dictations
        // too: the consent line names them.
        if (
          noGemma &&
          (account.provider === "claude_cli" ||
            account.provider === "copilot_cli")
        ) {
          const providerResult =
            await commands.changeDictationCleanupCliProviderSetting(
              account.provider,
            );
          if (providerResult.status === "error") {
            console.error(
              "Failed to set the dictation cleanup provider",
              providerResult.error,
            );
          } else {
            const enableResult =
              await commands.changeDictationCleanupCliSetting(true);
            if (enableResult.status === "error") {
              console.error(
                "Failed to enable CLI dictation cleanup",
                enableResult.error,
              );
            }
          }
        }
        await refreshSettings();
      }
    }
    onContinue(speechId);
  };

  const label = (text: string) => (
    <p className="m-0 mb-[8px] text-start text-label font-semibold uppercase tracking-[0.05em] text-ink-3">
      {text}
    </p>
  );

  return (
    <OnboardingShell
      progress={progress}
      onBack={onBack}
      primary={
        <Button
          variant="primary"
          size="lg"
          className="whitespace-nowrap"
          onClick={() => void go()}
        >
          {totalBytes > 0
            ? t("onboarding.model.download", {
                size: gigabytes(totalBytes, lang),
              })
            : t("onboarding.shell.continue")}
        </Button>
      }
    >
      <ScreenMain
        header={<ScreenHeader title={t("onboarding.models.title")} />}
      >
        <div className="mx-auto flex w-full max-w-[560px] flex-col">
          {label(t("onboarding.models.speech"))}
          <div className="flex w-full items-center gap-[12px] rounded-panel border-[1.5px] border-line bg-background px-5 py-[12px] text-start text-small">
            <span className="grid size-9 shrink-0 place-items-center rounded-[9px] bg-wash text-ink-2">
              <Mic size={18} aria-hidden="true" />
            </span>
            <span className="flex min-w-0 flex-col">
              <span className="flex items-center gap-[8px] font-semibold text-text">
                <span className="truncate">{speech.name}</span>
                {isPick?.role === "pick" && (
                  <span className="rounded-full border border-line px-[7px] text-[11px] font-medium text-ink-2">
                    {t("onboarding.models.recommended")}
                  </span>
                )}
              </span>
              <span className="flex items-center gap-[6px] text-ink-3">
                <GradeChip letter={grade.letter} label={grade.label} dense />
                {t("onboarding.models.onMac", {
                  size: formatModelSize(speechMb),
                })}
              </span>
            </span>
            <Button
              variant="ghost"
              size="sm"
              className="ms-auto"
              onClick={() => setSpeechOpen(true)}
            >
              {t("onboarding.models.change")}
            </Button>
          </div>
          <div className="h-[18px]" />
          {label(t("onboarding.models.notes"))}
          <div
            role="radiogroup"
            className="overflow-hidden rounded-panel border-[1.5px] border-line"
            data-setup-note-models
          >
            {ACCOUNT_MODELS.map((o) => {
              const c = found?.find((x) => x.provider === o.provider);
              return (
                <NoteModelRow
                  key={o.value}
                  value={o.value}
                  name={o.name}
                  marks={
                    <>
                      {o.free && (
                        <Mark kind="free">{t("notesPaths.free")}</Mark>
                      )}
                      {(small || noGemma) && c?.logged_in && (
                        <Mark kind="yours">
                          {t("onboarding.models.recommended")}
                        </Mark>
                      )}
                      {c?.logged_in && (
                        <Mark
                          kind="yours"
                          account={{
                            name: CLI_INFO[o.provider].account,
                            cli: CLI_INFO[o.provider].name,
                          }}
                        >
                          {t("notesPaths.yours")}
                        </Mark>
                      )}
                    </>
                  }
                  line={o.via}
                  plan={o.plan}
                  price={t(o.priceKey)}
                  score={<ScoreBar score={NOTE_SCORES[o.value]} lang={lang} />}
                  selected={pickedNotes === o.value}
                  onPick={() => setNotes(o.value)}
                />
              );
            })}
            {!noGemma && (
              <NoteModelRow
                value="gemma"
                name="Gemma 4 E4B"
                marks={
                  <>
                    <Mark kind="local">{t("notesPaths.local")}</Mark>
                    <Mark kind="free">{t("notesPaths.free")}</Mark>
                  </>
                }
                line={
                  small
                    ? t("onboarding.models.memory", {
                        needs: gigabytes(SUMMARY_NEEDS_BYTES, lang),
                        has: macMemory(summary.memory, lang),
                      })
                    : t("notesPaths.gemmaSetupLine", {
                        size: gigabytes(SUMMARY_DOWNLOAD_BYTES, lang),
                      })
                }
                plan={t("notesPaths.free")}
                score={
                  <ScoreBar score={NOTE_SCORES[BUILTIN]} local lang={lang} />
                }
                selected={pickedNotes === "gemma"}
                onPick={() => setNotes("gemma")}
              />
            )}
          </div>
          <p
            className="m-0 mt-[9px] text-start text-small leading-[1.45] text-ink-2 empty:hidden"
            data-setup-notes-line
          >
            {account &&
              noGemma &&
              t(
                account.provider === "claude_cli" ||
                  account.provider === "copilot_cli"
                  ? "onboarding.models.consentNoGemmaClaude"
                  : "onboarding.models.consentNoGemma",
                {
                  vendor: CLI_INFO[account.provider].vendor,
                  account: CLI_INFO[account.provider].account,
                },
              )}
            {account &&
              !noGemma &&
              (accountCli?.logged_in
                ? t("notesPaths.setupGoesTo", {
                    vendor: CLI_INFO[account.provider].vendor,
                  })
                : t("notesPaths.setupGoesToInstall", {
                    vendor: CLI_INFO[account.provider].vendor,
                    cli: CLI_INFO[account.provider].name,
                  }))}
          </p>
        </div>
      </ScreenMain>
    </OnboardingShell>
  );
};
