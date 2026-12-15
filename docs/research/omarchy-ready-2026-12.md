# Sokki on Omarchy: what's missing for real users (2026-12-11)

**Task (Robin, 11 Dec 2026, via the release manager):** "Start mal einen Agent
um Sokki für Omarchy Linux fertig zu machen, bitte!" Ready means a user
installs it the Omarchy way, sets it up, dictates, records a meeting, gets
notes, and gets updates, all tested end to end. This note is the gap list the
work starts from; the work itself is logged at the end.

## Where Omarchy is today

- Current stable: **Omarchy 4.6.1** (10 Dec 2026); 4.5.0 on 5 Nov, 4.6.0 on
  5 Dec [1]. Releases every 4–12 weeks, each with hundreds of merged PRs.
- Updates run through `omarchy update` (menu Update > Omarchy). It also
  updates every foreign package from the AUR (`omarchy-update-aur-pkgs`:
  `yay -Sua`) [2]. A pacman guard blocks only direct `pacman -Syu`;
  `pacman -S <pkg>` and `pacman -U` (makepkg) still work [3].
- Dictation: `omarchy dictation start|stop|toggle` calls
  `omarchy-dictation-<backend>`; the backend name sits in
  `~/.config/omarchy/defaults/dictation` [4]. Superwhisper is the default
  since 4.5 (cloud first), Voxtype and, since 4.6, Hex are the local
  alternatives [5][6]. Alt + Space toggles, holding Right Alt is push to talk.
- 4.6 runs local models itself (`omarchy models`, podman containers, made
  for coding agents) [6]. Sokki uses Ollama instead.

## What works (checked 11 Dec 2026)

| Piece | State | Source |
|---|---|---|
| Linux host `crates/sokki`: service, CLI, call detection, recording, speakers, notes, summaries (Ollama), dictation | built, Arch container e2e (`packaging/docker/e2e.sh`), VM tests 19 Nov | ARCHITECTURE.md, MEETINGS.md |
| Release tarballs x86_64 + aarch64, `PKGBUILD`, `sokki-bin.install` on every GitHub release | yes, `linux-release.yml` green for 0.2.147–0.2.152 | `gh run list -R feynnon/sokki` |
| Shell plugin `sokki.meetings` | passes Omarchy 4.6.1's `omarchy-plugin-validate` | run 11 Dec |
| Dictation adapter `omarchy-dictation-sokki` | same contract as 4.6.1's Hex adapter | compared 11 Dec |
| Installer `packaging/omarchy/install.sh` | reachable at `raw.githubusercontent.com/feynnon/sokki/main/packaging/omarchy/install.sh` | HTTP 200 |

## Gaps, ranked

1. **The install link is dead.** `install.sh`, the README and the package
   say `curl -fsSL https://sokki.org/omarchy | bash`; sokki.org/omarchy is a
   404. Nobody can install from what we tell them.
2. **No updates.** `sokki-bin` is in no repository and not in the AUR (AUR
   RPC: 0 results). install.sh therefore builds it from the GitHub release
   with makepkg, and nothing ever updates it: `omarchy update` skips foreign
   packages that aren't in the AUR. The Mac and Windows update themselves.
3. **After an update the old service keeps running** until the user runs
   `systemctl --user restart sokki` (the package only prints that).
4. **Never tested on current Omarchy.** The VM runs a 4.x edge build from
   19 Nov; 4.5 and 4.6 changed notifications, the menu, dictation (Hex,
   Superwhisper default), keys (Super + M, Right Alt) and the shell's Qt.
   x86_64 has never run on a real Omarchy desktop (the VM is aarch64).
5. **Install race after each release.** install.sh takes
   `releases/latest/download/PKGBUILD`; the Linux files land ~8 min after the
   release is created, so an install in that window fails (Windows had the
   same, fixed with sokki.org/download/windows).
6. **`sokki version` says 0.3.0** (the crate's version), not the release
   (0.2.152). Support and bug reports get the wrong number.
7. **No tester hand-over**: nothing tells a tester what to install, what to
   try and how to send a report.
8. **The website doesn't mention Linux.** Needs Robin's OK; built as a
   hidden preview (sokki.org/linux-preview/) the way Windows did.
9. **Rough edges from the 19–20 Nov VM runs** (board card "linux"): an
   empty note is saved when someone says yes and nobody speaks; the "Record?"
   notification stays after it was answered with a key; every `sokki`
   command prints an onnxruntime CPU warning in the VM; "Me will …" in
   summaries reads wrong.
10. **Mac features not on Linux yet** (each in KNOWN_ISSUES.md): calendar
   (H15), meeting.deleted / own notes / dictation history ids (H2, H3), the
   coach's pages (CO2), the summary pass for placeholder merges (P24), lid
   close ends a recording (X9). Also Mac-only: dictation cleanup (Müsli),
   autocorrect, History window, mail/Slack sending. None blocks "install,
   dictate, record, notes, update".

## Plan

- 1, 5: install.sh picks the newest release that has the Linux files;
  testers use the raw GitHub link until sokki.org/omarchy is published.
- 2, 3: (a) publish `sokki-bin` to the AUR from the release, so
  `omarchy update` updates Sokki like every other AUR package (needs an AUR
  account, Robin's); (b) until then, and for installs outside the AUR, the
  service checks the GitHub release once a day and offers the update in a
  notification; (c) the service restarts itself onto a new binary when idle.
- 4: full run on Omarchy 4.6.1 in the VM (install from the release, setup,
  dictation, a call, the note, an update), x86_64 in the Arch container.
- 6: the release build stamps the tag's version into the binary.
- 9: fix each in the VM run.
- 7, 8: tester note; `scripts/linux/site.py preview|check|publish`.

## Results (11 Dec 2026, evening)

Built and tested on branch `claude-r/omarchy-ready`; the open points are
`KNOWN_ISSUES.md` OM1-OM12.

| Gap | State | Tested how |
|---|---|---|
| 1 install link | sokki.org/omarchy route in the Worker (live with its next deploy) | Worker tests (46 pass) |
| 2 updates | daily check + notification + `sokki update` (makepkg from the release); AUR job in `linux-release.yml`, off until the secret `AUR_SSH_KEY` exists | container: `update-test.sh` all pass; VM: notification, click, floating terminal, download, sha256, package built, stops at the password prompt (no sudo in the guest) |
| 3 old service after an update | restarts onto the new binary once idle (exit 75) | container: step 5 |
| 5 install race | install.sh takes the newest release with Linux files | container: step 1 (0.2.152) |
| 6 version | `SOKKI_VERSION` from the tag | container: `sokki version` = 0.0.1 for the test build |
| 9 empty recording | no note, folder removed, "No speech, nothing saved" | VM: 13 s of silence |
| 9 question card stays | the service's card and the plugin's card both go when answered | VM: Super+Ctrl+M, Enter; the plugin card stayed before the fix |
| 7 tester note | `docs/omarchy.md` | – |
| 8 website | hidden preview `website/linux-preview` on its own branch, `scripts/linux/site.py` | headless shots, Linux and Mac |
| 4 Omarchy 4.6 | not yet: the VM runs 4.0 and needs its sudo password to update | – |

VM run (aarch64, 4 GB, summaries off because the 9B model needs 12 GB):

- A fake Meet call: detected as "Google Meet", asked, recorded, note in
  12.5 s (echo cancellation 0.5 s, speakers 9.6 s, transcription 2.3 s),
  three speakers (two from saved voices, "Me").
- Dictation with Alt+Space into a terminal: 7.9 s of audio, typed as said.
- Found: "Omarchy" still heard as "Omati" once despite the glossary (OM10); dictation punctuation without
  cleanup (OM11); on 4.0 a changed plugin needs a shell restart, 4.6.1
  reloads it (OM12); a recording where only the mic speaks names nobody
  "Me" (by design: `pick_user` needs speech from the other side).

## Results (12 Dec 2026): native in Omarchy, run on 4.6.1

**Task (Robin, 12 Dec 2026):** "ich will dass sich sokki komplett nativ in
omarchy anfühlt, und es so gut es geht getestet ist." Plus AUR, the VM on
4.6.1, and the hidden website preview.

Built: Omarchy menu rows (Trigger > Capture, Setup > Defaults > Dictation,
Setup > Config, Install / Remove > AI > Desktop), a launcher entry with the
icon, notifications under Sokki's own name and icon, and `omarchy update`
updating Sokki (post-update hook). The AUR was closed to new accounts
(KNOWN_ISSUES OM1), so the hook is how `omarchy update` reaches Sokki.

A fresh VM (Try Omarchy's factory image, 4.0 dev build, switched to the
stable channel and updated to **4.6.1**, Hyprland 0.57.2, aarch64, 4 GB):

| Check | Result |
|---|---|
| Public install.sh on 4.6.1 | 0.2.155 installed, plugin enabled, `sokki doctor` ok |
| This branch's package over it | service restarted itself onto it; `--refresh` added the hook and the new menu rows |
| Update notification (D-Bus) | `app_name` "Sokki", `app_icon` "sokki", glyph, button "Update" and click both run `sokki update` |
| How the shell took it (`history.json`) | app "Sokki", icon "sokki", grouped "app:sokki", shown 5 s, then history |
| Do Not Disturb on | held back, kept in history as `silenced` (an unnamed card would break through as an Omarchy confirmation) |
| Menu rows | all 7 parse with 4.6.1's own `MenuModel.js` and land under existing parents; Try Omarchy's rows in the same file kept |
| `omarchy update -y` with 0.0.1 installed | hook ran after the system packages: 0.0.1 → 0.2.155 from the release (checksum passed), service switched; yay notes "Packages not in AUR: sokki-bin" |
| Password during `omarchy update` | asked a **second** time at Sokki's step: makepkg's `sudo -k`. Fixed (OM15): rerun 0.0.1 → 0.2.155, one password, the update's own; container test step 6 |
| Dictation, Alt+Space | 6.7 s of a made-up sentence, typed into a terminal word for word |
| `sokki doctor` | pointed to "Install > AI > Ollama"; 4.6.1 has it at Install > AI > CLI > Ollama. Fixed |
| A call, Do Not Disturb on | "Google Meet" detected; the question in the bar panel, no notification; Super+Ctrl+M, Enter: recorded; note in 9.8 s (speakers 5.4 s, transcription 4.0 s), three speakers |
| "Meeting note ready" from the bar plugin | first as "omarchy-action" (broke through DND): the shell still ran the old plugin. After a shell restart: "Sokki", icon, `silenced`, in history |
| The shell and a changed plugin (OM12) | its watcher and `reloadPlugins` rebuild the plugin from the code compiled at shell start (a trace line came back old twice); only a restart loads the new code. Fixed for Sokki's updates: `--after-update` restarts the shell when the plugin changed (shell pid 1034 → 7349, plugin connected again) |
| `omarchy-plugin-validate` | passes |
| Remove row (`omarchy-remove-ai-sokki`) | package, plugin, menu rows, hook, keys, service gone; settings kept. pacman's own note about leftovers now shows only when there are some |
| Screenshots | none possible: 4.6.1 draws nothing in this VM (OM7) |

Tests: 38 unit tests, `packaging/docker/update-test.sh` (now also: the
password given once, no makepkg warning) and `setup-test.sh` (now also:
`--after-update`) all pass in the Arch container (aarch64).

## Videos (14 Dec 2026): Sokki 0.2.157 filmed on Omarchy 4.6.1

Task: film Sokki on Omarchy end to end: install, the Omarchy menu and
launcher, a call with "Record this call?", recording, the note, dictation.

Setup: the test VM (aarch64, 4 GB, 8 vCPU) with software rendering
(`GBM_ALWAYS_SOFTWARE=1`, `LIBGL_ALWAYS_SOFTWARE=1`, see
`packaging/omarchy/vm-test/README.md`), 1920x1080 at scale 1.5,
`wf-recorder` inside the guest (libx264 crf 22, sound from a null sink that
mixes both virtual sides of the call). Made-up audio only: the `demo_en`
call and a `say` dictation. Scripts: `packaging/omarchy/vm-test/scenes/`.

| Scene | Raw | Cut | Notes |
|---|---|---|---|
| 1 Install (`--no-llm`) | 82 s | 58 s | 51 s from Enter to done; the build part (35 s) shown 3x faster; one sudo password; dictation question answered yes |
| 2 Omarchy menu and launcher | 64 s | 64 s | menu needs ~2 s per level under software rendering |
| 3 Meeting | 218 s | 107 s | 45 s recorded; note ready 118 s after hangup (20 s of it the grace period after a call), shown 14x faster |
| 4 Dictation | 35 s | 35 s | 10.6 s from the second Alt + Space until Sokki was idle again (text typed) |
| Full video | – | 272 s | 1920x1080, 30 fps, 16.9 MB |

Seen in the takes:

- The panel, the question card, the menu rows and the notifications draw
  correctly on 4.6.1 (KNOWN_ISSUES OM7: now checked by eye in the VM).
- "Omarchy" came out as "Omati" again in the transcript (OM10).
- Dictation: "Ben sends" came out as "then sends" (made-up TTS voice).
- First dictation take: `wtype` typed "tttttthe" while the recorder and
  software rendering used the CPU (OM16); a take with `preset=ultrafast`
  was clean.
- With `--no-llm` the installer named the summary model (OM17, fixed).
- onnxruntime prints "Unknown CPU vendor" on every `sokki` command in the
  VM (OM18).
- No summary: the 9B model needs a 12 GB VM, and the Mac had no memory for
  one that day (two other VMs, 20 GB swap in use).
- The made-up `demo_en` call named a real person's initials in its last
  line; `testdata/generate.py` now says "I'll send the demo round". Scene 3
  must be filmed again before any public use.

## Superwhisper next to Sokki (15 Dec 2026)

Task (Robin): "I think on omarchy, superwhispr is currently the default, no?
Could you check out what superwhispr currently looks like on omarchy? … maybe
a bit more guidance for a user how to set it up, or find meetings notes etc
could be nice."

Checked in the test VM (Omarchy 4.6.1, aarch64, 4 GB, software rendering)
next to Sokki 0.2.157, and in Omarchy's and the package's sources (8–11).

Superwhisper is Omarchy's default dictation since 4.5: it is in
`omarchy-base.packages`, `config/omarchy/defaults/dictation` names it, and
first-run sets it up in the background. The VM had 1.4.1 (`superwhisper-bin`
from Omarchy's own package repo, x86_64 and aarch64). What a user sees:

| | Superwhisper 1.4.1 | Sokki 0.2.157 |
|---|---|---|
| Install | preinstalled, set up at first run; picking it in the menu shows "Superwhisper Dictation Ready" and opens its settings | one terminal command (`curl … \| bash`); asks for the password and about dictation; ends with "Super + Ctrl + M shows your meetings." |
| Settings | its own window in terminal style, theme colours, four tabs (Configuration, Vocabulary, History, Usage), driven by keys shown at the bottom | `sokki.toml` in Neovim (Setup › Config › Sokki); on first open LazyVim shows its own install messages |
| Bar | tray icon; its panel holds on/off, cloud, language, sound, microphone, history, settings | nothing while idle (`Widget.qml`: `visible: mode !== "idle" \|\| opened`); the panel shows "Record now" and recent notes, "No notes yet" before the first |
| Results | a searchable history of every dictation (play, copy) | Markdown notes in `~/Documents/Sokki`; the panel opens one note, not the folder |
| Does | dictation only (vocabulary, tone, cloud or offline) | meetings with speakers, summary and tasks, plus dictation |
| Cost, data | Cloud by default: 10,000 words per rolling 30 days free, "Pro" lifts the limit; offline models available | free, everything stays on the computer |

Other parts of the package: a user service, an fcitx5 addon, a CLI
(`superwhisper record|cancel|status|settings|history list|doctor`) and an
agent skill it links into `~/.claude/skills`. Its recording animation at the
screen edge ("Edge glow") didn't show in this first look; it did in the
afternoon (next section). A 2.5 s test recording on the silent test microphone was
cancelled: nothing sent, its history stayed empty.

What Sokki doesn't tell a new user on Omarchy:

- whether it runs (invisible in the bar while idle);
- how to dictate, where the notes are, where to change something (the
  empty panel says "No notes yet" only);
- how to open the notes folder (only single notes);
- settings without TOML (`docs/design/audiences.md`: business users too);
- `sokki` without arguments: 30 lines with the coach and prompt commands
  near the top, "add-person (macOS)" on Linux, and the `sokki transcribe`
  line two spaces short (fixed 15 Dec, test `help_commands_line_up`).

Four designs (canvas "Sokki auf Omarchy"), dropped the same day: Robin chose
to copy Superwhisper step by step instead (next section). What they were:

- A, recommended: the panel explains itself. Until the first note it shows
  three steps (meetings, dictation with its keys, notes folder); the footer
  has Notes folder, Settings, Check setup; without Ollama one button
  installs it; the microphone stays in the bar while idle. Why: the
  launcher, the Omarchy menu and Super + Ctrl + M all open this panel, and
  it needs only the bar plugin.
- B: a "Welcome to Sokki.md" note opens after the install, inside the notes
  folder.
- C: Sokki as a terminal app like Superwhisper (Start checklist, Meetings,
  Dictation, Settings without TOML). Closest to the Mac app, a project of
  its own.
- D: three tips at the right moment (after install, first dictation, first
  meeting) and Learn › Sokki in the Omarchy menu.

B and D can be added to A later.

## Superwhisper photographed: Proven, Better, New (15 Dec 2026)

Task (Robin): "Können wir für Sokki auf Linux so viel wie möglich von
superwhispr kopieren? Zeig mir mal in claude design alles von superwhispr,
fotographiers ab von der real usage. Wir gehen nach "proven, better, new"
vor, wie von Marc pincus vorgeschlagen."

The method (12): Proven is copying what already works (legally); Better is
something nearly every user would call better (Zynga's example: free, no
download); New is untested, most of it fails, so try many small ideas
apart. Enough Proven first, then Better, then New.

Real usage in the test VM (Omarchy 4.6.1, Superwhisper 1.4.1 on its
defaults, cloud backend), made-up TTS dictations played into the test
microphone, screenshots with grim and a screen video. 17 photos on the
canvas "Sokki auf Omarchy", page offen-superwhisper
(https://claude.ai/artifact/ESGCQEduyBohUm5wzdtnHJ#page-offen-superwhisper).
What a user meets:

- Setup: Omarchy menu Setup › Defaults › Dictation lists the engines; picking
  Superwhisper shows "Superwhisper Dictation Ready" ("Hold Right Alt to
  dictate, or toggle with Alt + Space.") and opens its settings window.
- Dictating: a blue "Edge glow" at the bottom edge while it listens (or a
  pill, or nothing); Escape cancels quietly. The text is pasted through the
  clipboard 1.0–1.2 s after stop. Its log for an 11.4 s dictation: 989 ms
  from release to text; recognition 998 ms and cleanup 161 ms. It heard
  "then sends" for the TTS voice's "Ben sends".
- Bar: a △ tray icon, hidden behind the bar's "‹" expander. Its panel: on/off,
  CLOUD, language, tone (5 levels), microphone, the last dictation, View
  history, Settings.
- Settings window, keyboard-driven, theme colours, four tabs: Configuration,
  Vocabulary (prefilled: Omarchy, pacman, Superwhisper, Wayland,
  WirePlumber; "Add word" with "Sounds like"), History, Usage (heatmap, time
  saved, busiest hour, 10,000 free words, "Purchase Pro"). A "?" menu: report
  issue, licence, docs, changelog, roadmap, Discord, updates, version.
- Terminal: `superwhisper doctor` (35 checks, "Preflight passed"),
  `settings --tui`, `status --bar`, `history`, `vocab`, `transcribe`.

The plan on the canvas (board SW-00-Plan), open until Robin approves:

- Proven, in this order: (1) paste instead of typing, Escape cancels;
  (2) Edge glow or pill while listening; (3) a tray icon with a panel;
  (4) a settings window with tabs that opens after setup; (5) a dictation
  history and usage; (6) a "?" menu, a settings TUI, `status --bar`. Sokki
  already has the menu row, the installer, the ready notification, `doctor`
  and a CLI.
- Better: free without a word limit; local, no account. Only if dictation is
  as fast and punctuates as well: Superwhisper 1.0–1.2 s, Sokki 10.6 s on
  14 Dec (different recordings, OM26; punctuation OM11). Measure both on the
  same recording first.
- New: meetings in their own tab, Markdown notes, `sokki ask` and MCP.

Found while switching the VM back to Sokki and fixed: OM24 (Superwhisper's
JSON in Sokki's setup output) and OM25 (Sokki's ready notification without
its title). After the run the VM's dictation engine is Sokki again;
Superwhisper's history holds the two made-up dictations.

## Sources

1. Omarchy releases: https://github.com/basecamp/omarchy/releases
2. `bin/omarchy-update-aur-pkgs`, Omarchy v4.6.1: https://github.com/basecamp/omarchy/blob/v4.6.1/bin/omarchy-update-aur-pkgs
3. `bin/omarchy-update-pacman-guard`, v4.6.1: https://github.com/basecamp/omarchy/blob/v4.6.1/bin/omarchy-update-pacman-guard
4. `bin/omarchy-dictation`, `bin/omarchy-dictation-use`, v4.6.1: https://github.com/basecamp/omarchy/tree/v4.6.1/bin
5. Omarchy 4.5 notes: https://omarchy.org/news/2026/11/omarchy-4-5/
6. Omarchy 4.6 notes: https://omarchy.org/news/2026/12/omarchy-4-6/
7. AUR RPC, `sokki-bin`: https://aur.archlinux.org/rpc/v5/info?arg[]=sokki-bin
8. `bin/omarchy-dictation-superwhisper`, `bin/omarchy-install-dictation-superwhisper`, `install/user/first-run/superwhisper.sh`, `config/omarchy/defaults/dictation`, v4.6.1: https://github.com/basecamp/omarchy/tree/v4.6.1
9. `superwhisper-bin` (PKGBUILD, README, setup-user): https://github.com/omacom/omarchy-pkgs/tree/HEAD/pkgbuilds/superwhisper-bin
10. Superwhisper for Linux releases: https://github.com/superultrainc/superwhisper-linux-releases
11. Superwhisper for Linux: https://superwhisper.com/linux
12. Mark Pincus, "I Built a $12 Billion Company by Figuring Out How to Come Up With Hit Products", Entrepreneur: https://www.entrepreneur.com/building-a-business/launch-your-business/i-built-a-12-billion-company-by-figuring-out-how-to-come-up-with-hit-products-heres-my-simple-formula (Masters of Scale's own page, https://mastersofscale.com/how-to-build-breakout-products/, refused the fetch)
13. `omarchy-notification-send` (`-g <glyph>` takes a value), v4.6.1: https://github.com/basecamp/omarchy/blob/v4.6.1/bin/omarchy-notification-send
