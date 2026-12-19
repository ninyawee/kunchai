from pathlib import Path
import csv
import math

rows = list(
    csv.DictReader(Path("results.csv").read_text(encoding="utf-8-sig").splitlines())
)
keys = {}
th = {}
for j, (letters, offset, prefix) in enumerate(
    zip(
        ["1234567890-=", "qwertyuiop[]", "asdfghjkl;'", "zxcvbnm,./"],
        [1, 1.5, 1.75, 2.25],
        ["AE", "AD", "AC", "AB"],
    )
):
    for n, k in enumerate(letters):
        keys[k] = [
            offset + 0.5 + n,
            j + 0.5,
            [0, 1, 2, 3, 3, 4, 4, 5, 6, 7, 7, 7][n],
        ]
        th[prefix + str(n + 1).zfill(2)] = k
keys.update(
    {
        "~": [0.75, 1.5, 0],
        " ": [7.25, 4.5, 8],
        "L": [1.125, 3.5, 0],
        "R": [13.625, 3.5, 7],
    }
)
thai = {
    chr(int(c)): (th[k], int(l))
    for c, k, l in map(str.split, Path("layout.txt").read_text().splitlines())
    if k in th
}


def thai_seq(text):
    out = []
    held = ""
    for c in text:
        k, shift = thai[c]
        if not shift:
            held = ""
        if shift and not held:
            held = "R" if keys[k][2] < 4 else "L"
            out.append(held)
        out.append(k)
    return "".join(out)


def travel(seq, reset=False):
    home = [keys[k][:2] for k in "asdfjkl; "]
    pos = home.copy()
    d = 0
    for k in seq:
        x, y, f = keys[k]
        d += math.dist(pos[f], [x, y])
        pos[f] = [x, y]
        if reset:
            d += math.dist(pos[f], home[f])
            pos[f] = home[f]
    return round((d + sum(math.dist(p, h) for p, h in zip(pos, home))) * 19.05, 2)


for r in rows:
    seq = thai_seq(r["text"])
    assert len(seq) == int(r["kedmanee"])
    r["thai_keys"] = seq
    for name, ks in [("thai", seq), ("latin", r["replay"])]:
        for reset in [False, True]:
            r[name + ("_return_mm" if reset else "_mm")] = (
                travel(ks, reset) if ks else ""
            )
for g in ["sentence", "phrase"]:
    a = [r for r in rows if r["group"] == g and r["replay"]]
    for suffix in ["_mm", "_return_mm"]:
        d, e = [sum(r[k + suffix] for r in a) for k in ("thai", "latin")]
        print(
            g,
            suffix,
            d,
            e,
            e / d,
            sum(r["thai" + suffix] > r["latin" + suffix] for r in a),
        )
    if g == "sentence":
        for r in a:
            print(r["text"], r["thai_mm"], r["latin_mm"])
with open("travel.csv", "w", encoding="utf-8-sig") as f:
    w = csv.DictWriter(f, fieldnames=rows[0].keys(), lineterminator="\n")
    w.writeheader()
    w.writerows(rows)
