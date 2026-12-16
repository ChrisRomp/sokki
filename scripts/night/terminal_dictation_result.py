"""One target's result for scripts/night/test-terminal-dictation.sh.

Usage: terminal_dictation_result.py OUT TARGET FRONT_APP CLAUDE_PROJECT_DIR
Prints one line: RESULT <target> key=value ... (numbers only, no text).
"""

import glob
import os
import re
import sys

out, target, front, claude_proj = sys.argv[1:5]


def read(path):
    try:
        with open(path, encoding="utf-8", errors="replace") as f:
            return f.read()
    except OSError:
        return None


def words(s):
    return re.findall(r"\w+", s.lower())


log = read(os.path.join(out, f"log-{target}.txt")) or ""
m = re.search(
    r"Test mode, pasting \(([^ ]+) after the stop, stop at (\d+) ms\): (.*?)(?=\n\[20\d\d-|\Z)",
    log,
    re.S,
)
r = {"front": front or "?"}
if not m:
    r["paste"] = "none"
    print(f"RESULT {target} " + " ".join(f"{k}={v}" for k, v in r.items()))
    sys.exit(0)
after, stop_ms, text = m.group(1), int(m.group(2)), m.group(3).strip()
stop = stop_ms / 1000
r["sokki_s"] = after
ret = re.search(r"Test mode, paste (?:returned: |outcome )(\S+)", log)
r["paste"] = ret.group(1).strip().replace(" ", "") if ret else "?"
if "simulated app reads the clipboard" in log:
    # SOKKI_TEST_PASTE=<ms> (paste_tx): no keys were sent, run 7 (13.12.)
    r["paste"] = "simulated(no-keys-sent)"
r["lines"] = text.count("\n") + 1
want = words(text)

instant = re.findall(r"Instant paste: ([^\n]*)", log)
if instant:
    r["instant"] = '"' + instant[0][:60].replace(" ", "_") + '"'
notices = re.findall(r"Notice raised: (\w+)", log)
r["notices"] = ",".join(notices) or "none"

if target == "claude":
    screen = read(os.path.join(out, "screen-claude.txt")) or ""
    if not screen.strip():
        # Reading the window through Accessibility came back empty in runs 5
        # and 9; the terminal's own output (script(1)) holds what Claude Code
        # drew, escape codes stripped.
        raw = read(os.path.join(out, "typescript-claude")) or ""
        screen = re.sub(r"\x1b\[[0-9;?]*[ -/]*[@-~]|\x1b[\]P^_].*?(?:\x07|\x1b\\)|\x1b.", " ", raw)
    got = set(words(screen))
    hit = sum(1 for w in want if w in got)
    placeholder = re.search(r"Pasted text #\d+ \+(\d+) lines", screen)
    r["complete"] = (
        f"placeholder+{placeholder.group(1)}lines"
        if placeholder
        else ("yes" if want and hit == len(want) else "no")
    )
    r["words"] = f"{hit}/{len(want)}"
    sent = 0
    for f in glob.glob(os.path.join(claude_proj, "*.jsonl")):
        if os.path.getmtime(f) > stop and "Kartons" in (read(f) or ""):
            sent += 1
    r["executed"] = sent
else:
    buf = read(os.path.join(out, f"buf-{target}.txt"))
    if buf is None:
        r["complete"] = "n/a(no-line-editor-text)"
    else:
        got = words(buf)
        r["complete"] = "yes" if got == want else "no"
        r["words"] = f"{sum(1 for w in want if w in set(got))}/{len(want)}"
    times = read(os.path.join(out, f"buf-{target}.t")) or ""
    for line in times.splitlines():
        t, n = line.split()
        if float(t) > stop and int(n) >= 0.9 * len(text):
            r["seconds"] = f"{float(t) - stop:.2f}"
            break
    ran = read(os.path.join(out, f"exec-{target}.txt")) or ""
    r["executed"] = len([l for l in ran.splitlines() if l.strip()])

print(f"RESULT {target} " + " ".join(f"{k}={v}" for k, v in r.items()))
