import { platform } from "@tauri-apps/plugin-os";
import React, { useEffect, useRef, useState } from "react";
import ReactDOM from "react-dom/client";
import { useTranslation } from "react-i18next";
import {
  MessageSquare,
  Mic,
  Monitor,
  RefreshCw,
  Settings,
  Video,
} from "lucide-react";
import "@/i18n";
import { listen } from "@tauri-apps/api/event";
import { commands } from "@/bindings";
import { SokkiAppIcon } from "@/components/icons/SokkiLogo";
import { HoverTimer } from "@/lib/hoverTimer";
import { keycapLabels } from "@/lib/utils/keyboard";
import "./prompt.css";

const params = new URLSearchParams(window.location.search);
const kindParam = params.get("kind");
const kind =
  kindParam === "ended" ||
  kindParam === "auto" ||
  kindParam === "reminder" ||
  kindParam === "chat" ||
  kindParam === "fix"
    ? kindParam
    : "started";
const app = params.get("app") ?? "";
const offerScreen = params.get("screen") === "1";
/** Seconds until the question answers itself (meeting/prompt.rs): "Call in
 * Zoom" counts as "Not now", "Call ended" stops, the Auto-Start card goes. */
const secs = Number(params.get("secs") ?? "0");
/** The meeting key as set ("option+m"), printed "⌥M" on the Mac and
 * "Alt+M" on Windows. It answers the question (docs/design/meeting-events.md, D4). */
const os = platform() === "windows" ? "windows" : "macos";
const meetingKey = keycapLabels(params.get("key") ?? "", os).join(
  os === "macos" ? "" : "+",
);

const answer = (value: string) => void commands.meetingPromptAnswer(value);

/** Sokki, small, above the first line of every row (meeting-events.md, D2;
 * Robin 2026-11-27: "Da muss unbedingt unser Icon rein, und sokki mit
 * Namen, sonst checkt man das nicht!"). */
const By: React.FC = () => <span className="row-by">{"Sokki"}</span>;

/** The meeting key in a primary button. */
const Key: React.FC = () =>
  meetingKey ? <kbd className="row-kbd">{meetingKey}</kbd> : null;

/**
 * Whether the mouse is on the row. The app tells the page (meeting/prompt.rs
 * `track_hover`): a window that isn't key gets no mouse moves of its own.
 * The page's own hover counts too, for when Sokki is in front.
 */
function useHover(): [
  boolean,
  { onMouseEnter: () => void; onMouseLeave: () => void },
] {
  const [fromApp, setFromApp] = useState(false);
  const [own, setOwn] = useState(false);
  useEffect(() => {
    const off = listen<boolean>("meeting-prompt-hover", (e) =>
      setFromApp(e.payload),
    );
    return () => void off.then((fn) => fn());
  }, []);
  return [
    fromApp || own,
    { onMouseEnter: () => setOwn(true), onMouseLeave: () => setOwn(false) },
  ];
}

/** A rectangle in this page, as Rust's `pointer::Rect`. */
const rectOf = (e: Element) => {
  const r = e.getBoundingClientRect();
  return { x: r.x, y: r.y, w: r.width, h: r.height };
};

/**
 * Tells the app where this page's buttons and rows are, whenever that
 * changes (`crate::pointer::pointer_areas`). The window is never key, so
 * the page gets no mouse moves of its own while another app is in front:
 * the app shows the pointing hand over a button, and the reminder's X for
 * the row the mouse is on (Robin 2026-12-01). `ready`: once the page
 * listens for the hover, so the app's first answer isn't lost.
 */
function usePointerAreas(ready = true) {
  useEffect(() => {
    if (!ready) return;
    let last = "";
    const send = () => {
      const click = [...document.querySelectorAll("button")].map(rectOf);
      const rows = [...document.querySelectorAll(".reminder-row")].map(rectOf);
      const now = JSON.stringify([click, rows]);
      if (now === last) return;
      last = now;
      void commands.pointerAreas(click, rows);
    };
    send();
    const seen = new MutationObserver(send);
    seen.observe(document.body, {
      subtree: true,
      childList: true,
      attributes: true,
    });
    window.addEventListener("resize", send);
    return () => {
      seen.disconnect();
      window.removeEventListener("resize", send);
    };
  }, [ready]);
}

/**
 * Lights up the button the mouse is on. The app tells the page which one
 * (`pointer-button`, its index among the page's buttons as
 * `usePointerAreas` sent them; meeting/prompt.rs and meeting/reminder.rs):
 * the window is never key, so CSS `:hover` never fires while another app is
 * in front (Robin 2026-12-08: "I see no button highlighting … that makes
 * the banner seem broken to me"). The CSS draws `[data-hover]` like
 * `:hover`. Once for the whole page, so every row gets it.
 */
function useButtonHover() {
  useEffect(() => {
    const off = listen<number | null>("pointer-button", (e) => {
      const buttons = [...document.querySelectorAll("button")];
      buttons.forEach((b, i) => {
        if (i === e.payload) b.setAttribute("data-hover", "");
        else b.removeAttribute("data-hover");
      });
    });
    return () => void off.then((fn) => fn());
  }, []);
}

const Page: React.FC = () => {
  useButtonHover();
  return kind === "auto" ? (
    <AutoCard />
  ) : kind === "ended" ? (
    <EndedCard />
  ) : kind === "reminder" ? (
    <Reminder />
  ) : kind === "chat" ? (
    <ChatRow />
  ) : kind === "fix" ? (
    <FixRow />
  ) : (
    <CallRow />
  );
};

/**
 * Seconds left until the question answers itself; stands still while
 * `held` (the mouse is on the row) and goes on with at least a second when
 * it leaves, as the app's clock does (norm D3, WCAG 2.2.1; the shared clock
 * in `@/lib/hoverTimer`).
 */
function useRemaining(total: number, held: boolean): number {
  const timer = useRef<HoverTimer | null>(null);
  if (!timer.current && total > 0)
    timer.current = new HoverTimer(total * 1000, Date.now());
  const [left, setLeft] = useState(total);
  useEffect(() => {
    const t = timer.current;
    if (!t) return;
    t.setHeld(held, Date.now());
    setLeft(t.left(Date.now()) / 1000);
    if (held) return;
    const id = window.setInterval(
      () => setLeft(t.left(Date.now()) / 1000),
      100,
    );
    return () => window.clearInterval(id);
  }, [held]);
  return left;
}

/** The thin bar along the bottom that drains to the default answer. */
const Countdown: React.FC<{ left: number; total: number }> = ({
  left,
  total,
}) =>
  total > 0 ? (
    <span className="countdown" aria-hidden>
      <span
        className="countdown-bar"
        style={{ width: `${(left / total) * 100}%` }}
      />
    </span>
  ) : null;

const CloseX: React.FC<{ onClick: () => void; label: string }> = ({
  onClick,
  label,
}) => (
  <button
    type="button"
    className="auto-close"
    aria-label={label}
    onClick={onClick}
  >
    <svg width="9" height="9" viewBox="0 0 24 24" aria-hidden>
      <path
        d="M6 6l12 12M18 6 6 18"
        stroke="currentColor"
        strokeWidth="3.2"
        strokeLinecap="round"
      />
    </svg>
  </button>
);

/**
 * A meeting started by itself (canvas M2.2): one line like a macOS
 * notification, with an Auto-Start switch and an X over the corner that
 * shows with the mouse. The pill shows the recording, so nothing here says
 * it goes on. The switch flips at once and answers "off" a moment later,
 * so the user sees it go off; the X answers "close".
 */
const AutoCard: React.FC = () => {
  const { t } = useTranslation();
  const [on, setOn] = useState(true);
  usePointerAreas();
  const [hover, hoverProps] = useHover();
  const left = useRemaining(secs, hover);
  const turnOff = () => {
    if (!on) return;
    setOn(false);
    window.setTimeout(() => answer("off"), 700);
  };
  return (
    <div className="auto-stage">
      <div
        className={`auto-card${hover ? " is-hover" : ""}`}
        role="dialog"
        aria-labelledby="prompt-title"
        {...hoverProps}
      >
        <CloseX
          label={t("meetings.prompt.close")}
          onClick={() => answer("close")}
        />
        <span className="auto-icon" aria-hidden>
          <SokkiAppIcon size={28} />
        </span>
        <span className="reminder-text">
          <By />
          <span className="auto-title" id="prompt-title">
            {t("meetings.prompt.autoTitle")}
          </span>
        </span>
        <button
          type="button"
          className="auto-switch"
          role="switch"
          aria-checked={on}
          onClick={turnOff}
        >
          {t("meetings.prompt.autoSwitch")}
          <span className="track" aria-hidden>
            <span className="knob" />
          </span>
        </button>
        <Countdown left={left} total={secs} />
      </div>
    </div>
  );
};

/** One meeting in the reminder, as meeting/reminder.rs sends it. */
type ReminderRow = {
  key: string;
  title: string;
  /** Unix seconds. */
  start: number;
  end: number;
  /** "Zoom", "Meet", "Teams" …; null: in person, the button only records. */
  service: string | null;
  /** Without a call link: what the event offers instead (reminder.rs
   * `Place`). */
  place?: ReminderPlace | null;
};

type ReminderPlace =
  | { kind: "phone"; text: string }
  | { kind: "in_person"; text: string }
  | { kind: "nothing" };

const readRows = (): ReminderRow[] => {
  try {
    const rows = JSON.parse(params.get("rows") ?? "[]");
    return Array.isArray(rows) ? (rows as ReminderRow[]) : [];
  } catch {
    return [];
  }
};

const act = (key: string, action: string) =>
  void commands.meetingReminderAction(key, action);

/** What an event without a call link offers: the kind in words for the
 * time line ("Telefonat", "Vor Ort", "Kein Link") and the number or place
 * for after the title. */
const placeText = (
  place: ReminderPlace | null | undefined,
  t: (key: string) => string,
): { kind: string; detail: string | null } => {
  if (place?.kind === "phone")
    return { kind: t("meetings.reminder.phone"), detail: place.text };
  if (place?.kind === "in_person")
    return { kind: t("meetings.reminder.inPerson"), detail: place.text };
  return { kind: t("meetings.reminder.noLink"), detail: null };
};

/** "10:00 – 10:30" in the app's language. */
const clock = (s: number, locale: string) =>
  new Date(s * 1000).toLocaleTimeString(locale, {
    hour: "2-digit",
    minute: "2-digit",
  });

/**
 * The reminder one minute before a calendar meeting (canvas 1N, Robin's
 * pick 2026-11-29): a compact row per meeting with the Sokki mark, time and
 * title, a gear to its switch in Settings, and one button. With a call link
 * the button names the service and joins it, recording; in person it says
 * "Record"; its screen half (canvas 1U) records the screen too. Once the meeting has begun, the time says how long it still
 * goes and a thin bar fills from start to end. The X shows with the mouse.
 */
const Reminder: React.FC = () => {
  const { t, i18n } = useTranslation();
  const [rows] = useState(readRows);
  const [now, setNow] = useState(() => Date.now() / 1000);
  // Clicked rows go at once; the window follows from Rust.
  const [gone, setGone] = useState<string[]>([]);
  useEffect(() => {
    const id = window.setInterval(() => setNow(Date.now() / 1000), 5000);
    return () => window.clearInterval(id);
  }, []);
  const click = (key: string, action: string) => {
    setGone((g) => [...g, key]);
    act(key, action);
  };
  // The row the mouse is on, from the app (reminder.rs `track_pointer`):
  // its X shows although the window isn't key. CSS `:hover` covers it while
  // Sokki is in front.
  const [hoverRow, setHoverRow] = useState<number | null>(null);
  const [listening, setListening] = useState(false);
  useEffect(() => {
    const off = listen<number | null>("meeting-reminder-hover", (e) =>
      setHoverRow(e.payload),
    );
    void off.then(() => setListening(true));
    return () => void off.then((fn) => fn());
  }, []);
  usePointerAreas(listening);
  return (
    <div className="reminder-stage">
      {rows
        .filter((r) => !gone.includes(r.key))
        .map((r, i) => {
          const begun = now >= r.start;
          const since = Math.max(1, Math.floor((now - r.start) / 60));
          const left = Math.max(1, Math.ceil((r.end - now) / 60));
          const share = Math.min(
            1,
            Math.max(0, (now - r.start) / Math.max(1, r.end - r.start)),
          );
          // Without a call link the time line says what the event offers
          // instead, so nobody looks for a call to join (Robin 2026-12-15:
          // "it wasn't clear to me that it's gonna be via phone").
          const place = r.service ? null : placeText(r.place, t);
          const label = r.service
            ? t("meetings.reminder.joinLabel", { service: r.service })
            : t("meetings.reminder.recordLabel");
          const screenHint = r.service
            ? t("meetings.reminder.joinScreen")
            : t("meetings.reminder.recordScreen");
          const screenLabel = r.service
            ? t("meetings.reminder.joinScreenLabel", { service: r.service })
            : t("meetings.reminder.recordScreenLabel");
          return (
            <div
              key={r.key}
              className={`reminder-row${begun ? " begun" : ""}${hoverRow === i ? " is-hover" : ""}`}
              role="dialog"
              aria-label={r.title}
            >
              <CloseX
                label={t("meetings.prompt.close")}
                onClick={() => click(r.key, "close")}
              />
              <span className="auto-icon" aria-hidden>
                <SokkiAppIcon size={28} />
              </span>
              <span className="reminder-text">
                <By />
                <span className="reminder-time">
                  {place
                    ? begun
                      ? t("meetings.reminder.left", { left })
                      : clock(r.start, i18n.language)
                    : begun
                      ? t("meetings.reminder.running", { since, left })
                      : `${clock(r.start, i18n.language)} – ${clock(r.end, i18n.language)}`}
                  {place && (
                    <span className="reminder-place"> · {place.kind}</span>
                  )}
                </span>
                {place?.detail ? (
                  <span className="reminder-title reminder-sub">
                    <span className="reminder-sub-title">{r.title}</span>
                    <span className="reminder-detail">
                      {" · "}
                      {place.detail}
                    </span>
                  </span>
                ) : (
                  <span className="reminder-title">{r.title}</span>
                )}
              </span>
              <button
                type="button"
                className="reminder-gear"
                aria-label={t("meetings.reminder.settings")}
                title={t("meetings.reminder.settings")}
                onClick={() => click(r.key, "settings")}
              >
                <Settings width={14} height={14} aria-hidden />
              </button>
              {/* One button in two halves (canvas 1U, Robin 2026-11-29):
                  the service joins and records the sound, the screen half
                  joins and records the screen too. Each is one click. */}
              <span className="reminder-split">
                <button
                  type="button"
                  className="reminder-go"
                  aria-label={label}
                  onClick={() => click(r.key, r.service ? "join" : "record")}
                >
                  {r.service ? (
                    <Video width={15} height={15} aria-hidden />
                  ) : (
                    <Mic width={14} height={14} aria-hidden />
                  )}
                  {r.service ?? t("meetings.reminder.record")}
                  {/* The meeting key clicks the first row (reminder.rs). */}
                  {i === 0 && <Key />}
                </button>
                <button
                  type="button"
                  className="reminder-screen"
                  aria-label={screenLabel}
                  onClick={() =>
                    click(r.key, r.service ? "join_screen" : "record_screen")
                  }
                >
                  <Monitor width={15} height={15} aria-hidden />
                  <span className="reminder-hint" aria-hidden>
                    {screenHint}
                  </span>
                </button>
              </span>
              {begun && (
                <span className="reminder-bar" aria-hidden>
                  <span style={{ width: `${share * 100}%` }} />
                </span>
              )}
            </div>
          );
        })}
    </div>
  );
};

/**
 * The call ended (canvas Call-Ende-1, Robin's pick 2026-11-30): one row like
 * the reminder, "Sokki stops in 4 s" counting down over a draining bar that
 * stands still under the mouse. Without a click Sokki stops; "Keep
 * recording" keeps it and the row says so until Rust closes it, "Stop" (or
 * the meeting key) stops at once.
 */
const EndedCard: React.FC = () => {
  const { t } = useTranslation();
  usePointerAreas();
  const [kept, setKept] = useState(false);
  const [hover, hoverProps] = useHover();
  const left = useRemaining(secs, hover || kept);
  const keep = () => {
    setKept(true);
    answer("keep");
  };
  return (
    <div className="reminder-stage">
      <div
        className={`reminder-row ended-row${hover ? " is-hover" : ""}`}
        role="dialog"
        aria-labelledby="prompt-title"
        {...hoverProps}
      >
        <span className="auto-icon" aria-hidden>
          <SokkiAppIcon size={28} />
        </span>
        <span className="reminder-text">
          <By />
          <span className="reminder-time" id="prompt-title">
            {kept
              ? t("meetings.prompt.keptTitle")
              : t("meetings.prompt.endedShort")}
          </span>
          <span className="reminder-title">
            {kept
              ? t("meetings.prompt.keptHint")
              : t("meetings.prompt.endedCountdown", {
                  count: Math.ceil(left),
                })}
          </span>
        </span>
        {!kept && (
          <>
            <button
              type="button"
              className="ended-stop"
              onClick={() => answer("stop")}
            >
              {t("meetings.prompt.stop")}
            </button>
            <button
              type="button"
              className="reminder-go ended-keep"
              onClick={keep}
            >
              {t("meetings.prompt.keep")}
            </button>
            <Countdown left={left} total={secs} />
          </>
        )}
      </div>
    </div>
  );
};

/**
 * A call app took the microphone (meeting-events.md, D1–D4, Robin's picks
 * 2026-11-30): one row like the calendar reminder, "Sokki" over "Call in
 * Zoom" (canvas D2 B, D4 A); one button that records, with the meeting key in
 * it, and its screen half (canvas 1U) that records the screen too; the gear
 * goes to the switch in Settings; the X (with the mouse) is "Not now".
 * Without an answer the bar drains and it counts as "Not now".
 */
const CallRow: React.FC = () => {
  const { t } = useTranslation();
  usePointerAreas();
  const [hover, hoverProps] = useHover();
  const left = useRemaining(secs, hover);
  return (
    <div className="reminder-stage">
      <div
        className={`reminder-row${hover ? " is-hover" : ""}`}
        role="dialog"
        aria-labelledby="prompt-title"
        {...hoverProps}
      >
        <CloseX
          label={t("meetings.prompt.notNow")}
          onClick={() => answer("not_now")}
        />
        <span className="auto-icon" aria-hidden>
          <SokkiAppIcon size={28} />
        </span>
        <span className="reminder-text">
          <By />
          <span className="reminder-time" id="prompt-title">
            {t("meetings.prompt.startedTitle", { app })}
          </span>
        </span>
        <button
          type="button"
          className="reminder-gear"
          aria-label={t("meetings.settings.detection")}
          title={t("meetings.settings.detection")}
          onClick={() => answer("settings")}
        >
          <Settings width={14} height={14} aria-hidden />
        </button>
        <span className="reminder-split">
          <button
            type="button"
            className={`reminder-go${offerScreen ? "" : " solo"}`}
            onClick={() => answer("record")}
          >
            <Mic width={14} height={14} aria-hidden />
            {t("meetings.prompt.record")}
            <Key />
          </button>
          {offerScreen && (
            <button
              type="button"
              className="reminder-screen"
              aria-label={t("meetings.reminder.recordScreenLabel")}
              onClick={() => answer("record_screen")}
            >
              <Monitor width={15} height={15} aria-hidden />
              <span className="reminder-hint" aria-hidden>
                {t("meetings.reminder.recordScreen")}
              </span>
            </button>
          )}
        </span>
        <Countdown left={left} total={secs} />
      </div>
    </div>
  );
};

/**
 * Sokki records a call it can write in (meeting/chat_notice.rs; canvas
 * Chat-Zeile-3, Robin's pick 2026-12-07): "Du nimmst auf" and one button,
 * "Im Chat Bescheid geben" (Robin 2026-12-08, no app name), which posts the line into the call's chat. The
 * gear opens the choice in Settings (ask, always, never); the X or the bar
 * running out post nothing.
 */
const ChatRow: React.FC = () => {
  const { t } = useTranslation();
  usePointerAreas();
  const [hover, hoverProps] = useHover();
  const left = useRemaining(secs, hover);
  return (
    <div className="reminder-stage">
      <div
        className={`reminder-row${hover ? " is-hover" : ""}`}
        role="dialog"
        aria-labelledby="prompt-title"
        {...hoverProps}
      >
        <CloseX
          label={t("meetings.prompt.close")}
          onClick={() => answer("no")}
        />
        <span className="auto-icon" aria-hidden>
          <SokkiAppIcon size={28} />
        </span>
        <span className="reminder-text">
          <By />
          <span className="reminder-time" id="prompt-title">
            {t("meetings.prompt.chatTitle")}
          </span>
        </span>
        <button
          type="button"
          className="reminder-gear"
          aria-label={t("meetings.settings.chatNotice")}
          title={t("meetings.settings.chatNotice")}
          onClick={() => answer("settings")}
        >
          <Settings width={14} height={14} aria-hidden />
        </button>
        <button
          type="button"
          className="reminder-go solo"
          onClick={() => answer("post")}
        >
          <MessageSquare width={14} height={14} aria-hidden />
          {t("meetings.prompt.chatPost")}
        </button>
        <Countdown left={left} total={secs} />
      </div>
    </div>
  );
};

/**
 * Something Sokki did by itself failed, and one click fixes it
 * (docs/design/fix-in-place.md; canvas "Offen · Abmeldung beheben", A;
 * Robin 2026-12-14: "open a popup and pull the user's attentions to this.
 * within that message: A link / button that will set this up again").
 * "Notizen nicht gesendet" over "Gmail ist abgemeldet", one button that
 * starts the sign-in at once ("fix"), the X ("close"). No bar: it stays
 * until it's answered; afterwards Sokki sends the notes by itself.
 */
const FixRow: React.FC = () => {
  const { t } = useTranslation();
  usePointerAreas();
  const [hover, hoverProps] = useHover();
  const what = params.get("what");
  const [title, hint, button] =
    what === "slack_notes"
      ? [
          t("meetings.prompt.fixSlackTitle"),
          t("meetings.prompt.fixSlackHint"),
          t("fix.reconnectSlack"),
        ]
      : [
          t("meetings.prompt.fixGmailTitle"),
          t("meetings.prompt.fixGmailHint"),
          t("fix.reconnectGmail"),
        ];
  return (
    <div className="reminder-stage">
      <div
        className={`reminder-row${hover ? " is-hover" : ""}`}
        role="alertdialog"
        aria-labelledby="prompt-title"
        aria-describedby="prompt-hint"
        {...hoverProps}
      >
        <CloseX
          label={t("meetings.prompt.close")}
          onClick={() => answer("close")}
        />
        <span className="auto-icon" aria-hidden>
          <SokkiAppIcon size={28} />
        </span>
        <span className="reminder-text">
          <By />
          <span className="reminder-time" id="prompt-title">
            {title}
          </span>
          <span className="reminder-title" id="prompt-hint">
            {hint}
          </span>
        </span>
        <button
          type="button"
          className="reminder-go solo"
          onClick={() => answer("fix")}
        >
          <RefreshCw width={14} height={14} aria-hidden />
          {button}
        </button>
      </div>
    </div>
  );
};

window.addEventListener("contextmenu", (e) => e.preventDefault());

ReactDOM.createRoot(document.getElementById("root") as HTMLElement).render(
  <React.StrictMode>
    <Page />
  </React.StrictMode>,
);
