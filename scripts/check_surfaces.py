"""Check the buildings and bed frame for z-fighting. Run python scripts/check_surfaces.py.

Opposing faces at solid joints and shared edges are intentional. Two faces
with the same orientation must never cover the same area in one plane.
"""
from collections import Counter

import numpy as np

from check_doors import PARTS, travel, triangles, turn, world


# World units are metres. Ignore round-off at joints between float32 meshes.
EPS = 5e-6


def assemblies():
    moving = dict((key, (pivot, span)) for key, pivot, span in travel())
    names, positions, closed = [], [], []
    seen = set()
    for key, part in PARTS.items():
        model = part["model"]
        if not (model.startswith("house/") or model in ("nature/pavilion", "furniture/bed")):
            continue
        seen.add(key)
        for mat, group in triangles(key):
            names.extend([key + "/" + mat] * len(group))
            positions.append(group)
            if key in moving:
                pivot, span = moving[key]
                at, yaw = world(key)
                group = group.copy()
                xz = group[:, :, [0, 2]]
                if pivot is None:
                    xz += span * turn(yaw)[0]
                else:
                    origin = at[[0, 2]] + pivot @ turn(yaw)
                    xz = (xz-origin) @ turn(span) + origin
                group[:, :, [0, 2]] = xz
            closed.append(group)
    assert len(moving) == 7 and set(moving) <= seen and "bed" in seen
    return names, np.concatenate(positions), np.concatenate(closed)


def overlaps(t):
    normal = np.cross(t[:, 1]-t[:, 0], t[:, 2]-t[:, 0])
    area = np.linalg.norm(normal, axis=1)
    assert np.all(area > 0), "Degenerate triangle"
    normal /= area[:, None]
    lo, hi = t.min(1), t.max(1)
    for axis in range(3):
        # Drop a coordinate where the projected triangle retains most of
        # its area. Sweep in the projected horizontal direction first.
        x, y = (axis+1)%3, (axis+2)%3
        ids = np.flatnonzero(abs(normal[:, axis]) > .55)
        ids = ids[np.argsort(lo[ids, x])]
        end = np.searchsorted(lo[ids, x], hi[ids, x]-EPS)
        for start in range(0, len(ids), 128):
            rows = np.arange(start, min(start+128, len(ids)))
            count = np.maximum(0, end[rows]-rows-1)
            a = np.repeat(rows, count)
            b = a + 1 + np.arange(len(a)) - np.repeat(count.cumsum()-count, count)
            a, b = ids[a], ids[b]
            candidates = ((hi[a, y]-lo[b, y] > EPS) & (hi[b, y]-lo[a, y] > EPS)
                          & (hi[a, axis]+EPS >= lo[b, axis]) & (hi[b, axis]+EPS >= lo[a, axis])
                          & ((normal[a]*normal[b]).sum(1) > .99999))
            a, b = a[candidates], b[candidates]
            if not len(a):
                continue
            # Check both planes before testing the actual triangle footprints.
            same = (abs(np.einsum("ijk,ik->ij", t[a]-t[b, :1], normal[b])) <= EPS).all(1)
            same &= (abs(np.einsum("ijk,ik->ij", t[b]-t[a, :1], normal[a])) <= EPS).all(1)
            a, b = a[same], b[same]
            if not len(a):
                continue
            p, q = t[a][:, :, [x, y]], t[b][:, :, [x, y]]
            # The normals to the six edges are the separating axes in 2D.
            edges = np.concatenate((p-np.roll(p, 1, 1), q-np.roll(q, 1, 1)), axis=1)
            axes = edges[:, :, ::-1] * [1, -1]
            axes /= np.linalg.norm(axes, axis=2)[:, :, None]
            pa, pb = p @ axes.transpose(0, 2, 1), q @ axes.transpose(0, 2, 1)
            width = np.minimum(pa.max(1)-pb.min(1), pb.max(1)-pa.min(1))
            mask = (width > EPS).all(1)
            yield from zip(np.minimum(a, b)[mask], np.maximum(a, b)[mask])


def check():
    names, opened, closed = assemblies()
    for state, group in (("open", opened), ("closed", closed)):
        hits = set(overlaps(group))
        if hits:
            totals = Counter((names[i], names[j]) for i, j in hits)
            for pair, count in totals.most_common(16):
                i, j = next((i, j) for i, j in hits if (names[i], names[j]) == pair)
                at = np.maximum(group[i].min(0), group[j].min(0))
                print(count, pair, at.round(5))
            raise AssertionError(f"{state}: {len(hits)} coplanar triangle pairs")
        print(f"{state}: {len(group)} triangles, no overlapping faces")


if __name__ == "__main__":
    check()
