"""Audit as-built door clearances over their complete travel. Run python scripts/check_doors.py.

The panel and handles are enclosed in separate boxes in the local leaf frame.
Each static triangle gets a world-space box. Axis gaps are conservative even
for curved parts. A motion bound covers the intervals between samples.
"""
from itertools import combinations
from math import floor
import json
import re

import numpy as np

import cottage as glb

PARTS = {p["id"]: p for p in json.loads((glb.root / "layout.json").read_text("utf8"))}


def travel():
    # Keep the hinge offsets, directions and travel synchronized with Leaf::pose.
    # Its smoothstep is monotone and visits every angle in this interval.
    source = (glb.root.parents[1] / "src/home.rs").read_text("utf8")
    keys = source.split("let which = match name {")[1].split("_ =>")[0]
    paths = source.split("match self.which {")[1].split("};")[0]
    assert "t * t * (3. - 2. * t)" in source
    for name, i in re.findall(r'"([^"]+)"\s*=>\s*([1-9])', keys):
        match = re.search(rf'\b{i} => \(([^)]+)\)', paths) or re.search(r'_ => \(([^)]+)\)', paths)
        x, z, degrees = map(float, match[1].split(","))
        yield name, np.array([x, z]), np.radians(degrees)
    slide = float(re.search(r'from_xyz\(([\d.]+) \* t, 0\., 0\.\)', paths)[1])
    for name in re.findall(r'"(slider-\w+)"', keys):
        yield name, None, slide


def turn(a):
    s, c = np.sin(a), np.cos(a)
    return np.array([[c, -s], [s, c]])


def world(key):
    """Layout parents carry their children without inheriting visual scale."""
    p = PARTS[key]
    at = np.array(p["at"], dtype=float)
    a = np.radians(p["yaw"])
    if "parent" in p:
        origin, parent = world(p["parent"])
        at[[0, 2]] = at[[0, 2]] @ turn(parent)
        at += origin
        a += parent
    return at, a


def triangles(key, local=False):
    p = PARTS[key]
    doc = glb.raw(p["model"])
    origin, angle = world(key)

    def visit(i, parent, offset):
        n = doc["nodes"][i]
        assert "matrix" not in n
        q = np.array(n.get("rotation", [0, 0, 0, 1]))
        rot = np.eye(3) + 2 * np.cross(q[:3], np.cross(q[:3], np.eye(3)) + q[3]*np.eye(3))
        matrix = np.diag(n.get("scale", [1, 1, 1])) @ rot @ parent
        offset = np.array(n.get("translation", [0, 0, 0])) @ parent + offset
        for child in n.get("children", []):
            yield from visit(child, matrix, offset)
        if "mesh" in n:
            for prim in doc["meshes"][n["mesh"]]["primitives"]:
                v = glb.data(prim["attributes"]["POSITION"]) @ matrix + offset
                v *= p.get("scale", 1.)
                if not local:
                    v[:, [0, 2]] = v[:, [0, 2]] @ turn(angle)
                    v += origin
                yield doc["materials"][prim["material"]]["name"], v[glb.data(prim["indices"]).reshape(-1, 3)]

    for root in doc["scenes"][doc.get("scene", 0)]["nodes"]:
        yield from visit(root, np.eye(3), np.zeros(3))


def obstacles(moving):
    groups, names = [], []
    for key, part in PARTS.items():
        if key in moving or part["model"].startswith("nature/"):
            continue
        for material, t in triangles(key):
            groups.append(np.stack((t.min(1), t.max(1)), axis=1))
            names.extend([key + "/" + material]*len(t))
    return np.concatenate(groups), names


def sections(key, slide):
    # Triangles protruding beyond the leaf thickness form the handle assembly.
    axis = 2 if slide else 0
    size = PARTS[key]["body"]["size"]
    t = np.concatenate([t for _, t in triangles(key, local=True)])
    hardware = (np.abs(t[:, :, axis]) > size[axis]/2 + 1e-6).any(1)
    for name, selected in [("panel", t[~hardware]), ("handle", t[hardware])]:
        v = selected.reshape(-1, 3)
        yield name, v.min(0), v.max(0)


def inspect(key, hinge, span, boxes, names):
    origin, yaw = world(key)
    start = origin[[0, 2]]
    slide = hinge is None
    n = 4096
    t = np.linspace(0, 1, n+1)
    angle = yaw if slide else yaw + span*t
    s, c = np.sin(angle), np.cos(angle)
    if slide:
        anchor = start + (span*t[:, None])*turn(yaw)[0]
    else:
        anchor = start + hinge @ turn(yaw)
    radius = 0.
    for kind, lo, hi in sections(key, slide):
        center, half = (hi+lo)/2, (hi-lo)/2
        w, d = half[[0, 2]]
        u, v = center[[0, 2]] if slide else center[[0, 2]]-hinge
        x = anchor[..., 0] + c*u+s*v
        z = anchor[..., 1] + c*v-s*u
        reach = np.hypot(abs(u)+w, abs(v)+d)
        radius = max(radius, reach)
        # Any point of the leaf is at most this far from its nearest sample.
        drift = abs(span)*(1 if slide else reach)/(2*n)
        y0, y1 = origin[1]+lo[1], origin[1]+hi[1]
        ex, ez = w*abs(c)+d*abs(s), d*abs(c)+w*abs(s)
        lower = np.array([(x-ex).min(), y0, (z-ez).min()])
        upper = np.array([(x+ex).max(), y1, (z+ez).max()])
        limit = .26  # Other boxes are farther than this at every sample.
        near = ((boxes[:, 0] < upper+limit) & (boxes[:, 1] > lower-limit)).all(1)
        if slide:
            # At Y=0 the sliders run on top of the floor. Their closing
            # edges meet at X=0 only at full travel, both handles stay clear.
            near &= boxes[:, 1, 1] > 1e-6
            assert y0 >= -1e-6 and abs(s) < 1e-6
            assert x[0]*x[-1] > 0 and abs(x[0]) > abs(x[-1])
            edge = abs(x[-1])-w
            if kind == "panel":
                assert abs(edge) < 1e-6 and abs(y0) < 1e-6
            else:
                assert edge > 0
        ids = np.flatnonzero(near)
        _, unique = np.unique(boxes[ids].reshape(-1, 6), axis=0, return_index=True)
        ids = ids[unique]
        best, label = limit, "outside search radius"
        side_clearance = limit
        for i in range(0, len(ids), 48):
            group = ids[i:i+48]
            left, right = boxes[group].transpose(1, 2, 0)
            a, _, b = ((left+right)/2)[:, :, None]
            h, _, k = ((right-left)/2)[:, :, None]
            vertical = np.maximum(y0-right[1], left[1]-y1)[:, None]
            dx, dz = x-a, z-b
            # Test the world X/Z axes, rotated panel axes and vertical Y.
            # A positive gap along any axis guarantees separation.
            gap = np.maximum(abs(dx)-h-ex, abs(dz)-k-ez)
            gap = np.maximum(gap, abs(c*dx-s*dz)-w-h*abs(c)-k*abs(s))
            gap = np.maximum(gap, abs(s*dx+c*dz)-d-h*abs(s)-k*abs(c))
            side_clearance = min(side_clearance, gap[vertical[:, 0] < 0, 0].min(initial=limit))
            gaps = np.maximum(gap, vertical).min(axis=1)
            if gaps.min() < best:
                best = gaps.min()
                label = names[group[gaps.argmin()]]
        assert best > drift, (key, kind, label, best)
        safe_mm = floor((best-drift)*100000)/100
        print(f"{key} {kind}: >= {safe_mm:.2f} mm, nearest {label}")
        if key == "cookhouse-door" and kind == "panel":
            print(f"  Open stop to window sill: >= {floor(side_clearance*100000)/100:.2f} mm laterally")
    # Disjoint enclosing discs exclude contact at any combination of angles.
    if slide:
        return anchor[n//2], radius + span/2
    return anchor, radius


def check():
    rug = np.concatenate([t for _, t in triangles("rug", local=True)]).reshape(-1, 3)
    # Room::floor assumes the visible carpet is centred on its layout pivot.
    for sign in (-1, 1):
        edge = (sign*rug[:, [0, 2]]).max(0)
        np.testing.assert_allclose(edge, [1.51, 1.66], rtol=0, atol=1e-6)
    doors = list(travel())
    assert len(doors) == 7
    fixed = obstacles([key for key, _, _ in doors])
    discs = {key: inspect(key, hinge, span, *fixed) for key, hinge, span in doors}
    for a, b in combinations(discs, 2):
        if a.startswith("slider-") and b.startswith("slider-"):
            continue
        x, r = discs[a]
        y, s = discs[b]
        assert np.linalg.norm(x-y) > r+s, (a, b)


if __name__ == "__main__":
    check()
