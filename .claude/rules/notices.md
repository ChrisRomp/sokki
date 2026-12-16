---
paths:
  - "src-tauri/src/notices.rs"
  - "src-tauri/src/fix.rs"
  - "src/lib/notices.ts"
  - "src/lib/fix.tsx"
  - "src/stores/noticeStore.ts"
  - "src/components/notices/**"
  - "src/i18n/locales/*/translation.json"
---

# Error notices

`notices::raise` is the one way to report a failure that happens while the user isn't looking at the settings window. Don't add a new event, toast or overlay state for one. A new error should take a few lines and need no new UI.

## Adding a new error

1. Add a `NoticeCode` in `src-tauri/src/notices.rs`, with its level in `NoticeCode::level` and its title in `NoticeCode::tray_title`. **Error** means nothing came out, or Sokki can't do its job. **Warning** means the user got a result, but not the one they set up.
2. Add the title as `errors.<name>Title` in `src/i18n/locales/en/translation.json`, in Title Case and using the app's terms, then add the key to the other locales (`bun run check:translations` fails otherwise). The `Title` suffix is what makes `build.rs` give the tray `strings.<name>_title`. A dictation title has to fit the overlay pill, at most 215px of 12px text.
3. Map the code to its title and optional explanation in `NOTICE_DISPLAY` in `src/lib/notices.ts`. TypeScript won't compile until you do.
4. Call `notices::raise` where the failure happens, and regenerate `bindings.ts` by running the app in debug:

```rust
notices::raise(
    app,
    Notice::new(NoticeCode::PasteFailed, NoticeSource::Dictation),
);
```

## Rules

- A notice whose problem one click ends carries that click: `.with_fix(app, Some(Fix::…))` (`src-tauri/src/fix.rs`), drawn as one button by `FixButton` (`src/lib/fix.tsx`). Never write "in Settings" into its text; `scripts/check-fix-in-place.ts` (merge gate) fails on that (`docs/design/fix-in-place.md`).
- Rust sends codes, never display strings. Use `with_detail` for what only Rust knows, such as a model name or a raw error.
- Sokki keeps one notice per `NoticeSource`, and a newer one replaces it. A notice ends when its source next succeeds or when the user dismisses it (the X in the window's list). When a source next succeeds, call `notices::clear` before raising anything about that session, or the clear wipes the session's own notice.
- A message from the frontend goes through `notify` in `stores/noticeStore.ts`, the app's only toast. Without a `key` it's a click's result and ends with its pop-up, such as a failed copy. With one it stays in the window's list of notices until dismissed or cleared, such as a file Sokki can't read. It's text the frontend already translated, so it needs no `NoticeCode`, and it doesn't show in the tray.
- A dictation notice replaces the overlay, so call `raise` instead of hiding the overlay. If a newer session owns the overlay by then, call `raise_without_overlay`.
- A raised notice pops up in the window as a toast. Its X dismisses the notice; otherwise the toast times out and the notice stays in the tray menu, whose line opens the window with the list of notices. During onboarding it pops up below the top bar. Only dictation notices show on the overlay.
