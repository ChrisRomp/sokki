# Aufgaben in the sidebar, 10–11 Dec 2026

**Task (user feedback to Robin, 10 Dec 2026, passed on by the release
manager):** (1) dictations were found only by chance through Search; a
sidebar entry with the last five, to get a lost dictation back. (2) Tasks
from meeting notes are good, but they sit under Workflows in the last step
("there is an inbox, you review them, and on the right another sidebar
opens"); a tab of their own in the sidebar with every task from every
meeting.

## Dictations: no sidebar entry

Robin (10 Dec): a lost dictation is a bug, not a navigation problem; fix the
root cause (under load the old clipboard was pasted), no workaround. That
fix runs in its own session ("Diktat unter Last"). The four dictation
versions (recent list under Suchen, "Zuletzt" panel, pill history, Search
start page) were deleted from the canvas.

## Tasks: versions shown (canvas "Offen", 10 Dec 2026)

- **1, picked ("An sich ok", Robin 10.12.):** one list grouped by meeting,
  newest first; tick off at once (written into the note); "Erledigen
  lassen" on hover hands one task to an agent; what it prepared waits at the
  task itself with Senden / Verwerfen.
- 2, dropped: "Meine" on top, "Worauf du wartest" below with "Nachfragen"
  (Sokki mails the person). A second feature; can come later on this page.
- 3, dropped: columns Offen / Beim Agent / Erledigt. Too wide for the
  window, and most tasks never go to an agent.
- 4, dropped: list plus a detail pane on the right. That pane is exactly
  the "another sidebar" the feedback complained about.

Reviewing moved from Workflows to the task (proposal of the Workflows
session, 10 Dec): Workflows keeps the switch "Aufgaben abarbeiten lassen"
and a button "2 prüfen › Aufgaben"; its review panel is gone.

## The default for new tasks (Robin 10.12.)

"Der Default to start with: Nichts passiert. Der Mensch kann die abhaken,
oder auch nicht." Whoever wants an automatic run sets it up, and it has to
be plainly visible. Four places were drawn:

- **A, recommended and built (Robin answered "continue" on 11.12. without
  picking; A was first and marked "Empfehlung"):** one line on top of
  Aufgaben, "Neue Aufgaben: Nichts tun ⌄", with the choices and the command
  behind each. It is the same switch as Workflows › Aufgaben abarbeiten
  lassen (`workflows_set_tasks`), so both always agree.
- B, dropped: a question with three answers on the first visit, then a small
  line. Easy to overlook afterwards.
- C, dropped: only in Settings, a "Automatisch: aus ›" button on the page.
  One click further away.
- D, dropped: rules per kind of task (code to T3 Code, the rest stays).
  Powerful, too much for most.

## What is built, what is not yet

- Built: sidebar entry "Aufgaben" under Meetings (`tasks` in
  `Sidebar.tsx`); the list from the index (`commands/tasks.rs`,
  `sokki_index::query::items`); ticking writes `- [x]` into the note
  (`sokki_index::write::task_set_done`); "Erledigen lassen" with Claude Code
  or Codex runs `sokki workflow tasks` for that one task, and what an earlier
  run prepared for the meeting's other tasks stays
  (`workflows::tasks::merged`).
- Not yet: "In T3 Code angehen" (a thread per task via `t3 thread start`)
  was in the drawings but has no backend; the menu offers Claude Code and
  Codex only. "Ändern" on a prepared mail is not built either (Senden,
  Öffnen, Erledigt, Verwerfen are).

## Sources

- Linear hands issues to Cursor, Claude Code or Codex the same way:
  https://linear.app/docs/agents-in-linear.md
- Granola sends tasks to Todoist or Linear, no list across meetings:
  https://www.producthunt.com/products/granola-tasks
