#!/usr/bin/env python3
"""Two transcripts of the same clips, no reference: which one is right where they differ.

    blind_judge.py A.jsonl B.jsonl OUT_DIR [--per-clip N] [--judges 3]

A and B are `asr_bench` outputs (one {"id", "hyp"} per line), or any JSON
lines with "id" and "hyp". Every spot where the words differ (lower case, no
punctuation; differences in fillers only are counted, not judged) goes to
blind judges (`claude -p`, text only, A/B order random per spot, the
maintainer's term list `$SOKKI_EVALS/asr-noise/private/vocab-robin.txt` as
spelling help when it exists). Each says which version is more likely what
was said and whether the worse one changes the meaning; a spot counts for the
side two of three judges pick.

Prints counts only, per clip group (the id up to its first "-": `d` =
dictation, `m0v` = meeting in the room, `m4o` = online in the real-v1
sample). Spots and verdicts stay in OUT_DIR, which must be outside the repo
for private audio. Method and results: docs/research/transcription-quality-2026-12.md.
"""
import argparse, collections, concurrent.futures, difflib, json, os, random, re, subprocess, sys

FILL = {"äh", "ähm", "öh", "öhm", "hm", "hmm", "mhm", "mm", "mmh", "uh", "um", "uhm",
        "erm", "ah", "eh", "mm-hmm", "hmm-hmm", "mhmm", "uh-huh"}
PROMPT = """You judge speech-recognition output of German (sometimes English-mixed) work meetings and dictations. Two systems transcribed the same audio; below are the spots where they differ, each with the shared words before and after. For each spot decide which version (X or Y) is more likely what the speaker actually said, judging grammar, sense in context, the language of the surrounding speech, and the spelling of names and terms (the speaker's own term list is given as spelling help). Answer "same" if both are equally plausible or differ only trivially (punctuation, casing, filler, spelling variant), "both_wrong" if neither can be right. Also say whether the worse version changes or loses meaning ("meaning": true) or is only cosmetic (false).
Term list: %s
Reply ONLY with a JSON array: [{"hid": <int>, "better": "X"|"Y"|"same"|"both_wrong", "meaning": true|false}] with one entry per spot.

Spots:
%s"""


def key(w):
    return re.sub(r"[^\w-]", "", w.lower()).replace("ß", "ss")


def load(p):
    out = {}
    for line in open(p, encoding="utf-8"):
        d = json.loads(line)
        if "id" in d:
            out[d["id"]] = d["hyp"]
    return out


def spots(a, b, ctx=10):
    A, B = a.split(), b.split()
    ka, kb = [key(w) for w in A], [key(w) for w in B]
    sm = difflib.SequenceMatcher(None, ka, kb, autojunk=False)
    res, filler_only = [], 0
    for op, i1, i2, j1, j2 in sm.get_opcodes():
        if op == "equal":
            continue
        ra = [k for k in ka[i1:i2] if k and k not in FILL]
        rb = [k for k in kb[j1:j2] if k and k not in FILL]
        if ra == rb:
            filler_only += 1
            continue
        res.append({"before": " ".join(A[max(0, i1 - ctx):i1]), "a": " ".join(A[i1:i2]),
                    "b": " ".join(B[j1:j2]), "after": " ".join(A[i2:i2 + ctx])})
    return res, filler_only


def judge(hunks, terms, model):
    res = {}
    for k in range(0, len(hunks), 30):
        lines = []
        for h in hunks[k:k + 30]:
            x, y = (h["b"], h["a"]) if h["swap"] else (h["a"], h["b"])
            lines.append(json.dumps({"hid": h["hid"], "before": h["before"], "X": x, "Y": y,
                                     "after": h["after"]}, ensure_ascii=False))
        p = PROMPT % (terms, "\n".join(lines))
        for _ in range(3):
            r = subprocess.run(["claude", "-p", "--model", model, "--no-session-persistence", p],
                               capture_output=True, text=True, stdin=subprocess.DEVNULL)
            t = r.stdout
            try:
                for v in json.loads(t[t.find("["):t.rfind("]") + 1]):
                    res[int(v["hid"])] = v
                break
            except Exception as e:
                print(f"judge batch {k}: retry ({e})", file=sys.stderr)
    return res


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("a"); ap.add_argument("b"); ap.add_argument("out")
    ap.add_argument("--per-clip", type=int, default=0, help="judge at most N spots per clip (0: all)")
    ap.add_argument("--judges", type=int, default=3)
    ap.add_argument("--model", default="opus")
    ap.add_argument("--seed", type=int, default=1)
    args = ap.parse_args()
    os.makedirs(args.out, exist_ok=True)
    A, B = load(args.a), load(args.b)
    rnd = random.Random(args.seed)
    hunks, stats = [], collections.defaultdict(collections.Counter)
    for cid in sorted(A):
        if cid not in B:
            continue
        g = cid.split("-")[0]
        hs, fo = spots(A[cid], B[cid])
        stats[g]["clips"] += 1
        stats[g]["words_a"] += len(A[cid].split())
        stats[g]["words_b"] += len(B[cid].split())
        stats[g]["filler_only"] += fo
        rnd.shuffle(hs)
        if args.per_clip:
            hs = hs[:args.per_clip]
        for h in hs:
            h.update(clip=cid, group=g, hid=len(hunks), swap=rnd.random() < 0.5)
            hunks.append(h)
            stats[g]["judged"] += 1
    json.dump(hunks, open(os.path.join(args.out, "spots.json"), "w"), ensure_ascii=False, indent=1)
    tf = os.path.join(os.environ.get("SOKKI_EVALS", os.path.expanduser("~/sokki-evals")),
                      "asr-noise/private/vocab-robin.txt")
    terms = ", ".join(t for t in open(tf).read().split("\n") if t)[:4000] if os.path.exists(tf) else "(none)"
    def one(j):
        f = os.path.join(args.out, f"judge-{j}.json")
        if os.path.exists(f):
            return {int(k): x for k, x in json.load(open(f)).items()}
        v = judge(hunks, terms, args.model)
        json.dump(v, open(f, "w"))
        return v

    # The judges run side by side (each a `claude -p` at a time).
    with concurrent.futures.ThreadPoolExecutor(args.judges) as ex:
        verdicts = list(ex.map(one, range(args.judges)))
    need = args.judges // 2 + 1
    for h in hunks:
        votes, lost = [], []
        for v in verdicts:
            x = v.get(h["hid"], {})
            b = x.get("better")
            if b in ("X", "Y"):
                win = ("b" if b == "X" else "a") if h["swap"] else ("a" if b == "X" else "b")
                votes.append(win)
                if x.get("meaning"):
                    lost.append("b" if win == "a" else "a")
            else:
                votes.append(b or "missing")
        top, n = collections.Counter(votes).most_common(1)[0]
        top = top if n >= need else "split"
        s = stats[h["group"]]
        s[top] += 1
        if top in ("a", "b") and lost.count("b" if top == "a" else "a") >= need:
            s[("b" if top == "a" else "a") + "_meaning"] += 1
    total = collections.Counter()
    print("group | clips | words A / B | filler-only spots | judged | A right | B right | "
          "meaning lost: A wrong / B wrong | same | both wrong | split")
    for g in sorted(stats) + ["all"]:
        s = total if g == "all" else stats[g]
        if g != "all":
            total.update(s)
        print(f"{g} | {s['clips']} | {s['words_a']} / {s['words_b']} | {s['filler_only']} | {s['judged']} | "
              f"{s['a']} | {s['b']} | {s['a_meaning']} / {s['b_meaning']} | {s['same']} | "
              f"{s['both_wrong']} | {s['split'] + s['missing']}")


if __name__ == "__main__":
    main()
