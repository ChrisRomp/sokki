import React, { useEffect, useLayoutEffect, useRef, useState } from "react";
import { NOTE_CHANGED } from "./FixWord";
import { useTranslation } from "react-i18next";
import {
  AlignLeft,
  Check,
  Copy,
  FileText,
  FolderOpen,
  Globe,
  Loader2,
  Monitor,
  MoreHorizontal,
  Play,
  RotateCcw,
  Send,
  Square,
  Trash2,
} from "lucide-react";
import { save } from "@tauri-apps/plugin-dialog";
import { revealItemInDir } from "@tauri-apps/plugin-opener";
import {
  commands,
  events,
  type MailPreview,
  type MeetingNoteParts,
  type MeetingRecord,
  type SummaryCite,
  type VideoMeta,
} from "@/bindings";
import { SHOWN_AS_NOTICE } from "./MailWaiting";
import { usePressAway } from "@/hooks/usePressAway";
import { useSettings } from "@/hooks/useSettings";
import { deleteBlock, useMeetingStore } from "@/stores/meetingStore";
import { copyToClipboard } from "../history/clipboard";
import { ErrorBoundary } from "../../ErrorBoundary";

/** "**bold**" inside a line becomes <strong>. */
function inline(text: string): React.ReactNode[] {
  return text
    .split(/(\*\*[^*]+\*\*)/g)
    .filter(Boolean)
    .map((part, i) =>
      part.startsWith("**") && part.endsWith("**") ? (
        <strong key={i} className="font-semibold text-text">
          {part.slice(2, -2)}
        </strong>
      ) : (
        <React.Fragment key={i}>{part}</React.Fragment>
      ),
    );
}

/** "[00:03] Speaker 2: Hi." → its parts; null for any other line. */
export function parseTranscriptLine(
  line: string,
): { stamp: string; speaker: string; text: string } | null {
  const m = line.match(/^\[([\d:]+)\]\s+([^:]{1,60}):\s?(.*)$/);
  return m ? { stamp: m[1], speaker: m[2], text: m[3] } : null;
}

/** 75 → "01:15", 3723 → "1:02:03", as the transcript writes its stamps. */
export function formatStamp(s: number): string {
  const t = Math.max(0, Math.floor(s));
  const p = (n: number) => String(n).padStart(2, "0");
  const h = Math.floor(t / 3600);
  const m = Math.floor((t % 3600) / 60);
  return h ? `${h}:${p(m)}:${p(t % 60)}` : `${p(m)}:${p(t % 60)}`;
}

/** Where a summary's points were said, for its time marks, quotes and
 * jumps (Robin, 2026-11-27: versions 2 + 3 + 1 of "Belege"). */
export type SummaryCites = {
  meetingId: string;
  cites: SummaryCite[];
  /** The note's plain transcript, the lines `cites` point into. */
  transcript: string;
  /** The recording is still there, so a quote can be played. */
  audio: boolean;
  /** Show these transcript lines (indexes into `transcript`). */
  onJump: (lines: number[]) => void;
};

/** One clip at a time across the app. */
let playingClip: HTMLAudioElement | null = null;

/** How long the pointer rests on a point before its quote shows. */
const QUOTE_DELAY_MS = 350;

/** A cited point: its time mark, the quote on hover, a click jumps. */
const CitedItem: React.FC<{
  cite: SummaryCite;
  ctx: SummaryCites;
  marker: React.ReactNode;
  children: React.ReactNode;
}> = ({ cite, ctx, marker, children }) => {
  const { t } = useTranslation();
  const [open, setOpen] = useState(false);
  const [playing, setPlaying] = useState<"loading" | "on" | null>(null);
  const timer = useRef<number | undefined>(undefined);
  const mine = useRef<HTMLAudioElement | null>(null);
  useEffect(
    () => () => {
      window.clearTimeout(timer.current);
      mine.current?.pause();
    },
    [],
  );
  const all = ctx.transcript.split("\n");
  const quoted = cite.lines
    .map((i) => parseTranscriptLine(all[i] ?? ""))
    .filter((q): q is NonNullable<typeof q> => !!q);
  const at = formatStamp(cite.start_s[0] ?? 0);
  const show = () => {
    window.clearTimeout(timer.current);
    timer.current = window.setTimeout(() => setOpen(true), QUOTE_DELAY_MS);
  };
  const hide = () => {
    window.clearTimeout(timer.current);
    timer.current = window.setTimeout(() => setOpen(false), 150);
  };
  const jump = () => {
    setOpen(false);
    ctx.onJump(cite.lines);
  };
  const listen = async () => {
    if (playing) {
      mine.current?.pause();
      setPlaying(null);
      return;
    }
    playingClip?.pause();
    // Shown at once; the sound follows.
    setPlaying("loading");
    const last = Math.max(...cite.lines);
    const next = all
      .slice(last + 1)
      .map(parseTranscriptLine)
      .find(Boolean);
    const start = cite.start_s[0] ?? 0;
    const lastStart = Math.max(...cite.start_s);
    const end = next ? stampSeconds(next.stamp) : lastStart + 20;
    const r = await commands.meetingClip(
      ctx.meetingId,
      start,
      Math.max(end, start + 3),
    );
    if (r.status !== "ok") return setPlaying(null);
    const audio = new Audio(r.data);
    playingClip = audio;
    mine.current = audio;
    audio.onended = () => setPlaying(null);
    audio.onpause = () => setPlaying(null);
    try {
      await audio.play();
      setPlaying("on");
    } catch {
      setPlaying(null);
    }
  };
  const btn =
    "h-7 inline-flex items-center gap-1.5 rounded-lg border border-line bg-background px-2.5 text-[12.5px] font-medium text-text hover:bg-wash cursor-pointer focus:outline-none focus-visible:ring-1 focus-visible:ring-logo-primary";
  return (
    <li
      data-cited
      className="relative flex gap-2 rounded-lg -mx-2 px-2 hover:bg-wash cursor-pointer"
      onMouseEnter={show}
      onMouseLeave={hide}
      onClick={(e) => {
        // Selecting text to copy it is not a click on the point.
        if (window.getSelection()?.toString()) return;
        if ((e.target as HTMLElement).closest("[data-quote]")) return;
        jump();
      }}
    >
      {marker}
      <span>
        {children}
        <button
          type="button"
          data-cite-mark
          title={t("meetings.details.citeAt", { time: at })}
          aria-label={t("meetings.details.citeAt", { time: at })}
          onClick={(e) => {
            e.stopPropagation();
            jump();
          }}
          className="ms-1.5 inline-flex h-[19px] items-center rounded-md bg-[color-mix(in_srgb,var(--color-text)_7%,transparent)] px-1.5 align-[1px] font-mono text-[11.5px] leading-none text-ink-3 hover:text-accent-ink cursor-pointer focus:outline-none focus-visible:ring-1 focus-visible:ring-logo-primary"
        >
          {at}
        </button>
      </span>
      {open && quoted.length > 0 && (
        <div
          data-quote
          role="dialog"
          onMouseEnter={show}
          onMouseLeave={hide}
          className="absolute start-6 top-full z-30 mt-1 w-[min(440px,90%)] cursor-default rounded-xl border border-line bg-background p-3.5 shadow-lg flex flex-col gap-2.5"
        >
          {quoted.map((q, i) => (
            <div key={i} className="flex flex-col gap-0.5">
              <span className="font-mono text-[11.5px] text-ink-3">
                {q.stamp} · {q.speaker}
              </span>
              <span className="text-[14px] leading-[21px] text-text select-text">
                {t("meetings.details.citeQuoted", { text: q.text })}
              </span>
            </div>
          ))}
          <div className="flex gap-2 pt-0.5">
            {ctx.audio && (
              <button
                type="button"
                data-cite-listen
                className={btn}
                onClick={() => void listen()}
              >
                {playing === "loading" ? (
                  <Loader2 width={12} height={12} className="animate-spin" />
                ) : playing ? (
                  <Square width={11} height={11} />
                ) : (
                  <Play width={12} height={12} />
                )}
                {playing
                  ? t("meetings.details.citeStop")
                  : t("meetings.details.citeListen")}
              </button>
            )}
            <button type="button" data-cite-show className={btn} onClick={jump}>
              {t("meetings.details.citeShow")}
            </button>
          </div>
        </div>
      )}
    </li>
  );
};

/** "01:15" or "1:02:03" → seconds. */
/** The transcript line said at `seconds`: the last one starting at or
 * before it (the first line when it is earlier than all). */
export function lineAt(transcript: string, seconds: number): number | null {
  let best: number | null = null;
  transcript.split("\n").forEach((line, i) => {
    const m = parseTranscriptLine(line);
    if (!m) return;
    if (best === null || stampSeconds(m.stamp) <= seconds + 0.5) best = i;
  });
  return best;
}

export function stampSeconds(stamp: string): number {
  return stamp.split(":").reduce((s, p) => s * 60 + Number(p), 0);
}

/** The note's summary part: headings, bullets, tasks, plain lines. With
 * `cites`, every cited point gets its time mark, quote and jump. */
export const SummaryView: React.FC<{
  markdown: string;
  cites?: SummaryCites;
  /** "Neu · Prompt", on the right of the first heading. */
  actions?: React.ReactNode;
  /** The text is being written again: it stands back. */
  stale?: boolean;
}> = ({ markdown, cites, actions, stale }) => {
  const byLine = new Map((cites?.cites ?? []).map((c) => [c.line, c]));
  const item = (i: number, marker: React.ReactNode, body: React.ReactNode) => {
    const c = byLine.get(i);
    if (c && cites)
      return (
        <CitedItem key={i} cite={c} ctx={cites} marker={marker}>
          {body}
        </CitedItem>
      );
    return (
      <li key={i} className="flex gap-2">
        {marker}
        <span>{body}</span>
      </li>
    );
  };
  const blocks: React.ReactNode[] = [];
  let list: React.ReactNode[] = [];
  const flush = () => {
    if (list.length) {
      blocks.push(
        <ul key={`l${blocks.length}`} className="flex flex-col gap-1">
          {list}
        </ul>,
      );
      list = [];
    }
  };
  markdown.split("\n").forEach((raw, i) => {
    const line = raw.trimEnd();
    if (!line.trim()) return flush();
    if (line.startsWith("## ")) {
      flush();
      const heading = (
        <h4
          key={i}
          className="text-[12px] font-semibold uppercase tracking-wide text-ink-3 pt-2"
        >
          {line.slice(3)}
        </h4>
      );
      blocks.push(
        actions && !blocks.length ? (
          <div key={i} className="flex items-end justify-between gap-3">
            {heading}
            {actions}
          </div>
        ) : (
          heading
        ),
      );
      return;
    }
    const task = line.match(/^- \[( |x)\] (.*)$/);
    if (task) {
      list.push(
        item(
          i,
          <span
            aria-hidden="true"
            className={`mt-[5px] size-3.5 shrink-0 rounded-[4px] border ${task[1] === "x" ? "bg-logo-primary border-logo-primary" : "border-line-strong"}`}
          />,
          inline(task[2]),
        ),
      );
      return;
    }
    if (line.startsWith("- ")) {
      list.push(
        item(
          i,
          <span aria-hidden="true" className="text-ink-3">
            •
          </span>,
          inline(line.slice(2)),
        ),
      );
      return;
    }
    flush();
    // The short version on top ("**TL;DR:** …", meeting-core note.rs;
    // "Kurz gesagt"/"In short" in notes from the first builds).
    if (/^\*\*(TL;DR|Kurz gesagt|In short):\*\* /.test(line)) {
      blocks.push(
        <p
          key={i}
          className="m-0 rounded-[10px] border border-logo-primary/25 bg-logo-primary/[0.08] px-[14px] py-[11px] text-text"
          data-summary-tldr
        >
          {inline(line)}
        </p>,
      );
      return;
    }
    blocks.push(
      <p key={i} className="text-ink-2">
        {inline(line.replace(/^_(.*)_$/, "$1"))}
      </p>,
    );
  });
  flush();
  return (
    <div
      className={`flex flex-col gap-2 text-[15px] leading-[24px] text-text select-text ${stale ? "[&>*:not(:first-child)]:opacity-40" : ""}`}
    >
      {blocks}
    </div>
  );
};

/** "[00:03] Speaker 2: Hi." lines, time and name set apart. `focus`
 * (indexes into `text`'s lines) is highlighted and scrolled into view. */
export const TranscriptView: React.FC<{
  text: string;
  focus?: number[] | null;
}> = ({ text, focus }) => {
  const first = useRef<HTMLDivElement>(null);
  const hit = new Set(focus ?? []);
  const top = focus?.length ? Math.min(...focus) : -1;
  useLayoutEffect(() => {
    first.current?.scrollIntoView({ block: "center" });
  }, [focus]);
  return (
    <div className="flex flex-col gap-1.5 font-mono text-[13px] leading-[1.7] text-ink-2 select-text">
      {text.split("\n").map((line, i) => {
        if (!line.trim()) return null;
        const m = parseTranscriptLine(line);
        const on = hit.has(i);
        return (
          <div
            key={i}
            ref={i === top ? first : undefined}
            data-focused={on || undefined}
            className={
              on
                ? "-mx-2.5 rounded-lg px-2.5 py-1 bg-[color-mix(in_srgb,var(--color-logo-primary)_12%,transparent)] shadow-[inset_0_0_0_1px_color-mix(in_srgb,var(--color-logo-primary)_35%,transparent)]"
                : undefined
            }
          >
            {m ? (
              <>
                <span className="text-ink-3">[{m.stamp}]</span>{" "}
                <b className="font-semibold text-text">{m.speaker}:</b> {m.text}
              </>
            ) : (
              line
            )}
          </div>
        );
      })}
    </div>
  );
};

/** A finished meeting's note, loaded when shown or changed. */
export function useMeetingNote(record: MeetingRecord | null) {
  const [parts, setParts] = useState<MeetingNoteParts | null>(null);
  const [error, setError] = useState<string | null>(null);
  // A word corrected in the note (FixWord) reloads it.
  const [rev, setRev] = useState(0);
  useEffect(() => {
    const id = record?.id;
    const on = (e: Event) => {
      if ((e as CustomEvent<string>).detail === id) setRev((n) => n + 1);
    };
    window.addEventListener(NOTE_CHANGED, on);
    return () => window.removeEventListener(NOTE_CHANGED, on);
  }, [record?.id]);
  const ready = !!record && record.status.kind === "done" && !!record.note_path;
  const key = record
    ? `${record.id}|${record.title}|${record.speakers.join(",")}|${record.note_path}|${record.status.kind}|${record.summary_model}|${record.summary_redo}|${rev}`
    : "";
  const shownFor = useRef<string | null>(null);
  useEffect(() => {
    // A reload of the same meeting keeps the old text until the new one is
    // there, so the reader doesn't flash empty.
    if (shownFor.current !== record?.id) setParts(null);
    shownFor.current = record?.id ?? null;
    setError(null);
    if (!ready || !record) return;
    let live = true;
    void commands.getMeetingNote(record.id).then((r) => {
      if (!live) return;
      if (r.status === "ok") setParts(r.data);
      else setError(r.error);
    });
    return () => {
      live = false;
    };
  }, [key, ready]);
  return { parts, error, ready };
}

/** Copies part of a meeting's note; shows "Copied" for a moment. */
export function useCopyNote(id: string | null) {
  const [copied, setCopied] = useState<"transcript" | "summary" | null>(null);
  const copy = async (what: "transcript" | "summary") => {
    if (!id) return;
    const r = await commands.getMeetingNote(id);
    if (r.status !== "ok") return;
    if (await copyToClipboard(r.data[what])) {
      setCopied(what);
      setTimeout(() => setCopied(null), 1600);
    }
  };
  return { copied, copy };
}

/** The screen video recorded with this meeting ("Meeting with screen"), once ready. */
const useScreenVideo = (meetingId: string): VideoMeta | null => {
  const [video, setVideo] = useState<VideoMeta | null>(null);
  useEffect(() => {
    let live = true;
    const load = () =>
      void commands.videoList().then((r) => {
        if (!live || r.status !== "ok") return;
        const v = (r.data ?? []).find((x) => x.meeting_id === meetingId);
        setVideo(v?.status === "ready" ? v : null);
      });
    load();
    const unlisten = events.videoChanged.listen(load);
    return () => {
      live = false;
      void unlisten.then((fn) => fn());
    };
  }, [meetingId]);
  return video;
};

/** What "Send to everyone" would do for this meeting; reloaded when it changes. */
export const useMailPreview = (record: MeetingRecord, done: boolean) => {
  const [preview, setPreview] = useState<MailPreview | null>(null);
  const key = `${record.id}|${record.status.kind}|${record.note_path}|${record.mailed?.at ?? ""}`;
  useEffect(() => {
    if (!done) return setPreview(null);
    let live = true;
    const load = () => {
      void commands
        .meetingMailPreview(record.id)
        .then((r) => {
          if (live && r?.status === "ok") setPreview(r.data ?? null);
        })
        .catch(() => {
          if (live) setPreview(null);
        });
    };
    load();
    const unlisten = events.meetingChanged.listen(load);
    return () => {
      live = false;
      void unlisten.then((fn) => fn());
    };
  }, [key, done]);
  return preview;
};

const PLACEHOLDER = /^(Speaker|Sprecher|Sprecherin) \d+$/;

/**
 * "Send to everyone": the note's summary, decisions and action items, from
 * the person's own mailbox, to everyone who was there. One click sends;
 * the tooltip names who gets it. Once sent it says "Gesendet" and opens
 * the list of who got the notes, who didn't and why, and "Nachsenden" for
 * people named after the mail went out (Ablauf 3, Robin 29 Nov 2026).
 */
const SendToAll: React.FC<{
  record: MeetingRecord;
  done: boolean;
  /** Icon only (narrow window); the label moves to the tooltip. */
  compact: boolean;
  onError: (e: string) => void;
}> = ({ record, done, compact, onError }) => {
  const { t } = useTranslation();
  const preview = useMailPreview(record, done);
  const [sending, setSending] = useState(false);
  const [open, setOpen] = useState(false);
  const wrap = useRef<HTMLDivElement>(null);
  usePressAway(open, wrap, () => setOpen(false));
  if (!done || record.sample || !preview || preview.problem === "no_summary")
    return null;
  const mailed = record.mailed ?? preview.mailed;
  const busy = sending || preview.sending;
  const names = (preview.to ?? []).map((r) => r.name || r.email).join(", ");
  const blocked =
    preview.problem === "no_event" ||
    preview.problem === "no_recipients" ||
    preview.problem === "no_people" ||
    preview.problem === "calendar_denied";
  const sentTo = new Set((mailed?.to ?? []).map((e) => e.toLowerCase()));
  const later = mailed
    ? (preview.to ?? []).filter((r) => !sentTo.has(r.email.toLowerCase()))
    : [];
  const hint = mailed
    ? t("meetings.mail.sentTo", {
        names: (mailed.to ?? [])
          .map(
            (e) =>
              (preview.to ?? []).find((r) => r.email.toLowerCase() === e)
                ?.name ?? e,
          )
          .join(", "),
      })
    : preview.problem
      ? t(`meetings.mail.problem.${preview.problem}`)
      : preview.in_person
        ? t("meetings.mail.sendHintInPerson", {
            names,
            count: preview.to.length,
          })
        : t("meetings.mail.sendHint", { names, count: preview.to.length });
  const send = async (only?: string[]) => {
    setSending(true);
    try {
      const r = only
        ? await commands.meetingMailSendTo(record.id, only)
        : await commands.meetingMailSend(record.id);
      if (r?.status === "error" && r.error !== SHOWN_AS_NOTICE)
        onError(r.error);
    } catch (e) {
      onError(String(e));
    }
    setSending(false);
  };
  const label = busy
    ? t("meetings.mail.sending")
    : mailed
      ? t("meetings.mail.sent")
      : t("meetings.mail.send");
  return (
    <div ref={wrap} className="relative shrink-0">
      <button
        type="button"
        title={compact ? `${label}: ${hint}` : mailed ? undefined : hint}
        aria-label={compact ? label : undefined}
        aria-expanded={mailed ? open : undefined}
        disabled={busy || (!mailed && blocked)}
        onClick={() => (mailed ? setOpen((o) => !o) : void send())}
        className={`h-7 shrink-0 whitespace-nowrap inline-flex items-center justify-center gap-1.5 rounded-[10px] text-[13px] font-medium cursor-pointer focus:outline-none focus-visible:ring-2 focus-visible:ring-logo-primary ${mailed ? "bg-[color-mix(in_srgb,var(--color-text)_9%,transparent)] text-ink-2 hover:text-text" : blocked ? "bg-[color-mix(in_srgb,var(--color-text)_9%,transparent)] text-ink-2 cursor-default" : "bg-background-ui text-white hover:bg-background-ui-hover disabled:opacity-60 disabled:cursor-default"} ${compact ? "w-7" : "px-3"}`}
      >
        {busy ? (
          <Loader2 width={14} height={14} className="animate-spin" />
        ) : mailed ? (
          <Check width={16} height={16} className="text-moss" />
        ) : (
          <Send width={14} height={14} />
        )}
        {!compact && label}
        {!compact && mailed && later.length > 0 && (
          <span
            aria-hidden="true"
            className="size-1.5 rounded-full bg-amber-400"
          />
        )}
      </button>
      {open && mailed && (
        <SentList
          record={record}
          preview={preview}
          mailed={mailed}
          later={later}
          busy={busy}
          onResend={(emails) => void send(emails)}
        />
      )}
    </div>
  );
};

const avatar = (n: string) =>
  n
    .split(/[\s@.]+/)
    .filter(Boolean)
    .slice(0, 2)
    .map((w) => w[0]?.toUpperCase() ?? "")
    .join("");

/** One person in the "Gesendet" list. */
const SentRow: React.FC<{
  name: string;
  sub: string;
  end?: React.ReactNode;
}> = ({ name, sub, end }) => (
  <div className="flex items-center gap-2 px-2 py-1.5">
    <span
      aria-hidden="true"
      className="size-6 rounded-full grid place-items-center bg-wash text-[10px] font-semibold text-ink-2 shrink-0"
    >
      {avatar(name)}
    </span>
    <span className="flex flex-col min-w-0 flex-1">
      <span className="text-[13px] font-medium truncate">{name}</span>
      {sub && <span className="text-[11px] text-ink-3 truncate">{sub}</span>}
    </span>
    {end}
  </div>
);

/** Who got the notes (name, address), who was named afterwards (with
 * "Nachsenden"), and who got nothing and why; what the mail held. */
const SentList: React.FC<{
  record: MeetingRecord;
  preview: MailPreview;
  mailed: NonNullable<MailPreview["mailed"]>;
  later: MailPreview["to"];
  busy: boolean;
  onResend: (emails: string[]) => void;
}> = ({ record, preview, mailed, later, busy, onResend }) => {
  const { t, i18n } = useTranslation();
  const { settings } = useSettings();
  const transcript = settings?.meetings?.mail_transcript ?? false;
  const at = new Date(mailed.at).toLocaleTimeString(i18n.language, {
    hour: "2-digit",
    minute: "2-digit",
  });
  const nameOf = (email: string) =>
    (preview.to ?? []).find((r) => r.email.toLowerCase() === email)?.name;
  const unnamed = record.speakers.filter((s) => PLACEHOLDER.test(s));
  const label = "px-2 pt-2 pb-0.5 text-[11px] font-medium text-ink-3";
  return (
    <div
      role="dialog"
      aria-label={t("meetings.mail.sent")}
      className="absolute end-0 top-full z-30 mt-1 w-[320px] rounded-xl border border-line bg-background p-1 shadow-lg"
    >
      <div className="px-2 pt-1.5 pb-1 flex items-baseline gap-2">
        <span className="text-[13px] font-semibold">
          {t("meetings.mail.sent")}
        </span>
        <span className="text-[11px] text-ink-3">
          {t("meetings.mail.sentAt", { time: at })}
        </span>
      </div>
      {mailed.to.map((e) => (
        <SentRow
          key={e}
          name={nameOf(e) ?? e}
          sub={nameOf(e) ? e : ""}
          end={<Check width={14} height={14} className="text-moss" />}
        />
      ))}
      {later.length > 0 && (
        <>
          <div className={label}>{t("meetings.mail.namedLater")}</div>
          {later.map((r) => (
            <SentRow
              key={r.email}
              name={r.name ?? r.email}
              sub={r.name ? r.email : ""}
              end={
                <button
                  type="button"
                  disabled={busy}
                  onClick={() => onResend([r.email])}
                  className="h-6 px-2.5 rounded-md text-[12px] font-medium text-white bg-background-ui hover:bg-background-ui-hover disabled:opacity-60 cursor-pointer"
                >
                  {t("meetings.mail.resend")}
                </button>
              }
            />
          ))}
        </>
      )}
      {(preview.skipped.length > 0 || unnamed.length > 0) && (
        <>
          <div className={label}>{t("meetings.mail.notSent")}</div>
          {unnamed.map((s) => (
            <SentRow key={s} name={s} sub={t("meetings.mail.why.no_name")} />
          ))}
          {preview.skipped.map((s) => (
            <SentRow
              key={s.who}
              name={s.who}
              sub={t(`meetings.mail.why.${s.why}`, { defaultValue: "" })}
            />
          ))}
        </>
      )}
      <div className="mx-2 mt-1 pt-2 pb-1.5 border-t border-line text-[11px] text-ink-3 flex items-center gap-1.5">
        <FileText width={12} height={12} className="shrink-0" />
        {transcript
          ? t("meetings.mail.heldTranscript")
          : t("meetings.mail.held")}
      </div>
    </div>
  );
};

/**
 * How much of the toolbar shows its labels, by the space it has: 0 all, 1
 * the secondary buttons as icons, 2 every button as an icon. `row` holds
 * the buttons at their natural width; `room` is the space for them.
 * Remembers the width each tier needed, to step back up when it fits.
 */
function useToolbarTier(deps: unknown[]) {
  const room = useRef<HTMLDivElement>(null);
  const row = useRef<HTMLDivElement>(null);
  const [tier, setTier] = useState(0);
  const need = useRef<number[]>([]);
  const fit = () => {
    const r = room.current;
    const w = row.current;
    if (!r || !w) return;
    const free = r.clientWidth;
    setTier((t) => {
      need.current[t] = w.offsetWidth;
      if (w.offsetWidth > free + 0.5 && t < 2) return t + 1;
      if (t > 0 && (need.current[t - 1] ?? Infinity) <= free) return t - 1;
      return t;
    });
  };
  useLayoutEffect(fit, [tier, ...deps]);
  useEffect(() => {
    const o = new ResizeObserver(fit);
    if (room.current) o.observe(room.current);
    if (row.current) o.observe(row.current);
    return () => o.disconnect();
  }, []);
  return { room, row, tier };
}

/** The reader's toolbar: copy transcript, copy summary (grey, filled),
 * send to everyone (blue, like "Meeting starten"), and "…" (design C,
 * Robin 2026-11-26). */
export const ReaderToolbar: React.FC<{
  record: MeetingRecord;
  title: string;
  date: string;
  onDeleted: () => void;
  onError: (e: string) => void;
}> = ({ record, title, date, onDeleted, onError }) => {
  const { t, i18n } = useTranslation();
  const { copied, copy } = useCopyNote(record.id);
  const screenVideo = useScreenVideo(record.id);
  const [menu, setMenu] = useState(false);
  const [saved, setSaved] = useState(false);
  const menuRef = useRef<HTMLDivElement>(null);
  usePressAway(menu, menuRef, () => setMenu(false));
  const done = record.status.kind === "done" && !!record.note_path;
  const canReprocess =
    !record.audio_deleted &&
    (record.status.kind === "done" || record.status.kind === "failed");

  /** One HTML file anyone can open in a browser: title, date, summary. */
  const savePage = async () => {
    const name = title.replace(/[/\\:*?"<>|]/g, " ").trim() || "Meeting";
    const path = await save({
      defaultPath: `${name}.html`,
      filters: [{ name: "Web page", extensions: ["html"] }],
    });
    if (!path) return;
    const r = await commands.saveMeetingPage(record.id, path, date);
    if (r.status === "ok") {
      setSaved(true);
      setTimeout(() => setSaved(false), 1600);
    } else onError(r.error);
  };

  const item =
    "flex w-full items-center gap-2 rounded-lg px-2 py-1.5 text-[13px] text-start hover:bg-wash cursor-pointer focus:outline-none focus-visible:bg-wash";
  const check = <Check width={16} height={16} className="text-moss" />;

  const transcriptLabel =
    copied === "transcript"
      ? t("meetings.details.copied")
      : t("meetings.details.copyTranscript");
  const summaryLabel =
    copied === "summary"
      ? t("meetings.details.copied")
      : t("meetings.details.copySummary");
  // Buttons never wrap: when the labels don't fit, the secondary buttons
  // become icons first, then the primary one too (Robin, 2026-11-25).
  const { room, row, tier } = useToolbarTier([done, copied, i18n.language]);
  const iconSecondary = tier >= 1;
  const iconPrimary = tier >= 2;

  return (
    <div
      data-reader-toolbar
      className="h-[52px] shrink-0 flex items-center justify-end gap-2 px-4"
    >
      <div ref={room} className="flex-1 min-w-0 flex justify-end">
        <div ref={row} className="w-max shrink-0 flex items-center gap-2">
          {done && (
            <>
              <button
                type="button"
                onClick={() => void copy("transcript")}
                title={iconPrimary ? transcriptLabel : undefined}
                aria-label={iconPrimary ? transcriptLabel : undefined}
                className={`h-7 shrink-0 whitespace-nowrap inline-flex items-center justify-center gap-1.5 rounded-[10px] text-[13px] font-medium text-text bg-[color-mix(in_srgb,var(--color-text)_9%,transparent)] hover:bg-[color-mix(in_srgb,var(--color-text)_14%,transparent)] cursor-pointer focus:outline-none focus-visible:ring-1 focus-visible:ring-logo-primary ${iconPrimary ? "w-7" : "px-3"}`}
              >
                {copied === "transcript" ? (
                  check
                ) : (
                  <Copy width={16} height={16} />
                )}
                {!iconPrimary && transcriptLabel}
              </button>
              <button
                type="button"
                onClick={() => void copy("summary")}
                title={iconSecondary ? summaryLabel : undefined}
                aria-label={iconSecondary ? summaryLabel : undefined}
                className={`h-7 shrink-0 whitespace-nowrap inline-flex items-center justify-center gap-1.5 rounded-[10px] text-[13px] font-medium text-text bg-[color-mix(in_srgb,var(--color-text)_9%,transparent)] hover:bg-[color-mix(in_srgb,var(--color-text)_14%,transparent)] cursor-pointer focus:outline-none focus-visible:ring-1 focus-visible:ring-logo-primary ${iconSecondary ? "w-7" : "px-3"}`}
              >
                {copied === "summary" ? (
                  check
                ) : (
                  <AlignLeft width={16} height={16} />
                )}
                {!iconSecondary && summaryLabel}
              </button>
              <ErrorBoundary context="Send to everyone">
                <SendToAll
                  record={record}
                  done={done}
                  compact={iconSecondary}
                  onError={onError}
                />
              </ErrorBoundary>
            </>
          )}
        </div>
      </div>
      <div ref={menuRef} className="relative shrink-0">
        <button
          type="button"
          aria-label={t("meetings.group.more")}
          aria-haspopup="menu"
          aria-expanded={menu}
          onClick={() => setMenu((m) => !m)}
          className="size-7 flex items-center justify-center rounded-lg text-ink-2 hover:bg-wash hover:text-text cursor-pointer focus:outline-none focus-visible:ring-1 focus-visible:ring-logo-primary"
        >
          {saved ? check : <MoreHorizontal width={16} height={16} />}
        </button>
        {menu && (
          <div
            role="menu"
            className="absolute end-0 top-full z-30 mt-1 w-60 rounded-xl border border-line bg-background p-1 shadow-lg"
          >
            {record.note_path && (
              <button
                type="button"
                role="menuitem"
                className={item}
                onClick={() => {
                  setMenu(false);
                  void commands.openMeetingNote(record.id);
                }}
              >
                <FileText width={16} height={16} className="text-ink-2" />
                {t("meetings.openNote")}
              </button>
            )}
            {record.note_path && (
              <button
                type="button"
                role="menuitem"
                className={item}
                onClick={() => {
                  setMenu(false);
                  void revealItemInDir(record.note_path!).catch((e) =>
                    onError(String(e)),
                  );
                }}
              >
                <FolderOpen width={16} height={16} className="text-ink-2" />
                {t("meetings.group.show")}
              </button>
            )}
            {screenVideo && (
              <button
                type="button"
                role="menuitem"
                className={item}
                onClick={() => {
                  setMenu(false);
                  const v = screenVideo;
                  void commands.videoReveal(
                    v.rendered ? `${v.folder}/${v.rendered}` : v.folder,
                  );
                }}
              >
                <Monitor width={16} height={16} className="text-ink-2" />
                {t("meetings.screenVideo")}
              </button>
            )}
            {done && (
              <button
                type="button"
                role="menuitem"
                className={item}
                title={t("meetings.details.savePageHint")}
                onClick={() => {
                  setMenu(false);
                  void savePage();
                }}
              >
                <Globe width={16} height={16} className="text-ink-2" />
                {t("meetings.details.savePage")}
              </button>
            )}
            {canReprocess && (
              <button
                type="button"
                role="menuitem"
                className={item}
                onClick={() => {
                  setMenu(false);
                  void commands.reprocessMeeting(record.id);
                }}
              >
                <RotateCcw width={16} height={16} className="text-ink-2" />
                {t("meetings.reprocess")}
              </button>
            )}
            {!deleteBlock(record) && (
              <button
                type="button"
                role="menuitem"
                className={`${item} text-error`}
                onClick={() => {
                  setMenu(false);
                  // Gone from the list at once; the files follow.
                  void useMeetingStore
                    .getState()
                    .remove(record.id)
                    .then(onDeleted);
                }}
              >
                <Trash2 width={16} height={16} />
                {t("meetings.delete")}
              </button>
            )}
          </div>
        )}
      </div>
    </div>
  );
};
