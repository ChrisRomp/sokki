# Configuration

All settings of Sokki live in **one JSON file**:

```
~/Library/Application Support/org.sokki.app/settings_store.json    (Mac)
%APPDATA%\org.sokki.app\settings_store.json                        (Windows)
```

Shape: `{"settings": { …keys below… }}`. Edit it with any tool — the app
watches the file and applies changes within about a second, even while it is
running (shortcut changes, theme and meeting detection are re-applied; every
other setting is read when it is next used). Invalid JSON is ignored until
the file is valid again; a single invalid value falls back to its default
without touching the other settings.

## From the command line

`sokki config KEY VALUE` changes one setting, checked against its type
(`sokki config meetings.auto_start_show_after_s 90`); the app applies it
within a second. `sokki config` lists every setting, `sokki config KEY`
shows one. All commands: [CLI.md](CLI.md).

## For Claude

- Read: `jq .settings "~/Library/Application Support/org.sokki.app/settings_store.json"`
- Change one value, keeping everything else, e.g. the notes folder:

  ```sh
  F="$HOME/Library/Application Support/org.sokki.app/settings_store.json"
  jq --arg d "$HOME/Notes/Meetings" '.settings.meetings.notes_dir = $d' "$F" > "$F.tmp" && mv "$F.tmp" "$F"
  ```

- Write the whole file atomically (temp file + `mv`) so the app never reads
  a half-written file.
- Check the log after a change: `~/Library/Logs/org.sokki.app/sokki.log`
  (Windows: `%LOCALAPPDATA%\org.sokki.app\logs\sokki.log`) shows
  "Applied settings edited outside the app".
- Keys and values must match the tables below; enum values are listed
  exactly as stored.
- "Your data" choices, remembered voices and phone pairing are separate
  files; see "Other files" at the end.

Most useful keys:

| What | Key |
|---|---|
| Notes folder | `meetings.notes_dir` (string path, `null` = `~/Documents/Sokki`; existing installs from before schema 5 keep `~/Documents/Handy Meetings`) |
| Your name in transcripts | `meetings.user_name` |
| Language model | `meetings.llm_provider` (`builtin`, `local`, `anthropic`, `openai`, `openrouter`, `claude_cli`, `codex_cli`, `copilot_cli`, `opencode_cli`), `meetings.llm_model` (local), `meetings.cloud_model`, `meetings.cli_model` |
| More Claude subscriptions | `meetings.cli_claude_config_dirs` (found by itself: `~/.claude`, T3 Code's Claude instances, `CLAUDE_CONFIG_DIR`) |
| Keep audio | `meetings.keep_audio_days` |
| Keep screen videos | `meetings.keep_video_days` (default `90`; `0` = forever) |
| My voice clips from meetings | `meetings.meeting_clips` (`"keep"`, `"days30"`, `"none"`) |
| Remember only my voice | `meetings.only_my_voice` |
| Meeting shortcut | `bindings.meeting.current_binding` (e.g. `"option+m"`) |
| Dictation shortcut | `bindings.transcribe.current_binding` |
| Speech model | `selected_model` |
| Custom words for dictation | `custom_words` |
| Developer mode: Keep what I write | `keep_what_i_write`, `learn_words` |
| Clean up dictations | `dictation_cleanup_enabled` |
| Clean up dictations with Claude or Copilot | `dictation_cleanup_cli`, `dictation_cleanup_cli_provider`, `dictation_cleanup_cli_model` |
| Fix typos as you type (macOS and Windows) | `autocorrect_enabled` |
| Learn words and typos while typing (macOS and Windows) | `autocorrect_add_words` |
| Abbreviations written out while typing (macOS and Windows) | `abbreviations` |
| American or British English while typing (macOS and Windows) | `english_spelling` |
| Typos fixed from now on (macOS and Windows) | `typo_fixes` |


## Meeting settings (`meetings.*`)

| Key | Type | Default | Meaning |
|---|---|---|---|
| `meetings.notes_dir` | `Option<String>` | `null` | Folder the Markdown notes are written to. `None`: ~/Documents/Sokki. |
| `meetings.user_name` | `String` | `"Ich"` | How the user is named in transcripts (the main voice on the microphone). |
| `meetings.diarization_enabled` | `bool` | `true` | Separate speakers within each track. |
| `meetings.glossary` | `Vec<String>` | `[]` | Your dictionary: correctly spelled company names, customers, colleagues, products and jargon, e.g. ["Kelasur", "OVDA", "Claude Code"]. The summary prompt lists them, so the summary spells them right where the transcript has a misheard form ("Cloud Code"). The transcript itself stays as recognised. The dictation `custom_words` are added automatically. Dictation uses these words too: exact "heard as" fixes, and the sound-and-spelling swap for words of 6+ letters. |
| `meetings.summary_enabled` | `bool` | `true` | Write a summary, decisions and action items with a language model. Intel Macs: off until Claude Code, Codex or GitHub Copilot is picked (no built-in model there). |
| `meetings.coach_enabled` | `bool` | `true` | The coach: its two pages about the person, "Wer du bist" (every four weeks) and "Diese Woche" (every Monday), written by the summary's language model from the transcripts. Off: no page is written, not even on "Neu schreiben". Text only; needs `summary_enabled`. (Until 0.2.137 it also marked patterns in every meeting; dropped 8 Dec 2026.) |
| `meetings.coach_profile_prompt` | `String` | `""` | The prompt of the coach's page "Wer du bist" (every four weeks): what the summary's language model writes about the person from their last 20 meetings, as free HTML. Empty: Sokki's own prompt (`sokki_engine::profile::DEFAULT_PROMPT`: short version, job guessed, Big Five, PrinciplesYou, types for fun, Gottman, listening and conflict style, language style matching, hours, vocabulary). The app adds the meetings and the numbers counted on this computer after it. |
| `meetings.coach_profile_prompt_by` | `String` | `""` | Who last changed `coach_profile_prompt`, for the line under it in Einstellungen › Coach: "app" (in Sokki), or the name `sokki coach prompt` gives (`SOKKI_BY`, "Claude" in a Claude Code session, else "Terminal"). Empty: nobody yet. |
| `meetings.coach_profile_prompt_at_ms` | `i64` | `0` | When `coach_profile_prompt` last changed (Unix ms); 0: never. |
| `meetings.tasks_prompt` | `String` | `""` | The prompt of "Aufgaben abarbeiten lassen" (Workflows): a template with `{{ich}} {{titel}} {{zeit}} {{teilnehmer}} {{aufgaben}} {{notiz}}` that Sokki fills in after each meeting. Empty: Sokki's own for the app language (`sokki_engine::workflows::tasks::default_prompt`). Also `sokki prompt set tasks`. |
| `meetings.tasks_prompt_by` | `String` | `""` | Who last changed `tasks_prompt`: "app", or what `sokki prompt set` gives (`SOKKI_BY`, "Claude", "Terminal"). Empty: nobody yet. |
| `meetings.tasks_prompt_at_ms` | `i64` | `0` | When `tasks_prompt` last changed (Unix ms); 0: never. |
| `meetings.tasks_flags_claude` | `String` | `""` | What Claude Code may do in "Aufgaben abarbeiten lassen": its `--tools`, `--permission-mode` and `--allowedTools` flags. Empty: Sokki's, which keep it in the meeting's folder with Sokki's read commands (`meeting_core::cli_llm::default_agent_flags`). |
| `meetings.tasks_flags_codex` | `String` | `""` | The same for Codex: its `--sandbox` and `-c` flags. Empty: Sokki's. |
| `meetings.tasks_flags_copilot` | `String` | `""` | The same for GitHub Copilot CLI (via the Copilot SDK): `--allow-tool` / `--deny-tool` / `--allow-all-tools` permission flags enforced in Sokki's SDK permission handler. Empty: Sokki's. |
| `meetings.coach_week_prompt` | `String` | `""` | The prompt of the coach's page "Diese Woche" (every Monday, from the last seven days). Empty: Sokki's own prompt (`sokki_engine::profile::DEFAULT_WEEK_PROMPT`: the week in numbers against the usual, three things to try, Gottman, listening, the week's moments, psychological safety). |
| `meetings.coach_week_prompt_by` | `String` | `""` | Who last changed `coach_week_prompt` (as `coach_profile_prompt_by`). |
| `meetings.coach_week_prompt_at_ms` | `i64` | `0` | When `coach_week_prompt` last changed (Unix ms); 0: never. |
| `meetings.coach_profile_auto` | `bool` | `true` | Write the coach's pages by themselves ("Wer du bist" every four weeks, "Diese Woche" every Monday). Off: only "Neu schreiben" and `sokki coach profile [--week] --again` write one. |
| `meetings.coach_profile_model` | `String` | `""` | The language model that writes the profile, as "provider\|model" (as the model picker names it: "claude_cli\|sonnet", "local\|qwen3.5:9b", "builtin"). Empty: the summary's. |
| `meetings.summary_prompt` | `String` | `""` | The prompt for meeting notes, all of it (`{{…}}` fields Sokki fills in: language, speakers, dictionary, citations, the reply's shape). Empty: Sokki's own (`meeting_core::summary::DEFAULT_PROMPT`). |
| `meetings.summary_prompt_by` | `String` | `""` | Who last changed `summary_prompt`: "app", or the name `sokki summary prompt` gives (`SOKKI_BY`, "Claude", "Terminal"). |
| `meetings.summary_prompt_at_ms` | `i64` | `0` | When `summary_prompt` last changed (Unix ms); 0: never. |
| `meetings.footer_enabled` | `bool` | `true` | End every summary (note, app, phone, copy) with the Sokki line ("Summarized by AI. Local, free, open source. Dictation app and meeting notetaker: sokki.org"). Only a supporter (`supporter_code`) can turn it off; without a valid code the line stays even when this is false. |
| `meetings.supporter_code` | `String` | `""` | Supporter code: proof of a supporter licence bought for Sokki (from €15), checked offline (`sokki_engine::supporter`). Empty: none. |
| `meetings.llm_provider` | `String` | `"builtin"` | Which language model summarises: "builtin" (Gemma 4 E4B run by llama.cpp inside Sokki, on Apple silicon Macs and Windows PCs), "local" (the server at `llm_base_url`, normally Ollama; nothing leaves the computer either way), or a cloud provider: "anthropic", "openai" or "openrouter". A cloud provider gets the transcript; its API key is the one stored for that provider under `post_process_api_keys`. Or a coding CLI the person already has, signed in to their own subscription: "claude_cli" (Claude Code), "codex_cli" (OpenAI Codex), "copilot_cli" (GitHub Copilot CLI via the Copilot SDK) or "opencode_cli" (OpenCode; no row in the settings window yet). The transcript then goes to that vendor under their account; if the CLI fails, the built-in model takes over and a notice says so (`sokki_engine::llm::run_job`). Summaries, titles and answers use it; when `autocorrect_add_words` is on, word learning can also send the surrounding typed paragraph to a selected cloud or CLI provider. Dictation cleanup uses its own setting (`dictation_cleanup_cli`). |
| `meetings.cloud_model` | `String` | `""` | Model for the cloud provider. Empty: the provider's default (see `meeting::process::default_cloud_model`). |
| `meetings.llm_base_url` | `String` | `"http://localhost:11434"` | Local server: Ollama (`http://localhost:11434`) or any OpenAI-compatible server (a URL ending in `/v1`). |
| `meetings.llm_model` | `String` | `"gemma4:e4b"` | Model on the local server. |
| `meetings.cli_model` | `String` | `""` | Model for a CLI provider: "opus", "sonnet", "haiku" for Claude Code, a model name for Codex or GitHub Copilot (empty: Copilot Fusion (Auto)). Empty: Sokki's default (`sokki_engine::llm::default_cli_model`). |
| `meetings.cli_path` | `String` | `""` | Path of the CLI binary, when Sokki doesn't find it by itself (it looks on PATH, in ~/.local/bin, /opt/homebrew/bin, ~/.claude/local, nvm's folders and more). Empty: found. |
| `meetings.cli_claude_config_dirs` | `Vec<String>` | `[]` | More Claude Code logins (a second subscription): config folders, as in `CLAUDE_CONFIG_DIR`. Sokki finds `~/.claude` and T3 Code's Claude instances by itself; when one login is at its usage limit, the next one writes. Example: `["~/.claude-work"]`. |
| `meetings.keep_audio_days` | `u32` | `0` | Keep the recorded audio for this many days after the note is written. 0 deletes it as soon as processing succeeds, and the audio of older finished meetings too. |
| `meetings.speaker_sample_hours` | `u32` | `48` | When a meeting's sound is deleted after its note, a few seconds of each speaker stay this many hours, so the user can still hear who speaks while naming them. 0 keeps none. Default 48 (Robin, 10 Dec 2026). |
| `meetings.keep_video_days` | `u32` | `90` | Keep screen video recordings for this many days before deleting them automatically. Default: 90. 0 keeps them forever. |
| `meetings.meeting_clips` | `MeetingClips` | `"days30"` | The user's own microphone segments from meetings, kept as sound clips with their text in "Deine Daten" (`voice_data`). They serve only the sharing choices and the hours shown there; nothing recognises a voice from them (10 Dec 2026, a business user's data protection agreement; docs/research/privacy-for-business-2026-12.md). `keep`, `days30` (deleted 30 days after the meeting; the default, Robin 10 Dec 2026) or `none` (none kept; turning it on deletes those already kept). |
| `meetings.only_my_voice` | `bool` | `false` | "Nur meine Stimme merken": Sokki keeps no voiceprint of anyone but the user. Each meeting's `speakers.json` loses the other speakers' embeddings once Sokki has named them, voice profiles keep only the user's voice, and no one else's voice can be remembered. Turning it on deletes what is kept already. Names and addresses stay. |
| `meetings.detection_enabled` | `bool` | `true` | Offer to record when a meeting app starts using the microphone. |
| `meetings.chat_notice` | `ChatNoticeMode` | `"never"` | When Sokki records a detected call (Zoom, Teams, Google Meet in Chrome, Arc, Edge or Brave): one line in the meeting's chat, once per call, from the user's account, that Sokki records, locally, and that "stop" in the chat stops and deletes the recording. `ask`: a row top right on every recorded call offers to post it; `always`: posted without asking; `never` (default, Robin 2026-12-07). Uses Accessibility (`meeting/chat_notice.rs`; Robin's picks 2026-12-06/07, docs/research/chat-notice-2026-12.md). |
| `meetings.chat_notice_text` | `String` | `""` | The line posted into the meeting chat, as the user wrote it. Empty: Sokki's own line in the app's language (`chat_notice::texts`). |
| `meetings.call_names_enabled` | `bool` | `true` | Name the speakers of a recorded call after who the call app shows as speaking: Zoom's active-speaker tile, Google Meet's captions (Sokki turns Meet's captions on for this, visible to the user only). Uses Accessibility (`meeting/call_speakers.rs`). |
| `meetings.mail_notes_auto` | `bool` | `true` | After a meeting, send its notes (summary, decisions, action items; the transcript only as a file, see `mail_transcript`) to everyone invited in the calendar, from the user's own Gmail or Apple Mail and in their name. On by default since 2026-11-25 (older installs: turned on once, unless `mail_notes_auto_set`); the note's "Send to everyone" button works either way. |
| `meetings.mail_notes_auto_set` | `bool` | `false` | The person set the switch above themselves; a later default never changes it. |
| `meetings.mail_transcript` | `bool` | `true` | Attach the meeting's transcript to the notes mail as a text file ("<title> <date> Transkript.txt"), automatic or by the button. On by default since 2026-11-29. Only the transcript, never the user's own notes. |
| `meetings.gmail_address` | `Option<String>` | `null` | The Gmail address notes are sent from, once Gmail is connected (Settings › Meetings › Notes by mail). Shown only; the token is in the Keychain. None: Apple Mail sends. |
| `meetings.gmail_testing` | `bool` | `false` | Offer Google features whose scope Google hasn't reviewed yet, for the project's test users. Gmail passed review on 2026-12-01, Google Calendar on 2026-12-15; both show for everyone, so this changes nothing today (`meeting/gcal_account.rs`, `CALENDAR_VERIFIED`). |
| `meetings.slack_post_huddles` | `bool` | `false` | After a Slack huddle, post the summary (with the Sokki line) into the huddle's thread as the user, with the transcript as a file. Needs "Connect Slack"; connecting turns it on. |
| `meetings.phone_link_enabled` | `bool` | `false` | Accept recordings from the Sokki phone app: direct and end-to-end encrypted from any network, paired by QR code. Pairing state (this computer's key, code, paired phones) is in `phone_link.json` in the app data folder. |
| `meetings.silence_hint_enabled` | `bool` | `true` | While a meeting records: say so when the microphone brings no speech (muted, wrong device) or a detected call brings no sound, once per recording (`meeting/silence.rs`). |
| `meetings.auto_start_enabled` | `bool` | `true` | Start a meeting by itself when the user's own voice talks near the computer and no call app runs; stop it after two minutes without speech. On by default (Robin, 2026-11-26), but it only listens once the user's own voice is known (a voice profile named `user_name`). A one-line card has an Auto-Start switch that turns this off (`meeting/auto.rs`). While it listens, the microphone stays open. |
| `meetings.auto_start_set` | `bool` | `false` | The person set auto start themselves (the card's switch); a later default never changes it. |
| `meetings.auto_start_show_after_s` | `u32` | `60` | Seconds Sokki listens in on a conversation, in memory only, before it shows it as a meeting. A conversation that ends sooner is dropped and nothing is kept. At most 240. |
| `meetings.auto_start_min_talk_s` | `u32` | `120` | A meeting that started by itself is deleted when its conversation lasted less than this many seconds, counted from when Sokki began listening in. |
| `meetings.reminders_enabled` | `bool` | `true` | Before a calendar event with a call link or other people (`reminder_lead_s`): a row with "join" (records and opens the call) or "record" (`meeting/reminder.rs`). On by default, but it only works with the calendar access the person gave (for mail, or with this switch); it never asks by itself. |
| `meetings.reminder_lead_s` | `u32` | `180` | How many seconds before the start the reminder comes: 60, 180, 300 or 600. Default 180 (Robin 2026-12-03: "lass es uns auf 3 min setzen per default"). Set on the Workflows page and in Settings › Meetings. |
| `meetings.google_calendars` | `Vec<String>` | `[]` | Google accounts whose calendar Sokki reads directly (`meeting/gcal_account.rs`; tokens in the Keychain). Empty: none. |
| `meetings.outlook_calendar` | `bool` | `false` | Windows: Sokki reads classic Outlook's calendar (`meeting_mail::outlook`). Off until the person connects it in setup or Settings › Meetings: Windows asks no permission for it, so this switch is that permission. |
| `meetings.own_calendars` | `Vec<String>` | `[]` | Names of the calendars whose events count as the user's own, as the Mac's calendar app shows them. Empty (the default): every calendar except other people's calendars shared into the user's account (`meeting_mail::calendar::own_events`). Reminders and the meeting's guests come only from these. |
| `meetings.internal_domains` | `Vec<String>` | `[]` | Extra email domains treated as `internal` when classifying meeting participants (in addition to non-freemail domains derived from connected mail/calendar accounts). |
| `meetings.domain_tags` | `BTreeMap<String, Vec<String>>` | `{}` | Tags set on whole email domains ("everyone @acme.com is a customer"): domain -> tags. Asked once when a person gets a tag. |
| `meetings.domain_tags_declined` | `Vec<String>` | `[]` | "<domain> <tag>" pairs the user said no to; Sokki doesn't ask again. |

## All other settings

| Key | Type | Default | Meaning |
|---|---|---|---|
| `settings_schema_version` | `u32` | `3` | Internal settings schema marker for one-time migrations. Fresh installs start at the current version; existing stores missing this key are treated as version 0 and migrated forward. |
| `bindings` | `HashMap<String, ShortcutBinding>` | `"(see file)"` | Defaults to empty on partial stores; the load path merges in the default bindings for any missing keys before the settings are used. |
| `shortcut_activation` | `ShortcutActivation` | `"hold_or_toggle"` | Replaces the pre-0.10 `push_to_talk` bool; stores missing this key are migrated from it in `apply_settings_migrations`. |
| `hold_threshold_ms` | `u64` | `300` | Hold-or-toggle only: a press held at least this long is push-to-talk, anything shorter is a tap that locks recording on. |
| `audio_feedback` | `bool` | `false` | Play a sound when dictation starts and stops. |
| `audio_feedback_volume` | `f32` | `1.0` | Volume of those sounds, 0.0–1.0. |
| `sound_theme` | `SoundTheme` | `"marimba"` | `marimba`, `pop` or `custom`. |
| `start_hidden` | `bool` | `false` | Start without showing the settings window. |
| `autostart_enabled` | `bool` | `false` | Start at login (applied when changed in the app; after editing the file, restart once). |
| `update_checks_enabled` | `bool` | `true` | Sokki downloads a new release in the background, offers “Update now” in the footer, and installs it by itself as soon as nothing is recording or processing and its window has been left alone for 10 minutes. Off: update by hand with install.sh. |
| `show_whats_new_on_update` | `bool` | `true` | Show release notes after an update. |
| `whats_new_last_seen_version` | `String` | `"0.10.1"` | The app version whose What's New the user has already seen. Fresh installs default to the current version (nothing is "new" to them). Existing users upgrading from before this key existed are blanked by the migration so they see the current release's notes — see `apply_settings_migrations`. |
| `selected_model` | `String` | `""` | Speech model for dictation and meetings, by id (e.g. `parakeet-tdt-0.6b-v3`) or Hugging Face path; see the Models page. |
| `onboarding_completed` | `bool` | `false` | First-run setup finished. |
| `always_on_microphone` | `bool` | `false` | Keep the microphone open between dictations (faster start, mic indicator stays on). |
| `selected_microphone` | `Option<String>` | `null` | Dictation microphone by name; `null` = system default. Meetings use the system default. |
| `selected_channel` | `Option<u16>` | `null` | Which input channel to use on the selected microphone device. None means "average all channels" (original behavior). |
| `clamshell_microphone` | `Option<String>` | `null` | Microphone to use when the MacBook lid is closed; `null` = automatic. |
| `selected_output_device` | `Option<String>` | `null` | Output device for feedback sounds; `null` = system default. |
| `translate_to_english` | `bool` | `false` | Translate dictation to English (models that support it). |
| `selected_language` | `String` | `"auto"` | Dictation language code (`de`, `en`, …) or `auto`. |
| `spoken_languages` | `Vec<String>` | `[]` | Every language the person dictates in (codes, e.g. ["en", "zh"]), picked during onboarding. Empty until then. |
| `overlay_position` | `OverlayPosition` | `"bottom"` | Dictation overlay position: `top` or `bottom`. |
| `debug_mode` | `bool` | `false` | Show the debug page and extra logging. |
| `log_level` | `LogLevel` | `"debug"` | `trace`, `debug`, `info`, `warn` or `error`. |
| `custom_words` | `Vec<String>` | `["Sokki"]` | Words to prefer in dictation (names, jargon), e.g. `["Kelasur"]`. Starts with `Sokki`. |
| `keep_what_i_write` | `bool` | `true` | Developer mode, "Keep what I write": saves the text the user sends or leaves in any app, with the app and the time, in `<app data>/typing_log/` on this computer only (`sokki-journal`). Never password fields, secure input, terminals or password managers. On by default on the Mac since schema 9 (Robin, 2026-11-26: the data stays on the Mac, and word learning and autocorrect learn from it); off by default on Windows until Robin decides (office PCs). |
| `journal_excluded_apps` | `Vec<String>` | `[]` | Apps "Keep what I write" never reads, as bundle ids, on top of the built-in list (password managers, terminals). E.g. ["com.apple.mail"]. |
| `learn_words` | `bool` | `true` | Learn names and terms from what "Keep what I write" keeps: once a day while the Mac is idle, a local language model checks each new word and Sokki speaks it to itself to hear how the speech model writes it (`learn_words.rs`). Does nothing while the journal is off. On by default (schema 11, Robin, 2026-11-26). |
| `vocabulary_learned` | `Vec<String>` | `[]` | Words learned from the user's writing (Vocabulary › Learned from your writing). They reach dictation and meeting summaries like the Vocabulary list. |
| `vocabulary_heard_as` | `Vec<HeardAs>` | `[]` | How the speech model writes a word, e.g. `{"heard": "Fassel", "word": "Vercel", "source": "hear_test"}` (`source`: `hear_test` or `correction`). Dictations get these fixed exactly. |
| `vocabulary_rejected` | `Vec<String>` | `[]` | Learned words and "heard as" forms the user removed, lowercase: never learned again. |
| `learn_words_last_run` | `u64` | `0` | When word learning last ran, ms since 1970. |
| `model_unload_timeout` | `ModelUnloadTimeout` | `"min5"` | Unload the model after inactivity: `never`, `immediately`, `min2`, `min5`, `min10`, `min15`, `hour1`. |
| `word_correction_threshold` | `f64` | `0.18` | How close a transcribed word must be to a custom word to be replaced (0–1; lower = stricter). |
| `history_limit` | `usize` | `5` | Dictations kept in History. |
| `recording_retention_period` | `RecordingRetentionPeriod` | `"preserve_limit"` | Dictation audio kept: `never`, `preserve_limit`, `days3`, `weeks2`, `months3`. |
| `paste_method` | `PasteMethod` | `"ctrl_v"` | How dictation is inserted: `ctrl_v` (Cmd+V on macOS), `direct`, `none`, `shift_insert`, `ctrl_shift_v`, `external_script`. |
| `clipboard_handling` | `ClipboardHandling` | `"dont_modify"` | `dont_modify` restores the clipboard after pasting; `copy_to_clipboard` leaves the text there. |
| `auto_submit` | `bool` | `false` | Press a key after pasting (e.g. send a chat message). |
| `auto_submit_key` | `AutoSubmitKey` | `"enter"` | `enter`, `ctrl_enter` or `cmd_enter`. |
| `post_process_enabled` | `bool` | `false` | AI cleanup of dictation (second shortcut). |
| `post_process_provider_id` | `String` | `"openai"` | Cleanup provider id: `openai`, `anthropic`, `groq`, `openrouter`, `cerebras`, `zai`, `apple_intelligence`, `bedrock_mantle`, `custom`. |
| `post_process_providers` | `Vec<PostProcessProvider>` | `"(see file)"` | Provider definitions (base URLs); `custom` can point at Ollama (`http://localhost:11434/v1`). |
| `post_process_api_keys` | `SecretMap` | `{"apple_intelligence": "", "groq": "", "cerebras": "", "o…` | API key per provider id. Secret: don't paste keys into chats. |
| `post_process_models` | `HashMap<String, String>` | `{"openrouter": "", "groq": "", "apple_intelligence": "App…` | Model per provider id. |
| `post_process_prompts` | `Vec<LLMPrompt>` | `"(see file)"` | Cleanup prompts (`id`, `name`, `prompt` with `${output}`). |
| `post_process_selected_prompt_id` | `Option<String>` | `null` | Id of the prompt in use. |
| `mute_while_recording` | `bool` | `false` | Mute system output while dictating (never during meeting recording). |
| `append_trailing_space` | `bool` | `false` | Add a space after pasted dictation. |
| `app_language` | `String` | `"en-GB"` | Interface language, e.g. `de`, `en-GB`. |
| `theme` | `Theme` | `"system"` | `system`, `light` or `dark`. |
| `experimental_enabled` | `bool` | `false` | Show experimental features. |
| `lazy_stream_close` | `bool` | `false` | Keep the live stream open briefly after dictation (faster consecutive dictations). |
| `airpods_mode` | `bool` | `false` | Experimental, macOS only: move a Bluetooth headset (AirPods) to this Mac while recording, so its microphone does not return silence while another Apple device is playing through it. |
| `keyboard_implementation` | `KeyboardImplementation` | `"native_keys"` | Shortcut backend: `tauri`, `native_keys` or `none` (restart after editing). |
| `show_tray_icon` | `bool` | `true` | Show the menu bar icon (needed for the meeting status). |
| `paste_delay_ms` | `u64` | `60` | Wait before pasting, ms. |
| `paste_delay_after_ms` | `u64` | `60` | Wait after pasting before restoring the clipboard, ms. |
| `reliable_paste` | `bool` | `false` | Windows, debug-gated ("beta"): receipt-sequenced paste, restoring the clipboard only after the target app reads the transcript instead of after a fixed delay. See `paste_tx`. Always on for macOS since 2026-12-10, whatever this says. |
| `writing_beta` | `bool` | `false` | Beta, macOS: writing mode (`writing.rs`). The post-processing key (⌥⇧Space) records an instruction ("reply that Friday works"); Sokki reads the app in front (selection, field, the window's text), finds passages in the meetings and pastes what a language model writes. Off by default; `sokki config writing_beta true` turns it on (docs/research/scribe-mode-2026-12.md). |
| `writing_beta_claude` | `bool` | `false` | Writing mode with Claude Code or GitHub Copilot (following `dictation_cleanup_cli_provider`) instead of the built-in model: the instruction, the window's text and the passages go to Anthropic or GitHub. |
| `typing_tool` | `TypingTool` | `"auto"` | Linux only. |
| `external_script_path` | `Option<String>` | `null` | Script for `paste_method = external_script`. |
| `filler_word_removal_enabled` | `bool` | `true` | Remove ähm/um from dictation. |
| `dictation_cleanup_enabled` | `bool` | `true` | Clean up each dictation with the built-in cleanup model before it is pasted (`dictation_cleanup`): fillers, repetitions and self-corrections out, misheard words and grammar fixed, paragraphs and lists in. Only while the model is downloaded; without it (8 GB Macs, or before the download) dictations are pasted as transcribed. On by default since 26.11.2026 (Robin: "Cleanup standardmäßig an"). |
| `dictation_cleanup_cli` | `bool` | `false` | Clean up dictations with the person's own Claude Code or GitHub Copilot CLI instead of the built-in model, when Sokki finds it (`meetings.cli_path`, else where it looks). The dictation's text then goes to Anthropic or GitHub under their account. If the CLI fails, the built-in model takes over for that dictation. |
| `dictation_cleanup_cli_model` | `string` | `""` | Model for CLI dictation cleanup: for Claude `sonnet`, `haiku`, or `opus` (empty: Sonnet); for GitHub Copilot any model ID from `models.list` (empty: Copilot default). |
| `dictation_cleanup_cli_provider` | `String` | `""` | Which CLI provider cleans dictations when `dictation_cleanup_cli` is on: `"claude_cli"`, `"copilot_cli"`, or `""` (auto: prefers Copilot if `meetings.llm_provider` is `copilot_cli`, else Claude Code, else Copilot). |
| `autocorrect_enabled` | `bool` | `true` | Fix typos as you type, in the apps where macOS doesn't (Chrome, Slack, Claude …), with the phone keyboard's model (`autocorrect`). Backspace right after a fix undoes it. Never in Apple's apps, terminals, code editors, password managers or password fields. macOS and Windows (on Windows in every app but Office's, which fix typos on their own). On by default since schema 13 (Robin, 2.12.2026: "Wir sind weit genug um autocorrect und auch das Feature zum Wörter lernen per default bei allen Nutzern an zu haben"); off by default before. Each fix, undo and skipped fix is listed in `autocorrect_fixes.jsonl` in the app data folder (typed word and fix only, stays on this computer). |
| `autocorrect_add_words` | `bool` | `true` | Learns words and typos while typing (word_judge.rs). A word typed key by key that the system's spell checker doesn't know and autocorrect leaves waits with its paragraph; when the user pauses, the language model set for meetings (`meetings.llm_provider`; Claude Code, Codex, GitHub Copilot or a cloud model only: the built-in Gemma changed too many real words) judges it once: a typo becomes a typo fix (`typo_fixes`), a new word goes into the Wörterbuch, unsure does nothing. Nothing shows while typing (until 0.2.81 a pill asked); the Wörterbuch page lists what was learned, with Undo. Words the paired phone's keyboard left go the same way. On the Mac, Wörterbuch words are also taught to its spell checker, so no app underlines them. macOS and Windows. On by default since schema 13, with autocorrect (Robin, 2.12.2026: new words also help dictation, which knows the Wörterbuch). Without Claude Code, Codex, GitHub Copilot or a cloud model nothing is judged, so it only learns for people who have one. |
| `abbreviations` | `Abbreviation[]` | `[]` | The user's abbreviations, each `{"short": "eig", "long": "eigentlich"}`: typed key by key and ended like a word, a short form is written out wherever autocorrect works (not in Apple's own apps). Backspace right after brings the short form back once. Set on the Wörterbuch page (also from macOS text replacements) or from the dictionary pill. macOS and Windows (never in Office apps on Windows). |
| `english_spelling` | `"american" \| "british" \| "both" \| null` | `null` | How Sokki writes English words while typing: `american` rewrites British spellings ("optimise" → "optimize"), `british` the other way, `both` leaves them. Only pairs from `src-tauri/data/english_spellings.tsv` (no German word in them). `null` until the user picks: on the dictionary pill after typing a word both ways, or on the Wörterbuch page. Backspace right after keeps the typed word once. macOS and Windows (never in Office apps on Windows). |
| `typo_fixes` | `TypoFix[]` | `[]` | Typos Sokki fixes from now on, each `{"typed": "definately", "fix": "definitely"}`, written out like an abbreviation. Set from the dictionary pill (the known word) or the Wörterbuch page ("Typos you repeat"). macOS and Windows (never in Office apps on Windows). |
| `custom_filler_words` | `Option<Vec<String>>` | `null` | Your own filler words; `null` = built-in list. |
| `chinese_script` | `ChineseScript` | `"simplified"` | Fresh installs default from the OS locale; existing stores are migrated in `apply_settings_migrations`. |
| `transcribe_accelerator` | `TranscribeAcceleratorSetting` | `"auto"` | `auto`, `cpu` or `gpu`. |
| `transcribe_gpu_device` | `Option<String>` | `null` | GPU by key; `null` = automatic. |
| `extra_recording_buffer_ms` | `u64` | `0` | Keep recording this long after releasing the dictation key. |
| `vad_enabled` | `bool` | `true` | Cut silence from dictation before transcribing. |
| `vad_backend` | `VadBackend` | `"silero"` | Experimental detector implementation. Silero remains the stable default. |
| `long_form_chunking` | `bool` | `true` | Decode long audio in chunks cut at pauses: a dictation while it is recorded (chunks of about 15 s, so the stop only waits for the last one), a file only for models whose accuracy degrades on long audio. Independent of `vad_enabled`, which only decides whether silence is dropped from recordings. |
| `language_detection` | `LanguageDetectionMode` | `"when_needed"` | `when_needed` or `always`. |
| `language_detection_window_secs` | `u32` | `5` | Seconds of speech the language detector hears (debug). Read through [`AppSettings::language_detection_window_samples`], which clamps it. |
| `overlay_style` | `OverlayStyle` | `"live"` | Which recording overlay to show: None / Minimal / Live. Streaming mode is not gated on this — that follows model capability. Migrated from the old `overlay_position` (position `none` → style `None`). |
| `notes_space_dir` | `String?` | `null` | The notes space's folder ("Notizen ⇧⌘N"): any folder of Markdown files, also an Obsidian vault. Empty: the Obsidian vault opened last, else ~/Documents/Notizen (`notes_space::default_root`). |
| `notes_space_imported` | `String[]` | `[]` | Standalone notes ("+ Notiz", before 0.10.2) already copied into the notes space as Markdown files, by id. Each is copied once. |

## Shortcut bindings (`bindings.<id>.current_binding`)

| id | Default | What |
|---|---|---|
| `cancel` | `escape` | Cancels the current recording. |
| `meeting` | `option+m` | Starts or stops recording a meeting (microphone and system audio as two tracks). |
| `transcribe` | `option+space` | Converts your speech into text. |
| `transcribe_with_post_process` | `option+shift+space` | Converts your speech into text and applies AI post-processing. |

## Other files

These sit in the same folder but are not part of `settings_store.json`.

| File | What | Editing |
|---|---|---|
| `voice-data/config.json` | "Your data": `errors` (Send error reports), `improve` (Share usage; was Help improve Sokki), `texts` (Share my texts: text only, never audio), `dictation_audio` (Share the sound of my dictations: dictations' audio as Opus with their text, never meetings'), and the retired `buyers` (Ask me when there's a buyer) and `support` (Share all my recordings, audio), each `true`/`false`. Read each time it is used, so an edit applies on the next use. | These are the user's consent to share data: change them only when the user asks for exactly that. Leave every other field (`install_id`, counters, dates) alone. |
| `voice-profiles.json` | People: `profiles[].name`, their `emails` (calendar invitees get named by address), and only with the person's consent (`consent_at`) their voice `embeddings`, dropped a year after `last_heard`. Read when a meeting is processed and by the Sprecher page. | Adding or fixing `emails` by hand is fine. Removing a profile forgets that person. Embeddings come only from the app. |
| `phone_link.json` | This computer's key, the pairing code and paired phones. | Don't edit; pair and remove phones in the app. |
| `history.db` | Dictation history (SQLite). | Read only. |
| `meetings/` | `index.json` (every meeting) and each meeting's audio. | Read only; delete meetings in the app. |
| `~/Movies/Sokki/<date time>/` | A meeting's screen video: `screen.mov`, copies of the audio tracks, the finished `<date time>.mp4` and `video.json`. Outside the app data folder. | Read only; deleting the meeting in the app moves it to the Trash. |

Generated by `scripts/gen_config_docs.py`; regenerate after changing settings.rs.
