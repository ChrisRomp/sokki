/**
 * Checks that every place that says which platforms Sokki runs on names
 * all the platforms docs/platforms.json lists as public.
 *
 *   bun scripts/check-platforms.ts            # repo files (merge gate)
 *   bun scripts/check-platforms.ts --github   # also the GitHub repo description
 *
 * Why: Robin (2026-12-12): "Wenn wir Linux und windows support hinzufügen:
 * Dann sollte das auch immer website und github repo docs so widerspiegeln!
 * Tuts aber gerade nicht." Windows went public in 0.2.153, and the GitHub
 * description still said "on your Mac" on 12.12. When a platform goes
 * public, move it to "public" in docs/platforms.json: this check then fails
 * until every surface below names it.
 */
import { readFileSync } from "node:fs";
import { execSync } from "node:child_process";
import { join } from "node:path";

const root = join(import.meta.dir, "..");
const read = (p: string) => readFileSync(join(root, p), "utf8");

type Platform = { names: string[] };
const cfg = JSON.parse(read("docs/platforms.json")) as { public: Record<string, Platform> };

// Each surface: a file, what it is, and the passage that lists platforms
// (the first capture group if there is one, else the whole match).
type Surface = { file: string; label: string; passage: RegExp };
const surfaces: Surface[] = [
  { file: "README.md", label: "tagline", passage: /<h3 align="center">([\s\S]*?)<\/h3>/ },
  { file: "README.md", label: "at a glance", passage: /\*\*Sokki at a glance\.\*\*([^\n]*)/ },
  { file: "CLI.md", label: "app flags heading", passage: /## The app's flags \(([^)]*)\)/ },
  { file: "website/index.html", label: "<title>", passage: /<title>([^<]*)<\/title>/ },
  { file: "website/index.html", label: "lead", passage: /<p class="lead">([^<]*)<\/p>/ },
  { file: "website/index.html", label: "operatingSystem", passage: /"operatingSystem": "([^"]*)"/ },
  { file: "website/facts/index.html", label: "Runs on", passage: /<span>Runs on<\/span><span>([^<]*)<\/span>/ },
  { file: "website/facts/index.html", label: "operatingSystem", passage: /"operatingSystem": "([^"]*)"/ },
  { file: "website/get/index.html", label: "headline", passage: /<h2 class="headline">(Sokki is for [^<]*)<\/h2>/ },
  { file: "website/llms.txt", label: "summary", passage: /^> (Sokki:[^\n]*)/m },
  { file: "website/llms-full.txt", label: "platform answer", passage: /\*\*Does it run on[^*]*\*\*([^\n]*)/ },
];

const names = (p: Platform) => new RegExp(`\\b(${p.names.join("|")})\\b`);
const errors: string[] = [];
const check = (where: string, text: string) => {
  for (const [id, p] of Object.entries(cfg.public)) {
    if (!names(p).test(text)) {
      errors.push(`${where} doesn't name ${p.names[0]}, which docs/platforms.json lists as public (${id}). Text: "${text.trim().slice(0, 140)}"`);
    }
  }
};

for (const s of surfaces) {
  const m = read(s.file).match(s.passage);
  if (!m) {
    errors.push(`${s.file} (${s.label}): passage not found. Was it reworded? Fix its pattern in scripts/check-platforms.ts.`);
    continue;
  }
  check(`${s.file} (${s.label})`, m[1] ?? m[0]);
}

if (process.argv.includes("--github")) {
  const desc = execSync("gh repo view feynnon/sokki --json description -q .description", { encoding: "utf8" });
  check("GitHub description of feynnon/sokki (gh repo edit feynnon/sokki --description …)", desc);
  // The repo's social image (link previews of github.com/feynnon/sokki) is
  // website/og.png. Robin, 13.12.: it still said the old Mac-only tagline.
  const og = execSync(
    `gh api graphql -f query='{repository(owner:"feynnon",name:"sokki"){openGraphImageUrl}}' -q .data.repository.openGraphImageUrl`,
    { encoding: "utf8" },
  ).trim();
  const remote = Buffer.from(await (await fetch(og)).arrayBuffer());
  if (!remote.equals(readFileSync(join(root, "website/og.png")))) {
    errors.push("GitHub social preview differs from website/og.png. Upload website/og.png at https://github.com/feynnon/sokki/settings (Social preview › Edit › Upload an image).");
  }
}

if (errors.length) {
  console.error(errors.join("\n"));
  process.exit(1);
}
console.log(`${surfaces.length}${process.argv.includes("--github") ? " + GitHub" : ""} places name ${Object.values(cfg.public).map((p) => p.names[0]).join(", ")}`);
