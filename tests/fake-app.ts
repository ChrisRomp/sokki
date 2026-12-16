import type { Page } from "@playwright/test";
import { readFileSync } from "node:fs";

/**
 * A fake Sokki behind the main window, for browser tests: every Tauri call
 * answers from the fixtures below. Nothing starts Sokki and nothing opens
 * on screen (headless Chromium). The meeting titles, names and texts are
 * invented filler.
 */

export type Scenario = {
  lang: "de" | "en";
  /** The coding CLIs on this Mac (find_llm_clis), instead of a signed-in
   * Claude Code. */
  clis?: { provider: string; path: string; logged_in: boolean | null }[];
  /** Notes with the short version on top, written by Gemma
   * (record.summary_model), for the notes-paths screens. */
  notesPaths?: boolean;
  theme: "dark" | "light";
  empty?: boolean;
  recording?: boolean;
  /** Adds a typed note without a recording (design C · Ordner). */
  notes?: boolean;
  firstRun?: boolean;
  section?: string;
  /** the Wörterbuch's words, instead of the fixture's */
  glossary?: string[];
  /** Words Sokki learned from the user's typing (vocabulary_learned). */
  learned?: string[];
  /** What the speech model writes for a word (vocabulary_heard_as). */
  heardAs?: { heard: string; word: string }[];
  /** Typos the user keeps typing (dictionary_repeated_typos). */
  typos?: { typed: string; fix: string; count: number; fixed: boolean }[];
  /** What the word judge learned (word_judge_learned), newest first. */
  judged?: {
    t: number;
    word: string;
    verdict: "typo" | "misspelling" | "new_word" | "unsure";
    correct: string;
    action:
      | { kind: "fix"; fix: string }
      | { kind: "add"; word: string }
      | { kind: "nothing" };
    from?: string;
  }[];
  /** How Sokki writes English (english_spelling). */
  english?: "american" | "british" | "both" | null;
  /** First start: setup instead of the main window, resuming from `saved`
   * (what setup keeps in localStorage across a relaunch). */
  setup?: { saved?: Record<string, unknown> };
  /** The OS the app thinks it runs on (Tauri's os plugin); macOS by
   * default. "windows" shows the Windows build's UI (no meetings, Ctrl
   * shortcuts) without a Windows PC. */
  os?: "macos" | "windows";
  /** macOS permissions at start; a request grants Microphone and
   * Accessibility, Screen only after a relaunch (as macOS does). */
  perms?: { mic: boolean; acc: boolean; scr: boolean };
  /** Another page than the main window, e.g. the call window. */
  path?: string;
  /** Overrides for the first meeting ("Wochenplanung Produkt"), e.g. its
   * speakers or `mailed`. */
  m1?: Record<string, unknown>;
  /** Email addresses Sokki already knows, per person. */
  emails?: Record<string, string[]>;
  /** People's tags (design B, 2026-12-02): own domains, tags per person,
   * tags per domain. Invented domains only. */
  tags?: {
    own?: string[];
    people?: Record<string, string[]>;
    domains?: Record<string, string[]>;
    /** Extra named voices: [name, email, meetings]. */
    voices?: [string, string, number][];
  };
  /** More fake answers, by command name; `{ __throw: x }` fails with x. */
  extra?: Record<string, unknown>;
  /** What `machine_profile` reports (src-tauri/src/machine.rs); by default
   * an M1 Pro with 16 GB, or with `os: "windows"` the 2-vCPU GitHub
   * runner without a GPU. Made-up, no real machine's serials. */
  machine?: Record<string, unknown>;
  /** Overrides for the meeting settings, e.g. the language model. */
  meetingSettings?: Record<string, unknown>;
  /** Overrides for top-level app settings (e.g. dictation_cleanup_cli). */
  appSettings?: Record<string, unknown>;
  /** The coach's pages: invented ones ("full", the default), or none
   * written yet ("none"). */
  coach?: "full" | "none";
  /** Who reads the transcripts (a cloud or CLI model); this Mac by default. */
  coachSendsTo?: string;
  /** The profile's prompt as a Claude session set it through `sokki coach
   * prompt --set` (invented text); Sokki's own by default. */
  coachPrompt?: { text: string; by: string; at_ms: number };
  /** The summary's language model, as the picker names it
   * ("claude_cli|sonnet"); none by default. */
  summaryModel?: string;
  /** The coach's page "Wer du bist": an invented one ("full", the default
   * with coach "full"), none yet ("none"), one being written ("running"),
   * or a page a hijacked model could write ("attack"), or one with a CDN
   * chart ("chart"). */
  profile?: "full" | "none" | "running" | "attack" | "chart";
  /** Another HTML for "Wer du bist" (e.g. a page a real model wrote from
   * made-up meetings, `examples/profile_run.rs`), with `profile` "full". */
  profileHtml?: string;
  /** The coach's page "Diese Woche": an invented one ("full", the default
   * with coach "full"), none yet ("none"), or one being written
   * ("running"). */
  week?: "full" | "none" | "running";
  /** The week page's prompt as a Claude session set it (invented text);
   * Sokki's own by default. */
  coachWeekPrompt?: { text: string; by: string; at_ms: number };
  /** The notes space's folder (Notizraum A): note paths and their text; a
   * path ending in "/" is an empty folder. Default: `FAKE_VAULT`. */
  vault?: Record<string, string>;
};

/** An invented notes folder, like the design board's (Notizraum A). */
export const FAKE_VAULT: Record<string, string> = {
  "Projekte/Gartenhaus/Planung.md":
    "Fundament muss vor dem Frost stehen. Holz bestellen, sobald die [[Angebote Holz]] verglichen sind; Maße wie in [[Skizze Grundriss]].\n\n## Offen\n- [x] Maße mit dem Schreiner klären\n- [ ] Bei der Gemeinde nach der Genehmigung fragen\n- [ ] Dach: Blech oder Bitumen?\n\n## Material\n- Kanthölzer 9×9, 24 Stück\n- Schrauben, Winkel, Folie\n",
  "Projekte/Gartenhaus/Angebote Holz.md":
    "# Angebote Holz\n\n| Händler | Preis |\n|---|---|\n| Holzhof Nord | 1.240 € |\n| Sägewerk Ost | 1.180 € |\n",
  "Projekte/Gartenhaus/Skizze Grundriss.md": "3 × 4 m, Tür nach Süden.\n",
  "Projekte/Website/Startseite.md":
    "Neue Startseite: **ruhiger**, weniger Text.\n",
  "Ideen/Hochbeet.md": "Hochbeet aus Lärche, 2 m lang.\n",
  "Ideen/Kräuterspirale.md": "Thymian, Salbei, Rosmarin oben.\n",
  "Lesekreis/November.md": "Wir lesen *Der Garten* bis Kapitel 4.\n",
  "Rezepte/Brot.md": "500 g Mehl, 350 ml Wasser, 10 g Salz.\n",
  "Rezepte/Kürbissuppe.md": "Hokkaido, Ingwer, Kokosmilch.\n",
  "Reisen/Herbst.md": "Hütte im Harz, drei Nächte.\n",
  "Einkaufsliste.md": "- Milch\n- Äpfel\n",
};

function fixtures(s: Scenario) {
  const now = new Date();
  const at = (daysAgo: number, h: number, m = 0) => {
    const d = new Date(
      now.getFullYear(),
      now.getMonth(),
      now.getDate() - daysAgo,
      h,
      m,
    );
    // RFC 3339 with the local offset, as the app writes it.
    const off = -d.getTimezoneOffset();
    const sign = off >= 0 ? "+" : "-";
    const pad = (n: number) => String(Math.abs(n)).padStart(2, "0");
    return `${d.getFullYear()}-${pad(d.getMonth() + 1)}-${pad(d.getDate())}T${pad(d.getHours())}:${pad(d.getMinutes())}:00${sign}${pad(Math.trunc(off / 60))}:${pad(off % 60)}`;
  };
  const done = { kind: "done" };
  const meeting = (
    id: string,
    title: string | null,
    startedAt: string,
    minutes: number,
    app: string | null,
    status: object = done,
  ) => ({
    id,
    started_at: startedAt,
    duration_s: minutes * 60,
    status,
    tracks: ["mic.flac", "system.flac"],
    source_app: app,
    title,
    note_path: `/tmp/sokki-notes/${id}.md`,
    speakers: ["Du", "Lea", "Jonas"],
    warnings: [],
    summary_missing: null,
    audio_deleted: false,
    online: true,
    summary_model: s.notesPaths ? "builtin|gemma-4-e4b" : null,
  });
  const meetings = s.empty
    ? []
    : [
        ...(s.recording
          ? [
              meeting(
                "rec",
                null,
                new Date(Date.now() - 768_000).toISOString(),
                0,
                "Zoom",
                { kind: "recording" },
              ),
            ]
          : []),
        {
          ...meeting("m1", "Wochenplanung Produkt", at(0, 10), 34, "Zoom"),
          ...(s.m1 ?? {}),
        },
        meeting(
          "m2",
          "Kundengespräch Lieferzeiten",
          at(1, 15, 30),
          48,
          "Google Meet",
        ),
        meeting("m3", "1:1 mit Jonas", at(3, 9), 22, "Microsoft Teams"),
        meeting("m4", "Interview Nutzerforschung", at(9, 14), 41, "Zoom"),
        meeting("m5", null, at(12, 16, 15), 9, null),
        ...(s.notes
          ? [
              {
                ...meeting("n1", "Ideen Herbstaktion", at(0, 14, 20), 0, null),
                tracks: [],
                note_path: null,
                speakers: [],
                online: null,
                note_only: true,
              },
            ]
          : []),
      ];
  // Voices across meetings (Sprecher page); invented people.
  const line = (
    meeting_id: string,
    speaker: string,
    start_s: number,
    text: string,
    title: string,
    daysAgo: number,
  ) => ({
    meeting_id,
    meeting_title: title,
    started_at: at(daysAgo, 10),
    speaker,
    start_s,
    text,
    audio: true,
  });
  const voice = (
    id: string,
    name: string | null,
    meetings: number,
    daysAgo: number,
    extra: object = {},
  ) => ({
    id,
    name,
    is_user: false,
    meetings,
    unnamed: name ? 0 : meetings,
    last: at(daysAgo, 10),
    members: Array.from({ length: meetings }, (_, i) => ({
      meeting_id: `m${i + 1}`,
      speaker: name ?? "Speaker 2",
    })),
    emails: [],
    remembered: false,
    no_mail: false,
    suggestion: null,
    lines: [],
    ...extra,
  });
  const voices = s.empty
    ? []
    : [
        voice("a", null, 13, 0, {
          suggestion: {
            name: "Mara Keller",
            email: "mara@example.com",
            invited: 11,
            of: 13,
          },
          lines: [
            line(
              "m1",
              "Speaker 2",
              312,
              "Die Preise kläre ich bis Mittwoch mit dem Vertrieb.",
              "Wochenplanung Produkt",
              0,
            ),
            line(
              "m2",
              "Speaker 3",
              95,
              "Das Angebot für den Kunden geht morgen raus.",
              "Kundengespräch Lieferzeiten",
              1,
            ),
            line(
              "m4",
              "Speaker 2",
              1210,
              "Ich übernehme die Folien für Freitag.",
              "Interview Nutzerforschung",
              9,
            ),
          ],
        }),
        voice("b", null, 12, 1, {
          suggestion: {
            name: "Tim Hoffmann",
            email: null,
            invited: 7,
            of: 12,
          },
        }),
        voice("c", null, 5, 6),
        voice("u", "Du", 17, 0, { is_user: true }),
        ...(s.tags?.voices ?? []).map(([name, email, n], i) =>
          voice(`t${i}`, name, n, i, { emails: [email] }),
        ),
        voice("l", "Lea Brandt", 9, 0, {
          remembered: true,
          emails: ["lea@example.com"],
        }),
        voice("j", "Jonas Weber", 4, 3, {
          unnamed: 2,
          members: [
            { meeting_id: "m1", speaker: "Jonas Weber" },
            { meeting_id: "m2", speaker: "Jonas Weber" },
            { meeting_id: "m3", speaker: "Speaker 2" },
            { meeting_id: "m4", speaker: "Speaker 3" },
          ],
        }),
      ];
  return {
    voices,
    tasksPrompt: tasksPrompt(s.lang ?? "de"),
    settings: {
      onboarding_completed: !s.setup,
      app_language: s.lang,
      // A new install starts with the default (dark); `theme` then only
      // sets macOS's appearance.
      theme: s.setup ? "dark" : s.theme,
      vocabulary_learned: s.learned ?? [],
      vocabulary_heard_as: s.heardAs ?? [],
      english_spelling: s.english ?? null,
      typo_fixes: (s.typos ?? [])
        .filter((t) => t.fixed)
        .map((t) => ({ typed: t.typed, fix: t.fix })),
      debug_mode: false,
      selected_model: "parakeet",
      shortcut_activation: "hold_or_toggle",
      keyboard_implementation: "tauri",
      bindings: {
        transcribe: {
          id: "transcribe",
          name: "Transcribe",
          description: "",
          // Windows' own defaults (settings.rs), as the real app has them.
          default_binding: s.os === "windows" ? "ctrl+space" : "option+space",
          current_binding: s.os === "windows" ? "ctrl+space" : "option+space",
        },
        meeting: {
          id: "meeting",
          name: "Meeting",
          description: "",
          default_binding: s.os === "windows" ? "ctrl+shift+m" : "option+m",
          current_binding: s.os === "windows" ? "ctrl+shift+m" : "option+m",
        },
        cancel: {
          id: "cancel",
          name: "Cancel",
          description: "",
          default_binding: "escape",
          current_binding: "escape",
        },
      },
      meetings: {
        notes_dir: null,
        user_name: "Du",
        ...(s.summaryModel
          ? {
              summary_enabled: true,
              llm_provider: s.summaryModel.split("|")[0],
              cli_model: s.summaryModel.split("|")[1] ?? "",
            }
          : {}),
        coach_enabled: true,
        coach_profile_auto: true,
        coach_profile_model: "",
        coach_profile_prompt: s.coachPrompt?.text ?? "",
        coach_profile_prompt_by: s.coachPrompt?.by ?? "",
        coach_profile_prompt_at_ms: s.coachPrompt?.at_ms ?? 0,
        coach_week_prompt: s.coachWeekPrompt?.text ?? "",
        coach_week_prompt_by: s.coachWeekPrompt?.by ?? "",
        coach_week_prompt_at_ms: s.coachWeekPrompt?.at_ms ?? 0,
        diarization_enabled: true,
        glossary: s.glossary ?? ["Sokki", "Parakeet", "Obsidian", "Tauri"],
        detection_enabled: true,
        // Off by default (Robin, 2026-12-07; meeting/chat_notice.rs).
        chat_notice: "never",
        chat_notice_text: "",
        footer_enabled: true,
        phone_link_enabled: false,
        call_names_enabled: true,
        // On by default since 2026-11-25 (meeting/mail.rs).
        mail_notes_auto: true,
        mail_notes_auto_set: false,
        mail_notes_in_person: false,
        mail_transcript: true,
        silence_hint_enabled: true,
        // On by default since 2026-11-26 (meeting/auto.rs).
        auto_start_enabled: true,
        auto_start_set: false,
        auto_start_show_after_s: 60,
        auto_start_min_talk_s: 120,
        // On by default; works with calendar access (meeting/reminder.rs).
        reminders_enabled: true,
        reminder_lead_s: 180,
        google_calendars: [],
        keep_audio_days: 0,
        keep_video_days: 90,
        meeting_clips: "days30",
        speaker_sample_hours: 48,
        only_my_voice: false,
        ...s.meetingSettings,
      },
      videos: { enabled: true, display: null },
      custom_words: ["Sokki", "Parakeet", "Obsidian", "Tauri"],
      ...s.appSettings,
    },
    meetings,
    // What Search finds (search_passages, search_thread): invented turns,
    // own notes and the dictations below, one unit each.
    corpus: s.empty ? [] : searchCorpus(meetings, at),
    // The notes space's folder (notes_space_*): invented notes.
    vault: FAKE_VAULT,
    // The coach's pages (crate::coach, sokki_engine::profile): invented.
    profiles: {
      who: profileData(
        meetings,
        s.profile ??
          (s.empty || (s.coach ?? "full") !== "full" ? "none" : "full"),
        "who",
        s.profileHtml,
      ),
      week: profileData(
        meetings,
        s.week ?? (s.empty || (s.coach ?? "full") !== "full" ? "none" : "full"),
        "week",
      ),
    } as Record<string, ReturnType<typeof profileData>>,
    people: [
      { person_id: "p-me", name: "Du", is_me: true, meetings: 5 },
      { person_id: "p-jonas", name: "Jonas", is_me: false, meetings: 3 },
      { person_id: "p-lea", name: "Lea", is_me: false, meetings: 4 },
    ],
    note: {
      summary:
        (s.notesPaths
          ? "**TL;DR:** Release 1.4 kommt Donnerstag ohne Export; Lea klärt bis Mittwoch die Preise.\n\n"
          : "") +
        "- Release 1.4 geht am Donnerstag raus, ohne Export.\n- Lea klärt bis Mittwoch die Preise mit dem Vertrieb.\n- Nächste Woche testen fünf Nutzer das Onboarding.",
      transcript:
        "[00:00] Lea: Gut, dann fangen wir an. Erstes Thema ist das Release.\n[00:06] Jonas: Ich würde den Export lieber auf 1.5 schieben.\n[00:12] Du: Einverstanden. Dann geht 1.4 am Donnerstag raus.\n[00:19] Lea: Und die Preise kläre ich bis Mittwoch mit dem Vertrieb.",
      combined: "",
    },
    stats: {
      improve: true,
      errors: true,
      support: false,
      buyers: false,
      texts: false,
      dictation_audio: false,
      shared: false,
      buyer: null,
      clips: s.empty ? 0 : 412,
      folder: "/tmp/voice",
      total_seconds: s.empty ? 0 : 31 * 3600 + 900,
      bytes: s.empty ? 0 : 2.4e9,
      seconds_by_language: s.empty ? {} : { de: 80000, en: 32000 },
      seconds_by_source: s.empty ? {} : { meeting: 98000, dictation: 14000 },
      donated_clips: 0,
      donated_seconds: 0,
      typos: false,
      typos_sent: 0,
    },
    totals: {
      seconds: s.empty ? 0 : 31 * 3600 + 900,
      words: s.empty ? 0 : 12480,
      meetings: s.empty ? 0 : 36,
    },
    history: s.empty
      ? []
      : [
          {
            id: 3,
            file_name: "a.wav",
            timestamp: Math.floor(Date.now() / 1000) - 600,
            saved: false,
            title: "",
            transcription_text:
              "Kannst du mir bis morgen die Zahlen für November schicken? Dann baue ich die Folien fertig.",
            post_processed_text: null,
            post_process_prompt: null,
            post_process_requested: false,
            source_name: null,
            language: "de",
            language_source: null,
            meeting_id: null,
            meeting_track: null,
          },
          {
            id: 2,
            file_name: "b.wav",
            timestamp: Math.floor(Date.now() / 1000) - 7200,
            saved: false,
            title: "",
            transcription_text:
              "Danke für das Gespräch heute, ich melde mich bis Freitag mit einem Vorschlag.",
            post_processed_text: null,
            post_process_prompt: null,
            post_process_requested: false,
            source_name: null,
            language: "de",
            language_source: null,
            meeting_id: null,
            meeting_track: null,
          },
        ],
  };
}

/** An invented "Wer du bist" page, as `sokki_engine::profile` stores it:
 * the model's HTML, its citations checked (data-label added, one marked
 * unverified), with "read more" links and Claude/ChatGPT chips. */
export const WHO_FRAGMENT = `<style>.brief{display:flex;flex-direction:column;gap:14px}.card{background:var(--sk-card);border:1px solid var(--sk-line);border-radius:12px;padding:14px 16px}.lead{font-size:16px}.lead b{color:var(--sk-accent-ink)}.row{display:grid;grid-template-columns:210px 1fr 32px;gap:10px;align-items:center;margin:6px 0}.pole{font-size:11px;color:var(--sk-faint)}.n{font-weight:650;text-align:right}.big{font-size:28px;font-weight:650}.fun{display:grid;grid-template-columns:repeat(3,1fr);gap:10px}.fun b{font-size:20px;display:block}.more{font-size:12px;margin-top:8px}</style>
<div class="brief">
<div class="card"><h3>Kurz gesagt</h3><p class="lead">Du denkst <b>offen und schnell</b> und bringst andere mit Fragen weiter. Unangenehmes gibst du gern ab: <a data-cite="m3@12:28" data-label="1:1 mit Jonas · 12:28">Mach ich, ich hab ja eh die Druckerei.</a></p></div>
<div class="card"><h3>Dein Job, geraten</h3><p>Produktleitung in einem kleinen Team, Holland-Code <b>EIA</b>. Deine beste Frage: <a data-cite="m1@08:05" data-label="Wochenplanung Produkt · 08:05">Was wollen wir hier eigentlich lernen?</a></p><p class="more"><a data-link="https://de.wikipedia.org/wiki/RIASEC-Modell">Mehr zum Holland-Code</a></p></div>
<div class="card"><h3>Big Five</h3>
<div class="row"><span>Offenheit<br><span class="pole">bleibt beim Bewährten ↔ sucht Neues</span></span><svg viewBox="0 0 100 8" width="100%" height="8" preserveAspectRatio="none"><rect width="100" height="8" rx="4" fill="var(--sk-wash)"/><rect x="62" width="26" height="8" rx="4" fill="var(--sk-accent)" opacity=".25"/><circle cx="78" cy="4" r="4" fill="var(--sk-accent)"/></svg><span class="n">8</span></div>
<div class="row"><span>Gewissenhaftigkeit<br><span class="pole">locker ↔ gründlich</span></span><svg viewBox="0 0 100 8" width="100%" height="8" preserveAspectRatio="none"><rect width="100" height="8" rx="4" fill="var(--sk-wash)"/><rect x="30" width="34" height="8" rx="4" fill="var(--sk-accent)" opacity=".25"/><circle cx="48" cy="4" r="4" fill="var(--sk-accent)"/></svg><span class="n">5</span></div>
<p>Du übernimmst lieber selbst: <span data-unverified="">Ich mach das alles allein.</span></p>
<p class="more"><a data-link="https://de.wikipedia.org/wiki/Big_Five_(Psychologie)">Big Five auf Wikipedia</a> · Frag nach: <a data-ask="claude" data-q="Eine Schätzung aus meinen Meetings sagt: Offenheit 8 von 10, Gewissenhaftigkeit 5 von 10. Was heißt das für meine Arbeit, und wie belastbar ist so eine Schätzung?">Claude</a><a data-ask="chatgpt" data-q="Eine Schätzung aus meinen Meetings sagt: Offenheit 8 von 10, Gewissenhaftigkeit 5 von 10. Was heißt das für meine Arbeit, und wie belastbar ist so eine Schätzung?">ChatGPT</a></p></div>
<div class="card"><h3>Gleichklang</h3><span class="big">0,91</span> <span class="pole">mit Lea, über 4 Meetings</span><p>Mit Lea sprichst du am ähnlichsten: gleiche kleine Wörter, gleiches Tempo.</p><p class="more"><a data-link="https://en.wikipedia.org/wiki/Language_style_matching">Language Style Matching</a></p></div>
<div class="card"><h3>Chronotyp</h3><p>Deine meisten Fragen stellst du <b>vormittags</b>, am wenigsten am Freitagnachmittag.</p></div>
<div class="card fun"><div><span class="pole">MBTI</span><b>ENTP</b></div><div><span class="pole">DISC</span><b>D mit C</b></div><div><span class="pole">Enneagramm</span><b>7</b></div></div>
</div>`;

/** An invented "Diese Woche" page: the week against the usual, three
 * things to try, Gottman. */
export const WEEK_FRAGMENT = `<style>.brief{display:flex;flex-direction:column;gap:14px}.card{background:var(--sk-card);border:1px solid var(--sk-line);border-radius:12px;padding:14px 16px}.nums{display:grid;grid-template-columns:repeat(3,1fr);gap:10px}.nums b{font-size:26px;display:block}.pole{font-size:11px;color:var(--sk-faint)}ol{margin:0;padding-left:20px}ol li{margin:6px 0}.ratio{font-size:28px;font-weight:650}</style>
<div class="brief">
<div class="card"><h3>Kurz gesagt</h3><div class="nums"><div><b>38 %</b><span class="pole">Redeanteil · sonst 45 %</span></div><div><b>14</b><span class="pole">Fragen · sonst 9</span></div><div><b>5</b><span class="pole">Meetings · sonst 6</span></div></div></div>
<div class="card"><h3>Diese Woche ausprobieren</h3><ol>
<li><b>Frag früher, was ihr lernen wollt.</b> Deine beste Frage kam spät: <a data-cite="m1@08:05" data-label="Wochenplanung Produkt · 08:05">Was wollen wir hier eigentlich lernen?</a></li>
<li><b>Gib eine Aufgabe ab, bevor du sie nimmst.</b> <a data-cite="m3@12:28" data-label="1:1 mit Jonas · 12:28">Mach ich, ich hab ja eh die Druckerei.</a></li>
<li><b>Sag früh, was du brauchst.</b> Dann musst du später nicht nachfassen.</li>
</ol></div>
<div class="card"><h3>Gottman diese Woche</h3><span class="ratio">6 : 1</span> <span class="pole">Gottman: ab 5 : 1 stabil</span><p><b>Rechtfertigung</b>, 2× in 5 Meetings. Gegenmittel, Verantwortung übernehmen: „Den Teil hätte ich früher anstoßen können.“ <a data-link="https://www.gottman.com/blog/the-four-horsemen-recognizing-criticism-contempt-defensiveness-and-stonewalling/">Die vier Reiter</a></p></div>
</div>`;

/** A profile with a chart drawn by Chart.js from a CDN (the model may load
 * libraries since 2 Dec 2026). Without network the same script draws the
 * bars itself, and says which it did in `data-chart`. */
export const CHART_FRAGMENT = `<style>.card{background:var(--sk-card);border:1px solid var(--sk-line);border-radius:var(--sk-radius-card);padding:14px 16px}</style>
<div class="card"><h3>Wortschatz pro Meeting</h3><canvas id="c" width="560" height="180" data-chart="pending"></canvas></div>
<script src="https://cdn.jsdelivr.net/npm/chart.js@4.4.1/dist/chart.umd.min.js"></script>
<script>
(function(){
  var c = document.getElementById("c"), css = getComputedStyle(document.documentElement);
  var v = function(n){ return css.getPropertyValue(n).trim(); };
  var data = [62, 71, 58, 80, 75];
  if (window.Chart) {
    new Chart(c, { type: "bar", data: { labels: ["Mo","Di","Mi","Do","Fr"], datasets: [{ data: data, backgroundColor: v("--sk-accent"), borderRadius: 6 }] },
      options: { animation: false, responsive: false, plugins: { legend: { display: false } }, scales: { x: { grid: { display: false }, ticks: { color: v("--sk-muted") } }, y: { grid: { color: v("--sk-line") }, ticks: { color: v("--sk-muted") } } } } });
    c.setAttribute("data-chart", "chartjs");
  } else {
    var g = c.getContext("2d"); g.fillStyle = v("--sk-accent");
    data.forEach(function(d, i){ g.fillRect(20 + i * 108, 170 - d * 2, 80, d * 2); });
    c.setAttribute("data-chart", "inline");
  }
})();
</script>`;

/** Sokki's prompt for "Aufgaben abarbeiten lassen", read from the Rust
 * source, so the fake shows exactly what the app does. */
function tasksPrompt(lang: string): string {
  const src = readFileSync(
    new URL("../crates/sokki-engine/src/workflows/tasks.rs", import.meta.url),
    "utf8",
  );
  const name = lang.startsWith("de") ? "DE" : "EN";
  const m = src.match(
    new RegExp(`pub const DEFAULT_PROMPT_${name}: &str = "([\\s\\S]*?)";\\n`),
  );
  if (!m) throw new Error(`DEFAULT_PROMPT_${name} not found in tasks.rs`);
  return m[1].replace(/\\"/g, '"');
}

/** A profile a hijacked model could write: scripts that try to reach
 * Sokki (tests/profile-attack.html). They run, and none gets through. */
export const ATTACK_FRAGMENT = readFileSync(
  new URL("./profile-attack.html", import.meta.url),
  "utf8",
);

function profileData(
  meetings: { id: string; started_at: string }[],
  mode: "full" | "none" | "running" | "attack" | "chart",
  kind: "who" | "week",
  own?: string,
) {
  const started = meetings
    .map((m) => Date.parse(m.started_at))
    .filter(Number.isFinite);
  const created = Date.now() - 2 * 86_400_000;
  const html =
    own ??
    (mode === "chart"
      ? CHART_FRAGMENT
      : mode === "attack"
        ? ATTACK_FRAGMENT
        : kind === "week"
          ? WEEK_FRAGMENT
          : WHO_FRAGMENT);
  const profile =
    mode === "full" || mode === "attack" || mode === "chart"
      ? {
          html,
          created_ms: created,
          model: "Claude Opus",
          meetings: 5,
          // "Diese Woche" reads the seven days before it was written.
          from_ms:
            kind === "week"
              ? Math.max(Math.min(...started), created - 6 * 86_400_000)
              : Math.min(...started),
          to_ms:
            kind === "week"
              ? Math.min(Math.max(...started), created)
              : Math.max(...started),
          cites_kept: 2,
          cites_unverified: mode === "full" && kind === "who" ? 1 : 0,
        }
      : null;
  return {
    profile,
    running: mode === "running",
    can_write: true,
    error: null as string | null,
    next_ms: profile ? created + (kind === "who" ? 28 : 5) * 86_400_000 : null,
    sends_to: null as string | null,
  };
}

/** One searchable unit, as the index has it (`sokki-index` passages). */
type Unit = {
  kind: "meeting" | "notes" | "dictation";
  source_ref: string;
  title: string | null;
  date: string;
  start_ms: number | null;
  speaker: string | null;
  person_id: string | null;
  text: string;
  app: string | null;
  /** A decision from the meeting's list that this turn is the evidence of. */
  decision?: string;
};

function searchCorpus(
  meetings: { id: string; title: string | null; started_at: string }[],
  at: (daysAgo: number, h: number, m?: number) => string,
): Unit[] {
  const m = (id: string) => meetings.find((x) => x.id === id)!;
  const turn = (
    id: string,
    s: number,
    speaker: string,
    text: string,
    decision?: string,
  ): Unit => ({
    kind: "meeting",
    source_ref: id,
    title: m(id).title,
    date: m(id).started_at,
    start_ms: s * 1000,
    speaker,
    person_id: `p-${speaker === "Du" ? "me" : speaker.toLowerCase()}`,
    text,
    app: null,
    decision,
  });
  return [
    turn(
      "m3",
      95,
      "Jonas",
      "Der Export für die Kunden braucht noch zwei Wochen.",
    ),
    turn("m3", 102, "Du", "Dann sprechen wir das im Wochentermin an."),
    turn("m2", 610, "Lea", "Die Kunden fragen jede Woche nach dem Export."),
    turn(
      "m2",
      618,
      "Jonas",
      "Ich kann den Export bis Freitag als Vorschau bauen.",
    ),
    turn(
      "m1",
      0,
      "Lea",
      "Gut, dann fangen wir an. Erstes Thema ist das Release.",
    ),
    turn(
      "m1",
      6,
      "Jonas",
      "Ich würde den Export lieber auf 1.5 schieben.",
      "Export kommt mit 1.5.",
    ),
    turn("m1", 12, "Du", "Einverstanden. Dann geht 1.4 am Donnerstag raus."),
    turn(
      "m1",
      19,
      "Lea",
      "Und die Preise kläre ich bis Mittwoch mit dem Vertrieb.",
    ),
    {
      kind: "notes",
      source_ref: "m1",
      title: m("m1").title,
      date: m("m1").started_at,
      start_ms: null,
      speaker: null,
      person_id: null,
      text: "Export: erst nach 1.5, Vorschau für zwei Kunden",
      app: null,
    },
    {
      kind: "dictation",
      source_ref: "3",
      title: null,
      date: at(0, 12),
      start_ms: null,
      speaker: null,
      person_id: null,
      text: "Kannst du mir bis morgen die Zahlen für November schicken? Dann baue ich die Folien fertig.",
      app: "Mail",
    },
    {
      kind: "dictation",
      source_ref: "2",
      title: null,
      date: at(0, 10),
      start_ms: null,
      speaker: null,
      person_id: null,
      text: "Danke für das Gespräch heute, ich melde mich bis Freitag mit einem Vorschlag.",
      app: null,
    },
  ];
}

export async function open(page: Page, s: Scenario) {
  page.on("pageerror", (e) =>
    console.log("PAGEERROR", e.message.slice(0, 400)),
  );
  page.on(
    "console",
    (m) =>
      m.type() === "error" && console.log("CONSOLE", m.text().slice(0, 400)),
  );
  const data = fixtures(s);
  await page.addInitScript(
    ({ data, s }) => {
      const w = window as any;
      // Tauri injects itself into the main frame only (its init scripts
      // are `for_main_frame_only`, tauri 2.11 manager/webview.rs): the
      // coach profile's sandboxed frame gets nothing of it, here neither.
      if (window !== window.top) return;
      try {
        // A first run starts with nothing stored, once: a reload keeps
        // what the page stored since.
        if (s.firstRun) {
          if (!sessionStorage.getItem("cleared")) {
            localStorage.clear();
            sessionStorage.setItem("cleared", "1");
          }
        } else {
          // Personen and Wörterbuch are pages of Einstellungen (Leiste 1).
          const inSettings =
            s.section === "speakers" || s.section === "vocabulary";
          if (s.section)
            localStorage.setItem(
              "sokki.section",
              inSettings ? "settings" : s.section,
            );
        }
        if (s.setup?.saved && !sessionStorage.getItem("seeded")) {
          localStorage.setItem(
            "sokki.onboarding",
            JSON.stringify(s.setup.saved),
          );
          sessionStorage.setItem("seeded", "1");
        }
      } catch {}
      // Every command the page sends, in order (no event plumbing).
      w.__calls = [] as string[];
      if (s.emails) w.__emails = JSON.parse(JSON.stringify(s.emails));
      w.__tagModel = {
        own: [...(s.tags?.own ?? [])],
        people: JSON.parse(JSON.stringify(s.tags?.people ?? {})),
        domains: JSON.parse(JSON.stringify(s.tags?.domains ?? {})),
        declined: [] as string[],
      };
      w.__emailsOf = (name: string): string[] =>
        (w.__emails ?? {})[name] ??
        data.voices.find((v: any) => v.name === name)?.emails ??
        [];
      w.__personTags = (name: string, isUser = name === "Du") => {
        const m = w.__tagModel;
        const manual: string[] = m.people[name] ?? [];
        const domains = w
          .__emailsOf(name)
          .map((e: string) => e.split("@")[1])
          .filter(Boolean);
        const out: { tag: string; source: string; domain: string | null }[] =
          [];
        const scoped =
          manual.includes("internal") || manual.includes("external");
        if (!scoped && isUser)
          out.push({ tag: "internal", source: "auto", domain: null });
        else if (!scoped && m.own.length && domains.length) {
          const own = domains.find((d: string) => m.own.includes(d));
          out.push({
            tag: own ? "internal" : "external",
            source: "auto",
            domain: own ?? domains[0],
          });
        }
        for (const tg of manual)
          if (!out.some((x) => x.tag === tg))
            out.push({ tag: tg, source: "manual", domain: null });
        for (const d of domains)
          for (const tg of m.domains[d] ?? [])
            if (!out.some((x) => x.tag === tg))
              out.push({ tag: tg, source: "domain", domain: d });
        return out;
      };
      w.__args = [] as [string, unknown][];
      const perm = { ...(s.perms ?? { mic: true, acc: true, scr: true }) };
      w.__TAURI_OS_PLUGIN_INTERNALS__ =
        s.os === "windows"
          ? {
              platform: "windows",
              os_type: "windows",
              family: "windows",
              version: "10.0.26100",
              arch: "x86_64",
              eol: "\r\n",
              exe_extension: "exe",
            }
          : {
              platform: "macos",
              os_type: "macos",
              family: "unix",
              version: "26.0",
              arch: "aarch64",
              eol: "\n",
              exe_extension: "",
            };
      // The fake index: units as passages (see `searchCorpus`).
      const search = (
        query: string,
        kinds: string[],
        person: string | null,
        since: number | null,
      ) => {
        const words = query.toLowerCase().split(/\s+/).filter(Boolean);
        const esc = (x: string) => x.replace(/[.*+?^${}()|[\]\\]/g, "\\$&");
        const re = new RegExp(`(${words.map(esc).join("|")})`, "gi");
        const corpus = data.corpus as any[];
        return corpus
          .map((u, i) => ({ u, i }))
          .filter(
            ({ u }) =>
              words.every((w) => u.text.toLowerCase().includes(w)) &&
              (!kinds.length || kinds.includes(u.kind)) &&
              (!person || u.person_id === person) &&
              (since === null || Date.parse(u.date) >= since),
          )
          .map(({ u, i }) => {
            const near = (j: number) => {
              const n = corpus[j];
              return n &&
                n.kind === "meeting" &&
                n.source_ref === u.source_ref &&
                u.kind === "meeting"
                ? { speaker: n.speaker, start_ms: n.start_ms, text: n.text }
                : null;
            };
            const stamp = (ms: number) => {
              const t = Math.floor(ms / 1000);
              return `${String(Math.floor(t / 60)).padStart(2, "0")}:${String(t % 60).padStart(2, "0")}`;
            };
            const prefix =
              u.kind === "dictation" ? "d" : u.kind === "notes" ? "n" : "m";
            return {
              cite:
                u.start_ms === null
                  ? `${prefix}:${u.source_ref}`
                  : `${prefix}:${u.source_ref}@${stamp(u.start_ms)}`,
              kind: u.kind,
              source_ref: u.source_ref,
              title: u.title,
              date: u.date,
              started_ms: Date.parse(u.date),
              app: u.app,
              start_ms: u.start_ms,
              end_ms: u.start_ms === null ? null : u.start_ms + 5000,
              speaker: u.speaker,
              person_id: u.person_id,
              name_confirmed: u.speaker ? true : null,
              has_audio: u.kind === "meeting" ? true : null,
              approx_time: false,
              parts: u.text
                .split(re)
                .filter(Boolean)
                .map((x: string) => ({
                  text: x,
                  hit: words.includes(x.toLowerCase()),
                })),
              before: near(i - 1),
              after: near(i + 1),
              decision: u.decision,
            };
          })
          .sort((x, y) => y.started_ms - x.started_ms);
      };
      let nextId = 1;
      const listeners: Record<string, number[]> = {};
      w.__emit = (event: string, payload: unknown) => {
        for (const h of listeners[event] ?? [])
          w[`_${h}`]?.({ event, id: h, payload });
      };
      // The notes space's folder, in memory (sokki_vault's rules: folders
      // first, names case-insensitive, free names "X 2", .trash on delete).
      const vault: Record<string, string | null> = {};
      for (const [p, text] of Object.entries(s.vault ?? data.vault)) {
        if (p.endsWith("/")) vault[p.slice(0, -1)] = null;
        else vault[p] = text;
      }
      const parent = (p: string) =>
        p.includes("/") ? p.slice(0, p.lastIndexOf("/")) : "";
      const folders = () => {
        const f = new Set<string>();
        for (const [p, t] of Object.entries(vault)) {
          if (t === null) f.add(p);
          let q = parent(p);
          while (q) {
            f.add(q);
            q = parent(q);
          }
        }
        return f;
      };
      const exists = (p: string) => p in vault || folders().has(p);
      const free = (dir: string, base: string, ext: string) => {
        for (let n = 1; ; n++) {
          const name = `${n === 1 ? base : `${base} ${n}`}${ext}`;
          const p = dir ? `${dir}/${name}` : name;
          if (!exists(p)) return p;
        }
      };
      const vaultList = () => {
        const all = [
          ...[...folders()].map((p) => ({ path: p, dir: true })),
          ...Object.entries(vault)
            .filter(([, t]) => t !== null)
            .map(([p]) => ({ path: p, dir: false })),
        ];
        const key = (p: string, dir: boolean) =>
          p
            .split("/")
            .map(
              (part, i, arr) =>
                `${i < arr.length - 1 || dir ? 0 : 1}${part.toLowerCase()}`,
            )
            .join("/");
        return all
          .sort((a, b) => (key(a.path, a.dir) < key(b.path, b.dir) ? -1 : 1))
          .map((e) => ({ ...e, modified_ms: 0 }));
      };
      const moveTree = (from: string, to: string) => {
        for (const p of Object.keys(vault))
          if (p === from || p.startsWith(`${from}/`)) {
            vault[to + p.slice(from.length)] = vault[p];
            delete vault[p];
          }
      };
      w.__vault = vault;
      // An edit made outside Sokki (Obsidian, an editor): the watcher's event.
      w.__vaultEdit = (path: string, text: string | undefined) => {
        const was = path in vault;
        if (text === undefined) delete vault[path];
        else vault[path] = text;
        w.__emit("notes-space-changed", {
          added: !was && text !== undefined ? [path] : [],
          changed: was && text !== undefined ? [path] : [],
          removed: text === undefined ? [path] : [],
        });
      };
      const answers: Record<string, (a: any) => unknown> = {
        notes_space_open: () => ({
          root: "/Users/test/Notizen",
          name: "Notizen",
          entries: vaultList(),
        }),
        notes_space_set_root: (a) => {
          for (const k of Object.keys(vault)) delete vault[k];
          const name = (a.path as string).split("/").pop();
          return { root: a.path, name, entries: [] };
        },
        notes_space_list: () => vaultList(),
        notes_space_read: (a) => vault[a.path] ?? "",
        notes_space_write: (a) => {
          vault[a.path] = a.text;
          return null;
        },
        notes_space_create_note: (a) => {
          const p = free(a.folder, a.name, ".md");
          vault[p] = "";
          return p;
        },
        notes_space_create_folder: (a) => {
          const p = free(a.parent, a.name, "");
          vault[p] = null;
          return p;
        },
        notes_space_rename: (a) => {
          const dir = !(a.path in vault) || vault[a.path] === null;
          let name = a.name as string;
          if (!dir && !name.endsWith(".md")) name += ".md";
          const to = parent(a.path) ? `${parent(a.path)}/${name}` : name;
          if (exists(to)) throw `taken: ${name}`;
          moveTree(a.path, to);
          return to;
        },
        notes_space_move: (a) => {
          const name = (a.path as string).split("/").pop() as string;
          const dir = !(a.path in vault) || vault[a.path] === null;
          const to = dir
            ? free(a.folder, name, "")
            : free(a.folder, name.replace(/\.md$/, ""), ".md");
          moveTree(a.path, to);
          return to;
        },
        notes_space_delete: (a) => {
          for (const p of Object.keys(vault))
            if (p === a.path || p.startsWith(`${a.path}/`)) delete vault[p];
          return null;
        },
        notes_space_search: (a) => {
          const words = (a.query as string)
            .toLowerCase()
            .split(/\s+/)
            .filter(Boolean);
          const notes = Object.entries(vault).filter(([, t]) => t !== null);
          const stem = (p: string) =>
            p.split("/").pop()!.replace(/\.md$/, "").toLowerCase();
          const names = notes
            .filter(([p]) => words.every((x) => p.toLowerCase().includes(x)))
            .sort(([a1], [b1]) => {
              const q = words.join(" ");
              const r = (p: string) =>
                stem(p) === q ? 0 : stem(p).startsWith(q) ? 1 : 2;
              return r(a1) - r(b1) || a1.length - b1.length;
            })
            .map(([p]) => ({
              path: p,
              kind: "name",
              line: null,
              snippet: null,
            }));
          if (!words.length) return names;
          const texts: unknown[] = [];
          for (const [p, t] of notes)
            (t as string).split("\n").forEach((l, i) => {
              if (words.every((x) => l.toLowerCase().includes(x)))
                texts.push({
                  path: p,
                  kind: "text",
                  line: i + 1,
                  snippet: l.trim(),
                });
            });
          return [...names, ...texts];
        },
        notes_space_resolve_link: (a) => {
          const t = (a.target as string).toLowerCase();
          const here = parent(a.from).toLowerCase();
          const hits = Object.keys(vault)
            .filter((p) => vault[p] !== null)
            .filter(
              (p) =>
                p.toLowerCase().replace(/\.md$/, "") === t ||
                p.split("/").pop()!.toLowerCase().replace(/\.md$/, "") === t,
            )
            .sort(
              (x, y) =>
                Number(parent(y).toLowerCase() === here) -
                  Number(parent(x).toLowerCase() === here) ||
                x.length - y.length,
            );
          return hits[0] ?? null;
        },
        notes_space_reveal: () => null,
        get_app_settings: () => data.settings,
        set_meeting_settings: (a: any) => {
          data.settings.meetings = a.settings;
          return null;
        },
        get_retired_models: () => [],
        // A copy, like a real reply: the page sees what changed.
        list_meetings: () => JSON.parse(JSON.stringify(data.meetings)),
        is_meeting_recording: () =>
          data.meetings.some((m: any) => m.status.kind === "recording"),
        get_meeting_note: () => data.note,
        // Search: every word in the text, as a substring (the index also
        // folds accents and ranks; enough for the page).
        search_passages: (a) => {
          const found = (
            kinds: string[],
            person: string | null,
            since: number | null,
          ) => search(a.queryText, kinds, person, since);
          const hits = found(a.kinds, a.person, a.sinceMs);
          let hint = null;
          if (!hits.length) {
            const tips = [];
            if (a.person) {
              const n = found(a.kinds, null, a.sinceMs).length;
              if (n) tips.push(`person:${n}`);
            }
            if (a.sinceMs !== null) {
              const n = found(a.kinds, a.person, null).length;
              if (n) tips.push(`date:${n}`);
            }
            if (a.kinds.length) {
              const n = found([], a.person, a.sinceMs).length;
              if (n) tips.push(`kind:${n}`);
            }
            hint = tips.length ? `relax ${tips.join(" ")}` : "no_match";
          }
          const shown = hits.slice(0, a.limit ?? 50);
          return {
            query: a.queryText,
            passages: shown,
            total: hits.length,
            sources: new Set(hits.map((p: any) => p.source_ref)).size,
            took_ms: 1,
            hint,
          };
        },
        search_thread: (a) => {
          const hits = search(a.queryText, ["meeting"], a.person, a.sinceMs);
          const steps = hits
            .map((p: any) => ({
              role: p.decision ? "decision" : "mention",
              passage: p,
              item: p.decision ?? null,
              pointer: false,
            }))
            .sort(
              (x: any, y: any) =>
                x.passage.started_ms - y.passage.started_ms ||
                x.passage.start_ms - y.passage.start_ms,
            );
          const first = steps.find((x: any) => x.role === "mention");
          if (first) first.role = "first";
          return {
            query: a.queryText,
            steps,
            meetings: new Set(steps.map((x: any) => x.passage.source_ref)).size,
            took_ms: 1,
          };
        },
        search_people: () => data.people,
        search_warm: () => null,
        coach_state: () => ({
          enabled: true,
          sends_to: s.coachSendsTo ?? null,
        }),
        coach_profile: (a) => {
          const p = JSON.parse(JSON.stringify(data.profiles[a.kind ?? "who"]));
          if (s.coachSendsTo) p.sends_to = s.coachSendsTo;
          return p;
        },
        coach_default_prompt: (a) =>
          a.kind === "week"
            ? "Du bekommst die Transkripte einer Arbeitswoche einer Person …\n\n1. Kurz gesagt: die Woche in großen Zahlen, verglichen mit „usual“ …"
            : "Du bekommst die Transkripte der letzten Arbeitsmeetings einer Person …\n\nSchreib wie ein guter Kollege, der Feedback gibt: ehrlich und warm, auf Augenhöhe, nie wie ein Urteil.\n\n1. Kurz gesagt: zuerst die Stärken …",
        // A page's "read more" link and its Claude/ChatGPT chips: Rust
        // opens them (commands/coach.rs); here they're noted.
        coach_open_link: (a) => {
          (w.__opened ??= []).push(a.url);
          return null;
        },
        coach_ask: (a) => {
          (w.__asked ??= []).push([a.chat, a.question]);
          return null;
        },
        // Settings asks for the dictation cleanup's model: on disk here.
        dictation_cleanup_model: () => ({
          state: "ready",
          size: 5_075_824_736,
          download: null,
        }),
        // The built-in summary model, on a Mac with room for it.
        summary_model_setup: () => ({
          memory_bytes: 16 * 2 ** 30,
          builtin: "ready",
          download: null,
        }),
        // The AI programs (`sokki mcp`): all connected, so setup skips its
        // step; a test passes its own states in `extra` or `__ai`.
        ai_programs: () =>
          (w.__ai ??= {
            programs: [
              ["claude-desktop", "Claude Desktop", true, "connected"],
              ["claude-code", "Claude Code", true, "connected"],
              ["codex", "Codex", true, "connected"],
              ["cursor", "Cursor", false, "off"],
            ].map(([id, name, installed, state]) => ({
              id,
              name,
              installed,
              state,
            })),
            reopen_claude: false,
          }),
        ai_programs_set: (a) => {
          const view = (w.__ai ??= answers.ai_programs({}));
          w.__ai = {
            programs: view.programs.map((p: any) =>
              a.ids.includes(p.id)
                ? { ...p, state: a.on ? "connected" : "off" }
                : p,
            ),
            reopen_claude:
              view.reopen_claude || a.ids.includes("claude-desktop"),
          };
          return null;
        },
        ai_programs_reopen_claude: () => {
          if (w.__ai) w.__ai.reopen_claude = false;
          return null;
        },
        find_llm_clis: () =>
          JSON.parse(
            JSON.stringify(
              (w.__clis ??= s.clis ?? [
                {
                  provider: "claude_cli",
                  path: "/usr/local/bin/claude",
                  logged_in: true,
                },
              ]),
            ),
          ),
        list_copilot_models: () => {
          if (w.__copilotModelsError) {
            return Promise.reject(w.__copilotModelsError);
          }
          return [
            { id: "auto", name: "Auto", is_auto: true },
            {
              id: "claude-sonnet-4.6",
              name: "Claude Sonnet 4.6",
              is_auto: false,
            },
            { id: "gpt-5.4", name: "GPT-5.4", is_auto: false },
          ];
        },
        // Installs (when missing) and signs in, like set_up_llm_cli: the
        // steps as events, then the CLI signed in; with a model, the notes
        // use it. `__setUpFails` makes it fail like a broken download.
        set_up_llm_cli: (a: any) =>
          new Promise((resolve, reject) => {
            (w.__setUps ??= []).push(a);
            const clis = (w.__clis ??= s.clis ?? []);
            let c = clis.find((x: any) => x.provider === a.provider);
            const emit = (step: string, url: string | null = null) =>
              w.__emit("llm-cli-setup", {
                provider: a.provider,
                step,
                url,
                error: null,
              });
            if (!c) setTimeout(() => emit("installing"), 50);
            setTimeout(
              () => emit("signing_in", "https://auth.example.invalid/x"),
              400,
            );
            setTimeout(() => {
              if (w.__setUpFails) {
                emit("failed");
                reject("the installer failed: connection reset");
                return;
              }
              if (!c) {
                const bin =
                  a.provider === "codex_cli"
                    ? "codex"
                    : a.provider === "copilot_cli"
                      ? "copilot"
                      : "claude";
                c = {
                  provider: a.provider,
                  path: `/Users/test/.local/bin/${bin}`,
                  logged_in: true,
                };
                clis.push(c);
              }
              c.logged_in = true;
              if (a.useModel !== null && a.useModel !== undefined) {
                data.settings.meetings = {
                  ...data.settings.meetings,
                  summary_enabled: true,
                  llm_provider: a.provider,
                  cli_model: a.useModel,
                };
              }
              emit("done");
              resolve(JSON.parse(JSON.stringify(c)));
            }, 900);
          }),
        summary_default_prompt: () =>
          "You write meeting notes from the transcript of a recorded meeting.\n\nRules:\n- Use only information that is explicitly stated. …\n- Write all text values in {{language}}.\n{{speakers}}\n…",
        coach_profile_rewrite: (a) => {
          w.__profileRewrites = (w.__profileRewrites ?? 0) + 1;
          (w.__profileRewriteKinds ??= []).push(a.kind);
          const p = data.profiles[a.kind ?? "who"];
          p.running = true;
          p.error = null;
          return JSON.parse(JSON.stringify(p));
        },
        // Own notes: what was typed, per meeting.
        get_meeting_notes: (a) => (w.__notes ??= {})[a.id] ?? "",
        set_meeting_notes: (a) => {
          (w.__notes ??= {})[a.id] = a.text;
          // A note's first line is its title, as in Rust.
          const r = data.meetings.find((m: any) => m.id === a.id);
          if (r?.note_only && !r.title_by_hand)
            r.title = (a.text as string).split("\n")[0].trim() || null;
          if (r?.note_only)
            setTimeout(() => w.__emit("meeting-changed", { id: a.id }), 0);
          return null;
        },
        delete_meeting: (a) => {
          data.meetings = data.meetings.filter((m: any) => m.id !== a.id);
          return null;
        },
        new_note: () => {
          const id = `n${data.meetings.length + 1}`;
          data.meetings.unshift({
            id,
            started_at: new Date().toISOString(),
            duration_s: 0,
            status: { kind: "done" },
            tracks: [],
            source_app: null,
            title: null,
            note_path: null,
            speakers: [],
            warnings: [],
            summary_missing: null,
            audio_deleted: false,
            online: null,
            note_only: true,
          });
          return id;
        },
        // The note becomes a recording meeting; its lines move along.
        start_meeting_from_note: (a) => {
          const r = data.meetings.find((m: any) => m.id === a.id);
          const id = "rec-from-note";
          (w.__notes ??= {})[id] = w.__notes[a.id] ?? "";
          data.meetings = data.meetings.filter((m: any) => m.id !== a.id);
          data.meetings.unshift({
            ...r,
            id,
            started_at: new Date().toISOString(),
            status: { kind: "recording" },
            title: null,
            note_only: false,
            tracks: ["mic.flac"],
          });
          return id;
        },
        // Live text per meeting id; a test pushes lines into `__live`.
        meeting_live_transcript: (a) => (w.__live ?? {})[a.id] ?? [],
        voice_data_stats: () => data.stats,
        voice_data_set_choice: (a: any) => {
          data.stats = { ...data.stats, [a.choice]: a.on };
          return null;
        },
        voice_data_community: () => ({ donors: 0, notice: null }),
        usage_totals: () => data.totals,
        get_history_entries: () => ({ entries: data.history, has_more: false }),
        meeting_llm_status: () => ({ state: "ready" }),
        list_voice_profiles: () => [],
        list_voices: () => ({
          voices: data.voices.map((v: any) => ({
            ...v,
            tags: v.name
              ? w.__personTags(v.is_user ? "Du" : v.name, v.is_user)
              : [],
          })),
          once: data.voices.length ? 21 : 0,
        }),
        meeting_speaker_proposals: () => [],
        meeting_voice_offer: () => [],
        voice_offer_done: () => null,
        // Email addresses, per person: kept like voice-profiles.json.
        name_voice: (a) => {
          const all = ((w.__emails ??= {})[a.name as string] ??= []);
          for (const e of a.emails as string[])
            if (!all.includes(e)) all.push(e);
          // The meetings get the name; two speakers with one name merge.
          for (const m of a.members as {
            meeting_id: string;
            speaker: string;
          }[]) {
            const r = data.meetings.find((x: any) => x.id === m.meeting_id);
            if (!r) continue;
            r.speakers = [
              ...new Set(
                r.speakers.map((x: string) => (x === m.speaker ? a.name : x)),
              ),
            ];
          }
          return (a.members as unknown[]).length + 1;
        },
        learn_voice_sample: () => ({
          learned: true,
          closer_to: null,
          reason: "learned",
        }),
        undo_naming: () => null,
        // Someone who was there but said nothing (meeting/present.rs).
        add_meeting_person: (a) => {
          const r = data.meetings.find((m: any) => m.id === a.id);
          const name = (a.name as string).trim();
          if ((a.emails as string[]).length)
            (w.__emails ??= {})[name] = a.emails;
          if (
            r &&
            !r.speakers.includes(name) &&
            !(r.present ?? []).includes(name)
          )
            r.present = [...(r.present ?? []), name];
          return null;
        },
        remove_meeting_person: (a) => {
          const r = data.meetings.find((m: any) => m.id === a.id);
          if (r)
            r.present = (r.present ?? []).filter((p: string) => p !== a.name);
          return null;
        },
        meeting_invited: () => [],
        meeting_mail_send_to: (a) => ({
          at: new Date().toISOString(),
          to: a.emails,
          auto: false,
        }),
        // People's tags, as meeting_core::tags::TagRules works them out.
        person_tags: (a) => w.__personTags(a.name as string),
        known_tags: () => {
          const count: Record<string, number> = {};
          for (const v of data.voices)
            if (v.name)
              for (const x of w.__personTags(v.name))
                count[x.tag] = (count[x.tag] ?? 0) + 1;
          for (const list of Object.values(w.__tagModel.domains) as string[][])
            for (const tg of list) count[tg] ??= 0;
          return Object.entries(count)
            .sort((x, y) => y[1] - x[1] || x[0].localeCompare(y[0]))
            .map(([tag, people]) => ({ tag, people }));
        },
        set_person_tags: (a) => {
          const name = a.name as string;
          const before: string[] = w.__tagModel.people[name] ?? [];
          const next = [...new Set(a.tags as string[])];
          w.__tagModel.people[name] = next;
          const added = next.filter((x) => !before.includes(x));
          const domain = (w.__emailsOf(name)[0] ?? "").split("@")[1] ?? "";
          let ask = null;
          for (const tg of added) {
            if (!domain || ["gmail.com", "gmx.de", "web.de"].includes(domain))
              break;
            if (tg === "external") continue;
            const own = w.__tagModel.own.includes(domain);
            const has = (w.__tagModel.domains[domain] ?? []).includes(tg);
            if (own || has) continue;
            if (w.__tagModel.declined.includes(`${domain} ${tg}`)) continue;
            ask = {
              domain,
              tag: tg,
              others: data.voices
                .filter(
                  (v: any) =>
                    v.name &&
                    v.name !== name &&
                    w
                      .__emailsOf(v.name)
                      .some((e: string) => e.endsWith(`@${domain}`)),
                )
                .map((v: any) => v.name),
            };
            break;
          }
          return { tags: w.__personTags(name), ask };
        },
        answer_domain_tag: (a) => {
          const m = w.__tagModel;
          if (!a.yes) m.declined.push(`${a.domain} ${a.tag}`);
          else if (a.tag === "internal") m.own.push(a.domain);
          else (m.domains[a.domain as string] ??= []).push(a.tag);
          return null;
        },
        remove_domain_tag: (a) => {
          const m = w.__tagModel;
          m.domains[a.domain as string] = (
            m.domains[a.domain as string] ?? []
          ).filter((x: string) => x !== a.tag);
          return null;
        },
        person_emails: (a) => (w.__emails ??= {})[a.name as string] ?? [],
        set_person_emails: (a) => {
          (w.__emails ??= {})[a.name as string] = a.emails;
          return null;
        },
        person_mail_opt_out: (a) => !!(w.__noMail ??= {})[a.name as string],
        set_person_mail_opt_out: (a) => {
          const name = a.name as string;
          const optOut = !!(a.noMail ?? a.no_mail);
          (w.__noMail ??= {})[name] = optOut;
          for (const v of data.voices) {
            if (v.name === name) v.no_mail = optOut;
          }
          return null;
        },
        // A tenth of a second of silence.
        speaker_clip: () =>
          "data:audio/wav;base64,UklGRkQGAABXQVZFZm10IBAAAAABAAEAgD4AAAB9AAACABAAZGF0YSAGAAA=",
        delete_voice_profile: () => null,
        get_available_models: () => [],
        machine_profile: () =>
          s.machine ??
          (s.os === "windows"
            ? {
                os: "windows",
                arch: "x86_64",
                apple_silicon: false,
                chip: "AMD EPYC 7763 64-Core Processor",
                logical_cores: 2,
                memory_bytes: 8 * 2 ** 30,
                gpus: [],
              }
            : {
                os: "macos",
                arch: "aarch64",
                apple_silicon: true,
                chip: "Apple M1 Pro",
                logical_cores: 10,
                memory_bytes: 16 * 2 ** 30,
                gpus: [
                  { name: "Apple M1 Pro", integrated: true, vram_mb: 10923 },
                ],
              }),
        get_active_notices: () => [],
        get_available_microphones: () => [],
        get_available_output_devices: () => [],
        switch_meeting_microphone: () => null,
        get_current_model: () => "parakeet",
        "plugin:macos-permissions|check_accessibility_permission": () =>
          perm.acc,
        "plugin:macos-permissions|check_microphone_permission": () => perm.mic,
        "plugin:macos-permissions|request_accessibility_permission": () => {
          perm.acc = true;
        },
        "plugin:macos-permissions|request_microphone_permission": () => {
          perm.mic = true;
        },
        screen_permission: () => perm.scr,
        // macOS's prompt, then the switch: allowed a moment later.
        request_screen_permission: () => {
          const was = perm.scr;
          setTimeout(() => (perm.scr = true), 300);
          return was;
        },
        request_system_audio_permission: () => null,
        video_list: () => [],
        // The recording pill's screen button (macOS): out at first; a
        // press takes it in or out (video/mod.rs `toggle`).
        meeting_screen_on: () => !!w.__screenOn,
        toggle_meeting_screen: () => (w.__screenOn = !w.__screenOn),
        is_supporter_code: () => false,
        // Notes to everyone (meeting/mail.rs): nothing to send, no Gmail.
        meeting_mail_preview: () => ({
          event: null,
          to: [],
          skipped: [],
          subject: null,
          body: null,
          problem: "no_event",
          mailed: null,
          sending: false,
          in_person: false,
        }),
        mail_objections: () => [],
        mail_setup: () => ({ calendar: "allowed", accounts: [], error: null }),
        // Windows: classic Outlook is there, not connected yet
        // (meeting/calendar.rs); the Mac's calendar stays unasked.
        meeting_calendar_access: () =>
          s.os === "windows" ? (w.__outlook ?? "not_determined") : null,
        // Workflows (commands/workflows.rs): the default on with Claude
        // Code, three own hooks, two prepared things waiting. Invented.
        workflows_view: () => {
          const wf = (w.__wf ??= {
            tasks: {
              on: true,
              agent: "claude",
              last_status: "ok",
              last_at: Date.now() - 3600e3,
            },
            hooks: [
              {
                name: "crm-notiz",
                on: "calendar.upcoming",
                cron: null,
                before_s: 900,
                run: "./crm-notiz.sh",
                enabled: true,
                last_status: "ok",
                last_at: Date.now() - 4 * 3600e3,
                toml: '[[hook]]\nname   = "crm-notiz"\non     = "calendar.upcoming"\nbefore = "15m"\nrun    = "./crm-notiz.sh"',
                last_log: "/tmp/hooks/logs/crm-notiz.log",
              },
              {
                name: "notes-to-git",
                on: "meeting.note_ready",
                cron: null,
                before_s: null,
                run: "./notes-to-git.sh",
                enabled: true,
                last_status: "ok",
                last_at: Date.now() - 2 * 3600e3,
                toml: '[[hook]]\nname  = "notes-to-git"\non    = "meeting.note_ready"\nrun   = "./notes-to-git.sh"\nscope = ["summary", "tasks"]',
                last_log: "/tmp/hooks/logs/notes-to-git.log",
              },
              {
                name: "slack-status-on",
                on: "meeting.started",
                cron: null,
                before_s: null,
                run: "./slack-status.sh in-a-call",
                enabled: true,
                last_status: "ok",
                last_at: Date.now() - 5 * 3600e3,
                toml: '[[hook]]\nname    = "slack-status-on"\non      = "meeting.started"\nrun     = "./slack-status.sh in-a-call"\ntimeout = "30s"',
                last_log: "/tmp/hooks/logs/slack-status-on.log",
              },
              {
                name: "weekly-retro",
                on: "schedule",
                cron: "0 17 * * fri",
                before_s: null,
                run: "./weekly-retro.sh",
                enabled: true,
                last_status: null,
                last_at: null,
                toml: '[[hook]]\nname = "weekly-retro"\non   = "schedule"\ncron = "0 17 * * fri"\nrun  = "./weekly-retro.sh"',
                last_log: null,
              },
            ],
            waiting: [
              {
                meeting_id: "m-herbst",
                meeting_title: "Herbstaktion planen",
                item_id: "1",
                kind: "mail",
                task: "Angebot für 500 Plakate anfragen",
                title: "Angebotsanfrage an Druckerei Kranich",
                summary:
                  "Anfrage für 500 Plakate A2 bis 15. Januar, mit Preis für 1.000 Stück.",
                to: ["angebote@druckerei-kranich.example"],
                subject: "Angebot: 500 Plakate A2",
                body: "Guten Tag,\n\nfür unsere Herbstaktion bitten wir um ein Angebot für 500 Plakate in A2, Lieferung bis 15. Januar. Bitte nennen Sie auch den Preis für 1.000 Stück.\n\nViele Grüße",
                file_path: null,
                agent: "Claude Code",
                at: new Date().toISOString(),
              },
              {
                meeting_id: "m-herbst",
                meeting_title: "Herbstaktion planen",
                item_id: "2",
                kind: "file",
                task: "Budget-Übersicht für Lena",
                title: "Budget-Übersicht Herbstaktion",
                summary:
                  "Tabelle mit zwei Varianten (500 und 1.000 Plakate). Lenas Adresse fehlt noch.",
                to: [],
                subject: "",
                body: "",
                file_path: "/tmp/budget.md",
                agent: "Claude Code",
                at: new Date().toISOString(),
              },
            ],
          });
          return {
            tasks: wf.tasks,
            hooks: wf.hooks,
            hooks_error: null,
            hooks_file: "~/.config/sokki/hooks.toml",
            waiting: wf.waiting,
            agents: w.__wfAgents ?? [
              { id: "claude", label: "Claude Code", installed: true },
              { id: "codex", label: "Codex", installed: false },
              { id: "copilot", label: "GitHub Copilot", installed: false },
            ],
            slack_available: true,
            slack_connected: false,
            gmail: null,
            // As commands/workflows.rs gives them (tasks.rs, cli_llm.rs).
            tasks_defaults: {
              prompt: data.tasksPrompt,
              flags_claude:
                '--tools Read,Edit,Write,Bash --permission-mode dontAsk --allowedTools "Read(./**),Edit(./**),Bash(sokki search:*),Bash(sokki get:*),Bash(sokki meetings:*),Bash(sokki tasks:*),Bash(sokki decisions:*),Bash(sokki people:*)"',
              flags_codex:
                "--sandbox workspace-write -c 'web_search=\"disabled\"'",
              flags_copilot:
                '--allow-tools Read,Edit,Write,Bash --workspace-only --deny-urls --allow-commands "sokki search,sokki get,sokki meetings,sokki tasks,sokki decisions,sokki people"',
              model_claude: "opus",
              model_codex: "",
              model_copilot: "",
            },
            sokki_bin:
              "/Applications/Sokki.app/Contents/Resources/resources/bin/sokki",
          };
        },
        // Aufgaben (commands/tasks.rs): two invented meetings; the first
        // two tasks are the ones the workflows mock prepared things for.
        tasks_list: () =>
          (w.__tasks ??= [
            {
              meeting_id: "m-web",
              meeting_title: "Wochenplanung Web-Team",
              date: new Date(Date.now() - 2 * 3600e3).toISOString(),
              text: "Checkout-Formular auf dem Handy durchtesten",
              owner: "Ich",
              mine: true,
              done: false,
              at_ms: 724000,
              quote:
                "Kannst du das Formular auf dem Handy noch mal durchklicken, bevor wir live gehen?",
              due_text: "bis Freitag",
            },
            {
              meeting_id: "m-web",
              meeting_title: "Wochenplanung Web-Team",
              date: new Date(Date.now() - 2 * 3600e3).toISOString(),
              text: "PR für das neue Checkout fertig machen",
              owner: "Tomás Reyes",
              mine: false,
              done: false,
              at_ms: 511000,
              quote:
                "Ich mach den PR bis Donnerstag fertig, dann kann Alex drüberschauen.",
              due_text: "bis Donnerstag",
            },
            {
              meeting_id: "m-herbst",
              meeting_title: "Herbstaktion planen",
              date: new Date(Date.now() - 26 * 3600e3).toISOString(),
              text: "Angebot für 500 Plakate anfragen",
              owner: "Ich",
              mine: true,
              done: false,
              at_ms: 192000,
              quote: "Frag du bitte bei der Druckerei nach 500 Plakaten an.",
              due_text: null,
            },
            {
              meeting_id: "m-herbst",
              meeting_title: "Herbstaktion planen",
              date: new Date(Date.now() - 26 * 3600e3).toISOString(),
              text: "Budget-Übersicht für Lena",
              owner: "Ich",
              mine: true,
              done: false,
              at_ms: 1300000,
              quote: "Mach Lena bitte eine kurze Übersicht, was das kostet.",
              due_text: null,
            },
            {
              meeting_id: "m-herbst",
              meeting_title: "Herbstaktion planen",
              date: new Date(Date.now() - 26 * 3600e3).toISOString(),
              text: "Plakatentwurf an die Agentur schicken",
              owner: "Lena Vogel",
              mine: false,
              done: true,
              at_ms: 845000,
              quote: "Den Entwurf schick ich heute noch an die Agentur.",
              due_text: null,
            },
          ]),
        task_set_done: (a) => {
          answers.tasks_list({});
          (w.__taskTicks ??= []).push(`${a.done ? "x" : "-"}:${a.text}`);
          for (const t of w.__tasks)
            if (t.meeting_id === a.meetingId && t.text === a.text)
              t.done = a.done;
          return null;
        },
        task_hand_off: (a) => {
          answers.workflows_view({});
          (w.__handOffs ??= []).push(`${a.agent}:${a.text}`);
          setTimeout(() => {
            w.__wf.waiting.push({
              meeting_id: a.meetingId,
              meeting_title: "Wochenplanung Web-Team",
              item_id: "3",
              kind: "mail",
              task: a.text,
              title: "Testbericht an Alex",
              summary:
                "Formular auf zwei Handys durchgeklickt: zwei Fehler im Feld PLZ, Screenshots im Ordner.",
              to: ["alex@example.com"],
              subject: "Checkout auf dem Handy: zwei Fehler",
              body: "Hallo Alex,\n\nich habe das Formular auf iPhone und Pixel durchgeklickt. Im Feld PLZ springt die Tastatur auf Buchstaben, und der Weiter-Knopf verschwindet hinter ihr.\n\nViele Grüße",
              file_path: null,
              agent: a.agent === "codex" ? "Codex" : "Claude Code",
              at: new Date().toISOString(),
            });
            w.__emit("task-hand-off-done", {
              meeting_id: a.meetingId,
              text: a.text,
              ok: true,
              error: null,
            });
          }, w.__handOffMs ?? 400);
          return null;
        },
        workflows_open_log: (a) => {
          (w.__wfLogs ??= []).push(a.name);
          return null;
        },
        workflows_set_hook: (a) => {
          answers.workflows_view({});
          for (const h of w.__wf.hooks) if (h.name === a.name) h.enabled = a.on;
          return answers.workflows_view({});
        },
        workflows_set_tasks: (a) => {
          answers.workflows_view({});
          w.__wf.tasks = { ...w.__wf.tasks, on: a.on, agent: a.agent };
          return answers.workflows_view({});
        },
        workflows_item: (a) => {
          answers.workflows_view({});
          (w.__wfActions ??= []).push(`${a.action}:${a.itemId}`);
          if (a.action !== "open")
            w.__wf.waiting = w.__wf.waiting.filter(
              (x: any) =>
                !(x.meeting_id === a.meetingId && x.item_id === a.itemId),
            );
          return answers.workflows_view({});
        },
        workflows_chat: async (a) => {
          answers.workflows_view({});
          await new Promise((r) => setTimeout(r, 300));
          w.__wfChat = a.messages;
          if (!w.__wf.hooks.some((h: any) => h.name === "aufgaben-csv"))
            w.__wf.hooks.push({
              name: "aufgaben-csv",
              on: "meeting.note_ready",
              cron: null,
              before_s: null,
              run: "python3 ./aufgaben-csv.py",
              enabled: false,
              last_status: null,
              last_at: null,
              toml: '[[hook]]\nname    = "aufgaben-csv"\non      = "meeting.note_ready"\nrun     = "python3 ./aufgaben-csv.py"\nenabled = false',
              last_log: null,
            });
          return {
            text: "Ich habe den Hook „aufgaben-csv“ angelegt und an einem erfundenen Meeting getestet. Er ist noch aus.",
            card: {
              name: "aufgaben-csv",
              title: "Offene Aufgaben in eine CSV",
              when: "Wenn die Notiz eines Meetings fertig ist",
              then: "Datum, Titel und deine offenen Aufgaben als Zeile in ~/Documents/aufgaben-log.csv",
              data_to: [],
              tested: true,
              test_summary:
                "Lief ohne Fehler, hat nur angezeigt, nichts geschrieben.",
              on: "meeting.note_ready",
            },
            agent: "Claude Code",
            seconds: 31,
          };
        },
        workflows_install_skill: () => ["~/.claude/skills/sokki/SKILL.md"],
        gmail_status: () => ({ available: false, connected: null }),
        chat_notice_default_line: (a) =>
          a.german
            ? "Ich nehme lokal mit Sokki auf. Wer das nicht möchte, schreibt „stopp“."
            : "I'm recording locally with Sokki. If that's not okay, type “stop”.",
        sokki_line: (a) =>
          a.german
            ? "Von KI zusammengefasst. Lokal, kostenlos, Open Source. Diktier-App und Meeting-Notetaker: sokki.org"
            : "Summarized by AI. Local, free, open source. Dictation app and meeting notetaker: sokki.org",
        // Abbreviations (dictionary.rs): the Wörterbuch page keeps the list.
        dictionary_abbreviation_suggestions: () => [
          { short: "vllt", long: "vielleicht" },
          { short: "wsl", long: "wahrscheinlich" },
        ],
        macos_text_replacements: () => [],
        dictionary_abbreviation_guess: (a) =>
          ({ eig: "eigentlich", wsl: "wahrscheinlich" })[a.short as string] ??
          null,
        dictionary_set_abbreviations: (a) => {
          const st = data.settings as any;
          st.abbreviations = a.list;
          st.meetings.glossary = st.meetings.glossary.filter(
            (w: string) => !a.list.some((x: any) => x.short === w),
          );
          return null;
        },
        // Spelling (dictionary.rs): English spelling and repeated typos.
        dictionary_repeated_typos: () => s.typos ?? [],
        word_judge_learned: () => s.judged ?? [],
        word_judge_undo: (a: { word: string }) => {
          s.judged = (s.judged ?? []).filter((j) => j.word !== a.word);
          (window as any).__undone = [
            ...((window as any).__undone ?? []),
            a.word,
          ];
          return null;
        },
        change_english_spelling_setting: (a) => {
          (data.settings as any).english_spelling = a.value;
          return null;
        },
        change_dictation_cleanup_cli_setting: (a) => {
          (data.settings as any).dictation_cleanup_cli = a.enabled;
          return null;
        },
        change_dictation_cleanup_cli_provider_setting: (a) => {
          (data.settings as any).dictation_cleanup_cli_provider = a.provider;
          return null;
        },
        dictionary_add_typo_fix: (a) => {
          for (const t of s.typos ?? [])
            if (t.typed === a.typed) t.fixed = true;
          return null;
        },
        dictionary_remove_typo_fix: (a) => {
          for (const t of s.typos ?? [])
            if (t.typed === a.typed) t.fixed = false;
          return null;
        },
        "plugin:app|version": () => "0.0.0-test",
        "plugin:os|locale": () => s.lang,
        "plugin:event|listen": (a) => {
          (listeners[a.event] ??= []).push(a.handler);
          return a.handler;
        },
      };
      w.__TAURI_INTERNALS__ = {
        metadata: {
          currentWindow: { label: "main" },
          currentWebview: { windowLabel: "main", label: "main" },
        },
        transformCallback: (cb: (x: unknown) => void, once = false) => {
          const id = nextId++;
          w[`_${id}`] = (x: unknown) => {
            if (once) delete w[`_${id}`];
            cb?.(x);
          };
          return id;
        },
        unregisterCallback: (id: number) => delete w[`_${id}`],
        convertFileSrc: (p: string) => p,
        invoke: async (cmd: string, args: any) => {
          if (!cmd.startsWith("plugin:event|")) {
            w.__calls.push(cmd);
            w.__args.push([cmd, args]);
          }
          // A test can change an answer while it runs (window.__override).
          if (w.__override && cmd in w.__override) return w.__override[cmd];
          if (s.extra && cmd in s.extra) {
            const v = s.extra[cmd] as any;
            if (v && typeof v === "object" && "__throw" in v) throw v.__throw;
            if (v && typeof v === "object" && "__pending" in v)
              return new Promise(() => {});
            return v;
          }
          const f = answers[cmd];
          if (!f && w.__logUnknown) console.log("UNKNOWN " + cmd);
          return f ? f(args ?? {}) : null;
        },
      };
      w.__TAURI_EVENT_PLUGIN_INTERNALS__ = { unregisterListener: () => {} };
    },
    { data, s },
  );
  await page.emulateMedia({ colorScheme: s.theme });
  await page.setViewportSize({ width: 1120, height: 720 });
  await page.goto(s.path ?? "/");
  // Diktate isn't in the sidebar and never reopens on launch: open it the
  // way "Transcribe file" does.
  // Personen and Wörterbuch: Einstellungen, then their entry (Leiste 1,
  // Robin 2026-12-08).
  if (s.section === "speakers" || s.section === "vocabulary") {
    await page
      .locator(
        `[data-settings-section="${s.section === "speakers" ? "people" : "vocabulary"}"]`,
      )
      .click();
  }
  if (s.section === "history") {
    await page.locator("[data-section]").waitFor();
    await page.evaluate(() =>
      window.dispatchEvent(
        new CustomEvent("sokki-open-section", { detail: "history" }),
      ),
    );
  }
}
