#!/usr/bin/env python3
"""Build a private test sample from the maintainer's own recordings on this Mac.

    python3 scripts/asr-bench/make_real_set.py --name real-v2 --until 2026-12-13

Writes `$SOKKI_EVALS/asr-noise/private/<name>/`: `clips/*.wav` (16 kHz mono),
`manifest.jsonl` (id, wav, kind, seconds, source) for `asr_bench` and
`real-check.sh`, and `meetings.txt`, the meeting folders of 10 minutes or more
for `live_eval` (the meeting pipeline on whole meetings). No transcript text
is read or written. Never commit the output: it is the maintainer's voice and
meetings.

Dictations, every recording found, each once (the same audio, or the same
start within 90 s and same length within 0.5 s, counts as one):
  - the app's history recordings (`recordings/*.wav`),
  - the dictations shared as voice data (`voice-data/clips/dictation-*.wav`),
  - older private sets: `dictation-live-vs-final/data/wav`,
    `dictation-cleanup-2026-11-24/data/wav`.
Dictations under 0.8 s are left out.

Meetings with audio (`mic.flac`, or `mic.phone` for a phone meeting) up to
`--until`: 60 s passages at 10/35/60/85 % of a meeting of 10 minutes or
more, at 25/75 % of one of 2–10 minutes; shorter ones are left out. The
mic track always; the system track when it holds sound (file over 1 MB), as
its own clip. Ids: `d-<unix time>`, `<kind>-<meeting time>-<track>-<pct>`
with kind `room` (no system sound) or `online`.

Fixed recipe: the same app data and `--until` give the same sample.
"""
import argparse, datetime, hashlib, json, os, re, subprocess, sys, wave

APP = os.path.expanduser("~/Library/Application Support/org.sokki.app")
EVALS = os.environ.get("SOKKI_EVALS", os.path.expanduser("~/sokki-evals"))


def ffmpeg(src, dst, start=None, dur=None):
    cmd = ["ffmpeg", "-v", "error", "-y"]
    if start is not None:
        cmd += ["-ss", f"{start:.2f}"]
    cmd += ["-i", src]
    if dur is not None:
        cmd += ["-t", f"{dur:.2f}"]
    cmd += ["-ac", "1", "-ar", "16000", "-c:a", "pcm_s16le", dst]
    subprocess.run(cmd, check=True)


def wav_seconds(p):
    try:
        with wave.open(p) as w:
            return w.getnframes() / w.getframerate()
    except Exception:
        out = subprocess.run(["ffprobe", "-v", "error", "-show_entries", "format=duration",
                              "-of", "default=nw=1:nk=1", p], capture_output=True, text=True).stdout
        return float(out.strip() or 0)


def dictation_sources():
    """(unix time, path, source) of every dictation recording found."""
    found = []
    rec = os.path.join(APP, "recordings")
    for f in sorted(os.listdir(rec)) if os.path.isdir(rec) else []:
        m = re.match(r"(?:handy|sokki)-(\d+)\.wav$", f)
        if m:
            found.append((int(m[1]), os.path.join(rec, f), "history"))
    vd = os.path.join(APP, "voice-data")
    man = os.path.join(vd, "manifest.jsonl")
    if os.path.exists(man):
        for line in open(man, encoding="utf-8"):
            r = json.loads(line)
            if r.get("source") == "dictation" and os.path.exists(os.path.join(vd, r["file"])):
                found.append((int(r["created"]), os.path.join(vd, r["file"]), "voice-data"))
    for sub in ["dictation-live-vs-final/data/wav", "dictation-cleanup-2026-11-24/data/wav"]:
        d = os.path.join(EVALS, sub)
        for f in sorted(os.listdir(d)) if os.path.isdir(d) else []:
            m = re.match(r"(?:handy|sokki)-(\d+)\.wav$", f)
            if m:
                found.append((int(m[1]), os.path.join(d, f), sub.split("/")[0]))
    return found


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--name", default="real-v2")
    ap.add_argument("--until", default=datetime.date.today().isoformat(), help="last day, YYYY-MM-DD")
    args = ap.parse_args()
    until = datetime.datetime.fromisoformat(args.until) + datetime.timedelta(days=1)
    until_ts = until.timestamp()
    out = os.path.join(EVALS, "asr-noise", "private", args.name)
    clips = os.path.join(out, "clips")
    os.makedirs(clips, exist_ok=True)
    rows = []

    # Dictations, each once.
    kept, seen = [], set()
    for ts, path, src in sorted(dictation_sources()):
        if ts >= until_ts:
            continue
        secs = wav_seconds(path)
        if secs < 0.8:
            continue
        if any(abs(ts - t) <= 90 and abs(secs - s) <= 0.5 for t, s, _ in kept):
            continue
        cid = f"d-{ts}"
        dst = os.path.join(clips, cid + ".wav")
        if not os.path.exists(dst):
            ffmpeg(path, dst)
        digest = hashlib.sha256(open(dst, "rb").read()[44:]).hexdigest()
        if digest in seen:
            os.remove(dst)
            continue
        seen.add(digest)
        kept.append((ts, secs, path))
        rows.append({"id": cid, "wav": dst, "kind": "dictation", "seconds": round(secs, 2), "source": src})

    # Meetings.
    mdir = os.path.join(APP, "meetings")
    index = json.load(open(os.path.join(mdir, "index.json")))
    long_meetings = []
    for m in index:
        p = os.path.join(mdir, m["id"])
        mt = re.match(r"meeting-(\d{8})-(\d{6})", m["id"])
        if not mt:
            continue
        start = datetime.datetime.strptime(mt[1] + mt[2], "%Y%m%d%H%M%S")
        if start >= until:
            continue
        mic = next((os.path.join(p, f) for f in ["mic.flac", "mic.phone"] if os.path.exists(os.path.join(p, f))), None)
        if not mic:
            continue
        dur = m.get("duration_s") or wav_seconds(mic)
        if dur < 120:
            continue
        sysf = os.path.join(p, "system.flac")
        has_sys = os.path.exists(sysf) and os.path.getsize(sysf) > 1_000_000
        kind = "online" if has_sys else "room"
        if dur >= 600 and mic.endswith(".flac"):
            long_meetings.append(p)
        pcts = [10, 35, 60, 85] if dur >= 600 else [25, 75]
        tracks = [("mic", mic)] + ([("system", sysf)] if has_sys else [])
        for tname, tpath in tracks:
            for pct in pcts:
                a = max(0.0, dur * pct / 100 - 30)
                ln = min(60.0, dur - a)
                cid = f"{kind}-{mt[1]}{mt[2][:4]}-{tname}-{pct}"
                dst = os.path.join(clips, cid + ".wav")
                if not os.path.exists(dst):
                    ffmpeg(tpath, dst, a, ln)
                rows.append({"id": cid, "wav": dst, "kind": kind, "seconds": round(wav_seconds(dst), 2),
                             "source": m["id"]})

    with open(os.path.join(out, "manifest.jsonl"), "w") as f:
        for r in rows:
            f.write(json.dumps(r) + "\n")
    with open(os.path.join(out, "meetings.txt"), "w") as f:
        f.write("\n".join(long_meetings) + "\n")
    by = {}
    for r in rows:
        k = r["kind"]
        by.setdefault(k, [0, 0.0])
        by[k][0] += 1
        by[k][1] += r["seconds"]
    for k, (n, s) in sorted(by.items()):
        print(f"{k}: {n} clips, {s / 60:.1f} min")
    print(f"meetings for live_eval (>= 10 min): {len(long_meetings)}")
    print(f"written: {out}")


if __name__ == "__main__":
    sys.exit(main())
