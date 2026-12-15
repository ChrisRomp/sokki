# Comparison pages: how competitors do them, and what sokki.org/vs/ proposes (14 Dec 2026)

**Task (Robin, 14 Dec 2026):** get Sokki listed more. The listing research
(`listing-seo-2026-12.md`, branch claude-r/listing-seo) found competitors' own
comparison pages in the Google top 10 for "granola alternative open source",
"otter.ai alternative open source" and "wispr flow alternative free"; sokki.org
had none. Robin: "Changes in website require human eyes, always, but do a full
proposal of what this should look like, after looking at competition, how they
do it." This is the proposal. Nothing is merged until Robin gives `Website-OK:`.

## How the competitors build them (fetched 14 Dec 2026)

| Page | URL pattern | `<title>` starts with | Words | Table | FAQ + FAQPage schema | Hub | Date / sources on page |
|---|---|---|---|---|---|---|---|
| meetily.ai/vs/granola | /vs/x | "Meetily vs Granola" | 1,800 | 1 | 9 Q, schema | /vs (ItemList schema) | "As of November 2026" in FAQ |
| meetily.ai/vs/otter-ai | /vs/x | "Meetily vs Otter.ai 2026" | 1,600 | 1 | 9 Q, schema | /vs | none |
| openwhispr.com/compare/granola | /compare/x | "Granola Alternative —" | 1,400 | 1 | none | /compare (18 pages) | "based on Granola's public pricing page, help center … as of 2026" |
| openwhispr.com/compare/otter | /compare/x | "Otter.ai Alternative —" | 1,200 | 1 | none | /compare | same |
| openwhispr.com/compare/wisprflow | /compare/x | "Wispr Flow Alternative:" | 700 | 1 | none | /compare | none |
| anythingllm.com/alternatives/granola | /alternatives/x | "Granola Alternative:" | 1,600 | 1 | 5 Q, schema; Article | /alternatives | "Updated October 2026"; "Granola details from granola.ai/pricing and granola.ai/security, checked October 2026" |
| spokenly.app/wispr-flow-alternative | /x-alternative | "Free Wispr Flow Alternative:" | 900 | 1 | 7 Q, schema; Article | none (sibling links) | "Updated November 2026" |
| ottex.ai/alternative-to/superwhisper | /alternative-to/x | "The Best Superwhisper Alternative" | 5,500 | 5 | 6 Q, schema | /compare | per cell: "Source: superwhisper.com/docs — checked Oct 2026" |
| snaply.ai/blog/wispr-flow-alternative | /blog/x | "The #1 Free Wispr Flow Alternative" | 1,000 | 1 | none; BlogPosting | /alternatives | none |

What they share:
- **Order:** hero (H1 "X vs Y" or "the … Y alternative", one-line why, Download + GitHub buttons) → short version (3–5 bullets) → one feature table → why us → **where the other app is better** (OpenWhispr "Why Granola?", AnythingLLM "When Granola might fit better") → cost → switching steps → FAQ → more comparisons → CTA.
- **Titles** put the search phrase first ("Granola Alternative", "Wispr Flow Alternative") plus "free / local / open source". The URL matters less: /vs/, /compare/, /alternatives/ and /x-alternative all rank.
- **Schema:** FAQPage on the ones with a FAQ, BreadcrumbList on almost all, Article/BlogPosting on some, ItemList/CollectionPage on hubs.
- **Claims about the competitor:** the credible ones name the vendor page and a month ("checked October 2026"); Ottex does it per cell. Meetily and Snaply make loose claims ("vendor lock-in", "#1").
- **Tone:** mostly feature-marketing; AnythingLLM is the calmest and most specific (names Granola's providers from its own security page). Emoji headings (OpenWhispr) and "#1" (Snaply) read cheap.
- **Hub:** 4 of 6 sites have one, linked from the footer ("Compare").

## Proposal

- **URLs:** `/vs/`, `/vs/granola/`, `/vs/otter/`, `/vs/superwhisper/`, `/vs/wispr-flow/`. Short, ranks for Meetily, matches the site's folder style (`/why-free/`). The search phrase goes in the title: "Granola alternative: free, local and open source | Sokki".
- **Layout:** variant A, table first (below). Each page: Download + GitHub buttons in the hero, a 4-bullet short version, one table (Sokki column brighter, no coloured cells), sources with dates, "Where X is better" (three honest points), three switch steps, five FAQs (FAQPage schema), more comparisons, CTA. 700–800 words.
- **Linked from:** footer "Compare" on the home page and /facts/, every /vs/ page; the facts comparison table and Granola FAQ; `sitemap.xml`; `llms.txt` and `llms-full.txt` (one line each).
- **Style:** `website/style.css` (new `/vs/` block), the site's own logo SVG.

### Four Granola layouts (Robin picks; pick listed first)

- **A, table first (Empfehlung):** the structure of the pages that rank (AnythingLLM, Spokenly, Meetily), the table answers the search in one screen, and "Where Granola is better" + dated sources keep it fair.
- B, story first: Robin's first person, short table, signed. Strongest voice, but thin for search (no FAQ, half the facts), and the story text needs Robin's own words.
- C, questions first: every section a question. Best for AI answers, reads like a help page.
- D, short landing: "Granola, minus the cloud." with 3 cards and a 7-row table. Prettiest, least content; unlikely to rank.

## Claims and sources

Sokki: `website/facts/index.html` (0.2.156), `README.md`, `llms-full.txt`.
Competitors: `docs/research/competitors/*.md` (5 Dec 2026) and, re-checked
14 Dec 2026, granola.ai/pricing, granola.ai/security, otter.ai/pricing,
superwhisper.com/docs/billing/plans, wisprflow.ai/pricing,
wisprflow.ai/data-controls.

| Claim on the page | Source | Checked |
|---|---|---|
| Granola Basic $0, 30 days of meeting history; Business $14, Enterprise from $35 per user a month | granola.ai/pricing | 14 Dec |
| Granola transcribes with Deepgram and Assembly, summarises with OpenAI and Anthropic; notes stored until deleted | granola.ai/security | 14 Dec |
| Granola speaker names from display names in Zoom, Meet, Teams | docs.granola.ai speaker-attribution | 5 Dec |
| Granola voice typing (beta), cloud; follow-up email drafts on Business (Gmail) | docs.granola.ai voice-typing, follow-up-emails | 5 Dec |
| Otter Basic 300 min a month; Pro $16.99 ($8.33 yearly) | otter.ai/pricing | 14 Dec |
| Otter Basic 30 min per conversation, last 25 conversations, 3 lifetime imports, 20 AI Chat queries | help.otter.ai Basic plan limits | 5 Dec |
| Otter trains on de-identified audio and transcripts | otter.ai/privacy-policy | 5 Dec |
| Otter desktop app records without a bot; records offline, transcribes later | help.otter.ai desktop app, offline | 5 Dec |
| Superwhisper Pro $8.49/mo, $84.99/yr, $249.99 once; Parakeet, Cohere Transcribe, system audio, speaker separation, meetings in Pro; 3,000 trial words | superwhisper.com/docs/billing/plans | 14 Dec |
| Superwhisper share link: summary only, 30 days; CLI and MCP | superwhisper docs share, cli | 5 Dec |
| Wispr Flow "Transcription always occurs on the cloud" | wisprflow.ai/data-controls | 14 Dec |
| Wispr Flow Free "Limited words per week", Notetaker 30-day history; Pro $15 ($12 yearly) | wisprflow.ai/pricing | 14 Dec |
| Wispr Flow Command Mode (Pro), styles per app, snippets, 100+ languages | competitors/wispr-flow.md | 5 Dec |

## Dropped, and why

- "2,000 words per week" for Wispr Flow: was on its homepage FAQ on 5 Dec, not found on 14 Dec; the page says "limited words per week".
- Any "only app" or "no bot" edge (memory competitor-claims-checked): the pages say "neither sends a bot" where both don't.
- Training-by-default claim for Wispr Flow: its privacy page doesn't state the default.
- "The apps people leave for Sokki" on the hub: no data behind it.
- Pages for Fathom, Meetily, OpenWhispr: not in the task; the hub takes more later.
- The competitor matrix (`competitors/README.md`) still lists Sokki Windows as "–"; Windows is public since 0.2.153. The pages use the facts page.

## Not verified

- Granola help-center, Otter help-center and Superwhisper docs pages other than pricing were not re-fetched on 14 Dec (dated 5 Dec on the pages).
- Search volumes for the four phrases are unknown (SE Ranking had no data, see listing-seo note).

## Iteration 2: layout D plus answers (14 Dec 2026)

**Task (Robin, 14 Dec 2026):** "I think option D should be enough. Though after
the table we can add some more text. maybe more questions & answers style …
Something that the LLMs dig for framing answers. Follow best practices for
raising SEO and AEO, please, use o11 to find good guidelines for that."

**Result:** all four pages are now layout D (hero with one line, three cards,
a short table with dated vendor sources), followed by "Questions, answered":
10–12 questions per page, 800–980 words, the same questions as FAQPage JSON-LD
(built from one list, so markup and visible text can't differ). Generator:
kept outside the repo; the pages are plain static HTML.

### What the sources say (fetched through o11 on 14 Dec 2026)

| Guideline | Source | Applied |
|---|---|---|
| AI Overviews and AI Mode use Google's normal index and ranking (RAG, "query fan-out" into related searches). SEO basics still decide. | Google, "Optimizing your website for generative AI features on Google Search" (updated 10 Jul 2026) | Static HTML, canonical, sitemap, internal links unchanged |
| Unique, non-commodity, first-hand content counts most; no separate pages per query variant ("scaled content abuse"). | same | One page per competitor; "Who makes Sokki?" with the origin story; measured numbers (3 min after a 20-min call, model sizes) |
| No special AI files, chunking or rewriting needed for Google; llms.txt is ignored by Google Search. Structured data is not required. | same | Kept llms.txt (other assistants read it), no extra pages |
| A site must be included in "Search generative AI features" in Search Console to be eligible. | same | **To check in Search Console** (open item) |
| FAQ rich results are gone from Google since 7 May 2026; keep visible Q&A that answers real questions, schema optional and must match the visible text. | Google FAQPage docs via inblog.ai (10 Jun 2026) | Visible Q&A; FAQPage kept, generated from the same list |
| Copilot answers come from Bing's index; Microsoft's grounding returns passages, so a paragraph that answers one question on its own is the unit that gets picked. `noarchive`/`nocache` keep pages out of Copilot. | Bing Webmaster Guidelines and Microsoft Web IQ, via elementera.com (4 Nov 2026) | Each answer starts with the answer and names both apps; no robots meta tags on /vs/ |
| Adding sources, quotations and statistics raised visibility in generative engines by up to ~40% in tests; keyword stuffing did not. | Aggarwal et al., "GEO: Generative Engine Optimization", KDD 2024 (arXiv 2311.09735) | Every vendor claim links its own page with the date; one direct quote (Wispr Flow data controls); prices and limits as numbers |
| AI systems prefer accurate, consistent, sourced content with clear authorship (E-E-A-T); contradictions between pages hurt. | Lumar, "LLM-as-a-Judge" (15 May 2026) | Facts copied from /facts/ (0.2.156); "When is X the better choice?" kept fair |

o11 spend: 5 Google searches via Serper ($0.005); page fetches via keenable
(free). Run 8d27d183-0b66-4165-9386-c3160f815f47.

### After the release (14 Dec 2026, pages live)

- Search Console: "Generative KI-Funktionen der Google Suche" is
  "Einschließen" (inherited from the domain property); nothing to change.
  Indexing requested for /vs/ and all four pages (each "not on Google" before).
  Sitemap resubmitted: 17 URLs found (was 12).
- IndexNow (api.indexnow.org and bing.com, key file on sokki.org): 10 URLs
  (/vs/ pages, /, /facts/, sitemap, llms.txt, llms-full.txt), both 200.
- Still open: Bing Webmaster Tools AI Performance report (needs a Bing sign-in);
  check Google's Generative AI performance report in a few weeks.

## Iteration 3: the table for people, the answers below (14 Dec 2026)

**Task (Robin, 14 Dec 2026):** "do the first table for the human, with all
relevant infos, TLDR fashion. Paying money or not is very important, etc.
then do the SEO stuff below that. But make it interesting for humans as well."

**Result:** the table ("at a glance") now has 12–13 rows, money first (what
you pay, free plan limit), then where your data goes, offline, bot, account,
features, phones, computers, open source. Every cell starts with a bold
one-word verdict ("Nothing.", "30 days.", "The cloud, always"). The questions
below are grouped (Money · Your data · Day to day · The honest part ·
Switching), and every answer opens with a bold short answer, then the
details and the source. The FAQPage text is the short answer plus the
details. 840–970 words per page.

## Iteration 4: one plain pattern (14 Dec 2026)

**Task (Robin, 14 Dec 2026):** "the competitor being compared to needs to be in
the headline, always. And our biggest thing is: we are fully free, no paid
tier. No need to be fancy with the headlines … find the best pattern, and just
go with it … do fanciness more in the SEO content."

**Pattern, same on all four pages:**
- `<title>`: "Free {App} alternative with no paid tier | Sokki" (the search
  phrase first, as on the pages that rank).
- H1: "Free {App} alternative. No paid tier." Eyebrow "Sokki vs {App}".
- Lead: "Sokki does {job} like {App}, on your own computer. Everything is free:
  no paid tier, no trial, no account."
- Cards: 1 "Free. No paid tier." with the app's price range; 2 "On your
  computer." with where the app sends your data; 3 the one limit that app
  has (30 days, 300 minutes, Pro features, words per week).
- Table "Sokki vs {App}", first row "Price": "Free. No paid tier, no trial, no card".
- Flair moved to the questions: group labels ("The money question", "Where
  your words go", "Living with it", "Where {App} wins", "Moving over") and
  Robin's Superwhisper quote as a pull quote under "Who makes Sokki?"
  (no longer the Superwhisper hero).
