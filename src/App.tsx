import {
  useCallback,
  useEffect,
  useLayoutEffect,
  useState,
  useRef,
  type ReactNode,
} from "react";
import { hasMeetings } from "@/lib/platform";
import { useTranslation } from "react-i18next";
import { platform } from "@tauri-apps/plugin-os";
import { listen } from "@tauri-apps/api/event";
import { setPendingWord } from "@/lib/editWord";
import { openSettingsPage } from "@/components/settings/sokki/settingsPages";
import {
  checkAccessibilityPermission,
  checkMicrophonePermission,
} from "tauri-plugin-macos-permissions-api";
import "./App.css";
import SecureInputWarning from "./components/SecureInputWarning";
import { OnboardingFlow } from "./components/onboarding/OnboardingFlow";
import ModelMigration from "./components/onboarding/ModelMigration";
import {
  ReplaceModel,
  ReturningPermissions,
} from "./components/onboarding/StandaloneScreens";
import {
  clearOnboardingProgress,
  type OnboardingStep as OnboardingPreviewStep,
} from "./components/onboarding/onboardingStore";
import { DebugSettings, ModelsSettings } from "./components/settings";
import { ErrorBoundary } from "./components/ErrorBoundary";
import { FileDropOverlay } from "./components/FileDropOverlay";
import { Sidebar, SidebarSection, SECTIONS_CONFIG } from "./components/Sidebar";
import { WhatsNewGate } from "./components/whats-new";
import { useSettings } from "./hooks/useSettings";
import { useSettingsStore } from "./stores/settingsStore";
import { commands } from "@/bindings";
import { deleteRetiredModel } from "@/lib/models/retired";
import { NoticePanel } from "@/components/notices/NoticePanel";
import { RecordBar } from "@/components/RecordBar";
import { MessageDialog } from "@/components/MessageDialog";
import { StarCard } from "@/components/StarCard";
import { OptinCard } from "@/components/OptinCard";
import { CrashCard } from "@/components/CrashCard";
import { ScreenPermissionDialog } from "@/components/screen/ScreenPermissionDialog";
import { watchMeetings } from "@/stores/meetingStore";
import { useNotesSpace, watchNotesSpace } from "@/stores/notesSpaceStore";
import { NotesSpace } from "@/components/notes-space/NotesSpace";
import { openSearch } from "@/components/settings/search/SearchPage";
import { getLanguageDirection, initializeRTL } from "@/lib/utils/rtl";

/** Where the window reopens: the last view; the very first launch opens
 * Meetings, or Search where there are none (Leiste A, Robin 2026-12-07;
 * macOS apps restore where you left off). */
const SECTION_KEY = "sokki.section";
const RESTORABLE = new Set<string>(
  // Diktate isn't in the sidebar, so the window never reopens there.
  Object.keys(SECTIONS_CONFIG).filter(
    (k) => k !== "debug" && k !== "sound" && k !== "history",
  ),
);
function startSection(): SidebarSection {
  return hasMeetings(platform()) ? "meetings" : "search";
}
function restoredSection(): SidebarSection {
  try {
    const saved = localStorage.getItem(SECTION_KEY);
    if (saved && RESTORABLE.has(saved)) return saved as SidebarSection;
  } catch {
    // No storage: start at Meetings.
  }
  // Also a window last left on the old "Deine Daten".
  return startSection();
}

// flow is first-run onboarding; the rest are single screens for returning users.
type OnboardingStep =
  | "flow"
  | "permissions"
  | "migration"
  | "replaceModel"
  | "done";

const renderSettingsContent = (
  section: SidebarSection,
  onPreviewOnboarding: (step: OnboardingPreviewStep) => void,
  onRunOnboarding: () => void,
  onRunModelMigration: () => void,
) => {
  if (section === "models") {
    return <ModelsSettings />;
  }
  if (section === "debug") {
    return (
      <DebugSettings
        onPreviewOnboarding={onPreviewOnboarding}
        onRunOnboarding={onRunOnboarding}
        onRunModelMigration={onRunModelMigration}
      />
    );
  }

  const ActiveComponent =
    SECTIONS_CONFIG[section]?.component || SECTIONS_CONFIG.history.component;
  return <ActiveComponent />;
};

function App() {
  const { t, i18n } = useTranslation();
  const [onboardingStep, setOnboardingStep] = useState<OnboardingStep | null>(
    null,
  );
  const [onboardingPreview, setOnboardingPreview] =
    useState<OnboardingPreviewStep | null>(null);
  // Set when a returning user's selected model is a retired (ONNX) model that
  // is still on disk: they must update it before the app can transcribe.
  const [migrationModelId, setMigrationModelId] = useState<string | null>(null);
  const [currentSection, setCurrentSection] =
    useState<SidebarSection>(restoredSection);
  useEffect(() => {
    try {
      localStorage.setItem(SECTION_KEY, currentSection);
    } catch {
      // Not remembered; the next launch opens Meetings.
    }
  }, [currentSection]);
  const showHistory = useCallback(() => setCurrentSection("history"), []);
  // Other pages can ask for a section (e.g. Meetings → Models).
  useEffect(() => {
    const open = (e: Event) =>
      setCurrentSection((e as CustomEvent<SidebarSection>).detail);
    window.addEventListener("sokki-open-section", open);
    // A fix's button from the overlay or a notice (src-tauri/src/fix.rs).
    const off = listen<SidebarSection>("open-section", (e) =>
      setCurrentSection(e.payload),
    );
    return () => {
      window.removeEventListener("sokki-open-section", open);
      void off.then((f) => f());
    };
  }, []);
  // The dictionary pill's "Bearbeiten …": the Wörterbuch, with the word in
  // its field.
  useEffect(() => {
    const off = listen<string>("vocabulary-edit", (e) => {
      setPendingWord(e.payload);
      openSettingsPage({ page: "vocabulary" });
    });
    return () => {
      void off.then((f) => f());
    };
  }, []);
  const { settings, updateSetting } = useSettings();
  const direction = getLanguageDirection(i18n.language);
  const refreshAudioDevices = useSettingsStore(
    (state) => state.refreshAudioDevices,
  );
  const refreshOutputDevices = useSettingsStore(
    (state) => state.refreshOutputDevices,
  );
  const hasCompletedPostOnboardingInit = useRef(false);
  // Set when this launch ran the first-run setup: no messages then.
  const firstStart = useRef(false);
  const settingsScrollRef = useRef<HTMLDivElement>(null);
  // Reset the scroll position whenever the active section changes.
  useLayoutEffect(() => {
    settingsScrollRef.current?.scrollTo({ top: 0 });
  }, [currentSection]);

  useEffect(() => {
    checkOnboardingStatus();
  }, []);

  // The recording state and the meeting list, shared by every view.
  useEffect(() => {
    if (onboardingStep !== "done" || !hasMeetings(platform())) return;
    return watchMeetings();
  }, [onboardingStep]);

  // Notes changed outside Sokki show at once in the notes space.
  useEffect(() => {
    if (onboardingStep !== "done") return;
    return watchNotesSpace();
  }, [onboardingStep]);
  const notesOpen = useNotesSpace((s) => s.open);

  // Initialize RTL direction when language changes
  useEffect(() => {
    initializeRTL(i18n.language);
  }, [i18n.language]);

  // Initialize Enigo, shortcuts, and refresh audio devices when main app loads
  useEffect(() => {
    if (onboardingStep === "done" && !hasCompletedPostOnboardingInit.current) {
      hasCompletedPostOnboardingInit.current = true;
      Promise.all([
        commands.initializeEnigo(),
        commands.initializeShortcuts(),
      ]).catch((e) => {
        console.warn("Failed to initialize:", e);
      });
      refreshAudioDevices();
      refreshOutputDevices();
    }
  }, [onboardingStep, refreshAudioDevices, refreshOutputDevices]);

  // Handle keyboard shortcuts for debug mode toggle
  useEffect(() => {
    const handleKeyDown = (event: KeyboardEvent) => {
      // Check for Ctrl+Shift+D (Windows/Linux) or Cmd+Shift+D (macOS)
      const isDebugShortcut =
        event.shiftKey &&
        event.key.toLowerCase() === "d" &&
        (event.ctrlKey || event.metaKey);

      // ⇧⌘N (Ctrl+Shift+N): into the notes space and back (Eingang A).
      if (
        event.shiftKey &&
        !event.altKey &&
        event.key.toLowerCase() === "n" &&
        (event.metaKey || event.ctrlKey)
      ) {
        event.preventDefault();
        useNotesSpace.getState().toggle();
        return;
      }

      // ⌘K (Ctrl K): Search, from anywhere in the window.
      if (
        !event.shiftKey &&
        !event.altKey &&
        event.key.toLowerCase() === "k" &&
        (event.metaKey || event.ctrlKey)
      ) {
        event.preventDefault();
        openSearch();
        return;
      }

      if (isDebugShortcut) {
        event.preventDefault();
        const currentDebugMode = settings?.debug_mode ?? false;
        updateSetting("debug_mode", !currentDebugMode);
      }
    };

    // Add event listener when component mounts
    document.addEventListener("keydown", handleKeyDown);

    // Cleanup event listener when component unmounts
    return () => {
      document.removeEventListener("keydown", handleKeyDown);
    };
  }, [settings?.debug_mode, updateSetting]);

  const revealMainWindowForPermissions = async () => {
    try {
      await commands.showMainWindowCommand();
    } catch (e) {
      console.warn("Failed to show main window for permission onboarding:", e);
    }
  };

  const getMigrationModelId = async (
    selectedModel: string,
  ): Promise<string | null> => {
    const retired = await commands.getRetiredModels();
    return retired.some((m) => m.id === selectedModel) ? selectedModel : null;
  };

  // Returning users land in the app unless their model needs updating. The
  // window may start hidden, so bring it forward for the update screen.
  const finishReturningUser = async (retiredModelId: string | null) => {
    if (retiredModelId) {
      await revealMainWindowForPermissions();
      setOnboardingStep("migration");
    } else {
      setOnboardingStep("done");
    }
  };

  const checkOnboardingStatus = async () => {
    try {
      const settingsResult = await commands.getAppSettings();
      const hasCompletedOnboarding =
        settingsResult.status === "ok" &&
        settingsResult.data.onboarding_completed === true;
      const currentPlatform = platform();

      if (hasCompletedOnboarding) {
        // Returning user - check if they need to grant permissions first
        const retiredModelId = await getMigrationModelId(
          settingsResult.data.selected_model ?? "",
        );
        setMigrationModelId(retiredModelId);

        // Test mode: hidden window, no permissions needed (test_mic.rs).
        const testMode = await commands.testMode().catch(() => false);
        if (currentPlatform === "macos" && !testMode) {
          try {
            const granted = async () => {
              const [accessibility, microphone] = await Promise.all([
                checkAccessibilityPermission(),
                checkMicrophonePermission(),
              ]);
              return accessibility && microphone;
            };
            // Right after an install macOS can answer "not allowed" for a
            // moment, though the switch is on (Robin, 2026-11-20). Ask again
            // for up to 3 s before showing the permissions screen.
            let allowed = await granted();
            for (let i = 0; !allowed && i < 6; i++) {
              await new Promise((r) => setTimeout(r, 500));
              allowed = await granted();
            }
            if (!allowed) {
              await revealMainWindowForPermissions();
              setOnboardingStep("permissions");
              return;
            }
          } catch (e) {
            console.warn("Failed to check macOS permissions:", e);
            // If we can't check, proceed to main app and let them fix it there
          }
        }

        if (currentPlatform === "windows") {
          try {
            const microphoneStatus =
              await commands.getWindowsMicrophonePermissionStatus();
            if (
              microphoneStatus.supported &&
              microphoneStatus.overall_access === "denied"
            ) {
              await revealMainWindowForPermissions();
              setOnboardingStep("permissions");
              return;
            }
          } catch (e) {
            console.warn("Failed to check Windows microphone permissions:", e);
            // If we can't check, proceed to main app and let them fix it there
          }
        }

        await finishReturningUser(retiredModelId);
      } else {
        // New user - start full onboarding
        setOnboardingStep("flow");
      }
    } catch (error) {
      console.error("Failed to check onboarding status:", error);
      setOnboardingStep("flow");
    }
  };

  // Debug: the real onboarding from Welcome, for testing it end to end.
  const runOnboarding = () => {
    clearOnboardingProgress();
    setOnboardingStep("flow");
  };

  // Debug: the real model migration screen. It leads with the selected model
  // if that's retired, otherwise with the first retired model on disk.
  const runModelMigration = async () => {
    const retired = await commands.getRetiredModels();
    if (retired.length === 0) {
      console.info("Model migration: no old-format models on disk");
      return;
    }
    const selected = settings?.selected_model;
    setMigrationModelId(
      retired.find((m) => m.id === selected)?.id ?? retired[0].id,
    );
    setOnboardingStep("migration");
  };

  const handleModelSelected = async () => {
    // Reached when the user picks a different model instead of updating.
    for (const model of await commands.getRetiredModels()) {
      await deleteRetiredModel(model.id);
    }
    setOnboardingStep("done");
  };

  // Still checking onboarding status
  if (onboardingStep === null) {
    return null;
  }

  // Select the content for the current step. NoticePanel is rendered once,
  // beside this node, so errors surface on every step, including onboarding.
  let content: ReactNode;
  if (onboardingPreview) {
    // Previews render in the same top-level slot as real onboarding, inert:
    // no prompts, downloads or setting writes.
    content = (
      <>
        <OnboardingFlow
          preview
          previewStep={onboardingPreview}
          onComplete={() => setOnboardingPreview(null)}
        />
        <button
          type="button"
          onClick={() => setOnboardingPreview(null)}
          className="fixed top-4 end-4 z-50 rounded-lg border border-line bg-background px-4 py-2 text-sm font-medium text-text shadow-lg hover:bg-logo-primary/20 cursor-pointer"
        >
          {t("settings.debug.onboardingPreview.exitButton")}
        </button>
      </>
    );
  } else if (onboardingStep === "flow") {
    content = (
      <OnboardingFlow
        onComplete={(uses) => {
          firstStart.current = true;
          // A new user's first meeting is one click away there: the
          // sample call, or Start meeting (first-impression, 3.12.2026).
          if (uses.meetings) setCurrentSection("meetings");
          setOnboardingStep("done");
        }}
      />
    );
  } else if (onboardingStep === "permissions") {
    content = (
      <ReturningPermissions
        onComplete={() => finishReturningUser(migrationModelId)}
      />
    );
  } else if (onboardingStep === "migration" && migrationModelId) {
    content = (
      <ModelMigration
        inUseModelId={migrationModelId}
        onComplete={() => setOnboardingStep("done")}
        onChooseAnother={() => setOnboardingStep("replaceModel")}
      />
    );
  } else if (onboardingStep === "replaceModel") {
    content = (
      <ReplaceModel
        onBack={() => setOnboardingStep("migration")}
        onComplete={handleModelSelected}
      />
    );
  } else {
    content = (
      <div
        dir={direction}
        className="h-screen flex flex-col select-none cursor-default"
      >
        <ErrorBoundary context="What's New">
          <WhatsNewGate />
        </ErrorBoundary>
        {/* The notes space takes the whole window: Sokki's sidebar, list
            and recording bar slide away (Notizraum A). */}
        {notesOpen && (
          <div className="flex-1 flex overflow-hidden">
            <ErrorBoundary context="Notes space">
              <NotesSpace />
            </ErrorBoundary>
          </div>
        )}
        {/* Main content area that takes remaining space */}
        <div
          className={`flex-1 flex overflow-hidden ${notesOpen ? "hidden" : ""}`}
        >
          <Sidebar
            activeSection={currentSection}
            onSectionChange={setCurrentSection}
          />
          {/* Content above the recording bar, which every view shares.
              data-section: what a pill click checks it opened. */}
          <div
            className="flex-1 min-w-0 flex flex-col overflow-hidden"
            data-section={currentSection}
          >
            {currentSection === "meetings" ||
            currentSection === "coach" ||
            currentSection === "workflows" ||
            currentSection === "settings" ? (
              // Meetings, Coach and Settings are split views: list
              // and reader scroll apart.
              <div className="flex-1 min-h-0 flex flex-col">
                <SecureInputWarning />
                {renderSettingsContent(
                  currentSection,
                  setOnboardingPreview,
                  runOnboarding,
                  runModelMigration,
                )}
              </div>
            ) : (
              <div
                ref={settingsScrollRef}
                className="relative flex-1 overflow-y-auto overflow-x-hidden"
              >
                {/* Models fills the window: its table scrolls, not the page. */}
                <div
                  className={`flex flex-col items-center px-8 py-6 gap-4 ${currentSection === "models" ? "h-full" : ""}`}
                >
                  <SecureInputWarning />
                  {renderSettingsContent(
                    currentSection,
                    setOnboardingPreview,
                    runOnboarding,
                    runModelMigration,
                  )}
                </div>
              </div>
            )}
            {hasMeetings(platform()) && <RecordBar />}
          </div>
        </div>
        <FileDropOverlay onDropped={showHistory} />
        <MessageDialog firstStart={firstStart.current} />
        <StarCard firstStart={firstStart.current} />
        <OptinCard firstStart={firstStart.current} />
        <CrashCard firstStart={firstStart.current} />
        {platform() === "macos" && <ScreenPermissionDialog />}
      </div>
    );
  }

  return (
    <>
      {content}
      <NoticePanel />
    </>
  );
}

export default App;
