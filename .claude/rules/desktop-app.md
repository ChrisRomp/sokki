---
paths:
  - "src-tauri/**"
  - "src/**"
---

# The desktop app (src-tauri, src)

Sokki's macOS and Windows app is Tauri 2.x: a Rust backend and a React/TypeScript frontend. The crates it uses are in ARCHITECTURE.md ("Code map").

## Backend (src-tauri/src/)

- `lib.rs`: entry point, Tauri setup, manager initialization
- `managers/`: `audio.rs` (recording, devices), `model.rs` (downloads), `transcription.rs` (speech-to-text pipeline), `history.rs`
- `audio_toolkit/`: `audio/` (recording sink with VAD, levels, live feed; output devices; WAV I/O), `vad/` (Silero VAD)
- `commands/`: Tauri command handlers
- `cli.rs` (flags), `shortcut.rs` (global shortcuts), `settings.rs`, `notices.rs` (background errors, `.claude/rules/notices.md`), `overlay.rs` (recording overlay), `signal_handle.rs` (`send_transcription_input()`), `utils.rs`
- `meeting/`: the meeting host (`cfg(meetings)`); `local_api.rs`, `local_index.rs`

## Frontend (src/)

- `App.tsx` (onboarding flow); `components/` (`settings/`, `model-selector/`, `onboarding/`, `overlay/`, `update-checker/`, `notices/NoticePanel.tsx`, `shared/`, `ui/`, `icons/`, `footer/`)
- `hooks/useSettings.ts`, `stores/settingsStore.ts` (Zustand), `stores/noticeStore.ts`
- `bindings.ts`: generated Tauri bindings (tauri-specta); `lib/notices.ts`, `lib/types.ts`
- i18n: add a key to `src/i18n/locales/en/translation.json`, use `t('key.path')`; the other locales must have it too (`bun run check:translations`). Guidelines: CONTRIBUTING_TRANSLATIONS.md.

## Core libraries

- `transcribe-cpp`: local speech recognition (Whisper, Parakeet, Moonshine, SenseVoice …; GGML/GGUF) with GPU acceleration; also Silero VAD v6 (CPU, in-process). `earshot`: VAD.
- `sokki-recorder` (`crates/sokki-recorder`): microphone capture, device selection, resampling to 16 kHz, failure detection.
- `rdev`: global shortcuts. `rodio`: feedback sounds.

## Patterns

- Managers (Audio, Model, Transcription) start at launch and live in Tauri state.
- Frontend → backend through Tauri commands; backend → frontend through events.
- Pipeline: audio → VAD → speech model → text → clipboard/paste.
- State: Zustand → Tauri command → Rust state → tauri-plugin-store.
- Single instance: launching again brings the window to front. Remote-control flags (`--toggle-transcription` …) start a second instance that hands its args to the running one (`tauri_plugin_single_instance`) and exits.

## CLI flags

All of Sokki's command lines: CLI.md. Implementation: `cli.rs` (definitions), `main.rs` (parsing), `lib.rs` (applying), `signal_handle.rs` (shared with signal handlers).

| Flag                     | Description                                   |
| ------------------------ | --------------------------------------------- |
| `--toggle-transcription` | Toggle recording on a running instance        |
| `--toggle-post-process`  | Toggle recording with post-processing         |
| `--cancel`               | Cancel the current operation                  |
| `--start-hidden`         | Start without the main window (tray visible)  |
| `--no-tray`              | Start without tray (closing the window quits) |
| `--debug`                | Verbose (Trace) logging                       |

Flags are runtime-only: they never change persisted settings. Debug menu: `Cmd+Shift+D` (macOS), `Ctrl+Shift+D` (Windows/Linux).

## Platform notes

- **macOS:** Metal; Accessibility permission for shortcuts.
- **Windows:** Vulkan, code signing. Implicit Vulkan layers are disabled for Sokki via `VK_LOADER_LAYERS_DISABLE=~implicit~` in `main.rs`; opt out with `SOKKI_KEEP_VULKAN_IMPLICIT_LAYERS=1` or by setting `VK_LOADER_LAYERS_DISABLE` yourself.
- **Linux:** OpenBLAS + Vulkan, limited Wayland support; the overlay uses GTK layer shell (off with `SOKKI_NO_GTK_LAYER_SHELL=1`).
- **Nix:** the package sets `SOKKI_DISABLE_UPDATER=1` (self-update can't work against `/nix/store`).
- Troubleshooting for users: README.md.
