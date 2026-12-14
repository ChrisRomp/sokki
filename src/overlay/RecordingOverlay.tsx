import { listen } from "@tauri-apps/api/event";
import React, { useEffect, useLayoutEffect, useRef, useState } from "react";
import { Trans, useTranslation } from "react-i18next";
import "./RecordingOverlay.css";
import { commands, events } from "@/bindings";
import type {
  Notice,
  StreamPhase,
  StreamPhaseEvent,
  StreamTextEvent,
  StreamWorkKind,
} from "@/bindings";
import { NoticeBadgeIcon } from "@/components/icons/NoticeBadgeIcon";
import i18n, { syncLanguageFromSettings } from "@/i18n";
import { noticeDisplay } from "@/lib/notices";
import type { HoldState, HoldStatus } from "@/lib/hoverTimer";
import type { ModelStateEvent } from "@/lib/types/events";
import { getLanguageDirection } from "@/lib/utils/rtl";

type OverlayState =
  | "recording"
  | "streaming"
  | "transcribing"
  | "processing"
  | "notice"
  | "live_notice"
  | "word";

/** The dictionary pill (src-tauri/src/dictionary.rs): offer a typed word the
 * Mac underlines, or show it added. */
interface WordPill {
  kind:
    | "offer"
    | "added"
    | "kept"
    | "abbrev"
    | "typo"
    | "typofix"
    | "english"
    | "english_set"
    | "judged_fix"
    | "judged_add"
    | "judged_many";
  word: string;
  /** offer: Sokki's guess for the long form of a short word; abbrev: the
   * long form just set; typo: the known word one letter away; typofix and
   * english_set: what `word` is written as from now on; english: the British
   * spelling (`word` the American one) */
  long?: string | null;
  /** english: the spelling typed more often ("american" | "british"), blue */
  prefer?: string | null;
  /** judged_many: how many typo fixes and new words one check learned */
  fixes?: number;
  words?: number;
}

/** How long the dictionary pill stays (WORD_HOLD in overlay.rs); its bar runs
 * out in this time, stands still under the mouse and goes on from there. */
const WORD_HOLD_MS = 5000;

/** Adds the offered word while its pill shows (caught by Sokki's keyboard
 * hook only then). */
const ADD_WORD_KEYS = "⌃⌥W";
/** Opens the offered word in the Wörterbuch to correct it first. */
const EDIT_WORD_KEYS = "⌃⌥E";

const isNoticeState = (state: OverlayState) =>
  state === "notice" || state === "live_notice";

// Number of reactive bars in the waveform (the simple, smoothed style shared by
// every overlay form). Mic levels arrive as 16 FFT buckets; we take the first N.
const WAVE_BARS = 9;

// Only call out a model load in the Live preview once it has run this long.
// Warm loads finish in well under this (~0.2s on Apple Silicon, ~1.5s on a
// Windows CPU backend), so the common case never flashes a loading notice while
// the user is speaking; cold loads can take 40s+.
const SLOW_MODEL_LOAD_MS = 2000;

// Matches the delay in `hide_recording_overlay`, so a notice can fade out.
const OVERLAY_FADE_MS = 300;

// 13px padding on each side, the 16px badge and its 7px gap.
const NOTICE_PILL_CHROME = 49;

const RecordingOverlay: React.FC = () => {
  const { t } = useTranslation();
  const [isVisible, setIsVisible] = useState(false);
  const [state, setState] = useState<OverlayState>("recording");
  // `Stream::play()` returning does not mean hardware callbacks are flowing.
  // Stay visually in an arming state until the backend processes the first
  // actual microphone sample chunk.
  const [captureReady, setCaptureReady] = useState(false);
  // Recording starts while the model loads in the background. Say so, otherwise
  // a cold start looks like an empty Live preview that ignores speech, then a
  // hung "Transcribing..." spinner. Once recording stops, any in-flight load is
  // the wait, so the working label reflects it immediately; the Live notice
  // waits for the load to be slow so fast loads don't flash it mid-speech.
  const [modelLoading, setModelLoading] = useState(false);
  const [modelLoadSlow, setModelLoadSlow] = useState(false);
  const modelLoadTimerRef = useRef<ReturnType<typeof setTimeout>>();
  // Latched per Live session: once the loading notice has opened the panel, keep
  // it open after the load so it doesn't collapse and reopen when text arrives.
  const [loadNoticeShown, setLoadNoticeShown] = useState(false);
  const [levels, setLevels] = useState<number[]>(Array(WAVE_BARS).fill(0));
  const [streamText, setStreamText] = useState<StreamTextEvent>({
    committed: "",
    tentative: "",
  });
  const [phase, setPhase] = useState<StreamPhase>("listening");
  const [workKind, setWorkKind] = useState<StreamWorkKind>("transcribing");
  const [elapsed, setElapsed] = useState(0);
  // Bumped on each new streaming session so the Live card remounts fresh (replays
  // the pop-in, and never animates in from the previous panel's open size).
  const [session, setSession] = useState(0);
  // Overlay placement (top vs bottom of the screen). The Live panel grows downward
  // from a top overlay (oldest line under the pill) and upward from a bottom one.
  const [position, setPosition] = useState<"top" | "bottom">("bottom");
  // True once live text overflows the cap. A top overlay fades its top edge only
  // while overflowing, so the resting first line stays crisp flush under the pill.
  const [overflowing, setOverflowing] = useState(false);
  const [notice, setNotice] = useState<Notice | null>(null);
  const [wordPill, setWordPill] = useState<WordPill | null>(null);
  // "Abkürzung …" clicked on the offer: the pill shows short → long to save
  const [choosingAbbrev, setChoosingAbbrev] = useState(false);
  // the dictionary pill's time bar, as the app's clock says (overlay.rs
  // `hold_then_hide`): stands still under the mouse, goes on when it leaves
  const [wordTime, setWordTime] = useState<HoldState>({
    held: false,
    left_ms: WORD_HOLD_MS,
    total_ms: WORD_HOLD_MS,
    seq: 0,
  });
  const [noticeWidth, setNoticeWidth] = useState<number>();
  const noticeProbeRef = useRef<HTMLSpanElement>(null);
  const fadeTimerRef = useRef<ReturnType<typeof setTimeout>>();

  const smoothedLevelsRef = useRef<number[]>(Array(16).fill(0));
  // Live-text scroll-back: the text region "sticks" to the newest line while the
  // user is at the bottom; if they scroll up to read history, auto-follow pauses
  // until they scroll back down.
  const capRef = useRef<HTMLDivElement>(null);
  const pinnedRef = useRef(true);
  const direction = getLanguageDirection(i18n.language);

  useEffect(() => {
    const setupEventListeners = async () => {
      const unlistenNotice = await listen<Notice>("overlay-notice", (event) => {
        clearTimeout(fadeTimerRef.current);
        setNotice(event.payload);
      });

      const unlistenWord = await listen<WordPill>("overlay-word", (event) => {
        clearTimeout(fadeTimerRef.current);
        setWordPill(event.payload);
        setChoosingAbbrev(false);
        setWordTime((w) => ({
          held: false,
          left_ms: WORD_HOLD_MS,
          total_ms: WORD_HOLD_MS,
          seq: w.seq + 1,
        }));
      });

      const unlistenHold = await listen<HoldStatus>("overlay-hold", (event) =>
        setWordTime((w) => ({ ...event.payload, seq: w.seq + 1 })),
      );

      const unlistenShow = await listen("show-overlay", async (event) => {
        const overlayState = event.payload as OverlayState;
        clearTimeout(fadeTimerRef.current);
        if (!isNoticeState(overlayState)) setNotice(null);
        // Reset synchronously before settings I/O. A fast microphone can emit
        // recording-ready while the awaits below are in flight; resetting after
        // them would overwrite that event and leave the overlay stuck arming.
        if (overlayState === "recording" || overlayState === "streaming") {
          setCaptureReady(false);
          smoothedLevelsRef.current = Array(16).fill(0);
          setLevels(Array(WAVE_BARS).fill(0));
          setStreamText({ committed: "", tentative: "" });
        }

        await syncLanguageFromSettings();
        // The Live panel flows downward from a top overlay and upward from a
        // bottom one; read the placement so the layout can flip to match.
        try {
          const settings = await commands.getAppSettings();
          if (settings.status === "ok") {
            setPosition(
              settings.data.overlay_position === "top" ? "top" : "bottom",
            );
          }
        } catch {
          // Keep the previous/default placement if settings can't be read.
        }
        setState(overlayState);
        if (overlayState === "streaming") {
          setPhase("listening");
          setWorkKind("transcribing");
          setElapsed(0);
          setLoadNoticeShown(false);
          setSession((s) => s + 1); // remount the card fresh for this session
        }
        setIsVisible(true);
      });

      const unlistenHide = await listen("hide-overlay", () => {
        setIsVisible(false);
        setCaptureReady(false);
        // A notice keeps rendering while it fades. Dropping the transcript here
        // stops a later notice from showing an old session's text.
        clearTimeout(fadeTimerRef.current);
        fadeTimerRef.current = setTimeout(() => {
          setNotice(null);
          setStreamText({ committed: "", tentative: "" });
        }, OVERLAY_FADE_MS);
      });

      const unlistenReady = await listen("recording-ready", () => {
        setElapsed(0);
        setCaptureReady(true);
      });

      const unlistenLevel = await listen<number[]>("mic-level", (event) => {
        const newLevels = event.payload as number[];
        // Exponential smoothing across the 16 buckets, then take the first N
        // bars for the shared waveform.
        const smoothed = smoothedLevelsRef.current.map((prev, i) => {
          const target = newLevels[i] || 0;
          return prev * 0.7 + target * 0.3;
        });
        smoothedLevelsRef.current = smoothed;
        setLevels(smoothed.slice(0, WAVE_BARS));
      });

      const unlistenStream = await events.streamTextEvent.listen((event) => {
        setStreamText(event.payload);
      });

      const unlistenPhase = await events.streamPhaseEvent.listen((event) => {
        const payload: StreamPhaseEvent = event.payload;
        setPhase(payload.phase);
        if (payload.kind) setWorkKind(payload.kind);
      });

      // The backend ends every `loading_started` with exactly one of completed
      // or failed, so only those end a load. Other events (e.g. `unloaded` from
      // the idle watcher) aren't ordered against an in-flight load and must not
      // clear it.
      const unlistenModel = await listen<ModelStateEvent>(
        "model-state-changed",
        (event) => {
          const type = event.payload.event_type;
          if (type === "loading_started") {
            clearTimeout(modelLoadTimerRef.current);
            setModelLoading(true);
            setModelLoadSlow(false);
            modelLoadTimerRef.current = setTimeout(
              () => setModelLoadSlow(true),
              SLOW_MODEL_LOAD_MS,
            );
          } else if (
            type === "loading_completed" ||
            type === "loading_failed"
          ) {
            clearTimeout(modelLoadTimerRef.current);
            setModelLoading(false);
            setModelLoadSlow(false);
          }
        },
      );

      return () => {
        unlistenNotice();
        unlistenWord();
        unlistenHold();
        unlistenShow();
        unlistenHide();
        unlistenReady();
        unlistenLevel();
        unlistenStream();
        unlistenPhase();
        unlistenModel();
        clearTimeout(modelLoadTimerRef.current);
        clearTimeout(fadeTimerRef.current);
      };
    };

    setupEventListeners();
  }, []);

  // Elapsed capture timer starts only once microphone samples are flowing.
  useEffect(() => {
    if (state !== "streaming" || !isVisible || !captureReady) return;
    const id = setInterval(() => setElapsed((e) => e + 1), 1000);
    return () => clearInterval(id);
  }, [state, isVisible, captureReady]);

  // Stick to the bottom as text streams in — but only while pinned, so a user who
  // has scrolled up to read history isn't yanked back down by the next chunk.
  useLayoutEffect(() => {
    const el = capRef.current;
    if (!el) return;
    // Fade the top edge only once text actually overflows the cap.
    setOverflowing(el.scrollHeight > el.clientHeight + 1);
    if (pinnedRef.current) el.scrollTop = el.scrollHeight;
  }, [streamText]);

  // `session` re-runs this when a new Live session starts mid-load (e.g. a
  // retry during a cold load), since the reset doesn't change the other deps.
  useEffect(() => {
    if (modelLoadSlow && state === "streaming") setLoadNoticeShown(true);
  }, [modelLoadSlow, state, session]);

  // Each fresh streaming session starts pinned to the bottom, fade cleared.
  useEffect(() => {
    pinnedRef.current = true;
    setOverflowing(false);
  }, [session]);

  const shownNotice = notice && isNoticeState(state) ? notice : null;
  // The card that holds (dictionary pill, notice) tells the app the mouse is
  // on it while Sokki is in front; otherwise the app's own tracker does.
  const holdHover = {
    onMouseEnter: () => void commands.wordPillHover(true),
    onMouseLeave: () => void commands.wordPillHover(false),
  };
  const noticeTitle = shownNotice
    ? t(noticeDisplay(shownNotice.code).title)
    : "";

  // CSS can't animate to an intrinsic width, so a notice pill gets a measured one.
  useLayoutEffect(() => {
    const probe = noticeProbeRef.current;
    if (!probe) return;
    setNoticeWidth(
      Math.ceil(probe.getBoundingClientRect().width) + NOTICE_PILL_CHROME,
    );
  }, [noticeTitle, isVisible]);

  // The page gets no mouse moves while another app is in front, so the
  // app shows the pointing hand (src-tauri/src/pointer.rs). Tell it where
  // the clickable parts are, and the card that holds while the mouse is on
  // it (the dictionary pill or a notice, `data-hold`). Polled, since the pill animates.
  useEffect(() => {
    let last = "";
    const send = () => {
      const rect = (el: Element) => {
        const r = el.getBoundingClientRect();
        return { x: r.x, y: r.y, w: r.width, h: r.height };
      };
      const click = isVisible
        ? Array.from(
            document.querySelectorAll("button:not(:disabled), [data-pointer]"),
          ).map(rect)
        : [];
      const card = isVisible ? document.querySelector("[data-hold]") : null;
      const hold = card ? rect(card) : null;
      const next = JSON.stringify({ click, hold });
      if (next === last) return;
      last = next;
      void commands.overlayPointerRegions(click, hold);
    };
    send();
    if (!isVisible) return;
    const timer = window.setInterval(send, 100);
    return () => window.clearInterval(timer);
  }, [isVisible]);

  if (!isVisible && !shownNotice) return null;

  // Re-pin when the user is within ~a line of the bottom; unpin otherwise.
  const handleStreamScroll = () => {
    const el = capRef.current;
    if (!el) return;
    pinnedRef.current = el.scrollHeight - el.scrollTop - el.clientHeight <= 16;
  };

  const fmtTime = (s: number) =>
    `${Math.floor(s / 60)}:${String(s % 60).padStart(2, "0")}`;

  const transcribingLabel = modelLoading
    ? t("overlay.loadingModel")
    : t("overlay.transcribing");

  // ---- Shared building blocks (one visual language for every overlay form) ----
  const waveform = (
    <div className={`swave ${captureReady ? "ready" : "arming"}`}>
      {levels.map((v, i) => (
        <i
          key={i}
          style={{
            height: `${Math.max(3, Math.min(18, 3 + Math.pow(v, 0.7) * 15))}px`,
          }}
        />
      ))}
    </div>
  );

  // While recording the X discards; once the recording has stopped it only
  // skips the processing, and the text goes in as transcribed (Robin,
  // 2.12.2026). The backend decides (`skip_processing`); the label says it.
  const cancelBtn = (working: boolean) => (
    <button
      className="sx"
      aria-label={working ? t("overlay.skipProcessing") : t("overlay.discard")}
      title={working ? t("overlay.skipProcessing") : t("overlay.discard")}
      onClick={() => commands.cancelOperation()}
    >
      <svg viewBox="0 0 16 16" aria-hidden="true">
        <path
          d="M4 4 L12 12 M12 4 L4 12"
          stroke="currentColor"
          strokeWidth="1.6"
          strokeLinecap="round"
        />
      </svg>
    </button>
  );

  // dot (left) | waveform (center) | timer + cancel (right) — same structure for
  // pill & panel, so the Live morph is a pure width change.
  const listeningRow = (showTimer: boolean, showCancel: boolean) => (
    <div className="sbase">
      <div className="sbase-l">
        <span className={`sdot ${captureReady ? "ready" : "arming"}`} />
      </div>
      {waveform}
      <div className="sbase-r">
        {showTimer && <span className="stimer">{fmtTime(elapsed)}</span>}
        {showCancel && cancelBtn(false)}
      </div>
    </div>
  );

  // spinner (left) | label (center) | cancel (right) — same 3-zone grid as the
  // listening row, so the label is centered.
  const workingRow = (label: string, showCancel: boolean) => (
    <div className="sbase">
      <div className="sbase-l">
        <span className="sspinner" />
      </div>
      <span className="swork-label">{label}</span>
      <div className="sbase-r">{showCancel && cancelBtn(true)}</div>
    </div>
  );

  const noticeRow = (
    <div className="sbase snotice">
      <NoticeBadgeIcon className="nglyph" />
      <span className="nlabel">{noticeTitle}</span>
    </div>
  );
  const noticeProbe = shownNotice && (
    <span ref={noticeProbeRef} className="nlabel nprobe" aria-hidden="true">
      {noticeTitle}
    </span>
  );
  const noticeClass = shownNotice ? `cnotice level-${shownNotice.level}` : "";
  // A notice with a fix (a missing permission) opens its settings pane on
  // the click that dismisses it (docs/design/fix-in-place.md).
  const dismissNotice = shownNotice
    ? () => {
        if (shownNotice.fix) void commands.runFix(shownNotice.fix);
        void commands.dismissOverlayNotice();
      }
    : undefined;

  // ---- Live overlay: a pill that sculpts open into a panel ----
  const liveNotice = state === "live_notice" ? shownNotice : null;
  if (state === "streaming" || liveNotice) {
    const cleaned = streamText.cleaned ?? "";
    const hasText =
      cleaned.length > 0 ||
      streamText.committed.length > 0 ||
      streamText.tentative.length > 0;
    const working = !liveNotice && phase === "working";
    // A notice keeps the transcript; with none, the panel explains the notice.
    const noticeText =
      liveNotice && !hasText
        ? (noticeDisplay(liveNotice.code).explanation?.(t) ?? liveNotice.detail)
        : null;
    // While listening, a slow model load opens the panel with a notice where the
    // text would be, so speech that isn't transcribing yet doesn't look ignored.
    const loadingNotice = !liveNotice && modelLoadSlow && !working && !hasText;
    // Keep the panel open whenever there's text — even while finalizing — so the
    // transcript stays put under a working spinner instead of collapsing and
    // squishing the text mid-stream. Only fall back to the small working pill
    // when there was no text to preserve.
    const open = liveNotice
      ? hasText || !!noticeText
      : hasText || loadingNotice || (loadNoticeShown && !working);
    const collapsed = working && !hasText;

    return (
      <div dir={direction} className={`ov-stage ${position}`}>
        {noticeProbe}
        <div
          key={session}
          className={`scard ${open ? "open" : ""} ${collapsed ? "working" : ""} ${
            isVisible ? "" : "leaving"
          } ${noticeClass}`}
          style={liveNotice && !open ? { width: noticeWidth } : undefined}
          data-pointer={liveNotice ? "" : undefined}
          data-hold={liveNotice ? "" : undefined}
          {...(liveNotice ? holdHover : {})}
          onClick={dismissNotice}
        >
          <div className="stext">
            <div className="stext-clip">
              <div
                className={`stext-cap ${overflowing ? "overflowing" : ""} ${streamText.cleanup ? "cleanup" : ""}`}
                ref={capRef}
                onScroll={handleStreamScroll}
              >
                <p>
                  {loadingNotice && (
                    <span className="sloading">
                      {t("overlay.loadingModel")}
                    </span>
                  )}
                  {noticeText && <span className="ndetail">{noticeText}</span>}
                  {/* One text: what the dictation cleanup has finished, as
                      paragraphs and lists, with the newest words appended
                      raw right after it until their piece is cleaned. */}
                  {cleaned && <span className="cleaned">{cleaned + " "}</span>}
                  <span className="committed">
                    {streamText.committed ? streamText.committed + " " : ""}
                  </span>
                  <span className="tentative">{streamText.tentative}</span>
                  {/* Drop the blinking caret once finalizing — it's no longer
                      capturing, and a static spinner conveys the work. */}
                  {!working && !loadingNotice && !liveNotice && (
                    <span className="scaret" />
                  )}
                </p>
              </div>
            </div>
          </div>
          {liveNotice
            ? noticeRow
            : working
              ? workingRow(
                  workKind === "polishing"
                    ? t("overlay.processing")
                    : transcribingLabel,
                  true,
                )
              : listeningRow(open, true)}
        </div>
      </div>
    );
  }

  // ---- Dictionary pill: a typed word the Mac underlines, offered for the
  // Wörterbuch, or shown as added with an Undo. One click does it.
  if (state === "word" && wordPill) {
    const w = wordPill.word;
    const long = wordPill.long ?? "";
    const kind = wordPill.kind;
    const choosing = kind === "offer" && choosingAbbrev && !!long;
    const done = !["offer", "typo", "english"].includes(kind) && !choosing;
    const comps = {
      b: <b className="wword" />,
      s: <span className="wshort" />,
      x: <span className="wold" />,
    };
    const labelKey = choosing
      ? "overlay.wordAbbrevPair"
      : (
          {
            offer: "overlay.wordOffer",
            kept: "overlay.wordKept",
            abbrev: "overlay.wordAbbrevSet",
            added: "overlay.wordAdded",
            typo: "overlay.wordTypo",
            typofix: "overlay.wordTypoFixed",
            english: "overlay.wordEnglish",
            english_set:
              wordPill.prefer === "british"
                ? "overlay.wordEnglishSetBritish"
                : "overlay.wordEnglishSetAmerican",
            judged_fix: "overlay.wordJudgedFix",
            judged_add: "overlay.wordJudgedAdd",
            judged_many: "overlay.wordJudgedMany",
          } as const
        )[kind];
    // a small tag says which case it is (Robin, 30.11.2026)
    const tag =
      kind === "offer" && !choosing
        ? { text: t("overlay.wordTagNew"), cls: "wtag new" }
        : kind === "typo"
          ? { text: t("overlay.wordTagTypo"), cls: "wtag typo" }
          : kind === "english"
            ? { text: t("overlay.wordTagEnglish"), cls: "wtag" }
            : // what the language model decided (word_judge.rs)
              kind === "judged_fix"
              ? { text: t("sokki.vocabulary.judgedTypo"), cls: "wtag typo" }
              : kind === "judged_add"
                ? { text: t("sokki.vocabulary.judgedNew"), cls: "wtag new" }
                : null;
    const x = (onClick: () => void) => (
      <button
        className="sx"
        aria-label={t("overlay.wordDecline")}
        onClick={onClick}
      >
        <svg viewBox="0 0 16 16" aria-hidden="true">
          <path
            d="M4 4 L12 12 M12 4 L4 12"
            stroke="currentColor"
            strokeWidth="1.6"
            strokeLinecap="round"
          />
        </svg>
      </button>
    );
    /** A button with its key chip and an optional small note ("known word"). */
    const btn = (
      text: string,
      onClick: () => void,
      opts: { go?: boolean; keys?: string; note?: string; aria?: string } = {},
    ) => (
      <button
        className={`wbtn${opts.go ? " go" : ""}`}
        onClick={onClick}
        aria-keyshortcuts={opts.aria}
      >
        {text}
        {opts.note && <span className="wnote">{opts.note}</span>}
        {opts.keys && (
          <kbd className="wkb" aria-hidden="true">
            {opts.keys}
          </kbd>
        )}
      </button>
    );
    const W = { keys: ADD_WORD_KEYS, aria: "Control+Alt+W" };
    const E = { keys: EDIT_WORD_KEYS, aria: "Control+Alt+E" };
    let buttons: React.ReactNode;
    if (choosing) {
      buttons = (
        <>
          {btn(
            t("overlay.wordSave"),
            () => commands.dictionaryMakeAbbreviation(w, long),
            {
              go: true,
            },
          )}
          {x(() => setChoosingAbbrev(false))}
        </>
      );
    } else if (kind === "offer") {
      buttons = (
        <>
          {btn(t("overlay.wordAdd"), () => commands.dictionaryAddWord(w), {
            go: true,
            ...W,
          })}
          {btn(t("overlay.wordEdit"), () => commands.dictionaryEditWord(w), E)}
          {long && btn(t("overlay.wordAbbrev"), () => setChoosingAbbrev(true))}
          {x(() => commands.dictionaryDeclineWord(w))}
        </>
      );
    } else if (kind === "typo") {
      // the known word first and blue: Sokki fixes the typo from now on; the
      // typed one: it is right, into the Wörterbuch
      buttons = (
        <>
          {btn(long, () => commands.dictionaryFixTypo(w, long), {
            go: true,
            note: t("overlay.wordKnown"),
            ...W,
          })}
          {btn(w, () => commands.dictionaryAddWord(w), {
            note: t("overlay.wordAsTyped"),
            ...E,
          })}
          {x(() => commands.dictionaryDeclineWord(w))}
        </>
      );
    } else if (kind === "english") {
      // American first (Robin: "many more americans"); blue the one typed more
      const british = wordPill.prefer === "british";
      const set = (c: "american" | "british" | "both") =>
        commands.dictionarySetEnglish(c, w, long);
      buttons = (
        <>
          {btn(t("overlay.wordAmerican"), () => set("american"), {
            go: !british,
            note: w,
            ...(british ? E : W),
          })}
          {btn(t("overlay.wordBritish"), () => set("british"), {
            go: british,
            note: long,
            ...(british ? W : E),
          })}
          {x(() => set("both"))}
        </>
      );
    } else if (kind === "judged_fix") {
      // learned by the word judge in the pause (Robin, 01.12.2026: "Dann kann
      // der User das noch live revoken")
      buttons = btn(t("overlay.wordUndo"), () =>
        commands.wordJudgeUndoOnPill(w),
      );
    } else if (kind === "judged_add") {
      buttons = (
        <>
          {btn(t("overlay.wordEdit"), () => commands.wordJudgeEdit(w))}
          {btn(t("overlay.wordUndo"), () => commands.wordJudgeUndoOnPill(w))}
        </>
      );
    } else if (kind === "judged_many") {
      buttons = btn(t("overlay.wordShow"), () => commands.wordJudgeShow());
    } else {
      const undo =
        kind === "abbrev"
          ? () => commands.dictionaryRemoveAbbreviation(w)
          : kind === "typofix"
            ? () => commands.dictionaryRemoveTypoFix(w)
            : kind === "english_set"
              ? () => commands.dictionarySetEnglish(null, w, long)
              : () => commands.dictionaryRemoveWord(w);
      buttons = btn(t("overlay.wordUndo"), undo);
    }
    return (
      <div
        dir={direction}
        className={`ov-stage ${position} ov-fade ${isVisible ? "show" : ""}`}
      >
        <div
          className="scard compact cword"
          data-testid="word-pill"
          data-hold=""
          {...holdHover}
        >
          <div className="sbase swordrow">
            {done && (
              <svg className="wcheck" viewBox="0 0 16 16" aria-hidden="true">
                <path
                  d="M3.5 8.5 L6.5 11.5 L12.5 4.5"
                  stroke="currentColor"
                  strokeWidth="1.8"
                  fill="none"
                  strokeLinecap="round"
                  strokeLinejoin="round"
                />
              </svg>
            )}
            <span className="wlabel">
              {tag && <span className={tag.cls}>{tag.text}</span>}
              <Trans
                i18nKey={labelKey}
                values={{
                  word: w,
                  long,
                  count: (wordPill.fixes ?? 0) + (wordPill.words ?? 0),
                }}
                components={comps}
              />
            </span>
            {buttons}
          </div>
          {/* how long the pill stays: runs out in WORD_HOLD, stands still
              under the mouse, goes on from there when it leaves (Robin,
              30.11.2026: "Hovering on disappearing boxes should always
              freeze the timer") */}
          <div className="wtime" aria-hidden="true">
            <div
              key={wordTime.seq}
              data-testid="word-pill-time"
              data-held={wordTime.held ? "" : undefined}
              className={`wtime-left${wordTime.held ? " held" : ""}`}
              style={
                {
                  "--wtime-from": wordTime.left_ms / wordTime.total_ms,
                  animationDuration: `${wordTime.left_ms}ms`,
                } as React.CSSProperties
              }
            />
          </div>
        </div>
      </div>
    );
  }

  // ---- Minimal overlay: exactly one row at a time — waveform (recording), or a
  // spinner + label (transcribing / processing). Never both. The pill animates its
  // width between them; the cancel button is in both rows so it stays put.
  const working = state === "transcribing" || state === "processing";
  const workLabel =
    state === "processing" ? t("overlay.processing") : transcribingLabel;

  return (
    <div
      dir={direction}
      className={`ov-stage ${position} ov-fade ${isVisible ? "show" : ""}`}
    >
      {noticeProbe}
      <div
        className={`scard compact ${working && isVisible ? "cworking" : ""} ${noticeClass}`}
        style={shownNotice ? { width: noticeWidth } : undefined}
        data-pointer={shownNotice ? "" : undefined}
        data-hold={shownNotice ? "" : undefined}
        {...(shownNotice ? holdHover : {})}
        onClick={dismissNotice}
      >
        {shownNotice
          ? noticeRow
          : working
            ? workingRow(workLabel, true)
            : listeningRow(false, true)}
      </div>
    </div>
  );
};

export default RecordingOverlay;
