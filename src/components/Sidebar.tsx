import { hasMeetings } from "@/lib/platform";
import React from "react";
import { useTranslation } from "react-i18next";
import {
  FlaskConical,
  Mic,
  FileText,
  Cpu,
  MessageSquareText,
  Volume2,
  Settings as SettingsIcon,
  Heart,
  Slack,
  Search,
  Lightbulb,
  Zap,
  ListChecks,
} from "lucide-react";
import { openUrl } from "@tauri-apps/plugin-opener";
import { commands } from "@/bindings";
import { notify } from "@/stores/noticeStore";
import { platform } from "@tauri-apps/plugin-os";
import { SokkiLogo } from "./icons/SokkiLogo";
import { useSettings } from "../hooks/useSettings";
import { useMeetingStore } from "@/stores/meetingStore";
import { useNotesSpace } from "@/stores/notesSpaceStore";
import { Kbd } from "./ui/Kbd";
import { useOsType } from "@/hooks/useOsType";
import {
  HistorySettings,
  MeetingsSettings,
  ModelsSettings,
  SokkiSettingsPage,
  SokkiSoundPage,
  SearchPage,
  CoachPage,
  WorkflowsPage,
  TasksPage,
} from "./settings";

/** Sokki's "Sponsor" entry: sokki.org/sponsor/ sells the supporter licences (Paddle). */
const SPONSOR_URL = "https://sokki.org/sponsor/?s=sidebar";
/** Without a Community code, "Join us on Slack" leads to the tiers. */
const SLACK_SPONSOR_URL = "https://sokki.org/sponsor/?s=slack";

/**
 * "Join us on Slack": sokki.org hands out the join link only for a
 * Community or Patron code; everyone else lands on the sponsor page.
 */
async function joinSlack(failed: string) {
  const r = await commands.supporterSlackUrl();
  if (r.status === "ok") return void openUrl(r.data);
  if (r.error === "not_community") return void openUrl(SLACK_SPONSOR_URL);
  notify({ title: failed });
}

export type SidebarSection = keyof typeof SECTIONS_CONFIG;

/** Sokki's sidebar: on top only what you look into, then, apart, how the
 * app works (debug last). Leiste A, Robin 2026-12-07: "the upper half
 * should only contain items you really want to look into". */
const SOKKI_ORDER: SidebarSection[][] = [
  // Search over all of it on top (design C, Robin 2026-11-30). Diktate
  // left the sidebar (Robin 2026-11-30: never used, Search finds them);
  // its page stays for transcribed files and dictation search results.
  // Notizen is the door under Meetings. "Deine Daten" left on 7.12.: its
  // buttons are in Settings › Daten & Teilen. Personen and Wörterbuch are
  // pages of Einstellungen (Leiste 1, Robin 2026-12-08). Coach last,
  // Workflows above it (Robin 2026-12-08). Aufgaben under Meetings, the
  // tasks of all meetings in one place (user feedback, Robin 2026-12-10).
  ["search", "meetings", "tasks", "workflows", "coach"],
  ["settings", "models"],
  ["debug"],
];

interface IconProps {
  width?: number | string;
  height?: number | string;
  size?: number | string;
  className?: string;
  [key: string]: any;
}

interface SectionConfig {
  labelKey: string;
  icon: React.ComponentType<IconProps>;
  /** `null` when App renders the section itself (Debug, with its handlers). */
  component: React.ComponentType | null;
  enabled: (settings: any) => boolean;
}

export const SECTIONS_CONFIG = {
  search: {
    labelKey: "search.title",
    icon: Search,
    component: SearchPage,
    enabled: () => true,
  },
  // Not in the sidebar: opened by "Transcribe file" (⌘O, drop) and by a
  // dictation search result.
  history: {
    labelKey: "sokki.nav.dictations",
    icon: MessageSquareText,
    component: HistorySettings,
    enabled: () => true,
  },
  // "Meetings": the list by day, each meeting with its own notes. Was
  // "Notizen" with folders under it until the notes space got its own row
  // (Eingang A, Robin 2026-12-02).
  meetings: {
    labelKey: "sidebar.meetings",
    icon: Mic,
    component: MeetingsSettings,
    // Meetings record the system audio: macOS and Windows (lib/platform.ts).
    enabled: () => hasMeetings(platform()),
  },
  // Every task from every meeting: tick off, hand to an agent, approve
  // what it prepared (design 1 + standard A, Robin 2026-12-10).
  tasks: {
    labelKey: "tasks.title",
    icon: ListChecks,
    component: TasksPage,
    enabled: () => hasMeetings(platform()),
  },
  // Patterns from the meetings (crate::coach).
  coach: {
    labelKey: "coach.title",
    icon: Lightbulb,
    component: CoachPage,
    enabled: () => hasMeetings(platform()),
  },
  // What Sokki does by itself after a meeting, a dictation or on a
  // schedule (card workflows-page, design E2, Robin 2026-12-02). Windows
  // since 10 Dec: hooks run in Git Bash (sokki-engine hooks/exec.rs) and
  // the `sokki` command reaches the app over an AF_UNIX socket.
  workflows: {
    labelKey: "workflows.title",
    icon: Zap,
    component: WorkflowsPage,
    enabled: () => true,
  },
  models: {
    labelKey: "sidebar.models",
    icon: Cpu,
    component: ModelsSettings,
    enabled: () => true,
  },
  settings: {
    labelKey: "sokki.nav.settings",
    icon: SettingsIcon,
    component: SokkiSettingsPage,
    enabled: () => true,
  },
  sound: {
    labelKey: "sokki.nav.sound",
    icon: Volume2,
    component: SokkiSoundPage,
    enabled: () => true,
  },
  debug: {
    labelKey: "sidebar.debug",
    icon: FlaskConical,
    component: null,
    enabled: (settings) => settings?.debug_mode ?? false,
  },
} as const satisfies Record<string, SectionConfig>;

interface SidebarProps {
  activeSection: SidebarSection;
  onSectionChange: (section: SidebarSection) => void;
}

export const Sidebar: React.FC<SidebarProps> = ({
  activeSection,
  onSectionChange,
}) => {
  const { t } = useTranslation();
  const { settings } = useSettings();
  const recording = useMeetingStore((s) => s.recording);
  const openNotesSpace = useNotesSpace((s) => s.setOpen);
  const mac = useOsType() === "macos";

  const availableSections = Object.entries(SECTIONS_CONFIG)
    .filter(([_, config]) => config.enabled(settings))
    .map(([id, config]) => ({ id: id as SidebarSection, ...config }));

  const byId = new Map(availableSections.map((s) => [s.id, s]));
  const groups = SOKKI_ORDER.map((ids) =>
    ids.flatMap((id) => {
      const s = byId.get(id);
      return s ? [s] : [];
    }),
  );
  return (
    <nav
      aria-label="Sections"
      // 24 px wider where shortcuts are spelt out: "Notizen Ctrl+Shift+N"
      // cut "Notizen" to "N…" at w-48 (W3, 10 Dec 2026).
      className={`flex flex-col ${mac ? "w-48" : "w-[216px]"} shrink-0 h-full px-3 pb-3`}
      style={{ background: "var(--vb-sidebar)" }}
    >
      <SokkiLogo className="px-2 pt-5 pb-6" />
      <div className="flex flex-col gap-5">
        {groups.map((group, i) => (
          <div key={i} className="flex flex-col gap-0.5">
            {group.map((section) => {
              const Icon = section.icon;
              const isActive = activeSection === section.id;
              const lit = isActive;
              // The notes space's door: below Meetings, or below Search
              // where there are no meetings (Eingang A).
              const door =
                section.id === "meetings" ||
                (section.id === "search" && !byId.has("meetings"));
              return (
                <React.Fragment key={section.id}>
                  <button
                    type="button"
                    aria-current={lit ? "page" : undefined}
                    onClick={() => onSectionChange(section.id)}
                    className={`flex items-center gap-2.5 h-8 px-2.5 w-full rounded-lg text-start text-[13.5px] cursor-pointer transition-colors focus:outline-none focus-visible:ring-1 focus-visible:ring-logo-primary ${
                      lit
                        ? "bg-line text-text font-medium"
                        : "text-ink-2 hover:bg-wash hover:text-text"
                    }`}
                  >
                    <Icon width={16} height={16} className="shrink-0" />
                    <span className="truncate">{t(section.labelKey)}</span>
                    {section.id === "search" && (
                      <span className="ms-auto">
                        <Kbd>{mac ? "⌘K" : "Ctrl+K"}</Kbd>
                      </span>
                    )}
                    {section.id === "meetings" && recording && (
                      <span
                        role="img"
                        aria-label={t("meetings.recording")}
                        className="vb-pulse ms-auto size-2 shrink-0 rounded-full"
                        style={{ background: "var(--vb-rec)" }}
                      />
                    )}
                  </button>
                  {door && (
                    <button
                      type="button"
                      data-testid="notes-space-door"
                      onClick={() => openNotesSpace(true)}
                      className="flex items-center gap-2.5 h-8 px-2.5 w-full rounded-lg text-start text-[13.5px] cursor-pointer transition-colors text-ink-2 hover:bg-wash hover:text-text focus:outline-none focus-visible:ring-1 focus-visible:ring-logo-primary"
                    >
                      <FileText width={16} height={16} className="shrink-0" />
                      <span className="truncate">{t("sidebar.notes")}</span>
                      <span className="ms-auto">
                        <Kbd>{mac ? "⇧⌘N" : "Ctrl+Shift+N"}</Kbd>
                      </span>
                    </button>
                  )}
                </React.Fragment>
              );
            })}
          </div>
        ))}
      </div>
      <button
        type="button"
        onClick={() => void openUrl(SPONSOR_URL)}
        className="group mt-auto flex items-center gap-2.5 h-8 px-2.5 w-full rounded-lg text-start text-[13.5px] cursor-pointer transition-colors text-ink-2 hover:bg-wash hover:text-text focus:outline-none focus-visible:ring-1 focus-visible:ring-logo-primary"
      >
        <Heart
          width={16}
          height={16}
          className="shrink-0 transition-colors group-hover:text-[#db61a2]"
        />
        <span className="truncate">{t("sokki.nav.sponsor")}</span>
      </button>
      <button
        type="button"
        data-testid="join-slack"
        onClick={() => void joinSlack(t("sokki.nav.slackFailed"))}
        className="group flex items-center gap-2.5 h-8 px-2.5 w-full rounded-lg text-start text-[13.5px] cursor-pointer transition-colors text-ink-2 hover:bg-wash hover:text-text focus:outline-none focus-visible:ring-1 focus-visible:ring-logo-primary"
      >
        <Slack width={16} height={16} className="shrink-0" />
        <span className="truncate">{t("sokki.nav.slack")}</span>
      </button>
    </nav>
  );
};
