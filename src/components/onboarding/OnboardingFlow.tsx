import { hasMeetings } from "@/lib/platform";
import React, { useEffect, useLayoutEffect, useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import { commands, type ChineseScript } from "@/bindings";
import { useSettings } from "@/hooks/useSettings";
import {
  STEP_ORDER,
  clearOnboardingProgress,
  useOnboardingStore,
  type OnboardingStep,
  type Uses,
} from "./onboardingStore";
import { usePermissions } from "./usePermissions";
import { useGmail } from "./useGmail";
import type { ChineseScriptChoice } from "@/lib/utils/languageSuggestions";
import { isChinese } from "@/lib/utils/languageSuggestions";
import { Welcome } from "./screens/Welcome";
import { Permissions } from "./screens/Permissions";
import { Purpose } from "./screens/Purpose";
import { Share, type ShareLevel } from "./screens/Share";
import { Model } from "./screens/Model";
import { ModelsStep } from "./screens/Models";
import { Calendar } from "./screens/Calendar";
import { AiProgramsStep } from "./screens/AiPrograms";
import { canConnect, useAiPrograms } from "@/hooks/useAiPrograms";
import { Demo } from "./screens/Demo";
import { TryIt } from "./screens/TryIt";
import { useOsType } from "@/hooks/useOsType";
import { DownloadStatus } from "./DownloadStatus";
import { useOnboardingModels } from "./useOnboardingModels";
import { useModelStore } from "@/stores/modelStore";
import { moveScreens } from "./screenTransitions";
import { downloadPick } from "./downloadPick";
import "./screenTransitions.css";

interface OnboardingFlowProps {
  /** Debug preview: inert (no prompts, downloads or setting writes). */
  preview?: boolean;
  /** The screen a preview opens on. */
  previewStep?: OnboardingStep;
  /** Called after the last screen, to show the main window, with what
   * Sokki is for. */
  onComplete: (uses: Uses) => void;
}

// The backend's chinese_script values for the script picked on Welcome.
/** The last setup screen counted for "Help improve Sokki" (usage.rs). */
let countedStep: OnboardingStep | null = null;

const SCRIPT_SETTING: Record<ChineseScriptChoice, ChineseScript> = {
  "zh-Hans": "simplified",
  "zh-Hant": "traditional_tw",
  "zh-HK": "traditional_hk",
};

/** First-run onboarding. Progress persists, so a relaunch or quit resumes. */
export const OnboardingFlow: React.FC<OnboardingFlowProps> = ({
  preview = false,
  previewStep,
  onComplete,
}) => {
  const { i18n } = useTranslation();
  const store = useOnboardingStore();
  const { settings, updateSetting } = useSettings();
  const permissions = usePermissions(preview);
  const gmail = useGmail(preview);
  // Gmail not yet connected at the first look: Permissions offers it, so
  // the screen stays in the flow even with every macOS permission given.
  const offerGmail = useRef<boolean | null>(null);
  if (offerGmail.current === null && gmail.loaded)
    offerGmail.current = gmail.available && !gmail.connected;
  // The same for the AI programs: offered when one on this Mac isn't
  // connected at the first look.
  const ai = useAiPrograms();
  const offerAi = useRef<boolean | null>(null);
  const [aiOff, setAiOff] = useState<string[]>([]);
  if (offerAi.current === null && ai.view)
    offerAi.current = ai.view.programs.some(canConnect);
  const aiPrograms = (ai.view?.programs ?? []).filter(
    (p) => p.installed && p.state !== "taken" && p.state !== "unreadable",
  );
  const osType = useOsType();
  // Windows: the calendar step only when there is a calendar to connect
  // (classic Outlook, or Google Calendar offered), decided before the
  // first screen so the step count holds.
  const [winCalendar, setWinCalendar] = useState<boolean | null>(null);
  useEffect(() => {
    if (osType !== "windows") return;
    void Promise.all([
      commands
        .meetingCalendarAccess(false)
        .then(
          (r) =>
            r.status === "ok" &&
            (r.data === "allowed" || r.data === "not_determined"),
        )
        .catch(() => false),
      commands
        .googleCalendarStatus()
        .then((g) => !!g?.available)
        .catch(() => false),
    ]).then(([outlook, google]) => setWinCalendar(outlook || google));
  }, [osType]);
  const models = useOnboardingModels(store.languages);
  const currentModel = useModelStore((s) => s.currentModel);
  // "Sokki besser machen?" on the first screen: once, never in a preview,
  // never for someone who already has a report choice on (optin.rs).
  const [askOptin, setAskOptin] = useState(false);
  useEffect(() => {
    if (preview) return;
    void commands.optinSetupDue().then(setAskOptin);
  }, [preview]);
  const selectModel = useModelStore((s) => s.selectModel);

  // Once models load: start from an on-disk model if there is one, or flag a
  // download interrupted by a quit. Reads the store since reset() runs first.
  useEffect(() => {
    if (preview || !models.offered.length) return;
    const { downloadId } = useOnboardingStore.getState();
    if (downloadId) {
      const model = models.offered.find((m) => m.id === downloadId);
      if (model && models.downloadState(model).state === "none")
        store.set({ downloadFailed: true });
      return;
    }
    const onDisk = models.offered.filter(
      (m) => models.infoFor(m)?.is_downloaded,
    );
    if (!onDisk.length) return;
    const selected = models.catalogFor(settings?.selected_model ?? "");
    const chosen =
      onDisk.find((m) => m.id === selected?.id) ??
      onDisk.find((m) => models.picks.some((p) => p.model.id === m.id)) ??
      onDisk[0];
    store.set({ downloadId: chosen.id });
    // Decided once the model list is in.
  }, [models.offered.length]);

  // Select the picked model as soon as it's on disk, so Try it can use it.
  const downloaded = models.offered.find((m) => m.id === store.downloadId);
  const downloadedInfo = downloaded && models.infoFor(downloaded);
  useEffect(() => {
    if (preview || !downloadedInfo?.is_downloaded) return;
    if (currentModel !== downloadedInfo.id) selectModel(downloadedInfo.id);
  }, [
    preview,
    downloadedInfo?.id,
    downloadedInfo?.is_downloaded,
    currentModel,
    selectModel,
  ]);

  // Demo and Try it teach hold and tap, which only hold_or_toggle supports;
  // settings migrated from push_to_talk may still be Toggle or PushToTalk.
  const activationSet = useRef(false);
  const activation = settings?.shortcut_activation;
  useEffect(() => {
    if (preview || !activation || activationSet.current) return;
    activationSet.current = true;
    if (activation !== "hold_or_toggle")
      updateSetting("shortcut_activation", "hold_or_toggle");
  }, [preview, activation]);

  // Before first paint so a preview never shows the saved step.
  useLayoutEffect(() => {
    store.reset(preview);
    if (preview && previewStep) store.set({ step: previewStep });
    return () => {
      if (preview) store.reset(false);
    };
    // Once per mount.
  }, []);

  // Restore the UI language a preview may have changed on Welcome.
  useEffect(() => {
    if (!preview) return;
    const before = i18n.language;
    return () => {
      if (i18n.language !== before) i18n.changeLanguage(before);
    };
  }, [preview]);

  if (!permissions.checked || !gmail.loaded) return null;
  if (osType === "windows" && winCalendar === null) return null;
  // Resuming on the AI programs waits for the look at them.
  if (store.step === "ai" && !ai.view) return null;

  // Sokki keeps first start short: what for, its permissions, the calendar
  // (Meetings), the models (speech, and with Meetings who writes the
  // notes), then a practice round with the shortcut. The spoken languages
  // come from the system (changeable under Models). "Your data" is only in
  // Settings, and Screen Recording is asked by the first "Meeting with
  // screen" (Robin, 30.11.: "This is a long onboarding").
  // Windows has meetings, workflows and autocorrect too; Linux has
  // dictation only (Omarchy records meetings through crates/sokki), so no
  // "what for" screen there.
  const mac = hasMeetings(osType);
  const uses: Uses = mac
    ? store.uses
    : {
        dictation: true,
        meetings: false,
        autocorrect: false,
        workflows: false,
      };
  const steps = STEP_ORDER.filter(
    (s) =>
      (s !== "permissions" ||
        permissions.neededFor(uses) ||
        (uses.meetings && osType === "macos" && !!offerGmail.current) ||
        store.welcomeBack) &&
      ((s === "purpose" && mac) ||
        s === "permissions" ||
        s === "model" ||
        // "Sokki besser machen?": once, never in a preview (optin.rs).
        (s === "share" && askOptin) ||
        // The reminder before a meeting reads the calendar.
        (s === "calendar" &&
          uses.meetings &&
          (osType === "macos" || (osType === "windows" && !!winCalendar))) ||
        // "Ask your AI about your meetings"; Settings has it for everyone.
        (s === "ai" &&
          uses.meetings &&
          aiPrograms.length > 0 &&
          (!!offerAi.current || store.step === "ai")) ||
        // The practice round is for the dictation shortcut.
        (uses.dictation && (s === "try" || s === "done"))),
  );
  const step = steps.includes(store.step) ? store.step : steps[0];
  const progress = { index: steps.indexOf(step), count: steps.length };
  // Counted on this Mac, sent only with "Help improve Sokki" on; each screen
  // once (Rust ignores repeats), never in a preview.
  if (!preview && step !== countedStep) {
    countedStep = step;
    void commands.usageSetupStep(step);
  }
  // Reaching returnTo ends the detour.
  const go = (to: OnboardingStep) =>
    store.set(
      to === store.returnTo ? { step: to, returnTo: null } : { step: to },
    );
  /** Next screen, or back to All set after a detour from its panel. */
  const onward = () => (store.returnTo ? go(store.returnTo) : next());
  const next = () => {
    const i = steps.indexOf(step);
    if (i < steps.length - 1) go(steps[i + 1]);
    else finish();
  };

  const back = () => {
    const i = steps.indexOf(step);
    if (i > 0) go(steps[i - 1]);
  };

  const finish = async () => {
    saveLanguages();
    // Saved only now: each login item change posts a macOS notification.
    if (!preview) {
      await updateSetting("autostart_enabled", store.atLogin);
      await commands.completeOnboarding();
    }
    onComplete(uses);
    // After Settings replaces the flow, so Welcome doesn't flash.
    if (!preview) clearOnboardingProgress();
  };

  // With meetings the step also picks who writes the notes.
  const notesToo = uses.meetings && hasMeetings(osType);
  const chooseModel = (id: string) => {
    startModel(id);
    onward();
  };

  /** What's unpicked is off (Robin, 3.12.2026: all picked at first). */
  const applyUses = async (picked: Uses) => {
    if ((settings?.autocorrect_enabled ?? true) !== picked.autocorrect) {
      await updateSetting("autocorrect_enabled", picked.autocorrect);
      await updateSetting("autocorrect_add_words", picked.autocorrect);
    }
    // "Aufgaben abarbeiten lassen" with the CLI found: Claude Code first.
    // Without one it stays off; the Workflows page says what it needs.
    const view = await commands.workflowsView();
    if (view.status !== "ok" || !view.data) return;
    const found = await commands.findLlmClis();
    const clis = (found.status === "ok" ? found.data : null) ?? [];
    const cli =
      clis.find((c) => c.logged_in && c.provider === "claude_cli") ??
      clis.find((c) => c.logged_in && c.provider === "codex_cli");
    const agent = cli?.provider === "codex_cli" ? "codex" : "claude";
    if (picked.workflows && cli && !view.data.tasks.on)
      await commands.workflowsSetTasks(true, agent);
    else if (!picked.workflows && view.data.tasks.on)
      await commands.workflowsSetTasks(false, view.data.tasks.agent);
  };

  /** Setup's "Sokki besser machen?": every yes turns on error reports and
   * usage (`optin.rs`, logged as from setup); "texts" also "Share my texts",
   * "audio" that and "Also the sound of my dictations". Each switch only by
   * this click, one at a time. */
  const answerShare = async (level: ShareLevel) => {
    await commands.optinSetupAnswer(level !== "none");
    if (level === "texts" || level === "audio")
      await commands.voiceDataSetChoice("texts", true);
    if (level === "audio")
      await commands.voiceDataSetChoice("dictation_audio", true);
  };

  const startModel = (id: string) => {
    if (!preview) downloadPick(models, id, store.downloadId);
    store.set({
      modelId: id,
      downloadId: id,
    });
  };
  const downloadNow = preview
    ? ({ state: "ready" } as const)
    : models.downloadState(downloaded);
  const modelReady = downloadNow.state === "ready";

  const saveLanguages = () => {
    if (preview) return;
    const { languages, script } = useOnboardingStore.getState();
    // The model's own Language stays as is; effective_language uses these.
    updateSetting("spoken_languages", languages);
    if (languages.some(isChinese))
      updateSetting("chinese_script", SCRIPT_SETTING[script]);
  };

  switch (step) {
    case "welcome":
      return (
        <Welcome
          progress={progress}
          onContinue={() => {
            saveLanguages();
            onward();
          }}
        />
      );
    case "purpose":
      return (
        <Purpose
          progress={progress}
          gmail={osType === "macos" && !!offerGmail.current}
          windows={osType === "windows"}
          onBack={progress.index > 0 ? back : undefined}
          onContinue={(picked) => {
            // Without Meetings, calls don't offer to record.
            const meetings = settings?.meetings;
            if (
              !preview &&
              meetings &&
              meetings.detection_enabled !== picked.meetings
            )
              void commands.setMeetingSettings({
                ...meetings,
                detection_enabled: picked.meetings,
              });
            if (!preview) void applyUses(picked);
            onward();
          }}
        />
      );
    case "share":
      return (
        <Share
          progress={progress}
          onBack={back}
          onContinue={(level: ShareLevel) => {
            if (!preview) void answerShare(level);
            onward();
          }}
        />
      );
    case "permissions":
      return (
        <Permissions
          permissions={permissions}
          gmail={gmail}
          uses={uses}
          progress={progress}
          onBack={back}
          onContinue={next}
        />
      );
    case "calendar":
      return <Calendar progress={progress} onBack={back} onContinue={onward} />;
    case "model":
      if (notesToo && store.returnTo !== "done")
        return (
          <ModelsStep
            progress={progress}
            models={models}
            onBack={back}
            onContinue={chooseModel}
          />
        );
      return (
        <Model
          progress={progress}
          models={models}
          onBack={store.returnTo ? () => go(store.returnTo!) : back}
          onChoose={chooseModel}
        />
      );
    case "ai":
      return (
        <AiProgramsStep
          progress={progress}
          programs={aiPrograms}
          off={aiOff}
          setOff={setAiOff}
          onWritten={() => void ai.load()}
          onBack={back}
          onContinue={onward}
        />
      );
    case "demo":
      return (
        <Demo
          progress={progress}
          os={osType}
          ready={modelReady}
          downloadFailed={downloadNow.state === "failed"}
          download={<DownloadStatus models={models} model={downloaded} />}
          onRetry={() => downloaded && startModel(downloaded.id)}
          onBack={back}
          onContinue={() => moveScreens("in", next)}
        />
      );
    // Same element for both steps, so Try it stays mounted into All set.
    case "try":
    case "done":
      return (
        <TryIt
          key="try"
          progress={progress}
          os={osType}
          finished={step === "done"}
          // Falls back to the selected model in a preview.
          model={
            downloaded ?? models.catalogFor(settings?.selected_model ?? "")
          }
          ready={modelReady}
          download={<DownloadStatus models={models} model={downloaded} />}
          downloadFailed={downloadNow.state === "failed"}
          onRetry={() => downloaded && startModel(downloaded.id)}
          onChangeModel={() => go("model")}
          onEdit={(to) => store.set({ step: to, returnTo: "done" })}
          onBack={() => moveScreens("out", back)}
          onArrive={() => go("done")}
          onUnfinish={() => go("try")}
          onDone={finish}
        />
      );
  }
};
