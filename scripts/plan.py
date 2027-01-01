"""cargo plan feeds the game's centimetre grid to this offline SVG renderer."""
import json
import re
import sys
import xml.etree.ElementTree as ET
from collections import defaultdict
from itertools import groupby
from pathlib import Path
from random import Random

import numpy as np

import check_site as site
import landscape

# The site survey is viewed from the lake, with +X left and +Z up.
WIDTH, HEIGHT = 700, 800
SCALE = 20


def point(x, z):
    return (14.1-x)*SCALE, (13.7-z)*SCALE


def num(v):
    return f"{v:.1f}".removesuffix(".0")


def rings(grid):
    """Trace the interface on cell edges, keeping occupied cells on the right.

    The game supplies 0 outside, 1 open ground, 2 built areas, 3 solid rails.
    Keep the edge type when joining runs, including around holes.
    """
    padded = np.pad(grid, 1)
    inside = (padded == 1) | (padded == 2)
    outgoing = defaultdict(list)
    for axis in (0, 1):
        for j, i in zip(*np.nonzero(np.diff(inside, axis=axis))):
            x, y = int(i), int(j)
            if axis == 0:
                u, v = (x-1, y), (x, y)
                other = padded[y+1, x]
            else:
                u, v = (x, y), (x, y-1)
                other = padded[y, x+1]
            if inside[y, x]:
                u, v = v, u
            outgoing[u].append((v, max(padded[y, x], other) >= 2))

    while outgoing:
        start = p = next(iter(outgoing))
        run = []
        while True:
            choices = outgoing[p]
            # At a diagonal contact, turn right to keep the loops separate.
            if len(choices) > 1 and run:
                dx, dy = run[-1][1]
                choices.sort(key=lambda t: dx*(t[0][1]-p[1])-dy*(t[0][0]-p[0]))
            q, built = choices.pop()
            if not choices:
                del outgoing[p]
            step = (q[0]-p[0], q[1]-p[1])
            if not run or run[-1][1:] != (step, built):
                run.append((p, step, built))
            p = q
            if p == start:
                break
        yield [(p, built) for p, _, built in run]


def boundaries(grid):
    paths = dict(full=[], open=[], built=[])
    area = 0

    def trace(vertices):
        x, y = vertices[0]
        d = [f"M{num(x/5)} {num(y/5)}"]
        for u, v in vertices[1:]:
            d.append("H"+num(u/5) if y == v else "V"+num(v/5))
            x, y = u, v
        return "".join(d)

    for ring in rings(grid):
        pts = [p for p, _ in ring]
        pairs = list(zip(pts, pts[1:]+pts[:1]))
        area += sum(x*v-y*u for (x, y), (u, v) in pairs)
        paths["full"].append(trace(pts)+"Z")
        for built, group in groupby(range(len(ring)), lambda i: ring[i][1]):
            ix = list(group)
            segment = [pts[i] for i in ix] + [pairs[ix[-1]][1]]
            paths["built" if built else "open"].append(trace(segment))

    # Every square centimetre must survive the raster-to-vector conversion.
    assert area == 2*np.count_nonzero((grid == 1) | (grid == 2)) > 0
    return {key: "".join(value) for key, value in paths.items()}


def terrain(plants):
    land, _ = landscape.terrain(site.SITE, site.LAKE, plants)
    x, z = np.meshgrid(site.SITE["x"][::-1], site.SITE["z"][::-1])
    h = landscape.sample(land, x, z)
    sand = landscape.sample(land, x, z, "sand")
    assert h.shape == (HEIGHT//2+1, WIDTH//2+1)
    layers = []

    def layer(mask, fill, stroke="none", opacity=1):
        paths = []
        for ring in rings(mask.astype(np.uint8)):
            if len(ring) < 4:
                continue
            # Smooth only the cartographic contours, never collision edges.
            p = np.array([v for v, _ in ring])*2-1
            prev = p[-1]
            parts = []
            for v in p:
                mid = (prev+v)//2
                parts.append(f"Q{prev[0]} {prev[1]} {mid[0]} {mid[1]}")
                prev = v
            paths.append(f"M{mid[0]} {mid[1]}"+''.join(parts)+"Z")
        layers.append(f'<path fill="{fill}" fill-rule="evenodd" stroke="{stroke}" '
                      f'stroke-width=".8" opacity="{opacity}" d="{"".join(paths)}"/>')

    for above in np.arange(-5., 1.1, .5):
        layer(h >= above, "none", "var(--twig)", .26)
    layer(sand > .12, "var(--silt)", opacity=.68)
    layer(sand > .4, "var(--sand)", "var(--timber)")
    layer(sand > .4, "url(#cv-stipple)")
    for depth, color in [(0, "shoal"), (.17, "lake"), (.48, "lake"), (.83, "deep"),
                         (1.3, "deep"), (1.94, "deep"), (2.8, "deep")]:
        layer(h < landscape.WATER-depth, f"var(--{color})", "var(--paper)", .58 if depth else 1)
    return "\n".join(layers)


def vegetation(plants):
    rng = Random(72)
    layers = defaultdict(list)

    def put(order, icon, scale, color="pine"):
        layers[order].append(f'<use href="#cv-{icon}" color="var(--{color})" '
                             f'transform="translate({num(u)} {num(v)}) rotate({rng.randrange(360)}) scale({scale:.2f})"/>')

    for kind, _, _, (x, _, z), _, (s, _, _) in plants:
        u, v = point(x, z)
        if not (-36 < u < WIDTH+36 and -36 < v < HEIGHT+36):
            continue
        if kind in ("pine", "sapling", "birch", "aspen"):
            pine = kind in ("pine", "sapling")
            size = 1.34*s+.22 if pine else s+.25
            if kind == "sapling":
                size = .45*s+.05
            palette = ("moss", "pine", "pine", "grove") if pine else ("field", "lime", "moss")
            layers[4].append(f'<circle cx="{num(u+2.6)}" cy="{num(v+3.8)}" r="{num(15*size)}" '
                             'fill="var(--shadow)" opacity=".15"/>')
            put(5 if s > .56 else 4, "pine" if pine else "leaf", size, rng.choice(palette))
        elif kind == "shrub":
            put(3, kind, s*1.12, rng.choice(("moss", "field", "lime")))
        elif kind == "rock":
            put(2, kind, s+.13)
        elif kind == "fern":
            put(1, kind, s*1.23)
        elif kind in ("grass", "bentgrass"):
            put(0, "grass", s)
    for x, z, radius in landscape.ROSEHIPS:
        u, v = point(x, z)
        put(6, "rosehip", radius)
    return "\n".join(item for z in sorted(layers) for item in layers[z])


def rectangle(x0, x1, z0, z1, fill, stroke="none"):
    u, v = point(x1, z1)
    w, d = (x1-x0)*SCALE, (z1-z0)*SCALE
    return (f'<rect x="{num(u)}" y="{num(v)}" width="{num(w)}" height="{num(d)}" '
            f'fill="{fill}" stroke="{stroke}"/>')


def architecture():
    # Outdoor spans are checked against their meshes by check_site. Reverse
    # their drawing order so the raised pavilion covers the paving below it.
    surfaces = {"Larch decking": "cv-planks", "Slate flagstones": "cv-tiles",
                "Pavilion boards": "cv-planks", "Pier planks": "cv-pier-boards"}
    floors, walls = [], []
    for _, mat, x0, x1, z0, z1, _ in reversed(list(site.zones())):
        if mat in surfaces:
            outline = "var(--slate)" if mat == "Slate flagstones" else "var(--oak)"
            floors.append(rectangle(x0, x1, z0, z1, f"url(#{surfaces[mat]})", outline))

    # cottage.box emits six independent quads. Project the full-height wall
    # panels and glazing rather than reconstructing each opening by hand.
    for key in ("shell", "wing", "windows", "banya", "cookhouse", "deck", "crossings"):
        start = len(walls)
        for mat, verts, _, _ in site.meshes(key):
            if mat not in ("Limewash", "Birch veneer", "Glass panes", "Smoked oak"):
                continue
            for box in verts.reshape(-1, 24, 3):
                x0, y0, z0 = box.min(0)
                x1, y1, z1 = box.max(0)
                h = y1-y0
                span = x0, x1, z0, z1
                if mat == "Smoked oak":
                    floors.append(rectangle(*span, "var(--paper)"))
                elif mat == "Glass panes" and y0 < 2.55:  # Skip the facade transom.
                    walls.append(rectangle(*span, "var(--mist)", "var(--azure)"))
                elif key in ("deck", "crossings"):
                    if abs(h-.058) < .001:
                        walls.append(rectangle(*span, "var(--ink)"))
                elif h > 2.4 and any(round(float(t), 2) in (.12, .14) for t in (x1-x0, z1-z0)):
                    walls.append(rectangle(*span, "var(--ink)", "var(--ink)"))
        assert len(walls) > start, f"Missing plan geometry for {key}"
    return {"floors": "\n".join(floors), "walls": "\n".join(walls)}


def objects():
    placed = {}
    extras = []
    beach = json.loads((site.WORLD / "beach.json").read_text(encoding="utf-8-sig"))
    for item in [*site.LAYOUT.values(), *beach]:
        if "parent" in item:
            continue
        key = item["id"]
        x, _, z = item["at"]
        u, v = point(x, z)
        pose = f'translate({num(u)} {num(v)})'
        if key != "beacon-post":  # Keep the lamp callout horizontal.
            pose += f' rotate({-item["yaw"]}) scale({float(item.get("scale", 1))})'
        placed[key] = pose
        if key.startswith("plant-"):
            extras.append(f'<use href="#cv-palm" transform="{pose}"/>')
        if key.startswith("lantern-") and key != "lantern-5":
            r = item["body"]["size"][0]*SCALE/2
            extras.append(f'<circle r="{num(r)}" fill="var(--yellow)" stroke="var(--oak)" transform="{pose}"/>')
    placed["props"] = "\n".join(extras)
    return placed


def main():
    data = np.frombuffer(sys.stdin.buffer.read(), np.uint8)
    if data.size != WIDTH*HEIGHT*25:
        raise SystemExit("Expected the game's navigation grid. Run cargo plan.")
    grid = data.reshape(HEIGHT*5, WIDTH*5)
    plants = landscape.plants_from(site.ASSETS / "source/flora.csv")
    layers = objects() | architecture() | boundaries(grid)
    layers.update(terrain=terrain(plants), plants=vegetation(plants))
    template = Path(__file__).with_suffix(".html").read_text(encoding="utf-8")
    page = re.sub(r"\{\{([\w-]+)\}\}", lambda m: layers[m[1]], template)
    svg = ET.fromstring(page[page.index("<svg"):page.index("</svg>")+6])
    ids = {e.get("id") for e in svg.iter()}
    assert all(e.get("href")[1:] in ids for e in svg.iter() if e.get("href"))
    dest = site.ASSETS.parent / "target/preview/world-plan.html"
    dest.parent.mkdir(parents=True, exist_ok=True)
    dest.write_text(page, encoding="utf-8", newline="\n")
    print(dest)


if __name__ == "__main__":
    main()
