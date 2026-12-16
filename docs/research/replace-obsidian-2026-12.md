# Replacing Obsidian with Sokki (research, 2026-12-01)

**Task (Robin, 2026-12-01):** "Ich fänds an sich ganz nice wenn ich mein Obsidian mit Sokki ersetzen könnte. Was bräuchte es dafür? Wofür holen sich leute Obsidian am meisten? ich selber habs eigentlich weil..... folder structure rund um Notizen."

Research only, nothing built. The same research as a designed HTML report for reading: `replace-obsidian-2026-12.html` (next to this file). Checked against Sokki's current code (`MEETINGS.md`, `src/components/Sidebar.tsx`, `src/components/settings/meetings/OwnNotes.tsx`, `src-tauri/src/meeting/own_notes.rs`) and existing research (`own-notes-2026-11.md`, `second-brain-2026-11.md`, `memory-layer-2026-11.md`).

**Result in short:** Replacing Obsidian for folder-centric note-taking is very realistic and fits Sokki's local-first architecture cleanly. The key design rule is **"File over app"**: Sokki opens and edits a normal folder of plain `.md` files (with subfolders) directly, keeping `index.sqlite` purely as a rebuildable search index. That keeps Obsidian, Git and coding agents 100% parallel-compatible with zero lock-in. Sokki should build a clean folder tree + live-preview Markdown editor + `⌘K` file/content search first, add lightweight `[[wikilinks]]`/backlinks and project-folder filing for meetings second, and stay strictly away from plugins, Graph View, Canvas and database views.

---

## 1. Why people choose Obsidian (core vs. power-user niche)

Obsidian does not publish official telemetry on feature usage, so the picture comes from Obsidian's own positioning, plugin download stats from `obsidianmd/obsidian-releases` (7,893 plugins, 150M+ lifetime downloads by 2026), community discussions and 2026 reviews (sources 1–12).

### Core reasons people pick and keep Obsidian
1. **"File over app" & data ownership:** Every note is a plain `.md` file in a local folder you control, offline-first, free (commercial license became optional in Feb 2025), readable by any editor, Git or AI agent, and safe from vendor shutdowns (1, 2, 3, 4).
2. **Fast navigation (folder tree + Quick Switcher + full-text search):** Many everyday users treat Obsidian primarily as a fast, structured Markdown folder browser with `⌘O` file jump and global search (5, 6, 7).
3. **Clean Live-Preview Markdown editor:** Headings, lists, `- [ ]` checkboxes, code blocks and tables render cleanly while typing, while staying plain Markdown on disk (4, 8).
4. **Bidirectional `[[wikilinks]]` & backlinks:** Connect notes without forcing a note into a single folder; backlinks show where a note is referenced (2, 4, 9).
5. **Daily notes & lightweight templates:** One shortcut for today's scratchpad/journal/meeting log (10, 11).
6. **Cross-platform & sync:** Desktop + iOS/Android, synced via Obsidian Sync ($4–10/mo) or free folder sync (iCloud, Git, Syncthing) (3, 12).

### Power-user niche (loud online, often a reason people quit)
- **Plugin ecosystem:** Top lifetime downloads in `obsidian-releases` (Sep 2026) are Excalidraw (8.2M), Templater (5.7M), Dataview (5.0M), Tasks (4.3M), Advanced Tables (3.2M), Git (3.2M) and Calendar (3.1M) (13, 14). At the same time, "plugin overwhelm" and tweaking instead of writing ("procrastivity") are the #1 complaint in reviews and quit-posts; in the 2022 Forte Labs PKM survey, 60% named system-building as their biggest time sink (15, 16, 17).
- **Global Graph View:** Strong onboarding "aha" visual, but community consensus is "fun to look at, almost useless for daily navigation"; past ~500 notes only the Local Graph (current note's neighbors) sees regular use (15, 18).
- **Canvas, Bases (native database views, 2025), Publish:** Valuable for heavy PKM setups, not needed for straightforward note-taking (3, 12).

### Structural profile of a folder-centric personal vault (aggregate stats only)
Inspection of a real folder-centric vault (pure counts, no names or contents):
- ~120 `.md` files across ~19 folders containing notes, max depth 4 (majority at depth 1–2; ~10 top-level areas).
- **0 community plugins**, no Daily Notes or Templates config, 0 Canvas files, 0 embedded images.
- Markdown usage: headings in ~90% of notes, `[[wikilinks]]` in ~48% (~195 links total), YAML frontmatter in ~19%, checkboxes and `#tags` in ~8% each.
- **Takeaway:** A folder-centric user needs almost none of Obsidian's heavy machinery — mainly a reliable folder tree, a good Markdown editor, fast search, and clickable `[[links]]`.

---

## 2. Gap analysis against Sokki today

### What Sokki already has (verified in code, 2026-12-01)
- **Plain Markdown meeting notes** with YAML frontmatter in a configurable folder (`meetings.notes_dir`, default `~/Documents/Sokki`), already readable in Obsidian (`MEETINGS.md`).
- **Standalone notes without a recording** under sidebar "Notizen" (built 2026-11-29): three fixed filters (`Alle`, `Meetings`, `Nur Notizen`), `+ Notiz`, and `Aufnahme starten` to turn a note into a meeting (`src/components/Sidebar.tsx`, `src-tauri/src/meeting/own_notes.rs`).
- **Fast local full-text search (`⌘K`)** across transcripts, own notes and dictations using SQLite FTS5 (`unicode61` + `trigram` for German compounds), plus `sokki search` / `sokki sql` CLI (`crates/sokki-index`).
- **Voice-first capture & local AI:** System-wide dictation, automatic meeting recording, speaker naming, local Gemma 4 E4B summaries, verified transcript citations with audio playback.

### Gaps for a) folder-centric note-taking (Robin's own use case)
1. **Standalone notes don't live as `.md` files in the notes folder:** Today `note_only` records are stored inside `~/Library/Application Support/org.sokki.app/meetings/note-<id>/notes.md` (`src-tauri/src/meeting/own_notes.rs`, `MEETINGS.md`). Existing `.md` files and subfolders in `notes_dir` are neither shown in the UI nor indexed.
2. **No real folder tree:** The sidebar only has 3 fixed views (`Alle | Meetings | Nur Notizen`), no nested folders (depth 1–4), and no create/rename/move/delete for folders or notes.
3. **Plain `<textarea>` instead of a Markdown editor:** `OwnNotes.tsx` is an unformatted text area — no rendered headings, bold/italic, code blocks, lists or clickable `- [ ]` checkboxes.
4. **No Quick Switcher & no file watcher:** `⌘K` searches passages in `index.sqlite`, not instant file/path jumping across an arbitrary Markdown tree, and external edits (Obsidian, Git, Claude Code) are not watched live in the UI.
5. **No clickable `[[wikilinks]]`:** Existing vaults often contain `[[Note]]` links; without at least click-to-open, migrating an existing folder leaves dead links.

### Gaps for b) typical Obsidian users more broadly
- **Backlinks & link hygiene:** Backlinks panel ("linked from"), `[[` autocomplete, and updating links when a file is renamed/moved.
- **Attachments/images:** Pasting or dropping images into a note (saved cleanly into a subfolder like `_attachments/` instead of cluttering the root — a classic Obsidian beginner pain point, source 19).
- **Tags (`#tag`) & YAML properties** as search filters.
- **Daily Notes & simple templates** (one hotkey for today's note; templates as plain `.md` files in a `Templates/` folder).
- **Mobile & multi-device sync:** Obsidian has iOS/Android apps and E2E Sync; Sokki is macOS-first today. Keeping notes as plain `.md` files in any user-chosen folder (e.g. iCloud Drive, Git, Syncthing) lets users access them on mobile via any Markdown app without waiting for a Sokki mobile editor.
- **Tabs / split pane & outline** for long documents.

---

## 3. Staged options (Keep paths open)

**Non-negotiable foundation for all stages:** Treat the notes folder as the single source of truth ("File over app"). Every note is a plain `.md` file in normal OS folders; `index.sqlite` is strictly a rebuildable cache. Any user can point Sokki at an existing Obsidian vault and keep using Obsidian, VS Code or Claude Code on the same folder side by side.

| Stage | Scope | Who it unlocks | Parallel with Obsidian? |
|---|---|---|---|
| **Stage 1 — Folder Notes MVP** | Open any folder (incl. existing vault) recursively with file watcher; save Sokki's standalone notes as plain `.md` there; collapsible folder tree in sidebar (create/rename/move/delete folders & notes); clean Live-Preview Markdown editor (e.g. CodeMirror 6 or TipTap/ProseMirror writing pure `.md`); `⌘K` jumps by filename/path + full-text search across all `.md` files; basic click-to-open for `[[wikilinks]]`. | Replaces Obsidian for folder-centric users immediately (Robin's use case). | Yes, 100% same folder. |
| **Stage 2 — Everyday Obsidian Parity** | `[[wikilink]]` autocomplete + backlinks footer/panel + link updates on rename; image/screenshot paste into an attachments subfolder; `#tag` filter in search; optional Daily Note hotkey + folder-based `.md` templates; drag/file meetings directly into project folders (e.g. `Projects/X/2026-12-01-Kickoff.md`). | Covers ~80% of Obsidian users who don't live in Dataview/plugin stacks. | Yes (Obsidian reads the same `.md` + `[[links]]`). |
| **Stage 3 — Better than Obsidian (Sokki's unfair advantage)** | Dictate directly into any note; start a meeting recording from any note in any project folder and auto-enhance typed lines with the transcript; suggest the right project folder for a meeting from calendar/attendees; local AI Q&A across *all* Markdown notes + meetings + dictations with code-verified citations and audio playback; unified `sokki search` CLI/MCP for coding agents. | Users who want one local workspace where spoken meetings, dictations and written notes live together. | Yes — Markdown stays plain on disk. |

### What Sokki should explicitly NOT build
- **No community plugin marketplace:** High maintenance and security surface, and the primary driver of Obsidian's complexity trap (15, 16, 17).
- **No Global Graph View:** High UI complexity for minimal daily utility (15, 18).
- **No Canvas / Excalidraw / Kanban / Dataview-Bases engine:** Power-user niches that dilute Sokki's focus.
- **No custom cloud sync backend in v1:** Storing plain `.md` files in a user-chosen folder gives iCloud Drive, Dropbox, Git and Syncthing support for free.

---

## Stage 1 designs (2026-12-02)

Four versions on the canvas "Sokki app", page "Offen" (boards `Ordner-A`…`Ordner-D`). All four share the Stage 1 scope (a normal folder of `.md` files, live-preview editor, `⌘K` file jump, clickable `[[links]]`, Obsidian in parallel). They differ in where the folder tree lives:

- **B, tree in the middle column, like Obsidian (recommended):** folders and notes in one tree at any depth, an "Ordner | Zeitlich" switch keeps today's list by day, sidebar unchanged. Fits a vault of ~19 folders at depth 4 without crowding the sidebar.
- **A, folders in the sidebar, like Apple Notes:** tree under "Notizen", the middle column lists the chosen folder's contents.
- **C, click-through, like the Files app:** one level at a time with a breadcrumb; moving via "Verschieben nach …".
- **D, no tree:** today's list by day stays, each row shows its folder as a chip, a filter picks one folder; folders are created in Finder.

**Decision (Robin, 2026-12-02): B**, with one change: "Zeitlich" (today's list by day) is the default view and sits left in the switch, "Ordner" (the tree) right. Robin: "der default view sollte die bekannte Zeitleiste sein … links, weil links mehr default sagt". In "Zeitlich" each row shows its folder as a chip.

Dropped: A (the sidebar would grow with every folder; ~19 folders at depth 4 push Sprecher, Wörterbuch and the rest down), C (deep folders take several clicks; moving only via a dialog), D (no place to tidy folders inside Sokki). Their boards are deleted from the canvas.

**How meetings are filed (board B, 2026-12-02):**
- A new meeting lands in `Meetings/` in the notes folder and shows at the top of "Zeitlich" as usual.
- The folder chip at the top of the meeting ("Meetings ▾") opens "Ablegen in": a folder tree with search and "Neuer Ordner …". The file moves in the notes folder.
- First entry: a suggestion, the folder that holds the last meeting with the same people (from the attendee list; no language model).
- A meeting started from a note ("Aufnahme starten") stays in that note's folder, as the note becomes the meeting.
- Dragging in the tree also moves.
- Open: whether Sokki files a meeting itself when the suggestion is clear (AGENTS.md "Sokki does the step itself"), showing "Abgelegt in Gartenhaus · ändern". Per "As few rules as possible" this stays a suggestion until real meetings show the suggestion is right most of the time.

**Meeting tags, folder as primary tag (Robin, 2026-12-02):** "jedes Meeting [soll] schon tags vorgeschlagen bekommen, basierend auf 1. Speaker die dabei waren 2. Themen die angesprochen wurden … leicht umzutaggen … der Ordner selber ist sowas wie das primäre tag". This replaces the separate open question "suggest or file automatically".

- Tags live in the note's YAML `tags:` (meeting notes already write `tags: [meeting]`), so Obsidian sees them. The folder is the primary tag: the one place the file lives.
- Sources: (1) the speakers' person tags (customer, vip, intern/extern; built on branch `people-tags-and-hooks`) and where earlier meetings with the same people were filed or tagged; (2) topics: the local model picks from the user's existing tags and folder names only, at most one new tag, marked "neu". Prior art: Obsidian plugins restrict an LLM to existing vault tags because free tagging floods the tag list (LLM Auto Tagger, Tag Match; forum request "not overload my tag system with unapproved labels"). Cloud meeting tools (Fathom, Fireflies, Teams Copilot, Webex) detect topics per meeting; Krisp added manual meeting tags, auto-suggestion not yet shipped at launch.
- Four versions on the canvas, page "Offen" (`Meeting-Tags-A`…`D`): A tag row under the title, folder first, suggestions dashed (recommended, same dashed language as the person tags); B one suggestion box after the meeting; C a third view "Tags" with a review queue; D Sokki files and tags itself, with undo.

Sources for this part:
- https://community.obsidian.md/plugins/llm-auto-tagger
- https://community.obsidian.md/plugins/tag-match
- https://forum.obsidian.md/t/automatic-tag-generation/14574?page=2
- https://www.techtarget.com/enterprise-software/tip/8-AI-meeting-assistants-to-consider-in-2026
- https://www.producthunt.com/p/krisp/meeting-tags-in-krisp-meeting-assistant?page=2
- https://www.webex.com/us/en/articles/ai-meeting-notes.html

**Turn: a quiet notes space (Robin, 2026-12-02):** Robin doubts meeting tags ("ICH hatte den use case noch nicht") and does not want to write in Sokki's main window: "In Obsidian fühlt sich das aufgeräumter an … puristisch, simpel, clean." His idea: a notes space inside Sokki where much is hidden, "wie wenn man innerhalb von Sokki in Obsidian reinschlüpft", with folders and what Obsidian users know. Meeting tags and folder board B are parked until then; notes and meetings stay separate places that link to each other.

- Prior art: focus modes in writing apps hide the interface and leave the text (iA Writer dims all but the current sentence or paragraph; Bear's focus mode hides the sidebar per one guide; Ulysses composes full-screen on iPhone).
- Four versions on the canvas, page "Offen" (`Notizraum-A`…`D`): A slip in, the same window turns into folder tree + text, "‹ Sokki" or Esc leads back (recommended, Robin's own words); B its own window "Notizen"; C text only, tree slides in from the left edge; D like A plus a column "Aus Sokki" with matching meeting passages and the live transcript during a call.
- Every version keeps recording one keystroke away (⌥M); a running meeting shows only a small red dot with its time.
- Smallest alternative still open: Sokki only reads the vault (index, ⌘K, questions) and Robin keeps writing in Obsidian.

Sources for this part:
- https://apple.co/4alwP2N
- https://www.slashgear.com/1545094/mac-writing-apps-level-up-your-writing
- https://selfpublishing.com/distraction-free-writing-apps/
- https://tech.yahoo.com/general/articles/ulysses-180000799.html

**Decision (Robin, 2026-12-02): notes space A, "reinschlüpfen"**, with changes:
- Nothing about recordings shows inside the notes space, not even a dot: "das weiß man ja selber … wir haben ja auch die Pille."
- Two worlds of notes stay: the notes space (own files in folders) and notes inside a meeting (the meeting's "Notizen" tab, live and afterwards, as shipped). Robin: "2 Parallelwelten von Notizen".
- Dropped: B own window, C text only, D context column (D's column "Aus Sokki" could come back later as an option of A). Also dropped from the canvas: folder board B in the main window and meeting tags A–D (Robin had no use case yet; the person tags underneath are built, bd6c530cf).
- **Entry decided (Robin, 2026-12-02): A**, a sidebar row "Notizen ⇧⌘N" like "Suchen ⌘K" ("gerne Eingang A - gerne so umsetzen"). Dropped: B switch at the top (costs the logo), C tile at the bottom (takes room, a second place to look), D top-right button (competes with each page's own buttons). The four versions were on the canvas (`Eingang-A`…`D`): A a sidebar row "Notizen ⇧⌘N" like "Suchen ⌘K" (recommended), B a switch "Sokki | Notizen" at the top, C a tile at the bottom "weiter bei …", D a button at the top right of every page. In all four the sidebar's "Notizen" group becomes "Meetings".

**Build scope (handed to the release manager, 2026-12-02):** the notes folder as source (any folder, also an Obsidian vault; files stay plain `.md`, the index is rebuildable, external edits show live); the sidebar row "Notizen ⇧⌘N" opens the notes space in the same window (sidebar, list and record bar slide away; back via "‹ Sokki", Esc or ⇧⌘N); folder tree (create, rename, move, delete); live-preview Markdown editor; ⌘K jumps to files and finds text; `[[links]]` open on click; no recording hint inside the room. The meeting list and each meeting's "Notizen" tab stay as they are; the sidebar group "Notizen" is renamed "Meetings". Boards: canvas "Sokki app", page "Offen", `Notizraum-A-Reinschluepfen` and `Eingang-A-Seitenleiste`.

**Built (2026-12-02, branch `t3/notizraum-obsidian-ersetzen`):** the build scope above, as described in MEETINGS.md "The notes space". Choices made while building, each the smallest that does the job:

- **Folder default:** the Obsidian vault opened last (Obsidian's own `obsidian.json`), else `~/Documents/Notizen`; kept in `notes_space_dir` once chosen, so the space never moves by itself. Reason: Robin's words "in Sokki in Obsidian reinschlüpfen" and "Sokki does the step itself" (AGENTS.md); a person without Obsidian gets a fresh folder. Test mode uses a folder inside the test app's data folder, never a real vault.
- **Watcher by polling** (0.7 s, `sokki_vault::Watcher`), not FSEvents: no new dependency, works the same on iCloud Drive and network shares, and needs no permission. One look at 1,000 notes in 20 folders stays far under the test's 500 ms bound (`polls_a_large_vault_quickly`).
- **Index in memory**, rebuilt from the files when the space opens; not written to `index.sqlite` yet, so Sokki's own ⌘K search (meetings, dictations) doesn't find vault notes. That is stage 2/3 ("one local workspace").
- **Delete** moves to the folder's `.trash`, where Obsidian keeps its own deleted files.
- **Editor:** CodeMirror 6 with a live-preview plugin of our own (marks hidden off the cursor's line), not TipTap/ProseMirror: CodeMirror edits the Markdown text itself, so the file stays exactly as typed (File over app); a rich-text model would re-serialize it.
- **Old standalone notes:** copied once into the folder as `<title>.md`; their records stay untouched. Robin had one such note on 2.12.

Measured (fake app, headless Chromium, 2.12.): click on "Notizen ⇧⌘N" to the space on screen 13–39 ms (`tests/notes-space.spec.ts`, "in and out at once").

---

## Sources
1. Steph Ango (Obsidian CEO), *File over app*: https://stephango.com/file-over-app
2. Steph Ango, *How I use Obsidian*: https://stephango.com/vault
3. Comparlify, *Obsidian Review 2026* (commercial license free since Feb 2025, plugin directory stats): https://comparlify.com/platform/obsidian
4. Skiln, *Obsidian Review 2026*: https://skiln.co/blog/obsidian-review-2026
5. Obsidian Forum, *Folders vs. linking vs. tags*: https://forum.obsidian.md/t/folders-vs-linking-vs-tags-the-definitive-guide-extremely-short-read-this/78468
6. Antone Heyward, *Obsidian Is TOO Complicated!*: https://productivematters.substack.com/p/obsidian-is-too-complicated
7. XDA Developers, *I used Obsidian wrong for a year, here's the folder setup that finally clicks*: https://www.xda-developers.com/used-obsidian-wrong-for-year-folder-setup-that-finally-clicks
8. MacMDViewer, *9 Best Note-Taking Apps for Mac in 2026 (Plain Markdown)*: https://macmdviewer.com/blog/best-markdown-note-apps-mac
9. Atlas Research (2026), *Linking & note structure in Obsidian: backlinks, MOCs vs folders*: https://laoujin.github.io/Atlas/research/2026-05-30-beginner-intermediate-obsidian-a-roadmap-for-a-developer-with-a-1-200-note-vault/linking-note-structure-backlinks-mocs-vs-folders
10. Obsidian Help, *Daily notes*: https://obsidian.md/help/plugins/daily-notes
11. Lifestack, *How to Use Obsidian: A Beginner's Guide for 2026*: https://lifestack.ai/blog/how-to-use-obsidian
12. PilotStack, *Obsidian Review (2026)*: https://www.pilotstack.in/obsidian-review
13. Dev Resources, *Best Obsidian Plugins in 2026* (`obsidian-releases` registry stats: 7,893 plugins, 150.2M downloads): https://devresourc.es/blog/best-obsidian-plugins
14. Quick Capture, *12 Best Obsidian Plugins in 2026 (Most Downloaded)*: https://quickcaptureobsidian.app/blog/best-obsidian-plugins
15. Code Culture, *Obsidian's Graph View Is Beautiful and Almost Completely Useless* (incl. Forte Labs 2022 survey 60% stat): https://www.codeculturestore.com/blogs/developer-culture/obsidian-graph-view-useful
16. UltraThink, *Obsidian alternative: too many plugins, and sync that costs*: https://tryultrathink.com/blog/obsidian-alternative
17. Atlas Workspace, *7 Simpler Obsidian Alternatives for Easier Note-Taking*: https://www.atlasworkspace.ai/blog/obsidian-alternatives-simpler
18. Try or Bye, *Obsidian Problems & Issues 2026*: https://www.tryorbye.com/products/obsidian
19. Shuvangkar Das, *Free Obsidian Starter Kit (6 Beginner Pain Points)*: https://shuvangkardas.com/obsidian-starter-kit
