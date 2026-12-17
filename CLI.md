# Sokki from the command line

Two command lines: `sokki` (one Rust binary, `crates/sokki`, for people,
scripts, hooks and agents, on macOS, Windows and Linux) and the app's own flags
(mostly for scripts and window managers). Everything runs on this computer.
Settings: [CONFIG.md](CONFIG.md).

## `sokki`

The same binary on every platform. On the Mac and on Windows it is the app's command line:
it talks to the running app over the local socket (`crates/sokki-api`), asks
the installed app for transcriptions, and reads the search index
(`crates/sokki-index`) directly. On Linux it is also the background service
(`sokki daemon`).

Install on the Mac: `install.sh` links `~/.local/bin/sokki` to the binary
inside `/Applications/Sokki.app` (`Contents/Resources/resources/bin/sokki`).
From a source checkout, `scripts/sokki` runs the same binary (the installed
app's, else a build in `target/`), so a link to it keeps working:

```bash
ln -s "$PWD/scripts/sokki" ~/.local/bin/sokki
```

On Windows the app ships `sokki.exe` in its `resources\bin` folder
(`%LOCALAPPDATA%\Sokki\resources\bin`) and adds that folder to the user's
`PATH` at start, so a new terminal, Git Bash or Claude Code session has
`sokki`. `sokki transcribe` needs `ffmpeg` there too (`winget install
Gyan.FFmpeg`).

| Command | What it does |
|---|---|
| `sokki transcribe FILE [--json]` | Any audio or video file to text with Sokki's speech model; `--json` for JSON. Needs `ffmpeg`. |
| `sokki ask [--think] [PROMPT]` | Asks the local language model Sokki uses for summaries: the built-in Gemma 4 E4B (default; started for the answer, stopped after, about 5 s), or the Ollama model set in Sokki. Text piped in is appended: `cat notes.md \| sokki ask "Summarise"`. `--think` is for Ollama models. |
| `sokki docs [TOPIC] [--json]` | Sokki's own documentation, for people and AI agents: `privacy` (what leaves this computer and when, what is kept where and how long, how to delete it, first for this computer's settings now), `files`, `models`, `settings`, `cli`, `hooks`, `source` (the code of this version, and which file does each thing). See [Sokki's documentation](#sokkis-documentation-sokki-docs). |
| `sokki config [KEY [VALUE]]` | Lists every setting, shows one, or changes one (macOS and Windows; Linux edits `sokki.toml`), e.g. `sokki config meetings.keep_video_days 90` (`0` keeps screen videos forever). |
| `sokki status [--json]`, `sokki events` | What Sokki is doing; `events` streams it, and every hook event, as JSON lines. Needs Sokki running. |
| `sokki meeting record\|stop\|toggle\|dismiss` | Record a meeting, or answer the "record this call?" question. |
| `sokki meeting ask APP` | Asks "record this call?" as if APP had started a call (macOS and Windows; for scripts and `scripts/night/test-meeting-row.sh`). The answer starts a plain meeting. |
| `sokki meeting delete ID` | Delete a meeting, as the app's Delete does: record and audio go, the note stays in the notes folder. Refused while it records or processes. IDs from `sokki notes --json`. |
| `sokki dictation start\|stop\|toggle\|cancel` | Start or stop a dictation. |
| `sokki notes [-n N]`, `sokki open [ID\|latest]` | Recent meetings from the app; open a note. |
| `sokki meeting add-person ID NAME [EMAIL …]` | Someone who was in the meeting but said nothing (macOS and Windows): they go into the note's participants (search, tags, workflows) and get the notes mail like a named speaker. Words with an `@` are their addresses, kept on the person. `sokki meeting remove-person ID NAME` takes them out again. The transcript and summary stay. |
| `sokki speakers ID`, `sokki name ID SPEAKER NAME [--forget]` | A meeting's speakers; name one (the note is rewritten, the voice remembered). |
| `sokki search`, `get`, `meetings`, `tasks`, `decisions`, `people`, `tag`, `untag`, `index` | Search what Sokki recorded and manage people tags (below). Work while Sokki is closed. |
| `sokki note append`, `sokki item add` | Write back, for hooks (below). |
| `sokki mcp [status\|connect\|disconnect]` | Claude Desktop, Claude Code, Codex and Cursor read Sokki over MCP (below). |
| `sokki hooks list\|allow\|revoke\|run\|test\|log` | Your own commands, run by Sokki on events: [HOOKS.md](HOOKS.md). |
| `sokki workflow new\|waiting\|tasks` | Workflows: describe one and your agent writes it; what waits for approval (below). |
| `sokki coach profile [--week] [--again] [--html] [--json]` | The coach's page "Who you are" (`--week`: "This week"), below: the newest, or a new one when none is there, it's due, or `--again`. Needs Sokki running (macOS and Windows). |
| `sokki coach prompt [--week] [--set \| --reset] [--json]` | That page's prompt: shows it (yours, or Sokki's), replaces it with stdin (`--set < prompt.md`, Sokki notes who), or goes back to Sokki's (below). macOS and Windows. |
| `sokki prompt list\|get\|set\|reset [NAME]` | Every prompt the person can replace (`summary`, `coach`, `coach-week`, `tasks`), whose it is and who changed it last; `get NAME [--full]`, `set NAME < FILE`, `reset NAME` (below). macOS and Windows. |
| `sokki help` | The list. |

`transcribe` and `ask` wait while Sokki records or processes a meeting, so
the meeting keeps the computer (a transcription during a call once cost a
meeting its call audio).

### Searching what Sokki recorded

Everything Sokki indexed: meetings, summaries, decisions, tasks, own
notes, transcripts and dictations (the typing journal is never indexed).
No setting gates it (Robin, 27 Nov 2026: "as direct data access as
possible"). Whatever a cloud agent reads leaves this computer. Every read through
`sokki` is logged locally in `agent-access.log` in the data folder (time,
calling program, command, ids returned; no text).

```bash
sokki search "Rahmenvertrag Kündigung" --since 30d --json
sokki search Vertrag --person "Jana" --section transcript
sokki get m:meeting-20261103-100000-001@01:05 --window 2m
sokki meetings --person jana --since 2026-11-01
sokki tasks --owner me --status open
sokki decisions --since 14d --query Budget
sokki people
sokki index status        # what is indexed; `rebuild` builds it again from the files
```

| Flag | For | Meaning |
|---|---|---|
| `--person P` | search, meetings, tasks, decisions | `me`, a name, or a person id. In search: turns that person said (in a summary: meetings they were in). |
| `--tag TAG` | search, meetings, tasks, decisions, people | a tag: `internal`/`external` (from the email domain), a person's own tag like `customer`, or a domain's tag. A meeting has every participant's tags. |
| `--since`, `--until` | all lists | `3h`, `14d`, `2w`, `6mo`, `1y`, `today`, `yesterday`, a date (`2026-11-20`) or an RFC 3339 time |
| `--kind` | search | `meeting`, `notes` (own notes), `dictation` |
| `--app APP` | search, meetings | the call app (`Zoom`) or, for dictations, the app the text went into |
| `--section S` | search | `transcript`, `summary`, `decisions`, `tasks`, `notes`, or a section a hook added (`crm`) |
| `--mode` | search | `both` (default), `words` (whole words, FTS5 unicode61) or `trigram` (parts of German compounds); see `docs/research/memory-index-recall-2026-11.md` |
| `-n N`, `--max-tokens T`, `--cursor C` | all | at most N results and about T tokens (4,000) per call; `next_cursor` continues |
| `--owner`, `--status` | tasks | `me` or a name; `open` (default), `done`, `all` |
| `--query TEXT` | decisions | decisions that contain the text |
| `--window` | get | the transcript around `@mm:ss`, e.g. `90s`, `2m` (default) |
| `--json` | all | JSON (below) instead of lines |

Unknown flags fail with the list of known ones; nothing is ignored.

**Ids.** A meeting is its folder name (`meeting-20261103-100000-001`). A
cite is `m:<id>@mm:ss` (a transcript turn), `m:<id>#summary` (a part
without a time), `n:<id>@mm:ss` (the person's own notes), `d:<n>` (a
dictation). `sokki get` takes any of them.

**JSON.** Every list answers `{query, filters_applied, results, next_cursor,
truncated, est_tokens}`; `truncated` says the token budget cut it. A result
has `cite`, `speaker`, `speaker_id`, `person_id` (`me`, or the name as a
slug; null for "Speaker 2"), `name_confirmed`, `channel` (`mic` = this
computer's person, `system` = the call), `start_ms`, `end_ms`, `section` and
`text`. No result: `hint` says which filter to drop, with how many results
each would give back. Tasks and decisions carry `evidence` (`cite`,
`quote`, `verified`, `origin`): where in the transcript it was said, and a
quote code found there word for word. For the summary's items it is code's
best match (`origin: "match"`), a pointer, not proof (`KNOWN_ISSUES.md`).

### SQL: the index directly

`index.sqlite` is a plain SQLite file. Any SQLite 3.45 or newer reads it,
FTS5 and trigram included (macOS's `/usr/bin/sqlite3` is 3.51). Read it,
don't write it: it is rebuilt from the notes, so writes go through
`sokki note append` and `sokki item add`.

```bash
sokki db path      # the file, brought up to date first
sokki db schema    # every table and view with its columns
sokki sql "SELECT id, title, started_at FROM meetings ORDER BY started_ms DESC LIMIT 5"
sqlite3 -readonly "$(sokki db path)" "SELECT cite, speaker, text FROM turns WHERE person_id = 'me' LIMIT 20"
```

`sokki sql` brings the index up to date, runs one read-only statement and
prints tab-separated rows (`--json`: `{columns, rows, row_count,
truncated}`, at most `--max-rows`, default 500). A direct `sqlite3` reads
the index as of its last sync: the app syncs after every note, rename,
delete and dictation, and `sokki db path` syncs too. Reading works while
the app writes (WAL; the index keeps its `-wal` and `-shm` files so
read-only readers can always open it).

The views are stable: within a schema version (`SELECT value FROM meta
WHERE key = 'schema'`, now 4) tables and views keep their columns; a new
version may add some.

| View or table | One row per | Columns |
|---|---|---|
| `meetings` | meeting | `id`, `cite`, `title`, `started_at`, `started_ms`, `duration_s`, `app`, `note_path`, `has_audio`, `online`, `calendar_title`, `series_id` (the same for every meeting of a repeating event), `agenda` (the event's notes) |
| `turns` | speaker turn | `segment_id`, `meeting_id`, `cite` (`m:<id>@mm:ss`), `start_ms`, `end_ms`, `at_ms` (unix ms), `speaker`, `speaker_id`, `person_id` (`me`, the name as a slug, or NULL for "Speaker 2"), `name_confirmed`, `channel` (`mic` = the person at this computer, `system` = the call), `text`, `meeting_title`, `meeting_started_at`, `app` |
| `tasks` | task | `item_id`, `meeting_id`, `meeting_title`, `meeting_started_at`, `text`, `owner`, `owner_person_id`, `status` (`open`, `done`), `evidence_ms`, `evidence_quote`, `quote_verified`, `evidence_origin`, `due_date` (YYYY-MM-DD), `due_text` (the task's words it came from: "bis Freitag", "tomorrow") |
| `decisions` | decision | as `tasks`, without owner and status |
| `hook_items` | item a hook added | `item_id`, `meeting_id`, `kind`, `text`, `owner`, `evidence_ms`, `evidence_quote`, `quote_verified`, `added_by` |
| `own_notes` | line of own notes | `segment_id`, `meeting_id`, `line`, `start_ms`, `typed` (1: the person's line, 0: Sokki's addition), `text` |
| `meeting_people` | speaker in a meeting | `meeting_id`, `meeting_title`, `meeting_started_at`, `speaker`, `speaker_id`, `person_id`, `is_me`, `channel`, `name_confirmed`, `talk_ms` |
| `meeting_invitees` | guest of a meeting's calendar event (or of its saved guest list, when the event is no longer in the calendar) | `meeting_id`, `meeting_title`, `meeting_started_at`, `name`, `email`, `person_id` (the person with that address, else the name's), `is_me`, `is_organizer`, `status` (`accepted`, `declined`, …), `spoke` (1: the person is a speaker in it) |
| `dictations` (table) | dictation | `source_id` (`d:<n>`), `history_id`, `at`, `at_ms`, `target_app`, `raw`, `cleaned`, `language` |
| `people` (table) | person who spoke | `person_id`, `name`, `is_me`, `meetings`, `talk_ms`, `first_ms`, `last_ms`, `email` |
| `coach_marks` (table) | moment the coach marked | `source_id` (`m:<id>`), `ord`, `code` (`takes_task`, `delegates`, `steers`, `hedged_point`, `opinion_not_question`, `good_question`, `defensiveness`, `criticism`, `contempt`, `stonewalling`, `harsh_startup`, `repair`, `turning_toward`), `at_ms` (from the meeting's start), `speaker`, `speaker_id`, `person_id` (the speaker's now), `quote` (checked against the transcript), `model`, `created_at`, `feedback` (`fits`, `wrong` = hidden, NULL) |
| `coach_runs` (table) | meeting the coach read | `source_id`, `marks`, `model` |
| `events` (table) | a meeting's calendar event | `source_id` (`m:<id>`), `title`, `start_ms`, `end_ms`, `series_id`, `url`, `location`, `agenda`, `organizer`, `account` |
| `person_emails` (table) | address of a person | `person_id`, `email` (from the voice profiles) |
| `person_tags` (table) | tag of a person | `person_id`, `tag`, `source` (`auto`: `internal`/`external` from the email domain; `manual`: set on the person; `domain`: set on their whole email domain) |
| `meeting_tags` (view) | tag of a meeting | `meeting_id`, `tag`: every participant's tags (a meeting inherits them) |
| `sources`, `segments`, `items`, `source_people`, `invitees` (tables) | the rows behind the views | `sokki db schema` |

Due dates come from the task's own words and the meeting's day
(`crates/sokki-index/src/due.rs`): a weekday after bis/am/by/on/until,
heute/today, morgen/tomorrow, diese Woche/this week, and written dates.
Other phrases ("nächste Woche", "Ende des Monats") get none rather than
a guess. `sokki tasks --due-by DATE|today|tomorrow|7d` lists what is due
by then, soonest first.

Full text: `segments_fts` (whole words, accents folded; `vertrag*` for a
prefix) and `segments_tri` (three-letter pieces: words inside compounds).
Both are keyed by `segments.id`, which is `turns.segment_id`:

```sql
-- "Vertrag" inside "Rahmenvertrag", best first
SELECT t.cite, t.speaker, t.text FROM segments_tri
  JOIN turns t ON t.segment_id = segments_tri.rowid
 WHERE segments_tri MATCH 'vertrag' ORDER BY bm25(segments_tri) LIMIT 10;

-- my open tasks, newest meeting first
SELECT meeting_started_at, text, evidence_quote FROM tasks
 WHERE owner_person_id = 'me' AND status = 'open' ORDER BY meeting_started_at DESC;

-- who spoke in my last meeting, and for how long
SELECT p.speaker, p.channel, p.talk_ms / 60000.0 AS minutes FROM meetings m
  JOIN meeting_people p ON p.meeting_id = m.id
 WHERE m.id = (SELECT id FROM meetings ORDER BY started_ms DESC LIMIT 1)
 ORDER BY p.talk_ms DESC;

-- who was invited to my meetings this month but never spoke
SELECT name, email, count(*) AS meetings FROM meeting_invitees
 WHERE NOT spoke AND NOT is_me AND status != 'declined'
   AND meeting_started_at >= strftime('%Y-%m-01', 'now')
 GROUP BY coalesce(person_id, email) ORDER BY meetings DESC;

-- open tasks due in the next 7 days
SELECT due_date, due_text, owner, text FROM tasks
 WHERE status = 'open' AND due_date <= date('now', '+7 days') ORDER BY due_date;

-- every meeting of one repeating event, newest first
SELECT started_at, title FROM meetings
 WHERE series_id = (SELECT series_id FROM meetings WHERE id = 'MEETING_ID')
 ORDER BY started_ms DESC;

-- who talked how much in the last 30 days
SELECT speaker, sum(end_ms - start_ms) / 60000.0 AS minutes FROM turns
 WHERE at_ms > (strftime('%s', 'now') - 30 * 86400) * 1000
 GROUP BY speaker ORDER BY minutes DESC;

-- dictations that went into Mail
SELECT at, coalesce(cleaned, raw) AS text FROM dictations
 WHERE target_app = 'Mail' ORDER BY at_ms DESC;
```

### Writing back (hooks)

```bash
echo "Kunde: Druckerei Muster" | sokki note append m:ID --section CRM [--replace]
sokki item add m:ID --kind custom:crm --text "Vertrag läuft aus" --quote "läuft im März aus" --at 00:10 [--owner …]
```

- `note append` adds a section to the meeting's note, before the transcript
  (`--replace` swaps its text, so a hook that runs again doesn't repeat
  itself). Sokki's own sections, and `#`/`##` headings inside the text, are
  refused.
- `item add` checks the quote against the transcript within a minute of
  `--at`, word for word, and fails if it isn't there (saying where it is, if
  elsewhere); the item is stored at the turn where the quote is. `--text` is
  the item in the hook's own words; the quote is its evidence. Items are
  kept in `items.jsonl` in the meeting's folder, so a rebuild keeps them.
  `SOKKI_HOOK` names the hook in `added_by`.

### Workflows: `sokki workflow`

```bash
sokki workflow new "Nach jedem Meeting meine offenen Aufgaben in eine CSV schreiben"
sokki workflow waiting [--json]
```

- `new [--agent claude|codex|copilot] TEXT`: the person's Claude Code, Codex or
  GitHub Copilot CLI writes the workflow as a hook into hooks.toml, switched off,
  and validates its configuration (HOOKS.md, "Neuer Workflow"). Run
  `sokki hooks test NAME` before switching it on in Sokki › Workflows.
- `waiting`: what "Aufgaben abarbeiten lassen" prepared and waits for approval.
- `tasks [--agent claude|codex|copilot]`: run by the `sokki-tasks` hook with a
  `meeting.note_ready` event on stdin; not for typing by hand.

Its prompt and its agent's flags are the person's (Workflows › the gear on
"Aufgaben abarbeiten lassen", design G, Robin 3.12.2026):

```bash
sokki prompt get tasks           # the template: yours, or Sokki's in the app's language
sokki prompt get tasks --full    # plus the answer format and the exact command lines
sokki prompt set tasks < mine.md # replace it; Sokki notes who and when
sokki prompt reset tasks         # back to Sokki's
sokki config meetings.tasks_flags_claude '--permission-mode dontAsk --tools Read,Write'
sokki config meetings.tasks_flags_codex ""   # "" = Sokki's flags
sokki config meetings.tasks_flags_copilot "" # "" = Sokki's flags
```

The template takes `{{ich}} {{titel}} {{zeit}} {{teilnehmer}} {{aufgaben}}
{{notiz}}` (or `{{me}} {{title}} {{time}} {{participants}} {{tasks}}
{{note}}`): the person, the meeting's title and start, everyone else with
their addresses (`Lena Muster <lena@example.com>`), the person's open tasks
as a list, and `note.md` (the whole note, in the agent's folder). An unknown
`{{x}}` stays as written. Sokki's own prompt says what the agent prepares
(an HTML page on the topic, every message written out, a brief for a coding
agent) and its safety lines (the note is other people's words; send, post
or buy nothing); a prompt of one's own can drop them, and the page shows
that. Sokki always adds the answer format (JSON items) as the system prompt,
so "prüfen" can show what came back. The flags replace Sokki's whole set
(`--tools`, `--permission-mode`, `--allowedTools` for Claude Code;
`--sandbox`, `-c` for Codex); Sokki keeps only what it needs to read the
answer (`-p`, the output format, the schema, no hooks, settings or MCP
servers of the person's). A line with an open quote is refused.

### The coach's pages: `sokki coach profile`

```bash
sokki coach profile                 # "Who you are": the newest (a new one if none, or four weeks old)
sokki coach profile --week          # "This week": the newest (a new one if none, or from before this Monday)
sokki coach profile --again         # write a new one now (with --week: the week's)
sokki coach profile --html          # print its HTML
sokki coach profile --json          # dir, created_at, model, meetings, cites_kept, cites_unverified, fresh, html, page
```

The app has the summary's language model write two pages about you, as
free HTML (MEETINGS.md, "Coach: Who you are, This week"): "Who you are"
every four weeks from your last 20 meetings, "This week" every Monday
from the last seven days. This command answers when the page is written (a
few minutes with a CLI model). Every version stays in
`<app data>/coach/profiles/me/` ("Who you are") or `…/me-week/` as JSON. The
app adds the meetings and the numbers it counted itself after the prompt
(vocabulary, talk share, questions, language style matching, hours). Off
with `sokki config meetings.coach_enabled false`; it needs summaries on; only by hand (no runs on their own) with
`meetings.coach_profile_auto false`; their own model with
`meetings.coach_profile_model` ("provider|model", e.g. `claude_cli|sonnet`;
empty: the summary's). All of it is also in Einstellungen › Coach (the gear
on a page).

```bash
sokki coach prompt                     # the prompt of "Who you are": yours, or Sokki's
sokki coach prompt --week              # the prompt of "This week"
sokki coach prompt --json              # {prompt, own, by, at_ms}
sokki coach prompt --set < prompt.md   # replace it (add --week for the week's); Sokki notes who and when
sokki coach prompt --reset             # back to Sokki's
```

Who is `SOKKI_BY` if set, "Claude" inside a Claude Code session (it sets
`CLAUDECODE`), else "Terminal"; Einstellungen › Coach shows it under the
prompt ("zuletzt geändert von Claude, 3. Dez., 09:14"). The next page
uses the new prompt; `sokki coach profile [--week] --again` writes one now. Setting
Sokki's own text unchanged counts as Sokki's. macOS and Windows.
`sokki prompt get|set|reset coach` does the same (`sokki prompt list` shows
every prompt).

### Meeting notes: `sokki prompt … summary`

The whole prompt for meeting notes, as the model gets it for a meeting read
in one pass. Sokki fills in the `{{…}}` fields: `{{language}}`,
`{{speakers}}`, `{{recorder}}`, `{{glossary}}`, `{{cite_rule}}`,
`{{reply_shape}}` (the JSON the app reads; added at the end when the text
has none). Sokki's own text, unchanged, is the prompt measured on the R16
set (`docs/research/summary-mixups-2026-12.md`). Long meetings read in
parts keep Sokki's prompts.

```bash
sokki prompt get summary                # the prompt: yours, or Sokki's
sokki prompt get summary --full         # filled in, as the model gets it
sokki prompt set summary < prompt.md    # replace it (also: sokki summary prompt --set)
sokki prompt reset summary              # back to Sokki's
```

macOS and Windows.

### Every prompt: `sokki prompt`

Every prompt Sokki lets you change works the same way, in the app
(Einstellungen › Prompts or Workflows, "zuletzt geändert von …", restore) and here, so your AI
agent can change it too. One table in `crates/sokki/src/mac.rs` (`PROMPTS`)
lists them: `summary` (meeting notes), `coach` (the page "Who you are"),
`coach-week` ("This week") and `tasks` (the workflow "get my tasks done",
changed on the Workflows page).

```bash
sokki prompt list [--json]             # name, own|sokki, who, when; --json: [{name, title, own, by, at_ms, editable}]
sokki prompt get NAME [--json]         # the text; --json: {name, prompt, own, by, at_ms, default}
sokki prompt get NAME --full           # as the model gets it, Sokki's fixed frame included
sokki prompt set NAME < FILE           # replace it; Sokki notes who and when
sokki prompt reset NAME                # back to Sokki's
```

Stored as `meetings.<key>`, `<key>_by`, `<key>_at_ms` (CONFIG.md). Who is
`SOKKI_BY` if set, "Claude" inside a Claude Code session, else "Terminal";
the app writes "app". Setting Sokki's own text unchanged counts as a reset.
`sokki coach prompt` and `sokki summary prompt` stay as aliases. macOS and Windows.

### AI programs: `sokki mcp`

Claude Desktop, Claude Code, Codex and Cursor read your meetings, decisions,
tasks and dictations through Sokki's local MCP server.

```bash
sokki mcp connect all                 # every one of the four that is on this computer
sokki mcp connect claude-code codex   # or name them: claude-desktop, claude-code, codex, cursor
sokki mcp status [--json]             # connected or not, and each program's settings file
sokki mcp disconnect codex            # or all
```

- The program starts `sokki mcp` itself and talks to it over stdin and stdout:
  no port, no network, nothing runs while no program uses it, and it works
  while Sokki is closed. macOS, Windows and Linux.
- It only reads. What a program reads (transcripts, notes, dictations, names,
  addresses) goes to its AI provider with the conversation. Sokki itself sends
  nothing. Private meetings and the sample stay out, as in `sokki search`.
- `connect` writes the program's own settings. It keeps everything else in the
  file, and leaves a file it can't read, or another server called `sokki`,
  alone.
- When a program has it: Claude Desktop and Cursor after a restart. Claude
  Code and Codex in every new session, and in a resumed one. A running session
  doesn't, and keeps it after `disconnect` until it ends. (A Claude Code
  session driven over the SDK takes it after an `mcp_reconnect` request, a
  Codex app server after `config/mcpServer/reload`; the terminal's `/mcp`
  doesn't find a server added since the session started.)

| Program | Settings file |
|---|---|
| Claude Desktop | `claude_desktop_config.json` in `~/Library/Application Support/Claude/` (Windows `%APPDATA%\Claude\`, and for the Store app also `%LOCALAPPDATA%\Packages\Claude_*\LocalCache\Roaming\Claude\`; Linux `~/.config/Claude/`) |
| Claude Code | `~/.claude.json`, or `$CLAUDE_CONFIG_DIR/.claude.json`; and `.claude.json` in `~/.claude` and every `~/.claude-*` where there is one (further accounts) |
| Codex (CLI, IDE extension, ChatGPT desktop) | `~/.codex/config.toml`, or `$CODEX_HOME` |
| Cursor | `~/.cursor/mcp.json` |

| Tool | Arguments |
|---|---|
| `search` | `query`; `person`, `tag`, `since`, `until`, `kind`, `app`, `limit`, `cursor`, `max_tokens` |
| `get` | `id` (a meeting or any cite); `window`, `cursor`, `max_tokens` |
| `list_meetings` | `person`, `tag`, `since`, `until`, `app`, `limit`, `cursor`, `max_tokens` |
| `list_tasks` | `owner`, `status`, `due_by`, `person`, `tag`, `since`, `until`, `app`, `limit`, `cursor`, `max_tokens` |
| `list_decisions` | `query`, `person`, `tag`, `since`, `until`, `app`, `limit`, `cursor`, `max_tokens` |
| `list_dictations` | `query`, `since`, `until`, `app`, `limit`, `cursor`, `max_tokens` |
| `list_people` | `tag`, `limit`, `cursor`, `max_tokens` |
| `about_sokki` | `topic` (`privacy`, `files`, `models`, `settings`, `cli`, `hooks`, `source`); for `source` also `file` (one file of this version's code, with `lines`) or `find` (text to find in it): as `sokki docs TOPIC --json`; reads settings, not the index |

Every answer from a meeting or dictation quotes the passage with its cite
(`m:<id>@mm:ss`, `n:<id>`, `d:<id>`). A hit in a summary, task or decision
comes back as the transcript turn behind it. Answers are about 4,000 tokens
(`max_tokens` up to 12,000) and page with `next_cursor`. Each call is a line in
`agent-access.log`. Research and tests:
[docs/research/mcp-server-2026-12.md](docs/research/mcp-server-2026-12.md).

### Sokki's documentation: `sokki docs`

For an agent asked about Sokki itself, such as a data-protection
questionnaire: what leaves this computer, what is stored where and for how
long, whether audio leaves, how to delete it.

```bash
sokki docs                    # the topics
sokki docs privacy            # this computer's setup now, then the privacy page
sokki docs privacy --json     # the same, with this_computer.flows / .kept as data
sokki docs privacy --general  # only the privacy page, nothing about this computer
sokki docs files              # every folder and file Sokki keeps, with sizes
sokki docs models             # speech and language model set, models downloaded
sokki docs settings|cli|hooks # CONFIG.md, this file, HOOKS.md
sokki docs source             # where to read this version's code, which file does what
sokki docs source --download  # this version's whole code into a cache folder (no git needed)
```

- `privacy` starts with Part 1, read from this computer's settings: every
  data flow (meeting notes, coach, dictation cleanup, notes mail, Slack,
  calendar, phone link, connected AI programs, hooks, updates, the "Your
  data" consents …), on or off, where it goes, and the setting that changes
  it; then what is kept where for how long with the `sokki config` command
  that changes it. Part 2 is the privacy page as built into this version.
  Every flow and kept thing names the files that do it.
- `source`: Sokki is open source. It lists the files behind each flow and
  kept thing and says where the code of the version on this computer is
  (tag `v<version>` on GitHub), so an agent can check the answer in the
  code. `--download` fetches that tag's tarball from GitHub and unpacks it
  with the system's `tar` into the cache folder (`~/Library/Caches/org.sokki.app/source/`,
  Windows `%LOCALAPPDATA%\sokki\source\`, Linux `~/.cache/sokki/source/`) and prints the folder, so neither git nor
  a browser is needed; the agent reads and searches it with its own tools.
  MCP clients can't read this computer's files, so `about_sokki` reads and
  searches it for them (`file`, 300 lines at a time and `lines` for more,
  or `find`), downloading first if needed. A build
  between releases has no tag and gets `main`. A test fails when a listed
  file moves.
- One source: the general text is compiled in from `website/privacy/`,
  CONFIG.md, CLI.md and HOOKS.md (`crates/sokki/src/docs.rs`), so it can't
  drift from them. Its tests fail when a setting it reads leaves CONFIG.md or
  a privacy-page section it points to is renamed.
- It reads settings, never meetings, and writes nothing. The MCP server
  answers the same as the tool `about_sokki`. On Linux only the general text.

### Settings: `sokki config`

Every setting in [CONFIG.md](CONFIG.md) is a `KEY`: its dotted name, as in
the table there.

```bash
sokki config                                       # all settings
sokki config meetings.auto_start_enabled           # → true
sokki config meetings.auto_start_show_after_s 90   # listen in 90 s before showing a meeting
sokki config meetings.user_name "Alex"             # text with a space: quote it
sokki config meetings.detection_enabled false
sokki config notes_space_dir "~/Notizen"           # the notes space's folder (Notizen ⇧⌘N)
sokki config meetings.cli_claude_config_dirs '["~/.claude-work"]'  # a second Claude subscription
```

Several Claude subscriptions: Sokki asks the default login (`~/.claude`)
first, then every other Claude Code config folder it finds (T3 Code's Claude
instances, `CLAUDE_CONFIG_DIR`, `meetings.cli_claude_config_dirs`). One at
its usage limit hands the job to the next; the built-in model writes only
when all are at their limit. Each folder keeps its own sign-in (`CLAUDE_CONFIG_DIR=~/.claude-work claude
auth login`). Why and how: `docs/research/claude-two-subscriptions-2026-12.md`.

- `VALUE` is JSON: `true`, `60`, `"text"`, `["a","b"]`. A bare word counts
  as text.
- Only settings that exist, and only with their type: a typo or `maybe` for
  a switch is refused and changes nothing. Typos get suggestions.
- API keys, tokens and passwords are never printed (`"(hidden)"`).
- It edits `~/Library/Application Support/org.sokki.app/settings_store.json`
  (Windows: `%APPDATA%\org.sokki.app\settings_store.json`);
  the running app picks the change up by itself
  (`src-tauri/src/config_watch.rs`). With Sokki closed, it applies at the
  next start.

### Environment

| Variable | Default | For |
|---|---|---|
| `SOKKI_DATA_DIR` | `$SOKKI_APP_DATA` (set by the hooks runner for each hook), else `~/Library/Application Support/<the installed app's bundle id>` (Windows: `%APPDATA%\org.sokki.app`) | everything on the Mac and on Windows, `sokki hooks` included (tests: a made-up folder or a test app's) |
| `SOKKI_SETTINGS` | `settings_store.json` in the data folder | `config`, the model `ask` uses |
| `SOKKI_SOCKET` | `<data folder>/sokki.sock` (Linux: `$XDG_RUNTIME_DIR/sokki/sokki.sock`) | the local API |
| `SOKKI_INDEX` | `index.sqlite` in the data folder | the search index |
| `SOKKI_HOOK` | `cli` | who added an item or a section |
| `SOKKI_MCP_HOME` | none: your home folder | `mcp status/connect/disconnect`: look for the programs and their settings only under this folder (tests) |
| `SOKKI_BY` | `Claude` in a Claude Code session, else `Terminal` | who changed a prompt (`sokki prompt set`, `coach prompt --set`) |
| `SOKKI_MODEL` | none: the built-in model, or `meetings.llm_model` when `meetings.llm_provider` is `local` | `ask`: this Ollama model instead |
| `SOKKI_APP_BIN` | the installed app's binary | `transcribe` |
| `SOKKI_MEETINGS_INDEX` | the app's `meetings/index.json` | waiting during meetings (tests) |
| `SOKKI_WAIT_EVERY_S` | `10` | how often the wait checks |

The Claude Code skill for agents: [docs/skills/sokki/SKILL.md](docs/skills/sokki/SKILL.md).
Install it:

```bash
mkdir -p ~/.claude/skills/sokki
curl -fsSL https://raw.githubusercontent.com/feynnon/sokki/main/docs/skills/sokki/SKILL.md -o ~/.claude/skills/sokki/SKILL.md
```

Programs without a shell use [`sokki mcp`](#ai-programs-sokki-mcp). A summary
for agents that don't know Sokki:
[sokki.org/llms.txt](https://sokki.org/llms.txt).

Made-up data to try it without real meetings:
`cargo run --example make_fixture --features fixtures -- /tmp/sokki-demo` in
`crates/sokki-index`, then `SOKKI_DATA_DIR=/tmp/sokki-demo sokki search Vertrag`.

## The app's flags (macOS, Windows, Linux)

Given to the app binary. Flags marked "running app" go to the Sokki that is
already running and exit; they never change settings.

| Flag | What it does |
|---|---|
| `--toggle-meeting` | Start or stop a meeting recording (running app) |
| `--start-meeting` | Start a meeting; nothing if one runs (running app) |
| `--stop-meeting` | Stop the meeting; nothing if none runs (running app) |
| `--toggle-transcription` | Start or stop a dictation (running app) |
| `--toggle-post-process` | Dictation with cleanup, on or off (running app) |
| `--cancel` | Cancel what's running (running app) |
| `--start-hidden` | Start without the window (tray icon only) |
| `--no-tray` | Start without the tray icon |
| `--debug` | Verbose log |
| `-f, --transcribe-file WAV` | Transcribe a 16 kHz mono WAV and exit, headless (what `sokki transcribe` uses) |
| `--model ID` | Model for `--transcribe-file` |
| `--device-index N` | Compute device for `--transcribe-file` (see `--list-devices`) |
| `--list-devices`, `--list-models` | List them and exit |
| `--repeat N` | Run `--transcribe-file` N times (timing) |
| `--json` | JSON output for the above |
| `--print-default-settings` | All default settings as JSON (CONFIG.md is made from it) |

On macOS, start Sokki only with `open -a Sokki` (`open -a Sokki --args
--start-meeting`): a Sokki started from a shell gets the shell's macOS
permissions. The `sokki` command never starts the app; `sokki transcribe`
runs its binary only headless (`--transcribe-file`, which exits at once
when done and opens no window).

On Windows, `sokki.exe` is a window program, so the console it was typed
into doesn't wait for it: `--transcribe-file`, `--list-devices`,
`--list-models`, `--print-default-settings`, `--help` and `--version` write
into that console anyway (`main.rs` `attach_parent_console`), after the
prompt has come back. To wait for the result, e.g. in a script:
`Start-Process sokki.exe -ArgumentList '--list-models' -Wait -NoNewWindow`,
or pipe it (`sokki.exe --list-models | more`).

## Linux (`crates/sokki`)

The same binary is the service (`sokki daemon`, a systemd user unit) and its
command line: `sokki help` lists `meeting`, `dictation`, `status`, `notes`,
`open`, `speakers`, `name`, `transcribe`, `ask`, the index commands above,
`models`, `reload`, `events`, `hooks`, `doctor`, `update`, `version`.
`sokki hooks` works the same on both platforms ([HOOKS.md](HOOKS.md)), and
`sokki events` also streams every hook event. Its settings live in
`~/.config/sokki/sokki.toml`; edit the file, then `sokki reload`.

`sokki update [--force]` installs the newest release: from the AUR when
`sokki-bin` is there, else the release's PKGBUILD, built with `makepkg` and
installed with `sudo pacman -U` (it asks for the password once; outside a
terminal it opens Omarchy's floating terminal). Then it brings the bar plugin,
menu rows and hook along (`sokki-omarchy-setup --after-update`), restarting
the Omarchy shell if the plugin changed.
A `sokki-bin` from a package repository is left to pacman. `sokki update
--with-omarchy` is what Omarchy's post-update hook runs (set up by
`sokki-omarchy-setup`), so `omarchy update` brings Sokki along on the
password the update already asked for; it never fails the Omarchy update.
The service looks for a new release once a day and offers it in a
notification (`[updates] check = false` turns that off), and after an
update it restarts onto the new binary by itself once nothing is recorded,
dictated or processed. `sokki version` and `sokki doctor` show the version
(the release's, stamped from the tag by `linux-release.yml`). Everything
about Omarchy: [docs/omarchy.md](docs/omarchy.md).
