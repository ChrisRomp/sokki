#!/usr/bin/env python3
"""Writes sokki.org/changelog/ (website/changelog/index.html) from the GitHub
releases, so the page lists every release and can't fall behind.

    scripts/gen_changelog_page.py            # needs `gh`, signed in
    scripts/gen_changelog_page.py --check    # exit 1 if the page is stale

Takes each release's "What's new" (or "What's in it") bullets, as written in
the release notes; notes without that heading (from 0.2.153 on they are only
bullets) give all their top-level bullets. Only the oldest release may have
none ("First release."): from 0.2.153 to 0.2.156 every new release showed
"First release." on sokki.org, so an empty one now stops the script. Until 1.12.2026 the page was written by hand and stopped at
0.2.0 while 0.2.91 was out.
"""

from __future__ import annotations

import datetime as dt
import html
import json
import pathlib
import re
import subprocess
import sys

REPO = "feynnon/sokki"
PAGE = pathlib.Path(__file__).resolve().parent.parent / "website/changelog/index.html"
START = '<h1 class="display">What changed.</h1>\n'
END = "</main>"


def releases() -> list[dict]:
    out = subprocess.run(
        ["gh", "api", "--paginate", f"repos/{REPO}/releases?per_page=100"],
        check=True,
        capture_output=True,
        text=True,
    ).stdout
    # --paginate glues the pages' arrays together: "][".
    items = json.loads("[" + out.strip()[1:-1].replace("]\n[", ",").replace("][", ",") + "]")
    items = [r for r in items if not r.get("draft") and not r.get("prerelease")]
    return sorted(items, key=lambda r: r["published_at"], reverse=True)


def bullets(body: str) -> list[str]:
    """The release's own bullets: after "What's new"/"What's in it", up to the
    next bold heading ("**Requirements:**")."""
    lines = body.replace("\r\n", "\n").split("\n")
    out: list[str] = []
    # Notes without a "What's new" heading are only the bullets themselves.
    inside = not any(re.match(r"^\*\*What.s (new|in it)\*\*", l.strip()) for l in lines)
    for line in lines:
        s = line.strip()
        if re.match(r"^\*\*What.s (new|in it)\*\*", s):
            inside = True
            continue
        if inside and re.match(r"^\*\*[^*]+\*\*\s*$|^\*\*Requirements", s):
            break
        if inside and s.startswith("- "):
            out.append(s[2:])
        elif inside and out and s and not s.startswith("#"):
            out[-1] += " " + s  # a bullet wrapped onto the next line
    return out


def inline(md: str) -> str:
    t = html.escape(md, quote=False)
    t = re.sub(r"`([^`]+)`", r"<code>\1</code>", t)
    t = re.sub(r"\*\*([^*]+)\*\*", r"<strong>\1</strong>", t)
    t = re.sub(r"(?<![\w*])\*([^*]+)\*(?![\w*])", r"<em>\1</em>", t)
    t = re.sub(r"\[([^\]]+)\]\((https?://[^)\s]+)\)", r'<a href="\2">\1</a>', t)
    return t.replace("'", "’")


def section(r: dict, first: bool) -> str:
    version = r["tag_name"].lstrip("v")
    day = dt.datetime.fromisoformat(r["published_at"].replace("Z", "+00:00")).date()
    items = bullets(r.get("body") or "")
    if not items:
        if not first:
            sys.exit(f"{r['tag_name']}: no bullets found in its release notes")
        items = ["First release."]
    lis = "\n".join(f"<li>{inline(b)}</li>" for b in items)
    return (
        f'<h2 class="title" id="v{version}">{version}</h2>\n'
        f'<p class="caption">{day.day} {day:%b %Y}</p>\n<ul>\n{lis}\n</ul>\n'
    )


def render(page: str, rels: list[dict]) -> str:
    a = page.index(START) + len(START)
    b = page.index(END, a)
    return page[:a] + "\n" + "\n".join(section(r, i == len(rels) - 1) for i, r in enumerate(rels)) + page[b:]


def main() -> int:
    page = PAGE.read_text()
    new = render(page, releases())
    if "--check" in sys.argv:
        if new != page:
            print(f"{PAGE} is behind the GitHub releases; run {sys.argv[0]}")
            return 1
        return 0
    PAGE.write_text(new)
    print(f"wrote {PAGE}")
    return 0


if __name__ == "__main__":
    sys.exit(main())
