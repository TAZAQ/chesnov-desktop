"""Bake the lake after the garden. Run with Python 3, numpy and Pillow.
Here d = -Z, so walking towards the lake increases d. Units are metres.
"""
from functools import lru_cache
from io import BytesIO
from math import cos, sin, tau
import random
import re

import numpy as np
from PIL import Image, ImageDraw
import cottage as c
from cottage import f

assets = c.root.parent
source = (assets.parent / "src/lake.rs").read_text("utf8")
WATER = float(re.search(r"WATER_Y: f32 = ([-.\d]+)", source)[1])
route = np.array(re.findall(r"Vec2::new\(([-.\d]+), -([.\d]+)\)",
                            source.split("pub const ROUTE:")[1].split("];")[0]), float)
pier_x = route[-1, 0]
split = 39.5
rng = random.Random(4655)
rnd = rng.uniform


def smooth(a, b, x):
    t = np.clip((x-a)/(b-a), 0, 1)
    return t*t*(3-2*t)


def mix(a, b, t):
    return a+(b-a)*t


# Match the slope at the edge of the original woodland mesh, including overhang
# to cover rounding at the seam in the two independent terrain grids.
def seam():
    doc, blob = f.read("nature/ground")
    def points(mesh, attr):
        a = doc["accessors"][mesh["primitives"][0]["attributes"][attr]]
        v = doc["bufferViews"][a["bufferView"]]
        return np.frombuffer(blob, "<f4", 3*a["count"], v["byteOffset"]).reshape(-1, 3)
    p = np.vstack([np.column_stack([points(m,"POSITION"),points(m,"COLOR_0")]) for m in doc["meshes"]])
    def row(d):
        r = p[abs(p[:, 2]+d) < .001]
        return r[r[:, 0].argsort()].T
    r = row(22.675)
    return row(22.408)[:2], r[:2], r[3:]


row0, row1, rim = seam()


def trail(x, d):
    distance = np.inf
    at = 0
    for (a, b), (u, v) in zip(route, route[1:-2]):
        u, v = u-a, v-b
        t = np.clip(((x-a)*u+(d-b)*v)/(u*u+v*v), 0, 1)
        dist = (x-a-u*t)**2 + (d-b-v*t)**2
        at = np.where(dist < distance, b+v*t, at)
        distance = np.minimum(distance, dist)
    return np.sqrt(distance), at


def strand(x):
    # A sandy spit left of the landing and a shallow pocket to its right.
    a = x-pier_x
    return (49.84 + .009*a*a + 1.49*np.exp(-((a+5.9)/2.28)**2)
            - .55*np.exp(-((a-4.1)/2.23)**2) + .61*np.exp(-((a-9)/2.78)**2)
            + .12*np.sin(1.43*a-.07) + .07*np.sin(2.15*a+.91))


def bank(x, d):
    a = x-pier_x
    angle = np.arctan2(a*.955, 100-d)
    # A wooded point on the east and a longer opening to the west.
    point = 13*np.exp(-((angle-.54)/.184)**2) + 9*np.exp(-((angle+.84)/.27)**2)
    coves = (3.4*np.sin(4*angle) + 2.45*np.sin(7*angle+.8)
             + 1.27*np.sin(11*angle-1.6) + .46*np.sin(.36*x-.22*d) + .25*np.cos(.16*x+.53*d))
    edge = np.hypot(a*.955, d-100)-50 + point + coves*smooth(.35,1.14,abs(angle))
    return mix(strand(x)-d, edge, smooth(12,21,np.hypot(a,d-50)))


def cove(x, d):
    a = x-pier_x
    shape = np.hypot(a/10.75,(d-49.7)/7.65)
    # Keep the sandy opening onto the final switchback.
    return (shape + .065*np.sin(.57*a+.20*d) + .041*np.cos(.34*a-.92*d)
            + .028*np.sin(1.7*x-.8*d))


def terrain(x, d, path):
    r, at = path
    distance = bank(x, d)
    bay = cove(x,d)
    sand = smooth(1.68, 1.14, bay)
    folds = .57*np.sin(.71*x+.31*d)+.38*np.sin(.56*d-.43*x)+.12*np.cos(x*1.6+d*1.33)
    rough = .009*np.sin(3*x-2*d)+.017*np.cos(1.3*x+2.1*d)+.004*np.sin(5.1*x+5*d)
    # Near the centreline the cross-slope is reduced for comfortable switchbacks.
    grade = mix(d, at, .76*smooth(1.7, .52, r))
    road = np.interp(grade, [22.85, 24.5, 30, 36, 42, 45, 47, 49],
                     [-.30, -.45, -1.6, -2.96, -4.17, -4.65, -4.94, -5.23])
    # Let the final hairpin open into the same gently sloping apron as
    # the beach. The shoulder between the two used to grow a steep ridge.
    apron = smooth(35.5, 41.8, d)*sand
    hills = smooth(.92, 4.9, r)*(1.36+.61*folds+.13*np.sin(d*.95)) + smooth(4, 25, r)*2.1
    height = road + (hills + .06*smooth(.65, 1.18, r))*(1-apron) + rough
    # Broader folds on the far shore survive the coarser triangle spacing.
    ridge = np.sin(.132*x-.117*d)+.55*np.cos(.27*x+.17*d)
    slope = .21 + .068*ridge + .053*np.sin(.36*x-.31*d)
    upland = np.minimum(distance, 13)*slope + smooth(.2, 12, distance)*(1.62+.58*ridge+.49*folds)
    beach = distance*(.16+.023*np.cos(.58*x-.25*d)) + rough*.41
    shore = WATER + mix(upland, beach, sand)
    # Sheltered shallows give way to a deeper, uneven bed.
    shore += np.minimum(distance,0)*smooth(0,4,-distance)*(.20+.11*np.sin(.52*x+.33*d))
    return_to_bank = smooth(40.2, 48.6, d)
    height = mix(height, shore, return_to_bank)
    h0 = np.interp(x, *row0)
    h1 = np.interp(x, *row1)
    edge = h1+(h1-h0)*(d-22.675)/.267
    edge += np.interp(d, [22.53, 22.85, 23.2], [-.10, .016, .02])
    return mix(edge, height, smooth(22.87, 24.9, d))


def bake_grid():
    # Match the garden's last paving slabs, then use the same heightfield as the mesh.
    x, d = np.meshgrid(np.arange(241)*.1-10, np.arange(309)*.1+20.4)
    path = trail(x, d)
    h = terrain(x, d, path)
    paving = np.fromfile(assets/"garden.bin", [("height", "<i2"), ("flags", "u1")]).reshape(701, 481)
    old = paving[np.rint((23-d).clip(0)*20).astype(int), np.rint((12+x).clip(0,24)*20).astype(int)]
    h = mix(old["height"]*.001, h, smooth(22.76, 23.2, d))
    r, at = path
    corridor = r < 1.18+.115*np.cos(at*1.3)
    bay = cove(x,d)
    beach = np.hypot((x-pier_x)/10.75,(d-49.7)/7.65) < 1.035
    # A continuous strip from the last turn to the pier axis. Two
    # ellipses touching at a tangent can leave blocked cells between them.
    entry = np.hypot(x-np.clip(x, -2.94, pier_x), d-43.47) < 2.05
    walk = (corridor | beach | entry) & (h > WATER+.055)
    hard = ((d <= 22.84) & (old["flags"] & 1 != 0)) | ((d > 22.84) & (r < .60) & (bay > .92))
    h += .037 * smooth(.84,.43,r)*smooth(22.84,23.16,d)*smooth(.86,.95,bay)
    grid = np.empty(x.shape, dtype=[("height", "<i2"), ("surface", "u1")])
    grid["height"] = np.rint(h*1000)
    grid["surface"] = np.where(walk, 1 + hard.astype(int), 0)
    grid.tofile(assets/"lake.bin")


def bake_depth(xs, ds, y):
    # Rasterise the actual ground triangles. R8 texels cover 25 cm of the water plane.
    def axis(grid, origin, count):
        q = np.interp(origin+(np.arange(count)+.5)*.25, grid, np.arange(len(grid)))
        return q.astype(int), q%1
    i,u = axis(xs,-61,512)
    j,v = axis(ds,49,444)
    j,v = j[:,None],v[:,None]
    bed = ((1-np.maximum(u,v))*y[j,i] + np.minimum(u,v)*y[j+1,i+1]
           + np.maximum(u-v,0)*y[j,i+1] + np.maximum(v-u,0)*y[j+1,i])
    depth = np.clip((WATER-bed)*.5,0,1)
    assert depth.max()==1 and not (depth[[0,-1]].any() or depth[:,[0,-1]].any())
    np.rint(depth*255).astype("u1").tofile(assets/"lake-depth.bin")


def put(key, value):
    items = f.doc.setdefault(key, [])
    items.append(value)
    return len(items)-1


def view(b):
    pos = len(f.blob)
    f.blob.extend(f.pad(b))
    return put("bufferViews", dict(buffer=0, byteLength=len(b), byteOffset=pos))


# Copy only the native meshes we use, sharing leaf atlases across the two GLBs.
@lru_cache(None)
def original(name):
    return f.read("nature/"+name)


def source_view(name, i):
    doc, data = original(name)
    v = doc["bufferViews"][i]
    start = v["byteOffset"]
    return data[start:start+v["byteLength"]]


@lru_cache(None)
def source_image(name, i):
    doc, _ = original(name)
    image = doc["images"][doc["textures"][i]["source"]].copy()
    if "bufferView" in image:
        if not re.fullmatch(r"[\w-]+\.png", image["name"]):
            raise ValueError(image["name"])
        filename = "lake-"+image["name"]
        (f.ROOT/"textures"/filename).write_bytes(source_view(name, image.pop("bufferView")))
        image["uri"] = "../textures/"+filename
    return image


@lru_cache(None)
def texture(name, i):
    return put("textures", dict(source=put("images", source_image(name, i))))


@lru_cache(None)
def material(name, i):
    doc, _ = original(name)
    src = doc["materials"][i]
    pbr = src["pbrMetallicRoughness"].copy()
    dest = dict(src, pbrMetallicRoughness=pbr)
    for record, slot in [(pbr, "baseColorTexture"), (dest, "normalTexture")]:
        if slot in record:
            record[slot] = dict(record[slot], index=texture(name, record[slot]["index"]))
    return put("materials", dest)


@lru_cache(None)
def template(name, i):
    doc, _ = original(name)
    def copy(k):
        a = doc["accessors"][k]
        data = source_view(name, a["bufferView"])
        if a["componentType"] == 5125 and a["type"] == "SCALAR":
            return indices(np.frombuffer(data, "<u4", a["count"], a.get("byteOffset", 0)))
        return put("accessors", dict(a, bufferView=view(data)))
    prims = []
    for m in doc["meshes"][i:i+(2 if name=="trees" else 1)]:
        for p in m["primitives"]:
            attrs = {k:copy(v) for k,v in p["attributes"].items()}
            prims.append(dict(attributes=attrs, indices=copy(p["indices"]),
                              material=material(name, p["material"])))
    return put("meshes", dict(name=doc["meshes"][i]["name"], primitives=prims))


def place(mesh, x=0, y=0, d=0, yaw=0, sx=1, sy=1, sz=1):
    label = f.doc["meshes"][mesh]["name"]
    node = dict(mesh=mesh, name=f"{label} {len(f.doc['nodes'])}")
    if sx != 1 or sy != 1 or sz != 1:
        node["scale"] = [sx,sy,sz]
    if x or y or d:
        node["translation"] = [x,y,-d]
    if yaw:
        node["rotation"] = [0,sin(yaw/2),0,cos(yaw/2)]
    f.doc["scenes"][0]["nodes"].append(put("nodes", node))


def indices(index):
    index = np.asarray(index)
    u16 = index.max() < 65535
    idx = np.asarray(index, dtype="<u2" if u16 else "<u4")
    return put("accessors", dict(bufferView=view(idx.tobytes()), type="SCALAR",
                                componentType=5123 if u16 else 5125, count=idx.size))


def mesh(name, mat, index, **attrs):
    faces = indices(index)
    attributes = {}
    for key, values in attrs.items():
        a = np.asarray(values, dtype="<f4")
        acc = dict(bufferView=view(a.tobytes()), type="VEC"+str(a.shape[1]),
                   componentType=5126, count=len(a))
        if key == "POSITION":
            acc.update(min=a.min(0).tolist(), max=a.max(0).tolist())
        attributes[key] = put("accessors", acc)
    prim = dict(attributes=attributes, indices=faces, material=mat)
    return put("meshes", dict(name=name, primitives=[prim]))


def patches(name, mat, index, **attrs):
    # Give Bevy separate bounds for the flanks, switchbacks and opposite bank.
    # Both triangles of a tree card or ground cell start at the same corner.
    faces = np.asarray(index).reshape(-1,3)
    attrs = {k:np.asarray(v) for k,v in attrs.items()}
    x,_,z = attrs["POSITION"][faces[:,0]].T
    tile = np.searchsorted([-9,15],x) + 3*np.searchsorted([32,55,127],-z)
    tiles = np.unique(tile)
    for i in tiles:
        used, order = np.unique(faces[tile==i], return_inverse=True)
        label = f"{name} {i}" if len(tiles)>1 else name
        place(mesh(label, mat, order, **{k:v[used] for k,v in attrs.items()}))


def textured(name, tex):
    m = c.mat(name, "ffffff", 0, .93, tex+"_diff_1k.jpg")
    normal = put("images", dict(uri="../textures/"+tex+"_nor_gl_1k.jpg"))
    f.doc["materials"][m].update(doubleSided=False,
                                 normalTexture=dict(index=put("textures", dict(source=normal))))
    return m


def ground(shore):
    # Spend vertices in the walking corridor. Coarser rings keep the far shore cheap.
    xs = np.r_[np.arange(-72,-17,1.3), np.arange(-17,-9,.45),
               np.arange(-9,15,.16), np.arange(15,20,.45), np.arange(20,77,1.3)]
    ds = np.r_[np.arange(split,55,.16), np.arange(55,64,.55), np.arange(64,173,1.25)] if shore \
        else np.r_[22.53,22.69,22.85,np.arange(23.01,split-.08,.16),split]
    x, d = np.meshgrid(xs, ds)
    path = trail(x, d)
    y = terrain(x, d, path)
    if shore:
        bake_depth(xs,ds,y)
    dd, dx = np.gradient(y, ds, xs)
    normal = np.stack([-dx, np.ones_like(y), dd], -1).reshape(-1, 3)
    normal /= np.linalg.norm(normal, axis=1, keepdims=True)
    pos = np.stack([x,y,-d], -1).reshape(-1, 3)
    n = len(xs)
    v = np.arange(y.size).reshape(y.shape)[:-1, :-1].ravel()
    tri = (v[:,None]+[0,1,n+1, 0,n+1,n]).reshape(-1,3)
    # Water is opaque. Keep the shoreline overlap and discard fully submerged faces.
    tri = tri[np.any(y.ravel()[tri] > WATER-.05, axis=1)]
    x, y, d, r = x.ravel(), y.ravel(), d.ravel(), path[0].ravel()
    grain = (.51*np.cos(1.7*x-.6*d)*np.cos(2.2*d+.62*x)
             +.29*np.cos(5.2*x-d*4.8)+.20*np.sin(10.3*x+12.6*d))
    dist = bank(x, d)
    bay = cove(x, d)+grain*.046
    cover = smooth(1.046,.826,bay) if shore else np.zeros_like(x)
    beach = cover[tri].min(axis=1) >= 1.
    # Match the hue of stock forest soil. The floor pales where walkers wore away the moss.
    green = np.array([.113,.275,.089])*(.75+.32*grain+.39*np.sin(x*.71+d*.64)**2)[:,None]
    green = mix(np.stack([np.interp(x,row1[0],ch) for ch in rim],1),
                green,smooth(22.86,24.75,d)[:,None])
    road = smooth(.96,.54,r+grain*.14)*smooth(22.26,22.72,d+.06*grain)
    earth = np.array([.85,.78,.62])*(.95+.19*grain)[:,None]
    moss = mix(green, earth, road[:,None])
    # Exposed points stay green. Dark soil shows through only in sheltered pockets.
    pocket = .52*np.sin(.39*x-.23*d) + .35*np.cos(.17*x+.32*d) + .42*grain
    wet = smooth(1.05+.6*pocket, -.15, dist+.28*grain)
    bank_tint = mix(np.array([.075,.18,.091]), np.array([.145,.122,.058]),
                    smooth(-.12,.85,pocket)[:,None])
    moss = mix(moss, bank_tint, (wet*(.48+.38*smooth(-.6,.68,pocket)))[:,None])
    # Damp sand darkens further into the flat parts of the strand.
    wash = dist + .26*grain + .31*np.cos(.64*x-.23*d)
    dry = .36*smooth(-.04,.81,wash) + .64*smooth(.3,2.38,wash)
    sand = mix(np.array([.176,.126,.071]), np.array([.84,.724,.512]), dry[:,None])
    sand *= (1+.079*grain + .047*np.cos(.59*x+.9*d))[:,None]
    moss = mix(moss, earth*.87, smooth(1.13,.97,bay)[:,None])
    uv = np.stack([x,d-6],1)
    def section(name, tris, mat, colour, scale, lift=0):
        patches(name, mat, tris, POSITION=pos+[0,lift,0], NORMAL=normal,
                TEXCOORD_0=uv*scale, COLOR_0=colour.clip(0,1))
    section("Pine hollow", tri[~beach], material("ground",0), moss, .39)
    if shore:
        dry = textured("Sand", "grey_plaster_02")
        section("Damp sand", tri[beach], dry, sand, .61)
        # Interpolate coverage across the irregular shore instead of
        # switching the whole triangle from soil to sand at its centre.
        fringe = (~beach) & (cover[tri].max(axis=1)>0.)
        blend = put("materials", dict(f.doc["materials"][dry], name="Sand margin", alphaMode="BLEND"))
        section("Scattered sand", tri[fringe], blend, np.column_stack([sand,cover]), .61,.002)


def foliage(shore):
    start, end = (split, 170) if shore else (23.25, split)
    def points(x0, x1, d0, d1, step):
        xs, ds = np.meshgrid(np.arange(x0,x1,step), np.arange(d0,d1,step))
        offsets = lambda a: np.array([rnd(.06,.94)*step for _ in range(a.size)])
        x = xs.ravel()+offsets(xs)
        d = ds.ravel()+offsets(ds)
        path = trail(x,d)
        height = terrain(x,d,path)
        for a,b,y,r,s,t in zip(x,d,height,path[0],bank(x,d),cove(x,d)):
            if start <= b < end and t > 1.18:
                yield float(a),float(b),float(y),r,s

    # Sample eight points per footprint in one heightfield query for the whole stand.
    def downhill(items):
        if not items:
            return []
        x,d,r = np.array([item[:3] for item in items]).T[:,:,None]
        angles = np.arange(8)*tau/8
        u,v = x+r*np.sin(angles), d+r*np.cos(angles)
        return terrain(u,v,trail(u,v)).min(axis=1)

    # Keep full trees along the edge where they overlap the distant canopy.
    trees = []
    for x,d,y,r,b in points(-71,74,start,end,3.4):
        if b < .82 or b > 19 or abs(x) < 11 and d < 56:
            continue
        if d < 43 and abs(x) > 48:
            continue
        size = rnd(.63,1.24) * (1 if b < 10 else 1.24)
        i = rng.choice([64,66,68,72,76,80])
        far = shore and d>49 and np.hypot(x-pier_x,d-53)>19
        if not far or b < 3.65+1.35*sin(.24*x+.18*d):
            trees.append((x,d,y,size*.63 if far else size,i))
    # Continue the treeline behind the switchbacks. Space the trunks
    # closest to the water farther apart than the ones along the ridge.
    for x,d,y,r,b in points(-19,20,start,min(end,56),2.02):
        if r < 2.12 or b < 1.0 or abs(x)>11 and b<19 or rng.random()<.105:
            continue
        # Trunks by the beach stand well back, so use the lighter models there.
        models = [0,2,48] if r<3.3 else [12,18,20,22,44]
        i = rng.choice([18,20,22,44] if shore else models)
        trees.append((x,d,y,rnd(.67,1.15),i))
    for x,d,y,r,b in points(-12,13,start,min(end,55),2.42):
        if r > 2.45 and b > .5 and rng.random()<.47:
            trees.append((x,d,y,rnd(.5,1.52),60))
    kept, roots = [], []
    for x,d,y,s,i in trees:
        if d<58 and abs(x)<20:
            gap = 2.5 if d>40 else 1.54
            if any((u-x)**2+(v-d)**2 < gap**2 for u,v in kept):
                continue
            kept.append((x,d))
        radius = s*({0:.65,2:.83,12:.95,48:.65,60:.25}.get(i,.55 if i<60 else .32))
        roots.append((x,d,radius,y,s,i))
    if shore:
        # A few saplings below the mature tree line break up bare forest margins.
        for x,d,s in [(-9.24,47.26,.83),(-9.76,46.84,.49),(-6.43,43.45,.64),
                      (7.7,40.86,.89),(8.56,41.24,.48),(12.48,44.08,.82),(14.54,46.84,.58)]:
            roots.append((x,d,.25*s,float(terrain(x,d,trail(x,d))),s,60))
    for (x,d,_,y,s,i),low in zip(roots,downhill(roots)):
        base = min(y-.17*s, low-.085*s)
        place(template("trees",i), x,base,d,rnd(0,tau),s,s*rnd(.81,1.24),s)

    # Offset the mossy rock faces by their footprint so the walkable strip stays clear.
    rocks = []
    for x,d,y,r,b in points(-12,13,start,min(end,54),2.61):
        width = min(r-1.6, rnd(.36,1.46))
        if width>.29 and b>-.82 and rng.random()<.75:
            yaw,scale = rnd(0,tau),rnd(.88,1.65)
            width = min(width, min(np.hypot(a-x,b-d) for a,b,*_ in trees)-.10)
            if width<.25 or (not shore and r>7):
                continue
            if shore:
                # The last bend opens onto a wider walkable apron.
                width = min(width,.72*(r-1.6))
            else:
                # Keep the sight line open at eye height on the switchbacks.
                width = min(width,.94)
                scale = min(scale,1.02/width)
            rocks.append((x,d,width*.88,y,width,yaw,scale))
    if shore:
        # Partially submerged boulders anchor both ends of the sandy opening.
        for x,offset,w in [(-10.22,-.28,.97),(-9.39,.06,.46),(14.94,-.44,1.03),(14.26,-.97,.44)]:
            d = float(strand(x))+offset
            rocks.append((x,d,w*.7,float(terrain(x,d,trail(x,d))),w,rnd(0,tau),.91))
    for (x,d,_,y,width,yaw,scale),low in zip(rocks,downhill(rocks)):
        base = min(y-width*.18,low-.04*width)
        place(template("rocks",1),x,base,d,yaw,width,width*scale,width)
    for x,d,y,r,b in points(-10,11,start,min(end,52),.92):
        if 1.40 < r < 4.12 and b > .07 and rng.random()<.80:
            s = rnd(.85,1.98)
            place(template("understory",rng.choice([3,4])),x,y-.035,d,rnd(0,tau),s,s,s)
    if not shore:
        # Break up the bare cut at the former windthrow, retaining a wide sightline.
        for j,(x,d,s) in enumerate([(-6.07,22.84,1.),(-6.66,23.13,1.16),(-7.59,23.55,1.2),
                                   (-2.77,22.89,1.02),(-2.51,23.91,1.23),(-3.2,24.62,.92),
                                   (-6.79,24.53,.84),(-7.73,25.12,1.26)]):
            y = float(terrain(x,d,trail(x,d)))
            place(template("understory",j%2),x,y-.115,d,j*.74,s,s,s)
            place(template("understory",3),x+.22,y-.06,d+.13,j*1.1,1.37,1.3,1.37)
    # Keep the costliest shrubs near the trail and the visible forest margin.
    for x,d,y,r,b in points(-13,16,start,min(end,51),1.49):
        limit = 12 if shore and cove(x,d)<1.46 else 5.4
        if 2.14 < r < limit and b > .45 and rng.random() < (.36 if shore else .58):
            s = min(r-1.36,rnd(.74,1.41))
            place(template("understory",rng.choice([0,1])),x,y-.105*s,d,rnd(0,tau),s,s,s)


def jetty():
    f.node = "Landing"
    deck = WATER+.30
    bolt = c.mat("Blackened iron","37342e",.67,.59)
    piles = textured("Piles","pine_bark")
    for x in [pier_x-.6, pier_x+.6]:
        c.box(piles,(x,deck-.145,-52.1),(.145,.177,6.99))
    for i, d in enumerate([49.16,51.25,53.35,55.44]):
        c.box(piles,(pier_x,deck-.31,-d),(1.85,.158,.185))
        for side in [-1,1]:
            x = pier_x+side*.864
            top = deck+rnd(.08,.27) if i in (0,3) else deck-rnd(.03,.12)
            c.tube(piles,(x+rnd(-.07,.07),WATER-1.9,-d),(x,top,-d),.098,.076,n=10)
            if top > deck:
                c.tube(bolt,(x,top-.051,-d),(x,top-.03,-d),.078,n=10)
    # Keep the grain running along each plank, with different cuts on the end grain.
    board = [c.mat("Silvered oak "+str(i), tone,0,.91,"oak_veneer_01_diff_1k.jpg")
             for i,tone in enumerate(["728ea6","7a91b1","657f97","8099b1"])]
    for i in range(35):
        d = 48.70+.2*i
        w = rnd(1.50,1.596)
        h = deck+rnd(-.005,.005)
        y = rnd(-.003,.003)
        m = rng.choice(board)
        off = rnd(0,1)
        k = len(f.texcoords[f.node,m])
        c.box(m,(pier_x+rnd(-.011,.011),h-.028,-d),(w,.056,rnd(.178,.19)),y)
        uv = f.texcoords[f.node,m]
        uv[k:] = [(v*.93+off,u*.46+off) for u,v in uv[k:]]
        for x in [pier_x-.6,pier_x+.6]:
            c.tube(bolt,(x,h-.004,-d),(x,h+.002,-d),.013,n=7)


def paving(shore):
    # Constant running length along each edge keeps the curb joints together
    # even where the inside of a switchback is much shorter than the outside.
    path = route[2:-3]
    distance = np.r_[0,np.cumsum(np.linalg.norm(np.diff(path,axis=0),axis=1))]
    t = np.arange(0,distance[-1],.025)
    weights = np.hanning(55)
    line = np.stack([np.convolve(np.pad(np.interp(t,distance,v),27,mode="edge"),
                        weights/weights.sum(),mode="valid") for v in path.T],1)
    tangent = np.gradient(line,axis=0)
    tangent /= np.linalg.norm(tangent,axis=1,keepdims=True)
    offsets = tangent[:,::-1]*[1,-1]
    if not shore:
        # Tie the two height fields together under the last garden slab.
        # The garden gravel is 1.05 m wide and ends normal to the tangent.
        a = np.arange(.80,2.38,.073)
        k = np.searchsorted(t,a)
        stripe = line[k,None]+offsets[k,None]*np.linspace(-.53,.53,7)[None,:,None]
        x,d = stripe.reshape(-1,2).T
        y = terrain(x,d,trail(x,d))
        y = np.maximum(y+.014, -.285+.047*(x+4.4))
        v = np.arange(len(y)).reshape(-1,7)[:-1,:-1].ravel()
        mask = np.repeat(smooth(.8,1.,a)*smooth(2.35,1.31,a),7)
        gravel = put("materials",dict(f.doc["materials"][material("paths",1)],
                                     name="Gravel seam",alphaMode="BLEND"))
        place(mesh("Path joint",gravel,v[:,None]+[0,1,8,0,8,7],
                   POSITION=np.stack([x,y,-d],1), NORMAL=np.tile([0,1,0],(len(x),1)),
                   TEXCOORD_0=np.stack([x,d-6],1)*1.14,
                   COLOR_0=np.column_stack([np.tile([.65,.61,.54],(len(x),1)),mask])))
    pts,idx,norm,colour = [],[],[],[]
    local = random.Random(870)
    for side in [0,-1,1]:
        centers = line+offsets*(side*.553)
        run = np.r_[0,np.cumsum(np.linalg.norm(np.diff(centers,axis=0),axis=1))]
        along = {-1:.974,0:1.36,1:1.007}[side]
        while along < run[-1]:
            i = np.searchsorted(run,along)
            u,v = tangent[i]
            x,d = centers[i]
            edge = bool(side)
            size = local.uniform(.27,.34) if edge else local.uniform(.457,.53)
            width = local.uniform(.13,.163) if edge else local.uniform(.59,.726)
            x,d = centers[i]+offsets[i]*local.uniform(-.02,.02)
            tone = local.uniform(.34,.59) if edge else local.uniform(.69,1.)
            tint = np.array([1.,.945,.84])*tone
            top = local.uniform(.054,.072) if edge else local.uniform(.034,.043)
            # Clip the corners of a slab independently, then bevel the upper lip.
            profile = []
            for a,b in [(1,1),(-1,1),(-1,-1),(1,-1)]:
                cut = local.uniform(.49,.81)
                for w,h in ([(1,cut),(cut,1)] if a==b else [(cut,1),(1,cut)]):
                    cross = a*w*width*.5
                    length = b*h*(size-.029)*.5
                    profile.append((cross*v+length*u,length*v-cross*u))
            along += size
            if (d>=split)!=shore or cove(x,d)<(.995 if edge else .90):
                continue
            start=len(pts)
            for radius,up,factor,ny in [(1,-.101,.47,.02),(1,top-.014,.80,.52),(.91,top,1.,1.)]:
                for dx,dd in profile:
                    pts.append([x+radius*dx,d+radius*dd,up])
                    s = (1-ny*ny)**.5/np.hypot(dx,dd)
                    norm.append([s*dx,ny,-s*dd])
                    colour.append(tint*factor)
            for j in range(8):
                for ring in [0,8]:
                    a,b = start+ring+j,start+ring+(j+1)%8
                    idx.extend([a,b,b+8,a,b+8,a+8])
            for j in range(1,7):
                idx.extend([start+16,start+16+j,start+17+j])
    x,d,h = np.transpose(pts)
    y = terrain(x,d,trail(x,d))
    y = mix(-.288+.047*(x+4.4), y, smooth(22.79,23.17,d))
    # Continue the garden's existing stone and match the actual cross-slope.
    eps=.045
    for j in (0,1):
        a,b = (eps,0) if j==0 else (0,eps)
        slope = (terrain(x+a,d+b,trail(x+a,d+b))-y)/eps
        for n,s in zip(norm,slope):
            n[j*2] += (-1 if j==0 else 1)*s*n[1]
    normal = np.asarray(norm)
    normal /= np.linalg.norm(normal,axis=1,keepdims=True)
    place(mesh("Switchback sandstone",material("paths",0),idx,
               POSITION=np.stack([x,y+h,-d],1), NORMAL=normal,
               TEXCOORD_0=np.stack([x,d],1)*.92, COLOR_0=colour))


def waterline():
    # Sample both sides of the actual contour. The same pockets control
    # the low sedges, the willow scrub behind them and the exposed rocks.
    local = random.Random(3591)
    x,d = np.meshgrid(np.arange(-57,61,.52),np.arange(49,159,.52))
    x = x.ravel()+[local.random()*.52 for _ in range(x.size)]
    d = d.ravel()+[local.random()*.52 for _ in range(d.size)]
    b = bank(x,d)
    keep = (b>-.54)&(b<2.58)&(np.hypot(x-pier_x,d-53)>14.)
    for x,d,b in zip(x[keep],d[keep],b[keep]):
        patch = sin(.39*x+.28*d)+.72*cos(.19*x-.47*d)+.42*sin(1.05*x+.74*d)
        if patch < -.95 and abs(b)<.76 and local.random()<.39:
            yield x,d,local.uniform(.21,.89),"rock"
        elif b>.47 and patch>.38 and local.random()<.33:
            yield x,d,local.uniform(.67,1.42)*(.8+.34*b),"shrub"
        elif b<1.17 and patch > local.uniform(-1.04,.47)+.56*abs(b):
            yield x,d,local.uniform(.32,.75)*(1+.22*patch),"rush"


def shingle(shore):
    # Small worn stepping stones shallowly buried along a run of loose gravel.
    t = np.linspace(20.4,48,900)
    x = np.interp(t,route[:,1],route[:,0])
    length = np.r_[0,np.cumsum(np.hypot(np.diff(x),np.diff(t)))]
    stones = []
    for _ in range(840):
        a,b = rng.choice([-1,1])*rnd(.18,.92),rnd(3.1,length[-1]-3.6)
        i = np.searchsorted(length,b)
        angle = np.arctan2(x[i]-x[i-1], t[i]-t[i-1])
        radius = rnd(.015,.061) if abs(a)>.65 else rnd(.008,.025)
        stones.append((x[i]+a*cos(angle), t[i]-a*sin(angle), radius))
    # Leave open sand between strings of pebbles along the high-water mark.
    if shore:
        for centre, count in [(-8.,31),(-4.2,12),(-2.2,29),(.8,17),(5.4,33),(9.7,18),(12.4,36)]:
            for _ in range(count):
                x1 = centre+rng.triangular(-1.16,1.16)
                d = strand(x1)+rng.triangular(-.84,.12,-.17)
                stones.append((x1,d,rnd(.016,.11)))
        stones.extend((x,d,r) for x,d,r,kind in waterline() if kind=="rock")
    pts,indices,colour,normal = [],[],[],[]
    for x,d,radius in stones:
        if (d>=split) != shore:
            continue
        off,angle = len(pts),rnd(0,tau)
        stone = np.array([1.,.945,.84])*rnd(.29,.83)
        # Larger, weathered stones at the far waterline have a dark wet
        # skirt and an uneven crown instead of the flat tops of the gravel.
        boulder = radius>.2
        if boulder:
            stone *= np.array([.22,.25,.24])
        colour.append(stone)
        normal.append([0,1,0])
        h = radius*(rnd(.37,.84) if boulder else .44)
        pts.append([x,d,h])
        for ring in range(2):
            for i in range(6):
                a = angle+tau*i/6
                r = radius*rnd(.85,1.08)
                u,v = cos(a),sin(a)
                up = .94 if ring==0 else .19
                lift = h*.66 if not ring else -max(.047,h)
                if boulder and not ring:
                    r *= rnd(.54,.91)
                    lift *= rnd(.52,1.36)
                    up = .72
                colour.append(stone*(1-ring*.43))
                normal.append([u*(1-up**2)**.5,up,-v*(1-up**2)**.5])
                pts.append([x+r*u,d+r*v*.81,lift])
                if not ring:
                    j,k = off+i+1,off+(i+1)%6+1
                    indices.extend([off,j,k,j,j+6,k+6,j,k+6,k])
    x,d,h = np.transpose(pts)
    y = terrain(x,d,trail(x,d))+h
    place(mesh("Patches of gravel",material("paths",0),indices,
               POSITION=np.stack([x,y,-d],1), NORMAL=normal,
               TEXCOORD_0=np.stack([x,d],1)*1.6, COLOR_0=colour))


def tuft(name, tall, cool=False):
    # A clump shares one transform across several fans of wind-bent blades.
    pts,idx,uv,bend,normals,colours = [],[],[],[],[],[]
    fans = [(-.22,.04,.74),(.19,.12,.87),(0.,-.13,1.)] if tall else [(-.10,0.,1.),(.11,.06,.75)]
    for i in range(len(fans)*(40 if tall else 34)):
        cx,cz,size = fans[i%len(fans)]
        a = rnd(0,tau)
        b = rnd(0,tau)
        rad = rnd(0,.17)
        height = size*(rnd(.42,1.03) if tall else rnd(.10,.28))
        width = rnd(.007,.017) if tall else rnd(.003,.009)
        lean = height*rnd(.13,.74)
        sun = [[.115,.212,.031],[.18,.19,.033],[.058,.159,.024],[.27,.20,.052]]
        shade = [[.027,.091,.009],[.038,.117,.037],[.033,.068,.017],[.075,.125,.027]]
        tint = np.array(rng.choice(shade if cool else sun))
        if cool:
            height *= .71
        if tall:
            tint *= [.72,.88,.92]
        start = len(pts)
        for t,side in [(0,-1),(0,1),(.62,-1),(.62,1),(1,0)]:
            w = side*width*(1-.64*t)
            x = cx+rad*cos(b)+cos(a)*lean*t*t
            z = cz+rad*sin(b)+sin(a)*lean*t*t
            pts.append([x-w*sin(a),height*t-.17*(1-t)-lean*t**4*.61,z+w*cos(a)])
            uv.append([.5+side*.5,1-t])
            bend.append([t*height*.11,t*height*.07])
            colours.append(tint*(.16+.91*t))
            normals.append([-.60*cos(a),.8,-.60*sin(a)])
        idx.extend(start+i for i in [0,1,3,3,2,0,2,3,4])
    return mesh(name,material("understory",4),idx,POSITION=pts,NORMAL=normals,
                TEXCOORD_0=uv,TEXCOORD_1=bend,COLOR_0=colours)


def grasses(shore):
    rng.seed(7330+shore)
    grass = tuft("Sweet grass",False)
    dark = tuft("Woodrush",False,True)
    # Along the trail, at the edge of the sand and close to the gently shelving water.
    start, end = (split, 52) if shore else (23.31, split)
    for count, bank_side in [(125 if shore else 305,False),(95 if shore else 0,True)]:
        if not count:
            continue
        if bank_side:
            a = np.array([rnd(-.06,tau*.51) for _ in range(count)])
            x = pier_x+11.83*np.cos(a)+[rnd(-.97,.97) for _ in a]
            d = 49.7-8.38*np.sin(a)+[rnd(-.8,.8) for _ in a]
        else:
            d = np.array([rnd(start,min(44,end)) for _ in range(count)])
            x = np.interp(d,route[:,1],route[:,0])
            x += [rng.choice([-1,1])*rnd(.76,3.8) for _ in range(count)]
        path = trail(x,d)
        h = terrain(x,d,path)
        for x,d,y,r,b in zip(x,d,h,path[0],cove(x,d)):
            if r>.85 and y>WATER-.06 and b>1.015:
                s = min(rnd(.69,1.6), (r-.58)*3.2)
                tuft_mesh = grass if sin(x*1.6+d*2)+rnd(-1.,1.)>-.24 else dark
                place(tuft_mesh,x,y-.024,d,rnd(0,tau),s,s*rnd(.72,1.3),s)


def reeds():
    rng.seed(5168)
    reed = tuft("Sedges",True)
    dark = tuft("Brook sedges",True,True)
    stem = c.mat("Rush stem","6b7835",0,.89)
    head = c.mat("Reed head","673e20",0,.93)
    f.node = "Reedbed"
    # Only the two wooded shallows beyond the sand. The outer bank curves
    # away from strand(), so find the actual waterline under each clump.
    beds = [(-15.35,1.07,18),(-12.72,.92,22),(-11.25,.25,5),
            (16.88,.47,10),(17.96,.5,22),(19.03,.33,8)]
    x = np.array([a+rnd(-r,r) for a,r,n in beds for _ in range(n)])
    land, water = np.full_like(x,49.), np.full_like(x,58.)
    assert (bank(x,land)>0).all() and (bank(x,water)<0).all()
    for _ in range(10):
        mid = (land+water)*.5
        dry = bank(x,mid)>0
        land = np.where(dry,mid,land)
        water = np.where(dry,water,mid)
    d = water+[rng.triangular(.08,1.03,.36) for _ in x]
    assert (np.abs(x-pier_x)>13).all() and (cove(x,d)>1.1).all()
    y = terrain(x,d,trail(x,d))
    for x,d,h in zip(x,d,y):
        if h>WATER or h<WATER-.32:
            continue
        s = rnd(.55,1.13)
        tuft_mesh = dark if rng.random()<.57 else reed
        place(tuft_mesh,x,h-.03,d,rnd(0,tau),s,s,s)
        if rng.random()<.51 and h>WATER-.29:
            top = h+s*rnd(.83,1.48)
            stem_x = x+rnd(-.17,.17)
            c.tube(stem,(x,h-.06,-d),(stem_x,top+.035,-d),.007,n=4)
            c.tube(head,(stem_x-.12*(stem_x-x),top-.15,-d),
                   (stem_x,top,-d),.017,n=7)


def ridge_atlas():
    # Conifers, birches and two kinds of sedge share a single cutout.
    atlas = Image.new("RGBA", (2048, 640), (26,39,33,0))
    draw = ImageDraw.Draw(atlas)
    for i,(shape,depth) in enumerate([(.84,.9),(.36,.63),(.57,.84),(.69,.74)]):
        x0 = i*256+128
        draw.polygon([(x0-4,637),(x0,11),(x0+4,637)],(44,37,32))
        draw.polygon([(x0-3,637),(x0,215),(x0+1,637)],(67,55,43))
        for j in reversed(range(70)):
            t = (j+rnd(.02,.62))/70
            y0 = (t*depth+.023)*640
            width = (t**shape*113+4)*rnd(.79,1.08)
            for side in (-1,1):
                reach = side*width*rnd(.54,.91)
                droop = width*rnd(.22,.67)
                shade = rnd(.37,.91)*(1.12-.43*t)
                for k in range(38):
                    a = k/38
                    x = x0+reach*a
                    y = y0+droop*(1.9*a-a*a)
                    length = (width*.23+3.1)*(1-.68*a)
                    light = shade*rnd(.68,1.27)
                    tip = (x+side*length*rnd(.28,1.),y+length*rnd(-.47,1.15))
                    col = (int(63*light),int(93*light),int(69*light))
                    draw.line([(x,y),tip],col,width=int(.26*length)+1)
                    for step in [.25,.5,.75,.93]:
                        px,py = mix(x,tip[0],step),mix(y,tip[1],step)
                        draw.line([(px,py),(px+side*length*.23,py-length*rnd(.11,.38))],
                                  col,width=int(length*.09)+1)
    for i in (4,5):
        x0 = i*256+128
        draw.polygon([(x0-3,637),(x0,37),(x0+4,637)],(87,87,77))
        draw.polygon([(x0-3,637),(x0,104),(x0,637)],(136,135,118))
        bark = random.Random(945+i)
        for _ in range(52):
            y = int(bark.triangular(318,632,632))
            x = x0+bark.randint(-3,2)
            draw.line([(x,y),(x+bark.randint(0,2),y-bark.randint(1,6))],(49,45,38),width=2)
        # Branches rise outwards, then trail down in loose groups of leaves.
        for j in reversed(range(37)):
            t = (j+rnd(-.5,.5))/37
            y0 = 96+t*(392 if i==4 else 336)
            reach = (-1)**j*(24+74*sin(t*2.7))*rnd(.17 if j%5==1 else .45,1.04)
            rise = min(y0-36,rnd(72,137))
            draw.line([(x0,y0),(x0+.66*reach,y0-.42*rise),(x0+reach,y0-rise)],(84,79,64),width=2)
            for _ in range(15):
                a = rnd(.14,1.)
                x = x0+reach*a+rnd(-14,14)
                y = y0-rise*a*a+rnd(-12,23)
                light = (.94-.38*t)*rnd(.65,1.22)
                for _ in range(32):
                    u,v = x+rnd(-9,9),y+rnd(-14,21)
                    shade = light*rnd(.73,1.17)
                    colour = (int(85*shade),int(116*shade),int(67*shade))
                    draw.ellipse((u,v,u+4,v+7),fill=colour)
    for i in (6,7):
        x0 = i*256+128
        for _ in range(162):
            side = rnd(-1,1)
            x = x0+side*64
            tip = 610-(1-.55*abs(side))*rnd(242,598)
            lean = side*27+rnd(-24,24)
            shade = rnd(.54,1.1)
            tint = (86,112,43) if i==6 else (104,113,51)
            col = tuple(int(t*shade) for t in tint)
            draw.polygon([(x-6,637),(x+lean,tip),(x+6,637)],col)
    buf = BytesIO()
    atlas.save(buf, "PNG")
    image = put("images", dict(bufferView=view(buf.getvalue()),mimeType="image/png"))
    tex = put("textures", dict(source=image))
    pbr = dict(metallicFactor=0,roughnessFactor=1,baseColorTexture=dict(index=tex))
    return put("materials", dict(name="Distant needles",doubleSided=True,
                                alphaMode="MASK",alphaCutoff=.41,pbrMetallicRoughness=pbr))


def ridge():
    rng.seed(4657)
    mat = ridge_atlas()
    rng.seed(4658)
    x,d = np.meshgrid(np.arange(-71,74,1.63), np.arange(22.9,170,1.63))
    x = x.ravel()+[rnd(0,1.63) for _ in range(x.size)]
    d = d.ravel()+[rnd(0,1.63) for _ in range(d.size)]
    inland = bank(x,d)
    dist = np.hypot(x-pier_x,d-53)
    keep = ((d>=48)&(dist>16)&(inland>1.15)&(inland<18.)) | ((d<48)&(abs(x)>16)&(abs(x)<32))
    x,d,dist = x[keep],d[keep],dist[keep]
    h = terrain(x,d,trail(x,d))
    idx,pos,norm,uv,colors,bend = [],[],[],[],[],[]
    for x,d,r,y,b in zip(x,d,dist,h,inland[keep]):
        a = (x-pier_x)/r
        c = (d-53)/r
        if d<48:
            # Seen side-on from the trail rather than across the water.
            a,c = np.sign(x),0.
        # Mature trees share a skyline with their neighbours. Birch groves follow
        # sheltered low banks, with a cooler layer of conifers behind them.
        grove = sin(.22*x+.12*d)+.74*sin(.32*d-.13*x)
        birch = d>48 and b<12.5 and grove>rnd(.12,.79)
        top = (13.3+3.45*sin(.113*x+.086*d)+2.5*sin(.082*d-.22*x))*(1-.2*smooth(50,102,r))
        height = top*rnd(.69,1.18)*(.39+.62*smooth(1.15,9,b))
        if birch:
            height *= .87
        width = height*(rnd(.18,.28) if birch else rnd(.135,.245))
        shade = np.array([.94+.08*grove,1.,.98-.09*grove])*rnd(.72,1.19)
        u = rng.randrange(4,6) if birch else rng.randrange(4)
        lean = height*rnd(-.059,.059)
        # Reserve the near edge for 3-D trees. Cull only after the rolls so
        # thinning the margins leaves the skyline and its reflection intact.
        if (d>=48 and r<30 and b<4.25) or (d<48 and abs(x)<19):
            continue
        k = len(pos)
        idx.extend([k,k+1,k+2,k,k+2,k+3])
        # Cards stay fixed in world space, facing the cove. Rows parallax and
        # reflect in the lake without a second orientation for the mirrored eye.
        for side,t in [(-1,0),(1,0),(1,1),(-1,1)]:
            dx = width*side+lean*t
            pos.append((x+c*dx,y-.78+(height+.21)*t,-d+a*dx))
            norm.append((-.28*a,.96,.28*c))
            uv.append(((u+.50+side*.49)/8, .997-.994*t))
            colors.append(shade*(.55+.45*t))
            bend.append((0.,0.))
    # Bury the base of each fan. Cropping the birch crowns gives low
    # rounded shrubs without another texture or draw call.
    x,d,size,kind = zip(*(p for p in waterline() if p[3]!="rock"))
    x,d = np.array(x),np.array(d)
    for x,d,s,kind,y in zip(x,d,size,kind,terrain(x,d,trail(x,d))):
        shrub = kind=="shrub"
        u = rng.randrange(4,6) if shrub else rng.randrange(6,8)
        angle = np.arctan2(x-pier_x,d-53)+rnd(-.61,.61)
        width = s*rnd(.62,1.08)
        shade = np.array([.92,1.,.79])*rnd(.66,1.23)
        k = len(pos)
        idx.extend([k,k+1,k+2,k,k+2,k+3])
        for side,t in [(-1,0),(1,0),(1,1),(-1,1)]:
            dx = width*side
            pos.append((x+cos(angle)*dx,y+s*(1.34*t-.34),-d+sin(angle)*dx))
            norm.append((-.28*sin(angle),.96,.28*cos(angle)))
            uv.append(((u+.50+side*.49)/8,.004+(.72 if shrub else .992)*(1-t)))
            colors.append(shade*(.33+.67*t))
            bend.append((0.,0.))
    patches("Spruce ridge",mat,idx,POSITION=pos,NORMAL=norm,
            COLOR_0=colors,TEXCOORD_0=uv,TEXCOORD_1=bend)


def bake(shore):
    rng.seed(4655+shore)
    c.begin()
    for cache in [texture, material, template]:
        cache.cache_clear()
    ground(shore)
    foliage(shore)
    if shore:
        jetty()
        reeds()
    paving(shore)
    shingle(shore)
    grasses(shore)
    if shore:
        ridge()
    # Bevy indexes named meshes by their glTF label.
    assert len({m["name"] for m in f.doc["meshes"]}) == len(f.doc["meshes"])
    name = "nature/lake-"+("shore" if shore else "trail")
    f.save(name)
    print(name, len(f.blob), "bytes,", len(f.doc["nodes"]), "nodes")


if __name__ == "__main__":
    bake_grid()
    bake(False)
    bake(True)
