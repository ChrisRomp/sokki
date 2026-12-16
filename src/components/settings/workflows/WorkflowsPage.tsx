import React, { useCallback, useEffect, useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import {
  ArrowUp,
  BellRing,
  Bot,
  Lock,
  Check,
  ChevronDown,
  ChevronUp,
  Copy,
  FileText,
  Inbox,
  Loader2,
  Mail,
  MessageSquare,
  Mic,
  NotebookPen,
  Plus,
  Settings,
  Sparkles,
  SquareTerminal,
  X,
} from "lucide-react";
import {
  commands,
  type ChatMsg,
  type ChatReply,
  type HookRow,
  type MeetingSettings,
  type WaitingItem,
  type WorkflowsView,
} from "@/bindings";
import { useSettings } from "@/hooks/useSettings";
import { notify } from "@/stores/noticeStore";
import { Button } from "../../ui/Button";
import { Switch } from "../../ui/Switch";
import { HookDetails, TasksDetails } from "./WorkflowDetails";
import { ChatNoticeChoice } from "../meetings/ChatNotice";
import { useOsType } from "@/hooks/useOsType";

/** Workflows (card workflows-page, design E2, Robin 2026-12-02): on the
 * left everything Sokki does by itself, grouped by when, as a flow with a
 * switch per step: the built-in steps (the same meeting settings as
 * Settings › Meetings), "Aufgaben abarbeiten lassen", and the person's own
 * hooks from hooks.toml. On the right, a panel: "Neuer Workflow" (the
 * person's Claude Code or Codex writes a hook, switched off, and tests it;
 * the person switches it on) or what waits for approval.
 *
 * Design G (Robin 3.12.2026, built 6.12.): a box on top says every workflow
 * is the person's to change and hands them a prompt for their own AI tool;
 * a gear on "Aufgaben abarbeiten lassen" and on every own hook opens it as
 * it stands (command, flags, prompt; or its hooks.toml entry). Sokki's
 * built-in steps have no gear. What the agent prepared opens from "2
 * prüfen" on the tasks row; the separate "Du gibst frei" row is gone. */

type Panel = { kind: "chat" } | null;

const AFTER_MEETING = [
  "meeting.note_ready",
  "meeting.recorded",
  "meeting.speakers_named",
];
const AT_START = ["meeting.started"];
const BEFORE_MEETING = ["calendar.upcoming"];
/** The reminder's leads, in seconds (`meeting_mail::reminder::LEADS_S`). */
export const REMINDER_LEADS = [60, 180, 300, 600];
const DICTATION = ["dictation.started", "dictation.done"];

const POLL_MS = 4000;

/** A dot on the rail and the card next to it. */
const Step: React.FC<{
  dot: "on" | "off" | "me" | "draft";
  last?: boolean;
  hero?: boolean;
  draft?: boolean;
  icon: React.ReactNode;
  title: React.ReactNode;
  tag?: React.ReactNode;
  sub: React.ReactNode;
  right?: React.ReactNode;
  testId?: string;
  /** Left of the rail: when it runs ("−3 Min."), before a meeting. */
  time?: string;
  /** Unfolded under the gear: shown inside the card, under its row. */
  open?: boolean;
  children?: React.ReactNode;
}> = ({
  dot,
  last,
  hero,
  draft,
  icon,
  title,
  tag,
  sub,
  right,
  testId,
  time,
  open,
  children,
}) => {
  const dotClass =
    dot === "on"
      ? "bg-logo-primary border-logo-primary"
      : dot === "me"
        ? "bg-[#9fe0b4] border-[#9fe0b4]"
        : dot === "draft"
          ? "border-dashed border-logo-primary bg-transparent"
          : "border-ink-3 bg-transparent";
  return (
    <div className="grid grid-cols-[22px_1fr] gap-3" data-workflow={testId}>
      <div className="relative flex flex-col items-center">
        {time && (
          <span
            className="absolute end-[26px] top-[14px] text-[11px] font-semibold text-ink-3 whitespace-nowrap tabular-nums"
            data-workflow-time
          >
            {time}
          </span>
        )}
        <span
          className={`mt-[19px] size-3 rounded-full border-2 shrink-0 ${dotClass}`}
        />
        {!last && <span className="flex-1 w-0.5 bg-line mt-1" />}
      </div>
      <div className="pb-2 min-w-0">
        <div
          className={`rounded-xl border ${
            draft
              ? "border-dashed border-logo-primary/70 bg-logo-primary/5"
              : open
                ? "border-logo-primary/70 bg-wash"
                : hero
                  ? "border-logo-primary/45 bg-logo-primary/10"
                  : "border-line bg-wash"
          }`}
        >
          <div className="flex items-center gap-3 px-3 py-2">
            <span className="size-7 shrink-0 rounded-lg bg-wash grid place-items-center text-ink-2">
              {icon}
            </span>
            <div className="flex-1 min-w-0">
              <div className="flex items-center gap-2 min-w-0">
                <span className="text-[13.5px] font-semibold truncate">
                  {title}
                </span>
                {tag}
              </div>
              <div className="text-[12px] text-ink-3 truncate">{sub}</div>
            </div>
            {right && (
              <div className="flex items-center gap-2 shrink-0">{right}</div>
            )}
          </div>
          {open && children && (
            <div
              className="border-t border-line ps-[52px] pe-3 pt-3 pb-3.5"
              data-workflow-details
            >
              {children}
            </div>
          )}
        </div>
      </div>
    </div>
  );
};

const Tag: React.FC<{ blue?: boolean; children: React.ReactNode }> = ({
  blue,
  children,
}) => (
  <span
    className={`inline-flex items-center h-[18px] px-1.5 rounded-full text-[11px] shrink-0 ${
      blue ? "bg-logo-primary/15 text-[#bcd3ff]" : "bg-wash text-ink-2"
    }`}
  >
    {children}
  </span>
);

const GroupHead: React.FC<{ children: React.ReactNode }> = ({ children }) => (
  <div className="mt-4 mb-1.5 text-[11px] font-semibold tracking-[.04em] uppercase text-ink-3">
    {children}
  </div>
);

/** The gear that unfolds a workflow as it stands (design G). */
const Gear: React.FC<{
  open: boolean;
  label: string;
  onClick: () => void;
}> = ({ open, label, onClick }) => (
  <button
    type="button"
    aria-label={label}
    aria-expanded={open}
    onClick={onClick}
    data-workflow-gear
    className={`size-7 grid place-items-center rounded-lg cursor-pointer text-ink-2 hover:text-text hover:bg-line/60 focus:outline-none focus-visible:ring-1 focus-visible:ring-logo-primary ${
      open ? "border border-logo-primary/70 bg-logo-primary/10 text-text" : ""
    }`}
  >
    <Settings size={15} />
  </button>
);

export const WorkflowsPage: React.FC = () => {
  // The call-chat notice writes into the call app through macOS
  // Accessibility; Windows has no such row (yet).
  const osType = useOsType();
  const mac = osType === "macos";
  const { t, i18n } = useTranslation();
  const { settings, refreshSettings } = useSettings();
  const ms = settings?.meetings as MeetingSettings | undefined;
  const [view, setView] = useState<WorkflowsView | null>(null);
  const [panel, setPanel] = useState<Panel>(null);
  const [draft, setDraft] = useState<string | null>(null);
  // The workflow unfolded under its gear: "tasks" or a hook's name.
  const [gear, setGear] = useState<string | null>(null);
  const toggle = (id: string) => setGear((g) => (g === id ? null : id));

  const load = useCallback(async () => {
    const r = await commands.workflowsView();
    if (r.status === "ok") setView(r.data);
  }, []);
  useEffect(() => {
    void load();
    const id = window.setInterval(() => void load(), POLL_MS);
    return () => window.clearInterval(id);
  }, [load]);

  const save = async (patch: Partial<MeetingSettings>) => {
    if (!ms) return;
    await commands.setMeetingSettings({ ...ms, ...patch });
    await refreshSettings();
  };

  const apply = (
    r:
      | { status: "ok"; data: WorkflowsView }
      | { status: "error"; error: string },
  ) => {
    if (r.status === "ok") setView(r.data);
    else notify({ title: r.error, level: "error" });
  };

  const setHook = async (name: string, on: boolean) => {
    // Show it at once; the file follows.
    setView((v) =>
      v
        ? {
            ...v,
            hooks: v.hooks.map((h) =>
              h.name === name ? { ...h, enabled: on } : h,
            ),
          }
        : v,
    );
    apply(await commands.workflowsSetHook(name, on));
  };

  const setTasks = async (on: boolean, agent: string) => {
    setView((v) => (v ? { ...v, tasks: { ...v.tasks, on, agent } } : v));
    apply(await commands.workflowsSetTasks(on, agent));
  };

  const connectSlack = async () => {
    const r = await commands.slackConnect();
    if (r.status === "ok") {
      await save({ slack_post_huddles: true });
      void load();
    } else if (!r.error.includes("cancelled")) {
      notify({ title: r.error, level: "error" });
    }
  };

  if (!view || !ms) return null;

  const agentLabel =
    view.agents.find((a) => a.id === view.tasks.agent)?.label ?? "Claude Code";
  const anyAgent = view.agents.some((a) => a.installed);
  const company =
    view.tasks.agent === "codex"
      ? "OpenAI"
      : view.tasks.agent === "copilot"
        ? "GitHub"
        : "Anthropic";
  const waiting = view.waiting;

  const minutes = (seconds: number) =>
    Number.isInteger(seconds / 60)
      ? seconds / 60
      : Math.round((seconds / 60) * 10) / 10;
  const minusMinutes = (seconds: number) =>
    t("workflows.minusMinutes", {
      n: minutes(seconds).toLocaleString(i18n.language),
    });

  const hookRow = (h: HookRow, last: boolean) => {
    const isDraft = draft === h.name && !h.enabled;
    const when = h.on === "schedule" && h.cron ? `${h.cron} · ` : "";
    const lastRun =
      h.last_status && h.last_at
        ? h.last_status === "ok"
          ? t("workflows.lastOk", {
              when: new Date(h.last_at).toLocaleString(i18n.language, {
                day: "numeric",
                month: "short",
                hour: "2-digit",
                minute: "2-digit",
              }),
            })
          : t("workflows.lastFailed")
        : null;
    return (
      <Step
        key={h.name}
        testId={h.name}
        time={h.before_s != null ? minusMinutes(h.before_s) : undefined}
        dot={isDraft ? "draft" : h.enabled ? "on" : "off"}
        draft={isDraft}
        last={last}
        icon={<SquareTerminal size={15} />}
        title={h.name}
        tag={
          <Tag blue={isDraft}>
            {isDraft ? t("workflows.draft") : t("workflows.ownHook")}
          </Tag>
        }
        sub={`${when}${h.run}`}
        open={gear === h.name}
        right={
          <>
            {lastRun && (
              <span
                className={`text-[12px] ${h.last_status === "ok" ? "text-[#9fe0b4]" : "text-error"}`}
              >
                {lastRun}
              </span>
            )}
            <Gear
              open={gear === h.name}
              label={t("workflows.gear", { name: h.name })}
              onClick={() => toggle(h.name)}
            />
            <Switch
              checked={h.enabled}
              onChange={(v) => void setHook(h.name, v)}
              ariaLabel={h.name}
            />
          </>
        }
      >
        <HookDetails hook={h} file={view.hooks_file} lastRun={lastRun} />
      </Step>
    );
  };

  const beforeHooks = view.hooks
    .filter((h) => BEFORE_MEETING.includes(h.on))
    .sort((a, b) => (b.before_s ?? 0) - (a.before_s ?? 0));
  const lead = REMINDER_LEADS.includes(ms.reminder_lead_s)
    ? ms.reminder_lead_s
    : 180;
  const meetingHooks = view.hooks.filter((h) => AFTER_MEETING.includes(h.on));
  const startHooks = view.hooks.filter((h) => AT_START.includes(h.on));
  const dictationHooks = view.hooks.filter((h) => DICTATION.includes(h.on));
  const scheduleHooks = view.hooks.filter((h) => h.on === "schedule");
  const otherHooks = view.hooks.filter(
    (h) =>
      ![
        ...BEFORE_MEETING,
        ...AFTER_MEETING,
        ...AT_START,
        ...DICTATION,
        "schedule",
      ].includes(h.on),
  );

  return (
    <div className="flex-1 min-h-0 flex">
      <div className="flex-1 min-w-0 overflow-y-auto">
        <div className="max-w-[760px] mx-auto px-10 pt-6 pb-10">
          <div className="flex items-center gap-4">
            <h1 className="flex-1 min-w-0 font-display text-[26px] font-[650] leading-tight">
              {t("workflows.title")}
            </h1>
            {/* Whole pixels: size="sm" lands on 11.25px text at the 15px
                root and blurs. The plus has 2px of air inside its box, so
                the left padding is 2px less to look even. */}
            <Button
              onClick={() => setPanel({ kind: "chat" })}
              data-testid="workflows-new"
              className="!py-0 !pl-[10px] !pr-[12px] h-[30px] !text-[13px] leading-none inline-flex items-center gap-[6px] shrink-0"
            >
              <Plus size={15} strokeWidth={2.25} aria-hidden="true" />
              {t("workflows.new")}
            </Button>
          </div>
          <p className="text-[14px] text-ink-2 mt-1">
            {t("workflows.subtitle")}
          </p>

          {view.hooks_error && (
            <p className="mt-4 rounded-lg px-3 py-2 text-[12.5px] bg-error/10 text-error">
              {t("workflows.hooksBroken", { error: view.hooks_error })}
            </p>
          )}

          <InfoBox view={view} />

          <GroupHead>{t("workflows.beforeMeeting")}</GroupHead>
          {beforeHooks.map((h) => hookRow(h, false))}
          <Step
            testId="reminder"
            time={minusMinutes(lead)}
            dot={ms.reminders_enabled ? "on" : "off"}
            last
            icon={<BellRing size={15} />}
            title={t("workflows.reminder")}
            sub={t("workflows.reminderSub")}
            right={
              <>
                <select
                  aria-label={t("meetings.settings.reminderLead")}
                  className="h-6 rounded-md bg-wash text-[12px] px-1.5 cursor-pointer"
                  value={lead}
                  onChange={(e) =>
                    void save({ reminder_lead_s: Number(e.target.value) })
                  }
                >
                  {REMINDER_LEADS.map((s) => (
                    <option key={s} value={s}>
                      {t("meetings.settings.reminderLeadOption", {
                        n: s / 60,
                      })}
                    </option>
                  ))}
                </select>
                <Switch
                  checked={ms.reminders_enabled}
                  onChange={(v) => void save({ reminders_enabled: v })}
                  ariaLabel={t("workflows.reminder")}
                />
              </>
            }
          />
          <div
            className="flex items-center gap-2.5 mt-3.5 -mb-1.5 text-[11.5px] text-ink-3"
            data-workflow-meeting-starts
          >
            <span className="flex-1 h-px bg-line" />
            {t("workflows.meetingStarts")}
            <span className="flex-1 h-px bg-line" />
          </div>

          {(mac || startHooks.length > 0) && (
            <GroupHead>{t("workflows.atStart")}</GroupHead>
          )}
          {mac && (
            <Step
              testId="chat_notice"
              dot={(ms.chat_notice ?? "never") !== "never" ? "on" : "off"}
              last={startHooks.length === 0}
              icon={<MessageSquare size={15} />}
              title={t("workflows.chatNotice")}
              sub={t("workflows.chatNoticeSub")}
              right={
                <ChatNoticeChoice
                  mode={ms.chat_notice ?? "never"}
                  onChange={(chat_notice) => void save({ chat_notice })}
                />
              }
            />
          )}
          {startHooks.map((h, i) => hookRow(h, i === startHooks.length - 1))}

          <GroupHead>{t("workflows.afterMeeting")}</GroupHead>
          <Step
            dot="on"
            icon={<FileText size={15} />}
            title={t("workflows.noteReady")}
            sub={t("workflows.noteReadySub")}
            right={
              <span className="text-[12px] text-ink-3">
                {t("workflows.always")}
              </span>
            }
          />
          <Step
            testId="mail_notes"
            dot={ms.mail_notes_auto ? "on" : "off"}
            icon={<Mail size={15} />}
            title={t("workflows.mail")}
            sub={t("workflows.mailSub", {
              via: view.gmail
                ? "Gmail"
                : osType === "windows"
                  ? "Outlook"
                  : "Apple Mail",
            })}
            right={
              <Switch
                checked={ms.mail_notes_auto}
                onChange={(v) => {
                  void save({ mail_notes_auto: v, mail_notes_auto_set: true });
                  // Turning it on is the moment to ask for the calendar and Mail.
                  if (v) void commands.mailSetup();
                }}
                ariaLabel={t("workflows.mail")}
              />
            }
          />
          {view.slack_available && (
            <Step
              testId="slack_huddle"
              dot={view.slack_connected && ms.slack_post_huddles ? "on" : "off"}
              icon={<MessageSquare size={15} />}
              title={t("workflows.slack")}
              sub={t("workflows.slackSub")}
              right={
                view.slack_connected ? (
                  <Switch
                    checked={ms.slack_post_huddles}
                    onChange={(v) => void save({ slack_post_huddles: v })}
                    ariaLabel={t("workflows.slack")}
                  />
                ) : (
                  <Button
                    size="sm"
                    variant="secondary"
                    onClick={() => void connectSlack()}
                  >
                    {t("workflows.slackConnect")}
                  </Button>
                )
              }
            />
          )}
          <Step
            testId="tasks"
            hero
            dot={view.tasks.on ? "on" : "off"}
            icon={<Bot size={15} />}
            title={t("workflows.tasks")}
            tag={<Tag blue>{t("workflows.default")}</Tag>}
            sub={
              anyAgent
                ? t("workflows.tasksSub", { agent: agentLabel, company })
                : t("workflows.tasksNoAgent")
            }
            right={
              <>
                {view.agents.filter((a) => a.installed).length > 1 && (
                  <select
                    aria-label={t("workflows.agent")}
                    className="h-6 rounded-md bg-wash text-[12px] px-1.5 cursor-pointer"
                    value={view.tasks.agent}
                    onChange={(e) =>
                      void setTasks(view.tasks.on, e.target.value)
                    }
                  >
                    {view.agents
                      .filter((a) => a.installed)
                      .map((a) => (
                        <option key={a.id} value={a.id}>
                          {a.label}
                        </option>
                      ))}
                  </select>
                )}
                {waiting.length > 0 && (
                  <Button
                    size="sm"
                    // What waits is checked at its task on Aufgaben
                    // (Robin 2026-12-10), not in a panel here.
                    onClick={() =>
                      window.dispatchEvent(
                        new CustomEvent("sokki-open-section", {
                          detail: "tasks",
                        }),
                      )
                    }
                    data-testid="workflows-review"
                    className="!py-0 !px-2.5 h-[26px] !text-[12.5px] leading-none inline-flex items-center gap-1.5"
                  >
                    <Inbox size={13} aria-hidden="true" />
                    {t("workflows.reviewOnTasks", { count: waiting.length })}
                  </Button>
                )}
                <Gear
                  open={gear === "tasks"}
                  label={t("workflows.gear", { name: t("workflows.tasks") })}
                  onClick={() => toggle("tasks")}
                />
                <Switch
                  checked={view.tasks.on}
                  disabled={!anyAgent}
                  onChange={(v) => void setTasks(v, view.tasks.agent)}
                  ariaLabel={t("workflows.tasks")}
                />
              </>
            }
            open={gear === "tasks"}
          >
            <TasksDetails view={view} />
          </Step>
          {meetingHooks.map((h, i) =>
            hookRow(h, i === meetingHooks.length - 1),
          )}

          {dictationHooks.length > 0 && (
            <>
              <GroupHead>{t("workflows.afterDictation")}</GroupHead>
              {dictationHooks.map((h, i) =>
                hookRow(h, i === dictationHooks.length - 1),
              )}
            </>
          )}
          {scheduleHooks.length > 0 && (
            <>
              <GroupHead>{t("workflows.onSchedule")}</GroupHead>
              {scheduleHooks.map((h, i) =>
                hookRow(h, i === scheduleHooks.length - 1),
              )}
            </>
          )}
          {otherHooks.length > 0 && (
            <>
              <GroupHead>{t("workflows.other")}</GroupHead>
              {otherHooks.map((h, i) =>
                hookRow(h, i === otherHooks.length - 1),
              )}
            </>
          )}

          <div className="mt-8 flex flex-col gap-3 text-[12.5px] leading-[18px] text-ink-3">
            <SkillHint />
            <p className="flex gap-2.5">
              <SquareTerminal size={14} className="shrink-0 mt-0.5" />
              <span>
                {t("workflows.fileHint")}{" "}
                <span className="font-mono text-[12px]">{view.hooks_file}</span>
              </span>
            </p>
          </div>
        </div>
      </div>
      {panel && (
        <aside
          className="w-[400px] shrink-0 border-s border-line flex flex-col"
          style={{ background: "var(--vb-sidebar)" }}
          data-testid="workflows-panel"
        >
          <div className="flex items-center gap-2 px-[18px] pt-4 pb-1.5">
            <span className="flex-1 text-[14px] font-semibold">
              {t("workflows.new")}
            </span>
            <button
              type="button"
              aria-label={t("workflows.close")}
              className="size-6 grid place-items-center rounded-md text-ink-3 hover:text-text hover:bg-wash cursor-pointer"
              onClick={() => setPanel(null)}
            >
              <X size={14} />
            </button>
          </div>
          <ChatPanel
            view={view}
            onDraft={(name) => {
              setDraft(name);
              void load();
            }}
            onChanged={setView}
          />
        </aside>
      )}
    </div>
  );
};

/** The five commands "Mehr zur Sokki CLI" shows; the commands are not
 * translated (CLI.md). */
const SOKKI = "sokki";
const SOKKI_HELP = "sokki --help";
const CLI_ROWS: [string, string][] = [
  ["sokki hooks list", "cmdHooks"],
  ["sokki prompt get|set tasks", "cmdPrompt"],
  ["sokki hooks test notes-to-git", "cmdTest"],
  ["sokki config get|set", "cmdConfig"],
  ["sokki search", "cmdSearch"],
];

/** On top of the page, for every workflow (design G): they are all the
 * person's to change, through their own AI tool and the `sokki` command.
 * "Prompt kopieren" hands that tool what it needs to know. */
const InfoBox: React.FC<{ view: WorkflowsView }> = ({ view }) => {
  const { t } = useTranslation();
  const [showPrompt, setShowPrompt] = useState(false);
  const [cli, setCli] = useState(false);
  const prompt = t("workflows.info.prompt", {
    bin: view.sokki_bin ?? "sokki",
    file: view.hooks_file,
    interpolation: { escapeValue: false },
  });
  const copy = async () => {
    try {
      await navigator.clipboard.writeText(prompt);
      notify({ title: t("workflows.info.copied") });
    } catch (e) {
      notify({ title: String(e), level: "error" });
    }
  };
  const link =
    "inline-flex items-center gap-1 text-logo-primary cursor-pointer hover:underline focus:outline-none focus-visible:ring-1 focus-visible:ring-logo-primary rounded";
  const code =
    "font-mono text-[12px] text-text bg-[var(--vb-sidebar)] border border-line rounded-[5px] px-1.5";
  return (
    <div
      className="mt-4 rounded-xl border border-logo-primary/45 bg-logo-primary/10"
      data-testid="workflows-info"
    >
      <div className="flex items-start gap-3 px-3.5 py-3">
        <Sparkles
          size={16}
          className="shrink-0 mt-[3px] text-[#bcd3ff]"
          aria-hidden="true"
        />
        <div className="flex-1 min-w-0">
          <div className="text-[13.5px] font-semibold">
            {t("workflows.info.title")}
          </div>
          <p className="text-[12.5px] leading-[18px] text-ink-2 mt-0.5">
            {t("workflows.info.text")}
          </p>
          <button
            type="button"
            className={`${link} text-[12.5px] mt-1`}
            aria-expanded={cli}
            onClick={() => setCli((c) => !c)}
            data-testid="workflows-cli-more"
          >
            {t("workflows.info.cliMore")}
            {cli ? <ChevronUp size={13} /> : <ChevronDown size={13} />}
          </button>
        </div>
        <div className="flex items-center gap-3 shrink-0 self-center">
          <button
            type="button"
            className={`${link} text-[12.5px]`}
            aria-expanded={showPrompt}
            onClick={() => setShowPrompt((o) => !o)}
            data-testid="workflows-prompt-show"
          >
            {showPrompt ? t("workflows.info.hide") : t("workflows.info.show")}
            {showPrompt ? <ChevronUp size={13} /> : <ChevronDown size={13} />}
          </button>
          <Button
            size="sm"
            onClick={() => void copy()}
            data-testid="workflows-prompt-copy"
            className="!py-0 !px-2.5 h-[28px] !text-[12.5px] leading-none inline-flex items-center gap-1.5"
          >
            <Copy size={13} aria-hidden="true" />
            {t("workflows.info.copy")}
          </Button>
        </div>
      </div>
      {showPrompt && (
        <pre
          className="mx-3.5 mb-3 ms-[42px] max-h-[260px] overflow-auto rounded-lg border border-line bg-[var(--vb-sidebar)] px-3 py-2 font-mono text-[11.5px] leading-[17px] whitespace-pre-wrap select-text"
          data-testid="workflows-prompt-text"
        >
          {prompt}
        </pre>
      )}
      {cli && (
        <div
          className="border-t border-logo-primary/30 ps-[42px] pe-3.5 pt-3 pb-3 flex flex-col gap-2 text-[12.5px] leading-[18px] text-ink-2"
          data-testid="workflows-cli"
        >
          <p>
            {t("workflows.info.cliBefore")}{" "}
            <code className={code}>{SOKKI}</code> {t("workflows.info.cliAfter")}
          </p>
          <dl className="grid grid-cols-[minmax(0,240px)_1fr] gap-x-3 gap-y-1.5 items-center">
            {CLI_ROWS.map(([cmd, what]) => (
              <React.Fragment key={cmd}>
                <dt>
                  <code className={`${code} block py-0.5 truncate`}>
                    {cmd === "sokki search"
                      ? `sokki search "${t("workflows.info.cmdSearchExample")}"`
                      : cmd}
                  </code>
                </dt>
                <dd>{t(`workflows.info.${what}`)}</dd>
              </React.Fragment>
            ))}
          </dl>
          <p className="text-ink-3">
            {t("workflows.info.cliFoot")}{" "}
            <code className={code}>{SOKKI_HELP}</code>
          </p>
        </div>
      )}
    </div>
  );
};

const SkillHint: React.FC = () => {
  const { t } = useTranslation();
  const [done, setDone] = useState(false);
  const install = async () => {
    const r = await commands.workflowsInstallSkill();
    if (r.status === "ok") {
      setDone(true);
      notify({ title: t("workflows.skillDone") });
    } else notify({ title: r.error, level: "error" });
  };
  return (
    <p className="flex gap-2.5">
      <Sparkles size={14} className="shrink-0 mt-0.5" />
      <span>
        <b className="text-text font-semibold">{t("workflows.ownToolTitle")}</b>{" "}
        {t("workflows.ownTool")}{" "}
        {done ? (
          <span className="text-[#9fe0b4]">
            {t("workflows.skillInstalled")}
          </span>
        ) : (
          <button
            type="button"
            className="text-logo-primary hover:underline cursor-pointer"
            onClick={() => void install()}
            data-testid="workflows-skill"
          >
            {t("workflows.skillInstall")}
          </button>
        )}
      </span>
    </p>
  );
};

const SUGGESTIONS = ["s1", "s2", "s3", "s4"] as const;

const ChatPanel: React.FC<{
  view: WorkflowsView;
  onDraft: (name: string) => void;
  onChanged: (v: WorkflowsView) => void;
}> = ({ view, onDraft, onChanged }) => {
  const { t } = useTranslation();
  const installed = view.agents.filter((a) => a.installed);
  const [agent, setAgent] = useState(
    installed.find((a) => a.id === view.tasks.agent)?.id ??
      installed[0]?.id ??
      "claude",
  );
  const [msgs, setMsgs] = useState<(ChatMsg & { reply?: ChatReply })[]>([]);
  const [text, setText] = useState("");
  const [busy, setBusy] = useState(false);
  const [switchedOn, setSwitchedOn] = useState<string | null>(null);
  const endRef = useRef<HTMLDivElement>(null);
  const label = installed.find((a) => a.id === agent)?.label ?? "Claude Code";

  useEffect(() => {
    endRef.current?.scrollIntoView({ block: "end" });
  }, [msgs, busy]);

  const send = async (what: string) => {
    const q = what.trim();
    if (!q || busy) return;
    const next = [...msgs, { role: "user", text: q }];
    setMsgs(next);
    setText("");
    setBusy(true);
    const r = await commands.workflowsChat(
      next.map(({ role, text }) => ({ role, text })),
      agent,
    );
    setBusy(false);
    if (r.status === "ok") {
      setMsgs([...next, { role: "agent", text: r.data.text, reply: r.data }]);
      if (r.data.card) onDraft(r.data.card.name);
    } else {
      setMsgs([
        ...next,
        { role: "agent", text: t("workflows.chatFailed", { error: r.error }) },
      ]);
    }
  };

  const switchOn = async (name: string) => {
    const r = await commands.workflowsSetHook(name, true);
    if (r.status === "ok") {
      setSwitchedOn(name);
      onChanged(r.data);
    } else notify({ title: r.error, level: "error" });
  };

  if (installed.length === 0) {
    return (
      <div className="flex-1 px-[18px] py-4 text-[13px] text-ink-2 flex flex-col gap-3">
        <p>{t("workflows.chatNoAgent")}</p>
        <SkillHint />
      </div>
    );
  }

  return (
    <>
      <div className="flex-1 min-h-0 overflow-y-auto px-[18px] py-2 flex flex-col gap-3">
        {msgs.length === 0 && (
          <div className="flex flex-col gap-3 pt-6">
            <h2 className="text-[18px] font-bold leading-6">
              {t("workflows.chatEmptyTitle")}
            </h2>
            <p className="text-[13px] leading-[19px] text-ink-2">
              {t("workflows.chatEmpty", { agent: label })}
            </p>
            <div className="flex flex-col gap-2">
              {SUGGESTIONS.map((s) => (
                <button
                  key={s}
                  type="button"
                  className="text-start rounded-lg border border-line bg-wash px-3 py-2 text-[13px] hover:bg-line cursor-pointer"
                  onClick={() => void send(t(`workflows.suggest.${s}`))}
                >
                  {t(`workflows.suggest.${s}`)}
                </button>
              ))}
            </div>
          </div>
        )}
        {msgs.map((m, i) =>
          m.role === "user" ? (
            <div
              key={i}
              className="self-end max-w-[320px] rounded-[14px_14px_4px_14px] bg-logo-primary/35 px-3.5 py-2.5 text-[13.5px] leading-5 select-text"
            >
              {m.text}
            </div>
          ) : (
            <div key={i} className="flex flex-col gap-2">
              <div className="flex items-center gap-1.5 text-[12px] font-semibold text-ink-3">
                <SquareTerminal size={13} />
                {m.reply?.agent ?? label}
              </div>
              <p className="text-[13px] leading-[19px] text-ink-2 select-text">
                {m.text}
              </p>
              {m.reply?.card && (
                <div
                  className="rounded-xl border border-line bg-wash p-3 flex flex-col gap-2.5"
                  data-testid="workflow-card"
                >
                  <div className="flex items-center gap-2">
                    <span className="flex-1 text-[13.5px] font-semibold">
                      {m.reply.card.title}
                    </span>
                    {m.reply.card.tested && (
                      <span className="h-[22px] px-2 rounded-full bg-[#50c878]/15 text-[#9fe0b4] text-[11.5px] inline-flex items-center gap-1">
                        <Check size={11} />
                        {t("workflows.tested", {
                          s: Math.round(m.reply.seconds),
                        })}
                      </span>
                    )}
                  </div>
                  <dl className="grid grid-cols-[86px_1fr] gap-x-3 gap-y-1.5 text-[12.5px] leading-[18px]">
                    <dt className="text-ink-3">{t("workflows.when")}</dt>
                    <dd>{m.reply.card.when}</dd>
                    <dt className="text-ink-3">{t("workflows.then")}</dt>
                    <dd>{m.reply.card.then}</dd>
                    <dt className="text-ink-3">{t("workflows.test")}</dt>
                    <dd>{m.reply.card.test_summary}</dd>
                    <dt className="text-ink-3">{t("workflows.dataTo")}</dt>
                    <dd>
                      {m.reply.card.data_to.length
                        ? m.reply.card.data_to.join(", ")
                        : t("workflows.staysOnMac")}
                    </dd>
                  </dl>
                  <div className="flex justify-end">
                    {switchedOn === m.reply.card.name ? (
                      <span className="text-[12.5px] text-[#9fe0b4] inline-flex items-center gap-1">
                        <Check size={13} />
                        {t("workflows.isOn")}
                      </span>
                    ) : (
                      <Button
                        size="sm"
                        onClick={() => void switchOn(m.reply!.card!.name)}
                      >
                        {t("workflows.switchOn")}
                      </Button>
                    )}
                  </div>
                </div>
              )}
            </div>
          ),
        )}
        {busy && (
          <div className="flex items-center gap-2 text-[12.5px] text-ink-3">
            <Loader2 size={14} className="animate-spin" />
            {t("workflows.building", { agent: label })}
          </div>
        )}
        <div ref={endRef} />
      </div>
      <div className="px-[18px] pt-2.5 pb-4 flex flex-col gap-1.5">
        <form
          className="flex items-center gap-2 min-h-10 rounded-xl border border-line bg-wash ps-3.5 pe-2 py-1.5"
          onSubmit={(e) => {
            e.preventDefault();
            void send(text);
          }}
        >
          <input
            className="flex-1 bg-transparent text-[13.5px] outline-none placeholder:text-ink-3"
            placeholder={
              msgs.length
                ? t("workflows.chatChange")
                : t("workflows.chatPlaceholder")
            }
            value={text}
            disabled={busy}
            onChange={(e) => setText(e.target.value)}
            data-testid="workflows-input"
            aria-label={t("workflows.chatPlaceholder")}
          />
          <button
            type="submit"
            aria-label={t("workflows.send")}
            disabled={busy || !text.trim()}
            className="size-7 rounded-lg bg-[#3567cc] text-white grid place-items-center disabled:opacity-40 cursor-pointer"
          >
            <ArrowUp size={15} />
          </button>
        </form>
        <div className="flex items-center gap-2 text-[11.5px] text-ink-3">
          {installed.length > 1 ? (
            <select
              aria-label={t("workflows.agent")}
              className="bg-transparent cursor-pointer"
              value={agent}
              onChange={(e) => setAgent(e.target.value)}
            >
              {installed.map((a) => (
                <option key={a.id} value={a.id}>
                  {a.label}
                </option>
              ))}
            </select>
          ) : (
            <span>{label}</span>
          )}
          <span>· {t("workflows.yourSubscription")}</span>
        </div>
      </div>
    </>
  );
};
