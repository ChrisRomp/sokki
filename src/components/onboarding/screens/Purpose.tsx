import React from "react";
import { useTranslation } from "react-i18next";
import {
  AudioLines,
  Bot,
  Check,
  Keyboard,
  Mail,
  Mic,
  SpellCheck,
  Users,
  Volume2,
  Webhook,
} from "lucide-react";
import { Button } from "../../ui/Button";
import { OnboardingShell, ScreenHeader, ScreenMain } from "../OnboardingShell";
import { useOnboardingStore, type Uses } from "../onboardingStore";
import { CLI_INFO, useFoundClis } from "../../settings/models/CliModels";

interface PurposeProps {
  progress?: { index: number; count: number };
  onBack?: () => void;
  onContinue: (uses: Uses) => void;
  /** Meetings also asks for Gmail (optional), when this build has it. */
  gmail?: boolean;
  /** Windows: no Accessibility or System Audio permission to ask for. */
  windows?: boolean;
}

type Need = { label: string; icon: typeof Mic; found?: boolean };

/** "What will you use Sokki for?": four uses, all but Workflows picked at
 * first (Robin, 3.12.2026; Workflows send tasks to a coding CLI, an opt-in). Each card says in one line what it does and, below, what it
 * needs; the next screen asks only for those permissions. Workflows run
 * after meetings, so picking them picks Meetings. */
export const Purpose: React.FC<PurposeProps> = ({
  progress,
  onBack,
  onContinue,
  gmail = false,
  windows = false,
}) => {
  const { t } = useTranslation();
  const { uses, set } = useOnboardingStore();
  const { found } = useFoundClis();
  const cli =
    found?.find((c) => c.logged_in && c.provider === "claude_cli") ??
    found?.find((c) => c.logged_in && c.provider === "codex_cli");
  const info = cli ? CLI_INFO[cli.provider] : undefined;

  const mic: Need = {
    label: t("onboarding.permissions.microphone.name"),
    icon: Mic,
  };
  const acc: Need = {
    label: t("onboarding.permissions.accessibility.name"),
    icon: Keyboard,
  };
  const cards: { key: keyof Uses; icon: typeof Mic; needs: Need[] }[] = [
    { key: "dictation", icon: AudioLines, needs: windows ? [mic] : [mic, acc] },
    {
      key: "meetings",
      icon: Users,
      needs: [
        mic,
        ...(windows
          ? []
          : [
              {
                label: t("onboarding.permissions.systemSound.name"),
                icon: Volume2,
              },
            ]),
        ...(gmail
          ? [{ label: t("onboarding.permissions.gmail.name"), icon: Mail }]
          : []),
      ],
    },
    { key: "autocorrect", icon: SpellCheck, needs: windows ? [] : [acc] },
    {
      key: "workflows",
      icon: Bot,
      needs: [
        { label: t("onboarding.purpose.afterEachMeeting"), icon: Webhook },
        info
          ? {
              // Where the tasks go, at the switch that sends them.
              label: t("onboarding.purpose.tasksGoTo", {
                vendor: info.vendor,
                account: info.account,
              }),
              icon: Bot,
              found: true,
            }
          : { label: t("onboarding.purpose.usesPlanAny"), icon: Bot },
      ],
    },
  ];

  const toggle = (key: keyof Uses) => {
    const next = { ...uses, [key]: !uses[key] };
    if (key === "workflows" && next.workflows) next.meetings = true;
    if (key === "meetings" && !next.meetings) next.workflows = false;
    set({ uses: next });
  };
  const none = !uses.dictation && !uses.meetings && !uses.autocorrect;

  return (
    <OnboardingShell
      progress={progress}
      onBack={onBack}
      hint={none ? t("onboarding.purpose.pickOne") : ""}
      primary={
        <Button
          variant="primary"
          size="lg"
          disabled={none}
          onClick={() => onContinue(uses)}
        >
          {t("onboarding.shell.continue")}
        </Button>
      }
    >
      <ScreenMain
        header={
          <ScreenHeader
            title={t("onboarding.purpose.title")}
            sub={t("onboarding.purpose.local")}
          />
        }
      >
        <div className="mx-auto grid w-full max-w-[560px] grid-cols-2 gap-3 text-start">
          {cards.map(({ key, icon: Icon, needs }) => {
            const on = uses[key];
            return (
              <button
                key={key}
                type="button"
                aria-pressed={on}
                onClick={() => toggle(key)}
                className={`flex flex-col gap-1 rounded-panel border p-[14px] text-start transition-colors focus:outline-none focus-visible:ring-2 focus-visible:ring-logo-primary ${
                  on
                    ? "border-logo-primary bg-logo-primary/10 shadow-[inset_0_0_0_1px_var(--color-logo-primary)]"
                    : "border-line-strong hover:bg-wash"
                }`}
              >
                <span className="mb-1 flex w-full items-start justify-between">
                  <span
                    className={`grid size-9 place-items-center rounded-[10px] ${
                      on
                        ? "bg-logo-primary/20 text-accent-ink"
                        : "bg-wash text-ink-2"
                    }`}
                  >
                    <Icon size={18} aria-hidden="true" />
                  </span>
                  <span
                    className={`grid size-[22px] place-items-center rounded-full border-[1.5px] ${
                      on
                        ? "border-logo-primary bg-logo-primary text-background"
                        : "border-line-strong text-transparent"
                    }`}
                  >
                    <Check size={13} strokeWidth={3} aria-hidden="true" />
                  </span>
                </span>
                <span className="font-display text-row font-[650] leading-[1.3]">
                  {t(`onboarding.purpose.${key}`)}
                </span>
                <span className="truncate text-[12px] leading-[1.35] text-ink-3">
                  {t(`onboarding.purpose.${key}Line`)}
                </span>
                {/* Autocorrect on Windows needs nothing: no empty block. */}
                {needs.length > 0 && (
                  <span className="mt-2 flex w-full flex-col gap-[5px] border-t border-line pt-2 text-[11.5px] text-ink-3">
                    {needs.map(({ label, icon: NeedIcon, found: ok }) => (
                      <span
                        key={label}
                        className={`flex items-center gap-2 ${ok ? "text-accent-ink" : ""}`}
                      >
                        <NeedIcon size={13} aria-hidden="true" />
                        {label}
                      </span>
                    ))}
                  </span>
                )}
              </button>
            );
          })}
        </div>
      </ScreenMain>
    </OnboardingShell>
  );
};
