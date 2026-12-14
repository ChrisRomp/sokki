import React, { useCallback, useEffect, useRef, useState } from "react";
import { FixWordLayer } from "./FixWord";
import { useTranslation } from "react-i18next";
import {
  AlertTriangle,
  ArrowLeft,
  FolderOpen,
  Loader2,
  Mic,
  Pencil,
  RotateCcw,
  Settings,
  Trash2,
} from "lucide-react";
import { open as openDialog } from "@tauri-apps/plugin-dialog";
import { openUrl } from "@tauri-apps/plugin-opener";
import {
  languageModelName,
  selectedLanguageModel,
} from "../models/LanguageModels";
import { useModelsTab } from "@/stores/modelsTabStore";
import { SummaryActions } from "./SummaryActions";
import { NotesModelLine } from "./NotesModelLine";
import {
  ReaderToolbar,
  SummaryView,
  TranscriptView,
  lineAt,
  parseTranscriptLine,
  stampSeconds,
  useMailPreview,
  useMeetingNote,
} from "./MeetingDetails";
import { PlayFrom } from "./PlayFrom";
import {
  byDay,
  dayHeader,
  meetingPlace,
  isDateTitle,
  minutes,
  otherSpeakers,
  readerWhen,
  time,
} from "./meetingDates";
import { deleteBlock, listOrder, useMeetingStore } from "@/stores/meetingStore";
import { usePressAway } from "@/hooks/usePressAway";
import { notify } from "@/stores/noticeStore";
import { useFormatLocale } from "./useFormatLocale";
import { PhoneLink } from "./PhoneLink";
import { MailSettings } from "./MailSettings";
import { useOsType } from "@/hooks/useOsType";
import { SpeakerChips } from "./SpeakerChips";
import { MailWaitingLine } from "./MailWaiting";
import { LiveTranscript, SampleCard, SampleTag } from "./SampleMeeting";
import {
  CombinedView,
  LiveColumn,
  NotesEditor,
  rememberView,
  rememberedView,
  ViewSwitch,
  type NoteView,
} from "./OwnNotes";
import { SlackHuddles } from "./SlackHuddles";
import { RecordingStart, REMINDERS_ANCHOR } from "./RecordingStart";
import { CHAT_NOTICE_ANCHOR, ChatNoticeSetting } from "./ChatNotice";
import { CalendarSources } from "./CalendarSources";
import {
  commands,
  events,
  type LlmStatus,
  type MeetingNoteParts,
  type MeetingRecord,
  type MeetingSettings as MeetingSettingsType,
  type SummaryWait,
} from "@/bindings";
import { FixButton } from "@/lib/fix";
import { gigabytes } from "@/hooks/useSummaryModel";
import { CLI_INFO, isCli, useFoundClis } from "../models/CliModels";
import { useSettings } from "../../../hooks/useSettings";
import { formatDateTime } from "@/utils/dateFormat";
import { SettingsGroup } from "../../ui/SettingsGroup";
import { SettingContainer } from "../../ui/SettingContainer";
import { ToggleSwitch } from "../../ui/ToggleSwitch";
import { Switch } from "../../ui/Switch";
import { Input } from "../../ui/Input";
import { Button } from "../../ui/Button";
import { Dropdown } from "../../ui/Dropdown";
import { Tooltip } from "../../ui/Tooltip";

/** Opens Models → Language model (App switches section on this event). */
function openLanguageModels() {
  useModelsTab.getState().setTab("language");
  window.dispatchEvent(
    new CustomEvent("sokki-open-section", { detail: "models" }),
  );
}

/** A text field that saves when it loses focus or on Enter, not per keystroke. */
const SavedInput: React.FC<{
  value: string;
  onSave: (value: string) => void;
  placeholder?: string;
  type?: string;
  className?: string;
  ariaLabel?: string;
}> = ({ value, onSave, placeholder, type, className, ariaLabel }) => {
  const [draft, setDraft] = useState(value);
  useEffect(() => setDraft(value), [value]);
  const commit = () => {
    if (draft !== value) onSave(draft);
  };
  return (
    <Input
      value={draft}
      type={type}
      placeholder={placeholder}
      className={className}
      aria-label={ariaLabel}
      onChange={(e) => setDraft(e.target.value)}
      onBlur={commit}
      onKeyDown={(e) => {
        if (e.key === "Enter") commit();
      }}
    />
  );
};

/** Where "Support Sokki" leads; sokki.org/sponsor/ forwards to the sponsor page. */
const SUPPORT_URL = "https://sokki.org/sponsor/?s=line";

/**
 * The Sokki line under every summary, shown as it will read. On for
 * everyone; only a supporter (a supporter licence from €15, proven by a code) gets a
 * switch. Processing checks the stored code itself, so this only shows it.
 */
const SokkiLine: React.FC<{
  meetingSettings: MeetingSettingsType;
  save: (patch: Partial<MeetingSettingsType>) => Promise<void>;
}> = ({ meetingSettings, save }) => {
  const { t, i18n } = useTranslation();
  const [supporter, setSupporter] = useState(false);
  const [line, setLine] = useState("");
  const [entering, setEntering] = useState(false);
  const [invalid, setInvalid] = useState(false);
  const german = i18n.language.startsWith("de");
  useEffect(() => {
    void commands
      .isSupporterCode(meetingSettings.supporter_code)
      .then(setSupporter);
  }, [meetingSettings.supporter_code]);
  // The line drops "local, free" for a cloud model, so ask again on a change.
  useEffect(() => {
    void commands
      .sokkiLine(german)
      .then((l) => setLine(l ?? ""))
      .catch(() => setLine(""));
  }, [german, meetingSettings.llm_provider]);
  const enterCode = async (code: string) => {
    const c = code.trim();
    const ok = c !== "" && (await commands.isSupporterCode(c));
    setInvalid(c !== "" && !ok);
    if (ok) await save({ supporter_code: c });
  };
  const SITE = "sokki.org";
  const site = line.lastIndexOf(SITE);
  return (
    <div className="flex items-start justify-between gap-8 px-4 py-3">
      <div className="min-w-0 flex-1">
        <h3 className="text-[14px] font-medium leading-5">
          {t("meetings.settings.footer")}
        </h3>
        <p className="text-[12.5px] leading-[18px] text-ink-3 mt-0.5">
          {t("meetings.settings.footerDescription")}
        </p>
        <p className="mt-2 rounded-lg bg-wash px-3 py-2 text-[12.5px] leading-[18px] text-ink-2 select-text">
          {site < 0 ? (
            line
          ) : (
            <>
              {line.slice(0, site)}
              <span className="text-accent-ink">{SITE}</span>
              {line.slice(site + SITE.length)}
            </>
          )}
        </p>
        {supporter ? (
          <p className="text-[12.5px] leading-[18px] text-ink-3 mt-1.5">
            {t("meetings.settings.supporterThanks")}
          </p>
        ) : (
          <>
            <p className="text-[12.5px] leading-[18px] text-ink-3 mt-1.5">
              {t("meetings.settings.footerSupporters")}{" "}
              {!entering && (
                <button
                  type="button"
                  className="text-accent-ink hover:underline"
                  onClick={() => setEntering(true)}
                >
                  {t("meetings.settings.supporterEnter")}
                </button>
              )}
            </p>
            {entering && (
              <div className="mt-2 flex flex-wrap items-center gap-2">
                <SavedInput
                  value=""
                  placeholder="sokki-…"
                  ariaLabel={t("meetings.settings.supporterCode")}
                  className="w-[var(--vb-control-w)] h-[var(--vb-control-h)] text-[13px]"
                  onSave={(v) => void enterCode(v)}
                />
                <Button
                  variant="ghost"
                  size="sm"
                  onClick={() => void openUrl(SUPPORT_URL)}
                >
                  {t("meetings.settings.supporterLink")}
                </Button>
              </div>
            )}
            {invalid && (
              <p className="text-xs text-error mt-1">
                {t("meetings.settings.supporterCodeInvalid")}
              </p>
            )}
          </>
        )}
      </div>
      {supporter && (
        <div className="shrink-0 pt-0.5">
          <Switch
            checked={meetingSettings.footer_enabled}
            onChange={(v) => void save({ footer_enabled: v })}
            ariaLabel={t("meetings.settings.footer")}
          />
        </div>
      )}
    </div>
  );
};

/** One line of status under a meeting. */
const StatusLine: React.FC<{ record: MeetingRecord }> = ({ record }) => {
  const { t } = useTranslation();
  const s = record.status;
  if (s.kind === "recording") {
    return (
      <span className="flex items-center gap-2 text-sm text-error">
        <span className="inline-block h-2 w-2 rounded-full bg-red-500 animate-pulse" />
        {t("meetings.recording")}
      </span>
    );
  }
  if (s.kind === "processing") {
    const pct = s.progress != null ? ` ${Math.round(s.progress * 100)}%` : "";
    return (
      <span className="flex flex-col gap-0.5">
        <span className="flex items-center gap-2 text-sm text-ink-3">
          <Loader2 width={14} height={14} className="animate-spin" />
          {t(`meetings.stage.${s.stage}`, { defaultValue: s.stage })}
          {pct}
        </span>
        <span className="ps-[22px] text-xs text-ink-3">
          {t(record.sample ? "meetings.sample.soon" : "meetings.notesWhen")}
        </span>
      </span>
    );
  }
  if (s.kind === "done" && record.summary_updating) {
    // A speaker was named again: the summary follows in the background.
    return (
      <span
        data-summary-updating
        className="flex items-center gap-2 text-sm text-ink-3"
      >
        <Loader2 width={14} height={14} className="animate-spin" />
        {t("meetings.summaryUpdating")}
      </span>
    );
  }
  if (s.kind === "failed") {
    return (
      <span className="flex flex-wrap items-center gap-x-2 gap-y-1 text-sm text-warning select-text">
        <AlertTriangle width={14} height={14} className="shrink-0" />
        {s.error}
        {!record.audio_deleted && (
          <TryAgain onClick={() => void commands.reprocessMeeting(record.id)} />
        )}
      </span>
    );
  }
  return null;
};

/** A small "Try again" link after a problem's sentence. */
const TryAgain: React.FC<{ onClick: () => void; label?: string }> = ({
  onClick,
  label,
}) => {
  const { t } = useTranslation();
  return (
    <button
      type="button"
      onClick={onClick}
      className="inline-flex items-center gap-1 text-xs font-medium text-accent-ink hover:underline"
    >
      <RotateCcw width={12} height={12} />
      {label ?? t("meetings.tryAgain")}
    </button>
  );
};

/** Why a waiting summary hasn't come yet, asked again every 10 s while
 * the card shows it (`summary_wait`). */
const useSummaryWait = (waiting: boolean): SummaryWait | null => {
  const [wait, setWait] = useState<SummaryWait | null>(null);
  useEffect(() => {
    if (!waiting) return;
    let live = true;
    const ask = () =>
      commands
        .summaryWait()
        .then((w) => live && setWait(w))
        .catch(() => {});
    ask();
    const timer = setInterval(ask, 10_000);
    return () => {
      live = false;
      clearInterval(timer);
    };
  }, [waiting]);
  return waiting ? wait : null;
};

/** The waiting summary's line, saying what it waits for (first-impression,
 * 3.12.2026: a first meeting's summary waited 30 min for free memory with
 * only "follows once the language model is ready"). */
const waitLine = (
  t: ReturnType<typeof useTranslation>["t"],
  lang: string,
  wait: SummaryWait | null,
  fallback: string,
) => {
  if (wait?.reason === "memory")
    return wait.needed_bytes > 0 && wait.free_bytes > 0
      ? t("meetings.summaryWait.memory", {
          needed: gigabytes(wait.needed_bytes, lang),
          free: gigabytes(wait.free_bytes, lang),
        })
      : t("meetings.summaryWait.memoryUnknown");
  if (wait?.reason === "model" && wait.state === "model_missing")
    return t("meetings.summaryWait.downloading");
  return fallback;
};

/** The problems a done meeting had, one short sentence each. A missing
 * summary is the last line and gets a "Try again"; one that waits says
 * what for, and offers the person's signed-in Claude Code or Codex. */
const Warnings: React.FC<{ record: MeetingRecord }> = ({ record }) => {
  const { t, i18n } = useTranslation();
  const done = record.status.kind === "done";
  const waiting = done && record.summary_missing === "waiting";
  const wait = useSummaryWait(waiting);
  const { settings } = useSettings();
  const { found } = useFoundClis(waiting);
  const usesCli = isCli(settings?.meetings?.llm_provider ?? "");
  const cli =
    waiting && !usesCli
      ? (found?.find((c) => c.logged_in && c.provider === "claude_cli") ??
        found?.find((c) => c.logged_in))
      : undefined;
  if (record.warnings.length === 0) return null;
  const last = record.warnings.length - 1;
  return (
    <div className="space-y-0.5">
      {record.warnings.map((w, i) => (
        <div
          key={w}
          className="flex flex-wrap items-center gap-x-2 text-xs text-warning select-text"
        >
          {i === last && waiting ? waitLine(t, i18n.language, wait, w) : w}
          {record.warning_fixes?.[w] && (
            <FixButton fix={record.warning_fixes[w]!} />
          )}
          {i === last && record.summary_missing && done && (
            <TryAgain
              label={waiting ? t("meetings.summaryWait.tryNow") : undefined}
              onClick={() => void commands.summarizeMeeting(record.id)}
            />
          )}
          {i === last && cli && (
            <button
              type="button"
              onClick={() =>
                void commands.summarizeMeetingWith(record.id, cli.provider)
              }
              className="inline-flex items-center gap-1 text-xs font-medium text-accent-ink hover:underline"
            >
              {t("meetings.summaryWait.withCli", {
                name: CLI_INFO[cli.provider]?.name ?? cli.provider,
              })}
            </button>
          )}
        </div>
      ))}
    </div>
  );
};

/** The current language model, with a way to the Models page to change it. */
const ModelSetting: React.FC<{ meetingSettings: MeetingSettingsType }> = ({
  meetingSettings,
}) => {
  const { t } = useTranslation();
  const name = languageModelName(
    selectedLanguageModel(meetingSettings),
    t("meetings.lm.off"),
  );
  return (
    <SettingContainer
      title={t("meetings.settings.model")}
      description={t("meetings.settings.modelDescription")}
      grouped
    >
      <div className="flex items-center gap-2">
        <span className="text-sm text-ink-2">{name}</span>
        <Button size="sm" variant="secondary" onClick={openLanguageModels}>
          {t("meetings.settings.change")}
        </Button>
      </div>
    </SettingContainer>
  );
};

const VIDEO_RETENTION_CHOICES = [7, 30, 90, 365, 0] as const;

const KeepVideoSetting: React.FC<{
  days: number;
  onChange: (days: number) => void;
}> = ({ days, onChange }) => {
  const { t } = useTranslation();
  const labelFor = (d: number) => {
    if (d === 0) return t("meetings.settings.keepVideoForever");
    if (d === 365) return t("meetings.settings.keepVideoYear");
    return t("meetings.settings.keepVideoDays", { count: d });
  };
  const options = VIDEO_RETENTION_CHOICES.map((d) => ({
    value: String(d),
    label: labelFor(d),
  }));
  if (
    !VIDEO_RETENTION_CHOICES.includes(
      days as (typeof VIDEO_RETENTION_CHOICES)[number],
    )
  ) {
    options.unshift({
      value: String(days),
      label: labelFor(days),
    });
  }
  return (
    <SettingContainer
      title={t("meetings.settings.keepVideo")}
      description={t("meetings.settings.keepVideoDescription")}
      grouped
    >
      <div data-keep-video-days={days}>
        <Dropdown
          className="min-w-40"
          selectedValue={String(days)}
          options={options}
          onSelect={(v) => onChange(Number(v))}
        />
      </div>
    </SettingContainer>
  );
};

/** Everything that can be set for meetings; kept apart from the list. */
const MeetingSettingsView: React.FC<{
  meetingSettings: MeetingSettingsType;
  save: (patch: Partial<MeetingSettingsType>) => Promise<void>;
  onBack: () => void;
}> = ({ meetingSettings, save, onBack }) => {
  const { t } = useTranslation();
  // The call chat and the names from the call need the Mac's Accessibility;
  // Windows has neither yet. Screen videos are on both.
  const onMac = useOsType() === "macos";
  const notesDir = meetingSettings.notes_dir || "~/Documents/Sokki";
  const chooseFolder = async () => {
    const dir = await openDialog({ directory: true, multiple: false });
    if (typeof dir === "string" && dir) await save({ notes_dir: dir });
  };

  return (
    <div className="flex-1 min-h-0 overflow-y-auto px-8 py-6">
      <div className="max-w-3xl w-full mx-auto space-y-6">
        <Button
          variant="ghost"
          size="sm"
          onClick={onBack}
          className="inline-flex items-center gap-1.5"
        >
          <ArrowLeft width={14} height={14} />
          {t("meetings.back")}
        </Button>

        <RecordingStart meetingSettings={meetingSettings} save={save} />

        <CalendarSources />

        <SettingsGroup title={t("meetings.settings.notesTitle")}>
          <SettingContainer
            title={t("meetings.settings.notesDir")}
            description={t("meetings.settings.notesDirDescription")}
            grouped
          >
            <div className="flex items-center gap-2 min-w-0">
              <span
                className="text-sm text-ink-2 truncate max-w-56"
                title={notesDir}
              >
                {notesDir.replace(/^\/Users\/[^/]+/, "~")}
              </span>
              <Button
                size="sm"
                variant="secondary"
                onClick={() => void chooseFolder()}
                className="inline-flex items-center gap-1.5"
              >
                <FolderOpen width={14} height={14} />
                {t("meetings.settings.choose")}
              </Button>
            </div>
          </SettingContainer>
          <SettingContainer
            title={t("meetings.settings.userName")}
            description={t("meetings.settings.userNameDescription")}
            grouped
          >
            <SavedInput
              value={meetingSettings.user_name}
              className="w-[var(--vb-control-w)] h-[var(--vb-control-h)] text-[13px]"
              onSave={(v) => void save({ user_name: v.trim() || "Ich" })}
            />
          </SettingContainer>
          <KeepVideoSetting
            days={meetingSettings.keep_video_days ?? 90}
            onChange={(keep_video_days) => void save({ keep_video_days })}
          />
          {onMac && (
            <>
              <ChatNoticeSetting
                meetingSettings={meetingSettings}
                save={save}
              />
              <ToggleSwitch
                checked={meetingSettings.call_names_enabled}
                onChange={(v) => void save({ call_names_enabled: v })}
                label={t("meetings.settings.callNames")}
                description={t("meetings.settings.callNamesDescription")}
                grouped
              />
            </>
          )}
          <ToggleSwitch
            checked={meetingSettings.silence_hint_enabled}
            onChange={(v) => void save({ silence_hint_enabled: v })}
            label={t("meetings.settings.silenceHint")}
            description={t("meetings.settings.silenceHintDescription")}
            grouped
          />
          <SlackHuddles meetingSettings={meetingSettings} save={save} />
          <SokkiLine meetingSettings={meetingSettings} save={save} />
        </SettingsGroup>

        <SettingsGroup
          title={t("meetings.settings.aiTitle")}
          description={t("meetings.settings.aiDescription")}
        >
          <ModelSetting meetingSettings={meetingSettings} />
        </SettingsGroup>

        <MailSettings meetingSettings={meetingSettings} save={save} />

        <PhoneLink meetingSettings={meetingSettings} save={save} />
      </div>
    </div>
  );
};

/** Where the meeting took place, in the app's words. */
function usePlace(record: MeetingRecord): string | null {
  const { t } = useTranslation();
  if (record.sample) return t("meetings.sample.place");
  return meetingPlace(record, {
    phone: t("meetings.place.phone"),
    online: t("meetings.place.online"),
    inPerson: t("meetings.place.inPerson"),
  });
}

/** The title to show: the meeting's own, else "Google Meet, 10:00" (Robin,
 * 2026-11-24): while it records or is processed, and for a note without a
 * summary, whose title would only repeat the date ("Meeting 2026-11-24
 * 10:00"). */
function useShownTitle(record: MeetingRecord): string {
  const { t } = useTranslation();
  const dates = useFormatLocale();
  const place = usePlace(record);
  if (record.note_only) return record.title || t("meetings.note.untitled");
  if (record.title && !isDateTitle(record.title)) return record.title;
  if (record.sample) return t("meetings.sample.title");
  const at = time(new Date(Date.parse(record.started_at)), dates);
  return place
    ? t("meetings.placeholder", { place, time: at })
    : t("meetings.placeholderNoPlace", { time: at });
}

/** Who spoke besides the user, in words for screen readers: "Lea, Jonas
 * and 2 others". */
function useOthers(record: MeetingRecord, userName: string): string | null {
  const { t } = useTranslation();
  if (record.status.kind !== "done") return null;
  const { named, unnamed } = otherSpeakers(record.speakers, userName);
  const names = named.join(", ");
  if (named.length > 0 && unnamed > 0)
    return t("meetings.others.withOthers", { names, count: unnamed });
  if (named.length > 0) return names;
  if (unnamed > 0) return t("meetings.others.only", { count: unnamed });
  return null;
}

/** Who spoke besides the user, on the right of a row (variant V2, Robin
 * 2026-11-24): a circle with the initial of up to two named people, then
 * how many more; every name in a tooltip. */
const SpeakerCircles: React.FC<{ record: MeetingRecord; userName: string }> = ({
  record,
  userName,
}) => {
  const label = useOthers(record, userName);
  if (!label) return null;
  const me = userName.trim().toLowerCase();
  const all = record.speakers.filter((s) => s.trim().toLowerCase() !== me);
  const { named } = otherSpeakers(record.speakers, userName);
  const initials = named
    .slice(0, 2)
    .map((n) => Array.from(n.trim())[0]?.toUpperCase() ?? "?");
  const rest = all.length - initials.length;
  const circles =
    rest > 0
      ? [...initials, initials.length ? `+${rest}` : String(rest)]
      : initials;
  return (
    <Tooltip text={all.join(", ")} placement="below">
      <span className="flex shrink-0" aria-label={label} role="img">
        {circles.map((c, i) => (
          <span
            key={i}
            aria-hidden="true"
            className="size-5 grid place-items-center rounded-full border-2 bg-line text-[10px] font-semibold leading-none text-ink-2"
            style={{
              marginInlineStart: i ? -6 : 0,
              borderColor: "var(--vb-list)",
            }}
          >
            {c}
          </span>
        ))}
      </span>
    </Tooltip>
  );
};

/** One row of the list: title, then time · place · length (red while it
 * records; the day's header has the date); who spoke on the right. */
const ListItem: React.FC<{
  record: MeetingRecord;
  selected: boolean;
  userName: string;
  onSelect: () => void;
  onMenu: (x: number, y: number) => void;
}> = ({ record, selected, userName, onSelect, onMenu }) => {
  const { t, i18n } = useTranslation();
  const dates = useFormatLocale();
  const at = new Date(Date.parse(record.started_at));
  const rec = record.status.kind === "recording";
  const place = usePlace(record);
  const shown = useShownTitle(record);
  const meta = rec
    ? [t("meetings.recording"), place].filter(Boolean).join(" · ")
    : record.note_only
      ? [time(at, dates), t("meetings.note.kind")].join(" · ")
      : [time(at, dates), place, minutes(record.duration_s, i18n.language)]
          .filter(Boolean)
          .join(" · ");
  const guess = record.note_only
    ? !record.title
    : !record.title || isDateTitle(record.title) || record.title_provisional;
  // A pen for a typed note, a microphone for a meeting (design C).
  const Kind = record.note_only ? Pencil : Mic;
  return (
    <button
      type="button"
      aria-current={selected ? "true" : undefined}
      onClick={onSelect}
      onContextMenu={(e) => {
        e.preventDefault();
        onMenu(e.clientX, e.clientY);
      }}
      onKeyDown={(e) => {
        // The keyboard's way to the same menu.
        if (e.key === "ContextMenu" || (e.shiftKey && e.key === "F10")) {
          e.preventDefault();
          const r = e.currentTarget.getBoundingClientRect();
          onMenu(r.left + 24, r.bottom - 4);
        }
      }}
      data-meeting-row={record.id}
      data-kind={record.note_only ? "note" : "meeting"}
      className={`flex items-center gap-2 w-full px-2.5 py-2 rounded-lg text-start cursor-pointer focus:outline-none focus-visible:ring-1 focus-visible:ring-logo-primary ${selected ? "bg-line" : "hover:bg-wash"}`}
    >
      <Kind
        width={14}
        height={14}
        aria-hidden="true"
        className="shrink-0 self-start mt-[3px] text-ink-3"
      />
      <span className="flex flex-col gap-px min-w-0 flex-1">
        <span
          className={`text-[13px] truncate ${guess ? "font-medium text-ink-2" : "font-semibold text-text"}`}
        >
          {shown}
        </span>
        <span
          className={`text-[12px] truncate ${rec ? "font-medium" : "text-ink-3"}`}
          style={rec ? { color: "var(--vb-rec)" } : undefined}
        >
          {meta}
        </span>
      </span>
      <SpeakerCircles record={record} userName={userName} />
    </button>
  );
};

/** The reader's title. A click turns it into a field; Enter (or leaving
 * the field) saves, Esc cancels. A typed title is kept for good. */
const Title: React.FC<{
  record: MeetingRecord;
  title: string;
  onError: (e: string | null) => void;
}> = ({ record, title, onError }) => {
  const { t } = useTranslation();
  const [draft, setDraft] = useState<string | null>(null);
  // Shown at once, until the record catches up.
  const [saved, setSaved] = useState<string | null>(null);
  useEffect(() => setSaved(null), [record.title]);
  const shown = saved ?? title;
  const guess =
    saved === null &&
    (!record.title || isDateTitle(record.title) || record.title_provisional);
  const heading =
    "font-display text-title font-[650] leading-[1.15] tracking-[-0.015em]";

  const save = async () => {
    if (draft === null) return;
    const next = draft.split(/\s+/).join(" ").trim();
    setDraft(null);
    if (!next || next === shown) return;
    setSaved(next);
    const r = await commands.setMeetingTitle(record.id, next);
    if (r.status === "error") {
      setSaved(null);
      onError(r.error);
    }
  };

  if (draft !== null) {
    return (
      <div>
        <input
          id="meeting-title"
          autoFocus
          value={draft}
          aria-label={t("meetings.titleEdit")}
          onChange={(e) => setDraft(e.target.value)}
          onFocus={(e) => e.target.select()}
          onBlur={() => void save()}
          onKeyDown={(e) => {
            if (e.key === "Enter") void save();
            if (e.key === "Escape") setDraft(null);
          }}
          className={`${heading} w-full rounded-[10px] border border-logo-primary bg-wash px-2.5 py-1 -mx-2.5 -my-1 text-text focus:outline-none`}
        />
        <p className="mt-1.5 text-[12px] text-ink-3">
          {t("meetings.titleEditHint")}
        </p>
      </div>
    );
  }
  return (
    <h1 className={`${heading} group flex flex-wrap items-center gap-x-2.5`}>
      <button
        type="button"
        onClick={() => setDraft(shown)}
        title={t("meetings.titleEdit")}
        className={`text-start select-text cursor-text rounded-md focus:outline-none focus-visible:ring-1 focus-visible:ring-logo-primary ${guess ? "text-ink-2" : "text-text"}`}
      >
        {shown}
      </button>
      {record.title_provisional && saved === null && (
        <span className="text-[11px] font-medium tracking-normal font-sans text-ink-2 bg-wash rounded-md px-[7px] py-[3px]">
          {t("meetings.titleProvisional")}
        </span>
      )}
      <Pencil
        width={16}
        height={16}
        aria-hidden="true"
        className="text-ink-3 opacity-0 group-hover:opacity-100 transition-opacity"
      />
    </h1>
  );
};

/** The right side: one meeting with its summary and transcript. */
const Reader: React.FC<{
  record: MeetingRecord;
  hints: React.ReactNode;
  onChanged: () => void;
}> = ({ record, hints, onChanged }) => {
  const { t, i18n } = useTranslation();
  const dates = useFormatLocale();
  const { parts, error: noteError } = useMeetingNote(record);
  const mailPreview = useMailPreview(
    record,
    record.status.kind === "done" && !!record.mail_at,
  );
  const [error, setError] = useState<string | null>(null);
  useEffect(() => setError(null), [record.id]);
  const at = new Date(Date.parse(record.started_at));
  const title = useShownTitle(record);
  const rec = record.status.kind === "recording";
  const place = usePlace(record);
  const meta = [
    readerWhen(at, new Date(), dates, (g) => t(`meetings.group.${g}`)),
    rec ? null : minutes(record.duration_s, i18n.language),
    place,
  ]
    .filter(Boolean)
    .join(" · ");
  const shown = error ?? noteError;

  if (record.note_only)
    return <NoteReader record={record} title={title} onChanged={onChanged} />;

  return (
    <div className="flex-1 min-w-0 flex flex-col" data-meeting-page={record.id}>
      {rec ? (
        <div className="h-[52px] shrink-0" />
      ) : (
        <ReaderToolbar
          record={record}
          title={title}
          date={formatDateTime(String(at.getTime() / 1000), i18n.language)}
          onDeleted={onChanged}
          onError={setError}
        />
      )}
      <div className="flex-1 min-h-0 flex">
        <div className="flex-1 min-w-0 overflow-y-auto px-12 pt-1 pb-6">
          <div className="max-w-[720px] flex flex-col gap-3">
            {hints}
            <div>
              {record.sample && (
                <div className="mb-2 flex">
                  <SampleTag />
                </div>
              )}
              <Title record={record} title={title} onError={setError} />
              <div className="mt-1 text-[13px] text-ink-3">{meta}</div>
            </div>
            {rec && record.sample && <LiveTranscript record={record} />}
            <SpeakerChips record={record} title={title} onDone={onChanged} />
            <MailWaitingLine record={record} preview={mailPreview} />
            {!rec && <StatusLine record={record} />}
            <Warnings record={record} />
            {shown && <p className="text-xs text-error select-text">{shown}</p>}
            {rec && !record.sample && (
              <div className="mt-3">
                <NotesEditor record={record} autoFocus />
              </div>
            )}
            {parts && <NoteViews record={record} parts={parts} />}
          </div>
        </div>
        {rec && !record.sample && (
          <div className="w-[300px] shrink-0 border-s border-line px-6 pt-1 pb-6 flex flex-col min-h-0">
            <LiveColumn record={record} />
          </div>
        )}
      </div>
    </div>
  );
};

/** A note typed without a recording: the text, and "Aufnahme starten",
 * which makes a meeting of it (design C · Ordner, Robin 2026-11-29). */
const NoteReader: React.FC<{
  record: MeetingRecord;
  title: string;
  onChanged: () => void;
}> = ({ record, title, onChanged }) => {
  const { t } = useTranslation();
  const dates = useFormatLocale();
  const recording = useMeetingStore((s) => s.recording);
  const busy = useMeetingStore((s) => s.busy);
  const startFromNote = useMeetingStore((s) => s.startFromNote);
  const remove = useMeetingStore((s) => s.remove);
  const [error, setError] = useState<string | null>(null);
  const at = new Date(Date.parse(record.started_at));
  const meta = [
    readerWhen(at, new Date(), dates, (g) => t(`meetings.group.${g}`)),
    t("meetings.note.kind"),
  ].join(" · ");
  return (
    <div className="flex-1 min-w-0 flex flex-col" data-meeting-page={record.id}>
      <div
        data-note-toolbar
        className="h-[52px] shrink-0 flex items-center justify-end gap-2 px-4"
      >
        {!recording && (
          <button
            type="button"
            disabled={busy}
            onClick={() => void startFromNote(record.id)}
            className="h-7 shrink-0 whitespace-nowrap inline-flex items-center gap-1.5 rounded-[10px] px-3 text-[13px] font-medium cursor-pointer disabled:opacity-60 focus:outline-none focus-visible:ring-1 focus-visible:ring-logo-primary bg-[color-mix(in_srgb,var(--vb-rec)_14%,transparent)] hover:bg-[color-mix(in_srgb,var(--vb-rec)_22%,transparent)]"
            style={{ color: "var(--vb-rec)" }}
          >
            <Mic width={16} height={16} />
            {t("meetings.note.startRecording")}
          </button>
        )}
        <button
          type="button"
          title={t("meetings.delete")}
          aria-label={t("meetings.delete")}
          onClick={() => void remove(record.id)}
          className="size-7 flex items-center justify-center rounded-lg text-ink-2 hover:bg-wash hover:text-text cursor-pointer focus:outline-none focus-visible:ring-1 focus-visible:ring-logo-primary"
        >
          <Trash2 width={16} height={16} />
        </button>
      </div>
      <div className="flex-1 min-h-0 overflow-y-auto px-12 pt-1 pb-6">
        <div className="max-w-[720px] flex flex-col gap-3">
          {/* Like Apple Notes: the first line is the title, shown once.
              A title typed by hand gets its own heading. */}
          <div>
            {record.title_by_hand && (
              <Title record={record} title={title} onError={setError} />
            )}
            <div className="mt-1 text-[13px] text-ink-3">{meta}</div>
          </div>
          {error && <p className="text-xs text-error select-text">{error}</p>}
          <NotesEditor
            record={record}
            autoFocus
            minRows={4}
            placeholder={t("meetings.note.placeholder")}
          />
          <p className="text-[12.5px] text-ink-3">{t("meetings.note.hint")}</p>
        </div>
      </div>
    </div>
  );
};

/** A finished meeting: Notizen | Kombiniert | AI-Zusammenfassung |
 * Transkript. Opens what the person chose last; "Kombiniert" when they
 * typed notes and haven't chosen yet. */
const NoteViews: React.FC<{
  record: MeetingRecord;
  parts: MeetingNoteParts;
}> = ({ record, parts }) => {
  const { t } = useTranslation();
  const title = useShownTitle(record);
  const combined = parts.combined ?? "";
  const hasNotes = combined.trim() !== "";
  const views: NoteView[] = hasNotes
    ? ["notes", "combined", "summary", "transcript"]
    : ["notes", "summary", "transcript"];
  const pick = (): NoteView => {
    const r = rememberedView();
    if (r && views.includes(r) && (hasNotes || r !== "notes")) return r;
    return hasNotes ? "combined" : "summary";
  };
  const [view, setView] = useState<NoteView>(pick);
  /** Transcript lines a summary point jumped to, highlighted there. */
  const [focus, setFocus] = useState<number[] | null>(null);
  useEffect(() => {
    setView(pick());
    setFocus(null);
  }, [record.id, hasNotes]);
  // A search result opened this meeting at a moment (the transcript
  // there), or at its own notes or summary.
  const jump = useMeetingStore((s) => s.jump);
  useEffect(() => {
    if (!jump || jump.id !== record.id) return;
    const to = jump.view ?? "transcript";
    const line =
      jump.startMs === null || to !== "transcript"
        ? null
        : lineAt(parts.transcript, jump.startMs / 1000);
    setFocus(line === null ? null : [line]);
    setView(to);
    useMeetingStore.getState().clearJump();
  }, [jump, record.id, parts.transcript]);
  const focusLine =
    focus?.length &&
    parseTranscriptLine(parts.transcript.split("\n")[Math.min(...focus)] ?? "");
  const cites = {
    meetingId: record.id,
    cites: parts.cites ?? [],
    transcript: parts.transcript,
    audio: !record.audio_deleted,
    onJump: (lines: number[]) => {
      // Not remembered: the next meeting opens where the person left it.
      setFocus(lines);
      setView("transcript");
    },
  };
  return (
    <div className="mt-3 flex flex-col gap-4">
      <ViewSwitch
        value={view}
        views={views}
        onChange={(v) => {
          setView(v);
          setFocus(null);
          rememberView(v);
        }}
      />
      {view === "notes" && <NotesEditor record={record} minRows={4} />}
      {view === "combined" && <CombinedView markdown={combined} />}
      <FixWordLayer meetingId={record.id}>
        {view === "summary" &&
          (parts.summary ? (
            <div data-fix-part="summary">
              <SummaryView
                markdown={parts.summary}
                cites={cites}
                stale={record.summary_redo === "running"}
                actions={
                  !record.sample &&
                  !record.summary_missing && (
                    <SummaryActions record={record} title={title} />
                  )
                }
              />
              <NotesModelLine record={record} />
            </div>
          ) : (
            <p className="text-[13px] text-ink-3">
              {t("meetings.details.noSummary")}
            </p>
          ))}
        {view === "transcript" && focusLine && !record.audio_deleted && (
          <PlayFrom
            className="self-start mb-4"
            meetingId={record.id}
            startS={stampSeconds(focusLine.stamp)}
          />
        )}
        {view === "transcript" && (
          <div data-fix-part="transcript">
            <TranscriptView text={parts.transcript} focus={focus} />
          </div>
        )}
      </FixWordLayer>
    </div>
  );
};

/** A row's right-click menu, like Finder's: "Delete". A meeting that
 * records or is processed can't go yet; the item says why. Deleting
 * follows the "…" menu: no question, gone at once (Robin, 2026-12-01). */
const RowMenu: React.FC<{
  record: MeetingRecord | null;
  x: number;
  y: number;
  onClose: () => void;
}> = ({ record, x, y, onClose }) => {
  const { t } = useTranslation();
  const remove = useMeetingStore((s) => s.remove);
  const ref = useRef<HTMLDivElement>(null);
  const [pos, setPos] = useState({ left: x, top: y });
  usePressAway(true, ref, onClose);
  useEffect(() => {
    // Inside the window, as a native menu opens.
    const el = ref.current;
    if (el) {
      const r = el.getBoundingClientRect();
      setPos({
        left: Math.max(4, Math.min(x, window.innerWidth - r.width - 4)),
        top: Math.max(4, Math.min(y, window.innerHeight - r.height - 4)),
      });
      el.querySelector<HTMLElement>("[role=menuitem]")?.focus();
    }
    const close = (e: Event) => {
      if (e.type === "keydown" && (e as KeyboardEvent).key !== "Escape") return;
      onClose();
    };
    window.addEventListener("keydown", close);
    window.addEventListener("blur", close);
    window.addEventListener("resize", close);
    document.addEventListener("scroll", close, true);
    return () => {
      window.removeEventListener("keydown", close);
      window.removeEventListener("blur", close);
      window.removeEventListener("resize", close);
      document.removeEventListener("scroll", close, true);
    };
  }, [x, y, onClose]);
  if (!record) return null;
  const block = deleteBlock(record);
  return (
    <div
      ref={ref}
      role="menu"
      aria-label={t("meetings.rowMenu")}
      onContextMenu={(e) => e.preventDefault()}
      className="fixed z-50 w-56 rounded-xl border border-line bg-background p-1 shadow-lg"
      style={pos}
    >
      <button
        type="button"
        role="menuitem"
        disabled={!!block}
        aria-describedby={block ? "row-menu-why" : undefined}
        onClick={() => {
          onClose();
          void remove(record.id).then((error) => {
            if (error)
              notify({ title: t("meetings.deleteFailed"), detail: error });
          });
        }}
        className="flex w-full items-start gap-2 rounded-lg px-2 py-1.5 text-[13px] text-start text-error enabled:hover:bg-wash enabled:cursor-pointer disabled:text-ink-3 focus:outline-none focus-visible:bg-wash"
      >
        <Trash2 width={16} height={16} className="shrink-0 mt-px" />
        <span className="flex flex-col gap-px">
          {record.note_only ? t("meetings.note.delete") : t("meetings.delete")}
          {block && (
            <span id="row-menu-why" className="text-[12px] text-ink-3">
              {t(`meetings.deleteBlocked.${block}`)}
            </span>
          )}
        </span>
      </button>
    </div>
  );
};

/** Meetings as a split view, like Mail: the list (288 px) grouped by day,
 * and the selected meeting beside it (design C1). Start and stop live in
 * the recording bar under every view. */
export const MeetingsSettings: React.FC = () => {
  const { t } = useTranslation();
  const dates = useFormatLocale();
  const { settings, refreshSettings } = useSettings();
  const meetings = useMeetingStore((s) => s.meetings);
  const loaded = useMeetingStore((s) => s.loaded);
  const reload = useMeetingStore((s) => s.reload);
  const selectedId = useMeetingStore((s) => s.selectedId);
  const select = useMeetingStore((s) => s.select);
  const folder = useMeetingStore((s) => s.folder);
  const [view, setView] = useState<"list" | "settings">(() =>
    window.location.hash.includes(REMINDERS_ANCHOR) ||
    window.location.hash.includes(CHAT_NOTICE_ANCHOR)
      ? "settings"
      : "list",
  );
  const [llm, setLlm] = useState<LlmStatus | null>(null);
  const [menu, setMenu] = useState<{ id: string; x: number; y: number } | null>(
    null,
  );
  const closeMenu = useCallback(() => setMenu(null), []);
  const meetingSettings = settings?.meetings as MeetingSettingsType | undefined;
  // Opening a meeting (a click on the recording pill) leaves the settings.
  useEffect(() => {
    const toList = () => setView("list");
    window.addEventListener("sokki-open-meeting", toList);
    return () => window.removeEventListener("sokki-open-meeting", toList);
  }, []);
  // A row's gear: the settings, at the reminder switch, or at the chat
  // notice choice (the chat row; `detail` "chat").
  useEffect(() => {
    const toSetting = (e: Event) => {
      const chat = (e as CustomEvent<string>).detail === "chat";
      window.location.hash = chat ? CHAT_NOTICE_ANCHOR : REMINDERS_ANCHOR;
      setView("settings");
      window.setTimeout(
        () =>
          window.dispatchEvent(
            new Event(
              chat ? "sokki-focus-chat-notice" : "sokki-focus-reminders",
            ),
          ),
        50,
      );
    };
    window.addEventListener("sokki-open-meeting-settings", toSetting);
    return () =>
      window.removeEventListener("sokki-open-meeting-settings", toSetting);
  }, []);

  useEffect(() => {
    if (view !== "list") return;
    void commands.meetingLlmStatus(false).then((r) => {
      if (r.status === "ok") setLlm(r.data);
    });
  }, [view, meetingSettings]);

  const save = async (patch: Partial<MeetingSettingsType>) => {
    if (!meetingSettings) return;
    await commands.setMeetingSettings({ ...meetingSettings, ...patch });
    await refreshSettings();
  };

  if (!meetingSettings) return null;

  if (view === "settings") {
    return (
      <MeetingSettingsView
        meetingSettings={meetingSettings}
        save={save}
        onBack={() => setView("list")}
      />
    );
  }

  const needsSetup =
    llm && !["ready", "off"].includes(llm.state) ? llm.state : null;

  const startOllama = async () => {
    await commands.startOllama();
    const r = await commands.meetingLlmStatus(false);
    if (r.status === "ok") setLlm(r.data);
  };

  const now = new Date();
  // A running meeting first, then newest first.
  const ordered = listOrder(meetings, folder);
  const selected =
    ordered.find((m) => m.id === selectedId) ?? ordered[0] ?? null;
  // One group per day, its header with the date (Robin, 2026-11-25).
  const groups = byDay(ordered, (m) => new Date(Date.parse(m.started_at))).map(
    ({ day, items }) => ({
      day,
      items,
      header: dayHeader(new Date(day), now, dates, (g, date) =>
        t(`meetings.group.${g}On`, { date }),
      ),
    }),
  );

  const hints = (
    <>
      {needsSetup === "not_running" && (
        <div className="flex flex-wrap items-center gap-x-2 gap-y-1 text-sm text-warning">
          <AlertTriangle width={14} height={14} className="shrink-0" />
          {t("meetings.lm.notRunning")}
          <Button
            size="sm"
            variant="secondary"
            onClick={() => void startOllama()}
          >
            {t("meetings.lm.startOllama")}
          </Button>
        </div>
      )}
      {needsSetup && needsSetup !== "not_running" && (
        <button
          type="button"
          onClick={openLanguageModels}
          className="flex items-center gap-2 text-sm text-warning text-start"
        >
          <AlertTriangle width={14} height={14} className="shrink-0" />
          {t("meetings.setupHint")}
        </button>
      )}
    </>
  );

  return (
    <div className="flex-1 min-h-0 flex">
      <div
        className="w-72 shrink-0 flex flex-col border-e border-line"
        style={{ background: "var(--vb-list)" }}
      >
        <div className="h-[52px] shrink-0 flex items-center justify-between ps-4 pe-3">
          <h1 className="font-display text-[17px] font-[650]">
            {t(`meetings.folder.${folder}`)}
          </h1>
          <div className="flex-1" />
          <button
            type="button"
            onClick={() => setView("settings")}
            title={t("meetings.settings.title")}
            aria-label={t("meetings.settings.title")}
            className="size-7 flex items-center justify-center rounded-lg text-ink-2 hover:bg-wash hover:text-text cursor-pointer focus:outline-none focus-visible:ring-1 focus-visible:ring-logo-primary"
          >
            <Settings width={16} height={16} />
          </button>
        </div>
        <div className="flex-1 min-h-0 overflow-y-auto px-2 pb-3">
          {loaded && ordered.length === 0 && (
            <p className="px-2 py-3 text-[13px] text-ink-3">
              {folder === "notes"
                ? t("meetings.note.emptyNotes")
                : t("meetings.empty")}
            </p>
          )}
          {groups.map(({ day, items, header }) => (
            <section key={day} aria-label={header}>
              <h2 className="px-2 pt-3 pb-1 text-[12px] font-medium text-ink-3">
                {header}
              </h2>
              {items.map((m) => (
                <ListItem
                  key={m.id}
                  record={m}
                  userName={meetingSettings.user_name}
                  selected={selected?.id === m.id}
                  onSelect={() => select(m.id)}
                  onMenu={(x, y) => setMenu({ id: m.id, x, y })}
                />
              ))}
            </section>
          ))}
        </div>
      </div>
      {menu && (
        <RowMenu
          key={`menu-${menu.id}`}
          record={meetings.find((m) => m.id === menu.id) ?? null}
          x={menu.x}
          y={menu.y}
          onClose={closeMenu}
        />
      )}
      {selected ? (
        <Reader
          key={selected.id}
          record={selected}
          hints={hints}
          onChanged={() => void reload()}
        />
      ) : (
        <div className="flex-1 min-w-0 overflow-y-auto px-12 pt-[52px] pb-6 flex flex-col gap-4">
          {/* The card says what the sample needs, setup hints included. */}
          {loaded && folder !== "notes" && (
            <SampleCard
              llmReady={llm?.state === "ready"}
              onSetUp={openLanguageModels}
            />
          )}
        </div>
      )}
    </div>
  );
};
