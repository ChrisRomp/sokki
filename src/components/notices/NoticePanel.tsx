import React, { useEffect, useState } from "react";
import { useTranslation } from "react-i18next";
import { X } from "lucide-react";
import {
  commands,
  type Fix,
  type NoticeCode,
  type NoticeLevel,
} from "@/bindings";
import { NoticeBadgeIcon } from "@/components/icons/NoticeBadgeIcon";
import { FixButton } from "@/lib/fix";
import { useHoverTimer } from "@/lib/hoverTimer";
import { noticeDisplay } from "@/lib/notices";
import { type LocalNotice, useNoticeStore } from "@/stores/noticeStore";

// Longer than a usual toast: a notice can carry a raw error worth reading.
const TOAST_MS = 8000;

/** Failures that point at a bug in Sokki, so a report helps: not the
 * person's setup (no microphone, a permission, a signed-out CLI, their own
 * hooks). */
const REPORTABLE: ReadonlySet<NoticeCode> = new Set<NoticeCode>([
  "TranscriptionFailed",
  "PasteFailed",
  "MicrophoneSilent",
  "RecordingFailed",
  "ModelLoadFailed",
  "PostProcessFailed",
  "FileTranscriptionFailed",
  "FilePostProcessFailed",
  "MeetingStartFailed",
  "MeetingStopFailed",
  "CliFailed",
  "ScreenNotRecorded",
]);

/** "Send this error to Sokki?" under a notice, for someone with "Send
 * error reports" off: "Send" sends this one report (consent for this case
 * only, Robin 3 Dec 2026); "Don't send" sends nothing, and the answer stays
 * on this Mac. */
interface ReportAsk {
  state: "ask" | "sent";
  onSend: () => void;
  onSkip: () => void;
}

const ReportRow: React.FC<ReportAsk> = ({ state, onSend, onSkip }) => {
  const { t } = useTranslation();
  if (state === "sent")
    return <p className="mt-1.5 text-ink-3">{t("sokki.errorReport.sent")}</p>;
  return (
    <div className="mt-2 flex flex-col gap-1.5 rounded-md bg-wash px-2.5 py-2">
      <p className="font-medium text-text">{t("sokki.errorReport.ask")}</p>
      <p>{t("sokki.errorReport.text")}</p>
      <div className="mt-0.5 grid grid-cols-2 gap-1.5">
        <button
          type="button"
          onClick={onSkip}
          className="h-7 cursor-pointer rounded-md border border-line-strong text-text hover:bg-background focus:outline-none focus-visible:ring-1 focus-visible:ring-logo-primary"
        >
          {t("sokki.errorReport.dontSend")}
        </button>
        <button
          type="button"
          onClick={onSend}
          className="h-7 cursor-pointer rounded-md bg-background-ui font-medium text-white hover:bg-background-ui-hover focus:outline-none focus-visible:ring-1 focus-visible:ring-logo-primary"
        >
          {t("sokki.errorReport.send")}
        </button>
      </div>
    </div>
  );
};

interface NoticeRowProps {
  level: NoticeLevel;
  title: string;
  explanation?: string;
  detail?: string | null;
  action?: LocalNotice["action"];
  /** The one button that ends the problem (docs/design/fix-in-place.md). */
  fix?: Fix | null;
  report?: ReportAsk;
  onDismiss: () => void;
}

const NoticeRow: React.FC<NoticeRowProps> = ({
  level,
  title,
  explanation,
  detail,
  action,
  fix,
  report,
  onDismiss,
}) => {
  const { t } = useTranslation();
  const color = level === "error" ? "text-error" : "text-warning";

  return (
    <div className="flex items-start gap-2.5 px-3 py-2.5">
      <NoticeBadgeIcon className={`mt-[3px] h-3.5 w-3.5 shrink-0 ${color}`} />
      <div className="min-w-0 flex-1 select-text break-words">
        <p className="text-sm font-medium text-text">{title}</p>
        {explanation && <p className="mt-0.5">{explanation}</p>}
        {detail && <p className="mt-0.5 text-ink-3">{detail}</p>}
        {action && (
          <button
            type="button"
            onClick={action.onClick}
            className="mt-1 cursor-pointer rounded-sm text-text underline underline-offset-2 focus:outline-none focus-visible:ring-1 focus-visible:ring-logo-primary"
          >
            {action.label}
          </button>
        )}
        {fix && <FixButton fix={fix} className="mt-1.5" />}
        {report && <ReportRow {...report} />}
      </div>
      <button
        type="button"
        aria-label={t("common.close")}
        onClick={onDismiss}
        className="-me-1 -mt-0.5 shrink-0 cursor-pointer rounded-md p-1 text-ink-3 transition-colors hover:text-text focus:outline-none focus-visible:ring-1 focus-visible:ring-logo-primary"
      >
        <X className="h-3.5 w-3.5" />
      </button>
    </div>
  );
};

const NoticeCard: React.FC<{
  children: React.ReactNode;
  /** A toast with a sign-in to redo stays until it's answered: what failed
   * waits for that one click. */
  stay: boolean;
}> = ({ children, stay }) => {
  const toasts = useNoticeStore((s) => s.toasts);
  const panelOpen = useNoticeStore((s) => s.panelOpen);
  const footerShown = useNoticeStore((s) => s.footerShown);
  const hide = useNoticeStore((s) => s.hide);
  const [hovered, setHovered] = useState(false);

  // `toasts` changes with every new notice, which restarts the time. Under
  // the mouse it stands still and goes on from there (Robin 2026-11-30:
  // "Hovering on disappearing boxes should always freeze the timer").
  useHoverTimer(panelOpen || stay ? null : toasts, TOAST_MS, hovered, hide);

  // Only the open list closes this way. A toast ends by itself, and dialogs
  // and shortcut capture have their own use for Escape.
  useEffect(() => {
    if (!panelOpen) return;
    const handleKeyDown = (event: KeyboardEvent) => {
      if (event.key === "Escape") hide();
    };
    const handleClickOutside = (event: MouseEvent) => {
      if (!(event.target as Element).closest("[data-notices]")) hide();
    };
    document.addEventListener("keydown", handleKeyDown);
    document.addEventListener("mousedown", handleClickOutside);
    return () => {
      document.removeEventListener("keydown", handleKeyDown);
      document.removeEventListener("mousedown", handleClickOutside);
    };
  }, [panelOpen, hide]);

  // Over dialogs. Onboarding has no footer, and its Continue button is where
  // the card would be, so there it sits below the window's top bar.
  const position = footerShown ? "bottom-9" : "top-14";

  return (
    <div
      data-notices
      onMouseEnter={() => setHovered(true)}
      onMouseLeave={() => setHovered(false)}
      className={`fixed ${position} end-4 z-[60] max-h-[60vh] w-80 divide-y divide-line overflow-y-auto rounded-lg border border-line bg-background text-xs text-ink-2 shadow-lg motion-safe:animate-rise`}
    >
      {children}
    </div>
  );
};

/**
 * The only place messages are drawn. It's mounted outside the app's screens, so
 * it also works during onboarding, and a toast opens into the panel in place:
 * they're this one card, showing some notices or all of them.
 */
export const NoticePanel: React.FC = () => {
  const { t } = useTranslation();
  const notices = useNoticeStore((s) => s.notices);
  const local = useNoticeStore((s) => s.local);
  const toasts = useNoticeStore((s) => s.toasts);
  const panelOpen = useNoticeStore((s) => s.panelOpen);
  const dismiss = useNoticeStore((s) => s.dismiss);
  const clearLocal = useNoticeStore((s) => s.clearLocal);
  // Whether to offer "Send this error to Sokki?" (Send error reports off),
  // and what was answered per error, for this run.
  const [offer, setOffer] = useState(false);
  const [answered, setAnswered] = useState<Record<string, "sent" | "no">>({});
  const hasReportable = notices.some((n) => REPORTABLE.has(n.code));
  useEffect(() => {
    if (!hasReportable) return;
    void commands.errorReportOffer().then(setOffer);
  }, [hasReportable]);

  const isShown = (id: string) => panelOpen || toasts.includes(id);
  const rows: (NoticeRowProps & { id: string })[] = [
    ...local
      .filter((notice) => isShown(notice.id))
      .map(({ id, level, title, detail, action }) => ({
        id,
        level,
        title,
        detail,
        action,
        onDismiss: () => clearLocal(id),
      })),
    ...notices
      .filter((notice) => isShown(notice.source))
      .map((notice) => {
        const { title, explanation, keyDetails } = noticeDisplay(notice.code);
        const key = `${notice.code}|${notice.detail ?? ""}`;
        const report: ReportAsk | undefined =
          offer && REPORTABLE.has(notice.code) && answered[key] !== "no"
            ? {
                state: answered[key] === "sent" ? "sent" : "ask",
                onSend: () => {
                  setAnswered((a) => ({ ...a, [key]: "sent" }));
                  void commands.sendErrorReport(notice.code, notice.detail);
                },
                onSkip: () => setAnswered((a) => ({ ...a, [key]: "no" })),
              }
            : undefined;
        return {
          report,
          id: notice.source,
          level: notice.level,
          title: t(title),
          explanation: explanation?.(t, notice),
          detail:
            notice.detail && keyDetails?.includes(notice.detail)
              ? null
              : notice.detail,
          fix: notice.fix,
          onDismiss: () => dismiss(notice),
        };
      }),
  ];

  return (
    <>
      {/* Always mounted: a screen reader only announces changes to a live
          region that was already there. New toasts only: the open list is
          content to move through, not to read out. */}
      <div role="status" aria-atomic="true" className="sr-only">
        {rows
          .filter(({ id }) => toasts.includes(id))
          .flatMap(({ title, explanation, detail }) => [
            title,
            explanation,
            detail,
          ])
          .filter(Boolean)
          .map((line, index) => (
            <p key={index}>{line}</p>
          ))}
      </div>
      {rows.length > 0 && (
        <NoticeCard
          stay={
            !panelOpen &&
            rows.some((row) => row.fix?.kind.startsWith("reconnect_"))
          }
        >
          {rows.map(({ id, ...row }) => (
            <NoticeRow key={id} {...row} />
          ))}
        </NoticeCard>
      )}
    </>
  );
};
