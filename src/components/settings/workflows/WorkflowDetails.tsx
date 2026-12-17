import React, { useState } from "react";
import { useTranslation } from "react-i18next";
import { SquareTerminal } from "lucide-react";
import {
  commands,
  type HookRow,
  type MeetingSettings,
  type WorkflowsView,
} from "@/bindings";
import { useSettings } from "@/hooks/useSettings";
import { notify } from "@/stores/noticeStore";
import { useFormatLocale } from "../meetings/useFormatLocale";

/** What a workflow's gear unfolds (design G, Robin 3.12.2026): the
 * workflow as it stands, so it is plain what runs and that all of it is the
 * person's to change. Own hooks show their hooks.toml entry; "Aufgaben
 * abarbeiten lassen" its real command and its prompt, both editable, with
 * Sokki's safety lines in plain sight in the defaults. */

const code =
  "font-mono text-[11.5px] text-text bg-[var(--vb-sidebar)] border border-line rounded-[5px] px-1.5 py-px";

/** "Im Terminal: `cmd` `cmd`". */
const Terminal: React.FC<{ cmds: string[] }> = ({ cmds }) => {
  const { t } = useTranslation();
  return (
    <p className="flex flex-wrap items-center gap-1.5 text-[12px] leading-[18px] text-ink-3">
      <SquareTerminal size={13} aria-hidden="true" />
      {t("workflows.inTerminal")}
      {cmds.map((c) => (
        <code key={c} className={code}>
          {c}
        </code>
      ))}
    </p>
  );
};

/** An own hook: its entry in hooks.toml and how to try it. */
export const HookDetails: React.FC<{
  hook: HookRow;
  file: string;
  lastRun: string | null;
}> = ({ hook, file, lastRun }) => {
  const { t } = useTranslation();
  const openLog = async () => {
    const r = await commands.workflowsOpenLog(hook.name);
    if (r.status === "error") notify({ title: r.error, level: "error" });
  };
  return (
    <div className="flex flex-col gap-2" data-workflow-hook={hook.name}>
      <div className="flex items-baseline justify-between gap-3 text-[12px] text-ink-3">
        <span className="truncate">{t("workflows.hookFile", { file })}</span>
        {lastRun && (
          <span className="shrink-0">
            {t("workflows.lastRun", { when: lastRun })}
            {hook.last_log && (
              <>
                {" · "}
                <button
                  type="button"
                  className="text-logo-primary cursor-pointer hover:underline"
                  onClick={() => void openLog()}
                >
                  {t("workflows.log")}
                </button>
              </>
            )}
          </span>
        )}
      </div>
      <pre className="rounded-lg border border-line bg-[var(--vb-sidebar)] px-3 py-2 font-mono text-[12px] leading-[19px] whitespace-pre-wrap select-text">
        {hook.toml}
      </pre>
      <Terminal
        cmds={[`sokki hooks test ${hook.name}`, `sokki hooks log ${hook.name}`]}
      />
    </div>
  );
};

/** The variables of the tasks prompt: German and English name. */
const VARS: [string, string, string | null][] = [
  ["ich", "me", null],
  ["titel", "title", null],
  ["zeit", "time", null],
  ["teilnehmer", "participants", "varParticipants"],
  ["aufgaben", "tasks", "varTasks"],
  ["notiz", "note", "varNote"],
];
const KNOWN = new Set(VARS.flatMap(([de, en]) => [de, en]));

/** The template with its known `{{variables}}` marked, for the layer under
 * the text field. */
function marked(text: string): React.ReactNode[] {
  const out: React.ReactNode[] = [];
  const re = /\{\{\s*([a-z]+)\s*\}\}/g;
  let at = 0;
  let m: RegExpExecArray | null;
  while ((m = re.exec(text))) {
    if (!KNOWN.has(m[1])) continue;
    out.push(text.slice(at, m.index));
    out.push(
      <mark
        key={m.index}
        className="bg-logo-primary/25 text-transparent rounded-[3px] ring-[1.5px] ring-logo-primary/25"
      >
        {m[0]}
      </mark>,
    );
    at = m.index + m[0].length;
  }
  out.push(text.slice(at));
  return out;
}

/** A text field that grows with its text, `{{variables}}` marked when
 * `marks`: a layer with the same text under a transparent textarea. The
 * layer sets the height, so the two never scroll apart (WebKit has no
 * `field-sizing`). */
const GrowField: React.FC<{
  value: string;
  label: string;
  marks?: boolean;
  className?: string;
  testId: string;
  onChange: (v: string) => void;
  onBlur: () => void;
}> = ({ value, label, marks, className, testId, onChange, onBlur }) => {
  const box = `font-mono text-[12px] leading-[19px] whitespace-pre-wrap break-words ${className ?? ""}`;
  return (
    <div className="relative">
      <div aria-hidden="true" className={`${box} text-transparent`}>
        {marks ? marked(value) : value}
        {"\n"}
      </div>
      <textarea
        className={`${box} absolute inset-0 w-full h-full resize-none overflow-hidden bg-transparent text-text outline-none`}
        value={value}
        spellCheck={false}
        aria-label={label}
        onChange={(e) => onChange(e.target.value)}
        onBlur={onBlur}
        {...{ [testId]: true }}
      />
    </div>
  );
};

/** Whether a line of flags splits cleanly (every quote closed), as
 * `meeting_core::cli_llm::split_flags` reads it. */
function flagsOk(line: string): boolean {
  let q: string | null = null;
  for (let i = 0; i < line.length; i++) {
    const c = line[i];
    if (c === "\\" && q !== "'") {
      i++;
      continue;
    }
    if (q) {
      if (c === q) q = null;
    } else if (c === '"' || c === "'") q = c;
  }
  return q === null;
}

type AgentId = "claude" | "codex" | "copilot";

/** "Aufgaben abarbeiten lassen": the command per agent with its editable
 * flags, and the prompt with its variables. Saved when the field is left;
 * Sokki's own text saved back unchanged counts as Sokki's. */
export const TasksDetails: React.FC<{ view: WorkflowsView }> = ({ view }) => {
  const { t, i18n } = useTranslation();
  const locale = useFormatLocale();
  const { settings, refreshSettings } = useSettings();
  const ms = settings?.meetings as MeetingSettings | undefined;
  const [tab, setTab] = useState<AgentId>(
    view.tasks.agent === "codex"
      ? "codex"
      : view.tasks.agent === "copilot"
        ? "copilot"
        : "claude",
  );
  const [promptDraft, setPromptDraft] = useState<string | null>(null);
  const [flagsDraft, setFlagsDraft] = useState<string | null>(null);
  const [flagsBad, setFlagsBad] = useState(false);
  if (!ms) return null;
  const d = view.tasks_defaults;

  const save = async (patch: Partial<MeetingSettings>) => {
    await commands.setMeetingSettings({ ...ms, ...patch });
    await refreshSettings();
  };

  const ownPrompt = (ms.tasks_prompt ?? "").trim() !== "";
  const prompt =
    promptDraft ?? (ownPrompt ? (ms.tasks_prompt ?? "") : d.prompt);
  const savePrompt = (text: string) => {
    const mine = text.trim() === d.prompt.trim() ? "" : text;
    if (mine === (ms.tasks_prompt ?? "")) return;
    void save({
      tasks_prompt: mine,
      tasks_prompt_by: "app",
      tasks_prompt_at_ms: Date.now(),
    });
  };
  const by = ms.tasks_prompt_by ?? "";
  const who = by === "app" ? t("workflows.byYou") : by;
  const at = ms.tasks_prompt_at_ms
    ? new Date(ms.tasks_prompt_at_ms).toLocaleString(locale, {
        day: "numeric",
        month: "short",
        hour: "2-digit",
        minute: "2-digit",
      })
    : "";

  const flagsKey =
    tab === "codex"
      ? "tasks_flags_codex"
      : tab === "copilot"
        ? "tasks_flags_copilot"
        : "tasks_flags_claude";
  const defaultFlags =
    tab === "codex"
      ? d.flags_codex
      : tab === "copilot"
        ? d.flags_copilot
        : d.flags_claude;
  const ownFlags = (ms[flagsKey] ?? "").trim() !== "";
  const flags = flagsDraft ?? (ownFlags ? (ms[flagsKey] ?? "") : defaultFlags);
  const saveFlags = (text: string) => {
    if (!flagsOk(text)) {
      setFlagsBad(true);
      return;
    }
    setFlagsBad(false);
    const mine = text.trim() === defaultFlags.trim() ? "" : text.trim();
    if (mine === (ms[flagsKey] ?? "")) return;
    void save({ [flagsKey]: mine } as Partial<MeetingSettings>);
  };
  const model =
    tab === "codex"
      ? d.model_codex
      : tab === "copilot"
        ? d.model_copilot
        : d.model_claude;
  const head =
    tab === "copilot"
      ? model
        ? t("workflows.copilotPolicyHeadModel", { model })
        : t("workflows.copilotPolicyHead")
      : (tab === "codex" ? "codex exec" : "claude -p") +
        (model ? ` --model ${model}` : "") +
        " \\";
  const agentLabel =
    tab === "codex"
      ? "Codex"
      : tab === "copilot"
        ? "GitHub Copilot"
        : "Claude Code";
  const german = i18n.language.toLowerCase().startsWith("de");

  const link =
    "self-start text-[12px] text-ink-2 cursor-pointer hover:text-text hover:underline focus:outline-none focus-visible:ring-1 focus-visible:ring-logo-primary rounded";

  return (
    <div className="flex flex-col gap-2.5" data-tasks-details>
      <div className="flex items-center gap-3 flex-wrap">
        <span className="text-[13px] font-semibold">
          {t("workflows.command")}
        </span>
        <div
          role="tablist"
          className="inline-flex rounded-lg border border-line p-0.5 bg-[var(--vb-sidebar)]"
        >
          {(["claude", "codex", "copilot"] as AgentId[]).map((a) => (
            <button
              key={a}
              type="button"
              role="tab"
              aria-selected={tab === a}
              onClick={() => {
                setTab(a);
                setFlagsDraft(null);
                setFlagsBad(false);
              }}
              className={`h-6 px-2.5 rounded-md text-[12px] cursor-pointer ${
                tab === a ? "bg-wash text-text" : "text-ink-3 hover:text-text"
              }`}
            >
              {a === "codex"
                ? "Codex"
                : a === "copilot"
                  ? "GitHub Copilot"
                  : "Claude Code"}
            </button>
          ))}
        </div>
        <span className="ms-auto text-[12px] text-ink-3">
          {t("workflows.commandWhere")}
        </span>
      </div>
      <div className="rounded-lg border border-line bg-[var(--vb-sidebar)] px-3 py-2 font-mono text-[12px] leading-[19px] focus-within:border-logo-primary">
        <div className="text-ink-3 select-text">{head}</div>
        <GrowField
          value={flags}
          className="ps-3"
          label={t("workflows.flagsLabel", { agent: agentLabel })}
          testId="data-tasks-flags"
          onChange={setFlagsDraft}
          onBlur={() => {
            if (flagsDraft !== null) saveFlags(flagsDraft);
            setFlagsDraft(null);
          }}
        />
        <div className="text-ink-3 ps-3 select-text">
          {tab === "codex" ? "- < prompt.md" : "< prompt.md"}
        </div>
      </div>
      {flagsBad && (
        <p className="text-[12px] text-error" data-tasks-flags-bad>
          {t("workflows.flagsBroken")}
        </p>
      )}
      <p className="text-[12px] leading-[18px] text-ink-3">
        {t("workflows.flagsHint")}
      </p>
      {ownFlags && (
        <button
          type="button"
          className={link}
          onClick={() => {
            setFlagsDraft(null);
            setFlagsBad(false);
            void save({ [flagsKey]: "" } as Partial<MeetingSettings>);
          }}
          data-tasks-flags-reset
        >
          {t("workflows.flagsReset")}
        </button>
      )}

      <div className="flex items-baseline gap-2 mt-1.5">
        <span className="text-[13px] font-semibold">
          {t("workflows.prompt")}
        </span>
        <span className="text-[12px] text-ink-3" data-tasks-prompt-state>
          {[
            ownPrompt ? t("workflows.promptOwn") : t("workflows.promptSokki"),
            who && at && t("workflows.changedBy", { who, when: at }),
          ]
            .filter(Boolean)
            .join(" · ")}
        </span>
      </div>
      <div className="rounded-lg border border-line bg-[var(--vb-sidebar)] px-3 py-2 focus-within:border-logo-primary">
        <GrowField
          value={prompt}
          marks
          label={t("workflows.prompt")}
          testId="data-tasks-prompt-text"
          onChange={setPromptDraft}
          onBlur={() => {
            if (promptDraft !== null) savePrompt(promptDraft);
            setPromptDraft(null);
          }}
        />
      </div>
      <p className="text-[12px] leading-[20px] text-ink-3">
        {t("workflows.vars")}{" "}
        {VARS.map(([de, en, what], i) => (
          <React.Fragment key={de}>
            <code className="font-mono text-[11.5px] text-[#bcd3ff] bg-logo-primary/15 rounded-[4px] px-1">
              {`{{${german ? de : en}}}`}
            </code>
            {what ? ` ${t(`workflows.${what}`)}` : ""}
            {i < VARS.length - 1 ? (what ? " · " : " ") : ""}
          </React.Fragment>
        ))}
      </p>
      <p className="text-[12px] leading-[18px] text-ink-3">
        {t("workflows.answerFormat")}
      </p>
      {ownPrompt && (
        <button
          type="button"
          className={link}
          onClick={() => {
            setPromptDraft(null);
            void save({
              tasks_prompt: "",
              tasks_prompt_by: "app",
              tasks_prompt_at_ms: Date.now(),
            });
          }}
          data-tasks-prompt-reset
        >
          {t("workflows.promptReset")}
        </button>
      )}
      <Terminal cmds={["sokki prompt set tasks"]} />
    </div>
  );
};
