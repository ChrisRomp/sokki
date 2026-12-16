---
paths:
  - "docs/evals.md"
  - "docs/research/**"
  - "mobile/keyboard/tools/**"
  - "scripts/**/*eval*"
  - "scripts/**/*bench*"
  - "scripts/**/*.py"
  - "tests/**"
  - "testdata/**"
  - "crates/meeting-e2e/**"
  - "**/*eval*"
---

# Eval data and test results

Robin (2026-11-26): "Shouldn't be in the repo I guess, but you know, documented and available."

- Eval and test data never goes into the repo. It lives in `$SOKKI_EVALS/<set>/` (default `~/sokki-evals`). Each set has a `README.md` with what it is, its source, its licence, whether it is private or public, how to get or rebuild it, which scripts use it, and its fixed samples.
- `docs/evals.md` is the index. Every new set gets a row there, and public sets also get their source and SHA-256 in `mobile/keyboard/tools/eval_sources.json` (`fetch_evals.py` downloads them).
- Scripts find data with `evals.path()` (Python) or `$SOKKI_EVALS`, never with a hard-coded path. Run outputs go to `$SOKKI_EVALS/runs/<area>/`.
- A fixed sample keeps its seed and recipe so later results compare with earlier ones. A changed sample gets a new name.
- Private data (Robin's typing, dictations, calls, meetings) never goes into the repo, a test, a fixture or anywhere public. Tests use made-up data.
- Every eval run is written up in `docs/research/`: the date, the task, the set and sample, the numbers and the sources. Numbers only, no private text.
