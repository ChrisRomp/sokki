# Skydive (OpenAI) and what Sokki can take from it (15 Dec 2026)

**Task (Robin, 15 Dec):** watch the Skydive video, describe the UX, and say
how Sokki could become "the next best thing" to it.

**How:** all five videos from the launch page were downloaded (product demo
2:20, livestream 23:13, Photoshop clip, speed test, interview), cut into
frames (1 per s plus scene changes) and transcribed with `sokki transcribe`
(Parakeet Ultra; the 23-min livestream took 25 s, RTF 55, M1 Pro). Frames
stay out of the repo (OpenAI's material); the private report has them.
Report: https://claude.ai/artifact/EdDULvNUxstsCozbkg2bcu

## What Skydive is

- Launched 14 Dec 2026 in the ChatGPT Mac app; Pro and Business Premium; not
  in the EEA, UK or Switzerland yet; Windows "soon" [1][3].
- The model (GPT-6.1 Terra) gets a **live video of the whole desktop** and
  the **voice as an audio stream**, and reasons while it acts. Earlier
  computer use took a screenshot per step [1][2].
- Usage counts against the ChatGPT/Codex allowance, listening included
  (Pro 200: 10 h/week; Pro 500 Fastest: 2.7 h/week) [1].

## UX, step by step (timestamps in the report)

1. **Entry:** a button next to the profile in ChatGPT, later the dock icon or
   a shortcut (docs show Control-Space). A pill under the notch: cloud icon,
   "Listening" and a stop button.
2. **Input:** open-mic voice, no key held; it ignores talk not meant for it.
   A floating "Control computer" field for typing, mixed freely with voice.
   The camera as input (reads a handwritten recipe).
3. **What it shows:** the pill names the state or the task ("Listening",
   "Working", "Draft email to …", the question it asks). Answers appear as
   text bubbles on the screen next to the thing they're about, a dot at the
   end while writing; style changes by voice ("in red", "bigger"). It draws
   arrows, lists and checkmarks on a screen-wide overlay.
4. **Speed:** starts acting while you still talk. Speed test: old computer use
   12 clicks/min (4,656 ms reaction), Skydive Default 210 (276 ms), Fastest
   322 (178 ms) [1, speed clip]. OSWorld: ~2 min per task vs 11 min before,
   same accuracy [1].
5. **Acting and confirming:** user input always wins: moving the mouse or
   typing elsewhere takes over, Skydive resumes on pause; Esc twice within
   1 s, the stop button or the shortcut ends it [3]. Before sending or
   deleting it holds: cursor on "Send", "◯ Tab to send email now" with a
   countdown ring, about 2 s in the livestream; saying "go ahead" also
   confirms. Standing rules by voice ("every time I snap my fingers, hit
   send").
6. **Errors:** asks in place when unsure ("Which Andrew? Several contacts
   match"), says what can't be done in one line ("Gmail subject lines can't
   be underlined") and offers the next step; misses visibly and retries fast.
   Limits: slow apps and pages, apps that throttle input [1].
7. **Feel:** works *with* you, not *for* you [3]: every step visible, steer by
   talking, nothing hidden in a chat window.

## Mapped onto Sokki

- **Already there:** local speech to text, 0.40 s median to text in the field
  (`instant-paste-2026-11.md`); a pill that never takes focus
  (`floating-window-focus-2026-12.md`); writing mode beta (⌥⇧Space) reads the
  front app, selection and window text through Accessibility and writes into
  the field, Gemma 0.61 s or Claude ~1.9 s after stop
  (`scribe-mode-2026-12.md`); typing into other apps (`crates/meeting-chat`);
  agent mode with the person's Claude Code/Codex, workflows, MCP, CLI; memory
  of meetings, notes, dictations and calendar, which Skydive lacks.
- **Missing:** answers shown on screen instead of pasted; a full-screen
  click-through overlay for arrows and checkmarks; pressing buttons in other
  apps; a hold before send with "⇥ now"; Esc-Esc to stop (Esc is registered
  only while recording); the task in words in the pill.
- **Hard locally:** no vision model ships (Qwen4-35B dropped for size,
  `qwen4-availability-2026-12.md`); 7–9B vision models take 3.6–3.7 s per
  click on an M5 Mac (UI-TARS-1.5-7B, Qwen3-VL-8B) [4], 2.8–4.4 s in a vendor
  audit [5]; most of it is encoding the screenshot. Accessibility gaps in
  Chrome/Electron (`scribe-mode-2026-12.md`). Open mic conflicts with "never
  record without a yes"; spoken triggers misfire (same note). Screen text can
  inject instructions, so anything that sends keeps a hold.
- Claude Code's own computer use runs only in interactive sessions, not with
  `-p` [6], so Sokki's agent mode can't borrow it.

## Directions proposed (Robin decides)

1. **"Sag's Sokki" stage 1 (~1 week), recommended:** writing mode answers
   questions as a bubble on screen and puts the task in words in the pill.
   Builds on `writing.rs`, `overlay.rs`, `sokki-index`. Needs Robin's open
   pick on the writing trigger (own key).
2. **"Zeig mir, wo" (~1–2 weeks):** reads the front window's controls through
   Accessibility and draws a ring around the one to click; doesn't act. Needs
   a full-screen overlay.
3. **"Sokki macht's" stage 2 (~3–5 weeks), recommended after 1:** voice
   command that acts through Accessibility (press, set value), links,
   AppleScript and Sokki's own senders, planned by the person's Claude Code
   (~1.2 s per warm step) or Gemma; live task pill; hold before
   send/delete; user input pauses it; Esc-Esc stops. Needs session-only MCP
   tools (read AX tree, press, set value).
4. **"Sokki Live" (months):** continuous screen video + voice into a realtime
   model. Not locally possible today; in the cloud it breaks "audio stays on
   the device". Proposal: don't build; re-measure local vision models every
   three months and revisit once an 8B model clicks in under 1 s.

Checked against the rules: instant (pill reacts at once, work follows),
Sokki does the step itself (it acts; the hold runs out by itself), core
priorities (stage 2 is new ground and should follow the quality threads), no
plugins, no to-do sync (none needed).

## Sources

1. OpenAI, "Meet Skydive", 14 Dec 2026: https://openai.com/index/meet-skydive/
   (embedded Vimeo videos 1255049710, 1254654048, 1255220650, 1255223692)
2. Livestream "Introducing Skydive in ChatGPT": https://www.youtube.com/watch?v=suIHOhNhgao
3. OpenAI docs: https://learn.chatgpt.com/docs/features/skydive
4. https://talkaiwith.substack.com/p/i-pointed-11-open-source-models-at
5. https://offstage.cloud/blog/open-weight-macos-cua-2026 (vendor)
6. https://code.claude.com/docs/en/computer-use
7. Coverage: https://www.technology.org/2026/12/15/openai-skydive-chatgpt-mac-computer-use-live-video/ ,
   https://datanorth.ai/news/chatgpt-skydive-mac-computer-use (no independent hands-on yet)
