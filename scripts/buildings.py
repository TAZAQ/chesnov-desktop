"""Bake the lakeside buildings from the metre plan. Run python scripts/buildings.py.

Author fixed geometry in site coordinates. Convert to the layout's local frames
only once at export. Moving leaves are authored directly in their hinge frames.
"""
import json
from io import BytesIO
from math import atan2, cos, hypot, pi, radians, sin
from random import Random

import numpy as np
from PIL import Image, ImageDraw

import cottage as c
from cottage import box, f, mat, quad


layout = {p["id"]: p for p in json.loads((c.root / "layout.json").read_text("utf8"))}
with np.load(c.root.parent / "source" / "site.npz") as site:
    heights = site["height_m"]
    xs, zs = site["x"], site["z"]

MID, LOW, COURT, SHELTER = -2.04, -4.08, -4.52, -4.28
charcoal = lambda: mat("Graphite", "303938", .36, .34)
brass = lambda: mat("Brass", "dbaa67", .72, .3)
linen = lambda: mat("Linen", "f1e7ce", rough=.89)
warm = lambda: mat("Warm inset", "ffebbe", emit=[1., .56, .23])


def finish(key, local=False):
    part = layout[key]
    if not local:
        angle = radians(-part["yaw"])
        for points, normals, _ in f.batches.values():
            points[:] = [c.rot(f.add(p, part["at"], -1), angle) for p in points]
            normals[:] = [c.rot(n, angle) for n in normals]
    for (node, material), (v, n, idx) in f.batches.items():
        assert len(v) == len(n) == len(f.texcoords[node, material]), key
        assert np.isfinite(v).all() and np.isfinite(n).all(), key
        assert 0 <= min(idx)[0] <= max(idx)[0] < len(v), key
    for image in f.doc.get("images", []):
        if "uri" in image:
            assert (c.root / "house" / image["uri"]).is_file(), image
    f.doc["asset"]["generator"] = "Chesnov buildings"
    c.finish(part["model"])


def grain(name, tint, texture="oak_veneer_01", size="1k", rough=.57):
    if name not in c.palette:
        m = mat(name, tint, rough=rough, tex=f"{texture}_diff_{size}.jpg")
        images, textures = f.doc["images"], f.doc["textures"]
        f.doc["materials"][m]["normalTexture"] = dict(index=len(textures), scale=.54)
        textures.append(dict(source=len(images)))
        images.append(dict(uri=f"../textures/{texture}_nor_gl_{size}.jpg"))
    return c.palette[name]


def timber():
    return grain("Chestnut", "b8845b")


def pine():
    return grain("Birch veneer", "f6d5aa")


def plaster():
    return grain("Limewash", "fff7e9", "white_plaster_02", rough=.88)


def ground(x, z):
    # The grid is regular within the site. Bilinear heights match the paving.
    i = np.interp(x, xs, np.arange(len(xs)))
    j = np.interp(z, zs, np.arange(len(zs)))
    a, b = min(int(i), len(xs)-2), min(int(j), len(zs)-2)
    return float([1-j+b, j-b] @ heights[b:b+2, a:a+2] @ [1-i+a, i-a])


def column(x, z, top, size=.20):
    bottom = min(ground(x+sx*size, z+sz*size)
                 for sx in (-.5, .5) for sz in (-.5, .5)) - .21
    if top <= bottom:
        return
    box(timber(), (x, (top+bottom)/2, z), (size, top-bottom, size))
    box(charcoal(), (x, top-.058, z), (size+.018, .112, size+.018))


def beam(m, a, b, depth, width):
    dx, dy, dz = f.add(b, a, -1)
    run = hypot(dx, dz)
    box(m, f.add(a, (dx, dy, dz), .5), (hypot(run, dy), depth, width),
        yaw=atan2(-dz, dx), roll=atan2(dy, run))


def tube(m, a, b, r, end=None, n=9):
    """Turned wood or metal with a sharp rim and planar UVs on each cap."""
    end = r if end is None else end
    axis = f.unit(f.add(b, a, -1))
    length = hypot(*f.add(b, a, -1))
    x = f.unit(f.cross(axis, f.X if abs(axis[0]) < .9 else f.Z))
    y = f.cross(axis, x)
    verts, normals, indices = f.batches[f.node, m]
    uv = f.texcoords[f.node, m]
    first = len(verts)
    circle = [(cos(2*pi*i/n), sin(2*pi*i/n)) for i in range(n)]
    for i, (u, v) in enumerate(circle + circle[:1]):
        ray = tuple(u*dx+v*dy for dx, dy in zip(x, y))
        normal = f.unit(f.add(ray, axis, (r-end)/length))
        verts.extend((f.add(a, ray, r), f.add(b, ray, end)))
        normals.extend((normal, normal))
        s = 2*pi*r*i/n
        uv.extend(((s, 0), (s, length)))
        if i:
            j = first+2*i
            indices.extend((k,) for k in (j-2, j, j+1, j-2, j+1, j-1))
    for side, radius in enumerate((r, end)):
        base = len(verts)
        normal = tuple((2*side-1)*t for t in axis)
        for i, (u, v) in enumerate(circle):
            verts.append(verts[first+2*i+side])
            normals.append(normal)
            uv.append((u*radius, v*radius))
        for i in range(1, n-1):
            indices.extend((k,) for k in (base, base+i+1-side, base+i+side))


def line(m, r, *points):
    for a, b in zip(points, points[1:]):
        tube(m, a, b, r, n=7)


def soft(m, p, size, e=.36, tilt=0., n=12, rings=6, yaw=0.):
    # Close the seam exactly and use one triangle per sector at the poles.
    vertices, _, indices = f.batches[f.node, m]
    first, start = len(vertices), len(indices)
    c.soft(m, p, size, e, tilt, n, rings, yaw)
    for j in range(rings+1):
        k = first+j*(n+1)
        vertices[k+n] = vertices[k]
        if j in (0, rings):
            center = f.add(p, c.rot((0, (j/rings-.5)*size[1], 0), yaw, tilt))
            vertices[k:k+n+1] = [center]*(n+1)
    indices[start:start+6*n] = [v for i, v in enumerate(indices[start:start+6*n]) if i%6 >= 3]
    indices[-6*n:] = [v for i, v in enumerate(indices[-6*n:]) if i%6 < 3]


def floor(x0, x1, z0, z1, y):
    oak = grain("Smoked oak", "ffe5cb", "plank_flooring_04", "2k", .49)
    box(oak, ((x0+x1)/2, y-.09, (z0+z1)/2), (x1-x0, .18, z1-z0))
    for x in np.linspace(x0+.18, x1-.18, 1+round((x1-x0)/1.52)):
        box(timber(), (x, y-.26, (z0+z1)/2), (.17, .16, z1-z0))
        for z in np.linspace(z0+.22, z1-.22, 1+round((z1-z0)/2.05)):
            column(float(x), float(z), y-.34)


def wall(axis, plane, a, b, base, height, openings=(), outside=0, finish=None, clad_to=None):
    """Runs along X or Z. Each opening is (start, end, sill, head) above floor."""
    finish = plaster() if finish is None else finish
    thick = .14 if outside else .12

    def slab(m, lo, hi, bottom, top, depth, shift=0.):
        if hi <= lo or top <= bottom:
            return
        pt = ((lo+hi)/2, base+(top+bottom)/2, plane+shift)
        dims = (hi-lo, top-bottom, depth)
        box(m, pt if axis == "x" else pt[::-1], dims if axis == "x" else dims[::-1])

    def fill(lo, hi, bottom, top):
        if hi <= lo or top <= bottom:
            return
        if bottom == 0:
            slab(timber(), lo, hi, 0, .092, thick)
        slab(finish, lo, hi, max(.092, bottom), top, thick)
        if outside:
            edge = hi if clad_to is None else min(hi, clad_to)
            slab(timber(), lo, edge, bottom, top, .024, outside*(thick/2+.012))
            for u in np.arange(lo+.072, edge-.022, .225):
                slab(pine(), u-.017, u+.017, bottom, top, .027, outside*(thick/2+.0375))

    prev = a
    for lo, hi, sill, head in openings:
        assert prev <= lo < hi <= b and 0 <= sill < head < height
        # Fit the whole casing into the wall cutout, including the reveal.
        # Only the lining reaches each jamb and the underside of the head.
        left, right = max(prev, lo-.042), min(b, hi+.042)
        fill(prev, left, 0, height)
        fill(left, right, 0, sill-.043)
        fill(left, right, head+.056, height)
        slab(timber(), left, lo, sill, head, thick+.045)
        slab(timber(), hi, right, sill, head, thick+.045)
        slab(timber(), left, right, head, head+.056, thick+.045)
        if sill:
            slab(pine(), left, right, sill-.043, sill, .28)
            for y in (sill, head-.05):
                slab(charcoal(), lo, hi, y, y+.05, .082)
            n = max(1, round((hi-lo)/1.25))
            for u in np.linspace(lo+.023, hi-.023, n+1):
                slab(charcoal(), u-.023, u+.023, sill+.05, head-.05, .085)
            slab(c.glass(), lo+.044, hi-.044, sill+.04, head-.04, .005)
        prev = right
    fill(prev, b, 0, height)


def roof(x0, x1, z0, z1, y, rise, eave, close=True):
    middle, half = (x0+x1)/2, (x1-x0)/2
    z = (z0+z1)/2
    a = atan2(rise, half)
    w, length = (half+eave)/cos(a), z1-z0+eave*2
    zinc = mat("Standing seam", "344041", .40, .49)
    if close:
        box(pine(), (middle, y+.04, z), (x1-x0-.04, .08, z1-z0-.14))
        for facing, end in [(-1, z0), (1, z1)]:
            top = (middle, y+rise, end)
            p, q = (middle+facing*half, y, end), (middle-facing*half, y, end)
            quad(timber(), top, q, (middle, y, end), p, normal=(0., 0., facing))
            f.texcoords[f.node, timber()][-4:] = [(half, 0), (0, rise), (half, rise), (2*half, rise)]
            box(timber(), (middle, y, end), (x1-x0, .16, .14))
            box(pine(), (middle, y+rise/2, end), (.14, rise, .12))
    for sign in (-1, 1):
        def place(m, d, h, z, size):
            p = f.add((middle, y+rise, z), c.rot((sign*d, h, 0), roll=-sign*a))
            box(m, p, size, roll=-sign*a)
        place(timber(), w/2, .039, z, (w, .078, length))
        place(zinc, w/2, .0975, z, (w, .039, length))
        for d in np.arange(.24, w, .46):
            place(zinc, d, .131, z, (.022, .028, length))
        for edge in (z-length/2-.038, z+length/2+.038):
            place(pine(), (w+.018)/2, .075, edge, (w+.018, .15, .076))
        place(charcoal(), w, .017, z, (.069, .203, length+.11))
    box(zinc, (middle, y+rise+.08, z), (.16, .16, length+.17))


def light(x, y, z, ceiling, radius=.18):
    tube(charcoal(), (x, y+.08, z), (x, ceiling-.036, z), .009)
    tube(charcoal(), (x, ceiling-.036, z), (x, ceiling, z), .075, n=12)
    tube(charcoal(), (x, y, z), (x, y+.16, z), radius, radius*.35, 18)
    tube(warm(), (x, y-.012, z), (x, y+.002, z), radius*.92, n=18)


def door(key, glass, handle):
    c.begin()
    thickness, h, width = layout[key]["body"]["size"]
    r = width/2
    for side in (-1, 1):
        box(timber(), (0, h/2, (r-.052)*side), (thickness, h, .104))
    clear = width-.208
    for y in (.075, h-.075):
        box(timber(), (0, y, 0), (thickness, .15, clear))
    top = .74 if glass else h-.15
    if glass:
        box(c.glass(), (0, (top+h-.15)/2, 0), (.007, h-.15-top, clear))
        box(timber(), (0, top-.048, 0), (.054, .096, clear))
        top -= .096
    # A single dark backing shows through the open joints on both sides.
    quad(charcoal(), (0, .15, clear/2), (0, .15, -clear/2),
         (0, top, -clear/2), (0, top, clear/2))
    pitch = clear/7
    for i in range(-3, 4):
        box(pine(), (0, (top+.15)/2, i*pitch), (.039, top-.15, pitch-.0035))
    for side in (-1, 1):
        at = side * handle
        z = .114-r
        for y in (.91, 1.16):
            tube(charcoal(), (side*(.0035 if glass else .014), y, z), (at, y, z), .016)
        tube(pine() if key == "steam-door" else brass(),
             (at, .87, z), (at, 1.20, z), .017, n=12)
    finish(key, local=True)


def sliders():
    c.begin()
    w, h, d = layout["slider-left"]["body"]["size"]
    for side in (-1, 1):
        box(charcoal(), ((w-.05)*side/2, h/2, 0), (.05, h, d))
        box(charcoal(), (0, h/2+(h-.071)*side/2, 0), (w-.10, .071, d))
        x = w/2-.025
        for y in (.94, 1.31):
            tube(brass(), (x, y, 0), (x, y, side*.077), .011)
        tube(brass(), (x, .924, side*.077), (x, 1.33, side*.077), .014)
    box(c.glass(), (0, h/2, 0), (w-.099, h-.14, .005))
    finish("slider-left", local=True)


def platform(x0, x1, z0, z1, y):
    boards = grain("Larch decking", "f7d8b8", "wood_floor_deck")
    x, z = (x0+x1)/2, (z0+z1)/2
    w, d = x1-x0, z1-z0
    count = round(d/.156)
    box(timber(), (x, y-.06, z), (w, .020, d))
    for i in range(count):
        box(boards, (x, y-.025, z0+(i+.5)*d/count), (w, .05, d/count-.004))
    for edge in (x0+.056, x1-.056):
        box(timber(), (edge, y-.14, z), (.112, .14, d))
    for edge in (z0+.11, z1-.11):
        box(timber(), (x, y-.167, edge), (w-.224, .154, .155))
    rows = np.linspace(z0+.22, z1-.22, 2+int(d/2.5))
    brace = min(.68, .4*(rows[1]-rows[0]))
    for u in np.linspace(x0+.20, x1-.20, 2+int(w/1.82)):
        box(timber(), (u, y-.16, z), (.146, .18, d))
        for v in rows:
            u, v = float(u), float(v)
            column(u, v, y-.25, .228)
            if y-ground(u, v) > 1.15:
                beam(timber(), (u, y-.97, v), (u, y-.23, v+(brace if v < z else -brace)),
                     .116, .117)


def railing(a, b, start=True, end=True):
    delta = f.add(b, a, -1)
    length = hypot(delta[0], delta[2])
    n = max(1, round(length/1.33))
    for i in range(n+1):
        if (i == 0 and not start) or (i == n and not end):
            continue
        x, y, z = f.add(a, delta, i/n)
        box(charcoal(), (x, y+.425, z), (.058, 1.08, .058))
        box(charcoal(), (x, y+.0255, z), (.08, .061, .08))
    # Corners share their post. Stop the returning rail at the long rail.
    for h, width, depth in [(.18, .014, .014), (.41, .014, .014), (.64, .014, .014),
                            (.85, .014, .014), (.988, .093, .058)]:
        p = a if start else f.add(a, delta, width/(2*length))
        # A narrower run on the stairs slips into the landing rail.
        beam(pine() if h == .988 else charcoal(), f.add(p, f.Y, h), f.add(b, f.Y, h),
             depth, width*.92 if delta[1] else width)


def flight(x, y, z, along_x):
    def at(run, across, height):
        return (x-run, y+height, z+across) if along_x else (x+across, y+height, z-run)

    def step(material, run, depth, level, height):
        size = (depth, height, 1.5) if along_x else (1.5, height, depth)
        box(material, at(run, 0, level-height/2), size)

    # The twelfth riser ends on the landing or the sand.
    for i in range(12):
        depth = .166 + (.13 if i == 11 and not along_x else 0)
        step(timber(), i*.30+.009, .018, -i*.17-.004, depth)
        if i < 11:
            step(timber(), i*.30+.15, .30, -(i+1)*.17-.042, .02)
            for offset in (.0715, .2185):
                step(pine(), i*.30+offset, .143, -(i+1)*.17, .042)
            step(charcoal(), i*.30+.295, .01, -(i+1)*.17+.002, .044)
    for side in (-.68, 0., .68):
        beam(timber(), at(0, side, -.275), at(3.30, side, -2.146), .213, .115)
        u, h, v = at(1.65, side, -1.32)
        column(u, v, h)
    for side in (-.70, .70):
        railing(at(0, side, 0.), at(3.30, side, MID))


def decks():
    c.begin()
    platform(-4.5, 4.5, -6., -2., 0)
    railing((-4.44, 0, -5.94), (4.44, 0, -5.94))
    for x, u, v in [(-4.44, -4.82, -2.24), (4.44, -4.70, -2.99)]:
        railing((x, 0, -5.94), (x, 0, u), start=False)
        railing((x, 0, v), (x, 0, -2.12))
    finish("deck")

    c.begin()
    platform(4.5, 6.5, -4.75, -2.95, 0)
    for z in (-4.70, -2.99):
        railing((4.44, 0, z), (6.38, 0, z), start=False)
    platform(-6.7, -4.5, -4.88, -2.12, 0)
    for z in (-4.82, -2.24):
        railing((-4.44, 0, z), (-6.7, 0, z), start=False)
    railing((-6.7, 0, -2.24), (-6.7, 0, -3.25), start=False, end=False)
    flight(-6.7, 0, -3.95, True)
    platform(-13, -10, -6.35, -3.2, MID)
    platform(-13, -11.50, -7.70, -6.35, MID)
    railing((-12.88, MID, -3.25), (-10., MID, -3.25), end=False)
    railing((-10.05, MID, -4.65), (-10.05, MID, -6.35), start=False, end=False)
    railing((-11.55, MID, -6.38), (-11.55, MID, -7.65))
    railing((-11.55, MID, -7.65), (-12.88, MID, -7.65), start=False)
    flight(-10.75, MID, -6.35, False)
    finish("crossings")


def picture(name, x, y, z, width, height):
    # Two small woodcut prints embedded with their frames. Runtime imports
    # replace only the print material and keep the original UV rectangle.
    paper = mat(name, "ffffff", rough=.91)
    rng = Random(name)
    im = Image.new("RGB", (512, 640), "#f2dfbe")
    ink = ImageDraw.Draw(im)
    u = rng.randrange(142, 371)
    ink.ellipse((u-74, 65, u+74, 213), fill="#cb6338")
    for k, color in enumerate(("#c89675", "#78978f", "#41645e", "#173e3f")):
        y0, a = 183+100*k, rng.uniform(0, 3)
        edge = [(i, y0+57*sin(a+i*.014)+21*cos(i*.023-a)+rng.randrange(4)) for i in range(512)]
        ink.polygon([(0, 640), *edge, (512, 640)], fill=color)
        for i, j in edge[::8]:
            h = rng.randrange(10, 25)*(k+1)
            for f0 in (0, .22, .45):
                b = j-h*.98+f0*h
                ink.polygon([(i, b), (i-h*.12, b+h*.56), (i+h*.12, b+h*.56)], fill=color)
    buf = BytesIO()
    im.save(buf, format="PNG")
    index = len(f.doc["bufferViews"])
    f.doc["bufferViews"].append(dict(buffer=0, byteOffset=len(f.blob), byteLength=buf.tell()))
    f.blob.extend(f.pad(buf.getvalue()))
    textures, images = f.doc.setdefault("textures", []), f.doc.setdefault("images", [])
    f.doc["materials"][paper]["pbrMetallicRoughness"]["baseColorTexture"] = dict(index=len(textures))
    textures.append(dict(source=len(images)))
    images.append(dict(bufferView=index, mimeType="image/png"))
    box(timber(), (x+.06, y, z), (.113, height+.18, width+.18))
    box(linen(), (x+.005, y, z), (.008, height+.127, width+.127))
    c.label(paper, x, y, z, width, height, yaw=-pi/2)


def house():
    c.begin()
    floor(-4.50, 4.50, -2., 8.7, 0)
    floor(4.5, 5.4, 6., 8.7, 0)
    wall("x", 8.77, -4.64, 5.54, 0, 3.46, outside=1)
    wall("z", -4.57, -2., 8.70, 0, 3.46,
         [(-1.22, 4.76, 2.32, 3.04), (5.98, 7.44, 1., 2.5)], -1)
    wall("z", 4.57, -2., 6., 0, 3.46, outside=1, clad_to=5.836)
    wall("x", 5.93, 4.64, 5.54, 0, 3.46, outside=-1)
    wall("z", 5.47, 6., 8.70, 0, 3.46, [(6.22, 8.20, .78, 2.78)], 1)
    box(timber(), (-4.32, 2.04, 2.82), (.36, .063, 1.45))
    for z in (2.27, 3.37):
        beam(charcoal(), (-4.49, 1.78, z), (-4.20, 2.015, z), .026, .039)
    picture("Art print", 4.39, 2., .20, 1.12, 1.47)
    finish("shell")

    c.begin()
    roof(-4.69, 4.69, -2.04, 8.89, 3.46, 1.48, .57)
    # The bay extends past the eastern eave. Its cap tucks under the main roof.
    box(pine(), (5.155, 3.495, 7.355), (.97, .07, 3.27))
    box(charcoal(), (5.16, 3.62, 7.35), (1.49, .067, 3.55), roll=-.10)
    finish("roof")

    c.begin()
    for side in (-1, 1):
        for x in (1.458, 3.025, 4.46):
            box(charcoal(), (x*side, 1.30025, -2.015), (.061, 2.4905, .08))
        box(c.glass(), (2.963*side, 1.29, -2.015), (3.014, 2.52, .005))
    for y in (.0275, 2.573, 3.40):
        box(charcoal(), (0, y, -2.015), (9., .055, .108))
    for i in range(-3, 4):
        box(charcoal(), (1.484*i, 2.986, -2.015), (.053, .81, .083))
    box(c.glass(), (0, 2.984, -2.015), (8.95, .805, .005))
    box(timber(), (0, 3.41, -1.995), (9.13, .146, .238))
    box(charcoal(), (0, 2.58, -1.874), (6.10, .076, .105))
    finish("windows")


def floor_lamp(x, z):
    tube(charcoal(), (x, 0., z), (x, .045, z), .15, n=18)
    tube(brass(), (x, .045, z), (x, 1.56, z), .011)
    tube(mat("Lantern diffuser", "ffe5bb", emit=[1., .57, .3]),
         (x, 1.32, z), (x, 1.68, z), .225, .165, 20)
    for y, r in [(1.326, .226), (1.68, .166)]:
        tube(brass(), (x, y, z), (x, y+.011, z), r, n=20)


def legs(x, y, z, w, h, d, radius=.025):
    for i in (-w/2, w/2):
        for j in (-d/2, d/2):
            tube(charcoal(), (x+i, y, z+j), (x+i*.93, y+h, z+j*.93), radius, n=8)


def rooms():
    c.begin()
    wall("x", 5.135, -4.50, -1.402, 0, 3.46, [(-2.556, -1.428, 0., 2.37)])
    wall("z", -1.342, 5.075, 8.7, 0, 3.46)
    picture("Bedroom art", -1.487, 1.83, 6.57, .899, .974)
    floor_lamp(-3.988, 5.66)
    for x in (-4.105, -2.055):
        legs(x, 0., 8.12, .324, .19, .32, .016)
        box(timber(), (x, .358, 8.12), (.463, .346, .402))
        box(pine(), (x, .529, 8.12), (.477, .04, .442))
        for y in (.272, .428):
            box(pine(), (x, y, 7.909), (.436, .15, .026))
            box(brass(), (x, y, 7.883), (.126, .012, .032))
    for i in range(-18, 19):
        box(timber(), (i*.082, 1.73, 8.68), (.057, 3.45, .039))
    box(timber(), (0, .509, 8.43), (2.48, .082, .39))
    box(charcoal(), (0, .595, 8.39), (1.248, .09, .11))
    box(charcoal(), (0, 1.621, 8.578), (2.46, 1.402, .106))
    box(mat("Off screen", "131c22", .27, .23), (0, 1.623, 8.524), (2.425, 1.36, .006))
    box(warm(), (.069, .936, 8.52), (.007, .006, .004))
    light(0., 2.59, 6.53, 3.46)
    finish("wing")


def library():
    c.begin()
    rng = Random(231)
    box(timber(), (4.38, 1.14, 8.678), (1.86, 2.28, .036))
    for x in (3.47, 4.38, 5.29):
        box(timber(), (x, 1.14, 8.49), (.04, 2.28, .34))
    for x in (3.925, 4.835):
        box(pine(), (x, .2335, 8.50), (.87, .467, .32))
    covers = [mat("Cloth "+rgb, rgb, rough=.78)
              for rgb in ["bf634a", "517168", "d7bb93", "37454d", "874d39"]]
    for i in range(6):
        h = .485+.355*i
        for x in (3.925, 4.835):
            box(pine(), (x, h, 8.49), (.87, .036, .34))
        if i == 5:
            break
        for start in (3.5, 4.41):
            x = start+.018
            while x < start+rng.uniform(.49, .794):
                w, t, z = rng.uniform(.033, .066), rng.uniform(.203, .30), rng.uniform(8.35, 8.4)
                box(rng.choice(covers), (x+w/2, h+.018+t/2, z+.10), (w, t, .2))
                box(brass(), (x+w/2, h+t-.026, z), (w*.86, .005, .005))
                x += w+.003
    box(timber(), (4.225, .455, 4.11), (.49, .64, 2.32))
    box(pine(), (4.225, .788, 4.11), (.52, .044, 2.34))
    legs(4.225, 0., 4.11, .33, .16, 2.12)
    for j in range(4):
        z = 3.24+.58*j
        box(pine(), (3.974, .45, z), (.025, .588, .57))
        tube(brass(), (3.95, .636, z), (3.976, .636, z), .021)
    floor_lamp(4.11, 6.34)
    x, z, a = 4.785, 6.71, -1.14
    def chair(m, local, dims, tilt=0.):
        soft(m, f.add((x, 0., z), c.rot(local, a)), dims, .29, tilt, 16, 7, a)
    legs(x, .0, z, .54, .23, .47)
    chair(covers[1], (0., .245, 0.), (.81, .165, .74))
    chair(covers[1], (0., .61, -.266), (.80, .689, .187), -.10)
    chair(covers[1], (0., .36, .086), (.63, .16, .582))
    chair(linen(), (0., .617, -.14), (.59, .39, .142), -.13)
    for sign in (-1, 1):
        chair(covers[1], (.356*sign, .414, 0.), (.139, .41, .747))
    for y0, y1, r in [(0, .04, .17), (.04, .55, .033), (.55, .59, .20)]:
        tube(pine(), (5.12, y0, 7.53), (5.12, y1, 7.53), r, n=20)
    finish("library")


def cookhouse():
    c.begin()
    floor(-17.8, -13., -7.95, -3.05, MID)
    wall("x", -7.88, -17.8, -13., MID, 2.85, [(-16.44, -13.48, .94, 2.46)], -1)
    wall("x", -3.12, -17.8, -13., MID, 2.85, [(-16.18, -13.60, 1.22, 2.46)], 1)
    wall("z", -17.73, -7.81, -3.19, MID, 2.85, outside=-1)
    wall("z", -13.07, -7.81, -3.19, MID, 2.85,
         [(-7.65, -6.28, .84, 2.24), (-6.12, -4.88, 0., 2.26)], 1)
    roof(-17.87, -12.93, -8.01, -2.99, MID+2.85, .89, .39)
    light(-14.94, -.10, -4.21, MID+2.85, .236)
    # Keep knee room free at the ends, where the dining chairs face one another.
    x, z = -14.94, -4.21
    legs(x, MID, z, 1.04, .71, .59, .036)
    box(timber(), (x, MID+.69, z), (1.10, .09, .64))
    box(pine(), (x, MID+.735, z), (1.48, .05, .82))
    upholstery = mat("Forest felt", "456158", rough=.92)
    for sign in (-1, 1):
        cx = x+.98*sign
        legs(cx, MID, z, .37, .41, .37)
        soft(upholstery, (cx, MID+.424, z), (.456, .082, .46), .24)
        for side in (-.188, .188):
            beam(timber(), (cx+sign*.181, MID+.35, z+side),
                 (cx+sign*.235, MID+.84, z+side), .042, .037)
        soft(upholstery, (cx+sign*.217, MID+.756, z), (.079, .255, .458), .27)
    for dx in (-.63, .63):
        box(timber(), (x+dx, MID+.2, -3.437), (.072, .40, .40))
    soft(upholstery, (x, MID+.42, -3.437), (1.55, .1, .46), .22)
    soft(upholstery, (x, MID+.676, -3.252), (1.55, .485, .098), .25, .085)
    # Low fruit bowl and two cups, leaving both table ends usable.
    tube(c.white(), (x, MID+.76, z), (x, MID+.838, z), .073, .148, 18)
    for i, color in enumerate(("9c3634", "e2ad55", "bf5442")):
        angle = i*2*pi/3
        px, pz = x+cos(angle)*.066, z+sin(angle)*.066
        soft(mat("Apple "+color, color), (px, MID+.87, pz), (.108, .096, .112), .83)
        tube(timber(), (px, MID+.91, pz), (px+.008, MID+.935, pz), .004)
    for sign in (-1, 1):
        u, v = x+.466*sign, z-.247
        tube(c.white(), (u, MID+.76, v), (u, MID+.851, v), .035, .043, 16)
        tube(charcoal(), (u, MID+.851, v), (u, MID+.852, v), .038, n=16)
        line(c.white(), .007, (u+.032, MID+.83, v), (u+.065, MID+.828, v),
             (u+.065, MID+.787, v), (u+.032, MID+.784, v))
    finish("cookhouse")


def kitchen():
    c.begin()
    fronts = mat("Spruce lacquer", "57716a", rough=.39)
    stone = grain("Pale quartz", "f7f4e7", "grey_plaster_02", rough=.36)
    black, steel = charcoal(), c.steel()
    def slab(m, x, y, z, w, h, d):
        box(m, (x, MID+y, z), (w, h, d))

    def pulls(y, z, length=.229, x=-16.953):
        for end in (-1, 1):
            slab(brass(), x-.012, y, z+length*.39*end, .039, .017, .017)
        slab(brass(), x+.016, y, z, .014, .014, length)

    # Fridge, drawers, double basin cupboard, dishwasher, oven and hob.
    slab(black, -17.34, .074, -5.47, .54, .147, 4.42)
    slab(fronts, -17.347, 1.156, -3.604, .612, 2.09, .702)
    for y, h in [(.41, .60), (1.462, 1.483)]:
        slab(steel, -17.009, y, -3.604, .066, h, .695)
    slab(black, -16.959, 1.146, -3.885, .044, .655, .042)
    slab(fronts, -17.34, .497, -5.83, .57, .746, 3.72)
    for y in (.238, .486, .734):
        slab(pine(), -17.024, y, -4.346, .057, .239, .769)
        pulls(y+.078, -4.346, x=-16.97)
    for z in (-5.008, -5.565):
        slab(fronts, -17.024, .488, z, .057, .734, .547)
        pulls(.774, z, x=-16.97)
    slab(steel, -17.023, .493, -6.181, .063, .735, .678)
    slab(black, -16.986, .804, -6.181, .017, .109, .672)
    pulls(.736, -6.181, .451)
    slab(black, -17.012, .49, -7.114, .086, .746, 1.166)
    slab(steel, -16.966, .783, -7.114, .022, .14, 1.13)
    slab(mat("Enamel glass", "152729", .2, .14), -16.965, .383, -7.114, .022, .445, .939)
    pulls(.653, -7.114, .77, x=-16.93)
    for dz in (-.442, -.30, .30, .442):
        tube(black, (-16.96, MID+.783, -7.114+dz), (-16.91, MID+.783, -7.114+dz), .038)
    # The worktop has an actual cut-out so the sink has depth in close views.
    for a, b in [(-7.70, -5.676), (-4.906, -3.96)]:
        slab(stone, -17.31, .895, (a+b)/2, .70, .05, b-a)
    for x, w in [(-17.598, .124), (-17.011, .102)]:
        slab(stone, x, .895, -5.291, w, .05, .77)
    slab(steel, -17.299, .876, -5.291, .474, .008, .77)
    for x in (-17.535, -17.063):
        slab(steel, x, .902, -5.291, .012, .062, .762)
    for z in (-5.678, -4.904):
        slab(steel, -17.299, .902, z, .49, .062, .012)
    tube(black, (-17.318, MID+.879, -5.285), (-17.318, MID+.882, -5.285), .04)
    line(steel, .018, (-17.582, MID+.92, -5.291), (-17.582, MID+1.249, -5.291),
         (-17.36, MID+1.249, -5.291), (-17.36, MID+1.18, -5.291))
    slab(black, -17.30, .931, -7.114, .59, .022, .83)
    for z in (-6.93, -7.30):
        for x in (-17.43, -17.16):
            tube(steel, (x, MID+.942, z), (x, MID+.944, z), .111, n=20)
            tube(black, (x, MID+.944, z), (x, MID+.946, z), .105, n=20)
    for i in range(5):
        z = -4.232-.553*i
        slab(pine(), -17.479, 1.862, z, .35, .687, .544)
        slab(fronts, -17.287, 1.862, z, .035, .682, .54)
        pulls(1.562, z, .172, -17.249)
    slab(warm(), -17.345, 1.514, -5.335, .031, .012, 2.71)
    slab(steel, -17.332, 1.654, -7.105, .61, .095, .95)
    slab(steel, -17.51, 2.24, -7.105, .285, 1.082, .53)
    # Enamel kettle on the free end. The broad span over the dishwasher is clear.
    soft(c.white(), (-17.388, MID+1.045, -4.24), (.263, .25, .259), .61)
    tube(black, (-17.388, MID+1.163, -4.24), (-17.388, MID+1.191, -4.24), .066)
    tube(steel, (-17.388, MID+1.022, -4.32), (-17.364, MID+1.14, -4.44), .052, .029)
    line(black, .016, (-17.388, MID+1.13, -4.14), (-17.388, MID+1.122, -4.05),
         (-17.388, MID+.995, -4.05), (-17.388, MID+.995, -4.14))
    finish("kitchen")


def banya():
    c.begin()
    floor(6.5, 11.8, -5., -.40, 0)
    cedar = pine()
    wall("x", -4.93, 6.5, 11.8, 0, 2.62, [(7., 8.76, 1.1, 2.29),
         (10.08, 11.32, 1.94, 2.33)], -1, cedar)
    wall("x", -.47, 6.5, 11.8, 0, 2.62, [(8.6, 10.77, 1.47, 2.10)], 1, cedar)
    wall("z", 6.57, -4.86, -.54, 0, 2.62, [(-4.34, -3.10, 0., 2.27)], -1, cedar)
    wall("z", 11.73, -4.86, -.54, 0, 2.62, outside=1, finish=cedar)
    wall("z", 9.57, -4.86, -2.16, 0, 2.62, [(-4.38, -3.36, 0., 2.128)], finish=cedar)
    wall("x", -2.10, 9.51, 11.66, 0, 2.62, finish=cedar)
    wall("x", -2.52, 6.64, 9.51, 0, 2.62, [(7.89, 8.91, 0., 2.128)], finish=cedar)
    roof(6.45, 11.85, -5.05, -.35, 2.62, 1.02, .38)
    light(8.05, 2.26, -3.65, 2.62)
    light(10.68, 2.25, -3.55, 2.62)
    box(warm(), (10.92, 1.90, -1.88), (.199, .339, .089))
    for i in range(5):
        box(timber(), (10.92, 1.716+i*.092, -1.925), (.246, .047, .054))
    for x, z, w, h, depth, count in [(8.17, -4.655, 1.20, .46, .42, 4),
                                      (9.75, -.95, 3.64, .86, .8, 8)]:
        for i in range(count):
            v = z-depth*.5+(i+.5)*depth/count
            box(cedar, (x, h-.026, v), (w, .052, depth/count-.007))
        for u in np.linspace(x-w/2+.116, x+w/2-.116, round(w/1.1)+1):
            box(timber(), (u, h/2-.025, z), (.092, h-.05, depth-.053))
        if h > .50:
            for i in range(4):
                box(timber(), (x, h+.152+i*.115, z+.36), (w, .084, .054))
    for i in range(4):
        u = 6.87+.263*i
        tube(brass(), (u, 1.674, -2.58), (u, 1.70, -2.695), .019)
    for i, u in enumerate((6.87, 7.396)):
        soft(linen(), (u, 1.343, -2.656), (.211, .708, .065), .33)
        box(charcoal(), (u, 1.097, -2.69), (.206, .019, .008))
    # Firebox, stone basket and insulated flue.
    x, z = 7.26, -1.69
    box(charcoal(), (x, .052, z), (.78, .104, .76))
    box(charcoal(), (x, .578, z), (.66, .948, .664))
    box(c.steel(), (x+.336, .485, z), (.026, .449, .524))
    box(mat("Hearth glass", "4a231b", rough=.22, emit=[.18, .026, .003]),
        (x+.353, .485, z), (.017, .353, .425))
    tube(charcoal(), (x+.375, .318, z+.188), (x+.375, .639, z+.188), .013)
    for y0, y1, r in [(1., 2.49, .102), (2.49, 3.82, .135), (3.82, 3.894, .21)]:
        tube(charcoal(), (7.07, y0, -1.57), (7.07, y1, -1.57), r, n=16)
    stone = grain("Sauna stones", "73695b", "grey_plaster_02")
    rng = Random(82)
    for i in range(4):
        for j in range(4):
            u, v = x-.24+i*.16, z-.24+j*.16
            soft(stone, (u, rng.uniform(1.056, 1.111), v),
                 (.197, .159, .20), .74, rng.uniform(-.42, .42), 8, 4)
    finish("banya")


def bath():
    c.begin()
    tile = grain("Soapstone", "c0ccc4", "grey_plaster_02", rough=.38)
    box(charcoal(), (10.645, .008, -3.51), (2.03, .014, 2.70))
    for i in range(5):
        for j in range(7):
            box(tile, (9.63+(i+.5)*.406, .017, -4.86+(j+.5)*2.7/7),
                (.403, .004, 2.7/7-.003))
    steel, porcelain = c.steel(), c.white()
    soft(porcelain, (10.13, .222, -2.55), (.324, .41, .47))
    soft(porcelain, (10.13, .392, -2.64), (.41, .143, .622))
    soft(porcelain, (10.13, .537, -2.31), (.389, .525, .177), .18)
    soft(porcelain, (10.13, .475, -2.68), (.39, .037, .547), .58)
    tube(steel, (10.13, .795, -2.31), (10.13, .81, -2.31), .037)
    box(pine(), (11.403, .51, -2.84), (.504, .551, .755))
    for y in (.36, .62):
        box(timber(), (11.14, y, -2.84), (.02, .245, .739))
        box(brass(), (11.12, y+.059, -2.84), (.038, .016, .32))
    soft(porcelain, (11.38, .823, -2.84), (.55, .134, .79), .197)
    soft(tile, (11.329, .882, -2.84), (.381, .022, .584), .57)
    line(steel, .018, (11.578, .882, -2.84), (11.578, 1.06, -2.84), (11.384, 1.06, -2.84))
    box(brass(), (11.63, 1.594, -2.84), (.03, .947, .707))
    box(mat("Mirror", "b3cecf", .88, .18), (11.61, 1.594, -2.84), (.014, .918, .678))
    box(c.glass(), (11.174, 1.067, -3.73), (.901, 2.035, .022))
    for y in (.034, 2.10):
        box(steel, (11.185, y, -3.73), (.97, .031, .034))
    for x in (10.709, 11.639):
        box(steel, (x, 1.067, -3.73), (.029, 2.035, .033))
    line(steel, .019, (11.595, .9, -4.26), (11.595, 2.14, -4.26), (11.17, 2.14, -4.26))
    tube(steel, (11.17, 2.094, -4.26), (11.17, 2.14, -4.26), .159, n=16)
    tube(steel, (11.561, 1.01, -4.42), (11.561, 1.01, -4.10), .039)
    box(steel, (11.17, .022, -4.26), (.14, .005, .14))
    finish("bath")


def pavilion():
    c.begin()
    x, z = -14.19, -11.15
    floor_m = grain("Pavilion boards", "efd1a7", "wood_floor_deck")
    box(timber(), (x, SHELTER-.137, z), (2.66, .206, 2.66))
    for i in range(14):
        box(floor_m, (x, SHELTER-.017, z-1.33+(i+.5)*.19), (2.66, .034, .186))
    # One uninterrupted ramp, with both ends flush at their respective levels.
    pitch = -atan2(SHELTER-COURT, .52)
    span = hypot(SHELTER-COURT, .52)
    p = f.add((x, COURT, -13.), c.rot((0., -.048, span/2), tilt=pitch))
    box(timber(), p, (1.5, .020, span), tilt=pitch)
    for i in range(8):
        p = f.add((x, COURT, -13.), c.rot((0., -.019, (i+.5)*span/8), tilt=pitch))
        box(floor_m, p, (1.5, .038, span/8-.002), tilt=pitch)
    for offset in (-.697, 0., .697):
        beam(timber(), (x+offset, COURT-.084, -13.),
             (x+offset, SHELTER-.084, -12.48), .109, .077)
    ceiling = SHELTER+2.42
    for sign in (-1, 1):
        u = x+sign*1.188
        for end in (-1, 1):
            v = z+end*1.063
            box(timber(), (u, SHELTER+1.205, v), (.131, 2.41, .131))
            beam(pine(), (u, ceiling-.643, v), (u-sign*.599, ceiling-.093, v), .088, .09)
            beam(pine(), (u, ceiling-.643, v), (u, ceiling-.093, v-end*.56), .088, .09)
        box(timber(), (u, ceiling-.042, z), (.181, .17, 2.44))
        for h in (.28, .783):
            box(pine(), (u, SHELTER+h, z), (.095, .072, 2.09))
        for j in range(9):
            box(timber(), (u, SHELTER+.523, z-.91+j*.226), (.049, .464, .044))
        u = x+sign*.896
        for j in range(3):
            box(pine(), (u+(j-1)*.128, -3.909, z+.08), (.125, .058, 1.70))
        for dz in (-.555, .715):
            box(timber(), (u, SHELTER+.173, z+dz), (.295, .346, .116))
    for i in range(12):
        box(timber(), (x, SHELTER+.114+i*.178, z+1.061), (2.25, .143, .063))
    roof(x-1.22, x+1.22, z-1.14, z+1.14, ceiling, .655, .32, close=False)
    box(timber(), (x, ceiling-.046, z), (2.46, .10, .086))
    tube(charcoal(), (x, -1.932, z), (x, ceiling, z), .012)
    legs(x, SHELTER, z, .786, .685, .533, .049)
    box(timber(), (x, -3.642, z), (.867, .102, .602))
    box(pine(), (x, -3.569, z), (1.16, .064, .812))
    finish("forest-pavilion")


def cookout():
    c.begin()
    pavers = grain("Slate flagstones", "afaea1", "grey_plaster_02")
    def apron(x0, x1, z0, z1, nx, nz):
        dx, dz = (x1-x0)/nx, (z1-z0)/nz
        box(charcoal(), ((x0+x1)/2, COURT-.122, (z0+z1)/2), (x1-x0, .174, z1-z0))
        for i in range(nx):
            for j in range(nz):
                box(pavers, (x0+(i+.5)*dx, COURT-.021, z0+(j+.5)*dz),
                    (dx-.007, .042, dz-.007))
    apron(-19.48, -13., -15.40, -10.90, 12, 8)
    apron(-15.52, -13., -10.90, -9.82, 5, 2)
    x, z = -17.36, -11.792
    brick = grain("Hearth brick", "efd7c8", "red_brick_03", rough=.89)
    steel = c.steel()
    # Storage niches below the worktop and a masonry hood around the open fire.
    box(brick, (x, COURT+.095, z), (3.191, .19, .934))
    box(brick, (x, COURT+.518, z+.37), (3.191, .656, .18))
    for dx in (-1.49, -.661, .661, 1.49):
        box(brick, (x+dx, COURT+.518, z-.093), (.207, .656, .746))
    box(pavers, (x, COURT+.891, z), (3.191, .09, .934))
    for dx in (-.67, .67):
        box(brick, (x+dx, COURT+1.402, z+.039), (.201, .932, .819))
    box(brick, (x, COURT+1.402, z+.36), (1.139, .932, .162))
    box(charcoal(), (x, COURT+1.081, z-.03), (1.139, .081, .618))
    for h in (1.339, 1.625):
        for i in range(13):
            tube(steel, (x-.581, COURT+h, z-.301+.044*i),
                 (x+.581, COURT+h, z-.301+.044*i), .007, n=6)
    rng = Random(107)
    coal = mat("Live coals", "b63214", rough=.9, emit=[1., .087, .016])
    for j in range(7):
        for i in range(11):
            box(rng.choice((coal, charcoal(), charcoal())),
                (x-.448+.089*i, COURT+1.14, z-.224+.073*j),
                (.089, rng.uniform(.048, .11), .069), yaw=rng.uniform(-.72, .72))
    for i in range(4):
        box(brick, (x, COURT+1.909+i*.082, z+.039), (1.541-.19*i, .082, .819-.035*i))
    box(brick, (x, COURT+2.596, z+.032), (.81, .800, .675))
    box(charcoal(), (x, COURT+3.028, z+.032), (.902, .067, .795))
    tube(steel, (x+1.084, COURT+.936, z), (x+1.084, COURT+1.15, z), .166, .21, 18)
    box(timber(), (x+1.084, COURT+1.16, z), (.498, .021, .056))
    finish("barbecue")

    c.begin()
    x, z = -19.01, -13.77
    bark = grain("Split birch", "c0a184", "pine_bark")
    for sign in (-1, 1):
        for side in (-1, 1):
            box(charcoal(), (x+.283*side, COURT+.686, z+sign*1.175), (.057, 1.120, .071))
        box(timber(), (x, COURT+.609, z+sign*1.176), (.604, .059, .056))
    box(timber(), (x, COURT+.063, z), (.64, .126, 2.425))
    box(charcoal(), (x, COURT+1.261, z), (.697, .062, 2.43), roll=.094)
    for j in range(7):
        for i in range(14-j%2):
            u, h, v = x+rng.uniform(-.035, .035), COURT+.208+j*.144, z-1.066+i*.164+j%2*.082
            r = rng.uniform(.074, .086)
            # Share the outline between the bark and both cut ends.
            rim = [(h+r*cos(k*pi/4), v+r*sin(k*pi/4)) for k in range(8)]
            for a, b in zip(rim, rim[1:]+rim[:1]):
                quad(bark, (u-.263, *a), (u-.263, *b), (u+.263, *b), (u+.263, *a),
                     (0., 0., .064, .526))
            for side in (-1, 1):
                cut = [(u+side*.263, *p) for p in rim[::side]]
                for k in (1, 3, 5):
                    corners = (cut[0], *cut[k:k+3])
                    quad(pine(), *corners)
                    f.texcoords[f.node, pine()][-4:] = [(p[1], p[2]) for p in corners]
    finish("rack")


if __name__ == "__main__":
    for key, glazed, handle in [("bedroom-door", False, .073), ("cookhouse-door", True, .068),
                                ("steam-door", True, .077), ("shower-door", False, .068)]:
        door(key, glazed, handle)
    sliders()
    house()
    decks()
    rooms()
    library()
    cookhouse()
    kitchen()
    banya()
    bath()
    pavilion()
    cookout()
    print(f"{len(c.stats)} models, {sum(c.stats.values()):,} triangles")
