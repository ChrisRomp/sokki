<!-- Demo video (40 s): built in video/, plays on sokki.org (docs/demo-video.md).
     GitHub plays only uploads that sit in saved GitHub content, so the README
     links the poster to the site. -->
<p align="center">
  <a href="https://sokki.org/#demo"><img src="docs/assets/demo-poster.jpg" alt="Sokki demo video, 40 seconds: dictation, meeting notes, autocorrect and vocabulary, your data" width="100%"></a>
</p>

<h3 align="center">Everything you say or type.<br>Local, free, open source. For Mac and Windows.</h3>

<p align="center">Dictation, meeting notes and autocorrect.</p>

<p align="center">
  <a href="https://github.com/feynnon/sokki/releases/latest/download/Sokki-arm64.zip"><img src="docs/assets/download-mac.svg" alt="Download for Mac" width="280"></a>
  <a href="https://sokki.org/download/windows"><img src="docs/assets/download-windows.svg" alt="Download for Windows" width="300"></a>
</p>

<p align="center"><sub>Mac: about 50 MB · Apple silicon or Intel · macOS 14.2 or later · No account<br>Windows: about 50 MB · Windows 11 or 10, 64-bit (Intel or AMD) · No account</sub></p>

<p align="center"><sub>Built on <a href="https://github.com/cjpais/Handy">Handy</a> by CJ Pais. <b>Sokki</b> (速記) is Japanese for shorthand. <a href="https://sokki.org">sokki.org</a></sub></p>

---

**Why Sokki exists.** Superwhisper puts Parakeet, a free open model, behind its $8.49-a-month Pro plan, though it runs on your own Mac. Local models should cost nothing. So I built Sokki: dictation, meeting notes and autocorrect in one app, free and open source for good. – Robin

**Sokki at a glance.** Free, no paid tier: every feature works without paying. Sokki asks for voluntary support ([sokki.org/sponsor](https://sokki.org/sponsor/), from €15); supporters can switch off the line naming Sokki under each summary, and Sokki stops asking. MIT, with the autocorrect under GPL-3.0. macOS 14.2+ on Apple silicon or Intel (on Intel, summaries through your Claude Code, Codex or GitHub Copilot); Windows 10 or 11, 64-bit (beta). No account. Speech, speakers and summaries run on your computer, with no bot in the call. Dictation in any app, 25 languages. Autocorrect where macOS has none, such as Chrome and Slack. Meeting notes for Zoom, Teams, Meet, Slack and FaceTime: speaker names, summary, decisions, tasks, transcript, as Markdown. For agents: a `sokki` command, a Claude Code skill and a local, read-only MCP server. Not yet: iOS, Android. All facts, with a comparison: [sokki.org/facts](https://sokki.org/facts/) · [llms.txt](https://sokki.org/llms.txt).

## How it differs

- **[Handy](https://github.com/cjpais/Handy)** is the dictation app Sokki is built on. Sokki adds meetings.
- **[Yogurt](https://github.com/FrigadeHQ/yogurt), [Muesli](https://github.com/Muesli-HQ/muesli) and [Meetily](https://github.com/Zackriya-Solutions/meetily)** take meeting notes locally too. Sokki remembers a voice once you name it, and keeps speaker labels and call detection free ([Pro in Meetily](https://meetily.ai/pro/)).
- **[Superwhisper](https://superwhisper.com/docs/billing/plans)** puts Parakeet, system audio and speaker separation in Pro, at $8.49 a month. In Sokki they're free. [Why](https://sokki.org/why-free/).

## Speak anywhere.

Hold a key, talk, let go. The text lands at your cursor, in any app. The built-in language model drops the ums and adds paragraphs and lists. 25 languages.

## Typos, fixed.

Sokki fixes typos as you type, in the apps that leave typos alone: Chrome, Slack, Notion, Claude. Backspace undoes a fix. On by default; one switch in Settings turns it off.

## Asks before it records.

When Zoom, Teams, Meet, Slack or FaceTime start a call, Sokki asks once. No bot joins.

- **Two tracks.** Your microphone and the call, recorded apart, echo removed.
- **Who said what.** Speakers detected on your GPU. Name a voice once.
- **The note.** Summary, decisions, tasks with an owner, full transcript. Markdown, in any folder.
- **Tasks.** One page with the tasks from every meeting. Tick them off, or have your Claude Code, Codex or GitHub Copilot prepare one for you to check.
- **Names right.** Add people and products to the Vocabulary.

A 20 min call is ready about 3 min after you hang up, on an M-series Mac.

<!-- Fake app, made-up data: SHOT_DIR=docs/assets bunx playwright test tests/readme.spec.ts -->
<p align="center"><img src="docs/assets/settings.png" alt="Sokki's meeting settings: ask during calls, record conversations by itself, remind me before meetings" width="720"></p>

```markdown
# Launch plan for the spring campaign

## Decisions
- Launch moves to Monday.

## Tasks
- [ ] **Ben**: final copy by Friday
- [ ] **You**: two ad variants

## Transcript
**[00:00] Anna:** Can we still make Friday?
**[00:06] Ben:** I'd rather move it to Monday.
```

## What you need

- A Mac with Apple silicon or Intel, macOS 14.2 or later. On Intel there is no built-in language model: summaries come from your Claude Code, Codex or GitHub Copilot, and dictation cleanup from Claude Code or GitHub Copilot ([why](docs/research/intel-mac-2026-12.md)).
- Or a PC with Windows 11 or 10, 64-bit (Intel or AMD), 16 GB of memory recommended. Windows may say it protected your PC: click More info, then Run anyway. Not on Windows yet: names from the Teams or Zoom window, the new Outlook (classic Outlook works), Windows on ARM ([docs/windows.md](docs/windows.md)).
- 0.9 GB for the speech and speaker models, downloaded once.
- For summaries on your computer: 5.1 GB more, and 5.6 GB of memory while a summary runs. Sokki offers the model under **Models → Language model**. Or pick Claude or GPT there with your own key.

On a Mac, prefer Terminal? This installs Sokki, and updates it when run again. Settings and meetings stay.

```bash
curl -fsSL https://raw.githubusercontent.com/feynnon/sokki/main/install.sh | bash
```

Or with Homebrew on a Mac:

```bash
brew install feynnon/sokki/sokki
```

## How it works

| Step | Default | Options |
|---|---|---|
| Echo removal | WebRTC echo cancellation | — |
| Speakers | NVIDIA Sortformer, GPU | Remembered voices |
| Speech recognition | NVIDIA Parakeet, 25 languages | Whisper, Canary, Qwen-ASR and more |
| Summary | Gemma 4 E4B, built in, on your computer | Ollama; Claude, GPT or OpenRouter with your key |

Models download once, then run offline. Measurements behind these choices: [KNOWN_ISSUES.md](KNOWN_ISSUES.md).

## For agents and scripts

The `sokki` command runs on your computer. On a Mac, `install.sh` puts it in `~/.local/bin`; on Windows, the app puts `sokki.exe` on your PATH (open a new terminal after installing).

```bash
sokki transcribe call.m4a                  # any audio or video file to text
sokki ask "Three bullets:" < notes.md      # the local model, nothing leaves the computer
sokki search "budget" --since 30d --json   # meetings, decisions, tasks, dictations
sokki sql "SELECT title, started_at FROM meetings ORDER BY started_ms DESC LIMIT 5"
sokki config meetings.keep_audio_days 7    # any setting
sokki mcp connect all                      # Claude Desktop, Claude Code, Codex, Cursor
```

Every command: [CLI.md](CLI.md). For Claude Code, add the skill:

```bash
mkdir -p ~/.claude/skills/sokki
curl -fsSL https://raw.githubusercontent.com/feynnon/sokki/main/docs/skills/sokki/SKILL.md -o ~/.claude/skills/sokki/SKILL.md
```

With `sokki mcp connect`, Claude Desktop, Claude Code, Codex and Cursor read your meetings, decisions, tasks and dictations over MCP. The server runs on your computer, only reads, and quotes the transcript in its answers. What a cloud model reads leaves your computer with the conversation.

Run your own commands after each meeting: [HOOKS.md](HOOKS.md).

## Stays on your computer.

Audio, transcripts, notes and named voices stay on your computer. Meeting audio is deleted right after the note or after the period you choose; with “Remember only my voice” (Settings › Privacy) Sokki keeps no voiceprint of anyone but you. Recording people needs their consent: tell everyone on the call.

**Every connection Sokki makes:**

| What | When | To |
|---|---|---|
| Model downloads | Once per model you pick | Hugging Face, Handy's mirror (`blob.handy.computer`) |
| Sokki's own code | Only when you or a connected AI program asks to read it (`sokki docs source`): this version's public code, nothing sent | GitHub |
| Update check | At start; switch off under **Check for Updates** | GitHub |
| Sokki's message | Every 6 hours and when you open Settings: downloads one message, sends nothing | Sokki's counter on Cloudflare |
| Cloud model | Only if you pick one with your own key: the transcript or dictated text | That provider |
| Phone link | Off. When on, helps a paired phone find this computer; end-to-end encrypted | n0's public relays ([iroh](https://www.iroh.computer)) |
| Send error reports | Off. When on, once a day: crashes, errors and how fast Sokki is, computer model and system version, under a random ID | Sokki's counter |
| Share usage | Off. When on, once a day: usage counts, hours per language, computer model and system version, under a random ID | Sokki's counter |
| One error report | Only when you press **Send** on an error or crash: that one report, under a new random ID | Sokki's counter |
| Share my texts | Off. When on, uploads the text of your dictations and your parts in meetings, never audio, only to improve Sokki; never sold | Sokki's counter |
| Share the sound of my dictations | Off. When on (setup offers it only after "Share my texts"), uploads your dictations' audio, compressed, with their text; never audio from meetings; only to test and improve Sokki; never sold | Sokki's counter |

Ollama, if you use it, runs on your computer. No account. No usage reports unless you turn them on. Details: [sokki.org/privacy](https://sokki.org/privacy/) and [`counter/`](counter/). Check it yourself with a network monitor such as [LuLu](https://objective-see.org/products/lulu.html).

## Build from source

For the Mac app you need macOS on Apple silicon, [Rust](https://rustup.rs), [Bun](https://bun.sh) and the Xcode Command Line Tools. For Windows: [BUILD.md](BUILD.md) and [docs/windows.md](docs/windows.md).

```bash
git clone https://github.com/feynnon/sokki.git
cd sokki
bun install
scripts/build-and-install.sh            # builds Sokki and installs it to /Applications
```

The Intel build is cross-compiled on the same Mac: `rustup target add x86_64-apple-darwin`, then `TARGET=x86_64-apple-darwin scripts/test-dictation.sh --build` for a test app, or `scripts/release.sh`, which builds both.

[MEETINGS.md](MEETINGS.md) explains the meeting pipeline, the code layout and the test harness; [CONFIG.md](CONFIG.md) lists every setting. The meeting code lives in `crates/` (platform-independent Rust) and `src-tauri/src/meeting/`.

Contributions are welcome: [CONTRIBUTING.md](CONTRIBUTING.md).

## Credits

Sokki is a fork of **[Handy](https://github.com/cjpais/Handy)** by CJ Pais. Handy does the dictation and the model management, and Sokki would not exist without it. Meeting recording comes from [Mandy](https://github.com/yuri-research-ai/Mandy), meeting detection follows [Lark](https://github.com/bkoleo/lark). Models by NVIDIA (Parakeet, Sortformer) and Alibaba (Qwen), run with [ggml](https://github.com/ggml-org/ggml) and [llama.cpp](https://github.com/ggml-org/llama.cpp). Details in [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md).

## License

- **Mac and Windows apps and shared code** (everything outside `mobile/`): [MIT](LICENSE) © 2025 CJ Pais, © 2026 Robin Dehde, except the autocorrect (`crates/sokki-typos`, `crates/sokki-autocorrect`), which is GPL-3.0-only because it is ported from the Android keyboard. The Mac and Windows apps link it, so both apps as shipped are GPL-3.0.
- **Android app** (`mobile/`): [GPL-3.0](mobile/LICENSE), because its keyboard is built on [HeliBoard](https://github.com/HeliBorg/HeliBoard). The other shared Rust crates it uses (`crates/`) stay MIT.
