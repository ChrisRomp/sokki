# Design norms

How Sokki's interface behaves, written down once a design has converged.
This is Sokki's design (Robin, 30 Nov 2026: "sicherstellen, dass das alle
zukünftigen agents wissen, dass das unser design ist"). UI work follows
these files; a design that breaks one either follows it or asks Robin with
four versions, and a change Robin picks updates the file in the same commit,
with its source (Robin's decision and date, a shipped version, or research
in `docs/research/`).

| File | Covers | State |
|---|---|---|
| `shortcuts.md` | Showing keyboard shortcuts: the `Kbd` chip, where it goes, Mac and Linux spelling, the floating-pill exception, and where the shipped UI stands | Decided 29.11.2026 (Robin: version A) |
| `disappearing.md` | Everything that goes away by itself stands still while the pointer is on it, and goes on (at least 1 s) when it leaves; the one clock for it | Decided 30.11.2026 (Robin: "Hovering on disappearing boxes should always freeze the timer") |
| `contrast.md` | Text has at least 4.5:1 contrast to its background, checked automatically: the tokens, the pairs, the two checks | Decided 01.12.2026 (Robin: the word pill's blue button "unreadable very often, too little contrast") |
| `logo.md` | One logo everywhere: the main logo (light bars, blue middle bar, on dark) or the app icon; never recoloured. Checked by `scripts/check-logo.sh` (merge gate) and `tests/logo.spec.ts` | Decided 07.12.2026 (Robin: "use our logo always") |
| `meeting-events.md` | How Sokki announces meeting events: which event gets which surface, position, window type, the one row form, the meeting key, timing, wording | Decided 30.11.2026 (Robin: D1 A, D2 B, D3 D, D4 A, D5 D) |
| `copy.md` | Words on screen: labels name the thing, exact model names, facts as marks and columns, no method notes, no line that restates the list | Decided 03.12.2026 (Robin: "Kill the fluff!") |
| `audiences.md` | Every surface works for business users and techies: outcome in plain words first, the technical form second and one click away, a plain twin for every technical term, examples from both worlds | Decided 10.12.2026 (Robin: "Bitte auch business user enablen … gilt generell für Sokki") |
| `fix-in-place.md` | A problem's text has one button that starts exactly the fix (a sign-in, the exact settings pane, the page in Sokki); what failed is done again by itself; a failure nobody saw is announced top right. Checked by `scripts/check-fix-in-place.ts` (merge gate) | Rule decided 14.12.2026 (Robin: "Never do such a flow … It should right there be a one click"); the row's form, option A, waits for Robin's pick |
| `navigation.md` | A click that leads to another page puts breadcrumbs there, back to where the person came from | Decided 07.12.2026 |

Related rules elsewhere:

- `.claude/rules/notices.md`, "Error notices": the one way to report a failure (`notices::raise`).
- `AGENTS.md` "Product rules": "Every action feels instant", "Sokki does
  the step itself". `.claude/rules/ui-design.md`: four versions for every
  screen design, full-app designs with the real `SokkiMark`, the canvas.
- The Sokki app design canvas (every screen; the norms' options on its page
  "Normen"). Its link is on the Sokki Board.
