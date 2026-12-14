#!/usr/bin/env python3
"""Checks the design canvas's index before a publish (docs/design-canvas.md).

    scripts/canvas-lint.py <canvas.json>

Robin, 11 Dec 2026, on the page "Offen": "Hard to read, I don't know what I
should look at, at what state is the thing in." Two sessions had put their
boards on the same spot, and a title of one lay across the other's. So:

- Nothing overlaps on a page: no two boards, no title over a board or a
  title, with the gaps the Design type asks for (80 px in a row).
- Every open question has its own page ("Offen · <Thema>"), not a shared
  "Offen" where questions pile up.
- Each such page starts with a title that says the state: "offen", "gebaut"
  or "released", and with a sticky that says what Robin decides.

Exit 1 on any finding; it prints each one with the boards it is about.
"""

import json
import sys

STATES = ("offen", "gebaut", "released", "zur abnahme")
TITLE_LINE = 72 * 1.25  # a title1 note: one bold 72 px line


def rect_of_board(b):
    return (b["x"], b["y"], b["x"] + b["w"], b["y"] + b["h"])


def rect_of_note(n):
    if n.get("kind") == "title1":
        # As wide as its text (bold 72 px: ~0.6 em a letter), at most maxW.
        w = 72 * 0.6 * len(n.get("text", ""))
        if "maxW" in n:
            w = min(w, n["maxW"])
        return (n["x"], n["y"], n["x"] + w, n["y"] + TITLE_LINE)
    if n.get("kind") is None and "w" in n:
        # A sticky grows with its text (~13 px a letter at the default
        # size, 34 px lines, 48 px padding), up to 4/3 of its width.
        w = n["w"]
        lines = sum(max(1, -(-len(l) * 13 // max(w - 48, 1))) for l in n.get("text", "").split("\n"))
        h = min(w * 4 / 3, lines * 34 + 48)
        return (n["x"], n["y"], n["x"] + w, n["y"] + h)
    return None  # the person's own shapes: theirs to place


def overlap(a, b, gap=0):
    return not (
        a[2] + gap <= b[0] or b[2] + gap <= a[0] or a[3] + gap <= b[1] or b[3] + gap <= a[1]
    )


def lint(c):
    pages = {p["id"]: p["name"] for p in c.get("pages", [])}
    first = next(iter(pages), None)
    items = {}
    for k, b in c.get("boards", {}).items():
        items.setdefault(b.get("page", first), []).append(("board " + k, rect_of_board(b)))
    for k, n in c.get("notes", {}).items():
        r = rect_of_note(n)
        if r:
            items.setdefault(n.get("page", first), []).append(("note " + k, r))
    out = []
    for page, xs in items.items():
        for i, (an, ar) in enumerate(xs):
            for bn, br in xs[i + 1 :]:
                if overlap(ar, br):
                    out.append(f"{pages.get(page, page)}: {an} overlaps {bn}")
    # Open questions: one page each, a title with the state, a sticky.
    for pid, name in pages.items():
        if pid == first:
            continue
        lower = name.lower()
        if lower.strip() == "offen":
            n = sum(1 for b in c.get("boards", {}).values() if b.get("page") == pid)
            if n:
                out.append(
                    f'{name}: {n} boards share one page; give each question its own page "Offen · <Thema>"'
                )
            continue
        notes = [n for n in c.get("notes", {}).values() if n.get("page") == pid]
        titles = [n for n in notes if n.get("kind") == "title1"]
        if not any(any(s in n["text"].lower() for s in STATES) for n in titles):
            out.append(f'{name}: no title saying the state ({", ".join(STATES)})')
        if lower.startswith("offen") and not any(n.get("kind") is None and "w" in n for n in notes):
            out.append(f"{name}: no sticky saying what Robin decides")
    return out


def main():
    if len(sys.argv) != 2:
        sys.exit(__doc__)
    found = lint(json.load(open(sys.argv[1])))
    for f in found:
        print(f)
    print(f"canvas-lint: {len(found)} finding(s)" if found else "canvas-lint: clean")
    sys.exit(1 if found else 0)


if __name__ == "__main__":
    main()
