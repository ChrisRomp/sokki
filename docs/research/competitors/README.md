# Competitors: one file per app, feature matrix, gap list

Checked 5 Dec 2026. Each app's file lists every feature found, with tier, platforms, local vs
cloud, licence and sources. The facts come from vendor pages, docs, changelogs, GitHub READMEs
and issues, all fetched on 5 Dec. The Sokki column comes from `README.md`, `CONFIG.md` and
`MEETINGS.md` on `meetings` (8fac91c0b, 0.2.119). Prices and plans change often: re-check an app
before quoting it after March 2027.

**Task (Robin, 5 Dec 2026):** "ausführliche competitor liste … features von denen rausschreiben,
auch, damit wir wissen was wir als nächstes tacklen wollen würden." The market overview from
3 Dec (`../competitors-2026-12.md`) stays as the short version for the launch texts.

**Why this exists:** On 5 Dec a first answer to a tester called "meetings without a bot" an edge.
Wispr Flow, OpenWhispr and MacWhisper all have it, and so do 17 of the 20 apps here. **Before
anyone claims an edge, look it up in the matrix.**

**Keeping it current:** the release manager updates the Sokki entry in `matrix.json` at each
release that changes a row, then runs `scripts/gen_competitor_matrix.py`. The CEO re-checks the
other apps.

## Apps

| Kind | Apps |
|---|---|
| Dictation, cloud | [Wispr Flow](wispr-flow.md), [Aqua Voice](aqua-voice.md), [Willow](willow.md) |
| Dictation, local | [Superwhisper](superwhisper.md), [Spokenly](spokenly.md), [VoiceInk](voiceink.md), [Handy](handy.md), [MacWhisper](macwhisper.md) |
| Meetings, cloud | [Granola](granola.md), [Otter](otter.md), [Fathom](fathom.md), [Fireflies](fireflies.md), [tl;dv](tldv.md), [Jamie](jamie.md), [Krisp](krisp.md) |
| Meetings, local | [Meetily](meetily.md), [Yogurt](yogurt.md), [Anarlog (ex-Hyprnote)](anarlog.md) |
| Both, local | [OpenWhispr](openwhispr.md), [Muesli](muesli.md) |
| Next door (planner, 10 Dec) | [Woday](woday.md) |

Spotted but not yet written up: [Talat](https://talat.app) (local Mac meeting notes, $49–99
once, TechCrunch 24 Mar 2026), [Daisy](https://mydaisy.io) (Apache-2.0, meetings and dictation on
Apple silicon, free beta), [HushScribe](https://hushscribe.app) (MIT, local meeting
transcription, small).

## Feature matrix

✓ yes · Pro = paid tier only · ~ partly · β beta · – no · ? not found. Details and sources are in
each app's file.

<!-- MATRIX:START -->
| Feature | Sokki | Wispr Flow | Superwhisper | Aqua Voice | Willow | Spokenly | OpenWhispr | MacWhisper | VoiceInk | Handy | Granola | Otter | Fathom | Fireflies | tl;dv | Meetily | Muesli | Yogurt | Anarlog (ex-Hyprnote) | Jamie | Krisp |
|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|
| **Platforms** | | | | | | | | | | | | | | | | | | | | | |
| Mac | ✓ | ✓ | ✓ | ✓ | ✓ | ✓ | ✓ | ✓ | ✓ | ✓ | ✓ | ✓ | ✓ | ✓ | ✓ | ✓ | ✓ | ✓ | ✓ | ✓ | ✓ |
| Windows | β | ✓ | ✓ | ✓ | ✓ | ✓ | ✓ | – | – | ✓ | ✓ | ✓ | ~ | ✓ | ✓ | ✓ | – | ✓ | β | ✓ | ✓ |
| Linux | ~ | – | ? | ~ | – | ✓ | ✓ | – | – | ✓ | – | – | ? | – | – | ✓ | – | ✓ | β | – | – |
| iOS | – | ✓ | ✓ | ✓ | ✓ | ✓ | ✓ | ✓ | β | – | ✓ | ✓ | ✓ | ✓ | ✓ | – | ~ | β | β | ✓ | ✓ |
| Android | – | ✓ | ✓ | ✓ | ✓ | ✓ | – | – | – | – | ✓ | ✓ | ? | ✓ | ✓ | – | – | – | β | ✓ | ✓ |
| Web app | – | – | – | – | – | ~ | ~ | – | – | – | ~ | ✓ | ✓ | ✓ | ✓ | – | – | – | ~ | ~ | ~ |
| **Privacy and account** | | | | | | | | | | | | | | | | | | | | | |
| Account required | – | ? | ? | ? | ? | – | – | – | – | – | ✓ | ✓ | ✓ | ✓ | ✓ | – | – | – | – | ✓ | ✓ |
| Trains on your data by default | – | ✓ | – | ? | – | – | – | – | – | – | ✓ | ✓ | ✓ | – | – | – | ? | – | – | – | – |
| **Dictation** | | | | | | | | | | | | | | | | | | | | | |
| Dictation into any app | ✓ | ✓ | ✓ | ✓ | ✓ | ✓ | ✓ | ✓ | ✓ | ✓ | β | – | – | ✓ | – | – | ✓ | – | Pro | – | – |
| Local speech model | ✓ | – | ✓ | – | ~ | ✓ | ✓ | ✓ | ✓ | ✓ | – | – | – | – | – | – | ✓ | – | Pro | – | – |
| AI cleanup of dictation | ✓ | ✓ | Pro | ✓ | ✓ | ✓ | ✓ | Pro | ✓ | β | ✓ | – | – | ✓ | – | – | ✓ | – | ? | – | – |
| Styles/modes per app | – | ✓ | Pro | ? | ✓ | ✓ | ✓ | Pro | ✓ | ~ | ✓ | – | – | ~ | – | – | – | – | – | – | – |
| Custom vocabulary | ✓ | ✓ | ✓ | Pro | ✓ | ✓ | ✓ | ? | ✓ | ✓ | ✓ | ✓ | ? | – | Pro | – | ✓ | ✓ | Pro | ✓ | ✓ |
| Snippets / text expansion | – | ✓ | ~ | ? | ✓ | ~ | ✓ | ? | ✓ | – | ✓ | – | – | ? | – | – | ✓ | – | ? | – | – |
| Voice commands / edit selected text | – | Pro | ~ | ✓ | ~ | ~ | ✓ | ? | ✓ | – | – | – | – | ✓ | – | – | β | – | – | – | – |
| Translation | ~ | Pro | ~ | ~ | ? | ✓ | ✓ | Pro | – | ✓ | ~ | ~ | Pro | ~ | ? | ? | ~ | – | – | ~ | Pro |
| Phone keyboard | – | ✓ | ✓ | ✓ | ✓ | ✓ | ✓ | ✓ | – | – | ✓ | – | – | ✓ | – | – | – | – | – | – | – |
| Transcribe audio/video files | ✓ | ? | Pro | ~ | ? | ✓ | ✓ | ✓ | ✓ | – | – | ✓ | ? | ✓ | ✓ | β | ✓ | ✓ | ✓ | ? | ✓ |
| YouTube import | – | ? | ? | ? | ? | ? | ✓ | Pro | – | – | – | – | ? | – | ? | ? | ? | ? | ? | ? | ? |
| **Meetings** | | | | | | | | | | | | | | | | | | | | | |
| Meeting notes | ✓ | ✓ | Pro | ✓ | – | ~ | ✓ | Pro | – | – | ✓ | ✓ | ✓ | ✓ | ✓ | ✓ | ✓ | ✓ | ✓ | ✓ | ✓ |
| Without a bot | ✓ | ✓ | Pro | ✓ | – | ✓ | ✓ | Pro | – | – | ✓ | ✓ | β | ✓ | ✓ | ✓ | ✓ | ✓ | ✓ | ✓ | ✓ |
| Bot that joins the call | – | – | – | – | – | – | – | – | – | – | – | ✓ | ✓ | ✓ | ✓ | – | – | – | – | – | ~ |
| Detects calls | ✓ | ✓ | Pro | ? | – | ~ | ✓ | Pro | – | – | ✓ | ✓ | ✓ | ✓ | ✓ | Pro | ✓ | ✓ | ✓ | ✓ | ✓ |
| Calendar | ✓ | ✓ | Pro | ? | – | ? | ✓ | ? | – | – | ✓ | ✓ | ✓ | ✓ | ✓ | – | ✓ | ✓ | ✓ | ✓ | ✓ |
| Live transcript | ✓ | ✓ | Pro | ? | – | ? | ✓ | β | ✓ | – | ✓ | ✓ | ? | ✓ | ? | ✓ | ✓ | ✓ | ✓ | ✓ | ✓ |
| Speakers separated | ✓ | ✓ | Pro | ✓ | – | ~ | ✓ | Pro | – | – | ~ | ✓ | ✓ | ✓ | ✓ | Pro | ✓ | β | ✓ | ✓ | ✓ |
| Voices remembered by name | ✓ | ~ | ? | ? | – | ? | ✓ | Pro | – | – | ? | ✓ | ? | ? | Pro | ? | – | – | ~ | ✓ | ? |
| Screen / video recording | ✓ | ? | ? | ~ | – | – | – | – | – | – | ~ | ~ | ✓ | ✓ | ✓ | – | ✓ | – | – | – | ✓ |
| **Notes and AI** | | | | | | | | | | | | | | | | | | | | | |
| Summary | ✓ | ✓ | Pro | ✓ | – | ? | ✓ | Pro | – | – | ✓ | ✓ | ✓ | ✓ | ✓ | ✓ | ✓ | ✓ | ✓ | ✓ | ✓ |
| Summary with a local model | ✓ | – | Pro | – | – | ? | ✓ | ~ | – | – | – | – | – | – | – | ✓ | ✓ | ✓ | ✓ | – | – |
| Own API key | ✓ | – | Pro | – | – | ✓ | ✓ | ✓ | ✓ | ✓ | – | – | – | – | ? | ✓ | ✓ | – | ✓ | – | – |
| Note templates | – | – | Pro | ? | – | ? | ✓ | Pro | ~ | – | ✓ | ✓ | ~ | ~ | ✓ | ~ | ✓ | ? | ✓ | ✓ | ~ |
| Action items | ✓ | ✓ | Pro | ? | – | ? | ✓ | ~ | – | – | ✓ | ✓ | Pro | ✓ | ✓ | ? | ~ | ? | ✓ | ✓ | ✓ |
| Chat with your meetings (in app) | ~ | ✓ | Pro | ~ | – | ? | ~ | Pro | – | – | ✓ | ✓ | ~ | ✓ | ✓ | – | ✓ | ✓ | ✓ | ✓ | ✓ |
| Search across meetings | ✓ | ✓ | ~ | ~ | – | ? | ✓ | ✓ | – | – | ✓ | ✓ | ✓ | ✓ | ✓ | ✓ | ✓ | ✓ | ✓ | ✓ | ✓ |
| Notes sent to attendees automatically | ✓ | ~ | – | – | – | – | – | – | – | – | ~ | ✓ | ✓ | ✓ | ✓ | – | – | – | Pro | ~ | ~ |
| **Developer and team** | | | | | | | | | | | | | | | | | | | | | |
| API or MCP server | ✓ | Pro | ✓ | ✓ | ~ | ✓ | Pro | – | – | – | ✓ | ✓ | ✓ | ✓ | Pro | Pro | ~ | ✓ | ✓ | Pro | Pro |
| Command line | ✓ | – | ✓ | ✓ | – | ✓ | ✓ | ✓ | – | ✓ | ? | – | ? | – | – | Pro | ✓ | – | ✓ | – | – |
| Team workspace | – | ✓ | ✓ | ✓ | ✓ | – | ✓ | – | – | – | ✓ | Pro | Pro | ✓ | ✓ | ~ | – | – | Pro | Pro | Pro |
| **Price** | | | | | | | | | | | | | | | | | | | | | |
| Free | everything free, no limits | 2,000 words/week (homepage FAQ); Notetaker with 30-day history | unlimited local Whisper dictation, 2 non-AI modes; 3,000-word Pro trial incl. meetings | 2,000 words (period not stated), first 3 meetings | unlimited dictation with weaker model, 20 Scribe uses/week | unlimited local dictation, no account, own API keys | Local everything unlimited, no account; Cloud 2,000 words/rolling 7 days, 5 h cloud meetings/month, 25 MB uploads | €0 forever: local file transcription, mic recording, basic dictation, txt/srt/vtt export | 7-day trial; free if built from GPL source | everything free, no limits | Basic $0: unlimited notes, history and chat limited to the last 30 days, Auto model only | Basic: 300 min/month, 30 min per conversation, 3 lifetime imports, 25 most recent conversations, 20 AI Chat queries | Free: unlimited recordings/transcripts/storage; templates 5 calls/month; no action items; Ask Fathom limited; MCP 30 days | $0: 400 min storage/team, limited AI summaries, 20 AI credits, 2 h/meeting, unlimited Talk dictation | €0: unlimited recordings, kept 3 months; AI notes for 10 meetings (lifetime); 3–5 uploads; 3 h max per recording | Community edition free (MIT), no cap | free, no limits | free, no limits | Free: local/BYOK, no minute cap, manual speaker labels | 10 notes/month, 30 min per meeting | 7-day trial; Free plan limits not confirmed |
| Paid | none (voluntary support from €15) | Pro $15/mo ($12 yearly); Growth $18-33/seat; Enterprise custom | Pro $8.49/mo, $84.99/yr, $249.99 lifetime; Enterprise custom | Pro $10/mo yearly ($12 monthly); Max $19 ($24); Business $19/seat | Pro $15 ($12 discounted); Business $35 ($28); Enterprise custom | Local+ $39 once; Pro $12/mo yearly, $15 monthly | Pro $8/mo or $80/yr (iOS App Store $9.99/$99.99); Business $160/yr; Enterprise custom | Pro €64 once on site (€69 on Gumroad), volume down to €47/licence; App Store subscriptions; Assistant $9.99/mo or $89.99/yr | $25 once (1 Mac), $39 (2), $49 (3), $159 (10 Macs); iOS free during beta | none (donations) | Business $14/user/mo; Enterprise $35/user/mo | Pro $16.99/mo ($8.33 yearly); Business $30/mo ($19.99 yearly); Enterprise custom | Premium $20/mo ($16 yearly); Team $19 ($15); Business $34 ($25); Enterprise ~$35 yearly | Pro $18/seat/mo ($10 yearly); Business $29 ($19 yearly); Enterprise $39 yearly only | Pro €18/seat/mo yearly (€29 monthly); Business €29 yearly (€39 monthly); Enterprise custom | Pro $10/user/mo yearly; Enterprise custom | none | none | Pro $14/mo or $140/yr; Enterprise custom | Plus €21–25/mo, Pro €39–47/mo, Team €33–39/seat | Core $16/mo ($8 yearly), Advanced $30/mo ($15 yearly) |
| Licence | MIT (autocorrect GPL-3.0) | closed | closed | closed | closed | closed | MIT | closed | GPL-3.0 (no PRs accepted) | MIT | closed | closed | closed | closed | closed (MCP server repo public) | MIT (Community) + commercial Pro | MIT | MIT | MIT (community) + commercial enterprise | closed | closed |
<!-- MATRIX:END -->

## Gap list: what several competitors have and Sokki lacks

These are ranked by how many of the 20 apps have the feature (✓, Pro, ~ or β) and by how often
users ask for it in public sources. This is a proposal, not a plan. Robin decides what comes next.

| # | Gap | Apps that have it | What users say | Note for Sokki |
|---|---|---|---|---|
| 1 | **API / MCP server** | 17 of 20 (9 fully) | VoiceInk #704 asks for MCP for coding agents; Otter, Granola, Fathom, tl;dv, Krisp, Wispr, Superwhisper, Aqua, Spokenly, Yogurt all ship one | Sokki has the CLI, the skill and hooks, but "No MCP server yet" (README). Small next to the others: wraps `sokki search/sql`. |
| 2 | **Chat with your meetings, in the app** | 15 (10 fully) | Granola, Otter, Fireflies, tl;dv, Jamie, Krisp, Muesli, Yogurt, Anarlog | Sokki only through the user's own Claude Code and the skill. |
| 3 | **iPhone app** | 18 (14 fully) | OpenWhispr's most-wanted issue is mobile (#459 Android, 19 reactions); Fathom shipped iOS capture in Oct 2026 after users asked; Handy users ask for Android | The Android app is in development (`mobile/`). There is no iOS app. |
| 4 | **Windows** | 17 (15 fully) | Superwhisper and Fathom users ask for Windows parity | Closed: Sokki for Windows is public as a beta since 0.2.153 (12 Dec 2026, `docs/windows.md`). |
| 5 | **Note templates** | 14 (7 fully) | Meetily: "configurable templates"; Granola: "more detailed summaries" | Sokki has one fixed note layout. |
| 6 | **Styles or modes per app** (dictation) | 10 (6 fully) | Muesli asks for per-app modes; Superwhisper users complain mode switching is unreliable | Sokki cleans every dictation the same way. |
| 7 | **Translation** | 14 (3 fully) | Willow users complain it translates non-English by mistake | Sokki only translates to English, and only with Whisper. |
| 8 | **Phone keyboard** | 9 | Aqua's iPhone keyboard has autocorrect and swipe | The Android keyboard is in development. |
| 9 | **Voice commands / edit selected text** | 9 (4 fully) | Wispr Command Mode, VoiceInk, OpenWhispr agent, Aqua Edit Mode | Not in Sokki. |
| 10 | **Snippets** (say a word, get a block of text) | 8 (6 fully) | Wispr, OpenWhispr, VoiceInk, Willow, Muesli, Granola | Not in Sokki. |
| 11 | **Import from Granola / Otter / Wispr** | 6 | Wispr, Superwhisper, Aqua, OpenWhispr, Yogurt, Anarlog import | Lowers the cost of switching to Sokki. |
| 12 | **Vocabulary that learns from corrections** | 3 (OpenWhispr, VoiceInk, Willow) | Muesli users complain its dictionary rewrites words | Sokki's Vocabulary is filled by hand, and a fix in a meeting corrects the word. |
| 13 | **Export to PDF / DOCX / SRT** | 8+ | tl;dv and Fireflies users complain about export limits | Sokki writes Markdown only. |

Left out on purpose: a meeting bot (Sokki is botless by design), team workspaces, CRM sync
(sales teams, cloud-only) and a web app.

## What is still Sokki's own (5 Dec 2026)

Only claim these. Each is checked against the matrix:

- **Autocorrect while typing on the Mac**, in apps macOS leaves alone. None of the 20 has it.
  Aqua and Spokenly have autocorrect only in their iPhone keyboards, and Muesli has
  autocomplete (Cotypist), not autocorrect.
- **Everything free and local in one app**: dictation, meetings, speaker names and a built-in
  local summary model, with no paid tier, no hour cap and no account. OpenWhispr comes closest. It
  is free and local too, but it keeps Agent mode, sync and the iPhone app in Pro.
- **Notes sent to attendees by itself, from the user's own mailbox**. Otter, Fathom, Fireflies
  and tl;dv do it from their cloud; none of the local apps does.
- **A notice in the meeting chat, where "stop" deletes the recording.** This is only partly
  Sokki's own. Granola, Fathom, Jamie and Anarlog also post a consent message, and Granola lets
  participants stop the transcription. None of the 20 was found deleting what was already
  recorded.
- **Voices remembered by name, free and local.** OpenWhispr also does this, and MacWhisper and
  tl;dv only in Pro. So this is not unique.

**Not an edge:** no bot (17 apps), local speech models (9), auto-detected calls (16), a CLI (9),
calendar (13).
