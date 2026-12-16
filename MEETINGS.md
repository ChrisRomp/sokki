# Sokki: developer guide

Sokki is a fork of [Handy](https://github.com/cjpais/Handy) (MIT) that adds
meeting notes to its dictation: record a meeting, and get a Markdown note
with speakers, a summary, decisions and action items. Everything runs on
the computer (a Mac or a Windows PC), unless you choose a cloud language model (see 7). This file covers
the meeting pipeline, code layout and tests; the [README](README.md) is the
user-facing overview. Your own commands after a meeting, a dictation or on a
schedule: [HOOKS.md](HOOKS.md).

The app has its own bundle identifier (`org.sokki.app`), so it never shares
settings with an installed upstream app. Data stored under the identifier it
had before (2026-11-23) moves over on the first start
(`src-tauri/src/legacy_data.rs`). Updates come from Sokki's own feed
(`github.com/feynnon/sokki`).

## Look

Own name, V-wave app and menu bar icons, a calm blue on dark grey. Files:
`src-tauri/brands/sokki/` (icon sources and set),
`src-tauri/resources/brands/sokki/` (menu bar icons),
`src-tauri/src/brand.rs`, `src/lib/brand.ts`, `src/styles/theme.css`,
`src/components/icons/SokkiLogo.tsx`. Some screens still carry branches for
the upstream look (`IS_SOKKI` is always true); they go once the main window
work has landed.

Sokki also has a simpler window, after Superwhisper: sidebar Home,
Meetings, Vocabulary | Settings, Sound, Models; descriptions under each
option instead of info icons; no footer bar; no menu bar icon (the meeting
pill shows recording); first start is permissions, then the model. Options
not shown keep their defaults and stay in the config file
(`src/components/settings/sokki/`). The Vocabulary list goes only into the
meeting summary prompt: the direct dictation word swap turned „Lied“ into
„Lead“ and „Mach“ into „Nuxa“ with these words.

Icons are drawn as SVG in
`src-tauri/brands/sokki/src/`; after a change: `rsvg-convert` to PNG, then
`bun run tauri icon src-tauri/brands/sokki/src/icon-1024.png -o src-tauri/brands/sokki/icons`.

## What it does

1. **Dictation** – as in upstream Handy.
2. **Meeting recording** – shortcut ⌥M, tray item, the Meetings page, or
   automatically (see 3). A small pill at the top of the screen shows a
   waveform, the time and a stop button. A click on the waveform or the
   time opens Sokki's window on the meeting's page (the one recording,
   else the newest; `meeting::indicator::open_meeting`); a drag of 4 px
   or more moves the pill instead. The log says how long from the click to
   the page ("Meeting page on screen … ms"); `PILL_CLICK_AT=5
   scripts/test-meeting.sh` tests it headless.
   - ⌥M starts when ⌥ is released, and only if no other key went down in
     between, so typing "mö" on the US layout (⌥U umlauts) never starts one
     (`docs/research/meeting-shortcut-typing-2026-11.md`).
   - Two tracks: microphone and system audio (the remote side of a call on
     this Mac). Without system audio (no permission, no call) the meeting
     is mic-only; this is detected automatically.
   - **"Sokki hears nothing"** (`meeting/silence.rs`; switch
     `meetings.silence_hint_enabled`, on): each track also feeds a small
     voice detector (Earshot). After 40 s without speech on the microphone
     (and none on the call either, or a microphone sending only exact
     zeros), a strip above the recording bar names the microphone and
     offers "Switch microphone" (`switch_meeting_microphone`: the meeting
     moves to it within a second). The same strip says "Sokki hears nothing
     from {app}" when a detected call brings no sound at all for 40 s. Each
     at most once per recording; for the microphone also a macOS notification
     ("Sokki hört dich nicht – Nimmst du mit dem richtigen Mikrofon auf?") when the window
     isn't in front. Listening quietly while others speak on the call
     shows nothing. Why: on 2026-11-25 a whole meeting was recorded with a
     muted microphone and only the flat level bars showed it.
   - Recording code from [Mandy](https://github.com/yuri-research-ai/Mandy) (MIT).
3. **Meeting detection** – when Zoom, Teams, Meet in a browser, FaceTime,
   Slack, … start using the mic, a row top right asks "Call in Zoom ·
   Record ⌥M" (the screen half records the screen too, the X is "Not now",
   45 s; `docs/design/meeting-events.md`). When the
   call ends (the app lets go of the mic; polled every 0.5 s during a
   call), a row like the reminder says "Call ended · Ends in 4 s",
   counts down over a draining bar that stops under the mouse, and stops; "Keep recording" keeps it
   running, "Stop" stops at once. If the app takes the mic back first (a
   reconnect), the window goes and the recording goes on. This holds for a recording started from the dialog and for
   one started by hand while the call ran, not for one started before it.
   Approach from [Lark](https://github.com/bkoleo/lark) (MIT).
   - **Notice in the meeting chat** (`meeting/chat_notice.rs`, crate
     `meeting-chat`; `meetings.chat_notice`: `never` by default, `ask`,
     `always`): when a recording runs during a detected call, Sokki posts
     one line into the call's chat, once per call, from the user's account:
     Zoom and Teams apps, Google Meet in Chrome, Arc, Edge and Brave. With
     `ask` a row top right says "Du nimmst auf" with one button "Im
     Zoom-Chat mitteilen" (`prompt.rs` `Kind::ChatNotice`); the X or 20 s
     without a click post nothing, the gear opens the choice in Settings.
     The line is Sokki's ("Ich nehme lokal mit Sokki auf. Wer das nicht
     möchte, schreibt „stopp“.", neither "du" nor "Sie") or the user's own
     (`meetings.chat_notice_text`). Through
     Accessibility: find the meeting window (it has a "leave" button),
     find the chat field (opening the chat with its button or shortcut),
     bring the app forward for a moment, set or type the text, Return,
     give the front back. Keys go to the meeting app's process only. Then
     Sokki watches that chat; a message that is just "stop"/"stopp" ends
     the recording and deletes it (`discard_meeting`), Sokki answers in
     the chat and shows a banner. If the line can't be posted within 2 min,
     a banner says so. Why opt-out by chat: § 201 StGB accepts staying in
     a call after a clear notice of recording as consent (GDD "KI-Protokoll"
     2026, § 5–6); under the GDPR the objection must work in practice
     (BayLDA report 2025, 13.1), and Sokki can't take one voice out of the
     mixed call audio, so it deletes all of it.
   - **Notes to everyone** (`meeting/mail.rs`, crate `meeting-mail`,
     calendar bridge `swift/calendar.swift`; button "Send to everyone" on
     the note, switch `meetings.mail_notes_auto`, on by default since
     2026-11-25, schema 8 turns it on once for older installs): the
     note's summary, decisions and action items (ending with the note's
     Sokki line; the transcript as an attached text file
     "<title> <date> Transkript.txt" while `meetings.mail_transcript` is
     on, the default since 2026-11-29) go to the people who were there (below),
     from the user's own mailbox in their name: Gmail when connected
     (Settings › Notes by mail › Connect Gmail: Google's consent page,
     only `gmail.send` + `openid email`, loopback + PKCE, refresh token in
     the Keychain, Disconnect revokes; when Google refuses the token (it
     ran out or was revoked) the send fails with a button "Gmail
     verbinden" that starts Google's sign-in at once, on the row top
     right, the notice and the note's line, and afterwards Sokki sends the
     notes by itself (`fix.rs`, docs/design/fix-in-place.md, 2026-12-14;
     test `scripts/night/test-gmail-reconnect.sh`); client id/secret at build time as
     `SOKKI_GOOGLE_CLIENT_ID`/`_SECRET`), else Apple Mail. Through Gmail the
     mail is HTML next to the text (`meeting_mail::html`, since 2026-11-30:
     a card with the Sokki app icon (light bars on a dark square, also on light cards), title, who spoke, summary, decisions with a
     check, tasks with the owner's initial, the Sokki logo under it when the
     note has the Sokki line; every Sokki logo and "sokki.org" links to
     sokki.org; tables and inline styles only, nothing loaded from the
     network, light and dark; above about 82 KB text only). Under the notes
     two buttons copy the summary and the transcript (2026-12-03,
     `meeting_mail::copy_link`): links to `sokki.org/copy/` with the text
     gzipped in the part after `#`, which no server sees; the page
     (`website/copy/`) copies it on open or with one tap. Apple Mail
     sends the text: its scripting can't set HTML. Snapshot:
     `crates/meeting-mail/tests/snapshots/notes_mail.html` (update with
     `SOKKI_UPDATE_SNAPSHOTS=1`); look at it with `cargo run --example mail
     -- preview-html <note.md> <title> <out.html>`. The event is the one that
     overlaps the recording most, among those with a link for the call app
     (Zoom app → zoom.us, a browser → any web call). Left out: the user
     (calendar "me" and Mail's own addresses), people who declined, rooms,
     and everyone on the objection list (`mail_objections.json`; a reply
     whose first word is "stop"/"stopp" puts the sender on it before the
     next send, BGH VI ZR 134/15). AppleScript makes the message with
     `visible:false` and sends it; a Mail that was closed is quit again once
     the outbox is empty. Automatic only for meetings from the last day,
     once, and never while a meeting records: the calendar and Mail
     (Automation) prompts come up after the first meeting ends, not at
     start. A declined prompt, no event or nobody to send to skips the
     mail with one log line; only a send that failed puts a line on the
     meeting's card. After a Slack huddle (Slack connected) the people come from
     Slack instead of the calendar: everyone else in the huddle's
     `participant_history`, with their Slack addresses (`users.info`,
     scope `users:read.email`), through the same filters
     (`meeting/slack.rs::huddle_event`). Since 2026-11-26 (Robin) only
     people who were there get the notes: the named speakers with an
     address (their own from the name field or the Sprecher page, else the
     matching invitee's, `meeting_mail::recipients::address_for`, then kept
     on their profile) and, after a huddle, everyone in it. Invitees who
     didn't speak get nothing; the person never (their name, their
     addresses; not the calendar's "me" mark, which marks the colleague in a
     shared calendar). Test app: `SOKKI_TEST_CALENDAR=<events.json>` replaces the
     calendar, and nothing is sent unless `SOKKI_TEST_MAIL_TO` names the one
     address every mail then goes to.
   - **Notes into the Slack huddle's thread** (`meeting/slack.rs`, crate
     `sokki-slack`; switch `meetings.slack_post_huddles`, on after
     "Connect Slack" in Settings › Meetings): after a huddle, Sokki posts
     the summary with the Sokki line into the thread of the huddle's own
     message, from the user's account, with the transcript as a `.txt`
     file in the same message. Sign-in: Slack OAuth with PKCE (no client
     secret, no server), redirect `http://localhost:47821/slack`, user
     scopes only; the token sits in `slack_auth.json` (0600) in the data
     folder, refreshed when it runs out (12 h) and once a week at launch
     (a PKCE refresh token lasts 30 days). Which huddle:
     while a detected Slack call records, `users.profile.get` every 15 s
     gives `huddle_state_call_id`; the channel comes from the Slack Mac
     app's own log (`Created huddle_<channel> child window` in
     `webapp-console.log`, only its end is read), because the profile's
     `huddle_state_channel_id` stayed empty in a real huddle and
     `calls.info` fails for huddles (both tried 2026-11-24). Both are kept in the
     meeting folder's `slack.json`. When the note has its summary (also a
     summary added later), one `conversations.history` call (15 messages;
     apps outside the Marketplace get one a minute) finds the message with
     `subtype: huddle_thread` whose `room.id` is the call id; then
     `files.getUploadURLExternal` + `files.completeUploadExternal` with
     `thread_ts` and the summary as `initial_comment` (Markdown turned into
     Slack's mrkdwn). Once per meeting (`slack.json` records the post). A
     banner says when it's posted or why not. The Slack app's client id is
     built in (`sokki_slack::CLIENT_ID`, see `crates/sokki-slack/SLACK_APP.md`;
     `SOKKI_SLACK_CLIENT_ID` at build time replaces it). Until 2026-11-27
     releases left it out, so they showed no Slack row and never posted.
     A recording that was already running when the huddle began watches
     the huddle too. Test without a workspace:
     `SLACK_FAKE=1 scripts/test-meeting.sh mic.wav system.wav` (a fake
     Slack, `scripts/fake-slack.py`); by hand without Sokki:
     `cargo run --example slack` in `crates/sokki-slack`.
4. **During the recording** (`sokki-engine/src/live.rs`): both tracks go,
   sample for sample as written to their files, to one worker at low
   priority. It lines them up, removes the echo from the mic as a stream
   (the same filter as step 5.1, bit-identical), cuts each track into
   8–25 s pieces at the quietest point and transcribes them one at a time
   with word times (one 41-minute call: 338 pieces, 3 min of GPU work over
   the call). Every 5 minutes it also finds the speakers of the last 6
   minutes of each track (Sortformer, as in step 5.2) and joins the
   windows into one set of speakers per track (`meeting-core/src/stitch.rs`):
   a window's speaker is the one it shares the 30 s of committed overlap
   with, else the closest voice (cosine ≥ 0.6), else new; the last 30 s of
   each window are left to the next. Three real calls: 99.2–100 % of the
   speech has the same speaker as diarizing the whole track, 99.8–100 % of
   transcript lines. Once a window's speakers are final, the turns its
   pieces can't cover (a piece across a change of speaker) are transcribed
   too, exactly as step 5.4 will ask for them: the run at the end finds
   them by their audio (`live::TextCache`) and gets the same text. At the
   stop the last pieces and the last speaker window of each track run side
   by side, and the run takes over the echo-free mic instead of filtering
   it again (`live::take_mic`). Speakers run on their own thread, so
   pieces keep flowing while a window is diarized. Between the 5-minute
   windows a provisional window every 2 minutes diarizes as if the call
   ended there; at the stop only the rest is left (at most ~3 minutes of
   audio). Measured on a simulated 13-minute call: the note 6.8 s after
   the stop (was 22 s with live speakers, 41 s without the live part), the
   app's CPU during the call 30 % on average (13 % without provisional
   windows). It keeps both tracks in memory while the
   call runs (~230 MB per hour each), as the run at the end would.
5. **Processing** after the meeting (measured: a 21-minute call is ready
   ~3 minutes after stopping):
   1. decode, align the two tracks; remove the remote voices from the mic
      track with WebRTC echo cancellation (AEC3, pure-Rust `sonora`,
      `meeting-core/src/aec.rs`, ~6 s per 20 min) so they are not found as
      an extra speaker on the mic;
   2. speakers per track: Sortformer on the GPU in a child process
      (`meeting/diarize_worker.rs`, ~20 s per 20 min of audio; CPU fallback);
      (merging voices that sound alike exists but is off, see
      `DiarizeConfig::merge_similarity`);
   3. drop mic turns that are acoustic echo of the system track;
   4. transcribe the speaker turns (the dictation engine): a turn that
      pieces from the recording cover takes its words from them, whoever
      else speaks in the piece (`pipeline::texts_from_pieces`,
      `pieces_any_speaker`); the rest goes to the model in windows of up to
      25 s across turns, each word to the turn it falls in (`window_s`).
      Until 10.12.2026 a piece holding two voices was dropped and each turn
      transcribed on its own: on a two-person meeting at one laptop that was
      293 of 307 turns, 3.6 s each, and short turns came out in English or
      Japanese. Since then English-only words 8.9 % → 5.0 %, 0.15 s left
      after the stop instead of 14 s
      (`docs/research/transcription-quality-2026-12.md`);
   5. text dedup, merge ghost speakers, names: on an online call the mic
      voice is you; on a single mic nobody is named; remembered voices by
      their embedding;
   6. summary, decisions, tasks with the local LLM (Gemma 4 E4B built in
      since 25.11.2026: llama.cpp's `llama-server` on the GPU, 12–33 s per
      summary on an M1 Pro, 22 s median, without the draft model; stopped
      right after the summary). Since 26.11.2026 it loads a minute into the
      recording when the Mac has the memory (`meeting/preload.rs`: a quarter
      of memory still free after its 5.6 GB, no memory pressure), with
      throttled disk reads, and then only waits (1 % of one core) until the
      summary takes it: the summary starts about 5 s sooner. Under lasting
      memory pressure it is stopped and loads for the summary as before; the
      dictionary is in its prompt, so names come out spelled right. The
      transcript stays as recognised: a separate correction pass cost a
      whole model round and was removed on 2026-11-20 (KNOWN_ISSUES R17).
      Since 27.11.2026 a meeting read in one pass goes with numbered lines
      and every point must cite them (`summary.rs`, `JSON_SHAPE_CITED`):
      that made points more reliable (83 % instead of 71 % fully supported
      on real meetings) for 3–8 s more. Long meetings read in parts keep
      the old prompt;
   7. Markdown note in the notes folder.
   8. **Where a point was said** (`meeting_core::cite`, `get_meeting_note`):
      when a note is shown, each summary point is matched to the transcript
      lines it comes from by its words (no model, under a millisecond; the
      right lines for 78 % of points against 59 % for the model's own
      citations). The reader shows the time at every point, the quoted
      lines on hover with "Listen" (`meeting_clip`, all tracks mixed, only
      while the recording exists) and "Show in transcript", and a click
      jumps to the highlighted lines. Works on old and edited notes too.
      Measurements: `docs/research/summary-citations-2026-11.md`.
6. **Name and list row** (`meeting/title.rs`, `meetings/meetingDates.ts`):
   the summary's title names the meeting. Built but switched off
   (`title::DURING_RECORDING`, on only in the test app): five minutes into
   the recording the language model names it once from what the live
   transcript has heard (built-in model in macOS's background band,
   `llm::open_with`), until the summary replaces that guess. Off because a
   model load during a call is not safe until the system-audio capture
   recovers from a dead tap (24.11.: 13 minutes of call audio lost under
   load). A title typed in the reader (click it) is kept for good and goes
   into the note's heading. A list row reads "24.11. · 10:00 · Google Meet ·
   34 Min." (date and time in the Mac's region, `date_format_locale`) and,
   on the right, who spoke besides you: initials of up to two named people,
   then how many more, every name in a tooltip.
   The place is the call app; for a browser the call service from its tab
   titles (`meeting-detect/src/macos.rs`, needs Screen Recording, else the
   browser's name), else "Online"/"In person" from the processed tracks.
   Test: `TITLE_AFTER=60 scripts/test-meeting.sh mic.wav system.wav 90`.
7. **Speakers** – rename "Speaker 2" in the app; with *Remember voice* the
   voice is recognised in later meetings (sherpa-onnx embeddings). A
   speaker named again after the summary was written ("Anna" → "Bernd")
   takes the summary along in the background: word by word when the name is
   unambiguous, else a checked pass of the summary model, else a new
   summary when it wasn't edited by hand (`meeting_core::summary_names`,
   `meeting/summary_names.rs`; test `scripts/night/test-speaker-summary.sh`;
   `docs/research/speaker-rename-summary-2026-12.md`). Notes already mailed
   aren't sent again.
8. **Language model** – summary (5.6) and the provisional title (6). Chosen under
   Models → *Language model*, a list like the speech models: Gemma 4 E4B on
   this Mac, built in (the page downloads the model and its draft model,
   5.1 GB, checksum verified; dictation cleanup uses the same files) or
   through Ollama (started only by hand), or Claude / GPT through Anthropic, OpenAI or OpenRouter with
   an API key (the transcript then goes to that provider; the key is shared
   with dictation post-processing). No temperature is sent: every model runs
   at its own default. Other models can be set in the config file
   (`meetings.llm_provider`, `llm_model`, `cloud_model`). Request shapes are
   covered by tests against a fake server (`summary.rs`); a real-request
   check: `MEETING_CLOUD=anthropic MEETING_CLOUD_MODEL=claude-opus-5-5 MEETING_CLOUD_KEY=… cargo test -p meeting-core cloud_summary_smoke -- --ignored --nocapture`.
9. **Safety** – a memory guard stops the app above 6 GB while a meeting is
   processed (`meeting/memguard.rs`); recordings are closed at quit and
   processed at the next launch.
9. **Sokki line** – every summary ends with one short line that is both a
   small ad and the AI label: "Summarized by AI. Local, free, open source.
   Dictation app and meeting notetaker: sokki.org" (German note: „Von KI
   zusammengefasst. Lokal, kostenlos, Open Source. Diktier-App und
   Meeting-Notetaker: sokki.org“; the same on every computer; a cloud
   model's summary drops "local, free", it is neither; no summary, no
   line). It is the
   note's last line, and `split_note` puts it under the summary, so the
   app, the phone, a copy and the web page carry it. Only a supporter (at
   least €15 paid, a supporter licence) can switch it off: `meetings.supporter_code` holds a code
   signed with Sokki's Ed25519 key, checked offline
   (`sokki_engine::supporter`); sokki.org/sponsor/ hands one out after a Paddle checkout (`docs/supporter-licences.md`), `scripts/supporter-code.mjs mint` makes one by hand.
   Older notes keep their "Transcribed on my Mac with sokki.org".
   **Mails and chat posts Sokki sends to other people** carry the same line
   (Robin, 2026-11-24, accepting the risk: in Germany an ad in an e-mail
   needs the recipient's prior consent, UWG §7 Abs. 2 Nr. 2, and the product
   counts as the advertiser, BGH I ZR 208/12). They take it from
   `Settings::sokki_line_text`, and whoever objects gets no more mail
   (BGH VI ZR 134/15).

## First meeting note

So that the first meeting gets a summary without anyone finding Models →
Language model:

- **Setup** (`src/components/onboarding/screens/Summary.tsx`): when Meetings
  is picked, a screen after the speech model offers the built-in summary
  model with its size, the memory it needs (5.6 GB resident, measured with
  Gemma 4 E4B and its draft model in Sokki's llama-server) against the Mac's (`summary_model_setup`), and when notes arrive
  (about 3 minutes after hanging up). It downloads in the background while
  setup goes on; one download at a time (`meeting/pull.rs`), which the
  Models page joins. A Mac under 12 GB (8 GB in practice) is told it's too
  small and pointed to Ollama or an own key.
- **Gmail in setup** (`screens/Permissions.tsx`, `onboarding/useGmail.ts`;
  Robin, 2026-11-24): with Meetings, Permissions also offers Gmail,
  optional, after the macOS permissions, so Sokki can send everyone the
  notes after the meeting. The sign-in asks for sending only
  (`gmail_connect`: `gmail.send`, `openid email`); Google's notice beside
  Connect says exactly that. The mail before a meeting, its
  `gmail.metadata` sign-in and the § 201 notice on going on without Gmail
  were dropped (Robin, 2026-11-25: "too spammy"). A build without
  `gmail_status` has no Gmail row.
- **Calendar in setup** (`screens/Calendar.tsx`; canvas "Einrichtung 4",
  Robin's pick 2026-11-30): with Meetings on a Mac, a step after
  Permissions first draws the reminder a person gets three minutes before each
  meeting, then offers Google Calendar (read only, `google_calendar_connect`)
  or the Mac's calendar. Connected, it names the account and the next
  meeting; after a failed Google sign-in the Mac calendar becomes the main
  button. "Later" skips; both are under Settings › Meetings › Calendar too.
  Google approved the calendar scope on 2026-12-15; before that only the
  Mac calendar showed (except for test users).
- **Sample meeting** (`meeting/sample.rs`, `meetings/SampleMeeting.tsx`):
  on an empty Meetings page, a two-minute call between three invented
  people (`resources/sample-meeting/call.flac`, from
  `testdata/sample_meeting/`, spoken by Kokoro-82M, Apache-2.0; macOS's
  voices may not be redistributed). It plays out loud and runs through the
  real pipeline in real time: the call in place of the system audio, a
  silent stand-in microphone, the live transcript on screen, then speakers
  and summary. Marked as a sample: not in "Your data" or the milestones,
  no chat notice, and a real meeting started meanwhile replaces it.
  Headless test: `scripts/test-sample.sh`.

## Other people's voices (Robin's decision, 2026-11-24)

How Sokki treats the voices of the other people in a meeting. Robin decided
this after reading up on German law (§ 201 StGB, GDPR). It is not legal
advice, and the second point is not built yet.

1. **Sokki tells people.** In every online meeting format, the others learn
   that Sokki records:
   - a line in the meeting chat when recording starts (off by default;
     the user picks "ask every time" or "always", `meetings.chat_notice`); anyone who
     types "stop" stops Sokki and deletes the recording
     (`meeting/chat_notice.rs`);
   - dropped (Robin, 2026-11-25, "too spammy"): a mail to outside guests
     before the meeting.
   - In a room, the app asks the user to tell everyone.
2. **Only your own voice is kept.** During the meeting Sokki saves both
   tracks (`mic.flac`, `system.flac`), because transcription and speaker
   detection need the whole audio (live transcription measured worse, F3).
   Once the note is written:
   - the system track (everyone else on the call) is deleted;
   - only the microphone track, your own voice, may stay
     (`meetings.keep_audio_days`).
   - Today `keep_audio_days` keeps or deletes both tracks together
     (`process.rs`, `apply_retention`).
3. **Others' voices only with their OK.** Keeping someone else's voice
   needs that person's OK. Sokki can't yet tell who said OK, or take one
   voice out of the call sound, so for now it keeps no one else's voice.
4. **Phone calls: on the Mac yes, on Android not possible.**
   - Mac: an iPhone call taken on the Mac (Continuity) runs through
     FaceTime's call service (`avconferenced`), so Sokki asks to record it
     like a FaceTime call (Robin, 2026-11-25). macOS doesn't tell other
     apps which kind of call it is (tested 2026-11-25: `callservicesd`
     gives call state only to Apple's own apps).
   - A phone call has no chat for Sokki's notice: you tell the other side
     yourself.
   - Android gives no app the call audio (KNOWN_ISSUES X10), so a call
     can't be recorded on the phone. The ways around it (rooting the
     phone, the Mac posing as the phone's Bluetooth headset) were dropped
     (Robin, 2026-11-24). Details: `mobile/README.md`.

Why this is enough for Robin:
- § 201 StGB punishes saving someone's non-public words without their OK.
  It is prosecuted only if that person files a complaint.
- Deleting the file after the meeting doesn't undo the saving. The notice
  is what covers it: someone who stays and talks after a clear notice that
  they are being recorded agrees by staying. Lawyers write this; no court
  has ruled on it.
- So the notice should say "recording", not only "taking notes".
- GDPR applies to work meetings in any case, so people are told even
  though Sokki keeps none of their voice.
- Robin weighs the remaining risk as small against what Sokki is useful
  for.

Open, not covered by this decision:
- On a call through speakers, the mic track also holds the others' voices
  (echo). Keep it only after echo removal (`meeting-core/src/aec.rs`). In a
  room, the microphone hears everyone.
- A meeting with screen keeps the call sound in its `.mp4`.
- Remembered voices (`voice-profiles.json`) store other people's voice
  embeddings: only after the user ticked that the person agrees (GDPR
  Art. 9(2)(a), Art. 7(1): the date is kept), and dropped after a year
  unused. See "Speakers with real names".

## Speakers with real names (board card speaker-names, 2026-11-25)

Goal (Robin): every speaker named in transcripts and summaries.

- **Personen page** (Einstellungen › Personen since 8 Dec 2026; reached
  from "Alle Personen" at the foot of a person's card in a meeting, design
  C): every voice across meetings,
  grouped by voice (`sokki_engine::voices::group`, average-link at the
  voice-profile threshold 0.6, never two speakers of one meeting, never two
  names). On Robin's 46 meetings the user's own voice landed 16 of 17 times
  in one group. A voice heard in one meeting only is named there. Each
  voice: what it said (three lines, each playable), a suggestion (the
  invitee who was in most of its meetings), name, email addresses, consent.
- **In a meeting**: unnamed speakers show what Sokki proposes ("Lena oder
  Jonas?"): the name the same voice has elsewhere, then who was invited
  (`invitees.json`, from the calendar). One click names it; when that
  leaves one unnamed speaker and one invitee, Sokki names that one too
  (`voices::propose`, `left`). Also right after processing, before the
  note is mailed (a 1:1 call is named without a click).
  The chip opens a small card hanging from it, over the note: the
  proposals, "Jemand anderes …" for a name and email addresses, and
  "Benennen" at the bottom right; Enter names, a click outside or Esc
  closes it (Robin chose this, 26 Nov 2026). It hangs under the clicked
  chip's own row when the chips wrap (the night check, 27 Nov 2026, found
  it over the chip).
- **Keeping voices** (in a meeting): naming asks nothing about the voice.
  Once every speaker has a name, Sokki asks once "Künftig von selbst
  erkennen?" with an unticked box per person whose voice it doesn't know
  yet, also the one it named by itself (`voices::voice_offer`). "Merken"
  keeps the ticked voices with their consent date; "Nicht jetzt" or
  "Merken" ends the question for that meeting (`voice_offer_done` file in
  its folder). Robin chose this over a box next to the names (26 Nov 2026).
- **Naming** changes the note (transcript, summary, tasks: generic
  "Speaker N" is replaced everywhere), `speakers.json`, `segments.jsonl`
  and the list. Sent mails and Slack posts stay as they were.
- **Older meetings** (`voices::enrich_meetings`, at start and after a voice
  is learned): every processed meeting gets what a new one gets today. Its
  calendar event is kept (`event.json`, with the guests in
  `invitees.json`); each "Speaker N" a known voice matches is named (the
  processing rule: best voice at or above 0.6, `voices::recognise`); then
  the call app's names; then the last unnamed speaker after the last
  invitee. Each changed meeting's files are copied to
  `backups/speaker-names-<time>/<id>/` first; nobody is mailed again. The
  log line "Older meetings: …" counts what it did. An empty
  `invitees.json` (some were written before 29.11.2026) counts as unknown,
  so the event is looked up again.
- **People** (`voice-profiles.json`): a name, several email addresses
  (invitees are named after the known person with that address), and a
  voice only with consent. Names from the guest list alone keep no voice.
- **Privacy**: voice groups are computed when asked and never stored; a
  voice is kept only with consent; nothing of this leaves the computer or goes
  into "Help improve Sokki". Legal research and sources: side-session notes
  `speaker-names.md`.
- **From the call app** (`meeting/call_speakers.rs`, `meeting_chat::SpeakerWatch`):
  while a call is recorded, Sokki reads who is speaking twice a second:
  Meet's captions (Sokki turns them on once with their own button; each
  line starts with the name, "Ich"/"You" for the user) and Zoom's video
  tile ("Name, …, Active speaker"; Zoom marks nobody while only one person
  is in the call). Spans go to `call_speakers.json`; after processing,
  `voices::names_from_call` gives an unnamed speaker the name that covers
  more than half of its time (at least 3 s), first of all naming steps.
  No voice is kept for these names. Live in a two-person call: not yet
  checked (KNOWN_ISSUES P6).
- **Not yet**: Teams, names said in the meeting, Slack huddle members. See
  KNOWN_ISSUES P6–P8.
- Tests: `cargo test voices` (sokki-engine), `cargo test --lib profiles`
  (diarize), `tests/speakers.spec.ts` (Playwright), and a Sokki Test run
  with made-up voices: `CALENDAR=events.json NAME_SPEAKER="Speaker 2=…"
  KEEP_VOICES=all KEEP_MEETINGS=1 scripts/test-meeting.sh mic.wav system.wav`.

### Someone who was there but said nothing (design A, Robin 2026-12-04)

Someone joins a call unplanned, isn't in the invite and never speaks, so
no speaker chip shows them. "+ Person" at the end of the speaker chips
opens the same kind of card as a speaker's: the meeting's invitees who
aren't in it yet first, then everyone Sokki knows; Enter takes the first
match, a name with no match gets an address field. They show as a dashed
chip with a crossed-out mic; their card holds their addresses, the mail
switch and "Nicht dabei".

- Data: `MeetingRecord.present` (`meeting/present.rs`), not a speaker:
  the transcript, voices and summary stay as they are.
- Note: added to the frontmatter `participants` (search, tags, workflows,
  hooks read `MeetingRecord::people()`); written again after a reprocess.
- Mail: with an address they get the notes like a named speaker
  (`mail::speaker_addresses`). Added after the mail went: "Nachsenden".
- CLI: `sokki meeting add-person ID NAME [EMAIL …]`, `remove-person`.
- Tests: `tests/add-person.spec.ts`, `cargo test participant`
  (meeting-core), `cargo test --lib meeting::store` (src-tauri).
- The other three designs and why they went: `docs/research/meeting-add-person-2026-12.md`.

## Reminder before a calendar meeting

Three minutes before a calendar event with a call link or other people
(1, 3, 5 or 10, `meetings.reminder_lead_s`, set in Settings › Meetings or
on the Workflows page, where the reminder is the first step "Vor dem
Meeting"; Robin 3.12.2026), a compact row shows top right (`meeting/reminder.rs`, page
`src/meeting-prompt/` with `kind=reminder`; Robin's pick 2026-11-29,
canvas page "Sokki heute", boards
[Erinnerung-vor-dem-Meeting](https://claude.ai/artifact/CgS3dPVoeBLAUoJ2Lt1FFF#artboard-Erinnerung-vor-dem-Meeting)
and
[Erinnerung-Einstellungen](https://claude.ai/artifact/CgS3dPVoeBLAUoJ2Lt1FFF#artboard-Erinnerung-Einstellungen);
screenshots of the built window in `docs/assets/meeting-reminder/`): the Sokki mark, the time and title, a gear, and one button.
With a call link the button names the service ("Zoom", "Meet", "Teams") and
joins it: the recording starts first, then the link opens. Without a call
link it says "Record", and the time line says what the event offers instead
of a call: "10:00 · Telefonat" over "Rückruf · +49 171 2345678" (a phone
number in the location, link or notes), "10:00 · Vor Ort" over "Kaffee ·
Café am Markt" (the location), or "10:00 · Kein Link" (nothing);
`meeting_mail::reminder::place`, built 15.12.2026 as version A, Robin's pick
of four still open (`docs/research/reminder-without-link-2026-12.md`). A
recording the reminder starts (button or ⌥M) carries its event: guests and
the event's title from the first second (`event.json`), not "Google Meet,
10:00" until the summary. The button's right half, a screen icon, does the same
and records the screen too ("Meeting with screen"); its hint "Mit Bildschirm
beitreten" shows below it on hover. Once the meeting has begun, the time
says "seit 3 Min. · noch 27 Min." and a thin bar fills. The X (on hover) closes a row; ignoring or
closing records nothing. The gear opens Meetings › Settings at the switch
"Remind me before meetings" (`meetings.reminders_enabled`, on by default).

Where events come from: the Mac's calendar (EventKit, `meeting/calendar.rs`,
one shared store) and Google accounts connected directly
(`meeting/gcal_account.rs`, `meeting_mail::gcal`: scope
`calendar.events.readonly`, a poll every 5 min, tokens in the Keychain;
research in `docs/research/google-calendar-2026-11.md`). An event in both
counts once. `SOKKI_TEST_GCAL=<events.json>` stands in for Google in tests.

Which events: `meeting_mail::reminder::due` (all-day, declined and solo
events without a link are left out). It needs calendar access and never
asks by itself; the switch asks once. Without the calendar nothing changes:
call detection still asks "record this call?" when a call app takes the
microphone. When it does, the rows go; a recording started by "join"
counts as the call's own, so the call's end asks "keep recording?" as usual.

Tests: `cargo test -p meeting-mail reminder`, `tests/meeting-reminder.spec.ts`
(Playwright), and `scripts/test-meeting-reminder.sh` (Sokki Test, headless,
made-up events in `SOKKI_TEST_CALENDAR`; `SOKKI_TEST_REMINDER` clicks).

## Meeting with screen

A meeting can also record its screen: "Meeting with screen" under the arrow
next to Start meeting, or the screen half of the call row's button
(`meeting/prompt.rs`, `src/meeting-prompt/`; it replaced macOS's own dialog,
which could not hold a switch and was German only). The screen is recorded
in full with ScreenCaptureKit (`src-tauri/swift/video_capture.swift`, Rust
side `src-tauri/src/video/`); Sokki's own windows stay out of it. After Stop,
the screen video and the meeting's sound become one `.mp4` in
`~/Movies/Sokki/<date time>/`; the meeting's row shows a screen button that
reveals it in Finder. Deleting the meeting moves that folder to the Trash.

Without Screen Recording permission, macOS is asked and the meeting is
recorded without the screen (from the call window) or not started (from the
Meetings page, which then says how to allow it).

Size (2026-11-27, `docs/research/screen-recording-size-2026-11.md`): the screen
is captured at most 1080 pixels high, at most 2 frames a second, and encoded
once by the hardware HEVC encoder at quality 0.5 (`ENCODING` in
`src-tauri/src/video/mod.rs`), about 0.3 MB a minute where it was 26 MB. The
render copies that video into the `.mp4` unchanged, adds the sound as one
mono AAC track and deletes `screen.mov`.

Tests: `SOKKI_VIDEO_FIXTURES=<dir with screen.mov, mic.flac> cargo test --lib
video::` renders the screen video with sound from sample files.
`WITH_SCREEN=<video> scripts/test-meeting.sh …` records a test meeting with
screen in Sokki Test and checks the `.mp4` (codec, size, frame rate, sound).
The bench: `scripts/screen-eval/`.
`SOKKI_TEST_SCREEN=<video file>` skips capture and copies that file in at Stop.

The Videos page (camera, recording bar, looks) was removed on 2026-11-23
(Robin: "Videos raus, Bildschirm bleibt"); its last state is on branch
`video` (commit 71e0eea6).

## Own notes (Robin's picks, 2026-11-26)

While a meeting records, the reader is two columns: a notes field on the
left (focused, saved as you type) and the live transcript on the right
("1 · Nebeneinander" on the canvas). The notes are kept word for word in
`meetings/<id>/notes.md`, each line with `<!-- t=hh:mm:ss -->`, its time
into the recording (`meeting-core/src/own_notes.rs`, host
`src-tauri/src/meeting/own_notes.rs`). Deleting the audio keeps them.

The live transcript opens at its newest line and follows new lines like a
chat; scrolling up to read stops that, and "Jump to latest" or scrolling
back down resumes it (`followEnd.ts`, Robin 2026-11-27). It asks for its own
meeting's lines (`meeting_live_transcript(id)`), so a page never shows
another meeting's text (`tests/live-tail.spec.ts`).

After the stop, processing hands the lines to the engine
(`sokki_engine::OwnNotes`). With the summary model loaded, a second request
asks what the transcript says about each line (`combine_notes`, at most
three facts per line, plain JSON `{"notes":[{"n":1,"added":[...]}]}`; the
model never writes the lines themselves, code copies them). The note gets
a `## Meine Notizen` / `## My notes` section after its title (top-level
item: the person's line; nested: Sokki's) and `id:` and `own_notes: true`
in its front matter. Without the model the section has the lines alone;
the additions come with the later summary (`summarize_note`). The summary
itself is unchanged, and the section is not part of it (copy, mail).

The reader then shows Notizen | Kombiniert | AI-Zusammenfassung |
Transkript; Kombiniert first when notes were typed, else the summary, and
the last choice is remembered. The toolbar keeps "Transkript kopieren" and
"Zusammenfassung kopieren" (design C: grey filled with icons; "An alle
senden" blue like "Meeting starten").

### The notes space (Notizraum A and Eingang A, Robin 2026-12-02)

Notes without a recording live in the notes space, not in the meeting
list: two worlds of notes, as Robin put it ("2 Parallelwelten von
Notizen"). The meeting list (sidebar "Meetings") shows meetings only, each
with its own "Notizen" tab as before.

- **Door:** the sidebar row "Notizen ⇧⌘N" under "Meetings" (`Sidebar.tsx`).
  A click, or ⇧⌘N anywhere in the window, turns the window into the space
  at once (`App.tsx`, `notesSpaceStore.open`); Sokki's sidebar, list and
  recording bar are hidden, not unmounted, so the way back is instant too:
  "‹ Sokki", esc or ⇧⌘N. Nothing about recordings shows inside the space
  ("wir haben ja die Pille").
- **Source:** a normal folder of `.md` files, also an Obsidian vault
  (`notes_space_dir`; empty: the Obsidian vault opened last from
  `obsidian.json`, else `~/Documents/Notizen`; the choice is then kept).
  "Ändern …" at the bottom of the tree picks another folder. Files stay
  plain Markdown; hidden entries (`.obsidian`, `.git`, `.trash`) are never
  shown or touched (`crates/sokki-vault`).
- **Tree:** folders first, then notes, by name; a closed folder shows how
  many notes it holds. New note (⌘N, named "Unbenannt", "Unbenannt 2" …,
  its title selected), new folder, rename (double click, the menu, or the
  note's title), move (drag onto a folder), delete (to the folder's
  `.trash`, like Obsidian; nothing is erased).
- **Editor:** CodeMirror 6 with live preview (`notes-space/livePreview.ts`):
  headings, bold, italics, strikethrough, code, quotes, bullets and
  checkboxes show formatted; a line shows its Markdown marks only while
  the cursor is on it. A checkbox click toggles `[ ]`/`[x]` in the file.
  Saved 400 ms after the last keystroke, atomically (temp file, rename);
  renames, moves and deletes save first.
- **Links:** `[[Note]]`, `[[Note|text]]`, `[[Folder/Note]]` open on click,
  resolved like Obsidian (same folder first, then the shortest path); a
  link to a missing note makes it next to the current one. `[text](url)`
  opens with ⌘-click.
- **⌘K** inside the space opens the space's own switcher: notes by name
  (a prefix first), then lines that hold every word; ↩ opens the note at
  that line (`sokki_vault::Index::search`).
- **Live:** the folder is polled every 0.7 s (`sokki_vault::Watcher`); what
  changed goes to the window as `notes-space-changed`. The open note takes
  an outside edit in unless the person is typing.
- **Index:** in memory, built from the files when the space opens and kept
  current from the watcher; building it again gives the same index.
- **Old standalone notes:** the first time the space opens, every note
  without a recording ("+ Notiz" until 0.10.1) with text is copied to
  `<title>.md` at the top of the folder, once (`notes_space_imported`). The
  record and its `notes.md` stay. "+ Notiz" and "Aufnahme starten" from a
  note are gone from the window.

Test: `tests/notes-space.spec.ts` (fake app, an invented folder),
`cargo test` in `crates/sokki-vault` (files, index, links, watcher),
`scripts/night/test-notes-space.sh` (Sokki Test off-screen, a made-up
folder in the test app's data folder).

Not yet: new additions after editing the notes of a processed meeting, and
a Markdown copy of a note in the notes folder.

Tests: `cargo test own_notes` (meeting-core, sokki-engine, src-tauri),
`tests/own-notes.spec.ts`, `tests/note-folders.spec.ts`, and in the test
app `OWN_NOTES="15=Apple Pay?|50=ship Thu" TITLE_AFTER=600
scripts/test-meeting.sh mic.wav system.wav` (add `NOTE_FIRST="a|b"` to
start the meeting from a note).

## Who writes the notes, "TL;DR" (design A, Robin 2026-12-03)

- **Every model with its score.** Setup ("Deine Modelle") and Modelle ›
  Sprachmodell list Claude Sonnet 5.5, Claude Opus 5.5 (Claude Code, Claude
  Pro and up), GPT-6 Luna (Codex, ChatGPT Free too), GitHub Copilot (`copilot_cli`,
  via the official Copilot SDK with dynamic account model picker and Auto),
  and Gemma 4 E4B (on the Mac) with the score their notes got on the R16 set
  (`src/components/settings/models/notePaths.tsx`,
  `docs/research/notes-paths-2026-12.md`). A signed-in subscription is
  preselected (Robin, 3.12.2026), else Gemma; picking a cloud model says
  where the transcript goes. Settings also list Qwen 3.5 9B (Ollama, 1,7/5)
  so it's clear it writes worse notes.
- **One click sets it up.** A missing Codex, Claude Code or GitHub Copilot CLI
  is installed with the vendor's own installer and signed in through its own
  browser login (`sokki_engine::cli_install`, command `set_up_llm_cli`); the
  notes switch to the model once signed in. Gemma downloads too, as the
  stand-in at the account's limit.
- **"TL;DR" first.** Every summary starts with one or two sentences
  (`MeetingSummary::tldr`, written last by the model, rendered first), shown
  in a box above the points.
- **The whole prompt** under "Notizen" in Modelle › Sprachmodell
  (`meetings.summary_prompt`), folded, edited in place, also by an AI agent
  (`sokki prompt set summary`); `{{…}}` fields are filled in by Sokki.
  Lengths (short/detailed) were built and dropped the same day (Robin).
- **Which model wrote it.** `MeetingRecord::summary_model`; under the notes
  "Gemma 4 E4B · Note 2,4", and "Neu mit Claude Sonnet 5.5 · 4,9" when a
  signed-in Claude writes better (switches and processes again).

## Correcting a misheard word (card fix-word-in-meeting, 2026-11-30)

Select a word in the summary or the transcript (or right-click it):
"Korrigieren ⌘E" opens a card with the right spelling and three choices:
this meeting (title, summary with tasks and decisions, transcript), other
meetings with the word (on; with their count), and the Wörterbuch (the
word, heard as the wrong form). The summary isn't written again, so its
time marks stay. "Rückgängig ⌘Z" takes it all back. A word the Mac's spell
checker knows ("Kosten") starts with "only this place" and no Wörterbuch.

- Pure text logic: `crates/meeting-core/src/fix_word.rs` (whole words, own
  notes never change). Commands: `src-tauri/src/meeting/fix_word.rs`
  (`meeting_word_places`, `fix_meeting_word`, `undo_fix_meeting_word`).
  UI: `src/components/settings/meetings/FixWord.tsx`.
- Later meetings and dictations: the "heard as" pair is fixed exactly and
  the word swapped by sound after recognition (Parakeet takes no word list).
  Measured: `docs/research/fix-word-in-meeting-2026-11.md`.
- Tests: `cargo test -p meeting-core fix_word`, `tests/fix-word.spec.ts`.

## Workflows (design E2, Robin 2026-12-02)

Sidebar "Workflows", under Coach: what Sokki does by itself after a meeting,
when one starts, after a dictation or on a schedule, as a flow with a switch
per step. Built-in steps (notes by mail, the Slack huddle, the chat notice)
switch the same meeting settings as Settings › Meetings; everything else is
a hook ([HOOKS.md](HOOKS.md), "The Workflows page"): the person's own hooks,
"Aufgaben abarbeiten lassen" (their Claude Code, Codex or GitHub Copilot prepares their own
tasks after each note, sends nothing; they approve under "N prüfen"; its
gear shows and edits the agent's command and prompt, design G, 3.12.)
and "Neuer Workflow" (described in the panel on the right, written and
tested by their agent, switched on by them). Code: `src-tauri/src/commands/workflows.rs`,
`crates/sokki-engine/src/workflows/`, `src/components/settings/workflows/`.
Tests: `tests/workflows.spec.ts` (fake app), the engine's unit tests. Design
and research: `docs/research/workflows-page-2026-12.md`. Website:
sokki.org/workflows.

## Coach (Robin 2026-11-30; only the two pages since 2026-12-08)

A sidebar page "Coach" with two pages the language model writes about the
person (below). Research and measurements: `docs/research/coach-2026-11.md`.

Until 8 Dec 2026 the coach also read every meeting after its note and
marked conversation patterns: "Belege", "Noch zu wenig gesehen", "Du und
eine Person", margin notes in the transcript, "Ältere Meetings auswerten"
and `sokki coach run`. Robin dropped all of it ("In the coach: keep only
who you are, this week. remove the rest."), so no model time goes to it.
Marks written before stay in each meeting's `coach.jsonl` and the index
(`coach_marks`, `coach_runs`; `crates/sokki-index/src/coach.rs`), shown
nowhere; nothing writes new ones.

### Coach: Wer du bist, Diese Woche (2026-12-02; two pages 2026-12-06)

The first entries on the Coach page: two pages the summary's language model
writes about the person as **free HTML**. What they say and how they look
depends only on the prompt (Robin, 2026-12-02: "wie ne freie HTML … Wie der
Agent das befüllt hängt nur vom prompt ab"). Since 8 Dec 2026 they are the
only entries on the page. From the prototype of 3 Dec on Robin's own meetings
(Robin, 6 Dec: "Feels like I got deeply analysed there! Would love to have
that in the product!"); which part went where: docs/research/coach-2026-11.md,
"Two pages".

- **"Wer du bist"** (`Kind::Who`, folder `me`): what lasts. Every 4 weeks
  from the newest 20 meetings: in short, the job guessed with a Holland
  code, Big Five with certainty, PrinciplesYou as an estimate, types for
  fun, thinking and feeling, the usual Gottman pattern, how the person
  listens and argues (OARS, four sides of a message, Thomas-Kilmann),
  Gleichklang (language style matching per person) and chronotype (when
  they ask the most), vocabulary, a closing line
  (`sokki_engine::profile::DEFAULT_PROMPT`).
- **"Diese Woche"** (`Kind::Week`, folder `me-week`): every Monday from
  the last seven days: the week in big numbers against the usual, exactly
  three things to try, Gottman and listening this week, the week's
  moments, psychological safety (Edmondson), a closing line
  (`DEFAULT_WEEK_PROMPT`). No meeting in seven days: no page; tried again
  a day later.
- **When.** Due pages are written one at a time in a queue on their own
  thread (after each meeting's note, and when the Coach page opens), or on
  "Neu schreiben" / `sokki coach profile [--week] --again`. "Wer du bist"
  written before 6 Dec with Sokki's prompt (edition 1) is rewritten once.
  On with `meetings.coach_enabled` (no switch in the app since 8 Dec; the
  page offers "Einschalten" when it's off), the model
  ready, waits while a meeting records, holds the processing turn. A failed
  run is tried again after a day. `coach_profile_auto` off: only on
  "Neu schreiben".
- **Input.** The meetings where the person spoke, newest first, as
  `=== ID · Title · Date ===` and `[MM:SS] ICH: …` / `[MM:SS] Name: …`;
  the oldest are left out when they don't fit the model's context. Plus
  numbers counted on the Mac without a model (`sokki_engine::talk`, over
  up to 2,000 meetings): talk share, questions, words per turn, language
  style matching per named person (Ireland et al. 2011; at least 800 words
  on each side), questions by hour and weekday; "Diese Woche" gets the
  week next to the usual. "Wer du bist" also gets the vocabulary
  (`sokki_engine::vocab`). Fewer than 300 of the person's words: no page.
- **Prompts.** `meetings.coach_profile_prompt` and
  `meetings.coach_week_prompt`; empty means Sokki's own. Both write in the
  language the person mostly speaks in.
- **Settings (2026-12-03, Coach-Weg A).** The gear next to "Neu schreiben"
  opens Einstellungen at the group "Coach" (`CoachGroup.tsx`): it scrolls
  there, the card glows once (`.sk-arrive` in `App.css`: an accent ring
  pulses twice and fades in 1.8 s; with reduced motion only a still ring
  for 2 s) and a bar "Coach › Einstellungen" stays on top until the page
  is left; "Coach" in it goes back to the page open last
  (`settingsFocus.ts`, `open.ts`). The group: "Seiten von selbst
  schreiben" (`coach_profile_auto`),
  the pages' model (`coach_profile_model`, "provider|model"; empty: the
  summary's) and one prompt per page, folded, with who changed it last
  (`…_prompt_by`, `_at_ms`: "dir", or the name `sokki coach prompt
  [--week] --set` records, e.g. Claude) and "Sokkis Prompt
  wiederherstellen". Saving Sokki's text unchanged keeps Sokki's prompt
  (empty setting).
- **Citations.** `<a data-cite="MEETING_ID@MM:SS">verbatim quote</a>`.
  Each is checked against the transcript word for word: kept, moved to
  where the quote really is, or turned into `<span data-unverified>`
  (struck through on the page). The app adds the meeting's title as
  `data-label`. A click opens the meeting at that time.
- **Read more, ask Claude (6 Dec 2026).** A page may link a term to
  Wikipedia or the official site (`<a data-link="https://…">`;
  gottman.com, principlesyou.com) and end a card with chips that open a new
  chat with a question about it (`<a data-ask="claude|chatgpt"
  data-q="…">`; the prompt allows no other people's names, no quotes, no
  company names in it). The frame only asks; Rust opens it
  (`coach_open_link`, `coach_ask`) when the stored page has exactly that
  link or question, the link goes to one of those sites, and nothing else
  opened in the last 2 s. Claude opens in Claude Desktop when it's
  installed (`claude://claude.ai/new?q=`, the question in the box, not
  sent), else claude.ai/new?q=; ChatGPT at chatgpt.com/?q=. Test mode
  logs instead of opening.
- **Free layout, two boundaries** (Robin, 2 Dec 2026; the release manager,
  3 Dec). The model may write a fragment or a whole document with
  `<script>`, `<style>`, SVG, canvas, libraries from cdn.jsdelivr.net,
  cdnjs or unpkg and Google Fonts; nothing is cleaned. The app shows it in
  an `<iframe srcdoc sandbox="allow-scripts">` (no `allow-same-origin`, no
  popups, forms or top navigation; `src/lib/profileHtml.ts`): the page has
  an opaque origin and can't reach Sokki's window, Tauri's IPC (Tauri
  injects itself into the main frame only, and every call needs the
  per-launch invoke key), storage or cookies. Its first element is a
  Content-Security-Policy (`PROFILE_CSP`) that allows no requests, images,
  frames or forms to anywhere, so nothing in the page leaves the Mac; a
  later policy of the model's can only narrow it. The app's own
  `frame-src 'none'` (index.html) stops the frame from navigating. A
  bridge script sends four messages: a citation click, the height, a
  "read more" click and a chip click; the app accepts only those, only
  from that frame, and checks the last two again in Rust. The theme comes
  in as `:root` variables (`--sk-text`, `--sk-accent`, …, fonts, sizes,
  radii) and follows the app live. Attack page:
  `tests/profile-attack.html`, run by `tests/coach-profile.spec.ts`
  (Chromium, WebKit) and `scripts/night/test-profile-sandbox.sh` (the real
  app). What's left: KNOWN_ISSUES CO13.
- **Where.** `<app data>/coach/profiles/me/` and `…/me-week/`,
  `<YYYYMMDD-HHMMSSmmm>.json`, one file per version, never replaced:
  kind, edition, date, model, provider, meeting ids, the HTML, the numbers
  it got and the citation counts.
- **Privacy line.** "Nur für dich, bleibt auf diesem Mac …", or with a
  cloud or CLI model "{{provider}} liest dafür die Transkripte …".
- Code: `crates/sokki-engine/src/profile.rs`, `crates/sokki-engine/src/talk.rs`,
  `crates/sokki-engine/src/vocab.rs`, `crates/sokki-engine/data/`
  (common-word lists), `src-tauri/src/coach.rs` ("the pages"),
  `src-tauri/src/commands/coach.rs` (`coach_profile`,
  `coach_profile_rewrite`, `coach_open_link`, `coach_ask`),
  `src/components/settings/coach/ProfileView.tsx`, `src/lib/profileHtml.ts`.
- Tests: `cargo test -p sokki-engine -- profile talk vocab`,
  `cargo test --lib coach` (src-tauri), `tests/coach-profile.spec.ts` (a
  malicious page among them), `tests/coach-settings.spec.ts`,
  `scripts/test-coach.sh` steps 3 and 4.

## Layout

| Path | What |
|---|---|
| `crates/sokki-engine` | One meeting in, one note out (`process::run`, shared by the Mac app and the Linux service); the meeting lifecycle state machine; language-model settings, status, the built-in model server, Ollama; the hooks runner (`hooks/`, [HOOKS.md](HOOKS.md)) |
| `crates/sokki` | The `sokki` command line on macOS and Linux (CLI.md); on Linux also the host: `sokki daemon` (PipeWire recording, call detection, dictation) and the processing worker. See ARCHITECTURE.md |
| `crates/sokki-api` | The local socket API both hosts serve (requests, replies, events): the specification |
| `crates/sokki-index` | `index.sqlite`: what `sokki search/get/meetings/tasks` read. Derived from the notes, the meeting folders and `history.db`; rebuildable (see "Search index" below) |
| `crates/meeting-core` | Platform-independent pipeline: types, pipeline, acoustic echo filter, text dedup, LLM summary (Ollama / OpenAI-compatible, map-reduce for long meetings), Markdown notes, speaker rename |
| `crates/diarize` | Diarization: Sortformer (default) and sherpa-onnx backends, speaker embeddings, voice profiles |
| `crates/meeting-detect` | Which processes use the mic (Core Audio), meeting-app matching, debounce watcher |
| `crates/meeting-chat` | Posting one line into a meeting's chat and watching it for "stop" (macOS Accessibility); `cargo run --example chat -- dump zoom` prints an app's tree |
| `crates/meeting-e2e` | Headless end-to-end harness: real models on synthetic fixtures, scored against ground truth; examples for real-call evals (`raw_transcript`, `summary_eval`, `diarize_once`; `live_eval`: transcript during the call vs after it, time and word difference) |
| `testdata/generate.py` | Builds the synthetic fixtures (macOS voices + ffmpeg) into `testdata/audio/` (gitignored) |
| `~/sokki-evals/real-calls/` | Real-call eval data (outside the repo, private; `docs/evals.md`): uncorrected transcripts, hand labels (34 misheard words, 37 words that must stay), dictionary |
| `scripts/correction_eval.py` | Scores speech models' transcripts (and, from the removed correction step, correction outputs) against the real-calls labels |
| `src-tauri/src/meeting/` | App side: capture (`mic.rs`, `system_tap.rs`, `flac.rs`), `process.rs`, `store.rs` (meeting index), `detect.rs` |
| `src-tauri/src/commands/meeting.rs` | Tauri commands and the `MeetingChanged` event |
| `src-tauri/src/hooks.rs` | The app's side of hooks: starts the runner, keeps hooks out of a meeting's way, shows a failed hook as a notice |
| `examples/hooks/` | Example hooks (Reminders, the week for gstack's `/retro`, the notes in git), tested on a made-up meeting |
| `src/components/settings/meetings/` | Meetings page |

Data on disk:
- meeting audio + index: `~/Library/Application Support/org.sokki.app/meetings/`
  (`index.json`, then one folder per meeting: the audio, `speakers.json`,
  `timing.json`, `segments.jsonl`, and if any `event.json` (the calendar
  event), `invitees.json`, `items.jsonl`, `coach.jsonl` and `notes.md`)
- voice profiles: `…/org.sokki.app/voice-profiles.json`
- diarization models: `…/org.sokki.app/meeting-models/` (downloaded on first use)
- notes: the folder set on the Meetings page (default `~/Documents/Sokki`)
- hooks: `~/.config/sokki/hooks.toml`; their queue and logs in `…/org.sokki.app/hooks/`
- the search index: `…/org.sokki.app/index.sqlite`; the local API's socket
  `…/org.sokki.app/sokki.sock`; reads through `sokki`: `…/agent-access.log`

## Search index (`crates/sokki-index`, 2026-11-26)

The memory layer's step 1 (`docs/research/memory-layer-2026-11.md`): scripts,
hooks and agents query everything Sokki recorded with keyword search,
filters, stable ids and cited speaker turns. No models; vectors come later,
behind an eval.

- **The note carries its id.** `id: <meeting folder name>` in the
  frontmatter, written by `meeting_core::note::render_note` (notes from
  before 26.11.2026 have none; the index takes the id from the meeting's
  record).
- **One sidecar per meeting, `segments.jsonl`:** one line per paragraph of
  the note's transcript, in order: `start_ms`, `end_ms`, `track` (`mic` =
  the Mac's person, `system` = the call), `speaker_id` (`s1`, `s2`, …,
  stays when the speaker is renamed) and the speaker's name (a rename
  changes it too). No text:
  the note stays the truth, so edits in Obsidian count. Paragraph i of the
  note is line i of the file; after an edit the index pairs them by the
  shown time. Written by `sokki_engine::process::run` into the meeting
  folder (Mac and Linux).
- **Tasks** stay `- [ ] **Owner**: task`; a trailing `<!-- t=mm:ss -->`
  (the own-notes comment style) points at where it was said.
- **`index.sqlite`** (in the app's data folder): `sources` (a meeting, its
  own notes, a dictation), `segments` (every citable piece: one speaker turn,
  one summary bullet, one own-notes line, one hook section line, one
  dictation; with times, speaker, person id, whether the name is confirmed,
  channel), `source_people`, `people`, `dictations` (time, target app, raw
  and cleaned text), `items` (tasks, decisions, hook items, with
  `evidence_ms`, a quote and whether code found it in the transcript).
  Search: FTS5 `unicode61` (accents folded) plus FTS5 `trigram` for parts
  of German compounds, fused by rank (`docs/research/memory-index-recall-2026-11.md`).
- **Up to date by itself.** Each source has a fingerprint (file sizes and
  times, the record's fields): the app indexes a meeting right after its
  note is written (`local_index::sync_meeting`, before the note is
  announced), and after a rename, a new title, a delete or a dictation
  (`local_index::refresh`, in the background); every `sokki` read syncs
  first, so Obsidian edits show up too. `sokki index rebuild` starts over.
- **Deletes.** Every row is keyed by its source. A deleted meeting, or one
  marked `private: true` (in the note's frontmatter or its record), loses
  all its rows in one transaction, with `secure_delete` on (SQLite and
  FTS5's own), and the write-ahead log is checkpointed. The sample meeting
  and the typing journal are never indexed.
- **Who may read it:** anyone on this computer, with `sokki` or plain SQL
  (`sokki sql`, `sqlite3 -readonly "$(sokki db path)"`; stable views in
  CLI.md "SQL"). No setting gates it (Robin, 27.11.2026). Whatever a cloud
  agent reads leaves the computer.
- **Hooks write back** through `sokki note append` (a section in the note)
  and `sokki item add` (a checked quote, kept in `items.jsonl`). CLI.md.
- **Search page in the app** (sidebar "Suchen", ⌘K; design C, 30.11.2026):
  passages from transcripts, own notes and dictations with the turn before
  and after, filters for kind, time and person, and "Verlauf", one topic
  across meetings to its decision. `commands/search.rs` on one cached read
  connection; `sokki_index::passages`. A result opens the transcript at its
  turn with "Ab mm:ss anhören" (`PlayFrom`, reused by sharing). Measurements
  and dropped designs: `docs/research/search-page-2026-11.md`.
- **No "Diktate" in the sidebar** (Robin 30.11.2026: never looked there,
  Search finds dictations). The page stays, unlisted: "Transcribe file"
  (⌘O, a dropped file) opens it to show the file's progress and text, and
  a dictation search result opens it at that dictation, marked. The window
  never reopens on it. History storage is unchanged.
- **Recording retention:** Settings → "Keep recordings for" sets both
  `keep_audio_days` and the dictation retention, which deletes old dictations
  whole (text too). Audio cleanup (`process::apply_retention`) deletes only
  `mic.flac` and `system.flac`; notes, summary and transcript stay. Screen
  videos (`~/Movies/Sokki`) are deleted automatically after
  `meetings.keep_video_days` (default `90`, `0` keeps them forever) via
  `video::apply_retention` at startup and after meeting processing; configurable
  in Settings → Meetings and via `sokki config meetings.keep_video_days`.
  Existing `keep_audio` flags in `meetings/index.json` remain readable for
  backwards compatibility, with no per-meeting toggle in the notes UI.

## Tests

```sh
export PATH="/opt/homebrew/opt/rustup/bin:$HOME/.cargo/bin:$PATH" CMAKE_POLICY_VERSION_MINIMUM=3.5
python3 -I testdata/generate.py                      # once: synthetic fixtures

(cd crates/meeting-core   && CARGO_TARGET_DIR=/tmp/hm-target-core   cargo test)
(cd crates/meeting-detect && CARGO_TARGET_DIR=/tmp/hm-target-detect cargo test)
(cd crates/sokki-engine   && CARGO_TARGET_DIR=/tmp/hm-target-engine cargo test)
(cd crates/sokki-index    && CARGO_TARGET_DIR=/tmp/hm-target-cli    cargo test --features fixtures)   # index: sync, search, deletes, write-back, SQL, macOS sqlite3 during writes
(cd crates/sokki          && CARGO_TARGET_DIR=/tmp/hm-target-cli    cargo test)   # the CLI's JSON, on made-up data
(cd crates/sokki-index    && CARGO_TARGET_DIR=/tmp/hm-target-cli    cargo test --test recall_eval -- --ignored --nocapture)  # recall, needs $SOKKI_EVALS
scripts/test-cli.sh   # the CLI against a test app in headless test mode (build it first, see the script)
scripts/test-meeting-prompt.sh   # "record this call?" asked 4 calls in a row, hidden window, in a test app (see the script)
scripts/test-popup-focus.sh      # a click on a popup or pill leaves the app in front alone; the window after an update
scripts/test-call-end.sh   # a simulated call ends: the recording stops by itself, or "Keep recording" keeps it (see the script)
scripts/test-quit.sh       # quitting with the listener on never crashes; a recording at quit is kept (X25)
scripts/test-exit-race.sh  # the quit crash outside the app: exit() vs _exit() while the speaker model runs
(cd crates/diarize        && CARGO_TARGET_DIR=/tmp/hm-target-diarize cargo test --release)
(cd crates/meeting-e2e    && CARGO_TARGET_DIR=/tmp/hm-target-e2e    cargo test --release -- --nocapture --test-threads=1)

# with live summaries from local Ollama
(cd crates/meeting-e2e && MEETING_LIVE_LLM=1 CARGO_TARGET_DIR=/tmp/hm-target-e2e cargo test --release -- --nocapture --test-threads=1)
(cd crates/meeting-core && MEETING_LIVE_LLM=1 CARGO_TARGET_DIR=/tmp/hm-target-core cargo test --test live_llm -- --nocapture --test-threads=1)
```

The e2e harness needs `~/.cache/sokki/models/parakeet-tdt-0.6b-v3-Q8_0.gguf`
(see `crates/meeting-e2e/src/lib.rs`). It prints, per scenario, word error
rate, speakers found, speaker attribution and leftover echoes, and writes the
notes to `$TMPDIR/hm-e2e-notes/`.

To add a real recording as a test case: put `mic.wav` (and `system.wav`)
as 16 kHz mono WAV plus a `truth.json` (see an existing scenario) into a new
folder under `testdata/audio/`, and add its name to the scenario lists in
`crates/meeting-e2e/tests/pipeline_e2e.rs`.

### Real-call evaluation (transcripts)

```sh
# transcript of a recording (same pipeline as the app)
(cd crates/meeting-e2e && cargo run --release --example raw_transcript -- mic.wav system.wav ~/sokki-evals/real-calls/data/<call>/raw.json)
```

Count only first runs for timing: Ollama reuses cached prompt parts on repeats.

### Transcript during the call

```sh
# one recorded meeting: time after the stop and word difference, today vs live
# (prints numbers only; transcripts go to the out dir, keep it outside the repo)
(cd crates/meeting-e2e && MEETING_ASR_MODEL=<parakeet-ultra-Q8_0.gguf> cargo run --release --example live_eval -- <meeting dir> /tmp/live-eval)
# a simulated call in the test app, in real time, with CPU and memory (NO_LIVE=1 for the A/B)
ffmpeg -i <meeting dir>/mic.flac -ar 16000 -ac 1 /tmp/mic.wav     # likewise system.flac
scripts/test-meeting.sh /tmp/mic.wav /tmp/system.wav
```

## Building and installing

```sh
scripts/build-and-install.sh          # build, then install when no meeting is busy
scripts/build-and-install.sh --no-build
```

The script signs with the code-signing certificate **"Sokki Dev"**
from the login keychain when it exists, so macOS keeps the granted
permissions across installs. Create it once (Keychain Access → Certificate
Assistant → Create a Certificate…; Name "Sokki Dev", Identity Type
"Self-Signed Root", Certificate Type "Code Signing"). Without it, builds are
signed ad hoc and every install asks for all permissions again.

Manual build:

```sh
bun install
bun run tauri build --bundles app --config '{"bundle":{"createUpdaterArtifacts":false}}'
# → src-tauri/target/release/bundle/macos/Sokki.app
```

Needs Xcode Command Line Tools 26.x (Swift for the system-audio tap). With
Command Line Tools only, Apple Intelligence is built as a stub; meeting
summaries use Ollama instead.

## Keeping up with upstream

```sh
git fetch upstream
git merge upstream/main     # or a release tag
```

The meeting code lives mostly in new files, so conflicts should be rare
(expect them in `lib.rs`, `settings.rs`, `tray.rs`, `bindings.ts` and the
translation files).
