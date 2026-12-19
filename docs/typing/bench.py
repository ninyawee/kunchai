import csv
import hashlib
import os
import subprocess
import tempfile
from pathlib import Path

lex = Path(
    os.getenv("KUNCHAI_LEXICON", str(Path.home() / ".local/share/kunchai/lexicon.bin"))
)
print(hashlib.sha256(lex.read_bytes()).hexdigest())
layout = {}
for line in Path("layout.txt").read_text().splitlines():
    c, k, l = line.split()
    layout[chr(int(c))] = min(int(l), layout.get(chr(int(c)), 1))


def replay(seq):
    with tempfile.TemporaryDirectory() as d:
        result = subprocess.check_output(["./replay", lex, seq, d], text=True)
        return [line.split("\t")[:-1] for line in result.splitlines()]


def test(latin, thai, group):
    words = thai.split()
    buf = latin.split()
    assert len(words) == len(buf)
    target = "".join(words)
    shifts = sum(
        layout[c] and (i == 0 or not layout[target[i - 1]])
        for i, c in enumerate(target)
    )
    keys = ""
    for b, w in zip(buf, words):
        keys += b
        opts = replay(keys)[-1][4:]
        if w not in opts:
            return [
                group,
                target,
                len(target),
                shifts,
                len(target) + shifts,
                latin,
                "",
                "",
                "",
                "",
                b + " → " + w,
            ]
        keys += "~" * opts.index(w) + " "
    result = replay(keys)
    assert "".join(r[2] for r in result) == target and len(result) == len(keys)
    return [
        group,
        target,
        len(target),
        shifts,
        len(target) + shifts,
        latin,
        keys,
        keys.count(" "),
        keys.count("~"),
        len(keys),
        "",
    ]


rows = [
    test(*line.rstrip().split("\t"), "sentence")
    for line in Path("sentences.tsv").read_text().splitlines()
]
rows += [
    test(r["latin"], r["thai"], "phrase")
    for r in csv.DictReader(
        Path("../../eval/gold.tsv").read_text().splitlines(), delimiter="\t"
    )
    if r["tags"].endswith(",phrase")
]
with open("results.csv", "w", encoding="utf-8-sig") as f:
    writer = csv.writer(f)
    writer.writerow(
        [
            "group",
            "text",
            "codepoints",
            "shift",
            "kedmanee",
            "input",
            "replay",
            "space",
            "tab",
            "kunchai",
            "unavailable",
        ]
    )
    writer.writerows(rows)
for r in rows[:15]:
    print(r[1], r[4], r[9], r[10])
for g in ["sentence", "phrase"]:
    pool = [r for r in rows if r[0] == g]
    ok = [r for r in pool if r[9]]
    print(
        g,
        len(pool),
        len(ok),
        "total chars, shifts, ked, space, tab, kunchai:",
        [sum(r[i] for r in ok) for i in [2, 3, 4, 7, 8, 9]],
        "wins ties losses:",
        [sum((r[9] > r[4]) - (r[9] < r[4]) == j for r in ok) for j in [-1, 0, 1]],
    )
