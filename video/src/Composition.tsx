// Sokki demo video, 40 s (docs/demo-video.md). Everything shown is made up:
// the meeting frames come from tests/demo-video.spec.ts (fake app, invented
// people), the dictation and typing are drawn here.
import React from "react";
import {
  AbsoluteFill,
  Composition,
  Easing,
  Img,
  OffthreadVideo,
  Sequence,
  interpolate,
  staticFile,
  useCurrentFrame,
} from "remotion";

const FPS = 30;

/** Mac or Windows: the window buttons, the words "Mac"/"macOS" and the
 * terminal prompt. Everything else is the same video (docs/demo-video.md). */
type Os = "mac" | "windows";
const OsCtx = React.createContext<Os>("mac");
const useOs = () => React.useContext(OsCtx);
const C = {
  ground: "#0e0f11",
  surface: "#16171a",
  raised: "#1d1f23",
  line: "rgba(255,255,255,0.08)",
  ink: "#ecedef",
  ink2: "#b3b7bf",
  ink3: "#7e838c",
  accent: "#8ab4ff",
};
const SANS = '-apple-system, "SF Pro Text", "Helvetica Neue", sans-serif';
const DISPLAY = '-apple-system, "SF Pro Display", "Helvetica Neue", sans-serif';
const MONO = '"SF Mono", Menlo, monospace';
const EASE = Easing.bezier(0.22, 1, 0.36, 1);

const SCENES = {
  title: 75,
  dictation: 255,
  meeting: 300,
  typing: 270,
  data: 210,
  end: 90,
};
const TOTAL = Object.values(SCENES).reduce((a, b) => a + b, 0);

const rise = (f: number, start: number, dur = 18) => ({
  opacity: interpolate(f, [start, start + dur], [0, 1], {
    extrapolateLeft: "clamp",
    extrapolateRight: "clamp",
  }),
  transform: `translateY(${interpolate(f, [start, start + dur], [24, 0], {
    extrapolateLeft: "clamp",
    extrapolateRight: "clamp",
    easing: EASE,
  })}px)`,
});

/** Fades a whole scene in and out, so cuts are soft. */
const Fade: React.FC<{ len: number; children: React.ReactNode }> = ({
  len,
  children,
}) => {
  const f = useCurrentFrame();
  const opacity = interpolate(f, [0, 10, len - 10, len], [0, 1, 1, 0], {
    extrapolateLeft: "clamp",
    extrapolateRight: "clamp",
  });
  return (
    <AbsoluteFill style={{ backgroundColor: C.ground, opacity }}>
      {children}
    </AbsoluteFill>
  );
};

const Glow: React.FC = () => (
  <AbsoluteFill
    style={{
      background:
        "radial-gradient(ellipse 60% 55% at 78% 12%, rgba(30,58,110,0.55), rgba(14,15,17,0) 70%)",
    }}
  />
);

const Mark: React.FC<{ size: number }> = ({ size }) => (
  <svg width={size} height={size} viewBox="0 0 64 64">
    {[
      [5, 11, 22],
      [13, 17, 22],
      [21, 23, 22],
      [29.5, 29, 26],
      [38, 23, 22],
      [46, 17, 22],
      [54, 11, 22],
    ].map(([x, y, h], i) => (
      <rect
        key={i}
        x={x}
        y={y}
        width={5}
        height={h}
        rx={2.5}
        fill={i === 3 ? C.accent : C.ink}
      />
    ))}
  </svg>
);

/** Section label, top left, as on sokki.org. */
const Label: React.FC<{
  eyebrow: string;
  title: string;
  sub?: string;
  wide?: boolean;
}> = ({ eyebrow, title, sub, wide }) => {
  const f = useCurrentFrame();
  const place = wide
    ? { left: 240, top: 56, width: 1440 }
    : { left: 120, top: 220, width: 610 };
  return (
    <div style={{ position: "absolute", ...place, ...rise(f, 4) }}>
      <div style={{ fontFamily: SANS, fontSize: 26, color: C.accent }}>
        {eyebrow}
      </div>
      <div
        style={{
          fontFamily: DISPLAY,
          fontWeight: 700,
          fontSize: 76,
          letterSpacing: -2,
          color: C.ink,
          marginTop: 6,
        }}
      >
        {title}
      </div>
      {sub ? (
        <div
          style={{
            whiteSpace: "pre-line",
            fontFamily: SANS,
            fontSize: 30,
            lineHeight: 1.35,
            color: C.ink2,
            marginTop: 14,
          }}
        >
          {sub}
        </div>
      ) : null}
    </div>
  );
};

/** A plain window, nothing branded: on a Mac traffic lights and a title,
 * on Windows a title and minimise, maximise and close on the right. */
const Window: React.FC<{
  x: number;
  y: number;
  w: number;
  h: number;
  title: string;
  children: React.ReactNode;
  appear?: number;
}> = ({ x, y, w, h, title, children, appear = 8 }) => {
  const f = useCurrentFrame();
  const win = useOs() === "windows";
  return (
    <div
      style={{
        position: "absolute",
        left: x,
        top: y,
        width: w,
        height: h,
        borderRadius: 18,
        background: C.surface,
        border: `1px solid ${C.line}`,
        boxShadow: "0 30px 80px rgba(0,0,0,0.55)",
        overflow: "hidden",
        ...rise(f, appear, 22),
      }}
    >
      <div
        style={{
          height: 52,
          display: "flex",
          alignItems: "center",
          gap: 10,
          padding: "0 20px",
          borderBottom: `1px solid ${C.line}`,
        }}
      >
        {win
          ? null
          : ["#ff5f57", "#febc2e", "#28c840"].map((c) => (
              <span
                key={c}
                style={{ width: 14, height: 14, borderRadius: 7, background: c }}
              />
            ))}
        <span
          style={{
            fontFamily: SANS,
            fontSize: 18,
            color: C.ink3,
            marginLeft: win ? 4 : 16,
          }}
        >
          {title}
        </span>
        {win ? <WinButtons /> : null}
      </div>
      <div style={{ padding: "36px 44px" }}>{children}</div>
    </div>
  );
};

/** Windows 11's caption buttons: thin minimise, maximise and close glyphs. */
const WinButtons: React.FC = () => (
  <svg
    width="150"
    height="20"
    viewBox="0 0 150 20"
    style={{ marginLeft: "auto", marginRight: -4 }}
    fill="none"
    stroke={C.ink2}
    strokeWidth="1.4"
  >
    <path d="M10 10h14" />
    <rect x="64" y="3" width="14" height="14" rx="2" />
    <path d="M120 3l14 14M134 3l-14 14" />
  </svg>
);

const Title: React.FC = () => {
  const f = useCurrentFrame();
  return (
    <Fade len={SCENES.title}>
      <Glow />
      <AbsoluteFill
        style={{ alignItems: "center", justifyContent: "center", gap: 48 }}
      >
        <div style={rise(f, 2, 20)}>
          <Mark size={150} />
        </div>
        <div
          style={{
            fontFamily: DISPLAY,
            fontWeight: 700,
            fontSize: 104,
            letterSpacing: -3,
            color: C.ink,
            textAlign: "center",
            lineHeight: 1.02,
            ...rise(f, 14, 22),
          }}
        >
          {useOs() === "windows" ? (
            "Everything you say or type."
          ) : (
            <>
              Everything you say and type,
              <br />
              on your Mac.
            </>
          )}
        </div>
      </AbsoluteFill>
    </Fade>
  );
};

/** The dictation pill as the app draws it (src/overlay/RecordingOverlay.tsx,
 * `listeningRow`): a pulsing accent dot, nine accent bars and the cancel ✕.
 * No timer: the app shows one only in Live mode. */
const Pill: React.FC<{ start: number; stop: number }> = ({ start, stop }) => {
  const f = useCurrentFrame();
  const on = f >= start && f < stop;
  const opacity = interpolate(
    f,
    [start, start + 8, stop - 1, stop + 8],
    [0, 1, 1, 0],
    { extrapolateLeft: "clamp", extrapolateRight: "clamp" },
  );
  const pulse = (f % 57) / 57;
  return (
    <div
      style={{
        position: "absolute",
        left: "50%",
        bottom: 70,
        transform: "translateX(-50%)",
        display: "flex",
        alignItems: "center",
        gap: 40,
        height: 72,
        padding: "0 14px 0 30px",
        borderRadius: 999,
        background: C.raised,
        border: `1px solid rgba(255,255,255,0.1)`,
        boxShadow: "0 18px 50px rgba(0,0,0,0.5)",
        opacity,
      }}
    >
      <span
        style={{
          width: 13,
          height: 13,
          borderRadius: 7,
          background: C.accent,
          boxShadow: `0 0 0 ${pulse * 9}px rgba(138,180,255,${0.35 * (1 - pulse)})`,
        }}
      />
      <div
        style={{ display: "flex", alignItems: "center", gap: 5, height: 32 }}
      >
        {Array.from({ length: 9 }).map((_, i) => {
          const h = on
            ? 6 +
              Math.abs(Math.sin(f * 0.35 + i * 1.7) * Math.cos(f * 0.11 + i)) *
                26
            : 6;
          return (
            <span
              key={i}
              style={{
                width: 7,
                height: h,
                borderRadius: 4,
                background: C.accent,
              }}
            />
          );
        })}
      </div>
      <span
        style={{
          width: 44,
          height: 44,
          borderRadius: 22,
          background: "rgba(255,255,255,0.08)",
          display: "flex",
          alignItems: "center",
          justifyContent: "center",
        }}
      >
        <svg width="20" height="20" viewBox="0 0 16 16" aria-hidden="true">
          <path
            d="M4 4 L12 12 M12 4 L4 12"
            stroke={C.ink2}
            strokeWidth="1.6"
            strokeLinecap="round"
          />
        </svg>
      </span>
    </div>
  );
};

const SPOKEN = [
  "Note for Anna, um, the launch moves to Monday.",
  "Two things: Ben sends the final copy by Friday,",
  "and I'll do the ad variants. No wait, two ad variants.",
];

const Dictation: React.FC = () => {
  const f = useCurrentFrame();
  const START = 30;
  const STOP = 190;
  const PASTE = 200;
  // Each spoken line shows while it is said.
  const lineAt = Math.min(SPOKEN.length - 1, Math.floor((f - START) / 54));
  const said = f >= START && f < STOP ? SPOKEN[lineAt] : "";
  const pasted = (i: number) => rise(f, PASTE + i * 6, 16);
  return (
    <Fade len={SCENES.dictation}>
      <Label
        eyebrow="Dictation"
        title="Speak. It’s formatted."
        sub="Hold a key, talk, let go. In any app."
      />
      <Window x={770} y={200} w={1030} h={640} title="New Message">
        <div style={{ fontFamily: SANS, fontSize: 22, color: C.ink3 }}>
          To: Anna
        </div>
        <div style={{ height: 1, background: C.line, margin: "18px 0 28px" }} />
        <div
          style={{
            fontFamily: SANS,
            fontSize: 30,
            lineHeight: 1.5,
            color: C.ink,
          }}
        >
          <div style={pasted(0)}>
            Note for Anna: the launch moves to Monday.
          </div>
          <ul style={{ margin: "18px 0 0", paddingLeft: 34 }}>
            <li style={pasted(1)}>Ben sends the final copy by Friday.</li>
            <li style={pasted(2)}>I&rsquo;ll do two ad variants.</li>
          </ul>
          {f < PASTE ? (
            <span
              style={{
                position: "absolute",
                top: 158,
                left: 44,
                width: 3,
                height: 38,
                background: C.accent,
                opacity: Math.floor(f / 15) % 2 ? 0 : 1,
              }}
            />
          ) : null}
        </div>
      </Window>
      <div
        style={{
          position: "absolute",
          left: 120,
          top: 560,
          width: 540,
          fontFamily: SANS,
          fontSize: 28,
          lineHeight: 1.4,
          color: C.ink3,
          fontStyle: "italic",
          opacity: said ? 1 : 0,
        }}
      >
        {said ? `“${said}”` : ""}
      </div>
      <div
        style={{
          position: "absolute",
          left: 120,
          top: 560,
          width: 540,
          fontFamily: SANS,
          fontSize: 28,
          lineHeight: 1.4,
          color: C.ink2,
          ...rise(f, PASTE + 20, 18),
        }}
      >
        Ums and second thoughts out. Paragraphs and lists in. 25 languages.
      </div>
      <Pill start={START} stop={STOP} />
    </Fade>
  );
};

const Typing: React.FC = () => {
  const f = useCurrentFrame();
  const before = "I'll definately";
  const after = " send it today.";
  const PER = 3;
  const T0 = 30;
  const typed = Math.max(0, Math.floor((f - T0) / PER));
  const FIX = T0 + (before.length + 1) * PER;
  const fixed = f >= FIX;
  const word = fixed ? "I'll definitely" : before.slice(0, typed);
  const rest = fixed ? after.slice(0, Math.max(0, typed - before.length)) : "";
  const flash = interpolate(f, [FIX, FIX + 6, FIX + 30], [0, 1, 0], {
    extrapolateLeft: "clamp",
    extrapolateRight: "clamp",
  });
  return (
    <Fade len={SCENES.typing}>
      <Label
        eyebrow="Autocorrect and vocabulary"
        title="Learns your words."
        sub={`Fixes typos where ${useOs() === "windows" ? "Windows" : "macOS"} doesn’t. Learns the names you type and say.`}
      />
      <div
        style={{
          opacity: interpolate(f, [170, 186], [1, 0], {
            extrapolateLeft: "clamp",
            extrapolateRight: "clamp",
          }),
        }}
      >
        <Window x={770} y={330} w={1030} h={400} title="Team chat">
          <div style={{ fontFamily: SANS, fontSize: 22, color: C.ink3 }}>
            Message
          </div>
          <div
            style={{
              marginTop: 18,
              border: `1px solid rgba(255,255,255,0.14)`,
              borderRadius: 12,
              padding: "26px 28px",
              fontFamily: SANS,
              fontSize: 38,
              color: C.ink,
              background: C.ground,
            }}
          >
            <span>{word.slice(0, 5)}</span>
            <span
              style={{
                borderRadius: 6,
                background: `rgba(138,180,255,${0.28 * flash})`,
                boxShadow: fixed
                  ? `inset 0 -3px 0 rgba(138,180,255,${flash})`
                  : "none",
              }}
            >
              {word.slice(5)}
            </span>
            <span>{rest}</span>
            <span
              style={{
                display: "inline-block",
                width: 3,
                height: 40,
                marginLeft: 2,
                verticalAlign: "-6px",
                background: C.accent,
              }}
            />
          </div>
        </Window>
        {/* Since 0.2.81 no pill asks about a typed word: autocorrect fixes it
            quietly, and what Sokki learns shows on the Vocabulary page. */}
        <div
          style={{
            position: "absolute",
            left: 770,
            top: 760,
            width: 1030,
            textAlign: "center",
            fontFamily: SANS,
            fontSize: 26,
            color: C.ink3,
            ...rise(f, 130, 14),
          }}
        >
          Backspace undoes a fix.
        </div>
      </div>
      <Shot
        src="shots/4-vocabulary.png"
        x={720}
        y={170}
        w={1120}
        appear={176}
        origin="57% 74%"
        zoom={[1.75, 1.85]}
      />
    </Fade>
  );
};

/** An app screenshot in a window frame, slowly pushing in. */
const Shot: React.FC<{
  src: string;
  x: number;
  y: number;
  w: number;
  appear: number;
  origin: string;
  zoom: [number, number];
}> = ({ src, x, y, w, appear, origin, zoom }) => {
  const f = useCurrentFrame();
  const z = interpolate(f, [appear, appear + 90], zoom, {
    extrapolateLeft: "clamp",
    extrapolateRight: "clamp",
  });
  return (
    <div
      style={{
        position: "absolute",
        left: x,
        top: y,
        width: w,
        height: w / 1.6,
        borderRadius: 18,
        overflow: "hidden",
        border: `1px solid ${C.line}`,
        boxShadow: "0 30px 80px rgba(0,0,0,0.55)",
        ...rise(f, appear, 18),
      }}
    >
      <Img
        src={staticFile(src)}
        style={{
          width: "100%",
          transform: `scale(${z})`,
          transformOrigin: origin,
        }}
      />
    </div>
  );
};

const TERMINAL: { at: number; text: string; dim?: boolean }[] = [
  { at: 20, text: "$ sokki search budget --since 30d --json" },
  {
    at: 44,
    text: '{"meeting":"Launch plan for the spring campaign",',
    dim: true,
  },
  {
    at: 46,
    text: ' "at":"02:40","speaker":"Anna","text":"Budget stays at 4,000 euros…"}',
    dim: true,
  },
  { at: 70, text: "$ sokki tasks --owner me --status open" },
  {
    at: 92,
    text: "[ ] two ad variants · Launch plan for the spring campaign",
    dim: true,
  },
  { at: 118, text: "$ cat ~/.config/sokki/hooks.toml" },
  { at: 132, text: 'on  = "meeting.note_ready"', dim: true },
  { at: 134, text: 'run = "./tasks-to-reminders.js"', dim: true },
];

const Data: React.FC = () => {
  const f = useCurrentFrame();
  const win = useOs() === "windows";
  return (
    <Fade len={SCENES.data}>
      <Label
        eyebrow="Your data"
        title={`On your ${win ? "PC" : "Mac"}. Ready for your tools.`}
        sub="Markdown, SQL and a command line. Hooks run your scripts after each meeting."
      />
      <Shot
        src="shots/5-your-data.png"
        x={800}
        y={110}
        w={960}
        appear={6}
        origin="60% 20%"
        zoom={[1.0, 1.06]}
      />
      <div
        style={{
          position: "absolute",
          left: 900,
          top: 640,
          width: 940,
          height: 470,
          borderRadius: 16,
          background: "#0b0c0e",
          border: `1px solid rgba(255,255,255,0.12)`,
          boxShadow: "0 30px 80px rgba(0,0,0,0.7)",
          padding: "28px 32px",
          fontFamily: MONO,
          fontSize: 21,
          lineHeight: 1.6,
          ...rise(f, 14, 18),
        }}
      >
        {TERMINAL.map((l, i) => {
          const isCmd = l.text.startsWith("$");
          // PowerShell's prompt on Windows; `cat` and `~` work there too.
          const text = isCmd && win ? "PS>" + l.text.slice(1) : l.text;
          const shown = isCmd
            ? text.slice(0, Math.max(0, Math.floor((f - l.at) * 1.6)))
            : f >= l.at
              ? text
              : "";
          return (
            <div
              key={i}
              style={{
                color: l.dim ? C.ink3 : C.ink,
                whiteSpace: "pre",
                overflow: "hidden",
                minHeight: "1.6em",
                marginTop: isCmd && i > 0 ? 10 : 0,
              }}
            >
              {shown}
            </div>
          );
        })}
      </div>
    </Fade>
  );
};

const SHOTS = ["shots/1-summary.png", "shots/2-quote.png", "shots/3-jump.png"];

const Meeting: React.FC = () => {
  const f = useCurrentFrame();
  const len = SCENES.meeting;
  const cuts = [0, 110, 200, len];
  // Whole window first, then in on the note itself.
  const zoom = interpolate(f, [30, 90], [1, 1.56], {
    extrapolateLeft: "clamp",
    extrapolateRight: "clamp",
    easing: EASE,
  });
  return (
    <Fade len={len}>
      <Label eyebrow="Meetings" title="Meeting notes. No bot." wide />
      <div
        style={{
          position: "absolute",
          left: 240,
          top: 260,
          width: 1440,
          height: 900,
          borderRadius: 18,
          overflow: "hidden",
          border: `1px solid ${C.line}`,
          boxShadow: "0 30px 80px rgba(0,0,0,0.55)",
          ...rise(f, 10, 24),
        }}
      >
        {SHOTS.map((src, i) => {
          const opacity = interpolate(
            f,
            [cuts[i] - 8, cuts[i] + 8, cuts[i + 1] - 8, cuts[i + 1] + 8],
            [i === 0 ? 1 : 0, 1, 1, i === SHOTS.length - 1 ? 1 : 0],
            { extrapolateLeft: "clamp", extrapolateRight: "clamp" },
          );
          return (
            <Img
              key={src}
              src={staticFile(src)}
              style={{
                position: "absolute",
                inset: 0,
                width: "100%",
                transform: `scale(${zoom})`,
                transformOrigin: "100% 6%",
                opacity,
              }}
            />
          );
        })}
      </div>
    </Fade>
  );
};

const End: React.FC = () => {
  const f = useCurrentFrame();
  return (
    <Fade len={SCENES.end + 10}>
      <Glow />
      <AbsoluteFill
        style={{ alignItems: "center", justifyContent: "center", gap: 40 }}
      >
        <div style={rise(f, 2, 20)}>
          <Mark size={130} />
        </div>
        <div
          style={{
            fontFamily: DISPLAY,
            fontWeight: 700,
            fontSize: 88,
            letterSpacing: -2.5,
            color: C.ink,
            ...rise(f, 10, 20),
          }}
        >
          Local, free, open source.
        </div>
        <div
          style={{
            fontFamily: SANS,
            fontSize: 40,
            color: C.accent,
            ...rise(f, 20, 20),
          }}
        >
          sokki.org
        </div>
      </AbsoluteFill>
    </Fade>
  );
};

export const Demo: React.FC<{ os: Os }> = ({ os }) => {
  let at = 0;
  const seq = (len: number, el: React.ReactNode, name: string) => {
    const from = at;
    at += len;
    return (
      <Sequence key={name} name={name} from={from} durationInFrames={len}>
        {el}
      </Sequence>
    );
  };
  return (
    <OsCtx.Provider value={os}>
    <AbsoluteFill style={{ backgroundColor: C.ground }}>
      {seq(SCENES.title, <Title />, "Title")}
      {seq(SCENES.dictation, <Dictation />, "Dictation")}
      {seq(SCENES.meeting, <Meeting />, "Meeting")}
      {seq(SCENES.typing, <Typing />, "Autocorrect and vocabulary")}
      {seq(SCENES.data, <Data />, "Your data")}
      {seq(SCENES.end, <End />, "End")}
    </AbsoluteFill>
    </OsCtx.Provider>
  );
};

/* ---------- The Windows cut ----------
 * Robin, 11.12.2026: "Try to edit only the stuff that is different." The
 * Mac video (website/demo.mp4) plays underneath; title and dictation are
 * drawn again for Windows (no screenshots in them), and in the other
 * scenes only what says Mac is painted over: the typing scene's line and
 * window bar, the data scene's title and terminal. Meeting and the
 * end are the Mac video's own frames. */

const sceneFade = (f: number, len: number) =>
  interpolate(f, [0, 10, len - 10, len], [0, 1, 1, 0], {
    extrapolateLeft: "clamp",
    extrapolateRight: "clamp",
  });

/** The Mac video's ground as Remotion decodes it (sampled), so a patch
 * doesn't show as a box. */
const VIDEO_GROUND = "#0b0d10";

/** Paints over one part of a label (a line that says Mac) and draws the
 * Windows label in that part only; the rest stays the Mac video's. The
 * right edge fades out, so no edge shows next to a screenshot's shadow. */
const LabelPatch: React.FC<{
  len: number;
  eyebrow: string;
  title: string;
  sub: string;
  cover: { left: number; top: number; width: number; height: number };
}> = ({ len, cover, ...label }) => {
  const f = useCurrentFrame();
  return (
    <div
      style={{
        position: "absolute",
        ...cover,
        overflow: "hidden",
        background: `linear-gradient(to right, ${VIDEO_GROUND} calc(100% - 24px), rgba(11,13,16,0))`,
      }}
    >
      <div
        style={{
          position: "absolute",
          left: -cover.left,
          top: -cover.top,
          width: 1920,
          height: 1200,
          opacity: sceneFade(f, len),
        }}
      >
        <Label {...label} />
      </div>
    </div>
  );
};

/** The Windows title bar over the Mac one: same place, same motion. */
const BarPatch: React.FC<{
  x: number;
  y: number;
  w: number;
  title: string;
  appear: number;
  len: number;
  gone: [number, number];
}> = ({ x, y, w, title, appear, len, gone }) => {
  const f = useCurrentFrame();
  const r = rise(f, appear, 22);
  const out = interpolate(f, gone, [1, 0], {
    extrapolateLeft: "clamp",
    extrapolateRight: "clamp",
  });
  const box = {
    position: "absolute" as const,
    left: x,
    top: y,
    width: w,
    height: 53,
    borderRadius: "18px 18px 0 0",
    transform: r.transform,
  };
  return (
    <>
      <div style={{ ...box, background: VIDEO_GROUND, opacity: out }} />
      <div
        style={{
          ...box,
          opacity: r.opacity * sceneFade(f, len) * out,
          background: C.surface,
          border: `1px solid ${C.line}`,
          display: "flex",
          alignItems: "center",
          padding: "0 20px",
        }}
      >
        <span style={{ fontFamily: SANS, fontSize: 18, color: C.ink3, marginLeft: 4 }}>
          {title}
        </span>
        <WinButtons />
      </div>
    </>
  );
};

/** The data scene's terminal with PowerShell's prompt, over the Mac one. */
const TerminalPatch: React.FC = () => {
  const f = useCurrentFrame();
  const r = rise(f, 14, 18);
  const box = {
    position: "absolute" as const,
    left: 900,
    top: 640,
    width: 940,
    height: 470,
    borderRadius: 16,
    padding: "28px 32px",
    fontFamily: MONO,
    fontSize: 21,
    lineHeight: 1.6,
    transform: r.transform,
  };
  const lineStyle = (l: (typeof TERMINAL)[number], i: number) => ({
    whiteSpace: "pre" as const,
    overflow: "hidden",
    minHeight: "1.6em",
    marginTop: l.text.startsWith("$") && i > 0 ? 10 : 0,
  });
  return (
    <>
      {/* While the terminal fades in and out it is see-through, and the
          Mac video's own "$ sokki search" showed through "PS>" (13.12.).
          Under each Mac line, exactly as far as it is typed, the video's
          ground, opaque; the rest of the box stays the video's, so the
          screenshot and its glow behind the terminal fade as on the Mac. */}
      <div style={{ ...box, border: "1px solid transparent" }}>
        {TERMINAL.map((l, i) => {
          const mac = l.text.startsWith("$")
            ? l.text.slice(0, Math.max(0, Math.floor((f - l.at) * 1.6)))
            : f >= l.at
              ? l.text
              : "";
          return (
            <div key={i} style={lineStyle(l, i)}>
              <span style={{ color: "transparent", background: VIDEO_GROUND }}>
                {mac}
              </span>
            </div>
          );
        })}
      </div>
    <div
      style={{
        ...box,
        background: "#0b0c0e",
        border: `1px solid rgba(255,255,255,0.12)`,
        opacity: r.opacity * sceneFade(f, SCENES.data),
      }}
    >
      {TERMINAL.map((l, i) => {
        const isCmd = l.text.startsWith("$");
        const text = isCmd ? "PS>" + l.text.slice(1) : l.text;
        const shown = isCmd
          ? text.slice(0, Math.max(0, Math.floor((f - l.at) * 1.6)))
          : f >= l.at
            ? text
            : "";
        return (
          <div
            key={i}
            style={{ ...lineStyle(l, i), color: l.dim ? C.ink3 : C.ink }}
          >
            {shown}
          </div>
        );
      })}
    </div>
    </>
  );
};

/** The your-data screenshot's subtitle ("All on this Mac, 2.4 GB.") with
 * "PC": same box, rise and zoom as the data scene's Shot, so the line
 * moves with the screenshot underneath. Placed and coloured by sampling
 * the Mac video's frames (docs/demo-video.md, Windows cut). */
const SHOT_GROUND = "#141719"; // the screenshot's page as Remotion decodes it
/** Fitted to the Mac line by rendering "Mac" in its place and diffing it
 * against the video (centroid within 0.5 px, same ink): offset in the
 * cover box, ink, and blur + stroke for the screenshot's softness (shot at
 * 2×, shrunk, encoded twice). */
const SUB = { x: 12.6, y: 9, ink: "#878a8c", blur: 0.8, stroke: 0.4 };
const ShotSubtitlePatch: React.FC = () => {
  const f = useCurrentFrame();
  const appear = 6;
  const r = rise(f, appear, 18);
  const z = interpolate(f, [appear, appear + 90], [1.0, 1.06], {
    extrapolateLeft: "clamp",
    extrapolateRight: "clamp",
  });
  // Around the old line in the 960×600 screenshot box, unzoomed, between
  // the title above and the tiles below; its edges fade, so no box shows.
  const cover = { left: 250, top: 66, width: 146, height: 30 };
  const feather = (dir: string) =>
    `linear-gradient(${dir}, transparent, #000 6px, #000 calc(100% - 6px), transparent)`;
  return (
    <div
      style={{
        position: "absolute",
        left: 800,
        top: 110,
        width: 960,
        height: 600,
        overflow: "hidden",
        transform: r.transform,
      }}
    >
      <div
        style={{
          position: "absolute",
          inset: 0,
          transform: `scale(${z})`,
          transformOrigin: "60% 20%",
        }}
      >
        {/* The ground the scene fades from, then the page and line on top
            at the screenshot's own opacity, so fades blend as in the Mac
            video. */}
        <div
          style={{
            position: "absolute",
            ...cover,
            background: VIDEO_GROUND,
            maskImage: `${feather("to right")}, ${feather("to bottom")}`,
            maskComposite: "intersect",
          }}
        >
          <div
            style={{
              position: "absolute",
              inset: 0,
              background: SHOT_GROUND,
              opacity: r.opacity * sceneFade(f, SCENES.data),
            }}
          >
            <div
              style={{
                position: "absolute",
                left: SUB.x,
                top: SUB.y,
                whiteSpace: "pre",
                fontFamily: 'system-ui, -apple-system, "SF Pro Text", sans-serif',
                // text-body 15px as in the app, then shrunk like the
                // screenshot (shown at 0.75): SF spaces 11px text wider.
                fontSize: 15,
                lineHeight: 1,
                transform: "scale(0.75)",
                transformOrigin: "0 0",
                color: SUB.ink,
                filter: `blur(${SUB.blur}px)`,
                WebkitTextStroke: `${SUB.stroke}px ${SUB.ink}`,
              }}
            >
              All on this PC, 2.4 GB.
            </div>
          </div>
        </div>
      </div>
    </div>
  );
};

const MAC_VIDEO = "shots/mac-demo.mp4";

export const WindowsDemo: React.FC = () => {
  let at = 0;
  const seq = (len: number, el: React.ReactNode, name: string) => {
    const from = at;
    at += len;
    return (
      <Sequence key={name} name={name} from={from} durationInFrames={len}>
        {el}
      </Sequence>
    );
  };
  // Drawn again in full: ground under them, so no Mac frame shows through.
  const fresh = (el: React.ReactNode) => (
    <AbsoluteFill style={{ backgroundColor: C.ground }}>{el}</AbsoluteFill>
  );
  return (
    <OsCtx.Provider value="windows">
      <AbsoluteFill style={{ backgroundColor: C.ground }}>
        <OffthreadVideo src={staticFile(MAC_VIDEO)} muted />
        {seq(SCENES.title, fresh(<Title />), "Title")}
        {seq(SCENES.dictation, fresh(<Dictation />), "Dictation")}
        {seq(SCENES.meeting, null, "Meeting (Mac frames)")}
        {seq(
          SCENES.typing,
          <>
            <LabelPatch
              len={SCENES.typing}
              eyebrow="Autocorrect and vocabulary"
              title="Learns your words."
              sub={"Fixes typos where Windows doesn’t.\nLearns the names you type and say."}
              cover={{ left: 110, top: 452, width: 610, height: 96 }}
            />
            <BarPatch
              x={770}
              y={330}
              w={1030}
              title="Team chat"
              appear={8}
              len={SCENES.typing}
              gone={[170, 186]}
            />
          </>,
          "Autocorrect and vocabulary (patched)",
        )}
        {seq(
          SCENES.data,
          <>
            <LabelPatch
              len={SCENES.data}
              eyebrow="Your data"
              title="On your PC. Ready for your tools."
              sub="Markdown, SQL and a command line. Hooks run your scripts after each meeting."
              cover={{ left: 110, top: 262, width: 520, height: 90 }}
            />
            <ShotSubtitlePatch />
            <TerminalPatch />
          </>,
          "Your data (patched)",
        )}
      </AbsoluteFill>
    </OsCtx.Provider>
  );
};

export const MyComposition = () => (
  <>
    <Composition
      id="SokkiDemo"
      component={Demo}
      defaultProps={{ os: "mac" as Os }}
      durationInFrames={TOTAL}
      fps={FPS}
      width={1920}
      height={1200}
    />
    {/* Windows: the Mac video with only what differs painted over
        (scripts/demo/windows.sh). */}
    <Composition
      id="SokkiDemoWindows"
      component={WindowsDemo}
      durationInFrames={TOTAL}
      fps={FPS}
      width={1920}
      height={1200}
    />
  </>
);
