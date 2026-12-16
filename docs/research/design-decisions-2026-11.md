# Design decisions without a research note (Nov 2026)

**Date:** 2026-11-29. **Task:** clean up the "Sokki app" design canvas (`.claude/rules/ui-design.md`, "Design canvas: only what is current"; Robin, 29 Nov: "alte Ideen raus, nur was gerade noch implementiert ist bleibt drin"). Designs that were decided but have no feature note of their own are recorded here before their boards left the canvas. Features with a note have a section "Designs not picked" there.

| Feature | Built (canvas "Sokki heute") | Not picked, and why |
|---|---|---|
| Recording pill (drafts of 20 Nov: suggestions, in context, hover, at the notch, five iterations) | HUD glass pill as wide as its content, since 0.2.7 (Robin: "Perfekt!") | The other suggestions and the notch version: not picked. |
| Click on the pill opens the meeting | 3, the pill opens and Stop stays (0.2.31; `tests/pill-open-meeting.spec.ts`) | Not picked: 1 the whole pill is one button, 2 an arrow on hover, 4 double click. |
| Back to the newest live text | 1, a pill "Zum Neuesten" (0.2.31; Robin picked 1, 29 Nov) | Not picked: 2 pill with a count, 3 round arrow, 4 in the column header. |
| Details of a setting | 2, expands in the card ("SettingDetails" in the design system; Robin, 26 Nov) | Not picked: 1 question mark with a bubble, 3 "Mehr erfahren" window, 4 a page of its own. |
| Typo fixes on the Mac (draft of 25 Nov: a switch in developer mode) | Shipped as autocorrect in Settings › Typing (see `mac-autocorrect-2026-11.md`) | The developer-mode draft: superseded. |
| Mail to guests before the meeting | Not built into meetings | Dropped by Robin on 25 Nov: too spammy; the notice in the meeting chat stays. |
| Phone: fetch the note and share it | 2, notification "Notiz fertig" with Share, also with the app closed (Robin, 26 Nov; meetings 7ad11d7b) | Not picked: 1 three buttons, 3 tabs, 4 one Share button with a choice. The board "Handy mit Mac" (state before 26 Nov, with "Check again") was out of date. |
| Live text in the field while speaking (draft of 20 Nov: underlined provisional text in the target field, bubble where an app has none) | Not built; instant paste instead (text in the field 0.40 s median after the stop, `instant-paste-2026-11.md`) | Dropped 30 Nov (Robin: "fast egal", agent's call): the gain is only while speaking; rewriting another app's field while the transcript still changes means many pastes, a full undo history and the clipboard taken, and fails in Chrome, Slack and terminals, so the bubble stays there anyway. Done properly it needs Sokki as an input method (marked text, like Apple's dictation). |

**Still open on the canvas page "Offen" (29 Nov):** second brain A–D, smaller call window (Popup-Klein, Popup-Familie), speaker flow and assigning speakers, donations, supporter licence and tiers; the norms D1–D5 on page "Normen". The 20 Nov draft "Live-Text direkt im Feld" was dropped on 30 Nov (row above).

## Sources

- Board cards on the Sokki Board (pill, pill-open-meeting, live-transcript-tail, typed-words, mac-autocorrect, pre-meeting-mail, own-notes) and the canvas notes they replace.
- Code: `tests/pill-open-meeting.spec.ts`, `tests/live-tail.spec.ts`, `src/components/settings/meetings/RecordingStart.tsx`.
