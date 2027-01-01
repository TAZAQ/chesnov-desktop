"""Summarise the CSV files produced by the optimized World 2.0 GPU tests."""
import csv
from collections import defaultdict
from math import ceil, isfinite
from pathlib import Path
from statistics import mean


def load(path):
    with open(path, newline='', encoding="utf-8-sig") as file:
        return list(csv.DictReader(file))


def summarize(rows):
    frame = sorted(float(r["milliseconds"]) for r in rows)
    n = len(frame)
    assert n and frame[0] > 0 and isfinite(frame[-1])

    def average(key):
        values = [float(r[key]) for r in rows if r.get(key)]
        if len(values) == n:
            assert all(isfinite(x) and x > 0 for x in values)
            return round(mean(values), 3)
        return ""

    return dict(frames=n, fps=round(1000/mean(frame), 2),
                low_1pct=round(1000/mean(frame[-ceil(n/100):]), 2),
                main_ms=average("main_ms"), render_ms=average("render_ms"),
                gpu_ms=average("gpu_ms"), p99_ms=frame[ceil(.99*n)-1],
                worst_ms=frame[-1], over_16_67=sum(t > 16.67 for t in frame))


def segment(row):
    x, z = float(row["x"]), float(row["z"])
    if x > 6.5:
        return 'banya'
    if x > 4.5:
        return 'bridge'
    if z >= -2:
        return 'house'
    if z > -9.65:
        if x < -13:
            return 'kitchen'
        if z < -6.35:
            return 'lower'
        if x < -10:
            return 'landing'
        if x < -6.7:
            return 'upper'
        return 'terrace'
    if x < -12.8:
        return 'gazebo'
    if z <= -17.23:
        return 'pier'
    return 'sand'


def groups(rows, key):
    result = defaultdict(list)
    for row in rows:
        result[key(row)].append(row)
    for name, group in result.items():
        yield name, summarize(group)


def results(folder):
    route = load(folder / "hike.csv")
    assert {r["pass"] for r in route} == {"1", "2"}
    for lap in ["1", "2"]:
        rows = [r for r in route if r["pass"] == lap]
        assert [int(r["frame"]) for r in rows] == list(range(len(rows)))
        assert min(float(r["z"]) for r in rows) < -23.8
        yield "walk", lap, "total", summarize(rows)
        for key, stats in groups(rows, segment):
            yield "walk", lap, key, stats
    for name, stats in groups(load(folder / "lake/frames.csv"), lambda r: r["view"]):
        yield "views", "", name, stats
    for file in ("costs", "costs-full"):
        for (view, case), stats in groups(load(folder / (file+".csv")), lambda r: (r["view"], r["case"])):
            yield file, case, view, stats


if __name__ == "__main__":
    root = Path("target")
    table = [dict(test=test, run=run, section=name, **stats)
             for test, run, name, stats in results(root)]
    with (root / "summary.csv").open("w", newline="", encoding="utf-8") as file:
        writer = csv.DictWriter(file, fieldnames=table[0])
        writer.writeheader()
        writer.writerows(table)
    for row in table:
        if row["test"] == "walk":
            print(f"{row['run']} {row['section']:10s} {row['fps']:6.1f} fps   "
                  f"1% low {row['low_1pct']:6.1f}   p99 {row['p99_ms']:6.2f} ms   "
                  f"worst {row['worst_ms']:6.2f} ms")
