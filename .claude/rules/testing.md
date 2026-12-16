---
paths:
  - "src/**"
  - "src-tauri/**"
  - "crates/**"
  - "tests/**"
  - "scripts/**"
  - "mobile/**"
---

# Testing yourself

Robin: "We really need you to be able to test everything yourself … This makes everything soooo much faster." Robin (2026-11-30): "Wenn möglich, alle tests im Hintergrund."

1. Whatever can run in the background runs there, at once, also while Robin works: unit tests, headless Playwright (`tests/fake-app.ts`), the test app in test mode, and window tests through Accessibility with the window off-screen (`SOKKI_TEST_WINDOW=1`, `ax <pid> press|set` in `scripts/night/ax.swift`; no mouse, no keyboard, no focus). Example: `scripts/night/test-speaker-merge.sh`.
2. Front-window tests and screen videos run on a hidden virtual display with backstage (`~/PycharmProjects/backstage`, its README), any time, while Robin works. Robin (2026-12-11): "das ist richtig geil, dass die agents jetzt einfach unabhängig selber testen können, wann auch immer". Commands: `backstage up / keep <pid> / press / rec start|stop / down`.
   - Herd the app's windows and popups onto the stage (`keep <pid>`), click through Accessibility (`press`), never the real mouse.
   - focusguard hands focus straight back to Robin, so don't test who is frontmost at the end; record the activation order (NSWorkspace `didActivateApplication`).
   - Never bring Robin's own apps forward (his Chrome, his default browser). Where Sokki opens a link or another app, a test-mode-only override sends it to the stage Chrome or a stand-in app on the stage. Never change system defaults.
   - Write what you learn into backstage's README ("Learned the hard way"), no private data, committed there with the noreply author.
3. Only what backstage can't do (real global shortcuts, typing or pasting into Robin's apps) waits for the night run. Announce it: tell Robin in your handover what runs which night and what the Mac needs (lid open, on power), and put a reminder in his calendar for that evening.

Sokki Test runs only headless (`SOKKI_TEST_MIC`) or off-screen (`SOKKI_TEST_WINDOW=1`); never a window in front of Robin. Never install over `/Applications/Sokki.app` yourself: the release manager ships it. Before a UI handover: `scripts/ui-check.sh` (screenshot diff against the canvas + `bun run check:design`); republish every board it lists as CHANGED.

The morning check (`~/.local/bin/sokki-morning-check`, 04:00) runs the whole suite on `meetings` every night; a red result names the merges since the last green one.
