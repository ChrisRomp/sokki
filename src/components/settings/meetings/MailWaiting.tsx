import React from "react";
import { useTranslation } from "react-i18next";
import { Clock } from "lucide-react";
import { commands, type MailPreview, type MeetingRecord } from "@/bindings";
import { notify } from "@/stores/noticeStore";

/**
 * The notes mail waits 15 minutes after the note is done, so a wrong name
 * can be fixed before it goes out (Robin, 3 Dec 2026; meeting/mail.rs
 * `mail_at`). One line under the speakers, the names you'd fix right above
 * it: "Notizen gehen um 14:47 an Lea Brandt, Jonas Weber · Jetzt senden ·
 * Nicht senden" (Robin's pick B of four, 3 Dec 2026).
 */

/** The time the mail goes, "14:47", or null when nothing waits. */
export const useMailAt = (record: MeetingRecord): string | null => {
  const { i18n } = useTranslation();
  if (!record.mail_at || record.mailed) return null;
  const at = new Date(record.mail_at);
  if (Number.isNaN(at.getTime())) return null;
  return at.toLocaleTimeString(i18n.language, {
    hour: "2-digit",
    minute: "2-digit",
  });
};

export const recipientNames = (preview: MailPreview | null): string =>
  (preview?.to ?? []).map((r) => r.name || r.email).join(", ");

export const sendNow = async (id: string, onError?: (e: string) => void) => {
  const r = await commands.meetingMailSend(id).catch((e) => ({
    status: "error" as const,
    error: String(e),
  }));
  // A failure with a button is on screen already, as a notice
  // (meeting/mail.rs, SHOWN_AS_NOTICE).
  if (r?.status === "error" && r.error !== SHOWN_AS_NOTICE) onError?.(r.error);
};

/** The send failed and its notice with the fix button shows already. */
export const SHOWN_AS_NOTICE = "shown_as_notice";

export const holdMail = async (id: string, failed: string) => {
  const r = await commands.meetingMailHold(id).catch((e) => ({
    status: "error" as const,
    error: String(e),
  }));
  if (r?.status === "error")
    notify({ title: failed, detail: r.error, level: "error" });
};

const link =
  "text-ink-2 underline underline-offset-2 hover:text-text cursor-pointer";

export const MailWaitingLine: React.FC<{
  record: MeetingRecord;
  preview: MailPreview | null;
}> = ({ record, preview }) => {
  const { t } = useTranslation();
  const at = useMailAt(record);
  if (!at) return null;
  return (
    <p
      data-mail-waiting
      className="flex flex-wrap items-center gap-x-1.5 text-[12px] text-ink-2"
    >
      <Clock width={13} height={13} className="text-ink-3 shrink-0" />
      <span>
        {t("meetings.mail.waitLine", {
          time: at,
          names: recipientNames(preview),
        })}
      </span>
      <span className="text-ink-3">·</span>
      <button
        type="button"
        className={link}
        onClick={() =>
          void sendNow(record.id, (e) => notify({ title: e, level: "error" }))
        }
      >
        {t("meetings.mail.sendNow")}
      </button>
      <span className="text-ink-3">·</span>
      <button
        type="button"
        className={link}
        onClick={() => void holdMail(record.id, t("speakers.saveFailed"))}
      >
        {t("meetings.mail.hold")}
      </button>
    </p>
  );
};
