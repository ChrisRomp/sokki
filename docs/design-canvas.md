# The design canvas "Sokki app"

https://claude.ai/artifact/CgS3dPVoeBLAUoJ2Lt1FFF, with Sokki's design system
https://claude.ai/artifact/SGLc5cDZ9H5iztnNZPeksE installed. Both were recreated on
6.12.2026 on Robin's second Claude account, which couldn't open the first ones;
30 drawn boards of old open questions were lost (no copy on disk). The rules for what goes
on it are in `.claude/rules/ui-design.md` ("Design canvas: only what is current"). This page
says how the page "Sokki heute" is kept true to the app.

## Why photographs

On 30.11.2026 the canvas said "Stand 0.2.54" while 0.2.64 shipped, and every
full-app board still showed "Meetings" in the sidebar instead of "Notizen ›
Alle · Meetings · Nur Notizen" (since 0.2.60). Drawn boards drift. Since then
the boards on "Sokki heute" are screenshots from the fake-app tests
(`tests/fake-app.ts`: headless Chromium, every Tauri call answered with
invented data, nothing opens on screen).

## How

1. `scripts/canvas-shots.sh <out> <canvas.json> "<Stand line>"` on the
   commit you want to show (for a release: the commit it's built from).
   - `<canvas.json>` is a fresh copy of the canvas's `project/canvas.json`
     (Artifact tool, action `read`, path `project/canvas.json`).
   - It runs every spec, then `scripts/canvas_boards.py`, which writes
     `<out>/project/<Board>.dc.html` and `<out>/project/shots/*.png` and
     updates the board sizes, captions and the "about" note's first line in
     `<canvas.json>`.
   - It stops if port 1420 is taken: Playwright would reuse another
     checkout's dev server and photograph the wrong code. `PW_PORT=1437`
     runs the tests on another port.
2. Read what it prints:
   - `MISSING picture`: a spec didn't produce its screenshot. Fix the spec.
   - `BY HAND, CHECK`: a board on "Sokki heute" with no screenshot (macOS
     notifications, Android, pills drawn before a spec existed, boards of
     work that hasn't shipped yet). Check it against the app by eye; give
     it a screenshot when you can.
   - `OVERLAP`: boards grew. Move them apart in `<canvas.json>`.
3. Copy `<canvas.json>` to `<out>/project/canvas.json` and publish with the
   Artifact tool: `url` the canvas, `root` `<out>`, `file_path`
   `<out>/project/canvas.json`, `files` every board and shot you send. If the
   publish is refused because someone changed `canvas.json`, read it again,
   run `canvas_boards.py --canvas` on the new copy and publish again.

**Check before handover:** every session that touches UI runs
`scripts/ui-check.sh` (headless, ~3 min): it lists each board as unchanged,
CHANGED (pixel share + diff PNG) or MISSING against the canvas, and runs
`bun run check:design` (the rules of `docs/design/` that code can check,
warnings only); republish the CHANGED boards. After publishing,
`scripts/ui-check.sh --accept <out>` (numbers: `docs/research/ui-self-check-2026-12.md`).

## Open questions: one page each, state on top (Robin, 11.12.2026)

Robin on the shared page "Offen": "Hard to read, I don't know what I should
look at, at what state is the thing in." Two sessions had placed their boards
on the same spot, and one title lay across the other's boards. Since then:

- Each open question gets its own page, `Offen · <Thema>` (page id
  `offen-<thema>`), made by the session that asks. No shared "Offen".
- Its first line is a `title1` note that says the state and the question:
  `<Thema>: offen, Robin entscheidet <was>` (or `gebaut, zur Abnahme`).
- Next to it one sticky: what Robin answers, the recommendation first, and
  where (the session's chat).
- Once Robin decides, the session deletes the page with its boards and
  notes (what was dropped goes to `docs/research/`).
- `scripts/canvas-lint.py <canvas.json>` before every publish: no overlaps on
  any page, no shared "Offen", a state title and a sticky on every open page.
  Fix what it finds in the boards you touch; tell the release manager about
  the rest.

## Adding a board

- Take the screenshot in a spec. Whole pages that no other spec shows go
  in `tests/canvas.spec.ts`, named after their board.
- Add the board to `docs/canvas-boards.json`: `title`, `shots` (paths under
  `test-results/`), optionally `caption` (the text under the board on the
  canvas), `intro` and `scale` (several pictures on one board), `crop`
  `[x, y, w, h]`.
- A new board also needs a place in `canvas.json`'s `boards` (x, y, w, h,
  title): add it next to its neighbours on "Sokki heute".

## Last run

| Date  | Shows             | Boards from screenshots | By hand |
| ----- | ----------------- | ----------------------- | ------- |
| 30.11 | 0.2.64 (6e9ebbb7) | 50                      | 12      |
| 30.11 | 0.2.65 (d182dde6) | 50                      | 12      |
| 30.11 | 0.2.66 (0ad9a8b7) | 50                      | 12      |
| 30.11 | 0.2.67 (48c87c71) | 51                      | 12      |
| 30.11 | 32d1e22b          | 50                      | 12      |
| 30.11 | 0.2.71 (26cda093) | 51                      | 12      |
| 30.11 | 0.2.72 (34fc1e49) | 54                      | 11      |
| 30.11 | 0.2.78 (d2b81d71) | 59                      | 10      |
| 1.12  | 0.2.84 (2adc6555) | 63                      | 10      |
| 3.12  | 0.2.109 (9ef52a99) | 64                     | 8       |

On 30.11. six boards left the canvas: "Stille-Mikro" (the same bar is on
"Stille-Wechseln"), "S-Was-geteilt" and "S-Entwicklermodus-aus/-an" (on the
whole-page "S-Einstellungen" now), "Setup-Purpose-Gmail" and "Setup-Consent"
(the Gmail line on the purpose card and the § 201 notice were removed in
e39218d7).

Later on 30.11. "Tipps" left too: the one-time "Deine Diktate findest du
jetzt unter Diktate" hint went with Diktate's sidebar entry (32d1e22b).

Also on 30.11. "S-Diktate-aufraeumen" left: it showed the switch off at
start, but "Diktate aufräumen" is on by default since 26.11., and both its
halves are photographed elsewhere (the switch on "S-Einstellungen", the
cleaned text on "S-Diktate"). "S-Woerterbuch-Gelernt" is a screenshot now
(`tests/canvas.spec.ts`, made-up learned and heard-as words).
