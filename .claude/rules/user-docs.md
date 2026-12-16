---
paths:
  - "README.md"
  - "CLI.md"
  - "CONFIG.md"
  - "MEETINGS.md"
  - "KNOWN_ISSUES.md"
  - "docs/**"
  - "website/**"
  - "scripts/sokki"
  - "src-tauri/src/settings.rs"
  - "src-tauri/src/cli.rs"
  - "src/i18n/locales/en/**"
  - "crates/sokki/**"
---

# User docs follow the product

Robin (2026-12-12): "Wenn wir Linux und windows support hinzufügen: Dann sollte das auch immer website und github repo docs so widerspiegeln! … dass alle docs (sokki CLI, docs, github, website, etc) up to date sind." On 12.12. Windows had been public for three releases and the GitHub description still said "on your Mac".

- A change users can notice (platform, command, setting, default, limit, model) updates, in the same branch, every place that describes it: README.md, CLI.md (and `scripts/sokki` help), CONFIG.md (`scripts/gen_config_docs.py`), MEETINGS.md, docs/windows.md, docs/omarchy.md, KNOWN_ISSUES.md, and the website (index, facts, get, llms.txt, llms-full.txt). Grep for the old wording.
- Website text goes live with the next release: it needs Robin's OK, as `Website-OK: <his words>` in the merge commit (`scripts/merge-gate.sh` checks it).
- Images and videos count too: look at them (Read shows images; ffmpeg frames for videos). Robin (2026-12-13): "Bitte auch videos und Bilder explizit prüfen". The README poster said "on your Mac" a week after Windows went public. GitHub's social preview must equal website/og.png.
- `docs/platforms.json` lists the public platforms. `scripts/check-platforms.ts` (merge gate) fails until README, CLI.md and the website name each one; with `--github` it also checks the GitHub description (release manager, after every release). Linux moves to "public" when Robin says "Linux veröffentlichen".
