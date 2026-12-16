# Sokki on Windows: build and test without a Windows PC

Status (11 Dec 2026): branch `claude-r/windows-port`. Stage 1 (dictation)
and stage 2 (meetings, Robin 10 Dec: "Meetings sollen auch rein in die
Windows app") are built; the whole runner test passed on 11 Dec (run
48746525855: setup, dictation, autocorrect in Notepad, Edge and Chrome,
meetings M1–M8, the Windows unit tests). Not checked on a runner: that a
call's sound lands in the note (KNOWN_ISSUES W21).
What is too slow on a machine gets switched off (see "Machine check").
Background, speed numbers and effort: `docs/research/windows-2026-12.md`,
`docs/research/windows-support-2026-12.md`, `docs/research/windows-meetings-2026-12.md`.

## What the Windows build has

| | Windows today |
|---|---|
| Dictation (shortcut, pill, paste) | inherited from Handy |
| Speech models (Parakeet, Whisper, Cohere Transcribe 2, …) | transcribe.cpp, CPU and Vulkan |
| File transcription (`--transcribe-file`) | yes |
| Meetings: recording | yes: the microphone, and what the PC plays through WASAPI loopback of the default output (`sokki_recorder::loopback`, `meeting/system_tap.rs`) |
| Call detection | yes: the microphone's consent store in the registry, the list behind the taskbar's microphone icon (`crates/meeting-detect/src/windows.rs`); Teams, Zoom, Webex, browsers … |
| Meeting processing (speakers, transcript, note, people, coach) | yes, the same engine as on the Mac |
| Summaries | the built-in model (llama.cpp's own Windows CPU build of `llama-server`, Gemma 4 E4B) or Claude Code (Sokki finds the native installer's `claude.exe`, winget and npm, installs it with Anthropic's PowerShell installer and signs in through its own login); GitHub Copilot CLI (`copilot_cli`, found on PATH / winget / npm, installed via winget (`GitHub.Copilot`) when missing and signed in through `copilot login`), Codex and OpenCode when installed (no documented Windows install command for Codex/OpenCode, so Sokki doesn't install them) |
| Calendar, mailing the notes | classic Outlook on the PC (calendar, accounts, sending; one switch in settings or setup, `meeting-mail/src/outlook.rs`), and Google Calendar and Gmail when the build has Sokki's Google sign-in (the OAuth client is read at build time). Not the new Outlook: it has no object model, only Microsoft Graph (docs/research/windows-outlook-2026-12.md) |
| Notifications | Windows toasts, under the app id `org.sokki.app` that the installer gives its Start-menu shortcut |
| Keeping the PC awake while recording | power requests (`powercfg /requests` lists Sokki) |
| Recording shown | the recording pill, and the tray icon's tooltip "Sokki 🔴 m:ss" (Windows shows no text next to tray icons) |
| Sign-in secrets (Google) | Windows Credential Manager (`secrets.rs`), on the Mac the Keychain |
| Search, notes space | yes, with meetings |
| Workflows, the `sokki` command, MCP for AI apps | yes (10 Dec): the app ships `resources\bin\sokki.exe` and puts that folder on the user's `PATH` (`cli_path.rs`); the command reaches the app over an AF_UNIX socket in `%APPDATA%\org.sokki.app` (`uds_windows`); hooks run in Git for Windows' `sh.exe` (`cmd.exe /C` without Git); `sokki mcp connect` writes Claude Desktop's file and its MSIX copy. While a meeting records, a running hook is paused: every thread of its process tree is suspended (Windows has no SIGSTOP) |
| Speakers' names from the call app's window, the chat notice | no: read and written through macOS Accessibility (`meeting-chat`); their settings rows are hidden on Windows |
| Screen recording ("Meeting with screen") | yes (10 Dec): the main screen through GDI a few times a second, with the pointer, encoded once by Media Foundation's H.264 encoder; after the stop the render copies the picture and mixes the meeting's tracks into AAC, as on the Mac (`video/windows.rs`). Into the Videos folder's `Sokki`. Always the main screen: Windows has no system picker like macOS 14's, where the Mac asks for a window, app or display. When the meeting's audio is deleted, the video loses its sound, and a deleted meeting's videos go to the Recycle Bin, as on the Mac. No permission to ask for. Windows N editions and Windows Server lack Media Foundation: there the meeting records without the screen and says why |
| Autocorrect | yes (10 Dec): the same engine reads the focused field through UI Automation (`sokki-autocorrect/src/windows.rs`) and types the fix with `SendInput`; Sokki's own keys carry a marker the keyboard hook doesn't count. While a word is swapped, the hook holds the keys typed meanwhile and sends them on after it, as on the Mac (`sokki-keys/src/hold.rs`). Not in Word, Outlook, PowerPoint, Excel or OneNote (they fix typos themselves), terminals, code editors or password managers |
| "Keep what I write" (Developer mode) | yes (10 Dec), through UI Automation (`sokki-journal/src/windows.rs`); off by default on Windows, on by default on the Mac |
| Spelling check when fixing a word | yes: Windows' own spell checker (`ISpellChecker`, the system languages), where the Mac uses NSSpellChecker |
| Setup | "what for": dictation, meetings, autocorrect and workflows; texts say "PC" where the Mac's say "Mac" (`src/i18n/windows.ts`) |

`cfg(meetings)` (set in `src-tauri/build.rs` for macOS and Windows) gates
everything meeting-related in the app; what only a Mac has stays
`target_os = "macos"`. Swift bridges (calendar, system-audio tap) have Rust
versions or stubs elsewhere (`meeting/calendar.rs`, `meeting/system_tap.rs`).

## How to test

1. **On the Mac, headless (every change):** `tests/windows.spec.ts` opens
   the frontend with the fake app as Windows (`open(page, { os: "windows" })`
   in `tests/fake-app.ts`) and screenshots it to `test-results/windows/`.
   Catches UI that assumes macOS (Mac key glyphs, "Mac" in texts, features
   that don't exist there).
2. **Real Windows, in the cloud (each milestone):** a GitHub Actions
   `windows-latest` runner builds the app and the NSIS installer, makes a
   made-up recording with Windows' own speech synthesis, transcribes it with
   `sokki.exe --transcribe-file` (Parakeet Ultra) and checks the words,
   starts the app and photographs the screen, and installs the installer
   silently. Then `scripts/windows/e2e.ps1` uses it as a person would:
   setup in English and German Windows, a dictation pasted into Notepad
   and read back, `--list-models` in a console window, and checks focus,
   tray errors and the machine class. `scripts/windows/e2e-meetings.ps1`
   then tests meetings: a test meeting summarised by Claude Code (a
   stand-in, `scripts/fake-llm-cli`, where npm puts `claude.cmd`) and by the
   built-in model, `--start-meeting`/`--stop-meeting` with the call played
   through a virtual sound card (VB-CABLE, so loopback records real
   sound), call detection from a made-up Zoom entry in the consent store,
   keep-awake, a toast in the Action Center, the Credential Manager, the
   `sokki` command, MCP and a workflow in Git Bash (M6), and the
   meetings page. Workflow: `scripts/windows/windows-app.yml`, run by `scripts/windows/push-probe.sh` (ask the release manager first: Actions minutes) in the private
   repo `feynnon/sokki-windows-probe`: it pushes a history-free tree
   snapshot of the branch (other workflows removed) on its `windows-port`
   branch. Results (transcript, screenshot, log, installer) are the run's
   artifacts: `gh run download <id> -R feynnon/sokki-windows-probe`.
   - Cost: private-repo Windows minutes count double against the free
     quota, then $0.010 per minute (docs.github.com, actions runner
     pricing). A cold build takes ~50 min, a cached one less.
3. **Clicking through by hand:** a Windows 11 ARM VM (UTM) needs 64 GB of
   disk (100 GB free recommended); the Mac had 31 GB free on 10 Dec, so not
   now. A rented cloud Windows VM with Remote Desktop is the alternative,
   only when someone must click.
4. **Speed:** only on real x86 hardware (a used ESPRIMO P558, see the
   research note). The runner's numbers are for scaling only.

## Releasing the Windows installer

Since 0.2.153 the release installer is built in the public repo
feynnon/sokki: `.github/workflows/windows-release.yml` runs when the release
tag `v<version>` appears (finish-release.sh creates it with the GitHub
release) or when started by hand (`gh workflow run windows-release.yml -R
feynnon/sokki -f tag=v<version>`). Standard `windows-latest` runner, free in a
public repo; no push or pull-request trigger, so a fork's pull request never
sees the repository secrets `SOKKI_GOOGLE_CLIENT_ID/SECRET` (Sokki's Google
sign-in, KNOWN_ISSUES W13). It builds the installer with the release profile
and Sokki's brand config, installs it silently, transcribes a made-up
recording (Windows speech synthesis) and leaves the installer as the run's
artifact `installer`.

`scripts/windows/build-release.sh <version> [OUT]` (started by the release
chain when the release begins) waits for that tag's run, downloads the
installer, signs it for the updater on the Mac (`~/.config/sokki/updater.key`,
never on GitHub) and writes `windows-x86_64.json`; the chain then adds it to
the release and its `latest.json`. `--run <id>` takes a run started by hand.
Because the tag comes after the Mac build, the Windows installer reaches the
release about an hour after the Mac files; until then
`releases/latest/download/Sokki-x64-setup.exe` answers 404. The website's
Windows buttons go to `sokki.org/download/windows` instead
(`website-counter`): it links the newest release that has the installer.

The release run has no end-to-end test: that needs the made-up dictations of
the eval set `windows-probe`, which never go into the repo. Before a release
that changes Windows behaviour, run the whole test in the private probe repo
(`scripts/windows/push-probe.sh`, or `build-release.sh <version> --probe` to
also take its installer). It costs Actions minutes: ask the release manager
first.

Checked 10 Dec 2026 with a test version 0.2.999 in the probe repo (run
48585748143, 47 min): `Sokki_0.2.999_x64-setup.exe`, end-to-end PASSED, the
signature verifies against the updater key in `brands/sokki/tauri.conf.json`.
The installer has no Authenticode signature yet, so SmartScreen warns on
first start.

## Machine check

Built (10 Dec 2026) for the speech model: `machine_profile`
(`src-tauri/src/machine_profile.rs`) reports chip, memory, threads and graphics
cards; `src/lib/models/machine.ts` classes the computer strong, standard or
light, and setup recommends Cohere Transcribe 2 on strong computers and
Parakeet elsewhere, with the other one as the second card. The rule and its
numbers: `docs/research/machine-model-choice-2026-12.md`.

Still planned: decide per machine, not per OS, what else runs locally: measure once at setup
(a few seconds of the speech model on a short clip, the computer's memory
and GPU), keep measuring in real use (llama-server's tokens/s, transcription
time per minute of audio), and switch off or suggest another route for what
would be too slow. Thresholds come from our measurements
(`docs/research/windows-support-2026-12.md`,
`docs/research/dictation-cancel-and-speed-2026-12.md`), not guesses.
