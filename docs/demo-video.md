# Demo video (40 s)

On sokki.org (hero, `website/demo.*`, anchor `#demo`); the README shows a poster that links there. Made-up
content only: no real meeting, name, mail or account in any frame. Built
with Remotion in `video/` from screenshots of the fake app; Robin picked this
over a screen recording on 30.11.2026 ("I like Video B").

## Scenes (Robin's order, 30.11.2026)

| #   | Frames (30 fps) | Scene                                                                                                                         | Source                       |
| --- | --------------- | ----------------------------------------------------------------------------------------------------------------------------- | ---------------------------- |
| 0   | 0–75            | "Everything you say and type, on your Mac."                                                                                   | drawn                        |
| 1   | 75–330          | Dictation: spoken with "um" and a self-correction, pasted formatted with a list                                               | drawn (pill as in the app)   |
| 2   | 330–630         | Meeting notes: summary, a cite's quote, the jump into the transcript                                                          | `tests/demo-video.spec.ts`   |
| 3   | 630–900         | Autocorrect ("definately" → "definitely", "Backspace undoes a fix."), Vocabulary's "Learned from your writing" and "Heard as" | drawn + Vocabulary page      |
| 4   | 900–1110        | Your data, and a terminal: `sokki search`, `sokki tasks`, `hooks.toml`                                                        | Settings › Your data + drawn |
| 5   | 1110–1200       | "Local, free, open source." sokki.org                                                                                         | drawn                        |

The dictation pill (scene 1) is drawn to match the app's
(`src/overlay/RecordingOverlay.tsx`): accent dot, nine accent bars, the ✕, no
timer. On 1.12.2026 the video still showed a red dot with a timer, and the
word pill asking "Add Quorbit to Vocabulary?", which the app dropped in
0.2.81 (it learns quietly now); both were redrawn or removed.

Robin (11.12.2026) had the "Skills from the community, coming soon" scene
cut: there is no skill store and none is planned. The site files were cut
from the published video (37–42 s removed), not re-rendered.

## Windows cut (11.12.2026)

`website/demo-win.{mp4,webm,jpg}`, played on sokki.org to Windows PCs (and
with `?os=windows`). Robin: "Try to edit only the stuff that is different,
really." So it is the Mac video, frame for frame, with only these painted
over (`SokkiDemoWindows` in `video/src/Composition.tsx`):

- Title: "Everything you say or type." (the site's headline once Windows is
  public; the Mac cut still says "…, on your Mac.")
- Dictation and Autocorrect: Windows window bars (title left, minimise,
  maximise, close right) instead of the traffic lights.
- "Fixes typos where Windows doesn’t." and "On your PC. Ready for your tools."
- The terminal's prompt is PowerShell's `PS>`. Under each Mac line, as far
  as it is typed, the patch lays the video's ground first, so the Mac's
  "$ sokki search" no longer shows through while the terminal fades in and
  out (until 13.12. it did, around 0:31).
- The your-data screenshot's subtitle: "All on this PC, 2.4 GB." (13.12.,
  Robin: "Bitte auch videos und Bilder explizit prüfen"). `ShotSubtitlePatch`
  follows the screenshot's rise and zoom; its place, ink and softness were
  fitted by drawing "Mac" in its place and diffing that against the video.

Meeting and the end are the Mac video's own frames, and so is its
music. Title and dictation are drawn again (they hold no screenshot); the
rest is patched on top of `website/demo.mp4`, with patches in the colour
Remotion decodes the video's ground to (`VIDEO_GROUND`), so no box shows.
The 3.12. screenshots were never kept, so redrawing those scenes from today's
app would have changed more than the Windows bits. Left as on the Mac,
because they are too small to read in the video: ⌘K and ⌥⌘N in the
your-data screenshot's sidebar.

```bash
scripts/demo/windows.sh   # → website/demo-win.{mp4,webm,jpg}
```

## Music

"Slow Rain" by Alejandro Magaña (A. M.), Mixkit, Mixkit Stock Music Free
License (web videos and ads, no attribution). The licence allows it inside
the video, not as a file of its own, so the mp3 is not in the repo:
`curl -L -o slow-rain.mp3 https://assets.mixkit.co/music/122/122.mp3`.
How it was chosen: `docs/research/demo-video-music-2026-11.md`.

On sokki.org the video autoplays muted (browsers allow sound only after a
click); "Click for sound" sits in the middle for 4 s, then a speaker icon bottom right turns it on. With reduced motion it waits for a click.

## Rebuild after a UI change

Tried on 9.12.2026 and dropped: a re-render with the 0.2.138 interface and
an extra Search scene (50 s). Robin: "das alte video war besser, lass mal
das alte video drin". Ask before rebuilding it. Also: since the settings
sidebar (8.12.) the "your data" shot in `tests/demo-video.spec.ts` lands on
General; click "Data & Sharing" first.

```bash
# 1. Frames from the fake app (a free port: another checkout's dev server may hold 1420)
SHOT_DIR=$PWD/video/public/shots PW_PORT=1491 bunx playwright test tests/demo-video.spec.ts
# 2. Render
(cd video && npm i && npx remotion render SokkiDemo out/demo-master.mp4 --crf=16)
# 3. Music under it, files for the site
scripts/demo/cut.sh video/out/demo-master.mp4 -m slow-rain.mp3   # → website/demo.{mp4,webm,jpg}
```

Then the README poster (the title frame plus a "Watch the demo" button, linked
to sokki.org/#demo):

```bash
# the Windows cut's title ("Everything you say or type.") is the one for every OS;
# the Mac cut's says "on your Mac" (Robin 13.12.: images must name every platform)
ffmpeg -ss 1.9 -i website/demo-win.mp4 -frames:v 1 -vf scale=1440:-2 /tmp/title.png
rsvg-convert -w 1440 docs/assets/demo-poster-button.svg -o /tmp/button.png
ffmpeg -i /tmp/title.png -i /tmp/button.png -filter_complex overlay -q:v 3 docs/assets/demo-poster.jpg
```

Why not a video in the README: GitHub plays only `user-attachments` uploads,
and an upload stays private (404 logged out) until it sits in saved GitHub
content. A tree-copied README and release notes edited via the API didn't
make it public (tested 1.12.2026).

Remotion is free for individuals and companies of up to 3 people
(remotion.dev/license).
