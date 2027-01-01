"""Check World 2.0 joins against the exported meshes. Run python scripts/check_site.py."""
import json
import struct
from pathlib import Path

import numpy as np

ASSETS = Path(__file__).resolve().parents[1] / "assets"
WORLD = ASSETS / "world"
LAYOUT = {r["id"]: r for r in json.loads((WORLD / "layout.json").read_text("utf8"))}
SITE = dict(np.load(ASSETS / "source/site.npz"))
LAKE = dict(np.load(ASSETS / "source/lake-terrain.npz"))


def meshes(key):
    """Flat glTF scenes. Apply both node transforms and the layout placement."""
    part = LAYOUT.get(key, {"model": key})
    data = (WORLD / (part["model"] + ".glb")).read_bytes()
    end = 20 + struct.unpack_from("<I", data, 12)[0]
    doc = json.loads(data[20:end])

    def array(i):
        a = doc["accessors"][i]
        view = doc["bufferViews"][a["bufferView"]]
        assert "byteStride" not in view
        offset = end + 8 + view.get("byteOffset", 0) + a.get("byteOffset", 0)
        dtype = {5123: "<u2", 5125: "<u4", 5126: "<f4"}[a["componentType"]]
        n = {"SCALAR": 1, "VEC3": 3, "VEC4": 4}[a["type"]]
        return np.frombuffer(data, dtype, n * a["count"], offset).reshape(-1, n)

    yaw = np.deg2rad(part.get("yaw", 0))
    c, s = np.cos(yaw), np.sin(yaw)
    turn = np.array([[c, 0, -s], [0, 1, 0], [s, 0, c]])
    for i in doc["scenes"][doc.get("scene", 0)]["nodes"]:
        node = doc["nodes"][i]
        assert not node.get("children") and "matrix" not in node, key
        if "mesh" not in node:
            continue
        for p in doc["meshes"][node["mesh"]]["primitives"]:
            v = array(p["attributes"]["POSITION"])
            if "scale" in node:
                v = v * node["scale"]
            if "rotation" in node:
                q = np.array(node["rotation"])
                v = v + 2 * np.cross(q[:3], np.cross(q[:3], v) + q[3] * v)
            if "translation" in node:
                v = v + node["translation"]
            if yaw or any(part.get("at", [])):
                v = v @ turn + part["at"]
            mat = doc["materials"][p["material"]]["name"]
            faces = array(p["indices"]).reshape(-1, 3)
            attr = "COLOR_0" if mat == "Sand fringe" else "NORMAL"
            yield mat, v, faces, array(p["attributes"][attr])


def sample(x, z, data=SITE, field="height_m"):
    """Bilinear survey reading. The two files have opposite Z order."""
    xs, zs, h = data["x"], data["z"], data[field]
    if zs[0] > zs[-1]:
        zs, h = zs[::-1], h[::-1]
    a = np.interp(x, xs, np.arange(len(xs)))
    b = np.interp(z, zs, np.arange(len(zs)))
    i, j = np.minimum(a.astype(int), len(xs)-2), np.minimum(b.astype(int), len(zs)-2)
    u, v = a-i, b-j
    return (1-v)*((1-u)*h[j, i] + u*h[j, i+1]) + v*((1-u)*h[j+1, i] + u*h[j+1, i+1])


def zones():
    # Object, material, X range, Z range, finished floor Y.
    yield "shell", "Smoked oak", -4.5, 4.5, -2., 8.7, 0.
    yield "shell", "Smoked oak", 4.5, 5.4, 6., 8.7, 0.
    yield "deck", "Larch decking", -4.5, 4.5, -6., -2., 0.
    yield "banya", "Smoked oak", 6.5, 11.8, -5., -.4, 0.
    yield "cookhouse", "Smoked oak", -17.8, -13., -7.95, -3.05, -2.04
    yield "crossings", "Larch decking", 4.5, 6.5, -4.75, -2.95, 0.
    yield "crossings", "Larch decking", -6.7, -4.5, -4.88, -2.12, 0.
    yield "crossings", "Larch decking", -13., -10., -6.35, -3.2, -2.04
    yield "crossings", "Larch decking", -13., -11.5, -7.7, -6.35, -2.04
    for i in range(1, 12):
        x, z = -6.7 - .3*i, -6.35 - .3*i
        yield "crossings", "Birch veneer", x, x+.3, -4.7, -3.2, -.17*i
        yield "crossings", "Birch veneer", -11.5, -10., z, z+.3, -2.04-.17*i
    yield "forest-pavilion", "Pavilion boards", -15.52, -12.86, -12.48, -9.82, -4.28
    yield "barbecue", "Slate flagstones", -19.48, -13., -15.4, -10.9, -4.52
    yield "pier", "Pier planks", -3.28, -1.72, -24.23, -17.23, -5.10


def vertical(t, x, z):
    """Heights of all triangles intersecting a vertical ray, including sloping beams."""
    p, q, r = t.swapaxes(0, 1)
    a, b = q-p, r-p
    det = a[:, 0]*b[:, 2] - a[:, 2]*b[:, 0]
    keep = abs(det) > 1e-8
    a, b, p, det = a[keep], b[keep], p[keep], det[keep]
    dx, dz = x-p[:, 0], z-p[:, 2]
    u = (dx*b[:, 2] - dz*b[:, 0])/det
    v = (dz*a[:, 0] - dx*a[:, 2])/det
    hits = (u >= -1e-4) & (v >= -1e-4) & (u+v <= 1.0001)
    return (p[:, 1]+u*a[:, 1]+v*b[:, 1])[hits]


def structures(parts, terrain):
    posts = 0
    for key, mat, x0, x1, z0, z1, y in zones():
        triangles = parts[key][mat]
        t = triangles[(abs(triangles[:, :, 1] - y) < .001).all(1)]
        # All horizontal planks and tiles are rectangles. Check both edges
        # of each run, allowing sub-centimetre joints between boards.
        lo, hi = t.min(1), t.max(1)
        for axis, a, b, j, c, d in [(0, x0, x1, 2, z0, z1), (2, z0, z1, 0, x0, x1)]:
            for cut in np.linspace(c+.02, d-.02, 5):
                mask = (lo[:, j] <= cut+.005) & (hi[:, j] >= cut-.005)
                edge = a
                for start, end in sorted(zip(lo[mask, axis], hi[mask, axis])):
                    if start < b and end > a:
                        assert start-edge < .011, (key, mat, "gap", edge, start, cut, y)
                        edge = max(edge, end)
                assert edge >= b-.011, (key, mat, "short run", edge, b, cut, y)
        x, z = np.meshgrid(np.linspace(x0, x1, 21), np.linspace(z0, z1, 21))
        excess = sample(x, z, terrain) - y
        assert excess.max() <= .003, (key, "soil above floor", excess.max(), x0, z0)

    t = parts["crossings"]["Chestnut"]
    for axis, first, top in [(0, -6.7, 0.), (2, -6.35, -2.04)]:
        for i in range(12):
            face = (abs(t[:, :, axis] - (first-.3*i)) < .001).all(1)
            y = t[face & (np.ptp(t[:, :, 2-axis], axis=1) > 1.49), :, 1]
            assert abs(y.max() - (top-.17*i)) < .01 and y.min() <= top-.17*(i+1)
            if axis == 2 and i == 11:
                assert y.min() <= sample(np.linspace(-11.5, -10., 21), -9.65, terrain).min()

    ramp = parts["forest-pavilion"]["Pavilion boards"]
    for x in (-14.9, -14.19, -13.49):
        for u in (np.arange(8)+.5)/8:
            height = max(vertical(ramp, x, -13. + .52*u))
            assert abs(height - (-4.52 + .24*u)) < .001, ("ramp", x, u, height)

    for key in ["shell", "deck", "crossings", "cookhouse", "banya"]:
        t = parts[key]["Chestnut"]
        lo, hi = t.min(1), t.max(1)
        w, h, d = (hi-lo).T
        # Square caps of 200 or 228 mm posts, independent of vertex order.
        caps = (h < 1e-5) & (abs(w-d) < 1e-5) & (abs(w-.214) < .015)
        bases = np.unique(np.round(((lo+hi)/2)[caps], 4), axis=0)
        assert len(bases) >= 4, (key, "no pile caps")
        for x, z in np.unique(bases[:, [0, 2]], axis=0):
            ys = bases[(bases[:, 0] == x) & (bases[:, 2] == z), 1]
            assert len(ys) == 2, (key, "broken pile", x, z, ys)
            bed = sample(x, z, terrain)
            assert ys.min() < bed, (key, "floating", x, z, ys.min(), bed)
            gap = vertical(t[~caps], x, z) - ys.max()
            assert np.any((gap <= .005) & (gap > -.04)), (key, "detached beam", x, z)
            posts += 1
    print(f"Buildings, decks, both flights, ramp and {posts} piles OK")


def pier(parts, terrain):
    deck = parts["Pier planks"].reshape(-1, 3)
    assert np.allclose(deck.min(0), [-3.28, -5.15, -24.23], atol=.002)
    assert np.allclose(deck.max(0), [-1.72, -5.10, -17.23], atol=.002)
    posts = parts["Pier posts"].reshape(-1, 24, 3)
    assert len(posts) == 10
    for post in posts:
        x, _, z = post.mean(0)
        bed = sample(x, z, terrain)
        assert post[:, 1].min() < bed, ("floating pier", x, z, bed)
        beam = vertical(parts["Pier beams"], x, z)
        assert beam.min() <= post[:, 1].max() <= beam.max(), ("pier beam", x, z)
    x = np.linspace(-3.28, -1.72, 30)
    lip = -5.10 - sample(x, -17.23, terrain)
    assert 0 < lip.min() <= lip.max() < .17
    sill = parts["Pier sill"].reshape(-1, 3)
    assert sill[:, 1].min() < -5.10 - lip.max() and abs(sill[:, 1].max()+5.15) < .001
    print(f"Pier 1.56 x 7 m, 10 piles, beach approach {lip.min():.3f}..{lip.max():.3f} m OK")


def ground(chunks, fringe):
    vertices, faces, normals = map(np.vstack, zip(*chunks))
    x, y, z = vertices.T
    margin = np.minimum.reduce([x+20.9, 14.1-x, z+26.3, 13.7-z])
    # The outer 60 cm of the site blend into the non-uniform basin.
    for data, mask in [(SITE, margin > .5999), (LAKE, (margin < 0) & (z < 5.39))]:
        error = abs(y[mask] - sample(x[mask], z[mask], data))
        assert error.max() < .0001, ("terrain elevation", error.max())

    # Weld the exported tiles in plan, then check their heights, normals
    # and shared edges. A one-sided edge is allowed below opaque water.
    xy = np.rint(vertices[:, [0, 2]].astype(float)*10000).astype(np.int64)
    _, first, node = np.unique(xy[:, 0]*10000000 + xy[:, 1], return_index=True, return_inverse=True)
    assert np.max(abs(y-y[first[node]])) < .0001, "displaced ground seam"
    assert np.max(abs(normals-normals[first[node]])) < .0001, "split terrain normals"
    tri = node[faces]
    a, b = tri.ravel(), np.roll(tri, 1, axis=1).ravel()
    edges, count = np.unique(np.minimum(a, b)*len(y)+np.maximum(a, b), return_counts=True)
    a, b = first[edges//len(y)], first[edges % len(y)]
    bad = (count != 2) & (np.minimum(margin[a], margin[b]) > 0) & (np.maximum(y[a], y[b]) > -5.519)
    assert not bad.any(), ("open or overlapping terrain", vertices[a[bad]][:4])

    # Recover the baked site grid from vertices, without filling missing values.
    baked = np.full(SITE["height_m"].shape, np.nan)
    inside = margin > -.0001
    i = np.rint((x[inside]+20.9)*10).astype(int)
    j = np.rint((z[inside]+26.3)*10).astype(int)
    baked[j, i] = y[inside]
    assert np.isfinite(baked[SITE["height_m"] >= -5.4]).all(), "missing land vertices"
    terrain = dict(SITE, height_m=baked)
    fx, fy, fz, alpha = np.vstack(fringe).T
    core = (fx > -20.3) & (fx < 13.5) & (fz > -25.7)
    assert np.max(abs(fy[core] - sample(fx[core], fz[core]) - .0015)) < .0001
    assert np.max(abs(alpha[core] - sample(fx[core], fz[core], field="sand"))) < .0001
    assert abs(alpha[np.argmin((fx+2.5)**2 + (fz+8.)**2)]-.5) < .001
    assert abs(sample(-2.5, -18.5, terrain) + 5.4) < .005, "waterline"
    assert np.max(abs(sample(np.linspace(-11.21, -10.29, 11), -9.65, terrain)+4.08)) < .006
    assert np.max(abs(sample(np.linspace(-15.2, -13.1, 21), -15.4, terrain)+4.52)) < .005
    grid = np.fromfile(ASSETS/"lake.bin", dtype=[("h", "<i2"), ("walk", "u1")]).reshape(275, 361)
    j, i = np.nonzero(grid["walk"])
    delta = abs(grid["h"][j, i]/1000 - sample(i/10-20, 5.4-j/10, terrain))
    assert delta.max() < .0006, ("sand collision mismatch", delta.max())
    print(f"{len(faces)} terrain triangles, {len(delta)} sand samples, shore and seams OK")
    return terrain


def crossings(faces, edges):
    """Intersect triangle edges with opposing faces, including overhanging leaves."""
    origin, a, b = faces.swapaxes(0, 1)
    e1, e2 = (a-origin)[:, None], (b-origin)[:, None]
    start = edges.reshape(-1, 3)
    ray = np.roll(edges, 1, axis=1).reshape(-1, 3) - start
    offset = start[None] - origin[:, None]
    p, q = np.cross(ray[None], e2), np.cross(offset, e1)
    det = (e1*p).sum(2)
    with np.errstate(divide="ignore", invalid="ignore"):
        u, v, t = (offset*p).sum(2)/det, (ray[None]*q).sum(2)/det, (e2*q).sum(2)/det
    i, j = np.where((u >= 0) & (v >= 0) & (u+v <= 1) & (t >= 0) & (t <= 1))
    return start[j] + ray[j]*t[i, j, None]


def vegetation(points):
    x, y, z = np.vstack(points).T
    for key, _, x0, x1, z0, z1, floor in zones():
        height = {"shell": 3.46, "banya": 2.62, "cookhouse": 2.85}.get(key, 2.1)
        hit = (x > x0) & (x < x1) & (z > z0) & (z < z1) & (y > floor-.01) & (y < floor+height)
        assert not hit.any(), (key, "vegetation or rock", x[hit][0], y[hit][0], z[hit][0])
    beach = (z < -7.) & (z > -18.5)
    x, y, z = x[beach], y[beach], z[beach]
    clearance = y - sample(x, z)
    hit = (sample(x, z, field="sand") > .92) & (clearance > 0) & (clearance < 2.)
    assert not hit.any(), ("obstructed beach", x[hit][0], z[hit][0])
    print("No vegetation or rocks intruding into roofs, floors, walkways or open sand")


def main():
    parts = {k: {m: v[f] for m, v, f, _ in meshes(k)}
             for k in ({zone[0] for zone in zones()} - {"pier"}) | {"roof"}}
    roofs = {k: group["Standing seam"] for k, group in parts.items() if "Standing seam" in group}
    coast, planks, chunks, plants, fringe = {}, [], [], [], []
    offset = 0
    for key in ["forest-ground", "forest-trees", "forest-understory", "forest-flowers",
                "forest-rocks", "forest-windthrow", "nature/lake-shore"]:
        for mat, v, f, attr in meshes(key):
            if mat in ("Woodland earth", "Sand"):
                chunks.append((v, f.astype(np.int64)+offset, attr))
                offset += len(v)
            elif mat == "Sand fringe":
                fringe.append(np.column_stack([v, attr[:, 3]]))
            elif mat.startswith("Pier planks"):
                planks.append(v[f])
            elif mat.startswith("Pier "):
                coast[mat] = v if mat == "Pier posts" else v[f]
            elif mat != "Deck screws":
                mask = (abs(v[:, 0]) < 20) & (v[:, 2] > -25) & (v[:, 2] < 10) & (v[:, 1] < 5.5)
                if mask.any():
                    plants.append(v[mask])
                    for name, tiles in roofs.items():
                        lo, hi = tiles.min((0, 1)), tiles.max((0, 1))
                        if np.any(v.min(0) > hi) or np.any(v.max(0) < lo):
                            continue
                        t = v[f]
                        t = t[((t.min(1) <= hi) & (t.max(1) >= lo)).all(1)]
                        if len(t):
                            hits = np.vstack([crossings(tiles, t), crossings(t, tiles)])
                            assert not len(hits), ("roof collision", name, mat, hits[0])
    coast["Pier planks"] = np.vstack(planks)
    parts["pier"] = coast
    terrain = ground(chunks, fringe)
    structures(parts, terrain)
    pier(coast, terrain)
    vegetation(plants)


if __name__ == "__main__":
    main()
