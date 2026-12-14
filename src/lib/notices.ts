import type { TFunction } from "i18next";
import i18n from "i18next";
import { platform } from "@tauri-apps/plugin-os";
import type { Notice, NoticeCode } from "@/bindings";
import { formatResetTime } from "@/lib/utils/format";

interface NoticeDisplay {
  title: string;
  // Without one, the Live overlay shows the notice's detail instead.
  explanation?: (
    t: TFunction,
    notice?: Pick<Notice, "resets_at" | "detail" | "fix">,
  ) => string;
  // Details that are keys for the explanation, not text for the person.
  keyDetails?: readonly string[];
}

// See "Error notices" in AGENTS.md for how to add a code.
const NOTICE_DISPLAY: Record<NoticeCode, NoticeDisplay> = {
  TranscriptionFailed: {
    title: "errors.transcriptionFailedTitle",
  },
  PasteFailed: {
    title: "errors.pasteFailedTitle",
    explanation: (t) => t("errors.pasteFailed"),
  },
  PasteBlockedElevated: {
    title: "errors.pasteBlockedElevatedTitle",
    explanation: (t) => t("errors.pasteBlockedElevated"),
  },
  PasteUnconfirmed: {
    title: "errors.pasteUnconfirmedTitle",
    explanation: (t) => t("errors.pasteUnconfirmed"),
  },
  NoMicrophone: {
    title: "errors.noInputDeviceTitle",
    explanation: (t) => t("errors.noInputDevice"),
  },
  MicrophoneSilent: {
    title: "errors.microphoneSilentTitle",
    explanation: (t) => t("errors.microphoneSilent"),
  },
  MicPermissionDenied: {
    title: "errors.micPermissionDeniedTitle",
    explanation: (t) =>
      t(`errors.micPermissionDenied.${platform()}`, {
        defaultValue: t("errors.micPermissionDenied.generic"),
      }),
  },
  RecordingFailed: {
    title: "errors.recordingFailedTitle",
  },
  ModelLoadFailed: {
    title: "errors.modelLoadFailedTitle",
    explanation: (t) => t("errors.modelLoadFailed"),
  },
  NoModelSelected: {
    title: "errors.noModelSelectedTitle",
    explanation: (t) => t("errors.noModelSelected"),
  },
  MeetingStartFailed: {
    title: "errors.meetingStartFailedTitle",
    explanation: (t) => t("errors.meetingStartFailed"),
  },
  MeetingStopFailed: {
    title: "errors.meetingStopFailedTitle",
    explanation: (t) => t("errors.meetingStopFailed"),
  },
  PostProcessFailed: {
    title: "errors.postProcessFailedTitle",
    explanation: (t) => t("errors.postProcessFailed"),
  },
  FileTranscriptionFailed: {
    title: "errors.fileTranscriptionFailedTitle",
  },
  FilePostProcessFailed: {
    title: "errors.filePostProcessFailedTitle",
    explanation: (t) => t("errors.filePostProcessFailed"),
  },
  HookFailed: {
    title: "errors.hookFailedTitle",
    explanation: (t) => t("errors.hookFailed"),
  },
  HooksConfigInvalid: {
    title: "errors.hooksConfigInvalidTitle",
    explanation: (t) => t("errors.hooksConfigInvalid"),
  },
  CliSignedOut: {
    title: "errors.cliSignedOutTitle",
    explanation: (t) => t("errors.cliSignedOut"),
  },
  CliLimitReached: {
    title: "errors.cliLimitReachedTitle",
    explanation: (t, notice) =>
      notice?.resets_at
        ? t("errors.cliLimitReachedUntil", {
            time: formatResetTime(notice.resets_at, i18n.language),
          })
        : t("errors.cliLimitReached"),
  },
  CliFailed: {
    title: "errors.cliFailedTitle",
    explanation: (t) => t("errors.cliFailed"),
  },
  SummaryWaiting: {
    title: "errors.summaryWaitingTitle",
    explanation: (t, notice) =>
      notice?.detail === "memory"
        ? t("errors.summaryWaitingMemory")
        : t("errors.summaryWaiting"),
    keyDetails: ["memory", "model"],
  },
  ScreenNotRecorded: {
    title: "errors.screenNotRecordedTitle",
    explanation: (t, notice) =>
      notice?.detail === "not_allowed"
        ? t("errors.screenNotRecordedNotAllowed")
        : t("errors.screenNotRecorded"),
    keyDetails: ["not_allowed"],
  },
  // The detail is the meeting's title; the fix says why and draws the button.
  NotesNotSent: {
    title: "errors.notesNotSentTitle",
    explanation: (t, notice) => {
      const fix = notice?.fix;
      if (fix?.kind === "reconnect_gmail") return t("errors.notesNotSentGmail");
      if (fix?.kind === "system_settings" && fix.pane === "automation")
        return t("errors.notesNotSentMail");
      if (fix?.kind === "system_settings" && fix.pane === "calendars")
        return t("errors.notesNotSentCalendar");
      return "";
    },
  },
  SlackNotPosted: {
    title: "errors.slackNotPostedTitle",
    explanation: (t) => t("errors.slackNotPosted"),
  },
};

export const noticeDisplay = (code: NoticeCode) => NOTICE_DISPLAY[code];
