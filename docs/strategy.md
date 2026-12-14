# Sokki strategy (living document)

Owner: the CEO & Head of Product session (T3 "Sokki CEO & Head of Product"),
board card `ceo`. Updated whenever Robin decides something. Full memo with
sources: `reports/sokki-strategie.html` in Robin's vault. Research behind it:
`docs/research/monetisation-2026-11.md`, `supporter-pricing-2026-12.md`,
`frictionless-checkout-2026-12.md`, `psychotherapie-seite-2026-12.md`.

## Where Sokki stands (3 Dec 2026)

- 109 releases in 15 days; launch GO for Tue 8 Dec (press, Show HN) and
  Thu 10 Dec (Product Hunt).
- No outside users yet: 2 GitHub stars, 18 download clicks on sokki.org in
  14 days, 2 installs sending the daily usage report (PostHog, 20 Nov–3 Dec).
- Revenue €0. The Paddle checkout is built and waits only on the Paddle
  account setup.
- Weakest first impression: meeting summaries from the built-in model (R16,
  1.4 mix-ups per summary, 2.8 of 5).

## Promise

Everything you say and type becomes clean text on your Mac, and never
leaves it.

## Segments, ranked

1. Privacy-minded Mac power users and developers (launch audience: free
   users, word of mouth, supporter licences).
2. Psychotherapists on a Mac: dictated session notes and reports, no
   patient recording. Strongest pull; first paid segment (setup, later training).
3. Lawyers on a Mac (solo firms): later, on the side.
4. Companies and teams: after January, voluntary company tier.

## Priorities until 3 Jan 2027

| # | Priority | Measure of success |
|---|---|---|
| 1 | Launch brings people who stay. Feature pause 4–10 Dec: start new work only for first-impression bugs (setup, first dictation, first meeting, R16 meeting summaries), crashes, checkout, launch feedback; finished, tested work still ships | ≥ 300 `first_start`, ≥ 30 % still active in week 2 (`app_daily`), no open crash pattern, ≥ 150 stars |
| 2 | People can pay. Paddle live before launch | checkout live before 8 Dec 09:00; ≥ 10 supporter sales; refunds < 5 % |
| 3 | Psychotherapists: pre-sell, then build. Page live from 14 Dec, Mannheim mail, Capterra, a therapist advisor. First build only after pre-sales: a "practice mode" switch (notes mail off, auto-start off, no upload of recordings: "Share all my recordings" locked off) | 10 conversations, 5 setup pre-sales or commitments (€490), 1 advisor. No 5 by end of January → pick another segment |

## How users find Sokki (Robin, 5 Dec 2026: "I want users!")

Channels in order of when they start. Each one links to the others, so
launch traffic also lifts the pages that keep bringing people afterwards.

1. **Directories, before the launch (5–6 Dec):** AlternativeTo (the one with
   real human ratings and ~3.75M visits a month), OpenAlternative, SaaSHub.
   Also suggest Sokki as an alternative on the Otter.ai, Granola, Wispr Flow
   and Superwhisper pages. The open-source Otter alternatives there have
   at most 24 likes, so a few dozen honest likes put Sokki on top.
   Research: `docs/research/oss-directories-2026-12.md`.
2. **Launch (8 Dec Show HN and press, 10 Dec Product Hunt):** the posts link
   the AlternativeTo page; testers are asked once, without a reward, to like
   it (no bought or rewarded votes).
3. **Communities that share the cause:** OccupySaaS (open-source rebuilds of
   paid SaaS, ~1,000 on Discord). They only rebuild themselves and don't adopt
   outside projects, so Sokki proposes meeting notes and dictation as a
   target that is "already occupied", and Robin introduces himself on Discord.
4. **After the launch:** claim developer access on AlternativeTo, update the
   page with every release, check the category ranking in the weekly
   CEO review.

Measure: likes and category rank on AlternativeTo, and visits to sokki.org
that come from the directories.

## Parked until at least 4 Jan 2027

Android keyboard, Play Store and phone cleanup · further autocorrect and
word-learning rounds (unless from real feedback) · building the skills
library and extending the coach · lawyer page, training, company tier,
partner links · wake word, sync, journal, ranks. (Windows and Linux left
this list on 10 and 12 Dec: see the decision log.)

## Revenue path (estimates, sources in the memo)

| Path | Until 3 Jan | Q1 2027 |
|---|---|---|
| Supporter licences €15/29/59 (1–3 % of 300–1,500 active users, avg €25) | €0–1,100 | €500–3,000 |
| Fixed-price setup €490 | €0–1,000 | €1,000–2,500 |
| Webinar/training (20 × €150) | €0 | €0–3,000 |
| Voluntary company tier | €0 | €0–1,000 |

Bet for 2027: if psychotherapists pre-buy, about 4,600 Mac practices; 5 %
at €490 setup plus €15/month care ≈ €110k setup and €41k a year. Then Windows.

## Fixed (decided earlier by Robin)

MIT core, Mac app as shipped GPL-3.0 (autocorrect); trademark once usage is clear; no ads, no data sale, no voice-data
programme, no grants; supporter tiers via Paddle; product-led first, sales
allowed when it shows real money.

## Decision log

- 3 Dec 2026: strategy memo proposed.
- 5 Dec 2026, Robin: "I want users!" Directories (AlternativeTo first) and
  OccupySaaS become user channels; the side session that researched them
  submits Sokki.
- 3 Dec 2026, Robin: feature pause yes, one week (4–10 Dec, through the
  Product Hunt day): "lass uns die basics geil machen". Meeting summary
  quality is the top quality gap and gets worked on first (R16).
- 3 Dec 2026, Robin on positioning: free forever stays the lead argument,
  and the message must also carry high quality ("in nichts nachstehen").
  Quality claims go out only where a measurement backs them.
- 3 Dec 2026, Robin: psychotherapy yes: page from 14 Dec, build for
  practices only after 5 setup pre-sales; "practice mode" (notes mail off)
  before any practice marketing.
- 5 Dec 2026, Robin: the terms get a liability clause under German law
  (§ 309 No. 7 BGB) in place of "as is, without warranty"; practice mode
  locks "Share all my recordings" off.
- 3 Dec 2026: better meeting summaries are the top quality lever. Plan:
  measure Codex (included in every ChatGPT plan, also free) and a larger
  on-device model for Macs with lots of memory against the R16 set; let
  Sokki set up a coding CLI the person has or can get for free, so
  "better notes" is one opt-in. The transcript then goes to that vendor,
  and setup says so.
- 3 Dec 2026, Robin: make the existing model integrations easy to find;
  walk through the free-ChatGPT (Codex) path and when Sokki offers it;
  show the summary prompt and offer 2–3 summary styles, each starting
  with a 1–2 sentence TLDR. Two agents for the launch week: better notes
  (paths and styles), and first impression (setup and the promise).
- 3 Dec 2026, Robin: go for the plan up to the launch, done by the end of
  the week (Sun 6 Dec). One agent per task: launch cockpit (launch
  numbers on one page), launch-day watch (8 and 10 Dec), a paid team
  pilot as the first test of whether companies pay (offer, a
  sokki.org/teams page with a request form, personal messages to warm
  contacts; no cold mail, § 7 UWG), checkout ready for a real test
  purchase, and a check that dictating into terminals works.
- 3 Dec 2026, Robin: Sokki asks people who have "Help improve Sokki"
  off, now and then, to turn it on, because it helps Sokki improve. "No"
  is as easy as "Yes". Whoever turns it on or buys the supporter licence
  is never asked again. No "data or pay": Sokki is free, so the licence
  is never the alternative to consent, it only ends the reminder. Off
  stays the default (§ 25 TDDDG, Planet49). Design and the legal check
  of how often to ask happen now; it is built after the feature pause
  (from 11 Dec). Running apps are counted through the update check
  without consent.
- 3 Dec 2026, Robin: in setup's Models step, a signed-in Claude Code or
  Codex is preselected for summaries, with the line that the transcript
  goes to that vendor. Workflows that send tasks out stay unpicked.
  Launch texts therefore say "can run on your Mac", not "runs".
- 3 Dec 2026, Robin: the feature pause is about what we start, not what
  we ship. Nothing new and unimportant gets started from 4 to 10 Dec;
  anything already built and tested goes into the next release.
- 3 Dec 2026, Robin: launch texts approved with all corrections (no
  "nothing leaves your Mac", licence MIT plus GPL-3.0 autocorrect, no
  iPhone promise); workflows get a sentence of their own as Robin's
  favourite part. Every sokki.org link we post carries a source tag
  (`?s=hn`, `?s=ph`, `?s=linkedin-<name>`, `?s=mail-<name>`).
- 3 Dec 2026, Robin on launch copy: write from the reader's side and show
  we did our homework. Name the alternatives people know (Handy, the big
  notetakers and dictation apps, open-source ones that work badly), and
  for each say plainly, with a source, what hurts. On summaries: open
  models keep getting better and local summaries will catch up; today a
  Claude or ChatGPT plan is simply the nicer, more practical way.
- 10 Dec 2026, Robin: build Sokki for Windows up to feature parity,
  meetings included ("Bau bis zur Feature parity und teste alles durch"),
  then make it public on sokki.org (public since 12 Dec). Linux (Omarchy)
  follows: built and tested on Omarchy 4.6.1, published once Robin says
  "Linux veröffentlichen".
- 14 Dec 2026, weekly review: the first launch week brought about 1,400
  page views (Product Hunt 81, LinkedIn 55, Hacker News 0: Show HN is
  blocked for a new account), 7 stars, 0 sales. Sokki is not on
  AlternativeTo yet, and the psychotherapy page planned for 14 Dec is not
  live: both are the next steps for priorities 1 and 3.
- 7 Dec 2026, Robin: nothing that is already built waits for the end of
  the feature pause ("Wenns schon gebaut ist: Rein damit!"). The pause only
  decides what gets started; Coach, Skills and the team pilot ship once they
  pass the usual checks.
- 3 Dec 2026, Robin: the "Help improve" ask ships before the launch as
  design A4: "Teile Metadaten über deine Nutzung und Fehler, unter einer
  zufälligen ID. Nie deine Aufnahmen.", "Nein" and "Ja, teilen" equally
  high and readable. Error reports and usage are two switches; at most
  two asks in six months.
