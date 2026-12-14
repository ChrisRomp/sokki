#!/usr/bin/env bun
/**
 * Fails on a user-facing text that sends the person to Settings to fix
 * something, unless it is listed below with the button that does it.
 * docs/design/fix-in-place.md. Robin, 14 Dec 2026: "Never do such a flow:
 * The user needs to go manualy in settings and find the right thing:
 * Terrible. It should right there be a one click that starts exactly the
 * resetup."
 *
 * Reads the English and German texts (src/i18n/locales/{en,de}) and the
 * string literals of the app's Rust code (src-tauri/src), which writes some
 * texts itself (mail and Slack errors, lines on a note). Log lines and
 * comments don't count.
 *
 * A new hit: give the problem its button (a `Fix` in src-tauri/src/fix.rs,
 * drawn by `FixButton` in src/lib/fix.tsx) and drop the path from the text,
 * or, when the text only says where a choice lives and nothing is broken,
 * add it to ALLOWED with why.
 *
 *   bun scripts/check-fix-in-place.ts
 */
import { readdirSync, readFileSync, statSync } from "node:fs";
import { join } from "node:path";

const ROOT = join(import.meta.dir, "..");

const SETTINGS =
  /\b(in (the |your )?settings|settings\s*[›→>]|system settings|systemeinstellungen|in den einstellungen|einstellungen\s*[›→>]|unter einstellungen|windows settings|windows-einstellungen)/i;

/** Texts that may name Settings, and why. Key: the translation key, or
 * `rust:<file>` plus a piece of the literal. */
const ALLOWED: Record<string, string> = {
  // Labels of the buttons themselves.
  "fix.openSystemSettings": "the fix button's own label",
  "fix.openWindowsSettings": "the fix button's own label",
  "meetings.settings.remindersOpenSettings":
    "a button label (opens Privacy_Calendars)",
  // Shown next to a button that opens the exact pane.
  "meetings.settings.remindersDenied":
    "has the button remindersOpenSettings next to it",
  "onboarding.permissions.turnOnMac":
    "onboarding opens the pane itself and waits for the switch",
  "onboarding.permissions.turnOnWindows":
    "onboarding opens the pane itself and waits for the switch",
  "onboarding.permissions.accessibility.stale":
    "onboarding opens the pane; the step (remove and add Sokki) only a person can do",
  "screenPermission.step2":
    "ScreenPermissionDialog opens the pane; the switch only a person can flip",
  // Linux: no settings pane Sokki can open (fix.rs SystemPane::url).
  "errors.micPermissionDenied.generic":
    "Linux and others: no pane to open; macOS and Windows get the button",
  // Nothing is broken: they say where a choice lives.
  "onboarding.welcome.noMatch": "says more languages exist, nothing broken",
  "onboarding.done.hint": "says choices can change later, nothing broken",
  "modelTable.tags.translateTitle": "describes a model's feature",
  "settings.postProcessing.api.appleIntelligence.unavailable":
    "hardware and macOS requirement; Sokki can't turn Apple Intelligence on",
  "meetings.lm.cli.uses": "explains what stays on the Mac",
  "speakers.tags.askOthers": "says where the choice can change later",
  "speakers.tags.askNew": "says where the choice can change later",
  // Rust: errors that never reach a person in the window.
  "rust:local_api.rs|Settings → Models":
    "an answer to a script on the local API, not a person",
  "rust:video/mod.rs|Screen Recording isn't allowed":
    "the notice's detail for the log; Sokki shows ScreenPermissionDialog",
};

/** Calls whose text goes to the log only (`note` is reminder.rs's). */
const LOG_CALL = /\b(log::\w+!|(debug|info|warn|error|trace)!\(|note\()/;

const hits: string[] = [];

function walk(o: unknown, key: string, loc: string) {
  if (typeof o === "string") {
    if (SETTINGS.test(o) && !(key in ALLOWED))
      hits.push(`${loc} ${key}: ${o.slice(0, 120)}`);
    return;
  }
  if (o && typeof o === "object")
    for (const [k, v] of Object.entries(o))
      walk(v, key ? `${key}.${k}` : k, loc);
}

for (const loc of ["en", "de"]) {
  const json = JSON.parse(
    readFileSync(
      join(ROOT, "src/i18n/locales", loc, "translation.json"),
      "utf8",
    ),
  );
  walk(json, "", loc);
}

function rustFiles(dir: string): string[] {
  return readdirSync(dir).flatMap((name) => {
    const p = join(dir, name);
    return statSync(p).isDirectory()
      ? rustFiles(p)
      : p.endsWith(".rs")
        ? [p]
        : [];
  });
}

const srcDir = join(ROOT, "src-tauri/src");
for (const file of rustFiles(srcDir)) {
  const rel = file.slice(srcDir.length + 1);
  // Inside a log call, which may span lines: for the log, not a person.
  let inLog = false;
  // A test module (last in the file) holds old texts on purpose.
  let inTests = false;
  readFileSync(file, "utf8")
    .split("\n")
    .forEach((line, i) => {
      const code = line.trim();
      if (code === "#[cfg(test)]") inTests = true;
      if (inTests || code.startsWith("//")) return;
      if (LOG_CALL.test(code)) inLog = true;
      if (inLog) {
        if (/\);\s*$|\),?\s*$/.test(code) && !/[(,]\s*$/.test(code))
          inLog = false;
        return;
      }
      for (const m of code.matchAll(/"((?:[^"\\]|\\.)*)"/g)) {
        const text = m[1];
        if (!SETTINGS.test(text)) continue;
        // A URL that opens the pane is the fix, not a text.
        if (/^(x-apple\.systempreferences|ms-settings):/.test(text)) continue;
        const allowed = Object.keys(ALLOWED).some((k) => {
          const [f, piece] = k.slice(5).split("|");
          return k.startsWith("rust:") && f === rel && text.includes(piece);
        });
        if (!allowed)
          hits.push(`src-tauri/src/${rel}:${i + 1}: ${text.slice(0, 120)}`);
      }
    });
}

// An allowed key that no longer exists or no longer names Settings goes.
const stale = Object.keys(ALLOWED).filter((k) => {
  if (k.startsWith("rust:")) return false;
  const en = JSON.parse(
    readFileSync(join(ROOT, "src/i18n/locales/en/translation.json"), "utf8"),
  );
  const v = k
    .split(".")
    .reduce<unknown>(
      (o, part) =>
        o && typeof o === "object"
          ? (o as Record<string, unknown>)[part]
          : undefined,
      en,
    );
  return typeof v !== "string";
});

if (hits.length || stale.length) {
  if (hits.length) {
    console.log(
      "Texts that send the person to Settings without a button (docs/design/fix-in-place.md):",
    );
    for (const h of hits) console.log(`  ${h}`);
    console.log(
      "Give the problem its one-click fix (src-tauri/src/fix.rs, src/lib/fix.tsx) and drop the path,\n" +
        "or, if nothing is broken, add the key to ALLOWED in scripts/check-fix-in-place.ts with why.",
    );
  }
  if (stale.length)
    console.log(`ALLOWED names keys that are gone: ${stale.join(", ")}`);
  process.exit(1);
}
console.log(
  `fix in place: no text sends the person to Settings without a button (${Object.keys(ALLOWED).length} allowed, each with why)`,
);
